// SPDX-License-Identifier: LGPL-3.0-or-later
//! The battery glyph (`nk::BatteryIcon`): an outline filled in proportion to its charge, the
//! success colour while it charges and the danger colour when it is low. One drawing for every
//! place that shows a battery, at any size. Drawn, never heard: what holds it says the charge.
use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct BatteryIcon {
    /// 0..=1.
    pub charge: f64,
    pub charging: bool,
    pub size: f64,
}

/// At and below this charge it is low.
const LOW: f64 = 0.15;
/// The grid its measures are in, as an interface glyph's.
const GRID: f64 = 24.;

impl BatteryIcon {
    /// The charge drawn, never out of the outline.
    fn share(&self) -> f64 {
        if self.charge.is_finite() {
            self.charge.clamp(0., 1.)
        } else {
            0.
        }
    }
}

impl Component for BatteryIcon {
    fn body(&self, cx: &Build<'_>) -> Node {
        Node::spacer(cx.key("glyph"))
            .width(self.size)
            .height(self.size)
    }
    fn paint(&self, cx: &mut Paint<'_>, phase: PaintPhase) {
        if phase != PaintPhase::Under {
            return;
        }
        let r = cx.rect;
        let unit = r[2].min(r[3]) / GRID;
        let at = |x: f64, y: f64, w: f64, h: f64| {
            rect(&[r[0] + x * unit, r[1] + y * unit, w * unit, h * unit])
        };
        let look = &cx.look.tokens.look;
        let share = self.share();
        let outline = cx.ink(look.primary.multiply_alpha(0.9));
        let fill = cx.ink(if self.charging {
            look.success.with_alpha(0.95)
        } else if share <= LOW {
            look.danger.with_alpha(0.95)
        } else {
            look.primary
        });
        let visible = cx.visible;
        let c = &mut *cx.canvas;
        c.clip(rect(&visible));
        c.rounded_ring(at(0., 5., 20.5, 14.), 3. * unit, 2. * unit, outline);
        c.rounded_rect(at(22., 9., 2., 6.), unit, outline);
        let gap = 0.75;
        let width = (16.5 - 2. * gap) * share;
        if width * unit > 0.5 {
            c.rounded_rect(
                at(2. + gap, 7. + gap, width, 10. - 2. * gap),
                ((1. - gap) * unit).max(0.5),
                fill,
            );
        }
        c.pop_clip();
    }
}
