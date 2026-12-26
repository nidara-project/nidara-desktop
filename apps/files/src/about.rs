// SPDX-License-Identifier: GPL-3.0-or-later
//! What there is to know about the files chosen, or about the folder that is open.
use super::{STRINGS, t, tf, tn};
use crate::ops;
use nk::Node;
use nk::files::MimeDb;
use nk::prelude::*;
use std::{
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

/// How many files there are, folders apart, and what they take.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Size {
    pub files: u64,
    pub folders: u64,
    pub bytes: u64,
    /// Some of it could not be looked into.
    pub partly: bool,
}

pub struct About {
    pub paths: Vec<PathBuf>,
    name: String,
    icon: &'static str,
    facts: Vec<(&'static str, String)>,
    /// Once it has been added up.
    pub size: Option<Size>,
    /// Closed before that: the adding up stops.
    pub stop: Arc<AtomicBool>,
}
impl Drop for About {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

impl About {
    /// `kinds` is each path's.
    pub fn new(paths: Vec<PathBuf>, kinds: &[String], mime: &MimeDb) -> Self {
        let mut facts = vec![];
        let (mut name, mut icon) = (tn("selected", paths.len() as u64), "nd-file");
        if let [path] = paths.as_slice() {
            name = match path.file_name() {
                Some(name) => name.to_string_lossy().into_owned(),
                None => path.to_string_lossy().into_owned(),
            };
            let found = path.symlink_metadata().ok();
            let folder = path.is_dir();
            if folder {
                icon = "nd-folder";
            }
            let kind = if folder {
                t("folder").into()
            } else {
                let kind = kinds.first().map_or("", String::as_str);
                mime.description(kind, STRINGS.language())
                    .map_or_else(|| kind.into(), |words| capital(&words))
            };
            facts.push(("kind", kind));
            if let Ok(to) = path.read_link() {
                facts.push(("link_to", to.to_string_lossy().into_owned()));
            }
            let modified = (found.as_ref())
                .and_then(|m| m.modified().ok())
                .and_then(|time| jiff::Timestamp::try_from(time).ok());
            if let Some(stamp) = modified {
                let here = stamp.to_zoned(jiff::tz::TimeZone::system());
                let form = "%Y-%m-%d %H:%M"; // check: allow, the list's own form of a date
                facts.push(("modified", here.strftime(form).to_string()));
            }
            if rustix::fs::access(path, rustix::fs::Access::WRITE_OK).is_err() {
                facts.push(("access", t("read_only").into()));
            }
        }
        // All that is chosen is in one folder; what is in the Trash came from another.
        let origin = paths.first().and_then(|p| ops::origin(p));
        let place = match (&origin, paths.first()) {
            (Some(from), _) if paths.len() == 1 => Some(("came_from", from.parent())),
            (_, Some(path)) => Some(("location", path.parent())),
            _ => None,
        };
        if let Some((what, Some(folder))) = place {
            facts.push((what, folder.to_string_lossy().into_owned()));
        }
        Self {
            paths,
            name,
            icon,
            facts,
            size: None,
            stop: Arc::default(),
        }
    }

    fn size(&self) -> String {
        let Some(size) = self.size else {
            return t("adding_up").into();
        };
        let bytes = nk::files::size_text(size.bytes);
        let mut words = bytes;
        if size.folders > 0 {
            words = tf(
                "size_of",
                &[("size", &words), ("files", &tn("files_in", size.files))],
            );
        }
        if size.partly {
            words = tf("at_least", &[("size", &words)]);
        }
        words
    }

    pub fn form(&self) -> Node {
        let row = |(key, value): (&'static str, String)| -> Node {
            nk::ListRow::new(format!("about/{key}"), t(key))
                .subtitle(value)
                .into()
        };
        let mut facts = self.facts.clone();
        // After what it is, before where.
        facts.insert(facts.len().min(1), ("size", self.size()));
        nk::column![
            nk::row![
                nk::Image::new("about/icon", self.icon, 32.),
                nk::Label::new("about/name", &self.name)
                    .style((nk::Type::Body, nk::Weight::Semibold))
                    .wrap()
                    .grow(),
            ]
            .gap(nk::Space::S3)
            .align(nk::Align::Center),
            nk::Group::new(
                "about/facts",
                nk::Column::new("about/rows", facts.into_iter().map(row).collect()),
            ),
        ]
        .gap(nk::Space::S4)
        .into()
    }
}

/// The system's own words for a kind begin small in many languages.
fn capital(words: &str) -> String {
    let mut letters = words.chars();
    let first = letters.next().into_iter().flat_map(char::to_uppercase);
    first.chain(letters).collect()
}

/// Adds up what `paths` take, going into folders and never through a link.
pub fn add_up(paths: &[PathBuf], stop: &AtomicBool) -> Size {
    let mut size = Size::default();
    let mut left: Vec<PathBuf> = paths.to_vec();
    while let Some(path) = left.pop() {
        if stop.load(Ordering::Relaxed) {
            break;
        }
        match path.symlink_metadata() {
            Ok(m) if m.is_dir() => {
                size.folders += 1;
                size.partly |= !into(&path, &mut left);
            }
            Ok(m) => {
                size.files += 1;
                if m.is_file() {
                    size.bytes += m.len();
                }
            }
            Err(_) => size.partly = true,
        }
    }
    size
}
fn into(folder: &Path, left: &mut Vec<PathBuf>) -> bool {
    let Ok(items) = std::fs::read_dir(folder) else {
        return false;
    };
    let mut all = true;
    for item in items {
        match item {
            Ok(item) => left.push(item.path()),
            Err(_) => all = false,
        }
    }
    all
}

#[test]
fn a_folder_is_added_up_without_going_through_its_links() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir(dir.path().join("in")).unwrap();
    std::fs::write(dir.path().join("in/a"), "12345").unwrap();
    std::fs::write(dir.path().join("b"), "123").unwrap();
    std::os::unix::fs::symlink("/usr", dir.path().join("link")).unwrap();
    let size = add_up(&[dir.path().into()], &AtomicBool::new(false));
    assert_eq!((size.files, size.folders, size.bytes), (3, 2, 8));
    assert!(!size.partly);
    assert!(add_up(&[dir.path().join("gone")], &AtomicBool::new(false)).partly);
}
