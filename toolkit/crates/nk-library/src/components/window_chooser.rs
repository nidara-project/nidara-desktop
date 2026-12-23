// SPDX-License-Identifier: LGPL-3.0-or-later
//! The window chooser (`nk::WindowChooser`, VIEW.md §31): an app's windows, each its picture
//! over its title, to choose one. The dock shows it in a popover pointing at an app with two
//! or more windows; any surface can hold it. At most the tokens' columns across, then it grows
//! in rows. A window with no picture shows its app's icon, and with neither a quiet box.
//!
//! The tile under the pointer or the focus stands on the neutral plate an icon chooser's
//! choice has, and that plate is the focus's mark. The arrows walk the
//! rows and columns, Enter or Space chooses, and choosing window `n` reports `action` with
//! `Value::Index(n)`. A reader hears a list, named by the app, of buttons named by the windows'
//! titles; a window without one is named, and captioned, by the app.
//!
//! A chooser can instead MARK its choice before it is taken, as a share dialog's first step
//! (#1194): activating a tile reports it the same way, the app marks it (`chosen`) and takes
//! it with a button of its own. Then the fill is the mark alone: the tile under the pointer is
//! ringed, the focus outlined as every control's, and a reader hears a list box of options,
//! the marked one selected. A switcher's choice, which moves with the keys and is taken when
//! they are let go, is marked too, on the plate (`points`).
use super::*;

/// One window of a chooser: its title and the identifier of its picture
/// (`Window::set_pictures`, `Glyphs::set_pictures`), when it has one yet.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct WindowEntry {
    pub title: String,
    pub picture: Option<String>,
}
impl WindowEntry {
    pub fn new(title: impl Into<String>, picture: Option<String>) -> Self {
        Self {
            title: title.into(),
            picture,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct WindowChooser {
    /// What a reader calls the list: the app's name.
    pub name: String,
    pub action: String,
    pub windows: Vec<WindowEntry>,
    /// The app's icon's picture identifier, for a window with no picture of its own.
    pub icon: Option<String>,
    /// It marks its choice (`chosen`) instead of taking it: a share dialog's, not the dock's.
    #[serde(default)]
    pub marks: bool,
    #[serde(default)]
    pub chosen: Option<usize>,
    /// The mark is where a switcher is, not a choice that stays: the plate, never the accent.
    #[serde(default)]
    pub points: bool,
    /// At most this many across, for a place narrower than the view.
    #[serde(default)]
    pub across: Option<usize>,
}

impl WindowChooser {
    /// How many across: the windows, up to the tokens' columns.
    pub fn columns(&self, look: ComponentContext<'_>) -> usize {
        let most = look.tokens.chooser().columns;
        let most = self.across.map_or(most, |n| n.clamp(1, most));
        self.windows.len().clamp(1, most)
    }

    /// A window's title, or its app's name when it has none: a tile is never nameless.
    pub fn title(&self, window: &WindowEntry) -> String {
        if window.title.trim().is_empty() {
            self.name.clone()
        } else {
            window.title.clone()
        }
    }
}

impl Component for WindowChooser {
    fn contains_controls(&self) -> bool {
        true
    }
    /// Its first row and the room its focus outline takes. In a popover, `widest` says it.
    fn preferred_width(&self, look: ComponentContext<'_>) -> f64 {
        if !self.marks {
            return 0.;
        }
        let (t, f) = (look.tokens.chooser(), &look.tokens.focus);
        self.columns(look) as f64 * (t.picture.0 + 2. * t.padding) + 2. * (f.gap + f.width)
    }
    fn body(&self, cx: &Build<'_>) -> Node {
        let mut columns = self.columns(cx.look);
        let f = &cx.look.tokens.focus;
        let outline = f.gap + f.width;
        // A dialog or a page can be narrower than the dock's popover. Reflow the
        // tiles and use that same column count for keyboard navigation.
        let t = cx.look.tokens.chooser();
        let edge = if self.marks { 2. * outline } else { 0. };
        let room = (cx.width - edge).max(0.);
        // The dock's popover is exactly its tiles wide: a rounding error is not a column less.
        let fit = (room / (t.picture.0 + 2. * t.padding) + 1e-6).floor() as usize;
        columns = columns.min(fit.max(1));
        let rows = self
            .windows
            .chunks(columns)
            .enumerate()
            .map(|(r, run)| {
                let tiles = run
                    .iter()
                    .enumerate()
                    .map(|(c, window)| {
                        let index = r * columns + c;
                        let title = self.title(window);
                        let mut n = Node::control(
                            cx.key(&format!("window/{index}")),
                            title.clone(),
                            self.action.clone(),
                            Node::spacer(cx.key(&format!("window/{index}/body"))),
                        )
                        .role(if self.marks {
                            nk_view::Role::Option
                        } else {
                            nk_view::Role::Button
                        });
                        if let Kind::Control(ctl) = &mut n.kind {
                            ctl.part = Some(Box::new(Part::custom(WindowTile {
                                index,
                                title,
                                picture: window.picture.clone(),
                                icon: self.icon.clone(),
                                group: cx.key.clone(),
                                columns,
                                marks: self.marks,
                                points: self.points,
                                selected: self.marks && self.chosen == Some(index),
                            })));
                        }
                        n
                    })
                    .collect();
                Node::row(cx.key(&format!("row/{r}")), tiles)
            })
            .collect();
        let mut list = Node::column(cx.key("windows"), rows);
        if let Kind::Stack(stack) = &mut list.kind {
            stack.list_name = Some(self.name.clone());
        }
        if self.marks {
            // The dialog or page already scrolls. A second viewport would
            // catch scroll-to-focus even when this entire list is offscreen.
            return list.margin_px(outline, outline);
        }
        // Given less height than its rows need, it scrolls, never growing past its room.
        Node::scroll(cx.key("scroll"), list)
    }
}

/// One window of a chooser: a button a reader hears by the window's title.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct WindowTile {
    pub index: usize,
    pub title: String,
    pub picture: Option<String>,
    pub icon: Option<String>,
    pub group: Key,
    pub columns: usize,
    /// Its chooser marks its choice: the fill is the mark, not the pointer's or the focus's.
    #[serde(default)]
    pub marks: bool,
    #[serde(default)]
    pub points: bool,
    /// The marked choice of a chooser that marks it.
    #[serde(default)]
    pub selected: bool,
}

impl WindowTile {
    /// The accent, as a menu's row: a marked choice that stays until it is taken.
    fn accent(&self, i: Interaction) -> bool {
        self.marks && !self.points && i.marked
    }
    /// What it is filled with: the accent, or the plate under the one pointed at.
    fn fill(&self, look: ComponentContext<'_>, i: Interaction) -> Option<Color> {
        let t = look.tokens.chooser();
        if self.accent(i) {
            return Some(nk_view::making::lit_fill(&look.tokens.dropdown.menu, i));
        }
        let pointed = i.enabled && (i.hover || i.pressed);
        if self.points {
            return match i.marked || (i.enabled && i.pressed) {
                true => Some(t.plate),
                false => pointed.then_some(t.plate_hover),
            };
        }
        (!self.marks && (pointed || (i.enabled && i.focus_ring))).then_some(t.plate)
    }
}

impl Component for WindowTile {
    fn body(&self, cx: &Build<'_>) -> Node {
        let t = cx.look.tokens.chooser();
        let m = &cx.look.tokens.dropdown.menu;
        Node::column(
            cx.key("content"),
            vec![
                Node::spacer(cx.key("art"))
                    .width(t.picture.0)
                    .height(t.picture.1),
                Node::spacer(cx.key("gap")).height(t.title_gap),
                Node::row(
                    cx.key("caption"),
                    vec![
                        Node::text(
                            cx.key("title"),
                            self.title.clone(),
                            cx.look.types.style(m.font.0, m.font.1),
                        )
                        .lines(1),
                    ],
                )
                .justify(nk_view::Justify::Center)
                .width(t.picture.0),
            ],
        )
        .margin_px(t.padding, t.padding)
    }
    fn picture(&self) -> Option<&str> {
        self.picture.as_deref().or(self.icon.as_deref())
    }
    fn focus_outline(&self, cx: &Read<'_>) -> Option<FocusOutline> {
        // In a menu of windows the plate is the focus's mark; where the fill
        // is the choice, the focus has the outline every control has.
        self.marks
            .then(|| FocusOutline::rounded(cx.rect, cx.look.tokens.dropdown.menu.row_radius))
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
        let m = &look.tokens.dropdown.menu;
        Some(if !i.enabled {
            look.tokens.look.disabled
        } else if self.accent(i) {
            m.accent_text
        } else {
            m.text
        })
    }
    fn glass(&self, cx: &Read<'_>) -> Glass {
        match self.fill(cx.look, cx.interaction) {
            Some(fill) if cx.over_glass() => nk_view::making::row_fill(0, fill),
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
                if let Some(fill) = self.fill(cx.look, cx.interaction)
                    && !cx.read.over_glass()
                {
                    cx.canvas
                        .rounded_rect(rect(&cx.rect), m.row_radius, cx.ink(fill));
                }
                // Under the pointer, in a chooser that marks: a ring on the tile's edge,
                // inward, as a wallpaper tile's, never the fill that marks the choice.
                let i = cx.interaction;
                if self.marks && !self.points && !i.marked && i.enabled && (i.hover || i.pressed) {
                    cx.canvas.rounded_ring(
                        rect(&cx.rect),
                        m.row_radius,
                        t.hover_border,
                        cx.ink(t.hover),
                    );
                }
            }
            PaintPhase::Over => {
                if let Some(art) = cx.read.part("art").map(|p| p.rect) {
                    match cx.picture.clone() {
                        // The window's picture, whole, in its box.
                        Some(p) if self.picture.is_some() => {
                            cx.canvas
                                .image(&p, rect(&art), nk_render::ImageFit::Contain);
                        }
                        // No picture yet: the app's icon in the middle of the box.
                        Some(icon) => {
                            let side = art[3] * t.icon_share;
                            let at = [
                                art[0] + (art[2] - side) / 2.,
                                art[1] + (art[3] - side) / 2.,
                                side,
                                side,
                            ];
                            cx.canvas
                                .image(&icon, rect(&at), nk_render::ImageFit::Contain);
                        }
                        // Neither: a quiet box, as the dock draws one.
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_switcher_is_on_one_option_and_pointing_is_not_the_accent() {
        let tokens = nk_view::testing::tokens();
        let types = nk_view::testing::types();
        let look = tokens.with_types(&types);
        let tile = |marks, points| WindowTile {
            index: 0,
            title: "W".into(),
            picture: None,
            icon: None,
            group: "wc".into(),
            columns: 1,
            marks,
            points,
            selected: true,
        };
        let (plain, m) = (tokens.dropdown.menu.text, tokens.dropdown.menu.accent_text);
        let ink = |t: WindowTile, marked, hover| {
            let i = Interaction {
                enabled: true,
                marked,
                hover,
                ..Default::default()
            };
            t.ink(look, i, false).unwrap()
        };
        assert_eq!(
            ink(tile(true, false), true, false),
            m,
            "a choice that stays"
        );
        assert_eq!(ink(tile(true, true), true, false), plain, "a switcher's");
        assert_eq!(ink(tile(false, false), false, true), plain, "the dock's");
    }
}
