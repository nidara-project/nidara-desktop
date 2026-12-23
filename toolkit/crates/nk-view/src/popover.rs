// SPDX-License-Identifier: LGPL-3.0-or-later
//! The popover (VIEW.md §28; `Gtk.Popover`, AppKit's `NSPopover`, SwiftUI's `.popover`): a
//! popup over a surface that holds controls the user acts on (a slider, switches, a list,
//! buttons), opened by a press on what it belongs to and pointing at it. It takes the
//! pointer and the keyboard while it is open, and a press outside it, Escape, or the
//! compositor closes it. What it holds is a view of its own, laid out and painted here; what
//! its controls do comes back to the host as activations, as the host's own would.
//!
//! A menu is a popover whose content is a list of commands (`nk::PopupMenu`, `Gtk.PopoverMenu`):
//! both stand on `Shell`, the one popup they share (where it goes, its size, its glass with or
//! without a pointer, its opaque ground without the glass, D5), so the two look and close
//! alike. A tooltip is not a popover: it takes nothing (§27). It stands on `Shell` too, opened
//! passive (`Shell::passive`: no grab) and a gap apart from what it names.
use crate::bubble;
use crate::components::ComponentContext;
use crate::state::{Activated, ViewState};
use crate::view::{Key, Node};
use crate::window::WindowStyle;
use nk_a11y::{Bounds, NodeId, Role, Tree};
use nk_text::TextBackend;
use nk_wayland::{
    LayerEvent, Material, MenuPopupPlacement, Pane, PopupEvent, PopupId, PopupPlacement, PopupSide,
    Result, Surface,
};
use std::time::Instant;

/// Where its regions' ids start, clear of the host's own view and a menu's.
const REGIONS: u32 = 3_000_000;
/// Escape.
const ESCAPE: u32 = 0xff1b;

/// Where a popover (or a menu) opens, and how.
#[derive(Clone, Copy, Debug)]
pub struct PopoverPlacement {
    /// What opened it, in the host surface's coordinates (a pointer's spot is 1 × 1).
    pub anchor: [i32; 4],
    pub side: PopupSide,
    /// The press or key that opened it: the popup's grab.
    pub grab: Option<u32>,
    /// A glass bubble with a pointer toward the anchor; else a pane by its short side.
    pub pointer: bool,
    /// The anchor's right edge is its right edge, not its left (a bar's right side).
    pub align_end: bool,
    /// The most what a popover holds may be wide, its padding outside, when it asks for more
    /// than the tokens' most (a window chooser's row of pictures); None: the tokens'. A menu
    /// ignores it.
    pub widest: Option<f64>,
    /// The span, left to right in the host surface's coordinates, it is kept inside when it
    /// opens below or above what opened it: a bar's menus keep the gap its capsules keep
    /// from the output's edges. None: the compositor slides it against the output's edge.
    pub room: Option<(i32, i32)>,
}

/// The anchor `at` moved sideways just enough that a popup `width` wide, opening on `side`
/// of it, lies inside `room`. Only for the sides below and above: beside an anchor, moving
/// it would part the popup from what opened it.
fn kept(at: [i32; 4], width: i32, side: PopupSide, room: Option<(i32, i32)>) -> [i32; 4] {
    let Some((lo, hi)) = room else {
        return at;
    };
    let left = match side {
        PopupSide::BelowCentered | PopupSide::AboveCentered => at[0] + at[2] / 2 - width / 2,
        PopupSide::Below | PopupSide::Above => at[0],
        _ => return at,
    };
    let shift = if left < lo {
        lo - left
    } else if left + width > hi {
        // A popup wider than the room keeps its left edge in it.
        (hi - width - left).max(lo - left)
    } else {
        0
    };
    [at[0] + shift, at[1], at[2], at[3]]
}

/// The popup a popover and a menu share: placed against what opened it, sized by what it
/// holds (with the pointer's room when it points), on the panel's glass Hyalo paints, or on
/// an opaque ground of its own without it.
pub(crate) struct Shell {
    id: PopupId,
    anchor: [i32; 4],
    side: PopupSide,
    pointer: bool,
    room: Option<(i32, i32)>,
    /// How far a plain one stands from its anchor (a tooltip's gap; a popover's is none).
    gap: i32,
    /// What it holds, and the popup's size (with the pointer's room).
    natural: (u32, u32),
    size: (u32, u32),
    /// Where it was placed, and for which anchor: the body and its pointer follow both.
    placed: Option<([i32; 4], [i32; 4])>,
    /// Its content's place in the popup, beside the pointer's room.
    body: [f64; 4],
    material: Option<Material>,
}

impl Shell {
    /// Opens a popup of `window` for content `natural` big.
    pub(crate) fn open(
        window: &mut Surface,
        natural: (u32, u32),
        at: PopoverPlacement,
    ) -> Result<Self> {
        let size = sized(natural, at.side, at.pointer);
        let mut anchor = at.anchor;
        if at.align_end {
            anchor = [
                anchor[0] + anchor[2] - size.0 as i32,
                anchor[1],
                size.0 as i32,
                anchor[3],
            ];
        }
        let id = window.open_menu_popup(MenuPopupPlacement {
            placement: PopupPlacement {
                anchor: kept(anchor, size.0 as i32, at.side, at.room),
                size,
            },
            workarea: None,
            side: at.side,
            parent: None,
            grab_serial: at.grab,
        })?;
        Ok(Self {
            id,
            anchor,
            side: at.side,
            pointer: at.pointer,
            room: at.room,
            gap: 0,
            natural,
            size,
            placed: None,
            body: [0., 0., f64::from(natural.0), f64::from(natural.1)],
            material: None,
        })
    }

    /// Opens a passive popup of `window` for content `natural` big (a tooltip's): no grab, it
    /// never takes the pointer, the keyboard or a press. Plain, it stands `gap` from `anchor`.
    pub(crate) fn passive(
        window: &mut Surface,
        natural: (u32, u32),
        anchor: [i32; 4],
        side: PopupSide,
        pointer: bool,
        gap: i32,
    ) -> Result<Self> {
        let size = sized(natural, side, pointer);
        let id = window.open_passive_popup(
            PopupPlacement {
                anchor: spaced(anchor, side, pointer, gap),
                size,
            },
            side,
        )?;
        Ok(Self {
            id,
            anchor,
            side,
            pointer,
            room: None,
            gap,
            natural,
            size,
            placed: None,
            body: [0., 0., f64::from(natural.0), f64::from(natural.1)],
            material: None,
        })
    }

    pub(crate) fn id(&self) -> PopupId {
        self.id
    }

    pub(crate) fn size(&self) -> (u32, u32) {
        self.size
    }

    /// Its content's place in the popup.
    pub(crate) fn body(&self) -> [f64; 4] {
        self.body
    }

    /// Follows what opened it to a new place, at the same size.
    pub(crate) fn follow(
        &mut self,
        window: &mut Surface,
        anchor: [i32; 4],
        side: PopupSide,
    ) -> Result<()> {
        if anchor == self.anchor && side == self.side {
            return Ok(());
        }
        (self.anchor, self.side) = (anchor, side);
        self.reposition(window)
    }

    /// Its content is `natural` big now: the popup grows or shrinks to it.
    pub(crate) fn resize(&mut self, window: &mut Surface, natural: (u32, u32)) -> Result<()> {
        if natural == self.natural {
            return Ok(());
        }
        self.natural = natural;
        self.reposition(window)
    }

    fn reposition(&mut self, window: &mut Surface) -> Result<()> {
        self.size = sized(self.natural, self.side, self.pointer);
        self.placed = None;
        window.reposition_popup_overlay(
            self.id,
            PopupPlacement {
                anchor: kept(
                    spaced(self.anchor, self.side, self.pointer, self.gap),
                    self.size.0 as i32,
                    self.side,
                    self.room,
                ),
                size: self.size,
            },
            0,
        )
    }

    pub(crate) fn close(self, window: &mut Surface) {
        window.close_menu_popup(self.id);
    }

    /// Placed again at the next `place`: a new appearance changes its glass.
    pub(crate) fn invalidate(&mut self) {
        self.placed = None;
    }

    /// Where its content goes for the place Hyalo gave it: true when that is new (its
    /// content is laid out again in `body`), false when it is where it was. None before Hyalo
    /// configured it.
    pub(crate) fn place(
        &mut self,
        window: &Surface,
        look: &WindowStyle,
        radius: f64,
    ) -> Option<bool> {
        let geometry = window.popup_overlay_geometry(self.id)?;
        if self.placed == Some((geometry, self.anchor)) {
            return Some(false);
        }
        self.placed = Some((geometry, self.anchor));
        let (width, height) = (f64::from(geometry[2].max(1)), f64::from(geometry[3].max(1)));
        let radius = radius.min(width.min(height) / 2.);
        let (body, pane) = self
            .pointer
            .then(|| bubble::place(geometry, self.anchor, radius))
            .flatten()
            .unwrap_or((
                [0., 0., width, height],
                Pane {
                    x: 0.,
                    y: 0.,
                    width,
                    height,
                    radius,
                    exponent: 2.,
                    pointer: None,
                },
            ));
        self.body = body;
        self.material = look
            .panel
            .at(pane.width.min(pane.height))
            .ok()
            .map(|mut m| {
                m.shapes = vec![pane];
                m
            });
        Some(true)
    }

    /// A frame of it: `paint` draws its content; without the compositor's glass (D5) it is
    /// first given an opaque ground of `ground`'s colour, rounded by `radius`, under its
    /// body. With the glass, Hyalo draws the glass's edge, so it draws no rim. True when the
    /// frame went out.
    pub(crate) fn present(
        &mut self,
        window: &mut Surface,
        radius: f64,
        ground: nk_render::Color,
        paint: impl FnOnce(&mut nk_render::Canvas) -> std::result::Result<(), String>,
    ) -> Result<bool> {
        self.present_with(window, radius, ground, vec![], paint)
    }

    /// Whether Hyalo paints its glass now.
    pub(crate) fn on_glass(&self, window: &Surface) -> bool {
        self.material.is_some() && window.supports_material()
    }

    /// `present`, with what its content asks of the glass (`ViewState::frame`'s states).
    pub(crate) fn present_with(
        &mut self,
        window: &mut Surface,
        radius: f64,
        ground: nk_render::Color,
        states: Vec<nk_wayland::StateRegion>,
        paint: impl FnOnce(&mut nk_render::Canvas) -> std::result::Result<(), String>,
    ) -> Result<bool> {
        if let Some(material) = &mut self.material {
            material.states = states;
        }
        let Some(mut frame) = window.popup_overlay_frame(self.id)? else {
            return Ok(false);
        };
        frame.material &= self.material.is_some();
        let mut c = nk_render::Canvas::new(frame.pixel_width, frame.pixel_height, frame.scale);
        if !frame.material {
            let mut colour = ground;
            colour.components[3] = 1.;
            let [x, y, w, h] = self.body;
            let radius = radius.min(w.min(h) / 2.);
            c.rounded_rect(
                nk_text::Rect {
                    x: x as f32,
                    y: y as f32,
                    width: w as f32,
                    height: h as f32,
                },
                radius,
                colour,
            );
        }
        paint(&mut c)?;
        let bytes = c.finish();
        window.paint_popup_overlay(self.id, frame, &bytes, self.material.as_ref())
    }

    /// Its origin in the host surface's coordinates, for its reader nodes.
    pub(crate) fn origin(&self, window: &Surface) -> Option<(i32, i32)> {
        window.menu_popup_origin(self.id)
    }
}

/// The popup's size: its content's, with the pointer's room when it has one; even across the
/// side it stands on, so the compositor's whole-pixel centring (by halving) does not shift it
/// half a pixel.
pub(crate) fn sized(natural: (u32, u32), side: PopupSide, pointer: bool) -> (u32, u32) {
    if pointer {
        return bubble::with_pointer(natural, side);
    }
    let even = |v: u32| v + v % 2;
    match side {
        PopupSide::Below
        | PopupSide::Above
        | PopupSide::AboveCentered
        | PopupSide::BelowCentered => (even(natural.0), natural.1),
        _ => (natural.0, even(natural.1)),
    }
}

/// What a popup is placed against: the anchor, grown by `gap` toward the sides it may stand
/// on when it is plain, so it stands apart from what opened it (Hyalo may flip it to the
/// other side; the gap is there too). A pointing one touches it: its pointer is the gap.
pub(crate) fn spaced(anchor: [i32; 4], side: PopupSide, pointer: bool, gap: i32) -> [i32; 4] {
    if pointer || gap == 0 {
        return anchor;
    }
    let [x, y, w, h] = anchor;
    match side {
        PopupSide::Below
        | PopupSide::Above
        | PopupSide::AboveCentered
        | PopupSide::BelowCentered => [x, y - gap, w, h + 2 * gap],
        _ => [x - gap, y, w + 2 * gap, h],
    }
}

/// What an event on the popover came to.
#[derive(Clone, Debug, PartialEq)]
pub enum PopoverOutcome {
    None,
    /// It closed: Escape, a press elsewhere, the compositor.
    Closed,
    /// One of its controls acted: the host's, as its own controls' are.
    Activated(Activated),
}

/// A popover: `content` in a popup of a surface (`Shell`), its own view, which takes the
/// pointer and the keys while it is open. The host routes the popup's events to `event`,
/// gives it new content when its model changes (`set_content`), and paints it (`sync`).
pub struct Popover {
    shell: Shell,
    name: String,
    content: Node,
    view: ViewState,
    first_id: NodeId,
    scale: f64,
    /// The most it may be wide (`PopoverPlacement::widest`, else the tokens').
    widest: Option<f64>,
    /// Its content is laid out again before the next frame.
    stale: bool,
    dirty: bool,
}

impl Popover {
    /// Opens `content` in a popup of `window` against `at`, its reader's ids from `first_id`
    /// on (the host keeps a range of its own for them). `name` is what a reader calls it.
    /// Opened from the keyboard (`keys`), its first control has the focus, ring shown.
    #[allow(clippy::too_many_arguments)]
    pub fn open(
        window: &mut Surface,
        name: impl Into<String>,
        content: Node,
        at: PopoverPlacement,
        keys: bool,
        first_id: NodeId,
        look: &WindowStyle,
        text: &mut dyn TextBackend,
    ) -> Result<Self> {
        let scale = window.scale().max(1.);
        let mut view = ViewState::new(REGIONS);
        let tokens = look.tokens.with_types(&look.types);
        let natural = measure(&mut view, &content, scale, tokens, text, at.widest);
        let shell = Shell::open(window, natural, at)?;
        let mut popover = Self {
            shell,
            name: name.into(),
            content,
            view,
            first_id,
            scale,
            widest: at.widest,
            stale: true,
            dirty: true,
        };
        popover.lay_out(tokens, text);
        let root: Key = popover.content.key.clone();
        if popover.view.focus_first_under(&root) && keys {
            popover.view.show_ring();
        }
        Ok(popover)
    }

    /// The popup it is on, to route `Event::PopupOverlay` by.
    pub fn id(&self) -> PopupId {
        self.shell.id()
    }

    /// Follows what opened it to a new place, at the same size.
    pub fn follow(
        &mut self,
        window: &mut Surface,
        anchor: [i32; 4],
        side: PopupSide,
    ) -> Result<()> {
        self.shell.follow(window, anchor, side)
    }

    /// What it holds now, after the host's model changed: laid out again, and the popup
    /// grown or shrunk to it. The same content changes nothing.
    pub fn set_content(
        &mut self,
        window: &mut Surface,
        content: Node,
        look: &WindowStyle,
        text: &mut dyn TextBackend,
    ) -> Result<()> {
        if content == self.content {
            return Ok(());
        }
        self.content = content;
        let tokens = look.tokens.with_types(&look.types);
        let natural = measure(
            &mut self.view,
            &self.content,
            self.scale,
            tokens,
            text,
            self.widest,
        );
        self.lay_out(tokens, text);
        self.shell.resize(window, natural)
    }

    pub fn close(self, window: &mut Surface) {
        self.shell.close(window);
    }

    /// A new appearance: laid out and painted again, its glass taken anew.
    pub fn restyle(&mut self, reduced: bool) {
        self.view.set_reduced_motion(reduced);
        self.shell.invalidate();
        self.stale = true;
        self.dirty = true;
    }

    /// Whether something in it is still moving, so the host keeps calling `sync`.
    pub fn animating(&self) -> bool {
        self.view.animating()
    }

    /// The popup's events: configured, done, a key or the pointer.
    pub fn event(&mut self, event: PopupEvent) -> PopoverOutcome {
        match event {
            PopupEvent::Done => PopoverOutcome::Closed,
            PopupEvent::Configure => {
                self.dirty = true;
                PopoverOutcome::None
            }
            PopupEvent::FrameDone | PopupEvent::Repositioned(_) => PopoverOutcome::None,
            PopupEvent::Key(key) => self.key(&key),
            PopupEvent::Input(input) => self.pointer(input),
        }
    }

    /// A key while it is open: Escape closes it; the rest are its controls', Tab moving
    /// among them.
    pub fn key(&mut self, key: &nk_wayland::Key) -> PopoverOutcome {
        if key.sym == ESCAPE && !key.ctrl && !key.alt && !key.shift {
            return PopoverOutcome::Closed;
        }
        let (_, activated) = self.view.key_event(key);
        self.dirty = true;
        activated.map_or(PopoverOutcome::None, PopoverOutcome::Activated)
    }

    fn pointer(&mut self, input: LayerEvent) -> PopoverOutcome {
        match input {
            LayerEvent::Motion(x, y) => {
                self.dirty |= self.view.pointer_motion(x, y);
                if let Some(a) = self.view.take_drag_change() {
                    return PopoverOutcome::Activated(a);
                }
            }
            LayerEvent::Leave => self.dirty |= self.view.pointer_leave(),
            LayerEvent::Scroll(amount) => self.dirty |= self.view.scroll(amount.into()),
            LayerEvent::Button { pressed, x, y, .. } => {
                self.view.pointer_motion(x, y);
                let a = self.view.button(pressed, Instant::now());
                self.dirty = true;
                if let Some(a) = a {
                    return PopoverOutcome::Activated(a);
                }
            }
            _ => {}
        }
        PopoverOutcome::None
    }

    /// Whether a reader's node is one of its own.
    pub fn owns(&self, id: NodeId) -> bool {
        id == self.first_id || self.view.semantic_keys().contains_key(&id)
    }

    /// A reader's request on one of its nodes: focus it, activate it, set its value or its
    /// text.
    pub fn reader(&mut self, request: nk_a11y::Request) -> Option<Activated> {
        use crate::components::Request as Ask;
        use nk_a11y::Request::*;
        let id = match &request {
            Focus(id) | Activate(id) | SetText(id, _) | SetSelection(id, _) | SetValue(id, _) => {
                *id
            }
            Named(..) => return None,
        };
        let key = self.view.semantic_keys().remove(&id)?;
        self.dirty = true;
        match request {
            Focus(_) => self.view.request(&key, false),
            Activate(_) => self.view.request(&key, true),
            SetValue(_, v) => self.view.request_value(&key, v),
            SetText(_, text) => self.view.respond(&key, Ask::SetText(text)),
            SetSelection(_, range) => self.view.respond(&key, Ask::SetSelection(range)),
            Named(..) => None,
        }
    }

    /// A step of what moves in it; what that activates comes back.
    pub fn tick(&mut self, look: &WindowStyle, text: &mut dyn TextBackend) -> Vec<Activated> {
        self.dirty |= self.view.blink_caret(Instant::now());
        if !self.view.animating() {
            return vec![];
        }
        self.dirty = true;
        self.view
            .tick(look.tokens.with_types(&look.types), text, Instant::now())
            .activated
    }

    fn lay_out(&mut self, tokens: ComponentContext<'_>, text: &mut dyn TextBackend) {
        let pad = tokens.tokens.popover.padding;
        let body = self.shell.body();
        self.view.layout_in(
            &self.content,
            [
                body[0] + pad,
                body[1] + pad,
                (body[2] - 2. * pad).max(1.),
                (body[3] - 2. * pad).max(1.),
            ],
            self.scale,
            tokens,
            text,
            Instant::now(),
        );
        self.stale = false;
        self.dirty = true;
    }

    /// Lays out and paints for the place Hyalo configured, when anything changed. True when a
    /// new frame went out (the semantics follow it).
    pub fn sync(
        &mut self,
        window: &mut Surface,
        look: &WindowStyle,
        text: &mut dyn TextBackend,
        glyphs: &mut crate::Glyphs,
    ) -> Result<bool> {
        let menu = &look.tokens.dropdown.menu;
        let tokens = look.tokens.with_types(&look.types);
        match self.shell.place(window, look, menu.radius) {
            None => return Ok(false),
            Some(true) => self.stale = true,
            Some(false) => {}
        }
        if self.stale {
            self.lay_out(tokens, text);
        }
        if !self.dirty {
            return Ok(false);
        }
        self.view.set_on_glass(self.shell.on_glass(window));
        let states = self.view.frame(&look.tokens, Instant::now()).states;
        let view = &self.view;
        if self
            .shell
            .present_with(window, menu.radius, menu.background, states, |c| {
                view.paint_with_glyphs(c, tokens, glyphs, None, false)
            })?
        {
            self.dirty = false;
            return Ok(true);
        }
        Ok(false)
    }

    /// Its nodes for the host's reader tree, at the popup's place in the host surface's
    /// coordinates: a panel named by its name, holding its content. One provider, no second
    /// window.
    pub fn semantics(&mut self, window: &Surface) -> Option<Tree> {
        let origin = self.shell.origin(window)?;
        let size = self.shell.size();
        let mut root = nk_a11y::Node::new(self.first_id, Role::Panel, self.name.clone());
        root.bounds = Bounds {
            x: 0.,
            y: 0.,
            width: f64::from(size.0),
            height: f64::from(size.1),
        };
        let mut tree = self.view.semantics(root, self.first_id + 1);
        for node in tree.nodes.values_mut() {
            node.bounds.x += f64::from(origin.0);
            node.bounds.y += f64::from(origin.1);
        }
        Some(tree)
    }

    /// The first reader id it has not used: where the next popover's start, since the reader
    /// never takes an id back for a node of another role.
    pub(crate) fn next_id(&self) -> NodeId {
        self.view.next_semantic_id().max(self.first_id + 1)
    }

    /// Its view, for a host's tests.
    pub fn view(&self) -> &ViewState {
        &self.view
    }
}

/// How big `content` asks to be, its padding round it: as wide as it is at its natural size,
/// between the tokens' least and most widths (or `widest` and the padding, when the host gives
/// more room),
/// and as tall as it is at that width.
pub(crate) fn measure(
    view: &mut ViewState,
    content: &Node,
    scale: f64,
    tokens: ComponentContext<'_>,
    text: &mut dyn TextBackend,
    widest: Option<f64>,
) -> (u32, u32) {
    let mut style = tokens.tokens.popover;
    if let Some(w) = widest {
        style.max_width = style.max_width.max(w + 2. * style.padding);
    }
    let pad = style.padding;
    let inner = |w: f64| (w - 2. * pad).max(1.);
    let lay = |view: &mut ViewState, text: &mut dyn TextBackend, w: f64| {
        view.layout_in(
            content,
            [pad, pad, inner(w), 1.],
            scale,
            tokens,
            text,
            Instant::now(),
        );
        view.natural_size(text)
    };
    let (w, _) = lay(view, text, style.max_width);
    let width = (w + 2. * pad).clamp(style.min_width, style.max_width);
    let (_, h) = lay(view, text, width);
    (width.ceil() as u32, (h + 2. * pad).ceil().max(1.) as u32)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_row_as_wide_as_the_host_allows_fits_inside_the_padding() {
        let (tokens, types) = (crate::testing::tokens(), crate::testing::types());
        let row = Node::spacer("row").width(832.).height(100.);
        let mut view = ViewState::new(REGIONS);
        let look = tokens.with_types(&types);
        let text = &mut crate::testing::backend();
        let size = measure(&mut view, &row, 1., look, text, Some(832.));
        let pad = 2. * tokens.popover.padding;
        assert_eq!(size, ((832. + pad) as u32, (100. + pad) as u32));
    }

    #[test]
    fn a_popup_below_is_kept_inside_its_room_and_moved_no_more_than_that() {
        let room = Some((4, 1916));
        // Under an icon at the left edge, centred: it would start at -72; it starts at 4.
        let at = kept([8, 47, 18, 1], 178, PopupSide::BelowCentered, room);
        assert_eq!(at[0] + at[2] / 2 - 178 / 2, 4);
        // Under an icon at the right edge: it ends at 1916.
        let at = kept([1900, 47, 18, 1], 178, PopupSide::BelowCentered, room);
        assert_eq!(at[0] + at[2] / 2 - 178 / 2 + 178, 1916);
        // With room enough it stays where it was asked for.
        let mid = [900, 47, 18, 1];
        assert_eq!(kept(mid, 178, PopupSide::BelowCentered, room), mid);
        // Aligned on its left edge, likewise; wider than the room, its left edge stays in it.
        assert_eq!(kept([0, 47, 18, 1], 178, PopupSide::Below, room)[0], 4);
        assert_eq!(kept([1000, 47, 18, 1], 4000, PopupSide::Below, room)[0], 4);
        // Beside its anchor, or without a room, it is never moved.
        assert_eq!(
            kept([0, 47, 18, 1], 178, PopupSide::Right, room),
            [0, 47, 18, 1]
        );
        assert_eq!(
            kept([0, 47, 18, 1], 178, PopupSide::BelowCentered, None),
            [0, 47, 18, 1]
        );
    }
}
