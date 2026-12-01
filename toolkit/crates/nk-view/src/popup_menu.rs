// SPDX-License-Identifier: LGPL-3.0-or-later
//! A menu of commands in a popup (VIEW.md §19, `Gtk.PopoverMenu`; the TS kit's
//! `GlassBubbleMenu`): the dock's and the bar's menus, and any surface's. Its rows are
//! `nk::MenuItem` commands (`action`, `check`, `radio`) and `nk::MenuSeparator`s. It opens on a
//! popup of the host's window, so the host keeps drawing while it is open, and Hyalo paints its
//! glass: a pane by its short side or, with `pointer`, a glass bubble pointing at what opened
//! it (`bubble`).
//!
//! The keys are an owner's list's (VIEW.md §13.9): Up and Down move along its enabled rows
//! round its ends, Home and End go to its ends, Enter or Space chooses, Escape closes. A row is
//! also chosen by a press and release on it, or by a reader. When Hyalo gives it less height
//! than its rows need, it scrolls. The host hears only the key of the row chosen; what the row
//! does is the host's.
use crate::bubble;
use crate::components::{ComponentLook, ListSpec, Part};
use crate::state::ViewState;
use crate::view::{Key, Kind, Node};
use crate::window::WindowLook;
use nk_a11y::{Bounds, NodeId, Role, Tree};
use nk_text::TextBackend;
use nk_wayland::{
    LayerEvent, Material, MenuPopupPlacement, Pane, PopupEvent, PopupId, PopupPlacement, PopupSide,
    Result, Window,
};
use std::time::Instant;

/// Its rows' scroll region.
const SCROLL: &str = "menu/scroll";
/// Where its regions' ids start, clear of the host's own view.
const REGIONS: u32 = 2_000_000;

/// Where a menu opens, and how.
#[derive(Clone, Copy, Debug)]
pub struct MenuPlacement {
    /// What opened it, in the host surface's coordinates (a pointer's spot is 1 × 1).
    pub anchor: [i32; 4],
    pub side: PopupSide,
    /// The press or key that opened it: the popup's grab.
    pub grab: Option<u32>,
    /// Opened from the keyboard (or by a reader): its first row is lit from the start.
    pub keyboard: bool,
    /// A glass bubble with a pointer toward the anchor (the dock's menus).
    pub pointer: bool,
    /// The anchor's right edge is the menu's right edge, not its left (a bar's right side).
    pub align_end: bool,
    /// How wide it may be: at least, and at most. Inside them it is as wide as its widest row.
    pub width: (f64, f64),
}

/// What an event on the menu came to.
#[derive(Clone, Debug, PartialEq)]
pub enum MenuOutcome {
    None,
    /// It closed without a choice: Escape, a press elsewhere, the compositor.
    Closed,
    /// The row with this key was chosen; the serial is the input that chose it, if any.
    Chosen(Key, Option<u32>),
}

pub struct PopupMenu {
    id: PopupId,
    anchor: [i32; 4],
    side: PopupSide,
    pointer: bool,
    /// Its rows' size, and the popup's (with the pointer's room).
    natural: (u32, u32),
    size: (u32, u32),
    /// Where it was placed, and for which anchor: the body and its pointer follow both.
    placed: Option<([i32; 4], [i32; 4])>,
    material: Option<Material>,
    renderer: nk_render::Renderer,
    rows: Rows,
}

impl PopupMenu {
    /// Opens `rows` in a popup of `window`, its reader's ids from `first_id` on (the host
    /// keeps a range of its own for them). `title` is what a reader calls the menu.
    pub fn open(
        window: &mut Window,
        title: impl Into<String>,
        rows: Vec<Node>,
        at: MenuPlacement,
        first_id: NodeId,
        look: &WindowLook,
        text: &mut dyn TextBackend,
    ) -> Result<Self> {
        let (rows, natural) = Rows::new(
            title.into(),
            rows,
            at,
            first_id,
            window.scale().max(1.),
            look.tokens.with_types(&look.types),
            text,
        );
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
            placement: PopupPlacement { anchor, size },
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
            natural,
            size,
            placed: None,
            material: None,
            renderer: nk_render::Renderer::default(),
            rows,
        })
    }

    /// The popup it is on, to route `Event::PopupOverlay` by.
    pub fn id(&self) -> PopupId {
        self.id
    }

    /// Follows what opened it to a new place (a layout change), at the same size.
    pub fn follow(&mut self, window: &mut Window, anchor: [i32; 4], side: PopupSide) -> Result<()> {
        if anchor == self.anchor && side == self.side {
            return Ok(());
        }
        (self.anchor, self.side) = (anchor, side);
        self.size = sized(self.natural, side, self.pointer);
        window.reposition_popup_overlay(
            self.id,
            PopupPlacement {
                anchor,
                size: self.size,
            },
            0,
        )
    }

    pub fn close(self, window: &mut Window) {
        window.close_menu_popup(self.id);
    }

    /// Whether a row is still moving (a press fading), so the host keeps calling `sync`.
    pub fn animating(&self) -> bool {
        self.rows.view.animating()
    }

    /// The popup's events: configured, done, a key or the pointer.
    pub fn event(&mut self, event: PopupEvent) -> MenuOutcome {
        match event {
            PopupEvent::Done => MenuOutcome::Closed,
            PopupEvent::Configure => {
                self.rows.dirty = true;
                MenuOutcome::None
            }
            PopupEvent::FrameDone | PopupEvent::Repositioned(_) => MenuOutcome::None,
            PopupEvent::Key(key) => self.rows.key(key.sym, key.serial),
            PopupEvent::Input(input) => self.rows.pointer(input),
        }
    }

    /// A reader's request on one of its nodes: activated, the row is chosen; else it is lit.
    pub fn request(&mut self, id: NodeId, activate: bool) -> MenuOutcome {
        self.rows.request(id, activate)
    }

    /// Whether a reader's node is one of its own.
    pub fn owns(&self, id: NodeId) -> bool {
        self.rows.owns(id)
    }

    /// Lays out and paints for the size Hyalo configured, when anything changed. True when a
    /// new frame went out (the semantics follow it).
    pub fn sync(
        &mut self,
        window: &mut Window,
        look: &WindowLook,
        text: &mut dyn TextBackend,
    ) -> Result<bool> {
        let Some(geometry) = window.popup_overlay_geometry(self.id) else {
            return Ok(false);
        };
        let tokens = look.tokens.with_types(&look.types);
        let radius = self.rows.list.radius;
        if self.placed != Some((geometry, self.anchor)) {
            self.placed = Some((geometry, self.anchor));
            let (width, height) = (f64::from(geometry[2].max(1)), f64::from(geometry[3].max(1)));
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
            self.rows.lay_out(body, tokens, text);
            self.material = look
                .panel
                .at(pane.width.min(pane.height))
                .ok()
                .map(|mut m| {
                    m.shapes = vec![pane];
                    m
                });
        }
        if self.rows.view.animating() {
            self.rows.view.tick(tokens, text, Instant::now());
            self.rows.dirty = true;
        }
        if !self.rows.dirty {
            return Ok(false);
        }
        let Some(mut frame) = window.popup_overlay_frame(self.id)? else {
            return Ok(false);
        };
        frame.material &= self.material.is_some();
        let mut c = self
            .renderer
            .canvas(frame.pixel_width, frame.pixel_height, frame.scale);
        self.rows.paint(&mut c, tokens, !frame.material)?;
        let bytes = c.finish();
        if window.paint_popup_overlay(self.id, frame, &bytes, self.material.as_ref())? {
            self.rows.dirty = false;
            return Ok(true);
        }
        Ok(false)
    }

    /// Its nodes for the host's reader tree, at the popup's place in the host surface's
    /// coordinates: a menu named by its title, holding its rows. One provider, no second
    /// window.
    pub fn semantics(&mut self, window: &Window) -> Option<Tree> {
        let origin = window.menu_popup_origin(self.id)?;
        Some(self.rows.semantics(self.size, origin))
    }
}

/// What the menu holds, apart from its popup: its rows laid out, and what the keys, the
/// pointer and a reader do to them.
struct Rows {
    title: String,
    /// Its rows, their scroll region and their look (`dropdown.menu`).
    list: ListSpec,
    /// The rows the keys move along and a reader may choose: the enabled commands, in order.
    rows: Vec<Key>,
    view: ViewState,
    /// The rows' place in the popup, beside the pointer's room.
    body: [f64; 4],
    scale: f64,
    first_id: NodeId,
    dirty: bool,
}

impl Rows {
    /// The rows laid out at their natural size, and that size.
    fn new(
        title: String,
        rows: Vec<Node>,
        at: MenuPlacement,
        first_id: NodeId,
        scale: f64,
        tokens: ComponentLook<'_>,
        text: &mut dyn TextBackend,
    ) -> (Self, (u32, u32)) {
        let commands: Vec<Key> = rows.iter().filter_map(command).collect();
        let m = &tokens.tokens.dropdown.menu;
        let list = ListSpec {
            node: Node::scroll(SCROLL, Node::column("menu/rows", rows)),
            items: Vec::new(),
            selected: 0,
            scroll: SCROLL.into(),
            edge: m.edge(),
            radius: m.radius,
            border: m.border,
            border_color: m.border_color,
            background: m.background,
        };
        let mut view = ViewState::new(REGIONS);
        let (w, h) = crate::layer_menu::measure(
            &mut view,
            &list,
            at.width.0,
            (at.width.1, f64::INFINITY),
            scale,
            tokens,
            text,
        );
        match commands.first() {
            Some(first) if at.keyboard => {
                view.request(first, false);
            }
            _ => view.hide_ring(),
        }
        let natural = (w.ceil() as u32, h.ceil().max(1.) as u32);
        let rows = Self {
            title,
            list,
            rows: commands,
            view,
            body: [0., 0., f64::from(natural.0), f64::from(natural.1)],
            scale,
            first_id,
            dirty: true,
        };
        (rows, natural)
    }

    /// The rows laid out in `body`, the popup's place for them.
    fn lay_out(&mut self, body: [f64; 4], tokens: ComponentLook<'_>, text: &mut dyn TextBackend) {
        self.body = body;
        let edge = self.list.edge;
        self.view.layout_in(
            &self.list.node,
            [
                body[0] + edge,
                body[1] + edge,
                (body[2] - 2. * edge).max(0.),
                (body[3] - 2. * edge).max(0.),
            ],
            self.scale,
            tokens,
            text,
            Instant::now(),
        );
        if let Some(f) = self.view.focus().cloned() {
            // The lit row in view, as the menu opens or is given another size.
            self.view.request(&f, false);
        }
        self.dirty = true;
    }

    fn key(&mut self, sym: u32, serial: Option<u32>) -> MenuOutcome {
        let n = self.rows.len();
        let at = self
            .view
            .focus()
            .and_then(|k| self.rows.iter().position(|r| r == k));
        let to = match at {
            Some(at) => crate::layer_menu::step(sym, at, n),
            // Nothing lit yet: Down and Home light the first row, Up and End the last.
            None => match sym {
                0xff54 | 0xff50 if n > 0 => Some(0),
                0xff52 | 0xff57 if n > 0 => Some(n - 1),
                _ => None,
            },
        };
        if let Some(to) = to {
            // The keyboard takes over from the pointer: only its row is lit.
            self.view.pointer_leave();
            self.view.request(&self.rows[to], false);
            self.dirty = true;
            return MenuOutcome::None;
        }
        match sym {
            0xff1b => MenuOutcome::Closed,
            0xff0d | 0xff8d | 0x20 => match at {
                Some(at) => MenuOutcome::Chosen(self.rows[at].clone(), serial),
                None => MenuOutcome::None,
            },
            _ => MenuOutcome::None,
        }
    }

    fn pointer(&mut self, input: LayerEvent) -> MenuOutcome {
        match input {
            LayerEvent::Motion(x, y) => self.dirty |= self.view.pointer_motion(x, y),
            LayerEvent::Leave => self.dirty |= self.view.pointer_leave(),
            LayerEvent::Scroll(amount) => self.dirty |= self.view.scroll(amount.into()),
            LayerEvent::Button {
                pressed,
                serial,
                x,
                y,
                ..
            } => {
                self.view.pointer_motion(x, y);
                let a = self.view.button(pressed, Instant::now());
                self.dirty = true;
                if let Some(a) = a.filter(|a| self.rows.contains(&a.key)) {
                    return MenuOutcome::Chosen(a.key, Some(serial));
                }
            }
            _ => {}
        }
        MenuOutcome::None
    }

    fn request(&mut self, id: NodeId, activate: bool) -> MenuOutcome {
        let Some(key) = self.view.semantic_keys().remove(&id) else {
            return MenuOutcome::None;
        };
        if !self.rows.contains(&key) {
            return MenuOutcome::None;
        }
        if activate {
            return MenuOutcome::Chosen(key, None);
        }
        self.view.request(&key, false);
        self.dirty = true;
        MenuOutcome::None
    }

    fn owns(&self, id: NodeId) -> bool {
        id == self.first_id || self.view.semantic_keys().contains_key(&id)
    }

    /// The rows painted; without the compositor's glass (D5, `ground`) on an opaque ground
    /// of their own. With it, Hyalo draws the glass's edge, so the menu draws no rim.
    fn paint(
        &self,
        c: &mut nk_render::Canvas,
        tokens: ComponentLook<'_>,
        ground: bool,
    ) -> std::result::Result<(), String> {
        if ground {
            let mut colour = self.list.background;
            colour.components[3] = 1.;
            let [x, y, w, h] = self.body;
            c.rounded_rect(
                nk_text::Rect {
                    x: x as f32,
                    y: y as f32,
                    width: w as f32,
                    height: h as f32,
                },
                self.list.radius,
                colour,
            );
        }
        self.view.paint(c, tokens, &mut |_, _| None, None)
    }

    /// A menu named by its title holding its rows, `size` big, at `origin`.
    fn semantics(&mut self, size: (u32, u32), origin: (i32, i32)) -> Tree {
        let mut root = nk_a11y::Node::new(self.first_id, Role::Menu, self.title.clone());
        root.bounds = Bounds {
            x: 0.,
            y: 0.,
            width: f64::from(size.0),
            height: f64::from(size.1),
        };
        let mut tree = self.view.semantics(root, self.first_id + 1);
        // The rows belong to the menu itself: its scroll region is no reader's business.
        let panes: Vec<NodeId> = tree.nodes[&tree.root]
            .children
            .iter()
            .copied()
            .filter(|c| tree.nodes[c].role == Role::ScrollPane)
            .collect();
        for pane in panes {
            let inner = tree
                .nodes
                .remove(&pane)
                .map(|p| p.children)
                .unwrap_or_default();
            let root = tree.root;
            if let Some(root) = tree.nodes.get_mut(&root)
                && let Some(at) = root.children.iter().position(|c| *c == pane)
            {
                root.children.splice(at..=at, inner);
            }
        }
        for node in tree.nodes.values_mut() {
            node.bounds.x += f64::from(origin.0);
            node.bounds.y += f64::from(origin.1);
        }
        tree
    }
}

/// A row the keys stop at and a reader may choose: an enabled command.
fn command(row: &Node) -> Option<Key> {
    let Kind::Control(c) = &row.kind else {
        return None;
    };
    (c.enabled && matches!(c.part.as_deref(), Some(Part::MenuRow(_)))).then(|| row.key.clone())
}

/// The popup's size: the rows', with the pointer's room when it has one; even across, so the
/// compositor's whole-pixel centring does not shift it half a pixel.
fn sized(natural: (u32, u32), side: PopupSide, pointer: bool) -> (u32, u32) {
    if pointer {
        bubble::with_pointer(natural, side)
    } else {
        (natural.0 + natural.0 % 2, natural.1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::{backend, tokens, types};
    use crate::{MenuItem, MenuSeparator};

    const DOWN: u32 = 0xff54;
    const UP: u32 = 0xff52;
    const HOME: u32 = 0xff50;
    const END: u32 = 0xff57;
    const ENTER: u32 = 0xff0d;
    const ESCAPE: u32 = 0xff1b;

    fn rows() -> Vec<Node> {
        vec![
            MenuItem::action("open", "Open", "open").into(),
            MenuSeparator::new("sep").into(),
            MenuItem::check("keep", "Keep in Dock", "keep", true).into(),
            MenuItem::action("gone", "Unavailable", "gone")
                .enabled(false)
                .into(),
            MenuItem::radio("a", "First", "a", true).into(),
            MenuItem::radio("b", "Second", "b", false).into(),
        ]
    }
    fn at(keyboard: bool) -> MenuPlacement {
        MenuPlacement {
            anchor: [0, 0, 1, 1],
            side: PopupSide::Below,
            grab: None,
            keyboard,
            pointer: false,
            align_end: false,
            width: (160., 420.),
        }
    }
    /// The menu's rows laid out at their natural size, as the popup would be configured.
    fn menu(keyboard: bool) -> Rows {
        let (t, ty, mut text) = (tokens(), types(), backend());
        let look = t.with_types(&ty);
        let (mut rows, natural) = Rows::new(
            "Dock".into(),
            rows(),
            at(keyboard),
            100,
            1.,
            look,
            &mut text,
        );
        rows.lay_out(
            [0., 0., f64::from(natural.0), f64::from(natural.1)],
            look,
            &mut text,
        );
        rows
    }
    /// The first frame holds its rows, with no tick between: a menu is never shown empty.
    #[test]
    fn its_rows_are_drawn_in_the_first_frame() {
        let (t, ty) = (tokens(), types());
        let m = menu(false);
        let (w, h) = (m.body[2] as u16, m.body[3] as u16);
        let mut c = nk_render::Canvas::new(w, h, 1.);
        m.paint(&mut c, t.with_types(&ty), false).unwrap();
        let bytes = c.finish();
        assert!(bytes.chunks(4).any(|p| p[3] > 0), "nothing drawn");
    }
    fn lit(m: &Rows) -> Option<&str> {
        m.view.focus().map(|k| k.0.as_str())
    }
    fn click(m: &mut Rows, key: &str) -> MenuOutcome {
        let r = m.view.rect(&key.into()).unwrap();
        let (x, y) = (r[0] + r[2] / 2., r[1] + r[3] / 2.);
        m.pointer(LayerEvent::Motion(x, y));
        let press = |pressed| LayerEvent::Button {
            button: 0x110,
            pressed,
            serial: 7,
            time: 0,
            x,
            y,
        };
        assert_eq!(m.pointer(press(true)), MenuOutcome::None);
        m.pointer(press(false))
    }

    #[test]
    fn the_keys_move_along_the_enabled_commands_round_the_ends_and_choose() {
        let mut m = menu(true);
        assert_eq!(
            lit(&m),
            Some("open"),
            "opened from the keyboard, the first row is lit"
        );
        // The separator and the disabled row are passed over.
        let mut path = vec![];
        for _ in 0..4 {
            m.key(DOWN, None);
            path.push(lit(&m).unwrap().to_owned());
        }
        assert_eq!(path, ["keep", "a", "b", "open"]);
        m.key(UP, None);
        assert_eq!(lit(&m), Some("b"));
        m.key(HOME, None);
        assert_eq!(lit(&m), Some("open"));
        m.key(END, None);
        assert_eq!(lit(&m), Some("b"));
        assert_eq!(
            m.key(ENTER, Some(3)),
            MenuOutcome::Chosen("b".into(), Some(3))
        );
        assert_eq!(m.key(ESCAPE, None), MenuOutcome::Closed);
    }

    #[test]
    fn opened_by_the_pointer_nothing_is_lit_until_a_key_lights_an_end() {
        let mut m = menu(false);
        assert_eq!(lit(&m), None);
        assert_eq!(
            m.key(ENTER, None),
            MenuOutcome::None,
            "Enter on nothing lit"
        );
        m.key(UP, None);
        assert_eq!(lit(&m), Some("b"), "Up lights the last row");
        let mut m = menu(false);
        m.key(DOWN, None);
        assert_eq!(lit(&m), Some("open"), "Down lights the first");
    }

    #[test]
    fn a_click_chooses_a_command_and_not_a_disabled_row_or_a_separator() {
        let mut m = menu(false);
        assert_eq!(
            click(&mut m, "keep"),
            MenuOutcome::Chosen("keep".into(), Some(7))
        );
        assert_eq!(click(&mut m, "gone"), MenuOutcome::None);
        let r = m.view.rect(&"sep".into()).unwrap();
        let (x, y) = (r[0] + r[2] / 2., r[1] + r[3] / 2.);
        m.pointer(LayerEvent::Motion(x, y));
        for pressed in [true, false] {
            let e = LayerEvent::Button {
                button: 0x110,
                pressed,
                serial: 8,
                time: 0,
                x,
                y,
            };
            assert_eq!(m.pointer(e), MenuOutcome::None);
        }
    }

    #[test]
    fn it_is_as_wide_as_its_widest_row_inside_the_bounds_it_is_given() {
        let (t, ty, mut text) = (tokens(), types(), backend());
        let look = t.with_types(&ty);
        let (_, narrow) = Rows::new("M".into(), rows(), at(false), 1, 1., look, &mut text);
        assert!(narrow.0 >= 160, "at least the least width: {narrow:?}");
        let long = vec![MenuItem::action("x", "W".repeat(200), "x").into()];
        let (_, wide) = Rows::new("M".into(), long, at(false), 1, 1., look, &mut text);
        assert_eq!(wide.0, 420, "never past the most");
        assert!(narrow.1 > 0);
    }

    #[test]
    fn a_reader_hears_a_menu_of_its_rows_and_chooses_one() {
        let mut m = menu(false);
        let tree = m.semantics((200, 120), (40, 30));
        let root = &tree.nodes[&tree.root];
        assert_eq!(
            (root.id, root.role, root.name.as_str()),
            (100, Role::Menu, "Dock")
        );
        assert_eq!(
            (root.bounds.x, root.bounds.y, root.bounds.width),
            (40., 30., 200.)
        );
        let kids: Vec<_> = root.children.iter().map(|c| &tree.nodes[c]).collect();
        let said: Vec<_> = kids
            .iter()
            .map(|n| (n.role, n.name.as_str(), n.states.checked, n.states.disabled))
            .collect();
        assert_eq!(
            said,
            [
                (Role::MenuItem, "Open", false, false),
                (Role::CheckMenuItem, "Keep in Dock", true, false),
                (Role::MenuItem, "Unavailable", false, true),
                (Role::RadioMenuItem, "First", true, false),
                (Role::RadioMenuItem, "Second", false, false),
            ],
            "the rows sit right under the menu, its scroll region left out"
        );
        assert!(kids.iter().all(|n| n.id > 100 && m.owns(n.id)));
        let open = m.view.rect(&"open".into()).unwrap();
        assert_eq!(
            (kids[0].bounds.x, kids[0].bounds.y),
            (40. + open[0], 30. + open[1])
        );
        let (gone, second) = (kids[2].id, kids[4].id);
        assert_eq!(m.request(gone, true), MenuOutcome::None);
        assert_eq!(m.request(second, false), MenuOutcome::None);
        assert_eq!(lit(&m), Some("b"), "a reader's focus lights the row");
        assert_eq!(
            m.request(second, true),
            MenuOutcome::Chosen("b".into(), None)
        );
        assert!(m.owns(100) && !m.owns(99));
    }
}
