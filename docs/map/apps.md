# Making apps

*Checked against the code on 2026-12-24.*

## What it is

Someone else, a person or their agent, makes an app that looks and behaves like part of Nidara,
without knowing how Nidara is built inside.

## Where it lives

| Piece | Where |
|---|---|
| The guide for whoever makes it | `.claude/skills/nidara-app/SKILL.md` |
| Creating one that already runs | `toolkit/new-app/nidara-new-app` |
| Every piece, with its code | the gallery, `toolkit/gallery/src/examples.rs` |
| The names there are, and the promise | `toolkit/API.txt`, `toolkit/STABILITY.md` |
| Bringing one from GTK or SwiftUI | `.claude/skills/nidara/references/porting.md` |
| Saying what is missing | `toolkit/new-app/nidara-propose` |

All of it is installed with Nidara, in `/usr/share/doc/nidara-kit/` and as commands.

## What is decided

| Decision | Date | What follows |
|---|---|---|
| An app is Rust and one package, `nidara-kit` | 2026-11-18 | It never names what is underneath |
| Three shapes to start from: one page, sidebar, documents | 2026-12-23 | |
| An app chooses pieces and variants; it does not restyle them | 2026-12-23 | The person's accent, mode, contrast and font reach every app |
| The kit reaches version 1 when apps from outside have used it | 2026-12-23 | Until then a name may change, always with notice |

**What an app can choose:** its shape, its pieces and their variants, the room between them, its
icon, its words, and its own drawings inside a drawing area. **What it cannot:** colours, corners,
type, glass, motion or the window's buttons.

## What it gives, and who relies on it

| What | Decided in | Who relies on it |
|---|---|---|
| An app with window, words in two languages, icon, launcher and Arch package | `toolkit/new-app/` | Its author |
| A check that reads the code and tries every control in every language | `nk::check_app!`, in `toolkit/crates/nidara-kit/` | Its author, in `cargo test` |
| Actions with a name | `nk::actions!` | Shortcuts, menus, agents |

## What it needs from the others

| From | What | If it changes |
|---|---|---|
| Kit | That what is promised stays | `toolkit/STABILITY.md` says how it changes |
| Session services | That it appears in Apps when installed | `session/daemon/src/applications/` |
| Portals | Opening and saving files, sharing the screen, asking permission | `config/portal/nidara-portals.conf` |

## If you touch this, also look at

- **A name of the kit:** the guide, the examples and the three shapes, which are compiled.
- **The guide:** it is read whole by an agent each time. Keep it short.

## How it is proven

| What | How | State |
|---|---|---|
| The three shapes are created and compiled | `scripts/ci/new-app-check.sh` | In CI |
| The examples work | They are compiled with the gallery | On every pull request that changes a program |
| An app made with the guide alone | Making one | Done from inside; **never by somebody from outside** |

## Open

1. **No guide of design:** when to use each piece is written; why Nidara looks as it does, and what
   makes an app feel at home, is not. It belongs with the design review in [kit.md](kit.md).
2. **An app has no way to add something to the bar or the Control Center** (#1005).
3. **An app cannot answer the search** (#1109).
4. **Where a finished app is published and found.** Not decided.
5. **The kit comes from GitHub,** not from Rust's own store of packages (#1187).
