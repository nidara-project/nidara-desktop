// SPDX-License-Identifier: LGPL-3.0-or-later
//! The code of each page's pieces, as an app writes it: the module named as the page is what the
//! page shows and copies (`code.rs`), so it compiles or the gallery does not build.
//! What an action does is the app's: `WindowModel::activate` gets its name and its value.
#![allow(dead_code)]

mod glass {
    // Glass is for what lies over content; a card on the window's background is an nk::Group.
    fn toolbar() -> nk::Node {
        nk::Frame::new(
            "tools",
            nk::Corner::Pill,
            nk::row![
                nk::Button::icon("back", "Back", "nd-pan-start", "back"),
                nk::Button::icon("forward", "Forward", "nd-pan-end", "forward"),
            ],
        )
        .glass()
        .into()
    }

    use nk::prelude::*;
    // Pieces that become one when what they show changes. `playing` is the app's own.
    fn status(playing: bool) -> nk::Node {
        let words = if playing {
            "Clair de lune"
        } else {
            "Nothing playing"
        };
        let capsule = nk::Frame::new("status", nk::Corner::Pill, nk::text(words)).glass();
        let next = nk::Button::icon("next", "Next", "nd-media-skip-forward", "next").glass();
        nk::GlassGroup::new(nk::row![capsule, next].gap(nk::Space::S2))
            .change(words)
            .into()
    }
}

mod text {
    use nk::{Ink, Type, Weight};

    fn article() -> nk::Node {
        nk::column![
            nk::text("Chapter one").style((Type::Title2, Weight::Semibold)),
            nk::text("A paragraph as long as it needs to be.").wrap(),
            nk::text("Written yesterday")
                .style(Type::Small)
                .ink(Ink::Secondary),
            nk::ShortcutHint::new("save-keys", "<Control>s"),
        ]
        .gap(nk::Space::S2)
        .into()
    }

    // Code, in the fixed-width font the person chose. `look` is what `content` is given.
    fn code(look: &nk::WindowStyle) -> nk::Node {
        let style = look.types.fixed_width(Type::Body, Weight::Regular);
        nk::text("let x = 1;").style(style).into()
    }
}

mod icons {
    fn icon() -> nk::Node {
        nk::Image::new("network", "nd-globe", 24.)
            .ink(nk::Ink::Secondary)
            .into()
    }
}

mod focus {
    // Tab, the arrows and the focus ring come with each control. To move it from an action:
    fn found(activation: &mut nk::ActivationRequest<'_>) {
        activation.focus("search");
    }
}

mod button {
    use nk::{ButtonAppearance::*, prelude::*};

    fn buttons(changed: bool) -> nk::Node {
        nk::row![
            nk::Button::new("save", "Save", "save")
                .appearance(Default)
                .enabled(changed),
            nk::Button::new("delete", "Delete", "delete").appearance(Destructive),
            nk::Button::icon("share", "Share", "nd-contact-new", "share").tooltip("Share it"),
            nk::Link::new("site", "Web site", "https://example.org"),
        ]
        .gap(nk::Space::S2)
        .into()
    }
}

mod switch {
    fn wifi(on: bool) -> nk::Node {
        nk::ListRow::new("wifi-row", "Wi-Fi")
            .trailing(nk::Switch::new("wifi", "Wi-Fi", "toggle-wifi", on))
            .into()
    }
}

mod check {
    fn choices(sounds: bool, large: bool) -> nk::Node {
        nk::column![
            nk::CheckButton::new("sounds", "Play sounds", "toggle-sounds", sounds),
            nk::CheckButton::radio("small", "Small", "choose-small", !large),
            nk::CheckButton::radio("large", "Large", "choose-large", large),
        ]
        .into()
    }
}

mod segmented {
    fn period(chosen: usize) -> nk::Node {
        let options = ["Day", "Week", "Month"].map(String::from).to_vec();
        nk::SegmentedControl::new("period", "Period", "choose-period", options, chosen).into()
    }
}

mod slider {
    use nk::SliderRange;

    fn sliders(volume: f64, size: f64) -> nk::Node {
        nk::column![
            // From, to, step and where it is now.
            nk::Slider::new(
                "volume",
                "Volume",
                "volume",
                SliderRange::new(0., 100., 1., volume)
            ),
            nk::ListRow::new("size-row", "Size").trailing(nk::SliderEnd::new(
                "size",
                "Size",
                "size",
                SliderRange::new(8., 32., 1., size).unit(" px"),
            )),
        ]
        .into()
    }
}

mod dropdown {
    fn pickers(chosen: usize, city: &str) -> nk::Node {
        let sizes = ["Small", "Medium", "Large"].map(String::from).to_vec();
        let cities = ["Lugo", "Oslo", "Quito"].map(String::from).to_vec();
        nk::column![
            nk::DropDown::new("size", "Size", "choose-size", sizes, chosen),
            // Written or chosen: the text is the app's.
            nk::ComboBox::new("city", "City", "city", city, cities),
        ]
        .gap(nk::Space::S2)
        .into()
    }
}

mod menu {
    use nk::menu::Item;

    fn more() -> nk::Node {
        let options = ["Rename", "Duplicate"].map(String::from).to_vec();
        nk::MenuButton::new("more", "More", "more", "nd-pan-down", options).into()
    }

    // The menu bar of a window, for its `set_menu_bar`.
    fn menus(details: bool) -> nk::PopoverMenuBar {
        nk::PopoverMenuBar::new("Menus")
            .menu(
                "file",
                "_File",
                vec![
                    Item::action("new", "New", "new"),
                    Item::separator("file-line"),
                    Item::action("print", "Print", "print").enabled(false),
                ],
            )
            .menu(
                "view",
                "_View",
                vec![Item::check("details", "Details", "details", details)],
            )
    }

    // For the model's `context_menu`: what the secondary button opens on a control.
    fn context_menu(on: &nk::Key, picked: bool) -> Vec<Item> {
        match on.0.as_str() {
            "notes" => vec![Item::action("delete", "Delete", "delete").enabled(picked)],
            _ => vec![],
        }
    }

    // A menu of your own in a popover: its rows.
    fn rows(compact: bool) -> nk::Node {
        nk::column![
            nk::MenuItem::action("copy", "Copy", "copy"),
            nk::MenuSeparator::new("line"),
            nk::MenuItem::check("compact", "Compact", "compact", compact),
        ]
        .into()
    }
}

mod drag {
    use nk::Activated;
    use nk::drag::{Carried, Dropped, Over, Take};

    const NOTE: &str = "text/plain;charset=utf-8";

    // For the model's `drag`: what goes with the pointer from a row of the list "notes".
    fn drag(from: &Activated, notes: &[String]) -> Option<Carried> {
        let row = from.index().filter(|_| from.key.0 == "notes")?;
        let note = notes.get(row)?;
        Some(Carried::new(note).offer(NOTE, note.clone()).movable())
    }

    // For its `drop_over`: whether it can be let go there, and as what.
    fn drop_over(on: &Activated, over: &Over<'_>) -> Option<Take> {
        let here = on.key.0 == "archive" && over.offers(NOTE);
        here.then(|| match over.copy {
            true => Take::copy(NOTE),
            false => Take::moving(NOTE),
        })
    }

    // For its `dropped`: what was let go. True when the page changes.
    fn dropped(what: Dropped, archive: &mut Vec<String>) -> bool {
        archive.extend(String::from_utf8(what.data).ok());
        true
    }
}

mod color {
    fn editor(color: nk::Hsv) -> nk::Node {
        nk::ColorEditor::new("ink", "ink", color).into()
    }

    // On its action, with what it reports:
    fn changed(color: &mut nk::Hsv, action: &nk::Activated) {
        if let Some(new) = nk::ColorEditor::apply(*color, action.value.as_ref()) {
            *color = new;
        }
    }
}

mod entry {
    fn fields(name: &str, copies: f64, show: bool) -> nk::Node {
        nk::column![
            nk::Entry::new("name", "Name", "name", name)
                .placeholder("Your name")
                .submit("save"),
            nk::PasswordEntry::new("password", "Password", "password")
                .peek("Show password", "Hide password", "toggle-password")
                .revealed(show),
            nk::NumberField::new("copies", "Copies", "copies", copies).range(1., 99.),
        ]
        .gap(nk::Space::S2)
        .into()
    }
}

mod search {
    fn search(query: &str) -> nk::Node {
        nk::SearchEntry::new("search", "Search notes", "search", query, "Clear search")
            .placeholder("Search")
            .into()
    }
}

mod editor {
    use nk::prelude::*;

    // `changed` comes with the whole text. It scrolls inside when the window has a full page.
    fn note(text: &str) -> nk::Node {
        nk::TextView::new("note", "Note", "note", text)
            .grow()
            .into()
    }
}

mod time {
    use nk::calendar::Date;

    fn when(day: Date, time: &str) -> nk::Node {
        nk::column![
            nk::Calendar::new("day", "day", day).heading(
                "December 2026",
                "Previous month",
                "Next month",
            ),
            nk::TimeField::new("time", "Time", "time", time), // "08:30"
        ]
        .into()
    }
}

mod row {
    fn rows(theme: usize) -> nk::Node {
        let themes = ["Light", "Dark"].map(nk::ListBoxOption::new).into();
        nk::column![
            nk::Group::new(
                "card",
                nk::column![
                    nk::ListRow::new("about", "About")
                        .subtitle("Version and licence")
                        .icon("nd-dialog-information")
                        .action("open-about")
                        .chevron(),
                    nk::ListRow::new("storage", "Storage").trailing(nk::text("120 GB")),
                ]
            ),
            nk::ListBox::new("theme", "Theme", "choose-theme", themes).selected(Some(theme)),
        ]
        .into()
    }
}

mod list {
    use nk::{Key, ListRow, ListSource, Node, RowInfo};

    // Only the rows in view are built, however many there are.
    struct Songs(Vec<String>);
    impl ListSource for Songs {
        fn item(&self, index: usize) -> RowInfo {
            RowInfo {
                key: format!("song-{index}").into(),
                name: self.0[index].clone(),
            }
        }
        fn build(&self, index: usize, key: &Key) -> Node {
            ListRow::new(format!("{}/row", key.0), &self.0[index]).into()
        }
    }

    fn list(songs: &Songs, chosen: usize, row_height: f64) -> Node {
        nk::ListView::new(
            "songs",
            "Songs",
            "choose",
            songs,
            songs.0.len(),
            chosen,
            row_height,
        )
        .activate("play")
        .into()
    }

    // The room of what is still loading.
    fn loading() -> Node {
        nk::Placeholder::new("songs-loading", 240.).into()
    }
}

mod table {
    use nk::{Key, Table, TableColumn, TableRow, TableSource};

    struct Files(Vec<(String, String)>);
    impl TableSource for Files {
        fn row(&self, index: usize) -> TableRow {
            let (name, size) = &self.0[index];
            TableRow::new(name.as_str(), vec![name.clone(), size.clone()])
        }
    }

    fn table(files: &Files, chosen: Option<&Key>, row_height: f64) -> nk::Node {
        let keys = files
            .0
            .iter()
            .map(|(name, _)| name.as_str().into())
            .collect();
        Table::new("files", "Files", "choose", files, keys, row_height, chosen)
            .columns(vec![
                TableColumn::new("name", "Name").sortable(),
                TableColumn::new("size", "Size").width(120.).secondary(),
            ])
            .activate("open")
            .into()
    }
}

mod disclosure {
    fn advanced(open: bool) -> nk::Node {
        nk::Expander::new("advanced", "Advanced", "toggle-advanced", open)
            .child(nk::text("What is only seen when asked for."))
            .into()
    }
}

mod pictures {
    // A picture is asked for by a name; the app hands the pixels to its window
    // (`Window::set_pictures`) under that same name.
    fn album(chosen: Option<usize>) -> nk::Node {
        let photos = vec![
            ("beach.jpg".to_owned(), "The beach".to_owned()),
            ("forest.jpg".to_owned(), "The forest".to_owned()),
        ];
        nk::column![
            nk::Picture::new("cover", "beach.jpg", "The beach", (320., 180.)),
            nk::PictureGrid::new("album", "Album", "choose", photos, chosen, 3),
        ]
        .into()
    }
}

mod drawing {
    use nk::{DrawingArea, Shape};

    // The app draws in the slot it is given, with the inks of the surface it is on.
    fn chart(values: Vec<f64>) -> nk::Node {
        DrawingArea::painted(
            "chart",
            "Sales this week",
            (320., 120.),
            move |canvas, frame| {
                let [x, y, width, height] = frame.rect();
                let step = width / values.len() as f64;
                for (i, value) in values.iter().enumerate() {
                    let tall = height * value;
                    let bar = [x + step * i as f64, y + height - tall, step * 0.75, tall];
                    canvas.rounded_rect(bar, 3., frame.ink.accent);
                }
            },
        )
        .into()
    }

    // A mark, and an area that acts as a button without looking like one.
    fn swatch() -> nk::Node {
        let dot = Shape::Fill {
            radius: 6.,
            ink: [0, 136, 255, 255],
        };
        nk::row![
            dot.node("dot"),
            nk::ControlArea {
                name: "Choose blue".into(),
                description: String::new(),
                range: None,
                enabled: true,
            }
            .node("blue", "choose-blue"),
        ]
        .into()
    }
}

mod arrangement {
    use nk::{Arrangement, ArrangementItem, ArrangementProjection};

    fn displays(chosen: usize) -> nk::Node {
        let size = (360., 180.);
        let displays = [[0., 0., 1920., 1080.], [1920., 0., 1280., 1024.]];
        let items: Vec<_> = (displays.into_iter().enumerate())
            .map(|(i, bounds)| ArrangementItem {
                key: format!("display-{i}").into(),
                name: format!("Display {}", i + 1),
                label: (i + 1).to_string(),
                action: format!("move-{i}"),
                bounds,
                selected: i == chosen,
                movable: true,
            })
            .collect();
        let projection = ArrangementProjection::fit(&items, size, 12.);
        Arrangement::view("displays", size, projection, items)
    }
}

mod waiting {
    fn waiting(done: f64, strength: f64) -> nk::Node {
        nk::column![
            nk::ProgressBar::new("copy", done).name("Copying"),
            nk::Spinner::new("looking", 16.),
            nk::LevelBar::new("strength", strength).name("Password strength"),
            nk::LevelRing::new("memory", 0.62, 56.)
                .label("62")
                .name("Memory"),
            nk::BatteryIcon::new("battery", 0.72, 24.).charging(true),
        ]
        .gap(nk::Space::S3)
        .into()
    }
}

mod window {
    use nk::{Activated, ActivationRequest, Node, WindowModel, WindowOptions, WindowStyle};

    struct Counter {
        count: u32,
    }
    impl WindowModel for Counter {
        fn content(&self, _: &WindowStyle) -> Node {
            nk::column![
                nk::text(self.count.to_string()),
                nk::Button::new("add", "Add one", "add"),
            ]
            .into()
        }
        fn activate(&mut self, action: Activated, _: &mut ActivationRequest<'_>) -> bool {
            self.count += u32::from(action.action == "add");
            true
        }
    }

    // `nidara-new-app` writes an app around this. The style, the font and the person's
    // settings are the window's work.
    fn main() -> Result<(), String> {
        let options = WindowOptions::new("org.example.counter", "Counter", (360, 240));
        nk::run_window(options, |_| Ok(Counter { count: 0 }))
    }

    // A second window of the app, kept in its model and opened from an action.
    fn second(
        window: &mut nk::AuxiliaryWindow,
        activation: &mut ActivationRequest<'_>,
    ) -> Result<(), String> {
        window.present(activation, "Another counter", (360, 240), || Counter {
            count: 0,
        })
    }
}

mod layout {
    use nk::{Align, Padding, Space, prelude::*};

    fn page() -> nk::Node {
        let head = nk::row![
            nk::text("Inbox"),
            nk::Spacer::new("room").grow(),
            nk::Button::new("new", "New", "new"),
        ]
        .align(Align::Center);
        let tags = ["Work", "Home", "Travel"].map(|t| nk::text(t).into());
        nk::column![
            head,
            nk::Separator::new("line"),
            nk::FlowBox::new("tags", tags.to_vec()).gap(Space::S2),
        ]
        .gap(Space::S3)
        .padding(Padding::all(Space::S4))
        .into()
    }

    // Two parts and the bar the person drags between them; commands along the bottom.
    fn parts(list: nk::Node, note: nk::Node, at: f64) -> nk::Node {
        let send = nk::Button::new("send", "Send", "send");
        nk::column![
            nk::Paned::new("parts", "Width of the list", "resize", list, note).position(at),
            nk::ActionBar::new("actions", "Actions").end(send),
        ]
        .into()
    }
}

mod grid {
    use nk::Cell;

    fn board() -> nk::Node {
        let cell = |at, span, text| Cell {
            at,
            span,
            child: nk::text(text).into(),
        };
        // Two columns of 120 with 8 between them; the second row's cell spans both.
        let cells = vec![
            cell((0, 0), (1, 1), "One"),
            cell((1, 0), (1, 1), "Two"),
            cell((0, 1), (2, 1), "Both"),
        ];
        nk::Grid::new("board", 2, 120., 8., cells).into()
    }
}

mod scroll {
    use nk::prelude::*;

    // A window's page scrolls by itself: this is for a part of it.
    fn log(lines: &[String]) -> nk::Node {
        let lines = lines.iter().map(|l| nk::text(l).into()).collect();
        nk::Scroll::new("log", nk::Column::new("lines", lines))
            .height(200.)
            .into()
    }
}

mod overlay {
    use nk::{Align, Padding, Space, prelude::*};

    fn photo() -> nk::Node {
        let close = nk::Button::icon("close", "Close", "nd-window-close", "close").glass();
        nk::Overlay::new(
            "photo",
            nk::Picture::new("beach", "beach.jpg", "The beach", (320., 180.)),
        )
        .layer(Align::End, Align::Start, Padding::all(Space::S2), close)
        .into()
    }
}

mod constraints {
    use nk::constraint::{Item, Rule};

    // A title that takes what two buttons leave, whatever they say.
    fn bar(title: &str) -> Result<nk::Node, String> {
        let bar = nk::ConstraintLayout::new(
            "bar",
            vec![
                Item::new(
                    nk::Button::new("back", "Back", "back"),
                    Rule::Start,
                    Rule::Center,
                ),
                Item::new(
                    nk::Button::new("done", "Done", "done"),
                    Rule::End,
                    Rule::Center,
                ),
                Item::new(
                    nk::Label::new("title", title),
                    Rule::Between("back".into(), "done".into(), nk::Space::S3),
                    Rule::Center,
                ),
            ],
        )?;
        Ok(bar.into())
    }
}

mod adaptive {
    // The same page in a narrow window and in one with room.
    fn page() -> nk::Node {
        nk::Adaptive::new("page", nk::column![nk::text("List"), nk::text("Note")])
            .expanded(nk::row![nk::text("List"), nk::text("Note")])
            .into()
    }
}

mod reveal {
    fn more(open: bool) -> nk::Node {
        nk::Revealer::new("more", open, nk::text("It slides in and out.")).into()
    }
}

mod deck {
    use nk::DeckPage;

    fn steps(step: &str) -> nk::Node {
        nk::PageDeck::new(
            "steps",
            step,
            vec![
                DeckPage::new("name", nk::text("What is your name?")),
                DeckPage::new("done", nk::text("All done.")),
            ],
        )
        .slide(true)
        .into()
    }
}

mod tabs {
    use nk::{Tab, TabView, assemblies::TabOverview};

    fn notes(chosen: &str, overview: bool) -> nk::Node {
        let tabs = vec![
            Tab::new("home", "Home", nk::text("The first note")),
            Tab::new("trip", "Trip", nk::text("The second note")),
        ];
        let count = tabs.len();
        let view = TabView::new("notes", "Notes", tabs, chosen, "choose-tab")
            .close("close-tab", "Close tab");
        nk::column![
            nk::TabButton::new("all", "Show open tabs", count, "overview"),
            // Every tab at once, over the pages.
            TabOverview::new(overview, "overview", "Open tabs").over(view),
        ]
        .into()
    }
}

mod popovers {
    fn info() -> nk::Node {
        nk::PopoverButton::new(
            "info",
            "About this folder",
            "nd-dialog-information",
            nk::text("12 notes, 3 of them shared."),
        )
        .into()
    }
}

mod tooltips {
    use nk::prelude::*;

    fn share() -> nk::Node {
        nk::Button::icon("share", "Share", "nd-contact-new", "share")
            .tooltip("Share the note")
            .into()
    }
}

mod sidebar {
    use nk::{SidebarEntry, SidebarLabels, SidebarList, Window, assemblies::SidebarLayout};

    // The window's layout, from the model's `configure_window`…
    fn configure_window(window: Window) -> Window {
        window.with_layout(SidebarLayout::new(SidebarLabels::system()).page_width(480.))
    }

    // …or the two side by side, with nothing of the page under the sidebar.
    fn configure_split(window: Window) -> Window {
        window.with_layout(SidebarLayout::new(SidebarLabels::system()).split())
    }

    // …and its list, from the model's `sidebar`.
    fn sidebar(page: usize) -> nk::Node {
        let entries = [("Notes", "nd-clipboard-list"), ("Trash", "nd-user-trash")];
        SidebarList::new("pages")
            .entries(entries.into_iter().enumerate().map(|(i, (title, icon))| {
                SidebarEntry::new(format!("page-{i}"), title, icon, format!("page-{i}"))
                    .selected(i == page)
            }))
            .into()
    }

    // The window's own controls, from the model's `header`: capsules in its title band,
    // in place of the title. A page of `Window::with_page_to_edges` scrolls under them.
    fn header(as_icons: bool) -> nk::Node {
        let view = |key: &str, name: &str, icon: &str, on: bool| -> nk::Node {
            nk::Button::icon(key, name, icon, key)
                .role(nk::Role::Radio)
                .marked(on)
                .into()
        };
        nk::HeaderCapsule::new(
            "view",
            vec![
                view("as-list", "List", "nd-view-list", !as_icons),
                view("as-icons", "Icons", "nd-view-grid", as_icons),
            ],
        )
        .into()
    }
}

mod dialog {
    use nk::assemblies::{Alert, DialogAnswer, DialogButton};

    // Returned from the model's `alert` while it waits, with the control that asked.
    fn alert(asking: bool) -> Option<(nk::Key, Alert)> {
        asking.then(|| {
            let alert = Alert {
                title: "Delete the note?".into(),
                message: "It cannot be recovered.".into(),
                detail: None,
                buttons: vec![
                    DialogButton::cancel("cancel", "Cancel"),
                    DialogButton::destructive("delete", "Delete"),
                ],
                countdown: None,
            };
            ("delete".into(), alert)
        })
    }
    // Its answer, in the model's `answered`.
    fn answered(answer: DialogAnswer) -> bool {
        matches!(answer, DialogAnswer::Button(id) if id == "delete")
    }

    // Which file to open, from the model's `file_question`. An app that edits files keeps an
    // nk::assemblies::Document, which asks this and the rest:
    // `nidara-new-app --shape document`.
    fn file_question(asking: bool) -> Option<nk::FileQuestion> {
        asking.then(|| nk::FileQuestion::open("Open").types("Pictures", ["image/png"]))
    }

    use nk::assemblies::{About, ColorDialog, FontChoice, FontDialog};
    use nk::{Activated, ActivationRequest, Button, WindowDialog, WindowStyle};

    enum Open {
        About,
        Color,
        Font,
        Rename(String),
    }
    struct App {
        open: Option<Open>,
        name: String,
        color: nk::Hsv,
        font: FontChoice,
    }

    impl nk::WindowModel for App {
        fn content(&self, _: &WindowStyle) -> nk::Node {
            nk::column![
                nk::text(&self.name),
                Button::new("rename", "Rename", "rename"),
                Button::new("color", self.color.hex(), "color"),
                nk::FontButton::new("font", &self.font, "font"),
                Button::new("about", "About", "about"),
            ]
            .gap(nk::Space::S2)
            .padding(nk::Padding::all(nk::Space::S4))
            .into()
        }

        fn activate(&mut self, action: Activated, _: &mut ActivationRequest<'_>) -> bool {
            self.open = match action.action.as_str() {
                "rename" => Some(Open::Rename(self.name.clone())),
                "color" => Some(Open::Color),
                "font" => Some(Open::Font),
                "about" => Some(Open::About),
                _ => return false,
            };
            true
        }

        // What is open: the control that asked, and what its answer does. The words of the
        // ready-made ones are in the person's language already.
        fn dialog(&self) -> Option<WindowDialog<Self>> {
            Some(match self.open.as_ref()? {
                Open::About => About::new("Notes")
                    .version("1.0")
                    .over("about", |app: &mut App, _| app.open = None),
                Open::Color => ColorDialog::new(self.color).over("color", App::colored),
                Open::Font => FontDialog::new(self.font.clone()).over("font", App::lettered),
                Open::Rename(_) => rename(),
            })
        }
    }
    impl App {
        // None is Cancel.
        fn colored(&mut self, color: Option<nk::Hsv>) {
            self.open = None;
            self.color = color.unwrap_or(self.color);
        }
        fn lettered(&mut self, font: Option<FontChoice>) {
            self.open = None;
            self.font = font.unwrap_or(self.font.clone());
        }
    }

    // A Dialog of the app's own. The model keeps what is being edited.
    fn rename() -> WindowDialog<App> {
        WindowDialog::new("rename", "Rename")
            .content(|app: &App, _| match &app.open {
                Some(Open::Rename(to)) => nk::Entry::new("to", "Name", "to", to).into(),
                _ => nk::text("").into(),
            })
            .changed(|app, action| {
                app.open = action.text().map(|to| Open::Rename(to.into()));
            })
            .buttons(|app| {
                let named = matches!(&app.open, Some(Open::Rename(to)) if !to.is_empty());
                vec![
                    DialogButton::cancel("cancel", "Cancel"),
                    DialogButton::accept("ok", "Rename").enabled(named),
                ]
            })
            .answered(|app, answer| {
                let open = app.open.take();
                if let (Some(Open::Rename(to)), DialogAnswer::Button(_)) = (open, answer) {
                    app.name = to;
                }
            })
    }
}

mod system_dialog {
    // Questions of the desktop itself, with no window behind them. An app's alert belongs
    // to its window: see "Dialog and alert".
}

mod sections {
    fn sound(volume: nk::Node) -> nk::Node {
        nk::Section::new("sound", "Sound", nk::Group::new("sound-card", volume))
            .footer("The volume of this app alone.")
            .into()
    }
}

mod people {
    use nk::{Avatar, Crop, ImageCropper};

    fn photo(crop: Crop) -> nk::Node {
        nk::column![
            Avatar::new("me", "Ana Ruiz", 64.), // With no picture, the initials.
            Avatar::new("her", "Sara Vidal", 64.).picture(Some("sara.jpg")),
            ImageCropper::new(
                "crop",
                "Photo",
                "Zoom",
                "crop",
                "sara.jpg",
                (1200, 800),
                crop
            ),
        ]
        .into()
    }

    // On its action, with what it reports:
    fn cropped(crop: &mut Crop, action: &nk::Activated) {
        if let Some(new) = ImageCropper::apply(*crop, (1200, 800), action.value.as_ref()) {
            *crop = new;
        }
    }

    // All of them in one row that scrolls across, the chosen one in the middle.
    fn strip(names: &[String], chosen: usize) -> nk::Node {
        let film = |name: &String| (name.clone(), name.clone(), "nd-file".to_owned());
        let films = names.iter().map(film);
        nk::FilmStrip::new("strip", "Album", "choose", films, Some(chosen), 72.)
            .open("open")
            .into()
    }
}

mod messages {
    use nk::{EmptyState, InlineFeedback, Toast, ToastOverlay};

    fn page(notes: Vec<nk::Node>, error: bool) -> nk::Node {
        let mut page = nk::Column::new("notes", notes);
        if error {
            page = nk::column![
                page,
                InlineFeedback::error("error", "The name is already used")
            ];
        }
        page.into()
    }

    // What `WindowModel::foot` returns: over the page, at the foot of the window.
    // It goes away by itself, or with its button.
    // In part of a page: `ToastOverlay::new(key, content, toast)`.
    fn foot(moved: bool) -> Option<nk::Node> {
        let toast = moved.then(|| {
            Toast::new("moved", "Note moved to the trash", "toast-gone", "Close")
                .button("Undo", "undo")
        });
        Some(ToastOverlay::foot("said", toast).into())
    }

    fn nothing() -> nk::Node {
        EmptyState::new("empty", "nd-clipboard-list", "No notes")
            .description("Write one and it will be here.")
            .child(nk::Button::new("new", "New note", "new"))
            .into()
    }
}

mod facts {
    use nk::{Badge, CapacityBar, CapacityInk, CapacityPart};

    fn disk() -> nk::Node {
        let parts = vec![
            CapacityPart::new("Photos", 60., CapacityInk::Accent).detail("60 GB"),
            CapacityPart::new("Free", 40., CapacityInk::Free).detail("40 GB"),
        ];
        nk::column![
            nk::row![nk::text("Disk"), Badge::new("ssd", "SSD")],
            CapacityBar::new("disk", "Disk use", parts).legend(),
        ]
        .into()
    }
}

mod swatches {
    fn accents(chosen: usize) -> nk::Node {
        let colors = [("Blue", "#0088ff"), ("Green", "#34c759")]
            .into_iter()
            .map(|(name, hex)| (name, nk::Hsv::from_hex(hex, 0.)))
            .filter_map(|(name, color)| Some((name.into(), color?.color())))
            .collect();
        nk::ColorSwatches::new("accent", "Accent", "choose-accent", colors, chosen).into()
    }
}

mod map {
    use nk::{Map, MapLabels, MapMarker, MapShapes};

    // The shapes are the app's: an area and its rings of (longitude, latitude).
    fn map(countries: MapShapes, chosen: Option<&str>) -> nk::Node {
        let labels = MapLabels {
            zoom_in: "Zoom in".into(),
            zoom_out: "Zoom out".into(),
            world: "Whole world".into(),
        };
        Map::new("world", "Where you are", "choose-place", countries, labels)
            .names([("ES", "Spain"), ("JP", "Japan")])
            .selected(chosen)
            .markers(vec![MapMarker {
                label: "Madrid".into(),
                longitude: -3.7,
                latitude: 40.4,
            }])
            .into()
    }
}

mod navigation {
    use nk::{NavigationPage, NavigationStack};

    // The path from the first page to the one in view.
    fn album(photo: Option<&str>) -> nk::Node {
        let mut path = vec![NavigationPage::new(
            "album",
            "Album",
            nk::text("Every photo"),
        )];
        if let Some(photo) = photo {
            path.push(NavigationPage::new("photo", photo, nk::text("One photo")));
        }
        NavigationStack::with_header("photos", path, "back").into()
    }
}

mod files {
    use nk::{
        assemblies::{FileList, PathBar, PlacesSidebar},
        files::{Entry, Place},
    };
    use std::path::Path;

    // For an app that shows folders. To open or save one file, return an nk::FileQuestion.
    fn folder(
        look: &nk::WindowStyle,
        path: &Path,
        entries: &[Entry],
        places: &[Place],
        chosen: Option<usize>,
        row_height: f64,
    ) -> nk::Node {
        let list = FileList::new(
            "files",
            "Files",
            entries,
            "choose",
            "open",
            &look.types,
            row_height,
        )
        .headers("Name", "Size", "Modified")
        .cursor(chosen);
        nk::row![
            PlacesSidebar::new("places", places, "go-place").current(path),
            nk::column![PathBar::new("path", path, "go-folder"), list],
        ]
        .into()
    }
}

mod shortcuts {
    use nk::WindowShortcut;

    // From the model's `shortcuts`: each does what its action does.
    fn shortcuts() -> Vec<WindowShortcut> {
        vec![
            WindowShortcut::new("<Control>n", "new"),
            WindowShortcut::new("<Control>s", "save"),
        ]
    }

    // The list of them, returned from the model's `dialog` while it is open. An empty key: no
    // control asked for it, a shortcut did.
    fn list<App: nk::WindowModel + 'static>(closed: fn(&mut App)) -> nk::WindowDialog<App> {
        use nk::assemblies::{Shortcut, ShortcutsDialog, ShortcutsSection};
        let notes = vec![
            Shortcut::new("New note", "<Control>n"),
            Shortcut::new("Save", "<Control>s"),
        ];
        ShortcutsDialog::new(vec![ShortcutsSection::new("Notes", notes)]).over("", closed)
    }
}
