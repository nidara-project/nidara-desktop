// SPDX-License-Identifier: LGPL-3.0-or-later
//! The kit's public face (#1079): every piece an app builds with is a type named for what it is,
//! GTK's name wherever GTK has the same piece (`nk::Button`, `nk::Switch`, `nk::DropDown`),
//! built the same way: `new` with what it cannot do without, chained setters for the rest, and
//! into the tree through `Into<Node>`. An app never names a `Node` constructor; those are the
//! kit's own.
//!
//! Each type offers only the setters that mean something for it. The setters every piece has
//! (its size and how it shares a stack's room) are `Widget`'s, in `nk::prelude`.
use crate::assemblies::FontChoice;
pub use crate::components::Arrangement;
use crate::components::{
    ButtonAppearance, Disclosure, EditableField, ListSource, LongList, RowMark, Search,
    TableColumn, TableMode, TableSort, TableSource,
};
use crate::components::{CapacityInk, CapacityPart, MapLabels, MapMarker, MapShapes, MapView};
pub use crate::components::{ControlArea, ControlRange, CountBadge, ProgressBar, Shape, hand_over};
use crate::tokens::Space;
use crate::view::{
    Align, Cell, Corner, FixedState, Ink, Justify, Key, Kind, Node, Padding, Role,
    SliderEnd as EndSpec, Wash,
};
use crate::{Part, Value};
use nk_text::TextStyle;

/// What every piece of the kit can be asked, whatever it is.
pub trait Widget: Into<Node> + Sized {
    #[doc(hidden)]
    fn map(self, f: impl FnOnce(Node) -> Node) -> Self;
    /// Takes a share of the room its stack has left on the main axis.
    fn grow(self) -> Self {
        self.map(Node::grow)
    }
    /// Laid out at this width, from a token, whatever its content measures.
    fn width(self, px: f64) -> Self {
        self.map(|n| n.width(px))
    }
    /// Laid out at this height, from a token, whatever its content measures.
    fn height(self, px: f64) -> Self {
        self.map(|n| n.height(px))
    }
    /// At least the kit's row height, taller when its content is.
    fn row_floor(self) -> Self {
        self.map(Node::row_floor)
    }
    /// Room kept around it in logical pixels, from a surface's own measured tokens
    /// (`Node::margin_resolved`).
    fn margin_resolved(self, top: f64, right: f64, bottom: f64, left: f64) -> Self {
        self.map(|n| n.margin_resolved(top, right, bottom, left))
    }
    /// Decoration: laid out and drawn, but no reader node of its own.
    fn presentational(self) -> Self {
        self.map(Node::presentational)
    }
    /// Made of glass, in its own shape (`Node::glass`): `nk::Button::new(…).glass()` is the
    /// glass button, `nk::Button::new(…)` the one for content.
    fn glass(self) -> Self {
        self.map(Node::glass)
    }
    /// What a tooltip says of it, after the pointer rests on it; also its description for a
    /// reader (VIEW.md §27).
    fn tooltip(self, text: impl Into<String>) -> Self {
        self.map(|n| n.tooltip(text))
    }
    /// A tooltip that points at it, on a glass bubble (VIEW.md §27).
    fn pointing_tooltip(self, text: impl Into<String>) -> Self {
        self.map(|n| n.pointing_tooltip(text))
    }
}

/// A type holding a built node, with the setters that apply to it.
macro_rules! widget {
    ($(#[$m:meta])* $name:ident) => {
        $(#[$m])*
        #[derive(Clone, Debug)]
        #[must_use]
        pub struct $name(Node);
        impl From<$name> for Node {
            fn from(w: $name) -> Node {
                w.0
            }
        }
        impl Widget for $name {
            fn map(self, f: impl FnOnce(Node) -> Node) -> Self {
                Self(f(self.0))
            }
        }
    };
}
/// Setters that pass straight to the node.
macro_rules! setters {
    ($($(#[$m:meta])* $name:ident($($arg:ident: $ty:ty),*);)*) => {
        $($(#[$m])* pub fn $name(self, $($arg: $ty),*) -> Self {
            Self(self.0.$name($($arg),*))
        })*
    };
}
macro_rules! stack_setters {
    () => {
        setters! {
            /// The space between its children, a spacing token.
            gap(s: Space);
            padding(p: Padding);
            /// Where its children sit on the main axis when they do not fill it.
            justify(j: Justify);
            /// How its children sit across it.
            align(a: Align);
        }
    };
}
macro_rules! control_setters {
    () => {
        setters! {
            enabled(on: bool);
            /// What a reader says after its name.
            description(text: impl Into<String>);
            /// Drawn only while `pane` is hovered or holds the focus.
            revealed_with(pane: impl Into<Key>);
            /// FixedState in `state` for good: the gallery's states side by side.
            shown(state: FixedState);
            /// The pointer passes through it; keys and readers still reach it.
            keys_only();
            corner(corner: Corner);
            wash(w: Wash);
            /// An application payload carried with its activation.
            value(value: Value);
        }
    };
}

widget!(
    /// Children one beside the other (SwiftUI's `HStack`).
    Row
);
impl Row {
    pub fn new(key: impl Into<Key>, children: Vec<Node>) -> Self {
        Self(Node::row(key, children))
    }
    stack_setters!();
}
/// One page of a [PageDeck]: its key in the deck, and its content when it is the one on show.
#[derive(Clone, Debug)]
#[must_use]
pub struct DeckPage {
    key: Key,
    page: Option<Node>,
}
impl DeckPage {
    pub fn new(key: impl Into<Key>, page: impl Into<Node>) -> Self {
        Self {
            key: key.into(),
            page: Some(page.into()),
        }
    }
    /// A page the deck holds but does not show: it is not built, and its retained state (scroll
    /// positions, field text) waits for it. A deck of ten pages builds one.
    pub fn lazy(key: impl Into<Key>) -> Self {
        Self {
            key: key.into(),
            page: None,
        }
    }
}
widget!(
    /// Pages of which one shows at a time (`Gtk.Stack`, `Adw.ViewStack`; VIEW.md §20). A hidden
    /// page keeps its scroll positions and field state until the app removes it from the deck,
    /// and a page coming on show fades in with the kit's motion tokens.
    PageDeck
);
impl PageDeck {
    /// `visible` is the key of the page on show, which must be one of `pages` and carry its
    /// content; any other page may be [DeckPage::lazy].
    pub fn new(key: impl Into<Key>, visible: impl Into<Key>, pages: Vec<DeckPage>) -> Self {
        let key = key.into();
        let visible = visible.into();
        let keys: Vec<Key> = pages.iter().map(|p| p.key.clone()).collect();
        let unique = keys.iter().collect::<std::collections::HashSet<_>>().len() == keys.len();
        let page = pages
            .into_iter()
            .find(|p| p.key == visible)
            .and_then(|p| p.page);
        let page = match (unique, page) {
            (true, Some(page)) => page,
            (false, _) => {
                crate::diagnostics::critical(format!("page deck {} repeats a page key", key.0));
                Node::spacer(format!("{}/missing", key.0))
            }
            (true, None) => {
                crate::diagnostics::critical(format!(
                    "page deck {} shows {}, which it holds no content for",
                    key.0, visible.0
                ));
                Node::spacer(format!("{}/missing", key.0))
            }
        };
        Self(Node::deck(key, visible, keys, page))
    }
    /// Whether a page coming on show fades in (the default). Off, it appears at once.
    pub fn fade(mut self, on: bool) -> Self {
        if let Kind::Stack(s) = &mut self.0.kind
            && let Some(d) = &mut s.deck
        {
            d.fade = on;
        }
        self
    }
    /// Whether a page coming on show also slides in from its side (`Gtk.Stack`'s
    /// `slide-left-right`): from the end for a page later in the deck, from the start for an
    /// earlier one. Off by default.
    pub fn slide(mut self, on: bool) -> Self {
        if let Kind::Stack(s) = &mut self.0.kind
            && let Some(d) = &mut s.deck
        {
            d.slide = on;
        }
        self
    }
}
/// One page of a [NavigationStack]: its key, its title, and its content when it is on top.
#[derive(Clone, Debug)]
#[must_use]
pub struct NavigationPage {
    key: Key,
    title: String,
    page: Option<Node>,
}
impl NavigationPage {
    pub fn new(key: impl Into<Key>, title: impl Into<String>, page: impl Into<Node>) -> Self {
        Self {
            key: key.into(),
            title: title.into(),
            page: Some(page.into()),
        }
    }
    /// A page under the top one: not built, its retained state kept until it is popped.
    pub fn lazy(key: impl Into<Key>, title: impl Into<String>) -> Self {
        Self {
            key: key.into(),
            title: title.into(),
            page: None,
        }
    }
}
widget!(
    /// Pages pushed one over another, the top one on show (`Adw.NavigationView`, SwiftUI's
    /// `NavigationStack`, VIEW.md §21). The app holds the path; pushing slides the new page
    /// in from the end, popping brings the one under it back from the start with the state
    /// it had. In a window, the frame's back button and title serve it (`Page { title,
    /// can_back }`); in a dialog, [NavigationStack::header] draws its own.
    NavigationStack
);
impl NavigationStack {
    /// `path` is bottom first; its last page is on top and must carry its content. The window's
    /// frame gives it a back button and a title.
    pub fn new(key: impl Into<Key>, path: Vec<NavigationPage>) -> Self {
        Self(Self::deck(key.into(), path).0)
    }
    /// The same, with its own header for where no frame gives one (a dialog): a back button
    /// named after the page under the top one, which reports `back`, and the top page's title.
    pub fn with_header(
        key: impl Into<Key>,
        path: Vec<NavigationPage>,
        back: impl Into<String>,
        title: TextStyle,
        label: TextStyle,
    ) -> Self {
        let key = key.into();
        let (deck, titles) = Self::deck(key.clone(), path);
        let k = |s: &str| format!("{}/{s}", key.0);
        let mut header = vec![];
        if let [.., under, _] = titles.as_slice() {
            header.push(
                Button::with_child(
                    k("back"),
                    format!("Back to {under}"),
                    back,
                    Row::new(
                        k("back/content"),
                        vec![
                            Image::new(k("back/glyph"), "nd-pan-start", 16.).into(),
                            Label::new(k("back/label"), under.clone(), label).into(),
                        ],
                    )
                    .gap(Space::S1)
                    .align(crate::Align::Center),
                )
                .into(),
            );
        }
        if let Some(top) = titles.last() {
            header.push(Label::new(k("title"), top.clone(), title).lines(1).into());
        }
        let header = Row::new(k("header"), header)
            .gap(Space::S3)
            .align(crate::Align::Center);
        Self(
            Column::new(k("column"), vec![header.into(), deck.grow()])
                .gap(Space::S3)
                .into(),
        )
    }
    fn deck(key: Key, path: Vec<NavigationPage>) -> (Node, Vec<String>) {
        let Some(top) = path.last() else {
            crate::diagnostics::critical(format!("navigation stack {} has no page", key.0));
            return (Node::spacer(format!("{}/missing", key.0)), vec![]);
        };
        let visible = top.key.clone();
        let titles = path.iter().map(|p| p.title.clone()).collect();
        let pages = path
            .into_iter()
            .map(|p| DeckPage {
                key: p.key,
                page: p.page,
            })
            .collect();
        (
            PageDeck::new(key, visible, pages).slide(true).into(),
            titles,
        )
    }
}
/// One tab of a [TabView]: its key, its title, and its page when it is the one on show.
#[derive(Clone, Debug)]
#[must_use]
pub struct Tab {
    key: Key,
    title: String,
    icon: Option<String>,
    closable: bool,
    page: Option<Node>,
}
impl Tab {
    pub fn new(key: impl Into<Key>, title: impl Into<String>, page: impl Into<Node>) -> Self {
        Self {
            key: key.into(),
            title: title.into(),
            icon: None,
            closable: true,
            page: Some(page.into()),
        }
    }
    /// A tab whose page is not on show: not built, its retained state kept until the tab is
    /// closed (§20).
    pub fn lazy(key: impl Into<Key>, title: impl Into<String>) -> Self {
        Self {
            key: key.into(),
            title: title.into(),
            icon: None,
            closable: true,
            page: None,
        }
    }
    /// An `nd-` glyph before its title.
    pub fn icon(mut self, name: impl Into<String>) -> Self {
        self.icon = Some(name.into());
        self
    }
    /// No close button on this tab, though the others have one (`Adw.TabPage:pinned`'s).
    pub fn fixed(mut self) -> Self {
        self.closable = false;
        self
    }
}
/// Pages shown one at a time under a strip of their tabs (`Adw.TabView` with its `Adw.TabBar`,
/// `Gtk.Notebook`, SwiftUI's `TabView`, VIEW.md §26). The app holds the tabs and which one
/// shows; the strip reports a tab chosen, and with [TabView::close] a tab closed, by its key
/// in `Value::Text`. The pages keep their state while hidden, as a [PageDeck]'s do.
#[derive(Clone, Debug)]
#[must_use]
pub struct TabView {
    key: Key,
    name: String,
    tabs: Vec<Tab>,
    selected: Key,
    choose: String,
    close: Option<(String, String)>,
    enabled: bool,
    overview: Option<TabOverview>,
}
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
            c.part = Some(Box::new(Part::TabButton(crate::components::TabButton {
                count,
            })));
        }
        Self(n)
    }
    control_setters!();
}
impl TabView {
    /// `selected` is the key of the tab on show, which must be one of `tabs` and carry its
    /// page; `name` is what a reader calls the strip; `choose` is reported with a tab's key
    /// when it is chosen.
    pub fn new(
        key: impl Into<Key>,
        name: impl Into<String>,
        tabs: Vec<Tab>,
        selected: impl Into<Key>,
        choose: impl Into<String>,
    ) -> Self {
        Self {
            key: key.into(),
            name: name.into(),
            tabs,
            selected: selected.into(),
            choose: choose.into(),
            close: None,
            enabled: true,
            overview: None,
        }
    }
    /// The overview of its tabs, in its place while open (VIEW.md §30).
    pub fn overview(mut self, overview: TabOverview) -> Self {
        self.overview = Some(overview);
        self
    }
    /// The overview's page key, under the view's `key`.
    pub fn overview_key(key: &Key) -> Key {
        format!("{}/overview", key.0).into()
    }
    /// Tabs with a close button, which reports `action` with the tab's key, as Delete on the
    /// strip does for the chosen one. `label` is what a reader calls the button before the
    /// tab's title ("Close"), in the app's language.
    pub fn close(mut self, action: impl Into<String>, label: impl Into<String>) -> Self {
        self.close = Some((action.into(), label.into()));
        self
    }
    pub fn enabled(mut self, on: bool) -> Self {
        self.enabled = on;
        self
    }
    /// The strip's key, under the view's `key`: to give it the focus.
    pub fn strip_key(key: &Key) -> Key {
        format!("{}/tabs", key.0).into()
    }
}
impl From<TabView> for Node {
    fn from(v: TabView) -> Node {
        let selected = match v.tabs.iter().position(|t| t.key == v.selected) {
            Some(i) => i,
            None => {
                if !v.tabs.is_empty() {
                    crate::diagnostics::critical(format!(
                        "tab view {} shows {}, which is not one of its tabs",
                        v.key.0, v.selected.0
                    ));
                }
                0
            }
        };
        let (close, close_label) = v.close.map_or((None, String::new()), |(a, l)| (Some(a), l));
        let pages_key: Key = format!("{}/pages", v.key.0).into();
        let mut focus = None;
        let overview = v.overview.filter(|o| o.open).map(|o| {
            let query = o.search.as_ref().map_or("", |s| s.1.as_str());
            let cards: Vec<_> = v
                .tabs
                .iter()
                .enumerate()
                .filter(|(_, t)| TabOverview::matches(query, &t.title))
                .map(|(i, t)| crate::components::TabCardSpec {
                    key: t.key.clone(),
                    title: t.title.clone(),
                    icon: t.icon.clone(),
                    closable: t.closable,
                    current: i == selected,
                    picture: crate::components::thumbnail_id(&v.key, &t.key),
                })
                .collect();
            let grid: Key = format!("{}/grid", TabView::overview_key(&v.key).0).into();
            focus = cards
                .iter()
                .position(|c| c.current)
                .map(|i| crate::components::TabGrid::card_key(&grid, i));
            Node::drawing(
                grid,
                Part::TabGrid(crate::components::TabGrid {
                    name: o.name.clone(),
                    cards,
                    choose: v.choose.clone(),
                    close: close.clone(),
                    close_label: close_label.clone(),
                    toggle: o.toggle.clone(),
                    search: o.search.clone(),
                    new_tab: o.new_tab.clone(),
                    no_matches: o.no_matches.clone(),
                }),
            )
        });
        let open = overview.is_some();
        let strip_key = TabView::strip_key(&v.key);
        let mut strip = Node::control(
            strip_key.clone(),
            v.name.clone(),
            v.choose.clone(),
            Node::spacer(format!("{}/body", strip_key.0)),
        )
        .enabled(v.enabled);
        if let Kind::Control(c) = &mut strip.kind {
            c.part = Some(Box::new(Part::TabStrip(crate::components::TabStrip {
                previews: Some(Box::new(crate::components::TabPreviews {
                    group: v.key.clone(),
                    source: pages_key.clone(),
                    open,
                    focus,
                })),
                name: v.name,
                tabs: v
                    .tabs
                    .iter()
                    .map(|t| crate::components::TabSpec {
                        key: t.key.clone(),
                        title: t.title.clone(),
                        icon: t.icon.clone(),
                        closable: t.closable,
                    })
                    .collect(),
                selected,
                choose: v.choose.clone(),
                close: close.clone(),
                close_label: close_label.clone(),
                enabled: v.enabled,
            })));
            // Its tabs and close buttons take the pointer and the keys; the strip is a reader's
            // tab list only.
            c.pointer = false;
            c.keys = false;
        }
        let pages = if v.tabs.is_empty() && overview.is_none() {
            Node::spacer(pages_key)
        } else {
            let shown = match &overview {
                Some(_) => TabView::overview_key(&v.key),
                None => v.tabs[selected].key.clone(),
            };
            let mut pages: Vec<DeckPage> = v
                .tabs
                .into_iter()
                .map(|t| DeckPage {
                    key: t.key,
                    page: t.page,
                })
                .collect();
            if let Some(o) = overview {
                pages.push(DeckPage {
                    key: TabView::overview_key(&v.key),
                    page: Some(o),
                });
            }
            // A tab's page comes at once, as GTK's do: the strip already says which it is. So
            // does the overview, with the focus on the card of the tab that was on show.
            PageDeck::new(pages_key, shown, pages).fade(false).into()
        };
        // While the overview is open the strip is out of the way: every tab is in the grid.
        let strip = Node::reveal(format!("{}/reveal", strip_key.0), !open, strip);
        Column::new(v.key, vec![strip, pages.grow()])
            .gap(Space::S2)
            .into()
    }
}
widget!(
    /// An app's windows, each its picture over its title, to choose one (the dock's window
    /// chooser; GNOME's and macOS's windows of an app, VIEW.md §31). At most the tokens' columns
    /// across, then rows, scrolling when it is given less height. Choosing window `n` reports
    /// `action` with `Value::Index(n)`. Usually the content of a popover pointing at the app.
    WindowChooser
);
impl WindowChooser {
    /// `name` is what a reader calls the list (the app's name); `icon` the picture identifier
    /// of the app's icon, shown for a window with no picture of its own.
    pub fn new(
        key: impl Into<Key>,
        name: impl Into<String>,
        action: impl Into<String>,
        windows: Vec<crate::components::WindowEntry>,
        icon: Option<String>,
    ) -> Self {
        Self(Node::drawing(
            key,
            Part::WindowChooser(crate::components::WindowChooser {
                name: name.into(),
                action: action.into(),
                windows,
                icon,
                marks: false,
                chosen: None,
                across: None,
            }),
        ))
    }
    /// At most `n` across (`Gtk.FlowBox`'s max-children-per-line), for a place narrower than
    /// the view that holds it: the chooser sees only the view's width.
    pub fn columns(mut self, n: usize) -> Self {
        if let Kind::Drawing(d) = &mut self.0.kind
            && let Part::WindowChooser(c) = d.part.as_mut()
        {
            c.across = Some(n);
        }
        self
    }
    /// It marks its choice instead of taking it, `chosen` the marked window: a share
    /// dialog's first step, whose own button takes it (#1194). Choosing still reports
    /// `action` with `Value::Index(n)`; the app marks `n`.
    pub fn marking(mut self, chosen: Option<usize>) -> Self {
        if let Kind::Drawing(d) = &mut self.0.kind
            && let Part::WindowChooser(c) = d.part.as_mut()
        {
            c.marks = true;
            c.chosen = chosen;
        }
        self
    }
    /// How wide it asks to be with `windows` windows: for a popover's `widest`.
    pub fn width(tokens: &crate::Tokens, windows: usize) -> f64 {
        let t = tokens.chooser;
        windows.clamp(1, t.columns) as f64 * (t.picture.0 + 2. * t.padding)
    }
}
widget!(
    /// Children one under the other (SwiftUI's `VStack`).
    Column
);
impl Column {
    /// Centre this column in a vertical stack, filling up to the supplied
    /// width including padding. Use the window's content token for forms.
    pub fn centered_width(self, limit: f64) -> Self {
        Self(self.0.max_width(limit))
    }
    pub fn new(key: impl Into<Key>, children: Vec<Node>) -> Self {
        Self(Node::column(key, children))
    }
    stack_setters!();
}
widget!(
    /// A base and layers placed over it; the base alone gives the size (`Gtk.Overlay`).
    Overlay
);
impl Overlay {
    pub fn new(key: impl Into<Key>, base: impl Into<Node>) -> Self {
        Self(Node::overlay(key, base.into()))
    }
    /// A layer aligned on each axis within the base, `inset` from its edges; the last added is
    /// drawn on top.
    pub fn layer(self, across: Align, down: Align, inset: Padding, child: impl Into<Node>) -> Self {
        Self(self.0.layer(across, down, inset, child.into()))
    }
    /// A layer at its natural size, its top-left `(x, y)` from the base's.
    pub fn layer_at(self, x: f64, y: f64, child: impl Into<Node>) -> Self {
        Self(self.0.layer_at(x, y, child.into()))
    }
    /// A layer placed exactly at `frame` (x, y from the base's top-left, then its size), off
    /// the device-pixel grid, it and all it holds: for what moves continuously, as a dock's
    /// magnified icons do. Anything that rests stays on the grid (`layer`, `layer_at`).
    pub fn layer_in(self, frame: crate::Rect, child: impl Into<Node>) -> Self {
        Self(self.0.layer_in(frame, child.into()))
    }
}
widget!(
    /// Tiles on a grid of square cells: `columns` cells of `unit`, `gap` apart (`Gtk.Grid`).
    Grid
);
widget!(
    /// Direct children anchored to their parent or to siblings by key.
    ConstraintLayout
);
impl ConstraintLayout {
    /// Reject ambiguous keys, unknown siblings and cycles before building a node.
    pub fn new(key: impl Into<Key>, items: Vec<crate::constraint::Item>) -> Result<Self, String> {
        Ok(Self(Node::new(key, Kind::Constraints(items.try_into()?))))
    }
}
impl Grid {
    pub fn new(key: impl Into<Key>, columns: usize, unit: f64, gap: f64, cells: Vec<Cell>) -> Self {
        Self(Node::grid(key, columns, unit, gap, cells))
    }
}
widget!(
    /// Its child through a viewport, scrolled vertically (AppKit's `NSScrollView`).
    Scroll
);
impl Scroll {
    pub fn new(key: impl Into<Key>, child: impl Into<Node>) -> Self {
        Self(Node::scroll(key, child.into()))
    }
    /// Something floats over its top `px` (a search over a grid): what is brought into view
    /// lands below it, and the bar starts below it.
    pub fn floating_top(mut self, px: f64) -> Self {
        if let Kind::Scroll(s) = &mut self.0.kind {
            s.floating = px.max(0.);
        }
        self
    }
    /// Give the child at least the region's height (`GtkScrolledWindow` hands its child the
    /// viewport): a column inside can then centre a short page with `justify` and still
    /// scroll a long one.
    pub fn fill(mut self) -> Self {
        if let Kind::Scroll(s) = &mut self.0.kind {
            s.fill = true;
        }
        self
    }
}
widget!(
    /// Something that opens and closes in place, unrolling downward (`Gtk.Revealer`).
    Revealer
);
impl Revealer {
    pub fn new(key: impl Into<Key>, open: bool, child: impl Into<Node>) -> Self {
        Self(Node::reveal(key, open, child.into()))
    }
}
widget!(
    /// A card on the window's own background that groups rows (`nk::ListRow`), in any app.
    Group
);
widget!(
    /// A heading over a group of rows and an optional note under it, both aligned with the
    /// text of plain list rows (`Adw.PreferencesGroup`, SwiftUI's `Section`). Its parts sit
    /// close together; sections stand [`Section::SPACING`] apart in their stack, so each
    /// heading and note reads with its own group.
    Section
);
impl Section {
    /// The gap between sections in a stack: twice the gap inside one.
    pub const SPACING: Space = Space::S6;
    /// The gap between a section's heading, group and note.
    const INNER: Space = Space::S2;
    pub fn new(key: impl Into<Key>, title: Label, group: Group) -> Self {
        Self(Node::column(key, vec![section_text(title), group.into()]).gap(Self::INNER))
    }
    /// A note under the group (a footer). It wraps to the section's width and lines up with
    /// the heading, so a long note never widens the section.
    pub fn footer(mut self, note: Label) -> Self {
        if let Kind::Stack(stack) = &mut self.0.kind {
            stack.children.push(section_text(note.wrap()));
        }
        self
    }
}
/// A section's heading or note, inset to the rows' text.
fn section_text(label: Label) -> Node {
    let inset = Some(crate::view::ROW_INSET);
    label.0.margin(Padding {
        left: inset,
        right: inset,
        ..Padding::default()
    })
}
impl Group {
    /// The radius of a group's card: `components.json` `common.groupRadius` is this step.
    pub const CORNER: Corner = Corner::Token(crate::Radius::Md);
    /// A control given as the whole child (a card that is one button) fills the card, so its
    /// hover, press and focus take the card's corner rather than a button's pill; marked (a
    /// radio of several cards), the view paints it chosen (`choices.card`).
    pub fn new(key: impl Into<Key>, child: impl Into<Node>) -> Self {
        let child = child.into();
        let child = if matches!(child.kind, Kind::Control(_)) {
            child.card().corner(Self::CORNER)
        } else {
            child
        };
        Self(Node::group(key, child))
    }
}
widget!(
    /// A frame around its child (`Gtk.Frame`, `NSBox`, SwiftUI's `GroupBox`): a background and
    /// a border the view paints (`FrameStyle`), or, with `.glass()`, one piece of Hyalo glass.
    Frame
);
impl Frame {
    /// A glass frame's state budget: Hyalo lays at most this many washes over one shape
    /// (`render/glass_gl.rs`, `STATE_MAX`).
    pub const BUDGET: usize = 8;
    pub fn new(key: impl Into<Key>, corner: Corner, child: impl Into<Node>) -> Self {
        Self(Node::frame(key, corner, child.into()))
    }
    setters! {
        /// Its glass and content formed at `o`.
        opacity(o: f64);
        corner(corner: Corner);
        /// A notice a reader is told of as it appears (a banner), `alert` when urgent.
        notice(name: impl Into<String>, description: impl Into<String>, alert: bool);
        /// One piece of Hyalo glass, in place of its painted background and border.
        glass();
        /// With `glass`, over what its own surface draws: a toolbar on a picture, a map's
        /// buttons. The glass then shows that content.
        over_content();
    }
}
widget!(
    /// Empty room that takes what its stack leaves.
    Spacer
);
impl Spacer {
    pub fn new(key: impl Into<Key>) -> Self {
        Self(Node::spacer(key))
    }
}
widget!(
    /// Stands in for a row left unbuilt outside a scroll region's window, at the height
    /// `ViewState::rect` gave it when it was built.
    Placeholder
);
impl Placeholder {
    pub fn new(key: impl Into<Key>, height: f64) -> Self {
        Self(Node::placeholder(key, height))
    }
}
widget!(
    /// Text (`Gtk.Label`). One line and never cut unless `lines` says it comes from outside.
    Label
);
impl Label {
    pub fn new(key: impl Into<Key>, text: impl Into<String>, style: TextStyle) -> Self {
        Self(Node::text(key, text, style))
    }
    /// Wrap the whole label, including individual long words when needed.
    pub fn wrap(self) -> Self {
        self.lines(usize::MAX)
    }
    setters! {
        ink(ink: Ink);
        /// Text from outside: wrapped to `n` lines and ended in an ellipsis.
        lines(n: usize);
        /// At least `n` lines tall however few it fills.
        reserve(n: usize);
        /// As wide as the widest of `texts`, so a changing value never moves its neighbours.
        room(texts: Vec<String>);
        /// Not drawn while `pane` is hovered or holds the focus; it keeps its room.
        hidden_with(pane: impl Into<Key>);
    }
}
widget!(
    /// An interface glyph by its `nd-` name (`Gtk.Image`).
    Image
);
impl Image {
    pub fn new(key: impl Into<Key>, name: impl Into<String>, size: f64) -> Self {
        Self(Node::icon(key, name, size))
    }
    /// A raster previously supplied to the window under this identifier.
    pub fn picture(mut self) -> Self {
        if let Kind::Icon(icon) = &mut self.0.kind {
            icon.picture = true;
        }
        self
    }
    /// Use the application icon theme, with a Nidara interface glyph as the fallback.
    pub fn app_theme(mut self, fallback: impl Into<String>) -> Self {
        if let Kind::Icon(icon) = &mut self.0.kind {
            icon.app_fallback = Some(fallback.into());
        }
        self
    }
    setters! {
        ink(ink: Ink);
        /// Its ink at `alpha` of its own opacity.
        alpha(alpha: f64);
    }
}
widget!(
    /// A fact about what it sits beside, in a pill: "Sandboxed", "Custom icon" (a status badge;
    /// GTK composes one from a label, AppKit from a text field). Never a control: no pointer,
    /// no Tab stop, no hover, and neutral, since the accent marks selection and never a status.
    /// Its text is read where it stands, or as part of the activatable row it lies in.
    Badge
);
impl Badge {
    /// `text` in `style`: the type scale's Caption at Medium weight, as the kit's own are.
    pub fn new(key: impl Into<Key>, text: impl Into<String>, style: TextStyle) -> Self {
        Self(Node::badge(key, text, style))
    }
    /// A glyph before its text, by its `nd-` name, when the fact has a symbol of its own.
    pub fn icon(mut self, name: impl Into<String>) -> Self {
        if let Kind::Drawing(d) = &mut self.0.kind
            && let Part::Badge(b) = d.part.as_mut()
        {
            b.icon = Some(name.into());
        }
        self
    }
}
widget!(
    /// The keys of a keyboard shortcut, each on a keycap: Ctrl, Shift, N (`Gtk.ShortcutLabel`;
    /// a menu's key equivalent in AppKit). Never a control. A reader hears it once, as
    /// "Ctrl+Shift+N" (VIEW.md §29).
    ShortcutHint
);
impl ShortcutHint {
    /// `accelerator` in GTK's syntax (`<Control><Shift>n`, `<Primary>q`, `F1`; shortcuts that
    /// do the same separated by spaces), in `style`: the type scale's Caption, as the
    /// shortcuts dialog's are.
    pub fn new(key: impl Into<Key>, accelerator: &str, style: TextStyle) -> Self {
        Self(Node::shortcut_hint(key, accelerator, style))
    }
}
widget!(
    /// Work going on whose length is not known (`Gtk.Spinner`, `Adw.Spinner`): an arc turning
    /// over a faint ring, `size` across. Drawn, never a control. It says nothing to a reader
    /// on its own: put the words that say what is loading beside it, or in the empty state it
    /// stands in (VIEW.md §22).
    Spinner
);
impl Spinner {
    pub fn new(key: impl Into<Key>, size: f64) -> Self {
        Self(Node::spinner(key, size))
    }
}
widget!(
    /// A view with nothing to show yet (`Adw.StatusPage`, SwiftUI's `ContentUnavailableView`):
    /// a large glyph, a title, an optional description and an optional thing to do about it (a
    /// button), centred in what it is given and growing into it. The texts wrap, centred, at
    /// most the tokens' width. Instead of the glyph it can hold a spinner, for a view still
    /// loading (VIEW.md §22).
    EmptyState
);
impl EmptyState {
    /// `title` in `title_style` (the type scale's Title2 at Bold, as `Adw.StatusPage`'s
    /// title), under the glyph named `icon` (an `nd-` interface name).
    pub fn new(
        key: impl Into<Key>,
        icon: impl Into<String>,
        title: impl Into<String>,
        title_style: TextStyle,
    ) -> Self {
        Self(
            Node::drawing(
                key,
                Part::EmptyState(crate::components::EmptyState {
                    art: crate::components::EmptyArt::Icon(icon.into()),
                    title: title.into(),
                    title_style,
                    description: None,
                    offer: None,
                    compact: false,
                }),
            )
            .grow(),
        )
    }
    fn edit(mut self, f: impl FnOnce(&mut crate::components::EmptyState)) -> Self {
        if let Kind::Drawing(d) = &mut self.0.kind
            && let Part::EmptyState(e) = d.part.as_mut()
        {
            f(e);
        }
        self
    }
    /// A line or two under the title, dimmer: what happened, or what to do.
    pub fn description(self, text: impl Into<String>, style: TextStyle) -> Self {
        let text = text.into();
        self.edit(|e| e.description = Some((text, style)))
    }
    /// What it offers to do about it, under the texts: usually a button.
    pub fn child(self, node: impl Into<Node>) -> Self {
        let node = Box::new(node.into());
        self.edit(|e| e.offer = Some(node))
    }
    /// A spinner instead of the glyph: the view is still loading.
    pub fn loading(self) -> Self {
        self.edit(|e| e.art = crate::components::EmptyArt::Spinner)
    }
    /// No glyph: only the texts.
    pub fn no_icon(self) -> Self {
        self.edit(|e| e.art = crate::components::EmptyArt::None)
    }
    /// The smaller glyph, for a pane or a popup rather than a page.
    pub fn compact(self) -> Self {
        self.edit(|e| e.compact = true)
    }
}
widget!(
    /// One part of a view in up to three forms, by the width class of the view it is in
    /// (`Adw.Breakpoint` with `Adw.MultiLayoutView`, SwiftUI's size classes): `compact` for a
    /// narrow view, `medium` and `expanded` from the tokens' widths; a form not given falls back
    /// to the next narrower one. Only the form for the width is in the tree, so a node with the
    /// same key in two forms keeps its state, its focus and its scroll when the window crosses
    /// a width (VIEW.md §24).
    Adaptive
);
impl Adaptive {
    pub fn new(key: impl Into<Key>, compact: impl Into<Node>) -> Self {
        Self(Node::drawing(
            key,
            Part::Adaptive(crate::components::Adaptive {
                compact: Box::new(compact.into()),
                medium: None,
                expanded: None,
            }),
        ))
    }
    fn edit(mut self, f: impl FnOnce(&mut crate::components::Adaptive)) -> Self {
        if let Kind::Drawing(d) = &mut self.0.kind
            && let Part::Adaptive(a) = d.part.as_mut()
        {
            f(a);
        }
        self
    }
    /// The form from the tokens' medium width.
    pub fn medium(self, node: impl Into<Node>) -> Self {
        let node = Box::new(node.into());
        self.edit(|a| a.medium = Some(node))
    }
    /// The form from the tokens' expanded width.
    pub fn expanded(self, node: impl Into<Node>) -> Self {
        let node = Box::new(node.into());
        self.edit(|a| a.expanded = Some(node))
    }
}
/// A short message for `nk::ToastOverlay` (`Adw.Toast`): what happened, optionally a button
/// to act on it (Undo), and a close button. It goes by itself after the tokens' time, or
/// `timeout`, or never with `stays` (VIEW.md §23).
#[derive(Clone, Debug)]
#[must_use]
pub struct Toast(crate::components::ToastSpec);
impl Toast {
    /// `id` is the app's own name for it, carried as the value of `dismiss`, which is reported
    /// when its time is up or it is closed; `close` is what a reader calls the close button.
    pub fn new(
        id: impl Into<String>,
        title: impl Into<String>,
        style: TextStyle,
        dismiss: impl Into<String>,
        close: impl Into<String>,
    ) -> Self {
        Self(crate::components::ToastSpec {
            id: id.into(),
            title: title.into(),
            style,
            button: None,
            close: close.into(),
            dismiss: dismiss.into(),
            timeout: crate::components::ToastTimeout::Default,
        })
    }
    /// A button that reports `action`: Undo, Open, Retry.
    pub fn button(mut self, label: impl Into<String>, action: impl Into<String>) -> Self {
        self.0.button = Some((label.into(), action.into()));
        self
    }
    /// Gone after `after` rather than the tokens' time.
    pub fn timeout(mut self, after: std::time::Duration) -> Self {
        self.0.timeout = crate::components::ToastTimeout::After(after);
        self
    }
    /// Stays until the app takes it away or it is closed.
    pub fn stays(mut self) -> Self {
        self.0.timeout = crate::components::ToastTimeout::Never;
        self
    }
}
widget!(
    /// A view with room for a toast at its bottom (`Adw.ToastOverlay`): `content` as it is,
    /// and over it the toast the app has on show, if any. The kit brings it in and out on
    /// glass, says it to a reader, and reports its dismiss action when its time is up or it is
    /// closed; the time waits while the pointer or the focus is on it. One at a time: an app
    /// with several queues them in its model and shows the next when one is dismissed
    /// (VIEW.md §23).
    ToastOverlay
);
impl ToastOverlay {
    pub fn new(key: impl Into<Key>, content: impl Into<Node>, toast: Option<Toast>) -> Self {
        Self(
            Node::drawing(
                key,
                Part::ToastOverlay(crate::components::ToastOverlay {
                    toast: toast.map(|t| t.0),
                    content: Box::new(content.into()),
                }),
            )
            .grow(),
        )
    }
}
widget!(
    /// A person's picture, `size` across, cut to a circle (`Adw.Avatar`): the raster supplied
    /// under `picture`'s identifier when there is one, the default avatar glyph when there is
    /// not. Decoration to a reader: the name next to it, or the button it is in, says who.
    Avatar
);
impl Avatar {
    pub fn new(key: impl Into<Key>, size: f64) -> Self {
        let mut node = Node::icon(key, AVATAR_GLYPH, size).presentational();
        if let Kind::Icon(icon) = &mut node.kind {
            icon.round = true;
        }
        Self(node)
    }
    /// The raster supplied to the surface under `id` (`Window::set_pictures`,
    /// `Glyphs::set_pictures`); the default glyph while it is missing.
    pub fn picture(mut self, id: impl Into<String>) -> Self {
        if let Kind::Icon(icon) = &mut self.0.kind {
            icon.name = id.into();
            icon.picture = true;
            icon.app_fallback = Some(AVATAR_GLYPH.into());
        }
        self
    }
    /// A dot on its lower right: something about the person shown on their picture (on the
    /// login screen, that their session is open). Say it to readers too.
    pub fn mark(mut self, on: bool) -> Self {
        if let Kind::Icon(icon) = &mut self.0.kind {
            icon.mark = on;
        }
        self
    }
}
widget!(
    /// A person with no picture (`Adw.Avatar`'s text): the initials of their name on a disc
    /// `size` across, whose colour is the name's own and the same everywhere. With no name
    /// yet, the default avatar glyph. Decoration to a reader, as `Avatar` is.
    InitialsAvatar
);
impl InitialsAvatar {
    /// `style` gives the family; the size and the least weight are the avatar's.
    pub fn new(key: impl Into<Key>, name: impl Into<String>, size: f64, style: TextStyle) -> Self {
        Self(Node::drawing(
            key,
            Part::Initials(crate::components::Initials {
                name: name.into(),
                size,
                style,
            }),
        ))
    }
}
const AVATAR_GLYPH: &str = "nd-avatar-default";
widget!(
    /// A picture shown at a size (`Gtk.Picture`; AppKit's `NSImageView`): the raster supplied
    /// under `picture`'s identifier (`Window::set_pictures`), filling its frame (cover) and
    /// cut to its corner, in the kit's border; the frame's background until it is supplied. A
    /// reader hears an image, by `description`.
    Picture
);
impl Picture {
    /// `size` is the frame's, border included: the caller's, from its own tokens.
    pub fn new(
        key: impl Into<Key>,
        picture: impl Into<String>,
        description: impl Into<String>,
        size: (f64, f64),
    ) -> Self {
        Self(Node::drawing(
            key,
            Part::Picture(crate::components::Picture {
                picture: picture.into(),
                description: description.into(),
                size,
            }),
        ))
    }
}
widget!(
    /// Pictures to choose one of (a `Gtk.FlowBox` of picture buttons; GNOME Settings'
    /// backgrounds): tiles in rows of `columns`, the chosen one in the accent's border. A reader
    /// hears a list box of options; the arrows move the focus across the rows and down the
    /// columns, and Enter, Space or a click chooses. Choosing tile `n` reports `action` with
    /// `Value::Index(n)`, as `ListBox` does. Its tiles are `{key}/{n}`.
    ///
    /// `pictures` are each tile's raster identifier (`Window::set_pictures`) and what a
    /// reader calls it. The tile's size is the kit's: decode each picture at
    /// `Tokens::picture.grid.decode`.
    PictureGrid
);
impl PictureGrid {
    pub fn new(
        key: impl Into<Key>,
        name: impl Into<String>,
        action: impl Into<String>,
        pictures: Vec<(String, String)>,
        chosen: Option<usize>,
        columns: usize,
    ) -> Self {
        Self(Node::drawing(
            key,
            Part::PictureGrid(crate::components::PictureGrid {
                name: name.into(),
                pictures,
                chosen,
                action: action.into(),
                columns: columns.max(1),
                disabled: false,
                shown: Vec::new(),
            }),
        ))
    }
    pub fn enabled(mut self, on: bool) -> Self {
        if let Kind::Drawing(d) = &mut self.0.kind
            && let Part::PictureGrid(g) = d.part.as_mut()
        {
            g.disabled = !on;
        }
        self
    }
    setters! {
        /// Gallery fixture: tile `index` shown in `shown` for good.
        sample_state(index: usize, shown: FixedState);
    }
}
/// What an image cropper keeps: a square of the picture, in its own pixels.
pub use crate::components::Crop;
/// A picture framed for an avatar (GNOME Settings' crop area; AppKit's `IKPictureTaker`):
/// the picture in a square, veiled outside the circle the avatar shows, moved by dragging it
/// or with the arrows; under it the zoom slider, between the zoom glyphs. The app owns the
/// square: each change is reported on `action` as it happens, and `ImageCropper::apply` says
/// what it moves the square to. Its side is the kit's (`cropper.size`).
#[derive(Clone, Debug)]
#[must_use]
pub struct ImageCropper(crate::components::Cropper);
impl ImageCropper {
    /// `picture` is the raster's identifier (`Window::set_pictures`), `size` the picture's
    /// own pixels (the raster may be a smaller preview), `crop` the square shown. `name` is
    /// what a reader calls the picture, `zoom` what it calls the slider.
    pub fn new(
        key: impl Into<Key>,
        name: impl Into<String>,
        zoom: impl Into<String>,
        action: impl Into<String>,
        picture: impl Into<String>,
        size: (u32, u32),
        crop: Crop,
    ) -> Self {
        Self(crate::components::Cropper {
            owner: key.into(),
            name: name.into(),
            zoom: zoom.into(),
            description: String::new(),
            action: action.into(),
            disabled: false,
            area: crate::components::CropArea {
                picture: picture.into(),
                size,
                crop: crop.kept(size),
            },
        })
    }
    /// What a reader is told after its name: how the picture is moved.
    pub fn description(mut self, text: impl Into<String>) -> Self {
        self.0.description = text.into();
        self
    }
    pub fn enabled(mut self, on: bool) -> Self {
        self.0.disabled = !on;
        self
    }
    /// The square an activation of a cropper leaves `crop` at: the picture reports its
    /// square, the slider its zoom. `None` for any other value.
    pub fn apply(
        crop: crate::Crop,
        size: (u32, u32),
        value: Option<&Value>,
    ) -> Option<crate::Crop> {
        match value? {
            Value::Crop(c) => Some(c.kept(size)),
            Value::Number(zoom) => Some(crop.zoomed(size, *zoom)),
            _ => None,
        }
    }
}
impl From<ImageCropper> for Node {
    fn from(c: ImageCropper) -> Node {
        Node::cropper(c.0)
    }
}
widget!(
    /// Areas drawn from their outlines (SwiftUI's `Map`; VIEW.md §43): dragged and
    /// zoomed in place, one area chosen with a click. The map keeps where it looks; the app
    /// says what is selected, what is marked and where to look first. Choosing reports
    /// `Value::Place` on `action`: the area, and the point in it. Give it its size with
    /// `.grow()`, `.width()` or `.height()`.
    Map
);
impl Map {
    /// `name` is what a reader calls it; `shapes` are the outlines it draws (`nk_world` has
    /// the countries of the world).
    pub fn new(
        key: impl Into<Key>,
        name: impl Into<String>,
        action: impl Into<String>,
        shapes: MapShapes,
        labels: MapLabels,
    ) -> Self {
        let owner = key.into();
        Self(Node::drawing(
            format!("{}/frame", owner.0),
            Part::Map(crate::components::MapFrame {
                owner,
                name: name.into(),
                description: String::new(),
                action: action.into(),
                disabled: false,
                labels,
                area: crate::components::MapArea {
                    shapes,
                    names: Default::default(),
                    selected: None,
                    markers: vec![],
                    look: MapView::WORLD,
                    request: 0,
                    back: None,
                },
            }),
        ))
    }
    fn edit(self, f: impl FnOnce(&mut crate::components::MapFrame)) -> Self {
        self.map(|mut n| {
            if let Kind::Drawing(d) = &mut n.kind
                && let Part::Map(m) = d.part.as_mut()
            {
                f(m);
            }
            n
        })
    }
    /// The areas' names as the person reads them, by identifier: written on the map where
    /// they fit, and said of the area pointed at. An area without one can still be chosen.
    pub fn names<I: Into<String>, N: Into<String>>(
        self,
        names: impl IntoIterator<Item = (I, N)>,
    ) -> Self {
        self.edit(|m| {
            m.area.names = names
                .into_iter()
                .map(|(id, name)| (id.into(), name.into()))
                .collect();
        })
    }
    /// The chosen area, in the accent.
    pub fn selected(self, area: Option<impl Into<String>>) -> Self {
        self.edit(|m| m.area.selected = area.map(Into::into))
    }
    pub fn markers(self, markers: Vec<MapMarker>) -> Self {
        self.edit(|m| m.area.markers = markers)
    }
    /// Where it looks first, and where it glides when this changes. The person moves it from
    /// there; a new `request` brings it back though the place is the same.
    pub fn look_at(self, view: MapView, request: u64) -> Self {
        self.edit(|m| {
            m.area.look = view;
            m.area.request = request;
        })
    }
    /// A button in the lower corner that goes back to where [Map::look_at] looks: `text` is
    /// what it says (the chosen place), `name` what it does.
    pub fn back(self, text: impl Into<String>, name: impl Into<String>) -> Self {
        self.edit(|m| {
            m.area.back = Some(crate::components::MapBack {
                text: text.into(),
                name: name.into(),
            })
        })
    }
    /// What a reader is told after its name: what is chosen, how it is moved.
    pub fn description(self, text: impl Into<String>) -> Self {
        self.edit(|m| m.description = text.into())
    }
    pub fn enabled(self, on: bool) -> Self {
        self.edit(|m| m.disabled = !on)
    }
}
/// Localizable words of a colour editor: what a reader calls its area, the area's two axes
/// and its hue slider.
#[derive(Clone, Debug)]
pub struct ColorEditorLabels {
    pub area: String,
    pub saturation: String,
    pub brightness: String,
    pub hue: String,
}
impl Default for ColorEditorLabels {
    fn default() -> Self {
        Self {
            area: "Saturation and brightness".into(),
            saturation: "Saturation".into(),
            brightness: "Brightness".into(),
            hue: "Hue".into(),
        }
    }
}
/// A colour by its hue, saturation and brightness (`Gtk.ColorChooserWidget`'s editor): an area,
/// saturation across and brightness up, dragged anywhere or moved with the arrows, over a
/// slider of every hue. Both report on `action` as they move; `ColorEditor::apply` says what
/// the colour becomes. The app keeps an `nk::Hsv`, so a grey keeps its hue.
#[derive(Clone, Debug)]
#[must_use]
pub struct ColorEditor {
    key: Key,
    action: String,
    color: crate::Hsv,
    labels: ColorEditorLabels,
    disabled: bool,
}
impl ColorEditor {
    pub fn new(key: impl Into<Key>, action: impl Into<String>, color: crate::Hsv) -> Self {
        Self {
            key: key.into(),
            action: action.into(),
            color,
            labels: ColorEditorLabels::default(),
            disabled: false,
        }
    }
    pub fn labels(mut self, labels: ColorEditorLabels) -> Self {
        self.labels = labels;
        self
    }
    pub fn enabled(mut self, on: bool) -> Self {
        self.disabled = !on;
        self
    }
    /// The colour an activation of an editor leaves `color` at: the area reports saturation
    /// and brightness, the slider the hue. `None` for any other value.
    pub fn apply(color: crate::Hsv, value: Option<&Value>) -> Option<crate::Hsv> {
        match value? {
            Value::Color(c) => Some(crate::Hsv::new(color.h, c.s, c.v)),
            Value::Number(h) => Some(crate::Hsv::new(*h as f32, color.s, color.v)),
            _ => None,
        }
    }
}
impl From<ColorEditor> for Node {
    fn from(e: ColorEditor) -> Node {
        let key = &e.key.0;
        let plane = Node::color_plane(
            format!("{key}/area"),
            e.labels.area,
            e.action.clone(),
            crate::components::ColorPlane {
                color: e.color,
                axes: [e.labels.saturation, e.labels.brightness],
            },
        )
        .enabled(!e.disabled);
        let hue = Node::slider(
            format!("{key}/hue"),
            e.labels.hue,
            e.action,
            SliderRange::hue(f64::from(e.color.h)),
        )
        .enabled(!e.disabled);
        Node::column(e.key, vec![plane, hue]).gap(crate::Space::S3)
    }
}
widget!(
    /// Room painted by whoever made it, never a control. `new` is a square the surface paints
    /// itself by key (a picture, a mark, a gauge); `painted` is room an app paints from its own
    /// painter (`Gtk.DrawingArea`, SwiftUI's `Canvas`): a chart, a waveform, a canvas, a game.
    DrawingArea
);
impl DrawingArea {
    pub fn new(key: impl Into<Key>, size: f64) -> Self {
        Self(Node::slot(key, size))
    }
    /// `size` wide and tall (`.grow()` takes the room its stack has left), drawn by `paint`
    /// with `nk-render` in surface coordinates, from `DrawingAreaFrame::origin`. The canvas is cut to
    /// what of the slot shows and faded with it already. `name` is what a reader calls the
    /// image it is (empty for decoration); `paint` must draw the same for the same data.
    pub fn painted(
        key: impl Into<Key>,
        name: impl Into<String>,
        size: (f64, f64),
        paint: impl Fn(&mut nk_render::Canvas, &crate::DrawingAreaFrame) + 'static,
    ) -> Self {
        Self(Node::drawing(
            key,
            Part::Painted(crate::components::Painted {
                name: name.into(),
                description: String::new(),
                size,
                painter: crate::Painter::new(paint),
                cursors: None,
            }),
        ))
    }
    /// Set the hover and captured-drag cursors of an interactive drawing.
    pub fn cursors(self, hover: crate::CursorShape, drag: crate::CursorShape) -> Self {
        self.map(|mut n| {
            let part = match &mut n.kind {
                Kind::Drawing(d) => Some(d.part.as_mut()),
                Kind::Control(c) => c.part.as_deref_mut(),
                _ => None,
            };
            if let Some(Part::Painted(p)) = part {
                p.cursors = Some((hover, drag));
            }
            n
        })
    }
    /// Opt in to local pointer input. Drain queued events in WindowModel::update_window.
    /// Provide ordinary keyboard and reader controls for the same choices.
    pub fn on_input(self, receive: impl Fn(crate::DrawingInput) + 'static) -> Self {
        self.map(|mut n| {
            if let Kind::Drawing(d) = &mut n.kind
                && let Part::Painted(p) = d.part.as_mut()
            {
                p.painter.1 = Some(std::rc::Rc::new(receive));
                let mut control =
                    Node::control(n.key.clone(), p.name.clone(), "", *d.child.clone())
                        .pointer_only();
                if let Kind::Control(c) = &mut control.kind {
                    c.part = Some(d.part.clone());
                }
                n.kind = control.kind;
            }
            n
        })
    }
    /// What a reader is told after a painted slot's name: what a chart shows, in words.
    pub fn description(self, text: impl Into<String>) -> Self {
        self.map(|mut n| {
            if let Kind::Drawing(d) = &mut n.kind
                && let Part::Painted(p) = d.part.as_mut()
            {
                p.description = text.into();
            }
            n
        })
    }
}
widget!(
    /// A button (`Gtk.Button`). `new` gives a labelled one in a page's content; `with_child`
    /// one whose content is anything (a tile, a card, a row), on glass when it is in a pane.
    Button
);
impl Button {
    pub fn new(
        key: impl Into<Key>,
        label: impl Into<String>,
        action: impl Into<String>,
        style: TextStyle,
    ) -> Self {
        Self(Node::button(key, label, action, style))
    }
    /// `name` is what a reader calls it; `action` is reported when it is pressed.
    pub fn with_child(
        key: impl Into<Key>,
        name: impl Into<String>,
        action: impl Into<String>,
        child: impl Into<Node>,
    ) -> Self {
        Self(Node::control(key, name, action, child.into()))
    }
    control_setters!();
    setters! {
        /// What it is to a reader and to the keys: a toggle, a radio, an option…
        role(r: Role);
        /// Its state as a toggle, radio or option.
        marked(on: bool);
        /// Whether the component it holds is on (a tile's switch, a toggle's light).
        on(on: bool);
        /// Its content drawn on the kit's own surface rather than glass.
        surface();
        /// Swiped across, its card follows the pointer and, released far enough, reports
        /// `action`.
        swipe(action: impl Into<String>);
    }
    /// In a page's content: `Default` for the action the page is for, in the accent (Save,
    /// Open; `.suggested-action`, AppKit's default button), `Destructive` for one that
    /// deletes or discards, in red (`.destructive-action`). `Normal` otherwise (#1156).
    pub fn appearance(self, appearance: ButtonAppearance) -> Self {
        Self(self.0.button_appearance(appearance))
    }
}
widget!(
    /// A pill displaying the current family and size in its own font.
    FontButton
);
impl FontButton {
    pub fn new(key: impl Into<Key>, font: &FontChoice, action: impl Into<String>) -> Self {
        Self(
            Button::new(
                key,
                font.caption(),
                action,
                font.text_style(TextStyle::default()),
            )
            .corner(Corner::Pill)
            .into(),
        )
    }
    control_setters!();
}
widget!(
    /// An on/off switch (`Gtk.Switch`): only the switch responds, never its row.
    Switch
);
impl Switch {
    /// `name` is what its row says; `action` is reported on each flip.
    pub fn new(
        key: impl Into<Key>,
        name: impl Into<String>,
        action: impl Into<String>,
        on: bool,
    ) -> Self {
        Self(Node::switch_control(key, name, action, on))
    }
    /// The switch as drawn only, for a row that is itself the control.
    pub fn drawn(key: impl Into<Key>, on: bool) -> Self {
        Self(Node::switch(key, on))
    }
    control_setters!();
}
widget!(
    /// A checkbox, or a radio of a group (`Gtk.CheckButton`). A group's radios go next to each
    /// other: the arrows move the choice and Tab stops at the group once.
    CheckButton
);
impl CheckButton {
    pub fn new(
        key: impl Into<Key>,
        name: impl Into<String>,
        action: impl Into<String>,
        on: bool,
    ) -> Self {
        Self(Node::check_control(key, name, action, on))
    }
    /// One radio of a group; `action` is reported when it is chosen.
    pub fn radio(
        key: impl Into<Key>,
        name: impl Into<String>,
        action: impl Into<String>,
        chosen: bool,
    ) -> Self {
        Self(Node::radio_control(key, name, action, chosen))
    }
    /// The checkbox's mark as drawn only.
    pub fn drawn(key: impl Into<Key>, on: bool) -> Self {
        Self(Node::check(key, on))
    }
    /// The radio's mark as drawn only.
    pub fn radio_drawn(key: impl Into<Key>, chosen: bool) -> Self {
        Self(Node::radio(key, chosen))
    }
    control_setters!();
}
widget!(
    /// One choice of several, shown closed as the chosen one, its options in a list over the
    /// window (`Gtk.DropDown`).
    DropDown
);
impl DropDown {
    /// `name` is what a reader calls it; `action` is reported when another option is chosen,
    /// read which with `ViewState::value`.
    pub fn new(
        key: impl Into<Key>,
        name: impl Into<String>,
        action: impl Into<String>,
        options: Vec<String>,
        chosen: usize,
    ) -> Self {
        Self(Node::dropdown(
            key,
            crate::view::Dropdown {
                name: name.into(),
                options,
                chosen,
                action: action.into(),
                disabled: false,
            },
        ))
    }
    /// Reserve the widest option when changing the selection must keep the
    /// trigger stable. The popup always measures its own rows.
    pub fn reserve_widest(mut self) -> Self {
        if let Kind::Control(c) = &mut self.0.kind
            && let Some(Part::Dropdown(d)) = c.part.as_deref_mut()
        {
            d.reserve_widest = true;
        }
        self
    }
    control_setters!();
}
widget!(
    /// A button with a glyph that opens a list of commands (`Gtk.MenuButton`): a bar's power
    /// menu. Row `n` chosen reports `action` with `Value::Index(n)`, every time; `ticked`
    /// marks the row that is current, when there is one (the language in use); `checks` the
    /// rows that are on, in a menu of things each on or off (large text, the screen reader).
    MenuButton
);
impl MenuButton {
    pub fn new(
        key: impl Into<Key>,
        name: impl Into<String>,
        action: impl Into<String>,
        glyph: impl Into<String>,
        options: Vec<String>,
    ) -> Self {
        Self(Node::menu_button(
            key,
            name,
            action,
            crate::components::MenuButton {
                glyph: glyph.into(),
                options,
                ticked: None,
                checks: Vec::new(),
            },
        ))
    }
    pub fn ticked(mut self, n: Option<usize>) -> Self {
        if let Kind::Control(c) = &mut self.0.kind
            && let Some(Part::MenuButton(b)) = c.part.as_deref_mut()
        {
            b.ticked = n;
        }
        self
    }
    pub fn checks(mut self, rows: Vec<usize>) -> Self {
        if let Kind::Control(c) = &mut self.0.kind
            && let Some(Part::MenuButton(b)) = c.part.as_deref_mut()
        {
            b.checks = rows;
        }
        self
    }
    control_setters!();
}
widget!(
    /// A button with a glyph that opens a popover (`Gtk.MenuButton` with a `Gtk.Popover`,
    /// VIEW.md §28): `content`, the app's controls, in a popup pointing at the button. What
    /// they do reaches the app as its own controls' do; the button reports nothing itself.
    /// `name` is what a reader calls the button and the popover.
    PopoverButton
);
impl PopoverButton {
    pub fn new(
        key: impl Into<Key>,
        name: impl Into<String>,
        glyph: impl Into<String>,
        content: impl Into<Node>,
    ) -> Self {
        let key = key.into();
        let name = name.into();
        let mut n = Node::control(
            key.clone(),
            name.clone(),
            "",
            Node::spacer(format!("{}/body", key.0)),
        )
        .role(Role::Button);
        if let Kind::Control(c) = &mut n.kind {
            c.part = Some(Box::new(Part::PopoverButton(
                crate::components::PopoverButton {
                    label: None,
                    glyph: glyph.into(),
                    title: name,
                    content: content.into(),
                },
            )));
        }
        Self(n)
    }
    /// Shows `label` and an arrow in a field, as a `DropDown` does, in place of the glyph: a
    /// value whose editor is the popover (a date with its calendar).
    pub fn label(mut self, label: impl Into<String>) -> Self {
        if let Kind::Control(c) = &mut self.0.kind
            && let Some(Part::PopoverButton(b)) = c.part.as_deref_mut()
        {
            b.label = Some(label.into());
        }
        self
    }
    control_setters!();
}
widget!(
    /// One choice of a few, all shown side by side, the chosen one in the accent (GTK's linked
    /// toggle buttons). Segment `n` reports `"{action}:{n}"`.
    SegmentedControl
);
impl SegmentedControl {
    pub fn new(
        key: impl Into<Key>,
        name: impl Into<String>,
        action: impl Into<String>,
        options: Vec<String>,
        chosen: usize,
    ) -> Self {
        Self(Node::segmented(
            key,
            crate::view::SegmentedControl {
                name: name.into(),
                options,
                chosen,
                action: action.into(),
                disabled: false,
            },
        ))
    }
    pub fn enabled(mut self, on: bool) -> Self {
        if let Kind::Drawing(d) = &mut self.0.kind
            && let Part::SegmentedControl(s) = d.part.as_mut()
        {
            s.disabled = !on;
        }
        self
    }
    setters! {
        /// Gallery fixture: segment `index` shown in `shown` for good.
        sample_state(index: usize, shown: FixedState);
    }
}
widget!(
    /// Colour samples, one radio group; choice `n` reports `"{action}:{n}"`.
    ColorSwatches
);
impl ColorSwatches {
    pub fn new(
        key: impl Into<Key>,
        name: impl Into<String>,
        action: impl Into<String>,
        colors: Vec<(String, nk_render::Color)>,
        chosen: usize,
    ) -> Self {
        Self(Node::swatches(
            key,
            crate::view::ColorSwatches {
                name: name.into(),
                colors,
                chosen,
                action: action.into(),
                disabled: false,
            },
        ))
    }
    pub fn enabled(mut self, on: bool) -> Self {
        if let Kind::Drawing(d) = &mut self.0.kind
            && let Part::ColorSwatches(s) = d.part.as_mut()
        {
            s.disabled = !on;
        }
        self
    }
    setters! {
        sample_state(index: usize, shown: FixedState);
    }
}
/// What a slider holds: a value in a range, and how the value is said.
pub use crate::view::Slider as SliderRange;
widget!(
    /// A value in a range, set by dragging or by the keys (AppKit's `NSSlider`). `action` is
    /// reported on every change; read the value with `ViewState::value`.
    Slider
);
impl Slider {
    pub fn new(
        key: impl Into<Key>,
        name: impl Into<String>,
        action: impl Into<String>,
        range: SliderRange,
    ) -> Self {
        Self(Node::slider(key, name, action, range))
    }
    /// What a tile slider holds (its glyph and title), drawn dark where the fill has reached it.
    pub fn child(mut self, content: impl Into<Node>) -> Self {
        if let Kind::Control(c) = &mut self.0.kind {
            *c.child = content.into();
        }
        self
    }
    control_setters!();
}
/// A slider and its value, for a list row to end with: the slider at the kit's width, its
/// glyphs either side when it has them, its value after it in room for its widest text.
#[must_use]
pub struct SliderEnd {
    key: Key,
    end: EndSpec,
}
impl SliderEnd {
    /// `name` is its row's title; the value is drawn in `value_style`.
    pub fn new(
        key: impl Into<Key>,
        name: impl Into<String>,
        action: impl Into<String>,
        range: SliderRange,
        value_style: TextStyle,
    ) -> Self {
        Self {
            key: key.into(),
            end: EndSpec {
                name: name.into(),
                action: action.into(),
                slider: range,
                value_style,
                icons: None,
                disabled: false,
            },
        }
    }
    /// The glyphs at its lesser and greater ends (`nd-` names).
    pub fn icons(mut self, icons: [String; 2]) -> Self {
        self.end.icons = Some(icons);
        self
    }
    pub fn enabled(mut self, on: bool) -> Self {
        self.end.disabled = !on;
        self
    }
}
impl From<SliderEnd> for Node {
    fn from(s: SliderEnd) -> Node {
        Node::slider_end(s.key, s.end)
    }
}
widget!(
    /// One line of text the app owns and edits itself: what it shows, its caret and selection.
    /// A secret one is handed over as its bullets, never its text.
    EntryText
);
/// What an `EntryText` shows.
pub use crate::view::EntryState;
impl EntryText {
    /// `action` is its Enter.
    pub fn new(
        key: impl Into<Key>,
        name: impl Into<String>,
        action: impl Into<String>,
        state: EntryState,
        style: TextStyle,
    ) -> Self {
        Self(Node::field(key, name, action, state, style))
    }
    control_setters!();
}
widget!(
    /// One line of text the kit edits: caret, selection, clipboard and input methods
    /// (`Gtk.Entry`). `changed` is reported with the new text as its value.
    Entry
);
impl Entry {
    pub fn new(
        key: impl Into<Key>,
        name: impl Into<String>,
        changed: impl Into<String>,
        text: impl Into<String>,
    ) -> Self {
        Self(EditableField::new(text).node(key, name, changed))
    }
    fn editable(&mut self) -> Option<&mut EditableField> {
        match &mut self.0.kind {
            Kind::Control(c) => match c.part.as_deref_mut() {
                Some(Part::Editable(e)) => Some(e),
                _ => None,
            },
            _ => None,
        }
    }
    /// Center the text and placeholder when they fit. Longer text scrolls with the caret.
    pub fn centered(mut self, mut style: nk_text::TextStyle) -> Self {
        style.alignment = nk_text::Alignment::Center;
        if let Some(e) = self.editable() {
            e.style = Some(Box::new(style));
        }
        self
    }
    /// FixedState, dimmed, while it is empty.
    pub fn placeholder(mut self, text: impl Into<String>) -> Self {
        if let Some(e) = self.editable() {
            e.placeholder = text.into();
        }
        self
    }
    /// Reported when Enter is pressed in it.
    pub fn submit(mut self, action: impl Into<String>) -> Self {
        if let Some(e) = self.editable() {
            e.submit = Some(action.into());
        }
        self
    }
    /// Without its own field chrome, for a piece that draws its own around it.
    pub fn bare(mut self) -> Self {
        if let Some(e) = self.editable() {
            e.chrome = false;
        }
        self
    }
    /// Escape empties it.
    pub fn escape_clears(mut self) -> Self {
        if let Some(e) = self.editable() {
            e.escape_clears = true;
        }
        self
    }
    control_setters!();
}
widget!(
    /// A single-line password field that publishes only a redacted application payload.
    PasswordEntry
);
impl PasswordEntry {
    pub fn new(key: impl Into<Key>, name: impl Into<String>, changed: impl Into<String>) -> Self {
        let key = key.into();
        let mut node = Node::control(
            key.clone(),
            name,
            changed,
            Node::spacer(format!("{}/body", key.0)),
        )
        .role(Role::Field);
        if let Kind::Control(control) = &mut node.kind {
            control.part = Some(Box::new(Part::Password(
                crate::components::PasswordEntry::default(),
            )));
        }
        Self(node)
    }
    /// The field with room for buttons inside it: `{key}/input` is then the editor.
    fn with_buttons(self, f: impl FnOnce(&mut crate::components::PasswordSubmit)) -> Self {
        let mut node = match &self.0.kind {
            Kind::Control(control) => {
                let (revealed, placeholder) = match control.part.as_deref() {
                    Some(Part::Password(e)) => (e.revealed, e.placeholder.clone()),
                    _ => Default::default(),
                };
                crate::components::PasswordSubmit {
                    name: control.name.clone(),
                    changed: control.action.clone(),
                    submit_label: String::new(),
                    submit: None,
                    disabled: !control.enabled,
                    peek: None,
                    revealed,
                    placeholder,
                }
                .node(self.0.key.clone())
            }
            _ => self.0,
        };
        if let Kind::Drawing(d) = &mut node.kind
            && let Part::PasswordSubmit(p) = d.part.as_mut()
        {
            f(p);
        }
        Self(node)
    }
    /// A button inside the field, at its end, that reports `action` (#1195): the pointer's
    /// way to do what Enter does. `label` is its name for readers ("Unlock", "Log in").
    pub fn submit(self, label: impl Into<String>, action: impl Into<String>) -> Self {
        self.with_buttons(|p| {
            p.submit_label = label.into();
            p.submit = Some(action.into());
        })
    }
    /// What it shows while empty, dimmed; a reader hears it as the field's description.
    pub fn placeholder(mut self, text: impl Into<String>) -> Self {
        match &mut self.0.kind {
            Kind::Control(c) => {
                if let Some(Part::Password(e)) = c.part.as_deref_mut() {
                    e.placeholder = text.into();
                }
            }
            Kind::Drawing(d) => {
                if let Part::PasswordSubmit(p) = d.part.as_mut() {
                    p.placeholder = text.into();
                }
            }
            _ => {}
        }
        self
    }
    /// Draw the characters as typed instead of as dots. The app keeps this, as it keeps a
    /// switch's state, and changes it on the `peek` action.
    pub fn revealed(mut self, on: bool) -> Self {
        match &mut self.0.kind {
            Kind::Control(c) => {
                if let Some(Part::Password(e)) = c.part.as_deref_mut() {
                    e.revealed = on;
                }
            }
            Kind::Drawing(d) => {
                if let Part::PasswordSubmit(p) = d.part.as_mut() {
                    p.revealed = on;
                }
            }
            _ => {}
        }
        self
    }
    /// A button inside the field, at its end or before the submit one, that shows the
    /// characters or hides them again (GTK's `show-peek-icon`); it reports `action`, and the
    /// app flips `revealed`. `show` and `hide` are its names for readers in each state. Set
    /// the field's size and whether it is enabled after its buttons.
    pub fn peek(
        self,
        show: impl Into<String>,
        hide: impl Into<String>,
        action: impl Into<String>,
    ) -> Self {
        self.with_buttons(|p| {
            p.peek = Some(crate::components::Peek {
                action: action.into(),
                show_label: show.into(),
                hide_label: hide.into(),
            });
        })
    }
    control_setters!();
}

widget!(
    /// A time of day, hours and minutes (`NSDatePicker` in its hour-and-minute mode): one
    /// field, one Tab stop. Left and Right pick the part, Up and Down step it, digits type it.
    /// `changed` is reported on every change with "HH:MM" (24 h) as its value.
    TimeField
);
impl TimeField {
    /// `time` is "HH:MM"; anything else shows 00:00.
    pub fn new(
        key: impl Into<Key>,
        name: impl Into<String>,
        changed: impl Into<String>,
        time: &str,
        style: TextStyle,
    ) -> Self {
        let (hour, minute) = crate::components::parse_time(time).unwrap_or((0, 0));
        Self(
            crate::components::TimeField {
                hour,
                minute,
                style,
            }
            .node(key, name, changed),
        )
    }
    control_setters!();
}
/// A search field: the entry, the search glyph and its clear button (`Gtk.SearchEntry`).
#[must_use]
pub struct SearchEntry {
    key: Key,
    search: Search,
    width: Option<f64>,
}
impl SearchEntry {
    /// `changed` is reported with the new text; `clear_label` is what a reader calls the clear
    /// button.
    pub fn new(
        key: impl Into<Key>,
        name: impl Into<String>,
        changed: impl Into<String>,
        text: impl Into<String>,
        clear_label: impl Into<String>,
    ) -> Self {
        let field = EditableField::new(text);
        Self {
            key: key.into(),
            search: Search {
                field,
                name: name.into(),
                changed: changed.into(),
                clear_label: clear_label.into(),
                disabled: false,
                shown: None,
                suggestions: None,
            },
            width: None,
        }
    }
    pub fn width(mut self, px: f64) -> Self {
        self.width = Some(px);
        self
    }
    pub fn placeholder(mut self, text: impl Into<String>) -> Self {
        self.search.field.placeholder = text.into();
        self
    }
    pub fn submit(mut self, action: impl Into<String>) -> Self {
        self.search.field.submit = Some(action.into());
        self
    }
    pub fn enabled(mut self, on: bool) -> Self {
        self.search.disabled = !on;
        self
    }
    /// The [ListBox] under it that offers what the text matches: Down moves from the field to
    /// its first row and Up from that row back to the field.
    pub fn suggestions(mut self, list: impl Into<Key>) -> Self {
        self.search.suggestions = Some(list.into());
        self
    }
    /// Gallery fixture: its part `index` (0 the entry, 1 the clear button) shown in `shown`.
    pub fn sample_state(mut self, index: usize, shown: FixedState) -> Self {
        self.search.shown = Some((index, shown));
        self
    }
}
impl From<SearchEntry> for Node {
    fn from(s: SearchEntry) -> Node {
        let n = s.search.node(s.key);
        match s.width {
            Some(w) => n.width(w),
            None => n,
        }
    }
}
widget!(
    /// A short message next to what it is about (VIEW.md §36): a field's error, a warning,
    /// a note, its glyph and words in the kind's colour (`Gtk.Label` with `.error`, AppKit's
    /// inline validation text). `.for_field(key)` ties it to its field: a reader hears the
    /// field described by it, and invalid while it is an error. An error is read out as soon
    /// as it appears; the app shows it only while it holds.
    InlineFeedback
);
impl InlineFeedback {
    fn of(
        kind: crate::components::FeedbackKind,
        key: impl Into<Key>,
        text: impl Into<String>,
        style: TextStyle,
    ) -> Self {
        Self(
            crate::components::InlineFeedback {
                kind,
                text: text.into(),
                style,
                field: None,
            }
            .node(key),
        )
    }
    /// Something to know: dim, with the information glyph.
    pub fn info(key: impl Into<Key>, text: impl Into<String>, style: TextStyle) -> Self {
        Self::of(crate::components::FeedbackKind::Info, key, text, style)
    }
    /// Something to watch, in the warning colour.
    pub fn warning(key: impl Into<Key>, text: impl Into<String>, style: TextStyle) -> Self {
        Self::of(crate::components::FeedbackKind::Warning, key, text, style)
    }
    /// What is wrong, in the danger colour.
    pub fn error(key: impl Into<Key>, text: impl Into<String>, style: TextStyle) -> Self {
        Self::of(crate::components::FeedbackKind::Error, key, text, style)
    }
    /// The field it is about: the key of its control (a number field's is `"{key}/input"`).
    pub fn for_field(mut self, field: impl Into<Key>) -> Self {
        if let Kind::Drawing(d) = &mut self.0.kind
            && let Part::Feedback(f) = d.part.as_mut()
        {
            f.field = Some(field.into());
        }
        self
    }
}
/// A number in a range, typed or stepped (`Gtk.SpinButton`, SwiftUI's `Stepper`; VIEW.md
/// §36). One field and one Tab stop: its input takes a sign, digits and a point; Up and Down
/// step it, Page Up and Page Down ten steps, Ctrl+Home and Ctrl+End go to its ends, and the −
/// and + inside it step it by the pointer. `changed` is reported with every new number, as a
/// `Number` clamped to the range; text that is no number is never reported, and leaving the
/// field shows the last number again. The key the app hears is `"{key}/input"`.
#[must_use]
pub struct NumberField {
    key: Key,
    field: crate::components::NumberField,
    width: Option<f64>,
}
impl NumberField {
    /// From 0 to 100 by 1, with no decimals, until `range`, `step` and `digits` say otherwise.
    pub fn new(
        key: impl Into<Key>,
        name: impl Into<String>,
        changed: impl Into<String>,
        value: f64,
    ) -> Self {
        let mut field = crate::components::EditableField::new("");
        field.number = Some(crate::components::NumberSpec {
            min: 0.,
            max: 100.,
            step: 1.,
            digits: 0,
        });
        Self {
            key: key.into(),
            field: crate::components::NumberField {
                field,
                name: name.into(),
                changed: changed.into(),
                value,
                decrease: "Decrease".into(),
                increase: "Increase".into(),
                disabled: false,
            },
            width: None,
        }
    }
    fn spec(&mut self) -> &mut crate::components::NumberSpec {
        self.field.field.number.as_mut().expect("a number spec")
    }
    pub fn range(mut self, min: f64, max: f64) -> Self {
        let s = self.spec();
        (s.min, s.max) = (min, max);
        self
    }
    /// What Up, Down, − and + add or take away.
    pub fn step(mut self, step: f64) -> Self {
        self.spec().step = step;
        self
    }
    /// How many decimals it shows (and keeps).
    pub fn digits(mut self, digits: u8) -> Self {
        self.spec().digits = digits;
        self
    }
    /// What a reader calls its − and + (the app's own words; "Decrease" and "Increase" until
    /// then).
    pub fn step_names(mut self, decrease: impl Into<String>, increase: impl Into<String>) -> Self {
        self.field.decrease = decrease.into();
        self.field.increase = increase.into();
        self
    }
    pub fn width(mut self, px: f64) -> Self {
        self.width = Some(px);
        self
    }
    pub fn enabled(mut self, enabled: bool) -> Self {
        self.field.disabled = !enabled;
        self
    }
}
impl From<NumberField> for Node {
    fn from(n: NumberField) -> Node {
        let node = n.field.node(n.key);
        match n.width {
            Some(w) => node.width(w),
            None => node,
        }
    }
}
/// A text field that also offers texts to choose from (GTK's combo box with an entry,
/// `NSComboBox`, SwiftUI's `TextField` with suggestions): anything may be typed, and Down or
/// the arrow inside it opens the list of `options`, the one a drop-down opens; a choice
/// becomes its text. Every text, typed or chosen, is reported under `changed` as a
/// `Value::Text` by the key `"{key}/input"`. One Tab stop; the arrow is the pointer's. A
/// reader hears a text input that opens, its offers as options (VIEW.md §37).
#[must_use]
pub struct ComboBox {
    key: Key,
    field: crate::components::ComboBox,
    width: Option<f64>,
}
impl ComboBox {
    /// Holding `text`, offering `options`.
    pub fn new(
        key: impl Into<Key>,
        name: impl Into<String>,
        changed: impl Into<String>,
        text: impl Into<String>,
        options: Vec<String>,
    ) -> Self {
        let mut field = crate::components::EditableField::new(text);
        field.options = Some(options);
        Self {
            key: key.into(),
            field: crate::components::ComboBox {
                field,
                name: name.into(),
                changed: changed.into(),
                open_name: "Show Options".into(),
                disabled: false,
            },
            width: None,
        }
    }
    /// What it shows while empty.
    pub fn placeholder(mut self, text: impl Into<String>) -> Self {
        self.field.field.placeholder = text.into();
        self
    }
    /// What a reader calls its arrow (the app's own words; "Show Options" until then).
    pub fn open_name(mut self, name: impl Into<String>) -> Self {
        self.field.open_name = name.into();
        self
    }
    pub fn width(mut self, px: f64) -> Self {
        self.width = Some(px);
        self
    }
    pub fn enabled(mut self, enabled: bool) -> Self {
        self.field.disabled = !enabled;
        self
    }
}
impl From<ComboBox> for Node {
    fn from(c: ComboBox) -> Node {
        let node = c.field.node(c.key);
        match c.width {
            Some(w) => node.width(w),
            None => node,
        }
    }
}
/// A header that shows and hides what follows it (`Gtk.Expander`). Only the app changes
/// whether it is open: activation reports a Bool and the next build follows it.
#[must_use]
pub struct Expander {
    key: Key,
    action: String,
    disclosure: Disclosure,
    content: Option<Node>,
    enabled: bool,
    shown: Option<FixedState>,
}
impl Expander {
    pub fn new(
        key: impl Into<Key>,
        label: impl Into<String>,
        action: impl Into<String>,
        expanded: bool,
    ) -> Self {
        Self {
            key: key.into(),
            action: action.into(),
            disclosure: Disclosure {
                label: label.into(),
                expanded,
            },
            content: None,
            enabled: true,
            shown: None,
        }
    }
    /// What it shows when open. Without it, the expander is its header alone.
    pub fn child(mut self, content: impl Into<Node>) -> Self {
        self.content = Some(content.into());
        self
    }
    pub fn enabled(mut self, on: bool) -> Self {
        self.enabled = on;
        self
    }
    /// Gallery fixture: its header shown in `state` for good.
    pub fn shown(mut self, state: FixedState) -> Self {
        self.shown = Some(state);
        self
    }
}
impl From<Expander> for Node {
    fn from(e: Expander) -> Node {
        let open = e.disclosure.expanded;
        let header_key = match e.content {
            Some(_) => Key(format!("{}/header", e.key.0)),
            None => e.key.clone(),
        };
        let mut header = e.disclosure.header(header_key, e.action);
        if !e.enabled {
            header = header.enabled(false);
        }
        if let Some(state) = e.shown {
            header = header.shown(state);
        }
        match e.content {
            Some(content) => Node::column(
                e.key.clone(),
                vec![
                    header,
                    Node::reveal(format!("{}/content", e.key.0), open, content),
                ],
            ),
            None => header,
        }
    }
}
/// A long list that builds only the rows in view and the selected one, with single selection
/// (`Gtk.ListView`). Its rows come from a `ListSource`.
pub struct ListView<'a, S: ListSource + ?Sized> {
    key: Key,
    name: String,
    changed: String,
    list: LongList,
    window: Option<(f64, f64)>,
    source: &'a S,
    height: Option<f64>,
    width: Option<f64>,
    enabled: bool,
    shown: Option<FixedState>,
}
impl<'a, S: ListSource + ?Sized> ListView<'a, S> {
    /// `count` rows of `row_height`, `selected` chosen; `changed` is reported when the choice
    /// moves.
    pub fn new(
        key: impl Into<Key>,
        name: impl Into<String>,
        changed: impl Into<String>,
        source: &'a S,
        count: usize,
        selected: usize,
        row_height: f64,
    ) -> Self {
        Self {
            key: key.into(),
            name: name.into(),
            changed: changed.into(),
            list: LongList::new(count, selected, row_height),
            window: None,
            source,
            height: None,
            width: None,
            enabled: true,
            shown: None,
        }
    }
    /// Single selection by model key. Supply one unique key per row in source order,
    /// matching [RowInfo](crate::RowInfo)`::key`. These keys are metadata only.
    /// An absent selected key leaves the visible list unselected. Selection and activation
    /// report the row's key string in [Value::Text].
    pub fn with_keys(
        key: impl Into<Key>,
        name: impl Into<String>,
        changed: impl Into<String>,
        source: &'a S,
        keys: Vec<Key>,
        row_height: f64,
        selected: Option<&Key>,
    ) -> Self {
        let index = selected.and_then(|selected| keys.iter().position(|key| key == selected));
        let mut view =
            Self::new(key, name, changed, source, keys.len(), 0, row_height).selected(index);
        view.list.selection_keys = Some(keys);
        view
    }
    pub fn width(mut self, px: f64) -> Self {
        self.width = Some(px);
        self
    }
    /// Gallery fixture: shown in `state` for good.
    pub fn shown(mut self, state: FixedState) -> Self {
        self.shown = Some(state);
        self
    }
    /// Laid out at this height, from a token: how many rows it shows.
    pub fn height(mut self, px: f64) -> Self {
        self.height = Some(px);
        self
    }
    pub fn enabled(mut self, on: bool) -> Self {
        self.enabled = on;
        self
    }
    /// Multiple selection. The selection action reports indices and a range anchor
    /// through `Value::Selection`. Arrows only move the cursor.
    pub fn multiple(
        mut self,
        selected: std::collections::BTreeSet<usize>,
        anchor: Option<usize>,
        changed: impl Into<String>,
    ) -> Self {
        self.list.multiple = Some(crate::components::MultipleSelection {
            selected,
            anchor,
            changed: changed.into(),
        });
        self
    }
    pub fn columns(mut self, count: usize) -> Self {
        self.list.columns = count.max(1);
        self
    }
    /// A row above the rows naming their columns, laid out as a row is (its titles over
    /// their columns); it does not scroll.
    pub fn header(mut self, header: impl Into<Node>) -> Self {
        self.list.header = Some(Box::new(header.into()));
        self
    }
    /// In a grid (`columns` > 1), every tile this wide, centred in its column.
    pub fn tile_width(mut self, width: f64) -> Self {
        self.list.tile_width = Some(width);
        self
    }
    /// The currently selected row, or none when a filter hides it.
    pub fn selected(mut self, index: Option<usize>) -> Self {
        self.list.selected = index;
        self
    }
    /// The part of the list in view, `(offset, height)`, from `Host::scroll_window` with
    /// `ListView::scroll_key`; without it only the selected row is built.
    pub fn window(mut self, window: Option<(f64, f64)>) -> Self {
        self.window = window;
        self
    }
    /// Reported when a row is activated (double-click, Enter).
    pub fn activate(mut self, action: impl Into<String>) -> Self {
        self.list.activate = Some(action.into());
        self
    }
}
impl ListView<'static, dyn ListSource> {
    /// The key of a list's scroll region, for `Host::scroll_window`.
    pub fn scroll_key(key: &Key) -> Key {
        LongList::scroll_key(key)
    }
}
impl<S: ListSource + ?Sized> From<ListView<'_, S>> for Node {
    fn from(l: ListView<'_, S>) -> Node {
        let mut n = l
            .list
            .node(l.key, l.name, l.changed, l.window, l.source)
            .enabled(l.enabled);
        if let Some(h) = l.height {
            n = n.height(h);
        }
        if let Some(w) = l.width {
            n = n.width(w);
        }
        if let Some(state) = l.shown {
            n = n.shown(state);
        }
        n
    }
}
/// A table: rows of cells under named columns, built only in view as a `ListView`'s
/// (`Gtk.ColumnView`), sorted from its headers and, with rows that open, a tree
/// (`Gtk.TreeExpander`). The app holds the rows in their current order and what is open; the
/// selection follows the row's key through sorting and filtering (VIEW.md §25).
#[must_use]
pub struct Table<'a, S: TableSource + ?Sized> {
    key: Key,
    name: String,
    changed: String,
    list: LongList,
    mode: TableMode,
    window: Option<(f64, f64)>,
    source: &'a S,
    height: Option<f64>,
    width: Option<f64>,
    enabled: bool,
}
impl<'a, S: TableSource + ?Sized> Table<'a, S> {
    /// One row per key, in the order the app shows them, from `source`; `changed` reports
    /// the chosen row's key in `Value::Text`. An absent `selected` key leaves no row chosen.
    pub fn new(
        key: impl Into<Key>,
        name: impl Into<String>,
        changed: impl Into<String>,
        source: &'a S,
        keys: Vec<Key>,
        row_height: f64,
        selected: Option<&Key>,
    ) -> Self {
        let index = selected.and_then(|selected| keys.iter().position(|key| key == selected));
        let mut list = LongList::new(keys.len(), 0, row_height);
        list.selected = index;
        list.selection_keys = Some(keys);
        Self {
            key: key.into(),
            name: name.into(),
            changed: changed.into(),
            list,
            mode: TableMode::new(vec![]),
            window: None,
            source,
            height: None,
            width: None,
            enabled: true,
        }
    }
    /// The columns, in order; at least one.
    pub fn columns(mut self, columns: Vec<TableColumn>) -> Self {
        self.mode.columns = columns;
        self
    }
    /// The rows sorted as `sort` says (the app sorted them); a sortable column's header
    /// reports `action` with the column's key in `Value::Text`. `TableSort::clicked` is the
    /// order it asks for.
    pub fn sort(mut self, sort: Option<TableSort>, action: impl Into<String>) -> Self {
        self.mode.sort = sort;
        self.mode.sort_action = Some(action.into());
        self
    }
    /// A tree: a row that opens reports `action` with its key in `Value::Text` when its
    /// chevron, Left or Right opens or closes it; the app then shows or hides its rows.
    pub fn opens(mut self, action: impl Into<String>) -> Self {
        self.mode.open_action = Some(action.into());
        self
    }
    /// Reported when a row is activated (double-click, Enter), with its key.
    pub fn activate(mut self, action: impl Into<String>) -> Self {
        self.list.activate = Some(action.into());
        self
    }
    /// The part of the rows in view, `(offset, height)`, from `Host::scroll_window` with
    /// `Table::scroll_key`; without it only the selected row is built.
    pub fn window(mut self, window: Option<(f64, f64)>) -> Self {
        self.window = window;
        self
    }
    /// Laid out at this height: how many rows it shows under the header.
    pub fn height(mut self, px: f64) -> Self {
        self.height = Some(px);
        self
    }
    pub fn width(mut self, px: f64) -> Self {
        self.width = Some(px);
        self
    }
    pub fn enabled(mut self, on: bool) -> Self {
        self.enabled = on;
        self
    }
}
impl Table<'static, dyn TableSource> {
    /// The key of a table's scroll region, for `Host::scroll_window`.
    pub fn scroll_key(key: &Key) -> Key {
        LongList::scroll_key(key)
    }
}
impl<S: TableSource + ?Sized> From<Table<'_, S>> for Node {
    fn from(t: Table<'_, S>) -> Node {
        let mut n = t
            .list
            .table_node(t.key, t.name, t.changed, t.window, t.source, t.mode)
            .enabled(t.enabled);
        if let Some(h) = t.height {
            n = n.height(h);
        }
        if let Some(w) = t.width {
            n = n.width(w);
        }
        n
    }
}
/// A list row: its title, a second line under it, what it starts and ends with, in any list or
/// group of rows.
#[must_use]
pub struct ListRow {
    key: Key,
    row: crate::view::ListRow,
    role: Option<Role>,
    marked: Option<bool>,
    shown: Option<FixedState>,
}
impl ListRow {
    pub fn new(key: impl Into<Key>, title: impl Into<String>, title_style: TextStyle) -> Self {
        Self {
            key: key.into(),
            row: crate::view::ListRow {
                title: title.into(),
                title_style,
                ..Default::default()
            },
            role: None,
            marked: None,
            shown: None,
        }
    }
    /// The second line, under its title.
    pub fn subtitle(mut self, text: impl Into<String>, style: TextStyle) -> Self {
        self.row.subtitle = Some(text.into());
        self.row.subtitle_style = style;
        self
    }
    /// What it starts with, before its title: an icon (`Adw.ActionRow`'s prefix).
    pub fn leading(mut self, start: impl Into<Node>) -> Self {
        self.row.leading = Some(start.into());
        self
    }
    /// What it ends with. In a row that is not activatable, a control that responds on its own;
    /// in an activatable one, what it shows, drawn only.
    pub fn trailing(mut self, end: impl Into<Node>) -> Self {
        self.row.trailing = Some(end.into());
        self
    }
    /// The row responds as a whole and reports `action` (GNOME's activatable row).
    pub fn action(mut self, action: impl Into<String>) -> Self {
        self.row.action = Some(action.into());
        self
    }
    pub fn enabled(mut self, on: bool) -> Self {
        self.row.disabled = !on;
        self
    }
    /// An activatable row's role: a row that flips the switch it shows is a toggle.
    pub fn role(mut self, r: Role) -> Self {
        self.role = Some(r);
        self
    }
    /// An activatable row's state as a toggle.
    pub fn marked(mut self, on: bool) -> Self {
        self.marked = Some(on);
        self
    }
    /// Gallery fixture: an activatable row shown in `state` for good.
    pub fn shown(mut self, state: FixedState) -> Self {
        self.shown = Some(state);
        self
    }
}
impl From<ListRow> for Node {
    fn from(r: ListRow) -> Node {
        let mut n = Node::list_row(r.key, r.row);
        if let Some(role) = r.role {
            n = n.role(role);
        }
        if let Some(on) = r.marked {
            n = n.marked(on);
        }
        if let Some(state) = r.shown {
            n = n.shown(state);
        }
        n
    }
}
/// One selectable row in a [ListBox].
#[must_use]
pub struct ListBoxOption {
    title: String,
    subtitle: Option<String>,
    icon: Option<String>,
    enabled: bool,
}
impl ListBoxOption {
    pub fn new(title: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            subtitle: None,
            icon: None,
            enabled: true,
        }
    }
    /// An option that cannot be chosen now: shown dimmed, skipped by Up and Down, and named
    /// unavailable to readers. The whole list is disabled with [ListBox::enabled].
    pub fn enabled(mut self, on: bool) -> Self {
        self.enabled = on;
        self
    }
    /// A second line under the title, in the list's subtitle style.
    pub fn subtitle(mut self, text: impl Into<String>) -> Self {
        self.subtitle = Some(text.into());
        self
    }
    pub fn icon(mut self, name: impl Into<String>) -> Self {
        self.icon = Some(name.into());
        self
    }
}

/// A short, single-selection list for the inside of a group. Up and Down move focus;
/// activating a row reports its index. The caller supplies the current selection.
#[must_use]
pub struct ListBox {
    key: Key,
    name: String,
    action: String,
    options: Vec<ListBoxOption>,
    option_keys: Option<Vec<Key>>,
    style: TextStyle,
    subtitle_style: Option<TextStyle>,
    selected: Option<usize>,
    enabled: bool,
}
impl ListBox {
    pub fn new(
        key: impl Into<Key>,
        name: impl Into<String>,
        action: impl Into<String>,
        options: Vec<ListBoxOption>,
        style: TextStyle,
    ) -> Self {
        Self {
            key: key.into(),
            name: name.into(),
            action: action.into(),
            options,
            option_keys: None,
            style,
            subtitle_style: None,
            selected: None,
            enabled: true,
        }
    }
    /// Single selection by model key. Each option has a unique key, which it reports
    /// in [Value::Text] on activation. An absent key leaves the list unselected.
    /// Duplicate keys report a critical. If criticals are nonfatal, the options
    /// remain visible, with index actions and no selection.
    pub fn with_keys(
        key: impl Into<Key>,
        name: impl Into<String>,
        action: impl Into<String>,
        options: Vec<(Key, ListBoxOption)>,
        style: TextStyle,
        selected: Option<&Key>,
    ) -> Self {
        let (keys, options): (Vec<_>, Vec<_>) = options.into_iter().unzip();
        if keys.iter().collect::<std::collections::HashSet<_>>().len() != keys.len() {
            crate::diagnostics::critical(
                "keyed list box requires unique option keys. Using index selection.".into(),
            );
            return Self::new(key, name, action, options, style);
        }
        let index = selected.and_then(|selected| keys.iter().position(|key| key == selected));
        let mut list = Self::new(key, name, action, options, style).selected(index);
        list.option_keys = Some(keys);
        list
    }
    /// The style of the options' subtitles (the title's when not given).
    pub fn subtitle_style(mut self, style: TextStyle) -> Self {
        self.subtitle_style = Some(style);
        self
    }
    pub fn selected(mut self, index: Option<usize>) -> Self {
        self.selected = index;
        self
    }
    pub fn enabled(mut self, on: bool) -> Self {
        self.enabled = on;
        self
    }
}
impl From<ListBox> for Node {
    fn from(list: ListBox) -> Self {
        let rows = list
            .options
            .into_iter()
            .enumerate()
            .map(|(index, option)| {
                let (key, value) = match &list.option_keys {
                    Some(keys) => (
                        crate::components::list_item_key(&list.key, &keys[index]).0,
                        Value::Text(keys[index].0.clone()),
                    ),
                    None => (format!("{}/{index}", list.key.0), Value::Index(index)),
                };
                let selected = list.selected == Some(index);
                let enabled = list.enabled && option.enabled;
                let mut row = ListRow::new(key.clone(), option.title, list.style.clone())
                    .action(&list.action)
                    .role(Role::Option)
                    .enabled(enabled)
                    .marked(selected);
                if let Some(text) = option.subtitle {
                    let style = list.subtitle_style.clone();
                    row = row.subtitle(text, style.unwrap_or_else(|| list.style.clone()));
                }
                let ink = if enabled { Ink::Primary } else { Ink::Disabled };
                row.row.leading = option
                    .icon
                    .map(|name| Node::icon(format!("{key}/icon"), name, 20.).ink(ink));
                if selected {
                    row = row.trailing(
                        Node::icon(format!("{key}/check"), "nd-emblem-default", 16.).ink(ink),
                    );
                }
                let mut node = Node::from(row).value(value);
                if let Kind::Control(c) = &mut node.kind
                    && let Some(Part::Surface(surface)) = c.part.as_deref_mut()
                {
                    surface.selection_group = Some(list.key.clone());
                }
                node
            })
            .collect();
        let mut node = Node::column(list.key, rows);
        if let Kind::Stack(stack) = &mut node.kind {
            stack.list_name = Some(list.name);
        }
        node
    }
}

/// An entry of a window's sidebar: a page the app can show (`Gtk.StackSidebar`'s row). The
/// selected one is filled with the accent.
#[must_use]
pub struct SidebarEntry {
    key: Key,
    entry: crate::view::SidebarEntry,
    glyph_size: f64,
    width: Option<f64>,
    shown: Option<FixedState>,
    enabled: bool,
    value: Option<Value>,
}
impl SidebarEntry {
    /// Its glyph by `nd-` name at `glyph_size` (the frame's), its title in `style`; `action` is
    /// reported when it is chosen.
    pub fn new(
        key: impl Into<Key>,
        title: impl Into<String>,
        glyph: impl Into<String>,
        action: impl Into<String>,
        style: TextStyle,
        glyph_size: f64,
    ) -> Self {
        Self {
            key: key.into(),
            entry: crate::view::SidebarEntry {
                title: title.into(),
                glyph: glyph.into(),
                action: action.into(),
                selected: false,
                style,
            },
            glyph_size,
            width: None,
            shown: None,
            enabled: true,
            value: None,
        }
    }
    /// It is the page shown.
    pub fn selected(mut self, on: bool) -> Self {
        self.entry.selected = on;
        self
    }
    pub fn width(mut self, px: f64) -> Self {
        self.width = Some(px);
        self
    }
    pub fn enabled(mut self, on: bool) -> Self {
        self.enabled = on;
        self
    }
    pub fn value(mut self, value: Value) -> Self {
        self.value = Some(value);
        self
    }
    /// Gallery fixture: shown in `state` for good.
    pub fn shown(mut self, state: FixedState) -> Self {
        self.shown = Some(state);
        self
    }
}
impl From<SidebarEntry> for Node {
    fn from(s: SidebarEntry) -> Node {
        let mut n = Node::sidebar_entry(s.key, s.entry, s.glyph_size).enabled(s.enabled);
        if let Some(value) = s.value {
            n = n.value(value);
        }
        if let Some(w) = s.width {
            n = n.width(w);
        }
        if let Some(state) = s.shown {
            n = n.shown(state);
        }
        n
    }
}
/// A window's sidebar (`Gtk.StackSidebar`, Finder's and Settings' source list): its entries,
/// in sections under an optional heading, scrolled on their own. The ONE sidebar of the kit
/// (#1148): its padding, the space between entries and between sections, the headings' type
/// and the scrolling are the kit's, never an app's, so the gallery, Settings, the file chooser
/// and every later app show the same sidebar. The wheel over it scrolls it, not the page.
#[must_use]
pub struct SidebarList {
    key: Key,
    sections: Vec<SidebarSection>,
    search: Option<Node>,
}
/// A section of a sidebar: its heading and that heading's type, if any, and its entries.
type SidebarSection = (Option<(String, TextStyle)>, Vec<Node>);
impl SidebarList {
    pub fn new(key: impl Into<Key>) -> Self {
        Self {
            key: key.into(),
            sections: Vec::new(),
            search: None,
        }
    }
    /// A search field over the entries (Settings' search), in line with them, that stays in
    /// place while they scroll. What it finds is the app's to show.
    pub fn search(mut self, field: SearchEntry) -> Self {
        self.search = Some(field.into());
        self
    }
    /// A section without a heading: an app's pages.
    pub fn entries(mut self, entries: impl IntoIterator<Item = SidebarEntry>) -> Self {
        self.sections
            .push((None, entries.into_iter().map(Node::from).collect()));
        self
    }
    /// A section under `heading` (Places, Bookmarks), in `style`, the app's caption type. An
    /// empty section is left out, its heading too.
    pub fn section(
        mut self,
        heading: impl Into<String>,
        style: TextStyle,
        entries: impl IntoIterator<Item = SidebarEntry>,
    ) -> Self {
        self.sections.push((
            Some((heading.into(), style)),
            entries.into_iter().map(Node::from).collect(),
        ));
        self
    }
}
impl From<SidebarList> for Node {
    fn from(list: SidebarList) -> Node {
        let key = list.key.0;
        let list_search = list.search;
        let sections = list
            .sections
            .into_iter()
            .enumerate()
            .filter(|(_, (_, entries))| !entries.is_empty())
            .map(|(i, (heading, mut entries))| {
                let section = format!("{key}/section/{i}");
                if let Some((text, style)) = heading {
                    // In line with the entries' glyphs (their padding), dimmer than they are.
                    let label =
                        Node::text(format!("{section}/heading"), text, style).ink(Ink::Secondary);
                    entries.insert(
                        0,
                        Node::row(format!("{section}/heading-row"), vec![label]).padding(Padding {
                            top: None,
                            right: Some(Space::S3),
                            bottom: None,
                            left: Some(Space::S3),
                        }),
                    );
                }
                Node::column(section, entries).gap(Space::S1)
            })
            .collect();
        let list = Node::scroll(
            format!("{key}/scroll"),
            Node::column(key.clone(), sections)
                .gap(Space::S4)
                .padding(Padding::all(Space::S2)),
        )
        .follows_choice();
        let Some(search) = list_search else {
            return list;
        };
        // The list's own padding is the space under the field.
        Node::column(
            format!("{key}/searched"),
            vec![
                Node::column(format!("{key}/search-slot"), vec![search]).padding(Padding {
                    top: Some(Space::S2),
                    right: Some(Space::S2),
                    bottom: None,
                    left: Some(Space::S2),
                }),
                list,
            ],
        )
    }
}
widget!(
    /// A row of a dropdown's open list or a menu: its label and room for the tick
    /// (`Gtk.PopoverMenu`'s item).
    MenuItem
);
impl MenuItem {
    /// An option of a dropdown's list; `chosen` carries the tick.
    pub fn new(
        key: impl Into<Key>,
        label: impl Into<String>,
        action: impl Into<String>,
        chosen: bool,
    ) -> Self {
        Self(Node::menu_row(key, label, action, chosen))
    }
    /// A command of a menu (`nk::PopupMenu`).
    pub fn action(
        key: impl Into<Key>,
        label: impl Into<String>,
        action: impl Into<String>,
    ) -> Self {
        Self(Node::marked_row(key, label, action, RowMark::Action, false))
    }
    /// A command that is on or off: the tick when `on` (`Gtk.PopoverMenu`'s check item).
    pub fn check(
        key: impl Into<Key>,
        label: impl Into<String>,
        action: impl Into<String>,
        on: bool,
    ) -> Self {
        Self(Node::marked_row(key, label, action, RowMark::Check, on))
    }
    /// One choice of several: a dot when it is the one in use (`Gtk.PopoverMenu`'s radio
    /// item).
    pub fn radio(
        key: impl Into<Key>,
        label: impl Into<String>,
        action: impl Into<String>,
        on: bool,
    ) -> Self {
        Self(Node::marked_row(key, label, action, RowMark::Radio, on))
    }
    control_setters!();
}
widget!(
    /// The line between two groups of a menu's rows (`Gtk.PopoverMenu`'s section), with
    /// the smallest space of the scale above and below it.
    MenuSeparator
);
impl MenuSeparator {
    pub fn new(key: impl Into<Key>) -> Self {
        let key = key.into();
        let line = Node::rule(format!("{}/line", key.0)).height(1.);
        Self(Node::column(key, vec![line]).padding(Padding {
            top: Some(Space::S1),
            right: None,
            bottom: Some(Space::S1),
            left: None,
        }))
    }
}

widget!(
    /// A line between two things (`Gtk.Separator`, SwiftUI's `Divider`): across what holds
    /// it, or down it with [Separator::vertical]. It is the kit's one line, the one a list
    /// draws between its rows, so every separator in a window matches. A reader hears a
    /// separator (VIEW.md §35).
    Separator
);
impl Separator {
    /// A line across: between two things one under the other.
    pub fn new(key: impl Into<Key>) -> Self {
        Self(Node::drawing(
            key,
            Part::Separator(crate::components::Separator { vertical: false }),
        ))
    }
    /// A line down: between two things one beside the other.
    pub fn vertical(key: impl Into<Key>) -> Self {
        Self(Node::drawing(
            key,
            Part::Separator(crate::components::Separator { vertical: true }),
        ))
    }
}
widget!(
    /// What something finite is divided into, in order (a disk's partitions, what fills a
    /// phone): each part as long as its share, free room hatched. Read only. A reader hears an
    /// image with every part in words (VIEW.md §44).
    CapacityBar
);
impl CapacityBar {
    pub fn new(key: impl Into<Key>, name: impl Into<String>, parts: Vec<CapacityPart>) -> Self {
        Self(Node::drawing(
            key,
            Part::CapacityBar(crate::components::CapacityBar {
                name: name.into(),
                parts,
                thickness: None,
                legend: false,
            }),
        ))
    }
    fn edit(mut self, f: impl FnOnce(&mut crate::components::CapacityBar)) -> Self {
        if let Kind::Drawing(d) = &mut self.0.kind
            && let Part::CapacityBar(b) = d.part.as_mut()
        {
            f(b);
        }
        self
    }
    /// Each part named under the bar beside its colour, on as many lines as it takes.
    pub fn legend(self) -> Self {
        self.edit(|b| b.legend = true)
    }
    /// How tall the bar is, when not the tokens' own: thin in a row, thick as a page's subject.
    pub fn thickness(self, px: f64) -> Self {
        self.edit(|b| b.thickness = Some(px))
    }
    /// A part's colour as a dot: for an app that lists the parts in a table of its own.
    pub fn dot(key: impl Into<Key>, ink: CapacityInk) -> Node {
        crate::components::CapacityDot(ink).node(key)
    }
}
widget!(
    /// A level within a range that the app measures (`Gtk.LevelBar`, `NSLevelIndicator`,
    /// SwiftUI's `Gauge`): a battery, a signal, a disk, a password's strength. Read only. Past
    /// the marks of [LevelBar::low] or [LevelBar::high] its fill takes the warning and then
    /// the critical colour. A reader hears a level bar and its value (VIEW.md §35).
    LevelBar
);
impl LevelBar {
    /// `value` within 0..=1; [LevelBar::range] for another range.
    pub fn new(key: impl Into<Key>, value: f64) -> Self {
        Self(Node::drawing(
            key,
            Part::LevelBar(crate::components::LevelBar {
                value,
                min: 0.,
                max: 1.,
                marks: None,
                name: None,
                text: None,
                progress: false,
            }),
        ))
    }
    fn edit(mut self, f: impl FnOnce(&mut crate::components::LevelBar)) -> Self {
        if let Kind::Drawing(d) = &mut self.0.kind
            && let Part::LevelBar(l) = d.part.as_mut()
        {
            f(l);
        }
        self
    }
    /// The range its value lies in (`Gtk.LevelBar`'s min-value and max-value).
    pub fn range(self, min: f64, max: f64) -> Self {
        self.edit(|l| (l.min, l.max) = (min, max))
    }
    /// Low is bad (a battery): at or below `warning` the fill is the warning colour, at or
    /// below `critical` the critical one.
    pub fn low(self, warning: f64, critical: f64) -> Self {
        self.edit(|l| {
            l.marks = Some(crate::components::LevelMarks {
                warning,
                critical,
                high: false,
            })
        })
    }
    /// High is bad (a disk): at or above `warning` the fill is the warning colour, at or
    /// above `critical` the critical one.
    pub fn high(self, warning: f64, critical: f64) -> Self {
        self.edit(|l| {
            l.marks = Some(crate::components::LevelMarks {
                warning,
                critical,
                high: true,
            })
        })
    }
    /// What a reader calls it, when no label beside it says what it measures.
    pub fn name(self, name: impl Into<String>) -> Self {
        let name = name.into();
        self.edit(|l| l.name = Some(name))
    }
    /// What a reader hears as its value ("3 of 5 bars"); by default its share, in percent.
    pub fn value_text(self, text: impl Into<String>) -> Self {
        let text = text.into();
        self.edit(|l| l.text = Some(text))
    }
}
widget!(
    /// How far a task has come, among a page's content (`Gtk.ProgressBar`,
    /// `NSProgressIndicator`, SwiftUI's `ProgressView(value:)`): an installation, a copy. A
    /// level bar whose fill is the accent and which a reader hears as progress. Over a picture
    /// it is [ProgressBar] (VIEW.md §35).
    ProgressIndicator
);
impl ProgressIndicator {
    /// `value` is the share done, 0..=1.
    pub fn new(key: impl Into<Key>, value: f64) -> Self {
        Self(LevelBar::new(key, value).edit(|l| l.progress = true).0)
    }
    /// What a reader calls it, when no label beside it says what is under way.
    pub fn name(self, name: impl Into<String>) -> Self {
        Self(LevelBar(self.0).name(name).0)
    }
    /// What a reader hears as its value ("Step 2 of 5"); by default its share, in percent.
    pub fn value_text(self, text: impl Into<String>) -> Self {
        Self(LevelBar(self.0).value_text(text).0)
    }
}
widget!(
    /// Text that goes to an address (`Gtk.LinkButton`, SwiftUI's `Link`): underlined, and
    /// activated by a press, Enter, Space or a reader. Its host opens the address in the app
    /// the person chose for it, through the desktop's portal; a lock screen opens none. An app
    /// that handles the address itself gives [Link::action]. A reader hears a link (VIEW.md
    /// §35).
    Link
);
impl Link {
    /// `label` in `style`, going to `uri` (an absolute address: `https:`, `mailto:`…).
    pub fn new(
        key: impl Into<Key>,
        label: impl Into<String>,
        uri: impl Into<String>,
        style: TextStyle,
    ) -> Self {
        let key = key.into();
        let label = label.into();
        let mut n = Node::control(
            key.clone(),
            label.clone(),
            "",
            Node::spacer(format!("{}/label", key.0)),
        )
        .role(Role::Link)
        .corner(Corner::Token(crate::tokens::Radius::Sm));
        if let Kind::Control(c) = &mut n.kind {
            c.part = Some(Box::new(Part::Link(crate::components::Link {
                label,
                style,
                uri: uri.into(),
                reports: false,
            })));
        }
        Self(n)
    }
    /// The app opens the address itself (a place inside the app): activating reports
    /// `action` with the address as its value, and the host opens nothing.
    pub fn action(mut self, action: impl Into<String>) -> Self {
        if let Kind::Control(c) = &mut self.0.kind {
            c.action = action.into();
            if let Some(Part::Link(l)) = c.part.as_deref_mut() {
                l.reports = true;
            }
        }
        self
    }
    setters! {
        enabled(on: bool);
        /// What a reader says after its name.
        description(text: impl Into<String>);
        /// FixedState in `state` for good: the gallery's states side by side.
        shown(state: FixedState);
    }
}

widget!(
    /// Two panes and a divider between them that gives one room from the other (`Gtk.Paned`,
    /// `NSSplitView`, SwiftUI's `HSplitView`): side by side, or one above the other with
    /// [Paned::vertical]. The divider is dragged, or stepped by the arrows, Page Up and Down,
    /// Home and End once it has the focus; neither pane is made narrower than its least. The
    /// start pane's length is the app's: it gives it with [Paned::position] and takes each new
    /// one under `action`, while the divider is dragged and when it is let go. A reader hears a
    /// split pane holding a separator with that length as a value it may set (VIEW.md §37).
    Paned
);
impl Paned {
    /// `start` and `end` side by side, `start` `position` px wide (240 until the app says),
    /// the divider's lengths reported under `action`. `name` is what a reader calls it.
    pub fn new(
        key: impl Into<Key>,
        name: impl Into<String>,
        action: impl Into<String>,
        start: impl Into<Node>,
        end: impl Into<Node>,
    ) -> Self {
        let key = key.into();
        let name = name.into();
        let mut divider = Node::control(
            format!("{}/divider", key.0),
            name.clone(),
            action,
            Node::spacer(format!("{}/divider/body", key.0)),
        );
        if let Kind::Control(c) = &mut divider.kind {
            c.part = Some(Box::new(Part::Divider(crate::components::Divider {
                position: 240.,
                vertical: false,
                min: (None, None),
            })));
        }
        Self(
            Node::row(key, vec![start.into(), divider, end.into()])
                .region(crate::view::RegionRole::SplitPane, name),
        )
        .sized()
    }
    fn divider(&mut self) -> Option<&mut crate::components::Divider> {
        let Kind::Stack(s) = &mut self.0.kind else {
            return None;
        };
        let Kind::Control(c) = &mut s.children.get_mut(1)?.kind else {
            return None;
        };
        match c.part.as_deref_mut() {
            Some(Part::Divider(d)) => Some(d),
            _ => None,
        }
    }
    /// The start pane at the divider's length on the axis they share, the end pane taking
    /// the rest.
    fn sized(mut self) -> Self {
        let Some((position, vertical)) = self.divider().map(|d| (d.position.max(0.), d.vertical))
        else {
            return self;
        };
        if let Kind::Stack(s) = &mut self.0.kind
            && let [start, _, end] = s.children.as_mut_slice()
        {
            (start.width, start.height) = if vertical {
                (None, Some(position))
            } else {
                (Some(position), None)
            };
            end.grow = true;
        }
        self
    }
    /// The start pane's length in logical pixels: the last the app took under its action.
    pub fn position(mut self, px: f64) -> Self {
        if let Some(d) = self.divider() {
            d.position = px;
        }
        self.sized()
    }
    /// One pane above the other, the divider across between them.
    pub fn vertical(mut self) -> Self {
        if let Kind::Stack(s) = &mut self.0.kind {
            s.axis = crate::view::Axis::Vertical;
        }
        if let Some(d) = self.divider() {
            d.vertical = true;
        }
        self.sized()
    }
    /// The least each pane is made, in logical pixels; the tokens' `paned.minPane` until then.
    pub fn min(mut self, start: f64, end: f64) -> Self {
        if let Some(d) = self.divider() {
            d.min = (Some(start.max(0.)), Some(end.max(0.)));
        }
        self
    }
}

widget!(
    /// A row of commands along the edge of a view (`Gtk.ActionBar`, a window's bottom
    /// `NSToolbar`, SwiftUI's `.toolbar` at `.bottomBar`): some at its start, some at its end,
    /// and some in its middle, with the kit's line along the edge it borders. It only places
    /// what it holds: each command keeps its own focus and reader node, under a tool bar named
    /// `name` (VIEW.md §37).
    ActionBar
);
impl ActionBar {
    pub fn new(key: impl Into<Key>, name: impl Into<String>) -> Self {
        Self(Node::drawing(
            key,
            Part::ActionBar(crate::components::ActionBar {
                name: name.into(),
                start: vec![],
                center: vec![],
                end: vec![],
                top: false,
            }),
        ))
    }
    fn edit(mut self, f: impl FnOnce(&mut crate::components::ActionBar)) -> Self {
        if let Kind::Drawing(d) = &mut self.0.kind
            && let Part::ActionBar(b) = d.part.as_mut()
        {
            f(b);
        }
        self
    }
    /// A command at its start, after those already there.
    pub fn start(self, node: impl Into<Node>) -> Self {
        let node = node.into();
        self.edit(|b| b.start.push(node))
    }
    /// A command in its middle, after those already there.
    pub fn center(self, node: impl Into<Node>) -> Self {
        let node = node.into();
        self.edit(|b| b.center.push(node))
    }
    /// A command at its end, before those already there: the last given is the outermost,
    /// as `Gtk.ActionBar`'s `pack_end`.
    pub fn end(self, node: impl Into<Node>) -> Self {
        let node = node.into();
        self.edit(|b| b.end.insert(0, node))
    }
    /// It lies along the top of what it serves: its line goes under it.
    pub fn top(self) -> Self {
        self.edit(|b| b.top = true)
    }
}

widget!(
    /// Children one beside the other that go on to a new line when the row is full
    /// (`Gtk.FlowBox`, a flow `NSCollectionView`, a SwiftUI flow `Layout`): tags, filters,
    /// chips. Each keeps its natural width, never wider than the row. It only places what it
    /// holds; with [FlowBox::name] a reader hears them as one group (VIEW.md §37).
    FlowBox
);
impl FlowBox {
    pub fn new(key: impl Into<Key>, children: Vec<Node>) -> Self {
        Self(Node::drawing(
            key,
            Part::FlowBox(crate::components::FlowBox {
                children,
                name: None,
                gap: None,
                line_gap: None,
            }),
        ))
    }
    fn edit(mut self, f: impl FnOnce(&mut crate::components::FlowBox)) -> Self {
        if let Kind::Drawing(d) = &mut self.0.kind
            && let Part::FlowBox(b) = d.part.as_mut()
        {
            f(b);
        }
        self
    }
    /// What a reader calls the group: its children are heard inside it.
    pub fn name(self, name: impl Into<String>) -> Self {
        let name = name.into();
        self.edit(|b| b.name = Some(name))
    }
    /// The space between two children in a line; the tokens' `flow.gap` until then.
    pub fn gap(self, space: Space) -> Self {
        self.edit(|b| b.gap = Some(space))
    }
    /// The space between two lines; the tokens' `flow.lineGap` until then.
    pub fn line_gap(self, space: Space) -> Self {
        self.edit(|b| b.line_gap = Some(space))
    }
}

/// What every widget file starts with: `use nk::prelude::*;`.
pub mod prelude {
    pub use super::Widget;
}

/// A single Gregorian date. The owner rebuilds with the ISO date reported as Value::Text.
#[must_use]
pub struct Calendar {
    key: Key,
    action: String,
    date: crate::calendar::Date,
    today: Option<crate::calendar::Date>,
    style: TextStyle,
    first: crate::calendar::Weekday,
    days: [String; 7],
    title: String,
    previous: String,
    next: String,
    today_name: String,
    enabled: bool,
}
impl Calendar {
    pub fn new(
        key: impl Into<Key>,
        action: impl Into<String>,
        date: crate::calendar::Date,
        style: TextStyle,
    ) -> Self {
        Self {
            key: key.into(),
            action: action.into(),
            date,
            today: None,
            style,
            first: crate::calendar::Weekday::Monday,
            days: ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"].map(String::from),
            title: date.strftime("%B %Y").to_string(),
            previous: "Previous".into(),
            next: "Next".into(),
            today_name: "Today".into(),
            enabled: true,
        }
    }
    /// Weekday labels in display order, starting at first.
    pub fn weekdays(mut self, first: crate::calendar::Weekday, labels: [String; 7]) -> Self {
        self.first = first;
        self.days = labels;
        self
    }
    /// Localised heading and month controls.
    pub fn heading(
        mut self,
        title: impl Into<String>,
        previous: impl Into<String>,
        next: impl Into<String>,
    ) -> Self {
        self.title = title.into();
        self.previous = previous.into();
        self.next = next.into();
        self
    }
    /// Mark the owner's local date without consulting the system clock.
    pub fn today(mut self, date: crate::calendar::Date, name: impl Into<String>) -> Self {
        self.today = Some(date);
        self.today_name = name.into();
        self
    }
    pub fn enabled(mut self, on: bool) -> Self {
        self.enabled = on;
        self
    }
}
impl From<Calendar> for Node {
    fn from(c: Calendar) -> Node {
        use jiff::ToSpan;
        let key = |s: &str| format!("{}/{s}", c.key.0);
        // Arrows: the months' names are long in many languages, and a reader hears them.
        let month = |suffix: &str, label: &str, glyph: &str, by: i32| {
            let date = c.date.checked_add(by.months()).ok();
            let arrow = Node::icon(key(&format!("{suffix}/arrow")), glyph, 16.);
            let face = Node::row(key(&format!("{suffix}/face")), vec![arrow])
                .align(Align::Center)
                .justify(Justify::Center);
            Node::control(key(suffix), label, &c.action, face)
                .role(Role::Button)
                .tooltip(label)
                .width(32.)
                .height(32.)
                .value(Value::Text(date.unwrap_or(c.date).to_string()))
                .enabled(c.enabled && date.is_some())
        };
        let mut rows = vec![
            Node::row(
                key("header"),
                vec![
                    month("previous", &c.previous, "nd-pan-start", -1),
                    Node::row(
                        key("heading"),
                        vec![Node::text(key("title"), c.title.clone(), c.style.clone())],
                    )
                    .justify(Justify::Center)
                    .grow(),
                    month("next", &c.next, "nd-pan-end", 1),
                ],
            )
            .align(Align::Center)
            .gap(Space::S1),
            Node::equal_row(
                key("weekdays"),
                c.days
                    .into_iter()
                    .enumerate()
                    .map(|(i, name)| {
                        Node::row(
                            key(&format!("column/{i}")),
                            vec![
                                Node::text(key(&format!("weekday/{i}")), name, c.style.clone())
                                    .ink(Ink::Dim),
                            ],
                        )
                        .justify(Justify::Center)
                        .grow()
                    })
                    .collect(),
            )
            .gap(Space::S1),
        ];
        let offset = (c.date.first_of_month().weekday().to_monday_zero_offset()
            - c.first.to_monday_zero_offset())
        .rem_euclid(7);
        for week in 0..6 {
            let mut cells = Vec::new();
            for col in 0..7 {
                let slot = 7 * week + col;
                let day = slot + 1 - offset;
                if !(1..=c.date.days_in_month()).contains(&day) {
                    // A Spacer would take all extra width away from the days
                    // when the parent stretches the calendar after measurement.
                    cells.push(Node::row(key(&format!("blank/{slot}")), vec![]).grow());
                    continue;
                }
                let date = c
                    .date
                    .with()
                    .day(day)
                    .build()
                    .expect("day in displayed month");
                let selected = date == c.date;
                let today = Some(date) == c.today;
                let mut style = c.style.clone();
                if today {
                    style.weight = style.weight.max(700.);
                }
                let id = if selected {
                    key("selected")
                } else {
                    key(&date.to_string())
                };
                let mut node = Node::button(id, day.to_string(), &c.action, style)
                    .role(Role::Radio)
                    .marked(selected)
                    .enabled(c.enabled);
                if selected {
                    node = node.button_appearance(ButtonAppearance::Default);
                } else {
                    node = node.pointer_only();
                }
                let name = if today {
                    format!("{}, {date}", c.today_name)
                } else {
                    date.to_string()
                };
                crate::components::calendar::Day::attach(&mut node, date, name);
                cells.push(node.grow());
            }
            rows.push(Node::equal_row(key(&format!("week/{week}")), cells).gap(Space::S1));
        }
        Node::column(c.key, rows)
            .gap(Space::S1)
            .region(crate::view::RegionRole::Grouping, c.title)
    }
}

widget!(
    /// A plain multiline editor. Rebuild with the returned Value::Text to keep
    /// the selection, composition and history. Use a new key for a new document.
    TextView
);
impl TextView {
    pub fn new(
        key: impl Into<Key>,
        name: impl Into<String>,
        changed: impl Into<String>,
        text: impl Into<String>,
    ) -> Self {
        let key = key.into();
        let mut node = Node::control(
            key.clone(),
            name,
            changed,
            Node::spacer(format!("{}/body", key.0)),
        )
        .role(Role::Field);
        if let Kind::Control(c) = &mut node.kind {
            c.part = Some(Box::new(Part::TextView(
                crate::components::text_view::Document { text: text.into() },
            )));
        }
        Self(node)
    }
    setters! {enabled(on:bool);}
}
