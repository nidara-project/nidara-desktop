// SPDX-License-Identifier: LGPL-3.0-or-later
//! A progress bar (`nk::ProgressBar`, `Gtk.ProgressBar`, `NSProgressIndicator`): how far
//! something has come, filling along its rectangle's width. It reads over any picture: a dark
//! rim around a faint track, and the fill. Drawn, never a control: what it measures is said by
//! the control it belongs to.
use super::shape::color;
use super::*;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ProgressBar {
    /// How far, 0..=1.
    pub value: f64,
    /// The bar's thickness: its rectangle's height, which rounds its ends.
    pub thickness: f64,
    pub ink: [u8; 4],
}

impl Component for ProgressBar {
    fn body(&self, cx: &Build<'_>) -> Node {
        Node::spacer(cx.key("track"))
    }
    fn paint(&self, cx: &mut Paint<'_>, phase: PaintPhase) {
        if phase != PaintPhase::Under {
            return;
        }
        let r = rect(&cx.rect);
        let canvas = &mut *cx.canvas;
        let bar = self.thickness;
        let rim = (bar * 0.3) as f32;
        let outer = nk_text::Rect {
            x: r.x - rim,
            y: r.y - rim,
            width: r.width + 2. * rim,
            height: r.height + 2. * rim,
        };
        canvas.rounded_rect(outer, bar / 2. + rim as f64, nk_render::rgba(0, 0, 0, 150));
        canvas.rounded_rect(r, bar / 2., nk_render::rgba(255, 255, 255, 70));
        if self.value > 0. {
            let fill = nk_text::Rect {
                width: (r.width as f64 * self.value).max(bar) as f32,
                ..r
            };
            canvas.rounded_rect(fill, bar / 2., color(self.ink));
        }
    }
}

impl ProgressBar {
    /// The bar as a node, to place where its track is drawn (`Overlay::layer_in`).
    pub fn node(self, key: impl Into<Key>) -> Node {
        Node::drawing(key, Part::ProgressBar(self))
    }
}
