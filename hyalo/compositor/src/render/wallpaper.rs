//! The wallpaper, drawn by Hyalo itself (#1044): one picture per output, under every layer and
//! every window, in the session's frame and in the locked one. No client draws it, so there is
//! nothing to start, to wait for or to stop in order, and the glass refracts a picture Hyalo
//! already holds.
//!
//! **Whose choice it is.** The user's wallpaper is `~/.config/nidara/wallpaper` (JSON: `path`,
//! `fit`, `color`, and with a wallpaper per monitor `perMonitor` and `monitors`), which the
//! session's Config1 owns. Hyalo reads it once when it starts, so the first frame has the
//! picture, and after that is told of each change over IPC (`wallpaper`, from
//! `nidara-sessiond`). A file that is missing or cannot be read shows the shipped default,
//! never a bare background.
//!
//! **Which picture an output shows.** One choice for every output, or with a wallpaper per
//! monitor (#1146) the choice of that monitor, found by its Display1 identity
//! (make/model/serial or EDID: display/), so a monitor keeps its picture on another port. An
//! output Display1 does not know, or a monitor with no choice of its own, shows the one for
//! every output.
//!
//! **How it is drawn.** The file is decoded at the output's own size in pixels, one buffer per
//! output, as large as the screen and no larger, and placed by the choice's fit: covering the
//! output (the middle kept, what does not fit cut off), inside it whole, or at its own size in
//! the middle, the choice's colour around it; or no picture, the colour alone. An output's first
//! picture is decoded where it is first drawn, so that frame shows it; every later one (another
//! wallpaper, another size) is decoded on a thread of its own and swapped in when ready, the one
//! before it shown until then.
//!
//! **Changing it** (#1146). The new picture comes in over the old one in `[animations] fade`:
//! fading in (`fade`), inside a circle that grows from the middle (`grow`), behind an edge that
//! crosses the screen from the side reading starts on (`wipe`), or the same edge waving
//! (`wave`); `random` is one of those four, drawn when the change is asked for. The shapes are a
//! texture shader of ours (Smithay's `override_default_tex_program`, as the windows' corners,
//! render/window.rs). `none`, or motion reduced, replaces it at once. An animated file shows its
//! first frame.
use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    sync::{LazyLock, Mutex},
    time::{Duration, Instant, SystemTime},
};

use smithay::{
    backend::{
        allocator::Fourcc,
        renderer::{
            element::{
                Element, Id, Kind, RenderElement, UnderlyingStorage,
                memory::{MemoryRenderBuffer, MemoryRenderBufferRenderElement},
            },
            gles::{GlesTexProgram, Uniform, UniformName, UniformType},
            utils::{CommitCounter, DamageSet, OpaqueRegions},
        },
    },
    output::Output,
    reexports::calloop::ping::Ping,
    utils::{Buffer as BufferCoords, Logical, Physical, Point, Rectangle, Scale, Size, Transform, user_data::UserDataMap},
};

use super::HyaloRenderer;

/// What is shown when the user's choice is missing or cannot be read.
pub const DEFAULT: &str = "/usr/share/nidara/wallpaper.jpg";

/// How a new wallpaper replaces the one shown: Config1's `wallpaper.transition`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Transition {
    None,
    Random,
    Change(Effect),
}

/// What a change looks like while it runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Effect {
    Fade,
    /// A circle from the middle of the screen.
    Grow,
    /// A straight edge from the side reading starts on.
    Wipe,
    /// The same edge, waving.
    Wave,
}

impl Effect {
    const ALL: [Effect; 4] = [Effect::Fade, Effect::Grow, Effect::Wipe, Effect::Wave];
}

impl Transition {
    /// By Config1's name. A name it does not know fades: the twelve the frozen Hyprland
    /// session's program had, still in a file saved there, among them.
    pub fn named(name: &str) -> Self {
        match name {
            "none" => Self::None,
            "random" => Self::Random,
            "grow" => Self::Change(Effect::Grow),
            "wipe" => Self::Change(Effect::Wipe),
            "wave" => Self::Change(Effect::Wave),
            _ => Self::Change(Effect::Fade),
        }
    }

    /// What this change looks like; `random` draws one of the four with `draw`.
    fn effect(self, draw: u32) -> Option<Effect> {
        match self {
            Self::None => None,
            Self::Random => Some(Effect::ALL[draw as usize % Effect::ALL.len()]),
            Self::Change(e) => Some(e),
        }
    }
}

/// Whether reading starts on the right in the session's language (Arabic, Hebrew, Persian…):
/// a wipe enters from that side.
fn reads_from_right(locale: &str) -> bool {
    const RIGHT_TO_LEFT: [&str; 11] = ["ar", "he", "iw", "fa", "ur", "yi", "ps", "sd", "ug", "dv", "ckb"];
    let language = locale.split(['_', '.', '@', '-']).next().unwrap_or_default();
    RIGHT_TO_LEFT.contains(&language)
}

/// The session's language, as the C library reads it.
fn session_locale() -> String {
    ["LC_ALL", "LC_MESSAGES", "LANG"].iter().filter_map(|v| std::env::var(v).ok()).find(|v| !v.is_empty()).unwrap_or_default()
}

/// How a picture meets an output it is not the shape of (Config1's `wallpaper.fit`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Fitting {
    /// Scaled to cover the output, the middle kept and what does not fit cut off.
    #[default]
    Fill,
    /// Scaled to fit inside it whole, the colour around it.
    Fit,
    /// At its own size in the output's logical pixels, in the middle, the colour around it.
    Center,
    /// No picture: the colour alone.
    Color,
}

impl Fitting {
    /// By Config1's name. Anything else fills, as every wallpaper did before there was a choice.
    pub fn named(name: &str) -> Self {
        match name {
            "fit" => Self::Fit,
            "center" => Self::Center,
            "color" => Self::Color,
            _ => Self::Fill,
        }
    }
}

/// `#rrggbb`, or black.
pub fn color(text: &str) -> [u8; 3] {
    let hex = text.strip_prefix('#').filter(|h| h.len() == 6 && h.bytes().all(|b| b.is_ascii_hexdigit()));
    match hex {
        Some(h) => [0, 2, 4].map(|i| u8::from_str_radix(&h[i..i + 2], 16).unwrap_or(0)),
        None => [0, 0, 0],
    }
}

/// What an output shows: a picture, how it fits, and the colour around it (or alone).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Choice {
    pub path: PathBuf,
    pub fit: Fitting,
    pub color: [u8; 3],
}

impl Default for Choice {
    fn default() -> Self {
        Self { path: PathBuf::from(DEFAULT), fit: Fitting::Fill, color: [0, 0, 0] }
    }
}

/// The user's wallpaper: the choice for every output, and with a wallpaper per monitor each
/// monitor's own, by Display1 identity.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Wallpaper {
    pub all: Choice,
    pub monitors: HashMap<String, Choice>,
}

impl Wallpaper {
    /// One picture, filled, on every output.
    pub fn only(path: PathBuf) -> Self {
        Self { all: Choice { path, ..Choice::default() }, monitors: HashMap::new() }
    }

    /// From what Config1 keeps or sends: `path` (absolute, or a `file://` URI; anything else is
    /// the default), `fit`, `color`, and `monitors` (identity → the same three, each one missing
    /// taken from the choice for every output) when there is a wallpaper per monitor.
    pub fn from_json(json: &serde_json::Value, per_monitor: bool) -> Self {
        let field = |v: &serde_json::Value, k: &str| v.get(k).and_then(|f| f.as_str()).map(str::to_owned);
        let choice = |v: &serde_json::Value, base: &Choice| Choice {
            path: field(v, "path").and_then(|p| absolute(&p)).unwrap_or_else(|| base.path.clone()),
            fit: field(v, "fit").map_or(base.fit, |f| Fitting::named(&f)),
            color: field(v, "color").map_or(base.color, |c| color(&c)),
        };
        let all = choice(json, &Choice::default());
        let monitors = match json.get("monitors").and_then(|m| m.as_object()).filter(|_| per_monitor) {
            Some(m) => m.iter().filter(|(id, v)| !id.is_empty() && v.is_object()).map(|(id, v)| (id.clone(), choice(v, &all))).collect(),
            None => HashMap::new(),
        };
        Self { all, monitors }
    }

    /// The choice for the monitor with `identity`.
    fn of(&self, identity: Option<&String>) -> &Choice {
        identity.and_then(|i| self.monitors.get(i)).unwrap_or(&self.all)
    }

    fn paths(&self) -> impl Iterator<Item = &PathBuf> {
        std::iter::once(&self.all.path).chain(self.monitors.values().map(|c| &c.path))
    }
}

/// An absolute path, from one or from a `file://` URI.
fn absolute(text: &str) -> Option<PathBuf> {
    let path = text.strip_prefix("file://").unwrap_or(text);
    Some(PathBuf::from(path)).filter(|p| p.is_absolute())
}

/// The wallpaper asked for.
struct Want {
    wallpaper: Wallpaper,
    /// When each of its files was last written: the same path can come to hold another picture.
    written: HashMap<PathBuf, Option<SystemTime>>,
    /// How it replaces the one shown, and in how long; none at once.
    change: Option<(Effect, Duration)>,
}

/// What an output's picture is made from: the choice, and when its file was written.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Key {
    choice: Choice,
    written: Option<SystemTime>,
}

/// What a picture is decoded for on one output: its key, its size in output pixels and, where
/// the picture depends on it, the output's scale. A centred picture keeps its own size in
/// logical pixels, so a change of scale alone (1 to 2 at the same mode) decodes it again; a
/// fill, a fit and a colour cover the same output pixels whatever the scale, and are kept.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Target {
    key: Key,
    size: (i32, i32),
    scale: Option<u64>,
}

impl Target {
    fn new(key: Key, size: (i32, i32), scale: f64) -> Self {
        let scale = (key.choice.fit == Fitting::Center).then_some(scale.to_bits());
        Self { key, size, scale }
    }
}

/// A decoded picture for one output, or `None` when neither the file nor the default decoded.
struct Decoded {
    target: Target,
    bgra: Option<Vec<u8>>,
    small: Option<Small>,
}

/// The picture again at the sizes the overview draws it (wm/overview.rs): small, for a
/// desktop's miniature, and out of focus and darkened, for what lies behind the desktops.
/// Drawn from the whole picture a miniature would shimmer, and a blur of the whole would be
/// done again each frame.
struct Small {
    miniature: (Vec<u8>, (i32, i32)),
    behind: (Vec<u8>, (i32, i32)),
}

/// A miniature's picture: more pixels than a desktop's place in the strip has.
const MINIATURE_WIDTH: u32 = 640;
/// Behind the desktops: this wide, out of focus by this many of its own pixels, and this much
/// of its light, so the desktops stand in front of it whatever the picture.
const BEHIND_WIDTH: u32 = 240;
const BEHIND_BLUR: f32 = 6.0;
const BEHIND_LIGHT: f32 = 0.45;

fn small(bgra: &[u8], (w, h): (i32, i32)) -> Option<Small> {
    use image::imageops::{FilterType, blur, resize};
    // The bytes keep their order: every step treats the channels alike, but for the opaque one.
    let whole = image::ImageBuffer::<image::Rgba<u8>, &[u8]>::from_raw(w as u32, h as u32, bgra)?;
    let at = |width: u32| {
        let width = width.min(w as u32);
        (width, ((h as f64 * width as f64 / w as f64).round() as u32).max(1))
    };
    let (mw, mh) = at(MINIATURE_WIDTH);
    let miniature = resize(&whole, mw, mh, FilterType::Triangle);
    let (bw, bh) = at(BEHIND_WIDTH);
    let mut behind = blur(&resize(&miniature, bw, bh, FilterType::Triangle), BEHIND_BLUR);
    for px in behind.pixels_mut() {
        for c in &mut px.0[..3] {
            *c = (*c as f32 * BEHIND_LIGHT).round() as u8;
        }
        px.0[3] = 255;
    }
    Some(Small { miniature: (miniature.into_raw(), (mw as i32, mh as i32)), behind: (behind.into_raw(), (bw as i32, bh as i32)) })
}

#[derive(Default)]
struct Shared {
    want: Option<Want>,
    /// By output name: what a decoding thread brought, until that output's next frame takes it.
    ready: HashMap<String, Decoded>,
    /// Outputs a thread is decoding for.
    pending: HashSet<String>,
    /// Each output's Display1 identity, by output name (display/ tells it of every change).
    identities: HashMap<String, String>,
    /// Asks the event loop for a frame once a picture is ready.
    wake: Option<Ping>,
}

static SHARED: LazyLock<Mutex<Shared>> = LazyLock::new(Default::default);

/// A decoded picture and its own size, pixels.
struct Picture {
    buffer: MemoryRenderBuffer,
    size: Size<i32, Logical>,
}

impl Picture {
    fn new(bytes: &[u8], size: (i32, i32)) -> Self {
        let opaque = vec![Rectangle::from_size(Size::from(size))];
        let buffer = MemoryRenderBuffer::from_slice(bytes, Fourcc::Argb8888, size, 1, Transform::Normal, Some(opaque));
        Self { buffer, size: size.into() }
    }

    /// The whole of it over `drawn`, whatever its own size. Left to itself Smithay takes a part
    /// of the picture as large as `drawn`: of a larger one the corner alone, of a smaller one
    /// the picture and its last pixels repeated over the rest.
    fn over<R: HyaloRenderer>(
        &self,
        renderer: &mut R,
        at: impl Into<smithay::utils::Point<f64, Physical>>,
        drawn: Size<i32, Logical>,
        alpha: Option<f32>,
    ) -> Option<MemoryRenderBufferRenderElement<R>> {
        let whole = Rectangle::from_size(self.size.to_f64());
        MemoryRenderBufferRenderElement::from_buffer(renderer, at, &self.buffer, alpha, Some(whole), Some(drawn), Kind::Unspecified)
            .map_err(|err| tracing::warn!(?err, "wallpaper not drawn"))
            .ok()
    }
}

struct Layer {
    picture: Picture,
    id: Id,
    miniature: Option<Picture>,
    behind: Option<Picture>,
    target: Target,
    /// The output's scale it was made at: a change runs only between pictures of one size and scale.
    at_scale: f64,
}

/// What one output shows, kept in its user data.
#[derive(Default)]
struct Shown {
    now: Option<Layer>,
    /// The picture `now` is replacing, while it does.
    before: Option<Layer>,
    running: Option<Running>,
    /// A picture, size and scale nothing could be decoded for: not tried again each frame.
    failed: Option<Target>,
}

struct ShownData(Mutex<Shown>);

/// A change on one output.
struct Running {
    effect: Effect,
    start: Instant,
    duration: Duration,
    /// The new picture is its own element while a shape reveals it, redrawn whole each frame.
    id: Id,
    commit: CommitCounter,
    /// The session's language is read from the right: a wipe enters from there.
    from_right: bool,
}

/// The user's wallpaper as saved, or the default. `HYALO_WALLPAPER` names another, for a
/// nested Hyalo whose home is a throwaway one.
pub fn saved() -> Wallpaper {
    if let Some(path) = std::env::var_os("HYALO_WALLPAPER").map(PathBuf::from).filter(|p| p.is_absolute()) {
        return Wallpaper::only(path);
    }
    // The login screen shows the system's wallpaper, not the login user's (#1195 L5).
    if crate::login_mode() {
        return Wallpaper::default();
    }
    let file = crate::config::user_config_path().with_file_name("wallpaper");
    std::fs::read_to_string(file).ok().and_then(|text| saved_in(&text)).unwrap_or_default()
}

/// The wallpaper a saved file holds, if it is one.
fn saved_in(text: &str) -> Option<Wallpaper> {
    let json: serde_json::Value = serde_json::from_str(text).ok().filter(serde_json::Value::is_object)?;
    let per_monitor = json.get("perMonitor").and_then(|v| v.as_bool()).unwrap_or(false);
    Some(Wallpaper::from_json(&json, per_monitor))
}

/// Once, when Hyalo starts: the saved wallpaper is the one to show, with no transition.
pub fn init(wake: Ping) {
    let mut shared = SHARED.lock().unwrap();
    shared.wake = Some(wake);
    let wallpaper = saved();
    shared.want = Some(Want { written: written(&wallpaper), wallpaper, change: None });
}

fn written(wallpaper: &Wallpaper) -> HashMap<PathBuf, Option<SystemTime>> {
    wallpaper.paths().map(|p| (p.clone(), std::fs::metadata(p).and_then(|m| m.modified()).ok())).collect()
}

/// Another wallpaper, from now on. `duration` is how long a change takes. A wallpaper already
/// shown, its files unchanged, is not decoded again: the session restates its settings when
/// outputs change.
pub fn set(wallpaper: Wallpaper, transition: Transition, duration: Duration) {
    let mut shared = SHARED.lock().unwrap();
    let written = written(&wallpaper);
    if shared.want.as_ref().is_some_and(|w| w.wallpaper == wallpaper && w.written == written) {
        return;
    }
    // Drawn once for every output, so a random change looks the same on each.
    let draw = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map_or(0, |d| d.subsec_nanos());
    let change = transition.effect(draw).map(|e| (e, duration));
    shared.want = Some(Want { wallpaper, written, change });
}

/// Each output's Display1 identity, by output name: which monitor is where, for a wallpaper per
/// monitor. A frame is asked for when it changed, so a monitor shows its own picture at once.
pub fn identities(map: impl IntoIterator<Item = (String, String)>) {
    let map: HashMap<String, String> = map.into_iter().filter(|(_, identity)| !identity.is_empty()).collect();
    let mut shared = SHARED.lock().unwrap();
    if shared.identities != map {
        shared.identities = map;
        if let Some(wake) = &shared.wake {
            wake.ping();
        }
    }
}

/// `choice` at `size` (output pixels), as the bytes of an opaque Argb8888 buffer. `scale` is the
/// output's, for a picture shown at its own size. Falls back to `default` when the picture
/// cannot be read; `None` when neither can.
fn decode(choice: &Choice, default: &Path, (w, h): (i32, i32), scale: f64) -> Option<Vec<u8>> {
    let read = |p: &Path| -> Result<image::DynamicImage, String> {
        use image::ImageDecoder;
        let reader = image::ImageReader::open(p).map_err(|e| e.to_string())?.with_guessed_format().map_err(|e| e.to_string())?;
        let mut decoder = reader.into_decoder().map_err(|e| e.to_string())?;
        // A photograph says which way up it is in its metadata, not in its pixels.
        let orientation = decoder.orientation().map_err(|e| e.to_string())?;
        let mut picture = image::DynamicImage::from_decoder(decoder).map_err(|e| e.to_string())?;
        picture.apply_orientation(orientation);
        Ok(picture)
    };
    let [r, g, b] = choice.color;
    // The colour around the picture; a fill covers it all and never needs it.
    let backdrop = || image::RgbaImage::from_pixel(w as u32, h as u32, image::Rgba([r, g, b, 255]));
    let canvas = if choice.fit == Fitting::Color {
        backdrop()
    } else {
        let picture = match read(&choice.path) {
            Ok(p) => p,
            Err(err) => {
                tracing::warn!(path = ?choice.path, %err, "wallpaper not read, showing the default");
                if choice.path == default {
                    return None;
                }
                match read(default) {
                    Ok(p) => p,
                    Err(err) => {
                        tracing::warn!(path = ?default, %err, "default wallpaper not read");
                        return None;
                    }
                }
            }
        };
        let filter = image::imageops::FilterType::CatmullRom;
        let placed = match choice.fit {
            Fitting::Fill => picture.resize_to_fill(w as u32, h as u32, filter),
            Fitting::Fit => picture.resize(w as u32, h as u32, filter),
            Fitting::Center | Fitting::Color => {
                let (pw, ph) = ((picture.width() as f64 * scale).round() as u32, (picture.height() as f64 * scale).round() as u32);
                if (pw, ph) == (picture.width(), picture.height()) { picture } else { picture.resize_exact(pw.max(1), ph.max(1), filter) }
            }
        };
        if choice.fit == Fitting::Fill {
            // Covers it all: drawn as it is, opaque whatever the file says.
            placed.into_rgba8()
        } else {
            let mut canvas = backdrop();
            let (x, y) = ((w as i64 - placed.width() as i64) / 2, (h as i64 - placed.height() as i64) / 2);
            image::imageops::overlay(&mut canvas, &placed.into_rgba8(), x, y);
            canvas
        }
    };
    let mut bytes = canvas.into_raw();
    // RGBA in the file's order to little-endian ARGB, and opaque whatever the file says.
    for px in bytes.as_chunks_mut::<4>().0 {
        px.swap(0, 2);
        px[3] = 255;
    }
    Some(bytes)
}

fn layer(bgra: &[u8], small: Option<Small>, target: Target, at_scale: f64) -> Layer {
    Layer {
        picture: Picture::new(bgra, target.size),
        id: Id::new(),
        miniature: small.as_ref().map(|s| Picture::new(&s.miniature.0, s.miniature.1)),
        behind: small.as_ref().map(|s| Picture::new(&s.behind.0, s.behind.1)),
        target,
        at_scale,
    }
}

/// The wallpaper on `output`, front to back: the picture, and under it the one it is
/// replacing while it comes in. `logical` is the output's size in the layout, `physical` the
/// same in its own pixels; `at` is where the output's top left corner lands in the target,
/// its pixels (0,0 on the output itself; a window capture moves it, capture.rs); `when` is
/// the moment the frame shows.
#[allow(clippy::too_many_arguments)]
pub fn elements<R: HyaloRenderer>(
    renderer: &mut R,
    output: &Output,
    logical: Size<i32, Logical>,
    physical: Size<i32, Physical>,
    at: smithay::utils::Point<f64, Physical>,
    when: Instant,
    reduce_motion: bool,
) -> Vec<WallpaperElement<R>> {
    drawn_as(renderer, output, logical, physical, Drawn::Whole(at), when, reduce_motion)
}

/// A desktop of the overview (wm/overview.rs), output pixels: its box and its corners.
#[derive(Debug, Clone, Copy)]
pub struct Card {
    pub rect: Rectangle<f64, Physical>,
    pub radius: f64,
    pub exponent: f64,
    /// A miniature: drawn from the small picture.
    pub miniature: bool,
}

/// The wallpaper as a desktop of the overview. The picture is the output's own, decoded once
/// for it; one that is changing fades here.
pub fn card<R: HyaloRenderer>(
    renderer: &mut R,
    output: &Output,
    logical: Size<i32, Logical>,
    physical: Size<i32, Physical>,
    card: Card,
    when: Instant,
    reduce_motion: bool,
) -> Vec<WallpaperElement<R>> {
    drawn_as(renderer, output, logical, physical, Drawn::Card(card), when, reduce_motion)
}

/// What lies behind the overview's desktops: the wallpaper over the whole output, out of focus
/// and darkened. Nothing before the wallpaper itself has been drawn.
pub fn behind<R: HyaloRenderer>(renderer: &mut R, output: &Output, logical: Size<i32, Logical>) -> Option<WallpaperElement<R>> {
    let shown = output.user_data().get::<ShownData>()?.0.lock().unwrap();
    let behind = shown.now.as_ref()?.behind.as_ref()?;
    behind.over(renderer, (0.0, 0.0), logical, None).map(|inner| WallpaperElement { inner, shape: None, cut: None })
}

#[derive(Clone, Copy)]
enum Drawn {
    /// At the output's size, its top left corner here.
    Whole(smithay::utils::Point<f64, Physical>),
    Card(Card),
}

fn drawn_as<R: HyaloRenderer>(
    renderer: &mut R,
    output: &Output,
    logical: Size<i32, Logical>,
    physical: Size<i32, Physical>,
    how: Drawn,
    when: Instant,
    reduce_motion: bool,
) -> Vec<WallpaperElement<R>> {
    let size = (physical.w, physical.h);
    if size.0 <= 0 || size.1 <= 0 {
        return Vec::new();
    }
    let scale = if logical.w > 0 { physical.w as f64 / logical.w as f64 } else { 1.0 };
    let name = output.name();
    output.user_data().insert_if_missing(|| ShownData(Mutex::new(Shown::default())));
    let mut shown = output.user_data().get::<ShownData>().unwrap().0.lock().unwrap();

    let mut arrived = None;
    let mut first = None;
    {
        let mut shared = SHARED.lock().unwrap();
        let Some(want) = shared.want.as_ref() else {
            return Vec::new();
        };
        let choice = want.wallpaper.of(shared.identities.get(&name)).clone();
        let key = Key { written: want.written.get(&choice.path).copied().flatten(), choice };
        let target = Target::new(key, size, scale);
        let change = want.change;
        // What a thread brought for an older choice, another size or another scale is dropped.
        if let Some(d) = shared.ready.remove(&name).filter(|d| d.target == target) {
            arrived = Some((d, change));
        }
        let have = shown.now.as_ref().map(|l| &l.target);
        let wanted = Some(&target);
        if arrived.is_none() && have != wanted && shown.failed.as_ref() != wanted && !shared.pending.contains(&name) {
            if shown.now.is_none() {
                first = Some(target);
            } else {
                shared.pending.insert(name.clone());
                let wake = shared.wake.clone();
                let output = name.clone();
                std::thread::spawn(move || {
                    let bgra = decode(&target.key.choice, Path::new(DEFAULT), target.size, scale);
                    let small = bgra.as_ref().and_then(|b| small(b, target.size));
                    let mut shared = SHARED.lock().unwrap();
                    shared.pending.remove(&output);
                    shared.ready.insert(output, Decoded { target, bgra, small });
                    if let Some(wake) = wake {
                        wake.ping();
                    }
                });
            }
        }
    }
    // An output's first picture, decoded here: the frame being built is the one that shows it.
    if let Some(target) = first {
        let bgra = decode(&target.key.choice, Path::new(DEFAULT), target.size, scale);
        let small = bgra.as_ref().and_then(|b| small(b, target.size));
        arrived = Some((Decoded { target, bgra, small }, None));
    }
    if let Some((decoded, change)) = arrived {
        match decoded.bgra {
            Some(bgra) => {
                let old = shown.now.replace(layer(&bgra, decoded.small, decoded.target, scale));
                shown.failed = None;
                // A change is between two pictures of one size: after a change of mode or scale
                // the new one is simply shown.
                match (old, change.filter(|_| !reduce_motion)) {
                    (Some(old), Some((effect, duration)))
                        if old.target.size == size && old.at_scale.to_bits() == scale.to_bits() && !duration.is_zero() =>
                    {
                        shown.before = Some(old);
                        shown.running = Some(Running {
                            effect,
                            start: when,
                            duration,
                            id: Id::new(),
                            commit: CommitCounter::default(),
                            from_right: reads_from_right(&session_locale()),
                        });
                    }
                    _ => {
                        shown.before = None;
                        shown.running = None;
                    }
                }
            }
            None => shown.failed = Some(decoded.target),
        }
    }

    let progress = match &mut shown.running {
        Some(r) => {
            let t = when.saturating_duration_since(r.start).as_secs_f64() / r.duration.as_secs_f64();
            r.commit.increment();
            t
        }
        None => 1.0,
    };
    if progress >= 1.0 {
        shown.before = None;
        shown.running = None;
    }
    // The shapes, compiled once per GL context; without them every change fades.
    let program = shown
        .running
        .as_ref()
        .filter(|r| r.effect != Effect::Fade && matches!(how, Drawn::Whole(_)))
        .and_then(|_| change_program(renderer));
    let cut = match how {
        Drawn::Whole(_) => None,
        Drawn::Card(card) => super::window::rounded_program(renderer).map(|program| Cut { program, card }),
    };
    let (at, drawn) = match how {
        Drawn::Whole(at) => (at, logical),
        Drawn::Card(c) => (c.rect.loc, c.rect.size.to_logical(scale).to_i32_ceil()),
    };
    let mut out = Vec::new();
    // Drawn at the output's size whatever the buffer's: a picture of the size before a mode
    // change is stretched for the frames its replacement takes to decode.
    let mut push = |l: &Layer, alpha: Option<f32>, shape: Option<Shape>| {
        let picture = match how {
            Drawn::Card(Card { miniature: true, .. }) => l.miniature.as_ref().unwrap_or(&l.picture),
            _ => &l.picture,
        };
        out.extend(picture.over(renderer, at, drawn, alpha).map(|inner| WallpaperElement { inner, shape, cut: cut.clone() }));
    };
    if let Some(l) = &shown.now {
        match (&shown.running, program) {
            (Some(r), Some(program)) => {
                let shape = Shape {
                    program,
                    effect: r.effect,
                    progress: ease(progress) as f32,
                    from_right: r.from_right,
                    id: r.id.clone(),
                    commit: r.commit,
                };
                push(l, None, Some(shape));
            }
            (Some(_), None) => push(l, Some(progress as f32), None),
            (None, _) => push(l, None, None),
        }
    }
    if let Some(l) = &shown.before {
        push(l, None, None);
    }
    out
}

/// Which picture `output` shows, for what keeps a copy of it: another one at each step of a
/// change, so a copy made half way through is not kept once it ends.
pub fn shown_as(output: &Output) -> Option<(Id, Option<CommitCounter>)> {
    let shown = output.user_data().get::<ShownData>()?.0.lock().unwrap();
    shown.now.as_ref().map(|l| (l.id.clone(), shown.running.as_ref().map(|r| r.commit)))
}

/// Is `output`'s wallpaper changing from one picture to another (a frame until it settles)?
pub fn animating(output: &Output) -> bool {
    output.user_data().get::<ShownData>().is_some_and(|s| s.0.lock().unwrap().running.is_some())
}

/// A shape's progress, eased in and out: it starts and settles gently rather than at a constant
/// speed. A fade keeps its own, linear.
fn ease(t: f64) -> f64 {
    let t = t.clamp(0.0, 1.0);
    if t < 0.5 { 4.0 * t * t * t } else { 1.0 - (-2.0 * t + 2.0).powi(3) / 2.0 }
}

/// Smithay's texture shader (`texture.frag`) with the new picture shown only inside the shape at
/// this frame's progress, its edge feathered. Positions are the picture's own, which covers the
/// output: left is the screen's left whatever the output's transform.
const FS_CHANGE: &str = r#"#version 100

//_DEFINES_

#if defined(EXTERNAL)
#extension GL_OES_EGL_image_external : require
#endif

precision highp float;
#if defined(EXTERNAL)
uniform samplerExternalOES tex;
#else
uniform sampler2D tex;
#endif

uniform float alpha;
varying vec2 v_coords;

#if defined(DEBUG_FLAGS)
uniform float tint;
#endif

uniform float shape;      // 1 grow, 2 wipe, 3 wave
uniform float progress;   // 0 → 1, eased
uniform vec2 size;        // the picture, pixels
uniform float from_right; // 1 where reading starts on the right

void main() {
    vec4 color = texture2D(tex, v_coords);
#if defined(NO_ALPHA)
    color = vec4(color.rgb, 1.0) * alpha;
#else
    color = color * alpha;
#endif

    vec2 p = v_coords * size;
    float soft = max(2.0, min(size.x, size.y) * 0.02);
    float shown;
    if (shape < 1.5) {
        // A circle from the middle, until it covers the corners.
        float reach = length(size * 0.5) + soft;
        float edge = progress * reach;
        shown = 1.0 - smoothstep(edge - soft, edge, length(p - size * 0.5));
    } else {
        // An edge from the side reading starts on, straight or waving, until it leaves the
        // other side.
        float x = from_right > 0.5 ? size.x - p.x : p.x;
        float amplitude = shape > 2.5 ? min(size.x, size.y) * 0.04 : 0.0;
        float wave = amplitude * sin(6.2831853 * (2.0 * p.y / size.y + progress));
        float edge = progress * (size.x + soft + 2.0 * amplitude) - amplitude + wave;
        shown = 1.0 - smoothstep(edge - soft, edge, x);
    }
    color *= shown;

#if defined(DEBUG_FLAGS)
    if (tint == 1.0)
        color = vec4(0.0, 0.2, 0.0, 0.2) + color * 0.8;
#endif

    gl_FragColor = color;
}
"#;

/// The compiled shader, once per GL context (its user data).
struct ChangeProgram(Option<GlesTexProgram>);

fn change_program<R: HyaloRenderer>(renderer: &mut R) -> Option<GlesTexProgram> {
    let gles = renderer.gles();
    if let Some(p) = gles.egl_context().user_data().get::<ChangeProgram>() {
        return p.0.clone();
    }
    let compiled = gles
        .compile_custom_texture_shader(
            FS_CHANGE,
            &[
                UniformName::new("shape", UniformType::_1f),
                UniformName::new("progress", UniformType::_1f),
                UniformName::new("size", UniformType::_2f),
                UniformName::new("from_right", UniformType::_1f),
            ],
        )
        .map_err(|err| tracing::error!(?err, "the wallpaper's change shader did not compile: every change fades"))
        .ok();
    gles.egl_context().user_data().insert_if_missing(|| ChangeProgram(compiled.clone()));
    compiled
}

/// How the new picture is revealed this frame.
#[derive(Debug, Clone)]
struct Shape {
    program: GlesTexProgram,
    effect: Effect,
    progress: f32,
    from_right: bool,
    id: Id,
    commit: CommitCounter,
}

/// A picture of the wallpaper: as it is, or, while a shape reveals it, through the change
/// shader — then an element of its own, redrawn whole each frame and opaque nowhere, so the
/// picture it replaces is drawn under it.
pub struct WallpaperElement<R: smithay::backend::renderer::Renderer> {
    inner: MemoryRenderBufferRenderElement<R>,
    shape: Option<Shape>,
    cut: Option<Cut>,
}

/// The corners of a desktop in the overview.
#[derive(Debug, Clone)]
struct Cut {
    program: GlesTexProgram,
    card: Card,
}

impl<R: smithay::backend::renderer::Renderer> std::fmt::Debug for WallpaperElement<R> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("WallpaperElement").field("inner", &self.inner).field("shape", &self.shape.as_ref().map(|s| (s.effect, s.progress))).finish()
    }
}

impl<R: HyaloRenderer> Element for WallpaperElement<R> {
    fn id(&self) -> &Id {
        self.shape.as_ref().map_or_else(|| self.inner.id(), |s| &s.id)
    }
    fn current_commit(&self) -> CommitCounter {
        self.shape.as_ref().map_or_else(|| self.inner.current_commit(), |s| s.commit)
    }
    fn location(&self, scale: Scale<f64>) -> Point<i32, Physical> {
        self.inner.location(scale)
    }
    fn src(&self) -> Rectangle<f64, BufferCoords> {
        self.inner.src()
    }
    fn transform(&self) -> Transform {
        self.inner.transform()
    }
    fn geometry(&self, scale: Scale<f64>) -> Rectangle<i32, Physical> {
        self.inner.geometry(scale)
    }
    fn damage_since(&self, scale: Scale<f64>, commit: Option<CommitCounter>) -> DamageSet<i32, Physical> {
        match &self.shape {
            Some(s) if commit == Some(s.commit) => DamageSet::default(),
            Some(_) => DamageSet::from_slice(&[Rectangle::from_size(self.geometry(scale).size)]),
            None => self.inner.damage_since(scale, commit),
        }
    }
    fn opaque_regions(&self, scale: Scale<f64>) -> OpaqueRegions<i32, Physical> {
        if self.shape.is_some() {
            return OpaqueRegions::default();
        }
        let whole = self.inner.opaque_regions(scale);
        let Some(Cut { card, .. }) = &self.cut else { return whole };
        // Not the corners the curve cuts, nor the last pixel each way: the card ends inside it.
        let (g, size) = (self.geometry(scale), card.rect.size);
        let r = nidara_corner::reach(size.w, size.h, card.radius).ceil() as i32 + 1;
        let band = |dx: i32, dy: i32| Rectangle::new((dx, dy).into(), ((g.size.w - 2 * dx).max(0), (g.size.h - 2 * dy).max(0)).into());
        whole.iter().flat_map(|o| [band(r, 1), band(1, r)].into_iter().filter_map(|b| o.intersection(b))).collect()
    }
    fn alpha(&self) -> f32 {
        self.inner.alpha()
    }
    fn kind(&self) -> Kind {
        self.inner.kind()
    }
}

impl<R: HyaloRenderer> RenderElement<R> for WallpaperElement<R> {
    fn draw(
        &self,
        frame: &mut R::Frame<'_, '_>,
        src: Rectangle<f64, BufferCoords>,
        dst: Rectangle<i32, Physical>,
        damage: &[Rectangle<i32, Physical>],
        opaque_regions: &[Rectangle<i32, Physical>],
        cache: Option<&UserDataMap>,
    ) -> Result<(), R::Error> {
        if let Some(Cut { program, card }) = &self.cut {
            let gles = R::gles_frame(frame);
            let projection = *gles.projection();
            // Safety: only reads the viewport Smithay set for this frame.
            let fb = gles.with_context(|gl| unsafe { super::glass_gl::fb_size(gl) }).map_err(R::from_gles_error)?;
            let mut uniforms = super::window::rounded_uniforms(&projection, fb, card.rect, card.radius, card.exponent, Some(card.rect));
            uniforms.push(Uniform::new("ink_count", 0.0f32));
            gles.override_default_tex_program(program.clone(), uniforms);
            let drawn = self.inner.draw(frame, src, dst, damage, opaque_regions, cache);
            R::gles_frame(frame).clear_tex_program_override();
            return drawn;
        }
        let Some(s) = &self.shape else {
            return self.inner.draw(frame, src, dst, damage, opaque_regions, cache);
        };
        let shape = match s.effect {
            Effect::Grow => 1.0,
            Effect::Wipe => 2.0,
            // A fade never comes here: it is the picture's own alpha.
            Effect::Wave | Effect::Fade => 3.0,
        };
        let uniforms = vec![
            Uniform::new("shape", shape),
            Uniform::new("progress", s.progress),
            Uniform::new("size", (src.size.w as f32, src.size.h as f32)),
            Uniform::new("from_right", if s.from_right { 1.0 } else { 0.0 }),
        ];
        R::gles_frame(frame).override_default_tex_program(s.program.clone(), uniforms);
        let drawn = self.inner.draw(frame, src, dst, damage, opaque_regions, cache);
        R::gles_frame(frame).clear_tex_program_override();
        drawn
    }

    fn underlying_storage(&self, renderer: &mut R) -> Option<UnderlyingStorage<'_>> {
        if self.shape.is_some() || self.cut.is_some() { None } else { self.inner.underlying_storage(renderer) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_saved_file_names_an_absolute_path_or_the_default() {
        let path = |text: &str| saved_in(text).map(|w| w.all.path);
        assert_eq!(path(r#"{"path":"/home/u/a b.jpg","transition":"random"}"#), Some(PathBuf::from("/home/u/a b.jpg")));
        assert_eq!(path(r#"{"path":"file:///home/u/a.png"}"#), Some(PathBuf::from("/home/u/a.png")));
        assert_eq!(path(r#"{"path":"relative.png"}"#), Some(PathBuf::from(DEFAULT)));
        assert_eq!(path(r#"{"transition":"fade"}"#), Some(PathBuf::from(DEFAULT)));
        assert_eq!(path("not json"), None);
    }

    #[test]
    fn the_saved_file_says_how_it_fits_and_its_colour() {
        let w = saved_in(r##"{"path":"/a.jpg","fit":"center","color":"#1E2f30"}"##).unwrap();
        assert_eq!(w.all, Choice { path: "/a.jpg".into(), fit: Fitting::Center, color: [0x1e, 0x2f, 0x30] });
        // What it does not know fills, on black.
        let w = saved_in(r#"{"path":"/a.jpg","fit":"tile","color":"blue"}"#).unwrap();
        assert_eq!((w.all.fit, w.all.color), (Fitting::Fill, [0, 0, 0]));
        assert_eq!([Fitting::named("fit"), Fitting::named("color"), Fitting::named("")], [Fitting::Fit, Fitting::Color, Fitting::Fill]);
    }

    #[test]
    fn each_monitor_shows_its_own_only_with_a_wallpaper_per_monitor() {
        let text = |per: bool| {
            format!(r##"{{"path":"/all.jpg","fit":"fit","color":"#102030","perMonitor":{per},
                "monitors":{{"Dell U2720Q 1234":{{"path":"/dell.png"}},"BOE 0x0bca":{{"fit":"color","color":"#ffffff"}}}}}}"##)
        };
        let w = saved_in(&text(true)).unwrap();
        let (dell, boe, other) = ("Dell U2720Q 1234".to_owned(), "BOE 0x0bca".to_owned(), "LG 1".to_owned());
        // Its own picture, and the fit and colour of the choice for every output it leaves out.
        assert_eq!(w.of(Some(&dell)), &Choice { path: "/dell.png".into(), fit: Fitting::Fit, color: [0x10, 0x20, 0x30] });
        assert_eq!(w.of(Some(&boe)), &Choice { path: "/all.jpg".into(), fit: Fitting::Color, color: [255, 255, 255] });
        // A monitor with none of its own, and an output Display1 does not know.
        assert_eq!(w.of(Some(&other)), &w.all);
        assert_eq!(w.of(None), &w.all);
        // Off, every monitor shows the one for all: what each would show is kept, not shown.
        let w = saved_in(&text(false)).unwrap();
        assert!(w.monitors.is_empty());
        assert_eq!(w.of(Some(&dell)), &w.all);
    }

    #[test]
    fn each_transition_by_its_name_and_any_other_fades() {
        assert_eq!(Transition::named("none").effect(0), None);
        assert_eq!(Transition::named("grow").effect(0), Some(Effect::Grow));
        assert_eq!(Transition::named("wipe").effect(0), Some(Effect::Wipe));
        assert_eq!(Transition::named("wave").effect(0), Some(Effect::Wave));
        // The frozen Hyprland session's names, still in a file saved there.
        for name in ["fade", "simple", "center", "outer", "left", ""] {
            assert_eq!(Transition::named(name).effect(0), Some(Effect::Fade), "{name}");
        }
    }

    #[test]
    fn random_is_each_of_the_four_and_never_none() {
        let drawn: HashSet<_> = (0..8).filter_map(|d| Transition::named("random").effect(d)).collect();
        assert_eq!(drawn, Effect::ALL.into_iter().collect());
    }

    #[test]
    fn a_wipe_enters_from_the_side_reading_starts_on() {
        for locale in ["ar_EG.UTF-8", "he_IL", "fa", "ckb_IQ.UTF-8", "ur_PK@latin"] {
            assert!(reads_from_right(locale), "{locale}");
        }
        for locale in ["es_ES.UTF-8", "en_US", "C", "", "zh_CN.UTF-8", "pt-BR"] {
            assert!(!reads_from_right(locale), "{locale}");
        }
    }

    #[test]
    fn a_shape_starts_and_settles_gently() {
        assert_eq!((ease(0.0), ease(0.5), ease(1.0)), (0.0, 0.5, 1.0));
        assert!(ease(0.1) < 0.1 && ease(0.9) > 0.9);
        assert_eq!(ease(1.5), 1.0, "a late frame is the end");
    }

    /// A directory of this test's own under the build's, not the machine's temporary one.
    fn scratch(name: &str) -> PathBuf {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../target/wallpaper-tests").join(name);
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// A picture `w` by `h`: red on its left half, blue on its right, half transparent.
    fn picture(path: &Path, w: u32, h: u32) {
        let img = image::RgbaImage::from_fn(w, h, |x, _| if x < w / 2 { image::Rgba([255, 0, 0, 128]) } else { image::Rgba([0, 0, 255, 128]) });
        img.save(path).unwrap();
    }

    fn choice(path: &Path, fit: Fitting, color: [u8; 3]) -> Choice {
        Choice { path: path.to_owned(), fit, color }
    }

    /// The pixel at (x, y) of a `w` wide buffer, as blue, green, red, alpha.
    fn px(bytes: &[u8], w: usize, x: usize, y: usize) -> [u8; 4] {
        bytes[(y * w + x) * 4..][..4].try_into().unwrap()
    }

    #[test]
    fn a_picture_covers_the_output_keeping_its_middle_and_is_opaque() {
        let dir = scratch("cover");
        let file = dir.join("wide.png");
        // Four times as wide as the output is: the middle half is kept, a quarter cut each side.
        picture(&file, 400, 50);
        let bytes = decode(&choice(&file, Fitting::Fill, [0, 255, 0]), &dir.join("none.png"), (100, 50), 1.0).expect("decoded");
        assert_eq!(bytes.len(), 100 * 50 * 4);
        // The left is still red and the right blue, both opaque, and no colour shows.
        assert_eq!(px(&bytes, 100, 5, 25), [0, 0, 255, 255]);
        assert_eq!(px(&bytes, 100, 94, 25), [255, 0, 0, 255]);
    }

    #[test]
    fn a_fitted_picture_is_whole_with_the_colour_around_it() {
        let dir = scratch("fit");
        let file = dir.join("wide.png");
        // Twice as wide as tall on a square output: 100 by 50 in the middle, bands above and below.
        picture(&file, 400, 200);
        let bytes = decode(&choice(&file, Fitting::Fit, [0, 255, 0]), &dir.join("none.png"), (100, 100), 1.0).expect("decoded");
        assert_eq!(px(&bytes, 100, 50, 5), [0, 255, 0, 255], "the colour above");
        assert_eq!(px(&bytes, 100, 50, 94), [0, 255, 0, 255], "and below");
        // Both halves of the picture, over the colour (it is half transparent).
        assert_eq!(px(&bytes, 100, 2, 50)[2], 128, "red, from edge to edge");
        assert_eq!(px(&bytes, 100, 97, 50)[0], 128, "blue");
    }

    #[test]
    fn a_centred_picture_keeps_its_size_in_logical_pixels() {
        let dir = scratch("center");
        let file = dir.join("small.png");
        picture(&file, 20, 10);
        // At scale 2 it is 40 by 20 output pixels, in the middle of 100 by 100.
        let bytes = decode(&choice(&file, Fitting::Center, [0, 0, 0]), &dir.join("none.png"), (100, 100), 2.0).expect("decoded");
        assert_eq!(px(&bytes, 100, 29, 50), [0, 0, 0, 255], "the colour, left of it");
        assert_eq!(px(&bytes, 100, 31, 50)[2], 128, "its red half");
        assert_eq!(px(&bytes, 100, 68, 50)[0], 128, "its blue half");
        assert_eq!(px(&bytes, 100, 71, 50), [0, 0, 0, 255], "the colour, right of it");
        assert_eq!(px(&bytes, 100, 50, 38), [0, 0, 0, 255], "above it");
    }

    #[test]
    fn a_change_of_scale_alone_decodes_again_only_a_centred_picture() {
        let key = |fit| Key { choice: choice(Path::new("/nowhere/picture.png"), fit, [0, 0, 0]), written: None };
        assert_ne!(Target::new(key(Fitting::Center), (100, 100), 1.0), Target::new(key(Fitting::Center), (100, 100), 2.0));
        for fit in [Fitting::Fill, Fitting::Fit, Fitting::Color] {
            assert_eq!(Target::new(key(fit), (100, 100), 1.0), Target::new(key(fit), (100, 100), 2.0), "{fit:?}");
        }
    }

    #[test]
    fn a_colour_alone_reads_no_file() {
        let dir = scratch("color");
        let bytes = decode(&choice(&dir.join("gone.png"), Fitting::Color, [0x12, 0x34, 0x56]), &dir.join("none.png"), (8, 4), 1.0).expect("a colour");
        assert!(bytes.as_chunks::<4>().0.iter().all(|p| *p == [0x56, 0x34, 0x12, 255]));
        assert_eq!(color("#123456"), [0x12, 0x34, 0x56]);
        for bad in ["123456", "#12345", "#12345g", ""] {
            assert_eq!(color(bad), [0, 0, 0], "{bad}");
        }
    }

    #[test]
    fn a_file_that_cannot_be_read_shows_the_default_and_nothing_when_that_fails_too() {
        let dir = scratch("fallback");
        let default = dir.join("default.png");
        picture(&default, 20, 20);
        let broken = dir.join("broken.jpg");
        std::fs::write(&broken, b"not a picture").unwrap();
        for missing in [dir.join("gone.png"), broken] {
            let bytes = decode(&choice(&missing, Fitting::Fill, [0, 0, 0]), &default, (20, 20), 1.0).expect("the default");
            assert_eq!(&bytes[..4], [0, 0, 255, 255]);
            assert!(decode(&choice(&missing, Fitting::Fill, [0, 0, 0]), &dir.join("no-default.png"), (20, 20), 1.0).is_none());
        }
    }
}
