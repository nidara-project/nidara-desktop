// SPDX-License-Identifier: LGPL-3.0-or-later
//! Pictures to choose one of (`nk::PictureGrid`; a `Gtk.FlowBox` of picture buttons, GNOME
//! Settings' backgrounds): tiles in rows of `columns`, `gap` apart across and down. A reader
//! hears a list box of options, the chosen one selected; the arrows move the focus across the
//! rows and down the columns, and Enter, Space or a click chooses. Choosing tile `n` reports
//! `action` with `Value::Index(n)`, as `nk::ListBox` does.
use super::*;
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PictureGrid {
    /// What a reader calls the list.
    pub name: String,
    /// Each tile's raster identifier (`Window::set_pictures`) and what a reader calls it.
    pub pictures: Vec<(String, String)>,
    pub chosen: Option<usize>,
    pub action: String,
    pub columns: usize,
    pub disabled: bool,
    /// Gallery fixtures: tile `n` shown in a state for good.
    pub shown: Vec<(usize, crate::FixedState)>,
}
impl Component for PictureGrid {
    fn contains_controls(&self) -> bool {
        true
    }
    fn body(&self, cx: &Build<'_>) -> Node {
        let s = &cx.look.tokens.picture.grid;
        let columns = self.columns.max(1);
        let mut rows = Vec::new();
        for (r, run) in self.pictures.chunks(columns).enumerate() {
            if r > 0 {
                rows.push(Node::row(cx.key(&format!("down/{r}")), vec![]).height(s.gap));
            }
            let mut tiles = Vec::new();
            for (c, (picture, name)) in run.iter().enumerate() {
                let index = r * columns + c;
                if c > 0 {
                    tiles.push(Node::row(cx.key(&format!("across/{index}")), vec![]).width(s.gap));
                }
                let mut n = Node::control(
                    cx.key(&index.to_string()),
                    name.clone(),
                    self.action.clone(),
                    Node::spacer(cx.key(&format!("{index}/art"))),
                )
                .role(crate::Role::Option)
                .enabled(!self.disabled);
                if let Kind::Control(c) = &mut n.kind {
                    c.part = Some(Box::new(Part::PictureTile(PictureTile {
                        picture: picture.clone(),
                        group: cx.key.clone(),
                        selected: self.chosen == Some(index),
                        value: index,
                        columns,
                    })));
                    c.shown = self
                        .shown
                        .iter()
                        .rev()
                        .find(|(i, _)| *i == index)
                        .map(|(_, shown)| *shown);
                }
                tiles.push(n);
            }
            rows.push(Node::row(cx.key(&format!("row/{r}")), tiles));
        }
        let mut list = Node::column(cx.key("body"), rows);
        if let Kind::Stack(stack) = &mut list.kind {
            stack.list_name = Some(self.name.clone());
        }
        list
    }
    fn configure(&self, p: Configure) -> Option<Part> {
        if let Configure::Sample(i, shown) = p {
            let mut next = self.clone();
            next.shown.push((i, shown));
            Some(Part::PictureGrid(next))
        } else {
            None
        }
    }
}
/// One of a picture grid's tiles: a control a reader hears as an option of the list.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PictureTile {
    pub picture: String,
    pub group: Key,
    pub selected: bool,
    pub value: usize,
    pub columns: usize,
}
impl Component for PictureTile {
    fn body(&self, cx: &Build<'_>) -> Node {
        let (w, h) = cx.look.tokens.picture.grid.tile();
        Node::spacer(cx.key("art")).width(w).height(h)
    }
    fn picture(&self) -> Option<&str> {
        Some(&self.picture)
    }
    fn corner(&self) -> Corner {
        Corner::Token(crate::Radius::Sm)
    }
    fn focus_outline(&self, cx: &Read<'_>) -> Option<FocusOutline> {
        Some(FocusOutline::rounded(
            cx.rect,
            cx.look.tokens.picture.grid.radius,
        ))
    }
    fn selected(&self) -> bool {
        self.selected
    }
    fn value(&self, _state: Option<&dyn Any>) -> Option<Value> {
        Some(Value::Index(self.value))
    }
    fn configure(&self, p: Configure) -> Option<Part> {
        if let Configure::Marked(selected) = p {
            let mut next = self.clone();
            next.selected = selected;
            Some(Part::PictureTile(next))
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
    fn paint(&self, cx: &mut Paint<'_>, phase: PaintPhase) {
        if phase != PaintPhase::Under {
            return;
        }
        let s = cx.look.tokens.picture.grid.clone();
        let interaction = cx.interaction;
        let fade = if interaction.enabled {
            1.
        } else {
            s.disabled_opacity
        };
        let ink = |cx: &Paint<'_>, c: Color| {
            let c = cx.ink(c);
            c.with_alpha(c.components[3] * fade as f32)
        };
        let r = cx.rect;
        let radius = s.radius.min(r[2].min(r[3]) / 2.);
        cx.canvas.clip(rect(&cx.visible));
        cx.canvas
            .rounded_rect(rect(&r), radius, ink(cx, s.background));
        // The picture, in its own border, inside the tile's padding and border.
        let edge = s.border + s.padding;
        let art = [
            r[0] + edge,
            r[1] + edge,
            (r[2] - 2. * edge).max(0.),
            (r[3] - 2. * edge).max(0.),
        ];
        let inner = (radius - s.inner_inset).max(0.);
        if fade < 1. {
            cx.canvas.push_opacity(fade);
        }
        super::picture::framed(cx, art, inner, s.picture_border);
        if fade < 1. {
            cx.canvas.pop_opacity();
        }
        let line = ink(cx, s.picture_border_color);
        cx.canvas
            .rounded_ring(rect(&art), inner, s.picture_border, line);
        // The border alone marks the choice and the pointer: never a wash over the picture.
        let mark = if interaction.marked {
            Some(s.selected)
        } else if interaction.enabled && (interaction.hover || interaction.pressed) {
            Some(s.hover)
        } else {
            None
        };
        if let Some(c) = mark {
            let c = ink(cx, c);
            cx.canvas.rounded_ring(rect(&r), radius, s.border, c);
        }
        cx.canvas.pop_clip();
    }
}
