// SPDX-License-Identifier: LGPL-3.0-or-later
//! The tab strip of `nk::TabView` (`Adw.TabBar`, `Gtk.Notebook`'s tabs, VIEW.md §26): one tab
//! per page, the shown one filled, each with its title and, when the app closes tabs, a close
//! button. The strip only puts pieces together (#1200): each tab is a control that attaches
//! `Press` and is chosen as it is pressed, the tabs are one `Strip` group (one focus stop, the
//! arrows choose the tab beside and stop at the ends, Home and End the first and the last), and
//! each close button is a control of its own that the keys pass by, as GTK's, since Delete
//! closes the chosen tab. The app holds which tab shows and which tabs there are; the strip
//! reports a choice and a close with the tab's key.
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

/// The tab view supplies the identities it chose when building the strip and its pages.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TabPreviews {
    pub group: Key,
    pub source: Key,
    pub open: bool,
    pub focus: Option<Key>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TabStrip {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub previews: Option<Box<TabPreviews>>,
    pub name: String,
    pub tabs: Vec<TabSpec>,
    pub selected: usize,
    pub choose: String,
    pub close: Option<String>,
    /// What a reader calls a close button, before the tab's title ("Close"): the app's text.
    pub close_label: String,
    /// False: no tab and no close button can be pressed.
    pub enabled: bool,
}

const DELETE: u32 = 0xffff;
const PAGE_UP: u32 = 0xff55;
const PAGE_DOWN: u32 = 0xff56;

impl TabStrip {
    fn closes(&self, i: usize) -> bool {
        self.close.is_some() && self.tabs.get(i).is_some_and(|t| t.closable)
    }
}

impl Component for TabStrip {
    fn previews(&self, tokens: &Tokens) -> Option<PreviewGroup<'_>> {
        let p = self.previews.as_deref()?;
        let width = tokens.tabs.card_width;
        Some(PreviewGroup {
            group: &p.group,
            source: &p.source,
            visible: if p.open {
                None
            } else {
                Some(&self.tabs.get(self.selected)?.key)
            },
            pictures: self
                .tabs
                .iter()
                .map(|t| (&t.key, thumbnail_id(&p.group, &t.key)))
                .collect(),
            size: (width, width * tokens.tabs.thumbnail_ratio),
            focus: p.focus.as_ref(),
        })
    }

    fn contains_controls(&self) -> bool {
        true
    }
    fn holds_controls(&self) -> bool {
        true
    }
    fn body(&self, cx: &Build<'_>) -> Node {
        let style = cx.look.tokens.tabs;
        let text = cx
            .look
            .types
            .style(crate::Type::Body, crate::Weight::Medium);
        let node_key = |i: usize| -> Key { cx.key(&format!("tab/{i}")) };
        // What the keys on any tab act on: the chosen tab, and the tabs beside it.
        let chosen = self.tabs.get(self.selected).map(|t| t.key.clone());
        let beside =
            |i: Option<usize>| i.and_then(|i| Some((node_key(i), self.tabs.get(i)?.key.clone())));
        let keys = TabKeys {
            close: chosen.clone().filter(|_| self.closes(self.selected)),
            before: beside(self.selected.checked_sub(1)),
            after: beside(Some(self.selected + 1)),
        };
        let tabs = self
            .tabs
            .iter()
            .enumerate()
            .map(|(i, tab)| {
                let key = node_key(i);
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
                if let (Some(action), true) = (&self.close, self.closes(i)) {
                    parts.push(tab_close(
                        format!("{}/close", key.0).into(),
                        format!("{} {}", self.close_label, tab.title),
                        action.clone(),
                        &tab.key,
                        cx.look,
                        self.enabled,
                    ));
                }
                let mut node = Node::control(
                    key.clone(),
                    tab.title.clone(),
                    self.choose.clone(),
                    Node::row(format!("{}/body", key.0), parts)
                        .gap(crate::Space::S1)
                        .align(crate::Align::Center)
                        .padding(crate::Padding::all(style.padding)),
                )
                .height(style.height)
                .enabled(self.enabled);
                if let Kind::Control(c) = &mut node.kind {
                    c.part = Some(Box::new(Part::TabItem(TabItem {
                        tab: tab.key.clone(),
                        strip: cx.key.clone(),
                        selected: i == self.selected,
                        keys: keys.clone(),
                        choose: self.choose.clone(),
                        close: self.close.clone(),
                    })));
                }
                node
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
    fn focus_outline(&self, _cx: &Read<'_>) -> Option<FocusOutline> {
        None
    }
    /// The strip itself takes nothing: its tabs and close buttons do.
    fn request(&self, cx: &mut Input<'_>, _request: Request) {
        cx.effects.handled = true;
    }
    fn semantics(&self, _cx: &Read<'_>, node: &mut nk_a11y::Node, _: &mut Vec<SemanticChild>) {
        node.role = nk_a11y::Role::TabList;
        node.name = self.name.clone();
        node.actions.clear();
    }
}

/// What the keys on any tab of a strip act on: Delete closes the chosen tab, and Ctrl+Page Up
/// and Down choose the tab before and after it (each with its control's key, to move the focus).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TabKeys {
    close: Option<Key>,
    before: Option<(Key, Key)>,
    after: Option<(Key, Key)>,
}

/// One tab of a strip: chosen as it is pressed, filled while it is the one shown.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TabItem {
    tab: Key,
    strip: Key,
    selected: bool,
    keys: TabKeys,
    choose: String,
    close: Option<String>,
}

impl TabItem {
    fn report(cx: &mut Input<'_>, action: &str, tab: &Key) {
        cx.effects.handled = true;
        cx.effects.activate = true;
        cx.effects.redraw = true;
        cx.effects.action = Some(action.to_owned());
        cx.effects.value = Some(Value::Text(tab.0.clone()));
    }
}

impl TabItem {
    /// Its fill, when it has one, and how much it matters on glass.
    fn fill(&self, cx: &Read<'_>) -> Option<(u8, Color)> {
        let tokens = cx.look.tokens;
        let i = cx.interaction;
        if self.selected {
            return Some((0, tokens.look.surface));
        }
        let ink = tokens.look.primary;
        (i.enabled && (i.hover || i.pressed)).then(|| {
            let share = ink.components[3] * tokens.list.hover_opacity;
            (1, ink.with_alpha(share))
        })
    }
}
impl Component for TabItem {
    fn glass(&self, cx: &Read<'_>) -> Glass {
        match self.fill(cx).filter(|_| cx.over_glass()) {
            Some((priority, fill)) => super::menu_row::filled(priority, fill),
            None => Glass::default(),
        }
    }
    fn corner(&self) -> Corner {
        Corner::Token(crate::Radius::Sm)
    }
    fn body(&self, cx: &Build<'_>) -> Node {
        cx.child.clone()
    }
    fn press_behavior(&self) -> Option<Press> {
        Some(Press)
    }
    fn activates_on_press(&self) -> bool {
        true
    }
    /// Chosen, it takes the focus; the tab already shown says nothing.
    fn activate(&self, cx: &mut Input<'_>) {
        cx.effects.handled = true;
        cx.effects.focus = true;
        if !self.selected {
            Self::report(cx, &self.choose, &self.tab);
        }
    }
    fn value(&self, _state: Option<&dyn Any>) -> Option<Value> {
        Some(Value::Text(self.tab.0.clone()))
    }
    fn selected(&self) -> bool {
        self.selected
    }
    fn group(&self, _cx: &Read<'_>) -> Membership {
        Membership::Strip {
            key: self.strip.clone(),
            selected: self.selected,
        }
    }
    fn key_event(&self, cx: &mut Input<'_>, key: &nk_wayland::Key) {
        match key.sym {
            DELETE if !key.ctrl && !key.alt && !key.shift => {
                cx.effects.handled = true;
                cx.effects.keyboard_focus = true;
                if let (Some(action), Some(tab)) = (&self.close, &self.keys.close) {
                    Self::report(cx, action, tab);
                }
            }
            PAGE_UP | PAGE_DOWN if key.ctrl && !key.alt && !key.shift => {
                cx.effects.handled = true;
                cx.effects.keyboard_focus = true;
                let beside = if key.sym == PAGE_UP {
                    &self.keys.before
                } else {
                    &self.keys.after
                };
                if let Some((owner, tab)) = beside {
                    Self::report(cx, &self.choose, tab);
                    cx.effects.host.push(HostRequest::Focus {
                        owner: owner.clone(),
                    });
                }
            }
            _ => {}
        }
    }
    fn focus_outline(&self, cx: &Read<'_>) -> Option<FocusOutline> {
        Some(FocusOutline::rounded(
            cx.rect,
            cx.look.tokens.radii.px(crate::Radius::Sm),
        ))
    }
    fn paint(&self, cx: &mut Paint<'_>, phase: PaintPhase) {
        if phase != PaintPhase::Under {
            return;
        }
        let tokens = cx.look.tokens;
        let radius = tokens.radii.px(crate::Radius::Sm);
        let r = cx.rect;
        cx.canvas.clip(rect(&cx.visible));
        if let Some((_, fill)) = self.fill(&cx.read).filter(|_| !cx.read.over_glass()) {
            let fill = cx.ink(fill);
            cx.canvas.rounded_rect(rect(&r), radius, fill);
        }
        cx.canvas.pop_clip();
    }
    fn semantics(&self, _cx: &Read<'_>, n: &mut nk_a11y::Node, _: &mut Vec<SemanticChild>) {
        n.role = nk_a11y::Role::Tab;
        n.states.selected = self.selected;
    }
    fn holds_controls(&self) -> bool {
        true
    }
}

/// A tab's close button, in the strip or on an overview's card: a control of its own,
/// `label` its name, closing `tab` on a release over it. The keys pass it by.
pub fn tab_close(
    key: Key,
    label: String,
    action: String,
    tab: &Key,
    look: ComponentContext<'_>,
    enabled: bool,
) -> Node {
    let style = look.tokens.tabs;
    let mut close = Node::control(
        key.clone(),
        label,
        action,
        Node::row(
            format!("{}/body", key.0),
            vec![Node::icon(
                format!("{}/glyph", key.0),
                "nd-window-close",
                style.close_glyph,
            )],
        )
        .justify(crate::Justify::Center)
        .align(crate::Align::Center),
    )
    .width(style.close)
    .height(style.close)
    .enabled(enabled)
    .pointer_only();
    if let Kind::Control(c) = &mut close.kind {
        c.part = Some(Box::new(Part::TabClose(TabClose { tab: tab.clone() })));
    }
    close
}

/// A tab's close button: closes on a release over it. The keys pass it by.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TabClose {
    tab: Key,
}

impl TabClose {
    fn fill(cx: &Read<'_>) -> Option<Color> {
        let tokens = cx.look.tokens;
        let i = cx.interaction;
        let share = match (i.enabled, i.pressed, i.hover) {
            (true, true, _) => 2. * tokens.list.hover_opacity,
            (true, _, true) => tokens.list.hover_opacity,
            _ => return None,
        };
        let ink = tokens.look.primary;
        Some(ink.with_alpha(ink.components[3] * share))
    }
}
impl Component for TabClose {
    fn glass(&self, cx: &Read<'_>) -> Glass {
        match Self::fill(cx).filter(|_| cx.over_glass()) {
            Some(fill) => super::menu_row::filled(1, fill),
            None => Glass::default(),
        }
    }
    fn body(&self, cx: &Build<'_>) -> Node {
        cx.child.clone()
    }
    fn press_behavior(&self) -> Option<Press> {
        Some(Press)
    }
    fn value(&self, _state: Option<&dyn Any>) -> Option<Value> {
        Some(Value::Text(self.tab.0.clone()))
    }
    fn focus_outline(&self, _cx: &Read<'_>) -> Option<FocusOutline> {
        None
    }
    fn paint(&self, cx: &mut Paint<'_>, phase: PaintPhase) {
        if phase != PaintPhase::Under || cx.read.over_glass() {
            return;
        }
        let Some(fill) = Self::fill(&cx.read) else {
            return;
        };
        let fill = cx.ink(fill);
        let r = cx.rect;
        cx.canvas.clip(rect(&cx.visible));
        cx.canvas.rounded_rect(rect(&r), r[2].min(r[3]) / 2., fill);
        cx.canvas.pop_clip();
    }
}

/// The identifier a tab's page is kept under once seen: the view's key and the tab's.
pub fn thumbnail_id(view: &Key, tab: &Key) -> String {
    let part = |key: &Key| key.0.replace('%', "%25").replace('/', "%2F");
    format!("nk:tab/{}/{}", part(view), part(tab))
}
