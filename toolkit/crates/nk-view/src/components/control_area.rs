// SPDX-License-Identifier: LGPL-3.0-or-later
//! A control area (`nk::ControlArea`): a control with no look of its own, placed over a
//! drawing the app paints (a dock's icon, a map's pin, a chart's bar), so the keyboard and a
//! reader reach what the drawing shows. A button heard by its name with its state as the
//! description, or, with a `range`, an adjuster heard as a slider. It paints nothing, lets the
//! pointer through to the drawing, whose app handles it, and draws no focus ring of the kit's:
//! the app shows the focus on its drawing (`nk::Shape::Ring`).
use super::*;

/// The value an adjusting area holds, as a slider does: what a reader hears and sets.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ControlRange {
    pub min: f64,
    pub max: f64,
    pub current: f64,
    pub step: f64,
    /// What the value says: "48 pixels".
    pub text: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ControlArea {
    pub name: String,
    pub description: String,
    /// False: a reader hears it unavailable and it does not activate.
    pub enabled: bool,
    pub range: Option<ControlRange>,
}

/// Whether the popup it opened is open (`Host::hold_for`).
#[derive(Default)]
struct AreaState {
    expanded: bool,
}

impl Component for ControlArea {
    fn body(&self, cx: &Build<'_>) -> Node {
        Node::spacer(cx.key("body"))
    }
    fn state(&self) -> Option<Box<dyn Any>> {
        Some(Box::<AreaState>::default())
    }
    fn request(&self, cx: &mut Input<'_>, request: Request) {
        match request {
            Request::Expanded(on) => {
                if let Some(s) = cx
                    .state
                    .as_deref_mut()
                    .and_then(|s| s.downcast_mut::<AreaState>())
                {
                    s.expanded = on;
                }
                cx.effects.handled = true;
            }
            // Activated as any pressable control is.
            Request::Activate => {
                if let Some(press) = self.press_behavior() {
                    press.key(cx, crate::KeyInput::Activate, |cx| self.activate(cx));
                }
            }
            _ => {}
        }
    }
    fn press_behavior(&self) -> Option<Press> {
        self.range.is_none().then_some(Press)
    }
    fn focus_outline(&self, _cx: &Read<'_>) -> Option<FocusOutline> {
        None
    }
    fn semantics(&self, cx: &Read<'_>, n: &mut nk_a11y::Node, _: &mut Vec<SemanticChild>) {
        // Heard expanded while a popup held for it is open, and never "collapsed" at rest:
        // where every area opens one (each of a dock's items has a menu), saying it of each
        // would be noise.
        n.states.expanded = cx
            .state
            .and_then(|s| s.downcast_ref::<AreaState>())
            .is_some_and(|s| s.expanded);
        n.states.expandable = n.states.expanded;
        if let Some(s) = &self.range {
            n.value = Some(nk_a11y::ValueInfo {
                min: s.min,
                max: s.max,
                current: s.current,
                step: s.step,
                text: s.text.clone(),
            });
            n.actions = vec![nk_a11y::Action::Focus, nk_a11y::Action::SetValue];
        }
    }
}

impl ControlArea {
    /// The area as a node, to place over its drawing (`Overlay::layer_in`). Enter and a
    /// reader's activation report `action`; a value a reader sets on one with a `range`
    /// arrives as `ReaderRequest::SetValue` on the node's id, for the app to clamp and apply.
    pub fn node(self, key: impl Into<Key>, action: impl Into<String>) -> Node {
        let role = if self.range.is_some() {
            crate::Role::Slider
        } else {
            crate::Role::Button
        };
        let key: Key = key.into();
        let body = Node::spacer(format!("{}/body", key.0));
        let mut n = Node::control(key, self.name.clone(), action, body).role(role);
        if let Kind::Control(c) = &mut n.kind {
            c.description = self.description.clone();
            c.enabled = self.enabled;
            c.pointer = false;
            c.part = Some(Box::new(Part::ControlArea(self)));
        }
        n
    }
}
