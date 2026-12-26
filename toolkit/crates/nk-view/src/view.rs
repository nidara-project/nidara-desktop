// SPDX-License-Identifier: LGPL-3.0-or-later
//! The view: a value a surface builds from its model on each change (VIEW.md §2).
use crate::TypeStyle;
use crate::tokens::{Radii, Radius, Space};
use serde::{Deserialize, Serialize};

/// A node's identity, taken from the surface's model (a notification's id, a group's key),
/// never from its position. Hover, press, focus, text layouts and the regions declared to
/// Hyalo follow the key across rebuilds.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct Key(pub String);
impl<T: Into<String>> From<T> for Key {
    fn from(s: T) -> Self {
        Key(s.into())
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Node {
    pub key: Key,
    /// In a `Stack`, this child takes a share of the room left on the main axis when no
    /// `Spacer` does.
    #[serde(default)]
    pub grow: bool,
    /// A width or height the surface's tokens fix (a window frame's sidebar, its header's
    /// band), never a literal: what it holds is laid out in it.
    #[serde(default)]
    pub width: Option<f64>,
    #[serde(default)]
    pub height: Option<f64>,
    /// At most this wide however much room it is given: a column of text that would read
    /// badly wider (an empty state's).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_width: Option<f64>,
    /// A preferred height may yield to this floor when its column runs short.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub height_floor: Option<f64>,
    /// At least the kit's row height (`ROW_HEIGHT.single`), whatever its content measures; taller
    /// when its content is.
    #[serde(default)]
    pub row_floor: bool,
    /// Decorative structure: layout/input remain, its automatic reader node is omitted.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub presentation: bool,
    /// An `nk::ListRow`: two of them next to each other in one stack get the kit's separator
    /// between them (`list.separator`, #1156).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub list_row: bool,
    /// A rule: the kit's separator drawn along it, between the two things it stands between
    /// (`list.separator`), and hidden next to one that is lit (#1156).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub rule: bool,
    /// Made of glass (`Node::glass`): Hyalo's glass in its own shape under it, instead of what
    /// it paints for itself.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub glass: bool,
    /// With `glass`: over what its own surface draws (`Node::over_content`).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub glass_over: bool,
    /// A short text that says what it is or does, shown beside it after the pointer rests on
    /// it (or the keyboard reaches it), and a reader's description of it (VIEW.md §27).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tooltip: Option<String>,
    /// Its tooltip points at it, as the dock's do (`pointing_tooltip`).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub tooltip_points: bool,
    /// Where it sits in the room its parent gives it (VIEW.md "One placement"). Read only by
    /// the layout; what it leaves unset is its parent's default.
    #[serde(default, skip_serializing_if = "Place::is_default")]
    pub place: Place,
    /// The glass in it is one group (`nk::GlassGroup`), and what the group shows now: when
    /// this differs from the last build's, the group changes shape.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub glass_group: Option<String>,
    pub kind: Kind,
}

/// Where a node sits in the room its parent gives it, its slot: on each axis and with a
/// margin around it (VIEW.md "One placement"). GTK's `halign`, `valign` and margins. The
/// layout is the only reader: a component never computes where its own content goes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Place {
    /// Across, in its slot; `None` is its parent's default (a stack's `align`, a layer's).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub across: Option<Align>,
    /// Down, in its slot; `None` is its parent's default.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub down: Option<Align>,
    /// Room kept around it, outside it.
    #[serde(default, skip_serializing_if = "Margin::is_none")]
    pub margin: Margin,
}
impl Place {
    pub fn is_default(&self) -> bool {
        self.across.is_none() && self.down.is_none() && self.margin.is_none()
    }
}

/// A margin is either a spacing reference or an already resolved component token.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Margin {
    Spacing(Padding),
    /// Logical pixels in top, right, bottom, left order.
    Resolved([f64; 4]),
}
impl Margin {
    pub fn is_none(&self) -> bool {
        match self {
            Self::Spacing(padding) => padding.is_none(),
            Self::Resolved(sides) => *sides == [0.; 4],
        }
    }
}
impl Default for Margin {
    fn default() -> Self {
        Self::Spacing(Padding::default())
    }
}

/// The closed set of node kinds (VIEW.md §2).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Kind {
    Stack(Stack),
    Frame(Frame),
    /// A group of rows on the window's own background, not glass: Settings' card, filled
    /// with `--nidara-surface` at the group radius. Glass is for what lies over content
    /// (a sidebar, a menu, a button); a section of a page is a group (VIEW.md §13.2).
    Group(Group),
    Text(Text),
    Icon(Icon),
    Spacer,
    Control(Control),
    Reveal(Reveal),
    Scroll(Scroll),
    Overlay(Overlay),
    Grid(Grid),
    Constraints(crate::constraint::Layout),
    /// A component drawn inside a control, inheriting its interaction.
    Drawing(crate::components::Drawing),
    /// A row the surface did not build, at the height it had when it was (VIEW.md §8).
    Placeholder(f64),
}

/// A list row (VIEW.md §13.6): the kit's general row in a list or a group of rows, in any
/// app and for anything — its title, an optional second line under it, what it starts and
/// ends with. Settings was its first user; the name says what it is (#1156).
#[derive(Clone, Debug)]
pub struct ListRow {
    pub title: String,
    pub title_style: TypeStyle,
    pub subtitle: Option<String>,
    pub subtitle_style: TypeStyle,
    /// What the row ends with. In a row that is not activatable: a control that responds on its
    /// own (`switch_control`, a button, a slider). In an activatable one: what it shows, drawn
    /// only (`Node::switch`, a mark, a chevron), since the row is then the control.
    pub trailing: Option<Node>,
    pub leading: Option<Node>,
    /// The row responds as a whole and reports this action (GNOME's activatable row). Off by
    /// default: the control in it responds, not the row.
    pub action: Option<String>,
    /// It ends in the arrow of a row that opens something, after `trailing`.
    pub chevron: bool,
    pub disabled: bool,
}

impl Default for ListRow {
    fn default() -> Self {
        Self {
            title: String::new(),
            title_style: TypeStyle::BODY,
            subtitle: None,
            subtitle_style: TypeStyle::SMALL,
            trailing: None,
            leading: None,
            action: None,
            chevron: false,
            disabled: false,
        }
    }
}

/// What a list row ends with when its control is a slider (VIEW.md §13.7): Settings' slider
/// row.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SliderEnd {
    /// What a reader calls the slider: its row's title.
    pub name: String,
    /// Reported on every change; read the value with `ViewState::value`.
    pub action: String,
    pub slider: Slider,
    /// The glyphs at its lesser and greater ends (`nd-` names), as Brightness has.
    pub icons: Option<[String; 2]>,
    pub disabled: bool,
    /// The slider takes the room its line leaves, instead of its own width.
    #[serde(default)]
    pub full_width: bool,
}

/// Something that opens and closes in place, unrolling downward (VIEW.md §6).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Reveal {
    pub open: bool,
    pub child: Box<Node>,
}

/// A base and layers placed over it (VIEW.md §9): the base alone gives the size, as
/// `Gtk.Overlay` measured only its child.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Overlay {
    pub base: Box<Node>,
    pub layers: Vec<OverlayChild>,
}
/// One layer over an overlay's base: aligned on each axis within the base, kept `inset` from
/// its edges. `Stretch` fills the axis; `FirstLine` is `Start`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct OverlayChild {
    pub across: Align,
    pub down: Align,
    pub inset: Padding,
    /// Placed at its natural size with its top-left here, from the base's (§9); `across`,
    /// `down` and `inset` then do not apply.
    #[serde(default)]
    pub at: Option<(f64, f64)>,
    /// Placed exactly here, at this size, from the base's top-left, and off the device-pixel
    /// grid, it and all it holds (GTK's snapshot translation): for what moves continuously, a
    /// dock's magnified icons, which on the grid would step a pixel at a time. `across`,
    /// `down`, `inset` and `at` then do not apply.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub frame: Option<crate::Rect>,
    pub child: Node,
}

/// Tiles on a grid of square cells (VIEW.md §12.4): `columns` cells of `unit` across,
/// `gap` between them, as many rows as the tiles reach. Where each tile goes is the
/// surface's to decide; the grid places what it is given, its child filling its cells.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Grid {
    pub columns: usize,
    pub unit: f64,
    pub gap: f64,
    pub cells: Vec<Cell>,
}
/// One tile: its first cell and how many cells it spans across and down.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Cell {
    pub at: (usize, usize),
    pub span: (usize, usize),
    pub child: Node,
}
impl Grid {
    /// The rows its tiles reach.
    pub fn rows(&self) -> usize {
        self.cells
            .iter()
            .map(|c| c.at.1 + c.span.1)
            .max()
            .unwrap_or(0)
    }
    /// The length of `n` cells and the gaps between them.
    pub fn span(&self, n: usize) -> f64 {
        if n == 0 {
            0.
        } else {
            n as f64 * self.unit + (n - 1) as f64 * self.gap
        }
    }
    /// Where a cell starts, from the grid's edge.
    pub fn start(&self, n: usize) -> f64 {
        n as f64 * (self.unit + self.gap)
    }
}

/// A region that shows its child through a viewport, scrolled vertically (VIEW.md §8).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Scroll {
    pub child: Box<Node>,
    /// A band at its top that something floats over (a search over a grid): the content
    /// scrolls under it, a control brought into view lands below it, and the bar starts
    /// below it.
    #[serde(default)]
    pub floating: f64,
    /// The child is at least as tall as the region, so a column in it can centre or spread
    /// what it holds while it fits and still scrolls once it does not.
    #[serde(default)]
    pub fill: bool,
    /// When its chosen entry changes (a sidebar's page), the region brings it into view by
    /// as little as shows it, as keyboard focus does: a page opened from elsewhere (a link,
    /// back and forward, a launch on a page) is never chosen out of sight.
    #[serde(default)]
    pub follows_choice: bool,
    /// Each line of it fades as it leaves by the top, so none is cut in two there.
    #[serde(default)]
    pub soft_top: bool,
    /// What it holds starts this far in, clear of a sidebar that floats over its start. A
    /// region inside it that begins right there shows what it draws past that edge.
    #[serde(default)]
    pub starts_in: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Axis {
    Horizontal,
    Vertical,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Justify {
    #[default]
    Start,
    Center,
    End,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Align {
    Start,
    Center,
    End,
    /// Children take the stack's whole cross size.
    #[default]
    Stretch,
    /// Children are centred on the first line of the stack's tallest first line: an icon
    /// level with a title whose body wraps below it.
    FirstLine,
}

/// Padding per side, in spacing tokens.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Padding {
    pub top: Option<Space>,
    pub right: Option<Space>,
    pub bottom: Option<Space>,
    pub left: Option<Space>,
}
pub(crate) const ROW_INSET: Space = Space::S3;
/// The glyph a row starts with.
pub(crate) const ROW_GLYPH: f64 = 20.;

impl Padding {
    /// No side set.
    pub fn is_none(&self) -> bool {
        *self == Self::default()
    }
    pub fn all(s: Space) -> Self {
        Self::symmetric(s, s)
    }
    pub fn symmetric(vertical: Space, horizontal: Space) -> Self {
        Self {
            top: Some(vertical),
            right: Some(horizontal),
            bottom: Some(vertical),
            left: Some(horizontal),
        }
    }
}

/// The decks of a tree, and the deck pages each scroll region lies in, outermost first.
#[derive(Default)]
pub(crate) struct Decks {
    pub decks: std::collections::HashMap<Key, Deck>,
    pub scrolls: std::collections::HashMap<Key, Vec<(Key, Key)>>,
}
impl Decks {
    /// The outermost page in `chain` that a deck here holds but hides.
    pub fn hidden(&self, chain: &[(Key, Key)]) -> Option<(Key, Key)> {
        chain
            .iter()
            .find(|(deck, page)| {
                self.decks
                    .get(deck)
                    .is_some_and(|d| d.visible != *page && d.pages.contains(page))
            })
            .cloned()
    }
}
/// What makes a stack a page deck (VIEW.md §20, `Gtk.Stack`): it holds only its visible page,
/// and the kit keeps the retained state of the deck's hidden pages until the app removes them.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Deck {
    /// The page on show: one of `pages`.
    pub visible: Key,
    /// Every page the deck holds, shown or not, in order.
    pub pages: Vec<Key>,
    /// A newly shown page fades in with the kit's motion tokens.
    pub fade: bool,
    /// It also slides in from the side it comes from: from the end for a page later in
    /// `pages`, from the start for an earlier one or after the page it replaces left the deck.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub slide: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Stack {
    /// Set when this stack is a page deck; its one child is the visible page.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub deck: Option<Box<Deck>>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub equal: bool,
    /// Indices of the two flexible gaps flanking a geometrically centred group.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) center_gaps: Option<[usize; 2]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub list_name: Option<String>,
    /// What a reader hears the stack as, with its name: a tool bar, a split pane, a group
    /// (`Node::region`). None: the stack is only layout and says nothing of itself.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub region: Option<Region>,
    /// A horizontal stack whose children go on to a new line when the row is full, this far
    /// below the last (`Gtk.FlowBox`'s lines; `Node::wrap`). Ignored on a column.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wrap: Option<Space>,
    pub axis: Axis,
    pub gap: Option<Space>,
    pub padding: Padding,
    pub justify: Justify,
    pub align: Align,
    pub children: Vec<Node>,
}

/// What a stack is to a reader when it is more than layout (`Stack::region`): the role it is
/// heard as, and its name.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Region {
    pub role: RegionRole,
    pub name: String,
    /// What a reader is told after the name: what the things in it show together.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub description: String,
}
/// The roles a stack can take for a reader.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum RegionRole {
    MenuBar,
    /// A row of commands (`nk::ActionBar`): AT-SPI's tool bar.
    ToolBar,
    /// Two panes and the divider between them (`nk::Paned`): AT-SPI's split pane.
    SplitPane,
    /// Things that belong together, with a name (`nk::FlowBox`): AT-SPI's grouping.
    Grouping,
}
impl RegionRole {
    pub(crate) fn a11y(self) -> nk_a11y::Role {
        match self {
            Self::MenuBar => nk_a11y::Role::MenuBar,
            Self::ToolBar => nk_a11y::Role::ToolBar,
            Self::SplitPane => nk_a11y::Role::SplitPane,
            Self::Grouping => nk_a11y::Role::Grouping,
        }
    }
}

/// A corner, as the glass and the washes draw it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Corner {
    /// Half the shorter side.
    Pill,
    /// A step of the kit's radius scale.
    Token(Radius),
    /// A radius the surface's own measures fix: the CC's 2×2 takes its 1×1's, half a cell.
    Fixed(u32),
}
impl Corner {
    /// The radius for a `w` × `h` box, never more than half its shorter side.
    pub fn of(self, w: f64, h: f64, radii: &Radii) -> f64 {
        let half = w.min(h) / 2.;
        match self {
            Corner::Pill => half,
            Corner::Token(r) => radii.px(r).min(half),
            Corner::Fixed(r) => (r as f64).min(half),
        }
    }
}

/// Which of the kinds of glass a frame is made of (`toolkit/GLASS.md`, "The kinds").
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum GlassKind {
    /// The common glass: it follows the appearance's mode.
    #[default]
    Panel,
    /// The Control Center's tiles and the notifications: one tone in both modes, and what
    /// lies on it is always in the dark appearance's colours (white text).
    ControlCenter,
}
/// A frame around its child (`Gtk.Frame`, `NSBox`, SwiftUI's `GroupBox`): its bounds are its
/// child's (VIEW.md §5). With `glass` it is one piece of Hyalo glass, declared to the compositor;
/// without, the view paints its background and border (`FrameStyle`) under the child.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Frame {
    pub corner: Corner,
    /// Hyalo glass, not a painted background.
    #[serde(default = "yes")]
    pub glass: bool,
    /// Glass over what its own surface draws (`Node::over_content`).
    #[serde(default)]
    pub over: bool,
    /// Which glass it is, with `glass` (`toolkit/GLASS.md`, "The kinds").
    #[serde(default)]
    pub kind: GlassKind,
    /// Its glass and content are formed at this, times a reveal's or a swipe's (§12.7).
    #[serde(default = "one")]
    pub opacity: f64,
    /// A notice a reader is told of as it appears (`Node::notice`). None: a plain panel.
    #[serde(default)]
    pub notice: Option<Notice>,
    pub child: Box<Node>,
}
/// A pane that is a notice (a banner): what a reader is told of it as it appears, and
/// whether it is an alert (an urgent one) or a notification.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Notice {
    pub name: String,
    pub description: String,
    pub alert: bool,
}
/// A group's card around what it holds.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Group {
    pub child: Box<Node>,
}
fn one() -> f64 {
    1.
}

/// Which text token a text is drawn in.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Ink {
    #[default]
    Primary,
    Secondary,
    Dim,
    /// The text of something unavailable (`--nidara-text-disabled`): a row whose control is
    /// disabled (VIEW.md §13.4, point 5).
    Disabled,
    /// A warning (`--nidara-warning`): an inline message that warns.
    Warning,
    /// An error (`--nidara-danger`): an inline message that says what is wrong.
    Danger,
    /// Something good (`--nidara-success`), whatever the accent: a battery charging, a check
    /// that passed.
    Success,
    /// White in either mode: what lies on a disc or a pill filled with a colour of its own.
    OnColor,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Text {
    pub text: String,
    pub style: TypeStyle,
    pub ink: Ink,
    /// None: an interface label, one line, never cut (a label that does not fit is a wording
    /// problem). Some(n): text from outside, wrapped to n lines and ended in an ellipsis; its
    /// whole text stays in the semantics.
    pub lines: Option<usize>,
    /// Lines it is as tall as however few it fills, so cards of one kind share a height.
    #[serde(default)]
    pub reserve: usize,
    /// Texts it is as wide as the widest of, so a value that changes (a slider's) never moves
    /// what lies beside it.
    #[serde(default)]
    pub room: Vec<String>,
    /// Not drawn while the pointer is over this pane or focus is inside it, the inverse of
    /// a control's `revealed_with`; it keeps its room, so what replaces it does not move it.
    #[serde(default)]
    pub hidden_with: Option<Key>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Icon {
    /// A name in the interface or application icon theme.
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub app_fallback: Option<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub picture: bool,
    pub size: f64,
    pub ink: Ink,
    /// Its ink's opacity on top of the ink's own (a slider's flanking glyphs).
    #[serde(default = "opaque")]
    pub alpha: f64,
}
fn opaque() -> f64 {
    1.
}

/// What a control's hover and press show on the glass.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Wash {
    /// The exported hover and press washes.
    #[default]
    Glass,
    /// The destructive hover and press.
    Destructive,
    /// None: its hover state exists (and reveals controls) but lights nothing and spends no
    /// region of the budget (VIEW.md "The NC's behaviour", point 2).
    None,
}

/// Something that can be pressed. It wraps what it shows; hover, press and focus belong to
/// controls only (VIEW.md §4).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Control {
    pub role: Role,
    /// What a reader says for it.
    pub name: String,
    /// What a reader says after its name: what the control holds besides it (a card's age
    /// and body), since the texts inside a control are not separate labels.
    #[serde(default)]
    pub description: String,
    /// What the surface receives in `Activated` (a name, never code).
    pub action: String,
    pub enabled: bool,
    /// Drawn only while the pointer is over this pane, or focus is inside it. Always in the
    /// semantic tree and the Tab order.
    pub revealed_with: Option<Key>,
    /// Swiped across, its card (the nearest pane) follows the pointer; released far enough,
    /// it leaves the surface and the surface receives this action (VIEW.md §7).
    pub swipe: Option<String>,
    /// False: the pointer passes through it to what lies under. Keys and readers still reach
    /// it (a tile's second way in, its detail, under the tile's own control).
    #[serde(default = "yes")]
    pub pointer: bool,
    /// False: Tab and the arrows pass it by, as GTK's `focusable` false; the pointer and readers
    /// still reach it (a tab's close button, which Delete stands in for on the keyboard).
    #[serde(default = "yes")]
    pub keys: bool,
    /// A state it shows whatever the pointer and the focus do (VIEW.md §13.3). Only the
    /// gallery sets it, to show a component's states side by side; a live control has none.
    #[serde(default)]
    pub shown: Option<FixedState>,
    /// What a reader can ask of it by name besides pressing it: each action's fixed name, the
    /// surface's `Activated::action`, and what the reader says for it.
    #[serde(skip)]
    pub reader_actions: Vec<(&'static str, String)>,
    pub part: Option<Box<crate::components::Part>>,
    pub child: Box<Node>,
}

impl Control {
    pub fn selected(&self) -> bool {
        self.part.as_ref().is_some_and(|p| p.component().selected())
    }
    pub fn configure(&mut self, property: crate::components::Configure) {
        match &self.part {
            Some(part) => self.part = Some(Box::new(part.configured(property))),
            None => crate::diagnostics::critical(format!(
                "a control with no part does not take {property:?}: the setting is lost"
            )),
        }
    }
}
/// A segmented choice (VIEW.md §13.10, GTK's linked toggle buttons): one choice of a few, all
/// shown side by side, the chosen one in the accent. Choosing one reports `"{action}:{n}"`.
#[derive(Clone, Debug)]
pub struct SegmentedControl {
    /// What a reader calls the group: its row's title, said with each segment.
    pub name: String,
    pub options: Vec<String>,
    pub chosen: usize,
    pub action: String,
    pub disabled: bool,
}

/// A dropdown (VIEW.md §13.9, GTK's `DropDown`): one choice of several, shown closed as the
/// chosen one, its options in a list that opens over the window.
#[derive(Clone, Debug)]
pub struct Dropdown {
    /// What a reader calls it: its row's title.
    pub name: String,
    pub options: Vec<String>,
    pub chosen: usize,
    /// Reported when another option is chosen; read which with `ViewState::value`.
    pub action: String,
    pub disabled: bool,
}

/// A state a control can be shown in for good (`Control::shown`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum FixedState {
    Hover,
    Press,
    Focus,
}
fn yes() -> bool {
    true
}

/// What a slider holds: its value in a range, and how the value is said. The rules (steps,
/// keys, the pointer) are `ValueRange`'s (`range.rs`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Slider {
    pub min: f64,
    pub max: f64,
    pub step: f64,
    pub value: f64,
    /// Decimals in its value's text, and what follows the number (" K", " %").
    #[serde(default)]
    pub decimals: usize,
    #[serde(default)]
    pub unit: String,
    /// The tile slider (VIEW.md §12.1): the control's whole box, filled from the bottom up to
    /// its value, what it holds drawn dark where the fill has reached it. Else the row slider.
    #[serde(default)]
    pub fill: bool,
    /// Publish intermediate changes in Window while the pointer is held.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub live: bool,
    /// The hue slider of a colour editor (`nk::ColorEditor`): its track every hue, its thumb
    /// the hue it holds. Its range is 0 to 360, in degrees.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub hue: bool,
}
impl Slider {
    pub fn new(min: f64, max: f64, step: f64, value: f64) -> Self {
        Self {
            min,
            max,
            step,
            value,
            decimals: 0,
            unit: String::new(),
            fill: false,
            live: false,
            hue: false,
        }
    }
    /// A hue slider from 0 to 360 degrees, a degree a step, at `degrees`, reporting as it is
    /// dragged.
    pub fn hue(degrees: f64) -> Self {
        Self {
            hue: true,
            live: true,
            unit: "°".into(),
            ..Self::new(0., 360., 1., degrees)
        }
    }
    /// The tile slider: it fills its control from the bottom.
    pub fn fill(mut self) -> Self {
        self.fill = true;
        self
    }
    /// Send intermediate drag values as well as the final value on release.
    pub fn live(mut self) -> Self {
        self.live = true;
        self
    }
    pub fn unit(mut self, unit: impl Into<String>) -> Self {
        self.unit = unit.into();
        self
    }
    pub(crate) fn range(&self) -> crate::range::ValueRange {
        crate::range::ValueRange {
            min: self.min as f32,
            max: self.max as f32,
            step: self.step as f32,
            decimals: self.decimals,
            unit: self.unit.clone(),
        }
    }
    /// Its value clamped and on a step, as it is drawn and said.
    pub fn shown(&self, value: f64) -> f64 {
        f64::from(self.range().snap(value as f32))
    }
    /// Its value as a label beside it says it: its step's decimals and its unit.
    pub fn value_text(&self) -> String {
        self.range().text(self.shown(self.value) as f32)
    }
}

/// The roles a control takes (CATALOG.md).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Role {
    Menu,
    Button,
    /// A button with an on and off state (`marked` is its state).
    Toggle,
    /// A value in a range, set by dragging or by the keys (VIEW.md §12.1).
    Slider,
    /// One line of text being typed (VIEW.md §12.2).
    Field,
    /// A checkbox: on or off on its own (`marked` is its state).
    Check,
    /// One choice of several (`marked`: it is the one chosen). The radios next to each other
    /// in tree order are one group: the arrows move the choice in it, and Tab stops at it once.
    Radio,
    /// A dropdown (VIEW.md §13.9): activated, its window opens its list; a reader hears a
    /// combo box holding its options.
    Dropdown,
    /// One option of a dropdown's open list (`marked`: it is the one chosen).
    Option,
    /// Text that goes to an address (`nk::Link`): a reader hears a link.
    Link,
}

/// The constructors a surface builds its view with.
impl Node {
    pub(crate) fn new(key: impl Into<Key>, kind: Kind) -> Self {
        Node {
            key: key.into(),
            grow: false,
            width: None,
            height: None,
            max_width: None,
            height_floor: None,
            row_floor: false,
            presentation: false,
            list_row: false,
            rule: false,
            glass: false,
            glass_over: false,
            tooltip: None,
            tooltip_points: false,
            place: Place::default(),
            glass_group: None,
            kind,
        }
    }
    /// Where it sits across its slot, over its parent's default (`Gtk.Widget:halign`).
    pub fn across(mut self, align: Align) -> Self {
        self.place.across = Some(align);
        self
    }
    /// Where it sits down its slot, over its parent's default (`Gtk.Widget:valign`).
    pub fn down(mut self, align: Align) -> Self {
        self.place.down = Some(align);
        self
    }
    /// Room kept around it, outside it (`Gtk.Widget`'s margins, SwiftUI's `.padding`).
    pub fn margin(mut self, margin: Padding) -> Self {
        self.place.margin = Margin::Spacing(margin);
        self
    }
    /// Room kept around it in logical pixels, top, right, bottom, left: for a surface's own
    /// measured tokens the spacing scale has no step for (a lock screen's clock from the top,
    /// a panel's inset). Never a strut: a `DrawingArea` is a slot something is painted in.
    pub fn margin_resolved(mut self, top: f64, right: f64, bottom: f64, left: f64) -> Self {
        self.place.margin = Margin::Resolved([top, right, bottom, left]);
        self
    }
    /// Room kept around it in logical pixels, for already resolved component tokens.
    pub(crate) fn margin_px(mut self, vertical: f64, horizontal: f64) -> Self {
        self.place.margin = Margin::Resolved([vertical, horizontal, vertical, horizontal]);
        self
    }
    /// What a tooltip says of it (`Gtk.Widget:tooltip-text`, SwiftUI's `.help`): shown beside
    /// it after the pointer rests on it, and its description for a reader (VIEW.md §27). An
    /// empty text is none.
    pub fn tooltip(mut self, text: impl Into<String>) -> Self {
        let text = text.into();
        self.tooltip = (!text.is_empty()).then_some(text);
        self.tooltip_points = false;
        self
    }
    /// A tooltip with a pointer toward it, on a glass bubble: where it must be plain which
    /// thing it names among many alike (a row of icons, as the dock's). The same behaviour
    /// as `tooltip`; only how it looks differs (VIEW.md §27).
    pub fn pointing_tooltip(self, text: impl Into<String>) -> Self {
        let mut n = self.tooltip(text);
        n.tooltip_points = n.tooltip.is_some();
        n
    }
    /// Made of glass: any component, as it is, on Hyalo's glass in its own shape — a button,
    /// a field, a row. The glass replaces what it paints for itself at rest (its fill and its
    /// border), its hover and press become Hyalo's states on that glass, and its focus ring
    /// goes round the same shape, because there is only one. Without it the component is
    /// drawn for content, as it was. On a `Frame` (a card that holds things) it makes the frame
    /// itself the glass, in place of its painted background and border (VIEW.md "Glass is a
    /// property").
    pub fn glass(mut self) -> Self {
        match &mut self.kind {
            Kind::Frame(f) => f.glass = true,
            _ => self.glass = true,
        }
        self
    }
    /// One more thing a reader can do with this control, by a fixed `name` and said as
    /// `label` (`Control::reader_actions`).
    pub(crate) fn reader_action(mut self, name: &'static str, label: impl Into<String>) -> Self {
        if let Kind::Control(c) = &mut self.kind {
            c.reader_actions.push((name, label.into()));
        }
        self
    }
    pub fn presentational(mut self) -> Self {
        self.presentation = true;
        self
    }
    pub(crate) fn row(key: impl Into<Key>, children: Vec<Node>) -> Self {
        Self::stack(key, Axis::Horizontal, children)
    }
    pub(crate) fn column(key: impl Into<Key>, children: Vec<Node>) -> Self {
        Self::stack(key, Axis::Vertical, children)
    }
    /// A page deck showing `page`, the node of its page `visible` among `pages` (§20).
    pub(crate) fn deck(key: impl Into<Key>, visible: Key, pages: Vec<Key>, page: Node) -> Self {
        let mut deck = Self::stack(key, Axis::Vertical, vec![page]);
        if let Kind::Stack(stack) = &mut deck.kind {
            stack.deck = Some(Box::new(Deck {
                visible,
                pages,
                fade: true,
                slide: false,
            }));
        }
        deck
    }
    pub(crate) fn equal_row(key: impl Into<Key>, children: Vec<Node>) -> Self {
        let mut row = Self::row(key, children);
        if let Kind::Stack(stack) = &mut row.kind {
            stack.equal = true;
        }
        row
    }
    fn stack(key: impl Into<Key>, axis: Axis, children: Vec<Node>) -> Self {
        Self::new(
            key,
            Kind::Stack(Stack {
                deck: None,
                equal: false,
                center_gaps: None,
                list_name: None,
                region: None,
                wrap: None,
                axis,
                gap: None,
                padding: Padding::default(),
                justify: Justify::Start,
                align: Align::Stretch,
                children,
            }),
        )
    }
    /// A frame painted by the view, not glass, until `glass()` (`nk::Frame`).
    pub(crate) fn frame(key: impl Into<Key>, corner: Corner, child: Node) -> Self {
        Self::pane(key, corner, child).framed()
    }
    fn framed(mut self) -> Self {
        if let Kind::Frame(f) = &mut self.kind {
            f.glass = false;
        }
        self
    }
    /// A frame of glass: one piece of Hyalo glass around `child`.
    pub(crate) fn pane(key: impl Into<Key>, corner: Corner, child: Node) -> Self {
        Self::new(
            key,
            Kind::Frame(Frame {
                corner,
                glass: true,
                over: false,
                kind: GlassKind::Panel,
                opacity: 1.,
                notice: None,
                child: Box::new(child),
            }),
        )
    }
    /// A pane that lies over what its own surface draws (a map's buttons): its host puts it on
    /// a layer of its own, so its glass shows that content and not what is behind the window.
    pub(crate) fn over_content(mut self) -> Self {
        match &mut self.kind {
            Kind::Frame(p) => p.over = true,
            _ => self.glass_over = true,
        }
        self
    }
    /// Which glass a frame is made of; it is glass from then on.
    pub(crate) fn glass_kind(mut self, kind: GlassKind) -> Self {
        if let Kind::Frame(p) = &mut self.kind {
            p.glass = true;
            p.kind = kind;
        }
        self
    }
    /// A group: a card on the window's background, not glass (see `Kind::Group`).
    pub(crate) fn group(key: impl Into<Key>, child: Node) -> Self {
        Self::new(
            key,
            Kind::Group(Group {
                child: Box::new(child),
            }),
        )
    }
    pub(crate) fn text(
        key: impl Into<Key>,
        text: impl Into<String>,
        style: impl Into<TypeStyle>,
    ) -> Self {
        Self::new(
            key,
            Kind::Text(Text {
                text: text.into(),
                style: style.into(),
                ink: Ink::Primary,
                lines: None,
                reserve: 0,
                room: vec![],
                hidden_with: None,
            }),
        )
    }
    pub(crate) fn icon(key: impl Into<Key>, name: impl Into<String>, size: f64) -> Self {
        Self::new(
            key,
            Kind::Icon(Icon {
                name: name.into(),
                app_fallback: None,
                picture: false,
                size,
                ink: Ink::Primary,
                alpha: 1.,
            }),
        )
    }
    pub(crate) fn reveal(key: impl Into<Key>, open: bool, child: Node) -> Self {
        Self::new(
            key,
            Kind::Reveal(Reveal {
                open,
                child: Box::new(child),
            }),
        )
    }
    /// `base` with no layers yet; `layer` adds them, the last drawn on top.
    pub(crate) fn overlay(key: impl Into<Key>, base: Node) -> Self {
        Self::new(
            key,
            Kind::Overlay(Overlay {
                base: Box::new(base),
                layers: vec![],
            }),
        )
    }
    /// A grid of `columns` cells of `unit`, `gap` apart, holding `cells` (VIEW.md §12.4).
    pub(crate) fn grid(
        key: impl Into<Key>,
        columns: usize,
        unit: f64,
        gap: f64,
        cells: Vec<Cell>,
    ) -> Self {
        Self::new(
            key,
            Kind::Grid(Grid {
                columns,
                unit,
                gap,
                cells,
            }),
        )
    }
    /// Something floats over a scroll region's top `px` (`Scroll::floating_top`).
    pub(crate) fn floating_top(mut self, px: f64) -> Self {
        if let Kind::Scroll(s) = &mut self.kind {
            s.floating = px.max(0.);
        }
        self
    }
    pub(crate) fn scroll(key: impl Into<Key>, child: Node) -> Self {
        Self::new(
            key,
            Kind::Scroll(Scroll {
                child: Box::new(child),
                floating: 0.,
                fill: false,
                follows_choice: false,
                soft_top: false,
                starts_in: 0.,
            }),
        )
    }
    /// What it holds keeps this much clear at its start (`Scroll::starts_in`).
    pub(crate) fn starts_in(mut self, px: f64) -> Self {
        if let Kind::Scroll(s) = &mut self.kind {
            s.starts_in = px;
        }
        self
    }
    /// Its lines fade as they leave by the top (`Scroll::soft_top`).
    pub(crate) fn soft_top(mut self) -> Self {
        if let Kind::Scroll(s) = &mut self.kind {
            s.soft_top = true;
        }
        self
    }
    /// A scroll region that brings its chosen entry into view when the choice changes
    /// (`Scroll::follows_choice`).
    pub(crate) fn follows_choice(mut self) -> Self {
        if let Kind::Scroll(s) = &mut self.kind {
            s.follows_choice = true;
        }
        self
    }
    /// Room the surface paints in itself, `size` square: a picture, a mark, a gauge
    /// (VIEW.md §12.3). Placed, clipped and faded as any node; never a control.
    pub(crate) fn slot(key: impl Into<Key>, size: f64) -> Self {
        Self::icon(key, "", size)
    }
    /// A shortcut hint (`nk::ShortcutHint`): the keys of `accelerator`, in GTK's syntax, each
    /// on a keycap; drawn, never a control (VIEW.md §29).
    pub(crate) fn shortcut_hint(
        key: impl Into<Key>,
        accelerator: &str,
        style: impl Into<TypeStyle>,
    ) -> Self {
        Self::drawing(
            key,
            crate::Part::ShortcutHint(crate::components::ShortcutHint::new(
                accelerator,
                style.into(),
            )),
        )
    }
    /// A spinner (`nk::Spinner`), `size` across: drawn, never a control (VIEW.md §22).
    pub(crate) fn spinner(key: impl Into<Key>, size: f64) -> Self {
        Self::drawing(
            key,
            crate::Part::Spinner(crate::components::Spinner { size }),
        )
    }
    /// An on/off switch (VIEW.md §12.6), at the tokens' size. It is drawn only: put it in a
    /// control with `Role::Toggle` and `marked(on)`, which is what is pressed and said.
    /// A switch as drawn, for a control that holds one (`switch_control`, or a row an app
    /// makes activatable as a whole).
    pub(crate) fn switch(key: impl Into<Key>, on: bool) -> Self {
        Self::drawing(key, crate::Part::Switch(crate::components::Switch { on }))
    }
    /// A switch (VIEW.md §12.6): only the switch responds, never the row it sits in. `name`
    /// is what its row says, so a reader calls the switch by it; `action` is reported on each
    /// flip. Off glass its hover and press are the view's, on its own pill.
    pub(crate) fn switch_control(
        key: impl Into<Key>,
        name: impl Into<String>,
        action: impl Into<String>,
        on: bool,
    ) -> Self {
        let key = key.into();
        let drawn = Self::switch(format!("{}/track", key.0), on);
        Self::control(key, name, action, drawn)
            .corner(Corner::Pill)
            .role(Role::Toggle)
            .marked(on)
            // A flip reports the state it switches TO, as a disclosure does (#1148).
            .value(crate::Value::Bool(!on))
    }
    /// A list row (VIEW.md §13.6): its title and second line, what it ends with, at least
    /// the kit's row height, its padding the kit's. Not activatable, it is no control: the
    /// control it ends with responds, and its text says the state (disabled). Activatable
    /// (`action`), the row is one control named by its title and described by its second
    /// line, with the view's hover and press off glass; set its role and `marked` as for any
    /// control (a row that flips a switch it shows is `Role::Toggle`, `marked(on)`).
    /// A rule between two things in a row or a column: the kit's separator along its longer
    /// side, centred across the shorter one (#1156).
    pub(crate) fn rule(key: impl Into<Key>) -> Self {
        let mut n = Self::spacer(key);
        n.rule = true;
        n
    }
    pub(crate) fn list_row(key: impl Into<Key>, row: ListRow) -> Self {
        let key = key.into();
        let ink = |normal| if row.disabled { Ink::Disabled } else { normal };
        let mut text = vec![
            // Its text wraps to the row's width and never widens it (`Adw.ActionRow`'s
            // title-lines and subtitle-lines, 0: no limit).
            Self::text(
                format!("{}/title", key.0),
                row.title.clone(),
                row.title_style,
            )
            .ink(ink(Ink::Primary))
            .lines(usize::MAX),
        ];
        if let Some(sub) = &row.subtitle {
            text.push(
                Self::text(
                    format!("{}/subtitle", key.0),
                    sub.clone(),
                    row.subtitle_style,
                )
                .ink(ink(Ink::Dim))
                .lines(usize::MAX),
            );
        }
        let mut line: Vec<_> = row.leading.into_iter().collect();
        line.push(Self::column(format!("{}/text", key.0), text).grow());
        if let Some(t) = row.trailing {
            debug_assert!(
                row.action.is_none() || !t.holds_control(),
                "an activatable row is the control: what it ends with is drawn only"
            );
            line.push(t);
        }
        if row.chevron {
            line.push(
                Self::icon(format!("{}/chevron", key.0), "nd-pan-end", 16.).ink(ink(Ink::Dim)),
            );
        }
        let line_key = match row.action {
            Some(_) => Key(format!("{}/line", key.0)),
            None => key.clone(),
        };
        let line = Self::row(line_key, line)
            .gap(Space::S3)
            .align(Align::Center)
            .padding(Padding::all(ROW_INSET))
            .row_floor();
        let mut row_node = match row.action {
            Some(action) => {
                let mut n = Self::control(key, row.title, action, line)
                    .corner(Corner::Token(Radius::Sm))
                    .enabled(!row.disabled);
                if let Some(sub) = row.subtitle {
                    n = n.description(sub);
                }
                n
            }
            None => line,
        };
        row_node.list_row = true;
        row_node
    }
    /// A slider and its value, for a list row to end with (VIEW.md §13.7): the slider at the
    /// kit's width, its glyphs either side of it when it has them, and its value after it in
    /// room for its widest text, so the slider never moves as the value changes. Measures are
    /// `style`'s, the exported `range.slider`.
    pub(crate) fn slider_end(key: impl Into<Key>, end: SliderEnd) -> Self {
        let owner = key.into();
        Self::drawing(
            format!("{}/end", owner.0),
            crate::Part::SliderRow(crate::components::SliderRow { owner, end }),
        )
    }
    /// Each node directly inside this one, in tree order.
    pub(crate) fn each_child<'a>(&'a self, f: &mut dyn FnMut(&'a Node)) {
        match &self.kind {
            Kind::Stack(s) => s.children.iter().for_each(&mut *f),
            Kind::Frame(p) => f(&p.child),
            Kind::Group(g) => f(&g.child),
            Kind::Reveal(r) => f(&r.child),
            Kind::Scroll(sc) => f(&sc.child),
            Kind::Control(c) => f(&c.child),
            Kind::Drawing(d) => f(&d.child),
            Kind::Overlay(o) => {
                f(&o.base);
                o.layers.iter().for_each(|l| f(&l.child));
            }
            Kind::Constraints(g) => g.items.iter().for_each(|c| f(&c.child)),
            Kind::Grid(g) => g.cells.iter().for_each(|c| f(&c.child)),
            Kind::Text(_) | Kind::Icon(_) | Kind::Spacer | Kind::Placeholder(_) => {}
        }
    }
    /// What the groups in this tree declare before layout, in tree order.
    pub(crate) fn preview_groups(
        &self,
        tokens: &crate::Tokens,
    ) -> Vec<crate::components::PreviewGroup<'_>> {
        fn walk<'a>(
            n: &'a Node,
            tokens: &crate::Tokens,
            out: &mut Vec<crate::components::PreviewGroup<'a>>,
        ) {
            if let Some(group) =
                crate::components::part(n).and_then(|part| part.component().previews(tokens))
            {
                out.push(group);
            }
            n.each_child(&mut |c| walk(c, tokens, out));
        }
        let mut out = Vec::new();
        walk(self, tokens, &mut out);
        out
    }

    /// Every page deck in this tree, and the deck pages each scroll region lies in.
    pub(crate) fn decks(&self) -> Decks {
        fn walk(n: &Node, chain: &mut Vec<(Key, Key)>, out: &mut Decks) {
            if matches!(n.kind, Kind::Scroll(_)) {
                out.scrolls.insert(n.key.clone(), chain.clone());
            }
            let deck = match &n.kind {
                Kind::Stack(Stack { deck: Some(d), .. }) => {
                    out.decks.insert(n.key.clone(), (**d).clone());
                    chain.push((n.key.clone(), d.visible.clone()));
                    true
                }
                _ => false,
            };
            n.each_child(&mut |c| walk(c, chain, out));
            if deck {
                chain.pop();
            }
        }
        let mut out = Decks::default();
        walk(self, &mut vec![], &mut out);
        out
    }
    /// Gives each child without a key its place as one (`form/#2`). A child that holds no state
    /// needs no other: a control, a scroll or a reveal takes a key of its own.
    pub(crate) fn name_children(&mut self) {
        let parent = &self.key;
        let name = |i: usize, child: &mut Node| {
            if child.key.0.is_empty() {
                child.key = Key(format!("{}/#{i}", parent.0));
            }
        };
        match &mut self.kind {
            Kind::Control(c) => name(0, &mut c.child),
            Kind::Drawing(d) => name(0, &mut d.child),
            Kind::Frame(p) => name(0, &mut p.child),
            Kind::Group(g) => name(0, &mut g.child),
            Kind::Reveal(r) => name(0, &mut r.child),
            Kind::Scroll(s) => name(0, &mut s.child),
            Kind::Stack(s) => {
                for (i, c) in s.children.iter_mut().enumerate() {
                    name(i, c);
                }
            }
            Kind::Overlay(o) => {
                name(0, &mut o.base);
                for (i, l) in o.layers.iter_mut().enumerate() {
                    name(i + 1, &mut l.child);
                }
            }
            Kind::Constraints(g) => {
                for (i, c) in g.items.iter_mut().enumerate() {
                    name(i, &mut c.child);
                }
            }
            Kind::Grid(g) => {
                for (i, c) in g.cells.iter_mut().enumerate() {
                    name(i, &mut c.child);
                }
            }
            Kind::Text(_) | Kind::Icon(_) | Kind::Spacer | Kind::Placeholder(_) => {}
        }
    }
    /// Whether a control lies in this node.
    pub fn holds_control(&self) -> bool {
        match &self.kind {
            Kind::Control(_) => true,
            Kind::Drawing(d) => d.part.component().contains_controls(),
            Kind::Stack(s) => s.children.iter().any(Self::holds_control),
            Kind::Frame(p) => p.child.holds_control(),
            Kind::Group(g) => g.child.holds_control(),
            Kind::Reveal(r) => r.child.holds_control(),
            Kind::Scroll(sc) => sc.child.holds_control(),
            Kind::Overlay(o) => {
                o.base.holds_control() || o.layers.iter().any(|l| l.child.holds_control())
            }
            Kind::Constraints(g) => g.items.iter().any(|c| c.child.holds_control()),
            Kind::Grid(g) => g.cells.iter().any(|c| c.child.holds_control()),
            _ => false,
        }
    }
    /// A checkbox's mark as drawn, for a control that holds one (`check_control`).
    pub(crate) fn check(key: impl Into<Key>, on: bool) -> Self {
        Self::drawing(
            key,
            crate::Part::Check(crate::components::Check { on, radio: false }),
        )
    }
    /// A radio's mark as drawn, for a control that holds one (`radio_control`).
    pub(crate) fn radio(key: impl Into<Key>, chosen: bool) -> Self {
        Self::drawing(
            key,
            crate::Part::Check(crate::components::Check {
                on: chosen,
                radio: true,
            }),
        )
    }
    /// A checkbox (VIEW.md §13.5): as the switch, only the box responds, never the row it
    /// sits in; `name` is what its row says, `action` is reported on each flip. It is off
    /// glass, and the view paints its states.
    pub(crate) fn check_control(
        key: impl Into<Key>,
        name: impl Into<String>,
        action: impl Into<String>,
        on: bool,
    ) -> Self {
        let key = key.into();
        let drawn = Self::check(format!("{}/mark", key.0), on);
        Self::mark_control(key, name, action, drawn, Role::Check, on)
    }
    /// A radio (VIEW.md §13.5): one choice of several; put the group's radios next to each
    /// other. `action` is reported when it is chosen, by a click or by the arrows.
    pub(crate) fn radio_control(
        key: impl Into<Key>,
        name: impl Into<String>,
        action: impl Into<String>,
        chosen: bool,
    ) -> Self {
        let key = key.into();
        let drawn = Self::radio(format!("{}/mark", key.0), chosen);
        Self::mark_control(key, name, action, drawn, Role::Radio, chosen)
    }
    fn mark_control(
        key: Key,
        name: impl Into<String>,
        action: impl Into<String>,
        drawn: Node,
        role: Role,
        on: bool,
    ) -> Self {
        let corner = if role == Role::Radio {
            Corner::Pill
        } else {
            Corner::Token(Radius::Xs)
        };
        Self::control(key, name, action, drawn)
            .corner(corner)
            .role(role)
            .marked(on)
            .wash(Wash::None)
    }
    /// Stands in for a row the surface leaves unbuilt, outside a scroll region's window:
    /// `height` is what `ViewState::rect` gave for the row when it was built.
    pub(crate) fn placeholder(key: impl Into<Key>, height: f64) -> Self {
        Self::new(key, Kind::Placeholder(height))
    }
    pub(crate) fn spacer(key: impl Into<Key>) -> Self {
        Self::new(key, Kind::Spacer)
    }
    pub(crate) fn control(
        key: impl Into<Key>,
        name: impl Into<String>,
        action: impl Into<String>,
        child: Node,
    ) -> Self {
        Self::new(
            key,
            Kind::Control(Control {
                role: Role::Button,
                name: name.into(),
                description: String::new(),
                action: action.into(),
                enabled: true,
                revealed_with: None,
                swipe: None,
                pointer: true,
                keys: true,
                shown: None,
                reader_actions: vec![],
                part: Some(Box::new(crate::Part::Surface(
                    crate::components::Surface::default(),
                ))),
                child: Box::new(child),
            }),
        )
    }
    /// A component without its own input or semantic node.
    pub(crate) fn drawing(key: impl Into<Key>, part: crate::Part) -> Self {
        let key = key.into();
        let child = Box::new(Self::spacer(format!("{}/body", key.0)));
        Self::new(
            key,
            Kind::Drawing(crate::Drawing {
                part: Box::new(part),
                child,
            }),
        )
    }
    /// A button in a page's content (`Part::Button`): `label` centred in `style`, in the
    /// button's padding and corner. Not glass: for one over content, put a control in a pane.
    pub(crate) fn button(
        key: impl Into<Key>,
        label: impl Into<String>,
        action: impl Into<String>,
        style: impl Into<TypeStyle>,
    ) -> Self {
        let key = key.into();
        let label = label.into();
        let mut n = Self::control(
            key.clone(),
            label.clone(),
            action,
            Self::spacer(format!("{}/label", key.0)),
        )
        .corner(Corner::Token(Radius::Sm));
        if let Kind::Control(c) = &mut n.kind {
            c.part = Some(Box::new(crate::Part::Button(crate::components::Button {
                appearance: crate::components::ButtonAppearance::Normal,
                label,
                style: Some(style.into()),
                selected: false,
                small: false,
                corner: Corner::Token(Radius::Sm),
                value: None,
            })));
        }
        n
    }
    /// A dropdown (VIEW.md §13.9): the chosen option and the arrow, in the trigger's padding,
    /// sized to the selected label unless the caller reserves the widest option. Its
    /// measures, tones and fonts are `style`'s (the exported `dropdown`), the font a step of
    /// `types`. Activated, the window it is in opens its list (`Window`).
    pub(crate) fn dropdown(key: impl Into<Key>, d: Dropdown) -> Self {
        let key = key.into();
        let mut n = Self::control(
            key.clone(),
            d.name,
            d.action,
            Self::spacer(format!("{}/body", key.0)),
        )
        .role(Role::Dropdown)
        .enabled(!d.disabled);
        if let Kind::Control(c) = &mut n.kind {
            c.part = Some(Box::new(crate::Part::Dropdown(
                crate::components::Dropdown {
                    reserve_widest: false,
                    icons: Vec::new(),
                    floating: false,
                    chosen: d.chosen.min(d.options.len().saturating_sub(1)),
                    options: d.options,
                },
            )));
        }
        n
    }
    /// A segmented choice (VIEW.md §13.10): a row of segments, each a radio of one group, so
    /// that the arrows move the choice and Tab stops at it once. Segment `n` is keyed
    /// `"{key}/{n}"` and reports `"{action}:{n}"` when it is chosen; its measures, tones and
    /// font arrive with the layout look (the exported `choices.segmented` and type scale).
    pub(crate) fn segmented(key: impl Into<Key>, s: SegmentedControl) -> Self {
        Self::drawing(
            key,
            crate::Part::SegmentedControl(crate::components::SegmentedRow {
                name: s.name,
                options: s.options,
                chosen: s.chosen,
                action: s.action,
                disabled: s.disabled,
                shown: Vec::new(),
            }),
        )
    }
    /// A row of a dropdown's open list: `label` and room for the tick after it, in the row's
    /// padding (`style`, the exported `dropdown.menu`). `chosen` ticks it.
    /// A button with a glyph that opens a list of commands (`Gtk.MenuButton`): row `n`
    /// chosen reports `action` with `Value::Index(n)`, every time.
    pub(crate) fn menu_button(
        key: impl Into<Key>,
        name: impl Into<String>,
        action: impl Into<String>,
        b: crate::components::MenuButton,
    ) -> Self {
        let key = key.into();
        let mut n = Self::control(
            key.clone(),
            name,
            action,
            Self::spacer(format!("{}/body", key.0)),
        )
        .role(Role::Button);
        if let Kind::Control(c) = &mut n.kind {
            c.part = Some(Box::new(crate::Part::MenuButton(b)));
        }
        n
    }
    pub(crate) fn menu_row(
        key: impl Into<Key>,
        label: impl Into<String>,
        action: impl Into<String>,
        chosen: bool,
    ) -> Self {
        Self::marked_row(
            key,
            label,
            action,
            crate::components::RowMark::Option,
            chosen,
        )
    }
    /// A row of a menu of commands (`nk::PopupMenu`): a command, or one that is on or off,
    /// or one choice of several; `on` is whether it is.
    pub(crate) fn marked_row(
        key: impl Into<Key>,
        label: impl Into<String>,
        action: impl Into<String>,
        mark: crate::components::RowMark,
        on: bool,
    ) -> Self {
        let key = key.into();
        let label = label.into();
        let role = if mark == crate::components::RowMark::Option {
            Role::Option
        } else {
            Role::Button
        };
        let mut n = Self::control(
            key.clone(),
            label.clone(),
            action,
            Self::spacer(format!("{}/body", key.0)),
        )
        .role(role);
        if let Kind::Control(c) = &mut n.kind {
            c.part = Some(Box::new(crate::Part::MenuRow(crate::components::MenuRow {
                label,
                selected: on,
                mark,
                icon: None,
            })));
        }
        n
    }
    /// A menu row's glyph, before its label.
    pub(crate) fn row_icon(mut self, icon: impl Into<String>) -> Self {
        if let Kind::Control(c) = &mut self.kind
            && let Some(crate::Part::MenuRow(row)) = c.part.as_deref_mut()
        {
            row.icon = Some(icon.into());
        }
        self
    }
    /// A slider (VIEW.md §12.1): as tall as its thumb and as wide as it is given (a column
    /// stretches it; in a row, `.grow()` it). `action` is reported on every change, its value
    /// read with `ViewState::value`.
    pub(crate) fn slider(
        key: impl Into<Key>,
        name: impl Into<String>,
        action: impl Into<String>,
        slider: Slider,
    ) -> Self {
        let key = key.into();
        let track = Key(format!("{}/track", key.0));
        let mut n = Self::control(key, name, action, Self::spacer(track));
        if let Kind::Control(c) = &mut n.kind {
            c.role = Role::Slider;
            c.part = Some(Box::new(crate::Part::Slider(
                crate::components::SliderControl {
                    range: slider,
                    surface: crate::components::Surface::default(),
                    content: None,
                },
            )));
        }
        n
    }

    /// A colour editor's saturation and brightness area (`nk::ColorEditor`): a control a
    /// reader hears as a slider whose value says both.
    pub(crate) fn color_plane(
        key: impl Into<Key>,
        name: impl Into<String>,
        action: impl Into<String>,
        plane: crate::components::ColorPlane,
    ) -> Self {
        let key = key.into();
        let body = Key(format!("{}/area", key.0));
        let mut n = Self::control(key, name, action, Self::spacer(body));
        if let Kind::Control(c) = &mut n.kind {
            c.role = Role::Slider;
            c.part = Some(Box::new(crate::Part::ColorPlane(plane)));
        }
        n
    }

    /// An application payload for a plain/surface control; intrinsic component values
    /// (a range or selection) remain owned by that component.
    pub(crate) fn value(mut self, value: crate::Value) -> Self {
        if let Kind::Control(c) = &mut self.kind {
            c.configure(crate::components::Configure::Value(value));
        }
        self
    }
    /// Gallery fixture: show a child of a composed choice row in a stable state.
    pub(crate) fn button_appearance(
        mut self,
        appearance: crate::components::ButtonAppearance,
    ) -> Self {
        if let Kind::Control(c) = &mut self.kind {
            c.configure(crate::components::Configure::ButtonAppearance(appearance));
        }
        self
    }
    pub(crate) fn sample_state(mut self, index: usize, shown: FixedState) -> Self {
        if let Kind::Drawing(d) = &mut self.kind {
            *d.part = d
                .part
                .configured(crate::components::Configure::Sample(index, shown));
        }
        self
    }
    // Modifiers. Each applies to the kind it names and is a no-op on any other.
    pub(crate) fn gap(mut self, s: Space) -> Self {
        if let Kind::Stack(st) = &mut self.kind {
            st.gap = Some(s);
        }
        self
    }
    /// A reader hears this stack as `role`, named `name` (`Stack::region`).
    pub(crate) fn region(mut self, role: RegionRole, name: impl Into<String>) -> Self {
        if let Kind::Stack(st) = &mut self.kind {
            st.region = Some(Region {
                role,
                name: name.into(),
                description: String::new(),
            });
        }
        self
    }
    /// What a reader is told after a region's name.
    pub(crate) fn region_description(mut self, text: impl Into<String>) -> Self {
        if let Kind::Stack(st) = &mut self.kind
            && let Some(region) = &mut st.region
        {
            region.description = text.into();
        }
        self
    }
    /// A row whose children go on to a new line when it is full, `line_gap` below the last.
    pub(crate) fn wrap(mut self, line_gap: Space) -> Self {
        if let Kind::Stack(st) = &mut self.kind {
            st.wrap = Some(line_gap);
        }
        self
    }
    pub(crate) fn padding(mut self, p: Padding) -> Self {
        if let Kind::Stack(st) = &mut self.kind {
            st.padding = p;
        }
        self
    }
    pub(crate) fn justify(mut self, j: Justify) -> Self {
        if let Kind::Stack(st) = &mut self.kind {
            st.justify = j;
        }
        self
    }
    pub(crate) fn align(mut self, a: Align) -> Self {
        if let Kind::Stack(st) = &mut self.kind {
            st.align = a;
        }
        self
    }
    pub(crate) fn layer(mut self, across: Align, down: Align, inset: Padding, child: Node) -> Self {
        if let Kind::Overlay(o) = &mut self.kind {
            o.layers.push(OverlayChild {
                across,
                down,
                inset,
                at: None,
                frame: None,
                child,
            });
        }
        self
    }
    /// A layer at its natural size, its top-left `(x, y)` from the base's (§9).
    pub(crate) fn layer_at(mut self, x: f64, y: f64, child: Node) -> Self {
        if let Kind::Overlay(o) = &mut self.kind {
            o.layers.push(OverlayChild {
                across: Align::Start,
                down: Align::Start,
                inset: Padding::default(),
                at: Some((x, y)),
                frame: None,
                child,
            });
        }
        self
    }
    /// A layer placed exactly at `frame`, off the device-pixel grid (`OverlayChild::frame`).
    pub(crate) fn layer_in(mut self, frame: crate::Rect, child: Node) -> Self {
        if let Kind::Overlay(o) = &mut self.kind {
            o.layers.push(OverlayChild {
                across: Align::Start,
                down: Align::Start,
                inset: Padding::default(),
                at: None,
                frame: Some(frame),
                child,
            });
        }
        self
    }
    /// A pane a reader is told of as it appears, named `name` and described by `description`:
    /// a notification, or an alert when `alert` (an urgent one). Its controls stay inside it.
    pub(crate) fn notice(
        mut self,
        name: impl Into<String>,
        description: impl Into<String>,
        alert: bool,
    ) -> Self {
        if let Kind::Frame(p) = &mut self.kind {
            p.notice = Some(Notice {
                name: name.into(),
                description: description.into(),
                alert,
            });
        }
        self
    }
    /// A pane's glass and content formed at `o` (§12.7).
    pub(crate) fn opacity(mut self, o: f64) -> Self {
        if let Kind::Frame(p) = &mut self.kind {
            p.opacity = o.clamp(0., 1.);
        }
        self
    }
    /// Laid out at this width, from a token, whatever its content measures.
    pub fn width(mut self, px: f64) -> Self {
        self.width = Some(px);
        self
    }
    /// At most this wide, from a token, however much room its parent gives it.
    pub fn max_width(mut self, px: f64) -> Self {
        self.max_width = Some(px);
        self
    }
    /// Laid out at this height, from a token, whatever its content measures.
    pub fn height(mut self, px: f64) -> Self {
        self.height = Some(px);
        self.height_floor = None;
        self
    }

    /// Request a preferred height that may shrink to the given minimum.
    pub fn shrinkable_height(mut self, preferred: f64, minimum: f64) -> Self {
        self.height = Some(preferred);
        self.height_floor = Some(minimum);
        self
    }
    /// At least the kit's row height (`ROW_HEIGHT.single`), its content centred in it when its
    /// stack aligns to the centre; taller when the content is.
    pub fn row_floor(mut self) -> Self {
        self.row_floor = true;
        self
    }
    pub fn grow(mut self) -> Self {
        self.grow = true;
        self
    }
    pub(crate) fn lines(mut self, n: usize) -> Self {
        if let Kind::Text(t) = &mut self.kind {
            t.lines = Some(n.max(1));
        }
        self
    }
    /// A text at least `n` lines tall.
    /// A text as wide as the widest of `texts` (and its own), so it does not move what lies
    /// beside it as it changes.
    pub(crate) fn room(mut self, texts: Vec<String>) -> Self {
        if let Kind::Text(t) = &mut self.kind {
            t.room = texts;
        }
        self
    }
    /// An icon's ink at `alpha` of its own opacity.
    pub(crate) fn alpha(mut self, alpha: f64) -> Self {
        if let Kind::Icon(i) = &mut self.kind {
            i.alpha = alpha.clamp(0., 1.);
        }
        self
    }
    pub(crate) fn reserve(mut self, n: usize) -> Self {
        if let Kind::Text(t) = &mut self.kind {
            t.reserve = n;
        }
        self
    }
    /// A text hidden while `pane` is hovered or holds the focus.
    pub(crate) fn hidden_with(mut self, pane: impl Into<Key>) -> Self {
        if let Kind::Text(t) = &mut self.kind {
            t.hidden_with = Some(pane.into());
        }
        self
    }
    pub(crate) fn ink(mut self, ink: Ink) -> Self {
        match &mut self.kind {
            Kind::Text(t) => t.ink = ink,
            Kind::Icon(i) => i.ink = ink,
            _ => {}
        }
        self
    }
    pub(crate) fn wash(mut self, w: Wash) -> Self {
        if let Kind::Control(c) = &mut self.kind {
            c.configure(crate::components::Configure::Wash(w));
        }
        self
    }
    /// A control that is a group's whole child: a card the person chooses (`nk::Group`).
    pub(crate) fn card(mut self) -> Self {
        if let Kind::Control(c) = &mut self.kind {
            c.configure(crate::components::Configure::Card);
        }
        self
    }
    pub(crate) fn corner(mut self, corner: Corner) -> Self {
        match &mut self.kind {
            Kind::Control(c) => c.configure(crate::components::Configure::Corner(corner)),
            Kind::Frame(p) => p.corner = corner,
            _ => {}
        }
        self
    }
    pub(crate) fn role(mut self, r: Role) -> Self {
        if let Kind::Control(c) = &mut self.kind {
            c.role = r;
        }
        self
    }
    pub(crate) fn enabled(mut self, on: bool) -> Self {
        match &mut self.kind {
            Kind::Control(c) => c.enabled = on,
            // A password field with buttons inside is a drawing round its controls.
            Kind::Drawing(d) => {
                if let crate::Part::PasswordSubmit(p) = d.part.as_mut() {
                    p.disabled = !on;
                }
            }
            _ => {}
        }
        self
    }
    pub(crate) fn marked(mut self, on: bool) -> Self {
        if let Kind::Control(c) = &mut self.kind {
            c.configure(crate::components::Configure::Marked(on));
        }
        self
    }
    /// What the control holds shows its state: it draws none of its own.
    pub(crate) fn mark_inside(mut self) -> Self {
        if let Kind::Control(c) = &mut self.kind {
            c.configure(crate::components::Configure::MarkInside);
        }
        self
    }
    /// Shows a control in `state` for good: the gallery's states side by side (§13.3).
    pub(crate) fn shown(mut self, state: FixedState) -> Self {
        if let Kind::Control(c) = &mut self.kind {
            c.shown = Some(state);
        }
        self
    }
    pub(crate) fn on(mut self, on: bool) -> Self {
        if let Kind::Control(c) = &mut self.kind {
            c.configure(crate::components::Configure::On(on));
        }
        self
    }
    pub(crate) fn surface(mut self) -> Self {
        if let Kind::Control(c) = &mut self.kind {
            c.configure(crate::components::Configure::Surface);
        }
        self
    }
    /// The pointer passes through it; keys and readers reach it.
    pub(crate) fn keys_only(mut self) -> Self {
        if let Kind::Control(c) = &mut self.kind {
            c.pointer = false;
        }
        self
    }
    /// The component a control is.
    pub(crate) fn part(mut self, part: crate::Part) -> Self {
        if let Kind::Control(c) = &mut self.kind {
            c.part = Some(Box::new(part));
        }
        self
    }
    /// Tab and the arrows pass it by; the pointer and readers reach it.
    pub(crate) fn pointer_only(mut self) -> Self {
        if let Kind::Control(c) = &mut self.kind {
            c.keys = false;
        }
        self
    }
    pub(crate) fn revealed_with(mut self, pane: impl Into<Key>) -> Self {
        if let Kind::Control(c) = &mut self.kind {
            c.revealed_with = Some(pane.into());
        }
        self
    }
    pub(crate) fn description(mut self, text: impl Into<String>) -> Self {
        if let Kind::Control(c) = &mut self.kind {
            c.description = text.into();
        }
        self
    }
    pub(crate) fn swipe(mut self, action: impl Into<String>) -> Self {
        if let Kind::Control(c) = &mut self.kind {
            c.swipe = Some(action.into());
        }
        self
    }
}
