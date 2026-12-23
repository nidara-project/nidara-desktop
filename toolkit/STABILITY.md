# What the kit promises an app

An app depends on one crate, `nidara-kit`, and writes `nk::`. This page says what it can count on
(#1187).

## What is promised

Every name of `nk::` **outside `nk::shell`**, written out in `API.txt` beside this file: the
pieces, `nk::assemblies`, `nk::prelude`, `nk::menu`, `nk::files`, `nk::calendar`,
`nk::constraint`, `nk::diagnostics` and `nk::check` (what it finds wrong may grow in any version).

- **It is one list, chosen by name.** `crates/nidara-kit/src/lib.rs` names each item; nothing is
  public because a crate underneath happens to export it. Adding a name is a decision.
- **`nk::shell` is not promised.** It is for a program that puts views on surfaces of its own: the
  desktop's shell and lock screen, with their hosts, tiles, notification card and icon grid. An
  app's window does that work for it. An app that finds it needs something there has found
  something missing from the kit: say so.
- **The `nk-*` crates are not promised.** They are how the kit is made. An app names none of them.
- **How it looks is not promised.** Measures, colours, glass and motion are Nidara's, and follow
  the person's settings; they change with the desktop, for every app at once. An app chooses
  pieces and their variants and never paints over them.

## How it changes

The version is `nidara-kit`'s (`toolkit/Cargo.toml`), apart from the desktop's.

| Change | Until 1.0 | From 1.0 |
|---|---|---|
| A new piece, setter or method with a default | 0.x.**y** | 1.**y** |
| A name removed or renamed, a signature changed, a new variant or field where an app could be matching or building one | 0.**x** | **x**.0 |

- **Nothing goes without notice.** What is to be removed is marked `#[deprecated]` for at least one
  desktop release, with what to write instead in the note, and still works meanwhile.
- **1.0 waits** until apps made outside this repository have used it. Before it, the table's
  middle column is the promise.
- **An argument's name** is in `API.txt` to be read. Changing one breaks no app.

## How it is kept

`node scripts/kit-api.mjs` writes `API.txt` from the code; `--check` fails when the two differ, and
the nightly run does that. So a change to the API is a line in the diff, never a surprise: whoever
makes it runs the script, commits the file, and for a line that is gone follows the table above.

## How an app gets it

`nidara-new-app "My App"` creates one that already runs, with this in its `Cargo.toml` (in this
repository, `toolkit/new-app/nidara-new-app`). By hand:

```toml
[dependencies]
nidara-kit = { git = "https://github.com/nidara-project/nidara-desktop", tag = "v0.15.0" }
```

Use the tag of a desktop release from the first that carries this file. What the kit reads while
the app runs (the tokens, the system's own words and the icons) is the `nidara-kit` package of
Arch: an app's package depends on it. crates.io waits for the crates to take their public names
(#1187).
