# Session services

*Checked against the code on 2026-12-24.*

## What it is

What the desktop knows and remembers, with no window of its own. One daemon talks to the system
(network, sound, Bluetooth, power) and offers it to the rest in one shape, so two programs never
disagree about the same thing.

## Where it lives

| Piece | Where |
|---|---|
| The daemon | `session/daemon/src/`, one folder per subject, started by `bin/nidara-sessiond.service` |
| Settings and their values | `session/daemon/src/config/` |
| The command for people, scripts and agents | `session/ipc/` (`nidara-ipc`) |
| Who may ask for what | `crates/nidara-access/` |
| What other people's apps ask the desktop for (portals) | `bin/nidara-portal`, `config/portal/` |

Each folder has its own `README.md`.

## What is decided

| Decision | Date | What follows |
|---|---|---|
| Only Rust; nothing is added to what is left in JavaScript | 2026-10-26 | Eight programs in `bin/` are still to be moved |
| A service belongs here, never inside a window | 2026-10-26 | Restarting the shell loses nothing |
| One place recognises which app a window belongs to | 2026-11-09 | Dock, switcher and notifications name it alike |
| One place keeps the app icons | 2026-11-07 | |
| Without its bus connection the daemon ends with an error, and so does the shell | 2026-12-27 | systemd starts them again; neither lives on unable to answer |

## What it gives, and who relies on it

| What | Decided in | Who relies on it |
|---|---|---|
| Every setting: its name, limits, value and changes | `session/daemon/src/config/registry.rs`, `ordinary.rs` | Settings, shell, `nidara-ipc`, agents |
| The apps there are, opening them, what is pinned | `session/daemon/src/applications/` | Dock, Apps, Settings, agents |
| Notifications and their history | `session/daemon/src/main.rs` | Shell, every app |
| Network, Bluetooth, sound, media, tray | One folder each in `session/daemon/src/` | Bar, Control Center, Settings, lock screen |
| Battery, power profiles, brightness of every screen | `session/daemon/src/power/` | Bar, Control Center, Settings |

## What it needs from the others

| From | What | If it changes |
|---|---|---|
| Compositor | Windows, screens, and applying input, idle and night light | `crates/nidara-hyalo-ipc/`: it fails to compile, not in silence |
| Arch | NetworkManager, BlueZ, PipeWire, UPower, power-profiles-daemon, logind | Each may be missing: the service says so and the rest go on |
| The desktop's settings schema | `config/gsettings/org.nidara.gschema.xml` | Values the person chose |

## If you touch this, also look at

- **A setting:** its limits, its control in [settings.md](settings.md), whoever applies it, and
  whether an agent may change it ([agents.md](agents.md)).
- **The list of apps:** native, Flatpak, web apps and AppImage; installing one with the session open.
- **Which app a window is:** `session/daemon/src/applications/WINDOW-IDENTITY.md`.
- **A type or a name on the bus:** every reader, and that we add inside version 1.

## How it is proven

| What | How | State |
|---|---|---|
| Each service against a pretend system | `cargo test` in `session/`, on a private bus | On every pull request that changes a program |
| Opening apps, with a real compositor | `scripts/dev/applications1-check.py`, and 2 and 3 | By hand |
| Real network, sound and monitors | The person's own session | By hand |

A test never uses the person's own session bus.

## Open

1. **Eight programs still in JavaScript** (#1204): the portals, the MCP server, the Assistant and
   the ones that act in other apps. They carry the agents' permissions, so they move with #1069.
2. **Choosing where a Wi-Fi password is kept** timed out in a test; whether it can happen to a person
   is not known (#1188).
3. **The desktop's log** has no levels to filter by (#1403).
4. **Portals nobody serves yet** (#535).
5. **Keyboard layouts and input methods are two lists**, and a person sees one thing (#546).
