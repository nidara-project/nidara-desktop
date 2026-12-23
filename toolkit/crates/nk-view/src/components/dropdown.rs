// SPDX-License-Identifier: LGPL-3.0-or-later
use super::*;
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Dropdown {
    pub options: Vec<String>,
    pub chosen: usize,
    #[serde(default)]
    pub reserve_widest: bool,
    /// Each option's glyph (an `nd-` name), before its name in the list; empty for none.
    #[serde(default)]
    pub icons: Vec<String>,
    /// The form that lies over content (`nk::DropDown::floating`): a glass capsule, and the
    /// chosen option's glyph on a disc at its end in place of the arrow.
    #[serde(default)]
    pub floating: bool,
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
    fn ask(&self, cx: &mut Input<'_>) {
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
    fn open(&self, state: Option<&dyn Any>) -> bool {
        state
            .and_then(|s| s.downcast_ref::<State>())
            .is_some_and(|s| s.expanded)
    }
    fn row_width_limit(&self, available: f64) -> f64 {
        // Leave at least half the usable line for the setting's title.
        available / 2.
    }
    fn focus_outline(&self, cx: &Read<'_>) -> Option<FocusOutline> {
        let r = self.silhouette(cx);
        Some(FocusOutline::rounded(
            r,
            self.corner().of(r[2], r[3], &cx.look.tokens.radii),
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
        if self.floating {
            let arrow = &cx.look.tokens.dropdown.trigger.arrow;
            capsule(cx, label, room, self.icons.get(chosen).unwrap_or(arrow))
        } else {
            trigger(cx, label, room)
        }
    }
    fn frame(&self, look: ComponentContext<'_>) -> FrameSpec {
        if self.floating {
            return FrameSpec {
                least: (0., look.tokens.dropdown.floating.height()),
            };
        }
        let (_, _, height) = look.tokens.dropdown.trigger.inset();
        FrameSpec {
            least: (0., height),
        }
    }
    fn ink(&self, look: ComponentContext<'_>, _i: Interaction, glyph: bool) -> Option<Color> {
        let t = &look.tokens.dropdown.trigger;
        Some(if glyph && !self.floating {
            t.arrow_color
        } else {
            t.text
        })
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
        let list = options_list(
            cx.look,
            &self.options,
            &self.icons,
            Some(self.current(cx.state)),
            |n| n == self.current(cx.state),
        );
        let gap = if self.floating {
            crate::popup_menu::GAP
        } else {
            0.
        };
        Some(ListSpec { gap, ..list })
    }
    fn semantics(&self, cx: &Read<'_>, n: &mut nk_a11y::Node, children: &mut Vec<SemanticChild>) {
        n.states.expandable = true;
        n.states.expanded = self.open(cx.state);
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
        if self.floating {
            Corner::Pill
        } else {
            TRIGGER_CORNER
        }
    }
    fn glass(&self, cx: &Read<'_>) -> Glass {
        if self.floating && cx.is_glass() {
            let washes = &cx.look.tokens.washes;
            return super::button::answer(cx, washes.hover, washes.press);
        }
        trigger_glass(cx)
    }
    fn paint(&self, cx: &mut Paint<'_>, phase: PaintPhase) {
        if phase != PaintPhase::Under {
            return;
        }
        trigger_fill(cx);
        if self.floating {
            disc(cx);
        }
    }
}

/// What a drop-down shows closed, and a popover button with a label: the text and the arrow.
/// `room`: the texts it keeps width for.
pub(super) fn trigger(cx: &Build<'_>, label: String, room: Vec<String>) -> Node {
    let t = &cx.look.tokens.dropdown.trigger;
    let (horizontal, vertical, _) = t.inset();
    Node::row(
        cx.key("inside"),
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

/// The floating form closed: the chosen option, then its glyph in the middle of the disc.
fn capsule(cx: &Build<'_>, label: String, room: Vec<String>, glyph: &str) -> Node {
    let t = &cx.look.tokens.dropdown.trigger;
    let f = &cx.look.tokens.dropdown.floating;
    let around = ((f.disc - f.icon_size) / 2.).max(0.);
    Node::row(
        cx.key("inside"),
        vec![
            Node::text(
                cx.key("label"),
                label,
                cx.look.types.style(t.font.0, t.font.1),
            )
            .room(room)
            .lines(1)
            .grow(),
            Node::icon(cx.key("glyph"), glyph, f.icon_size).margin_resolved(
                0.,
                0.,
                0.,
                f.gap + around,
            ),
        ],
    )
    .align(crate::Align::Center)
    // As tall as the capsule: the glyph is centred in it, not in the label's line.
    .height(f.height())
    .margin_resolved(0., f.inset + around, 0., f.label_margin)
}
/// The disc behind that glyph.
fn disc(cx: &mut Paint<'_>) {
    let f = &cx.look.tokens.dropdown.floating;
    let key = cx.read.key("glyph");
    let Some(g) = cx.read.placed.iter().find(|p| p.key == key).map(|p| p.rect) else {
        return;
    };
    let share = if cx.interaction.enabled {
        1.
    } else {
        cx.look.tokens.dropdown.trigger.disabled_opacity as f32
    };
    let fill = cx.ink(f.disc_color.with_alpha(f.disc_color.components[3] * share));
    let (x, y) = (g[0] + g[2] / 2., g[1] + g[3] / 2.);
    cx.canvas.clip(rect(&cx.visible));
    cx.canvas.rounded_rect(
        rect(&[x - f.disc / 2., y - f.disc / 2., f.disc, f.disc]),
        f.disc / 2.,
        fill,
    );
    cx.canvas.pop_clip();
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
    super::menu_row::filled(priority, trigger_colour(cx))
}
/// Off glass, drawn behind it.
pub(super) fn trigger_fill(cx: &mut Paint<'_>) {
    if cx.read.over_glass() {
        return;
    }
    let fill = cx.ink(trigger_colour(&cx.read));
    // To its edges, as tall as the button beside it.
    let r = cx.rect;
    cx.canvas.clip(rect(&cx.visible));
    let radius = cx.corner.of(r[2], r[3], &cx.look.tokens.radii);
    cx.canvas.rounded_rect(rect(&r), radius, fill);
    cx.canvas.pop_clip();
}

/// The list a drop-down, a combo box or a menu button opens: a row for each of `options`,
/// after its glyph in `icons` when it has one, the `ticked` ones marked; `selected` is the one lit first from the keyboard.
/// The host puts it under its owner and answers with `Request::Set(Value::Index(n))`.
pub(crate) fn options_list(
    look: ComponentContext<'_>,
    options: &[String],
    icons: &[String],
    selected: Option<usize>,
    ticked: impl Fn(usize) -> bool,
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
            let row = Node::menu_row(format!("menu/row/{n}"), name.clone(), "choose", ticked(n));
            match icons.get(n) {
                Some(icon) => row.row_icon(icon),
                None => row,
            }
        })
        .collect();
    ListSpec {
        node: Node::scroll("menu/scroll", Node::column("menu/rows", rows)),
        items,
        selected: selected.unwrap_or(0),
        scroll: "menu/scroll".into(),
        gap: 0.,
        edge: m.edge(),
        radius: m.radius,
        border: m.border,
        border_color: m.border_color,
        background: m.background,
    }
}
