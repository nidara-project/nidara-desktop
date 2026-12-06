// SPDX-License-Identifier: LGPL-3.0-or-later
//! The tab strip of `nk::TabView` (`Adw.TabBar`, `Gtk.Notebook`'s tabs, VIEW.md §26): one tab
//! per page, the shown one filled, each with its title and, when the app closes tabs, a close
//! button. One focus stop: the arrows choose the tab beside, Home and End the first and the
//! last, Delete closes the chosen one. The app holds which tab shows and which tabs there are;
//! the strip reports a choice and a close with the tab's key.
use super::*;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TabSpec {
    pub key: Key,
    pub title: String,
    /// An `nd-` glyph before the title.
    pub icon: Option<String>,
    /// Whether it has a close button (when the strip has a close action).
    pub closable: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TabStrip {
    pub name: String,
    pub tabs: Vec<TabSpec>,
    pub selected: usize,
    pub choose: String,
    pub close: Option<String>,
    /// What a reader calls a close button, before the tab's title ("Close"): the app's text.
    pub close_label: String,
}

#[derive(Default)]
struct State {
    /// The tab under the pointer, and whether the pointer is on its close button.
    hover: Option<(usize, bool)>,
    /// The close button pressed, closed if released on it.
    armed: Option<usize>,
}

const DELETE: u32 = 0xffff;
const PAGE_UP: u32 = 0xff55;
const PAGE_DOWN: u32 = 0xff56;

impl TabStrip {
    fn closes(&self, i: usize) -> bool {
        self.close.is_some() && self.tabs.get(i).is_some_and(|t| t.closable)
    }
    /// The tab, and whether on its close button, at `at`.
    fn at(&self, cx: &Read<'_>, at: (f64, f64)) -> Option<(usize, bool)> {
        let inside =
            |r: Rect| at.0 >= r[0] && at.0 < r[0] + r[2] && at.1 >= r[1] && at.1 < r[1] + r[3];
        (0..self.tabs.len()).find_map(|i| {
            let tab = cx.part(&format!("tab/{i}"))?.rect;
            if !inside(tab) {
                return None;
            }
            let close = self.closes(i)
                && cx
                    .part(&format!("tab/{i}/close"))
                    .is_some_and(|p| inside(p.rect));
            Some((i, close))
        })
    }
    fn choose(&self, cx: &mut Input<'_>, i: usize) {
        cx.effects.handled = true;
        let Some(tab) = self.tabs.get(i) else {
            return;
        };
        if i == self.selected {
            return;
        }
        cx.effects.activate = true;
        cx.effects.redraw = true;
        cx.effects.action = Some(self.choose.clone());
        cx.effects.value = Some(Value::Text(tab.key.0.clone()));
    }
    fn close(&self, cx: &mut Input<'_>, i: usize) {
        cx.effects.handled = true;
        let (Some(action), true) = (&self.close, self.closes(i)) else {
            return;
        };
        cx.effects.activate = true;
        cx.effects.redraw = true;
        cx.effects.action = Some(action.clone());
        cx.effects.value = Some(Value::Text(self.tabs[i].key.0.clone()));
    }
    fn state<'a>(cx: &'a mut Input<'_>) -> Option<&'a mut State> {
        cx.state.as_deref_mut()?.downcast_mut::<State>()
    }
}

impl Component for TabStrip {
    fn body(&self, cx: &Build<'_>) -> Node {
        let style = cx.look.tokens.tabs;
        let text = cx
            .look
            .types
            .style(crate::Type::Body, crate::Weight::Medium);
        let tabs = self
            .tabs
            .iter()
            .enumerate()
            .map(|(i, tab)| {
                let key = cx.key(&format!("tab/{i}"));
                let mut parts = vec![];
                if let Some(icon) = &tab.icon {
                    parts.push(Node::icon(
                        format!("{}/icon", key.0),
                        icon.clone(),
                        style.close_glyph,
                    ));
                }
                parts.push(
                    Node::text(format!("{}/title", key.0), tab.title.clone(), text.clone())
                        .lines(1)
                        .ink(if i == self.selected {
                            crate::Ink::Primary
                        } else {
                            crate::Ink::Secondary
                        })
                        .grow(),
                );
                if self.closes(i) {
                    parts.push(
                        Node::row(
                            format!("{}/close", key.0),
                            vec![Node::icon(
                                format!("{}/close/glyph", key.0),
                                "nd-window-close",
                                style.close_glyph,
                            )],
                        )
                        .justify(crate::Justify::Center)
                        .align(crate::Align::Center)
                        .width(style.close)
                        .height(style.close),
                    );
                }
                Node::row(key, parts)
                    .gap(crate::Space::S1)
                    .align(crate::Align::Center)
                    .padding(crate::Padding::all(style.padding))
                    .height(style.height)
            })
            .collect();
        // An equal row: every tab gets the same share of the strip whatever its title
        // measures (`Adw.TabBar`'s `expand-tabs`), and is laid out at that share, so a title
        // takes the room its tab has and is cut only when that is short.
        Node::equal_row(cx.key("tabs"), tabs)
            .gap(style.gap)
            .align(crate::Align::Center)
            .height(style.height)
    }
    fn state(&self) -> Option<Box<dyn Any>> {
        Some(Box::new(State::default()))
    }
    fn pointer_motion(&self, cx: &mut Input<'_>, at: (f64, f64)) {
        let hover = cx.context.and_then(|read| self.at(&read, at));
        if let Some(s) = Self::state(cx)
            && s.hover != hover
        {
            s.hover = hover;
            cx.effects.redraw = true;
        }
    }
    fn pointer_leave(&self, cx: &mut Input<'_>) {
        if let Some(s) = Self::state(cx)
            && s.hover.is_some()
        {
            s.hover = None;
            cx.effects.redraw = true;
        }
    }
    fn press(&self, cx: &mut Input<'_>, at: (f64, f64)) {
        cx.effects.handled = true;
        cx.effects.focus = true;
        let hit = cx.context.and_then(|read| self.at(&read, at));
        match hit {
            Some((i, true)) => {
                if let Some(s) = Self::state(cx) {
                    s.armed = Some(i);
                }
                cx.effects.arm = true;
                cx.effects.redraw = true;
            }
            // A tab is chosen as it is pressed, as GTK's are.
            Some((i, false)) => self.choose(cx, i),
            None => {}
        }
    }
    fn release(&self, cx: &mut Input<'_>, at: (f64, f64)) {
        let armed = Self::state(cx).and_then(|s| s.armed.take());
        let hit = cx.context.and_then(|read| self.at(&read, at));
        if let Some(i) = armed {
            cx.effects.redraw = true;
            if hit == Some((i, true)) {
                self.close(cx, i);
            }
        }
    }
    fn key(&self, cx: &mut Input<'_>, key: crate::KeyInput) {
        use crate::KeyInput::*;
        let last = self.tabs.len().saturating_sub(1);
        let next = match key {
            Left | Up => self.selected.checked_sub(1),
            Right | Down => (self.selected < last).then_some(self.selected + 1),
            LineStart | Home => Some(0),
            LineEnd | End => Some(last),
            Activate => None,
            _ => return,
        };
        cx.effects.handled = true;
        cx.effects.keyboard_focus = true;
        if let Some(i) = next {
            self.choose(cx, i);
        }
    }
    fn key_event(&self, cx: &mut Input<'_>, key: &nk_wayland::Key) {
        match key.sym {
            DELETE if !key.ctrl && !key.alt && !key.shift => {
                self.close(cx, self.selected);
                cx.effects.keyboard_focus = true;
            }
            PAGE_UP | PAGE_DOWN if key.ctrl && !key.alt && !key.shift => {
                let i = if key.sym == PAGE_UP {
                    self.selected.checked_sub(1)
                } else {
                    (self.selected + 1 < self.tabs.len()).then_some(self.selected + 1)
                };
                cx.effects.handled = true;
                cx.effects.keyboard_focus = true;
                if let Some(i) = i {
                    self.choose(cx, i);
                }
            }
            _ => {}
        }
    }
    fn request(&self, cx: &mut Input<'_>, request: Request) {
        match request {
            Request::Set(Value::Tab(i)) => self.choose(cx, i),
            Request::Set(Value::CloseTab(i)) => self.close(cx, i),
            _ => cx.effects.handled = true,
        }
    }
    fn focus_outline(&self, cx: &Read<'_>) -> Option<FocusOutline> {
        let r = cx.part(&format!("tab/{}", self.selected))?.rect;
        Some(FocusOutline::rounded(
            r,
            cx.look.tokens.radii.px(crate::Radius::Sm),
        ))
    }
    fn paint(&self, cx: &mut Paint<'_>, phase: PaintPhase) {
        if phase != PaintPhase::Under {
            return;
        }
        let tokens = cx.look.tokens;
        let radius = tokens.radii.px(crate::Radius::Sm);
        let state = cx.state.and_then(|s| s.downcast_ref::<State>());
        let (hover, armed) = (state.and_then(|s| s.hover), state.and_then(|s| s.armed));
        let enabled = cx.interaction.enabled;
        let tint = |cx: &Paint<'_>, share: f32| {
            let ink = tokens.look.primary;
            cx.ink(ink.with_alpha(ink.components[3] * share))
        };
        cx.canvas.clip(rect(&cx.visible));
        for i in 0..self.tabs.len() {
            let Some(tab) = cx.read.part(&format!("tab/{i}")).map(|p| p.rect) else {
                continue;
            };
            if i == self.selected {
                let fill = cx.ink(tokens.look.surface);
                cx.canvas.rounded_rect(rect(&tab), radius, fill);
            } else if enabled && hover.is_some_and(|(h, _)| h == i) {
                let fill = tint(cx, tokens.list.hover_opacity);
                cx.canvas.rounded_rect(rect(&tab), radius, fill);
            }
            let on_close = hover == Some((i, true)) || armed == Some(i);
            if enabled
                && on_close
                && let Some(close) = cx.read.part(&format!("tab/{i}/close")).map(|p| p.rect)
            {
                let share = if armed == Some(i) {
                    2. * tokens.list.hover_opacity
                } else {
                    tokens.list.hover_opacity
                };
                let fill = tint(cx, share);
                cx.canvas
                    .rounded_rect(rect(&close), close[2].min(close[3]) / 2., fill);
            }
        }
        cx.canvas.pop_clip();
    }
    fn semantics(
        &self,
        cx: &Read<'_>,
        node: &mut nk_a11y::Node,
        children: &mut Vec<SemanticChild>,
    ) {
        node.role = nk_a11y::Role::TabList;
        node.name = self.name.clone();
        node.actions.retain(|a| *a == nk_a11y::Action::Focus);
        let bounds = |r: Rect| nk_a11y::Bounds {
            x: r[0],
            y: r[1],
            width: r[2],
            height: r[3],
        };
        let disabled = !cx.interaction.enabled;
        for (i, tab) in self.tabs.iter().enumerate() {
            let key = cx.key(&format!("tab/{i}"));
            let mut n = nk_a11y::Node::new(0, nk_a11y::Role::Tab, tab.title.clone());
            n.states.selected = i == self.selected;
            n.states.disabled = disabled;
            n.actions = vec![nk_a11y::Action::Activate];
            if let Some(p) = cx.part(&format!("tab/{i}")) {
                n.bounds = bounds(p.rect);
            }
            let mut inside = vec![];
            if self.closes(i) {
                let mut close = nk_a11y::Node::new(
                    0,
                    nk_a11y::Role::Button,
                    format!("{} {}", self.close_label, tab.title),
                );
                close.states.disabled = disabled;
                close.actions = vec![nk_a11y::Action::Activate];
                if let Some(p) = cx.part(&format!("tab/{i}/close")) {
                    close.bounds = bounds(p.rect);
                }
                inside.push(SemanticChild {
                    key: format!("{}/close", key.0).into(),
                    node: close,
                    value: Some(Value::CloseTab(i)),
                    children: vec![],
                });
            }
            children.push(SemanticChild {
                key,
                node: n,
                value: Some(Value::Tab(i)),
                children: inside,
            });
        }
    }
}
