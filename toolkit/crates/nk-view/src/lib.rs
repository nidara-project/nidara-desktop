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
    CapacityInk, CapacityPart, MapLabels, MapMarker, MapPlace, MapShape, MapShapes, MapView,
};
pub use components::{
    DrawingAreaFrame, DrawingInput, ListSource, Painter, RowInfo, SortOrder, TableColumn, TableRow,
    TableSort, TableSource,
};
pub mod diagnostics;
pub mod transition;
pub use transition::{Transition, TransitionState, TransitionStyle};
pub mod bubble;
pub mod constraint;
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
mod window_loop;
pub use nk_wayland::{CloseRequest, CursorShape};
pub use window_loop::{ActivationRequest, WindowModel, WindowOptions, run_window};
mod transient;
pub use transient::{TransientGroup, TransientRequest};
mod state;
mod tokens;
mod view;

mod about_dialog;
mod color_dialog;
mod file_views;
mod font_dialog;
mod icon_grid;
#[cfg(feature = "ime-gates")]
pub mod ime_gate;
mod notification_card;
mod shortcuts_dialog;
mod tiles;
pub use nk_text::FontFace;
mod frame;
mod window;
pub use frame::{WindowChromeStyle, graded_panes};
mod sidebar_layout;
pub use sidebar_layout::{HeaderBar, Sidebar, SidebarLabels};
/// Level 3 (VIEW.md, "The levels"): ready-made assemblies built from the widgets, for the
/// kind of app or surface that wants one, never the shape every window must take. The
/// sidebar and its navigation, the standard dialogs, the file views, and the shell's cards,
/// tiles, icon grid and choosers.
pub mod assemblies {
    pub use crate::about_dialog::{About, AboutLabels};
    pub use crate::color_dialog::{ColorDialog, ColorDialogLabels};
    pub use crate::components::WindowEntry;
    pub use crate::file_views::{FileList, PathBar, PlacesSidebar};
    pub use crate::font_dialog::{FontChoice, FontDialog, FontDialogLabels, FontSize};
    pub use crate::icon_grid::{IconGridLayout, IconItem, icon_grid_layout};
    pub use crate::notification_card::{NotificationAction, NotificationCard};
    pub use crate::shortcuts_dialog::{
        Shortcut, ShortcutsDialog, ShortcutsDialogLabels, ShortcutsSection,
    };
    pub use crate::sidebar_layout::SidebarLayout;
    pub use crate::tiles::{SliderTile, Tile, TileAction, TileContent, TileSize};
    pub use crate::widgets::{TabOverview, WindowChooser};
    pub use crate::window::{
        Alert, AlertCountdown, Dialog, DialogAnswer, DialogButton, DialogContent, DialogUpdate,
    };
}
pub use host::{Glyphs, Type, TypeScale, Weight};
pub use layout::{Fitted, Placed, Rect, TextCache, What, first_line_centre};
pub use state::{
    Activated, Declaration, DeclaredPane, KeyInput, ScrollBy, Ticked, TooltipAt, ViewState,
};
pub use tokens::{
    BadgeStyle, Bezier, ButtonStyle, CheckStyle, DisclosureStyle, DropdownStyle, EntryStyle,
    FrameStyle, IconGridStyle, InkStyle, ListStyle, MapStyle, MenuStyle, Motion, NotificationStyle,
    PictureGridStyle, PictureStyle, PopoverStyle, Radii, Radius, SegmentStyle, ShortcutStyle,
    SliderStyle, Space, Spacing, SwatchStyle, SwitchStyle, TileStyle, Tokens, TooltipStyle,
    TriggerStyle, Washes, parse_color,
};
pub use view::{
    Align, Axis, Cell, Corner, FixedState, GlassKind, Ink, Justify, Key, Kind, Margin, Node,
    Notice, OverlayChild, Padding, Place, Role, Wash,
};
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
}
pub use widgets::{
    ActionBar, Adaptive, Arrangement, Avatar, Badge, Button, Calendar, CapacityBar, CheckButton,
    ColorEditor, ColorEditorLabels, ColorSwatches, Column, ComboBox, ConstraintLayout, ControlArea,
    ControlRange, CountBadge, Crop, DeckPage, DrawingArea, DropDown, EmptyState, Entry, Expander,
    FlowBox, FontButton, Frame, Grid, Group, Image, ImageCropper, InitialsAvatar, InlineFeedback,
    Label, LevelBar, Link, ListBox, ListBoxOption, ListRow, ListView, Map, MenuButton, MenuItem,
    MenuSeparator, NavigationPage, NavigationStack, NumberField, Overlay, PageDeck, Paned,
    PasswordEntry, Picture, PictureGrid, Placeholder, PopoverButton, ProgressBar,
    ProgressIndicator, Revealer, Row, Scroll, SearchEntry, Section, SegmentedControl, Separator,
    Shape, ShortcutHint, SidebarEntry, SidebarList, Slider, SliderEnd, SliderRange, Spacer,
    Spinner, Switch, Tab, TabButton, TabView, Table, TextView, TimeField, Toast, ToastOverlay,
    Widget, hand_over, prelude,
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
mod host_dispatch_tests;

#[cfg(test)]
mod long_list_tests;

#[cfg(test)]
mod map_tests;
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
mod tab_overview_tests;
#[cfg(test)]
mod tabs_tests;
#[cfg(test)]
mod tooltip_tests;
#[cfg(test)]
mod window_chooser_tests;

#[cfg(test)]
mod picture_tests;

#[cfg(test)]
mod table_tests;

pub use components::FocusOutline;
pub use state::LayoutMetrics;
pub use tokens::{FocusStyle, focus_from};
