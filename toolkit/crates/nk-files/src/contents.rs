// SPDX-License-Identifier: LGPL-3.0-or-later
//! Reading and saving a whole file without losing what was in it.
use std::{
    fs::{self, File, Metadata, OpenOptions},
    io::{self, Read, Write},
    os::unix::{ffi::OsStrExt, fs::MetadataExt},
    path::Path,
};

/// Which contents a file had: another value means that something wrote to it since.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Version {
    file: (u64, u64),
    size: u64,
    written: (i64, i64),
}
impl Version {
    /// What the file at `path` holds now. `None` when there is no file.
    pub fn of(path: &Path) -> io::Result<Option<Self>> {
        match fs::metadata(path) {
            Ok(meta) => Ok(Some(Self::from(&meta))),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e),
        }
    }
}
impl From<&Metadata> for Version {
    fn from(m: &Metadata) -> Self {
        Self {
            file: (m.dev(), m.ino()),
            size: m.size(),
            written: (m.mtime(), m.mtime_nsec()),
        }
    }
}

/// The file's bytes and which version they are.
pub fn read(path: &Path) -> io::Result<(Vec<u8>, Version)> {
    let mut file = File::open(path)?;
    // Before reading: a write that comes during it is then a change since.
    let version = Version::from(&file.metadata()?);
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes)?;
    Ok((bytes, version))
}

/// Saves `bytes` as the file at `path`. A file already there is replaced in one step, so a
/// failure half way (a full disk) leaves it as it was. Where replacing it would lose what is not
/// contents (its owner, a second name, its access list), or its folder takes no new file, it is
/// written over instead. A link is followed, never replaced.
pub fn save(path: &Path, bytes: &[u8]) -> io::Result<Version> {
    let target = match fs::canonicalize(path) {
        Ok(target) => target,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return create(path, bytes),
        Err(e) => return Err(e),
    };
    // Refused here for a file that cannot be written, before anything is made beside it.
    let mut file = OpenOptions::new().write(true).open(&target)?;
    let meta = file.metadata()?;
    let folder = target.parent().unwrap_or(Path::new("/"));
    if replaceable(&target, &meta)
        && let Ok(mut new) = tempfile::Builder::new()
            .prefix(".save-")
            .tempfile_in(folder)
        && new
            .as_file()
            .metadata()
            .is_ok_and(|n| n.gid() == meta.gid())
    {
        new.write_all(bytes)?;
        new.as_file().set_permissions(meta.permissions())?;
        new.as_file().sync_all()?;
        let file = new.persist(&target).map_err(|e| e.error)?;
        // The new name reaches the disk with its folder. Not every file system can say so.
        let _ = File::open(folder).and_then(|f| f.sync_all());
        return Ok(Version::from(&file.metadata()?));
    }
    file.write_all(bytes)?;
    file.set_len(bytes.len() as u64)?;
    file.sync_all()?;
    Ok(Version::from(&file.metadata()?))
}

fn create(path: &Path, bytes: &[u8]) -> io::Result<Version> {
    let mut file = OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .open(path)?;
    let written = file.write_all(bytes).and_then(|()| file.sync_all());
    if let Err(e) = written {
        let _ = fs::remove_file(path);
        return Err(e);
    }
    Ok(Version::from(&file.metadata()?))
}

fn replaceable(path: &Path, meta: &Metadata) -> bool {
    let Ok(name) = std::ffi::CString::new(path.as_os_str().as_bytes()) else {
        return false;
    };
    // SAFETY: `name` ends in a NUL and outlives the call, which writes nowhere at size 0.
    let extra = unsafe { libc::listxattr(name.as_ptr(), std::ptr::null_mut(), 0) };
    // SAFETY: it takes nothing and cannot fail.
    let us = unsafe { libc::geteuid() };
    meta.is_file() && meta.nlink() == 1 && meta.uid() == us && extra <= 0
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::{PermissionsExt, symlink};

    #[test]
    fn saving_keeps_what_is_not_contents_and_says_when_another_wrote() {
        let dir = tempfile::tempdir().unwrap();
        let at = |name: &str| dir.path().join(name);
        let path = at("a.txt");
        assert_eq!(Version::of(&path).unwrap(), None);
        let first = save(&path, b"one").unwrap();
        assert_eq!(Version::of(&path).unwrap(), Some(first));

        fs::set_permissions(&path, fs::Permissions::from_mode(0o640)).unwrap();
        let second = save(&path, b"two, longer").unwrap();
        assert_ne!(first, second);
        assert_eq!(read(&path).unwrap(), (b"two, longer".to_vec(), second));
        assert_eq!(fs::metadata(&path).unwrap().mode() & 0o777, 0o640);

        // A link stays a link, and a second name keeps naming the same file.
        symlink(&path, at("link")).unwrap();
        save(&at("link"), b"three").unwrap();
        assert!(fs::symlink_metadata(at("link")).unwrap().is_symlink());
        fs::hard_link(&path, at("twin")).unwrap();
        save(&path, b"4").unwrap();
        assert_eq!(fs::read(at("twin")).unwrap(), b"4");

        fs::write(&path, b"other").unwrap();
        assert_ne!(Version::of(&path).unwrap(), Some(second));
        // Nothing of ours is left beside it.
        let names = fs::read_dir(dir.path()).unwrap().count();
        assert_eq!(names, 3);
    }

    #[test]
    fn a_file_that_cannot_be_written_is_left_as_it_was() {
        // SAFETY: it takes nothing and cannot fail.
        if unsafe { libc::geteuid() } == 0 {
            return; // Root writes to anything.
        }
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.txt");
        fs::write(&path, b"kept").unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o400)).unwrap();
        let error = save(&path, b"lost").unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::PermissionDenied);
        assert_eq!(fs::read(&path).unwrap(), b"kept");
    }
}
