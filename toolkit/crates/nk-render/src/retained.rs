// SPDX-License-Identifier: LGPL-3.0-or-later
//! Paint commands and pixels retained by one surface.
use crate::{BoxRect, Canvas, Color, GlyphRun, ImageFit, Raster, Rect, rect};
use std::sync::Arc;
use vello_cpu::kurbo::Affine;

#[derive(PartialEq)]
pub(crate) enum Command {
    Rect(Rect, Color),
    Round(Rect, f64, Color),
    Around(Rect, Rect, f64, Color),
    Ring(Rect, f64, f64, Color),
    RingCorners(Rect, [f64; 4], f64, Color),
    Polygon(Vec<Vec<(f64, f64)>>, Color),
    Line(Vec<(f64, f64)>, f64, Color),
    Arc((f64, f64), f64, f64, f64, f64, Color),
    Glyphs(GlyphRun, (f32, f32), Color),
    Icon(nk_icons::Icon, Rect, Color),
    Image(Raster, Rect, ImageFit),
    Zoom((f64, f64), f64),
    EndZoom,
    Opacity(f64),
    EndOpacity,
    Clip(Rect),
    RoundClip(Rect, f64),
    EndClip,
}

impl Command {
    fn draw(&self, canvas: &mut Canvas) -> Result<(), String> {
        match self {
            Self::Rect(r, color) => canvas.rect(*r, *color),
            Self::Round(r, radius, color) => canvas.rounded_rect(*r, *radius, *color),
            Self::Around(r, hole, radius, color) => canvas.rect_around(*r, *hole, *radius, *color),
            Self::Ring(r, radius, width, color) => canvas.rounded_ring(*r, *radius, *width, *color),
            Self::RingCorners(r, radii, width, color) => {
                canvas.rounded_ring_corners(*r, *radii, *width, *color);
            }
            Self::Polygon(rings, color) => canvas.polygon(rings, *color),
            Self::Line(points, width, color) => canvas.polyline(points, *width, *color),
            Self::Arc(center, radius, width, start, fraction, color) => {
                canvas.arc(*center, *radius, *width, *start, *fraction, *color);
            }
            Self::Glyphs(run, origin, color) => return canvas.glyph_run(run, *origin, *color),
            Self::Icon(icon, r, color) => canvas.icon(icon, *r, *color),
            Self::Image(image, r, fit) => canvas.image(image, *r, *fit),
            Self::Zoom(pivot, scale) => canvas.push_zoom(*pivot, *scale),
            Self::EndZoom => canvas.pop_zoom(),
            Self::Opacity(alpha) => canvas.push_opacity(*alpha),
            Self::EndOpacity => canvas.pop_opacity(),
            Self::Clip(r) => canvas.clip(*r),
            Self::RoundClip(r, radius) => canvas.clip_rounded_rect(*r, *radius),
            Self::EndClip => canvas.pop_clip(),
        }
        Ok(())
    }
}

#[derive(PartialEq)]
struct Entry {
    command: Command,
    /// Scope changes participate in the comparison and must be replayed in order.
    coverage: Option<BoxRect>,
}

pub(crate) struct Recording {
    entries: Vec<Entry>,
    clips: Vec<BoxRect>,
    viewport: BoxRect,
}

impl Recording {
    pub(crate) fn new(width: u16, height: u16) -> Self {
        Self {
            entries: Vec::new(),
            clips: Vec::new(),
            viewport: BoxRect::new(0., 0., f64::from(width), f64::from(height)),
        }
    }

    fn clipped_bounds(&self, bounds: Option<Rect>, transform: Affine) -> BoxRect {
        let clip = self.clips.last().copied().unwrap_or(self.viewport);
        let Some(bounds) = bounds else {
            return clip;
        };
        let r = transform.transform_rect_bbox(rect(bounds).abs());
        if ![r.x0, r.y0, r.x1, r.y1].into_iter().all(f64::is_finite) {
            return clip;
        }
        // Keep the edge pixels available for antialiasing.
        let pixels = BoxRect::new(
            r.x0.floor() - 1.,
            r.y0.floor() - 1.,
            r.x1.ceil() + 1.,
            r.y1.ceil() + 1.,
        );
        clip.intersect(pixels)
    }

    pub(crate) fn paint(&mut self, command: Command, bounds: Option<Rect>, transform: Affine) {
        self.entries.push(Entry {
            command,
            coverage: Some(self.clipped_bounds(bounds, transform)),
        });
    }

    pub(crate) fn scope(&mut self, command: Command, transform: Affine) {
        match command {
            Command::Clip(rect) | Command::RoundClip(rect, _) => {
                self.clips.push(self.clipped_bounds(Some(rect), transform));
            }
            Command::EndClip => {
                self.clips.pop();
            }
            _ => {}
        }
        self.entries.push(Entry {
            command,
            coverage: None,
        });
    }
}

/// How many rectangles a change is told in: past it the two that waste least become one.
const RECTS: usize = 4;
/// Pixels painted for nothing that still cost less than one more rectangle.
const SLACK: f64 = 4096.;

/// What has to be painted again, as a few rectangles in whole pixels.
#[derive(Default)]
struct Region(Vec<BoxRect>);

impl Region {
    fn waste(a: BoxRect, b: BoxRect) -> f64 {
        a.union(b).area() - a.area() - b.area()
    }

    fn add(&mut self, mut r: BoxRect) {
        if r.area() <= 0. {
            return;
        }
        while let Some(i) = self.0.iter().position(|b| Self::waste(*b, r) <= SLACK) {
            r = r.union(self.0.swap_remove(i));
        }
        self.0.push(r);
        if self.0.len() > RECTS {
            let (_, i, j) = (0..self.0.len())
                .flat_map(|j| (0..j).map(move |i| (i, j)))
                .map(|(i, j)| (Self::waste(self.0[i], self.0[j]), i, j))
                .min_by(|a, b| a.0.total_cmp(&b.0))
                .expect("two rectangles");
            let joined = self.0.swap_remove(j).union(self.0.swap_remove(i));
            self.add(joined);
        }
    }

    fn add_all(&mut self, entries: &[Entry]) {
        for r in entries.iter().filter_map(|e| e.coverage) {
            self.add(r);
        }
    }

    fn touches(&self, r: BoxRect) -> bool {
        self.0.iter().any(|b| b.intersect(r).area() > 0.)
    }
}

/// The draws and whole scopes (a clip, a fade, a zoom, with all inside) that lie side by side
/// in `entries`; `None` when a scope is not closed where it was opened.
fn siblings(entries: &[Entry]) -> Option<Vec<&[Entry]>> {
    let (mut out, mut depth, mut start) = (Vec::new(), 0usize, 0);
    for (i, e) in entries.iter().enumerate() {
        if depth == 0 {
            start = i;
        }
        match e.command {
            Command::Zoom(..) | Command::Opacity(_) | Command::Clip(_) | Command::RoundClip(..) => {
                depth += 1;
            }
            Command::EndZoom | Command::EndOpacity | Command::EndClip => {
                depth = depth.checked_sub(1)?;
            }
            _ => {}
        }
        if depth == 0 {
            out.push(&entries[start..=i]);
        }
    }
    (depth == 0).then_some(out)
}

/// The most pairs of siblings compared to find which stayed when some came or went.
const PAIRS: usize = 16_384;

/// Two siblings alike: 2 the same, 1 the same scope around other contents, 0 neither.
fn alike(a: &[Entry], b: &[Entry]) -> u32 {
    if a == b {
        2
    } else if a.len() > 1 && b.len() > 1 && a[0] == b[0] {
        1
    } else {
        0
    }
}

/// Adds to `region` all that may differ between painting `old` and painting `new`. What is
/// in both, in the same order and inside the same scopes, gives the same pixels wherever
/// nothing else was painted: so what came, went, moved or changed is enough, and a scope that
/// is still there is looked into. `None` when the scopes cannot be told apart.
fn compare(old: &[Entry], new: &[Entry], region: &mut Region) -> Option<()> {
    let (a, b) = (siblings(old)?, siblings(new)?);
    let start = a.iter().zip(&b).take_while(|(a, b)| a == b).count();
    let (a, b) = (&a[start..], &b[start..]);
    let end = (a.iter().rev().zip(b.iter().rev()))
        .take_while(|(a, b)| a == b)
        .count();
    let (a, b) = (&a[..a.len() - end], &b[..b.len() - end]);

    let mut pair = |a: Option<&[Entry]>, b: Option<&[Entry]>| match (a, b) {
        (Some(a), Some(b)) => match alike(a, b) {
            2 => Some(()),
            1 => compare(&a[1..a.len() - 1], &b[1..b.len() - 1], region),
            _ => {
                region.add_all(a);
                region.add_all(b);
                Some(())
            }
        },
        (one, other) => {
            region.add_all(one.or(other).unwrap_or_default());
            Some(())
        }
    };
    if a.len() * b.len() > PAIRS {
        // Too many to look for the ones that stayed: each with the one in its place.
        for i in 0..a.len().max(b.len()) {
            pair(a.get(i).copied(), b.get(i).copied())?;
        }
        return Some(());
    }
    // The longest run of siblings in both, in order: `best[i][j]` for those from `i` and `j` on.
    let (width, mut best) = (b.len() + 1, vec![0u32; (a.len() + 1) * (b.len() + 1)]);
    for i in (0..a.len()).rev() {
        for j in (0..b.len()).rev() {
            let both = match alike(a[i], b[j]) {
                0 => 0,
                n => n + best[(i + 1) * width + j + 1],
            };
            best[i * width + j] = both
                .max(best[(i + 1) * width + j])
                .max(best[i * width + j + 1]);
        }
    }
    let (mut i, mut j) = (0, 0);
    while i < a.len() && j < b.len() {
        let here = best[i * width + j];
        if here == best[(i + 1) * width + j] {
            pair(Some(a[i]), None)?;
            i += 1;
        } else if here == best[i * width + j + 1] {
            pair(None, Some(b[j]))?;
            j += 1;
        } else {
            pair(Some(a[i]), Some(b[j]))?;
            (i, j) = (i + 1, j + 1);
        }
    }
    for a in &a[i..] {
        pair(Some(a), None)?;
    }
    for b in &b[j..] {
        pair(None, Some(b))?;
    }
    Some(())
}

fn damage(old: &[Entry], new: &[Entry], full: BoxRect) -> Region {
    let mut region = Region::default();
    if compare(old, new, &mut region).is_none() {
        return Region(vec![full]);
    }
    for r in &mut region.0 {
        *r = r.intersect(full);
    }
    region.0.retain(|r| r.area() > 0.);
    region
}

/// Pixel size, scale, left crop and origin: a change of any repaints everything.
type Geometry = (u16, u16, f64, u16, (f64, f64));

/// A whole frame's pixels, shared with the surface that copies them, with the few rectangles
/// `[x, y, width, height]`, in device pixels, that changed since the last one: none when no
/// pixel did. The surface lets go of the pixels before the next repaint, so that one writes
/// them again without a copy.
pub type Kept = (Arc<Vec<u8>>, Vec<[u16; 4]>);

/// The last scene and raster of a window. The caller still receives a complete
/// buffer for each commit so the transport can rotate released buffers.
#[derive(Default)]
pub struct RetainedFrame {
    geometry: Option<Geometry>,
    entries: Vec<Entry>,
    /// Shared with the surface that submits them; written again once it has let go, or
    /// copied first if it has not.
    pixels: Arc<Vec<u8>>,
    repainted: Vec<[u16; 4]>,
}

impl RetainedFrame {
    pub fn paint(
        &mut self,
        size: (u16, u16),
        scale: f64,
        left: u16,
        draw: impl FnOnce(&mut Canvas) -> Result<(), String>,
    ) -> Result<Kept, String> {
        let mut canvas = Self::canvas(size.0, size.1, scale, (0., 0.));
        draw(&mut canvas)?;
        self.finish(canvas, left)?;
        Ok((Arc::clone(&self.pixels), self.repainted.clone()))
    }

    /// A surface of its own at the logical point `origin` of its window (a layer, as
    /// `Canvas::at`): its pixels when anything drew differently from the last call, with
    /// the device-pixel rectangles that changed; `None` when every pixel is the last call's,
    /// so the surface can keep the buffer it has.
    pub fn repaint_at(
        &mut self,
        size: (u16, u16),
        scale: f64,
        origin: (f64, f64),
        draw: impl FnOnce(&mut Canvas) -> Result<(), String>,
    ) -> Result<Option<Kept>, String> {
        let mut canvas = Self::canvas(size.0, size.1, scale, origin);
        draw(&mut canvas)?;
        self.finish(canvas, 0)?;
        Ok(
            (!self.repainted.is_empty())
                .then(|| (Arc::clone(&self.pixels), self.repainted.clone())),
        )
    }

    /// Forget the last frame: the next paint is a full one (its surface lost its buffers).
    pub fn reset(&mut self) {
        self.geometry = None;
    }

    /// What the last `paint` drew again, `[x, y, width, height]` in device pixels; empty
    /// when nothing changed.
    pub fn repainted(&self) -> &[[u16; 4]] {
        &self.repainted
    }

    fn canvas(width: u16, height: u16, scale: f64, origin: (f64, f64)) -> Canvas {
        let mut canvas = Canvas::at(width, height, scale, origin);
        canvas.recording = Some(Recording::new(width, height));
        canvas
    }

    fn finish(&mut self, mut canvas: Canvas, left: u16) -> Result<(), String> {
        let (w, h) = (canvas.context.width(), canvas.context.height());
        let left = left.min(w.saturating_sub(1));
        let geometry = (w, h, canvas.scale, left, canvas.origin);
        let recording = canvas.recording.take().expect("retained frame canvas");
        let full = BoxRect::new(f64::from(left), 0., f64::from(w), f64::from(h));
        let same_geometry = self.geometry == Some(geometry);
        let dirty = if same_geometry {
            damage(&self.entries, &recording.entries, full)
        } else {
            Region(vec![full])
        };
        let stride = usize::from(w) * 4;
        if !same_geometry {
            self.pixels = Arc::new(vec![0; stride * usize::from(h)]);
        }
        self.repainted.clear();
        if !dirty.0.is_empty() {
            for entry in &recording.entries {
                if entry.coverage.is_none_or(|r| dirty.touches(r)) {
                    entry.command.draw(&mut canvas)?;
                }
            }
            canvas.context.flush();
            let pixels = Arc::make_mut(&mut self.pixels);
            for r in &dirty.0 {
                let r = [r.x0, r.y0, r.width(), r.height()].map(|v| v as u16);
                let start = usize::from(r[1]) * stride + usize::from(r[0]) * 4;
                canvas.raster_region(r, &mut pixels[start..], stride);
                self.repainted.push(r);
            }
        }
        if !same_geometry {
            // New storage: every pixel is new, those left of the crop (cleared) too, and a
            // surface copying only what changed must take them all (#1335).
            self.repainted = vec![[0, 0, w, h]];
        }
        self.entries = recording.entries;
        self.geometry = Some(geometry);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rgba;

    fn shape(x: f32, y: f32, width: f32, height: f32) -> Rect {
        Rect {
            x,
            y,
            width,
            height,
        }
    }

    fn scene(c: &mut Canvas, shift: f32, alpha: f64) {
        c.clip(shape(15.6, 9.3, 110.2, 45.7));
        c.rounded_rect(shape(24.4, 9.1, 120., 68.), 12., rgba(126, 62, 187, 155));
        c.push_opacity(alpha);
        c.rounded_rect(
            shape(40. + shift, 18.5, 25., 19.),
            6.,
            rgba(62, 220, 187, 230),
        );
        c.rect(shape(41.8, 24.9, 63.2, 21.), rgba(220, 60, 120, 194));
        c.pop_opacity();
        c.pop_clip();
    }

    #[test]
    fn retained_moves_and_removals_match_an_independent_full_raster() {
        for scale in [1., 1.25] {
            let (w, h) = (180, 95);
            let mut retained = RetainedFrame::default();
            let states = [(0., 0.8), (19., 0.8), (4.7, 0.8), (4.7, 0.3), (0., 0.8)];
            let viewport = BoxRect::new(0., 0., f64::from(w), f64::from(h));
            for (shift, alpha) in states {
                let mut expected = Canvas::new(w, h, scale);
                scene(&mut expected, shift, alpha);
                let mut actual = RetainedFrame::canvas(w, h, scale, (0., 0.));
                scene(&mut actual, shift, alpha);
                let recording = actual.recording.as_ref().unwrap();
                if shift == 19. {
                    let region = damage(&retained.entries, &recording.entries, viewport);
                    let area: f64 = region.0.iter().map(|r| r.area()).sum();
                    assert!(area > 0. && area < viewport.area() / 4.);
                }
                if alpha == 0.3 {
                    // Only what fades is painted again, before and after: not what is under it.
                    let region = damage(&retained.entries, &recording.entries, viewport);
                    assert!(!region.0.is_empty());
                    assert!(!region.touches(BoxRect::new(0., 0., 20., 95.)));
                }
                retained.finish(actual, 0).unwrap();
                assert!(*retained.pixels == expected.finish());
            }
            retained
                .finish(RetainedFrame::canvas(w, h, scale, (0., 0.)), 0)
                .unwrap();
            assert!(*retained.pixels == vec![0; usize::from(w) * usize::from(h) * 4]);
        }
    }

    #[test]
    fn a_layer_at_an_origin_says_when_nothing_changed_and_matches_a_full_raster() {
        for scale in [1., 1.25] {
            let (w, h, origin) = (150, 70, (12.4, 6.6));
            let mut retained = RetainedFrame::default();
            for (shift, alpha, changed) in [
                (0., 0.8, true),
                (0., 0.8, false),
                (19., 0.8, true),
                (19., 0.8, false),
                (19., 0.3, true),
            ] {
                let painted = retained
                    .repaint_at((w, h), scale, origin, |c| {
                        scene(c, shift, alpha);
                        Ok(())
                    })
                    .unwrap();
                assert_eq!(painted.is_some(), changed);
                if let Some((pixels, _)) = painted {
                    let mut full = Canvas::at(w, h, scale, origin);
                    scene(&mut full, shift, alpha);
                    assert!(*pixels == full.finish());
                }
            }
            retained.reset();
            assert!(
                retained
                    .repaint_at((w, h), scale, origin, |c| {
                        scene(c, 19., 0.3);
                        Ok(())
                    })
                    .unwrap()
                    .is_some_and(|(_, r)| r == [[0, 0, w, h]])
            );
        }
    }

    /// A layer's pixels are lent, not copied: the surface copies what changed into its
    /// buffer, lets go, and the next repaint writes the same storage again (E1).
    #[test]
    fn a_layer_shares_its_pixels_and_the_next_repaint_writes_them_in_place() {
        let mut retained = RetainedFrame::default();
        let mut repaint = |shift| {
            retained
                .repaint_at((150, 70), 1.25, (0., 0.), |c| {
                    scene(c, shift, 0.8);
                    Ok(())
                })
                .unwrap()
                .map(|(pixels, _)| pixels)
        };
        let first = repaint(0.).unwrap();
        let storage = Arc::as_ptr(&first);
        drop(first);
        let second = repaint(19.).unwrap();
        assert!(std::ptr::eq(Arc::as_ptr(&second), storage));
        assert_eq!(
            Arc::strong_count(&second),
            2,
            "shared with the frame, not a copy"
        );
    }

    #[test]
    fn fractional_scale_and_crop_changes_invalidate_the_complete_storage() {
        let mut retained = RetainedFrame::default();
        for (size, scale, crop) in [
            ((170, 90), 1., 0),
            ((170, 90), 1.25, 16),
            ((160, 88), 1.25, 32),
        ] {
            let mut full = Canvas::new(size.0, size.1, scale);
            scene(&mut full, 13., 0.8);
            let actual = retained
                .paint(size, scale, crop, |c| {
                    scene(c, 13., 0.8);
                    Ok(())
                })
                .unwrap();
            assert!(*actual.0 == full.finish_with_left_crop(crop));
        }
    }

    /// A crop that moves clears what lies left of it: the change reported must reach the
    /// surface's left edge, or a buffer copying only the change keeps the old page there.
    #[test]
    fn a_moved_crop_reports_the_cleared_pixels_left_of_it() {
        let mut retained = RetainedFrame::default();
        let draw = |c: &mut Canvas| {
            scene(c, 13., 0.8);
            Ok(())
        };
        retained.paint((170, 90), 1., 0, draw).unwrap();
        let (_, changed) = retained.paint((170, 90), 1., 40, draw).unwrap();
        assert_eq!(changed, [[0, 0, 170, 90]]);
    }

    /// A caret going out, a ring appearing, a badge: one command more or fewer repaints its
    /// own place, not the window.
    #[test]
    fn what_comes_or_goes_repaints_only_its_own_place() {
        let draw = |extra: bool| {
            move |c: &mut Canvas| {
                c.rect(shape(0., 0., 1000., 600.), rgba(20, 20, 24, 255));
                c.clip(shape(10., 10., 900., 500.));
                c.rounded_rect(shape(20., 20., 300., 40.), 8., rgba(60, 60, 70, 255));
                if extra {
                    c.rect(shape(100., 26., 2., 28.), rgba(255, 255, 255, 255));
                }
                c.rounded_rect(shape(20., 80., 300., 40.), 8., rgba(60, 60, 70, 255));
                c.pop_clip();
                Ok(())
            }
        };
        let mut retained = RetainedFrame::default();
        retained.paint((1000, 600), 1., 0, draw(false)).unwrap();
        for extra in [true, false] {
            let (pixels, changed) = retained.paint((1000, 600), 1., 0, draw(extra)).unwrap();
            assert_eq!(changed, [[99, 25, 4, 30]]);
            let mut full = Canvas::new(1000, 600, 1.);
            draw(extra)(&mut full).unwrap();
            assert!(*pixels == full.finish());
        }
    }

    #[test]
    fn changes_far_apart_are_repainted_apart() {
        let draw = |on: u8| {
            move |c: &mut Canvas| {
                c.rect(shape(0., 0., 1000., 600.), rgba(20, 20, 24, 255));
                c.rect(shape(10., 10., 20., 20.), rgba(on, 0, 0, 255));
                c.rect(shape(960., 560., 20., 20.), rgba(on, 0, 0, 255));
                Ok(())
            }
        };
        let mut retained = RetainedFrame::default();
        retained.paint((1000, 600), 1., 0, draw(0)).unwrap();
        let (_, mut changed) = retained.paint((1000, 600), 1., 0, draw(255)).unwrap();
        changed.sort_unstable();
        assert_eq!(changed, [[9, 9, 22, 22], [959, 559, 22, 22]]);
    }

    /// Two hundred and fifty frames of nested clips, fades and zooms whose contents come, go, move,
    /// change order and change scope: each kept frame is the whole one, pixel for pixel, and
    /// nothing outside the rectangles it reports is different.
    #[test]
    fn any_change_of_a_nested_scene_gives_the_pixels_of_a_whole_paint() {
        #[derive(Clone)]
        enum Piece {
            Fill([f32; 4], [u8; 4]),
            Scope(u8, f32, Vec<Piece>),
        }
        fn draw(pieces: &[Piece], c: &mut Canvas) {
            for p in pieces {
                match p {
                    Piece::Fill([x, y, w, h], [r, g, b, a]) => {
                        c.rounded_rect(shape(*x, *y, *w, *h), 5., rgba(*r, *g, *b, *a));
                    }
                    Piece::Scope(kind, v, inside) => {
                        match kind {
                            0 => c.clip(shape(4. + v * 9., 3.5, 90., 60.)),
                            1 => c.clip_rounded_rect(shape(8.3, 2. + v * 7., 80., 50.), 9.),
                            2 => c.push_opacity(0.25 + f64::from(*v) * 0.2),
                            _ => c.push_zoom((50., 40.), 0.8 + f64::from(*v) * 0.1),
                        }
                        draw(inside, c);
                        match kind {
                            0 | 1 => c.pop_clip(),
                            2 => c.pop_opacity(),
                            _ => c.pop_zoom(),
                        }
                    }
                }
            }
        }
        struct Dice(u64);
        impl Dice {
            fn roll(&mut self, n: u64) -> u64 {
                self.0 = (self.0)
                    .wrapping_mul(6364136223846793005)
                    .wrapping_add(1442695040888963407);
                (self.0 >> 33) % n
            }
            fn piece(&mut self, depth: u8) -> Piece {
                if depth < 3 && self.roll(3) == 0 {
                    let (kind, v) = (self.roll(4) as u8, self.roll(3) as f32);
                    let n = self.roll(4);
                    return Piece::Scope(kind, v, (0..n).map(|_| self.piece(depth + 1)).collect());
                }
                let at = [100, 70, 40, 30].map(|n| self.roll(n) as f32 * 1.3);
                let colour = [255, 255, 255, 256].map(|n| self.roll(n) as u8);
                Piece::Fill([at[0], at[1], at[2] + 2., at[3] + 2.], colour)
            }
            /// One to three edits, each at any depth.
            fn change(&mut self, pieces: &mut Vec<Piece>, depth: u8) {
                let n = pieces.len() as u64;
                if n == 0 {
                    return pieces.push(self.piece(depth));
                }
                let i = self.roll(n) as usize;
                if let Piece::Scope(_, v, inside) = &mut pieces[i] {
                    match self.roll(4) {
                        0 => *v = self.roll(3) as f32,
                        1 => {
                            // The scope goes and what it held stays.
                            let inside = std::mem::take(inside);
                            pieces.splice(i..=i, inside);
                        }
                        _ => self.change(inside, depth + 1),
                    }
                    return;
                }
                match self.roll(4) {
                    0 => pieces.insert(i, self.piece(depth)),
                    1 => drop(pieces.remove(i)),
                    2 => pieces.swap(i, self.roll(n) as usize),
                    _ => pieces[i] = self.piece(depth),
                }
            }
        }
        let mut dice = Dice(11);
        for scale in [1., 1.25] {
            let (w, h) = (170, 120);
            let mut pieces: Vec<_> = (0..12).map(|_| dice.piece(0)).collect();
            let mut retained = RetainedFrame::default();
            let mut shown = vec![0; usize::from(w) * usize::from(h) * 4];
            for turn in 0..125 {
                for _ in 0..dice.roll(4) {
                    dice.change(&mut pieces, 0);
                }
                let (pixels, changed) = retained
                    .paint((w, h), scale, 0, |c| {
                        draw(&pieces, c);
                        Ok(())
                    })
                    .unwrap();
                let mut full = Canvas::new(w, h, scale);
                draw(&pieces, &mut full);
                assert!(*pixels == full.finish(), "turn {turn} at {scale}");
                assert!(changed.len() <= RECTS);
                for [x, y, cw, ch] in changed {
                    for row in y..y + ch {
                        let at = (usize::from(row) * usize::from(w) + usize::from(x)) * 4;
                        let len = usize::from(cw) * 4;
                        shown[at..at + len].copy_from_slice(&pixels[at..at + len]);
                    }
                }
                assert!(
                    shown == *pixels,
                    "turn {turn} at {scale}: a change not told"
                );
            }
        }
    }
}
