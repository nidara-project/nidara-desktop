// SPDX-License-Identifier: LGPL-3.0-or-later
//! The desktop chooser (`nk::shell::DesktopChooser`, VIEW.md §31): a row of virtual desktops,
//! each its picture over its name, to go to one. The desktop on show stands on the neutral
//! plate the other choosers' choice has. One can be the `target` of something carried over
//! the row (a window): it has the accent's ring until it is dropped.
//!
//! The pictures are the app's, or nobody's: a compositor that draws them itself reads where
//! each goes from `DesktopChooser::picture_key`, and the row draws a quiet box there. They are
//! all of one size, `picture`: a small screen. Activating desktop `n` reports `action` with
//! `Value::Index(n)`. A reader hears a list box of the desktops, the one on show selected.
use super::*;

/// One desktop: its name, the glyph before it and its picture's identifier.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DesktopEntry {
    pub name: String,
    pub icon: Option<String>,
    /// What `icon` says, for a reader.
    pub detail: String,
    pub picture: Option<String>,
}
impl DesktopEntry {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            icon: None,
            detail: String::new(),
            picture: None,
        }
    }
    /// A glyph before the name, and what it says to a reader: how the desktop places its
    /// windows.
    pub fn icon(mut self, glyph: impl Into<String>, detail: impl Into<String>) -> Self {
        self.icon = Some(glyph.into());
        self.detail = detail.into();
        self
    }
    /// The identifier of its picture (`Window::set_pictures`, `Glyphs::set_pictures`).
    pub fn picture(mut self, id: impl Into<String>) -> Self {
        self.picture = Some(id.into());
        self
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DesktopChooser {
    /// What a reader calls the list.
    pub name: String,
    pub action: String,
    pub desktops: Vec<DesktopEntry>,
    /// The one on show.
    pub current: usize,
    pub target: Option<usize>,
    /// The size of a desktop's picture.
    pub picture: (f64, f64),
}

impl Component for DesktopChooser {
    fn contains_controls(&self) -> bool {
        true
    }
    fn preferred_width(&self, look: ComponentContext<'_>) -> f64 {
        let t = look.tokens.chooser();
        self.desktops.len().max(1) as f64 * (self.picture.0 + 2. * t.padding)
    }
    fn body(&self, cx: &Build<'_>) -> Node {
        let tiles = self
            .desktops
            .iter()
            .enumerate()
            .map(|(index, desktop)| {
                let key = cx.key(&format!("desktop/{index}"));
                let body = Node::spacer(format!("{}/body", key.0));
                let mut n = Node::control(key, desktop.name.clone(), self.action.clone(), body)
                    .role(nk_view::Role::Option)
                    .description(desktop.detail.clone());
                if let Kind::Control(ctl) = &mut n.kind {
                    ctl.part = Some(Box::new(Part::custom(DesktopTile {
                        index,
                        desktop: desktop.clone(),
                        size: self.picture,
                        group: cx.key.clone(),
                        columns: self.desktops.len(),
                        selected: index == self.current,
                        target: self.target == Some(index),
                    })));
                }
                n
            })
            .collect();
        let row = Node::row(cx.key("row"), tiles);
        let mut list = Node::column(cx.key("desktops"), vec![row]);
        if let Kind::Stack(stack) = &mut list.kind {
            stack.list_name = Some(self.name.clone());
        }
        list
    }
}

/// One desktop of a chooser.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DesktopTile {
    pub index: usize,
    pub desktop: DesktopEntry,
    pub size: (f64, f64),
    pub group: Key,
    pub columns: usize,
    pub selected: bool,
    pub target: bool,
}

impl DesktopTile {
    fn plate(&self, look: ComponentContext<'_>, i: Interaction) -> Option<Color> {
        let t = look.tokens.chooser();
        if i.marked || (i.enabled && i.pressed) {
            Some(t.plate)
        } else {
            (i.enabled && i.hover).then_some(t.plate_hover)
        }
    }
}

impl Component for DesktopTile {
    fn body(&self, cx: &Build<'_>) -> Node {
        let t = cx.look.tokens.chooser();
        let m = &cx.look.tokens.dropdown.menu;
        let mut caption = vec![];
        if let Some(icon) = &self.desktop.icon {
            caption.push(Node::icon(cx.key("glyph"), icon.clone(), t.desktop_glyph));
        }
        let style = cx.look.types.style(m.font.0, m.font.1);
        caption.push(Node::text(cx.key("title"), self.desktop.name.clone(), style).lines(1));
        Node::column(
            cx.key("content"),
            vec![
                Node::spacer(cx.key("art"))
                    .width(self.size.0)
                    .height(self.size.1),
                Node::spacer(cx.key("gap")).height(t.title_gap),
                Node::row(cx.key("caption"), caption)
                    .gap(nk_view::Space::S1)
                    .align(nk_view::Align::Center)
                    .justify(nk_view::Justify::Center)
                    .width(self.size.0),
            ],
        )
        .margin_px(t.padding, t.padding)
    }
    fn picture(&self) -> Option<&str> {
        self.desktop.picture.as_deref()
    }
    fn focus_outline(&self, cx: &Read<'_>) -> Option<FocusOutline> {
        let radius = cx.look.tokens.dropdown.menu.row_radius;
        Some(FocusOutline::rounded(cx.rect, radius))
    }
    fn value(&self, _state: Option<&dyn Any>) -> Option<Value> {
        Some(Value::Index(self.index))
    }
    fn selected(&self) -> bool {
        self.selected
    }
    fn configure(&self, p: Configure) -> Option<Part> {
        if let Configure::Marked(selected) = p {
            let mut next = self.clone();
            next.selected = selected;
            Some(Part::custom(next))
        } else {
            None
        }
    }
    fn semantics(&self, _cx: &Read<'_>, n: &mut nk_a11y::Node, _: &mut Vec<SemanticChild>) {
        n.states.selected = self.selected;
    }
    fn group(&self, cx: &Read<'_>) -> Membership {
        Membership::Grid {
            key: self.group.clone(),
            selected: cx.interaction.marked,
            columns: self.columns,
        }
    }
    fn ink(&self, look: ComponentContext<'_>, i: Interaction, _glyph: bool) -> Option<Color> {
        Some(match i.enabled {
            true => look.tokens.dropdown.menu.text,
            false => look.tokens.look.disabled,
        })
    }
    fn glass(&self, cx: &Read<'_>) -> Glass {
        match self.plate(cx.look, cx.interaction) {
            Some(plate) if cx.over_glass() => nk_view::making::row_fill(0, plate),
            _ => Glass::default(),
        }
    }
    fn corner(&self) -> nk_view::Corner {
        nk_view::making::ROW_CORNER
    }
    fn paint(&self, cx: &mut Paint<'_>, phase: PaintPhase) {
        let m = cx.look.tokens.dropdown.menu.clone();
        let t = cx.look.tokens.chooser();
        cx.canvas.clip(rect(&cx.visible));
        match phase {
            PaintPhase::Under => {
                if let Some(plate) = self.plate(cx.look, cx.interaction)
                    && !cx.read.over_glass()
                {
                    cx.canvas
                        .rounded_rect(rect(&cx.rect), m.row_radius, cx.ink(plate));
                }
                if self.target {
                    let ring = cx.ink(cx.look.tokens.look.accent);
                    cx.canvas
                        .rounded_ring(rect(&cx.rect), m.row_radius, t.hover_border, ring);
                }
            }
            PaintPhase::Over => {
                if let Some(art) = cx.read.part("art").map(|p| p.rect) {
                    match cx.picture.clone() {
                        Some(p) => {
                            cx.canvas
                                .image(&p, rect(&art), nk_render::ImageFit::Contain);
                        }
                        None => {
                            let fill = cx.ink(m.border_color);
                            cx.canvas
                                .rounded_rect(rect(&art), t.placeholder_radius, fill);
                        }
                    }
                }
            }
        }
        cx.canvas.pop_clip();
    }
}
