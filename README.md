# Nidara Desktop

Nidara Desktop is a full **Wayland desktop environment** running on **Hyalo**, a compositor of its
own (see [Hyalo](#hyalo-a-compositor-of-its-own)). It is designed to be fast, visually premium, and
tightly optimized for **Arch Linux**.

> **Nidara Desktop** is the desktop environment — this repository, and what you install on an
> Arch system you already have. **Nidara** is the operating system built around it: a live image
> that installs a complete system, put together in
> [nidara-iso](https://github.com/nidara-project/nidara-iso).
>
> The two are versioned separately and neither number derives from the other. You do not need
> Nidara to run Nidara Desktop — installing it here leaves the rest of your machine alone: it does
> not rename your operating system, touch your bootloader, or choose your applications.

It is also **AI-native** — not as a bolt-on, but in how it is built and maintained. Nidara Desktop
is developed with AI coding agents, ships a first-class interface for an agent to *see and operate*
the running desktop, and is designed to keep improving through AI-authored contributions: point a
coding agent at your own install, have it fix or extend something, and send that improvement back
upstream as a pull request. The agent knowledge and the contribution rules live **inside the repo**,
so every clone is ready to be worked on by an agent out of the box.

![Nidara desktop — Files and Settings over the default wallpaper](https://raw.githubusercontent.com/nidara-project/nidara-desktop/assets/screenshots/hero.webp)

| | |
|:---:|:---:|
| ![Control Center](https://raw.githubusercontent.com/nidara-project/nidara-desktop/assets/screenshots/cc.webp) | ![App launcher](https://raw.githubusercontent.com/nidara-project/nidara-desktop/assets/screenshots/appgrid.webp) |
| Control Center | App launcher |
| ![Dock magnification](https://raw.githubusercontent.com/nidara-project/nidara-desktop/assets/screenshots/dock.webp) | |
| Dock with magnification | |

*These screenshots were taken on 0.13, before the desktop moved to Rust, and are due to be
retaken. They live on the [`assets`](https://github.com/nidara-project/nidara-desktop/tree/assets)
branch to keep code clones lean.*

---

## Hyalo, a compositor of its own

Nidara runs on its own Wayland compositor, **Hyalo** (from the Greek *hyalos*, "glass"), built on
[Smithay](https://github.com/Smithay/smithay). Releases up to 0.13 ran on Hyprland; since 0.14,
Hyalo is the only session.

Hyprland carried Nidara a long way, but it is a compositor made for everybody, and the desktop
kept running into what it allows: one blur for every surface, decided by alpha thresholds; no way
for a surface to see what lies behind it; window animations that cannot start from a point we
choose. A compositor of our own lets the glass **modify the backdrop** instead of painting over it —
refraction at the edge, a blur and a tone measured for each kind of pane, a light on the rim — and
lets every surface have its own material, cut to its exact shape.

The study is [#679](https://github.com/nidara-project/nidara-desktop/issues/679); the plan, with
everything Hyprland did for us and where each piece went, is
[#680](https://github.com/nidara-project/nidara-desktop/issues/680).

---

## Features

- **Compositor**: Hyalo, Nidara's own ([see above](#hyalo-a-compositor-of-its-own)) — floating and tiling per workspace, refractive glass, window controls of its own, animated windows and workspaces, its own idle, night light and lock, and X11 apps through Xwayland.
- **Shell**: Rust, on **Nidara Kit**, the project's own toolkit — the bar, the dock, the panels, Settings and the system dialogs are all built from the same components.
- **Bar**: System menu with power actions, the app's name and menu, workspace dots, system tray and clock; volume, Wi-Fi and battery open panels of their own.
- **Dock**: Hover magnification with spring physics, at the bottom, left or right. Drag to reorder, pin and unpin; files and folders in a section of their own before the Trash; minimized windows shown as pictures.
- **App Launcher**: Apps, an app grid with search (tap `Super`).
- **Control Center** (`Super + C`): volume (WirePlumber), brightness, Wi-Fi, Bluetooth, battery, media, clipboard history (text *and* images), screenshots and screen recording, with an edit mode to arrange it.
- **Notification Center** (`Super + N`): notifications as separate cards, with inline actions and a history.
- **Settings**: Independent application — a Settings crash leaves the bar and dock running. Pages for Network, Bluetooth, Appearance, Wallpaper, Display, Sound, Top bar, Dock, Desktop, Control center, Gaming, Notifications, Accessibility, Apps (default apps, installed apps, autostart), Devices, Power, Language & region, Users, AI and About, with search.
- **System dialogs of its own**: the password prompt (polkit), the file chooser for Open and Save, permission requests, the screen-share picker, and Wi-Fi and Bluetooth prompts.
- **Nidara Kit**: the toolkit (LGPL-3.0-or-later) — accent colours, dark and light mode, the glass, keyboard focus and screen-reader support in every component — with a gallery app that shows them all.
- **AI-native**: an MCP server (`nidara-mcp`) lets any external coding agent perceive and drive the live desktop through the same official interface, under the switches in **Settings → AI**, all off by default; an in-repo agent skill and a PR-based contribution model are built for AI-authored improvements. Built with AI, operable by AI, improved by AI — see [Using an AI agent](#using-an-ai-agent-with-your-desktop) and [Contributing](#contributing).
- **Game Mode**: a game (Steam's, or any that says it is one) gets a workspace of its own, notifications are held back while you play (Settings → Gaming), and VRR is on only while a game is fullscreen.
- **Login & Lock**: Nidara's own login manager (`nidara-login`) and lock screen (`nidara-lock`), the same screen in both, on Hyalo. Switch user from the lock screen.
- **Idle management**: screen-off, lock and suspend timers, kept by Hyalo (Settings → Power).
- **Internationalization**: The desktop ships in 12 languages — English, Spanish, French, German, Italian, Brazilian Portuguese, European Portuguese, Polish, Dutch, Russian, Simplified Chinese, and Japanese — chosen per user in Settings → Language & region.

**Not in the Rust desktop yet**, though 0.13 had them: the built-in Assistant (`Super + A`), search
(`Super + Space`), the workspace overview (`Super + W`), the Activity Island's other modes (media,
recording, low battery; today it shows the workspaces), and the bar over a fullscreen window
(`Super + B`).

---

## Hardware & platform support

Nidara is young. This is what it has actually been tested on — not what we hope works.

**✅ Supported** — tested by the maintainer; bugs here are treated as priority.

- Vanilla **Arch Linux** (x86_64), from a minimal base install
- **EndeavourOS** — the maintainer's daily driver (it uses Arch's own repos unmodified)
- **AMD and Intel GPUs** (Mesa)
- Single-monitor desktops
- **QEMU/KVM** VMs with `virtio-gpu-gl` (for trying it out)

**🧪 Experimental** — wired up and expected to work, but not validated on real hardware
yet. Reports (and fixes) are the most valuable contribution you can make right now.

- **NVIDIA GPUs** (proprietary driver or open kernel modules): the installer auto-detects
  your card and driver and configures the environment for you, but upstream NVIDIA support
  is newer and less battle-tested than AMD/Intel, and we haven't verified it on real NVIDIA
  hardware. Nouveau is untested.
- **Multi-monitor**: the bar and dock spawn on every display; mode, scale, position,
  rotation, VRR and mirroring live in Settings → Display, and Hyalo keeps each layout. Few
  real multi-monitor setups have been tried yet.
- **Laptops**: battery, brightness keys and idle/suspend timers work; lid-switch
  behaviour and suspend/resume cycles are untested.
- Other Arch derivatives that track Arch's repos closely.

**❌ Not supported**

- Derivatives with delayed or held-back packages (e.g. **Manjaro**) — Nidara builds its
  compositor and UI stack against current Arch libraries
- **VirtualBox** (no usable 3D acceleration for Wayland compositors)
- An X11 session (Wayland-only by design; X11 apps run through Xwayland), ARM

Hardware-compatibility fixes are explicitly a "global" contribution — see
[Contributing](#contributing).

---

## Installation

> This installs **the desktop environment** onto an Arch system you already have. If what you
> want is the whole operating system on a blank disk, that is **Nidara**, and it comes as a live
> image from [nidara-iso](https://github.com/nidara-project/nidara-iso) — you do not need this
> page for it. Read
> [Before you install](https://github.com/nidara-project/nidara-iso#before-you-install) there
> first: the medium is unsigned, so Secure Boot has to be off to boot it.

Nidara Desktop targets **Arch Linux** (see [Hardware & platform support](#hardware--platform-support)
for what's tested, including which Arch derivatives qualify). The intended starting point is a
**minimal Arch base with no desktop environment** — log in at the TTY and install the package; it
pulls everything else in. It also works on top of an existing Arch desktop: if a display manager
is already enabled it is left untouched and Nidara Desktop is just added as another session to
pick at login.

**There is one way in: the package.** The script further down is not a second one — it installs a
development copy for working on the desktop itself, and run without arguments it now just points
back here.

**It treats the machine as yours.** It does not rename your operating system — on a system
converted this way, Settings → About correctly reads *Arch Linux* for the OS and *Nidara Desktop*
for the environment. It does not touch your bootloader, and it does not choose your applications.

### The package

Nidara Desktop ships as a **signed pacman package** in the project's own repository. Adding that
repository and installing from it is the whole install: no clone, no script, and pacman owns every
file from the first second — clean upgrades with the rest of your system, clean removal with
`pacman -R nidara-desktop`, no untracked drift. There is no AUR helper anywhere in this.

**1. Trust the signing key.**

```bash
curl -O https://nidara-project.github.io/nidara-repo/nidara.gpg
sudo pacman-key --add nidara.gpg
sudo pacman-key --lsign-key 80B0AC8C36A43611A8619959B06B716279F755A9
```

Every package and the repository database are GPG-signed by CI with that key. `--lsign-key` is not
optional — without local trust, pacman ignores signatures from it entirely.

**2. Add the repository** — append this to `/etc/pacman.conf`:

```ini
[nidara]
SigLevel = Required DatabaseOptional
Server = https://nidara-project.github.io/nidara-repo/$arch
```

Leave `$arch` exactly as written; pacman expands it.

**3. Install it, and run the one-time setup.**

```bash
sudo pacman -Syu nidara-desktop
nidara-setup
```

Syncing, upgrading and installing in **one** transaction is deliberate: Arch does not support
partial upgrades, so a package installed against a freshly synced database on a system that has
not been upgraded is how a new library ends up beside its old dependants. It is also your
decision to read and approve, which is the other reason it is written this way here.

`nidara-setup` is the part packaging cannot do: it creates `~/.config/nidara/` with default
configs (never overwritten afterwards), seeds your keyboard layout and timezone from the Arch
setup you already have, generates the system locales for every language the UI ships, and enables
`pipewire`, `wireplumber`, `power-profiles-daemon`, `bluetooth` and — only if no display manager
is already enabled — Nidara's login manager, `nidara-login`. It never prompts, and it is idempotent:
running it again repairs rather than duplicates.

**To start:** reboot and select _Nidara_ from the login screen.

### The script is for working ON the desktop

```bash
sudo pacman -S --needed git
git clone https://github.com/nidara-project/nidara-desktop.git ~/Dev/nidara
cd ~/Dev/nidara
./install.sh --dev
```

`install.sh` installs a **development copy** from your working tree instead of the package, and
`nidara-update` then follows your branch. That is the path for contributing, and the
[Developer Guide](#developer-guide) picks up from here.

⚠️ **It is not another way to install the desktop.** It used to be — a bare `./install.sh` did a
system install — and it no longer is: run without arguments it prints the package commands above
and stops. One way in, and pacman owns the files.

⚠️ **It will run `sudo pacman -Syu` and show you the transaction.** Arch does not support partial
upgrades, so the dependencies cannot go on until the system is current. Nothing is installed until
you accept, and declining stops the install rather than continuing against out-of-date libraries.
It used to pass `--noconfirm` and upgrade machines unattended; that was wrong on a machine the
project does not own.

### What is guaranteed, and where

These are two different promises, and it is worth knowing which one you are taking.

**On the live image**, the whole system is ours: the package set, the kernel, the boot path and
the hardware handling are chosen together, tested together and shipped as one artifact. That is
where a problem is ours to fix.

**On your own Arch**, we support the package. We do not promise anything about your kernel, your
graphics stack, your bootloader or the rest of your system, because we did not choose them — and
because treating your machine as ours is exactly what the rule above forbids. In practice this
path is stable and it is what most contributors run; the difference is what happens when it is
not, and who is expected to sort it out.

### Updating

```bash
nidara-update
```

That's it — no git knowledge needed. New releases arrive through the signed pacman repo like
any other package: `nidara-update` runs a full system upgrade (`pacman -Syu`), re-applies the
idempotent setup, and reloads the running session — the last two only when the version actually
changed. A plain `pacman -Syu` delivers the same release (it's just a package); `nidara-update`
is the wrapper that also handles setup and the live reload. Updates take a minute, not an hour:
prebuilt packages, no local builds.

**Coming from 0.13**, the update installs the Rust desktop; nothing is migrated. If greetd was
running Nidara's greeter, the login screen becomes Nidara's own (`nidara-login`) from the next
boot. Settings the new desktop knows are kept, the rest start from their defaults, and Hyprland's
configuration is no longer read. The update lists the Hyprland packages that nothing uses any more,
so you can remove them.

An install that predates the package model has no package for `nidara-update` to upgrade, so it
prints the three commands above and stops. Installing the package once is the migration: pacman
takes ownership of the files the old install wrote, and every later update takes the package path.
The folder you originally cloned stays disposable, and your configuration in `~/.config/nidara/`
is never touched either way. **Settings → About** also tells you when a new release is available.

> **Status:** this page is the *existing Arch* path, and it is stable. The other path — a live
> image that installs a complete system on a blank disk — now exists as **Nidara**, with its own
> GTK4 installer from this repository (`ui/installer/`); it is early, and it lives in
> [nidara-iso](https://github.com/nidara-project/nidara-iso). (An earlier note here promised a
> Calamares installer. That was reconsidered and dropped — the reasoning is in that repo's
> `INSTALLER.md`.)

---

## User Configuration

User config lives in `~/.config/nidara/` and is **never overwritten** by updates.

The compositor, Hyalo, reads **`~/.config/nidara/hyalo.toml`** on top of its shipped
configuration (`/usr/share/nidara/hyalo/hyalo.toml`, which lists every key with its meaning),
key by key, so you only write what you change. An edit applies at once.

```toml
# Keyboard layout (otherwise the system's, from localectl)
[input.keyboard]
layout = "es"

# Monitors, by connector name (`nidara-hyalo msg outputs` lists them)
[outputs.HDMI-A-1]
mode = "1920x1080@60"
scale = 1.25

# Custom keybinds
[binds]
"Super+F1" = "spawn firefox"
```

What you set for a screen under `[outputs]` wins over Settings → Display, which can no longer
change it. Leave screens to Settings unless you need to pin one.

Programs to start at login go in `~/.config/autostart/` as `.desktop` entries (the XDG
standard; the session starts them), not here: `autostart` in this file replaces the shipped
list (a list is replaced, not merged), and that list is what starts the session.

> **NVIDIA users** — set NVIDIA / Wayland environment variables in
> `~/.config/uwsm/env` (created on first install), not in Hyalo's config.

### Using an AI agent with your desktop

Nidara ships an **MCP server** (`nidara-mcp`, installed system-wide) that lets
an AI agent see and control your running desktop through the official interface: discover and
change settings, run shell actions, read state, take screenshots to verify its work. To
connect an agent, just tell it:

> *Register the MCP server described in `~/.config/nidara/.mcp.json`*

That manifest is installed for you (and kept up to date — it's the one file in the config dir
the installer manages). Claude Code users who open a session inside `~/.config/nidara/`
get it auto-discovered.

What an agent may do is yours to set, in **Settings → AI**, and only there: the MCP server itself,
changing settings, screenshots, closing windows, and perceiving or controlling other applications
all start **off**, each one yours to grant, taking effect immediately. `Super + Shift + Escape`
revokes control of your apps at once.

The built-in Assistant of 0.13 (bring your own key, or a local model) is not in the Rust desktop
yet.

---

## Keybindings

The shipped bindings are in `/usr/share/nidara/hyalo/hyalo.toml`; yours go in
`~/.config/nidara/hyalo.toml` (see [User Configuration](#user-configuration)).

### Window Management

| Shortcut | Action |
| :--- | :--- |
| `Super + Q` | Close active window |
| `Super + F` | Toggle floating |
| `Super + M` | Toggle maximize (keeps the bar visible) |
| `Super + Shift + F` | Toggle fullscreen |
| `Super + Shift + P` | Toggle pseudo-tiling |
| `Super + Left / Right / Up / Down` | Move focus |
| `Alt + Tab` / `Alt + Shift + Tab` | Cycle windows on the workspace |
| `Super + Shift + Arrow` | Resize active window |
| `Super + Mouse drag (left button)` | Move window |
| `Super + Mouse drag (right button)` | Resize window |
| `Super + Escape` | Take the shortcuts back from an app that holds them (a virtual machine, a remote desktop) |

### Workspaces

| Shortcut | Action |
| :--- | :--- |
| `Super + 1–5` | Switch to workspace |
| `Super + Shift + 1–5` | Move window to workspace |
| `Super + Scroll` | Cycle workspaces |
| `Super + Ctrl + ← / →` | Previous / next workspace |
| `Super + Ctrl + Shift + ← / →` | Move window to previous / next workspace |

### Apps & Shell

| Shortcut | Action |
| :--- | :--- |
| `Super` (tap) | Apps |
| `Super + C` | Control Center |
| `Super + N` | Notification Center |
| `Super + S` | Open Settings |
| `Super + P` | Choose how the screens are used (display selector) |
| `Super + T` | Terminal (Kitty) |
| `Super + E` | Files (Nautilus) |
| `Super + L` | Lock screen |
| `Super + Ctrl + D` | Move the keyboard to the dock |
| `Super + Shift + G` | Toggle game mode |
| `Super + Shift + Escape` | Revoke AI computer-control instantly (kill switch) |
| `Super + Shift + R` | Restart the shell |

### Screenshots

| Shortcut | Action |
| :--- | :--- |
| `Print` | Region screenshot → clipboard |
| `Shift + Print` | Region screenshot → `~/Pictures/` |

### Media & hardware keys

Volume, microphone mute, screen and keyboard brightness, media-transport and power keys (`XF86*`)
work out of the box — including on the lock screen.

---

## Developer Guide

### Setup

```bash
git clone https://github.com/nidara-project/nidara-desktop.git ~/Dev/nidara
cd ~/Dev/nidara
./install.sh --dev
```

`--dev` installs the desktop from your clone instead of the package and writes
`~/.config/nidara/.dev` pointing at it, so `nidara-update` follows your branch.

### Project Structure

Nidara is a compositor (Hyalo), a session daemon, a shell, a login manager and lock screen,
Settings and the toolkit they are all built on, plus the provisioning and their config:

```
nidara/
├── hyalo/                     # Hyalo, the compositor (Rust, on Smithay)
├── session/                   # nidara-sessiond (settings, apps, network, audio…), nidara-ipc, nidara-login
├── toolkit/                   # Nidara Kit, the toolkit (Rust, LGPL): its crates, tokens and gallery
├── apps/                      # The desktop's applications on the kit (Rust, GPL)
│   ├── shell/                 # Bar, dock, Control Center, notifications, Apps, system dialogs
│   ├── settings/              # Settings
│   ├── lockscreen/            # The lock and login screen (nidara-lock)
│   └── file-chooser/          # The file chooser behind the portal
├── lib/                       # C libraries (PAM authentication, Wayland protocols)
├── bin/                       # Installed launchers and helpers (→ /usr/bin, /usr/lib/systemd)
│   ├── nidara-hyalo-session   # Wayland session entry
│   ├── nidara-setup           # Idempotent first-time setup
│   ├── nidara-update          # Update wrapper (pacman -Syu + setup + restarts)
│   ├── nidara-mcp             # MCP server for external agents
│   ├── nidara-a11y/-act/…     # AT-SPI perceive / act (computer use, opt-in)
│   └── …                      # + portal, doctor, game mode, media and brightness keys
├── config/                    # Hyalo's shipped config (→ /usr/share/nidara/hyalo/), portals, .desktop entries
├── defaults/                  # Seed user configs (copied once on first install; never overwritten)
├── packaging/nidara/          # The PKGBUILD: nidara-desktop, nidara-kit, nidara-installer
├── scripts/                   # Repo tooling (not installed): CI checks, i18n, dev helpers
├── ui/
│   ├── installer/             # The live medium's installer (TypeScript on GTK4, not shipped with the desktop)
│   ├── lib/nidara-kit/        # The TypeScript kit the installer uses (frozen)
│   └── shell/, settings/      # The 0.13 desktop's TypeScript sources; Settings' strings still live here
├── VERSION                    # Current version (semver)
└── install.sh                 # Development install (--dev)
```

The runtime architecture, IPC contract, persistence layout and design-system rules are documented in
the in-repo agent skill at `.claude/skills/nidara/` (`SKILL.md` + `references/`). It ships
with the code on purpose — see [Contributing](#contributing).

### Development Workflow

- **Restart the shell:** `Super + Shift + R` (`systemctl --user restart nidara-rust-shell.service`)
- **Logs:** `journalctl --user -u nidara-rust-shell -u nidara-sessiond -u 'wayland-wm@*' -f`
- **Build and test only what you touched**, e.g.
  `cargo test --manifest-path toolkit/Cargo.toml -p nidara-shell` (the shell, Settings and the kit
  share one workspace in `toolkit/`; Hyalo and the session daemon have their own, in `hyalo/` and
  `session/`).

Optionally, you can drive the running shell from the CLI to test a specific surface — e.g.
`nidara-ipc toggleCC` (`nidara-ipc listActions` lists the commands, and says which ones the Rust
session does not serve yet).

See [Contributing](#contributing) for the personal-vs-global heuristic and the full PR flow.

---

## Contributing

Nidara is **AI-native by design**: it ships an agent skill inside the repo
(`.claude/skills/nidara/`, also reachable as `.agents/skills/nidara/`) so that anyone running a
coding agent — [Claude Code](https://claude.com/claude-code), Codex, Gemini, Cursor or another —
can extend, customize, and fix their own desktop, and propose globally-useful improvements back
upstream. Every agent starts from the same [`AGENTS.md`](AGENTS.md). You can also contribute the traditional way.

Start with [`CONTRIBUTING.md`](CONTRIBUTING.md). The key idea: classify each change as **personal**
(stays in your config), **a setting** (add the knob, not a hardcode), or **global** (worth a PR —
correctness, hardware compatibility, performance, accessibility).

All participation is governed by our [Code of Conduct](CODE_OF_CONDUCT.md).

---

## Credits

Nidara Desktop stands on the work of some excellent open-source projects:

- **[Aylur](https://github.com/Aylur)** — [AGS](https://github.com/Aylur/ags) and the
  [Astal](https://github.com/Aylur/astal) libraries: the framework Nidara Desktop was built on,
  and the reason it got off the ground. None of it is loaded any more — the application host, the
  bundler, every service and the PAM authentication are the project's own since 0.8.0 — and the
  credit stands anyway: from the first commit to that release, this was built on their work.
- **[Hyprland](https://hyprland.org)** — the Wayland compositor Nidara ran on up to 0.13,
  along with hypridle, hyprsunset, and xdg-desktop-portal-hyprland from the same ecosystem.
- **[Smithay](https://github.com/Smithay/smithay)** — the library Hyalo, Nidara's compositor,
  is built on.
- **[GNOME](https://www.gnome.org)** — GTK4 and GJS, the toolkit and runtime of Nidara Desktop up to
  0.13 and of the live medium's installer today; and GTK's design, which Nidara Kit learns from.
- **[Linebender](https://linebender.org)** — [Parley](https://github.com/linebender/parley), the
  text layout, and [Vello](https://github.com/linebender/vello)'s CPU renderer, under every Nidara
  Kit surface.
- **[zbus](https://github.com/dbus2/zbus)** — D-Bus for the session daemon, the shell and the
  screen reader's link.
- **[Arch Linux](https://archlinux.org)** — the distribution Nidara Desktop is built for, and
  the base the Nidara operating system is built on.
- **[Lucide](https://lucide.dev)** — the icon set used throughout the shell
  (ISC license; see [`NOTICE`](NOTICE)).

…and the wider stack Nidara relies on every day:
[PipeWire](https://pipewire.org) & WirePlumber, [uwsm](https://github.com/Vladimir-csp/uwsm),
and many more. Thank you.

---

## License

Nidara is released under the **GNU General Public License, version 3 or later**
(GPL-3.0-or-later). See [`LICENSE`](LICENSE) for the full text.

**The kits are the exception:** Nidara Kit (`toolkit/`), the toolkit every Nidara application is
built on, and the TypeScript kit the installer uses (`ui/lib/nidara-kit/`) are under the **GNU
Lesser General Public License, version 3 or later** (LGPL-3.0-or-later;
[`toolkit/COPYING.LESSER`](toolkit/COPYING.LESSER),
[`ui/lib/nidara-kit/COPYING.LESSER`](ui/lib/nidara-kit/COPYING.LESSER)). An app built on the kit
can carry any licence it likes; changes to the kit itself stay open. Same split as GTK and
libadwaita under GNOME, or KDE Frameworks under Plasma.

Copyright (C) 2026 The Nidara Authors.

This is the same license used by AGS, the project Nidara grew out of, and is compatible with the
libraries it builds on (MIT, Apache-2.0 and LGPL). You're free to use, study, modify, and
redistribute it — derivative works must remain open under the same terms.

## Trademarks

The GPL covers this project's **source code**. It does **not** grant rights to the
**"Nidara" and "Nidara Desktop" names or the logo**, which are trademarks of the Nidara
project.

You are welcome to fork and redistribute the code under the GPL — but a fork or
redistribution that is not the official project **must use a different name and
logo**, and must not present itself in a way that implies endorsement by, or
affiliation with, the Nidara project. (Same model as Firefox, GNOME and many
other open-source projects: the code is free, the brand identifies the project.)

See [`NOTICE`](NOTICE) for attribution details.
