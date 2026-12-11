// SPDX-License-Identifier: LGPL-3.0-or-later
//! The dock's marks (`nk::assemblies::DockMark`, `DockCount`), #1296 step 3: what the dock
//! draws on and around an app's icon. The running dot, the highlight of an accepted drop, the
//! roving focus, the progress along the icon's foot, the separator's line and the count in
//! the icon's corner. Drawn, never controls: a reader hears none of them, since the item they
//! belong to (`DockItem`) says what they mean.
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

/// The separator's size, the dock's icon size, as a slider holds it: what a reader hears and
/// sets.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DockSize {
    pub min: f64,
    pub max: f64,
    pub current: f64,
    pub step: f64,
    /// What the size says: "48 pixels".
    pub text: String,
}

/// One of the dock's items as a reader and the keyboard know it: a button heard by the
/// item's name, its state after it (running, a count, progress), or with `size` the
/// separator, the dock's size adjuster, a slider. Placed over the item's art, it paints
/// nothing and lets the pointer through: the art and the marks are drawn beside it, and its
/// focus is shown by the dock's own ring (`DockMark::Ring`), never the kit's.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DockItem {
    pub name: String,
    pub description: String,
    /// False: a reader hears it unavailable and it does not activate.
    pub enabled: bool,
    pub size: Option<DockSize>,
}

/// Whether the item's menu or window chooser is open (`Host::hold_for`).
#[derive(Default)]
struct ItemState {
    expanded: bool,
}

impl Component for DockItem {
    fn body(&self, cx: &Build<'_>) -> Node {
        Node::spacer(cx.key("body"))
    }
    fn state(&self) -> Option<Box<dyn Any>> {
        Some(Box::<ItemState>::default())
    }
    fn request(&self, cx: &mut Input<'_>, request: Request) {
        match request {
            Request::Expanded(on) => {
                if let Some(s) = cx
                    .state
                    .as_deref_mut()
                    .and_then(|s| s.downcast_mut::<ItemState>())
                {
                    s.expanded = on;
                }
                cx.effects.handled = true;
            }
            // Activated as any pressable control is.
            Request::Activate => {
                if let Some(press) = self.press_behavior() {
                    press.key(cx, crate::KeyInput::Activate, |cx| self.activate(cx));
                }
            }
            _ => {}
        }
    }
    fn press_behavior(&self) -> Option<Press> {
        self.size.is_none().then_some(Press)
    }
    fn focus_outline(&self, _cx: &Read<'_>) -> Option<FocusOutline> {
        None
    }
    fn semantics(&self, cx: &Read<'_>, n: &mut nk_a11y::Node, _: &mut Vec<SemanticChild>) {
        // Every item has a menu, the separator included, so none is heard "collapsed" at
        // rest (a dock that said it of each icon would be noise): only open, expanded.
        n.states.expanded = cx
            .state
            .and_then(|s| s.downcast_ref::<ItemState>())
            .is_some_and(|s| s.expanded);
        n.states.expandable = n.states.expanded;
        if let Some(s) = &self.size {
            n.value = Some(nk_a11y::ValueInfo {
                min: s.min,
                max: s.max,
                current: s.current,
                step: s.step,
                text: s.text.clone(),
            });
            n.actions = vec![nk_a11y::Action::Focus, nk_a11y::Action::SetValue];
        }
    }
}

impl DockItem {
    /// The item as a node, to place over its art (`Overlay::layer_in`). A reader's activation
    /// reports `action`; its value set on the separator arrives as `ReaderRequest::SetValue`
    /// on the node's id, which the dock clamps and sends as a size.
    pub fn node(self, key: impl Into<Key>, action: impl Into<String>) -> Node {
        let role = if self.size.is_some() {
            crate::Role::Slider
        } else {
            crate::Role::Button
        };
        let key: Key = key.into();
        let body = Node::spacer(format!("{}/body", key.0));
        let mut n = Node::control(key, self.name.clone(), action, body).role(role);
        if let Kind::Control(c) = &mut n.kind {
            c.description = self.description.clone();
            c.enabled = self.enabled;
            c.pointer = false;
            c.part = Some(Box::new(Part::DockItem(self)));
        }
        n
    }
}
