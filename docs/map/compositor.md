# Compositor (Hyalo)

*Checked against the code on 2026-12-24.*

## What it is

The program that owns the screen. It places windows, reads the keyboard and pointer, draws the
wallpaper and the glass, and animates everything that moves. Nothing reaches the screen without it.

## Where it lives

| Piece | Where |
|---|---|
| The compositor | `hyalo/compositor/src/` (windows in `wm`, drawing in `render`, the hardware in `backend`) |
| What it offers programs beyond standard Wayland | `protocols/*.xml` |
| Questions and orders from our own programs | `crates/nidara-hyalo-ipc/` |
| Factory settings, shortcuts included | `config/hyalo/hyalo.toml` |

How to work on it: `.claude/skills/nidara/references/hyalo.md`; building it: `hyalo/README.md`.

## What is decided

| Decision | Date | What follows |
|---|---|---|
| Our own compositor, on Smithay, which we use as it is and never patch | 2026-10-01 | A need Smithay does not cover is solved on our side |
| Each desktop is floating or tiled, floating by default; no tab groups | 2026-10-01 | A new way of tiling is a file in `hyalo/compositor/src/wm/layout/`, not a change to the window manager |
| Our protocols stay at version 1 until they are published | 2026-10-02 | We add inside version 1, and the kit and Hyalo change together |
| Hyalo draws the window buttons | 2026-10-03 | An app never draws its own |
| Glass and its states belong to Hyalo | 2026-10-26 | A program says where there is glass; it never paints an imitation |
| Hyalo draws the wallpaper | 2026-11-15 | No other program does |
| The overview is the desktop seen from further away, with its real windows | 2026-11-15 | Hyalo moves the windows; the shell only labels them |

## What it gives, and who relies on it

| What | Decided in | Who relies on it |
|---|---|---|
| Glass: shapes, material, response to what is behind | `protocols/nidara-material-v1.xml` | Kit, shell, every app |
| Layers that move without the app working | `protocols/nidara-layers-v1.xml` | Kit: pages, menus, dialogs |
| The window's buttons | `protocols/nidara-window-controls-v1.xml` | Kit, every app window |
| Windows, desktops, screens, pictures of the screen | `crates/nidara-hyalo-ipc/` | Shell, session services, agents |
| The lock: nothing shows or is reachable behind it | `hyalo/compositor/src/lock.rs` | Login and lock |
| Screen off, lock and sleep when idle | `hyalo/compositor/src/idle.rs` | Settings → Energy, apps that ask to stay awake |
| What a sandboxed app cannot see | `hyalo/compositor/src/sandbox.rs` | Privacy, Flatpak apps |

## What it needs from the others

| From | What | If it changes |
|---|---|---|
| Kit | The glass's numbers, `toolkit/tokens/glass.json` | The look of all glass changes at once |
| Session services | Each choice made in Settings, sent as a patch | Hyalo alone writes `hyalo-settings.toml`; nobody else edits it |
| Installer | `/etc/X11/xorg.conf.d/00-keyboard.conf` | The first keyboard, in the login screen too |

## If you touch this, also look at

- **A protocol:** both ends (`hyalo/compositor/src/protocols/` and `toolkit/crates/nk-wayland/`),
  and whether a sandboxed app may see it. A new privileged one is hidden in the same change.
- **An IPC type:** every reader is compiled against it: shell, daemon, `nidara-ipc`, broker.
- **Glass:** the bar, the dock, a window's sidebar, a menu, and Reduce transparency.
- **Motion:** Reduce motion, and what a click hits while something moves.
- **Shortcuts:** `config/hyalo/hyalo.toml`, and that the action still exists.

## How it is proven

| What | How | State |
|---|---|---|
| Its rules | `cargo test` in `hyalo/` | On every pull request that changes a program |
| It starts, draws and shares the screen on a virtual card | The `hyalo` job | Same |
| Typing in Japanese, Chinese and Korean; the screen reader | The `hyalo-real` job | When the change can reach them |
| How it looks and feels | A window inside the session, then the real one | By hand |

## Open

1. **Tiled desktops:** how a window behaves there is not defined to the end (#972).
2. **How many desktops there are:** five fixed, or as many as needed (#740).
3. **Any program of the person's, outside a sandbox, can read the screen or act as the keyboard**
   (#1069). See [agents.md](agents.md).
4. **Shapes that change into one another** on glass (#966).
5. **Dead shortcuts:** some factory shortcuts open things the shell does not have yet. See
   [shell.md](shell.md).
