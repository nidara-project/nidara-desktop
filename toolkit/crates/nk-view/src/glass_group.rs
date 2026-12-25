// SPDX-License-Identifier: LGPL-3.0-or-later
//! The motion of a group of glass (`nk::GlassGroup`, VIEW.md): its panes are one silhouette to
//! the compositor, and when the group changes they become one shape, trade places and part.
//! A pane that is new comes out of the edge of the one nearest to it; one that left goes back
//! into it. This file only says where each pane is and how far the group is one shape; Hyalo
//! draws the join (`set_fusion`, `set_fusion_merge`).
use crate::layout::{Placed, Rect, What, intersect};
use crate::tokens::{Bezier, GlassGroupStyle};
use crate::view::{Corner, GlassKind, Key};
use std::collections::{HashMap, HashSet};
use std::time::Instant;

/// A pane of a group: where it is, and what it is made of.
#[derive(Clone, Copy, Debug)]
struct Member {
    rect: Rect,
    corner: Corner,
    kind: GlassKind,
}
/// A group as the last rebuild left it.
#[derive(Default)]
struct Rest {
    change: String,
    members: HashMap<Key, Member>,
    content: HashSet<Key>,
}
/// A pane that left, on its way into the one that stays.
#[derive(Clone, Copy, Debug)]
struct Leaving {
    pane: Member,
    to: Rect,
}
struct Live {
    /// Since when the panes travel, and from where.
    travel: Instant,
    from: HashMap<Key, Rect>,
    leaving: HashMap<Key, Leaving>,
    /// What was not there before: it comes into view.
    fresh: HashSet<Key>,
    /// Since when the group is becoming one shape and parting again. None: it only moves.
    pulse: Option<Instant>,
}
/// A pane that left, where it is drawn now: glass with nothing on it.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Ghost {
    pub rect: Rect,
    pub corner: Corner,
    pub kind: GlassKind,
}
#[derive(Default)]
pub(crate) struct GlassGroups {
    rest: HashMap<Key, Rest>,
    live: HashMap<Key, Live>,
    /// How far each group is one shape in the frame laid out last.
    merge: HashMap<Key, f64>,
    ghosts: HashMap<Key, Vec<(Key, Ghost)>>,
    /// Where what each group scrolls with was in that frame: every place kept here is from it,
    /// so a scrolled page is no move of the group's.
    base: HashMap<Key, (f64, f64)>,
}

/// How far a changing group is one shape, `t` of the way through: up over the first `edge`,
/// held, and down over the last.
fn pulse(t: f64, edge: f64) -> f64 {
    let smooth = |x: f64| x * x * (3. - 2. * x);
    if t <= 0. || t >= 1. {
        0.
    } else if t < edge {
        smooth(t / edge)
    } else if t > 1. - edge {
        smooth((1. - t) / edge)
    } else {
        1.
    }
}
fn from(r: Rect, base: (f64, f64)) -> Rect {
    [r[0] - base.0, r[1] - base.1, r[2], r[3]]
}
/// The start of the page the node lies in, as it is scrolled now; the surface's outside one.
fn page(placed: &[Placed], node: usize) -> (f64, f64) {
    let Some(region) = placed[node].scroll.map(|s| &placed[s]) else {
        return (0., 0.);
    };
    let What::Scroll { offset, .. } = region.what else {
        return (0., 0.);
    };
    (region.rect[0], region.rect[1] - offset)
}
/// How far a group moved, when every pane of it kept its size and moved by as much.
fn moved_whole(old: &Rest, next: &Rest) -> Option<(f64, f64)> {
    let mut by = None;
    for (k, m) in &next.members {
        let o = old.members.get(k)?.rect;
        let d: Rect = std::array::from_fn(|i| m.rect[i] - o[i]);
        let first = *by.get_or_insert((d[0], d[1]));
        let same = |a: f64, b: f64| (a - b).abs() < 0.5;
        if !(same(d[0], first.0) && same(d[1], first.1) && same(d[2], 0.) && same(d[3], 0.)) {
            return None;
        }
    }
    by
}
fn lerp(a: Rect, b: Rect, t: f64) -> Rect {
    std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t)
}
/// `r` as far inside `host` as it takes, and no further: where it comes out of it.
fn inside(r: Rect, host: Rect) -> Rect {
    let (w, h) = (r[2].min(host[2]), r[3].min(host[3]));
    [
        r[0].clamp(host[0], host[0] + host[2] - w),
        r[1].clamp(host[1], host[1] + host[3] - h),
        w,
        h,
    ]
}
fn nearest<'a>(to: Rect, hosts: impl Iterator<Item = &'a Rect>) -> Option<Rect> {
    let apart = |h: &Rect| {
        let d = |i: usize| {
            (h[i] - to[i] - to[i + 2])
                .max(to[i] - h[i] - h[i + 2])
                .max(0.)
        };
        d(0).hypot(d(1))
    };
    hosts.copied().min_by(|a, b| apart(a).total_cmp(&apart(b)))
}

/// Each group's panes: those not inside another pane of the group.
fn members(placed: &[Placed]) -> HashMap<usize, Vec<usize>> {
    let mut out: HashMap<usize, Vec<usize>> = HashMap::new();
    for (i, p) in placed.iter().enumerate() {
        if let (What::Pane(_), Some(g)) = (&p.what, p.glass_group)
            && p.pane.is_none_or(|q| placed[q].glass_group != Some(g))
        {
            out.entry(g).or_default().push(i);
        }
    }
    out
}

impl GlassGroups {
    /// The view was rebuilt: `shown` is what the last frame laid out, moving panes included,
    /// and `after` the new layout at rest.
    pub fn rebuilt(
        &mut self,
        shown: &HashMap<Key, Rect>,
        after: &[Placed],
        now: Instant,
        style: &GlassGroupStyle,
        still: bool,
    ) {
        let of = members(after);
        let mut rest = HashMap::new();
        for (g, p) in after.iter().enumerate() {
            let Some(change) = &p.glass_change else {
                continue;
            };
            let base = page(after, g);
            let panes: HashMap<Key, Member> = of
                .get(&g)
                .into_iter()
                .flatten()
                .filter_map(|&i| {
                    let What::Pane(corner) = after[i].what else {
                        return None;
                    };
                    let (rect, kind) = (from(after[i].rect, base), after[i].glass_kind);
                    Some((after[i].key.clone(), Member { rect, corner, kind }))
                })
                .collect();
            let next = Rest {
                change: change.clone(),
                members: panes,
                content: after
                    .iter()
                    .filter(|q| q.glass_group == Some(g))
                    .map(|q| q.key.clone())
                    .collect(),
            };
            match self.rest.remove(&p.key) {
                Some(old) if !still => self.changed(&p.key, &old, &next, shown, now, style),
                _ => {
                    self.live.remove(&p.key);
                }
            }
            rest.insert(p.key.clone(), next);
        }
        self.live.retain(|k, _| rest.contains_key(k));
        self.rest = rest;
    }

    fn changed(
        &mut self,
        group: &Key,
        old: &Rest,
        next: &Rest,
        shown: &HashMap<Key, Rect>,
        now: Instant,
        style: &GlassGroupStyle,
    ) {
        let trade = old.change != next.change
            || old.members.len() != next.members.len()
            || next.members.keys().any(|k| !old.members.contains_key(k));
        let moved = next.members.iter().any(|(k, m)| {
            old.members
                .get(k)
                .is_some_and(|o| (0..4).any(|i| (o.rect[i] - m.rect[i]).abs() >= 0.5))
        });
        if !trade && !moved {
            return;
        }
        // All of it moved, by as much: the group is where it was in what holds it (a page that
        // unfolds above it), so it goes with it, and what was on its way goes on.
        if !trade && let Some(by) = moved_whole(old, next) {
            if let Some(l) = self.live.get_mut(group) {
                let back = (-by.0, -by.1);
                l.from.values_mut().for_each(|r| *r = from(*r, back));
                for v in l.leaving.values_mut() {
                    v.pane.rect = from(v.pane.rect, back);
                    v.to = from(v.to, back);
                }
            }
            return;
        }
        let was = self.live.remove(group);
        let base = self.base.get(group).copied().unwrap_or_default();
        let at = |k: &Key, m: &Member| shown.get(k).map_or(m.rect, |r| from(*r, base));
        let stayed: Vec<(Rect, Rect)> = next
            .members
            .iter()
            .filter_map(|(k, m)| Some((at(k, old.members.get(k)?), m.rect)))
            .collect();
        let mut starts = HashMap::new();
        for (k, m) in &next.members {
            let start = match old.members.get(k) {
                Some(o) => Some(at(k, o)),
                None => nearest(m.rect, stayed.iter().map(|s| &s.0)).map(|h| inside(m.rect, h)),
            };
            if let Some(start) = start {
                starts.insert(k.clone(), start);
            }
        }
        // What was already leaving goes on from where it is, into the panes' new places.
        let mut leaving: HashMap<Key, Member> = self
            .ghosts
            .remove(group)
            .into_iter()
            .flatten()
            .filter(|(k, _)| !next.members.contains_key(k))
            .map(|(k, g)| {
                let Ghost { rect, corner, kind } = g;
                let rect = from(rect, base);
                (k, Member { rect, corner, kind })
            })
            .collect();
        for (k, o) in &old.members {
            if !next.members.contains_key(k) {
                let rect = at(k, o);
                leaving.insert(k.clone(), Member { rect, ..*o });
            }
        }
        let leaving = leaving
            .into_iter()
            .filter_map(|(k, pane)| {
                let host = nearest(pane.rect, stayed.iter().map(|s| &s.1))?;
                let to = inside(pane.rect, host);
                Some((k, Leaving { pane, to }))
            })
            .collect();
        let mut fresh: HashSet<Key> = next.content.difference(&old.content).cloned().collect();
        let running = was.as_ref().and_then(|l| l.pulse);
        if let Some(l) = was {
            fresh.extend(l.fresh.into_iter().filter(|k| next.content.contains(k)));
        }
        let pulse = match running {
            // Asked again while it lasts: on from the shape it has, rising again if it was
            // parting, so a quick second change does not break the join.
            Some(start) if trade => {
                let t = self.share(start, now, style);
                let t = if t > 1. - style.edge {
                    1. - t
                } else {
                    t.min(style.edge)
                };
                let back = now.checked_sub(style.duration.mul_f64(t.clamp(0., 1.)));
                Some(back.unwrap_or(now))
            }
            Some(start) => Some(start),
            None => trade.then_some(now),
        };
        self.live.insert(
            group.clone(),
            Live {
                travel: now,
                from: starts,
                leaving,
                fresh,
                pulse,
            },
        );
    }

    fn share(&self, since: Instant, now: Instant, style: &GlassGroupStyle) -> f64 {
        let whole = style.duration.as_secs_f64();
        if whole <= 0. {
            return 1.;
        }
        now.saturating_duration_since(since).as_secs_f64() / whole
    }

    /// Draws each changing group's panes on their way, with what lies on them.
    pub fn place(
        &mut self,
        placed: &mut [Placed],
        now: Instant,
        style: &GlassGroupStyle,
        ease: &Bezier,
        still: bool,
    ) {
        self.merge.clear();
        self.ghosts.clear();
        let mut live = std::mem::take(&mut self.live);
        live.retain(|_, l| {
            let left = self.share(l.travel.max(l.pulse.unwrap_or(l.travel)), now, style);
            !still && left < 1.
        });
        self.base = placed
            .iter()
            .enumerate()
            .filter(|(_, p)| p.glass_change.is_some())
            .map(|(g, p)| (p.key.clone(), page(placed, g)))
            .collect();
        let of = members(placed);
        for (key, l) in &live {
            let Some(g) = placed.iter().position(|p| &p.key == key) else {
                continue;
            };
            let base = self.base[key];
            let back = (-base.0, -base.1);
            let t = self.share(l.travel, now, style);
            let gone = ease.at((t / style.travel).min(1.));
            let seen =
                ((t - style.content_from) / (style.content_to - style.content_from)).clamp(0., 1.);
            if let Some(start) = l.pulse {
                let merge = pulse(self.share(start, now, style), style.edge);
                self.merge.insert(key.clone(), merge);
            }
            for &i in of.get(&g).into_iter().flatten() {
                let to = placed[i].rect;
                let Some(start) = l.from.get(&placed[i].key).map(|r| from(*r, back)) else {
                    continue;
                };
                // Not snapped: a pane that grows by whole pixels steps.
                let r = lerp(start, to, gone);
                placed[i].rect = r;
                // What lies on it stays centred on it, cut where it ends.
                let (dx, dy) = (
                    r[0] + r[2] / 2. - to[0] - to[2] / 2.,
                    r[1] + r[3] / 2. - to[1] - to[3] / 2.,
                );
                for j in i + 1..placed.len() {
                    let on = std::iter::successors(placed[j].parent, |&q| placed[q].parent)
                        .any(|q| q == i);
                    if !on {
                        continue;
                    }
                    placed[j].rect[0] += dx;
                    placed[j].rect[1] += dy;
                    let cut = |c: Option<Rect>| match c {
                        None => Some(r),
                        Some(c) => Some(
                            intersect([c[0] + dx, c[1] + dy, c[2], c[3]], r)
                                .unwrap_or([r[0], r[1], 0., 0.]),
                        ),
                    };
                    placed[j].clip = cut(placed[j].clip);
                }
            }
            for p in placed.iter_mut().filter(|p| p.glass_group == Some(g)) {
                if l.fresh.contains(&p.key) && !matches!(p.what, What::Pane(_)) {
                    p.alpha *= seen;
                }
            }
            if gone < 1. {
                let ghosts = l.leaving.iter().map(|(k, v)| {
                    let Member { rect, corner, kind } = v.pane;
                    let rect = from(lerp(rect, v.to, gone), back);
                    (k.clone(), Ghost { rect, corner, kind })
                });
                self.ghosts.insert(key.clone(), ghosts.collect());
            }
        }
        self.live = live;
    }

    /// Glass over the surface's own content goes on a layer; a group's goes on one, together,
    /// or it could not be one silhouette.
    pub fn lift(placed: &mut [Placed]) {
        for i in 0..placed.len() {
            if placed[i].over
                && let Some(g) = placed[i].glass_group
            {
                placed[i].over = false;
                placed[g].over = true;
            }
        }
    }

    pub fn animating(&self) -> bool {
        !self.live.is_empty()
    }
    pub fn merge(&self, group: &Key) -> f64 {
        self.merge.get(group).copied().unwrap_or(0.)
    }
    pub fn ghosts(&self, group: &Key) -> impl Iterator<Item = &(Key, Ghost)> {
        self.ghosts.get(group).into_iter().flatten()
    }
}
