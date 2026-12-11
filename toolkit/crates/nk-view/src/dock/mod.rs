// SPDX-License-Identifier: LGPL-3.0-or-later
//! The dock's assembly (VIEW.md §34, #1296): where its slots go and how far it shrinks to fit
//! (`geometry`), magnification under the pointer, items sliding to a new slot, the
//! attention bounce (`Motion`), auto-hide's slide out past the screen edge (`autohide`), the
//! separator's resize drag (`resize`) and what a drop of files carries (`drop`). Pure: no clock of its own and no Wayland; the dock app says
//! when it is, and draws what these say. Its pieces (`DockItem`, `DockMark`, `DockCount`) are
//! in `nk::assemblies`.
mod attention;
/// Auto-hide: the dock sliding out past its screen edge and back (`Hide`).
pub mod autohide;
/// Files and folders dropped on the dock: their local paths.
pub mod drop;
mod geometry;
/// Resizing the dock from its separator: the size the drag and the keys ask for.
pub mod resize;
mod spring;

pub use attention::{Attention, BOUNCE, CYCLES, FRAME};
pub use geometry::*;
pub use spring::Spring;

use std::collections::HashMap;
use std::time::Instant;

/// One item drawn away from its slot, easing back to it on both axes.
#[derive(Clone, Copy, Debug, Default)]
struct Slide {
    x: Spring,
    y: Spring,
}

/// What moves in the dock: how far magnification has come in (`presence`, 0 at rest, 1 under
/// the pointer), each item still sliding to its slot, and the attention bounce.
#[derive(Debug)]
pub struct Motion {
    presence: Spring,
    presence_target: f64,
    presence_at: Instant,
    slides: HashMap<String, Slide>,
    slides_at: Instant,
    attention: Attention,
}

impl Default for Motion {
    fn default() -> Self {
        let now = Instant::now();
        Self {
            presence: Spring::default(),
            presence_target: 0.,
            presence_at: now,
            slides: HashMap::new(),
            slides_at: now,
            attention: Attention::default(),
        }
    }
}

impl Motion {
    /// How far magnification has come in now, 0..=1 (`Layout::magnify`'s `presence`).
    pub fn presence(&self) -> f64 {
        self.presence.value.max(0.)
    }

    /// Where magnification is going: 1 while the pointer is over the dock, 0 once it left.
    pub fn presence_target(&self) -> f64 {
        self.presence_target
    }

    /// Magnification arrived where it was going.
    pub fn presence_settled(&self) -> bool {
        self.presence.value == self.presence_target
    }

    /// Magnification goes toward `target` from `now`; the same target again changes nothing.
    pub fn aim(&mut self, target: f64, now: Instant) {
        if target != self.presence_target {
            self.presence_target = target;
            self.presence_at = now;
        }
    }

    /// Magnification goes out from `now`, its clock restarted even when it already was.
    pub fn leave(&mut self, now: Instant) {
        self.presence_target = 0.;
        self.presence_at = now;
    }

    /// Magnification at `target` at once, as reduced motion has it.
    pub fn snap(&mut self, target: f64) {
        self.presence_target = target;
        self.presence.snap(target);
    }

    /// Magnification a frame further on, on the spring; reduced motion jumps to the target.
    /// True when it moved.
    pub fn ease(&mut self, now: Instant, reduce_motion: bool) -> bool {
        let dt = now
            .saturating_duration_since(self.presence_at)
            .as_secs_f64();
        self.presence_at = now;
        if self.presence_settled() {
            return false;
        }
        if reduce_motion {
            self.presence.snap(self.presence_target);
        } else {
            self.presence.advance(self.presence_target, dt);
        }
        true
    }

    /// Item `key` is drawn `way` from its slot now: it slides there from wherever it was, at
    /// the speed it already had, so a slide that changes course never jerks.
    pub fn slide(&mut self, key: &str, way: (f64, f64)) {
        let v = self
            .slides
            .get(key)
            .map_or((0., 0.), |s| (s.x.velocity, s.y.velocity));
        let spring = |value, velocity| Spring { value, velocity };
        self.slides.insert(
            key.to_string(),
            Slide {
                x: spring(way.0, v.0),
                y: spring(way.1, v.1),
            },
        );
    }

    /// Item `key` is in its slot: no slide.
    pub fn stop_slide(&mut self, key: &str) {
        self.slides.remove(key);
    }

    /// The slides set since the last call start from `now`.
    pub fn slides_from(&mut self, now: Instant) {
        self.slides_at = now;
    }

    /// When the slides last moved.
    pub fn slides_at(&self) -> Instant {
        self.slides_at
    }

    /// How far item `key` is drawn from its slot now.
    pub fn offset(&self, key: &str) -> (f64, f64) {
        self.slides
            .get(key)
            .map_or((0., 0.), |s| (s.x.value, s.y.value))
    }

    /// Item `key` is still sliding to its slot.
    pub fn sliding(&self, key: &str) -> bool {
        self.slides.contains_key(key)
    }

    /// Some item is still sliding.
    pub fn any_sliding(&self) -> bool {
        !self.slides.is_empty()
    }

    /// The slides, a frame further on: each eases to its slot on the magnification's
    /// spring, which starts slowly; an arrived one is forgotten. The exponential before it
    /// (a 60 ms time constant) started at full speed and read as a jump.
    pub fn ease_slides(&mut self, now: Instant) {
        let dt = now.saturating_duration_since(self.slides_at).as_secs_f64();
        self.slides_at = now;
        self.slides.retain(|_, s| {
            let x = s.x.advance(0., dt);
            let y = s.y.advance(0., dt);
            x || y
        });
    }

    /// The attention bounce.
    pub fn attention(&self) -> &Attention {
        &self.attention
    }

    pub fn attention_mut(&mut self) -> &mut Attention {
        &mut self.attention
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn magnification_eases_in_on_the_spring_and_reduced_motion_jumps() {
        let mut m = Motion::default();
        let t = Instant::now();
        m.aim(1., t);
        assert!(!m.presence_settled());
        assert!(m.ease(t + Duration::from_millis(16), false));
        let first = m.presence();
        assert!(first > 0. && first < 0.5, "starts slowly: {first}");
        let mut now = t + Duration::from_millis(16);
        for _ in 0..60 {
            now += Duration::from_millis(16);
            m.ease(now, false);
        }
        assert!(m.presence_settled() && m.presence() == 1.);
        assert!(
            !m.ease(now + Duration::from_millis(16), false),
            "settled: nothing moves"
        );
        m.leave(now);
        assert!(m.ease(now + Duration::from_millis(16), true));
        assert_eq!(m.presence(), 0.);
    }

    #[test]
    fn a_slide_keeps_its_speed_when_it_changes_course_and_ends_in_its_slot() {
        let mut m = Motion::default();
        let t = Instant::now();
        m.slide("a", (40., 0.));
        m.slides_from(t);
        m.ease_slides(t + Duration::from_millis(32));
        let (x, _) = m.offset("a");
        assert!(x < 40. && x > 0.);
        // Sent somewhere else mid-way: it carries the speed it had.
        let speed = m.slides["a"].x.velocity;
        m.slide("a", (-20., 0.));
        assert_eq!(m.slides["a"].x.velocity, speed);
        let mut now = t + Duration::from_millis(32);
        while m.any_sliding() && now < t + Duration::from_secs(3) {
            now += Duration::from_millis(16);
            m.ease_slides(now);
        }
        assert!(!m.sliding("a") && m.offset("a") == (0., 0.));
    }
}
