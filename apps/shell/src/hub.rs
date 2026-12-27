// SPDX-License-Identifier: GPL-3.0-or-later
//! The hub (DOCK.md §2): it owns every source and the model, builds one immutable frame per
//! change and hands it to every dock, and carries out what the docks ask for. Service calls
//! run on short-lived workers so a slow one never holds the frames back.
use crate::apps::{AppsState, AppsUpdate, TRASH_EMPTY, TRASH_FULL};
use crate::geometry::BAR_RESERVATION;
use crate::hyalo::{HyaloUpdate, HyaloWindow};
use crate::menu::{Command, Launch};
use crate::model::{App, Inputs, Item, Kind, Model, View, Window};
use crate::prefs::Prefs;
use crate::shell1::{self, Status};
use nidara_hyalo_ipc::SwitchStep;
use nk_render::Raster;
use nk_wayland::{OutputId, Waker};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender};

/// What one dock needs to draw and act; the same view for every dock.
#[derive(Clone, Debug)]
pub struct Frame {
    pub view: View,
    pub prefs: Prefs,
    /// The provisional top reservation a side dock stays below (BAR_RESERVATION).
    pub reserved_top: f64,
    pub icons: HashMap<String, Arc<Raster>>,
    pub icons_ready: bool,
    /// The same art at the largest magnified size, for icons drawn bigger than `icons`.
    pub large_icons: HashMap<String, Arc<Raster>>,
    pub trash: Option<crate::trash::TrashState>,
    pub focused: Option<u64>,
    pub hyalo_epoch: u64,
    pub can_launch: bool,
    /// What the menus may offer: the catalogue's records, window titles, and the services.
    pub catalogue: Arc<HashMap<String, App>>,
    pub titles: Arc<HashMap<u64, String>>,
    pub can_edit_layout: bool,
    pub can_autostart: bool,
    pub can_open_directory: bool,
    pub can_open_file: bool,
    /// The Dock page of Settings can be asked for.
    pub can_settings: bool,
    /// Locked, or a fullscreen window on this dock's output: no dock.
    pub hidden: bool,
    /// The desktops' overview is open here: Hyalo has the dock off the screen, and nothing of
    /// it stays open.
    pub away: bool,
    /// The minimized windows whose target this dock publishes.
    pub targets: HashSet<u64>,
    /// Minimized windows Hyalo is still drawing on their way into the dock: their slot
    /// stays empty until they land, so the window that travels is the picture that stays.
    pub flying: HashSet<u64>,
    pub output_sizes: HashMap<String, (u32, u32)>,
    pub tokens: Option<Arc<Value>>,
    /// The dock's skin: dark (white ink, dark glass) when the system prefers dark.
    pub dark: bool,
    /// Raised by each keyboard-focus request aimed at THIS dock (0: never); the dock takes
    /// the keyboard when it sees a number it has not seen.
    pub keyboard: u64,
}
impl Frame {
    pub fn empty(prefs: Prefs, tokens: Option<Arc<Value>>) -> Self {
        Frame {
            view: Model::default().view(&Inputs::default()),
            prefs,
            reserved_top: BAR_RESERVATION,
            icons: HashMap::new(),
            icons_ready: false,
            large_icons: HashMap::new(),
            trash: None,
            focused: None,
            hyalo_epoch: 0,
            can_launch: false,
            catalogue: Default::default(),
            titles: Default::default(),
            can_edit_layout: false,
            can_autostart: false,
            can_open_directory: false,
            can_open_file: false,
            can_settings: false,
            hidden: false,
            away: false,
            targets: HashSet::new(),
            flying: HashSet::new(),
            output_sizes: HashMap::new(),
            tokens,
            dark: true,
            keyboard: 0,
        }
    }
}

/// What a dock asks for.
#[derive(Clone, Debug, PartialEq)]
pub enum Request {
    CloseNc,
    ToggleNc {
        output: Option<String>,
    },
    NotificationBulk {
        view: u64,
        group: Option<String>,
    },
    NotificationHover {
        instance: u64,
        on: bool,
    },
    NotificationPanel {
        output: String,
        open: bool,
    },
    NotificationError {
        instance: u64,
        content: u64,
        message: String,
    },
    NotificationAction {
        instance: u64,
        content: u64,
        key: Option<String>,
        token: Option<String>,
    },
    /// The window chosen in the switcher with the pointer or by a reader.
    Switch {
        id: u64,
        epoch: u64,
    },
    /// A Hyalo window command, valid only under the connection epoch it was made in.
    Window {
        verb: &'static str,
        id: u64,
        epoch: u64,
    },
    Launch {
        id: String,
        generation: u64,
        token: Option<String>,
    },
    OpenFolder {
        uri: String,
        token: Option<String>,
    },
    OpenFile {
        uri: String,
        token: Option<String>,
    },
    OpenTrash {
        token: Option<String>,
    },
    Targets {
        output: String,
        targets: BTreeMap<u64, [f64; 4]>,
        /// The ones it has a picture of on the screen.
        pictured: BTreeSet<u64>,
    },
    /// Keyboard focus to the dock (Shell1 `focus:dock`).
    FocusDock,
    /// A menu row (menu.rs); `token` from the click or key that chose it, when it starts
    /// something.
    Menu {
        command: Command,
        token: Option<String>,
    },
    /// The icon size a separator's drag, a key or a reader asked for (resize.rs).
    IconSize(u32),
    /// Remove a pin and place its surviving group in the shared running order.
    UnpinAt {
        key: String,
        id: String,
        before: Option<String>,
    },
    /// Open Apps, or close it when it is open (Shell1 `surface:app-grid`).
    ToggleApps,
    /// Open or close the Control Center of the bar on the focused window's output
    /// (Shell1 `surface:cc`, the Super+C shortcut). The bar owns the panel.
    /// A hardware key changed something (ShowOSD).
    Indicate(crate::indicator::Change),
    ToggleCc {
        keyboard: bool,
    },
    /// A tray item's left click, at a global logical point: its owner's window comes
    /// forward, or the app is asked (tray.rs).
    TrayActivate {
        item: crate::tray::TrayItem,
        at: (i32, i32),
    },
}

pub enum HubEvent {
    Notifications(crate::notification_wire::Update),
    NotificationBulkDone {
        view: u64,
        error: String,
    },
    NotificationPrefs(crate::notifications::Preferences),
    NotificationDone {
        instance: u64,
        content: u64,
        error: Option<String>,
    },
    Apps(AppsUpdate),
    IconsChanged,
    Language,
    /// None: the Trash's fill cannot be told.
    Trash(Option<crate::trash::TrashState>),
    Hyalo(HyaloUpdate),
    Prefs(Prefs),
    DockUp {
        id: OutputId,
        name: String,
        size: (u32, u32),
        scale: f64,
        frames: Sender<Arc<Frame>>,
        waker: Waker,
    },
    DockChanged {
        id: OutputId,
        name: String,
        size: (u32, u32),
        scale: f64,
    },
    DockDown(OutputId),
    /// A bar is up on an output (bar.rs); it takes its frames from `frames`.
    BarUp {
        id: OutputId,
        name: String,
        frames: Sender<Arc<crate::bar::BarFrame>>,
        waker: Waker,
    },
    BarDown(OutputId),
    Region(crate::barmodel::Region),
    BarPrefs(crate::prefs::Bar),
    /// What the bar's widgets show (status.rs).
    Widgets(crate::status::Update),
    /// The Control Center's grid as stored (cclayout.rs).
    CcLayout(crate::cclayout::Stored),
    Tray(Arc<Vec<crate::tray::TrayItem>>),
    Request(Request),
    /// The icon-size Apply in flight answered, taken or refused.
    IconSizeDone,
    /// Apps' layer number `n` ended.
    AppsClosed(u64),
}

/// The Apps layer while it is up: its number, and what closes it.
struct OpenApps {
    n: u64,
    close: Arc<AtomicBool>,
    waker: Waker,
}

struct DockHandle {
    name: String,
    size: (u32, u32),
    scale: f64,
    frames: Sender<Arc<Frame>>,
    waker: Waker,
}

struct BarHandle {
    name: String,
    frames: Sender<Arc<crate::bar::BarFrame>>,
    waker: Waker,
}

struct PendingUnpin {
    key: String,
    id: String,
    before: Option<String>,
    epoch: u64,
    at: std::time::Instant,
}

/// How long a new window waits for the application service to say whose it is before the
/// dock shows it as an unknown app: as long as the shell waits for any answer about a
/// window. Answers measured between 18 and 309 ms (#1127).
const IDENTITY_WAIT: std::time::Duration = crate::hyalo::DEADLINE;
/// How long an app drawn with its own icon keeps it while the answer is that it has none:
/// an update takes the file away and writes it again.
const LOST_ICON: std::time::Duration = std::time::Duration::from_secs(3);

pub struct Hub {
    history: crate::notifications::History,
    nc_output: Option<String>,
    nc_generation: u64,
    nc_error: String,
    notifications: crate::notifications::Stack,
    notification_prefs: crate::notifications::Preferences,
    notification_owner: Option<String>,
    notification_panels: HashSet<String>,
    started: std::time::Instant,
    model: Model,
    pending_unpins: Vec<PendingUnpin>,
    apps: Option<AppsState>,
    /// Why there is no catalogue, as last logged.
    apps_unavailable: Option<String>,
    windows: Vec<HyaloWindow>,
    /// Windows the application service has not answered for yet: when each was first seen
    /// without an answer, or None once [`IDENTITY_WAIT`] passed and it is shown as unknown.
    identity_wait: HashMap<u64, Option<std::time::Instant>>,
    hyalo_epoch: u64,
    hyalo_run: u64,
    locked: bool,
    prefs: Prefs,
    docks: HashMap<OutputId, DockHandle>,
    // Presentation references only; decoded ownership and freshness live in Memory.
    icons: HashMap<String, Arc<Raster>>,
    large_icons: HashMap<String, Arc<Raster>>,
    /// The entries drawn with an icon of their own, and since when the service says that
    /// one of them has none ([`LOST_ICON`]).
    own_icons: HashMap<String, Option<std::time::Instant>>,
    /// Hyalo and the Trash have said how they are, or that they cannot: what the dock's
    /// first picture needs besides the applications.
    windows_heard: bool,
    trash_heard: bool,
    memory: Option<Arc<crate::icon_memory::Memory>>,
    /// The glyphs drawn for our own entries in the dock's ink (`inked_fallback`), by dock id,
    /// kept with what each was made from, so the same picture is handed out until the theme,
    /// the size or the skin changes.
    inked: std::cell::RefCell<HashMap<String, Inked>>,
    trash: Option<crate::trash::TrashState>,
    apps_conn: Option<zbus::blocking::Connection>,
    tokens: Option<Arc<Value>>,
    /// The latest keyboard-focus request: its number and the dock it went to.
    keyboard: (u64, String),
    /// The latest Control Center toggle request: its number, the bar it went to and
    /// whether it came from the keyboard.
    cc_toggle: (u64, String, bool),
    /// Alt+Tab while its keys are held (switcher.rs).
    switcher: Option<Arc<crate::switcher::Switcher>>,
    /// What a hardware key last changed (indicator.rs).
    indicator: Option<Arc<crate::indicator::Indicator>>,
    /// The desktops' overview as Hyalo last said (overview.rs).
    overview: Option<nidara_hyalo_ipc::Overview>,
    /// When it last opened or closed, by Hyalo's word.
    overview_turned: Option<std::time::Instant>,
    /// What Shell1 answers from, and its connection for StateChanged.
    status: Arc<Status>,
    shell1: Option<zbus::blocking::Connection>,
    /// Settings can be reached on the bus (owned or activatable), checked at start.
    can_settings: bool,
    /// The hub's own inbox, for a worker to say its Apply answered; and the icon-size
    /// Applies, one in flight and the latest waiting (resize.rs).
    inbox: Option<Sender<HubEvent>>,
    resize: crate::resize::Coalesce,
    launcher: Option<OpenApps>,
    launchers: u64,
    workspaces: Arc<Vec<crate::hyalo::Workspace>>,
    bars: HashMap<OutputId, BarHandle>,
    region: crate::barmodel::Region,
    bar_prefs: Arc<crate::prefs::Bar>,
    launcher_generation: u64,
    widgets: crate::status::Status,
    cc_layout: Arc<crate::cclayout::Stored>,
    tray: Arc<Vec<crate::tray::TrayItem>>,
}

/// Which dock a keyboard-focus request goes to: the focused window's output's, else the
/// first by name.
pub fn focus_output<'a>(windows: &[HyaloWindow], outputs: &'a [String]) -> Option<&'a str> {
    let focused = windows
        .iter()
        .find(|w| w.window.focused)
        .map(|w| w.output.as_str());
    outputs
        .iter()
        .find(|o| Some(o.as_str()) == focused)
        .or_else(|| outputs.iter().min())
        .map(String::as_str)
}

/// Every window gets ONE publishing dock: its own output's, else the first remaining one.
/// An inked glyph, with the key and the skin it was painted from.
type Inked = (crate::icon_memory::Key, bool, Arc<Raster>);

/// A glyph to read: its icon theme, its name and extra theme directories.
type Glyph = (String, &'static str, Vec<std::path::PathBuf>);

/// The glyph the dock draws for one of our own entries when the icon theme has none of its
/// own icon (Papirus has neither `view-app-grid` nor `help-about` in full colour):
/// - Apps (the app grid): the theme's symbolic `view-app-grid`, its 3×3 dots.
/// - About: the information glyph of the Nidara icon theme, as a notification with no
///   icon of its own.
fn inked_fallback(id: &str, theme: &str) -> Option<Glyph> {
    match id {
        crate::launcher::DESKTOP_ID => {
            Some((theme.to_string(), crate::launcher::ICON_SYMBOLIC, vec![]))
        }
        ABOUT_ID => {
            let (theme, extra) = crate::paths::nidara_icon_theme();
            Some((theme, crate::notification_card::UNKNOWN_SENDER, extra))
        }
        _ => None,
    }
}

/// What the dock draws for one entry.
#[derive(Clone, Copy, Debug, PartialEq)]
enum DockArt {
    /// Applications1's answer: the entry's own icon, or the theme's generic one.
    Answer,
    /// Its glyph (`inked_fallback`).
    Glyph,
    /// The theme's generic icon, read by the shell when Applications1 cannot answer.
    Generic,
    /// Nothing yet, or nothing: the Trash keeps its own symbol.
    Nothing,
}

/// `answer`: Some(whether it is the theme's generic icon) once Applications1 answered.
/// One of our own entries (`glyph`) takes its glyph wherever it has no icon of its own.
fn dock_art(answer: Option<bool>, unavailable: bool, glyph: bool, trash: bool) -> DockArt {
    match answer {
        Some(false) => DockArt::Answer,
        Some(true) if glyph => DockArt::Glyph,
        Some(true) => DockArt::Answer,
        None if !unavailable => DockArt::Nothing,
        None if glyph => DockArt::Glyph,
        None if trash => DockArt::Nothing,
        None => DockArt::Generic,
    }
}

/// About's entry (`nidara-about.desktop`, `Icon=help-about`).
const ABOUT_ID: &str = "nidara-about.desktop";

pub fn target_owners<'a>(windows: &[HyaloWindow], outputs: &'a [String]) -> HashMap<u64, &'a str> {
    let mut sorted: Vec<&String> = outputs.iter().collect();
    sorted.sort();
    windows
        .iter()
        .filter(|w| w.window.minimized)
        .filter_map(|w| {
            let own = sorted
                .iter()
                .find(|o| **o == &w.output)
                .or(sorted.first())?;
            Some((w.window.id, own.as_str()))
        })
        .collect()
}

impl Hub {
    pub fn new(
        prefs: Prefs,
        apps_conn: Option<zbus::blocking::Connection>,
        tokens: Option<Arc<Value>>,
        status: Arc<Status>,
        shell1: Option<zbus::blocking::Connection>,
    ) -> Self {
        Hub {
            history: Default::default(),
            nc_output: None,
            nc_generation: 0,
            nc_error: String::new(),
            notifications: Default::default(),
            notification_prefs: Default::default(),
            notification_owner: None,
            notification_panels: Default::default(),
            started: std::time::Instant::now(),
            model: Model::default(),
            pending_unpins: vec![],
            apps: None,
            apps_unavailable: None,
            windows: vec![],
            identity_wait: HashMap::new(),
            hyalo_epoch: 0,
            hyalo_run: 0,
            locked: false,
            prefs,
            docks: HashMap::new(),
            icons: HashMap::new(),
            large_icons: HashMap::new(),
            own_icons: HashMap::new(),
            windows_heard: false,
            trash_heard: false,
            trash: None,
            memory: crate::icon_memory::global(),
            inked: Default::default(),
            apps_conn,
            tokens,
            keyboard: (0, String::new()),
            cc_toggle: (0, String::new(), false),
            switcher: None,
            indicator: None,
            overview: None,
            overview_turned: None,
            status,
            shell1,
            can_settings: false,
            inbox: None,
            resize: Default::default(),
            launcher: None,
            launchers: 0,
            workspaces: Arc::default(),
            bars: HashMap::new(),
            region: Default::default(),
            bar_prefs: Arc::default(),
            launcher_generation: 0,
            widgets: Default::default(),
            cc_layout: Default::default(),
            tray: Arc::default(),
        }
    }

    /// Whether `org.nidara.Settings` answers: owned now, or activatable.
    pub fn with_settings(mut self, reachable: bool) -> Self {
        self.can_settings = reachable;
        self
    }

    pub fn with_inbox(mut self, inbox: Sender<HubEvent>) -> Self {
        self.inbox = Some(inbox);
        self
    }

    /// One Config1 Apply of the icon size; the next waits until it answers. What the docks
    /// show comes back through the GSettings watcher: only what Config1 committed.
    fn icon_size(&mut self, size: u32) {
        let Some(size) = self.resize.want(size) else {
            return;
        };
        self.send_icon_size(size);
    }

    fn send_icon_size(&mut self, size: u32) {
        let (Some(conn), Some(inbox)) = (self.apps_conn.clone(), self.inbox.clone()) else {
            // Nowhere to send it: nothing in flight, nothing waiting.
            self.resize = Default::default();
            return;
        };
        let _ = std::thread::Builder::new()
            .name("dock-icon-size".into())
            .spawn(move || {
                let value = crate::menu::PrefValue::Number(size as f64);
                if let Err(e) = crate::prefs::apply(&conn, "dock.iconSize", &value) {
                    eprintln!("nidara-shell: request failed: {e}");
                }
                let _ = inbox.send(HubEvent::IconSizeDone);
            });
    }

    pub fn run(mut self, rx: Receiver<HubEvent>) {
        loop {
            let now = self.notification_now();
            let retired = self
                .notifications
                .entries
                .iter()
                .map(|b| b.notice.clone())
                .collect();
            if self.notifications.expire(now) {
                self.retire_transients(retired);
                self.publish();
            }
            if self.identity_give_up() {
                self.publish();
            }
            if self.lost_icons_give_up() {
                self.request_icons();
                self.publish();
            }
            let notice = self.notifications.next_deadline().map(|at| {
                std::time::Duration::from_millis(at.saturating_sub(self.notification_now()))
            });
            let identity = self
                .identity_wait
                .values()
                .flatten()
                .map(|at| IDENTITY_WAIT.saturating_sub(at.elapsed()))
                .min();
            let icons = self
                .own_icons
                .values()
                .flatten()
                .map(|at| LOST_ICON.saturating_sub(at.elapsed()))
                .min();
            let wait = [notice, identity, icons].into_iter().flatten().min();
            let event = match wait {
                Some(wait) => match rx.recv_timeout(wait) {
                    Ok(e) => e,
                    Err(std::sync::mpsc::RecvTimeoutError::Timeout) => continue,
                    Err(_) => break,
                },
                None => match rx.recv() {
                    Ok(e) => e,
                    Err(_) => break,
                },
            };
            let mut retired: Vec<_> = self.notifications.entries.iter().filter(|b| !matches!(&event,
                HubEvent::Notifications(crate::notification_wire::Update::Removed(_, ids)) if ids.contains(&b.notice.id))).map(|b| b.notice.clone()).collect();
            if let HubEvent::Notifications(crate::notification_wire::Update::Notified(owner, n)) =
                &event
                && self.notification_owner.as_ref() == Some(owner)
            {
                retired.push(n.clone());
            }
            let owner = self.notification_owner.clone();
            if self.handle(event) {
                let gates = self.notification_gates();
                self.notifications
                    .gates(gates, &self.notification_prefs, self.notification_now());
                if self.notification_owner == owner {
                    self.retire_transients(retired);
                }
                self.publish();
            }
        }
    }

    fn retire_transients(&self, candidates: Vec<crate::notifications::Notice>) {
        let (Some(conn), Some(owner)) = (self.apps_conn.clone(), self.notification_owner.clone())
        else {
            return;
        };
        let mut seen = HashSet::new();
        let retired: Vec<_> = candidates
            .into_iter()
            .filter(|n| {
                n.transient()
                    && !self
                        .notifications
                        .entries
                        .iter()
                        .any(|b| b.notice.id == n.id)
                    && seen.insert((n.id, n.revision))
            })
            .collect();
        if retired.is_empty() {
            return;
        }
        worker(move || {
            for n in retired {
                if let Err(e) =
                    crate::notification_wire::expire_transient(&conn, &owner, n.id, n.revision)
                {
                    eprintln!("nidara-shell: transient retirement: {e}");
                }
            }
            Ok(())
        });
    }

    fn notification_now(&self) -> u64 {
        self.started.elapsed().as_millis().min(u64::MAX as u128) as u64
    }
    fn notification_gates(&self) -> crate::notifications::Gates {
        crate::notifications::Gates {
            locked: self.locked,
            panel: !self.notification_panels.is_empty() || self.nc_output.is_some(),
            game: self
                .workspaces
                .iter()
                .any(|w| w.name == "gamespace" && w.windows > 0),
        }
    }
    fn notification_action(
        &self,
        instance: u64,
        content: u64,
        key: Option<String>,
        token: Option<String>,
    ) {
        let (Some(b), Some(owner), Some(conn), Some(inbox)) = (
            self.notifications
                .current(instance, content)
                .or_else(|| self.history.current(instance, content)),
            self.notification_owner.clone(),
            self.apps_conn.clone(),
            self.inbox.clone(),
        ) else {
            return;
        };
        if key.as_ref().is_some_and(|k| !b.notice.has_action(k)) {
            return;
        }
        let id = b.notice.id;
        let revision = b.notice.revision;
        worker(move || {
            let error = crate::notification_wire::act(
                &conn,
                &owner,
                id,
                revision,
                key.as_deref(),
                token.as_deref(),
            )
            .err()
            .map(|error| {
                eprintln!("nidara-shell: notification action: {error}");
                "shell.notification.activation-failed".into()
            });
            let _ = inbox.send(HubEvent::NotificationDone {
                instance,
                content,
                error,
            });
            Ok(())
        });
    }
    fn handle(&mut self, event: HubEvent) -> bool {
        match event {
            HubEvent::Notifications(crate::notification_wire::Update::Reset(owner)) => {
                self.notification_owner = owner;
                self.nc_generation += 1;
                self.nc_error.clear();
                self.notifications.clear();
                self.history.clear();
            }
            HubEvent::Notifications(crate::notification_wire::Update::Snapshot(owner, records)) => {
                if self.notification_owner.as_ref() != Some(&owner) {
                    return false;
                }
                let transient: Vec<_> = records.iter().filter(|n| n.transient()).cloned().collect();
                for n in records {
                    self.history.put(n);
                }
                self.retire_transients(transient);
            }
            HubEvent::Notifications(crate::notification_wire::Update::Notified(owner, n)) => {
                if self.notification_owner.as_ref() != Some(&owner) {
                    return false;
                }
                self.history.put(n.clone());
                let outputs: Vec<_> = self.bars.values().map(|b| b.name.clone()).collect();
                let Some(output) = focus_output(&self.windows, &outputs) else {
                    return true;
                };
                self.notifications.push(
                    n,
                    output.to_string(),
                    self.notification_gates(),
                    &self.notification_prefs,
                    self.notification_now(),
                );
            }
            HubEvent::Notifications(crate::notification_wire::Update::Removed(owner, ids)) => {
                if self.notification_owner.as_ref() != Some(&owner) {
                    return false;
                }
                crate::icon_metrics::emit(
                    "nc-history-removed",
                    serde_json::json!({"count":ids.len()}),
                );
                for id in &ids {
                    self.notifications.resolve(*id);
                }
                self.history.remove(&ids);
            }
            HubEvent::Request(Request::CloseNc) => {
                self.nc_output = None;
                self.nc_generation += 1;
                self.nc_error.clear();
            }
            HubEvent::Request(Request::ToggleNc { output }) => {
                if self.locked {
                    return false;
                }
                let outputs: Vec<_> = self.bars.values().map(|b| b.name.clone()).collect();
                let target =
                    output.or_else(|| focus_output(&self.windows, &outputs).map(str::to_string));
                if target.as_ref().is_none_or(|name| !outputs.contains(name)) {
                    return false;
                }
                self.nc_output = if self.nc_output == target {
                    None
                } else {
                    target
                };
                self.nc_generation += 1;
                self.nc_error.clear();
            }
            HubEvent::Request(Request::NotificationBulk { view, group }) => {
                if self.locked || self.nc_output.is_none() || self.nc_generation != view {
                    return false;
                }
                if let (Some(conn), Some(owner), Some(inbox)) = (
                    self.apps_conn.clone(),
                    self.notification_owner.clone(),
                    self.inbox.clone(),
                ) {
                    worker(move || {
                        let error = crate::notification_wire::bulk(&conn, &owner, group.as_deref())
                            .err()
                            .map_or_else(String::new, |error| {
                                eprintln!("nidara-shell: clearing notifications: {error}");
                                "shell.nc.clear-failed".into()
                            });
                        let _ = inbox.send(HubEvent::NotificationBulkDone { view, error });
                        Ok(())
                    });
                }
            }
            HubEvent::NotificationBulkDone { view, error } => {
                if self.nc_generation == view {
                    self.nc_error = error;
                }
            }
            HubEvent::NotificationPrefs(p) => {
                self.widgets.dnd = p.dnd;
                // Its icon theme is also where the generic art and our own entries' glyphs
                // are read from.
                let theme_changed = p.icon_theme != self.notification_prefs.icon_theme;
                crate::icon_memory::set_theme(&p.icon_theme);
                self.notification_prefs = p;
                if theme_changed {
                    self.request_icons();
                }
            }
            HubEvent::NotificationDone {
                instance,
                content,
                error,
            } => {
                let error = error.unwrap_or_default();
                self.notifications
                    .set_error(instance, content, error.clone());
                self.history.set_error(instance, content, error);
            }
            HubEvent::Request(Request::NotificationError {
                instance,
                content,
                message,
            }) => {
                self.notifications
                    .set_error(instance, content, message.clone());
                self.history.set_error(instance, content, message);
            }
            HubEvent::Request(Request::NotificationHover { instance, on }) => {
                self.notifications.hover(
                    instance,
                    on,
                    &self.notification_prefs,
                    self.notification_now(),
                );
            }
            HubEvent::Request(Request::NotificationPanel { output, open }) => {
                if open {
                    self.notification_panels.insert(output);
                } else {
                    self.notification_panels.remove(&output);
                }
            }
            HubEvent::Request(Request::NotificationAction {
                instance,
                content,
                key,
                token,
            }) => self.notification_action(instance, content, key, token),
            HubEvent::Language => {
                if let Some(launcher) = &self.launcher {
                    let _ = launcher.waker.wake();
                }
            }
            HubEvent::IconsChanged => {
                self.request_icons();
            }
            HubEvent::Apps(AppsUpdate::State(s)) => {
                crate::icon_metrics::emit(
                    "catalogue",
                    serde_json::json!({"apps":s.apps.len(),"pins":s.pins.len()}),
                );
                let model = &mut self.model;
                self.pending_unpins.retain(|p| {
                    if p.epoch != s.epoch || p.at.elapsed() >= crate::reorder::HOLD {
                        return false;
                    }
                    let still_pinned = s.pins.iter().any(|pin| match pin {
                        crate::model::Pin::App { key, .. }
                        | crate::model::Pin::DefaultDirectory { key }
                        | crate::model::Pin::Folder { key, .. }
                        | crate::model::Pin::File { key, .. } => key == &p.key,
                    });
                    if !still_pinned {
                        model.place_running(&p.id, p.before.as_deref());
                    }
                    still_pinned
                });
                if let Some(memory) = self.memory.clone() {
                    memory.update(Some(&s));
                }
                self.apps = Some(s);
                self.apps_unavailable = None;
                self.apply_window_matches();
                self.request_icons();
            }
            HubEvent::Apps(AppsUpdate::Unavailable(why)) => {
                // Said once per reason: the reader retries for as long as it lasts.
                if self.apps_unavailable.as_ref() != Some(&why) {
                    eprintln!("nidara-shell: Applications1 unavailable: {why}");
                    self.apps_unavailable = Some(why);
                }
                self.apps = None;
                self.apply_window_matches();
                self.icons.clear();
                self.large_icons.clear();
                self.own_icons.clear();
                if let Some(memory) = self.memory.clone() {
                    memory.update(None);
                }
                self.pending_unpins.clear();
            }
            HubEvent::Trash(trash) => {
                self.trash = trash;
                self.trash_heard = true;
            }
            HubEvent::Hyalo(HyaloUpdate::Windows {
                epoch,
                run,
                windows,
                workspaces,
            }) => {
                self.hyalo_epoch = epoch;
                self.hyalo_run = run;
                self.windows = windows;
                self.windows_heard = true;
                self.apply_window_matches();
                self.workspaces = Arc::new(workspaces);
                if let Some(s) = &mut self.switcher {
                    let windows = &self.windows;
                    let live = |id| windows.iter().any(|w| w.window.id == id);
                    if s.epoch != epoch || !Arc::make_mut(s).retain(live) {
                        self.switcher = None;
                    }
                }
                // A window of an app that is not pinned brings that app into the dock: its
                // art is fetched now, not at the next unrelated catalogue or settings change.
                self.request_icons();
            }
            HubEvent::Hyalo(HyaloUpdate::Lock(locked)) => {
                if locked != self.locked {
                    self.status.locked.store(locked, Ordering::Release);
                    self.locked = locked;
                    if locked {
                        self.switcher = None;
                        self.indicator = None;
                        // Nothing of the shell stays over the lock screen.
                        self.close_apps();
                        crate::area::dismiss();
                    }
                    self.state_changed();
                }
            }
            HubEvent::Hyalo(HyaloUpdate::Switcher(step)) => return self.switch(step),
            HubEvent::Hyalo(HyaloUpdate::Overview(told, at)) => {
                if self.overview == told {
                    return false;
                }
                if self.overview.is_some() != told.is_some() {
                    self.overview_turned = Some(at);
                }
                self.overview = told;
            }
            HubEvent::Hyalo(HyaloUpdate::Unavailable(why)) => {
                self.switcher = None;
                self.overview = None;
                self.overview_turned = None;
                eprintln!("nidara-shell: Hyalo unavailable: {why}");
                self.windows.clear();
                self.windows_heard = true;
            }
            HubEvent::Prefs(p) => {
                self.prefs = p;
                self.request_icons();
            }
            HubEvent::DockUp {
                id,
                name,
                size,
                scale,
                frames,
                waker,
            } => {
                self.docks.insert(
                    id,
                    DockHandle {
                        name,
                        size,
                        scale,
                        frames,
                        waker,
                    },
                );
                self.status.docks.store(self.docks.len(), Ordering::Release);
                self.request_icons();
            }
            HubEvent::DockChanged {
                id,
                name,
                size,
                scale,
            } => {
                if let Some(d) = self.docks.get_mut(&id) {
                    (d.name, d.size, d.scale) = (name, size, scale);
                }
                self.request_icons();
            }
            HubEvent::BarUp {
                id,
                name,
                frames,
                waker,
            } => {
                self.bars.insert(
                    id,
                    BarHandle {
                        name,
                        frames,
                        waker,
                    },
                );
            }
            HubEvent::BarDown(id) => {
                if let Some(bar) = self.bars.get(&id) {
                    self.notification_panels.remove(&bar.name);
                    if self.nc_output.as_ref() == Some(&bar.name) {
                        self.nc_output = None;
                        self.nc_generation += 1;
                    }
                }
                self.bars.remove(&id);
            }
            HubEvent::Region(r) => self.region = r,
            HubEvent::BarPrefs(prefs) => {
                if self.bar_prefs.launcher != prefs.launcher {
                    self.launcher_generation += 1;
                }
                self.bar_prefs = Arc::new(prefs);
            }
            HubEvent::Widgets(u) => {
                let dark = self.dark_skin();
                self.widgets.apply(u);
                if self.dark_skin() != dark {
                    // Apps' symbolic art is inked for the skin.
                    self.request_icons();
                }
            }
            HubEvent::CcLayout(l) => self.cc_layout = Arc::new(l),
            HubEvent::Tray(items) => self.tray = items,
            HubEvent::DockDown(id) => {
                self.docks.remove(&id);
                self.status.docks.store(self.docks.len(), Ordering::Release);
            }
            HubEvent::Request(Request::ToggleCc { keyboard }) => {
                if self.locked {
                    return false;
                }
                let names: Vec<String> = self.bars.values().map(|b| b.name.clone()).collect();
                let Some(output) = focus_output(&self.windows, &names) else {
                    return false;
                };
                self.cc_toggle = (self.cc_toggle.0 + 1, output.to_string(), keyboard);
            }
            HubEvent::Request(Request::Indicate(change)) => {
                let Some(output) = self.output_in_use().filter(|_| !self.locked) else {
                    return false;
                };
                self.indicator = Some(Arc::new(crate::indicator::Indicator {
                    change,
                    output,
                    at: std::time::Instant::now(),
                }));
            }
            HubEvent::Request(Request::Switch { id, epoch }) => {
                self.switcher = None;
                self.act(Request::Window {
                    verb: "focus-window",
                    id,
                    epoch,
                });
            }
            HubEvent::Request(Request::FocusDock) => {
                let names: Vec<String> = self.docks.values().map(|d| d.name.clone()).collect();
                let Some(output) = focus_output(&self.windows, &names) else {
                    return false;
                };
                self.keyboard = (self.keyboard.0 + 1, output.to_string());
            }
            HubEvent::Request(Request::IconSize(size)) => {
                self.icon_size(size);
                return false;
            }
            HubEvent::IconSizeDone => {
                // The waiting value takes the slot the answer freed.
                if let Some(next) = self.resize.done() {
                    self.send_icon_size(next);
                }
                return false;
            }
            // The bars show whether Apps is open.
            HubEvent::Request(Request::ToggleApps) => self.toggle_apps(),
            HubEvent::Request(Request::TrayActivate { item, at }) => {
                self.tray_activate(item, at);
                return false;
            }
            HubEvent::AppsClosed(n) => {
                if self.launcher.as_ref().is_some_and(|l| l.n == n) {
                    self.launcher = None;
                    self.status.apps.store(false, Ordering::Release);
                    self.state_changed();
                }
            }
            HubEvent::Request(Request::UnpinAt { key, id, before }) => {
                // Commit the shared running order only when Applications1 confirms
                // removal. A refusal/expired preview must not reorder a later unpin.
                self.pending_unpins
                    .retain(|p| p.key != key && p.at.elapsed() < crate::reorder::HOLD);
                self.pending_unpins.push(PendingUnpin {
                    key: key.clone(),
                    id,
                    before,
                    epoch: self.apps.as_ref().map_or(0, |s| s.epoch),
                    at: std::time::Instant::now(),
                });
                self.menu(Command::Unpin { key }, None);
            }
            HubEvent::Request(r) => {
                self.act(r);
                return false;
            }
        }
        true
    }

    fn state_changed(&self) {
        if let Some(conn) = &self.shell1 {
            shell1::changed(
                conn,
                self.locked,
                self.launcher.is_some(),
                self.nc_output.is_some(),
            );
        }
    }

    fn close_apps(&mut self) {
        if let Some(l) = &self.launcher {
            l.close.store(true, Ordering::SeqCst);
            let _ = l.waker.wake();
        }
    }

    /// Apps opens on its own thread and connection, from the catalogue as it is now;
    /// asked again while it is up, it closes.
    fn toggle_apps(&mut self) {
        if self
            .launcher
            .as_ref()
            .is_some_and(|l| !l.close.load(Ordering::SeqCst))
        {
            self.close_apps();
            return;
        }
        if self.locked {
            return;
        }
        let (Some(apps), Some(inbox)) = (&self.apps, &self.inbox) else {
            eprintln!("nidara-shell: Apps not opened: no catalogue yet");
            return;
        };
        let wake = match nk_wayland::wake_channel() {
            Ok(w) => w,
            Err(e) => {
                eprintln!("nidara-shell: Apps not opened: {e}");
                return;
            }
        };
        if self.overview.is_some() {
            // Apps opens over the desktop, not over its overview.
            let _ = std::thread::Builder::new().spawn(crate::hyalo::close_overview);
        }
        self.launchers += 1;
        let n = self.launchers;
        let close = Arc::new(AtomicBool::new(false));
        let (epoch, list) = (apps.epoch, apps.apps.clone());
        let (hub, bus, c, done) = (
            inbox.clone(),
            self.apps_conn.clone(),
            close.clone(),
            inbox.clone(),
        );
        self.launcher = Some(OpenApps {
            n,
            close,
            waker: wake.0.clone(),
        });
        let started = std::thread::Builder::new()
            .name("apps-layer".into())
            .spawn(move || {
                let l = crate::launcher::Launcher::new(hub, epoch, &list, bus, c);
                if let Err(e) = crate::launcher::run(l, wake) {
                    eprintln!("nidara-shell: Apps ended: {e}");
                }
                let _ = done.send(HubEvent::AppsClosed(n));
            });
        if let Err(e) = started {
            eprintln!("nidara-shell: Apps not opened: {e}");
            self.launcher = None;
            return;
        }
        self.status.apps.store(true, Ordering::Release);
        self.state_changed();
    }

    fn can(&self, capability: &str) -> bool {
        self.apps.as_ref().is_some_and(|a| a.can(capability))
    }

    /// The size magnification draws icons up to, when it is bigger than the resting one.
    fn large_logical(&self) -> Option<u32> {
        let p = &self.prefs;
        (p.magnification && p.max_icon_size > p.icon_size).then_some(p.max_icon_size)
    }

    /// Icons at the preferred size and the largest dock scale, and again at the magnified
    /// size: a magnified icon drawn from the resting art came out blurred and pixelated.
    /// Docks scale down from there.
    fn request_icons(&mut self) {
        if self.large_logical().is_none() {
            self.large_icons.clear();
        }
        self.request_icons_at(self.prefs.icon_size, false);
        if let Some(large) = self.large_logical() {
            self.request_icons_at(large, true);
        }
    }

    fn request_icons_at(&mut self, logical: u32, large: bool) {
        if let Some(memory) = self.memory.clone() {
            let Some(apps) = self.apps.as_ref() else {
                return;
            };
            let scale = self.docks.values().map(|d| d.scale).fold(1., f64::max);
            let mut wanted: Vec<_> = apps
                .apps
                .iter()
                .filter(|a| self.shown(&a.id))
                .map(|a| (a.id.clone(), a.generation))
                .collect();
            if apps.can("trash-icon") {
                wanted.extend([(TRASH_EMPTY.into(), 0), (TRASH_FULL.into(), 0)]);
            }
            if apps.can("layout-icon") {
                wanted.extend(apps.pins.iter().filter_map(|p| match p {
                    crate::model::Pin::Folder { key, .. } | crate::model::Pin::File { key, .. } => {
                        Some((key.clone(), 0))
                    }
                    _ => None,
                }));
            }
            let mut view = HashMap::new();
            for (id, generation) in wanted {
                if let Some(key) = memory.app(&id, generation, logical, scale) {
                    memory.request(key.clone());
                    let answer = memory.get(&key);
                    let glyph = inked_fallback(&id, &self.notification_prefs.icon_theme);
                    let kept = if large {
                        &self.large_icons
                    } else {
                        &self.icons
                    };
                    let kept = kept.get(&id).cloned();
                    let lacks = answer
                        .as_ref()
                        .map_or_else(|| memory.unavailable(&key), |a| a.raw.generic);
                    if answer.is_some() || lacks {
                        if !lacks {
                            self.own_icons.insert(id.clone(), None);
                        } else if let Some(since) = self.own_icons.get_mut(&id) {
                            since.get_or_insert_with(std::time::Instant::now);
                            if let Some(art) = kept {
                                view.insert(id, art);
                            }
                            continue;
                        }
                    }
                    let pick = dock_art(
                        answer.as_ref().map(|a| a.raw.generic),
                        memory.unavailable(&key),
                        glyph.is_some(),
                        id == TRASH_EMPTY || id == TRASH_FULL,
                    );
                    let art = match (pick, glyph) {
                        (DockArt::Answer, _) => answer.map(|a| a.raster.clone()),
                        (DockArt::Glyph, Some(glyph)) => {
                            self.inked_glyph(&memory, &id, glyph, logical, scale)
                        }
                        (DockArt::Generic, _) => Some(crate::icon_memory::generic().raster.clone()),
                        _ => None,
                    };
                    // What is drawn stays until what replaces it is ready to be drawn.
                    if let Some(art) = art.or(kept) {
                        view.insert(id, art);
                    }
                }
            }
            if large {
                self.large_icons = view;
            } else {
                self.icons = view;
            }
        }
    }

    /// One of our own entries whose icon the theme lacks, drawn from its glyph
    /// (`inked_fallback`) in the dock's ink for its skin, as the dock's other glyphs. None
    /// while it is being read; the generic art when the theme has no such glyph either.
    fn inked_glyph(
        &self,
        memory: &crate::icon_memory::Memory,
        id: &str,
        (theme, name, extra): Glyph,
        logical: u32,
        scale: f64,
    ) -> Option<Arc<Raster>> {
        let (logical, scale) = crate::apps::icon_request(f64::from(logical), scale);
        let side = (f64::from(logical) * scale).ceil() as u32;
        // Read as drawn (`symbolic: false`): the ink is chosen here, not by the memory.
        let key = memory.named(&theme, name, extra, side, false);
        memory.request(key.clone());
        let Some(asset) = memory.get(&key) else {
            return memory
                .unavailable(&key)
                .then(|| crate::icon_memory::generic().raster.clone());
        };
        let dark = self.dark_skin();
        let mut kept = self.inked.borrow_mut();
        if let Some((k, d, art)) = kept.get(id)
            && *k == key
            && *d == dark
        {
            return Some(art.clone());
        }
        let ink = if dark { 255 } else { 0 };
        let mut icon = asset.raw.clone();
        for px in icon.rgba.as_chunks_mut::<4>().0 {
            px[..3].fill(ink);
        }
        let art = Arc::new(icon.raster()?);
        kept.insert(id.to_string(), (key, dark, art.clone()));
        Some(art)
    }

    /// Whether the dock wears the dark skin: the system's colour scheme
    /// (`org.gnome.desktop.interface color-scheme`). Its frame and its inked art read it here.
    fn dark_skin(&self) -> bool {
        self.widgets.dark
    }

    /// True when an icon has been missing for [`LOST_ICON`]: its app has none now.
    fn lost_icons_give_up(&mut self) -> bool {
        let before = self.own_icons.len();
        self.own_icons
            .retain(|_, since| since.is_none_or(|at| at.elapsed() < LOST_ICON));
        self.own_icons.len() != before
    }

    /// An item whose art is still being read has no slot yet: it enters the dock with its
    /// own icon, never with a stand-in that changes.
    fn has_its_art(&self, item: &Item) -> bool {
        let Some(apps) = self.apps.as_ref().filter(|_| self.memory.is_some()) else {
            return true;
        };
        match &item.kind {
            Kind::App { id, .. } => self.icons.contains_key(id),
            Kind::Folder { .. } | Kind::File { .. } => {
                !apps.can("layout-icon") || self.icons.contains_key(&item.key)
            }
            _ => true,
        }
    }

    /// Whether everything the dock shows at first is known, so that its first picture is
    /// the whole of it: the apps, the open windows and whose they are, the Trash, the icons.
    fn icons_are_ready(&self) -> bool {
        let Some(apps) = &self.apps else {
            return false;
        };
        if !self.windows_heard
            || !self.trash_heard
            || self.identity_wait.values().any(Option::is_some)
        {
            return false;
        }
        let Some(memory) = &self.memory else {
            return true;
        };
        let scale = self.docks.values().map(|d| d.scale).fold(1., f64::max);
        let mut wanted: Vec<_> = apps
            .apps
            .iter()
            .filter(|a| self.shown(&a.id))
            .map(|a| (a.id.as_str(), a.generation))
            .collect();
        if apps.can("layout-icon") {
            wanted.extend(apps.pins.iter().filter_map(|p| match p {
                crate::model::Pin::Folder { key, .. } | crate::model::Pin::File { key, .. } => {
                    Some((key.as_str(), 0))
                }
                _ => None,
            }));
        }
        if apps.can("trash-icon") {
            wanted.push((
                if self.trash.is_some_and(|t| t.full) {
                    TRASH_FULL
                } else {
                    TRASH_EMPTY
                },
                0,
            ));
        }
        // Readiness must describe this published frame, not a later worker completion.
        wanted.into_iter().all(|(id, generation)| {
            self.icons.contains_key(id)
                || memory
                    .app(id, generation, self.prefs.icon_size, scale)
                    .is_some_and(|key| memory.unavailable(&key))
        })
    }
    /// A pinned folder or file, opened by Applications1 (`OpenDirectory`, `OpenFile`) with
    /// the default app for it.
    fn open_place(&self, method: &'static str, uri: String, token: Option<String>) {
        let Some((conn, epoch)) = self.service() else {
            return;
        };
        worker(move || {
            let mut context: HashMap<&str, zbus::zvariant::Value> = HashMap::new();
            if let Some(t) = &token {
                context.insert("ActivationToken", t.as_str().into());
            }
            conn.call_method(
                Some(crate::apps::DEST),
                crate::apps::PATH,
                Some(crate::apps::IFACE),
                method,
                &(epoch, uri.as_str(), context),
            )
            .map(|_| ())
            .map_err(|e| e.to_string())
        });
    }

    fn apply_window_matches(&mut self) {
        let source = self.apps.as_ref().filter(|a| {
            a.matching_available
                && a.hyalo_epoch
                    .split(':')
                    .next()
                    .and_then(|s| s.parse::<u64>().ok())
                    == Some(self.hyalo_run)
        });
        let mut waiting = std::mem::take(&mut self.identity_wait);
        for w in &mut self.windows {
            let answer = source.and_then(|a| a.window_matches.get(&w.window.id));
            // Hyalo announces a window before the service has said whose it is. Until it
            // does, the window is nobody's: showing it would paint an unknown app first.
            if source.is_some() && answer.is_none() {
                let since = waiting
                    .remove(&w.window.id)
                    .unwrap_or_else(|| Some(std::time::Instant::now()));
                self.identity_wait.insert(w.window.id, since);
            }
            w.window.desktop_id = answer.cloned().unwrap_or_default();
        }
    }

    /// The windows the dock shows: every one whose app is known, or known to be unknown.
    fn dock_windows(&self) -> Vec<Window> {
        self.windows
            .iter()
            .filter(|w| !matches!(self.identity_wait.get(&w.window.id), Some(Some(_))))
            .map(|w| w.window.clone())
            .collect()
    }

    /// True when a window's wait has just run out, so the dock must be drawn again.
    fn identity_give_up(&mut self) -> bool {
        let mut any = false;
        for at in self.identity_wait.values_mut() {
            if at.is_some_and(|at| at.elapsed() >= IDENTITY_WAIT) {
                *at = None;
                any = true;
            }
        }
        any
    }

    fn overview_is_on(&self, output: &str) -> bool {
        !self.locked && self.overview.as_ref().is_some_and(|o| o.output == output)
    }

    /// The overview, when it is on `output`, its windows named.
    fn overview_on(&self, output: &str) -> Option<Arc<crate::overview::Open>> {
        let told = self.overview.as_ref()?;
        if !self.overview_is_on(output) {
            return None;
        }
        let apps = self.apps.as_ref().map_or(&[][..], |a| &a.apps);
        let named = told.windows.iter().filter_map(|w| {
            let known = &self.windows.iter().find(|k| k.window.id == w.id)?.window;
            let app = crate::model::resolved_app(apps, known).map(|n| &apps[n]);
            let title = [
                Some(&known.title),
                app.map(|a| &a.name),
                Some(&known.app_id),
            ]
            .into_iter()
            .flatten()
            .find(|t| !t.trim().is_empty())
            .cloned()
            .unwrap_or_default();
            Some(crate::overview::Titled {
                id: w.id,
                title,
                app: app.map(|a| a.id.clone()),
            })
        });
        Some(Arc::new(crate::overview::Open {
            windows: named.collect(),
            told: told.clone(),
        }))
    }

    /// The output with the desktop in use, among those with a bar.
    fn output_in_use(&self) -> Option<String> {
        let names: Vec<String> = self.bars.values().map(|b| b.name.clone()).collect();
        self.workspaces
            .iter()
            .find(|w| w.focused && names.contains(&w.output))
            .map(|w| w.output.as_str())
            .or_else(|| focus_output(&self.windows, &names))
            .map(str::to_owned)
    }

    /// One step of Alt+Tab, as Hyalo says it. True when the bars have something to show.
    fn switch(&mut self, step: SwitchStep) -> bool {
        match step {
            SwitchStep::Cancel => return self.switcher.take().is_some(),
            SwitchStep::Accept => {
                let Some(s) = self.switcher.take() else {
                    return false;
                };
                self.act(Request::Window {
                    verb: "focus-window",
                    id: s.target(),
                    epoch: s.epoch,
                });
                return true;
            }
            _ => {}
        }
        if self.locked {
            return false;
        }
        if self.switcher.is_none() && !matches!(step, SwitchStep::Next | SwitchStep::Previous) {
            let output = self.output_in_use().unwrap_or_default();
            let apps = self.apps.as_ref().map_or(&[][..], |a| &a.apps);
            self.switcher = crate::switcher::Switcher::new(
                apps,
                &self.dock_windows(),
                self.hyalo_epoch,
                output,
            )
            .map(Arc::new);
        }
        let Some(s) = &mut self.switcher else {
            return false;
        };
        Arc::make_mut(s).step(step);
        true
    }

    /// Only the apps the dock shows get their art fetched.
    fn shown(&self, id: &str) -> bool {
        let pinned = self.apps.as_ref().is_some_and(|a| {
            a.pins
                .iter()
                .any(|p| matches!(p, crate::model::Pin::App { id: i, .. } if i == id))
                || (a.default_directory.as_deref() == Some(id))
        });
        pinned || {
            let apps = self
                .apps
                .as_ref()
                .map(|a| a.apps.as_slice())
                .unwrap_or_default();
            self.windows.iter().any(|w| {
                crate::model::resolved_app(apps, &w.window).is_some_and(|n| apps[n].id == id)
            })
        }
    }

    fn publish(&mut self) {
        let (apps, pins, default) = match &self.apps {
            Some(a) => (
                a.apps.as_slice(),
                a.pins.as_slice(),
                a.default_directory.as_deref(),
            ),
            None => (&[][..], &[][..], None),
        };
        let windows = self.dock_windows();
        let mut view = self.model.view(&Inputs {
            apps,
            pins,
            default_directory: default,
            windows: &windows,
            hyalo_epoch: self.hyalo_epoch,
        });
        view.items.retain(|item| self.has_its_art(item));
        view.normalize_sections();
        let (icons, large_icons) = (self.icons.clone(), self.large_icons.clone());
        let names: Vec<String> = self.docks.values().map(|d| d.name.clone()).collect();
        let owners = target_owners(&self.windows, &names);
        let sizes: HashMap<String, (u32, u32)> = self
            .docks
            .values()
            .map(|d| (d.name.clone(), d.size))
            .collect();
        let focused = self
            .windows
            .iter()
            .find(|w| w.window.focused)
            .map(|w| w.window.id);
        let catalogue: Arc<HashMap<String, App>> =
            Arc::new(apps.iter().map(|a| (a.id.clone(), a.clone())).collect());
        let titles: Arc<HashMap<u64, String>> = Arc::new(
            self.windows
                .iter()
                .map(|w| (w.window.id, w.window.title.clone()))
                .collect(),
        );
        for dock in self.docks.values() {
            let fullscreen = self
                .windows
                .iter()
                .any(|w| w.fullscreen && !w.window.minimized && w.output == dock.name);
            let frame = Arc::new(Frame {
                view: view.clone(),
                prefs: self.prefs,
                reserved_top: BAR_RESERVATION,
                icons_ready: self.icons_are_ready(),
                icons: icons.clone(),
                large_icons: large_icons.clone(),
                trash: self.trash,
                focused,
                hyalo_epoch: self.hyalo_epoch,
                can_launch: self.can("launch"),
                catalogue: catalogue.clone(),
                titles: titles.clone(),
                can_edit_layout: self.can("layout-apps"),
                can_autostart: self.can("autostart"),
                can_open_directory: self.can("open-directory"),
                can_open_file: self.can("open-file"),
                can_settings: self.can_settings,
                hidden: self.locked || fullscreen,
                away: self.overview_is_on(&dock.name),
                targets: owners
                    .iter()
                    .filter(|(_, o)| **o == dock.name)
                    .map(|(w, _)| *w)
                    .collect(),
                flying: self
                    .windows
                    .iter()
                    .filter(|w| w.window.minimized && w.moving)
                    .map(|w| w.window.id)
                    .collect(),
                output_sizes: sizes.clone(),
                tokens: self.tokens.clone(),
                dark: self.dark_skin(),
                keyboard: if self.keyboard.1 == dock.name && !self.overview_is_on(&dock.name) {
                    self.keyboard.0
                } else {
                    0
                },
            });
            if dock.frames.send(frame).is_ok() {
                let _ = dock.waker.wake();
            }
        }
        let outputs: Vec<_> = self.bars.values().map(|b| b.name.clone()).collect();
        if let Some(fallback) = focus_output(&self.windows, &outputs) {
            for banner in &mut self.notifications.entries {
                if !outputs.contains(&banner.output) {
                    banner.output = fallback.to_string();
                    banner.hovered = false;
                    banner.deadline = banner
                        .notice
                        .duration(self.notification_prefs.popup_seconds)
                        .map(|d| self.started.elapsed().as_millis() as u64 + d);
                }
            }
        } else {
            self.notifications.clear();
        }
        if self.locked && self.nc_output.take().is_some() {
            self.nc_generation += 1;
        }
        if self
            .status
            .nc
            .swap(self.nc_output.is_some(), Ordering::AcqRel)
            != self.nc_output.is_some()
        {
            self.state_changed();
        }
        self.status.bars.store(self.bars.len(), Ordering::Release);
        *self.status.notifications.lock().unwrap() = serde_json::json!({
            "available":self.notification_owner.is_some(),
            "nc":self.nc_output,"historyCount":if self.locked {0}else{self.history.entries.len()},
            "banners":self.notifications.entries.iter().map(|b| serde_json::json!({"id":b.notice.id,"instance":b.instance,"content":b.content,"output":b.output,"summary":b.notice.summary,"critical":b.notice.critical(),"hovered":b.hovered,"deadline":b.deadline,"error":b.error})).collect::<Vec<_>>()
        }).to_string();
        let media_in_front = self.widgets.media.as_ref().is_some_and(|m| {
            let d = &self.widgets.details;
            let player = d.players.iter().find(|p| p.path == d.selected);
            let track = crate::island::Track {
                entry: player.map_or("", |p| &p.entry),
                player: player.map_or("", |p| &p.name),
                title: &m.title,
                artist: &m.artist,
            };
            crate::island::in_front(apps, self.windows.iter().map(|w| &w.window), track)
        });
        for bar in self.bars.values() {
            let mine = |w: &&HyaloWindow| w.output == bar.name;
            // The app of the window that holds the focus, when it is on this output.
            let app = self
                .windows
                .iter()
                .filter(mine)
                .find(|w| w.window.focused && !w.window.minimized)
                .map(|w| {
                    let entry = crate::model::resolved_app(apps, &w.window);
                    let same = |other: &&HyaloWindow| match entry {
                        Some(_) => crate::model::resolved_app(apps, &other.window) == entry,
                        None => other.window.app_id == w.window.app_id,
                    };
                    let named = entry.map(|i| &apps[i]);
                    crate::menu::AppWindow {
                        id: w.window.id,
                        app: named
                            .map(|a| a.name.clone())
                            .filter(|n| !n.is_empty())
                            .unwrap_or_else(|| w.window.app_id.clone()),
                        settings: named.filter(|a| a.visible).map(|a| a.id.clone()),
                        maximized: w.maximized,
                        floating: w.floating,
                        pinned: w.pinned,
                        workspace: w.workspace,
                        all: self
                            .windows
                            .iter()
                            .filter(same)
                            .map(|w| w.window.id)
                            .collect(),
                    }
                });
            let fullscreen = self
                .windows
                .iter()
                .filter(mine)
                .any(|w| w.fullscreen && !w.window.minimized);
            let frame = Arc::new(crate::bar::BarFrame {
                app,
                history: if self.locked {
                    Arc::default()
                } else {
                    self.history.entries.clone()
                },
                nc_open: self.nc_output.as_ref() == Some(&bar.name),
                cc_toggle: if self.cc_toggle.1 == bar.name {
                    self.cc_toggle.0
                } else {
                    0
                },
                cc_keyboard: self.cc_toggle.2,
                switcher: self
                    .switcher
                    .as_ref()
                    .filter(|s| s.output == bar.name)
                    .cloned(),
                indicator: self
                    .indicator
                    .as_ref()
                    .filter(|i| i.output == bar.name)
                    .cloned(),
                overview: self.overview_on(&bar.name),
                overview_turned: self.overview_turned,
                nc_active: self.nc_output.is_some(),
                nc_generation: self.nc_generation,
                nc_error: self.nc_error.clone(),
                banners: Arc::new(
                    self.notifications
                        .entries
                        .iter()
                        .filter(|b| b.output == bar.name)
                        .cloned()
                        .collect(),
                ),
                notification_theme: self.notification_prefs.icon_theme.clone(),
                catalogue: catalogue.clone(),
                dock_prefs: self.prefs,
                dock_slots: crate::dock::slots(&view),
                locked: self.locked,
                output_size: sizes.get(&bar.name).copied().unwrap_or_default(),
                workspaces: self.workspaces.clone(),
                tokens: self.tokens.clone(),
                reduce_transparency: self.prefs.reduce_transparency,
                // Zoomed out, a fullscreen window is one more: the bar shows its desktops.
                hidden: self.locked || fullscreen && !self.overview_is_on(&bar.name),
                can_settings: self.can_settings,
                region: self.region.clone(),
                prefs: self.bar_prefs.clone(),
                launcher_generation: self.launcher_generation,
                status: self.widgets.clone(),
                media_in_front,
                cc_layout: self.cc_layout.clone(),
                tray: self.tray.clone(),
            });
            if bar.frames.send(frame).is_ok() {
                let _ = bar.waker.wake();
            }
        }
    }

    fn tray_activate(&self, item: crate::tray::TrayItem, at: (i32, i32)) {
        let windows: Vec<(u64, i32)> = self
            .windows
            .iter()
            .filter_map(|w| Some((w.window.id, w.pid?)))
            .collect();
        let raise = item
            .pid
            .and_then(|pid| crate::tray::window_for(pid, &windows, crate::tray::parent_of));
        match raise {
            Some(id) => self.act(Request::Window {
                verb: "focus-window",
                id,
                epoch: self.hyalo_epoch,
            }),
            None => {
                let Some(conn) = self.apps_conn.clone() else {
                    return;
                };
                worker(move || crate::tray::point(&conn, "Activate", &item, at));
            }
        }
    }

    fn act(&self, request: Request) {
        match request {
            Request::NotificationHover { .. }
            | Request::NotificationPanel { .. }
            | Request::NotificationAction { .. }
            | Request::NotificationError { .. }
            | Request::NotificationBulk { .. }
            | Request::ToggleNc { .. }
            | Request::ToggleCc { .. }
            | Request::Indicate(_)
            | Request::Switch { .. }
            | Request::CloseNc => {}
            Request::Window { verb, id, epoch } => {
                // A window from an older connection, or gone since: never act on its number.
                if epoch != self.hyalo_epoch || !self.windows.iter().any(|w| w.window.id == id) {
                    eprintln!(
                        "nidara-shell: {verb} {id:x} not sent: the window is gone or from an older Hyalo"
                    );
                    return;
                }
                worker(move || crate::hyalo::act(verb, id));
            }
            Request::Targets {
                output,
                targets,
                pictured,
            } => {
                // By window id as a string: a JSON key is one (nidara-hyalo-ipc `MinimizeTargets`).
                let targets = targets
                    .into_iter()
                    .map(|(id, r)| (id.to_string(), r))
                    .collect();
                let asked = nidara_hyalo_ipc::Request::MinimizeTargets {
                    output: output.clone(),
                    namespace: crate::dock::NAMESPACE.into(),
                    targets,
                    pictured: pictured.iter().map(u64::to_string).collect(),
                };
                crate::hyalo::send_newest(format!("dock {output}"), asked);
            }
            Request::Launch {
                id,
                generation,
                token,
            } if self.can("launch") => {
                let Some((conn, epoch)) = self.service() else {
                    return;
                };
                worker(move || launch(&conn, epoch, &id, generation, "activate", None, &[], token));
            }
            Request::Menu { command, token } => self.menu(command, token),
            Request::OpenFolder { uri, token } if self.can("open-directory") => {
                self.open_place("OpenDirectory", uri, token)
            }
            Request::OpenFile { uri, token } if self.can("open-file") => {
                self.open_place("OpenFile", uri, token)
            }
            Request::OpenTrash { token } if self.can("launch") => {
                let Some((conn, epoch)) = self.service() else {
                    return;
                };
                let Some(apps) = &self.apps else { return };
                let Some(handler) = apps.default_directory.clone() else {
                    eprintln!("nidara-shell: no default directory handler to open the Trash");
                    return;
                };
                let generation = apps
                    .apps
                    .iter()
                    .find(|a| a.id == handler)
                    .map_or(0, |a| a.generation);
                worker(move || {
                    launch(
                        &conn,
                        epoch,
                        &handler,
                        generation,
                        "open",
                        None,
                        &["trash:///"],
                        token,
                    )
                });
            }
            other => eprintln!("nidara-shell: {other:?} is not available yet (no launch service)"),
        }
    }

    fn service(&self) -> Option<(zbus::blocking::Connection, u64)> {
        Some((self.apps_conn.clone()?, self.apps.as_ref()?.epoch))
    }

    /// A menu row's command. Window verbs go through the same epoch and liveness check
    /// as a click; everything else names its target by id and generation, which the
    /// service checks again.
    fn menu(&self, command: Command, token: Option<String>) {
        let epoch = self.hyalo_epoch;
        let window = |verb, id| Request::Window { verb, id, epoch };
        match command {
            Command::None => {}
            Command::Window { verb, id } => self.act(window(verb, id)),
            Command::CloseAll(ids) => {
                for id in ids {
                    self.act(window("close-window", id));
                }
            }
            Command::OpenFolder(uri) => self.act(Request::OpenFolder { uri, token }),
            Command::OpenFile(uri) => self.act(Request::OpenFile { uri, token }),
            Command::OpenTrash => self.act(Request::OpenTrash { token }),
            Command::Launch {
                id,
                generation,
                mode,
            } if self.can("launch") => {
                let Some((conn, epoch)) = self.service() else {
                    return;
                };
                worker(move || {
                    let (mode, action) = match &mode {
                        Launch::Activate => ("activate", None),
                        Launch::NewWindow => ("new-window", None),
                        Launch::Action(a) => ("action", Some(a.as_str())),
                    };
                    launch(&conn, epoch, &id, generation, mode, action, &[], token)
                });
            }
            Command::Pin { id } => {
                self.edit_layout(&[("Operation", "insert-app"), ("DesktopId", &id)])
            }
            Command::PinPlaces { places, before } => self.pin_places(places, before),
            Command::OpenWith {
                id,
                generation,
                uris,
            } if self.can("launch") => {
                let Some((conn, epoch)) = self.service() else {
                    return;
                };
                worker(move || {
                    let uris: Vec<&str> = uris.iter().map(String::as_str).collect();
                    launch(&conn, epoch, &id, generation, "open", None, &uris, token)
                });
            }
            Command::PinAt { id, before } => {
                let mut edit = vec![("Operation", "insert-app"), ("DesktopId", id.as_str())];
                if let Some(before) = before.as_deref() {
                    edit.push(("BeforeKey", before));
                }
                self.edit_layout(&edit)
            }
            Command::Unpin { key } => self.edit_layout(&[("Operation", "remove"), ("Key", &key)]),
            Command::Move { key, before } => {
                let mut edit = vec![("Operation", "move"), ("Key", key.as_str())];
                if let Some(before) = before.as_deref() {
                    edit.push(("BeforeKey", before));
                }
                self.edit_layout(&edit)
            }
            Command::Autostart {
                id,
                generation,
                enabled,
            } if self.can("autostart") => {
                let Some((conn, epoch)) = self.service() else {
                    return;
                };
                worker(move || {
                    conn.call_method(
                        Some(crate::apps::DEST),
                        crate::apps::PATH,
                        Some(crate::apps::IFACE),
                        "SetAutostart",
                        &(epoch, id.as_str(), generation, enabled),
                    )
                    .map(|_| ())
                    .map_err(|e| e.to_string())
                });
            }
            Command::EmptyTrash => worker(|| {
                crate::trash::empty().inspect_err(|why| {
                    let label = "settings.dock.dockitem.empty-trash";
                    crate::notice::failed("nd-user-trash-symbolic", label, why);
                })
            }),
            Command::Pref { key, value } => {
                let Some(conn) = self.apps_conn.clone() else {
                    return;
                };
                worker(move || crate::prefs::apply(&conn, key, &value));
            }
            Command::DockSettings => self.open_settings(&["page", "dock"], token),
            Command::AppSettings(id) => self.open_settings(&["app", &id], token),
            // The bar opens the list of desktops itself.
            Command::Desktops => {}
            Command::MoveTo { id, desktop } => {
                if self.windows.iter().any(|w| w.window.id == id) {
                    worker(move || {
                        crate::hyalo::run(format!("move-to-workspace-silent {desktop} {id}"))
                    });
                }
            }
            Command::System {
                action,
                confirmed: false,
            } if action.asks() => {
                let status = self.status.clone();
                worker(move || {
                    let generation = status.lock_generation.load(Ordering::Acquire);
                    let result = crate::session_alert::open(
                        status.clone(),
                        crate::session_alert::Kind::Power(action),
                        token,
                    )
                    .map_err(|error| error.to_string())?;
                    if result.recv_blocking().unwrap_or(false)
                        && status.alert_unlocked.load(Ordering::Acquire)
                        && status.lock_generation.load(Ordering::Acquire) == generation
                    {
                        run_session_command(action)?;
                    }
                    Ok(())
                });
            }
            Command::System {
                action,
                confirmed: true,
            } if !action.asks() => self.system(action, token),
            other => eprintln!("nidara-shell: {other:?} is not available now"),
        }
    }

    /// A system-menu action, as the TS bar runs it: Settings over its bus name, the rest
    /// the session's own commands.
    fn system(&self, action: crate::menu::System, token: Option<String>) {
        use crate::menu::System;
        match action {
            System::About => {
                let shown = self
                    .windows
                    .iter()
                    .find(|w| w.window.app_id == "nidara-about")
                    .map(|w| w.window.id);
                worker(move || {
                    // The watcher may still know a window that Escape just destroyed.
                    // If the focus request loses that race, the singleton can start again.
                    if let Some(id) = shown
                        && crate::hyalo::act("focus-window", id).is_ok()
                    {
                        return Ok(());
                    }
                    let mut command = std::process::Command::new("nidara-about");
                    command.env_remove("XDG_ACTIVATION_TOKEN");
                    if let Some(token) = token {
                        command.env("XDG_ACTIVATION_TOKEN", token);
                    }
                    let status = command.status().map_err(|e| format!("nidara-about: {e}"))?;
                    status
                        .success()
                        .then_some(())
                        .ok_or_else(|| format!("nidara-about: {status}"))
                });
            }
            System::Settings => self.open_settings(&[], token),
            _ => worker(move || run_session_command(action)),
        }
    }

    fn open_settings(&self, ask: &[&str], token: Option<String>) {
        let Some(conn) = self.apps_conn.clone() else {
            return;
        };
        let mut args: Vec<String> = ask.iter().map(|a| (*a).to_owned()).collect();
        worker(move || {
            if let Some(t) = token {
                args.extend(["--xdg-activation-token".into(), t]);
            }
            conn.call_method(
                Some("org.nidara.Settings"),
                "/org/nidara/Settings",
                Some("org.nidara.Settings"),
                "Request",
                &(args,),
            )
            .map(|_| ())
            .map_err(|e| format!("Settings: {e}"))
        });
    }

    /// One EditLayout against the revision this hub last read: a concurrent edit is a
    /// Conflict the service reports, never a silent overwrite.
    /// Dropped folders and files, one EditLayout after another: each is checked against
    /// the revision the one before it made, so sent together all but the first would be
    /// refused as stale.
    fn pin_places(&self, places: Vec<(String, bool)>, before: Option<String>) {
        let (Some((conn, epoch)), Some(apps)) = (self.service(), self.apps.as_ref()) else {
            return;
        };
        if !apps.can("layout-folders") {
            return;
        }
        let mut revision = apps.layout_revision;
        worker(move || {
            for (uri, folder) in places {
                let op = if folder {
                    "insert-folder"
                } else {
                    "insert-file"
                };
                let mut edit: HashMap<&str, zbus::zvariant::Value> = HashMap::new();
                edit.insert("Operation", op.into());
                edit.insert("Uri", uri.as_str().into());
                if let Some(before) = before.as_deref() {
                    edit.insert("BeforeKey", before.into());
                }
                let reply = conn
                    .call_method(
                        Some(crate::apps::DEST),
                        crate::apps::PATH,
                        Some(crate::apps::IFACE),
                        "EditLayout",
                        &(epoch, revision, edit),
                    )
                    .map_err(|e| format!("EditLayout: {e}"))?;
                let (next, _): (u64, Vec<HashMap<String, zbus::zvariant::OwnedValue>>) = reply
                    .body()
                    .deserialize()
                    .map_err(|e| format!("EditLayout reply: {e}"))?;
                revision = next;
            }
            Ok(())
        });
    }

    fn edit_layout(&self, edit: &[(&str, &str)]) {
        let (Some((conn, epoch)), Some(apps)) = (self.service(), self.apps.as_ref()) else {
            return;
        };
        if !apps.can("layout-apps") {
            return;
        }
        let revision = apps.layout_revision;
        let edit: HashMap<String, zbus::zvariant::OwnedValue> = edit
            .iter()
            .filter_map(|(k, v)| {
                zbus::zvariant::OwnedValue::try_from(zbus::zvariant::Value::from(*v))
                    .ok()
                    .map(|v| (k.to_string(), v))
            })
            .collect();
        worker(move || {
            conn.call_method(
                Some(crate::apps::DEST),
                crate::apps::PATH,
                Some(crate::apps::IFACE),
                "EditLayout",
                &(epoch, revision, edit),
            )
            .map(|_| ())
            .map_err(|e| format!("EditLayout: {e}"))
        });
    }
}

#[allow(clippy::too_many_arguments)]
fn launch(
    conn: &zbus::blocking::Connection,
    epoch: u64,
    id: &str,
    generation: u64,
    mode: &str,
    action: Option<&str>,
    uris: &[&str],
    token: Option<String>,
) -> Result<(), String> {
    use zbus::zvariant::Value as V;
    let mut request: HashMap<&str, V> = HashMap::new();
    request.insert("Mode", mode.into());
    if let Some(a) = action {
        request.insert("Action", a.into());
    }
    if !uris.is_empty() {
        request.insert("Uris", uris.to_vec().into());
    }
    if let Some(t) = &token {
        request.insert("ActivationToken", t.as_str().into());
    }
    conn.call_method(
        Some(crate::apps::DEST),
        crate::apps::PATH,
        Some(crate::apps::IFACE),
        "Launch",
        &(epoch, id, generation, request),
    )
    .map(|_| ())
    .map_err(|e| e.to_string())
}

fn run_session_command(action: crate::menu::System) -> Result<(), String> {
    let argv = action.command().ok_or("unknown session command")?;
    eprintln!("nidara-shell: system menu: {action:?}");
    let ran = std::process::Command::new(argv[0])
        .args(&argv[1..])
        .status();
    // Ended by a signal, the session it was closing took it along: there is nobody to tell.
    if !matches!(&ran, Ok(status) if status.success() || status.code().is_none()) {
        let icon = format!("{}-symbolic", action.icon());
        crate::notice::failed(&icon, action.label(), "");
    }
    ran.map_err(|e| format!("{}: {e}", argv[0]))?
        .success()
        .then_some(())
        .ok_or_else(|| format!("{} failed", argv[0]))
}

fn worker(f: impl FnOnce() -> Result<(), String> + Send + 'static) {
    let _ = std::thread::Builder::new()
        .name("dock-request".into())
        .spawn(move || {
            if let Err(e) = f() {
                eprintln!("nidara-shell: request failed: {e}");
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;
    fn hw(id: u64, output: &str, minimized: bool) -> HyaloWindow {
        HyaloWindow {
            window: Window {
                id,
                minimized,
                ..Default::default()
            },
            output: output.into(),
            fullscreen: false,
            pid: None,
            moving: false,
            ..Default::default()
        }
    }
    fn icon_memory() -> (
        Arc<crate::icon_memory::Memory>,
        std::sync::mpsc::Receiver<crate::icon_memory::Key>,
    ) {
        let (tx, rx) = std::sync::mpsc::channel();
        let memory = crate::icon_memory::Memory::new(move |key| {
            let _ = tx.send(key.clone());
            let crate::icon_memory::Key::App { logical, scale, .. } = key else {
                panic!("app key");
            };
            let side = (*logical as f64 * f64::from_bits(*scale)) as u32;
            Ok(crate::apps::Icon {
                width: side,
                height: side,
                rgba: vec![255; (side * side * 4) as usize],
                generic: false,
            })
        });
        (memory, rx)
    }
    #[test]
    fn our_entries_take_their_glyph_where_they_have_no_icon_of_their_own() {
        use super::{DockArt::*, dock_art};
        // An icon of its own is drawn, ours or not.
        assert_eq!(dock_art(Some(false), false, true, false), Answer);
        assert_eq!(dock_art(Some(false), false, false, false), Answer);
        // The theme's generic answer: our entries draw their glyph, other apps the generic.
        assert_eq!(dock_art(Some(true), false, true, false), Glyph);
        assert_eq!(dock_art(Some(true), false, false, false), Answer);
        // Still being read: nothing yet.
        assert_eq!(dock_art(None, false, true, false), Nothing);
        assert_eq!(dock_art(None, false, false, false), Nothing);
        // No answer at all: the glyph, the shell's generic, or the Trash's own symbol.
        assert_eq!(dock_art(None, true, true, false), Glyph);
        assert_eq!(dock_art(None, true, false, false), Generic);
        assert_eq!(dock_art(None, true, false, true), Nothing);
        // Apps and About are ours; an ordinary app is not.
        assert!(super::inked_fallback(crate::launcher::DESKTOP_ID, "Papirus").is_some());
        assert!(super::inked_fallback(super::ABOUT_ID, "Papirus").is_some());
        assert!(super::inked_fallback("firefox.desktop", "Papirus").is_none());
    }
    #[test]
    fn a_window_waits_for_its_answer_before_the_dock_shows_it() {
        let mut hub = Hub::new(
            Prefs::default(),
            None,
            None,
            Arc::new(Status::default()),
            None,
        );
        hub.handle(HubEvent::Apps(AppsUpdate::State(AppsState {
            epoch: 1,
            revision: 1,
            hyalo_epoch: "77:connection".into(),
            matching_available: true,
            ..Default::default()
        })));
        let windows = |ids: &[u64]| HyaloUpdate::Windows {
            epoch: 1,
            run: 77,
            windows: ids.iter().map(|id| hw(*id, "DP-1", false)).collect(),
            workspaces: vec![],
        };
        hub.handle(HubEvent::Hyalo(windows(&[6, 7])));
        assert!(hub.dock_windows().is_empty(), "no answer yet: nobody's");
        // The answer arrives: one is an app, the other is known to be unknown.
        let mut answered = hub.apps.clone().unwrap();
        answered.window_matches.insert(6, "a.desktop".into());
        answered.window_matches.insert(7, String::new());
        hub.handle(HubEvent::Apps(AppsUpdate::State(answered)));
        assert_eq!(hub.dock_windows().len(), 2);
        // A service that never answers does not hide a window for ever.
        hub.handle(HubEvent::Hyalo(windows(&[6, 7, 8])));
        assert_eq!(hub.dock_windows().len(), 2);
        assert!(!hub.identity_give_up(), "not yet");
        *hub.identity_wait.get_mut(&8).unwrap() = Some(std::time::Instant::now() - IDENTITY_WAIT);
        assert!(hub.identity_give_up());
        assert_eq!(hub.dock_windows().len(), 3);
        assert!(!hub.identity_give_up(), "said once");
        // Without the service there is nothing to wait for.
        hub.handle(HubEvent::Apps(AppsUpdate::Unavailable("gone".into())));
        hub.handle(HubEvent::Hyalo(windows(&[6, 7, 8, 9])));
        assert_eq!(hub.dock_windows().len(), 4);
    }
    #[test]
    fn the_overview_goes_to_its_outputs_bar_with_the_windows_named() {
        let status = Arc::new(Status::default());
        let mut hub = Hub::new(Prefs::default(), None, None, status, None);
        hub.handle(HubEvent::Hyalo(HyaloUpdate::Windows {
            epoch: 1,
            run: 77,
            windows: vec![hw(6, "DP-1", false)],
            workspaces: vec![],
        }));
        let at = [0.; 4];
        let told = nidara_hyalo_ipc::Overview {
            output: "DP-1".into(),
            windows: [6, 9]
                .map(|id| nidara_hyalo_ipc::OverviewWindow { id, at })
                .to_vec(),
            ..Default::default()
        };
        let update = |o| HubEvent::Hyalo(HyaloUpdate::Overview(o, std::time::Instant::now()));
        assert!(hub.handle(update(Some(told.clone()))));
        assert!(!hub.handle(update(Some(told))), "nothing new");
        let open = hub.overview_on("DP-1").unwrap();
        assert_eq!(
            open.windows.len(),
            1,
            "one Hyalo knows and the shell not yet"
        );
        assert!(hub.overview_on("DP-2").is_none());
        hub.handle(HubEvent::Hyalo(HyaloUpdate::Lock(true)));
        assert!(hub.overview_on("DP-1").is_none(), "nothing over the lock");
        assert!(hub.handle(update(None)));
    }
    #[test]
    fn a_switch_lasts_from_its_first_step_to_the_keys_let_go() {
        let status = Arc::new(Status::default());
        let mut hub = Hub::new(Prefs::default(), None, None, status, None);
        let step = |s| HubEvent::Hyalo(HyaloUpdate::Switcher(s));
        assert!(!hub.handle(step(SwitchStep::NextApp)), "nothing to choose");
        let windows = |ids: &[u64]| {
            HubEvent::Hyalo(HyaloUpdate::Windows {
                epoch: 1,
                run: 77,
                windows: ids.iter().map(|id| hw(*id, "DP-1", false)).collect(),
                workspaces: vec![],
            })
        };
        hub.handle(windows(&[6, 7]));
        assert!(
            !hub.handle(step(SwitchStep::Next)),
            "an arrow begins nothing"
        );
        assert!(hub.handle(step(SwitchStep::NextApp)) && hub.switcher.is_some());
        assert!(hub.handle(step(SwitchStep::Cancel)) && hub.switcher.is_none());
        assert!(!hub.handle(step(SwitchStep::Accept)), "it was left already");
        hub.handle(step(SwitchStep::NextApp));
        hub.handle(windows(&[]));
        assert!(hub.switcher.is_none(), "its windows went");
        hub.handle(windows(&[6, 7]));
        hub.handle(step(SwitchStep::NextWindow));
        hub.handle(HubEvent::Hyalo(HyaloUpdate::Lock(true)));
        assert!(hub.switcher.is_none() && !hub.handle(step(SwitchStep::NextApp)));
    }
    /// What the service answers for an icon, changed by a test as an update goes on.
    #[derive(Clone, Copy, PartialEq)]
    enum Answer {
        Own,
        Generic,
        NotYet,
    }
    /// A hub whose dock has `a.desktop` pinned, and the answer its icon gets.
    fn hub_with_a_pin() -> (Hub, Arc<std::sync::Mutex<Answer>>) {
        let answer = Arc::new(std::sync::Mutex::new(Answer::NotYet));
        let said = answer.clone();
        let mut hub = Hub::new(
            Prefs::default(),
            None,
            None,
            Arc::new(Status::default()),
            None,
        );
        hub.memory = Some(crate::icon_memory::Memory::new(move |_| {
            let said = *said.lock().unwrap();
            if said == Answer::NotYet {
                return Err(crate::icon_memory::FetchError::Busy);
            }
            Ok(crate::apps::Icon {
                width: 8,
                height: 8,
                rgba: vec![255; 8 * 8 * 4],
                generic: said == Answer::Generic,
            })
        }));
        hub.handle(HubEvent::Apps(AppsUpdate::State(pinned(1))));
        (hub, answer)
    }
    fn pinned(icon_revision: u64) -> AppsState {
        AppsState {
            epoch: 1,
            revision: icon_revision,
            icon_revision,
            apps: vec![App {
                id: "a.desktop".into(),
                generation: 1,
                ..Default::default()
            }],
            pins: vec![crate::model::Pin::App {
                key: "app:a.desktop".into(),
                id: "a.desktop".into(),
            }],
            ..Default::default()
        }
    }
    /// Lets the icon workers answer, as their wake does in the running shell.
    fn until(hub: &mut Hub, what: &str, done: impl Fn(&Hub) -> bool) {
        let end = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while !done(hub) {
            assert!(std::time::Instant::now() < end, "{what}");
            std::thread::sleep(std::time::Duration::from_millis(5));
            hub.handle(HubEvent::IconsChanged);
        }
    }
    #[test]
    fn the_docks_first_picture_waits_for_all_of_it() {
        let (mut hub, answer) = hub_with_a_pin();
        *answer.lock().unwrap() = Answer::Own;
        until(&mut hub, "its icon", |h| h.icons.contains_key("a.desktop"));
        assert!(
            !hub.icons_are_ready(),
            "the windows and the Trash are missing"
        );
        hub.handle(HubEvent::Hyalo(HyaloUpdate::Windows {
            epoch: 1,
            run: 77,
            windows: vec![],
            workspaces: vec![],
        }));
        assert!(!hub.icons_are_ready(), "the Trash is missing");
        hub.handle(HubEvent::Trash(None));
        assert!(hub.icons_are_ready());
    }
    #[test]
    fn an_update_never_takes_an_icon_off_the_dock() {
        let (mut hub, answer) = hub_with_a_pin();
        *answer.lock().unwrap() = Answer::Own;
        until(&mut hub, "its icon", |h| h.icons.contains_key("a.desktop"));
        let first = hub.icons["a.desktop"].clone();
        // Every icon is asked for again, and the answers take their time.
        *answer.lock().unwrap() = Answer::NotYet;
        hub.handle(HubEvent::Apps(AppsUpdate::State(pinned(2))));
        assert!(Arc::ptr_eq(&hub.icons["a.desktop"], &first));
        // Its file is away for a moment: still its own icon.
        *answer.lock().unwrap() = Answer::Generic;
        until(&mut hub, "an answer", |h| {
            h.own_icons.get("a.desktop").is_some_and(Option::is_some)
        });
        assert!(Arc::ptr_eq(&hub.icons["a.desktop"], &first));
        assert!(!hub.lost_icons_give_up(), "not yet");
        // The file is back.
        *answer.lock().unwrap() = Answer::Own;
        hub.handle(HubEvent::Apps(AppsUpdate::State(pinned(3))));
        assert!(Arc::ptr_eq(&hub.icons["a.desktop"], &first));
        until(&mut hub, "the new icon", |h| {
            !Arc::ptr_eq(&h.icons["a.desktop"], &first)
        });
        assert_eq!(hub.own_icons["a.desktop"], None);
        // An app that really lost its icon takes the generic one in the end.
        let last = hub.icons["a.desktop"].clone();
        *answer.lock().unwrap() = Answer::Generic;
        hub.handle(HubEvent::Apps(AppsUpdate::State(pinned(4))));
        until(&mut hub, "an answer", |h| {
            h.own_icons.get("a.desktop").is_some_and(Option::is_some)
        });
        hub.own_icons.insert(
            "a.desktop".into(),
            Some(std::time::Instant::now() - super::LOST_ICON),
        );
        assert!(hub.lost_icons_give_up());
        hub.request_icons();
        assert!(!Arc::ptr_eq(&hub.icons["a.desktop"], &last));
    }
    #[test]
    fn an_app_enters_the_dock_with_its_icon() {
        let (mut hub, answer) = hub_with_a_pin();
        let item = crate::model::Item {
            key: "app:a.desktop".into(),
            kind: crate::model::Kind::App {
                id: "a.desktop".into(),
                generation: 1,
                launchable: true,
                pinned: true,
            },
            label: String::new(),
            windows: vec![],
            minimized: vec![],
            signal: Default::default(),
        };
        assert!(!hub.has_its_art(&item), "still being read");
        *answer.lock().unwrap() = Answer::Generic;
        until(&mut hub, "an answer", |h| h.icons.contains_key("a.desktop"));
        assert!(hub.has_its_art(&item), "no icon of its own is an answer");
    }
    #[test]
    fn a_new_window_of_an_unpinned_app_fetches_its_icon() {
        let (memory, requested) = icon_memory();
        let mut hub = Hub::new(
            Prefs::default(),
            None,
            None,
            Arc::new(Status::default()),
            None,
        );
        hub.memory = Some(memory);
        let terminal = App {
            id: "org.gnome.Terminal.desktop".into(),
            generation: 1,
            name: "Terminal".into(),
            launchable: true,
            ..Default::default()
        };
        hub.handle(HubEvent::Apps(AppsUpdate::State(AppsState {
            epoch: 1,
            revision: 1,
            apps: vec![terminal],
            icon_revision: 1,
            ..Default::default()
        })));
        assert!(requested.try_recv().is_err(), "not shown yet: no art");
        let mut w = hw(6, "DP-1", false);
        w.window.app_id = "org.gnome.Terminal".into();
        hub.handle(HubEvent::Hyalo(HyaloUpdate::Windows {
            epoch: 1,
            run: 77,
            windows: vec![w],
            workspaces: vec![],
        }));
        assert!(
            requested.try_recv().is_err(),
            "names alone cannot fetch app art"
        );
        let mut matching = hub.apps.clone().unwrap();
        matching.hyalo_epoch = "77:connection".into();
        matching.matching_available = true;
        matching
            .window_matches
            .insert(6, "org.gnome.Terminal.desktop".into());
        hub.handle(HubEvent::Apps(AppsUpdate::State(matching)));
        let key = requested
            .recv_timeout(std::time::Duration::from_secs(2))
            .expect("newly shown app fetched");
        assert!(
            matches!(key,crate::icon_memory::Key::App{id,..} if id=="org.gnome.Terminal.desktop")
        );
    }
    #[test]
    fn a_magnifying_dock_can_draw_both_sizes_from_the_common_memory() {
        for magnification in [true, false] {
            let (memory, _requested) = icon_memory();
            let prefs = Prefs {
                icon_size: 64,
                max_icon_size: 128,
                magnification,
                ..Default::default()
            };
            let mut hub = Hub::new(prefs, None, None, Arc::new(Status::default()), None);
            hub.memory = Some(memory.clone());
            hub.handle(HubEvent::Apps(AppsUpdate::State(AppsState {
                epoch: 1,
                apps: vec![App {
                    id: "kitty.desktop".into(),
                    generation: 1,
                    launchable: true,
                    ..Default::default()
                }],
                pins: vec![crate::model::Pin::App {
                    id: "kitty.desktop".into(),
                    key: "app:kitty.desktop".into(),
                }],
                icon_revision: 1,
                ..Default::default()
            })));
            let small = memory.app("kitty.desktop", 1, 64, 1.).unwrap();
            let large = memory.app("kitty.desktop", 1, 128, 1.).unwrap();
            let keys = if magnification {
                vec![small, large]
            } else {
                vec![small]
            };
            let end = std::time::Instant::now() + std::time::Duration::from_secs(2);
            while !memory.readiness(&keys).complete() {
                assert!(std::time::Instant::now() < end);
                std::thread::yield_now();
            }
            hub.handle(HubEvent::IconsChanged);
            assert!(hub.icons["kitty.desktop"].size().0 >= 64);
            if magnification {
                assert!(hub.large_icons["kitty.desktop"].size().0 >= 128);
            } else {
                assert!(hub.large_icons.is_empty());
            }
        }
    }
    #[test]
    fn keyboard_focus_goes_to_the_focused_windows_dock() {
        let mut windows = [hw(1, "DP-1", false), hw(2, "HDMI-A-1", false)];
        let outputs = ["HDMI-A-1".to_string(), "DP-1".to_string()];
        assert_eq!(
            focus_output(&windows, &outputs),
            Some("DP-1"),
            "none focused: first by name"
        );
        windows[1].window.focused = true;
        assert_eq!(focus_output(&windows, &outputs), Some("HDMI-A-1"));
        assert_eq!(focus_output(&windows, &[]), None);
    }
    #[test]
    fn one_dock_publishes_each_minimized_window() {
        let windows = [
            hw(1, "DP-1", true),
            hw(2, "HDMI-A-1", true),
            hw(3, "gone", true),
            hw(4, "DP-1", false),
        ];
        let outputs = ["HDMI-A-1".to_string(), "DP-1".to_string()];
        let owners = target_owners(&windows, &outputs);
        assert_eq!(owners.get(&1), Some(&"DP-1"));
        assert_eq!(owners.get(&2), Some(&"HDMI-A-1"));
        // Its output went away: the first remaining one, whatever order docks came up in.
        assert_eq!(owners.get(&3), Some(&"DP-1"));
        assert_eq!(owners.get(&4), None);
        assert!(target_owners(&windows, &[]).is_empty());
    }
    #[test]
    fn a_running_drop_order_waits_for_removal_and_does_not_survive_expiry() {
        for expired in [false, true] {
            let mut hub = Hub::new(
                Prefs::default(),
                None,
                None,
                Arc::new(Status::default()),
                None,
            );
            let apps = vec!["a.desktop", "b.desktop", "c.desktop"]
                .into_iter()
                .map(|id| App {
                    id: id.into(),
                    ..Default::default()
                })
                .collect::<Vec<_>>();
            let windows = vec![
                Window {
                    id: 1,
                    app_id: "a".into(),
                    desktop_id: "a.desktop".into(),
                    ..Default::default()
                },
                Window {
                    id: 2,
                    app_id: "b".into(),
                    desktop_id: "b.desktop".into(),
                    ..Default::default()
                },
                Window {
                    id: 3,
                    app_id: "c".into(),
                    desktop_id: "c.desktop".into(),
                    ..Default::default()
                },
            ];
            let pin = crate::model::Pin::App {
                key: "app:a.desktop".into(),
                id: "a.desktop".into(),
            };
            let mut state = AppsState {
                epoch: 7,
                apps: apps.clone(),
                pins: vec![pin.clone()],
                ..Default::default()
            };
            hub.apps = Some(state.clone());
            hub.model.view(&Inputs {
                apps: &apps,
                pins: &[pin],
                windows: &windows,
                ..Default::default()
            });
            hub.handle(HubEvent::Request(Request::UnpinAt {
                key: "app:a.desktop".into(),
                id: "a.desktop".into(),
                before: Some("app:c.desktop".into()),
            }));
            let order = |model: &mut Model| {
                model
                    .view(&Inputs {
                        apps: &apps,
                        windows: &windows,
                        ..Default::default()
                    })
                    .items
                    .into_iter()
                    .filter(|i| crate::reorder::is_running(&i.kind))
                    .map(|i| i.key)
                    .collect::<Vec<_>>()
            };
            assert_eq!(
                order(&mut hub.model),
                ["app:a.desktop", "app:b.desktop", "app:c.desktop"]
            );
            if expired {
                hub.pending_unpins[0].at -= crate::reorder::HOLD;
            }
            state.pins.clear();
            hub.handle(HubEvent::Apps(AppsUpdate::State(state)));
            assert!(hub.pending_unpins.is_empty());
            assert_eq!(
                order(&mut hub.model),
                if expired {
                    ["app:a.desktop", "app:b.desktop", "app:c.desktop"]
                } else {
                    ["app:b.desktop", "app:a.desktop", "app:c.desktop"]
                }
            );
        }
    }
}
