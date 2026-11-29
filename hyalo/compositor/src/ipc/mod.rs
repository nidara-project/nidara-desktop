//! IPC: a Unix socket speaking one JSON object per line, both ways.
//!
//! The socket is `$XDG_RUNTIME_DIR/nidara-hyalo.<WAYLAND_DISPLAY>.sock`, and every child of
//! Hyalo finds it in `$HYALO_SOCKET`. A client sends a `Request`, gets one `Reply` back; the
//! `event_stream` request turns the connection into a stream of `Event`s instead, one per
//! line, for as long as the client keeps it open.
//!
//! This is what the shell talks to instead of `hyprctl`, and `nidara-hyalo msg` is the same
//! thing for scripts. Runtime changes go through here, never by rewriting a file.

pub mod client;
pub mod observe;
pub mod server;

use serde::{Deserialize, Serialize};

use crate::{
    config::OutputConfig,
    outputs::OutputInfo,
    wm::{Fullscreen, WindowId, WorkspaceMode},
};

#[derive(Debug, Clone, Serialize)]
pub struct WindowInfo {
    pub id: WindowId,
    pub app_id: String,
    pub title: String,
    /// What it was called when it was first shown.
    pub initial_app_id: String,
    pub initial_title: String,
    pub pid: Option<i32>,
    /// Steam identity read once when the window was created.
    pub steam_app: Option<u32>,
    /// An X11 window, through Xwayland (xwayland.rs).
    pub xwayland: bool,
    /// The window it is a dialog of.
    pub parent: Option<WindowId>,
    pub workspace: i32,
    pub output: String,
    pub floating: bool,
    pub fullscreen: Fullscreen,
    pub pinned: bool,
    pub pseudo: bool,
    pub focused: bool,
    /// Whether it is on screen now (its workspace is shown, and it is not minimized).
    pub visible: bool,
    /// Hidden by a minimize (wm/minimize.rs): its own, or the window's it is a dialog of.
    pub minimized: bool,
    /// The order it was minimized in, most recent highest; 0 when it was not minimized itself
    /// (shown, or hidden with the window it is a dialog of). The dock restores the highest.
    pub minimized_order: u64,
    /// Its place in a dock (`minimize_targets`), global logical px: where it shrinks to and
    /// grows back from. None when no dock gave it one.
    pub minimize_target: Option<[f64; 4]>,
    /// Where its whole box (title bar included) is drawn NOW while it shrinks into the dock or
    /// grows back, global logical px; none when it is not moving (wm/minimize.rs).
    pub drawn: Option<[f64; 4]>,
    /// Higher = focused more recently; 0 = never focused.
    pub focus_order: u64,
    /// It asks for the user's attention: an activation it asked for was refused (it did not
    /// come from what the user did), or an X11 urgency hint. Cleared when it gets the focus
    /// (observe.rs, #959 H1).
    pub demands_attention: bool,
    /// The window's own box (no border), global logical pixels.
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
    /// How it is drawn: rounded corners, the blur behind it (render/window.rs).
    pub look: crate::render::window::Look,
    /// The height of Hyalo's title bar on top of the box above (render/title_bar.rs), logical
    /// px; 0 when it has none. The window's whole box starts that much higher.
    pub title_bar: i32,
    /// Where Hyalo draws its controls (protocols/window_controls.rs): x, y, width, height,
    /// global logical px; none when the app reserved no room for them and has no title bar.
    pub controls: Option<[f64; 4]>,
    /// What the glass under those controls shows now of its answer and its washes (#889).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub controls_answers: Option<AnswersInfo>,
    /// Material committed on this toplevel's root surface (toolkit phase 0).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub glass: Option<WindowGlassInfo>,
    /// The background it declared (`set_window_background`) as Hyalo draws it: its colour and
    /// the windows' opacity (toolkit/PHASE1.md D6).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub background: Option<WindowBackgroundInfo>,
    /// Its `nidara-layers-v1` layers, in the surface tree's order (protocols/layers.rs `infos`).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub layers: Vec<WindowLayerInfo>,
}

/// A layer as it is shown now: its box relative to the window's root surface, logical px, with
/// the scale it is shown at already applied; and the glass declared on its own surface.
#[derive(Debug, Clone, Serialize)]
pub struct WindowLayerInfo {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    pub scale: f64,
    pub opacity: f64,
    /// Shapes of its own `nidara_material_v1` that have a blur; 0 when it declared none.
    pub glass_shapes: usize,
    /// What its material shows now of its answer to the backdrop and its washes (#889).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub answers: Option<AnswersInfo>,
}

/// A material's answer to its backdrop and its washes as they show now (protocols/material.rs
/// `Presenting`): a check waits until every one is `settled` instead of sleeping.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct AnswersInfo {
    /// Moves with every state of the material Hyalo takes in, changed or not: a client's commit
    /// applied (a layer's lands with its parent's), or for the window controls a hover, a press
    /// or a material Hyalo drew differently. A check reads it, acts, and waits for it to move
    /// before it reads `settled` — settled alone can still describe the state before (#889).
    pub revision: u64,
    pub shapes: Vec<ShapeAnswerInfo>,
    pub washes: Vec<WashInfo>,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct ShapeAnswerInfo {
    /// The shape's index in its material.
    pub shape: usize,
    /// Whether its backdrop has been measured yet (until then r and c are 0).
    pub measured: bool,
    pub r: f64,
    pub c: f64,
    /// Whether it has reached its last measurement's answer.
    pub settled: bool,
    /// Its shadow's opacity is multiplied by this.
    pub shadow_gain: f64,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct WashInfo {
    pub id: u32,
    /// The state as it shows now (protocols/material.rs `tone_of`): the toned glass colour c
    /// becomes mix(c, lift + (gain - lift) * c, strength). A wash laid over: lift = gain = its
    /// colour, strength its opacity.
    pub strength: f64,
    pub lift: [f64; 3],
    pub gain: [f64; 3],
    pub settled: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct WindowBackgroundInfo {
    pub color: [f64; 3],
    /// The level it shows at: the app's own, or the user's.
    pub level: crate::config::BackgroundLevel,
    /// Whether the app asked for that level (`set_window_background_level`).
    pub own_level: bool,
    pub opacity: f64,
}

#[derive(Debug, Clone, Serialize)]
pub struct WindowGlassInfo {
    pub shapes: usize,
    pub compositor_paints: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct LayerInfo {
    pub output: String,
    /// background, bottom, top or overlay.
    pub layer: &'static str,
    pub namespace: String,
    /// Global logical pixels.
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
    /// The glass this layer declared (nidara-material-v1), if any.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub glass: Option<GlassInfo>,
    /// Where its content is drawn (`set_drawn_region`, #761): surface-local logical
    /// `[x, y, w, h]` rectangles. Absent: the whole surface.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub drawn: Option<Vec<[i32; 4]>>,
}

/// What a surface asked of its glass: how many shapes, and whether the compositor paints the
/// glass itself (true) or only blurs behind the client's own paint (false).
#[derive(Debug, Clone, Serialize)]
pub struct GlassInfo {
    pub shapes: usize,
    pub compositor_paints: bool,
    /// Each shape's edge displacement, logical px (`set_lensing`): empty when blur only.
    pub refraction: Vec<f64>,
    /// Each shape's shadow (`set_shadow`), [opacity, deviation] at its size: empty when none.
    pub shadows: Vec<[f64; 2]>,
    /// The veils under the glass (add_veil_region): one per region holding a shape.
    pub scrims: Vec<ScrimInfo>,
    /// How many of its shapes carry a tone (`set_tone`).
    pub toned: usize,
    /// Each shape's blur: where the compositor paints the glass, "mix S/M/F" — the weights of the
    /// glass's soft, middle and full blurs by the shape's size (render/glass_gl.rs `BlurMix`);
    /// else "size:passes" (logical px), its own (`set_shape_blur`) or the surface's.
    pub blurs: Vec<String>,
    /// Its fusion groups (`set_fusion`): how many shapes each one joins, in group order.
    pub fusion: Vec<usize>,
}

/// One veil under the glass: what it lies under, and its strength.
#[derive(Debug, Clone, Serialize)]
pub struct ScrimInfo {
    /// "veil" (add_veil_region): the only kind since the measured shadow went (2026-10-11).
    pub kind: &'static str,
    pub shapes: usize,
    pub strength: f64,
}

#[derive(Debug, Clone, Serialize)]
pub struct WorkspaceInfo {
    pub id: i32,
    pub name: String,
    pub output: String,
    pub special: bool,
    pub mode: WorkspaceMode,
    pub windows: usize,
    /// Shown on its output (a special one: shown over it).
    pub active: bool,
    /// On the output the user is on.
    pub focused: bool,
    pub last_window: Option<WindowId>,
}

/// One monitor's wallpaper in a `wallpaper` request: a field left out is the one for every
/// output.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct MonitorWallpaper {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fit: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "request", rename_all = "snake_case")]
pub enum Request {
    Version,
    PowerInfo,
    PowerWake,
    PowerLock,
    Outputs,
    /// Fields left out keep their current value.
    SetOutput {
        name: String,
        #[serde(default)]
        enabled: Option<bool>,
        #[serde(default)]
        mode: Option<String>,
        #[serde(default)]
        scale: Option<f64>,
        #[serde(default)]
        transform: Option<String>,
        #[serde(default)]
        position: Option<(i32, i32)>,
        #[serde(default)]
        vrr: Option<crate::config::Vrr>,
    },
    /// DPMS. No name = every output.
    OutputPower {
        #[serde(default)]
        name: Option<String>,
        on: bool,
    },
    /// A PNG of one output (no name = the first) at `path`.
    Screenshot {
        path: String,
        #[serde(default)]
        output: Option<String>,
    },
    /// Every window the window manager knows, shown or not.
    Windows,
    Workspaces,
    /// The layer surfaces (the shell's bar, dock, panels), per output and level, bottom first.
    Layers,
    /// Where the pointer is, global logical pixels.
    CursorPosition,
    /// What each output's frames cost over the last second (render/stats.rs, #766).
    Stats,
    /// When window `id`'s tree brought new content, the last 10 s (wm/mod.rs `frames`).
    Frames { id: crate::wm::WindowId },
    /// The debug overlay: each glass's capture region, re-captures, damage (render/stats.rs).
    DebugOverlay { on: bool },
    /// Whether the session is locked, and the outputs a lock surface covers (lock.rs).
    Lock,
    /// Seconds since the last input, whether something holds idle off, the steps (idle.rs).
    Idle,
    /// X11 apps: Xwayland's display, whether its window manager is up, the scale it draws at
    /// (xwayland.rs).
    Xwayland,
    /// The wallpaper, from now on (render/wallpaper.rs). Not saved: the user's choice is
    /// Config1's, which sends this. `path` is the picture for every output (absolute; empty for
    /// the shipped one), `fit` how it fits (`fill`, `fit`, `center`, `color`), `color` the colour
    /// around it or alone (`#rrggbb`), and `monitors`, with a wallpaper per monitor, each
    /// monitor's own by Display1 identity, a field it leaves out being the one for every output.
    /// `transition` is Config1's name for how it replaces the one shown.
    Wallpaper {
        #[serde(default)]
        path: String,
        #[serde(default)]
        transition: Option<String>,
        #[serde(default)]
        fit: Option<String>,
        #[serde(default)]
        color: Option<String>,
        #[serde(default)]
        monitors: Option<std::collections::BTreeMap<String, MonitorWallpaper>>,
    },
    /// Night light: the screens warmed to `temperature` kelvin, or neutral with none.
    NightLight {
        #[serde(default)]
        temperature: Option<u32>,
    },
    /// Where a dock shows each minimized window, for the window to shrink into it and grow back
    /// out of it (wm/minimize.rs): rectangles `[x, y, width, height]`, logical px, in the dock's
    /// layer surface — the one named `namespace` on `output` — by window id. Replaces what that
    /// output was told before.
    MinimizeTargets {
        output: String,
        namespace: String,
        /// By window id, as a string: JSON keys are strings, and a tagged request is read
        /// through serde's buffered content, which will not turn `"12"` into a number.
        targets: std::collections::BTreeMap<String, [f64; 4]>,
    },
    /// A window-manager command, written as in a binding: `workspace 3`, `focus-window 12`
    /// (wm/actions.rs).
    Do { command: String },
    ReloadConfig,
    /// The configuration in force: the three layers merged.
    Config,
    /// The keyboard's layouts, the xkb groups of the keymap in force (`XkbLayout "es,us"` is
    /// two), and the one in use; with `set`, layout `set` becomes the one in use. Never saved:
    /// a new keymap (the keyboard's configuration changed) starts again from its first. The
    /// login screen's keyboard menu (#1195 L4) changes what its field types with it, from the
    /// system's layout every time.
    KeyboardLayout {
        #[serde(default)]
        set: Option<u32>,
    },
    /// Settings' choices, persisted and applied: a JSON merge patch (a `null` removes a key)
    /// in the configuration's own shape — `{"input": {"keyboard": {"layout": "es"}}}` — that
    /// Hyalo writes into the settings layer, `hyalo-settings.toml`, and reloads once
    /// (config::apply_settings). Answers whether anything changed.
    Settings { patch: serde_json::Value },
    Quit,
    /// The connection becomes a stream of `Event`s. With `snapshot`, the first one is a
    /// `snapshot` of the whole state as of its serial (ipc/observe.rs).
    EventStream {
        #[serde(default)]
        snapshot: bool,
    },
    /// What becomes of the launch that carries this activation token: answered with a launch
    /// number, then a `launch_outcome` event for it (ipc/observe.rs). The token is never sent
    /// back, logged or broadcast.
    ObserveLaunch { token: String },
}

// Replies and events are only written by Hyalo; the CLI prints them as they come.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Reply {
    Ok(Response),
    Error(String),
    /// Structured denial; the connection remains usable after a refused operation.
    #[serde(untagged)]
    AccessDenied { error: String, code: &'static str },
}

#[derive(Debug, Clone, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Response {
    Handled,
    PowerInfo { power: serde_json::Value },
    Version { version: String },
    Outputs { outputs: Vec<OutputInfo> },
    Windows { windows: Vec<WindowInfo> },
    Workspaces { workspaces: Vec<WorkspaceInfo> },
    Layers { layers: Vec<LayerInfo> },
    CursorPosition { x: f64, y: f64 },
    Stats { stats: crate::render::stats::Stats },
    /// CLOCK_MONOTONIC milliseconds, oldest first — Python's `time.monotonic() * 1000`.
    Frames { id: crate::wm::WindowId, times_ms: Vec<f64> },
    Lock { locked: bool, guard: bool, surfaces: Vec<String> },
    Idle { idle_secs: u64, inhibited: bool, config: crate::config::IdleConfig },
    Xwayland { display: Option<String>, ready: bool, scale: f64, overrides: usize },
    Config { config: Box<crate::config::Config> },
    /// Each layout by its xkb name ("Spanish", "English (US)"), and the index of the one in use.
    KeyboardLayout { layouts: Vec<String>, active: u32 },
    Settings { changed: bool },
    /// `already`: what became of it, when its token had been used before it was asked about;
    /// otherwise a `launch_outcome` event says so later.
    LaunchObserved { launch: u64, already: Option<observe::Outcome> },
}

#[derive(Debug, Clone, Serialize)]
#[serde(tag = "event", rename_all = "snake_case")]
pub enum Event {
    OutputsChanged { outputs: Vec<OutputInfo> },
    /// A window opened, closed, moved to another workspace, or changed state or app id. Not
    /// sent for a title alone (`WindowTitleChanged`): a terminal's spinner renames its window
    /// many times a second, and a list consumer repaints on this one.
    WindowsChanged { windows: Vec<WindowInfo> },
    WorkspacesChanged { workspaces: Vec<WorkspaceInfo> },
    /// The keyboard went to another window, or to none.
    FocusChanged { id: Option<WindowId> },
    WindowTitleChanged { id: WindowId, title: String },
    ConfigReloaded,
    PowerStateChanged,
    IdleInhibitorsChanged,
    ConfigError { message: String },
    /// The session was locked (the lock client was told so) or unlocked.
    LockChanged { locked: bool },
    /// The whole state at once, as of this event's serial: only to the subscriber that asked
    /// for it (`event_stream` with `snapshot`), and first on its stream.
    Snapshot {
        windows: Vec<WindowInfo>,
        workspaces: Vec<WorkspaceInfo>,
        focus: Option<WindowId>,
        locked: bool,
        idle: bool,
        /// CLOCK_MONOTONIC µs of the last input; meaningful while `idle`.
        idle_since_us: u64,
        session_active: bool,
        sleeping: bool,
    },
    /// The keyboard went to another window, or to none, at this event's time: one per change,
    /// in order with the other boundaries (observe.rs `set_focused`). `focus_changed` is the
    /// same, coalesced to once per round after the window list.
    FocusTransition { id: Option<WindowId>, app_id: Option<String> },
    /// A window began or stopped demanding attention (`WindowInfo::demands_attention`).
    AttentionChanged { id: WindowId, demands: bool },
    /// The session went idle for usage (observe.rs USAGE_IDLE without input, nothing holding
    /// idle off) or came back. `since_us`: the last input's CLOCK_MONOTONIC µs.
    IdleChanged { idle: bool, since_us: u64 },
    /// This seat lost the screens to another VT, or got them back.
    SessionActiveChanged { active: bool },
    /// logind announced sleep (`sleeping`), or the computer came back from it.
    SleepChanged { sleeping: bool },
    /// What became of a launch asked about with `observe_launch`.
    LaunchOutcome {
        launch: u64,
        #[serde(flatten)]
        outcome: observe::Outcome,
    },
}

pub fn socket_path(wayland_display: &str) -> std::path::PathBuf {
    let runtime = std::env::var_os("XDG_RUNTIME_DIR").unwrap_or_else(|| "/tmp".into());
    std::path::PathBuf::from(runtime).join(format!("nidara-hyalo.{wayland_display}.sock"))
}

/// A `SetOutput` request merged onto an output's current configuration.
pub fn merged_output_config(base: &OutputConfig, req: &Request) -> OutputConfig {
    let mut c = base.clone();
    if let Request::SetOutput { enabled, mode, scale, transform, position, vrr, .. } = req {
        if let Some(v) = enabled {
            c.enabled = Some(*v);
        }
        if let Some(v) = mode {
            c.mode = v.clone();
        }
        if let Some(v) = scale {
            c.scale = Some(*v);
        }
        if let Some(v) = transform {
            c.transform = Some(v.clone());
        }
        if let Some(v) = position {
            c.position = Some(*v);
        }
        if let Some(v) = vrr {
            c.vrr = Some(*v);
        }
    }
    c
}
