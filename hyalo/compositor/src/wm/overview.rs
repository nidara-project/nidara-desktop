//! The overview (#1105), first version: the desktop zoomed out, drawn by Hyalo.
//!
//! - **What it shows.** The output's current desktop shrinks to a card in the middle of what
//!   the bar and the dock leave free: its wallpaper and its windows, live. Behind the card, a
//!   dark backdrop. The bar and the dock stay where they are, over it.
//! - **Where each window goes.** Where it really is, scaled with the card, when no two windows
//!   overlap; spread in a grid of the card when some do, or when one is minimized (a minimized
//!   window is shown like the others, owner 2026-11-15). Its dialogs go with it.
//! - **What it takes.** A click on a window focuses it (restoring it if it was minimized) and
//!   closes the overview; a click anywhere else that is not the bar or the dock closes it. The
//!   pointer selects the window under it; the arrows move the selection, Enter chooses,
//!   Escape closes. Every other key is kept from the apps while it is open.
//! - **How it moves.** One progress from 0 to 1, retargeted where it is when it is opened or
//!   closed again half-way, so a gesture can drive it later. Reduce motion: no movement.
//!
//! Not yet (#1105): the neighbouring desktops at the sides, the strip of desktops in the
//! bar's capsule, titles and icons, moving windows between desktops, the close button.

use std::time::{Duration, Instant};

use smithay::desktop::{Space, Window, layer_map_for_output};
use smithay::output::Output;
use smithay::utils::{Logical, Rectangle};

use super::minimize::Placement;
use super::{Wm, WindowId};

type RectF = Rectangle<f64, Logical>;

/// How long it takes to open or to close.
pub const DURATION: Duration = Duration::from_millis(350);
/// How much of the free area the card takes at most, each way.
const CARD_SHARE: f64 = 0.86;
/// Behind the card: near black, the wallpaper's own colour left to the card.
pub const BACKDROP: smithay::backend::renderer::Color32F = smithay::backend::renderer::Color32F::new(0.035, 0.035, 0.045, 1.0);
/// A window chosen with the pointer or the keys is drawn this much larger.
pub const SELECTED_GROWTH: f64 = 1.05;

/// An overview open on one output, or closing.
#[derive(Debug, Clone)]
pub struct Overview {
    pub output: String,
    from: f64,
    to: f64,
    start: Instant,
    duration: Duration,
    /// The window the pointer or the keys are on.
    pub selected: Option<WindowId>,
    /// Where the pointer last chose: Hyalo re-sends the pointer where it is after a change,
    /// and only a real move may take the selection from the keys.
    pub pointer: Option<smithay::utils::Point<f64, Logical>>,
}

impl Overview {
    pub fn opening(output: String, selected: Option<WindowId>, now: Instant, animate: bool) -> Self {
        Self { output, from: 0.0, to: 1.0, start: now, duration: if animate { DURATION } else { Duration::ZERO }, selected, pointer: None }
    }

    /// The raw progress at `now`, 0 = the desktop as it is, 1 = zoomed out.
    fn linear(&self, now: Instant) -> f64 {
        let t = if self.duration.is_zero() {
            1.0
        } else {
            (now.saturating_duration_since(self.start).as_secs_f64() / self.duration.as_secs_f64()).min(1.0)
        };
        self.from + (self.to - self.from) * t
    }

    /// The progress at `now`, eased.
    pub fn progress(&self, now: Instant) -> f64 {
        let x = self.linear(now);
        super::minimize::ease(x.clamp(0.0, 1.0))
    }

    /// Opened (or opening): it takes the clicks and the keys.
    pub fn open(&self) -> bool {
        self.to >= 1.0
    }

    /// Back toward 0 (or 1) from where it is now, in the share of the time that is left.
    pub fn retarget(&mut self, to: f64, now: Instant, animate: bool) {
        let at = self.linear(now);
        self.from = at;
        self.to = to;
        self.start = now;
        self.duration = if animate { DURATION.mul_f64((to - at).abs()) } else { Duration::ZERO };
    }

    /// Closed and finished closing: nothing left to draw.
    pub fn gone(&self, now: Instant) -> bool {
        self.to <= 0.0 && self.linear(now) <= 0.0
    }

    /// Still moving at `now`.
    pub fn moving(&self, now: Instant) -> bool {
        !self.duration.is_zero() && now.saturating_duration_since(self.start) < self.duration
    }
}

/// A window the overview lays out: its whole box, and whether it is minimized.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Item {
    pub id: WindowId,
    pub frame: RectF,
    pub minimized: bool,
}

/// The card and where each window lands in it, both global logical px.
#[derive(Debug, Clone, PartialEq)]
pub struct Layout {
    pub card: RectF,
    pub targets: Vec<(WindowId, RectF)>,
}

fn overlap(a: RectF, b: RectF) -> bool {
    a.loc.x < b.loc.x + b.size.w && b.loc.x < a.loc.x + a.size.w && a.loc.y < b.loc.y + b.size.h && b.loc.y < a.loc.y + a.size.h
}

/// Where the card goes in `zone` (what the bar and the dock leave free) for an output whose
/// whole area is `output`, and where `items` land in it, in the order given.
pub fn layout(output: RectF, zone: RectF, items: &[Item]) -> Layout {
    let s = (zone.size.w * CARD_SHARE / output.size.w.max(1.0)).min(zone.size.h * CARD_SHARE / output.size.h.max(1.0)).min(1.0);
    let size = (output.size.w * s, output.size.h * s);
    let card = RectF::new((zone.loc.x + (zone.size.w - size.0) / 2.0, zone.loc.y + (zone.size.h - size.1) / 2.0).into(), size.into());
    let natural = |f: RectF| -> RectF {
        RectF::new((card.loc.x + (f.loc.x - output.loc.x) * s, card.loc.y + (f.loc.y - output.loc.y) * s).into(), (f.size.w * s, f.size.h * s).into())
    };
    let shown: Vec<&Item> = items.iter().filter(|i| !i.minimized).collect();
    let crowded = items.iter().any(|i| i.minimized) || shown.iter().enumerate().any(|(n, a)| shown[n + 1..].iter().any(|b| overlap(a.frame, b.frame)));
    if !crowded {
        return Layout { card, targets: items.iter().map(|i| (i.id, natural(i.frame))).collect() };
    }
    // Spread: a grid over the card, rows filled in reading order of where the windows are, the
    // last row centred. A window never grows past the card's own scale.
    let n = items.len();
    let cols = (n as f64).sqrt().ceil().max(1.0) as usize;
    let rows = n.div_ceil(cols);
    let pad = card.size.w * 0.04;
    let gap = card.size.w * 0.03;
    let inner = RectF::new((card.loc.x + pad, card.loc.y + pad).into(), ((card.size.w - 2.0 * pad).max(1.0), (card.size.h - 2.0 * pad).max(1.0)).into());
    let cell_w = (inner.size.w - gap * (cols as f64 - 1.0)) / cols as f64;
    let cell_h = (inner.size.h - gap * (rows as f64 - 1.0)) / rows as f64;
    let mut order: Vec<usize> = (0..n).collect();
    order.sort_by(|&a, &b| {
        let ca = (items[a].frame.loc.y + items[a].frame.size.h / 2.0, items[a].frame.loc.x + items[a].frame.size.w / 2.0);
        let cb = (items[b].frame.loc.y + items[b].frame.size.h / 2.0, items[b].frame.loc.x + items[b].frame.size.w / 2.0);
        // Windows in the same place keep their order by id, not by which was focused last: a
        // window never swaps places with another because it came to the front.
        ca.partial_cmp(&cb).unwrap_or(std::cmp::Ordering::Equal).then(items[a].id.cmp(&items[b].id))
    });
    let mut targets = vec![(0, RectF::default()); n];
    for (slot, &i) in order.iter().enumerate() {
        let (row, col) = (slot / cols, slot % cols);
        let in_row = if row == rows - 1 { n - row * cols } else { cols };
        let shift = (cols - in_row) as f64 * (cell_w + gap) / 2.0;
        let cell = RectF::new(
            (inner.loc.x + shift + col as f64 * (cell_w + gap), inner.loc.y + row as f64 * (cell_h + gap)).into(),
            (cell_w, cell_h).into(),
        );
        let f = items[i].frame;
        let k = (cell.size.w / f.size.w.max(1.0)).min(cell.size.h / f.size.h.max(1.0)).min(s);
        let (w, h) = (f.size.w * k, f.size.h * k);
        targets[i] = (items[i].id, RectF::new((cell.loc.x + (cell.size.w - w) / 2.0, cell.loc.y + (cell.size.h - h) / 2.0).into(), (w, h).into()));
    }
    Layout { card, targets }
}

/// `a` moved toward `b` by `e`.
pub fn lerp(a: RectF, b: RectF, e: f64) -> RectF {
    let m = |x: f64, y: f64| x + (y - x) * e;
    RectF::new((m(a.loc.x, b.loc.x), m(a.loc.y, b.loc.y)).into(), (m(a.size.w, b.size.w), m(a.size.h, b.size.h)).into())
}

/// `r` grown by `k` about its middle.
pub fn grown(r: RectF, k: f64) -> RectF {
    let (w, h) = (r.size.w * k, r.size.h * k);
    RectF::new((r.loc.x - (w - r.size.w) / 2.0, r.loc.y - (h - r.size.h) / 2.0).into(), (w, h).into())
}

/// What one frame of the overview on an output shows.
#[derive(Debug, Clone)]
pub struct Frame {
    /// The card where it is now (the whole output at 0).
    pub card: RectF,
    /// Each window drawn and where, stacking order bottom first, dialogs after their window.
    pub windows: Vec<(WindowId, Placement)>,
    /// Where each laid-out window lands, for the pointer: stacking order bottom first.
    pub targets: Vec<(WindowId, RectF)>,
}

/// The windows the overview of `output` shows: its desktop's, in stacking order, minimized
/// ones included, dialogs left to their window.
fn items(wm: &Wm, output: &Output) -> (i32, Vec<Item>) {
    let Some(&ws) = wm.active.get(&output.name()) else { return (0, Vec::new()) };
    let items = wm
        .windows
        .iter()
        .filter(|m| m.workspace == ws && m.mapped && wm.parent_of(&m.window).is_none())
        .map(|m| Item { id: m.id, frame: m.frame().to_f64(), minimized: m.minimized.is_some() })
        .collect();
    (ws, items)
}

/// The overview of `output` as it shows at `now`, or `None` when it is not open there.
/// It locks `output`'s layer map: never call it while holding that map.
pub fn frame(wm: &Wm, space: &Space<Window>, output: &Output, now: Instant) -> Option<Frame> {
    let ov = wm.overview.as_ref().filter(|o| o.output == output.name())?;
    let og = space.output_geometry(output)?.to_f64();
    let zone = layer_map_for_output(output).non_exclusive_zone();
    let zone = RectF::new((og.loc.x + zone.loc.x as f64, og.loc.y + zone.loc.y as f64).into(), zone.size.to_f64());
    let (ws, items) = items(wm, output);
    let plan = layout(og, zone, &items);
    let e = ov.progress(now);
    let mut windows = Vec::new();
    for ((id, to), item) in plan.targets.iter().zip(&items) {
        let to = if ov.selected == Some(*id) && ov.open() { grown(*to, 1.0 + (SELECTED_GROWTH - 1.0) * e) } else { *to };
        // A minimized window grows out of its middle; the others come from where they are.
        let from = if item.minimized { RectF::new((to.loc.x + to.size.w / 2.0, to.loc.y + to.size.h / 2.0).into(), (0.0, 0.0).into()) } else { item.frame };
        let now_at = lerp(from, to, e);
        let k = now_at.size.w / item.frame.size.w.max(1.0);
        windows.push((*id, Placement { origin: now_at.loc, scale: k }));
        // Its dialogs, with it, where they are on it.
        for d in wm.windows.iter().filter(|d| d.id != *id && d.workspace == ws && d.mapped && wm.within(d, *id)) {
            let off = d.frame().loc.to_f64() - item.frame.loc;
            windows.push((d.id, Placement { origin: now_at.loc + off.upscale(k), scale: k }));
        }
    }
    Some(Frame { card: lerp(og, plan.card, e), windows, targets: plan.targets })
}

/// The window whose card is under `pos` on the overview `frame`, the one in front first.
pub fn window_at(frame: &Frame, pos: smithay::utils::Point<f64, Logical>) -> Option<WindowId> {
    frame.targets.iter().rev().find(|(_, r)| r.contains(pos)).map(|(id, _)| *id)
}

/// The next window from `from` in the direction `(dx, dy)` among `targets`: the nearest
/// whose middle lies that way.
pub fn neighbour(targets: &[(WindowId, RectF)], from: Option<WindowId>, dx: i32, dy: i32) -> Option<WindowId> {
    let mid = |r: &RectF| (r.loc.x + r.size.w / 2.0, r.loc.y + r.size.h / 2.0);
    let Some(start) = from.and_then(|f| targets.iter().find(|(id, _)| *id == f)) else {
        return targets.first().map(|(id, _)| *id);
    };
    let (sx, sy) = mid(&start.1);
    targets
        .iter()
        .filter(|(id, _)| *id != start.0)
        .filter_map(|(id, r)| {
            let (x, y) = mid(r);
            let along = (x - sx) * dx as f64 + (y - sy) * dy as f64;
            let across = ((x - sx) * dy as f64).abs() + ((y - sy) * dx as f64).abs();
            (along > 0.5).then_some((*id, along + 2.0 * across))
        })
        .min_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal))
        .map(|(id, _)| id)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn r(x: f64, y: f64, w: f64, h: f64) -> RectF {
        RectF::new((x, y).into(), (w, h).into())
    }
    fn item(id: WindowId, f: RectF) -> Item {
        Item { id, frame: f, minimized: false }
    }
    const OUT: (f64, f64, f64, f64) = (0.0, 0.0, 1920.0, 1080.0);

    #[test]
    fn the_card_sits_in_the_free_area_with_the_outputs_proportions() {
        let l = layout(r(OUT.0, OUT.1, OUT.2, OUT.3), r(0.0, 40.0, 1920.0, 960.0), &[]);
        assert!((l.card.size.w / l.card.size.h - 1920.0 / 1080.0).abs() < 1e-9);
        assert!(l.card.loc.y >= 40.0 && l.card.loc.y + l.card.size.h <= 1000.0);
        assert!((l.card.loc.x + l.card.size.w / 2.0 - 960.0).abs() < 1e-9);
    }

    #[test]
    fn windows_that_do_not_overlap_keep_their_places_scaled() {
        let a = item(1, r(0.0, 0.0, 960.0, 1080.0));
        let b = item(2, r(960.0, 0.0, 960.0, 1080.0));
        let l = layout(r(OUT.0, OUT.1, OUT.2, OUT.3), r(OUT.0, OUT.1, OUT.2, OUT.3), &[a, b]);
        let s = l.card.size.w / 1920.0;
        assert_eq!(l.targets[0].1, r(l.card.loc.x, l.card.loc.y, 960.0 * s, 1080.0 * s));
        assert!((l.targets[1].1.loc.x - (l.card.loc.x + 960.0 * s)).abs() < 1e-9);
    }

    #[test]
    fn overlapping_windows_are_spread_apart_inside_the_card() {
        let items = [item(1, r(100.0, 100.0, 800.0, 600.0)), item(2, r(200.0, 150.0, 800.0, 600.0)), item(3, r(300.0, 200.0, 800.0, 600.0))];
        let l = layout(r(OUT.0, OUT.1, OUT.2, OUT.3), r(OUT.0, OUT.1, OUT.2, OUT.3), &items);
        for (n, (_, a)) in l.targets.iter().enumerate() {
            assert!(l.card.contains(a.loc) && a.loc.x + a.size.w <= l.card.loc.x + l.card.size.w + 1e-9);
            for (_, b) in &l.targets[n + 1..] {
                assert!(!overlap(*a, *b), "{a:?} overlaps {b:?}");
            }
        }
    }

    #[test]
    fn a_minimized_window_spreads_the_desktop_even_without_overlap() {
        let a = item(1, r(0.0, 0.0, 960.0, 1080.0));
        let b = Item { minimized: true, ..item(2, r(960.0, 0.0, 960.0, 1080.0)) };
        let l = layout(r(OUT.0, OUT.1, OUT.2, OUT.3), r(OUT.0, OUT.1, OUT.2, OUT.3), &[a, b]);
        let s = l.card.size.w / 1920.0;
        // Spread: not where it would be scaled in place.
        assert_ne!(l.targets[0].1, r(l.card.loc.x, l.card.loc.y, 960.0 * s, 1080.0 * s));
        assert!(!overlap(l.targets[0].1, l.targets[1].1));
    }

    #[test]
    fn windows_in_the_same_place_keep_their_order_whatever_is_in_front() {
        let a = item(1, r(100.0, 100.0, 800.0, 600.0));
        let b = item(2, r(100.0, 100.0, 800.0, 600.0));
        let out = r(OUT.0, OUT.1, OUT.2, OUT.3);
        let front_b = layout(out, out, &[a, b]);
        let front_a = layout(out, out, &[b, a]);
        let x = |l: &Layout, id| l.targets.iter().find(|(i, _)| *i == id).unwrap().1.loc.x;
        assert!(x(&front_b, 1) < x(&front_b, 2));
        assert!(x(&front_a, 1) < x(&front_a, 2));
    }

    #[test]
    fn a_spread_window_never_grows_past_the_cards_scale() {
        let small = [item(1, r(0.0, 0.0, 200.0, 100.0)), item(2, r(50.0, 50.0, 200.0, 100.0))];
        let l = layout(r(OUT.0, OUT.1, OUT.2, OUT.3), r(OUT.0, OUT.1, OUT.2, OUT.3), &small);
        let s = l.card.size.w / 1920.0;
        for (_, t) in &l.targets {
            assert!(t.size.w <= 200.0 * s + 1e-9);
        }
    }

    #[test]
    fn closing_half_way_goes_back_from_where_it_is() {
        let t0 = Instant::now();
        let mut o = Overview::opening("A".into(), None, t0, true);
        let half = t0 + DURATION / 2;
        let at = o.linear(half);
        o.retarget(0.0, half, true);
        assert!((o.linear(half) - at).abs() < 1e-9);
        assert!(!o.open());
        assert!(o.gone(half + DURATION));
        // Without animations it is there at once, and gone at once.
        let mut still = Overview::opening("A".into(), None, t0, false);
        assert_eq!(still.progress(t0), 1.0);
        still.retarget(0.0, t0, false);
        assert!(still.gone(t0));
    }

    #[test]
    fn the_arrows_go_to_the_nearest_window_that_way() {
        let t = [(1, r(0.0, 0.0, 100.0, 100.0)), (2, r(200.0, 0.0, 100.0, 100.0)), (3, r(0.0, 200.0, 100.0, 100.0))];
        assert_eq!(neighbour(&t, Some(1), 1, 0), Some(2));
        assert_eq!(neighbour(&t, Some(1), 0, 1), Some(3));
        assert_eq!(neighbour(&t, Some(1), -1, 0), None);
        assert_eq!(neighbour(&t, None, 1, 0), Some(1));
        // Two windows side by side, as a spread lays them out.
        let side = [(1, r(132.8, 182.9, 486.8, 322.2)), (2, r(652.4, 182.9, 486.8, 322.2))];
        assert_eq!(neighbour(&side, Some(1), 1, 0), Some(2));
        assert_eq!(neighbour(&side, Some(2), -1, 0), Some(1));
    }
}

/// What a key does with the overview open.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Key {
    Close,
    Choose,
    Move(i32, i32),
    /// Kept from the apps, doing nothing.
    Nothing,
}

impl Key {
    pub fn of(sym: smithay::input::keyboard::Keysym) -> Self {
        use smithay::input::keyboard::keysyms as k;
        match sym.raw() {
            k::KEY_Escape => Key::Close,
            k::KEY_Return | k::KEY_KP_Enter | k::KEY_space => Key::Choose,
            k::KEY_Left => Key::Move(-1, 0),
            k::KEY_Right => Key::Move(1, 0),
            k::KEY_Up => Key::Move(0, -1),
            k::KEY_Down => Key::Move(0, 1),
            _ => Key::Nothing,
        }
    }
}

impl crate::state::Hyalo {
    /// Opens (`Some(true)`), closes (`Some(false)`) or toggles (`None`) the overview of the
    /// output the user is on.
    pub fn set_overview(&mut self, open: Option<bool>) -> Result<(), String> {
        let now = Instant::now();
        let animate = self.config.animations.enabled;
        let is_open = self.wm.overview.as_ref().is_some_and(|o| o.open());
        let open = open.unwrap_or(!is_open);
        if open == is_open {
            return Ok(());
        }
        if open {
            if self.lock.is_locked() {
                return Err("the session is locked".into());
            }
            let output = self.focused_output().ok_or("no output")?.name();
            let selected = self.wm.focused.filter(|f| {
                let ws = self.wm.active.get(&output).copied();
                self.wm.get(*f).is_some_and(|m| Some(m.workspace) == ws && self.wm.parent_of(&m.window).is_none())
            });
            match self.wm.overview.as_mut() {
                Some(o) if o.output == output => {
                    o.retarget(1.0, now, animate);
                    o.selected = selected;
                }
                _ => self.wm.overview = Some(Overview::opening(output, selected, now, animate)),
            }
            let at = self.seat.get_pointer().map(|p| p.current_location());
            if let Some(o) = self.wm.overview.as_mut() {
                o.pointer = at;
            }
        } else if let Some(o) = self.wm.overview.as_mut() {
            o.retarget(0.0, now, animate);
        }
        self.queue_redraw(None);
        Ok(())
    }

    /// The overview open on `output` at its end, for the pointer and the keys.
    fn overview_settled(&self) -> Option<Frame> {
        let ov = self.wm.overview.as_ref().filter(|o| o.open())?;
        let output = self.output_named(&ov.output)?;
        frame(&self.wm, &self.space, &output, Instant::now())
    }

    /// Whether the overview takes the pointer and the keys now.
    pub fn overview_open(&self) -> bool {
        self.wm.overview.as_ref().is_some_and(|o| o.open())
    }

    /// Whether the overview is drawn on the output under `pos`, open or closing.
    pub fn overview_under(&self, pos: smithay::utils::Point<f64, Logical>) -> bool {
        let Some(ov) = self.wm.overview.as_ref() else { return false };
        self.space.output_under(pos).next().is_some_and(|o| o.name() == ov.output)
    }

    /// The window `id` chosen: it comes to the front with the focus (back from the dock if it
    /// was minimized), and the overview closes.
    pub fn overview_choose(&mut self, id: Option<WindowId>) {
        if let Some(id) = id
            && self.wm.get(id).is_some()
        {
            self.focus_window(Some(id));
        }
        let _ = self.set_overview(Some(false));
    }

    /// A press at `pos` with the overview open, not on the bar or the dock.
    pub fn overview_press(&mut self, pos: smithay::utils::Point<f64, Logical>) {
        let id = self.overview_settled().and_then(|f| window_at(&f, pos));
        self.overview_choose(id);
    }

    /// The pointer at `pos` selects the window under it.
    pub fn overview_hover(&mut self, pos: smithay::utils::Point<f64, Logical>) {
        if self.wm.overview.as_ref().is_none_or(|o| o.pointer == Some(pos)) {
            return;
        }
        if let Some(o) = self.wm.overview.as_mut() {
            o.pointer = Some(pos);
        }
        let Some(id) = self.overview_settled().and_then(|f| window_at(&f, pos)) else { return };
        if let Some(o) = self.wm.overview.as_mut()
            && o.selected != Some(id)
        {
            o.selected = Some(id);
            self.queue_redraw(None);
        }
    }

    /// A key pressed with the overview open.
    pub fn overview_key(&mut self, key: Key) {
        match key {
            Key::Close => {
                let _ = self.set_overview(Some(false));
            }
            Key::Choose => {
                let id = self.wm.overview.as_ref().and_then(|o| o.selected);
                self.overview_choose(id);
            }
            Key::Move(dx, dy) => {
                let Some(f) = self.overview_settled() else { return };
                let from = self.wm.overview.as_ref().and_then(|o| o.selected);
                if let Some(next) = neighbour(&f.targets, from, dx, dy)
                    && let Some(o) = self.wm.overview.as_mut()
                {
                    o.selected = Some(next);
                    self.queue_redraw(None);
                }
            }
            Key::Nothing => {}
        }
    }

    /// Ends an overview that has finished closing; `true` while it still moves.
    pub fn step_overview(&mut self) -> bool {
        let now = Instant::now();
        if self.wm.overview.as_ref().is_some_and(|o| o.gone(now)) {
            self.wm.overview = None;
            return true;
        }
        self.wm.overview.as_ref().is_some_and(|o| o.moving(now))
    }
}
