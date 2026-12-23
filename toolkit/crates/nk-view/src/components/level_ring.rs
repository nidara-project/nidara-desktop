// SPDX-License-Identifier: LGPL-3.0-or-later
//! The level ring (`nk::LevelRing`, SwiftUI's `Gauge` in its circular style): what
//! `nk::LevelBar` says, round, for where a bar does not fit (a tile, a dashboard), with a short
//! text in the middle. Read only. Its fills are the level bar's, its track the fill faded; its
//! measures are the tokens' (`status.json` `level.ring`). A reader hears a level bar with its
//! value; the text in the middle is only drawn.
use super::level_bar::{Level, LevelBar};
use super::*;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LevelRing {
    pub level: LevelBar,
    /// Its side.
    pub size: f64,
    /// Drawn in the middle.
    pub label: Option<String>,
}

impl Component for LevelRing {
    fn body(&self, cx: &Build<'_>) -> Node {
        let ring = &cx.look.tokens.status.level_ring;
        let inside = self.label.iter().map(|label| {
            let mut style = cx
                .look
                .types
                .style(crate::Type::Body, crate::Weight::Regular);
            style.size = (self.size * ring.text_ratio).round() as f32;
            Node::text(cx.key("text"), label.clone(), style).presentational()
        });
        Node::row(cx.key("ring"), inside.collect())
            .align(crate::Align::Center)
            .justify(crate::Justify::Center)
            .width(self.size)
            .height(self.size)
    }
    fn label(&self) -> Option<&str> {
        self.level.label()
    }
    fn role(&self) -> Option<nk_a11y::Role> {
        self.level.role()
    }
    fn semantics(&self, cx: &Read<'_>, n: &mut nk_a11y::Node, children: &mut Vec<SemanticChild>) {
        self.level.semantics(cx, n, children);
    }
    fn paint(&self, cx: &mut Paint<'_>, phase: PaintPhase) {
        if phase != PaintPhase::Under {
            return;
        }
        let t = &cx.look.tokens.status;
        let ring = t.level_ring;
        let fill = cx.ink(match self.level.level() {
            Level::Normal => t.level,
            Level::Warning => t.level_warning,
            Level::Critical => t.level_critical,
        });
        let r = cx.rect;
        let side = r[2].min(r[3]);
        let stroke = (side * ring.stroke_ratio).round().max(ring.min_stroke);
        let centre = (r[0] + r[2] / 2., r[1] + r[3] / 2.);
        let radius = ((side - stroke) / 2.).max(0.);
        let visible = cx.visible;
        cx.canvas.clip(rect(&visible));
        cx.canvas.progress_arc(
            centre,
            radius,
            stroke,
            1.,
            fill.multiply_alpha(ring.track_opacity as f32),
        );
        cx.canvas
            .progress_arc(centre, radius, stroke, self.level.share(), fill);
        cx.canvas.pop_clip();
    }
}
