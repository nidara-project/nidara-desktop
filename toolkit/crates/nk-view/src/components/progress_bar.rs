// SPDX-License-Identifier: LGPL-3.0-or-later
//! The progress bar (`nk::ProgressBar`, `Gtk.ProgressBar`, `NSProgressIndicator`): how far a
//! task has come. In a page it is the level bar's gauge filled with the accent, and a reader
//! hears a progress bar with its share. Over a picture (GTK's `.osd`) it is as thick as its
//! rectangle, with a dark rim around a faint track so it reads on anything. Read only.
use super::level_bar::{paint_gauge, percent};
use super::shape::color;
use super::*;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ProgressBar {
    /// How far, 0..=1.
    pub value: f64,
    /// What a reader calls it, when no label beside it says it.
    pub name: Option<String>,
    /// What a reader hears as its value; by default its share, in percent.
    pub text: Option<String>,
    /// Over a picture, filled with this ink.
    pub over: Option<[u8; 4]>,
}

impl ProgressBar {
    /// How far along it is, 0..=1; a value that is no number is no progress.
    fn share(&self) -> f64 {
        if self.value.is_finite() {
            self.value.clamp(0., 1.)
        } else {
            0.
        }
    }
}

impl Component for ProgressBar {
    fn body(&self, cx: &Build<'_>) -> Node {
        let track = cx.key("track");
        if self.over.is_some() {
            Node::spacer(track)
        } else {
            Node::row(track, vec![]).height(cx.look.tokens.status.level_thickness)
        }
    }
    fn frame(&self, look: ComponentContext<'_>) -> FrameSpec {
        let t = &look.tokens.status;
        FrameSpec {
            least: if self.over.is_some() {
                (0., 0.)
            } else {
                (t.level_width, t.level_thickness)
            },
        }
    }
    fn label(&self) -> Option<&str> {
        self.name.as_deref()
    }
    fn role(&self) -> Option<nk_a11y::Role> {
        self.over.is_none().then_some(nk_a11y::Role::ProgressBar)
    }
    fn semantics(&self, _cx: &Read<'_>, n: &mut nk_a11y::Node, _: &mut Vec<SemanticChild>) {
        let share = self.share();
        n.value = Some(nk_a11y::ValueInfo {
            min: 0.,
            max: 1.,
            current: share,
            step: 0.,
            text: self.text.clone().unwrap_or_else(|| percent(share)),
        });
    }
    fn paint(&self, cx: &mut Paint<'_>, phase: PaintPhase) {
        if phase != PaintPhase::Under {
            return;
        }
        let share = self.share();
        let Some(ink) = self.over else {
            return paint_gauge(cx, share, cx.look.tokens.look.accent);
        };
        let r = rect(&cx.rect);
        let bar = cx.rect[3];
        let rim = (bar * 0.3) as f32;
        let outer = nk_text::Rect {
            x: r.x - rim,
            y: r.y - rim,
            width: r.width + 2. * rim,
            height: r.height + 2. * rim,
        };
        let canvas = &mut *cx.canvas;
        canvas.rounded_rect(outer, bar / 2. + rim as f64, nk_render::rgba(0, 0, 0, 150));
        canvas.rounded_rect(r, bar / 2., nk_render::rgba(255, 255, 255, 70));
        if share > 0. {
            let fill = nk_text::Rect {
                width: (r.width as f64 * share).max(bar) as f32,
                ..r
            };
            canvas.rounded_rect(fill, bar / 2., color(ink));
        }
    }
}
