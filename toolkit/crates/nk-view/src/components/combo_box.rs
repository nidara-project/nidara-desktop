// SPDX-License-Identifier: LGPL-3.0-or-later
//! A text field that also offers texts to choose from (`nk::ComboBox`; GTK's combo box with an
//! entry, AppKit's `NSComboBox`, SwiftUI's `TextField` with suggestions). One field and one Tab
//! stop: anything may be typed, and Down or the arrow inside it opens the list of what it
//! offers, the same list a drop-down opens; a choice becomes its text. Every text is reported
//! as it changes, typed or chosen. A reader hears a text input that opens, its offers as
//! options.
use super::*;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ComboBox {
    pub field: EditableField,
    pub name: String,
    pub changed: String,
    /// What a reader calls the arrow (the app's own words).
    pub open_name: String,
    pub disabled: bool,
}
impl ComboBox {
    pub(crate) fn node(self, key: impl Into<Key>) -> Node {
        Node::drawing(key, Part::Combo(self))
    }
}
impl Component for ComboBox {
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
        let mut field = self.field.clone();
        field.chrome = false;
        let input = field
            .node(cx.key("input"), self.name.clone(), self.changed.clone())
            .enabled(!self.disabled)
            .grow();
        let mut arrow = Node::control(
            cx.key("arrow"),
            self.open_name.clone(),
            "",
            Node::spacer(cx.key("arrow/body")),
        )
        .enabled(!self.disabled)
        .pointer_only();
        if let Kind::Control(c) = &mut arrow.kind {
            c.part = Some(Box::new(Part::ComboArrow(ComboArrow {
                owner: cx.key("input"),
            })));
        }
        Node::row(cx.key("body"), vec![input, arrow])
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

/// A combo box's arrow: the pointer's way to open its list, which its input owns. Not a Tab
/// stop: Down in the field opens the same list.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ComboArrow {
    pub owner: Key,
}
impl Component for ComboArrow {
    fn silhouette(&self, cx: &Read<'_>) -> Rect {
        super::search::round_wash(cx)
    }
    fn body(&self, cx: &Build<'_>) -> Node {
        let t = &cx.look.tokens.dropdown.trigger;
        super::search::round_wash_body(
            cx,
            Node::icon(cx.key("glyph"), t.arrow.clone(), t.arrow_size).ink(crate::Ink::Dim),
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
            request: Request::Activate,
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
