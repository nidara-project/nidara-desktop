// SPDX-License-Identifier: LGPL-3.0-or-later
use super::*;
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Dropdown {
    pub options: Vec<String>,
    pub chosen: usize,
    #[serde(default)]
    pub reserve_widest: bool,
}
#[derive(Default)]
struct State {
    set: Option<usize>,
    expanded: bool,
}
impl Dropdown {
    fn current(&self, state: Option<&dyn Any>) -> usize {
        state
            .and_then(|s| s.downcast_ref::<State>())
            .and_then(|s| s.set)
            .unwrap_or(self.chosen)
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
            cx.effects.activate = true;
            cx.effects.handled = true;
        }
    }
}
impl Component for Dropdown {
    fn row_width_limit(&self, available: f64) -> f64 {
        // Leave at least half the usable line for the setting's title.
        available / 2.
    }
    fn focus_outline(&self, cx: &Read<'_>) -> Option<FocusOutline> {
        Some(FocusOutline::rounded(
            self.silhouette(cx),
            cx.look.tokens.dropdown.trigger.radius,
        ))
    }
    fn body(&self, cx: &Build<'_>) -> Node {
        let chosen = self.chosen.min(self.options.len().saturating_sub(1));
        let label = self.options.get(chosen).cloned().unwrap_or_default();
        let room = if self.reserve_widest {
            self.options.clone()
        } else {
            Vec::new()
        };
        trigger(cx, label, room)
    }
    fn frame(&self, look: ComponentContext<'_>) -> FrameSpec {
        let (_, _, height) = look.tokens.dropdown.trigger.inset();
        FrameSpec {
            least: (0., height),
        }
    }
    fn ink(&self, look: ComponentContext<'_>, _i: Interaction, glyph: bool) -> Option<Color> {
        let t = &look.tokens.dropdown.trigger;
        Some(if glyph { t.arrow_color } else { t.text })
    }
    fn state(&self) -> Option<Box<dyn Any>> {
        Some(Box::<State>::default())
    }
    fn reconcile(&self, state: Option<&mut dyn Any>) {
        if let Some(s) = state.and_then(|s| s.downcast_mut::<State>()) {
            s.set = None;
        }
    }
    fn value(&self, state: Option<&dyn Any>) -> Option<Value> {
        Some(Value::Index(self.current(state)))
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
                let before = self.current(cx.state.as_deref());
                if let Some(s) = cx
                    .state
                    .as_deref_mut()
                    .and_then(|s| s.downcast_mut::<State>())
                {
                    s.set = Some(n);
                }
                cx.effects.handled = true;
                cx.effects.activate = before != n;
                cx.effects.value = Some(Value::Index(n));
                cx.effects.redraw = before != n;
            }
            _ => {}
        }
    }
    fn list(&self, cx: &Read<'_>) -> Option<ListSpec> {
        if self.options.is_empty() {
            return None;
        }
        Some(options_list(
            cx.look,
            &self.options,
            Some(self.current(cx.state)),
        ))
    }
    fn semantics(&self, cx: &Read<'_>, n: &mut nk_a11y::Node, children: &mut Vec<SemanticChild>) {
        n.states.expandable = true;
        n.states.expanded = cx
            .state
            .and_then(|s| s.downcast_ref::<State>())
            .is_some_and(|s| s.expanded);
        let chosen = self.current(cx.state);
        for (index, name) in self.options.iter().enumerate() {
            let mut node = nk_a11y::Node::new(0, nk_a11y::Role::Option, name.clone());
            node.states.selected = chosen == index;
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
    fn corner(&self) -> Corner {
        TRIGGER_CORNER
    }
    fn glass(&self, cx: &Read<'_>) -> Glass {
        trigger_glass(cx)
    }
    fn paint(&self, cx: &mut Paint<'_>, phase: PaintPhase) {
        if phase == PaintPhase::Under {
            trigger_fill(cx);
        }
    }
}

/// What a drop-down shows closed, and a popover button with a label: the text and the arrow.
/// `room`: the texts it keeps width for.
pub(super) fn trigger(cx: &Build<'_>, label: String, room: Vec<String>) -> Node {
    let t = &cx.look.tokens.dropdown.trigger;
    let (horizontal, vertical, _) = t.inset();
    Node::row(
        cx.key("row"),
        vec![
            Node::spacer(cx.key("margin")).width(t.label_margin),
            Node::text(
                cx.key("label"),
                label,
                cx.look.types.style(t.font.0, t.font.1),
            )
            .room(room)
            .lines(1)
            .grow(),
            Node::spacer(cx.key("gap")).width(t.arrow_gap),
            Node::icon(cx.key("arrow"), t.arrow.clone(), t.arrow_size).ink(crate::Ink::Dim),
        ],
    )
    .align(crate::Align::Center)
    .down(crate::Align::Center)
    .margin_px(vertical, horizontal)
}

/// The corner of a trigger's field: `dropdown.trigger`'s `radius`.
pub(super) const TRIGGER_CORNER: Corner = Corner::Token(crate::Radius::Sm);
/// The fill of the field behind it, as it answers the pointer.
fn trigger_colour(cx: &Read<'_>) -> Color {
    let t = &cx.look.tokens.dropdown.trigger;
    let i = cx.interaction;
    let fill = if i.enabled && i.pressed {
        t.pressed
    } else if i.enabled && i.hover {
        t.hover
    } else {
        t.background
    };
    let a = if i.enabled {
        1.
    } else {
        t.disabled_opacity as f32
    };
    fill.with_alpha(fill.components[3] * a)
}
/// That field on glass: a glass of its colour, asked of Hyalo.
pub(super) fn trigger_glass(cx: &Read<'_>) -> Glass {
    if !cx.over_glass() {
        return Glass::default();
    }
    let i = cx.interaction;
    let priority = if i.pressed || i.hover { 1 } else { 3 };
    super::menu_row::tinted(priority, trigger_colour(cx))
}
/// Off glass, drawn behind it.
pub(super) fn trigger_fill(cx: &mut Paint<'_>) {
    if cx.read.over_glass() {
        return;
    }
    let t = &cx.look.tokens.dropdown.trigger;
    let fill = cx.ink(trigger_colour(&cx.read));
    let (r, b) = (cx.rect, t.border);
    let inner = [
        r[0] + b,
        r[1] + b,
        (r[2] - 2. * b).max(0.),
        (r[3] - 2. * b).max(0.),
    ];
    cx.canvas.clip(rect(&cx.visible));
    cx.canvas
        .rounded_rect(rect(&inner), (t.radius - b).max(0.), fill);
    cx.canvas.pop_clip();
}

/// The list a drop-down or a combo box opens: a row for each of `options`, `selected` marked.
/// The host puts it under its owner and answers with `Request::Set(Value::Index(n))`.
pub(crate) fn options_list(
    look: ComponentContext<'_>,
    options: &[String],
    selected: Option<usize>,
) -> ListSpec {
    let m = &look.tokens.dropdown.menu;
    let items: Vec<_> = options
        .iter()
        .enumerate()
        .map(|(n, name)| ListItem {
            key: format!("menu/row/{n}").into(),
            value: Value::Index(n),
            name: name.clone(),
        })
        .collect();
    let rows = options
        .iter()
        .enumerate()
        .map(|(n, name)| {
            Node::menu_row(
                format!("menu/row/{n}"),
                name.clone(),
                "choose",
                Some(n) == selected,
            )
        })
        .collect();
    ListSpec {
        node: Node::scroll("menu/scroll", Node::column("menu/rows", rows)),
        items,
        selected: selected.unwrap_or(0),
        scroll: "menu/scroll".into(),
        edge: m.edge(),
        radius: m.radius,
        border: m.border,
        border_color: m.border_color,
        background: m.background,
    }
}
