// SPDX-License-Identifier: GPL-3.0-or-later
//! Apps (D4, #959): the app grid, a LAYER of the shell that opens like an app.
//! It has its own desktop entry (`org.nidara.Apps.desktop`), so it is listed
//! in its own grid, found by search and pinned or unpinned in the dock like any app; it
//! opens from that entry (D-Bus activation, `activation.rs`), from the dock or from the
//! launcher shortcut (Shell1 `ToggleSurface("app-grid")`). Opening it again closes it.
//!
//! What it is (#1168): a glass panel of the kit's icon items (`nk::shell::IconItem` on `nk::Grid`,
//! measures in `toolkit/tokens/icon-grid.json`), at most 7 × 5 in view and the same panel on
//! any larger output, centred on the output, on an overlay layer that takes the keyboard. A
//! glass search (`nk::SearchEntry`) floats over the grid on a layer of its own: the rows
//! scroll under it and leave through the panel's top edge, blurred more the higher they go
//! (Hyalo's graded blur on a layer between them, there only while rows are under the
//! search); they come in from the panel's bottom edge,
//! and the kit's scroll bar starts below the search. With an empty search it lists every
//! visible app A–Z, the newly observed ones marked; typing asks Applications1's Search, whose
//! tiers decide the order. A click or Enter launches (with a token from that input, so the
//! app comes to the front) and closes it; Escape clears the search, then closes; a click
//! outside the panel closes. A tile held and dragged becomes a drag of that app
//! (`nidara_shell_ipc::drag`): the panel steps aside so the dock can be reached, and it
//! closes when the drag ends.
//!
//! Layout, hover, press, focus, Tab, scrolling, the search's editing and input methods and
//! the reader are the kit's (`nk::shell::ViewState`); Apps says what the view is, paints the app
//! icons in their slots, and acts on what is activated.
use crate::apps::Icon;
use crate::hub::{HubEvent, Request};
use crate::menu::Label;
use crate::model::App;
use crate::popup::Look;
use nidara_shell_ipc::drag;
use nk::shell::IconGridLayout;
use nk::shell::prelude::*;
use nk::{Activated, Align, Cell, Corner, Node, Padding};
use nk_render::{Canvas, ImageFit};
use nk_text::{Rect, TextStyle};
use nk_wayland::{
    Application, DragIcon, Edges, Event, KeyboardMode, LayerId, Material, Options,
    ShellSurfaceLevel, ShellSurfacePlacement, ShellSurfaceSpec, Surface, TokenRequest, WakeSource,
    Waker,
};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

pub const NAMESPACE: &str = "nidara-apps";
/// Apps' own desktop entry: what the dock pins and Applications1 launches.
pub const DESKTOP_ID: &str = "org.nidara.Apps.desktop";
/// The symbolic form of its entry's `Icon=view-app-grid`, which the dock draws when the
/// icon theme has no full-colour one (Papirus has only this).
pub const ICON_SYMBOLIC: &str = "view-app-grid-symbolic";

/// How far a held tile must move to become a drag.
const DRAG_SLOP: f64 = 6.;
const SEARCH_LIMIT: u32 = 100;
/// How long Apps holds its first frame for the visible icons. Super must open something at
/// once: a cold batch is ready in ~190 ms (release, #1047), and past this Apps shows what it
/// has, the rest in the neutral art until each arrives. The dock keeps `STARTUP_WAIT`.
const ICON_WAIT: Duration = Duration::from_millis(250);
/// Region ids of Apps' controls.
const REGIONS: u32 = 1;

const LEFT_BUTTON: u32 = 0x110;
const ESCAPE: u32 = 0xff1b;
const LEFT: u32 = 0xff51;
const UP: u32 = 0xff52;
const RIGHT: u32 = 0xff53;
const DOWN: u32 = 0xff54;

/// The view's keys and actions.
const PANEL: &str = "apps";
const SEARCH: &str = "search";
/// The search's glass, which the kit puts under the field (`<key>/glass`); lifted onto a
/// layer of its own so the rows scroll under it.
const SEARCH_PANE: &str = "search/glass";
/// The search's editable field, the control that takes the keyboard: `nk::SearchEntry` is a
/// drawing (its glyph, field and clear button) whose field is its `input` part. Focus asked
/// for the entry's own key is refused, and Apps opened with nothing to type into.
const SEARCH_INPUT: &str = "search/input";
const LIST: &str = "list";
const QUERY: &str = "query";
const SUBMIT: &str = "submit";
const LAUNCH: &str = "launch:";

/// An app's tile: its place in the whole list, stable while the layer lives.
fn item_key(index: usize) -> String {
    format!("a:{index}")
}
fn item_index(key: &str) -> Option<usize> {
    key.strip_prefix("a:")?.split('/').next()?.parse().ok()
}

/// One app as Apps lists it.
#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub id: String,
    pub generation: u64,
    pub name: String,
    pub is_new: bool,
}

/// The visible launchable apps of a catalogue, A–Z by their name (case and accents
/// folded the simple way), ties by DesktopId.
pub fn entries(apps: &[App]) -> Vec<Entry> {
    let mut list: Vec<Entry> = apps
        .iter()
        .filter(|a| a.visible && a.launchable)
        .map(|a| Entry {
            id: a.id.clone(),
            generation: a.generation,
            name: if a.name.is_empty() {
                a.id.trim_end_matches(".desktop").to_string()
            } else {
                a.name.clone()
            },
            is_new: a.is_new,
        })
        .collect();
    list.sort_by(|a, b| {
        a.name
            .to_lowercase()
            .cmp(&b.name.to_lowercase())
            .then_with(|| a.id.cmp(&b.id))
    });
    list
}

fn inside(r: [f64; 4], (x, y): (f64, f64)) -> bool {
    x >= r[0] && x < r[0] + r[2] && y >= r[1] && y < r[1] + r[3]
}

/// What the workers hand the layer: search answers.
#[derive(Default)]
struct Inbox {
    /// (the query asked, its ids best first); Err: Search failed.
    results: Vec<(String, Result<Vec<String>, String>)>,
}

/// What the kit needs to lay Apps out and paint it, loaded once with the look.
struct Kit {
    tokens: nk::Tokens,
    types: nk::TypeScale,
    blur: nk_wayland::Blur,
    icons: Option<nk_icons::Icons>,
}

/// One Apps layer: opened by the hub, closed by itself or by the hub.
pub struct Launcher {
    locale_generation: u64,
    metrics_id: i64,
    hub: Sender<HubEvent>,
    epoch: u64,
    all: Vec<Entry>,
    /// Indices into `all`, in the order shown.
    shown: Vec<usize>,
    query: String,
    /// The query whose answer is shown (None: the A–Z list).
    answered: Option<String>,
    /// Enter was pressed before the answer to what is typed came: its first app opens then.
    entered: bool,
    /// The surface's kit (VIEW.md "The host"): the panel's view, its search lifted onto a
    /// layer, the reader, the paint kept from frame to frame.
    surface: nk::shell::ShellSurface,
    kit: Option<Kit>,
    layout: Option<IconGridLayout>,
    blur_layer: Option<LayerId>,
    layers_failed: bool,
    /// A press on a tile: which (its place in `all`), where, its serial; a drag once it
    /// moves far enough.
    pressed: Option<(usize, (f64, f64), u32)>,
    /// The serial of the last key or button, for an activation token.
    serial: Option<u32>,
    outside_press: bool,
    dragging: bool,
    pointer: (f64, f64),
    size: (u32, u32),
    scale: f64,
    memory: Option<Arc<crate::icon_memory::Memory>>,
    icon_subscription: Option<crate::icon_memory::Subscription>,
    icon_start: Instant,
    icons_presented: bool,
    /// The panel showed its first frame: the layers over it follow on the next turn.
    refresh_pending: bool,
    metrics_commit: u64,
    searches: Option<Sender<String>>,
    inbox: Arc<Mutex<Inbox>>,
    look: Option<Look>,
    tried_look: bool,
    bus: Option<zbus::blocking::Connection>,
    pending: HashMap<TokenRequest, (String, u64)>,
    close: Arc<AtomicBool>,
    closing: bool,
    waker: Option<Waker>,
}

impl Launcher {
    /// `close` is shared with the hub: set by either side, the layer goes.
    pub fn new(
        hub: Sender<HubEvent>,
        epoch: u64,
        apps: &[App],
        bus: Option<zbus::blocking::Connection>,
        close: Arc<AtomicBool>,
    ) -> Self {
        let metrics_id = glib::monotonic_time();
        crate::icon_metrics::emit("apps-open", serde_json::json!({"instance":metrics_id}));
        let all = {
            let _span = crate::icon_metrics::span(
                "apps-stage",
                serde_json::json!({"instance":metrics_id,"stage":"catalogue-sort","count":apps.len()}),
            );
            entries(apps)
        };
        let shown = (0..all.len()).collect();
        // Its one view has the keyboard: typed text goes to the search. Apps publishes every
        // frame, so only a tree of another shape outdates a reader's request.
        let surface = nk::shell::ShellSurface::new(
            crate::i18n::text("settings.apps.section"),
            REGIONS,
            nk::shell::ReaderRevision::Shape,
        );
        Self {
            locale_generation: crate::i18n::generation(),
            metrics_id,
            hub,
            epoch,
            all,
            shown,
            query: String::new(),
            answered: None,
            entered: false,
            surface,
            kit: None,
            layout: None,
            blur_layer: None,
            layers_failed: false,
            pressed: None,
            serial: None,
            outside_press: false,
            dragging: false,
            pointer: (-1., -1.),
            size: (0, 0),
            scale: 1.,
            memory: crate::icon_memory::global(),
            icon_subscription: None,
            icon_start: Instant::now(),
            icons_presented: false,
            refresh_pending: false,
            metrics_commit: 0,
            searches: None,
            inbox: Arc::new(Mutex::new(Inbox::default())),
            look: None,
            tried_look: false,
            bus,
            pending: HashMap::new(),
            close,
            closing: false,
            waker: None,
        }
    }

    /// The workers: icons and Search, each on its own connection's thread, waking the
    /// layer with what they bring.
    fn start_workers(&mut self, waker: Waker) {
        self.waker = Some(waker.clone());
        self.surface.wake_on_reader(waker.clone());
        let Some(conn) = self.bus.clone() else {
            return;
        };
        if let Some(memory) = &self.memory {
            let w = waker.clone();
            self.icon_subscription = Some(memory.subscribe(move || {
                let _ = w.wake();
            }));
        }
        let (search_tx, search_rx) = channel::<String>();
        let (inbox, epoch) = (self.inbox.clone(), self.epoch);
        let _ = std::thread::Builder::new()
            .name("apps-layer-search".into())
            .spawn(move || search_worker(conn, epoch, search_rx, inbox, waker));
        self.searches = Some(search_tx);
    }

    /// The look and the kit's tokens, type scale, blur and glyphs for the shell's skin
    /// (always dark).
    fn load_look(&mut self) {
        if self.tried_look {
            return;
        }
        self.tried_look = true;
        let Some(bus) = &self.bus else {
            return;
        };
        let _span = crate::icon_metrics::span(
            "apps-stage",
            serde_json::json!({"instance":self.metrics_id,"stage":"look"}),
        );
        let look = match Look::load(bus) {
            Ok(l) => l,
            Err(e) => {
                eprintln!("nidara-shell: Apps has no look: {e}");
                return;
            }
        };
        let skin = nk_platform::portal::Appearance {
            dark: true,
            ..look.appearance.clone()
        };
        let kit = (|| -> Result<Kit, String> {
            Ok(Kit {
                tokens: nk::Tokens::load(&look.exports, &skin)?,
                types: nk::TypeScale::load(&look.exports, &skin)?,
                blur: nk::WindowChromeStyle::load(&look.exports, &skin)?.blur,
                icons: nk_icons::Icons::new("", &[], &crate::paths::icon_reference())
                    .map_err(|e| eprintln!("nidara-shell: Apps has no glyphs: {e}"))
                    .ok(),
            })
        })();
        match kit {
            Ok(k) => {
                self.surface
                    .set_style(k.tokens.clone(), k.types.clone(), skin.reduced_motion);
                self.kit = Some(k);
            }
            Err(e) => eprintln!("nidara-shell: Apps has no kit tokens: {e}"),
        }
        self.look = Some(look);
    }

    fn style(&self) -> Option<std::sync::Arc<nk::shell::IconGridStyle>> {
        Some(self.kit.as_ref()?.tokens.icon_grid())
    }

    /// The view: the panel's glass, the grid scrolling to its edges, and the search
    /// floating over its top.
    fn view(&self, l: &IconGridLayout, base: &TextStyle) -> Option<Node> {
        let s = self.style()?;
        let look = self.look.as_ref()?;
        let text = |k: &'static str| look.text_of(&Label::Key(k));
        let (top, side, bottom) = l.pad;
        let body: Node = if self.shown.is_empty() && self.answered.is_some() {
            nk::Column::new(
                "empty",
                vec![
                    nk::Label::new("empty/text", text("app-grid.no-results"))
                        .style(base.clone())
                        .ink(nk::Ink::Secondary)
                        .into(),
                ],
            )
            .justify(nk::Justify::Center)
            .align(Align::Center)
            .width(l.grid[2])
            .height(l.grid[3])
            .into()
        } else {
            let cells = self
                .shown
                .iter()
                .enumerate()
                .map(|(n, &i)| {
                    let e = &self.all[i];
                    let mut item = nk::shell::IconItem::new(
                        item_key(i),
                        e.name.clone(),
                        format!("{LAUNCH}{i}"),
                        &s,
                        base,
                    );
                    if e.is_new {
                        item = item.new_mark("new");
                    }
                    Cell {
                        at: (n % l.columns, n / l.columns),
                        span: (1, 1),
                        child: item.into(),
                    }
                })
                .collect();
            nk::Grid::new("grid", l.columns, s.cell, s.gap, cells)
                .width(l.grid[2])
                .into()
        };
        // The grid's measured insets are its margins (`IconGridLayout::pad`).
        let content = nk::Column::new(
            "content",
            vec![
                nk::Row::new(
                    "content/row",
                    vec![body.margin_resolved(0., side, 0., side)],
                )
                .margin_resolved(top, 0., bottom, 0.)
                .into(),
            ],
        );
        let list = nk::Scroll::new(LIST, content).floating_top(top);
        let entry: Node = nk::SearchEntry::new(
            SEARCH,
            crate::i18n::text("bar.tooltip.search"),
            QUERY,
            self.query.clone(),
            crate::i18n::text("shell.search.clear"),
        )
        .placeholder(text("app-grid.search.placeholder"))
        .submit(SUBMIT)
        .into();
        // The field is the glass: one outline for its glass, its washes and its focus ring
        // (VIEW.md, "Glass is a property").
        let search = entry.glass().width(l.search[2]).height(s.search);
        let over = nk::Column::new(
            "apps/top",
            vec![
                nk::Row::new(
                    "apps/top/row",
                    vec![search.margin_resolved(0., 0., 0., s.inset_side)],
                )
                .margin_resolved(s.inset_top, 0., 0., 0.)
                .into(),
            ],
        );
        Some(
            nk::Frame::new(
                PANEL,
                Corner::Fixed(s.panel_corner.round() as u32),
                nk::Overlay::new("apps/over", list).layer(
                    Align::Start,
                    Align::Start,
                    Padding::default(),
                    over,
                ),
            )
            .glass()
            .into(),
        )
    }

    /// Builds the view from the model and lays it out in the panel.
    fn relayout(&mut self) {
        let Some(s) = self.style() else {
            return;
        };
        if self.size.0 == 0 {
            return;
        }
        let l = nk::shell::icon_grid_layout(&s, (f64::from(self.size.0), f64::from(self.size.1)));
        self.layout = Some(l);
        let Some(base) = self.look.as_ref().map(|look| look.base.clone()) else {
            return;
        };
        let Some(view) = self.view(&l, &base) else {
            return;
        };
        let Some(look) = self.look.as_mut() else {
            return;
        };
        // The whole surface: a press outside the panel reaches the view too, and closes Apps.
        let whole = [0., 0., f64::from(self.size.0), f64::from(self.size.1)];
        self.surface
            .show(&view, l.panel, whole, self.scale, &mut look.text);
    }

    /// Back to the top of the list: a new list starts at its first row.
    fn scroll_home(&mut self) {
        self.surface
            .state_mut()
            .scroll_region(&LIST.into(), nk::shell::ScrollBy::Pixels(-1e9));
    }

    /// The query changed: the A–Z list for an empty one, else ask Search (the shown list
    /// keeps the last answer until the new one comes).
    fn requery(&mut self) {
        self.entered = false;
        let q = self.query.trim().to_string();
        if q.is_empty() {
            self.answered = None;
            self.shown = (0..self.all.len()).collect();
        } else if let Some(s) = &self.searches {
            let _ = s.send(q);
            return self.relayout();
        } else {
            // No service to rank with: a plain substring filter, A–Z.
            self.shown = self.filtered(&q);
            self.answered = Some(q);
        }
        self.relayout();
        self.scroll_home();
    }

    fn filtered(&self, q: &str) -> Vec<usize> {
        let lower = q.to_lowercase();
        (0..self.all.len())
            .filter(|&i| self.all[i].name.to_lowercase().contains(&lower))
            .collect()
    }

    fn drain(&mut self) -> bool {
        let inbox = std::mem::take(&mut *self.inbox.lock().unwrap());
        // Only the answer to the query typed now counts.
        let now = self.query.trim().to_string();
        let mut changed = false;
        for (q, result) in inbox.results {
            if q != now {
                continue;
            }
            self.shown = match result {
                Ok(ids) => {
                    let index: HashMap<&str, usize> = self
                        .all
                        .iter()
                        .enumerate()
                        .map(|(i, e)| (e.id.as_str(), i))
                        .collect();
                    ids.iter()
                        .filter_map(|id| index.get(id.as_str()).copied())
                        .collect()
                }
                Err(e) => {
                    eprintln!("nidara-shell: Apps search failed: {e}");
                    self.filtered(&q)
                }
            };
            self.answered = Some(q);
            changed = true;
        }
        if changed {
            self.relayout();
            self.scroll_home();
        }
        changed
    }

    /// The icon slots laid out: each with its app (its place in `all`).
    fn slots(&self) -> Vec<(&nk::shell::Placed, usize)> {
        self.surface
            .state()
            .placed()
            .iter()
            .filter(|p| p.key.0.ends_with("/icon"))
            .filter_map(|p| Some((p, item_index(&p.key.0)?)))
            .collect()
    }

    /// Ask for the icons of the tiles in view (and a row either side).
    fn want_icons(&mut self) {
        let (Some(memory), Some(l), Some(s)) = (&self.memory, self.layout, self.style()) else {
            return;
        };
        let reach = s.cell + s.gap;
        let (top, bottom) = (l.panel[1] - reach, l.panel[1] + l.panel[3] + reach);
        for (p, i) in self.slots() {
            if p.rect[1] + p.rect[3] < top || p.rect[1] > bottom {
                continue;
            }
            if let Some(key) = memory.current_app(&self.all[i].id, s.icon as u32, self.scale) {
                memory.request(key);
            }
        }
    }

    fn icon_side(&self) -> f64 {
        self.style().map_or(64., |s| s.icon)
    }

    fn asset(&self, e: &Entry) -> Option<Arc<crate::icon_memory::Asset>> {
        asset_of(self.memory.as_ref(), e, self.icon_side() as u32, self.scale)
    }

    fn waiting_for_icons(&self) -> bool {
        if !holds(self.icons_presented, self.icon_start.elapsed()) {
            return false;
        }
        let Some(memory) = &self.memory else {
            return false;
        };
        let side = self.icon_side() as u32;
        let keys: Vec<_> = self
            .slots()
            .into_iter()
            .filter(|(p, _)| p.visible().is_some())
            .filter_map(|(_, i)| memory.current_app(&self.all[i].id, side, self.scale))
            .collect();
        !memory.readiness(&keys).complete()
    }

    fn finish(&mut self, w: &mut Surface) {
        if !self.closing {
            self.closing = true;
            self.close.store(true, Ordering::SeqCst);
            w.close();
        }
    }

    /// Launch app `i` (its place in the whole list) with a token from `serial`'s input,
    /// then close.
    fn launch(&mut self, i: usize, serial: Option<u32>, w: &mut Surface) {
        let Some(e) = self.all.get(i).cloned() else {
            return;
        };
        // Apps itself: already open, nothing to start.
        if e.id == DESKTOP_ID {
            self.finish(w);
            return;
        }
        if let Some(serial) = serial {
            let target = e.id.trim_end_matches(".desktop").to_string();
            match w.request_activation_token(serial, Some(&target)) {
                Ok(t) => {
                    self.pending.insert(t, (e.id, e.generation));
                    // It closes once the token is in hand (or refused).
                    return;
                }
                Err(err) => {
                    eprintln!("nidara-shell: no activation token ({err:?}); launching without one")
                }
            }
        }
        self.send_launch(e.id, e.generation, None);
        self.finish(w);
    }

    /// Enter: the first app the search shows.
    fn launch_first(&mut self, w: &mut Surface) {
        self.entered = false;
        if let Some(&i) = self.shown.first() {
            self.launch(i, self.serial, w);
        }
    }

    fn send_launch(&self, id: String, generation: u64, token: Option<String>) {
        eprintln!("nidara-shell: Apps launches {id}");
        let _ = self.hub.send(HubEvent::Request(Request::Launch {
            id,
            generation,
            token,
        }));
    }

    /// A held tile moved far enough: it becomes a drag of that app, its icon under the
    /// pointer, and the panel steps aside.
    fn start_drag(&mut self, i: usize, serial: u32, w: &mut Surface) {
        let Some(e) = self.all.get(i).cloned() else {
            return;
        };
        let data = drag::encode(&drag::App {
            id: e.id.clone(),
            generation: e.generation,
        });
        let side = self.icon_side() as u32;
        let icon = self.asset(&e).map(|asset| drag_icon(&asset.raw, side));
        match w.start_drag(
            serial,
            vec![(drag::APP_MIME.to_string(), data)],
            false,
            icon,
        ) {
            Ok(()) => {
                self.dragging = true;
                self.pressed = None;
                self.surface.state_mut().pointer_leave();
                // Nothing of the panel takes input while the drag lasts.
                let _ = w.set_input_region(Some(&[]));
                self.refresh(w);
            }
            Err(e) => eprintln!("nidara-shell: Apps could not start a drag: {e:?}"),
        }
    }

    /// What an activation of the view asks for.
    fn route(&mut self, a: Activated, w: &mut Surface) {
        match a.action.as_str() {
            QUERY => {
                if let Some(nk::Value::Text(t)) = a.value {
                    self.query = t;
                    self.requery();
                }
            }
            SUBMIT => {
                let q = self.query.trim();
                if q.is_empty() {
                } else if self.answered.as_deref() == Some(q) {
                    self.launch_first(w);
                } else {
                    // What is shown answers an earlier query: never open that.
                    self.entered = true;
                }
            }
            action => {
                if let Some(i) = action.strip_prefix(LAUNCH).and_then(|i| i.parse().ok()) {
                    self.launch(i, self.serial, w);
                }
            }
        }
    }

    /// The shown position of the focused tile, if a tile has the focus.
    fn focused_tile(&self) -> Option<usize> {
        let i = item_index(&self.surface.state().focus()?.0)?;
        self.shown.iter().position(|&s| s == i)
    }

    /// Moves the keyboard to shown tile `n` (clamped), and brings it into view.
    fn focus_tile(&mut self, n: usize) {
        if let Some(&i) = self.shown.get(n.min(self.shown.len().saturating_sub(1))) {
            self.surface.state_mut().request(&item_key(i).into(), false);
        }
    }

    /// Give the kit the whole input turn, including any component replies.
    fn view_event(&mut self, event: &Event, w: &mut Surface) -> bool {
        let routed = self.surface.event(event, w);
        let changed = routed.changed;
        for (_, a) in routed.actions() {
            self.route(a, w);
            if self.closing {
                break;
            }
        }
        changed
    }

    fn key(&mut self, key: nk_wayland::Key, w: &mut Surface) {
        if key.serial.is_some() {
            self.serial = key.serial;
        }
        let columns = self.layout.map_or(1, |l| l.columns);
        let on_search = self
            .surface
            .state_mut()
            .focus()
            .is_some_and(|k| k.0 == SEARCH_INPUT);
        let tile = self.focused_tile();
        match (key.sym, tile) {
            // The grid's arrows: across and down its rows; Down leaves the search for the
            // first tile and Up from the first row comes back to it.
            (DOWN, None) if on_search && !self.shown.is_empty() => self.focus_tile(0),
            (LEFT, Some(n)) => self.focus_tile(n.saturating_sub(1)),
            (RIGHT, Some(n)) => self.focus_tile(n + 1),
            (UP, Some(n)) if n < columns => {
                self.surface
                    .state_mut()
                    .request(&SEARCH_INPUT.into(), false);
            }
            (UP, Some(n)) => self.focus_tile(n - columns),
            (DOWN, Some(n)) => self.focus_tile(n + columns),
            (ESCAPE, _) if self.query.is_empty() => {
                self.finish(w);
                return;
            }
            // Escape on a tile: back to the search, where Escape then clears it.
            (ESCAPE, Some(_)) => {
                self.surface
                    .state_mut()
                    .request(&SEARCH_INPUT.into(), false);
            }
            _ => {
                // Typing on a tile goes to the search.
                if !on_search && !key.ctrl && !key.alt && !key.text.is_empty() {
                    self.surface
                        .state_mut()
                        .request(&SEARCH_INPUT.into(), false);
                }
                self.view_event(&Event::Key(key), w);
            }
        }
        if !self.closing {
            w.set_text_input(self.surface.state().text_input());
            self.refresh(w);
        }
    }

    fn create_layers(&mut self, w: &mut Surface) -> nk_wayland::Result<()> {
        // Keep both IDs as soon as they exist so partial setup can be undone.
        let blur = w.create_layer((1, 1))?;
        self.blur_layer = Some(blur);
        w.set_layer_input_region(blur, Some(&[]))?;
        self.surface.lift_pane(w, SEARCH_PANE)?;
        Ok(())
    }

    fn use_inline_search(&mut self, w: &mut Surface, error: String) {
        nk::diagnostics::warning(format!("Apps search moved to the root surface: {error}"));
        self.layers_failed = true;
        self.surface.lower_pane(w);
        if let Some(id) = self.blur_layer.take()
            && let Err(error) = w.destroy_layer(id)
        {
            nk::diagnostics::warning(format!("retire Apps layer: {error}"));
        }
        if w.root_pointer_position().is_none() {
            self.surface.state_mut().pointer_leave();
            self.pointer = (-1., -1.);
            self.pressed = None;
            self.outside_press = false;
        }
        w.set_text_input(self.surface.state().text_input());
    }

    /// Paint the frame for this turn, with the search and blur lifted when available.
    fn refresh(&mut self, w: &mut Surface) {
        if self.closing {
            return;
        }
        if let Err(error) = self.sync_layers(w) {
            self.use_inline_search(w, error);
            // Layer preparation may already have removed the search from the frame.
            let _ = self.sync_layers(w);
        }
        // Both of the search layer's buffers in use: painted again on the next turn.
        self.refresh_pending |= self.surface.pane_due();
    }

    fn sync_layers(&mut self, w: &mut Surface) -> nk_wayland::Result<()> {
        let hidden = self.dragging || !self.icons_presented;
        if let (Some(blur_layer), Some(l), Some(kit)) = (self.blur_layer, self.layout, &self.kit) {
            let s = kit.tokens.icon_grid();
            // The blur: across the panel inside its corners (the grid never reaches them),
            // from its top edge to the search's bottom, strongest at the top.
            // Only while rows are under the search: at rest there is nothing to blur, and the
            // layer would only blur the panel's own glass again. It comes in with the first
            // rows scrolled under, at full strength once they have gone the search's height.
            let under = self
                .surface
                .state()
                .scroll_offset(&LIST.into())
                .unwrap_or(0.);
            let strength = (under / s.search.max(1.)).clamp(0., 1.);
            let hidden = hidden || strength <= 0.;
            let curve: Vec<f64> = s.blur_curve.iter().map(|v| v * strength).collect();
            let blur = [
                l.panel[0] + s.panel_corner,
                l.panel[1],
                (l.panel[2] - 2. * s.panel_corner).max(1.),
                l.search[1] + l.search[3] - l.panel[1],
            ];
            let size = if hidden {
                (1, 1)
            } else {
                (blur[2].ceil() as u32, blur[3].ceil() as u32)
            };
            w.set_position(blur_layer, blur[0], blur[1])?;
            w.set_layer_size(blur_layer, size)?;
            w.set_layer_blur(
                blur_layer,
                kit.blur,
                &nk::shell::graded_panes(&curve, f64::from(size.0), f64::from(size.1), self.scale),
            )?;
            w.paint_layer(blur_layer, |frame| {
                Ok(Canvas::new(frame.pixel_width, frame.pixel_height, frame.scale).finish())
            })?;
        }
        let look = self.look.as_ref();
        let mut no_icons = None;
        let icons = self.kit.as_mut().map_or(&mut no_icons, |k| &mut k.icons);
        self.surface
            .refresh(w, !hidden, |f| glass(look, f), &mut |n, size| {
                glyph(icons, n, size)
            })
    }

    /// A turn of the surface: the reader's requests answered and the kit's motion
    /// (scrolling, the bar's fade) advanced; another frame while it moves.
    fn tick(&mut self, w: &mut Surface) {
        let Some(look) = self.look.as_mut() else {
            return;
        };
        let turned = self.surface.turn(w, &mut look.text);
        for a in turned.answered {
            // No input event behind it, so no activation token.
            self.serial = None;
            self.route(a, w);
            if self.closing {
                return;
            }
        }
        for a in turned.ticked {
            self.route(a, w);
            if self.closing {
                return;
            }
        }
        if turned.changed {
            self.want_icons();
            self.refresh(w);
        }
    }

    fn publish_semantics(&mut self) {
        self.surface
            .set_name(crate::i18n::text("settings.apps.section"));
        self.surface.publish();
    }
}

/// A themed glyph for the kit (the search's), by name and logical size.
/// App `e`'s icon at `side` pixels and `scale`, if the icon memory has it ready.
fn asset_of(
    memory: Option<&Arc<crate::icon_memory::Memory>>,
    e: &Entry,
    side: u32,
    scale: f64,
) -> Option<Arc<crate::icon_memory::Asset>> {
    let memory = memory?;
    let key = memory.current_app(&e.id, side, scale)?;
    memory.get(&key)
}

fn glyph(
    icons: &mut Option<nk_icons::Icons>,
    name: &str,
    size: f64,
) -> Option<Arc<nk_icons::Icon>> {
    if name.is_empty() {
        return None;
    }
    icons.as_mut()?.get(name, size.round() as u32).ok()
}

/// The panel glass for a frame's panes, each pane's tone and shadow for its size.
fn glass(look: Option<&Look>, frame: &nk::shell::Declaration) -> Option<Material> {
    let panel = &look?.window.panel;
    let base = panel.at(0.).ok()?;
    let groups = frame
        .groups(base.tone, base.shadow)
        .into_iter()
        .map(|mut g| {
            let side = g
                .shapes
                .iter()
                .map(|s| s.width.min(s.height))
                .fold(f64::INFINITY, f64::min);
            if let Ok(m) = panel.at(side) {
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

/// Whether the first frame may still wait for icons, `elapsed` after Apps was asked for.
fn holds(presented: bool, elapsed: Duration) -> bool {
    !presented && elapsed < ICON_WAIT
}

fn search_worker(
    conn: zbus::blocking::Connection,
    epoch: u64,
    queries: Receiver<String>,
    inbox: Arc<Mutex<Inbox>>,
    waker: Waker,
) {
    while let Ok(mut q) = queries.recv() {
        // Only the newest of the queries typed meanwhile is asked.
        while let Ok(newer) = queries.try_recv() {
            q = newer;
        }
        let result = crate::apps::search(&conn, epoch, &q, SEARCH_LIMIT);
        inbox.lock().unwrap().results.push((q, result));
        if waker.wake().is_err() {
            return;
        }
    }
}

/// The dragged app's picture: its icon, premultiplied in the compositor's byte order, at
/// `side` logical with the pointer at its centre.
fn drag_icon(icon: &Icon, side: u32) -> DragIcon {
    let mut pixels = Vec::with_capacity(icon.rgba.len());
    for p in icon.rgba.as_chunks::<4>().0 {
        let a = u16::from(p[3]);
        let pm = |c: u8| ((u16::from(c) * a + 127) / 255) as u8;
        pixels.extend_from_slice(&[pm(p[2]), pm(p[1]), pm(p[0]), p[3]]);
    }
    DragIcon {
        pixel_width: icon.width as u16,
        pixel_height: icon.height as u16,
        width: side,
        height: side,
        hotspot: (side as i32 / 2, side as i32 / 2),
        pixels,
    }
}

impl Application for Launcher {
    fn poll_interval_ms(&self) -> u32 {
        if !self.icons_presented {
            return ICON_WAIT
                .saturating_sub(self.icon_start.elapsed())
                .as_millis()
                .clamp(1, 1000) as u32;
        }
        self.surface.poll_interval_ms()
    }
    fn idle(&mut self, w: &mut Surface) -> nk_wayland::Result<()> {
        if !self.icons_presented && !self.waiting_for_icons() {
            w.redraw();
        }
        let generation = crate::i18n::generation();
        if std::mem::take(&mut self.refresh_pending) || self.locale_generation != generation {
            self.locale_generation = generation;
            self.refresh(w);
        }
        self.tick(w);
        if let Some(look) = self.look.as_mut().filter(|_| !self.closing) {
            let allowed = self.icons_presented && !self.dragging;
            self.surface
                .sync_tooltip(w, allowed, &look.window, &mut look.text);
        }
        Ok(())
    }
    fn event(&mut self, event: Event, w: &mut Surface) -> nk_wayland::Result<()> {
        if matches!(event, Event::FrameDone) {
            let commit = self.metrics_commit;
            crate::icon_metrics::emit(
                "frame-done",
                serde_json::json!({"surface":"apps","instance":self.metrics_id,"commit":commit}),
            );
            self.tick(w);
        }
        if std::mem::take(&mut self.refresh_pending) {
            self.refresh(w);
        }
        if self.close.load(Ordering::SeqCst) && !self.closing {
            self.finish(w);
            return Ok(());
        }
        if self.surface.tooltip_event(&event) {
            return Ok(());
        }
        // The pointer alone changes nothing a reader is told.
        let quiet = matches!(
            event,
            Event::Motion(..) | Event::PointerLeave | Event::FrameDone
        );
        match event {
            Event::Configure => {
                w.keep_last_frame_on_paint_error();
                let _span = crate::icon_metrics::span(
                    "apps-stage",
                    serde_json::json!({"instance":self.metrics_id,"stage":"configure"}),
                );
                self.size = w.size();
                self.scale = w.scale();
                self.load_look();
                if self.surface.pane_layer().is_none()
                    && !self.layers_failed
                    && w.supports_layers()
                    && let Err(error) = self.create_layers(w)
                {
                    self.use_inline_search(w, error);
                }
                let first = self.layout.is_none();
                self.relayout();
                if first && self.layout.is_some() {
                    // Typing goes to the search from the start; no ring until the keys move.
                    self.surface
                        .state_mut()
                        .request(&SEARCH_INPUT.into(), false);
                    self.surface.state_mut().hide_ring();
                }
                w.set_text_input(self.surface.state().text_input());
                self.want_icons();
                self.refresh(w);
            }
            Event::Wake => {
                let _span = crate::icon_metrics::span(
                    "apps-stage",
                    serde_json::json!({"instance":self.metrics_id,"stage":"wake"}),
                );
                self.tick(w);
                if self.closing {
                    return Ok(());
                }
                if self.drain() && self.entered {
                    self.launch_first(w);
                    if self.closing {
                        return Ok(());
                    }
                }
                self.want_icons();
                self.refresh(w);
            }
            Event::Closed => self.finish(w),
            // The search's layer: the kit routes it to the view, in the panel's coordinates.
            Event::Layer {
                id,
                event: ref layer,
            } if self.surface.pane_layer() == Some(id) => {
                if self.dragging {
                    return Ok(());
                }
                if let nk_wayland::LayerEvent::Button { serial, .. } = layer {
                    self.serial = Some(*serial);
                }
                let scrolled = matches!(layer, nk_wayland::LayerEvent::Scroll(_));
                let changed = self.view_event(&event, w);
                if self.closing {
                    return Ok(());
                }
                if scrolled {
                    // The rows scroll under the search, so the wheel over it scrolls them.
                    self.want_icons();
                }
                if changed {
                    self.refresh(w);
                }
            }
            Event::Motion(x, y) => {
                self.pointer = (x, y);
                if let Some((i, at, serial)) = self.pressed
                    && !self.dragging
                    && ((x - at.0).powi(2) + (y - at.1).powi(2)).sqrt() > DRAG_SLOP
                {
                    self.start_drag(i, serial, w);
                    return Ok(());
                }
                if !self.dragging && self.view_event(&event, w) {
                    self.refresh(w);
                }
            }
            Event::PointerLeave => {
                if self.view_event(&event, w) {
                    self.refresh(w);
                }
            }
            Event::Button {
                button: LEFT_BUTTON,
                pressed: true,
                serial,
                ..
            } if !self.dragging => {
                self.serial = Some(serial);
                let panel = self.layout.map_or([0.; 4], |l| l.panel);
                self.outside_press = !inside(panel, self.pointer);
                self.pressed = self
                    .surface
                    .state()
                    .hover()
                    .and_then(|k| item_index(&k.0))
                    .map(|i| (i, self.pointer, serial));
                self.view_event(&event, w);
                if !self.closing {
                    w.set_text_input(self.surface.state().text_input());
                    self.refresh(w);
                }
            }
            Event::Button {
                button: LEFT_BUTTON,
                pressed: false,
                serial,
                ..
            } if !self.dragging => {
                self.serial = Some(serial);
                self.pressed = None;
                let panel = self.layout.map_or([0.; 4], |l| l.panel);
                if self.outside_press && !inside(panel, self.pointer) {
                    self.finish(w);
                    return Ok(());
                }
                self.outside_press = false;
                self.view_event(&event, w);
                if !self.closing {
                    w.set_text_input(self.surface.state().text_input());
                    self.refresh(w);
                }
            }
            Event::Scroll(amount) if !self.dragging => {
                self.surface.state_mut().scroll(amount.into());
                self.want_icons();
                self.refresh(w);
            }
            Event::Key(key) if !self.dragging => self.key(key, w),
            Event::Ime(_) | Event::PasteReply { .. } if !self.dragging => {
                self.view_event(&event, w);
                if !self.closing {
                    w.set_text_input(self.surface.state().text_input());
                    self.refresh(w);
                }
            }
            Event::DragEnded { dropped } => {
                eprintln!("nidara-shell: Apps drag ended (dropped: {dropped})");
                self.finish(w);
            }
            Event::ActivationToken { request, token } => {
                if let Some((id, generation)) = self.pending.remove(&request) {
                    self.send_launch(id, generation, Some(token.into_string()));
                    self.finish(w);
                }
            }
            Event::Focus(_) => {
                self.view_event(&event, w);
            }
            Event::ActivationTokenFailed { request, reason } => {
                if let Some((id, generation)) = self.pending.remove(&request) {
                    eprintln!(
                        "nidara-shell: activation token failed ({reason:?}); launching without one"
                    );
                    self.send_launch(id, generation, None);
                    self.finish(w);
                }
            }
            _ => {}
        }
        if !self.closing && !quiet {
            self.publish_semantics();
        }
        Ok(())
    }

    fn paint(&mut self, f: nk_wayland::Frame) -> nk_wayland::Result<nk_wayland::Painted> {
        let _span = crate::icon_metrics::span(
            "apps-stage",
            serde_json::json!({"instance":self.metrics_id,"stage":"paint","held":self.waiting_for_icons()}),
        );
        if self.dragging
            || self.closing
            || self.look.is_none()
            || self.kit.is_none()
            || self.waiting_for_icons()
        {
            return Ok(self.surface.blank(&f));
        }
        let first = !self.icons_presented;
        self.icons_presented = true;
        let accent = self
            .look
            .as_ref()
            .map(|l| l.window.tokens.dropdown.menu.accent);
        // The view, then the app icons and the "new" dots in their slots, faded and cut as
        // their tiles; kept from frame to frame, so a change repaints only what it changed.
        let (memory, all, side, scale) = (
            self.memory.as_ref(),
            &self.all,
            self.icon_side() as u32,
            self.scale,
        );
        let mut no_icons = None;
        let icons = self.kit.as_mut().map_or(&mut no_icons, |k| &mut k.icons);
        let painted =
            self.surface
                .paint(&f, &mut |n, size| glyph(icons, n, size), |c, state| {
                    let rect = |r: [f64; 4]| Rect {
                        x: r[0] as f32,
                        y: r[1] as f32,
                        width: r[2] as f32,
                        height: r[3] as f32,
                    };
                    for p in state.placed() {
                        let Some(visible) = p.visible() else {
                            continue;
                        };
                        let Some(i) = item_index(&p.key.0) else {
                            continue;
                        };
                        let slot = p.key.0.rsplit('/').next().unwrap_or("");
                        if !matches!(slot, "icon" | "new") || p.alpha <= 0. {
                            continue;
                        }
                        let fading = p.alpha < 1.;
                        if fading {
                            c.push_opacity(p.alpha);
                        }
                        c.clip(rect(visible));
                        if slot == "icon" {
                            let asset = all
                                .get(i)
                                .and_then(|e| asset_of(memory, e, side, scale))
                                .unwrap_or_else(crate::icon_memory::generic);
                            c.image(&asset.raster, rect(p.rect), ImageFit::Contain);
                        } else if let Some(accent) = accent {
                            c.rounded_rect(rect(p.rect), p.rect[2] / 2., accent);
                        }
                        c.pop_clip();
                        if fading {
                            c.pop_opacity();
                        }
                    }
                    Ok(())
                })?;
        if first {
            // The search's layer waited for the panel's first frame, so both show together.
            self.refresh_pending = true;
        }
        Ok(painted)
    }

    fn committed(&mut self, commit: u64) {
        #[cfg(feature = "visual-inspector")]
        crate::inspection::record(
            "apps",
            commit,
            &[("page", self.surface.inspection_geometry())],
        );
        self.metrics_commit = commit;
        if !crate::icon_metrics::enabled() || self.look.is_none() || self.closing {
            return;
        }
        let mut ready = 0;
        let mut wanted = 0;
        let mut rectangles = Vec::new();
        for (p, i) in self.slots() {
            if p.visible().is_none() {
                continue;
            }
            rectangles.push(p.rect);
            wanted += 1;
            ready += usize::from(self.asset(&self.all[i]).is_some());
        }
        crate::icon_metrics::emit(
            "frame",
            serde_json::json!({"surface":"apps","visible":self.icons_presented,"instance":self.metrics_id,"commit":commit,"ready":ready,"wanted":wanted,"rectangles":rectangles,"size":self.size}),
        );
    }

    fn material(&self) -> Option<Material> {
        // Match the buffer we painted, even if a worker completes meanwhile.
        if !self.icons_presented || self.dragging || self.closing || self.size.0 == 0 {
            return None;
        }
        glass(self.look.as_ref(), self.surface.frame())
    }
}

/// One Apps layer's whole life on its own thread: on the output the compositor chooses
/// (the one in use), over everything, with the keyboard.
pub fn run(mut launcher: Launcher, wake: (Waker, WakeSource)) -> nk_wayland::Result<()> {
    {
        let _span = crate::icon_metrics::span(
            "apps-stage",
            serde_json::json!({"instance":launcher.metrics_id,"stage":"workers"}),
        );
        launcher.start_workers(wake.0);
    }
    crate::icon_metrics::emit(
        "apps-layer-start",
        serde_json::json!({"instance":launcher.metrics_id}),
    );
    nk_wayland::run_layer(
        launcher,
        Options {
            material: true,
            map: true,
            app_id: NAMESPACE,
            title: &crate::i18n::text("settings.apps.section"),
            size: (0, 0),
            require_material: None,
        },
        ShellSurfaceSpec {
            namespace: NAMESPACE,
            output: None,
            layer: ShellSurfaceLevel::Overlay,
            placement: ShellSurfacePlacement {
                anchor: Edges::TOP | Edges::BOTTOM | Edges::LEFT | Edges::RIGHT,
                size: (0, 0),
                exclusive_zone: -1,
                margin: [0; 4],
                keyboard: KeyboardMode::Exclusive,
            },
        },
        Some(wake.1),
        Instant::now(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app(id: &str, name: &str, visible: bool) -> App {
        App {
            id: id.into(),
            generation: 1,
            name: name.into(),
            launchable: true,
            visible,
            ..Default::default()
        }
    }

    #[test]
    fn the_first_frame_waits_for_icons_only_briefly() {
        assert!(holds(false, Duration::from_millis(100)));
        assert!(!holds(false, Duration::from_millis(300)));
        assert!(!holds(true, Duration::ZERO));
    }

    #[test]
    fn lists_visible_apps_a_to_z() {
        let list = entries(&[
            app("b.desktop", "beta", true),
            app("a.desktop", "Alpha", true),
            app("h.desktop", "Hidden", false),
            app("apps.desktop", "", true),
        ]);
        let names: Vec<&str> = list.iter().map(|e| e.name.as_str()).collect();
        assert_eq!(names, ["Alpha", "apps", "beta"]);
    }

    #[test]
    fn a_tile_key_names_its_app_and_its_parts() {
        assert_eq!(item_index(&item_key(12)), Some(12));
        assert_eq!(item_index("a:12/icon"), Some(12));
        assert_eq!(item_index(SEARCH), None);
    }

    #[test]
    fn a_dragged_icon_is_premultiplied_bgra() {
        let i = drag_icon(
            &Icon {
                width: 1,
                height: 1,
                rgba: vec![255, 0, 0, 128],
                generic: false,
            },
            64,
        );
        assert_eq!(i.pixels, [0, 0, 128, 128]);
        assert_eq!(i.hotspot, (32, 32));
    }
}
