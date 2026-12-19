// SPDX-License-Identifier: LGPL-3.0-or-later
//! A number in a range, typed or stepped (`Gtk.SpinButton`, AppKit's `NSTextField` with an
//! `NSStepper`, SwiftUI's `Stepper`). One field: its input takes a sign, digits and a point,
//! Up and Down step it, Page Up and Page Down by ten steps, Ctrl+Home and Ctrl+End go to its
//! ends; the − and + inside it step it by the pointer. A reader hears one spin button with
//! its value. Every new number is reported at once, clamped to the range.
use super::*;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct NumberField {
    pub field: EditableField,
    pub name: String,
    pub changed: String,
    pub value: f64,
    pub decrease: String,
    pub increase: String,
    pub disabled: bool,
}
impl NumberField {
    pub(crate) fn node(self, key: impl Into<Key>) -> Node {
        Node::drawing(key, Part::Number(self))
    }
    fn spec(&self) -> NumberSpec {
        self.field
            .number
            .expect("a number field's input holds a number")
    }
    fn stepper(&self, cx: &Build<'_>, part: &str, by: i32, name: &str, live: bool) -> Node {
        let mut n = Node::control(
            cx.key(part),
            name.to_owned(),
            "",
            Node::spacer(cx.key(&format!("{part}/body"))),
        )
        .enabled(live && !self.disabled)
        .pointer_only();
        if let Kind::Control(c) = &mut n.kind {
            c.part = Some(Box::new(Part::NumberStep(NumberStep {
                owner: cx.key("input"),
                by,
                enabled: live && !self.disabled,
            })));
        }
        n
    }
}
impl Component for NumberField {
    fn editor_radius(&self, look: ComponentContext<'_>, bounds: Rect) -> Option<f64> {
        Some(super::editable::form_radius(look, bounds))
    }
    fn corner(&self) -> Corner {
        super::editable::FORM_CORNER
    }
    fn contains_controls(&self) -> bool {
        true
    }
    fn body(&self, cx: &Build<'_>) -> Node {
        let t = &cx.look.tokens.entry;
        let spec = self.spec();
        let mut field = self.field.clone();
        field.chrome = false;
        field.text = spec.format(spec.clamp(self.value));
        let input = field
            .node(cx.key("input"), self.name.clone(), self.changed.clone())
            .enabled(!self.disabled)
            .grow();
        let v = spec.clamp(self.value);
        Node::row(
            cx.key("body"),
            vec![
                input,
                self.stepper(
                    cx,
                    "decrease",
                    -1,
                    &self.decrease,
                    v > spec.min.min(spec.max),
                ),
                self.stepper(
                    cx,
                    "increase",
                    1,
                    &self.increase,
                    v < spec.max.max(spec.min),
                ),
            ],
        )
        .align(crate::Align::Center)
        .down(crate::Align::Center)
        .margin_px(t.border, t.padding_x + t.border)
    }
    fn frame(&self, look: ComponentContext<'_>) -> FrameSpec {
        FrameSpec {
            least: (0., look.tokens.entry.min_height),
        }
    }
    fn paint(&self, cx: &mut Paint<'_>, phase: PaintPhase) {
        if phase == PaintPhase::Under {
            super::editable::chrome(cx);
        }
    }
}

/// The − or the + of a number field: `by` steps to its input.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct NumberStep {
    pub owner: Key,
    pub by: i32,
    pub enabled: bool,
}
impl Component for NumberStep {
    fn silhouette(&self, cx: &Read<'_>) -> Rect {
        super::search::round_wash(cx)
    }
    fn body(&self, cx: &Build<'_>) -> Node {
        let t = &cx.look.tokens.entry;
        let glyph = if self.by < 0 {
            t.decrease_icon.clone()
        } else {
            t.increase_icon.clone()
        };
        super::search::round_wash_body(
            cx,
            Node::icon(cx.key("glyph"), glyph, t.icon_size).ink(if self.enabled {
                crate::Ink::Dim
            } else {
                crate::Ink::Disabled
            }),
        )
    }
    fn frame(&self, look: ComponentContext<'_>) -> FrameSpec {
        super::search::round_wash_frame(look)
    }
    fn press_behavior(&self) -> Option<Press> {
        Some(Press)
    }
    fn activate(&self, cx: &mut Input<'_>) {
        cx.effects.handled = true;
        cx.effects.host.push(HostRequest::Respond {
            owner: self.owner.clone(),
            request: Request::Step(self.by),
        });
    }
    fn paint(&self, cx: &mut Paint<'_>, phase: PaintPhase) {
        if phase != PaintPhase::Under {
            return;
        }
        let r = super::search::round_wash(&cx.read);
        if cx.interaction.enabled && (cx.interaction.hover || cx.interaction.pressed) {
            cx.canvas
                .rounded_rect(rect(&r), r[3] / 2., cx.ink(cx.look.tokens.button.hover));
        }
    }
}
