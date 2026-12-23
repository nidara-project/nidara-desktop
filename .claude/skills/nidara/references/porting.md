# Porting a GTK or SwiftUI app to the Kit

How to translate an existing app's interface into `nk::` code, by hand, with an agent, or with
the `.ui`/Blueprint translator (#1275). The map of components is
`toolkit/gallery/catalogue.json`: each entry names its `nk::` types and what GTK4, AppKit and
SwiftUI call the same piece. This file holds the RULES that the map cannot: how properties,
signals, bindings and layout carry over.

Read `toolkit/VIEW.md` §13 first. The rules below assume its model.

## The one change of model

GTK builds widgets once and mutates them. The Kit, like SwiftUI, derives the whole tree from the
app's model on every change:

| GTK | Kit |
|---|---|
| A widget object holds its own state | The app's struct holds it; the tree is a pure function of it |
| `gtk_widget_set_visible (w, FALSE)` | The node is not in the tree (`if` around it) |
| A signal handler mutates other widgets | `act()` changes the model; the next frame rebuilds the tree |
| `g_object_bind_property` | Read the same model field in both places |
| A `GtkListItemFactory` `setup`/`bind` | `ListSource` returns the row for an index; the Kit builds only the visible range |

So a port never translates handler BODIES line by line. It lifts the state they mutate into the
model, and the handlers become `match` arms on the action name.

## Identity: keys

Every node takes a `Key`, unique in the window. Derive it from the GTK `id` when there is one
(`id: "rename_entry"` → `"rename/entry"`), else from the path of parents. Rows of a list use the
model's id, not the index: `ListBox::with_keys` and `ListView::with_keys` (#1269) keep the
selection on the item while the list is filtered or sorted. A key that changes between frames
loses focus, the text editor and the scroll position, so never put a counter or a translated
string in one. What keeps nothing (text, rows, columns) needs no key: `nk::text`, `nk::row![]`
and `nk::column![]` are named by their place.

## Components

Look the class up in `catalogue.json` by its `gtk` field. libadwaita rows map by meaning:

| libadwaita | Kit |
|---|---|
| `Adw.ApplicationWindow`, `Adw.Window` | `nk::Window`; a one-page app: `nk::run_window` |
| `Adw.ToolbarView` + `Adw.HeaderBar`, `Adw.WindowTitle` | The Kit's frame: `Page { title, can_back, can_forward }`. Never build a title bar |
| `Adw.Dialog`, `Adw.PreferencesDialog` | `nk::assemblies::Dialog` |
| `Adw.AlertDialog`, `Adw.MessageDialog` | `nk::assemblies::Alert` |
| `Gtk.FileDialog`, `Gtk.FileChooserNative` | `nk::FileQuestion` from the window's model; an app that edits files, `nk::assemblies::Document` (VIEW.md, "Files") |
| `Adw.PreferencesPage` | `nk::Scroll` around a `nk::Column` |
| `Adw.PreferencesGroup`, `Gtk.ListBox` (boxed) | `nk::Group` |
| `Adw.ActionRow`, `Adw.PreferencesRow` | `nk::ListRow` (`subtitle`, `leading`, `trailing`) |
| `Adw.SwitchRow` | `nk::ListRow` with a trailing `nk::Switch` |
| `Adw.ComboRow` | `nk::ListRow` with a trailing `nk::DropDown` |
| `Adw.EntryRow`, `Adw.PasswordEntryRow` | `nk::Entry`, `nk::PasswordEntry` |
| `Adw.ExpanderRow` | `nk::Expander` |
| `Adw.ViewSwitcher`, `Adw.ToggleGroup`, `Gtk.StackSwitcher` | `nk::SegmentedControl` |
| `Adw.NavigationView` (and its `NavigationPage`s) | `nk::NavigationStack` over a path the app holds: `nk::NavigationPage::new` for the top, `lazy` under it; `tag` becomes the page key (VIEW.md §21) |
| `Gtk.Spinner`, `Adw.Spinner` | `nk::Spinner` at a size; show it while the work runs, leave it out after (VIEW.md §22) |
| `Adw.Breakpoint`, `Adw.MultiLayoutView` (its `Layout`s and `LayoutSlot`s) | `nk::Adaptive`: one form per layout or per breakpoint's setters, at the width class the condition meant (never its pixels); a slotted child keeps one key in every form (VIEW.md §24). The translator does `MultiLayoutView`; a `Breakpoint`'s setters are ported by hand |
| `Adw.ToastOverlay`, `Adw.Toast` | `nk::ToastOverlay` around the content, with the `nk::Toast` the app's model has on show; dismiss it on its `dismiss` action (VIEW.md §23) |
| `Adw.StatusPage` | `nk::EmptyState`: `description`, `child`, `.loading()` for a page still loading |
| `Gtk.ColumnView` (its `ColumnViewColumn`s); `Gtk.TreeExpander` over a `Gtk.TreeListModel` | `nk::Table` over the rows the app holds in their current order: a `nk::TableColumn` per column (`.sortable()` where it has a sorter), `.sort(..)` with the app's `nk::TableSort`, `.opens(..)` for a tree whose open rows the app flattens; the expander is drawn by the table and its child becomes `TableSource::cell` (VIEW.md §25) |
| `Gtk.DrawingArea` (and an app's subclass of it, `BaobabRingschart`) | `nk::DrawingArea::painted` at its `content-width`×`content-height` (`.grow()` where it expands): its draw func becomes the painter, its Cairo calls `nk-render`'s from `DrawingAreaFrame::origin`, its colours the frame's `ink`; give it a name and a description for readers (VIEW.md §12.3) |
| `Adw.TabView` with its `Adw.TabBar`; `Gtk.Notebook` | `nk::TabView` of `nk::Tab`s: the tabs the app holds, the one on show with its page and the rest `lazy`, `.close(..)` when they close (a notebook's do not), the bar dropped because the strip is the view's; a notebook's tab labels become the tabs' titles. |
| `Adw.TabOverview`, `Adw.TabButton` | `nk::assemblies::TabOverview::new(open, toggle, name).over(tab_view)` on the view it held, `.new_tab(..)` and `.search(..)` when it had them; `nk::TabButton::new(key, name, count, action)`. The app holds whether it is open and closes it when a tab is chosen; the pictures of the pages are the Kit's (VIEW.md §30) |
| `Gtk.Stack`, `Adw.ViewStack` (and their `StackPage`s) | `nk::PageDeck` of `nk::DeckPage`s: the page on show with its content, the rest `lazy`; `visible-child-name` becomes a model field (VIEW.md §20) |
| `Adw.ButtonContent`, `Adw.ButtonRow` | `nk::Button` (`with_child` for icon and label) |
| `Adw.SplitButton` | `nk::MenuButton` |
| `Adw.ShortcutsDialog` (`Adw.ShortcutsSection`, `Adw.ShortcutsItem`); `Gtk.ShortcutsWindow` | `nk::assemblies::ShortcutsDialog` of `nk::assemblies::ShortcutsSection`s of `nk::assemblies::Shortcut`s, shown when asked (VIEW.md §29) |
| `Gtk.ShortcutLabel` | `nk::ShortcutHint` (the same accelerator syntax) |
| `Adw.Bin`, `Adw.Clamp`, `Adw.BreakpointBin` | Drop the wrapper; keep its child |

What has no Kit piece yet stops the port at that node. Mark it, do not imitate it with another
component (the owner's rule: a missing piece is created in the Kit, never covered by an adapted
one). Of what #1275's inventory of Nautilus, Baobab and Clocks found missing, the popover (§28),
the shortcuts dialog (§29) and the tab overview (§30) are now in the Kit.

An app's own widget (`$NautilusPathBar`, `BaobabRingschart`) is not translated: find the Kit
piece that does the same job (`nk::assemblies::PathBar`; Baobab's ring chart and treemap, which paint
themselves, are `nk::DrawingArea::painted`) or, failing that, it is a missing piece too.

## Properties

| GTK property | Kit |
|---|---|
| `label`, `title`, `subtitle` | The constructor's text argument; `ListRow::subtitle` |
| `icon-name` | `nk::Image` with the matching `nd-*` interface name (`assets/icons/nidara/SPEC.md`), never a freedesktop name |
| `orientation` | `nk::Row` (horizontal) or `nk::Column` (vertical) |
| `spacing` | `.gap(Space)`: the nearest token (4 px steps: `S1` = 4 … `S10` = 40) |
| `margin-*` | No per-widget margin: `.padding(Padding)` on the parent stack, or wrap in a `Column` |
| `hexpand`, `vexpand` | `.grow()` |
| `halign`, `valign` | The parent's `.justify()` (main axis) and `.align()` (cross axis), or a `nk::Spacer` |
| `width-request`, `height-request` | Usually drop: the Kit sizes from content and tokens. `.width(px)` only for a measured reason |
| `visible` | Leave the node out of the tree |
| `sensitive` | `.enabled(false)` |
| `tooltip-text`, `tooltip-markup` | `.tooltip(text)` on the node; markup is dropped, a tooltip is plain text (VIEW.md §27) |
| `ellipsize`, `wrap`, `max-width-chars` | `Label::lines(n)`, `Label::wrap()` |
| `use-markup` | Split into labels with their own `TextStyle`; the Kit has no markup |
| `use-underline` (mnemonics) | Drop the underscore. The Kit has no mnemonics yet |
| `css-classes`, `name` used for CSS | Drop. The look comes from the Kit's tokens, never from the app |
| `accessible-role`, `labelled-by` | The Kit derives roles and names; `.description()` for what a reader says after the name |

**Pixels become tokens, never literals.** Round every pixel value to the nearest `Space`, and say
so in the port's notes when the rounding moves something by more than 2 px. A colour, a radius or
a font size in the source is dropped: the Kit's tokens decide them, and the user's appearance
changes them.

**Only a label chooses its type.** Each `nk::Label` takes an `nk::TypeStyle`
(`nk::TypeStyle::BODY`, or `(Type::Title2, Weight::Bold)`). Map GTK's title classes and
libadwaita's `title-*`/`heading`/`caption` to the matching `Type`. Every other piece brings its
own (`toolkit/VIEW.md` → "Every piece brings its type"): drop the classes a port finds on them.

## Signals and actions

| GTK | Kit |
|---|---|
| `clicked`, `activate`, `toggled` | The constructor's action name; `act()` matches `a.action` |
| `action-name: "win.rename"` | The action string `"rename"`. The `app.`/`win.` scope has no Kit equivalent yet |
| `changed` on an entry | The entry's `changed` action; the text arrives in `a.value` |
| `notify::selected` on a dropdown | The dropdown's action; the choice arrives in `a.value` |
| `entry-activated` | `Entry::submit(action)` |
| Accelerators (`accelerator`, `Gtk.Shortcut`) | `WindowModel::shortcuts`: `nk::WindowShortcut::new("<Control>s", Do::Save)`, GTK's syntax |
| `gtk_widget_grab_focus` after an action | `ActivationRequest::focus(key)` |

Declare the actions once with `nk::actions!` and match `action.of()` rather than strings
(`toolkit/VIEW.md` → "The short form").

The value comes back typed (`nk::Value::Bool`, `Number`, `Index`, `Text`…). Keyed lists send the item's key
as `Text`.

## Strings

Every translatable string (`translatable="yes"`, `_("…")`) goes in `i18n/<code>.json`, read with
`nk::strings!` (`toolkit/VIEW.md` → "An app's words"). Bring the original's translations across:
`{name}` for its `%s`, and `.one`/`.few`/`.many`/`.other` for its plurals. `nidara-new-app` leaves
the files in place to start from.

## What a port delivers

1. The `nk::` code, and a model struct that holds what the GTK widgets held.
2. A notes table like `toolkit/gallery/HIPSTAPAPER.md`: each behaviour of the original, how the
   Kit does it, and whether that is direct, adapted or missing.
3. Each missing piece as an issue against the Kit, or a link to the existing one.
4. Original sources are read, never copied. Name their licence and revision; use original code
   and fictional data.

## The translator prototype: `toolkit/porting/ui2nk.py`

It reads `.ui` (GtkBuilder XML) and Blueprint files and applies these rules. Python 3 standard
library only, no `blueprint-compiler`.

```bash
toolkit/porting/ui2nk.py FILE...             # a Rust sketch of each view
toolkit/porting/ui2nk.py --report FILE...    # how much came across untouched
toolkit/porting/ui2nk.py toolkit/porting/example.blp
```

The sketch does not build on its own. Values the widgets held become `m.<field>` reads on the
model you write, handlers become action names, and each missing piece is a `// MISSING` note. A
node it translates with a property it does not know carries a `/* TODO … */`. The report also
counts objects inside a translated piece that it does not descend into yet (a button's own child,
a row's prefix), so a high share cannot hide them. First measurements, on the sources read for
#1275, after the Page deck, the Navigation stack, the Spinner, the Empty state, the Toast and the
Table: 80 % of the nodes the Kit must express come across untouched in Nautilus's interface files
other than its shortcuts dialog (72 % before those pieces), and 56 % in Baobab (38 % before, 49 %
before the Table; what is left there is mostly its shortcuts dialog and split view). The drawing
area (#1273) moves neither: their drawing areas are built in code, not in interface files. With Tabs (#1275) the translator also goes into what an app's own widget holds (Nautilus's
window is wrapped in its shortcut manager, and was not counted at all before): Nautilus stays at
80 %, now over 355 nodes instead of 293, its tab view among them. With the Tooltip (#1275) the translator
carries `tooltip-text` and `tooltip-markup`, which it used to drop: 22 of the 46 tooltips in
those files, the rest being on nodes it does not translate yet. With the shortcuts dialog (#1275,
VIEW.md §29) it translates `Adw.ShortcutsDialog`, its sections and items (an item named by its
action takes the app's accelerator for it) and `Gtk.ShortcutLabel`; checked on a sample file, not
yet re-measured on Nautilus's and Baobab's sources. With the tab overview (VIEW.md §30) it translates
`Adw.TabButton` and leaves a note on the `nk::TabView` an `Adw.TabOverview` held; checked on a
sample file only, like the shortcuts dialog.
