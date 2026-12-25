// SPDX-License-Identifier: LGPL-3.0-or-later
use super::*;
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum ButtonAppearance {
    #[default]
    Normal,
    Default,
    /// Offers to delete or discard: a faint red, solid once the pointer is on it.
    Destructive,
    /// Deletes or discards: the last step, solid red.
    ConfirmDestructive,
    /// Nothing drawn until the pointer is on it (`.flat`): one among other things of a row.
    Flat,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Button {
    #[serde(default)]
    pub appearance: ButtonAppearance,
    pub label: String,
    /// The tokens' (`button` `fontSize` and `fontWeight`) unless its piece writes in another: a
    /// calendar's day, a font shown in itself.
    #[serde(default)]
    pub style: Option<crate::TypeStyle>,
    pub selected: bool,
    /// The shorter one, for a row or a header (`Button::small`).
    #[serde(default)]
    pub small: bool,
    pub corner: Corner,
    /// What activating it reports with its action (`Button::value`): which crumb, which row.
    #[serde(default)]
    pub value: Option<Value>,
}
impl Button {
    /// A toggle that is on, in its own look: never the default button's.
    fn on(&self) -> bool {
        self.selected
            && matches!(
                self.appearance,
                ButtonAppearance::Normal | ButtonAppearance::Flat
            )
    }
    fn flat(&self) -> bool {
        self.appearance == ButtonAppearance::Flat && !self.selected
    }
    /// A flat one draws nothing of itself until it answers.
    fn at_rest_bare(&self, i: Interaction) -> bool {
        self.flat() && !(i.enabled && (i.hover || i.pressed))
    }
    fn colours<'a>(
        &self,
        b: &'a crate::ButtonStyle,
        glass: bool,
    ) -> Option<&'a crate::tokens::ButtonPaintStyle> {
        match self.appearance {
            _ if self.on() => Some(&b.on),
            ButtonAppearance::Normal | ButtonAppearance::Flat => None,
            ButtonAppearance::Default => Some(&b.primary),
            // Red words over a tinted glass cannot be read: there it is solid from the start.
            ButtonAppearance::Destructive if glass => Some(&b.confirm_destructive),
            ButtonAppearance::Destructive => Some(&b.destructive),
            ButtonAppearance::ConfirmDestructive => Some(&b.confirm_destructive),
        }
    }
    /// Its fill, as it answers the pointer and fainter when disabled.
    fn fill(&self, cx: &Read<'_>) -> Color {
        let b = &cx.look.tokens.button;
        let i = cx.interaction;
        let own = self.colours(b, cx.is_glass());
        let c = if i.pressed {
            own.map_or(b.pressed, |a| a.pressed)
        } else if i.hover {
            own.map_or(b.hover, |a| a.hover)
        } else {
            own.map_or(b.background, |a| a.background)
        };
        let share = if i.enabled {
            1.
        } else {
            b.disabled_opacity as f32
        };
        c.with_alpha(c.components[3] * share)
    }
}
/// A glass control's hover and press, asked of Hyalo.
pub fn answer(cx: &Read<'_>, hover: [f64; 4], press: [f64; 4]) -> Glass {
    let rest = [hover[0], hover[1], hover[2], 0.];
    let lit = if !cx.interaction.enabled {
        (4, rest)
    } else if cx.interaction.pressed {
        (0, press)
    } else if cx.interaction.hover {
        (1, hover)
    } else if cx.fading {
        (2, rest)
    } else {
        (4, rest)
    };
    Glass {
        lit: Some(lit),
        solid: false,
    }
}
impl Component for Button {
    fn keeps_width(&self, _look: ComponentContext<'_>) -> bool {
        true
    }
    fn press_behavior(&self) -> Option<Press> {
        Some(Press)
    }
    fn ink(&self, look: ComponentContext<'_>, _: Interaction, _: bool) -> Option<Color> {
        if self.on() {
            return None;
        }
        self.colours(&look.tokens.button, false).map(|a| a.text)
    }
    /// A destructive one's words turn with its fill.
    fn content_ink(&self, cx: &Read<'_>, _: Rect, ink: Color) -> Color {
        let i = cx.interaction;
        let lit = i.enabled && (i.hover || i.pressed);
        if self.appearance == ButtonAppearance::Destructive && (lit || cx.is_glass()) {
            cx.look.tokens.button.confirm_destructive.text
        } else {
            ink
        }
    }
    /// A flat one is never a piece of glass: it draws nothing at rest.
    fn takes_glass(&self) -> bool {
        !self.flat()
    }
    fn selected(&self) -> bool {
        self.selected
    }
    fn value(&self, _state: Option<&dyn Any>) -> Option<Value> {
        self.value.clone()
    }
    fn corner(&self) -> Corner {
        self.corner
    }
    /// A glass button (`Node::glass`): its hover and press are Hyalo's, on its own glass. A
    /// button for content declares nothing. On glass its fill is Hyalo's, in the button's
    /// colour. One that is glass itself tints that glass, and a normal one has no colour at
    /// rest.
    fn glass(&self, cx: &Read<'_>) -> Glass {
        if !cx.over_glass() {
            return Glass::default();
        }
        let washes = &cx.look.tokens.washes;
        if cx.is_glass() && self.appearance == ButtonAppearance::Normal && !self.selected {
            return answer(cx, washes.hover, washes.press);
        }
        if self.at_rest_bare(cx.interaction) {
            return Glass::default();
        }
        let priority = match (cx.interaction, self.appearance) {
            (i, _) if i.enabled && i.pressed => 0,
            (i, _) if i.enabled && i.hover => 1,
            (_, ButtonAppearance::Normal) if !self.selected => 3,
            _ => 2,
        };
        if cx.is_glass() {
            super::menu_row::tinted(priority, self.fill(cx))
        } else {
            super::menu_row::filled(priority, self.fill(cx))
        }
    }
    fn configure(&self, p: Configure) -> Option<Part> {
        let mut next = self.clone();
        match p {
            Configure::Marked(v) => next.selected = v,
            Configure::ButtonAppearance(v) => next.appearance = v,
            Configure::Corner(v) => next.corner = v,
            Configure::Value(v) => next.value = Some(v),
            _ => return None,
        };
        Some(Part::Button(next))
    }
    fn semantics(&self, cx: &Read<'_>, n: &mut nk_a11y::Node, _: &mut Vec<SemanticChild>) {
        n.states.checked = matches!(
            cx.role,
            Some(crate::Role::Toggle | crate::Role::Check | crate::Role::Radio)
        ) && self.selected;
    }
    fn body(&self, cx: &Build<'_>) -> Node {
        let b = &cx.look.tokens.button;
        let (font, y, x) = if self.small {
            (b.small.font, b.small.padding_y, b.small.padding_x)
        } else {
            (b.font, b.padding_y, b.padding_x)
        };
        let style = self.style.clone().unwrap_or(font.into());
        Node::text(cx.key("label"), self.label.clone(), style)
            .lines(1)
            .across(crate::Align::Center)
            .down(crate::Align::Center)
            .margin_px(y + b.border, x + b.border)
    }
    fn frame(&self, look: ComponentContext<'_>) -> FrameSpec {
        let b = &look.tokens.button;
        let height = if self.small {
            b.small_height()
        } else {
            b.min_height()
        };
        FrameSpec {
            least: (0., height),
        }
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
        let canvas = &mut *cx.canvas;
        let corner = cx.corner;

        // A content button (VIEW.md §13.2): the surface, its border, and the
        // surface's own hover and pressed tones; no glass, nothing for Hyalo.
        let b = &tokens.button;

        let appearance = self.colours(b, cx.read.is_glass());
        // Glass itself: all of it is Hyalo's, the default button's accent included. Only the
        // border that says a toggle is on is drawn here.
        if cx.read.is_glass() && !self.on() {
            return;
        }
        if self.at_rest_bare(interaction) {
            return;
        }
        let fill = (!cx.read.over_glass()).then(|| ink(self.fill(&cx.read)));
        let faded = |colour: nk_render::Color| {
            let a = if interaction.enabled {
                1.
            } else {
                b.disabled_opacity as f32
            };
            ink(colour.with_alpha(colour.components[3] * a))
        };
        let radius = corner.of(r[2], r[3], &tokens.radii);
        canvas.clip(rect(&visible));
        // Each tone replaces the rest one, as the stylesheet's do.
        if let Some(fill) = fill {
            canvas.rounded_rect(rect(&r), radius, fill);
        }
        if b.border > 0. && !self.flat() {
            canvas.rounded_ring(
                rect(&r),
                radius,
                b.border,
                faded(appearance.map_or(b.border_color, |a| a.border)),
            );
        }
        canvas.pop_clip();
    }
}
