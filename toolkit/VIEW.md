<!-- SPDX-License-Identifier: LGPL-3.0-or-later -->
# nk-view — layout and interaction for shell surfaces (contract)

Part of #1048 (read it first: why one description, what is out of scope). **Status: accepted. Pieces 1
to 6 and 8 (§2 to §9) are built in `toolkit/crates/nk-view`, which no surface uses yet. The NC's
behaviour is decided (end of file). §12, the Control Center's, is proposed (2026-11-11).**

This file covers the two pieces that the shell inventory of 2026-11-10 ranked first:

1. **A box that places its children**: rows and columns with gap, padding and alignment.
2. **One interaction state** (hover, press, focus) that the toolkit derives and declares to Hyalo.

A third piece is needed with them: **the pane** (a card of glass). It is the unit Hyalo's state
budget counts in. Animation, scrolling, overlay, tile grid, gestures, tooltip and calendar are
later contracts, except animation, the swipe, scrolling and the overlay, which §6 to §9 add.
The rest are not in it (§10).

## How an app writes it: the `nk` API (#1079, owner 2026-11-18)

An app or the shell depends on the `nidara-kit` package and writes `nk::` (as gtk-rs apps write
`gtk::`). Every piece is a type named for what it is, GTK's name where GTK has the same piece,
and built one way: `new` with what it cannot do without, chained setters for the rest, and into
the tree with `.into()`. The setters every piece has (`grow`, `width`, `height`, `row_floor`,
`presentational`) are the `nk::Widget` trait's: `use nk::prelude::*;`.

| Piece | Type |
|---|---|
| One beside the other, one under the other | `nk::Row`, `nk::Column` |
| Over a base | `nk::Overlay` |
| Sibling and parent anchors (§42) | `nk::ConstraintLayout` |
| Tiles on cells; a scrolled region; open and close in place | `nk::Grid`, `nk::Scroll`, `nk::Revealer` |
| A heading, a group of rows and an optional note under it | `nk::Section::new(key, title, group)`, `.footer(text)` |
| Settings' card; a frame, painted or of glass | `nk::Group`, `nk::Frame` (`.glass()`) |
| What a whole is divided into (§44) | `nk::CapacityBar`, `nk::CapacityPart`, `nk::CapacityInk` |
| Areas of the world to choose from (§43) | `nk::Map`, `nk::MapShapes`, `nk::MapMarker` |
| Room; a row not built; room a surface or an app paints (§12.3) | `nk::Spacer`, `nk::Placeholder`, `nk::DrawingArea` (`DrawingArea::painted`, `nk::DrawingAreaFrame`) |
| Text; a glyph | `nk::Label`, `nk::Image` |
| A picture at a size; pictures to choose one of; a row of them that scrolls across | `nk::Picture`, `nk::PictureGrid`, `nk::FilmStrip` |
| The window's own controls in its header | `WindowModel::header`, `nk::HeaderCapsule` |
| A button (labelled, or `with_child` anything) | `nk::Button` |
| On/off; checkbox or radio | `nk::Switch`, `nk::CheckButton` |
| One of several; one of a few; colour samples | `nk::DropDown`, `nk::SegmentedControl`, `nk::ColorSwatches` |
| A value in a range; one at a list row's end | `nk::Slider` (`nk::SliderRange`), `nk::SliderEnd` |
| Text the kit edits; search | `nk::Entry`, `nk::SearchEntry` |
| A header that shows what follows; a long list | `nk::Expander`, `nk::ListView` |
| Pages of which one shows at a time (§20); pages pushed over one another (§21) | `nk::PageDeck` of `nk::DeckPage`s; `nk::NavigationStack` of `nk::NavigationPage`s |
| Work of unknown length; a view with nothing to show yet (§22) | `nk::Spinner`, `nk::EmptyState` |
| A line between two things; a level the app measures; text that goes to an address (§35) | `nk::Separator`, `nk::LevelBar`, `nk::LevelRing`, `nk::BatteryIcon`, `nk::ProgressBar`, `nk::Link` |
| A number typed or stepped; a message under a field; an app's About (§36) | `nk::NumberField`, `nk::InlineFeedback`, `nk::assemblies::About` |
| Two panes and the divider between them; a row of commands along an edge; children that go on to a new line; a text field that offers texts to choose from (§37) | `nk::Paned`, `nk::ActionBar`, `nk::FlowBox`, `nk::ComboBox` |
| A short message that goes by itself (§23) | `nk::ToastOverlay` with an `nk::Toast` |
| A part of a view in other forms at other widths (§24) | `nk::Adaptive` |
| Rows of cells under columns, sorted from the headers; a tree of them (§25) | `nk::Table` (`nk::TableColumn`, `nk::TableRow`, `nk::TableSource`, `nk::TableSort`) |
| Pages chosen from a strip of tabs that the app opens and closes (§26) | `nk::TabView` of `nk::Tab`s |
| Every tab as a card with its page's picture, and the button that opens it (§30) | `nk::assemblies::TabOverview::over(tab_view)`, `nk::TabButton` |
| A row of large icons, one of them chosen (§31) | `nk::shell::IconChooser` of `nk::shell::IconEntry`s |
| A row of virtual desktops, each its picture over its name (§31) | `nk::shell::DesktopChooser` of `nk::shell::DesktopEntry`s |
| An app's windows, each its picture over its title, to choose one (§31) | `nk::shell::WindowChooser` of `nk::shell::WindowEntry`s |
| What a node says of itself when the pointer rests on it (§27) | `.tooltip(text)` on any node, `.pointing_tooltip(text)` with a pointer; `nk::shell::Tooltip` and `nk::shell::TooltipTiming` on a surface of its own |
| A popup of controls the user acts on, opened by a button and pointing at it (§28) | `nk::PopoverButton`; `nk::shell::Popover` on a surface of its own |
| The keys of a shortcut on keycaps; an app's shortcuts in a dialog with a search (§29) | `nk::ShortcutHint`; `nk::assemblies::ShortcutsDialog` of `nk::assemblies::ShortcutsSection`s of `nk::assemblies::Shortcut`s |
| File browser views | `nk::assemblies::PlacesSidebar`, `nk::assemblies::FileList`, `nk::assemblies::PathBar` over `nk::files` |
| Font preview and modal chooser | `nk::FontButton`, `nk::assemblies::FontDialog` with `nk::assemblies::FontChoice` |
| A colour by hue, saturation and brightness; a modal chooser that previews as it goes | `nk::ColorEditor` of an `nk::Hsv` (an area and `SliderRange::hue`, each showing its whole range at any size); `nk::assemblies::ColorDialog` |
| Single-selection list inside a group | `nk::ListBox`, `nk::ListBoxOption` |
| A row of a list or a group of rows; a sidebar's page; a menu's row | `nk::ListRow`, `nk::SidebarEntry`, `nk::MenuItem` |

**The short form (#1274).** A page says only what is its own:

```rust,ignore
nk::actions! {
    enum Do { Name = "name", Save = "save" }
}

fn content(&self, _: &nk::WindowStyle) -> nk::Node {
    nk::column![
        nk::text("Your name is shown when you log in."),
        nk::Entry::new("name", "Name", Do::Name, &self.name),
        self.error.as_ref().map(|e| nk::text(e).ink(nk::Ink::Secondary)),
        nk::Button::new("save", "Save", Do::Save).enabled(!self.name.is_empty()),
    ]
    .gap(nk::Space::S3)
    .into()
}

fn activate(&mut self, action: nk::Activated, _: &mut nk::ActivationRequest<'_>) -> bool {
    match action.of() {
        Some(Do::Name) => self.name = action.text().unwrap_or_default().into(),
        Some(Do::Save) => self.save(),
        None => return false,
    }
    true
}
```

- `nk::row![]`, `nk::column![]` and `nk::children![]` take pieces, an `Option` of one (nothing
  when it is `None`) and a `Vec<Node>`, with no `.into()` each.
- `nk::text(…)` is a `Label` with no key. A label is Body unless `.style(…)` says otherwise.
- **A piece without a key is named by its place** (`parent/#2`). That is for what keeps nothing:
  text, rows, columns, glyphs. What keeps focus, text, scroll or an open state (a control, a
  field, a list) has a key of its own, or it passes what it keeps to whatever takes its place.
- `nk::actions!` declares an app's actions once. The names in quotes are what menus, shortcuts and
  agents use, so they do not change with the code. `Activated::of`, `text` and `index` read them.

**An app's words (#1187).** `nk::strings!("en", "es");` reads `i18n/en.json` and `i18n/es.json`
beside the app's `Cargo.toml`, flat objects of key and text, the first being the language it is
written in. It gives the module `t("key")`, `tf("key", &[("name", value)])` for a text with
`{name}` in it and `tn("key", n)` for a count, whose forms are `key.one`, `key.few`, `key.many` and
`key.other` with `{n}`. The language is `LANG`'s; a text it lacks is the first language's. The
macro adds a test that fails when a language lacks a text or fills other names. An app whose person
chooses the language while it is open calls `nk::strings::speak("es")`; `Strings::under(prefix)`
takes one program's part of a catalogue several share.

**Checking an app.** `nk::check_app!(window(), { "empty" => App::default(), … })`, after
`nk::strings!`, adds two tests; `nidara-new-app` leaves it in place. `the_code_follows_the_kit`
reads `src/`, `i18n/` and `Cargo.toml`: a text a person reads written in the code, a key no
language has or nobody uses, an emoji, a colour of the app's own, `fs::write` and `File::create`,
waiting on the window's thread, `nk::shell`, another toolkit. `// check: allow, <why>` on a line or
over it lets it be. `every_window_works` lays out each model named, with no desktop: in every
language, no text of the app's is cut; as asked and 360 px wide, told to the model's `update_window`, nothing falls out, no key is
twice, every control has a name and every `nd-` icon exists; then `nk::audit` (§13.4) uses each
control. A `dialog` of the app's own that is open is tried too; the kit's own (About, a colour) are
the kit's to try. Name a model for each page and state. It does not say whether the app is right
or clear: that is for the app's own tests and for whoever opens it.

**Using an app in its tests.** `nk::check::Story` (`check/story.rs`) opens a window's model with no
desktop and does what a person does, each control by its key: `click`, `write` (replaces what a field
holds), `choose` (a row of a drop-down or a menu button, by its label), `set` (a slider), `key` (where
the focus is, else a shortcut), `answer` (a button of the alert or of the app's own dialog, by its id),
`file` (the file question), `close`, `until` (polls the background, ten seconds at most), `speaking`
(another language) and `change` (the model, from outside). `sees`, `sees_no`, `is_closed` and `model`
say how it went; `read` gives the window in words and `picture` leaves one with `NK_PICTURES`. It goes
through the same views, input and focus as the window, and what is open over it takes the input. A step
that cannot be done stops the test with the window in words. The kit's own dialogs, popovers and the
clipboard are not in it.

**Proposing what is missing.** `nidara-propose` writes a page with what the app needed and how its
author would have liked to write it, refuses to go on while it is unfinished or tells a folder or an
address of the person's, and opens it in their browser as an issue. It has no way to send it: that is
the person's.

**Seeing it with no desktop.** `NK_PICTURES=<folder> cargo test every_window_works` also leaves a
picture of each of those models there: `<name>.png`, `.dark.png`, `.narrow.png`, one for each other
language (`.es.png`) and `.dialog.png` for the form of a dialog of its own. The window paints them
as on a compositor without the kit's glass (`check/picture.rs`): the pieces, their places and
their colours are the app's; the glass, the window's buttons and an alert are not in them.

**A new app.** `nidara-new-app "My App"` creates one that runs: window, words in two languages,
launcher, icon, Arch package, an `AGENTS.md` and the `nidara-app` skill, which says how to make the
rest (`.claude/skills/nidara-app/SKILL.md`). `--shape sidebar` starts from a list of pages,
`--shape document` from an editor that opens and saves files.

`Node` stays the tree's one value (what `Window` and `ViewState` take), but its constructors
are the kit's own: the rest of this file names the public types.

## The toolkit and the library

Two packages stand behind the one name `nk::`, as libadwaita stands over GTK:

| Package | What it is | What goes in it |
|---|---|---|
| `crates/nk-view`, **the toolkit** | How each piece works: layout, input, focus, the reader, motion, the window and its dialogs | A piece GTK itself has, or one the others need |
| `crates/nk-library`, **the library** | Nidara's own pieces and ready-made assemblies: `Badge`, `EmptyState`, `Toast`, `Section`, `Map`, `ImageCropper`, the sidebar, the tab overview, the file views, the tiles, the notification card | A piece GTK leaves to libadwaita or to the app |
| `crates/nidara-kit`, **`nk::`** | Both, re-exported by name; the only one an app depends on | Nothing of its own |

**What an app sees and what the desktop sees (#1187).** `nk::` and `nk::assemblies` are the app's, and
they are promised: `STABILITY.md` says what and how it changes, and `API.txt` lists it
(`node scripts/kit-api.mjs` writes it; run it and commit it with any change to the public API).
`nk::shell` is for a program with surfaces of its own (the shell, the lock screen): the hosts and
views, popups on a surface, each piece's measures, the tiles, the notification card, the icon grid
and the window chooser. It is not promised, and an app does not use it.

- **Mixing them does not compile.** The library depends on the toolkit, so the toolkit cannot
  name a library piece. When the toolkit needs something from one, the toolkit gains a general
  mechanism and the library uses it; never the reverse.
- **An app cannot make pieces.** `nk_view::making::Make` is the door to `Node`'s constructors for
  the crates that make pieces. `nidara-kit` hides it, and a `compile_fail` test there keeps it
  hidden.
- **What the toolkit offers a piece made outside it:**
  - `Part::custom(component)` puts any `Component` in a node; `Part::as_custom::<T>()` reads it
    back. `Value::custom(v)` and `Value::as_custom::<T>()` carry a value the toolkit does not
    know (a `Crop`, a `MapPlace`).
  - `tokens.sheet.style::<T>()` reads a style of the piece's own (`SheetStyle`), once per
    appearance. The library's are methods of `Tokens` through `LibraryTokens` (`tokens.tile()`,
    `tokens.badge()`), in `nk::prelude`. They are read when first drawn, so
    `every_style_reads_from_the_generated_export` tries them all against the real export.
  - `WindowLayout` lays a window's content its own way (`Window::with_layout`,
    `Window::edit_layout`); `SidebarLayout` is the library's.
  - `TabView::cover` shows a page over a tab view's pages; `TabOverview::over(view)` uses it.
- **Dialog and Alert are the toolkit's** (GTK has `GtkAlertDialog`; they are tied to the window's
  modal host), as are `Group` and `ListRow`, which `ListBox` is made from. `nk::assemblies` still
  lists the dialogs, whose types live in `nk_view::dialogs`.
- **Tests** of a library piece live in `nk-library`, over the shared helpers of
  `nk_view::testing` (feature `testing`, for tests only).

## The kit's levels (#1296, owner 2026-12-06)

The owner's rule: **basic elements on one side, and widgets made from those elements on the
other.** A ready-made assembly, such as the window with a sidebar that Settings has, makes that
kind of app easy to build. It is optional, and it is not the shape every window has to take.
GTK and SwiftUI are layered the same way. Every piece of the kit belongs to exactly one level,
and **a new piece states its level before it is written**. A review asks that question first.

| Level | What it is | May use | GTK | SwiftUI |
|---|---|---|---|---|
| **0. Platform** | Surfaces on screen, rendering, text, the reader bridge, icons, tokens and the portal | nothing of the kit above it | GDK, GSK, Pango, AT-SPI | the system |
| **1. Basic elements** | The pieces a widget is made from: boxes, grid, overlay, scroll, reveal, text, icon, glass, drawing room; one placement; input behaviours; reader roles; motion | level 0, through a host only | `GtkWidget`, layout managers, event controllers, `GtkSnapshot` | stacks, `Text`, `Image`, modifiers, gestures |
| **2. Widgets** | A button, a switch, an entry, a list, a menu, a popover… | level 1 only. It never opens a surface itself: it asks its host | `GtkButton`, `GtkEntry`, `GtkListView`, `GtkPopover` | `Button`, `TextField`, `List`, `.popover` |
| **3. Ready-made assemblies** | Optional patterns made of widgets: a window with a sidebar, standard dialogs, file views, the shell's cards and tiles | levels 1 and 2. It adds no input, paint or placement mechanism of its own | `AdwNavigationSplitView`, `GtkFileDialog`, `AdwAboutDialog` | `NavigationSplitView`, `.fileImporter` |
| **Host** | Puts a tree of levels 1–3 on a level 0 surface and runs it: layout, paint, input, focus, the reader, the surfaces its widgets ask for | everything; it contains no widget or assembly | `GtkWindow`, `GtkRoot`, gtk4-layer-shell | `Window`, `WindowGroup` |

Rules that follow:
- **Each level uses only the levels below it.** Nothing in levels 1–3 names a level 0 type. An
  app sees level 0 only through its host.
- **A host is the same for every kind of surface:** a toplevel, a layer surface, a popup, a
  sublayer, a lock surface. A menu, a popover or a tooltip exists once. Its host decides whether it
  opens in a popup or in a sublayer.
- **A widget never computes where its own content goes** (#1200) and never loads its own style.
  It takes the measures for its tokens from its host.
- **An assembly can always be done without.** Whatever it does, an app can also build from the
  widgets it uses. A window without a sidebar is a window, not a "simple" one.

### Every piece brings its type

A piece writes its own text in its own step of the type scale; an app never hands it one. The
step is part of what the piece is, as its padding is, so a row, a badge or an empty state reads
the same in every program:

| Step | Pieces |
|---|---|
| Body | `Link`, `TimeField`, `Calendar` (today in Bold), `SliderEnd`'s value, `ListRow`'s title (so `ListBox` too), `SidebarEntry`, `PathBar`, `Toast`, `EmptyState`'s description, `Arrangement`, the back button of `NavigationStack::with_header` |
| Body at Medium | `Section`'s heading |
| Small | `ListRow`'s second line, `Section`'s note, `InlineFeedback`; at Medium, `Button`, `DropDown` and `SegmentedControl`, from their tokens |
| Caption | `ShortcutHint`; at Medium, `Badge`, a `SidebarList` section's heading and `FileList`'s column titles |
| Title2 at Bold | `EmptyState`'s title |
| Title3 at Medium | the title of `NavigationStack::with_header` |
| Its own size | `Avatar`, from its disc |

- **It is an `nk::TypeStyle`**: a step and a weight, `(Type, Weight)`, or one of its names
  (`TypeStyle::BODY`, `SMALL`, `CAPTION`). It is looked up in the window's type scale when the
  text is laid out, so a view needs no scale to be written and follows the user's font size.
- **`nk::Label` is the one piece that asks**: what a text is for is the app's to say. It takes
  an `nk::TypeStyle` or a whole `TextStyle`. `Label::centered` centres its lines on each other,
  for a wrapped text in the middle of a page; where the text's box goes is still its `Place`.
- **An exception is asked for by name**, after the piece is made:
  `ListRow::title_style`, `InlineFeedback::style`. Where a piece has no such setter, its step is not the app's to change.
- **`FileList` still takes a whole style**, which also sizes its columns. The desktop's tiles,
  icon grid and notification card take the `base` they scale their own sizes from.

### Where each piece is today

What this table records:
- **Today**: where the piece is, as of 2026-12-06.
- **Level**: where it belongs.
- A **→** marks a piece in the wrong place, with where it goes.

#1296 gives the order of the moves; the names follow #1294.

| Level | Pieces | Today |
|---|---|---|
| 0 | `nk-wayland` (toplevel, layer shell, popups, `nidara-layers-v1` sublayers, session lock), `nk-render`, `nk-text` (`TextStyle`, `FontFace`), `nk-a11y`, `nk-icons`, `nk-platform` (portal appearance, token exports, materials), `nk-files`, `nk-world` (the countries `nk::Map` draws, added by the apps that show one) | In place. → `TextStyle` and `FontFace` are re-exported to apps; they should come through a host or a widget |
| 1 | Nodes `Stack` (`Row`, `Column`), `Grid`, `Constraints`, `Overlay` (with its `OverlayChild` items), `Scroll`, `Reveal`, `Text`, `Icon`, `Spacer`, `Frame` (glass or painted), `Drawing` and `DrawingArea` (`Painter`); `Align`, `Axis`, `Justify`, `Padding`, `Corner`, `Space`, `Ink`, `Wash`; `Key`, `Role`, `Notice`; `ViewState` with its input, focus and motion (`Activated`, `KeyInput`, `ScrollBy`, `Ticked`, `Transition`); `Tokens`, `Radii`, `Motion`, `Bezier` | `view.rs`, `state.rs`, `layout.rs`, `motion.rs`, `transition.rs`, `tokens.rs`. → `Kind::Group` ("Settings' card") is a widget: level 2, made from a level 1 box with a background. → `Kind::Control` grows with every widget: split into #1200's pieces. → `Kind::Placeholder` belongs to `ListView`. → Five ways to place: one (#1200, "The pieces a widget is made from") |
| 2 | `Label`, `Image`, `Picture`, `Avatar`, `Spinner`, `Badge`, `ShortcutHint`, `Separator`, `LevelBar`, `LevelRing`, `BatteryIcon`, `ProgressBar`, `CapacityBar`, `InlineFeedback`; `Button`, `Link`, `CheckButton`, `Switch`, `Slider`, `SliderEnd`, `SegmentedControl`, `ColorSwatches`, `DropDown`, `ComboBox`, `MenuButton`, `shell::BarCapsule`, `GlassGroup`, `PopoverButton`, `FontButton`, `TimeField`, `Calendar`, `NumberField`; `Entry`, `TextView`, `PasswordEntry`, `SearchEntry`; `Expander`, `Revealer`; `Group`, `ListRow`, `ListBox`, `ListView`, `Table`, `PictureGrid`, `FilmStrip`, `HeaderCapsule`, `FlowBox`, `Paned`, `ActionBar`, `ImageCropper`, `Map`, `ColorEditor`, `Arrangement`, `Adaptive`; `TabView`, `Tab`, `TabButton`, `PageDeck`, `NavigationStack`, `SidebarList`; `Popover`, `PopupMenu` and `MenuItem`, `Tooltip`, `Toast`, `ToastOverlay`, `EmptyState`; the scroll bar | Made three ways: builders in `widgets.rs`, retained components in `components/`, and modules of their own (`popover.rs`, `popup_menu.rs`, `tooltip.rs`). → One way: #1200's component base. → ✅ `LayerMenu` is `PopupMenu` again for surfaces without popups: one menu, placed by its host. ✅ The `*_from` style loaders (`button_from`…) left the public API: the host's `Tokens` carries every widget's measures, and the six a surface with no kit host reads itself (or a test) are `TooltipStyle::from_tokens`, `TileStyle`, `IconGridStyle`, `NotificationStyle`, `PictureStyle`, `DropdownStyle` alike. ✅ A widget reads its measures and its type from its host, never passed in ("Every piece brings its type") |
| 3 | The floating sidebar and navigation (`nk::assemblies::SidebarLayout`); `Dialog`, `Alert`, `FontDialog`, `ColorDialog`, `ShortcutsDialog`, `About`; `FileList`, `PathBar`, `PlacesSidebar`; `TabOverview`; `WindowChooser`; `NotificationCard`; `Tile`, `SliderTile`; `IconItem`, `IconGridLayout` | ✅ The sidebar assembly can be placed inside a window (`NavigationSplitView`'s role). ✅ All of them are in `nk::assemblies` (#1296 point 5), off the root beside `Button`, under today's names: #1294 decides the names (`IconGridLayout` is proposed as `IconGridLayout`) |
| Host | The window (`AppWindow` with `run_single_page`; `nk::Window` and `run_window` from #1295); popups opened by a window | → Only a toplevel has one. Every other surface is hosted by hand: the shell's control centre (`cc.rs`, `ccedit.rs`, `ccdetail.rs`), launcher, notification centre and banners, and the lock screen. Each keeps its own `ViewState`, paint, reader tree, pointer and keys, and the catalogue's "Desktop layer" row says "hand". → One host for every surface kind |

The public API follows the levels:
- **The root of `nk::`**: level 2 widgets and the host.
- **`nk::shell::node`**: level 1.
- **A module of its own**: level 3.
- **Level 0** is not re-exported.

## The host (#1296 step 2)

### What there is today
Level 0 already has **one surface type for every role**. `nk_wayland::Surface` (named
`Toplevel` by #1295, which was wrong: it is not only a toplevel) runs:
- an app window (`run`);
- a layer surface (`run_layer`);
- a lock surface (`run_lock_surface`);
- a modal dialog (`run_dialog`);
- popups and sublayers on any of the above.

Each surface drives one `Application` through events, `paint`, `material` and `idle`.

What is missing is in the kit. Only the window has a host (`nk::Window`). On every other surface
the app writes the glue between `Application` and its views by hand. The glue that is copied is:
- a `ViewState` per view, with its region range;
- layout at the surface's size and scale;
- routing pointer and keys to the right view;
- keyboard focus moving between views;
- one reader tree with every view spliced in;
- one glass declaration merging every view's panes;
- the input region, derived from where the views take the pointer;
- painting the views over one another, including the icon and picture slots;
- the motion clock and the poll interval;
- rebuilding a view only when its own model changes.

The bar's surface carries several of these views at once: the bar row, the control centre and
its edit and detail pages, the notification centre, the banners and the launcher. Commandment 5
puts every panel on that surface.

### What the host is
`nk::shell::Host` runs **one or more views on one surface, whatever the surface's role**. A view is
a tree with its own model and rebuilds:
- the bar row;
- a panel;
- the stack of banners;
- the content of a window;
- a window's title band.

The host owns everything in the list above, once. An app gives it trees and acts on the
activations it gives back, each tagged with the view it came from.

| Role | What it adds to the host | Replaces |
|---|---|---|
| Window (`nk::Window`) | Window controls, the title band as a view, modal dialogs, maximise and move | The host half of today's `nk::Window` |
| Layer surface | Placement, level and keyboard mode; the input region taken from the views | The glue in `bar.rs`, `launcher.rs`, `dock.rs` and the panels' views |
| Lock surface | Nothing beyond the surface; popups are not available, so menus open in a sublayer (✅ `Host::lift`) | The glue in `apps/lockscreen/src/surface.rs` and `LayerMenu` (✅ now `PopupMenu::open_list`, the one menu on a layer of the surface) |
| Popup | One view, placed against its owner | The surfaces of `popup_menu.rs`, `popover.rs` and `tooltip.rs` |

**A menu, a popover or a tooltip is a widget** (level 2). It asks its host for room over the
rest. The host gives it a popup where the role has popups and a sublayer where it has none.
✅ `LayerMenu` has disappeared into `PopupMenu`: one menu, two places. ✅ So has the window's own list: a window's dropdown opens as `PopupMenu::open_list_popup`, an owner's list on a popup below the owner, its options under their owner in the reader's tree. ✅ And the window's tooltip: the host holds it (`Host::sync_tooltip`) for the view it is given, and it gives way while a list or a popover is open. Where the role has popups
it opens on one (`PopupMenu::open`); where it has none it opens an owner's list on a layer of the
surface (`PopupMenu::open_list`), placed by the host's rule (`nk::shell::beside`). The rows, keys,
pointer, reader and glass are the same in both; the app routes the layer's events to it
(`layer`, `event`) and the surface's keys while it is open (`key`), as it routes a popup's.

**The sidebar assembly.** `nk::assemblies::SidebarLayout` owns the sidebar, back and forward,
and narrow mode (`NavigationSplitView`'s role). Adjustments to window width and activation
produce the contents and navigation of the split. `Window` places those trees in its page and
title band and lifts the requested pane where the surface supports layers. Settings, the file
chooser and the gallery opt in with `Window::with_layout`. `Window::with_sidebar` constructs
the same assembly for existing callers. A `SidebarList` keeps its chosen entry in view: when
the choice changes, from a click, a key or the app, the list scrolls to it once; while the
choice stays the same, the user's own scroll is left alone (`Node::follows_choice`). An app that
changes its language while open gives the assembly's own names (`SidebarLabels`) again with
`Window::set_sidebar_labels`; the page shown and the history stay.

### API, in outline
One view (`nk::shell::HostView`, built):
```rust
let mut cards = nk::shell::HostView::new(REGIONS);      // its region ids start here
cards.set_style(tokens, types, reduced_motion);
cards.show(&tree, rect, scale, text);              // lays the tree out in its rect
cards.takes_pointer(p); cards.paint(c, icons, material)?; cards.glass(tone, shadow);
cards.semantics(root, first_id); cards.request(id, activate);
```
A surface's views together (`nk::shell::Host`, step 2b, built in part):
```rust
let mut host = nk::shell::Host::new();
let centre = host.add(nk::shell::HostView::new(60_000), nk::shell::Takes::Bounds); // takes its whole rect
let cards = host.add(nk::shell::HostView::new(90_000), nk::shell::Takes::Panes);   // only its panes; over the centre
let titles = host.add(nk::shell::HostView::new(120_000), nk::shell::Takes::Nothing); // seen and read, never pressed
host.show(centre, open);                         // hidden: lets go of pointer, press and focus
host.clip(grid, Some(viewport));                 // seen only there: takes no pointer outside
host.view_mut(cards).show(&tree, rect, scale, text);
host.event(&event, now);                         // pointer, button, wheel, keys, text: nk::shell::Routed
host.motion(p); host.leave();                    // to the view under p, or the one pressed
host.press(p, now); host.release(now);           // Some((view, activated)): which view, what it asked
host.press_with_modifiers(p, now, mods);         // the same, with Shift and the rest held (a window's)
host.pressed();                                  // the view a press is held in
host.focus(Some(cards)); host.key(k);            // the keyboard goes to one view
host.tick(text); host.pointer_rects();           // every view's frame; the panes that take the pointer
host.input_region();                             // those, in whole pixels: the surface's input region
host.set_appear(cc, Some((appear.frame(now), pivot))); // a panel appearing, or going once hidden
host.paint(c, |id, view, c| …);                  // every drawn view, bottom to top, moved as it appears
host.glass(|id, view| Some(nk::shell::ViewGlass { .. })); // their glass together, moved alike
host.request(id, activate);                      // a reader's request, to the view whose node it is
nk::shell::splice(&mut tree, under, child);             // one view's reader tree under another's node
```
A view that names pictures (`nk::Image::picture`) or application icons paints with
`view.paint_with_glyphs(c, glyphs, material)`: the surface supplies them in an `nk::Glyphs`
(`set_pictures`), as a `Window` does with its own.
✅ The input region comes from the views (`Host::input_region`): the bar sets it from its host.
✅ Paint and glass merged across views: the host paints its drawn views bottom to top and puts
their glass together in the same order, each moved by its appearing (`Host::set_appear`), so a
panel's paint and its glass move as one and a panel still going after it was hidden is drawn
though it takes nothing. Each view still says how it paints and what its glass is (the bar's
Control Center its veils, the banners their first card's tone). The bar runs on it.
✅ `host.event(&event, now)` routes a surface's events the way every surface did by hand: the pointer to the view under it (or the one a press is held in), the left button with its modifiers, the wheel, keys and typed text to the view with the keyboard; it returns `nk::shell::Routed` (taken, changed, what was activated, whether typed text moved), and what it does not take is the app's. Apps runs on it.
✅ The screen reader's link is the host's (`Host::publish`, `reader_requests`, `answer`,
`wake_on_reader`): the app builds its tree from its views' `semantics` and hands it over; the host
makes the link on the first tree, brings it back after the reader's registry is lost, numbers the
trees (`ReaderRevision::Every`, or `Shape` for a surface that publishes every frame) and gives back
only the requests about the last one; `answer` sends one to the view whose control it names. The
window, Apps, the bar, the dock and the lock screen all use it.
✅ **`nk::shell::ShellSurface`** is to a layer surface what `nk::Window` is to a window: the host and the
surface's view (laid out in its content, taking the pointer across the whole surface), its style,
the events of the surface and of its lifted pane's layer routed to the view (`event`), the
reader's requests answered and the motion advanced (`turn`, `Turned`), the reader's tree
(`publish`, under a window node with the surface's name), the lifted pane synced with its glass
(`refresh`), and the paint kept from frame to frame with what the app draws over the view
(`paint`). The app keeps its model, what an activation means, and anything of its own (Apps: the
icons, dragging, launching, the grid's arrow keys, its blur layer). Apps runs on it.
✅ **`nk::shell::run_shell_surface`** is the loop over `ShellSurface`, as `run_window` is over `Window`:
the app gives `ShellSurfaceOptions` (the reader's name, the `ShellSurfaceSpec` saying where the surface goes,
whether it stays dark) and a `ShellSurfaceModel` (its tree, laid across the whole surface; what an
activation means; `poll` for background results and for what a `DrawingArea` was sent; `resized`
for its size and scale; `key` for a key of its own before the tree has it; `lifted` for a pane that
stands over what the tree paints, on a layer of its own; `done` to close). `wake` is what other
threads wake it with. The shell's area picker (`apps/shell/src/area.rs`) uses all of them. The kit loads the look and
follows the appearance, routes the events, answers the reader, and paints. Glass is the model's,
as anywhere: a glass `Frame` in its tree. The gallery's window page opens one ("Open a layer panel").
Configure `ShellSurfaceOptions::layer` with `nk::shell::layer::ShellSurfaceSpec`. Import
`ShellSurfaceLevel`, `ShellSurfacePlacement`, `Edges` and `KeyboardMode` from `nk::shell::layer`
as in [the gallery panel](gallery/src/layer_panel.rs). Leave `output` as `None` for the
compositor to choose or use `nk::shell::layer::outputs` and `OutputWatch::bind_output` to target a display.

The dock is the shell's, built from the kit's pieces (#1296 step 3; §34 has the pieces it uses).
`nk::run_window` stays the way an app runs a window from a model. A layer surface gets the
same helper, `nk::shell::run_shell_surface`, so a panel or a widget board is written like an app.
It is for a surface that is only its view. One that also drags things out, asks for activation
tokens, holds its first frame or keeps layers of its own (Apps, the bar, the dock, the lock screen)
implements `Application` over `ShellSurface` or `Host`, which are where the shared work lives.

### The focus grab: the host holds it (owner, 2026-12-07)

A host that shows something transient holds **one focus grab** for as long as it does. Transient
means a panel, a menu, a popover, or the launcher. The grab is `hyprland-focus-grab-v1`, which
Hyalo implements (`hyalo/compositor/src/protocols/focus_grab.rs`) and the TS shell had for every
panel. The kit's side is `Surface::set_focus_grab` in nk-wayland (`focus_grab.rs`), with
`Event::FocusGrabCleared` when Hyalo ends it and `Capabilities::focus_grab` saying whether it is
there.

✅ **First user: the bar (2026-12-07).** While the Control Center or the notifications are open, the
bar holds the grab on its own surface. Its input stays its glass: the strip, the open panel
(`Host::pointer_rects` plus the CC's panel) and the banner cards. A press outside that glass ends the
grab; the bar closes the panel and the press reaches the window under it. Two cases still take the
whole surface: the CC's editor, because a tile is dropped anywhere, and a compositor without the
grab. While a panel or a banner is up, the bar's surface grows only down to the lowest glass and
its shadow's room (`Bar::reach`), not to the output: the rest of the output stays the windows'. A widget's own panel (volume, Wi-Fi, battery: #1305) does not make it grow at all: it floats on a
layer of the bar's surface (`Host::float`, `sync_float`), laid out, routed and read where it is on the
surface, its glass and its appearing on the layer. Hyalo lets a layer-shell surface's layers keep their
glass past the surface (a window's stay inside its buffer), and finds them by their input region.
The editor and the Notification Center (a column to the bottom) still take the whole output.

What each effect cost before, and what the grab gives:

| What it needs | Before, by hand | With the host's grab |
|---|---|---|
| A click outside closes the panel | The bar's layer grows to the whole output, so the click lands on the bar itself. The click is used up: the window under it never receives it | Hyalo ends the grab on a press outside the grab's surfaces and tells the host (`cleared`). The host closes what it had open, and **the click still reaches the window** |
| The keyboard, the moment it opens | The layer's keyboard mode: `OnDemand` gives no keys until a click inside (#1302), and `Exclusive` keeps them from everything else | On commit, Hyalo gives the keyboard to the first surface on the grab's list. When the grab ends, it gives the keyboard back to what had it |
| Several open things that count as one | Only possible on one surface, so every panel lives inside the bar's | The grab lists every surface that belongs to it: a panel, its menu, the capsule that opened it. Each can be a surface of its own (#1305) |

How the host uses it:
- **When.** The host opens the grab when its first transient thing opens. It adds or removes a
  surface as each one comes or goes, then commits. It destroys the grab when the last one
  closes.
- **Keyboard.** The surface that should take the keyboard is listed first.
- **Outside click.** `cleared` closes everything the grab covered, exactly as Escape would. A
  click on another of the same host's surfaces is inside the grab, so it does not close
  anything.
- **One grab per host.** A host never holds two. Hyalo keeps one active grab and lets a newer
  one replace an older one, so the bar, the dock and the launcher stop competing for it.
- **Out of the widgets.** Widgets never see the grab. A menu, a popover or a panel asks its
  host for room, and the host decides whether the grab covers it.

✅ **In the kit (2026-12-08).** `nk::shell::Host` holds it: the app marks a view open as a transient thing
(`Host::set_transient`, its own word apart from `show`: a panel hidden under an editor is still
open), `Host::sync_grab` holds the surface's grab while anything is (false without the
compositor's grab, where the app takes the press outside by its whole surface), and on
`Event::FocusGrabCleared` `Host::grab_cleared` closes them all and names them. A press on the
host's popups and layers is inside: Hyalo counts a press on a surface's popup or subsurface as on
the surface itself (`root_surface`), so a menu opened from a panel needs no surface of its own on
the list. The bar runs on it. The launcher does not take it: it covers its whole output on the
overlay layer with the keyboard exclusive, so nothing is outside it to press, and the keys are
already its own.

The bar's layer then keeps its strip's size while a panel is open. The input region shrinks to
what is actually shown. Its keyboard mode stops being the way to get keys.

### Order
Bottom-up. The shell's panels have the plainest glue, so the host starts there. The window,
which has the most behaviour to keep, moves once the host carries its menus and popups.

| Step | What | Shows in the desktop |
|---|---|---|
| 2a | `nk_wayland::Toplevel` → `Surface`. **`nk::shell::HostView`**: one view on a surface (layout in a rect, motion, input, panes that take the pointer, reader nodes and requests, glass, paint). The banners and the notification centre drop their glue onto it | Nothing changes. **Done** |
| 2b | **`nk::shell::Host`**: a surface's views together. It routes the pointer to the view whose pane is under it, moves the keyboard focus between views, splices the reader tree, merges the glass and derives the input region. The bar's surface runs on it, and the control centre with its pages, the launcher and the bar row move to `HostView` | Nothing should change; each view is checked in the harness. **In part:** `Host` is built; the bar's banners, notification centre and control centre take the pointer through it. The control centre is one view whose tree is the page that shows, the grid (clipped to the editor's viewport) or a detail page, swapped like a navigation stack. ✅ The launcher (Apps) runs on a `Host` too: its panel is a view that takes the surface's pointer through the host and answers the reader through `HostView`. ✅ The control centre's edit mode runs on a `Host` of its own: its panel and its size menu are two views, the menu lifted onto a layer over the tiles' in Hyalo, the host routing the layer's pointer to it (no pointer translated by hand). ✅ The bar row is a view too (`apps/shell/src/bar_row.rs`, `Takes::Panes`): one glass `Frame` per capsule placed by an `Overlay` at barmodel's points, each item a kit `Button` holding an `Image` (a glyph, or a picture through `HostView::paint_with_glyphs`), a `Label` or a painted `DrawingArea` (the battery, the workspace dots); the kit hit-tests, washes (Hyalo's state regions) and reads it, and an item acts on release. ✅ The bar's input region is its host's (`Host::input_region`: the row's capsules, the banners' cards, an open panel; plus the CC's panel, which is the editor's). ✅ Merged paint and glass: the bar paints its views and declares their glass through the host (`Host::paint`, `Host::glass`), each panel moved by its appearing (`Host::set_appear`). The run loop is left |
| 2c | Menus, popovers and tooltips as widgets that ask their host for room; ✅ `LayerMenu` removed (one `PopupMenu`, on a popup or a layer). **The host holds the focus grab** (above; ✅ the bar holds it for its panels; ✅ it is `nk::shell::Host`'s, `set_transient` / `sync_grab` / `grab_cleared`): the bar stops growing to the output (✅ it reaches its lowest glass, `Bar::reach`), and its panels, the launcher and its menus move to it. **In part:** a view asks for room under a point with `HostView::show_under` (its natural size, centred, kept inside a span), first used by the bar's volume panel (#1305), and the bar's Wi-Fi and battery panels are their own views too; ✅ a bar panel is a surface of its own: each floats on a layer of the bar's (`Host::float`), so the bar's surface stays its strip while one is open; a popup keeps inside a span with `PopoverPlacement::room` / `MenuPlacement::room` (the bar's menus keep the capsules' gap); ✅ one popup for all three: the tooltip stands on the `Shell` menus and popovers share (passive, its gap from the anchor), so placement, sizing, glass and the D5 ground are one code; ✅ the host holds an owner's list and popover, the window's tooltip (which gives way to any of them), and a popup the app opened itself with no owner in a view (`Host::hold`, `nk::shell::Held`: the bar's system and tray menus), or one it opened for a control of a view (`Host::hold_for`: the dock's item menus and window chooser, §34). It works on a surface with no views. The dock's icons are kit pieces (`nk::ControlArea`, §34), and its menus and chooser belong to them | A click outside a panel also reaches the window under it; a panel takes the keyboard as it opens; a bar panel can be a surface of its own |
| 2d | The lock screen on `Host`; `nk::Window` on `Host`, keeping only window controls, the title band and dialogs. **Done.** ✅ the lock screen is two views of a `Host`, the screen and its menu's list, lifted onto a layer. ✅ `nk::Window` runs on a `Host` of two views, the page and the title band: the host routes the window surface's pointer to the view under it (the band, while it is not on a layer), lifts the band onto its layer (`Host::lift`) and gives it that layer's pointer, and sends a reader's request to the view whose control it names (`Host::knows`). The window keeps its own rules over that: a press on the band where no button is moves the window, the wheel over the band scrolls the page. ✅ The sidebar's pane is lifted by the host too (`Host::lift_pane`, `sync_pane`): the layer follows where the pane is laid out, takes its glass and washes out of the view's frame, and its pointer reaches the view in the surface's coordinates. ✅ The keyboard goes through the host too: the window gives it to the page (`Host::focus`), and keys, the input method, the text field it serves and the loss of focus reach the view with it (`Host::key_event`, `ime`, `text_input`, `blur`); Escape and the history keys stay the window's rules over that. ✅ Its dropdowns' lists are `PopupMenu`'s (`open_list_popup`), no menu code of its own, and the host holds the open one (`Host::open_list`: on a popup where the surface has popups, on a layer where it has none; `close_list`, `choose`, `place_options`), as it does the lock screen's; and the open popover too (`Host::open_popover`, `close_popover`, `sync_popover`: pointing at its button, its content what the button holds now). Nothing of 2d is left in the window. Apps' search pane is lifted the same way (`sync_pane` with `shown` false while an icon is dragged). | Nothing changes |
| 2e | The sidebar, its navigation and narrow mode live in the level 3 `SidebarLayout` assembly. **Done** (#1325): the window keeps an optional `SidebarLayout` and asks it | Nothing changes |

The dock keeps its own measure rule (owner, 2026-11-12). Whether it runs on `Host` is decided
when 2b reaches it.

## The pieces a widget is made from (#1200, #1296 step 3)

Level 1 has to give widgets everything they are made from, so that a widget only puts pieces
together. Two pieces serve that purpose here, **one placement** and **input behaviours**.
Each widget declares its body as a `Node` tree (`Component::body`).

### Starting point (measured 2026-12-07)

**Five ways to place something:**

| Way | Where | What it decides |
|---|---|---|
| `Stack::align` (`Start`, `Center`, `End`, `Stretch`, `FirstLine`) | `layout.rs` `place_stack` | every child of one row or column, on the cross axis, all the same |
| `Layer::across`, `down`, `inset`, `at` | `layout.rs`, overlay | one layer over an overlay's base |
| `FrameSpec::body` (`BodyPlacement`: `Fill`, `NaturalCentered`, `FillWidth`, `Inset`) and `FrameSpec::inset` | `components/*.rs`: 21 uses in 17 widgets, applied in two copies in `layout.rs` (control, drawing) | where a widget's body sits in its own box |
| rects computed by hand | `fn visible` in `search.rs` and `password.rs` | a widget placing its own content |
| `Node::grow`, `Spacer`, `Stack::justify` | `place_stack` | the room left on the main axis |

The lock screen's off-centre message (#1199) came from two of these adding up.

**Input written again in each widget.** Of the 37 files in `components/`, 14 override `release`,
13 override `key`, 11 override `press`, 7 override `key_event` and 5 override `drag`. Most of
these overrides are the same three behaviours rewritten: press and activate, drag a value, and
step with the keys. An app outside the kit cannot reuse them, because they exist only as code
inside each widget.

### 1. One placement

Every `Node` carries one `Place`. **The layout is the only thing that reads it**, when the parent
gives the child its room (its slot):

```rust
pub struct Place {
    pub across: Option<Align>, // Stretch, Start, Center, End, FirstLine; None: the parent's default
    pub down: Option<Align>,
    pub margin: Margin,        // spacing tokens or resolved token measures, outside the node
}
```

Built with `Node::across`, `Node::down` and `Node::margin`. The one rule that turns an
alignment into a position is `layout.rs`'s `settle`. Expanding along the parent's main axis
stays `Node::grow` until the widgets move; it joins `Place` as `expand` then.

Button, Expander, MenuButton, PopoverButton, DropDown and Segmented's options put their
resolved theme margins on the body using `Node::margin_px`. The layout uses the same margin
in measurement and placement. A body with spacing references uses `Node::margin`.

**A bar's capsule** is `nk::shell::BarCapsule::new(key, items)`: a pill of glass, its items one `S1`
apart and in from its edge. `nk::MenuButton::in_bar()` is an item of it, whose menu hangs clear of the
capsule. The desktop's bar and the login screen's use it; the measures are `toolkit/tokens/bar.json`.

**A group of glass** is `nk::GlassGroup::new(content).change("what it shows")`: the panes of glass in
`content` (frames with `.glass()`, glass buttons; a pane inside another is its own) are one silhouette to
the compositor. At rest each is a piece of its own. When the group's `change` is another one, or a pane
comes or goes, the group becomes one shape, its panes travel and it parts again: a new pane comes out of
the edge of the nearest one, one that leaves goes back into it, and what is new on them fades in
(`glass_group.rs`; measures in `toolkit/tokens/glass-group.json`). Hyalo draws the join
(`set_fusion`, `set_fusion_merge`); the kit never imitates it, and without the protocol the panes only
travel. Rules: up to eight panes, all on one surface; every pane keeps its key while it stays, and what a
person presses takes its new place at once in the model. Over an app's own content the whole group goes on
one layer. A group that only moves with its page (a scroll, something unfolding above) is not a change.
With Reduce motion it lands at once.

The parent decides the slot. The child's `Place` decides where the child sits in that slot:
- A stack's slot is one band of its main axis.
- An overlay's slot is the base's box.
- A grid's slot is the child's cells.
- A control or drawing gives its body the whole box. The body stretches along each axis
  unless it chooses another alignment. With the default `Place` it keeps the exact origin
  of a fractional frame. With explicit alignment or margins the layout rounds its origin
  to the device pixel grid after alignment.

`Place` is the same rule for every kind of node.

| Original rule | Placement with `Place` |
|---|---|
| `Stack::align` | The **default** `Place` of that stack's children: a child that sets its own wins. One mechanism, as with SwiftUI's `VStack(alignment:)`. `FirstLine` keeps its name (GTK's baseline). A labelled button (`nk::Button::new`) in a column that stretches keeps its own width at the start, as SwiftUI's `Button` does: a button as wide as the page reads as a bar (#1477) |
| `Node::grow` | `expand` on the parent's main axis. `Spacer` stays: it is an empty node that expands |
| `Layer::across`, `down`, `inset` | The layer's child's `Place` (`inset` is its `margin`). `at` stays, as a fixed position (GTK's `Fixed`) |
| `BodyPlacement::Fill` | the body's default `Place` is `Stretch`, `Stretch` |
| `BodyPlacement::NaturalCentered` | `Center`, `Center` |
| `BodyPlacement::FillWidth` | `Stretch` across, `Center` down |
| `BodyPlacement::Inset` and `FrameSpec::inset` | the body's `margin` |
| `fn visible` rects | the widget's body says where things go with `Place`; the widget computes nothing |
| `nk_text::Alignment` | unchanged: how lines sit **inside** a text's own box, like `GtkLabel`'s `xalign`. Never where the text's box goes |

**A row that does not fit** narrows what it can: a wrapped text down to its longest word and a
button down to its whole label, while something beside them still has room to give. Only when
nothing has are words broken and labels cut.

**Rule, for review:** a widget never computes where its own content goes. A rect computed
inside `components/` is a defect. `FrameSpec` keeps only `least`, the widget's minimum size.

| Piece | GTK | AppKit | SwiftUI |
|---|---|---|---|
| `Place::across`, `down` | `halign`, `valign` | Auto Layout alignment constraints | `.frame(alignment:)`, stack alignment |
| `Place::expand` | `hexpand`, `vexpand` | content hugging priority | `.frame(maxWidth: .infinity)`, `Spacer` |
| `Place::margin` | `margin-*` | layout margins | `.padding` |
| the slot | `size_allocate` from the layout manager | `layout()` | the parent's proposal |

### 2. Input behaviours

A behaviour is a piece of input that a widget **attaches** and does not write. Its rules live
once, in level 1, as GTK's event controllers do:

| Behaviour | What it does | Replaces | GTK | SwiftUI |
|---|---|---|---|---|
| `Press` | arms on press, activates on release over the widget, Enter and Space activate | the default `press`, `release` and `key`, and 14 copies of them | `GtkGestureClick` | `Button`, `.onTapGesture` |
| `Select` | the pointer going down on a member of another control's selection hands that control the member, the modifiers and the clicks; the owner chooses and keeps the keys | the long list's own row hit-testing and hover | `GtkListItemWidget` under `GtkListView` | `List(selection:)` |
| `Drag` | a snapped track value, a two-axis offset from the pointer press, or the pointer's own position from the press on (`Drag::point`, the colour editor's area) | `slider.rs`, `cropper.rs`, `arrangement.rs` | `GtkGestureDrag` | `DragGesture` |
| `Step` | arrows, Page Up and Down, Home and End move a value by its range's steps | the slider's, segmented's and time field's own keys | `GtkEventControllerKey` | `.onMoveCommand` |
| `Edit` | text editing: caret, selection, the input method | raw input handling in Entry, PasswordEntry, SearchEntry and TimeField | `GtkText` | `TextField` |
| `Scroll` | the wheel and kinetic scrolling for a region | `Kind::Scroll` already is this | `GtkEventControllerScroll` | `ScrollView` |
| `Focus` | takes the keyboard focus and shows the ring | `ViewState`'s focus, unchanged | focus controller | `.focusable` |

Button, CheckButton, Switch, Expander, Segmented's options, DropDown, MenuButton,
PopoverButton and the search field's clear button attach `Press` through
`Component::press_behavior`. The view arms their keyed target on pointer-down and calls
`Component::activate` only if release hits the same target. Enter, Space and assistive
activation report through the same callback. A key `Press` leaves goes on to the widget's
`key`, as a second GTK controller would get it: DropDown, MenuButton and PopoverButton open on
Up and Down there.
Each row of a long list (`ListView`, `Table`) attaches `Select` through
`Component::select_behavior`, naming its list and its index. The view arms the row on
pointer-down, so the row paints the hover and the press, and calls the list's
`Component::pick` with the row, the pointer's modifiers and the clicks; the release has nothing
left. The list keeps its selection model (Ctrl toggles, Shift extends, a second click on the
same row opens), its keys, which reach rows not built, and its reader options. A row is
`pointer_only` and silent to a reader, as the list speaks for every row, built or not.
Raw input defaults remain during migration so the other widgets keep their existing behaviour.

Four pieces sit beside the behaviours, for a widget made of several controls. The tab strip is
the first made from them (§26). Their names are provisional until #1294.

- **`Component::activates_on_press`.** An attached `Press` activates as the pointer goes down,
  and the release has nothing left. GTK's `pressed` against `released`: a tab is chosen as it
  is pressed.
- **`Node::pointer_only`.** Tab and the arrows pass the control by, as GTK's `focusable` false;
  the pointer and readers still reach it. A tab's close button, which Delete stands in for.
  `keys_only` is the opposite.
- **`Membership::Strip`.** A choice group whose arrows stop at its ends, and whose Home and End
  (or the line's ends) choose the first and the last. One Tab stop, as every group. A radio
  group (`Named`) goes round instead.
- **`Component::holds_controls`.** A reader finds the controls inside it under its node, as
  GTK's accessible tree follows its widgets: the tab list holds its tabs, a tab its close
  button. Every other control's node sits under the nearest pane, scroll region or list.

A widget lists the behaviours it attaches and handles **what they report**: activated, value
changed, text changed. A widget with no attached behaviour receives nothing.

Slider attaches `Drag` to its track and `Step` to its current value. The kit captures the
pointer from press to release and applies the same clamped, snapped range for both behaviours.
Slider handles the reported values, including its optional live update and its final report.

`Entry::centered(style)` centers a single line and its placeholder inside the viewport.
Painting, selection, hit testing, IME and accessibility share the text origin. Overflow
uses the ordinary scrolling editor. Size the field to fit the chosen type.

EditableField (also used by SearchEntry), PasswordEntry and TimeField attach `Edit` through
`Component::edit_behavior`. The behaviour translates keys to editing commands, and each
component applies them to its own retained state. Text fields receive full IME batches.
PasswordEntry receives the committed text, consumes copy and cut locally, and keeps its
surrounding text private. TimeField receives digit commands and owns part selection and
time stepping.

The trait methods for raw input (`press`, `release`, `key`, `drag`) stay, for the rare widget
whose input is truly its own. Using them is a choice, and a review asks why.

`Kind::Control` keeps the reader's side: role, name, description, action and enabled. Its
`part` is a widget made of pieces.

### Order

1. **This page, decided by the owner.**
2. **`Place` in the layout, with nothing visible changing.** Stacks, overlays, grids, controls
   and drawings share one function (`settle`).
   **Done:** every gallery page, at two widths, two scales and both colour schemes (64,108
   placed rects), laid out identically before and after. The comparison was checked against a
   deliberately broken centring, which changed 32,176 of those rects.
3. **The proof: a new widget made only from pieces.** It is the bar's volume panel (#1305): its
   own surface on `Host`, under the host's focus grab (step 2c), its rows made of widgets, no rect computed by hand, behaviours
   attached.
4. **The widgets, one at a time**, each moved to `Place` and to attached behaviours, renamed per
   #1294, and checked in the gallery. Each one removes its `BodyPlacement`, its hand rects and
   its copied input.
   **In part:** ✅ DropDown, MenuButton, PopoverButton and the search field's clear button
   attach `Press` instead of their own `press`, `release` and `key`. ✅ The tab strip is made
   of pieces: each tab a control that attaches `Press`, chosen on the press, the tabs one
   `Strip` group, each close button a control of its own the keys pass by. The strip computes
   no rect, paints no hover and builds no reader node of its own. ✅ The tab overview's card is
   made of the same pieces: a control that attaches `Press`, chosen on the release, its close
   button the strip's own, a control the keys pass by; the card tracks no pointer over its
   close button and builds no reader node for it. ✅ A long list's rows are controls that attach
   `Select`: the list hit-tests no row and tracks no pointer; every gallery page laid out
   identically, each row's new body node in its row's box. ✅ `Badge`, `ShortcutHint`,
   `Spinner` and the menu's row place their body with `Place` alone: every gallery page and a menu of every kind of row laid out identically
   before and after. ✅ The text field, `Search`, `PasswordEntry`, the password field with
   buttons and `TimeField` too, and the round wash of a button inside a field (Search's clear,
   a password's peek and submit) is a node of its body, no longer a rect computed in the
   widget: every gallery page laid out identically, each wash where the old computation put
   it. ✅ The window chooser's tile, the long list and the tab overview's button too, every
   gallery page laid out identically. Arrangement and ImageCropper attach the two-axis
   `Drag::offset` behaviour. No widget is left on `BodyPlacement`.
5. **Retire the old placement rules.** `BodyPlacement`, `FrameSpec::body` and `FrameSpec::inset`
   are gone. Only `FrameSpec::least` remains. `Stack::align` and `Layer::across` / `down`
   supply defaults for children that leave an axis unspecified.

## Why

> **Superseded in part by #1079 (owner, 2026-11-12).** There is one kit, for apps and shell, with
> `nk-view` as its base: `nk-widgets` does not "stay as it is", and the shell gets no vocabulary of
> its own. Every interface uses only kit components (SKILL.md, commandment 13). The rest of this
> contract stands until #1079's first step amends it.

The Rust shell is about 17,000 lines across bar, dock, Apps, CC and NC, and it hardly uses the
kit: only `popup.rs` takes the action menu from `nk-widgets`. Each surface places, hit-tests and
paints with its own numbers. The NC writes a card as 112 or 152 high, its close button at
`right − 36, y + 8`, and gaps of 16 and 32 (`apps/shell/src/notification_card.rs`).

Two measured consequences:

- **Misalignment.** No rule ties one surface's numbers to another's, or to the spacing tokens.
- **Missing hover.** Hover exists only where a file registered it by hand. There are nine hover
  implementations, and they disagree: the bar paints its own 8 % ink (`bar.rs`, `HOVER`), while
  the CC and the NC declare state regions to Hyalo (`states()`).

The TS shell had neither problem, because GTK gave it boxes that align and a hover on every
button. `nk-widgets` already has measure-then-place and hover, but only for the fixed kinds of
an app window (page, group, row, switch). #1048 says why it stays as it is. The shell needs its
own small vocabulary.

**Pilot: the notification centre**, not the bar that #1048 proposed. The owner decided on
2026-11-10 that the NC goes back to **separate cards**, one per notification or group, as in TS.
It has to be rebuilt anyway, and it is the surface with the most visible faults.

## 1. Where it lives

```
toolkit/crates/nk-view     nk-view → nk-text, nk-render, nk-a11y, nk-wayland (material types)
toolkit/crates/nk-library  nk-library → nk-view and the crates it uses, nk-files, nk-platform
```

- `nk-view` depends on nothing in `apps/shell`. The shell depends on it.
- It depends on no other widget layer: the scroll bar (§8) and the slider's range (§12.1) are
  its own (#1103 8z d1), and `nk-widgets`, which once lent them, is gone (d6).
- It owns no Wayland connection. The surface hands `nk-view`'s output (placed rects, paint,
  semantics, panes with their state regions) to `nk-wayland`, as today.

## 2. The view

A surface builds a `View` from its model on each change, in plain Rust:
`fn center(model: &NcModel, tokens: &Tokens) -> View`. A `View` is a value: a tree of nodes, each
with a **stable key** that the surface takes from its model (a notification's id, a group's
key), never from its position.

**A key names one node.** The kit's own parts of a node take keys under it: a list row's title is
`<row>/title` and its second line `<row>/subtitle`. So a node next to the row never takes one of
those keys. Settings once keyed an app page's icon row `apps/app/icon`, beside the section title
`apps/app/icon/title`; Settings then closed on every app's page. A key built twice is still the
app's mistake, but `semantics` no longer passes it on. It gives the reader the first node and
logs the key once (`nk-view: two nodes have the key …`). Before, it handed `nk-a11y` one id under
two parents, which `nk-a11y` refuses, and that refusal ends the app's loop. Settings' Apps tests
check that no two nodes of a page share a key.

The node kinds are closed:

| Kind | What it is | Children |
|---|---|---|
| `Stack` | Places its children along one axis, with gap, padding and alignment | any |
| `Frame` | A frame around its child: with `.glass()` one piece of Hyalo glass, a card with its own state budget (§4), of the common kind or of the one `.glass_kind(nk::GlassKind)` names (`GLASS.md`, "The kinds"); without, a background and border the view paints (`FrameStyle`, `toolkit/tokens/frame.json`) | one |
| `Text` | One `nk-text` layout: a style token and a string | none |
| `Icon` | An interface glyph (`nd-` name) or a shared app icon (`icon_memory.rs`) | none |
| `Spacer` | Takes the space left on the main axis, shared equally between spacers | none |
| `Control` | Something that can be pressed: role, name, named action, risk (CATALOG.md) | one |

A `Control` wraps what it shows. A close button is `Control(Icon)`, and a whole card that opens
its app is `Control(Stack(...))`. Hover, press and focus belong to `Control`s only (§4).

The view is `serde`-serializable, as #1048 asks. Actions are names, never code.

## 3. Layout (piece 1)

**Two passes, as `nk-widgets` had.** First each node is measured under a width constraint, keeping
the `nk-text` layout that paint will use. Then it is placed. The same placed rectangles feed paint,
hit-testing, semantics and the material. Nothing computes a position twice.

An unchanged expanded subtree keeps its intrinsic measurements when its available width,
tokens, type scale, output scale and reveal progress are unchanged. Rebuilding still expands
components and places the current tree, including scroll offsets and clips. Text keys must
be unique for reuse, since each key owns one fitted text layout.
A label's fitted layout includes the original width constraint for centre and end alignment.
The same key also keeps the width of its reservation samples while their strings and text style
match. A failed sample measurement remains eligible for retry.

**A view may take part of its surface.** `layout_in(view, bounds, …)` lays the root out in a rect
of the surface (the NC along the bar surface's right edge); everything given back, from
hit-testing to the regions, is in surface coordinates. `layout(view, size, …)` is the whole
surface.

**Measures are tokens, never literals.** A `Stack`'s gap and padding take a `Space`, and a
corner takes `Pill` or a step of the radius scale (`RADIUS`, `xs` to `xl`, exported in
`tokens/static.json`). It is a
closed enum over the kit's spacing scale (`$space-1` … `$space-10`: 4, 8, 12, 16, 20, 24, 32,
40 px, `toolkit/tokens/scale.json`). A text takes a style token (`$fs-*`), and a pane
takes its piece of the exported glass. A ported surface's view code holds no number for a
position, size or gap. The scale is already exported: `tokens/static.json` carries every
step of `scale.json`, `space-1` to `space-10` among them, and `nk-view` reads it from there.

**Stack rules:**

- **Main axis.** Children take their measured size, in order, separated by `gap`. `Spacer`s share
  the rest. Without a spacer, `justify` places the run: `Start`, `Center` or `End`.
- **Cross axis.** `align` is `Start`, `Center`, `End`, `Stretch` or `FirstLine`. With `FirstLine`, a
  child's box is centred on the first line of the tallest text in the stack, not on its whole
  height. That is what puts an app icon level with a notification's title when the body wraps
  to three lines. It is the most common misalignment in the NC and the CC today.
- **Padding** is `Space` per side (`all`, `vertical`/`horizontal`, or four sides).

**Text that does not fit.** Interface labels never truncate: a label that does not fit is a
wording problem (the project's rule). A text whose content comes from outside, such as a
notification's body or a track title, declares `lines(n)`: it wraps to `n` lines and ends in an
ellipsis. Its full text stays in the semantics. A weight the fonts have no face for (no bold
installed) falls back to the regular weight, as the shell's own text does; a text is never
dropped for its weight. A text may `reserve(n)` lines: it is that tall however few it fills, so
cards of one kind share a height (TS reserved a notification body's two lines).
An EMPTY reserved text still takes its lines (the style's size × line height), so a message
that comes and goes moves nothing around it (#1195's lock screen). `TypeScale::display()` is the
one size above Title1: `$fs-display`/`$fw-display`, for a clock that is the whole surface.

**Fixed-width text (#1187).** `look.types.fixed_width(Type::Body, Weight::Regular)` is a step of the
scale in the font the person chose for it (Settings → Appearance; `monospace-font-name` in the
portal, the system's `monospace` when it names none): `nk::text(code).style(…)`. Only the family is
taken; the size follows the text beside it.

**Pixel snapping.** Every placed edge is rounded to the output's device-pixel grid once, at
placement. A size is the difference between two snapped edges. Sums of rounded sizes are never
used, so two cards with the same content start and end on the same pixel at scale 1.25 too.

**Caching.** A text node keeps its layout while its string, style and width constraint are
unchanged. The bar re-shapes every text on each relayout today (#1048 "Performance"). This
contract does not allow that.

## 4. Interaction state (piece 2)

**The toolkit derives it, and the surface never sets it.** Pointer motion, press, release and leave
go to `nk-view`, which hit-tests the placed `Control`s (the innermost wins) and keeps three
states per view:

- **hover**: the `Control` under the pointer, if it is enabled;
- **press**: the `Control` pressed, until release; release outside it cancels;
- **focus**: one `Control`, moved by Tab and Shift+Tab in tree order, and shown by its ring.

The surface receives only the effect: `Activated(key, action)`.

**Who draws what** (CONTRACT.md "Who draws what on glass"; commandment 12):

- **On glass, hover, press and any fill are asked of Hyalo; off glass the view paints them**, from
  the same tokens (`tokens/glass.json`, its `states`) and with the same fade. The rules, glass as
  a property of a component and glass over the window's own content are in
  [GLASS.md](GLASS.md).
- **The focus ring is content**, drawn by `nk-view`. It follows the control's shape.
- **Disabled is content.** An enabled-`false` control that has an action draws its text and
  glyphs in `--nidara-text-disabled`. One with no action is a marker (the NC's today), drawn as
  it is.
- **A row that holds a switch is not lit when marked.** The switch shows the state; the marked
  wash would read as a selection. The reader still gets it checked.

**The budget.** Hyalo lays at most **eight washes** over one shape
(`hyalo/compositor/src/render/glass_gl.rs`, `STATE_MAX`), and drops the rest. Today the whole
NC is one pane, so every card shares those eight. That is why its cards have no hover:
`B3.2.md` reserves the eight for navigation, today, hover and focus. With one glass `Frame` per card,
each card has its own eight. `nk-view` enforces the limit per pane, in this order:

1. press;
2. hover;
3. a region fading out (a state just left, declared at alpha 0 until its fade ends);
4. persistent markers that the surface asks for, such as today in the calendar or a selected item.

It never declares more than eight. If a pane would need more, the lowest are dropped and logged
once per view. A pane that needs more than eight persistent markers is a design error that the
check reports (§11).

**Revealed controls.** A `Control` may be `revealed_with(pane)`: it is drawn only while the
pointer is over that pane or focus is inside it. A notification's close button is the example.
It stays in the semantic tree and in the Tab order at all times, so a reader and the keyboard
always reach it. Its inverse is a text `hidden_with(pane)`: not drawn while that pane is under
the pointer or holds the focus, keeping its room. A notification's age gives its place to the
chevron that way, so the title line never moves.

**Leave and grabs.** Pointer leave clears hover and fades its wash. An open modal menu blocks its
owner's pointer motion and scrolling but never the pointer leaving the owner, so a choice made
where the menu reaches past the window leaves nothing hovered. When a modal menu closes, the
surface passes `Window::root_pointer_position()` sampled before the popup is destroyed (#1030),
and `nk-view` recomputes hover from it. Hiding or disabling a control clears its states.

**What a control holds.** The texts inside a control are not labels of their own; a control
may carry a `description`, which a reader says after its name (a card's age and body).

**Readers' requests.** A semantic node's id belongs to its key and role for the view's life,
starting at `first_id`: a reader keeps ids across updates, and `nk-a11y` refuses an id that comes
back as another role, so ids are never numbered by position (a month change renumbered the
calendar and the whole bar left the tree). `semantic_keys()` says which control each id of the
last `semantics(_, first_id)` is, and `request(key, activate)` acts on it: focus moves there
(scrolled into view, the ring shown) or it is activated, as a click or Enter would. A disabled or
absent control does nothing.

## 5. The pane (the part of piece 3 needed now)

A glass `Frame` is one material shape on the surface. Its radius and material piece come from the
exported glass (`tokens/glass.json`). Its bounds are its child's placed rect. The surface keeps a
root material for pieces that are not panes, as today. `nk-view` adds one shape per visible
glass `Frame`, with that pane's state regions.

Only panes inside the viewport are declared, as B3.2 already does for cards. Whether Hyalo holds
a limit on shapes per surface is open: see the questions.

## 6. Motion (piece 4)

Two motions, both timed by the kit's motion tokens (`scale.json`, exported in
`tokens/static.json`): the curves `ease` and `ease-emphasized`, and the durations `dur-base`
and `dur-slow`. A view holds no duration or curve of its own. With reduced motion, both land at
once.

**Reveal.** A node kind, `Reveal { open, child }`, for whatever opens and closes in place: a
group's cards, an expanded card's body and actions, a row that leaves. Its height is its
child's measured height times its progress, from 0 (closed) to 1 (open). The child is placed at
its full height, top-anchored, and clipped to the reveal, so it unrolls downward as
`Gtk.Revealer`'s slide down did in TS. The content's opacity follows the progress. Opening eases
with `ease-emphasized` over `dur-slow`, and closing with `ease` over `dur-base`. A change of
direction mid-way starts from where the reveal is. A reveal seen for the first time takes its
state at once, without animating.

While a reveal is not fully open, what is clipped away is neither hit nor declared. While it is
closed, its controls leave the Tab order and its subtree is hidden in the semantics. A pane
inside a reveal is declared clipped to the reveal.

**Slide.** When a rebuilt view moves a pane that was already placed (a card above it removed,
a group above it opened by the model), the pane and its contents move from where they were
drawn to their new place, with `ease` over `dur-base`. A pane that is new appears in place.
The per-frame relayout of a reveal in progress never starts a slide: the panes below it follow
the reveal directly. A view whose glass something else places turns slides off
(`set_slides(false)`): its panes land where each rebuild puts them.

Placement stays a pure function of the view, its size, its scale and the motion state at one
instant. `ViewState::tick(now)` advances the motion state, and reports whether anything still
moves so the surface asks for another frame.

**The glass goes with its content.** A pane is declared at its whole size, with what of it may
show as a clip (`add_shape_clipped`): a card a reveal cuts is cut straight where the reveal
ends, not drawn as a shorter card with rounded corners. A swipe fades its glass and its content
together. A reveal does not (`nk_view::transition`, as TS's `ScaleRevealer`): its glass forms over the
whole reveal and its content comes over the second half, so text never floats on glass not yet
formed; closing, the other way round. A panel that is not a view's reveal (the Control Center and
the Notification Center, drawn on the bar's surface) appears with an `nk::Transition` in a style
(`nk::TransitionStyle::POP`: TS's `OVERLAY_POP`, 0.97 → 1 in 220 ms eased out, 150 ms eased in out,
cubic). Its `nk::TransitionState` says how formed the glass is, how shown the content (over the second
half of the TIME, so the glass forms alone for the first half) and its scale; the panel applies it
to what it paints (`Canvas::push_zoom` about the point it hangs from, `push_opacity`) and to the
glass it declares (`TransitionState::material`: panes scaled and formed, washes with the content), so
both move as one. Its clock starts at the first frame it is drawn, not when it was asked to open:
a surface that must grow first would otherwise spend the motion before the panel is ever on screen.

## 7. Swipe to dismiss (piece 8)

A `Control` may be `swipe(action)`: a notification's card, which TS let you swipe away in
either direction, banner and NC alike.

- **Recognised.** A press on a swipeable control becomes a swipe once the pointer, still
  pressed, has travelled more than 8 px across and more across than down. Until then it is a
  press; a drag mostly downward stays one, which leaves the vertical for scrolling. A press on
  a control inside the card (its close, its chevron) never swipes: the innermost control takes
  the press, as in TS, where those buttons claimed it first.
- **Following.** Once recognised, the press is cancelled, so the release opens nothing, and
  the card follows the pointer across: the nearest pane holding the control, with all it holds,
  or the control alone when it lies in no pane. It follows one to one for 140 px, then shows
  15 % of further travel. Its content and glass fade with the distance, to 1 − distance/320,
  never below 0.15. Clips from outside the card stop cutting it across, so it can leave its
  list.
- **Released.** At 90 px or more from where the press began, it is flung off the surface in
  that direction, fading out; short of it, it settles back. Both use `ease-emphasized` over
  `dur-base`. When the fling ends, `tick` reports `Activated { key, action }` with the swipe's
  action, and the card stays hidden until the surface drops it from its model. The panes below
  then slide up (§6), which is what TS's collapsing row did.
- **Reduced motion.** Following is direct manipulation and stays. A fling lands at once, and the
  release itself reports it; a settle snaps back.
- **Lost.** If the pointer leaves the surface, the swipe settles back. If the control leaves
  the view, its swipe is dropped.
- **Cascade.** `cascade(keys, stagger, action, now)` flings the cards of several swipeable
  controls as if each were swiped away, top to bottom, `stagger` apart (TS's clear-all: 45 ms).
  Controls that do not show, or were already flung, are left out. Only the last one gone reports, with `action`, so the
  surface dismisses everything once; with reduced motion, or nothing shown, the call itself
  returns it.

The distances are the kit's, transcribed from TS (`ui/shell/common/ScaleRevealer.ts`), and live
in `nk-view` once, not in a surface. A swipe has no keyboard form: the card's close button is
the way to dismiss it from the keyboard, and it stays in the Tab order (§4).

## 8. Scroll (piece 5)

A node kind, `Scroll { child }`: a region that shows its child through a viewport, scrolled
vertically. It is what GTK's `ScrolledWindow` is.

- **Its height.** As tall as its content where there is room. In a column that runs short, the
  scroll regions give up height first, each in proportion to its content, through any pane or
  control between them and the column; the rest of the column keeps its place. The NC's list
  under the calendar is that case.
- **A page that fills it.** `Scroll::fill()` gives the child at least the region's height, as
  `GtkScrolledWindow` gives its child the viewport: a column inside then centres a short page
  with `justify` and still scrolls a long one (the installer's forms). Without it the child
  keeps its own height, at the top.
- **Its offset** is kept by key across rebuilds, clamped to the content and on the device grid.
  The child is placed at its full height, moved up by the offset and clipped to the region, as
  a reveal clips (§6): what is cut away is neither hit nor declared, and a card the viewport
  cuts is declared whole, cut straight.
- **Wheel and touchpad.** `ViewState::scroll(by)` moves the innermost region under the pointer:
  by pixels as a touchpad gives them, or by wheel detents, each the viewport's height to the
  power 2/3, GTK's step, which the TS list scrolled by. `nk-wayland`'s scroll events carry both
  (`ScrollAmount`: the pixels, and the detents when a wheel gave them, from the seat's
  `axis_value120`), and `ScrollBy::from` takes the detents when there are any. Hyalo gives a
  wheel notch as 15 px and one detent, so a notch moves a 400 px list by 54 px, not 15. A region at its end does not pass the
  scroll to an outer one, and a detent does not animate, as in GTK. The new offset is laid out
  at the next `tick`, which `animating()` asks for.
- **Keys.** Page Up and Page Down move by 0.9 of the viewport, and Ctrl+Home and Ctrl+End go to
  the start and the end (GTK's bindings and page size). They act on the region that holds the
  focus, else the one under the pointer, else the first. Tab onto a control out of view scrolls
  it in, by as little as shows it, as GTK's viewport did.
- **What is read stays put.** On a rebuild, a scrolled region keeps its first pane in view
  where it was drawn: a notification that arrives at the top while the reader is further down,
  or a row whose height changed above, does not move what is being read, and nothing slides
  (§6). At the top, new content pushes the list down, as it always did.
- **Only what shows is built.** `ViewState::window(key)` gives a region's offset and its
  viewport's height. The surface builds the rows that overlap it and puts a
  `nk::Placeholder::new(key, height)` for each other row, at the height `ViewState::rect` gave
  for it when it was built. Nothing unbuilt is shaped. This is what B3.2's index does today
  for up to 2,000 records.
- **The bar** is the kit's one scroll bar, `ScrollBar` (`nk-view/src/scrollbar.rs`), with its
  look exported in `toolkit/tokens/scrollbar.json` (`Tokens::scrollbar`). It is a pill painted in a lane of
  12 px at the trailing edge, shown by a scroll or by motion over the region, and faded out
  1,100 ms later over 250 ms, unless the pointer is on the lane or drags it. On the lane it
  widens from 4 to 8 px and shows a faint track. A press on the track jumps there, then drags,
  the thumb following the pointer one to one. While shown, the lane takes the pointer from
  what lies under it; hidden, it takes nothing. Its ends keep clear of the curve of the
  region's pane, where the region meets the pane's edge. It is content, not glass: it is
  painted with the view, as in TS.
- **Semantics.** A region is a scroll pane holding its panes.

What TS had and this does not, yet:

- **Kinetic scrolling and the bounce at the ends** of a touchpad scroll. `nk-wayland` reports
  neither the end of a touchpad scroll nor where it came from, and no Rust surface has either
  today.

## 9. Overlay (piece 6)

A node kind, `Overlay { base, layers }`: layers placed over a base, as TS's `Gtk.Overlay`.
The NC's cards use it for the close that floats over the card's top-left corner and for a
banner's action column at its right edge.

- **Size.** The base alone gives the overlay its size; the layers never add to it, as
  `Gtk.Overlay` measured only its child.
- **Place.** Each layer is aligned on each axis within the base (`Start`, `Center`, `End`, or
  `Stretch` to fill the axis), and kept an inset from the base's edges, in spacing tokens. A
  layer is measured within the base's width. It is not clipped to the base.
- **Order.** Layers come after the base, the last on top: over the base for the pointer (a
  close over the app's icon takes the press), after it in the Tab order and the semantics, and
  painted over it.
- **With the rest.** A layer is part of whatever holds its overlay: it is in the same pane,
  reveals and scroll region, and a swipe or a slide moves it with its card.

A view written as `nk::Overlay::new(key, base).layer(across, down, inset, child)`. The `Stack(Z)`
this file used to keep room for is this node: a stack lays its children out along an axis,
and an overlay does not.

**A layer at a point.** `.layer_at(x, y, child)` places a layer at its natural size with its
top-left corner `(x, y)` from the base's, for what the surface puts beside something else
whose place it already knows: the CC's remove badge at a tile's corner, a size menu under
the tile that opened it, kept inside the viewport (§12.7). The point is the surface's, as a
grid's cells are; size, order and everything else are as for any layer.

**A layer in a frame, off the pixel grid.** `.layer_in([x, y, width, height], child)` places a
layer exactly there, at that size, and leaves it and everything it holds off the device-pixel
grid that every other node is snapped to. It is for what moves continuously: the dock's icons
glide by fractions of a pixel as magnification and slides move them, and on the grid they would
step a pixel at a time (GTK's snapshot translation does the same). Anything that rests belongs
on the grid (`layer`, `layer_at`). A picture in such a layer is cut only by what holds it, never
by its own rectangle, so its antialiased edges survive a fractional position.

### Arrangement

`nk::Arrangement` projects named rectangles into a diagram. The caller owns
their bounds in a common logical coordinate system. An
`ArrangementProjection` fits them with an inset and can be held while a drag
is in progress so the scale stays fixed. Each rectangle is a named selection
radio choice with the set size and position exposed to the reader. Tab enters
the group at the selected rectangle and the arrows change the choice. Hover
and press use the same tokens as segments. Movable rectangles capture the
pointer after a press and report `Value::Displacement` in input coordinates
through release. The caller applies any domain constraints or snapping.
The gallery's Arrangement page shows the component.

## 10. Not in this contract

The tooltip (piece 9) and the calendar (piece 10). The NC keeps today's calendar. The tile grid
(piece 7) is §12, with the three things the Control Center needs besides it.

## 11. Acceptance for the NC pilot

The pilot replaced the old NC's drawing in `nc.rs` with a view over the same model
(`notifications.rs`). It ran behind a flag first; since 2026-11-10 it is the only NC, and `nc.rs`
keeps the month shown and the bulk dismissal.

| Check | Passes when | Can fail because |
|---|---|---|
| Hover everywhere | Each `Control` in a view of 2,000 records, when hovered, shows its wash in Hyalo's read-back of the pane | A control without a `StateRegion`; the control: drop one region and require the check to catch it |
| No literals | The NC's view code holds no number for a position, size or gap | `scripts/ci` check over the view module, with a control line that adds a literal |
| Alignment | At scale 1 and 1.25, icon centre and first-line centre agree to 1 device pixel on every card | `FirstLine` replaced by `Center` in the control run |
| Semantics | The AT-SPI walk of `check-nc-headless.sh` passes as it does today | — |
| Budget | No pane ever declares more than eight regions | The control asks a pane for nine |
| Cost | Frame time and memory with 2,000 records are not worse than today's NC | — |

Hyalo's read-back of washes covers toplevels (`hyalo/compositor/src/ipc/mod.rs`, #889). If it does
not cover layer surfaces, the check needs that addition first.

## The NC's behaviour (owner, 2026-11-10: as in TS)

The owner answered the open questions with "as it was in TS". This is what the TS notification
centre did (`ui/shell/surfaces/control-center/NotificationCenter.tsx`), and what the pilot keeps:

1. **The close button is revealed on hover.** It floats over the card's top-left corner, the same
   on banners and NC cards, and is a `Control` `revealed_with` its card's pane (§4), in a layer
   of an overlay over the card's content (§9). On a collapsed
   group it clears the whole group.
2. **The card itself has no wash.** Hovering a card reveals its controls (the close and, on an
   expandable card, the chevron, which takes the timestamp's place on the same line) but lights
   nothing: the TS card declared no hover colour. So a `Control` may declare `wash: None`. Its
   hover state still exists and drives `revealed_with`, and it spends no region of the budget.
   Its own close and chevron do show their washes.
3. **Clicking a card opens its app.** It focuses the app's window if one is open and invokes the
   `default` action, or launches the app when it has no window and the notification has no
   `default` action. A notification without an app opens the first URL in its text. The click
   fires on release, so a swipe can cancel it. On a collapsed group the click expands the group
   instead.
4. **Groups are stacked cards.** A collapsed group shows its newest card with one ghost layer
   peeking 14 px below it (two layers, 10 px further, from three notifications), and a count
   badge on the title line. Expanded, it shows a header pane (the app's name, then collapse and
   clear-all buttons revealed on hover) with its cards below. A tap on the header collapses it.
5. **An expandable card** (with actions, a body over 70 characters, or a large image) grows from
   two body lines to four, with its action buttons, through its hover chevron.

What this adds to the contract and its pieces:

- `wash: None` on a `Control` (point 2). It is the one addition to §4.
- The ghost layers are part of the group's pane: one shape whose outline includes the peeking
  strips, not two more panes. How Hyalo draws that outline is measured with the shape limit.
- Expanding (points 4 and 5) needs the revealer, piece 4 (§6). Swipe to dismiss needs gestures,
  piece 8 (§7). The pilot ships with both, because the TS centre had them.

## The shape limit (measured 2026-11-10)

**Hyalo has no limit on glass shapes per surface.** A surface's shapes are a list
(`hyalo/compositor/src/protocols/material.rs`), and each is drawn in its own call over its own
rectangle (`render/glass_gl.rs`, `draw_plan`). The only fixed arrays in the shader are the eight
washes and the eight members of a fusion group. Shapes whose blur reaches each other share one
capture and one blur (`render/glass.rs`), so cards eight pixels apart cost one capture, as one
panel does.

Measured with `toolkit/crates/nk-wayland/examples/glass-count-probe.rs`: one layer surface with
N cards of 232 × 60, moved one pixel every frame so that the glass is redrawn every frame, in the
private nested Hyalo of `toolkit/harness/check-headless.sh` on this machine's GPU, at
1272 × 688. The figures are the averages from `nidara-hyalo msg stats`:

| Glass | Captures per frame | GPU per frame | Glass textures |
|---|---|---|---|
| 1 card | 1 | 0.32 ms | 0.4 MB |
| 10 cards | 1 | 0.80 ms | 2.2 MB |
| one pane over the same area as 10 cards | 1 | 0.53 ms | 2.2 MB |
| 50 cards | 1 | 3.8 ms | 9.2 MB |
| one pane over the same area as 50 cards | 1 | 0.98 ms | 9.2 MB |

So each card adds about 0.06 ms of GPU time per redrawn frame over one panel of the same area.
Textures and captures stay the same. The NC builds only the cards in its viewport, about ten,
which costs about 0.3 ms per frame more than today's single pane, and only on frames where the
glass is redrawn. That is within budget. The pilot's "Cost" check (§11) measures it again on the
real NC.

That all N cards are drawn comes from the code (one call per shape, no cap) and from the GPU
time growing with N. It is not seen in a screenshot. The private Hyalo refuses screenshots,
because the run has no consent for computer control.

## 12. The Control Center (owner, 2026-11-11)

The CC is about 7,700 lines (`apps/shell/src/cc*.rs`) that place, hit-test, focus, wash and
paint by hand, as the NC did. It moves onto `nk-view` in three steps, each merged before the
next: **the detail pages** (`ccdetail.rs`: Wi-Fi, Bluetooth, VPN, Ethernet, sound, brightness,
battery, clipboard, media, screenshot, recording, network passwords), then **the grid and its
tiles**, then **edit mode**. Behaviour does not change in any of them: `CC.md` stays the
description of what the CC does, and each step is checked against it. Four kinds of node are
missing, and this section adds them.

### 12.1 Slider

`nk::Slider::new(key, name, action, SliderRange::new(min, max, step, value))`: a control holding a value. The range is
a `ValueRange` (`nk-view/src/range.rs`: min, max, step, how the value is said, "4500 K"), so
its stepping, clamping and keys are written once:

- **Pointer.** A press on the track puts the value under the pointer and captures the pointer;
  a drag keeps doing so, past the ends too; the release ends it. The press never starts a swipe.
- **Keys.** Left/Down a step back, Right/Up a step on, Page Up/Down `pageSteps` (10), Home/End
  the ends, as Settings has them.
- **Disabled.** The track, the fill and the thumb at `range.slider.disabledOpacity`, as the
  switch's and the check's, faded as one: the track never shows through the thumb.
- **Readers.** An AT-SPI slider with its value, minimum, maximum and step and the value's text;
  `SetValue` is a change like any other.
- **What the surface gets.** `Activated { key, action }` carrying the new value, on every change
  of a drag (the surface coalesces, as `ccdetail` does by `coalescing_key`), and once more on
  release. While the pointer holds it, a rebuild with an older value from the model does not move
  the thumb: the held value wins until release (`held` today).
  In Window, use `SliderRange::live()` to receive intermediate drag values.
  The release still reports the final value.
- **Look.** Two, from tokens, never numbers in the surface: the **row slider** of a list
  (`components.json` `range.slider`: track 6, thumb 9, fill at 0.9, its value said beside it), and
  the **tile slider** of the CC (§12.4), which fills its tile as today. Focus is §4's. It shows
  no hover and no press of its own: its thumb is opaque and it answers by moving, from the press
  (§13.4, rule 3). On glass the thumb is the silhouette Hyalo is told of.

### 12.2 Text field

`nk::Entry`, `nk::PasswordEntry` and `nk::SearchEntry` edit their own text: caret, selection,
clipboard and the input method are the kit's, and the app hears the new text. There is no field
an app edits by itself and the kit only shows.

- **Arriving selects it all**, or the part `Entry::selecting(range)` says: a file's name without
  its extension is `0..nk::files::stem(name)`.
- **A secret never enters the view.** The view is `Debug` and serializable, so `PasswordEntry`
  keeps its text apart. Its reader node is a `Password` with no text.
- **Width.** Every framed field, a search and a password included, prefers 7.5 field heights
  (240 px) and gives way to 5 where a row is short, so the fields of a form end up alike with
  no measure from the app. In a stretching column it takes the column. `.width(px)` is for a
  value of a known length (a number, a code) or a column of controls of one width.
- **Its hint and its glyphs.** The placeholder and the buttons inside a field (clear, show,
  submit, − and +) are in the dim ink, and in the disabled ink with their field.
- **Focus.** A press or Tab focuses a field; a press never activates it. Enter activates the
  field's action (submit); Tab and Shift+Tab move on; Escape is the surface's.
- **Look.** The caret is drawn while the field holds the focus, in the primary ink, 1 px wide and
  a line tall; the selection in the accent at 30 %, as the `search` component has it.
- **Blinking.** The cursor of every field blinks as GTK's, on every surface, and no app turns
  it on: shown for two thirds of 1.2 s, hidden for the rest, steady again 10 s after the last
  key, press or focus. `Window` and `ShellSurface` wake for it. A surface with a loop of its
  own wakes at `Host::caret_deadline` and calls `Host::tick`.
- **Pointer.** In every field a press puts the cursor under the pointer, Shift extends the
  selection and a drag carries it. Twice takes the word and three times the line. A password
  is taken whole by the second press, since where its words end is not said. It draws every
  character and scrolls, as `Entry` does.

### 12.3 Painted slot

`nk::DrawingArea::new(key, size)`: room the surface draws in itself, for what is neither text nor glyph:
an app's or a notice's picture (the NC does this today by key, `nc_view.rs` `artwork`). A cover
is `nk::Picture::corner`, a gauge `nk::LevelRing`, a battery `nk::BatteryIcon`. `nk-view` places it,
clips it and gives its opacity (§6, §7); the surface paints it after the view, at that opacity
(`nk-render` `push_opacity`). A slot is not a control and has no hover; a control can hold one.

**An app paints one itself (#1273).** `nk::DrawingArea::painted(key, name, (width, height), paint)` is
room an app draws in (`Gtk.DrawingArea`, SwiftUI's `Canvas`, AppKit's `draw(_:)`): a chart, a
waveform, a canvas, a game. The painter is part of the view the app builds, so it works the same
in an `Window`, in `nk::run_window` and on a shell surface, with no identifier to supply.

- **What the painter is given.** `paint(canvas, frame)` draws with `nk-render` in surface
  coordinates, from `DrawingAreaFrame::origin`, at `DrawingAreaFrame::size` as laid out (a slot that
  `.grow()`s, or sits in a column, is wider than asked). `scale` is there for lines that must
  fall on whole device pixels; `ink` is the window's `nk::shell::InkStyle` (its text inks, accent and
  surface), so what the app draws follows the mode and the accent. The canvas is already cut to
  `clip`, what of the slot shows, and faded to `opacity`: never multiply it in again.
- **Boxes** are `[x, y, width, height]`, as `frame.rect()` gives the slot: an app names no crate but
  `nk` to draw.
- **Optional pointer input.** Attach `.on_input(callback)` to a painted area for local
  `DrawingInput` hover, leave, press, captured drag, release and wheel events in logical
  pixels. Queue changes for `WindowModel::update_window`. Hover can repeat on layout.
  Set `.cursors(hover, captured)` with `nk::CursorShape` for direct manipulation.
  Window pages request the text cursor for editable fields. The Wayland surface
  uses the pointer-enter serial and leaves popups and layers to their own cursor.
  Supply keyboard and reader equivalents with ordinary controls. The installer map in
  `apps/installer/src/atlas.rs` combines this with `Canvas::polygon` (even-odd rings).
- **Repaint.** The painter runs whenever the window paints and must draw the same for the same
  data. The window keeps what it drew (`nk-render` `RetainedFrame`) and compares it: a view
  rebuilt with the same data repaints nothing, and new data repaints only the slot's rectangle
  (`RetainedFrame::repainted` says what was drawn again). The window's own layers (the lifted
  sidebar, the band, its blur) and every view the host lifts keep their frames the same way
  (`RetainedFrame::repaint_at`, `Surface::repaint_layer`): a layer whose pixels did not change
  keeps its buffer: no raster, copy, attach or damage (its position, material or size may
  still be committed). One that did change lends its pixels to the layer (`Kept` shares an
  `Arc`, never a copy) and the layer's buffer takes only what changed and what it missed
  while the other one was in use (E1).
  The window's own frame reaches the compositor the same way (`nk_wayland::Painted::kept`):
  its pixels are not copied to be handed over nor compared with the last frame, and each of
  the surface's buffers is brought up to date by copying only what of it is stale. The root
  and every layer write their pools through one function (`write_pool` in nk-wayland).
- **Readers.** A named slot is an `Image` with that name and `.description(text)` after it: a
  chart says what it shows in words. An empty name is decoration, and a slot a control holds
  is said as that control.

For a single press, put the slot inside a button. For local pointer gestures use
`.on_input`. Keep keyboard actions on the surrounding controls.

### 12.4 Tile grid (piece 7)

`nk::Grid::new(key, columns, unit, gap, tiles)`: cells of `unit` with `gap` between them, each tile a
child at `(column, row)` spanning `(width, height)` cells. Today: 4 columns of 76, gaps of 20, at
most 8 rows; sizes 1×1, 2×1, 1×2, 2×2 and 4×1 (`cclayout.rs`).

- **Where tiles go is not decided here.** `cclayout.rs`'s pure rules (default packing, personal
  cells, moves, swaps, gravity, refusals) stay the surface's; the grid places what it is given.
- **Shapes.** A tile is a pane whose corner follows its size, as `CC.md` says: a 1×1 a circle,
  2×1 and 1×2 a capsule, a 2×2 corner 38, the 4×1 the dock's corner (24), never a capsule.
- **Edit mode.** A tile being dragged follows the pointer from its press offset; the others move
  to the preview the surface computes. The motion stays Hyalo's: tiles are its synchronized
  layers with the viewport's clip (`CC.md`, "Persistence and motion"), and no client timer
  drives them. Tab, Ctrl+arrows, Menu/Shift+F10, Delete and the named reader actions (Move,
  Resize, Remove) are the grid's keys, mapped to the surface's actions.
- **Rows past the viewport** scroll (§8): edit shows all eight rows.

Built (step 3): `Kind::Grid`; `Corner::Fixed` for the 2×2's 38 and the 4×1's 24; on a
control, `on` (filled with `--nidara-on`, its content in the accent), `surface` (a **well**:
at rest in `--nidara-surface`, its hover and press composited over it) and `keys_only` (no
pointer, still a Tab stop and a reader node); `Slider::fill`, the tile slider, whose value
runs up its height and whose content turns dark below the fill's top. Until edit mode moves
too, the editor places and scrolls the tiles, so the CC's view turns slides off
(`ViewState::set_slides(false)`, §6): its content stays with glass it does not move.

### 12.5 Acceptance, per step

As the NC's (§11): the CC alone, in Rust, never compared with TS on screen; the lines before and
after; every behaviour in `CC.md` kept, each with a check that fails without it; the headless CC
runs (`check-cc-headless.sh`, and `check-cc-edit-headless.sh` for edit mode) passing; and a look
in the owner's session with their OK.

### 12.6 Switch

`nk::Switch::drawn(key, on)`: the on/off switch a row ends with where TS had a `Gtk.Switch`
(Ethernet, Wi-Fi, Bluetooth power, Night Light and its schedule, recording audio). A row that
picks one of several things keeps its check mark (§12.3); a switch is for a setting that is
on or off.

- **The switch is the control, not its row** (owner, 2026-11-12, #1079). A list row ends with
  it (`nk::ListRow::trailing`, §13.6): `nk::Switch::new(key, name, action, on)` is a control
  (`Role::Toggle`, `marked(on)`, pill corner) that holds the drawn track
  (`nk::Switch::drawn(key/track, on)`). Only the switch takes hover, press and the click; the
  row's text does nothing, and takes `Ink::Disabled` itself when the switch is disabled, since
  the row is not a control. Tab stops on the switch, and a reader hears one toggle button named
  by the row (`name`) with its checked state, as GTK says a switch. A row that activates as a
  whole is an app's choice (a row property), never the default.
- **Focus** follows the track via the shared external outline (§13.4).
- **On, it answers in the accent**: lighter under the pointer, darker while held, as a default
  button does (`button.primary`). Its fill covers the hover drawn under it, so without this it
  would show none. The checkbox and the radio do the same (§13.5).
- **Measures and colours are the native switch's** (`components.json` `switch`,
  `toolkit/tokens/switch.json`): 44×24, a pill track in `trackColor` turning `checkedColor`,
  its 1 px border in `borderColor` turning `checkedBorderColor`, a thumb in `thumbColor` kept
  `thumbMargin` inside the track. While its row is disabled it is drawn at `disabledOpacity`.
  Nothing is a default: a field missing from the export is an error.
- **It moves.** A switch whose `on` changes between two views slides its thumb and blends its
  track over the motion tokens' `base` with `ease`, the same both ways, from wherever it is
  (§6); seen for the first time, or with reduced motion, it is at its state at once.
  Like a reveal, it moves only while the surface calls `tick` as long as `animating()`: a
  surface that never ticks leaves it at the start of its slide until something else lays it
  out (the CC's detail pages did, at first).

Not carried, as in the native switch: the kit's inset shadow, the checked glow and the thumb's
drop shadow (`nk-render` draws no shadows yet).

### 12.7 Edit mode (step 4)

Edit mode is one view, built by `ccedit.rs` from its model, laid out in the panel: a scroll
region (§8) holding the grid and the list of widgets to add, the error, and Edit/Done. The
grid's rules (`cclayout.rs`), the hold and its preview, the write barrier and the reader's
named actions stay the editor's; what it placed, hit-tested, focused, washed and painted by
hand is the view's.

- **Tiles** are controls on the grid's cells, keyed `e:t:<id>`, with no wash of their own:
  in Hyalo each tile is its own layer surface, which moves it and draws its focus, so a wash
  on the panel under it would never show. Without layers the grid view (§12.4) draws them,
  as before. A tile held by the pointer follows it from its press offset; the others are
  laid on the preview's cells.
- **Free cells** are panes on the grid at **opacity 0.16**: `nk::Frame::new(...).glass().opacity(o)`
  forms a pane's glass and content at `o`, multiplied with a reveal's or a swipe's.
- **The remove badge** (`e:x:<id>`, `nk::Button::small_icon` on glass) is a layer at a point
  (§9) over the tile's top-right corner, on removable tiles only. In Hyalo the tile's own layer
  draws it, and the panel's keeps the pointer and the focus.
- **Widgets to add** are glass buttons under the grid (`e:a:<id>`), disabled with the refusal as their
  description when the grid has no room.
- **The size menu** is a view of its own, at a point under its tile kept inside the viewport:
  the kit's menu drawn in place (`PopupMenu::drawn`), a radio item per size the tile supports
  (`e:z:<size>`), disabled when it does not fit, with the refusal under the sizes, and Remove
  for a removable tile. It is as tall as its rows. In Hyalo it is drawn on its own
  layer surface over the tiles' layers; without layers, on the panel. While it is open it and
  Edit/Done are the only controls.
- **Focus** is the view's: one key at a time across both views, Tab in the readers' order
  (Edit/Done, the tiles, the rows to add, the menu's rows), a focused row scrolled into the
  viewport. Ctrl+arrows, Menu or Shift+F10, Delete, Enter and Escape stay the editor's keys,
  acting on the focused tile.
- **Scroll** is the view's. A wheel step during a drag retargets the held tile's cell from
  where the grid is laid out after the step, without a pointer move or a write.
- **Washes** are the view's hover, press and focus (§4). The preview cell of a held tile
  keeps its accent wash at 20 %, declared by the editor.

## 13. One kit (owner, 2026-11-12, #1079)

`nk-view` is the kit's one way to build an interface, for apps as well as the shell. Every
interface uses only kit components (SKILL.md, commandment 13); a component the kit lacks is added
here first, then used. `nk-widgets` served Settings until each of its components had moved
here, and was deleted in #1103 8z (d6). Nothing in §1–§12 changes for the surfaces already built on
this contract.

For a session prompt without a parent use `Dialog::run_parentless` or
`Alert::run_parentless`. The host supplies the modal reader role, response
handling and the same retained input, IME and clipboard routing as an
application page. The dialog model can defer a response (see “Modal dialog and alert”).

### 13.1 What a component is

- **A function in `nk-view` that returns a `Node`**, built from the node kinds of §2. It takes
  its content and state as arguments and its measures from `Tokens`. It holds no number for a
  position, size or gap: what it needs that the scale does not have is a token of its own,
  exported with the others (`components.json`), never a literal in the function.
- **It declares its role, name, state and named action** (CATALOG.md), so readers and agents
  get it from the same value.
- **It can offer a reader more than its press**: `.reader_action(name, label)`, a
  named action (the CC's edit tiles: move, resize, remove). `name` is fixed and
  arrives as `Activated::action` from `Host::answer`; `label` is what is said. A disabled
  control offers none.
- **Its keyboard is the view's** (§4): what it adds (a checkbox's Space, a radio group's arrows)
  goes into `ViewState`, not into the app.
- **It has one copy.** A component is built here once, with its behaviour (focus, IME, keys,
  readers, agent risk). The second copies `nk-widgets` held went with that crate (#1103 8z d6).

### 13.2 A window

`nk::Window` is the kit's ordinary window, for an app **or** a system dialog with no app
(the polkit prompt, a session alert): its name says what it is, not who uses it (#1294).
The Wayland surface under it is `nk_wayland::Surface`, which apps do not use.

Use `nk::run_window` (#1265) with `WindowOptions` and an initializer
for a `WindowModel`. The app builds its content from the current
`WindowStyle`, handles activations, and can poll for ready background results.
The Kit supplies the window loop, fonts, glyphs, appearance refresh and recovery.
For a window with a sidebar, attach the layout once in `configure_window`
(`SidebarLayout::new(SidebarLabels::system())`), return an `nk::SidebarList` from `sidebar` and
the page's name from `title`. `SidebarLayout::page_width` is the least the page needs beside the
sidebar: in a narrower window the sidebar opens over the page. `SidebarLayout::split` gives page
and sidebar a room each instead of one layer (§13.2). `Window::with_full_page` gives the
page the window's height, for one that grows to it. `decorate` still supplies the history state.

`shortcuts` returns the window's keys, each an `nk::WindowShortcut::new("<Control>s", Do::Save)`;
the action arrives at `activate` as the button's does. The focused control answers first.
`ActivationRequest::focus(key)` moves the keyboard on the page built after the action, to what
the user goes on with: the text of the note just made.
After the first configure, `update_window` receives the host, logical size and
reduced-motion preference before commit. Return true to rebuild. Shorten
`poll_interval_ms` while motion or pending work needs it, then return
`u32::MAX` to leave scheduling to the host. An explicit copy action can use
`ActivationRequest::try_copy` and report failure to the user.

The compositor's close button and an Escape left unhandled by the controls
both call `WindowModel::close_requested`. A window with a shortcut of its own on Escape
(`WindowModel::shortcuts`) gets that action and is not asked to close. The default accepts immediately.
An editor can keep the `nk::CloseRequest` in its model, show a confirmation in
its content, then call `request.cancel()` to continue editing or `request.accept()`
when its draft is safe. Dropping it cancels. Repeated requests coalesce until
the decision arrives. The Kit continues to dispatch input, poll and paint.
If a worker saves the draft, the model can check its result in `poll` and
answer there. Answering on the worker itself does not wake the window.
The next event or idle poll delivers that decision.

To confirm an action, return an `Alert` from `WindowModel::alert` with the control that asked
(or an empty key when none did, as on closing: the focus returns to where it was),
and take its answer in `answered`: the loop opens it as a modal window over this one
(`toolkit/DIALOGS.md`). Never build a confirmation as a page. The installer's erase question
is the example (`apps/installer/src/summary.rs`).

`WindowOptions::new` starts a resizable window, as in
`toolkit/gallery/src/one_page.rs`. `fit_content` gives a close-only window
that recomputes its logical size from its content, tokens and output scale,
within the compositor's bounds. The Kit routes both startup activation and
activation requests from pointer, keyboard and assistive actions. See
`apps/settings/src/bin/about.rs` for content fitting, a background result
and a launch action using `ActivationRequest`.

**Dialogs (#1187).** The dialog that is open over the window is an `nk::WindowDialog` returned from
`WindowModel::dialog`, from the state that keeps it open. The ready-made ones become one with
`.over(control, answer)`: `About`, `ShortcutsDialog`, `FontDialog` and `ColorDialog`, in
`nk::assemblies`. `answer` is given the model and what was chosen (None on Cancel), and must clear
that state: a dialog still returned opens again. `ColorDialog::over_live` also hears each colour on
the way. Their words are the desktop's, in the session's language (`…Labels::system`), unless
`.labels(…)` gives others. An app's own is `nk::WindowDialog::new(control, title)` with `.content`,
`.changed`, `.buttons` and `.answered`: the model keeps what is being edited, so its content, its
answers and the page under it are all described from the model, and it closes when `dialog` stops
returning it. `poll` goes on being called while one is open. The gallery's "Dialog and alert" and
shortcuts pages have the code of each. The `.show`/`.choose` forms are for a program with a window loop of its own
(Settings).

**Files (#1187).** Which file to open, or where to save one, is an `nk::FileQuestion` returned from
`WindowModel::file_question`, as an alert is, and its `nk::FileAnswer` comes in `file_answered`:

```rust,ignore
FileQuestion::open("Open").types("Images", ["image/png", "*.svg"])
FileQuestion::save("Save", "Notes.txt")
```

The desktop draws it, over this window and in a process of its own
(`org.freedesktop.portal.FileChooser`), so it also works for a sandboxed app; the window goes on
working meanwhile. A type is a MIME type or a pattern, and only helps to choose. The desktop asks
before a file is replaced. Never build a file chooser as a page of the app.

`nk::files::data_dir("my-app")` is where the app keeps its own data, made if it is not there yet.
`nk::files::save` writes a whole file in one step where it can, so a full disk leaves the old one
as it was, and `nk::files::Version` says whether something else has written to it since.

**A document.** An app that edits files keeps an `nk::assemblies::Document` beside its contents
(anything with `DocumentContent`; a `String` has it, for plain text) and hands it the window's
questions and answers: `toolkit/gallery/src/document.rs`, or `nidara-new-app --shape document`. It
gives the title, asks before changes are lost (on closing, on New and on Open), does not write over
a file another app changed without asking, and keeps the changes when a save fails. Saving and
reading are done at once, on the window's thread: for files of text or settings, not for video. It
does not keep a draft for after a crash, and it is one document to a window (#1187).

For sibling transient panels on one host, `TransientGroup` holds the active
member. Switching members retires the previous panel before its controls can
receive input again. A deferred open can use a `TransientRequest` so a late reply
cannot interrupt a newer interaction. Window uses the group for its menus
and handles the popup's input and focus restoration. The bar uses it to give
its inline panels and popup menus the same exclusive interaction.

At the Wayland boundary the host implements `nk_wayland::Application` and uses one view, as a
shell surface does. **The window is the kit's, `nk_view::Window`**. With the lower-level API, the
app keeps its model and gives the window a `WindowContent` (its sidebar, its content, its title, whether
back and forward lead anywhere) each time the model changes; the window lays it out in the frame,
holds the layers, the sidebar's slide, the band, the pointer on every layer, Escape and Alt+Left
and Right, the reader and the paint, and gives back the activations that are not its own (its
own: the sidebar's toggle; a choice in a sidebar open over the page also closes it). The app
calls `commit` with its Page builder at the end of each turn, after acting on them.
The host settles retained rebuild requests internally. `toolkit/gallery` is the
reference. What it does:

- **`Tokens::load(exports, appearance)`** reads the kit's tokens in the user's appearance from
  the exported settings data. The shell passes its always-dark skin; an app passes the portal's.
- **Each change rebuilds the view** from the app's model; `ViewState::layout` places it in the
  window's size. Paint, hit-testing, focus, the material (glass and state regions) and the
  semantic tree all come from that one layout.
- **Input goes to the view**: pointer motion, buttons, scroll, and keys through
  `KeyInput::from_key`. A key with Alt held
  is none of them: it is the window's shortcut. An activated control comes back as its named action.
- **Readers** get `ViewState::semantics` through `nk_a11y::bridge::Bridge`.
- **Window controls are Hyalo's** (`nidara-window-controls-v1`, commandment 12). Without the
  protocol, the compositor's own title bar (`xdg-decoration`, server-side); never buttons of the kit's.
- **The window's frame is the kit's** (`nk_view::WindowChromeStyle`), the format Settings defined, so
  every app has the same window: the glass sidebar floating at the header's inset, the content
  in the scroll region `frame/content`, reaching the window's edges and starting below the
  header band, the band over it in a layer of its own with Hyalo's graded blur and the
  window's background faded on it — also Hyalo's, asked with `set_layer_fade`, so it is the
  background Hyalo paints at the same level (#1148 point 11), the page's title in the band, and Hyalo's window controls
  placed by `controls_at` on the side the user chose. Its measures are the exported `header`
  component's (`toolkit/tokens/header.json`); an app passes its sidebar, its content and its
  title. A press on the band where nothing else is moves the window; two toggle maximised.
- **A header of the app's own controls** (`WindowModel::header`, or `WindowContent::header`):
  the node it returns takes the band's room after the back and forward buttons, in place of the
  title, which stays the window's name for the taskbar and readers. One row, never a second one
  under it: capsules of glass as tall as the arrows (`nk::HeaderCapsule` for buttons, `PathBar::glass`
  for a path, a `SearchEntry` in the glass field), what does different work in different
  capsules. The band is a view like the page: its menus, tooltips and fields work, Tab goes on
  from the page's end to it and back, and a field pressed there takes the keyboard.
- **The page is one layer, the sidebar over it.** The page's scroll region is the size of the
  window and keeps the open sidebar's room clear inside it (`Scroll::starts_in`), so an app lays
  its page out as if it began there. What draws past that edge (a row of pictures scrolled
  across, a shadow, a ring) goes on under the sidebar's glass instead of being cut; a scroll
  region inside the page that begins right there does the same. Never put a control there: it
  would lie under the sidebar.
- **`SidebarLayout::split`** is the other form: the two side by side, each in its own room. The
  page is cut where the sidebar's room ends and nothing passes under it. Take it for panes that
  are read apart. One window has one form; the buttons, the narrow mode and the slide are the same.
- **A page to the window's edges** (`Window::with_page_to_edges`): the page starts at the
  window's top edge too, under the header, and keeps clear of it by
  itself (`ListView::clear`, `FileList::clear` with `look.frame.page_top()`: the first row
  starts below the header and scrolls under it). The header's graded blur and fade come in with
  the scroll (`WindowChromeStyle::edge`): at rest there is nothing under the header and nothing
  is blurred. Glass over the page's content, a capsule at its foot, needs a layer of its own:
  `HeaderCapsule::over_content`. Without it the glass would show what is behind the window, never the page.
- **A sidebar's search is glass over its list** (`SidebarList::search(field, &look)`): the list
  scrolls under it and its lines fade out as they leave by the top (`Scroll::soft_top`).
- For a wizard with its own Back and Continue actions, use
  `Window::with_layout(SidebarLayout::new(labels).without_history_buttons())`.
  This keeps the sidebar toggle and keyboard shortcuts and omits the two header arrows.
- **A full-width page in a split window.** Before `Window::show`, call
  `set_navigation_visible(false)` to omit the sidebar, its toggle and the history
  buttons and shortcuts. The setting persists across rebuilds. Pass true before
  showing the regular page to restore navigation. The sidebar retains its choice
  of open or closed and adapts to width changes even while hidden. An open sidebar
  slides in on return unless motion is reduced. The window keeps the same layers.
- **The sidebar is a layer of its own, over the page** (`Host::lift_pane`), as Settings'
  sidebar is, with the same glass (`PanelMaterial::at`, by its short side). A pane's glass is
  drawn under its whole surface, so a sidebar laid out as a pane of the window showed what is
  behind the window, never the page under it, and looked opaque (owner, 2026-11-13). Lifted,
  it is still part of the one view: hit-testing, focus, Tab, the reader and its actions are
  the view's, unchanged. The window paints the rest (`paint`); `Host::sync_pane` places the
  layer where the pane is laid out, moves its pane and state regions out of the window's
  frame into the layer's coordinates (`lift_out`), and paints it on a `Canvas::at` its origin,
  only when a pixel changed; `Host::layer_event` passes the layer's pointer on in window
  coordinates. A closed sidebar leaves an empty layer that takes nothing. It is created after the band's layers, so it stacks over them.
  Without layers (D5) nothing is lifted and the window paints it.
- **The frame moves itself; nk-view does not ease it.** The sidebar slides by laying the frame
  out again at each step (`Sidebar::shown`), and a resize lays it out at the new size. Both
  views (the window's and the band's) lay out with `set_slides(false)` while that happens, as
  the CC does: an ease of nk-view's own over each step would make the sidebar's glass and the
  content's glass buttons trail behind the page's edge and start again every frame. A change of
  the model still slides what it moved. The slide is rounded once (`WindowChromeStyle::room`), so the
  glass keeps its width and its gap to the page at every step, and a view that is its whole
  surface (`ViewState::layout`) declares no glass past the surface's edge: the sidebar leaving
  the window is cut at it. A panel's view (`layout_in`) is not cut at its bounds, so a card
  swiped off the NC leaves with its glass.
  The band carries Settings' buttons on their own glass, in a layer over the blur (which
  takes no pointer): the sidebar's toggle, then back and forward, from the sidebar's edge
  (`WindowChromeStyle::slid`; after the window controls when they are on the left and the sidebar
  is closed) — the toggle is the band's, never over the sidebar (owner, 2026-11-12), also
  when the sidebar opens over the page in a narrow window, where it takes no room from the
  page but the band still starts past it (`SidebarLayout::BACK`, `FORWARD`, `SIDEBAR` are
  their actions). `Sidebar` slides it with the kit's motion and, below `WINDOW_LAYOUT`'s
  sidebar plus content, closes it and opens it over the page instead, where Escape or a
  choice closes it again.
- **A window without a sidebar** (the default; `Window::with_sidebar` adds one, #1294):
  nowhere to go back to, so the band holds the page's title alone (`Band::navigation` false), from the inset
  or past the window controls on the left. The sidebar never opens at any width, a page's
  sidebar is not drawn, and Alt+Left and Right are not taken. Everything else is the same
  window: the content under the band's blur, the controls, the reader. The display selector
  (Super+P) is one; the gallery opens one from its window page.
- **Glass is for what lies over content** (owner, 2026-11-12): a sidebar, a menu, a popover, a
  tooltip, a button. A section of a page is a **group** (`nk::Group`), Settings' card on the
  window's background (`--nidara-surface`, corner `Group::CORNER`, the radius scale's `md`,
  which `common.groupRadius` exports for the TS kit), with its caption above it.
  A row of a group has no glass, and the view paints its states (§4, "Off glass"). A group
  whose whole child is one control (a card you choose, `Button::with_child`) gives that
  control its own corner, so the hover, the press and the focus ring follow the card's edge,
  never a button's pill. Marked (a radio of several cards, as the installer's disks), the view
  paints it chosen: a border of the accent inside the card's edge over a fill of the accent
  (`choices.card`). An app never paints that state itself.
- **Two kinds of button, by where they lie.** Over content (a window's band, a toolbar over a
  page) a button is glass: a control in a pane, whose hover and press Hyalo draws. The default
  button's accent is Hyalo's too: levels of the glass (`Glass::levels`, `button.json`
  `primary.glassLift` and `glassWhite`), never a fill the view paints over it. In a page's
  content it is `nk::Button` (`Part::Button`), Settings' row button from `components.json`
  `button` (`toolkit/tokens/button.json`): the surface fill, a 1 px border, the `sm` corner, the
  label in 14 × 5 of padding and at least 32 tall, hover and pressed in the surface's own tones
  (each replaces the rest one), faded to `disabledOpacity` while disabled, and the accent ring
  when focused. The view paints all of it and declares nothing to Hyalo.

### 13.3 The gallery

`toolkit/gallery` (`nk-gallery`) is the kit's own application, like GTK's
`gtk4-widget-factory`: it shows every component, and it is built only from kit components.

- **A page per component**, showing each of its states (normal, hover, pressed, focus,
  disabled, on, checked, mixed) side by side. A page names the component's CATALOG.md entry and
  its GTK4 and AppKit equivalents.
- **The pages are in layers** (`LAYERS` in `gallery/src/pages.rs`), and a component is on one
  page, in its layer: the materials (glass, text, icons, focus), the toolkit's controls,
  writing, content and structure, the library, the shell's own pieces, and whole applications.
  `each_piece_is_in_its_layer` holds every type `nk-library` exports, and `nk::assemblies`, to
  the library's and the shell's pages.
- **Glass is shown over a picture**, since it is seen by what is behind it.
- **A status page** lists the whole catalogue (`toolkit/gallery/catalogue.json`): which
  components the kit has, which it lacks, and which surfaces use each one.
- **It follows the user's appearance** (light, dark, reduced transparency, accent) and runs at
  any scale.
- **It is the reference for tests.** `toolkit/gallery/check-headless.sh` opens every page in a
  private Hyalo and keeps its pixels and its AT-SPI walk as evidence.

### 13.4 Behaviour (owner, 2026-11-12)

The kit is a toolkit: it gives mechanisms with properties and defaults, and an app or the theme
decides the rest. Each component has three layers, kept apart:

- **Mechanism**: fixed in the kit, no app changes it. It is what makes a component work.
- **Property**: an app sets it per use; the kit gives a default.
- **Look**: tokens (`components.json`), changed by the theme or the user, never by code.

**The mechanism every component shares:**

1. **The control responds, not the row that holds it.** Only a control's own shape takes hover,
   press and focus; its row takes none. A row responds as a whole only where it IS the control:
   it navigates (`›`), it is a choice in a list, it is a menu item or a sidebar entry. A
   checkbox's and a radio's text belong to them, so a click on the text marks it.
2. **Hover only on what can be pressed**: Hyalo's wash on glass, the view's off glass (§4).
3. **Press shows while held; release inside activates; leaving first cancels.** The sidebar,
   tabs and a segmented choice change on press; a slider moves from the press.
4. **Tab and Shift+Tab reach every control**, in reading order. A group (radios, segments,
   tabs, a list, a menu) is one stop, moved within by the arrows. The ring shows only after
   keyboard use or an explicit reader focus request. A dialog's initial focus and
   later automatic focus changes preserve the current visibility of the indicator.
   So a click never shows the ring, wherever it sends the focus (a search's clear button
   gives it back to the field); a key never hides it; and every stop of Tab shows
   something: the ring, or the fill of a menu's row. Only a reader's request goes through
   `ViewState::request`; a component asks with `HostRequest::Focus`, which keeps the
   indicator as it is.

   **These rules are tried, not eyed.** `nk::audit::focus` clicks, tabs to and presses Enter
   on every control of a page; `nk::audit::pointer` tries rules 2, 3, 5 and 8: hover shows,
   press shows and differs from it (by a change a person sees, on the part that shows it: a
   checkbox's mark), release acts, leaving first does not, the control goes
   back to rest, a disabled one answers nothing, and a click 12 px off the middle finds a
   control. Both report what breaks. The gallery, the installer and Settings run them in
   their tests (`every_control_of_every_*`); a new page is covered by being in one of them. `NK_SETTINGS_SCHEMA` (a saved `nidara-ipc describeConfig`)
   makes the Settings test try every page of the manifest.

   **One focus ring (#1103 step 5b).** The view paints it after all component content
   in the current normal/lifted pass. Components return `FocusOutline` geometry only
   (bounds, four continuous corner radii and an optional clip), never a focus colour
   or width, and never paint their own focus. `components.focus` is the single
   token record: solid accent, width 2 logical px, a clear gap of 2 logical px on glass
   and off it. The outer outline grows by gap + width, its radii by the same distance;
   no layout, hit target, Tab order or reader bounds change. Ancestor clips still apply.
   A constraint assignment allows the outline its gap and stroke beyond the child
   box while content and input stay clipped to the box. Scroll and reveal edges
   still clip the outline.
   Keyboard/reader reveal includes the external outline as well as the original control
   box, so scrolling into view does not cut off the ring. It changes only the required
   scroll offset, not the content's layout or the scroll range.
   Composite switch/check/radio controls lend their mark's outline; joined segments
   keep only their own outside corners. A long list lends its selected row (or the
   viewport when empty), clipped to the list viewport; offscreen rows get no invented
   outline. Focus geometry must be available before a scroll reveal, even when a mark
   is currently clipped offscreen; only the painter tests visibility. Search lends the
   whole chrome to its inner editor. Fields keep their
   normal border on focus: only this ring is a focus signal. Menu rows retain their
   accent selection and opt out. Disabled, hidden and pointer-only focus have no ring.
   The outline must not cross glyphs or the caret. The renderer clips the inward stroke to its
   own bounds: CPU stroke tails must not escape them.

5. **Disabled**: no hover, press or Tab stop; faded to the component's `disabledOpacity`, its
   text in the disabled ink; readers still find it, as unavailable.
6. **The accent marks only what is on or chosen**: a switch on, a box checked, a radio chosen,
   a dialog's default button, the selected sidebar entry and list row, the ring; and the row
   under the pointer in a menu (the exception already in force).
7. **Cursor**: the arrow everywhere; the I-beam over editable text; resize arrows over dividers;
   the hand only over a link.
8. **Target**: at least 24 × 24 px takes a click, whatever is drawn (WCAG 2.2, 2.5.8). The
   view gives it (`ViewState::hit`): around a smaller control, what is no control, or the
   control it lies in, gives way; a component never pads itself for it.
9. **Keys**: Space activates the focused control; Enter the default button; Escape closes what
   lies on top (a menu, a popover, a dialog, a sidebar over the page) and gives focus back to
   what opened it.
10. **Readers**: every control has a role, a name and a state. In a row with a control, the row's
    text names the control (the "Wi-Fi" switch is called "Wi-Fi") although the row does not
    respond.
11. **Motion** uses the `dur-*` tokens, at once with reduced motion; what the frame moves itself
    has no ease of its own (§13.2).

**The product's defaults (owner's choices):**

| | Default | Layer |
|---|---|---|
| The selected sidebar entry | accent fill | property of the sidebar |
| A dialog's default button (Enter) | accent fill, white text | property of the dialog |
| Where a dropdown opens its menu | below the button | property of the dropdown |
| Scroll bars | a user setting: automatic / while scrolling / always; while scrolling by default | setting (Appearance) |
| A click in a scroll bar's track | one page; Shift+click goes to that point | mechanism |
| Selectable labels | no; an app marks the ones with useful data (an address, a version) | property of the label |
| File open and save | our own dialogs, served by our portal backend, the same for every app | to build |
| Global menu bar | none: menus live in each window; only if it could reach every app without exception | product |
| Buttons have hover | yes | mechanism |
| A dialog opens | centred on its parent | mechanism |

**Each component.** Mechanism, then properties (default first), then the tokens it reads.

| Component | Mechanism | Properties | Tokens |
|---|---|---|---|
| Button | its shape; release activates | in content (`nk::Button`) or made of glass (`.glass()`); destructive; default | `button` |
| Toggle button | each click flips; on = white glass, accent ink | — | glass `states` |
| Checkbox | the box and its text; Space | checked / unchecked / mixed | `choices` |
| Radio | the circle and its text; the group is one Tab stop, arrows choose | chosen | `choices` |
| Switch | only the switch: click flips, the thumb drags; Space | — | `switch` |
| Slider | track and thumb: a press on the track moves the thumb there and drags; ←→ step, PgUp/PgDn 10 steps, Home/End | step, range | `range` |
| Number field | the field and its − / + (held: repeats); ↑↓ step | step, range | `control` |
| Dropdown | the whole button; a glass menu; type to jump; Escape keeps the value | opens below (default) | `dropdown` |
| Editable combo | the field, and the arrow that opens the list | — | `dropdown` |
| Date | each day is a button; arrows move the day, PgUp/PgDn the month | today marked | — |
| Colour swatch | the swatch; opens the colour popover; chosen = 2 px ring | — | — |
| List row | does not respond; its controls do | activatable: no (default) / navigates (`›`) / a choice (✓) / activates its control (as GNOME's switch row) | `rows` |
| Settings group | does not respond; an opaque card with a footer | — | `Group::CORNER` (`md`) |
| Sidebar navigator | each entry, whole row, on press; ↑↓ Home End | selected: accent (default) | `list` |
| Tabs, segmented choice | each segment, on press; ←→ | — | `choices` |
| Disclosure | the whole header row; › turns 90°; → opens, ← closes | open | — |
| Back and forward | each half of one glass capsule, shaped as the bar's items (pad + glyph + pad wide, the capsule less its edges high), a rule between them; Alt+← / Alt+→ | enabled by history | `header` |
| Title bar | its buttons; the rest moves the window; two presses maximise | — | `header` |
| Text field | the whole field; caret, word and line selection; focus = the shared external ring | placeholder | `search` |
| Password field | as a text field, plus a reveal button; Caps Lock warning; readers never read it | placeholder |  `search` |
| Search field | as a text field; the ✕ clears; Escape clears, then leaves; Ctrl+F focuses | — | `search` |
| Link | its text; underline on hover; Enter | — | — |
| Label | does not respond | selectable: no (default) | — |
| Large list, table, tree, tile grid | each row or tile, on press; Shift extends, Ctrl toggles; Enter or two presses open; arrows; type to jump | selection: one / many / none | `list` |
| Popover | opens from its button; Escape, a press outside or its button close it; focus goes in and back (§28) | — | glass |
| Menu | each item; press-drag-release chooses; submenus open on hover after a delay; ↑↓ → ← Enter Escape, type to jump | — | glass |
| Tooltip | never responds; after 0.5 s still over a control (`tooltip.json`), at once while another is up or just after; gone on leave, press, key or scroll (§27) | text | glass |
| Scroll bar | over the content; widens on its lane; a press on the track moves a page | the user's setting | `scrollbar` |
| Split view | the divider, 8 px of target; arrows move it when focused | position | — |
| Dialog, alert | modal on its parent, centred; Escape cancels; Enter the default; destructive is red and never the default | default button | glass |
| Progress, spinner, level bar, badge | do not respond; readers get the value | indeterminate | — |

### 13.5 Checkbox and radio

`nk::CheckButton::new(key, label, action, on)` and `nk::CheckButton::radio(key, label, action,
chosen)`: a `Gtk.CheckButton`, alone or grouped, with its text beside it.

- **The text is part of it** (§13.4, rule 1). The control (`Role::Check` or `Role::Radio`,
  `marked(on)`) holds the drawn mark and the label, and a click on either marks it. It is no
  wider than the two: the room left in the row does nothing. Hover, press and the focus ring
  show on the mark only, and disabled the label takes `Ink::Disabled` with it. A long label
  wraps beside the mark, which stays on its first line. Never put a label of your own beside
  one.
- **`.mark_only()` leaves the box alone**, for one whose text stands elsewhere (a table's
  column, a tile). Only the box answers, and the label is what a reader calls it.
  `nk::CheckButton::drawn(key, on)` and `radio_drawn` are the mark with no control, inside a
  row or a card that is itself the control.
- **Off glass, the view paints every state** (§13.2): no wash and nothing for Hyalo. The box
  is the surface with its border, lifted under the pointer (`hover`, `hoverBorder`) and darker
  while pressed; checked, it fills with the accent, which answers the pointer as the switch's
  does (§12.6), and carries a tick in its foreground; a
  chosen radio keeps a band of the window's background inside its border, leaving the accent
  as its dot. Disabled, all of it is drawn at `disabledOpacity`. Its focus uses the shared
  external outline (§13.4), outside the border, as the switch's does.
- **A radio group is the radios next to each other** in the controls' order. Tab stops on it
  once, at its chosen radio (else its first); the arrows move the choice to the next or
  previous one, round the group, and report that radio's action, as a click on it would. The
  app keeps the choice and rebuilds.
- **It moves.** A change of `on` blends the fill and fades the tick or the dot in over the
  motion tokens' `base`, the same both ways, as the switch slides (§6).
- **Measures and colours** are `components.json` `check` (`toolkit/tokens/check.json`, from the
  kit's `check`/`radio` styles): 18 square, a 1.5 border, the checkbox at the `xs` corner.
  Nothing is a default: a field missing from the export is an error.

Not carried yet: the mixed (indeterminate) checkbox; no surface asks for it.

### 13.6 List row

`nk::ListRow::new(key, title)`, with `.subtitle(..)`, `.trailing(..)`, `.action(..)`
and `.enabled(..)`:
The kit's general row in a list or a group of rows, in any app and for anything
(`Adw.ActionRow`, a row of a SwiftUI `List`): its title, an optional second line under it in
`Ink::Dim`, and what it starts and ends with. It was `SettingRow` until #1156: a name says what
a piece is, not who used it first.

- **Its size is the kit's.** At least `ROW_HEIGHT.single` tall (`row_floor()`, from
  `static.json`), taller when its text is, with `space-3` round its content and its text
  centred; the second line under the title. Both lines wrap to the row's width and never widen
  it (`Adw.ActionRow`'s default: no line limit).
- **Not activatable by default** (owner, 2026-11-12). The row is then no control: what it ends
  with responds on its own (a switch, a button, a mark), and a reader finds only that control.
  `disabled` puts its text in `Ink::Disabled`; the app disables the control itself.
- **Activatable is the app's choice** (`action`, as GNOME's `activatable`). The row is then one
  control named by its title and described by its second line, at the `sm` corner; off glass,
  the view paints its hover and press (§13.2). What it ends with is drawn only (a chevron,
  `nk::Switch::drawn`, a mark): a control inside a control would be two things to press, and the
  builder refuses it in debug builds. A row that flips a setting it shows takes
  `Role::Toggle` and `marked(on)`, so a reader hears a toggle.
- **A row that starts with a glyph takes it from `.icon(name)`**: one size for every row and list
  option. `.leading(..)` is for what is not a glyph: an application's icon, a person's picture.
- **A row that opens something ends in `.chevron()`**, a page or a dialog: the kit's arrow, dim,
  after whatever else the row ends with, and in the disabled ink with its row. `nk::Expander`'s
  is the same arrow, turned while open. An app never places one itself.
- **The kit draws the line between rows** (#1156), as the old layer did: between two
  `nk::ListRow`s next to each other in one stack (a group's rows, an `nk::ListBox`), a hairline
  of `list.separator` (its physical pixels, its `--nidara-border`) midway between them, from where
  the row's text starts to its padding on the other side. None before or after something that is
  not a row, none after the last one, and none next to a row that is hovered, pressed or selected:
  its highlight is the boundary there. An app never draws its own.
- **A rule** (`Node::rule`) is the same line between two things in a row or a column, along its
  longer side and hidden next to one that is lit: back and forward have one (owner, #1156).
- **Form pages.** Use `nk::Column::centered_width(host.look().frame.content)`
  on a stretched column in a vertical stack, including the content of a
  window. The limit includes padding. Narrow windows use all available
  space. Omit it for full-width views. Use `nk::Section::new(key, title, group)`
  for a heading above a group of plain rows, and `.footer(text)` for a note
  under it. Both are plain text: the section writes them in its own type, and
  `.footer_ink` is for a note that warns. Heading and note share the row inset, and the note wraps. A
  leading icon still moves its own row's text. A section's parts stand
  `Space::S2` apart; stack sections `nk::Section::SPACING` (`Space::S6`) apart,
  so each heading and note reads with its own group.
- **The same row in every list.** `nk::Group` and `nk::ListBox` hold it as it is; an
  `nk::ListView`'s source may build it too, and the list then adds only the highlight's inset
  round it, so its text lines up with the same row in a group. A long list draws no separators
  (`Gtk.ListView`'s default, and every file list): its rows are many and its selection is the
  boundary.

A field after a row's words keeps its preferred width while they can go on to another line, down
to a third of the row, so the fields of a form stay in one column.

### 13.7 Slider row

A list row (§13.6) that ends in `nk::SliderEnd::new(key, name, action, range)`
(with `.icons(..)` and `.enabled(..)`): Settings' slider row (`NidaraSliderRow`).

- **The slider at the kit's width** (`range.slider.width`), its value after it at `valueGap`,
  and, when it has them, a glyph either side of it (`icons`: the lesser end's, the greater
  end's, as Brightness has) at `iconSize`, `iconGap` away, its ink at `iconOpacity`
  (`nk::Image::alpha`). All of it from the exported `range.slider`, read into `SliderStyle`.
- **`.full_width()`** gives the slider all the room its line leaves: a line of its own in a
  panel (the Control Center's volume), with no title beside it. Glyphs, gaps and value are the
  same.
- **The value is in Body**, the row's own step, everywhere.
- **The value never moves the slider.** Its text is laid out as wide as the widest of the
  range's ends (`nk::Label::room`), so 5 % and 100 % take the same room.
- **The row does not respond**; the slider does (§13.6). A reader finds one slider named by the
  row's title, and the value as text. `disabled` disables the slider and puts the value and the
  glyphs in `Ink::Disabled`; the row's own `disabled` does its title.
- **The app keeps the value**: `action` is reported on each change, read with
  `ViewState::value`, and the next view carries it in `slider.value`.

### 13.8 Sidebar entry

A window's sidebar is `nk::SidebarList::new(key)`, with `.entries(..)` for a section without a
heading and `.section(heading, ..)` for a titled one. The list scrolls on its
own, so the wheel over it never scrolls the page. Its padding, the space between entries and
between sections, and the headings' ink are the kit's. Each app passes only the entries.
`.search(SearchEntry)` puts a search field over them (Settings' search), in line with the
entries and outside the scroll, so it stays while they move; what it finds is the app's to show.

`nk::SidebarEntry::new(key, title, glyph, action).selected(..)`:
a page a window's sidebar offers (`Gtk.StackSidebar`'s row), its glyph in the one size every
sidebar's has (the header's, `WindowChromeStyle::icon`) and its title, in the kit's padding at the `sm` corner.

- **The selected entry is the accent** (owner, 2026-11-12, D1, as macOS's source list): its
  wash is `--nidara-accent`, declared to Hyalo on glass and painted by the view off it, and
  what it holds is drawn in `--nidara-accent-fg`. The pointer does not change it; the other
  entries show the neutral hover. The control's `accent` flag does this; a list's choice
  elsewhere keeps the neutral selection wash.
- **A reader hears a toggle**, checked when it is the page shown; choosing one reports
  `action`, and the app shows that page.
- **`.button(name, glyph, action)`** puts a button at its end, for what is done to the entry and
  not in it (a disk's eject). It stands beside the entry, a stop of its own, and reports its
  `action` with the entry's value.

`nk::assemblies::PlacesSidebar::eject(words, action)` gives that button to each
`nk::files::Place` marked `removable`. A place whose location is `Location::Unmounted(id)` can be
pressed like any other: the app mounts it by that name and goes there.

### 13.9 Dropdown

`nk::DropDown::new(key, name, action, options, chosen)`: one choice of several (`Gtk.DropDown`, `NSPopUpButton`), shown closed as the chosen
option with an arrow; a list row ends with it (§13.6).

- **The trigger is off glass** (§13.2, `Part::Dropdown`): the view fills it with
  `dropdown.trigger`'s tone to its edges, as tall as the button beside it, lighter under the pointer and darker while
  pressed; its focus ring is the shared external outline (§13.4). Its label is the chosen option after the
  `labelMargin`, the arrow (`nd-pan-down`) at the end inside the padding. The selected label sets its preferred
  width. Use `.reserve_widest()` to keep that width stable across choices. Beside an
  expanding sibling such as the title in a list row, the trigger takes at most half
  the available line after padding and gaps, subject to its minimum and explicit sizes.
  Its single line ellipsizes before the arrow. The list and the semantic tree retain
  every full option. Disabled, its fill
  is at `disabledOpacity` and what it holds in `Ink::Disabled`.
- **What opened something shows as held until it closes**: a drop-down, a menu button and a
  popover's button take their pressed tone while their list or popover is open, wherever the
  pointer goes (GTK's `:checked` menu button; a menu bar's heading does it in the accent).
  `Component::open` says it, once for all of them.
- **Its list is the window's** (`Window`). Activated (a click, Enter, Space, Up or Down, or a
  reader), the trigger does not report: the window opens its list in a popup
  (`open_menu_popup`) below it, at least as wide as the trigger and measured against the widest row.
  Its height is capped at the window height. A longer list scrolls. A second activation
  closes it. The list grabs with the serial of the
  press or key that opened it; a reader opens it with no grab, and the keys then still go to the
  list while it is open.
- **The list's rows** (`nk::MenuItem`, `Part::MenuRow`, `Role::Option`) are on Settings'
  panel glass by the popup's short side, with `dropdown.menu`'s border drawn round it and,
  without the compositor's glass (D5), `background` under it. The row under the pointer or the
  keyboard is filled with the accent and drawn in its foreground (the one place the accent marks
  a row under the pointer, as menus do: design-system.md, "Context menus"), darker by
  `pressedBlack` while pressed; the chosen one carries the tick. Opened from the keyboard or by a
  reader, the chosen row is lit at once; opened by the pointer, nothing is until it moves.
- **Keys in the list:** Up and Down move along it round its ends, Home and End go to its ends,
  Enter or Space chooses, Escape closes, Tab closes it and moves on. A press outside it closes
  it and does nothing more. Closing puts the focus back on the trigger, its ring shown only when
  the list was worked from the keyboard.
- **The app hears only the choice**: the dropdown's `action` when another option is chosen,
  read with `Window::value` (`ViewState::value`) as the option's index; the trigger shows it
  until the app rebuilds with its model. A rebuild that drops the dropdown or gives it other
  options closes its list.
- **A reader hears a combo box** named by its row, expandable, expanded while its list is open,
  holding its options (`Role::Option`, AT-SPI list items), the chosen one selected. Activating
  an option chooses it whether the list is open or not. While it is open, the options have their
  rows' places in the popup, and the row the keyboard is on is the focused one.
- **Measures, tones and fonts** are `components.json` `dropdown` (`toolkit/tokens/dropdown.json`),
  read into `DropdownStyle`: the trigger's 14 × 4 padding and 2 more on every side, at the `sm` corner,
  `fse-small` at `fw-medium`; the list's rows 9 × 6, `inset` 6 from a 1 border at the `md`
  corner, the tick 14 in a `check.ts` stroke of 2.2. Nothing is a default.

- **Options with a glyph**: `.icons(names)`, one per option, before its name in the list
  (`menu.iconSize`, `iconGap`).
- **Over content**: `.floating()`, a glass capsule (its hover and press are Hyalo's), the chosen
  option on it and, on a disc at its end, that option's glyph, or the arrow when there are none
  (`dropdown.floating`). The whole capsule is the trigger. Its list opens a little apart from it:
  glass does not touch glass.

Not carried yet: typing to find an option, and options in sections; Settings asks for neither.

### 13.10 Segmented choice

`nk::SegmentedControl::new(key, name, action, options, chosen)`: one choice of a few, all shown side by side, the chosen one in the
accent (GTK's linked toggle buttons, `NSSegmentedControl`); a list row ends with it (§13.6).
Settings' dock size and gaming mode presets are this.

- **Its segments are radios of one group** (§13.5): segment `n` is keyed `"{key}/{n}"`, a
  `Role::Radio` control marked when chosen, so Tab stops at the group once (on the chosen
  segment), the arrows move the choice round its ends, and a reader hears radio buttons named by
  their options, each described by the group's `name`. Unlike plain radios, which are one group
  while they are next to each other, a segmented choice is always a group of its own, so rows of
  them may follow one another. Choosing segment `n` reports
  `"{action}:{n}"`; the app rebuilds with its model.
- **Off glass** (`Part::Segment`): each segment is as wide as its label in the padding, as tall
  as a button, with no gap between. The view paints each one's tone inside the group's outline
  cut to it, so only the group's two ends are rounded (`radius`) and the joins are square. An
  unchosen segment is `background`, `hover` under the pointer, `pressed` while pressed, with the
  outline's `border` and a line between two of them. The chosen one lies on that outline as a
  piece of its own, as tall as it and rounded on every side (`radius`), the shape it has on
  glass, with no line beside it: `selectedColor` with
  `selectedText`, lighter by `selectedHoverWhite` under the pointer and darker by
  `selectedPressedBlack` while pressed. Disabled, all of it is at `disabledOpacity`.
- **The focus ring** goes round the whole control at its rounded ends, with the shared gap
  (§13.4), never round one segment (owner, #1156): the focused segment is always the chosen one,
  so the ring says no less, and inside a segment the accent would sit on the accent fill.
- **Measures, tones and the font** are `components.json` `choices.segmented`
  (`toolkit/tokens/choices.json`), read into `SegmentStyle`: 14 × 5 padding in a 1 border, a
  20 text line, the `sm` corner, `fse-small` at `fw-medium`. Nothing is a default.

Not carried yet: segments with icons, and a segment disabled alone; Settings asks for neither.

### 13.11 Colour swatches

`nk::ColorSwatches::new(key, name, action, colors, chosen)`
shows named `(String, Color)` samples as circles. The application supplies the palette and
rebuilds with the chosen index; the gallery reads its palette and names from
`Exports::colors` (`accentOrder`, `accents` and `accentNames`, from `toolkit/tokens/palette.json`), retaining the product order.

- Each sample is a `Role::Radio` keyed `"{key}/{n}"`, named by its colour and described by
  the group's `name`. Choosing it reports `"{action}:{n}"`. One Tab stop enters on the chosen
  sample; arrows wrap within the group. Disabled samples cannot be focused or activated.
- Swatches and segmented choices return named `Membership` from their component, using the
  row key. Every row starts a new group even beside another choice row or plain radios.
  A segment keeps explicit join flags for geometry and a separate activation index value.
- `Part::Swatch` paints off glass, with no compositor state region: the colour inside the border,
  the hover border on unchosen samples, and the chosen border plus outer ring in `selectedColor`.
  Disabled fill and band use `disabledOpacity`; the keyboard focus ring stands outside the chosen
  band and disappears when disabled.
- `SwatchStyle` requires every field from `components.json` `choices.swatch`: diameter 30,
  border 3, outer ring 2, gap 8, selected and hover colours and disabled opacity. Focus uses §13.4.
  There are no decoder defaults. The row keeps circular controls and the exact gap when stretched.

The Swatches gallery page shows rest, selected, hover, pressed, focus and disabled states plus
a live Accent colour choice. These checks do not replace owner review in the installed session.


### 13.12 Pictures (#1146)

`nk::Picture::new(key, picture, description, size)` shows the raster supplied under `picture`
(`Window::set_pictures`) at the caller's `size`: it fills the frame (cover), cut to the
`picture.radius` corner inside the `picture.border`, on `picture.background` until the raster
is there. It is the one drawing a reader hears on its own: an image named by `description`
(`Component::image`), when it lies in no control. Where it sits is its stack's to say: in a
row that stretches its children it is stretched too. `.corner(corner)` cuts it to a corner of its
own with no border: a cover beside its title, whose description is empty because the title says it.
`.icon(name, size)` is the glyph shown in its place while the raster is not there.

`nk::FilmStrip::new(key, name, action, films, chosen, side)` is pictures in one row that scrolls
across: a gallery's thumbnails under the picture shown large. The wheel and a sideways scroll
move it (`Component::scroll_across`), Left, Right, Home and End choose, and the chosen one comes
to the middle; `open` is reported on a second click or Enter. It builds only the pictures that
show, those before its own start included: it draws up to the window's edge, so in a page to the
edges it passes under the sidebar's glass. `Window::value` of its key is the first that shows,
for the app to decode from there; until a raster is there its glyph stands for it.

`nk::PictureGrid::new(key, name, action, pictures, chosen, columns)` is pictures to choose one
of (a `Gtk.FlowBox` of picture buttons, GNOME Settings' backgrounds): tiles in rows of
`columns`, `picture.grid.gap` apart across and down.

- A reader hears a list box named `name`, of options named as `pictures` name them, the chosen
  one selected. Choosing tile `n` (a click, Enter, Space, a reader) reports `action` with
  `Value::Index(n)`, as `nk::ListBox` does; the app rebuilds with the new `chosen`.
- The tiles return `Membership::Grid`: one Tab stop, on the chosen tile or else the first.
  Left and Right move the focus to the tile before and after, across the end of a row; Up and
  Down a row up and down. The arrows never choose: choosing a wallpaper changes the desktop.
- Each tile is the picture (`grid.width` × `grid.height`, in a `grid.pictureBorder` line) inside
  `grid.padding` and a `grid.border` drawn only under the pointer (`grid.hover`) and when chosen
  (`grid.selected`); never a wash over the picture. The kit's focus ring goes round the tile.
  Disabled, all of it is at `grid.disabledOpacity`.
- The app decodes each picture at `grid.decode`: twice the shown size, for scale 2.

The measures are the TS Settings' wallpaper preview and thumbnails (`toolkit/tokens/picture.json`),
for the owner's live review. The Pictures gallery page shows both, the grid in every state, and
one to try.

### 13.13 Done

A component is in the kit when, in one change: its function is in `nk-view` with its tokens;
its page is in the gallery with every state; the gallery's check covers that page; and its row
on the status page says so. A surface may use only components that are in the kit.

## 14. Components (#1103)

A component owns its data and answers `Component` in `src/components/<name>.rs`.
`Part::component` is the one dispatch from the serializable closed enum to the object-safe
trait. The view asks the trait; layout, state and motion never match a concrete component.
Control retains only role/name/description/action, enabled, shown, pointer, revealed_with,
swipe, part and its body. Public Node constructors and modifiers keep their meaning by
configuring component data (`Configure`), rather than fields in the view.

- **Look and body:** `ComponentContext` borrows matching tokens + TypeScale. Pass
  `tokens.with_types(&types)` to layout/tick/paint and rebuild on a look change. Bodies expand
  once per rebuild into a retained tree; ticks and anchor relayout reuse it. `Build` lends
  the stable parent key, look and declarative child; derived child keys stay stable.
  `FrameSpec` supplies the minimum size. The body's `Place` supplies margins and alignment.
  Minimum sizes round up to device pixels before siblings accumulate
  their positions. Structure remains in layout. Segmented/swatch/slider-end rows are body
  compositions; gaps resolve from tokens there, and segment joins are geometric booleans,
  independent of their selected index value.
- **Interaction:** controls own input and semantics; `Drawing` has neither of its own and
  inherits its enclosing control's resolved `Interaction`. Components never compare hover,
  press or focus keys. A composition can declare that its body contains controls, so a
  list row still refuses to wrap those controls in another activatable row. The marks
  declare `owns_mark`; the enclosing surface omits a duplicate selection wash and places
  focus outside the mark. Check/radio controls request no surface wash under their own paint.
- **Read and input:** `Read` lends geometry, look, interaction, focus, immutable text layouts
  and the component's state. `Input` borrows that context, its mutable state entry and a
  composable `Outcome`, never `&mut ViewState`. Configuration, body, frame, target, paint, ink,
  content ink, glass contribution, silhouette, group, semantics, reader requests and input
  responses belong in the component. The view keeps traversal, capture routing, focus,
  scrolling, semantic identities and the per-pane glass budget.
- **Lifetime:** state is keyed by key + concrete component type. Reconcile meets new data
  once per rebuild; disabled keys remain live, absent or retyped entries cancel and retire.
  Optional 0..1 targets use common easing and reduced motion; Reveal remains structural.
- **Paint:** Under precedes the body; Over follows content of the current normal/lifted pass,
  never popups. Both receive opacity, clip and motion progress. The view applies its common
  disabled-content rule before component content ink. Surface controls contribute washes;
  the view budgets them and returns opaque fallback paint to that same component.

For a conversion, establish main↔main stability with the same saved binary, tokens and scales
before changing code. Name unstable captures and their regions, then require exact stable
pixels and stable regions from excluded whole captures. Keep existing assertions except for
mechanical API/introspection and late-style fixture migrations. A broken component must fail
its assertion while an unrelated component's isolated check passes. Private headless checks
and their AT-SPI fixture do not replace physical-session or Orca acceptance.

## 15. Component conversion and host lists (#1103, step 2)

The second conversion removes the remaining component fields and Face from Control. Slider
(row and tile), display field, dropdown trigger/menu row and surface/glass control answer the
same Component questions. Segmented and swatch rows become compositions that resolve their
children and token gaps in body; segment join geometry is explicit rather than index/count.
Public Node constructors and builder methods retain their meaning. They configure component
data; they do not grow new type branches in state/layout/motion.

Read context carries geometry, the borrowed look, resolved interaction, immutable text layouts
and component state. Input borrows that context, its own mutable state and effects. Reconcile
meets new model data once per rebuild; slider holds survive a rebuild during a drag, pending
key/reader values clear as before. Disabled/disappearing/retyped controls lose pointer capture
and receive cancellation before their state is retired. Value, redraw, activation, capture and
host requests compose in one Outcome. Activated carries the optional typed value; existing
action strings remain compatible while the gallery reads the value instead of parsing it.

A Host receives generic requests. The initial request opens a list under an owner key, carrying
its component-built node, item identities/values, selected item and resolved edge/material
geometry. Window fulfils it using its existing popup placement, grab, keys, focus return and
semantic bounds. No component or dropdown token knowledge belongs in that host. Selection is
returned through a generic component request; stale/missing/disabled owners reject it. Layer
hosts, clipboard, IME and editable text remain later work. The CC display/secret field keeps
its owner-managed editing and current reader/selection/caret rules.

Acceptance retains main↔main stability first, exact stable pixels at 1 and 1.25, existing
assertions with mechanical API/internal introspection migrations only, a caught mutation for
each converted component plus isolated unrelated checks, and the shell's existing behavior.
No CI or harness edits are part of this conversion.


`Activated { key, action, value }` carries `Value::{Bool, Number, Index, Text}` when present.
Action strings stay compatible; the gallery reads values instead of parsing numeric suffixes
or asking `window.value`. A plain/surface control can attach an application payload with
``.value(..)` on a control`; intrinsic range/selection values remain component-owned. Legacy `value`,
`slid`, `choose`, `choice`, `set_expanded` and option-id accessors are thin trait-based adapters,
without per-component state on ViewState. Semantic item targets also retain component type,
so an old item ID cannot address a new component at the same key.

`Host::dispatch` receives `OpenList`, with a `ListSpec` built by the requester:
node, item keys/values, selected item, scroll key and resolved frame presentation. Window
revalidates the owner and item identities before opening; disabled, missing or changed owners
are rejected. A look change rebuilds the open list too. Reader selection and list response
enter `respond(Request::Set(value))`. Clipboard/IME request identities and the editable field's
model synchronisation remain step 4; this display field continues to show owner-supplied text,
never exports a secret, and delegates all editing to its owner.


Semantic request bindings use the ID/role actually published after Component::semantics, not
an ID guessed from Control's base role. This matters when a display field publishes Password.
Only current published controls bind requests; disappearance or a component type change drops
the binding before the next publication. The component's reader properties remain authoritative
without adding a component/role special case to the view's input lookup.


## 16. Disclosure (#1103, step 3)

`components::Disclosure { label, expanded }.node(key, action, content)` builds its
whole-row toggle header at `key/header` followed by an ordinary Reveal at `key/content`.
`header(key, action)` builds the header alone, including the gallery state specimens.
The application owns expanded and applies the Bool carried by Activated, then rebuilds.
The header keeps a pending Bool for successive input and reader state until that rebuild;
the supplied model wins at reconciliation. The chevron target and the Reveal retarget on
that rebuild, within the same application turn and before its commit. The component
never changes the application's model or edits its content.

Disclosure on glass is not covered: it paints its own hover for content surfaces.

The header accepts click anywhere, Enter, Space and reader activation. Its actual reader
role is ToggleButton with expandable/expanded states. The ordinary Reveal removes closed
content from Tab order and the reader tree. A disabled header neither activates nor
accepts a reader request. No new Configure property or view-specific dispatch is needed:
new components receive their data in their constructor.

Measures and tones matched Settings' nk-widgets disclosure: common padding,
ROW_HEIGHT.single, body text and disabled inks, a full-row neutral hover and the shared focus
outline (§13.4), both at the `sm` corner of an activatable list row (§13.6): square, they looked
like no other row in the kit (owner, #1156). rows.disclosure exports the 16px icon and the nd-pan-end 24-unit path/stroke;
turning it by 90 degrees reproduces nd-pan-down, with intermediate angles supplied by
the generic target motion. The body reserves its icon slot with a fixed empty row,
not a flex spacer. Settings kept nk-widgets until its own migration (#1103 8z), and the
catalogue now records nk-view's alone.

Enabling reduced motion during an existing target/Reveal ease now drops that ease at
the next tick and uses its destination immediately. This fixes the common motion engine,
not a disclosure branch; the midflight regression fails without the correction. Generic
state/layout files otherwise remain unchanged. This step does not add editable text,
nested tree rows, a layer-surface host or install anything in the live session.


## 17. Retained editable and search fields (#1103, step 4)

`components::EditableField::new(text).node(key, name, changed_action)` is a nonsecret,
single-line editor. Its public data includes placeholder, optional submit action, chrome
and Escape-clearing policy; new component data does not add Configure variants. Enter
reports the submit action, while each committed text change reports changed_action with
`Value::Text`. Selection, preedit, focus changes and no-op SetText do not activate the app.
The application applies the new text and rebuilds before Window commits.

External text (model, reader SetText/Set, paste and IME commit) shares one single-line
normalization: remove exactly one final logical line break, map interior line breaks and
tabs to spaces, and remove other control characters. CRLF counts as one break; CR, LF,
NEL and Unicode line/paragraph separators are recognized. Ordinary spaces and Unicode
content remain unchanged. Model and placeholder text are normalized before preparation,
so these characters cannot terminate the window through a preparation error. Reconciliation,
reader text and search's clear-control visibility use the normalized value. Model cleanup
does not emit an edit; input actions report the normalized committed text. Preedit remains
validated without rewriting its IME byte offsets, and an invalid preedit/delete batch is
still rejected before changing committed text. Secrets retain their separate policy.

The component owns nk-text::Editor in keyed, typed state. A rebuild echoing the current text
acknowledges the pending report and leaves the editor, selection, undo and composition alone.
A pending report is also retired on an external replacement: an old reported value must
never shadow a later model replacement. Other model text replaces the buffer and ends
composition. Appearance changes reflow the
same editor. TextBackend::fork creates an independent engine with the same FontSet and
system-font policy; the generic prepare question supplies look and backend. Unsupported
backends/preparation failures are exposed through ViewState::component_errors and checked
by Window, never silently replaced with a different font source.

Build can read retained state. `Read::part(suffix)` locates a node of the component's own body.
`focused_part` queries its focus. Disclosure uses the actual chevron slot in a body that
stretches inside its margins. Its Settings SVG endpoint comparisons remain exact.
The arrange question lets a component update its own viewport state after geometry changes.
Editable's native Layout drives drawing, hit testing, word selection, caret/selection,
reader text geometry and horizontal scrolling. No editable-field branches enter the view,
layout, motion or host.

Raw keys (symbol, text, Ctrl/Shift/Alt) reach the focused component before the common
navigation mapping. Typed Unicode, visual and word movement, Home/End, extended selection,
Backspace/Delete, select-all, undo/redo and cut/copy/paste reuse Editor. Pointer press focuses
and captures; drag extends; a double press selects a word. How long a double
press takes is `Tokens::double_click`, so every view knows it: a dialog's, the lock screen's
and the shell's panels as well as a window's page. The search glyph is part of its field: a
press on it is a press at the text's start. Blur is a separate component callback from cancellation,
so retiring an editor's composition does not discard another control's pending input.
Disabling, hiding or removing the focused field ends its IME context and makes stale replies
ineligible.

Window (including dialogs) and ShellSurface finish input through the same host. After
input, reader actions, ticks and layout, `Host::dispatch` drains each shown view, including
requests produced by a response, with a limit of eight passes. Respond and Focus act in the
originating view. A successful focus request also moves the host's keyboard to that view.
Actions and overlay requests carry the view ID. Window presents its page's lists and
popovers. A ShellSurface without a presenter declines those requests with a warning and
suppresses the trigger's selection action. The lock role uses `dispatch_locked`, presents
lists on a sublayer and refuses clipboard access. Its field still requests a rebuild.
After rebuilding the lock surface, call `dispatch_locked` again until it returns
`rebuild == false`. The host bounds the turn and retires stalled requests before
the next cursor blink. Window and the layer model loop use the same limit (§18).

Route keys, pointer events and PasteReply through `ShellSurface::event` and apply every
`Routed::actions()` item. Cut snapshots the selection and waits for `Surface::try_copy`
before the editor makes one undoable change. Refusal leaves text, selection and undo intact.
This confirms local submission to the data device. Wayland has no success event for ownership.
Copy and Cut with an empty selection leave the clipboard alone. A ReplyTarget contains the owner key,
component TypeId, a process-unique instance and the editor revision. The latest paste intent
reserves a fresh revision; replies after editing, cursor movement, blur, replacement or a
newer request are ignored. Instances cannot alias across ViewState lifetimes. The native
Surface allocates clipboard request IDs, so replacing a host cannot recycle a pending wire
ID. request_paste returns that ID, with one PasteReply for success/cancel/invalid data or a
five-second timeout; reads remain bounded by the existing 16 MiB cap. Legacy paste/Event::Paste
stays available to existing applications. Local Respond/Focus host intents compose a clear
control with its entry without teaching Window what search is.

IME batches reuse the existing search rules: preedit is a separate display buffer, batches
are validated before committed mutation, cancellation restores the committed text, and the
forwarded Escape after commit/cancel consumes a one-shot boundary. The host receives the
current caret rectangle and committed surrounding text every turn; nk-wayland suppresses
unchanged requests and applies the protocol's UTF-8 limit. Preedit is not published as
committed accessible text. Reader SetText/SetSelection use the published semantic identities
and publication revision, with Editor's UTF-8/grapheme validation and native geometry.

`components::Search` composes the token glyph, a chrome-free EditableField and a clear
control inside one search chrome. The clear intent enters the same editor and returns focus;
Escape first handles composition, then clears a nonempty query, then is left for the host.
Form fields (Entry, PasswordEntry, NumberField, TimeField and ComboBox) use the
`sm` radius for their frame and keyboard outline. Search keeps the search radius and
the glass lock/login field follows its pane. A bare Entry keeps its own focus box
unless the nearest enclosing component supplies an editor frame. Keys identify nodes,
so a slash in a key cannot redirect focus painting.
Shared padding, height and colors come from components.search. The clear glyph comes from
search.clearIcon. The clear control keeps its existing hit area; its visible circle uses
search.clearButton (24) with search.clearEdge (4), so its external focus ring
fits within the 32 px field. State, keyboard, semantics and painting are shared, not a second editor.

Secrets keep the owner-edited display field and the CC's existing bounded/paste/no-copy
rules. No secret is migrated into Editor or IME. Multiline and numeric entry remain out of this step. Private
headless/AT-SPI/scripted-IME checks do not establish physical-session or Orca acceptance.

## 18. Long list and cost measurement (#1103, step 5)

The long list is a single-selection component over the existing Scroll structure. Its
application supplies a count, selected index and known uniform row height. At a rebuild,
`LongList::node` asks a transient `ListSource` for identity/name metadata and row content.
Only the scroll viewport range, with one row of overscan at each end, gets content nodes. Two
aggregate placeholders reserve the known height before and after it. An ancestor clip
changes painting/hit-testing/reader visibility, not the internal scroll extent used to
request that range. The source is never
stored in Part or Node: the resulting data tree stays serializable. Variable-height rows,
multiple selection, sections, columns, nested rows and reordering are outside this step.

Identity is an application item key, scoped to the list, not a recycled viewport ordinal.
Metadata is read for the materialized range and, if outside it, the selected item; this
does not build the selected item's content. This keeps the offscreen selected reader node
current without retaining stale names or shaping unbuilt rows. Row content is decorative;
embedded controls are outside this component's contract. Item identity escapes namespace
separators internally; builders append stable suffixes to the supplied row namespace.
Decorative row structure contributes no automatic reader containers alongside Options.

The list is one focus/Tab stop. Pointer press selects the row; Up/Down, Home/End and Page
Up/Down move the selection and request minimal scroll to reveal it. A page advances by the
number of complete row heights in its viewport, at least one. Selection reports Index;
Enter and a double press on the same row may invoke a separate optional action. An empty
list has no selected item. Model indices are clamped to the current count. Type-to-jump
and multiple-selection bindings remain outside this first component.

The view handles a generic reveal-rectangle input effect before returning an activation,
so the owner's rebuild sees the requested scroll offset. A component whose arranged
viewport needs new content asks its host with a retained rebuild target. The app supplies
its page builder to `Window::commit(window, |host| page_from_model(host, model))`.
Window owns stale-target rejection, coalescing and the bounded convergence loop; no
magic action or application-side retry loop is needed. A request stays live until its
range is acknowledged or its identity is retired. After eight unsuccessful commit passes,
the host paints the last built view, clears the retry queue and logs once per window;
non-convergence does not close the window. Ordinary activations stay on the app
model/event path. Idle does not reconstruct an unchanged list.
Pointer motion/leave are generic component questions for internal hover, not list branches
in the view. A presentational structural node keeps its layout/input behavior while
omitting its own automatic reader node; the list uses that for its internal scroll wrapper.

A reader hears one ListBox with Selection, its logical size, and item children with
one-based posinset/setsize attributes. Materialized items use their actual layout rectangles;
the selected item remains present with offscreen state if its content is unbuilt. No
accessible node, text layout or placeholder is allocated for every unbuilt row.

For selection by identity in a changing projection, use the optional single-selection
constructors `ListBox::with_keys` and `ListView::with_keys`. The app passes its active
`Option<&Key>` on every rebuild and receives the chosen key string in `Value::Text`.
The app remains responsible for accepting that action and retaining the active key.
A key missing from the projection leaves every visible row unmarked. Returning the
key to the projection restores its mark at its new position. The index constructors
still report `Value::Index` and keep their selection and keyboard rules.

`ListBox::with_keys` takes options paired with their unique keys. If a duplicate
key triggers a nonfatal critical, the options remain visible and unmarked, and
actions report their indices. `ListView::with_keys`
takes the current ordered sequence of unique keys, matching `ListSource::item` for the
same projection. Its key sequence is owned and serializable, with linear key storage
and validation in keyed mode. An offscreen keyboard jump can report its destination
key from that sequence without reading or building the destination row. Rows and their
reader metadata still follow the viewport and selected-item rules above. Keyed
multiple selection is outside this pilot. See the Plain and Hipstapaper Gallery pages.
An AT-SPI option activation sends its published value to the component. A keyed
`ListView` resolves that key against its current projection, so an activation after
a reorder still selects the same item. A key that has been filtered out is ignored.

Measures and tones reuse the exported list/common tokens and the standard accent/foreground
selection. Row extent belongs to the supplied uniform-height model, and must accommodate
its single-line content. Selection and hover do not reshape unchanged text.

The accompanying cost probe uses 5,000 logical rows at scales 1 and 1.25. It records model
build, component expansion, layout, paint/CPU raster time and TextCache::shaped deltas for
scroll and selection, plus the actual output refresh interval and materialized-node counts.
Results describe this machine and scene, not physical presentation or a throughput promise.
Retained layout and the GPU path are not decided by it.

**What one change costs to draw (#1200 point 3, #1262).** `cargo run --release -p nk-view
--example render-cost` lays out and paints a settings page (a text field, two buttons, three
groups of rows with switches), a longer one that scrolls (twenty groups) and the 5,000-row list at
four sizes, two ways:
- **whole** (`Canvas::finish`): the whole frame rastered, and the whole buffer copied (the least
  handing it over costs). No window and no surface of the shell paints this way; menus and
  popovers do, at their small size;
- **retained** (`RetainedFrame`), as every window, the bar, the dock, Apps and the lock screen do.

It checks that both give the same pixels (a scrolled page, to 2 of 255), and records how much of the frame really changed.
Medians, release build, a Ryzen 5 5600X; in brackets, the part of the frame painted again:

| Turn | 1272×688 @1 | 1280×720 @1.25 | 1920×1080 @2 (4K) | 3840×2160 @1 |
|---|---|---|---|---|
| Page, one character typed: layout | 0.19 ms | 0.25 ms | 0.33 ms | 0.32 ms |
| — whole: raster + copy | 4.0 + 0.07 ms | 5.4 + 0.11 ms | 19.1 + 6.0 ms | 16.5 + 6.8 ms |
| — retained | 0.39 ms (2.9 %) | 0.53 ms (2.8 %) | 0.98 ms (1.8 %) | 0.63 ms (1.0 %) |
| Page, the text cursor blinks: retained | 0.38 ms (0.01 %) | 0.49 ms (0.01 %) | 0.86 ms (under 0.01 %) | 0.55 ms (under 0.01 %) |
| Page, a title and a far switch change: retained | 0.40 ms (3.0 %) | 0.50 ms (2.7 %) | 0.98 ms (1.8 %) | 0.66 ms (1.0 %) |
| List, scrolled by most of a row: whole raster | 1.6 ms | 1.7 ms | 8.6 ms | 9.0 ms |
| — retained | 0.26 ms | 0.39 ms | 3.4 ms | 3.5 ms |
| Long page, scrolled: whole raster | 3.1 ms | 4.0 ms | 14.0 ms | 14.6 ms |
| — retained | 0.57 ms | 0.96 ms | 3.9 ms | 3.7 ms |
| Page, first frame (cold): layout | 69 ms | 51 ms | 54 ms | 53 ms |

How a frame is compared with the last one (`nk-render`, `retained.rs`):
- The paint commands are read as pieces side by side: a draw, or a scope (a clip, a fade, a zoom)
  with all it holds. What is in both frames, in order, is not painted again. What came, went, moved
  or changed is, where it was and where it is. A scope that stayed is looked into.
- So one command more or fewer costs its own place. Before, any difference in how many commands
  there were repainted the frame: a blinking text cursor repainted the whole window on each blink.
- The change is told as up to four rectangles, not one around them all: two things far apart do
  not repaint what lies between. They reach the buffer and `wl_surface.damage_buffer` as they are.

A page that scrolls:
- The view tells the canvas where each scrolled page shows and how far it is
  (`Canvas::scrolled`). When only the offset changed, the frame moves those pixels and compares
  what shows in the page with where it was before the move.
- Painted again: the strip that came into view, and what did not move with the page (its bar, a
  lit row, a pane drawn over it), where it was carried to and where it is. A ground wider than the
  page is the same everywhere in it and is left alone.
- It needs a page on whole device pixels moved by whole ones, which layout and `scroll_by` give;
  otherwise, or when it saves nothing, the frame is compared as any other.
- What was moved was rasterized at another height, so a pixel can be 1 of 255 from a whole paint.

What it says:
- **Layout is not the cost.** After the first frame it takes about half a millisecond or less at
  every size; the first frame's 50–70 ms is the text being shaped for the first time.
- **A scrolled page moves the pixels it has** and rasters what came into view. What is left at 4K
  is memory: the page moved, then copied to the surface's buffer.
- **A hover changes no pixel here.** Washes are Hyalo's (state regions); the kit paints them
  only as the fallback without the compositor's glass.
- **The kit stays on the CPU for now.** The long page drawn whole at 60 Hz on a Radeon RX 5700 XT,
  the app's own work per frame at 1272×688 and at 4K: `vello_cpu` 2.7 and 12.9 ms, `vello_hybrid` 0.2
  2.5 and 10.3 ms, `vello` 0.12 (compute) 0.6 and 0.95 ms, ready after 3.2 and 4.4 ms. The GPU ones
  add about 40 ms to an app's start (90 to 120 with no shader cache) and 46–107 MB or 207–236 MB of
  graphics memory to each program. A kept frame already costs less than the hybrid one. The compute
  one wins only where the whole of a large surface changes on every frame.
- Not measured: handing a GPU frame to Hyalo (dmabuf), nor what uploading `wl_shm` pixels costs it.

The probe runs by hand; it is not in CI.


The versioned gallery check includes the long-list page and its targeted inert control.
CI executes it in the existing Hyalo job for the scheduled nightly and explicit
workflow_dispatch runs (`NK_GALLERY_NIGHTLY`); PR runs keep their previous checks.
The job uses the packaged gallery in the disposable vkms session. Screenshots, logs,
result.json and workload duration.json are uploaded under hyalo-artifacts/toolkit-gallery.
The outer gallery-nightly-duration.json records total checker wall time and exit status;
the first scheduled-run duration must be reported as measured, never inferred from a
private local cage run. The local check-headless.sh path remains available separately.

### Modal dialog and alert (#1103 step 6)

`Window::run_dialog` takes a retained launcher key, a `Dialog` response specification,
application-owned `DialogContent`, and the parent page builder. `run_alert` uses the same
host with a message, optional detail and appearance-update callback. Both return one
`DialogAnswer`, including cancellation by Escape/close. See `DIALOGS.md` for the contract;
`gallery/src/dialogs.rs` is the public-API example. Settings' older `DialogTree` and font
chooser remain unchanged until their conversion step.

A response is made by what it does: `DialogButton::cancel`, `accept`, `destructive` or `new`,
each with an id and a label, and `.enabled(false)` while it cannot answer. That also places and
colours it, so an application never sets a button's looks or order. The title, the body and the
responses share one left and one right edge. An alert's message is Body and its detail Small in
the dim ink.

Response IDs must be unique. At most one cancel (first) and one default (last) are allowed;
a destructive response cannot be default. Content consumes Enter before the default:
IME composition, a field's own submit and list row opening retain their behavior. Escape
first reaches composition/menu. Initial response focus skips destructive and disabled
responses, and stays empty if no safe response exists; this does not create a default. Tab stays in the child's retained view; closing restores
only the same shown, enabled launcher component instance. `DialogContent::buttons` may
update eligibility, and `poll` reports appearance/content/parent changes. The parent page
builder must read the current owner model; it is rerun on `parent_changed` and on return.

A child reuses the Window look, text backend, glyph cache and content components, with
its own IME/clipboard state. Bounds are measured from content and chrome. Hyalo fits
the child to the output's usable area. A body with its own shrinkable list uses that
list as its scroll viewport. The body absorbs extra height so the response row
stays at the bottom. Resizing keeps a previously visible focused control in
view, preserving the input modality and any deliberate scroll away from it.
Dialogs request only the
compositor close button; alerts request no window controls. Header dragging uses the
press serial. Hyalo owns parent centering and the standard xdg-dialog modal hint.

The nested run loop services the parent's protocol queue and painting through a restricted
adapter. The parent ignores input and shares its one AT-SPI Bridge with the active child:
parent actions are absent; Dialog/Alert has MODAL, with the alert message as description.
Child semantic IDs and relations have a process-unique lifetime namespace; stale objects
cannot address the parent or a later modal. A child setup or runtime error reports cancellation
and restores parent publication and eligible launcher focus. A parent-loop or connection error
propagates to the caller.
When an application asks for confirmation inside `Application::close_requested`,
keep the parent's request until the dialog answers. Repeated closes of that
parent leave the question in place. If the first parent close arrives during
an unrelated dialog, the host asks the child to cancel once. The parent's
owner gets the close request when the modal call returns. A close of the child goes through
`DialogContent::respond` with `DialogAnswer::Cancel` and no button id, just
like a parentless dialog. Returning false keeps the dialog open. A definitive
parent close still ends the child.
There is no additional modal nesting or agent-risk/consent mechanism in this step (owner
explicitly deferred risk). Default/destructive button paints use the exported `button`
primary/destructive records; ordinary button and shared focus recipes are preserved.


### Password entry

`nk::PasswordEntry` keeps the secret in retained state and lays out a dot per character,
"●" (U+25CF), GTK's own choice for its password entries; "•" was too small to count.
`.submit(label, action)` puts a submit button inside it, at its end, and `.peek(show, hide,
action)` an eye, alone or before that button (GTK's `show-peek-icon`). Never put a button of
your own beside the field for it. The eye reports `action`, the app flips
`.revealed(bool)`, and the characters are then drawn as typed. Readers and the input method
still get a password with no text. The app gives the focus back to the field after the eye
(the lock screen does), as GTK's peek icon never takes it.
The input method receives the password hint and an empty surrounding text.
The reader gets the password role and focus action. Paste replies are bound to
the current control and revision. Copy and cut are unavailable. The app
receives a `Value::Secret` when the value changes. This payload is redacted
in Debug and excluded from serialization. `nk::Secret::from(owned_string)` moves
an existing sensitive string into the same wipe-on-drop container without
cloning it. This cannot clear earlier copies. `.placeholder(text)` shows a dimmed text while
nothing is typed, and a reader hears it as the field's description. The gallery's Text field page
demonstrates the control.

`.submit(label, action)` puts a button inside the field, at its end (#1195): the pointer's
way to do what Enter does, as the lock and login screens need ("Unlock", "Log in"). The field
still reports its `changed` action with the secret; the button reports `action` with no
value, and the reader hears it as a button named `label`. One outline goes round the field
and its button. Enter itself stays the host's, as for every single-line field. Its glyph is
the `submitIcon` of `tokens/search.json`.

### External data in an Window choice context (#1103 7a)

An application can call `Window::cancel_menu()` when external data invalidates
an open or queued list. Commit that cancellation before dispatching input against
the replacement data. This uses the existing popup close path, without an
application-specific protocol. `Window::captured()` exposes the current control
owning a pointer sequence, so a release-only settings binding does not mistake a
concurrent keyboard/reader request for another control's drag. Settings' new
uninstalled entry is described in `apps/settings/README.md`; it adds no app-specific
case to the view state or components.

## 19. Menu of commands (#1103 8z, step d3)

`nk::shell::PopupMenu::open(window, title, rows, placement, first_id, look, text)` opens a menu of
commands on a popup of the host's window (`Gtk.PopoverMenu`, `NSMenu`; the TS kit's
`GlassBubbleMenu`): the dock's, the bar's and the tray's menus. It is a popover whose content
is a list of commands, on the popup a popover opens on (§28). A dropdown's list (§13.9) is
the same rows on the same glass, but it holds one choice and the window owns it; a menu holds
commands and the host owns it.

- **Its rows** are `nk::MenuItem`s and `nk::MenuSeparator`s. `MenuItem::action(key, label,
  action)` is a plain command; `check(…, on)` and `radio(…, on)` carry the tick while on, as a
  dropdown's chosen row does. The two differ for a reader, who hears one of a group in a radio
  item. Every menu says "this one" with the tick, never with a dot. They are
  the dropdown's rows (`Part::MenuRow`, `dropdown.menu`), so the row under the pointer or the
  keyboard is filled with the accent; a disabled row is drawn in `look.disabled` and is never
  lit. A separator is a 1 px rule with `S1` above and below it. `MenuItem::icon` puts an
  interface glyph before the label: give one to every command of a menu or to none.
- **Its panel is one**: `PopupMenu::drawn(key, rows, style)` is the same panel drawn in place,
  for a page that shows what a menu looks like. Never build it from a `Frame`.
- **Placement** (`MenuPlacement`): the anchor in the host surface's coordinates, the side,
  the grab serial, whether it was opened from the keyboard (its first command is lit at once;
  opened by the pointer, nothing is until it moves), `pointer` for a glass bubble pointing at
  the anchor (`nk::shell::bubble`, the dock's menus), `align_end` for a menu whose right edge is the
  anchor's (the bar's right side), and the width bounds. Inside the bounds it is as wide as its
  widest row; the host gives them (the shell: 160 to 420).
- **Hyalo paints its glass**: the window's panel glass by the popup's short side, one pane or
  the bubble's body and pointer as one shape. The menu draws no rim of its own (Hyalo draws the
  edge). Without the compositor's glass (D5) it fills the body with `dropdown.menu`'s
  background, opaque.
- **Keys:** Up and Down move along the enabled commands round their ends, Home and End go to
  the ends (with nothing lit, Down and Home light the first, Up and End the last), Enter, the
  keypad's Enter or Space chooses the lit row, Escape closes. A press and release on a command
  chooses it; on a disabled row or a separator nothing happens. When Hyalo gives it less height
  than its rows need it scrolls with the kit's bar (§8), where the TS menus had arrow bands.
- **The host hears only the key of the row chosen** (`MenuOutcome::Chosen(key, serial)`), or
  that it closed (`Closed`: Escape, a press elsewhere, the compositor). What the row does is the
  host's. `follow` moves it with its anchor; `sync` lays out and paints when anything changed.
- **A reader hears a menu** named by `title`, at `first_id`, holding its rows as menu items,
  check menu items or radio menu items (checked while on), disabled rows insensitive, at their
  places in the host surface. Its nodes join the host's reader tree; there is no second window.
  Activating one chooses it.

The window menu bar (§41) shares these command rows, without their icons yet. Submenus, accelerator labels
and typing to find a row remain open.

## 20. Page deck (#1278)

`nk::PageDeck::new(key, visible, pages)` shows one page of several (`Gtk.Stack`,
`Adw.ViewStack`, `NSTabView` without tabs, a `switch` in a SwiftUI `body`). Each page is an
`nk::DeckPage`: `new(key, content)` for the page on show, `lazy(key)` for the others, so a deck
of ten pages builds one. What switches it is the app's: a `SegmentedControl` (#1275's
`Adw.ViewSwitcher`), a sidebar, an action; the deck only holds the pages.

- **In the tree it is a vertical stack** (`Kind::Stack` with `deck: Some(Deck)`) holding the page
  on show, so every walk of the tree (layout, hits, focus, readers, painting) sees only that
  page. A hidden page has no hits, no focus and no reader nodes because it is not there.
- **A hidden page keeps what the kit retains for it**, keyed by (deck, page): the component
  state (`StateStore`: an entry's text and selection, a slider's drag cancelled) and each scroll
  region's offset. Interaction in flight is cancelled when it hides, as for any component that
  leaves the tree. Coming back on show, the page gets them back. Taking a page out of `pages`
  drops what it kept. A deck on a hidden page of another deck keeps its own pages too.
- **Focus is not kept**: a focused control on a page that hides loses focus, as one that leaves
  the tree does.
- **A page coming on show fades in** with `motion.base` and `motion.ease`, its content forming
  as a reveal's does (`appear::formation`). With `.slide(true)` (#1275's navigation stack, §21)
  it also comes in from its side by `S10`, clipped to the deck: from the end for a page later
  in `pages`, from the start for an earlier one or one whose predecessor left the deck. The first
  page a deck shows is just there; with reduced motion, or `.fade(false)` without a slide, every
  page is.
- **Mistakes are criticals**: a page key used twice, or a `visible` page with no content. The
  deck then shows an empty spacer.

Not carried yet: restoring the focus a page had, and pages with titles or icons for a switcher
to read (the app gives the switcher its labels). The page leaving is not drawn while the new one
comes in: only the page on show is in the tree.

## 21. Navigation stack (#1275)

`nk::NavigationStack::new(key, path)` shows the top of a path of pages pushed one over another
(`Adw.NavigationView`, SwiftUI's `NavigationStack`). The path is the app's: a `Vec` of
`nk::NavigationPage`s, bottom first, the last one on top with its content (`NavigationPage::new(key, title,
content)`), the ones under it `NavigationPage::lazy(key, title)`. Pushing is appending to it, going back
is popping.

- **It is a page deck (§20) that slides.** The pages under the top keep their retained state,
  so going back finds a page as it was left; a popped page's state goes with it. A pushed page
  comes in from the end, the page under it comes back from the start.
- **Back and the title.** In a window, the frame serves it: the app sets `Page { title: <top
  page's title>, can_back: path.len() > 1 }` and pops on `SidebarLayout::BACK`. Where there is no frame to
  do it (a dialog), `NavigationStack::with_header(key, path, back)`
  draws a header above the pages: a back button named "Back to <page under>" holding the
  `nd-pan-start` glyph and that page's title, which reports `back`, and the top page's title.
  The header is made of `nk::Button`, `nk::Row`, `nk::Image` and `nk::Label`; its text is the
  app's, translated as the app's.
- **An empty path is a critical**; the stack then shows an empty spacer.

Not carried yet: Escape and the back mouse button popping on their own (the app handles them
as it handles `back`), the swipe gesture, and a page that asks not to be popped.

## 22. Spinner and empty state (#1275)

`nk::Spinner::new(key, size)` says work is going on whose length is not known (`Gtk.Spinner`,
`Adw.Spinner`, SwiftUI's `ProgressView()`): an arc turning over a faint ring, `size` across.

- **Drawn, never a control.** No pointer, no Tab stop, nothing of its own for a reader: the words
  beside it say what is loading. The app shows it while the work runs and leaves it out of the
  tree when it ends; there is no "stopped" spinner.
- **It turns with the view's clock.** `ViewState` keeps the seconds since it began, set at each
  `tick` and `frame`, and hands them to components as `Paint::clock`. While a spinner is placed
  and visible, `ViewState::animating` stays true, so the window keeps ticking and repainting;
  once none is on show it stops. Every spinner in a view turns together.
- **It turns with reduced motion too**, as GTK's and AppKit's do: it is the only sign the work
  goes on.
- **Its look is tokens** (`toolkit/tokens/status.json` `spinner`): the stroke as a share of its
  size with a floor, the arc's length, the period of a turn, the text colour (never the accent,
  which marks selection) over a ring in the border colour.

`nk::EmptyState::new(key, icon, title)` is a view with nothing to show yet
(`Adw.StatusPage`, SwiftUI's `ContentUnavailableView`): a large dim glyph, the title, then
optionally `.description(text)` dimmer under it and `.child(node)` — what it offers to do
about it, usually an `nk::Button`, which stays a live control. `.loading()` puts a spinner in
place of the glyph, `.no_icon()` leaves both out, `.compact()` takes the smaller glyph for a pane
or a popup.

- **It is a component** (`Part::EmptyState`), so it reads its measures from the tokens as it
  builds (`status.json` `empty`): the glyph's size, the gaps between its parts as spacing steps,
  and the width its texts wrap at, at most.
- **Centred both ways and growing.** It takes the room its stack gives it and puts its column in
  the middle; the texts wrap centred, at most the tokens' width and narrower when the room is.
- **`Node::max_width`** is what holds the texts to that width: a node at most this wide however
  much its parent gives it. It is the kit's, available to any node through the same tokens rule.

Not carried yet: a spinner's busy state to a reader (`Adw.Spinner` is not announced either; an
app says it in its label), and an empty state's own scroll when its texts outgrow a short pane.

## 23. Toast (#1275)

**In a window the app returns it from `WindowModel::foot`:** `nk::ToastOverlay::foot(key, toast)`,
always, with `None` when there is nothing to say (so one that goes is seen to go). It stays at the
window's foot, beside the sidebar, while the page scrolls under it. An overlay inside the page
would sit at the end of a long one, out of sight.

`nk::ToastOverlay::new(key, content, toast)` is a view with room for a toast at its bottom
(`Adw.ToastOverlay`): `content` as it is, and over it the `nk::Toast` the app has on show, if
any. `nk::Toast::new(id, title, dismiss, close)` is the message; `.button(label, action)`
adds one to act on it (Undo), `.timeout(d)` changes how long it stays, `.stays()` keeps it until
the app takes it away.

- **The app holds which toast is on show**, as it holds everything; one at a time. An app with
  several queues them in its model and shows the next when one is dismissed.
- **The kit draws it** on glass over the page (a pill glass `Frame` on a layer of its own, so its
  glass blurs the page's text and not only what is behind the window), centred at the bottom, `inset` spacing steps
  from the edge, its text wrapping at the tokens' width, with the app's button and a close
  button (`nd-window-close`, named `close` to a reader). It comes in and goes out as a reveal
  does (§7), its glass forming; while it goes, the overlay draws the last toast it showed from
  its own state, so it does not vanish at once.
- **It goes by itself.** `Component::timer` lets a placed component ask the view for a
  countdown; `ViewState` keeps one per toast, started when that toast (by `id`) is first placed
  and started again for a new `id`. `ViewState::due(now)` returns the countdowns that ended, as
  the toast's `dismiss` action with `Value::Text(id)`; `Window` calls it on each turn. The
  close button reports the same action and value. The app then takes the toast out of its
  model; one it keeps is not reported again.
- **It waits for the person.** While the pointer is over its glass or the focus is inside it, its
  time starts again, so a toast never goes from under someone reading or reaching for it.
- **A reader is told.** `Component::announcement` gives the toast's message, and the window sets
  it as its root node's polite announcement.
- **Its measures are tokens** (`status.json` `toast`): inset, padding and gap as spacing steps,
  the text width, the time, the close glyph's size.

Not carried yet: a toast's priority over the one on show (`Adw.Toast`'s `priority`), and
custom content in place of its title.

## 24. Adaptive layout (#1275)

`nk::Adaptive::new(key, compact).medium(node).expanded(node)` is one part of a view in up to
three forms, by the **width class** of the view it is laid out in (`Adw.Breakpoint` with
`Adw.MultiLayoutView`, SwiftUI's size classes). The classes are tokens
(`toolkit/tokens/adaptive.json`): narrower than `mediumFrom` is compact, from `expandedFrom` is
expanded, between them medium. A form not given falls back to the next narrower one, so `new`
alone is the same at every width.

- **Chosen as the view is expanded.** `Adaptive` is a component; `StateStore::expand` knows the
  width of the view it builds (`Build::width`, the `bounds` `ViewState::layout_in` was given:
  for an `Window`, the window), and the component's body is the form for that class. Every
  layout expands again, so a resize across a width changes the form on that layout.
- **Only the form on show is in the tree.** Hits, focus, readers and painting see one form, so
  the same key may appear in two forms: to the kit it is one node, which keeps its component
  state, its focus and its scroll when the form changes, as `Adw.MultiLayoutView` keeps a
  child it moves from one layout's slot to another's. A key in only one form is dropped with
  its state when that form goes, as any node leaving the tree is.
- **The classes are the kit's, not the app's.** An app does not give pixel breakpoints: a
  `Adw.Breakpoint` condition is ported by choosing the class it meant.

Not carried yet: the form by the width of the part's own room rather than its view's (a pane
inside a wide window), heights, and a motion between forms (the change is immediate, as GTK's).

## 25. Table and tree (#1271)

`nk::Table::new(key, name, changed, &source, keys, row_height, selected).columns(..)` is a long
list (§18) whose rows are cells under named columns (`Gtk.ColumnView`, `NSTableView`, SwiftUI's
`Table`). It is `ListView::with_keys` underneath: only the rows in view are built, from a
`TableSource` that gives each row's `TableRow` (its key, the text of each cell) and, when a cell
is more than its text, the cell's content; the selection is the row's key, reported in
`Value::Text`, and stays on it while the app sorts or filters (a key not shown leaves no row
chosen, and the choice comes back with it).

- **The Kit lays out the columns.** Each `TableColumn` has a key, a title and a width: a fixed
  one for a measured reason (`.width(px)`, a date, a size) or a share of what is left. The
  header and every row use the same widths and the gaps of `toolkit/tokens/table.json`, so a
  title stands over its column; a cell's text is cut to one line with an ellipsis.
- **The app sorts.** `.sort(sort, action)` says which column the rows are sorted by and how
  (the arrow beside its title, `ascending`/`descending` to a reader); a `.sortable()` column's
  header reports `action` with the column's key, by a press, by Enter or Space on the focused
  header, and by a reader's activation. `TableSort::clicked(current, column)` is the order it
  asks for: the other one on the sorted column, ascending on another.
- **The headers are reached as in a grid.** The table is one focus stop. Up from the first row
  goes to the headers (the sorted one first), Left and Right move between them, Down goes back
  to the rows.
- **A tree is a table whose rows open.** With `.opens(action)`, a `TableRow` has a `level` and
  `opens(open)`; the first cell moves in by `indent` per level after a chevron the Kit draws.
  The chevron, Right on a closed row and Left on an open one report `action` with the row's
  key, and the app shows or hides the rows inside (it holds the flattened rows, as
  `Gtk.TreeListModel` does). Right on an open row goes to its first row inside; Left on any
  other goes to its parent, the nearest row above that is less deep (found while building,
  from the source's rows above the selection).
- **What a reader sees.** A `Table` (`TreeTable` when rows open) with `rowcount` and
  `colcount`; its `ColumnHeader`s, each with `colindex`, `sort` on the sorted one and Activate
  when it sorts; then a `TableRow` per row built, with `rowindex`, `selected`, and in a tree
  `level`, `expandable`, `expanded`; each holding a `TableCell` per column with `colindex`. The
  AT-SPI Table and TableCell interfaces answer from these: a cell's column header, a cell by
  row and column (null for a row out of view, as GTK's), choosing a row (through the app).
  Semantic children may now hold their own (`SemanticChild::children`).

Not carried yet: multiple selection in a table, columns the user resizes or reorders, a cell
that is a control (cells are decorative, as a list row's content is), rows of different
heights, and a header that is a menu.

## 26. Tabs (#1275)

`nk::TabView::new(key, name, tabs, selected, choose)` is a strip of tabs over the page of the
chosen one (`Adw.TabView` with its `Adw.TabBar`, `Gtk.Notebook`, `NSTabView`, SwiftUI's
`TabView`). Each `nk::Tab` has a key, a title, an optional `.icon(nd-name)` and a page:
`Tab::new(key, title, page)` for the one on show, `Tab::lazy(key, title)` for the rest. Below the
strip it is a `PageDeck` (§20) without the fade, so a hidden page keeps what the Kit holds of
it (a scroll position, a field's caret and undo) and a page whose tab is closed comes back new.
What a field says is the app's, as everywhere (§17): the app keeps each page's text.

- **The app holds the tabs.** Which tabs are open, in which order, and which shows are the
  app's; a press on a tab, or a key, reports `choose` with the tab's key in `Value::Text`, and
  the app shows it. A view whose `selected` is not one of its tabs is a programming error,
  reported loudly (it shows the first in a release build).
- **Closing is the app's too.** `.close(action, label)` gives every tab a close button that
  reports `action` with the tab's key, on release over it (a press that leaves it does
  nothing); `Tab::fixed()` is a tab without one. `label` is what a reader calls the button,
  before the title ("Close Music"): the app's text, so it is translated.
- **The tabs share the strip.** Every tab is as wide as the others, whatever its title (a long
  one is cut with an ellipsis), as `Adw.TabBar`'s `expand-tabs`. Heights, gaps, padding and the
  close button come from `toolkit/tokens/tabs.json`. The chosen tab is filled with the surface;
  the one under the pointer is tinted, or its close button while the pointer is on that.
- **Keys.** The tabs are one focus stop, the chosen one. Left and Right (Up, Down) choose the
  tab beside and stop at the ends, Home and End the first and the last, Ctrl+Page Up and
  Ctrl+Page Down the one before and after, Delete closes the chosen one. The keys pass the
  close buttons by, as GTK's: Delete is their way in.
- **What a reader sees.** A `PageTabList` named `name`, whose children are `PageTab`s with
  `selected` on the chosen one. Each closable tab holds a `Button` ("Close Music"). A reader
  activates a tab or a close button as any control. The page on show follows the strip.
- **Made of pieces (#1200).** Each tab is a control that attaches `Press` and is chosen on the
  press, the tabs are one `Membership::Strip` group, and each close button is a
  `pointer_only` control that attaches `Press`. The strip and each tab hold their controls for a
  reader.

Not carried yet: dragging a tab to reorder it or into another window, a tab's menu, pinned
tabs drawn narrow, a strip that scrolls when the tabs no longer fit, and an indicator (audio
playing, loading) on a tab. The overview of every tab is §30.

## 27. Tooltip (#1275)

`.tooltip(text)` on any node or component (`Node::tooltip`, `Widget::tooltip`) is a short
text it says of itself: `Gtk.Widget:tooltip-text`, AppKit's `toolTip`, SwiftUI's `.help`. It is
a property, not a piece in the tree, and an empty text is none.

- **When it shows.** In an `Window`, after the pointer rests on the node for the tokens'
  `delayMs`; at once on the next thing while one shows, or within `graceMs` after it closed.
  A press, a key or a scroll closes it, and it does not come back on that thing until the
  pointer goes to another. When the keyboard moves the focus (a focus ring shows) to a node
  that has one, or that lies in one that has one, it shows there too, unless the pointer is
  over something else. Never while a list is open or the window is not active.
- **Which.** The innermost node under the pointer that has one, enabled or not: a disabled
  control still says what it is, or why it is off. A control without one under a node that
  has one shows the node's.
- **A text that shows cut** says the whole of itself, with nothing asked of the app: a
  `Label` with `lines` that ended in an ellipsis, under the pointer or in the control the
  pointer or the focus is on. One that fits says nothing, since it already reads whole. So
  never give a control a tooltip that repeats its name. A tooltip of the control's own comes
  first, and a text of more than 200 characters is an excerpt, not a name: none.
- **What the pointer is on, said from outside.** A view that does not take the pointer (the
  overview's titles, over windows that are Hyalo's) names the thing with `ViewState::rest_on`.
- **What it looks like.** A passive popup (no grab: it never takes the pointer, the keyboard
  or a press) beside the node, below it and centred on it unless Hyalo flips it, on the panel's glass, or an
  opaque ground of its own without the glass. Its text is the Small type in the window's ink,
  wrapped past `maxWidth`. Measures and timing are `toolkit/tokens/tooltip.json`'s. Two looks
  (owner, 2026-12-06), one behaviour:
  - **Plain**, `.tooltip(text)`, the default: a rounded pane `gap` apart from the node, no
    pointer. For a field or a control whose tooltip is plainly its own.
  - **Pointing**, `.pointing_tooltip(text)`: a bubble with a pointer at the node (`bubble`),
    touching it. For a row of things that look alike, where the pointer says which one it
    names: the dock's icons, a toolbar of icon buttons. Without the glass it has no pointer
    (D5). The last of the two set wins.

  Neither is a popover: a tooltip never takes a click, a key or the focus, and says only
  text. What the user acts on inside a popup (a slider, a list, buttons) is a popover.
- **What a reader hears.** The tooltip is the node's description, as GTK's, unless the node
  has a description of its own or the tooltip says no more than its name.
- **Other surfaces.** A `ShellSurface` shows its view's: pass it each event
  (`tooltip_event`) and call `sync_tooltip` once a turn, as Apps does; a `Host` with several
  views has `tooltip_turn`, `sync_tooltip` and `tooltip_wait`, and `tooltip_view` says which
  of its views speaks, as the bar does for its row, its panels and the overview's titles. One that draws its things itself opens it with the same two pieces: `nk::shell::Tooltip` (the popup: `open`, `follow`, `sync`, `close`; it stands on
  the popup menus and popovers share, passive) and
  `nk::shell::TooltipTiming` (when), choosing the look in `open`. The dock's items use them, pointing
  (`apps/shell/DOCK.md`).

Not carried yet: tooltips on the buttons of a window's header (the frame's band); a tooltip with more than text (markup, a picture, a shortcut
drawn as keys); one that follows the pointer; and a long press that shows it on touch.


## 28. Popover (#1275)

A popover is a popup of controls the user acts on (`Gtk.Popover`, AppKit's `NSPopover`,
SwiftUI's `.popover`): a volume's slider and mute switch, a list of playlists to add a song
to, a few buttons. It points at what opened it, takes the pointer and the keyboard while it is
open, and closes on a press outside it, Escape, or the compositor. A tooltip only says
something and takes nothing (§27); a menu is a popover whose content is a list of commands
(§19).

- **In an app window.** `nk::PopoverButton::new(key, name, glyph, content)` is a button with
  a glyph (a menu button's look) whose popover holds `content`, the app's own nodes. A press
  or Enter opens it below the button, on the panel's glass with a pointer at it; the button
  again closes it. Its content is built with the page, so what the app's model holds shows in
  it at once; what its controls do reaches the app as activations, as the page's own do. It
  stays open while its controls are used; a choice that ends its work closes it with
  `Window::dismiss_popover()` (`Gtk.Popover.popdown`). Its button disabled or gone, it
  closes. It opens centred on the button; the pointer never enters a corner's arc.
- **A value edited in a popover.** `.label(text)` draws the button as a drop-down, the text
  and an arrow in a field, and tells a reader the text as its description: a date whose
  popover is a `Calendar`.
- **Size.** As wide as its content asks at its natural size, between `popover.json`'s
  `minWidth` and `maxWidth`, `padding` round it; as tall as its content at that width. A
  change in its content grows or shrinks it.
- **Keys.** Opened from the keyboard, its first control has the focus; Tab moves among its
  controls; Escape closes it, the focus back on its button. While it is open no tooltip shows.
- **What a reader hears.** Its button is expandable, and expanded while it is open. The
  popover is a panel named by the button's name, a child of the window, its controls inside
  it, each acted on as the page's are. Each popover opened takes reader ids after the last
  one's: the reader refuses an id given back to a node of another role (`nk_a11y::Snapshot`),
  and a second popover's button may sit where the first one's slider was.
- **The shared popup.** A popover and a menu open on one popup (`popover::Shell`): where it
  goes, its size with the pointer's room, the panel's glass by its short side or as a bubble
  pointing at its anchor, and without the glass an opaque ground of the menu's colour (D5).
  So the dock's menus and an app's popovers look and close alike. Its corner, ground and
  border are a menu's (`dropdown.json` `menu`).
- **Other surfaces.** A surface that is not an app window opens one itself:
  `nk::shell::Popover::open(window, name, content, placement, keys, first_id, look, text)`, then
  `event`, `set_content`, `follow`, `sync`, `semantics`, `reader` and `close`, as
  `nk::shell::PopupMenu`. `PopoverPlacement::widest` raises `maxWidth` for content that is wide by
  nature (the dock's window chooser, §31: as wide as its row of windows, the padding outside it); `None` keeps it.
  `sync` takes the surface's `Glyphs`, so pictures set on them (`Glyphs::set_pictures`) paint
  inside the popover.

Not carried yet: a popover opened by anything but its button (a press on a row, a point in a
drawing), and one on a side other than below in an app window.

## 29. Shortcut hint and shortcuts dialog (#1275)

**The hint.** `nk::ShortcutHint::new(key, accelerator)` draws the keys of a keyboard
shortcut, each on a keycap: `Gtk.ShortcutLabel`, a menu's key equivalent in AppKit. It is never
a control (no pointer, no Tab stop, no hover).

- **What it takes.** GTK's accelerator syntax, which an app ported from GTK already has:
  `<Control><Shift>n`, `<Primary>q`, `F1`, `<Alt>Left`. Shortcuts that do the same are
  separated by spaces and shown with a mark between them. Something that is not that syntax
  is shown as written, on one keycap, never dropped.
- **What it shows.** The modifiers first, always in one order (Super, Ctrl, Alt, Shift)
  whatever order they were written in, then the key: a letter as printed on the key, the
  arrows as arrows, `Page_Down` as "Page Down". A keycap is never narrower than it is tall.
  Measures and colours are `toolkit/tokens/shortcut.json`'s; its text is Caption.
- **What a reader hears.** One label for the whole hint, "Ctrl+Shift+N" (the arrows by their
  names), not one word per keycap. This is the drawings' `Component::label`, beside
  `Component::image`: a drawing in no control that says something is a label or an image, and
  its own texts are presentational.

**The dialog.** `nk::assemblies::ShortcutsDialog::new(sections).over(control, closed)`, returned from
`WindowModel::dialog` (in a program with a loop of its own, `.show(host, window, launcher, updates,
page)`), shows an app's shortcuts over its window (`Adw.ShortcutsDialog`): a search, then each
`nk::assemblies::ShortcutsSection` (a title, then a group of rows), each `nk::assemblies::Shortcut` a row with what it
does, an optional subtitle and its hint. It is the kit's dialog (§13), a window of its own.

- **The search** keeps the rows whose title or subtitle has every word typed, in any order and
  any case, and the sections that still have one; with none, it says so. The dialog keeps its
  height while it filters. Escape in the search clears it first, as GTK's.
- **Closing.** There is nothing to answer: Close, Escape or the window's close button end it.
- **Labels.** `ShortcutsDialogLabels` carries its strings, for the app to translate.

Not carried yet: the key names on the caps are English (an app cannot translate "Ctrl" or
"Page Down" yet); a shortcut that is a gesture rather than keys; and opening the dialog from the
app's own shortcut (the app binds Ctrl+? itself).

## 30. Tab overview and tab button (#1275)

`nk::assemblies::TabOverview::new(open, toggle, name).over(tab_view)` shows every tab of the view as a
card in a grid, in the view's place while `open` (`Adw.TabOverview`; Safari's and Firefox's tab
overview). Each card holds the tab's page as it was last seen, above its glyph and title, and a
close button when the tab closes. `nk::TabButton::new(key, name, count, action)` is the button
that opens it (`Adw.TabButton`): the number of tabs in a rounded square, `∞` past 99.

- **The app holds whether it is open.** The button reports `action`; the app opens the
  overview. A card chosen reports the view's `choose` with the tab's key, as the strip does,
  and the app shows the tab and closes the overview; Escape on a card reports `toggle` with
  `Value::Bool(false)`. `.new_tab(action, label)` puts a button over the grid; a new tab is the
  app's, as everywhere, and the app closes the overview when it opens one.
- **The picture is the Kit's.** `TabView` declares each group's source, visible page,
  picture identifiers and opening focus through `Component::previews`. The strip supplies
  the card size from its tokens. Before layout the window paints the top of a departing
  page once, from its previous source at the window's scale. It keeps the result under
  `components::thumbnail_id(view, tab)` apart from the app's pictures. Slashes and percent
  signs in either key are escaped. A page shorter than the card continues in its last row.
  An unseen tab shows its glyph (`nd-file` without one). A hidden page keeps its last
  picture until shown again and recaptured. Closing a tab or removing a group retires
  its pictures at the next layout.
- **The grid.** As many cards across as the view's width takes at the tokens' card width,
  each row sharing the room evenly so the cards line up in columns; the picture as wide as its
  card, from the page's top. The tab on show is ringed in the accent; the pointer tints a card,
  or its close button while the pointer is on that. Measures are `toolkit/tokens/tabs.json`'s (`cardWidth`,
  `thumbnailRatio`, `cardGap`, `cardPadding`, `cardGlyph`, and the counter's `counterSize`,
  `counterBorder`, `counterRadius`); the card's fill and ring are the picture grid's (§12.3).
- **The strip is out of the way.** While the overview is open the strip closes in a reveal and
  the overview takes the page's place at once, with no fade, so the focus can go straight to
  the card of the tab that was on show. Only a group that just opened supplies a target,
  computed after filtering its cards. A filtered-out card supplies none. If several groups
  open together, the previously focused group has priority, then tree order. The host checks
  that the target belongs to that group and can take focus in the new layout.
- **Search.** `.search(action, query, label, clear_label)` puts a search over the grid; the app
  hands back what is typed as `query`, and the grid keeps the tabs whose title has every word,
  in any order and case. With none, `.no_matches(text)` says so.
- **Keys.** Each card is a focus stop of one grid: the arrows walk across the rows and down the
  columns, Enter or Space chooses, Delete closes, Escape leaves.
- **What a reader sees.** A list named `name` of options, the tab on show `selected`; each
  closable card holds its close button, a control named "Close Music" that the keys pass by, as
  the strip's tabs hold theirs. The tab
  button is a button named `name`; its number is drawn, not read.

Not carried yet: the overview growing out of the tab that was on show and back into the chosen
one (it comes at once), a picture that follows a hidden page that keeps changing, pinned tabs
in a row of their own, dragging a card to reorder it, and the tab button's mark for a tab that
needs attention.

## 31. Window chooser (#1186)

`nk::shell::WindowChooser::new(key, name, action, windows, icon)` shows an app's windows, each its
picture over its title, to choose one: what the dock opens on an app with two or more windows
(App Exposé, GNOME Shell's window previews, the Windows taskbar's thumbnails), in a popover
pointing at the app (§28). It is a component like any other: a page can hold it (the
gallery's does).

- **The windows are the app's.** `nk::shell::WindowEntry::new(title, picture)` names each window and
  the identifier of its picture, set on the window (`Window::set_pictures`) or on the
  surface's glyphs (`Glyphs::set_pictures`). A window whose picture has not come yet has
  `None`, and shows the app's icon (`icon`, a picture identifier too) in the middle of its box
  at `iconShare` of its height; with no icon either, a quiet rounded box in the menu's border
  colour. A window without a title is named and captioned by the app's `name`.
- **The grid.** As many across as there are windows, up to `columns`, then it grows in rows,
  and scrolls when given less height than its rows need. Each tile is the picture's box
  (`pictureWidth` × `pictureHeight`), whole in it (the picture is fitted, never cropped), and
  the title under it on one line in the menu's font, `padding` round both. Measures are
  `toolkit/tokens/chooser.json`'s. `widgets::WindowChooser::width(tokens, n)` is the width of
  its first row, what the dock asks its popover for (`PopoverPlacement::widest`).
- **It is a menu of windows.** The tile under the pointer or the focus stands on the neutral
  plate the icon chooser's choice has (`plateColor`); that plate is the focus's mark, so there
  is no ring. Choosing window `n` (a click, Enter or Space, or a
  reader) reports `action` with `Value::Index(n)`.
- **Keys.** Each tile is a focus stop of one grid: the arrows walk across the rows and down the
  columns. In the dock, opened from the keyboard its first window has the focus; Escape closes
  it (§28).
- **What a reader sees.** A list box named by the app, of buttons named by the windows'
  titles.
- **Marked, then taken** (#1194). `.marking(chosen)` makes it mark its choice instead of
  taking it, for a dialog whose own button takes it: the share dialog's screens and windows.
  Choosing still reports `action` with `Value::Index(n)`; the app marks `n` by building it
  again with `chosen = Some(n)`. Then the menu's fill is the mark alone, so nothing else can
  look chosen: the tile under the pointer is ringed on its edge, inward (`hoverBorder` wide, in
  `hoverColor`, as a wallpaper tile's), and the focus has the kit's shared outline (§13.4).
  Seen in the share dialog (#1194): with the focus's fill, the first screen looked chosen
  while Share was still off. A reader hears a list box of options, the marked one
  `selected`. A view narrower than the row gets fewer columns, and `.columns(n)` asks for at
  most `n` across where the chooser sits in only part of the view.
  The page or dialog scrolls the whole group to reveal keyboard focus, so
  neighbouring lists share one viewport. The gallery's page shows one with a Share button.
- **On its way** (#669). `.pointing(n)` marks window `n` with the plate instead of the accent:
  a switcher's, whose choice moves with the keys and is taken when they are let go. The accent
  is only for a choice that stays.
- **In the dock.** `apps/shell/src/chooser.rs` holds the windows, their pictures (taken once,
  when it opens: owner, 2026-11-19) and the app's icon, and hands the chooser to an
  `nk::shell::Popover`; a window chosen focuses it. It draws nothing of its own.
- **In the share dialog.** `apps/shell/src/portal/share.rs`: two marking choosers, the
  screens and the windows xdg-desktop-portal-wlr offers, one choice across both, taken by
  Share.

### The icon chooser (#669)

`nk::shell::IconChooser::new(key, name, action, icons, chosen)` is a row of large icons, one of
them chosen: a switcher between applications. No name is written; a reader hears each icon's.
`nk::shell::IconEntry::new(name, picture)` names each and its picture's identifier.

- **The app keeps the choice** and builds it again with another `chosen`. Activating icon `n`
  reports `action` with `Value::Index(n)`.
- A choice that moves without the focus, as a switcher's does with the keys the compositor
  hands it, is said by the surface: the reader's root node takes it as its `announcement`.
- The chosen icon stands on a neutral plate, never the accent: an icon of that colour would
  disappear in it. Measures are `chooser.json`'s `icons`, the plate the window chooser's own.
- More icons than fit across go on in further rows, the arrows walking them.

### The desktop chooser (#1105)

`nk::shell::DesktopChooser::new(key, name, action, desktops, current, picture)` is a row of virtual
desktops, each its picture, `picture` large, over its name: the strip of the desktops' overview.
`nk::shell::DesktopEntry::new(name)` names each; `.detail(text)` is what a reader hears
after the name (how the desktop places its windows), `.picture(id)` gives its picture.

- **The app keeps the desktop on show** (`current`), on the choosers' neutral plate. Activating
  desktop `n` reports `action` with `Value::Index(n)`. A reader hears a list box, that one selected.
- **`.target(Some(n))`** rings desktop `n` in the accent: something carried over the row, a
  window, would be dropped there.
- **The pictures can be the compositor's.** With none given the row draws a quiet box, and
  `DesktopChooser::picture_key(key, n)` is the key whose `ViewState::rect` says where it is.
  `DesktopChooser::picture_size(tokens, desktops, output, room)` is each one's size: `chooser.json`'s
  `desktops.height` in the output's shape, less where the row would not fit.

Not carried yet: closing a window from its tile, a live picture (Hyalo drawing the real
windows, not captures), and the chooser growing out of the app's icon.

## 32. The notification card as a banner (#1186)

A card's `{id}/app` and `{id}/thumb` are slots its surface paints, unless the app gives them:
`.icon(name)`, a themed icon, and `.thumbnail_picture(id)`, a picture of the host's.

The banners are the notification centre's card, `nk::shell::NotificationCard`, with two setters for
what a banner is that a listed card is not:

- **`.actions_shown()`** shows the card's actions without opening it: a banner is the one place
  they can be pressed before it goes, so every action is a button of its own (no paging).
- **`.announced(alert)`** makes the card a notice a reader is told of when it appears: its pane
  carries an `nk::Notice` (`Pane::notice(name, description, alert)`), and the pane becomes a
  `Notification` node — an `Alert` when `alert`, for a critical one — named by the app and the
  title, described by the age and the body. A card in the centre's list is not announced: it
  stays a panel, or a reader would hear the whole history read out again.

`apps/shell/src/banner_view.rs` holds the stack: one pane per card, down the right under the
bar (left of the centre when it is open), only the cards taking the pointer. It draws nothing
of its own: the app icon and thumbnail are the slots the centre paints the same way
(`nc_view::paint_artwork`).

## 33. The window names (#1294)

The kit's window names say what each piece is, not who used it first (owner, 2026-12-06):

| Name | What it is | Was |
|---|---|---|
| `nk::Window` | The kit's ordinary window, for an app or a system dialog | `AppWindow` |
| `nk::WindowContent` | What a window shows: sidebar, content, title, back and forward | `Page` |
| `nk::assemblies::SidebarLayout`, `Window::with_layout` | Adds a sidebar over the page, with back and forward controls, to a window; `split` puts the two side by side | `Window::with_sidebar(SidebarLabels)` is a shortcut for constructing and installing the assembly |
| `nk::SidebarLabels` | The names of the sidebar's toggle and back and forward, for readers | `Labels` |
| `Window::fit_size`, `fit_height` | A window fitted to its content | `single_page_size`, `single_page_height` |
| `nk::run_window`, `WindowModel`, `WindowOptions` | The loop that runs a window from an app's model | `run_single_page`, `SinglePage…` |
| `nk::ActivationRequest` | A request to hand focus to another app (an xdg-activation token) | `AppActivation` |
| `nk::shell::WindowEntry` | Someone else's window as the dock's chooser shows it | `ChooserWindow` |
| `nk::Shape`, `nk::ProgressBar`, `nk::shell::CountBadge`, `nk::ControlArea` | Pieces over an app's own drawing (§34) | `nk::assemblies::DockMark`, `DockCount`, `DockItem` |
| `nk_wayland::Surface` | The Wayland surface under a window, a layer surface or a lock surface; not for apps | `nk_wayland::Window`, then `Toplevel` (#1295) |

## 34. Pieces over a drawing: shapes, progress, counts and control areas (#1296)

Basic pieces for an app that paints its own picture (a dock's icons, a map, a chart) and needs
the kit's marks on it and the kit's controls over it. Each fills the rectangle it is placed in
with `Overlay::layer_in`, off the pixel grid if it must glide. The first four are drawings,
never controls, so a reader hears none of them; the control they belong to says what they mean.

- `nk::Shape::Fill`: filled and rounded (a dot that says something runs, a drop's highlight).
- `nk::Shape::Ring`: a ring just inside its rectangle (the focus, where the control under it
  draws none of its own).
- `nk::Shape::Line`: one device pixel across its rectangle, handed from one pixel to the next
  (`nk::shell::hand_over`) as it moves rather than split across two, which reads as a blurred line.
- `nk::ProgressBar::over_picture(ink)` (GTK's `.osd`): the progress bar of §35 drawn over a
  picture, with a dark rim and a faint track so it reads on anything.
- `nk::shell::CountBadge` (SwiftUI's `.badge(n)`): how many wait, a pill in `--nidara-danger`
  (`Look::danger`) with the figure in the primary ink. Not `nk::Badge`, which states a fact.
- `nk::ControlArea`: a control with no look, placed over what the drawing shows, so the keyboard
  and a reader reach it. A button heard by its name with its state as the description, or with a
  `range` (`nk::ControlRange`) an adjuster heard as a slider. It paints nothing, lets the pointer
  through to the app's drawing, and draws no focus ring of the kit's (the app draws one, as
  `Shape::Ring`). Enter and a reader's activation report its action; a value a reader sets
  arrives as `SetValue` on its id.

The dock (`apps/shell/src/dock.rs`) is not a kit piece: it is the shell's, built from these and
`nk::Image` pictures (owner, 2026-12-11: the public kit is for making apps). Its geometry,
magnification, bounce, auto-hide, drags and drops are its own.

**A popup an item opened is the item's (#1296 step 3c).** The dock opens its menus and window
chooser itself, where its geometry says, and gives them to the host with `Host::hold_for`
naming the item's control: while one is open the item is heard expanded (never "collapsed" at
rest, since every item has a menu) and `Host::place_held` puts the popup's rows under it in the
reader's tree; closed, the item is no longer expanded and, when it was opened from the keyboard,
the focus is back on it. `Host::hold` is left for a popup that belongs to no control (the bar's
system and tray menus, the dock's menu opened on its empty part).

The dock (`apps/shell/src/dock.rs`) builds its strip from these and `nk::Image` pictures, one
`layer_in` each where its geometry puts them, and the kit lays it out and paints it. Its reader
tree is the strip view's `semantics`, published with `Host::publish`; the roving focus is the
view's focus. A frame that comes at the size asked for before a resize shows the strip as it was
laid out at that size, never a blank one.

## 35. Separator, level bar and link (#1370)

Three level 2 widgets the catalogue listed as missing. Each one is said to a reader by a role
of its own, which the kit had not offered before: separator, level bar and link.

`nk::Separator::new(key)` is a line across what holds it, between two things one under the
other; `nk::Separator::vertical(key)` is a line down, between two beside each other
(`Gtk.Separator`, SwiftUI's `Divider`).

- **It is the kit's one line.** Its body is the rule a list draws between its rows and a menu
  between its sections (`list.separator`): one device pixel in `--nidara-border`, and over
  glass in `--nidara-surface`, because that grey is lost on glass. Every line in
  a window is the same, and none has tokens of its own.
- **It spans what holds it** and takes no room around itself: the app gives a margin or a
  stack's gap.
- **A reader hears a separator.** A drawn component says so through `Component::role`, for a
  drawing that is neither an image nor a label.

`nk::LevelBar::new(key, value)` is a level within a range that the app measures: a battery, a
signal, a disk, a password's strength (`Gtk.LevelBar`, `NSLevelIndicator`, SwiftUI's `Gauge`).

- **Read only.** It has no pointer, no Tab stop and no action. What changes it is the thing it
  measures. A reader hears a level bar with its value: `min`, `max` and `current`, and as text
  its share in percent, or `.value_text(text)` ("40 of 100 GB"). `.name(text)` names it when no
  label beside it does. A value set from outside is refused.
- **`.range(min, max)`**, 0 to 1 by default.
- **Marks run one way.** `.low(warning, critical)`: low is bad (a battery), so at or below
  `warning` the fill is the warning colour and at or below `critical` the critical one.
  `.high(warning, critical)`: high is bad (a disk), the same at or above. This is
  `NSLevelIndicator`'s warning and critical values; GTK's named offsets say the same thing less
  plainly.
- **Its look is tokens** (`status.json` `level`): a bar `thickness` px tall and at least
  `minWidth` wide, rounded; the fill in the text colour over a track in the border colour, as
  the spinner (content, never the accent); `--nidara-warning` and `--nidara-danger` past the
  marks. A sliver of fill keeps its rounded ends.

`nk::LevelRing::new(key, value, size)` is the same level round, for where a bar does not fit (a
tile, a dashboard; SwiftUI's circular `Gauge`). `value` is 0 to 1. `.label(text)` is drawn in the
middle and never read; the marks, `.name` and `.value_text` are the level bar's, and so is what a
reader hears. Its stroke, track and text are shares of its side (`status.json` `level.ring`).

`nk::BatteryIcon::new(key, charge, size)` is the battery's glyph, filled in proportion to its
charge: `.charging(true)` fills it in the success colour, at 15 % and below it is in the danger
one. It is a picture, silent to a reader: the control or the label it sits in says the charge.
Never draw a battery by hand: the bar, the tile and the detail page show this one.

`nk::ProgressBar::new(key, share)` (`Gtk.ProgressBar`) is how far a task has come: in a page,
the same bar with the accent as its fill, heard as a progress bar with its percent (or
`.value_text(text)`). `.over_picture(ink)` is that bar over an icon or a photograph (§34).

`nk::Link::new(key, label, uri)` is text that goes to an address (`Gtk.LinkButton`,
SwiftUI's `Link`).

- **Its host opens it.** Activated (a press, Enter, Space or a reader), it asks its host
  (`HostRequest::OpenUri`) and the host hands the address to the desktop's `OpenURI` portal
  (`nk_platform::open_uri`) on a thread of its own, so the interface never waits for the bus. The
  portal picks the app and may ask the person, so a sandboxed app opens links the same way. A
  file of the person's goes the same way with `open_uri::open_file(path)`, off the window's thread. Only
  an absolute address (`https:`, `mailto:`…) is opened. A lock surface opens none.
- **`.action(name)`: the app takes it.** For an address inside the app, activating reports
  `name` with the address as its value, and the host opens nothing (GTK's `activate-link`
  returning true).
- **A reader hears a link**, by its label, with its address as the `uri` attribute.
- **Its look** (`button.json` `link`): its text in the primary ink, underlined `underline` px
  thick, `underlineGap` px under the first line's baseline (`TextCache::baseline`); the button's
  hover and pressed tones fill the room around the text (`paddingX`, `paddingY`), with the `sm`
  corner its focus ring also takes.

Not carried yet: a link inside running text (`Gtk.Label`'s markup links), a visited state, a
level bar in discrete blocks (`Gtk.LevelBar`'s discrete mode), and a separator with a title.
The link's colour is the primary ink, not the accent, which marks selection; whether links take
the accent, as GTK and AppKit draw them, is the owner's decision.

## 36. Number field, inline feedback and About (#1370)

Three more of the catalogue's missing pieces: two level 2 widgets and a level 3 assembly.

`nk::NumberField::new(key, name, changed, value)` is a number in a range, typed or stepped
(`Gtk.SpinButton`, `NSTextField` with an `NSStepper`, SwiftUI's `Stepper`).

- **One field, one Tab stop.** Its input is the kit's text field in a number mode
  (`EditableField::number`, a `NumberSpec`): it takes a sign, digits and one mark, and refuses
  anything else, pasted or composed. Either `,` or `.` is typed; it shows the person's own
  (`nk::strings::decimal_mark()`, the system's `LC_NUMERIC`). Up and Down step it, Page Up and Page Down by ten steps,
  Ctrl+Home and Ctrl+End go to its ends. Its − and + sit inside the field, like a search
  field's clear button: the pointer's, not Tab stops (`pointer_only`), and the one at an end is
  disabled.
- **`.range(min, max)`, `.step(step)`, `.digits(n)`**: 0 to 100 by 1 with no decimals by default.
- **It is as wide as the numbers of its range**, or `.width(px)`.
- **Tab selects what a one-line field holds** (`Component::arrive`), here as in `Entry` and
  `PasswordEntry`, and so does a dialog that opens on it: what is typed takes its place.
- **Every number is reported at once,** as a `Value::Number` clamped to the range, under
  `changed`, by the key `"{key}/input"`. Text that is no number ("", "-") is never reported.
  Typing below the minimum reports the minimum and leaves the typed text alone, so "1" can
  become "15" above a minimum of 5: the app's echo of 5 is recognised as its own. Leaving the
  field shows the last number reported again. The field does not commit on Enter or on leaving,
  as GTK's does: the app always holds the last good number.
- **A reader hears one spin button** with its text and its value (`min`, `max`, `current`,
  `step`) and may set it; its − and + are buttons named by `.step_names(decrease, increase)`,
  the app's own words ("Decrease" and "Increase" until then).
- **Its glyphs** are `search.json`'s `decreaseIcon` and `increaseIcon` (`nd-value-decrease`,
  `nd-value-increase`), with the field's round wash on hover.

`nk::InlineFeedback::{info, warning, error}(key, text)` is a short message next to what it
is about (`Gtk.Label` with `.error` and a described-by relation; AppKit's inline validation text).

- **Its kind is its colour**: a note dim with the information glyph, a warning in
  `--nidara-warning`, an error in `--nidara-danger`, both with the warning glyph. Glyph and words
  take the colour (`Ink::Warning`, `Ink::Danger`). Its words wrap, to `feedback.lines` lines.
- **`.for_field(key)`** ties it to its field's control: a reader hears the field described by
  it (AT-SPI `DescribedBy` and `DescriptionFor`, `nk_a11y::Relation`), and invalid while the
  message is an error (`Component::describes`).
- **An error is an alert**, read out as soon as it appears. The app shows it while the problem
  holds and drops it when it is fixed; the kit never decides what is wrong.
- **Its look is tokens** (`status.json` `feedback`): the glyph's size and gap, the most lines,
  the two glyphs.

`nk::assemblies::About::new(name)` is an app's About (`Gtk.AboutDialog`, AppKit's standard About
panel).

- **What it shows**, all but the name optional: `.icon`, `.version`, `.description`, a
  `.website(label, uri)` (an `nk::Link`), groups of facts (`.details`, a line between groups,
  every name in one shared column, values wrapping beside it, an empty value shown as `unknown`),
  `.copyright`, `.license`, and one `.action(label, action)` more ("More Information…").
- **Two ways to show it.** `.content(look)` is a window of its own's content, for
  `nk::run_window`, with the action as a button in it: Nidara's own About (`nidara-about`) is
  built this way. `.over(control, closed)` is a dialog over the app's window, returned from
  `WindowModel::dialog` (`.show` in a program with a loop of its own), with the
  action as a response beside Close, ending it with `DialogAnswer::Button(action)`.
- **Its words** are `AboutLabels` (title, close, unknown).

Not carried yet: a number field's input-method purpose (the field asks for ordinary text), a
locale's decimal comma, wrapping round at an end (`Gtk.SpinButton`'s `wrap`), a number shown as
something else (a time, a month); inline feedback beside a field instead of under it; an About's
credits and full licence pages (`Gtk.AboutDialog`'s Credits and Legal).

## 37. Split view, action bar, flow box and combo box (#1370)

Four more of the catalogue's missing pieces, all level 2, and two things level 1 gained for
them: a stack a reader hears as something (`Stack::region`) and a row that wraps
(`Stack::wrap`).

**Level 1.** `Node::region(role, name)` makes a stack a node of the reader's tree: a tool bar,
a split pane or a group (`RegionRole`), named; what it holds is heard inside it. Without it a
stack is only layout, as before. `Node::wrap(line_gap)` on a row puts each child at its natural
width, no wider than the row, and starts a new line `line_gap` below the last when the next
one would pass the row's end (`Gtk.FlowBox`'s lines). A wrapping row needs only its widest
child's width; it is as tall as its lines. Each child sits on its line by its own alignment
down, the row's by default. `layout.rs` measures the lines once (`Measure::flow`) and places
from them, like every other stack.

`nk::Paned::new(key, name, action, start, end)` is two panes and a divider between them
(`Gtk.Paned`, `NSSplitView`, SwiftUI's `HSplitView`); `.vertical()` puts one above the other.

- **The start pane's length is the app's**, as a slider's value is: `.position(px)` (240 until
  then). The divider reports each new length under `action` as a `Value::Number`, by the key
  `"{key}/divider"`, while it is dragged (as a live slider does) and once more when it is let
  go; the app keeps it and builds again. The end pane takes the rest.
- **The divider** is `structure.paned.handle` px across, all of it the pointer's, with the
  kit's one line down its middle (the rule a list draws); the line takes
  `structure.paned.active` while the pointer is on it, it is held, or it has the focus. A press
  leaves it where it is: the track it is dragged on is the split view itself (`Drag::track`).
- **Neither pane goes under its least**, `.min(start, end)` or `structure.paned.minPane`.
- **It is a Tab stop.** The arrows move it `structure.paned.step` px from where it is, Page Up
  and Page Down `pageSteps` steps, Home and End to the ends.
- **A reader hears a split pane** named `name` holding both panes and a separator with the
  length as its value, which it may set (GTK's paned handle).

`nk::ActionBar::new(key, name)` is a row of commands along the edge of a view (`Gtk.ActionBar`,
a bottom `NSToolbar`, SwiftUI's `.toolbar` at `.bottomBar`).

- `.start(node)`, `.center(node)` and `.end(node)` add commands; `end` packs from the end, the
  last given outermost, as `pack_end`. The middle is the bar's middle, not that of the room the
  other two leave. When space is tight it shifts just enough to clear the ends.
- Its line, the kit's one line, runs along the edge it borders: above it, or under it with
  `.top()`. Its padding and gap are `structure.actionBar`'s spacing steps.
- It only places what it holds: each command keeps its focus and reader node, under a **tool
  bar** named `name`.

`nk::FlowBox::new(key, children)` is children that go on to a new line when the row is full
(`Gtk.FlowBox`, a flow `NSCollectionView`, a SwiftUI flow `Layout`): tags, filters, chips. It is a
wrapping row with `structure.flow`'s gaps (`.gap`, `.line_gap` for others). With `.name(text)` a
reader hears its children inside a **group**; without, it says nothing of itself.

`nk::ComboBox::new(key, name, changed, text, options)` is a text field that also offers texts to
choose from (GTK's combo box with an entry, `NSComboBox`, SwiftUI's `TextField` with
suggestions).

- **One field, one Tab stop.** Its input is the kit's text field in an options mode
  (`EditableField::options`): anything may be typed. Down, or its arrow (the drop-down's glyph,
  `pointer_only`, inside the field like a search field's clear button), opens the list of
  `options`: the list a drop-down opens (`dropdown::options_list`), with the one it holds
  marked. A choice becomes its text.
- **Every text is reported**, typed or chosen, under `changed` as a `Value::Text`, by the key
  `"{key}/input"`.
- **A reader hears a text input that opens** (`expandable`, `expanded` while the list is up),
  its offers as options, the one it holds selected; its arrow is a button named by
  `.open_name` ("Show Options" until then).

Not carried yet: the pointer's resize shape over a divider (the kit sets only the arrow pointer
today); a pane that collapses or a divider with more than two panes (`NSSplitView`'s); shrinking
the start pane when the window is narrower than its length (the end pane gives way first); a
flow box whose children are chosen (`Gtk.FlowBox`'s selection; `nk::PictureGrid` is the
selectable grid); a combo box that filters its list as one types, or completes inline
(`Gtk.EntryCompletion`); its list leaving the keyboard in the field while it is open.

Modeless companions are covered in §40. Independent document lifetimes remain part of #1187.

## 38. Calendar (#1370)

`nk::Calendar::new(key, changed, date)` is a level 2 single-date picker
(Gtk.Calendar, the graphical NSDatePicker, SwiftUI's graphical DatePicker). Supply
an `nk::calendar::Date` and rebuild with the ISO date in `Value::Text`. The app
owns the selection. Moving to a different month selects the same day or that
month's last day. Month buttons stop at the date type's limits.

Use `.weekdays(first, labels)` with `nk::calendar::Weekday` and seven names in
display order. Monday comes first by default. Localise the month title and both
month buttons with `.heading(title, previous, next)` on each rebuild. The optional
`.today(date, name)` marks the local day in bold and names it for readers.
The app supplies the day so that a change of time zone or midnight can update it.

The month buttons are arrows named, and explained by a tooltip, with `previous` and `next`.
A day is a square of a button's height: the calendar is as wide as its days and starts at its
place's leading edge, never stretched (a `TimeField` likewise), so it also fits a popover. Days are
plain numbers: only the chosen one is filled, and another one while the pointer is on it.
The month is a named group. Each valid day is a radio button named by its full
date. Blank cells have no action. Tab visits the two month buttons and the selection.
Left and Right move one day, Up and Down one week, Page Up and Page Down one month,
Home and End to the month's ends. The selected day keeps its focus key across
rebuilds. Standard Press handles click, Enter and Space. See the Time field gallery
page.

`nk::Calendar::month(key, action, date)` is the month of `date` to look at, with nothing to
choose. Its days are numbers a reader reads as text, today's is filled, and only the month
buttons act: they report a day of the month asked for, and the owner rebuilds with it.
`.today_button(label)` adds one that goes back to today; the title then leads the row. Every
week is as tall and every month takes six, so nothing under it moves. Give it its place's
width with `.across(Align::Stretch)`. The notification centre's is this one.

## 39. Plain text documents (#1428, step 1)

`nk::TextView::new(key, name, changed, text)` is a level 2 widget for one plain
document (Gtk.TextView, NSTextView in plain mode, SwiftUI TextEditor). The gallery
shows it on **Text editor**. It uses the entry palette and a medium corner for
the border and focus outline. Its default minimum height is four field heights.

```rust,ignore
nk::TextView::new("note/body", "Note", "note-edit", &model.note)
    .height(240.)
    .into()
```

- Apply the returned `Value::Text` before rebuilding. An echo retains the selection,
  composition, scroll and undo stack. A replacement starts fresh. Give each
  document its own key even if two documents have identical text.
- Enter inserts a line even in a dialog. Tab leaves the editor. Up and Down
  move by visual line, Home and End reach its edges, Page Up and Page Down
  move by a viewport with one overlapping line. Ctrl+Up and Ctrl+Down move
  between paragraphs. Ctrl+Home and Ctrl+End reach the document ends. Shift
  extends selection. Drag selects and a double press selects a word.
- Clipboard requests use the host's revision-bound targets. Cutting waits
  for acceptance. Model input, paste, reader edits and IME commits use LF
  internally, keep tabs and remove NUL.
- A component's `scroll` gets logical pixels before its enclosing scroll
  region. Consume a wheel event only when the inner viewport moved.
  Editing reveals the caret. A model echo preserves manual scrolling.
- The editor requests wrapped shaping even for a single long word. It paints
  visible glyph runs. IME and the reader use the same scrolled origin.
  Readers get AT-SPI Text, MultiLine and EditableText, with visual line ranges
  and committed text. During composition they get committed paragraphs without
  transient geometry. A password always uses PasswordEntry.
- This is for notes. Each edit still shapes the document and returns its
  full string. Rich text, attachments, document storage and general MIME
  negotiation are separate work.

## 40. Auxiliary windows (#1370)

Keep one `nk::AuxiliaryWindow::default()` per inspector or palette in the owner model.
Both windows receive input and run their own `WindowModel`. The app decides what they
share. The gallery [page inspector](gallery/src/inspector.rs) follows the owner's
current page and keeps its own details toggle.

Inside `WindowModel::activate`, pass the action's `&mut nk::ActivationRequest` to
`self.inspector.present(request, "Inspector", (420, 300), Inspector::default)`.
The factory crosses threads and builds the model on the child's thread. Repeating
the action requests focus for the existing window subject to compositor policy.
A host driving a surface directly can use `open` and forward a fresh activation
token to `activate` when `open` returns `Ok(false)`.

Collect `Some(result)` from `self.inspector.poll()` in the owner's `poll` to report
asynchronous startup failures or completion. Escape, the window close button and
`request_close()` all go through the child's cancellable `close_requested`.
Dropping the handle or destroying the owner ends the companion unconditionally.
Keep unsaved work in the owner and resolve it before accepting the owner's close.

The child inherits the app ID, uses a separate Wayland connection and imports
the parent's xdg-foreign-v2 handle before mapping. Missing protocol support or a
rejected import fails the launch. The child never requests a modal hint.
Use `NK_GALLERY_AUXILIARY=1 toolkit/gallery/check-headless.sh` for the two-scale
reader and focus check. The private close harness also keeps the process and handle
alive after owner teardown to detect an orphaned child.

## 41. Application menu bar (#1370)

`nk::menu::Model` describes one window's commands independently of their
presentation. `nk::PopoverMenuBar` is an alias for this model. Return it from `WindowModel::menu_bar`
or call `Window::set_menu_bar` on a custom host. Headings wrap below the title
band and stay in place as the page scrolls. A window without a bar keeps its
existing layout. Pass `None` to remove it.

```rust
fn menu_bar(&self) -> Option<nk::menu::Model> {
    Some(nk::menu::Model::new("Commands")
        .menu("file", "_File", vec![
            nk::menu::Item::action("new", "New", "new-document"),
            nk::menu::Item::separator("separator"),
            nk::menu::Item::action("save", "Save", "save").enabled(self.dirty),
        ]))
}
```

Use stable heading keys unique in the window and unique row keys within each menu.
The model handles the chosen row's original key and action and supplies the next
check or radio state. Changing the menu model dismisses an obsolete popup.

A second presenter can retain `Window::menu_snapshot()` locally. Serialize only
`snapshot.model()`, which omits private action names and contains no widgets.
Associate each published revision with its original snapshot. On a reply, pass
that snapshot and the heading and row keys to `Window::resolve_menu_command`.
Using a fresh snapshot at reply time would defeat stale selection detection.
The window rejects unknown keys, disabled items, separators and selections from
another window or a replaced model. Equal rebuilds retain the same revision.

This API defines no wire protocol. A future global menu must confirm presentation
for the specific window before hiding its local bar and restore it on disconnect.

Use an underscore to mark a heading mnemonic and two for a literal underscore.
F10 opens the first heading. Alt and its mnemonic open a heading directly.
Left and Right wrap across headings, and moving the pointer across them switches
the open menu. The popup provides Up, Down, Home, End, Enter, Space and Escape.
Tab leaves the menu. Choosing or dismissing restores the previous focus when
that control is still present. An outside press dismisses without activating
the underlying control.

The window publishes one AT-SPI menu bar with expandable menus. The active
heading owns the popup's items. The gallery's Menu page exercises actions,
disabled rows, checks and radio choices. Run
`NK_GALLERY_MENU_BAR=1 toolkit/gallery/check-headless.sh` for the focused check.

### Context menu

The secondary button, the Menu key and Shift+F10 open the menu of one thing. An app returns its
commands from `WindowModel::context_menu(on)`, as `nk::menu::Item`s; the one chosen arrives at
`activate`, as a button's. A host without a `WindowModel` reads `Window::context_asked` after each
event and answers with `Window::show_context_menu`. No commands, no menu.

- `on` is the key of the innermost control under the pointer, or of the control with the keyboard.
  A list answers for its rows. On the page where there is no control it is empty.
- The press first reaches the control through `Component::context`: a list picks the row there,
  keeps what is picked when the row is part of it, and empties a selection of several where no row
  is. `activate` hears that before `context_menu` is asked, so the menu is always about what is
  chosen now.
- It is a `PopupMenu` at the pointer, or at the focused row from the keyboard. The host owns its
  grab, its keys and its reader's tree, as it does the menu bar's.
- The secondary button never presses a control, and the middle button does nothing.
- A command only a context menu has is hard to find: offer it in a menu button or the menu bar
  too, and give it a shortcut.
- `Story::choose_in_menu(key, label)` presses the button on a control and chooses; an empty key is
  the page.

### Drag and drop

`nk::drag`. The window finds what the pointer took hold of and what it is over, draws both and
scrolls near an edge; the model answers three questions:

| `WindowModel` | Is asked | Returns |
|---|---|---|
| `drag(from)` | the pointer pulled `from` 6 px away with the button held | `Carried`: its data in each type (`offer`), the words and icon that go with the pointer, `movable` when it may leave |
| `drop_over(on, over)` | what is dragged goes to something else, or Control changes | `Take::copy` or `Take::moving` with the type to read, or None: not here |
| `dropped(on, what)` | it was let go there | whether the page changes |

- `from` and `on` are what a press there reports: the control's key, action and value. A list's row
  is the list's key and the row's index; the list where it has no row has no value; the page where
  there is no control is an empty key. Over the header, only its own controls count.
- A press on one of several chosen rows keeps them all until the release, so they are dragged
  together. `activate` hears the press before `drag` is asked.
- `over.data` is what this window itself carries. What comes from another window or app says its
  types (`offers`) and is read only once dropped: decide again in `dropped`.
- What is not `movable` arrives as a copy, whatever was asked. Whoever takes it does the moving.
- The control that would take it wears the accent, a list only on its row. The pointer shows a
  copy with a plus.
- Drags of text inside a field, and those a component handles itself (a slider, tabs), are not
  these.
- Files go as `nk::files::URI_LIST`: `uri_list` writes it and `uri_paths` reads it.
- `Story::drag(from, to, copy)` does it in a test. A host without a `WindowModel` answers
  `drag_asked`, `drop_asked` and `take_dropped` of its `Window` after each event and each `idle`.
- Dragging has no keys: offer the same with commands (cut and paste, a menu).

### The clipboard, for more than text

A field copies and pastes its text by itself. What a page copies that is not text goes through
`nk::ActivationRequest`, in `WindowModel::activate`:

- `try_copy_data(offers)` copies it in each type another app may ask for. With none, the clipboard
  is left empty: what was cut has been pasted.
- `paste(types)` reads the first of those types the clipboard has, and `WindowModel::pasted` is
  told once what came, or None.
- `WindowModel::clipboard_changed(types)` says what there is to paste, so that a Paste button or
  menu row is enabled only when there is something. The app's own copies are told too: add a type
  of your own to know them.
- Files go as `nk::files::COPIED_FILES` (`copied_files`, `copied_paths`), which says whether they
  were cut, and as `URI_LIST`.
- In a test, `Story::copied_elsewhere(offers)` is another app copying, and `Story::clipboard(mime)`
  what this one copied.

## 42. Constraint layout (#1079)

Use `nk::ConstraintLayout` when a child's position or size follows the measured
edge of a sibling. For example, reserve both ends of a toolbar for buttons and
wrap the title in the remaining space. Each `Item` takes a child, its horizontal
rule and its vertical rule. References use the child's own key.

```rust
use nk::constraint::{Item, Rule::*};

let toolbar = nk::ConstraintLayout::new("tools", vec![
    Item::new(nk::Button::new("back", "Back", "back"), Start, Center),
    Item::new(nk::Label::new("title", title, nk::TypeStyle::BODY).wrap(),
        Between("back".into(), "save".into(), nk::Space::S3), Center),
    Item::new(nk::Button::new("save", "Save", "save"), End, Center),
])?;
```

- `Start` (left or top), `End` and `Center` place a natural size inside the
  parent. `Fill` takes the entire axis.
- `Before` and `After` leave a spacing token between siblings. `AlignStart`,
  `AlignEnd` and `CenterOn` line up the corresponding points.
- `Match` copies both edges on that axis. `Between` fills the interval from
  one sibling's end to the other's start with the same gap at each end.
  Rules apply to margin boxes. Avoid fixed widths on text that should wrap.

References may point forward. Each axis is checked independently during
construction and deserialization. Empty or duplicate child keys, missing
targets, cycles, identical bounds and requests for space beyond a pinned
parent edge return an error. Each axis has one rule per child. There are no
priorities or automatic collision avoidance. If the assigned space runs out,
edges are clipped to the allocation and an inverted interval collapses to zero.
Use an adaptive alternative if controls must move to another row.

The kit fits text at the resolved width before calculating height. The layout
adds no reader stop. Paint, Tab and reader traversal follow declaration order.
Run `NK_GALLERY_CONSTRAINTS=1 toolkit/gallery/check-headless.sh` for the
interactive title example at both scales.

## 43. Map

`nk::Map::new(key, name, action, shapes, labels)` (level 2; `Shumate.SimpleMap`, `MKMapView`,
SwiftUI's `Map`): areas drawn from their outlines, moved and zoomed in place, one of them chosen
with a click. Offline and without tiles. The gallery's Map page shows it.

- **The outlines are data.** `nk::MapShapes` holds them, shared: a rebuilt view never copies
  them. A `MapShape` is one piece of land with its holes, in degrees, of an `area` the app knows
  by an identifier. `nk-world` (`nk_world::countries()`) has the countries by ISO 3166 code, from
  Natural Earth's public domain 1:50m. It is a crate of its own, which `nidara-kit` does not
  re-export: the outlines are a megabyte, for the apps that show a map to add. An app can bring
  other outlines (a building, a region).
- **What the app says**, each time it builds the view: the areas' `.names()` in the person's
  language, the `.selected()` one, the `.markers()`, and where to `.look_at(view, request)`.
  `MapView` is a place and a zoom in times the whole world's size, so it does not depend on the
  map's own size.
- **What the map keeps**: where it looks once the person moves it. It glides to a new
  `look_at`, and back to the same one when `request` changes. No timer or event queue in the app.
  `.back(text, name)` gives the person that way back: a button in the lower corner saying what
  is chosen. The names keep clear of it, as they do of the other buttons, so an app never lays a
  control of its own over the map.
- **Choosing** reports the action with a `MapPlace` (`value.as_custom::<nk::MapPlace>()`): the area, and the longitude and
  latitude of the click, for an app that tells apart two places of one area. The sea reports
  nothing. `MapShapes::mainland(longitude, latitude)` says whether that is the area's largest
  piece, for an app that answers differently on its islands. An island smaller than ten pixels is taken from beside it.
- **Pointer.** A drag past three pixels moves it; the wheel zooms round the pointer and, at
  either end of the zoom, scrolls the page again.
- **Keyboard.** One Tab stop. The arrows move it, + and − zoom, Home shows the whole world, End goes
  back to `look_at` (with `.back()`), and Enter chooses what is under the cross, which shows at the middle while the keyboard has it.
- **Readers** hear an image that takes the focus, described by the app's `.description()` and,
  focused, by the name of the area under the cross; and the three buttons, named by
  `MapLabels`. A map is not the only way to choose: give the same choice in a list too.
- **Names** are written the largest area first, at the middle of the area's widest part (found
  from the outline: the centre of the bounds can be at sea), only where they fit, meet no other
  and do not lie over a neighbour. The pointed area is named in the corner.
- **Colours and measures** are `toolkit/tokens/map.json`. The buttons are glass over the map
  (`.over_content()`, GLASS.md); the names lie on a plate the map paints.
- A component that moves by itself uses `Input::now` and `Input::reduced` from `arrange`, and
  asks for the next step with `effects.redraw`.

## 44. Capacity bar

`nk::CapacityBar::new(key, name, parts)` (level 2): what something finite is divided into, in
order, such as a disk's partitions. `nk::LevelBar` is one level in a range; this is several parts
of a whole. Read only. The gallery shows it under Waiting and levels.

- **A part** is `CapacityPart::new(name, amount, ink)` with an optional `.detail("120 GB")`. The
  amounts share one unit, any; the whole is their sum, so room nobody uses is a part too.
- **Its ink says what it is**, not a colour: `Accent` for the one this is about, `Neutral` for
  the others in use, `Warning`, `Danger`, `Success`, and `Free`, which is hatched.
- **A tiny part stays visible**: none is drawn under `capacity.minPart`, and the rest give up
  that room in proportion. The bar is therefore not a ruler; the details carry the numbers.
- `.legend()` names each part under the bar beside its dot, but one marked
  `CapacityPart::unlisted()`, which is only drawn and said. An app with a table of its own uses
  `CapacityBar::dot(key, ink)` in its rows. `.thickness(px)` fits it to its place.
- **A reader** hears one image, its name and every part in words, legend or not.

## 45. Avatar

`nk::Avatar::new(key, name, size)` (level 2, `Adw.Avatar`) is a person. With
`.picture(Some(id))` it is their picture cut to a circle. Without one it is the first letters
of the first and last words of the name, white on a disc: the colour is one of the palette's
accents, chosen by the name (the same in every program) and darkened until white reads on it
(`nk_platform::colors::under_white`). An empty name shows the default glyph on a neutral disc.
`.mark(true)` puts a dot on its lower right. Pass `None` for a person who has no picture, never
an identifier the surface was not given. Decoration to a reader: the name beside it says who.
Text over a fill of its own uses `Ink::OnColor`, white in either mode.

## 46. The live inspector

A program built with `--features visual-inspector` and started through
`scripts/dev/inspect-live [gallery|installer|settings]` can be inspected in the person's own
session. F12 turns pointing on: the control under the pointer is outlined and a click chooses
it instead of activating it. A panel at the window's corner then takes the note: Enter saves it,
Escape drops it, Up takes what holds the chosen thing. A saved mark is a number on its corner;
pressing it opens it again, to change it or remove it with Delete. Each mark goes to
`marks.jsonl` in the local directory the script prints, with its key, its rect, what holds it
and the view's geometry. A press in a text field also writes where the pointer was and where
the cursor landed. No text, value or name of a control is written, only
those notes. A build without the feature
has none of it. `ViewState` does it, so a window, its band and its popovers all have it; an open
menu, which takes the pointer itself, does not. The private inspector
(`scripts/dev/visual-inspector/README.md`) stays the automatic one.

## 47. Button

`nk::Button` (`Gtk.Button`) in its four forms:

- **`new(key, label, action)`**: labelled. The label's step is the tokens' (`button.json`
  `fontSize` and `fontWeight`: Small, Medium), the same as the dropdown and the segmented
  control beside it, whatever the button's place or importance. An app cannot change it:
  importance is `.appearance(Default)`, never a bigger letter. `.small()` is the only other
  size: 24 px, as tall as `small_icon`, for a row of a list or a header. A page's own actions
  keep the usual one.
- **`icon(key, name, glyph, action)`**: only a glyph, round, as tall as a labelled one, with
  nothing drawn at rest. `name` is what a reader calls it. Never build one with a row and a
  padding.
- **`small_icon(key, name, glyph, action)`**: a smaller one, for a corner or a header: a
  notification's close, the volume panel's mute.
- **`with_child(key, name, action, child)`**: a card, a tile or a row that is one control. Its
  content draws itself.

`.appearance` says what it is for:

| | For | Drawn |
|---|---|---|
| `Normal` | Anything else | The control's surface |
| `Default` | The action the page is for | Solid accent |
| `Destructive` | Offering to delete or discard | A faint red with red words; solid under the pointer |
| `ConfirmDestructive` | The last step, the one that deletes | Solid red with white words |
| `Flat` | One among other things of a row | Nothing until the pointer is on it |

A dialog's destructive response is a `ConfirmDestructive` already, or a `Destructive` when it
stands beside a default one. Red words read at 4.5:1 or
more on a page of either mode (`a_destructive_button_can_be_read`).

`.glass()` makes it glass over content, and its states are then Hyalo's (§13.2). There a
`Destructive` one is solid from the start, because red words over a tinted glass cannot be read,
and a `Flat` one stays without glass (`Component::takes_glass`). As a toggle it is
`.role(Role::Toggle).marked(on)`: while on, a tint of the accent inside an accent border, never
the `Default` look, so the two can stand side by side. A toggle over glass that shows its state
in a mark of its own adds `.mark_inside()`: its glass then stays as its neighbours'. Disabled, its fill, border and label
fade and it answers nothing. `buttons_share_one_type_and_one_height` holds the measures; its
states are tried in every page by `nk::audit` (§13.4).
