// SPDX-License-Identifier: LGPL-3.0-or-later
//! A button with a glyph that opens a list (`Gtk.MenuButton`): the power menu, a bar's
//! language. The host shows the list in a popup or on a lifted layer.
//! Choosing a row reports the button's action with that row's index, including repeated
//! choices. The button exposes commands and keeps no selection of its own. A row may carry the tick (`ticked`), for a menu that also shows what is
//! current (the language in use); or several rows may (`checks`), for a menu of things each
//! on or off (`Gtk.CheckButton` rows: large text, the screen reader), whose owner flips the
//! row it hears.
use super::*;
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MenuButton {
    pub glyph: String,
    pub options: Vec<String>,
    pub ticked: Option<usize>,
    /// Rows that are on, in a menu of things each on or off.
    #[serde(default)]
    pub checks: Vec<usize>,
}
#[derive(Default)]
struct State {
    expanded: bool,
}
impl MenuButton {
    /// Whether row `n` carries the tick.
    fn on(&self, n: usize) -> bool {
        self.ticked == Some(n) || self.checks.contains(&n)
    }
    fn open(&self, cx: &mut Input<'_>) {
        let Some(read) = cx.context else {
            return;
        };
        let read = Read {
            state: cx.state.as_deref(),
            ..read
        };
        if let Some(list) = self.list(&read) {
            cx.effects.host.push(HostRequest::OpenList {
                owner: read.key.clone(),
                list: Box::new(list),
            });
            cx.effects.handled = true;
        }
    }
}
pub(super) fn trigger_glyph(cx: &Build<'_>, glyph: &str) -> Node {
    let trigger = &cx.look.tokens.dropdown.trigger;
    let size = trigger.arrow_size.max(16.);
    let (_, _, height) = trigger.inset();
    let margin = ((height - size) / 2.).max(0.);
    Node::icon(cx.key("glyph"), glyph, size)
        .across(crate::Align::Center)
        .down(crate::Align::Center)
        .margin_px(margin, margin)
}

impl Component for MenuButton {
    fn body(&self, cx: &Build<'_>) -> Node {
        trigger_glyph(cx, &self.glyph)
    }
    fn frame(&self, look: ComponentContext<'_>) -> FrameSpec {
        let (_, _, side) = look.tokens.dropdown.trigger.inset();
        FrameSpec {
            least: (side, side),
        }
    }
    fn corner(&self) -> Corner {
        Corner::Pill
    }
    /// The hover and press of any icon button: Hyalo's on glass, painted off it.
    fn glass(&self, cx: &Read<'_>) -> Glass {
        let washes = &cx.look.tokens.washes;
        super::button::answer(cx, washes.hover, washes.press)
    }
    fn paint(&self, cx: &mut Paint<'_>, phase: PaintPhase) {
        if phase == PaintPhase::Under {
            super::surface::paint_wash(cx);
        }
    }
    fn state(&self) -> Option<Box<dyn Any>> {
        Some(Box::<State>::default())
    }
    fn value(&self, _state: Option<&dyn Any>) -> Option<Value> {
        self.ticked.map(Value::Index)
    }
    fn press_behavior(&self) -> Option<Press> {
        Some(Press)
    }
    fn activate(&self, cx: &mut Input<'_>) {
        self.open(cx);
    }
    /// Up and Down open it too, as a combo box does; Enter and Space are `Press`'s.
    fn key(&self, cx: &mut Input<'_>, key: crate::KeyInput) {
        if matches!(key, crate::KeyInput::Up | crate::KeyInput::Down) {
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
            Request::Set(Value::Index(n)) if n < self.options.len() => {
                cx.effects.handled = true;
                cx.effects.activate = true;
                cx.effects.value = Some(Value::Index(n));
            }
            _ => {}
        }
    }
    fn list(&self, cx: &Read<'_>) -> Option<ListSpec> {
        if self.options.is_empty() {
            return None;
        }
        let m = &cx.look.tokens.dropdown.menu;
        let items = self
            .options
            .iter()
            .enumerate()
            .map(|(n, name)| ListItem {
                key: format!("menu/row/{n}").into(),
                value: Value::Index(n),
                name: name.clone(),
            })
            .collect();
        let rows = self
            .options
            .iter()
            .enumerate()
            .map(|(n, name)| {
                Node::menu_row(format!("menu/row/{n}"), name.clone(), "choose", self.on(n))
            })
            .collect();
        Some(ListSpec {
            node: Node::scroll("menu/scroll", Node::column("menu/rows", rows)),
            items,
            selected: self.ticked.unwrap_or(0),
            scroll: "menu/scroll".into(),
            edge: m.edge(),
            radius: m.radius,
            border: m.border,
            border_color: m.border_color,
            background: m.background,
        })
    }
    fn semantics(&self, cx: &Read<'_>, n: &mut nk_a11y::Node, children: &mut Vec<SemanticChild>) {
        n.states.expandable = true;
        n.states.expanded = cx
            .state
            .and_then(|s| s.downcast_ref::<State>())
            .is_some_and(|s| s.expanded);
        for (index, name) in self.options.iter().enumerate() {
            let mut node = nk_a11y::Node::new(0, nk_a11y::Role::Option, name.clone());
            node.states.selected = self.ticked == Some(index);
            node.states.checked = self.checks.contains(&index);
            node.states.disabled = !cx.interaction.enabled;
            node.states.offscreen = true;
            node.actions = vec![nk_a11y::Action::Activate];
            children.push(SemanticChild {
                key: cx.key(&format!("option/{index}")),
                node,
                value: Some(Value::Index(index)),
                children: vec![],
            });
        }
    }
}
