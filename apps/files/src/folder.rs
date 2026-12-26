// SPDX-License-Identifier: GPL-3.0-or-later
//! The folder that is open: what is in it, what is picked, and the folders before and after it.
use nk::files::{Entry, Listing, MimeDb, Options, Sort};
use std::{
    collections::BTreeSet,
    path::{Path, PathBuf},
    sync::Arc,
    time::{Instant, SystemTime},
};

/// How often the folder is looked at for what others changed in it.
const LOOK: std::time::Duration = std::time::Duration::from_secs(1);

pub struct Folder {
    pub path: PathBuf,
    /// Another folder, another list: it starts at its top.
    pub generation: u64,
    pub options: Options,
    /// A folder that hides nothing: the Trash, where what is hidden would be deleted unseen.
    whole: PathBuf,
    /// The folders shown with `whole` as if they were one: the other disks' Trash.
    pub beside: Box<dyn Fn() -> Vec<PathBuf>>,
    pub query: String,
    /// The names in sight: those the search finds, all of them without one.
    pub rows: Vec<Entry>,
    pub cursor: Option<PathBuf>,
    pub anchor: Option<PathBuf>,
    pub picked: BTreeSet<PathBuf>,
    /// Picked when the reading that shows them is done: what was just made, pasted or left.
    next: Vec<PathBuf>,
    pub back: Vec<PathBuf>,
    pub forward: Vec<PathBuf>,
    mime: Arc<MimeDb>,
    entries: Vec<Entry>,
    listings: Vec<Listing>,
    /// The first reading of this folder: rows appear as they come. Later ones replace them whole.
    fresh: bool,
    failed: bool,
    seen: Seen,
    looked: Instant,
}

/// The folders read, each with when it last changed.
type Seen = Vec<(PathBuf, Option<SystemTime>)>;

fn changed_at(path: &Path) -> Option<SystemTime> {
    path.metadata().and_then(|m| m.modified()).ok()
}

impl Folder {
    pub fn new(path: PathBuf, whole: PathBuf, mime: Arc<MimeDb>) -> Self {
        let mut folder = Self {
            path,
            generation: 0,
            options: Options::default(),
            whole,
            beside: Box::new(Vec::new),
            query: String::new(),
            rows: vec![],
            cursor: None,
            anchor: None,
            picked: BTreeSet::new(),
            next: vec![],
            back: vec![],
            forward: vec![],
            mime,
            entries: vec![],
            listings: vec![],
            fresh: true,
            failed: false,
            seen: vec![],
            looked: Instant::now(),
        };
        folder.read();
        folder
    }

    fn now(&self) -> Seen {
        let mut folders = vec![self.path.clone()];
        if self.path == self.whole {
            folders.extend((self.beside)());
        }
        let changed = |path: PathBuf| (path.clone(), changed_at(&path));
        folders.into_iter().map(changed).collect()
    }

    fn read(&mut self) {
        self.seen = self.now();
        self.looked = Instant::now();
        let mut options = self.options.clone();
        options.show_hidden |= self.path == self.whole;
        self.listings = (self.seen.iter())
            .filter_map(|(path, _)| {
                Listing::start(path.clone(), options.clone(), self.mime.clone()).ok()
            })
            .collect();
        self.failed = self.listings.is_empty();
    }

    fn turn_to(&mut self, path: PathBuf) {
        self.path = path;
        self.generation += 1;
        self.fresh = true;
        self.query.clear();
        self.entries.clear();
        self.rows.clear();
        self.next.clear();
        self.clear_picked();
        self.read();
    }

    /// To another folder, by the person's hand: remembered for back.
    pub fn go(&mut self, path: PathBuf) {
        if path == self.path {
            return self.refresh();
        }
        self.back.push(self.path.clone());
        self.forward.clear();
        self.turn_to(path);
    }

    pub fn step(&mut self, back: bool) {
        let (from, to) = if back {
            (&mut self.back, &mut self.forward)
        } else {
            (&mut self.forward, &mut self.back)
        };
        if let Some(path) = from.pop() {
            to.push(self.path.clone());
            self.turn_to(path);
        }
    }

    /// Reads it again and keeps what is picked and where the list is.
    pub fn refresh(&mut self) {
        self.read();
    }

    pub fn loading(&self) -> bool {
        self.fresh && self.busy()
    }
    pub fn busy(&self) -> bool {
        !self.listings.is_empty()
    }
    pub fn failed(&self) -> bool {
        self.failed
    }

    /// Takes what has been read; true when the rows changed.
    pub fn poll(&mut self) -> bool {
        if self.listings.is_empty() {
            if self.looked.elapsed() >= LOOK {
                self.looked = Instant::now();
                if self.now() != self.seen {
                    self.read();
                }
            }
            return false;
        }
        let mut news = false;
        for listing in &mut self.listings {
            while listing.poll() {
                news = true;
            }
        }
        let done = !self.listings.iter().any(Listing::loading);
        if !news || !(done || self.fresh) {
            return false;
        }
        self.entries = (self.listings.iter())
            .flat_map(|l| l.entries().iter().cloned())
            .collect();
        if self.listings.len() > 1 {
            self.options.sort(&mut self.entries);
        }
        self.failed = self.listings.iter().all(|l| l.error().is_some());
        if done {
            self.listings.clear();
            self.fresh = false;
        }
        self.sift();
        if done && !self.next.is_empty() {
            let next = std::mem::take(&mut self.next);
            self.pick_paths(next);
            self.sift();
        }
        true
    }

    /// The rows the search leaves, and what is picked among them.
    fn sift(&mut self) {
        let query = self.query.trim().to_lowercase();
        self.rows = self
            .entries
            .iter()
            .filter(|e| query.is_empty() || e.name.to_lowercase().contains(&query))
            .cloned()
            .collect();
        if self.fresh {
            return;
        }
        let rows: BTreeSet<_> = self.rows.iter().map(|e| &e.path).collect();
        self.picked.retain(|p| rows.contains(p));
        for one in [&mut self.cursor, &mut self.anchor] {
            one.take_if(|p| !rows.contains(p));
        }
    }

    pub fn search(&mut self, query: String) {
        self.query = query;
        self.sift();
    }

    pub fn sort(&mut self, sort: Sort) {
        // The same one again: the other way round.
        let same = std::mem::discriminant(&sort) == std::mem::discriminant(&self.options.sort);
        self.options.descending = same && !self.options.descending;
        self.options.sort = sort;
        self.read();
    }

    pub fn show_hidden(&mut self, on: bool) {
        self.options.show_hidden = on;
        self.read();
    }

    pub fn position(&self, path: Option<&PathBuf>) -> Option<usize> {
        self.rows.iter().position(|e| Some(&e.path) == path)
    }

    pub fn pick(&mut self, cursor: usize, anchor: usize, indices: BTreeSet<usize>) {
        let path = |i: usize| self.rows.get(i).map(|e| e.path.clone());
        (self.cursor, self.anchor) = (path(cursor), path(anchor));
        self.picked = indices.into_iter().filter_map(path).collect();
    }

    pub fn pick_paths(&mut self, paths: impl IntoIterator<Item = PathBuf>) {
        self.picked = paths.into_iter().collect();
        self.cursor = self.picked.first().cloned();
        self.anchor = self.cursor.clone();
    }

    pub fn pick_next(&mut self, paths: Vec<PathBuf>) {
        self.next = paths;
    }

    pub fn clear_picked(&mut self) {
        self.pick_paths([]);
    }

    /// What is picked, in the order it is shown.
    pub fn chosen(&self) -> impl Iterator<Item = &Entry> {
        self.rows.iter().filter(|e| self.picked.contains(&e.path))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wait(folder: &mut Folder) {
        while folder.busy() {
            folder.poll();
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
    }
    fn names(folder: &Folder) -> Vec<&str> {
        folder.rows.iter().map(|e| e.name.as_str()).collect()
    }

    #[test]
    fn a_folder_read_again_keeps_what_is_picked_and_still_there() {
        let dir = tempfile::tempdir().unwrap();
        for name in ["a", "b", "c", ".hidden"] {
            std::fs::write(dir.path().join(name), name).unwrap();
        }
        let mut f = Folder::new(
            dir.path().into(),
            PathBuf::new(),
            Arc::new(MimeDb::load([""; 0])),
        );
        wait(&mut f);
        assert_eq!(names(&f), ["a", "b", "c"]);
        f.pick(1, 0, [0, 1].into());
        std::fs::remove_file(dir.path().join("a")).unwrap();
        f.refresh();
        assert_eq!(
            names(&f),
            ["a", "b", "c"],
            "the old rows until the new ones are whole"
        );
        wait(&mut f);
        assert_eq!(names(&f), ["b", "c"]);
        assert_eq!(
            f.chosen().map(|e| e.name.as_str()).collect::<Vec<_>>(),
            ["b"]
        );
        f.show_hidden(true);
        wait(&mut f);
        assert_eq!(names(&f), [".hidden", "b", "c"]);
        f.search("C".into());
        assert_eq!(names(&f), ["c"]);
        assert_eq!(f.chosen().count(), 0);
    }

    #[test]
    fn back_and_forward_go_through_the_folders() {
        let dir = tempfile::tempdir().unwrap();
        let inside = dir.path().join("in");
        std::fs::create_dir(&inside).unwrap();
        let mut f = Folder::new(
            dir.path().into(),
            PathBuf::new(),
            Arc::new(MimeDb::load([""; 0])),
        );
        f.go(inside.clone());
        f.step(true);
        assert_eq!(f.path, dir.path());
        f.step(true);
        assert_eq!(f.path, dir.path());
        f.step(false);
        assert_eq!(f.path, inside);
        f.go(dir.path().join("gone"));
        wait(&mut f);
        assert!(f.failed() && f.rows.is_empty());
    }
}
