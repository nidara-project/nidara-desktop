// SPDX-License-Identifier: LGPL-3.0-or-later
//! A button with a glyph that opens a popover (`Gtk.MenuButton` with a `Gtk.Popover`,
//! AppKit's button showing an `NSPopover`, VIEW.md §28): the controls it holds (a slider, a
//! switch, buttons) are the app's, laid out in the popover and reporting to the app as its
//! own controls do. Its window opens the popover pointing at it; a press on it again, outside
//! the popover, or Escape closes it. It reports nothing itself.
use super::*;
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PopoverButton {
    /// What it shows beside its arrow, as a drop-down does; None: the glyph alone.
    #[serde(default)]
    pub label: Option<String>,
    pub glyph: String,
    /// What a reader calls the popover.
    pub title: String,
    /// What the popover holds: the app's view, built again with the page.
    pub content: Node,
}
#[derive(Default)]
struct State {
    expanded: bool,
}
impl PopoverButton {
    fn ask(&self, cx: &mut Input<'_>) {
        let Some(read) = cx.context else {
            return;
        };
        cx.effects.host.push(HostRequest::OpenPopover {
            owner: read.key.clone(),
        });
        cx.effects.handled = true;
    }
}
impl Component for PopoverButton {
    fn open(&self, state: Option<&dyn Any>) -> bool {
        state
            .and_then(|s| s.downcast_ref::<State>())
            .is_some_and(|s| s.expanded)
    }
    fn body(&self, cx: &Build<'_>) -> Node {
        match &self.label {
            Some(label) => super::dropdown::trigger(cx, label.clone(), Vec::new()),
            None => super::menu_button::trigger_glyph(cx, &self.glyph),
        }
    }
    fn frame(&self, look: ComponentContext<'_>) -> FrameSpec {
        let (_, _, side) = look.tokens.dropdown.trigger.inset();
        FrameSpec {
            least: (if self.label.is_some() { 0. } else { side }, side),
        }
    }
    fn ink(&self, look: ComponentContext<'_>, _: Interaction, glyph: bool) -> Option<Color> {
        let t = &look.tokens.dropdown.trigger;
        self.label
            .is_some()
            .then_some(if glyph { t.arrow_color } else { t.text })
    }
    fn glass(&self, cx: &Read<'_>) -> Glass {
        if self.label.is_none() {
            let washes = &cx.look.tokens.washes;
            return super::button::answer(cx, washes.hover, washes.press);
        }
        super::dropdown::trigger_glass(cx)
    }
    fn paint(&self, cx: &mut Paint<'_>, phase: PaintPhase) {
        if phase != PaintPhase::Under {
            return;
        }
        match self.label {
            Some(_) => super::dropdown::trigger_fill(cx),
            None => super::surface::paint_wash(cx),
        }
    }
    fn corner(&self) -> Corner {
        match self.label {
            Some(_) => super::dropdown::TRIGGER_CORNER,
            None => Corner::Pill,
        }
    }
    fn state(&self) -> Option<Box<dyn Any>> {
        Some(Box::<State>::default())
    }
    fn press_behavior(&self) -> Option<Press> {
        Some(Press)
    }
    fn activate(&self, cx: &mut Input<'_>) {
        self.ask(cx);
    }
    /// Up and Down open it too, as a combo box does; Enter and Space are `Press`'s.
    fn key(&self, cx: &mut Input<'_>, key: crate::KeyInput) {
        if matches!(key, crate::KeyInput::Up | crate::KeyInput::Down) {
            cx.effects.keyboard_focus = true;
            self.ask(cx);
        }
    }
    fn request(&self, cx: &mut Input<'_>, request: Request) {
        match request {
            Request::Activate => self.ask(cx),
            Request::Expanded(on) => {
                if let Some(s) = cx
                    .state
                    .as_deref_mut()
                    .and_then(|s| s.downcast_mut::<State>())
                {
                    s.expanded = on;
                }
                cx.effects.handled = true;
            }
            _ => {}
        }
    }
    fn popover(&self) -> Option<(String, Node)> {
        Some((self.title.clone(), self.content.clone()))
    }
    fn semantics(&self, cx: &Read<'_>, n: &mut nk_a11y::Node, _children: &mut Vec<SemanticChild>) {
        if let Some(label) = self.label.as_ref().filter(|_| n.description.is_empty()) {
            n.description = label.clone();
        }
        n.states.expandable = true;
        n.states.expanded = self.open(cx.state);
    }
}
