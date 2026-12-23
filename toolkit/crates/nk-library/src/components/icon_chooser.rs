// SPDX-License-Identifier: LGPL-3.0-or-later
//! The icon chooser (`nk::shell::IconChooser`, VIEW.md §31): a row of large icons, one of them
//! chosen, its name under them all. Switching between applications is its first use. The
//! chosen icon lies on a quiet plate, never on the accent, which would swallow an icon of its
//! own colour. More icons than fit across go on in further rows.
//!
//! Its app keeps the choice (`chosen`) and may move it by itself, as a switcher does with the
//! keys the compositor hands it. Activating icon `n` reports `action` with `Value::Index(n)`.
use super::*;

/// The corner of the plate under an icon.
const ICON_CORNER: nk_view::Corner = nk_view::Corner::Token(nk_view::Radius::Lg);

/// One icon of a chooser: its name and the identifier of its picture
/// (`Window::set_pictures`, `Glyphs::set_pictures`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct IconEntry {
    pub name: String,
    pub picture: String,
}
impl IconEntry {
    pub fn new(name: impl Into<String>, picture: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            picture: picture.into(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct IconChooser {
    /// What a reader calls the list.
    pub name: String,
    pub action: String,
    pub icons: Vec<IconEntry>,
    pub chosen: usize,
}

impl IconChooser {
    fn chosen_name(&self) -> String {
        self.icons
            .get(self.chosen)
            .map(|i| i.name.clone())
            .unwrap_or_default()
    }
}

impl Component for IconChooser {
    fn contains_controls(&self) -> bool {
        true
    }
    /// One row, where there is room for it.
    fn preferred_width(&self, look: ComponentContext<'_>) -> f64 {
        let t = look.tokens.chooser();
        self.icons.len().max(1) as f64 * (t.icon + 2. * t.icon_padding)
    }
    fn body(&self, cx: &Build<'_>) -> Node {
        let t = cx.look.tokens.chooser();
        let side = t.icon + 2. * t.icon_padding;
        // A rounding error is not an icon less.
        let fit = ((cx.width / side + 1e-6).floor() as usize).max(1);
        let columns = self.icons.len().clamp(1, fit);
        let rows = self
            .icons
            .chunks(columns)
            .enumerate()
            .map(|(r, run)| {
                let tiles = run
                    .iter()
                    .enumerate()
                    .map(|(c, icon)| {
                        let index = r * columns + c;
                        let key = cx.key(&format!("icon/{index}"));
                        let body = Node::spacer(format!("{}/body", key.0))
                            .width(side)
                            .height(side);
                        let mut n =
                            Node::control(key, icon.name.clone(), self.action.clone(), body)
                                .role(nk_view::Role::Option);
                        if let Kind::Control(ctl) = &mut n.kind {
                            ctl.part = Some(Box::new(Part::custom(IconTile {
                                index,
                                picture: icon.picture.clone(),
                                group: cx.key.clone(),
                                columns,
                                selected: index == self.chosen,
                            })));
                        }
                        n
                    })
                    .collect();
                Node::row(cx.key(&format!("row/{r}")), tiles)
            })
            .collect();
        let mut list = Node::column(cx.key("icons"), rows);
        if let Kind::Stack(stack) = &mut list.kind {
            stack.list_name = Some(self.name.clone());
        }
        // Never wider than the icons: a long one is cut.
        let style = cx
            .look
            .types
            .style(nk_view::Type::Body, nk_view::Weight::Medium);
        let mut name = Node::text(cx.key("name"), self.chosen_name(), style)
            .lines(1)
            .across(nk_view::Align::Center);
        name.max_width = Some(columns as f64 * side);
        Node::column(
            cx.key("content"),
            vec![
                list,
                Node::spacer(cx.key("gap")).height(t.icon_name_gap),
                name,
            ],
        )
    }
}

/// One icon of a chooser.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct IconTile {
    pub index: usize,
    pub picture: String,
    pub group: Key,
    pub columns: usize,
    pub selected: bool,
}

impl IconTile {
    fn plate(&self, look: ComponentContext<'_>, i: Interaction) -> Option<Color> {
        let t = look.tokens.chooser();
        if i.marked || (i.enabled && i.pressed) {
            Some(t.icon_chosen)
        } else {
            (i.enabled && i.hover).then_some(t.icon_hover)
        }
    }
}

impl Component for IconTile {
    fn body(&self, cx: &Build<'_>) -> Node {
        let t = cx.look.tokens.chooser();
        Node::spacer(cx.key("art"))
            .width(t.icon)
            .height(t.icon)
            .margin_px(t.icon_padding, t.icon_padding)
    }
    fn picture(&self) -> Option<&str> {
        Some(&self.picture)
    }
    fn focus_outline(&self, cx: &Read<'_>) -> Option<FocusOutline> {
        let corner = ICON_CORNER.of(cx.rect[2], cx.rect[3], &cx.look.tokens.radii);
        Some(FocusOutline::rounded(cx.rect, corner))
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
    fn glass(&self, cx: &Read<'_>) -> Glass {
        match self.plate(cx.look, cx.interaction) {
            Some(plate) if cx.over_glass() => nk_view::making::row_fill(0, plate),
            _ => Glass::default(),
        }
    }
    fn corner(&self) -> nk_view::Corner {
        ICON_CORNER
    }
    fn paint(&self, cx: &mut Paint<'_>, phase: PaintPhase) {
        cx.canvas.clip(rect(&cx.visible));
        match phase {
            PaintPhase::Under => {
                if let Some(plate) = self.plate(cx.look, cx.interaction)
                    && !cx.read.over_glass()
                {
                    let corner = ICON_CORNER.of(cx.rect[2], cx.rect[3], &cx.look.tokens.radii);
                    cx.canvas
                        .rounded_rect(rect(&cx.rect), corner, cx.ink(plate));
                }
            }
            PaintPhase::Over => {
                if let (Some(art), Some(p)) =
                    (cx.read.part("art").map(|p| p.rect), cx.picture.clone())
                {
                    cx.canvas
                        .image(&p, rect(&art), nk_render::ImageFit::Contain);
                }
            }
        }
        cx.canvas.pop_clip();
    }
}
