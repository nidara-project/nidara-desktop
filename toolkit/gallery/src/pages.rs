// SPDX-License-Identifier: LGPL-3.0-or-later
//! The gallery's view (VIEW.md §13.3): a sidebar of pages and the current page, every piece
//! of it a kit node. A page shows one component in each of its states side by side, with
//! the catalogue entries it answers and their GTK and AppKit equivalents.
use nk::shell::DropdownStyle;
use nk::shell::prelude::*;
use nk::{
    Align, Cell, Corner, FixedState, Ink, Justify, Node, Padding, Radius, Role, Space, Type,
    TypeScale, Weight,
};
use serde::Deserialize;

#[derive(Clone, Debug, Deserialize)]
pub struct Catalogue {
    pub groups: Vec<Group>,
}
#[derive(Clone, Debug, Deserialize)]
pub struct Group {
    pub name: String,
    pub items: Vec<Item>,
}
#[derive(Clone, Debug, Deserialize)]
pub struct Item {
    pub name: String,
    pub gtk: String,
    pub appkit: String,
    /// What SwiftUI calls it; required, so the map cannot fall behind the catalogue.
    pub swiftui: String,
    pub status: String,
    #[serde(default)]
    pub users: String,
    #[serde(default)]
    pub page: Option<String>,
    /// The kit's types that build it (`nk::Button`…), shown on its page.
    #[serde(default)]
    pub nk: Vec<String>,
}

impl Catalogue {
    pub fn load() -> Result<Self, String> {
        serde_json::from_str(include_str!("../catalogue.json")).map_err(|e| e.to_string())
    }
    fn on_page(&self, page: &str) -> Vec<&Item> {
        self.groups
            .iter()
            .flat_map(|g| &g.items)
            .filter(|i| i.page.as_deref() == Some(page))
            .collect()
    }
}

/// What a status means, as the status page says it.
fn status_text(s: &str) -> &'static str {
    match s {
        "view" => "In the kit",
        "hand" => "By hand",
        _ => "Missing",
    }
}

/// Each page: its id (what the check and `--page` name), its title and its glyph.
pub const PAGES: [(&str, &str, &str); 56] = [
    // Overview
    ("status", "Status", "nd-emblem-default"),
    // Materials
    ("glass", "Glass and frames", "nd-preferences-desktop-theme"),
    ("text", "Text", "nd-clipboard-list"),
    ("icons", "Icons", "nd-globe"),
    ("focus", "Focus", "nd-input-keyboard"),
    // Toolkit: controls
    ("button", "Button", "nd-hand"),
    ("switch", "Switch", "nd-light-mode"),
    ("check", "Checkbox and radio", "nd-preferences-desktop"),
    ("segmented", "Segmented control", "nd-view-grid"),
    ("slider", "Slider", "nd-display-brightness"),
    ("dropdown", "Dropdown", "nd-pan-down"),
    ("menu", "Menu", "nd-clipboard-list"),
    ("drag", "Drag and drop", "nd-hand"),
    ("color", "Colour editor", "nd-view-grid"),
    // Toolkit: writing
    ("entry", "Text field", "nd-input-keyboard"),
    ("search", "Search", "nd-system-search"),
    ("editor", "Text editor", "nd-input-keyboard"),
    ("time", "Time field", "nd-preferences-system-time"),
    // Toolkit: content
    ("row", "List row", "nd-preferences-system"),
    ("list", "Long list", "nd-clipboard-list"),
    ("table", "Table and tree", "nd-clipboard-list"),
    ("disclosure", "Disclosure", "nd-pan-end"),
    ("pictures", "Pictures", "nd-preferences-desktop-wallpaper"),
    (
        "drawing",
        "Drawing and marks",
        "nd-preferences-desktop-theme",
    ),
    ("arrangement", "Arrangement", "nd-video-display"),
    ("waiting", "Progress", "nd-preferences-system-time"),
    // Toolkit: structure
    ("window", "Window", "nd-view-grid"),
    ("layout", "Layout", "nd-dock"),
    ("grid", "Grid", "nd-control-center"),
    ("scroll", "Scroll", "nd-pan-down"),
    ("overlay", "Overlay", "nd-sidebar-show"),
    ("constraints", "Constraint layout", "nd-view-grid"),
    ("adaptive", "Adaptive layout", "nd-view-grid"),
    ("reveal", "Reveal", "nd-pan-end"),
    ("deck", "Page deck", "nd-view-grid"),
    ("tabs", "Tabs", "nd-folder"),
    ("popovers", "Popovers", "nd-audio-volume-high"),
    ("tooltips", "Tooltips", "nd-dialog-information"),
    // Library
    ("sidebar", "Sidebar and header", "nd-sidebar-show"),
    ("dialog", "Dialog and alert", "nd-dialog-information"),
    ("system-dialog", "System dialogs", "nd-dialog-information"),
    ("sections", "Section", "nd-preferences-system"),
    ("people", "People and photos", "nd-avatar-default"),
    ("messages", "Messages", "nd-notifications"),
    ("facts", "Badges and capacity", "nd-drive-harddisk"),
    ("swatches", "Colour swatches", "nd-view-grid"),
    ("map", "Map", "nd-globe"),
    ("navigation", "Navigation stack", "nd-pan-end"),
    ("files", "Files", "nd-folder"),
    ("shortcuts", "Shortcuts dialog", "nd-input-keyboard"),
    // Shell
    ("tile", "Control Center tiles", "nd-control-center"),
    ("notification", "Notification card", "nd-notifications"),
    ("icongrid", "App icon", "nd-view-grid"),
    ("chooser", "Window chooser", "nd-view-grid"),
    // Apps
    ("plain-notes", "Plain notes", "nd-clipboard-list"),
    ("hipstapaper", "Hipstapaper", "nd-clipboard-list"),
];

/// The layers of the desktop, each with its first page in `PAGES`: what the glass, the type and
/// the glyphs are; the toolkit, which any application could use; the library
/// (`nk::assemblies`), what Nidara's windows are put together from; the shell's own pieces; and
/// whole applications. A component has one page, in its layer (`each_piece_is_in_its_layer`).
pub const LAYERS: [(&str, &str); 9] = [
    ("Overview", "status"),
    ("Materials", "glass"),
    ("Toolkit: controls", "button"),
    ("Toolkit: writing", "entry"),
    ("Toolkit: content", "row"),
    ("Toolkit: structure", "window"),
    ("Library", "sidebar"),
    ("Shell", "tile"),
    ("Apps", "plain-notes"),
];

/// The layer a page is in.
pub fn layer(page: usize) -> usize {
    LAYERS
        .iter()
        .rposition(|(_, first)| PAGES[..=page].iter().any(|(id, _, _)| id == first))
        .unwrap_or(0)
}

/// What the view is built from: the page, and what the live samples hold.
pub struct Model {
    pub page: usize,
    /// The pages' code, unfolded, and whether this page's was copied.
    pub code_open: bool,
    pub code_copied: bool,
    pub switch: bool,
    pub check: bool,
    /// The slider row's sample (Brightness).
    pub bright: f64,
    /// The activatable rows' samples: a page opened, a setting flipped by its whole row.
    pub opened: u32,
    pub row_on: bool,
    pub profile: usize,
    /// The radio group's choice.
    pub choice: usize,
    /// The live dropdown's choice.
    pub speed: usize,
    /// The menu button's last command, and the row it keeps ticked.
    pub command: Option<usize>,
    pub menu_action: &'static str,
    pub menu_details: bool,
    /// In which box each thing of the drag page is.
    pub boxed: [Option<usize>; 3],
    pub long_title: bool,
    pub menu_compact: bool,
    /// The group of glass: what its capsule shows, and whether its buttons are away.
    pub shows: usize,
    pub shows_alone: bool,
    /// The toggles menu's rows that are on.
    pub toggles: Vec<usize>,
    /// The live segmented choice's.
    pub size: usize,
    /// The page deck's page on show.
    pub deck: usize,
    /// The page deck sample's field, on its first page.
    pub deck_note: String,
    /// The navigation stack sample's path, bottom first: "home", then folders pushed over it.
    pub nav_path: Vec<String>,
    /// The status page's empty state is loading.
    pub status_loading: bool,
    /// The toast on show on the status page, by its number, and how many were shown.
    pub toast: Option<usize>,
    pub toasts: usize,
    /// What the last toast's Undo did.
    pub toast_note: String,
    /// The table page's bookmarks and folders.
    pub tables: crate::table_page::Tables,
    /// The drawing page's week: 0 this one, 1 the one before.
    pub drawing_week: usize,
    pub map: crate::map_page::Maps,
    /// The tabs page's open folders.
    pub tabs: crate::tabs_page::Tabs,
    /// The window chooser page's last choice.
    pub chooser: crate::chooser_page::Chooser,
    pub popovers: crate::popover_page::Popovers,
    pub accent: usize,
    pub toggle: bool,
    pub presses: u32,
    pub slider: f64,
    pub tile: f64,
    pub open: bool,
    pub expanded: bool,
    pub entry: String,
    pub note: String,
    pub search: String,
    /// The suggestions sample: what is typed, and the city last chosen from its list.
    pub city: String,
    pub date: nk::calendar::Date,
    /// The time field sample, "HH:MM".
    pub time: String,
    /// The number field's sample.
    pub copies: f64,
    /// The split view sample's start pane, in logical pixels.
    pub split: f64,
    /// The combo box sample's text.
    pub font_name: String,
    pub arrangement_selected: usize,
    pub arrangement_offsets: [(f64, f64); 2],
    pub arrangement_preview: (f64, f64),
    pub city_chosen: Option<usize>,
    pub submitted: u32,
    pub selected_row: usize,
    pub list_opened: u32,
    pub files: crate::files::Browser,
    pub font: nk::assemblies::FontChoice,
    /// The colour the ColorSwatches page's editor and colour dialog hold.
    pub color: nk::Hsv,
    /// The entry chosen in the Window page's sample sidebar.
    pub window_side: String,
    /// What the sample sidebar's search field holds.
    pub window_search: String,
    pub modal_answers: u32,
    /// How many times the shortcuts dialog was closed.
    pub shortcuts_closed: usize,
    pub modal_result: String,
    /// The image cropper's square of the sample photo.
    pub crop: nk::Crop,
    /// The live picture grid's choice.
    pub picture: Option<usize>,
    /// The film strip's chosen picture.
    pub film: usize,
}
impl Default for Model {
    fn default() -> Self {
        Self {
            page: 0,
            switch: true,
            check: false,
            bright: 70.,
            opened: 0,
            row_on: false,
            profile: 1,
            choice: 1,
            speed: 1,
            command: None,
            menu_action: "No command chosen",
            menu_details: false,
            boxed: [None; 3],
            long_title:false,
            menu_compact: false,
            shows: 0,
            shows_alone: false,
            toggles: Vec::new(),
            size: 1,
            deck: 0,
            deck_note: String::new(),
            nav_path: vec!["home".into()],
            status_loading: false,
            toast: None,
            toasts: 0,
            toast_note: String::new(),
            tables: Default::default(),
            drawing_week: 0,
            map: Default::default(),
            tabs: Default::default(),
            chooser: Default::default(),
            popovers: Default::default(),
            accent: 0,
            toggle: false,
            presses: 0,
            code_open: false,
            code_copied: false,
            slider: 40.,
            tile: 60.,
            open: false,
            expanded: false,
            entry: "Nidara".into(),
            note: "Field notes\n\nThe footpath turns east at the old bridge. Follow the river until you reach the orchard.\n\nOn the way back\nLook for the heron beside the reeds.".into(),
            search: String::new(),
            city: String::new(),
            date: nk::calendar::Date::new(2024, 2, 29).unwrap(),
            time: "22:30".into(),
            copies: 3.,
            split: 180.,
            font_name: "Inter".into(),
            arrangement_selected: 0,
            arrangement_offsets: [(0., 0.); 2],
            arrangement_preview: (0., 0.),
            city_chosen: None,
            submitted: 0,
            selected_row: 0,
            list_opened: 0,
            files: crate::files::Browser::default(),
            font: nk::assemblies::FontChoice::new(
                "Inter Variable",
                nk::assemblies::FontSize::Points(11.),
            ),
            color: nk::Hsv::from_rgb([0x00, 0x88, 0xff]),
            window_side: "home".into(),
            window_search: String::new(),
            modal_answers: 0,
            shortcuts_closed: 0,
            modal_result: "Nothing answered".into(),
            crop: nk::Crop::whole(PHOTO),
            picture: Some(0),
            film: 0,
        }
    }
}

/// The kit's measures a page needs besides its type: the slider's.
pub struct Measures<'a> {
    pub look: &'a nk::WindowStyle,
    pub dropdown: &'a DropdownStyle,
    pub tile: &'a nk::shell::TileStyle,
    pub notification: &'a nk::shell::NotificationStyle,
    pub icon_grid: &'a nk::shell::IconGridStyle,
    pub picture: &'a nk::shell::PictureStyle,
    pub colors: &'a [(String, nk_render::Color)],
    pub content_width: f64,
    pub row_height: f64,
    pub list_window: Option<(f64, f64)>,
    pub disabled_list_window: Option<(f64, f64)>,
    pub files_window: Option<(f64, f64)>,
    pub bookmarks_window: Option<(f64, f64)>,
    pub folders_window: Option<(f64, f64)>,
}

pub fn view(m: &Model, cat: &Catalogue, t: &TypeScale, k: &Measures) -> View {
    let entry = |(i, (id, title, glyph)): (usize, &(&str, &str, &str))| {
        nk::SidebarEntry::new(format!("nav/{id}"), *title, *glyph, format!("page:{id}"))
            .selected(m.page == i)
    };
    // The kit's sidebar, a section for each layer; the window's frame puts it in its glass.
    let sidebar = LAYERS.iter().enumerate().fold(
        nk::SidebarList::new("side/pages"),
        |list, (at, (name, _))| {
            let pages = PAGES.iter().enumerate().filter(|(i, _)| layer(*i) == at);
            list.section(*name, pages.map(entry))
        },
    );
    let (id, title, _) = PAGES[m.page.min(PAGES.len() - 1)];
    let mut body: Vec<Node> = header(id, cat).into_iter().collect();
    let pieces = page_types(&cat.on_page(id));
    body.extend(crate::code::section(
        id,
        &pieces,
        m.code_open,
        m.code_copied,
        t,
    ));
    body.extend(page(id, m, cat, t, k));
    body.extend(elsewhere(id, cat, t));
    let content = nk::Column::new(format!("page/{id}"), body)
        .gap(Space::S5)
        .padding(Padding {
            top: None,
            right: Some(Space::S6),
            bottom: Some(Space::S6),
            left: Some(Space::S6),
        });
    let content = if id == "row" {
        content.centered_width(k.content_width)
    } else {
        content
    };
    View {
        sidebar: sidebar.into(),
        content: content.into(),
        title,
    }
}

/// What the window's frame is given: its sidebar, its content and the band's title.
pub struct View {
    pub sidebar: Node,
    pub content: Node,
    pub title: &'static str,
}

// Several rows can describe different capabilities of the same host.
// Show each type once, in catalogue order, even when its rows are apart.
fn page_types<'a>(items: &[&'a Item]) -> Vec<&'a str> {
    let mut seen = std::collections::BTreeSet::new();
    items
        .iter()
        .flat_map(|i| &i.nk)
        .map(String::as_str)
        .filter(|name| seen.insert(*name))
        .collect()
}

/// The kit's types a page shows, at its head; its title is the band's.
fn header(id: &str, cat: &Catalogue) -> Option<Node> {
    let types = page_types(&cat.on_page(id)).join(", ");
    (!types.is_empty()).then(|| {
        nk::Label::new("head/nk", types)
            .style((Type::Body, Weight::Semibold))
            .ink(Ink::Secondary)
            .wrap()
            .into()
    })
}

/// What each component of the page is called in other toolkits, at its foot.
fn elsewhere(id: &str, cat: &Catalogue, t: &TypeScale) -> Option<Node> {
    let items = cat.on_page(id);
    let rows = items
        .iter()
        .enumerate()
        .map(|(n, i)| {
            let names = format!(
                "GTK: {} · AppKit: {} · SwiftUI: {}",
                i.gtk, i.appkit, i.swiftui
            );
            nk::ListRow::new(format!("else/{n}"), &i.name)
                .subtitle(names)
                .into()
        })
        .collect::<Vec<_>>();
    (!rows.is_empty()).then(|| {
        section(
            "elsewhere",
            "In other toolkits",
            t,
            nk::Column::new("else/rows", rows).into(),
        )
    })
}

/// One labelled section, as Settings' groups: the caption over a card on the window's
/// background (not glass: glass is for what lies over content), holding what it shows.
pub(crate) fn section(key: &str, caption: &str, _: &TypeScale, child: Node) -> Node {
    rows_section(
        key,
        caption,
        nk::Column::new(format!("s/{key}/col"), vec![child])
            .padding(Padding::all(Space::S4))
            .into(),
    )
    .into()
}

/// A section whose rows reach the edges of its card, as an app's do.
fn rows_section(key: &str, caption: &str, rows: Node) -> nk::Section {
    nk::Section::new(
        format!("s/{key}"),
        caption,
        nk::Group::new(format!("s/{key}/card"), rows),
    )
}

/// A section holding samples one under the other.
fn samples(key: &str, title: &str, t: &TypeScale, nodes: Vec<Node>) -> Node {
    section(
        &format!("{key}-samples"),
        title,
        t,
        nk::Column::new(format!("{key}/samples"), nodes)
            .gap(Space::S3)
            .into(),
    )
}

/// `samples` in a glass panel over a picture, as a panel of the desktop holds them.
pub fn on_glass(
    page: &str,
    t: &TypeScale,
    samples: impl Fn(&dyn Fn(&str) -> String) -> Vec<Node>,
) -> Node {
    on_tall_glass(page, 120., t, samples)
}

/// `on_glass` with room behind for samples taller than a control.
fn on_tall_glass(
    page: &str,
    height: f64,
    t: &TypeScale,
    samples: impl Fn(&dyn Fn(&str) -> String) -> Vec<Node>,
) -> Node {
    let key = format!("{page}/glass");
    let content = samples(&|id| format!("{key}/{id}"));
    let row = nk::Row::new(format!("{key}/row"), content)
        .gap(Space::S5)
        .align(Align::Center)
        .padding(Padding::all(Space::S5));
    let panel = nk::Frame::new(format!("{key}/panel"), Corner::Token(Radius::Lg), row).glass();
    section(
        &format!("{page}-glass"),
        "In a glass panel",
        t,
        over_picture(&key, (760., height), panel.into()),
    )
}

/// Glass is seen by what is behind it: its samples lie over a picture of this size.
fn over_picture(key: &str, size: (f64, f64), child: Node) -> Node {
    nk::Overlay::new(
        format!("{key}/over"),
        nk::Picture::new(format!("{key}/behind"), PHOTO_ID, "A landscape", size),
    )
    .layer(Align::Center, Align::Center, Padding::default(), child)
    .into()
}

/// A sample with its state named under it.
fn sample(key: &str, label: &str, child: Node) -> Node {
    nk::Column::new(
        format!("{key}/sample"),
        vec![
            child,
            nk::Label::new(format!("{key}/caption"), label)
                .style(Type::Caption)
                .ink(Ink::Dim)
                .into(),
        ],
    )
    .gap(Space::S2)
    .align(Align::Center)
    .into()
}

fn row(key: &str, children: Vec<Node>) -> Node {
    nk::Row::new(key, children)
        .gap(Space::S5)
        .align(Align::Center)
        .into()
}

fn page(id: &str, m: &Model, cat: &Catalogue, t: &TypeScale, k: &Measures) -> Vec<Node> {
    match id {
        "status" => status(cat),
        "window" => window(t),
        "sidebar" => sidebar(m, t, k.look),
        "button" => buttons(m, t),
        "switch" => switches(m, t),
        "check" => checks(m, t),
        "dropdown" => dropdowns(m, t, k.dropdown),
        "menu" => menus(m, t, k.dropdown),
        "drag" => dragging(m, t),
        "segmented" => segmenteds(m, t),
        "swatches" => swatches(m, t, k.colors),
        "row" => rows(m, t),
        "slider" => sliders(m, t),
        "glass" => glass(m, t),
        "text" => {
            let mut nodes = text(t);
            nodes.push(crate::shortcut_page::hints(t));
            nodes.push(on_glass("t-inks", t, |k| {
                INKS.iter()
                    .map(|(ink, n)| nk::Label::new(k(n), *n).ink(*ink).into())
                    .collect()
            }));
            nodes.push(on_glass("sc", t, |k| {
                vec![
                    nk::ShortcutHint::new(k("one"), "<Control>n").into(),
                    nk::ShortcutHint::new(k("two"), "<Control>plus <Control>equal").into(),
                ]
            }));
            nodes
        }
        "icons" => icons(t),
        "people" => people(m, t),
        "messages" => messages(m, t),
        "facts" => facts(t),
        "sections" => sections(t),
        "color" => color_editor(m, t),
        "pictures" => pictures(m, t, k.picture),
        "layout" => layout(m, t),
        "scroll" => scroll(),
        "overlay" => vec![samples("o", "Layers over a base", t, overlay())],
        "constraints" => vec![samples(
            "rel",
            "A title between two buttons",
            t,
            constraints(m),
        )],
        "grid" => vec![samples("gr", "Cells and what spans them", t, grid(k.tile))],
        "tile" => tiles(m, t, k.tile),
        "notification" => notifications(m, t, k),
        "icongrid" => icon_items(m, t, k.icon_grid),
        "reveal" => vec![samples("r", "Try it: open and close", t, reveal(m))],
        "disclosure" => disclosures(m, t),
        "deck" => deck(m, t),
        "navigation" => navigation(m, t),
        "waiting" => progress(t),
        "adaptive" => adaptive_page(t),
        "editor" => vec![
            section(
                "editor-live",
                "Edit the note. Enter adds a line. Ctrl and the up or down arrow move between paragraphs.",
                t,
                nk::Column::new(
                    "editor/content",
                    vec![
                        nk::TextView::new("editor/note", "Note", "note-edit", &m.note)
                            .height(240.)
                            .into(),
                        nk::Label::new(
                            "editor/count",
                            format!("{} words", m.note.split_whitespace().count()),
                        )
                        .style(Type::Caption)
                        .ink(nk::Ink::Dim)
                        .into(),
                    ],
                )
                .gap(Space::S2)
                .into(),
            ),
            section(
                "editor-disabled",
                "Disabled",
                t,
                nk::TextView::new(
                    "editor/example",
                    "Example",
                    "noop",
                    "This note is locked.\nIts text is still available to readers.",
                )
                .enabled(false)
                .into(),
            ),
        ],
        "entry" => {
            let mut nodes = entries(m, t);
            nodes.push(section("e-passwords", "Password", t, passwords()));
            nodes.extend(numbers(m, t));
            nodes
        }
        "search" => search_field(m, t),
        "time" => time_field(m, t),
        "arrangement" => vec![samples(
            "arr",
            "Try it: drag a display, or choose it and use the arrows",
            t,
            arrangement(m),
        )],
        "list" => long_list(m, t, k),
        "focus" => focus_page(t, k),
        "dialog" => dialogs(m, t),
        "system-dialog" => system_dialogs(m, t),
        "files" => m.files.view(t, k.row_height, k.files_window),
        "plain-notes" => crate::plain_notes::gallery(),
        "hipstapaper" => crate::hipstapaper::gallery(),
        "table" => crate::table_page::page(
            &m.tables,
            t,
            k.row_height,
            (k.bookmarks_window, k.folders_window),
        ),
        "map" => crate::map_page::page(&m.map, t),
        "drawing" => {
            let mut nodes = crate::drawing_page::page(m.drawing_week, t);
            nodes.push(crate::chooser_page::marks_section(t));
            nodes
        }
        "tabs" => crate::tabs_page::page(&m.tabs, t),
        "chooser" => crate::chooser_page::page(&m.chooser, t),
        "tooltips" => crate::tooltip_page::page(t),
        "popovers" => crate::popover_page::page(&m.popovers, t),
        "shortcuts" => crate::shortcut_page::page(t, m.shortcuts_closed),
        _ => vec![],
    }
}

/// The window itself: this gallery is an `nk::Window`.
fn window(t: &TypeScale) -> Vec<Node> {
    let body = || t.style(Type::Body, Weight::Regular);
    vec![
        section(
            "win-this",
            "This window",
            t,
            nk::Label::new(
                "win/this",
                "This gallery is an nk::Window: the title band (the sidebar button, back and \
                 forward, the page's title), the content scrolling under it, and Hyalo's \
                 window controls.",
            )
            .style(body())
            .lines(4)
            .into(),
        ),
        section(
            "win-inspector",
            "A page inspector that follows this window as you navigate",
            t,
            nk::Row::new(
                "win/inspector",
                vec![
                    nk::Button::new("win/open-inspector", "Open inspector", "inspector-open")
                        .into(),
                    nk::Button::new("win/close-inspector", "Close inspector", "inspector-close")
                        .into(),
                ],
            )
            .gap(Space::S2)
            .into(),
        ),
        section(
            "win-one",
            "A window of one page (no sidebar, no back and forward), as the display selector is",
            t,
            nk::Button::new("win/one", "Open a window of one page", "one-page-open").into(),
        ),
        section(
            "win-layer",
            "A panel on a layer surface, above the windows, as the shell's panels are",
            t,
            nk::Button::new("win/layer", "Open a layer panel", "layer-panel-open").into(),
        ),
    ]
}

/// The sidebar of a window of pages: this gallery's own, and one on its own as any app would
/// place it.
fn sidebar(m: &Model, t: &TypeScale, look: &nk::WindowStyle) -> Vec<Node> {
    let body = || t.style(Type::Body, Weight::Regular);
    let entry = |id: &str, title: &str, glyph: &str, on: bool| {
        nk::SidebarEntry::new(
            format!("win/side/{id}"),
            title,
            glyph,
            format!("win-side:{id}"),
        )
        .selected(on)
    };
    let chosen = m.window_side.as_str();
    let list = nk::SidebarList::new("win/side")
        .search(
            nk::SearchEntry::new(
                "win/side/search",
                "Search",
                "win-side-search",
                m.window_search.clone(),
                "Clear search",
            )
            .placeholder("Search"),
            look,
        )
        .entries([
            entry("home", "Home", "nd-home", chosen == "home"),
            entry(
                "recent",
                "Recent",
                "nd-preferences-system-time",
                chosen == "recent",
            ),
        ])
        .section(
            "Folders",
            [
                entry("documents", "Documents", "nd-folder", chosen == "documents"),
                entry(
                    "pictures",
                    "Pictures",
                    "nd-preferences-desktop-wallpaper",
                    chosen == "pictures",
                ),
                entry("stick", "USB stick", "nd-drive-harddisk", chosen == "stick").button(
                    "Eject",
                    "nd-media-eject",
                    "noop",
                ),
            ],
        );
    vec![
        section(
            "side-this",
            "This window's",
            t,
            nk::Label::new(
                "side/this",
                "The floating glass pane on the left is nk::assemblies::SidebarLayout: it opens \
                 and closes with its button, and lies over the page when the window is narrow. \
                 What it holds is an nk::SidebarList.",
            )
            .style(body())
            .wrap()
            .into(),
        ),
        section(
            "win-header",
            "Capsules for a window's own header (WindowModel::header)",
            t,
            nk::Row::new(
                "win/header",
                vec![
                    nk::assemblies::PathBar::new(
                        "win/header/path",
                        std::path::Path::new("/home/ann/Pictures"),
                        "noop",
                    )
                    .edit("Write the path", "noop")
                    .glass()
                    .into(),
                    nk::HeaderCapsule::new(
                        "win/header/view",
                        [
                            ("list", "List", "nd-view-list"),
                            ("icons", "Icons", "nd-view-grid"),
                        ]
                        .into_iter()
                        .map(|(key, name, icon)| {
                            nk::Button::icon(format!("win/header/{key}"), name, icon, "noop")
                                .role(nk::Role::Radio)
                                .marked(key == "list")
                                .into()
                        })
                        .collect(),
                    )
                    .into(),
                ],
            )
            .gap(Space::S3)
            .into(),
        ),
        section(
            "win-side",
            "A sidebar list, with a search field and sections",
            t,
            nk::Column::new("win/side-box", vec![list.into()])
                .height(300.)
                .into(),
        ),
    ]
}

fn status(cat: &Catalogue) -> Vec<Node> {
    let all = cat.groups.iter().flat_map(|g| &g.items).collect::<Vec<_>>();
    let done = all
        .iter()
        .filter(|i| i.status == "view" && i.page.is_some())
        .count();
    let count = |s: &str| all.iter().filter(|i| i.status == s).count();
    let summary = format!(
        "{done} of {} components are in the kit with a page here. In the kit: {}. By hand: {}. Missing: {}. This counts the components the kit offers, not the surfaces that still draw their own.",
        all.len(),
        count("view"),
        count("hand"),
        count("missing"),
    );
    let mut out: Vec<Node> = vec![nk::Label::new("st/summary", summary).lines(3).into()];
    // The same rows Settings shows: each component's name, what it is called elsewhere under
    // it, its state at the end, in a group with the kit's separators.
    for (gi, g) in cat.groups.iter().enumerate() {
        let rows = g
            .items
            .iter()
            .enumerate()
            .map(|(ii, i)| {
                let k = format!("st/{gi}/{ii}");
                let mut about = i.nk.join(", ");
                for part in [&i.gtk, &i.appkit, &i.swiftui] {
                    if !about.is_empty() {
                        about.push_str(" · ");
                    }
                    about.push_str(part);
                }
                if !i.users.is_empty() {
                    about.push_str(&format!(" · used by {}", i.users));
                }
                nk::ListRow::new(k.clone(), &i.name)
                    .subtitle(about)
                    .trailing(
                        nk::Label::new(format!("{k}/status"), status_text(&i.status))
                            .style((Type::Small, Weight::Semibold))
                            .ink(if i.status == "view" {
                                Ink::Primary
                            } else {
                                Ink::Secondary
                            }),
                    )
                    .into()
            })
            .collect();
        out.push(
            nk::Column::new(
                format!("s/st{gi}"),
                vec![
                    nk::Label::new(format!("s/st{gi}/cap"), &g.name)
                        .style((Type::Caption, Weight::Semibold))
                        .ink(Ink::Secondary)
                        .into(),
                    nk::Group::new(
                        format!("s/st{gi}/card"),
                        nk::Column::new(format!("st/{gi}"), rows),
                    )
                    .into(),
                ],
            )
            .gap(Space::S2)
            .into(),
        );
    }
    out
}

fn buttons(m: &Model, t: &TypeScale) -> Vec<Node> {
    use nk::ButtonAppearance::{ConfirmDestructive, Default, Destructive, Flat, Normal};
    // One component in two materials: every kind down, every state across, in both.
    let table = |glass: bool| -> Node {
        let at = if glass { "b/g" } else { "b/p" };
        let states: [(&str, Option<FixedState>, bool); 5] = [
            ("Rest", None, true),
            ("Hover", Some(FixedState::Hover), true),
            ("Pressed", Some(FixedState::Press), true),
            ("Focus", Some(FixedState::Focus), true),
            ("Disabled", None, false),
        ];
        type Make<'a> = &'a dyn Fn(String) -> nk::Button;
        let text = |key: String, name: &str| nk::Button::new(&key, name, "noop");
        let kinds: [(&str, Make<'_>); 9] = [
            ("Normal", &|k| text(k, "Browse").appearance(Normal)),
            ("Default", &|k| text(k, "Save").appearance(Default)),
            ("Destructive", &|k| {
                text(k, "Delete").appearance(Destructive)
            }),
            ("Confirm", &|k| {
                text(k, "Delete").appearance(ConfirmDestructive)
            }),
            ("Flat", &|k| text(k, "Today").appearance(Flat)),
            ("On", &|k| text(k, "Bold").role(Role::Toggle).marked(true)),
            ("Small", &|k| text(k, "Change").small()),
            ("Icon", &|k| {
                nk::Button::icon(k, "Search", "nd-system-search", "noop")
            }),
            ("Small icon", &|k| {
                nk::Button::small_icon(k, "Close", "nd-window-close", "noop")
            }),
        ];
        let label = |key: String, said: &str| -> Node {
            nk::Label::new(key, said)
                .style(Type::Caption)
                .ink(Ink::Secondary)
                .into()
        };
        // One width for every cell, so the states line up.
        let line = |key: &str, cells: Vec<Node>| -> Node {
            let cells = cells.into_iter().enumerate().map(|(i, n)| {
                nk::Row::new(format!("{at}/{key}/cell{i}"), vec![n])
                    .width(96.)
                    .into()
            });
            nk::Row::new(format!("{at}/{key}/line"), cells.collect())
                .align(Align::Center)
                .into()
        };
        let mut head = vec![label(format!("{at}/corner"), " ")];
        head.extend(
            states
                .iter()
                .map(|(state, ..)| label(format!("{at}/{state}/head"), state)),
        );
        let mut lines = vec![line("head", head)];
        for (kind, make) in kinds {
            let mut cells = vec![label(format!("{at}/{kind}/kind"), kind)];
            cells.extend(states.iter().map(|(state, shown, enabled)| {
                let mut b = make(format!("{at}/{kind}/{state}")).enabled(*enabled);
                if let Some(shown) = shown {
                    b = b.shown(*shown);
                }
                if glass { b.glass().into() } else { b.into() }
            }));
            lines.push(line(kind, cells));
        }
        nk::Column::new(format!("{at}/table"), lines)
            .gap(Space::S3)
            .into()
    };
    let live = row(
        "b/live",
        vec![
            sample(
                "b/count",
                &format!("Pressed {} times", m.presses),
                nk::Button::new("b/count", "Press me", "press").into(),
            ),
            sample(
                "b/toggle",
                if m.toggle {
                    "Toggle: on"
                } else {
                    "Toggle: off"
                },
                nk::Button::new("b/toggle", "Toggle", "toggle")
                    .role(Role::Toggle)
                    .marked(m.toggle)
                    .into(),
            ),
        ],
    );
    vec![
        section("b-live", "Try it", t, live),
        section("b-page", "On a page: the kit paints it", t, table(false)),
        section(
            "b-glass",
            "Over content, with .glass(): Hyalo draws it",
            t,
            over_picture("b/g", (640., 440.), table(true)),
        ),
        section("b-links", "Links", t, links()),
        on_glass("b-link", t, |k| {
            let link = |id: &str, label: &str| {
                nk::Link::new(
                    k(id),
                    label,
                    "https://github.com/nidara-project/nidara-desktop",
                )
            };
            vec![
                link("rest", "At rest").action("noop").into(),
                link("hover", "Hovered").shown(FixedState::Hover).into(),
                link("focus", "Focused").shown(FixedState::Focus).into(),
                link("off", "Unavailable").enabled(false).into(),
            ]
        }),
    ]
}

/// `nk::Link`: text that goes to an address, opened by its host through the portal; one the
/// app takes itself; its states.
fn links() -> Node {
    let link = |k: &str, label: &str| {
        nk::Link::new(
            format!("b/link/{k}"),
            label,
            "https://github.com/nidara-project/nidara-desktop",
        )
    };
    let state =
        |k: &str, caption: &str, l: nk::Link| sample(&format!("b/link/{k}"), caption, l.into());
    row(
        "b/links",
        vec![
            state(
                "open",
                "Opens the project's page",
                link("open", "Nidara on GitHub"),
            ),
            state(
                "app",
                "The app takes it (.action)",
                link("app", "Release notes").action("noop"),
            ),
            state(
                "hover",
                "Hover",
                link("hover", "Hovered").shown(FixedState::Hover),
            ),
            state(
                "focus",
                "Focus",
                link("focus", "Focused").shown(FixedState::Focus),
            ),
            state("off", "Disabled", link("off", "Unavailable").enabled(false)),
        ],
    )
}

/// A list row with a switch (VIEW.md §12.6, §13.6): the row does not respond, only the
/// switch does; the row's text names it. `f` sets the switch's state for the samples.
fn switch_row(
    key: &str,
    label: &str,
    on: bool,
    action: &str,
    f: &dyn Fn(nk::Switch) -> nk::Switch,
) -> Node {
    let switch: Node = f(nk::Switch::new(format!("{key}/switch"), label, action, on)).into();
    let disabled = matches!(&switch.kind, nk::shell::Kind::Control(c) if !c.enabled);
    setting(key, label, None)
        .trailing(switch)
        .enabled(!disabled)
        .into()
}

/// A list row's text in the kit's styles: the title in the body, the second line small.
fn setting(key: impl Into<nk::Key>, title: &str, subtitle: Option<&str>) -> nk::ListRow {
    let row = nk::ListRow::new(key, title);
    match subtitle {
        Some(sub) => row.subtitle(sub),
        None => row,
    }
}

fn rows(m: &Model, t: &TypeScale) -> Vec<Node> {
    let plain = nk::Column::new(
        "rw/plain",
        vec![
            setting("rw/p/title", "Title only", None).into(),
            setting(
                "rw/p/sub",
                "With a second line",
                Some("What the setting does, in a word or two"),
            )
            .into(),
            setting("rw/p/icon", "Starting with an icon", None)
                .icon("nd-globe")
                .into(),
            setting(
                "rw/p/switch",
                "Ending in a switch",
                Some("Only the switch responds"),
            )
            .trailing(nk::Switch::new(
                "rw/p/switch/sw",
                "Ending in a switch",
                "noop",
                true,
            ))
            .into(),
            setting("rw/p/button", "Ending in a button", None)
                .trailing(nk::Button::new("rw/p/button/b", "Browse", "noop"))
                .into(),
            setting("rw/p/off", "Disabled", Some("Its text says so too"))
                .trailing(nk::Switch::new("rw/p/off/sw", "Disabled", "noop", false).enabled(false))
                .enabled(false)
                .into(),
        ],
    );
    let activatable = |k: &str, label: &str, f: &dyn Fn(nk::ListRow) -> nk::ListRow| -> Node {
        f(setting(format!("rw/a/{k}"), label, None)
            .chevron()
            .action("noop"))
        .into()
    };
    let states = nk::Column::new(
        "rw/act",
        vec![
            activatable("rest", "Rest", &|n| n),
            activatable("value", "With what it holds now", &|n| {
                n.trailing(nk::Badge::new("rw/a/value/badge", "Automatic"))
            }),
            activatable("hover", "Hover", &|n| n.shown(FixedState::Hover)),
            activatable("press", "Pressed", &|n| n.shown(FixedState::Press)),
            activatable("focus", "Focus", &|n| n.shown(FixedState::Focus)),
            activatable("off", "Disabled", &|n| n.enabled(false)),
        ],
    );
    let live = nk::Column::new(
        "rw/live",
        vec![
            setting("rw/live/open", "Displays", Some("Opens its page"))
                .chevron()
                .action("row-open")
                .into(),
            setting("rw/live/flip", "Bluetooth", Some("The whole row flips it"))
                .trailing(nk::Switch::drawn("rw/live/flip/sw", m.row_on))
                .action("row-flip")
                .role(Role::Toggle)
                .marked(m.row_on)
                .into(),
        ],
    );
    let said = format!(
        "Try it: opened {} times, Bluetooth {}",
        m.opened,
        if m.row_on { "on" } else { "off" }
    );
    let profiles = |key: &str, action: &str, chosen: usize| {
        nk::ListBox::new(
            key,
            "Power profile",
            action,
            vec![
                nk::ListBoxOption::new("Performance")
                    .icon("nd-power-profile-performance")
                    .enabled(false),
                nk::ListBoxOption::new("Balanced").icon("nd-power-profile-balanced"),
                nk::ListBoxOption::new("Power Saver").icon("nd-power-profile-power-saver"),
            ],
        )
        .selected(Some(chosen))
    };
    vec![
        rows_section(
            "rw-plain",
            "Not activatable (the default): only its control responds",
            plain.into(),
        )
        .into(),
        rows_section(
            "rw-act",
            "Activatable (the app's choice): the whole row responds",
            states.into(),
        )
        .into(),
        rows_section("rw-live", "Try it", live.into())
            .footer(said)
            .into(),
        rows_section(
            "rw-profiles",
            "A short list to choose one from",
            profiles("rw/profiles", "profile-select", m.profile).into(),
        )
        .footer("An option this machine lacks is shown, and skipped.")
        .into(),
        rows_section(
            "rw-profiles-off",
            "The whole list disabled",
            profiles("rw/profiles-off", "noop", 1).enabled(false).into(),
        )
        .footer_ink("A section's note can warn.", Ink::Warning)
        .into(),
        on_glass("rw", t, |key| {
            vec![
                nk::Column::new(
                    key("rows"),
                    vec![
                        setting(key("open"), "Opens a page", None)
                            .chevron()
                            .action("noop")
                            .into(),
                        setting(key("hover"), "Hover", None)
                            .chevron()
                            .action("noop")
                            .shown(FixedState::Hover)
                            .into(),
                    ],
                )
                .width(260.)
                .into(),
                nk::Column::new(
                    key("choice"),
                    vec![
                        nk::ListBox::new(
                            key("list"),
                            "Size",
                            "noop",
                            vec![
                                nk::ListBoxOption::new("Small"),
                                nk::ListBoxOption::new("Large"),
                            ],
                        )
                        .selected(Some(0))
                        .into(),
                    ],
                )
                .width(200.)
                .into(),
            ]
        }),
    ]
}

fn switches(m: &Model, t: &TypeScale) -> Vec<Node> {
    let rows = vec![
        switch_row("sw/off", "Off", false, "noop", &|n| n),
        switch_row("sw/on", "On", true, "noop", &|n| n),
        switch_row("sw/hover", "Hover", false, "noop", &|n| {
            n.shown(FixedState::Hover)
        }),
        switch_row("sw/press", "Pressed", false, "noop", &|n| {
            n.shown(FixedState::Press)
        }),
        switch_row("sw/hover-on", "On, hover", true, "noop", &|n| {
            n.shown(FixedState::Hover)
        }),
        switch_row("sw/press-on", "On, pressed", true, "noop", &|n| {
            n.shown(FixedState::Press)
        }),
        switch_row("sw/focus", "Focus", true, "noop", &|n| {
            n.shown(FixedState::Focus)
        }),
        switch_row("sw/disabled", "Disabled", true, "noop", &|n| {
            n.enabled(false)
        }),
    ];
    vec![
        section(
            "sw-states",
            "States (only the switch responds; the row does not)",
            t,
            nk::Column::new("sw/states", rows).gap(Space::S1).into(),
        ),
        on_glass("sw", t, |k| {
            let one = |id: &str, on: bool| nk::Switch::new(k(id), id, "noop", on);
            vec![
                one("off", false).into(),
                one("on", true).into(),
                one("hover", false).shown(FixedState::Hover).into(),
                one("hover-on", true).shown(FixedState::Hover).into(),
                one("press", false).shown(FixedState::Press).into(),
                one("focus", true).shown(FixedState::Focus).into(),
                one("disabled", true).enabled(false).into(),
            ]
        }),
        section(
            "sw-live",
            "Try it",
            t,
            switch_row("sw/live", "Wi-Fi", m.switch, "switch", &|n| n),
        ),
    ]
}

fn checks(m: &Model, t: &TypeScale) -> Vec<Node> {
    let states = |kind: &str, make: &dyn Fn(String, &str, bool) -> nk::CheckButton| {
        let one = |k: &str, label: &str, on: bool| make(format!("{kind}/{k}"), label, on);
        nk::Column::new(
            format!("{kind}/states"),
            vec![
                one("off", "Off", false).into(),
                one("on", "On", true).into(),
                one("hover", "Hover", false).shown(FixedState::Hover).into(),
                one("press", "Pressed", false)
                    .shown(FixedState::Press)
                    .into(),
                one("hover-on", "On, hover", true)
                    .shown(FixedState::Hover)
                    .into(),
                one("press-on", "On, pressed", true)
                    .shown(FixedState::Press)
                    .into(),
                one("focus", "Focus", true).shown(FixedState::Focus).into(),
                one("disabled", "Disabled", false).enabled(false).into(),
                one("disabled-on", "Disabled, on", true)
                    .enabled(false)
                    .into(),
            ],
        )
        .gap(Space::S4)
    };
    let checkbox =
        |key: String, label: &str, on: bool| nk::CheckButton::new(key, label, "noop", on);
    let radio = |key: String, label: &str, on: bool| nk::CheckButton::radio(key, label, "noop", on);
    let options = ["Small", "Medium", "Large"];
    let group = options
        .iter()
        .enumerate()
        .map(|(i, label)| {
            nk::CheckButton::radio(choice_key(i), *label, format!("choice:{i}"), m.choice == i)
                .value(nk::Value::Index(i))
                .into()
        })
        .collect();
    let live = nk::Column::new(
        "ck/live",
        vec![
            nk::CheckButton::new("ck/live/check", "Show hidden files", "check", m.check).into(),
            nk::Column::new("ck/live/group", group)
                .gap(Space::S3)
                .into(),
            nk::Label::new(
                "ck/live/said",
                format!(
                    "Try it: hidden files {}, size {}",
                    if m.check { "shown" } else { "hidden" },
                    options[m.choice.min(options.len() - 1)]
                ),
            )
            .style(nk::TypeStyle::SMALL)
            .ink(Ink::Secondary)
            .into(),
        ],
    )
    .gap(Space::S4);
    let alone = row(
        "ck/alone",
        vec![
            nk::CheckButton::new("ck/alone/off", "Wi-Fi", "noop", false)
                .mark_only()
                .into(),
            nk::CheckButton::new("ck/alone/on", "Bluetooth", "noop", true)
                .mark_only()
                .into(),
            nk::CheckButton::radio("ck/alone/radio", "Automatic", "noop", true)
                .mark_only()
                .into(),
        ],
    );
    vec![
        section(
            "ck-check",
            "Checkbox (a click on the box or on its text)",
            t,
            states("ck/c", &checkbox).into(),
        ),
        section(
            "ck-radio",
            "Radio (one Tab stop per group; the arrows move the choice)",
            t,
            states("ck/r", &radio).into(),
        ),
        section(
            "ck-alone",
            "Without text (its label is what a reader hears)",
            t,
            alone,
        ),
        on_glass("ck", t, |k| {
            vec![
                nk::CheckButton::new(k("off"), "Off", "noop", false).into(),
                nk::CheckButton::new(k("on"), "On", "noop", true).into(),
                nk::CheckButton::new(k("hover"), "Hover", "noop", false)
                    .shown(FixedState::Hover)
                    .into(),
                nk::CheckButton::radio(k("radio"), "Radio", "noop", true).into(),
                nk::CheckButton::new(k("disabled"), "Disabled", "noop", true)
                    .enabled(false)
                    .into(),
            ]
        }),
        section("ck-live", "Try it", t, live.into()),
    ]
}

/// The live dropdown's options.
pub const SPEEDS: [&str; 3] = ["Slow", "Normal", "Fast"];

const COMMANDS: [&str; 3] = ["Suspend", "Restart", "Power off"];
/// The toggles menu's rows: each on or off.
pub const TOGGLES: [&str; 2] = ["Large text", "Screen reader"];
fn menu_buttons(m: &Model) -> nk::Column {
    let commands = || COMMANDS.map(String::from).to_vec();
    let one = |k: &str, shown: Option<FixedState>, disabled: bool| -> Node {
        let b = nk::MenuButton::new(
            format!("mb/{k}"),
            "Power",
            "noop",
            "nd-system-shutdown",
            commands(),
        )
        .enabled(!disabled);
        match shown {
            Some(s) => b.shown(s).into(),
            None => b.into(),
        }
    };
    let states = nk::Row::new(
        "mb/states",
        vec![
            one("rest", None, false),
            one("hover", Some(FixedState::Hover), false),
            one("press", Some(FixedState::Press), false),
            one("focus", Some(FixedState::Focus), false),
            one("disabled", None, true),
        ],
    )
    .gap(Space::S3);
    let said = match m.command {
        Some(n) => format!("Try it: chose {}", COMMANDS[n.min(COMMANDS.len() - 1)]),
        None => "Try it: nothing chosen yet".into(),
    };
    nk::Column::new(
        "mb",
        vec![
            states.into(),
            nk::Row::new(
                "mb/live",
                vec![
                    nk::MenuButton::new(
                        "mb/live/b",
                        "Power",
                        "command",
                        "nd-system-shutdown",
                        commands(),
                    )
                    .ticked(m.command)
                    .into(),
                    nk::Label::new("mb/live/said", said)
                        .style(Type::Small)
                        .ink(Ink::Secondary)
                        .into(),
                    nk::MenuButton::new(
                        "mb/live/toggles",
                        "Accessibility",
                        "toggles",
                        "nd-preferences-desktop-accessibility",
                        TOGGLES.map(String::from).to_vec(),
                    )
                    .checks(m.toggles.clone())
                    .into(),
                ],
            )
            .gap(Space::S3)
            .align(Align::Center)
            .into(),
            // A bar's: the capsule and its items, as the desktop's and the login screen's.
            nk::Row::new(
                "mb/bar/line",
                vec![
                    nk::shell::BarCapsule::new(
                        "mb/bar",
                        vec![
                            nk::MenuButton::new(
                                "mb/bar/toggles",
                                "Accessibility",
                                "toggles",
                                "nd-preferences-desktop-accessibility",
                                TOGGLES.map(String::from).to_vec(),
                            )
                            .checks(m.toggles.clone())
                            .in_bar()
                            .into(),
                            nk::MenuButton::new(
                                "mb/bar/power",
                                "Power",
                                "command",
                                "nd-system-shutdown",
                                commands(),
                            )
                            .ticked(m.command)
                            .in_bar()
                            .into(),
                        ],
                    )
                    .into(),
                ],
            )
            .into(),
        ],
    )
    .gap(Space::S3)
}
fn dropdowns(m: &Model, t: &TypeScale, dd: &DropdownStyle) -> Vec<Node> {
    let speeds = || SPEEDS.map(String::from).to_vec();
    let one =
        |k: &str, label: &str, f: &dyn Fn(nk::DropDown) -> nk::DropDown, disabled: bool| -> Node {
            let key = format!("dd/s/{k}");
            setting(key.clone(), label, None)
                .trailing(f(nk::DropDown::new(
                    format!("{key}/d"),
                    label,
                    "noop",
                    speeds(),
                    1,
                )
                .enabled(!disabled)))
                .enabled(!disabled)
                .into()
        };
    let states = nk::Column::new(
        "dd/states",
        vec![
            one("rest", "Rest", &|n| n, false),
            one("hover", "Hover", &|n| n.shown(FixedState::Hover), false),
            one("press", "Pressed", &|n| n.shown(FixedState::Press), false),
            one("focus", "Focus", &|n| n.shown(FixedState::Focus), false),
            one("disabled", "Disabled", &|n| n, true),
        ],
    );
    // The open list's rows as its popup shows them, on the same panel glass.
    let row =
        |k: &str, label: &str, chosen: bool, f: &dyn Fn(nk::MenuItem) -> nk::MenuItem| -> Node {
            f(nk::MenuItem::new(
                format!("dd/m/{k}"),
                label,
                "noop",
                chosen,
            ))
            .into()
        };
    let list = nk::shell::PopupMenu::drawn(
        "dd/menu",
        vec![
            row("rest", "Rest", false, &|n| n),
            row("chosen", "Chosen", true, &|n| n),
            row("lit", "Under the pointer", false, &|n| {
                n.shown(FixedState::Hover)
            }),
            row("press", "Pressed", false, &|n| n.shown(FixedState::Press)),
            row("lit-chosen", "Chosen, under the keyboard", true, &|n| {
                n.shown(FixedState::Focus)
            }),
        ],
        &dd.menu,
    )
    .width(280.);
    let live = nk::Column::new(
        "dd/live",
        vec![
            setting(
                "dd/live/row",
                "Animation speed",
                Some("Click, or Enter, Space or an arrow, to open its list"),
            )
            .trailing(nk::DropDown::new(
                "dd/live/d",
                "Animation speed",
                "speed",
                speeds(),
                m.speed,
            ))
            .into(),
            nk::Label::new(
                "dd/live/said",
                format!("Try it: speed {}", SPEEDS[m.speed.min(SPEEDS.len() - 1)]),
            )
            .style(Type::Small)
            .ink(Ink::Secondary)
            .into(),
        ],
    )
    .gap(Space::S2);
    vec![
        section(
            "dd-states",
            "Dropdown (the list opens over the window; the app hears only the choice)",
            t,
            states.into(),
        ),
        on_glass("dd", t, |k| {
            let one = |id: &str| nk::DropDown::new(k(id), id, "noop", speeds(), 1);
            vec![
                one("rest").into(),
                one("hover").shown(FixedState::Hover).into(),
                one("press").shown(FixedState::Press).into(),
                one("focus").shown(FixedState::Focus).into(),
                one("disabled").enabled(false).into(),
            ]
        }),
        section(
            "dd-list",
            "Its list (the pointer or the keyboard in the accent; the chosen one ticked)",
            t,
            nk::Row::new("dd/list/row", vec![list.into()]).into(),
        ),
        section(
            "dd-floating",
            "Floating over content, a glyph for each option",
            t,
            over_picture(
                "dd/floating",
                (760., 120.),
                nk::Row::new(
                    "dd/floating/row",
                    [
                        ("rest", None, true),
                        ("hover", Some(FixedState::Hover), true),
                        ("press", Some(FixedState::Press), true),
                        ("focus", Some(FixedState::Focus), true),
                        ("disabled", None, false),
                    ]
                    .map(|(id, shown, enabled)| {
                        let d = nk::DropDown::new(
                            format!("dd/floating/{id}"),
                            "Windows",
                            "noop",
                            vec!["Floating".into(), "Tiling".into()],
                            0,
                        )
                        .icons(vec!["nd-window-floating".into(), "nd-window-tiling".into()])
                        .enabled(enabled)
                        .floating();
                        match shown {
                            Some(s) => d.shown(s).into(),
                            None => d.into(),
                        }
                    })
                    .to_vec(),
                )
                .gap(Space::S4)
                .into(),
            ),
        ),
        section("dd-live", "Try it", t, live.into()),
        section(
            "dd-combo",
            "Combo box (type anything, or Down or its arrow to choose one of its texts)",
            t,
            nk::Column::new(
                "dd/combo",
                vec![
                    setting("dd/combo/row", "Font", None)
                        .trailing(
                            nk::ComboBox::new(
                                "dd/combo/c",
                                "Font",
                                "font-set",
                                m.font_name.clone(),
                                ["Inter", "Noto Sans", "Cantarell", "Source Sans 3"]
                                    .map(String::from)
                                    .to_vec(),
                            )
                            .width(220.),
                        )
                        .into(),
                    nk::Label::new("dd/combo/said", format!("Try it: font \"{}\"", m.font_name))
                        .style(Type::Small)
                        .ink(Ink::Secondary)
                        .into(),
                ],
            )
            .gap(Space::S2)
            .into(),
        ),
    ]
}

pub fn menu_bar(m: &Model) -> Option<nk::menu::Model> {
    (PAGES[m.page].0 == "menu").then(|| {
        nk::menu::Model::new("Application menus")
            .menu(
                "mn/file",
                "_File",
                vec![
                    nk::menu::Item::action("mn/new", "New document", "menu-new"),
                    nk::menu::Item::action("mn/save", "Save", "menu-save").enabled(false),
                    nk::menu::Item::separator("mn/section"),
                    nk::menu::Item::action("mn/print", "Print", "menu-print"),
                ],
            )
            .menu(
                "mn/edit",
                "_Edit",
                vec![
                    nk::menu::Item::action("mn/undo", "Undo", "menu-undo"),
                    nk::menu::Item::action("mn/redo", "Redo", "menu-redo"),
                ],
            )
            .menu(
                "mn/view",
                "_View",
                vec![
                    nk::menu::Item::check(
                        "mn/details",
                        "Show details",
                        "menu-details",
                        m.menu_details,
                    ),
                    nk::menu::Item::separator("mn/spacing"),
                    nk::menu::Item::radio("mn/compact", "Compact", "menu-compact", m.menu_compact),
                    nk::menu::Item::radio("mn/regular", "Regular", "menu-regular", !m.menu_compact),
                ],
            )
    })
}

const THINGS: [&str; 3] = ["Letter", "Photo", "Key"];
const BOXES: [&str; 2] = ["Home", "Work"];

/// What the drag page carries from the control `from`: one of its things.
pub fn carried(from: &nk::Key) -> Option<nk::drag::Carried> {
    let i: usize = from.0.strip_prefix("dg/thing/")?.parse().ok()?;
    let icon = nk::Image::new("dg/carried", "nd-file", 16.);
    let carried = nk::drag::Carried::new(THINGS[i]).icon(icon);
    Some(carried.offer("text/plain", i.to_string()).movable())
}
/// The box a drop on `on` falls into.
pub fn dropped_in(on: &nk::Key) -> Option<usize> {
    on.0.strip_prefix("dg/box/")?.parse().ok()
}

fn dragging(m: &Model, t: &TypeScale) -> Vec<Node> {
    let things = THINGS.iter().enumerate().map(|(i, name)| {
        nk::Button::new(format!("dg/thing/{i}"), *name, "noop")
            .enabled(m.boxed[i].is_none())
            .into()
    });
    let boxes = BOXES.iter().enumerate().map(|(b, name)| {
        let inside = (0..THINGS.len()).filter(|&i| m.boxed[i] == Some(b));
        let inside: Vec<_> = inside.map(|i| THINGS[i]).collect();
        let words = match inside.is_empty() {
            true => format!("{name}: empty"),
            false => format!("{name}: {}", inside.join(", ")),
        };
        nk::Button::new(format!("dg/box/{b}"), words, "noop")
            .grow()
            .into()
    });
    let row = |key: &str, of: Vec<Node>| nk::Row::new(key, of).gap(Space::S3).into();
    vec![section(
        "dg-things",
        "Drag a thing onto a box: what it would be let go on is outlined",
        t,
        nk::Column::new(
            "dg/col",
            vec![
                row("dg/things", things.collect()),
                row("dg/boxes", boxes.collect()),
                nk::Button::new("dg/reset", "Take them all out", "drag-reset").into(),
            ],
        )
        .gap(Space::S3)
        .into(),
    )]
}

/// A menu of commands (`nk::shell::PopupMenu`): its rows as its popup shows them, on the same panel
/// glass as a dropdown's list. The dock's and the bar's menus open it.
/// The menu page's own context menu.
pub fn context_menu(m: &Model) -> Vec<nk::menu::Item> {
    use nk::menu::Item;
    vec![
        Item::action("undo", "Undo", "menu-undo"),
        Item::action("save", "Save", "menu-save").enabled(false),
        Item::separator("line"),
        Item::check("details", "Show details", "menu-details", m.menu_details),
    ]
}

fn menus(m: &Model, t: &TypeScale, dd: &DropdownStyle) -> Vec<Node> {
    let rows = nk::shell::PopupMenu::drawn(
        "mn/menu",
        vec![
            nk::MenuItem::action("mn/open", "Open", "noop").into(),
            nk::MenuItem::action("mn/lit", "Under the pointer", "noop")
                .shown(FixedState::Hover)
                .into(),
            nk::MenuItem::action("mn/press", "Pressed", "noop")
                .shown(FixedState::Press)
                .into(),
            nk::MenuItem::action("mn/off", "Unavailable", "noop")
                .enabled(false)
                .into(),
            nk::MenuSeparator::new("mn/sep1").into(),
            nk::MenuItem::check("mn/keep", "Check, on", "noop", true).into(),
            nk::MenuItem::check("mn/login", "Check, off", "noop", false).into(),
            nk::MenuItem::check("mn/keep-lit", "Check, on, under the keyboard", "noop", true)
                .shown(FixedState::Focus)
                .into(),
            nk::MenuSeparator::new("mn/sep2").into(),
            nk::MenuItem::radio("mn/one", "Radio, the one in use", "noop", true).into(),
            nk::MenuItem::radio("mn/two", "Radio, another", "noop", false).into(),
        ],
        &dd.menu,
    )
    .width(280.);
    vec![
        section(
            "mn-live",
            "Try the menu bar above (F10) and this page's own menu (secondary button)",
            t,
            nk::Row::new(
                "mn/example",
                vec![
                    nk::Label::new("mn/result", m.menu_action).grow().into(),
                    nk::Button::new("mn/reset", "Reset example", "menu-reset").into(),
                ],
            )
            .align(Align::Center)
            .gap(Space::S3)
            .into(),
        ),
        section(
            "mn-button",
            "Menu button (a glyph that opens commands; each row reports itself, every time)",
            t,
            menu_buttons(m).into(),
        ),
        on_glass("mb", t, |k| {
            let one = |id: &str| {
                nk::MenuButton::new(
                    k(id),
                    id,
                    "noop",
                    "nd-system-shutdown",
                    COMMANDS.map(String::from).to_vec(),
                )
            };
            vec![
                one("rest").into(),
                one("hover").shown(FixedState::Hover).into(),
                one("press").shown(FixedState::Press).into(),
                one("focus").shown(FixedState::Focus).into(),
                one("disabled").enabled(false).into(),
            ]
        }),
        section(
            "mn-rows",
            "Menu (commands in a popup; the host hears only the row chosen)",
            t,
            nk::Row::new("mn/row", vec![rows.into()]).into(),
        ),
    ]
}

/// The live segmented choice's options.
pub const SIZES: [&str; 3] = ["Small", "Medium", "Large"];

/// A segmented choice with `shown` forced on some of its segments, for the states page.
fn segments_shown(
    mut n: nk::SegmentedControl,
    shown: &[(usize, FixedState)],
) -> nk::SegmentedControl {
    for (index, shown) in shown {
        n = n.sample_state(*index, *shown);
    }
    n
}

const DECK_PAGES: [&str; 3] = ["Inbox", "Drafts", "About"];
/// One page on show of three, switched by a segmented choice (`Gtk.Stack` with a
/// `Gtk.StackSwitcher`). Only the page on show is built; the others are lazy.
fn deck(m: &Model, t: &TypeScale) -> Vec<Node> {
    let shown = m.deck.min(DECK_PAGES.len() - 1);
    let body = |key: &str, text: &str| -> Node { nk::Label::new(key, text).lines(3).into() };
    let content = |i: usize| -> Node {
        match i {
            0 => nk::Column::new(
                "dk/inbox",
                vec![
                    body(
                        "dk/inbox/note",
                        "Write something, switch to another page and come back: the field's cursor and selection are where you left them.",
                    ),
                    nk::Entry::new("dk/inbox/field", "Reply", "deck-note", m.deck_note.clone())
                        .placeholder("Write here")
                        .into(),
                ],
            )
            .gap(Space::S3)
            .into(),
            1 => nk::Column::new(
                "dk/drafts",
                (1..=4)
                    .map(|n| {
                        setting(format!("dk/drafts/{n}"), &format!("Draft {n}"), None).into()
                    })
                    .collect(),
            )
            .into(),
            _ => body(
                "dk/about/note",
                "A hidden page keeps its scroll positions and field state until the app takes it out of the deck. A page coming on show fades in, at once with reduced motion.",
            ),
        }
    };
    let pages = (0..DECK_PAGES.len())
        .map(|i| {
            let key = format!("dk/page/{i}");
            if i == shown {
                nk::DeckPage::new(key, content(i))
            } else {
                nk::DeckPage::lazy(key)
            }
        })
        .collect();
    let live = nk::Column::new(
        "dk/live",
        vec![
            nk::SegmentedControl::new(
                "dk/switch",
                "Page",
                "noop",
                DECK_PAGES.map(String::from).to_vec(),
                shown,
            )
            .into(),
            nk::PageDeck::new("dk/deck", format!("dk/page/{shown}"), pages).into(),
        ],
    )
    .gap(Space::S4);
    vec![section("dk-live", "Try it: switch pages", t, live.into())]
}

/// A folder opened inside another, as a file manager's properties dialog does
/// (`Adw.NavigationView`): each level pushes, the header's back pops.
fn navigation(m: &Model, t: &TypeScale) -> Vec<Node> {
    let title = |k: &str| match k {
        "home" => "Home".to_string(),
        k => format!("Folder {}", k.trim_start_matches("folder-")),
    };
    let depth = m.nav_path.len();
    let content = |k: &str| -> Node {
        let mut rows: Vec<Node> = vec![
            nk::Label::new(
                format!("nv/{k}/note"),
                format!(
                    "{} deep. Open one below, then go back: the page under it comes back as you left it.",
                    match depth {
                        1 => "1 level".to_owned(),
                        n => format!("{n} levels"),
                    }
                ))
            .lines(2)
            .into(),
        ];
        if depth < 4 {
            rows.push(
                nk::Button::new(
                    format!("nv/{k}/open"),
                    format!("Open Folder {depth}"),
                    "nav-push",
                )
                .into(),
            );
        }
        nk::Column::new(format!("nv/{k}"), rows)
            .gap(Space::S3)
            .into()
    };
    let path = m
        .nav_path
        .iter()
        .enumerate()
        .map(|(i, k)| {
            if i + 1 == depth {
                nk::NavigationPage::new(k.clone(), title(k), content(k))
            } else {
                nk::NavigationPage::lazy(k.clone(), title(k))
            }
        })
        .collect();
    let stack = nk::NavigationStack::with_header("nv/stack", path, "nav-back");
    vec![section(
        "nv-live",
        "Try it: open folders, then go back",
        t,
        stack.into(),
    )]
}

/// `nk::Spinner`, `nk::LevelBar` and `nk::ProgressBar`.
fn progress(t: &TypeScale) -> Vec<Node> {
    let spinners = nk::Row::new(
        "st/spinners",
        [16., 24., 32., 48.]
            .iter()
            .map(|&size| nk::Spinner::new(format!("st/spinner/{size}"), size).into())
            .collect(),
    )
    .gap(Space::S6)
    .align(Align::Center);
    vec![
        section(
            "st-spinners",
            "Spinners: 16, 24, 32 and 48 px",
            t,
            spinners.into(),
        ),
        section("st-levels", "Level bars", t, levels()),
        on_glass("st", t, |k| {
            vec![
                nk::ProgressBar::new(k("progress"), 0.4)
                    .name("Copying")
                    .width(160.)
                    .into(),
                nk::LevelBar::new(k("level"), 0.18)
                    .low(0.2, 0.1)
                    .width(160.)
                    .into(),
                nk::Spinner::new(k("spinner"), 24.).into(),
            ]
        }),
    ]
}

/// What an app tells the person where they are: `nk::InlineFeedback`, `nk::Toast` and
/// `nk::EmptyState`.
fn messages(m: &Model, t: &TypeScale) -> Vec<Node> {
    let mail =
        |key: &str| nk::Entry::new(key, "Email", "noop", "ann@").placeholder("name@example.org");
    let empty = if m.status_loading {
        nk::EmptyState::new("st/empty", "nd-folder", "Looking for Files")
            .loading()
            .description("This takes a moment on a slow disk.")
            .child(nk::Button::new("st/empty/stop", "Stop", "status-toggle"))
    } else {
        nk::EmptyState::new("st/empty", "nd-folder", "No Files Here")
            .description(
                "Files you put in this folder show up here. Look again to show the loading state.",
            )
            .child(nk::Button::new(
                "st/empty/look",
                "Look Again",
                "status-toggle",
            ))
    };
    let demo = nk::Column::new(
        "st/toast/demo",
        vec![
            nk::Button::new("st/toast/save", "Save", "toast-show",).into(),
            nk::Label::new(
                "st/toast/note",
                if m.toast_note.is_empty() {
                    "Save shows a toast; it goes by itself, or with its close button. Point at it and it waits."
                } else {
                    m.toast_note.as_str()
                })
            .wrap()
            .ink(Ink::Dim)
            .into(),
        ],
    )
    .gap(Space::S3)
    .height(200.);
    let toast = m.toast.map(|n| {
        nk::Toast::new(
            format!("saved-{n}"),
            format!("Document {n} saved"),
            "toast-dismiss",
            "Close",
        )
        .button("Undo", "toast-undo")
    });
    vec![
        section(
            "e-feedback",
            "Inline feedback: under the field it is about",
            t,
            nk::Column::new(
                "e/feedback",
                vec![
                    mail("e/mail-error").into(),
                    nk::InlineFeedback::error("e/mail-error/says", "This is not an address yet.")
                        .for_field("e/mail-error")
                        .into(),
                    mail("e/mail-warning").into(),
                    nk::InlineFeedback::warning(
                        "e/mail-warning/says",
                        "Mail to this address may arrive late.",
                    )
                    .for_field("e/mail-warning")
                    .into(),
                    mail("e/mail-info").into(),
                    nk::InlineFeedback::info("e/mail-info/says", "We never share it.")
                        .for_field("e/mail-info")
                        .into(),
                ],
            )
            .gap(Space::S2)
            .into(),
        ),
        section("st-empty", "Empty state", t, empty.into()),
        section(
            "st-toast",
            "Toast",
            t,
            nk::ToastOverlay::new("st/toast", demo, toast).into(),
        ),
        on_tall_glass("e-feedback", 160., t, |k| {
            vec![
                nk::Column::new(
                    k("notes"),
                    vec![
                        nk::InlineFeedback::error(k("error"), "This is not an address yet.").into(),
                        nk::InlineFeedback::warning(k("warning"), "Mail may arrive late.").into(),
                        nk::InlineFeedback::info(k("info"), "We never share it.").into(),
                    ],
                )
                .gap(Space::S2)
                .into(),
            ]
        }),
    ]
}

/// `nk::CapacityBar`: a disk shared with another system, with its legend; the same thin, as in
/// a row; and one with nothing in it.
fn capacity() -> Node {
    use nk::{CapacityInk as I, CapacityPart as P};
    let parts = || {
        vec![
            P::new("Startup", 0.5, I::Warning).detail("512 MB"),
            P::new("Windows", 420., I::Neutral).detail("420 GB"),
            P::new("Nidara", 380., I::Accent).detail("380 GB"),
            P::new("Recovery", 1., I::Danger).detail("1 GB"),
            P::new("Free", 198.5, I::Free).detail("198 GB"),
        ]
    };
    nk::Column::new(
        "st/capacity",
        vec![
            nk::CapacityBar::new("st/capacity/disk", "Disk, 1 TB", parts())
                .thickness(24.)
                .legend()
                .into(),
            nk::CapacityBar::new("st/capacity/thin", "Disk, 1 TB, in a row", parts())
                .thickness(8.)
                .into(),
            nk::CapacityBar::new("st/capacity/empty", "A disk with no parts", vec![]).into(),
        ],
    )
    .gap(Space::S4)
    .into()
}

/// Facts drawn beside what they are about: `nk::Badge` and `nk::CapacityBar`.
fn facts(t: &TypeScale) -> Vec<Node> {
    // A status badge beside a row's text, as Settings → Apps says how an app is confined.
    let badge = |key: &str, text: &str| nk::Badge::new(key, text);
    let badges = nk::Column::new(
        "t/badges",
        vec![
            nk::ListRow::new("t/badge/flatpak", "A Flatpak")
                .trailing(badge("t/badge/flatpak/badge", "Sandboxed").icon("nd-network-vpn"))
                .into(),
            nk::ListRow::new("t/badge/system", "A system package")
                .trailing(
                    badge("t/badge/system/badge", "Not sandboxed")
                        .icon("nd-network-vpn-disconnected"),
                )
                .into(),
            nk::ListRow::new("t/badge/plain", "Without a glyph")
                .trailing(badge("t/badge/plain/badge", "Custom icon"))
                .into(),
        ],
    );
    vec![
        section(
            "t-badges",
            "Status badge: a fact beside a row's text, never a control",
            t,
            badges.into(),
        ),
        section("st-capacity", "Capacity bar", t, capacity()),
        on_glass("t-badges", t, |k| {
            vec![
                nk::Badge::new(k("badge"), "Automatic").into(),
                nk::Badge::new(k("glyph"), "Sandboxed")
                    .icon("nd-network-vpn")
                    .into(),
                nk::CapacityBar::new(
                    k("capacity"),
                    "Disk",
                    vec![
                        nk::CapacityPart::new("Used", 60., nk::CapacityInk::Accent),
                        nk::CapacityPart::new("System", 15., nk::CapacityInk::Neutral),
                        nk::CapacityPart::new("Free", 25., nk::CapacityInk::Free),
                    ],
                )
                .width(180.)
                .into(),
            ]
        }),
    ]
}

/// `nk::Section`: a group of rows under its title, alone and with each note it can have.
fn sections(t: &TypeScale) -> Vec<Node> {
    let rows = |key: &str| -> Node {
        nk::Column::new(
            format!("se/{key}/rows"),
            vec![
                nk::ListRow::new(format!("se/{key}/one"), "Automatic updates")
                    .trailing(nk::Switch::new(
                        format!("se/{key}/one/sw"),
                        "Automatic updates",
                        "noop",
                        true,
                    ))
                    .into(),
                nk::ListRow::new(format!("se/{key}/two"), "Release notes")
                    .chevron()
                    .action("noop")
                    .into(),
            ],
        )
        .into()
    };
    vec![
        rows_section("se-title", "A title over its group", rows("title")).into(),
        rows_section("se-note", "With a note under it", rows("note"))
            .footer("What the group is for, when its rows do not say it.")
            .into(),
        rows_section("se-warning", "With a note that warns", rows("warning"))
            .footer_ink("Updates are paused on this connection.", Ink::Warning)
            .into(),
        on_tall_glass("se", 200., t, |k| {
            vec![
                Node::from(nk::Section::new(
                    k("section"),
                    "On glass",
                    nk::Group::new(k("group"), rows("glass")),
                ))
                .width(320.),
            ]
        }),
    ]
}

/// `nk::LevelBar`: a level the app measures, in its normal, warning and critical fills, both
/// ways (low is bad, high is bad), and `nk::ProgressBar`, how far a task has come.
fn levels() -> Node {
    let level = |k: &str, caption: &str, bar: nk::LevelBar| {
        sample(&format!("st/level/{k}"), caption, bar.width(160.).into())
    };
    let ring = |k: &str, caption: &str, value: f64, size: f64| {
        sample(
            &format!("st/level/{k}"),
            caption,
            nk::LevelRing::new(format!("st/level/{k}/r"), value, size)
                .label(format!("{:.0}", value * 100.))
                .high(0.8, 0.95)
                .into(),
        )
    };
    let battery = |k: &str, caption: &str, charge: f64, charging: bool| {
        sample(
            &format!("st/level/{k}"),
            caption,
            nk::BatteryIcon::new(format!("st/level/{k}/b"), charge, 32.)
                .charging(charging)
                .into(),
        )
    };
    nk::Column::new(
        "st/levels",
        vec![
            row(
                "st/levels/low",
                vec![
                    level(
                        "battery-full",
                        "Battery 80%",
                        nk::LevelBar::new("st/level/battery-full", 0.8).low(0.2, 0.1),
                    ),
                    level(
                        "battery-low",
                        "Battery 18% (warning)",
                        nk::LevelBar::new("st/level/battery-low", 0.18).low(0.2, 0.1),
                    ),
                    level(
                        "battery-critical",
                        "Battery 6% (critical)",
                        nk::LevelBar::new("st/level/battery-critical", 0.06).low(0.2, 0.1),
                    ),
                ],
            ),
            row(
                "st/levels/high",
                vec![
                    level(
                        "disk",
                        "Disk 40 of 100 GB",
                        nk::LevelBar::new("st/level/disk", 40.)
                            .range(0., 100.)
                            .high(80., 95.)
                            .value_text("40 of 100 GB"),
                    ),
                    level(
                        "disk-full",
                        "Disk 97 of 100 GB (critical)",
                        nk::LevelBar::new("st/level/disk-full", 97.)
                            .range(0., 100.)
                            .high(80., 95.)
                            .value_text("97 of 100 GB"),
                    ),
                    sample(
                        "st/level/progress",
                        "Progress 40%",
                        nk::ProgressBar::new("st/level/copying", 0.4)
                            .name("Copying")
                            .width(160.)
                            .into(),
                    ),
                ],
            ),
            row(
                "st/levels/rings",
                vec![
                    ring("ring", "Ring 62%", 0.62, 56.),
                    ring("ring-critical", "Ring 97% (critical)", 0.97, 56.),
                    ring("ring-small", "Small ring 24%", 0.24, 34.),
                ],
            ),
            row(
                "st/levels/batteries",
                vec![
                    battery("glyph", "Battery icon 72%", 0.72, false),
                    battery("glyph-charging", "Charging", 0.72, true),
                    battery("glyph-low", "Low", 0.1, false),
                ],
            ),
        ],
    )
    .gap(Space::S4)
    .into()
}

fn adaptive_page(t: &TypeScale) -> Vec<Node> {
    let card = |k: &str, title: &str| -> Node {
        nk::Group::new(
            format!("ad/{k}"),
            Node::from(nk::ListRow::new(format!("ad/{k}/row"), title)),
        )
        .into()
    };
    // The field has one key in every form: type in it, resize the window, and it keeps its
    // text and its focus.
    let field = || -> Node {
        nk::Entry::new("ad/field", "Search", "ad-search", "")
            .placeholder("Search")
            .into()
    };
    let note = |k: &str, text: &str| -> Node {
        nk::Label::new(format!("ad/{k}/note"), text)
            .wrap()
            .ink(Ink::Dim)
            .into()
    };
    let cards = || {
        ["One", "Two", "Three"]
            .map(|n| card(&n.to_lowercase(), n))
            .to_vec()
    };
    let compact = nk::Column::new(
        "ad/compact",
        [
            vec![note("compact", "Compact: one column."), field()],
            cards(),
        ]
        .concat(),
    )
    .gap(Space::S3);
    let medium = nk::Column::new(
        "ad/medium",
        vec![
            note("medium", "Medium: the field over a row of cards."),
            field(),
            nk::Row::new("ad/medium/cards", cards())
                .gap(Space::S3)
                .into(),
        ],
    )
    .gap(Space::S3);
    let expanded = nk::Row::new(
        "ad/expanded",
        vec![
            nk::Column::new(
                "ad/expanded/side",
                vec![
                    note("expanded", "Expanded: the field beside the cards."),
                    field(),
                ],
            )
            .gap(Space::S3)
            .into(),
            nk::Column::new("ad/expanded/cards", cards())
                .gap(Space::S3)
                .grow()
                .into(),
        ],
    )
    .gap(Space::S6);
    vec![section(
        "ad-live",
        "Resize the window: the form follows its width class",
        t,
        nk::Adaptive::new("ad/forms", compact)
            .medium(medium)
            .expanded(expanded)
            .into(),
    )]
}

fn segmenteds(m: &Model, t: &TypeScale) -> Vec<Node> {
    let sizes = || SIZES.map(String::from).to_vec();
    let one = |k: &str, label: &str, shown: &[(usize, FixedState)], disabled: bool| -> Node {
        let key = format!("sg/s/{k}");
        setting(key.clone(), label, None)
            .trailing(segments_shown(
                nk::SegmentedControl::new(format!("{key}/g"), label, "noop", sizes(), 1)
                    .enabled(!disabled),
                shown,
            ))
            .enabled(!disabled)
            .into()
    };
    // Each state on the first segment and on the chosen one, side by side.
    let states = nk::Column::new(
        "sg/states",
        vec![
            one("rest", "Rest", &[], false),
            one(
                "hover",
                "Hover",
                &[(0, FixedState::Hover), (1, FixedState::Hover)],
                false,
            ),
            one(
                "press",
                "Pressed",
                &[(0, FixedState::Press), (1, FixedState::Press)],
                false,
            ),
            one("focus", "Focus", &[(1, FixedState::Focus)], false),
            one("disabled", "Disabled", &[], true),
        ],
    );
    let live = nk::Column::new(
        "sg/live",
        vec![
            setting(
                "sg/live/row",
                "Dock size",
                Some("Click, or Tab to it and move the choice with the arrows"),
            )
            .trailing(nk::SegmentedControl::new(
                "sg/live/g",
                "Dock size",
                "size",
                sizes(),
                m.size,
            ))
            .into(),
            nk::Label::new(
                "sg/live/said",
                format!("Try it: dock size {}", SIZES[m.size.min(SIZES.len() - 1)]),
            )
            .style(Type::Small)
            .ink(Ink::Secondary)
            .into(),
        ],
    )
    .gap(Space::S2);
    vec![
        section(
            "sg-states",
            "Segmented control (the first segment and the chosen one in each state)",
            t,
            states.into(),
        ),
        on_glass("sg", t, |k| {
            let one = |id: &str| nk::SegmentedControl::new(k(id), id, "noop", sizes(), 1);
            vec![one("rest").into(), one("disabled").enabled(false).into()]
        }),
        section("sg-live", "Try it", t, live.into()),
    ]
}

pub fn colors_from(export: &serde_json::Value) -> Result<Vec<(String, nk_render::Color)>, String> {
    let colors = export["accents"]
        .as_object()
        .filter(|v| !v.is_empty())
        .ok_or("colour tokens: no accents")?;
    let order = export["accentOrder"]
        .as_array()
        .filter(|v| v.len() == colors.len())
        .ok_or("colour tokens: no complete accentOrder")?;
    let mut seen = std::collections::BTreeSet::new();
    order
        .iter()
        .map(|key| {
            let key = key
                .as_str()
                .ok_or("colour tokens: invalid accentOrder key")?;
            if !seen.insert(key) {
                return Err("colour tokens: repeated accentOrder key".into());
            }
            let value = colors
                .get(key)
                .ok_or("colour tokens: unknown accentOrder key")?;
            let name = export["accentNames"][key]
                .as_str()
                .filter(|s| !s.is_empty())
                .ok_or_else(|| format!("colour tokens: no accent name {key}"))?;
            let color = nk::parse_color(
                value
                    .as_str()
                    .ok_or_else(|| format!("colour tokens: no accent colour {key}"))?,
            )?;
            Ok((name.into(), color))
        })
        .collect()
}
fn swatches(m: &Model, t: &TypeScale, colors: &[(String, nk_render::Color)]) -> Vec<Node> {
    let one = |key: &str, name: &str, disabled: bool, shown: &[(usize, FixedState)]| -> Node {
        let mut samples =
            nk::ColorSwatches::new(format!("sw/{key}/g"), name, "noop", colors.to_vec(), 0)
                .enabled(!disabled);
        for (index, shown) in shown {
            samples = samples.sample_state(*index, *shown);
        }
        setting(format!("sw/{key}"), name, None)
            .trailing(samples)
            .enabled(!disabled)
            .into()
    };
    let states = nk::Column::new(
        "sw/states",
        vec![
            one("rest", "Rest", false, &[]),
            one(
                "hover",
                "Hover",
                false,
                &[(0, FixedState::Hover), (1, FixedState::Hover)],
            ),
            one(
                "pressed",
                "Pressed",
                false,
                &[(0, FixedState::Press), (1, FixedState::Press)],
            ),
            one("focus", "Focus", false, &[(0, FixedState::Focus)]),
            one("disabled", "Disabled", true, &[]),
        ],
    );
    let chosen = m.accent.min(colors.len().saturating_sub(1));
    let live = nk::Column::new(
        "sw/live",
        vec![
            setting(
                "sw/live/row",
                "Accent colour",
                Some("Choose a colour, or use Tab and the arrow keys"),
            )
            .trailing(nk::ColorSwatches::new(
                "sw/live/g",
                "Accent colour",
                "accent",
                colors.to_vec(),
                chosen,
            ))
            .into(),
            nk::Label::new(
                "sw/live/said",
                format!(
                    "Try it: accent {}",
                    colors
                        .get(chosen)
                        .map(|(name, _)| name.as_str())
                        .unwrap_or("none")
                ),
            )
            .style(Type::Small)
            .ink(Ink::Secondary)
            .into(),
        ],
    )
    .gap(Space::S2);
    vec![
        section(
            "sw-states",
            "Colour swatches in every state",
            t,
            states.into(),
        ),
        section("sw-live", "Try it", t, live.into()),
        on_glass("sw", t, |k| {
            vec![
                nk::ColorSwatches::new(
                    k("g"),
                    "Accent colour on glass",
                    "noop",
                    colors.to_vec(),
                    0,
                )
                .into(),
            ]
        }),
    ]
}

/// `nk::ColorEditor`: any colour, live, disabled and on glass.
fn color_editor(m: &Model, t: &TypeScale) -> Vec<Node> {
    let any = nk::Column::new(
        "sw/any",
        vec![
            nk::ColorEditor::new("sw/any/editor", "color-edit", m.color).into(),
            nk::ColorEditor::new("sw/any/off", "noop", m.color)
                .enabled(false)
                .into(),
            nk::Label::new("sw/any/said", format!("The editor holds {}", m.color.hex()))
                .style(Type::Small)
                .ink(Ink::Secondary)
                .into(),
        ],
    )
    .gap(Space::S2);
    vec![
        section(
            "sw-any",
            "Any colour: drag the area or the hue, or use the arrows",
            t,
            any.into(),
        ),
        on_tall_glass("sw-any", 320., t, |k| {
            vec![Node::from(nk::ColorEditor::new(k("editor"), "color-edit", m.color)).width(320.)]
        }),
    ]
}

fn sliders(m: &Model, t: &TypeScale) -> Vec<Node> {
    let line = |k: &str, label: &str, s: Node| {
        nk::Row::new(
            format!("sl/{k}/line"),
            vec![
                nk::Label::new(format!("sl/{k}/label"), label)
                    // One column of labels, so every track starts at the same place.
                    .room(vec!["Disabled".into()])
                    .into(),
                s.grow(),
            ],
        )
        .gap(Space::S4)
        .align(Align::Center)
    };
    let s = |k: &str, v: f64| {
        nk::Slider::new(
            format!("sl/{k}"),
            k,
            "noop",
            nk::SliderRange::new(0., 100., 1., v).unit(" %"),
        )
    };
    let states = nk::Column::new(
        "sl/states",
        vec![
            line("min", "At 0", s("min", 0.).into()).into(),
            line("mid", "At 50", s("mid", 50.).into()).into(),
            line("max", "At 100", s("max", 100.).into()).into(),
            line(
                "focus",
                "Focus",
                s("focus", 70.).shown(FixedState::Focus).into(),
            )
            .into(),
            line("off", "Disabled", s("off", 50.).enabled(false).into()).into(),
        ],
    )
    .gap(Space::S3);
    vec![
        section(
            "sl-live",
            &format!("Try it: {:.0} %", m.slider),
            t,
            nk::Column::new(
                "sl/live/col",
                vec![
                    line(
                        "live",
                        "Volume",
                        nk::Slider::new(
                            "sl/live",
                            "Volume",
                            "slider",
                            nk::SliderRange::new(0., 100., 1., m.slider).unit(" %"),
                        )
                        .into(),
                    )
                    .into(),
                ],
            )
            .into(),
        ),
        section("sl-rows", "In a list row", t, slider_rows(m)),
        section("sl-states", "States", t, states.into()),
        on_glass("sl", t, |k| {
            let one = |id: &str, v: f64| {
                nk::Slider::new(k(id), id, "noop", nk::SliderRange::new(0., 100., 1., v))
                    .width(150.)
            };
            vec![
                one("rest", 40.).into(),
                one("focus", 60.).shown(FixedState::Focus).into(),
                one("disabled", 50.).enabled(false).into(),
            ]
        }),
    ]
}

/// Settings' slider rows (VIEW.md §13.7): the kit's slider and its value at a row's end,
/// with its glyphs when it has them; the row itself does not respond.
fn slider_rows(m: &Model) -> Node {
    let row =
        |k: &str, title: &str, action: &str, value: f64, icons: bool, disabled: bool| -> Node {
            let key = format!("sl/r/{k}");
            let mut end = nk::SliderEnd::new(
                format!("{key}/slider"),
                title,
                action,
                nk::SliderRange::new(0., 100., 1., value).unit(" %"),
            )
            .enabled(!disabled);
            if icons {
                end = end.icons([
                    "nd-display-brightness-low".into(),
                    "nd-display-brightness".into(),
                ]);
            }
            setting(key.clone(), title, None)
                .trailing(end)
                .enabled(!disabled)
                .into()
        };
    nk::Column::new(
        "sl/rows",
        vec![
            row("plain", "Plain", "noop", 30., false, false),
            row("live", "Brightness", "bright", m.bright, true, false),
            row("off", "Disabled", "noop", 60., true, true),
            nk::Row::new(
                "sl/r/full",
                vec![
                    nk::SliderEnd::new(
                        "sl/r/full/slider",
                        "Volume",
                        "noop",
                        nk::SliderRange::new(0., 100., 1., 45.).unit(" %"),
                    )
                    .icons(["nd-audio-volume-low".into(), "nd-audio-volume-high".into()])
                    .full_width()
                    .into(),
                ],
            )
            .padding(Padding::symmetric(Space::S3, nk::ListRow::INSET))
            .into(),
        ],
    )
    .into()
}

/// The number field (`nk::NumberField`).
fn numbers(m: &Model, t: &TypeScale) -> Vec<Node> {
    let number = |key: &str, name: &str, value: f64| {
        nk::NumberField::new(key, name, "noop", value).range(1., 99.)
    };
    vec![section(
        "e-numbers",
        "Number field: type it, or Up, Down, Page Up and Page Down, or its − and +",
        t,
        nk::Column::new(
            "e/numbers",
            vec![
                nk::Row::new(
                    "e/copies/line",
                    vec![
                        nk::NumberField::new("e/copies", "Copies", "copies-set", m.copies)
                            .range(1., 99.)
                            .step_names("Fewer copies", "More copies")
                            .into(),
                        nk::Label::new("e/copies/value", format!("Value: {}", m.copies)).into(),
                    ],
                )
                .gap(Space::S4)
                .align(Align::Center)
                .into(),
                nk::Row::new(
                    "e/more-numbers",
                    vec![
                        nk::NumberField::new("e/scale", "Scale", "noop", 1.25)
                            .range(0.5, 3.)
                            .step(0.25)
                            .digits(2)
                            .into(),
                        number("e/number-disabled", "Disabled", 12.)
                            .enabled(false)
                            .into(),
                    ],
                )
                .gap(Space::S4)
                .into(),
            ],
        )
        .gap(Space::S3)
        .into(),
    )]
}

/// The password field in each form it has.
fn passwords() -> Node {
    let line = |label: &str, field: nk::PasswordEntry| -> Node {
        let key = format!("e/password/{label}");
        nk::ListRow::new(key, label).trailing(field).into()
    };
    let field = |key: &str| {
        nk::PasswordEntry::new(format!("e/{key}"), "Password", "noop").placeholder("Password")
    };
    let peek = |f: nk::PasswordEntry| f.peek("Show password", "Hide password", "noop");
    nk::Column::new(
        "e/passwords",
        vec![
            line("Plain", field("password")),
            line("With the eye that shows it", peek(field("password-peek"))),
            line(
                "With its button inside",
                field("password-submit").submit("Unlock", "noop"),
            ),
            line(
                "Made of glass, as the lock screen's",
                peek(field("password-glass").submit("Unlock", "noop")).glass(),
            ),
            line("Disabled", peek(field("password-off")).enabled(false)),
        ],
    )
    .into()
}

/// What the group of glass can show, by its glyph and its words.
const SHOWS: [(&str, &str, &str); 3] = [
    ("desktops", "nd-view-grid", "Desktop 2"),
    ("music", "nd-audio-x-generic", "Clair de lune"),
    ("focus", "nd-notifications-disabled", "Do Not Disturb"),
];
/// A capsule that shows one thing, and a button for each of the others.
fn glass_group(m: &Model) -> Node {
    let (id, glyph, words) = SHOWS[m.shows];
    let shown = nk::Row::new(
        format!("g/group/{id}"),
        vec![
            nk::Image::new(format!("g/group/{id}/glyph"), glyph, 18.).into(),
            nk::Label::new(format!("g/group/{id}/words"), words)
                .style((Type::Body, Weight::Medium))
                .into(),
        ],
    )
    .gap(Space::S2)
    .align(Align::Center)
    .padding(Padding::symmetric(Space::S2, Space::S4));
    let mut row: Vec<Node> = vec![
        nk::Frame::new("g/group/capsule", Corner::Pill, shown)
            .glass()
            .into(),
    ];
    if !m.shows_alone {
        row.extend(SHOWS.iter().enumerate().filter(|(i, _)| *i != m.shows).map(
            |(i, (id, glyph, words))| {
                nk::Button::icon(
                    format!("g/group/to/{id}"),
                    *words,
                    *glyph,
                    format!("shows:{i}"),
                )
                .corner(Corner::Pill)
                .glass()
                .into()
            },
        ));
    }
    nk::GlassGroup::new(
        nk::Row::new("g/group/row", row)
            .gap(Space::S2)
            .align(Align::Center),
    )
    .change(id)
    .into()
}
fn glass(m: &Model, t: &TypeScale) -> Vec<Node> {
    let card = |k: &str, label: &str, corner: Corner| {
        let text = nk::Label::new(format!("g/{k}/text"), label).style((Type::Body, Weight::Medium));
        nk::Frame::new(
            format!("g/{k}"),
            corner,
            nk::Column::new(format!("g/{k}/col"), vec![text.into()])
                .padding(Padding::all(Space::S5)),
        )
    };
    let line = |key: &str, frames: Vec<nk::Frame>| -> Node {
        nk::Row::new(key, frames.into_iter().map(Node::from).collect())
            .gap(Space::S4)
            .into()
    };
    let corners = [
        ("xs", "xs", Corner::Token(Radius::Xs)),
        ("sm", "sm", Corner::Token(Radius::Sm)),
        ("md", "md", Corner::Token(Radius::Md)),
        ("lg", "lg", Corner::Token(Radius::Lg)),
        ("xl", "xl", Corner::Token(Radius::Xl)),
        ("pill", "Pill", Corner::Pill),
    ];
    let lg = Corner::Token(Radius::Lg);
    vec![
        section(
            "g-kinds",
            "The kinds a frame is made of: the common one follows the mode, the Control Center's never does",
            t,
            over_picture(
                "g/kinds",
                (640., 150.),
                line(
                    "g/kinds/row",
                    vec![
                        card("panel", "GlassKind::Panel", lg).glass(),
                        card("cc", "GlassKind::ControlCenter", lg)
                            .glass_kind(nk::GlassKind::ControlCenter),
                    ],
                ),
            ),
        ),
        section(
            "g-corners",
            "Corners",
            t,
            over_picture(
                "g/corners",
                (640., 150.),
                line(
                    "g/corners/row",
                    corners
                        .iter()
                        .map(|(k, l, c)| card(k, l, *c).glass())
                        .collect(),
                ),
            ),
        ),
        section(
            "g-group",
            "A group of glass: press a button and it trades places with the capsule",
            t,
            nk::Column::new(
                "g/group/sample",
                vec![
                    over_picture("g/group", (640., 150.), glass_group(m)),
                    nk::Button::new(
                        "g/group/alone",
                        if m.shows_alone {
                            "Bring the buttons out"
                        } else {
                            "Take the buttons in"
                        },
                        "shows-alone",
                    )
                    .into(),
                ],
            )
            .gap(Space::S3)
            .align(Align::Start)
            .into(),
        ),
        // A pane formed part-way is not a lighter material: it is how every pane looks while
        // it reveals, and how an edit mode shows a free cell.
        section(
            "g-formed",
            "Formed, half-way and at 16 %, as a pane is while it appears",
            t,
            over_picture(
                "g/formed",
                (640., 150.),
                line(
                    "g/formed/row",
                    vec![
                        card("o100", "100 %", lg).glass(),
                        card("o50", "50 %", lg).glass().opacity(0.5),
                        card("o16", "16 %", lg).glass().opacity(0.16),
                    ],
                ),
            ),
        ),
        // `toolkit/tokens/frame.json`, as `Gtk.Frame` and SwiftUI's `GroupBox` do.
        section(
            "g-painted",
            "Without .glass(): a background and a border the kit paints, for a frame on a page",
            t,
            line(
                "g/painted",
                vec![
                    card("p-md", "Corner md", Corner::Token(Radius::Md)),
                    card("p-pill", "Pill", Corner::Pill),
                ],
            ),
        ),
    ]
}

/// Every ink that follows the mode. `Ink::OnColor` is for what lies on a filled disc or pill.
const INKS: [(Ink, &str); 7] = [
    (Ink::Primary, "Primary"),
    (Ink::Secondary, "Secondary"),
    (Ink::Dim, "Dim"),
    (Ink::Disabled, "Disabled"),
    (Ink::Success, "Success"),
    (Ink::Warning, "Warning"),
    (Ink::Danger, "Danger"),
];

fn text(t: &TypeScale) -> Vec<Node> {
    let types = [
        (Type::Title1, "Title 1"),
        (Type::Title2, "Title 2"),
        (Type::Title3, "Title 3"),
        (Type::Subtitle, "Subtitle"),
        (Type::Body, "Body"),
        (Type::Small, "Small"),
        (Type::Caption, "Caption"),
        (Type::Mini, "Mini"),
    ];
    // A column per weight, headed by its name and its value as the kit sets it (`fw-*`); the
    // type scale down each one, so a row is one size in every weight.
    let weights = [
        (Weight::Regular, "Regular"),
        (Weight::Medium, "Medium"),
        (Weight::Semibold, "Semibold"),
        (Weight::Bold, "Bold"),
    ];
    let scale: Vec<Node> = vec![
        nk::Row::new(
            "t/scale",
            weights
                .iter()
                .map(|(w, wn)| {
                    let head = format!("{wn} {}", t.style(Type::Body, *w).weight);
                    let mut cells: Vec<Node> = vec![
                        nk::Label::new(format!("t/{wn}/head"), head)
                            .style((Type::Caption, Weight::Semibold))
                            .ink(Ink::Secondary)
                            .into(),
                    ];
                    cells.extend(types.iter().enumerate().map(|(i, (ty, name))| {
                        Node::from(
                            nk::Label::new(format!("t/{i}/{wn}"), *name).style(t.style(*ty, *w)),
                        )
                    }));
                    Node::from(nk::Column::new(format!("t/{wn}"), cells).gap(Space::S2))
                })
                .collect(),
        )
        .gap(Space::S6)
        .into(),
    ];
    let inks = row(
        "t/inks",
        INKS.iter()
            .map(|(ink, n)| nk::Label::new(format!("t/ink/{n}"), *n).ink(*ink))
            .map(Node::from)
            .collect(),
    );
    let long = "Text from outside is wrapped to the lines it is given and ends in an ellipsis; \
        its whole text stays with the readers. An interface label is one line and never cut: \
        a label that does not fit is a wording problem, not a layout one.";
    vec![
        section(
            "t-scale",
            "Type scale × weight",
            t,
            nk::Column::new("t/scale/col", scale).into(),
        ),
        section("t-inks", "Inks", t, inks),
        section(
            "t-lines",
            "Wrapped to two lines",
            t,
            nk::Label::new("t/long", long).lines(2).into(),
        ),
    ]
}

/// The image cropper's sample: a landscape drawn here, so the gallery needs no file.
pub const PHOTO: (u32, u32) = (600, 400);
pub const PHOTO_ID: &str = "gallery-photo";
pub const AVATAR_ID: &str = "gallery-avatar";
fn photo_pixel(x: f64, y: f64) -> [u8; 4] {
    let (w, h) = (f64::from(PHOTO.0), f64::from(PHOTO.1));
    let hill = h * 0.68 + 26. * (x / w * std::f64::consts::TAU * 1.5).sin();
    if y > hill {
        let shade = ((y - hill) / 3.).min(60.) as u8;
        return [40, 140 - shade, 60, 255];
    }
    if (x - 420.).powi(2) + (y - 130.).powi(2) < 55f64.powi(2) {
        return [250, 210, 80, 255];
    }
    let t = (y / hill).clamp(0., 1.);
    let mix = |a: f64, b: f64| (a + (b - a) * t) as u8;
    [mix(70., 240.), mix(120., 170.), mix(200., 120.), 255]
}
/// The sample photo, the avatar `crop` makes of it, and the picture grid's samples decoded at
/// `decode` (the kit's `picture.grid.decode`), by their picture identifiers.
pub fn photo_pictures(
    crop: nk::Crop,
    decode: (u16, u16),
) -> std::collections::HashMap<String, std::sync::Arc<nk_render::Raster>> {
    let raster = |w: u32, h: u32, at: &dyn Fn(u32, u32) -> [u8; 4]| {
        let mut px = Vec::with_capacity((w * h * 4) as usize);
        for y in 0..h {
            for x in 0..w {
                px.extend_from_slice(&at(x, y));
            }
        }
        std::sync::Arc::new(nk_render::Raster::from_rgba(w as u16, h as u16, px).unwrap())
    };
    let photo = raster(PHOTO.0, PHOTO.1, &|x, y| {
        photo_pixel(f64::from(x), f64::from(y))
    });
    let crop = crop.kept(PHOTO);
    let side = 96;
    let avatar = raster(side, side, &|x, y| {
        let at = |i: u32, from: f64| from + (f64::from(i) + 0.5) / f64::from(side) * crop.side;
        photo_pixel(at(x, crop.x), at(y, crop.y))
    });
    let mut all: std::collections::HashMap<_, _> =
        [(PHOTO_ID.to_owned(), photo), (AVATAR_ID.to_owned(), avatar)].into();
    // The grid's: the same landscape in other lights, at the grid's decode size.
    let (w, h) = (u32::from(decode.0), u32::from(decode.1));
    for (n, (_, light)) in SAMPLES.iter().enumerate() {
        let sample = raster(w, h, &|x, y| {
            let at = |i: u32, of: u32, across: u32| {
                (f64::from(i) + 0.5) / f64::from(of) * f64::from(across)
            };
            let [r, g, b, a] = photo_pixel(at(x, w, PHOTO.0), at(y, h, PHOTO.1));
            let tint = |c: u8, k: f64| (f64::from(c) * k).min(255.) as u8;
            [tint(r, light[0]), tint(g, light[1]), tint(b, light[2]), a]
        });
        all.insert(sample_id(n), sample);
    }
    // The window chooser page's windows and their app's icon.
    all.extend(crate::chooser_page::pictures());
    all
}
/// The picture grid's samples: a name and the light each channel is scaled by.
const SAMPLES: [(&str, [f64; 3]); 6] = [
    ("Day", [1., 1., 1.]),
    ("Dusk", [1.2, 0.75, 0.6]),
    ("Sea", [0.55, 0.9, 1.25]),
    ("Night", [0.35, 0.4, 0.7]),
    ("Violet", [1.0, 0.55, 1.2]),
    ("Grey", [0.8, 0.8, 0.8]),
];
fn sample_id(n: usize) -> String {
    format!("gallery-sample-{n}")
}
fn sample_pictures() -> Vec<(String, String)> {
    SAMPLES
        .iter()
        .enumerate()
        .map(|(n, (name, _))| (sample_id(n), (*name).to_owned()))
        .collect()
}

/// `nk::Picture` and `nk::PictureGrid` (#1146): a picture at a size, and pictures to choose
/// one of, as Settings' Wallpaper shows them; the grid in every state, and one to try.
fn pictures(m: &Model, t: &TypeScale, k: &nk::shell::PictureStyle) -> Vec<Node> {
    let grid = |key: &str, chosen, on: bool, shown: &[(usize, FixedState)], action: &str| {
        let name = if action == "noop" {
            "Sample pictures"
        } else {
            "Pictures to try"
        };
        let mut g = nk::PictureGrid::new(
            format!("pg/{key}"),
            name,
            action,
            sample_pictures(),
            chosen,
            3,
        )
        .enabled(on);
        for (i, s) in shown {
            g = g.sample_state(*i, *s);
        }
        g.into()
    };
    let frames = row(
        "pic/frames",
        vec![
            sample(
                "pic/photo",
                "A picture, 320 × 180",
                nk::Picture::new("pic/photo/p", PHOTO_ID, "A landscape", (320., 180.)).into(),
            ),
            sample(
                "pic/missing",
                "Not supplied yet",
                nk::Picture::new("pic/missing/p", "gallery-none", "Not supplied", (160., 90.))
                    .into(),
            ),
            sample(
                "pic/cover",
                "In a corner of its own",
                nk::Picture::new("pic/cover/p", PHOTO_ID, "A cover", (90., 90.))
                    .corner(Corner::Token(Radius::Md))
                    .into(),
            ),
            sample(
                "pic/icon",
                "A glyph in its place",
                nk::Picture::new("pic/icon/p", "gallery-none", "", (90., 90.))
                    .corner(Corner::Token(Radius::Md))
                    .icon("nd-audio-x-generic", 32.)
                    .into(),
            ),
        ],
    );
    let states = nk::Column::new(
        "pg/states",
        vec![
            row(
                "pg/states/a",
                vec![
                    sample(
                        "pg/rest",
                        "Rest: the first chosen",
                        grid("rest", Some(0), true, &[], "noop"),
                    ),
                    sample(
                        "pg/hover",
                        "Hover and pressed: the second and third",
                        grid(
                            "hover",
                            Some(0),
                            true,
                            &[(1, FixedState::Hover), (2, FixedState::Press)],
                            "noop",
                        ),
                    ),
                ],
            ),
            row(
                "pg/states/b",
                vec![
                    sample(
                        "pg/focus",
                        "Focus: the fifth",
                        grid("focus", Some(0), true, &[(4, FixedState::Focus)], "noop"),
                    ),
                    sample(
                        "pg/off",
                        "Disabled",
                        grid("off", Some(0), false, &[], "noop"),
                    ),
                ],
            ),
        ],
    )
    .gap(Space::S5);
    let chosen = m
        .picture
        .and_then(|i| SAMPLES.get(i))
        .map_or("none", |(name, _)| *name);
    let live = nk::Column::new(
        "pg/try",
        vec![
            grid("live", m.picture, true, &[], "picture"),
            nk::Label::new("pg/try/said", format!("Try it: {chosen}"))
                .style(Type::Small)
                .ink(Ink::Secondary)
                .into(),
        ],
    )
    .gap(Space::S3);
    let (tw, th) = k.grid.tile();
    vec![
        section("pic-frames", "Picture", t, frames),
        section("pg-states", "Picture grid in every state", t, states.into()),
        section(
            "pg-live",
            "Try it: click one, or Tab to it, move with the arrows and press Space",
            t,
            live.into(),
        ),
        on_tall_glass("pg", 200., t, |_| {
            vec![grid("glass", Some(0), true, &[], "noop")]
        }),
        nk::Label::new(
            "pic/note",
            format!(
                "nk::Picture: the raster supplied under its identifier, filling its frame and cut to its corner, in the kit's border; heard as an image. nk::PictureGrid: tiles of {tw} × {th} in rows, {} apart; a list box of options to a reader. The arrows move the focus and never choose.",
                k.grid.gap
            )).style(Type::Small)
        .ink(Ink::Secondary)
        .lines(4)
        .into(),
    ]
}

fn icons(t: &TypeScale) -> Vec<Node> {
    let names = [
        "nd-system-search",
        "nd-notifications",
        "nd-network-wireless",
        "nd-bluetooth-active",
        "nd-audio-volume-high",
        "nd-night-light",
        "nd-user-trash",
        "nd-system-shutdown",
    ];
    let sizes = [16., 20., 24., 32.];
    let rows = sizes
        .iter()
        .map(|s| {
            let mut items: Vec<Node> = vec![
                nk::Label::new(format!("i/{s}/label"), format!("{s:.0} px"))
                    .style(Type::Small)
                    .ink(Ink::Dim)
                    .into(),
            ];
            items.extend(
                names
                    .iter()
                    .map(|n| nk::Image::new(format!("i/{s}/{n}"), *n, *s).into()),
            );
            row(&format!("i/{s}"), items)
        })
        .collect();
    let inks = row(
        "i/inks",
        INKS.iter()
            .map(|(ink, n)| {
                sample(
                    &format!("i/ink/{n}"),
                    n,
                    nk::Image::new(format!("i/ink/{n}"), "nd-ai", 24.)
                        .ink(*ink)
                        .into(),
                )
            })
            .collect(),
    );
    vec![
        section(
            "i-sizes",
            "Interface glyphs (nd-) by size",
            t,
            nk::Column::new("i/sizes", rows).gap(Space::S3).into(),
        ),
        section("i-inks", "Inks", t, inks),
    ]
}

/// `nk::Avatar`, `nk::ImageCropper` and `nk::FilmStrip`.
fn people(m: &Model, t: &TypeScale) -> Vec<Node> {
    let person = |name: &str| {
        let key = format!("i/avatar/{name}");
        let shown = if name.is_empty() { "No name yet" } else { name };
        let avatar = nk::Avatar::new(format!("{key}/avatar"), name, 48.);
        sample(&key, shown, avatar.into())
    };
    vec![
        section(
            "i-avatars",
            "Avatar: the picture or, without one, the name's initials; with the mark",
            t,
            row(
                "i/avatars",
                vec![
                    sample(
                        "i/avatar/large",
                        "80 px",
                        nk::Avatar::new("i/avatar/80", "Ada Lovelace", 80.).into(),
                    ),
                    sample(
                        "i/avatar/picture",
                        "Picture",
                        nk::Avatar::new("i/avatar/pic", "Ada Lovelace", 48.)
                            .picture(Some(AVATAR_ID))
                            .into(),
                    ),
                    sample(
                        "i/avatar/mark",
                        "Marked",
                        nk::Avatar::new("i/avatar/marked", "Ada Lovelace", 48.)
                            .picture(Some(AVATAR_ID))
                            .mark(true)
                            .into(),
                    ),
                    sample(
                        "i/avatar/mark-initials",
                        "Marked, no picture",
                        nk::Avatar::new("i/avatar/marked-initials", "Ada Lovelace", 48.)
                            .mark(true)
                            .into(),
                    ),
                    person("Ada Lovelace"),
                    person("Grace Hopper"),
                    person("山田 太郎"),
                    person(""),
                ],
            ),
        ),
        section(
            "i-cropper",
            "Image cropper: drag the picture or use the arrows, the slider zooms; the avatar shows the square",
            t,
            nk::Column::new(
                "i/cropper",
                vec![
                    row(
                        "i/cropper/live-row",
                        vec![
                            nk::ImageCropper::new(
                                "i/cropper/live",
                                "Photo",
                                "Zoom",
                                "crop",
                                PHOTO_ID,
                                PHOTO,
                                m.crop,
                            )
                            .description("Drag it, or use the arrow keys")
                            .into(),
                            sample(
                                "i/cropper/avatar",
                                &format!(
                                    "{:.0} px from {:.0}, {:.0}",
                                    m.crop.side, m.crop.x, m.crop.y
                                ),
                                nk::Avatar::new("i/cropper/avatar/pic", "", 96.)
                                    .picture(Some(AVATAR_ID))
                                    .into(),
                            ),
                        ],
                    ),
                    sample(
                        "i/cropper/off",
                        "Disabled",
                        nk::ImageCropper::new(
                            "i/cropper/disabled",
                            "Photo",
                            "Zoom",
                            "crop-off",
                            PHOTO_ID,
                            PHOTO,
                            nk::Crop::whole(PHOTO).zoomed(PHOTO, 2.),
                        )
                        .enabled(false)
                        .into(),
                    ),
                ],
            )
            .gap(Space::S5)
            .into(),
        ),
        on_glass("i-avatars", t, |k| {
            vec![
                nk::Avatar::new(k("picture"), "Ada Lovelace", 48.)
                    .picture(Some(AVATAR_ID))
                    .into(),
                nk::Avatar::new(k("initials"), "Ada Lovelace", 48.).into(),
                nk::Avatar::new(k("none"), "", 48.).into(),
            ]
        }),
        section(
            "film-strip",
            "Film strip: scroll it, click one, or Tab to it and move with the arrows",
            t,
            nk::FilmStrip::new(
                "film",
                "Frames to try",
                "film",
                (0..4 * SAMPLES.len()).map(|i| {
                    let n = i % SAMPLES.len();
                    (
                        sample_id(n),
                        format!("{} {}", SAMPLES[n].0, i + 1),
                        String::new(),
                    )
                }),
                Some(m.film),
                72.,
            )
            .into(),
        ),
    ]
}

/// A small card for the layout samples: a group, not glass.
fn block(key: &str, label: &str) -> Node {
    nk::Group::new(
        key,
        nk::Column::new(
            format!("{key}/col"),
            vec![
                nk::Label::new(format!("{key}/text"), label)
                    .style((Type::Small, Weight::Medium))
                    .into(),
            ],
        )
        .padding(Padding::symmetric(Space::S2, Space::S3)),
    )
    .into()
}

fn layout(m: &Model, t: &TypeScale) -> Vec<Node> {
    let mut out: Vec<Node> = vec![];
    for (i, s) in Space::ALL.iter().enumerate() {
        let name = format!("{s:?}");
        out.push(
            nk::Row::new(
                format!("l/gap/{i}"),
                vec![
                    nk::Label::new(format!("l/gap/{i}/label"), format!("Gap {name}"))
                        .style(Type::Small)
                        .ink(Ink::Dim)
                        .into(),
                    block(&format!("l/gap/{i}/a"), "A"),
                    block(&format!("l/gap/{i}/b"), "B"),
                    block(&format!("l/gap/{i}/c"), "C"),
                ],
            )
            .gap(*s)
            .align(Align::Center)
            .into(),
        );
    }
    for (k, j) in [
        ("start", Justify::Start),
        ("center", Justify::Center),
        ("end", Justify::End),
    ] {
        out.push(
            nk::Row::new(
                format!("l/j/{k}"),
                vec![
                    block(&format!("l/j/{k}/a"), &format!("Justify {k}")),
                    block(&format!("l/j/{k}/b"), "B"),
                ],
            )
            .gap(Space::S2)
            .justify(j)
            .into(),
        );
    }
    out.push(
        nk::Row::new(
            "l/spacer",
            vec![
                block("l/spacer/a", "Start"),
                nk::Spacer::new("l/spacer/gap").into(),
                block("l/spacer/b", "A spacer between"),
            ],
        )
        .gap(Space::S2)
        .into(),
    );
    // `nk::Separator`: the kit's one line, across between two blocks one under the other,
    // and down between two beside each other.
    out.push(
        nk::Column::new(
            "l/separator",
            vec![
                block("l/separator/above", "Above a separator"),
                nk::Separator::new("l/separator/across").into(),
                nk::Row::new(
                    "l/separator/pair",
                    vec![
                        block("l/separator/left", "Left"),
                        nk::Separator::vertical("l/separator/down").into(),
                        block("l/separator/right", "Right of a vertical one"),
                    ],
                )
                .gap(Space::S2)
                .into(),
            ],
        )
        .gap(Space::S2)
        .into(),
    );
    // `nk::Paned`: two panes and the divider between them, its length the model's.
    out.push(
        nk::Paned::new(
            "l/paned",
            "Sample split",
            "split-set",
            block(
                "l/paned/start",
                "Drag the line, or Tab to it and use the arrows",
            ),
            block(
                "l/paned/end",
                &format!("The start pane is {:.0} px", m.split),
            ),
        )
        .position(m.split)
        .height(120.)
        .into(),
    );
    // `nk::ActionBar`: commands at its start, middle and end, its line above it.
    let command = |k: &str, label: &str| -> Node {
        nk::Button::new(format!("l/bar/{k}"), label, "noop").into()
    };
    out.push(
        nk::Column::new(
            "l/bar/view",
            vec![
                block("l/bar/content", "What the bar serves"),
                nk::ActionBar::new("l/bar", "Sample commands")
                    .start(command("add", "Add"))
                    .start(command("remove", "Remove"))
                    .center(
                        nk::Label::new("l/bar/count", "3 items")
                            .style(Type::Small)
                            .ink(Ink::Dim),
                    )
                    .end(command("done", "Done"))
                    .into(),
                nk::Spacer::new("l/bar/between").height(24.).into(),
                nk::ActionBar::new("l/top", "Sample commands over their content")
                    .top()
                    .start(nk::Button::new("l/top/new", "New", "noop"))
                    .end(nk::Button::new("l/top/sort", "Sort", "noop"))
                    .into(),
                block("l/top/content", "Under it, with .top()"),
            ],
        )
        .into(),
    );
    // `nk::FlowBox`: tags that go on to a new line when the row is full.
    let tags = [
        "Wayland",
        "Rust",
        "Glass",
        "Kit",
        "Compositor",
        "Arch Linux",
        "Accessibility",
        "Tokens",
        "Gallery",
        "Readers",
    ];
    out.push(
        nk::FlowBox::new(
            "l/flow",
            tags.iter()
                .enumerate()
                .map(|(i, tag)| nk::Button::new(format!("l/flow/{i}"), *tag, "noop").into())
                .collect(),
        )
        .name("Sample tags")
        .width(360.)
        .into(),
    );
    // One section for each thing shown, in the order they were made above.
    let mut out = out.into_iter();
    [
        ("Gaps, from the spacing tokens", Space::ALL.len()),
        ("Start, centre, end, and a spacer between", 4),
        ("Separators", 1),
        ("Paned: two panes and the line between them", 1),
        ("Action bar", 1),
        ("Flow box: goes on to a new line when the row is full", 1),
    ]
    .into_iter()
    .enumerate()
    .map(|(i, (title, n))| samples(&format!("l{i}"), title, t, out.by_ref().take(n).collect()))
    .collect()
}

fn scroll() -> Vec<Node> {
    let mut out: Vec<Node> = vec![nk::Label::new(
        "sc/note",
        "This page is the scroll region: the content scrolls under the wheel, Page Up and Page Down, Ctrl+Home and Ctrl+End, and its bar shows while it moves.")
    .lines(3)
    .into()];
    out.extend((1..=30).map(|i| block(&format!("sc/{i}"), &format!("Row {i}"))));
    out
}

fn constraints(m: &Model) -> Vec<Node> {
    use nk::constraint::{Item, Rule::*};
    let toggle = if m.long_title {
        "Shorten title"
    } else {
        "Show full document title"
    };
    let title = if m.long_title {
        "Design review for the next desktop release"
    } else {
        "Design review"
    };
    let layout = nk::ConstraintLayout::new(
        "rel/layout",
        vec![
            Item::new(
                nk::Button::new("rel/back", "Reset", "short-title").enabled(m.long_title),
                Start,
                Center,
            ),
            Item::new(
                nk::Label::new("rel/title", title).wrap(),
                Between("rel/back".into(), "rel/toggle".into(), Space::S3),
                Center,
            ),
            Item::new(
                nk::Button::new("rel/toggle", toggle, "toggle-title"),
                End,
                Center,
            ),
        ],
    )
    .expect("gallery title constraints");
    vec![layout.into(), nk::Label::new("rel/note","Change the title or resize the window. The title uses the space between the two buttons.").ink(Ink::Secondary).into()]
}

fn overlay() -> Vec<Node> {
    let base = nk::Group::new(
        "o/base",
        nk::Column::new(
            "o/base/col",
            vec![
                nk::Label::new("o/base/text", "The base gives the size")
                    .style((Type::Body, Weight::Medium))
                    .into(),
                nk::Label::new(
                    "o/base/room",
                    "Layers lie over it, placed by alignment and inset.",
                )
                .style(Type::Small)
                .ink(Ink::Secondary)
                .reserve(5)
                .into(),
            ],
        )
        .padding(Padding::all(Space::S5)),
    );
    // What lies over the base is glass, as anything over content is.
    let tag = |k: &str, glyph: &str| nk::Button::icon(format!("o/{k}"), k, glyph, "noop").glass();
    let layered = nk::Overlay::new("o/overlay", base)
        .layer(
            Align::End,
            Align::Start,
            Padding::all(Space::S2),
            tag("top-end", "nd-user-trash"),
        )
        .layer(
            Align::Start,
            Align::End,
            Padding::all(Space::S2),
            tag("bottom-start", "nd-pan-start"),
        )
        .layer(
            Align::Center,
            Align::Center,
            Padding::default(),
            tag("centre", "nd-ai"),
        );
    vec![
        layered.into(),
        nk::Label::new(
            "o/note",
            "Layers placed by alignment and inset, as the CC's remove marks are.",
        )
        .style(Type::Small)
        .ink(Ink::Secondary)
        .into(),
    ]
}

fn grid(s: &nk::shell::TileStyle) -> Vec<Node> {
    let tile = |k: &str, at: (usize, usize), span: (usize, usize)| Cell {
        at,
        span,
        child: block(&format!("gr/{k}"), &format!("{}×{}", span.0, span.1)),
    };
    // The Control Center's grid as it is: its four columns, its cell and gap from the tile
    // tokens (`toolkit/tokens/tile.json`), and every size a tile has there, the 4×1 included.
    vec![
        nk::Grid::new(
            "gr/grid",
            4,
            s.cell,
            s.gap,
            vec![
                tile("single", (0, 0), (1, 1)),
                tile("wide", (1, 0), (2, 1)),
                tile("single2", (3, 0), (1, 1)),
                tile("tall", (0, 1), (1, 2)),
                tile("square", (1, 1), (2, 2)),
                tile("single3", (3, 1), (1, 1)),
                tile("single4", (3, 2), (1, 1)),
                tile("full", (0, 3), (4, 1)),
            ],
        )
        .into(),
        nk::Label::new(
            "gr/note",
            "Square cells, and pieces of one or more of them: 1×1, 2×1, 1×2, 2×2 and 4×1. Where each goes is the surface's to decide (VIEW.md §12.4).").style(Type::Small)
        .ink(Ink::Secondary)
        .lines(2)
        .into(),
    ]
}

/// The kit's icon item (#1168): `nk::shell::IconItem` on `nk::Grid`, Apps' tile, with its tokens
/// (`toolkit/tokens/icon-grid.json`): the icon, the name under it (one line, ended in an
/// ellipsis), one marked new. Here the icons are themed glyphs; Apps paints app icons in the
/// same slot.
fn icon_items(m: &Model, t: &TypeScale, s: &nk::shell::IconGridStyle) -> Vec<Node> {
    let base = t.style(Type::Body, Weight::Regular);
    let items = [
        ("Files", "nd-folder"),
        ("Settings", "nd-preferences-system"),
        ("Notifications", "nd-notifications"),
        ("Keyboard", "nd-input-keyboard"),
        ("Control Center", "nd-control-center"),
        ("Apps", "nd-view-grid"),
        ("A name far too long to fit", "nd-hand"),
    ];
    // As many across as the page has room for at the window's first size, as the panel of Apps
    // does on a small output.
    let columns = s.columns.min(5);
    let cells = items
        .iter()
        .enumerate()
        .map(|(n, (name, icon))| {
            let item =
                nk::shell::IconItem::new(format!("ig-{n}"), *name, "press", s, &base).icon(*icon);
            nk::Cell {
                at: (n % columns, n / columns),
                span: (1, 1),
                child: if n == 1 { item.new_mark("new") } else { item }.into(),
            }
        })
        .collect();
    let width = columns as f64 * s.cell + (columns as f64 - 1.) * s.gap;
    vec![
        section(
            "ig-grid",
            "Icon items, one marked new, one name too long",
            t,
            nk::Grid::new("ig/grid", columns, s.cell, s.gap, cells)
                .width(width)
                .into(),
        ),
        nk::Label::new(
            "ig/note",
            format!(
                "nk::shell::IconItem: an icon with its name under it, the whole of it one control in a square cell; a dot by the icon when new. nk::shell::icon_grid_layout places a panel of them under a floating search: at most {} × {}, the same panel on any larger output. Presses: {}.",
                s.columns, s.rows, m.presses
            )).style(Type::Small)
        .ink(Ink::Secondary)
        .lines(4)
        .into(),
    ]
}

/// The kit's notification card (#1156 step 3, point 5): `nk::shell::NotificationCard` folded, open
/// with its actions, fronting a group and with an error, at the notification centre's width
/// (the tile grid's) with its tokens (`toolkit/tokens/notification.json`). Here the
/// icons are themed glyphs and the thumbnail a sample picture; a surface can paint those slots
/// itself.
fn notifications(m: &Model, t: &TypeScale, k: &Measures) -> Vec<Node> {
    let base = t.style(Type::Body, Weight::Regular);
    let s = k.notification;
    let width = 4. * k.tile.cell + 3. * k.tile.gap;
    let card = |id: &str, title: &str, age: &str, icon: &str| {
        nk::shell::NotificationCard::new(format!("no-{id}"), title, age, s, &base)
            .icon(icon)
            .open("press", title)
            .close("press", "Close notification")
    };
    let body = "The quarterly report is ready to review. Open it to see the figures and the notes left for you.";
    let cards: Vec<Node> = vec![
        card("folded", "Report ready", "5 min", "nd-folder")
            .body(body)
            .more(false, "press")
            .thumbnail_picture(sample_id(0))
            .into(),
        card("open", "New message", "now", "nd-notifications")
            .body("Are we still on for tomorrow at ten?")
            .more(true, "press")
            .actions(vec![
                nk::shell::NotificationAction {
                    key: "no-open/act/reply".into(),
                    label: "Reply".into(),
                    action: "press".into(),
                },
                nk::shell::NotificationAction {
                    key: "no-open/act/mark".into(),
                    label: "Mark as read".into(),
                    action: "press".into(),
                },
            ])
            .into(),
        card("group", "Download complete", "1 h", "nd-clipboard-list")
            .body("Report.pdf, 40 MB")
            .count(3)
            .into(),
        card("error", "Backup", "2 h", "nd-dialog-information")
            .body("Nightly backup to the external disk.")
            .error("The disk could not be found.")
            .into(),
        card("banner", "Incoming call", "now", "nd-hand")
            .body("Ana is calling.")
            .actions(vec![
                nk::shell::NotificationAction {
                    key: "no-banner/act/answer".into(),
                    label: "Answer".into(),
                    action: "press".into(),
                },
                nk::shell::NotificationAction {
                    key: "no-banner/act/decline".into(),
                    label: "Decline".into(),
                    action: "press".into(),
                },
            ])
            .actions_shown()
            .announced(false)
            .into(),
    ];
    vec![
        section(
            "no-cards",
            "Folded, open with its actions, fronting a group, with an error, as a banner",
            t,
            over_picture(
                "no/list",
                (width + 48., 560.),
                nk::Column::new("no/list", cards)
                    .gap(Space::S4)
                    .width(width)
                    .into(),
            ),
        ),
        nk::Label::new(
            "no/note",
            format!(
                "nk::shell::NotificationCard: the app's icon, the title with its age (a chevron in its place on hover when it opens), the body, a thumbnail or a picture across the open card, its actions and its close on hover; the whole card one control, a swipe its close. As a banner its actions show unopened and a reader is told of it. Icons and pictures are slots the surface paints. Presses: {}.",
                m.presses
            )).style(Type::Small)
        .ink(Ink::Secondary)
        .lines(4)
        .into(),
    ]
}

/// The kit's tiles (#1156 step 4): `nk::shell::Tile` in each of its contents and `nk::shell::SliderTile`, on
/// the tile grid with its tokens (`toolkit/tokens/tile.json`) — the Control Center's tiles,
/// usable by any surface.
/// Room for `columns` × `rows` tiles and a margin around them.
fn grid_size(s: &nk::shell::TileStyle, columns: usize, rows: usize) -> (f64, f64) {
    let side = |n: usize| n as f64 * s.cell + (n - 1) as f64 * s.gap + 48.;
    (side(columns), side(rows))
}
fn tiles(m: &Model, t: &TypeScale, s: &nk::shell::TileStyle) -> Vec<Node> {
    use nk::shell::{TileAction, TileContent, TileSize};
    let base = t.style(Type::Body, Weight::Regular);
    let action = |k: &str, icon: &str, name: &str, primary: bool| TileAction {
        key: format!("ti/{k}").into(),
        action: "press".into(),
        icon: icon.into(),
        name: name.into(),
        enabled: true,
        primary,
    };
    // Each player tile has keys of its own: the page's keys are unique.
    let player = |id: &str| TileContent::Picture {
        picture: (id != "wide-player").then(|| PHOTO_ID.to_owned()),
        icon: "nd-audio-x-generic".into(),
        title: "Song title".into(),
        subtitle: "Artist".into(),
        actions: vec![
            action(
                &format!("{id}/prev"),
                "nd-media-skip-backward",
                "Previous",
                false,
            ),
            action(
                &format!("{id}/play"),
                "nd-media-playback-start",
                "Play",
                true,
            ),
            action(
                &format!("{id}/next"),
                "nd-media-skip-forward",
                "Next",
                false,
            ),
        ],
    };
    let cell = |at: (usize, usize), span: (usize, usize), child: Node| Cell { at, span, child };
    let tile = |id: &str, size: TileSize, content: TileContent| {
        nk::shell::Tile::new(format!("ti-{id}"), size, content, s, &base)
    };
    let grid = nk::Grid::new(
        "ti/grid",
        4,
        s.cell,
        s.gap,
        vec![
            cell(
                (0, 0),
                (1, 1),
                tile(
                    "focus",
                    TileSize::Single,
                    TileContent::Icon("nd-notifications-disabled".into()),
                )
                .control("ti/focus", "Focus")
                .action("toggle")
                .toggle(m.toggle)
                .into(),
            ),
            cell(
                (1, 0),
                (2, 1),
                tile(
                    "bt",
                    TileSize::Wide,
                    TileContent::Badge {
                        icon: "nd-bluetooth-active".into(),
                        title: "Bluetooth".into(),
                        subtitle: if m.toggle { "On" } else { "Off" }.into(),
                        toggle: Some("ti/bt/badge".into()),
                        lit: m.toggle,
                    },
                )
                .control("ti/bt", "Bluetooth")
                .action("press")
                .into(),
            ),
            cell(
                (3, 0),
                (1, 1),
                tile("cover", TileSize::Single, player("cover"))
                    .control("ti/cover", "Now playing")
                    .action("press")
                    .into(),
            ),
            cell(
                (0, 1),
                (1, 2),
                nk::shell::SliderTile::new(
                    "ti-tall",
                    TileSize::Tall,
                    "ti/tall",
                    nk::SliderRange::new(0., 100., 5., m.tile).unit("%"),
                    ("nd-display-brightness-low", 14., "nd-display-brightness"),
                    s,
                    &base,
                )
                .named("Brightness", "tile")
                .into(),
            ),
            cell(
                (1, 1),
                (2, 2),
                tile("player", TileSize::Square, player("player"))
                    .control("ti/player", "Now playing")
                    .action("press")
                    .into(),
            ),
            cell(
                (3, 1),
                (1, 1),
                tile(
                    "icon",
                    TileSize::Single,
                    TileContent::Icon("nd-screenshot".into()),
                )
                .control("ti/icon", "Screenshot")
                .action("press")
                .into(),
            ),
            cell(
                (0, 3),
                (4, 1),
                nk::shell::SliderTile::new(
                    "ti-full",
                    TileSize::Full,
                    "ti/full",
                    nk::SliderRange::new(0., 100., 5., m.tile).unit("%"),
                    ("nd-audio-volume-low", 16., "nd-audio-volume-high"),
                    s,
                    &base,
                )
                .named("Volume", "tile")
                .into(),
            ),
            cell(
                (0, 4),
                (2, 1),
                tile(
                    "download",
                    TileSize::Wide,
                    TileContent::Picture {
                        picture: None,
                        icon: "nd-audio-x-generic".into(),
                        title: "Report.pdf".into(),
                        subtitle: "12 of 40 MB".into(),
                        actions: vec![action("pause", "nd-media-playback-pause", "Pause", true)],
                    },
                )
                .control("ti/download", "Report.pdf")
                .action("press")
                .into(),
            ),
            cell(
                (2, 4),
                (2, 1),
                tile("wide-player", TileSize::Wide, player("wide-player"))
                    .control("ti/wide-player", "Now playing")
                    .action("press")
                    .into(),
            ),
        ],
    );
    vec![
        section(
            "ti-grid",
            "Every content and size, on the tile grid: white text in both modes",
            t,
            over_picture("ti/grid", grid_size(s, 4, 5), grid.into()),
        ),
        nk::Label::new(
            "ti/note",
            format!(
                "nk::shell::Tile: a glyph, a badge with its titles, a picture with up to three actions (a player, a download), or its surface's own content; the whole tile one control, a toggle or not. nk::shell::SliderTile: 4×1 and 1×2, the value said beside it or on it. Presses: {}.",
                m.presses
            )).style(Type::Small)
        .ink(Ink::Secondary)
        .lines(4)
        .into(),
    ]
}

fn reveal(m: &Model) -> Vec<Node> {
    vec![
        nk::Row::new(
            "r/toggle/line",
            vec![
                nk::Button::new("r/toggle", if m.open { "Close" } else { "Open" }, "reveal").into(),
            ],
        )
        .into(),
        nk::Revealer::new(
            "r/reveal",
            m.open,
            nk::Group::new(
                "r/pane",
                nk::Column::new(
                    "r/col",
                    vec![
                        nk::Label::new("r/title", "Revealed")
                            .style((Type::Subtitle, Weight::Semibold))
                            .into(),
                        nk::Label::new(
                            "r/body",
                            "It unrolls downward in place, and what is under it moves with it.",
                        )
                        .lines(2)
                        .into(),
                    ],
                )
                .gap(Space::S2)
                .padding(Padding::all(Space::S5)),
            ),
        )
        .into(),
        block("r/below", "Below the reveal"),
    ]
}

fn disclosures(m: &Model, t: &TypeScale) -> Vec<Node> {
    let sample = |key: &str, label: &str, open: bool| nk::Expander::new(key, label, "noop", open);
    let states = nk::Column::new(
        "d/states",
        vec![
            sample("d/closed", "Closed", false).into(),
            sample("d/open", "Expanded", true).into(),
            sample("d/hover", "Hover", false)
                .shown(FixedState::Hover)
                .into(),
            sample("d/press", "Pressed", true)
                .shown(FixedState::Press)
                .into(),
            sample("d/focus", "Focus", false)
                .shown(FixedState::Focus)
                .into(),
            sample("d/disabled", "Disabled", false)
                .enabled(false)
                .into(),
        ],
    );
    let live = nk::Expander::new("d/live", "Advanced", "disclosure", m.expanded).child(
        nk::Column::new(
            "d/details",
            vec![
                nk::Label::new(
                    "d/explanation",
                    "The model owns expansion; the component reports its new value.",
                )
                .lines(2)
                .into(),
                nk::Button::new("d/child", "Revealed action", "press").into(),
            ],
        )
        .gap(Space::S3)
        .padding(Padding::all(Space::S3)),
    );
    vec![
        section(
            "d/live-section",
            "Try it: click the whole header, Enter or Space",
            t,
            live.into(),
        ),
        section("d/state-section", "States", t, states.into()),
        on_glass("d", t, |key| {
            let sample = |id: &str, label: &str| {
                nk::Column::new(
                    key(&format!("{id}/room")),
                    vec![sample(&key(id), label, id == "open").into()],
                )
                .width(200.)
            };
            vec![
                sample("closed", "Closed").into(),
                sample("open", "Expanded").into(),
                nk::Column::new(
                    key("hover/room"),
                    vec![
                        nk::Expander::new(key("hover"), "Hover", "noop", false)
                            .shown(FixedState::Hover)
                            .into(),
                    ],
                )
                .width(200.)
                .into(),
            ]
        }),
    ]
}

fn entries(m: &Model, t: &TypeScale) -> Vec<Node> {
    let field = |key: &str, text: &str| nk::Entry::new(key, "Sample text", "noop", text);
    let live = nk::Entry::new("e/input", "Editable text", "entry-edit", m.entry.clone())
        .placeholder("Write here")
        .submit("entry-submit");
    vec![
        section(
            "entry-live",
            "Try it: type, compose, select and paste",
            t,
            nk::Column::new(
                "e/live",
                vec![
                    live.into(),
                    nk::Label::new("e/value", format!("Value: {}", m.entry))
                        .lines(2)
                        .into(),
                    nk::Label::new("e/submitted", format!("Submitted: {}", m.submitted)).into(),
                ],
            )
            .gap(Space::S3)
            .into(),
        ),
        section(
            "entry-states",
            "States",
            t,
            nk::Column::new(
                "e/states",
                vec![
                    field("e/empty", "").placeholder("Empty: its hint").into(),
                    field("e/text", "Nidara").into(),
                    field("e/focus", "Keyboard focus")
                        .shown(FixedState::Focus)
                        .into(),
                    field("e/disabled", "Disabled").enabled(false).into(),
                    field("e/disabled-empty", "")
                        .placeholder("Disabled and empty")
                        .enabled(false)
                        .into(),
                ],
            )
            .gap(Space::S3)
            .into(),
        ),
        section(
            "entry-row",
            "At the end of a row: every kind takes the same width, and gives way in a narrow one",
            t,
            nk::Column::new(
                "e/rows",
                vec![
                    nk::ListRow::new("e/row/name", "Name")
                        .trailing(field("e/row-name", "Nidara"))
                        .into(),
                    nk::ListRow::new("e/row/key", "Password")
                        .trailing(
                            nk::PasswordEntry::new("e/row-key", "Password", "noop")
                                .placeholder("Password"),
                        )
                        .into(),
                    nk::ListRow::new("e/row/find", "City")
                        .trailing(
                            nk::SearchEntry::new("e/row-find", "City", "noop", "", "Clear")
                                .placeholder("Search"),
                        )
                        .into(),
                ],
            )
            .into(),
        ),
        on_glass("e", t, |key| {
            vec![
                field(&key("text"), "Nidara").width(150.).into(),
                field(&key("focus"), "Focus")
                    .width(150.)
                    .shown(FixedState::Focus)
                    .into(),
                field(&key("off"), "Disabled")
                    .width(150.)
                    .enabled(false)
                    .into(),
            ]
        }),
    ]
}
fn search_field(m: &Model, t: &TypeScale) -> Vec<Node> {
    let mut out = vec![section(
        "search-live",
        "Try it: Escape clears before it leaves; the clear control returns focus",
        t,
        nk::Column::new(
            "q/live",
            vec![
                nk::SearchEntry::new(
                    "q/search",
                    "Search text",
                    "search-edit",
                    m.search.clone(),
                    "Clear search",
                )
                .placeholder("Search the catalogue")
                .submit("search-submit")
                .into(),
                nk::Label::new("q/value", format!("Query: {}", m.search))
                    .lines(2)
                    .into(),
            ],
        )
        .gap(Space::S3)
        .into(),
    )];
    // Suggestions: the matches sit under the field, in the flow, never in a popup that would
    // take the keyboard from it. Down goes to them and Up from the first comes back.
    let matches = city_matches(&m.city);
    let mut suggest = vec![
        nk::SearchEntry::new("q/city", "City", "city-edit", m.city.clone(), "Clear city")
            .placeholder("Search for a city")
            .suggestions("q/cities")
            .into(),
    ];
    if !matches.is_empty() {
        suggest.push(
            nk::ListBox::new(
                "q/cities",
                "Matching cities",
                "city-choose",
                matches
                    .iter()
                    .map(|&i| nk::ListBoxOption::new(CITIES[i].0).subtitle(CITIES[i].1))
                    .collect(),
            )
            .into(),
        );
    }
    suggest.push(
        nk::Label::new(
            "q/city-chosen",
            match m.city_chosen {
                Some(i) => format!("Chosen: {} — {}", CITIES[i].0, CITIES[i].1),
                None => "Chosen: none".into(),
            },
        )
        .ink(Ink::Secondary)
        .into(),
    );
    out.push(section(
        "search-suggest",
        "With suggestions: type, then Down to the matches; Up from the first returns",
        t,
        nk::Column::new("q/suggest", suggest).gap(Space::S3).into(),
    ));
    let specimen = |key: &str, name: &str, value: &str, disabled: bool| -> Node {
        nk::SearchEntry::new(key, name, "noop", value, format!("Clear {name}"))
            .placeholder("Search")
            .enabled(!disabled)
            .into()
    };
    out.push(section(
        "search-states",
        "States",
        t,
        nk::Column::new(
            "q/states",
            vec![
                specimen("q/empty", "Empty search", "", false),
                specimen("q/filled", "Filled search", "Nidara", false),
                specimen("q/disabled", "Disabled search", "Nidara", true),
            ],
        )
        .gap(Space::S3)
        .into(),
    ));
    out
}

fn time_field(m: &Model, t: &TypeScale) -> Vec<Node> {
    let specimen = |key: &str, name: &str, time: &str| nk::TimeField::new(key, name, "noop", time);
    vec![
        section(
            "time-live",
            "Try it: Left and Right pick the part, Up and Down step it, digits type it",
            t,
            nk::Column::new(
                "t/live",
                vec![
                    nk::TimeField::new("t/time", "Turns on", "time-set", &m.time).into(),
                    nk::Label::new("t/value", format!("Value: {}", m.time)).into(),
                ],
            )
            .gap(Space::S3)
            .into(),
        ),
        section(
            "time-states",
            "States",
            t,
            nk::Column::new(
                "t/states",
                vec![
                    specimen("t/rest", "At rest", "07:05").into(),
                    specimen("t/focus", "Keyboard focus", "18:45")
                        .shown(FixedState::Focus)
                        .into(),
                    specimen("t/disabled", "Disabled", "23:59")
                        .enabled(false)
                        .into(),
                ],
            )
            .gap(Space::S3)
            .into(),
        ),
        on_tall_glass("time", 320., t, |k| {
            vec![
                specimen(&k("field"), "Time", "09:30").into(),
                nk::Calendar::new(k("calendar"), "noop", m.date)
                    .today(nk::calendar::Date::new(2024, 2, 14).unwrap(), "Today")
                    .into(),
            ]
        }),
        section(
            "calendar",
            "Calendar · arrows move by day or week, Page Up and Page Down by month",
            t,
            nk::Column::new(
                "t/date",
                vec![
                    nk::Calendar::new("t/calendar", "date-set", m.date)
                        .today(nk::calendar::Date::new(2024, 2, 14).unwrap(), "Today")
                        .into(),
                    nk::Label::new("t/selected", format!("Selected: {}", m.date)).into(),
                    nk::Calendar::new("t/calendar-off", "noop", m.date)
                        .enabled(false)
                        .into(),
                ],
            )
            .gap(Space::S3)
            .into(),
        ),
        section(
            "calendar-month",
            "Calendar · a month to look at, with a button back to today",
            t,
            nk::Calendar::month("t/month", "date-set", m.date)
                .today(nk::calendar::Date::new(2024, 2, 14).unwrap(), "Today")
                .today_button("Today")
                .into(),
        ),
    ]
}

/// The suggestions sample's cities, with the region each is shown under.
pub const CITIES: [(&str, &str); 8] = [
    ("Madrid", "Europe"),
    ("Managua", "Americas"),
    ("Manila", "Asia"),
    ("Marseille", "Europe"),
    ("Melbourne", "Australia"),
    ("Mexico City", "Americas"),
    ("Montevideo", "Americas"),
    ("Nairobi", "Africa"),
];
/// The cities whose name starts with what is typed (none for an empty query, or once the
/// text is exactly a city: it was chosen).
pub fn city_matches(query: &str) -> Vec<usize> {
    let q = query.trim().to_lowercase();
    if q.is_empty() || CITIES.iter().any(|c| c.0.to_lowercase() == q) {
        return vec![];
    }
    (0..CITIES.len())
        .filter(|&i| CITIES[i].0.to_lowercase().starts_with(&q))
        .collect()
}

struct Records;
impl nk::ListSource for Records {
    fn item(&self, index: usize) -> nk::RowInfo {
        nk::RowInfo {
            key: format!("record-{index}").into(),
            name: format!("Record {}", index + 1),
        }
    }
    fn build(&self, index: usize, key: &nk::Key) -> Node {
        // The same row as in a group: a long list holds `nk::ListRow`s too.
        nk::ListRow::new(format!("{}/row", key.0), format!("Record {}", index + 1)).into()
    }
}
fn long_list(m: &Model, t: &TypeScale, k: &Measures) -> Vec<Node> {
    let source = Records;
    vec![
        section(
            "long-list",
            "5,000 records · arrows, Home/End, Page Up/Down · Enter or double click opens",
            t,
            nk::Column::new(
                "ll/sample",
                vec![
                    nk::Label::new(
                        "ll/value",
                        format!(
                            "Selected: {} · Opened: {}",
                            m.selected_row + 1,
                            m.list_opened
                        ),
                    )
                    .into(),
                    nk::ListView::new(
                        "ll/live",
                        "Records",
                        "list-select",
                        &source,
                        5000,
                        m.selected_row,
                        k.row_height,
                    )
                    .window(k.list_window)
                    .activate("list-open")
                    .height(k.row_height * 6.)
                    .into(),
                ],
            )
            .gap(Space::S2)
            .into(),
        ),
        section(
            "long-list-states",
            "Disabled and empty",
            t,
            nk::Column::new(
                "ll/states",
                vec![
                    nk::ListView::new(
                        "ll/disabled",
                        "Disabled records",
                        "noop",
                        &source,
                        20,
                        2,
                        k.row_height,
                    )
                    .window(k.disabled_list_window)
                    .height(k.row_height * 2.)
                    .enabled(false)
                    .into(),
                    nk::ListView::new(
                        "ll/empty",
                        "Empty records",
                        "noop",
                        &source,
                        0,
                        0,
                        k.row_height,
                    )
                    .height(k.row_height)
                    .into(),
                ],
            )
            .gap(Space::S2)
            .into(),
        ),
        on_tall_glass("ll", 160., t, |key| {
            vec![
                nk::Column::new(
                    key("room"),
                    vec![
                        nk::ListView::new(
                            key("list"),
                            "Records on glass",
                            "noop",
                            &source,
                            2,
                            0,
                            k.row_height,
                        )
                        .window(Some((0., k.row_height * 2.)))
                        .height(k.row_height * 2.)
                        .into(),
                    ],
                )
                .width(320.)
                .into(),
            ]
        }),
    ]
}

/// The same outline on every component, in the portal's light or dark appearance.
/// Background panes never change the controls' shape or add an interactive wrapper.
fn focus_page(t: &TypeScale, k: &Measures) -> Vec<Node> {
    let mut sections = vec![];
    for glass in [false, true] {
        let prefix = if glass { "focus/glass" } else { "focus/page" };
        let key = |name: &str| format!("{prefix}/{name}");
        let name = |name: &str| format!("{name} {}", if glass { "on glass" } else { "off glass" });
        let segment = nk::Column::new(
            key("segment-samples"),
            (0..3)
                .map(|index| {
                    nk::SegmentedControl::new(
                        key(&format!("segments{index}")),
                        name(&format!("Segment {index}")),
                        "noop",
                        vec!["Start".into(), "Middle".into(), "End".into()],
                        1,
                    )
                    .sample_state(index, FixedState::Focus)
                    .into()
                })
                .collect(),
        )
        .gap(Space::S3);
        // colors_from validates a non-empty, complete named export before the page exists.
        let color = k.colors.first().expect("validated accent palette").1;
        let swatches = nk::ColorSwatches::new(
            key("swatches"),
            name("ColorSwatches"),
            "noop",
            vec![(name("Swatch"), color)],
            0,
        )
        .sample_state(0, FixedState::Focus);
        let samples: Vec<Node> = vec![
            nk::Button::new(key("button"), name("Button"), "noop")
                .shown(FixedState::Focus)
                .into(),
            nk::Switch::new(key("switch"), name("Switch"), "noop", true)
                .shown(FixedState::Focus)
                .into(),
            nk::CheckButton::new(key("check"), name("Checkbox"), "noop", true)
                .shown(FixedState::Focus)
                .into(),
            nk::CheckButton::radio(key("radio"), name("Radio"), "noop", true)
                .shown(FixedState::Focus)
                .into(),
            nk::DropDown::new(
                key("dropdown"),
                name("Dropdown"),
                "noop",
                vec!["Option".into()],
                0,
            )
            .shown(FixedState::Focus)
            .into(),
            segment.into(),
            swatches.into(),
            nk::Slider::new(
                key("slider"),
                name("Slider"),
                "noop",
                nk::SliderRange::new(0., 100., 1., 50.),
            )
            .width(240.)
            .shown(FixedState::Focus)
            .into(),
            nk::Expander::new(key("disclosure"), name("Disclosure"), "noop", false)
                .shown(FixedState::Focus)
                .into(),
            nk::Entry::new(key("entry"), name("Text field"), "noop", "Nidara")
                .width(240.)
                .shown(FixedState::Focus)
                .into(),
            nk::SearchEntry::new(
                key("search"),
                name("Search"),
                "noop",
                "Nidara",
                name("Clear search"),
            )
            .width(240.)
            .sample_state(0, FixedState::Focus)
            .into(),
            nk::SearchEntry::new(
                key("search-clear"),
                name("Search clear"),
                "noop",
                "Nidara",
                name("Clear button"),
            )
            .width(240.)
            .sample_state(1, FixedState::Focus)
            .into(),
            nk::SidebarEntry::new(
                key("sidebar"),
                name("Sidebar entry"),
                "nd-preferences-system",
                "noop",
            )
            .width(240.)
            .shown(FixedState::Focus)
            .into(),
            // Reference: menu focus is its accent selection, without a ring.
            nk::MenuItem::new(key("menu"), name("Menu row"), "noop", false)
                .width(240.)
                .shown(FixedState::Focus)
                .into(),
            nk::ListView::new(
                key("list"),
                name("List"),
                "noop",
                &Records,
                3,
                0,
                k.row_height,
            )
            .window(Some((0., k.row_height * 2.)))
            .height(k.row_height * 2.)
            .width(240.)
            .shown(FixedState::Focus)
            .into(),
            nk::ListView::new(
                key("empty"),
                name("Empty list"),
                "noop",
                &Records,
                0,
                0,
                k.row_height,
            )
            .height(k.row_height)
            .width(240.)
            .shown(FixedState::Focus)
            .into(),
            nk::Button::new(key("disabled"), name("Disabled, no ring"), "noop")
                .enabled(false)
                .shown(FixedState::Focus)
                .into(),
        ];
        let rows = samples
            .into_iter()
            .enumerate()
            .map(|(i, node)| {
                let body = nk::Row::new(key(&format!("cell{i}")), vec![node])
                    .padding(Padding::all(Space::S3));
                if glass {
                    nk::Frame::new(key(&format!("pane{i}")), Corner::Token(Radius::Sm), body)
                        .glass()
                        .into()
                } else {
                    body.into()
                }
            })
            .collect();
        sections.push(section(
            &key("section"),
            if glass {
                "On glass · the same 2 px gap"
            } else {
                "Off glass · solid accent, width 2 px, gap 2 px"
            },
            t,
            nk::Column::new(key("samples"), rows).gap(Space::S2).into(),
        ));
    }
    sections
}

fn dialogs(m: &Model, t: &TypeScale) -> Vec<Node> {
    let open = |key: &str, label: &str, action: &str| -> Node {
        nk::Button::new(format!("dialogs/{key}"), label, action).into()
    };
    vec![
        section(
            "dialogs",
            "Dialog and alert: a modal window owned by this window",
            t,
            nk::Column::new(
                "dialogs/samples",
                vec![
                    nk::Row::new(
                        "dialogs/kinds",
                        vec![
                            open("open", "Dialog", "dialog-open"),
                            open("alert", "Alert", "alert-open"),
                            open("timed", "Timed alert", "alert-timed"),
                            open("destructive", "Destructive alert", "alert-delete"),
                            open("three", "Three answers", "alert-save"),
                        ],
                    )
                    .gap(Space::S2)
                    .into(),
                    nk::Label::new(
                        "dialogs/result",
                        format!("Dialog answers: {} · {}", m.modal_answers, m.modal_result),
                    )
                    .into(),
                ],
            )
            .gap(Space::S3)
            .into(),
        ),
        section(
            "dialogs-files",
            "A file to open or save, asked by the desktop; a document with changes to keep",
            t,
            nk::Column::new(
                "dialogs/files",
                vec![
                    nk::Row::new(
                        "dialogs/files/open",
                        vec![open("document", "Open a document window", "document-open")],
                    )
                    .into(),
                    nk::text(
                        "Type in it and close it, or open a file over it: it asks before losing \
                         anything. The files it shows are yours.",
                    )
                    .wrap()
                    .into(),
                ],
            )
            .gap(Space::S3)
            .into(),
        ),
        section(
            "dialogs-ready",
            "Ready-made: a font, a colour, an application's About",
            t,
            nk::Column::new(
                "dialogs/ready",
                vec![
                    setting("dialogs/font-row", "Font", None)
                        .trailing(nk::FontButton::new("dialogs/font", &m.font, "font-open"))
                        .into(),
                    setting("dialogs/color-row", "Colour", Some(&m.color.hex()))
                        .trailing(nk::Button::new(
                            "dialogs/color",
                            "Choose a colour…",
                            "color-open",
                        ))
                        .into(),
                    setting("dialogs/about-row", "About", None)
                        .trailing(nk::Button::new("dialogs/about", "Open About", "about-open"))
                        .into(),
                ],
            )
            .into(),
        ),
    ]
}

fn system_dialogs(m: &Model, t: &TypeScale) -> Vec<Node> {
    vec![section(
        "system-dialogs",
        "Independent windows",
        t,
        nk::Column::new(
            "system-dialogs/samples",
            vec![
                nk::Button::new(
                    "system-dialogs/open",
                    "Open system dialog",
                    "system-dialog-open",
                )
                .into(),
                nk::Button::new(
                    "system-dialogs/alert",
                    "Open system alert",
                    "system-alert-open",
                )
                .into(),
                nk::Button::new(
                    "system-dialogs/timed",
                    "Open timed system alert",
                    "system-alert-timed",
                )
                .into(),
                nk::Label::new(
                    "system-dialogs/result",
                    format!("Response: {}", m.modal_result),
                )
                .style(Type::Small)
                .into(),
            ],
        )
        .gap(Space::S3)
        .into(),
    )]
}

/// A size on the checkbox page: the window answers the key the page made.
pub fn choice_key(i: usize) -> String {
    format!("ck/live/r{i}")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scale() -> TypeScale {
        let statics: serde_json::Value = serde_json::json!({"scss": {
            "fse-mini": "0.77em", "fse-caption": "0.85em", "fse-small": "0.92em", "fse-body": "1em",
            "fse-subtitle": "1.08em", "fse-title-3": "1.23em", "fse-title-2": "1.54em", "fse-title-1": "2em",
            "fw-regular": "400", "fw-medium": "500", "fw-semibold": "600", "fw-bold": "700",
            "fs-display": "88px", "fw-display": "200"}});
        TypeScale::from_static(&statics, nk_text::TextStyle::default()).unwrap()
    }

    /// Every key in a view is unique: hover, focus and the readers follow keys.
    fn keys(n: &Node, out: &mut Vec<String>) {
        out.push(n.key.0.clone());
        let json = serde_json::to_value(&n.kind).unwrap();
        fn walk(v: &serde_json::Value, out: &mut Vec<String>) {
            match v {
                // An adaptive part's forms may share keys: only one is in the tree at a time
                // (VIEW.md §24). Each form must be unique in itself; their keys count once.
                serde_json::Value::Object(o) if o.contains_key("Adaptive") => {
                    let mut union: Vec<String> = vec![];
                    for form in o["Adaptive"]
                        .as_object()
                        .into_iter()
                        .flat_map(|a| a.values())
                    {
                        let mut own = vec![];
                        walk(form, &mut own);
                        let mut seen = std::collections::HashSet::new();
                        assert!(
                            own.iter().all(|k| seen.insert(k)),
                            "a key twice in one form"
                        );
                        union.extend(
                            own.into_iter()
                                .filter(|k| !union.contains(k))
                                .collect::<Vec<_>>(),
                        );
                    }
                    out.extend(union);
                }
                serde_json::Value::Object(o) => {
                    if let (Some(k), Some(_)) = (o.get("key"), o.get("kind")) {
                        out.push(k.as_str().unwrap_or_default().to_owned());
                    }
                    o.values().for_each(|v| walk(v, out));
                }
                serde_json::Value::Array(a) => a.iter().for_each(|v| walk(v, out)),
                _ => {}
            }
        }
        walk(&json, out);
    }

    /// The pictures' as `toolkit/tokens/picture.json` gives them, their colours any.
    fn picture_style() -> nk::shell::PictureStyle {
        let file: serde_json::Value =
            serde_json::from_str(include_str!("../../tokens/picture.json")).unwrap();
        let grey = "#808080";
        let set = serde_json::json!({"tokens": {"--nidara-border": grey,
            "--nidara-surface": grey, "--nidara-surface-strong": grey, "--nidara-accent": grey}});
        let radii = nk::Radii::from_static(&serde_json::json!({"ts": {"RADIUS":
            {"xs": 4, "sm": 8, "md": 12, "lg": 16, "xl": 20}}}))
        .unwrap();
        nk::shell::PictureStyle::from_tokens(&file["default"], &set, &radii).unwrap()
    }

    /// The dropdown as `toolkit/tokens/dropdown.json` gives it, its colours any.
    fn dropdown() -> nk::shell::DropdownStyle {
        let file: serde_json::Value =
            serde_json::from_str(include_str!("../../tokens/dropdown.json")).unwrap();
        let grey = "#808080";
        let names = [
            "--nidara-surface-back",
            "--nidara-surface-hover",
            "--nidara-surface-active",
            "--nidara-text",
            "--nidara-text-dim",
            "--nidara-accent",
            "--nidara-accent-fg",
            "--nidara-popover-bg",
            "--nidara-popover-border",
        ];
        let set = serde_json::json!({ "tokens": names
            .iter()
            .map(|n| (n.to_string(), serde_json::json!(grey)))
            .collect::<serde_json::Map<_, _>>() });
        let statics = serde_json::json!({
            "scss": {"space-1": "4px", "space-2": "8px", "space-3": "12px", "space-4": "16px",
                "space-5": "20px", "space-6": "24px", "space-8": "32px", "space-10": "40px"},
            "ts": {"RADIUS": {"xs": 6, "sm": 10, "md": 16, "lg": 24, "xl": 32}}});
        nk::shell::DropdownStyle::from_tokens(
            &file["default"],
            &set,
            &nk::Radii::from_static(&statics).unwrap(),
            &nk::Spacing::from_static(&statics).unwrap(),
        )
        .unwrap()
    }

    #[test]
    fn palette_requires_exported_colours_and_names() {
        let good = serde_json::json!({"accentOrder":["red","blue"],"accents":{"blue":"#0088ff","red":"#ff0000"},
            "accentNames":{"blue":"Blue","red":"Red"}});
        let c = colors_from(&good).unwrap();
        assert_eq!(
            c.iter().map(|c| c.0.as_str()).collect::<Vec<_>>(),
            ["Red", "Blue"]
        );
        assert_eq!(c[1].1.components, [0., 136. / 255., 1., 1.]);
        for bad in [serde_json::json!({}), serde_json::json!({"accents":{}})] {
            assert!(colors_from(&bad).is_err());
        }
        for (field, value) in [
            ("accentNames", serde_json::json!({})),
            ("accentOrder", serde_json::json!(null)),
            ("accentOrder", serde_json::json!([])),
            ("accentOrder", serde_json::json!(["red", "red"])),
            ("accentOrder", serde_json::json!(["red", "unknown"])),
            ("accentOrder", serde_json::json!(["red", 1])),
            (
                "accents",
                serde_json::json!({"blue":"invalid","red":"#ff0000"}),
            ),
        ] {
            let mut bad = good.clone();
            bad[field] = value;
            assert!(colors_from(&bad).is_err(), "{field}");
        }
    }

    /// The kit's own look, from the exported settings data.
    fn look() -> nk::WindowStyle {
        let root = std::env::var_os("NK_SETTINGS_DATA").map_or_else(
            || {
                std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                    .join("../../build/settings-data")
            },
            std::path::PathBuf::from,
        );
        let exports =
            nk_platform::exports::Exports::load(&root).expect("export settings-data first");
        nk::WindowStyle::load(
            &exports,
            &nk_platform::portal::Appearance {
                accent: [0., 0.5, 1.],
                dark: true,
                reduce_transparency: false,
                window_background: "opaque".into(),
                reduced_motion: true,
                font: "Inter 11".into(),
                fixed_width_font: "monospace 11".into(),
                text_scale: 1.,
            },
        )
        .unwrap()
    }

    #[test]
    fn every_page_builds_with_unique_keys() {
        let cat = Catalogue::load().unwrap();
        let t = scale();
        for (i, (id, _, _)) in PAGES.iter().enumerate() {
            let m = Model {
                page: i,
                open: true,
                ..Default::default()
            };
            let v = view(
                &m,
                &cat,
                &t,
                &Measures {
                    look: &look(),
                    content_width: 800.,
                    dropdown: &dropdown(),
                    tile: &nk::shell::TileStyle::from_tokens(
                        &serde_json::from_str::<serde_json::Value>(include_str!(
                            "../../tokens/tile.json"
                        ))
                        .unwrap()["default"],
                    )
                    .unwrap(),
                    icon_grid: &nk::shell::IconGridStyle::from_tokens(
                        &serde_json::from_str::<serde_json::Value>(include_str!(
                            "../../tokens/icon-grid.json"
                        ))
                        .unwrap()["default"],
                    )
                    .unwrap(),
                    notification: &nk::shell::NotificationStyle::from_tokens(
                        &serde_json::from_str::<serde_json::Value>(include_str!(
                            "../../tokens/notification.json"
                        ))
                        .unwrap()["default"],
                    )
                    .unwrap(),
                    picture: &picture_style(),
                    colors: &[
                        ("Blue".into(), nk_render::rgba(0, 128, 255, 255)),
                        ("Red".into(), nk_render::rgba(255, 0, 0, 255)),
                    ],
                    row_height: 40.,
                    list_window: None,
                    disabled_list_window: None,
                    files_window: None,
                    bookmarks_window: None,
                    folders_window: None,
                },
            );
            let mut all = vec![];
            keys(&v.sidebar, &mut all);
            keys(&v.content, &mut all);
            let mut seen = std::collections::HashSet::new();
            for k in &all {
                assert!(seen.insert(k), "page {id}: key {k} twice");
            }
        }
    }

    /// Every page, laid out in the kit's look, for `nk::audit` to try.
    fn try_every_page(
        rules: impl Fn(&Node, &nk::WindowStyle, &mut nk_text::ParleyBackend) -> nk::audit::Findings
        + Sync,
    ) -> (usize, usize) {
        let look = look();
        let cat = Catalogue::load().unwrap();
        let fonts = std::sync::Arc::new(nk_text::FontSet::discover_required().unwrap());
        let try_page = |i: usize, text: &mut nk_text::ParleyBackend| {
            let m = Model {
                page: i,
                open: true,
                ..Default::default()
            };
            let v = view(
                &m,
                &cat,
                &look.types,
                &Measures {
                    look: &look,
                    content_width: look.frame.content,
                    dropdown: &look.tokens.dropdown,
                    tile: &look.tokens.tile(),
                    notification: &look.tokens.notification(),
                    icon_grid: &look.tokens.icon_grid(),
                    picture: &look.tokens.picture,
                    colors: &[("Blue".into(), nk_render::rgba(0, 128, 255, 255))],
                    row_height: look.tokens.row_height,
                    list_window: Some((0., 400.)),
                    disabled_list_window: Some((0., 400.)),
                    files_window: Some((0., 400.)),
                    bookmarks_window: Some((0., 400.)),
                    folders_window: Some((0., 400.)),
                },
            );
            rules(&v.content, &look, text)
        };
        // The pages are independent: a few at a time.
        let next = std::sync::atomic::AtomicUsize::new(0);
        let work = || {
            let mut text = nk_text::ParleyBackend::new(fonts.clone()).unwrap();
            let (mut clicked, mut tabbed, mut broken) = (0, 0, vec![]);
            loop {
                let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                let Some((id, _, _)) = PAGES.get(i) else {
                    return (clicked, tabbed, broken);
                };
                let found = try_page(i, &mut text);
                clicked += found.clicked;
                tabbed += found.tabbed;
                // A control area draws nothing: what lies under it shows its states, and this
                // sample's drawing is fixed.
                let fixed = |b: &String| b.contains("chooser/marks/") && b.contains("show");
                let found = found.broken.into_iter().filter(|b| !fixed(b));
                broken.extend(found.map(|b| format!("{id}: {b}")));
            }
        };
        let done: Vec<(usize, usize, Vec<String>)> = std::thread::scope(|scope| {
            let threads: Vec<_> = (0..4).map(|_| scope.spawn(work)).collect();
            threads.into_iter().map(|t| t.join().unwrap()).collect()
        });
        let broken: Vec<_> = done.iter().flat_map(|d| d.2.clone()).collect();
        assert!(broken.is_empty(), "{}", broken.join("\n"));
        (
            done.iter().map(|d| d.0).sum(),
            done.iter().map(|d| d.1).sum(),
        )
    }
    #[test]
    fn every_control_of_every_page_keeps_the_focus_rules() {
        let (clicked, tabbed) =
            try_every_page(|v, l, t| nk::audit::focus(v, 800., &l.tokens, &l.types, t));
        assert!(
            clicked > 200 && tabbed > 200,
            "{clicked} clicked, {tabbed} tabbed"
        );
    }
    #[test]
    fn every_control_of_every_page_keeps_the_pointer_rules() {
        let (clicked, _) =
            try_every_page(|v, l, t| nk::audit::pointer(v, 800., &l.tokens, &l.types, t));
        assert!(clicked > 300, "{clicked} clicked");
    }

    #[test]
    fn only_the_menu_page_installs_the_application_bar() {
        let cat = Catalogue::load().unwrap();
        let entry = cat
            .groups
            .iter()
            .flat_map(|g| &g.items)
            .find(|row| row.name == "App menu bar")
            .unwrap();
        assert_eq!(entry.status, "view");
        assert_eq!(entry.page.as_deref(), Some("menu"));
        assert!(entry.nk.iter().any(|name| name == "nk::PopoverMenuBar"));
        for (page, (id, _, _)) in PAGES.iter().enumerate() {
            let model = Model {
                page,
                ..Model::default()
            };
            assert_eq!(menu_bar(&model).is_some(), *id == "menu", "{id}");
        }
    }

    #[test]
    fn every_page_named_in_the_catalogue_exists() {
        let cat = Catalogue::load().unwrap();
        for g in &cat.groups {
            for i in &g.items {
                if let Some(p) = &i.page {
                    assert!(
                        PAGES.iter().any(|(id, _, _)| id == p),
                        "{}: no page {p}",
                        i.name
                    );
                }
                assert!(
                    ["view", "hand", "missing"].contains(&i.status.as_str()),
                    "{}: status {}",
                    i.name,
                    i.status
                );
            }
        }
    }
}

#[cfg(test)]
mod catalogue_tests {
    use super::*;
    use std::collections::BTreeSet;

    /// Public names of the kit that are not components a page can show, and why.
    const NOT_SHOWN: &[(&str, &str)] = &[
        ("Children", "What `nk::column![]` and `nk::row![]` take."),
        ("text", "`Label` in its short form."),
        ("Turned", "the result of a ShellSurface turn"),
        ("Widget", "the trait every component implements"),
        ("prelude", "the import that brings Widget in"),
        (
            "DrawingArea",
            "room a surface paints itself: an app window cannot paint into it yet (#1103)",
        ),
        ("MenuPlacement", "where and how a PopupMenu opens"),
        ("MenuOutcome", "what an event on a PopupMenu came to"),
        ("PopoverPlacement", "where and how a Popover opens"),
        ("PopoverOutcome", "what an event on a Popover came to"),
        (
            "TooltipTiming",
            "when a surface that is no app window (the dock) shows the tooltip it opens",
        ),
        ("WindowEntry", "a window a WindowChooser offers"),
        ("IconEntry", "an icon an IconChooser offers"),
        ("DesktopEntry", "a desktop a DesktopChooser offers"),
        (
            "TabCover",
            "what an assembly lays over a TabView's pages (the TabOverview)",
        ),
        ("ControlRange", "the value an adjusting ControlArea holds"),
        (
            "hand_over",
            "how a Shape::Line moves from one pixel to the next",
        ),
        ("assemblies::FontChoice", "what a FontDialog chose"),
        (
            "FileQuestion",
            "the desktop draws it: a Document's window asks one",
        ),
        (
            "assemblies::DocumentContent",
            "what a Document reads and writes",
        ),
        ("assemblies::DocumentLabels", "a Document's words"),
        ("assemblies::ColorDialogLabels", "a ColorDialog's words"),
        ("ColorEditorLabels", "a ColorEditor's words"),
        ("assemblies::FontDialogLabels", "a FontDialog's words"),
        ("assemblies::FontSize", "a FontDialog's size"),
        ("assemblies::Shortcut", "one row a ShortcutsDialog lists"),
        ("assemblies::AboutLabels", "an About's words"),
        (
            "assemblies::ShortcutsSection",
            "a ShortcutsDialog's group of rows",
        ),
        (
            "assemblies::ShortcutsDialogLabels",
            "a ShortcutsDialog's words",
        ),
        ("assemblies::AlertCountdown", "an Alert's countdown"),
        ("assemblies::DialogAnswer", "what a Dialog came to"),
        ("assemblies::DialogButton", "a Dialog's button"),
        ("assemblies::DialogContent", "what a Dialog shows"),
        (
            "assemblies::DialogUpdate",
            "a Dialog's content changing while it is open",
        ),
    ];

    /// The names in `pub use <module>::{…};` of a lib.rs.
    fn exported(lib: &str, module: &str) -> Vec<String> {
        let start = format!("pub use {module}::{{");
        let at = lib
            .find(&start)
            .unwrap_or_else(|| panic!("no `{start}` in lib.rs"))
            + start.len();
        let end = at + lib[at..].find('}').expect("an unclosed export");
        lib[at..end]
            .split(',')
            .map(str::trim)
            .filter(|n| !n.is_empty())
            .map(str::to_owned)
            .collect()
    }

    /// The names `pub mod module { … }` of a lib.rs re-exports, as an app reaches them:
    /// `assemblies::Name` (level 3, VIEW.md "The levels").
    fn assemblies(lib: &str, module: &str) -> Vec<String> {
        let at = lib
            .find(&format!("pub mod {module} {{"))
            .unwrap_or_else(|| panic!("no {module} module in lib.rs"));
        let body = &lib[at..at + lib[at..].find("\n}").expect("an unclosed module")];
        body.split("pub use ")
            .skip(1)
            .flat_map(|item| {
                let item = item.split(';').next().unwrap_or("");
                match item.find('{') {
                    Some(open) => item[open + 1..item.rfind('}').unwrap_or(item.len())]
                        .split(',')
                        .map(str::trim)
                        .filter(|n| !n.is_empty())
                        .map(str::to_owned)
                        .collect::<Vec<_>>(),
                    None => vec![item.rsplit("::").next().unwrap_or("").trim().to_owned()],
                }
            })
            .map(|n| format!("assemblies::{n}"))
            .collect()
    }

    /// The names of `nk::shell`, as `nidara-kit` lists them.
    fn desktop() -> BTreeSet<String> {
        let kit = include_str!("../../crates/nidara-kit/src/lib.rs");
        assemblies(kit, "shell")
            .into_iter()
            .map(|n| n.trim_start_matches("assemblies::").to_owned())
            .collect()
    }

    #[test]
    fn shared_features_name_their_implementations_on_the_right_page() {
        let cat = Catalogue::load().unwrap();
        for (name, page, types) in [
            ("Window", "window", &["nk::Window"][..]),
            ("Auxiliary window", "window", &["nk::AuxiliaryWindow"]),
            ("Desktop layer", "window", &["nk::shell::ShellSurface"]),
            ("Title bar", "window", &["nk::Window"]),
            ("Back and forward", "window", &["nk::Window"]),
            ("Scroll bar", "scroll", &["nk::Scroll"]),
            (
                "File open and save",
                "files",
                &[
                    "nk::assemblies::FileList",
                    "nk::assemblies::PathBar",
                    "nk::assemblies::PlacesSidebar",
                ],
            ),
        ] {
            let mut rows = cat
                .groups
                .iter()
                .flat_map(|g| &g.items)
                .filter(|item| item.name == name);
            let row = rows.next().unwrap_or_else(|| panic!("missing {name}"));
            assert!(rows.next().is_none(), "duplicate {name}");
            assert_eq!(row.status, "view", "{name}");
            assert_eq!(row.page.as_deref(), Some(page), "{name}");
            for ty in types {
                assert!(row.nk.iter().any(|entry| entry == ty), "{name} lacks {ty}");
            }
        }
    }

    /// Every page an app is built from has its code, and the code names each of its pieces.
    #[test]
    fn every_page_shows_the_code_of_its_pieces() {
        let cat = Catalogue::load().unwrap();
        for (at, (id, _, _)) in PAGES.iter().enumerate() {
            if ["Overview", "Shell", "Apps"].contains(&LAYERS[layer(at)].0)
                || *id == "system-dialog"
            {
                continue;
            }
            let code = crate::code::example(id).unwrap_or_else(|| panic!("{id}: no code"));
            for ty in page_types(&cat.on_page(id)) {
                let name = ty.rsplit("::").next().unwrap();
                assert!(
                    ty.starts_with("nk::shell::")
                        || code.contains(name)
                        || (name == "Column" && code.contains("nk::column!"))
                        || (name == "Row" && code.contains("nk::row!"))
                        || (name == "Label" && code.contains("nk::text(")),
                    "{id}: its code has no {ty}"
                );
            }
        }
    }

    #[test]
    fn headers_show_shared_types_once_in_catalogue_order() {
        let cat = Catalogue::load().unwrap();
        for (id, _, _) in PAGES {
            let rows = cat.on_page(id);
            let mut expected = Vec::new();
            for ty in rows.iter().flat_map(|row| &row.nk) {
                if !expected.contains(&ty.as_str()) {
                    expected.push(ty.as_str());
                }
            }
            assert_eq!(page_types(&rows), expected, "{id}");
        }
    }

    /// The gallery is the kit's proof (#1156): every public component of the kit is shown on
    /// a page, under its `nk::` name, and the catalogue names no type the kit does not have.
    /// The chooser built its own sidebar because the kit's was on no page; this fails first.
    /// The pages follow the packages: what an application puts together itself is the
    /// toolkit's, what `nk::assemblies` gives made is the library's or the shell's.
    #[test]
    fn each_piece_is_in_its_layer() {
        for (name, first) in LAYERS {
            assert!(
                PAGES.iter().any(|(id, _, _)| *id == first),
                "{name}: no page {first:?}"
            );
        }
        let made = ["Library", "Shell"];
        let lib = include_str!("../../crates/nk-library/src/lib.rs");
        let library: BTreeSet<String> = exported(lib, "widgets")
            .into_iter()
            .chain(assemblies(lib, "assemblies"))
            .collect();
        let cat = Catalogue::load().unwrap();
        for item in cat.groups.iter().flat_map(|g| &g.items) {
            // The overview is a tab view's other face, and is only seen on its page.
            let Some(page) = item.page.as_deref().filter(|p| *p != "tabs") else {
                continue;
            };
            let at = PAGES.iter().position(|(id, _, _)| *id == page).unwrap();
            let layer = LAYERS[layer(at)].0;
            assert_eq!(
                item.nk.iter().any(|n| {
                    let bare = n.trim_start_matches("nk::");
                    let made = bare.trim_start_matches("shell::");
                    bare.starts_with("assemblies::")
                        || library.contains(made)
                        || library.contains(&format!("assemblies::{made}"))
                }),
                made.contains(&layer),
                "{}: on the page {page:?} of {layer:?}",
                item.name
            );
        }
        let titles: BTreeSet<&str> = PAGES.iter().map(|(_, title, _)| *title).collect();
        assert_eq!(titles.len(), PAGES.len(), "two pages of one name");
    }

    #[test]
    fn every_public_component_of_the_kit_is_on_a_page() {
        let lib = include_str!("../../crates/nk-view/src/lib.rs");
        let library = include_str!("../../crates/nk-library/src/lib.rs");
        let mut public: BTreeSet<String> = exported(lib, "widgets").into_iter().collect();
        public.extend(exported(library, "widgets"));
        public.extend(["TabButton", "CountBadge", "Crop"].map(String::from));
        public.extend(assemblies(lib, "dialogs"));
        public.extend(assemblies(library, "assemblies"));
        public.extend(exported(lib, "popup_menu"));
        public.extend(exported(lib, "tooltip"));
        public.extend(exported(lib, "popover"));
        public.insert("Window".into());
        public.insert("FileQuestion".into());
        public.insert("PopoverMenuBar".into());
        public.insert("menu::Item".into());
        public.extend(["Carried", "Over", "Take", "Dropped"].map(|n| format!("drag::{n}")));
        public.insert("AuxiliaryWindow".into());
        public.extend(exported(lib, "shell_surface"));
        // What only the desktop uses is reached through `nk::shell`, and the catalogue says so.
        let desktop = desktop();
        let public: BTreeSet<String> = public
            .into_iter()
            .map(|n| {
                let bare = n.trim_start_matches("assemblies::");
                match desktop.contains(bare) {
                    true => format!("shell::{bare}"),
                    false => n,
                }
            })
            .collect();
        let cat = Catalogue::load().unwrap();
        let pages: BTreeSet<&str> = PAGES.iter().map(|(id, _, _)| *id).collect();
        let items: Vec<&Item> = cat.groups.iter().flat_map(|g| &g.items).collect();
        for item in &items {
            if item.status == "view" {
                assert!(
                    item.page.is_some(),
                    "{}: in the kit without a page",
                    item.name
                );
                assert!(
                    !item.nk.is_empty(),
                    "{}: in the kit without an nk:: type",
                    item.name
                );
            }
            if let Some(page) = &item.page {
                assert!(
                    pages.contains(page.as_str()),
                    "{}: no page {page:?}",
                    item.name
                );
            }
            for name in &item.nk {
                let bare = name
                    .strip_prefix("nk::")
                    .unwrap_or_else(|| panic!("{}: {name:?} is not written nk::Name", item.name));
                assert!(
                    public.contains(bare),
                    "{}: the kit has no {name}",
                    item.name
                );
            }
        }
        let shown: BTreeSet<&str> = items
            .iter()
            .filter(|i| i.page.is_some())
            .flat_map(|i| &i.nk)
            .map(|n| n.trim_start_matches("nk::"))
            .collect();
        let missing: Vec<&String> = public
            .iter()
            .filter(|n| !shown.contains(n.as_str()))
            .filter(|n| {
                !NOT_SHOWN
                    .iter()
                    .any(|(x, _)| *x == n.trim_start_matches("shell::"))
            })
            .collect();
        assert!(
            missing.is_empty(),
            "public components on no gallery page (add them to catalogue.json with a page): {missing:?}"
        );
    }
}

fn arrangement(model: &Model) -> Vec<Node> {
    let size = (360., 180.);
    let mut items: Vec<_> = [[0., 0., 1920., 1080.], [1920., 0., 1280., 1024.]]
        .into_iter()
        .enumerate()
        .map(|(index, mut bounds)| {
            let (x, y) = model.arrangement_offsets[index];
            bounds[0] += x;
            bounds[1] += y;
            let name = format!("Display {}", index + 1);
            nk::ArrangementItem {
                key: format!("arrangement/sample/{index}").into(),
                label: name.clone(),
                name,
                action: format!("arrange:{index}"),
                bounds,
                selected: model.arrangement_selected == index,
                movable: true,
            }
        })
        .collect();
    let projection = nk::ArrangementProjection::fit(&items, size, 12.);
    let moved = &mut items[model.arrangement_selected];
    moved.bounds[0] += model.arrangement_preview.0;
    moved.bounds[1] += model.arrangement_preview.1;
    vec![nk::Arrangement::view(
        "arrangement/sample",
        size,
        projection,
        items,
    )]
}

/// An icon asked for by a name the theme lacks draws nothing, and only the log says so.
#[cfg(test)]
#[test]
fn every_icon_of_the_gallery_exists() {
    let icons =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/icons/nidara/scalable");
    let known: Vec<String> = std::fs::read_dir(icons)
        .unwrap()
        .flat_map(|d| std::fs::read_dir(d.unwrap().path()).unwrap())
        .map(|f| f.unwrap().file_name().into_string().unwrap())
        .collect();
    for name in [include_str!("pages.rs"), include_str!("examples.rs")]
        .into_iter()
        .flat_map(|s| s.split('"'))
        .filter(|s| s.len() > 3 && s.starts_with("nd-") && !s.contains(['{', ' ']))
    {
        assert!(known.contains(&format!("{name}-symbolic.svg")), "{name}");
    }
}
