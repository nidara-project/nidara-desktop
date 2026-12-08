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
use crate::components::{HostRequest, ListSpec, ReplyTarget, Request as ComponentRequest};
use crate::frame::FrameStyle;
use crate::host::{Glyphs, Type, TypeScale, Weight};
use crate::host_view::{Host, HostView, Takes, ViewId};
use crate::sidebar_layout::{SidebarLabels, SidebarLayout};
use crate::state::{Activated, Frame as ViewFrame, KeyInput, ScrollBy, ViewState};
use crate::tokens::{Space, Tokens};
use crate::view::{Key, Node};
use nk_a11y::{Request, bridge::Bridge};
use nk_platform::{exports::Exports, material::panel::PanelMaterial, portal::Appearance};
use nk_text::TextBackend;
use nk_wayland::{
    ControlsLayout, Event, Frame, LayerEvent, LayerId, Material, MenuPopupPlacement, Pane,
    PopupEvent, PopupId, PopupPlacement, PopupSide, Result, Surface, WindowAction,
    WindowBackground,
};
use std::time::{Duration, Instant};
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

/// The content's scroll region.
pub const CONTENT: &str = "frame/content";
/// The window's node in the reader's tree; the view's ids follow it.
const ROOT: u64 = 1;
/// Where the band's semantic ids start, clear of the view's.
const BAND_ROOT: u64 = 1_000_000;
/// Where an owner's list's region ids start (it declares none, but its view needs a base).
const MENU_ROOT: u32 = 2_000_000;
/// The list's scroll region and the key of its row `n`.
/// An owner's list, open in a popup over the window (VIEW.md §13.9).
struct Menu {
    id: PopupId,
    /// The owner it is the list of, its options and the one chosen when it opened.
    owner: Key,
    list: ListSpec,
    /// Its rows, laid out in the popup's own coordinates.
    view: ViewState,
    /// The size its rows were last laid out in.
    size: (f64, f64),
    material: Option<Material>,
    dirty: bool,
    /// Opened from the keyboard or by a reader: the chosen row is lit from the start.
    keys: bool,
}

/// Where the popovers' reader ids start, clear of the view's, the band's and a list's. Each
/// popover opened takes the ids after the last one's: the reader refuses an id given back to
/// a node of another role, and the next popover's slider may sit where this one's button was.
const POPOVER_ROOT: u64 = 3_000_000;

/// What `commit` does about the popover, which needs the window: open one, or close it.
enum PopoverRequest {
    Open { owner: Key, keys: bool },
    Close,
}

/// A rectangle of the view in whole pixels, at least one across, to anchor a popup to.
fn anchor_of(r: crate::layout::Rect) -> [i32; 4] {
    [
        r[0].floor() as i32,
        r[1].floor() as i32,
        r[2].ceil().max(1.) as i32,
        r[3].ceil().max(1.) as i32,
    ]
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
        owner: Key,
        list: Box<ListSpec>,
        keys: bool,
    },
    Close,
}

/// What the window paints with in one appearance: the kit's tokens and type, Settings' panel
/// glass, the frame's measures and the window's background.
#[derive(Clone)]
pub struct WindowLook {
    pub tokens: Tokens,
    pub types: TypeScale,
    pub panel: PanelMaterial,
    pub frame: FrameStyle,
    pub background: [f64; 3],
    pub dark: bool,
}
impl WindowLook {
    pub fn load(e: &Exports, a: &Appearance) -> std::result::Result<Self, String> {
        let set = e.tokens(a)?;
        let bg = nk_platform::styles::colour(&set, "--nidara-bg")?.components;
        Ok(Self {
            tokens: Tokens::load(e, a)?,
            types: TypeScale::load(e, a)?,
            panel: PanelMaterial::load(e.glass.clone(), a.dark, a.reduce_transparency)?,
            frame: FrameStyle::load(e, a)?,
            background: [bg[0] as f64, bg[1] as f64, bg[2] as f64],
            dark: a.dark,
        })
    }
    /// What a frame declares to Hyalo: each pane's glass in its own step of the panel
    /// material, by its short side, and the frame's washes.
    pub fn glass(&self, frame: &ViewFrame) -> Option<Material> {
        let base = self.panel.at(0.).ok()?;
        let groups = frame
            .groups(base.tone, base.shadow)
            .into_iter()
            .map(|mut g| {
                let side = g
                    .shapes
                    .iter()
                    .map(|s| s.width.min(s.height))
                    .fold(f64::INFINITY, f64::min);
                if let Ok(m) = self.panel.at(side) {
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
    pub can_back: bool,
    pub can_forward: bool,
}

/// Bounded owner work. A stalled builder keeps the last committed view and logs once.
#[derive(Default)]
struct Convergence {
    warned: bool,
}
impl Convergence {
    fn run(&mut self, pass: impl FnMut(bool) -> Result<bool>) -> Result<()> {
        self.drive(pass, || {
            eprintln!("nk-view: component rebuild did not converge; keeping the last built view")
        })
    }
    fn drive(
        &mut self,
        mut pass: impl FnMut(bool) -> Result<bool>,
        mut warn: impl FnMut(),
    ) -> Result<()> {
        const LIMIT: usize = 8;
        for turn in 0..LIMIT {
            if !pass(turn + 1 < LIMIT)? {
                return Ok(());
            }
        }
        if !self.warned {
            warn();
            self.warned = true;
        }
        Ok(())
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

const READER_RETRY_DELAY: Duration = Duration::from_secs(2);

#[derive(Default)]
struct Reader {
    bridge: Option<Bridge>,
    revision: u64,
    retry_at: Option<Instant>,
}

impl Reader {
    fn failed(&mut self, now: Instant, error: String) {
        crate::diagnostics::warning(format!("AT-SPI publication unavailable: {error}"));
        self.bridge = None;
        self.retry_at = Some(now + READER_RETRY_DELAY);
    }

    fn check(&mut self, now: Instant) {
        if let Some(bridge) = &self.bridge
            && let Err(error) = bridge.check()
        {
            self.failed(now, error);
        }
    }
}

pub struct Window {
    modal_frame: Option<dialog::ModalFrame>,
    /// Each tab view's page on show at the last layout, by the view's key: a page about to be
    /// hidden has its picture taken for the overview (VIEW.md §30).
    tab_shown: std::collections::HashMap<Key, Key>,
    layout: Option<SidebarLayout>,
    page_fills_window: bool,
    suspended: bool,
    active: bool,
    focus_restore: Option<crate::state::FocusLease>,
    look: WindowLook,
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
    /// The last frames of the lifted content, the band and its blur: each layer is
    /// committed only when something on it changed, with only that damaged (#1262).
    lifted_raster: nk_render::RetainedFrame,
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
    lifted_layer: Option<LayerId>,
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
    last: ViewFrame,
    band_last: ViewFrame,
    size: (f64, f64),
    scale: f64,
    reduced: bool,
    controls: Option<ControlsLayout>,
    reader: Reader,
    /// Activations of a tick taken in `commit`, given to the app on the next turn.
    pending: Vec<Activated>,
    rebuilds: Vec<ReplyTarget>,
    convergence: Convergence,
    menu: crate::TransientGroup<Menu>,
    /// The tooltip of what the pointer rests on, or the keyboard reached (VIEW.md §27): when
    /// it may show, and the one showing, with the key of what it names.
    tip_timing: crate::TooltipTiming<Key>,
    tip: Option<(crate::Tooltip, Key)>,
    /// What the turn asked of the list, done in `commit`.
    menu_request: Option<MenuRequest>,
    /// The popover open (VIEW.md §28), with the key of the button it belongs to, and what the
    /// turn asked of it.
    popover: Option<(crate::Popover, Key)>,
    popover_request: Option<PopoverRequest>,
    /// The first reader id the next popover takes.
    popover_ids: nk_a11y::NodeId,
    /// The serial of the last press or key, which a list opened by it grabs with; None when
    /// a reader opened it.
    grab: Option<u32>,
    /// The last activation came from the keyboard or a reader, not the pointer.
    keys: bool,
    host: Vec<HostRequest>,
    paste_targets: std::collections::HashMap<u64, ReplyTarget>,
    #[cfg(feature = "ime-gates")]
    ime_gate: Option<Box<dyn crate::ime_gate::Observer>>,
}

fn row_of(list: &ListSpec, key: &Key) -> Option<usize> {
    list.items.iter().position(|item| &item.key == key)
}
impl crate::components::RequestSink for Window {
    fn request(&mut self, request: HostRequest) {
        match request {
            HostRequest::Rebuild { target } => self.rebuilds.push(target),
            HostRequest::OpenList { owner, list } => {
                self.menu_request = Some(if self.menu.as_ref().is_some_and(|m| m.owner == owner) {
                    MenuRequest::Close
                } else {
                    MenuRequest::Open {
                        owner,
                        list,
                        keys: self.keys,
                    }
                });
            }
            HostRequest::OpenPopover { owner } => {
                self.popover_request =
                    Some(if self.popover.as_ref().is_some_and(|(_, o)| o == &owner) {
                        PopoverRequest::Close
                    } else {
                        PopoverRequest::Open {
                            owner,
                            keys: self.keys,
                        }
                    });
            }
            HostRequest::Respond { owner, request } => {
                if let Some(a) = page!(self).respond(&owner, request) {
                    self.pending.push(a);
                }
                self.changed = true;
                self.paint_dirty = true;
            }
            HostRequest::Focus { owner } => {
                page!(self).request(&owner, false);
                self.changed = true;
                self.paint_dirty = true;
            }
            request => self.host.push(request),
        }
    }
}
impl Window {
    /// `name` is the window's for readers.
    pub fn new(
        look: WindowLook,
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
        Self {
            modal_frame: None,
            tab_shown: std::collections::HashMap::new(),
            layout: None,
            page_fills_window: false,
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
            lifted_raster: nk_render::RetainedFrame::default(),
            band_raster: nk_render::RetainedFrame::default(),
            blur_raster: nk_render::RetainedFrame::default(),
            sliding: false,
            laid_size: (0., 0.),
            chrome_layers_failed: false,
            blur_layer: None,
            band_layer: None,
            lifted_layer: None,
            band_dirty: false,
            paint_dirty: false,
            changed: false,
            band_pointer: None,
            last_press: None,
            last: ViewFrame::default(),
            band_last: ViewFrame::default(),
            size: (0., 0.),
            scale: 1.,
            reduced,
            controls: None,
            reader: Reader::default(),
            pending: vec![],
            rebuilds: vec![],
            convergence: Convergence::default(),
            menu: crate::TransientGroup::default(),
            tip_timing: crate::TooltipTiming::default(),
            tip: None,
            menu_request: None,
            popover: None,
            popover_request: None,
            popover_ids: POPOVER_ROOT,
            grab: None,
            keys: false,
            host: vec![],
            paste_targets: std::collections::HashMap::new(),
            #[cfg(feature = "ime-gates")]
            ime_gate: None,
        }
    }

    /// Give the window a sidebar, and back and forward, as Settings has (VIEW.md §13.2): the
    /// page's sidebar is drawn, the band holds its toggle and back and forward before the
    /// title, and Alt+Left and Right go back and forward. Without it a window has none of
    /// them: its band holds the page's title alone, past the window controls. Before the
    /// window is configured.
    pub fn with_sidebar(self, labels: SidebarLabels) -> Self {
        self.with_layout(SidebarLayout::new(labels))
    }

    /// Place the split layout in the window's content and let it supply the navigation band.
    pub fn with_layout(mut self, layout: SidebarLayout) -> Self {
        self.layout = Some(layout);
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
        let mut measured = ViewState::new(0);
        measured.layout(
            content,
            (f64::from(width), 0.),
            scale,
            self.look.tokens.with_types(&self.look.types),
            self.text.as_mut(),
            Instant::now(),
        );
        let (_, height) = measured.natural_size(self.text.as_mut());
        (height + self.look.frame.band + self.look.frame.content_gap).ceil() as u32
    }

    pub(crate) fn font_catalogue(&self) -> Option<Box<dyn nk_text::FontCatalogue>> {
        self.text.font_catalogue()
    }
    pub fn look(&self) -> &WindowLook {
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
    /// A new appearance from the portal.
    pub fn set_look(&mut self, look: WindowLook, reduced: bool) {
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
        if let Some(m) = self.menu.as_mut() {
            m.view.set_reduced_motion(reduced);
            m.size = (0., 0.);
            m.dirty = true;
        }
        if let Some((p, _)) = self.popover.as_mut() {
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
    /// The app's model changed: the page it shows now.
    pub fn show(&mut self, page: WindowContent) {
        self.page = Some(page);
        self.lay(Instant::now());
    }
    /// Closes the open popover at the next commit (`Gtk.Popover.popdown`): a choice made in
    /// it that ends its work, as a playlist chosen to add a song to (VIEW.md §28).
    pub fn dismiss_popover(&mut self) {
        if self.popover.is_some() {
            self.popover_request = Some(PopoverRequest::Close);
        }
    }
    /// External data invalidated a choice context. Close an open or queued list
    /// at the next commit, before accepting input against the replacement data.
    pub fn cancel_menu(&mut self) {
        self.menu_request = Some(MenuRequest::Close);
    }
    /// Focus the first enabled control in a newly presented section; false when it holds
    /// none (yet).
    pub fn focus_first_under(&mut self, key: impl Into<Key>) -> bool {
        let focused = page!(self).focus_first_under(&key.into());
        if focused {
            self.changed = true;
            self.paint_dirty = true;
        }
        focused
    }
    /// Scrolls the content to its top, as a new page opens.
    pub fn to_top(&mut self) {
        page!(self).scroll_region(&CONTENT.into(), ScrollBy::Pixels(-1e9));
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
    fn needs_rebuild(&mut self) -> bool {
        retain_rebuilds(page_ref!(self), &mut self.rebuilds)
    }
    pub fn sidebar_open(&self) -> bool {
        self.layout.as_ref().is_some_and(SidebarLayout::open)
    }

    /// Lays the page out in the frame at `now`, and the band over it.
    fn lay(&mut self, now: Instant) {
        if let (Some(modal), Some(page)) = (&self.modal_frame, &self.page) {
            let root = modal.content(page, &self.look, self.controls);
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
        let motion = &self.look.tokens.motion;
        let title = Node::text(
            "band/title/text",
            std::mem::take(&mut page.title),
            self.look.types.style(Type::Subtitle, Weight::Semibold),
        )
        .lines(1);
        let band = match &self.layout {
            Some(layout) => {
                let edge = layout.band_edge(f, now, motion);
                layout.title_band(f, self.size, self.controls, edge, &page, title)
            }
            None => f.title_band(self.size, self.controls, title),
        };
        if self.page_fills_window {
            page.content = page
                .content
                .height((self.size.1 - f.band - f.content_gap).max(0.));
        }
        let main = match &self.layout {
            Some(layout) => layout.content(f, self.size, now, motion, page.sidebar, page.content),
            None => f.page_view(0., page.content),
        };
        // The frame moves the sidebar's glass and the content's panes itself as the sidebar
        // slides or the window resizes. An ease of nk-view's own over each step would trail
        // behind the content's edge and start again every frame (VIEW.md §13.2). A change of
        // the model, a reveal opening, still slides what it moved.
        let framed = self.sliding || self.layout_animating(now) || self.size != self.laid_size;
        page!(self).set_slides(!framed);
        page!(self).set_double_click_ms(f.double_click_ms);
        self.laid_size = self.size;
        let opened = self.take_tab_pictures(&main);
        let f = &self.look.frame;
        page!(self).layout(
            &main,
            self.size,
            self.scale,
            self.look.tokens.with_types(&self.look.types),
            self.text.as_mut(),
            now,
        );
        // An overview just opened takes the focus to the card of the tab that was on show.
        if let Some(card) = opened {
            page!(self).focus_first_under(&card);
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
        if let Some(m) = self.menu.as_ref()
            && page!(self)
                .list(&m.owner)
                .is_none_or(|list| list.items != m.list.items)
        {
            self.menu_request = Some(MenuRequest::Close);
        }
    }

    /// Before a layout: the picture of each tab page the layout hides, as it was last drawn,
    /// for the overview's cards; the pictures of closed tabs dropped. The card to focus when
    /// an overview opens.
    fn take_tab_pictures(&mut self, main: &Node) -> Option<Key> {
        use crate::components::{TabGrid, thumbnail_id};
        use crate::{Kind, Part};
        // Every tab view in the page, by its strip, with its tabs; and an overview's card of
        // the tab on show.
        fn walk(n: &Node, views: &mut Vec<(Key, Vec<Key>)>, current: &mut Option<Key>) {
            let part = match &n.kind {
                Kind::Control(c) => c.part.as_deref(),
                Kind::Drawing(d) => Some(d.part.as_ref()),
                _ => None,
            };
            match part {
                Some(Part::TabStrip(s)) => {
                    if let Some(view) = n.key.0.strip_suffix("/tabs") {
                        views.push((view.into(), s.tabs.iter().map(|t| t.key.clone()).collect()));
                    }
                }
                Some(Part::TabGrid(TabGrid { cards, .. })) => {
                    if let Some(i) = cards.iter().position(|c| c.current) {
                        *current = Some(format!("{}/card/{i}", n.key.0).into());
                    }
                }
                _ => {}
            }
            n.each_child(&mut |c| walk(c, views, current));
        }
        let (mut views, mut current) = (vec![], None);
        walk(main, &mut views, &mut current);
        let decks = main.decks();
        let mut opened = None;
        let mut keep = std::collections::HashSet::new();
        for (view, tabs) in &views {
            keep.extend(tabs.iter().map(|t| thumbnail_id(view, t)));
            let deck: Key = format!("{}/pages", view.0).into();
            let Some(shown) = decks.decks.get(&deck).map(|d| d.visible.clone()) else {
                continue;
            };
            let overview = crate::TabView::overview_key(view);
            let before = self.tab_shown.insert(view.clone(), shown.clone());
            if shown == overview && before.as_ref() != Some(&overview) {
                opened.clone_from(&current);
            }
            if let Some(before) = before
                && before != shown
                && tabs.contains(&before)
            {
                self.take_tab_picture(&thumbnail_id(view, &before), &deck);
            }
        }
        self.tab_shown
            .retain(|v, _| views.iter().any(|(view, _)| view == v));
        self.glyphs
            .retain_thumbnails(|id| !id.starts_with("nk:tab/") || keep.contains(id));
        opened
    }

    /// The top of what `deck` shows now, at a card's picture size, under `id`.
    fn take_tab_picture(&mut self, id: &str, deck: &Key) {
        let Some(r) = page!(self).rect(deck).filter(|r| r[2] >= 1. && r[3] >= 1.) else {
            return;
        };
        let t = &self.look.tokens.tabs;
        let w = (t.card_width * self.scale).round().clamp(1., 4096.) as u16;
        // Pixels per logical pixel: the page's width fills the picture's.
        let k = f64::from(w) / r[2];
        let h = (t.card_width * t.thumbnail_ratio * self.scale)
            .round()
            .clamp(1., 4096.) as u16;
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
            crate::diagnostics::warning(format!("tab picture {id}: {e}"));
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
            Err(e) => crate::diagnostics::warning(format!("tab picture {id}: {e}")),
        }
    }

    fn layout_animating(&self, now: Instant) -> bool {
        self.layout
            .as_ref()
            .is_some_and(|layout| layout.animating(now, &self.look.tokens.motion))
    }

    fn set_layout_visibility(&mut self, toggle: bool) {
        let Some(layout) = &mut self.layout else {
            return;
        };
        let now = Instant::now();
        if toggle {
            layout.toggle(now, &self.look.tokens.motion, self.reduced);
        } else {
            layout.dismiss(now, &self.look.tokens.motion, self.reduced);
        }
        self.sliding = true;
        self.lay(now);
    }

    /// The frame's own actions are the window's; the rest go to the app. A selection in a
    /// sidebar open over the page closes it.
    fn route(&mut self, a: Activated, out: &mut Vec<Activated>) {
        if self
            .layout
            .as_ref()
            .is_some_and(|layout| layout.is_toggle(&a))
        {
            return self.set_layout_visibility(true);
        }
        let requests = page!(self).take_host_requests();
        let hosted = requests.iter().any(|r| match r {
            HostRequest::OpenList { owner, .. } | HostRequest::OpenPopover { owner } => {
                owner == &a.key
            }
            _ => false,
        });
        for request in requests {
            crate::components::RequestSink::request(self, request);
        }
        if hosted {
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
        if !self.pending.is_empty() || !self.rebuilds.is_empty() {
            return 0;
        }
        let sliding = self.layout_animating(Instant::now());
        let menu = self.menu.as_ref().is_some_and(|m| m.view.animating())
            || self.popover.as_ref().is_some_and(|(p, _)| p.animating());
        if page_ref!(self).animating() || band_ref!(self).animating() || sliding || menu {
            16
        } else {
            // Awake when a tooltip falls due.
            let tip = self
                .tip_timing
                .wait(Instant::now(), &self.look.tokens.tooltip)
                .map_or(100, |d| d.as_millis().clamp(1, 100) as u32);
            tip.min(100)
        }
    }

    /// A turn without an event: the reader's requests, the slide's next step, the fades.
    pub fn idle(&mut self) -> Result<Vec<Activated>> {
        if self.suspended {
            return Ok(vec![]);
        }
        let mut out = self.take_actions();
        let now = Instant::now();
        self.reader.check(now);
        while let Some((revision, request)) = self
            .reader
            .bridge
            .as_ref()
            .and_then(|bridge| bridge.requests.try_recv().ok())
        {
            if revision != self.reader.revision {
                continue;
            }
            let request = if let Some(modal) = &self.modal_frame {
                let Some(request) = modal.request(request) else {
                    continue;
                };
                request
            } else {
                request
            };
            // The popover's own nodes are its own.
            if let Some((p, _)) = self.popover.as_mut()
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
                let keys = page!(self).semantic_keys();
                if let Some(key) = keys.get(id) {
                    let ask = match request {
                        Request::SetText(_, text) => ComponentRequest::SetText(text),
                        Request::SetSelection(_, range) => ComponentRequest::SetSelection(range),
                        _ => unreachable!(),
                    };
                    if let Some(a) = page!(self).respond(key, ask) {
                        self.route(a, &mut out);
                    }
                    self.changed = true;
                    self.paint_dirty = true;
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
            if let Some((owner, choice)) = page!(self).option_value(id) {
                // The component owns the option's value and decides whether it can be set.
                match (activate, self.menu.as_mut()) {
                    (true, _) => self.select_value(&owner, Some(choice), &mut out),
                    (false, Some(m)) if m.owner == owner => {
                        if let Some(item) = m.list.items.iter().find(|item| item.value == choice) {
                            m.view.request(&item.key, false);
                            m.dirty = true;
                        }
                    }
                    _ => {}
                }
                self.changed = true;
                continue;
            }
            // The host knows which view's control the id names.
            let activated = if self.views.knows(id) == Some(self.band_view) {
                if !activate {
                    page!(self).blur();
                }
                self.views.request(id, activate).and_then(|(_, a)| a)
            } else {
                if !activate && value.is_none() {
                    band!(self).blur();
                    self.band_dirty = true;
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
        if let Some(m) = self.menu.as_mut()
            && m.view.animating()
        {
            // The list's scroll bar fading.
            m.view.tick(
                self.look.tokens.with_types(&self.look.types),
                self.text.as_mut(),
                Instant::now(),
            );
            m.dirty = true;
        }
        if let Some((p, _)) = self.popover.as_mut() {
            // A press fading, a scroll bar, a switch sliding in the popover.
            for a in p.tick(&self.look, self.text.as_mut()) {
                self.route(a, &mut out);
            }
        }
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
        if self.menu.as_ref().is_some() || self.popover.is_some() {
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
        if matches!(
            event,
            Event::Button { pressed: true, .. } | Event::Key(_) | Event::Scroll(_)
        ) {
            self.tip_timing.press();
        }
        if let Event::PopupOverlay { id, event } = &event
            && let Some((tip, _)) = self.tip.as_mut()
            && tip.id() == *id
        {
            if !tip.event(event.clone()) {
                self.tip = None;
                self.tip_timing.hidden(now, &self.look.tokens.tooltip);
            }
            return Ok((true, out));
        }
        if let Some((p, _)) = self.popover.as_mut() {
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
        if let Some(m) = self.menu.as_ref() {
            match event {
                Event::PopupOverlay { id, event } if id == m.id => {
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
        let history = match &event {
            Event::Key(key) if self.layout.is_some() => SidebarLayout::history_key(key),
            _ => None,
        };
        if let Event::Key(key) = &event
            && history.is_none()
        {
            let (handled, activated) = page!(self).key_event(key);
            if handled {
                if let Some(a) = activated {
                    self.route(a, &mut out);
                }
                self.changed = true;
                self.paint_dirty = true;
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
            Event::Layer { id, event } if Some(id) == self.lifted_layer => {
                self.lifted_event(event, &mut out);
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
                pressed, modifiers, ..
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
                        band!(self).blur();
                        self.band_dirty = true;
                    }
                    self.changed = true;
                    if let Some(a) = activated {
                        self.route(a, &mut out);
                    }
                    self.paint_dirty = true;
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
            // Escape closes a sidebar open over the page.
            Event::Key(key)
                if key.sym == 0xff1b
                    && self
                        .layout
                        .as_ref()
                        .is_some_and(SidebarLayout::over_content) =>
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
                if let Some(a) = page!(self).ime(&batch) {
                    self.route(a, &mut out);
                }
                self.changed = true;
                self.paint_dirty = true;
                true
            }
            Event::PasteReply { request, text } => {
                if let Some(target) = self.paste_targets.remove(&request)
                    && let Some(text) = text
                {
                    if let Some(a) = page!(self).reply(&target, ComponentRequest::Paste(text)) {
                        self.route(a, &mut out);
                    }
                    self.changed = true;
                    self.paint_dirty = true;
                }
                true
            }
            Event::Focus(false) => {
                page!(self).blur();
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
        let mut convergence = std::mem::take(&mut self.convergence);
        let result = convergence.run(|again| {
            self.commit_once(window)?;
            if !self.needs_rebuild() {
                return Ok(false);
            }
            if again {
                let page = rebuild(self);
                self.show(page);
            } else {
                // No busy idle loop after the bounded fallback. A future model/input turn
                // may ask again, but this malformed build keeps its committed data.
                self.rebuilds.clear();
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
            page!(self).restore_focus(&lease);
            self.changed = true;
            self.paint_dirty = true;
        }
        for request in page!(self).take_host_requests() {
            crate::components::RequestSink::request(self, request);
        }
        for request in std::mem::take(&mut self.host) {
            match request {
                HostRequest::Copy { text } => window.copy(text),
                HostRequest::Paste { target } => match window.request_paste() {
                    Ok(id) => {
                        self.paste_targets.insert(id, target);
                    }
                    Err(e) => eprintln!("clipboard request failed: {e}"),
                },
                HostRequest::TextInput { input } => window.set_text_input(input),
                _ => unreachable!("host request already routed"),
            }
        }
        // First the tooltip: a press that opens a list has quieted it, and the list's popup
        // opens only when no other is open.
        self.sync_tooltip(window);
        match self.menu_request.take() {
            Some(MenuRequest::Open { owner, list, keys }) => {
                if let Err(error) = self.open_menu(owner.clone(), *list, keys, window) {
                    crate::diagnostics::warning(format!("open menu {}: {error}", owner.0));
                }
            }
            Some(MenuRequest::Close) => self.close_menu(window),
            None => {}
        }
        if let Err(error) = self.sync_menu(window) {
            if let Some(menu) = self.menu.as_ref() {
                crate::diagnostics::warning(format!("paint menu {}: {error}", menu.owner.0));
            }
            self.close_menu(window);
        }
        match self.popover_request.take() {
            Some(PopoverRequest::Open { owner, keys }) => {
                if let Err(error) = self.open_popover(owner.clone(), keys, window) {
                    crate::diagnostics::warning(format!("open popover {}: {error}", owner.0));
                }
            }
            Some(PopoverRequest::Close) => self.close_popover(window),
            None => {}
        }
        if let Err(error) = self.sync_popover(window) {
            if let Some((_, owner)) = self.popover.as_ref() {
                crate::diagnostics::warning(format!("paint popover {}: {error}", owner.0));
            }
            self.close_popover(window);
        }
        let input = if self.menu.as_ref().is_none() && self.popover.is_none() {
            page!(self).text_input()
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
        crate::components::RequestSink::request(self, HostRequest::TextInput { input });
        for request in std::mem::take(&mut self.host) {
            if let HostRequest::TextInput { input } = request {
                window.set_text_input(input);
            }
        }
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
            for request in page!(self).take_host_requests() {
                crate::components::RequestSink::request(self, request);
            }
            self.publish(window);
            self.paint_dirty = true;
        } else if self.reader.retry_at.is_some_and(|at| Instant::now() >= at) {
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
        for raster in [
            &mut self.lifted_raster,
            &mut self.band_raster,
            &mut self.blur_raster,
        ] {
            raster.reset();
        }
        window.set_layer_input_region(blur, Some(&[]))?;
        // The band's view on a layer of its own: the host gives it the layer's pointer, and
        // the window's own surface no longer routes any to it.
        let band_rect = [0., 0., self.size.0.max(1.), self.look.frame.band.max(1.)];
        self.views.lift(window, self.band_view, band_rect, None)?;
        self.band_layer = self.views.lift_of(self.band_view).map(|(layer, _)| layer);
        if let Some(layout) = &self.layout {
            self.lifted_layer = Some(window.create_layer((1, 1))?);
            page!(self).lift(Some(layout.pane()));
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
        for id in [self.lifted_layer.take(), self.blur_layer.take()]
            .into_iter()
            .flatten()
        {
            if let Err(error) = window.destroy_layer(id) {
                crate::diagnostics::warning(format!("retire chrome layer: {error}"));
            }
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
        // The popover's nodes, a child of the window as its rows are.
        if let Some(popover) = self.popover.as_mut().and_then(|(p, _)| p.semantics(window)) {
            let root = popover.root;
            tree.nodes.extend(popover.nodes);
            if let Some(r) = tree.nodes.get_mut(&tree.root) {
                r.children.push(root);
            }
        }
        tree
    }
    fn publish(&mut self, window: &Surface) {
        let now = Instant::now();
        if self.suspended || self.reader.retry_at.is_some_and(|at| now < at) {
            return;
        }
        self.reader.retry_at = None;
        self.reader.revision += 1;
        let mut tree = self.semantic_tree(window);
        if let Some(modal) = &self.modal_frame {
            match modal.publish(tree, self.active) {
                Ok(snapshot) => tree = snapshot,
                Err(error) => {
                    crate::diagnostics::warning(format!(
                        "AT-SPI modal snapshot discarded: {error}"
                    ));
                    if self.reader.bridge.is_none() {
                        self.reader.retry_at = Some(now + READER_RETRY_DELAY);
                    }
                    return;
                }
            }
        }
        match &self.reader.bridge {
            Some(bridge) => {
                if let Err(error) = bridge.update(self.reader.revision, tree) {
                    self.reader.failed(now, error);
                }
            }
            None => {
                self.reader.bridge =
                    Some(Bridge::new_with_registry_watch(self.reader.revision, tree));
            }
        }
    }

    /// The window's glass and washes, with the lifted content presented on its own layer.
    /// A hidden projection leaves its layer empty and out of the pointer's way.
    fn take_frame(&mut self, window: &mut Surface) -> Result<()> {
        if self.band_layer.is_none() {
            return Ok(());
        }
        self.last = page!(self).frame(&self.look.tokens, Instant::now());
        let Some(side) = self.lifted_layer else {
            return Ok(());
        };
        let lifted = page!(self).lift_out(&mut self.last);
        let (Some(r), Some(f)) = (page!(self).lifted_rect(), lifted) else {
            window.set_layer_material(side, None)?;
            window.set_layer_input_region(side, Some(&[]))?;
            window.set_layer_size(side, (1, 1))?;
            let raster = &mut self.lifted_raster;
            let painted = window.repaint_layer(side, |frame| {
                raster.repaint_at(
                    (frame.pixel_width, frame.pixel_height),
                    frame.scale,
                    (0., 0.),
                    |_| Ok(()),
                )
            })?;
            self.paint_dirty |= !painted;
            return Ok(());
        };
        let size = (r[2].max(1.) as u32, r[3].max(1.) as u32);
        window.set_position(side, r[0], r[1])?;
        window.set_layer_size(side, size)?;
        window.set_layer_input_region(side, None)?;
        window.set_layer_material(side, self.look.glass(&f).as_ref())?;
        let (state, tokens, glyphs) = (page_ref!(self), &self.look.tokens, &mut self.glyphs);
        let raster = &mut self.lifted_raster;
        let painted = window.repaint_layer(side, |frame| {
            raster.repaint_at(
                (frame.pixel_width, frame.pixel_height),
                frame.scale,
                (r[0], r[1]),
                |c| {
                    state.paint_with_glyphs(
                        c,
                        tokens.with_types(&self.look.types),
                        glyphs,
                        None,
                        true,
                    )
                },
            )
        })?;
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
        let room = self.layout.as_ref().map_or(0., |layout| {
            layout.page_room(f, now, &self.look.tokens.motion)
        });
        let r = f.header_rect(self.size, room);
        let size = (r[2].ceil() as u32, r[3].ceil() as u32);
        window.set_position(blur, r[0], r[1])?;
        window.set_layer_size(blur, size)?;
        window.set_layer_blur(
            blur,
            f.blur,
            &f.graded(size.0 as f64, size.1 as f64, window.scale()),
        )?;
        let (top, bottom) = f.fade();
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
        owner: Key,
        list: ListSpec,
        keys: bool,
        window: &mut Surface,
    ) -> Result<()> {
        let Some(list) = page!(self).resolve_list(&owner, &list) else {
            return Ok(());
        };
        let Some(r) = page!(self).rect(&owner) else {
            return Ok(());
        };
        if list.items.is_empty() {
            return Ok(());
        }
        let row = list
            .items
            .get(list.selected)
            .ok_or("selected row is missing")?
            .key
            .clone();
        self.close_menu(window);
        let mut view = ViewState::new(MENU_ROOT);
        view.set_reduced_motion(self.reduced);
        // As wide as the owner and its widest row (a menu button is narrower than its
        // rows), as tall as its rows, never past the window.
        let (width, height) = crate::popup_menu::measure(
            &mut view,
            &list,
            r[2],
            (f64::INFINITY, self.size.1),
            self.scale,
            self.look.tokens.with_types(&self.look.types),
            self.text.as_mut(),
        );
        let id = window.open_menu_popup(MenuPopupPlacement {
            placement: PopupPlacement {
                anchor: [
                    r[0].floor() as i32,
                    r[1].floor() as i32,
                    r[2].ceil().max(1.) as i32,
                    r[3].ceil().max(1.) as i32,
                ],
                size: (width.ceil() as u32, height.ceil() as u32),
            },
            workarea: None,
            side: PopupSide::Below,
            parent: None,
            grab_serial: self.grab,
        })?;
        view.request(&row, false);
        if !keys {
            view.hide_ring();
        }
        page!(self).set_expanded(Some(owner.clone()));
        self.menu.replace(Menu {
            id,
            owner,
            list,
            view,
            size: (0., 0.),
            material: None,
            dirty: true,
            keys,
        });
        self.changed = true;
        Ok(())
    }

    /// Closes the list, the focus back on its owner, its ring shown when the list was
    /// worked from the keyboard.
    /// Opens, moves, paints or closes the tooltip for what the pointer rests on now
    /// (VIEW.md §27). None while a list is open, the window is not active, or a press, a key
    /// or a scroll quieted it.
    fn sync_tooltip(&mut self, window: &mut Surface) {
        let now = Instant::now();
        let style = self.look.tokens.tooltip;
        let target = page!(self).tooltip().filter(|_| {
            self.active && self.menu.as_ref().is_none() && self.popover.is_none() && !self.suspended
        });
        self.tip_timing.over(target.as_ref().map(|t| &t.key), now);
        let due = self.tip_timing.due(now, &style).cloned();
        let anchor = |r: crate::layout::Rect| {
            [
                r[0].floor() as i32,
                r[1].floor() as i32,
                r[2].ceil().max(1.) as i32,
                r[3].ceil().max(1.) as i32,
            ]
        };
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
            tip.close(window);
            self.tip_timing.hidden(now, &style);
        }
        let Some(crate::TooltipAt {
            key,
            text,
            rect,
            pointing,
        }) = target
        else {
            return;
        };
        if self.tip.is_none() && due.as_ref() == Some(&key) {
            match crate::Tooltip::open(
                window,
                &self.look,
                self.text.as_mut(),
                &text,
                anchor(rect),
                PopupSide::Below,
                pointing,
            ) {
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
                .follow(window, anchor(rect), PopupSide::Below)
                .and_then(|()| tip.sync(window, &self.look));
            if let Err(error) = result {
                crate::diagnostics::warning(format!("paint tooltip: {error}"));
                if let Some((tip, _)) = self.tip.take() {
                    tip.close(window);
                }
                self.tip_timing.press();
            }
        }
    }

    /// The popover of the button `owner`, opened pointing at it, its content the button's
    /// now; any list or popover open closes first.
    fn open_popover(&mut self, owner: Key, keys: bool, window: &mut Surface) -> Result<()> {
        let (Some((name, content)), Some(r)) =
            (page!(self).popover(&owner), page!(self).rect(&owner))
        else {
            return Ok(());
        };
        self.close_menu(window);
        self.close_popover(window);
        let popover = crate::Popover::open(
            window,
            name,
            content,
            crate::PopoverPlacement {
                anchor: anchor_of(r),
                side: PopupSide::Below,
                grab: self.grab,
                pointer: true,
                align_end: false,
                widest: None,
                room: None,
            },
            keys,
            self.popover_ids,
            &self.look,
            self.text.as_mut(),
        )?;
        page!(self).set_expanded(Some(owner.clone()));
        self.popover = Some((popover, owner));
        self.changed = true;
        Ok(())
    }

    /// Closes the popover, the focus back on its button, its ring shown when the popover was
    /// worked from the keyboard.
    fn close_popover(&mut self, window: &mut Surface) {
        let Some((popover, owner)) = self.popover.take() else {
            return;
        };
        self.popover_ids = popover.next_id();
        popover.close(window);
        page!(self).set_expanded(None);
        page!(self).request(&owner, false);
        if !self.keys {
            page!(self).hide_ring();
        }
        self.changed = true;
    }

    /// The popover given what its button holds now, kept pointing at it, and painted when
    /// anything of it changed. Its button gone or disabled, it closes.
    fn sync_popover(&mut self, window: &mut Surface) -> Result<()> {
        let Some(owner) = self.popover.as_ref().map(|(_, o)| o.clone()) else {
            return Ok(());
        };
        let (Some((_, content)), Some(r)) = (page!(self).popover(&owner), page!(self).rect(&owner))
        else {
            self.close_popover(window);
            return Ok(());
        };
        let Some((popover, _)) = self.popover.as_mut() else {
            return Ok(());
        };
        popover.set_content(window, content, &self.look, self.text.as_mut())?;
        popover.follow(window, anchor_of(r), PopupSide::Below)?;
        if popover.sync(window, &self.look, self.text.as_mut(), &mut self.glyphs)? {
            self.changed = true;
        }
        Ok(())
    }

    fn close_menu(&mut self, window: &mut Surface) {
        let Some(m) = self.menu.take() else {
            return;
        };
        window.close_menu_popup(m.id);
        page!(self).set_expanded(None);
        page!(self).request(&m.owner, false);
        if !self.keys {
            page!(self).hide_ring();
        }
        self.changed = true;
    }

    /// Option `n` of the owner `owner` was chosen: the app hears it when it is another
    /// option, and the list closes.
    fn select(&mut self, owner: &Key, n: usize, out: &mut Vec<Activated>) {
        let value = page!(self)
            .list(owner)
            .and_then(|list| list.items.get(n).map(|item| item.value.clone()));
        self.select_value(owner, value, out);
    }

    fn select_value(&mut self, owner: &Key, value: Option<crate::Value>, out: &mut Vec<Activated>) {
        if let Some(value) = value
            && let Some(a) = page!(self).respond(owner, ComponentRequest::Set(value))
        {
            out.push(a);
        }
        if self.menu.as_ref().is_some_and(|m| &m.owner == owner) {
            self.menu_request = Some(MenuRequest::Close);
        }
        self.changed = true;
    }

    /// The list's popup: configured, done, a key or the pointer.
    fn menu_event(&mut self, event: PopupEvent, out: &mut Vec<Activated>) {
        let Some(m) = self.menu.as_mut() else {
            return;
        };
        match event {
            PopupEvent::Configure => m.dirty = true,
            PopupEvent::Key(key) => {
                self.keys = true;
                self.menu_key(key.sym, out);
            }
            PopupEvent::Input(LayerEvent::Motion(x, y)) => {
                m.dirty |= m.view.pointer_motion(x, y);
            }
            PopupEvent::Input(LayerEvent::Leave) => m.dirty |= m.view.pointer_leave(),
            PopupEvent::Input(LayerEvent::Button { pressed, .. }) => {
                self.keys = false;
                let a = m.view.button(pressed, Instant::now());
                m.dirty = true;
                if let Some(n) = a.and_then(|a| row_of(&m.list, &a.key)) {
                    let owner = m.owner.clone();
                    self.select(&owner, n, out);
                }
            }
            PopupEvent::Input(LayerEvent::Scroll(amount)) => {
                m.dirty |= m.view.scroll(amount.into());
            }
            _ => {}
        }
    }

    /// A key while the list is open: the arrows, Home and End move along it, Enter and Space
    /// choose, Escape closes; Tab closes it and moves on.
    fn menu_key(&mut self, sym: u32, out: &mut Vec<Activated>) {
        let Some(m) = self.menu.as_mut() else {
            return;
        };
        let n = m.list.items.len();
        let at = m
            .view
            .focus()
            .and_then(|key| row_of(&m.list, key))
            .unwrap_or(m.list.selected)
            .min(n.saturating_sub(1));
        if let Some(to) = crate::popup_menu::step(sym, at, n) {
            // The keyboard takes over from the pointer: only its row is lit.
            m.view.pointer_leave();
            m.view.request(&m.list.items[to].key, false);
            m.dirty = true;
            self.changed = true;
            return;
        }
        match sym {
            0xff0d | 0xff8d | 0x20 => {
                let owner = m.owner.clone();
                self.select(&owner, at, out);
            }
            0xff1b => self.menu_request = Some(MenuRequest::Close),
            0xff09 | 0xfe20 => {
                self.menu_request = Some(MenuRequest::Close);
                if let Some(a) = page!(self).key(if sym == 0xff09 {
                    KeyInput::Tab
                } else {
                    KeyInput::ShiftTab
                }) {
                    self.route(a, out);
                }
            }
            _ => {}
        }
    }

    /// The list's popup painted when anything of it changed: its rows laid out in its size,
    /// on Settings' panel glass by its short side, its border drawn, and without the
    /// compositor's glass (D5) its own opaque ground.
    fn sync_menu(&mut self, window: &mut Surface) -> Result<()> {
        let Some(m) = self.menu.as_mut() else {
            return Ok(());
        };
        let Some([_, _, w, h]) = window.popup_overlay_geometry(m.id) else {
            return Ok(());
        };
        let size = (f64::from(w.max(1)), f64::from(h.max(1)));
        let style = page!(self).list(&m.owner).unwrap_or_else(|| m.list.clone());
        if size != m.size {
            m.size = size;
            let node = m.list.node.clone();
            let edge = style.edge;
            m.view.layout_in(
                &node,
                [
                    edge,
                    edge,
                    (size.0 - 2. * edge).max(0.),
                    (size.1 - 2. * edge).max(0.),
                ],
                self.scale,
                self.look.tokens.with_types(&self.look.types),
                self.text.as_mut(),
                Instant::now(),
            );
            if let Some(f) = m.view.focus().cloned() {
                // The chosen row in view, as the list opens.
                m.view.request(&f, false);
                if !m.keys {
                    m.view.hide_ring();
                }
            }
            m.material = self.look.panel.at(size.0.min(size.1)).ok().map(|mut g| {
                g.shapes = vec![Pane {
                    x: 0.,
                    y: 0.,
                    width: size.0,
                    height: size.1,
                    radius: style.radius,
                    exponent: 2.,
                    pointer: None,
                }];
                g
            });
            m.dirty = true;
            self.changed = true;
        }
        if !m.dirty {
            return Ok(());
        }
        let Some(frame) = window.popup_overlay_frame(m.id)? else {
            return Ok(());
        };
        let mut c = nk_render::Canvas::new(frame.pixel_width, frame.pixel_height, frame.scale);
        let whole = nk_text::Rect {
            x: 0.,
            y: 0.,
            width: frame.width as f32,
            height: frame.height as f32,
        };
        if !frame.material || m.material.is_none() {
            let mut ground = style.background;
            ground.components[3] = 1.;
            c.rounded_rect(whole, style.radius, ground);
        }
        let glyphs = &mut self.glyphs;
        m.view.paint(
            &mut c,
            self.look.tokens.with_types(&self.look.types),
            &mut |n, s| glyphs.get(n, s),
            None,
        )?;
        c.rounded_ring(whole, style.radius, style.border, style.border_color);
        let bytes = c.finish();
        if window.stage_popup_overlay(m.id, frame, &bytes, m.material.as_ref())? {
            m.dirty = false;
        }
        Ok(())
    }

    /// The open list's options where a reader finds them: at their rows in the popup, in
    /// window coordinates, the row the keyboard is on focused in place of the owner.
    fn place_options(&self, tree: &mut nk_a11y::Tree, window: &Surface) {
        let Some(m) = self.menu.as_ref() else {
            return;
        };
        let Some((ox, oy)) = window.menu_popup_origin(m.id) else {
            return;
        };
        let focus = m.view.focus().and_then(|key| row_of(&m.list, key));
        let viewport = m.view.rect(&m.list.scroll);
        for n in 0..m.list.items.len() {
            let (Some(id), Some(r)) = (
                page_ref!(self).semantic_value_id(&m.owner, &m.list.items[n].value),
                m.view.rect(&m.list.items[n].key),
            ) else {
                continue;
            };
            let Some(o) = tree.nodes.get_mut(&id) else {
                continue;
            };
            o.bounds = nk_a11y::Bounds {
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
            && let Some(combo) = page_ref!(self)
                .semantic_keys()
                .into_iter()
                .find(|(_, k)| k == &m.owner)
                .and_then(|(id, _)| tree.nodes.get_mut(&id))
        {
            combo.states.focused = false;
        }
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

    /// The pointer over lifted content, passed to the view in window coordinates.
    fn lifted_event(&mut self, event: LayerEvent, out: &mut Vec<Activated>) {
        let Some(r) = page!(self).lifted_rect() else {
            return;
        };
        match event {
            LayerEvent::Motion(x, y) => {
                self.paint_dirty |= page!(self).pointer_motion(x + r[0], y + r[1]);
            }
            LayerEvent::Leave => self.paint_dirty |= page!(self).pointer_leave(),
            LayerEvent::Button { pressed, .. } => {
                if let Some(a) = page!(self).button(pressed, Instant::now()) {
                    self.route(a, out);
                }
                self.paint_dirty = true;
            }
            LayerEvent::Scroll(amount) => self.paint_dirty |= page!(self).scroll(amount.into()),
            _ => {}
        }
    }

    /// The window's own surface: the page (the sidebar is on its layer), or, without a
    /// compositor's glass and layers (D5), all of it on an opaque base of our own.
    pub fn paint(&mut self, frame: Frame) -> Result<nk_wayland::Painted> {
        // The sidebar and band paint on their own layers. The root has only
        // the page, clipped to its viewport, and transparent pixels to its left.
        let left = if frame.material
            && self.has_band()
            && self.lifted_layer.is_some()
            && self.band_layer.is_some()
            && page!(self).lifted_rect().is_some()
            && self.size == (f64::from(frame.width), f64::from(frame.height))
            && self.scale == frame.scale
        {
            page!(self)
                .rect(&CONTENT.into())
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
                    let opaque = FrameStyle {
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
