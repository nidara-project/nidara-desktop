// SPDX-License-Identifier: LGPL-3.0-or-later
//! What a slider holds and how its value moves: clamped to the range and snapped to the step,
//! the same from the keys, the pointer, the model or an assistive technology.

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
const LEFT: u32 = 0xff51;
const UP: u32 = 0xff52;
const RIGHT: u32 = 0xff53;
const DOWN: u32 = 0xff54;
const PAGE_UP: u32 = 0xff55;
const PAGE_DOWN: u32 = 0xff56;
const HOME: u32 = 0xff50;
const END: u32 = 0xff57;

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
    pub fn key(&self, value: f32, sym: u32, page: f32) -> Option<f32> {
        Some(match sym {
            RIGHT | UP => self.stepped(value, 1.),
            LEFT | DOWN => self.stepped(value, -1.),
            PAGE_UP => self.stepped(value, page),
            PAGE_DOWN => self.stepped(value, -page),
            HOME => self.min,
            END => self.snap(self.max),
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
        assert_eq!(r.key(4500., RIGHT, 10.), Some(4600.));
        assert_eq!(r.key(4500., UP, 10.), Some(4600.));
        assert_eq!(r.key(4500., LEFT, 10.), Some(4400.));
        assert_eq!(r.key(4500., DOWN, 10.), Some(4400.));
        assert_eq!(r.key(4500., PAGE_UP, 10.), Some(5500.));
        assert_eq!(r.key(4500., PAGE_DOWN, 10.), Some(3500.));
        assert_eq!(r.key(6500., RIGHT, 10.), Some(6500.));
        assert_eq!(r.key(1000., LEFT, 10.), Some(1000.));
        assert_eq!(r.key(4500., HOME, 10.), Some(1000.));
        assert_eq!(r.key(4500., END, 10.), Some(6500.));
        assert_eq!(r.key(4500., 0x61, 10.), None);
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
