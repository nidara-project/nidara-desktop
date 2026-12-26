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
    Avatar, Badge, CapacityBar, ColorSwatches, EmptyState, FilmStrip, FontButton, HeaderCapsule,
    ImageCropper, InlineFeedback, Map, NavigationPage, NavigationStack, Section, SidebarEntry,
    SidebarList, Toast, ToastOverlay,
};

/// The desktop's own words in the session's language, each by its key, with the English to use
/// where the desktop's data cannot be read.
pub(crate) fn system_words() -> impl Fn(&str, &str) -> String {
    use nk_platform::exports::Exports;
    let exports = Exports::load(&Exports::root()).ok();
    move |key, english| {
        let text = exports.as_ref().and_then(|e| e.text(key).ok());
        text.unwrap_or(english).to_owned()
    }
}

/// Ready-made assemblies, for the kind of app or surface that wants one, never the shape every
/// window must take: the sidebar and its navigation, the standard dialogs, the file views, and
/// the shell's cards, tiles, icon grid and choosers.
pub mod assemblies {
    pub use crate::about_dialog::{About, AboutLabels};
    pub use crate::color_dialog::{ColorDialog, ColorDialogLabels};
    pub use crate::components::{DesktopEntry, IconEntry, WindowEntry};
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
    pub use crate::widgets::{DesktopChooser, IconChooser, WindowChooser};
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
