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
use crate::popup::{Outcome, Popup};
use nk_a11y::{Action, Bounds, Node, NodeId, Role, Tree};
use nk_render::{Canvas, Color, ImageFit};
use nk_text::{Rect, TextBackend, TextStyle};
use nk_wayland::{
    Application, Edges, Event, KeyboardMode, LayerLevel, LayerOutput, LayerPlacement, LayerSpec,
    Material, Options, Pane, Surface, WakeSource,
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
const TEXT_SIZE: f32 = 12.;
/// The one hover, 8 % ink (owner, 2026-10-06).
const HOVER: f32 = 0.08;
/// Dot inks: the active one full, an occupied one dim, an empty one faint (the TS bar's
/// text, text-dim and surface-hover in the dark skin).
const DOT_OCCUPIED: f32 = 0.55;
const DOT_EMPTY: f32 = 0.18;

/// What the hub tells one bar.
#[derive(Clone, Debug, Default)]
pub struct BarFrame {
    pub history: Arc<Vec<crate::notifications::Banner>>,
    pub nc_open: bool,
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
    /// The focused window's app, when that window is on this output.
    pub app: Option<String>,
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

    fn launcher_asset(&self, scale: f64) -> Option<Arc<crate::icon_memory::Asset>> {
        let key = self.launcher_key(scale)?;
        let memory = crate::icon_memory::global()?;
        memory.request(key.clone());
        memory.get(&key)
    }
}

/// What a bar item is, and so what a click on it does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Item {
    /// Nidara's mark: the system menu.
    Logo,
    /// The focused app's name, or the desktop's.
    Title,
    /// The workspace dots.
    Island,
    /// A tray item, by its place in the frame's tray: the apps' icons come first.
    Tray(usize),
    /// One of the default widgets, before the Control Center.
    Widget(Widget),
    /// The Control Center's button.
    ControlCenter,
    /// The clock: the notifications.
    Clock,
}

/// The TS bar's four default widgets, in its order (category, then `barOrder`): focus
/// (utilities, 20), battery (40), Wi-Fi (80), volume (90). Each is shown only while it has
/// something to say: focus while Do Not Disturb is on, the others while their hardware
/// and service are there.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Widget {
    Focus,
    Battery,
    Wifi,
    Volume,
}

impl Widget {
    /// The panel of its own a widget opens under its capsule (#1305): never the Control
    /// Center, nor a page of it.
    fn own_panel(self) -> Option<crate::bar_panel::Which> {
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
fn widget_icon(w: Widget, s: &crate::status::Status) -> Option<&'static str> {
    use crate::status::{volume_icon, wifi_icon};
    match w {
        Widget::Focus => Some("nd-notifications-disabled"),
        Widget::Battery => None,
        Widget::Wifi => s.wifi.map(wifi_icon),
        Widget::Volume => s.volume.map(volume_icon),
    }
}

/// Where everything is, for one width and one frame.
#[derive(Clone, Debug, Default, PartialEq)]
struct Layout {
    glass: Vec<[f64; 4]>,
    /// Each clickable item and its box.
    items: Vec<(Item, [f64; 4])>,
    title: String,
    clock: String,
    dots: Vec<Dot>,
}

type CcLayer = (nk_wayland::LayerId, (u32, u32), [f64; 4]);
pub struct Bar {
    locale_generation: u64,
    /// The kit's host for the views on this surface (#1296): it holds them, routes the
    /// pointer to the one under it and answers a reader for each. The notification centre
    /// sits under the banners, so a banner over the open centre takes the press.
    host: nk::Host,
    banner_id: nk::ViewId,
    nc_id: nk::ViewId,
    /// The control centre's grid; its detail pages and edit mode route their own pointer.
    cc_id: nk::ViewId,
    /// A widget's own panel (`bar_panel.rs`, #1305), never the Control Center.
    panel_id: nk::ViewId,
    widget_panel: Option<crate::bar_panel::Panel>,
    /// It appearing and going, as the Control Center (`nk::Appear`).
    panel_appear: nk::Appear,
    panel_moved: bool,
    /// Each widget panel's number: its writes answer only it.
    panel_generation: u64,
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
    surface_mode: Option<(LayerPlacement, LayerLevel)>,
    name: String,
    frames: Receiver<Arc<BarFrame>>,
    frame: Arc<BarFrame>,
    requests: Sender<crate::hub::Request>,
    bus: Option<zbus::blocking::Connection>,
    look: Option<Look>,
    tried_look: bool,
    logo: Option<nk_icons::Icon>,
    cc_icon: Option<Arc<nk_icons::Icon>>,
    icons: Option<nk_icons::Icons>,
    glyphs: std::collections::HashMap<&'static str, Option<Arc<nk_icons::Icon>>>,
    width: f64,
    hover: Option<Item>,
    pointer: (f64, f64),
    layout: Layout,
    clock: String,
    order: m::Order,
    input: Vec<[i32; 4]>,
    transients: nk::TransientGroup<BarPanel>,
    /// A menu of the bar or the tray, while open.
    popup: Option<Popup>,
    popups: u64,
    /// A chosen row waiting for its activation token.
    pending: Option<(nk_wayland::TokenRequest, Command)>,
    waker: nk_wayland::Waker,
    a11y: Option<nk_a11y::bridge::Bridge>,
    a11y_failed: bool,
    a11y_requests: Option<Receiver<(u64, nk_a11y::Request)>>,
    revision: u64,
    shape: Vec<(NodeId, Role, Vec<Action>, String)>,
    /// This output's logical origin: tray calls take global points.
    origin: (i32, i32),
    /// The frame's tray icons, ready to draw, and the tray they were made for.
    /// The open tray menu's session and its item.
    tray_menu: Option<(String, usize)>,
    tray_replies: (Sender<TrayReply>, Receiver<TrayReply>),
    cc: crate::cc::Cc,
    /// The Control Center appearing and going: its glass forms, its content comes after
    /// (the kit's `Appear`, #764).
    cc_appear: nk::Appear,
    cc_moved: bool,
    /// The notification centre appearing and going, as the Control Center (`nk::Appear`).
    nc_appear: nk::Appear,
    nc_moved: bool,
    cc_layers: std::collections::HashMap<&'static str, CcLayer>,
    cc_menu_layer: Option<(nk_wayland::LayerId, [f64; 4])>,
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
    request: nk::TransientRequest,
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
        let logo = std::fs::read(crate::paths::logo())
            .map_err(|e| e.to_string())
            .and_then(|svg| nk_icons::Icon::parse(&svg))
            .map_err(|e| eprintln!("nidara-shell: no Nidara mark for the bar: {e}"))
            .ok();
        let mut icons = nk_icons::Icons::new("", &[], &crate::paths::icon_reference())
            .map_err(|e| eprintln!("nidara-shell: no interface icons for the bar: {e}"))
            .ok();
        let cc_icon = icons
            .as_mut()
            .and_then(|i| i.get("nd-control-center", 18).ok());
        let order = glib::DateTime::from_local(2001, 2, 3, 0, 0, 0.)
            .ok()
            .and_then(|d| d.format("%x").ok())
            .map_or(m::Order::DayFirst, |s| m::order_of(&s));
        let mut host = nk::Host::new();
        let cc_id = host.add(crate::cc::grid_view(), nk::Takes::Bounds);
        host.show(cc_id, false);
        let nc_id = host.add(
            nk::HostView::new(crate::nc_view::REGIONS),
            nk::Takes::Bounds,
        );
        host.show(nc_id, false);
        let panel_id = host.add(
            nk::HostView::new(crate::bar_panel::REGIONS),
            nk::Takes::Bounds,
        );
        host.show(panel_id, false);
        let banner_id = host.add(
            nk::HostView::new(crate::banner_view::REGIONS),
            nk::Takes::Panes,
        );
        Self {
            locale_generation: crate::i18n::generation(),
            host,
            banner_id,
            nc_id,
            cc_id,
            panel_id,
            widget_panel: None,
            panel_appear: nk::Appear::new(nk::AppearStyle::POP, false),
            panel_moved: false,
            panel_generation: 0,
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
            requests,
            bus,
            look: None,
            tried_look: false,
            logo,
            cc_icon,
            icons,
            glyphs: Default::default(),
            width: 0.,
            hover: None,
            pointer: (-1., -1.),
            layout: Layout::default(),
            clock: String::new(),
            order,
            input: vec![],
            transients: nk::TransientGroup::default(),
            popup: None,
            popups: 0,
            pending: None,
            waker,
            a11y: None,
            a11y_failed: false,
            a11y_requests: None,
            revision: 0,
            shape: vec![],
            origin,
            tray_menu: None,
            tray_replies: std::sync::mpsc::channel(),
            cc: crate::cc::Cc::new(),
            cc_appear: nk::Appear::new(nk::AppearStyle::POP, false),
            cc_moved: false,
            nc_appear: nk::Appear::new(nk::AppearStyle::POP, false),
            nc_moved: false,
            cc_layers: Default::default(),
            cc_menu_layer: None,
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

    fn style(&self) -> Option<TextStyle> {
        let mut s = self.look.as_ref()?.base.clone();
        s.size = TEXT_SIZE;
        Some(s)
    }

    /// A text's width as drawn.
    fn measure(&mut self, text: &str) -> f64 {
        let Some(style) = self.style() else {
            return 0.;
        };
        let Some(look) = self.look.as_mut() else {
            return 0.;
        };
        look.text
            .layout(text, &style, f32::MAX)
            .map_or(0., |l| f64::from(l.measured_size().width))
    }

    /// `text` cut to `room`, an ellipsis where it is cut.
    fn fit(&mut self, text: &str, room: f64) -> String {
        if self.measure(text) <= room {
            return text.to_string();
        }
        let mut cut = text.to_string();
        while let Some((at, _)) = cut.grapheme_indices(true).next_back() {
            cut.truncate(at);
            let candidate = format!("{}…", cut.trim_end());
            if self.measure(&candidate) <= room || cut.is_empty() {
                return candidate;
            }
        }
        String::new()
    }

    fn relayout(&mut self) {
        let width = self.width;
        let dots = m::dots(&self.frame.workspaces, &self.name);
        let island_w = m::island_width(&dots);
        let room = m::title_room(width, island_w, &[Content::Icon]);
        let title = self.frame.prefs.show_title.then(|| {
            if let Some(app) = self.frame.app.clone() {
                return self.fit(&app, room);
            }
            let title =
                |key| m::desktop_title(&self.frame.workspaces, &self.name, &crate::i18n::text(key));
            let full = title("overview.workspace");
            let short = title("shell.bar.workspace-short");
            if full == short {
                return self.fit(&full, room);
            }
            for text in [full, short] {
                if self.measure(&text) <= room {
                    return text;
                }
            }
            String::new()
        });
        let (left, left_items) = m::left_group(title.as_ref().map(|title| self.measure(title)));
        let island = [
            ((width - island_w) / 2.).round(),
            m::TOP,
            island_w,
            m::CAPSULE_H,
        ];
        let clock = self.clock.clone();
        let clock_w = self.measure(&clock);
        let visible_tray: Vec<_> = (0..self.frame.tray.len())
            .filter(|&index| self.frame.tray_visible(index))
            .collect();
        let tray = visible_tray.len();
        let shown = widgets(&self.frame.status);
        let mut right_content = vec![Content::Icon; tray + shown.len()];
        right_content.extend([Content::Icon, Content::Text(clock_w)]);
        let right_w: f64 = m::group(0., &right_content).0[2];
        let (right, right_items) = m::group(width - m::MARGIN - right_w, &right_content);
        let n = tray + shown.len();
        self.layout = Layout {
            glass: vec![left, island, right],
            items: [Item::Logo, Item::Title]
                .into_iter()
                .zip(left_items)
                .chain([(Item::Island, island)])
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
        };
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
        if !grab || self.cc.editor.active || self.nc_visible() {
            return whole;
        }
        let bottom = |r: [f64; 4]| r[1] + r[3];
        let mut lowest = f64::from(HEIGHT);
        if self.cc_visible() {
            lowest = lowest
                .max(bottom(self.cc.panel()))
                .max(bottom(self.host.view(self.cc_id).bounds()));
        }
        if self.widget_visible() {
            lowest = lowest.max(bottom(self.host.view(self.panel_id).bounds()));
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
    fn sync_surface(&mut self, w: &mut Surface) {
        let banners = !self
            .banners
            .cards(self.host.view(self.banner_id))
            .is_empty()
            && !self.frame.locked;
        let focus = self.card_focus.is_some() || self.card_keyboard;
        let open = self.cc_visible() || self.nc_visible() || self.widget_visible();
        let height = if open || banners || focus {
            self.reach(banners || focus, w.capabilities().focus_grab)
        } else {
            HEIGHT
        };
        let mut placement = placement(height, open);
        if focus || self.nc_open() || self.cc.editor.active {
            placement.keyboard = KeyboardMode::Exclusive;
        }
        let level = if banners || self.nc_open() {
            LayerLevel::Overlay
        } else {
            LayerLevel::Top
        };
        let mode = (placement, level);
        if self.surface_mode != Some(mode) {
            if let Err(e) = w.set_layer_placement(placement) {
                eprintln!("nidara-shell: banner surface: {e}");
            }
            if let Err(e) = w.set_layer_level(level) {
                eprintln!("nidara-shell: banner stacking: {e}");
            }
            self.surface_mode = Some(mode);
        }
    }
    fn item_at(&self, (x, y): (f64, f64)) -> Option<Item> {
        self.layout
            .items
            .iter()
            .find(|(_, r)| x >= r[0] && x < r[0] + r[2] && y >= r[1] && y < r[1] + r[3])
            .map(|(i, _)| *i)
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
        let panel = !self.frame.locked && (self.cc_open() || self.nc_open() || self.widget_open());
        let grab = w.set_focus_grab(panel);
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
            self.sync_views();
            let strip = self
                .layout
                .glass
                .iter()
                .filter(|_| !self.frame.hidden)
                .copied();
            let cards = self
                .banners
                .cards(self.host.view(self.banner_id))
                .into_iter()
                .map(|(_, r)| r);
            let open: Vec<[f64; 4]> = if panel {
                let cc = self.cc_open().then(|| self.cc.panel());
                self.host.pointer_rects().into_iter().chain(cc).collect()
            } else {
                vec![]
            };
            strip.chain(cards).chain(open).map(glass).collect()
        };
        if input != self.input {
            let region = (input != [WHOLE]).then_some(&input[..]);
            if let Err(e) = w.set_input_region(region) {
                eprintln!("nidara-shell: the bar's input region: {e}");
            }
            self.input = input;
        }
    }

    /// Draw the open menu for what Hyalo configured, when anything changed.
    fn sync_popup(&mut self, w: &mut Surface) {
        let (Some(popup), Some(look)) = (self.popup.as_mut(), self.look.as_mut()) else {
            return;
        };
        match popup.sync(w, look) {
            Ok(true) => self.publish_semantics(w),
            Ok(false) => {}
            Err(e) => {
                eprintln!("nidara-shell: the bar's menu cannot be drawn: {e}");
                self.dismiss_panel(BarPanel::Menu, w);
            }
        }
    }

    fn close_popup(&mut self, w: &mut Surface) {
        if let Some(p) = self.popup.take() {
            p.close(w);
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
        self.host.show(self.nc_id, self.nc_open());
        self.host.show(self.panel_id, self.widget_open());
        self.host
            .show(self.cc_id, self.cc_open() && self.cc.view_shown());
        self.host.clip(self.cc_id, self.cc.view_clip());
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
        let under = (r[0] + r[2] / 2., m::TOP + m::CAPSULE_H + crate::cc::HANG);
        // Another widget's panel goes at once: this one is new, not that one moving.
        *self.host.view_mut(self.panel_id) = nk::HostView::new(crate::bar_panel::REGIONS);
        self.panel_generation += 1;
        let mut panel = crate::bar_panel::Panel::new(which, under, self.panel_generation);
        panel.max_height = self.output_height as f64;
        self.widget_panel = Some(panel);
        self.activate_panel(BarPanel::Widget, w);
        let reduced = self
            .look
            .as_ref()
            .is_some_and(|l| l.appearance.reduced_motion);
        self.panel_appear
            .set(true, std::time::Instant::now(), reduced);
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
                if action.connects()
                    && let Some(serial) = serial
                    && let Ok(request) =
                        w.request_activation_token(serial, Some(nk_platform::SESSION_PROMPT_APP_ID))
                {
                    self.cc_tokens.insert(request, (version, action));
                    return;
                }
                crate::cc::Act::Detail(action)
            }
        };
        self.widget_write(version, act);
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
        // gap the capsules keep from the output's edges (owner, #1305).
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
                title: &crate::i18n::text(if under == Item::Logo {
                    "settings.about.group.system"
                } else {
                    "shell.bar.tray"
                }),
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
            Ok(p) => {
                self.popup = Some(p);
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
        let Some(Item::Tray(i)) = self.item_at(self.pointer) else {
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
            Item::Logo | Item::ControlCenter | Item::Clock => true,
            Item::Widget(widget) => widget.own_panel().is_some(),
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
                let system = self.popup.is_some() && self.tray_menu.is_none();
                if system {
                    self.dismiss_panel(BarPanel::Menu, w);
                } else {
                    self.end_tray_menu();
                    let rows = crate::menu::system_menu(self.frame.can_settings);
                    self.open_menu(w, rows, serial, Item::Logo);
                }
            }
            // The dots open the desktops' overview, which the Rust shell does not have yet.
            Item::Island => {}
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
            Item::Widget(widget) if let Some(which) = widget.own_panel() => {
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
            (self.nc.year, self.nc.month),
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
    /// Where the Control Center is in its appearing.
    fn cc_look(&self) -> nk::AppearLook {
        self.cc_appear.look(std::time::Instant::now())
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
        for a in t.activated {
            self.nc_view_act(a, None, w);
        }
    }
    fn nc_view_key(&mut self, key: &nk_wayland::Key, w: &mut Surface) {
        use nk::KeyInput as K;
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
            && action.connects()
            && let Some(serial) = serial
            && let Ok(request) =
                w.request_activation_token(serial, Some(nk_platform::SESSION_PROMPT_APP_ID))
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
            self.widget_write(view, crate::cc::Act::Detail(action));
            self.refresh(w);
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
                if page == "clipboard" {
                    if self.cc_writer.is_none() {
                        self.cc_writer = self
                            .bus
                            .clone()
                            .map(|conn| crate::cc::Writer::new(conn, self.waker.clone()));
                    }
                    if let Some(writer) = &self.cc_writer {
                        writer.send(
                            self.cc.view_id(),
                            crate::cc::Act::Detail(crate::cc::detail::Action::ClipboardList),
                        );
                    }
                }
                return;
            }
            crate::cc::Act::Detail(crate::cc::detail::Action::Back) => {
                self.cc.back(self.host.view_mut(self.cc_id));
                return;
            }
            crate::cc::Act::Detail(crate::cc::detail::Action::Capture { mode, copy }) => {
                let job = crate::capture::Job::Screenshot {
                    mode,
                    copy,
                    output: self.name.clone(),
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
            crate::cc::Act::Detail(crate::cc::detail::Action::Record { mode, audio }) => {
                let job = crate::capture::Job::Record {
                    mode,
                    audio,
                    output: self.name.clone(),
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
    }

    fn clear_cc_layers(&mut self, w: &mut Surface) {
        for (_, (id, _, _)) in self.cc_layers.drain() {
            let _ = w.destroy_layer(id);
        }
        if let Some((id, _)) = self.cc_menu_layer.take() {
            let _ = w.destroy_layer(id);
        }
        self.cc.editor.layered = false;
        self.cc.editor.menu_layered = false;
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
            if !crate::cclayout::meta_of(id).unwrap().fixed {
                material.groups[0].shapes.push(Pane {
                    x: r[2] - 19.,
                    y: 3.,
                    width: 28.,
                    height: 28.,
                    radius: 14.,
                    exponent: 2.,
                    pointer: None,
                });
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
                    wash: [1., 1., 1., 0.12],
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
        if let Some(r) = self.cc.editor.menu_rect() {
            if self.cc_menu_layer.is_some_and(|(_, old)| old != r) {
                let (id, _) = self.cc_menu_layer.take().unwrap();
                w.destroy_layer(id)?;
            }
            let layer = if let Some((id, _)) = self.cc_menu_layer {
                id
            } else {
                let id = w.create_layer((r[2].ceil() as u32, r[3].ceil() as u32))?;
                self.cc_menu_layer = Some((id, r));
                w.set_layer_input_region(id, Some(&[]))?;
                w.set_position(id, r[0], r[1])?;
                id
            };
            let pane = Pane {
                x: 0.,
                y: 0.,
                width: r[2],
                height: r[3],
                radius: 16.,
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
            .ok_or("missing menu material")?;
            // The menu's view is laid out in its layer's space while the tiles are layers.
            self.cc.editor.menu_layered = true;
            w.paint_layer(layer, |frame| {
                let mut c = Canvas::new(frame.pixel_width, frame.pixel_height, frame.scale);
                self.cc.editor.paint_menu(&mut c, None);
                Ok(c.finish())
            })?;
            material.states = self.cc.editor.menu_states();
            w.set_layer_material(layer, Some(&material))?;
        } else {
            if let Some((id, _)) = self.cc_menu_layer.take() {
                w.destroy_layer(id)?;
            }
            self.cc.editor.menu_layered = false;
        }
        Ok(())
    }

    fn refresh(&mut self, w: &mut Surface) {
        self.nc_sync_appear();
        self.cc.detail_scale = w.scale();
        self.relayout();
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
        let mut tree = tree(
            &self.layout,
            self.width,
            self.frame.hidden,
            &self.frame.status,
            &self.frame.tray,
            self.cc_open(),
        );
        if let Some(id) = id_of(Item::Clock)
            && let Some(n) = tree.nodes.get_mut(&id)
        {
            n.states.expanded = self.nc_open();
        }
        if self.widget_open()
            && let Some(panel) = &self.widget_panel
        {
            let which = panel.which;
            let opener = ITEMS.iter().find_map(|(item, id)| match item {
                Item::Widget(widget) if widget.own_panel() == Some(which) => Some(*id),
                _ => None,
            });
            if let Some(n) = opener.and_then(|id| tree.nodes.get_mut(&id)) {
                n.states.expanded = true;
            }
            let own = panel.semantics(self.host.view_mut(self.panel_id), self.look.as_ref());
            if let Some(root) = tree.nodes.get_mut(&tree.root) {
                root.children.push(own.root);
            }
            tree.nodes.extend(own.nodes);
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
            for (node, _) in self.cc.nodes(
                self.host.view(self.cc_id),
                CC_TILES,
                &self.frame.status,
                self.look.as_ref(),
            ) {
                group.children.push(node.id);
                tree.nodes.insert(node.id, node);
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
        if let Some(menu) = self.popup.as_mut().and_then(|p| p.semantics(w)) {
            append_menu_semantics(&mut tree, menu);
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
        if shape != self.shape || cards != self.card_shape || self.revision == 0 {
            self.card_shape = cards;
            self.shape = shape;
            self.revision += 1;
        }
        match &self.a11y {
            Some(bridge) => {
                if !self.a11y_failed
                    && let Err(error) = bridge.check()
                {
                    eprintln!("nidara-shell: the bar's accessibility failed: {error}");
                    self.a11y_failed = true;
                }
                if self.a11y_failed {
                    return;
                }
                while bridge.published.try_recv().is_ok() {}
                if let Err(e) = bridge.update(self.revision, tree) {
                    eprintln!("nidara-shell: the bar's accessibility stopped: {e}");
                }
            }
            None => {
                let mut bridge = nk_a11y::bridge::Bridge::new(self.revision, tree);
                // Forwarded with this bar's waker, so a request is handled at once.
                let (requests, rx) = std::sync::mpsc::channel();
                let from = std::mem::replace(&mut bridge.requests, std::sync::mpsc::channel().1);
                let waker = self.waker.clone();
                let _ = std::thread::Builder::new()
                    .name("bar-a11y".into())
                    .spawn(move || {
                        for r in from {
                            if requests.send(r).is_err() {
                                return;
                            }
                            let _ = waker.wake();
                        }
                    });
                self.a11y = Some(bridge);
                self.a11y_requests = Some(rx);
            }
        }
    }

    /// The Control Center's target a semantic node stands for.
    fn cc_target(&self, id: NodeId) -> Option<crate::cc::Target> {
        if !self.cc_open() || id < CC_TILES {
            return None;
        }
        self.cc
            .nodes(
                self.host.view(self.cc_id),
                CC_TILES,
                &self.frame.status,
                None,
            )
            .into_iter()
            .find(|(n, _)| n.id == id)
            .map(|(_, t)| t)
    }

    /// Requests made against an older tree are dropped.
    fn a11y(&mut self, w: &mut Surface) {
        let Some(rx) = &self.a11y_requests else {
            return;
        };
        let requests: Vec<_> = rx.try_iter().collect();
        for (revision, request) in requests {
            if revision != self.revision {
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
            if self.widget_open() {
                use crate::bar_panel::Ask;
                let (id, ask) = match &request {
                    nk_a11y::Request::Activate(id) => (*id, Ask::Activate),
                    nk_a11y::Request::Focus(id) => (*id, Ask::Focus),
                    nk_a11y::Request::SetValue(id, v) => (*id, Ask::SetValue(*v)),
                    nk_a11y::Request::Named(id, name) => (*id, Ask::Named(name.as_str())),
                    #[allow(unreachable_patterns)]
                    _ => continue,
                };
                let answer = self.widget_panel.as_mut().and_then(|p| {
                    p.request(
                        self.host.view_mut(self.panel_id),
                        id,
                        ask,
                        &self.frame.status,
                    )
                });
                if let Some(act) = answer {
                    self.widget_input(act, None, w);
                    w.redraw();
                    self.publish_semantics(w);
                    continue;
                }
            }
            if let nk_a11y::Request::SetValue(id, value) = request {
                let target = self.cc_target(id);
                if let Some(crate::cc::Target::Detail(id)) = target {
                    if let Some(act) = self.cc.action(
                        self.host.view_mut(self.cc_id),
                        crate::cc::Target::Detail(id),
                        &self.frame.status,
                        Some(value),
                    ) {
                        self.act(act, w);
                    }
                    self.refresh(w);
                    continue;
                }
                if let Some(crate::cc::Target::Slider(slider)) = target
                    && let Some(act) = self.cc.set_from_reader(slider, value, &self.frame.status)
                {
                    self.act(act, w);
                }
                continue;
            }
            if let nk_a11y::Request::Named(id, ref name) = request {
                if let Some(target) = self.cc_target(id)
                    && let Some(act) = self.cc.named(target, name, &self.frame.status)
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
            if let Some(popup) = self.popup.as_mut().filter(|p| p.owns(id)) {
                let outcome = popup.request(id, activate);
                self.popup_outcome(w, outcome);
                continue;
            }
            if let Some(item) = item_of(id)
                && activate
            {
                // No input event behind it, so no activation token.
                self.click(item, None, w);
            }
        }
    }
}

const ROOT: NodeId = 1;
/// Each item's semantic id: fixed, as the bar's items are.
const ITEMS: [(Item, NodeId); 9] = [
    (Item::Logo, 2),
    (Item::Title, 3),
    (Item::Island, 4),
    (Item::ControlCenter, 5),
    (Item::Clock, 6),
    (Item::Widget(Widget::Focus), 7),
    (Item::Widget(Widget::Battery), 8),
    (Item::Widget(Widget::Wifi), 9),
    (Item::Widget(Widget::Volume), 10),
];

/// Tray items take the ids from here on, by their place.
const TRAY_IDS: NodeId = 100;
/// The Control Center's panel, and its tiles from here on, in reading order.
const CC_PANEL: NodeId = 900;
const CC_TILES: NodeId = 901;
/// The writes a widget's own panel makes: answered to no page (a failure is said in the log).
const WIDGET_WRITES: u64 = 1 << 62;

fn item_of(id: NodeId) -> Option<Item> {
    if id >= CC_PANEL {
        return None;
    }
    if id >= TRAY_IDS {
        return usize::try_from(id - TRAY_IDS).ok().map(Item::Tray);
    }
    ITEMS.iter().find(|(_, n)| *n == id).map(|(i, _)| *i)
}

fn id_of(item: Item) -> Option<NodeId> {
    match item {
        Item::Tray(i) => Some(TRAY_IDS + i as NodeId),
        _ => ITEMS.iter().find(|(i, _)| *i == item).map(|(_, n)| *n),
    }
}

fn append_menu_semantics(tree: &mut Tree, menu: Tree) {
    for node in tree.nodes.values_mut() {
        if item_of(node.id).is_none() {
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
fn widget_node(w: Widget, s: &crate::status::Status) -> (String, String) {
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

fn tree(
    layout: &Layout,
    width: f64,
    hidden: bool,
    status: &crate::status::Status,
    tray: &[crate::tray::TrayItem],
    cc_open: bool,
) -> Tree {
    let mut root = Node::new(
        ROOT,
        Role::Window,
        crate::i18n::text("settings.widgets.col.bar"),
    );
    root.states.hidden = hidden;
    root.bounds = Bounds {
        x: 0.,
        y: 0.,
        width,
        height: f64::from(HEIGHT),
    };
    let mut nodes = std::collections::BTreeMap::new();
    let active = layout.dots.iter().position(|d| *d == Dot::Active);
    for (item, b) in &layout.items {
        let Some(id) = id_of(*item) else {
            continue;
        };
        let mut node = match item {
            Item::Logo => Node::new(
                id,
                Role::Button,
                crate::i18n::text("settings.bar.item.system-menu"),
            ),
            Item::Title => Node::new(id, Role::Label, &layout.title),
            Item::Island => {
                let mut n = Node::new(id, Role::Button, crate::i18n::text("shell.bar.desktops"));
                n.states.disabled = true;
                n.description = active.map_or(String::new(), |a| {
                    crate::i18n::format(
                        "shell.bar.desktop-position",
                        &[
                            ("current", &(a + 1).to_string()),
                            ("total", &layout.dots.len().to_string()),
                        ],
                    )
                });
                n
            }
            Item::ControlCenter => {
                let mut n = Node::new(
                    id,
                    Role::Button,
                    crate::i18n::text("settings.bar.item.control-center"),
                );
                n.states.expandable = true;
                n.states.expanded = cc_open;
                n
            }
            // The clock opens the Notification Center/calendar.
            Item::Clock => {
                let mut n = Node::new(id, Role::Button, &layout.clock);
                n.states.expandable = true;
                n
            }
            Item::Tray(i) => Node::new(
                id,
                Role::Button,
                tray.get(*i).map_or("", |t| t.title.as_str()),
            ),
            Item::Widget(w) => {
                let (name, state) = widget_node(*w, status);
                let mut n = Node::new(id, Role::Button, name);
                n.description = state;
                // Its own panel says it is open where the panel's semantics join.
                n.states.expandable = w.own_panel().is_some();
                n
            }
        };
        if matches!(
            item,
            Item::Logo | Item::Tray(_) | Item::Widget(_) | Item::ControlCenter | Item::Clock
        ) {
            node.actions = vec![Action::Activate];
        }
        node.states.hidden = hidden;
        node.bounds = Bounds {
            x: b[0],
            y: b[1],
            width: b[2],
            height: b[3],
        };
        root.children.push(id);
        nodes.insert(id, node);
    }
    nodes.insert(ROOT, root);
    Tree { root: ROOT, nodes }
}

/// The battery glyph: `nd-battery-symbolic.svg` redrawn (24-unit grid; body 1,6
/// 18.5×12 r2 stroke 2, nub 22,9 2×6), filled in proportion to the charge — green on AC,
/// red at 15 % and below (the semantic status colours, never the accent).
pub(crate) fn paint_battery(c: &mut Canvas, r: Rect, b: crate::status::Battery) {
    const LOW: f64 = 0.15;
    let (x0, y0) = (f64::from(r.x), f64::from(r.y));
    let u = |n: f64| n * f64::from(r.width) / 24.;
    let at = |x: f64, y: f64, w: f64, h: f64| Rect {
        x: (x0 + u(x)) as f32,
        y: (y0 + u(y)) as f32,
        width: u(w) as f32,
        height: u(h) as f32,
    };
    let solid = ink(0.9);
    // The stroke straddles the path: its outer edge is a unit outside it.
    c.rounded_ring(at(0., 5., 20.5, 14.), u(3.), u(2.), solid);
    c.rounded_rect(at(22., 9., 2., 6.), u(1.), solid);
    let gap = 0.75;
    let inner = 16.5 - 2. * gap;
    let fill = inner * b.fraction;
    if u(fill) > 0.5 {
        let color = if b.charging {
            Color::new([
                0x30 as f32 / 255.,
                0xd1 as f32 / 255.,
                0x58 as f32 / 255.,
                0.95,
            ])
        } else if b.fraction <= LOW {
            Color::new([1., 0x3b as f32 / 255., 0x30 as f32 / 255., 0.95])
        } else {
            ink(1.)
        };
        c.rounded_rect(
            at(2. + gap, 7. + gap, fill, 10. - 2. * gap),
            u(1. - gap).max(0.5),
            color,
        );
    }
}

fn ink(alpha: f32) -> Color {
    Color::new([1., 1., 1., alpha])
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
            || self.cc_detail_animating()
            || (self.widget_visible()
                && self
                    .widget_panel
                    .as_ref()
                    .is_some_and(|p| p.animating(self.host.view(self.panel_id))))
            || self.popup.as_ref().is_some_and(|p| p.animating())
            || self.cc_appear.moving(std::time::Instant::now())
            || self.nc_appear.moving(std::time::Instant::now())
            || self.panel_appear.moving(std::time::Instant::now())
        {
            8
        } else {
            1000
        }
    }
    fn event(&mut self, event: Event, w: &mut Surface) -> nk_wayland::Result<()> {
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
                    self.clock = self.now();
                    self.refresh(w);
                }
                self.tray_replies(w);
            }
            Event::Closed => w.close(),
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
                    if let Some(act) = act {
                        self.act(act, w);
                    }
                    if changed {
                        if self.cc.editor.active {
                            self.refresh(w);
                        } else {
                            w.redraw();
                            self.publish_semantics(w);
                        }
                    }
                }
                let hover = self.item_at((x, y));
                if hover != self.hover {
                    self.hover = hover;
                    w.redraw();
                }
            }
            Event::PointerLeave => {
                self.pointer_inside = false;
                if self.host.leave() {
                    w.redraw();
                }
                self.card_hover(None);
                let cc = self.cc.leave();
                if self.hover.take().is_some() || cc {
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
                    if id == self.cc_id {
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
                } else if let Some(item) = self.item_at(p) {
                    self.click(item, Some(serial), w);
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
                    if id == self.cc_id {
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
                use nk::KeyInput as K;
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
                } else if let Some(Item::Tray(i)) = self.item_at(self.pointer) {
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
            Event::FocusGrabCleared => self.dismiss_active_panel(w),
            Event::PopupOverlay { id, event } => {
                if let Some(popup) = self.popup.as_mut().filter(|p| p.id() == id) {
                    let outcome = popup.event(event);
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
        if self.popup.is_none() && self.look.as_mut().is_some_and(Look::refresh) {
            self.refresh(w);
        }
        if self.popup.as_ref().is_some_and(|p| p.animating()) {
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
            && (self.cc.detail.as_ref().is_some_and(|d| d.pending_due()) || self.cc.pending_due())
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

        let now = self.now();
        if now != self.clock {
            self.clock = now;
            self.refresh(w);
        }
        Ok(())
    }

    fn paint(&mut self, f: nk_wayland::Frame) -> nk_wayland::Result<Vec<u8>> {
        let mut c = Canvas::new(f.pixel_width, f.pixel_height, f.scale);
        if self.frame.locked || self.look.is_none() {
            return Ok(c.finish());
        }
        if !self.frame.hidden {
            if !f.material {
                // No compositor glass: the capsules' own opaque base (D5).
                let base = self
                    .look
                    .as_ref()
                    .unwrap()
                    .window
                    .tokens
                    .dropdown
                    .menu
                    .background;
                for g in &self.layout.glass {
                    c.rounded_rect(rect(*g), g[3] / 2., base);
                }
            }
            for (item, b) in self.layout.items.clone() {
                if item == Item::Island {
                    continue;
                }
                let lit = self.hover == Some(item);
                if lit {
                    let p = m::pill(b);
                    c.rounded_rect(rect(p), p[3] / 2., ink(HOVER));
                }
                let icon_box = |b: [f64; 4]| Rect {
                    x: (b[0] + m::ICON_PAD) as f32,
                    y: (b[1] + (b[3] - m::ICON) / 2.) as f32,
                    width: m::ICON as f32,
                    height: m::ICON as f32,
                };
                match item {
                    Item::Logo => {
                        if let Some(asset) = self.frame.launcher_asset(f.scale) {
                            c.image(&asset.raster, icon_box(b), ImageFit::Contain);
                        } else if let Some(logo) = &self.logo {
                            c.icon(logo, icon_box(b), ink(1.));
                        }
                    }
                    Item::ControlCenter => {
                        if let Some(cc) = &self.cc_icon {
                            c.icon(cc, icon_box(b), ink(1.));
                        }
                    }
                    Item::Widget(Widget::Battery) => {
                        if let Some(battery) = self.frame.status.battery {
                            paint_battery(&mut c, icon_box(b), battery);
                        }
                    }
                    Item::Widget(w) => {
                        if let Some(name) = widget_icon(w, &self.frame.status) {
                            let icons = &mut self.icons;
                            let icon = self
                                .glyphs
                                .entry(name)
                                .or_insert_with(|| {
                                    icons.as_mut().and_then(|i| {
                                        i.get(name, 18)
                                            .map_err(|e| eprintln!("nidara-shell: no {name}: {e}"))
                                            .ok()
                                    })
                                })
                                .clone();
                            if let Some(icon) = icon {
                                c.icon(&icon, icon_box(b), ink(1.));
                            }
                        }
                    }
                    Item::Title | Item::Clock => {
                        let text = if item == Item::Title {
                            self.layout.title.clone()
                        } else {
                            self.layout.clock.clone()
                        };
                        let style = self.style().unwrap();
                        let look = self.look.as_mut().unwrap();
                        let painted =
                            look.text
                                .layout(&text, &style, f32::MAX)
                                .and_then(|layout| {
                                    let h = f64::from(layout.measured_size().height);
                                    let at = (
                                        (b[0] + m::TEXT_PAD) as f32,
                                        (b[1] + (b[3] - h) / 2.).round() as f32,
                                    );
                                    c.layout(&layout, at, ink(1.))
                                });
                        if let Err(error) = painted {
                            nk::diagnostics::warning(format!("paint bar {item:?}: {error}"));
                        }
                    }
                    Item::Island => {}
                    Item::Tray(i) => {
                        if let Some(p) = self
                            .frame
                            .tray
                            .get(i)
                            .and_then(|t| t.icon.as_ref())
                            .and_then(|p| p.asset())
                        {
                            c.image(&p.raster, icon_box(b), ImageFit::Contain);
                        }
                    }
                }
            }
        }
        if self.cc_visible() {
            let now = self.cc_appear.frame(std::time::Instant::now());
            let pivot = self.panel_pivot();
            let fallback = (!f.material).then(|| {
                self.look
                    .as_ref()
                    .unwrap()
                    .window
                    .tokens
                    .dropdown
                    .menu
                    .background
            });
            let look = self.look.as_mut().unwrap();
            c.push_zoom(pivot, now.scale);
            c.push_opacity(now.content);
            self.cc.paint(
                self.host.view_mut(self.cc_id),
                &mut c,
                look,
                &self.frame.status,
                fallback,
            );
            c.pop_opacity();
            c.pop_zoom();
        }
        if self.widget_visible() {
            let now = self.panel_appear.frame(std::time::Instant::now());
            c.push_zoom(self.widget_pivot(), now.scale);
            c.push_opacity(now.content);
            let icons = &mut self.icons;
            let mut glyph = |name: &str, size: f64| {
                if name.is_empty() {
                    return None;
                }
                icons.as_mut()?.get(name, size.round() as u32).ok()
            };
            if let (Some(p), Some(look)) = (self.widget_panel.as_mut(), self.look.as_mut()) {
                let fallback = (!f.material).then_some(look.window.tokens.dropdown.menu.background);
                p.paint(
                    self.host.view_mut(self.panel_id),
                    &mut c,
                    look,
                    &mut glyph,
                    fallback,
                );
            }
            c.pop_opacity();
            c.pop_zoom();
        }
        if self.nc_visible() {
            let now = self.nc_appear.frame(std::time::Instant::now());
            c.push_zoom(self.panel_pivot(), now.scale);
            c.push_opacity(now.content);
            let icons = &mut self.icons;
            let mut glyph = |name: &str, size: f64| {
                if name.is_empty() {
                    return None;
                }
                icons.as_mut()?.get(name, size.round() as u32).ok()
            };
            let art = crate::notification_card::Artwork {
                theme: &self.frame.notification_theme,
                catalogue: &self.frame.catalogue,
                namespace: &self.name,
                scale: f.scale,
            };
            if let Err(e) = self.nc_view.paint(
                self.host.view_mut(self.nc_id),
                &mut c,
                &mut glyph,
                &art,
                f.material,
            ) {
                eprintln!("nidara-shell: the NC view cannot be drawn: {e}");
            }
            c.pop_opacity();
            c.pop_zoom();
        }
        // The dots, centred in the island's capsule.
        if !self.frame.hidden {
            let island = self.layout.glass[1];
            let mut x = island[0] + m::PILL_PAD;
            let y = island[1] + (island[3] - m::DOT) / 2.;
            for d in &self.layout.dots {
                let (wd, alpha) = match d {
                    Dot::Active => (m::DOT_ACTIVE, 1.),
                    Dot::Occupied => (m::DOT, DOT_OCCUPIED),
                    Dot::Empty => (m::DOT, DOT_EMPTY),
                };
                c.rounded_rect(rect([x, y, wd, m::DOT]), m::DOT / 2., ink(alpha));
                x += wd + m::DOT_GAP;
            }
        }
        let icons = &mut self.icons;
        let mut glyph = |name: &str, size: f64| {
            if name.is_empty() {
                return None;
            }
            icons.as_mut()?.get(name, size.round() as u32).ok()
        };
        let art = crate::notification_card::Artwork {
            theme: &self.frame.notification_theme,
            catalogue: &self.frame.catalogue,
            namespace: &self.name,
            scale: f.scale,
        };
        if let Err(e) = self.banners.paint(
            self.host.view_mut(self.banner_id),
            &mut c,
            &mut glyph,
            &art,
            f.material,
        ) {
            eprintln!("nidara-shell: the banners cannot be drawn: {e}");
        }
        Ok(c.finish())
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
            .filter(|_| !self.frame.hidden)
            .map(|g| Pane {
                x: g[0],
                y: g[1],
                width: g[2],
                height: g[3],
                radius: g[3] / 2.,
                exponent: 2.,
                pointer: None,
            })
            .collect();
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
        if self.cc_visible() {
            let (mut groups, mut veils) = self.cc.glass(tokens, self.frame.reduce_transparency);
            let mut states = self
                .cc
                .states(self.host.view(self.cc_id), &self.frame.status);
            self.cc_look()
                .material(self.panel_pivot(), &mut groups, &mut states, &mut veils);
            material.groups = groups;
            material.veils = veils;
            material.states = states;
        }
        if let Some(pane) = self.banners.first_pane(self.host.view(self.banner_id))
            && let Some(card) = crate::material::piece(
                tokens,
                "controlCenter",
                true,
                self.frame.reduce_transparency,
                pane,
            )
        {
            let (mut groups, states) =
                self.banners
                    .glass(self.host.view(self.banner_id), card.tone, card.shadow);
            // The base is that card already: it is not glass twice.
            if let Some(b) = base {
                groups.retain(|g| {
                    !g.shapes.first().is_some_and(|p| {
                        (p.x, p.y, p.width, p.height) == (b.x, b.y, b.width, b.height)
                    })
                });
            }
            material.groups.extend(groups);
            material.states.extend(states);
        }
        if self.widget_visible()
            && let Some(p) = &self.widget_panel
        {
            let (mut groups, mut states) = p.glass(
                self.host.view(self.panel_id),
                tokens,
                self.frame.reduce_transparency,
            );
            self.panel_appear.look(std::time::Instant::now()).material(
                self.widget_pivot(),
                &mut groups,
                &mut states,
                &mut [],
            );
            material.groups.extend(groups);
            material.states.extend(states);
        }
        if self.nc_visible()
            && let Some(nc) = crate::material::piece(
                tokens,
                "controlCenter",
                true,
                self.frame.reduce_transparency,
                material.shapes[0],
            )
        {
            let (mut groups, mut states) =
                self.nc_view
                    .glass(self.host.view(self.nc_id), nc.tone, nc.shadow);
            self.nc_appear.look(std::time::Instant::now()).material(
                self.panel_pivot(),
                &mut groups,
                &mut states,
                &mut [],
            );
            material.groups.extend(groups);
            material.states.extend(states);
        }
        Some(material)
    }
}

/// Along the top, reserving the strip, `height` tall: the strip and its shadow's room,
/// or the whole output while the Control Center is open (and then the keyboard, for
/// Escape).
fn placement(height: u32, open: bool) -> LayerPlacement {
    LayerPlacement {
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
pub fn run(bar: Bar, output: LayerOutput, wake: WakeSource) -> nk_wayland::Result<()> {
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
        LayerSpec {
            namespace: NAMESPACE,
            output: Some(output),
            layer: LayerLevel::Top,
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
        let controls = [Item::Logo, Item::ControlCenter, Item::Clock, Item::Tray(0)];
        for id in controls.into_iter().map(|item| id_of(item).unwrap()) {
            let mut node = Node::new(id, Role::Button, "Bar button");
            node.actions = activate.clone();
            bar.nodes.insert(id, node);
        }

        append_menu_semantics(&mut bar, menu);

        for id in controls.into_iter().map(|item| id_of(item).unwrap()) {
            assert_eq!(bar.nodes[&id].actions, activate);
        }
    }

    #[test]
    fn the_volume_widget_offers_its_action_to_readers() {
        let volume = Item::Widget(Widget::Volume);
        let layout = Layout {
            items: vec![(volume, [24., 0., 24., 24.])],
            ..Layout::default()
        };
        let status = crate::status::Status {
            volume: Some(crate::status::Volume {
                level: 0.4,
                muted: false,
            }),
            ..Default::default()
        };
        let tree = tree(&layout, 100., false, &status, &[], false);
        let node = &tree.nodes[&id_of(volume).unwrap()];
        assert!(!node.states.disabled);
        assert_eq!(node.actions, vec![Action::Activate]);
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
