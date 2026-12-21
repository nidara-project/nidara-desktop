// SPDX-License-Identifier: LGPL-3.0-or-later
//! Optional application split layout, including the sidebar, its navigation and its motion.
use crate::frame::WindowChromeStyle;
use crate::tokens::Motion;
use crate::view::{Align, Corner, Ink, Justify, Node, Role};
use crate::{Activated, WindowContent};
use nk_wayland::ControlsLayout;
use std::time::Instant;

pub(crate) const PANE: &str = "frame/side";

/// The names, for readers and in the app's language, of the sidebar's toggle and of back
/// and forward.
#[derive(Clone, Debug, Default)]
pub struct SidebarLabels {
    pub show_sidebar: String,
    pub hide_sidebar: String,
    pub back: String,
    pub forward: String,
}

/// A floating sidebar, its toggle and the navigation actions for the content it accompanies.
#[derive(Clone, Debug)]
pub struct SidebarLayout {
    labels: SidebarLabels,
    state: Sidebar,
    pub(crate) navigation: bool,
    history_buttons: bool,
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
        }
    }

    pub(crate) fn set_labels(&mut self, labels: SidebarLabels) {
        self.labels = labels;
    }

    /// Keep the sidebar toggle but omit the history pair when the page owns navigation.
    pub fn without_history_buttons(mut self) -> Self {
        self.history_buttons = false;
        self
    }

    pub(crate) fn adapt(&mut self, width: f64, style: &WindowChromeStyle) {
        self.state.adapt(width, style);
    }

    pub(crate) fn open(&self) -> bool {
        self.navigation && self.state.open()
    }

    pub(crate) fn over_content(&self) -> bool {
        self.navigation && self.state.over_content()
    }

    pub(crate) fn animating(&self, now: Instant, motion: &Motion) -> bool {
        self.navigation && self.state.animating(now, motion)
    }

    pub(crate) fn toggle(&mut self, now: Instant, motion: &Motion, reduced: bool) {
        self.state.set(!self.state.open(), now, motion, reduced);
    }

    pub(crate) fn dismiss(&mut self, now: Instant, motion: &Motion, reduced: bool) {
        self.state.set(false, now, motion, reduced);
    }

    fn shown(&self, now: Instant, motion: &Motion) -> f64 {
        if self.navigation {
            self.state.shown(now, motion)
        } else {
            0.
        }
    }

    pub(crate) fn set_navigation(
        &mut self,
        visible: bool,
        now: Instant,
        motion: &Motion,
        reduced: bool,
    ) {
        if self.navigation == visible {
            return;
        }
        self.navigation = visible;
        // Keep tracking window width and the user's preference while hidden.
        if visible && self.state.open() {
            self.state.set(false, now, motion, true);
            self.state.set(true, now, motion, reduced);
        }
    }

    pub(crate) fn page_room(
        &self,
        style: &WindowChromeStyle,
        now: Instant,
        motion: &Motion,
    ) -> f64 {
        style.room(self.shown(now, motion), self.state.narrow())
    }

    pub(crate) fn content(
        &self,
        frame: &WindowChromeStyle,
        size: (f64, f64),
        now: Instant,
        motion: &Motion,
        page: WindowContent,
        bar: Option<Node>,
    ) -> Node {
        let shown = self.shown(now, motion);
        let main = frame.page_view(frame.room(shown, self.state.narrow()), page.content, bar);
        frame.with_sidebar(size, shown, page.sidebar, main)
    }

    pub(crate) fn title_band(
        &self,
        frame: &WindowChromeStyle,
        size: (f64, f64),
        controls: Option<ControlsLayout>,
        edge: f64,
        page: &WindowContent,
        title: Node,
    ) -> Node {
        frame.band_with_history(
            self.history_buttons,
            size,
            edge,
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

    pub(crate) fn band_edge(
        &self,
        style: &WindowChromeStyle,
        now: Instant,
        motion: &Motion,
    ) -> f64 {
        style.slid(self.shown(now, motion))
    }

    pub(crate) fn pane(&self) -> crate::Key {
        PANE.into()
    }

    pub(crate) fn is_toggle(&self, action: &Activated) -> bool {
        self.navigation && action.action == Self::SIDEBAR
    }

    pub(crate) fn choice_closes(&self, action: &Activated, view: &crate::ViewState) -> bool {
        self.over_content() && view.is_in_subtree(&action.key, &self.pane())
    }

    pub(crate) fn history_key(key: &nk_wayland::Key) -> Option<Activated> {
        let action = match (key.alt, key.sym) {
            (true, 0xff51) => Self::BACK,
            (true, 0xff53) => Self::FORWARD,
            _ => return None,
        };
        Some(Activated {
            key: "band".into(),
            action: action.into(),
            value: None,
        })
    }
}

impl WindowChromeStyle {
    /// What the open sidebar takes from the page: all of its room while the window is wide
    /// enough for both, nothing when it opens over the content.
    pub fn room(&self, shown: f64, narrow: bool) -> f64 {
        if narrow { 0. } else { self.slid(shown) }
    }

    /// How much of the sidebar's width is in, in whole pixels: the page's edge, the glass's
    /// and the band's buttons all come from it, so the glass keeps its width and its gap to
    /// the page at every step of the slide, rather than each edge rounding its own way. Over
    /// the content (a narrow window) it is still where the band's buttons start.
    pub fn slid(&self, shown: f64) -> f64 {
        (self.sidebar * shown.clamp(0., 1.)).round()
    }

    /// The window's view at `size`: `sidebar` in the floating glass sidebar, under the room
    /// its top keeps for the band, `shown` of the way in (`Sidebar::shown`); `content` in
    /// the scroll region `frame/content`, which reaches the window's edges and starts its
    /// rows below the band.
    pub fn view(
        &self,
        size: (f64, f64),
        shown: f64,
        narrow: bool,
        sidebar: Node,
        content: Node,
    ) -> Node {
        let frame = self.page_view(self.room(shown, narrow), content, None);
        self.with_sidebar(size, shown, sidebar, frame)
    }

    fn with_sidebar(&self, size: (f64, f64), shown: f64, sidebar: Node, frame: Node) -> Node {
        if shown <= 0. {
            // Closed: no glass left outside the window.
            return frame;
        }
        let pane = Node::pane(
            PANE,
            Corner::Fixed(self.sidebar_radius.round() as u32),
            Node::column(
                "frame/side/col",
                vec![
                    Node::column("frame/side/top", vec![]).height(self.band - self.inset),
                    sidebar.grow(),
                ],
            ),
        )
        .width(self.sidebar - 2. * self.inset)
        .height((size.1 - 2. * self.inset).max(0.));
        frame.layer_at(
            self.inset - (self.sidebar - self.slid(shown)),
            self.inset,
            pane,
        )
    }

    /// The band's buttons and title, across the window's top: in a layer of its own over the
    /// blur, or in the window when there are no layers (D5). The sidebar's toggle, back and
    /// forward and the title follow one another from the page's edge (the
    /// toggle is the band's, never over the sidebar), clear of the window controls.
    ///
    /// `edge` is the sidebar's (`slid`), not the page's: open over the content in a narrow
    /// window, the sidebar takes no room from the page, and the buttons still start past it.
    pub fn band(
        &self,
        size: (f64, f64),
        edge: f64,
        controls: Option<ControlsLayout>,
        band: HeaderBar<'_>,
    ) -> Node {
        self.band_with_history(true, size, edge, controls, band)
    }
    fn band_with_history(
        &self,
        history: bool,
        size: (f64, f64),
        edge: f64,
        controls: Option<ControlsLayout>,
        band: HeaderBar<'_>,
    ) -> Node {
        if !band.navigation {
            return self.title_band(size, controls, band.title);
        }
        let empty = |key: &str| Node::column(key, vec![]);
        let (after_controls, right) = self.band_span(size, controls);
        let tx = (edge + self.inset).max(after_controls);
        let nx = tx + self.button + self.inset;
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
                    self.icon,
                    self.button,
                    true,
                ),
            )
            .role(Role::Button)
            .corner(Corner::Pill),
        );
        if !history {
            let title = self.title_row(band.title, nx, right);
            return self
                .band_base(size.0)
                .layer_at(tx, self.inset, toggle)
                .layer_at(nx, 0., title);
        }
        // Each navigation button as the bar's items are (#1156): as wide as its glyph and
        // its pads, as high as the capsule less its edges; a rule between the two.
        let nav_w = self.nav_icon + 2. * self.nav_pad;
        let nw = 2. * self.nav_edge + 2. * nav_w + self.nav_gap;
        let title_x = nx + nw + self.title_gap;
        let nav_button = |key: &str, label: &str, action: &str, name: &str, enabled: bool| {
            Node::control(
                key,
                label,
                action,
                glyph(key.into(), name, self.nav_icon, self.nav_button, enabled).width(nav_w),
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
                    empty("band/nav/start").width(self.nav_edge),
                    nav_button(
                        "band/back",
                        band.back,
                        SidebarLayout::BACK,
                        "nd-pan-start",
                        band.can_back,
                    ),
                    Node::rule("band/nav/gap")
                        .width(self.nav_gap)
                        .height(self.nav_icon),
                    nav_button(
                        "band/forward",
                        band.forward,
                        SidebarLayout::FORWARD,
                        "nd-pan-end",
                        band.can_forward,
                    ),
                    empty("band/nav/end").width(self.nav_edge),
                ],
            )
            .align(Align::Center)
            .height(self.nav_height),
        );
        let title = self.title_row(band.title, title_x, right);
        self.band_base(size.0)
            .layer_at(tx, self.inset, toggle)
            .layer_at(nx, self.inset, nav)
            .layer_at(title_x, 0., title)
    }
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
    from: f64,
    start: Option<Instant>,
}

impl Sidebar {
    /// Follows the window's width: crossing the layout's width for a sidebar and a page,
    /// it closes (narrower) or opens (wider), at once. True when that changed anything.
    pub fn adapt(&mut self, width: f64, style: &WindowChromeStyle) -> bool {
        let narrow = width < style.sidebar + style.content;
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
