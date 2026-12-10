// SPDX-License-Identifier: LGPL-3.0-or-later
//! The dock's marks (`nk::assemblies::DockMark`, `DockCount`), #1296 step 3: what the dock
//! draws on and around an app's icon. The running dot, the highlight of an accepted drop, the
//! roving focus, the progress along the icon's foot, the separator's line and the count in
//! the icon's corner. Drawn, never controls: a reader hears none of them, since the icon they
//! belong to says what they mean.
use super::*;

/// One of the dock's marks, filling the rectangle it is placed in.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum DockMark {
    /// Filled, its corners rounded by `radius`: the running dot, an accepted drop's highlight,
    /// the tile under a Trash the icon theme has no picture for.
    Fill { radius: f64, ink: [u8; 4] },
    /// A ring `width` wide just inside its rectangle, rounded by `radius`: the roving focus.
    Ring {
        radius: f64,
        width: f64,
        ink: [u8; 4],
    },
    /// Progress along the icon's foot, its rectangle the track and `bar` its thickness: a dark
    /// rim, so it reads over light art, around a faint track, so it reads over dark art, and a
    /// fill in `ink` `value` of the way along.
    Progress { value: f64, bar: f64, ink: [u8; 4] },
    /// A separator: one device pixel across its rectangle, starting `at` device pixels along
    /// the dock (`horizontal`: along x). Between two pixels it is handed from one to the next
    /// (`hand_over`), never split evenly, which would read as a blurred line while it moves.
    Rule {
        at: f64,
        horizontal: bool,
        ink: [u8; 4],
    },
}

fn color([r, g, b, a]: [u8; 4]) -> Color {
    nk_render::rgba(r, g, b, a)
}

impl Component for DockMark {
    fn body(&self, cx: &Build<'_>) -> Node {
        Node::spacer(cx.key("mark"))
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
            Self::Progress { value, bar, ink } => {
                let rim = (bar * 0.3) as f32;
                let outer = nk_text::Rect {
                    x: r.x - rim,
                    y: r.y - rim,
                    width: r.width + 2. * rim,
                    height: r.height + 2. * rim,
                };
                canvas.rounded_rect(outer, bar / 2. + rim as f64, nk_render::rgba(0, 0, 0, 150));
                canvas.rounded_rect(r, bar / 2., nk_render::rgba(255, 255, 255, 70));
                if value > 0. {
                    let fill = nk_text::Rect {
                        width: (r.width as f64 * value).max(bar) as f32,
                        ..r
                    };
                    canvas.rounded_rect(fill, bar / 2., color(ink));
                }
            }
            Self::Rule {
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

/// A count in an app icon's corner: a pill in the danger colour (`--nidara-danger`) filling
/// its rectangle, with the figure in the primary ink. `figure` is where the figure's text
/// starts, from the pill's top-left, and the room it is laid out in.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DockCount {
    pub text: String,
    pub style: nk_text::TextStyle,
    pub figure: Rect,
}

impl Component for DockCount {
    fn body(&self, cx: &Build<'_>) -> Node {
        Node::overlay(cx.key("count"), Node::spacer(cx.key("room"))).layer_in(
            self.figure,
            Node::text(cx.key("figure"), self.text.clone(), self.style.clone()),
        )
    }
    fn paint(&self, cx: &mut Paint<'_>, phase: PaintPhase) {
        if phase != PaintPhase::Under {
            return;
        }
        let back = cx.ink(cx.look.tokens.look.danger);
        let r = cx.rect;
        cx.canvas.rounded_rect(rect(&r), r[3] / 2., back);
    }
}

impl DockMark {
    /// The mark as a node, to place where it is drawn (`Overlay::layer_in`).
    pub fn node(self, key: impl Into<Key>) -> Node {
        Node::drawing(key, Part::DockMark(self))
    }
}

impl DockCount {
    /// The count as a node, to place where its pill is drawn (`Overlay::layer_in`).
    pub fn node(self, key: impl Into<Key>) -> Node {
        Node::drawing(key, Part::DockCount(self))
    }
}
