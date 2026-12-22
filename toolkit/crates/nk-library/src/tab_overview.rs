// SPDX-License-Identifier: LGPL-3.0-or-later
//! The overview of a tab view (`nk::assemblies::TabOverview`) and the button that opens it.
use crate::components::{TabCardSpec, TabGrid};
use crate::widgets::{control_setters, widget};
use nk_view::components::thumbnail_id;
use nk_view::making::Make;
use nk_view::{
    Corner, FixedState, Key, Kind, Node, Part, Role, TabCover, TabView, Value, Wash, Widget,
};

/// The overview of a [TabView]'s tabs (`Adw.TabOverview`, VIEW.md §30): every tab as a card in
/// a grid, its page as last seen above its title, in the view's place while it is open. The
/// app holds whether it is open, and opens it with a [TabButton]. A card chosen reports the
/// view's choose action with the tab's key, as the strip does, and the app closes the
/// overview then; Escape on a card reports `toggle` with `Value::Bool(false)`.
#[derive(Clone, Debug)]
#[must_use]
pub struct TabOverview {
    open: bool,
    toggle: String,
    name: String,
    new_tab: Option<(String, String)>,
    /// The search: its action, what is typed, its name and its clear button's.
    search: Option<(String, String, String, String)>,
    no_matches: String,
}
impl TabOverview {
    /// `open` is whether it shows; `toggle` is what Escape on a card reports, with
    /// `Value::Bool(false)`. `name` is what a reader calls the grid ("Open tabs").
    pub fn new(open: bool, toggle: impl Into<String>, name: impl Into<String>) -> Self {
        Self {
            open,
            toggle: toggle.into(),
            name: name.into(),
            new_tab: None,
            search: None,
            no_matches: "No tabs found".into(),
        }
    }
    /// A button over the grid that reports `action` (`Adw.TabOverview:enable-new-tab`).
    pub fn new_tab(mut self, action: impl Into<String>, label: impl Into<String>) -> Self {
        self.new_tab = Some((action.into(), label.into()));
        self
    }
    /// A search over the tabs' titles (`Adw.TabOverview:enable-search`): `action` reports what
    /// is typed, which the app hands back as `query`; the grid keeps the tabs whose title has
    /// every word.
    pub fn search(
        mut self,
        action: impl Into<String>,
        query: impl Into<String>,
        label: impl Into<String>,
        clear_label: impl Into<String>,
    ) -> Self {
        self.search = Some((
            action.into(),
            query.into(),
            label.into(),
            clear_label.into(),
        ));
        self
    }
    /// What shows when no tab matches the search.
    pub fn no_matches(mut self, text: impl Into<String>) -> Self {
        self.no_matches = text.into();
        self
    }
    /// `view` with this overview: in its pages' place while open, the focus on the card of the
    /// tab that was on show.
    pub fn over(self, view: TabView) -> TabView {
        if !self.open {
            return view;
        }
        let strip = view.strip();
        let query = self.search.as_ref().map_or("", |s| s.1.as_str());
        let cards: Vec<_> = strip
            .tabs
            .iter()
            .enumerate()
            .filter(|(_, t)| Self::matches(query, &t.title))
            .map(|(i, t)| TabCardSpec {
                key: t.key.clone(),
                title: t.title.clone(),
                icon: t.icon.clone(),
                closable: t.closable,
                current: i == strip.selected,
                picture: thumbnail_id(view.key(), &t.key),
            })
            .collect();
        let grid: Key = format!("{}/grid", TabView::cover_key(view.key()).0).into();
        let focus = cards
            .iter()
            .position(|c| c.current)
            .map(|i| TabGrid::card_key(&grid, i));
        let page = Node::drawing(
            grid,
            Part::custom(TabGrid {
                name: self.name,
                cards,
                choose: strip.choose,
                close: strip.close,
                close_label: strip.close_label,
                toggle: self.toggle,
                search: self.search,
                new_tab: self.new_tab,
                no_matches: self.no_matches,
            }),
        );
        view.cover(TabCover { page, focus })
    }
    /// Whether `title` has every word of `query`, in any case and order.
    pub(crate) fn matches(query: &str, title: &str) -> bool {
        let title = title.to_lowercase();
        query
            .split_whitespace()
            .all(|w| title.contains(&w.to_lowercase()))
    }
}
widget!(
    /// The button that opens a [TabOverview] (`Adw.TabButton`): the number of tabs in a
    /// rounded square, `∞` past 99. It reports its action; the app opens the overview.
    TabButton
);
impl TabButton {
    /// `name` is what a reader calls it ("View open tabs"); `count` the tabs there are.
    pub fn new(
        key: impl Into<Key>,
        name: impl Into<String>,
        count: usize,
        action: impl Into<String>,
    ) -> Self {
        let key = key.into();
        let mut n = Node::control(
            key.clone(),
            name,
            action,
            Node::spacer(format!("{}/body", key.0)),
        )
        .role(Role::Button);
        if let Kind::Control(c) = &mut n.kind {
            c.part = Some(Box::new(Part::custom(crate::components::TabButton {
                count,
            })));
        }
        Self(n)
    }
    control_setters!();
}
