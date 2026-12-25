// SPDX-License-Identifier: LGPL-3.0-or-later
use super::*;
use crate::{Corner, Role, Wash};
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Surface {
    pub wash: Wash,
    pub marked: bool,
    /// What it holds shows its state (`Button::mark_inside`): it draws none of its own.
    #[serde(default)]
    pub mark_inside: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub selection_group: Option<Key>,
    pub on: bool,
    pub surface: bool,
    pub accent: bool,
    /// A group's whole child (`nk::Group`): a card the person chooses (`choices.card`).
    #[serde(default)]
    pub card: bool,
    pub corner: Corner,
    pub value: Option<Value>,
}
impl Default for Surface {
    fn default() -> Self {
        Self {
            wash: Wash::Glass,
            marked: false,
            mark_inside: false,
            selection_group: None,
            on: false,
            surface: false,
            accent: false,
            card: false,
            corner: Corner::Pill,
            value: None,
        }
    }
}
impl Surface {
    pub fn update(&mut self, p: Configure) {
        match p {
            Configure::Wash(v) => self.wash = v,
            Configure::Marked(v) => self.marked = v,
            Configure::MarkInside => self.mark_inside = true,
            Configure::On(v) => self.on = v,
            Configure::Surface => self.surface = true,
            Configure::Accent(v) => self.accent = v,
            Configure::Corner(v) => self.corner = v,
            Configure::Card => self.card = true,
            Configure::Value(v) => self.value = Some(v),
            _ => {}
        }
    }
    pub fn under(&self, cx: &mut Paint<'_>) {
        paint_wash(cx);
    }
}
/// Off glass, the wash the control asked of it.
pub(super) fn paint_wash(cx: &mut Paint<'_>) {
    if let Some((r, radius, w)) = cx.wash {
        cx.canvas.clip(rect(&cx.visible));
        cx.canvas
            .rounded_rect(rect(&r), radius, cx.ink(Color::new(w.map(|v| v as f32))));
        cx.canvas.pop_clip();
    }
}
impl Component for Surface {
    fn focus_outline(&self, cx: &Read<'_>) -> Option<FocusOutline> {
        if cx.owns_mark {
            let owner = cx.placed.iter().position(|p| &p.key == cx.key)?;
            if let Some(mark) = cx.placed.iter().find(|p| {
                p.control == Some(owner)
                    && p.alpha > 0.
                    && p.part().is_some_and(|p| p.component().owns_mark())
            }) {
                // Geometry must exist even before scroll reveal makes the mark visible.
                return mark.part()?.component().focus_outline(&Read {
                    rect: mark.rect,
                    visible: mark.visible().unwrap_or(mark.rect),
                    ..*cx
                });
            }
        }
        let bounds = self.silhouette(cx);
        Some(FocusOutline::rounded(
            bounds,
            self.corner.of(bounds[2], bounds[3], &cx.look.tokens.radii),
        ))
    }
    fn body(&self, cx: &Build<'_>) -> Node {
        cx.child.clone()
    }
    fn configure(&self, p: Configure) -> Option<Part> {
        let mut next = self.clone();
        next.update(p);
        Some(Part::Surface(next))
    }
    fn corner(&self) -> Corner {
        self.corner
    }
    fn value(&self, _state: Option<&dyn Any>) -> Option<Value> {
        self.value.clone()
    }
    fn selected(&self) -> bool {
        self.marked
    }
    fn group(&self, cx: &Read<'_>) -> Membership {
        if let Some(key) = &self.selection_group {
            Membership::List {
                key: key.clone(),
                selected: self.marked,
            }
        } else if cx.role == Some(Role::Radio) {
            Membership::Adjacent {
                selected: self.marked,
            }
        } else {
            Membership::None
        }
    }
    fn content_ink(&self, cx: &Read<'_>, _at: Rect, ink: Color) -> Color {
        if self.on {
            cx.look.tokens.look.accent
        } else if self.marked && self.accent {
            cx.look.tokens.look.accent_fg
        } else {
            ink
        }
    }
    fn glass(&self, cx: &Read<'_>) -> Glass {
        if self.wash == Wash::None {
            return Glass::default();
        }
        let tokens = cx.look.tokens;
        let washes = &tokens.washes;
        let (hover, press) = if self.wash == Wash::Destructive {
            (washes.destructive_hover, washes.destructive_press)
        } else {
            (washes.hover, washes.press)
        };
        let rest = [hover[0], hover[1], hover[2], 0.];
        let marked = self.marked && !self.mark_inside;
        let chosen = (self.card && self.marked).then(|| {
            let c = tokens.card.selected;
            wash_of(c.with_alpha(c.components[3] * tokens.card.fill as f32))
        });
        let well = self
            .surface
            .then(|| wash_of(tokens.look.surface))
            .or(chosen);
        let on_well = |w| well.map_or(w, |s| over(w, s));
        let (priority, wash) = if self.on {
            (0, wash_of(tokens.look.on))
        } else if self.marked && self.selection_group.is_some() {
            (0, wash_of(tokens.look.selected))
        } else if self.marked && self.accent {
            (0, wash_of(tokens.look.accent))
        } else if cx.interaction.pressed {
            (0, on_well(press))
        } else if cx.interaction.hover {
            (1, on_well(hover))
        } else if let Some(well) = well {
            (3, well)
        } else if cx.fading {
            (2, rest)
        } else if marked && !cx.owns_mark {
            (3, washes.hover)
        } else {
            (4, rest)
        };
        Glass {
            lit: Some((priority, wash)),
            solid: self.on || marked,
        }
    }
    fn semantics(&self, cx: &Read<'_>, n: &mut nk_a11y::Node, _: &mut Vec<SemanticChild>) {
        if self.selection_group.is_some() {
            n.states.selected = self.marked;
        }
        n.states.checked =
            matches!(cx.role, Some(Role::Toggle | Role::Check | Role::Radio)) && self.marked;
    }
    fn paint(&self, cx: &mut Paint<'_>, phase: PaintPhase) {
        if phase == PaintPhase::Under {
            self.under(cx);
            if self.card && self.marked {
                // The chosen card's border, inside its edge and over its fill and washes.
                let card = &cx.look.tokens.card;
                let r = cx.corner.of(cx.rect[2], cx.rect[3], &cx.look.tokens.radii);
                let ink = cx.ink(card.selected);
                cx.canvas.clip(rect(&cx.visible));
                cx.canvas.rounded_ring(rect(&cx.rect), r, card.border, ink);
                cx.canvas.pop_clip();
            }
        }
    }
}
fn wash_of(c: Color) -> [f64; 4] {
    c.components.map(f64::from)
}
fn over(top: [f64; 4], under: [f64; 4]) -> [f64; 4] {
    let a = top[3] + under[3] * (1. - top[3]);
    if a <= 0. {
        return [top[0], top[1], top[2], 0.];
    }
    let mix = |i: usize| (top[i] * top[3] + under[i] * under[3] * (1. - top[3])) / a;
    [mix(0), mix(1), mix(2), a]
}
