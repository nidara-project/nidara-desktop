// SPDX-License-Identifier: LGPL-3.0-or-later
//! nk-view: the kit's one way to build an interface, for applications and the shell alike
//! (`toolkit/VIEW.md`, #1048, §13 #1079). A window or surface builds a `Node` tree from its
//! model; `ViewState` lays it out from the spacing tokens,
//! derives hover, press and focus, and gives back what Hyalo draws (a pane per card and its
//! state regions), the semantics, and the content paint. The surface keeps only its model
//! and what an `Activated` means.
pub mod components;
pub use components::{ArrangementItem, ArrangementProjection};
pub use components::{
    ListSource, Painter, RowInfo, SlotFrame, SortOrder, TableColumn, TableRow, TableSort,
    TableSource, WindowEntry,
};
pub mod appear;
pub mod diagnostics;
pub use appear::{Appear, Look as AppearLook, Style as AppearStyle};
pub mod bubble;
mod host;
mod layout;
mod motion;
mod popover;
pub use popover::{Popover, PopoverOutcome, PopoverPlacement};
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
mod window_loop;
pub use window_loop::{ActivationRequest, WindowModel, WindowOptions, run_window};
mod transient;
pub use transient::{TransientGroup, TransientRequest};
mod state;
mod tokens;
mod view;

mod file_views;
pub use file_views::{FileList, PathBar, PlacesSidebar};
mod tiles;
pub use tiles::{SliderTile, Tile, TileAction, TileContent, TileSize};
mod icon_grid;
mod notification_card;
pub use icon_grid::{IconItem, PanelLayout, panel_layout};
pub use notification_card::{NotificationAction, NotificationCard};
mod font_dialog;
#[cfg(feature = "ime-gates")]
pub mod ime_gate;
mod shortcuts_dialog;
pub use font_dialog::{FontChoice, FontDialog, FontDialogLabels, FontSize};
pub use nk_text::FontFace;
pub use shortcuts_dialog::{Shortcut, ShortcutsDialog, ShortcutsDialogLabels, ShortcutsSection};
mod frame;
mod window;
pub use frame::{FrameStyle, graded_panes};
mod sidebar_layout;
pub use sidebar_layout::{BACK, Band, FORWARD, SIDEBAR, Sidebar, SidebarLabels};
/// Ready-made layouts built from toolkit widgets.
pub mod assemblies {
    pub use crate::sidebar_layout::SidebarLayout;
}
pub use host::{Glyphs, Type, TypeScale, Weight};
pub use layout::{Fitted, Placed, Rect, TextCache, What, first_line_centre};
pub use state::{
    Activated, BUDGET, Frame, FramePane, KeyInput, ScrollBy, Ticked, TooltipAt, ViewState,
};
pub use tokens::{
    BadgeStyle, Bezier, ButtonStyle, CheckStyle, DisclosureStyle, DropdownStyle, EntryStyle,
    IconGridStyle, ListStyle, Look, MenuStyle, Motion, NotificationStyle, PictureGridStyle,
    PictureStyle, PopoverStyle, Radii, Radius, SegmentStyle, ShortcutStyle, SliderStyle, Space,
    Spacing, SwatchStyle, SwitchStyle, TileStyle, Tokens, TooltipStyle, TriggerStyle, Washes,
    badge_from, button_from, check_from, disclosure_from, dropdown_from, entry_from,
    icon_grid_from, list_from, notification_from, parse_color, picture_from, popover_from,
    scrollbar_from, segmented_from, shortcut_from, slider_from, swatch_from, switch_from,
    tile_from, tooltip_from,
};
pub use view::{
    Align, Axis, Cell, Corner, Ink, Justify, Key, Kind, Layer, Margin, Node, Notice, Padding,
    Place, Role, Shown, Wash,
};
/// What a node holds, by kind: for code that reads a built tree (tests, semantics), never for
/// building one.
pub mod node {
    pub use crate::view::{
        Control, Deck, Grid, Group, Icon, Overlay, Pane, Reveal, Scroll, Stack, Text,
    };
}
mod widgets;
pub use widgets::{
    Adaptive, Arrangement, Avatar, Badge, Button, CheckButton, Column, Crop, DeckPage, DropDown,
    EmptyState, Entry, Expander, Field, FieldState, FontButton, Grid, Group, Image, ImageCropper,
    Label, ListBox, ListBoxOption, ListRow, ListView, MenuButton, MenuItem, MenuSeparator, NavPage,
    NavigationStack, Overlay, PageDeck, Pane, PasswordEntry, Picture, PictureGrid, Placeholder,
    PopoverButton, Revealer, Row, Scroll, SearchEntry, Segmented, ShortcutHint, SidebarEntry,
    SidebarList, Slider, SliderEnd, SliderRange, Slot, Spacer, Spinner, Swatches, Switch, Tab,
    TabButton, TabOverview, TabView, Table, TimeField, Toast, ToastOverlay, Widget, WindowChooser,
    prelude,
};
pub use window::{
    Alert, AlertCountdown, CONTENT, Dialog, DialogAnswer, DialogButton, DialogContent,
    DialogUpdate, Window, WindowContent, WindowLook,
};
mod window_appearance;
pub use window_appearance::{AppearanceRefresh, WindowAppearance};
mod host_view;
pub use host_view::{Host, HostView, Lifted, Takes, ViewGlass, ViewId, splice};

#[cfg(test)]
mod tests;

pub use components::{ButtonAppearance, ComponentLook, Drawing, Part};

pub use components::{HostRequest, RequestSink, Secret, Value};

#[cfg(test)]
mod editable_tests;

#[cfg(test)]
mod long_list_tests;

#[cfg(test)]
mod painted_tests;

#[cfg(test)]
mod popover_tests;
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
