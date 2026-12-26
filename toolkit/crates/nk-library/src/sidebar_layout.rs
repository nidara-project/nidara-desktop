// SPDX-License-Identifier: LGPL-3.0-or-later
//! Optional application split layout, including the sidebar, its navigation and its motion.
use nk_view::making::Make;
use nk_view::{
    Activated, Align, Corner, Ink, Justify, Key, LayoutTime, Motion, Node, Role, ViewState, Window,
    WindowChromeStyle, WindowContent, WindowLayout,
};
use nk_wayland::ControlsLayout;
use std::time::Instant;

const PANE: &str = "frame/side";

/// The names, for readers and in the app's language, of the sidebar's toggle and of back
/// and forward.
#[derive(Clone, Debug, Default)]
pub struct SidebarLabels {
    pub show_sidebar: String,
    pub hide_sidebar: String,
    pub back: String,
    pub forward: String,
}
impl SidebarLabels {
    /// The desktop's own names for them, in the session's language: an app writes its own only
    /// when its sidebar is something else (an installer's steps).
    pub fn system() -> Self {
        let text = crate::system_words();
        let toggle = text("settings.window.sidebar-toggle", "Show or hide the sidebar");
        Self {
            show_sidebar: toggle.clone(),
            hide_sidebar: toggle,
            back: text("settings.nav.back", "Back"),
            forward: text("settings.nav.forward", "Forward"),
        }
    }
}

/// A floating sidebar, its toggle and the navigation actions for the content it accompanies.
///
/// The page is one layer the size of the window, with the sidebar over it: it keeps the
/// sidebar's room clear, and what draws past that (a row of pictures scrolled across, a
/// shadow, a ring) goes on under the glass. `split` gives the two a room each instead.
#[derive(Clone, Debug)]
pub struct SidebarLayout {
    labels: SidebarLabels,
    state: Sidebar,
    navigation: bool,
    history_buttons: bool,
    split: bool,
}

impl SidebarLayout {
    /// The band's actions, as `Activated::action` names them: the sidebar's toggle, and the
    /// content's history.
    pub const SIDEBAR: &str = "frame:sidebar";
    pub const BACK: &str = "frame:back";
    pub const FORWARD: &str = "frame:forward";

    pub fn new(labels: SidebarLabels) -> Self {
        Self {
            labels,
            state: Sidebar::default(),
            navigation: true,
            history_buttons: true,
            split: false,
        }
    }

    /// The page and the sidebar side by side, each in its own room: the page is cut where the
    /// sidebar's ends and nothing passes under it. For panes that are read apart, as a list
    /// and its detail are.
    pub fn split(mut self) -> Self {
        self.split = true;
        self
    }

    /// Keep the sidebar toggle but omit the history pair when the page owns navigation.
    pub fn without_history_buttons(mut self) -> Self {
        self.history_buttons = false;
        self
    }

    /// The least width its page needs beside the open sidebar (`Adw.NavigationSplitView`'s
    /// breakpoint). In a narrower window the sidebar opens over the page. A page of settings'
    /// width unless given.
    pub fn page_width(mut self, px: f64) -> Self {
        self.state.page = Some(px);
        self
    }

    fn shown(&self, time: LayoutTime<'_>) -> f64 {
        if self.navigation {
            self.state.shown(time.now, time.motion)
        } else {
            0.
        }
    }
}

/// A window with the sidebar layout (VIEW.md §13.2): the page's sidebar is drawn, the band holds
/// its toggle and back and forward before the title, and Alt+Left and Right go back and forward.
/// Without it a window has none of them: its band holds the page's title alone.
pub trait SidebarWindow {
    /// Before the window is configured.
    fn with_sidebar(self, labels: SidebarLabels) -> Self;
    /// The sidebar's names in another language, when the app changes it while open.
    fn set_sidebar_labels(&mut self, labels: SidebarLabels);
}
impl SidebarWindow for Window {
    fn with_sidebar(self, labels: SidebarLabels) -> Self {
        self.with_layout(SidebarLayout::new(labels))
    }
    fn set_sidebar_labels(&mut self, labels: SidebarLabels) {
        self.edit_layout(|layout: &mut SidebarLayout| layout.labels = labels);
    }
}

impl WindowLayout for SidebarLayout {
    fn content(
        &self,
        frame: &WindowChromeStyle,
        size: (f64, f64),
        time: LayoutTime<'_>,
        page: WindowContent,
        bar: Option<Node>,
    ) -> Node {
        let shown = self.shown(time);
        let room = frame.room(shown, self.state.narrow());
        let main = if self.split {
            frame.split_page_view(room, page.content, bar)
        } else {
            frame.page_view(room, page.content, bar)
        };
        beside_sidebar(frame, size, shown, page.sidebar, main)
    }
    fn title_band(
        &self,
        frame: &WindowChromeStyle,
        size: (f64, f64),
        controls: Option<ControlsLayout>,
        time: LayoutTime<'_>,
        page: &WindowContent,
        title: Node,
    ) -> Node {
        band_with_history(
            frame,
            self.history_buttons,
            size,
            frame.slid(self.shown(time)),
            controls,
            HeaderBar {
                title,
                navigation: self.navigation,
                sidebar: if self.open() {
                    &self.labels.hide_sidebar
                } else {
                    &self.labels.show_sidebar
                },
                back: &self.labels.back,
                forward: &self.labels.forward,
                can_back: page.can_back,
                can_forward: page.can_forward,
            },
        )
    }
    fn page_room(&self, frame: &WindowChromeStyle, time: LayoutTime<'_>) -> f64 {
        frame.room(self.shown(time), self.state.narrow())
    }
    fn pane(&self) -> Key {
        PANE.into()
    }
    fn animating(&self, time: LayoutTime<'_>) -> bool {
        self.navigation && self.state.animating(time.now, time.motion)
    }
    fn adapt(&mut self, width: f64, frame: &WindowChromeStyle) {
        self.state.adapt(width, frame);
    }
    fn open(&self) -> bool {
        self.navigation && self.state.open()
    }
    fn over_content(&self) -> bool {
        self.navigation && self.state.over_content()
    }
    fn toggle(&mut self, time: LayoutTime<'_>) {
        let open = !self.state.open();
        self.state.set(open, time.now, time.motion, time.reduced);
    }
    fn dismiss(&mut self, time: LayoutTime<'_>) {
        self.state.set(false, time.now, time.motion, time.reduced);
    }
    fn set_navigation(&mut self, visible: bool, time: LayoutTime<'_>) {
        if self.navigation == visible {
            return;
        }
        self.navigation = visible;
        // Keep tracking window width and the user's preference while hidden.
        if visible && self.state.open() {
            self.state.set(false, time.now, time.motion, true);
            self.state.set(true, time.now, time.motion, time.reduced);
        }
    }
    fn is_toggle(&self, action: &Activated) -> bool {
        self.navigation && action.action == Self::SIDEBAR
    }
    fn choice_closes(&self, action: &Activated, view: &ViewState) -> bool {
        self.over_content() && view.is_in_subtree(&action.key, &self.pane())
    }
    fn navigation_key(&self, key: &nk_wayland::Key) -> Option<Activated> {
        let action = match (self.navigation, key.alt, key.sym) {
            (true, true, 0xff51) => Self::BACK,
            (true, true, 0xff53) => Self::FORWARD,
            _ => return None,
        };
        Some(Activated {
            key: "band".into(),
            action: action.into(),
            value: None,
        })
    }
}

/// The sidebar's place in a window's chrome.
pub trait SidebarBand {
    /// What the open sidebar takes from the page: all of its room while the window is wide
    /// enough for both, nothing when it opens over the content.
    fn room(&self, shown: f64, narrow: bool) -> f64;
    /// How much of the sidebar's width is in, in whole pixels: the page's edge, the glass's
    /// and the band's buttons all come from it, so the glass keeps its width and its gap to
    /// the page at every step of the slide, rather than each edge rounding its own way. Over
    /// the content (a narrow window) it is still where the band's buttons start.
    fn slid(&self, shown: f64) -> f64;
    /// The window's view at `size`: `sidebar` in the floating glass sidebar, under the room
    /// its top keeps for the band, `shown` of the way in (`Sidebar::shown`); `content` in
    /// the scroll region `frame/content`, which reaches every edge of the window, the one
    /// under the sidebar too, and keeps clear of both it and the band.
    fn view(
        &self,
        size: (f64, f64),
        shown: f64,
        narrow: bool,
        sidebar: Node,
        content: Node,
    ) -> Node;
    /// The band's buttons and title, across the window's top: in a layer of its own over the
    /// blur, or in the window when there are no layers (D5). The sidebar's toggle, back and
    /// forward and the title follow one another from the page's edge (the
    /// toggle is the band's, never over the sidebar), clear of the window controls.
    ///
    /// `edge` is the sidebar's (`slid`), not the page's: open over the content in a narrow
    /// window, the sidebar takes no room from the page, and the buttons still start past it.
    fn band(
        &self,
        size: (f64, f64),
        edge: f64,
        controls: Option<ControlsLayout>,
        band: HeaderBar<'_>,
    ) -> Node;
}
impl SidebarBand for WindowChromeStyle {
    fn room(&self, shown: f64, narrow: bool) -> f64 {
        if narrow { 0. } else { self.slid(shown) }
    }

    fn slid(&self, shown: f64) -> f64 {
        (self.sidebar * shown.clamp(0., 1.)).round()
    }

    fn view(
        &self,
        size: (f64, f64),
        shown: f64,
        narrow: bool,
        sidebar: Node,
        content: Node,
    ) -> Node {
        let frame = self.page_view(self.room(shown, narrow), content, None);
        beside_sidebar(self, size, shown, sidebar, frame)
    }

    fn band(
        &self,
        size: (f64, f64),
        edge: f64,
        controls: Option<ControlsLayout>,
        band: HeaderBar<'_>,
    ) -> Node {
        band_with_history(self, true, size, edge, controls, band)
    }
}

fn beside_sidebar(
    frame: &WindowChromeStyle,
    size: (f64, f64),
    shown: f64,
    sidebar: Node,
    main: Node,
) -> Node {
    if shown <= 0. {
        // Closed: no glass left outside the window.
        return main;
    }
    let pane = Node::pane(
        PANE,
        Corner::Fixed(frame.sidebar_radius.round() as u32),
        Node::column(
            "frame/side/col",
            vec![
                Node::column("frame/side/top", vec![]).height(frame.band - frame.inset),
                sidebar.grow(),
            ],
        ),
    )
    .width(frame.sidebar - 2. * frame.inset)
    .height((size.1 - 2. * frame.inset).max(0.));
    main.layer_at(
        frame.inset - (frame.sidebar - frame.slid(shown)),
        frame.inset,
        pane,
    )
}

fn band_with_history(
    frame: &WindowChromeStyle,
    history: bool,
    size: (f64, f64),
    edge: f64,
    controls: Option<ControlsLayout>,
    band: HeaderBar<'_>,
) -> Node {
    if !band.navigation {
        return frame.title_band(size, controls, band.title);
    }
    let empty = |key: &str| Node::column(key, vec![]);
    let (after_controls, right) = frame.band_span(size, controls);
    let tx = (edge + frame.inset).max(after_controls);
    let nx = tx + frame.button + frame.inset;
    let glyph = |key: String, name: &str, px: f64, side: f64, enabled: bool| {
        Node::row(
            format!("{key}/row"),
            vec![Node::icon(format!("{key}/icon"), name, px).ink(if enabled {
                Ink::Primary
            } else {
                Ink::Dim
            })],
        )
        .justify(Justify::Center)
        .align(Align::Center)
        .width(side)
        .height(side)
    };
    let toggle = Node::pane(
        "band/sidebar/glass",
        Corner::Pill,
        Node::control(
            "band/sidebar",
            band.sidebar,
            SidebarLayout::SIDEBAR,
            glyph(
                "band/sidebar".into(),
                "nd-sidebar-show",
                frame.icon,
                frame.button,
                true,
            ),
        )
        .role(Role::Button)
        .corner(Corner::Pill),
    );
    if !history {
        let title = frame.title_row(band.title, nx, right);
        return frame
            .band_base(size.0)
            .layer_at(tx, frame.inset, toggle)
            .layer_at(nx, 0., title);
    }
    // Each navigation button as the bar's items are (#1156): as wide as its glyph and
    // its pads, as high as the capsule less its edges; a rule between the two.
    let nav_w = frame.nav_icon + 2. * frame.nav_pad;
    let nw = 2. * frame.nav_edge + 2. * nav_w + frame.nav_gap;
    let title_x = nx + nw + frame.title_gap;
    let nav_button = |key: &str, label: &str, action: &str, name: &str, enabled: bool| {
        Node::control(
            key,
            label,
            action,
            glyph(key.into(), name, frame.nav_icon, frame.nav_button, enabled).width(nav_w),
        )
        .corner(Corner::Pill)
        .enabled(enabled)
    };
    let nav = Node::pane(
        "band/nav/glass",
        Corner::Pill,
        Node::row(
            "band/nav",
            vec![
                empty("band/nav/start").width(frame.nav_edge),
                nav_button(
                    "band/back",
                    band.back,
                    SidebarLayout::BACK,
                    "nd-pan-start",
                    band.can_back,
                ),
                Node::rule("band/nav/gap")
                    .width(frame.nav_gap)
                    .height(frame.nav_icon),
                nav_button(
                    "band/forward",
                    band.forward,
                    SidebarLayout::FORWARD,
                    "nd-pan-end",
                    band.can_forward,
                ),
                empty("band/nav/end").width(frame.nav_edge),
            ],
        )
        .align(Align::Center)
        .height(frame.nav_height),
    );
    let title = frame.title_row(band.title, title_x, right);
    frame
        .band_base(size.0)
        .layer_at(tx, frame.inset, toggle)
        .layer_at(nx, frame.inset, nav)
        .layer_at(title_x, 0., title)
}

/// What the band says and can do: the page's title, the buttons' names for readers, and
/// whether back and forward lead anywhere.
pub struct HeaderBar<'a> {
    pub title: Node,
    /// The sidebar's toggle and back and forward: false in a window of one page, whose band
    /// holds the title alone.
    pub navigation: bool,
    pub sidebar: &'a str,
    pub back: &'a str,
    pub forward: &'a str,
    pub can_back: bool,
    pub can_forward: bool,
}

/// The sidebar's state: open or closed, whether the window is too narrow to keep it beside
/// the page, and its slide between the two.
#[derive(Clone, Debug, Default)]
pub struct Sidebar {
    open: bool,
    narrow: Option<bool>,
    page: Option<f64>,
    from: f64,
    start: Option<Instant>,
}

impl Sidebar {
    /// Follows the window's width: crossing the layout's width for a sidebar and a page,
    /// it closes (narrower) or opens (wider), at once. True when that changed anything.
    pub fn adapt(&mut self, width: f64, style: &WindowChromeStyle) -> bool {
        let narrow = width < style.sidebar + self.page.unwrap_or(style.content);
        if self.narrow == Some(narrow) {
            return false;
        }
        self.narrow = Some(narrow);
        self.open = !narrow;
        self.start = None;
        true
    }
    /// Opens or closes it, sliding with the kit's motion unless motion is reduced.
    pub fn set(&mut self, open: bool, now: Instant, motion: &Motion, reduced: bool) {
        if open == self.open {
            return;
        }
        self.from = self.shown(now, motion);
        self.open = open;
        self.start = (!reduced).then_some(now);
    }
    pub fn open(&self) -> bool {
        self.open
    }
    pub fn narrow(&self) -> bool {
        self.narrow.unwrap_or(false)
    }
    /// Open over the content, as it is in a narrow window: Escape or a choice closes it.
    pub fn over_content(&self) -> bool {
        self.narrow() && self.open
    }
    /// How far in it is, 0 closed to 1 open, eased.
    pub fn shown(&self, now: Instant, motion: &Motion) -> f64 {
        let target = if self.open { 1. } else { 0. };
        let Some(start) = self.start else {
            return target;
        };
        let t = now.duration_since(start).as_secs_f64() / motion.base.as_secs_f64().max(1e-3);
        if t >= 1. {
            target
        } else {
            self.from + (target - self.from) * motion.ease.at(t)
        }
    }
    pub fn animating(&self, now: Instant, motion: &Motion) -> bool {
        self.start
            .is_some_and(|s| now.duration_since(s) < motion.base)
    }
}
