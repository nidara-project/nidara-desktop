// SPDX-License-Identifier: GPL-3.0-or-later
//! What is done to files: names, copying, moving, the Trash (freedesktop's Trash specification).
//! Nothing here replaces a file that exists. Only `erase` deletes one for good, out of the Trash,
//! besides the original of a move to another disk, once its copy is whole.
use rustix::fs::{CWD, RenameFlags, renameat_with};
use std::{
    ffi::{OsStr, OsString},
    fs::{self, File, OpenOptions},
    io::{self, Read, Write},
    os::unix::{
        ffi::{OsStrExt, OsStringExt},
        fs::{DirBuilderExt, MetadataExt, PermissionsExt},
    },
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, AtomicU64, Ordering},
};

/// How a long job goes, and the way to stop it.
#[derive(Default)]
pub struct Work {
    pub done: AtomicU64,
    pub total: AtomicU64,
    pub stop: AtomicBool,
}

impl Work {
    pub fn step(&self, bytes: u64) -> io::Result<()> {
        self.done.fetch_add(bytes, Ordering::Relaxed);
        if self.stop.load(Ordering::Relaxed) {
            return Err(io::ErrorKind::Interrupted.into());
        }
        Ok(())
    }
}

/// Whether `name` can be a file's: one name, not a path.
pub fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name != "."
        && name != ".."
        && name.len() <= 255
        && !name.contains(['/', '\0'])
}

fn exists(path: &Path) -> io::Result<bool> {
    match path.symlink_metadata() {
        Ok(_) => Ok(true),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e),
    }
}

/// `name` in `dir`, or the first numbered one that is free: `photo (2).jpg`.
pub fn free_name(dir: &Path, name: &OsStr) -> io::Result<PathBuf> {
    let first = dir.join(name);
    if !exists(&first)? {
        return Ok(first);
    }
    let bytes = name.as_bytes();
    let (stem, extension) = bytes.split_at(nk::files::stem(name));
    for n in 2..10_000 {
        let mut next = stem.to_vec();
        next.extend_from_slice(format!(" ({n})").as_bytes());
        next.extend_from_slice(extension);
        let path = dir.join(OsString::from_vec(next));
        if !exists(&path)? {
            return Ok(path);
        }
    }
    Err(io::ErrorKind::AlreadyExists.into())
}

/// Renames on the same disk; fails when `to` exists.
pub fn rename(from: &Path, to: &Path) -> io::Result<()> {
    match renameat_with(CWD, from, CWD, to, RenameFlags::NOREPLACE) {
        // A file system that cannot refuse by itself.
        Err(rustix::io::Errno::INVAL | rustix::io::Errno::NOSYS) => {
            if exists(to)? {
                return Err(io::ErrorKind::AlreadyExists.into());
            }
            fs::rename(from, to)
        }
        other => other.map_err(Into::into),
    }
}

/// The bytes of `path` and all it holds, as far as it can be read.
pub fn measure(path: &Path) -> u64 {
    let Ok(metadata) = path.symlink_metadata() else {
        return 0;
    };
    if metadata.is_dir() {
        let items = fs::read_dir(path).into_iter().flatten().flatten();
        items.map(|item| measure(&item.path())).sum()
    } else if metadata.is_file() {
        metadata.len()
    } else {
        0
    }
}

/// Whether what goes wrong with one thing leaves the rest as good: it cannot be read, or where
/// it goes cannot hold it (a name, a link, a size the disk has no way to keep).
fn only_itself(kind: io::ErrorKind) -> bool {
    use io::ErrorKind::*;
    matches!(
        kind,
        InvalidInput | InvalidFilename | FileTooLarge | Unsupported
    )
}

/// Copies `from` to `to`, which must not exist, and says what it left out: what could not be
/// read or cannot be kept there does not keep the rest from being copied. A copy that fails or
/// is stopped leaves nothing.
pub fn copy(from: &Path, to: &Path, work: &Work) -> io::Result<Vec<PathBuf>> {
    let mut copy = Copy::default();
    let copied = copy.take(from, to, work);
    if let Err(e) = copied {
        copy.undo();
        return Err(e);
    }
    Ok(copy.left)
}

#[derive(Default)]
struct Copy {
    made: Vec<PathBuf>,
    left: Vec<PathBuf>,
}

impl Copy {
    fn undo(&self) {
        // A folder that lets nothing out of it was given its permissions already.
        for path in &self.made {
            if path.symlink_metadata().is_ok_and(|m| m.is_dir()) {
                let _ = fs::set_permissions(path, fs::Permissions::from_mode(0o700));
            }
        }
        for path in self.made.iter().rev() {
            let _ = match path.symlink_metadata() {
                Ok(m) if m.is_dir() => fs::remove_dir(path),
                Ok(_) => fs::remove_file(path),
                Err(_) => Ok(()),
            };
        }
    }

    fn leave(&mut self, from: &Path) -> io::Result<()> {
        self.left.push(from.into());
        Ok(())
    }

    fn take(&mut self, from: &Path, to: &Path, work: &Work) -> io::Result<()> {
        work.step(0)?;
        let Ok(metadata) = from.symlink_metadata() else {
            return self.leave(from);
        };
        let kind = metadata.file_type();
        if kind.is_symlink() {
            let Ok(points) = fs::read_link(from) else {
                return self.leave(from);
            };
            return match std::os::unix::fs::symlink(points, to) {
                Ok(()) => {
                    self.made.push(to.into());
                    Ok(())
                }
                // A disk without links says it is not allowed.
                Err(e) if only_itself(e.kind()) || e.kind() == io::ErrorKind::PermissionDenied => {
                    self.leave(from)
                }
                Err(e) => Err(e),
            };
        }
        if kind.is_dir() {
            // Read before the copy is made: a folder is never copied into its own copy.
            let items = fs::read_dir(from).and_then(|all| all.collect::<io::Result<Vec<_>>>());
            let Ok(items) = items else {
                return self.leave(from);
            };
            match fs::DirBuilder::new().mode(0o700).create(to) {
                Err(e) if only_itself(e.kind()) => return self.leave(from),
                made => made?,
            }
            self.made.push(to.into());
            for item in items {
                self.take(&item.path(), &to.join(item.file_name()), work)?;
            }
        } else if kind.is_file() {
            let Ok(mut source) = File::open(from) else {
                return self.leave(from);
            };
            let mut target = match OpenOptions::new().write(true).create_new(true).open(to) {
                Err(e) if only_itself(e.kind()) => return self.leave(from),
                made => made?,
            };
            self.made.push(to.into());
            let mut buffer = vec![0; 256 * 1024];
            loop {
                let written = match source.read(&mut buffer) {
                    Ok(0) => break,
                    Ok(n) => target.write_all(&buffer[..n]).map(|()| Some(n)),
                    Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                    Err(_) => Ok(None),
                };
                match written {
                    Ok(Some(n)) => work.step(n as u64)?,
                    // Half a file is worse than none.
                    Err(e) if !only_itself(e.kind()) => return Err(e),
                    Ok(None) | Err(_) => {
                        fs::remove_file(to)?;
                        self.made.pop();
                        return self.leave(from);
                    }
                }
            }
            if let Ok(modified) = metadata.modified() {
                // A disk that keeps no dates keeps the file all the same.
                let _ = target.set_modified(modified);
            }
        } else {
            // A pipe, a socket or a device: there is nothing to copy.
            return self.leave(from);
        }
        let mode = fs::Permissions::from_mode(metadata.mode() & 0o777);
        match fs::set_permissions(to, mode) {
            // Nor permissions.
            Err(e) if only_itself(e.kind()) || e.kind() == io::ErrorKind::PermissionDenied => {
                Ok(())
            }
            other => other,
        }
    }
}

/// Waits until what was written to the disk that holds `path` is on it.
pub fn settle(path: &Path) -> io::Result<()> {
    Ok(rustix::fs::syncfs(File::open(path)?)?)
}

/// Moves `from` to `to`, to another disk too: copied whole first, then taken from here. False
/// when something in it cannot be copied: it stays where it was, all of it.
pub fn relocate(from: &Path, to: &Path, work: &Work) -> io::Result<bool> {
    match rename(from, to) {
        Err(e) if e.kind() == io::ErrorKind::CrossesDevices => relocate_across(from, to, work),
        Err(e) if only_itself(e.kind()) => Ok(false),
        other => other.map(|()| true),
    }
}

fn relocate_across(from: &Path, to: &Path, work: &Work) -> io::Result<bool> {
    let mut copy = Copy::default();
    let copied = copy.take(from, to, work).and_then(|()| {
        // The only one there will be: it is on the disk before the other goes.
        match to.parent().filter(|_| copy.left.is_empty()) {
            Some(folder) => settle(folder),
            None => Ok(()),
        }
    });
    if copied.is_err() || !copy.left.is_empty() {
        copy.undo();
        return copied.map(|()| false);
    }
    if from.symlink_metadata()?.is_dir() {
        fs::remove_dir_all(from)?;
    } else {
        fs::remove_file(from)?;
    }
    Ok(true)
}

/// Whether `path` is `folder` or lies inside it: nothing is copied or moved into itself.
pub fn within(path: &Path, folder: &Path) -> bool {
    let real = |p: &Path| p.canonicalize().unwrap_or_else(|_| p.into());
    real(path).starts_with(real(folder))
}

/// Something that is not where it was, in the Trash or moved: where it is and where it came from.
#[derive(Clone, Debug, PartialEq)]
pub struct Away {
    pub file: PathBuf,
    pub from: PathBuf,
}

/// The Trash of the person's own disk.
pub fn home_trash(data: &Path) -> PathBuf {
    // check: allow, the folder's name on the disk
    data.join("Trash")
}

/// The folders that hold what was thrown away on the other disks, those mounted at `tops`.
pub fn other_trashes(tops: &[PathBuf], data: &Path) -> Vec<PathBuf> {
    let user = rustix::process::getuid().as_raw();
    let ours = |dir: &Path| {
        let found = dir.symlink_metadata().ok()?;
        (found.is_dir() && found.uid() == user).then(|| (found.dev(), found.ino()))
    };
    // One disk can be mounted in several places.
    let mut known: Vec<_> = ours(&home_trash(data).join("files")).into_iter().collect();
    let mut found = vec![];
    for top in tops {
        // The specification has two: one folder for everybody, made by who keeps the disk, and
        // each person's own. For everybody it must be a real folder that keeps each to theirs.
        let shared = top.join(".Trash");
        let safe = (shared.symlink_metadata()).is_ok_and(|m| m.is_dir() && m.mode() & 0o1000 != 0);
        let shared = safe.then(|| shared.join(user.to_string()));
        for trash in shared
            .into_iter()
            .chain([top.join(format!(".Trash-{user}"))])
        {
            let files = trash.join("files");
            if ours(&trash).is_some()
                && let Some(id) = ours(&files)
                && !known.contains(&id)
            {
                known.push(id);
                found.push(files);
            }
        }
    }
    found
}

/// The folder `path`'s Trash is in, and the root its original paths are relative to (none in the
/// home's).
fn trash_for(path: &Path, data: &Path) -> io::Result<(PathBuf, Option<PathBuf>)> {
    let parent = path.parent().ok_or(io::ErrorKind::InvalidInput)?;
    let device = parent.metadata()?.dev();
    fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(data)?;
    if data.metadata()?.dev() == device {
        return Ok((home_trash(data), None));
    }
    // Its own disk's: at the top of that disk.
    let parent = parent.canonicalize()?;
    let top = parent
        .ancestors()
        .take_while(|p| p.metadata().is_ok_and(|m| m.dev() == device))
        .last()
        .ok_or(io::ErrorKind::NotFound)?
        .to_path_buf();
    let user = rustix::process::getuid().as_raw();
    Ok((top.join(format!(".Trash-{user}")), Some(top)))
}

fn encode(path: &Path) -> String {
    path.as_os_str()
        .as_bytes()
        .iter()
        .map(|&b| {
            if b.is_ascii_alphanumeric() || b"/-_.~".contains(&b) {
                char::from(b).to_string()
            } else {
                format!("%{b:02X}")
            }
        })
        .collect()
}

pub fn decode(text: &str) -> PathBuf {
    let bytes = text.as_bytes();
    let mut raw = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let hex = bytes
            .get(i + 1..i + 3)
            .and_then(|h| std::str::from_utf8(h).ok())
            .and_then(|h| u8::from_str_radix(h, 16).ok());
        match (bytes[i], hex) {
            (b'%', Some(b)) => {
                raw.push(b);
                i += 3;
            }
            (b, _) => {
                raw.push(b);
                i += 1;
            }
        }
    }
    OsString::from_vec(raw).into()
}

fn info_of(trash: &Path, name: &OsStr) -> PathBuf {
    let mut info = name.to_os_string();
    info.push(".trashinfo");
    trash.join("info").join(info)
}

/// Moves `path` to its disk's Trash.
pub fn trash(path: &Path, data: &Path) -> io::Result<Away> {
    let (trash, top) = trash_for(path, data)?;
    for dir in [&trash, &trash.join("files"), &trash.join("info")] {
        match fs::DirBuilder::new().mode(0o700).create(dir) {
            Err(e) if e.kind() != io::ErrorKind::AlreadyExists => return Err(e),
            _ => {}
        }
        // Another person's folder, or a link somewhere else, is no Trash of ours.
        let metadata = dir.symlink_metadata()?;
        if !metadata.is_dir() || metadata.uid() != rustix::process::getuid().as_raw() {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
    }
    let name = path.file_name().ok_or(io::ErrorKind::InvalidInput)?;
    let origin = match &top {
        Some(top) => {
            let parent = path
                .parent()
                .ok_or(io::ErrorKind::InvalidInput)?
                .canonicalize()?;
            parent
                .strip_prefix(top)
                .map_err(io::Error::other)?
                .join(name)
        }
        None => path.to_path_buf(),
    };
    // check: allow, the Trash specification's format
    let text = format!(
        // check: allow, as above
        "[Trash Info]\nPath={}\nDeletionDate={}\n",
        encode(&origin),
        jiff::Zoned::now().strftime("%Y-%m-%dT%H:%M:%S"),
    );
    // The note is made first: whoever makes it owns the name. One already there is another
    // thing's, or was left behind by one, and is never written over.
    for n in 1.. {
        let mut taken = name.to_os_string();
        if n > 1 {
            taken.push(format!(".{n}"));
        }
        let (file, info) = (trash.join("files").join(&taken), info_of(&trash, &taken));
        if exists(&file)? {
            continue;
        }
        let mut open = match OpenOptions::new().write(true).create_new(true).open(&info) {
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            open => open?,
        };
        let moved = open
            .write_all(text.as_bytes())
            .and_then(|()| rename(path, &file));
        if let Err(e) = moved {
            let _ = fs::remove_file(&info);
            return Err(e);
        }
        return Ok(Away {
            file,
            from: path.into(),
        });
    }
    unreachable!()
}

/// Deletes `file` for good, with its note. It must lie in `files`, a Trash's own folder: nothing
/// else can be deleted this way. A link is deleted, never what it points to.
pub fn erase(file: &Path, files: &Path) -> io::Result<()> {
    let (Some(trash), Some(name), true) = (
        files.parent().filter(|_| files.ends_with("files")),
        file.file_name(),
        file.parent() == Some(files),
    ) else {
        return Err(io::ErrorKind::InvalidInput.into());
    };
    if file.symlink_metadata()?.is_dir() {
        match fs::remove_dir_all(file) {
            // The person's own folders that let nothing out of them.
            Err(e) if e.kind() == io::ErrorKind::PermissionDenied => {
                unlock(file)?;
                fs::remove_dir_all(file)?;
            }
            other => other?,
        }
    } else {
        fs::remove_file(file)?;
    }
    match fs::remove_file(info_of(trash, name)) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

/// Lets the folders in `dir` be emptied.
fn unlock(dir: &Path) -> io::Result<()> {
    let mode = dir.symlink_metadata()?.mode() & 0o7777;
    fs::set_permissions(dir, fs::Permissions::from_mode(mode | 0o700))?;
    for item in fs::read_dir(dir)? {
        let item = item?;
        if item.file_type()?.is_dir() {
            unlock(&item.path())?;
        }
    }
    Ok(())
}

/// Where `file`, in a Trash, came from. Another disk's notes it from the top of that disk.
pub fn origin(file: &Path) -> Option<PathBuf> {
    let trash = file.parent()?.parent()?;
    let info = fs::read_to_string(info_of(trash, file.file_name()?)).ok()?;
    let path = decode(info.lines().find_map(|l| l.strip_prefix("Path="))?);
    if path.is_absolute() {
        return Some(path);
    }
    let user = rustix::process::getuid().as_raw().to_string();
    let name = trash.file_name()?.to_str()?;
    let top = if name.strip_prefix(".Trash-") == Some(&user) {
        trash.parent()?
    } else if name == user && trash.parent()?.ends_with(".Trash") {
        trash.parent()?.parent()?
    } else {
        return None;
    };
    // A note cannot lead out of its disk.
    let inside = (path.components()).all(|c| matches!(c, std::path::Component::Normal(_)));
    inside.then(|| top.join(path))
}

/// Puts something back where it was, under a numbered name when that one is taken again.
pub fn restore(item: &Away) -> io::Result<PathBuf> {
    let parent = item.from.parent().ok_or(io::ErrorKind::InvalidInput)?;
    let name = item.from.file_name().ok_or(io::ErrorKind::InvalidInput)?;
    fs::create_dir_all(parent)?;
    let to = free_name(parent, name)?;
    if !relocate(&item.file, &to, &Work::default())? {
        return Err(io::ErrorKind::PermissionDenied.into());
    }
    if let (Some(trash), Some(name)) = (
        // Only a Trash keeps a note of what it holds.
        (item.file.parent())
            .filter(|p| p.ends_with("files"))
            .and_then(Path::parent),
        item.file.file_name(),
    ) {
        let _ = fs::remove_file(info_of(trash, name));
    }
    Ok(to)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(path: impl AsRef<Path>) -> String {
        fs::read_to_string(path).unwrap()
    }

    #[test]
    fn a_taken_name_gets_a_number_before_its_extension() {
        let dir = tempfile::tempdir().unwrap();
        let name = |n: &str| free_name(dir.path(), OsStr::new(n)).unwrap();
        assert_eq!(name("a.txt"), dir.path().join("a.txt"));
        for file in ["a.txt", "a (2).txt", ".hidden", "plain"] {
            fs::write(dir.path().join(file), "").unwrap();
        }
        assert_eq!(name("a.txt"), dir.path().join("a (3).txt"));
        assert_eq!(name(".hidden"), dir.path().join(".hidden (2)"));
        assert_eq!(name("plain"), dir.path().join("plain (2)"));
        for bad in ["", ".", "..", "a/b"] {
            assert!(!valid_name(bad));
        }
    }

    #[test]
    fn another_disk_s_trash_is_found_and_leads_back_into_that_disk() {
        let dir = tempfile::tempdir().unwrap();
        let user = rustix::process::getuid().as_raw();
        let (data, top, other) = (
            dir.path().join("data"),
            dir.path().join("disk"),
            dir.path().join("other"),
        );
        let trash = top.join(format!(".Trash-{user}"));
        for folder in ["files", "info"] {
            fs::create_dir_all(trash.join(folder)).unwrap();
        }
        // One that is a link somewhere else is not looked into.
        fs::create_dir(&other).unwrap();
        std::os::unix::fs::symlink(&trash, other.join(format!(".Trash-{user}"))).unwrap();
        let tops = [top.clone(), top.clone(), other];
        assert_eq!(other_trashes(&tops, &data), [trash.join("files")]);
        // A folder for everybody counts only when it keeps each to their own.
        let shared = top.join(".Trash");
        fs::create_dir_all(shared.join(format!("{user}/files"))).unwrap();
        assert_eq!(other_trashes(&tops, &data).len(), 1);
        fs::set_permissions(&shared, fs::Permissions::from_mode(0o1777)).unwrap();
        assert_eq!(other_trashes(&tops, &data).len(), 2);

        let note = |name: &str, path: &str| {
            fs::write(trash.join("files").join(name), name).unwrap();
            let text = format!("[Trash Info]\nPath={path}\nDeletionDate=2026-12-26T10:00:00\n");
            fs::write(info_of(&trash, OsStr::new(name)), text).unwrap();
            origin(&trash.join("files").join(name))
        };
        assert_eq!(note("a", "in/a%20b"), Some(top.join("in/a b")));
        assert_eq!(note("b", "../../etc/b"), None);
        let away = Away {
            file: trash.join("files/a"),
            from: top.join("in/a b"),
        };
        assert_eq!(restore(&away).unwrap(), top.join("in/a b"));
        assert!(!info_of(&trash, OsStr::new("a")).exists());
    }

    #[test]
    fn a_folder_is_copied_whole_with_its_links() {
        let dir = tempfile::tempdir().unwrap();
        let (from, to) = (dir.path().join("from"), dir.path().join("to"));
        fs::create_dir_all(from.join("in")).unwrap();
        fs::write(from.join("in/a"), "hello").unwrap();
        fs::set_permissions(from.join("in/a"), fs::Permissions::from_mode(0o750)).unwrap();
        std::os::unix::fs::symlink("in/a", from.join("link")).unwrap();
        let work = Work::default();
        assert!(copy(&from, &to, &work).unwrap().is_empty());
        assert_eq!(read(to.join("in/a")), "hello");
        assert_eq!(to.join("in/a").metadata().unwrap().mode() & 0o777, 0o750);
        assert_eq!(fs::read_link(to.join("link")).unwrap(), Path::new("in/a"));
        assert_eq!(work.done.load(Ordering::Relaxed), measure(&from));
    }

    #[test]
    fn what_cannot_be_read_does_not_undo_the_rest() {
        let dir = tempfile::tempdir().unwrap();
        let (from, to) = (dir.path().join("from"), dir.path().join("to"));
        fs::create_dir_all(from.join("shut")).unwrap();
        fs::write(from.join("a"), "hello").unwrap();
        fs::write(from.join("secret"), "x").unwrap();
        fs::write(from.join("shut/b"), "x").unwrap();
        let _socket = std::os::unix::net::UnixListener::bind(from.join("socket")).unwrap();
        for shut in ["secret", "shut"] {
            fs::set_permissions(from.join(shut), fs::Permissions::from_mode(0o000)).unwrap();
        }
        let mut left = copy(&from, &to, &Work::default()).unwrap();
        left.sort();
        assert_eq!(left, ["secret", "shut", "socket"].map(|n| from.join(n)));
        assert_eq!(read(to.join("a")), "hello");
        assert_eq!(fs::read_dir(&to).unwrap().count(), 1);
        // To another disk it is moved whole or not at all.
        let moved = dir.path().join("moved");
        assert!(!relocate_across(&from, &moved, &Work::default()).unwrap());
        assert!(!moved.exists() && from.join("a").exists());
        assert!(relocate_across(&to, &moved, &Work::default()).unwrap());
        assert!(!to.exists() && moved.join("a").exists());
        fs::set_permissions(from.join("shut"), fs::Permissions::from_mode(0o700)).unwrap();
    }

    #[test]
    fn a_copy_that_stops_leaves_nothing_and_never_replaces() {
        let dir = tempfile::tempdir().unwrap();
        let (from, to) = (dir.path().join("from"), dir.path().join("to"));
        fs::create_dir(&from).unwrap();
        fs::write(from.join("a"), "hello").unwrap();
        let work = Work::default();
        work.stop.store(true, Ordering::Relaxed);
        assert!(copy(&from, &to, &work).is_err());
        assert!(!to.exists());
        // What was there stays as it was.
        fs::write(&to, "mine").unwrap();
        assert!(copy(&from.join("a"), &to, &Work::default()).is_err());
        assert!(rename(&from.join("a"), &to).is_err());
        assert_eq!(read(&to), "mine");
    }

    #[test]
    fn what_goes_to_the_trash_comes_back() {
        let dir = tempfile::tempdir().unwrap();
        let data = dir.path().join("data");
        let file = dir.path().join("ñ 100%.txt");
        for text in ["one", "two"] {
            fs::write(&file, text).unwrap();
            let gone = trash(&file, &data).unwrap();
            assert!(!file.exists());
            assert_eq!(origin(&gone.file).as_ref(), Some(&file));
        }
        assert_eq!(fs::read_dir(data.join("Trash/files")).unwrap().count(), 2);
        // The place is taken again: it comes back beside it.
        fs::write(&file, "new").unwrap();
        let first = data.join("Trash/files/ñ 100%.txt");
        let from = origin(&first).unwrap();
        let back = restore(&Away { file: first, from }).unwrap();
        assert_eq!(back, dir.path().join("ñ 100% (2).txt"));
        assert_eq!((read(&back), read(&file)), ("one".into(), "new".into()));
        assert_eq!(fs::read_dir(data.join("Trash/info")).unwrap().count(), 1);
    }

    #[test]
    fn an_old_note_in_the_trash_is_never_written_over() {
        let dir = tempfile::tempdir().unwrap();
        let data = dir.path().join("data");
        fs::create_dir_all(data.join("Trash/info")).unwrap();
        fs::write(data.join("Trash/info/a.trashinfo"), "old").unwrap();
        fs::write(dir.path().join("a"), "").unwrap();
        let gone = trash(&dir.path().join("a"), &data).unwrap();
        assert_eq!(read(data.join("Trash/info/a.trashinfo")), "old");
        assert_eq!(origin(&gone.file), Some(dir.path().join("a")));
    }

    #[test]
    fn only_what_is_in_the_trash_is_erased_and_never_what_a_link_points_to() {
        let dir = tempfile::tempdir().unwrap();
        let data = dir.path().join("data");
        let kept = dir.path().join("kept");
        fs::create_dir(&kept).unwrap();
        fs::write(kept.join("a"), "mine").unwrap();
        let folder = dir.path().join("folder");
        fs::create_dir_all(folder.join("in")).unwrap();
        fs::write(folder.join("in/b"), "").unwrap();
        std::os::unix::fs::symlink(&kept, folder.join("in/link")).unwrap();
        let link = dir.path().join("link");
        std::os::unix::fs::symlink(&kept, &link).unwrap();
        // It lets nothing out of it.
        fs::set_permissions(folder.join("in"), fs::Permissions::from_mode(0o500)).unwrap();
        let files = home_trash(&data).join("files");
        for path in [&folder, &link] {
            assert!(erase(path, &files).is_err());
            assert!(erase(path, dir.path()).is_err());
            assert!(path.symlink_metadata().is_ok());
            erase(&trash(path, &data).unwrap().file, &files).unwrap();
        }
        assert_eq!(read(kept.join("a")), "mine");
        assert!(erase(&files.join(".."), &files).is_err());
        for left in ["files", "info"] {
            let left = home_trash(&data).join(left);
            assert_eq!(fs::read_dir(left).unwrap().count(), 0);
        }
    }

    #[test]
    fn a_folder_is_within_itself() {
        let dir = tempfile::tempdir().unwrap();
        let inside = dir.path().join("a/b");
        fs::create_dir_all(&inside).unwrap();
        assert!(within(&inside, &dir.path().join("a")));
        assert!(!within(&dir.path().join("a"), &inside));
    }
}
