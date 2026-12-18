// SPDX-License-Identifier: LGPL-3.0-or-later
//! Direct sibling relationships. Resolution order is independent of tree order.
use crate::{Key, Node, Space, tokens::Spacing};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, VecDeque};

/// One rule for a child's margin box on one axis. Start is left or top.
/// Match copies both edges. Between fills the space between facing edges.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Rule {
    Start,
    End,
    Center,
    Fill,
    After(Key, Space),
    Before(Key, Space),
    AlignStart(Key),
    AlignEnd(Key),
    CenterOn(Key),
    Match(Key),
    Between(Key, Key, Space),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Item {
    pub child: Node,
    pub across: Rule,
    pub down: Rule,
}
impl Item {
    pub fn new(child: impl Into<Node>, across: Rule, down: Rule) -> Self {
        Self {
            child: child.into(),
            across,
            down,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(transparent)]
pub struct Layout {
    pub(crate) items: Vec<Item>,
    #[serde(skip)]
    index: HashMap<Key, usize>,
    #[serde(skip)]
    order: [Vec<usize>; 2],
}

#[derive(Clone, Copy, Debug)]
pub(crate) enum Direction {
    Across,
    Down,
}
impl Direction {
    fn rule(self, item: &Item) -> &Rule {
        match self {
            Self::Across => &item.across,
            Self::Down => &item.down,
        }
    }
}

impl<'de> Deserialize<'de> for Layout {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        Self::try_from(Vec::<Item>::deserialize(d)?).map_err(serde::de::Error::custom)
    }
}
impl TryFrom<Vec<Item>> for Layout {
    type Error = String;
    fn try_from(items: Vec<Item>) -> Result<Self, String> {
        let mut index = HashMap::new();
        for (i, item) in items.iter().enumerate() {
            let key = &item.child.key;
            if key.0.is_empty() || index.insert(key.clone(), i).is_some() {
                return Err(format!("empty or duplicate constraint key {key:?}"));
            }
        }
        let mut layout = Self {
            items,
            index,
            order: Default::default(),
        };
        for axis in [Direction::Across, Direction::Down] {
            layout.order[axis as usize] = layout.dependencies(axis)?;
        }
        Ok(layout)
    }
}

impl Layout {
    fn dependencies(&self, axis: Direction) -> Result<Vec<usize>, String> {
        use Rule::*;
        let n = self.items.len();
        let mut waiting = vec![0usize; n];
        let mut users = vec![Vec::new(); n];
        let mut ready = VecDeque::new();
        for (i, item) in self.items.iter().enumerate() {
            let mut needs = |key: &Key| -> Result<(), String> {
                let j = *self
                    .index
                    .get(key)
                    .ok_or_else(|| format!("{axis:?}: unknown constraint target {key:?}"))?;
                users[j].push(i);
                waiting[i] += 1;
                Ok(())
            };
            match axis.rule(item) {
                Start | End | Center | Fill => {}
                After(k, _)
                | Before(k, _)
                | AlignStart(k)
                | AlignEnd(k)
                | CenterOn(k)
                | Match(k) => needs(k)?,
                Between(a, b, _) => {
                    if a == b {
                        return Err(format!("{axis:?}: identical bounds {a:?}"));
                    }
                    needs(a)?;
                    needs(b)?;
                }
            }
            if waiting[i] == 0 {
                ready.push_back(i);
            }
        }
        let mut order = Vec::with_capacity(n);
        // Propagate edges pinned to the parent. There can never be room
        // after its end or before its start, even with unlimited allocation.
        let mut pinned = vec![(false, false); n];
        while let Some(i) = ready.pop_front() {
            let at = |key: &Key| pinned[self.index[key]];
            pinned[i] = match axis.rule(&self.items[i]) {
                Start => (true, false),
                End => (false, true),
                Fill => (true, true),
                Match(k) => at(k),
                AlignStart(k) => (at(k).0, false),
                AlignEnd(k) => (false, at(k).1),
                After(k, _) | Between(k, _, _) if at(k).1 => {
                    return Err(format!("{axis:?}: no space after {k:?}"));
                }
                Before(k, _) | Between(_, k, _) if at(k).0 => {
                    return Err(format!("{axis:?}: no space before {k:?}"));
                }
                _ => (false, false),
            };
            order.push(i);
            for &j in &users[i] {
                waiting[j] -= 1;
                if waiting[j] == 0 {
                    ready.push_back(j);
                }
            }
        }
        if let Some(i) = waiting.iter().position(|&w| w != 0) {
            return Err(format!(
                "{axis:?}: constraint cycle affecting {:?}",
                self.items[i].child.key
            ));
        }
        Ok(order)
    }

    pub(crate) fn solve(&self, axis: Direction, spacing: &Spacing, sizes: &[f64]) -> Plan {
        use Rule::*;
        let mut edges = vec![[Edge::default(); 2]; self.items.len()];
        let mut minimum = 0_f64;
        for &i in &self.order[axis as usize] {
            let at = |key: &Key| edges[self.index[key]];
            let size = sizes[i];
            let from = |lo: Edge| [lo, lo.offset(size)];
            let to = |hi: Edge| [hi.offset(-size), hi];
            let [lo, hi] = match axis.rule(&self.items[i]) {
                Start => from(Edge(0., 0.)),
                End => to(Edge(1., 0.)),
                Center => from(Edge(0.5, -size / 2.)),
                Fill => [Edge(0., 0.), Edge(1., 0.)],
                After(k, g) => from(at(k)[1].offset(spacing.px(*g))),
                Before(k, g) => to(at(k)[0].offset(-spacing.px(*g))),
                AlignStart(k) => from(at(k)[0]),
                AlignEnd(k) => to(at(k)[1]),
                CenterOn(k) => {
                    let [a, b] = at(k);
                    from(Edge((a.0 + b.0) / 2., (a.1 + b.1 - size) / 2.))
                }
                Match(k) => at(k),
                Between(a, b, g) => [
                    at(a)[1].offset(spacing.px(*g)),
                    at(b)[0].offset(-spacing.px(*g)),
                ],
            };
            // Solve lo >= 0, hi <= span and hi - lo >= size for the parent span.
            for (factor, need) in [
                (lo.0, -lo.1),
                (1. - hi.0, hi.1),
                (hi.0 - lo.0, size + lo.1 - hi.1),
            ] {
                if factor > 0. {
                    minimum = minimum.max(need / factor);
                }
            }
            edges[i] = [lo, hi];
        }
        Plan { edges, minimum }
    }
}

// Each edge is a fraction of the final allocation plus a logical offset.
// A centred child can therefore contribute to the parent's intrinsic size.
#[derive(Clone, Copy, Default)]
struct Edge(f64, f64);
impl Edge {
    fn offset(self, delta: f64) -> Self {
        Self(self.0, self.1 + delta)
    }
    fn at(self, span: f64) -> f64 {
        (self.0 * span + self.1).clamp(0., span.max(0.))
    }
}
pub(crate) struct Plan {
    edges: Vec<[Edge; 2]>,
    pub minimum: f64,
}
impl Plan {
    pub fn interval(&self, i: usize, span: f64) -> (f64, f64) {
        let [lo, hi] = self.edges[i];
        let start = lo.at(span);
        (start, (hi.at(span) - start).max(0.))
    }
}
