// SPDX-License-Identifier: LGPL-3.0-or-later
//! One view on a surface (VIEW.md "The host", #1296 step 2): a tree laid out in a rect of the
//! surface, with its motion, input, reader nodes, glass and paint. What each panel of the shell
//! wrote by hand around a `ViewState` (the banners, the notification centre…) is here once:
//! an app gives the view a tree, a rect and its style, and acts on the activations it reports.
//!
//! A surface may carry several views (the bar's carries the row and every panel, commandment
//! 5): each has its own region range and semantic ids, so they never collide, and its own
//! rebuilds, so one view's model changing does not lay out the others.
use crate::state::{Activated, Declaration, KeyInput, ScrollBy, Ticked, ViewState};
use crate::tokens::Tokens;
use crate::transition::TransitionState;
use crate::{Key, Node, Rect, TypeScale, What};
use nk_render::Canvas;
use nk_wayland::{
    Group, LayerEvent, LayerId, Material, Pane, Shadow, StateRegion, Surface, Tone, Veil,
};
use std::{collections::HashMap, sync::Arc, time::Instant};

pub(crate) mod requests;

pub struct HostView {
    state: ViewState,
    /// The view's tokens and type scale, loaded together; nothing is laid out without both.
    style: Option<(Tokens, TypeScale)>,
    /// The view's rect on its surface.
    bounds: Rect,
    /// What the last painted frame declared: `glass` reads it after `paint`.
    last: Declaration,
    /// Which control each published semantic id is.
    ids: HashMap<u64, Key>,
}

impl HostView {
    /// A view whose controls' region ids start at `regions`, clear of every other view's on
    /// the same surface.
    pub fn new(regions: u32) -> Self {
        Self {
            state: ViewState::new(regions),
            style: None,
            bounds: [0.; 4],
            last: Declaration::default(),
            ids: HashMap::new(),
        }
    }

    /// The style the view is laid out and painted in, and whether motion is reduced.
    pub fn set_style(&mut self, tokens: Tokens, types: TypeScale, reduced_motion: bool) {
        self.style = Some((tokens, types));
        self.state.set_reduced_motion(reduced_motion);
    }

    /// Drops the style (it could not be read): the view shows nothing until it has one.
    pub fn clear_style(&mut self) {
        self.style = None;
    }

    pub fn tokens(&self) -> Option<&Tokens> {
        self.style.as_ref().map(|(t, _)| t)
    }

    pub fn types(&self) -> Option<&TypeScale> {
        self.style.as_ref().map(|(_, t)| t)
    }

    /// Lays `tree` out in `bounds` at `scale`. False when the view has no style yet.
    pub fn show(
        &mut self,
        tree: &Node,
        bounds: Rect,
        scale: f64,
        text: &mut dyn nk_text::TextBackend,
    ) -> bool {
        self.bounds = bounds;
        let Some((tokens, types)) = self.style.as_ref() else {
            return false;
        };
        self.state.layout_in(
            tree,
            bounds,
            scale,
            tokens.with_types(types),
            text,
            Instant::now(),
        );
        true
    }

    /// Where the view is, without laying it out again: for a view laid out on its own state
    /// (a list measured to its rows).
    pub fn set_bounds(&mut self, bounds: Rect) {
        self.bounds = bounds;
    }

    /// Lays `tree` out at its natural size, its top edge at `at.1` and centred on `at.0`,
    /// moved sideways only as far as keeps it inside `room` (left, right): a panel under
    /// what opened it, the host deciding where it goes and the panel never computing a rect.
    /// As wide as `room` at most. False when the view has no style yet.
    pub fn show_under(
        &mut self,
        tree: &Node,
        at: (f64, f64),
        room: (f64, f64),
        scale: f64,
        text: &mut dyn nk_text::TextBackend,
    ) -> bool {
        let Some((tokens, types)) = self.style.as_ref() else {
            return false;
        };
        let look = tokens.with_types(types);
        let span = (room.1 - room.0).max(1.);
        let now = Instant::now();
        // Measured on a state of its own: measuring in the view's would move its panes, and
        // they would slide from there.
        let mut probe = ViewState::new(0);
        probe.layout_in(tree, [room.0, at.1, span, 1.], scale, look, text, now);
        let width = probe.natural_size(text).0.clamp(1., span);
        probe.layout_in(tree, [room.0, at.1, width, 1.], scale, look, text, now);
        let height = probe.natural_size(text).1.max(1.);
        // On a device pixel, where its panes land: an odd width would leave it half a one off.
        let x = ((at.0 - width / 2.) * scale).round() / scale;
        let x = x.clamp(room.0, (room.1 - width).max(room.0));
        self.show(tree, [x, at.1, width, height], scale, text)
    }

    pub fn bounds(&self) -> Rect {
        self.bounds
    }

    /// The view's state, for what is particular to one view (a list's window, a cascade).
    pub fn state(&self) -> &ViewState {
        &self.state
    }

    pub fn state_mut(&mut self) -> &mut ViewState {
        &mut self.state
    }

    /// A frame of motion; Some when anything moved.
    pub fn tick(&mut self, text: &mut dyn nk_text::TextBackend) -> Option<Ticked> {
        let (tokens, types) = self.style.as_ref()?;
        let blinked = self.state.blink_caret(Instant::now());
        (blinked || self.state.animating()).then(|| {
            self.state
                .tick(tokens.with_types(types), text, Instant::now())
        })
    }

    pub fn animating(&self) -> bool {
        self.state.animating()
    }

    /// Each pane the view placed, by its key: what takes the pointer on the surface.
    pub fn panes(&self) -> impl Iterator<Item = (&Key, Rect)> {
        self.state
            .placed()
            .iter()
            .filter(|p| matches!(p.what, What::Pane(_)))
            .map(|p| (&p.key, p.rect))
    }

    /// Whether `p` is over one of the view's panes, which take the pointer; the gaps between
    /// them do not.
    pub fn takes_pointer(&self, p: (f64, f64)) -> bool {
        self.panes().any(|(_, r)| inside(r, p))
    }

    pub fn key(&mut self, k: KeyInput) -> Option<Activated> {
        self.state.key(k)
    }

    pub fn scroll(&mut self, by: ScrollBy) -> bool {
        self.state.scroll(by)
    }

    /// The focus leaves the view.
    pub fn blur(&mut self) {
        self.state.blur();
    }

    /// The kit's paint of the view. Declares this frame's panes and regions (`glass` reads
    /// them), and without the material protocol paints the washes too (D5).
    pub fn paint(
        &mut self,
        c: &mut Canvas,
        icons: &mut dyn FnMut(&str, f64) -> Option<Arc<nk_icons::Icon>>,
        material: bool,
    ) -> Result<(), String> {
        let Some((tokens, types)) = self.style.as_ref() else {
            return Ok(());
        };
        self.last = self.state.frame(tokens, Instant::now());
        self.state.paint(
            c,
            tokens.with_types(types),
            icons,
            (!material).then_some(&self.last),
        )
    }

    /// `paint`, with the pictures (`nk::Image::picture`) and application icons `glyphs`
    /// holds as well as its interface glyphs: what a surface that is not a `Window` supplies
    /// itself (the bar's launcher and tray pictures).
    pub fn paint_with_glyphs(
        &mut self,
        c: &mut Canvas,
        glyphs: &mut crate::Glyphs,
        material: bool,
    ) -> Result<(), String> {
        let Some((tokens, types)) = self.style.as_ref() else {
            return Ok(());
        };
        self.last = self.state.frame(tokens, Instant::now());
        self.state.paint_with_glyphs(
            c,
            tokens.with_types(types),
            glyphs,
            (!material).then_some(&self.last),
            false,
        )
    }

    /// What the last painted frame declared.
    pub fn frame(&self) -> &Declaration {
        &self.last
    }

    /// Declares this frame's panes and regions without painting it: what `paint` would give
    /// `glass`, for a check that has no canvas.
    pub fn declare(&mut self) -> &Declaration {
        if let Some((tokens, _)) = self.style.as_ref() {
            self.last = self.state.frame(tokens, Instant::now());
        }
        &self.last
    }

    /// The panes and regions for the compositor, from the frame `paint` declared.
    pub fn glass(&self, tone: Tone, shadow: Shadow) -> (Vec<Group>, Vec<StateRegion>) {
        (self.last.groups(tone, shadow), self.last.states.clone())
    }

    /// The first pane the last frame declared.
    pub fn first_pane(&self) -> Option<Pane> {
        self.last.panes.first().map(|p| p.pane)
    }

    /// The view's nodes for a reader, under `root`; its ids start at `first_id`.
    pub fn semantics(&mut self, root: nk_a11y::Node, first_id: u64) -> nk_a11y::Tree {
        let tree = self.state.semantics(root, first_id);
        self.ids = self.state.semantic_keys();
        tree
    }

    /// The control a published semantic id names.
    pub fn key_of(&self, id: u64) -> Option<&Key> {
        self.ids.get(&id)
    }

    /// Whether a semantic id is one of the view's controls.
    pub fn knows(&self, id: u64) -> bool {
        self.ids.contains_key(&id)
    }

    /// A reader's request on one of the view's controls: None when the id is not the view's;
    /// else what an activation asks for, if anything.
    pub fn request(&mut self, id: u64, activate: bool) -> Option<Option<Activated>> {
        let key = self.ids.get(&id)?.clone();
        Some(self.state.request(&key, activate))
    }
}

fn inside(r: Rect, (x, y): (f64, f64)) -> bool {
    x >= r[0] && x < r[0] + r[2] && y >= r[1] && y < r[1] + r[3]
}

fn intersect(a: Rect, b: Rect) -> Option<Rect> {
    let (x0, y0) = (a[0].max(b[0]), a[1].max(b[1]));
    let (x1, y1) = (
        (a[0] + a[2]).min(b[0] + b[2]),
        (a[1] + a[3]).min(b[1] + b[3]),
    );
    (x1 > x0 && y1 > y0).then_some([x0, y0, x1 - x0, y1 - y0])
}

/// A view of a `Host`, in the order it was added: later views are over earlier ones.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ViewId(usize);

/// How a view takes the pointer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Takes {
    /// Only on its panes: the gaps between cards let the pointer through.
    Panes,
    /// Anywhere in its bounds: a panel that is one piece.
    Bounds,
    /// Nowhere: what is under it takes the pointer. A reader still reaches its controls.
    Nothing,
}

struct Slot {
    view: HostView,
    rebuilds: Vec<crate::components::ReplyTarget>,
    shown: bool,
    takes: Takes,
    /// Where the view is seen, when less than its bounds (a list scrolled in a viewport):
    /// outside it the view takes no pointer, unless a press began in it.
    clip: Option<Rect>,
    /// The layer of the surface it is drawn on, over the surface's content, when lifted.
    lift: Option<Lift>,
    /// The layer one pane of it is drawn on, when only that pane is lifted (`Host::lift_pane`).
    pane: Option<PaneLift>,
    /// The layers its panes over the surface's own content are drawn on (`Host::place_over`).
    over: Vec<OverPane>,
    /// The layer all of it is drawn on, laid out where it is on the surface (`Host::float`).
    float: Option<Float>,
    /// Where it is in its appearing (a panel growing in, or fading out after it was hidden),
    /// about its pivot: what its paint and its glass are moved by.
    appear: Option<(TransitionState, (f64, f64))>,
    /// Open as a transient thing (a panel, a menu): the host holds the focus grab for it.
    transient: bool,
}

/// What a surface's views declare to the compositor together: their glass, the washes on it
/// and the veils under it, bottom to top (`Host::glass`).
#[derive(Clone, Debug, Default)]
pub struct ViewGlass {
    pub groups: Vec<Group>,
    pub states: Vec<StateRegion>,
    pub veils: Vec<Veil>,
}

impl ViewGlass {
    pub fn new(groups: Vec<Group>, states: Vec<StateRegion>) -> Self {
        Self {
            groups,
            states,
            veils: vec![],
        }
    }
}

/// A whole view on a layer of its own, laid out where it is on the surface (`Host::float`).
struct Float {
    layer: LayerId,
    /// Where the layer is on the surface.
    origin: (f64, f64),
    raster: nk_render::RetainedFrame,
}

/// A pane over what its own surface draws, on its layer.
struct OverPane {
    key: Key,
    layer: LayerId,
    raster: nk_render::RetainedFrame,
}

/// One pane of a view on a layer of its own: the layer follows where the pane is laid out.
struct PaneLift {
    layer: LayerId,
    raster: nk_render::RetainedFrame,
}

/// A view on a layer of its own (`nidara-layers-v1`): laid out in the layer's coordinates,
/// its pointer the layer's, its glass the layer's.
struct Lift {
    layer: LayerId,
    /// The layer's rect on the surface.
    rect: Rect,
    /// Where the pointer last was on the layer, for its press.
    pointer: (f64, f64),
    dirty: bool,
    /// Its last frame: the layer is committed only when a pixel of it changed (#1262).
    raster: nk_render::RetainedFrame,
}

/// What a lifted view's layer event did.
#[derive(Debug, Default)]
pub struct Lifted {
    /// Something of it shows otherwise: paint it again.
    pub changed: bool,
    /// What a press or release activated.
    pub activated: Option<Activated>,
}

/// A surface's views together (VIEW.md "The host"): what every surface carrying more than one
/// view did by hand. It routes the pointer to the view under it (to the one pressed, while a
/// press lasts), keeps which view has the keyboard, advances their motion, tells which rects
/// take the pointer, and answers a reader's request with the view whose control it names. A
/// hidden view takes nothing. The app builds each view's tree and acts on what is routed back,
/// each activation with the view it came from.
#[derive(Default)]
pub struct Host {
    views: Vec<Slot>,
    /// The transport has just one current read, even across views.
    paste: Option<(u64, ViewId, crate::components::ReplyTarget)>,
    /// The lock owner supplies its layout one pass at a time.
    locked_rebuilds: requests::Convergence,
    pressed: Option<usize>,
    hovered: Option<usize>,
    focused: Option<usize>,
    /// An owner's list open over the surface, and the view its owner is in.
    list: Option<(ViewId, crate::PopupMenu)>,
    /// The popover open (VIEW.md §28): the view its button is in, the button, and it.
    popover: Option<(ViewId, Key, crate::Popover)>,
    /// The first reader id the next popover takes: each takes the ids after the last one's,
    /// since a reader refuses an id given back to a node of another role.
    popover_ids: nk_a11y::NodeId,
    /// The tooltip showing (VIEW.md §27) and the thing it is for, and when the next is due.
    tip: Option<(crate::Tooltip, Key)>,
    tip_timing: crate::TooltipTiming<Key>,
    /// Where the pointer last was on the surface, for a press (`Host::event`).
    pointer: (f64, f64),
    /// A popup the app opened itself (`Host::hold`, `Host::hold_for`).
    held: Option<Held>,
    /// The control a held popup belongs to (`Host::hold_for`): the view it is in, its key,
    /// and whether the popup was opened from the keyboard.
    held_owner: Option<(ViewId, Key, bool)>,
    /// The surface's link to the screen reader.
    reader: crate::reader::Reader,
}

#[cfg(feature = "visual-inspector")]
impl Host {
    /// Diagnostic geometry of one view while it is shown, for the private visual inspector
    /// (as `Window::inspection_geometry`). Includes no control contents.
    pub fn inspection_view(&self, id: ViewId) -> Option<serde_json::Value> {
        self.shown(id)
            .then(|| serde_json::json!(self.view(id).state().inspection_geometry()))
    }
}

/// What the host did with a surface event (`Host::event`).
#[derive(Debug, Default)]
pub struct Routed {
    /// It was the host's: the pointer, a key it used, the wheel, typed text. False for an
    /// event no view takes (a configure, a wake, a key no view wanted): the app handles it.
    pub taken: bool,
    /// Something drawn changed: the app lays out and draws again.
    pub changed: bool,
    /// What a view activated, and which view.
    pub activated: Option<(ViewId, Activated)>,
    /// Further actions generated by the same input, in request order.
    pub(crate) following: Vec<(ViewId, Activated)>,
    /// Where typed text goes may have moved (a press, a key, text): the app gives the surface
    /// `Host::text_input`.
    pub text_input: bool,
}

impl Routed {
    /// Direct activation followed by any actions a response produced in this turn.
    pub fn actions(self) -> impl Iterator<Item = (ViewId, Activated)> {
        self.activated.into_iter().chain(self.following)
    }
}

/// A popup a host holds for the app (`Host::hold`): a menu or a popover with no owner in one
/// of its views.
pub enum Held {
    Menu(crate::PopupMenu),
    Popover(crate::Popover),
}

impl Held {
    /// Something in it still moving (a press fading, a scroll bar).
    pub fn animating(&self) -> bool {
        match self {
            Held::Menu(m) => m.animating(),
            Held::Popover(p) => p.animating(),
        }
    }
}

impl Host {
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds a view over the others, shown, taking the pointer as `takes` says.
    pub fn add(&mut self, view: HostView, takes: Takes) -> ViewId {
        self.views.push(Slot {
            view,
            rebuilds: Vec::new(),
            shown: true,
            takes,
            clip: None,
            lift: None,
            pane: None,
            over: vec![],
            float: None,
            appear: None,
            transient: false,
        });
        ViewId(self.views.len() - 1)
    }

    pub fn view(&self, id: ViewId) -> &HostView {
        &self.views[id.0].view
    }

    pub fn view_mut(&mut self, id: ViewId) -> &mut HostView {
        &mut self.views[id.0].view
    }

    pub fn shown(&self, id: ViewId) -> bool {
        self.views[id.0].shown
    }

    /// Shows or hides a view. Hiding it lets go of its pointer, press and keyboard: a press
    /// held in it ends where nothing acts.
    pub fn show(&mut self, id: ViewId, shown: bool) {
        let slot = &mut self.views[id.0];
        if slot.shown == shown {
            return;
        }
        slot.shown = shown;
        if !shown {
            slot.view.state_mut().pointer_leave();
            if self.pressed == Some(id.0) {
                let _ = slot.view.state_mut().button(false, Instant::now());
            }
            for held in [&mut self.pressed, &mut self.hovered] {
                if *held == Some(id.0) {
                    *held = None;
                }
            }
            if self.focused == Some(id.0) {
                self.focused = None;
                slot.view.blur();
            }
            slot.view.state_mut().take_host_requests();
            slot.rebuilds.clear();
            if self.paste.as_ref().is_some_and(|(_, view, _)| *view == id) {
                self.paste = None;
            }
        }
    }

    /// Where a view is seen; None, all of it.
    pub fn clip(&mut self, id: ViewId, clip: Option<Rect>) {
        self.views[id.0].clip = clip;
    }

    fn takes(&self, i: usize, p: (f64, f64)) -> bool {
        let slot = &self.views[i];
        slot.shown
            && slot.lift.is_none()
            && slot.clip.is_none_or(|c| inside(c, p))
            && match slot.takes {
                Takes::Panes => slot.view.takes_pointer(p),
                Takes::Bounds => inside(slot.view.bounds(), p),
                Takes::Nothing => false,
            }
    }

    /// The topmost shown view that takes the pointer at `p`.
    pub fn at(&self, p: (f64, f64)) -> Option<ViewId> {
        (0..self.views.len())
            .rev()
            .find(|&i| self.takes(i, p))
            .map(ViewId)
    }

    /// Routes a surface event to the views, the way every surface does it: the pointer to
    /// the view under it (or the one a press is held in), the left button's press and release
    /// with its modifiers, the wheel to the view under the pointer, keys and typed text to the
    /// view with the keyboard. What it does not take (`Routed::taken` false) is the app's:
    /// a configure, a wake, its layers' and popups' events, another button, a key no view
    /// wanted. An app with something of its own to do first (a drag starting, a press
    /// outside its panel) does it before calling this.
    pub fn event(&mut self, event: &nk_wayland::Event, now: Instant) -> Routed {
        use nk_wayland::Event;
        const LEFT: u32 = 0x110;
        let mut r = Routed::default();
        match event {
            Event::Motion(x, y) => {
                self.pointer = (*x, *y);
                r.taken = true;
                r.changed = self.motion((*x, *y));
            }
            Event::PointerLeave => {
                r.taken = true;
                r.changed = self.leave();
            }
            Event::Button {
                button: LEFT,
                pressed,
                modifiers,
                ..
            } => {
                r.taken = true;
                r.changed = true;
                r.text_input = true;
                let routed = if *pressed {
                    self.press_with_modifiers(self.pointer, now, *modifiers)
                } else {
                    self.release_with_modifiers(now, *modifiers)
                };
                r.activated = routed.and_then(|(v, a)| a.map(|a| (v, a)));
            }
            Event::Scroll(amount) => {
                if let Some(id) = self.pressed.or(self.hovered) {
                    r.taken = true;
                    r.changed = self.views[id].view.state_mut().scroll((*amount).into());
                }
            }
            Event::Key(key) => {
                let (taken, activated) = self.key_event(key);
                r.taken = taken;
                r.changed = taken;
                r.text_input = taken;
                r.activated = activated;
            }
            Event::Ime(batch) => {
                r.taken = self.focused.is_some();
                r.changed = r.taken;
                r.text_input = r.taken;
                r.activated = self.ime(batch);
            }
            Event::PasteReply { request, text } => {
                r.taken = true;
                r.activated = self.paste_reply(*request, text.as_deref());
                // A paste can collapse a selection without changing the model text.
                r.changed = text.is_some();
                r.text_input = r.changed;
            }
            _ => {}
        }
        r
    }

    /// The pointer moved to `p`: to the view pressed while a press lasts, else to the view
    /// under it, the one it left told so. True when what shows changed.
    pub fn motion(&mut self, p: (f64, f64)) -> bool {
        let target = self.pressed.or_else(|| self.at(p).map(|v| v.0));
        let mut changed = false;
        if let Some(left) = self.hovered.filter(|&h| Some(h) != target) {
            changed |= self.views[left].view.state_mut().pointer_leave();
        }
        self.hovered = target;
        if let Some(i) = target {
            changed |= self.views[i].view.state_mut().pointer_motion(p.0, p.1);
        }
        changed
    }

    /// The pointer left the surface. True when what shows changed.
    pub fn leave(&mut self) -> bool {
        self.hovered = None;
        let mut changed = false;
        for slot in self.views.iter_mut().filter(|s| s.shown) {
            changed |= slot.view.state_mut().pointer_leave();
        }
        changed
    }

    /// A press at `p`: the view under it takes it, and keeps the pointer until the release.
    /// What the press activated at once (a slider's value), if anything; None when no view is
    /// there.
    pub fn press(&mut self, p: (f64, f64), now: Instant) -> Option<(ViewId, Option<Activated>)> {
        self.press_by(p, |state| state.button(true, now))
    }

    /// `press`, with the keyboard's modifiers held as it happened (a Shift-click extending a
    /// selection, a window's).
    pub fn press_with_modifiers(
        &mut self,
        p: (f64, f64),
        now: Instant,
        modifiers: nk_wayland::PointerModifiers,
    ) -> Option<(ViewId, Option<Activated>)> {
        self.press_by(p, |state| state.button_with_modifiers(true, now, modifiers))
    }

    fn press_by(
        &mut self,
        p: (f64, f64),
        button: impl FnOnce(&mut ViewState) -> Option<Activated>,
    ) -> Option<(ViewId, Option<Activated>)> {
        let id = self.at(p)?;
        if let Some(left) = self.hovered.filter(|&h| h != id.0) {
            self.views[left].view.state_mut().pointer_leave();
        }
        let state = self.views[id.0].view.state_mut();
        state.pointer_motion(p.0, p.1);
        let activated = button(state);
        self.pressed = Some(id.0);
        self.hovered = Some(id.0);
        Some((id, activated))
    }

    /// The view a press is held in.
    pub fn pressed(&self) -> Option<ViewId> {
        self.pressed.map(ViewId)
    }

    /// The release: to the view pressed, with what it activated, if anything.
    pub fn release(&mut self, now: Instant) -> Option<(ViewId, Option<Activated>)> {
        let i = self.pressed.take()?;
        let activated = self.views[i].view.state_mut().button(false, now);
        Some((ViewId(i), activated))
    }

    /// `release`, with the keyboard's modifiers held as it happened.
    pub fn release_with_modifiers(
        &mut self,
        now: Instant,
        modifiers: nk_wayland::PointerModifiers,
    ) -> Option<(ViewId, Option<Activated>)> {
        let i = self.pressed.take()?;
        let activated = self.views[i]
            .view
            .state_mut()
            .button_with_modifiers(false, now, modifiers);
        Some((ViewId(i), activated))
    }

    /// The view the keyboard goes to; the one that had it before loses its focus.
    pub fn focus(&mut self, id: Option<ViewId>) {
        let next = id.map(|v| v.0).filter(|&i| self.views[i].shown);
        if let Some(before) = self.focused.filter(|&f| Some(f) != next) {
            self.paste = None;
            self.views[before].view.blur();
        }
        self.focused = next;
    }

    pub fn focused(&self) -> Option<ViewId> {
        self.focused.map(ViewId)
    }

    /// Marks a view open (or not) as a transient thing: a panel, a menu, a popover, the
    /// launcher (VIEW.md, "The focus grab: the host holds it"). It is the app's word, apart
    /// from `show`: a panel whose view is hidden for a moment (under an editor) is still open.
    pub fn set_transient(&mut self, id: ViewId, open: bool) {
        self.views[id.0].transient = open;
    }

    /// Whether anything transient is open.
    pub fn transient(&self) -> bool {
        self.views.iter().any(|s| s.transient)
    }

    /// Holds the surface's focus grab while anything transient is open, and lets it go when
    /// nothing is: the keyboard comes to the surface as the first thing opens, and a press
    /// outside the surface (its popups and layers count as it) ends the grab, arriving as
    /// `Event::FocusGrabCleared` (`grab_cleared`), and still reaches what it landed on. True
    /// when the surface holds it now; false without a compositor grab, where the app must
    /// take the press outside itself (its whole surface for input) and the keys by its
    /// keyboard mode.
    pub fn sync_grab(&self, w: &mut Surface) -> bool {
        w.set_focus_grab(self.transient())
    }

    /// The compositor ended the grab (a press outside): everything transient closes, as
    /// Escape would close it. The views that were open, for the app to close.
    pub fn grab_cleared(&mut self) -> Vec<ViewId> {
        let mut open = Vec::new();
        for (i, slot) in self.views.iter_mut().enumerate() {
            if std::mem::take(&mut slot.transient) {
                open.push(ViewId(i));
            }
        }
        open
    }

    /// A key from the keyboard, to the view with the keyboard: whether it took it, and what
    /// it activated. Not taken when no view has the keyboard.
    pub fn key_event(&mut self, key: &nk_wayland::Key) -> (bool, Option<(ViewId, Activated)>) {
        let Some(i) = self.focused else {
            return (false, None);
        };
        let (taken, a) = self.views[i].view.state_mut().key_event(key);
        (taken, a.map(|a| (ViewId(i), a)))
    }

    /// The input method's batch, to the view with the keyboard.
    pub fn ime(&mut self, batch: &nk_wayland::ImeBatch) -> Option<(ViewId, Activated)> {
        let i = self.focused?;
        let a = self.views[i].view.state_mut().ime(batch)?;
        Some((ViewId(i), a))
    }

    /// The text field the input method serves: the one focused in the view with the
    /// keyboard, if any.
    pub fn text_input(&self) -> nk_wayland::TextInput {
        self.focused
            .map(|i| self.views[i].view.state().text_input())
            .unwrap_or_default()
    }

    /// The surface lost the keyboard: the view with it shows no focus, and has the keyboard
    /// again when the surface does.
    pub fn blur(&mut self) {
        self.paste = None;
        if let Some(i) = self.focused {
            self.views[i].view.blur();
        }
    }

    /// A key, to the view with the keyboard.
    pub fn key(&mut self, k: KeyInput) -> Option<(ViewId, Activated)> {
        let i = self.focused?;
        let a = self.views[i].view.key(k)?;
        Some((ViewId(i), a))
    }

    /// A frame of motion in every shown view that moves.
    pub fn tick(&mut self, text: &mut dyn nk_text::TextBackend) -> Vec<(ViewId, Ticked)> {
        let mut out = vec![];
        for (i, slot) in self.views.iter_mut().enumerate() {
            if slot.shown
                && let Some(t) = slot.view.tick(text)
            {
                out.push((ViewId(i), t));
            }
        }
        out
    }

    /// When a shown view's text cursor next shows or hides: the surface's loop wakes then
    /// and calls `tick`.
    pub fn caret_deadline(&self, now: Instant) -> Option<Instant> {
        let shown = self.views.iter().filter(|s| s.shown);
        shown
            .filter_map(|s| s.view.state().caret_deadline(now))
            .min()
    }

    /// Whether a shown view still moves.
    pub fn animating(&self) -> bool {
        self.views.iter().any(|s| s.shown && s.view.animating())
    }

    /// Where the shown views take the pointer: the surface's input region, less whatever
    /// the app draws itself.
    pub fn pointer_rects(&self) -> Vec<Rect> {
        self.views
            .iter()
            .filter(|s| s.shown && s.lift.is_none() && s.float.is_none())
            .flat_map(|s| {
                let rects: Vec<Rect> = match s.takes {
                    Takes::Panes => s.view.panes().map(|(_, r)| r).collect(),
                    Takes::Bounds => vec![s.view.bounds()],
                    Takes::Nothing => vec![],
                };
                rects
                    .into_iter()
                    .filter_map(move |r| s.clip.map_or(Some(r), |c| intersect(r, c)))
            })
            .collect()
    }

    /// The surface's input region from its views: `pointer_rects`, in whole pixels, each
    /// grown out to the pixels it touches. What takes the pointer is what the views placed,
    /// so no app computes its own region.
    pub fn input_region(&self) -> Vec<[i32; 4]> {
        self.pointer_rects()
            .into_iter()
            .map(|r| {
                let (x0, y0) = (r[0].floor(), r[1].floor());
                let (x1, y1) = ((r[0] + r[2]).ceil(), (r[1] + r[3]).ceil());
                [x0 as i32, y0 as i32, (x1 - x0) as i32, (y1 - y0) as i32]
            })
            .collect()
    }

    /// The shown view whose control a reader's id names.
    pub fn knows(&self, id: u64) -> Option<ViewId> {
        (0..self.views.len())
            .find(|&i| self.views[i].shown && self.views[i].view.knows(id))
            .map(ViewId)
    }

    /// A reader's request: the view whose control it names, and what it activated. None when
    /// no shown view has that id.
    pub fn request(&mut self, id: u64, activate: bool) -> Option<(ViewId, Option<Activated>)> {
        let v = self.knows(id)?;
        let answer = self.views[v.0].view.request(id, activate)?;
        Some((v, answer))
    }

    /// Hands the screen reader the surface's tree (the app builds it from its views'
    /// `semantics`). The host keeps the link: made on the first tree, brought back after the
    /// reader's registry is lost (a lost link waits a little before it is made again), and
    /// numbered as `revision` says, so a request about an older tree is dropped.
    pub fn publish(&mut self, tree: nk_a11y::Tree, revision: crate::ReaderRevision) {
        self.reader.publish(tree, revision);
    }

    /// Whether a tree published now would reach the reader; false while a lost link waits.
    pub fn reader_due(&self) -> bool {
        self.reader.due(Instant::now())
    }

    /// A lost link's wait is over: the app publishes again even if nothing changed.
    pub fn reader_retry_due(&self) -> bool {
        self.reader.retry_due(Instant::now())
    }

    /// Publish nothing for a while, as after a lost link (a tree the app could not build).
    pub fn hold_reader(&mut self) {
        self.reader.hold(Instant::now());
    }

    /// Wakes the surface's loop when the reader asks something, so it is answered at once
    /// rather than on the next turn. Set before the first tree is published.
    pub fn wake_on_reader(&mut self, waker: nk_wayland::Waker) {
        self.reader.set_waker(waker);
    }

    /// The link itself, handed between a window and its dialog's while the dialog is up.
    pub(crate) fn reader_mut(&mut self) -> &mut crate::reader::Reader {
        &mut self.reader
    }

    /// The reader's requests about the tree published last.
    pub fn reader_requests(&mut self) -> Vec<nk_a11y::Request> {
        self.reader.requests()
    }

    /// Every request the reader made, each with whether it was made against the tree
    /// published last: for a surface whose controls keep their ids while its tree is
    /// renewed around them (the notification centre's, as cards arrive), which decides
    /// for itself which older requests still hold.
    pub fn reader_requests_all(&mut self) -> Vec<(nk_a11y::Request, bool)> {
        self.reader.requests_all()
    }

    /// A reader's request answered by the view whose control it names: focus, activate, or
    /// set a text, a selection or a value. None when no shown view has that id; else the view
    /// and what the request activated, if anything.
    pub fn answer(&mut self, request: nk_a11y::Request) -> Option<(ViewId, Option<Activated>)> {
        use crate::components::Request as Ask;
        let (id, ask) = match request {
            nk_a11y::Request::Focus(id) => return self.request(id, false),
            nk_a11y::Request::Activate(id) => return self.request(id, true),
            nk_a11y::Request::SetText(id, text) => (id, Ask::SetText(text)),
            nk_a11y::Request::SetSelection(id, range) => (id, Ask::SetSelection(range)),
            nk_a11y::Request::SetValue(id, value) => {
                let v = self.knows(id)?;
                let key = self.views[v.0].view.key_of(id)?.clone();
                return Some((v, self.views[v.0].view.state.request_value(&key, value)));
            }
            nk_a11y::Request::Named(id, name) => {
                let v = self.knows(id)?;
                let key = self.views[v.0].view.key_of(id)?.clone();
                return Some((v, self.views[v.0].view.state.named(&key, &name)));
            }
        };
        let v = self.knows(id)?;
        let key = self.views[v.0].view.key_of(id)?.clone();
        Some((v, self.views[v.0].view.state.respond(&key, ask)))
    }
}

impl Host {
    /// Puts a view on a layer of `w` over the surface's content, at `rect` of the surface,
    /// with `material` for its glass (None: none). The view is laid out in the layer's own
    /// coordinates, from (0, 0): what sits on the content and never under it, on a surface
    /// that has no popups (a lock surface's menu). FixedState, and takes the pointer only through
    /// its layer. False when the compositor has no layers.
    pub fn lift(
        &mut self,
        w: &mut Surface,
        id: ViewId,
        rect: Rect,
        material: Option<&Material>,
    ) -> nk_wayland::Result<bool> {
        if !w.supports_layers() {
            return Ok(false);
        }
        self.lower(w, id);
        let size = (rect[2].ceil().max(1.) as u32, rect[3].ceil().max(1.) as u32);
        let layer = w.create_layer(size)?;
        w.set_position(layer, rect[0].round(), rect[1].round())?;
        w.set_layer_input_region(layer, None)?;
        w.set_layer_material(layer, material)?;
        self.show(id, true);
        self.views[id.0].lift = Some(Lift {
            layer,
            rect,
            pointer: (0., 0.),
            dirty: true,
            raster: nk_render::RetainedFrame::default(),
        });
        Ok(true)
    }

    /// Takes a lifted view off its layer, and hides it.
    pub fn lower(&mut self, w: &mut Surface, id: ViewId) {
        if let Some(lift) = self.views[id.0].lift.take() {
            let _ = w.destroy_layer(lift.layer);
            self.show(id, false);
        }
    }

    /// The lifted view on `layer`.
    pub fn lifted(&self, layer: LayerId) -> Option<ViewId> {
        self.views
            .iter()
            .position(|s| s.lift.as_ref().is_some_and(|l| l.layer == layer))
            .map(ViewId)
    }

    /// The layer a view is lifted onto, and its rect on the surface.
    pub fn lift_of(&self, id: ViewId) -> Option<(LayerId, Rect)> {
        self.views[id.0].lift.as_ref().map(|l| (l.layer, l.rect))
    }

    /// A lifted view's layer to paint again.
    pub fn touch(&mut self, id: ViewId) {
        if let Some(l) = &mut self.views[id.0].lift {
            l.dirty = true;
        }
    }

    /// A pointer event on a lifted view's layer, in the layer's coordinates.
    pub fn layer_event(&mut self, layer: LayerId, event: LayerEvent) -> Option<(ViewId, Lifted)> {
        if let Some(id) = self.pane_on(layer) {
            return Some((id, self.pane_event(id, event)));
        }
        let id = self.lifted(layer)?;
        let i = id.0;
        let now = Instant::now();
        let mut out = Lifted::default();
        match event {
            LayerEvent::Motion(x, y) => {
                if let Some(left) = self.hovered.filter(|&h| h != i) {
                    out.changed |= self.views[left].view.state_mut().pointer_leave();
                }
                self.hovered = Some(i);
                let slot = &mut self.views[i];
                if let Some(l) = &mut slot.lift {
                    l.pointer = (x, y);
                }
                out.changed |= slot.view.state_mut().pointer_motion(x, y);
            }
            LayerEvent::Leave => {
                if self.hovered == Some(i) {
                    self.hovered = None;
                }
                out.changed |= self.views[i].view.state_mut().pointer_leave();
            }
            LayerEvent::Button { pressed, x, y, .. } => {
                let state = self.views[i].view.state_mut();
                state.pointer_motion(x, y);
                out.activated = state.button(pressed, now);
                out.changed = true;
                self.pressed = pressed.then_some(i);
            }
            LayerEvent::Scroll(amount) => {
                out.changed |= self.views[i].view.scroll(amount.into());
            }
            _ => {}
        }
        if out.changed {
            self.touch(id);
        }
        Some((id, out))
    }

    /// Puts the pane `key` of a view on a layer of its own over the surface, its glass with
    /// it: the view stays laid out and drawn on the surface, all of it but that pane, which
    /// the layer follows wherever it is laid out (a window's floating sidebar, over the
    /// content scrolling under it). False when the compositor has no layers.
    pub fn lift_pane(
        &mut self,
        w: &mut Surface,
        id: ViewId,
        key: impl Into<Key>,
    ) -> nk_wayland::Result<bool> {
        if !w.supports_layers() {
            return Ok(false);
        }
        self.lower_pane(w, id);
        let layer = w.create_layer((1, 1))?;
        w.set_layer_input_region(layer, Some(&[]))?;
        self.views[id.0].view.state_mut().lift(Some(key.into()));
        self.views[id.0].pane = Some(PaneLift {
            layer,
            raster: nk_render::RetainedFrame::default(),
        });
        Ok(true)
    }

    /// Puts a lifted pane back on the surface with the rest of its view.
    pub fn lower_pane(&mut self, w: &mut Surface, id: ViewId) {
        if let Some(pane) = self.views[id.0].pane.take() {
            if let Err(error) = w.destroy_layer(pane.layer) {
                crate::diagnostics::warning(format!("retire a pane's layer: {error}"));
            }
            self.views[id.0].view.state_mut().lift(None);
        }
    }

    /// The layer a view's pane is lifted onto.
    pub fn pane_layer(&self, id: ViewId) -> Option<LayerId> {
        self.views[id.0].pane.as_ref().map(|p| p.layer)
    }

    fn pane_on(&self, layer: LayerId) -> Option<ViewId> {
        self.views
            .iter()
            .position(|s| s.pane.as_ref().is_some_and(|p| p.layer == layer))
            .map(ViewId)
    }

    /// A pointer event on a lifted pane's layer: the view is told it in the surface's
    /// coordinates, where it is laid out.
    fn pane_event(&mut self, id: ViewId, event: LayerEvent) -> Lifted {
        let state = self.views[id.0].view.state_mut();
        let mut out = Lifted::default();
        let Some(r) = state.lifted_rect() else {
            return out;
        };
        match event {
            LayerEvent::Motion(x, y) => out.changed = state.pointer_motion(x + r[0], y + r[1]),
            LayerEvent::Leave => out.changed = state.pointer_leave(),
            LayerEvent::Button { pressed, .. } => {
                out.activated = state.button(pressed, Instant::now());
                out.changed = true;
            }
            LayerEvent::Scroll(amount) => out.changed = state.scroll(amount.into()),
            _ => {}
        }
        out
    }

    /// Places a lifted pane's layer where the view laid it out, gives it the pane's glass and
    /// washes, taken out of `frame` (the view's, for the surface) and turned into a material
    /// by `glass`, and paints it when any pixel of it changed: `draw` paints the view's lifted
    /// part on a canvas placed at the pane. A pane not laid out (a closed sidebar), or not
    /// `shown` (Apps' search while an icon is dragged), leaves an empty layer that takes
    /// nothing; its glass is still taken out of `frame`. False when both of the layer's buffers are in use:
    /// sync it again on the next turn.
    pub fn sync_pane(
        &mut self,
        w: &mut Surface,
        id: ViewId,
        shown: bool,
        frame: &mut Declaration,
        glass: impl FnOnce(&Declaration) -> Option<Material>,
        draw: impl FnOnce(&mut Canvas, &ViewState) -> Result<(), String>,
    ) -> nk_wayland::Result<bool> {
        let slot = &mut self.views[id.0];
        let Some(pane) = &mut slot.pane else {
            return Ok(true);
        };
        let state = slot.view.state();
        let lifted = state.lift_out(frame);
        let raster = &mut pane.raster;
        let (Some(r), Some(f), true) = (state.lifted_rect(), lifted, shown) else {
            w.set_layer_material(pane.layer, None)?;
            w.set_layer_input_region(pane.layer, Some(&[]))?;
            w.set_layer_size(pane.layer, (1, 1))?;
            return w.repaint_layer(pane.layer, |frame| {
                raster.repaint_at(
                    (frame.pixel_width, frame.pixel_height),
                    frame.scale,
                    (0., 0.),
                    |_| Ok(()),
                )
            });
        };
        w.set_position(pane.layer, r[0], r[1])?;
        w.set_layer_size(pane.layer, (r[2].max(1.) as u32, r[3].max(1.) as u32))?;
        w.set_layer_input_region(pane.layer, None)?;
        w.set_layer_material(pane.layer, glass(&f).as_ref())?;
        w.repaint_layer(pane.layer, |frame| {
            raster.repaint_at(
                (frame.pixel_width, frame.pixel_height),
                frame.scale,
                (r[0], r[1]),
                |c| draw(c, state),
            )
        })
    }

    /// Gives a layer to each pane of a view that lies over the surface's own content
    /// (`Frame::over_content`), under `below`, and takes back those of the panes gone. Before
    /// the view's `frame`. A pane left without one is painted by the view on a solid ground.
    pub fn place_over(
        &mut self,
        w: &mut Surface,
        id: ViewId,
        below: Option<LayerId>,
    ) -> nk_wayland::Result<()> {
        if !w.supports_layers() {
            return Ok(());
        }
        let slot = &mut self.views[id.0];
        let wanted = slot.view.state().over_panes();
        let (kept, gone): (Vec<_>, Vec<_>) = std::mem::take(&mut slot.over)
            .into_iter()
            .partition(|o| wanted.contains(&o.key));
        slot.over = kept;
        for o in gone {
            w.destroy_layer(o.layer)?;
        }
        for key in wanted {
            if slot.over.iter().any(|o| o.key == key) {
                continue;
            }
            let layer = match w.create_layer((1, 1)) {
                Ok(layer) => layer,
                Err(error) => {
                    crate::diagnostics::warning(format!("no layer for {}: {error}", key.0));
                    break;
                }
            };
            // What lies over the lifted pane's own content stays above that pane.
            if let Some(below) = below.filter(|_| !slot.view.state().lifts(&key)) {
                w.place_layer_below(layer, below)?;
            }
            // The surface under it takes the pointer: the view is one, in one space.
            w.set_layer_input_region(layer, Some(&[]))?;
            slot.over.push(OverPane {
                key,
                layer,
                raster: nk_render::RetainedFrame::default(),
            });
        }
        let on = slot.over.iter().map(|o| o.key.clone()).collect();
        slot.view.state_mut().set_over(on);
        Ok(())
    }

    /// Takes back every layer `place_over` gave a view.
    pub fn drop_over(&mut self, w: &mut Surface, id: ViewId) {
        let slot = &mut self.views[id.0];
        for o in std::mem::take(&mut slot.over) {
            if let Err(error) = w.destroy_layer(o.layer) {
                crate::diagnostics::warning(format!("retire a pane's layer: {error}"));
            }
        }
        slot.view.state_mut().set_over(Default::default());
    }

    /// Places those layers where the view laid their panes out, cut where the panes are (a
    /// scrolled page), with their glass and washes, and paints the ones that changed. After
    /// the view's `frame`. False when a layer's buffers are all in use: again next turn.
    pub fn sync_over(
        &mut self,
        w: &mut Surface,
        id: ViewId,
        mut glass: impl FnMut(&Declaration) -> Option<Material>,
        mut draw: impl FnMut(&mut Canvas, &ViewState, &Key) -> Result<(), String>,
    ) -> nk_wayland::Result<bool> {
        let slot = &mut self.views[id.0];
        let state = slot.view.state();
        let mut painted = true;
        for o in &mut slot.over {
            let (Some((r, clip)), Some(f)) = (state.over_rect(&o.key), state.over_glass(&o.key))
            else {
                continue;
            };
            w.set_position(o.layer, r[0], r[1])?;
            w.set_layer_size(o.layer, (r[2] as u32, r[3] as u32))?;
            let clip = clip.map(|c| {
                let (x, y) = (c[0].round() as i32, c[1].round() as i32);
                let right = (c[0] + c[2]).round() as i32;
                let bottom = (c[1] + c[3]).round() as i32;
                (x, y, (right - x).max(1), (bottom - y).max(1))
            });
            w.set_layer_parent_clip(o.layer, clip)?;
            w.set_layer_material(o.layer, glass(f).as_ref())?;
            let raster = &mut o.raster;
            painted &= w.repaint_layer(o.layer, |frame| {
                raster.repaint_at(
                    (frame.pixel_width, frame.pixel_height),
                    frame.scale,
                    (r[0], r[1]),
                    |c| draw(c, state, &o.key),
                )
            })?;
        }
        Ok(painted)
    }

    /// Paints a lifted view's layer when anything of it changed or moves: `draw` paints the
    /// view on the layer's canvas, told whether the compositor draws its glass.
    pub fn paint_lifted(
        &mut self,
        w: &mut Surface,
        id: ViewId,
        draw: impl FnOnce(&mut Canvas, &mut HostView, bool) -> Result<(), String>,
    ) -> nk_wayland::Result<()> {
        let slot = &mut self.views[id.0];
        let Some(lift) = &mut slot.lift else {
            return Ok(());
        };
        if slot.view.animating() {
            lift.dirty = true;
        }
        if !lift.dirty {
            return Ok(());
        }
        let view = &mut slot.view;
        let raster = &mut lift.raster;
        let painted = w.repaint_layer(lift.layer, |frame| {
            raster.repaint_at(
                (frame.pixel_width, frame.pixel_height),
                frame.scale,
                (0., 0.),
                |c| draw(c, view, frame.material),
            )
        })?;
        if painted {
            lift.dirty = false;
        }
        Ok(())
    }
}

impl Host {
    /// Draws a view on a layer of its own over the surface, all of it, where it is laid out
    /// on the surface: a panel hanging under the bar no longer makes the bar's surface grow
    /// down to it. It stays one of the surface's views, laid out, routed and read in the
    /// surface's coordinates (a press on its layer is a press at `from_float` of the
    /// surface); the surface no longer paints it, declares its glass or takes the pointer for
    /// it. Its layer is empty until `sync_float`. False when the compositor has no layers.
    pub fn float(&mut self, w: &mut Surface, id: ViewId) -> nk_wayland::Result<bool> {
        if self.views[id.0].float.is_some() {
            return Ok(true);
        }
        if !w.supports_layers() {
            return Ok(false);
        }
        let layer = w.create_layer((1, 1))?;
        w.set_layer_input_region(layer, Some(&[]))?;
        self.views[id.0].float = Some(Float {
            layer,
            origin: (0., 0.),
            raster: nk_render::RetainedFrame::default(),
        });
        Ok(true)
    }

    /// Puts a floated view back on the surface.
    pub fn sink(&mut self, w: &mut Surface, id: ViewId) {
        if let Some(f) = self.views[id.0].float.take()
            && let Err(error) = w.destroy_layer(f.layer)
        {
            crate::diagnostics::warning(format!("retire a floated view's layer: {error}"));
        }
    }

    /// The layer a view floats on.
    pub fn float_layer(&self, id: ViewId) -> Option<LayerId> {
        self.views[id.0].float.as_ref().map(|f| f.layer)
    }

    /// A point of a floated view's layer, where it is on the surface; None for another layer.
    pub fn from_float(&self, layer: LayerId, p: (f64, f64)) -> Option<(f64, f64)> {
        let f = self
            .views
            .iter()
            .find_map(|s| s.float.as_ref().filter(|f| f.layer == layer))?;
        Some((p.0 + f.origin.0, p.1 + f.origin.1))
    }

    /// Places a floated view's layer over `rect` of the surface (the view and the room its
    /// shadow needs), taking the pointer on `input` (of the surface), with `glass` for its
    /// material (of the surface too), and paints it when any pixel of it changed: `draw`
    /// paints the view as it does on the surface. Its appearing moves both, as on the surface.
    /// Not shown and not going (or `rect` None), the layer is left empty and takes nothing.
    /// False when both of the layer's buffers are in use: sync it again on the next turn.
    pub fn sync_float(
        &mut self,
        w: &mut Surface,
        id: ViewId,
        rect: Option<Rect>,
        input: &[Rect],
        glass: Option<Material>,
        draw: impl FnOnce(&mut HostView, &mut Canvas) -> Result<(), String>,
    ) -> nk_wayland::Result<bool> {
        let visible = self.views[id.0].shown || self.views[id.0].appear.is_some();
        let slot = &mut self.views[id.0];
        let appear = slot.appear;
        let Some(f) = &mut slot.float else {
            return Ok(true);
        };
        let raster = &mut f.raster;
        let Some(r) = rect.filter(|_| visible) else {
            w.set_layer_material(f.layer, None)?;
            w.set_layer_input_region(f.layer, Some(&[]))?;
            w.set_layer_size(f.layer, (1, 1))?;
            return w.repaint_layer(f.layer, |frame| {
                raster.repaint_at(
                    (frame.pixel_width, frame.pixel_height),
                    frame.scale,
                    (0., 0.),
                    |_| Ok(()),
                )
            });
        };
        let o = (r[0].round(), r[1].round());
        f.origin = o;
        w.set_position(f.layer, o.0, o.1)?;
        w.set_layer_size(
            f.layer,
            (r[2].ceil().max(1.) as u32, r[3].ceil().max(1.) as u32),
        )?;
        let region: Vec<[i32; 4]> = input
            .iter()
            .map(|i| {
                let (x0, y0) = ((i[0] - o.0).floor(), (i[1] - o.1).floor());
                let (x1, y1) = ((i[0] + i[2] - o.0).ceil(), (i[1] + i[3] - o.1).ceil());
                [x0 as i32, y0 as i32, (x1 - x0) as i32, (y1 - y0) as i32]
            })
            .collect();
        w.set_layer_input_region(f.layer, Some(&region))?;
        let material = glass.map(|mut m| {
            if let Some((look, pivot)) = appear {
                look.material(pivot, &mut m.groups, &mut m.states, &mut m.veils);
            }
            shift(&mut m, (-o.0, -o.1));
            m
        });
        w.set_layer_material(f.layer, material.as_ref())?;
        let view = &mut slot.view;
        w.repaint_layer(f.layer, |frame| {
            raster.repaint_at(
                (frame.pixel_width, frame.pixel_height),
                frame.scale,
                o,
                |c| {
                    let moved = appear.filter(|(look, _)| *look != TransitionState::SHOWN);
                    if let Some((look, pivot)) = moved {
                        c.push_zoom(pivot, look.scale);
                        c.push_opacity(look.content);
                    }
                    let done = draw(view, c);
                    if moved.is_some() {
                        c.pop_opacity();
                        c.pop_zoom();
                    }
                    done
                },
            )
        })
    }
}

/// A material moved by `by`: its shapes, groups, veils and washes.
fn shift(m: &mut Material, by: (f64, f64)) {
    let rect = |r: &mut nk_wayland::MaterialRect| {
        r.x += by.0;
        r.y += by.1;
    };
    for p in m
        .shapes
        .iter_mut()
        .chain(m.groups.iter_mut().flat_map(|g| g.shapes.iter_mut()))
    {
        p.x += by.0;
        p.y += by.1;
    }
    for g in &mut m.groups {
        if let Some(c) = &mut g.clip {
            rect(c);
        }
    }
    for v in &mut m.veils {
        v.x += by.0;
        v.y += by.1;
    }
    for s in &mut m.states {
        rect(&mut s.bounds);
    }
}

/// How a popover opens, for `Host::open_popover`.
pub struct PopoverOpening<'a> {
    /// The input that opened it: the popup's grab.
    pub grab: Option<u32>,
    /// Opened from the keyboard: its first control has the focus, ring shown.
    pub keys: bool,
    /// Where popovers' reader ids start, clear of the views' and a list's.
    pub first_id: nk_a11y::NodeId,
    pub look: &'a crate::WindowStyle,
}

/// A rectangle of a view in whole pixels, at least one across, to anchor a popup to.
fn anchor_of(r: Rect) -> [i32; 4] {
    [
        r[0].floor() as i32,
        r[1].floor() as i32,
        r[2].ceil().max(1.) as i32,
        r[3].ceil().max(1.) as i32,
    ]
}

/// Where a list opens, for `Host::open_list`.
pub struct ListOpening<'a> {
    /// The input that opened it: a popup's grab.
    pub grab: Option<u32>,
    /// Opened from the keyboard: its chosen row is lit from the start.
    pub keys: bool,
    pub reduced: bool,
    /// The surface's size, which the list is kept inside.
    pub surface: (f64, f64),
    /// Where its reader ids start, clear of the views'.
    pub first_id: nk_a11y::NodeId,
    pub look: &'a crate::WindowStyle,
}

impl Host {
    /// Opens the list of `owner` (laid out in the view `id`) over the surface: on a popup of
    /// its own below the owner where the surface has popups, on a layer beside it where it has
    /// none (a lock surface). Any list open closes first. False when nothing opened (the owner
    /// is not laid out, its list is empty, or the surface has neither).
    pub fn open_list(
        &mut self,
        w: &mut Surface,
        id: ViewId,
        owner: Key,
        list: &crate::components::ListSpec,
        at: ListOpening<'_>,
        text: &mut dyn nk_text::TextBackend,
    ) -> nk_wayland::Result<bool> {
        self.close_list(w, at.keys);
        let from = self.views[id.0].view.state_mut();
        let menu = if w.supports_popups() {
            crate::PopupMenu::open_list_popup(
                w,
                from,
                owner,
                list,
                at.keys,
                at.grab,
                at.reduced,
                at.surface,
                at.first_id,
                at.look,
                text,
            )?
        } else {
            crate::PopupMenu::open_list(
                w,
                from,
                owner,
                list,
                at.keys,
                at.surface,
                at.first_id,
                at.look,
                text,
            )?
        };
        let opened = menu.is_some();
        self.list = menu.map(|m| (id, m));
        Ok(opened)
    }

    /// The list open over the surface, and the view its owner is in.
    pub fn list(&self) -> Option<(ViewId, &crate::PopupMenu)> {
        self.list.as_ref().map(|(v, m)| (*v, m))
    }

    pub fn list_mut(&mut self) -> Option<&mut crate::PopupMenu> {
        self.list.as_mut().map(|(_, m)| m)
    }

    /// Closes the open list: its owner no longer expanded and the focus back on it, its ring
    /// shown only when the list was worked from the keyboard (`keys`). The view its owner is
    /// in, when one was open.
    pub fn close_list(&mut self, w: &mut Surface, keys: bool) -> Option<ViewId> {
        let (id, menu) = self.list.take()?;
        menu.close_list(w, self.views[id.0].view.state_mut(), keys);
        Some(id)
    }

    /// Holds a menu or a popover the app opened itself, with no owner in a view (the bar's
    /// system menu, the dock's menus and window chooser), as the surface's one popup: whatever
    /// is open (a list, a popover, another one held) closes first, and a tooltip gives way to
    /// it. Works on a surface with no views at all. The app routes its events through
    /// `held_mut` and closes it with `close_held`.
    pub fn hold(&mut self, w: &mut Surface, popup: Held) {
        self.close_held(w);
        self.close_list(w, false);
        self.close_popover(w, false);
        if let Some((tip, _)) = self.tip.take() {
            tip.close(w);
        }
        self.held = Some(popup);
    }

    /// Holds a menu or a popover the app opened itself for the control `owner` laid out in
    /// the view `id` (the dock's menu or window chooser for one of its items), as `hold` does:
    /// while it is open the control is heard expanded and the popup's rows are heard under it
    /// (`place_held`); closed, the control is no longer expanded and, when the popup was
    /// opened from the keyboard (`keys`), the focus is back on it with its ring.
    pub fn hold_for(&mut self, w: &mut Surface, popup: Held, id: ViewId, owner: Key, keys: bool) {
        self.hold(w, popup);
        self.views[id.0]
            .view
            .state_mut()
            .set_expanded(Some(owner.clone()));
        self.held_owner = Some((id, owner, keys));
    }

    /// The control the held popup belongs to, and the view it is in.
    pub fn held_owner(&self) -> Option<(ViewId, &Key)> {
        self.held_owner.as_ref().map(|(v, k, _)| (*v, k))
    }

    /// The held popup's reader tree joined to `tree`: its rows under the control it belongs
    /// to, or under `tree`'s root when it belongs to none. False when nothing is held or the
    /// popup has no tree yet.
    pub fn place_held(&mut self, tree: &mut nk_a11y::Tree, w: &Surface) -> bool {
        let popup = match self.held.as_mut() {
            Some(Held::Menu(m)) => m.semantics(w),
            Some(Held::Popover(p)) => p.semantics(w),
            None => None,
        };
        let Some(popup) = popup else {
            return false;
        };
        let parent = self
            .held_owner
            .as_ref()
            .and_then(|(id, owner, _)| {
                self.views[id.0]
                    .view
                    .state()
                    .semantic_keys()
                    .into_iter()
                    .find_map(|(n, k)| (&k == owner).then_some(n))
            })
            .filter(|n| tree.nodes.contains_key(n))
            .unwrap_or(tree.root);
        let children = popup.nodes[&popup.root].children.clone();
        if let Some(p) = tree.nodes.get_mut(&parent) {
            if p.role == nk_a11y::Role::Menu && popup.nodes.values().any(|n| n.states.focused) {
                p.states.focused = false;
            }
            p.children.extend(children);
        }
        for (id, node) in popup.nodes {
            if id != popup.root {
                tree.nodes.insert(id, node);
            }
        }
        true
    }

    /// The popup held, if one is.
    pub fn held(&self) -> Option<&Held> {
        self.held.as_ref()
    }

    pub fn held_mut(&mut self) -> Option<&mut Held> {
        self.held.as_mut()
    }

    /// Closes the popup held; true when one was.
    pub fn close_held(&mut self, w: &mut Surface) -> bool {
        if let Some((id, owner, keys)) = self.held_owner.take() {
            let state = self.views[id.0].view.state_mut();
            state.set_expanded(None);
            if keys {
                state.request(&owner, false);
            }
        }
        match self.held.take() {
            Some(Held::Menu(m)) => m.close(w),
            Some(Held::Popover(p)) => p.close(w),
            None => return false,
        }
        true
    }

    /// Row `row` of the open list chosen: its owner hears it, as the list's choice. What that
    /// activated, in the owner's view; the list stays open for the app to close.
    pub fn choose(&mut self, row: &Key) -> Option<(ViewId, Activated)> {
        let (id, menu) = self.list.as_ref()?;
        let (id, owner, n) = (*id, menu.owner()?.clone(), menu.row(row)?);
        let a = crate::popup_menu::choose(self.views[id.0].view.state_mut(), &owner, n)?;
        Some((id, a))
    }

    /// The open list's options where a reader finds them, under their owner in `tree`.
    pub fn place_options(&self, tree: &mut nk_a11y::Tree, w: &Surface) {
        if let Some((id, menu)) = &self.list {
            menu.place_options(tree, self.views[id.0].view.state(), w);
        }
    }

    /// Opens the popover of the button `owner` (laid out in the view `id`) on a popup
    /// pointing at it, its content what the button holds now. Any popover open closes first.
    /// False when the button has no popover or is not laid out.
    pub fn open_popover(
        &mut self,
        w: &mut Surface,
        id: ViewId,
        owner: Key,
        at: PopoverOpening<'_>,
        text: &mut dyn nk_text::TextBackend,
    ) -> nk_wayland::Result<bool> {
        let state = self.views[id.0].view.state();
        let (Some((name, content)), Some(r)) = (state.popover(&owner), state.rect(&owner)) else {
            return Ok(false);
        };
        self.close_popover(w, at.keys);
        self.popover_ids = self.popover_ids.max(at.first_id);
        let popover = crate::Popover::open(
            w,
            name,
            content,
            crate::PopoverPlacement {
                anchor: anchor_of(r),
                side: nk_wayland::PopupSide::BelowCentered,
                grab: at.grab,
                pointer: true,
                align_end: false,
                widest: None,
                room: None,
            },
            at.keys,
            self.popover_ids,
            at.look,
            text,
        )?;
        self.views[id.0]
            .view
            .state_mut()
            .set_expanded(Some(owner.clone()));
        self.popover = Some((id, owner, popover));
        Ok(true)
    }

    /// The popover open, the view its button is in and the button.
    pub fn popover(&self) -> Option<(ViewId, &Key, &crate::Popover)> {
        self.popover.as_ref().map(|(v, k, p)| (*v, k, p))
    }

    pub fn popover_mut(&mut self) -> Option<&mut crate::Popover> {
        self.popover.as_mut().map(|(_, _, p)| p)
    }

    /// Closes the popover: its button no longer expanded and the focus back on it, its ring
    /// shown only when the popover was worked from the keyboard (`keys`). The view its button
    /// is in, when one was open.
    pub fn close_popover(&mut self, w: &mut Surface, keys: bool) -> Option<ViewId> {
        let (id, owner, popover) = self.popover.take()?;
        self.popover_ids = popover.next_id();
        popover.close(w);
        let state = self.views[id.0].view.state_mut();
        state.set_expanded(None);
        state.request(&owner, false);
        if !keys {
            state.hide_ring();
        }
        Some(id)
    }

    /// The popover given what its button holds now, kept pointing at it, and painted when
    /// anything of it changed; its button gone, it closes (`keys` as `close_popover`). True
    /// when a frame went out or it closed.
    pub fn sync_popover(
        &mut self,
        w: &mut Surface,
        keys: bool,
        look: &crate::WindowStyle,
        text: &mut dyn nk_text::TextBackend,
        glyphs: &mut crate::Glyphs,
    ) -> nk_wayland::Result<bool> {
        let Some((id, owner, _)) = &self.popover else {
            return Ok(false);
        };
        let state = self.views[id.0].view.state();
        let (Some((_, content)), Some(r)) = (state.popover(owner), state.rect(owner)) else {
            self.close_popover(w, keys);
            return Ok(true);
        };
        let Some((_, _, popover)) = self.popover.as_mut() else {
            return Ok(false);
        };
        popover.set_content(w, content, look, text)?;
        popover.follow(w, anchor_of(r), nk_wayland::PopupSide::BelowCentered)?;
        popover.sync(w, look, text, glyphs)
    }

    /// A press, a key or a scroll: no tooltip falls due until the pointer rests on something
    /// again.
    pub fn quiet_tooltip(&mut self) {
        self.tip_timing.press();
    }

    /// How long until a tooltip falls due, if one is waited for.
    pub fn tooltip_wait(
        &self,
        now: Instant,
        style: &crate::TooltipStyle,
    ) -> Option<std::time::Duration> {
        self.tip_timing.wait(now, style)
    }

    /// A surface's event as the tooltip sees it: a press, a key or a scroll quiets it. True
    /// when it was its popup's.
    pub fn tooltip_turn(&mut self, event: &nk_wayland::Event, style: &crate::TooltipStyle) -> bool {
        use nk_wayland::{Event, LayerEvent};
        match event {
            Event::Button { pressed: true, .. }
            | Event::Key(_)
            | Event::Scroll(_)
            | Event::Layer {
                event: LayerEvent::Button { pressed: true, .. } | LayerEvent::Scroll(_),
                ..
            } => self.quiet_tooltip(),
            Event::PopupOverlay { id, event } => {
                return self.tooltip_event(*id, event.clone(), style);
            }
            _ => {}
        }
        false
    }

    /// An event of the tooltip's popup, handled; false when the popup is not the tooltip's.
    pub fn tooltip_event(
        &mut self,
        id: nk_wayland::PopupId,
        event: nk_wayland::PopupEvent,
        style: &crate::TooltipStyle,
    ) -> bool {
        let Some((tip, _)) = self.tip.as_mut().filter(|(t, _)| t.id() == id) else {
            return false;
        };
        if !tip.event(event) {
            self.tip = None;
            self.tip_timing.hidden(Instant::now(), style);
        }
        true
    }

    /// The view whose tooltip is due, for a surface with several: the uppermost one shown that
    /// has something to say.
    pub fn tooltip_view(&self) -> Option<ViewId> {
        (0..self.views.len())
            .rev()
            .find(|&i| self.views[i].shown && self.views[i].view.state().tooltip().is_some())
            .map(ViewId)
    }

    /// Opens, moves, paints or closes the tooltip of what the pointer rests on, or the
    /// keyboard reached, in the view `id` (VIEW.md §27). The tooltip gives way: there is none
    /// while the view is hidden, a list or a popover is open, or the surface says it may not
    /// show one (`allowed`, such as a window that is not active).
    pub fn sync_tooltip(
        &mut self,
        w: &mut Surface,
        id: ViewId,
        allowed: bool,
        look: &crate::WindowStyle,
        text: &mut dyn nk_text::TextBackend,
    ) {
        let now = Instant::now();
        let style = look.tokens.tooltip;
        let room = allowed
            && self.views[id.0].shown
            && self.list.is_none()
            && self.popover.is_none()
            && self.held.is_none();
        let target = self.views[id.0].view.state().tooltip().filter(|_| room);
        self.tip_timing.over(target.as_ref().map(|t| &t.key), now);
        let due = self.tip_timing.due(now, &style).cloned();
        // The one showing goes when it is no longer due, or names another thing, text or look.
        let keep = match (&self.tip, &target) {
            (Some((tip, key)), Some(t)) => {
                due.as_ref() == Some(key)
                    && &t.key == key
                    && tip.text() == t.text
                    && tip.pointing() == t.pointing
            }
            _ => false,
        };
        if !keep && let Some((tip, _)) = self.tip.take() {
            tip.close(w);
            self.tip_timing.hidden(now, &style);
        }
        let Some(crate::TooltipAt {
            key,
            text: words,
            rect,
            pointing,
        }) = target
        else {
            return;
        };
        let side = nk_wayland::PopupSide::BelowCentered;
        if self.tip.is_none() && due.as_ref() == Some(&key) {
            match crate::Tooltip::open(w, look, text, &words, anchor_of(rect), side, pointing) {
                Ok(tip) => {
                    self.tip = Some((tip, key));
                    self.tip_timing.shown();
                }
                Err(error) => {
                    crate::diagnostics::warning(format!("open tooltip {}: {error}", key.0));
                    // Not again on this thing.
                    self.tip_timing.press();
                }
            }
        }
        if let Some((tip, _)) = self.tip.as_mut() {
            let result = tip
                .follow(w, anchor_of(rect), side)
                .and_then(|()| tip.sync(w, look));
            if let Err(error) = result {
                crate::diagnostics::warning(format!("paint tooltip: {error}"));
                if let Some((tip, _)) = self.tip.take() {
                    tip.close(w);
                }
                self.tip_timing.press();
            }
        }
    }

    /// The look changed: the open list takes its owner's new style.
    pub fn restyle_list(&mut self, reduced: bool) {
        if let Some((id, menu)) = &mut self.list {
            menu.restyle(self.views[id.0].view.state(), reduced);
        }
    }
}

impl Host {
    /// Where a view is in its appearing this frame, about `pivot` (`nk::Transition::frame`); None
    /// once it has gone, or for a view that never moves so. A view with a look is drawn even
    /// while hidden: it takes nothing then, but is still seen going.
    pub fn set_appear(&mut self, id: ViewId, appear: Option<(TransitionState, (f64, f64))>) {
        self.views[id.0].appear = appear;
    }

    /// Whether a view is drawn on the surface: shown, or still going, and not on a layer.
    pub fn drawn(&self, id: ViewId) -> bool {
        let slot = &self.views[id.0];
        slot.lift.is_none() && slot.float.is_none() && (slot.shown || slot.appear.is_some())
    }

    /// Paints the surface's views, bottom to top (the order they were added), each moved by
    /// its appearing: `draw` paints one view as only it knows how (its pictures, its own
    /// base without the compositor's glass). What failed to paint, by view; the others are
    /// painted all the same.
    pub fn paint(
        &mut self,
        c: &mut Canvas,
        mut draw: impl FnMut(ViewId, &mut HostView, &mut Canvas) -> Result<(), String>,
    ) -> Vec<(ViewId, String)> {
        let mut failed = vec![];
        for i in 0..self.views.len() {
            if !self.drawn(ViewId(i)) {
                continue;
            }
            let slot = &mut self.views[i];
            let moved = slot
                .appear
                .filter(|(look, _)| *look != TransitionState::SHOWN);
            if let Some((look, pivot)) = moved {
                c.push_zoom(pivot, look.scale);
                c.push_opacity(look.content);
            }
            if let Err(e) = draw(ViewId(i), &mut slot.view, c) {
                failed.push((ViewId(i), e));
            }
            if moved.is_some() {
                c.pop_opacity();
                c.pop_zoom();
            }
        }
        failed
    }

    /// The surface's views' glass together, bottom to top, each moved with its appearing as
    /// its paint is (so the glass and what lies on it move as one): `glass` says one view's,
    /// None for one with none.
    pub fn glass(
        &self,
        mut glass: impl FnMut(ViewId, &HostView) -> Option<ViewGlass>,
    ) -> ViewGlass {
        let mut out = ViewGlass::default();
        for (i, slot) in self.views.iter().enumerate() {
            if !self.drawn(ViewId(i)) {
                continue;
            }
            let Some(mut g) = glass(ViewId(i), &slot.view) else {
                continue;
            };
            if let Some((look, pivot)) = slot.appear {
                look.material(pivot, &mut g.groups, &mut g.states, &mut g.veils);
            }
            out.groups.append(&mut g.groups);
            out.states.append(&mut g.states);
            out.veils.append(&mut g.veils);
        }
        out
    }
}

/// Puts `child` (a view's nodes) under `parent`'s node `under`, as the last of its children.
pub fn splice(parent: &mut nk_a11y::Tree, under: u64, child: nk_a11y::Tree) {
    if let Some(n) = parent.nodes.get_mut(&under) {
        n.children.push(child.root);
    }
    parent.nodes.extend(child.nodes);
}

#[cfg(test)]
mod tests {
    use super::HostView;
    use crate::*;

    fn view() -> HostView {
        let mut v = HostView::new(100);
        v.set_style(crate::tests::tokens(), crate::tests::types(), false);
        v
    }

    fn panel(key: &str) -> Node {
        crate::Frame::new(
            format!("{key}/pane"),
            Corner::Pill,
            crate::Button::new(format!("{key}/ok"), "OK", "ok"),
        )
        .glass()
        .into()
    }

    #[test]
    fn the_host_is_transient_while_a_view_is_open_and_a_cleared_grab_closes_them_all() {
        let mut host = crate::Host::new();
        let row = host.add(view(), crate::Takes::Panes);
        let panel = host.add(view(), crate::Takes::Bounds);
        let menu = host.add(view(), crate::Takes::Bounds);
        assert!(!host.transient(), "nothing open");
        host.set_transient(panel, true);
        host.set_transient(menu, true);
        // Open is the app's word, apart from shown: a panel hidden under an editor is open.
        host.show(panel, false);
        assert!(host.transient());
        assert_eq!(host.grab_cleared(), vec![panel, menu]);
        assert!(
            !host.transient(),
            "a cleared grab closes every transient view"
        );
        assert!(host.grab_cleared().is_empty());
        let _ = row;
    }

    #[test]
    fn a_view_shown_under_a_point_takes_its_natural_size_centred_and_stays_in_its_room() {
        let mut v = view();
        let tree = panel("p");
        let text = &mut crate::tests::backend();
        assert!(v.show_under(&tree, (500., 40.), (4., 1916.), 1., text));
        let b = v.bounds();
        assert!(
            b[2] > 1. && b[2] < 300.,
            "its natural width, not the room's: {b:?}"
        );
        assert!(b[3] > 1., "its natural height: {b:?}");
        assert!(
            (b[0] + b[2] / 2. - 500.).abs() <= 0.5,
            "centred under the point: {b:?}"
        );
        assert_eq!(b[1], 40.);
        let pane = v.panes().next().unwrap().1;
        assert_eq!(pane, b, "the pane is the view");
        // At the room's edges it moves only as far as keeps it inside.
        assert!(v.show_under(&tree, (0., 40.), (4., 1916.), 1., text));
        assert_eq!(v.bounds()[0], 4.);
        assert!(v.show_under(&tree, (1920., 40.), (4., 1916.), 1., text));
        let b = v.bounds();
        assert_eq!(b[0] + b[2], 1916.);
        // With no style there is nothing to show.
        assert!(!HostView::new(1).show_under(&tree, (0., 0.), (0., 100.), 1., text));
    }

    #[test]
    fn a_view_takes_the_pointer_only_on_its_panes_and_answers_for_its_own_ids() {
        let mut v = view();
        let tree: Node = crate::Column::new("col", vec![panel("a"), panel("b")])
            .gap(Space::S6)
            .into();
        assert!(v.show(
            &tree,
            [100., 50., 300., 400.],
            1.,
            &mut crate::tests::backend()
        ));
        let panes: Vec<_> = v.panes().map(|(k, r)| (k.0.clone(), r)).collect();
        assert_eq!(panes.len(), 2);
        let (a, b) = (panes[0].1, panes[1].1);
        assert!(v.takes_pointer((a[0] + 1., a[1] + 1.)));
        let gap = (a[1] + a[3] + b[1]) / 2.;
        assert!(
            !v.takes_pointer((a[0] + 1., gap)),
            "the gap between panes is not the view's"
        );
        assert!(!v.takes_pointer((10., 10.)), "outside the view");

        let root = nk_a11y::Node::new(1, nk_a11y::Role::Panel, "Panel");
        let tree = v.semantics(root, 2);
        let ok = tree
            .nodes
            .values()
            .find(|n| n.role == nk_a11y::Role::Button)
            .map(|n| n.id)
            .unwrap();
        assert!(v.knows(ok) && !v.knows(999_999));
        assert_eq!(
            v.request(999_999, true),
            None,
            "another view's id is not this one's"
        );
        let a = v.request(ok, true).unwrap().unwrap();
        assert_eq!(a.action, "ok");
    }

    #[test]
    fn a_view_without_a_style_shows_nothing() {
        let mut v = HostView::new(100);
        assert!(!v.show(
            &panel("a"),
            [0., 0., 100., 100.],
            1.,
            &mut crate::tests::backend()
        ));
        assert_eq!(v.panes().count(), 0);
    }

    fn laid(tree: Node, bounds: [f64; 4]) -> HostView {
        let mut v = view();
        v.show(&tree, bounds, 1., &mut crate::tests::backend());
        v
    }

    #[test]
    fn the_host_paints_its_views_in_order_and_moves_a_going_view_s_paint_and_glass_alike() {
        use super::{Host, Takes, ViewGlass};
        use crate::TransitionState;
        use nk_wayland::{Group, Pane, Shadow, Tone};
        let mut host = Host::new();
        let row = host.add(laid(panel("a"), [0., 0., 100., 30.]), Takes::Panes);
        let centre = host.add(laid(panel("b"), [100., 40., 200., 200.]), Takes::Bounds);
        let cards = host.add(laid(panel("c"), [0., 300., 100., 50.]), Takes::Panes);
        // The centre was hidden (it takes nothing now) and is still going.
        host.show(centre, false);
        let going = TransitionState {
            formed: 0.5,
            content: 0.25,
            scale: 0.5,
        };
        let pivot = (300., 40.);
        host.set_appear(centre, Some((going, pivot)));
        assert!(host.drawn(centre) && host.at((150., 100.)).is_none());
        let mut c = nk_render::Canvas::new(400, 400, 1.);
        let mut order = vec![];
        let failed = host.paint(&mut c, |id, _, _| {
            order.push(id);
            if id == cards {
                Err("no art".into())
            } else {
                Ok(())
            }
        });
        assert_eq!(
            order,
            vec![row, centre, cards],
            "bottom to top, the going view too"
        );
        assert_eq!(failed.len(), 1);
        assert_eq!(
            failed[0].0, cards,
            "one view failing does not stop the others"
        );
        // Its glass moves as its paint does: scaled about the pivot and half formed.
        let tone = Tone {
            saturation: 1.,
            ceiling: 1.,
            lift: 0.,
            gain: 1.,
            wash: [0.; 4],
            ambient: 0.,
            ambient_lift: 0.,
            ambient_gain: 0.,
        };
        let shadow = Shadow {
            opacity_small: 0.,
            opacity_large: 0.,
            blur_small: 0.,
            blur_large: 0.,
            offset: 0.,
        };
        let pane = |x, y, w, h| Pane {
            x,
            y,
            width: w,
            height: h,
            radius: 10.,
            exponent: 2.,
            pointer: None,
        };
        let glass = host.glass(|_, view| {
            let b = view.bounds();
            Some(ViewGlass::new(
                vec![Group {
                    fusion: None,
                    clip: None,
                    opacity: 1.,
                    tone,
                    shadow,
                    shapes: vec![pane(b[0], b[1], b[2], b[3])],
                }],
                vec![],
            ))
        });
        assert_eq!(glass.groups.len(), 3);
        let moved = &glass.groups[1];
        assert_eq!(moved.opacity, 0.5);
        let p = moved.shapes[0];
        assert_eq!((p.x, p.y, p.width, p.height), (200., 40., 100., 100.));
        assert_eq!(
            glass.groups[0].shapes[0].width, 100.,
            "a view at rest is not moved"
        );
        // Gone: neither painted nor glass.
        host.set_appear(centre, None);
        let mut order = vec![];
        host.paint(&mut c, |id, _, _| {
            order.push(id);
            Ok(())
        });
        assert_eq!(order, vec![row, cards]);
        assert_eq!(
            host.glass(|_, _| Some(ViewGlass::default())).groups.len(),
            0
        );
    }

    #[test]
    fn the_input_region_is_what_the_shown_views_take_grown_to_whole_pixels() {
        use super::{Host, Takes};
        let mut host = Host::new();
        let whole = host.add(laid(panel("p"), [10.5, 4.25, 100., 50.]), Takes::Bounds);
        let hidden = host.add(laid(panel("q"), [300., 0., 40., 40.]), Takes::Bounds);
        host.show(hidden, false);
        // Grown out to the pixels it touches: 10..111 by 4..55.
        assert_eq!(host.input_region(), vec![[10, 4, 101, 51]]);
        // Clipped, only where it is seen; hidden, nothing.
        host.clip(whole, Some([0., 0., 50., 20.]));
        assert_eq!(host.input_region(), vec![[10, 4, 40, 16]]);
        host.show(whole, false);
        assert!(host.input_region().is_empty());
    }

    #[test]
    fn a_surface_event_reaches_the_view_under_the_pointer_and_the_rest_is_the_apps() {
        use super::{Host, Takes};
        use nk_wayland::{Event, PointerModifiers};
        let now = std::time::Instant::now();
        let mut host = Host::new();
        let left = host.add(laid(panel("p"), [0., 0., 100., 100.]), Takes::Bounds);
        let right = host.add(laid(panel("q"), [200., 0., 100., 100.]), Takes::Bounds);
        let r = host.event(&Event::Motion(250., 50.), now);
        assert!(r.taken);
        assert_eq!(host.at((250., 50.)), Some(right));
        // A press goes where the pointer last was, and keeps there.
        let press = Event::Button {
            button: 0x110,
            pressed: true,
            serial: 1,
            time: 0,
            modifiers: PointerModifiers::default(),
        };
        let r = host.event(&press, now);
        assert!(r.taken && r.text_input);
        assert_eq!(host.pressed(), Some(right));
        host.event(&Event::Motion(50., 50.), now);
        assert_eq!(host.pressed(), Some(right), "a press stays in its view");
        let release = Event::Button {
            button: 0x110,
            pressed: false,
            serial: 2,
            time: 0,
            modifiers: PointerModifiers::default(),
        };
        host.event(&release, now);
        assert_eq!(host.pressed(), None);
        assert_eq!(host.at((50., 50.)), Some(left));
        // Another button, a configure, a key with no view holding the keyboard: the app's.
        let middle = Event::Button {
            button: 0x112,
            pressed: true,
            serial: 3,
            time: 0,
            modifiers: PointerModifiers::default(),
        };
        assert!(!host.event(&middle, now).taken);
        assert!(!host.event(&Event::Configure, now).taken);
        assert!(host.event(&Event::PointerLeave, now).taken);
    }

    #[test]
    fn a_control_offers_a_reader_its_named_actions_while_it_is_enabled() {
        use super::{Host, Takes};
        for enabled in [true, false] {
            let tile = crate::widgets::Button::new("tile", "Volume", "open")
                .reader_action("Move up", "Subir")
                .enabled(enabled);
            let mut host = Host::new();
            let view = host.add(laid(tile.into(), [0., 0., 100., 100.]), Takes::Bounds);
            let root = nk_a11y::Node::new(1, nk_a11y::Role::Window, "");
            let tree = host.view_mut(view).semantics(root, 2);
            let node = tree.nodes.values().find(|n| n.name == "Volume").unwrap();
            let named = nk_a11y::Action::Named("Move up");
            assert_eq!(node.actions.contains(&named), enabled);
            assert_eq!(
                node.action_labels.get("Move up").map(String::as_str),
                enabled.then_some("Subir")
            );
            let mut ask = |name: &str| {
                host.answer(nk_a11y::Request::Named(node.id, name.into()))
                    .unwrap()
                    .1
                    .map(|a| (a.key.0, a.action))
            };
            assert_eq!(
                ask("Move up"),
                enabled.then(|| ("tile".into(), "Move up".into()))
            );
            assert_eq!(ask("Remove"), None, "one it never offered");
        }
    }

    #[test]
    fn a_reader_s_request_is_answered_by_the_view_whose_control_it_names() {
        use super::{Host, Takes};
        let mut host = Host::new();
        let left = host.add(laid(panel("p"), [0., 0., 100., 100.]), Takes::Bounds);
        let right = host.add(laid(panel("q"), [200., 0., 100., 100.]), Takes::Bounds);
        let root = || nk_a11y::Node::new(1, nk_a11y::Role::Window, "");
        let first = host.view_mut(left).semantics(root(), 2);
        let second = host.view_mut(right).semantics(root(), 100);
        let id = |tree: &nk_a11y::Tree, name: &str| {
            tree.nodes
                .values()
                .find(|n| n.role == nk_a11y::Role::Button && n.name == name)
                .map(|n| n.id)
                .unwrap()
        };
        let (p, q) = (id(&first, "OK"), id(&second, "OK"));
        assert_ne!(p, q);
        let (v, a) = host.answer(nk_a11y::Request::Activate(q)).unwrap();
        assert_eq!(v, right);
        assert_eq!(a.unwrap().key, "q/ok".into());
        let (v, a) = host.answer(nk_a11y::Request::Focus(p)).unwrap();
        assert_eq!((v, a), (left, None));
        assert!(host.answer(nk_a11y::Request::Activate(999)).is_none());
        // A hidden view answers nothing.
        host.show(right, false);
        assert!(host.answer(nk_a11y::Request::Activate(q)).is_none());
    }

    #[test]
    fn the_host_routes_the_pointer_to_the_view_under_it_and_keeps_a_press_in_its_view() {
        use super::{Host, Takes};
        let mut host = Host::new();
        // A panel that is one piece on the left, cards with gaps on the right.
        let whole = host.add(laid(panel("p"), [0., 0., 200., 200.]), Takes::Bounds);
        let cards = host.add(
            laid(
                crate::Column::new("col", vec![panel("a"), panel("b")])
                    .gap(Space::S6)
                    .into(),
                [300., 0., 200., 400.],
            ),
            Takes::Panes,
        );
        let a = host.view(cards).panes().next().unwrap().1;
        let on_a = (a[0] + a[2] / 2., a[1] + a[3] / 2.);
        assert_eq!(
            host.at((5., 190.)),
            Some(whole),
            "a panel takes its whole bounds"
        );
        assert_eq!(host.at(on_a), Some(cards));
        assert_eq!(
            host.at((310., a[1] + a[3] + 1.)),
            None,
            "the gap under a card is not taken"
        );
        // A press on a card keeps the pointer in its view, even over the panel.
        assert_eq!(
            host.press(on_a, std::time::Instant::now()).map(|(v, _)| v),
            Some(cards)
        );
        host.motion((5., 5.));
        let (from, _) = host.release(std::time::Instant::now()).unwrap();
        assert_eq!(from, cards, "the release goes to the view pressed");
        // A hidden view takes nothing, and its rects leave the input region.
        let before = host.pointer_rects().len();
        host.show(whole, false);
        assert_eq!(host.at((5., 5.)), None);
        assert_eq!(host.pointer_rects().len(), before - 1);
    }

    #[test]
    fn a_clipped_view_takes_the_pointer_only_where_it_is_seen_unless_pressed_in_it() {
        use super::{Host, Takes};
        let mut host = Host::new();
        let list = host.add(laid(panel("p"), [0., 0., 200., 400.]), Takes::Bounds);
        host.clip(list, Some([0., 0., 200., 100.]));
        assert_eq!(host.at((5., 50.)), Some(list));
        assert_eq!(host.at((5., 150.)), None, "scrolled out of its viewport");
        assert_eq!(host.pointer_rects(), vec![[0., 0., 200., 100.]]);
        host.press((5., 50.), std::time::Instant::now());
        host.motion((5., 150.));
        assert_eq!(
            host.pressed(),
            Some(list),
            "a held press follows the pointer out"
        );
        assert_eq!(
            host.release(std::time::Instant::now()).map(|(v, _)| v),
            Some(list)
        );
    }

    #[test]
    fn the_host_answers_a_reader_with_the_view_whose_control_it_names() {
        use super::{Host, Takes};
        let mut host = Host::new();
        let first = host.add(laid(panel("p"), [0., 0., 200., 200.]), Takes::Bounds);
        let second = host.add(laid(panel("q"), [300., 0., 200., 200.]), Takes::Bounds);
        let t1 = host
            .view_mut(first)
            .semantics(nk_a11y::Node::new(10, nk_a11y::Role::Panel, "One"), 100);
        let t2 = host
            .view_mut(second)
            .semantics(nk_a11y::Node::new(20, nk_a11y::Role::Panel, "Two"), 1000);
        let button = |t: &nk_a11y::Tree| {
            t.nodes
                .values()
                .find(|n| n.role == nk_a11y::Role::Button)
                .unwrap()
                .id
        };
        let (b1, b2) = (button(&t1), button(&t2));
        assert_eq!(host.knows(b1), Some(first));
        assert_eq!(host.knows(b2), Some(second));
        let (v, a) = host.request(b2, true).unwrap();
        assert_eq!((v, a.unwrap().action.as_str()), (second, "ok"));
        // The two trees under one root.
        let mut tree = nk_a11y::Tree {
            root: 1,
            nodes: [(1, nk_a11y::Node::new(1, nk_a11y::Role::Window, "Surface"))].into(),
        };
        super::splice(&mut tree, 1, t1);
        super::splice(&mut tree, 1, t2);
        assert_eq!(tree.nodes[&1].children, [10, 20]);
        host.show(second, false);
        assert_eq!(host.knows(b2), None, "a hidden view answers nothing");
    }
}
