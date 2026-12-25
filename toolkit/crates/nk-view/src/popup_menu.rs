// SPDX-License-Identifier: LGPL-3.0-or-later
//! A menu of commands in a popup (VIEW.md §19, `Gtk.PopoverMenu`; the TS kit's
//! `GlassBubbleMenu`): the dock's and the bar's menus, and any surface's. Its rows are
//! `nk::MenuItem` commands (`action`, `check`, `radio`) and `nk::MenuSeparator`s. It is a
//! popover whose content is a list of commands (VIEW.md §28): it opens on the popup a popover
//! opens on (`popover::Shell`), of the host's window, so the host keeps drawing while it is
//! open, and Hyalo paints its glass: a pane by its short side or, with `pointer`, a glass
//! bubble pointing at what opened it (`bubble`).
//!
//! The keys are an owner's list's (VIEW.md §13.9): Up and Down move along its enabled rows
//! round its ends, Home and End go to its ends, Enter or Space chooses, Escape closes. A row is
//! also chosen by a press and release on it, or by a reader. When Hyalo gives it less height
//! than its rows need, it scrolls. The host hears only the key of the row chosen; what the row
//! does is the host's.
//!
//! An owner's list (a dropdown's) opens on a popup of its own below the owner where the
//! surface has popups (`open_list_popup`, a window's): laid out in the size Hyalo gives it,
//! its options placed in the reader's tree under their owner (`place_options`).
//!
//! One menu, two places (#1296 step 2c). On a surface that cannot open popups (a lock surface
//! has no `xdg_popup`) it opens on a layer of the surface instead (`open_list`,
//! `nidara-layers-v1`), its glass Hyalo's, so it sits on the content and never under it, as a
//! popup would. There it shows an owner's list (a menu button's, a dropdown's): the same rows,
//! keys, pointer and reader; where it goes is the host's rule (`beside`: below the owner,
//! above it when there is less room, kept on the surface), and Tab closes it and moves on. The
//! app routes the layer's events to it (`layer`, `event`), the surface's keys while it is open
//! (`key`), and closes it on a press elsewhere.
use crate::components::{ComponentContext, ListSpec, Part, Request as ComponentRequest};
use crate::host::Glyphs;
use crate::popover::{PopoverPlacement, Shell};
use crate::state::Activated;
use crate::state::ViewState;
use crate::view::{Key, Kind, Node};
use crate::window::WindowStyle;
use nk_a11y::{Bounds, NodeId, Role, Tree};
use nk_text::TextBackend;
use nk_wayland::{
    LayerEvent, LayerId, Material, MenuPopupPlacement, Pane, PopupEvent, PopupId, PopupPlacement,
    PopupSide, Result, Surface,
};
use std::time::Instant;

/// Its rows' scroll region.
const SCROLL: &str = "menu/scroll";
/// Where its regions' ids start, clear of the host's own view.
const REGIONS: u32 = 2_000_000;
/// Between the owner and its list, on a layer.
pub(crate) const GAP: f64 = 4.;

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
    /// The span it is kept inside, left to right (`PopoverPlacement::room`).
    pub room: Option<(i32, i32)>,
}

/// What an event on the menu came to.
#[derive(Clone, Debug, PartialEq)]
pub enum MenuOutcome {
    None,
    /// It closed without a choice: Escape, a press elsewhere, the compositor.
    Closed,
    /// The row with this key was chosen; the serial is the input that chose it, if any.
    Chosen(Key, Option<u32>),
    /// Tab (`false`) or Shift+Tab (`true`) on an owner's list: close it, and move the focus on
    /// from its owner.
    Tab(bool),
}

/// Where the menu is.
enum Place {
    /// A popup of the host's window, shared with a popover.
    Popup(Box<Shell>),
    /// A layer of the surface, at this rect of it, for a surface with no popups.
    Layer(LayerId, crate::Rect, Option<Box<Material>>),
    /// An owner's list on a popup of its own below the owner (a window's dropdown): laid out
    /// in the size Hyalo configures, `size` the last, its glass by that size's short side.
    List {
        id: PopupId,
        size: (f64, f64),
        material: Option<Box<Material>>,
    },
}

pub struct PopupMenu {
    place: Place,
    rows: Rows,
    /// The owner whose list it shows (on a layer), which hears the row chosen.
    owner: Option<Key>,
    /// Opened or worked from the keyboard: the lit row keeps its ring.
    keys: bool,
}

impl PopupMenu {
    /// The panel of a menu or of a list with `rows` in it, drawn in place and not opened: for
    /// a page that shows what one looks like.
    pub fn drawn(key: impl Into<Key>, rows: Vec<Node>, style: &crate::MenuStyle) -> crate::Frame {
        let key = key.into();
        let rows = Node::column(format!("{}/rows", key.0), rows);
        let edge = style.edge();
        crate::Frame::new(
            key,
            crate::Corner::Fixed(style.radius.round() as u32),
            rows.margin_px(edge, edge),
        )
        .glass()
    }

    /// Opens `rows` in a popup of `window`, its reader's ids from `first_id` on (the host
    /// keeps a range of its own for them). `title` is what a reader calls the menu.
    pub fn open(
        window: &mut Surface,
        title: impl Into<String>,
        rows: Vec<Node>,
        at: MenuPlacement,
        first_id: NodeId,
        look: &WindowStyle,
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
        let shell = Shell::open(
            window,
            natural,
            PopoverPlacement {
                anchor: at.anchor,
                side: at.side,
                grab: at.grab,
                pointer: at.pointer,
                align_end: at.align_end,
                widest: None,
                room: at.room,
            },
        )?;
        Ok(Self {
            place: Place::Popup(Box::new(shell)),
            rows,
            owner: None,
            keys: at.keyboard,
        })
    }

    /// Opens `owner`'s list (the owner laid out in `from`) on a popup of `window` below the
    /// owner, at least as wide as it and never taller than `surface` (the surface's size), the
    /// popup grabbing with `grab`, its motion reduced with `reduced`. Opened from the keyboard (`keys`), its chosen row is lit
    /// from the start. `None` when the owner is not laid out or its list is empty.
    #[allow(clippy::too_many_arguments)]
    pub fn open_list_popup(
        window: &mut Surface,
        from: &mut ViewState,
        owner: Key,
        list: &ListSpec,
        keys: bool,
        grab: Option<u32>,
        reduced: bool,
        surface: (f64, f64),
        first_id: NodeId,
        look: &WindowStyle,
        text: &mut dyn TextBackend,
    ) -> Result<Option<Self>> {
        let (Some(list), Some(r)) = (from.resolve_list(&owner, list), from.rect(&owner)) else {
            return Ok(None);
        };
        if list.items.is_empty() {
            return Ok(None);
        }
        let row = list
            .items
            .get(list.selected)
            .ok_or("selected row is missing")?
            .key
            .clone();
        let mut view = ViewState::new(REGIONS);
        view.set_reduced_motion(reduced);
        let scale = window.scale().max(1.);
        let (width, height) = measure(
            &mut view,
            &list,
            r[2],
            (f64::INFINITY, surface.1),
            scale,
            look.tokens.with_types(&look.types),
            text,
        );
        let id = window.open_menu_popup(MenuPopupPlacement {
            placement: PopupPlacement {
                anchor: [
                    r[0].floor() as i32,
                    (r[1] - list.gap).floor() as i32,
                    r[2].ceil().max(1.) as i32,
                    (r[3] + 2. * list.gap).ceil().max(1.) as i32,
                ],
                size: (width.ceil() as u32, height.ceil() as u32),
            },
            workarea: None,
            side: PopupSide::Below,
            parent: None,
            grab_serial: grab,
        })?;
        view.request(&row, false);
        if !keys {
            view.hide_ring();
        }
        from.set_expanded(Some(owner.clone()));
        Ok(Some(Self {
            place: Place::List {
                id,
                size: (0., 0.),
                material: None,
            },
            rows: Rows {
                title: String::new(),
                rows: list.items.iter().map(|i| i.key.clone()).collect(),
                list,
                view,
                scale,
                first_id,
                dirty: true,
            },
            owner: Some(owner),
            keys,
        }))
    }

    /// Opens `owner`'s list (the owner laid out in `from`) on a layer of `window` beside the
    /// owner, kept inside `surface` (the surface's size), for a surface with no popups.
    /// Opened from the keyboard (`keys`), its chosen row is lit from the start. `None` when the
    /// owner is not laid out, its list is empty or the compositor has no layers.
    #[allow(clippy::too_many_arguments)]
    pub fn open_list(
        window: &mut Surface,
        from: &mut ViewState,
        owner: Key,
        list: &ListSpec,
        keys: bool,
        surface: (f64, f64),
        first_id: NodeId,
        look: &WindowStyle,
        text: &mut dyn TextBackend,
    ) -> Result<Option<Self>> {
        if !window.supports_layers() {
            return Ok(None);
        }
        let (Some(list), Some(r)) = (from.resolve_list(&owner, list), from.rect(&owner)) else {
            return Ok(None);
        };
        if list.items.is_empty() {
            return Ok(None);
        }
        let tokens = look.tokens.with_types(&look.types);
        // A list that asks for more than the least gap stands that much further off.
        let more = (list.gap - GAP).max(0.);
        let r = [r[0], r[1] - more, r[2], r[3] + 2. * more];
        let below = surface.1 - (r[1] + r[3] + GAP);
        let above = r[1] - GAP;
        let mut view = ViewState::new(REGIONS);
        let (w, h) = measure(
            &mut view,
            &list,
            r[2],
            (surface.0, below.max(above).max(1.)),
            window.scale().max(1.),
            tokens,
            text,
        );
        let (x, y) = beside(r, (w, h), surface);
        let (w, h) = (w.ceil(), h.ceil());
        let material = look.panel.at(w.min(h)).ok().map(|mut g| {
            g.shapes = vec![Pane {
                x: 0.,
                y: 0.,
                width: w,
                height: h,
                radius: list.radius,
                exponent: 2.,
                pointer: None,
            }];
            g
        });
        let layer = window.create_layer((w as u32, h as u32))?;
        window.set_position(layer, x, y)?;
        window.set_layer_input_region(layer, None)?;
        window.set_layer_material(layer, material.as_ref())?;
        let row = list.items[list.selected].key.clone();
        let mut rows = Rows {
            title: String::new(),
            rows: list.items.iter().map(|i| i.key.clone()).collect(),
            list,
            view,
            scale: window.scale().max(1.),
            first_id,
            dirty: true,
        };
        rows.lay_out([0., 0., w, h], tokens, text);
        rows.view.request(&row, false);
        if !keys {
            rows.view.hide_ring();
        }
        from.set_expanded(Some(owner.clone()));
        Ok(Some(Self {
            place: Place::Layer(layer, [x, y, w, h], material.map(Box::new)),
            rows,
            owner: Some(owner),
            keys,
        }))
    }

    /// The owner whose list it shows, when it shows one.
    pub fn owner(&self) -> Option<&Key> {
        self.owner.as_ref()
    }

    pub(crate) fn next_reader_id(&self) -> NodeId {
        self.rows
            .view
            .next_semantic_id()
            .max(self.rows.first_id + 1)
    }

    /// Which of the owner's rows a key is, for `choose`.
    pub fn row(&self, key: &Key) -> Option<usize> {
        self.rows.list.items.iter().position(|i| &i.key == key)
    }

    /// The layer it is on, to route `Event::Layer` by; None on a popup.
    pub fn layer(&self) -> Option<LayerId> {
        match self.place {
            Place::Layer(layer, _, _) => Some(layer),
            Place::Popup(_) | Place::List { .. } => None,
        }
    }

    /// The popup it is on, to route `Event::PopupOverlay` by; None on a layer.
    pub fn id(&self) -> Option<PopupId> {
        match &self.place {
            Place::Popup(shell) => Some(shell.id()),
            Place::List { id, .. } => Some(*id),
            Place::Layer(..) => None,
        }
    }

    /// The owner's list it shows: its options and the one chosen when it opened.
    pub fn list(&self) -> &ListSpec {
        &self.rows.list
    }

    /// Whether the keyboard opened or last worked it.
    pub fn keys(&self) -> bool {
        self.keys
    }

    /// A reader lit option `value` of the owner's list (without choosing it).
    pub fn light(&mut self, value: &crate::Value) {
        if let Some(item) = self.rows.list.items.iter().find(|i| &i.value == value) {
            self.rows.view.request(&item.key, false);
            self.rows.dirty = true;
        }
    }

    /// The look changed: the owner's list takes its new style from `from`, and is laid out
    /// and painted again.
    pub fn restyle(&mut self, from: &ViewState, reduced: bool) {
        self.rows.view.set_reduced_motion(reduced);
        if let Some(owner) = &self.owner
            && let Some(list) = from.list(owner)
        {
            self.rows.list.radius = list.radius;
            self.rows.list.edge = list.edge;
            self.rows.list.border = list.border;
            self.rows.list.border_color = list.border_color;
            self.rows.list.background = list.background;
        }
        if let Place::List { size, .. } = &mut self.place {
            *size = (0., 0.);
        }
        self.rows.dirty = true;
    }

    /// A frame of its motion (its scroll bar fading), while `animating`.
    pub fn tick(&mut self, look: &WindowStyle, text: &mut dyn TextBackend) {
        if self.rows.view.animating() {
            self.rows
                .view
                .tick(look.tokens.with_types(&look.types), text, Instant::now());
            self.rows.dirty = true;
        }
    }

    /// A key while it is open on a layer: the surface's keys are its own.
    pub fn key(&mut self, sym: u32) -> MenuOutcome {
        self.keys = true;
        self.rows.key(sym, None, self.owner.is_some())
    }

    /// Follows what opened it to a new place (a layout change), at the same size.
    pub fn follow(
        &mut self,
        window: &mut Surface,
        anchor: [i32; 4],
        side: PopupSide,
    ) -> Result<()> {
        match &mut self.place {
            Place::Popup(shell) => shell.follow(window, anchor, side),
            Place::Layer(..) | Place::List { .. } => Ok(()),
        }
    }

    pub fn close(self, window: &mut Surface) {
        match self.place {
            Place::Popup(shell) => (*shell).close(window),
            Place::Layer(layer, _, _) => {
                let _ = window.destroy_layer(layer);
            }
            Place::List { id, .. } => window.close_menu_popup(id),
        }
    }

    /// Closes an owner's list: off its layer, the owner no longer expanded and the focus back
    /// on it, its ring shown only when the list was worked from the keyboard (`keys`).
    pub fn close_list(self, window: &mut Surface, from: &mut ViewState, keys: bool) {
        let owner = self.owner.clone();
        self.close(window);
        from.set_expanded(None);
        if let Some(owner) = owner {
            from.request(&owner, false);
        }
        if !keys {
            from.hide_ring();
        }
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
            PopupEvent::Key(key) => {
                self.keys = true;
                self.rows.key(key.sym, key.serial, self.owner.is_some())
            }
            PopupEvent::Input(input) => {
                if matches!(input, LayerEvent::Button { .. }) {
                    self.keys = false;
                }
                self.rows.pointer(input)
            }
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
        window: &mut Surface,
        look: &WindowStyle,
        text: &mut dyn TextBackend,
    ) -> Result<bool> {
        self.paint(window, look, text, None)
    }

    fn paint_popup(
        &mut self,
        window: &mut Surface,
        look: &WindowStyle,
        text: &mut dyn TextBackend,
        glyphs: Option<&mut Glyphs>,
    ) -> Result<bool> {
        let tokens = look.tokens.with_types(&look.types);
        let radius = self.rows.list.radius;
        let Place::Popup(shell) = &mut self.place else {
            return Ok(false);
        };
        match shell.place(window, look, radius) {
            None => return Ok(false),
            Some(true) => self.rows.lay_out(shell.body(), tokens, text),
            Some(false) => {}
        }
        if self.rows.view.animating() {
            self.rows.view.tick(tokens, text, Instant::now());
            self.rows.dirty = true;
        }
        if !self.rows.dirty {
            return Ok(false);
        }
        let states = self.rows.states(shell.on_glass(window), look);
        let view = &self.rows.view;
        if shell.present_with(
            window,
            radius,
            self.rows.list.background,
            states,
            |c| match glyphs {
                Some(g) => view.paint_with_glyphs(c, tokens, g, None, false),
                None => view.paint(c, tokens, &mut |_, _| None, None),
            },
        )? {
            self.rows.dirty = false;
            return Ok(true);
        }
        Ok(false)
    }

    /// Its nodes for the host's reader tree, at the popup's place in the host surface's
    /// coordinates: a menu named by its title, holding its rows. One provider, no second
    /// window.
    pub fn semantics(&mut self, window: &Surface) -> Option<Tree> {
        let (origin, size) = match &self.place {
            Place::Popup(shell) => (shell.origin(window)?, shell.size()),
            Place::Layer(_, r, _) => ((r[0] as i32, r[1] as i32), (r[2] as u32, r[3] as u32)),
            Place::List { id, size, .. } => (
                window.menu_popup_origin(*id)?,
                (size.0 as u32, size.1 as u32),
            ),
        };
        Some(self.rows.semantics(size, origin))
    }

    /// Paints it, on its popup or its layer, when anything changed, with the surface's glyphs
    /// (an icon in a row): its rows on the panel glass, its border drawn, and without the
    /// compositor's glass (D5) its own opaque ground. True when a new frame went out.
    pub fn paint(
        &mut self,
        window: &mut Surface,
        look: &WindowStyle,
        text: &mut dyn TextBackend,
        glyphs: Option<&mut Glyphs>,
    ) -> Result<bool> {
        match self.place {
            Place::Layer(layer, _, _) => self.paint_layer(window, layer, look, text, glyphs),
            Place::List { .. } => self.paint_list(window, look, text, glyphs),
            Place::Popup(_) => self.paint_popup(window, look, text, glyphs),
        }
    }

    /// An owner's list where a reader finds it: its options are the owner's own nodes in
    /// `tree` (named by `from`, where the owner is laid out), placed at their rows in the popup
    /// in the surface's coordinates, the row lit focused in place of the owner.
    pub fn place_options(&self, tree: &mut Tree, from: &ViewState, window: &Surface) {
        let (Some(owner), Place::List { id, .. }) = (&self.owner, &self.place) else {
            return;
        };
        let Some((ox, oy)) = window.menu_popup_origin(*id) else {
            return;
        };
        let list = &self.rows.list;
        let view = &self.rows.view;
        let focus = view
            .focus()
            .and_then(|key| list.items.iter().position(|i| &i.key == key));
        let viewport = view.rect(&list.scroll);
        for (n, item) in list.items.iter().enumerate() {
            let (Some(id), Some(r)) = (
                from.semantic_value_id(owner, &item.value),
                view.rect(&item.key),
            ) else {
                continue;
            };
            let Some(o) = tree.nodes.get_mut(&id) else {
                continue;
            };
            o.bounds = Bounds {
                x: f64::from(ox) + r[0],
                y: f64::from(oy) + r[1],
                width: r[2],
                height: r[3],
            };
            o.states.offscreen =
                viewport.is_none_or(|v| r[1] + r[3] <= v[1] || r[1] >= v[1] + v[3]);
            o.states.focused = focus == Some(n);
            if !o.states.disabled {
                o.actions = vec![nk_a11y::Action::Focus, nk_a11y::Action::Activate];
            }
        }
        if focus.is_some()
            && let Some(combo) = from
                .semantic_keys()
                .into_iter()
                .find(|(_, k)| k == owner)
                .and_then(|(id, _)| tree.nodes.get_mut(&id))
        {
            combo.states.focused = false;
        }
    }

    /// An owner's list on its popup, laid out for the size Hyalo configured and painted when
    /// anything of it changed: on the panel glass by its short side, its border drawn, and
    /// without the compositor's glass (D5) its own opaque ground. True when a frame went out.
    fn paint_list(
        &mut self,
        window: &mut Surface,
        look: &WindowStyle,
        text: &mut dyn TextBackend,
        glyphs: Option<&mut Glyphs>,
    ) -> Result<bool> {
        let Place::List { id, size, material } = &mut self.place else {
            return Ok(false);
        };
        let id = *id;
        let Some([_, _, w, h]) = window.popup_overlay_geometry(id) else {
            return Ok(false);
        };
        let tokens = look.tokens.with_types(&look.types);
        let configured = (f64::from(w.max(1)), f64::from(h.max(1)));
        let rows = &mut self.rows;
        if configured != *size {
            *size = configured;
            let edge = rows.list.edge;
            rows.view.layout_in(
                &rows.list.node,
                [
                    edge,
                    edge,
                    (configured.0 - 2. * edge).max(0.),
                    (configured.1 - 2. * edge).max(0.),
                ],
                rows.scale,
                tokens,
                text,
                Instant::now(),
            );
            if let Some(f) = rows.view.focus().cloned() {
                // The chosen row in view, as the list opens.
                rows.view.request(&f, false);
                if !self.keys {
                    rows.view.hide_ring();
                }
            }
            *material = look
                .panel
                .at(configured.0.min(configured.1))
                .ok()
                .map(|mut g| {
                    g.shapes = vec![Pane {
                        x: 0.,
                        y: 0.,
                        width: configured.0,
                        height: configured.1,
                        radius: rows.list.radius,
                        exponent: 2.,
                        pointer: None,
                    }];
                    Box::new(g)
                });
            rows.dirty = true;
        }
        if !rows.dirty {
            return Ok(false);
        }
        let Some(frame) = window.popup_overlay_frame(id)? else {
            return Ok(false);
        };
        let states = rows.states(frame.material && material.is_some(), look);
        if let Some(material) = material {
            material.states = states;
        }
        let style = &rows.list;
        let mut c = nk_render::Canvas::new(frame.pixel_width, frame.pixel_height, frame.scale);
        let whole = nk_text::Rect {
            x: 0.,
            y: 0.,
            width: frame.width as f32,
            height: frame.height as f32,
        };
        if !frame.material || material.is_none() {
            let mut ground = style.background;
            ground.components[3] = 1.;
            c.rounded_rect(whole, style.radius, ground);
        }
        match glyphs {
            Some(g) => rows
                .view
                .paint(&mut c, tokens, &mut |n, s| g.get(n, s), None)?,
            None => rows.view.paint(&mut c, tokens, &mut |_, _| None, None)?,
        }
        c.rounded_ring(whole, style.radius, style.border, style.border_color);
        let bytes = c.finish();
        if window.stage_popup_overlay(id, frame, &bytes, material.as_deref())? {
            rows.dirty = false;
            return Ok(true);
        }
        Ok(false)
    }

    fn paint_layer(
        &mut self,
        window: &mut Surface,
        layer: LayerId,
        look: &WindowStyle,
        text: &mut dyn TextBackend,
        glyphs: Option<&mut Glyphs>,
    ) -> Result<bool> {
        let tokens = look.tokens.with_types(&look.types);
        if self.rows.view.animating() {
            self.rows.view.tick(tokens, text, Instant::now());
            self.rows.dirty = true;
        }
        if !self.rows.dirty {
            return Ok(false);
        }
        if let Place::Layer(_, _, material) = &mut self.place {
            let states = self.rows.states(material.is_some(), look);
            if let Some(material) = material {
                material.states = states;
                window.set_layer_material(layer, Some(&**material))?;
            }
        }
        let style = &self.rows.list;
        let view = &self.rows.view;
        let painted = window.paint_layer(layer, |frame| {
            let mut c = nk_render::Canvas::new(frame.pixel_width, frame.pixel_height, frame.scale);
            let whole = nk_text::Rect {
                x: 0.,
                y: 0.,
                width: (f64::from(frame.pixel_width) / frame.scale) as f32,
                height: (f64::from(frame.pixel_height) / frame.scale) as f32,
            };
            // Without the compositor's glass, its own ground.
            if !frame.material {
                let mut ground = style.background;
                ground.components[3] = 1.;
                c.rounded_rect(whole, style.radius, ground);
            }
            match glyphs {
                Some(g) => view.paint_with_glyphs(&mut c, tokens, g, None, false)?,
                None => view.paint(&mut c, tokens, &mut |_, _| None, None)?,
            }
            c.rounded_ring(whole, style.radius, style.border, style.border_color);
            Ok(c.finish())
        })?;
        if painted {
            self.rows.dirty = false;
        }
        Ok(painted)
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
        tokens: ComponentContext<'_>,
        text: &mut dyn TextBackend,
    ) -> (Self, (u32, u32)) {
        let commands: Vec<Key> = rows.iter().filter_map(command).collect();
        let m = &tokens.tokens.dropdown.menu;
        let list = ListSpec {
            node: Node::scroll(SCROLL, Node::column("menu/rows", rows)),
            items: Vec::new(),
            selected: 0,
            scroll: SCROLL.into(),
            gap: 0.,
            edge: m.edge(),
            radius: m.radius,
            border: m.border,
            border_color: m.border_color,
            background: m.background,
        };
        let mut view = ViewState::new(REGIONS);
        let (w, h) = measure(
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
            scale,
            first_id,
            dirty: true,
        };
        (rows, natural)
    }

    /// The rows laid out in `body`, the popup's place for them.
    /// What its rows ask of the glass they lie on (`on`), or nothing: they paint it.
    fn states(&mut self, on: bool, look: &WindowStyle) -> Vec<nk_wayland::StateRegion> {
        self.view.set_on_glass(on);
        self.view.frame(&look.tokens, Instant::now()).states
    }
    fn lay_out(
        &mut self,
        body: [f64; 4],
        tokens: ComponentContext<'_>,
        text: &mut dyn TextBackend,
    ) {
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
            self.view.focus_automatically(&f);
        }
        self.dirty = true;
    }

    fn key(&mut self, sym: u32, serial: Option<u32>, tab: bool) -> MenuOutcome {
        let n = self.rows.len();
        let at = self
            .view
            .focus()
            .and_then(|k| self.rows.iter().position(|r| r == k));
        let to = match at {
            Some(at) => step(sym, at, n),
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
            0xff09 if tab => MenuOutcome::Tab(false),
            0xfe20 if tab => MenuOutcome::Tab(true),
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

/// The row a key moves to, from row `at` of `n`: the arrows wrap, Home and End go to the ends.
pub(crate) fn step(sym: u32, at: usize, n: usize) -> Option<usize> {
    if n == 0 {
        return None;
    }
    match sym {
        0xff52 => Some((at + n - 1) % n),
        0xff54 => Some((at + 1) % n),
        0xff50 => Some(0),
        0xff57 => Some(n - 1),
        _ => None,
    }
}

/// The list's rows laid out in `view` at `width`, and how big they ask to be: at least
/// `width` wide (the owner's), as wide as the widest row, as tall as the rows, inside `room`.
pub(crate) fn measure(
    view: &mut ViewState,
    list: &ListSpec,
    width: f64,
    room: (f64, f64),
    scale: f64,
    tokens: crate::components::ComponentContext<'_>,
    text: &mut dyn TextBackend,
) -> (f64, f64) {
    let edge = list.edge;
    let lay = |view: &mut ViewState, text: &mut dyn TextBackend, w: f64| {
        view.layout_in(
            &list.node,
            [edge, edge, (w - 2. * edge).max(1.), room.1.max(1.)],
            scale,
            tokens,
            text,
            Instant::now(),
        );
    };
    lay(view, text, width.max(2. * edge + 1.));
    let natural = view.natural_size(text).0 + 2. * edge;
    let width = width.max(natural).min(room.0).max(2. * edge + 1.);
    lay(view, text, width);
    let rows = view
        .placed()
        .iter()
        .find_map(|p| match p.what {
            crate::layout::What::Scroll { content, .. } if p.key == list.scroll => Some(content),
            _ => None,
        })
        .unwrap_or(0.);
    (width, (rows + 2. * edge).min(room.1).max(1.))
}

/// Row `n` of `owner`'s list chosen: the owner hears it as the popup's choice.
pub fn choose(state: &mut ViewState, owner: &Key, n: usize) -> Option<Activated> {
    let value = state.list(owner)?.items.get(n)?.value.clone();
    state.respond(owner, ComponentRequest::Set(value))
}

/// Where a list of `size` goes for an owner at `owner`: below it, or above it when there is
/// less room below; its left edge on the owner's, or its right edge on the owner's when that
/// keeps it on the surface (a bar's menu at the right of the screen). The host's rule, so no
/// list computes its own place.
pub fn beside(owner: crate::Rect, size: (f64, f64), surface: (f64, f64)) -> (f64, f64) {
    let below = surface.1 - (owner[1] + owner[3] + GAP);
    let above = owner[1] - GAP;
    let y = if size.1 <= below || below >= above {
        owner[1] + owner[3] + GAP
    } else {
        owner[1] - GAP - size.1
    };
    let x = if owner[0] + size.0 <= surface.0 {
        owner[0]
    } else {
        (owner[0] + owner[2] - size.0).max(0.)
    };
    (x.round(), y.round())
}

/// A row the keys stop at and a reader may choose: an enabled command.
fn command(row: &Node) -> Option<Key> {
    let Kind::Control(c) = &row.kind else {
        return None;
    };
    (c.enabled && matches!(c.part.as_deref(), Some(Part::MenuRow(_)))).then(|| row.key.clone())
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
            room: None,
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
        let mut c = nk_render::Canvas::new(400, 400, 1.);
        m.view
            .paint(&mut c, t.with_types(&ty), &mut |_, _| None, None)
            .unwrap();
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
            m.key(DOWN, None, false);
            path.push(lit(&m).unwrap().to_owned());
        }
        assert_eq!(path, ["keep", "a", "b", "open"]);
        m.key(UP, None, false);
        assert_eq!(lit(&m), Some("b"));
        m.key(HOME, None, false);
        assert_eq!(lit(&m), Some("open"));
        m.key(END, None, false);
        assert_eq!(lit(&m), Some("b"));
        assert_eq!(
            m.key(ENTER, Some(3), false),
            MenuOutcome::Chosen("b".into(), Some(3))
        );
        assert_eq!(m.key(ESCAPE, None, false), MenuOutcome::Closed);
    }

    #[test]
    fn opened_by_the_pointer_nothing_is_lit_until_a_key_lights_an_end() {
        let mut m = menu(false);
        assert_eq!(lit(&m), None);
        assert_eq!(
            m.key(ENTER, None, false),
            MenuOutcome::None,
            "Enter on nothing lit"
        );
        m.key(UP, None, false);
        assert_eq!(lit(&m), Some("b"), "Up lights the last row");
        let mut m = menu(false);
        m.key(DOWN, None, false);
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

    #[test]
    fn a_list_goes_below_its_owner_above_when_there_is_less_room_and_stays_on_the_surface() {
        let surface = (1280., 720.);
        // Below, its left edge on the owner's.
        assert_eq!(
            beside([100., 40., 40., 30.], (120., 90.), surface),
            (100., 74.)
        );
        // Near the bottom: above it.
        assert_eq!(
            beside([100., 650., 40., 30.], (120., 90.), surface),
            (100., 556.)
        );
        // At the right edge: its right edge on the owner's.
        assert_eq!(
            beside([1220., 20., 40., 30.], (120., 90.), surface),
            (1140., 54.)
        );
    }
}
