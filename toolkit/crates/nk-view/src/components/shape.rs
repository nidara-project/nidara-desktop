// SPDX-License-Identifier: LGPL-3.0-or-later
//! Plain shapes (`nk::Shape`): drawings that fill the rectangle they are placed in, such as a
//! dot that says something runs, the highlight under an accepted drop, a ring that shows where
//! the keyboard is when the control under it draws none of its own, or a hairline that
//! divides. Drawn, never controls: a reader hears none of them; the control beside them says
//! what they mean.
use super::*;

/// A shape, filling the rectangle it is placed in (`Overlay::layer_in`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Shape {
    /// Filled, its corners rounded by `radius`.
    Fill { radius: f64, ink: [u8; 4] },
    /// A ring `width` wide just inside its rectangle, rounded by `radius`.
    Ring {
        radius: f64,
        width: f64,
        ink: [u8; 4],
    },
    /// One device pixel across its rectangle, `at` device pixels along the surface
    /// (`horizontal`: along x). Between two pixels it is handed from one to the next
    /// (`hand_over`), never split evenly, which would read as a blurred line while it moves.
    Line {
        at: f64,
        horizontal: bool,
        ink: [u8; 4],
    },
}

pub(super) fn color([r, g, b, a]: [u8; 4]) -> Color {
    nk_render::rgba(r, g, b, a)
}

impl Component for Shape {
    fn body(&self, cx: &Build<'_>) -> Node {
        Node::spacer(cx.key("shape"))
    }
    fn paint(&self, cx: &mut Paint<'_>, phase: PaintPhase) {
        if phase != PaintPhase::Under {
            return;
        }
        let r = rect(&cx.rect);
        let canvas = &mut *cx.canvas;
        match *self {
            Self::Fill { radius, ink } => canvas.rounded_rect(r, radius, color(ink)),
            Self::Ring { radius, width, ink } => {
                canvas.rounded_ring(r, radius, width, color(ink));
            }
            Self::Line {
                at,
                horizontal,
                ink,
            } => {
                let s = canvas.scale();
                let (pixel, next) = hand_over(at);
                for (k, share) in [(pixel, 1. - next), (pixel + 1., next)] {
                    if share <= 0. {
                        continue;
                    }
                    let along = (k / s) as f32;
                    let px = (1. / s) as f32;
                    let line = if horizontal {
                        nk_text::Rect {
                            x: along,
                            width: px,
                            ..r
                        }
                    } else {
                        nk_text::Rect {
                            y: along,
                            height: px,
                            ..r
                        }
                    };
                    let [v0, v1, v2, a] = ink;
                    let a = (f64::from(a) * share).round() as u8;
                    canvas.rect(line, nk_render::rgba(v0, v1, v2, a));
                }
            }
        }
    }
}

impl Shape {
    /// The shape as a node, to place where it is drawn (`Overlay::layer_in`).
    pub fn node(self, key: impl Into<Key>) -> Node {
        Node::drawing(key, Part::Shape(self))
    }
}

/// A one-pixel line at device coordinate `at`: the pixel it starts in and the share of its
/// ink that the next pixel takes. Split evenly by coverage, a line between two pixels is two
/// faint ones, which reads blurred while it moves; instead it stays whole in one pixel near
/// either edge and crosses to the next over the middle `HAND_OVER` of a pixel, easing in and
/// out of the crossing so it never visibly kicks off or lands: it moves continuously and never
/// jumps.
pub fn hand_over(at: f64) -> (f64, f64) {
    const HAND_OVER: f64 = 0.6;
    let pixel = at.floor();
    let t = ((at - pixel - 0.5) / HAND_OVER + 0.5).clamp(0., 1.);
    (pixel, t * t * (3. - 2. * t))
}
