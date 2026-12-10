// SPDX-License-Identifier: LGPL-3.0-or-later
//! A surface's link to the screen reader (AT-SPI), kept by its host (VIEW.md "The host"): what
//! every surface wrote by hand. The app builds the tree; the host publishes it, numbers it,
//! brings it back when the registry is lost, and hands back the requests that are still about
//! the tree the reader saw.
use nk_a11y::{NodeId, Request, Role, Tree, bridge::Bridge};
use nk_wayland::Waker;
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};

/// How long a lost reader link waits before it is made again.
const RETRY: Duration = Duration::from_secs(2);

/// When a published tree outdates the requests made against the one before.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ReaderRevision {
    /// Every tree: a request is only honoured against the last tree published. For a surface
    /// that publishes when what it shows changed.
    #[default]
    Every,
    /// Only a tree of another shape (its nodes, their roles and actions): a surface that
    /// publishes every frame (a name or a value changing) keeps the reader's requests.
    Shape,
}

#[derive(Default)]
pub(crate) struct Reader {
    bridge: Option<Bridge>,
    /// The requests, forwarded through the surface's waker so it handles them at once.
    forwarded: Option<Receiver<(u64, Request)>>,
    waker: Option<Waker>,
    revision: u64,
    retry_at: Option<Instant>,
    shape: Vec<(NodeId, Role, Vec<nk_a11y::Action>)>,
}

impl Reader {
    pub(crate) fn set_waker(&mut self, waker: Waker) {
        self.waker = Some(waker);
    }

    /// A lost link, said once: no tree is published again until the retry is due.
    pub(crate) fn failed(&mut self, now: Instant, error: String) {
        crate::diagnostics::warning(format!("AT-SPI publication unavailable: {error}"));
        self.bridge = None;
        self.forwarded = None;
        self.retry_at = Some(now + RETRY);
    }

    /// Whether a tree published now would reach the reader: false while a lost link waits.
    pub(crate) fn due(&self, now: Instant) -> bool {
        self.retry_at.is_none_or(|at| now >= at)
    }

    /// A lost link's wait is over: publish again even if nothing changed.
    pub(crate) fn retry_due(&self, now: Instant) -> bool {
        self.retry_at.is_some_and(|at| now >= at)
    }

    /// Wait before publishing again, as after a lost link, without a link to drop.
    pub(crate) fn hold(&mut self, now: Instant) {
        if self.bridge.is_none() {
            self.retry_at = Some(now + RETRY);
        }
    }

    pub(crate) fn publish(&mut self, tree: Tree, revision: ReaderRevision) {
        let now = Instant::now();
        if !self.due(now) {
            return;
        }
        self.retry_at = None;
        // The shape is kept whichever way this tree is numbered, so a surface that renews
        // one tree (`Every`) and keeps the next (`Shape`) compares it with the one before.
        let shape: Vec<_> = tree
            .nodes
            .values()
            .map(|n| (n.id, n.role, n.actions.clone()))
            .collect();
        let changed = shape != self.shape;
        self.shape = shape;
        let next = match revision {
            ReaderRevision::Every => true,
            ReaderRevision::Shape => changed,
        };
        if next || self.revision == 0 {
            self.revision += 1;
        }
        match &self.bridge {
            Some(bridge) => {
                // Nothing here waits on a revision being taken in: the marks are dropped.
                while bridge.published.try_recv().is_ok() {}
                if let Err(error) = bridge.update(self.revision, tree) {
                    self.failed(now, error);
                }
            }
            None => {
                let mut bridge = Bridge::new_with_registry_watch(self.revision, tree);
                if let Some(waker) = self.waker.clone() {
                    // Forwarded with the surface's waker, so a request is handled at once.
                    let (requests, rx) = channel();
                    let from = std::mem::replace(&mut bridge.requests, channel().1);
                    let _ = std::thread::Builder::new()
                        .name("nk-reader".into())
                        .spawn(move || {
                            for r in from {
                                if requests.send(r).is_err() || waker.wake().is_err() {
                                    return;
                                }
                            }
                        });
                    self.forwarded = Some(rx);
                }
                self.bridge = Some(bridge);
            }
        }
    }

    /// The requests made against the tree published last; older ones are dropped.
    pub(crate) fn requests(&mut self) -> Vec<Request> {
        self.requests_all()
            .into_iter()
            .filter_map(|(request, current)| current.then_some(request))
            .collect()
    }

    /// Every request, each with whether it was made against the tree published last.
    pub(crate) fn requests_all(&mut self) -> Vec<(Request, bool)> {
        let now = Instant::now();
        if let Some(bridge) = &self.bridge
            && let Err(error) = bridge.check()
        {
            self.failed(now, error);
        }
        let Some(bridge) = &self.bridge else {
            return vec![];
        };
        let from = self.forwarded.as_ref().unwrap_or(&bridge.requests);
        let revision = self.revision;
        from.try_iter()
            .map(|(r, request)| (request, r == revision))
            .collect()
    }
}
