// SPDX-License-Identifier: LGPL-3.0-or-later
//! The image cropper's picture (`nk::ImageCropper`): a square of a photograph framed for an
//! avatar, moved by dragging it or with the arrows, veiled outside the circle the avatar
//! shows. The app owns the square; the cropper says where it is going and shows it there
//! until the app shows its own.
use super::*;
use nk_view::{Align, Ink, Space};

/// A square of a picture, in the picture's own pixels: what an image cropper keeps.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Crop {
    pub x: f64,
    pub y: f64,
    pub side: f64,
}

impl Crop {
    /// As far in as a cropper goes: a quarter of the picture's shorter side across.
    pub const MAX_ZOOM: f64 = 4.;

    /// The largest square, centred: the picture's shorter side whole (zoom 1).
    pub fn whole(size: (u32, u32)) -> Self {
        let (w, h) = dims(size);
        let side = w.min(h);
        Self {
            x: (w - side) / 2.,
            y: (h - side) / 2.,
            side,
        }
    }
    /// How far in: 1 shows the shorter side whole, `MAX_ZOOM` a quarter of it.
    pub fn zoom(&self, size: (u32, u32)) -> f64 {
        let (w, h) = dims(size);
        (w.min(h) / self.kept(size).side).clamp(1., Self::MAX_ZOOM)
    }
    /// At `zoom` round the same centre, kept inside the picture.
    pub fn zoomed(self, size: (u32, u32), zoom: f64) -> Self {
        if !zoom.is_finite() {
            return self.kept(size);
        }
        let (w, h) = dims(size);
        let side = w.min(h) / zoom.clamp(1., Self::MAX_ZOOM);
        let (cx, cy) = (self.x + self.side / 2., self.y + self.side / 2.);
        Self {
            x: cx - side / 2.,
            y: cy - side / 2.,
            side,
        }
        .kept(size)
    }
    /// Moved by `(dx, dy)` picture pixels, kept inside the picture.
    pub fn moved(self, size: (u32, u32), dx: f64, dy: f64) -> Self {
        Self {
            x: self.x + dx,
            y: self.y + dy,
            ..self
        }
        .kept(size)
    }
    /// The same square inside the picture: no larger than its shorter side, no smaller than
    /// `MAX_ZOOM` allows, never past an edge.
    pub fn kept(self, size: (u32, u32)) -> Self {
        let (w, h) = dims(size);
        let short = w.min(h);
        let side = if self.side.is_finite() {
            self.side.clamp(short / Self::MAX_ZOOM, short)
        } else {
            short
        };
        let place = |v: f64, room: f64| {
            if v.is_finite() {
                v.clamp(0., room - side)
            } else {
                (room - side) / 2.
            }
        };
        Self {
            x: place(self.x, w),
            y: place(self.y, h),
            side,
        }
    }
    /// In whole pixels, for cutting the picture: `[x, y, side]`, inside it.
    pub fn pixels(&self, size: (u32, u32)) -> [u32; 3] {
        let k = self.kept(size);
        let side = (k.side.round() as u32).clamp(1, size.0.min(size.1).max(1));
        let x = (k.x.round() as u32).min(size.0.saturating_sub(side));
        let y = (k.y.round() as u32).min(size.1.saturating_sub(side));
        [x, y, side]
    }
}

fn dims(size: (u32, u32)) -> (f64, f64) {
    (f64::from(size.0.max(1)), f64::from(size.1.max(1)))
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CropArea {
    /// The raster's identifier (`Window::set_pictures`).
    pub picture: String,
    /// The picture's own pixels, which the square is in. The raster may be smaller (a
    /// preview): it is drawn to this size.
    pub size: (u32, u32),
    pub crop: Crop,
}

#[derive(Default)]
struct State {
    /// Where the pointer went down, and the square then.
    start: Option<Crop>,
    /// The square while the pointer holds it.
    held: Option<Crop>,
    /// The square a change left, until the app shows its own.
    set: Option<Crop>,
    moved: Option<Value>,
}

impl CropArea {
    fn move_crop(&self, cx: &mut Input<'_>, dx: f64, dy: f64) {
        let Some(read) = cx.context else {
            return;
        };
        let before = self.current(cx.state.as_deref());
        let Some(s) = cx
            .state
            .as_deref_mut()
            .and_then(|s| s.downcast_mut::<State>())
        else {
            return;
        };
        let Some(from) = s.start else {
            return;
        };
        // The picture follows the pointer: the square goes the other way, in picture pixels.
        let scale = Self::square(read.rect)[2] / from.side;
        let crop = from.moved(self.size, -dx / scale, -dy / scale);
        s.held = Some(crop);
        if crop != before {
            s.moved = Some(Value::custom(crop));
            cx.effects.redraw = true;
        }
    }

    fn current(&self, state: Option<&dyn Any>) -> Crop {
        state
            .and_then(|s| s.downcast_ref::<State>())
            .and_then(|s| s.held.or(s.set))
            .unwrap_or(self.crop)
            .kept(self.size)
    }
    /// The square it shows the picture in: its box's, centred.
    fn square(r: Rect) -> Rect {
        let d = r[2].min(r[3]);
        [r[0] + (r[2] - d) / 2., r[1] + (r[3] - d) / 2., d, d]
    }
    /// A change from a key or a request: kept, reported, and shown until the app's is.
    fn set(&self, cx: &mut Input<'_>, crop: Crop) {
        let crop = crop.kept(self.size);
        let before = self.current(cx.state.as_deref());
        if let Some(s) = cx
            .state
            .as_deref_mut()
            .and_then(|s| s.downcast_mut::<State>())
        {
            s.set = Some(crop);
        }
        cx.effects.handled = true;
        if crop != before {
            cx.effects.redraw = true;
            cx.effects.activate = true;
            cx.effects.value = Some(Value::custom(crop));
        }
    }
}

impl Component for CropArea {
    fn body(&self, cx: &Build<'_>) -> Node {
        Node::spacer(cx.key("area"))
    }
    fn frame(&self, look: ComponentContext<'_>) -> FrameSpec {
        let side = look.tokens.cropper().size;
        FrameSpec {
            least: (side, side),
        }
    }
    fn state(&self) -> Option<Box<dyn Any>> {
        Some(Box::<State>::default())
    }
    fn picture(&self) -> Option<&str> {
        Some(&self.picture)
    }
    fn corner(&self) -> Corner {
        Corner::Fixed(0)
    }
    fn silhouette(&self, cx: &Read<'_>) -> Rect {
        Self::square(cx.rect)
    }
    fn reconcile(&self, state: Option<&mut dyn Any>) {
        if let Some(s) = state.and_then(|s| s.downcast_mut::<State>()) {
            s.set = None;
        }
    }
    fn cancel(&self, state: Option<&mut dyn Any>) {
        if let Some(s) = state.and_then(|s| s.downcast_mut::<State>()) {
            s.start = None;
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
        Some(Value::custom(self.current(state)))
    }
    fn drag_behavior(&self, _cx: &Input<'_>) -> Option<Drag> {
        Some(Drag::offset())
    }
    fn drag_value(&self, cx: &mut Input<'_>, value: DragValue) {
        match value {
            DragValue::OffsetStarted => {
                let crop = self.current(cx.state.as_deref());
                if let Some(s) = cx
                    .state
                    .as_deref_mut()
                    .and_then(|s| s.downcast_mut::<State>())
                {
                    s.start = Some(crop);
                }
            }
            DragValue::OffsetChanged(dx, dy) => self.move_crop(cx, dx, dy),
            DragValue::OffsetFinished(..) => {
                let crop = self.current(cx.state.as_deref());
                if let Some(s) = cx
                    .state
                    .as_deref_mut()
                    .and_then(|s| s.downcast_mut::<State>())
                {
                    *s = State {
                        set: Some(crop),
                        ..State::default()
                    };
                }
                cx.effects.activate = true;
                cx.effects.value = Some(Value::custom(crop));
            }
            _ => {}
        }
    }
    fn key(&self, cx: &mut Input<'_>, key: nk_view::KeyInput) {
        use nk_view::KeyInput::*;
        // An arrow moves the picture that way, as dragging it does.
        let (dx, dy) = match key {
            Left => (1., 0.),
            Right => (-1., 0.),
            Up => (0., 1.),
            Down => (0., -1.),
            _ => return,
        };
        let Some(read) = cx.context else {
            return;
        };
        let crop = self.current(cx.state.as_deref());
        let step = crop.side * read.look.tokens.cropper().key_step;
        cx.effects.keyboard_focus = true;
        self.set(cx, crop.moved(self.size, dx * step, dy * step));
    }
    fn request(&self, cx: &mut Input<'_>, request: Request) {
        if let Request::Set(value) = request
            && let Some(crop) = value.as_custom::<Crop>()
        {
            self.set(cx, *crop);
        }
    }
    fn semantics(&self, _cx: &Read<'_>, n: &mut nk_a11y::Node, _: &mut Vec<SemanticChild>) {
        n.role = nk_a11y::Role::Image;
        n.actions = vec![nk_a11y::Action::Focus];
    }
    fn paint(&self, cx: &mut Paint<'_>, phase: PaintPhase) {
        if phase != PaintPhase::Under {
            return;
        }
        let r = Self::square(cx.rect);
        let style = cx.look.tokens.cropper();
        let crop = self.current(cx.state);
        cx.canvas.clip(rect(&cx.visible));
        cx.canvas.clip(rect(&r));
        if let Some(art) = cx.picture.clone() {
            // The square fills the box: the whole picture at that scale, shifted to it.
            let scale = r[2] / crop.side;
            let (w, h) = dims(self.size);
            let bounds = [
                r[0] - crop.x * scale,
                r[1] - crop.y * scale,
                w * scale,
                h * scale,
            ];
            if cx.alpha < 1. {
                cx.canvas.push_opacity(cx.alpha);
            }
            cx.canvas
                .image(&art, rect(&bounds), nk_render::ImageFit::Cover);
            if cx.alpha < 1. {
                cx.canvas.pop_opacity();
            }
        } else {
            let surface = cx.ink(cx.look.tokens.look.surface);
            cx.canvas.rect(rect(&r), surface);
        }
        // Outside the circle the avatar shows, veiled; its edge drawn on it.
        let round = r[2] / 2.;
        let veil = cx.ink(style.veil);
        cx.canvas.rect_around(rect(&r), rect(&r), round, veil);
        let edge = cx.ink(style.edge);
        cx.canvas
            .rounded_ring(rect(&r), round, style.edge_width, edge);
        cx.canvas.pop_clip();
        cx.canvas.pop_clip();
    }
}

/// The zoom slider's step: twenty to a doubling, ten of them to a Page Up.
const ZOOM_STEP: f64 = 0.05;

/// The whole cropper: the picture, and under it the zoom slider between the zoom glyphs,
/// as wide as the picture. Both report on one action: the picture its square
/// (`Value::Crop`), the slider its zoom (`Value::Number`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Cropper {
    pub owner: Key,
    pub name: String,
    pub zoom: String,
    pub description: String,
    pub action: String,
    pub disabled: bool,
    pub area: CropArea,
}

impl Component for Cropper {
    fn contains_controls(&self) -> bool {
        true
    }
    fn body(&self, cx: &Build<'_>) -> Node {
        let slider = &cx.look.tokens.slider;
        let side = cx.look.tokens.cropper().size;
        let k = |part: &str| format!("{}/{part}", self.owner.0);
        let ink = if self.disabled {
            Ink::Disabled
        } else {
            Ink::Primary
        };
        let glyph = |part: &str, name: &str| {
            Node::icon(k(part), name, slider.icon_size)
                .ink(ink)
                .alpha(slider.icon_opacity)
        };
        let gap = |part: &str| Node::spacer(k(part)).width(slider.icon_gap);
        let area = &self.area;
        let picture = Node::control(
            self.owner.clone(),
            self.name.clone(),
            self.action.clone(),
            Node::spacer(format!("{}/body", self.owner.0)),
        )
        .part(Part::custom(area.clone()))
        .description(self.description.clone())
        .enabled(!self.disabled)
        .width(side)
        .height(side);
        let range =
            nk_view::SliderRange::new(1., Crop::MAX_ZOOM, ZOOM_STEP, area.crop.zoom(area.size))
                .live();
        // As wide as the picture, with the glyphs and their gaps either side of it.
        let length = (side - 2. * (slider.icon_size + slider.icon_gap)).max(0.);
        let zoom = Node::slider(k("zoom"), self.zoom.clone(), self.action.clone(), range)
            .enabled(!self.disabled)
            .width(length);
        let row = Node::row(
            k("zoom-row"),
            vec![
                glyph("zoom-out", "nd-zoom-out"),
                gap("zoom-out-gap"),
                zoom,
                gap("zoom-in-gap"),
                glyph("zoom-in", "nd-zoom-in"),
            ],
        )
        .align(Align::Center)
        .width(side);
        Node::column(cx.key("body"), vec![picture, row])
            .gap(Space::S3)
            .align(Align::Center)
    }
}
