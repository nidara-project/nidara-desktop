// SPDX-License-Identifier: LGPL-3.0-or-later
//! Nidara's library, over the toolkit (`nk-view`), as libadwaita is over GTK: the pieces that
//! carry Nidara's look and the ready-made assemblies (VIEW.md, "The toolkit and the library").
//! It uses the toolkit; the toolkit cannot name it.
mod components;
mod style;
mod widgets;

mod about_dialog;
mod color_dialog;
mod document;
mod file_views;
mod font_dialog;
mod icon_grid;
mod notification_card;
mod shortcuts_dialog;
mod sidebar_layout;
mod tab_overview;
mod tiles;

pub use components::{
    CapacityInk, CapacityPart, CountBadge, Crop, MapLabels, MapMarker, MapPlace, MapShape,
    MapShapes, MapView,
};
pub use sidebar_layout::{HeaderBar, Sidebar, SidebarBand, SidebarLabels, SidebarWindow};
pub use style::{
    BadgeStyle, ChooserStyle, CropperStyle, IconGridStyle, LibraryTokens, MapStyle, NoticeStyle,
    NotificationStyle, SwatchStyle, TileStyle,
};
pub use tab_overview::TabButton;
pub use widgets::{
    Avatar, Badge, CapacityBar, ColorSwatches, EmptyState, FontButton, ImageCropper,
    InlineFeedback, Map, NavigationPage, NavigationStack, Section, SidebarEntry, SidebarList,
    Toast, ToastOverlay,
};

/// Ready-made assemblies, for the kind of app or surface that wants one, never the shape every
/// window must take: the sidebar and its navigation, the standard dialogs, the file views, and
/// the shell's cards, tiles, icon grid and choosers.
pub mod assemblies {
    pub use crate::about_dialog::{About, AboutLabels};
    pub use crate::color_dialog::{ColorDialog, ColorDialogLabels};
    pub use crate::components::WindowEntry;
    pub use crate::document::{Document, DocumentContent, DocumentLabels};
    pub use crate::file_views::{FileList, PathBar, PlacesSidebar};
    pub use crate::font_dialog::{FontChoice, FontDialog, FontDialogLabels, FontSize};
    pub use crate::icon_grid::{IconGridLayout, IconItem, icon_grid_layout};
    pub use crate::notification_card::{NotificationAction, NotificationCard};
    pub use crate::shortcuts_dialog::{
        Shortcut, ShortcutsDialog, ShortcutsDialogLabels, ShortcutsSection,
    };
    pub use crate::sidebar_layout::SidebarLayout;
    pub use crate::tab_overview::TabOverview;
    pub use crate::tiles::{SliderTile, Tile, TileAction, TileContent, TileSize};
    pub use crate::widgets::WindowChooser;
}

#[cfg(test)]
mod display_tests;
#[cfg(test)]
mod map_tests;
#[cfg(test)]
mod tab_overview_tests;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod window_chooser_tests;
#[cfg(test)]
mod window_tests;
