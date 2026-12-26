// SPDX-License-Identifier: LGPL-3.0-or-later
//! nk-view: the kit's one way to build an interface, for applications and the shell alike
//! (`toolkit/VIEW.md`, #1048, §13 #1079). A window or surface builds a `Node` tree from its
//! model; `ViewState` lays it out from the spacing tokens,
//! derives hover, press and focus, and gives back what Hyalo draws (a pane per card and its
//! state regions), the semantics, and the content paint. The surface keeps only its model
//! and what an `Activated` means.
/// The rules of behaviour, tried on whole pages by tests.
#[doc(hidden)]
pub mod audit;
pub mod components;
pub use components::{ArrangementItem, ArrangementProjection};
pub use components::{
    DrawingAreaFrame, DrawingInput, ListSource, Painter, RowInfo, SortOrder, TableColumn, TableRow,
    TableSort, TableSource,
};
pub mod diagnostics;
pub mod transition;
pub use transition::{Transition, TransitionState, TransitionStyle};
pub mod bubble;
pub mod constraint;
mod glass_group;
mod host;
mod layout;
mod motion;
mod popover;
pub use popover::{Popover, PopoverOutcome, PopoverPlacement};
pub mod menu;
/// The window menu model displayed locally below the title band.
pub use menu::Model as PopoverMenuBar;
mod popup_menu;
pub use popup_menu::{MenuOutcome, MenuPlacement, PopupMenu};
// The host's rules for an owner's list: where it goes, and the owner hearing its row. Not
// components, so apart from the menu's exports (the gallery shows those).
pub use popup_menu::{beside, choose as choose_from_list};
mod tooltip;
pub use tooltip::{Tooltip, TooltipTiming};
mod range;
mod scrollbar;
pub use scrollbar::ScrollbarStyle;
mod auxiliary;
pub use auxiliary::AuxiliaryWindow;
mod window_dialog;
mod window_loop;
pub use nk_wayland::{CloseRequest, CursorShape};
pub use window::drag;
pub use window_dialog::{DialogHost, DialogModel, OwnDialog, WindowDialog, window_dialog};
pub use window_loop::{ActivationRequest, WindowModel, WindowOptions, WindowShortcut, run_window};
mod transient;
pub use transient::{TransientGroup, TransientRequest};
mod state;
mod tokens;
mod view;

#[cfg(feature = "ime-gates")]
pub mod ime_gate;
pub use nk_text::FontFace;
mod frame;
mod window;
pub use frame::{WindowChromeStyle, graded_panes};
/// The dialogs a program asks through (`Gtk.AlertDialog`, and the modal window under it).
pub mod dialogs {
    pub use crate::window::{
        Alert, AlertCountdown, Dialog, DialogAnswer, DialogButton, DialogContent, DialogUpdate,
    };
}
pub mod check;
/// The door for the crates that make pieces. An app has no use for it: `nidara-kit` hides it.
pub mod making;
mod sheet;
#[cfg(any(test, feature = "testing"))]
#[doc(hidden)]
pub mod testing;
pub use sheet::{Sheet, SheetStyle};
mod window_layout;
pub use host::{Glyphs, Type, TypeScale, TypeStyle, Weight};
pub use layout::{Fitted, Placed, Rect, TextCache, What, first_line_centre};
pub use state::{
    Activated, AppAction, Declaration, DeclaredPane, KeyInput, ScrollBy, Ticked, TooltipAt,
    ViewState,
};
pub use tokens::{
    BarStyle, Bezier, ButtonStyle, CheckStyle, DisclosureStyle, DropdownStyle, EntryStyle,
    FrameStyle, GlassGroupStyle, InkStyle, ListStyle, MenuStyle, Motion, PictureGridStyle,
    PictureStyle, PopoverStyle, Radii, Radius, SegmentStyle, ShortcutStyle, SliderStyle, Space,
    Spacing, SwitchStyle, Tokens, TooltipStyle, TriggerStyle, Washes, parse_color,
};
pub use view::{
    Align, Axis, Cell, Corner, FixedState, GlassKind, Ink, Justify, Key, Kind, Margin, Node,
    Notice, OverlayChild, Padding, Place, Role, Wash,
};
pub use window_layout::{LayoutTime, WindowLayout};
/// What a node holds, by kind: for code that reads a built tree (tests, semantics), never for
/// building one.
pub mod node {
    pub use crate::view::{
        Control, Deck, Frame, Grid, Group, Icon, Overlay, Region, RegionRole, Reveal, Scroll,
        Stack, Text,
    };
}
mod widgets;
pub mod calendar {
    pub use jiff::civil::{Date, Weekday};
    /// Today, where the person is. For `Calendar::today`, and for an app that keeps dates.
    pub fn today() -> Date {
        jiff::Zoned::now().date()
    }
}
pub use widgets::{
    ActionBar, Adaptive, Arrangement, BarCapsule, BatteryIcon, Button, Calendar, CheckButton,
    Children, ColorEditor, ColorEditorLabels, Column, ComboBox, ConstraintLayout, ControlArea,
    ControlRange, DeckPage, DrawingArea, DropDown, Entry, Expander, FlowBox, Frame, GlassGroup,
    Grid, Group, Image, Label, LevelBar, LevelRing, Link, ListBox, ListBoxOption, ListRow,
    ListView, MenuButton, MenuItem, MenuSeparator, NumberField, Overlay, PageDeck, Paned,
    PasswordEntry, Picture, PictureGrid, Placeholder, PopoverButton, ProgressBar, Revealer, Row,
    Scroll, SearchEntry, SegmentedControl, Separator, Shape, ShortcutHint, Slider, SliderEnd,
    SliderRange, Spacer, Spinner, Switch, Tab, TabCover, TabView, Table, TextView, TimeField,
    Widget, hand_over, prelude, text,
};
pub use window::{Window, WindowContent, WindowStyle};
mod window_appearance;
pub use window_appearance::{AppearanceRefresh, WindowAppearance};
mod host_view;
pub use host_view::requests::{Dispatched, OverlayRequest};
mod reader;
mod shell_surface;
pub use host_view::{
    Held, Host, HostView, Lifted, ListOpening, PopoverOpening, Routed, Takes, ViewGlass, ViewId,
    splice,
};
pub use shell_surface::{ShellSurface, Turned};
/// Placement and output selection for [`ShellSurfaceOptions::layer`].
pub mod layer {
    pub use nk_wayland::{
        BindFailure, Edges, KeyboardMode, OutputEvent, OutputId, OutputInfo, OutputWatch,
        ShellSurfaceLevel, ShellSurfaceOutput, ShellSurfacePlacement, ShellSurfaceSpec, outputs,
    };
}
mod shell_surface_loop;
pub use reader::ReaderRevision;
pub use shell_surface_loop::{ShellSurfaceModel, ShellSurfaceOptions, run_shell_surface};

#[cfg(test)]
mod tests;

pub use components::{ButtonAppearance, ComponentContext, Drawing, Part};

pub use components::{HostRequest, Hsv, RequestSink, Secret, Value};

#[cfg(test)]
mod editable_tests;
#[cfg(test)]
mod glass_group_tests;
#[cfg(test)]
mod host_dispatch_tests;

#[cfg(test)]
mod long_list_tests;

#[cfg(test)]
mod painted_tests;

#[cfg(test)]
mod calendar_tests;
#[cfg(test)]
mod combo_box_tests;
#[cfg(test)]
mod display_tests;
#[cfg(test)]
mod number_field_tests;
#[cfg(test)]
mod popover_tests;
#[cfg(test)]
mod structure_tests;
#[cfg(test)]
mod tabs_tests;
#[cfg(test)]
mod tooltip_tests;

#[cfg(test)]
mod picture_tests;

#[cfg(test)]
mod table_tests;

pub use components::FocusOutline;
pub use state::LayoutMetrics;
pub use tokens::{FocusStyle, focus_from};
