// SPDX-License-Identifier: LGPL-3.0-or-later
//! The kit's public face (#1079): every piece an app builds with is a type named for what it is,
//! GTK's name wherever GTK has the same piece (`nk::Button`, `nk::Switch`, `nk::DropDown`),
//! built the same way: `new` with what it cannot do without, chained setters for the rest, and
//! into the tree through `Into<Node>`. An app never names a `Node` constructor; those are the
//! kit's own.
//!
//! Each type offers only the setters that mean something for it. The setters every piece has
//! (its size and how it shares a stack's room) are `Widget`'s, in `nk::prelude`.
use crate::TypeStyle;
pub use crate::components::Arrangement;
use crate::components::{
    ButtonAppearance, Disclosure, EditableField, ListSource, LongList, RowMark, Search,
    TableColumn, TableMode, TableSort, TableSource,
};
pub use crate::components::{ControlArea, ControlRange, Shape, hand_over};
use crate::tokens::Space;
use crate::view::{
    Align, Cell, Corner, FixedState, Ink, Justify, Key, Kind, Node, Padding, Role,
    SliderEnd as EndSpec, Wash,
};
use crate::{Part, Value};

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
            /// Something more a reader can do with it than press it:
            /// `name` is fixed, and arrives as `Activated::action`; `label` is what is said.
            reader_action(name: &'static str, label: impl Into<String>);
        }
    };
}

/// What [`row!`](crate::row) and [`column!`](crate::column) take as a child: any piece, an
/// `Option` of one (nothing when it is `None`), or a `Vec` of nodes in their place.
pub trait Children {
    fn add_to(self, children: &mut Vec<Node>);
}
impl<T: Into<Node>> Children for T {
    fn add_to(self, children: &mut Vec<Node>) {
        children.push(self.into());
    }
}
impl<T: Into<Node>> Children for Option<T> {
    fn add_to(self, children: &mut Vec<Node>) {
        children.extend(self.map(Into::into));
    }
}
impl Children for Vec<Node> {
    fn add_to(self, children: &mut Vec<Node>) {
        children.extend(self);
    }
}
#[doc(hidden)]
#[macro_export]
macro_rules! children {
    ($($child:expr),* $(,)?) => {{
        #[allow(unused_mut)]
        let mut children: Vec<$crate::Node> = Vec::new();
        $($crate::Children::add_to($child, &mut children);)*
        children
    }};
}
/// Children one beside the other, keyed by their place: `nk::row![name, field]`. The same
/// [`Row`] as `Row::new`, with the same setters.
#[macro_export]
macro_rules! row {
    ($($child:expr),* $(,)?) => { $crate::Row::new("", $crate::children![$($child),*]) };
}
/// Children one under the other, keyed by their place: `nk::column![title, list]`. The same
/// [`Column`] as `Column::new`, with the same setters.
#[macro_export]
macro_rules! column {
    ($($child:expr),* $(,)?) => { $crate::Column::new("", $crate::children![$($child),*]) };
}
/// A [`Label`] keyed by its place: `nk::text("Nothing yet")`.
pub fn text(text: impl Into<String>) -> Label {
    Label::new("", text)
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
    cover: Option<TabCover>,
}
/// What takes the place of a [TabView]'s pages, and where the focus goes as it opens.
#[derive(Clone, Debug)]
pub struct TabCover {
    pub page: Node,
    pub focus: Option<Key>,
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
            cover: None,
        }
    }
    /// Something in the pages' place, the strip out of the way: an overview of the tabs
    /// (VIEW.md §30).
    pub fn cover(mut self, cover: TabCover) -> Self {
        self.cover = Some(cover);
        self
    }
    /// The cover's page key, under the view's `key`.
    pub fn cover_key(key: &Key) -> Key {
        format!("{}/overview", key.0).into()
    }
    pub fn key(&self) -> &Key {
        &self.key
    }
    /// What its strip shows and reports, for what covers it.
    pub fn strip(&self) -> crate::components::TabStrip {
        let (close, close_label) = self.close.clone().unzip();
        crate::components::TabStrip {
            previews: None,
            name: self.name.clone(),
            tabs: self
                .tabs
                .iter()
                .map(|t| crate::components::TabSpec {
                    key: t.key.clone(),
                    title: t.title.clone(),
                    icon: t.icon.clone(),
                    closable: t.closable,
                })
                .collect(),
            selected: self
                .tabs
                .iter()
                .position(|t| t.key == self.selected)
                .unwrap_or(0),
            choose: self.choose.clone(),
            close,
            close_label: close_label.unwrap_or_default(),
            enabled: self.enabled,
        }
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
        if !v.tabs.is_empty() && v.tabs.iter().all(|t| t.key != v.selected) {
            crate::diagnostics::critical(format!(
                "tab view {} shows {}, which is not one of its tabs",
                v.key.0, v.selected.0
            ));
        }
        let mut shown_strip = v.strip();
        let selected = shown_strip.selected;
        let pages_key: Key = format!("{}/pages", v.key.0).into();
        let open = v.cover.is_some();
        let (cover, focus) = v.cover.map(|c| (c.page, c.focus)).unzip();
        shown_strip.previews = Some(Box::new(crate::components::TabPreviews {
            group: v.key.clone(),
            source: pages_key.clone(),
            open,
            focus: focus.flatten(),
        }));
        let strip_key = TabView::strip_key(&v.key);
        let mut strip = Node::control(
            strip_key.clone(),
            v.name,
            v.choose,
            Node::spacer(format!("{}/body", strip_key.0)),
        )
        .enabled(v.enabled);
        if let Kind::Control(c) = &mut strip.kind {
            c.part = Some(Box::new(Part::TabStrip(shown_strip)));
            // Its tabs and close buttons take the pointer and the keys; the strip is a reader's
            // tab list only.
            c.pointer = false;
            c.keys = false;
        }
        let pages = if v.tabs.is_empty() && !open {
            Node::spacer(pages_key)
        } else {
            let shown = if open {
                TabView::cover_key(&v.key)
            } else {
                v.tabs[selected].key.clone()
            };
            let mut pages: Vec<DeckPage> = v
                .tabs
                .into_iter()
                .map(|t| DeckPage {
                    key: t.key,
                    page: t.page,
                })
                .collect();
            if let Some(page) = cover {
                pages.push(DeckPage {
                    key: TabView::cover_key(&v.key),
                    page: Some(page),
                });
            }
            // A tab's page comes at once, as GTK's do: the strip already says which it is. So
            // does a cover, with the focus on the card of the tab that was on show.
            PageDeck::new(pages_key, shown, pages).fade(false).into()
        };
        // While something covers the pages the strip is out of the way.
        let strip = Node::reveal(format!("{}/reveal", strip_key.0), !open, strip);
        Column::new(v.key, vec![strip, pages.grow()])
            .gap(Space::S2)
            .into()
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
        /// Glass of this kind; `glass()` is `GlassKind::Panel`. What lies on it takes the
        /// colours that kind asks for, whatever the appearance.
        glass_kind(kind: crate::GlassKind);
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
    /// `text` in the window's body style.
    pub fn new(key: impl Into<Key>, text: impl Into<String>) -> Self {
        Self(Node::text(key, text, TypeStyle::BODY))
    }
    /// Another step of the type scale: `.style(Type::Small)`, `.style((Type::Title2,
    /// Weight::Semibold))`.
    pub fn style(mut self, style: impl Into<TypeStyle>) -> Self {
        if let Kind::Text(t) = &mut self.0.kind {
            let centered = t.style.is_centered();
            t.style = style.into();
            if centered {
                t.style = t.style.clone().centered();
            }
        }
        self
    }
    /// Its lines centred on each other, for a text that stands in the middle of a page: with
    /// `wrap`, its second line is not left at the side.
    pub fn centered(mut self) -> Self {
        if let Kind::Text(t) = &mut self.0.kind {
            t.style = t.style.clone().centered();
        }
        self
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
    /// The keys of a keyboard shortcut, each on a keycap: Ctrl, Shift, N (`Gtk.ShortcutLabel`;
    /// a menu's key equivalent in AppKit). Never a control. A reader hears it once, as
    /// "Ctrl+Shift+N" (VIEW.md §29).
    ShortcutHint
);
impl ShortcutHint {
    /// `accelerator` in GTK's syntax (`<Control><Shift>n`, `<Primary>q`, `F1`; shortcuts that
    /// do the same separated by spaces).
    pub fn new(key: impl Into<Key>, accelerator: &str) -> Self {
        Self(Node::shortcut_hint(key, accelerator, TypeStyle::CAPTION))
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
                corner: None,
                icon: None,
            }),
        ))
    }
    /// Cut to `corner` and with no border, as a cover beside its title. With an empty
    /// description a reader skips it: the title says it.
    pub fn corner(mut self, corner: Corner) -> Self {
        if let Kind::Drawing(d) = &mut self.0.kind
            && let Part::Picture(p) = d.part.as_mut()
        {
            p.corner = Some(corner);
        }
        self
    }
    /// The glyph `size` px across shown in its middle while there is no raster under its
    /// identifier: a track without a cover.
    pub fn icon(mut self, name: impl Into<String>, size: f64) -> Self {
        if let Kind::Drawing(d) = &mut self.0.kind
            && let Part::Picture(p) = d.part.as_mut()
        {
            p.icon = Some((name.into(), size));
        }
        self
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
    /// A button (`Gtk.Button`). `new` gives a labelled one, `icon` one with only a glyph, and
    /// `with_child` one whose content is anything (a tile, a card, a row).
    Button
);
impl Button {
    pub fn new(key: impl Into<Key>, label: impl Into<String>, action: impl Into<String>) -> Self {
        let mut node = Node::button(key, label, action, TypeStyle::BODY);
        if let Kind::Control(c) = &mut node.kind
            && let Some(Part::Button(b)) = c.part.as_deref_mut()
        {
            b.style = None;
        }
        Self(node)
    }
    /// Only a glyph (`gtk_button_new_from_icon_name`, `.flat`): round, as tall as a labelled
    /// button, with nothing drawn until the pointer is on it. `name` is what a reader calls it.
    pub fn icon(
        key: impl Into<Key>,
        name: impl Into<String>,
        glyph: impl Into<String>,
        action: impl Into<String>,
    ) -> Self {
        Self::glyph(key.into(), name, glyph, action, Space::S2)
    }
    /// A smaller `icon`, for what stands on a corner or inside a header: a card's close, the
    /// badge that takes a tile away.
    pub fn small_icon(
        key: impl Into<Key>,
        name: impl Into<String>,
        glyph: impl Into<String>,
        action: impl Into<String>,
    ) -> Self {
        Self::glyph(key.into(), name, glyph, action, Space::S1)
    }
    fn glyph(
        key: Key,
        name: impl Into<String>,
        glyph: impl Into<String>,
        action: impl Into<String>,
        room: Space,
    ) -> Self {
        let glyph = Node::icon(format!("{}/glyph", key.0), glyph, 16.);
        let content =
            Node::row(format!("{}/inside", key.0), vec![glyph]).padding(Padding::all(room));
        Self::with_child(key, name, action, content)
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
        /// What it holds shows that state (a tile's lit badge): readers hear it, and the
        /// button draws none of its own.
        mark_inside();
        /// Whether the component it holds is on (a tile's switch, a toggle's light).
        on(on: bool);
        /// Its content drawn on the kit's own surface rather than glass.
        surface();
        /// Swiped across, its card follows the pointer and, released far enough, reports
        /// `action`.
        swipe(action: impl Into<String>);
    }
    /// In a page's content: `Default` for the action the page is for, in the accent (Save,
    /// Open; `.suggested-action`, AppKit's default button), `Destructive` for one that offers
    /// to delete or discard, in a faint red, `ConfirmDestructive` for the last step, the one
    /// that does it, in solid red (`.destructive-action`), `Flat` for one that draws nothing
    /// until the pointer is on it (`.flat`), glass included. `Normal` otherwise (#1156).
    pub fn appearance(self, appearance: ButtonAppearance) -> Self {
        Self(self.0.button_appearance(appearance))
    }
    /// A labelled one as tall as `small_icon`, for a row of a list or a header
    /// (`.controlSize(.small)`). A page's own actions keep the usual height.
    pub fn small(mut self) -> Self {
        if let Kind::Control(c) = &mut self.0.kind
            && let Some(Part::Button(b)) = c.part.as_deref_mut()
        {
            b.small = true;
            b.corner = Corner::Token(crate::tokens::Radius::Xs);
        }
        self
    }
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
    /// A checkbox, or a radio of a group (`Gtk.CheckButton`), with its text: a click on either
    /// marks it. A group's radios go next to each other: the arrows move the choice and Tab
    /// stops at the group once.
    CheckButton
);
impl CheckButton {
    pub fn new(
        key: impl Into<Key>,
        label: impl Into<String>,
        action: impl Into<String>,
        on: bool,
    ) -> Self {
        let label = label.into();
        Self::labelled(Node::check_control(key, label.clone(), action, on), label)
    }
    /// One radio of a group; `action` is reported when it is chosen.
    pub fn radio(
        key: impl Into<Key>,
        label: impl Into<String>,
        action: impl Into<String>,
        chosen: bool,
    ) -> Self {
        let label = label.into();
        Self::labelled(
            Node::radio_control(key, label.clone(), action, chosen),
            label,
        )
    }
    /// The mark, then the text beside its first line, no wider than they are: the room left in
    /// the row does not answer.
    fn labelled(mut node: Node, label: String) -> Self {
        let key = node.key.0.clone();
        if let Kind::Control(c) = &mut node.kind {
            let mark = std::mem::replace(&mut *c.child, Node::spacer(""));
            let text = Node::text(format!("{key}/label"), label, TypeStyle::BODY).lines(usize::MAX);
            *c.child = Node::row(format!("{key}/content"), vec![mark, text])
                .gap(Space::S2)
                .align(Align::FirstLine);
        }
        Self(node.across(Align::Start))
    }
    /// Only the mark, for one whose text stands elsewhere (a table's column, a tile): the
    /// label is then what a reader calls it.
    pub fn mark_only(mut self) -> Self {
        if let Kind::Control(c) = &mut self.0.kind
            && let Kind::Stack(row) = &mut c.child.kind
            && !row.children.is_empty()
        {
            *c.child = row.children.remove(0);
        }
        self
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
    /// A glyph for each option, in their order (`nd-` names), shown before its name in the
    /// list.
    pub fn icons(mut self, icons: Vec<String>) -> Self {
        if let Kind::Control(c) = &mut self.0.kind
            && let Some(Part::Dropdown(d)) = c.part.as_deref_mut()
        {
            d.icons = icons;
        }
        self
    }
    /// The form that floats over content: a glass capsule with the chosen option and, on a
    /// disc at its end, its glyph (the arrow when the options have none).
    pub fn floating(mut self) -> Self {
        if let Kind::Control(c) = &mut self.0.kind
            && let Some(Part::Dropdown(d)) = c.part.as_deref_mut()
        {
            d.floating = true;
        }
        self.glass()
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
                in_bar: false,
            },
        ))
    }
    /// In a bar's capsule (`nk::shell::BarCapsule`): the bar's pill and glyph.
    pub fn in_bar(mut self) -> Self {
        if let Kind::Control(c) = &mut self.0.kind
            && let Some(Part::MenuButton(b)) = c.part.as_deref_mut()
        {
            b.in_bar = true;
        }
        self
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
    /// A bar's capsule: a pill of glass whose items stand one step apart and one step in from
    /// its edge. The desktop's bar and the login screen's are made of it.
    BarCapsule
);
impl BarCapsule {
    pub fn new(key: impl Into<Key>, items: Vec<Node>) -> Self {
        let key = key.into();
        let row = Row::new(format!("{}/items", key.0), items)
            .gap(Space::S1)
            .padding(Padding::all(Space::S1))
            .align(Align::Center);
        Self(Frame::new(key, Corner::Pill, row).glass().into())
    }
    setters! {
        /// How shown its glass and content are, 0 to 1.
        opacity(o: f64);
    }
}
widget!(
    /// Glass that is one piece when it changes (SwiftUI's `GlassEffectContainer`): every pane in
    /// `content` is drawn with the others as one silhouette. At rest each stands on its own.
    /// When what the group shows changes (`change`), or a pane comes or goes, they become one
    /// shape, trade places and part: a new one comes out of the edge of the nearest, and one
    /// that leaves goes back into it. Up to eight panes, on one surface.
    GlassGroup
);
impl GlassGroup {
    pub fn new(content: impl Into<Node>) -> Self {
        let mut n = content.into();
        n.glass_group = Some(String::new());
        Self(n)
    }
    /// What the group shows, by a name of the app's own: the panes trade when it is another
    /// one, though the same panes stay (a capsule that now shows what its button showed).
    pub fn change(mut self, shows: impl Into<String>) -> Self {
        self.0.glass_group = Some(shows.into());
        self
    }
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
        if let Kind::Control(c) = &mut self.0.kind
            && let Some(Part::Slider(s)) = c.part.as_deref_mut()
        {
            s.content = Some(Box::new(content.into()));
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
    /// `name` is its row's title.
    pub fn new(
        key: impl Into<Key>,
        name: impl Into<String>,
        action: impl Into<String>,
        range: SliderRange,
    ) -> Self {
        Self {
            key: key.into(),
            end: EndSpec {
                name: name.into(),
                action: action.into(),
                slider: range,
                icons: None,
                disabled: false,
                full_width: false,
            },
        }
    }
    /// The slider takes all the room its line leaves: a line of its own in a panel, where no
    /// title stands beside it.
    pub fn full_width(mut self) -> Self {
        self.end.full_width = true;
        self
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
        let full = s.end.full_width;
        let node = Node::slider_end(s.key, s.end);
        if full { node.grow() } else { node }
    }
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
    /// The bytes of its text selected when the keyboard arrives at it, in place of all of
    /// them: a file's name without its extension (`nk::files::stem`).
    pub fn selecting(mut self, part: std::ops::Range<usize>) -> Self {
        if let Some(e) = self.editable() {
            e.selecting = Some(part);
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
    ) -> Self {
        let (hour, minute) = crate::components::parse_time(time).unwrap_or((0, 0));
        Self(
            crate::components::TimeField {
                hour,
                minute,
                style: TypeStyle::BODY,
            }
            .node(key, name, changed)
            // As wide as its time, not as its parent is.
            .across(Align::Start),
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
    /// `name` shows while it is empty. `changed` is reported with the new text; `clear_label` is
    /// what a reader calls the clear button.
    pub fn new(
        key: impl Into<Key>,
        name: impl Into<String>,
        changed: impl Into<String>,
        text: impl Into<String>,
        clear_label: impl Into<String>,
    ) -> Self {
        let name = name.into();
        let mut field = EditableField::new(text);
        field.placeholder.clone_from(&name);
        Self {
            key: key.into(),
            search: Search {
                field,
                name,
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
    #[doc(hidden)]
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
            mark: nk_platform::strings::decimal_mark(),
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
    /// How many decimals it shows (and keeps), after the person's own mark (`,` or `.`).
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
    /// A width of its own. Without one it is as wide as the numbers of its range need.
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
    /// Something floats over the list's ends (a window's header, a capsule at its foot): `top`
    /// and `bottom` stay clear before the first row and after the last, and scroll away with
    /// them, so the rows pass under what floats.
    pub fn clear(mut self, top: f64, bottom: f64) -> Self {
        self.list.clear = (top, bottom);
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
    /// The room between a row's edge and its text, for what lines up with it.
    pub const INSET: Space = crate::view::ROW_INSET;
    pub fn new(key: impl Into<Key>, title: impl Into<String>) -> Self {
        Self {
            key: key.into(),
            row: crate::view::ListRow {
                title: title.into(),
                ..Default::default()
            },
            role: None,
            marked: None,
            shown: None,
        }
    }
    /// The second line, under its title.
    pub fn subtitle(mut self, text: impl Into<String>) -> Self {
        self.row.subtitle = Some(text.into());
        self
    }
    /// Its title in another step than the kit's Body: one that heads the rows under it.
    pub fn title_style(mut self, style: impl Into<TypeStyle>) -> Self {
        self.row.title_style = style.into();
        self
    }
    /// The interface glyph it starts with, in the one size every row's has.
    pub fn icon(self, name: impl Into<String>) -> Self {
        let glyph = Node::icon(format!("{}/icon", self.key.0), name, crate::view::ROW_GLYPH);
        self.leading(glyph)
    }
    /// What it starts with, before its title, when it is not a glyph (`icon`): an
    /// application's icon, a person's picture (`Adw.ActionRow`'s prefix).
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
    /// The arrow of a row that opens something, a page or a dialog: at its very end, after
    /// what it ends with, dimmer than its title.
    pub fn chevron(mut self) -> Self {
        self.row.chevron = true;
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
    selected: Option<usize>,
    enabled: bool,
}
impl ListBox {
    pub fn new(
        key: impl Into<Key>,
        name: impl Into<String>,
        action: impl Into<String>,
        options: Vec<ListBoxOption>,
    ) -> Self {
        Self {
            key: key.into(),
            name: name.into(),
            action: action.into(),
            options,
            option_keys: None,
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
        selected: Option<&Key>,
    ) -> Self {
        let (keys, options): (Vec<_>, Vec<_>) = options.into_iter().unzip();
        if keys.iter().collect::<std::collections::HashSet<_>>().len() != keys.len() {
            crate::diagnostics::critical(
                "keyed list box requires unique option keys. Using index selection.".into(),
            );
            return Self::new(key, name, action, options);
        }
        let index = selected.and_then(|selected| keys.iter().position(|key| key == selected));
        let mut list = Self::new(key, name, action, options).selected(index);
        list.option_keys = Some(keys);
        list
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
                let mut row = ListRow::new(key.clone(), option.title)
                    .action(&list.action)
                    .role(Role::Option)
                    .enabled(enabled)
                    .marked(selected);
                if let Some(text) = option.subtitle {
                    row = row.subtitle(text);
                }
                let ink = if enabled { Ink::Primary } else { Ink::Disabled };
                row.row.leading = option.icon.map(|name| {
                    Node::icon(format!("{key}/icon"), name, crate::view::ROW_GLYPH).ink(ink)
                });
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
    /// One choice of several: the tick when it is the one in use, as in a dropdown's list. A
    /// reader hears one of a group (`Gtk.PopoverMenu`'s radio item).
    pub fn radio(
        key: impl Into<Key>,
        label: impl Into<String>,
        action: impl Into<String>,
        on: bool,
    ) -> Self {
        Self(Node::marked_row(key, label, action, RowMark::Radio, on))
    }
    /// The interface glyph before its label (`nd-…`). Give one to every command of a menu or
    /// to none, so their labels line up.
    pub fn icon(self, name: impl Into<String>) -> Self {
        Self(self.0.row_icon(name))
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
    /// [LevelBar] round, with a short text in the middle (SwiftUI's circular `Gauge`): a
    /// processor's load on a tile, where a bar does not fit. Its marks, name and value are the
    /// level bar's; the text is only drawn (VIEW.md §35).
    LevelRing
);
impl LevelRing {
    /// `value` within 0..=1, `size` the ring's side.
    pub fn new(key: impl Into<Key>, value: f64, size: f64) -> Self {
        Self(Node::drawing(
            key,
            Part::LevelRing(crate::components::LevelRing {
                level: crate::components::LevelBar {
                    value,
                    min: 0.,
                    max: 1.,
                    marks: None,
                    name: None,
                    text: None,
                },
                size,
                label: None,
            }),
        ))
    }
    fn edit(mut self, f: impl FnOnce(&mut crate::components::LevelRing)) -> Self {
        if let Kind::Drawing(d) = &mut self.0.kind
            && let Part::LevelRing(r) = d.part.as_mut()
        {
            f(r);
        }
        self
    }
    /// What is drawn in the middle: the value, short.
    pub fn label(self, text: impl Into<String>) -> Self {
        let text = text.into();
        self.edit(|r| r.label = Some(text))
    }
    /// High is bad (a disk): at or above `warning` the fill is the warning colour, at or
    /// above `critical` the critical one.
    pub fn high(self, warning: f64, critical: f64) -> Self {
        self.edit(|r| {
            r.level.marks = Some(crate::components::LevelMarks {
                warning,
                critical,
                high: true,
            })
        })
    }
    /// Low is bad (a battery): at or below `warning` the fill is the warning colour, at or
    /// below `critical` the critical one.
    pub fn low(self, warning: f64, critical: f64) -> Self {
        self.edit(|r| {
            r.level.marks = Some(crate::components::LevelMarks {
                warning,
                critical,
                high: false,
            })
        })
    }
    /// What a reader calls it, when nothing beside it says what it measures.
    pub fn name(self, name: impl Into<String>) -> Self {
        let name = name.into();
        self.edit(|r| r.level.name = Some(name))
    }
    /// What a reader hears as its value; by default its share, in percent.
    pub fn value_text(self, text: impl Into<String>) -> Self {
        let text = text.into();
        self.edit(|r| r.level.text = Some(text))
    }
}
widget!(
    /// A battery's glyph, filled in proportion to its charge: green while it charges, red when
    /// it is low. Only drawn: what holds it says the charge (VIEW.md §35).
    BatteryIcon
);
impl BatteryIcon {
    /// `charge` is 0..=1, `size` its side, as an [Image]'s.
    pub fn new(key: impl Into<Key>, charge: f64, size: f64) -> Self {
        Self(Node::drawing(
            key,
            Part::BatteryIcon(crate::components::BatteryIcon {
                charge,
                charging: false,
                size,
            }),
        ))
    }
    pub fn charging(mut self, on: bool) -> Self {
        if let Kind::Drawing(d) = &mut self.0.kind
            && let Part::BatteryIcon(b) = d.part.as_mut()
        {
            b.charging = on;
        }
        self
    }
}
widget!(
    /// How far a task has come (`Gtk.ProgressBar`, `NSProgressIndicator`, SwiftUI's
    /// `ProgressView(value:)`): an installation, a copy. It fills with the accent, and a reader
    /// hears it as progress (VIEW.md §35). `.over_picture(ink)` is the same bar on an icon or a
    /// photograph.
    ProgressBar
);
impl ProgressBar {
    /// `value` is the share done, 0..=1.
    pub fn new(key: impl Into<Key>, value: f64) -> Self {
        Self(Node::drawing(
            key,
            Part::ProgressBar(crate::components::ProgressBar {
                value,
                name: None,
                text: None,
                over: None,
            }),
        ))
    }
    fn edit(mut self, f: impl FnOnce(&mut crate::components::ProgressBar)) -> Self {
        if let Kind::Drawing(d) = &mut self.0.kind
            && let Part::ProgressBar(b) = d.part.as_mut()
        {
            f(b);
        }
        self
    }
    /// What a reader calls it, when no label beside it says what is under way.
    pub fn name(self, name: impl Into<String>) -> Self {
        let name = name.into();
        self.edit(|b| b.name = Some(name))
    }
    /// What a reader hears as its value ("Step 2 of 5"); by default its share, in percent.
    pub fn value_text(self, text: impl Into<String>) -> Self {
        let text = text.into();
        self.edit(|b| b.text = Some(text))
    }
    /// Over a picture (GTK's `.osd`): a dark rim keeps it readable on anything, `ink` fills it
    /// and it is as thick as the rectangle it is placed in (`Overlay::layer_in`). Silent to a
    /// reader: the control the picture belongs to says it.
    pub fn over_picture(self, ink: [u8; 4]) -> Self {
        Self(self.edit(|b| b.over = Some(ink)).0.presentational())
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
    /// `label`, going to `uri` (an absolute address: `https:`, `mailto:`…).
    pub fn new(key: impl Into<Key>, label: impl Into<String>, uri: impl Into<String>) -> Self {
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
                style: TypeStyle::BODY,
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

/// A single Gregorian date, chosen (`new`), or a month to look at (`month`). The owner rebuilds
/// with the ISO date reported as Value::Text.
#[must_use]
pub struct Calendar {
    key: Key,
    action: String,
    date: crate::calendar::Date,
    today: Option<crate::calendar::Date>,
    first: crate::calendar::Weekday,
    days: [String; 7],
    title: String,
    previous: String,
    next: String,
    today_name: String,
    back: Option<String>,
    chooses: bool,
    enabled: bool,
}
impl Calendar {
    pub fn new(
        key: impl Into<Key>,
        action: impl Into<String>,
        date: crate::calendar::Date,
    ) -> Self {
        Self {
            key: key.into(),
            action: action.into(),
            date,
            today: None,
            first: crate::calendar::Weekday::Monday,
            days: ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"].map(String::from),
            title: date.strftime("%B %Y").to_string(),
            previous: "Previous".into(),
            next: "Next".into(),
            today_name: "Today".into(),
            back: None,
            chooses: true,
            enabled: true,
        }
    }
    /// The month of `date`, to look at: its days are numbers and none is chosen, today's
    /// (`today`) is filled, and only the month buttons act.
    pub fn month(
        key: impl Into<Key>,
        action: impl Into<String>,
        date: crate::calendar::Date,
    ) -> Self {
        Self {
            chooses: false,
            ..Self::new(key, action, date)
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
    /// A button between the month's that goes back to `today`; the title then leads the row.
    pub fn today_button(mut self, label: impl Into<String>) -> Self {
        self.back = Some(label.into());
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
            Node::from(Button::icon(key(suffix), label, glyph, &c.action))
                .tooltip(label)
                .value(Value::Text(date.unwrap_or(c.date).to_string()))
                .enabled(c.enabled && date.is_some())
        };
        let heading = |justify| {
            let title = Node::text(key("title"), c.title.clone(), TypeStyle::BODY);
            Node::row(key("heading"), vec![title])
                .justify(justify)
                .grow()
        };
        let previous = month("previous", &c.previous, "nd-pan-start", -1);
        let next = month("next", &c.next, "nd-pan-end", 1);
        let back = c.back.as_ref().zip(c.today).map(|(label, today)| {
            Node::from(Button::new(key("back"), label, &c.action))
                .button_appearance(ButtonAppearance::Flat)
                .value(Value::Text(today.to_string()))
                .enabled(c.enabled)
        });
        let mut rows = vec![
            Node::row(
                key("header"),
                match back {
                    None => vec![previous, heading(Justify::Center), next],
                    Some(back) => vec![heading(Justify::Start), previous, back, next],
                },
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
                                Node::text(key(&format!("weekday/{i}")), name, TypeStyle::BODY)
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
                    // Room as tall as a day: a month of five weeks is as tall as one of six.
                    let mut room =
                        Node::button(key(&format!("blank/{slot}")), "", "", TypeStyle::BODY);
                    crate::components::calendar::Day::attach(
                        &mut room,
                        c.date,
                        String::new(),
                        false,
                    );
                    cells.push(room.presentational().grow());
                    continue;
                }
                let date = c
                    .date
                    .with()
                    .day(day)
                    .build()
                    .expect("day in displayed month");
                let today = Some(date) == c.today;
                let selected = if c.chooses { date == c.date } else { today };
                let weight = if today {
                    crate::Weight::Bold
                } else {
                    crate::Weight::Regular
                };
                let id = if selected {
                    key("selected")
                } else {
                    key(&date.to_string())
                };
                let mut node =
                    Node::button(id, day.to_string(), &c.action, (crate::Type::Body, weight))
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
                } else if c.chooses {
                    date.to_string()
                } else {
                    day.to_string()
                };
                crate::components::calendar::Day::attach(&mut node, date, name, c.chooses);
                cells.push(node.grow());
            }
            rows.push(Node::equal_row(key(&format!("week/{week}")), cells).gap(Space::S1));
        }
        Node::column(c.key, rows)
            .gap(Space::S1)
            // As wide as its days need, not as its parent is.
            .across(Align::Start)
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
