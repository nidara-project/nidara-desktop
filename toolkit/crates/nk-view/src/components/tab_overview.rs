// SPDX-License-Identifier: LGPL-3.0-or-later
//! The overview of a tab view's tabs (`nk::TabOverview`, `Adw.TabOverview`, VIEW.md §30): every
//! tab as a card in a grid, with its page as it was last seen above its title, the one on
//! show ringed. A card is chosen with a click, Enter or Space, and closed with its close button
//! or Delete; the arrows move across the rows and down the columns. A tab whose page has not
//! been seen yet shows its glyph instead. And the button that opens it (`nk::TabButton`,
//! `Adw.TabButton`): the number of tabs in a rounded square.
use super::*;

/// One card of the grid: the tab it stands for and where its picture is kept.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TabCardSpec {
    pub key: Key,
    pub title: String,
    pub icon: Option<String>,
    pub closable: bool,
    /// The tab on show in the view.
    pub current: bool,
    /// The identifier its page's picture is kept under (`thumbnail_id`).
    pub picture: String,
}

/// The identifier a tab's page is kept under once seen: the view's key and the tab's.
pub fn thumbnail_id(view: &Key, tab: &Key) -> String {
    let part = |key: &Key| key.0.replace('%', "%25").replace('/', "%2F");
    format!("nk:tab/{}/{}", part(view), part(tab))
}

/// The cards in rows, as many across as the view's width takes at the tokens' card width,
/// each row sharing that width evenly so the cards line up in columns.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TabGrid {
    /// What a reader calls the list.
    pub name: String,
    pub cards: Vec<TabCardSpec>,
    pub choose: String,
    pub close: Option<String>,
    pub close_label: String,
    /// Reported with `Value::Bool(false)` on Escape: the overview closes.
    pub toggle: String,
    /// The search over the cards: its action, what is typed, its name and its clear button's.
    pub search: Option<(String, String, String, String)>,
    /// The button for a new tab: its action and its label.
    pub new_tab: Option<(String, String)>,
    /// What shows when no card matches the search.
    pub no_matches: String,
}

impl TabGrid {
    pub(crate) fn card_key(grid: &Key, index: usize) -> Key {
        format!("{}/card/{index}", grid.0).into()
    }

    pub(crate) fn columns(&self, look: ComponentLook<'_>, width: f64) -> usize {
        let t = &look.tokens.tabs;
        let gap = look.tokens.spacing.px(t.card_gap);
        (((width + gap) / (t.card_width + gap)).floor() as usize).max(1)
    }
}

impl Component for TabGrid {
    fn contains_controls(&self) -> bool {
        true
    }
    fn body(&self, cx: &Build<'_>) -> Node {
        let mut bar = vec![];
        if let Some((action, query, label, clear)) = &self.search {
            bar.push(
                Node::from(
                    crate::SearchEntry::new(
                        cx.key("search"),
                        label.clone(),
                        action.clone(),
                        query.clone(),
                        clear.clone(),
                    )
                    .placeholder(label.clone()),
                )
                .grow(),
            );
        }
        if let Some((action, label)) = &self.new_tab {
            if bar.is_empty() {
                bar.push(Node::spacer(cx.key("room")).grow());
            }
            bar.push(Node::button(
                cx.key("new"),
                label.clone(),
                action.clone(),
                cx.look
                    .types
                    .style(crate::Type::Small, crate::Weight::Medium),
            ));
        }
        let body = if self.cards.is_empty() {
            Node::text(
                cx.key("none"),
                self.no_matches.clone(),
                cx.look
                    .types
                    .style(crate::Type::Body, crate::Weight::Regular),
            )
            .ink(crate::Ink::Secondary)
        } else {
            Node::scroll(cx.key("scroll"), self.cards(cx)).grow()
        };
        let mut parts = vec![];
        if !bar.is_empty() {
            parts.push(
                Node::row(cx.key("bar"), bar)
                    .gap(crate::Space::S2)
                    .align(crate::Align::Center),
            );
        }
        parts.push(body);
        Node::column(cx.key("overview"), parts).gap(crate::Space::S3)
    }
}

impl TabGrid {
    fn cards(&self, cx: &Build<'_>) -> Node {
        let t = cx.look.tokens.tabs;
        let columns = self.columns(cx.look, cx.width);
        let mut rows = Vec::new();
        for (r, run) in self.cards.chunks(columns).enumerate() {
            let mut cards: Vec<Node> = run
                .iter()
                .enumerate()
                .map(|(c, card)| {
                    let index = r * columns + c;
                    let mut n = Node::control(
                        Self::card_key(cx.key, index),
                        card.title.clone(),
                        self.choose.clone(),
                        Node::spacer(cx.key(&format!("card/{index}/body"))),
                    )
                    .role(crate::Role::Option);
                    if let Kind::Control(ctl) = &mut n.kind {
                        ctl.part = Some(Box::new(Part::TabCard(TabCard {
                            card: card.clone(),
                            group: cx.key.clone(),
                            columns,
                            close: self.close.clone().filter(|_| card.closable),
                            close_label: self.close_label.clone(),
                            toggle: self.toggle.clone(),
                        })));
                    }
                    n
                })
                .collect();
            // The last row keeps the columns: empty room where cards would be.
            while cards.len() < columns {
                cards.push(Node::spacer(
                    cx.key(&format!("row/{r}/room/{}", cards.len())),
                ));
            }
            rows.push(
                Node::equal_row(cx.key(&format!("row/{r}")), cards)
                    .gap(t.card_gap)
                    .align(crate::Align::Start),
            );
        }
        let mut list = Node::column(cx.key("body"), rows).gap(t.card_gap);
        if let Kind::Stack(stack) = &mut list.kind {
            stack.list_name = Some(self.name.clone());
        }
        list
    }
}

/// A tab's card: a control that attaches `Press`, chosen on a release over it, a reader hearing
/// it as an option of the list; its close button a control of its own inside it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TabCard {
    pub card: TabCardSpec,
    pub group: Key,
    pub columns: usize,
    pub close: Option<String>,
    pub close_label: String,
    pub toggle: String,
}

const DELETE: u32 = 0xffff;
const ESCAPE: u32 = 0xff1b;

impl TabCard {
    /// Reports `action` with this card's tab.
    fn report(&self, cx: &mut Input<'_>, action: &str, value: Value) {
        cx.effects.handled = true;
        cx.effects.activate = true;
        cx.effects.redraw = true;
        cx.effects.action = Some(action.to_owned());
        cx.effects.value = Some(value);
    }
}

impl Component for TabCard {
    fn body(&self, cx: &Build<'_>) -> Node {
        let t = cx.look.tokens.tabs;
        let text = cx
            .look
            .types
            .style(crate::Type::Small, crate::Weight::Medium);
        // The picture's room, the tab's glyph in it until its page has been seen.
        let art = Node::row(
            cx.key("art"),
            vec![Node::icon(
                cx.key("art/glyph"),
                self.card.icon.clone().unwrap_or_else(|| "nd-file".into()),
                t.card_glyph,
            )],
        )
        .justify(crate::Justify::Center)
        .align(crate::Align::Center)
        .height(t.card_width * t.thumbnail_ratio);
        let mut title = vec![];
        if let Some(icon) = &self.card.icon {
            title.push(Node::icon(cx.key("icon"), icon.clone(), t.close_glyph));
        }
        title.push(
            Node::text(cx.key("title"), self.card.title.clone(), text)
                .lines(1)
                .ink(if self.card.current {
                    crate::Ink::Primary
                } else {
                    crate::Ink::Secondary
                })
                .grow(),
        );
        if let Some(action) = &self.close {
            title.push(super::tabs::tab_close(
                cx.key("close"),
                format!("{} {}", self.close_label, self.card.title),
                action.clone(),
                &self.card.key,
                cx.look,
                true,
            ));
        }
        Node::column(
            cx.key("content"),
            vec![
                art,
                Node::row(cx.key("caption"), title)
                    .gap(crate::Space::S1)
                    .align(crate::Align::Center),
            ],
        )
        .gap(t.card_padding)
        .padding(crate::Padding::all(t.card_padding))
    }
    fn picture(&self) -> Option<&str> {
        Some(&self.card.picture)
    }
    fn corner(&self) -> Corner {
        Corner::Token(crate::Radius::Md)
    }
    fn press_behavior(&self) -> Option<Press> {
        Some(Press)
    }
    fn holds_controls(&self) -> bool {
        true
    }
    fn selected(&self) -> bool {
        self.card.current
    }
    fn value(&self, _state: Option<&dyn Any>) -> Option<Value> {
        Some(Value::Text(self.card.key.0.clone()))
    }
    fn group(&self, cx: &Read<'_>) -> Membership {
        Membership::Grid {
            key: self.group.clone(),
            selected: cx.interaction.marked || self.card.current,
            columns: self.columns,
        }
    }
    fn focus_outline(&self, cx: &Read<'_>) -> Option<FocusOutline> {
        Some(FocusOutline::rounded(
            cx.rect,
            cx.look.tokens.radii.px(crate::Radius::Md),
        ))
    }
    fn key_event(&self, cx: &mut Input<'_>, key: &nk_wayland::Key) {
        if key.ctrl || key.alt || key.shift {
            return;
        }
        match key.sym {
            DELETE => {
                cx.effects.handled = true;
                cx.effects.keyboard_focus = true;
                if let Some(action) = &self.close {
                    self.report(cx, action, Value::Text(self.card.key.0.clone()));
                }
            }
            ESCAPE => self.report(cx, &self.toggle, Value::Bool(false)),
            _ => {}
        }
    }
    fn paint(&self, cx: &mut Paint<'_>, phase: PaintPhase) {
        let tokens = cx.look.tokens;
        let g = &tokens.picture.grid;
        let r = cx.rect;
        let radius = tokens.radii.px(crate::Radius::Md).min(r[2].min(r[3]) / 2.);
        let pad = tokens.spacing.px(tokens.tabs.card_padding);
        let interaction = cx.interaction;
        let art = cx.read.part("art").map(|p| p.rect);
        let inner = (radius - pad).max(0.);
        cx.canvas.clip(rect(&cx.visible));
        match phase {
            PaintPhase::Under => {
                let fill = cx.ink(g.background);
                cx.canvas.rounded_rect(rect(&r), radius, fill);
                if interaction.enabled && (interaction.hover || interaction.pressed) {
                    let ink = tokens.look.primary;
                    let share =
                        if interaction.pressed { 2. } else { 1. } * tokens.list.hover_opacity;
                    let tint = cx.ink(ink.with_alpha(ink.components[3] * share));
                    cx.canvas.rounded_rect(rect(&r), radius, tint);
                }
            }
            PaintPhase::Over => {
                // The page as last seen, over the glyph that stands in for it until then.
                if let (Some(art), Some(picture)) = (art, cx.picture.clone()) {
                    page_picture(cx, &picture, art, inner);
                }
                // The tab on show is ringed, as a chosen picture is; the pointer is never a
                // ring, so the two are not confused.
                if self.card.current {
                    let c = cx.ink(g.selected);
                    cx.canvas.rounded_ring(rect(&r), radius, g.border, c);
                }
            }
        }
        cx.canvas.pop_clip();
    }
    fn semantics(&self, _cx: &Read<'_>, node: &mut nk_a11y::Node, _: &mut Vec<SemanticChild>) {
        node.states.selected = self.card.current;
    }
}

/// A page's picture in its card's room: as wide as the room, from the room's top, cut at its
/// foot; never stretched.
fn page_picture(cx: &mut Paint<'_>, picture: &nk_render::Raster, art: Rect, radius: f64) {
    let (pw, ph) = picture.size();
    let k = art[2] / f64::from(pw).max(1.);
    let at = [art[0], art[1], art[2], f64::from(ph) * k];
    cx.canvas.clip_rounded_rect(rect(&art), radius);
    if cx.alpha < 1. {
        cx.canvas.push_opacity(cx.alpha);
    }
    cx.canvas
        .image(picture, rect(&at), nk_render::ImageFit::Contain);
    if cx.alpha < 1. {
        cx.canvas.pop_opacity();
    }
    cx.canvas.pop_clip();
}

/// The button that opens the overview: the number of tabs in a rounded square, `∞` past 99.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TabButton {
    pub count: usize,
}

impl TabButton {
    pub(crate) fn shown(&self) -> String {
        if self.count > 99 {
            "∞".into()
        } else {
            self.count.to_string()
        }
    }
}

impl Component for TabButton {
    fn body(&self, cx: &Build<'_>) -> Node {
        let t = cx.look.tokens.tabs;
        let text = cx
            .look
            .types
            .style(crate::Type::Caption, crate::Weight::Bold);
        let (_, _, h) = cx.look.tokens.dropdown.trigger.inset();
        let side = ((h - t.counter_size) / 2.).max(0.);
        Node::row(
            cx.key("counter"),
            vec![
                Node::text(cx.key("count"), self.shown(), text)
                    .lines(1)
                    .presentational(),
            ],
        )
        .justify(crate::Justify::Center)
        .align(crate::Align::Center)
        .width(t.counter_size)
        .height(t.counter_size)
        .across(crate::Align::Center)
        .down(crate::Align::Center)
        .margin_px(side, side)
    }
    fn frame(&self, look: ComponentLook<'_>) -> FrameSpec {
        // Square, as a menu button: the trigger's height, the counter in its middle.
        let (_, _, h) = look.tokens.dropdown.trigger.inset();
        FrameSpec {
            least: (h, h),
            ..FrameSpec::default()
        }
    }
    fn corner(&self) -> Corner {
        Corner::Pill
    }
    fn paint(&self, cx: &mut Paint<'_>, phase: PaintPhase) {
        if phase != PaintPhase::Under {
            return;
        }
        let t = cx.look.tokens.tabs;
        let Some(r) = cx.read.part("counter").map(|p| p.rect) else {
            return;
        };
        let ink = if cx.interaction.enabled {
            cx.look.tokens.look.primary
        } else {
            cx.look.tokens.look.disabled
        };
        let line = cx.ink(ink);
        // The line inside the square, so the square is the counter's whole size.
        let half = t.counter_border / 2.;
        let inner = [r[0] + half, r[1] + half, r[2] - 2. * half, r[3] - 2. * half];
        cx.canvas.clip(rect(&cx.visible));
        cx.canvas.rounded_ring(
            rect(&inner),
            (t.counter_radius - half).max(0.),
            t.counter_border,
            line,
        );
        cx.canvas.pop_clip();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_counter_says_the_number_up_to_99() {
        assert_eq!(TabButton { count: 0 }.shown(), "0");
        assert_eq!(TabButton { count: 99 }.shown(), "99");
        assert_eq!(TabButton { count: 100 }.shown(), "∞");
    }

    #[test]
    fn a_tabs_picture_is_kept_by_its_view_and_its_key() {
        assert_eq!(
            thumbnail_id(&Key::from("docs"), &Key::from("readme")),
            "nk:tab/docs/readme"
        );
        assert_ne!(
            thumbnail_id(&"a/b".into(), &"c".into()),
            thumbnail_id(&"a".into(), &"b/c".into())
        );
        assert_ne!(
            thumbnail_id(&"a/b".into(), &"c".into()),
            thumbnail_id(&"a%2Fb".into(), &"c".into())
        );
    }
}
