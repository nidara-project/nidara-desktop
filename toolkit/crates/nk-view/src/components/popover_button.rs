// SPDX-License-Identifier: LGPL-3.0-or-later
//! A button with a glyph that opens a popover (`Gtk.MenuButton` with a `Gtk.Popover`,
//! AppKit's button showing an `NSPopover`, VIEW.md §28): the controls it holds (a slider, a
//! switch, buttons) are the app's, laid out in the popover and reporting to the app as its
//! own controls do. Its window opens the popover pointing at it; a press on it again, outside
//! the popover, or Escape closes it. It reports nothing itself.
use super::*;
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PopoverButton {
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
    fn open(&self, cx: &mut Input<'_>) {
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
    fn body(&self, cx: &Build<'_>) -> Node {
        let t = &cx.look.tokens.dropdown.trigger;
        Node::icon(cx.key("glyph"), self.glyph.clone(), t.arrow_size.max(16.))
    }
    fn frame(&self, look: ComponentLook<'_>) -> FrameSpec {
        // Square, as a menu button: the trigger's height, the glyph in its middle.
        let (_, _, h) = look.tokens.dropdown.trigger.inset();
        let side = (h - look.tokens.dropdown.trigger.arrow_size.max(16.)) / 2.;
        FrameSpec {
            inset: (side.max(0.), side.max(0.)),
            least: (h, h),
            body: BodyPlacement::NaturalCentered,
        }
    }
    fn corner(&self) -> Corner {
        Corner::Pill
    }
    fn state(&self) -> Option<Box<dyn Any>> {
        Some(Box::<State>::default())
    }
    fn release(&self, cx: &mut Input<'_>, _at: (f64, f64)) {
        self.open(cx);
    }
    fn key(&self, cx: &mut Input<'_>, key: crate::KeyInput) {
        if matches!(
            key,
            crate::KeyInput::Activate | crate::KeyInput::Up | crate::KeyInput::Down
        ) {
            cx.effects.keyboard_focus = true;
            self.open(cx);
        }
    }
    fn request(&self, cx: &mut Input<'_>, request: Request) {
        match request {
            Request::Activate => self.open(cx),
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
        n.states.expandable = true;
        n.states.expanded = cx
            .state
            .and_then(|s| s.downcast_ref::<State>())
            .is_some_and(|s| s.expanded);
    }
}
