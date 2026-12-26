// SPDX-License-Identifier: LGPL-3.0-or-later
//! Nidara's toolkit, as an app sees it: `nk::Button`, `nk::Row`, `nk::Window` (#1079).
//!
//! Every piece is a type named for what it is, GTK's name wherever GTK has the same piece, and
//! built one way: `new` with what it cannot do without, chained setters for the rest, and into
//! the tree with `.into()`. Start every file that builds an interface with
//! `use nk::prelude::*;`.
//!
//! ```
//! nk::actions! {
//!     enum Do { Save = "save" }
//! }
//! let page: nk::Node = nk::column![
//!     nk::text("Profile").style(nk::Type::Title2),
//!     nk::Button::new("save", "Save", Do::Save),
//! ]
//! .gap(nk::Space::S3)
//! .into();
//! ```
//!
//! Two layers live behind this one name (VIEW.md, "The toolkit and the library"): the toolkit
//! (`nk-view`: how each piece works, as GTK) and Nidara's library over it (`nk-library`: its own
//! pieces and assemblies, as libadwaita). The library uses the toolkit; the toolkit cannot name
//! the library, since it does not depend on it. An app chooses pieces from both and assembles
//! none by hand: what makes pieces (`nk_view::making`) is not here.
//!
//! What an app writes is named here, one by one: this list is the kit's promise
//! (`toolkit/STABILITY.md`), and adding to it is a decision. [`shell`] is outside it.
pub use nk_files as files;
pub use nk_library::{
    Avatar, Badge, CapacityBar, CapacityInk, CapacityPart, ColorSwatches, Crop, EmptyState,
    FilmStrip, FontButton, HeaderCapsule, ImageCropper, InlineFeedback, Map, MapLabels, MapMarker,
    MapPlace, MapShape, MapShapes, MapView, NavigationPage, NavigationStack, Section, SidebarEntry,
    SidebarLabels, SidebarList, SidebarWindow, TabButton, Toast, ToastOverlay,
};
pub use nk_platform::{
    file_chooser::{FileAnswer, FileQuestion},
    strings,
};
pub use nk_text::TextStyle;
pub use nk_view::{
    ActionBar, Activated, ActivationRequest, Adaptive, Align, AppAction, AppearanceRefresh,
    Arrangement, ArrangementItem, ArrangementProjection, AuxiliaryWindow, Axis, BatteryIcon,
    Bezier, Button, ButtonAppearance, Calendar, Cell, CheckButton, Children, CloseRequest,
    ColorEditor, ColorEditorLabels, Column, ComboBox, ConstraintLayout, ControlArea, ControlRange,
    Corner, CursorShape, DeckPage, DrawingArea, DrawingAreaFrame, DrawingInput, DropDown, Entry,
    Expander, FixedState, FlowBox, FontFace, Frame, GlassGroup, GlassKind, Glyphs, Grid, Group,
    HostRequest, Hsv, Image, Ink, Justify, Key, Label, LevelBar, LevelRing, Link, ListBox,
    ListBoxOption, ListRow, ListSource, ListView, Margin, MenuButton, MenuItem, MenuSeparator,
    Motion, Node, Notice, NumberField, Overlay, OverlayChild, OwnDialog, Padding, PageDeck,
    Painter, Paned, PasswordEntry, Picture, PictureGrid, Place, Placeholder, PopoverButton,
    PopoverMenuBar, ProgressBar, Radii, Radius, Rect, RequestSink, Revealer, Role, Row, RowInfo,
    Scroll, SearchEntry, Secret, SegmentedControl, Separator, Shape, ShortcutHint, Slider,
    SliderEnd, SliderRange, SortOrder, Space, Spacer, Spacing, Spinner, Switch, Tab, TabView,
    Table, TableColumn, TableRow, TableSort, TableSource, TextView, TimeField, Tokens, Transition,
    TransitionState, TransitionStyle, Type, TypeScale, TypeStyle, Value, Wash, Weight, Widget,
    Window, WindowAppearance, WindowChromeStyle, WindowContent, WindowDialog, WindowModel,
    WindowOptions, WindowShortcut, WindowStyle, actions, calendar, children, column, constraint,
    diagnostics, drag, menu, parse_color, row, run_window, text,
};

/// For a program that puts views on surfaces of its own: the desktop's shell and lock screen.
/// An app's window does all of this for it. Nothing here is promised to stay as it is.
pub mod shell {
    /// `nk::prelude`, and the measures of the desktop's own pieces.
    pub mod prelude {
        pub use crate::prelude::*;
        pub use nk_library::LibraryTokens;
    }
    pub use nk_library::assemblies::{
        DesktopChooser, DesktopEntry, IconChooser, IconEntry, IconGridLayout, IconItem,
        NotificationAction, NotificationCard, SliderTile, Tile, TileAction, TileContent, TileSize,
        WindowChooser, WindowEntry, icon_grid_layout,
    };
    pub use nk_library::{
        BadgeStyle, ChooserStyle, CountBadge, CropperStyle, HeaderBar, IconGridStyle, MapStyle,
        NoticeStyle, NotificationStyle, Sidebar, SidebarBand, SwatchStyle, TileStyle,
    };
    pub use nk_view::{
        BarCapsule, BarStyle, ButtonStyle, CheckStyle, ComponentContext, Declaration, DeclaredPane,
        DisclosureStyle, Dispatched, Drawing, DropdownStyle, EntryStyle, Fitted, FocusOutline,
        FocusStyle, FrameStyle, Held, Host, HostView, InkStyle, KeyInput, Kind, LayoutMetrics,
        LayoutTime, Lifted, ListOpening, ListStyle, MenuOutcome, MenuPlacement, MenuStyle,
        OverlayRequest, Part, PictureGridStyle, PictureStyle, Placed, Popover, PopoverOpening,
        PopoverOutcome, PopoverPlacement, PopoverStyle, PopupMenu, ReaderRevision, Routed,
        ScrollBy, ScrollbarStyle, SegmentStyle, Sheet, SheetStyle, ShellSurface, ShellSurfaceModel,
        ShellSurfaceOptions, ShortcutStyle, SliderStyle, SwitchStyle, TabCover, Takes, TextCache,
        Ticked, Tooltip, TooltipAt, TooltipStyle, TooltipTiming, TransientGroup, TransientRequest,
        TriggerStyle, Turned, ViewGlass, ViewId, ViewState, Washes, What, WindowLayout, beside,
        bubble, choose_from_list, first_line_centre, focus_from, graded_panes, hand_over, layer,
        node, run_shell_surface, splice,
    };
}
/// Ready-made assemblies, the library's, and the toolkit's dialogs.
pub mod assemblies {
    pub use nk_library::assemblies::{
        About, AboutLabels, ColorDialog, ColorDialogLabels, Document, DocumentContent,
        DocumentLabels, FileList, FontChoice, FontDialog, FontDialogLabels, FontSize, PathBar,
        PlacesSidebar, Shortcut, ShortcutsDialog, ShortcutsDialogLabels, ShortcutsSection,
        SidebarLayout, TabOverview,
    };
    pub use nk_view::dialogs::*;
}
/// Every piece's setters: `use nk::prelude::*;`.
pub mod prelude {
    pub use nk_library::SidebarWindow;
    pub use nk_view::prelude::*;
}
/// The rules of behaviour, tried on whole pages by the desktop's tests.
#[doc(hidden)]
pub use nk_view::audit;
#[cfg(feature = "ime-gates")]
#[doc(hidden)]
pub use nk_view::ime_gate;
/// Whether an app keeps the kit's rules: `nk::check_app!`.
pub use nk_view::{check, check_app};
/// The door for the crates that make pieces is closed to apps:
/// ```compile_fail
/// use nk::making::Make;
/// ```
/// and what a surface of one's own needs is not offered beside the pieces:
/// ```compile_fail
/// use nk::HostView;
/// ```
#[doc(hidden)]
pub mod closed {}
