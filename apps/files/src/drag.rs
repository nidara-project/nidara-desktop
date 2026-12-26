// SPDX-License-Identifier: GPL-3.0-or-later
//! Files dragged from one folder to another, to a place of the sidebar or of the path, to the
//! Trash, and to and from other apps.
use super::*;
use nk::drag::{Carried, DropAction, Dropped, Over, Take};
use nk::files::{URI_LIST, uri_list, uri_paths};
use std::os::unix::fs::MetadataExt;

/// Says that what is dragged comes from Files, which lets it be moved: from any other app it is
/// only copied.
const OURS: &str = "application/x-nidara-files"; // check: allow, a type and not words

/// Where what is dragged would go.
#[derive(Debug, PartialEq)]
enum Landing {
    Folder(PathBuf),
    Trash,
}

/// Whether all of `paths` are on the disk of `folder`, where they can be moved at no cost.
fn same_disk(paths: &[PathBuf], folder: &Path) -> bool {
    let Ok(there) = folder.metadata().map(|m| m.dev()) else {
        return false;
    };
    (paths.iter()).all(|p| p.symlink_metadata().is_ok_and(|m| m.dev() == there))
}

impl App {
    pub(super) fn carried(&self, from: &Activated) -> Option<Carried> {
        let a_row = from.index().is_some() || self.view == View::Gallery;
        // What is in the Trash goes back with its own command, which knows where to.
        if from.key != self.list_key() || !a_row || self.in_trash() {
            return None;
        }
        let picked: Vec<_> = self.folder.chosen().collect();
        let first = picked.first()?;
        let words = match picked.len() {
            1 => first.name.clone(),
            n => tn("items", n as u64),
        };
        let kind = if first.is_dir { "nd-folder" } else { "nd-file" };
        let uris = uri_list(picked.iter().map(|e| e.path.as_path()));
        Some(
            Carried::new(words)
                .icon(nk::Image::new("carried", &first.icon, 20.).app_theme(kind))
                .offer(URI_LIST, uris.clone())
                .offer(OURS, uris)
                .movable(),
        )
    }

    fn landing(&self, on: &Activated) -> Option<Landing> {
        let index = on.index();
        let here = || {
            self.writable()
                .then(|| Landing::Folder(self.folder.path.clone()))
        };
        if on.key.0.is_empty() || on.key == self.list_key() {
            let row = index.and_then(|i| self.folder.rows.get(i));
            return match row {
                Some(e) if e.is_dir && !self.in_trash() => Some(Landing::Folder(e.path.clone())),
                _ => here(),
            };
        }
        match (on.of()?, index) {
            (Do::Place, Some(i)) => {
                let path = self.places.get(i)?.path()?;
                Some(if path == trash_files(&self.sources) {
                    Landing::Trash
                } else {
                    Landing::Folder(path.to_owned())
                })
            }
            (Do::Breadcrumb, Some(i)) => {
                let path = PathBar::locations(&self.folder.path).into_iter().nth(i)?;
                Some(Landing::Folder(path))
            }
            _ => None,
        }
    }

    /// Moved within a disk and copied to another, or copied when Control says so.
    pub(super) fn take(&self, on: &Activated, over: &Over<'_>) -> Option<Take> {
        if !over.offers(URI_LIST) {
            return None;
        }
        let ours = over.offers(OURS);
        let paths = over.data(URI_LIST).and_then(uri_paths);
        match self.landing(on)? {
            Landing::Trash => ours.then(|| Take::moving(URI_LIST)),
            Landing::Folder(to) => {
                let known = paths.as_deref().unwrap_or_default();
                let into_itself = known.iter().any(|p| ops::within(&to, p));
                let there = known.iter().any(|p| p.parent() == Some(&to));
                if into_itself || (there && !over.copy) {
                    return None;
                }
                Some(if ours && !over.copy && same_disk(known, &to) {
                    Take::moving(URI_LIST)
                } else {
                    Take::copy(URI_LIST)
                })
            }
        }
    }

    pub(super) fn landed(&mut self, on: &Activated, what: &Dropped) -> bool {
        let moves = what.action == DropAction::Move;
        let (Some(landing), Some(from)) = (self.landing(on), uri_paths(&what.data)) else {
            return false;
        };
        match landing {
            Landing::Trash if moves => self.work(Task::Trash {
                from,
                data: self.sources.data.clone(),
            }),
            Landing::Trash => return false,
            // Those of another window are known only now.
            Landing::Folder(to) if moves && same_disk(&from, &to) => {
                self.work(Task::Move { from, to });
            }
            Landing::Folder(to) => self.work(Task::Copy { from, to }),
        }
        true
    }
}
