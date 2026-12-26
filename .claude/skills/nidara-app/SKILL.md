---
name: nidara-app
description: How to make, change and finish an app for the Nidara desktop on its kit (nidara-kit, written `nk::` in Rust). Use it when someone asks for a new app or tool with a window on Nidara, or when working in a project whose Cargo.toml depends on nidara-kit. Not for the desktop itself (bar, dock, Settings, the kit): that is the `nidara` skill.
---

# Making a Nidara app

An app is Rust and one crate, `nidara-kit`, written `nk::`. The kit brings the look, the window,
the keyboard, the screen reader and the person's accent, mode, contrast and text size. The app
brings what it knows and what it does.

## Where to look things up

Beside the kit's documentation, `/usr/share/doc/nidara-kit/` (in a checkout of Nidara, `toolkit/`):

| To know | Read |
|---|---|
| How a piece is written | `examples.rs` (`gallery/src/examples.rs`): short working code of every piece, by topic. **Start here** |
| Every name with its signature | `API.txt`: `grep '^nk::ListRow' API.txt` |
| Why and in detail | `VIEW.md`: search for the piece's name. It is long: never read it whole |
| What it looks like | run `nidara-kit-gallery`; `--page=button` opens one page |
| The icons there are | the names in `/usr/share/nidara/assets/icons/nidara/scalable/` (`assets/icons/…`), without `-symbolic.svg` |

Never guess a name or a signature: `grep` it. What is not in `API.txt` does not exist.

## Start

1. **Say what the app is in one sentence**, and list what the person can do in it. That list is
   the actions; what must be remembered between them is the model.
2. **Choose its shape** and create it:

   | Shape | For |
   |---|---|
   | `window` | one page: a tool, a form, a short list |
   | `sidebar` | several pages, or a list of things and the one that is open |
   | `document` | the person's own files, opened, edited and saved |

   `nidara-new-app "My App" --shape window` (`toolkit/new-app/nidara-new-app` in a checkout). It
   runs from the first moment: window, words in two languages, launcher, icon and Arch package.
3. Read what it created. It is small, and it is the pattern for the rest.

## How an app is put together

```
the person does something → activate(action) changes the model → content() describes the page again
```

- **The model is one struct**, and it holds everything the page depends on: the data, what is
  typed so far, which page or row is open, which question is waiting. A piece keeps nothing the
  app needs.
- **`content` only describes.** It reads the model. It never saves, asks or computes for long.
- **`activate` is where things change.** It returns true when the page must be built again.
- **Keep the rules out of the window.** What the app knows (`src/store.rs`, `src/…`) has no `nk::`
  in it, and has tests. `main.rs` turns it into a page.
- **Actions** are declared once with `nk::actions!`. The names in quotes do not change later:
  menus, shortcuts and agents use them.
- **Keys.** A control, a field and a list have a key of their own, unique in the window. A row's
  comes from the thing's own id, never from its place in the list or its text. A field that turns
  to another thing gets another key (`text/<id>`), so the cursor and undo are not the other's.

| The window needs | The model returns it from |
|---|---|
| A question before losing something | `alert`, answered in `answered` |
| A form, About, a font, a colour, the list of shortcuts | `dialog` |
| Which file to open, or where to save | `file_question`, answered in `file_answered` |
| Keys for its actions | `shortcuts` |
| A menu on the secondary button | `context_menu`: what can be done with what is under it |
| Things dragged from one place to another, or to another app | `drag`, `drop_over` and `dropped` |
| To ask before it closes | `close_requested`: keep the request, accept it later |
| A message that goes by itself ("Deleted", with Undo) | `foot`: `nk::ToastOverlay::foot`, always returned |
| Results from the background | `poll` |

What is returned from `alert`, `dialog` or `file_question` is open. Clear the state that returns it
when the answer comes, or it opens again.

## What every app has to get right

- **Its data** goes in `nk::files::data_dir("<id>")`. Write with `nk::files::save`, which never
  leaves half a file; never `fs::write` over something that was there. Save when it changes, so
  there is nothing to ask on closing. A file that does not read is told to the person and kept,
  never replaced by an empty one.
- **The person's own files** are the `document` shape: `nk::assemblies::Document` asks about
  unsaved changes, conflicts with other apps and failed saves.
- **Nothing slow in `activate`, `content` or `poll`**: the window would stop. Start a
  `std::thread`, send the result through an `mpsc` channel, read it in `poll` with `try_recv`, and
  return a short `poll_interval_ms` (100) only while one is running. A thread does not wake the
  window by itself. The page says it is working (`nk::EmptyState::loading`, `nk::Spinner`).
- **An error is shown, in words the person can act on**, where it happened:
  `nk::InlineFeedback::error` under a field, `nk::Toast` for something that failed on its own, an
  `Alert` when they must decide. `eprintln!` alone tells nobody.
- **Words** are in every file of `i18n/`, never in the code: `t("key")`, `tf` with values, `tn` for
  a count. The order of a date or a price is words too: `"date": "{day}/{month}"` in one language,
  `"{month}/{day}"` in another. `nk::strings::decimal_mark()` is the person's `,` or `.`; money is
  kept in cents, never as a decimal. Today is `nk::calendar::today()`.
- **Agents and screen readers** use the names of the controls. Name each by what it does, a
  button with only an icon too.

## How it should look

The kit decides colours, sizes, corners and motion. Do not work around it: no colour or measure of
your own, no drawn control, no title bar, no page that imitates a dialog. `nk::shell` is the
desktop's, not an app's. For a real drawing (a chart, a canvas) there is
`nk::DrawingArea::painted`, with the inks it is given.

**When the kit lacks something**, or does it badly, do not imitate it with another piece. Say so,
and write it down: `nidara-propose "A list that can be reordered"` leaves a page to fill in
(`toolkit/new-app/nidara-propose` in a checkout), and `--check` says when it is ready. The best part
of it is the call you would have liked to write. Never send it: show it to the person, and give them
`nidara-propose --open <file>`, which opens it in their browser for them to send. Go on with what
does not need it.

What the app does choose:

- **Room:** `Space::S4` round a page, `S3` between its parts, `S2` between what goes together.
- **Lists and settings** go in an `nk::Group`, one `nk::ListRow` each; `nk::Section` gives a group
  its title. The control of a row goes at its end (`trailing`).
- **One main action** per page or dialog in the accent (`ButtonAppearance::Default`). A red one
  only for what is lost for good.
- **Buttons say what they do**: "Delete", "Save", not "OK" or "Yes". The kit orders a dialog's.
- **Ask only before losing something** that cannot come back. If it can be undone, do it and offer
  "Undo" in an `nk::Toast`.
- **An empty page explains itself**: `nk::EmptyState` with what will be here and the button that
  begins.
- **A button that cannot be used now is disabled**, not hidden; a part that does not apply is not
  there.
- **A form** is a `dialog` when it adds or edits one thing, and a page when it is what the app is
  for. Its main button is disabled until it can be accepted.
- **Glass** (`Frame::glass`) is for what floats over content, never for a card on a page.

## Before saying it is done

1. `cargo fmt`, `cargo clippy --all-targets -- -D warnings`, `cargo test`. The app came with
   `nk::check_app!` in `main.rs`, which is part of `cargo test`: it reads the code (words not in
   `i18n/`, a colour of its own, `fs::write`, waiting in the window) and uses every control of the
   window, in every language and in a narrow one. **Give it every state the app can be in**: each
   page, with nothing, with a lot, each `dialog` open, an error shown. Mend what it says; do not
   take a state out to make it pass. `// check: allow, <why>` keeps a line that is right as it is.
2. **Tell its stories**, one test for each thing the person can do, from start to end. It uses the
   app as they would, with no desktop, and stops where they could not go on:

   ```rust
   nk::check::Story::new("adding", window(), app)
       .click("add")
       .write("what", "Bread")
       .choose("category", "Food")
       .answer("save")              // a button of the dialog or the alert that is open
       .sees("Bread")
       .picture("added");           // with NK_PICTURES
   ```

   `println!("{}", story.read())` says the window in words, every control with its key: cheaper than
   a picture, and the way to know what to click. `key("Tab")`, `file(path)`, `until(|app| …)` for
   the background, `close()`; the rest is in `VIEW.md`, "Using an app in its tests".
3. Tests for the app's own rules: saving and reading back, a broken file, what is computed. Their
   files go in a folder of the test's own: `Store::open(path)` takes the path, and only `main`
   asks for `data_dir`.
4. **Look at it**: `NK_PICTURES=target/pictures cargo test every_window_works` leaves there a picture
   of each state, light, dark, narrow and in each language, and opens nothing on the person's
   screen. Open the few that matter (`<state>.png` first), not all. They have no glass.
5. **Open it and use it**, every action, with real and with no data. The tests do not see whether
   it is clear or good-looking, nor feel how it moves. Never
   try it on what the person has saved: `XDG_DATA_HOME=$(mktemp -d) cargo run`.
6. Do everything once with only the keyboard: Tab, arrows, Enter, Escape.
7. `data/<id>.desktop` says what it is (`Comment`, `Categories`), `data/<id>.svg` is an icon of its
   own, and `packaging/PKGBUILD` has its description and the licence the person chose.
8. Tell the person what works, what you could not try and what is missing, with its proposals.
