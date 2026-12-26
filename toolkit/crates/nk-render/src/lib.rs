// SPDX-License-Identifier: LGPL-3.0-or-later
//! CPU painting only. Layout, glyph IDs, face index and normalized coordinates
//! come unchanged from nk-text; this crate never shapes or discovers fonts.
mod retained;
use retained::{Command, Recording};
pub use retained::{Kept, RetainedFrame};

use nk_text::{GlyphRun, Layout, Rect};
use std::{cell::RefCell, sync::Arc};
use vello_cpu::{
    Glyph, Pixmap, PixmapMut, RasterizerSettings, RenderContext, Resources,
    color::AlphaColor,
    color::Srgb,
    kurbo::{Affine, BezPath, Cap, Join, Rect as BoxRect, Stroke},
    peniko::{Fill, FontData},
};

pub type Color = AlphaColor<Srgb>;
pub fn rgba(r: u8, g: u8, b: u8, a: u8) -> Color {
    Color::from_rgba8(r, g, b, a)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ImageFit {
    /// Whole, in proportion.
    Contain,
    /// Filling the bounds in proportion, cut where it is longer than they are.
    Cover,
    /// Whole and filling the bounds, each side by its own scale: a gradient, never a picture.
    Stretch,
}
#[derive(Clone, Debug)]
pub struct Raster {
    pixels: Arc<Pixmap>,
    width: u16,
    height: u16,
}
impl PartialEq for Raster {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.pixels, &other.pixels)
    }
}
impl Raster {
    pub fn from_rgba(width: u16, height: u16, pixels: Vec<u8>) -> Result<Self, String> {
        if width == 0 || height == 0 || pixels.len() != usize::from(width) * usize::from(height) * 4
        {
            return Err("invalid RGBA image dimensions/buffer".into());
        }
        let pixels = pixels.into_boxed_slice().into_vec();
        Ok(Self {
            pixels: Arc::new(Pixmap::from_parts(
                pixels,
                width,
                height,
                vello_cpu::PixelMetadata::new(vello_cpu::peniko::ImageAlphaType::Alpha, true),
            )),
            width,
            height,
        })
    }
    pub fn size(&self) -> (u16, u16) {
        (self.width, self.height)
    }
    /// Overwrites the pixels with zeros before they are freed, for a picture that must
    /// not linger in memory (a window's content). False when another holder still shares
    /// them: they are freed when the last one lets go, unwiped.
    pub fn wipe(self) -> bool {
        match Arc::try_unwrap(self.pixels) {
            Ok(mut pixmap) => {
                pixmap.data_as_u8_slice_mut().fill(0);
                true
            }
            Err(_) => false,
        }
    }
}
thread_local! {
    // Each paint thread retains its own Vello glyph caches between scenes.
    static RESOURCES: RefCell<Resources> = RefCell::new(Resources::new());
}

fn renderer_font(run: &GlyphRun) -> FontData {
    FontData::new(run.font.data.clone(), run.font.index)
}

fn renderer_coords(run: &GlyphRun) -> Vec<i16> {
    // Skrifa stores the default location as an empty slice. Glifo matches the
    // incoming coordinates against that slice when looking up the hinter.
    if run.font.variations.iter().all(|axis| axis.normalized == 0) {
        return Vec::new();
    }
    run.font
        .variations
        .iter()
        .map(|axis| axis.normalized)
        .collect()
}

pub struct Canvas {
    context: RenderContext,
    scale: f64,
    /// The logical point at the canvas's top left: what is laid out in a window's
    /// coordinates paints into a layer placed at `origin` (`Canvas::at`).
    origin: (f64, f64),
    /// What is painted now is scaled about a point (`push_zoom`): the stack's product.
    zoom: Vec<Affine>,
    recording: Option<Recording>,
}
impl Canvas {
    pub fn new(width: u16, height: u16, scale: f64) -> Self {
        Self::at(width, height, scale, (0., 0.))
    }
    /// A canvas whose top left is the logical point `origin`: a layer at `origin` in its
    /// window paints what lies under it in the window's coordinates.
    pub fn at(width: u16, height: u16, scale: f64, origin: (f64, f64)) -> Self {
        let mut context = RenderContext::new(width, height);
        context.set_transform(Affine::scale(scale) * Affine::translate((-origin.0, -origin.1)));
        Self {
            context,
            scale,
            origin,
            zoom: Vec::new(),
            recording: None,
        }
    }
    fn base(&self) -> Affine {
        Affine::scale(self.scale)
            * Affine::translate((-self.origin.0, -self.origin.1))
            * self.zoom.last().copied().unwrap_or(Affine::IDENTITY)
    }
    fn record(&mut self, bounds: Option<Rect>, command: impl FnOnce() -> Command) -> bool {
        let transform = self.base();
        let Some(recording) = &mut self.recording else {
            return false;
        };
        recording.paint(command(), bounds, transform);
        true
    }

    fn scope(&mut self, command: Command) -> bool {
        let transform = self.base();
        let Some(recording) = &mut self.recording else {
            return false;
        };
        recording.scope(command, transform);
        true
    }

    /// What is painted inside `r` (logical px) is a page scrolled down by `offset`. It draws
    /// nothing: a frame that is kept (`RetainedFrame`) moves the pixels it has when only the
    /// offset changed, and paints what came into view.
    pub fn scrolled(&mut self, r: impl Into<Rect>, offset: f64) {
        if !self.zoom.is_empty() {
            return;
        }
        let r = self.base().transform_rect_bbox(rect(r.into()).abs());
        let offset = offset * self.scale;
        if let Some(recording) = &mut self.recording {
            recording.scrolls.push((r, offset));
        }
    }

    /// Everything painted until `pop_zoom` is scaled by `k` about `pivot` (logical px): a panel
    /// appearing (`nk::Transition`) grows about the point it hangs from. Paint only: what is hit
    /// and laid out stays where it is.
    pub fn push_zoom(&mut self, pivot: (f64, f64), k: f64) {
        let z = self.zoom.last().copied().unwrap_or(Affine::IDENTITY)
            * Affine::translate(pivot)
            * Affine::scale(k)
            * Affine::translate((-pivot.0, -pivot.1));
        self.zoom.push(z);
        if !self.scope(Command::Zoom(pivot, k)) {
            self.context.set_transform(self.base());
        }
    }
    pub fn pop_zoom(&mut self) {
        self.zoom.pop();
        if !self.scope(Command::EndZoom) {
            self.context.set_transform(self.base());
        }
    }
    pub fn image(&mut self, image: &Raster, bounds: Rect, fit: ImageFit) {
        if self.record(Some(bounds), || Command::Image(image.clone(), bounds, fit)) {
            return;
        }
        if bounds.width <= 0. || bounds.height <= 0. {
            return;
        }
        let sx = bounds.width as f64 / f64::from(image.width);
        let sy = bounds.height as f64 / f64::from(image.height);
        let (sx, sy) = match fit {
            ImageFit::Contain => (sx.min(sy), sx.min(sy)),
            ImageFit::Cover => (sx.max(sy), sx.max(sy)),
            ImageFit::Stretch => (sx, sy),
        };
        let x = bounds.x as f64 + (bounds.width as f64 - f64::from(image.width) * sx) / 2.;
        let y = bounds.y as f64 + (bounds.height as f64 - f64::from(image.height) * sy) / 2.;
        self.clip(bounds);
        self.context.set_paint(vello_cpu::Image {
            image: vello_cpu::ImageSource::Pixmap(image.pixels.clone()),
            sampler: vello_cpu::peniko::ImageSampler::default(),
        });
        self.context
            .set_paint_transform(Affine::translate((x, y)) * Affine::scale_non_uniform(sx, sy));
        self.context.fill_rect(&BoxRect::new(
            x,
            y,
            x + f64::from(image.width) * sx,
            y + f64::from(image.height) * sy,
        ));
        self.context.reset_paint_transform();
        self.pop_clip();
    }
    pub fn rect(&mut self, r: impl Into<Rect>, color: Color) {
        let r = r.into();
        if self.record(Some(r), || Command::Rect(r, color)) {
            return;
        }
        self.context.set_paint(color);
        self.context.fill_rect(&rect(r));
    }
    pub fn rounded_rect(&mut self, r: impl Into<Rect>, radius: f64, color: Color) {
        let r = r.into();
        if self.record(Some(r), || Command::Round(r, radius, color)) {
            return;
        }
        self.context.set_paint(color);
        self.context
            .fill_path(&corner_path(rect(r), radius, self.scale));
    }
    /// `r` filled all round a hole, `hole` rounded by `radius` with the same continuous
    /// corners as `rounded_rect`: what lies outside a frame, veiled (an image cropper's).
    pub fn rect_around(&mut self, r: Rect, hole: Rect, radius: f64, color: Color) {
        if self.record(None, || Command::Around(r, hole, radius, color)) {
            return;
        }
        let b = rect(r);
        let mut path = BezPath::new();
        path.move_to((b.x0, b.y0));
        path.line_to((b.x1, b.y0));
        path.line_to((b.x1, b.y1));
        path.line_to((b.x0, b.y1));
        path.close_path();
        path.extend(corner_path(rect(hole), radius, self.scale));
        self.context.set_paint(color);
        self.context.set_fill_rule(Fill::EvenOdd);
        self.context.fill_path(&path);
        self.context.set_fill_rule(Fill::NonZero);
    }
    /// An inward stroke follows the element silhouette without changing hit geometry.
    pub fn rounded_ring(&mut self, r: impl Into<Rect>, radius: f64, width: f64, color: Color) {
        let r = r.into();
        if self.record(None, || Command::Ring(r, radius, width, color)) {
            return;
        }
        if width <= 0. {
            return;
        }
        let inset = width.min(r.width.min(r.height) as f64) / 2.;
        let bounds = rect(r).inset(-inset);
        self.context.set_stroke(Stroke::new(width));
        self.context.set_paint(color);
        self.context
            .stroke_path(&corner_path(bounds, (radius - inset).max(0.), self.scale));
    }
    /// An inward ring with independent top-left, top-right, bottom-right and
    /// bottom-left radii. Uses the same continuous corners as rounded_rect.
    pub fn rounded_ring_corners(&mut self, r: Rect, corners: [f64; 4], width: f64, color: Color) {
        if self.record(Some(r), || Command::RingCorners(r, corners, width, color)) {
            return;
        }
        if width <= 0. || r.width <= 0. || r.height <= 0. {
            return;
        }
        let inset = width.min(r.width.min(r.height) as f64) / 2.;
        let b = rect(r).inset(-inset);
        let mut path = BezPath::new();
        for (quarter, index) in [1, 2, 3, 0].into_iter().enumerate() {
            let mut points = nidara_corner::outline(
                b.width(),
                b.height(),
                (corners[index] - inset).max(0.),
                0.5 / self.scale.max(1.),
            );
            // outline's zero-radius rectangle starts at top-left; the curved
            // outline starts at top-right. Keep this method's quarter order.
            if points.len() == 4 {
                points.rotate_left(1);
            }
            let n = points.len() / 4;
            for p in &points[quarter * n..(quarter + 1) * n] {
                let point = (b.x0 + p[0], b.y0 + p[1]);
                if path.elements().is_empty() {
                    path.move_to(point);
                } else {
                    path.line_to(point);
                }
            }
        }
        path.close_path();
        // This is an inward ring. Keep the CPU stroke rasterizer within that
        // contract: some dimensions emit a rectangular tail outside the path's
        // bounds (e.g. 180x56 at 48,434), even with round joins.
        self.clip(r);
        self.context.set_stroke(Stroke::new(width));
        self.context.set_paint(color);
        self.context.stroke_path(&path);
        self.pop_clip();
    }
    /// Everything painted until `pop_opacity` is composited as one layer at `alpha`, so a
    /// picture fades with what it belongs to.
    pub fn push_opacity(&mut self, alpha: f64) {
        if self.scope(Command::Opacity(alpha)) {
            return;
        }
        self.context.push_opacity_layer(alpha.clamp(0., 1.) as f32);
    }
    pub fn pop_opacity(&mut self) {
        if self.scope(Command::EndOpacity) {
            return;
        }
        self.context.pop_layer();
    }
    pub fn clip(&mut self, r: Rect) {
        if self.scope(Command::Clip(r)) {
            return;
        }
        self.context.push_clip_rect(&rect(r));
    }
    /// Content, not material: a clockwise meter arc with round stroke ends, from the top.
    pub fn progress_arc(
        &mut self,
        center: (f64, f64),
        radius: f64,
        width: f64,
        fraction: f64,
        color: Color,
    ) {
        self.arc(center, radius, width, 0., fraction, color);
    }
    /// A clockwise arc with round stroke ends: `fraction` of the circle, starting `start` of a
    /// turn clockwise from the top.
    pub fn arc(
        &mut self,
        center: (f64, f64),
        radius: f64,
        width: f64,
        start: f64,
        fraction: f64,
        color: Color,
    ) {
        if self.record(None, || {
            Command::Arc(center, radius, width, start, fraction, color)
        }) {
            return;
        }
        if ![center.0, center.1, radius, width, start, fraction]
            .iter()
            .all(|n| n.is_finite())
            || radius <= 0.
            || width <= 0.
        {
            return;
        }
        let fraction = fraction.clamp(0., 1.);
        if fraction == 0. {
            return;
        }
        let count = (fraction * 192.).ceil().max(2.) as usize;
        let mut path = BezPath::new();
        for i in 0..=count {
            let angle = std::f64::consts::TAU * (start + fraction * i as f64 / count as f64)
                - std::f64::consts::FRAC_PI_2;
            let p = (
                center.0 + radius * angle.cos(),
                center.1 + radius * angle.sin(),
            );
            if i == 0 {
                path.move_to(p);
            } else {
                path.line_to(p);
            }
        }
        self.context
            .set_stroke(Stroke::new(width).with_caps(Cap::Round));
        self.context.set_paint(color);
        self.context.stroke_path(&path);
    }
    pub fn clip_rounded_rect(&mut self, r: Rect, radius: f64) {
        if self.scope(Command::RoundClip(r, radius)) {
            return;
        }
        self.context
            .push_clip_path(&corner_path(rect(r), radius, self.scale));
    }
    pub fn pop_clip(&mut self) {
        if self.scope(Command::EndClip) {
            return;
        }
        self.context.pop_clip();
    }
    /// Horizontal separator thickness is specified in physical pixels.
    pub fn horizontal_rule(&mut self, mut r: Rect, pixels: f64, color: Color) {
        r.y = ((r.y as f64 * self.scale).round() / self.scale) as f32;
        r.height = (pixels / self.scale) as f32;
        self.rect(r, color);
    }
    /// Device pixels per logical pixel.
    pub fn scale(&self) -> f64 {
        self.scale
    }
    /// Vertical separator thickness is specified in physical pixels.
    pub fn vertical_rule(&mut self, mut r: Rect, pixels: f64, color: Color) {
        r.x = ((r.x as f64 * self.scale).round() / self.scale) as f32;
        r.width = (pixels / self.scale) as f32;
        self.rect(r, color);
    }
    /// A round dot about `diameter` across, rounded to whole physical pixels on the device
    /// grid nearest `center`, so its edge is the same on every side (a dot between pixels
    /// comes out blurred and uneven).
    pub fn dot(&mut self, center: (f64, f64), diameter: f64, color: Color) {
        let r = snapped_dot(center, diameter, self.scale);
        self.rounded_rect(r, f64::from(r.width) / 2., color);
    }
    /// An open line through `points`, `width` wide, its ends and joints round: a drawn mark
    /// (a checkbox's tick) rather than a glyph from a theme.
    pub fn polyline(&mut self, points: &[(f64, f64)], width: f64, color: Color) {
        if self.record(None, || Command::Line(points.to_vec(), width, color)) {
            return;
        }
        let Some((first, rest)) = points.split_first() else {
            return;
        };
        if width <= 0. || rest.is_empty() {
            return;
        }
        let mut path = BezPath::new();
        path.move_to(*first);
        for p in rest {
            path.line_to(*p);
        }
        self.context.set_stroke(
            Stroke::new(width)
                .with_caps(Cap::Round)
                .with_join(Join::Round),
        );
        self.context.set_paint(color);
        self.context.stroke_path(&path);
    }
    /// Fill closed rings using even-odd parity, including holes.
    pub fn polygon(&mut self, rings: &[Vec<(f64, f64)>], color: Color) {
        if self.record(None, || Command::Polygon(rings.to_vec(), color)) {
            return;
        }
        let mut path = BezPath::new();
        for ring in rings {
            if let Some((first, rest)) = ring.split_first() {
                path.move_to(*first);
                for p in rest {
                    path.line_to(*p);
                }
                path.close_path();
            }
        }
        self.context.set_fill_rule(Fill::EvenOdd);
        self.context.set_paint(color);
        self.context.fill_path(&path);
        self.context.set_fill_rule(Fill::NonZero);
    }
    pub fn caret(&mut self, mut r: Rect, color: Color) {
        // Exactly one physical pixel at every fractional scale.
        r.x = ((r.x as f64 * self.scale).round() / self.scale) as f32;
        r.width = (1.0 / self.scale) as f32;
        self.rect(r, color);
    }
    pub fn selection(&mut self, rects: &[Rect], origin: (f32, f32), color: Color) {
        for r in rects {
            self.rect(offset(*r, origin), color);
        }
    }
    pub fn layout(
        &mut self,
        layout: &Layout,
        origin: (f32, f32),
        color: Color,
    ) -> Result<(), String> {
        for run in layout.glyph_runs() {
            self.glyph_run(run, origin, color)?;
        }
        Ok(())
    }
    pub fn glyph_run(
        &mut self,
        run: &GlyphRun,
        origin: (f32, f32),
        color: Color,
    ) -> Result<(), String> {
        if self.record(None, || Command::Glyphs(run.clone(), origin, color)) {
            return Ok(());
        }
        let font = renderer_font(run);
        let coords = renderer_coords(run);
        self.context.set_paint(color);
        RESOURCES.with(|resources| {
            self.context
                .glyph_run(&mut resources.borrow_mut(), &font)
                .font_size(run.size)
                .glyph_transform(Affine::skew(-run.skew_degrees.to_radians() as f64, 0.))
                .normalized_coords(&coords)
                .fill_glyphs(run.glyphs.iter().map(|&(id, x, y)| Glyph {
                    id,
                    x: x + origin.0,
                    y: y + origin.1,
                }))
                .map_err(|e| format!("glyph rasterization: {e:?}"))
        })
    }
    /// A symbolic icon in one ink, its own units fitted into `r` (nk-icons: vector shapes,
    /// sharp at any scale). Painted opaque into a layer that takes the ink's alpha, as GTK
    /// composites a symbolic icon: where two strokes cross, a half-transparent ink is not laid
    /// twice. Each shape's own opacity still multiplies inside the layer.
    pub fn icon(&mut self, icon: &nk_icons::Icon, r: Rect, color: Color) {
        if self.record(None, || Command::Icon(icon.clone(), r, color)) {
            return;
        }
        let (w, h) = icon.size;
        if w <= 0. || h <= 0. {
            return;
        }
        let alpha = color.components[3];
        let color = color.with_alpha(1.);
        self.context.push_opacity_layer(alpha);
        let fit = self.base()
            * Affine::translate((r.x as f64, r.y as f64))
            * Affine::scale_non_uniform((r.width / w) as f64, (r.height / h) as f64);
        self.context.set_transform(fit);
        for shape in &icon.shapes {
            let path = bez(&shape.segments);
            let fill = |c: &mut Self| {
                if let Some(f) = shape.fill {
                    c.context.set_fill_rule(if f.even_odd {
                        Fill::EvenOdd
                    } else {
                        Fill::NonZero
                    });
                    c.context.set_paint(color.multiply_alpha(f.opacity));
                    c.context.fill_path(&path);
                }
            };
            let stroke = |c: &mut Self| {
                if let Some(k) = shape.stroke {
                    let mut s = Stroke::new(k.width as f64).with_caps(match k.cap {
                        nk_icons::Cap::Butt => Cap::Butt,
                        nk_icons::Cap::Round => Cap::Round,
                        nk_icons::Cap::Square => Cap::Square,
                    });
                    s = s.with_join(match k.join {
                        nk_icons::Join::Miter => Join::Miter,
                        nk_icons::Join::Round => Join::Round,
                        nk_icons::Join::Bevel => Join::Bevel,
                    });
                    s.miter_limit = k.miter_limit as f64;
                    c.context.set_stroke(s);
                    c.context.set_paint(color.multiply_alpha(k.opacity));
                    c.context.stroke_path(&path);
                }
            };
            if shape.stroke_first {
                stroke(self);
                fill(self);
            } else {
                fill(self);
                stroke(self);
            }
        }
        self.context.set_fill_rule(Fill::NonZero);
        self.context.set_transform(self.base());
        self.context.pop_layer();
    }
    /// Native-endian wl_shm ARGB8888: premultiplied, sRGB encoded.
    pub fn finish(self) -> Vec<u8> {
        self.finish_with_left_crop(0)
    }

    /// Omit a known-transparent left margin while rasterizing in scene coordinates.
    /// The omitted columns are transparent in the full-size output buffer.
    pub fn finish_with_left_crop(mut self, left: u16) -> Vec<u8> {
        self.context.flush();
        let width = self.context.width();
        let height = self.context.height();
        let left = left.min(width.saturating_sub(1));
        let stride = usize::from(width) * 4;
        let mut bytes = vec![0; stride * usize::from(height)];
        if height > 0 {
            self.raster_region(
                [left, 0, width - left, height],
                &mut bytes[usize::from(left) * 4..],
                stride,
            );
        }
        bytes
    }

    /// Rasterize a device-pixel rectangle without translating the scene's
    /// drawing coordinates. The destination starts at the rectangle's origin. The
    /// context is flushed first, once for all the rectangles of a frame.
    fn raster_region(&self, [x, y, width, height]: [u16; 4], bytes: &mut [u8], stride: usize) {
        if width == 0 || height == 0 {
            return;
        }
        // Rows without a gap are drawn where they stay: no second buffer to reserve and read
        // back, which at 4K costs as much as the drawing.
        let bytes_len = usize::from(width) * usize::from(height) * 4;
        let whole_rows = stride == usize::from(width) * 4;
        let mut apart = if whole_rows {
            Vec::new()
        } else {
            vec![0; bytes_len]
        };
        let target = if whole_rows {
            &mut bytes[..bytes_len]
        } else {
            &mut apart[..]
        };
        RESOURCES.with(|resources| {
            self.context.render_with(
                PixmapMut::new(width, height, target).expect("a buffer of the region's size"),
                &mut resources.borrow_mut(),
                RasterizerSettings {
                    offset: (-i32::from(x), -i32::from(y)),
                    ..RasterizerSettings::default()
                },
            )
        });
        if whole_rows {
            for pixel in target.as_chunks_mut::<4>().0 {
                *pixel = argb(*pixel);
            }
            return;
        }
        let row = usize::from(width) * 4;
        for (from, to) in apart.chunks_exact(row).zip(bytes.chunks_mut(stride)) {
            let (from, to) = (from.as_chunks::<4>().0, to.as_chunks_mut::<4>().0);
            for (from, to) in from.iter().zip(to) {
                *to = argb(*from);
            }
        }
    }
}
/// A pixel of the raster (R, G, B, A) as wl_shm's native-endian ARGB8888.
fn argb([r, g, b, a]: [u8; 4]) -> [u8; 4] {
    u32::from_be_bytes([a, r, g, b]).to_ne_bytes()
}
fn bez(segments: &[nk_icons::Segment]) -> BezPath {
    use nk_icons::Segment as S;
    let p = |p: nk_icons::Point| (p.x as f64, p.y as f64);
    let mut path = BezPath::new();
    for s in segments {
        match *s {
            S::Move(a) => path.move_to(p(a)),
            S::Line(a) => path.line_to(p(a)),
            S::Quad(a, b) => path.quad_to(p(a), p(b)),
            S::Cubic(a, b, c) => path.curve_to(p(a), p(b), p(c)),
            S::Close => path.close_path(),
        }
    }
    path
}
/// A box with the desktop's one corner (`nidara_corner`): no jump in curvature where the
/// edge turns, the same curve Hyalo draws the glass with.
fn corner_path(b: BoxRect, radius: f64, scale: f64) -> BezPath {
    let points = nidara_corner::outline(b.width(), b.height(), radius, 0.5 / scale.max(1.));
    let mut path = BezPath::new();
    for (i, p) in points.iter().enumerate() {
        let p = (b.x0 + p[0], b.y0 + p[1]);
        if i == 0 {
            path.move_to(p);
        } else {
            path.line_to(p);
        }
    }
    path.close_path();
    path
}
fn rect(r: Rect) -> BoxRect {
    BoxRect::new(
        r.x as f64,
        r.y as f64,
        (r.x + r.width) as f64,
        (r.y + r.height) as f64,
    )
}
/// A whole number of physical pixels across, its corner on a physical pixel.
pub fn snapped_dot(center: (f64, f64), diameter: f64, scale: f64) -> Rect {
    let d = (diameter * scale).round().max(1.);
    let corner = |v: f64| (v * scale - d / 2.).round() / scale;
    Rect {
        x: corner(center.0) as f32,
        y: corner(center.1) as f32,
        width: (d / scale) as f32,
        height: (d / scale) as f32,
    }
}
pub fn offset(mut r: Rect, origin: (f32, f32)) -> Rect {
    r.x += origin.0;
    r.y += origin.1;
    r
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_left_crop_preserves_antialiasing_in_scene_coordinates() {
        for scale in [1., 1.25] {
            let scene = || {
                let mut canvas = Canvas::new(192, 96, scale);
                for (y, color) in [
                    (7.3, rgba(20, 96, 238, 191)),
                    (15.7, rgba(227, 33, 72, 160)),
                ] {
                    canvas.rounded_rect(
                        Rect {
                            x: 49.3,
                            y,
                            width: 61.7,
                            height: 24.9,
                        },
                        9.35,
                        color,
                    );
                }
                canvas
            };
            let full = scene().finish();
            assert!(full.iter().any(|byte| *byte != 0));
            for left in [33, 40, 47] {
                assert_eq!(
                    scene().finish_with_left_crop(left),
                    full,
                    "scale {scale}, left margin {left}"
                );
            }
        }
    }

    #[test]
    fn rasterizing_a_region_replaces_moved_content_at_both_scales() {
        for scale in [1., 1.25] {
            let size = (172, 92);
            let scene = |knob_x| {
                let mut c = Canvas::new(size.0, size.1, scale);
                c.rounded_rect(
                    Rect {
                        x: 7.3,
                        y: 7.3,
                        width: 120.7,
                        height: 53.9,
                    },
                    9.35,
                    rgba(20, 96, 238, 191),
                );
                c.push_opacity(0.65);
                c.rounded_rect(
                    Rect {
                        x: knob_x,
                        y: 19.3,
                        width: 17.7,
                        height: 17.7,
                    },
                    8.,
                    rgba(227, 33, 72, 200),
                );
                c.pop_opacity();
                c
            };
            // Both marks fit inside this rectangle, whose origin lies inside
            // a tile in each direction.
            let region = [33, 13, 80, 40];
            let stride = usize::from(size.0) * 4;
            let start = usize::from(region[1]) * stride + usize::from(region[0]) * 4;
            let mut retained = scene(43.1).finish();
            for x in [61.6, 43.1, 50.2] {
                let full = scene(x).finish();
                assert!(retained != full, "the mark must actually move");
                scene(x).raster_region(region, &mut retained[start..], stride);
                assert!(retained == full, "device pixels differ at {scale}×");
            }
        }
    }

    #[test]
    fn separate_runs_of_a_face_share_the_renderer_font_id() {
        use nk_text::{FontSet, ParleyBackend, TextBackend, TextStyle};
        let fonts = Arc::new(FontSet::discover_required().unwrap());
        let mut backend = ParleyBackend::new(fonts).unwrap();
        let style = TextStyle {
            family: "Noto Sans".into(),
            ..TextStyle::default()
        };
        let first = backend.layout("First", &style, 100.).unwrap();
        let second = backend.layout("Second", &style, 100.).unwrap();
        let first = renderer_font(&first.glyph_runs()[0]);
        let second = renderer_font(&second.glyph_runs()[0]);
        assert_eq!(
            (first.data.id(), first.index),
            (second.data.id(), second.index)
        );
    }

    #[test]
    fn renderer_uses_skrifas_default_variation_location() {
        use nk_text::{FontSet, ParleyBackend, TextBackend, TextStyle, Variation};
        let fonts = Arc::new(FontSet::discover_required().unwrap());
        let mut backend = ParleyBackend::new(fonts).unwrap();
        let layout = backend.layout("Text", &TextStyle::default(), 100.).unwrap();
        let mut run = layout.glyph_runs()[0].clone();
        run.font.variations = vec![
            Variation {
                axis: *b"wght",
                normalized: 0,
            },
            Variation {
                axis: *b"wdth",
                normalized: 0,
            },
        ];
        assert!(renderer_coords(&run).is_empty());
        run.font.variations[1].normalized = 8192;
        assert_eq!(renderer_coords(&run), [0, 8192]);
    }

    #[test]
    fn polygon_closes_rings_and_preserves_holes() {
        let mut c = Canvas::new(12, 12, 1.);
        c.polygon(
            &[
                vec![(1., 1.), (11., 1.), (11., 11.), (1., 11.)],
                vec![(4., 4.), (8., 4.), (8., 8.), (4., 8.)],
            ],
            Color::WHITE,
        );
        let pixels = c.finish();
        let alpha = |x: usize, y: usize| pixels[(y * 12 + x) * 4 + 3];
        assert_eq!((alpha(0, 0), alpha(2, 2), alpha(6, 6)), (0, 255, 0));
    }
    #[test]
    fn dots_land_on_whole_physical_pixels() {
        for scale in [1., 1.25, 1.5, 2.] {
            for center in [(46., 85.), (46.3, 84.9), (10.5, 10.5)] {
                let r = snapped_dot(center, 5., scale);
                for v in [r.x, r.y, r.width, r.height] {
                    let px = f64::from(v) * scale;
                    assert!((px - px.round()).abs() < 1e-4, "{scale} {center:?} {r:?}");
                }
                let mid = f64::from(r.x) + f64::from(r.width) / 2.;
                assert!(
                    (mid - center.0).abs() <= 0.5 / scale + 1e-4,
                    "stays put: {mid}"
                );
            }
        }
    }
    #[test]
    fn alpha_and_caret_are_physical_pixels() {
        let mut c = Canvas::new(16, 16, 1.25);
        c.rect(
            Rect {
                x: 0.,
                y: 0.,
                width: 4.,
                height: 4.,
            },
            rgba(255, 0, 0, 128),
        );
        c.caret(
            Rect {
                x: 8.,
                y: 0.,
                width: 20.,
                height: 8.,
            },
            rgba(255, 255, 255, 255),
        );
        let p = c.finish();
        let pixel = |x: usize, y: usize| {
            u32::from_ne_bytes(
                p[(y * 16 + x) * 4..(y * 16 + x + 1) * 4]
                    .try_into()
                    .unwrap(),
            )
        };
        assert_eq!(pixel(1, 1), 0x80800000);
        assert_eq!(pixel(10, 1), 0xffffffff);
        assert_eq!(pixel(11, 1), 0);
    }
    #[test]
    fn corpus_runs_paint_including_bitmap_color_emoji() {
        use nk_text::{FontSet, ParleyBackend, TextBackend, corpus};
        let fonts = Arc::new(FontSet::discover_required().expect("install corpus fonts"));
        let mut backend = ParleyBackend::new(fonts.clone()).unwrap();
        for case in corpus::cases().unwrap() {
            let layout = backend
                .layout(&case.text, &corpus::style(&case, &fonts), case.widths[0])
                .unwrap();
            let mut c = Canvas::new(1000, 1000, 1.);
            c.layout(&layout, (8., 8.), rgba(255, 255, 255, 255))
                .unwrap();
            let p = c.finish();
            if !case.text.trim().is_empty() {
                assert!(
                    p.as_chunks::<4>()
                        .0
                        .iter()
                        .any(|b| u32::from_ne_bytes(*b) != 0),
                    "{} is blank",
                    case.id
                );
            }
            // The font's family pictogram can be monochrome. Rainbow/flags
            // specifically prove that bitmap strikes retain their colours.
            if case.id == "zwj-rainbow" || case.id == "flags" {
                assert!(
                    p.as_chunks::<4>().0.iter().any(|b| {
                        let v = u32::from_ne_bytes(*b);
                        let r = (v >> 16) & 255;
                        let g = (v >> 8) & 255;
                        let b = v & 255;
                        r.abs_diff(g) > 30 || g.abs_diff(b) > 30
                    }),
                    "{} lost color emoji",
                    case.id
                );
            }
        }
    }
}

mod window_glyph;
pub use window_glyph::{WindowGlyph, WindowGlyphStyle};

#[cfg(test)]
mod progress_tests {
    use super::*;
    #[test]
    fn a_quarter_progress_arc_is_clockwise_from_top_and_an_empty_arc_paints_nothing() {
        let mut canvas = Canvas::new(64, 64, 1.);
        canvas.progress_arc((32., 32.), 20., 4., 0.25, rgba(255, 255, 255, 255));
        let pixels = canvas.finish();
        let alpha = |x: usize, y: usize| pixels[(y * 64 + x) * 4 + 3];
        assert!(alpha(32, 12) > 0 && alpha(52, 32) > 0);
        assert_eq!(alpha(12, 32), 0);
        assert_eq!(alpha(32, 52), 0);
        assert_eq!(alpha(32, 32), 0);
        let mut canvas = Canvas::new(64, 64, 1.);
        canvas.progress_arc((32., 32.), 20., 4., 0., rgba(255, 255, 255, 255));
        assert!(canvas.finish().iter().all(|b| *b == 0));
    }
}

#[cfg(test)]
mod corner_ring_tests {
    use super::*;
    #[test]
    fn focus_stroke_never_spikes_outside_its_bounds() {
        for scale in [1., 1.25] {
            let bounds = Rect {
                x: 48.,
                y: 434.,
                width: 180.,
                height: 56.,
            };
            let mut c = Canvas::new((1100. * scale) as u16, (678. * scale) as u16, scale);
            c.rounded_ring_corners(bounds, [4.; 4], 2., rgba(0, 136, 255, 255));
            let pixels = c.finish();
            let stride = (1100. * scale) as usize;
            for y in 0..(678. * scale) as usize {
                for x in 0..stride {
                    if (x as f64) < (bounds.x as f64 * scale).floor()
                        || x as f64 >= ((bounds.x + bounds.width) as f64 * scale).ceil()
                        || (y as f64) < (bounds.y as f64 * scale).floor()
                        || y as f64 >= ((bounds.y + bounds.height) as f64 * scale).ceil()
                    {
                        assert_eq!(
                            pixels[(y * stride + x) * 4 + 3],
                            0,
                            "stroke escaped bounds at {x},{y}, scale {scale}"
                        );
                    }
                }
            }
        }
    }
    #[test]
    fn equal_corners_match_the_existing_continuous_outline() {
        for scale in [1., 1.25] {
            for radius in [0., 6., 18.] {
                let bounds = Rect {
                    x: 8.,
                    y: 8.,
                    width: 48.,
                    height: 32.,
                };
                let mut old = Canvas::new(80, 80, scale);
                // Compare the existing continuous path within its inward bounds;
                // its unbounded CPU stroke can emit the same tail as the new path.
                old.clip(bounds);
                old.rounded_ring(bounds, radius, 2., rgba(0, 136, 255, 255));
                old.pop_clip();
                let mut new = Canvas::new(80, 80, scale);
                new.rounded_ring_corners(bounds, [radius; 4], 2., rgba(0, 136, 255, 255));
                assert_eq!(old.finish(), new.finish(), "scale={scale} radius={radius}");
            }
        }
    }
}
