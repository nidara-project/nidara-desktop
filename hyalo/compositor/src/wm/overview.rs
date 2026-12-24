//! The overview (#1105): the desktops zoomed out, drawn by Hyalo.
//!
//! - **What it shows.** The output's current desktop shrinks to a card in the middle of what
//!   the bar and its strip leave free: its wallpaper and its windows, live. The edges
//!   of the desktops beside it show at both sides. Behind them, the wallpaper out of focus and
//!   darkened. The dock goes past its edge as the desktop shrinks and comes back with it: what
//!   it does to a window (minimize it, its menus) says nothing here.
//! - **Where each window goes.** Where it really is, scaled with the card, when no two windows
//!   overlap; spread in a grid of the card when some do, or when one is minimized (a minimized
//!   window is shown like the others, and comes from its place in the dock). Its dialogs go
//!   with it. A window whose place changes while the overview is open glides to the new one.
//! - **The strip.** Every desktop as a miniature, its windows where they really are, in the
//!   places the shell gives (`overview_strip` over IPC: Hyalo cannot know a layout of the
//!   shell's). The shell draws what is around them, and each window's title and icon: it is
//!   told where the windows are (`Event::Overview`).
//! - **What it takes.** A click on a window focuses it (restoring it if it was minimized) and
//!   closes the overview; on a desktop beside, goes to it; anywhere else that is not the bar,
//!   closes. A window is dragged to a miniature, to the desktop beside, or held at
//!   the screen's edge to go to the next desktop with it. The pointer selects the window under
//!   it; the arrows move the selection, and past the last window go to the next desktop; a
//!   number goes to that desktop; Enter chooses, Escape closes. Every other key is kept from
//!   the apps while it is open.
//! - **How it moves.** One progress from 0 to 1, retargeted where it is when it is opened or
//!   closed again half-way, so a gesture can drive it later. Reduce motion: no movement.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use smithay::desktop::{Space, Window, layer_map_for_output};
use smithay::output::Output;
use smithay::utils::{Logical, Point, Rectangle, Size};
use smithay::wayland::shell::wlr_layer::{Anchor, Layer};

use super::minimize::{Placement, ease, fitted};
use super::{Wm, WindowId};

type RectF = Rectangle<f64, Logical>;

/// How long it takes to open, to close, or to go to another desktop.
pub const DURATION: Duration = Duration::from_millis(nidara_hyalo_ipc::OVERVIEW_MS);
/// How long a window takes to a new place in it.
const GLIDE: Duration = Duration::from_millis(200);
/// How much of the free area the card takes at most, each way.
const CARD_SHARE: f64 = 0.86;
/// Between two desktops, of the output's width.
const DESKTOP_GAP: f64 = 0.025;
/// A window chosen with the pointer or the keys is drawn this much larger.
pub const SELECTED_GROWTH: f64 = 1.03;
/// The desktops there always are, the bar's dots (`barmodel::WORKSPACES`).
const DESKTOPS: i32 = 5;
/// A press that moves this far carries the window, logical px.
const DRAG_START: f64 = 8.0;
/// A window carried is drawn this much smaller, and over the strip as wide as a miniature.
const CARRIED: f64 = 0.7;
/// Held this close to the screen's side for this long, a carried window goes to the next desktop.
const EDGE: f64 = 24.0;
const EDGE_HOLD: Duration = Duration::from_millis(600);

/// A value on its way to another.
#[derive(Debug, Clone, Copy)]
struct Glide<T> {
    from: T,
    to: T,
    start: Instant,
    duration: Duration,
}

impl<T: Copy> Glide<T> {
    fn at_rest(to: T, now: Instant) -> Self {
        Self { from: to, to, start: now, duration: Duration::ZERO }
    }
    fn share(&self, now: Instant) -> f64 {
        if self.duration.is_zero() {
            return 1.0;
        }
        ease((now.saturating_duration_since(self.start).as_secs_f64() / self.duration.as_secs_f64()).min(1.0))
    }
    fn moving(&self, now: Instant) -> bool {
        now.saturating_duration_since(self.start) < self.duration
    }
}

/// The left button held on the overview: a click, or a window carried once it has moved.
#[derive(Debug, Clone)]
struct Press {
    window: Option<WindowId>,
    from: Point<f64, Logical>,
    at: Point<f64, Logical>,
    carrying: bool,
    /// Where in the window it was taken, as shares of its box.
    hold: (f64, f64),
    /// How large it is drawn, of its own size.
    scale: Glide<f64>,
    /// Which side of the screen it is held at (-1 left, 1 right), and since when.
    edge: Option<(i32, Instant)>,
}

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
    pub pointer: Option<Point<f64, Logical>>,
    /// Going from one desktop to another: the place in the row it is seen from.
    pan: Option<Glide<f64>>,
    /// Where each window is in its card, by window: the card where it rests.
    places: HashMap<WindowId, (i32, Glide<RectF>)>,
    press: Option<Press>,
    /// The last step moved something: the frame after it is still owed.
    owed: bool,
}

impl Overview {
    pub fn opening(output: String, selected: Option<WindowId>, now: Instant, animate: bool) -> Self {
        Self {
            output,
            from: 0.0,
            to: 1.0,
            start: now,
            duration: if animate { DURATION } else { Duration::ZERO },
            selected,
            pointer: None,
            pan: None,
            places: HashMap::new(),
            press: None,
            owed: true,
        }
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
        ease(x.clamp(0.0, 1.0))
    }

    /// How far the bar's capsule has grown into the strip: the shell draws its glass by the
    /// same rule, so the miniatures lie on it all the way.
    fn grown(&self, now: Instant) -> f64 {
        let [x1, y1, x2, y2] = nidara_hyalo_ipc::OVERVIEW_STRIP_CURVE;
        super::motion::bezier((x1, y1), (x2, y2), self.linear(now).clamp(0.0, 1.0))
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
        now.saturating_duration_since(self.start) < self.duration
            || self.pan.is_some_and(|p| p.moving(now))
            || self.places.values().any(|(_, p)| p.moving(now))
            || self.press.as_ref().is_some_and(|p| p.scale.moving(now) || p.edge.is_some())
    }

    /// The zoom and the row are at rest: a window may still glide to its place.
    fn still(&self, now: Instant) -> bool {
        now.saturating_duration_since(self.start) >= self.duration && self.pan.is_none_or(|p| !p.moving(now))
    }

    /// The window being carried.
    fn carried(&self) -> Option<&Press> {
        self.press.as_ref().filter(|p| p.carrying)
    }

    /// The place in the row of desktops it is seen from, `rest` the current desktop's.
    fn position(&self, rest: usize, now: Instant) -> f64 {
        self.pan.map_or(rest as f64, |p| p.from + (p.to - p.from) * p.share(now))
    }

    /// From the desktop at `from` in the row to the one at `to`.
    pub fn go(&mut self, from: usize, to: usize, now: Instant, animate: bool) {
        let from = self.position(from, now);
        self.pan = animate.then_some(Glide { from, to: to as f64, start: now, duration: DURATION });
    }

    /// The windows' places are these now: a window whose place changed glides to it.
    fn place(&mut self, rest: Vec<(WindowId, i32, RectF)>, shift: impl Fn(i32) -> f64, now: Instant, animate: bool) -> bool {
        let mut changed = places_left(&self.places, &rest);
        let mut places = HashMap::new();
        for (id, desktop, to) in rest {
            let glide = match self.places.get(&id) {
                Some((d, g)) if *d == desktop && g.to == to => *g,
                Some((d, g)) if animate => {
                    // The same place on the screen, from the card it is in now.
                    let mut from = lerp(g.from, g.to, g.share(now));
                    from.loc.x += shift(*d) - shift(desktop);
                    Glide { from, to, start: now, duration: GLIDE }
                }
                _ => Glide::at_rest(to, now),
            };
            changed |= glide.start == now;
            places.insert(id, (desktop, glide));
        }
        self.places = places;
        changed
    }
}

/// Some window that had a place has none any more.
fn places_left(places: &HashMap<WindowId, (i32, Glide<RectF>)>, rest: &[(WindowId, i32, RectF)]) -> bool {
    places.keys().any(|id| !rest.iter().any(|(r, _, _)| r == id))
}

/// Where the shell shows each desktop's miniature, in its own layer surface, logical px.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Strip {
    /// The layer surface the rectangles are in (`nidara-bar`).
    pub namespace: String,
    /// The strip open: the desktops are laid out under it.
    pub panel: RectF,
    /// What the shell keeps under the reduced desktop for itself.
    pub under: f64,
    pub corner: f64,
    /// By desktop, where its miniature comes from — its dot — and where it goes.
    pub slots: Vec<(i32, RectF, RectF)>,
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

/// A desktop drawn.
#[derive(Debug, Clone)]
pub struct Card {
    pub desktop: i32,
    /// Where it is now (the whole output at 0).
    pub rect: RectF,
    /// Each window drawn and where, stacking order bottom first, dialogs after their window.
    pub windows: Vec<(WindowId, Placement)>,
}

/// How far a dock at `geo` on an output `size` large goes to be past the edge it is anchored to.
pub fn past_its_edge(anchor: Anchor, geo: RectF, size: Size<f64, Logical>) -> Point<f64, Logical> {
    match edge(anchor) {
        Anchor::BOTTOM => (0.0, size.h - geo.loc.y).into(),
        Anchor::LEFT => (-(geo.loc.x + geo.size.w), 0.0).into(),
        Anchor::RIGHT => (size.w - geo.loc.x, 0.0).into(),
        Anchor::TOP => (0.0, -(geo.loc.y + geo.size.h)).into(),
        _ => Point::default(),
    }
}

/// The one edge of the output a dock lies along: the anchored one whose opposite is not.
fn edge(anchor: Anchor) -> Anchor {
    [(Anchor::BOTTOM, Anchor::TOP), (Anchor::LEFT, Anchor::RIGHT), (Anchor::RIGHT, Anchor::LEFT), (Anchor::TOP, Anchor::BOTTOM)]
        .into_iter()
        .find(|(own, across)| anchor.contains(*own) && !anchor.contains(*across))
        .map_or(Anchor::empty(), |(own, _)| own)
}

/// `zone` as far as the output `og`'s edge where the dock is.
fn without_dock(mut zone: RectF, og: RectF, anchor: Anchor) -> RectF {
    match edge(anchor) {
        Anchor::BOTTOM => zone.size.h = og.loc.y + og.size.h - zone.loc.y,
        Anchor::RIGHT => zone.size.w = og.loc.x + og.size.w - zone.loc.x,
        Anchor::LEFT => {
            zone.size.w += zone.loc.x - og.loc.x;
            zone.loc.x = og.loc.x;
        }
        _ => {}
    }
    zone
}

/// What one frame of the overview on an output shows.
#[derive(Debug, Clone)]
pub struct Frame {
    /// How far it is open, eased.
    pub progress: f64,
    /// How far the strip has grown out of the bar's capsule, eased.
    pub grown: f64,
    /// The desktops on the screen, the current one first.
    pub cards: Vec<Card>,
    /// The window being carried, and its dialogs, over everything.
    pub carried: Vec<(WindowId, Placement)>,
    /// Each desktop's miniature where it is now, and its corner.
    pub strip: Vec<(i32, RectF)>,
    pub corner: f64,
    /// Where each window of the current desktop lands, for the pointer: stacking order bottom
    /// first.
    pub targets: Vec<(WindowId, RectF)>,
    /// Where every desktop lands, and the miniatures: for the pointer.
    pub desktops: Vec<(i32, RectF)>,
    pub slots: Vec<(i32, RectF)>,
}

/// The desktops of `output` in a row: the numbered ones the bar shows and any higher one there
/// is, none that another output holds. A named one shown here is its last.
pub fn desktops(wm: &Wm, output: &str) -> Vec<i32> {
    let mut row: Vec<i32> = (1..=DESKTOPS).chain(wm.workspaces.keys().copied().filter(|w| *w > DESKTOPS)).collect();
    row.retain(|w| wm.workspaces.get(w).is_none_or(|w| w.output == output));
    if let Some(ws) = wm.active.get(output).filter(|w| !row.contains(w)) {
        row.push(*ws);
    }
    row
}

/// The windows the overview shows of `desktop`, in stacking order, minimized ones included,
/// dialogs left to their window.
fn items(wm: &Wm, desktop: i32) -> Vec<Item> {
    wm.windows
        .iter()
        .filter(|m| m.workspace == desktop && m.mapped && wm.parent_of(&m.window).is_none())
        .map(|m| Item { id: m.id, frame: m.frame().to_f64(), minimized: m.minimized.is_some() })
        .collect()
}

/// `output`, what its desktops are laid out in, and where a layer surface of the shell's is.
struct Ground {
    output: RectF,
    zone: RectF,
    strip: Option<Point<f64, Logical>>,
    dock: Option<Point<f64, Logical>>,
}

/// It locks `output`'s layer map: never call it while holding that map.
fn ground(wm: &Wm, space: &Space<Window>, output: &Output) -> Option<Ground> {
    let og = space.output_geometry(output)?.to_f64();
    let map = layer_map_for_output(output);
    let at = |namespace: &str| {
        let layer = map.layers().find(|l| l.namespace() == namespace)?;
        Some(og.loc + crate::shell::layer::layer_geometry(&map, layer)?.loc.to_f64())
    };
    let zone = map.non_exclusive_zone().to_f64();
    let mut zone = RectF::new(og.loc + zone.loc, zone.size);
    // The dock is gone meanwhile: the room it keeps is the desktops'.
    let dock = wm.minimize_targets.get(&output.name()).and_then(|t| map.layers().find(|l| l.namespace() == t.namespace));
    if let Some(l) = dock {
        zone = without_dock(zone, og, l.cached_state().anchor);
    }
    let strip = wm.overview_strips.get(&output.name()).and_then(|s| Some((s, at(&s.namespace)?)));
    if let Some((s, at)) = strip {
        let bottom = zone.loc.y + zone.size.h;
        zone.loc.y = zone.loc.y.max(at.y + s.panel.loc.y + s.panel.size.h).min(bottom - 1.0);
        zone.size.h = (bottom - zone.loc.y - s.under.max(0.0)).max(1.0);
    }
    let dock = wm.minimize_targets.get(&output.name()).and_then(|t| at(&t.namespace));
    Some(Ground { output: og, zone, strip: strip.map(|(_, at)| at), dock })
}

/// The overview of `output` as it shows at `now`, or `None` when it is not open there.
/// It locks `output`'s layer map: never call it while holding that map.
pub fn frame(wm: &Wm, space: &Space<Window>, output: &Output, now: Instant) -> Option<Frame> {
    let ov = wm.overview.as_ref().filter(|o| o.output == output.name())?;
    let g = ground(wm, space, output)?;
    let row = desktops(wm, &ov.output);
    let current = row.iter().position(|w| wm.active.get(&ov.output) == Some(w))?;
    let seen = ov.position(current, now);
    let e = ov.progress(now);
    let og = g.output;
    let gap = og.size.w * DESKTOP_GAP;
    let moved = |r: RectF, dx: f64| RectF::new((r.loc.x + dx, r.loc.y).into(), r.size);
    let mut f = Frame {
        progress: e,
        grown: ov.grown(now),
        cards: Vec::new(),
        carried: Vec::new(),
        strip: Vec::new(),
        corner: 0.0,
        targets: Vec::new(),
        desktops: Vec::new(),
        slots: Vec::new(),
    };
    let strip = wm.overview_strips.get(&ov.output).zip(g.strip);
    if let Some((s, at)) = strip {
        let on = |r: RectF| RectF::new(r.loc + at, r.size);
        f.corner = s.corner;
        f.slots = s.slots.iter().filter(|(d, _, _)| row.contains(d)).map(|(d, _, to)| (*d, on(*to))).collect();
        f.strip = s.slots.iter().filter(|(d, _, _)| row.contains(d)).map(|(d, from, to)| (*d, lerp(on(*from), on(*to), f.grown))).collect();
    }
    let carried = ov.carried();
    for (n, desktop) in row.iter().enumerate() {
        let items = items(wm, *desktop);
        let plan = layout(og, g.zone, &items);
        let step = plan.card.size.w + gap;
        f.desktops.push((*desktop, moved(plan.card, (n as f64 - current as f64) * step)));
        if n == current {
            f.targets = plan.targets.clone();
        }
        // From the whole screen, its neighbours past its sides, to its card in the row.
        let (far, near) = ((n as f64 - seen) * (og.size.w + gap), (n as f64 - seen) * step);
        let rect = lerp(moved(og, far), moved(plan.card, near), e);
        let on_screen = rect.overlaps(og);
        let mut windows = Vec::new();
        for ((id, to), item) in plan.targets.iter().zip(&items) {
            let held = carried.filter(|p| p.window == Some(*id));
            if held.is_none() && !on_screen {
                continue;
            }
            let k = match held {
                Some(p) => p.scale.from + (p.scale.to - p.scale.from) * p.scale.share(now),
                None => 0.0,
            };
            let at = match held {
                Some(p) => {
                    let size = item.frame.size.upscale(k);
                    RectF::new((p.at.x - size.w * p.hold.0, p.at.y - size.h * p.hold.1).into(), size)
                }
                None => {
                    let to = ov.places.get(id).filter(|(d, _)| d == desktop).map_or(*to, |(_, g)| lerp(g.from, g.to, g.share(now)));
                    // A minimized window comes out of its place in the dock, or grows out of
                    // its middle; the others come from where they are.
                    let from = match item.minimized {
                        true => wm
                            .minimize_targets
                            .get(&ov.output)
                            .and_then(|t| t.rects.get(id))
                            .zip(g.dock)
                            .map(|(r, at)| fitted(item.frame, RectF::new(r.loc + at, r.size)))
                            .unwrap_or_else(|| RectF::new((to.loc.x + to.size.w / 2.0, to.loc.y + to.size.h / 2.0).into(), (0.0, 0.0).into())),
                        false => item.frame,
                    };
                    lerp(moved(from, far), moved(to, near), e)
                }
            };
            let out = if held.is_some() { &mut f.carried } else { &mut windows };
            let k = at.size.w / item.frame.size.w.max(1.0);
            out.push((*id, Placement { origin: at.loc, scale: k }));
            // Its dialogs, with it, where they are on it.
            for d in wm.windows.iter().filter(|d| d.id != *id && d.workspace == *desktop && d.mapped && wm.within(d, *id)) {
                let off = d.frame().loc.to_f64() - item.frame.loc;
                out.push((d.id, Placement { origin: at.loc + off.upscale(k), scale: k }));
            }
        }
        if on_screen {
            f.cards.push(Card { desktop: *desktop, rect, windows });
        }
    }
    f.cards.sort_by_key(|c| c.desktop != row[current]);
    Some(f)
}

/// The window whose card is under `pos` on the overview `frame`, the one in front first.
pub fn window_at(frame: &Frame, pos: Point<f64, Logical>) -> Option<WindowId> {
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

/// What a key does with the overview open.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Key {
    Close,
    Choose,
    Move(i32, i32),
    /// To a desktop by its number, closing.
    Desktop(i32),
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
            n @ k::KEY_1..=k::KEY_9 => Key::Desktop((n - k::KEY_0) as i32),
            n @ k::KEY_KP_1..=k::KEY_KP_9 => Key::Desktop((n - k::KEY_KP_0) as i32),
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
        let is_open = self.overview_open();
        let open = open.unwrap_or(!is_open);
        if open == is_open {
            return Ok(());
        }
        if open {
            if self.lock.is_locked() {
                return Err("the session is locked".into());
            }
            let output = self.focused_output().ok_or("no output")?.name();
            let selected = self.overview_focus(&output);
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
            o.press = None;
            o.retarget(0.0, now, animate);
        }
        self.queue_redraw(None);
        Ok(())
    }

    /// The focused window, when the overview of `output` shows it on the current desktop.
    fn overview_focus(&self, output: &str) -> Option<WindowId> {
        let ws = self.wm.active.get(output).copied()?;
        self.wm.focused.filter(|f| self.wm.get(*f).is_some_and(|m| m.workspace == ws && self.wm.parent_of(&m.window).is_none()))
    }

    /// The places the shell gives the desktops' miniatures (`overview_strip` over IPC).
    pub fn set_overview_strip(&mut self, output: String, strip: Strip) {
        if self.wm.overview_strips.get(&output) == Some(&strip) {
            return;
        }
        self.wm.overview_strips.insert(output, strip);
        if self.wm.overview.is_some() {
            self.queue_redraw(None);
        }
    }

    /// The overview's desktop changes from `from` to `to` (`start_slide`): it goes along the
    /// row. False when no overview shows there.
    pub fn overview_goes(&mut self, output: &str, from: i32, to: i32) -> bool {
        let row = desktops(&self.wm, output);
        let animate = self.config.animations.enabled;
        let Some(o) = self.wm.overview.as_mut().filter(|o| o.output == output) else { return false };
        let at = |ws: i32| row.iter().position(|w| *w == ws);
        if let (Some(from), Some(to)) = (at(from), at(to)) {
            o.go(from, to, Instant::now(), animate);
        }
        true
    }

    /// `output` shows another desktop: the window that has the focus there is the chosen one.
    pub fn overview_arrived(&mut self, output: &str) {
        let selected = self.overview_focus(output);
        if let Some(o) = self.wm.overview.as_mut().filter(|o| o.output == output) {
            o.selected = selected;
        }
    }

    /// The overview's own frame at its end, for the pointer and the keys.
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
    pub fn overview_under(&self, pos: Point<f64, Logical>) -> bool {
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
            // It comes from its place in the overview, not from the dock.
            self.wm.animations.retain(|a| a.id != id);
        }
        let _ = self.set_overview(Some(false));
    }

    /// A press at `pos` with the overview open, not on the bar or the dock.
    pub fn overview_press(&mut self, pos: Point<f64, Logical>) {
        let Some(f) = self.overview_settled() else { return };
        let window = window_at(&f, pos);
        let hold = f.targets.iter().find(|(id, _)| Some(*id) == window).map_or((0.0, 0.0), |(_, r)| {
            ((pos.x - r.loc.x) / r.size.w.max(1.0), (pos.y - r.loc.y) / r.size.h.max(1.0))
        });
        let scale = f.cards.first().and_then(|c| c.windows.iter().find(|(id, _)| Some(*id) == window)).map_or(1.0, |(_, p)| p.scale);
        if let Some(o) = self.wm.overview.as_mut() {
            let scale = Glide::at_rest(scale, Instant::now());
            o.press = Some(Press { window, from: pos, at: pos, carrying: false, hold, scale, edge: None });
        }
    }

    /// The button let go: what was pressed is chosen, or what was carried is dropped.
    pub fn overview_release(&mut self) {
        let Some(f) = self.overview_settled() else { return };
        let Some(p) = self.wm.overview.as_mut().and_then(|o| o.press.take()) else { return };
        let under = |all: &[(i32, RectF)]| all.iter().find(|(_, r)| r.contains(p.at)).map(|(d, _)| *d);
        let here = self.wm.overview.as_ref().and_then(|o| self.wm.active.get(&o.output).copied());
        self.queue_redraw(None);
        match p.window.filter(|id| self.wm.get(*id).is_some()) {
            Some(id) if p.carrying => {
                if let Some(o) = self.wm.overview.as_mut()
                    && let Some((_, at)) = f.carried.first()
                    && let Some(size) = self.wm.windows.iter().find(|m| m.id == id).map(|m| m.frame().size.to_f64())
                    && let Some(desktop) = here
                {
                    // It glides to its place from where it was let go.
                    let from = Glide::at_rest(RectF::new(at.origin, size.upscale(at.scale)), Instant::now());
                    o.places.insert(id, (desktop, from));
                }
                if let Some(to) = under(&f.slots).or_else(|| under(&f.desktops)).or(here) {
                    self.move_to_workspace(id, to, false);
                }
            }
            Some(id) => self.overview_choose(Some(id)),
            None => match under(&f.desktops).filter(|d| Some(*d) != here) {
                Some(d) => self.show_workspace(d, false),
                None => self.overview_choose(None),
            },
        }
    }

    /// The pointer at `pos` carries the window pressed, or selects the one under it.
    pub fn overview_hover(&mut self, pos: Point<f64, Logical>) {
        if self.menu_holds_input() || self.wm.overview.as_ref().is_none_or(|o| o.pointer == Some(pos)) {
            return;
        }
        // Over the shell (its strip, the app grid coming), no window under it answers.
        let carrying = self.wm.overview.as_ref().is_some_and(|o| o.press.is_some());
        if !carrying && self.layer_under(&[Layer::Overlay, Layer::Top], pos).is_some() {
            return;
        }
        let Some(f) = self.overview_settled() else { return };
        let output = self.wm.overview.as_ref().and_then(|o| self.output_named(&o.output)).and_then(|o| self.space.output_geometry(&o));
        let now = Instant::now();
        let animate = self.config.animations.enabled;
        let natural = |id| self.wm.get(id).map_or(1.0, |m| m.frame().size.w as f64);
        let width = self.wm.overview.as_ref().and_then(|o| o.press.as_ref()?.window).map_or(1.0, natural);
        let Some(o) = self.wm.overview.as_mut() else { return };
        o.pointer = Some(pos);
        if let Some(p) = o.press.as_mut() {
            p.at = pos;
            let far = (pos.x - p.from.x).hypot(pos.y - p.from.y) >= DRAG_START;
            if p.window.is_none() || !(p.carrying || far) {
                return;
            }
            p.carrying = true;
            // As large as its card shows it, a little less; over the strip, a miniature.
            let k = match f.slots.first().zip(output) {
                Some(((_, slot), og)) if f.slots.iter().any(|(_, s)| pos.y < s.loc.y + s.size.h) => slot.size.w / og.size.w as f64,
                _ => f.desktops[0].1.size.w / output.map_or(width, |o| o.size.w as f64) * CARRIED,
            };
            if p.scale.to != k {
                let from = p.scale.from + (p.scale.to - p.scale.from) * p.scale.share(now);
                p.scale = Glide { from, to: k, start: now, duration: if animate { GLIDE } else { Duration::ZERO } };
            }
            let side = output.map(|o| o.to_f64()).and_then(|o| match pos.x - o.loc.x {
                x if x < EDGE => Some(-1),
                x if x > o.size.w - EDGE => Some(1),
                _ => None,
            });
            if p.edge.map(|(s, _)| s) != side {
                p.edge = side.map(|s| (s, now));
            }
            self.queue_redraw(None);
            return;
        }
        let Some(id) = window_at(&f, pos) else { return };
        if o.selected != Some(id) {
            o.selected = Some(id);
            self.queue_redraw(None);
        }
    }

    /// To the desktop `step` places along the row, if there is one.
    fn overview_step(&mut self, step: i32) {
        let Some(output) = self.wm.overview.as_ref().map(|o| o.output.clone()) else { return };
        let row = desktops(&self.wm, &output);
        let Some(at) = row.iter().position(|w| self.wm.active.get(&output) == Some(w)) else { return };
        if let Some(to) = at.checked_add_signed(step as isize).and_then(|n| row.get(n)) {
            self.show_workspace(*to, false);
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
            Key::Desktop(n) => {
                let row = self.wm.overview.as_ref().map(|o| desktops(&self.wm, &o.output)).unwrap_or_default();
                if row.contains(&n) {
                    self.show_workspace(n, false);
                    let _ = self.set_overview(Some(false));
                }
            }
            Key::Move(dx, dy) => {
                let Some(f) = self.overview_settled() else { return };
                let from = self.wm.overview.as_ref().and_then(|o| o.selected);
                match neighbour(&f.targets, from, dx, dy) {
                    Some(next) => {
                        if let Some(o) = self.wm.overview.as_mut() {
                            o.selected = Some(next);
                        }
                        self.queue_redraw(None);
                    }
                    None => self.overview_step(dx),
                }
            }
            Key::Nothing => {}
        }
    }

    /// Brings the overview up to now: the windows' places, a window held at the screen's side,
    /// one that has finished closing. `true` while another frame is wanted: as long as it
    /// moves, and one more, since the frame of the last step is short of the end.
    pub fn step_overview(&mut self) -> bool {
        let now = Instant::now();
        let Some(ov) = self.wm.overview.as_ref() else { return false };
        let ground = self.output_named(&ov.output).and_then(|o| ground(&self.wm, &self.space, &o));
        if ground.is_none() || ov.gone(now) {
            self.wm.overview = None;
            return true;
        }
        // A window held at the side long enough: the next desktop comes, and it is held again.
        if let Some((side, since)) = ov.carried().and_then(|p| p.edge)
            && now.saturating_duration_since(since) >= EDGE_HOLD
        {
            if let Some(p) = self.wm.overview.as_mut().and_then(|o| o.press.as_mut()) {
                p.edge = Some((side, now));
            }
            self.overview_step(side);
        }
        self.arrange_overview();
        let Some(ov) = self.wm.overview.as_mut() else { return false };
        if ov.pan.is_some_and(|p| !p.moving(now)) {
            ov.pan = None;
        }
        let moving = ov.moving(now);
        std::mem::replace(&mut ov.owed, moving) || moving
    }

    /// The windows' places in the overview, as the desktops are now: each round of the event
    /// loop, so what changed glides from the next frame on.
    pub fn arrange_overview(&mut self) {
        let now = Instant::now();
        let animate = self.config.animations.enabled;
        let Some(ov) = self.wm.overview.as_ref() else { return };
        let Some(g) = self.output_named(&ov.output).and_then(|o| ground(&self.wm, &self.space, &o)) else { return };
        let row = desktops(&self.wm, &ov.output);
        let mut rest = Vec::new();
        let mut step = 0.0;
        for desktop in &row {
            let plan = layout(g.output, g.zone, &items(&self.wm, *desktop));
            step = plan.card.size.w + g.output.size.w * DESKTOP_GAP;
            for (id, to) in plan.targets {
                let to = if ov.selected == Some(id) && ov.open() { grown(to, SELECTED_GROWTH) } else { to };
                rest.push((id, *desktop, to));
            }
        }
        let shift = |d: i32| row.iter().position(|w| *w == d).map_or(0.0, |n| n as f64 * step);
        let ov = self.wm.overview.as_mut().unwrap();
        if ov.place(rest, shift, now, animate) {
            self.queue_redraw(None);
        }
    }

    /// The overview as the shell is told of it (`Event::Overview`).
    pub fn overview_told(&self) -> Option<nidara_hyalo_ipc::Overview> {
        let ov = self.wm.overview.as_ref().filter(|o| o.open())?;
        let output = self.output_named(&ov.output)?;
        let origin = self.space.output_geometry(&output)?.loc.to_f64();
        let f = frame(&self.wm, &self.space, &output, Instant::now())?;
        let carried = ov.carried();
        let over = carried.and_then(|p| f.slots.iter().chain(&f.desktops).find(|(_, r)| r.contains(p.at)).map(|(d, _)| *d));
        let here = self.wm.active.get(&ov.output).copied().unwrap_or_default();
        let told = |r: RectF| [r.loc.x - origin.x, r.loc.y - origin.y, r.size.w, r.size.h];
        let card = f.desktops.iter().find(|(d, _)| *d == here).map_or([0.0; 4], |(_, r)| told(*r));
        let windows = f
            .targets
            .iter()
            .filter(|(id, _)| carried.is_none_or(|p| p.window != Some(*id)))
            .map(|(id, r)| nidara_hyalo_ipc::OverviewWindow { id: *id, at: told(*r) })
            .collect();
        Some(nidara_hyalo_ipc::Overview {
            output: ov.output.clone(),
            desktops: desktops(&self.wm, &ov.output)
                .into_iter()
                .map(|id| nidara_hyalo_ipc::OverviewDesktop { id, mode: self.workspace_mode(id) })
                .collect(),
            desktop: here,
            card,
            windows,
            selected: ov.selected,
            over,
            settled: ov.still(Instant::now()),
        })
    }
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
    fn the_dock_goes_past_its_own_edge_and_leaves_its_room() {
        let og = r(0.0, 0.0, 1000.0, 600.0);
        let dock = r(300.0, 500.0, 400.0, 100.0);
        let wide = Anchor::BOTTOM | Anchor::LEFT | Anchor::RIGHT;
        assert_eq!(past_its_edge(Anchor::BOTTOM, dock, og.size), (0.0, 100.0).into());
        assert_eq!(past_its_edge(wide, dock, og.size), (0.0, 100.0).into());
        assert_eq!(past_its_edge(Anchor::LEFT, r(0.0, 100.0, 80.0, 400.0), og.size), (-80.0, 0.0).into());
        assert_eq!(past_its_edge(Anchor::RIGHT, r(920.0, 100.0, 80.0, 400.0), og.size), (80.0, 0.0).into());
        assert_eq!(without_dock(r(0.0, 40.0, 1000.0, 460.0), og, wide), r(0.0, 40.0, 1000.0, 560.0));
        assert_eq!(without_dock(r(80.0, 40.0, 920.0, 560.0), og, Anchor::LEFT), r(0.0, 40.0, 1000.0, 560.0));
    }

    #[test]
    fn closing_half_way_goes_back_from_where_it_is() {
        let t0 = Instant::now();
        let mut o = Overview::opening("A".into(), None, t0, true);
        let half = t0 + DURATION / 2;
        let at = o.linear(half);
        o.retarget(0.0, half, true);
        assert!((o.linear(half) - at).abs() < 1e-9);
        // The strip closes by its opening backwards: the shell's glass counts on it.
        let quarter = o.grown(half + DURATION / 4);
        assert!((quarter - Overview::opening("A".into(), None, t0, true).grown(t0 + DURATION / 4)).abs() < 1e-9);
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

    #[test]
    fn a_number_goes_to_its_desktop_and_a_letter_nowhere() {
        use smithay::input::keyboard::{Keysym, keysyms as k};
        let of = |sym| Key::of(Keysym::new(sym));
        assert_eq!((of(k::KEY_3), of(k::KEY_KP_3)), (Key::Desktop(3), Key::Desktop(3)));
        assert_eq!((of(k::KEY_0), of(k::KEY_a)), (Key::Nothing, Key::Nothing));
    }

    #[test]
    fn the_row_turns_back_from_where_it_is_and_a_glide_does_not_unsettle_it() {
        let t0 = Instant::now();
        let mut o = Overview::opening("A".into(), None, t0, false);
        assert!(o.still(t0));
        o.go(0, 1, t0, true);
        let half = t0 + DURATION / 2;
        let at = o.position(1, half);
        assert!(at > 0.0 && at < 1.0 && !o.still(half));
        o.go(1, 0, half, true);
        assert!((o.position(0, half) - at).abs() < 1e-9);
        let end = half + DURATION;
        assert_eq!((o.position(0, end), o.still(end)), (0.0, true));
        // A window on its way to a new place: the row is at rest, and one more frame is owed.
        let on = |x: f64| vec![(1, 1, r(x, 0.0, 10.0, 10.0))];
        o.place(on(0.0), |_| 0.0, end, true);
        o.place(on(100.0), |_| 0.0, end, true);
        assert!(o.moving(end) && o.still(end));
        assert!(!o.moving(end + GLIDE));
    }
}
