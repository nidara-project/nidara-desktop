// SPDX-License-Identifier: LGPL-3.0-or-later
//! The Kit's tooltip (VIEW.md §27; `Gtk.Tooltip`, AppKit's `toolTip`, SwiftUI's `.help`): a
//! short text beside what it names, on a glass bubble pointing at it, after the pointer rests
//! there. A window shows a node's (`Node::tooltip`) by itself; a surface of the shell (the
//! dock) opens one for its items with the same two pieces:
//!
//! - `TooltipTiming` says when: after `delay` at rest on a thing; at once on the next thing
//!   while one shows or `grace` after it closed; never again on a thing that was pressed until
//!   the pointer goes to another.
//! - `Tooltip` is the popup: passive (no grab, never takes the pointer, the keyboard or a
//!   press), its text in the Small type wrapped at `max_width`, on Hyalo's panel glass, or
//!   an opaque ground of its own without the glass. Plain, it stands `gap` from what it
//!   names; pointing, it is a glass bubble with a pointer toward it (`bubble`), for where it
//!   must be plain which of many alike things it names (the dock's icons).
//!
//! Measures and timing are `toolkit/tokens/tooltip.json`'s.
use crate::bubble;
use crate::tokens::TooltipStyle;
use crate::window::WindowLook;
use crate::{Type, Weight};
use nk_text::{Layout, TextBackend};
use nk_wayland::{Material, Pane, PopupEvent, PopupId, PopupPlacement, PopupSide, Result, Surface};
use std::time::{Duration, Instant};

/// When a tooltip may show, for things named by a key `K` (a node's key, a dock item's).
#[derive(Debug)]
pub struct TooltipTiming<K> {
    over: Option<K>,
    since: Option<Instant>,
    /// The thing under the pointer was pressed: none on it until another.
    quiet: bool,
    /// One showed until `warm_until` (or still shows): the next shows at once.
    showing: bool,
    warm_until: Option<Instant>,
}

impl<K> Default for TooltipTiming<K> {
    fn default() -> Self {
        Self {
            over: None,
            since: None,
            quiet: false,
            showing: false,
            warm_until: None,
        }
    }
}

impl<K: PartialEq + Clone> TooltipTiming<K> {
    /// The pointer (or the keyboard) is on `thing`, None on nothing that has one. True when it
    /// changed thing.
    pub fn over(&mut self, thing: Option<&K>, now: Instant) -> bool {
        if self.over.as_ref() == thing {
            return false;
        }
        self.over = thing.cloned();
        self.since = thing.map(|_| now);
        self.quiet = false;
        true
    }
    /// A press, a key or a scroll: none on this thing any more, and none warm.
    pub fn press(&mut self) {
        self.quiet = true;
        self.showing = false;
        self.warm_until = None;
    }
    /// One opened.
    pub fn shown(&mut self) {
        self.showing = true;
    }
    /// The one showing closed (the pointer left it, or a press): the next is warm a while.
    pub fn hidden(&mut self, now: Instant, style: &TooltipStyle) {
        if std::mem::take(&mut self.showing) && !self.quiet {
            self.warm_until = Some(now + style.grace);
        }
    }
    fn warm(&self, now: Instant) -> bool {
        self.showing || self.warm_until.is_some_and(|until| now < until)
    }
    /// The thing whose tooltip is due now, if any.
    pub fn due(&self, now: Instant, style: &TooltipStyle) -> Option<&K> {
        let since = self.since?;
        (!self.quiet && (self.warm(now) || now.saturating_duration_since(since) >= style.delay))
            .then_some(self.over.as_ref()?)
    }
    /// How long until `due` may say yes, while it waits; a host wakes then.
    pub fn wait(&self, now: Instant, style: &TooltipStyle) -> Option<Duration> {
        let since = self.since?;
        (!self.quiet && !self.warm(now)).then(|| {
            style
                .delay
                .saturating_sub(now.saturating_duration_since(since))
        })
    }
}

/// A tooltip open on a popup of a window.
pub struct Tooltip {
    id: PopupId,
    anchor: [i32; 4],
    side: PopupSide,
    /// A pointer toward its anchor; else plain, `gap` from it.
    pointing: bool,
    gap: i32,
    /// Its text's bubble, and the popup's size: that and its pointer.
    natural: (u32, u32),
    size: (u32, u32),
    layout: Layout,
    text: String,
    /// Where it was placed, and for which anchor: the body and its pointer follow both.
    placed: Option<([i32; 4], [i32; 4])>,
    body: [f64; 4],
    material: Option<Material>,
    dirty: bool,
}

impl Tooltip {
    /// Opens `text` beside `anchor` (the host surface's coordinates), on its `side`;
    /// `pointing`, with a pointer toward it.
    pub fn open(
        window: &mut Surface,
        look: &WindowLook,
        backend: &mut dyn TextBackend,
        text: &str,
        anchor: [i32; 4],
        side: PopupSide,
        pointing: bool,
    ) -> Result<Self> {
        let style = look.tokens.tooltip;
        let layout = backend.layout(
            text,
            &look.types.style(Type::Small, Weight::Regular),
            (style.max_width - 2. * style.padding_x) as f32,
        )?;
        let m = layout.measured_size();
        let natural = (
            (f64::from(m.width) + 2. * style.padding_x).ceil() as u32,
            (f64::from(m.height) + 2. * style.padding_y).ceil() as u32,
        );
        let gap = style.gap.round() as i32;
        let size = sized(natural, side, pointing);
        let id = window.open_passive_popup(
            PopupPlacement {
                anchor: spaced(anchor, side, pointing, gap),
                size,
            },
            side,
        )?;
        Ok(Self {
            id,
            anchor,
            side,
            pointing,
            gap,
            natural,
            size,
            layout,
            text: text.into(),
            placed: None,
            body: [0., 0., f64::from(natural.0), f64::from(natural.1)],
            material: None,
            dirty: true,
        })
    }

    /// The popup it is on, to route `Event::PopupOverlay` by.
    pub fn id(&self) -> PopupId {
        self.id
    }

    /// What it says.
    pub fn text(&self) -> &str {
        &self.text
    }

    /// Whether it points at what it names.
    pub fn pointing(&self) -> bool {
        self.pointing
    }

    /// Follows what it names to a new place, at the same size.
    pub fn follow(
        &mut self,
        window: &mut Surface,
        anchor: [i32; 4],
        side: PopupSide,
    ) -> Result<()> {
        if anchor == self.anchor && side == self.side {
            return Ok(());
        }
        (self.anchor, self.side) = (anchor, side);
        self.size = sized(self.natural, side, self.pointing);
        window.reposition_popup_overlay(
            self.id,
            PopupPlacement {
                anchor: spaced(anchor, side, self.pointing, self.gap),
                size: self.size,
            },
            0,
        )
    }

    pub fn close(self, window: &mut Surface) {
        window.close_menu_popup(self.id);
    }

    /// The popup's events; false once the compositor dismissed it.
    pub fn event(&mut self, event: PopupEvent) -> bool {
        match event {
            PopupEvent::Done => false,
            PopupEvent::Configure => {
                self.dirty = true;
                true
            }
            _ => true,
        }
    }

    /// Paints it for the place Hyalo gave it, when anything changed.
    pub fn sync(&mut self, window: &mut Surface, look: &WindowLook) -> Result<()> {
        let Some(geometry) = window.popup_overlay_geometry(self.id) else {
            return Ok(());
        };
        let style = look.tokens.tooltip;
        if self.placed != Some((geometry, self.anchor)) {
            self.placed = Some((geometry, self.anchor));
            let (width, height) = (f64::from(geometry[2].max(1)), f64::from(geometry[3].max(1)));
            let (body, pane) = self
                .pointing
                .then(|| bubble::place(geometry, self.anchor, style.radius))
                .flatten()
                .unwrap_or((
                    [0., 0., width, height],
                    Pane {
                        x: 0.,
                        y: 0.,
                        width,
                        height,
                        radius: style.radius.min(width.min(height) / 2.),
                        exponent: 2.,
                        pointer: None,
                    },
                ));
            self.body = body;
            self.material = look
                .panel
                .at(pane.width.min(pane.height))
                .ok()
                .map(|mut m| {
                    m.shapes = vec![pane];
                    m
                });
            self.dirty = true;
        }
        if !self.dirty {
            return Ok(());
        }
        let Some(mut frame) = window.popup_overlay_frame(self.id)? else {
            return Ok(());
        };
        frame.material &= self.material.is_some();
        let mut c = nk_render::Canvas::new(frame.pixel_width, frame.pixel_height, frame.scale);
        let [bx, by, width, height] = self.body;
        if !frame.material {
            // No compositor glass: an opaque ground of its own, without a pointer (D5), the
            // one a menu has without it.
            let mut ground = look.tokens.dropdown.menu.background;
            ground.components[3] = 1.;
            c.rounded_rect(
                nk_text::Rect {
                    x: bx as f32,
                    y: by as f32,
                    width: width as f32,
                    height: height as f32,
                },
                style.radius.min(width.min(height) / 2.),
                ground,
            );
        }
        let m = self.layout.measured_size();
        let origin = (
            (bx + (width - f64::from(m.width)) / 2.) as f32,
            (by + (height - f64::from(m.height)) / 2.) as f32,
        );
        c.layout(&self.layout, origin, look.tokens.look.primary)?;
        if window.paint_popup_overlay(self.id, frame, &c.finish(), self.material.as_ref())? {
            self.dirty = false;
        }
        Ok(())
    }
}

/// Its size: its text's, even across the side it stands on (the compositor centres it by
/// halving), with a pointer's room when it points.
fn sized(natural: (u32, u32), side: PopupSide, pointing: bool) -> (u32, u32) {
    if pointing {
        return bubble::with_pointer(natural, side);
    }
    let even = |v: u32| v + v % 2;
    match side {
        PopupSide::Below
        | PopupSide::Above
        | PopupSide::AboveCentered
        | PopupSide::BelowCentered => (even(natural.0), natural.1),
        _ => (natural.0, even(natural.1)),
    }
}

/// What it is placed against: the anchor, grown by `gap` toward the sides it may stand on
/// when it is plain, so it stands apart from what it names (Hyalo may flip it to the other
/// side; the gap is there too). A pointing one touches it: its pointer is the gap.
fn spaced(anchor: [i32; 4], side: PopupSide, pointing: bool, gap: i32) -> [i32; 4] {
    if pointing {
        return anchor;
    }
    let [x, y, w, h] = anchor;
    match side {
        PopupSide::Below
        | PopupSide::Above
        | PopupSide::AboveCentered
        | PopupSide::BelowCentered => [x, y - gap, w, h + 2 * gap],
        _ => [x - gap, y, w + 2 * gap, h],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_plain_one_stands_a_gap_from_what_it_names_and_a_pointing_one_has_its_pointer_s_room() {
        let anchor = [100, 40, 32, 32];
        assert_eq!(
            spaced(anchor, PopupSide::Below, false, 6),
            [100, 34, 32, 44]
        );
        assert_eq!(spaced(anchor, PopupSide::Right, false, 6), [94, 40, 44, 32]);
        assert_eq!(spaced(anchor, PopupSide::Below, true, 6), anchor);
        assert_eq!(sized((81, 29), PopupSide::Below, false), (82, 29));
        assert_eq!(
            sized((81, 29), PopupSide::Below, true),
            (82, 29 + bubble::ARROW_H as u32)
        );
    }

    #[test]
    fn a_rest_shows_it_the_next_thing_at_once_and_a_press_silences_it() {
        let style = crate::tests::tokens().tooltip;
        let mut h = TooltipTiming::<&str>::default();
        let t = Instant::now();
        let ms = |n| t + Duration::from_millis(n);
        assert!(h.over(Some(&"a"), t));
        assert_eq!(h.due(ms(499), &style), None);
        assert_eq!(h.wait(ms(100), &style), Some(Duration::from_millis(400)));
        assert_eq!(h.due(ms(500), &style), Some(&"a"));
        h.shown();
        // Moving within the thing changes nothing; to the next: at once.
        assert!(!h.over(Some(&"a"), ms(600)));
        assert!(h.over(Some(&"b"), ms(700)));
        assert_eq!(h.due(ms(700), &style), Some(&"b"));
        // Off things: the next is warm for the grace, then cold.
        h.over(None, ms(800));
        h.hidden(ms(800), &style);
        h.over(Some(&"c"), ms(900));
        assert_eq!(h.due(ms(900), &style), Some(&"c"), "within the grace");
        h.shown();
        h.over(None, ms(1000));
        h.hidden(ms(1000), &style);
        h.over(Some(&"d"), ms(1000) + style.grace);
        assert_eq!(
            h.due(ms(1000) + style.grace, &style),
            None,
            "past the grace"
        );
        // A press: none here, none warm for the next.
        h.shown();
        h.press();
        assert_eq!(h.due(ms(9000), &style), None);
        h.over(Some(&"e"), ms(9100));
        assert_eq!(h.due(ms(9100), &style), None);
        assert_eq!(h.due(ms(9600), &style), Some(&"e"));
    }
}
