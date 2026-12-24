# Shell

*Checked against the code on 2026-12-24.*

## What it is

What a person sees around their windows: the bar, the dock, the Control Center, the notifications,
Apps, the window switcher, and the questions the system asks. One program draws it all.

## Where it lives

| Piece | Where |
|---|---|
| The program | `apps/shell/src/`, started by `bin/nidara-shell.service` |
| Bar, dock, Control Center | `apps/shell/BAR.md`, `apps/shell/DOCK.md`, `apps/shell/CC.md` |
| What other programs may ask it | `crates/nidara-shell-ipc/` |

How to work on it: `.claude/skills/nidara/references/rust-shell.md`.

## What is decided

| Decision | Date | What follows |
|---|---|---|
| Every panel hangs from the bar's surface; the dock has its own | 2026-10-06 | A panel that covers the bar moves its groups away; glass never lies on glass |
| Apps is a layer that opens like an app, not a window | 2026-11-02 | |
| The dock has five parts: pinned, open, minimized, folders and files, Trash | 2026-11-05 | |
| Notifications are separate cards, not one panel | 2026-11-10 | |
| The bar's panels are its own, never the Control Center's page | 2026-12-07 | One subject may have two views, with the same data |
| The dock uses the kit but is not a piece of it | 2026-12-11 | Its size and motion rules stay in the shell |

## What it gives, and who relies on it

| What | Decided in | Who relies on it |
|---|---|---|
| Opening its panels, and which are open | `crates/nidara-shell-ipc/` | Shortcuts, `nidara-ipc`, agents |
| The volume and brightness indicator | `apps/shell/src/indicator.rs` | Hardware keys |
| Capturing the screen, picture or video | `apps/shell/src/capture.rs` | Shortcuts, Control Center |
| The administrator's password, Wi-Fi, Bluetooth pairing, screen sharing, permissions | `apps/shell/src/prompts/`, `apps/shell/src/portal/` | Every program that asks |
| Where a minimized window goes | `apps/shell/src/dock.rs` | Compositor's animation |

## What it needs from the others

| From | What | If it changes |
|---|---|---|
| Compositor | The list of windows and desktops, glass, pictures of windows | Dock, switcher and overview go blind |
| Session services | Apps, network, sound, Bluetooth, power, media, notifications, settings | Its panel says it is unavailable; it must not fail |
| Kit | Every control and surface | [kit.md](kit.md) |

It keeps nothing itself: what must survive a restart is the session services'.

## If you touch this, also look at

- **The bar:** a narrow screen, several screens, a fullscreen window, the 12 languages.
- **The dock:** the three sides, auto-hide, start-up, and a window being minimized.
- **A panel:** opening it with a key as well as the pointer, and closing with a click outside.
- **An action:** its line in `nidara-ipc listActions`, and its shortcut in `hyalo.toml`.

## How it is proven

| What | How | State |
|---|---|---|
| Its rules | `cargo test -p nidara-shell` (in `toolkit/`) | On every pull request that changes a program |
| Bar, dock, Control Center, switcher, notifications in a private desktop | `apps/shell/check-*-headless.sh` | **By hand only**: nothing runs them by itself |
| The person's own session | After installing | By hand |

## Open

1. **Four shortcuts lead nowhere yet:** the search across everything (Super+Space, #1109), the
   Assistant (Super+A, #1070), and two for the bar (Super+B, Super+Ctrl+B).
2. **Four events for the person's scripts are listed and never fire:** session started, dark mode,
   accent and wallpaper changed (`bin/nidara-hook`).
3. **Nothing warns that the disk is filling up** (#1106).
4. **The bar with too many items**, and an indicator while the microphone or camera is in use.
5. **The Control Center's last parts made by hand** (#1430); Apps' measures (#1168).
6. **Dock:** the entrance and the bounce (#1127), dropping on the Trash (#1038).
