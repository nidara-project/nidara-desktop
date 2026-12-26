// SPDX-License-Identifier: LGPL-3.0-or-later
//! Components answer questions; the view owns traversal, motion and input routing.
pub use crate::state::{Press, Select};
use crate::{Corner, Key, Kind, Node, Rect, Tokens, TypeScale};
use nk_render::{Canvas, Color};

use crate::range::DragPhase;
pub use crate::range::{Drag, DragValue, Step};
use serde::{Deserialize, Serialize};
use std::{
    any::{Any, TypeId},
    collections::{HashMap, HashSet},
};
mod arrangement;
use arrangement::ArrangementRect;
pub use arrangement::{Arrangement, ArrangementItem, ArrangementProjection};
mod long_list;
pub use long_list::{
    ListSource, ListViewRow, LongList, MultipleSelection, RowInfo, SortOrder, TableColumn,
    TableRow, TableSort, TableSource,
};
pub(crate) use long_list::{TableMode, item_key as list_item_key};
mod edit;
pub use edit::{Edit, EditCommand};
mod editable;
pub(crate) mod text_view;
pub use editable::{EditableField, NumberSpec};
mod number_field;
#[cfg(feature = "ime-gates")]
pub(crate) use editable::probe_editor;
pub use number_field::NumberField;
mod search;
use search::Clear;
pub use search::Search;
mod disclosure;
pub use disclosure::Disclosure;
mod slider_end;
pub use slider_end::SliderRow;
mod slider;
pub use slider::SliderControl;
pub(crate) mod password;
pub(crate) use password::{PasswordEntry, PasswordSubmit, Peek, SubmitButton};
mod time_field;
pub use time_field::{TimeField, parse_time};
mod dropdown;
pub use dropdown::Dropdown;
mod menu_row;
pub use menu_row::{MenuRow, RowMark};
mod menu_button;
pub use menu_button::MenuButton;
mod popover_button;
pub use popover_button::PopoverButton;
mod surface;
pub use surface::Surface;
mod context;
pub use context::*;
mod adaptive;
mod control_area;
mod custom;
pub use custom::{CustomPart, CustomValue, Foreign};
mod battery_icon;
mod combo_box;
mod level_bar;
mod level_ring;
mod link;
mod paned;
mod progress_bar;
mod separator;
mod shape;
mod shortcut_hint;
mod structure;
pub use adaptive::{Adaptive, WidthClass};
mod spinner;
#[cfg(test)]
pub(crate) use spinner::phase as spinner_phase;
mod button;
pub(crate) mod calendar;
mod check;
mod color_plane;
mod painted;
mod picture;
mod picture_grid;
mod segmented;
pub use segmented::SegmentedRow;
mod segment;
mod switch;
mod tabs;
pub use battery_icon::BatteryIcon;
pub use button::{Button, ButtonAppearance};
pub use check::Check;
pub use color_plane::{ColorPlane, Hsv};
pub use combo_box::{ComboArrow, ComboBox};
pub use control_area::{ControlArea, ControlRange};
#[cfg(test)]
pub(crate) use level_bar::Level;
pub use level_bar::{LevelBar, LevelMarks};
pub use level_ring::LevelRing;
pub use link::Link;
pub use painted::{DrawingAreaFrame, DrawingInput, Painted, Painter};
pub use paned::Divider;
pub use picture::Picture;
pub use picture_grid::{PictureGrid, PictureTile};
pub use progress_bar::ProgressBar;
pub use segment::Segment;
pub use separator::Separator;
pub use shape::{Shape, hand_over};
pub use shortcut_hint::ShortcutHint;
pub use spinner::Spinner;
pub use structure::{ActionBar, FlowBox};
pub use switch::Switch;
pub use tabs::{TabClose, TabItem, TabKeys, TabPreviews, TabSpec, TabStrip, thumbnail_id};

pub(crate) mod made {
    pub use super::button::answer;
    pub use super::menu_row::{ROW_CORNER, filled, lit_fill};
    pub use super::rect;
    pub use super::tabs::tab_close;
}

/// Tokens and type scale belong to the same window appearance. Never infer a font scale
/// from geometry tokens or keep an expanded body across a look rebuild.
#[derive(Clone, Copy)]
pub struct ComponentContext<'a> {
    pub tokens: &'a Tokens,
    pub types: &'a TypeScale,
}
impl<'a> ComponentContext<'a> {
    /// The look of what lies on glass of `kind`.
    pub fn on(self, kind: crate::GlassKind) -> Self {
        Self {
            tokens: self.tokens.on(kind),
            ..self
        }
    }
}
impl Tokens {
    /// What lies on glass of `kind` is drawn from these: the Control Center's kind is dark in
    /// both modes.
    pub fn on(&self, kind: crate::GlassKind) -> &Tokens {
        match kind {
            crate::GlassKind::Panel => self,
            crate::GlassKind::ControlCenter => self.dark.as_deref().unwrap_or(self),
        }
    }
    pub fn with_types<'a>(&'a self, types: &'a TypeScale) -> ComponentContext<'a> {
        ComponentContext {
            tokens: self,
            types,
        }
    }
}
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Interaction {
    pub hover: bool,
    pub pressed: bool,
    pub focus_ring: bool,
    pub enabled: bool,
    pub marked: bool,
}
/// Minimum size of a control or drawing in logical pixels. Its body owns alignment and margins.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FrameSpec {
    pub least: (f64, f64),
}
pub struct Build<'a> {
    pub key: &'a Key,
    pub look: ComponentContext<'a>,
    pub child: &'a Node,
    pub state: Option<&'a dyn Any>,
    /// The width of the view being expanded: what an adaptive form is chosen by (§24).
    pub width: f64,
    /// Whether the control itself answers: its rows are off with it.
    pub enabled: bool,
}
impl Build<'_> {
    pub fn key(&self, suffix: &str) -> Key {
        format!("{}/{suffix}", self.key.0).into()
    }
}
pub struct Prepare<'a> {
    pub look: ComponentContext<'a>,
    pub state: Option<&'a mut dyn Any>,
    pub text: &'a mut dyn nk_text::TextBackend,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PaintPhase {
    Under,
    Over,
}
pub struct Paint<'a> {
    pub canvas: &'a mut Canvas,
    pub look: ComponentContext<'a>,
    pub rect: Rect,
    pub visible: Rect,
    pub alpha: f64,
    pub interaction: Interaction,
    pub progress: Option<f64>,
    pub corner: Corner,
    pub state: Option<&'a dyn Any>,
    /// Whether a text cursor is drawn this frame: false while it blinks off.
    pub caret: bool,
    /// Seconds of the view's clock (`ViewState::tick`), for what turns on its own: a spinner.
    pub clock: f64,
    pub read: Read<'a>,
    pub wash: Option<(Rect, f64, [f64; 4])>,
    /// The raster the surface holds under `Component::picture`'s identifier, when it does.
    pub picture: Option<std::sync::Arc<nk_render::Raster>>,
}
impl Paint<'_> {
    pub fn ink(&self, c: Color) -> Color {
        c.with_alpha(c.components[3] * self.alpha as f32)
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Membership {
    None,
    Adjacent {
        selected: bool,
    },
    Named {
        key: Key,
        selected: bool,
    },
    List {
        key: Key,
        selected: bool,
    },
    /// One of a row of choices whose arrows stop at its ends, and whose Home and End choose
    /// the first and the last: a strip's tabs (GTK's notebook). One Tab stop, as a radio group.
    Strip {
        key: Key,
        selected: bool,
    },
    /// One of a list laid out in rows of `columns` (`nk::PictureGrid`): Left and Right move the
    /// focus to the one before and after, Up and Down a row up and down, and none chooses.
    Grid {
        key: Key,
        selected: bool,
        columns: usize,
    },
}
/// A component may own its selected mark, so its enclosing glass control must not add
/// another selected wash or draw the focus ring through the mark.
#[derive(Clone, Copy, Debug, Default)]
pub struct Glass {
    /// Its priority and the colour asked of Hyalo, at a strength.
    pub lit: Option<(u8, [f64; 4])>,
    /// The colour is exactly that one: what lies on glass, or is on or chosen. Otherwise the
    /// glass is tinted with it, and what is behind still shows in it (toolkit/GLASS.md).
    pub solid: bool,
}
/// Effects compose: a later host component can change a value, redraw and capture in one
/// event. Input borrows only its own state and effects, never the whole ViewState.
#[derive(Default, Debug)]
pub struct Outcome {
    pub handled: bool,
    pub redraw: bool,
    pub arm: bool,
    pub activate: bool,
    pub action: Option<String>,
    pub value: Option<Value>,
    pub capture: Capture,
    pub focus: bool,
    pub keyboard_focus: bool,
    pub host: Vec<HostRequest>,
    pub reveal: Option<RevealRect>,
}
pub struct Input<'a> {
    pub state: Option<&'a mut (dyn Any + 'static)>,
    pub effects: &'a mut Outcome,
    pub context: Option<Read<'a>>,
    pub(crate) capture_origin: Option<(f64, f64)>,
    /// The instant laid out last: what a component that moves by itself measures from.
    pub now: std::time::Instant,
    /// Reduced motion: nothing glides.
    pub reduced: bool,
}
/// What a group needs from the previous layout, before bodies are expanded.
/// The group and page keys survive changes to the source and focus node keys.
pub struct PreviewGroup<'a> {
    pub group: &'a Key,
    pub source: &'a Key,
    /// None while the overview itself is on show.
    pub visible: Option<&'a Key>,
    pub pictures: Vec<(&'a Key, String)>,
    pub size: (f64, f64),
    pub focus: Option<&'a Key>,
}

pub trait Component: Any {
    /// What it opened (its list, its popover) is still open: it shows as held until it closes.
    fn open(&self, _state: Option<&dyn Any>) -> bool {
        false
    }
    fn previews(&self, _tokens: &Tokens) -> Option<PreviewGroup<'_>> {
        None
    }

    fn prepare(&self, _cx: &mut Prepare<'_>) -> Result<(), String> {
        Ok(())
    }
    /// Consume wheel motion only while an internal viewport can move.
    fn scroll(&self, _cx: &mut Input<'_>, _pixels: f64) {}
    /// The same for a touchpad's sideways motion or a tilted wheel.
    fn scroll_across(&self, _cx: &mut Input<'_>, _pixels: f64) {}
    fn arrange(&self, _cx: &mut Input<'_>) {}
    /// Attach a captured track or pointer displacement.
    fn drag_behavior(&self, _cx: &Input<'_>) -> Option<Drag> {
        None
    }
    fn drag_value(&self, _cx: &mut Input<'_>, _value: DragValue) {}
    /// Attach arrow, page and endpoint input for a value in a range.
    fn step_behavior(&self, _cx: &Input<'_>) -> Option<Step> {
        None
    }
    fn step_value(&self, _cx: &mut Input<'_>, _value: f64) {}
    fn pointer_motion(&self, _cx: &mut Input<'_>, _at: (f64, f64)) {}
    fn pointer_leave(&self, _cx: &mut Input<'_>) {}
    fn cursor(&self, _captured: bool) -> crate::CursorShape {
        if self.edit_behavior().is_some() {
            crate::CursorShape::Text
        } else {
            crate::CursorShape::Default
        }
    }
    fn edit_behavior(&self) -> Option<Edit> {
        None
    }
    fn edit_command(&self, _cx: &mut Input<'_>, _command: EditCommand<'_>) {}
    /// The focus came to it from the keyboard, or as a dialog opened: a one-line field selects
    /// its text, so what is typed takes its place.
    fn arrive(&self, _cx: &mut Input<'_>) {}
    /// In a row short of room, the words that grow beside it give way before it does.
    fn keeps_width(&self, look: ComponentContext<'_>) -> bool {
        self.preferred_width(look) > 0.
    }
    fn edit_ime(&self, _cx: &mut Input<'_>, _batch: &nk_wayland::ImeBatch) {}
    fn key_event(&self, cx: &mut Input<'_>, key: &nk_wayland::Key) {
        if let Some(command) = self.edit_behavior().and_then(|edit| edit.command(key)) {
            self.edit_command(cx, command);
        }
    }
    fn ime(&self, cx: &mut Input<'_>, batch: &nk_wayland::ImeBatch) {
        match self.edit_behavior() {
            Some(Edit::Text) => self.edit_ime(cx, batch),
            Some(Edit::Password) => {
                if let Some(text) = &batch.commit {
                    self.edit_command(cx, EditCommand::Insert(text));
                }
            }
            _ => {}
        }
    }
    fn text_input(&self, _cx: &Read<'_>) -> Option<nk_wayland::TextInput> {
        None
    }
    fn revision(&self, _state: Option<&dyn Any>) -> Option<u64> {
        None
    }
    /// Whether a rebuild request at this revision still needs to be laid out.
    fn rebuild_pending(&self, _state: Option<&dyn Any>) -> bool {
        true
    }
    fn body(&self, cx: &Build<'_>) -> Node;
    /// Preferred width ceiling beside an expanding sibling, before the row
    /// distributes any remaining deficit. Explicit sizes take precedence.
    fn row_width_limit(&self, _available: f64) -> f64 {
        f64::INFINITY
    }
    /// The width it takes where there is room and nothing else says one; between it and
    /// `frame`'s least it gives way. 0: what its content takes.
    fn preferred_width(&self, _look: ComponentContext<'_>) -> f64 {
        0.
    }
    fn frame(&self, _look: ComponentContext<'_>) -> FrameSpec {
        FrameSpec::default()
    }
    fn paint(&self, _cx: &mut Paint<'_>, _phase: PaintPhase) {}
    /// The picture it paints, by the identifier the surface was supplied it under
    /// (`Window::set_pictures`): handed to `paint` as `Paint::picture`.
    fn picture(&self) -> Option<&str> {
        None
    }
    /// What a reader hears it as when it lies in no control: an image, by this description
    /// (`nk::Picture`). None, as for every other drawing: decoration, or part of its control.
    fn image(&self) -> Option<&str> {
        None
    }
    /// What a reader hears it as when it lies in no control: a label, by this text, said once
    /// for the whole drawing (`nk::ShortcutHint`: "Ctrl+Shift+N", not three words). Its own
    /// texts are then presentational.
    fn label(&self) -> Option<&str> {
        None
    }
    /// What a reader hears it as when it lies in no control and is neither an image nor a
    /// label: a separator, a level bar. Its name is `label`'s, or none; `semantics` fills the
    /// rest (a level bar's value).
    /// The field this describes (a reader's described-by), and whether it makes that field
    /// invalid: an inline message under a field.
    fn describes(&self) -> Option<(&Key, bool)> {
        None
    }
    fn role(&self) -> Option<nk_a11y::Role> {
        None
    }
    fn ink(
        &self,
        _look: ComponentContext<'_>,
        _interaction: Interaction,
        _glyph: bool,
    ) -> Option<Color> {
        None
    }
    /// Whether `Node::glass` makes it a piece of glass; what draws nothing at rest refuses.
    fn takes_glass(&self) -> bool {
        true
    }
    fn glass(&self, _cx: &Read<'_>) -> Glass {
        Glass::default()
    }
    fn silhouette(&self, cx: &Read<'_>) -> Rect {
        cx.rect
    }
    /// A frame shared by an embedded editor and its adjacent controls.
    /// Only the nearest enclosing component can lend its outline.
    fn editor_radius(&self, _look: ComponentContext<'_>, _bounds: Rect) -> Option<f64> {
        None
    }
    /// The focused outline, independent of input and reader geometry. Corners are
    /// clockwise from top-left; a composite may delegate to its decorative mark.
    fn focus_outline(&self, cx: &Read<'_>) -> Option<FocusOutline> {
        let bounds = self.silhouette(cx);
        Some(FocusOutline::rounded(
            bounds,
            self.corner()
                .of(bounds[2], bounds[3], &cx.look.tokens.radii),
        ))
    }
    fn target(&self) -> Option<f64> {
        None
    }
    /// Attach activation by a pointer press and release, Enter, Space or an assistive request.
    fn press_behavior(&self) -> Option<Press> {
        None
    }
    /// The member of another control's selection this is (`Select`): a list's row.
    fn select_behavior(&self) -> Option<Select> {
        None
    }
    /// A member that attaches `Select` was pressed at `at`: its `item`, with the pointer's
    /// modifiers, the clicks in `cx`'s context. The owner chooses, takes the focus and reports.
    fn pick(
        &self,
        _cx: &mut Input<'_>,
        _item: usize,
        _at: (f64, f64),
        _modifiers: nk_wayland::PointerModifiers,
    ) {
    }
    /// It keeps the choice of others (`pick`): a list, whose rows are pressed for it.
    fn keeps_choice(&self) -> bool {
        false
    }
    /// Whether a press on its `item` waits for the release to choose: one of several chosen,
    /// which may be the start of dragging them all.
    fn keeps_picked(
        &self,
        _state: Option<&dyn Any>,
        _item: usize,
        _modifiers: nk_wayland::PointerModifiers,
    ) -> bool {
        false
    }
    /// The secondary button went down on it, or on a member of its selection (`item`): what a
    /// menu there will be about is chosen. What was chosen already stays, all of it.
    fn context(&self, _cx: &mut Input<'_>, _item: Option<usize>, _at: (f64, f64)) {}
    /// Whether an attached Press takes focus when armed.
    fn press_focus(&self) -> bool {
        false
    }
    /// Whether its attached `Press` activates as the pointer goes down, and not on the release
    /// over it: a tab is chosen as it is pressed, as GTK's are. Keys and readers are unchanged.
    fn activates_on_press(&self) -> bool {
        false
    }
    /// The action reported by the attached `Press`. The control supplies the action and value
    /// by default. A widget can update retained state before it reports them.
    fn activate(&self, cx: &mut Input<'_>) {
        cx.effects.activate = true;
    }
    fn press_with_modifiers(
        &self,
        cx: &mut Input<'_>,
        at: (f64, f64),
        _modifiers: nk_wayland::PointerModifiers,
    ) {
        if !Drag::dispatch(self, cx, at, DragPhase::Press) {
            self.press(cx, at);
        }
    }
    fn press(&self, cx: &mut Input<'_>, _at: (f64, f64)) {
        cx.effects.arm = true;
    }
    fn drag(&self, cx: &mut Input<'_>, at: (f64, f64)) {
        Drag::dispatch(self, cx, at, DragPhase::Motion);
    }
    fn release(&self, cx: &mut Input<'_>, at: (f64, f64)) {
        if !Drag::dispatch(self, cx, at, DragPhase::Release) {
            cx.effects.activate = true;
        }
    }
    fn key(&self, cx: &mut Input<'_>, key: crate::KeyInput) {
        if let Some(step) = self.step_behavior(cx) {
            if let Some(next) = step.at(key) {
                cx.effects.handled = true;
                cx.effects.keyboard_focus = true;
                self.step_value(cx, next);
            }
        } else if key == crate::KeyInput::Activate {
            cx.effects.handled = true;
            cx.effects.activate = true;
        }
    }
    /// Enter offered by a host with a default response. A component can consume
    /// it without an activation (composition), or leave it to that host.
    fn enter(&self, cx: &mut Input<'_>) {
        if let Some(press) = self.press_behavior() {
            press.key(cx, crate::KeyInput::Activate, |cx| self.activate(cx));
        } else {
            self.key(cx, crate::KeyInput::Activate);
        }
    }
    fn text(&self, _cx: &mut Input<'_>, _text: &str) {}
    fn request(&self, cx: &mut Input<'_>, request: Request) {
        if matches!(request, Request::Activate) {
            if let Some(press) = self.press_behavior() {
                press.key(cx, crate::KeyInput::Activate, |cx| self.activate(cx));
            } else {
                self.key(cx, crate::KeyInput::Activate);
            }
        }
    }
    fn owns_mark(&self) -> bool {
        false
    }
    fn contains_controls(&self) -> bool {
        false
    }
    /// Whether a reader finds the controls inside it under its own node, as GTK's accessible
    /// tree follows its widgets: a tab list holds its tabs, a tab its close button. Otherwise
    /// a control's node sits under the nearest pane, scroll region or list, as every other.
    fn holds_controls(&self) -> bool {
        false
    }
    fn selected(&self) -> bool {
        false
    }
    fn configure(&self, _property: Configure) -> Option<Part> {
        None
    }
    fn corner(&self) -> Corner {
        Corner::Pill
    }
    fn content_ink(&self, _cx: &Read<'_>, _at: Rect, ink: Color) -> Color {
        ink
    }
    fn value(&self, _state: Option<&dyn Any>) -> Option<Value> {
        None
    }
    /// Publish a captured pointer change from Window while the drag is in progress.
    fn reports_drag(&self) -> bool {
        false
    }
    /// End capture when the pointer leaves or the window loses focus.
    fn cancels_drag_on_exit(&self) -> bool {
        false
    }
    fn take_changed(&self, _state: Option<&mut dyn Any>) -> Option<Value> {
        None
    }
    fn list(&self, _cx: &Read<'_>) -> Option<ListSpec> {
        None
    }
    /// What a reader calls its popover, and what the popover holds (VIEW.md §28).
    fn popover(&self) -> Option<(String, Node)> {
        None
    }
    fn reconcile(&self, _state: Option<&mut dyn Any>) {}
    fn cancel(&self, _state: Option<&mut dyn Any>) {}
    fn blur(&self, _state: Option<&mut dyn Any>) {}
    fn group(&self, _cx: &Read<'_>) -> Membership {
        Membership::None
    }
    fn semantics(
        &self,
        _cx: &Read<'_>,
        _node: &mut nk_a11y::Node,
        _children: &mut Vec<SemanticChild>,
    ) {
    }
    fn state(&self) -> Option<Box<dyn Any>> {
        None
    }
    /// A countdown the view keeps for it while it is placed (a toast's): the view reports its
    /// action when it ends (`ViewState::due`).
    fn timer(&self, _tokens: &Tokens) -> Option<Timer> {
        None
    }
    /// What a reader is told, politely, when it changes (a toast's message).
    fn announcement(&self) -> Option<String> {
        None
    }
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Part {
    LongList(LongList),
    ListViewRow(ListViewRow),
    ArrangementRect(ArrangementRect),
    Button(Button),
    Segment(Segment),
    ColorPlane(ColorPlane),
    Switch(Switch),
    Check(Check),
    SegmentedControl(SegmentedRow),
    Surface(Surface),
    Slider(SliderControl),
    SliderRow(SliderRow),
    Dropdown(Dropdown),
    MenuRow(MenuRow),
    MenuButton(MenuButton),
    PopoverButton(PopoverButton),
    Disclosure(Disclosure),
    Editable(EditableField),
    TextView(text_view::Document),
    Password(PasswordEntry),
    PasswordSubmit(PasswordSubmit),
    SubmitButton(SubmitButton),
    Time(TimeField),
    Search(Search),
    SearchClear(Clear),
    Number(NumberField),
    NumberStep(number_field::NumberStep),
    CalendarDay(calendar::Day),
    ShortcutHint(ShortcutHint),
    Spinner(Spinner),
    Painted(Painted),
    TabStrip(TabStrip),
    TabItem(TabItem),
    TabClose(TabClose),
    Adaptive(Adaptive),
    Picture(Picture),
    PictureGrid(PictureGrid),
    PictureTile(PictureTile),
    Shape(Shape),
    ProgressBar(ProgressBar),
    LevelBar(LevelBar),
    LevelRing(LevelRing),
    BatteryIcon(BatteryIcon),
    Separator(Separator),
    Link(Link),
    Divider(Divider),
    Combo(ComboBox),
    ComboArrow(ComboArrow),
    ActionBar(ActionBar),
    FlowBox(FlowBox),
    ControlArea(ControlArea),
    /// A component of another crate.
    Custom(CustomPart),
}
impl Part {
    pub fn configured(&self, property: Configure) -> Self {
        let said = format!("{property:?}");
        self.component().configure(property).unwrap_or_else(|| {
            let name = format!("{self:?}");
            let name = name.split(['(', ' ']).next().unwrap_or_default();
            crate::diagnostics::critical(format!(
                "a {name} does not take {said}: the setting is lost"
            ));
            self.clone()
        })
    }
    /// The only dispatch that names concrete components.
    pub fn component(&self) -> &dyn Component {
        match self {
            Self::LongList(c) => c,
            Self::ListViewRow(c) => c,
            Self::ArrangementRect(c) => c,
            Self::Button(c) => c,
            Self::Segment(c) => c,
            Self::ColorPlane(c) => c,
            Self::Switch(c) => c,
            Self::Check(c) => c,
            Self::SegmentedControl(c) => c,
            Self::Surface(c) => c,
            Self::Slider(c) => c,
            Self::SliderRow(c) => c,
            Self::Dropdown(c) => c,
            Self::MenuRow(c) => c,
            Self::MenuButton(c) => c,
            Self::PopoverButton(c) => c,
            Self::Disclosure(c) => c,
            Self::Editable(c) => c,
            Self::TextView(c) => c,
            Self::Password(c) => c,
            Self::PasswordSubmit(c) => c,
            Self::SubmitButton(c) => c,
            Self::Time(c) => c,
            Self::Search(c) => c,
            Self::SearchClear(c) => c,
            Self::Number(c) => c,
            Self::NumberStep(c) => c,
            Self::CalendarDay(c) => c,
            Self::ShortcutHint(c) => c,
            Self::Spinner(c) => c,
            Self::Painted(c) => c,
            Self::TabStrip(c) => c,
            Self::TabItem(c) => c,
            Self::TabClose(c) => c,
            Self::Adaptive(c) => c,
            Self::Picture(c) => c,
            Self::PictureGrid(c) => c,
            Self::PictureTile(c) => c,
            Self::Shape(c) => c,
            Self::ProgressBar(c) => c,
            Self::LevelBar(c) => c,
            Self::LevelRing(c) => c,
            Self::BatteryIcon(c) => c,
            Self::Separator(c) => c,
            Self::Link(c) => c,
            Self::Divider(c) => c,
            Self::Combo(c) => c,
            Self::ComboArrow(c) => c,
            Self::ActionBar(c) => c,
            Self::FlowBox(c) => c,
            Self::ControlArea(c) => c,
            Self::Custom(c) => c.component(),
        }
    }
}
/// A drawn component inherits interaction from its enclosing control. It has no hit
/// target, Tab stop or semantic node of its own.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Drawing {
    pub part: Box<Part>,
    pub child: Box<Node>,
}
struct Entry {
    part: Option<Part>,
    kind: TypeId,
    value: Option<Box<dyn Any>>,
    instance: u64,
    error: Option<String>,
    /// The deck pages it was last built inside, outermost first (§20).
    home: Vec<(Key, Key)>,
}
#[derive(Default)]
pub(crate) struct StateStore {
    entries: HashMap<Key, Entry>,
    /// The width of the view `expand` builds, for adaptive forms (§24).
    pub(crate) width: f64,
    /// State of components on a deck's hidden page, by (deck, page), kept until the page shows
    /// again or leaves the deck (§20).
    parked: HashMap<(Key, Key), Vec<(Key, Entry)>>,
}
/// What one `expand` walk learns: the live keys, the deck pages it is inside, the decks it met.
#[derive(Default)]
struct Live {
    keys: HashSet<Key>,
    chain: Vec<(Key, Key)>,
    decks: HashMap<Key, (Key, Vec<Key>)>,
}
impl StateStore {
    fn see(&mut self, key: &Key, c: &dyn Component) {
        let kind = c.type_id();
        if self.entries.get(key).is_some_and(|e| e.kind == kind) {
            return;
        }
        if let Some(mut old) = self.entries.remove(key)
            && let Some(part) = old.part
        {
            part.component().cancel(old.value.as_deref_mut());
        }
        static NEXT_INSTANCE: std::sync::Mutex<u64> = std::sync::Mutex::new(0);
        let instance = {
            let mut next = NEXT_INSTANCE
                .lock()
                .expect("component instance lock poisoned");
            *next = next.checked_add(1).expect("component instance exhausted");
            *next
        };
        self.entries.insert(
            key.clone(),
            Entry {
                part: None,
                kind,
                value: c.state(),
                instance,
                error: None,
                home: Vec::new(),
            },
        );
    }
    pub fn instance(&self, key: &Key) -> u64 {
        self.entries.get(key).map_or(0, |e| e.instance)
    }
    pub fn errors(&self) -> Vec<(Key, String)> {
        self.entries
            .iter()
            .filter_map(|(k, e)| e.error.as_ref().map(|s| (k.clone(), s.clone())))
            .collect()
    }
    pub fn get(&self, key: &Key) -> Option<&dyn Any> {
        self.entries.get(key)?.value.as_deref()
    }
    #[cfg(test)]
    pub fn input(&mut self, key: &Key, effects: &mut Outcome, f: impl FnOnce(&mut Input<'_>)) {
        let state = self
            .entries
            .get_mut(key)
            .and_then(|e| e.value.as_deref_mut());
        f(&mut Input {
            state,
            effects,
            context: None,
            capture_origin: None,
            now: std::time::Instant::now(),
            reduced: false,
        });
    }
    pub fn input_context(
        &mut self,
        key: &Key,
        effects: &mut Outcome,
        context: Read<'_>,
        capture_origin: Option<(f64, f64)>,
        (now, reduced): (std::time::Instant, bool),
        f: impl FnOnce(&mut Input<'_>),
    ) {
        let state = self
            .entries
            .get_mut(key)
            .and_then(|e| e.value.as_deref_mut());
        f(&mut Input {
            state,
            effects,
            context: Some(context),
            capture_origin,
            now,
            reduced,
        });
    }
    pub fn cancel(&mut self, key: &Key) {
        if let Some(e) = self.entries.get_mut(key)
            && let Some(part) = &e.part
        {
            part.component().cancel(e.value.as_deref_mut());
        }
    }
    pub fn blur(&mut self, key: &Key) {
        if let Some(e) = self.entries.get_mut(key)
            && let Some(part) = &e.part
        {
            part.component().blur(e.value.as_deref_mut());
        }
    }
    pub fn take_changed(&mut self, key: &Key) -> Option<Value> {
        let e = self.entries.get_mut(key)?;
        e.part
            .as_ref()?
            .component()
            .take_changed(e.value.as_deref_mut())
    }
    pub fn expand(
        &mut self,
        tree: &Node,
        look: ComponentContext<'_>,
        text: &mut dyn nk_text::TextBackend,
    ) -> Node {
        let mut tree = tree.clone();
        let mut live = Live::default();
        fn walk(
            n: &mut Node,
            look: ComponentContext<'_>,
            store: &mut StateStore,
            live: &mut Live,
            text: &mut dyn nk_text::TextBackend,
        ) {
            if n.glass && part(n).is_none_or(|p| p.component().takes_glass()) {
                // Its own glass: a pane in its shape, holding it, where it stood in its stack.
                // The pane takes its sizing and its place, margin included: room left inside would
                // be glass around the component. The component fills the pane, so the glass,
                // the washes and the focus ring all have one outline. Readers get the
                // component, not a panel around it.
                let corner = part(n).map_or(Corner::Pill, |p| p.component().corner());
                let mut inner = std::mem::replace(n, Node::spacer(Key(String::new())));
                inner.glass = false;
                let over = std::mem::take(&mut inner.glass_over);
                let mut pane = Node::pane(
                    Key(format!("{}/glass", inner.key.0)),
                    corner,
                    Node::spacer(Key(String::new())),
                );
                pane.grow = std::mem::take(&mut inner.grow);
                pane.width = inner.width.take();
                pane.max_width = inner.max_width.take();
                pane.place = std::mem::take(&mut inner.place);
                pane.height = inner.height.take();
                pane.height_floor = inner.height_floor.take();
                pane.row_floor = std::mem::take(&mut inner.row_floor);
                pane.presentation = true;
                if let Kind::Frame(p) = &mut pane.kind {
                    p.over = over;
                    *p.child = inner;
                }
                *n = pane;
            }
            let part = match &n.kind {
                Kind::Control(c) => c.part.as_deref(),
                Kind::Drawing(d) => Some(d.part.as_ref()),
                _ => None,
            };
            if let Some(part) = part {
                let component = part.component();
                store.see(&n.key, component);
                live.keys.insert(n.key.clone());
                let (child, enabled) = match &n.kind {
                    Kind::Control(c) => (&*c.child, c.enabled),
                    Kind::Drawing(d) => (&*d.child, true),
                    _ => unreachable!(),
                };
                let entry = store.entries.get_mut(&n.key).unwrap();
                entry.part = Some(part.clone());
                entry.home.clone_from(&live.chain);
                entry.error = component
                    .prepare(&mut Prepare {
                        look,
                        state: entry.value.as_deref_mut(),
                        text,
                    })
                    .err();
                if let Some(error) = &entry.error {
                    crate::diagnostics::warning(format!("component {}: {error}", n.key.0));
                    // Keep the slot and diagnostic available for the next build.
                    // An unprepared component cannot lay out children or act.
                    n.kind = Kind::Placeholder(0.);
                    n.presentation = true;
                    n.list_row = false;
                    n.rule = false;
                    return;
                }
                component.reconcile(entry.value.as_deref_mut());
                let body = component.body(&Build {
                    key: &n.key,
                    look,
                    child,
                    state: store.get(&n.key),
                    width: store.width,
                    enabled,
                });
                match &mut n.kind {
                    Kind::Control(c) => *c.child = body,
                    Kind::Drawing(d) => *d.child = body,
                    _ => unreachable!(),
                }
            }
            n.name_children();
            match &mut n.kind {
                Kind::Control(c) => walk(&mut c.child, look, store, live, text),
                Kind::Drawing(d) => walk(&mut d.child, look, store, live, text),
                Kind::Stack(s) => {
                    let page = s.deck.as_ref().map(|d| {
                        // The page on show takes back what it held when it was hidden.
                        let page = (n.key.clone(), d.visible.clone());
                        for (k, e) in store.parked.remove(&page).unwrap_or_default() {
                            store.entries.entry(k).or_insert(e);
                        }
                        live.decks
                            .insert(n.key.clone(), (d.visible.clone(), d.pages.clone()));
                        page
                    });
                    let deck = page.is_some();
                    live.chain.extend(page);
                    for c in &mut s.children {
                        walk(c, look, store, live, text);
                    }
                    if deck {
                        live.chain.pop();
                    }
                }
                Kind::Frame(p) => walk(&mut p.child, look, store, live, text),
                Kind::Group(g) => walk(&mut g.child, look, store, live, text),
                Kind::Reveal(r) => walk(&mut r.child, look, store, live, text),
                Kind::Scroll(s) => walk(&mut s.child, look, store, live, text),
                Kind::Overlay(o) => {
                    walk(&mut o.base, look, store, live, text);
                    for l in &mut o.layers {
                        walk(&mut l.child, look, store, live, text);
                    }
                }
                Kind::Constraints(g) => {
                    for c in &mut g.items {
                        walk(&mut c.child, look, store, live, text);
                    }
                }
                Kind::Grid(g) => {
                    for c in &mut g.cells {
                        walk(&mut c.child, look, store, live, text);
                    }
                }
                _ => {}
            }
        }
        if tree.key.0.is_empty() {
            tree.key = "view".into();
        }
        walk(&mut tree, look, self, &mut live, text);
        // Gone state is dropped, unless it lies on a page a deck still holds but hides: that
        // waits, parked, with its interaction cancelled (§20). A page of a deck that is itself
        // out of the tree goes back through the same test, so a deck on a hidden page of
        // another keeps its pages too.
        let mut gone = Vec::new();
        for (k, e) in std::mem::take(&mut self.entries) {
            if live.keys.contains(&k) {
                self.entries.insert(k, e);
            } else {
                gone.push((k, e));
            }
        }
        for ((deck, page), group) in std::mem::take(&mut self.parked) {
            match live.decks.get(&deck) {
                Some((_, pages)) if pages.contains(&page) => {
                    self.parked.insert((deck, page), group);
                }
                Some(_) => {
                    for (_, mut e) in group {
                        if let Some(part) = &e.part {
                            part.component().cancel(e.value.as_deref_mut());
                        }
                    }
                }
                None => gone.extend(group),
            }
        }
        for (k, mut e) in gone {
            if let Some(part) = &e.part {
                part.component().cancel(e.value.as_deref_mut());
            }
            let hidden = e.home.iter().find(|(deck, page)| {
                live.decks
                    .get(deck)
                    .is_some_and(|(visible, pages)| visible != page && pages.contains(page))
            });
            if let Some(spot) = hidden.cloned() {
                self.parked.entry(spot).or_default().push((k, e));
            }
        }
        tree
    }
}
pub(crate) fn part(n: &Node) -> Option<&Part> {
    match &n.kind {
        Kind::Control(c) => c.part.as_deref(),
        Kind::Drawing(d) => Some(d.part.as_ref()),
        _ => None,
    }
}
pub fn rect(r: &Rect) -> nk_text::Rect {
    nk_text::Rect {
        x: r[0] as f32,
        y: r[1] as f32,
        width: r[2] as f32,
        height: r[3] as f32,
    }
}
pub(crate) fn mix(a: Color, b: Color, t: f32) -> Color {
    Color::new(std::array::from_fn(|i| {
        a.components[i] + (b.components[i] - a.components[i]) * t
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{cell::Cell, rc::Rc};
    struct Saved(Rc<Cell<usize>>);
    impl Drop for Saved {
        fn drop(&mut self) {
            self.0.set(self.0.get() + 1);
        }
    }
    struct Stateful {
        made: Rc<Cell<usize>>,
        dropped: Rc<Cell<usize>>,
    }
    impl Component for Stateful {
        fn body(&self, cx: &Build<'_>) -> Node {
            Node::spacer(cx.key("body"))
        }
        fn state(&self) -> Option<Box<dyn Any>> {
            self.made.set(self.made.get() + 1);
            Some(Box::new(Saved(self.dropped.clone())))
        }
    }
    #[test]
    fn keyed_state_survives_reconciliation_and_input_borrows_only_its_entry() {
        let made = Rc::new(Cell::new(0));
        let dropped = Rc::new(Cell::new(0));
        let c = Stateful {
            made: made.clone(),
            dropped: dropped.clone(),
        };
        let mut store = StateStore::default();
        let key = Key::from("stable");
        store.see(&key, &c);
        store.see(&key, &c);
        assert_eq!(made.get(), 1);
        assert_eq!(dropped.get(), 0);
        let mut effects = Outcome::default();
        store.input(&key, &mut effects, |cx| {
            assert!(cx.state.as_ref().unwrap().is::<Saved>());
            cx.effects.redraw = true;
            cx.effects.activate = true;
        });
        assert!(effects.redraw && effects.activate);
        assert!(store.get(&key).unwrap().is::<Saved>());
        store.see(&key, &Switch { on: true });
        assert_eq!(dropped.get(), 1, "a new component type drops the old state");
        assert!(store.get(&key).is_none());
    }
    #[test]
    fn gone_state_is_dropped_but_a_disabled_or_drawn_component_is_live() {
        let made = Rc::new(Cell::new(0));
        let dropped = Rc::new(Cell::new(0));
        let c = Stateful {
            made: made.clone(),
            dropped: dropped.clone(),
        };
        let mut store = StateStore::default();
        store.see(&"gone".into(), &c);
        let tokens = crate::tests::tokens();
        let types = crate::tests::types();
        let mut control =
            Node::button("disabled", "Button", "go", nk_text::TextStyle::default()).enabled(false);
        let tree = Node::row("row", vec![control.clone(), Node::switch("drawn", true)]);
        store.expand(
            &tree,
            tokens.with_types(&types),
            &mut crate::tests::backend(),
        );
        assert_eq!(dropped.get(), 1);
        assert!(store.entries.contains_key(&"disabled".into()));
        assert!(store.entries.contains_key(&"drawn".into()));
        if let Kind::Control(c) = &mut control.kind {
            c.enabled = true;
        }
        store.expand(
            &control,
            tokens.with_types(&types),
            &mut crate::tests::backend(),
        );
        assert!(store.entries.contains_key(&"disabled".into()));
        assert!(!store.entries.contains_key(&"drawn".into()));
    }
}

/// Focus geometry only. Width, gap and colour belong to the kit.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FocusOutline {
    pub bounds: Rect,
    /// Top-left, top-right, bottom-right, bottom-left.
    pub corners: [f64; 4],
    pub clip: Option<Rect>,
}
impl FocusOutline {
    pub fn rounded(bounds: Rect, radius: f64) -> Self {
        Self {
            bounds,
            corners: [radius; 4],
            clip: None,
        }
    }
}
