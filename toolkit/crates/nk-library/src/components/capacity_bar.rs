// SPDX-License-Identifier: LGPL-3.0-or-later
//! The capacity bar (`nk::CapacityBar`): what something finite is divided into, in order, each
//! part as long as its share: a disk's partitions, what fills a phone. Read only. Free room is
//! hatched, so it does not depend on telling two greys apart, and a tiny part keeps a width
//! that can be seen. With its legend, each part is named under the bar beside its colour.
use super::*;
use nk_view::{Align, Ink, Space, Type, Weight};

/// What a part's colour says of it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum CapacityInk {
    /// The part this is about.
    Accent,
    /// Any other part in use.
    Neutral,
    Success,
    Warning,
    Danger,
    /// Room nobody uses, hatched.
    Free,
}
impl CapacityInk {
    fn color(self, look: ComponentContext<'_>) -> Color {
        let ink = &look.tokens.look;
        match self {
            Self::Accent => ink.accent,
            Self::Neutral => ink
                .secondary
                .with_alpha(look.tokens.notice().capacity_neutral as f32),
            Self::Success => ink.success,
            Self::Warning => ink.warning,
            Self::Danger => ink.danger,
            Self::Free => ink.disabled,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CapacityPart {
    pub name: String,
    pub amount: f64,
    pub ink: CapacityInk,
    /// How much it is, in words: "120 GB".
    pub detail: String,
    /// Left out of the legend.
    pub unlisted: bool,
}
impl CapacityPart {
    pub fn new(name: impl Into<String>, amount: f64, ink: CapacityInk) -> Self {
        Self {
            name: name.into(),
            amount,
            ink,
            detail: String::new(),
            unlisted: false,
        }
    }
    /// How much it is, in words, after its name in the legend and for a reader.
    pub fn detail(mut self, text: impl Into<String>) -> Self {
        self.detail = text.into();
        self
    }
    /// Drawn and said to a reader, but left out of the legend: a small part that would only
    /// crowd the ones the person chooses by.
    pub fn unlisted(mut self) -> Self {
        self.unlisted = true;
        self
    }
    fn said(&self) -> String {
        if self.detail.is_empty() {
            self.name.clone()
        } else {
            format!("{} · {}", self.name, self.detail)
        }
    }
}

/// The parts' widths in `room`: each its share, none under `least`. What the tiny ones take
/// beyond their share comes from the others in proportion.
pub(crate) fn spans(amounts: &[f64], room: f64, least: f64) -> Vec<f64> {
    let amounts: Vec<f64> = amounts
        .iter()
        .map(|a| if a.is_finite() { a.max(0.) } else { 0. })
        .collect();
    let least = least.min(room / amounts.len().max(1) as f64);
    let mut held = vec![false; amounts.len()];
    loop {
        let kept = held.iter().filter(|h| **h).count() as f64 * least;
        let rest: f64 = amounts
            .iter()
            .zip(&held)
            .filter(|p| !p.1)
            .map(|p| p.0)
            .sum();
        let width = |a: f64| {
            if rest > 0. {
                (room - kept) * a / rest
            } else {
                least
            }
        };
        let tiny = (0..amounts.len()).find(|&i| !held[i] && width(amounts[i]) < least);
        let Some(i) = tiny else {
            return amounts
                .iter()
                .zip(&held)
                .map(|(a, h)| if *h { least } else { width(*a) })
                .collect();
        };
        held[i] = true;
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CapacityBar {
    pub name: String,
    pub parts: Vec<CapacityPart>,
    pub thickness: Option<f64>,
    pub legend: bool,
}
impl Component for CapacityBar {
    fn body(&self, cx: &Build<'_>) -> Node {
        let t = &cx.look.tokens.notice();
        let track = Node::drawing(
            cx.key("track"),
            Part::custom(CapacityTrack(
                self.parts.iter().map(|p| (p.amount, p.ink)).collect(),
            )),
        )
        .height(self.thickness.unwrap_or(t.capacity_thickness));
        let mut rows = vec![track];
        if self.legend && !self.parts.is_empty() {
            let style = cx.look.types.style(Type::Small, Weight::Regular);
            let entries = self
                .parts
                .iter()
                .enumerate()
                .filter(|(_, p)| !p.unlisted)
                .map(|(i, p)| {
                    let k = |s: &str| cx.key(&format!("{i}/{s}"));
                    Node::row(
                        k("entry"),
                        vec![
                            CapacityDot(p.ink).node(k("dot")),
                            Node::text(k("text"), p.said(), style.clone())
                                .ink(Ink::Secondary)
                                .presentational(),
                        ],
                    )
                    .gap(Space::S1)
                    .align(Align::Center)
                })
                .collect();
            rows.push(
                nk_view::FlowBox::new(cx.key("legend"), entries)
                    .gap(Space::S4)
                    .into(),
            );
        }
        Node::column(cx.key("body"), rows).gap(Space::S2)
    }
    fn frame(&self, look: ComponentContext<'_>) -> FrameSpec {
        FrameSpec {
            least: (look.tokens.status.level_width, 0.),
        }
    }
    fn image(&self) -> Option<&str> {
        Some(&self.name)
    }
    fn semantics(&self, _cx: &Read<'_>, n: &mut nk_a11y::Node, _: &mut Vec<SemanticChild>) {
        let parts: Vec<String> = self.parts.iter().map(CapacityPart::said).collect();
        n.description = parts.join(", ");
    }
}

/// The bar itself.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CapacityTrack(pub Vec<(f64, CapacityInk)>);
impl Component for CapacityTrack {
    fn body(&self, cx: &Build<'_>) -> Node {
        Node::spacer(cx.key("track"))
    }
    fn paint(&self, cx: &mut Paint<'_>, phase: PaintPhase) {
        if phase != PaintPhase::Under {
            return;
        }
        let t = &cx.look.tokens.notice();
        let r = cx.rect;
        let radius = (r[3] / 2.).min(t.capacity_radius);
        let track = cx.ink(cx.look.tokens.status.level_track);
        let amounts: Vec<f64> = self.0.iter().map(|p| p.0).collect();
        let gap = t.capacity_gap;
        let gaps = gap * self.0.len().saturating_sub(1) as f64;
        let widths = spans(&amounts, (r[2] - gaps).max(0.), t.capacity_least);
        cx.canvas.clip(rect(&cx.visible));
        cx.canvas.clip_rounded_rect(rect(&r), radius);
        if self.0.is_empty() {
            cx.canvas.rect(rect(&r), track);
        }
        let mut x = r[0];
        for ((_, ink), width) in self.0.iter().zip(widths) {
            let part = [x, r[1], width, r[3]];
            x += width + gap;
            let color = cx.ink(ink.color(cx.look));
            if *ink != CapacityInk::Free {
                cx.canvas.rect(rect(&part), color);
                continue;
            }
            cx.canvas.rect(rect(&part), track);
            cx.canvas.clip(rect(&part));
            let mut at = part[0];
            while at < part[0] + part[2] + part[3] {
                let line = [(at - part[3], part[1] + part[3]), (at, part[1])];
                cx.canvas.polyline(&line, t.capacity_hatch_width, color);
                at += t.capacity_hatch;
            }
            cx.canvas.pop_clip();
        }
        cx.canvas.pop_clip();
        cx.canvas.pop_clip();
    }
}

/// A part's colour as a dot, for a legend or a table's row.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CapacityDot(pub CapacityInk);
impl CapacityDot {
    pub(crate) fn node(self, key: impl Into<Key>) -> Node {
        Node::drawing(key, Part::custom(self))
    }
}
impl Component for CapacityDot {
    fn body(&self, cx: &Build<'_>) -> Node {
        Node::spacer(cx.key("dot"))
    }
    fn frame(&self, look: ComponentContext<'_>) -> FrameSpec {
        let side = look.tokens.notice().capacity_dot;
        FrameSpec {
            least: (side, side),
        }
    }
    fn paint(&self, cx: &mut Paint<'_>, phase: PaintPhase) {
        if phase != PaintPhase::Under {
            return;
        }
        let r = cx.rect;
        let color = cx.ink(self.0.color(cx.look));
        let center = (r[0] + r[2] / 2., r[1] + r[3] / 2.);
        let side = cx.look.tokens.notice().capacity_dot;
        cx.canvas.clip(rect(&cx.visible));
        if self.0 == CapacityInk::Free {
            // Hollow, as its part is not filled.
            cx.canvas.arc(center, side / 2. - 1., 1.5, 0., 1., color);
        } else {
            cx.canvas.dot(center, side, color);
        }
        cx.canvas.pop_clip();
    }
}
