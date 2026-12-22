// SPDX-License-Identifier: LGPL-3.0-or-later
use super::*;
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Segment {
    pub label: String,
    pub group: Key,
    pub join_before: bool,
    pub join_after: bool,
    /// The chosen one is before it: its rounded end needs no line beside it.
    pub after_chosen: bool,
    pub selected: bool,
    pub value: usize,
}
impl Component for Segment {
    fn press_behavior(&self) -> Option<Press> {
        Some(Press)
    }
    fn focus_outline(&self, cx: &Read<'_>) -> Option<FocusOutline> {
        // Round the whole control, its ends rounded, never one segment (#1156): the
        // focused segment is always the chosen one (one Tab stop, the arrows move the choice),
        // so the ring says no less, and inside it the accent would sit on the accent fill.
        let mut bounds = self.silhouette(cx);
        let parent = cx
            .placed
            .iter()
            .find(|p| &p.key == cx.key)
            .and_then(|p| p.parent);
        if let Some(parent) = parent {
            for p in cx.placed.iter().filter(|p| {
                p.parent == Some(parent) && matches!(p.what, crate::layout::What::Control(_))
            }) {
                let r = p.rect;
                let (x0, y0) = (bounds[0].min(r[0]), bounds[1].min(r[1]));
                let x1 = (bounds[0] + bounds[2]).max(r[0] + r[2]);
                let y1 = (bounds[1] + bounds[3]).max(r[1] + r[3]);
                bounds = [x0, y0, x1 - x0, y1 - y0];
            }
        }
        Some(FocusOutline::rounded(
            bounds,
            cx.look.tokens.segmented.radius,
        ))
    }
    fn selected(&self) -> bool {
        self.selected
    }
    fn value(&self, _state: Option<&dyn Any>) -> Option<Value> {
        Some(Value::Index(self.value))
    }
    fn configure(&self, p: Configure) -> Option<Part> {
        if let Configure::Marked(selected) = p {
            let mut next = self.clone();
            next.selected = selected;
            Some(Part::Segment(next))
        } else {
            None
        }
    }
    fn semantics(&self, _cx: &Read<'_>, n: &mut nk_a11y::Node, _: &mut Vec<SemanticChild>) {
        n.states.checked = self.selected;
    }
    fn body(&self, cx: &Build<'_>) -> Node {
        let s = &cx.look.tokens.segmented;
        let (horizontal, vertical, _) = s.inset();
        Node::text(
            cx.key("label"),
            self.label.clone(),
            cx.look.types.style(s.font.0, s.font.1),
        )
        .across(crate::Align::Center)
        .down(crate::Align::Center)
        .margin_px(vertical, horizontal)
    }
    fn frame(&self, look: ComponentContext<'_>) -> FrameSpec {
        let (_, _, height) = look.tokens.segmented.inset();
        FrameSpec {
            least: (0., height),
        }
    }
    fn group(&self, cx: &Read<'_>) -> Membership {
        Membership::Named {
            key: self.group.clone(),
            selected: cx.interaction.marked,
        }
    }
    fn ink(&self, look: ComponentContext<'_>, i: Interaction, _glyph: bool) -> Option<Color> {
        let s = &look.tokens.segmented;
        let c = if i.marked { s.selected_text } else { s.text };
        Some(c.with_alpha(
            c.components[3]
                * if i.enabled {
                    1.
                } else {
                    s.disabled_opacity as f32
                },
        ))
    }
    /// Its part of the glass, as the group's outline: `segmented`'s `radius`.
    fn corner(&self) -> crate::Corner {
        crate::Corner::Token(crate::Radius::Sm)
    }
    fn glass(&self, cx: &Read<'_>) -> Glass {
        let i = cx.interaction;
        if !cx.over_glass() || !(i.marked || i.enabled && (i.hover || i.pressed)) {
            return Glass::default();
        }
        let s = &cx.look.tokens.segmented;
        let fill = choice_fill(s, i);
        let share = if i.enabled {
            1.
        } else {
            s.disabled_opacity as f32
        };
        let fill = fill.with_alpha(fill.components[3] * share);
        super::menu_row::filled(u8::from(!i.marked), fill)
    }
    fn paint(&self, cx: &mut Paint<'_>, phase: PaintPhase) {
        if phase != PaintPhase::Under {
            return;
        }
        let tokens = cx.look.tokens;
        let r = cx.rect;
        let visible = cx.visible;
        let interaction = cx.interaction;
        let alpha = cx.alpha;
        let ink = |c: Color| c.with_alpha(c.components[3] * alpha as f32);
        let over_glass = cx.read.over_glass();
        let canvas = &mut *cx.canvas;

        // A segment (VIEW.md §13.10): its tone inside the group's outline, cut to
        // it, so only the group's two ends are rounded, with the outline's border and a
        // line between two that are not chosen. The chosen one lies on it as a piece of
        // its own, rounded on every side: the shape it has on glass.
        // Its ring is drawn after every segment (below), so a neighbour never covers it.
        let s = &tokens.segmented;

        let fill = choice_fill(s, interaction);
        let track = if interaction.marked {
            s.background
        } else {
            fill
        };
        let a = if interaction.enabled {
            1.
        } else {
            s.disabled_opacity as f32
        };
        let faded = |colour: nk_render::Color| ink(colour.with_alpha(colour.components[3] * a));
        let (r, round) = (r, s.radius);
        // A join's corner lies a corner's width past the segment's clip, and
        // another, since the canvas's corner curves on beyond its radius.
        let before = if self.join_before { 2. * round } else { 0. };
        let after = if self.join_after { 2. * round } else { 0. };
        let outline = [r[0] - before, r[1], r[2] + before + after, r[3]];
        canvas.clip(rect(&visible));
        canvas.clip(rect(&r));
        if !over_glass {
            canvas.rounded_rect(rect(&outline), round, faded(track));
        }
        if !(interaction.marked && over_glass) && s.border > 0. {
            canvas.rounded_ring(rect(&outline), round, s.border, faded(s.border_color));
            if self.join_before && !self.after_chosen && !interaction.marked {
                canvas.rounded_rect(
                    rect(&[r[0], r[1], s.border, r[3]]),
                    0.,
                    faded(s.border_color),
                );
            }
        }
        if interaction.marked && !over_glass {
            canvas.rounded_rect(rect(&r), round, faded(fill));
        }
        canvas.pop_clip();
        canvas.pop_clip();
    }
}

/// Fill shared by the kit's single-choice controls.
pub(super) fn choice_fill(style: &crate::SegmentStyle, interaction: Interaction) -> Color {
    let pressed = interaction.enabled && interaction.pressed;
    let hovered = interaction.enabled && interaction.hover;
    match (interaction.marked, pressed, hovered) {
        (true, true, _) => mix(
            style.selected,
            Color::new([0., 0., 0., 1.]),
            style.selected_pressed_black as f32,
        ),
        (true, false, true) => mix(
            style.selected,
            Color::new([1., 1., 1., 1.]),
            style.selected_hover_white as f32,
        ),
        (true, ..) => style.selected,
        (false, true, _) => style.pressed,
        (false, false, true) => style.hover,
        (false, ..) => style.background,
    }
}
