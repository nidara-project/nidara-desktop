// SPDX-License-Identifier: LGPL-3.0-or-later
//! An application window on nk-view (VIEW.md §13.2). It hosts the page, its title band,
//! window controls, dialogs and any content projected onto a layer. An optional
//! `SidebarLayout` supplies the split content, navigation and its motion.
//!
//! The app supplies a `WindowContent` when its model changes and acts on the activations. It
//! calls `commit` with its page builder at the end of each turn, after acting on them.
//! The kit settles retained rebuild requests before returning; apps never route them as actions.
//!
//! An owner in the page is the window's to open (VIEW.md §13.9): its list is a popup over the
//! window, and the app hears only the selection.
use crate::components::{HostRequest, ListSpec, Request as ComponentRequest};
use crate::frame::WindowChromeStyle;
use crate::host::{Glyphs, Type, TypeScale, Weight};
use crate::host_view::requests::{Convergence, OverlayRequest};
use crate::host_view::{Host, HostView, Takes, ViewId};
use crate::state::{Activated, Declaration, KeyInput, ScrollBy, ViewState};
use crate::tokens::{Space, Tokens};
use crate::view::{Key, Node};
use crate::window_layout::{LayoutTime, WindowLayout};
use nk_a11y::Request;
use nk_platform::{exports::Exports, material::panel::PanelMaterial, portal::Appearance};
use nk_text::TextBackend;
use nk_wayland::{
    ControlsLayout, Event, Frame, LayerEvent, LayerId, Material, PopupEvent, Result, Surface,
    WindowAction, WindowBackground,
};
use std::time::Instant;
#[path = "dialog.rs"]
mod dialog;
pub use dialog::{
    Alert, AlertCountdown, Dialog, DialogAnswer, DialogButton, DialogContent, DialogUpdate,
};

/// The page's view state, through the host (field paths, so other fields stay borrowable).
macro_rules! page {
    ($s:ident) => {
        $s.views.view_mut($s.page_view).state_mut()
    };
}
macro_rules! page_ref {
    ($s:ident) => {
        $s.views.view($s.page_view).state()
    };
}
/// The title band's view state, through the host.
macro_rules! band {
    ($s:ident) => {
        $s.views.view_mut($s.band_view).state_mut()
    };
}
macro_rules! band_ref {
    ($s:ident) => {
        $s.views.view($s.band_view).state()
    };
}

#[cfg(feature = "visual-inspector")]
impl Window {
    /// Diagnostic geometry for private synthetic fixtures. Includes no control contents.
    pub fn inspection_geometry(&self) -> serde_json::Value {
        serde_json::json!({
            "page": page_ref!(self).inspection_geometry(),
            "band": band_ref!(self).inspection_geometry(),
        })
    }
}

#[path = "context_menu.rs"]
mod context_menu;
#[path = "drag.rs"]
pub mod drag;
#[path = "menu_bar.rs"]
mod menu_bar;

#[cfg(test)]
#[path = "window_tests.rs"]
mod tests;

/// The window's node in the reader's tree; the view's ids follow it.
const ROOT: u64 = 1;
/// Where the band's semantic ids start, clear of the view's.
const BAND_ROOT: u64 = 1_000_000;
/// Where an owner's list's region ids start (it declares none, but its view needs a base).
const MENU_ROOT: u32 = 2_000_000;
/// Where the popovers' reader ids start, clear of the view's, the band's and a list's. Each
/// popover opened takes the ids after the last one's: the reader refuses an id given back to
/// a node of another role, and the next popover's slider may sit where this one's button was.
const POPOVER_ROOT: u64 = 3_000_000;

/// What `commit` does about the popover, which needs the window: open one, or close it.
enum PopoverRequest {
    Open {
        view: ViewId,
        owner: Key,
        keys: bool,
    },
    Close,
}

/// The node a reader's request is about, if any.
fn request_id(request: &Request) -> Option<nk_a11y::NodeId> {
    match request {
        Request::Focus(id)
        | Request::Activate(id)
        | Request::SetText(id, _)
        | Request::SetSelection(id, _)
        | Request::SetValue(id, _) => Some(*id),
        Request::Named(..) => None,
    }
}

/// What `commit` does about the list, which needs the window: open one, or close it.
enum MenuRequest {
    Open {
        view: ViewId,
        owner: Key,
        list: Box<ListSpec>,
        keys: bool,
    },
    Close,
}

/// What the window paints with in one appearance: the kit's tokens and type, Settings' panel
/// glass, the frame's measures and the window's background.
#[derive(Clone)]
pub struct WindowStyle {
    pub tokens: Tokens,
    pub types: TypeScale,
    pub panel: PanelMaterial,
    /// The Control Center's kind of glass, one in both modes (`GlassKind::ControlCenter`).
    pub control_center: PanelMaterial,
    pub frame: WindowChromeStyle,
    pub background: [f64; 3],
    pub dark: bool,
}
impl WindowStyle {
    pub fn load(e: &Exports, a: &Appearance) -> std::result::Result<Self, String> {
        let set = e.tokens(a)?;
        let bg = nk_platform::styles::colour(&set, "--nidara-bg")?.components;
        Ok(Self {
            tokens: Tokens::load(e, a)?,
            types: TypeScale::load(e, a)?,
            panel: PanelMaterial::load(&e.glass, "panel", a.dark, a.reduce_transparency)?,
            control_center: PanelMaterial::load(
                &e.glass,
                "controlCenter",
                true,
                a.reduce_transparency,
            )?,
            frame: WindowChromeStyle::load(e, a)?,
            background: [bg[0] as f64, bg[1] as f64, bg[2] as f64],
            dark: a.dark,
        })
    }
    /// What a frame declares to Hyalo: each pane's glass in its own step of its kind's
    /// material, by its short side, and the frame's washes.
    pub fn glass(&self, frame: &Declaration) -> Option<Material> {
        let base = self.panel.at(0.).ok()?;
        let groups = frame
            .kinds(base.tone, base.shadow)
            .into_iter()
            .map(|(kind, mut g)| {
                let side = g
                    .shapes
                    .iter()
                    .map(|s| s.width.min(s.height))
                    .fold(f64::INFINITY, f64::min);
                let glass = match kind {
                    crate::GlassKind::Panel => &self.panel,
                    crate::GlassKind::ControlCenter => &self.control_center,
                };
                if let Ok(m) = glass.at(side) {
                    g.tone = m.tone;
                    g.shadow = m.shadow;
                }
                g
            })
            .collect();
        Some(Material {
            groups,
            states: frame.states.clone(),
            ..base
        })
    }
}

/// What the app shows, rebuilt from its model. The window keeps it to lay it out again as
/// the sidebar slides or the window resizes.
#[derive(Clone)]
pub struct WindowContent {
    pub sidebar: Node,
    pub content: Node,
    pub title: String,
    /// What the title band holds in the title's place, from the navigation to the window
    /// controls: a path, a search, a choice of view (`nk::HeaderCapsule`).
    pub header: Option<Node>,
    pub can_back: bool,
    pub can_forward: bool,
    /// What stays at the foot of the window, over the page that scrolls under it.
    pub foot: Option<Node>,
}

/// Which page the last layout showed, and where to take its picture.
struct Preview {
    source: Key,
    visible: Option<Key>,
}

pub struct Window {
    modal_frame: Option<dialog::ModalFrame>,
    previews: std::collections::HashMap<Key, Preview>,
    layout: Option<Box<dyn WindowLayout>>,
    page_fills_window: bool,
    page_to_edges: bool,
    /// How much of the header's edge effect shows, 0 to 1 (`WindowChromeStyle::edge`).
    edge: f64,
    suspended: bool,
    active: bool,
    focus_restore: Option<crate::state::FocusLease>,
    look: WindowStyle,
    name: String,
    text: Box<dyn TextBackend>,
    glyphs: Glyphs,
    page: Option<WindowContent>,
    /// The window's views (VIEW.md "The host", step 2d): the page and the title band. The
    /// host routes the surface's pointer to the one under it, the band's layer's to the band,
    /// and a reader's request to the view whose control it names.
    views: Host,
    /// The page and any projected content share one view for reader and focus ordering.
    page_view: ViewId,
    /// The title band lies in a layer over the content and the band's blur (lifted onto it
    /// by the host), or over the page in the window itself without layers.
    band_view: ViewId,
    /// Where the pointer is on the window's own surface.
    pointer: Option<(f64, f64)>,
    raster: nk_render::RetainedFrame,
    /// The last frames of the band and its blur: each layer is painted again only when a
    /// pixel on it changed, with only that damaged (#1262); its place or material may still
    /// need a commit.
    band_raster: nk_render::RetainedFrame,
    blur_raster: nk_render::RetainedFrame,
    /// Whether the last turn laid the sidebar out mid-slide: the turn after its end lays it
    /// out once more, at rest.
    sliding: bool,
    /// The size the view was last laid out in: a resize moves the frame, it does not slide.
    laid_size: (f64, f64),
    /// The band's blur (no pointer), its controls, and the content projected above both,
    /// created in that order so they stack so.
    chrome_layers_failed: bool,
    blur_layer: Option<LayerId>,
    band_layer: Option<LayerId>,
    band_dirty: bool,
    /// The view changed what it shows: the frame is taken again, the lifted layer painted
    /// and the window redrawn.
    paint_dirty: bool,
    /// Something the reader sees changed: the tree is published again.
    changed: bool,
    /// The pointer over the band, and the last press on it where nothing else is (a second
    /// one within the double-click time toggles maximised).
    band_pointer: Option<(f64, f64)>,
    last_press: Option<u32>,
    last: Declaration,
    band_last: Declaration,
    size: (f64, f64),
    scale: f64,
    reduced: bool,
    controls: Option<ControlsLayout>,
    /// Activations of a tick taken in `commit`, given to the app on the next turn.
    pending: Vec<Activated>,
    convergence: Convergence,
    bar: menu_bar::BarState,
    context: context_menu::ContextState,
    drags: drag::DragState,
    /// What the turn asked of the list, done in `commit`.
    menu_request: Option<MenuRequest>,
    popover_request: Option<PopoverRequest>,
    /// The serial of the last press or key, which a list opened by it grabs with; None when
    /// a reader opened it.
    grab: Option<u32>,
    /// The last activation came from the keyboard or a reader, not the pointer.
    keys: bool,
    #[cfg(feature = "ime-gates")]
    ime_gate: Option<Box<dyn crate::ime_gate::Observer>>,
}

impl crate::components::RequestSink for Window {
    fn request(&mut self, request: HostRequest) {
        page!(self).queue_host_request(request);
    }
}
impl Window {
    /// The content's scroll region.
    pub const CONTENT: &str = "frame/content";
    /// Structural effects stay with the surface. The host already resolved the
    /// originating view's local actions, clipboard and rebuild acknowledgements.
    fn dispatch(&mut self, window: &mut Surface) -> Vec<Activated> {
        let dispatched = self.views.dispatch(window);
        self.changed |= dispatched.changed;
        self.paint_dirty |= dispatched.changed;
        for (view, overlay) in dispatched.overlays {
            match overlay {
                OverlayRequest::List { owner, list } => {
                    self.menu_request = Some(
                        if self
                            .views
                            .list()
                            .is_some_and(|(_, m)| m.owner() == Some(&owner))
                        {
                            MenuRequest::Close
                        } else {
                            MenuRequest::Open {
                                view,
                                owner,
                                list,
                                keys: self.keys,
                            }
                        },
                    );
                }
                OverlayRequest::Popover { owner } => {
                    self.popover_request = Some(
                        if self.views.popover().is_some_and(|(_, o, _)| o == &owner) {
                            PopoverRequest::Close
                        } else {
                            PopoverRequest::Open {
                                view,
                                owner,
                                keys: self.keys,
                            }
                        },
                    );
                }
            }
        }
        self.settle_focus();
        dispatched
            .activated
            .into_iter()
            .map(|(_, action)| action)
            .collect()
    }

    fn view_state(&mut self, view: ViewId) -> &mut ViewState {
        self.views.view_mut(view).state_mut()
    }
    fn dirty_view(&mut self, view: ViewId) {
        if view == self.band_view {
            self.band_dirty = true;
        } else {
            self.paint_dirty = true;
        }
    }
    /// The keyboard goes to `view`; what the other had focused no longer shows it.
    fn give_keys(&mut self, view: ViewId) {
        if self.views.focused() != Some(view) {
            self.views.focus(Some(view));
            self.changed = true;
            self.paint_dirty = true;
            self.band_dirty = true;
        }
    }
    /// A field pressed in the title band takes the keyboard from the page. A button there
    /// does not: after Back, the arrows still move along the page's list.
    fn settle_focus(&mut self) {
        if self.has_band()
            && self.views.focused() != Some(self.band_view)
            && band_ref!(self).text_input().focused
        {
            self.give_keys(self.band_view);
        }
    }
    /// Tab at the end of the page goes on in the title band, and from its end back to the
    /// page, when the band holds controls of the app's.
    fn tab_across(&mut self, key: &nk_wayland::Key) -> bool {
        let back = match KeyInput::from_key(key) {
            Some(KeyInput::Tab) => false,
            Some(KeyInput::ShiftTab) => true,
            _ => return false,
        };
        if !self.has_band() || self.page.as_ref().is_none_or(|p| p.header.is_none()) {
            return false;
        }
        let from = self.views.focused().unwrap_or(self.page_view);
        if !self.views.view(from).state().tab_leaves(back) {
            return false;
        }
        let to = if from == self.page_view {
            self.band_view
        } else {
            self.page_view
        };
        if !self.views.view(to).state().takes_tab() {
            return false;
        }
        self.give_keys(to);
        self.view_state(to).key(if back {
            KeyInput::ShiftTab
        } else {
            KeyInput::Tab
        });
        true
    }

    /// `name` is the window's for readers.
    pub fn new(
        look: WindowStyle,
        name: impl Into<String>,
        text: Box<dyn TextBackend>,
        glyphs: Glyphs,
        reduced: bool,
    ) -> Self {
        let mut state = HostView::new(ROOT as u32 + 1);
        state.set_style(look.tokens.clone(), look.types.clone(), reduced);
        let mut band = HostView::new(BAND_ROOT as u32 + 1);
        band.set_style(look.tokens.clone(), look.types.clone(), reduced);
        // The band's buttons are placed by the frame, step by step as the sidebar slides:
        // they never ease on their own (VIEW.md §13.2).
        band.state_mut().set_slides(false);
        let mut views = Host::new();
        // The page takes the whole window; the band, added over it, its strip at the top.
        let page_view = views.add(state, Takes::Bounds);
        let band_view = views.add(band, Takes::Bounds);
        // The keys go to the page until the band has a field of its own (`give_keys`).
        views.focus(Some(page_view));
        Self {
            modal_frame: None,
            previews: std::collections::HashMap::new(),
            layout: None,
            page_fills_window: false,
            page_to_edges: false,
            edge: 0.,
            suspended: false,
            active: false,
            focus_restore: None,
            look,
            name: name.into(),
            text,
            glyphs,
            page: None,
            views,
            page_view,
            band_view,
            pointer: None,
            raster: nk_render::RetainedFrame::default(),
            band_raster: nk_render::RetainedFrame::default(),
            blur_raster: nk_render::RetainedFrame::default(),
            sliding: false,
            laid_size: (0., 0.),
            chrome_layers_failed: false,
            blur_layer: None,
            band_layer: None,
            band_dirty: false,
            paint_dirty: false,
            changed: false,
            band_pointer: None,
            last_press: None,
            last: Declaration::default(),
            band_last: Declaration::default(),
            size: (0., 0.),
            scale: 1.,
            reduced,
            controls: None,
            pending: vec![],
            convergence: Convergence::default(),
            bar: Default::default(),
            drags: Default::default(),
            context: Default::default(),
            menu_request: None,
            popover_request: None,
            grab: None,
            keys: false,
            #[cfg(feature = "ime-gates")]
            ime_gate: None,
        }
    }

    /// Place the split layout in the window's content and let it supply the navigation band.
    pub fn with_layout(mut self, layout: impl WindowLayout) -> Self {
        self.layout = Some(Box::new(layout));
        self
    }

    /// Fit a window without a sidebar to its content at the preferred width within the compositor's
    /// logical bounds. A zero bound leaves that axis unconstrained.
    pub fn fit_size(
        &mut self,
        content: &Node,
        width: u32,
        padding: Space,
        bounds: (u32, u32),
        scale: f64,
    ) -> (u32, u32) {
        let fit = |size, bound| match bound {
            0 => size,
            bound => u32::min(size, bound),
        };
        let width = width.saturating_add((2. * self.look.tokens.spacing.px(padding)) as u32);
        let width = fit(width, bounds.0);
        let height = self.fit_height(width, scale, content);
        (width, fit(height, bounds.1))
    }

    /// Natural logical height of a window without a sidebar at a given width and scale.
    pub fn fit_height(&mut self, width: u32, scale: f64, content: &Node) -> u32 {
        let with_bar = self
            .bar
            .node(&self.look)
            .map(|bar| Node::column("frame/measure", vec![bar, content.clone()]));
        let height = Self::measured_height(
            with_bar.as_ref().unwrap_or(content),
            f64::from(width),
            scale,
            &self.look,
            self.text.as_mut(),
        );
        (height + self.look.frame.band + self.look.frame.content_gap).ceil() as u32
    }

    fn measured_height(
        content: &Node,
        width: f64,
        scale: f64,
        look: &WindowStyle,
        text: &mut dyn TextBackend,
    ) -> f64 {
        let mut measured = ViewState::new(0);
        measured.layout(
            content,
            (width, 0.),
            scale,
            look.tokens.with_types(&look.types),
            text,
            Instant::now(),
        );
        measured.natural_size(text).1
    }

    pub fn font_catalogue(&self) -> Option<Box<dyn nk_text::FontCatalogue>> {
        self.text.font_catalogue()
    }
    pub fn look(&self) -> &WindowStyle {
        &self.look
    }
    /// Replace the images resolved by picture identifiers in the current page.
    pub fn set_pictures(
        &mut self,
        pictures: std::collections::HashMap<String, std::sync::Arc<nk_render::Raster>>,
    ) {
        self.glyphs.set_pictures(pictures);
        self.paint_dirty = true;
    }
    pub fn set_app_icon_theme(&mut self, theme: &str) {
        self.glyphs.set_app_icon_theme(theme);
        self.paint_dirty = true;
    }
    /// Whether an icon of this name is found: an app's before it is installed is not.
    pub fn has_icon(&self, name: &str, size: f64) -> bool {
        let mut glyphs = self.glyphs.clone();
        glyphs.app_icon(name, size).is_some() || glyphs.get(name, size).is_some()
    }
    /// A new appearance from the portal.
    pub fn set_look(&mut self, look: WindowStyle, reduced: bool) {
        self.look = look;
        self.reduced = reduced;
        for id in [self.page_view, self.band_view] {
            self.views.view_mut(id).set_style(
                self.look.tokens.clone(),
                self.look.types.clone(),
                reduced,
            );
        }
        self.lay(Instant::now());
        self.views.restyle_list(reduced);
        if let Some(p) = self.views.popover_mut() {
            p.restyle(reduced);
        }
    }
    fn has_band(&self) -> bool {
        self.modal_frame.is_none()
    }

    /// Give the page the window's available height. Its grow children can
    /// fill it, with any scrolling regions nested inside the page.
    pub fn set_page_fills_window(&mut self, fill: bool) {
        self.page_fills_window = fill;
        self.lay(Instant::now());
    }
    /// `set_page_fills_window`, as the window is made.
    pub fn with_full_page(mut self) -> Self {
        self.page_fills_window = true;
        self
    }
    /// The page takes the whole window, under its header too: a list there keeps
    /// `WindowChromeStyle::page_top` clear before its first row (`ListView::clear`) and its
    /// rows pass under the header's glass. Beside an open sidebar the page starts where the
    /// sidebar ends, as every page does.
    pub fn with_page_to_edges(mut self) -> Self {
        self.page_fills_window = true;
        self.page_to_edges = true;
        self
    }
    /// Change the window's layout in place, when it is an `L`, and place the page again.
    pub fn edit_layout<L: WindowLayout>(&mut self, edit: impl FnOnce(&mut L)) {
        let Some(layout) = &mut self.layout else {
            return;
        };
        if let Some(layout) = (&mut **layout as &mut dyn std::any::Any).downcast_mut() {
            edit(layout);
            self.lay(Instant::now());
        }
    }
    fn layout_time(&self, now: Instant) -> LayoutTime<'_> {
        LayoutTime {
            now,
            motion: &self.look.tokens.motion,
            reduced: self.reduced,
        }
    }
    /// Before show(), choose whether the split layout supplies its sidebar,
    /// toggle and history controls. Full-width pages keep the window's layers.
    pub fn set_navigation_visible(&mut self, visible: bool) {
        if let Some(layout) = &mut self.layout {
            layout.set_navigation(
                visible,
                LayoutTime {
                    now: Instant::now(),
                    motion: &self.look.tokens.motion,
                    reduced: self.reduced,
                },
            );
        }
    }

    /// The app's model changed: the page it shows now.
    pub fn show(&mut self, page: WindowContent) {
        self.page = Some(page);
        self.lay(Instant::now());
    }
    /// Closes the open popover at the next commit (`Gtk.Popover.popdown`): a choice made in
    /// it that ends its work, as a playlist chosen to add a song to (VIEW.md §28).
    pub fn dismiss_popover(&mut self) {
        if self.views.popover().is_some() {
            self.popover_request = Some(PopoverRequest::Close);
        }
    }
    /// External data invalidated a choice context. Close an open or queued list
    /// at the next commit, before accepting input against the replacement data.
    pub fn cancel_menu(&mut self) {
        self.menu_request = Some(MenuRequest::Close);
    }
    /// Whether a text field has the focus: a character typed now is its text, never a
    /// shortcut of the app's.
    pub fn editing(&mut self) -> bool {
        page!(self).text_input().focused
    }
    /// Focus the first enabled control in a newly presented section; false when it holds
    /// none (yet).
    pub fn focus_first_under(&mut self, key: impl Into<Key>) -> bool {
        let key = key.into();
        for view in [self.page_view, self.band_view] {
            if self.view_state(view).focus_first_under(&key) {
                self.give_keys(view);
                self.changed = true;
                self.dirty_view(view);
                return true;
            }
        }
        false
    }
    /// Scrolls the content to its top, as a new page opens.
    pub fn to_top(&mut self) {
        page!(self).scroll_region(&Self::CONTENT.into(), ScrollBy::Pixels(-1e9));
    }
    /// The control owning this pointer sequence. Bindings can distinguish its
    /// drag updates from concurrent keyboard/reader requests for another control.
    pub fn captured(&self) -> Option<&Key> {
        page_ref!(self).captured()
    }
    /// A control's value (a slider's), as the view holds it.
    pub fn value(&self, key: &crate::view::Key) -> Option<f64> {
        page_ref!(self).value(key)
    }
    pub fn scroll_window(&self, key: &Key) -> Option<(f64, f64)> {
        page_ref!(self).window(key)
    }
    fn take_actions(&mut self) -> Vec<Activated> {
        let mut out = Vec::new();
        for action in std::mem::take(&mut self.pending) {
            self.route(action, &mut out);
        }
        out
    }
    pub fn sidebar_open(&self) -> bool {
        self.layout.as_ref().is_some_and(|layout| layout.open())
    }

    /// Lays the page out in the frame at `now`, and the band over it.
    fn lay(&mut self, now: Instant) {
        if let (Some(modal), Some(page)) = (&self.modal_frame, &self.page) {
            let side_by_side =
                modal.side_by_side(self.size.0, &self.look, self.scale, self.text.as_mut());
            let root = modal.content(page, &self.look, self.controls, side_by_side);
            page!(self).set_slides(false);
            page!(self).layout(
                &root,
                self.size,
                self.scale,
                self.look.tokens.with_types(&self.look.types),
                self.text.as_mut(),
                now,
            );
            self.views
                .view_mut(self.page_view)
                .set_bounds([0., 0., self.size.0, self.size.1]);
            // A dialog has no title band: nothing of it takes the pointer or the reader.
            self.views.show(self.band_view, false);
            self.changed = true;
            self.paint_dirty = true;
            return;
        }
        let Some(mut page) = self.page.clone() else {
            return;
        };
        let f = &self.look.frame;
        let time = LayoutTime {
            now,
            motion: &self.look.tokens.motion,
            reduced: self.reduced,
        };
        let title = Node::text(
            "band/title/text",
            std::mem::take(&mut page.title),
            self.look.types.style(Type::Subtitle, Weight::Semibold),
        )
        .lines(1);
        let title = page.header.take().unwrap_or(title);
        let band = match &self.layout {
            Some(layout) => layout.title_band(f, self.size, self.controls, time, &page, title),
            None => f.title_band(self.size, self.controls, title),
        };
        let bar = self.bar.node(&self.look);
        if self.page_fills_window {
            let menu_height = bar.as_ref().map_or(0., |bar| {
                let leading = self
                    .layout
                    .as_ref()
                    .map_or(0., |layout| layout.page_room(f, time));
                Self::measured_height(
                    bar,
                    (self.size.0 - leading).max(1.),
                    self.scale,
                    &self.look,
                    self.text.as_mut(),
                )
            });
            page.content = if self.page_to_edges && bar.is_none() {
                let content = page.content.height(self.size.1);
                Node::column(WindowChromeStyle::TO_EDGES, vec![content])
            } else {
                let room = self.size.1 - f.band - f.content_gap - menu_height;
                page.content.height(room.max(0.))
            };
        }
        let foot = page.foot.take();
        let main = match &self.layout {
            Some(layout) => layout.content(f, self.size, time, page, bar),
            None => f.page_view(0., page.content, bar),
        };
        let main = match foot {
            // Centred over the page, beside the sidebar.
            Some(foot) => {
                let room = self.layout.as_ref().map_or(0., |l| l.page_room(f, time));
                Node::overlay("window/foot", main).layer(
                    crate::Align::Center,
                    crate::Align::End,
                    crate::Padding::default(),
                    Node::row("window/foot/page", vec![foot]).margin_resolved(0., 0., 0., room),
                )
            }
            None => main,
        };
        // The frame moves the sidebar's glass and the content's panes itself as the sidebar
        // slides or the window resizes. An ease of nk-view's own over each step would trail
        // behind the content's edge and start again every frame (VIEW.md §13.2). A change of
        // the model, a reveal opening, still slides what it moved.
        let framed = self.sliding || self.layout_animating(now) || self.size != self.laid_size;
        page!(self).set_slides(!framed);
        self.laid_size = self.size;
        let opened = self.take_previews(&main);
        let f = &self.look.frame;
        page!(self).layout(
            &main,
            self.size,
            self.scale,
            self.look.tokens.with_types(&self.look.types),
            self.text.as_mut(),
            now,
        );
        for (root, target) in opened {
            if page_ref!(self).is_in_subtree(target, root) && page!(self).focus_first_under(target)
            {
                break;
            }
        }
        band!(self).layout(
            &band,
            (self.size.0, f.band),
            self.scale,
            self.look.tokens.with_types(&self.look.types),
            self.text.as_mut(),
            now,
        );
        // Where each view is on the window: the host routes the pointer by them.
        self.views
            .view_mut(self.page_view)
            .set_bounds([0., 0., self.size.0, self.size.1]);
        self.views
            .view_mut(self.band_view)
            .set_bounds([0., 0., self.size.0, f.band]);
        self.views.show(self.band_view, true);
        self.band_dirty = true;
        self.changed = true;
        // A list whose owner is gone, or holds other options now, is closed.
        if let Some((view, m)) = self.views.list()
            && let Some(owner) = m.owner()
            && (self.views.view(view).state())
                .list(owner)
                .is_none_or(|list| list.items != m.list().items)
        {
            self.menu_request = Some(MenuRequest::Close);
        }
    }

    /// Capture departing pages through their *old* source nodes. Opening groups
    /// offer their own focus targets in tree order, the previously focused group first.
    fn take_previews<'a>(&mut self, main: &'a Node) -> Vec<(&'a Key, &'a Key)> {
        let mut next = std::collections::HashMap::new();
        let mut keep = std::collections::HashSet::new();
        let mut opened = Vec::new();
        for group in main.preview_groups(&self.look.tokens) {
            let previous = self.previews.get(group.group);
            if group.visible.is_none()
                && previous.is_none_or(|p| p.visible.is_some())
                && let Some(target) = group.focus
            {
                let state = page_ref!(self);
                let focused = state
                    .focus()
                    .is_some_and(|k| state.is_in_subtree(k, group.group));
                let candidate = (group.group, target);
                if focused {
                    opened.insert(0, candidate);
                } else {
                    opened.push(candidate);
                }
            }
            if let Some(Preview {
                source,
                visible: Some(page),
            }) = self.previews.remove(group.group)
                && group.visible != Some(&page)
                && let Some((_, id)) = group.pictures.iter().find(|(key, _)| **key == page)
                && page_ref!(self).is_in_subtree(&source, group.group)
            {
                self.capture_preview(id, &source, group.size);
            }
            keep.extend(group.pictures.into_iter().map(|(_, id)| id));
            next.insert(
                group.group.clone(),
                Preview {
                    source: group.source.clone(),
                    visible: group.visible.cloned(),
                },
            );
        }
        self.previews = next;
        self.glyphs.retain_thumbnails(|id| keep.contains(id));
        opened
    }

    /// The top of this view's source at the requested logical size and surface scale.
    fn capture_preview(&mut self, id: &str, source: &Key, size: (f64, f64)) {
        let Some(r) = page!(self)
            .rect(source)
            .filter(|r| r[2] >= 1. && r[3] >= 1.)
        else {
            return;
        };
        let pixels = |length: f64| (length * self.scale).round().clamp(1., 4096.) as u16;
        let (w, h) = (pixels(size.0), pixels(size.1));
        // Pixels per logical pixel: the page's width fills the picture's.
        let k = f64::from(w) / r[2];
        // The rows the page fills; under a shorter page its last row goes on to the foot.
        let rows = ((r[3] * k).round() as usize).clamp(1, usize::from(h));
        let mut c = nk_render::Canvas::at(w, h, k, (r[0], r[1]));
        let [red, green, blue] = self.look.background;
        let area = nk_text::Rect {
            x: r[0] as f32,
            y: r[1] as f32,
            width: r[2] as f32,
            height: (f64::from(h) / k) as f32,
        };
        c.rect(
            area,
            nk_render::Color::new([red as f32, green as f32, blue as f32, 1.]),
        );
        c.clip(nk_text::Rect {
            height: (rows as f64 / k) as f32,
            ..area
        });
        let look = self.look.tokens.with_types(&self.look.types);
        let painted = page!(self).paint_with_glyphs(&mut c, look, &mut self.glyphs, None, false);
        c.pop_clip();
        if let Err(e) = painted {
            crate::diagnostics::warning(format!("preview {id}: {e}"));
            return;
        }
        // The canvas gives wl_shm's ARGB8888, little-endian (B, G, R, A); a raster is R, G, B, A.
        let mut pixels = c.finish();
        let stride = usize::from(w) * 4;
        let (page, under) = pixels.split_at_mut(rows * stride);
        let last = &page[(rows - 1) * stride..];
        for row in under.chunks_exact_mut(stride) {
            row.copy_from_slice(last);
        }
        for p in pixels.as_chunks_mut::<4>().0 {
            p.swap(0, 2);
        }
        match nk_render::Raster::from_rgba(w, h, pixels) {
            Ok(raster) => self
                .glyphs
                .set_thumbnail(id.to_owned(), std::sync::Arc::new(raster)),
            Err(e) => crate::diagnostics::warning(format!("preview {id}: {e}")),
        }
    }

    pub fn layout_animating(&self, now: Instant) -> bool {
        self.layout
            .as_ref()
            .is_some_and(|layout| layout.animating(self.layout_time(now)))
    }

    fn set_layout_visibility(&mut self, toggle: bool) {
        let Some(layout) = &mut self.layout else {
            return;
        };
        let now = Instant::now();
        let time = LayoutTime {
            now,
            motion: &self.look.tokens.motion,
            reduced: self.reduced,
        };
        if toggle {
            layout.toggle(time);
        } else {
            layout.dismiss(time);
        }
        self.sliding = true;
        self.lay(now);
    }

    /// The frame's own actions are the window's; the rest go to the app. A selection in a
    /// sidebar open over the page closes it.
    fn route(&mut self, a: Activated, out: &mut Vec<Activated>) {
        if self.heading_action(&a) {
            return;
        }
        if self
            .layout
            .as_ref()
            .is_some_and(|layout| layout.is_toggle(&a))
        {
            return self.set_layout_visibility(true);
        }
        if page_ref!(self).opening_overlay(&a.key) {
            return;
        }
        if self
            .layout
            .as_ref()
            .is_some_and(|layout| layout.choice_closes(&a, page_ref!(self)))
        {
            self.set_layout_visibility(false);
        }
        out.push(a);
    }

    #[cfg(feature = "ime-gates")]
    pub fn observe_ime(&mut self, observer: impl crate::ime_gate::Observer + 'static) {
        self.ime_gate = Some(Box::new(observer));
    }

    pub fn poll_interval_ms(&self) -> u32 {
        #[cfg(feature = "ime-gates")]
        if self.ime_gate.is_some() {
            return 16;
        }
        if !self.pending.is_empty() || self.views.has_rebuilds() {
            return 0;
        }
        let sliding = self.layout_animating(Instant::now());
        let menu = self
            .views
            .list()
            .map(|(_, m)| m)
            .is_some_and(|m| m.animating())
            || self.views.held().is_some_and(crate::Held::animating)
            || self.views.popover().is_some_and(|(_, _, p)| p.animating());
        if page_ref!(self).animating()
            || band_ref!(self).animating()
            || sliding
            || menu
            || self.drag_scrolls()
        {
            16
        } else {
            // Awake when a tooltip falls due.
            let tip = self
                .views
                .tooltip_wait(Instant::now(), &self.look.tokens.tooltip)
                .map_or(100, |d| d.as_millis().clamp(1, 100) as u32);
            // And when a text cursor shows or hides.
            let now = Instant::now();
            let popover = self.views.popover().map(|(_, _, p)| p.view());
            [page_ref!(self), band_ref!(self)]
                .into_iter()
                .chain(popover)
                .filter_map(|view| view.caret_deadline(now))
                .map(|at| at.saturating_duration_since(now).as_millis().clamp(1, 100) as u32)
                .fold(tip.min(100), u32::min)
        }
    }

    /// A turn without an event: the reader's requests, the slide's next step, the fades.
    pub fn idle(&mut self) -> Result<Vec<Activated>> {
        if self.suspended {
            return Ok(vec![]);
        }
        let mut out = self.take_actions();
        self.drag_turn();
        let now = Instant::now();
        for request in self.views.reader_requests() {
            let request = if let Some(modal) = &self.modal_frame {
                let Some(request) = modal.request(request) else {
                    continue;
                };
                request
            } else {
                request
            };
            // The popover's own nodes are its own.
            if let Some(p) = self.views.popover_mut()
                && request_id(&request).is_some_and(|id| p.owns(id))
            {
                self.grab = None;
                self.keys = true;
                if let Some(a) = p.reader(request) {
                    self.route(a, &mut out);
                }
                self.changed = true;
                continue;
            }
            if let Request::SetText(id, _) | Request::SetSelection(id, _) = &request {
                let view = self.views.knows(*id).unwrap_or(self.page_view);
                if let Some(key) = self.views.view(view).key_of(*id).cloned() {
                    let ask = match request {
                        Request::SetText(_, text) => ComponentRequest::SetText(text),
                        Request::SetSelection(_, range) => ComponentRequest::SetSelection(range),
                        _ => unreachable!(),
                    };
                    if let Some(a) = self.view_state(view).respond(&key, ask) {
                        self.route(a, &mut out);
                    }
                    self.changed = true;
                    self.dirty_view(view);
                }
                continue;
            }
            let (id, activate, value) = match request {
                Request::Focus(id) => (id, false, None),
                Request::Activate(id) => (id, true, None),
                Request::SetValue(id, v) => (id, false, Some(v)),
                _ => continue,
            };
            self.grab = None;
            self.keys = true;
            if self.context_reader(id, activate, &mut out)
                || self.bar_reader(id, activate, &mut out)
            {
                continue;
            }
            let option = [self.page_view, self.band_view]
                .into_iter()
                .find_map(|view| self.view_state(view).option_value(id));
            if let Some((owner, choice)) = option {
                // The component owns the option's value and decides whether it can be set.
                match (activate, self.views.list_mut()) {
                    (true, _) => self.select_value(&owner, Some(choice), &mut out),
                    (false, Some(m)) if m.owner() == Some(&owner) => m.light(&choice),
                    _ => {}
                }
                self.changed = true;
                continue;
            }
            // The host knows which view's control the id names.
            let activated = if self.views.knows(id) == Some(self.band_view) {
                if !activate {
                    self.give_keys(self.band_view);
                }
                self.band_dirty = true;
                self.views.request(id, activate).and_then(|(_, a)| a)
            } else {
                if !activate && value.is_none() {
                    self.give_keys(self.page_view);
                }
                match value {
                    Some(v) => {
                        let key = self.views.view(self.page_view).key_of(id).cloned();
                        key.and_then(|k| page!(self).request_value(&k, v))
                    }
                    None => self.views.request(id, activate).and_then(|(_, a)| a),
                }
            };
            if let Some(a) = activated {
                self.route(a, &mut out);
            }
            self.changed = true;
        }
        let sliding = self.layout_animating(now);
        if sliding || self.sliding {
            // The slide: the frame laid out again at each step, and once more at its end.
            self.lay(now);
        }
        self.sliding = sliding;
        if band!(self).animating() {
            // A hover or press fading on the band's glass.
            let ticked = band!(self).tick(
                self.look.tokens.with_types(&self.look.types),
                self.text.as_mut(),
                Instant::now(),
            );
            for a in ticked.activated {
                self.route(a, &mut out);
            }
            self.band_dirty = true;
        }
        if let Some(m) = self.views.list_mut() {
            // The list's scroll bar fading.
            m.tick(&self.look, self.text.as_mut());
        }
        let ticked = self
            .views
            .popover_mut()
            .map(|p| p.tick(&self.look, self.text.as_mut()));
        // A press fading, a scroll bar, a switch sliding in the popover.
        for a in ticked.into_iter().flatten() {
            self.route(a, &mut out);
        }
        self.paint_dirty |= page!(self).blink_caret(now);
        self.band_dirty |= band!(self).blink_caret(now);
        // A toast whose time is up reports its dismiss action (§23).
        for a in page!(self).due(now) {
            self.route(a, &mut out);
        }
        if page!(self).animating() {
            let ticked = page!(self).tick(
                self.look.tokens.with_types(&self.look.types),
                self.text.as_mut(),
                Instant::now(),
            );
            for a in ticked.activated {
                self.route(a, &mut out);
            }
            self.paint_dirty = true;
            // At an animation's end what the reader sees may have changed with it: a reveal
            // that opened now holds what it shows.
            self.changed |= !page!(self).animating();
        }
        Ok(out)
    }

    /// Offer Enter to the focused control before trying a dialog's default response.
    /// An open popup still owns its keyboard input through `event`.
    pub fn dialog_enter(&mut self, key: &nk_wayland::Key) -> Option<(bool, Vec<Activated>)> {
        if self.views.list().map(|(_, m)| m).is_some() || self.views.popover().is_some() {
            return None;
        }
        self.grab = key.serial;
        self.keys = true;
        let (handled, activation) = page!(self).enter();
        let mut out = Vec::new();
        if let Some(activation) = activation {
            self.route(activation, &mut out);
        }
        self.changed = true;
        self.paint_dirty = true;
        Some((handled, out))
    }
    /// An event for the window. What it does not take (a key no control wants) comes back as
    /// `false`, for the app's own shortcuts; activations come back for the app to act on.
    pub fn event(&mut self, event: Event, window: &mut Surface) -> Result<(bool, Vec<Activated>)> {
        let (taken, mut actions) = self.route_event(event, window)?;
        for action in self.dispatch(window) {
            self.route(action, &mut actions);
        }
        Ok((taken, actions))
    }

    fn route_event(
        &mut self,
        event: Event,
        window: &mut Surface,
    ) -> Result<(bool, Vec<Activated>)> {
        if matches!(event, Event::PreparePaint) {
            self.prepare_paint(window);
            return Ok((true, vec![]));
        }
        #[cfg(feature = "ime-gates")]
        let event = {
            let mut event = event;
            if let Some(observer) = &mut self.ime_gate {
                let composing = page!(self)
                    .probe_editor()
                    .is_some_and(|e| e.preedit().is_some());
                if !observer.dispatch(&mut event, composing) {
                    return Ok((true, vec![]));
                }
            }
            event
        };
        if self.drag_event(&event, window) {
            return Ok((true, vec![]));
        }
        if let Event::Focus(active) = &event {
            self.active = *active;
            if !active {
                page!(self).cancel_drag_on_exit();
            }
            self.changed = true;
        }
        let now = Instant::now();
        let mut out = vec![];
        match &event {
            Event::Button {
                pressed: true,
                serial,
                ..
            } => {
                self.grab = Some(*serial);
                self.keys = false;
            }
            Event::Key(key) => {
                self.grab = key.serial;
                self.keys = true;
            }
            _ => {}
        }
        if self.views.tooltip_turn(&event, &self.look.tokens.tooltip) {
            return Ok((true, out));
        }
        if let Some(p) = self.views.popover_mut() {
            let outcome = match event {
                Event::PopupOverlay { id, event } if id == p.id() => p.event(event),
                // Without a grab (a reader opened it) the keys still come here: they are the
                // popover's while it is open.
                Event::Key(key) => p.key(&key),
                // A press anywhere else closes it, and does nothing more.
                Event::Button { pressed: true, .. } => crate::PopoverOutcome::Closed,
                event => {
                    return self.event_past_popups(event, window, now, out);
                }
            };
            match outcome {
                crate::PopoverOutcome::Closed => self.popover_request = Some(PopoverRequest::Close),
                crate::PopoverOutcome::Activated(a) => self.route(a, &mut out),
                crate::PopoverOutcome::None => {}
            }
            self.changed = true;
            return Ok((true, out));
        }
        self.event_past_popups(event, window, now, out)
    }

    /// An event no popover took: the list's, while one is open, else the window's.
    fn event_past_popups(
        &mut self,
        event: Event,
        window: &mut Surface,
        now: Instant,
        mut out: Vec<Activated>,
    ) -> Result<(bool, Vec<Activated>)> {
        if let Some(m) = self.views.list().map(|(_, m)| m) {
            match event {
                Event::PopupOverlay { id, event } if Some(id) == m.id() => {
                    if matches!(event, PopupEvent::Done) {
                        self.close_menu(window);
                    } else {
                        self.menu_event(event, &mut out);
                    }
                    return Ok((true, out));
                }
                // Without a grab (a reader opened it) the keys still come here: they are the
                // list's while it is open.
                Event::Key(key) => {
                    self.menu_key(key.sym, &mut out);
                    return Ok((true, out));
                }
                // A press anywhere else closes it, and does nothing more.
                Event::Button { pressed: true, .. } => {
                    self.menu_request = Some(MenuRequest::Close);
                    return Ok((true, out));
                }
                _ => {}
            }
        }
        if self.views.list().is_none()
            && self.views.popover().is_none()
            && (self.context_event(&event, &mut out)
                || (!self.context_open() && self.bar_event(&event, &mut out)))
        {
            return Ok((true, out));
        }
        if self.other_button(&event, &mut out) {
            return Ok((true, out));
        }
        let history = match &event {
            Event::Key(key) => self.layout.as_ref().and_then(|l| l.navigation_key(key)),
            _ => None,
        };
        if let Event::Key(key) = &event
            && history.is_none()
        {
            if self.tab_across(key) {
                return Ok((true, out));
            }
            let (handled, activated) = self.views.key_event(key);
            if handled {
                if let Some((_, a)) = activated {
                    self.route(a, &mut out);
                }
                self.changed = true;
                self.paint_dirty = true;
                self.band_dirty |= self.views.focused() == Some(self.band_view);
                return Ok((true, out));
            }
        }
        let taken = match event {
            Event::Error(e) => return Err(e),
            Event::Configure | Event::PreferredScale(_) => {
                if self.has_band() {
                    window.keep_last_frame_on_paint_error();
                }
                let (w, h) = window.size();
                self.size = (w as f64, h as f64);
                self.scale = window.scale();
                if self.has_band()
                    && !self.chrome_layers_failed
                    && self.band_layer.is_none()
                    && window.supports_layers()
                    && let Err(error) = self.create_chrome(window)
                {
                    self.use_inline_chrome(window, error);
                }
                if self.has_band()
                    && let Some(layout) = &mut self.layout
                {
                    layout.adapt(self.size.0, &self.look.frame);
                }
                self.lay(now);
                true
            }
            Event::ControlsLayout(layout) => {
                self.controls = Some(layout);
                self.lay(now);
                true
            }
            Event::Layer { id, event } if Some(id) == self.band_layer => {
                self.band_event(event, window, &mut out);
                true
            }
            Event::Layer { id, event } if Some(id) == self.views.pane_layer(self.page_view) => {
                if matches!(event, LayerEvent::Button { pressed: true, .. }) {
                    self.give_keys(self.page_view);
                }
                if let Some((_, lifted)) = self.views.layer_event(id, event) {
                    if let Some(a) = lifted.activated {
                        self.route(a, &mut out);
                    }
                    self.paint_dirty |= lifted.changed;
                }
                true
            }
            Event::Motion(x, y) => {
                if !self.pointer_motion((x, y))
                    && let Some(action) = page!(self).take_drag_change()
                {
                    self.route(action, &mut out);
                }
                true
            }
            Event::PointerLeave => {
                page!(self).cancel_drag_on_exit();
                self.pointer = None;
                if self.band_is_inline() {
                    // Both views are on the window's surface: the host tells each.
                    self.band_pointer = None;
                    let left = self.views.leave();
                    self.paint_dirty |= left;
                    self.band_dirty |= left;
                } else {
                    // The band's layer has its own leave.
                    self.paint_dirty |= page!(self).pointer_leave();
                }
                true
            }
            Event::Button {
                pressed: true,
                serial,
                time,
                ..
            } if self.band_is_inline()
                && self.band_pointer.is_some()
                && band_ref!(self).hover().is_none() =>
            {
                // A press on the band where no button is: the window moves.
                self.band_press(serial, time, window);
                true
            }
            Event::Button {
                pressed,
                modifiers,
                serial,
                ..
            } => {
                let routed = match (pressed, self.pointer) {
                    (true, Some(p)) => self.views.press_with_modifiers(p, now, modifiers),
                    (false, _) => self.views.release_with_modifiers(now, modifiers),
                    (true, None) => None,
                };
                let (view, activated) = routed.unwrap_or_else(|| {
                    // Nowhere the host knows of (no motion yet, a release after the band moved
                    // the window): the view the pointer was last over.
                    if self.band_is_inline() && self.band_pointer.is_some() {
                        (self.band_view, band!(self).button(pressed, now))
                    } else {
                        let a = page!(self).button_with_modifiers(pressed, now, modifiers);
                        (self.page_view, a)
                    }
                });
                if view == self.band_view {
                    self.band_dirty = true;
                    if let Some(a) = activated {
                        self.route(a, &mut out);
                        self.changed = true;
                    }
                } else {
                    if pressed {
                        self.give_keys(self.page_view);
                    }
                    self.changed = true;
                    if let Some(a) = activated {
                        self.route(a, &mut out);
                    }
                    self.paint_dirty = true;
                    if pressed {
                        self.drag_press(serial);
                    }
                }
                true
            }
            Event::Scroll(amount) if self.band_is_inline() && self.band_pointer.is_some() => {
                // The content scrolls under the band, so the wheel over it scrolls it.
                if let Some((x, y)) = self.band_pointer {
                    page!(self).pointer_motion(x, y);
                    self.paint_dirty |= page!(self).scroll(amount.into());
                    page!(self).pointer_leave();
                }
                true
            }
            Event::Scroll(amount) => {
                self.paint_dirty |= page!(self).scroll(amount.into());
                true
            }
            Event::HorizontalScroll(amount) => {
                self.paint_dirty |= page!(self).scroll_across(amount.into());
                true
            }
            // Escape closes a sidebar open over the page.
            Event::Key(key)
                if key.sym == 0xff1b
                    && self
                        .layout
                        .as_ref()
                        .is_some_and(|layout| layout.over_content()) =>
            {
                self.set_layout_visibility(false);
                true
            }
            Event::Key(_) if history.is_some() => {
                out.extend(history);
                true
            }
            Event::Key(_) => false,
            Event::Ime(batch) => {
                if let Some((_, a)) = self.views.ime(&batch) {
                    self.route(a, &mut out);
                }
                self.changed = true;
                self.paint_dirty = true;
                self.band_dirty = true;
                true
            }
            Event::PasteReply { request, text } => {
                if let Some((_, a)) = self.views.paste_reply(request, text.as_deref()) {
                    self.route(a, &mut out);
                }
                self.changed = true;
                self.paint_dirty = true;
                self.band_dirty = true;
                true
            }
            Event::Focus(false) => {
                self.views.blur();
                self.band_dirty = true;
                self.changed = true;
                true
            }
            _ => false,
        };
        Ok((taken, out))
    }

    /// The end of a turn, after the app acted on what it was given: the window controls
    /// placed, the reader's tree published and a paint requested if anything changed.
    /// The callback builds a Page from the app model and this host
    /// (including scroll windows). Stale requests are discarded and simultaneous requests
    /// share one callback. Non-convergence keeps the last built view and logs once; transport
    /// errors still propagate. Ordinary pending activations remain for the next idle turn.
    pub fn commit(
        &mut self,
        window: &mut Surface,
        mut rebuild: impl FnMut(&Self) -> WindowContent,
    ) -> Result<()> {
        window.set_root_cursor(page_ref!(self).cursor());
        let mut convergence = std::mem::take(&mut self.convergence);
        let result = convergence.run(|again| {
            self.commit_once(window)?;
            if !self.views.has_rebuilds() {
                return Ok(false);
            }
            if again {
                let page = rebuild(self);
                self.show(page);
            } else {
                // No busy idle loop after the bounded fallback. A future model/input turn
                // may ask again, but this malformed build keeps its committed data.
                self.views.clear_rebuilds();
            }
            Ok(true)
        });
        self.convergence = convergence;
        result
    }

    fn commit_once(&mut self, window: &mut Surface) -> Result<()> {
        if self.active
            && let Some(lease) = self.focus_restore.take()
        {
            if !page!(self).restore_focus(&lease) && band!(self).restore_focus(&lease) {
                self.give_keys(self.band_view);
            }
            self.changed = true;
            self.paint_dirty = true;
        }
        let actions = self.dispatch(window);
        self.pending.extend(actions);
        // First the tooltip: a press that opens a list has quieted it, and the list's popup
        // opens only when no other is open.
        self.sync_tooltip(window);
        self.sync_context(window);
        self.sync_bar(window);
        match self.menu_request.take() {
            Some(MenuRequest::Open {
                view,
                owner,
                list,
                keys,
            }) => {
                if let Err(error) = self.open_menu(view, owner.clone(), *list, keys, window) {
                    crate::diagnostics::warning(format!("open menu {}: {error}", owner.0));
                }
            }
            Some(MenuRequest::Close) => self.close_menu(window),
            None => {}
        }
        if let Err(error) = self.sync_menu(window) {
            if let Some(menu) = self.views.list().map(|(_, m)| m) {
                crate::diagnostics::warning(format!(
                    "paint menu {}: {error}",
                    menu.owner().map_or("", |k| k.0.as_str())
                ));
            }
            self.close_menu(window);
        }
        match self.popover_request.take() {
            Some(PopoverRequest::Open { view, owner, keys }) => {
                if let Err(error) = self.open_popover(view, owner.clone(), keys, window) {
                    crate::diagnostics::warning(format!("open popover {}: {error}", owner.0));
                }
            }
            Some(PopoverRequest::Close) => self.close_popover(window),
            None => {}
        }
        if let Err(error) = self.sync_popover(window) {
            if let Some((_, owner, _)) = self.views.popover() {
                crate::diagnostics::warning(format!("paint popover {}: {error}", owner.0));
            }
            self.close_popover(window);
        }
        let input = if self.views.held().is_none()
            && self.views.list().is_none()
            && self.views.popover().is_none()
        {
            self.views.text_input()
        } else {
            Default::default()
        };
        #[cfg(feature = "ime-gates")]
        let input = {
            let mut input = input;
            if input.focused
                && let Some(observer) = &mut self.ime_gate
                && let Some(editor) = page!(self).probe_editor()
            {
                input.rect = observer.cursor(crate::ime_gate::Snapshot {
                    text: editor.text(),
                    display: editor.display_text(),
                    preedit: editor.preedit().map_or("", |p| p.text.as_str()),
                    rect: input.rect,
                })?;
            }
            input
        };
        window.set_text_input(input);
        if self.changed {
            self.changed = false;
            if page!(self).animating() {
                // What the app just laid out starts moving now, so the reader is told what
                // it shows as it starts (a reveal opening), not at its first instant, when
                // nothing of it shows yet. What that activates waits for the next turn.
                let ticked = page!(self).tick(
                    self.look.tokens.with_types(&self.look.types),
                    self.text.as_mut(),
                    Instant::now(),
                );
                self.pending.extend(ticked.activated);
            }
            if let Some(c) = self.controls {
                let (x, y) = if self.modal_frame.is_some() {
                    page!(self)
                        .rect(&"dialog/server-close".into())
                        .map(|r| (r[0], r[1]))
                        .unwrap_or((0., 0.))
                } else {
                    self.look.frame.controls_at(self.size, c)
                };
                if let Err(error) = window.place_window_controls(x, y, !self.look.dark) {
                    crate::diagnostics::warning(format!("place window controls: {error}"));
                }
            }
            let actions = self.dispatch(window);
            self.pending.extend(actions);
            self.publish(window);
            self.paint_dirty = true;
        } else if self.views.reader_retry_due() {
            self.publish(window);
        }
        if self.paint_dirty || self.band_dirty {
            window.request_paint_preparation();
        }
        Ok(())
    }

    fn band_is_inline(&self) -> bool {
        self.has_band() && self.band_layer.is_none()
    }

    fn create_chrome(&mut self, window: &mut Surface) -> Result<()> {
        // Keep the IDs as they are created so the fallback can undo a partial setup.
        let blur = window.create_layer((1, 1))?;
        self.blur_layer = Some(blur);
        for raster in [&mut self.band_raster, &mut self.blur_raster] {
            raster.reset();
        }
        window.set_layer_input_region(blur, Some(&[]))?;
        // The band's view on a layer of its own: the host gives it the layer's pointer, and
        // the window's own surface no longer routes any to it.
        let band_rect = [0., 0., self.size.0.max(1.), self.look.frame.band.max(1.)];
        self.views.lift(window, self.band_view, band_rect, None)?;
        self.band_layer = self.views.lift_of(self.band_view).map(|(layer, _)| layer);
        if let Some(layout) = &self.layout {
            let pane = layout.pane();
            self.views.lift_pane(window, self.page_view, pane)?;
        }
        Ok(())
    }

    fn use_inline_chrome(&mut self, window: &mut Surface, error: String) {
        crate::diagnostics::warning(format!("window chrome moved to the root surface: {error}"));
        // The band comes down onto the window: the host routes the surface's pointer to it.
        if self.band_layer.take().is_some() {
            self.views.lower(window, self.band_view);
            self.views.show(self.band_view, self.has_band());
        }
        self.views.lower_pane(window, self.page_view);
        self.views.drop_over(window, self.page_view);
        if let Some(id) = self.blur_layer.take()
            && let Err(error) = window.destroy_layer(id)
        {
            crate::diagnostics::warning(format!("retire chrome layer: {error}"));
        }
        self.chrome_layers_failed = true;
        page!(self).lift(None);
        page!(self).cancel_reported_drag();
        page!(self).pointer_leave();
        self.band_pointer = None;
        band!(self).pointer_leave();
        self.last_press = None;
        self.band_dirty = false;
        window.redraw();
    }

    fn prepare_paint(&mut self, window: &mut Surface) {
        if self.paint_dirty && self.has_band() {
            let edge = self.look.frame.edge(page_ref!(self).gone_past_top());
            if edge != self.edge {
                self.edge = edge;
                self.band_dirty = true;
            }
        }
        if self.paint_dirty {
            self.paint_dirty = false;
            if let Err(error) = self.take_frame(window) {
                self.use_inline_chrome(window, error);
            }
            window.redraw();
        }
        if self.band_dirty {
            if self.band_layer.is_some() {
                if let Err(error) = self.sync_band(window) {
                    self.use_inline_chrome(window, error);
                }
            } else {
                window.redraw();
                self.band_dirty = false;
            }
        }
    }

    fn semantic_tree(&mut self, window: &Surface) -> nk_a11y::Tree {
        let mut root = nk_a11y::Node::new(ROOT, nk_a11y::Role::Window, self.name.clone());
        // A toast on show is told politely (§23).
        root.announcement = page!(self).announcement();
        root.bounds = nk_a11y::Bounds {
            x: 0.,
            y: 0.,
            width: self.size.0,
            height: self.size.1,
        };
        root.states.active = self.active;
        let mut tree = self
            .views
            .view_mut(self.page_view)
            .semantics(root, ROOT + 1);
        // The band's buttons, children of the window as the rest is.
        let band = self.views.view_mut(self.band_view).semantics(
            nk_a11y::Node::new(BAND_ROOT, nk_a11y::Role::Panel, ""),
            BAND_ROOT + 1,
        );
        let children = band.nodes[&band.root].children.clone();
        for (id, node) in band.nodes {
            if id != band.root {
                tree.nodes.insert(id, node);
            }
        }
        if let Some(r) = tree.nodes.get_mut(&tree.root) {
            r.children.extend(children);
        }
        self.place_options(&mut tree, window);
        self.views.place_held(&mut tree, window);
        // The popover's nodes, a child of the window as its rows are.
        if let Some(popover) = self.views.popover_mut().and_then(|p| p.semantics(window)) {
            let root = popover.root;
            tree.nodes.extend(popover.nodes);
            if let Some(r) = tree.nodes.get_mut(&tree.root) {
                r.children.push(root);
            }
        }
        tree
    }
    fn publish(&mut self, window: &Surface) {
        if self.suspended || !self.views.reader_due() {
            return;
        }
        let mut tree = self.semantic_tree(window);
        if let Some(modal) = &self.modal_frame {
            match modal.publish(tree, self.active) {
                Ok(snapshot) => tree = snapshot,
                Err(error) => {
                    crate::diagnostics::warning(format!(
                        "AT-SPI modal snapshot discarded: {error}"
                    ));
                    self.views.hold_reader();
                    return;
                }
            }
        }
        self.views.publish(tree, crate::ReaderRevision::Every);
    }

    /// The window's glass and washes, with the lifted content presented on its own layer.
    /// A hidden projection leaves its layer empty and out of the pointer's way.
    fn take_frame(&mut self, window: &mut Surface) -> Result<()> {
        if self.has_band() && self.band_layer.is_none() {
            return Ok(());
        }
        self.views
            .place_over(window, self.page_view, self.blur_layer)?;
        self.last = page!(self).frame(&self.look.tokens, Instant::now());
        let (tokens, types, glyphs) = (&self.look.tokens, &self.look.types, &mut self.glyphs);
        let look = &self.look;
        let painted = self.views.sync_pane(
            window,
            self.page_view,
            true,
            &mut self.last,
            |f| look.glass(f),
            |c, state| state.paint_with_glyphs(c, tokens.with_types(types), glyphs, None, true),
        )?;
        let painted = self.views.sync_over(
            window,
            self.page_view,
            |f| look.glass(f),
            |c, state, key| {
                let look = tokens.with_types(types);
                let mut app_icons = glyphs.clone();
                state.paint_over(
                    key,
                    c,
                    look,
                    &mut |n, s| glyphs.get(n, s),
                    Some(&mut app_icons),
                )
            },
        )? && painted;
        // A layer with both buffers busy: tried again on the next turn.
        self.paint_dirty |= !painted;
        Ok(())
    }

    /// The two layers over the content: the blur with the window's background faded on it
    /// (both Hyalo's: the kit only says how, #1148 point 11), and the band's buttons on their
    /// glass with the title. Painted again after a layout
    /// or a change of the band's hover and press.
    fn sync_band(&mut self, window: &mut Surface) -> Result<()> {
        let (Some(blur), Some(band)) = (self.blur_layer, self.band_layer) else {
            return Ok(());
        };
        let now = Instant::now();
        let f = &self.look.frame;
        let room = self
            .layout
            .as_ref()
            .map_or(0., |layout| layout.page_room(f, self.layout_time(now)));
        let r = f.header_rect(self.size, room);
        let size = (r[2].ceil() as u32, r[3].ceil() as u32);
        window.set_position(blur, r[0], r[1])?;
        window.set_layer_size(blur, size)?;
        let own = self.page.as_ref().is_some_and(|p| p.header.is_some());
        let panes = f.graded(size.0 as f64, size.1 as f64, window.scale(), self.edge);
        window.set_layer_blur(blur, f.blur, &panes)?;
        let (top, bottom) = f.fade(self.edge, own);
        window.set_layer_fade(blur, top, bottom)?;
        // Nothing of its own: the layer's buffer stays clear over Hyalo's fade.
        let raster = &mut self.blur_raster;
        let a = window.repaint_layer(blur, |frame| {
            raster.repaint_at(
                (frame.pixel_width, frame.pixel_height),
                frame.scale,
                (0., 0.),
                |_| Ok(()),
            )
        })?;
        self.band_last = band!(self).frame(&self.look.tokens, now);
        let band_size = (self.size.0.ceil().max(1.) as u32, f.band.ceil() as u32);
        window.set_position(band, 0., 0.)?;
        window.set_layer_size(band, band_size)?;
        window.set_layer_material(band, self.look.glass(&self.band_last).as_ref())?;
        let (state, tokens, glyphs) = (band_ref!(self), &self.look.tokens, &mut self.glyphs);
        let raster = &mut self.band_raster;
        let b = window.repaint_layer(band, |frame| {
            raster.repaint_at(
                (frame.pixel_width, frame.pixel_height),
                frame.scale,
                (0., 0.),
                |c| {
                    state.paint(
                        c,
                        tokens.with_types(&self.look.types),
                        &mut |n, s| glyphs.get(n, s),
                        None,
                    )
                },
            )
        })?;
        // A layer with both buffers busy: tried again on the next turn.
        self.band_dirty = !(a && b);
        Ok(())
    }

    /// The owner `owner`'s list, opened below it in a popup as wide as it and as tall as
    /// its rows (never past the window), each option a row, the chosen one ticked and, opened
    /// from the keyboard, lit.
    fn open_menu(
        &mut self,
        view: ViewId,
        owner: Key,
        list: ListSpec,
        keys: bool,
        window: &mut Surface,
    ) -> Result<()> {
        let state = self.view_state(view);
        let opens = state
            .resolve_list(&owner, &list)
            .is_some_and(|l| !l.items.is_empty())
            && state.rect(&owner).is_some();
        if !opens {
            return Ok(());
        }
        self.close_menu(window);
        let at = crate::ListOpening {
            grab: self.grab,
            keys,
            reduced: self.reduced,
            surface: self.size,
            first_id: u64::from(MENU_ROOT),
            look: &self.look,
        };
        if self
            .views
            .open_list(window, view, owner, &list, at, self.text.as_mut())?
        {
            self.changed = true;
            self.band_dirty = true;
        }
        Ok(())
    }

    /// The tooltip of what the pointer rests on, or the keyboard reached
    /// (VIEW.md §27): none while the window is not active or is suspended.
    fn sync_tooltip(&mut self, window: &mut Surface) {
        let on_band = self.band_pointer.is_some() || self.views.focused() == Some(self.band_view);
        let view = if self.has_band() && on_band {
            self.band_view
        } else {
            self.page_view
        };
        let allowed = self.active && !self.suspended;
        self.views
            .sync_tooltip(window, view, allowed, &self.look, self.text.as_mut());
    }

    /// The popover of the button `owner`, opened pointing at it, its content the button's
    /// now; any list or popover open closes first.
    fn open_popover(
        &mut self,
        view: ViewId,
        owner: Key,
        keys: bool,
        window: &mut Surface,
    ) -> Result<()> {
        let state = self.views.view(view).state();
        if state.popover(&owner).is_none() || state.rect(&owner).is_none() {
            return Ok(());
        }
        self.close_menu(window);
        self.close_popover(window);
        let at = crate::PopoverOpening {
            grab: self.grab,
            keys,
            first_id: POPOVER_ROOT,
            look: &self.look,
        };
        if self
            .views
            .open_popover(window, view, owner, at, self.text.as_mut())?
        {
            self.changed = true;
            self.band_dirty = true;
        }
        Ok(())
    }

    /// Closes the popover, the focus back on its button, its ring shown when the popover was
    /// worked from the keyboard.
    fn close_popover(&mut self, window: &mut Surface) {
        if let Some(view) = self.views.close_popover(window, self.keys) {
            self.changed = true;
            self.dirty_view(view);
        }
    }

    /// The popover given what its button holds now, kept pointing at it, and painted when
    /// anything of it changed. Its button gone or disabled, it closes.
    fn sync_popover(&mut self, window: &mut Surface) -> Result<()> {
        if self.views.sync_popover(
            window,
            self.keys,
            &self.look,
            self.text.as_mut(),
            &mut self.glyphs,
        )? {
            self.changed = true;
        }
        Ok(())
    }

    fn close_menu(&mut self, window: &mut Surface) {
        if let Some(view) = self.views.close_list(window, self.keys) {
            self.changed = true;
            self.dirty_view(view);
        }
    }

    /// The view a list's owner is in.
    fn owner_view(&self, owner: &Key) -> ViewId {
        if band_ref!(self).rect(owner).is_some() {
            self.band_view
        } else {
            self.page_view
        }
    }

    /// Option `n` of the owner `owner` was chosen: the app hears it when it is another
    /// option, and the list closes.
    fn select(&mut self, owner: &Key, n: usize, out: &mut Vec<Activated>) {
        let view = self.owner_view(owner);
        let value = (self.view_state(view))
            .list(owner)
            .and_then(|list| list.items.get(n).map(|item| item.value.clone()));
        self.select_value(owner, value, out);
    }

    fn select_value(&mut self, owner: &Key, value: Option<crate::Value>, out: &mut Vec<Activated>) {
        let view = self.owner_view(owner);
        if let Some(value) = value
            && let Some(a) = (self.view_state(view)).respond(owner, ComponentRequest::Set(value))
        {
            out.push(a);
        }
        if self
            .views
            .list()
            .map(|(_, m)| m)
            .is_some_and(|m| m.owner() == Some(owner))
        {
            self.menu_request = Some(MenuRequest::Close);
        }
        self.changed = true;
    }

    /// The list's popup: configured, done, a key or the pointer.
    fn menu_event(&mut self, event: PopupEvent, out: &mut Vec<Activated>) {
        match &event {
            PopupEvent::Key(_) => self.keys = true,
            PopupEvent::Input(LayerEvent::Button { .. }) => self.keys = false,
            _ => {}
        }
        let Some(outcome) = self.views.list_mut().map(|m| m.event(event)) else {
            return;
        };
        self.menu_outcome(outcome, out);
    }

    /// A key while the list is open: the arrows, Home and End move along it, Enter and Space
    /// choose, Escape closes; Tab closes it and moves on.
    fn menu_key(&mut self, sym: u32, out: &mut Vec<Activated>) {
        let Some(outcome) = self.views.list_mut().map(|m| m.key(sym)) else {
            return;
        };
        self.changed = true;
        self.menu_outcome(outcome, out);
    }

    /// What the list's input came to: a row chosen, the list closed, or Tab past it.
    fn menu_outcome(&mut self, outcome: crate::MenuOutcome, out: &mut Vec<Activated>) {
        let Some(m) = self.views.list().map(|(_, m)| m) else {
            return;
        };
        match outcome {
            crate::MenuOutcome::None => {}
            crate::MenuOutcome::Closed => self.menu_request = Some(MenuRequest::Close),
            crate::MenuOutcome::Chosen(key, _) => {
                if let (Some(owner), Some(n)) = (m.owner().cloned(), m.row(&key)) {
                    self.select(&owner, n, out);
                }
            }
            crate::MenuOutcome::Tab(back) => {
                self.menu_request = Some(MenuRequest::Close);
                let view = self.views.focused().unwrap_or(self.page_view);
                if let Some(a) = self.view_state(view).key(if back {
                    KeyInput::ShiftTab
                } else {
                    KeyInput::Tab
                }) {
                    self.route(a, out);
                }
            }
        }
    }

    /// The list's popup laid out in the size Hyalo gave it and painted when anything of it
    /// changed (`PopupMenu`'s owner's list on a popup).
    fn sync_menu(&mut self, window: &mut Surface) -> Result<()> {
        let Some(m) = self.views.list_mut() else {
            return Ok(());
        };
        if m.paint(
            window,
            &self.look,
            self.text.as_mut(),
            Some(&mut self.glyphs),
        )? {
            self.changed = true;
        }
        Ok(())
    }

    /// The open list's options where a reader finds them: at their rows in the popup, in
    /// window coordinates, the row the keyboard is on focused in place of the owner.
    fn place_options(&self, tree: &mut nk_a11y::Tree, window: &Surface) {
        self.views.place_options(tree, window);
    }

    /// The buttons that are not the primary one: the secondary asks for a menu where it goes
    /// down, and the rest do nothing.
    fn other_button(&mut self, event: &Event, out: &mut Vec<Activated>) -> bool {
        let (button, pressed, serial, view, at) = match *event {
            Event::Button {
                button,
                pressed,
                serial,
                ..
            } => {
                let view = self.pointer.and_then(|p| self.views.at(p));
                (button, pressed, serial, view, self.pointer)
            }
            Event::Layer {
                id,
                event:
                    LayerEvent::Button {
                        button,
                        pressed,
                        serial,
                        x,
                        y,
                        ..
                    },
            } if Some(id) == self.band_layer => {
                (button, pressed, serial, Some(self.band_view), Some((x, y)))
            }
            Event::Layer {
                id,
                event:
                    LayerEvent::Button {
                        button,
                        pressed,
                        serial,
                        x,
                        y,
                        ..
                    },
            } if Some(id) == self.views.pane_layer(self.page_view) => {
                let at = page_ref!(self).lifted_rect().map(|r| (x + r[0], y + r[1]));
                (button, pressed, serial, Some(self.page_view), at)
            }
            _ => return false,
        };
        if button == context_menu::PRIMARY {
            return false;
        }
        // One pressed while the primary holds something (a drag) waits for nothing.
        if button == context_menu::SECONDARY
            && pressed
            && self.views.pressed().is_none()
            && let (Some(view), Some(at)) = (view, at)
        {
            let page = view == self.page_view && matches!(event, Event::Button { .. });
            self.ask_context(view, page, at, serial, out);
        }
        true
    }

    /// The pointer moved on the window's own surface: the host gives it to the view under it
    /// (the band, when it is not on a layer of its own, or the page), or to the one a press
    /// is held in, and tells the one it left.
    /// True when it went to the band.
    fn pointer_motion(&mut self, p: (f64, f64)) -> bool {
        self.pointer = Some(p);
        let changed = self.views.motion(p);
        let over = self.views.pressed().or_else(|| self.views.at(p));
        if over == Some(self.band_view) {
            self.band_pointer = Some(p);
            self.band_dirty |= changed;
            self.paint_dirty |= changed;
            true
        } else {
            if self.band_is_inline() {
                self.band_pointer = None;
            }
            // The host may have taken the band's hover off as the pointer left it: paint it.
            self.band_dirty |= changed;
            self.paint_dirty |= changed;
            false
        }
    }

    /// A press on the band where nothing else is: the window moves, or a second press
    /// within the double-click time toggles it maximised.
    fn band_press(&mut self, serial: u32, time: u32, window: &mut Surface) {
        let double = self.look.frame.double_click_ms;
        if self
            .last_press
            .is_some_and(|t| time.wrapping_sub(t) <= double)
        {
            self.last_press = None;
            window.window_action(WindowAction::ToggleMaximize);
        } else if let Err(error) = window.move_from_pointer_press(serial) {
            crate::diagnostics::warning(format!("move window from its band: {error}"));
        } else {
            self.last_press = Some(time);
        }
    }

    /// The pointer on the band's layer: the host gives it to the band's view, except a press
    /// where no button is (the window moves) and the wheel (the content under the band
    /// scrolls).
    fn band_event(&mut self, event: LayerEvent, window: &mut Surface, out: &mut Vec<Activated>) {
        let Some(layer) = self.band_layer else {
            return;
        };
        match event {
            LayerEvent::Motion(x, y) => {
                self.band_pointer = Some((x, y));
                // Off the page, whichever way the pointer came (its sidebar's layer too).
                self.paint_dirty |= page!(self).pointer_leave();
            }
            LayerEvent::Leave => self.band_pointer = None,
            LayerEvent::Button {
                pressed: true,
                serial,
                time,
                ..
            } if band_ref!(self).hover().is_none() => {
                return self.band_press(serial, time, window);
            }
            // The content scrolls under the band, so the wheel over it scrolls it.
            LayerEvent::Scroll(amount) => {
                if let Some((x, y)) = self.band_pointer {
                    page!(self).pointer_motion(x, y);
                    self.paint_dirty |= page!(self).scroll(amount.into());
                    page!(self).pointer_leave();
                }
                return;
            }
            _ => {}
        }
        if let Some((_, lifted)) = self.views.layer_event(layer, event) {
            if let Some(a) = lifted.activated {
                self.route(a, out);
                self.changed = true;
            }
            self.band_dirty |= lifted.changed;
        }
    }

    /// The window's own surface: the page (the sidebar is on its layer), or, without a
    /// compositor's glass and layers (D5), all of it on an opaque base of our own.
    pub fn paint(&mut self, frame: Frame) -> Result<nk_wayland::Painted> {
        // The sidebar and band paint on their own layers. The root has only
        // the page, clipped to its viewport: from the window's edge when it goes under the
        // sidebar, with transparent pixels to its left when the two are split.
        let left = if frame.material
            && self.has_band()
            && self.views.pane_layer(self.page_view).is_some()
            && self.band_layer.is_some()
            && page!(self).lifted_rect().is_some()
            && self.size == (f64::from(frame.width), f64::from(frame.height))
            && self.scale == frame.scale
        {
            page!(self)
                .rect(&Self::CONTENT.into())
                .map_or(0, |rect| (rect[0] * frame.scale).floor() as u16)
        } else {
            0
        };
        let has_band = self.has_band();
        let (pixels, changed) = self.raster.paint(
            (frame.pixel_width, frame.pixel_height),
            frame.scale,
            left,
            |c| {
                if !frame.material {
                    let [r, g, b] = self.look.background;
                    c.rect(
                        nk_text::Rect {
                            x: 0.,
                            y: 0.,
                            width: frame.width as f32,
                            height: frame.height as f32,
                        },
                        nk_render::Color::new([r as f32, g as f32, b as f32, 1.]),
                    );
                }
                let now = Instant::now();
                if self.band_layer.is_none() {
                    // Without layers, paint the content and its washes together.
                    self.last = page!(self).frame(&self.look.tokens, now);
                }
                let glyphs = &mut self.glyphs;
                page!(self).paint_with_glyphs(
                    c,
                    self.look.tokens.with_types(&self.look.types),
                    glyphs,
                    (!frame.material).then_some(&self.last),
                    false,
                )?;
                if has_band && self.band_layer.is_none() {
                    // No layers (D5): the band in the window itself, opaque, over the content.
                    let f = &self.look.frame;
                    let opaque = WindowChromeStyle {
                        opaque: true,
                        ..f.clone()
                    };
                    opaque.paint_fade(c, [0., 0., self.size.0, f.band], self.look.background);
                    self.band_last = band!(self).frame(&self.look.tokens, now);
                    band!(self).paint(
                        c,
                        self.look.tokens.with_types(&self.look.types),
                        &mut |name, size| glyphs.get(name, size),
                        Some(&self.band_last),
                    )?;
                }
                Ok(())
            },
        )?;
        Ok(nk_wayland::Painted::kept(pixels, changed))
    }
    pub fn material(&self) -> Option<Material> {
        self.look.glass(&self.last)
    }
    pub fn window_background(&self) -> Option<WindowBackground> {
        if !self.has_band() {
            return None;
        }
        Some(WindowBackground {
            color: self.look.background,
            level: None,
        })
    }
}

/// What `check` asks of a window that never opens.
impl Window {
    pub(crate) fn lay_out(&mut self, page: WindowContent, size: (f64, f64)) -> &ViewState {
        (self.size, self.scale) = (size, 1.);
        self.show(page);
        page_ref!(self)
    }
}

/// What tests ask of a window that never opened.
#[cfg(any(test, feature = "testing"))]
#[doc(hidden)]
impl Window {
    pub fn page_state(&self) -> &ViewState {
        page_ref!(self)
    }
    pub fn band_state(&self) -> &ViewState {
        self.views.view(self.band_view).state()
    }
    pub fn size(&self) -> (f64, f64) {
        self.size
    }
    pub fn resize(&mut self, size: (f64, f64), scale: f64) {
        (self.size, self.scale) = (size, scale);
    }
    pub fn lay_now(&mut self) {
        self.lay(Instant::now());
    }
    /// The picture kept under `name`, a page's captured one among them.
    pub fn held_picture(&self, name: &str) -> Option<std::sync::Arc<nk_render::Raster>> {
        self.glyphs.picture(name)
    }
}
