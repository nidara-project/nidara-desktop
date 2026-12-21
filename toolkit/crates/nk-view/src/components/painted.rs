// SPDX-License-Identifier: LGPL-3.0-or-later
//! Room the app paints itself (`nk::DrawingArea::painted`; `Gtk.DrawingArea`, SwiftUI's `Canvas`): a
//! chart, a waveform, a canvas, a game. The view places it, cuts it to what of it shows and
//! fades it with its parent; the app's painter draws in it with `nk-render` (VIEW.md §12.3).
//! A reader hears an image, by its name and description, unless a control holds it.
use super::*;
use std::rc::Rc;

/// What a painter is given beside the canvas: where the slot is, at what scale, what of it
/// shows and how faded it is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DrawingAreaFrame {
    /// The slot's top-left corner on the surface, in logical pixels: the painter draws from
    /// here, as every `Canvas` call is in the surface's coordinates.
    pub origin: (f64, f64),
    /// The slot's size as laid out (it may be wider than asked when it grows).
    pub size: (f64, f64),
    /// Device pixels per logical pixel: for lines that must fall on whole pixels.
    pub scale: f64,
    /// What of the slot shows, in surface coordinates. The canvas is already cut to it.
    pub clip: Rect,
    /// The slot's opacity. The canvas already applies it: never multiply it in again.
    pub opacity: f64,
    /// The window's inks and accent (`--nidara-text`, `--nidara-accent`…), so what the app
    /// draws follows the mode and the accent the person chose, as the kit's own parts do.
    pub ink: crate::tokens::InkStyle,
}

impl DrawingAreaFrame {
    /// The slot's rectangle on the surface, `[x, y, width, height]`.
    pub fn rect(&self) -> Rect {
        [self.origin.0, self.origin.1, self.size.0, self.size.1]
    }
}

/// Pointer coordinates are logical pixels relative to the painted area.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum DrawingInput {
    Hover(f64, f64),
    Leave,
    Press(f64, f64),
    Drag(f64, f64),
    Release(f64, f64),
    Scroll(f64),
}

type PaintFn = dyn Fn(&mut Canvas, &DrawingAreaFrame);

/// The app's painting of a slot. It is called whenever the window paints, and must draw the
/// same for the same data: the window keeps what it drew and repaints only where the drawing
/// changed, so a slot whose data changes repaints only its own rectangle.
#[derive(Clone)]
pub struct Painter(Rc<PaintFn>, pub(crate) Option<Rc<dyn Fn(DrawingInput)>>);

impl Painter {
    pub fn new(paint: impl Fn(&mut Canvas, &DrawingAreaFrame) + 'static) -> Self {
        Self(Rc::new(paint), None)
    }
    fn paint(&self, canvas: &mut Canvas, frame: &DrawingAreaFrame) {
        (self.0)(canvas, frame);
    }
}

impl Default for Painter {
    /// Draws nothing: what a described view (one read back from its serialized form) holds.
    fn default() -> Self {
        Self::new(|_, _| {})
    }
}

impl std::fmt::Debug for Painter {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Painter")
    }
}

impl PartialEq for Painter {
    /// The same painting only when it is the same painter: a view built again from new data
    /// brings a new one.
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Painted {
    /// What a reader calls it; empty for decoration.
    pub name: String,
    /// What a reader is told after its name: what a chart shows, in words.
    pub description: String,
    pub size: (f64, f64),
    #[serde(skip)]
    pub painter: Painter,
    #[serde(skip)]
    pub cursors: Option<(crate::CursorShape, crate::CursorShape)>,
}

impl Painted {
    fn send(&self, event: DrawingInput) {
        if let Some(send) = &self.painter.1 {
            send(event);
        }
    }
    fn point(&self, cx: &Input<'_>, at: (f64, f64), kind: fn(f64, f64) -> DrawingInput) {
        if let Some(r) = cx.context {
            self.send(kind(at.0 - r.rect[0], at.1 - r.rect[1]));
        }
    }
}
impl Component for Painted {
    fn cursor(&self, captured: bool) -> crate::CursorShape {
        self.cursors
            .map_or(crate::CursorShape::Default, |(hover, drag)| {
                if captured { drag } else { hover }
            })
    }
    fn pointer_motion(&self, cx: &mut Input<'_>, at: (f64, f64)) {
        self.point(cx, at, DrawingInput::Hover);
    }
    fn pointer_leave(&self, _: &mut Input<'_>) {
        self.send(DrawingInput::Leave);
    }
    fn press(&self, cx: &mut Input<'_>, at: (f64, f64)) {
        cx.effects.capture = Capture::Take;
        self.point(cx, at, DrawingInput::Press);
    }
    fn drag(&self, cx: &mut Input<'_>, at: (f64, f64)) {
        self.point(cx, at, DrawingInput::Drag);
    }
    fn release(&self, cx: &mut Input<'_>, at: (f64, f64)) {
        cx.effects.capture = Capture::Release;
        self.point(cx, at, DrawingInput::Release);
    }
    fn scroll(&self, cx: &mut Input<'_>, pixels: f64) {
        cx.effects.handled = true;
        self.send(DrawingInput::Scroll(pixels));
    }
    fn body(&self, cx: &Build<'_>) -> Node {
        Node::spacer(cx.key("room"))
            .width(self.size.0)
            .height(self.size.1)
    }
    fn image(&self) -> Option<&str> {
        (!self.name.is_empty()).then_some(self.name.as_str())
    }
    fn semantics(
        &self,
        _cx: &Read<'_>,
        node: &mut nk_a11y::Node,
        _children: &mut Vec<SemanticChild>,
    ) {
        node.description = self.description.clone();
    }
    fn paint(&self, cx: &mut Paint<'_>, phase: PaintPhase) {
        let r = cx.rect;
        let clip = intersect(r, cx.visible);
        if phase != PaintPhase::Under || cx.alpha <= 0. || clip[2] <= 0. || clip[3] <= 0. {
            return;
        }
        let frame = DrawingAreaFrame {
            origin: (r[0], r[1]),
            size: (r[2], r[3]),
            scale: cx.canvas.scale(),
            clip,
            opacity: cx.alpha,
            ink: cx.look.tokens.look,
        };
        cx.canvas.clip(rect(&clip));
        let fading = cx.alpha < 1.;
        if fading {
            cx.canvas.push_opacity(cx.alpha);
        }
        self.painter.paint(cx.canvas, &frame);
        if fading {
            cx.canvas.pop_opacity();
        }
        cx.canvas.pop_clip();
    }
}

fn intersect(a: Rect, b: Rect) -> Rect {
    let x = a[0].max(b[0]);
    let y = a[1].max(b[1]);
    let right = (a[0] + a[2]).min(b[0] + b[2]);
    let bottom = (a[1] + a[3]).min(b[1] + b[3]);
    [x, y, (right - x).max(0.), (bottom - y).max(0.)]
}
