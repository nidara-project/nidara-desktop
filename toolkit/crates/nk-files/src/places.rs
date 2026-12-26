// SPDX-License-Identifier: LGPL-3.0-or-later
use std::{
    env,
    ffi::OsString,
    fmt::Write,
    fs, io,
    os::unix::ffi::OsStringExt,
    path::{Component, Path, PathBuf},
};
use url::Url;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlaceKind {
    Home,
    UserDir,
    Bookmark,
    Drive,
    /// The Trash. `Sources::places` does not list it: an app that can show it adds it.
    Trash,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Place {
    pub kind: PlaceKind,
    pub name: String,
    pub location: Location,
    /// It can be taken out of the computer: a sidebar offers to eject it.
    pub removable: bool,
}
impl Place {
    pub fn path(&self) -> Option<&Path> {
        match &self.location {
            Location::Local(path) => Some(path),
            Location::Remote(_) | Location::Unmounted(_) => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Location {
    Local(PathBuf),
    Remote(String),
    /// A disk that is connected and not mounted yet, by the name the app mounts it with.
    Unmounted(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Recent {
    pub uri: String,
    pub title: Option<String>,
    pub modified: Option<String>,
}

/// Where the app called `app_id` keeps its own data (`$XDG_DATA_HOME/<app_id>`), made if it is
/// not there yet, for the person alone.
pub fn data_dir(app_id: &str) -> io::Result<PathBuf> {
    app_dir(&Sources::user()?.data, app_id)
}
fn app_dir(data: &Path, app_id: &str) -> io::Result<PathBuf> {
    use std::os::unix::fs::DirBuilderExt;
    if app_id.is_empty() || app_id.starts_with('.') || app_id.contains('/') {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "not an app's id",
        ));
    }
    let dir = data.join(app_id);
    std::fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(&dir)?;
    Ok(dir)
}

/// Paths for the freedesktop data sources. No files are written by the model.
#[derive(Clone, Debug)]
pub struct Sources {
    pub home: PathBuf,
    pub config: PathBuf,
    pub data: PathBuf,
    pub cache: PathBuf,
    pub mountinfo: PathBuf,
    pub media: Option<PathBuf>,
}

impl Sources {
    pub fn user() -> io::Result<Self> {
        let home = env::var_os("HOME")
            .filter(|home| Path::new(home).is_absolute())
            .map(PathBuf::from)
            .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "no home directory"))?;
        let xdg = |var, fallback| {
            env::var_os(var)
                .filter(|p| Path::new(p).is_absolute())
                .map_or_else(|| home.join(fallback), PathBuf::from)
        };
        let media = env::var_os("USER")
            .filter(|user| !user.is_empty() && Path::new(user).file_name() == Some(user))
            .map(|user| Path::new("/run/media").join(user));
        Ok(Self {
            config: xdg("XDG_CONFIG_HOME", ".config"),
            data: xdg("XDG_DATA_HOME", ".local/share"),
            cache: xdg("XDG_CACHE_HOME", ".cache"),
            home,
            mountinfo: "/proc/self/mountinfo".into(),
            media,
        })
    }

    pub fn mime_db(&self) -> crate::MimeDb {
        let dirs = env::var_os("XDG_DATA_DIRS")
            .filter(|d| !d.is_empty())
            .unwrap_or_else(|| "/usr/local/share:/usr/share".into());
        crate::MimeDb::load(
            std::iter::once(self.data.join("mime")).chain(
                env::split_paths(&dirs)
                    .filter(|p| p.is_absolute())
                    .map(|p| p.join("mime")),
            ),
        )
    }

    /// Where something is mounted. `disks` leaves out what is not a disk of this computer: the
    /// system's own file systems and those of the network.
    pub fn mounts(&self, disks: bool) -> Vec<PathBuf> {
        let Ok(mounts) = fs::read(&self.mountinfo) else {
            return vec![];
        };
        let point = |line: &[u8]| {
            let fields: Vec<_> = line
                .split(u8::is_ascii_whitespace)
                .filter(|field| !field.is_empty())
                .collect();
            // After the dash: the kind of file system, then where it comes from.
            let dash = fields.iter().position(|f| *f == b"-");
            let source = dash.and_then(|dash| fields.get(dash + 2));
            let disk = source.is_some_and(|s| s.starts_with(b"/dev/"));
            (!disks || disk).then(|| fields.get(4).map(|field| mount_path(field)))?
        };
        mounts
            .split(|&byte| byte == b'\n')
            .filter_map(point)
            .collect()
    }

    pub fn places(&self) -> Vec<Place> {
        let mut places = vec![Place {
            kind: PlaceKind::Home,
            name: "Home".into(),
            location: Location::Local(self.home.clone()),
            removable: false,
        }];
        if let Ok(dirs) = fs::read_to_string(self.config.join("user-dirs.dirs")) {
            for line in dirs.lines() {
                if let Some(path) = user_dir(line, &self.home)
                    && !places.iter().any(|place| place.path() == Some(&path))
                {
                    places.push(place(path, PlaceKind::UserDir, None));
                }
            }
        }
        if let Ok(bookmarks) = fs::read_to_string(self.config.join("gtk-3.0/bookmarks")) {
            places.extend(bookmarks.lines().filter_map(bookmark));
        }
        if let Some(media) = &self.media {
            for path in self.mounts(false) {
                if path.parent() == Some(media)
                    && fs::read_dir(&path).is_ok()
                    && !places
                        .iter()
                        .any(|place| place.kind == PlaceKind::Drive && place.path() == Some(&path))
                {
                    places.push(place(path, PlaceKind::Drive, None));
                }
            }
        }
        places
    }

    pub fn recents(&self) -> io::Result<Vec<Recent>> {
        let data = match fs::read_to_string(self.data.join("recently-used.xbel")) {
            Ok(data) => data,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(error) => return Err(error),
        };
        let xml = roxmltree::Document::parse(&data).map_err(io::Error::other)?;
        let mut recent: Vec<_> = xml
            .root_element()
            .children()
            .filter(|node| node.has_tag_name("bookmark"))
            .filter_map(|node| {
                Some(Recent {
                    uri: node.attribute("href")?.to_owned(),
                    title: node
                        .children()
                        .find(|n| n.has_tag_name("title"))
                        .and_then(|n| n.text())
                        .map(str::to_owned),
                    modified: node.attribute("modified").map(str::to_owned),
                })
            })
            .collect();
        recent.sort_by(|a, b| b.modified.cmp(&a.modified));
        Ok(recent)
    }

    /// Find the existing thumbnail for a local absolute path. Large previews prefer the
    /// large cache, while either size may use the other when it is the only cached copy.
    pub fn thumbnail(&self, path: &Path, large: bool) -> Option<PathBuf> {
        self.thumbnail_uri(&file_uri(path)?, large)
    }

    /// Hash the exact URI when a caller already has one, as with recent files.
    pub fn thumbnail_uri(&self, uri: &str, large: bool) -> Option<PathBuf> {
        let filename = format!("{:x}.png", md5::compute(uri));
        let sizes = if large {
            ["large", "normal"]
        } else {
            ["normal", "large"]
        };
        sizes
            .into_iter()
            .map(|size| self.cache.join("thumbnails").join(size).join(&filename))
            .find(|path| path.is_file())
    }
}

fn place(path: PathBuf, kind: PlaceKind, label: Option<&str>) -> Place {
    Place {
        name: label
            .filter(|label| !label.is_empty())
            .map_or_else(|| crate::listing::name(&path), str::to_owned),
        location: Location::Local(path),
        kind,
        removable: false,
    }
}

fn bookmark(line: &str) -> Option<Place> {
    let line = line.trim();
    let (uri, label) = line
        .split_once(char::is_whitespace)
        .map_or((line, None), |(uri, label)| {
            (uri, Some(label.trim()).filter(|label| !label.is_empty()))
        });
    let parsed = Url::parse(uri).ok()?;
    if let Ok(path) = parsed.to_file_path() {
        return Some(place(path, PlaceKind::Bookmark, label));
    }
    Some(Place {
        kind: PlaceKind::Bookmark,
        name: label
            .unwrap_or_else(|| parsed.host_str().unwrap_or(parsed.scheme()))
            .to_owned(),
        location: Location::Remote(uri.to_owned()),
        removable: false,
    })
}

fn user_dir(line: &str, home: &Path) -> Option<PathBuf> {
    let (key, value) = line.trim().split_once('=')?;
    if !key.starts_with("XDG_") || !key.ends_with("_DIR") {
        return None;
    }
    let value = value.strip_prefix('"')?.strip_suffix('"')?;
    let (root, value) = match value.strip_prefix("$HOME") {
        Some("") => return Some(home.to_owned()),
        Some(suffix) => (Some(home), suffix.strip_prefix('/')?),
        None => (None, value),
    };
    let mut unescaped = String::new();
    let mut chars = value.chars();
    while let Some(ch) = chars.next() {
        match ch {
            '\\' => unescaped.push(chars.next()?),
            '$' | '`' | '"' => return None,
            _ => unescaped.push(ch),
        }
    }
    let path = root.map_or_else(|| PathBuf::from(&unescaped), |home| home.join(&unescaped));
    path.is_absolute().then_some(path)
}

fn mount_path(mut bytes: &[u8]) -> PathBuf {
    let mut raw = Vec::new();
    while let [first, rest @ ..] = bytes {
        if let [
            b'\\',
            a @ b'0'..=b'3',
            b @ b'0'..=b'7',
            c @ b'0'..=b'7',
            tail @ ..,
        ] = bytes
        {
            raw.push((a - b'0') * 64 + (b - b'0') * 8 + (c - b'0'));
            bytes = tail;
        } else {
            raw.push(*first);
            bytes = rest;
        }
    }
    PathBuf::from(OsString::from_vec(raw))
}

/// Canonical URI used by GTK thumbnail producers. Encode Linux path bytes
/// directly, retaining the URI path characters those producers leave unescaped.
pub fn file_uri(path: &Path) -> Option<String> {
    if !path.is_absolute() {
        return None;
    }
    let mut uri = String::from("file://");
    let mut segments = Vec::new();
    for part in path.components() {
        match part {
            Component::Normal(name) => {
                segments.push(uri.len());
                uri.push('/');
                for &byte in name.as_encoded_bytes() {
                    if byte.is_ascii_alphanumeric() || b"-._~!$&'()*+,=:@".contains(&byte) {
                        uri.push(char::from(byte));
                    } else {
                        write!(uri, "%{byte:02X}").expect("writing to String");
                    }
                }
            }
            Component::ParentDir => {
                if let Some(start) = segments.pop() {
                    uri.truncate(start);
                }
            }
            _ => {}
        }
    }
    if segments.is_empty() {
        uri.push('/');
    }
    Some(uri)
}

/// The type files go by when they are dragged or copied from one app to another.
pub const URI_LIST: &str = "text/uri-list";

/// `paths` as `URI_LIST`: one to a line. A relative one is left out.
pub fn uri_list<'a>(paths: impl IntoIterator<Item = &'a Path>) -> String {
    let uris = paths.into_iter().filter_map(file_uri);
    uris.map(|uri| uri + "\r\n").collect()
}

/// Files copied or cut, as file managers write them for one another: which of the two, then a
/// URI on each line.
pub const COPIED_FILES: &str = "x-special/gnome-copied-files";

/// `paths` as `COPIED_FILES`.
pub fn copied_files<'a>(cut: bool, paths: impl IntoIterator<Item = &'a Path>) -> String {
    let uris = paths.into_iter().filter_map(file_uri);
    let what = if cut { "cut" } else { "copy" };
    uris.fold(what.into(), |list, uri| list + "\n" + &uri)
}

/// The files a `COPIED_FILES` names, and whether they were cut. None as in `uri_paths`.
pub fn copied_paths(list: &[u8]) -> Option<(bool, Vec<PathBuf>)> {
    let end = list.iter().position(|b| *b == b'\n')?;
    let cut = match list[..end].trim_ascii() {
        b"cut" => true,
        b"copy" => false,
        _ => return None,
    };
    Some((cut, uri_paths(&list[end..])?))
}

/// The files a `URI_LIST` names. None when it names something that is not a file here: some
/// of what was given is never taken for all of it.
pub fn uri_paths(list: &[u8]) -> Option<Vec<PathBuf>> {
    let lines = std::str::from_utf8(list).ok()?.lines().map(str::trim);
    let uris = lines.filter(|l| !l.is_empty() && !l.starts_with('#'));
    let paths: Option<Vec<_>> = uris
        .map(|uri| Url::parse(uri).ok()?.to_file_path().ok())
        .collect();
    paths.filter(|p| !p.is_empty())
}

#[cfg(test)]
#[test]
fn files_go_from_one_app_to_another_whole_or_not_at_all() {
    let paths = [PathBuf::from("/a/two words.txt"), PathBuf::from("/a/ñ#1")];
    let list = uri_list(paths.iter().map(PathBuf::as_path));
    assert_eq!(uri_paths(list.as_bytes()), Some(paths.to_vec()));
    for cut in [true, false] {
        let list = copied_files(cut, paths.iter().map(PathBuf::as_path));
        assert_eq!(copied_paths(list.as_bytes()), Some((cut, paths.to_vec())));
    }
    assert_eq!(copied_paths(b"other\nfile:///a"), None);
    assert_eq!(copied_paths(b"cut"), None);
    let with = |line: &str| uri_paths(format!("{list}{line}\r\n").as_bytes());
    assert_eq!(with("# a note"), Some(paths.to_vec()));
    assert_eq!(with("https://example.org/a"), None);
    assert_eq!(uri_paths(b""), None);
}

#[cfg(test)]
#[test]
fn the_disks_are_told_from_the_rest_of_what_is_mounted() {
    let home = tempfile::tempdir().unwrap();
    let mountinfo = home.path().join("mountinfo");
    let mounts = "36 1 8:1 / / rw shared:1 - ext4 /dev/sda1 rw\n\
                  40 36 0:5 / /proc rw - proc proc rw\n\
                  41 36 0:9 / /mnt/far rw - nfs4 server:/far rw\n\
                  42 36 8:17 / /run/media/ana/My\\040stick rw - vfat /dev/sdb1 rw\n";
    fs::write(&mountinfo, mounts).unwrap();
    let sources = Sources {
        config: home.path().into(),
        data: home.path().into(),
        cache: home.path().into(),
        home: home.path().into(),
        media: None,
        mountinfo,
    };
    let disks = ["/", "/run/media/ana/My stick"].map(PathBuf::from);
    assert_eq!(sources.mounts(true), disks);
    assert_eq!(sources.mounts(false).len(), 4);
}

#[cfg(test)]
#[test]
fn an_apps_data_has_a_folder_of_its_own() {
    use std::os::unix::fs::PermissionsExt;
    let home = tempfile::tempdir().unwrap();
    let data = home.path().join("share");
    let dir = app_dir(&data, "notes").unwrap();
    assert_eq!(dir, data.join("notes"));
    assert_eq!(dir.metadata().unwrap().permissions().mode() & 0o777, 0o700);
    std::fs::write(dir.join("a"), "a").unwrap();
    assert!(app_dir(&data, "notes").unwrap().join("a").exists());
    for bad in ["", "..", "a/b"] {
        assert!(app_dir(&data, bad).is_err(), "{bad}");
    }
}
