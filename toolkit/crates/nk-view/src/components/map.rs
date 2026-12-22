// SPDX-License-Identifier: LGPL-3.0-or-later
//! The map (`nk::Map`): areas drawn from their outlines, one of them chosen by clicking it,
//! moved by dragging it, zoomed round the pointer with the wheel. The map keeps where it
//! looks; the app says what is chosen, what is marked and where to look first. From the
//! keyboard the arrows move it, + and − zoom, Home shows the whole world and Enter chooses
//! what is under the cross at its middle. Its buttons are for the pointer and readers.
use super::*;
use crate::{Align, Ink, KeyInput, Radius, Type, Weight};
use nk_text::Layout;
use std::time::Instant;

mod geometry;
use geometry::{Lens, Point};
pub use geometry::{MapShape, MapShapes, MapView};

/// What a click on a map chose: the area, and where in it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MapPlace {
    pub area: String,
    pub longitude: f64,
    pub latitude: f64,
}

/// A place marked on a map, with its name above it (none when empty).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MapMarker {
    pub longitude: f64,
    pub latitude: f64,
    pub label: String,
}

/// The names of a map's buttons, for their tooltips and for readers.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MapLabels {
    pub zoom_in: String,
    pub zoom_out: String,
    pub world: String,
}

/// The button that goes back to where the app asked the map to look: what it says, and what
/// it does, for its tooltip and for readers.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MapBack {
    pub text: String,
    pub name: String,
}

/// A move asked of a map by one of its buttons.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum MapMove {
    ZoomIn,
    ZoomOut,
    World,
    /// Where the app asked it to look.
    Back,
}

/// A name as shaped, and its size.
struct Written {
    layout: Layout,
    size: (f64, f64),
}
impl Written {
    fn new(
        text: &str,
        style: &nk_text::TextStyle,
        backend: &mut dyn nk_text::TextBackend,
    ) -> Result<Self, String> {
        let mut layout = backend.layout(text, style, f32::MAX)?;
        let size = layout.size(f32::MAX)?;
        Ok(Self {
            layout,
            size: (f64::from(size.width), f64::from(size.height)),
        })
    }
}

/// How long the map takes to glide to where a button, a key or the app sends it, in seconds.
const GLIDE: f64 = 0.32;
/// How far the pointer goes, in pixels, before a press is a drag.
const DRAG: f64 = 3.;
/// Points of a coast closer than this on screen are one.
const DETAIL: f64 = 0.6;

struct Glide {
    from: MapView,
    to: MapView,
    since: Option<Instant>,
}
struct Held {
    at: Point,
    view: MapView,
    moved: bool,
}
#[derive(Default)]
struct State {
    view: Option<MapView>,
    glide: Option<Glide>,
    /// Where the app last asked it to look.
    asked: Option<(MapView, u64)>,
    held: Option<Held>,
    /// The pointer, from the map's corner.
    pointer: Option<Point>,
    /// The area under the pointer.
    hover: Option<String>,
    /// The names, shaped once: by area, then the markers' in their order.
    names: HashMap<String, Written>,
    labels: Vec<Option<Written>>,
    back: Option<Written>,
    style: Option<nk_text::TextStyle>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MapArea {
    #[serde(skip)]
    pub shapes: MapShapes,
    /// The areas' names, as the person reads them.
    pub names: std::collections::BTreeMap<String, String>,
    pub selected: Option<String>,
    pub markers: Vec<MapMarker>,
    pub look: MapView,
    /// Counts the app's requests to go back to `look`.
    pub request: u64,
    pub back: Option<MapBack>,
}

fn state<'a>(cx: &'a mut Input<'_>) -> Option<&'a mut State> {
    cx.state.as_deref_mut()?.downcast_mut::<State>()
}

impl MapArea {
    fn lens(&self, s: Option<&State>, r: Rect, most: f64) -> Lens {
        let view = s.and_then(|s| s.view).unwrap_or(self.look);
        Lens::new(view, (r[2], r[3]), most)
    }
    fn lens_in(&self, cx: &Input<'_>) -> Option<Lens> {
        let read = cx.context?;
        let s = cx.state.as_deref().and_then(|s| s.downcast_ref::<State>());
        Some(self.lens(s, read.rect, read.look.tokens.map.max_zoom))
    }
    /// Shows `view` at once: a drag, the wheel.
    fn jump(&self, cx: &mut Input<'_>, view: MapView) {
        let Some(read) = cx.context else { return };
        let r = read.rect;
        let lens = Lens::new(view, (r[2], r[3]), read.look.tokens.map.max_zoom);
        if let Some(s) = state(cx) {
            s.glide = None;
            s.view = Some(lens.view);
            if s.held.is_none() {
                s.hover = s
                    .pointer
                    .and_then(|p| self.shapes.under(&lens, p))
                    .map(str::to_owned);
            }
        }
        cx.effects.redraw = true;
    }
    /// Glides to `view`, or goes there at once with reduced motion.
    fn glide(&self, cx: &mut Input<'_>, view: MapView) {
        let (Some(read), Some(lens)) = (cx.context, self.lens_in(cx)) else {
            return;
        };
        let to = Lens::new(view, lens.size, read.look.tokens.map.max_zoom).view;
        if cx.reduced {
            return self.jump(cx, to);
        }
        if to != lens.view
            && let Some(s) = state(cx)
        {
            s.glide = Some(Glide {
                from: lens.view,
                to,
                since: None,
            });
            cx.effects.redraw = true;
        }
    }
    /// Where it is going, or where it is: a second press of a key adds to the first.
    fn bound(&self, cx: &mut Input<'_>) -> Option<Lens> {
        let lens = self.lens_in(cx)?;
        let to = state(cx)?.glide.as_ref().map(|g| g.to);
        Some(Lens {
            view: to.unwrap_or(lens.view),
            ..lens
        })
    }
    fn go(&self, cx: &mut Input<'_>, step: MapMove) {
        let (Some(read), Some(lens)) = (cx.context, self.bound(cx)) else {
            return;
        };
        let t = read.look.tokens.map;
        let middle = (lens.size.0 / 2., lens.size.1 / 2.);
        let view = match step {
            MapMove::ZoomIn => lens.zoomed(t.step, middle, t.max_zoom),
            MapMove::ZoomOut => lens.zoomed(1. / t.step, middle, t.max_zoom),
            MapMove::World => MapView::WORLD,
            MapMove::Back => self.look,
        };
        cx.effects.handled = true;
        self.glide(cx, view);
    }
    fn choose(&self, cx: &mut Input<'_>, at: Point) {
        let Some(lens) = self.lens_in(cx) else { return };
        let Some(area) = self.shapes.under(&lens, at) else {
            return;
        };
        let (longitude, latitude) = lens.place(at);
        cx.effects.activate = true;
        cx.effects.value = Some(Value::Place(MapPlace {
            area: area.to_owned(),
            longitude,
            latitude,
        }));
    }
    /// The area a key press would choose.
    fn middle(&self, lens: &Lens) -> Option<&str> {
        self.shapes
            .under(lens, (lens.size.0 / 2., lens.size.1 / 2.))
    }
}

impl Component for MapArea {
    fn body(&self, cx: &Build<'_>) -> Node {
        Node::spacer(cx.key("area"))
    }
    fn frame(&self, look: ComponentContext<'_>) -> FrameSpec {
        let t = look.tokens.map;
        FrameSpec {
            least: (t.min_width, t.min_height),
        }
    }
    fn state(&self) -> Option<Box<dyn Any>> {
        Some(Box::<State>::default())
    }
    fn corner(&self) -> Corner {
        Corner::Token(Radius::Md)
    }
    fn cursor(&self, captured: bool) -> crate::CursorShape {
        if captured {
            crate::CursorShape::Grabbing
        } else {
            crate::CursorShape::Grab
        }
    }
    fn prepare(&self, cx: &mut Prepare<'_>) -> Result<(), String> {
        let style = cx.look.types.style(Type::Small, Weight::Medium);
        let s = cx
            .state
            .as_deref_mut()
            .and_then(|s| s.downcast_mut::<State>())
            .ok_or("missing map state")?;
        if s.style.as_ref() != Some(&style) {
            s.names.clear();
            s.labels.clear();
            s.back = None;
            s.style = Some(style.clone());
        }
        let mut shape = |text: &str| Written::new(text, &style, &mut *cx.text);
        match &self.back {
            None => s.back = None,
            Some(b) if s.back.as_ref().is_none_or(|l| l.layout.text() != b.text) => {
                s.back = Some(shape(&b.text)?);
            }
            _ => {}
        }
        s.names.retain(|id, _| self.names.contains_key(id));
        for (id, name) in &self.names {
            if !name.is_empty() && s.names.get(id).is_none_or(|l| l.layout.text() != name) {
                s.names.insert(id.clone(), shape(name)?);
            }
        }
        s.labels.resize_with(self.markers.len(), || None);
        for (label, m) in s.labels.iter_mut().zip(&self.markers) {
            if m.label.is_empty() {
                *label = None;
            } else if label.as_ref().is_none_or(|l| l.layout.text() != m.label) {
                *label = Some(shape(&m.label)?);
            }
        }
        Ok(())
    }
    /// After each layout: a new place to look from the app, and the next step of a glide.
    fn arrange(&self, cx: &mut Input<'_>) {
        let (now, asked) = (cx.now, (self.look, self.request));
        let Some(s) = state(cx) else { return };
        match s.asked.replace(asked) {
            None => {
                s.view = Some(self.look);
                return;
            }
            Some(before) if before != asked => {
                s.held = None;
                return self.glide(cx, self.look);
            }
            _ => {}
        }
        let Some(g) = &mut s.glide else { return };
        let since = *g.since.get_or_insert(now);
        let t = (now.saturating_duration_since(since).as_secs_f64() / GLIDE).min(1.);
        let (from, to) = (g.from, g.to);
        if t >= 1. {
            return self.jump(cx, to);
        }
        s.view = Some(from.towards(to, 1. - (1. - t).powi(3)));
        cx.effects.redraw = true;
    }
    fn pointer_motion(&self, cx: &mut Input<'_>, at: (f64, f64)) {
        let (Some(read), Some(lens)) = (cx.context, self.lens_in(cx)) else {
            return;
        };
        let p = (at.0 - read.rect[0], at.1 - read.rect[1]);
        let Some(s) = state(cx) else { return };
        // A layout sends the same point again: the land under it is not searched twice.
        if s.pointer.replace(p) == Some(p) || s.held.is_some() || s.glide.is_some() {
            return;
        }
        let hover = self.shapes.under(&lens, p);
        if s.hover.as_deref() != hover {
            s.hover = hover.map(str::to_owned);
            cx.effects.redraw = true;
        }
    }
    fn pointer_leave(&self, cx: &mut Input<'_>) {
        let Some(s) = state(cx) else { return };
        s.pointer = None;
        if s.hover.take().is_some() {
            cx.effects.redraw = true;
        }
    }
    fn scroll(&self, cx: &mut Input<'_>, pixels: f64) {
        let (Some(read), Some(lens)) = (cx.context, self.lens_in(cx)) else {
            return;
        };
        let most = read.look.tokens.map.max_zoom;
        let Some(at) = state(cx).and_then(|s| s.pointer) else {
            return;
        };
        let factor = (-pixels * 0.006).clamp(-1., 1.).exp();
        let view = Lens::new(lens.zoomed(factor, at, most), lens.size, most).view;
        // At either end the wheel is the page's again.
        if view.zoom != lens.view.zoom {
            cx.effects.handled = true;
            self.jump(cx, view);
        }
    }
    fn drag_behavior(&self, _cx: &Input<'_>) -> Option<Drag> {
        Some(Drag::offset())
    }
    fn drag_value(&self, cx: &mut Input<'_>, value: DragValue) {
        match value {
            DragValue::OffsetStarted => {
                let Some(lens) = self.lens_in(cx) else { return };
                if let Some(s) = state(cx) {
                    s.glide = None;
                    s.view = Some(lens.view);
                    s.held = s.pointer.map(|at| Held {
                        at,
                        view: lens.view,
                        moved: false,
                    });
                }
            }
            DragValue::OffsetChanged(dx, dy) => {
                let Some(lens) = self.lens_in(cx) else { return };
                let Some(held) = state(cx).and_then(|s| s.held.as_mut()) else {
                    return;
                };
                if held.moved || dx.hypot(dy) > DRAG {
                    held.moved = true;
                    let view = Lens {
                        view: held.view,
                        ..lens
                    }
                    .pulled(dx, dy);
                    self.jump(cx, view);
                }
            }
            DragValue::OffsetFinished(dx, dy) => {
                if let Some(held) = state(cx).and_then(|s| s.held.take())
                    && !held.moved
                    && dx.hypot(dy) <= DRAG
                {
                    self.choose(cx, held.at);
                }
            }
            _ => {}
        }
    }
    fn cancel(&self, state: Option<&mut dyn Any>) {
        if let Some(s) = state.and_then(|s| s.downcast_mut::<State>()) {
            s.held = None;
        }
    }
    fn key_event(&self, cx: &mut Input<'_>, key: &nk_wayland::Key) {
        if key.ctrl || key.alt {
            return;
        }
        let step = match key.text.as_str() {
            "+" | "=" => MapMove::ZoomIn,
            "-" | "−" => MapMove::ZoomOut,
            _ => return,
        };
        cx.effects.keyboard_focus = true;
        self.go(cx, step);
    }
    fn key(&self, cx: &mut Input<'_>, key: KeyInput) {
        let (Some(read), Some(lens)) = (cx.context, self.bound(cx)) else {
            return;
        };
        let step = read.look.tokens.map.key_step;
        let (w, h) = lens.size;
        // An arrow looks that way: the map goes the other.
        let (dx, dy) = match key {
            KeyInput::Left => (step * w, 0.),
            KeyInput::Right => (-step * w, 0.),
            KeyInput::Up => (0., step * h),
            KeyInput::Down => (0., -step * h),
            KeyInput::Home | KeyInput::LineStart => {
                cx.effects.keyboard_focus = true;
                return self.go(cx, MapMove::World);
            }
            KeyInput::End | KeyInput::LineEnd if self.back.is_some() => {
                cx.effects.keyboard_focus = true;
                return self.go(cx, MapMove::Back);
            }
            KeyInput::Activate => {
                cx.effects.handled = true;
                cx.effects.keyboard_focus = true;
                return self.choose(cx, (w / 2., h / 2.));
            }
            _ => return,
        };
        cx.effects.handled = true;
        cx.effects.keyboard_focus = true;
        self.glide(cx, lens.pulled(dx, dy));
    }
    fn request(&self, cx: &mut Input<'_>, request: Request) {
        match request {
            Request::Map(step) => self.go(cx, step),
            Request::Activate => self.key(cx, KeyInput::Activate),
            _ => {}
        }
    }
    fn semantics(&self, cx: &Read<'_>, n: &mut nk_a11y::Node, _: &mut Vec<SemanticChild>) {
        n.role = nk_a11y::Role::Image;
        // What Enter would choose, said as the map moves under the keyboard.
        if cx.focused {
            let s = cx.state.and_then(|s| s.downcast_ref::<State>());
            let lens = self.lens(s, cx.rect, cx.look.tokens.map.max_zoom);
            if let Some(name) = self.middle(&lens).and_then(|id| self.names.get(id)) {
                n.description = name.clone();
            }
        }
    }
    fn paint(&self, cx: &mut Paint<'_>, phase: PaintPhase) {
        if phase != PaintPhase::Under {
            return;
        }
        let r = cx.rect;
        let t = cx.look.tokens.map;
        let look = cx.look.tokens.look;
        let Some(s) = cx.state.and_then(|s| s.downcast_ref::<State>()) else {
            return;
        };
        let lens = self.lens(Some(s), r, t.max_zoom);
        let radius = self.corner().of(r[2], r[3], &cx.look.tokens.radii);
        let keyed = cx.interaction.focus_ring;
        let pointed = if keyed {
            self.middle(&lens)
        } else {
            s.hover.as_deref()
        };
        let fading = cx.alpha < 1.;
        cx.canvas.clip(rect(&cx.visible));
        if fading {
            cx.canvas.push_opacity(cx.alpha);
        }
        cx.canvas.clip_rounded_rect(rect(&r), radius);
        cx.canvas.rect(rect(&r), t.sea);
        self.paint_land(cx.canvas, &lens, r, &t, look.accent, pointed);
        // What is written on it, the first to take its room first.
        let mut taken = vec![tools_room(r, &t)];
        if let Some(back) = &s.back {
            let bottom = r[1] + r[3] - t.inset - t.button;
            taken.push([r[0] + t.inset, bottom, plate(back, cx.look).0, t.button]);
        }
        let live = cx.interaction.enabled;
        let ink = |ink: Ink| look.ink(if live { ink } else { Ink::Disabled });
        for (m, label) in self.markers.iter().zip(&s.labels) {
            let (x, y) = lens.point((m.longitude, m.latitude));
            if x < 0. || y < 0. || x > r[2] || y > r[3] {
                continue;
            }
            let at = (r[0] + x, r[1] + y);
            let halo = look.accent.with_alpha(t.halo_opacity as f32);
            cx.canvas.dot(at, t.halo, halo);
            cx.canvas
                .dot(at, t.marker + 2. * t.marker_ring, look.accent_fg);
            cx.canvas.dot(at, t.marker, look.accent);
            taken.push([at.0 - t.halo / 2., at.1 - t.halo / 2., t.halo, t.halo]);
            if let Some(label) = label {
                let (w, h) = plate(label, cx.look);
                let above = at.1 - t.halo / 2. - h;
                let box_ = [
                    (at.0 - w / 2.).clamp(r[0], (r[0] + r[2] - w).max(r[0])),
                    if above < r[1] {
                        at.1 + t.halo / 2.
                    } else {
                        above
                    },
                    w,
                    h,
                ];
                taken.push(box_);
                write_plate(cx.canvas, box_, label, &t, ink(Ink::Primary));
            }
        }
        // The pointed area by name, in the corner: its own may be off the map, or too long.
        if let Some(label) = pointed.and_then(|id| s.names.get(id)) {
            let (w, h) = plate(label, cx.look);
            let box_ = [r[0] + t.inset, r[1] + t.inset, w, h];
            taken.push(box_);
            write_plate(cx.canvas, box_, label, &t, ink(Ink::Primary));
        }
        self.write_names(cx.canvas, s, &lens, r, &mut taken, |chosen| {
            if chosen {
                look.accent_fg
            } else {
                ink(Ink::Secondary)
            }
        });
        if keyed {
            // The cross at the middle: what Enter chooses is under it.
            let (x, y) = (r[0] + r[2] / 2., r[1] + r[3] / 2.);
            for (width, color) in [(4., t.plate), (2., look.primary)] {
                for (dx, dy) in [(9., 0.), (0., 9.)] {
                    cx.canvas
                        .polyline(&[(x - dx, y - dy), (x + dx, y + dy)], width, color);
                }
            }
        }
        cx.canvas.pop_clip();
        if fading {
            cx.canvas.pop_opacity();
        }
        cx.canvas.pop_clip();
    }
}

impl MapArea {
    fn paint_land(
        &self,
        canvas: &mut Canvas,
        lens: &Lens,
        r: Rect,
        t: &crate::tokens::MapStyle,
        accent: Color,
        pointed: Option<&str>,
    ) {
        let (west, north) = lens.place((0., 0.));
        let (east, south) = lens.place(lens.size);
        for l in self.shapes.land() {
            let [w, s, e, n] = l.bounds;
            if w > east || e < west || s > north || n < south {
                continue;
            }
            let area = l.shape.area.as_deref();
            let color = if area.is_some() && area == self.selected.as_deref() {
                accent
            } else if area.is_some() && area == pointed {
                t.hover
            } else {
                t.land
            };
            let rings: Vec<Vec<Point>> = l
                .shape
                .rings
                .iter()
                .map(|ring| {
                    let mut out: Vec<Point> = Vec::new();
                    for &p in ring {
                        let (x, y) = lens.point(p);
                        let p = (r[0] + x, r[1] + y);
                        if out
                            .last()
                            .is_none_or(|q| (p.0 - q.0).abs() + (p.1 - q.1).abs() >= DETAIL)
                        {
                            out.push(p);
                        }
                    }
                    out.extend(out.first().copied());
                    out
                })
                .collect();
            canvas.polygon(&rings, color);
            for ring in &rings {
                canvas.polyline(ring, t.border_width, t.border);
            }
        }
    }
    /// The areas' names, the largest first, each where it fits its land and nothing else is
    /// written.
    fn write_names(
        &self,
        canvas: &mut Canvas,
        s: &State,
        lens: &Lens,
        r: Rect,
        taken: &mut Vec<Rect>,
        ink: impl Fn(bool) -> Color,
    ) {
        let k = lens.scale();
        let mut fits: Vec<(f64, &str, &Written)> = s
            .names
            .iter()
            .filter_map(|(id, name)| {
                let [w, south, e, n] = self.shapes.main(id)?;
                let (width, height) = ((e - w) * k, (n - south) * k);
                (width >= name.size.0 && height >= 1.5 * name.size.1).then_some((
                    width * height,
                    id.as_str(),
                    name,
                ))
            })
            .collect();
        fits.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(b.1)));
        for (_, id, name) in fits {
            let Some(heart) = self.shapes.center(id) else {
                continue;
            };
            let (w, h) = name.size;
            let (x, y) = lens.point(heart);
            let box_ = [r[0] + x - w / 2., r[1] + y - h / 2., w, h];
            const ROOM: f64 = 6.;
            let inside = x - w / 2. >= ROOM
                && y - h / 2. >= ROOM
                && x + w / 2. <= r[2] - ROOM
                && y + h / 2. <= r[3] - ROOM;
            // Over its own land or the sea, never into a neighbour's.
            let strays = [x - w / 2., x + w / 2.].iter().any(|&x| {
                let (lon, lat) = lens.place((x, y));
                self.shapes.at(lon, lat).is_some_and(|other| other != id)
            });
            if !inside || strays || taken.iter().any(|t| meet(*t, box_, ROOM)) {
                continue;
            }
            taken.push(box_);
            let color = ink(self.selected.as_deref() == Some(id));
            write(canvas, name, (box_[0], box_[1]), color);
        }
    }
}

fn meet(a: Rect, b: Rect, room: f64) -> bool {
    a[0] < b[0] + b[2] + room
        && b[0] < a[0] + a[2] + room
        && a[1] < b[1] + b[3] + room
        && b[1] < a[1] + a[3] + room
}
/// The room of a name on its plate.
fn plate(label: &Written, look: ComponentContext<'_>) -> (f64, f64) {
    let gap = &look.tokens.spacing;
    (
        label.size.0 + 2. * gap.px(crate::Space::S3),
        label.size.1 + 2. * gap.px(crate::Space::S1),
    )
}
fn write(canvas: &mut Canvas, label: &Written, at: Point, ink: Color) {
    if let Err(e) = canvas.layout(&label.layout, (at.0 as f32, at.1 as f32), ink) {
        crate::diagnostics::critical(format!("a map's name could not be drawn: {e}"));
    }
}
fn write_plate(
    canvas: &mut Canvas,
    r: Rect,
    label: &Written,
    t: &crate::tokens::MapStyle,
    ink: Color,
) {
    canvas.rounded_rect(rect(&r), r[3] / 2., t.plate);
    canvas.rounded_ring(rect(&r), r[3] / 2., t.plate_edge_width, t.plate_edge);
    let at = (
        r[0] + (r[2] - label.size.0) / 2.,
        r[1] + (r[3] - label.size.1) / 2.,
    );
    write(canvas, label, at, ink);
}
/// Where the buttons lie, in the map's own corner.
fn tools_room(r: Rect, t: &crate::tokens::MapStyle) -> Rect {
    [
        r[0] + r[2] - t.inset - t.button,
        r[1] + t.inset,
        t.button,
        3. * t.button,
    ]
}

/// The whole map: what is drawn and, over its corner, its buttons.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MapFrame {
    pub owner: Key,
    pub name: String,
    pub description: String,
    pub action: String,
    pub disabled: bool,
    pub labels: MapLabels,
    pub area: MapArea,
}
impl Component for MapFrame {
    fn contains_controls(&self) -> bool {
        true
    }
    fn body(&self, cx: &Build<'_>) -> Node {
        let t = &cx.look.tokens.map;
        let k = |part: &str| Key(format!("{}/{part}", self.owner.0));
        let area = Node::control(
            self.owner.clone(),
            self.name.clone(),
            self.action.clone(),
            Node::spacer(k("body")),
        )
        .part(Part::MapArea(self.area.clone()))
        .description(self.description.clone())
        .enabled(!self.disabled);
        let tool = |part: &str, name: &str, step: MapMove| {
            Node::control(k(part), name.to_owned(), "", Node::spacer(k("tool")))
                .part(Part::MapTool(MapTool {
                    owner: self.owner.clone(),
                    step,
                    text: None,
                    enabled: !self.disabled,
                }))
                .enabled(!self.disabled)
                .pointer_only()
                .tooltip(name)
        };
        let l = &self.labels;
        let tools = Node::drawing(
            k("tools"),
            Part::MapTools(MapTools {
                tools: vec![
                    tool("zoom-in", &l.zoom_in, MapMove::ZoomIn),
                    tool("zoom-out", &l.zoom_out, MapMove::ZoomOut),
                    tool("world", &l.world, MapMove::World),
                ],
            }),
        )
        .margin_px(t.inset, t.inset);
        let map = Node::overlay(cx.key("map"), area).layer(
            Align::End,
            Align::Start,
            crate::Padding::default(),
            tools,
        );
        let Some(back) = &self.area.back else {
            return map;
        };
        let button = Node::control(k("back"), back.name.clone(), "", Node::spacer(k("tool")))
            .part(Part::MapTool(MapTool {
                owner: self.owner.clone(),
                step: MapMove::Back,
                text: Some(back.text.clone()),
                enabled: !self.disabled,
            }))
            .enabled(!self.disabled)
            .description(back.text.clone())
            .pointer_only()
            .tooltip(back.name.clone());
        let plate = Node::drawing(
            k("back/plate"),
            Part::MapTools(MapTools {
                tools: vec![button],
            }),
        )
        .margin_px(t.inset, t.inset);
        map.layer(Align::Start, Align::End, crate::Padding::default(), plate)
    }
}

/// The plate the buttons share.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MapTools {
    pub tools: Vec<Node>,
}
impl Component for MapTools {
    fn contains_controls(&self) -> bool {
        true
    }
    fn body(&self, cx: &Build<'_>) -> Node {
        Node::column(cx.key("column"), self.tools.clone())
    }
    fn paint(&self, cx: &mut Paint<'_>, phase: PaintPhase) {
        if phase == PaintPhase::Under {
            let r = cx.rect;
            let radius = Corner::Token(Radius::Sm).of(r[2], r[3], &cx.look.tokens.radii);
            let t = cx.look.tokens.map;
            let (plate, edge) = (cx.ink(t.plate), cx.ink(t.plate_edge));
            cx.canvas.clip(rect(&cx.visible));
            cx.canvas.rounded_rect(rect(&r), radius, plate);
            cx.canvas
                .rounded_ring(rect(&r), radius, t.plate_edge_width, edge);
            cx.canvas.pop_clip();
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MapTool {
    pub owner: Key,
    pub step: MapMove,
    /// What it says, instead of a glyph.
    pub text: Option<String>,
    pub enabled: bool,
}
impl Component for MapTool {
    fn body(&self, cx: &Build<'_>) -> Node {
        let t = &cx.look.tokens.map;
        let ink = if self.enabled {
            Ink::Primary
        } else {
            Ink::Disabled
        };
        if let Some(text) = &self.text {
            let style = cx.look.types.style(Type::Small, Weight::Medium);
            return Node::text(cx.key("text"), text.clone(), style)
                .ink(ink)
                .down(Align::Center)
                .margin_px(0., cx.look.tokens.spacing.px(crate::Space::S3));
        }
        let glyph = match self.step {
            MapMove::ZoomIn => "nd-zoom-in",
            MapMove::ZoomOut => "nd-zoom-out",
            MapMove::World | MapMove::Back => "nd-globe",
        };
        Node::icon(cx.key("glyph"), glyph, t.glyph)
            .ink(ink)
            .across(Align::Center)
            .down(Align::Center)
    }
    fn frame(&self, look: ComponentContext<'_>) -> FrameSpec {
        let side = look.tokens.map.button;
        FrameSpec {
            least: (side, side),
        }
    }
    fn corner(&self) -> Corner {
        Corner::Token(Radius::Sm)
    }
    fn press_behavior(&self) -> Option<Press> {
        Some(Press)
    }
    fn activate(&self, cx: &mut Input<'_>) {
        cx.effects.handled = true;
        cx.effects.host.push(HostRequest::Respond {
            owner: self.owner.clone(),
            request: Request::Map(self.step),
        });
    }
    fn paint(&self, cx: &mut Paint<'_>, phase: PaintPhase) {
        if phase != PaintPhase::Under || !cx.interaction.enabled {
            return;
        }
        if cx.interaction.hover || cx.interaction.pressed {
            let r = cx.rect;
            let radius = self.corner().of(r[2], r[3], &cx.look.tokens.radii);
            let wash = cx.ink(cx.look.tokens.button.hover);
            cx.canvas.rounded_rect(rect(&r), radius, wash);
        }
    }
}
