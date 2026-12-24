# Kit

*Checked against the code on 2026-12-24.*

## What it is

What GTK and libadwaita are to GNOME, or SwiftUI to a Mac: the pieces every window and every
surface is made from, with their look, their keyboard and their voice for the screen reader. There
is one kit, for the desktop and for apps.

## Where it lives

| Piece | Where |
|---|---|
| How each piece works: the toolkit | `toolkit/crates/nk-view/` |
| Nidara's own pieces and ready-made assemblies: the library | `toolkit/crates/nk-library/` |
| The one name an app writes, `nk::` | `toolkit/crates/nidara-kit/` |
| What is under them: window, text, drawing, reader, icons | `toolkit/crates/nk-wayland/`, `nk-text`, `nk-render`, `nk-a11y`, `nk-icons` beside it |
| Colours, sizes, spaces, motion | `toolkit/tokens/*.json` |
| Every piece, shown and with its code | the gallery, `toolkit/gallery/` |

How to work on it: `toolkit/VIEW.md`. Glass: `toolkit/GLASS.md`. Dialogs: `toolkit/DIALOGS.md`.

## What is decided

| Decision | Date | What follows |
|---|---|---|
| A Nidara app is not repainted by somebody else's theme | 2026-09-20 | A person changes accent, light or dark, contrast and font, and that reaches every app |
| One kit for the desktop and for apps | 2026-11-12 | The desktop exercises every day what an app depends on |
| Only pieces of the kit, never one made by hand | 2026-11-12 | A missing piece is added to the kit first, then used |
| Every piece has a level: platform, element, widget, assembly | 2026-12-06 | A piece uses only the levels below its own |
| Toolkit and library are two packages, one way only | 2026-12-23 | The library uses the toolkit; the reverse does not compile |
| Content is never glass | 2026-12-23 | Glass is for what floats over it |

## What it gives, and who relies on it

| What | Decided in | Who relies on it |
|---|---|---|
| The names an app may use | `toolkit/API.txt`, with the promise in `toolkit/STABILITY.md` | Every app |
| Pieces for surfaces, `nk::shell` (not promised to apps) | `toolkit/crates/nidara-kit/src/lib.rs` | Shell, login and lock |
| The tokens, exported and installed | `scripts/export-tokens.mjs` | Every program, Hyalo's glass |
| The person's appearance, live | `toolkit/crates/nk-platform/` | Every program |
| Names and roles for the reader and for agents | `toolkit/crates/nk-a11y/` | Orca, [agents.md](agents.md) |

## What it needs from the others

| From | What | If it changes |
|---|---|---|
| Compositor | Glass, layers and window buttons, `protocols/` | Both ends change together |
| Session | The appearance, from the settings portal, `bin/nidara-portal` | Every open window would keep the old one |
| Everyone | Icons from `assets/icons/`, words from `i18n/locales/` | A missing one is a hole in every program |

## If you touch this, also look at

- **A token:** light and dark, more contrast, large text, and the programs outside the kit's
  folder: shell, Settings, login, installer.
- **A piece:** its page in the gallery, keyboard, reader, 360 px wide, the 12 languages.
- **A public name:** run `node scripts/kit-api.mjs`; a line that goes away follows `STABILITY.md`.
- **How things are placed:** compare the gallery's positions before and after, not by eye.

## How it is proven

| What | How | State |
|---|---|---|
| Pieces, text, drawing, reader | `cargo test` in `toolkit/`, for the package touched | All of it on every pull request that changes a program |
| Every public piece has a page | A test of the gallery | Same |
| The list of public names | `node scripts/kit-api.mjs --check` | Every night |
| The look | The gallery, and `scripts/dev/inspect-live` in the session | By hand |

## Open

1. **A design review as a whole** is pending: buttons, glass, and the capture controls. What is
   written today is how to use the pieces; **the principles behind them are not on one page**.
2. **The comparison with GTK and SwiftUI** still has pieces to finish (#1370).
3. **Text over several lines with styles**, and exchanging data between apps (#1428).
4. **Repainting only what changed** (#1262).
5. **More contrast on every surface** (#674).
