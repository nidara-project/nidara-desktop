//! The room a step's page has: the window's size less the open sidebar, in logical pixels.
//! Every page takes its measures from it, so a maximised window shows a larger page instead
//! of the default window's page floating in empty space.

use nk::Space;

/// Page size after sidebar allocation, in logical pixels.
#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub struct Room(f64, f64);

impl Room {
    /// The default window (1100×680) with its sidebar open: where every base measure is set.
    const BASE: (f64, f64) = (850., 680.);
    /// From here on a page has reached its largest measures (a maximised 1920×1080 window).
    const FULL: (f64, f64) = (1600., 1000.);

    pub fn new((w, h): (f64, f64)) -> Self {
        Self(w, h)
    }
    pub fn width(self) -> f64 {
        self.0
    }
    pub fn height(self) -> f64 {
        self.1
    }
    pub fn large(self) -> bool {
        self.0 >= 1120. && self.1 >= 970.
    }
    pub fn wide(self) -> bool {
        self.0 >= 770.
    }
    pub fn padding(self) -> f64 {
        (self.0 / 30.).round().clamp(12., 68.)
    }
    pub fn gap(self) -> Space {
        if self.large() {
            Space::S6
        } else if self.1 < 660. {
            Space::S2
        } else {
            Space::S3
        }
    }
    /// The width of each of `n` equal columns, whatever the text in them would like.
    pub fn column(self, n: usize, padding: f64, gap: f64) -> f64 {
        ((self.0 - 2. * padding - gap * (n - 1) as f64) / n as f64).floor()
    }
    pub fn inset(self) -> Space {
        if self.large() { Space::S6 } else { Space::S3 }
    }
    /// How far the room has grown from the default window towards a maximised one, 0 to 1.
    /// The scarcer axis decides, so a tall narrow window does not widen a form.
    fn growth(self) -> f64 {
        if self == Self::default() {
            return 0.;
        }
        let across = (self.0 - Self::BASE.0) / (Self::FULL.0 - Self::BASE.0);
        let down = (self.1 - Self::BASE.1) / (Self::FULL.1 - Self::BASE.1);
        across.min(down).clamp(0., 1.)
    }
    /// A measure that is `base` in the default window and grows with the room up to `max`.
    pub fn scale(self, base: f64, max: f64) -> f64 {
        (base + (max - base) * self.growth()).round()
    }
}

#[cfg(test)]
mod tests {
    use super::Room;

    #[test]
    fn measures_grow_from_the_default_window_to_a_maximised_one() {
        let at = |w, h| Room::new((w, h)).scale(400., 520.);
        assert_eq!(at(850., 680.), 400.);
        assert_eq!(
            at(700., 560.),
            400.,
            "a smaller window never shrinks a measure"
        );
        assert_eq!(at(1670., 1040.), 520.);
        assert_eq!(
            at(2310., 1440.),
            520.,
            "nothing grows past a maximised 1920×1080"
        );
        assert_eq!(at(2310., 680.), 400., "the scarcer axis decides");
        assert_eq!(at(1225., 840.), 460.);
    }
}
