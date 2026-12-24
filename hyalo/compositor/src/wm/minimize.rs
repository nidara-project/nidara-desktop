//! Minimizing (#724):
//!
//! - **Where it goes.** Nowhere: a minimized window stays on its workspace, hidden — a state of
//!   the window that the workspaces skip (`Wm::is_hidden`), not a special workspace (the Hyprland workaround, which would have to remember where the window
//!   came from). It is out of the `Space`, so it gets no frames, no input and no outputs, like a
//!   window on a hidden workspace. On a tiling workspace it leaves the layout and the others take
//!   its room; it comes back into the layout when it is restored. Its dialogs go with it.
//! - **How it comes back.** Every route to a window's focus comes through `focus_window`, and a
//!   hidden window is restored there: the dock's icon and its thumbnail of the window (the
//!   shell), `focus-window` over IPC, an app asking to be activated (xdg-activation).
//!   `unminimize` does the same without asking for the focus.
//! - **The animation.** The window shrinks into its place in the dock — the thumbnail the dock
//!   gives each minimized window — and grows back out of it. The dock says where those places are
//!   (`minimize_targets` over IPC, rectangles in the dock's own surface): Hyalo cannot know a
//!   layout of the shell's. A new thumbnail is laid out only after the dock hears of the
//!   minimized window, so a window waits for its place, drawn where it was, at most `WAIT`; with
//!   no place by then (no dock) it goes at once. A place that moves while the window is on its
//!   way (the dock's magnification) takes the window with it, and the window is listed again
//!   when it has gone in: the dock draws its picture in the slot only then. `[animations] enabled = false` (reduce motion):
//!   always at once.
//! - **What asks for it.** The minimize button of Hyalo's controls, an app's own button
//!   (`xdg_toplevel.set_minimized`), `minimize` over IPC. Never a dialog by itself: it goes
//!   with the window it belongs to (window_controls.rs shows it no minimize button).

use std::{
    collections::HashMap,
    time::{Duration, Instant},
};

use smithay::{
    desktop::layer_map_for_output,
    utils::{Logical, Point, Rectangle},
};

use super::{Managed, WindowId};
use crate::state::Hyalo;

/// How long a minimized window waits for the dock to say where its thumbnail is before it goes
/// without an animation: the dock hears of the window through the IPC's event stream, lays out
/// a new item and answers — measured nested (`hyalo-minimize-check.sh` prints it).
pub const WAIT: Duration = Duration::from_millis(250);

/// A window that has landed stays drawn on its place until the dock, which hears that it has,
/// says it shows the same picture there itself (`minimize_targets`' `pictured`): without it the
/// place was empty in between. This long at most, for a dock that never answers.
pub const HOLD: Duration = Duration::from_secs(2);

/// The places a dock gave its minimized windows: rectangles in the dock's own layer surface,
/// logical px, by window. Kept per output (one dock each).
#[derive(Debug, Clone, Default)]
pub struct Targets {
    /// The layer surface the rectangles are in (`nidara-dock`).
    pub namespace: String,
    pub rects: HashMap<WindowId, Rectangle<f64, Logical>>,
}

/// A window shrinking into the dock (`out`) or growing back out of it.
#[derive(Debug, Clone)]
pub struct Anim {
    pub id: WindowId,
    pub out: bool,
    /// When it was minimized or restored.
    pub asked: Instant,
    /// Once its place in the dock is known: when it started moving, and that place (global
    /// logical px).
    pub start: Option<Instant>,
    pub to: Option<Rectangle<f64, Logical>>,
    pub duration: Duration,
    /// The shell was told it has landed.
    pub told: bool,
    /// Landed, and the dock shows it now.
    pub taken: bool,
}

/// Where a window's whole box is drawn at a moment of its animation: its top-left corner,
/// global logical px, and how much it is scaled. Everything of the window is drawn from these
/// (render/mod.rs), so its corners, its line and its shadow shrink with it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Placement {
    pub origin: Point<f64, Logical>,
    pub scale: f64,
}

/// What an animation shows now.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Shown {
    /// The window, scaled and moved.
    At(Placement),
    /// Nothing: it has gone into the dock, or it never had a place to go.
    Gone,
    /// The window as it is: restored (the animation is over).
    Whole,
}

/// The Hyprland session's `default` curve, `bezier(0, 0.75, 0.15, 1)` (Hyprland's own
/// `AnimationManager`): fast out, settling in. `x` in 0..1 → the progress, 0..1.
pub fn ease(x: f64) -> f64 {
    let (p1, p2) = super::motion::curve::DEFAULT;
    super::motion::bezier(p1, p2, x)
}

/// `frame` fitted inside `target`, its proportions kept, centred: where the window lands.
pub fn fitted(frame: Rectangle<f64, Logical>, target: Rectangle<f64, Logical>) -> Rectangle<f64, Logical> {
    let k = (target.size.w / frame.size.w.max(1.0)).min(target.size.h / frame.size.h.max(1.0));
    let (w, h) = (frame.size.w * k, frame.size.h * k);
    Rectangle::new(
        (target.loc.x + (target.size.w - w) / 2.0, target.loc.y + (target.size.h - h) / 2.0).into(),
        (w, h).into(),
    )
}

/// The window's whole box `frame` moved toward `to` by `e` (0 = where it is, 1 = landed).
pub fn between(frame: Rectangle<f64, Logical>, to: Rectangle<f64, Logical>, e: f64) -> Placement {
    let land = fitted(frame, to);
    let k = land.size.w / frame.size.w.max(1.0);
    Placement {
        origin: (frame.loc.x + (land.loc.x - frame.loc.x) * e, frame.loc.y + (land.loc.y - frame.loc.y) * e).into(),
        scale: 1.0 + (k - 1.0) * e,
    }
}

impl Anim {
    /// What it shows at `now`, for a window whose whole box is `frame`.
    pub fn shown(&self, frame: Rectangle<f64, Logical>, now: Instant) -> Shown {
        let (Some(start), Some(to)) = (self.start, self.to) else {
            // Waiting for its place: still where it was, for at most `WAIT`.
            return if self.out && now.duration_since(self.asked) < WAIT {
                Shown::At(Placement { origin: frame.loc, scale: 1.0 })
            } else if self.out {
                Shown::Gone
            } else {
                Shown::Whole
            };
        };
        let x = now.duration_since(start).as_secs_f64() / self.duration.as_secs_f64().max(1e-3);
        if x >= 1.0 && (!self.out || self.done(now)) {
            return if self.out { Shown::Gone } else { Shown::Whole };
        }
        let e = ease(x.min(1.0));
        Shown::At(between(frame, to, if self.out { e } else { 1.0 - e }))
    }

    /// It has reached its place in the dock.
    pub fn landed(&self, now: Instant) -> bool {
        self.out && self.start.is_some_and(|s| now.duration_since(s) >= self.duration)
    }

    /// The scale it has in the dock.
    pub fn landing_scale(&self, frame: Rectangle<f64, Logical>) -> f64 {
        self.to.map_or(0.0, |to| fitted(frame, to).size.w / frame.size.w.max(1.0))
    }

    /// Over: nothing more to draw.
    pub fn done(&self, now: Instant) -> bool {
        match self.start {
            Some(start) => now.duration_since(start) >= self.duration + if self.out && !self.taken { HOLD } else { Duration::ZERO },
            None => !self.out || now.duration_since(self.asked) >= WAIT,
        }
    }
}

impl super::Wm {
    /// Not shown because it, or the window it is a dialog of, is minimized.
    pub fn is_hidden(&self, m: &Managed) -> bool {
        self.minimized_root(m).is_some()
    }

    /// Whether `m` is window `root` or a dialog of it, however deep.
    pub fn within(&self, m: &Managed, root: WindowId) -> bool {
        let mut cur = m;
        // Bounded: a client could make a cycle of parents.
        for _ in 0..8 {
            if cur.id == root {
                return true;
            }
            let Some(parent) = self.parent_of(&cur.window).and_then(|p| self.by_surface(&p)) else {
                return false;
            };
            cur = parent;
        }
        false
    }

    /// The minimized window that hides `m`: itself, or a window it is a dialog of.
    pub fn minimized_root(&self, m: &Managed) -> Option<WindowId> {
        let mut cur = m;
        // Bounded: a client could make a cycle of parents.
        for _ in 0..8 {
            if cur.minimized.is_some() {
                return Some(cur.id);
            }
            cur = self.parent_of(&cur.window).and_then(|p| self.by_surface(&p))?;
        }
        None
    }

    /// The animation of window `id`, if it has one.
    pub fn anim(&self, id: WindowId) -> Option<&Anim> {
        self.animations.iter().find(|a| a.id == id)
    }

    /// Where a window on its way is drawn, for the shell: not once it has landed, when the
    /// dock's own picture takes over.
    pub fn drawn(&self, m: &Managed, now: Instant) -> Option<Placement> {
        let root = self.animations.iter().find(|a| self.within(m, a.id))?;
        if root.landed(now) { None } else { self.placement(m, now) }
    }

    /// Where `m`'s whole box is drawn at `now`, scaled, while it — or the window it is a
    /// dialog of, which carries it along — goes into the dock or comes back; `None` = as it is.
    pub fn placement(&self, m: &Managed, now: Instant) -> Option<Placement> {
        let mut cur = m;
        // Bounded: a client could make a cycle of parents.
        for _ in 0..8 {
            if let Some(a) = self.anim(cur.id) {
                let frame = cur.frame().to_f64();
                let Shown::At(p) = a.shown(frame, now) else { return None };
                let own = m.frame().to_f64();
                return Some(Placement { origin: p.origin + (own.loc - frame.loc).upscale(p.scale), scale: p.scale });
            }
            cur = self.parent_of(&cur.window).and_then(|p| self.by_surface(&p))?;
        }
        None
    }
}

impl Hyalo {
    /// Minimizes window `id`: hidden on its workspace, out of its layout, its focus to the
    /// window focused before it. A dialog is never minimized by itself.
    pub fn minimize(&mut self, id: WindowId) -> Result<(), String> {
        let m = self.wm.get(id).ok_or_else(|| format!("no window {id}"))?;
        if m.minimized.is_some() {
            return Ok(());
        }
        if self.wm.parent_of(&m.window).is_some() {
            return Err("a dialog is minimized with the window it belongs to".into());
        }
        let ws = m.workspace;
        let window = m.window.clone();
        let output = self.wm.workspaces.get(&ws).and_then(|w| self.output_named(&w.output));
        let scale = output.map_or(1.0, |o| o.current_scale().fractional_scale());
        let kept = crate::backend::keep_window(self, &window, scale)
            .inspect_err(|err| tracing::debug!(%err, id, "no picture of a minimized window"))
            .ok();
        self.wm.minimize_counter += 1;
        let order = self.wm.minimize_counter;
        if let Some(w) = self.wm.workspaces.get_mut(&ws) {
            w.layout.remove(id);
        }
        let m = self.wm.get_mut(id).unwrap();
        m.minimized = Some(order);
        m.kept = kept;
        self.start_anim(id, true);
        self.wm.dirty_windows = true;
        self.wm.dirty_workspaces = true;
        // The focus goes back to the window focused before it — or before its dialog.
        let focused_hidden = self.wm.focused.and_then(|f| self.wm.get(f)).is_some_and(|f| self.wm.is_hidden(f));
        if focused_hidden {
            self.set_focused(None);
            let next = self.wm.last_focused_on(ws);
            self.focus_window(next);
        }
        self.arrange_workspace(ws);
        self.sync_space();
        Ok(())
    }

    /// Brings window `id` back where it was — into its layout on a tiling workspace — without
    /// asking for the focus (`focus_window` restores and focuses). A window hidden because the
    /// window it is a dialog of is minimized brings that one back.
    pub fn unminimize(&mut self, id: WindowId) {
        let Some(root) = self.wm.get(id).and_then(|m| self.wm.minimized_root(m)) else { return };
        let Some(m) = self.wm.get(root) else { return };
        let (ws, floating, full) = (m.workspace, m.floating, m.fullscreen);
        self.wm.get_mut(root).unwrap().minimized = None;
        if !floating && full == super::Fullscreen::None
            && let Some(output) = self.wm.workspaces.get(&ws).and_then(|w| self.output_named(&w.output))
        {
            let area = super::inset(self.work_area(&output), self.config.layout.gaps_out);
            let near = self.wm.last_focused_on(ws).filter(|n| *n != root);
            if let Some(w) = self.wm.workspaces.get_mut(&ws) {
                w.layout.insert(root, area, near, None);
            }
        }
        self.start_anim(root, false);
        self.wm.dirty_windows = true;
        self.wm.dirty_workspaces = true;
        self.arrange_workspace(ws);
        self.sync_space();
    }

    /// The window's place in a dock, global logical px: the dock on its own output first.
    pub fn minimize_target(&self, id: WindowId) -> Option<Rectangle<f64, Logical>> {
        let own = self.wm.get(id).and_then(|m| self.wm.workspaces.get(&m.workspace)).map(|w| w.output.clone());
        let mut outputs: Vec<&String> = self.wm.minimize_targets.keys().collect();
        outputs.sort_by_key(|o| Some(*o) != own.as_ref());
        outputs.into_iter().find_map(|name| {
            let t = &self.wm.minimize_targets[name];
            let r = *t.rects.get(&id)?;
            let output = self.output_named(name)?;
            let og = self.space.output_geometry(&output)?;
            let map = layer_map_for_output(&output);
            let layer = map.layers().find(|l| l.namespace() == t.namespace)?;
            let lg = crate::shell::layer::layer_geometry(&map, layer)?;
            Some(Rectangle::new((r.loc.x + (og.loc.x + lg.loc.x) as f64, r.loc.y + (og.loc.y + lg.loc.y) as f64).into(), r.size))
        })
    }

    /// Starts window `id`'s animation into the dock or out of it — at once when its place is
    /// known; a window going in waits for it (`WAIT`). None with reduce motion.
    fn start_anim(&mut self, id: WindowId, out: bool) {
        self.wm.animations.retain(|a| a.id != id);
        let cfg = &self.config.animations;
        if !cfg.enabled || cfg.minimize == 0 {
            self.settle_picture(id);
            return;
        }
        let to = self.minimize_target(id);
        // Coming back from nowhere it knows: no animation, the window is simply there.
        if !out && to.is_none() {
            self.settle_picture(id);
            return;
        }
        let now = Instant::now();
        self.wm.animations.push(Anim {
            id,
            out,
            asked: now,
            start: to.map(|_| now),
            to,
            told: false,
            taken: false,
            duration: Duration::from_millis(cfg.minimize as u64),
        });
        self.queue_redraw(None);
    }

    /// The places a dock gave its minimized windows (`minimize_targets` over IPC). A window
    /// waiting for its place starts moving now; one already on its way heads for its place
    /// where it is now: the dock sends them again as its magnification moves them, and a
    /// window minimized from the dock lands on the slot as drawn, not where it was.
    pub fn set_minimize_targets(&mut self, output: String, namespace: String, rects: HashMap<WindowId, Rectangle<f64, Logical>>) {
        self.wm.minimize_targets.insert(output, Targets { namespace, rects });
        let now = Instant::now();
        let going: Vec<WindowId> = self.wm.animations.iter().filter(|a| a.out && !a.done(now)).map(|a| a.id).collect();
        for id in going {
            let to = self.minimize_target(id);
            if let Some(a) = self.wm.animations.iter_mut().find(|a| a.id == id)
                && to.is_some()
            {
                a.to = to;
                a.start.get_or_insert(now);
            }
        }
        self.queue_redraw(None);
    }

    /// The dock has these windows' pictures on the screen: one that has landed is its to show.
    pub fn minimized_pictured(&mut self, ids: &[WindowId]) {
        let now = Instant::now();
        for a in self.wm.animations.iter_mut().filter(|a| a.landed(now) && ids.contains(&a.id)) {
            a.taken = true;
        }
    }

    /// Nothing moves window `id` now: minimized, its picture is only as big as the dock needs;
    /// back, it has none.
    fn settle_picture(&mut self, id: WindowId) {
        let Some(m) = self.wm.get_mut(id) else { return };
        match &mut m.kept {
            Some(kept) if m.minimized.is_some() => kept.rest(),
            kept => *kept = None,
        }
    }

    /// After a frame: the animations that are over go; any still moving wants the next frame,
    /// and so does one that ended in this step — the frame just drawn showed it short of its
    /// end (as step_motions, wm/motion.rs).
    pub fn step_animations(&mut self) -> bool {
        let now = Instant::now();
        let before = self.wm.animations.len();
        // A window that has gone into the dock is listed again (its `drawn` is gone): the
        // dock shows its picture in the slot only then, so one picture travels and stays.
        for a in self.wm.animations.iter_mut().filter(|a| !a.told && (a.landed(now) || a.out && a.done(now))) {
            a.told = true;
            self.wm.dirty_windows = true;
        }
        let over: Vec<WindowId> = self.wm.animations.iter().filter(|a| a.done(now)).map(|a| a.id).collect();
        self.wm.animations.retain(|a| !a.done(now));
        for id in over {
            self.settle_picture(id);
        }
        !self.wm.animations.is_empty() || self.wm.animations.len() < before
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn r(x: f64, y: f64, w: f64, h: f64) -> Rectangle<f64, Logical> {
        Rectangle::new((x, y).into(), (w, h).into())
    }

    #[test]
    fn the_curve_starts_fast_and_ends_where_it_should() {
        assert!(ease(0.0).abs() < 1e-6);
        assert!((ease(1.0) - 1.0).abs() < 1e-6);
        // Hyprland's `default`: three quarters of the way in the first fifth of the time.
        assert!(ease(0.2) > 0.75, "{}", ease(0.2));
        let mut last = 0.0;
        for i in 1..=100 {
            let e = ease(i as f64 / 100.0);
            assert!(e >= last - 1e-9, "not monotonic at {i}");
            last = e;
        }
    }

    #[test]
    fn a_window_lands_inside_its_place_with_its_proportions() {
        // A 1000×500 window into a 50×50 thumbnail: 50×25, centred in it.
        let to = r(2000.0, 1300.0, 50.0, 50.0);
        let land = fitted(r(100.0, 100.0, 1000.0, 500.0), to);
        assert_eq!(land, r(2000.0, 1312.5, 50.0, 25.0));
        let p = between(r(100.0, 100.0, 1000.0, 500.0), to, 1.0);
        assert_eq!(p.origin, Point::from((2000.0, 1312.5)));
        assert!((p.scale - 0.05).abs() < 1e-9);
        // Halfway in progress, halfway in place and in size.
        let p = between(r(100.0, 100.0, 1000.0, 500.0), to, 0.5);
        assert_eq!(p.origin, Point::from((1050.0, 706.25)));
        assert!((p.scale - 0.525).abs() < 1e-9);
    }

    #[test]
    fn going_in_waits_for_its_place_and_then_moves() {
        let frame = r(0.0, 0.0, 400.0, 300.0);
        let t0 = Instant::now();
        let mut a = Anim { id: 1, out: true, asked: t0, start: None, to: None, duration: Duration::from_millis(400), told: false, taken: false };
        // No place yet: where it was, until WAIT.
        assert_eq!(a.shown(frame, t0), Shown::At(Placement { origin: frame.loc, scale: 1.0 }));
        assert!(!a.done(t0));
        assert_eq!(a.shown(frame, t0 + WAIT), Shown::Gone);
        assert!(a.done(t0 + WAIT));
        // With one: moving, then gone at the end.
        a.start = Some(t0);
        a.to = Some(r(1000.0, 1000.0, 40.0, 40.0));
        let Shown::At(mid) = a.shown(frame, t0 + Duration::from_millis(100)) else { panic!("not moving") };
        assert!(mid.scale < 1.0 && mid.origin.x > 0.0);
        // Landed, it stays on its place until the dock has its own picture there.
        let landed = t0 + Duration::from_millis(400);
        assert!(a.landed(landed) && !a.done(landed));
        let Shown::At(there) = a.shown(frame, landed) else { panic!("gone before the dock drew it") };
        assert!((there.scale - 0.1).abs() < 1e-9);
        assert_eq!(a.shown(frame, landed + HOLD), Shown::Gone);
        let taken = Anim { taken: true, ..a };
        assert_eq!(taken.shown(frame, landed), Shown::Gone);
        // Coming back: from the place to the window, then whole.
        let back = Anim { out: false, ..a.clone() };
        let Shown::At(first) = back.shown(frame, t0) else { panic!("not moving") };
        assert!(first.scale < 0.2, "{}", first.scale);
        assert_eq!(back.shown(frame, t0 + Duration::from_millis(400)), Shown::Whole);
    }
}
