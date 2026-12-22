// SPDX-License-Identifier: LGPL-3.0-or-later
//! The level bar (`nk::LevelBar`, `Gtk.LevelBar`, `NSLevelIndicator`, SwiftUI's `Gauge`): a
//! level within a range that the app measures (a battery, a signal, a disk, a password's
//! strength), filling a bar from its start. Read only: what changes it is the thing it
//! measures. Past a mark the app gives, its fill takes the warning or the critical colour;
//! the marks run one way, high is bad (a disk) or low is bad (a battery). Its measures and
//! colours are the tokens' (`status.json` `level`). A reader hears a level bar with its value.
use super::*;

/// Where a level turns bad, and which way: past `warning` the fill is the warning colour,
/// past `critical` the critical one.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct LevelMarks {
    pub warning: f64,
    pub critical: f64,
    /// High is bad: past means at or above. Otherwise past means at or below.
    pub high: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LevelBar {
    pub value: f64,
    pub min: f64,
    pub max: f64,
    pub marks: Option<LevelMarks>,
    /// What a reader calls it, when no label beside it says it.
    pub name: Option<String>,
    /// What a reader hears as its value; by default its share of the range, in percent.
    pub text: Option<String>,
    /// How far a task has come (`nk::ProgressIndicator`): its fill is the accent.
    #[serde(default)]
    pub progress: bool,
}

/// Which fill a level takes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Level {
    Normal,
    Warning,
    Critical,
}

impl LevelBar {
    /// How far along the range it is, 0..=1; an empty range is empty.
    pub(crate) fn share(&self) -> f64 {
        let span = self.max - self.min;
        if span.is_finite() && span > 0. && self.value.is_finite() {
            ((self.value - self.min) / span).clamp(0., 1.)
        } else {
            0.
        }
    }
    pub(crate) fn level(&self) -> Level {
        let Some(m) = self.marks else {
            return Level::Normal;
        };
        let past = |mark: f64| {
            if m.high {
                self.value >= mark
            } else {
                self.value <= mark
            }
        };
        if past(m.critical) {
            Level::Critical
        } else if past(m.warning) {
            Level::Warning
        } else {
            Level::Normal
        }
    }
}

impl Component for LevelBar {
    fn body(&self, cx: &Build<'_>) -> Node {
        Node::row(cx.key("track"), vec![]).height(cx.look.tokens.status.level_thickness)
    }
    fn frame(&self, look: ComponentContext<'_>) -> FrameSpec {
        let t = &look.tokens.status;
        FrameSpec {
            least: (t.level_width, t.level_thickness),
        }
    }
    fn label(&self) -> Option<&str> {
        self.name.as_deref()
    }
    fn role(&self) -> Option<nk_a11y::Role> {
        Some(if self.progress {
            nk_a11y::Role::ProgressBar
        } else {
            nk_a11y::Role::LevelBar
        })
    }
    fn semantics(&self, _cx: &Read<'_>, n: &mut nk_a11y::Node, _: &mut Vec<SemanticChild>) {
        let text = self
            .text
            .clone()
            .unwrap_or_else(|| format!("{:.0}%", self.share() * 100.));
        n.value = Some(nk_a11y::ValueInfo {
            min: self.min,
            max: self.max,
            current: self.value,
            step: 0.,
            text,
        });
    }
    fn paint(&self, cx: &mut Paint<'_>, phase: PaintPhase) {
        if phase != PaintPhase::Under {
            return;
        }
        let t = &cx.look.tokens.status;
        let r = cx.rect;
        let thick = t.level_thickness.min(r[3]);
        let bar = [r[0], r[1] + (r[3] - thick) / 2., r[2], thick];
        let radius = thick / 2.;
        let fill = match self.level() {
            Level::Normal if self.progress => cx.look.tokens.look.accent,
            Level::Normal => t.level,
            Level::Warning => t.level_warning,
            Level::Critical => t.level_critical,
        };
        let (track, fill) = (cx.ink(t.level_track), cx.ink(fill));
        let share = self.share();
        let visible = cx.visible;
        cx.canvas.clip(rect(&visible));
        cx.canvas.rounded_rect(rect(&bar), radius, track);
        if share > 0. {
            // Never thinner than round: a sliver keeps its rounded ends.
            let width = (bar[2] * share).max(thick.min(bar[2]));
            cx.canvas
                .rounded_rect(rect(&[bar[0], bar[1], width, thick]), radius, fill);
        }
        cx.canvas.pop_clip();
    }
}
