// SPDX-License-Identifier: LGPL-3.0-or-later
use crate::{
    Request, Result, Tree,
    atspi_backend::{Backend, UpdateError},
};
use std::sync::{Arc, mpsc};
/// Only the app thread mutates widgets. Requests carry the snapshot-bound publication revision,
/// so a queued action cannot target a subtree hidden/rebuilt since it was read.
pub struct Bridge {
    pub requests: mpsc::Receiver<(u64, Request)>,
    /// Sent only after a successful backend update, for application-side barriers.
    pub published: mpsc::Receiver<u64>,
    updates: crate::latest::Sender<(u64, Tree)>,
    status: mpsc::Receiver<Result<()>>,
}
impl Bridge {
    pub fn new(revision: u64, tree: Tree) -> Self {
        Self::spawn(revision, tree, false)
    }

    /// The host polls check and replaces a bridge whose registry is lost.
    pub fn new_with_registry_watch(revision: u64, tree: Tree) -> Self {
        Self::spawn(revision, tree, true)
    }

    fn spawn(revision: u64, tree: Tree, watch_registry: bool) -> Self {
        let (updates, rx) = crate::latest::channel();
        updates
            .send((revision, tree))
            .expect("new snapshot receiver");
        let (actions, requests) = mpsc::channel();
        let (status, check) = mpsc::channel();
        let (published, commits) = mpsc::channel();
        // One marker per update is for the checks that wait on it: a live session would log
        // one per animated frame.
        let trace = std::env::var_os("NK_A11Y_TRACE").is_some();
        std::thread::spawn(move || {
            let run = || -> Result<()> {
                let callback = Arc::new(move |revision, request| {
                    let _ = actions.send((revision, request));
                });
                let (revision, tree) = rx.recv()?;
                let mut backend = Backend::new_versioned(tree.clone(), revision, callback)?;
                let _registry = watch_registry.then(|| backend.watch_registry(status.clone()));
                backend.update_versioned(revision, tree)?;
                let _ = published.send(revision);
                if trace {
                    eprintln!("A11Y_PUBLISHED");
                }
                let _ = status.send(Ok(()));
                let mut last_rejection = None;
                while let Ok((revision, tree)) = rx.recv() {
                    match backend.publish(revision, tree) {
                        Ok(()) => {
                            let _ = published.send(revision);
                            if trace {
                                eprintln!("A11Y_PUBLISHED");
                            }
                        }
                        Err(UpdateError::InvalidTree(error)) => {
                            if last_rejection.as_ref() != Some(&error) {
                                eprintln!("nk-a11y: discarded semantic update: {error}");
                                last_rejection = Some(error);
                            }
                        }
                        Err(UpdateError::Backend(error)) => return Err(error),
                    }
                }
                Ok(())
            };
            if let Err(e) = run() {
                let _ = status.send(Err(e));
            }
        });
        Self {
            requests,
            published: commits,
            updates,
            status: check,
        }
    }
    pub fn update(&self, revision: u64, tree: Tree) -> Result<()> {
        if let Err(error) = self.updates.send((revision, tree)) {
            self.check()?;
            return Err(error);
        }
        Ok(())
    }
    pub fn check(&self) -> Result<()> {
        loop {
            match self.status.try_recv() {
                Ok(Ok(())) => eprintln!("A11Y_READY"),
                Ok(Err(e)) => return Err(e),
                Err(mpsc::TryRecvError::Disconnected) => return Err("AT-SPI worker exited".into()),
                Err(mpsc::TryRecvError::Empty) => return Ok(()),
            }
        }
    }
}
