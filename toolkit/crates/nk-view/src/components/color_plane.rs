// SPDX-License-Identifier: LGPL-3.0-or-later
//! A colour by hue, saturation and brightness (`nk::Hsv`), and the area that picks the last two
//! (`nk::ColorEditor`): saturation across, brightness up, the hue given. The hue has a slider of
//! its own (`SliderRange::hue`). The area and the hue slider's track are pictures this module
//! makes, kept for the hue they were made for.
use super::*;
use std::cell::RefCell;

/// A colour as a colour editor holds it: `h` in degrees (0 to 360), `s` and `v` from 0 to 1.
/// The hue survives a grey or a black, which RGB would lose: an editor keeps an `Hsv`, and turns
/// it into RGB only to show or hand it over.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Hsv {
    pub h: f32,
    pub s: f32,
    pub v: f32,
}
impl Hsv {
    pub fn new(h: f32, s: f32, v: f32) -> Self {
        Self {
            h: h.rem_euclid(360.),
            s: s.clamp(0., 1.),
            v: v.clamp(0., 1.),
        }
    }
    pub fn from_rgb([r, g, b]: [u8; 3]) -> Self {
        Self::from_rgb_keeping([r, g, b], 0.)
    }
    /// As `from_rgb`, keeping `hue` where the colour has none (a grey, black or white).
    pub fn from_rgb_keeping([r, g, b]: [u8; 3], hue: f32) -> Self {
        let [r, g, b] = [r, g, b].map(|c| f32::from(c) / 255.);
        let max = r.max(g).max(b);
        let min = r.min(g).min(b);
        let delta = max - min;
        let h = if delta <= f32::EPSILON {
            hue
        } else if max == r {
            60. * ((g - b) / delta)
        } else if max == g {
            60. * ((b - r) / delta + 2.)
        } else {
            60. * ((r - g) / delta + 4.)
        };
        let s = if max <= f32::EPSILON { 0. } else { delta / max };
        Self::new(h, s, max)
    }
    pub fn rgb(self) -> [u8; 3] {
        let c = self.v * self.s;
        let h = self.h.rem_euclid(360.) / 60.;
        let x = c * (1. - (h % 2. - 1.).abs());
        let (r, g, b) = match h as u32 {
            0 => (c, x, 0.),
            1 => (x, c, 0.),
            2 => (0., c, x),
            3 => (0., x, c),
            4 => (x, 0., c),
            _ => (c, 0., x),
        };
        let m = self.v - c;
        [r, g, b].map(|k| ((k + m) * 255.).round().clamp(0., 255.) as u8)
    }
    /// `#rrggbb`, in lower case.
    pub fn hex(self) -> String {
        let [r, g, b] = self.rgb();
        format!("#{r:02x}{g:02x}{b:02x}")
    }
    /// A `#rrggbb` (the `#` optional, either case, spaces round it ignored); `None` for any
    /// other text. A grey keeps `hue`.
    pub fn from_hex(text: &str, hue: f32) -> Option<Self> {
        let digits = text.trim();
        let digits = digits.strip_prefix('#').unwrap_or(digits);
        if digits.len() != 6 || !digits.bytes().all(|b| b.is_ascii_hexdigit()) {
            return None;
        }
        let byte = |i: usize| u8::from_str_radix(&digits[i..i + 2], 16).ok();
        Some(Self::from_rgb_keeping([byte(0)?, byte(2)?, byte(4)?], hue))
    }
    pub fn color(self) -> Color {
        let [r, g, b] = self.rgb();
        nk_render::rgba(r, g, b, 255)
    }
}

/// The pictures' sides: the area's square is drawn smooth from this many texels a side (its
/// colours are bilinear in saturation and brightness, so a few are exact), the hue strip with a
/// texel a degree.
const PLANE_TEXELS: u16 = 32;
const HUE_TEXELS: u16 = 360;

thread_local! {
    static PLANE: RefCell<Option<(u32, nk_render::Raster)>> = const { RefCell::new(None) };
    static HUE: RefCell<Option<nk_render::Raster>> = const { RefCell::new(None) };
}

/// The area for `hue`: saturation from 0 at the left to 1 at the right, brightness from 1 at
/// the top to 0 at the bottom.
fn plane_raster(hue: f32) -> Option<nk_render::Raster> {
    PLANE.with(|kept| {
        let mut kept = kept.borrow_mut();
        if let Some((bits, raster)) = kept.as_ref()
            && *bits == hue.to_bits()
        {
            return Some(raster.clone());
        }
        let n = PLANE_TEXELS;
        let last = f32::from(n - 1);
        let mut pixels = Vec::with_capacity(usize::from(n) * usize::from(n) * 4);
        for y in 0..n {
            for x in 0..n {
                let [r, g, b] = Hsv::new(hue, f32::from(x) / last, 1. - f32::from(y) / last).rgb();
                pixels.extend_from_slice(&[r, g, b, 255]);
            }
        }
        let raster = nk_render::Raster::from_rgba(n, n, pixels).ok()?;
        *kept = Some((hue.to_bits(), raster.clone()));
        Some(raster)
    })
}

/// Every hue, at full saturation and brightness, from 0 at the left to 360 at the right.
pub(crate) fn hue_raster() -> Option<nk_render::Raster> {
    HUE.with(|kept| {
        let mut kept = kept.borrow_mut();
        if let Some(raster) = kept.as_ref() {
            return Some(raster.clone());
        }
        let n = HUE_TEXELS;
        let mut pixels = Vec::with_capacity(usize::from(n) * 2 * 4);
        for _ in 0..2 {
            for x in 0..n {
                let h = 360. * f32::from(x) / f32::from(n - 1);
                let [r, g, b] = Hsv::new(h, 1., 1.).rgb();
                pixels.extend_from_slice(&[r, g, b, 255]);
            }
        }
        let raster = nk_render::Raster::from_rgba(n, 2, pixels).ok()?;
        *kept = Some(raster.clone());
        Some(raster)
    })
}

/// The colour editor's thumb at `centre`: the colour itself in the kit's ring, outlined so the
/// ring reads on a pale colour too. The hue slider draws the same thumb.
pub(crate) fn paint_thumb(cx: &mut Paint<'_>, centre: (f64, f64), diameter: f64, fill: Color) {
    let style = cx.look.tokens.color;
    let edge = cx.ink(style.edge);
    let outline = cx.ink(style.outline);
    let fill = cx.ink(fill);
    let d = diameter;
    let r = [centre.0 - d / 2., centre.1 - d / 2., d, d];
    let line = [r[0] - 1., r[1] - 1., d + 2., d + 2.];
    cx.canvas
        .rounded_ring(rect(&line), (d + 2.) / 2., 1., outline);
    cx.canvas.rounded_rect(rect(&r), d / 2., fill);
    cx.canvas
        .rounded_ring(rect(&r), d / 2., style.edge_width, edge);
}

/// The saturation and brightness area of a colour editor: a control a reader hears as a slider
/// whose value says both, moved by dragging anywhere on it or with the arrows (left and right
/// for saturation, up and down for brightness).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ColorPlane {
    pub color: Hsv,
    /// What a reader calls the two axes: saturation, brightness.
    pub axes: [String; 2],
}
#[derive(Default)]
struct State {
    held: Option<Hsv>,
    set: Option<Hsv>,
    moved: Option<Value>,
}
impl ColorPlane {
    fn current(&self, state: Option<&dyn Any>) -> Hsv {
        let s = state.and_then(|s| s.downcast_ref::<State>());
        s.and_then(|s| s.held.or(s.set)).unwrap_or(self.color)
    }
    /// The point of the area under `(x, y)`, the hue unchanged.
    fn at(&self, cx: &Input<'_>, (x, y): (f64, f64)) -> Option<Hsv> {
        let [left, top, width, height] = cx.context?.rect;
        let s = ((x - left) / width.max(1.)).clamp(0., 1.);
        let v = 1. - ((y - top) / height.max(1.)).clamp(0., 1.);
        let hue = self.current(cx.state.as_deref()).h;
        Some(Hsv::new(hue, s as f32, v as f32))
    }
    fn change(&self, cx: &mut Input<'_>, color: Hsv, hold: bool, drag: bool) {
        let before = self.current(cx.state.as_deref());
        let Some(state) = cx
            .state
            .as_deref_mut()
            .and_then(|s| s.downcast_mut::<State>())
        else {
            return;
        };
        if hold {
            state.held = Some(color);
        } else {
            state.set = Some(color);
        }
        if color != before {
            let value = Value::Color(color);
            cx.effects.value = Some(value.clone());
            cx.effects.redraw = true;
            if drag {
                state.moved = Some(value);
            } else {
                cx.effects.activate = true;
            }
        }
    }
    /// Where the colour is on the area, the thumb kept whole inside its edges.
    fn thumb_centre(&self, r: Rect, color: Hsv, diameter: f64) -> (f64, f64) {
        let inside = |start: f64, length: f64, share: f64| {
            // The thumb's outline is one pixel wide, outside its diameter.
            let room = (diameter / 2. + 1.).min(length / 2.);
            start + (share * length).clamp(room, length - room)
        };
        (
            inside(r[0], r[2], f64::from(color.s)),
            inside(r[1], r[3], 1. - f64::from(color.v)),
        )
    }
}
impl Component for ColorPlane {
    fn body(&self, cx: &Build<'_>) -> Node {
        Node::spacer(cx.key("area"))
    }
    fn frame(&self, look: ComponentContext<'_>) -> FrameSpec {
        FrameSpec {
            least: (look.tokens.color.plane, look.tokens.color.plane),
        }
    }
    fn state(&self) -> Option<Box<dyn Any>> {
        Some(Box::<State>::default())
    }
    fn focus_outline(&self, cx: &Read<'_>) -> Option<FocusOutline> {
        let r = cx.rect;
        Some(FocusOutline::rounded(
            r,
            Corner::Token(crate::Radius::Md).of(r[2], r[3], &cx.look.tokens.radii),
        ))
    }
    fn reconcile(&self, state: Option<&mut dyn Any>) {
        if let Some(s) = state.and_then(|s| s.downcast_mut::<State>()) {
            s.set = None;
        }
    }
    fn cancel(&self, state: Option<&mut dyn Any>) {
        if let Some(s) = state.and_then(|s| s.downcast_mut::<State>()) {
            s.held = None;
            s.moved = None;
        }
    }
    fn reports_drag(&self) -> bool {
        true
    }
    fn cancels_drag_on_exit(&self) -> bool {
        false
    }
    fn take_changed(&self, state: Option<&mut dyn Any>) -> Option<Value> {
        state?.downcast_mut::<State>()?.moved.take()
    }
    fn value(&self, state: Option<&dyn Any>) -> Option<Value> {
        Some(Value::Color(self.current(state)))
    }
    fn drag_behavior(&self, _cx: &Input<'_>) -> Option<Drag> {
        Some(Drag::point())
    }
    fn drag_value(&self, cx: &mut Input<'_>, value: DragValue) {
        match value {
            DragValue::PointStarted(x, y) => {
                if let Some(color) = self.at(cx, (x, y)) {
                    self.change(cx, color, true, false);
                }
            }
            DragValue::PointChanged(x, y) => {
                if let Some(color) = self.at(cx, (x, y)) {
                    self.change(cx, color, true, true);
                }
            }
            DragValue::PointFinished(..) => {
                let color = self.current(cx.state.as_deref());
                if let Some(s) = cx
                    .state
                    .as_deref_mut()
                    .and_then(|s| s.downcast_mut::<State>())
                {
                    *s = State {
                        set: Some(color),
                        ..State::default()
                    };
                }
                cx.effects.activate = true;
                cx.effects.value = Some(Value::Color(color));
            }
            _ => {}
        }
    }
    fn key(&self, cx: &mut Input<'_>, key: crate::KeyInput) {
        use crate::KeyInput::*;
        let Some(read) = cx.context else {
            return;
        };
        let style = read.look.tokens.color;
        let (step, page) = (style.key_step as f32, style.page_step as f32);
        let (ds, dv) = match key {
            Left => (-step, 0.),
            Right => (step, 0.),
            Up => (0., step),
            Down => (0., -step),
            PageUp => (0., page),
            PageDown => (0., -page),
            _ => return,
        };
        let c = self.current(cx.state.as_deref());
        cx.effects.handled = true;
        cx.effects.keyboard_focus = true;
        self.change(cx, Hsv::new(c.h, c.s + ds, c.v + dv), false, false);
    }
    fn request(&self, cx: &mut Input<'_>, request: Request) {
        if let Request::Set(Value::Color(color)) = request {
            self.change(cx, color, false, false);
            cx.effects.handled = true;
        }
    }
    fn semantics(&self, cx: &Read<'_>, n: &mut nk_a11y::Node, _: &mut Vec<SemanticChild>) {
        let c = self.current(cx.state);
        let percent = |k: f32| (k * 100.).round();
        n.value = Some(nk_a11y::ValueInfo {
            min: 0.,
            max: 100.,
            current: f64::from(percent(c.s)),
            step: 1.,
            text: format!(
                "{} {} %, {} {} %",
                self.axes[0],
                percent(c.s),
                self.axes[1],
                percent(c.v)
            ),
        });
        n.actions = vec![nk_a11y::Action::Focus];
    }
    fn paint(&self, cx: &mut Paint<'_>, phase: PaintPhase) {
        if phase != PaintPhase::Under {
            return;
        }
        let r = cx.rect;
        let color = self.current(cx.state);
        let radius = Corner::Token(crate::Radius::Md).of(r[2], r[3], &cx.look.tokens.radii);
        // Disabled, it fades with the hue slider under it.
        let alpha = if cx.interaction.enabled {
            cx.alpha
        } else {
            cx.alpha * cx.look.tokens.slider.disabled_opacity
        };
        cx.canvas.clip(rect(&cx.visible));
        if alpha < 1. {
            cx.canvas.push_opacity(alpha);
        }
        cx.canvas.clip_rounded_rect(rect(&r), radius);
        if let Some(area) = plane_raster(color.h) {
            cx.canvas
                .image(&area, rect(&r), nk_render::ImageFit::Stretch);
        }
        cx.canvas.pop_clip();
        let diameter = cx.look.tokens.color.thumb;
        let centre = self.thumb_centre(r, color, diameter);
        let ancestors = std::mem::replace(&mut cx.alpha, 1.);
        paint_thumb(cx, centre, diameter, color.color());
        cx.alpha = ancestors;
        if alpha < 1. {
            cx.canvas.pop_opacity();
        }
        cx.canvas.pop_clip();
    }
}

#[cfg(test)]
mod tests {
    use super::{ColorPlane, Hsv};

    #[test]
    fn the_thumb_stays_whole_in_every_corner() {
        let plane = ColorPlane {
            color: Hsv::new(0., 1., 1.),
            axes: Default::default(),
        };
        let r = [10., 20., 200., 100.];
        let at = |s, v| plane.thumb_centre(r, Hsv::new(0., s, v), 16.);
        assert_eq!(at(1., 1.), (201., 29.));
        assert_eq!(at(0., 0.), (19., 111.));
        assert_eq!(at(0.5, 0.5), (110., 70.));
    }

    #[test]
    fn a_colour_goes_to_hsv_and_back() {
        for rgb in [
            [0, 136, 255],
            [243, 186, 75],
            [111, 131, 150],
            [255, 255, 255],
            [0, 0, 0],
            [154, 87, 163],
        ] {
            assert_eq!(Hsv::from_rgb(rgb).rgb(), rgb, "{rgb:?}");
        }
        let blue = Hsv::from_rgb([0, 136, 255]);
        assert!((blue.h - 208.).abs() < 0.1 && blue.s == 1. && blue.v == 1.);
    }

    #[test]
    fn a_grey_keeps_the_hue_it_had() {
        let grey = Hsv::from_rgb_keeping([128, 128, 128], 200.);
        assert_eq!((grey.h, grey.s), (200., 0.));
        assert_eq!(Hsv::from_hex("#000000", 42.).unwrap().h, 42.);
    }

    #[test]
    fn hex_is_six_digits_and_nothing_else() {
        assert_eq!(Hsv::from_hex(" #0088FF ", 0.).unwrap().hex(), "#0088ff");
        assert_eq!(Hsv::from_hex("0088ff", 0.).unwrap().rgb(), [0, 136, 255]);
        for bad in ["", "#", "#08f", "#0088ff0", "#00 8ff", "#0088fg", "##0088f"] {
            assert!(Hsv::from_hex(bad, 0.).is_none(), "{bad:?}");
        }
    }
}
