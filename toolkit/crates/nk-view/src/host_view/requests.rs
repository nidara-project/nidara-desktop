// SPDX-License-Identifier: LGPL-3.0-or-later
//! Finish a component turn on its originating view, for every surface role (#1296).
use super::{Host, ViewId};
use crate::components::{HostRequest, ListSpec, ReplyTarget, Request};
use crate::{Activated, Key, ViewState, diagnostics::warning};
use nk_wayland::{Result, Surface, TextInput};

/// Only effects which depend on the surface's placement, grab and style leave the host.
pub enum OverlayRequest {
    List { owner: Key, list: Box<ListSpec> },
    Popover { owner: Key },
}

/// The surface routes actions to their models and presents or explicitly declines overlays.
#[derive(Default)]
#[must_use]
pub struct Dispatched {
    pub activated: Vec<(ViewId, Activated)>,
    pub overlays: Vec<(ViewId, OverlayRequest)>,
    pub changed: bool,
    /// Rebuild the model after applying the actions. Reconciliation acknowledges the request.
    pub rebuild: bool,
}

pub(crate) trait Transport {
    fn copy(&mut self, text: String) -> Result<()>;
    fn paste(&mut self) -> Result<u64>;
    fn text_input(&mut self, input: TextInput);
    /// Hand `uri` to the desktop to open; it returns at once and never waits for the bus.
    fn open_uri(&mut self, uri: String) -> Result<()>;
}

impl Transport for Surface {
    fn copy(&mut self, text: String) -> Result<()> {
        self.try_copy(text)
    }
    fn paste(&mut self) -> Result<u64> {
        self.request_paste()
    }
    fn text_input(&mut self, input: TextInput) {
        self.set_text_input(input);
    }
    fn open_uri(&mut self, uri: String) -> Result<()> {
        if nk_platform::open_uri::scheme(&uri).is_none() {
            return Err(format!("not an absolute address: {uri:?}"));
        }
        std::thread::Builder::new()
            .name("nk-open-uri".into())
            .spawn(move || {
                if let Err(e) = nk_platform::open_uri::open_uri(&uri) {
                    warning(format!("the link was not opened: {e}"));
                }
            })
            .map(drop)
            .map_err(|e| format!("the link was not opened: {e}"))
    }
}

/// The lock screen supplies a redacted IME context of its own. No clipboard
/// transport is lent to components on this surface.
struct Locked;

impl Transport for Locked {
    fn copy(&mut self, _: String) -> Result<()> {
        Err("clipboard disabled on lock surfaces".into())
    }
    fn paste(&mut self) -> Result<u64> {
        Err("clipboard disabled on lock surfaces".into())
    }
    fn text_input(&mut self, _: TextInput) {
        warning("custom text input disabled on lock surfaces".into());
    }
    fn open_uri(&mut self, _: String) -> Result<()> {
        Err("links disabled on lock surfaces".into())
    }
}

const MAX_PASSES: usize = 8;

impl Host {
    /// Drain all views after input, reader requests and layout. The app supplies the
    /// model for a rebuild, never the clipboard destination or a component reply.
    pub fn dispatch(&mut self, surface: &mut Surface) -> Dispatched {
        self.dispatch_with(surface)
    }

    /// The lock role has no clipboard. Its surface sets only its own password IME context.
    /// After each requested layout, dispatch again until `rebuild` is false.
    pub fn dispatch_locked(&mut self) -> Dispatched {
        self.paste = None;
        let mut out = self.dispatch_with(&mut Locked);
        let retry = self.locked_rebuilds.retry(out.rebuild, Convergence::warn);
        if out.rebuild && !retry {
            self.clear_rebuilds();
            out.rebuild = false;
        }
        out
    }

    pub(crate) fn dispatch_with(&mut self, io: &mut dyn Transport) -> Dispatched {
        let mut out = Dispatched::default();
        for index in 0..self.views.len() {
            let id = ViewId(index);
            let mut requests = self.view_mut(id).state_mut().take_host_requests();
            if !self.shown(id) {
                continue;
            }
            // A response can itself ask for focus, another response or a rebuild.
            for _ in 0..MAX_PASSES {
                if requests.is_empty() {
                    break;
                }
                for request in requests {
                    self.dispatch_one(id, request, io, &mut out);
                }
                requests = self.view_mut(id).state_mut().take_host_requests();
            }
            if !requests.is_empty() {
                warning("component requests did not converge".into());
            }
            let slot = &mut self.views[index];
            out.rebuild |= retain_rebuilds(slot.view.state(), &mut slot.rebuilds);
        }
        out
    }

    fn dispatch_one(
        &mut self,
        id: ViewId,
        request: HostRequest,
        io: &mut dyn Transport,
        out: &mut Dispatched,
    ) {
        match request {
            HostRequest::Respond { owner, request } => {
                let state = self.view_mut(id).state_mut();
                if let Some(a) = state.respond(&owner, request)
                    && !state.opening_overlay(&a.key)
                {
                    out.activated.push((id, a));
                }
                out.changed = true;
            }
            HostRequest::Focus { owner } => {
                let state = self.view_mut(id).state_mut();
                state.focus_automatically(&owner);
                if state.focus() == Some(&owner) {
                    self.focus(Some(id));
                    out.changed = true;
                }
            }
            HostRequest::Rebuild { target } => self.views[id.0].rebuilds.push(target),
            HostRequest::OpenList { owner, list } => out
                .overlays
                .push((id, OverlayRequest::List { owner, list })),
            HostRequest::OpenPopover { owner } => {
                out.overlays.push((id, OverlayRequest::Popover { owner }))
            }
            HostRequest::Copy { text } => {
                if let Err(e) = io.copy(text) {
                    warning(format!("copy refused: {e}"));
                }
            }
            HostRequest::Cut { text, target } => {
                if self.focused() != Some(id) || !self.view(id).state().can_reply(&target) {
                    return;
                }
                if let Err(e) = io.copy(text) {
                    warning(format!("cut refused: {e}"));
                    return;
                }
                if let Some(a) = self
                    .view_mut(id)
                    .state_mut()
                    .reply(&target, Request::CutAccepted)
                {
                    out.activated.push((id, a));
                }
                out.changed = true;
            }
            HostRequest::Paste { target } => {
                if self.focused() != Some(id) || !self.view(id).state().can_reply(&target) {
                    return;
                }
                self.paste = match io.paste() {
                    Ok(wire) => Some((wire, id, target)),
                    Err(e) => {
                        warning(format!("paste refused: {e}"));
                        None
                    }
                };
            }
            HostRequest::TextInput { input } => io.text_input(input),
            HostRequest::OpenUri { uri } => {
                if let Err(e) = io.open_uri(uri) {
                    warning(format!("link refused: {e}"));
                }
            }
        }
    }

    pub(crate) fn cancel_paste(&mut self) {
        self.paste = None;
    }

    pub(crate) fn paste_reply(
        &mut self,
        wire: u64,
        text: Option<&str>,
    ) -> Option<(ViewId, Activated)> {
        let (_, id, target) = self.paste.take_if(|(request, _, _)| *request == wire)?;
        if self.focused() != Some(id) || !self.shown(id) {
            return None;
        }
        let state = self.view_mut(id).state_mut();
        let a = state.reply(&target, Request::Paste(text?.into()))?;
        Some((id, a))
    }

    pub(crate) fn has_rebuilds(&self) -> bool {
        self.views.iter().any(|slot| !slot.rebuilds.is_empty())
    }

    pub(crate) fn clear_rebuilds(&mut self) {
        for slot in &mut self.views {
            slot.rebuilds.clear();
        }
    }
}

/// Bounded owner work. A stalled builder keeps the last committed view and logs once.
#[derive(Default)]
pub(crate) struct Convergence {
    retries: usize,
    warned: bool,
}
impl Convergence {
    fn warn() {
        eprintln!("nk-view: component rebuild did not converge; keeping the last built view")
    }

    fn can_retry(&self) -> bool {
        self.retries + 1 < MAX_PASSES
    }

    /// Also used by owners that must release the host between layout passes.
    fn retry(&mut self, pending: bool, warn: impl FnOnce()) -> bool {
        if pending && self.can_retry() {
            self.retries += 1;
            return true;
        }
        self.retries = 0;
        if pending && !self.warned {
            warn();
            self.warned = true;
        }
        false
    }

    pub(crate) fn run(&mut self, pass: impl FnMut(bool) -> Result<bool>) -> Result<()> {
        self.drive(pass, Self::warn)
    }

    fn drive(
        &mut self,
        mut pass: impl FnMut(bool) -> Result<bool>,
        mut warn: impl FnMut(),
    ) -> Result<()> {
        self.retries = 0;
        loop {
            let pending = pass(self.can_retry())?;
            if !self.retry(pending, &mut warn) {
                return Ok(());
            }
        }
    }
}

// A callback is acknowledged only when reconciliation retires its exact target.
// Taking it out of the host queue alone is not evidence that the builder handled it.
pub(crate) fn retain_rebuilds(state: &ViewState, requests: &mut Vec<ReplyTarget>) -> bool {
    let mut live = Vec::new();
    for target in std::mem::take(requests) {
        if state.pending_rebuild(&target) && !live.contains(&target) {
            live.push(target);
        }
    }
    *requests = live;
    !requests.is_empty()
}

#[cfg(test)]
mod convergence_tests {
    use super::*;
    #[test]
    fn settled_turn_does_not_rebuild_and_converging_turn_stops_at_once() {
        let mut c = Convergence::default();
        let mut commits = 0;
        let mut builds = 0;
        c.run(|again| {
            commits += 1;
            if commits == 1 {
                assert!(again);
                builds += 1;
                Ok(true)
            } else {
                Ok(false)
            }
        })
        .unwrap();
        assert_eq!((commits, builds), (2, 1));
        assert!(!c.warned);
        c.run(|_| Ok(false)).unwrap();
        assert!(!c.warned);
    }
    #[test]
    fn nonconvergence_keeps_last_commit_without_rebuilding_an_uncommitted_page() {
        let mut c = Convergence::default();
        let mut commits = 0;
        let mut builds = 0;
        let mut painted = 0;
        c.run(|again| {
            commits += 1;
            painted = builds;
            if again {
                builds += 1;
            }
            Ok(true)
        })
        .unwrap();
        assert_eq!((commits, builds, painted), (8, 7, 7));
        assert!(c.warned);
        let mut warnings = 0;
        let mut once = Convergence::default();
        for _ in 0..3 {
            once.drive(|_| Ok(true), || warnings += 1).unwrap();
        }
        once.drive(|_| Ok(false), || warnings += 1).unwrap();
        once.drive(|_| Ok(true), || warnings += 1).unwrap();
        assert_eq!(warnings, 1);
        c.run(|_| Ok(false)).unwrap();
        assert!(c.warned, "do not log every stalled episode");
    }
    #[test]
    fn transport_error_is_preserved() {
        let mut c = Convergence::default();
        let mut calls = 0;
        let error = c
            .run(|_| {
                calls += 1;
                Err("transport failed".into())
            })
            .unwrap_err();
        assert_eq!(calls, 1);
        assert_eq!(error.to_string(), "transport failed");
        assert!(!c.warned);
    }
}

#[cfg(test)]
mod tests {
    use super::{Locked, Transport};

    #[test]
    fn a_lock_surface_opens_no_link() {
        assert!(Locked.open_uri("https://nidara.org".into()).is_err());
    }
}
