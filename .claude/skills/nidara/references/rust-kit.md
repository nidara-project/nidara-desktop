# Nidara — The Rust kit (`toolkit/`, `nk::`) in practice

Moved out of `SKILL.md` (2026-12-18). The kit's own contract is `toolkit/VIEW.md` (start at
"The kit's levels") and `toolkit/CONTRACT.md`; the components, and where each stands, are in
`toolkit/gallery/catalogue.json`. This file holds the working rules and gotchas that used to sit
in the skill's entry page. The rules that apply to every change (commandment 13, the levels,
`nk::` not `Node::`) stay in `SKILL.md`.

## The toolkit's crates and how they fit (from "When in doubt")

The new kit lives in `toolkit/`; the desktop's applications on it (shell, Settings, lock screen, file chooser) in `apps/`, members of the same Cargo workspace (`toolkit/Cargo.toml`, each app names it with `package.workspace`) so both build once with one `Cargo.lock` and one `toolkit/target`. A file under `toolkit/` is LGPL, under `apps/` GPL; what each of its pieces offers the others is `toolkit/CONTRACT.md`, changed before the code that depends on it. Its text layout is **Parley** (owner, 2026-10-15, after phase 0's corpus against Pango, #824): `toolkit/crates/nk-text`, whose README says why and how to run the corpus. The first native window is `toolkit/phase0` (`nk-phase0`, #826): `nk-render` paints nk-text's glyph runs with `vello_cpu`, `nk-wayland` is the Wayland transport (xdg-shell, shm, seat/xkb, text-input-v3, clipboard, `nidara-material-v1`). `nk-wayland` carries NO look: the app hands it the `Material` (glass, tone, shadow, shapes) with each frame. It is the ONE transport — the Settings slice runs on it too, with its own app-id (`Options`) and the window background of D6 (`Application::window_background`) — and it runs on any compositor (`capabilities()`, PHASE1.md D5: four protocols required, every other one has a fallback, unit-tested; `Options::require_material` for an app that needs Hyalo). Never give an app a Wayland host of its own: add what it lacks to `nk-wayland`. Its README has the owner's live fcitx5 steps; it needs Hyalo (the glass is Hyalo's). Accessibility is `toolkit/crates/nk-a11y`: a semantic tree the app owns (`TextInfo` is plain byte-offset data the app fills from `Editor`/`Layout`; nk-a11y converts to characters and depends on nothing of ours) projected by a **direct AT-SPI provider over zbus** (owner, 2026-10-15, #830 — AccessKit lost the comparison). A password's text is redacted in the tree before the provider sees it. Text extents come from the painted Layout as plain `TextInfo.geometry`; see `references/architecture.md` → "Native toolkit text geometry" for Unicode, coordinate and flat-review rules. The `hyalo` job drives the form through libatspi as Orca would (`scripts/ci/nk-a11y-check.py`, 18 checks each with its control — `active` included: Orca ignores focus inside a window that is not active; and a combo box's value goes through AT-SPI `Selection`, its change through `selection-changed`). Motion is Hyalo's: a layer is a synchronized `wl_subsurface` the app hands over through `nidara-layers-v1` (`Window::create_layer`, `set_position/scale/opacity`, `set_transition`, all landing with ONE parent commit); Hyalo animates it and hit-tests it where it is SEEN, even while the app is blocked (test 5, #831, `scripts/ci/nk-layer-motion-check.py`). A text field inside a layer names its layer for the IME cursor (`set_layer_text_input`): text-input-v3 focus stays on the root, and Hyalo maps the rectangle every frame. The native Settings is `apps/settings` (package `nidara-settings`, formerly `nk-settings`; #915, split Claude/Sol there): its data layer — `session.rs` holds every `Config1` ordering rule of PHASE1.md [A3] as a pure state machine (no bus, unit-tested), `client.rs` is only the transport; the portal picks the token set, never `Config1`; the manifest parser refuses a field it does not know. What a builder may read and call is `CONTRACT.md` → "The native Settings"; `examples/data-report.rs` prints Appearance's rows against the live session, read-only.

Which layer decides what, and when a piece is finished: `SKILL.md` → "Toolkit, library, apps:
who decides what".

## Native structural widgets

The Rust structural layer is `nk-view`, which apps reach as `nk::` (`crates/nidara-kit`): start at
`toolkit/VIEW.md` ("The kit's levels" first, then §13) and the gallery (`toolkit/gallery`, its `catalogue.json` says where each
component stands and what GTK4, AppKit and SwiftUI call it: start there when porting an app). The old retained layer `nk-widgets` (#873) and its demo were deleted in #1103
8z (d6); sections of `references/architecture.md` that describe its Tree are its record, not
code. The checks' headless harness is `toolkit/harness/check-headless.sh`: a private cage →
nested Hyalo running the check named by `NK_HARNESS_CHECK` against `NK_HARNESS_BIN`, evidence in
`NK_HARNESS_LOG`. Builds, evidence and logs for this work belong in target/ or ~/Nidara/ChatGPT/,
never /tmp.

To inspect a program WITH the person, in their session, use `scripts/dev/inspect-live`
(VIEW.md §46): they press F12 and click, and the marks are read from
`~/.local/state/nidara/inspect/last/marks.jsonl`.

For the #1445 visual inspector run `scripts/dev/inspect-gallery` with the same
private harness prerequisites. It pairs synthetic Gallery frames and AT-SPI
trees at 1× and 1.25×. Open the reported local `index.html`. Tree paths are
sample-local. Review partial clipping and Hyalo-owned window controls manually.
For placement and focus comparisons, build `nk-gallery` with
`--features visual-inspector` and run `scripts/dev/inspect-gallery --kit`.
The private agent gate stays off by default. An unmeasured projection is
not evidence of an inaccessible control.
For Settings and simulated Polkit run `cargo build --manifest-path toolkit/Cargo.toml
-p nidara-settings --example inspect-surfaces --features visual-inspector` then
`scripts/dev/inspect-gallery --surfaces`. The example shares the shell's pure
form layout with a disabled ordinary entry. It never starts authentication.
The dialog geometry hook is opt-in and silent by default.
Use `scripts/dev/inspect-gallery --lists` for the virtualized Gallery Records
fixture at 1× and 1.25×. Compare the published positions after End and Home
with the list and window bounds. SHOWING can include a partial row. Never
count unpublished rows as missing agent controls. Agent coverage requires
an observed response from the permission-checked helper.
`--kit` inspects every Gallery page, read from `toolkit/gallery/src/pages.rs`: a page added
there is covered with no edit to the inspector. Combine the private reports with
`python3 -B scripts/dev/visual-inspector/review.py --check-suite --out NEW_DIR KIT_RUN LISTS_RUN SURFACES_RUN SETTINGS_RUN SHELL_RUN`.
`--shell` runs the Rust shell (`nidara-shell --bar`, built with `--features visual-inspector`) over the
private run's own session daemon and reviews the bar, dock, CC, NC and app grid, each opened by IPC;
a shell surface prints its views through `nk::shell::Host::inspection_view` / `ShellSurface::inspection_geometry`.
`--settings` does the same for the real Settings: every page of `apps/settings/pages.json`, over the
private run's own Config1, so a new Settings page is inspected too.
The suite runs pixel probes and writes coverage.json even for an incomplete
inventory. Agent measurements and visual acceptance remain separate.
The HTML links each occurrence to its sample. Group by unique Kit key within a
view and fixture family. Never use an AT-SPI path across captures. Keep the
HTML, screenshots and `findings.json` local. For a repeat review, pass
`--baseline PREVIOUS_DIR` to `review.py`. Check `changes.json` for missing
samples and unmeasured controls before interpreting a change. The local
`review.md` includes reproduction steps and links for #1370. An absent
finding alone never closes a defect.
For #1444 use `review.py --pixels` with the synthetic surface run and pycairo.
It measures the mock field and Cancel contours, lock icon ink and Settings
text starts offline. A clipped or uncertain contour is unmeasured. Never
substitute a password field or infer protected-field behavior from the mock.
With the Kit and surface runs, compare requested focus with actual exterior
contrast at each input step. Check the named neighbor gaps and row margins
separately. A missing or ambiguous pixel signal alone cannot prove clipping.
See `scripts/dev/visual-inspector/README.md`. Keep real credentials and the
live desktop outside this workflow.

The phase0 pixel check confirms each typed key before saving its committed reference:
at 1.25, the first glyph alone can pass the two-key ink threshold. Keep the original
whole-text threshold and exact preedit-cancel comparison; synchronise the keys rather
than waiting a fixed time. IPC failures must show stdout/stderr (the CLI prints its
structured rejection on stdout). See `toolkit/phase0/README.md`.

## Appearance for a native program (nk-platform)

Any Rust program of ours learns its appearance from `toolkit/crates/nk-platform` (#1072): the
portal, the exported tokens and strings, the token readers and the glass readers; the kit's
`nk::WindowStyle` is loaded from them (the shell's in its dark skin, `apps/shell/src/popup.rs`).
Never depend on `nidara-settings` for that — it is an application, and the shell compiled it in
until #1072. `toolkit/CONTRACT.md` → "The platform".

## Shell views (nk-view)

For related sibling edges use `nk::ConstraintLayout` (VIEW.md §42). Pass
`nk::constraint::Item` values with one `Rule` per axis, stable direct child
keys and token gaps. Handle construction errors for dynamic models. The kit
orders dependencies separately on each axis and fits text at the resolved
width. Keep declaration order meaningful for Tab and readers. A narrow
`Between` interval can collapse, so use an adaptive layout for a second row.
Each assignment clips content and input. Only the focus outline gets an
extra gap plus stroke inside the ancestor viewport. Keep both clips in sync
through motion and use the focus clip for inspector ring measurements.
Run `NK_GALLERY_CONSTRAINTS=1 toolkit/gallery/check-headless.sh` in isolation.

Use `ActionBar.center` for a group centred on the entire bar. It balances
the two flexible gaps using the measured ends, yielding to commands when
space is tight. Ordinary row spacers still share the spare room equally.

For application commands below the title band, return `nk::menu::Model` from
`WindowModel::menu_bar` or use `Window::set_menu_bar` (VIEW.md §41). Supply a stable
key, a localized label with an optional underscore mnemonic and `nk::menu::Item`
rows for each heading. Keep widgets out of the model. For deferred selections
retain the original `Window::menu_snapshot()` and resolve both keys through
`Window::resolve_menu_command`. The host routes the original command and
owns switching, dismissal, focus and AT-SPI. Only a bar's popup opts into owner
motion through `track_menu_headings`. Keep ordinary popup input barriers intact;
they block owner motion and scrolling, never the owner's pointer leave (it only clears hover).
Run `NK_GALLERY_MENU_BAR=1 toolkit/gallery/check-headless.sh` in the private harness.

For what the secondary button opens, return `nk::menu::Item`s from `WindowModel::context_menu(on)`
(VIEW.md §41, "Context menu"). A control that has something to choose first answers
`Component::context`, as `LongList` does; never read the button in an app.

For dragging, answer `WindowModel::drag`, `drop_over` and `dropped` (`nk::drag`, VIEW.md §41, "Drag
and drop"); never call `Surface::start_drag` from an app. A component that keeps the choice of
others answers `keeps_choice` (it is never outlined whole) and `keeps_picked` (a press on one of
several chosen waits for the release). A drag over a window's layer (its sidebar, its header)
arrives in the root surface's coordinates. A private desktop's own window has no pointer picture:
capture it from inside, with `grim -c` on Hyalo's `WAYLAND_DISPLAY`.

For a modeless inspector or palette (VIEW.md §40), keep an `nk::AuxiliaryWindow` in
the owner model. Use `present` from `activate`, collect completion with `poll` and use
`request_close` for a cancellable close. Owner teardown ends the companion. Its
`WindowModel` runs on another thread and needs xdg-foreign-v2. See the gallery's
Window page and `NK_GALLERY_AUXILIARY=1 toolkit/gallery/check-headless.sh`.

For a desktop layer, use `nk::shell::ShellSurface` as the host (VIEW.md §2b). For a model-driven
panel, pass `nk::shell::ShellSurfaceOptions` and a `nk::shell::ShellSurfaceModel` to `nk::shell::run_shell_surface`.
Import `ShellSurfaceSpec`, placement, keyboard and output types from `nk::shell::layer`.
See `toolkit/gallery/src/layer_panel.rs` on the gallery's Window page.

🔑 **Write `nk::`, never `Node::` (#1079, owner 2026-11-18).** Apps and the shell depend on the
`nidara-kit` package (`toolkit/crates/nidara-kit`, lib name `nk`) and build with its types:
`nk::Row`/`nk::Column` (not `Box`), `nk::Label`, `nk::Image`, `nk::Button` (§47: `new`, `icon`, `with_child` for any
content; its text step is a token; `.small()` is the 24 px one; deleting is offered with `Destructive` and done with `ConfirmDestructive`; an alert lays out and colours its own answers, `toolkit/DIALOGS.md` → "Size and tokens"), `nk::Switch`, `nk::CheckButton`, `nk::DropDown`, `nk::SegmentedControl`, `nk::Slider`,
`nk::Scroll`, `nk::Expander`, `nk::PageDeck` (§20), `nk::NavigationStack` (§21), `nk::Spinner` and `nk::EmptyState` (§22), `nk::Separator`, `nk::LevelBar` and `nk::Link` (§35), `nk::NumberField`, `nk::InlineFeedback` and `nk::assemblies::About` (§36), `nk::Paned`, `nk::ActionBar`, `nk::FlowBox` and `nk::ComboBox` (§37), `nk::ToastOverlay` (§23), `nk::Adaptive` (§24), `nk::Table` (§25), `nk::TabView` (§26) with `nk::assemblies::TabOverview` and `nk::TabButton` (§30), `.tooltip(text)` and `.pointing_tooltip(text)` (§27), `nk::PopoverButton` and `nk::shell::Popover` (§28), `nk::ShortcutHint` and `nk::assemblies::ShortcutsDialog` (§29), `nk::shell::WindowChooser` (§31), `nk::DrawingArea::painted` (§12.3), `nk::CapacityBar` (§44), `nk::Avatar` (§45), `nk::Map` (§43, its countries in the opt-in crate `nk-world`), `nk::ListView`, `nk::ListRow`… (table in `VIEW.md`, "How an app
writes it"). One form: `new` + setters + `.into()` into a `Vec<Node>`; `use nk::prelude::*` for
`grow`/`width`/`height`. `Node`'s constructors are crate-private. A new component is born as an
`nk::` type, never as a `Node::` function: in `crates/nk-view/src/widgets.rs` when it is the
toolkit's, in `crates/nk-library/src/widgets.rs` when it is the library's (`VIEW.md` → "The
toolkit and the library" says which).

New shell surfaces and ports are built on `toolkit/crates/nk-view` (#1048), not by placing,
hit-testing and painting by hand. Its contract is `toolkit/VIEW.md` and its README covers the
API. Gaps, corners and motion are tokens read from `tokens/static.json` (`Space`, `Radius`, the
kit's curves and durations). Hover, press and focus are derived by key. A `Reveal` opens and
closes in place, moved panes slide, and a `swipe(action)` control is swiped off and reported by
`tick` when it is gone; the surface calls `tick` while `animating()`. A `Scroll` region builds
only the rows inside `window(key)` (placeholders for the rest), keeps what is read in place on a
rebuild, and draws the kit's one scroll bar (`nk-view`'s `scrollbar.rs`, VIEW.md §8). An `Overlay` places layers (a card's floating close) over a base without changing its size. Panes are declared whole,
with their clip and their content's opacity. A pane never declares more than Hyalo's eight lit
washes, and every other shown control is declared at rest so its hover fades in. `layout_in`
lays a view in part of its surface; `semantic_keys` + `request` answer a reader; `cascade` flings
several cards off in turn and reports once. The NC is the first consumer and the only NC:
`apps/shell/src/nc_view.rs` (#1048), separate glass cards with the calendar as one more;
`nc.rs` keeps only the month shown, the bulk-dismissal targets and the age and group names.
`nk::Slider` is the Settings slider's rules (one `ValueRange`);
glass has a KIND (`Frame::glass_kind`, `nk::GlassKind`): the Control Center's keeps white text in
both modes because the piece carries it, so never fix a tile's colour from a surface;
`nk::DrawingArea::new` is room the surface paints itself, `nk::DrawingArea::painted` room an app paints from its own painter (`VIEW.md` §12.3). The CC's detail pages are the
second consumer: `ccdetail.rs` keeps the detail model, and its rows act on
release, like every nk-view control (`apps/shell/CC.md`). The CC's grid is the third:
`nk::Grid::new` places tiles on cells the editor computes; a control can be `on` (white, content
in the accent), a `surface` well, or `keys_only` (Tab and readers, no pointer; `pointer_only`
is the opposite, a tab's close button); `Slider::fill`
is the 1×2 tile slider. Edit mode is the fourth: `ccedit.rs` builds the panel and the size menu as two
views of one `nk::shell::Host` (the menu lifted onto a layer in Hyalo; the bar hands its `Event::Layer` to
`Editor::menu_event`) (`nk::Overlay::layer_at` places a badge or the menu at a point, `nk::Frame::opacity` dims a free cell)
and keeps the model; the panel's scroll region places the grid, so the grid view calls
`set_slides(false)`: a moved pane must not slide away from glass it does not move.
`nk::Switch::drawn(key, on)` is the native switch (`components.json` `switch`, 44×24), drawn only:
the row around it is the control (`Role::Toggle`, `marked(on)`). It slides over `base`/`ease`
both ways, faded at `disabledOpacity` while its row is disabled (`VIEW.md` §12.6). A setting
that is on or off ends its row with one; a choice among several keeps its mark slot.
`nk::CheckButton::new` / `nk::CheckButton::radio` are the CheckButton (`components.json` `check`,
`VIEW.md` §13.5): the text comes with it and a click on either marks it (`.mark_only()` leaves the box alone, its label then only heard); off glass, so nk-view paints every
state; the radios next to each other are one group, one Tab stop, the arrows moving the choice.
For a form in WindowContent use `nk::Column::centered_width(host.look().frame.content)`
with the default stretch alignment. This caps the page including padding.
Leave full-width surfaces unconstrained. `nk::Section::new(key, title, group)`
shares the horizontal inset with plain list rows; its `.footer(text)` note does too,
and wraps. Put a group's note in its section, never loose in the page, and stack
sections `nk::Section::SPACING` apart. Avoid adding another inset inside the group.
Settings builds every titled group with `section::section`
(`apps/settings/src/section.rs`); each top-level piece of a
page (a section, a card, a row of actions) stands `Section::SPACING` from the next.
Display's arrangement is one too: the diagram and its presets in a card under the heading.
`scripts/ci/kit-usage-check.mjs` holds the apps to the kit: no surface loop of their own
(`nk::run_window`, `nk::shell::run_shell_surface`), no reader role on a node they build (only the
root's), no text sized by numbers (a label takes an `nk::TypeStyle`; every other piece brings its own), no empty `DrawingArea` as a spacer (a step of
the spacing scale is `gap`, `padding` or `margin`; a surface's own measured room, such as the
lock screen's `clock_top`, is `margin_resolved(top, right, bottom, left)` on the piece it keeps apart),
no colour literal (a painter takes `DrawingAreaFrame::ink`, a shell painter the look's
`window.tokens.look`: `primary` for the skin's text, `danger`, `warning`, `success`). The cases already there are in `kit-usage-baseline.json` and the list only
shrinks: moving one onto the kit fails the check until `--update` lowers its line. Dialogs grow the body between header and responses. A resize reveals
previously visible focus without changing modality or forcing a manually scrolled
control back into view.

`nk::ListRow` is the kit's general row in a list or a group of rows, for any app (`VIEW.md`
§13.6; it was `SettingRow` until #1156, named after its first user): at least
`ROW_HEIGHT.single` (`row_floor`), NOT activatable unless the app gives it an `action` — then the
whole row is the control and what it ends with must be drawn only (a chevron, `nk::Switch::drawn`).
The kit draws the separator between two `nk::ListRow`s next to each other (a group's rows, an
`nk::ListBox`) and hides it next to a lit row: never draw one by hand, and use `nk::ListRow`
(not a hand-built `nk::Row` of labels) for anything shaped like a row, or it gets none.
A row that starts with a glyph takes it from `.icon(name)`, one size everywhere; `.leading(..)` is
for an application's icon or a person's picture.
A tile on the tile grid is `nk::shell::Tile` (#1156 step 4; the CC's, any surface's): a glass pane,
the whole of it one control, sized `nk::shell::TileSize` (1×1, 2×1, 2×2, 1×2, 4×1), its content an
icon, a badge with its titles, a picture with up to three actions (a player, a download), or the
surface's own; `nk::shell::SliderTile` is a 4×1 or 1×2 slider tile. Every measure is in
`toolkit/tokens/tile.json` (`Tokens::tile`); a picture is named by its raster's identifier and its value said by the tile:
the surface paints neither. Never compose a tile by hand from buttons, rows and struts.
A tile says itself to a reader: its control by `control(key, name)` and `.description(text)`,
a toggle's state through `marked` (its `on` is only how it looks), a badge that toggles by the
tile's title, `detail(key, name)` for the keys-and-readers action that opens its details, every
`TileAction` and `SliderTile::named` by name; its pane and a badge that only pictures the state
are presentational. A tile with no control (a gauge, a readout) is `named(name)` and
`.description(values)`: one group a reader hears with what it shows. A surface whose slider a
service applies holds the value asked until the service says it (the CC's `held`), as its
toggles do theirs. A surface splices the view's `HostView::semantics` and answers through
`Host::answer`, as the CC's grid and detail pages do (`Cc::view_reader`); it never builds nodes by hand. A surface
that swaps one view for another gives each its own range of reader ids (`Cc::view_ids`): an id
reused for another role makes the reader discard the whole update.
A notification on its own glass is `nk::shell::NotificationCard` (#1156; the NC's, any surface's that
lists notices): the app's icon, the title with its age (a chevron in its place on hover when it
opens), the body, a thumbnail or a picture across the open card, `nk::shell::NotificationAction`s, and
its close on hover; the whole card one control, a swipe its close. Measures in
`toolkit/tokens/notification.json` (`Tokens::notification`); icons and pictures are slots its
surface paints (`{id}/app`, `{id}/thumb`, `{id}/hero`).
An icon with its name under it on a square cell is `nk::shell::IconItem` on `nk::Grid` (#1168; Apps',
any icon view's): one control, a themed icon or a slot its surface paints (`{key}/icon`), a dot
`{key}/new` when new. `nk::shell::icon_grid_layout` places a panel of them under a floating search: at most
`grid.columns` × `grid.rows`, fewer on a smaller output, the same panel on any larger one; the
grid sits inside the search's rounded ends. Measures in `toolkit/tokens/icon-grid.json`
(`Tokens::icon_grid`). Apps lifts the search pane onto a layer of its own (`Host::lift_pane`, as a window's sidebar)
with a graded blur layer under it, so rows scroll under the glass and leave through the panel's
top blurred; `nk::Scroll::floating_top` starts the scroll bar and keyboard reveals below it.
On a panel that is glass already a button is a well in the panel's face
(`nk::Button::with_child(..).surface()`), never `.glass()`: glass on glass merges. What a line
of such a panel does is a button at its end, its master switch sits on the title's line
(`apps/shell/CC.md`), and a level as wide as the line is `nk::SliderEnd::full_width`. A surface
that shows applications' icons paints with `HostView::paint_with_glyphs`.
A slider row is a list row ending in `nk::SliderEnd`
(§13.7): measures from `range.slider`, its value in room for its widest text (`nk::Label::room`).
For a full-width introduction in a split window, call
`Window::set_navigation_visible(false)` before `show`, then pass true before
showing the first regular page. The window keeps the sidebar layer and
tracks resize while hidden. The toggle and history controls return with the
regular page. Use `SidebarLayout::without_history_buttons()` with `Window::with_layout`
to keep the toggle and omit duplicate arrows when the footer owns navigation.
See `toolkit/VIEW.md` §13.2.

A window's sidebar is ONE kit component, `nk::SidebarList` (§13.8), holding `nk::SidebarEntry`
rows: the selected one in the ACCENT (D1, a control's `accent` flag), never the neutral grey
wash. The list owns the scrolling, padding, spacing and section headings. Never wrap the entries
in your own `Column`/`Scroll`: before #1148 the gallery, Settings and the chooser each did, and
showed three different sidebars, one unscrollable. A search field over the entries is the
list's too: `.search(SearchEntry)` puts it in line with them and outside their scroll (Settings).
`nk::assemblies::PlacesSidebar` is built on it.
**Kit criticals** (`nk_view::diagnostics`): a setting a part does not take (`Node::value` on a
control whose part drops it) prints `nk-CRITICAL: …` once. It panics under the kit's own
`cargo test` and with `NK_DEBUG=fatal-criticals`, like GTK's `G_DEBUG=fatal-criticals`. When a
control "does nothing when clicked", run the app with that variable before writing a test.
**Focus, hover, press and disabled are checked, not eyed**: `nk::audit::focus` and `pointer` try
every control of a page (VIEW.md §13.4); the gallery, installer and Settings tests run them on
all of theirs, plain controls (a switch, a checkbox, a card) included. A state counts only if a person
would see it: an opaque accent fill hides the hover drawn under it, so a control that is on answers in
the accent itself (`ButtonPaintStyle::answering`). Move the focus from code with `HostRequest::Focus`: `ViewState::request` is the reader's
and always shows the ring. The shell's own panels are not walked yet.
`nk::ListBox` is the short single-selection list inside a `Group`: Up/Down move focus,
Enter/Space choose a row and report its index, and the caller supplies the selected index.
For single selection that survives filtering or sorting, `ListBox::with_keys` and
`ListView::with_keys` accept the app's active key and report `Value::Text` with the chosen
key. Keep the active key in the model while it is hidden. For a `ListBox`, a
nonfatal duplicate-key critical retains the options with index actions and no mark.
In a virtual list pass the ordered keys of the current projection, matching its
`RowInfo`. The Kit still builds only the viewport range (`VIEW.md` §18, Plain notes
and Hipstapaper in the Gallery).
Reader activation of a list option sends the component its published value. A keyed
`ListView` resolves that key in the current projection before choosing the row.
Settings' Power profiles use this control and the exported selected-row tint. Its options
may carry a subtitle (city over region). A search with suggestions is a `SearchEntry` that
names its list (`.suggestions(key)`) and a `ListBox` under it in the flow, never the dropdown
popup, which takes the keyboard: Down goes from the field to the first row, Up from that row back.
`nk::TimeField` (#1103 8c) is a time of day as one field and one Tab stop (owner, 23-11: one
field, not two steppers): Left/Right pick hours or minutes, Up/Down step round the clock,
digits type a part (a digit no second can follow, "7" for an hour, completes it). Every change
reports "HH:MM" (24 h); readers get that text with the chosen part as its selection, and
SetText sets it. Its frame is the entry's (`editable::chrome`).
`nk::files` (#1148) is the file model shared by the chooser and file manager. File browsing
is read-only. Thumbnail generation is confined to the freedesktop cache.
Poll `Listing` for sorted batches and keep selection by path when the snapshot changes.
`nk::assemblies::PlacesSidebar`, `nk::assemblies::PathBar`, and virtualized `nk::assemblies::FileList` report snapshot indices;
in multiple mode click replaces the selection, Ctrl+click and Space toggle, Shift+click
extends from the anchor, and Ctrl+A selects all. Keep the cursor and anchor by path.
`FileList` takes the `TypeScale` and picks its own type; give it `.headers(..)`, or nothing says what its
columns are. No sidebar piece takes a glyph size: it is the kit's.
Files' drives come from UDisks2 (`apps/files/src/drives.rs`), read on a thread and sent to the
window at each change; nothing mounts a disk by itself, pressing it does. To try it without a
disk, run Files with `DBUS_SYSTEM_BUS_ADDRESS` on a private bus that has a pretend
`org.freedesktop.UDisks2`. Its Trash is the home's and that of every mounted disk
(`ops::other_trashes`), shown as one folder.
A copy in Files goes on past what cannot be read and names it (`ops::copy` returns what it left
out). A move to another disk is whole or not at all, and is on the disk before the original goes.
Copy and cut go to other apps through `ActivationRequest::try_copy_data` (VIEW.md → "The
clipboard, for more than text").
`nidara-files` (`apps/files`) is the session's folder handler (`config/mimeapps/`), and shows how a
window with one row of controls is made: `WindowModel::header` with `nk::HeaderCapsule` and
`PathBar::glass`, `Window::with_page_to_edges` with `.clear(page_top, …)`, and `nk::FilmStrip` for
pictures that pass under the sidebar (VIEW.md → "A header of the app's own controls", "A page to
the window's edges"). In every window the page is one layer that goes under the sidebar;
`SidebarLayout::split` puts them side by side. Opened with `trash:///` it shows the Trash.
File type icons use the application theme; places use the `nd-` interface spec.
The date column currently uses a local calendar date in ISO order.
`nidara-file-chooser` hosts the FileChooser portal (OpenFile, SaveFile, SaveFiles) in a separate process. Hyalo exports and
imports xdg-foreign-v2 windows. `run_foreign_dialog` logs and opens independently when a parent
cannot be imported. A successfully linked window closes when the export is revoked. The pinned Smithay revision clears
parentage without sending the revocation event, so Hyalo closes its chooser on parent loss.
FileList's icon grid shares list selection. The chooser uses a height-filling Window page
and reads its labels from the exported locale. Ctrl+H uses the same action as the hidden-files switch.
The worker reads fresh thumbnails or writes ordinary freedesktop PNGs atomically with the
canonical URI and mtime. GTK's chooser handles only X11 parents (ours cannot be parented to them).
SaveFile shows a Name field (focused; a file picked in the list lends its name; a folder's name
typed enters it) and asks with an `Alert` whose Replace is destructive before writing over a file;
SaveFiles chooses a folder and numbers a name that is taken (`a (2).txt`), never asking. New
Folder (saving or choosing folders) makes the folder and enters it.
If a new listing worker cannot start, the chooser reports the failure and keeps
its current directory, selection, history and view options. Both save methods
leave the dialog open when a destination lookup fails. A dangling symlink
occupies a name for SaveFiles and requires confirmation for SaveFile.
`nk::FontButton` previews the current face with its explicit pt/px unit. `nk::assemblies::FontDialog`
uses the parent text backend's own catalogue and loads faces only for the selected family.
Monospace filtering checks one default face per family. Choose returns the draft; the size field
accepts a decimal point or comma. Points become logical pixels at 96 DPI before output scaling.
`nk::DropDown` (§13.9) is only the TRIGGER:
`Window` opens its list as a popup and reports the dropdown's action only on a choice (read
the index with `Window::value`). Outside an `Window` nothing opens it — a surface hosting a
`ViewState` itself must open the list as `Window::open_menu` does. It is a combo box with its
options for readers even closed.
`nk::SegmentedControl` (§13.10) is a row of RADIOS:
segment `n` reports `"{action}:{n}"` and the arrows move the choice. Plain radios next to each
other are one group to the keys; a segmented choice is always a group of its own (its named group
uses the row key), so rows of them may follow one another.
`nk::ColorSwatches` (§13.11) uses the same group rule:
coloured radios, named by the palette and described by the group, one Tab stop, arrow choices
reporting `"{action}:{n}"`. It paints off glass; the selected band and outer keyboard focus ring
are separate. Read every measure, tone and disabled opacity from `choices.swatch`; the gallery
reads its named palette from `Exports::colors` (the built-in palette, `toolkit/tokens/palette.json`) in `accentOrder` (required, complete and
unique), never the object-map order or a second list of accent colours.
**Components (#1103 steps 1–4, `VIEW.md` §§14–17):** button, range, dropdown/menu row,
display field, surface/glass and marks live in `nk-view/src/components/`; Part::component is
the only concrete dispatch. State/layout/motion never name components; the Window list host
knows no dropdown. Control keeps only common attributes. Node constructors/modifiers configure
component data; choice and slider-end rows expand as compositions, with no SwatchGap helper or
segment index/count geometry. Segments retain only joins and their activation index value.
Pass tokens.with_types(&types) to layout/tick/paint and rebuild on look changes, including open
lists. Bodies expand once per rebuild and ticks/anchor relayout reuse them. `FrameSpec::least`
sets only the minimum size. Round it up to device pixels before accumulating sibling positions.
Set alignment and margins on the body's `Place`. A default body fills its exact box, even
when its origin is between device pixels.
Drawing inherits resolved Interaction without its own input/semantic node; compositions declare
when their bodies contain controls. Marks own selection and check/radio request no extra wash.
Read/Input lend context + typed keyed state and effects, never mutable ViewState. Reconcile runs
once per rebuild; disabled keys survive, capture cancels when disabled/gone/retyped. Outcomes
compose value/redraw/activation/capture/host effects. Activated carries an optional Value;
compatibility accessors delegate and the gallery reads values. Semantic request bindings use
the actual published IDs/roles plus component identity, never a role guessed from Control
after the component changed it (e.g. Password). Window implements Host for
component-built ListSpec requests, with owner/data revalidation and generic popup/reader rules.
PaintPhase::Over is over the current normal/lifted pass; 0..1 targets honour reduced motion.
A component that paints a picture names it (`Component::picture`) and gets the surface's
raster as `Paint::picture`, never a raster of its own. `nk::ImageCropper` (#1103 8i) is
the first: the app owns its `nk::Crop` (a square in the picture's own pixels), both the
picture (a `Crop`, `value.as_custom::<nk::Crop>()`) and its zoom slider (`Value::Number`) report on one action, and
`ImageCropper::apply` turns either into the square. `nk::Picture` and `nk::PictureGrid`
(#1146, `VIEW.md` §13.12) are the others: a picture at its caller's size, the one drawing a
reader hears (`Component::image`), and pictures to choose one of, whose tiles are
`Membership::Grid` (arrows move the focus across rows and down columns and never choose;
choosing reports `Value::Index` as `nk::ListBox` does). Decode at `tokens.picture.grid.decode`.
Use `nk::Entry::new(…).centered(style)` for a centered editable title. Give it enough
height for the chosen type. The placeholder shares its alignment and longer text scrolls.

Every framed field (`Entry`, `PasswordEntry`, `SearchEntry`) prefers one width and gives way
to a least one (`Component::preferred_width`, VIEW.md §12.2), so at a row's end it never folds
to its padding: give a field no width of its own. A spacer takes a stack's spare room
before any grower does: a composition that wants a grower gives its gaps fixed widths.
Disclosure is the first new component on that interface: data comes in its constructor,
never a new Configure property. Disclosure.node builds its header plus a common Reveal;
the app applies the Bool activation and rebuilds before commit. Pending header values and
reader expansion last until reconciliation. Its row/icon
measures and path come from rows/common/static exports, with the same neutral hover and
focus. A fixed empty row reserves an icon slot; Spacer consumes spare space in a stack.
Changing to reduced motion midflight must clear existing eases too, not just stop new ones.
EditableField owns Editor by key/type. Echoing the current text acknowledges its pending report
without resetting the editor. External replacements retire that report too: an old reported
value must not shadow a later model replacement. Replacements end composition. Prepare receives look/backend; TextBackend.fork
keeps the same font source/system-font policy. Check component_errors when hosting ViewState.
Model/placeholder, reader text, paste and IME commit share single-line normalization: remove
one final logical break, map interior breaks/tabs to spaces, remove other controls. Never
turn these external characters into a fatal preparation error. Preedit keeps its original
offset validation; secrets keep their separate owner policy. See VIEW.md §17.
Dialog opening and deferred `DialogUpdate.focus` preserve input modality.
Use `focus_automatically` for these moves. A reader's explicit focus request
shows the ring. Keep a focus gutter inside the dialog's scroll viewport.

Keyboard focus (#1103 step 5b) is painted once by ViewState after component content,
from components.focus (solid accent, width 2, gap 2). Components lend FocusOutline
geometry, including joined corners, mark bounds, search chrome or the selected list row;
never paint a component-local focus ring or read a component-private focus token. Menu
rows keep their selection. Fields keep their normal border on focus. Keep semantic/input
bounds unchanged and clip rings at ancestor/list viewports. Keyboard/reader scroll reveal
includes the original control box plus its external outline; do not reveal only the box
and cut the ring at the viewport edge. Geometry must remain available for offscreen
marks before reveal; clipping is applied by paint. The renderer bounds the inward stroke:
CPU rasterization can otherwise emit tails outside its rectangle.
See VIEW.md §13.4.
LongList (#1103 step 5, VIEW.md §18) builds only a uniform-height scroll range from a
transient ListSource; its selected offscreen metadata stays fresh without building content.
Apply Index actions and supply a Page builder to Window::commit. The host owns the
bounded retry loop and retained acknowledgements; apps never route a magic rebuild action.
Non-convergence paints the last built view and warns once without closing the window.
Retained key/type/instance/revision guards layout replies; disabled components
still arrange, hidden/satisfied ranges retire requests. Input eligibility is stricter than
retained identity. Pointer-motion/leave and reveal-rectangle effects are generic; never add
list names to state/layout/motion. Presentational structure omits only its own reader node.
Gallery acceptance including the long list runs in the scheduled Hyalo nightly and
explicit workflow_dispatch (NK_GALLERY_NIGHTLY); no extra PR matrix. Artifacts include actual
elapsed_seconds in toolkit-gallery/duration.json; local cage timing is not runner timing.
Use the opt-in long-list-cost CPU probe for 5,000 rows at 1/1.25 before proposing GPU,
partial damage or retained layout. Do not infer physical frame rate from CPU timings.
Use `Read::part` to query the geometry of a node in the component's body.
Raw key/IME/arrange/blur questions stay generic; blur must not cancel another control's pending
input. Changes carry Text, Enter has an optional distinct action, and no-op requests do not activate.
Finish component turns through `Host::dispatch` (#1296, VIEW.md §17). Window and dialog
share this path with ShellSurface. Pass the layer its keys and PasteReply events and route
all `Routed::actions()`. Sending keys straight to ViewState can consume a shortcut and leave
its requests queued. `Host::dispatch_locked` refuses clipboard access. Repeat it after
each requested layout until the host reports no rebuild. The host stops after eight
passes so a stalled request cannot keep rebuilding on cursor blinks.
Cut mutates the field only after `Surface::try_copy` admits its selection offer.
The host binds a paste to its view, key/type/process-unique instance/revision and Surface
request ID. A newer intent invalidates an older reply. Never reuse a wire ID after replacing a host.
Both Wayland paste paths discard invalid UTF-8, text over 16 MiB and stalled reads after five
seconds. An identified request that ends without text releases its host target.
Form controls use `Radius::Sm` from the exported scale. Search keeps its capsule and
the glass password submit field follows its pane. A bare editor uses its own bounds
unless its nearest enclosing component lends an outline via `editor_radius`. Traverse
placed parents for this relationship. A key prefix is not proof of containment.
Search composes the same editor, glyph and clear control with one chrome, returning focus;
Escape finishes composition, then clears, then leaves. Use freshly exported search.clearIcon.
Display/secret fields keep their owner's editing, never this editor or its IME context.
See VIEW.md §17 before extending the field. Multiline and numeric editing remain later work.
Settings' `nidara-settings-view` (#1103 7a; THE installed Settings since 8z) is the
Window entry; the old `nk-settings` window is gone (8z (c)). Its recursive admission rule reads
its OWN page list (`apps/settings/pages.json`, built in; no page list is exported any
more) + Config1 control metadata; edit pages
there, naming the native keys; never list pages by name or fabricate keys
missing from the native service. Step 7b adds the fourteen native Notifications,
Accessibility and Input keys: reuse their existing GSettings homes and Hyalo settings
IPC, never write a second configuration file. Verify the merged values after an Input
write, including both pointer and touchpad fields for unified controls. The Config1
reduce-motion follower must also reach Hyalo at startup, on change and after reload/
reconnect: false while reducing, null to release the override when restoring; never
force true over the user's lower layers. Reuse effect lanes/reset and Hyalo's
idempotent settings merge. The Xcursor follower recognizes the exact legacy shell
and marked daemon forms of `default/index.theme` (#1248). Explicit theme changes
update the file. The theme `default` leaves it in place. The existing
compositor monitor reads idle/input together and guards stale reads with one serial.
Step 8 (the rest of Settings, plan in #1103) gives a page with code of its own a module of
`settings-view`, admitted by its `builder` in `view_settings::own` (About first, 8a), never
a builder on the old `Tree`. Machine facts have one reader, `apps/settings/src/system_info.rs`
(the Rust twin of `SystemInfo.ts`: a surface asks, never reads; unknown is ""), and slow
facts come from a worker the window polls. The shell opens the independent `nidara-about`
binary from the same crate. About uses a one-page Window. Its specification
values use `Label::wrap` to fit complete text, including long words. It measures again
when the graphics result or appearance changes and fits the new height to the
compositor's suggested bounds, leaving overflow in the page's scroll region. More
information opens the native Settings About page. Settings, About and parentless
system dialogs hand their launch token to `Application::take_startup_activation`.
nk-wayland tries it once after flushing the first painted root commit. A rejected
token or missing activation protocol is logged while the window stays open.
Settings reports unsupported or rejected activation in its later instance replies.
A count in words is `Exports::count(key, n)`:
`{key}.one|few|many|other` by the locale's CLDR category (`nk_platform::exports::plural`),
falling back to `.other` and then English; add only the categories a language has.
A page module writes only the Config1 keys it names (Region: `region::KEYS`, checked in
`Model::editable`); its own actions are `region:…`, and an ordinary key on it is drawn by
`Model::items` like any other row. Invalid metadata that prevents an ordinary row from
being built leaves a disabled row with the unavailable label and logs the key and error.
Settings drops actions rejected while decoding that metadata. When a running Settings
window cannot build the current page or search results, it logs the failure and shows
the unavailable label with the sidebar and history navigation still usable. The same
fallback applies when a modal rebuilds its parent. Instance navigation can reply that
a known page is unavailable. Region (8b) picks the zone by city: a `SearchEntry` with
its suggestions `ListBox` (cities under their area, tzdata aliases left out), and choosing one
applies it. Language is a per-user Config1 dropdown (#1193). Settings waits for a
missing input engine to install before applying the language.
The timezone row shows Config1 rejections alongside the restored value. Area
names fall back to tzdata. Missing translations for Config1 diagnostics and the
language worker's status are logged once and use English text so Settings can
show the failure.
Appearance (8c) is a page module too (`appearance.rs`): its schema-control keys are ordinary
rows; the accent is `nk::ColorSwatches` in Config1's value order with the exported colours. Each swatch
emits its action with `:index` and an index value, which Settings resolves against the current
Config1 catalogue before applying `appearance.accent`. The night schedule two `nk::TimeField`s, each font an `nk::FontButton` whose press asks the window
(`Model::take_font_request`) to run `nk::assemblies::FontDialog` modally, the answer written in points as
a Pango description (`font_value`). The wallpaper is not there: it has its own page.
Wallpaper (#1146) is `wallpaper_page.rs`, after Appearance. It holds Config1's nine `wallpaper.*`
keys, and no other page writes them.
- **The picture group:** an `nk::Picture` preview and an `nk::PictureGrid` of the catalogue,
  then the picture shown if it is none of them. Below are Browse… (the file chooser), the fit
  and the colour (`nk::ColorSwatches` of Config1's named options; it is hidden with `fill`).
- **The screen list** shows only with one per screen. That switch has its own group, drawn
  when there is more than one output or the switch is on. With it on, every choice goes into
  the chosen screen's entry of `wallpaper.monitors`, keyed by Display1's `identity`; with it
  off, choices go to the common keys.
- **The automatic change:** a folder through the chooser with `FileQuestion::folder`
  (the portal's `directory` option), and the interval as presets, plus the value set
  if it is not one of them.
- **Pictures** decode on `image_load`'s workers, one `Load` per picture and size, with a
  budget. A file that fails is not asked for again. Colour-only is a 1×1 raster of the colour.
- **Nothing chosen:** `wallpaper.current` reads the shipped wallpaper (sessiond, `shown`), so
  a new account sees it marked.
Gaming (8d) is an ordinary page with one row, `gaming.silenceNotifications` (owner, 29-11:
only what works). The Rust shell already holds banners back during a game; the game art and
the power profile have no one to act on them, so the page does not offer them.
Top bar (8e) is `bar.rs`. It holds only what belongs to the bar itself, right to left: the
clock, whose Configure opens the **Clock subpage** `bar/clock`; the Control Center, fixed; the
window title; the system menu's icon, changed through the portal's file chooser
(`take_icon_request`). Below them are the apps' tray icons, each with a switch.
- Where each control appears is the Controls page's (#1144), not this page's. There is no
  search row while the shell has no global search (#1109).
- A subpage is a history entry that is not a manifest page (`parent_of`): the sidebar keeps
  its parent selected, and only the subpage writes its keys (`CLOCK_KEYS`).
- The preview is the bar's own text: `nk_platform::clock`, shared with `barmodel.rs`.
- `bar.trayHidden` is Config1's first **list** key (`Value::List`).
- The mark is a glyph Settings brings itself (`Glyphs::add`, drawn in the ink). A custom icon
  and a tray icon given as a file are pictures (`bar::Pictures`, through `nk_icons::read_app_icon`).
- The Rust bar follows these homes in #1177.
Displays (8f) is a page module under `display/view.rs`. The same model draws the
Super+P projection selector (`selector_rows`), an `nk::Window` without a
sidebar (VIEW.md §13.2): a projection chosen there is previewed at once, with
the same alert as Apply.
The selector can rebuild after a Display1 failure or a preview state change
even with incomplete translations. Its controls and statuses fall back to
English and report each missing label once. The Displays page shares the
fallback for failure and pending-preview notices.
The kit's `nk::Arrangement` reports displacements in the diagram's logical
coordinates. The Settings page owns the draft and applies snapping on release.
Keep the Display1 client dedicated to the visit so leaving the page releases
its preview lease. The shell displays a parentless Alert using Display1's
monotonic deadline and returns the choice to the original Settings connection.
Display1 owns automatic rollback. See `apps/settings/src/display/README.md`.
Sound (8g) uses `nk_platform::audio` for the ordered Audio1 graph shared
with the bar and Control Center. Subscribe before reading root properties and
managed objects. Apply sparse changes in bus order and discard the graph on
an owner change. Sound's dedicated connection lasts for the page visit. Its
controls carry the owner, graph generation and object path, and volume writes
respect the service's limit even when an external volume reads above it.
Sound opts in to live slider reports. Its writer keeps the newest pending
drag value per owner, path and control, and preserves release writes.
Balance is offered only on capable outputs. Profiles belong to devices, ports
to endpoints, and app routing uses the playback stream's requested target.
Keep dropdown choices bound to their ordered object paths so a graph update
cannot retarget a stale selection.
Network (8g) uses `nk_platform::network` for Network1 snapshots, AP
selection and saved profile matching shared by Settings and the shell.
Subscribe before hydrating and apply only newer revisions from the current
owner and epoch. Settings uses `GetIp` and `ApplyIp` with an explicit draft
and pins each action to the current service owner and request ID. The shell
owns the Network1 secret renderer. The explicit Wi-Fi profile editor sends
`ConnectProfile` when the user submits a hidden or WPA-Enterprise profile.
Use the kit's `PasswordEntry` and a portal-selected CA for PEAP and TTLS.
Its secret is never part of the view declaration, reader text or IME context.
Bluetooth (8g) reads Bluetooth1 through `nk_platform::bluetooth`, which shares
`nk_platform::document` (one ordered schemaVersion-1 document per service) with
Network. The shell renders pairing and file consent for the whole session;
Settings never calls `RegisterUi`. Pair and Connect carry an activation token
for the shell's prompt. While the page is shown it holds a discovery and a
visibility lease on its own connection, so leaving the page (which drops that
connection) ends both: never release them by hand from somewhere else. The
service keeps a held lease across the radio going off and on.
Apps (8h) reads Applications1 through `nk_platform::applications`, the reader
the dock uses. Each process keeps its own model and icon cache: the shell's is
`icon_memory`, Settings' lives as long as its Apps pages. A subpage's parent is
the manifest's `parent`; only pages the manifest does not declare (Clock, the
Startup apps picker) are in `undeclared_parent`, and no subpage is in the
sidebar. Startup apps is Applications1's XDG autostart preference, which the
session's XDG autostart runs at the next login. D-Bus-activated, terminal,
Flatpak and Snap apps cannot be added yet. Only the installed native Settings
is granted SetAutostart. Default apps is Applications1's `DefaultApps` and
`SetDefaultApp`; the categories and their types live in the daemon's
`applications/defaults.rs`, never in a page. GIO lists a type's apps from
`mimeinfo.cache`, not from the desktop files: a fixture must write that index.
App icons lists every app a person opens; an app's page (`apps/icons/<desktop-id>`,
`app_page`/`app_of`) is in `undeclared_parent`. Its own icon is the snapshot's
`IconOverrides`, from the off-actor icon audit (never a stat on the actor); a shared
legacy override is not the app's own. The image picker resolves the desktop ID
again in the current snapshot when the service owner agrees, even if the
frame's epoch changed. Catalogue writes still use the current owner and epoch.
Settings sends the image as a `file://` URI
(`nk_platform::file_chooser::file_uri`); `IconFor` says what the chooser is open for (an icon, a photo,
the wallpaper or its folder). Art is
keyed by size and asked again on an `IconRevision` change, the old kept meanwhile.
Sandboxed / Not sandboxed is `nk::Badge`: drawn, no focus, its text a label.
A Flatpak's page shows its permissions (`permissions.rs`), read and written where Flatseal
and GNOME Settings do, not through Applications1: the portal's PermissionStore (Ask = no
entry, so Ask deletes it) and `flatpak override --user` over metadata + override
keyfiles. The ID is the record's `OriginId`, checked as a Flatpak ID before any path or
argument. Its worker lives while the page is shown and follows the store's Changed and
inotify on the user overrides dir. `scripts/dev/permissions-probe.sh` runs it against the
real store and flatpak on a private bus; it is not in CI.
Users (8i) is `users.rs` over AccountsService on the system bus (`users/accounts.rs`, a
worker the page polls): the caller's own name and photo need no password, everything else
is polkit's `auth_admin`, so those calls carry `AllowInteractiveAuth` and have no time
limit, and `Denied` comes back as a row error. Another account is its own page
(`users/<uid>`, in `undeclared_parent`). The photo goes through the portal's file chooser,
then `nk::ImageCropper` in a dialog; the square is written to `~/.face` (256 px) and handed
to `SetIconFile`. Creating an account sends a crypt(3) hash from libcrypt, never the
password. Your OWN password is changed by `passwd`, as GNOME does, because AccountsService
would ask a standard account for an administrator's (`users/passwd.rs`): PAM reads ONE
line per prompt, so each answer is written only once its prompt has shown (an answer
written ahead is swallowed; the test's fake `passwd` reads that way). A dialog that sends
changes borrows the page's worker (`dialogs::Lent`) and hands back what it did not use.
Never test any of it against a real account: run the tests, not `passwd`.
AI (8k) is `ai.rs`. The six agent gates are ordinary Key rows: Config1 serves them
`writable: false` + `settingsOnly: true`, which `Key::writable()` counts as writable for
THIS window only (state-and-ipc.md, "The same registry on the bus"). Three facts sit at the
row's end: the MCP manifest path, how many settings agents may change (no row before the
first snapshot: "0" would be a claim), and "state is always readable". The Assistant's
groups (model and key, glow, file access) are neither drawn nor written (`ai::drawn`, also
in `editable`) until the Assistant is ported. A refusal (`Config1.Error.AccessDenied`)
shows `settings.native.denied`, never the daemon's text — so a dev build, which is not the
installed Settings, is refused the gates on screen. The Rust shell has no "agent may act"
bar indicator yet, only the Super+Shift+Esc kill switch; the strings no longer promise one.
`power.profile` is PPD's ActiveProfile on the system bus, announced by PPD's own
signals; Config1 tests set `DBUS_SYSTEM_BUS_ADDRESS` to their private bus.
`region.timezone` is timedated's, set asynchronously behind polkit: `Apply` answers the old zone and the new one is
announced when set. `region.language` and `region.regionalFormat` share the user's environment.d file.
The shell follows language changes live; apps inherit it at the next login.
Step 7c adds the six Desktop workspace-mode keys in Hyalo's `[workspaces]` layer; a
write also clears runtime modes so Settings wins, as TS did.
Read session/daemon/src/config/README.md for homes, followers, keyboard catalogue and
physical-session limits. A closed dropdown measures the selected text. Use
`.reserve_widest()` when choices must keep the trigger stable. Beside a growing
row title that leaves it short of room, `row_width_limit` caps its preference at half the
usable width; where both fit, both are whole. Keep
the arrow visible, allow ellipsis and preserve the full menu and semantic labels.
The popup measures its own rows. apps/settings/README.md distinguishes 7a fixture evidence
from 7b native-service checks. Reuse Session/Client,
the shared Editor and row_values conversions. Failed+Changed in one reply batch
keeps the failure after restoring the canonical value. Cancel unsent slider intent
on unmount/service loss, and base release commits on that control's capture, not
any pointer press. `Window::cancel_menu` is the generic external-context barrier:
commit it before handling input against replaced options. Idle Page rebuilds need
a model/appearance change; ordinary host commits still service internal requests.
The display field still leaves editing to its owner, including the CC's secret rules. Layer
hosts, editable fields, clipboard/IME remain later work. A conversion requires main↔main first,
named unstable captures, exact stable pixels and isolated mutation controls; never change the
CI harness to make a conversion pass.
A new token file goes into `scripts/export-tokens.mjs` AND `scripts/ci/settings-tokens-check.py`;
until the owner reinstalls, `/usr/share/nidara/settings-data` lacks it, so run tests and the
headless gallery against a fresh export (`node
scripts/export-tokens.mjs <dir>` over a copy of the installed data, then `NK_SETTINGS_DATA=<dir>`).
Both exporters take one folder or none (`build/settings-data`) and refuse an option; `--help`
prints the usage. An option used to be taken for the folder: a stray `--help/` export was committed.

**nk-view is the kit's one way to build, for apps too (#1079, `VIEW.md` §13).**
An app uses `nk::` and never `nk::shell` (the desktop's own surfaces). A change to the public API
is written in `toolkit/API.txt` with `node scripts/kit-api.mjs`, following `toolkit/STABILITY.md`.
Write pages in the short form (`nk::column![]`, `nk::text`, `nk::actions!`: `toolkit/VIEW.md` →
"The short form"); `toolkit/gallery/src/one_page.rs` and `plain_notes.rs` are written in it.
A new app starts from `nidara-new-app` (`toolkit/new-app/`, #1187): its templates are the files in
`common/`, `window/`, `sidebar/` and `document/`, plus a copy of the `nidara-app` skill (one text,
`.claude/skills/nidara-app/`, which the package ships as `new-app/skill`), with `@ID@`, `@NAME@` and `@KIT@` filled in and a leading
`dot-` turned into `.`. No build reaches them: after changing one, or renaming anything they use, run
`scripts/ci/new-app-check.sh`. An app's own words are `nk::strings!` (VIEW.md → "An app's words").
`nk::check_app!` (`crates/nk-view/src/check/`, VIEW.md → "Checking an app") is how an app's
`cargo test` tells its author, usually an agent, what is wrong. A mistake seen twice in apps
becomes a rule there, with the slip in `check/tests.rs`, rather than one more line of the skill.
`nk::check::Story` uses an app step by step (VIEW.md → "Using an app in its tests"), and
`toolkit/new-app/nidara-propose` turns what it lacked into an issue its author sends.
`NK_PICTURES=<folder>` makes the same test leave pictures. It is a variable and not an MCP tool on
purpose: every tool of `nidara-mcp` is in the context of every agent connected to it, whether or
not it makes apps. What only an app's author needs goes in the `nidara-app` skill.
What it says must be the app's to mend: a kit piece never takes a key an app would choose
(`cx.key("row")` met `"category/row"`; the drop-down's is now `inside`).
Which file to open or save is the model's `file_question`, and an app that edits files keeps an
`nk::assemblies::Document` (VIEW.md → "Files" and "A document"): it owns the questions about
changes, conflicts and failed saves. Write a file with `nk::files::save`, never `fs::write` over
what the person already had. The app's own data goes in `nk::files::data_dir(id)`, its messages
come from `WindowModel::foot` (VIEW.md §23), and what lies on glass over a page's text needs
`over_content()`: without a layer of its own the page's text shows through as if it were on top.
For a single-page window or a wizard, use `nk::run_window` (#1265) with
`WindowOptions` and a `WindowModel`. The Kit supplies the window loop,
standard glyphs and fonts, appearance refresh and recovery, sizing and focus
handoff. The Gallery shows a resizable page. About uses `fit_content` to size the
same window from its content and `ActivationRequest` to launch Settings from an action.
For a window with a sidebar, attach the layout in `configure_window`, return the list from
`sidebar` and the page's name from `title`; `shortcuts` holds the window's keys. A wizard can
build navigation in `decorate` and react to size and reduced motion in `update_window`. See
`toolkit/VIEW.md` §13.2 and `apps/installer/src/main.rs`.
For unsaved edits, keep the `nk::CloseRequest` in `WindowModel::close_requested`
until the decision is ready. Accept it to close or cancel it to continue editing.
An answer from another thread waits for the next event or idle poll. A client
using `run_woken` can call `Waker::wake` after sending the answer.
The default accepts both a compositor close and an unhandled Escape. In a
lower-level application, keep the request across a confirmation dialog so
repeated parent requests coalesce. A first request during an unrelated dialog
returns to the owner after that dialog. A final close or lost connection still
ends the modal loop. See `toolkit/VIEW.md` §13.2 and `toolkit/DIALOGS.md`.
An application window belongs to the kit's `nk_view::Window` (§13.2). At the lower level, the app keeps
its model, gives the window a `WindowContent` (sidebar, content, title, back/forward) on each change,
acts on the activations `event`/`idle` give back, and calls `commit` with its Page builder
at the end of the turn; Window owns retained rebuild scheduling and convergence.
The window owns the rest — the frame (`WindowChromeStyle`: the sidebar on a layer of its own over the
page with Settings' panel glass, the content scrolling under a header band whose graded blur
and glass buttons are layers, Hyalo's window controls on the user's side), the slide and the
narrow mode, the band moving the window, Escape, the reader (`nk_a11y::bridge::Bridge`), the
paint. Never wire layers, a frame or a sidebar by hand in an app: that is what made the
gallery's sidebar opaque while Settings' was glass (2026-11-13).
With the sidebar lifted and the header on its own layer, Window can crop the
transparent columns left of the content viewport from the root raster (#1244).
It keeps the scene's coordinates and emits a complete Wayland buffer. Check
fractional-scale pixels against the full raster when changing that paint path.
Window commits input and reader updates promptly and prepares its layers
after the input batch, when nk-wayland can submit another frame (#1262).
The layer-only path also waits for a root frame callback.
Every layer Window or the host paints keeps its last frame too: it is painted through
`Surface::repaint_layer` with an `nk_render::RetainedFrame` (`repaint_at`), so a sidebar,
band or blur whose pixels did not change is not rastered, copied or attached again (it may
still commit, for its position, material or viewport), and one that did damages only the
changed rectangles. Never go back to `paint_layer` with a fresh `Canvas` for a layer that
repaints each frame (#1262: it cost as much as the whole window while scrolling).
The root works the same way: `Application::paint` returns `nk_wayland::Painted`. A window
on `nk::Window` gives `Painted::kept` (the RetainedFrame's shared pixels and the few
rectangles that changed), so nk-wayland neither compares frames nor copies the whole buffer: each
buffer remembers what of it is stale and only that is copied. A painter of its own returns
`Vec<u8>` with `.into()` and is compared as before. Never copy the kept pixels to hand them
over: the `Arc` is released at once so the next frame writes in place (#1262).
`RetainedFrame` compares two frames piece by piece (a draw, or a clip, fade or zoom with all it
holds), so what comes or goes repaints its own place; the random-scene test in `retained.rs`
proves the pixels are a whole paint's. A new paint command that opens a scope must be added to
`siblings` there, and any new command to `Command::moved` (without it a scrolled page paints it
again on every step). A scrolled page moves the pixels it has (`Canvas::scrolled`, which the view
calls): never compare those frames byte for byte, a pixel may be 1 of 255 apart. Costs: `toolkit/VIEW.md` → "What one change costs to draw".
A component that fails preparation logs once and leaves an empty layout slot. Its controls
and reader nodes stay absent until a later build succeeds. Window retries AT-SPI
publication after two seconds when the bus or registry is lost, including while idle.
A rejected snapshot leaves the last valid tree available to the reader.
A local chrome layer failure retires the three layers together and moves painting and
pointer input to the root. A local popup failure dismisses the menu and restores eligible
owner focus. A malformed scale update leaves the popup at its last usable scale.
An unusable configure dismisses its own popup in either transport. A text rasterization
error reports the affected node while the view draws the
rest. A local failure in an Window dialog cancels the draft and restores the parent's
reader publication and eligible launcher focus. Parent-loop and connection failures
propagate. Settings prepares each dialog before lending account state or changing
the parent's pictures. Invalid dialog options, a failed file chooser start, and an
invalid returned font choice log the failed action while the parent remains usable.
After the first valid frame of an ordinary Window, the bar, the dock or Apps,
nk-wayland keeps the committed pixels through a local repaint failure and retries
the latest state after 250 ms.
A malformed keymap or server control layout leaves the last valid map or layout in use.
Settings, About, the display selector and the file chooser use
`nk::WindowAppearance` to keep the applied look through a failed portal update.
Their app-modal dialogs poll the same reader and update with their parent. A signal
starts one background read with a two-second deadline. A failed read or token
selection retries after one second, even without another signal. The first look
requires valid portal data and tokens.
An app on `nk::run_window` returns its open dialog from `WindowModel::dialog` (`About::over` and its
like, or `nk::WindowDialog::new`: VIEW.md, "Dialogs (#1187)"). A new ready-made dialog gets its
`over` (`nk_view::window_dialog`) and its `Labels::system` (`crate::system_words`) with it.
A dialog's answers are `DialogButton::cancel`, `accept`, `destructive` or `new` (id, label), plus
`.enabled(..)`: the kit orders and colours them (`toolkit/VIEW.md` → "Modal dialog and alert").

Wi-Fi, Bluetooth and polkit prompts and system alerts use
`WindowAppearance::start_dark`.
The fixed skin applies at launch and on refresh, while other appearance
settings follow the portal. A failed refresh leaves an open prompt usable.
System alert countdowns continue through appearance failures.
Bar and dock menus use the same reader through `nk::AppearanceRefresh` with
their shell-specific font and tokens. They keep the current look while a
refresh runs and apply the replacement between popups.
See the native window exit paths in `toolkit/WINDOW-ERRORS.md`.
The shared view layout retains measured subtrees while their expanded content, width and
layout inputs hold. It places the current tree against the current scroll offsets and clips
(`VIEW.md` §3).
The text cache retains the final centred or end-aligned fit for its original width
and reuses the measured width of unchanged reservation samples.
The Wayland root reports changes relative to the last submitted buffer in device pixels.
It fills each released buffer completely, since the pool can return an older frame.
Window retains its root paint commands and pixels. When the raster geometry and
paint scopes match, replay bounds include both the old and new draws that changed
(`toolkit/CONTRACT.md`, nk-render). A changed clip, transform or opacity scope takes
the full paint path.
**Glass only for what lies over content** (sidebar, menu, popover, tooltip, button); a page's
section is `nk::Group`, not a pane. A button IN a page's content is `nk::Button` (no glass:
Settings' row button from `button.json`, painted by nk-view); only one OVER content (the band, a
toolbar over a page) is a control in a pane. A ROW of a group has no glass either, and nk-view
paints its hover, press and marked wash itself (Hyalo draws washes
only on glass; never extend the protocol for this — `VIEW.md` §4 "Off glass"). A disabled control
with an action draws its content in `--nidara-text-disabled`; a marked row holding a switch is
not lit. **How every component behaves is `VIEW.md` §13.4** (owner, 2026-11-12): three layers —
mechanism (fixed), property (the app's, with a default), look (tokens) — never mixed; the control
responds, not its row; the owner's product defaults are the table there. Read it before building
or changing a component. Glyph names in a view are
`nd-…` WITHOUT `-symbolic` (nk-icons appends it; with it nothing is drawn and the log says "no
drawing for icon"). **The gallery (`nk-gallery`, installed as `nidara-kit-gallery` with its own
entry in Apps) is where a component is proven**: a page per component with its states side by side
(`Control::shown`, gallery only), and `toolkit/gallery/catalogue.json` says where each catalogue
entry stands, naming its `nk::` types (`"nk": [...]`), which the page shows under its title. A
component is done when it is in nk-view or nk-library with a page there. **Enforced** (#1156): the gallery's
`every_public_component_of_the_kit_is_on_a_page` test fails when a public component of either crate
(`pub use widgets::{…}`, `file_views::{…}`, the window and font types) is on no page, or when the
catalogue names a type the kit lacks. Every `view` entry needs a page and at least one
`nk::` type of its own. For a built-in feature, name the host or assemblies that provide it
even if another row on the page already names them. The header shows each type once.
A new component and its page land in the same PR.
**A kit name says what the piece is, never who used it first**: `nk::ListRow` was
`nk::SettingRow` until #1156, though any app uses it for any list. Check it with
`toolkit/gallery/check-headless.sh` (on the shared private harness: pages opened by a reader,
screenshots at 1 and 1.25, the live samples driven, an inert control that must be caught); look at
the screenshots, not only the PASS lines. Content that forms (a `Revealer`'s, a deck's page) joins
the reader tree only past half its opening (`transition::formation`, alpha 0 before): an oracle
that looks for it waits, never samples once after the press.

**Its page shows its code.** `toolkit/gallery/src/examples.rs` has a module named as each page: the
shortest working code of its pieces, compiled with the gallery, shown folded at the top of the page
with a Copy button, followed by what each piece takes (read from `API.txt`, with `code.rs`). A new
piece adds its few lines there: `every_page_shows_the_code_of_its_pieces` fails without them. It
ships as `/usr/share/doc/nidara-kit/examples.rs`; read it first to learn how a piece is written.

### Calendar (VIEW.md §38)

Use `nk::Calendar` for a single civil date. Rebuild with the returned ISO
`Value::Text` parsed as `nk::calendar::Date`. Supply the local weekday order,
heading, navigation labels and today's date from the app. The kit handles month
lengths, keyboard navigation and a reader's checked day. A month only to look at, as the
notification centre's, is `nk::Calendar::month`: never build a second calendar.

### Plain documents (VIEW.md §39)

Use `nk::TextView` for a plain multiline note. Apply the whole `Value::Text`
on change and keep the key stable for that document. A different model value
starts new editor history. The component owns wrapping, scrolling, line and
paragraph navigation, and handles Enter before the dialog default. Its
`Component::scroll` lets the enclosing view scroll at either end. Keep
single-line field normalisation and password handling separate.
