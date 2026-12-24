// SPDX-License-Identifier: LGPL-3.0-or-later
//! The selected day handles calendar navigation. Press still owns activation.
use super::*;
use jiff::{ToSpan, civil::Date};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Day {
    button: Button,
    date: String,
    /// It can be chosen; else it only marks today in a month to look at.
    chooses: bool,
}
impl Day {
    pub(crate) fn attach(node: &mut Node, date: Date, name: String, chooses: bool) {
        let Kind::Control(control) = &mut node.kind else {
            unreachable!("calendar button")
        };
        control.name = name;
        control.keys &= chooses;
        control.pointer &= chooses;
        let Part::Button(button) = *control.part.take().expect("calendar button") else {
            unreachable!("calendar button")
        };
        control.part = Some(Box::new(Part::CalendarDay(Self {
            button,
            date: date.to_string(),
            chooses,
        })));
    }
}
impl Component for Day {
    fn press_behavior(&self) -> Option<Press> {
        self.chooses.then_some(Press)
    }
    fn body(&self, cx: &Build<'_>) -> Node {
        // Two figures always fit: a cell keeps no more room round them than its border.
        let b = &cx.look.tokens.button;
        Node::text(
            cx.key("label"),
            self.button.label.clone(),
            self.button.style.clone().unwrap_or(b.font.into()),
        )
        .across(crate::Align::Center)
        .down(crate::Align::Center)
        .margin_px(b.padding_y + b.border, b.border)
    }
    fn frame(&self, look: ComponentContext<'_>) -> FrameSpec {
        let side = look.tokens.button.min_height();
        FrameSpec {
            least: (side, side),
        }
    }
    fn glass(&self, cx: &Read<'_>) -> Glass {
        if self.button.selected {
            return self.button.glass(cx);
        }
        let i = cx.interaction;
        if !cx.over_glass() || !i.enabled || !(i.hover || i.pressed) {
            return Glass::default();
        }
        let b = &cx.look.tokens.button;
        super::menu_row::filled(1, if i.pressed { b.pressed } else { b.hover })
    }
    fn paint(&self, cx: &mut Paint<'_>, phase: PaintPhase) {
        // A month is read as a table of numbers: only the chosen day is filled, and another
        // one while the pointer is on it.
        if self.button.selected {
            return self.button.paint(cx, phase);
        }
        let i = cx.interaction;
        if phase == PaintPhase::Under
            && !cx.read.over_glass()
            && i.enabled
            && (i.hover || i.pressed)
        {
            let b = &cx.look.tokens.button;
            let radius = cx.corner.of(cx.rect[2], cx.rect[3], &cx.look.tokens.radii);
            let fill = cx.ink(if i.pressed { b.pressed } else { b.hover });
            cx.canvas.rounded_rect(rect(&cx.rect), radius, fill);
        }
    }
    fn ink(
        &self,
        look: ComponentContext<'_>,
        interaction: Interaction,
        glyph: bool,
    ) -> Option<Color> {
        self.button.ink(look, interaction, glyph)
    }
    fn selected(&self) -> bool {
        self.button.selected
    }
    fn corner(&self) -> Corner {
        self.button.corner
    }
    fn semantics(&self, cx: &Read<'_>, n: &mut nk_a11y::Node, children: &mut Vec<SemanticChild>) {
        self.button.semantics(cx, n, children);
        if !self.chooses {
            // A number like the others, that says which day it is.
            n.role = nk_a11y::Role::Label;
            n.actions.clear();
            n.states.checked = false;
        }
    }
    fn value(&self, _: Option<&dyn Any>) -> Option<Value> {
        Some(Value::Text(self.date.clone()))
    }
    fn key(&self, cx: &mut Input<'_>, key: crate::KeyInput) {
        use crate::KeyInput::*;
        let Ok(date) = self.date.parse::<Date>() else {
            return;
        };
        let next = match key {
            Left => date.checked_sub(1.day()),
            Right => date.checked_add(1.day()),
            Up => date.checked_sub(1.week()),
            Down => date.checked_add(1.week()),
            PageUp => date.checked_sub(1.month()),
            PageDown => date.checked_add(1.month()),
            LineStart => Ok(date.first_of_month()),
            LineEnd => Ok(date.last_of_month()),
            _ => return,
        };
        cx.effects.handled = true;
        cx.effects.keyboard_focus = true;
        if let Ok(next) = next
            && next != date
        {
            cx.effects.value = Some(Value::Text(next.to_string()));
            cx.effects.activate = true;
        }
    }
}
