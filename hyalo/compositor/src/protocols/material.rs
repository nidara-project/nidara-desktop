//! nidara-material-v1: a surface declares its glass shapes and its blur; the renderer
//! (src/render/glass.rs) resolves them against the backdrop. Double-buffered on wl_surface.commit
//! through Smithay's cached state, so it lands with the buffer it describes.

use smithay::{
    reexports::wayland_server::{
        Client, DataInit, DisplayHandle, New, Resource, Weak, backend::ClientId,
        protocol::wl_surface::WlSurface,
    },
    backend::renderer::{
        element::Id,
        utils::{CommitCounter, DamageBag, DamageSnapshot},
    },
    utils::{Logical, Rectangle},
    wayland::{
        Dispatch2, GlobalDispatch2,
        compositor::{Cacheable, RectangleKind, RegionAttributes, get_region_attributes, with_states},
    },
};

use crate::{
    Hyalo,
    protocols::gen_material::{
        nidara_material_manager_v1::{self, NidaraMaterialManagerV1},
        nidara_material_v1::{self, NidaraMaterialV1},
    },
};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Shape {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    pub radius: f64,
    pub exponent: f64,
    /// The whole glass's opacity in this shape over the plain backdrop (1 from add_shape).
    pub opacity: f64,
    /// What of the shape may show, same coordinates: x, y, w, h. None = all of it.
    pub clip: Option<[f64; 4]>,
    /// A pointer spliced into one side (a tooltip's or a menu's), same coordinates.
    pub pointer: Option<Pointer>,
    /// The fusion group it belongs to (`set_fusion`): one silhouette with the group's others.
    pub fusion: Option<Fusion>,
    /// How the glass treats the backdrop under it (`set_tone`). None: as it is, blurred.
    pub tone: Option<Tone>,
    /// Its tone while its ink group's content is dark (`set_ink_tone`). None: `tone`.
    pub ink_tone: Option<Tone>,
    /// Its own blur (`set_shape_blur`). None: the surface's (`set_blur`).
    pub blur: Option<Blur>,
    /// The shadow it casts outside the surface's shapes (`set_shadow`). None: none.
    pub shadow: Option<ShadowLaw>,
    /// Its blur's strength at its top and bottom edges (`set_shape_grade`), 0..1. None: its
    /// whole blur everywhere.
    pub grade: Option<[f64; 2]>,
    /// How it answers its backdrop (`set_response`). None: it does not.
    pub response: Option<Response>,
    /// Its answer as it is shown now, r and c (0..1): filled when it is drawn (`presented`),
    /// from what was last measured under it, eased. None: not measured yet, or no response.
    pub answer: Option<[f64; 2]>,
}

/// How a shape answers its backdrop (`set_response`): r from the mean luminance under it, c from
/// how much that luminance varies, each a smoothstep between its two bounds, easing to a new value
/// over `settle_ms`; the shadow's gains by each.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Response {
    pub luma: [f64; 2],
    pub contrast: [f64; 2],
    pub shadow_white: f64,
    pub shadow_text: f64,
    pub settle_ms: u32,
}

impl Response {
    /// r and c for a backdrop of mean luminance `mean` and deviation `sigma`.
    pub fn answer(&self, mean: f64, sigma: f64) -> [f64; 2] {
        [smoothstep(self.luma, mean), smoothstep(self.contrast, sigma)]
    }

    /// How much its shadow's opacity is multiplied by, at `answer`.
    pub fn shadow_gain(&self, answer: [f64; 2]) -> f64 {
        (1.0 + self.shadow_white * answer[0] + self.shadow_text * answer[1]).max(0.0)
    }
}

/// GLSL's smoothstep between `edges`: 0 below the first, 1 above the second; a step where they meet.
fn smoothstep(edges: [f64; 2], x: f64) -> f64 {
    if edges[1] <= edges[0] {
        return if x < edges[0] { 0.0 } else { 1.0 };
    }
    let t = ((x - edges[0]) / (edges[1] - edges[0])).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// A state of the toned glass (`add_state_region`), surface-local logical px: a button's hover or
/// press. `wash` is straight sRGB with its opacity; `levels` (`set_state_levels`), when set, the
/// glass's own levels instead — lift then gain, per channel. When it is drawn (`presented`),
/// `tone` is the state as it shows, eased from the last one of the same `id`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StateRegion {
    pub id: u32,
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    pub radius: f64,
    pub wash: [f64; 4],
    pub levels: Option<[f64; 6]>,
    pub fade_ms: u32,
    /// [strength, lift rgb, gain rgb]: the toned glass colour c becomes
    /// mix(c, lift + (gain - lift) * c, strength) — `tone_of` before it is eased.
    pub tone: [f64; 7],
}

/// How much of the glass's own light and dark a colour asked at full strength keeps: over black
/// the glass is the colour this much darker, over white this much of the way lighter to white.
const TINT_DARKER: f64 = 0.2;
const TINT_LIGHTER: f64 = 0.1;

/// The tone a state asks for: with levels, those at full strength while it is on (a colour that
/// is exactly itself is levels too: its lift and its gain are one); without, a glass of its
/// colour, where what is behind still shows. A faint one (a hover) is as faint a change of it.
pub fn tone_of(wash: [f64; 4], levels: Option<[f64; 6]>) -> [f64; 7] {
    match levels {
        Some(l) => [if wash[3] > 0.0 { 1.0 } else { 0.0 }, l[0], l[1], l[2], l[3], l[4], l[5]],
        None => {
            let [r, g, b, a] = wash;
            let lift = |c: f64| c * (1.0 - TINT_DARKER * a);
            let gain = |c: f64| c + (1.0 - c) * TINT_LIGHTER * a;
            [a, lift(r), lift(g), lift(b), gain(r), gain(g), gain(b)]
        }
    }
}

impl StateRegion {
    /// A state region as declared, not yet eased.
    #[allow(clippy::too_many_arguments)]
    pub fn new(id: u32, x: f64, y: f64, w: f64, h: f64, radius: f64, wash: [f64; 4], levels: Option<[f64; 6]>, fade_ms: u32) -> Self {
        Self { id, x, y, w, h, radius, wash, levels, fade_ms, tone: tone_of(wash, levels) }
    }
}

/// Where the surface's buffer is ink (`add_ink_coverage`), surface-local logical px; `over`: the
/// colour it takes instead of the mix (a destructive button's feedback).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Coverage {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    pub over: Option<[f64; 4]>,
}

/// The shadow a shape casts (`set_shadow`): black, a gaussian of `blur` deviation, moved
/// `offset` down, only outside the surface's shapes; opacity and blur from their small values
/// (shorter side ≤ 64 logical px) to their large ones (≥ 160), the ramp of the tone's ambient
/// (render/glass_gl.rs `ToneGl::grown`). Logical px.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ShadowLaw {
    pub opacity: [f64; 2],
    pub blur: [f64; 2],
    pub offset: f64,
}

impl ShadowLaw {
    /// Its opacity and deviation (logical px) on a shape whose shorter side is `side`.
    pub fn at(&self, side: f64) -> (f64, f64) {
        let t = crate::render::glass_gl::ToneGl::grown(side);
        (self.opacity[0] + (self.opacity[1] - self.opacity[0]) * t, self.blur[0] + (self.blur[1] - self.blur[0]) * t)
    }
}

/// A blur: the kawase offset (logical px) and the number of passes (`set_blur`,
/// `set_shape_blur`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Blur {
    pub size: f64,
    pub passes: u32,
}

/// The blur of glass the compositor paints: the widest of the three it mixes per shape
/// (render/glass_gl.rs `BlurMix`, which says where the numbers come from). It is the glass's,
/// not the client's: `set_blur` and `set_shape_blur` blur only a surface whose glass its client
/// paints.
pub const GLASS_BLUR: Blur = Blur { size: 4.0, passes: 3 };

/// How the glass treats the blurred backdrop under a shape (`set_tone`), in this order, on the
/// sRGB-encoded colour: saturation about the Rec.709 luma; the luma l brought to
/// l·(1 − (1 − ceiling)·l); levels lift + (gain − lift)·v; the wash laid over; the ambient —
/// what surrounds the pane, blurred far wider, mapped by its own levels — lightening what is
/// darker than it, at `ambient` times how large the shape is (render/glass_gl.rs).
/// Each stage measured, input by input, on the reference's own glass (2026-10-11).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Tone {
    pub saturation: f64,
    pub ceiling: f64,
    pub lift: f64,
    pub gain: f64,
    pub wash: [f64; 4],
    pub ambient: f64,
    pub ambient_lift: f64,
    pub ambient_gain: f64,
}

impl Tone {
    /// This tone `t` of the way (0..1) to `other`, every stage (`set_response`).
    pub fn mix(&self, other: &Tone, t: f64) -> Tone {
        let m = |a: f64, b: f64| a + (b - a) * t;
        Tone {
            saturation: m(self.saturation, other.saturation),
            ceiling: m(self.ceiling, other.ceiling),
            lift: m(self.lift, other.lift),
            gain: m(self.gain, other.gain),
            wash: std::array::from_fn(|i| m(self.wash[i], other.wash[i])),
            ambient: m(self.ambient, other.ambient),
            ambient_lift: m(self.ambient_lift, other.ambient_lift),
            ambient_gain: m(self.ambient_gain, other.ambient_gain),
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn new(
        saturation: f64, ceiling: f64, lift: f64, gain: f64,
        wash: [f64; 4], ambient: f64, ambient_lift: f64, ambient_gain: f64,
    ) -> Self {
        Self {
            saturation: saturation.clamp(0.0, 4.0),
            ceiling: ceiling.clamp(0.0, 1.0),
            lift: lift.clamp(-1.0, 2.0),
            gain: gain.clamp(-1.0, 4.0),
            wash: [wash[0].clamp(0.0, 1.0), wash[1].clamp(0.0, 1.0), wash[2].clamp(0.0, 1.0), wash[3].clamp(0.0, 1.0)],
            ambient: ambient.clamp(0.0, 1.0),
            ambient_lift: ambient_lift.clamp(-1.0, 2.0),
            ambient_gain: ambient_gain.clamp(-1.0, 4.0),
        }
    }
}

/// A fusion group (`set_fusion`): its shapes are drawn as one pane of glass, the smooth union
/// of their outlines; two closer than `spacing` (logical px) are joined. `merge`
/// (`set_fusion_merge`, 0..1) takes that union towards the group's envelope, one shape.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Fusion {
    pub group: u32,
    pub spacing: f64,
    pub merge: f64,
}

/// A pointer from a shape's edge: its base centred on `base`, `width` wide, to `tip`; a
/// circular tip of `tip_radius`, a concave join of `base_radius` where it meets the edge.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pointer {
    pub base: [f64; 2],
    pub tip: [f64; 2],
    pub width: f64,
    pub tip_radius: f64,
    pub base_radius: f64,
}

/// Refractive glass: the compositor paints the whole glass (src/render/glass_gl.rs, the last pass).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Glass {
    pub refraction: f64,
    pub rim: f64,
}

/// Where content of one ink group sits, surface-local logical coordinates.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct InkBox {
    pub id: u32,
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

/// The ink measurement: WCAG luminance thresholds. A dark-ink shape takes its `ink_tone`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Ink {
    pub dark_above: f64,
    pub light_below: f64,
}

/// A fixed veil under the shapes whose centre lies inside it (add_veil_region), surface-local
/// logical coordinates; it may reach past the surface.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct VeilRegion {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    pub falloff: f64,
    pub veil: Veil,
}

/// A fixed veil's opacity, even under its region, and the shape of its fall-off outside it,
/// `(1 − d/falloff)^exponent`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Veil {
    pub strength: f64,
    pub exponent: f64,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct MaterialState {
    pub shapes: Vec<Shape>,
    pub blur_size: f64,
    pub blur_passes: u32,
    pub glass: Option<Glass>,
    pub ink_boxes: Vec<InkBox>,
    pub ink: Option<Ink>,
    /// each shape's refraction is at least this fraction of its shorter side.
    pub lensing: f64,
    /// The fixed veils the shapes inside them lie on.
    pub veil_regions: Vec<VeilRegion>,
    /// What `set_fusion` last said: the group the next shapes join.
    pub fusing: Option<Fusion>,
    /// What `set_tone` and `set_ink_tone` last said: the tones the next shapes take.
    pub toning: Option<Tone>,
    pub ink_toning: Option<Tone>,
    /// What `set_shape_blur` last said: the blur the next shapes take.
    pub blurring: Option<Blur>,
    /// What `set_shadow` last said: the shadow the next shapes cast.
    pub shadowing: Option<ShadowLaw>,
    /// What `set_shape_grade` last said: how the next shapes' blur is graded.
    pub grading: Option<[f64; 2]>,
    /// `set_drawn_region`: where the surface's content is drawn, surface-local logical
    /// rectangles that do not overlap. None: the whole surface.
    pub drawn: Option<Vec<Rectangle<i32, Logical>>>,
    /// `set_window_background`: the window's background colour, sRGB 0..1, opaque. Not glass:
    /// drawn with the window (render/decor.rs) at the windows' opacity (toolkit/PHASE1.md D6).
    pub window_background: Option<[f64; 3]>,
    /// `set_window_background_level`: the level the app asked for; None: the user's.
    pub window_background_level: Option<crate::config::BackgroundLevel>,
    /// `set_background_fade`: the window's background over this surface, strength at its
    /// top and bottom edges, 0..1 (render/fade.rs). None: no fade.
    pub background_fade: Option<[f64; 2]>,
    /// What `set_response` last said: how the next shapes answer their backdrop.
    pub responding: Option<Response>,
    /// The washes over the glass (`add_state_region`).
    pub state_regions: Vec<StateRegion>,
    /// The inks the coverage is drawn in (`set_ink_colors`): over a dark backdrop, over a light
    /// one. None: the coverage is drawn as the client painted it.
    pub ink_colors: Option<[[f64; 4]; 2]>,
    /// Where the buffer is ink (`add_ink_coverage`), rectangles that do not overlap.
    pub coverage: Vec<Coverage>,
}

impl MaterialState {
    /// How far a shape's edge displaces the backdrop, logical px: the glass's refraction, or
    /// `lensing` of its shorter side where that is more. 0 without the compositor's glass.
    pub fn refraction_of(&self, s: &Shape) -> f64 {
        self.glass.map_or(0.0, |g| g.refraction.max(self.lensing * s.w.min(s.h)))
    }

    /// The blur a shape is resolved with: the glass's where the compositor paints it
    /// (`GLASS_BLUR`, mixed per shape by its size); else its own (`set_shape_blur`), else the
    /// surface's.
    pub fn blur_of(&self, s: &Shape) -> Blur {
        if self.glass.is_some() {
            return GLASS_BLUR;
        }
        s.blur.unwrap_or(Blur { size: self.blur_size, passes: self.blur_passes })
    }
}

/// One fixed veil (add_veil_region): its core (surface-local logical px), how far it falls
/// outside, and the shapes that lie on it.
#[derive(Debug, Clone, PartialEq)]
pub struct VeilUnit {
    /// The region's index.
    pub key: u32,
    pub core: [f64; 4],
    pub falloff: f64,
    pub veil: Veil,
    /// Indices into `MaterialState::shapes`.
    pub members: Vec<usize>,
}

impl MaterialState {
    /// The veils this material casts: one per region that holds a shape (by its centre).
    /// Nothing without the compositor's glass.
    pub fn veil_units(&self) -> Vec<VeilUnit> {
        if self.glass.is_none() {
            return Vec::new();
        }
        let mut units: Vec<VeilUnit> = self
            .veil_regions
            .iter()
            .enumerate()
            .map(|(i, r)| VeilUnit { key: i as u32, core: [r.x, r.y, r.w, r.h], falloff: r.falloff, veil: r.veil, members: Vec::new() })
            .collect();
        for (i, s) in self.shapes.iter().enumerate() {
            let (cx, cy) = (s.x + s.w / 2.0, s.y + s.h / 2.0);
            if let Some(u) = units.iter_mut().find(|u| {
                cx >= u.core[0] && cx < u.core[0] + u.core[2] && cy >= u.core[1] && cy < u.core[1] + u.core[3]
            }) {
                u.members.push(i);
            }
        }
        units.retain(|u| !u.members.is_empty());
        units
    }
}

impl MaterialState {
    /// The ink `c` is drawn in, straight sRGB with its alpha: its override, else the inks mixed
    /// by the answer of the topmost answering shape under its centre (the first answering shape
    /// where none is under it; r 0 before anything was measured). None without inks.
    pub fn ink_of(&self, c: &Coverage) -> Option<[f64; 4]> {
        if let Some(o) = c.over {
            return Some(o);
        }
        let [light, dark] = self.ink_colors?;
        let (cx, cy) = (c.x + c.w / 2.0, c.y + c.h / 2.0);
        let answering = || self.shapes.iter().filter(|s| s.response.is_some());
        let under = answering().rev().find(|s| cx >= s.x && cx < s.x + s.w && cy >= s.y && cy < s.y + s.h);
        let r = under.or_else(|| answering().next()).and_then(|s| s.answer).map_or(0.0, |a| a[0]);
        Some(std::array::from_fn(|i| light[i] + (dark[i] - light[i]) * r))
    }
}

/// A value easing from `from` to `to` over `ms` from `start`, linearly in time.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Ease<const N: usize> {
    from: [f64; N],
    to: [f64; N],
    start: std::time::Instant,
    ms: u32,
}

impl<const N: usize> Ease<N> {
    fn at_once(v: [f64; N], now: std::time::Instant) -> Self {
        Self { from: v, to: v, start: now, ms: 0 }
    }

    fn at(&self, now: std::time::Instant) -> [f64; N] {
        let t = if self.ms == 0 {
            1.0
        } else {
            (now.saturating_duration_since(self.start).as_secs_f64() * 1000.0 / self.ms as f64).clamp(0.0, 1.0)
        };
        std::array::from_fn(|i| self.from[i] + (self.to[i] - self.from[i]) * t)
    }

    fn settled(&self, now: std::time::Instant) -> bool {
        self.ms == 0 || now.saturating_duration_since(self.start).as_secs_f64() * 1000.0 >= self.ms as f64
    }

    /// Towards `to` from where it is `now`, over `ms`.
    fn retarget(&mut self, to: [f64; N], ms: u32, now: std::time::Instant) {
        if self.to != to {
            *self = Self { from: self.at(now), to, start: now, ms };
        }
    }
}

/// An answer moves on only past this: a measurement's noise does not restart its easing.
const ANSWER_STEP: f64 = 1.0 / 512.0;

/// What a material shows over time (`set_response`, `add_state_region`): each answering shape's
/// answer and each state region's wash, eased. Shared by a client's material and the glass Hyalo
/// paints itself (render/controls.rs).
#[derive(Debug, Clone, Default)]
pub struct Presenting {
    /// By the shape's index.
    answers: std::collections::BTreeMap<usize, Ease<2>>,
    /// By the region's id.
    washes: std::collections::BTreeMap<u32, Ease<7>>,
    /// What was last drawn, to move the commit when that changes.
    shown: Vec<u64>,
}

impl Presenting {
    /// A measurement under shape `index`: its mean luminance and its deviation. Its first answer
    /// is taken at once (a pane appearing does not fade in from a dark backdrop it never had);
    /// after it, it eases over the response's `settle_ms`. Whether anything changed.
    pub fn measured(&mut self, index: usize, response: &Response, mean: f64, sigma: f64, now: std::time::Instant) -> bool {
        let to = response.answer(mean, sigma);
        match self.answers.get_mut(&index) {
            None => {
                self.answers.insert(index, Ease::at_once(to, now));
                true
            }
            Some(e) if (e.to[0] - to[0]).abs() > ANSWER_STEP || (e.to[1] - to[1]).abs() > ANSWER_STEP => {
                e.retarget(to, response.settle_ms, now);
                true
            }
            Some(_) => false,
        }
    }

    /// A state committed: each region's tone eases from what it showed over its `fade_ms`; a new
    /// id shows its tone at once, an id gone is forgotten. A state turning off keeps the levels it
    /// had while its strength fades. Answers of shapes no longer answering are forgotten too.
    pub fn committed(&mut self, state: &MaterialState, now: std::time::Instant) {
        let mut washes = std::collections::BTreeMap::new();
        for r in &state.state_regions {
            let mut to = tone_of(r.wash, r.levels);
            let e = match self.washes.remove(&r.id) {
                Some(mut e) => {
                    if to[0] == 0.0 {
                        to[1..].copy_from_slice(&e.to[1..]);
                    }
                    e.retarget(to, r.fade_ms, now);
                    e
                }
                None => Ease::at_once(to, now),
            };
            washes.insert(r.id, e);
        }
        self.washes = washes;
        self.answers.retain(|&i, _| state.shapes.get(i).is_some_and(|s| s.response.is_some()));
    }

    /// `state` as it shows at `now`: the answers and washes filled in. Whether it is still easing
    /// (another frame is due), and whether it shows differently than when last asked.
    pub fn present(&mut self, state: &mut MaterialState, now: std::time::Instant) -> (bool, bool) {
        let mut easing = false;
        let mut shown = Vec::new();
        for (i, s) in state.shapes.iter_mut().enumerate() {
            if s.response.is_none() {
                continue;
            }
            s.answer = self.answers.get(&i).map(|e| {
                easing |= !e.settled(now);
                e.at(now)
            });
            shown.extend(s.answer.iter().flatten().map(|v| v.to_bits()));
        }
        for r in &mut state.state_regions {
            if let Some(e) = self.washes.get(&r.id) {
                easing |= !e.settled(now);
                r.tone = e.at(now);
            }
            shown.extend(r.tone.iter().map(|v| v.to_bits()));
        }
        let changed = shown != self.shown;
        self.shown = shown;
        (easing, changed)
    }
}

impl Presenting {
    /// What it shows at `now`, for `msg windows` (a check waits on `settled` instead of a sleep):
    /// each answering shape of `state` — measured or not yet — and each wash.
    pub fn info(&self, state: &MaterialState, revision: u64, now: std::time::Instant) -> crate::ipc::AnswersInfo {
        let shapes = state
            .shapes
            .iter()
            .enumerate()
            .filter_map(|(i, s)| {
                let response = s.response?;
                let e = self.answers.get(&i);
                let [r, c] = e.map_or([0.0, 0.0], |e| e.at(now));
                Some(crate::ipc::ShapeAnswerInfo {
                    shape: i,
                    measured: e.is_some(),
                    r,
                    c,
                    settled: e.is_none_or(|e| e.settled(now)),
                    shadow_gain: response.shadow_gain([r, c]),
                })
            })
            .collect();
        let washes = state
            .state_regions
            .iter()
            .map(|reg| {
                let e = self.washes.get(&reg.id);
                let t = e.map_or(reg.tone, |e| e.at(now));
                crate::ipc::WashInfo {
                    id: reg.id,
                    strength: t[0],
                    lift: [t[1], t[2], t[3]],
                    gain: [t[4], t[5], t[6]],
                    settled: e.is_none_or(|e| e.settled(now)),
                }
            })
            .collect();
        crate::ipc::AnswersInfo { revision, shapes, washes }
    }
}

/// What a surface's material shows at `now` (`Presenting::info`), for a walk that already holds
/// its states. None when it answers nothing and has no washes.
pub fn answers_info(states: &smithay::wayland::compositor::SurfaceData, now: std::time::Instant) -> Option<crate::ipc::AnswersInfo> {
    let current = states.data_map.get::<std::sync::Mutex<Current>>()?.lock().unwrap();
    let info = current.presenting.info(&current.state, current.revision, now);
    (!info.shapes.is_empty() || !info.washes.is_empty()).then_some(info)
}

thread_local! {
    /// Something drawn is still easing (`Presenting::present`): the backend draws another frame.
    static EASING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Whether anything drawn since the last call is still easing.
pub fn take_easing() -> bool {
    EASING.with(|e| e.replace(false))
}

pub(crate) fn mark_easing() {
    EASING.with(|e| e.set(true));
}

impl Cacheable for MaterialState {
    fn commit(&mut self, _dh: &DisplayHandle) -> Self {
        self.clone()
    }
    fn merge_into(self, into: &mut Self, _dh: &DisplayHandle) {
        *into = self;
    }
}

/// What the renderer reads: the material a surface has right now, and a counter that moves
/// whenever it changes (the damage tracker redraws a glass whose counter moved).
#[derive(Debug, Clone, Default)]
pub struct Current {
    pub state: MaterialState,
    pub commit: CommitCounter,
    /// The ink groups whose content is dark now (the hysteresis' memory). A group no longer
    /// declared keeps its decision, as the client does: a panel reopened starts as it closed.
    pub dark_ink: std::collections::BTreeSet<u32>,
    /// The darkest point last measured under each ink group: a new rule (set_ink) is applied to
    /// it at once, as the backdrop under a still surface is not measured again (the bar's ink
    /// following the mode, 2026-10-09: it turned only when something moved behind it).
    pub ink_darkest: std::collections::BTreeMap<u32, f64>,
    /// The answers and washes as they ease (`set_response`, `add_state_region`).
    pub presenting: Presenting,
    /// Every state taken in, changed or not (`msg windows`' `revision`).
    pub revision: u64,
}

/// The surface's material object, for the ink event.
struct MaterialResource(std::sync::Mutex<Option<NidaraMaterialV1>>);

/// Groups the client has declared at most this many of are remembered; past it the memory
/// starts again (a shell does not declare thousands; a misbehaving client cannot grow it).
const MAX_INK_GROUPS: usize = 256;

/// The ink rule with its hysteresis: a group whose darkest point under its content is `darkest`
/// turns dark only above `dark_above`, and light again only below `light_below`. None: no change.
pub(crate) fn next_ink(dark: bool, darkest: f64, ink: &Ink) -> Option<bool> {
    if !dark && darkest > ink.dark_above {
        Some(true)
    } else if dark && darkest < ink.light_below {
        Some(false)
    } else {
        None
    }
}

/// A measurement came back (render/glass_gl.rs): the darkest WCAG luminance under each ink
/// group's boxes. Applies the hysteresis, tells the client what changed, and returns whether
/// the glass must be redrawn (a shape's tint follows its group's ink).
pub fn ink_measured(surface: &WlSurface, darkest: &[(u32, f32)]) -> bool {
    with_states(surface, |states| {
        let Some(current) = states.data_map.get::<std::sync::Mutex<Current>>() else { return false };
        let mut current = current.lock().unwrap();
        if current.ink_darkest.len() > MAX_INK_GROUPS {
            current.ink_darkest.clear();
        }
        for &(id, l) in darkest {
            current.ink_darkest.insert(id, l as f64);
        }
        let Some(ink) = current.state.ink else { return false };
        let changed = apply_ink(&mut current, darkest.iter().map(|&(id, l)| (id, l as f64)), &ink);
        drop(current);
        send_ink(states, changed)
    })
}

/// The rule applied to these measurements: what changed, recorded in `current` (its counter
/// moved, as a shape's tint follows its group's ink).
fn apply_ink(current: &mut Current, darkest: impl Iterator<Item = (u32, f64)>, ink: &Ink) -> Vec<(u32, bool)> {
    let changed: Vec<(u32, bool)> = darkest
        .filter_map(|(id, l)| next_ink(current.dark_ink.contains(&id), l, ink).map(|dark| (id, dark)))
        .collect();
    if changed.is_empty() {
        return changed;
    }
    if current.dark_ink.len() > MAX_INK_GROUPS {
        current.dark_ink.clear();
    }
    for &(id, dark) in &changed {
        if dark {
            current.dark_ink.insert(id);
        } else {
            current.dark_ink.remove(&id);
        }
    }
    current.commit.increment();
    changed
}

/// Tells the client what changed; whether anything did (the glass must be redrawn).
fn send_ink(states: &smithay::wayland::compositor::SurfaceData, changed: Vec<(u32, bool)>) -> bool {
    if changed.is_empty() {
        return false;
    }
    // The protocol is v1 and stays v1 (additions go inside it): the event is in v1, so no
    // version test. A `>= 3` left from before that rule sent it to nobody, while the glass
    // still wore the light veil — white text on a white veil.
    if let Some(res) = states.data_map.get::<MaterialResource>()
        && let Some(res) = res.0.lock().unwrap().as_ref()
    {
        for (id, dark) in changed {
            res.ink(id, dark as u32);
        }
    }
    true
}

/// A measurement of the answering shapes came back (render/glass_gl.rs): per shape index, the
/// mean luminance under it and its deviation. Whether the glass must be redrawn.
pub fn response_measured(surface: &WlSurface, measured: &[(usize, f32, f32)]) -> bool {
    with_states(surface, |states| {
        let Some(current) = states.data_map.get::<std::sync::Mutex<Current>>() else { return false };
        let mut current = current.lock().unwrap();
        let now = std::time::Instant::now();
        let Current { state, presenting, .. } = &mut *current;
        let mut changed = false;
        for &(i, mean, sigma) in measured {
            if let Some(r) = state.shapes.get(i).and_then(|s| s.response) {
                changed |= presenting.measured(i, &r, mean as f64, sigma as f64, now);
            }
        }
        changed
    })
}

/// The material `surface` shows at `when`, as `current` — its answers and washes eased to then
/// (`Presenting`); its commit moves when what it shows does.
pub fn presented(surface: &WlSurface, when: std::time::Instant) -> Option<Current> {
    with_states(surface, |states| {
        let mut current = states.data_map.get::<std::sync::Mutex<Current>>()?.lock().unwrap();
        if !current.state.shapes.iter().any(|s| current.state.blur_of(s).passes > 0) {
            return None;
        }
        let mut state = current.state.clone();
        let (easing, changed) = current.presenting.present(&mut state, when);
        if easing {
            mark_easing();
        }
        if changed {
            current.commit.increment();
        }
        Some(Current { state, ..current.clone() })
    })
}

/// Called after every surface commit: keeps `Current` in step with the committed state.
pub fn on_commit(surface: &WlSurface) {
    with_states(surface, |states| {
        if !states.cached_state.has::<MaterialState>() {
            return;
        }
        let committed = states.cached_state.get::<MaterialState>().current().clone();
        let current = states.data_map.get_or_insert(|| std::sync::Mutex::new(Current::default()));
        let mut current = current.lock().unwrap();
        current.revision += 1;
        if committed.ink.is_none() {
            // clear_ink: every group is light again, on both ends.
            current.dark_ink.clear();
        }
        if current.state.drawn != committed.drawn {
            let drawn = states.data_map.get_or_insert_threadsafe(|| std::sync::Mutex::new(DrawnState::default()));
            drawn.lock().unwrap().changed(current.state.drawn.as_deref(), committed.drawn.as_deref());
        }
        // The glass's counter moves only when the glass changed: a dock that re-declares its
        // drawn region on every frame of a hover does not redraw its glass for it.
        let not_glass = |m: &MaterialState| MaterialState { drawn: None, window_background: None, window_background_level: None, ..m.clone() };
        let glass_changed = not_glass(&current.state) != not_glass(&committed);
        // A new ink rule meets the last measurement now: nothing measures a still backdrop again.
        let new_rule = committed.ink.filter(|i| current.state.ink.as_ref() != Some(i));
        if current.state != committed {
            current.state = committed;
            if glass_changed {
                current.commit.increment();
            }
            let Current { state, presenting, .. } = &mut *current;
            presenting.committed(state, std::time::Instant::now());
        }
        if let Some(ink) = new_rule {
            let darkest: Vec<(u32, f64)> = current.ink_darkest.iter().map(|(&id, &l)| (id, l)).collect();
            let changed = apply_ink(&mut current, darkest.into_iter(), &ink);
            drop(current);
            send_ink(states, changed);
        }
    });
}

/// Past this many rectangles a drawn region is taken as its bounding box: generous, never short.
const MAX_DRAWN_RECTS: usize = 64;

/// A wl_region as rectangles that do not overlap, in its own order of adds and subtracts.
fn flatten(region: &RegionAttributes) -> Vec<Rectangle<i32, Logical>> {
    let mut out: Vec<Rectangle<i32, Logical>> = Vec::new();
    for (kind, r) in &region.rects {
        match kind {
            RectangleKind::Add => {
                let new = r.subtract_rects(out.iter().copied());
                out.extend(new);
            }
            RectangleKind::Subtract => out = Rectangle::subtract_rects_many(out, [*r]),
        }
        out.retain(|r| !r.is_empty());
    }
    if out.len() > MAX_DRAWN_RECTS {
        let bbox = out.iter().copied().reduce(|a, b| a.merge(b)).unwrap_or_default();
        out = vec![bbox];
    }
    out
}

/// The whole surface, for a damage that involves "no region": the renderer cuts it to the
/// surface (render/drawn.rs).
fn whole() -> Rectangle<i32, Logical> {
    Rectangle::from_size((1 << 20, 1 << 20).into())
}

/// A surface's drawn region over time: what changed, so the renderer repaints where content
/// appeared or went (render/drawn.rs) — the client's buffer need not have changed there.
pub struct DrawnState {
    changes: DamageBag<i32, Logical>,
    id: Id,
}

impl Default for DrawnState {
    fn default() -> Self {
        Self { changes: DamageBag::new(16), id: Id::new() }
    }
}

impl DrawnState {
    /// The region went from `old` to `new`: both repaint (what appeared and what went).
    fn changed(&mut self, old: Option<&[Rectangle<i32, Logical>]>, new: Option<&[Rectangle<i32, Logical>]>) {
        let side = |r: Option<&[Rectangle<i32, Logical>]>| r.map_or_else(|| vec![whole()], <[_]>::to_vec);
        let (old, new) = (side(old), side(new));
        // What is in one and not the other: content shown on one side only.
        let mut damage = Rectangle::subtract_rects_many(old.iter().copied(), new.iter().copied());
        damage.extend(Rectangle::subtract_rects_many(new.iter().copied(), old.iter().copied()));
        if damage.is_empty() {
            return;
        }
        self.changes.add(damage);
    }
}

/// What the renderer reads of a surface's drawn region (render/drawn.rs).
pub struct Drawn {
    /// Surface-local logical; None = the whole surface.
    pub rects: Option<Vec<Rectangle<i32, Logical>>>,
    /// Where the region changed, for the element that repaints it.
    pub changes: DamageSnapshot<i32, Logical>,
    pub id: Id,
}

/// The drawn region of a surface that has ever declared one. None for every other surface:
/// drawn whole, nothing to track.
pub fn drawn(surface: &WlSurface) -> Option<Drawn> {
    with_states(surface, |states| {
        let state = states.data_map.get::<std::sync::Mutex<DrawnState>>()?.lock().unwrap();
        let rects = states.data_map.get::<std::sync::Mutex<Current>>().and_then(|c| c.lock().unwrap().state.drawn.clone());
        Some(Drawn { rects, changes: state.changes.snapshot(), id: state.id.clone() })
    })
}

/// The material a surface has right now, if it has one worth resolving.
/// How many of the shapes committed on a surface have a blur — `current`'s test, for a walk that
/// already holds the surface's states.
pub fn glass_shapes(states: &smithay::wayland::compositor::SurfaceData) -> usize {
    states.data_map.get::<std::sync::Mutex<Current>>().map_or(0, |c| {
        let m = &c.lock().unwrap().state;
        m.shapes.iter().filter(|s| m.blur_of(s).passes > 0).count()
    })
}

/// The state `surface` committed, glass or not (its ink coverage needs no glass).
pub fn current_state(surface: &WlSurface) -> Option<MaterialState> {
    with_states(surface, |states| Some(states.data_map.get::<std::sync::Mutex<Current>>()?.lock().unwrap().state.clone()))
}

/// Whether a surface (its `states`, for a walk that already holds them) declared ink coverage
/// with something to draw it in.
pub fn has_coverage(states: &smithay::wayland::compositor::SurfaceData) -> bool {
    states.data_map.get::<std::sync::Mutex<Current>>().is_some_and(|c| {
        let m = &c.lock().unwrap().state;
        !m.coverage.is_empty() && (m.ink_colors.is_some() || m.coverage.iter().any(|c| c.over.is_some()))
    })
}

pub fn current(surface: &WlSurface) -> Option<Current> {
    with_states(surface, |states| {
        let current = states.data_map.get::<std::sync::Mutex<Current>>()?.lock().unwrap().clone();
        let m = &current.state;
        (m.shapes.iter().any(|s| m.blur_of(s).passes > 0)).then_some(current)
    })
}

/// The background colour `surface` declared for its window (`set_window_background`), if any,
/// and the level it asked for (`set_window_background_level`; None: the user's).
pub fn window_background(surface: &WlSurface) -> Option<([f64; 3], Option<crate::config::BackgroundLevel>)> {
    with_states(surface, |states| {
        let current = states.data_map.get::<std::sync::Mutex<Current>>()?.lock().unwrap();
        current.state.window_background.map(|c| (c, current.state.window_background_level))
    })
}

/// The fade of the window's background `states`' surface asked for (`set_background_fade`).
pub fn background_fade(states: &smithay::wayland::compositor::SurfaceData) -> Option<[f64; 2]> {
    states.data_map.get::<std::sync::Mutex<Current>>()?.lock().unwrap().state.background_fade
}

pub struct MaterialGlobal;
pub struct MaterialData(Weak<WlSurface>);

pub fn init(dh: &DisplayHandle) {
    dh.create_global::<Hyalo, NidaraMaterialManagerV1, _>(1, MaterialGlobal);
}

impl GlobalDispatch2<NidaraMaterialManagerV1, Hyalo> for MaterialGlobal {
    fn bind(
        &self,
        _state: &mut Hyalo,
        _dh: &DisplayHandle,
        _client: &Client,
        resource: New<NidaraMaterialManagerV1>,
        data_init: &mut DataInit<'_, Hyalo>,
    ) {
        data_init.init(resource, MaterialGlobal);
    }

    /// Not for a sandboxed client (sandbox.rs).
    fn can_view(&self, client: &Client) -> bool {
        crate::sandbox::unrestricted(client)
    }
}

impl Dispatch2<NidaraMaterialManagerV1, Hyalo> for MaterialGlobal {
    fn request(
        &self,
        _state: &mut Hyalo,
        _client: &Client,
        _resource: &NidaraMaterialManagerV1,
        request: nidara_material_manager_v1::Request,
        _dh: &DisplayHandle,
        data_init: &mut DataInit<'_, Hyalo>,
    ) {
        if let nidara_material_manager_v1::Request::GetMaterial { id, surface } = request {
            let res = data_init.init(id, MaterialData(surface.downgrade()));
            with_states(&surface, |states| {
                let slot = states.data_map.get_or_insert_threadsafe(|| MaterialResource(Default::default()));
                *slot.0.lock().unwrap() = Some(res);
            });
        }
    }
}

impl MaterialData {
    fn pending<R>(&self, f: impl FnOnce(&mut MaterialState) -> R) -> Option<R> {
        let surface = self.0.upgrade().ok()?;
        Some(with_states(&surface, |states| f(states.cached_state.get::<MaterialState>().pending())))
    }
}

impl Dispatch2<NidaraMaterialV1, Hyalo> for MaterialData {
    fn request(
        &self,
        _state: &mut Hyalo,
        _client: &Client,
        resource: &NidaraMaterialV1,
        request: nidara_material_v1::Request,
        _dh: &DisplayHandle,
        _data_init: &mut DataInit<'_, Hyalo>,
    ) {
        use nidara_material_v1::Request;
        match request {
            Request::ClearShapes => {
                self.pending(|m| {
                    m.shapes.clear();
                    m.ink_boxes.clear();
                    m.veil_regions.clear();
                    m.fusing = None;
                    m.toning = None;
                    m.ink_toning = None;
                    m.blurring = None;
                    m.shadowing = None;
                    m.grading = None;
                    m.responding = None;
                    m.state_regions.clear();
                    m.ink_colors = None;
                    m.coverage.clear();
                });
            }
            Request::AddShape { x, y, width, height, corner_radius, exponent } => {
                self.pending(|m| {
                    m.shapes.push(Shape {
                        x, y, w: width, h: height, radius: corner_radius, exponent, opacity: 1.0, clip: None,
                        pointer: None, fusion: m.fusing,
                        tone: m.toning, ink_tone: m.ink_toning, blur: m.blurring, shadow: m.shadowing, grade: m.grading,
                        response: m.responding, answer: None,
                    })
                });
            }
            Request::AddShapeClipped {
                x, y, width, height, corner_radius, exponent, opacity,
                clip_x, clip_y, clip_width, clip_height,
            } => {
                let opacity = opacity.clamp(0.0, 1.0);
                let clip = (clip_width > 0.0 && clip_height > 0.0).then_some([clip_x, clip_y, clip_width, clip_height]);
                // A shape faded out entirely, or clipped away, is no shape: nothing to blur for it.
                let shows = clip.is_none_or(|c| {
                    c[0] < x + width && x < c[0] + c[2] && c[1] < y + height && y < c[1] + c[3]
                });
                if opacity > 0.0 && shows {
                    self.pending(|m| {
                        m.shapes.push(Shape {
                            x, y, w: width, h: height, radius: corner_radius, exponent, opacity, clip, pointer: None,
                            fusion: m.fusing, tone: m.toning, ink_tone: m.ink_toning, blur: m.blurring, shadow: m.shadowing, grade: m.grading,
                        response: m.responding, answer: None,
                        })
                    });
                }
            }
            Request::AddShapePointed {
                x, y, width, height, corner_radius, exponent, opacity,
                clip_x, clip_y, clip_width, clip_height,
                base_x, base_y, tip_x, tip_y, pointer_width, tip_radius, base_radius,
            } => {
                let opacity = opacity.clamp(0.0, 1.0);
                let clip = (clip_width > 0.0 && clip_height > 0.0).then_some([clip_x, clip_y, clip_width, clip_height]);
                let pointer = (pointer_width > 0.0 && (tip_x - base_x).hypot(tip_y - base_y) > 0.0).then_some(Pointer {
                    base: [base_x, base_y],
                    tip: [tip_x, tip_y],
                    width: pointer_width,
                    tip_radius: tip_radius.max(0.0),
                    base_radius: base_radius.max(0.0),
                });
                if opacity > 0.0 {
                    self.pending(|m| {
                        // A pointer's join is its own union: it fuses with nothing else.
                        m.shapes.push(Shape {
                            x, y, w: width, h: height, radius: corner_radius, exponent, opacity, clip, pointer,
                            fusion: if pointer.is_some() { None } else { m.fusing },
                            tone: m.toning, ink_tone: m.ink_toning, blur: m.blurring, shadow: m.shadowing, grade: m.grading,
                        response: m.responding, answer: None,
                        })
                    });
                }
            }
            Request::SetFusion { group, spacing } => {
                self.pending(|m| {
                    m.fusing = (group != 0 && spacing > 0.0).then_some(Fusion { group, spacing, merge: 0.0 });
                });
            }
            Request::SetFusionMerge { merge } => {
                self.pending(|m| {
                    if let Some(f) = m.fusing.as_mut() {
                        f.merge = merge.clamp(0.0, 1.0);
                    }
                });
            }
            Request::SetBlur { size, passes } => {
                self.pending(|m| {
                    m.blur_size = size;
                    m.blur_passes = passes.min(8);
                });
            }
            Request::SetShapeBlur { size, passes } => {
                self.pending(|m| m.blurring = (passes > 0).then_some(Blur { size: size.max(0.0), passes: passes.min(8) }));
            }
            // The tint's arguments are inert since set_tone (the protocol stays v1).
            Request::SetGlass { refraction, rim, .. } => {
                self.pending(|m| m.glass = Some(Glass { refraction, rim }));
            }
            Request::SetTone {
                saturation, ceiling, lift, gain, wash_r, wash_g, wash_b, wash_a, ambient, ambient_lift, ambient_gain,
            } => {
                let tone = Tone::new(saturation, ceiling, lift, gain, [wash_r, wash_g, wash_b, wash_a], ambient, ambient_lift, ambient_gain);
                self.pending(|m| {
                    m.toning = Some(tone);
                    m.ink_toning = None;
                });
            }
            Request::SetInkTone {
                saturation, ceiling, lift, gain, wash_r, wash_g, wash_b, wash_a, ambient, ambient_lift, ambient_gain,
            } => {
                let tone = Tone::new(saturation, ceiling, lift, gain, [wash_r, wash_g, wash_b, wash_a], ambient, ambient_lift, ambient_gain);
                self.pending(|m| m.ink_toning = Some(tone));
            }
            Request::SetShadow { opacity_small, opacity_large, blur_small, blur_large, offset } => {
                let law = ShadowLaw {
                    opacity: [opacity_small.clamp(0.0, 1.0), opacity_large.clamp(0.0, 1.0)],
                    blur: [blur_small.clamp(0.0, 200.0), blur_large.clamp(0.0, 200.0)],
                    offset: offset.clamp(-200.0, 200.0),
                };
                self.pending(|m| m.shadowing = (law.opacity[0] > 0.0 || law.opacity[1] > 0.0).then_some(law));
            }
            Request::SetShapeGrade { top, bottom } => {
                let (top, bottom) = (top.clamp(0.0, 1.0), bottom.clamp(0.0, 1.0));
                self.pending(|m| m.grading = (top < 1.0 || bottom < 1.0).then_some([top, bottom]));
            }
            Request::SetLensing { size_fraction } => {
                self.pending(|m| m.lensing = size_fraction.clamp(0.0, 1.0));
            }
            Request::SetWindowBackground { r, g, b } => {
                self.pending(|m| m.window_background = Some([r.clamp(0.0, 1.0), g.clamp(0.0, 1.0), b.clamp(0.0, 1.0)]));
            }
            Request::SetBackgroundFade { top, bottom } => {
                let (top, bottom) = (top.clamp(0.0, 1.0), bottom.clamp(0.0, 1.0));
                self.pending(|m| m.background_fade = (top > 0.0 || bottom > 0.0).then_some([top, bottom]));
            }
            Request::UnsetWindowBackground => {
                self.pending(|m| m.window_background = None);
            }
            Request::SetWindowBackgroundLevel { level } => {
                use crate::config::BackgroundLevel;
                use nidara_material_v1::WindowBackgroundLevel as L;
                let level = match level.into_result() {
                    Ok(L::Opaque) => Some(BackgroundLevel::Opaque),
                    Ok(L::Tinted) => Some(BackgroundLevel::Tinted),
                    Ok(L::Translucent) => Some(BackgroundLevel::Translucent),
                    // follow, or a value a newer client knows and this compositor does not.
                    _ => None,
                };
                self.pending(|m| m.window_background_level = level);
            }
            Request::ClearGlass => {
                self.pending(|m| m.glass = None);
            }
            Request::AddInkBox { id, x, y, width, height } => {
                if width > 0.0 && height > 0.0 {
                    self.pending(|m| m.ink_boxes.push(InkBox { id, x, y, w: width, h: height }));
                }
            }
            // The tint is inert since set_ink_tone.
            Request::SetInk { dark_above, light_below, .. } => {
                self.pending(|m| m.ink = Some(Ink { dark_above, light_below: light_below.min(dark_above) }));
            }
            Request::ClearInk => {
                self.pending(|m| m.ink = None);
            }
            // Inert: the shadow under the glass is gone (set_tone replaced the tint it made up for).
            Request::SetScrim { .. } | Request::AddScrimRegion { .. } => {}
            Request::AddVeilRegion { x, y, width, height, falloff, strength, exponent } => {
                if width > 0.0 && height > 0.0 {
                    let veil = Veil { strength: strength.clamp(0.0, 1.0), exponent: exponent.max(0.1) };
                    self.pending(|m| {
                        m.veil_regions.push(VeilRegion { x, y, w: width, h: height, falloff: falloff.max(0.0), veil })
                    });
                }
            }
            Request::SetDrawnRegion { region } => {
                // Copied now: the client may destroy the wl_region right after this request.
                let rects = region.map(|r| flatten(&get_region_attributes(&r)));
                self.pending(|m| m.drawn = rects);
            }
            Request::SetResponse { luma_low, luma_high, contrast_low, contrast_high, shadow_white, shadow_text, settle_ms } => {
                let response = Response {
                    luma: [luma_low, luma_high],
                    contrast: [contrast_low, contrast_high],
                    shadow_white: shadow_white.clamp(-1.0, 16.0),
                    shadow_text: shadow_text.clamp(-1.0, 16.0),
                    settle_ms: settle_ms.min(10_000),
                };
                let none = [luma_low, luma_high, contrast_low, contrast_high, shadow_white, shadow_text].iter().all(|v| *v == 0.0)
                    && settle_ms == 0;
                let finite = [luma_low, luma_high, contrast_low, contrast_high, shadow_white, shadow_text].iter().all(|v| v.is_finite());
                self.pending(|m| m.responding = (!none && finite).then_some(response));
            }
            Request::AddStateRegion { id, x, y, width, height, corner_radius, r, g, b, a, fade_ms } => {
                let ok = [x, y, width, height, corner_radius, r, g, b, a].iter().all(|v| v.is_finite());
                if ok && width > 0.0 && height > 0.0 {
                    let wash = [r.clamp(0.0, 1.0), g.clamp(0.0, 1.0), b.clamp(0.0, 1.0), a.clamp(0.0, 1.0)];
                    let region = StateRegion::new(id, x, y, width, height, corner_radius.max(0.0), wash, None, fade_ms.min(10_000));
                    self.pending(|m| {
                        // One wash per id: a second declaration of it replaces the first.
                        m.state_regions.retain(|s| s.id != id);
                        m.state_regions.push(region);
                    });
                }
            }
            Request::SetStateLevels { id, lift_r, lift_g, lift_b, gain_r, gain_g, gain_b } => {
                let levels = [lift_r, lift_g, lift_b, gain_r, gain_g, gain_b];
                if levels.iter().all(|v| v.is_finite()) {
                    let levels = levels.map(|v| v.clamp(-1.0, 2.0));
                    self.pending(|m| {
                        if let Some(r) = m.state_regions.iter_mut().find(|r| r.id == id) {
                            *r = StateRegion::new(r.id, r.x, r.y, r.w, r.h, r.radius, r.wash, Some(levels), r.fade_ms);
                        }
                    });
                }
            }
            Request::SetInkColors { light_r, light_g, light_b, light_a, dark_r, dark_g, dark_b, dark_a } => {
                let c = |v: f64| if v.is_finite() { v.clamp(0.0, 1.0) } else { 0.0 };
                let inks = [[c(light_r), c(light_g), c(light_b), c(light_a)], [c(dark_r), c(dark_g), c(dark_b), c(dark_a)]];
                self.pending(|m| m.ink_colors = Some(inks));
            }
            Request::AddInkCoverage { x, y, width, height, override_r, override_g, override_b, override_a } => {
                let values = [x, y, width, height, override_r, override_g, override_b, override_a];
                if !values.iter().all(|v| v.is_finite()) || width <= 0.0 || height <= 0.0 {
                    resource.post_error(nidara_material_v1::Error::InvalidRegion, "add_ink_coverage: not finite, or empty");
                    return;
                }
                let c = |v: f64| v.clamp(0.0, 1.0);
                let over = (override_a > 0.0).then(|| [c(override_r), c(override_g), c(override_b), c(override_a)]);
                let coverage = Coverage { x, y, w: width, h: height, over };
                let overlaps = |o: &Coverage| x < o.x + o.w && o.x < x + width && y < o.y + o.h && o.y < y + height;
                let added = self.pending(|m| {
                    if m.coverage.iter().any(overlaps) {
                        return false;
                    }
                    m.coverage.push(coverage);
                    true
                });
                if added == Some(false) {
                    resource.post_error(nidara_material_v1::Error::InvalidRegion, "add_ink_coverage: overlaps a rectangle already added");
                }
            }
            Request::Destroy => {
                self.pending(|m| *m = MaterialState::default());
            }
        }
    }

    fn destroyed(&self, _state: &mut Hyalo, _client: ClientId, _resource: &NidaraMaterialV1) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_drawn_region_is_its_adds_and_subtracts_in_order_and_its_changes_repaint() {
        let r = |x, y, w, h| Rectangle::<i32, Logical>::new((x, y).into(), (w, h).into());
        let area = |v: &[Rectangle<i32, Logical>]| v.iter().map(|r| r.size.w * r.size.h).sum::<i32>();
        // The bar: its strip and an open panel overlapping it — no pixel counted twice.
        let region = RegionAttributes { rects: vec![(RectangleKind::Add, r(0, 0, 2560, 60)), (RectangleKind::Add, r(1900, 40, 600, 800))] };
        let flat = flatten(&region);
        assert_eq!(area(&flat), 2560 * 60 + 600 * 780, "the overlap once: {flat:?}");
        // A subtract takes from what came before it, and an add after it puts it back.
        let region = RegionAttributes {
            rects: vec![(RectangleKind::Add, r(0, 0, 100, 100)), (RectangleKind::Subtract, r(0, 0, 50, 100)), (RectangleKind::Add, r(0, 0, 10, 10))],
        };
        assert_eq!(area(&flatten(&region)), 50 * 100 + 10 * 10);
        // A dock growing up by 40 px repaints the 40 px it gained, nothing it kept.
        let mut d = DrawnState::default();
        d.changed(Some(&[r(0, 1300, 2560, 140)]), Some(&[r(0, 1260, 2560, 180)]));
        let changes = d.changes.snapshot().damage_since(Some(CommitCounter::default())).unwrap();
        assert_eq!(changes.iter().copied().collect::<Vec<_>>(), vec![r(0, 1260, 2560, 40)]);
        // The same region again: nothing.
        let before = d.changes.current_commit();
        d.changed(Some(&[r(0, 0, 10, 10)]), Some(&[r(0, 0, 10, 10)]));
        assert_eq!(d.changes.current_commit(), before);
    }

    #[test]
    fn ink_turns_only_past_its_thresholds() {
        let ink = Ink { dark_above: 0.8, light_below: 0.65 };
        assert_eq!(next_ink(false, 0.95, &ink), Some(true), "all white under the text: dark");
        assert_eq!(next_ink(false, 0.79, &ink), None, "one point below the threshold keeps it light");
        assert_eq!(next_ink(true, 0.70, &ink), None, "between the two: it stays as it is (hysteresis)");
        assert_eq!(next_ink(false, 0.70, &ink), None, "...whichever way it was");
        assert_eq!(next_ink(true, 0.60, &ink), Some(false), "below the lower one: light again");
        assert_eq!(next_ink(true, 0.95, &ink), None, "already dark: no event");
    }

    #[test]
    fn a_new_rule_meets_the_last_measurement() {
        // An ink that follows the mode (the bar): a still backdrop is measured once, and each
        // mode's rule must turn it at once — light mode's (−1/−2) dark, dark mode's (2/1.5) light.
        let mut current = Current::default();
        current.ink_darkest.insert(7, 0.1);
        let light_mode = Ink { dark_above: -1.0, light_below: -2.0 };
        let last = |c: &Current| c.ink_darkest.iter().map(|(&id, &l)| (id, l)).collect::<Vec<_>>();
        let m = last(&current);
        assert_eq!(apply_ink(&mut current, m.into_iter(), &light_mode), vec![(7, true)],
            "over a dark backdrop, light mode turns it dark");
        let m = last(&current);
        assert_eq!(apply_ink(&mut current, m.into_iter(), &light_mode), vec![], "and keeps it");
        let dark_mode = Ink { dark_above: 2.0, light_below: 1.5 };
        current.ink_darkest.insert(7, 0.99);
        let m = last(&current);
        assert_eq!(apply_ink(&mut current, m.into_iter(), &dark_mode), vec![(7, false)],
            "over a white backdrop, dark mode turns it light");
    }

    fn shape(x: f64, y: f64) -> Shape {
        Shape {
            x, y, w: 100.0, h: 40.0, radius: 12.0, exponent: 2.0, opacity: 1.0, clip: None, pointer: None,
            fusion: None, tone: None, ink_tone: None, blur: None, shadow: None, grade: None, response: None, answer: None,
        }
    }

    #[test]
    fn a_veil_region_holds_the_shapes_whose_centre_is_inside_it() {
        let veil = Veil { strength: 0.078, exponent: 1.5 };
        let mut m = MaterialState {
            shapes: vec![shape(10.0, 10.0), shape(900.0, 100.0), shape(900.0, 200.0)],
            glass: Some(Glass { refraction: 10.0, rim: 0.7 }),
            veil_regions: vec![
                VeilRegion { x: 850.0, y: 0.0, w: 400.0, h: 400.0, falloff: 125.0, veil },
                VeilRegion { x: 0.0, y: 600.0, w: 10.0, h: 10.0, falloff: 50.0, veil },
            ],
            ..Default::default()
        };
        let units = m.veil_units();
        assert_eq!(units.len(), 1, "the empty region casts nothing: {units:?}");
        assert_eq!((units[0].key, units[0].members.clone(), units[0].veil), (0, vec![1, 2], veil),
            "the two panes on the right lie on it; the other on nothing");
        m.glass = None;
        assert!(m.veil_units().is_empty(), "no veil without the compositor's glass");
    }

    #[test]
    fn a_shape_takes_the_tones_last_set_and_clear_shapes_resets_them() {
        let dark = Tone::new(1.3, 0.6, 0.125, 1.125, [0.0; 4], 0.0, 0.0, 1.0);
        let light = Tone::new(1.2, 0.94, 0.4, 1.03, [1.0, 1.0, 1.0, 0.2], 0.0, 0.0, 1.0);
        assert_eq!(Tone::new(9.0, 2.0, 0.0, 1.0, [2.0, -1.0, 0.5, 3.0], -1.0, 0.0, 1.0),
            Tone::new(4.0, 1.0, 0.0, 1.0, [1.0, 0.0, 0.5, 1.0], 0.0, 0.0, 1.0), "held to its range");
        let mut m = MaterialState { toning: Some(dark), ink_toning: Some(light), ..Default::default() };
        let add = |m: &mut MaterialState| m.shapes.push(Shape { tone: m.toning, ink_tone: m.ink_toning, ..shape(0.0, 0.0) });
        add(&mut m);
        m.toning = None;
        m.ink_toning = None;
        add(&mut m);
        assert_eq!((m.shapes[0].tone, m.shapes[0].ink_tone), (Some(dark), Some(light)));
        assert_eq!((m.shapes[1].tone, m.shapes[1].ink_tone), (None, None), "after a reset: none");
    }

    #[test]
    fn an_answer_is_a_smoothstep_of_the_backdrop_and_eases_after_the_first() {
        let r = Response { luma: [0.25, 0.35], contrast: [0.02, 0.10], shadow_white: 1.0, shadow_text: 0.5, settle_ms: 200 };
        assert_eq!(r.answer(0.1, 0.0), [0.0, 0.0], "dark and flat");
        assert_eq!(r.answer(0.9, 0.5), [1.0, 1.0], "white and busy");
        assert!((r.answer(0.30, 0.06)[0] - 0.5).abs() < 1e-9 && (r.answer(0.30, 0.06)[1] - 0.5).abs() < 1e-9, "half way: half");
        assert_eq!(r.shadow_gain([1.0, 1.0]), 2.5, "1 + white + text");
        let t0 = std::time::Instant::now();
        let ms = |n: u64| t0 + std::time::Duration::from_millis(n);
        let mut p = Presenting::default();
        let mut m = MaterialState { shapes: vec![Shape { response: Some(r), ..shape(0.0, 0.0) }], ..Default::default() };
        assert!(p.measured(0, &r, 0.9, 0.0, t0));
        assert!(!p.present(&mut m, t0).0, "the first answer at once: nothing to ease");
        assert_eq!(m.shapes[0].answer, Some([1.0, 0.0]));
        assert!(!p.measured(0, &r, 0.9001, 0.0, ms(10)), "noise does not restart it");
        assert!(p.measured(0, &r, 0.0, 0.0, ms(0)), "a dark page scrolls in");
        let (easing, changed) = p.present(&mut m, ms(100));
        assert!(easing && changed);
        assert!((m.shapes[0].answer.unwrap()[0] - 0.5).abs() < 1e-9, "half way through settle_ms: half way");
        assert!(!p.present(&mut m, ms(250)).0, "settled");
        assert_eq!(m.shapes[0].answer, Some([0.0, 0.0]));
        assert!(!p.present(&mut m, ms(300)).1, "unchanged since: no new commit");
    }

    /// A colour asked of the glass is a glass of that colour: at full strength what is behind
    /// still shows, and a hover's faint one is the wash it was to a hundredth.
    #[test]
    fn a_colour_tints_the_glass_and_never_covers_it() {
        let shown = |wash: [f64; 4], behind: f64| {
            let t = tone_of(wash, None);
            let c = t[1] + (t[4] - t[1]) * behind;
            behind + (c - behind) * t[0]
        };
        for c in [0.0, 0.25, 0.5, 1.0] {
            let (black, white) = (shown([c, c, c, 1.0], 0.0), shown([c, c, c, 1.0], 1.0));
            assert!(white - black > 0.09, "{c}: {black} to {white}");
            assert!((shown([c, c, c, 1.0], 0.5) - c).abs() < 0.11, "{c} is still that colour");
            for behind in [0.0, 0.5, 1.0] {
                let laid = behind + (c - behind) * 0.12;
                assert!((shown([c, c, c, 0.12], behind) - laid).abs() < 0.01, "{c} over {behind}");
            }
        }
    }

    #[test]
    fn a_wash_fades_from_what_it_showed_and_a_new_id_shows_at_once() {
        let region = |id, a| StateRegion::new(id, 0.0, 0.0, 24.0, 24.0, 12.0, [1.0, 1.0, 1.0, a], None, 100);
        let t0 = std::time::Instant::now();
        let ms = |n: u64| t0 + std::time::Duration::from_millis(n);
        let mut p = Presenting::default();
        let mut m = MaterialState { state_regions: vec![region(1, 0.2)], ..Default::default() };
        p.committed(&m, t0);
        assert_eq!(p.present(&mut m, t0), (false, true), "new: at once");
        assert_eq!(m.state_regions[0].tone[0], 0.2);
        let mut m = MaterialState { state_regions: vec![region(1, 0.0)], ..Default::default() };
        p.committed(&m, ms(0));
        assert!(p.present(&mut m, ms(50)).0, "hover-out eases");
        assert!((m.state_regions[0].tone[0] - 0.1).abs() < 1e-9);
        // Committed again mid-fade with the same target: it keeps fading, it does not restart.
        p.committed(&MaterialState { state_regions: vec![region(1, 0.0)], ..Default::default() }, ms(50));
        p.present(&mut m, ms(75));
        assert!((m.state_regions[0].tone[0] - 0.05).abs() < 1e-9, "{}", m.state_regions[0].tone[0]);
        let mut gone = MaterialState::default();
        p.committed(&gone, ms(80));
        assert!(!p.present(&mut gone, ms(80)).0, "an id gone is gone at once");
    }

    #[test]
    fn the_report_says_what_shows_and_whether_it_settled() {
        let r = Response { luma: [0.25, 0.35], contrast: [0.02, 0.10], shadow_white: 1.0, shadow_text: 0.0, settle_ms: 200 };
        let t0 = std::time::Instant::now();
        let ms = |n: u64| t0 + std::time::Duration::from_millis(n);
        let m = MaterialState { shapes: vec![Shape { response: Some(r), ..shape(0.0, 0.0) }], ..Default::default() };
        let mut p = Presenting::default();
        let info = p.info(&m, 0, t0);
        assert_eq!((info.shapes.len(), info.shapes[0].measured), (1, false), "an answering shape, not measured yet");
        p.measured(0, &r, 0.9, 0.0, t0);
        p.measured(0, &r, 0.0, 0.0, ms(0));
        let info = p.info(&m, 0, ms(100));
        let a = &info.shapes[0];
        assert!(a.measured && !a.settled && (a.r - 0.5).abs() < 1e-9 && (a.shadow_gain - 1.5).abs() < 1e-9, "{a:?}");
        assert!(p.info(&m, 0, ms(300)).shapes[0].settled);
    }

    #[test]
    fn coverage_is_inked_by_the_answer_of_the_shape_under_it_or_its_override() {
        let r = Response { luma: [0.25, 0.35], contrast: [0.02, 0.10], shadow_white: 0.0, shadow_text: 0.0, settle_ms: 0 };
        let white = [1.0, 1.0, 1.0, 1.0];
        let black = [0.0, 0.0, 0.0, 1.0];
        let mut m = MaterialState {
            shapes: vec![
                Shape { response: Some(r), answer: Some([1.0, 0.0]), ..shape(0.0, 0.0) },
                Shape { response: Some(r), answer: Some([0.0, 0.0]), ..shape(200.0, 0.0) },
            ],
            ink_colors: Some([white, black]),
            ..Default::default()
        };
        let cov = |x: f64, over| Coverage { x, y: 10.0, w: 16.0, h: 16.0, over };
        assert_eq!(m.ink_of(&cov(10.0, None)), Some(black), "over a white backdrop: the dark ink");
        assert_eq!(m.ink_of(&cov(210.0, None)), Some(white), "over a dark one: the light ink");
        assert_eq!(m.ink_of(&cov(10.0, Some([1.0, 0.0, 0.0, 1.0]))), Some([1.0, 0.0, 0.0, 1.0]), "its override");
        m.ink_colors = None;
        assert_eq!(m.ink_of(&cov(10.0, None)), None, "no inks: drawn as painted");
    }

    #[test]
    fn a_shape_without_a_blur_of_its_own_takes_the_surface_s() {
        let wide = Blur { size: 2.0, passes: 3 };
        let m = MaterialState {
            shapes: vec![shape(0.0, 0.0), Shape { blur: Some(wide), ..shape(0.0, 100.0) }],
            blur_size: 2.0,
            blur_passes: 2,
            ..Default::default()
        };
        assert_eq!(m.blur_of(&m.shapes[0]), Blur { size: 2.0, passes: 2 }, "the surface's");
        assert_eq!(m.blur_of(&m.shapes[1]), wide, "its own");
    }

    #[test]
    fn glass_the_compositor_paints_takes_the_glass_s_blur_whatever_the_client_set() {
        let wide = Blur { size: 2.0, passes: 3 };
        let m = MaterialState {
            shapes: vec![shape(0.0, 0.0), Shape { blur: Some(wide), ..shape(0.0, 100.0) }],
            blur_size: 1.0,
            blur_passes: 2,
            glass: Some(Glass { refraction: 10.0, rim: 1.0 }),
            ..Default::default()
        };
        assert_eq!(m.blur_of(&m.shapes[0]), GLASS_BLUR);
        assert_eq!(m.blur_of(&m.shapes[1]), GLASS_BLUR, "set_shape_blur blurs only glass its client paints");
    }
}
