// SPDX-License-Identifier: LGPL-3.0-or-later
//! A layer surface's kit (VIEW.md "The host", #1296 step 2b): what `nk::Window` is to a window,
//! for a surface of the shell (a panel, Apps, a widget board). It keeps the host and the
//! surface's view, routes the surface's events and its layers' to the view, answers the screen
//! reader, advances the view's motion, lifts a pane onto its own layer, and paints only what
//! changed. The app keeps what is its own: its model, what an activation means, and anything it
//! draws over the view.
use crate::host_view::{Host, HostView, Routed, Takes, ViewId, requests::Transport};
use crate::{Activated, Declaration, Key, Node, ReaderRevision, Rect, TypeScale, ViewState};
use nk_render::Canvas;
use nk_wayland::{Event, Material, Surface};
use std::time::Instant;

type Icons<'a> = &'a mut dyn FnMut(&str, f64) -> Option<std::sync::Arc<nk_icons::Icon>>;

/// One layer surface's view and everything around it (see the module's comment).
pub struct ShellSurface {
    host: Host,
    view: ViewId,
    /// The reader's name for the surface, its tree's root.
    name: String,
    revision: ReaderRevision,
    /// The compositor gave the surface the keyboard: only then does a reader hear it active.
    keyboard: bool,
    /// The view's glass, its lifted pane's taken out while the pane has a layer of its own.
    last: Declaration,
    raster: nk_render::RetainedFrame,
    /// The lifted pane showed nothing yet, or its layer's buffers were both in use: it is
    /// synced again on the next turn.
    pane_due: bool,
    /// What the view takes the pointer across (`show`'s `bounds`): the surface's room, the
    /// reader's extents of its root.
    extent: Rect,
}

impl ShellSurface {
    /// A surface whose view's controls take region ids from `regions`, named `name` for the
    /// reader; its trees are numbered as `revision` says. The view has the keyboard.
    pub fn new(name: impl Into<String>, regions: u32, revision: ReaderRevision) -> Self {
        let mut host = Host::new();
        let view = host.add(HostView::new(regions), Takes::Bounds);
        host.focus(Some(view));
        Self {
            host,
            view,
            name: name.into(),
            revision,
            keyboard: false,
            last: Declaration::default(),
            raster: nk_render::RetainedFrame::default(),
            pane_due: false,
            extent: [0.; 4],
        }
    }

    /// Diagnostic geometry of the surface's view, for the private visual inspector.
    #[cfg(feature = "visual-inspector")]
    pub fn inspection_geometry(&self) -> Option<serde_json::Value> {
        self.host.inspection_view(self.view)
    }

    pub fn host(&self) -> &Host {
        &self.host
    }

    pub fn host_mut(&mut self) -> &mut Host {
        &mut self.host
    }

    /// The surface's view, in its host.
    pub fn view_id(&self) -> ViewId {
        self.view
    }

    pub fn state(&self) -> &ViewState {
        self.host.view(self.view).state()
    }

    pub fn state_mut(&mut self) -> &mut ViewState {
        self.host.view_mut(self.view).state_mut()
    }

    /// The reader's name for the surface (its language changed).
    pub fn set_name(&mut self, name: impl Into<String>) {
        self.name = name.into();
    }

    /// The style the view is laid out and painted in.
    pub fn set_style(&mut self, tokens: crate::Tokens, types: TypeScale, reduced_motion: bool) {
        self.host
            .view_mut(self.view)
            .set_style(tokens, types, reduced_motion);
    }

    pub fn styled(&self) -> bool {
        self.host.view(self.view).tokens().is_some()
    }

    /// Lays `tree` out in `content` at `scale`; the view takes the pointer across `bounds`
    /// (a press beside the content reaches it too). False when the view has no style yet.
    pub fn show(
        &mut self,
        tree: &Node,
        content: Rect,
        bounds: Rect,
        scale: f64,
        text: &mut dyn nk_text::TextBackend,
    ) -> bool {
        let view = self.host.view_mut(self.view);
        let shown = view.show(tree, content, scale, text);
        view.set_bounds(bounds);
        self.extent = bounds;
        shown
    }

    /// Puts the view's pane `key` on a layer of its own over the surface (Apps' search over
    /// the rows scrolling under it). False when the compositor has no layers.
    pub fn lift_pane(&mut self, w: &mut Surface, key: impl Into<Key>) -> nk_wayland::Result<bool> {
        let lifted = self.host.lift_pane(w, self.view, key)?;
        self.pane_due |= lifted;
        Ok(lifted)
    }

    /// The pane back on the surface (its layer failed).
    pub fn lower_pane(&mut self, w: &mut Surface) {
        self.host.lower_pane(w, self.view);
    }

    pub fn pane_layer(&self) -> Option<nk_wayland::LayerId> {
        self.host.pane_layer(self.view)
    }

    /// A surface event for the view: the pointer on the surface or on its lifted pane's
    /// layer, the wheel, keys and typed text; the keyboard coming and going. Where typed text
    /// goes follows, and what changed is drawn again. What it does not take
    /// (`Routed::taken` false) is the app's.
    pub fn event(&mut self, event: &Event, w: &mut Surface) -> Routed {
        self.route(event, w)
    }

    pub(crate) fn route(&mut self, event: &Event, w: &mut dyn Transport) -> Routed {
        let mut r = match event {
            Event::Focus(on) => {
                self.keyboard = *on;
                if !on {
                    self.host.cancel_paste();
                }
                Routed {
                    taken: true,
                    ..Routed::default()
                }
            }
            Event::Layer { id, event } => match self.host.layer_event(*id, event.clone()) {
                Some((v, lifted)) => Routed {
                    taken: true,
                    changed: lifted.changed,
                    text_input: lifted.activated.is_some()
                        || matches!(event, nk_wayland::LayerEvent::Button { .. }),
                    activated: lifted.activated.map(|a| (v, a)),
                    ..Routed::default()
                },
                None => Routed::default(),
            },
            _ => self.host.event(event, Instant::now()),
        };
        if r.activated
            .as_ref()
            .is_some_and(|(id, a)| self.host.view(*id).state().opening_overlay(&a.key))
        {
            r.activated = None;
        }
        let effects = self.dispatch(w);
        r.changed |= effects.changed || effects.rebuild;
        r.text_input |= effects.changed;
        for action in effects.activated {
            if r.activated.is_none() {
                r.activated = Some(action);
            } else {
                r.following.push(action);
            }
        }
        if r.text_input {
            w.text_input(self.host.text_input());
        }
        r
    }

    pub(crate) fn dispatch(&mut self, w: &mut dyn Transport) -> crate::Dispatched {
        let mut effects = self.host.dispatch_with(w);
        // This single-view role has no popup presenter or grab. A trigger must
        // never look like the model selected one of its rows.
        for (_, request) in effects.overlays.drain(..) {
            let kind = match request {
                crate::OverlayRequest::List { .. } => "list",
                crate::OverlayRequest::Popover { .. } => "popover",
            };
            crate::diagnostics::warning(format!("{kind} unavailable on this layer surface"));
        }
        effects
    }

    /// A turn: the reader's requests answered, and the view's motion advanced. What they
    /// activated is the app's; where typed text goes follows.
    pub fn turn(&mut self, w: &mut Surface, text: &mut dyn nk_text::TextBackend) -> Turned {
        let mut out = Turned::default();
        let requests = self.host.reader_requests();
        out.changed = !requests.is_empty();
        for request in requests {
            if let Some((id, Some(a))) = self.host.answer(request)
                && !self.host.view(id).state().opening_overlay(&a.key)
            {
                out.answered.push(a);
            }
            let effects = self.dispatch(w);
            out.answered
                .extend(effects.activated.into_iter().map(|(_, a)| a));
        }
        for (_, ticked) in self.host.tick(text) {
            out.changed = true;
            out.ticked.extend(ticked.activated);
        }
        let effects = self.dispatch(w);
        out.changed |= effects.changed || effects.rebuild;
        out.ticked
            .extend(effects.activated.into_iter().map(|(_, a)| a));
        if out.changed {
            w.set_text_input(self.host.text_input());
        }
        out
    }

    /// An event before the view has it: a press, a key or a scroll quiets the tooltip. True
    /// when it was the tooltip's own popup's, and nobody else's.
    pub fn tooltip_event(&mut self, event: &Event) -> bool {
        let Some(style) = self.host.view(self.view).tokens().map(|t| t.tooltip) else {
            return false;
        };
        self.host.tooltip_turn(event, &style)
    }

    /// The tooltip of what the pointer rests on, or the keyboard reached, opened, moved or
    /// closed (VIEW.md §27): once a turn, and not while the surface says it may not show.
    pub fn sync_tooltip(
        &mut self,
        w: &mut Surface,
        allowed: bool,
        look: &crate::WindowStyle,
        text: &mut dyn nk_text::TextBackend,
    ) {
        self.host.sync_tooltip(w, self.view, allowed, look, text);
    }

    /// Whether anything of the view still moves.
    pub fn animating(&self) -> bool {
        self.host.animating()
    }

    /// How long the surface's loop may sleep: a frame while the view moves, else until its
    /// text cursor next shows or hides or a tooltip falls due.
    pub fn poll_interval_ms(&self) -> u32 {
        if self.animating() {
            return 16;
        }
        let now = Instant::now();
        let tip = self
            .host
            .view(self.view)
            .tokens()
            .and_then(|t| self.host.tooltip_wait(now, &t.tooltip));
        let caret = self.host.caret_deadline(now);
        caret
            .map(|at| at.saturating_duration_since(now))
            .into_iter()
            .chain(tip)
            .map(|d| d.as_millis().clamp(1, 1000) as u32)
            .fold(1000, u32::min)
    }

    /// Hands the reader the view's tree, under a window node with the surface's name.
    pub fn publish(&mut self) {
        let tree = self.semantic_tree();
        self.host.publish(tree, self.revision);
    }

    /// The view's tree under a window node with the surface's name, as wide as its room.
    pub(crate) fn semantic_tree(&mut self) -> nk_a11y::Tree {
        let mut root = nk_a11y::Node::new(ROOT, nk_a11y::Role::Window, self.name.clone());
        root.states.active = self.keyboard;
        let [x, y, width, height] = self.extent;
        root.bounds = nk_a11y::Bounds {
            x,
            y,
            width,
            height,
        };
        self.host.view_mut(self.view).semantics(root, ROOT + 1)
    }

    /// Wakes the surface's loop when the reader asks something.
    pub fn wake_on_reader(&mut self, waker: nk_wayland::Waker) {
        self.host.wake_on_reader(waker);
    }

    /// This turn's frame: the view's glass taken, its lifted pane placed, given its glass
    /// (`glass` turns a frame into a material) and painted when it changed (`shown` false
    /// leaves it empty), and the surface asked to draw again.
    pub fn refresh(
        &mut self,
        w: &mut Surface,
        shown: bool,
        mut glass: impl FnMut(&Declaration) -> Option<Material>,
        icons: Icons<'_>,
    ) -> nk_wayland::Result<()> {
        self.host.place_over(w, self.view, None)?;
        let view = self.host.view_mut(self.view);
        let (Some(tokens), Some(types)) = (view.tokens().cloned(), view.types().cloned()) else {
            return Ok(());
        };
        self.last = view.state_mut().frame(&tokens, Instant::now());
        let look = tokens.with_types(&types);
        let painted = self.host.sync_pane(
            w,
            self.view,
            shown,
            &mut self.last,
            &mut glass,
            |c, state| state.paint_lifted(c, look, icons),
        );
        let over = self
            .host
            .sync_over(w, self.view, &mut glass, |c, state, key| {
                state.paint_over(key, c, look, icons, None)
            });
        w.redraw();
        // Both of the pane's buffers in use: painted again on the next turn.
        self.pane_due = !(painted? && over?);
        Ok(())
    }

    /// Whether the lifted pane waits to be synced again.
    pub fn pane_due(&self) -> bool {
        self.pane_due
    }

    /// The view's glass this turn, the lifted pane's taken out.
    pub fn frame(&self) -> &Declaration {
        &self.last
    }

    /// The surface's frame: the view (its washes too, without the compositor's glass), then
    /// what the app draws over it (`over`), kept from frame to frame so a change repaints only
    /// what it changed.
    pub fn paint(
        &mut self,
        f: &nk_wayland::Frame,
        icons: Icons<'_>,
        over: impl FnOnce(&mut Canvas, &ViewState) -> Result<(), String>,
    ) -> nk_wayland::Result<nk_wayland::Painted> {
        let view = self.host.view(self.view);
        let (Some(tokens), Some(types)) = (view.tokens(), view.types()) else {
            return Ok(self.blank(f));
        };
        let look = tokens.with_types(types);
        let state = view.state();
        let fallback = (!f.material).then_some(&self.last);
        let (pixels, changed) =
            self.raster
                .paint((f.pixel_width, f.pixel_height), f.scale, 0, |c| {
                    state.paint(c, look, icons, fallback)?;
                    over(c, state)
                })?;
        Ok(nk_wayland::Painted::kept(pixels, changed))
    }

    /// An empty frame (the surface shows nothing yet, or no longer); the next frame is
    /// painted whole.
    pub fn blank(&mut self, f: &nk_wayland::Frame) -> nk_wayland::Painted {
        self.raster.reset();
        Canvas::new(f.pixel_width, f.pixel_height, f.scale)
            .finish()
            .into()
    }
}

const ROOT: nk_a11y::NodeId = 1;

/// What a turn of a layer surface did (`ShellSurface::turn`).
#[derive(Debug, Default)]
pub struct Turned {
    /// What the reader's requests activated: no input event behind them, so no serial.
    pub answered: Vec<Activated>,
    /// What the view's motion activated (a toast's time up, a held key repeating).
    pub ticked: Vec<Activated>,
    /// Something shows otherwise: draw again.
    pub changed: bool,
}
