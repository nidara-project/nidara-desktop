// SPDX-License-Identifier: LGPL-3.0-or-later
//! What a slider holds and how its value moves: clamped to the range and snapped to the step,
//! the same from the keys, the pointer, the model or an assistive technology.

use crate::components::{Capture, Component, Input};
use crate::{Axis, KeyInput, SliderRange};

/// Pointer capture for a stepped track or a displacement from the press.
pub struct Drag(DragMode);

enum DragMode {
    Track {
        axis: Axis,
        start: f64,
        span: f64,
        range: ValueRange,
    },
    Offset,
    Point,
}

/// What a captured drag reports to the widget.
pub enum DragValue {
    Started(f64),
    Changed(f64),
    Finished,
    OffsetStarted,
    OffsetChanged(f64, f64),
    OffsetFinished(f64, f64),
    /// Where the pointer is, in input coordinates: from the press on, so a press jumps there.
    PointStarted(f64, f64),
    PointChanged(f64, f64),
    PointFinished(f64, f64),
}

#[derive(Clone, Copy)]
pub(crate) enum DragPhase {
    Press,
    Motion,
    Release,
}

impl Drag {
    /// A track whose signed span runs from the minimum to the maximum.
    pub fn track(range: &SliderRange, axis: Axis, start: f64, span: f64) -> Self {
        Self(DragMode::Track {
            axis,
            start,
            span,
            range: range.range(),
        })
    }

    /// The pointer displacement in input coordinates since the initial press.
    pub fn offset() -> Self {
        Self(DragMode::Offset)
    }

    /// The pointer's position in input coordinates, from the press on: a plane that
    /// picks the point under the pointer (a colour area).
    pub fn point() -> Self {
        Self(DragMode::Point)
    }

    pub(crate) fn dispatch(
        part: &(impl Component + ?Sized),
        cx: &mut Input<'_>,
        (x, y): (f64, f64),
        phase: DragPhase,
    ) -> bool {
        let Some(Self(mode)) = part.drag_behavior(cx) else {
            return false;
        };
        let value = match mode {
            DragMode::Track {
                axis,
                start,
                span,
                range,
            } => {
                let along = match axis {
                    Axis::Horizontal => x,
                    Axis::Vertical => y,
                };
                let at = || f64::from(range.at(((along - start) / span) as f32));
                match phase {
                    DragPhase::Press => DragValue::Started(at()),
                    DragPhase::Motion => DragValue::Changed(at()),
                    DragPhase::Release => DragValue::Finished,
                }
            }
            DragMode::Point => match phase {
                DragPhase::Press => DragValue::PointStarted(x, y),
                DragPhase::Motion => DragValue::PointChanged(x, y),
                DragPhase::Release => DragValue::PointFinished(x, y),
            },
            DragMode::Offset => match phase {
                DragPhase::Press => DragValue::OffsetStarted,
                DragPhase::Motion | DragPhase::Release => {
                    let Some((origin_x, origin_y)) = cx.capture_origin else {
                        return false;
                    };
                    let (dx, dy) = (x - origin_x, y - origin_y);
                    match phase {
                        DragPhase::Release => DragValue::OffsetFinished(dx, dy),
                        _ => DragValue::OffsetChanged(dx, dy),
                    }
                }
            },
        };
        match phase {
            DragPhase::Press => {
                cx.effects.capture = Capture::Take;
                cx.effects.arm = true;
                cx.effects.focus = true;
            }
            DragPhase::Release => cx.effects.capture = Capture::Release,
            DragPhase::Motion => {}
        }
        part.drag_value(cx, value);
        true
    }
}

/// Arrow, page and endpoint input for a stepped value.
pub struct Step {
    range: ValueRange,
    value: f32,
    page: f32,
}

impl Step {
    pub fn range(range: &SliderRange, value: f64, page_steps: f64) -> Self {
        Self {
            range: range.range(),
            value: value as f32,
            page: page_steps as f32,
        }
    }

    pub(crate) fn at(&self, key: KeyInput) -> Option<f64> {
        self.range.key(self.value, key, self.page).map(f64::from)
    }
}

/// A slider's range, and how its value is said ("4500 K").
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct ValueRange {
    pub min: f32,
    pub max: f32,
    /// The smallest change; every value is `min + n·step`.
    pub step: f32,
    pub decimals: usize,
    /// Appended to the number, spacing included (" K").
    pub unit: String,
}
impl ValueRange {
    /// Clamp and snap to the step.
    pub fn snap(&self, value: f32) -> f32 {
        let steps = ((value.clamp(self.min, self.max) - self.min) / self.step).round();
        (self.min + steps * self.step).min(self.max)
    }
    /// `steps` steps on from `value` (back when negative); a slider never goes round.
    fn stepped(&self, value: f32, steps: f32) -> f32 {
        self.snap(value + steps * self.step)
    }
    /// The value at `fraction` of the way from the least to the greatest: the pointer.
    pub fn at(&self, fraction: f32) -> f32 {
        self.snap(self.min + fraction.clamp(0., 1.) * (self.max - self.min))
    }
    /// What a key makes of `value`: None when the key is not a range key. The arrows step,
    /// Page Up/Down `page` steps, Home and End go to the ends.
    fn key(&self, value: f32, key: KeyInput, page: f32) -> Option<f32> {
        use KeyInput::*;
        Some(match key {
            Right | Up => self.stepped(value, 1.),
            Left | Down => self.stepped(value, -1.),
            PageUp => self.stepped(value, page),
            PageDown => self.stepped(value, -page),
            LineStart => self.min,
            LineEnd => self.snap(self.max),
            _ => return None,
        })
    }
    pub fn text(&self, value: f32) -> String {
        format!("{:.*}{}", self.decimals, value, self.unit)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kelvin() -> ValueRange {
        ValueRange {
            min: 1000.,
            max: 6500.,
            step: 100.,
            decimals: 0,
            unit: " K".into(),
        }
    }

    #[test]
    fn every_value_is_clamped_and_on_a_step() {
        let r = kelvin();
        assert_eq!(r.snap(4549.), 4500.);
        assert_eq!(r.snap(4551.), 4600.);
        assert_eq!(r.snap(-3.), 1000.);
        assert_eq!(r.snap(9000.), 6500.);
        assert_eq!(r.at(0.), 1000.);
        assert_eq!(r.at(1.), 6500.);
        assert_eq!(r.at(0.5), 3800.);
        assert_eq!(r.at(2.), 6500.);
    }

    #[test]
    fn the_keys_step_page_and_reach_the_ends_without_going_round() {
        let r = kelvin();
        assert_eq!(r.key(4500., KeyInput::Right, 10.), Some(4600.));
        assert_eq!(r.key(4500., KeyInput::Up, 10.), Some(4600.));
        assert_eq!(r.key(4500., KeyInput::Left, 10.), Some(4400.));
        assert_eq!(r.key(4500., KeyInput::Down, 10.), Some(4400.));
        assert_eq!(r.key(4500., KeyInput::PageUp, 10.), Some(5500.));
        assert_eq!(r.key(4500., KeyInput::PageDown, 10.), Some(3500.));
        assert_eq!(r.key(6500., KeyInput::Right, 10.), Some(6500.));
        assert_eq!(r.key(1000., KeyInput::Left, 10.), Some(1000.));
        assert_eq!(r.key(4500., KeyInput::LineStart, 10.), Some(1000.));
        assert_eq!(r.key(4500., KeyInput::LineEnd, 10.), Some(6500.));
        assert_eq!(r.key(4500., KeyInput::Tab, 10.), None);
    }

    #[test]
    fn a_value_is_said_with_its_decimals_and_unit() {
        assert_eq!(kelvin().text(4500.), "4500 K");
        let percent = ValueRange {
            min: 0.,
            max: 1.,
            step: 0.05,
            decimals: 2,
            unit: " %".into(),
        };
        assert_eq!(percent.text(0.5), "0.50 %");
        assert_eq!(percent.text(-0.25), "-0.25 %");
    }
}
