// SPDX-License-Identifier: GPL-3.0-or-later
//! The bar (B1, #959): one layer along the top of each output, three pieces of glass —
//! the left group (Nidara's mark, which opens the system menu, and the focused app's
//! name), the island's capsule (the workspace dots), the right group (the Control
//! Center's button and the clock). The measures are the TS bar's ("B", barmodel.rs); the
//! glass is Hyalo's, declared as the `control` piece of the exported material; the
//! content is ours, in the shell's dark skin (white ink).
//!
//! The model is the hub's (hub.rs): each bar gets a frame for its output — the focused
//! app's name, the workspaces, whether it hides (locked, a fullscreen window) — and
//! paints it. What only the bar needs it keeps itself: the clock, ticking in `idle`.
//!
//! The Control Center (cc.rs, B2.1) hangs from this same surface: while it is open the
//! surface grows to the output's height — its strip reserved as before — and holds the
//! focus grab, so the keyboard comes to it (Escape) and a press outside its glass closes
//! it and still reaches the window under it (`sync_input`).
use crate::barmodel::{self as m, Content, Dot};
use crate::menu::{Command, System};
use crate::popup::Look;
use crate::popup::{Outcome, Popup, held_menu};
use nk_a11y::{Action, Bounds, Node, NodeId, Role, Tree};
use nk_render::Canvas;
use nk_text::{Rect, TextBackend, TextStyle};
use nk_wayland::{
    Application, Edges, Event, KeyboardMode, Material, Options, Pane, ShellSurfaceLevel,
    ShellSurfaceOutput, ShellSurfacePlacement, ShellSurfaceSpec, Surface, WakeSource,
};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender};
use std::time::Instant;
use unicode_segmentation::UnicodeSegmentation;

pub const NAMESPACE: &str = "nidara-bar";
/// The surface: the strip it reserves and room below it for the glass's shadow.
const HEIGHT: u32 = 48;
/// Room under the lowest glass for its shadow: the large shadow's offset and twice its blur
/// (`glass.json`: 8 and 17), rounded up.
const SHADOW_ROOM: f64 = 48.;
const LEFT_BUTTON: u32 = 0x110;
const RIGHT_BUTTON: u32 = 0x111;
const MIDDLE_BUTTON: u32 = 0x112;
const ESCAPE: u32 = 0xff1b;

/// What the hub tells one bar.
#[derive(Clone, Debug, Default)]
pub struct BarFrame {
    pub history: Arc<Vec<crate::notifications::Banner>>,
    pub nc_open: bool,
    /// Raised by each Control Center toggle request aimed at THIS bar (0: none); the bar
    /// opens or closes it when it sees a number it has not seen (Super+C).
    pub cc_toggle: u64,
    /// That request came from the keyboard: the open Control Center takes it.
    pub cc_keyboard: bool,
    /// Alt+Tab, when this is the output in use.
    pub switcher: Option<Arc<crate::switcher::Switcher>>,
    /// What a hardware key last changed, when this is the output in use.
    pub indicator: Option<Arc<crate::indicator::Indicator>>,
    /// The desktops' overview, when Hyalo has it open on this output.
    pub overview: Option<Arc<crate::overview::Open>>,
    /// When it last opened or closed: Hyalo's zoom and the strip move from there.
    pub overview_turned: Option<Instant>,
    pub nc_active: bool,
    pub nc_generation: u64,
    pub nc_error: String,
    pub banners: Arc<Vec<crate::notifications::Banner>>,
    pub notification_theme: String,
    pub catalogue: Arc<std::collections::HashMap<String, crate::model::App>>,
    pub dock_prefs: crate::prefs::Prefs,
    pub dock_slots: Vec<crate::geometry::Slot>,
    pub locked: bool,
    pub output_size: (u32, u32),
    /// The focused window and its app, when that window is on this output.
    pub app: Option<crate::menu::AppWindow>,
    pub workspaces: Arc<Vec<crate::hyalo::Workspace>>,
    pub tokens: Option<Arc<serde_json::Value>>,
    pub reduce_transparency: bool,
    /// Locked, or a fullscreen window on this output.
    pub hidden: bool,
    pub can_settings: bool,
    pub region: m::Region,
    pub prefs: Arc<crate::prefs::Bar>,
    pub launcher_generation: u64,
    pub status: crate::status::Status,
    /// The window in use shows what plays.
    pub media_in_front: bool,
    /// The Control Center's grid as stored.
    pub cc_layout: Arc<crate::cclayout::Stored>,
    pub tray: Arc<Vec<crate::tray::TrayItem>>,
}

impl BarFrame {
    fn tray_visible(&self, index: usize) -> bool {
        self.tray
            .get(index)
            .is_some_and(|item| !self.prefs.hidden_tray.contains(&item.id))
    }

    fn launcher_key(&self, scale: f64) -> Option<crate::icon_memory::Key> {
        Some(crate::icon_memory::Key::Image {
            namespace: "bar-launcher".into(),
            generation: self.launcher_generation,
            path: self.prefs.launcher.clone()?,
            side: (m::ICON * scale).ceil().clamp(1., 1024.) as u32,
        })
    }

    /// The playing track's cover, as the island shows it.
    fn cover_asset(&self, scale: f64) -> Option<Arc<crate::icon_memory::Asset>> {
        let key = crate::icon_memory::Key::Image {
            namespace: "bar-cover".into(),
            generation: 0,
            path: self.status.media.as_ref()?.art.clone()?,
            side: (m::COVER * scale).ceil().clamp(1., 1024.) as u32,
        };
        let memory = crate::icon_memory::global()?;
        memory.request(key.clone());
        memory.get(&key)
    }

    fn launcher_asset(&self, scale: f64) -> Option<Arc<crate::icon_memory::Asset>> {
        let key = self.launcher_key(scale)?;
        let memory = crate::icon_memory::global()?;
        memory.request(key.clone());
        memory.get(&key)
    }
}

/// What a bar item is, and so what a click on it does.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Item {
    /// Nidara's mark: the system menu.
    Logo,
    /// The focused app's name, or the desktop's.
    Title,
    /// The island's capsule, by what it shows: the workspace dots, or what plays.
    Island(crate::island::Activity),
    /// What else is going on, beside the capsule.
    Chip(crate::island::Activity),
    /// A tray item, by its place in the frame's tray: the apps' icons come first.
    Tray(usize),
    /// One of the default widgets, before the Control Center.
    Widget(Widget),
    /// The Control Center's button.
    ControlCenter,
    /// The clock: the notifications.
    Clock,
}

impl Item {
    /// The panel of its own it opens under its capsule.
    pub(crate) fn own_panel(self) -> Option<crate::bar_panel::Which> {
        match self {
            Item::Widget(w) => w.own_panel(),
            Item::Island(crate::island::Activity::Media) => Some(crate::bar_panel::Which::Media),
            _ => None,
        }
    }
}

/// The TS bar's four default widgets, in its order (category, then `barOrder`): focus
/// (utilities, 20), battery (40), Wi-Fi (80), volume (90). Each is shown only while it has
/// something to say: focus while Do Not Disturb is on, the others while their hardware
/// and service are there.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Widget {
    Focus,
    Battery,
    Wifi,
    Volume,
}

impl Widget {
    /// The panel of its own a widget opens under its capsule (#1305): never the Control
    /// Center, nor a page of it.
    pub(crate) fn own_panel(self) -> Option<crate::bar_panel::Which> {
        match self {
            Widget::Volume => Some(crate::bar_panel::Which::Volume),
            Widget::Wifi => Some(crate::bar_panel::Which::Wifi),
            Widget::Battery => Some(crate::bar_panel::Which::Battery),
            Widget::Focus => None,
        }
    }
}

fn widgets(s: &crate::status::Status) -> Vec<Widget> {
    [
        (Widget::Focus, s.dnd),
        (Widget::Battery, s.battery.is_some()),
        (Widget::Wifi, s.wifi.is_some()),
        (Widget::Volume, s.volume.is_some()),
    ]
    .into_iter()
    .filter_map(|(w, shown)| shown.then_some(w))
    .collect()
}

/// A widget's icon name (the battery is drawn, not an icon).
pub(crate) fn widget_icon(w: Widget, s: &crate::status::Status) -> Option<&'static str> {
    use crate::status::{volume_icon, wifi_icon};
    match w {
        Widget::Focus => Some("nd-notifications-disabled"),
        Widget::Battery => None,
        Widget::Wifi => s.wifi.map(wifi_icon),
        Widget::Volume => s.volume.map(volume_icon),
    }
}

/// Where everything is, for one width and one frame: barmodel's geometry, which the row's
/// view (`bar_row.rs`) is placed by and menus and panels hang from.
#[derive(Clone, Debug, Default, PartialEq)]
struct Layout {
    glass: Vec<[f64; 4]>,
    /// Each item and its box (the full capsule height; its button is the pill inside it).
    items: Vec<(Item, [f64; 4])>,
    title: String,
    clock: String,
    dots: Vec<Dot>,
    /// The track's title, cut to the island's room.
    track: String,
}

/// The bars in the island move this often, by this much: as motion at their size, and no more.
const BARS_MS: u32 = 100;
const BARS_STEP: f64 = 0.35;

type CcLayer = (nk_wayland::LayerId, (u32, u32), [f64; 4]);
pub struct Bar {
    locale_generation: u64,
    /// The kit's host for the views on this surface (#1296): it holds them, routes the
    /// pointer to the one under it and answers a reader for each. The notification centre
    /// sits under the banners, so a banner over the open centre takes the press.
    host: nk::shell::Host,
    /// The last frame, kept so the next repaints only what changed.
    raster: nk_render::RetainedFrame,
    /// The row of capsules (`bar_row.rs`), under every panel.
    row_id: nk::shell::ViewId,
    /// The appearance the row's style was read for.
    row_look: Option<nk_platform::portal::Appearance>,
    /// The row's glyphs and pictures: the mark, the launcher's picture, the tray's icons.
    row_glyphs: Option<nk::Glyphs>,
    /// The launcher's picture was ready when the row was built.
    row_launcher: bool,
    /// So was the track's cover.
    row_cover: bool,
    /// Which of the things going on the island shows (`island.rs`).
    island: crate::island::Island,
    island_shown: crate::island::Shown,
    /// The bars that move with the music: how far they are, and when they moved.
    bars: (f64, Option<Instant>),
    /// When the player's panel was last told where the track is.
    panel_told: Instant,
    /// A chip pressed that also opens what it stands for, once it is the capsule.
    chip_due: Option<(crate::island::Activity, Instant)>,
    /// Which item each of the row's reader ids is, as last published.
    row_items: std::collections::HashMap<NodeId, Item>,
    banner_id: nk::shell::ViewId,
    nc_id: nk::shell::ViewId,
    /// The control centre's grid; its detail pages and edit mode route their own pointer.
    cc_id: nk::shell::ViewId,
    /// A widget's own panel (`bar_panel.rs`, #1305), never the Control Center.
    panel_id: nk::shell::ViewId,
    switcher_id: nk::shell::ViewId,
    /// Alt+Tab's panel (switcher.rs), on a layer of its own; it paints next.
    switcher: crate::switcher::Panel,
    switcher_due: bool,
    indicator_id: nk::shell::ViewId,
    /// The momentary indicator (indicator.rs), on a layer of its own; it paints next.
    indicator: crate::indicator::Panel,
    indicator_appear: nk::Transition,
    indicator_on: bool,
    indicator_moved: bool,
    indicator_due: bool,
    /// The overview's strip, its windows' titles, the button that closes one and the desktop's
    /// mode (overview.rs).
    overview: crate::overview::Panel,
    strip_id: nk::shell::ViewId,
    titles_id: nk::shell::ViewId,
    close_id: nk::shell::ViewId,
    mode_id: nk::shell::ViewId,
    widget_panel: Option<crate::bar_panel::Panel>,
    /// It appearing and going, as the Control Center (`nk::Transition`).
    panel_appear: nk::Transition,
    panel_moved: bool,
    /// Each widget panel's number: its writes answer only it.
    panel_generation: u64,
    /// The widget's panel's layer to paint again, the bar's surface having been painted;
    /// and whether that paint had the compositor's glass.
    panel_due: bool,
    root_material: bool,
    /// The banners, on the kit's notification card (`banner_view.rs`).
    banners: crate::banner_view::View,
    card_shape: Vec<(u64, u64)>,
    card_hover: Option<u64>,
    pointer_inside: bool,
    /// A banner holds the keyboard's focus (a reader moved it there).
    card_keyboard: bool,
    card_keyboard_active: bool,
    card_pending: Option<(nk_wayland::TokenRequest, u64, u64, String)>,
    card_focus: Option<(u64, u64, String, Instant)>,
    surface_mode: Option<(ShellSurfacePlacement, ShellSurfaceLevel)>,
    name: String,
    frames: Receiver<Arc<BarFrame>>,
    frame: Arc<BarFrame>,
    /// The last Control Center toggle request this bar acted on; None until the first
    /// frame, so a bar started after a request never replays it.
    cc_toggle_seen: Option<u64>,
    /// The Control Center was opened from the keyboard (Super+C): while it is open the bar
    /// holds the keyboard, so Tab reaches its controls and Escape closes it.
    cc_keyboard: bool,
    requests: Sender<crate::hub::Request>,
    bus: Option<zbus::blocking::Connection>,
    look: Option<Look>,
    tried_look: bool,
    icons: Option<nk_icons::Icons>,
    width: f64,
    pointer: (f64, f64),
    layout: Layout,
    clock: String,
    order: m::Order,
    input: Vec<[i32; 4]>,
    transients: nk::shell::TransientGroup<BarPanel>,
    /// A menu of the bar or the tray, while open.
    /// What the rows of the menu open do; the menu itself is the host's (`Host::hold`).
    menu: Option<Popup>,
    popups: u64,
    /// A chosen row waiting for its activation token.
    pending: Option<(nk_wayland::TokenRequest, Command)>,
    waker: nk_wayland::Waker,
    /// The reader's tree as last published, names included: a name or a banner changing
    /// renews the tree (the host keeps the link, `Host::publish`).
    shape: Vec<(NodeId, Role, Vec<Action>, String)>,
    /// This output's logical origin: tray calls take global points.
    origin: (i32, i32),
    /// The frame's tray icons, ready to draw, and the tray they were made for.
    /// The open tray menu's session and its item.
    tray_menu: Option<(String, usize)>,
    /// The window the open app menu acts on.
    app_menu: Option<crate::menu::AppWindow>,
    tray_replies: (Sender<TrayReply>, Receiver<TrayReply>),
    cc: crate::cc::Cc,
    /// The Control Center appearing and going: its glass forms, its content comes after
    /// (the kit's `Transition`, #764).
    cc_appear: nk::Transition,
    cc_moved: bool,
    /// The notification centre appearing and going, as the Control Center (`nk::Transition`).
    nc_appear: nk::Transition,
    nc_moved: bool,
    cc_layers: std::collections::HashMap<&'static str, CcLayer>,
    cc_layers_failed: bool,
    cc_motion_serial: u32,
    cc_resources_visible: bool,
    /// The notification centre (#1048): its month, and its view on nk-view.
    nc: crate::nc::Month,
    nc_view: crate::nc_view::View,
    nc_generation: u64,
    cc_writer: Option<crate::cc::Writer>,
    cc_tokens:
        std::collections::HashMap<nk_wayland::TokenRequest, (u64, crate::cc::detail::Action)>,
    /// The output's logical height: the surface's while the Control Center is open.
    output_height: u32,
}

/// The bar's sibling transient panels.
#[derive(Clone, Copy, PartialEq, Eq)]
enum BarPanel {
    ControlCenter,
    /// A widget's own panel (`Bar::widget_panel` says which).
    Widget,
    Notifications,
    Menu,
}

/// A tray menu level, read off the bar's thread.
struct TrayReply {
    request: nk::shell::TransientRequest,
    item: usize,
    serial: Option<u32>,
    // Only an OpenMenu reply owns a new session. ReadMenu borrows the active one.
    owns_session: bool,
    menu: Result<(String, u32, Vec<crate::tray::Props>), String>,
}

impl Bar {
    pub fn new(
        name: String,
        frames: Receiver<Arc<BarFrame>>,
        requests: Sender<crate::hub::Request>,
        bus: Option<zbus::blocking::Connection>,
        waker: nk_wayland::Waker,
        origin: (i32, i32),
        output_height: u32,
    ) -> Self {
        let icons = nk_icons::Icons::new("", &[], &crate::paths::icon_reference())
            .map_err(|e| eprintln!("nidara-shell: no interface icons for the bar: {e}"))
            .ok();
        let row_glyphs = nk_icons::Icons::new("", &[], &crate::paths::icon_reference())
            .ok()
            .map(|icons| {
                let mut glyphs = nk::Glyphs::new(icons);
                if let Err(e) = std::fs::read(crate::paths::logo())
                    .map_err(|e| e.to_string())
                    .and_then(|svg| glyphs.add(crate::bar_row::MARK, &svg))
                {
                    eprintln!("nidara-shell: no Nidara mark for the bar: {e}");
                }
                glyphs
            });
        let order = glib::DateTime::from_local(2001, 2, 3, 0, 0, 0.)
            .ok()
            .and_then(|d| d.format("%x").ok())
            .map_or(m::Order::DayFirst, |s| m::order_of(&s));
        let mut host = nk::shell::Host::new();
        // A reader's request wakes the bar, so it is answered at once.
        host.wake_on_reader(waker.clone());
        // First, so every panel and banner is over it.
        let row_id = host.add(crate::bar_row::view(), nk::shell::Takes::Panes);
        // Under every panel, over the row.
        use crate::overview as o;
        let [strip_id, titles_id, close_id, mode_id] = [
            (o::STRIP_REGIONS, nk::shell::Takes::Bounds),
            (o::TITLES_REGIONS, nk::shell::Takes::Nothing),
            (o::CLOSE_REGIONS, nk::shell::Takes::Bounds),
            (o::MODE_REGIONS, nk::shell::Takes::Bounds),
        ]
        .map(|(regions, takes)| {
            let id = host.add(nk::shell::HostView::new(regions), takes);
            host.show(id, false);
            id
        });
        let cc_id = host.add(crate::cc::grid_view(), nk::shell::Takes::Bounds);
        host.show(cc_id, false);
        // A capsule's own panel, then the Notification Center: the host paints them, and
        // stacks their glass, in this order.
        let panel_id = host.add(
            nk::shell::HostView::new(crate::bar_panel::REGIONS),
            nk::shell::Takes::Bounds,
        );
        host.show(panel_id, false);
        let nc_id = host.add(
            nk::shell::HostView::new(crate::nc_view::REGIONS),
            nk::shell::Takes::Bounds,
        );
        host.show(nc_id, false);
        let banner_id = host.add(
            nk::shell::HostView::new(crate::banner_view::REGIONS),
            nk::shell::Takes::Panes,
        );
        // Over everything of the bar's.
        let switcher_id = host.add(
            nk::shell::HostView::new(crate::switcher::REGIONS),
            nk::shell::Takes::Bounds,
        );
        host.show(switcher_id, false);
        // Over everything, and never under the pointer.
        let indicator_id = host.add(
            nk::shell::HostView::new(crate::indicator::REGIONS),
            nk::shell::Takes::Nothing,
        );
        host.show(indicator_id, false);
        Self {
            locale_generation: crate::i18n::generation(),
            host,
            raster: nk_render::RetainedFrame::default(),
            row_id,
            row_look: None,
            row_glyphs,
            row_launcher: false,
            row_items: Default::default(),
            banner_id,
            nc_id,
            cc_id,
            panel_id,
            switcher_id,
            switcher: Default::default(),
            switcher_due: false,
            indicator_id,
            indicator: Default::default(),
            indicator_appear: nk::Transition::new(nk::TransitionStyle::POP, false),
            indicator_on: false,
            indicator_moved: false,
            indicator_due: false,
            overview: Default::default(),
            strip_id,
            titles_id,
            close_id,
            mode_id,
            widget_panel: None,
            panel_appear: nk::Transition::new(nk::TransitionStyle::POP, false),
            panel_moved: false,
            panel_generation: 0,
            panel_due: false,
            root_material: true,
            banners: Default::default(),
            card_shape: vec![],
            card_hover: None,
            pointer_inside: false,
            card_keyboard: false,
            card_keyboard_active: false,
            card_pending: None,
            card_focus: None,
            surface_mode: None,
            name,
            frames,
            frame: Arc::new(BarFrame::default()),
            cc_toggle_seen: None,
            cc_keyboard: false,
            requests,
            bus,
            look: None,
            tried_look: false,
            icons,
            width: 0.,
            pointer: (-1., -1.),
            layout: Layout::default(),
            row_cover: false,
            island: Default::default(),
            island_shown: Default::default(),
            bars: (0., None),
            chip_due: None,
            panel_told: Instant::now(),
            clock: String::new(),
            order,
            input: vec![],
            transients: nk::shell::TransientGroup::default(),
            menu: None,
            popups: 0,
            pending: None,
            waker,
            shape: vec![],
            origin,
            tray_menu: None,
            app_menu: None,
            tray_replies: std::sync::mpsc::channel(),
            cc: crate::cc::Cc::new(),
            cc_appear: nk::Transition::new(nk::TransitionStyle::POP, false),
            cc_moved: false,
            nc_appear: nk::Transition::new(nk::TransitionStyle::POP, false),
            nc_moved: false,
            cc_layers: Default::default(),
            cc_layers_failed: false,
            cc_motion_serial: 10,
            cc_resources_visible: false,
            nc: Default::default(),
            nc_view: Default::default(),
            nc_generation: 0,
            cc_writer: None,
            cc_tokens: Default::default(),
            output_height,
        }
    }

    /// The clock's text now, as the frame's region asks.
    fn now(&self) -> String {
        let Ok(now) = glib::DateTime::now_local() else {
            return String::new();
        };
        let f = |p: &str| now.format(p).map(|s| s.to_string()).unwrap_or_default();
        let moment = m::Moment {
            year: now.year(),
            month: now.month() as u32,
            day: now.day_of_month() as u32,
            time: f(m::time_pattern(&self.frame.region)),
            weekday_short: f("%a"),
            weekday_long: f("%A"),
            month_short: f("%b"),
            month_long: f("%B"),
        };
        m::clock(&self.frame.region, &moment, self.order)
    }

    /// The bar's text: the app's name (`true`) is the strongest on it, above the options that
    /// go beside it; the clock is between the two.
    fn style(&self, name: bool) -> Option<TextStyle> {
        let weight = if name {
            nk::Weight::Bold
        } else {
            nk::Weight::Medium
        };
        Some(
            self.look
                .as_ref()?
                .window
                .types
                .style(nk::Type::Small, weight),
        )
    }

    /// A text's width as drawn.
    fn measure(&mut self, text: &str, name: bool) -> f64 {
        let Some(style) = self.style(name) else {
            return 0.;
        };
        let Some(look) = self.look.as_mut() else {
            return 0.;
        };
        // A font without the weight is drawn at its regular one, and is that wide.
        let regular = look
            .window
            .types
            .style(nk::Type::Small, nk::Weight::Regular);
        (look.text.layout(text, &style, f32::MAX))
            .or_else(|_| look.text.layout(text, &regular, f32::MAX))
            .map_or(0., |l| f64::from(l.measured_size().width))
    }

    /// `text` cut to `room`, an ellipsis where it is cut.
    fn fit(&mut self, text: &str, room: f64, name: bool) -> String {
        if self.measure(text, name) <= room {
            return text.to_string();
        }
        let mut cut = text.to_string();
        while let Some((at, _)) = cut.grapheme_indices(true).next_back() {
            cut.truncate(at);
            let candidate = format!("{}…", cut.trim_end());
            if self.measure(&candidate, name) <= room || cut.is_empty() {
                return candidate;
            }
        }
        String::new()
    }

    fn relayout(&mut self) {
        let width = self.width;
        let dots = m::dots(&self.frame.workspaces, &self.name);
        let clock = self.clock.clone();
        let clock_w = self.measure(&clock, false);
        let visible_tray: Vec<_> = (0..self.frame.tray.len())
            .filter(|&index| self.frame.tray_visible(index))
            .collect();
        let tray = visible_tray.len();
        let shown = widgets(&self.frame.status);
        let mut right_content = vec![Content::Icon; tray + shown.len()];
        right_content.extend([Content::Icon, Content::Text(clock_w)]);
        let right_w: f64 = m::group(0., &right_content).0[2];
        self.follow_island();
        let going = self.island_shown.clone();
        let mut track = String::new();
        let island_w = match going.front {
            crate::island::Activity::Desktops => m::island_width(&dots),
            crate::island::Activity::Media => {
                let flanks = 2. * (m::MARGIN + right_w + m::ISLAND_GAP);
                let bare = m::island_span(m::media_width(0.), going.chips.len());
                let room = (width - flanks - bare).clamp(0., m::MEDIA_TITLE);
                let media = self.frame.status.media.clone().unwrap_or_default();
                track = self.fit(&media.title, room, false);
                m::media_width(self.measure(&track, false))
            }
        };
        let span = m::island_span(island_w, going.chips.len());
        let room = m::title_room(width, span, &[Content::Icon]);
        let title = self.frame.prefs.show_title.then(|| {
            if let Some(app) = self.frame.app.clone() {
                return self.fit(&app.app, room, true);
            }
            let title =
                |key| m::desktop_title(&self.frame.workspaces, &self.name, &crate::i18n::text(key));
            let full = title("overview.workspace");
            let short = title("shell.bar.workspace-short");
            if full == short {
                return self.fit(&full, room, true);
            }
            for text in [full, short] {
                if self.measure(&text, true) <= room {
                    return text;
                }
            }
            String::new()
        });
        let (left, left_items) =
            m::left_group(title.as_ref().map(|title| self.measure(title, true)));
        let (island, chips) = m::island(width, island_w, going.chips.len());
        let (right, right_items) = m::group(width - m::MARGIN - right_w, &right_content);
        let n = tray + shown.len();
        self.layout = Layout {
            glass: vec![left, island, right],
            items: [Item::Logo, Item::Title]
                .into_iter()
                .zip(left_items)
                .chain([(Item::Island(going.front), island)])
                .chain(going.chips.iter().copied().map(Item::Chip).zip(chips))
                .chain(
                    visible_tray
                        .into_iter()
                        .map(Item::Tray)
                        .zip(right_items.iter().copied()),
                )
                .chain(
                    shown
                        .iter()
                        .zip(&right_items[tray..])
                        .map(|(w, b)| (Item::Widget(*w), *b)),
                )
                .chain([
                    (Item::ControlCenter, right_items[n]),
                    (Item::Clock, right_items[n + 1]),
                ])
                .collect(),
            title: title.unwrap_or_default(),
            clock,
            dots,
            track,
        };
        self.lay_overview();
        self.relayout_row();
        if self.cc_open() {
            self.cc.detail_height = self.output_height as f64;
            let right = self.panel_right();
            self.cc.place(
                self.host.view_mut(self.cc_id),
                right,
                m::TOP + m::CAPSULE_H,
                &self.frame.status,
                &self.frame.cc_layout,
                self.look.as_mut(),
            );
        }
        if self.widget_visible()
            && let (Some(panel), Some(look)) = (self.widget_panel.as_mut(), self.look.as_mut())
        {
            panel.lay(
                self.host.view_mut(self.panel_id),
                &self.frame.status,
                look,
                (m::MARGIN, width - m::MARGIN),
                self.cc.detail_scale,
            );
        }
    }

    /// The row of capsules as the kit's view: rebuilt from the layout, at barmodel's points,
    /// its style read again when the appearance changed. Over a fullscreen window or locked it
    /// takes no pointer (its reader nodes say it is hidden).
    fn relayout_row(&mut self) {
        let (Some(name), Some(style)) = (self.style(true), self.style(false)) else {
            return;
        };
        let scale = self.cc.detail_scale.max(1.);
        self.row_launcher = self.frame.launcher_asset(scale).is_some();
        self.row_cover = self.frame.cover_asset(scale).is_some();
        let bars = self.bars_move().then_some(self.bars.0);
        if self.look.is_none() {
            return;
        }
        let shown = self.shown_groups();
        let look = self.look.as_mut().unwrap();
        let view = self.host.view_mut(self.row_id);
        if self.row_look.as_ref() != Some(&look.appearance) || view.tokens().is_none() {
            self.row_look = Some(look.appearance.clone());
            view.set_style(
                look.window.tokens.clone(),
                look.window.types.clone(),
                look.appearance.reduced_motion,
            );
        }
        let content = crate::bar_row::Content {
            glass: &self.layout.glass,
            items: &self.layout.items,
            title: &self.layout.title,
            clock: &self.layout.clock,
            dots: &self.layout.dots,
            track: &self.layout.track,
            cover: self.row_cover,
            bars,
            status: &self.frame.status,
            tray: &self.frame.tray,
            launcher: self.row_launcher,
            name,
            opens: self.frame.app.is_some(),
            style,
            width: self.width,
            shown,
        };
        let tree = crate::bar_row::tree(&content);
        view.show(&tree, [0., 0., self.width, m::BAR_H], scale, &mut look.text);
    }

    /// What the island shows now, from what the player does.
    fn follow_island(&mut self) {
        let now = Instant::now();
        let media = self.frame.status.media.as_deref();
        let next = crate::island::Playing {
            track: media.is_some_and(|m| !m.title.is_empty()),
            playing: media.is_some_and(|m| m.playing),
            in_front: self.frame.media_in_front,
            panel: self.player_open(),
        };
        self.island.follow(next, now);
        self.island_shown = self.island.shown(now);
    }

    /// The player hangs from the island.
    fn player_open(&self) -> bool {
        use crate::bar_panel::Which;
        self.widget_open()
            && self
                .widget_panel
                .as_ref()
                .is_some_and(|p| p.which == Which::Media)
    }

    /// The bars in the island move: it shows a track that plays, and someone can see it.
    fn bars_move(&self) -> bool {
        self.island_shown.front == crate::island::Activity::Media
            && self.frame.status.media.as_ref().is_some_and(|m| m.playing)
            && !self.frame.hidden
            && !self.overview.visible(Instant::now())
            && self
                .look
                .as_ref()
                .is_some_and(|l| !l.appearance.reduced_motion)
    }

    /// The chip's turn in the capsule, and, where the person chose so, what it opens after.
    fn pick_chip(&mut self, a: crate::island::Activity, w: &mut Surface) {
        self.island.pick(a);
        if self.frame.prefs.chip_opens {
            let turn = self
                .look
                .as_ref()
                .map(|l| l.window.tokens.glass_group.duration);
            self.chip_due = Some((a, Instant::now() + turn.unwrap_or_default()));
        }
        self.refresh(w);
    }

    /// How shown the bar's three capsules are: the overview's strip takes the middle one's
    /// place, and the others go.
    fn shown_groups(&self) -> [f64; 3] {
        let now = Instant::now();
        if !self.overview.visible(now) {
            return [1.; 3];
        }
        let sides = self.overview.groups(now);
        [sides, 0., sides]
    }

    /// The strip where it opens, laid out before it does: Hyalo has to know.
    fn lay_overview(&mut self) {
        let Some(look) = self.look.as_mut() else {
            return;
        };
        let Some(capsule) = self.layout.glass.get(1).copied() else {
            return;
        };
        let size = (self.width, f64::from(self.output_height));
        let ids = [self.strip_id, self.titles_id, self.close_id, self.mode_id];
        // Each out of the host while they are laid out together.
        let mut views =
            ids.map(|id| std::mem::replace(self.host.view_mut(id), nk::shell::HostView::new(0)));
        let [strip, titles, close, mode] = &mut views;
        let asked = self.overview.lay(
            [strip, titles, close, mode],
            look,
            &self.frame.workspaces,
            (&self.name, size),
            capsule,
            &self.layout.dots,
            self.cc.detail_scale.max(1.),
        );
        for (id, view) in ids.into_iter().zip(views) {
            *self.host.view_mut(id) = view;
        }
        if let Some(asked) = asked {
            crate::hyalo::send_newest(format!("strip {}", self.name), asked);
        }
    }

    /// The overview as Hyalo has it. True when it changed.
    fn follow_overview(&mut self, w: &mut Surface) -> bool {
        let Some(look) = &self.look else { return false };
        let reduced = look.appearance.reduced_motion;
        let turned = self.frame.overview_turned.unwrap_or_else(Instant::now);
        if !self
            .overview
            .follow(self.frame.overview.as_ref(), turned, reduced)
        {
            return false;
        }
        if self.overview.is_open() {
            self.dismiss_active_panel(w);
        } else {
            self.host.close_list(w, false);
        }
        true
    }

    fn overview_act(&mut self, a: Option<nk::Activated>) {
        use crate::overview::Act;
        let Some(act) = a.and_then(|a| self.overview.act(&a)) else {
            return;
        };
        let _ = std::thread::Builder::new()
            .name("overview".into())
            .spawn(move || {
                let done = match act {
                    Act::Go(desktop) => crate::hyalo::go_to_desktop(desktop),
                    Act::Focus(id) => crate::hyalo::act("focus-window", id),
                    Act::Close(id) => crate::hyalo::act("close-window", id),
                    Act::Mode(desktop, mode) => crate::prefs::set_desktop_mode(desktop, mode),
                };
                if let Err(e) = done {
                    eprintln!("nidara-shell: overview: {e}");
                }
            });
    }

    /// What the desktop's mode was asked for: its list, opened with `serial` (the press) or by
    /// a reader, or a choice of one.
    fn mode_act(&mut self, a: Option<nk::Activated>, serial: Option<u32>, w: &mut Surface) {
        let asked = self.host.view_mut(self.mode_id).state_mut();
        let list = asked
            .take_host_requests()
            .into_iter()
            .find_map(|r| match r {
                nk::HostRequest::OpenList { owner, list } => Some((owner, list)),
                _ => None,
            });
        let Some((owner, list)) = list else {
            self.overview_act(a);
            return;
        };
        if self.host.close_list(w, false).is_some() {
            return;
        }
        let Some(look) = self.look.as_mut() else {
            return;
        };
        let at = nk::shell::ListOpening {
            grab: serial,
            keys: serial.is_none(),
            reduced: look.appearance.reduced_motion,
            surface: (self.width, f64::from(self.output_height)),
            first_id: crate::overview::MODE_LIST,
            look: &look.window,
        };
        let text = &mut look.text;
        if let Err(e) = self.host.open_list(w, self.mode_id, owner, &list, at, text) {
            eprintln!("nidara-shell: the desktop's modes did not open: {e}");
        }
        w.redraw();
        self.publish_semantics(w);
    }

    /// The list of the bar's view that has one open, configured, pointed at or done.
    fn list_event(&mut self, event: nk_wayland::PopupEvent, w: &mut Surface) {
        use nk::shell::MenuOutcome;
        let Some(outcome) = self.host.list_mut().map(|m| m.event(event)) else {
            return;
        };
        let chosen = match outcome {
            MenuOutcome::None => return,
            MenuOutcome::Chosen(row, _) => self.host.choose(&row),
            MenuOutcome::Closed | MenuOutcome::Tab(_) => None,
        };
        // The overview has the keys again, not its button: no ring stays on it.
        self.host.close_list(w, false);
        self.overview_act(chosen.map(|(_, a)| a));
        w.redraw();
        self.publish_semantics(w);
    }

    /// The item of the row under the pointer, as the kit hit-tests it: the control it hovers.
    fn item_hovered(&self) -> Option<Item> {
        if !self.host.shown(self.row_id) {
            return None;
        }
        let state = self.host.view(self.row_id).state();
        crate::bar_row::item(&state.hover()?.0)
    }

    /// The banners' room: down the right of the output from under the bar's capsules, left of
    /// the centre while it is open. Locked, there are none.
    fn relayout_banners(&mut self, scale: f64) {
        use crate::notification_card::WIDTH;
        let right = if self.nc_open() {
            (self.panel_right() - WIDTH - 16.).max(WIDTH + 4.)
        } else {
            self.panel_right()
        };
        let banners = if self.frame.locked {
            Arc::default()
        } else {
            self.frame.banners.clone()
        };
        let height = self.output_height as f64;
        let Some(look) = self.look.as_mut() else {
            return;
        };
        let w = WIDTH.min((right - 4.).max(1.));
        let y = crate::barmodel::TOP + crate::barmodel::CAPSULE_H + crate::cc::HANG;
        self.banners.refresh(
            self.host.view_mut(self.banner_id),
            look,
            banners,
            [right - w, y, w, (height - y - 4.).max(1.)],
            scale,
        );
        if self.card_keyboard
            && self
                .banners
                .focused(self.host.view(self.banner_id))
                .is_none()
        {
            self.card_keyboard = false;
        }
    }
    /// What an activation of a banner asks for.
    fn banner_act(&mut self, a: nk::Activated, serial: Option<u32>, w: &mut Surface) {
        if let Some((instance, content, target)) = crate::banner_view::act(&a) {
            self.card_activate(instance, content, target, serial, w);
        }
    }
    /// Advances the banners' motion; what a finished swipe asks for is acted on.
    fn banners_tick(&mut self, w: &mut Surface) {
        let Some(look) = self.look.as_mut() else {
            return;
        };
        let Some(t) = self
            .banners
            .tick(self.host.view_mut(self.banner_id), &mut look.text)
        else {
            return;
        };
        w.redraw();
        // The cards slide as one leaves: only where they are takes the pointer, and a reader
        // is told where they came to rest.
        self.sync_input(w);
        if !self.banners.animating(self.host.view(self.banner_id)) {
            self.publish_semantics(w);
        }
        for a in t.activated {
            self.banner_act(a, None, w);
        }
    }

    fn panel_right(&self) -> f64 {
        crate::notification_card::right_edge(
            self.width,
            self.output_height,
            &self.frame.dock_prefs,
            if self.frame.hidden {
                &[]
            } else {
                &self.frame.dock_slots
            },
        )
    }
    fn card_current(&self, instance: u64, content: u64) -> bool {
        !self.frame.locked
            && (self
                .frame
                .banners
                .iter()
                .any(|b| b.instance == instance && b.content == content)
                || self.nc_open()
                    && self
                        .frame
                        .history
                        .iter()
                        .any(|b| b.instance == instance && b.content == content))
    }
    fn card_hover(&mut self, on: Option<u64>) {
        if self.card_hover == on {
            return;
        }
        if let Some(instance) = self.card_hover.take() {
            let _ = self.requests.send(crate::hub::Request::NotificationHover {
                instance,
                on: false,
            });
        }
        self.card_hover = on;
        if let Some(instance) = on {
            let _ = self
                .requests
                .send(crate::hub::Request::NotificationHover { instance, on: true });
        }
    }
    fn card_send(&self, instance: u64, content: u64, key: Option<String>, token: Option<String>) {
        if self.card_current(instance, content) {
            let _ = self.requests.send(crate::hub::Request::NotificationAction {
                instance,
                content,
                key,
                token,
            });
        }
    }
    fn card_error(&self, instance: u64, content: u64, message: &str) {
        if self.card_current(instance, content) {
            let _ = self.requests.send(crate::hub::Request::NotificationError {
                instance,
                content,
                message: message.into(),
            });
        }
    }
    fn card_activate(
        &mut self,
        instance: u64,
        content: u64,
        target: crate::notification_card::Target,
        serial: Option<u32>,
        w: &mut Surface,
    ) {
        use crate::notification_card::Target;
        let Some(b) = self
            .frame
            .banners
            .iter()
            .chain(self.frame.history.iter())
            .find(|b| b.instance == instance && b.content == content)
        else {
            return;
        };
        let key = match target {
            Target::Close => None,
            Target::Body => b
                .notice
                .has_action("default")
                .then(|| "default".to_string()),
            Target::Action(k) => Some(k),
        };
        let Some(key) = key else {
            self.card_send(instance, content, None, None);
            return;
        };
        if self.card_pending.is_some() || self.card_focus.is_some() {
            return;
        }
        self.card_error(instance, content, "");
        let result = match serial {
            Some(s) => w.request_activation_token(s, None),
            None => w.request_focused_activation_token(None),
        };
        match result {
            Ok(r) => self.card_pending = Some((r, instance, content, key)),
            Err(nk_wayland::TokenFailure::UndeliveredSerial) if serial.is_none() => {
                self.card_focus = Some((instance, content, key, Instant::now()));
                self.refresh(w);
            }
            Err(e) => {
                eprintln!("nidara-shell: notification activation unavailable: {e:?}");
                self.card_error(instance, content, "shell.notification.activation-failed");
            }
        }
    }
    /// How tall the surface has to be for what it shows (#1296 step 2c): down to the lowest
    /// glass, and its shadow's room under it. A click outside a panel no longer needs the
    /// surface under it, since the focus grab closes the panel; so the surface stops at its
    /// content and the windows below keep the rest of the output. The editor (a tile is
    /// dropped anywhere) and the Notification Center (its column runs to the bottom) still
    /// take the whole output, as does a compositor without the focus grab.
    fn reach(&self, cards: bool, grab: bool) -> u32 {
        let whole = self.output_height;
        let overview = self.overview.visible(Instant::now());
        if !grab || self.cc.editor.active || self.nc_visible() || overview {
            return whole;
        }
        let bottom = |r: [f64; 4]| r[1] + r[3];
        let mut lowest = f64::from(HEIGHT);
        if self.cc_visible() {
            lowest = lowest
                .max(bottom(self.cc.panel()))
                .max(bottom(self.host.view(self.cc_id).bounds()));
        }
        // On a layer of its own (#1305), a widget's panel hangs under the strip without it.
        if self.widget_visible() && self.host.float_layer(self.panel_id).is_none() {
            lowest = lowest.max(bottom(self.host.view(self.panel_id).bounds()));
        }
        if self.switcher.shown.is_some() && self.host.float_layer(self.switcher_id).is_none() {
            lowest = lowest.max(bottom(self.host.view(self.switcher_id).bounds()));
        }
        if self.indicator.any() && self.host.float_layer(self.indicator_id).is_none() {
            lowest = lowest.max(bottom(self.host.view(self.indicator_id).bounds()));
        }
        if cards {
            let view = self.host.view(self.banner_id);
            for (_, r) in self.banners.cards(view) {
                lowest = lowest.max(bottom(r));
            }
            if self.card_focus.is_some() || self.card_keyboard {
                lowest = lowest.max(bottom(view.bounds()));
            }
        }
        ((lowest + SHADOW_ROOM).ceil() as u32).clamp(HEIGHT, whole.max(HEIGHT))
    }
    /// The widget's panel on its own layer (#1305): where it hangs, its glass and its paint,
    /// moved with its appearing as on the bar.
    fn sync_panel_layer(&mut self, w: &mut Surface) {
        let shown = self.widget_visible() && !self.frame.locked && !self.frame.hidden;
        let view = self.host.view(self.panel_id);
        let bounds = self
            .widget_panel
            .as_ref()
            .map(|p| p.bounds(view))
            .filter(|_| shown);
        let rect = bounds.map(|b| {
            let (x, y) = ((b[0] - SHADOW_ROOM).max(0.), (b[1] - SHADOW_ROOM).max(0.));
            [
                x,
                y,
                b[0] + b[2] + SHADOW_ROOM - x,
                b[1] + b[3] + SHADOW_ROOM - y,
            ]
        });
        let input: Vec<[f64; 4]> = bounds.into_iter().collect();
        let reduce = self.frame.reduce_transparency;
        let glass = self.frame.tokens.as_ref().and_then(|tokens| {
            let (groups, states) = self.widget_panel.as_ref()?.glass(view, tokens, reduce);
            let pane = *groups.first()?.shapes.first()?;
            let base = crate::material::piece(tokens, "controlCenter", true, reduce, pane)?;
            Some(Material {
                shapes: vec![],
                groups,
                states,
                ..base
            })
        });
        let (Some(look), panel) = (self.look.as_mut(), &mut self.widget_panel) else {
            return;
        };
        self.cc.supply_cover(&self.frame.status, &mut look.glyphs);
        // No compositor glass: an opaque base of its own (D5).
        let fallback = (!self.root_material).then_some(look.window.tokens.dropdown.menu.background);
        let painted = self
            .host
            .sync_float(w, self.panel_id, rect, &input, glass, |view, c| {
                if let Some(p) = panel.as_mut() {
                    p.paint(view, c, &mut look.glyphs, fallback);
                }
                Ok(())
            });
        match painted {
            Ok(true) => {}
            // Both buffers busy: again on the next turn.
            Ok(false) => self.panel_due = true,
            Err(e) => eprintln!("nidara-shell: the bar's panel cannot be drawn: {e}"),
        }
    }

    /// The switcher as the hub and the clock have it: shown once its keys have been held a
    /// moment, on a layer of its own, and laid out again at each step. True when it changed.
    fn follow_switcher(&mut self, w: &mut Surface) -> bool {
        if self.look.is_none() || !self.switcher.follow(self.frame.switcher.as_ref()) {
            return false;
        }
        let shown = self.switcher.shown.is_some();
        if shown {
            // The keys are the switcher's now: what was open under the bar goes.
            self.dismiss_active_panel(w);
            if let Err(e) = self.host.float(w, self.switcher_id) {
                eprintln!("nidara-shell: the switcher stays on the bar: {e}");
            }
        } else {
            *self.host.view_mut(self.switcher_id) =
                nk::shell::HostView::new(crate::switcher::REGIONS);
        }
        self.host.show(self.switcher_id, shown);
        self.switcher_due = true;
        true
    }

    fn lay_switcher(&mut self, w: &mut Surface) {
        if let (Some(_), Some(look)) = (&self.switcher.shown, self.look.as_mut()) {
            let (output, scale) = ((self.width, f64::from(self.output_height)), w.scale());
            let view = self.host.view_mut(self.switcher_id);
            self.switcher.lay(view, w, look, output, scale);
            self.switcher_due = true;
        }
    }

    fn sync_switcher_layer(&mut self, w: &mut Surface) {
        let (Some(look), Some(tokens)) = (&self.look, &self.frame.tokens) else {
            return;
        };
        let view = self.host.view(self.switcher_id);
        let bounds = self.switcher.shown.is_some().then(|| view.bounds());
        let rect = bounds.map(|b| {
            let room = SHADOW_ROOM;
            [b[0] - room, b[1] - room, b[2] + 2. * room, b[3] + 2. * room]
        });
        let input: Vec<[f64; 4]> = bounds.into_iter().collect();
        let reduce = self.frame.reduce_transparency;
        let glass = self
            .switcher
            .glass(view, tokens, reduce)
            .and_then(|(groups, states)| {
                let pane = *groups.first()?.shapes.first()?;
                let base = crate::material::piece(tokens, "controlCenter", true, reduce, pane)?;
                Some(Material {
                    shapes: vec![],
                    groups,
                    states,
                    ..base
                })
            });
        let fallback = (!self.root_material).then_some(look.window.tokens.dropdown.menu.background);
        let panel = &mut self.switcher;
        let painted = self
            .host
            .sync_float(w, self.switcher_id, rect, &input, glass, |view, c| {
                panel.paint(view, c, fallback)
            });
        match painted {
            Ok(true) => {}
            Ok(false) => self.switcher_due = true,
            Err(e) => eprintln!("nidara-shell: the switcher cannot be drawn: {e}"),
        }
    }

    /// The indicator as the hub and the clock have it: shown at a change, gone a moment after
    /// the last one. True when there is something to lay out again.
    fn follow_indicator(&mut self, w: &mut Surface) -> bool {
        use crate::indicator::Panel;
        let Some(look) = &self.look else { return false };
        let reduced = look.appearance.reduced_motion;
        if self.frame.locked {
            let was = self.indicator.any();
            self.indicator.clear();
            self.indicator_on = false;
            self.indicator_appear = nk::Transition::new(nk::TransitionStyle::POP, false);
            self.host.show(self.indicator_id, false);
            return was;
        }
        let mut changed = self.indicator.follow(self.frame.indicator.as_ref());
        let on = self.indicator.any() && Panel::left(self.frame.indicator.as_ref()).is_some();
        if on != self.indicator_on {
            if on && let Err(e) = self.host.float(w, self.indicator_id) {
                eprintln!("nidara-shell: the indicator stays on the bar: {e}");
            }
            self.indicator_on = on;
            self.indicator_appear.set(on, Instant::now(), reduced);
            self.host.show(self.indicator_id, on);
            changed = true;
        }
        if !on && self.indicator.any() && !self.indicator_appear.visible(Instant::now()) {
            self.indicator.clear();
            changed = true;
        }
        self.indicator_due |= changed;
        changed
    }

    /// Where it hangs from: under the middle of the bar, or of the overview's strip.
    fn indicator_at(&self) -> (f64, f64) {
        let top = if self.overview.is_open() {
            let strip = self.host.view(self.strip_id).bounds();
            strip[1] + strip[3] + m::MENU_TOP - m::BAR_H
        } else {
            m::MENU_TOP
        };
        (self.width / 2., top)
    }

    fn lay_indicator(&mut self, scale: f64) {
        let at = self.indicator_at();
        if let (true, Some(look)) = (self.indicator.any(), self.look.as_mut()) {
            let view = self.host.view_mut(self.indicator_id);
            self.indicator.lay(view, look, at, self.width, scale);
            self.indicator_due = true;
        }
    }

    fn sync_indicator_layer(&mut self, w: &mut Surface) {
        let (Some(look), Some(tokens)) = (&self.look, &self.frame.tokens) else {
            return;
        };
        let view = self.host.view(self.indicator_id);
        let rect = self.indicator.any().then(|| {
            let (b, room) = (view.bounds(), SHADOW_ROOM);
            let y = (b[1] - room).max(0.);
            [b[0] - room, y, b[2] + 2. * room, b[1] + b[3] + room - y]
        });
        let reduce = self.frame.reduce_transparency;
        let glass = self
            .indicator
            .glass(view, tokens, reduce)
            .and_then(|(groups, states)| {
                let pane = *groups.first()?.shapes.first()?;
                let base = crate::material::piece(tokens, "controlCenter", true, reduce, pane)?;
                Some(Material {
                    shapes: vec![],
                    groups,
                    states,
                    ..base
                })
            });
        let fallback = (!self.root_material).then_some(look.window.tokens.dropdown.menu.background);
        let panel = &mut self.indicator;
        // It takes no input: a press on it is the window's under it.
        let painted = self
            .host
            .sync_float(w, self.indicator_id, rect, &[], glass, |view, c| {
                panel.paint(view, c, fallback)
            });
        match painted {
            Ok(true) => {}
            Ok(false) => self.indicator_due = true,
            Err(e) => eprintln!("nidara-shell: the indicator cannot be drawn: {e}"),
        }
    }

    /// The window chosen in the switcher with the pointer or by a reader.
    fn switcher_act(&mut self, a: Option<nk::Activated>) {
        if let (Some(s), Some(a)) = (&self.switcher.shown, a)
            && let Some(id) = crate::switcher::chosen(s, &a)
        {
            let _ = self
                .requests
                .send(crate::hub::Request::Switch { id, epoch: s.epoch });
        }
    }

    fn sync_surface(&mut self, w: &mut Surface) {
        let banners = !self
            .banners
            .cards(self.host.view(self.banner_id))
            .is_empty()
            && !self.frame.locked;
        let focus = self.card_focus.is_some() || self.card_keyboard;
        let open = self.cc_visible() || self.nc_visible() || self.widget_visible();
        let overview = self.overview.visible(Instant::now());
        let over = self.switcher.shown.is_some() || self.indicator.any();
        let height = if open || banners || focus || overview || over {
            self.reach(banners || focus, w.capabilities().focus_grab)
        } else {
            HEIGHT
        };
        let mut placement = placement(height, open);
        if focus || self.nc_open() || self.cc.editor.active || (self.cc_keyboard && self.cc_open())
        {
            placement.keyboard = KeyboardMode::Exclusive;
        }
        // Over a fullscreen window too.
        let level = if banners || overview || self.nc_open() || over {
            ShellSurfaceLevel::Overlay
        } else {
            ShellSurfaceLevel::Top
        };
        let mode = (placement, level);
        if self.surface_mode != Some(mode) {
            if let Err(e) = w.set_shell_surface_placement(placement) {
                eprintln!("nidara-shell: banner surface: {e}");
            }
            if let Err(e) = w.set_shell_surface_level(level) {
                eprintln!("nidara-shell: banner stacking: {e}");
            }
            self.surface_mode = Some(mode);
        }
    }

    /// Only the glass takes input; nothing at all while hidden. While a panel is open the
    /// surface holds the focus grab (VIEW.md, "The focus grab: the host holds it"): the
    /// keyboard comes to it, and a press outside its glass ends the grab — which closes the
    /// panel (`Event::FocusGrabCleared`) and reaches the window it landed on. So the input
    /// stays the glass: the strip, the open panel, the cards over it. The editor still takes
    /// the whole surface (a tile is dropped anywhere), and so does a compositor without the
    /// grab, which has no other way to tell the bar of a press outside.
    fn sync_input(&mut self, w: &mut Surface) {
        const WHOLE: [i32; 4] = [-1; 4];
        self.sync_views();
        let panel = self.host.transient();
        let grab = self.host.sync_grab(w);
        let glass = |r: [f64; 4]| {
            [
                r[0] as i32,
                r[1] as i32,
                r[2].ceil() as i32,
                r[3].ceil() as i32,
            ]
        };
        let input: Vec<[i32; 4]> = if self.frame.locked {
            vec![]
        } else if panel && (!grab || self.cc.editor.active) {
            vec![WHOLE]
        } else {
            // What the host's views take the pointer on: the row's capsules, the banners'
            // cards, an open panel. The Control Center's view is only its grid; its panel,
            // with Edit, is the editor's.
            let mut input = self.host.input_region();
            if self.cc_open() {
                input.push(glass(self.cc.panel()));
            }
            input
        };
        if input != self.input {
            let region = (input != [WHOLE]).then_some(&input[..]);
            if let Err(e) = w.set_input_region(region) {
                eprintln!("nidara-shell: the bar's input region: {e}");
            }
            self.input = input;
        }
    }

    /// The whole of a text that shows cut, in the row or in any of its panels.
    fn sync_tooltip(&mut self, w: &mut Surface) {
        let Some(look) = self.look.as_mut() else {
            return;
        };
        let now = Instant::now();
        // What is still arriving or leaving says nothing yet.
        let moving = self.cc_appear.moving(now)
            || self.panel_appear.moving(now)
            || self.nc_appear.moving(now)
            || self.overview.moving(now);
        let id = self.host.tooltip_view().unwrap_or(self.row_id);
        let allowed = !moving
            && !self.frame.hidden
            && self.menu.is_none()
            && (id != self.titles_id || self.overview.settled());
        self.host
            .sync_tooltip(w, id, allowed, &look.window, &mut look.text);
    }

    /// Draw the open menu for what Hyalo configured, when anything changed.
    fn sync_popup(&mut self, w: &mut Surface) {
        if let (Some(list), Some(look)) = (self.host.list_mut(), self.look.as_mut()) {
            match list.paint(w, &look.window, &mut look.text, Some(&mut look.glyphs)) {
                Ok(true) => self.publish_semantics(w),
                Ok(false) => {}
                Err(e) => {
                    eprintln!("nidara-shell: the bar's list cannot be drawn: {e}");
                    self.host.close_list(w, false);
                }
            }
        }
        let (Some(menu), Some(look)) = (held_menu(&mut self.host), self.look.as_mut()) else {
            return;
        };
        match menu.paint(w, &look.window, &mut look.text, Some(&mut look.glyphs)) {
            Ok(true) => self.publish_semantics(w),
            Ok(false) => {}
            Err(e) => {
                eprintln!("nidara-shell: the bar's menu cannot be drawn: {e}");
                self.dismiss_panel(BarPanel::Menu, w);
            }
        }
    }

    fn close_popup(&mut self, w: &mut Surface) {
        self.app_menu = None;
        if self.menu.take().is_some() {
            self.host.close_held(w);
            w.redraw();
        }
    }

    fn cc_open(&self) -> bool {
        self.transients.as_ref() == Some(&BarPanel::ControlCenter)
    }

    /// Which of the host's views take the pointer now: the centre when open, the control
    /// centre's view (its grid or a detail page) when it is open with no edit mode over it,
    /// the grid seen through the editor's viewport.
    fn sync_views(&mut self) {
        self.host
            .show(self.row_id, !self.frame.hidden && !self.frame.locked);
        self.host.show(self.nc_id, self.nc_open());
        self.host.show(self.panel_id, self.widget_open());
        self.host
            .show(self.cc_id, self.cc_open() && self.cc.view_shown());
        self.host.clip(self.cc_id, self.cc.view_clip());
        self.host
            .show(self.switcher_id, self.switcher.shown.is_some());
        self.host.show(self.indicator_id, self.indicator_on);
        let overview = self.overview.is_open() && !self.frame.hidden;
        self.host.show(self.strip_id, overview);
        // Between desktops they are gone: shown with no motion is drawn whole.
        self.host
            .show(self.titles_id, overview && self.overview.titles.open());
        self.host
            .show(self.close_id, overview && self.overview.closes());
        self.host.show(self.mode_id, overview);
        // Open, the host's grab is held for them; the lock closes what was open.
        let open = !self.frame.locked;
        self.host.set_transient(self.cc_id, open && self.cc_open());
        self.host.set_transient(self.nc_id, open && self.nc_open());
        self.host
            .set_transient(self.panel_id, open && self.widget_open());
    }

    fn nc_open(&self) -> bool {
        self.transients.as_ref() == Some(&BarPanel::Notifications)
    }

    fn widget_open(&self) -> bool {
        self.transients.as_ref() == Some(&BarPanel::Widget) && self.widget_panel.is_some()
    }
    /// A widget's panel drawn: open, or still going.
    fn widget_visible(&self) -> bool {
        self.widget_panel.is_some()
            && (self.widget_open() || self.panel_appear.visible(std::time::Instant::now()))
    }
    /// Where a widget's panel grows from as it appears: its capsule.
    fn widget_pivot(&self) -> (f64, f64) {
        self.widget_panel.as_ref().map_or((0., 0.), |p| p.under)
    }

    /// A widget's own panel under its capsule (#1305). Its capsule again closes it; another
    /// capsule, the Control Center's or the clock's takes its place.
    fn toggle_widget_panel(&mut self, which: crate::bar_panel::Which, item: Item, w: &mut Surface) {
        if self.widget_open() && self.widget_panel.as_ref().is_some_and(|p| p.which == which) {
            self.dismiss_panel(BarPanel::Widget, w);
            return;
        }
        if self.frame.hidden {
            return;
        }
        let Some(&(_, r)) = self.layout.items.iter().find(|(i, _)| *i == item) else {
            return;
        };
        // Where the bar's menus hang, with their corner: every panel of the bar's is one shape.
        let under = (r[0] + r[2] / 2., m::MENU_TOP);
        // Another widget's panel goes at once: this one is new, not that one moving.
        *self.host.view_mut(self.panel_id) = nk::shell::HostView::new(crate::bar_panel::REGIONS);
        self.panel_generation += 1;
        let mut panel = crate::bar_panel::Panel::new(which, under, self.panel_generation);
        panel.max_height = self.output_height as f64;
        self.widget_panel = Some(panel);
        // Its own surface, a layer of the bar's (#1305): the bar does not grow down to it.
        if let Err(e) = self.host.float(w, self.panel_id) {
            eprintln!("nidara-shell: the bar's panel stays on the bar: {e}");
        }
        self.activate_panel(BarPanel::Widget, w);
        let reduced = self
            .look
            .as_ref()
            .is_some_and(|l| l.appearance.reduced_motion);
        self.panel_appear
            .set(true, std::time::Instant::now(), reduced);
        if let Some(page) = which.page() {
            for asked in crate::cc::detail::on_open(page, &self.frame.status) {
                self.widget_write(
                    WIDGET_WRITES | self.panel_generation,
                    crate::cc::Act::Detail(asked),
                );
            }
        }
        self.refresh(w);
    }

    /// What a widget's panel asked for, written as the Control Center's own writes are, on
    /// their lane, answered to this panel only. A row that connects carries an activation
    /// token made from the input that chose it (`serial`).
    fn widget_input(
        &mut self,
        act: Option<crate::bar_panel::Act>,
        serial: Option<u32>,
        w: &mut Surface,
    ) {
        use crate::bar_panel::Act as P;
        let Some(act) = act else {
            return;
        };
        let version = WIDGET_WRITES | self.panel_generation;
        let act = match act {
            P::Volume(v) => crate::cc::Act::Volume(v),
            P::Mute(on) => crate::cc::Act::Mute(on),
            P::Page(action) => {
                if let Some(app) = action.raises()
                    && let Some(serial) = serial
                    && let Ok(request) = w.request_activation_token(serial, Some(app))
                {
                    self.cc_tokens.insert(request, (version, action));
                    return;
                }
                crate::cc::Act::Detail(action)
            }
        };
        let leaves = matches!(&act, crate::cc::Act::Detail(a) if a.opens_settings());
        self.widget_write(version, act);
        if leaves {
            self.dismiss_panel(BarPanel::Widget, w);
            return;
        }
        // A switch shows what was asked for until its service says so.
        self.refresh(w);
    }
    fn widget_write(&mut self, version: u64, act: crate::cc::Act) {
        if self.cc_writer.is_none() {
            self.cc_writer = self
                .bus
                .clone()
                .map(|conn| crate::cc::Writer::new(conn, self.waker.clone()));
        }
        match &self.cc_writer {
            Some(writer) => writer.send(version, act),
            None => eprintln!("nidara-shell: no session bus for the bar panel's {act:?}"),
        }
    }

    fn activate_panel(&mut self, next: BarPanel, w: &mut Surface) {
        if self.overview.is_open() {
            // A panel opens over the desktop, not over its overview.
            let _ = std::thread::Builder::new().spawn(crate::hyalo::close_overview);
        }
        let previous = self.transients.replace(next);
        if let Some(previous) = previous.filter(|previous| *previous != next) {
            self.retire_panel(previous, w);
        }
    }

    fn dismiss_panel(&mut self, panel: BarPanel, w: &mut Surface) {
        if self.transients.as_ref() == Some(&panel) {
            self.dismiss_active_panel(w);
        }
    }

    fn dismiss_active_panel(&mut self, w: &mut Surface) {
        if let Some(panel) = self.transients.take() {
            self.retire_panel(panel, w);
            self.refresh(w);
        }
    }

    fn retire_panel(&mut self, panel: BarPanel, w: &mut Surface) {
        match panel {
            BarPanel::ControlCenter => self.set_cc_open(false),
            BarPanel::Widget => {
                let reduced = self
                    .look
                    .as_ref()
                    .is_some_and(|l| l.appearance.reduced_motion);
                self.panel_appear
                    .set(false, std::time::Instant::now(), reduced);
                // Closing under a held pointer: nothing the panel held acts.
                self.host.show(self.panel_id, false);
                if !self.panel_appear.visible(std::time::Instant::now()) {
                    self.widget_panel = None;
                }
            }
            BarPanel::Notifications => {
                self.nc_closed(w);
                let _ = self.requests.send(crate::hub::Request::CloseNc);
            }
            BarPanel::Menu => {
                self.close_popup(w);
                self.end_tray_menu();
            }
        }
    }

    /// A menu under an item: the system menu or its confirmation under the mark, a tray
    /// item's under its icon.
    fn open_menu(
        &mut self,
        w: &mut Surface,
        rows: Vec<crate::menu::Row>,
        serial: Option<u32>,
        under: Item,
    ) -> bool {
        if self.look.as_mut().is_some_and(Look::refresh) {
            self.refresh(w);
        }
        // No pointer: a menu hangs under the icon that opened it, centred on it, and keeps the
        // gap the capsules keep from the output's edges (#1305).
        let Some(&(_, r)) = self.layout.items.iter().find(|(i, _)| *i == under) else {
            return false;
        };
        self.close_popup(w);
        let Some(look) = self.look.as_mut() else {
            return false;
        };
        self.popups += 1;
        let opened = Popup::open(
            w,
            look,
            crate::popup::Request {
                rows: &rows,
                title: &match (under, &self.frame.app) {
                    (Item::Title, Some(w)) => w.app.clone(),
                    (Item::Logo, _) => crate::i18n::text("settings.about.group.system"),
                    _ => crate::i18n::text("shell.bar.tray"),
                },
                anchor: None,
                rect: [
                    r[0].round() as i32,
                    m::MENU_TOP as i32 - 1,
                    r[2].round() as i32,
                    1,
                ],
                side: nk_wayland::PopupSide::BelowCentered,
                serial,
                keyboard: serial.is_none(),
                ordinal: self.popups,
                pointer: false,
                align_end: false,
                room: Some((
                    m::MARGIN.round() as i32,
                    (self.width - m::MARGIN).round() as i32,
                )),
            },
        );
        match opened {
            Ok((p, menu)) => {
                self.host.hold(w, nk::shell::Held::Menu(menu));
                self.menu = Some(p);
                self.activate_panel(BarPanel::Menu, w);
                self.refresh(w);
                true
            }
            Err(e) => {
                eprintln!("nidara-shell: the bar's menu did not open: {e}");
                self.dismiss_panel(BarPanel::Menu, w);
                false
            }
        }
    }

    fn popup_outcome(&mut self, w: &mut Surface, outcome: Result<Outcome, String>) {
        match outcome {
            Ok(Outcome::None) => {}
            Ok(Outcome::Closed) => self.dismiss_panel(BarPanel::Menu, w),
            Ok(Outcome::Chosen(Command::Desktops, serial)) => {
                // The desktops open in the menu's place, for the window it was opened for.
                if let Some(app) = self.app_menu.clone() {
                    let rows = crate::menu::desktops_menu(&app, m::WORKSPACES);
                    if self.open_menu(w, rows, serial, Item::Title) {
                        self.app_menu = Some(app);
                    }
                }
            }
            Ok(Outcome::Chosen(command, serial)) => {
                // A submenu uses this menu's session and interaction until its rows are ready.
                if !matches!(&command, Command::Tray { submenu: true, .. }) {
                    self.transients.take();
                    self.close_popup(w);
                }
                self.choose(command, serial, w);
                self.publish_semantics(w);
            }
            Err(e) => {
                eprintln!("nidara-shell: the bar's menu failed: {e}");
                self.dismiss_panel(BarPanel::Menu, w);
            }
        }
    }

    /// A tray call on a worker of the bar's own; a menu level it reads comes back with a
    /// wake.
    fn tray_job(
        &self,
        f: impl FnOnce(&zbus::blocking::Connection) -> Result<Option<TrayReply>, String>
        + Send
        + 'static,
    ) {
        let Some(conn) = self.bus.clone() else {
            return;
        };
        let (tx, waker) = (self.tray_replies.0.clone(), self.waker.clone());
        let _ = std::thread::Builder::new()
            .name("bar-tray".into())
            .spawn(move || match f(&conn) {
                Ok(Some(reply)) => {
                    if tx.send(reply).is_ok() {
                        let _ = waker.wake();
                    }
                }
                Ok(None) => {}
                Err(e) => eprintln!("nidara-shell: tray: {e}"),
            });
    }

    /// The open tray menu's session ends: Tray1 forgets it.
    fn end_tray_menu(&mut self) {
        if let Some((token, _)) = self.tray_menu.take() {
            self.tray_job(move |c| crate::tray::close_menu(c, &token).map(|_| None));
        }
    }

    /// An item's place as a global logical point: the middle of its bottom edge.
    fn global(&self, item: Item) -> (i32, i32) {
        let b = self
            .layout
            .items
            .iter()
            .find(|(i, _)| *i == item)
            .map_or([0.; 4], |(_, b)| *b);
        (
            self.origin.0 + (b[0] + b[2] / 2.).round() as i32,
            self.origin.1 + (b[1] + b[3]).round() as i32,
        )
    }

    /// A tray item's click: left raises or activates (or opens an item that is only a
    /// menu), right opens its menu, middle is its secondary action.
    fn tray_click(&mut self, index: usize, button: u32, serial: Option<u32>, w: &mut Surface) {
        let Some(item) = self.frame.tray.get(index).cloned() else {
            return;
        };
        let at = self.global(Item::Tray(index));
        let menu = match button {
            LEFT_BUTTON => item.item_is_menu && item.menu,
            RIGHT_BUTTON => item.menu,
            _ => false,
        };
        if menu {
            let open = self.tray_menu.as_ref().is_some_and(|(_, i)| *i == index);
            if open {
                self.dismiss_panel(BarPanel::Menu, w);
            } else {
                let request = self.transients.request_open();
                self.tray_job(move |c| {
                    Ok(Some(TrayReply {
                        request,
                        item: index,
                        serial,
                        owns_session: true,
                        menu: crate::tray::open_menu(c, &item),
                    }))
                });
            }
            return;
        }
        match button {
            LEFT_BUTTON => {
                let _ = self
                    .requests
                    .send(crate::hub::Request::TrayActivate { item, at });
            }
            RIGHT_BUTTON => self
                .tray_job(move |c| crate::tray::point(c, "ContextMenu", &item, at).map(|_| None)),
            _ => self.tray_job(move |c| {
                crate::tray::point(c, "SecondaryActivate", &item, at).map(|_| None)
            }),
        }
    }

    /// A wheel over a tray item: the app's own scroll (a volume, a page).
    fn tray_scroll(&self, delta: f64, horizontal: bool) {
        let Some(Item::Tray(i)) = self.item_hovered() else {
            return;
        };
        let Some(item) = self.frame.tray.get(i).cloned() else {
            return;
        };
        let steps = delta.round() as i32;
        if steps != 0 {
            self.tray_job(move |c| crate::tray::scroll(c, &item, steps, horizontal).map(|_| None));
        }
    }

    /// Menu levels read since: each opens under its item, in the open session's place.
    fn tray_replies(&mut self, w: &mut Surface) {
        let replies: Vec<TrayReply> = self.tray_replies.1.try_iter().collect();
        for reply in replies {
            let current = self.transients.accepts(reply.request);
            let (token, revision, entries) = match reply.menu {
                Ok(menu) => menu,
                Err(error) => {
                    if current {
                        self.transients.cancel_open();
                        eprintln!("nidara-shell: tray: {error}");
                    }
                    continue;
                }
            };
            let same_session = self.tray_menu.as_ref().is_some_and(|(t, _)| *t == token);
            if !current || !self.frame.tray_visible(reply.item) || self.frame.hidden {
                if reply.owns_session {
                    self.tray_job(move |c| crate::tray::close_menu(c, &token).map(|_| None));
                }
                continue;
            }
            if !same_session {
                self.end_tray_menu();
            }
            let rows = crate::tray::rows_of(&entries, &token, revision);
            self.tray_menu = Some((token, reply.item));
            if !self.open_menu(w, rows, reply.serial, Item::Tray(reply.item)) {
                self.end_tray_menu();
            }
        }
    }

    fn choose(&mut self, command: Command, serial: Option<u32>, w: &mut Surface) {
        match command {
            Command::System {
                action,
                confirmed: false,
            } if action.asks() => {
                let target = Some(nk_platform::SESSION_PROMPT_APP_ID);
                let token = match serial {
                    Some(serial) => w.request_activation_token(serial, target),
                    None => w.request_focused_activation_token(target),
                };
                match token {
                    Ok(request) => self.pending = Some((request, command)),
                    Err(_) => self.send(command, None),
                }
            }
            Command::System {
                action: action @ (System::Settings | System::About),
                ..
            } => {
                let app_id = match action {
                    System::About => "nidara-about",
                    _ => "nidara-settings",
                };
                if let Some(serial) = serial
                    && let Ok(t) = w.request_activation_token(serial, Some(app_id))
                {
                    self.pending = Some((t, command));
                } else {
                    self.send(command, None);
                }
            }
            Command::System { .. } => self.send(command, None),
            Command::Tray {
                token,
                revision,
                id,
                submenu,
            } => {
                let Some(item) = self.tray_menu.as_ref().map(|(_, i)| *i) else {
                    return;
                };
                if submenu {
                    // The submenu opens in its parent's place, in the same session.
                    let request = self.transients.request_open();
                    self.tray_job(move |c| {
                        let menu = crate::tray::read_menu(c, &token, id)
                            .map(|(revision, rows)| (token, revision, rows));
                        Ok(Some(TrayReply {
                            request,
                            item,
                            serial,
                            owns_session: false,
                            menu,
                        }))
                    });
                } else {
                    self.tray_menu = None;
                    self.tray_job(move |c| {
                        let clicked = crate::tray::clicked(c, &token, revision, id);
                        let _ = crate::tray::close_menu(c, &token);
                        clicked.map(|_| None)
                    });
                }
            }
            Command::AppSettings(_) => {
                if let Some(serial) = serial
                    && let Ok(t) = w.request_activation_token(serial, Some("nidara-settings"))
                {
                    self.pending = Some((t, command));
                } else {
                    self.send(command, None);
                }
            }
            Command::Window { .. } | Command::CloseAll(_) | Command::MoveTo { .. } => {
                self.send(command, None)
            }
            _ => {}
        }
    }

    fn send(&self, command: Command, token: Option<String>) {
        let _ = self
            .requests
            .send(crate::hub::Request::Menu { command, token });
    }

    fn click(&mut self, item: Item, serial: Option<u32>, w: &mut Surface) {
        let opens_panel = match item {
            Item::Logo | Item::Title | Item::ControlCenter | Item::Clock => true,
            item if item.own_panel().is_some() => true,
            Item::Tray(i) => self
                .frame
                .tray
                .get(i)
                .is_some_and(|item| item.item_is_menu && item.menu),
            _ => false,
        };
        if !opens_panel {
            self.dismiss_active_panel(w);
        }
        match item {
            Item::Logo => {
                let system =
                    self.menu.is_some() && self.tray_menu.is_none() && self.app_menu.is_none();
                if system {
                    self.dismiss_panel(BarPanel::Menu, w);
                } else {
                    self.end_tray_menu();
                    let rows = crate::menu::system_menu(self.frame.can_settings);
                    self.open_menu(w, rows, serial, Item::Logo);
                }
            }
            Item::Title => {
                if self.menu.is_some() && self.app_menu.is_some() {
                    self.dismiss_panel(BarPanel::Menu, w);
                } else if let Some(app) = self.frame.app.clone() {
                    self.end_tray_menu();
                    let rows = crate::menu::window_menu(&app, self.frame.can_settings);
                    if self.open_menu(w, rows, serial, Item::Title) {
                        self.app_menu = Some(app);
                    }
                }
            }
            // The dots open the desktops' overview, which Hyalo draws (#1105).
            Item::Island(crate::island::Activity::Desktops) => crate::hyalo::toggle_overview(),
            Item::Chip(a) => self.pick_chip(a, w),
            Item::Tray(i) => self.tray_click(i, LEFT_BUTTON, serial, w),
            Item::Widget(Widget::Focus) => {
                let on = !self.frame.status.dnd;
                let _ = std::thread::Builder::new()
                    .name("dnd".into())
                    .spawn(move || {
                        if let Err(e) = crate::prefs::set_dnd(on) {
                            eprintln!("nidara-shell: Do Not Disturb: {e}");
                        }
                    });
            }
            item if let Some(which) = item.own_panel() => {
                self.toggle_widget_panel(which, item, w);
            }
            Item::ControlCenter => self.toggle_cc(w),
            Item::Clock => self.toggle_nc(w),
            other => eprintln!("nidara-shell: the bar's {other:?} opens nothing yet"),
        }
    }

    /// The Control Center opens over the output and closes back to the strip.
    fn toggle_cc(&mut self, w: &mut Surface) {
        if self.cc_open() {
            self.dismiss_panel(BarPanel::ControlCenter, w);
        } else if !self.frame.hidden {
            let remote_nc = self.frame.nc_active && !self.nc_open();
            self.activate_panel(BarPanel::ControlCenter, w);
            if remote_nc {
                let _ = self.requests.send(crate::hub::Request::CloseNc);
            }
            self.set_cc_open(true);
            self.refresh(w);
        }
    }

    fn set_cc_open(&mut self, open: bool) {
        let reduced = self
            .look
            .as_ref()
            .is_some_and(|l| l.appearance.reduced_motion);
        self.cc_appear.set(open, std::time::Instant::now(), reduced);
        // Closing under a held pointer: nothing the grid held acts.
        self.host.show(self.cc_id, false);
        if !open {
            self.cc_keyboard = false;
            self.cc.back_by(self.host.view_mut(self.cc_id), false);
            self.cc.editor.close();
        }
        let _ = self.requests.send(crate::hub::Request::NotificationPanel {
            output: self.name.clone(),
            open,
        });
    }

    /// The centre's rect: its cards' right edge where the panels end, its scroll bar's lane
    /// past it, from under the bar's capsules to the output's foot.
    fn relayout_nc_view(&mut self, scale: f64) {
        let visible = self.nc_visible();
        let right = self.panel_right();
        let Some(look) = self.look.as_mut() else {
            return;
        };
        if !visible {
            self.nc_view.close(self.host.view_mut(self.nc_id));
            return;
        }
        let w = crate::notification_card::WIDTH.min((right - 4.).max(1.));
        let x = right - w;
        let y = crate::barmodel::TOP + crate::barmodel::CAPSULE_H + crate::cc::HANG;
        let cards = [x, y, w, (self.output_height as f64 - y - 4.).max(1.)];
        self.nc_view.refresh(
            self.host.view_mut(self.nc_id),
            look,
            self.frame.history.clone(),
            &crate::i18n::text(&self.frame.nc_error),
            self.nc.0,
            cards,
            self.width,
            scale,
        );
    }
    /// What an activation in the centre asks for.
    fn nc_view_act(&mut self, a: nk::Activated, serial: Option<u32>, w: &mut Surface) {
        let Some(act) = self.nc_view.activated(self.host.view_mut(self.nc_id), &a) else {
            return;
        };
        match act {
            crate::nc_view::Act::Card(instance, content, target) => {
                self.card_activate(instance, content, target, serial, w)
            }
            crate::nc_view::Act::Nc(target) => self.nc_act(target, w),
            crate::nc_view::Act::Rebuild => self.refresh(w),
            crate::nc_view::Act::Motion => {
                self.nc_view_tick(w);
                w.redraw();
            }
        }
    }
    /// Drawn: open, or still going.
    fn cc_visible(&self) -> bool {
        self.cc_open() || self.cc_appear.visible(std::time::Instant::now())
    }
    /// The point the Control Center and the notification centre hang from, which they grow
    /// from as they appear: under the bar, at their right edge.
    fn panel_pivot(&self) -> (f64, f64) {
        (self.panel_right(), f64::from(HEIGHT))
    }
    /// The centre drawn: open, or still going.
    fn nc_visible(&self) -> bool {
        self.nc_open() || self.nc_appear.visible(std::time::Instant::now())
    }
    /// The centre follows `nc_open`, wherever it was changed (the hub, the lock, its button).
    fn nc_sync_appear(&mut self) {
        let reduced = self
            .look
            .as_ref()
            .is_some_and(|l| l.appearance.reduced_motion);
        self.nc_appear
            .set(self.nc_open(), std::time::Instant::now(), reduced);
    }
    /// Whether the CC's open detail page still moves: a switch sliding (VIEW.md §12.6).
    fn cc_detail_animating(&self) -> bool {
        self.cc_open()
            && self
                .cc
                .detail
                .as_ref()
                .is_some_and(|d| d.animating(self.host.view(self.cc_id)))
    }
    /// Advances the centre's motion; what a finished swipe or cascade asks for is acted on.
    fn nc_view_tick(&mut self, w: &mut Surface) {
        let Some(look) = self.look.as_mut() else {
            return;
        };
        let ticked = self
            .nc_view
            .tick(self.host.view_mut(self.nc_id), &mut look.text);
        if self.nc_view.stale(self.host.view(self.nc_id)) {
            // Scrolled past the rows it built: the view is built again around the window.
            self.refresh(w);
        }
        let Some(t) = ticked else {
            return;
        };
        w.redraw();
        if !t.animating {
            // What was still unrolling was nothing to a reader when the tree went out.
            self.publish_semantics(w);
        }
        for a in t.activated {
            self.nc_view_act(a, None, w);
        }
    }
    fn nc_view_key(&mut self, key: &nk_wayland::Key, w: &mut Surface) {
        use nk::shell::KeyInput as K;
        let input = match key.sym {
            0xff09 if key.shift => K::ShiftTab,
            0xff09 => K::Tab,
            0xfe20 => K::ShiftTab,
            0xff0d | 0xff8d | 0x20 => K::Activate,
            0xff55 => K::PageUp,
            0xff56 => K::PageDown,
            0xff50 if key.ctrl => K::Home,
            0xff57 if key.ctrl => K::End,
            _ => return,
        };
        let activated = self.nc_view.key(self.host.view_mut(self.nc_id), input);
        self.nc_view_tick(w);
        w.redraw();
        self.publish_semantics(w);
        if let Some(a) = activated {
            self.nc_view_act(a, key.serial, w);
        }
    }
    fn toggle_nc(&mut self, w: &mut Surface) {
        if self.frame.locked {
            return;
        }
        if self.nc_open() {
            self.dismiss_panel(BarPanel::Notifications, w);
        } else {
            // The hub confirms the chosen output before the panel takes interaction.
            self.transients.cancel_open();
            let _ = self.requests.send(crate::hub::Request::ToggleNc {
                output: Some(self.name.clone()),
            });
        }
    }

    fn nc_closed(&mut self, w: &mut Surface) {
        self.card_keyboard = false;
        self.banners.blur(self.host.view_mut(self.banner_id));
        if self.card_pending.as_ref().is_some_and(|p| p.1 >= 1 << 32)
            && let Some((request, _, _, _)) = self.card_pending.take()
        {
            w.cancel_activation_token(request);
        }
        if self.card_focus.as_ref().is_some_and(|p| p.0 >= 1 << 32) {
            self.card_focus = None;
        }
        // Carry out a clear that was still flinging its cards.
        if let Some(target) = self.nc_view.close(self.host.view_mut(self.nc_id)) {
            self.nc_act(target, w);
        }
    }
    fn nc_act(&mut self, target: crate::nc::Target, w: &mut Surface) {
        if let Some(group) = self.nc.change(&target) {
            crate::icon_metrics::emit(
                "nc-clear-request",
                serde_json::json!({"view":self.nc_generation}),
            );
            let _ = self.requests.send(crate::hub::Request::NotificationBulk {
                view: self.nc_generation,
                group,
            });
        }
        self.refresh(w);
    }
    fn nc_key(&mut self, key: &nk_wayland::Key, w: &mut Surface) {
        if key.sym == ESCAPE {
            self.toggle_nc(w);
            return;
        }
        self.nc_view_key(key, w);
    }
    fn cc_act_from_input(&mut self, act: crate::cc::Act, serial: Option<u32>, w: &mut Surface) {
        if let crate::cc::Act::Detail(action) = &act
            && let Some(app) = action.raises()
            && let Some(serial) = serial
            && let Ok(request) = w.request_activation_token(serial, Some(app))
        {
            self.cc_tokens
                .insert(request, (self.cc.view_id(), action.clone()));
        } else {
            self.act(act, w);
        }
    }

    fn cc_token(
        &mut self,
        request: nk_wayland::TokenRequest,
        token: Option<nk_wayland::ActivationToken>,
        w: &mut Surface,
    ) -> bool {
        let Some((view, action)) = self.cc_tokens.remove(&request) else {
            return false;
        };
        if view == WIDGET_WRITES | self.panel_generation && self.widget_open() && !self.frame.locked
        {
            let action = match token {
                Some(token) => crate::cc::detail::Action::WithActivation {
                    action: Box::new(action),
                    token,
                },
                None => action,
            };
            let leaves = action.opens_settings();
            self.widget_write(view, crate::cc::Act::Detail(action));
            if leaves {
                self.dismiss_panel(BarPanel::Widget, w);
            } else {
                self.refresh(w);
            }
            return true;
        }
        if self.cc_open() && view == self.cc.view_id() && !self.frame.locked {
            let action = match token {
                Some(token) => crate::cc::detail::Action::WithActivation {
                    action: Box::new(action),
                    token,
                },
                None => action,
            };
            self.act(crate::cc::Act::Detail(action), w);
        }
        true
    }

    /// A Control Center act, to its service off the bar's thread.
    fn act(&mut self, act: crate::cc::Act, w: &mut Surface) {
        match act {
            crate::cc::Act::OpenDetail(page) => {
                if self.cc.detail.as_ref().is_some_and(|d| d.page == page) {
                    return;
                }
                self.cc.open_detail(
                    self.host.view_mut(self.cc_id),
                    page,
                    &self.frame.status,
                    self.look.as_mut(),
                );
                for asked in crate::cc::detail::on_open(page, &self.frame.status) {
                    self.widget_write(self.cc.view_id(), crate::cc::Act::Detail(asked));
                }
                return;
            }
            crate::cc::Act::Detail(crate::cc::detail::Action::Back) => {
                self.cc.back(self.host.view_mut(self.cc_id));
                return;
            }
            crate::cc::Act::Detail(crate::cc::detail::Action::Capture) => {
                let job = crate::capture::Job::Screenshot {
                    copy: false,
                    panel: true,
                };
                if let Err(e) = crate::capture::send(job) {
                    eprintln!("nidara-shell: capture: {e}");
                    if let Some(d) = &mut self.cc.detail {
                        d.error = e;
                    }
                } else if self.cc_open() {
                    self.toggle_cc(w);
                }
                return;
            }
            crate::cc::Act::Detail(crate::cc::detail::Action::Record { audio }) => {
                let job = crate::capture::Job::Record { audio };
                if let Err(e) = crate::capture::send(job) {
                    eprintln!("nidara-shell: capture: {e}");
                    if let Some(d) = &mut self.cc.detail {
                        d.error = e;
                    }
                } else if self.cc_open() {
                    self.toggle_cc(w);
                }
                return;
            }
            crate::cc::Act::Detail(crate::cc::detail::Action::StopRecording) => {
                if let Err(error) = crate::capture::send(crate::capture::Job::Stop)
                    && let Some(detail) = &mut self.cc.detail
                {
                    eprintln!("nidara-shell: stop recording: {error}");
                    detail.error = error;
                }
                return;
            }
            _ => {}
        }

        let leaves = matches!(&act, crate::cc::Act::Detail(a) if a.opens_settings());
        if self.cc_writer.is_none() {
            self.cc_writer = self
                .bus
                .clone()
                .map(|conn| crate::cc::Writer::new(conn, self.waker.clone()));
        }
        match &self.cc_writer {
            Some(writer) => writer.send(
                if matches!(act, crate::cc::Act::Layout(..)) {
                    (1u64 << 63) | self.cc.editor.write_serial
                } else {
                    self.cc.view_id()
                },
                act,
            ),
            None => eprintln!("nidara-shell: no session bus for the Control Center's {act:?}"),
        }
        if leaves && self.cc_open() {
            self.toggle_cc(w);
        }
    }

    fn clear_cc_layers(&mut self, w: &mut Surface) {
        for (_, (id, _, _)) in self.cc_layers.drain() {
            let _ = w.destroy_layer(id);
        }
        self.cc.editor.drop_menu_layer(w);
        self.cc.editor.layered = false;
        self.cc.editor.settling = None;
    }
    fn sync_cc_layers(&mut self, w: &mut Surface) -> nk_wayland::Result<()> {
        let editing = self.cc_open() && self.cc.editor.active;
        self.cc_layers_failed &= editing;
        if !editing
            || self.cc_layers_failed
            || !w.supports_layers()
            || self.look.is_none()
            || self.frame.tokens.is_none()
        {
            self.clear_cc_layers(w);
            return Ok(());
        }
        let washes = self.look.as_ref().unwrap().window.tokens.washes;
        let tiles = self.cc.edit_tiles();
        let viewport = self.cc.editor.viewport;
        let dead: Vec<_> = self
            .cc_layers
            .keys()
            .filter(|id| !tiles.iter().any(|t| t.0 == **id))
            .copied()
            .collect();
        for id in dead {
            if let Some((layer, _, _)) = self.cc_layers.remove(id) {
                w.destroy_layer(layer)?;
            }
        }
        for (id, r, size) in tiles {
            let pixels = (r[2].ceil() as u32 + 12, r[3].ceil() as u32 + 12);
            if self.cc_layers.get(id).is_some_and(|old| old.1 != pixels) {
                let (old, _, _) = self.cc_layers.remove(id).unwrap();
                w.destroy_layer(old)?;
            }
            let existing = self.cc_layers.get(id).copied();
            let layer = match existing {
                Some((layer, _, _)) => layer,
                None => w.create_layer(pixels)?,
            };
            // Track the surface before any setup or paint that may fail.
            self.cc_layers.insert(id, (layer, pixels, r));
            if existing.is_none() {
                w.set_layer_input_region(layer, Some(&[]))?;
            }
            let changed = existing.is_some_and(|old| old.2 != r);
            if changed || existing.is_none() {
                self.cc_motion_serial = self.cc_motion_serial.wrapping_add(1).max(10);
                let animate = existing.is_some() && self.cc.editor.held() != Some(id);
                w.set_transition(
                    layer,
                    nk_wayland::Property::Position,
                    self.cc_motion_serial,
                    nk_wayland::Curve::Bezier {
                        x1: 0.2,
                        y1: 0.,
                        x2: 0.2,
                        y2: 1.,
                        duration_ms: if animate { 180 } else { 0 },
                    },
                )?;
                w.set_position(layer, r[0] - 6., r[1] - 6.)?;
                if animate {
                    self.cc.editor.settling =
                        Some(Instant::now() + std::time::Duration::from_millis(190));
                }
            }
            let radius = match size {
                crate::cclayout::Size::Square => 38.,
                crate::cclayout::Size::FullWidth => 24.,
                _ => r[2].min(r[3]) / 2.,
            };
            let pane = Pane {
                x: 6.,
                y: 6.,
                width: r[2],
                height: r[3],
                radius,
                exponent: 2.,
                pointer: None,
            };
            let mut material = crate::material::piece(
                self.frame.tokens.as_ref().unwrap(),
                "controlCenter",
                true,
                self.frame.reduce_transparency,
                pane,
            )
            .ok_or("missing CC material")?;
            material.groups = vec![nk_wayland::Group {
                fusion: None,
                tone: material.tone,
                shadow: material.shadow,
                shapes: std::mem::take(&mut material.shapes),
                opacity: 1.,
                clip: None,
            }];
            w.set_layer_parent_clip(
                layer,
                Some((
                    viewport[0].round() as i32,
                    viewport[1].round() as i32,
                    viewport[2].round() as i32,
                    viewport[3].round() as i32,
                )),
            )?;
            if !crate::cclayout::meta_of(id).unwrap().fixed && self.cc.editor.menu.is_none() {
                let (x, y) = crate::cc::edit::badge_at(r[2]);
                let side = crate::cc::edit::BADGE;
                material.groups[0].shapes.push(Pane {
                    x: x + 6.,
                    y: y + 6.,
                    width: side,
                    height: side,
                    radius: side / 2.,
                    exponent: 2.,
                    pointer: None,
                });
                let from = (r[0] - 6., r[1] - 6.);
                material.states.extend(self.cc.editor.badge_state(id, from));
            }
            if self.cc.editor.focus() == Some(crate::cc::edit::Target::Tile(id)) {
                material.states.push(nk_wayland::StateRegion {
                    id: 1,
                    bounds: nk_wayland::MaterialRect {
                        x: 6.,
                        y: 6.,
                        width: r[2],
                        height: r[3],
                    },
                    radius,
                    wash: washes.hover,
                    levels: None,
                    fade_ms: 150,
                });
            }
            w.set_layer_material(layer, Some(&material))?;
            let look = self.look.as_mut().unwrap();
            w.paint_layer(layer, |frame| {
                let mut c = Canvas::new(frame.pixel_width, frame.pixel_height, frame.scale);
                self.cc.paint_edit_layer(
                    self.host.view_mut(self.cc_id),
                    id,
                    &mut c,
                    look,
                    &self.frame.status,
                )?;
                Ok(c.finish())
            })?;
        }
        self.cc.editor.layered = true;
        // The size menu: its view lifted by the editor's host onto a layer over the tiles'.
        let look = self.look.as_mut().ok_or("no look")?;
        let radius = look.window.tokens.dropdown.menu.radius;
        let material = self.cc.editor.menu_rect().and_then(|r| {
            crate::material::piece(
                self.frame.tokens.as_ref()?,
                "controlCenter",
                true,
                self.frame.reduce_transparency,
                Pane {
                    x: 0.,
                    y: 0.,
                    width: r[2],
                    height: r[3],
                    radius,
                    exponent: 2.,
                    pointer: None,
                },
            )
        });
        self.cc.editor.sync_menu_layer(w, look, material)?;
        Ok(())
    }

    fn refresh(&mut self, w: &mut Surface) {
        self.nc_sync_appear();
        self.cc.detail_scale = w.scale();
        self.relayout();
        self.lay_switcher(w);
        self.lay_indicator(w.scale());
        self.relayout_nc_view(w.scale());
        self.relayout_banners(w.scale());
        let viewport = self.cc.editor.viewport;
        let resources = self.cc_open()
            && self.cc.detail.is_none()
            && self.cc.edit_tiles().iter().any(|t| {
                let r = t.1;
                t.0 == "cpu_memory"
                    && r[0] < viewport[0] + viewport[2]
                    && r[0] + r[2] > viewport[0]
                    && r[1] < viewport[1] + viewport[3]
                    && r[1] + r[3] > viewport[1]
            });
        if resources != self.cc_resources_visible {
            self.cc_resources_visible = resources;
            crate::ccaux::mapped(&self.name, resources);
        }
        if let Err(error) = self.sync_cc_layers(w) {
            eprintln!("nidara-shell: CC layers: {error}. Painting the editor on the bar.");
            self.cc_layers_failed = true;
            self.clear_cc_layers(w);
        }
        self.sync_surface(w);
        self.sync_views();
        self.card_hover(if self.pointer_inside {
            self.banners
                .at(self.host.view(self.banner_id), self.pointer)
        } else {
            self.banners
                .focused(self.host.view(self.banner_id))
                .filter(|_| self.card_keyboard)
        });
        self.sync_input(w);
        w.redraw();
        self.publish_semantics(w);
    }

    /// What a reader is told: a window named Bar holding its items in the order drawn, an
    /// open menu's rows joining under its root (the dock's way, #971).
    fn publish_semantics(&mut self, w: &Surface) {
        let mut root = Node::new(
            ROOT,
            Role::Window,
            crate::i18n::text("settings.widgets.col.bar"),
        );
        root.bounds = Bounds {
            x: 0.,
            y: 0.,
            width: self.width,
            height: f64::from(HEIGHT),
        };
        let cc_open = self.cc_open();
        let (mut tree, items) = crate::bar_row::semantics(
            self.host.view_mut(self.row_id),
            root,
            &self.layout.items,
            self.frame.hidden,
            cc_open,
        );
        self.row_items = items;
        if let Some(id) = self.row_id_of(Item::Clock)
            && let Some(n) = tree.nodes.get_mut(&id)
        {
            n.states.expanded = self.nc_open();
        }
        if self.widget_open()
            && let Some(panel) = &self.widget_panel
        {
            let which = panel.which;
            let opener = self.row_items.iter().find_map(|(id, item)| match item {
                item if item.own_panel() == Some(which) => Some(*id),
                _ => None,
            });
            if let Some(n) = opener.and_then(|id| tree.nodes.get_mut(&id)) {
                n.states.expanded = true;
            }
            let own = panel.semantics(self.host.view_mut(self.panel_id));
            if let Some(root) = tree.nodes.get_mut(&tree.root) {
                root.children.push(own.root);
            }
            tree.nodes.extend(own.nodes);
        }
        if let Some(s) = &self.switcher.shown {
            let name = crate::i18n::text("dock.special.launcher.name");
            let node = Node::new(crate::switcher::PANEL, Role::Panel, name);
            let own = self
                .host
                .view_mut(self.switcher_id)
                .semantics(node, crate::switcher::PANEL + 1);
            if let Some(root) = tree.nodes.get_mut(&tree.root) {
                root.children.push(own.root);
                // No focus moves with the choice, so a reader is told of it.
                root.announcement = Some(s.said());
            }
            tree.nodes.extend(own.nodes);
        }
        if self.overview.is_open() {
            use crate::overview::{MODE, STRIP, TITLES};
            let name = crate::i18n::text("shell.bar.desktops");
            let mut own = vec![];
            for (id, root) in [
                (self.strip_id, STRIP),
                (self.titles_id, TITLES),
                (self.mode_id, MODE),
            ] {
                let node = Node::new(root, Role::Panel, name.clone());
                own.push(self.host.view_mut(id).semantics(node, root + 1));
            }
            for own in own {
                if let Some(root) = tree.nodes.get_mut(&tree.root) {
                    root.children.push(own.root);
                }
                tree.nodes.extend(own.nodes);
            }
            self.host.place_options(&mut tree, w);
        }
        if self.nc_open() {
            let centre = self
                .nc_view
                .semantics(self.host.view_mut(self.nc_id), crate::nc::PANEL + 1);
            if let Some(root) = tree.nodes.get_mut(&tree.root) {
                root.children.push(centre.root);
                root.states.active = self.card_keyboard_active;
            }
            tree.nodes.extend(centre.nodes);
        }
        if self.cc_open() {
            let panel = self.cc.panel();
            let mut group = Node::new(
                CC_PANEL,
                Role::Panel,
                crate::i18n::text("settings.bar.item.control-center"),
            );
            group.description = if self.cc.editor.active {
                self.cc.editor.description(self.look.as_ref())
            } else {
                String::new()
            };
            if let Some(root) = tree.nodes.get_mut(&tree.root) {
                root.states.active = self.card_keyboard_active;
            }
            group.bounds = Bounds {
                x: panel[0],
                y: panel[1],
                width: panel[2],
                height: panel[3],
            };
            if self.cc.view_reader() {
                // The tiles, or a detail's rows, are the view's: the kit says them, under the panel.
                let mut tiles = self.host.view_mut(self.cc_id).semantics(
                    Node::new(crate::cc::VIEW_IDS - 1, Role::Panel, ""),
                    self.cc.view_ids(),
                );
                if let Some(grid) = tiles.nodes.remove(&tiles.root) {
                    group.children.extend(grid.children);
                }
                tree.nodes.extend(tiles.nodes);
            }
            for mut own in self.cc.edit_semantics() {
                if let Some(root) = own.nodes.remove(&own.root) {
                    group.children.extend(root.children);
                }
                tree.nodes.extend(own.nodes);
            }
            if let Some(root) = tree.nodes.get_mut(&tree.root) {
                root.children.push(CC_PANEL);
            }
            tree.nodes.insert(CC_PANEL, group);
        }
        if !self.frame.locked {
            if let Some(root) = tree.nodes.get_mut(&tree.root) {
                // As tall as the surface is now: it reaches only as far as what it shows.
                root.bounds.height =
                    self.surface_mode
                        .map_or(self.output_height, |(p, _)| p.size.1) as f64;
                root.states.hidden = false;
            }
            // The banners' cards go straight under the bar's root, as they always did.
            let mut banners = self.banners.semantics(self.host.view_mut(self.banner_id));
            if let Some(panel) = banners.nodes.remove(&banners.root)
                && let Some(root) = tree.nodes.get_mut(&tree.root)
            {
                root.children.extend(panel.children);
            }
            tree.nodes.extend(banners.nodes);
            if self.card_keyboard
                && self.card_keyboard_active
                && let Some(n) = tree.nodes.get_mut(&tree.root)
            {
                n.states.active = true;
            }
        }
        if let Some(menu) = held_menu(&mut self.host).and_then(|m| m.semantics(w)) {
            let items = &self.row_items;
            append_menu_semantics(&mut tree, menu, |id| items.contains_key(&id));
        }
        let shape: Vec<_> = tree
            .nodes
            .values()
            .map(|n| (n.id, n.role, n.actions.clone(), n.name.clone()))
            .collect();
        let cards: Vec<_> = self
            .frame
            .banners
            .iter()
            .map(|b| (b.instance, b.content))
            .collect();
        // A name or a banner changing outdates what the reader asked about the tree before;
        // otherwise only a change of shape does, so a frame that only moves keeps it.
        let renew = shape != self.shape || cards != self.card_shape;
        self.card_shape = cards;
        self.shape = shape;
        self.host.publish(
            tree,
            if renew {
                nk::shell::ReaderRevision::Every
            } else {
                nk::shell::ReaderRevision::Shape
            },
        );
    }

    /// The reader id the row last published for `item`.
    fn row_id_of(&self, item: Item) -> Option<NodeId> {
        self.row_items
            .iter()
            .find_map(|(id, i)| (*i == item).then_some(*id))
    }

    /// The Control Center's target a semantic node stands for.
    fn cc_target(&self, id: NodeId) -> Option<crate::cc::Target> {
        self.cc_open().then(|| self.cc.edit_target(id)).flatten()
    }

    /// Requests made against an older tree are dropped.
    fn a11y(&mut self, w: &mut Surface) {
        if self.host.reader_retry_due() {
            // The link was lost and its wait is over: the tree goes out again.
            self.publish_semantics(w);
        }
        for (request, current) in self.host.reader_requests_all() {
            if !current {
                // A centre's control keeps its id while cards arrive (ids stay with their
                // keys), so a request made against an older tree still names it.
                let current_nc = match &request {
                    nk_a11y::Request::Activate(id) | nk_a11y::Request::Focus(id) => {
                        self.nc_open() && self.nc_view.knows(self.host.view(self.nc_id), *id)
                    }
                    _ => false,
                };
                if !current_nc {
                    continue;
                }
            }
            if self.overview.is_open()
                && [self.strip_id, self.titles_id]
                    .iter()
                    .any(|id| self.host.view(*id).knows(request_id(&request)))
            {
                let answer = self.host.answer(request).and_then(|(_, a)| a);
                self.overview_act(answer);
                continue;
            }
            if self.overview.is_open() && self.host.view(self.mode_id).knows(request_id(&request)) {
                let answer = self.host.answer(request).and_then(|(_, a)| a);
                self.mode_act(answer, None, w);
                continue;
            }
            if self.switcher.shown.is_some()
                && self.host.view(self.switcher_id).knows(request_id(&request))
            {
                let answer = self.host.answer(request).and_then(|(_, a)| a);
                self.switcher_act(answer);
                continue;
            }
            if self.widget_open() && self.host.view(self.panel_id).knows(request_id(&request)) {
                let answer = self.host.answer(request).and_then(|(_, a)| a);
                let act = self.widget_panel.as_mut().and_then(|p| {
                    p.released(
                        self.host.view_mut(self.panel_id),
                        answer,
                        &self.frame.status,
                    )
                });
                self.widget_input(act, None, w);
                w.redraw();
                self.publish_semantics(w);
                continue;
            }
            if self.cc_open()
                && self.cc.view_reader()
                && self.host.view(self.cc_id).knows(request_id(&request))
            {
                // A tile's control or a detail's: the host answers it as the view's own, and what it
                // activated goes where a release on it would.
                let focused = matches!(request, nk_a11y::Request::Focus(_));
                if let Some((_, answer)) = self.host.answer(request) {
                    if focused {
                        self.cc.reader_focused(self.host.view(self.cc_id));
                    }
                    let status = self.frame.status.clone();
                    if let Some(act) =
                        self.cc
                            .reader(self.host.view_mut(self.cc_id), answer, &status)
                    {
                        self.act(act, w);
                    }
                }
                self.refresh(w);
                continue;
            }
            if matches!(request, nk_a11y::Request::Named(..)) {
                if self.cc_open()
                    && let Some(act) = self.cc.reader_named(request, &self.frame.status)
                {
                    self.act(act, w);
                }
                self.refresh(w);
                continue;
            }
            let (nk_a11y::Request::Activate(id) | nk_a11y::Request::Focus(id)) = request else {
                continue;
            };
            let activate = matches!(request, nk_a11y::Request::Activate(_));
            if self.nc_open()
                && let Some(answer) =
                    self.nc_view
                        .request(self.host.view_mut(self.nc_id), id, activate)
            {
                match answer {
                    Some(a) => self.nc_view_act(a, None, w),
                    None => {
                        self.nc_view_tick(w);
                        w.redraw();
                        self.publish_semantics(w);
                    }
                }
                continue;
            }
            if !self.frame.locked
                && let Some(answer) =
                    self.banners
                        .request(self.host.view_mut(self.banner_id), id, activate)
            {
                match answer {
                    Some(a) => self.banner_act(a, None, w),
                    None if !activate => {
                        self.card_keyboard = self
                            .banners
                            .focused(self.host.view(self.banner_id))
                            .is_some();
                        self.refresh(w);
                    }
                    None => {}
                }
                continue;
            }
            if let Some(target) = self.cc_target(id) {
                if !activate {
                    self.cc.focus(self.host.view_mut(self.cc_id), target);
                }
                if activate
                    && let Some(act) = self.cc.action(
                        self.host.view_mut(self.cc_id),
                        target,
                        &self.frame.status,
                        None,
                    )
                {
                    self.act(act, w);
                }
                self.refresh(w);
                continue;
            }
            if let (Some(commands), Some(menu)) = (self.menu.as_ref(), held_menu(&mut self.host))
                && menu.owns(id)
            {
                let outcome = Ok(commands.outcome(menu.request(id, activate)));
                self.popup_outcome(w, outcome);
                continue;
            }
            if let Some(item) = self.row_items.get(&id).copied()
                && activate
            {
                // No input event behind it, so no activation token.
                self.click(item, None, w);
            }
        }
    }
}

const ROOT: NodeId = 1;
/// The Control Center's panel.
const CC_PANEL: NodeId = 900;

/// The node a reader's request names.
fn request_id(request: &nk_a11y::Request) -> NodeId {
    use nk_a11y::Request::*;
    match request {
        Named(id, _)
        | Focus(id)
        | Activate(id)
        | SetText(id, _)
        | SetSelection(id, _)
        | SetValue(id, _) => *id,
    }
}
/// The writes a widget's own panel makes: answered to no page (a failure is said in the log).
const WIDGET_WRITES: u64 = 1 << 62;

/// An open menu's rows under the bar's root; only the row's items keep their actions, so
/// another control can replace the menu (`is_item`).
fn append_menu_semantics(tree: &mut Tree, menu: Tree, is_item: impl Fn(NodeId) -> bool) {
    for node in tree.nodes.values_mut() {
        if !is_item(node.id) {
            node.actions.clear();
        }
    }
    let children = menu.nodes[&menu.root].children.clone();
    if let Some(root) = tree.nodes.get_mut(&tree.root) {
        root.children.extend(children);
    }
    for (id, node) in menu.nodes {
        if id != menu.root {
            tree.nodes.insert(id, node);
        }
    }
}

/// What a widget says to a reader: its name and its state.
pub(crate) fn widget_node(w: Widget, s: &crate::status::Status) -> (String, String) {
    use crate::status::Wifi;
    match w {
        Widget::Focus => (
            crate::i18n::text("shell.status.do-not-disturb"),
            crate::i18n::text("shell.status.on"),
        ),
        Widget::Battery => (
            crate::i18n::text("widget.battery.name"),
            s.battery.map_or(String::new(), |b| {
                let pct = (b.fraction * 100.).round();
                if b.charging {
                    crate::i18n::format("shell.bar.battery-ac", &[("percent", &pct.to_string())])
                } else {
                    format!("{pct}%")
                }
            }),
        ),
        Widget::Wifi => (
            crate::i18n::text("cc.wifi.name"),
            match s.wifi {
                Some(Wifi::Off) => crate::i18n::text("cc.wifi.sub.off"),
                Some(Wifi::Connecting) => crate::i18n::text("shell.status.connecting"),
                Some(Wifi::Connected(l)) => {
                    crate::i18n::format("shell.bar.wifi-signal", &[("level", &l.to_string())])
                }
                _ => crate::i18n::text("settings.network.status.disconnected"),
            },
        ),
        Widget::Volume => (
            crate::i18n::text("cc.volume.name"),
            s.volume.map_or(String::new(), |v| {
                if v.muted {
                    crate::i18n::text("shell.status.muted")
                } else {
                    format!("{}%", (v.level * 100.).round())
                }
            }),
        ),
    }
}

fn rect(r: [f64; 4]) -> Rect {
    Rect {
        x: r[0] as f32,
        y: r[1] as f32,
        width: r[2] as f32,
        height: r[3] as f32,
    }
}

impl Application for Bar {
    fn poll_interval_ms(&self) -> u32 {
        if (self.nc_open() && self.nc_view.animating(self.host.view(self.nc_id)))
            || self.banners.animating(self.host.view(self.banner_id))
            || self.host.view(self.row_id).animating()
            || self.cc_detail_animating()
            || (self.widget_visible()
                && self
                    .widget_panel
                    .as_ref()
                    .is_some_and(|p| p.animating(self.host.view(self.panel_id))))
            || self.host.held().is_some_and(nk::shell::Held::animating)
            || self.frame.switcher.is_some() && self.switcher.shown.is_none()
            || self.host.view(self.switcher_id).animating()
            || self.overview.moving(Instant::now())
            || self.host.list().is_some_and(|(_, m)| m.animating())
            || [self.strip_id, self.titles_id, self.close_id, self.mode_id]
                .iter()
                .any(|id| self.host.shown(*id) && self.host.view(*id).animating())
            || self.cc_appear.moving(std::time::Instant::now())
            || self.nc_appear.moving(std::time::Instant::now())
            || self.panel_appear.moving(std::time::Instant::now())
            || self.indicator_appear.moving(std::time::Instant::now())
        {
            8
        } else if self.switcher.waiting || self.overview.waiting {
            50
        } else if self.bars_move() {
            BARS_MS
        } else if let Some(left) = crate::indicator::Panel::left(self.frame.indicator.as_ref()) {
            left.as_millis() as u32 + 1
        } else {
            self.look
                .as_ref()
                .and_then(|l| {
                    self.host
                        .tooltip_wait(Instant::now(), &l.window.tokens.tooltip)
                })
                .map_or(1000, |d| d.as_millis().clamp(1, 1000) as u32)
        }
    }
    fn event(&mut self, event: Event, w: &mut Surface) -> nk_wayland::Result<()> {
        if let Some(style) = self.look.as_ref().map(|l| l.window.tokens.tooltip)
            && self.host.tooltip_turn(&event, &style)
        {
            return Ok(());
        }
        match event {
            Event::Configure => {
                w.keep_last_frame_on_paint_error();
                self.width = f64::from(w.size().0);
                if !self.tried_look {
                    self.tried_look = true;
                    if let Some(bus) = &self.bus {
                        self.look = Look::load(bus)
                            .map_err(|e| eprintln!("nidara-shell: the bar has no look: {e}"))
                            .ok();
                    }
                }
                self.clock = self.now();
                self.refresh(w);
            }
            Event::Wake => {
                let mut latest = None;
                loop {
                    match self.frames.try_recv() {
                        Ok(f) => latest = Some(f),
                        Err(std::sync::mpsc::TryRecvError::Empty) => break,
                        // The hub let this output go: the bar goes with it.
                        Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                            w.close();
                            return Ok(());
                        }
                    }
                }
                if let Some(f) = latest {
                    let generation = crate::i18n::generation();
                    if self.locale_generation != generation {
                        self.locale_generation = generation;
                        self.dismiss_panel(BarPanel::Menu, w);
                        self.card_shape.clear();
                    }
                    if f.nc_generation != self.nc_generation {
                        self.nc_generation = f.nc_generation;
                        if f.nc_open && !f.locked {
                            self.activate_panel(BarPanel::Notifications, w);
                        } else {
                            if self.nc_open() {
                                self.transients.take();
                                self.nc_closed(w);
                            }
                            if f.nc_active && self.cc_open() {
                                self.dismiss_panel(BarPanel::ControlCenter, w);
                            }
                        }
                    }
                    if f.locked && self.nc_open() {
                        self.transients.take();
                        self.nc_closed(w);
                    }
                    if self
                        .tray_menu
                        .as_ref()
                        .is_some_and(|(_, index)| !f.tray_visible(*index))
                    {
                        self.dismiss_panel(BarPanel::Menu, w);
                    }
                    // The menu acts on one window: with another in its place, or with it gone,
                    // it would name one and act on the other.
                    if let Some(open) = &self.app_menu
                        && f.app.as_ref().map(|a| a.id) != Some(open.id)
                    {
                        self.dismiss_panel(BarPanel::Menu, w);
                    }
                    self.frame = f;
                    if self.frame.output_size.1 > 0 {
                        self.output_height = self.frame.output_size.1;
                    }
                    if self
                        .card_focus
                        .as_ref()
                        .is_some_and(|p| !self.card_current(p.0, p.1))
                    {
                        self.card_focus = None;
                    }
                    if self
                        .card_pending
                        .as_ref()
                        .is_some_and(|p| !self.card_current(p.1, p.2))
                        && let Some((request, _, _, _)) = self.card_pending.take()
                    {
                        w.cancel_activation_token(request);
                    }
                    if self.frame.locked {
                        self.card_keyboard = false;
                        self.banners.blur(self.host.view_mut(self.banner_id));
                    }
                    Arc::make_mut(&mut self.frame).status.capture = crate::capture::state();
                    // Locked, or a fullscreen window: the Control Center goes with the bar.
                    if self.frame.hidden {
                        self.transients.cancel_open();
                        self.dismiss_panel(BarPanel::ControlCenter, w);
                    }
                    // Super+C, through Shell1: the hub numbers each request and names the bar.
                    let asked = self.frame.cc_toggle;
                    match self.cc_toggle_seen {
                        Some(seen) if asked > seen => {
                            self.cc_toggle_seen = Some(asked);
                            let keyboard = self.frame.cc_keyboard && !self.cc_open();
                            self.toggle_cc(w);
                            self.cc_keyboard = keyboard && self.cc_open();
                        }
                        Some(_) => {}
                        None => self.cc_toggle_seen = Some(asked),
                    }
                    self.clock = self.now();
                    self.follow_switcher(w);
                    self.follow_overview(w);
                    self.refresh(w);
                }
                self.tray_replies(w);
            }
            Event::Closed => w.close(),
            Event::Capture { id, result } => {
                let picture = result
                    .map_err(|e| eprintln!("nidara-shell: a window picture failed: {e:?}"))
                    .ok()
                    .and_then(|i| {
                        nk_render::Raster::from_rgba(i.width as u16, i.height as u16, i.rgba).ok()
                    });
                if self.switcher.captured(id, picture) && self.switcher.shown.is_some() {
                    self.refresh(w);
                }
            }
            // The switcher's pointer left its layer.
            Event::Layer {
                id,
                event: nk_wayland::LayerEvent::Leave,
            } if self.host.float_layer(self.switcher_id) == Some(id) => {
                let view = self.host.view_mut(self.switcher_id);
                if view.state_mut().pointer_leave() {
                    self.switcher_due = true;
                    w.redraw();
                }
            }
            // The widget's panel's own layer: its pointer is the bar's, where the panel is on it.
            Event::Layer { id, event } if self.host.from_float(id, (0., 0.)).is_some() => {
                let at = |x, y| self.host.from_float(id, (x, y)).unwrap_or((x, y));
                let event = match event {
                    nk_wayland::LayerEvent::Motion(x, y) => {
                        let (x, y) = at(x, y);
                        Event::Motion(x, y)
                    }
                    nk_wayland::LayerEvent::Button {
                        button,
                        pressed,
                        serial,
                        time,
                        x,
                        y,
                    } => {
                        let (x, y) = at(x, y);
                        self.event(Event::Motion(x, y), w)?;
                        Event::Button {
                            button,
                            pressed,
                            serial,
                            time,
                            modifiers: Default::default(),
                        }
                    }
                    nk_wayland::LayerEvent::Scroll(amount) => Event::Scroll(amount),
                    nk_wayland::LayerEvent::Leave => {
                        // Only the panel is left: the strip's own motion comes from the bar.
                        if self
                            .host
                            .view_mut(self.panel_id)
                            .state_mut()
                            .pointer_leave()
                        {
                            w.redraw();
                        }
                        return Ok(());
                    }
                    _ => return Ok(()),
                };
                return self.event(event, w);
            }
            // The size menu's layer: the editor's host routes its pointer to the menu's view.
            Event::Layer { id, event } => {
                if let Some((changed, act)) =
                    self.cc.editor.menu_event(id, event, &self.frame.status)
                {
                    if let Some(act) = act {
                        self.act(act, w);
                    }
                    if changed {
                        self.refresh(w);
                    }
                }
            }
            Event::Motion(x, y) => {
                self.pointer = (x, y);
                self.pointer_inside = true;
                self.sync_views();
                if self.host.motion((x, y)) {
                    w.redraw();
                    if self.host.shown(self.cc_id) {
                        self.publish_semantics(w);
                    }
                }
                self.card_hover(self.banners.at(self.host.view(self.banner_id), (x, y)));
                if self.widget_open() {
                    let act = self.widget_panel.as_mut().and_then(|p| {
                        p.slid(self.host.view_mut(self.panel_id), &self.frame.status)
                    });
                    if act.is_some() {
                        self.widget_input(act, None, w);
                    }
                }
                if self.cc_open() {
                    let (changed, act) =
                        self.cc
                            .motion(self.host.view_mut(self.cc_id), (x, y), &self.frame.status);
                    let slid = act.is_some();
                    if let Some(act) = act {
                        self.act(act, w);
                    }
                    if changed {
                        // A value that moved is said beside its slider, so the grid is laid
                        // again.
                        if self.cc.editor.active || slid {
                            self.refresh(w);
                        } else {
                            w.redraw();
                            self.publish_semantics(w);
                        }
                    }
                }
            }
            Event::PointerLeave => {
                self.pointer_inside = false;
                if self.host.leave() {
                    w.redraw();
                }
                self.card_hover(None);
                if self.cc.leave() {
                    w.redraw();
                }
            }
            Event::Button {
                button: LEFT_BUTTON,
                pressed: true,
                serial,
                ..
            } => {
                let p = self.pointer;
                crate::icon_metrics::emit(
                    "nc-pointer-press",
                    serde_json::json!({"point":[p.0,p.1],"nc":self.nc_open(),"whole":self.input==[[-1;4]]}),
                );
                // A banner over an open panel takes the press first: the host holds the
                // panels under the banners. The editor's own controls over the grid go first.
                self.sync_views();
                let editor = self.host.at(p) == Some(self.cc_id) && self.cc.editor_at(p);
                if !editor && let Some((id, activated)) = self.host.press(p, Instant::now()) {
                    if id == self.row_id {
                        // An item acts on release, as every kit button does; the glass
                        // between them closes what is open.
                        if self.item_hovered().is_none() {
                            self.dismiss_active_panel(w);
                        }
                        w.redraw();
                    } else if id == self.cc_id {
                        if let Some(act) = self.cc.pressed(
                            self.host.view_mut(self.cc_id),
                            activated,
                            &self.frame.status,
                        ) {
                            self.cc_act_from_input(act, Some(serial), w);
                        }
                        self.refresh(w);
                    } else if id == self.panel_id {
                        // A slider takes the value under the pointer at once.
                        let act = self.widget_panel.as_mut().and_then(|p| {
                            p.pressed(
                                self.host.view_mut(self.panel_id),
                                activated,
                                &self.frame.status,
                            )
                        });
                        self.widget_input(act, Some(serial), w);
                        w.redraw();
                    } else {
                        w.redraw();
                    }
                } else if self.cc_open() && self.cc.contains(p) {
                    if let Some(act) =
                        self.cc
                            .press(self.host.view_mut(self.cc_id), p, &self.frame.status)
                    {
                        self.cc_act_from_input(act, Some(serial), w);
                    }
                    self.refresh(w);
                } else {
                    self.dismiss_active_panel(w);
                }
            }
            Event::Button {
                button: LEFT_BUTTON,
                pressed: false,
                serial,
                ..
            } => {
                // The view pressed says what the press was (a swipe ends in a tick).
                if let Some((id, activated)) = self.host.release(Instant::now()) {
                    w.redraw();
                    if id == self.row_id {
                        if let Some(item) = activated.and_then(|a| crate::bar_row::item(&a.key.0)) {
                            self.click(item, Some(serial), w);
                        }
                    } else if id == self.cc_id {
                        if let Some(act) = self.cc.released(
                            self.host.view_mut(self.cc_id),
                            activated,
                            &self.frame.status,
                        ) {
                            self.cc_act_from_input(act, Some(serial), w);
                        }
                        self.refresh(w);
                    } else if id == self.panel_id {
                        let act = self.widget_panel.as_mut().and_then(|p| {
                            p.released(
                                self.host.view_mut(self.panel_id),
                                activated,
                                &self.frame.status,
                            )
                        });
                        self.widget_input(act, Some(serial), w);
                        self.publish_semantics(w);
                    } else if id == self.strip_id || id == self.close_id {
                        self.overview_act(activated);
                    } else if id == self.mode_id {
                        self.mode_act(activated, Some(serial), w);
                    } else if id == self.switcher_id {
                        self.switcher_act(activated);
                    } else {
                        match activated {
                            Some(a) if id == self.nc_id => self.nc_view_act(a, Some(serial), w),
                            Some(a) => self.banner_act(a, Some(serial), w),
                            None => {}
                        }
                    }
                }
                let editing = self.cc.editor.active;
                if let Some(act) = self.cc.release_edit(&self.frame.status) {
                    self.act(act, w);
                }
                if editing || self.cc.editor.active {
                    // A rejected/outside drop has no Act but must still restore its layers.
                    self.refresh(w);
                }
            }
            Event::Key(key) if self.nc_open() => self.nc_key(&key, w),
            Event::Key(key) if self.card_keyboard && key.sym == ESCAPE => {
                self.card_keyboard = false;
                self.banners.blur(self.host.view_mut(self.banner_id));
                self.card_hover(None);
                self.refresh(w);
            }
            Event::Key(key) if self.card_keyboard => {
                use nk::shell::KeyInput as K;
                let input = match key.sym {
                    0xff09 if key.shift => Some(K::ShiftTab),
                    0xff09 => Some(K::Tab),
                    0xfe20 => Some(K::ShiftTab),
                    0xff0d | 0xff8d | 0x20 => Some(K::Activate),
                    _ => None,
                };
                if let Some(input) = input {
                    let activated = self.banners.key(self.host.view_mut(self.banner_id), input);
                    self.banners_tick(w);
                    self.card_hover(self.banners.focused(self.host.view(self.banner_id)));
                    w.redraw();
                    self.publish_semantics(w);
                    if let Some(a) = activated {
                        self.banner_act(a, key.serial, w);
                    }
                }
            }
            Event::Key(key) if self.widget_open() && key.sym == ESCAPE => {
                self.dismiss_panel(BarPanel::Widget, w);
            }
            Event::Key(key) if self.widget_open() => {
                let answer = self.widget_panel.as_mut().and_then(|p| {
                    p.key(self.host.view_mut(self.panel_id), &key, &self.frame.status)
                });
                if let Some(act) = answer {
                    self.widget_input(act, key.serial, w);
                    w.redraw();
                    self.publish_semantics(w);
                }
            }
            Event::Key(key) if self.cc_open() && key.sym == ESCAPE => {
                if self.cc.editor.active {
                    self.cc
                        .key(self.host.view_mut(self.cc_id), &key, &self.frame.status);
                    self.refresh(w);
                } else if self.cc.back_by(self.host.view_mut(self.cc_id), true) {
                    self.refresh(w);
                } else {
                    self.toggle_cc(w);
                }
            }
            Event::Key(key) if self.cc_open() => {
                if let Some(act) =
                    self.cc
                        .key(self.host.view_mut(self.cc_id), &key, &self.frame.status)
                {
                    self.cc_act_from_input(act, key.serial, w);
                }
                self.refresh(w);
            }
            Event::Button {
                button: button @ (RIGHT_BUTTON | MIDDLE_BUTTON),
                pressed: true,
                serial,
                ..
            } => {
                if self.cc_open() && button == RIGHT_BUTTON && self.cc.contains(self.pointer) {
                    if let Some(act) = self.cc.context(self.pointer, &self.frame.status) {
                        self.act(act, w);
                    }
                    self.refresh(w);
                } else if let Some(Item::Tray(i)) = self.item_hovered() {
                    self.tray_click(i, button, Some(serial), w);
                }
            }
            Event::Scroll(amount) => {
                let delta = amount.pixels;
                if self.widget_open() {
                    if self
                        .widget_panel
                        .as_mut()
                        .is_some_and(|p| p.scroll(self.host.view_mut(self.panel_id), amount.into()))
                    {
                        w.redraw();
                        self.publish_semantics(w);
                    }
                } else if self.nc_open() {
                    if self
                        .nc_view
                        .scroll(self.host.view_mut(self.nc_id), amount.into())
                    {
                        self.nc_view_tick(w);
                        self.publish_semantics(w);
                    }
                } else if self.cc_open()
                    && self.cc.scroll_detail(
                        self.host.view_mut(self.cc_id),
                        amount,
                        &self.frame.status,
                    )
                {
                    self.refresh(w);
                } else {
                    self.tray_scroll(delta, false);
                }
            }
            Event::HorizontalScroll(nk_wayland::ScrollAmount { pixels: delta, .. }) => {
                self.tray_scroll(delta, true)
            }
            // A press outside the glass while a panel was open: it closes, and the press
            // has already gone to what it landed on.
            Event::FocusGrabCleared => {
                // One transient thing at a time: the panel open is what the grab covered.
                self.host.grab_cleared();
                self.dismiss_active_panel(w);
            }
            Event::PopupOverlay { id, event }
                if self.host.list().and_then(|(_, m)| m.id()) == Some(id) =>
            {
                self.list_event(event, w);
            }
            Event::PopupOverlay { id, event } => {
                if let (Some(commands), Some(menu)) =
                    (self.menu.as_ref(), held_menu(&mut self.host))
                    && menu.id() == Some(id)
                {
                    let outcome = Ok(commands.outcome(menu.event(event)));
                    self.popup_outcome(w, outcome);
                }
            }
            Event::Focus(focused) if self.card_focus.is_none() => {
                self.card_keyboard_active = focused;
                if !focused && std::mem::take(&mut self.card_keyboard) {
                    self.banners.blur(self.host.view_mut(self.banner_id));
                    self.card_hover(None);
                    self.refresh(w);
                } else {
                    self.publish_semantics(w);
                }
            }
            Event::Focus(true) if self.card_focus.is_some() => {
                if let Some((instance, content, key, _)) = self.card_focus.take() {
                    if self.card_current(instance, content) {
                        match w.request_focused_activation_token(None) {
                            Ok(r) => self.card_pending = Some((r, instance, content, key)),
                            Err(e) => {
                                eprintln!(
                                    "nidara-shell: assistive notification token unavailable: {e:?}"
                                );
                                self.card_error(
                                    instance,
                                    content,
                                    "shell.notification.activation-failed",
                                );
                            }
                        }
                    }
                    self.refresh(w);
                }
            }
            Event::ActivationToken { request, token } => {
                if self.cc_tokens.contains_key(&request) {
                    self.cc_token(request, Some(token), w);
                    return Ok(());
                }
                if self.card_pending.as_ref().is_some_and(|p| p.0 == request) {
                    let (_, instance, content, key) = self.card_pending.take().unwrap();
                    self.card_send(instance, content, Some(key), Some(token.into_string()));
                    return Ok(());
                }
                if let Some((r, command)) = self.pending.take() {
                    if r == request {
                        self.send(command, Some(token.into_string()));
                    } else {
                        self.pending = Some((r, command));
                    }
                }
            }
            Event::ActivationTokenFailed { request, reason } => {
                if self.cc_token(request, None, w) {
                    return Ok(());
                }
                if self.card_pending.as_ref().is_some_and(|p| p.0 == request) {
                    let (_, instance, content, _) = self.card_pending.take().unwrap();
                    self.card_error(instance, content, "shell.notification.activation-failed");
                    eprintln!("nidara-shell: notification token failed: {reason:?}");
                }
                if let Some((r, command)) = self.pending.take() {
                    if r == request {
                        self.send(command, None);
                    } else {
                        self.pending = Some((r, command));
                    }
                }
            }
            _ => {}
        }
        let aux = crate::ccaux::snapshot();
        if self.frame.status.aux != aux {
            Arc::make_mut(&mut self.frame).status.aux = aux;
            self.refresh(w);
        }
        self.a11y(w);
        let results: Vec<_> = self
            .cc_writer
            .as_ref()
            .map(|writer| writer.replies.try_iter().collect())
            .unwrap_or_default();
        for (version, result) in results {
            if version & (1u64 << 63) == 0 && version & WIDGET_WRITES != 0 {
                if let Err(error) = &result {
                    eprintln!("nidara-shell: the bar panel's write: {error}");
                }
                if version == WIDGET_WRITES | self.panel_generation
                    && let Some(p) = &mut self.widget_panel
                {
                    p.write_finished(&result);
                    self.refresh(w);
                }
                continue;
            }
            if version & (1u64 << 63) != 0 {
                if self
                    .cc
                    .editor
                    .write_finished(version & !(1u64 << 63), result)
                {
                    self.refresh(w);
                }
                continue;
            }
            if version != self.cc.view_id() {
                continue;
            }
            if let Some(d) = &mut self.cc.detail {
                d.error = result.clone().err().unwrap_or_default();
                if let Err(error) = &result {
                    eprintln!("nidara-shell: Control Center action: {error}");
                    d.write_failed();
                }
            } else if result.is_err() {
                self.cc.write_failed();
            }
            self.refresh(w);
        }
        self.sync_popup(w);
        Ok(())
    }

    fn idle(&mut self, w: &mut Surface) -> nk_wayland::Result<()> {
        if std::mem::take(&mut self.panel_due) {
            self.sync_panel_layer(w);
        }
        if self.follow_switcher(w) || self.switcher.waiting || self.overview.waiting {
            self.refresh(w);
        }
        for id in [self.strip_id, self.titles_id, self.close_id, self.mode_id] {
            if self.host.view(id).animating()
                && let Some(look) = self.look.as_mut()
                && self.host.view_mut(id).tick(&mut look.text).is_some()
            {
                w.redraw();
            }
        }
        let now = Instant::now();
        if self.overview.moving(now) {
            self.relayout_row();
            w.redraw();
        } else if self.overview.landed(now) {
            self.refresh(w);
        }
        if self.host.view(self.switcher_id).animating()
            && let Some(look) = self.look.as_mut()
            && self
                .host
                .view_mut(self.switcher_id)
                .tick(&mut look.text)
                .is_some()
        {
            self.switcher_due = true;
        }
        if std::mem::take(&mut self.switcher_due) {
            self.sync_switcher_layer(w);
        }
        if self.follow_indicator(w) {
            self.refresh(w);
        }
        if self.host.view(self.indicator_id).animating()
            && let Some(look) = self.look.as_mut()
        {
            let view = self.host.view_mut(self.indicator_id);
            self.indicator_due |= view.tick(&mut look.text).is_some();
        }
        if std::mem::take(&mut self.indicator_due) {
            self.sync_indicator_layer(w);
        }
        if self.indicator_appear.moving(now) {
            w.redraw();
            self.indicator_moved = true;
        } else if std::mem::take(&mut self.indicator_moved) {
            self.refresh(w);
        }
        if self.menu.is_none() && self.look.as_mut().is_some_and(Look::refresh) {
            self.refresh(w);
        }
        let list = self.host.list().is_some_and(|(_, m)| m.animating());
        if list || self.host.held().is_some_and(nk::shell::Held::animating) {
            self.sync_popup(w);
        }
        if self.cc_appear.moving(std::time::Instant::now()) {
            w.redraw();
            self.cc_moved = true;
        } else if std::mem::take(&mut self.cc_moved) {
            // It has gone: the surface goes back to its strip.
            self.refresh(w);
        }
        if self.panel_appear.moving(std::time::Instant::now()) {
            w.redraw();
            self.panel_moved = true;
        } else if std::mem::take(&mut self.panel_moved) {
            if !self.widget_open() {
                self.widget_panel = None;
            }
            self.refresh(w);
        }
        self.nc_sync_appear();
        if self.nc_appear.moving(std::time::Instant::now()) {
            w.redraw();
            self.nc_moved = true;
        } else if std::mem::take(&mut self.nc_moved) {
            self.refresh(w);
        }
        if self.nc_open() {
            self.nc_view_tick(w);
        }
        self.banners_tick(w);
        self.sync_tooltip(w);
        if let Some(look) = self.look.as_mut()
            && self
                .host
                .view_mut(self.row_id)
                .tick(&mut look.text)
                .is_some()
        {
            // The island's pieces take the pointer where they are, not where they were.
            self.sync_input(w);
            w.redraw();
            if !self.host.view(self.row_id).animating() {
                self.publish_semantics(w);
            }
        }
        if self.cc_detail_animating()
            && let (Some(d), Some(look)) = (self.cc.detail.as_mut(), self.look.as_mut())
            && d.tick(self.host.view_mut(self.cc_id), &mut look.text)
        {
            w.redraw();
        }
        if self.widget_visible()
            && let (Some(p), Some(look)) = (self.widget_panel.as_mut(), self.look.as_mut())
            && p.animating(self.host.view(self.panel_id))
            && p.tick(self.host.view_mut(self.panel_id), &mut look.text)
        {
            w.redraw();
        }
        if self.widget_open() && self.widget_panel.as_ref().is_some_and(|p| p.pending_due()) {
            self.refresh(w);
        }
        if self.cc_open()
            && (self
                .cc
                .detail
                .as_ref()
                .is_some_and(|d| d.pending_due() || d.running(&self.frame.status))
                || self.cc.pending_due())
        {
            // A switch or tile the service never confirmed goes back to what it says.
            self.refresh(w);
        }
        let minute = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs()
            / 60;
        if self.nc_open() && minute != self.nc_view.minute {
            self.refresh(w);
        }
        if self
            .card_focus
            .as_ref()
            .is_some_and(|p| p.3.elapsed() >= std::time::Duration::from_secs(2))
        {
            let (instance, content, _, _) = self.card_focus.take().unwrap();
            self.card_error(instance, content, "shell.notification.focus-failed");
            self.refresh(w);
            eprintln!("nidara-shell: notification keyboard focus timed out");
        }
        if self.cc_open()
            && self.cc.detail.as_ref().is_some_and(|d| d.page == "media")
            && self.frame.status.media.as_ref().is_some_and(|m| m.playing)
        {
            self.refresh(w);
        }
        let capture = crate::capture::state();
        if capture != self.frame.status.capture {
            Arc::make_mut(&mut self.frame).status.capture = capture;
            self.refresh(w);
        }

        let at = Instant::now();
        if self.chip_due.is_some_and(|(_, due)| at >= due)
            && let Some((a, _)) = self.chip_due.take()
            && self.island_shown.front == a
        {
            self.click(Item::Island(a), None, w);
        }
        // A pause grew long, or the player's panel closed: the island shows something else.
        if self.island.shown(at) != self.island_shown {
            self.refresh(w);
        }
        if !self.bars_move() {
            self.bars.1 = None;
        } else if self
            .bars
            .1
            .is_none_or(|t| at.duration_since(t).as_millis() >= u128::from(BARS_MS))
        {
            self.bars = (self.bars.0 + BARS_STEP, Some(at));
            self.relayout_row();
            w.redraw();
        }
        // Where the track is, once a second: its clock counts no less.
        if self.widget_open()
            && self
                .widget_panel
                .as_ref()
                .is_some_and(|p| p.running(&self.frame.status))
            && at.duration_since(self.panel_told) >= std::time::Duration::from_secs(1)
        {
            self.panel_told = at;
            self.refresh(w);
        }
        if self.frame.cover_asset(w.scale()).is_some() != self.row_cover {
            self.refresh(w);
        }

        // The launcher's own picture came (or went): the row shows it instead of the mark.
        if self.frame.launcher_asset(w.scale()).is_some() != self.row_launcher {
            self.refresh(w);
        }
        let now = self.now();
        if now != self.clock {
            self.clock = now;
            self.refresh(w);
        }
        Ok(())
    }

    fn paint(&mut self, f: nk_wayland::Frame) -> nk_wayland::Result<nk_wayland::Painted> {
        // What the bar painted, its panel's layer paints next (`idle`).
        self.panel_due |= self.host.float_layer(self.panel_id).is_some();
        self.switcher_due |= self.switcher.shown.is_some();
        self.indicator_due |= self.indicator.any();
        self.root_material = f.material;
        if self.frame.locked || self.look.is_none() {
            self.raster.reset();
            return Ok(Canvas::new(f.pixel_width, f.pixel_height, f.scale)
                .finish()
                .into());
        }
        // Each panel as it appears or goes (the host moves its paint and its glass alike).
        let now = std::time::Instant::now();
        let cc = self
            .cc_visible()
            .then(|| (self.cc_appear.frame(now), self.panel_pivot()));
        self.host.set_appear(self.cc_id, cc);
        let panel = self
            .widget_visible()
            .then(|| (self.panel_appear.frame(now), self.widget_pivot()));
        self.host.set_appear(self.panel_id, panel);
        let indicator = self
            .indicator
            .any()
            .then(|| (self.indicator_appear.frame(now), self.indicator_at()));
        self.host.set_appear(self.indicator_id, indicator);
        let nc = self
            .nc_visible()
            .then(|| (self.nc_appear.frame(now), self.panel_pivot()));
        self.host.set_appear(self.nc_id, nc);
        let strip = self.overview.visible(now) && !self.frame.hidden;
        let strip_pane = self
            .overview
            .pane(self.host.view(self.strip_id).bounds(), now);
        let content = strip.then(|| (self.overview.content(now), (0., 0.)));
        self.host.set_appear(self.strip_id, content);
        self.host.set_appear(self.mode_id, content);
        let titles = &mut self.overview.titles;
        let titles = (strip && titles.visible(now)).then(|| (titles.frame(now), (0., 0.)));
        self.host.set_appear(self.titles_id, titles);
        let closes = titles.filter(|_| self.overview.closes());
        self.host.set_appear(self.close_id, closes);
        if !self.frame.hidden
            && let Some(glyphs) = self.row_glyphs.as_mut()
        {
            glyphs.set_pictures(crate::bar_row::pictures(
                self.frame.launcher_asset(f.scale).as_ref(),
                self.frame.cover_asset(f.scale).as_ref(),
                &self.frame.tray,
            ));
        }
        let (row_id, cc_id, panel_id, nc_id) = (self.row_id, self.cc_id, self.panel_id, self.nc_id);
        let (switcher_id, switcher) = (self.switcher_id, &mut self.switcher);
        let (indicator_id, indicator) = (self.indicator_id, &mut self.indicator);
        let (strip_id, titles_id, close_id) = (self.strip_id, self.titles_id, self.close_id);
        let mode_id = self.mode_id;
        let overview = &mut self.overview;
        let look = self.look.as_mut().unwrap();
        // No compositor glass: each piece on an opaque base of its own (D5).
        let fallback = (!f.material).then_some(look.window.tokens.dropdown.menu.background);
        let (frame, layout, cc_model, row_glyphs) = (
            &self.frame,
            &self.layout,
            &mut self.cc,
            &mut self.row_glyphs,
        );
        let (widget_panel, nc_view, banners, icons, name) = (
            &mut self.widget_panel,
            &mut self.nc_view,
            &mut self.banners,
            &mut self.icons,
            &self.name,
        );
        let art = crate::notification_card::Artwork {
            theme: &frame.notification_theme,
            catalogue: &frame.catalogue,
            namespace: name,
            scale: f.scale,
        };
        // A program that plays shows its own icon in the volume and media pages.
        look.glyphs.set_app_icon_theme(&frame.notification_theme);
        let host = &mut self.host;
        let mut failed = vec![];
        // Kept from frame to frame: a change repaints only what it changed (#1200 point 3).
        let (pixels, changed) =
            self.raster
                .paint((f.pixel_width, f.pixel_height), f.scale, 0, |c| {
                    failed = host.paint(c, |id, view, c| {
                        let mut glyph = |name: &str, size: f64| {
                            if name.is_empty() {
                                return None;
                            }
                            icons.as_mut()?.get(name, size.round() as u32).ok()
                        };
                        if id == row_id {
                            if frame.hidden {
                                return Ok(());
                            }
                            if let Some(base) = fallback {
                                for g in &layout.glass {
                                    c.rounded_rect(rect(*g), g[3] / 2., base);
                                }
                            }
                            // The row: the kit's view, its pictures as they are ready.
                            return match row_glyphs.as_mut() {
                                Some(glyphs) => view.paint_with_glyphs(c, glyphs, f.material),
                                None => Ok(()),
                            };
                        }
                        if id == cc_id {
                            cc_model.paint(view, c, look, &frame.status, fallback);
                            Ok(())
                        } else if id == strip_id {
                            overview.paint(view, c, Some(strip_pane), fallback)
                        } else if [titles_id, close_id, mode_id].contains(&id) {
                            overview.paint(view, c, None, fallback)
                        } else if id == switcher_id {
                            switcher.paint(view, c, fallback)
                        } else if id == indicator_id {
                            indicator.paint(view, c, fallback)
                        } else if id == panel_id {
                            if let Some(p) = widget_panel.as_mut() {
                                p.paint(view, c, &mut look.glyphs, fallback);
                            }
                            Ok(())
                        } else if id == nc_id {
                            nc_view.paint(view, c, &mut glyph, &art, f.material)
                        } else {
                            banners.paint(view, c, &mut glyph, &art, f.material)
                        }
                    });
                    Ok(())
                })?;
        for (id, e) in failed {
            let what = if id == self.row_id {
                "the bar row"
            } else if id == self.nc_id {
                "the NC view"
            } else {
                "the banners"
            };
            eprintln!("nidara-shell: {what} cannot be drawn: {e}");
        }
        Ok(nk_wayland::Painted::kept(pixels, changed))
    }

    fn committed(&mut self, _commit: u64) {
        #[cfg(feature = "visual-inspector")]
        crate::inspection::record(
            "bar",
            _commit,
            &[
                ("page", self.host.inspection_view(self.row_id)),
                ("banner", self.host.inspection_view(self.banner_id)),
                ("nc", self.host.inspection_view(self.nc_id)),
                ("cc", self.host.inspection_view(self.cc_id)),
                ("panel", self.host.inspection_view(self.panel_id)),
                ("switcher", self.host.inspection_view(self.switcher_id)),
                ("indicator", self.host.inspection_view(self.indicator_id)),
                ("overview", self.host.inspection_view(self.strip_id)),
                ("titles", self.host.inspection_view(self.titles_id)),
                ("mode", self.host.inspection_view(self.mode_id)),
            ],
        );
    }
    fn material(&self) -> Option<Material> {
        if self.frame.locked
            || self.layout.glass.is_empty()
            || self.frame.hidden
                && self
                    .banners
                    .cards(self.host.view(self.banner_id))
                    .is_empty()
                && !self.nc_visible()
        {
            return None;
        }
        let mut panes: Vec<Pane> = self
            .layout
            .glass
            .iter()
            .enumerate()
            // The island is the row's own group of glass (below), wherever its pieces are.
            .filter(|(n, _)| !self.frame.hidden && *n != 1)
            .map(|(_, g)| Pane {
                x: g[0],
                y: g[1],
                width: g[2],
                height: g[3],
                radius: g[3] / 2.,
                exponent: 2.,
                pointer: None,
            })
            .collect();
        // The overview open: the middle capsule is its strip, and what the strip covers goes.
        let now = Instant::now();
        let mut fading = vec![];
        if !self.frame.hidden && self.overview.visible(now) {
            let shown = self.shown_groups();
            let strip = self.host.view(self.strip_id).bounds();
            let sides = std::mem::take(&mut panes);
            panes.push(self.overview.pane(strip, now));
            match shown[0] {
                s if s < 1. => fading.extend(sides.into_iter().map(|p| (p, s))),
                _ => panes.extend(sides),
            }
        }
        // Over a fullscreen window the bar's capsules are gone: the first banner, or the
        // centre's first card, is the material's base.
        let base = self
            .frame
            .hidden
            .then(|| self.banners.first_pane(self.host.view(self.banner_id)))
            .flatten();
        if self.frame.hidden {
            panes = base.into_iter().collect();
            if self.nc_visible() && panes.is_empty() {
                panes.extend(self.nc_view.first_pane(self.host.view(self.nc_id)));
            }
            if panes.is_empty() {
                return None;
            }
        }
        let tokens = self.frame.tokens.as_ref()?;
        let mut material = crate::material::piece(
            tokens,
            if self.frame.hidden {
                "controlCenter"
            } else {
                "control"
            },
            true,
            self.frame.reduce_transparency,
            panes[0],
        )?;
        material.shapes = panes;
        for (pane, opacity) in fading.into_iter().filter(|(_, o)| *o > 0.) {
            material.groups.push(nk_wayland::Group {
                fusion: None,
                clip: None,
                opacity,
                tone: material.tone,
                shadow: material.shadow,
                shapes: vec![pane],
            });
        }
        if !self.frame.hidden && !self.overview.visible(now) {
            let row = self.host.view(self.row_id);
            let (groups, _) = row.glass(material.tone, material.shadow);
            let island = groups.into_iter().filter(|g| g.fusion.is_some());
            material.groups.extend(island);
        }
        let reduce = self.frame.reduce_transparency;
        let nc_piece =
            crate::material::piece(tokens, "controlCenter", true, reduce, material.shapes[0]);
        let banner_piece = self
            .banners
            .first_pane(self.host.view(self.banner_id))
            .and_then(|pane| crate::material::piece(tokens, "controlCenter", true, reduce, pane));
        // Every view's glass, bottom to top, each moved with its appearing by the host.
        let glass = self.host.glass(|id, view| {
            if id == self.row_id {
                // The row's hover and press washes: the kit's, on its capsules (commandment 12).
                return (!self.frame.hidden)
                    .then(|| nk::shell::ViewGlass::new(vec![], view.frame().states.clone()));
            }
            if id == self.cc_id {
                let (groups, veils) = self.cc.glass(tokens, reduce);
                let states = self.cc.states(view, &self.frame.status);
                return Some(nk::shell::ViewGlass {
                    groups,
                    states,
                    veils,
                });
            }
            if id == self.panel_id {
                let (groups, states) = self.widget_panel.as_ref()?.glass(view, tokens, reduce);
                return Some(nk::shell::ViewGlass::new(groups, states));
            }
            if id == self.strip_id {
                // Its pane is the capsule's, grown (above).
                let states = view.frame().states.clone();
                return Some(nk::shell::ViewGlass::new(vec![], states));
            }
            if [self.titles_id, self.close_id, self.mode_id].contains(&id) {
                let piece = nc_piece.as_ref()?;
                let (groups, states) = view.glass(piece.tone, piece.shadow);
                return Some(nk::shell::ViewGlass::new(groups, states));
            }
            if id == self.switcher_id {
                let (groups, states) = self.switcher.glass(view, tokens, reduce)?;
                return Some(nk::shell::ViewGlass::new(groups, states));
            }
            if id == self.indicator_id {
                let (groups, states) = self.indicator.glass(view, tokens, reduce)?;
                return Some(nk::shell::ViewGlass::new(groups, states));
            }
            if id == self.nc_id {
                let nc = nc_piece.as_ref()?;
                let (groups, states) = self.nc_view.glass(view, nc.tone, nc.shadow);
                return Some(nk::shell::ViewGlass::new(groups, states));
            }
            let card = banner_piece.as_ref()?;
            let (mut groups, states) = self.banners.glass(view, card.tone, card.shadow);
            // The base is that card already: it is not glass twice.
            if let Some(b) = base {
                groups.retain(|g| {
                    !g.shapes.first().is_some_and(|p| {
                        (p.x, p.y, p.width, p.height) == (b.x, b.y, b.width, b.height)
                    })
                });
            }
            Some(nk::shell::ViewGlass::new(groups, states))
        });
        material.groups.extend(glass.groups);
        material.states.extend(glass.states);
        material.veils.extend(glass.veils);
        Some(material)
    }
}

/// Along the top, reserving the strip, `height` tall: the strip and its shadow's room,
/// or the whole output while the Control Center is open (and then the keyboard, for
/// Escape).
fn placement(height: u32, open: bool) -> ShellSurfacePlacement {
    ShellSurfacePlacement {
        anchor: Edges::TOP | Edges::LEFT | Edges::RIGHT,
        size: (0, height),
        exclusive_zone: m::BAR_H as i32,
        margin: [0; 4],
        keyboard: if open {
            KeyboardMode::OnDemand
        } else {
            KeyboardMode::None
        },
    }
}

/// One bar's whole life on its own thread: along the top of `output`, reserving its strip.
pub fn run(bar: Bar, output: ShellSurfaceOutput, wake: WakeSource) -> nk_wayland::Result<()> {
    nk_wayland::run_layer(
        bar,
        Options {
            material: true,
            map: true,
            app_id: NAMESPACE,
            title: "",
            size: (0, HEIGHT),
            require_material: None,
        },
        ShellSurfaceSpec {
            namespace: NAMESPACE,
            output: Some(output),
            layer: ShellSurfaceLevel::Top,
            placement: placement(HEIGHT, false),
        },
        Some(wake),
        Instant::now(),
    )
}

impl Drop for Bar {
    fn drop(&mut self) {
        crate::ccaux::mapped(&self.name, false);
    }
}

#[cfg(test)]
mod preference_tests {
    use super::*;

    #[test]
    fn menus_keep_the_bar_controls_available_to_a_reader() {
        let activate = vec![Action::Activate];
        let menu = Tree {
            root: 1000,
            nodes: [(1000, Node::new(1000, Role::Menu, "System"))].into(),
        };
        let mut bar = Tree {
            root: ROOT,
            nodes: [(ROOT, Node::new(ROOT, Role::Window, "Bar"))].into(),
        };
        let controls = [2, 5, 6, 7];
        for id in controls {
            let mut node = Node::new(id, Role::Button, "Bar button");
            node.actions = activate.clone();
            bar.nodes.insert(id, node);
        }

        append_menu_semantics(&mut bar, menu, |id| controls.contains(&id));

        for id in controls {
            assert_eq!(bar.nodes[&id].actions, activate);
        }
    }

    #[test]
    fn title_switch_removes_its_slot_and_glass_width() {
        let off = crate::prefs::Bar::read(false, "nidara", []);
        let (glass, items) = m::left_group(off.show_title.then_some(80.));
        assert_eq!((glass, items), m::group(m::MARGIN, &[Content::Icon]));
        let (with_title, items) = m::left_group(Some(80.));
        assert_eq!(items.len(), 2);
        assert!(with_title[2] > glass[2]);
    }

    #[test]
    fn hidden_tray_uses_sni_id_and_ignores_unrelated_keys() {
        let tray = ["one", "two", "shell:search"]
            .map(|id| crate::tray::TrayItem {
                id: id.into(),
                handle: format!("handle-{id}"),
                generation: 1,
                title: "Same title".into(),
                pid: None,
                item_is_menu: false,
                menu: false,
                icon: None,
            })
            .to_vec();
        let frame = BarFrame {
            prefs: Arc::new(crate::prefs::Bar::read(
                true,
                "nidara",
                ["tray:two", "tray:handle-one", "shell:search"],
            )),
            tray: Arc::new(tray),
            ..BarFrame::default()
        };
        assert!(frame.tray_visible(0));
        assert!(!frame.tray_visible(1));
        assert!(frame.tray_visible(2));
    }

    #[test]
    fn launcher_requests_only_absolute_paths_at_the_output_scale() {
        let mut frame = BarFrame::default();
        for preset in ["nidara", "arch", "relative.png"] {
            frame.prefs = Arc::new(crate::prefs::Bar::read(true, preset, []));
            assert!(frame.launcher_key(1.25).is_none());
        }
        frame.prefs = Arc::new(crate::prefs::Bar::read(true, "/tmp/custom.png", []));
        assert!(matches!(
            frame.launcher_key(1.25),
            Some(crate::icon_memory::Key::Image { path, side: 23, .. }) if path == "/tmp/custom.png"
        ));
    }
}
