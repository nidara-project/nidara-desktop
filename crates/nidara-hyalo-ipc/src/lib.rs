//! Hyalo's IPC, in one place (#1071): what goes over its socket, where the socket is, and one
//! client of it.
//!
//! The socket speaks one JSON object per line, both ways. A client sends a [`Request`] and gets
//! one [`Reply`] back; [`Request::EventStream`] turns the connection into a stream of
//! [`Stamped`] events instead, for as long as the client keeps it open.
//!
//! Hyalo writes these types and every client reads them, so a field renamed or retyped here
//! fails to compile everywhere at once instead of reading as nothing in one client and as an
//! error in another. Hyalo re-exports them at the paths it always used.
//!
//! **Reading is tolerant where that is safe, and never invents an identity.**
//! - A field the reader does not know is ignored, so an older client keeps working against a
//!   newer Hyalo within one session.
//! - A field missing from what Hyalo sent reads as its default, except what names a thing (a
//!   window's or workspace's `id`, an output's `name`, a workspace's `mode`): without it the
//!   item cannot be read.
//! - In a reply, a list item that cannot be read is left out and the rest of the list is kept,
//!   as the clients always did. In an event the list is read whole or not at all: the
//!   applications observer (H1) must never build a model missing a window.
//! - An event of a kind the reader does not know is [`Event::Unknown`]: it still takes its
//!   serial, and it changes nothing.
//!
//! Two answers stay free-form JSON, [`Response::Config`] and [`Response::Stats`]: the first is
//! the configuration file's own shape, the second the renderer's counters. The wire is the same
//! either way.

use serde::{Deserialize, Deserializer, Serialize, de::DeserializeOwned};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::PathBuf,
};

pub mod client;
// Built for the tests too, so the Hyalo workspace checks it without the feature.
#[cfg(test)]
mod tests;
#[cfg(any(feature = "tokio", test))]
pub mod tokio_client;

/// A window's id: unique within one run of Hyalo (its epoch), never reused in it.
pub type WindowId = u64;

/// How much of the screen a window takes, over its tiled or floating box. (Named for the
/// question the shell asks — "is it fullscreen?" — hence a variant of the same name.)
#[allow(clippy::enum_variant_names)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Fullscreen {
    #[default]
    None,
    /// The usable area, inside the gaps: bar and dock stay.
    Maximized,
    /// The whole output, over the bar.
    Fullscreen,
}

/// How long the overview takes to open or close, in milliseconds.
pub const OVERVIEW_MS: u64 = 350;
/// How the bar's capsule grows into the overview's strip, a cubic Bézier over that time, the same
/// one backwards when it closes. Hyalo moves the miniatures and the shell the glass under them.
/// It sets off gently: a fast start is over before the eye sees a capsule growing.
pub const OVERVIEW_STRIP_CURVE: [f64; 4] = [0.37, 0., 0.63, 1.];

/// The overview open on an output: what the shell needs to draw each window's title and icon
/// and the strip of desktops. Logical px, from the output's top left corner.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Overview {
    pub output: String,
    /// The output's desktops, in order, and the one it is on.
    #[serde(default)]
    pub desktops: Vec<OverviewDesktop>,
    #[serde(default)]
    pub desktop: i32,
    /// That desktop whole, reduced: where it comes to rest, `[x, y, width, height]`.
    #[serde(default)]
    pub card: [f64; 4],
    /// The windows of that desktop, where they come to rest: `[x, y, width, height]`. Not the
    /// one being carried.
    #[serde(default)]
    pub windows: Vec<OverviewWindow>,
    /// The window the pointer or the keys are on.
    #[serde(default)]
    pub selected: Option<WindowId>,
    /// The desktop a carried window would be dropped on.
    #[serde(default)]
    pub over: Option<i32>,
    /// The zoom and the row of desktops are at rest: the windows are, or are about to be, where
    /// `windows` says.
    #[serde(default)]
    pub settled: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct OverviewDesktop {
    pub id: i32,
    /// How it places its windows, one nothing has opened yet included.
    pub mode: WorkspaceMode,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct OverviewWindow {
    pub id: WindowId,
    pub at: [f64; 4],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WorkspaceMode {
    Floating,
    Tiling,
}

impl WorkspaceMode {
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "floating" => Some(Self::Floating),
            "tiling" => Some(Self::Tiling),
            _ => None,
        }
    }

    /// The name `parse` reads, as the wire writes it.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Floating => "floating",
            Self::Tiling => "tiling",
        }
    }
}

/// What one window looks like: whether it is rounded and blurred behind, and why not.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Look {
    pub rounded: bool,
    pub backdrop: bool,
    /// Translucent without a declared background, it blurs at the user's level (a rule).
    pub follow_level: bool,
}

/// How a window's background shows (`[windows.background]`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum BackgroundLevel {
    #[default]
    Opaque,
    Tinted,
    Translucent,
}

/// Variable refresh: off, on, or only while a game is fullscreen on the output (niri's
/// on-demand VRR, Hyprland's `misc:vrr = 3`). A bool as before, so the layers already written
/// keep their meaning, or `"games"`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Vrr {
    #[default]
    Off,
    On,
    Games,
}

impl Serialize for Vrr {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        match self {
            Vrr::Off => s.serialize_bool(false),
            Vrr::On => s.serialize_bool(true),
            Vrr::Games => s.serialize_str("games"),
        }
    }
}

impl<'de> Deserialize<'de> for Vrr {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum V {
            B(bool),
            S(String),
        }
        match V::deserialize(d)? {
            V::B(b) => Ok(if b { Vrr::On } else { Vrr::Off }),
            V::S(s) if s == "games" => Ok(Vrr::Games),
            V::S(s) => Err(serde::de::Error::custom(format!(
                "vrr is false, true or \"games\", not {s:?}"
            ))),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ModeInfo {
    pub width: i32,
    pub height: i32,
    /// mHz.
    pub refresh: i32,
    pub preferred: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct OutputInfo {
    pub name: String,
    #[serde(default)]
    pub make: String,
    #[serde(default)]
    pub model: String,
    #[serde(default)]
    pub serial: String,
    /// Millimetres.
    #[serde(default)]
    pub physical_size: (i32, i32),
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub powered: bool,
    #[serde(default)]
    pub modes: Vec<ModeInfo>,
    #[serde(default)]
    pub current_mode: Option<ModeInfo>,
    #[serde(default)]
    pub scale: f64,
    #[serde(default)]
    pub transform: String,
    /// Logical pixels.
    #[serde(default)]
    pub position: Option<(i32, i32)>,
    #[serde(default)]
    pub logical_size: Option<(i32, i32)>,
    #[serde(default)]
    pub vrr_supported: bool,
    /// On now — with `vrr = "games"`, only while a game is fullscreen here.
    #[serde(default)]
    pub vrr_enabled: bool,
    /// What the configuration asks: `false`, `true` or `"games"`.
    #[serde(default)]
    pub vrr: Vrr,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WindowInfo {
    pub id: WindowId,
    #[serde(default)]
    pub app_id: String,
    #[serde(default)]
    pub title: String,
    /// What it was called when it was first shown.
    #[serde(default)]
    pub initial_app_id: String,
    #[serde(default)]
    pub initial_title: String,
    #[serde(default)]
    pub pid: Option<i32>,
    /// Steam identity read once when the window was created.
    #[serde(default)]
    pub steam_app: Option<u32>,
    /// An X11 window, through Xwayland (xwayland.rs).
    #[serde(default)]
    pub xwayland: bool,
    /// The window it is a dialog of.
    #[serde(default)]
    pub parent: Option<WindowId>,
    #[serde(default)]
    pub workspace: i32,
    #[serde(default)]
    pub output: String,
    #[serde(default)]
    pub floating: bool,
    #[serde(default)]
    pub fullscreen: Fullscreen,
    #[serde(default)]
    pub pinned: bool,
    #[serde(default)]
    pub pseudo: bool,
    #[serde(default)]
    pub focused: bool,
    /// Whether it is on screen now (its workspace is shown, and it is not minimized).
    #[serde(default)]
    pub visible: bool,
    /// Hidden by a minimize (wm/minimize.rs): its own, or the window's it is a dialog of.
    #[serde(default)]
    pub minimized: bool,
    /// The order it was minimized in, most recent highest; 0 when it was not minimized itself
    /// (shown, or hidden with the window it is a dialog of). The dock restores the highest.
    #[serde(default)]
    pub minimized_order: u64,
    /// Its place in a dock (`minimize_targets`), global logical px: where it shrinks to and
    /// grows back from. None when no dock gave it one.
    #[serde(default)]
    pub minimize_target: Option<[f64; 4]>,
    /// Where its whole box (title bar included) is drawn NOW while it shrinks into the dock or
    /// grows back, global logical px; none when it is not moving (wm/minimize.rs).
    #[serde(default)]
    pub drawn: Option<[f64; 4]>,
    /// Higher = focused more recently; 0 = never focused.
    #[serde(default)]
    pub focus_order: u64,
    /// It asks for the user's attention: an activation it asked for was refused (it did not
    /// come from what the user did), or an X11 urgency hint. Cleared when it gets the focus
    /// (observe.rs, #959 H1).
    #[serde(default)]
    pub demands_attention: bool,
    /// The window's own box (no border), global logical pixels.
    #[serde(default)]
    pub x: i32,
    #[serde(default)]
    pub y: i32,
    #[serde(default)]
    pub width: i32,
    #[serde(default)]
    pub height: i32,
    /// How it is drawn: rounded corners, the blur behind it (render/window.rs).
    #[serde(default)]
    pub look: Look,
    /// The height of Hyalo's title bar on top of the box above (render/title_bar.rs), logical
    /// px; 0 when it has none. The window's whole box starts that much higher.
    #[serde(default)]
    pub title_bar: i32,
    /// Where Hyalo draws its controls (protocols/window_controls.rs): x, y, width, height,
    /// global logical px; none when the app reserved no room for them and has no title bar.
    #[serde(default)]
    pub controls: Option<[f64; 4]>,
    /// What the glass under those controls shows now of its answer and its washes (#889).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub controls_answers: Option<AnswersInfo>,
    /// Material committed on this toplevel's root surface (toolkit phase 0).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub glass: Option<WindowGlassInfo>,
    /// The background it declared (`set_window_background`) as Hyalo draws it: its colour and
    /// the windows' opacity (toolkit/PHASE1.md D6).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub background: Option<WindowBackgroundInfo>,
    /// Its `nidara-layers-v1` layers, in the surface tree's order (protocols/layers.rs `infos`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub layers: Vec<WindowLayerInfo>,
}

/// A layer as it is shown now: its box relative to the window's root surface, logical px, with
/// the scale it is shown at already applied; and the glass declared on its own surface.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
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
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct AnswersInfo {
    /// Moves with every state of the material Hyalo takes in, changed or not: a client's commit
    /// applied (a layer's lands with its parent's), or for the window controls a hover, a press
    /// or a material Hyalo drew differently. A check reads it, acts, and waits for it to move
    /// before it reads `settled` — settled alone can still describe the state before (#889).
    pub revision: u64,
    pub shapes: Vec<ShapeAnswerInfo>,
    pub washes: Vec<WashInfo>,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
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

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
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

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct WindowBackgroundInfo {
    pub color: [f64; 3],
    /// The level it shows at: the app's own, or the user's.
    pub level: BackgroundLevel,
    /// Whether the app asked for that level (`set_window_background_level`).
    pub own_level: bool,
    pub opacity: f64,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct WindowGlassInfo {
    pub shapes: usize,
    pub compositor_paints: bool,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct LayerInfo {
    pub output: String,
    /// background, bottom, top or overlay.
    pub layer: String,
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
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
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
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ScrimInfo {
    /// "veil" (add_veil_region): the only kind since the measured shadow went (2026-10-11).
    pub kind: String,
    pub shapes: usize,
    pub strength: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WorkspaceInfo {
    pub id: i32,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub output: String,
    #[serde(default)]
    pub special: bool,
    pub mode: WorkspaceMode,
    #[serde(default)]
    pub windows: usize,
    /// Shown on its output (a special one: shown over it).
    #[serde(default)]
    pub active: bool,
    /// On the output the user is on.
    #[serde(default)]
    pub focused: bool,
    #[serde(default)]
    pub last_window: Option<WindowId>,
}

/// The idle steps in force, in seconds, 0 = never (Hyalo's `[idle]`, idle.rs). A step this
/// Hyalo does not report is `None`: never a made-up delay.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct IdleInfo {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub screen_off: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lock: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub suspend: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub suspend_battery: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub suspend_ac: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dim_before_off: Option<u32>,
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

/// What became of a launch asked about with `observe_launch` (ipc/observe.rs).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "outcome", rename_all = "snake_case")]
pub enum Outcome {
    /// A window that had not been shown yet came with the token. `honoured`: the token came
    /// from what the user did (a click on the dock), not from a background request.
    Window { window: WindowId, honoured: bool },
    /// A window already shown asked to come to the front with it, and did.
    Activated { window: WindowId },
    /// A window already shown asked with it and was refused: it was not from the user, or it
    /// came too late. That window now demands attention instead of taking the focus.
    Refused { window: WindowId },
    /// Nobody used it within LAUNCH_TIMEOUT.
    Expired,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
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
        vrr: Option<Vrr>,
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
    Frames {
        id: WindowId,
    },
    /// The debug overlay: each glass's capture region, re-captures, damage (render/stats.rs).
    DebugOverlay {
        on: bool,
    },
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
        #[serde(default, skip_serializing_if = "Option::is_none")]
        monitors: Option<BTreeMap<String, MonitorWallpaper>>,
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
        targets: BTreeMap<String, [f64; 4]>,
        /// The ones whose picture the dock has on the screen: a window that has gone in stays
        /// drawn on its place until its dock says so.
        #[serde(default)]
        pictured: BTreeSet<String>,
    },
    /// Where a bar shows the overview's desktops (wm/overview.rs): Hyalo draws each one's
    /// miniature there while the overview is open. Rectangles `[x, y, width, height]`, logical
    /// px, in the bar's layer surface — the one named `namespace` on `output`. Replaces what
    /// that output was told before.
    OverviewStrip {
        output: String,
        namespace: String,
        /// The strip whole, open: the desktops are laid out under it.
        panel: [f64; 4],
        /// The room it wants under the reduced desktop, for what it draws there.
        #[serde(default)]
        under: f64,
        /// The miniatures' corner radius.
        corner: f64,
        /// By desktop, as a string (`MinimizeTargets`): where its miniature comes from — its
        /// dot in the bar — and where it goes.
        slots: BTreeMap<String, [[f64; 4]; 2]>,
    },
    /// A window-manager command, written as in a binding: `workspace 3`, `focus-window 12`
    /// (wm/actions.rs).
    Do {
        command: String,
    },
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
    Settings {
        patch: serde_json::Value,
    },
    Quit,
    /// The connection becomes a stream of events. With `snapshot`, the first one is a
    /// `snapshot` of the whole state as of its serial (ipc/observe.rs).
    EventStream {
        #[serde(default)]
        snapshot: bool,
    },
    /// What becomes of the launch that carries this activation token: answered with a launch
    /// number, then a `launch_outcome` event for it (ipc/observe.rs). The token is never sent
    /// back, logged or broadcast.
    ObserveLaunch {
        token: String,
    },
}

/// Hyalo's answer to one request: `{"ok": …}`, `{"error": "…"}`, or a refusal with its
/// `code` beside the error (`{"error": "…", "code": "AccessDenied"}`).
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Reply {
    Ok(Response),
    Error(String),
    /// Structured denial; the connection remains usable after a refused operation.
    #[serde(untagged)]
    AccessDenied {
        error: String,
        code: String,
    },
}

impl<'de> Deserialize<'de> for Reply {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        // An error is a string; older answers carried `{"message": …}` instead.
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum Text {
            Plain(String),
            Message { message: String },
        }
        #[derive(Deserialize)]
        struct Raw {
            ok: Option<Response>,
            error: Option<Text>,
            code: Option<String>,
        }
        let raw = Raw::deserialize(d)?;
        let text = |t: Text| match t {
            Text::Plain(s) | Text::Message { message: s } => s,
        };
        match (raw.ok, raw.error, raw.code) {
            (_, Some(error), Some(code)) => Ok(Reply::AccessDenied {
                error: text(error),
                code,
            }),
            (_, Some(error), None) => Ok(Reply::Error(text(error))),
            (Some(ok), None, _) => Ok(Reply::Ok(ok)),
            (None, None, _) => Err(serde::de::Error::custom(
                "a reply with neither ok nor error",
            )),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Response {
    Handled,
    PowerInfo {
        power: serde_json::Value,
    },
    Version {
        version: String,
    },
    Outputs {
        #[serde(deserialize_with = "each")]
        outputs: Vec<OutputInfo>,
    },
    Windows {
        #[serde(deserialize_with = "each")]
        windows: Vec<WindowInfo>,
    },
    Workspaces {
        #[serde(deserialize_with = "each")]
        workspaces: Vec<WorkspaceInfo>,
    },
    Layers {
        #[serde(deserialize_with = "each")]
        layers: Vec<LayerInfo>,
    },
    CursorPosition {
        x: f64,
        y: f64,
    },
    /// The renderer's counters (render/stats.rs), as they come.
    Stats {
        stats: serde_json::Value,
    },
    /// CLOCK_MONOTONIC milliseconds, oldest first — Python's `time.monotonic() * 1000`.
    Frames {
        id: WindowId,
        times_ms: Vec<f64>,
    },
    Lock {
        locked: bool,
        #[serde(default)]
        guard: bool,
        #[serde(default)]
        surfaces: Vec<String>,
    },
    Idle {
        idle_secs: u64,
        #[serde(default)]
        inhibited: bool,
        #[serde(default)]
        config: IdleInfo,
    },
    Xwayland {
        #[serde(default)]
        display: Option<String>,
        #[serde(default)]
        ready: bool,
        #[serde(default)]
        scale: f64,
        #[serde(default)]
        overrides: usize,
    },
    /// The configuration in force, the three layers merged, in the configuration file's shape.
    Config {
        config: serde_json::Value,
    },
    /// Each layout by its xkb name ("Spanish", "English (US)"), and the index of the one in use.
    KeyboardLayout {
        layouts: Vec<String>,
        active: u32,
    },
    Settings {
        changed: bool,
    },
    /// `already`: what became of it, when its token had been used before it was asked about;
    /// otherwise a `launch_outcome` event says so later.
    LaunchObserved {
        launch: u64,
        #[serde(default)]
        already: Option<Outcome>,
    },
}

/// One step of a switch between applications or windows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SwitchStep {
    NextApp,
    PreviousApp,
    /// Among the windows of the current application.
    NextWindow,
    PreviousWindow,
    /// The arrows: the next or the previous of whatever is listed.
    Next,
    Previous,
    /// The keys were let go: what is chosen takes the focus.
    Accept,
    /// Left as it was.
    Cancel,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "event", rename_all = "snake_case")]
pub enum Event {
    OutputsChanged {
        outputs: Vec<OutputInfo>,
    },
    /// A window opened, closed, moved to another workspace, or changed state or app id. Not
    /// sent for a title alone (`WindowTitleChanged`): a terminal's spinner renames its window
    /// many times a second, and a list consumer repaints on this one.
    WindowsChanged {
        windows: Vec<WindowInfo>,
    },
    WorkspacesChanged {
        workspaces: Vec<WorkspaceInfo>,
    },
    /// The keyboard went to another window, or to none.
    FocusChanged {
        id: Option<WindowId>,
    },
    WindowTitleChanged {
        id: WindowId,
        title: String,
    },
    ConfigReloaded,
    PowerStateChanged,
    IdleInhibitorsChanged,
    ConfigError {
        message: String,
    },
    /// The session was locked (the lock client was told so) or unlocked.
    LockChanged {
        locked: bool,
    },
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
    FocusTransition {
        id: Option<WindowId>,
        app_id: Option<String>,
    },
    /// A window began or stopped demanding attention (`WindowInfo::demands_attention`).
    AttentionChanged {
        id: WindowId,
        demands: bool,
    },
    /// The session went idle for usage (observe.rs USAGE_IDLE without input, nothing holding
    /// idle off) or came back. `since_us`: the last input's CLOCK_MONOTONIC µs.
    IdleChanged {
        idle: bool,
        since_us: u64,
    },
    /// This seat lost the screens to another VT, or got them back.
    SessionActiveChanged {
        active: bool,
    },
    /// logind announced sleep (`sleeping`), or the computer came back from it.
    SleepChanged {
        sleeping: bool,
    },
    /// Alt+Tab and the key above Tab (wm/switcher.rs), in order: the shell shows what there is
    /// to choose and, on `accept`, asks for the chosen window's focus.
    Switcher {
        step: SwitchStep,
    },
    /// The overview opened, or what it shows changed; none once it closes (wm/overview.rs).
    Overview {
        overview: Option<Overview>,
    },
    /// What became of a launch asked about with `observe_launch`.
    LaunchOutcome {
        launch: u64,
        #[serde(flatten)]
        outcome: Outcome,
    },
    /// An event this reader does not know: a newer Hyalo's. It takes its serial and changes
    /// nothing. Hyalo never sends it.
    #[serde(other)]
    Unknown,
}

/// An event as the stream carries it: with the run it belongs to (`epoch`, never 0), its place
/// in the stream (`serial`, one more than the last) and when it happened (`time_us`,
/// CLOCK_MONOTONIC µs). A window id means a window only together with its epoch.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Stamped {
    #[serde(flatten)]
    pub event: Event,
    pub epoch: u64,
    pub serial: u64,
    pub time_us: u64,
}

/// What Hyalo writes for an event: the same fields as [`Stamped`], without copying the event.
#[derive(Debug, Serialize)]
pub struct StampedRef<'a> {
    #[serde(flatten)]
    pub event: &'a Event,
    pub epoch: u64,
    pub serial: u64,
    pub time_us: u64,
}

/// A reply's list: each item read on its own, the ones that cannot be read left out.
fn each<'de, D: Deserializer<'de>, T: DeserializeOwned>(d: D) -> Result<Vec<T>, D::Error> {
    Ok(Vec::<serde_json::Value>::deserialize(d)?
        .into_iter()
        .filter_map(|v| serde_json::from_value(v).ok())
        .collect())
}

/// Where Hyalo listens for a Wayland display named `wayland_display`:
/// `$XDG_RUNTIME_DIR/nidara-hyalo.<display>.sock`.
pub fn socket_path(wayland_display: &str) -> PathBuf {
    let runtime = std::env::var_os("XDG_RUNTIME_DIR").unwrap_or_else(|| "/tmp".into());
    PathBuf::from(runtime).join(format!("nidara-hyalo.{wayland_display}.sock"))
}

/// The socket a client of this session talks to: `$HYALO_SOCKET`, which every child of Hyalo
/// has, else the one for `$WAYLAND_DISPLAY` in `$XDG_RUNTIME_DIR`. None when neither says.
pub fn socket() -> Option<PathBuf> {
    if let Some(path) = std::env::var_os("HYALO_SOCKET") {
        return Some(PathBuf::from(path));
    }
    let runtime = std::env::var_os("XDG_RUNTIME_DIR")?;
    let display = std::env::var("WAYLAND_DISPLAY").ok()?;
    let name = std::path::Path::new(&display).file_name()?.to_str()?;
    Some(PathBuf::from(runtime).join(format!("nidara-hyalo.{name}.sock")))
}
