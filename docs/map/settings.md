# Settings

*Checked against the code on 2026-12-24.*

## What it is

Where a person changes their computer without knowing what is underneath. It shows and asks; the
session services keep and apply.

## Where it lives

| Piece | Where |
|---|---|
| The app | `apps/settings/`, installed as `/usr/bin/nidara-settings` |
| Which pages there are and what goes in each | `apps/settings/pages.json` |
| The screens page, and the Super+P chooser | `apps/settings/src/display/` |
| Which key belongs to which setting | `session/daemon/src/config/` |

How to work on it: `apps/settings/README.md`.

## What is decided

| Decision | Date | What follows |
|---|---|---|
| It is an app, apart from the shell | 2026-10-14 | It closes and nothing is lost |
| It is made only with the kit's pieces | 2026-11-12 | It is also the kit's first proof |
| It shows the services' values and keeps none of its own | 2026-10-26 | Changing it with `nidara-ipc` shows at once in the page |
| Only the installed Settings can turn on what agents may do | 2026-11-29 | No command, shortcut or message can |

## What it gives, and who relies on it

| What | Decided in | Who relies on it |
|---|---|---|
| Opening at a page: `nidara-ipc settingsPage <page>` | `apps/settings/src/entry.rs` | Shell, notifications, agents |
| The permissions of agents | `apps/settings/src/ai.rs` | [agents.md](agents.md) |
| What each app may use | `apps/settings/src/permissions.rs` | Privacy |
| People, their picture and password | `apps/settings/src/users/` | Login and lock |

## What it needs from the others

| From | What | If it changes |
|---|---|---|
| Session services | Each value, its limits and its changes | The control shows as unavailable, never a made-up value |
| Compositor | The screens, and trying a mode before keeping it | A screen left black goes back by itself |
| Kit | Its window with a sidebar, rows, dialogs | [kit.md](kit.md) |
| Arch | AccountsService for people | |

## If you touch this, also look at

- **A new page or row:** `pages.json`, the search inside Settings, the 12 languages.
- **A value:** who applies it, and that it still holds after restarting the session.
- **Screens:** unplugging one, the lid, and the login screen.

## How it is proven

| What | How | State |
|---|---|---|
| Pages and values against the real daemon, on a private bus | `cargo test -p nidara-settings` (in `toolkit/`) | On every pull request that changes a program |
| Screens | `scripts/dev/check-display-settings-headless.sh` | By hand |
| Printers, real monitors, people | The person's own session | By hand |

## Open

1. **No way to add a printer** (#558). Printing itself works.
2. **No page for snapshots:** it waits for their design, in [installer.md](installer.md).
3. **Some pages at 360 px wide** still need a look.
4. **The screens page** offers controls that do not always apply (#1473).
5. **A page for the Control Center's and the bar's controls** (#1144).
