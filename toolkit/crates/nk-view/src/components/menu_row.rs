// SPDX-License-Identifier: LGPL-3.0-or-later
use super::*;
/// What a menu row is: an option of a dropdown's list, or a row of a menu of commands
/// (`nk::PopupMenu`): a command, a command that is on or off, or one choice of several.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum RowMark {
    /// An option of an owner's list; `selected` is the one chosen, and carries the tick.
    #[default]
    Option,
    /// A command.
    Action,
    /// A command that is on or off (`selected`): the tick when on.
    Check,
    /// One choice of several (`selected`: it is the one in use): a dot when it is.
    Radio,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MenuRow {
    pub label: String,
    pub selected: bool,
    #[serde(default)]
    pub mark: RowMark,
    /// A glyph before the label (an `nd-` name).
    #[serde(default)]
    pub icon: Option<String>,
}
impl MenuRow {
    fn lit(&self, cx: &Read<'_>) -> bool {
        let i = cx.interaction;
        i.enabled && (i.hover || i.focus_ring || i.pressed)
    }
}
/// A lit row's corner: `dropdown.menu`'s `rowRadius`.
pub const ROW_CORNER: crate::Corner = crate::Corner::Token(crate::Radius::Sm);
/// The colour of a lit row of a menu, darker while pressed.
pub fn lit_fill(m: &crate::MenuStyle, i: Interaction) -> Color {
    let mut fill = m.accent;
    if i.pressed {
        for v in &mut fill.components[..3] {
            *v *= 1. - m.pressed_black as f32;
        }
    }
    fill
}
/// A fill of what lies on glass: this very colour, drawn by Hyalo as part of the glass.
pub fn filled(priority: u8, fill: Color) -> Glass {
    Glass {
        solid: true,
        ..tinted(priority, fill)
    }
}
/// A piece that is glass itself, in a colour: its glass is tinted with it.
pub(super) fn tinted(priority: u8, fill: Color) -> Glass {
    Glass {
        lit: Some((priority, fill.components.map(f64::from))),
        solid: false,
    }
}
impl Component for MenuRow {
    fn focus_outline(&self, _cx: &Read<'_>) -> Option<FocusOutline> {
        None
    }

    fn body(&self, cx: &Build<'_>) -> Node {
        let m = &cx.look.tokens.dropdown.menu;
        let (x, y, _) = m.row_inset();
        let mut inside = Vec::new();
        if let Some(icon) = &self.icon {
            inside.push(
                Node::icon(cx.key("icon"), icon.clone(), m.icon_size)
                    .margin_resolved(0., m.icon_gap, 0., 0.),
            );
        }
        inside.extend([
            Node::text(
                cx.key("label"),
                self.label.clone(),
                cx.look.types.style(m.font.0, m.font.1),
            )
            .grow(),
            Node::spacer(cx.key("gap")).width(m.check_gap),
            Node::slot(cx.key("tick"), m.check_size),
        ]);
        Node::row(cx.key("inside"), inside)
            .align(crate::Align::Center)
            .down(crate::Align::Center)
            .margin_px(y, x)
    }
    fn frame(&self, look: ComponentContext<'_>) -> FrameSpec {
        FrameSpec {
            least: (0., look.tokens.dropdown.menu.row_inset().2),
        }
    }
    fn selected(&self) -> bool {
        // Only a chosen option is marked: a check or radio row that is on is not lit, so a
        // separator next to it stays.
        self.selected && self.mark == RowMark::Option
    }
    fn semantics(&self, _cx: &Read<'_>, n: &mut nk_a11y::Node, _: &mut Vec<SemanticChild>) {
        n.role = match self.mark {
            RowMark::Option => n.role,
            RowMark::Action => nk_a11y::Role::MenuItem,
            RowMark::Check => nk_a11y::Role::CheckMenuItem,
            RowMark::Radio => nk_a11y::Role::RadioMenuItem,
        };
        n.states.checked = self.mark != RowMark::Option && self.selected;
    }
    fn ink(&self, look: ComponentContext<'_>, i: Interaction, _glyph: bool) -> Option<Color> {
        let m = &look.tokens.dropdown.menu;
        Some(if !i.enabled {
            look.tokens.look.disabled
        } else if i.hover || i.focus_ring || i.pressed {
            m.accent_text
        } else {
            m.text
        })
    }
    fn glass(&self, cx: &Read<'_>) -> Glass {
        if !cx.over_glass() || !self.lit(cx) {
            return Glass::default();
        }
        filled(0, lit_fill(&cx.look.tokens.dropdown.menu, cx.interaction))
    }
    fn corner(&self) -> crate::Corner {
        ROW_CORNER
    }
    fn paint(&self, cx: &mut Paint<'_>, phase: PaintPhase) {
        if phase != PaintPhase::Under {
            return;
        }
        let m = &cx.look.tokens.dropdown.menu;
        let lit = self.lit(&cx.read);
        if lit && !cx.read.over_glass() {
            let bg = lit_fill(m, cx.interaction);
            cx.canvas.clip(rect(&cx.visible));
            cx.canvas
                .rounded_rect(rect(&cx.rect), m.row_radius, cx.ink(bg));
            cx.canvas.pop_clip();
        }
        if self.selected
            && let Some(t) = cx
                .read
                .placed
                .iter()
                .find(|p| p.key == cx.read.key("tick"))
                .map(|p| p.rect)
        {
            let side = t[2].min(t[3]);
            let (x, y) = (t[0] + (t[2] - side) / 2., t[1] + (t[3] - side) / 2.);
            let at = |u: f64, v: f64| (x + u * side / 24., y + v * side / 24.);
            let tick = if lit {
                m.accent_text
            } else if cx.interaction.enabled {
                m.text
            } else {
                cx.look.tokens.look.disabled
            };
            cx.canvas.clip(rect(&cx.visible));
            if self.mark == RowMark::Radio {
                // GTK's radio menu item: a dot, half the tick's size, where the tick goes.
                let d = side / 2.;
                cx.canvas.rounded_rect(
                    nk_text::Rect {
                        x: (x + (side - d) / 2.) as f32,
                        y: (y + (side - d) / 2.) as f32,
                        width: d as f32,
                        height: d as f32,
                    },
                    d / 2.,
                    cx.ink(tick),
                );
            } else {
                cx.canvas.polyline(
                    &[at(4., 12.), at(9., 17.), at(20., 6.)],
                    m.check_stroke * side / 24.,
                    cx.ink(tick),
                );
            }
            cx.canvas.pop_clip();
        }
    }
}
