// SPDX-License-Identifier: LGPL-3.0-or-later
//! The spinner (`nk::Spinner`): work going on whose length is not known — an arc turning
//! over a faint ring, `size` across (VIEW.md §22). Drawn, never a control: no pointer, no Tab
//! stop. While one is on show the view keeps animating (`ViewState::animating`), and it turns
//! with the view's clock, so every spinner in a window turns together.
use super::*;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Spinner {
    pub size: f64,
}

/// Where the arc starts, as a share of a turn clockwise from the top, `clock` seconds into
/// the view's life.
pub(crate) fn phase(clock: f64, period: std::time::Duration) -> f64 {
    (clock / period.as_secs_f64()).rem_euclid(1.)
}

impl Component for Spinner {
    fn body(&self, cx: &Build<'_>) -> Node {
        Node::row(cx.key("room"), vec![])
            .width(self.size)
            .height(self.size)
            .across(crate::Align::Center)
            .down(crate::Align::Center)
    }
    fn frame(&self, _look: ComponentLook<'_>) -> FrameSpec {
        FrameSpec {
            least: (self.size, self.size),
            ..FrameSpec::default()
        }
    }
    fn paint(&self, cx: &mut Paint<'_>, phase: PaintPhase) {
        if phase != PaintPhase::Under {
            return;
        }
        let t = cx.look.tokens.status;
        let r = cx.rect;
        let d = self.size.min(r[2]).min(r[3]);
        let stroke = (d * t.stroke_ratio).max(t.min_stroke);
        let radius = (d - stroke) / 2.;
        if radius <= 0. {
            return;
        }
        let center = (r[0] + r[2] / 2., r[1] + r[3] / 2.);
        let (track, ink) = (cx.ink(t.track), cx.ink(t.spinner));
        let start = self::phase(cx.clock, t.period);
        let visible = cx.visible;
        cx.canvas.clip(rect(&visible));
        cx.canvas.arc(center, radius, stroke, 0., 1., track);
        cx.canvas.arc(center, radius, stroke, start, t.arc, ink);
        cx.canvas.pop_clip();
    }
}
