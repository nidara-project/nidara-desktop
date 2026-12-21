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

fn damage(old: &[Entry], new: &[Entry], full: BoxRect) -> BoxRect {
    if old.len() != new.len() {
        return full;
    }
    let mut dirty: Option<BoxRect> = None;
    for (a, b) in old.iter().zip(new) {
        if a.command == b.command && a.coverage == b.coverage {
            continue;
        }
        let (Some(a), Some(b)) = (a.coverage, b.coverage) else {
            // Different clip, opacity or transform structure can affect all
            // the draws in the scope, even those with unchanged commands.
            return full;
        };
        for bounds in [a, b].into_iter().filter(|r| r.area() > 0.) {
            dirty = Some(dirty.map_or(bounds, |p| p.union(bounds)));
        }
    }
    dirty.unwrap_or(BoxRect::ZERO).intersect(full)
}

/// Pixel size, scale, left crop and origin: a change of any repaints everything.
type Geometry = (u16, u16, f64, u16, (f64, f64));

/// A whole frame's pixels, shared with the surface that copies them, with the device-pixel
/// rectangle `[x, y, width, height]` that changed since the last one. The surface lets go
/// of them before the next repaint, so that one writes them again without a copy.
pub type Repainted = (Arc<Vec<u8>>, [u16; 4]);

/// A whole frame's pixels, shared with whoever submits them, with the device-pixel
/// rectangle that changed since the last one (`None`: no pixel did).
pub type Kept = (Arc<Vec<u8>>, Option<[u16; 4]>);

/// The last scene and raster of a window. The caller still receives a complete
/// buffer for each commit so the transport can rotate released buffers.
#[derive(Default)]
pub struct RetainedFrame {
    geometry: Option<Geometry>,
    entries: Vec<Entry>,
    /// Shared with the surface that submits them; written again once it has let go, or
    /// copied first if it has not.
    pixels: Arc<Vec<u8>>,
    repainted: Option<[u16; 4]>,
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
        Ok((Arc::clone(&self.pixels), self.repainted))
    }

    /// A surface of its own at the logical point `origin` of its window (a layer, as
    /// `Canvas::at`): its pixels when anything drew differently from the last call, with
    /// the device-pixel rectangle that changed; `None` when every pixel is the last call's,
    /// so the surface can keep the buffer it has.
    pub fn repaint_at(
        &mut self,
        size: (u16, u16),
        scale: f64,
        origin: (f64, f64),
        draw: impl FnOnce(&mut Canvas) -> Result<(), String>,
    ) -> Result<Option<Repainted>, String> {
        let mut canvas = Self::canvas(size.0, size.1, scale, origin);
        draw(&mut canvas)?;
        self.finish(canvas, 0)?;
        Ok(self.repainted.map(|r| (Arc::clone(&self.pixels), r)))
    }

    /// Forget the last frame: the next paint is a full one (its surface lost its buffers).
    pub fn reset(&mut self) {
        self.geometry = None;
    }

    /// What the last `paint` drew again, `[x, y, width, height]` in device pixels; `None`
    /// when nothing changed.
    pub fn repainted(&self) -> Option<[u16; 4]> {
        self.repainted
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
            full
        };
        if dirty.area() > 0. {
            for entry in &recording.entries {
                if entry
                    .coverage
                    .is_none_or(|r| r.intersect(dirty).area() > 0.)
                {
                    entry.command.draw(&mut canvas)?;
                }
            }
        }
        let stride = usize::from(w) * 4;
        if !same_geometry {
            self.pixels = Arc::new(vec![0; stride * usize::from(h)]);
        }
        self.repainted = None;
        if dirty.area() > 0. {
            let [x, y, width, height] = [
                dirty.x0 as u16,
                dirty.y0 as u16,
                dirty.width() as u16,
                dirty.height() as u16,
            ];
            let start = usize::from(y) * stride + usize::from(x) * 4;
            let pixels = Arc::make_mut(&mut self.pixels);
            canvas.raster_region([x, y, width, height], &mut pixels[start..], stride);
            self.repainted = Some([x, y, width, height]);
        }
        if !same_geometry {
            // New storage: every pixel is new, those left of the crop (cleared) too, and a
            // surface copying only what changed must take them all (#1335).
            self.repainted = Some([0, 0, w, h]);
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
                    assert!(region.area() > 0. && region.area() < viewport.area() / 4.);
                }
                if alpha == 0.3 {
                    assert_eq!(
                        damage(&retained.entries, &recording.entries, viewport),
                        viewport
                    );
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
                    .is_some_and(|(_, r)| r == [0, 0, w, h])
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
        assert_eq!(changed, Some([0, 0, 170, 90]));
    }
}
