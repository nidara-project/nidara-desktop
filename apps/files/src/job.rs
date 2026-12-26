// SPDX-License-Identifier: GPL-3.0-or-later
//! Work on files, off the window's thread: one job at a time, in the order asked.
use crate::ops::{self, Away, Work};
use std::{
    io,
    os::unix::fs::MetadataExt,
    path::PathBuf,
    sync::{
        Arc,
        atomic::Ordering,
        mpsc::{self, Receiver},
    },
};

pub enum Task {
    Copy {
        from: Vec<PathBuf>,
        to: PathBuf,
    },
    Move {
        from: Vec<PathBuf>,
        to: PathBuf,
    },
    Trash {
        from: Vec<PathBuf>,
        data: PathBuf,
    },
    Restore(Vec<Away>),
    /// For good, out of the Trash's folders `files`, one for each disk: these, or all there is.
    Erase {
        these: Option<Vec<PathBuf>>,
        files: Vec<PathBuf>,
    },
}

/// What a job left: what it made, where; what went to the Trash or moved; and what stopped it.
#[derive(Default)]
pub struct Outcome {
    pub made: Vec<PathBuf>,
    pub trashed: Vec<Away>,
    pub moved: Vec<Away>,
    pub restored: usize,
    pub erased: usize,
    /// What could not be copied, or moved, while the rest was.
    pub left: Vec<PathBuf>,
    pub moving: bool,
    pub error: Option<Trouble>,
}

pub enum Trouble {
    IntoItself,
    Io(io::Error),
}
impl From<io::Error> for Trouble {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

pub struct Job {
    /// What it is doing, when it can take long: the key of its words. It says how far it is.
    pub doing: Option<&'static str>,
    work: Arc<Work>,
    done: Receiver<Outcome>,
}

impl Job {
    pub fn start(task: Task) -> io::Result<Self> {
        let (send, done) = mpsc::channel();
        let work = Arc::new(Work::default());
        let doing = match task {
            Task::Copy { .. } => Some("copying"),
            Task::Move { .. } => Some("moving"),
            Task::Erase { .. } => Some("erasing"),
            _ => None,
        };
        let theirs = work.clone();
        std::thread::Builder::new()
            .name("files-job".into())
            .spawn(move || {
                let mut outcome = Outcome::default();
                outcome.error = run(task, &theirs, &mut outcome).err();
                let _ = send.send(outcome);
            })?;
        Ok(Self { doing, work, done })
    }

    /// One that ends when the test says so.
    #[cfg(test)]
    pub fn held(doing: &'static str) -> (Self, mpsc::Sender<Outcome>) {
        let (send, done) = mpsc::channel();
        let job = Self {
            doing: Some(doing),
            work: Arc::default(),
            done,
        };
        (job, send)
    }

    /// How much is done, 0 to 1, once it is known how much there is.
    pub fn progress(&self) -> Option<f64> {
        let total = self.work.total.load(Ordering::Relaxed);
        (total > 0).then(|| self.work.done.load(Ordering::Relaxed) as f64 / total as f64)
    }
    pub fn stop(&self) {
        self.work.stop.store(true, Ordering::Relaxed);
    }
    pub fn stopping(&self) -> bool {
        self.work.stop.load(Ordering::Relaxed)
    }
    pub fn poll(&self) -> Option<Outcome> {
        match self.done.try_recv() {
            Ok(outcome) => Some(outcome),
            Err(mpsc::TryRecvError::Empty) => None,
            Err(mpsc::TryRecvError::Disconnected) => Some(Outcome {
                error: Some(io::Error::from(io::ErrorKind::Other).into()),
                ..Default::default()
            }),
        }
    }
}

fn run(task: Task, work: &Work, out: &mut Outcome) -> Result<(), Trouble> {
    match task {
        Task::Copy { from, to } => transfer(from, to, false, work, out),
        Task::Move { from, to } => transfer(from, to, true, work, out),
        Task::Trash { from, data } => {
            for path in from {
                out.trashed.push(ops::trash(&path, &data)?);
            }
            Ok(())
        }
        Task::Restore(items) => {
            for item in &items {
                out.made.push(ops::restore(item)?);
                out.restored += 1;
            }
            Ok(())
        }
        Task::Erase { these, files } => {
            let all = || {
                let mut found = vec![];
                for folder in &files {
                    match std::fs::read_dir(folder) {
                        Ok(items) => {
                            for item in items {
                                found.push(item?.path());
                            }
                        }
                        // The home's is made the first time something goes to it.
                        Err(e) if e.kind() == io::ErrorKind::NotFound => {}
                        Err(e) => return Err(e),
                    }
                }
                Ok::<_, io::Error>(found)
            };
            let these: Vec<PathBuf> = these.map_or_else(all, Ok)?;
            work.total.store(these.len() as u64, Ordering::Relaxed);
            // One that cannot be deleted does not keep the others.
            let mut wrong = None;
            for path in these {
                let folder = files.iter().find(|f| path.parent() == Some(f));
                let erased = folder.ok_or(io::ErrorKind::InvalidInput.into());
                match erased.and_then(|folder| ops::erase(&path, folder)) {
                    Ok(()) => out.erased += 1,
                    Err(e) => wrong = wrong.or(Some(e)),
                }
                work.step(1)?;
            }
            wrong.map_or(Ok(()), |e| Err(e.into()))
        }
    }
}

fn transfer(
    from: Vec<PathBuf>,
    to: PathBuf,
    moves: bool,
    work: &Work,
    out: &mut Outcome,
) -> Result<(), Trouble> {
    if from
        .iter()
        .any(|p| p.symlink_metadata().is_ok_and(|m| m.is_dir()) && ops::within(&to, p))
    {
        return Err(Trouble::IntoItself);
    }
    out.moving = moves;
    let there = to.metadata()?.dev();
    let elsewhere = |p: &PathBuf| p.symlink_metadata().is_ok_and(|m| m.dev() != there);
    let crosses = from.iter().any(elsewhere);
    // Moved within its disk, there is nothing to copy and nothing to measure.
    let read = from.iter().filter(|p| !moves || elsewhere(p));
    let total = read.map(|p| ops::measure(p)).sum();
    work.total.store(total, Ordering::Relaxed);
    for path in from {
        // Cut and pasted where it already is: nothing to do.
        if moves && path.parent() == Some(&to) {
            continue;
        }
        let name = path
            .file_name()
            .ok_or(io::Error::from(io::ErrorKind::InvalidInput))?;
        let target = ops::free_name(&to, name)?;
        if !moves {
            out.left.extend(ops::copy(&path, &target, work)?);
            if target.symlink_metadata().is_ok() {
                out.made.push(target);
            }
        } else if path.symlink_metadata().is_ok() && ops::relocate(&path, &target, work)? {
            out.made.push(target.clone());
            out.moved.push(Away {
                file: target,
                from: path,
            });
        } else {
            out.left.push(path);
        }
    }
    // A stick is pulled out as soon as this says it is done.
    if crosses && !moves {
        ops::settle(&to)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn finish(task: Task) -> Outcome {
        let job = Job::start(task).unwrap();
        loop {
            if let Some(outcome) = job.poll() {
                return outcome;
            }
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
    }

    #[test]
    fn pasting_beside_itself_numbers_it_and_into_itself_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("a");
        std::fs::create_dir(&folder).unwrap();
        std::fs::write(folder.join("f"), "x").unwrap();
        let copy = |to: PathBuf| {
            finish(Task::Copy {
                from: vec![folder.clone()],
                to,
            })
        };
        assert_eq!(copy(dir.path().into()).made, [dir.path().join("a (2)")]);
        assert!(matches!(
            copy(folder.clone()).error,
            Some(Trouble::IntoItself)
        ));
        let moved = finish(Task::Move {
            from: vec![folder.clone()],
            to: dir.path().into(),
        });
        assert!(moved.made.is_empty() && moved.error.is_none() && folder.exists());
        let moved = finish(Task::Move {
            from: vec![folder.join("f")],
            to: dir.path().into(),
        });
        assert_eq!(moved.made, [dir.path().join("f")]);
        // One that is not there any more does not keep the others.
        let moved = finish(Task::Move {
            from: vec![dir.path().join("gone"), dir.path().join("f")],
            to: folder.clone(),
        });
        assert_eq!(moved.left, [dir.path().join("gone")]);
        assert_eq!(moved.made, [folder.join("f")]);
        assert!(moved.error.is_none());
    }
}
