---
name: nidara
description: "Authoritative reference for working on the Nidara desktop environment codebase — a full Wayland session for Arch Linux on its own compositor, Hyalo (Rust, Smithay), with a Rust shell, Settings and lock screen on its own kit, and a TypeScript/GJS installer on GTK4 (no AGS, no Astal, no Hyprland). Use this skill whenever the user mentions Nidara, nidara-project, the shell bar, dock, control center, notification center, prism/search, app grid, overview, system menu, settings window, lockscreen, or greeter; asks to edit files under `apps/`, `toolkit/`, `session/`, `hyalo/`, `ui/installer/` or `ui/lib/nidara-kit/`; wants to modify `hyalo.toml`, SCSS in `styles/`, a `core/` service, or run `install.sh`. Also trigger on questions about reloading the UI (Super+Shift+R), `nidara-ipc` IPC, `Status.ts`, the build bundles, or the Nidara design system. ALWAYS consult this skill BEFORE editing files in this repo — strict conventions (no `Adw.OverlaySplitView`, no transform scale on clickables, no hardcoded colors, scoped CSS only, IPC via `ShellActions` not `globalThis`) are easy to violate without it."
---

# Nidara

> Repo: `github.com/nidara-project/nidara-desktop` · License: GPL-3.0-or-later, except the kits = LGPL-3.0-or-later: `toolkit/` (the Rust kit; the applications on it live in `apps/` and are GPL) and `ui/lib/nidara-kit/` (every kit file carries the SPDX line; CI checks it) · Version: read `VERSION` at the repo root (do not restate it here — this line said 0.1.0 while the file said 0.7.2).

## What this project is

Nidara is a **full Wayland desktop environment** for Arch Linux — not a theme, not a set of scripts. It registers as a proper Wayland session (like GNOME/KDE) and is launched by the display manager. The compositor is **Hyalo**, our own (below); the shell, Settings and the lock screen are Rust (`apps/`) on the kit in `toolkit/`; what is still TypeScript (the live medium's installer and the frozen TS kit it uses) is **TypeScript → GJS** on **GTK4 + gtk4-layer-shell** (libadwaita fully removed), hosted by **our own `Gtk.Application` in `ui/lib/nidara-kit/platform/host.ts`** and bundled by **our own `scripts/bundle.sh`** (esbuild), styled with **SCSS** and painted with **Cairo** where shapes get custom (dock squircles, workspace dots, resource rings, schematic).

⚠️ **Hyprland is GONE since #685** and **AGS since 2026-08-18**: the compositor is **Hyalo**, our
own, on Smithay (Rust), in `hyalo/`; the login is ours too (`nidara-login` running `nidara-lock`,
#1195). The next release (Rust, Hyalo only) is a CLEAN INSTALL — no upgrade path from the TS
release; old personal config it does not understand is ignored, never fatal. What went and why:
`references/history.md`.

The TS shell and the TS Settings (`ui/shell/`, `ui/settings/`) were deleted in #1204; the icon
theme lives in `assets/` at the root, Settings' strings in `i18n/locales/`. **Much of the
references still describe the Hyprland session and the TS shell** (HyprlandState, hyprland.lua,
`core/`, `Status.ts`, layer rules, `nidara-ui`…): read those passages as history, never as how
the desktop runs, and never look for those files. Where
a piece of the desktop was shaped around a Hyprland limit, #708 decides the structural change.

⚠️ **Hyalo starts the Rust shell by default** (#1017): `nidara-shell.service` runs
`nidara-shell --bar` after the full session daemon; `nidara-ipc` defaults to native routes. The
shell's notes (B2/B3 notifications, the one icon memory, Applications1, the dock and bar
surfaces) are in `references/rust-shell.md` — read it before touching `apps/shell/` or
`session/daemon/src/applications/`.
The TS conventions below still apply to the remaining
TS (the installer and the frozen TS kit).

⚠️ **Widgets are built imperatively — there is no JSX in this repo** and none of Gnim's reactive
primitives are used, despite the `.tsx` extensions. Read `references/architecture.md` ("There is no
JSX in this repo") before writing a widget; a JSX-shaped contribution will not match anything here.

The aesthetic is "Nidara literal": heavy-blur glass capsules with a 1px inner white edge, soft outer shadow, top sheen; the accent color is used **only for active/selected state** — with one exception, MENUS: the shell's menus and every dropdown's list, whose row under the pointer is filled with it (design-system.md → "Context menus").

It is also **AI-native by design**: this skill ships *inside* the repo so that any user's agent — whichever it is: `AGENTS.md` is every agent's entry, `CLAUDE.md` only imports it, and `.agents/skills/nidara` is a symlink here; edit only `.claude/skills/nidara/` — can extend, customize, and fix their own desktop — and propose globally-useful improvements back upstream. If you're helping a user with their installed copy rather than the project itself, start at `references/agent-contribution.md`.

Native dialogs use `nk::assemblies::Dialog` or `nk::assemblies::Alert` as an `xdg_toplevel` (#1185).
An app dialog is modal over its parent. A system dialog is parentless and lets
Hyalo own placement, activation, attention and the lock boundary. The kit owns
response ordering and Enter/Escape. The shell's service model only supplies
content, response eligibility and asynchronous replies. Start at `toolkit/DIALOGS.md`.

## What each program is built from

The desktop's programs are Rust on the kit (`apps/`, one Cargo workspace with `toolkit/`). One
TS bundle is left in the tree, the old installer, which no package ships any more:

| Bundle | Source | Output binary | Role |
|---|---|---|---|
| **Shell** | `apps/shell/` (Rust; the TS shell was deleted in #1204) | `/usr/bin/nidara-shell` | Desktop: bar, dock, panels, banners |
| **Settings** | `apps/settings/` (Rust since #1103 8z) | `/usr/bin/nidara-settings` | Independent settings application (#571) |
| ~~Greeter~~ | — | — | **Gone in #1195 step 4**: the login screen is `nidara-lock` in login mode, under our own login manager `session/login` (`nidara-login`); greetd is not used (`references/dev-workflow.md` → "The login manager") |
| ~~Lockscreen~~ | — | — | **Rust since #1195**: `apps/lockscreen/` → `/usr/lib/nidara/nidara-lock`, an ext-session-lock-v1 client of the kit, started by Hyalo through `bin/nidara-lock` (`references/dev-workflow.md` → "The lock screen") |
| **Installer** | `apps/installer/` (Rust; the old TS one is `ui/installer/`) | `/usr/bin/nidara-installer` | The live medium's installer, a front-end over `archinstall` |

The old TS installer has its own `app.ts`, `package.json` and `scripts/bundle.sh` invocation; the kit it loads is built from `ui/lib/` (`npm run build` there). The lock screen left the TS bundles for Rust in #1195, the greeter went with greetd in its step 4, and the shell and Settings in #1204.

⚠️ **The installer does not ship with the desktop** (a split package), **archinstall owns the
disk**, and **every refusal belongs on the page that asked**: `references/installer.md` before
touching `packaging/nidara/PKGBUILD` or `apps/installer/`.

## The thirteen inviolable commandments

These are non-negotiable. Violating them produces bugs that are hard to debug because the symptoms don't point at the cause.
Several were written for the TS shell (deleted in #1204): where one names a TS file, the file is
gone and the rule holds for what is left in TS (the installer, the frozen TS kit); the rule's
intent holds for the Rust desktop too.

1. **Never use `Adw.OverlaySplitView` in Settings** — use `NidaraSplitView` from `ui/lib/nidara-kit/`. Adw's version breaks capsule margins.
2. **Never write unscoped global CSS** — a surface's CSS goes inside its window's selector
   (`#nidara-bar, .nidara-bar-window` — every panel, island and app grid included / `#nidara-dock …` /
   `window.nidara-settings-window`). The design system's global layer is the sole exception:
   the kit's sheet (`ui/lib/nidara-kit/styles/`: tokens, `_components.scss`, the base layer),
   `@keyframes`. Scope table and
   the two traps in `references/design-system.md`.
3. **Kill zombies before debugging.** "My change won't show" almost always means the old process is still drawing: the service is still the binary from before you installed. Restart it (Super+Shift+R for the shell), or `killall nidara-shell` when the restart misbehaves.
4. **State never touches the UI, and widgets never flip each other directly.** One owner decides what is open (in the TS shell it was `Status.ts`; in the Rust shell, the shell's model), and the views follow it.
5. **Every panel lives inside the Bar's window** — the Control Center, the Notification Center, the search, the system menu, the Activity Island (capsule, chips AND every mode) and the app grid. **No exceptions** since #708 point 3 (owner, 2026-10-06: the bar is the one surface every panel hangs from; the dock stays a surface of its own). On Hyalo the compositor paints their glass from the shapes they declare.
   - **Why one surface.** Hyalo draws each surface's glass on its own, under ALL of that surface's content, so pieces can only melt into one silhouette (capsule ↔ panel morphs, fusion, #705) within one surface — and a panel on its own surface over the bar would be glass on glass, which the reference material avoids.
   - **The rule that replaces the island's old reason** (it had a layer of its own so its modes could blur the bar's capsules under them): a panel that grows over the bar's row takes the groups it covers OUT of the way — they fade with the capsule's content. Never stack glass on glass. Today only the overview is that wide.
   - **The app grid's old reason** (Hyprland charging a layer's blur by its BOX) does not exist on Hyalo, which charges per declared shape. Over a fullscreen window the grid still opens: the bar's surface rises to OVERLAY for as long as it is up, with the row hidden.
   - A further surface of its own needs a reason of this kind, decided with the owner — not convenience. The agent pointer (a click-through cursor overlay, not a panel) is the one other shell layer. See `architecture.md`.
6. **IPC goes through `nidara-ipc`** (`session/ipc/`, native routes to the Rust session) — never a side door between processes.
7. **A window that is an APPLICATION window declares its own app-id.** Nidara's regular windows (Settings, About, their dialogs) pass their app id in the kit's window options (`WindowOptions::new("nidara-about", …)`), so Hyalo's rules and the dock file them under a name the desktop registry actually has; in TS, `setWindowAppId` from `ui/lib/nidara-kit/platform/app-id.ts`. Do NOT go back to remapping a class in `AppService`: that remap existed only because AGS forced the app-id to `io.Astal.ags`, and it is deleted. Two silent traps live in `app-id.ts` (the `GdkWayland` import, and `map` vs `realize`) — read its header before touching it. *(This commandment used to say the opposite; the AGS host went on 2026-08-18.)*
8. **`AboutWindow` is create+destroy, not hide. Settings exits on close** since #571: it is a separate application, relaunched on demand. Its page cache lives only while it is open.
9. **No CSS `transform: scale` or `transform: translate` on clickable widgets.** GTK respects them but they break hit-testing. Use `margin` or scale in Cairo; on the Rust kit, motion is Hyalo's (`nidara-layers-v1`, see `references/design-system.md`).
10. **No hardcoded colors. No emoji as iconography.** Resolve against `--nidara-*` tokens; use SVGs in `assets/nidara/assets/scalable/` or the `nd-*-symbolic` icon set — interface icons are asked for ONLY by `nd-` names of the Nidara icon spec (`assets/icons/nidara/SPEC.md`), never by freedesktop names; those are for APP icons.

11. **We use GTK, with OUR styles. Nothing by default.** (Owner's decision, 2026-09-20 —
    tech-debt #107, a STANDING DECISION.) A GTK widget that enters this codebase arrives WITH its
    rules in one of our stylesheets, or it does not ship. The old habit — drop the widget in, see
    GTK's default, patch it afterwards — is what produced a toggle that looked like Nidara in the
    shell and like GNOME in the installer, and a "blank theme" hack to paper over the difference.
    Our own processes run on **no GTK theme at all** — `GTK_THEME=Empty`, which GTK itself ships in
    its gresource, selected through `useNoGtkTheme()` in `ui/lib/nidara-kit/platform/gtk-theme.ts` — so whatever our
    CSS does not draw is drawn by nothing. Never name a theme instead: one that resolves to nothing
    loads GTK's FULL built-in theme, silently (measured).
    🔴 **And it must never reach a CHILD.** `GTK_THEME` is inherited, and GTK re-reads it at
    every theme update, so it cannot be unset once we are up (measured: unset it, flip dark
    mode, and the shell loads Adwaita). Until 2026-09-27 every app the dock, the app grid or
    Prism launched therefore came up with NO theme. Every child process starts through
    `spawn()` in `ui/lib/process.ts` (`exec`/`execAsync` use it), which leaves it behind;
    `scripts/ci/child-env-check.mjs` fails on any other way of starting one in the desktop
    bundles (`Gio.Subprocess.new`, `GLib.spawn_*`, `Gio.AppInfo.launch*`…).
    ✅ **The original four bundles are there since 2026-09-23** — the shell was the last (tech-debt #107
    step 5). What is under a node none of our classes reach is the **base layer**,
    `ui/lib/nidara-kit/styles/_base-layer.scss`: GTK's own GEOMETRY for each node (read out of libgtk's
    gresource) with OUR paint. Copy GTK's box, never invent one — shell widgets that declare
    colours but not padding had been taking their box from the theme, and a base `button` with
    10px more padding truncated a Control Center label. Read the file's header before adding a rule.
    ⚠️ This is about OUR processes. Third-party applications keep following gsettings
    `gtk-theme`, a different lever entirely. **And the other half of the same decision, taken the
    same day: a Nidara APPLICATION is never reskinned by a foreign GTK theme either.** `nidara-kit`
    is the platform library — what libadwaita is to a GNOME app — so Settings, the installer and any
    app we publish outside this repo carry our look as a dependency, and the user's customisation
    axis is the appearance portal (accent, colour scheme, contrast, font), which reaches ours AND
    everybody else's apps. A Nidara GTK theme for THEIR apps is a separate artefact we do intend to
    ship, and its body is the base layer of tech-debt #107. The lever table — who moves what, and how
    far it reaches — is canonical in `references/design-system.md` ("Who may change each layer").
    `scripts/ci/style-ownership-check.mjs` is the gate.

12. **Never imitate the compositor in an app.** On Hyalo, the glass and the states of what is
    made of glass (hover, press, the destructive red, the ink) are Hyalo's, declared through
    `nidara-material-v1`; the window controls are Hyalo's entirely (`nidara-window-controls-v1`).
    The app draws content and owns input, focus and accessibility; it paints glass or a wash
    itself only as the fallback when the protocol is absent. Missing a capability → extend the
    protocol, never copy it in the client (owner, 2026-10-26). **A piece of
    glass is tinted; what lies on glass, or is on or chosen, has its exact colour, and Hyalo
    draws both.** All the rules, the kinds and which piece uses what: `toolkit/GLASS.md`.

13. **Only kit components. Never a widget by hand.** (Owner's decision, 2026-11-12, #1079.) Every
    interface (a shell surface, a Settings page, a dialog, an outside app) is built only from the
    toolkit's components, in new work and in what already exists. A component the kit lacks is
    added to the kit first, with its tokens, states, keyboard, readers and agent risk, and then
    used. Never place, paint or hit-test a widget inside a surface "for now". The kit is one
    kit for apps and shell, comparable to GTK or AppKit, with `nk-view` as its base; it covers the
    whole of `toolkit/CATALOG.md`, checkboxes included. Truly custom content (a chart, a picture)
    is drawn inside the kit's drawing node, never as a stand-in for a widget. Today's hand-made
    shell surfaces are debt that #1079 moves onto the kit. Exceptions are the
    owner's alone; the dock, with its own measure rule, may be one. A PR that adds a hand-made
    widget is not merged.
    **And every piece of the kit has one LEVEL** (owner, 2026-12-06, #1296): platform, basic
    elements, widgets made only from those elements, optional ready-made assemblies (a window
    with a sidebar is one, not what every window is), and the host that runs a tree on any
    surface. A new piece states its level before it is written; a widget never opens a
    surface, places its own content or loads its own style. The table, and where each piece
    stands today, are `toolkit/VIEW.md` → "The kit's levels".
    A widget that needs pictures of its pages declares each group through
    `Component::previews` (VIEW.md §30). The host captures the old source and
    validates the opening focus after layout. Keep widget types and private key
    conventions out of the window.
    A level 3 assembly lives in `nk::assemblies` (the dialogs, the file views, `SidebarLayout`),
    never at the root of `nk::` beside `Button`. What only the desktop uses (hosts, tiles, the
    icon grid, the notification card, the window chooser) is `nk::shell`, never offered to apps;
    the rest of `nk::` is promised to them: `toolkit/STABILITY.md`, `node scripts/kit-api.mjs`.
    Use `Window::with_layout(SidebarLayout::new(labels))` for the split assembly. It
    owns navigation and the narrow overlay. The window hosts its content, title
    band and lifted pane (VIEW.md → "The sidebar assembly").
    **Placing is one rule** (#1200): a node's `Place` (`Node::across`, `down`, `margin`) over
    its parent's default, turned into a position only by `layout.rs`'s `settle`. Use
    `Node::margin_px` for component tokens already resolved to logical pixels. Never compute
    a rect inside a component; never add a second way to place (`VIEW.md` → "The pieces a
    widget is made from"). A layout change is proven with the gallery's placed rects compared
    before and after, not by eye. For a menu or popover trigger, the centred glyph and its
    margins belong to the body. The frame provides the minimum side.
    **Attach `Press` for standard activation** (#1200). In a migrated `nk-view` component,
    declare it in `Component::press_behavior` and handle `activate` if the default action and value
    need more work. The view handles pointer release over the armed target and Enter/Space.
    See `toolkit/VIEW.md` → "Input behaviours". A member of a selection another control
    keeps (a long list's row) attaches `Select` instead: the owner's `Component::pick` gets the
    member, the modifiers and the clicks, and the owner keeps the keys.
    **A transient thing closes on an outside press through the FOCUS GRAB**, never by taking
    the whole output's input: mark the view with `Host::set_transient`, hold the grab with
    `Host::sync_grab`, and close on `Event::FocusGrabCleared` with `Host::grab_cleared` (`VIEW.md`
    → "The focus grab: the host holds it"); never call `Surface::set_focus_grab` beside a host. The input stays the glass, so the press also
    reaches the window under it. Whole-surface input is only the fallback without the grab.

## Toolkit, library, apps: who decides what

Three layers, each depending only on the one before it. Read this before adding or changing
anything on screen.

| Layer | Where | It decides |
|---|---|---|
| **Toolkit** | `toolkit/crates/nk-view` | how a piece works: states, keyboard, pointer, focus, readers, placing (GTK's part) |
| **Library** | `toolkit/crates/nk-library` | Nidara's look and its ready-made pieces: sections, sidebars, avatars, cards (libadwaita's part) |
| **Apps** | `apps/` | which pieces, with which words and data, and what happens; nothing else |

- **A size, a text style, a width or a gap belongs to the piece, never to the screen that uses
  it.** If a constructor asks each app for one, and every app passes the same or, worse, a
  different one, the piece is wrong: take the argument out and settle it once. This is how a
  row's icon came to be 18, 20, 24 and 28 px, and a two-line alert 800 px wide.
- **When two screens differ, or one looks wrong, fix the piece.** Never the screen. Look for the
  rule first (`toolkit/VIEW.md`, then this skill): if it is written, apply it; if it is not,
  write it where the piece is, in the same change.
- **An option is added to the piece only when two real uses need it**, with the usual case as
  the default (`.chevron()`, `.icon(name)`, `DialogContent::wide`).
- **Colour on glass is Hyalo's.** Never lay a filled shape over glass to tint it.
- **The gallery only reflects the kit.** It builds each sample as an app would and assembles
  nothing by hand; a sample that needs help shows a fault of the piece. Library pieces are on
  the library's pages (`each_piece_is_in_its_layer`).
- **A piece is finished** when it is in its layer and needs nothing from above; works whole by
  itself; has its rule written in one place; the gallery shows it as it is, in every state, on
  glass and off, light and dark; and `nk::audit` passes on it with pointer and keyboard,
  enabled and disabled. Look at it on glass too: pictures once came out empty there while
  every other sample was right.

## Stepped input in the Rust toolkit

Slider attaches `Drag` and `Step` (#1200). The widget declares its axis, track and range.
The kit handles capture, clamping, snapping and range keys, and the widget handles the
reported values. Arrangement and ImageCropper attach `Drag::offset`; they receive both
input axes from pointer-down and decide how to project or constrain that displacement.
ColorEditor's area attaches `Drag::point`: the pointer's position from the press on, so a
press jumps the thumb there. See `toolkit/VIEW.md` → "Input behaviours".

## Editing input in the Rust toolkit

Attach `Edit` for standard field input (#1200). EditableField (including SearchEntry),
PasswordEntry and TimeField apply its commands to their own state. PasswordEntry
accepts IME commits and consumes copy and cut locally. See `toolkit/VIEW.md` → "Input behaviours".


## Quick orientation: where to start

Before doing anything that touches code:

- **Writing or changing a WIDGET** (a bar item / CC tile) → in the Rust shell, `apps/shell/BAR.md`
  → "Sources" and `apps/shell/CC.md` (the tile registry). `references/writing-a-widget.md` is the
  old TS shell's page; its rule still holds.
- **Working on independent Settings** → `references/architecture.md` → "Settings is its own application" (the bus entry, process role, IPC, rollback). It is the Rust app since #1103 8z; `bin/nidara-settings` starts it.
- **Changing dock/bar/CC behaviour** → the Rust shell, `apps/shell/` (its `SESSION.md`, `ICONS.md`, `B3.*.md`) and `toolkit/VIEW.md`; `references/architecture.md` and `references/state-and-ipc.md` for IPC and the rules that outlived the TS shell.
- **Editing SCSS, restyling anything, working on the design tokens** → read `references/design-system.md`.
- **Anything about how the glass behaves** (its kinds, shadows, veil, a control's answer to its backdrop) → `toolkit/GLASS.md`, the one page: the kinds and their exceptions, and which colour each piece takes; the values in `toolkit/tokens/glass.json`. Do not give a piece behaviour of its own.
- **Adding a session service or a setting** → the session daemon, `session/daemon/` (`Config1` in `src/config/`), and `references/state-and-ipc.md`.
- **Working on the build or session boot** → read `references/dev-workflow.md`.
- **Touching the Assistant** (`bin/nidara-agent`, a wire lane, or what it can perceive) → read `references/dev-workflow.md`: the fake-brain walk, the wire-lane re-sync procedure, and the terminal bench for perception claims (a model that answers from a stale read looks identical in the island — only the log tells you).
- **Making a new app on the Kit** → `toolkit/new-app/nidara-new-app "My App"` (installed: `nidara-new-app`); what it creates carries its own `AGENTS.md`
  and the **`nidara-app` skill** (`.claude/skills/nidara-app/`): how to make an app from an empty folder to
  a package. Follow it for any app, and change it when an app needed something it does not say.
- **Porting an existing GTK or SwiftUI app to the Kit** (by hand, with an agent, or translating `.ui`/Blueprint) → `references/porting.md`, with `toolkit/gallery/catalogue.json` as the component map.
- **Debugging something weird, or considering a refactor** → check `references/tech-debt.md` first — it might already be a known issue, or a **standing decision** telling you not to do what you were about to do. It holds only what is still owed; the bodies of resolved items live beside it in `references/tech-debt-resolved.md` (same numbers, never reused, indexed at the bottom of the live file).
- **Working on Hyalo** (`hyalo/`, the compositor of our own — a preview session until #685),
  or on anything in the shell that must work on BOTH compositors → `references/hyalo.md`.
- **Adding an event a user's scripts can react to, or asked "can I run something when X happens?"** → `references/user-hooks.md`. The event table lives in `bin/nidara-hook` and nowhere else.
- **Helping a user customize their OWN installed copy** (not the canonical repo) → read `references/agent-contribution.md` FIRST. It tells you whether a change is personal (→ config layer), should become a Setting, or is a global improvement worth proposing back upstream as a PR.
- **The Rust shell** (bar, dock, NC, CC, Applications1, the shell's IPC client) → `references/rust-shell.md`.
- **Building with the Rust kit** (`nk::` components, the gallery, fields, lists, focus, the file chooser) → `references/rust-kit.md`, after `toolkit/VIEW.md`.
- **The CI jobs, or adding a check** → `references/dev-loop.md` → "The CI jobs".
- **The agent and computer-use commands** (`nidara-a11y`, `nidara-act`, `nidara-type`, `nidara-click`, `nidara-agent`, `nidara-mcp`) → `references/dev-loop.md`.
- **The installer's packaging and disk rules** → `references/installer.md`.
- **Why a reference mentions Hyprland, AGS or the TS shell** → `references/history.md`.

The references are short and load-on-demand. Don't try to hold the whole project in context; read the specific reference you need.

## The dev loop in one screen

```bash
./install.sh --dev                       # one-time setup: system binaries + ~/.config/nidara/.dev
# it ends by try-restarting the running sessiond and Rust shell: a service
# left on a replaced binary runs the DELETED file, and Hyalo denies its calls (#1076)
# ... edit the Rust in apps/ or toolkit/, build only the crate you touched ...
# In a graphical session:
Super+Shift+R                            # restart the Rust shell (systemctl --user restart nidara-shell.service)
journalctl --user -u nidara-shell -u 'wayland-wm@*' -f   # the shell's and Hyalo's logs
killall nidara-shell                              # nuke a stuck shell when the restart misbehaves
cd ui/installer && npx --yes -p typescript@5.7.3 tsc --noEmit -p tsconfig.json   # local typecheck (needs the git-ignored @girs/)
cd ui/lib && npm install && npm run build   # the kit's sheet + modules (needs the `esbuild` package)
nidara-ipc listActions                  # discover the shell's IPC surface (JSON)
nidara-ipc dumpState                    # live shell state as JSON (overlays, version, effective compositor layout `compositorLayout`…)
nidara-ipc describeConfig               # agent-facing settings: schema + current values (JSON)
nidara-ipc setConfig <key> <value>      # change a setting officially through Config1 (validated; refused unless Settings → AI allows agents to change settings, a switch only the installed Settings can flip)
nidara-ipc screenshot [path]            # capture the focused monitor → PNG path (visual verification; gated)
nidara-ipc listWindows                  # windows as JSON; listWorkspaces, focusWindow… (full notes: references/dev-loop.md)
nidara-ipc disableComputerControl       # kill switch: revoke AI control instantly (also: click the bar indicator, or Super+Shift+Esc)
nidara-hook --list                # the desktop events a user's own scripts can react to, and what each passes (~/.config/nidara/hooks/<event>.d/*). `nidara-hook <event> [args]` fires one by hand — that is how a hook gets tested. The table in bin/nidara-hook is the ONLY list; CI checks it against the call sites
nidara-doctor                     # Markdown diagnostic report (bug/PR evidence)
nidara-doctor --log               # the shell log's CRITICAL/WARNINGs since the shell last started, one line per KIND with its count — read this after a reload, not a tail (a tail shows what fired last, a count shows what is broken). (The TS shell also raised a notification on a CRITICAL in dev mode; that went with it in #1204.)
# Computer use (nidara-a11y/act/type/click), the Assistant (nidara-agent) and nidara-mcp: references/dev-loop.md
```

The CI jobs and the rules for them are in `references/dev-loop.md` → "The CI jobs". Three that
waste real time when forgotten:

- ⚠️ A REQUIRED check skipped by a path filter never reports and **stalls the merge queue**: skip
  the *work* inside a job, never the job.
- 🔑 **A PR's CI aims at 15 minutes** (owner, 2026-10-19): a NEW check goes to the nightly run by
  default, runs on PRs only scoped to the paths it can catch, and never depends on the runner's
  speed — such a check is fixed or removed, never retried.
- ⚠️ **`apt-get` in CI only through `scripts/ci/apt.sh install …`**; vkms through
  `scripts/ci/load-vkms.sh`.

## When in doubt

- **The TypeScript kit (`ui/lib/nidara-kit/`) is FROZEN** (owner, 2026-10-15, #818): fixes only, no new components, no new features. Nidara is getting its own toolkit, in Rust, designed together with Hyalo, starting with Settings. Anything added to the TS kit now would only be rewritten. If a task seems to need a new kit component, say so and point at #818 instead of building it here. The kit's design rules (measurements, tokens, the measured glass) stay valid: they are the new kit's specification. The Rust kit, its crates and how they fit: `references/rust-kit.md`.
- The codebase is intentionally **pure GTK4 + Cairo** for anything custom-painted (Dock, Bar, dots, rings, schematic) and **GTK + custom CSS** for floating overlays. **libadwaita has been fully removed** — windows are `Gtk.Window`, `Adw.AlertDialog` → `showNidaraAlert`, `Adw.Clamp` → `NidaraClamp`, and dark/light is driven by `Gtk.Settings.gtk_application_prefer_dark_theme` in the shell (no `Adw.init()`). Every OTHER process — installer, lock screen, any app — learns the accent, the mode and the opacities from the **Settings portal and only from it**; the greeter, outside any session, reads the mirror. That is the appearance contract in `references/architecture.md` — read it before a new window needs a colour. Don't reintroduce any `Adw.*`. See `references/design-system.md`.
- The TS shell's state model (`Status.ts`), dock (`DockCore.tsx`, `DockPhysics.ts`) and glass painters (`common/ShellGlass.ts`) were deleted with it in #1204; passages in the references that describe them are history. The Rust dock is `apps/shell/src/dock.rs`.
- The dock's springs (`apps/shell/src/spring.rs`) **substep internally**. Never integrate a spring with a raw frame `dt`: semi-implicit Euler diverges when `damping·dt > 2`, and the frame clock can stall (a fullscreen window occludes the dock) — that combination once exploded the auto-hide slide to 1e+68 px (2026-07-18). Stability comes from the substep, not from a clamp on `dt`.
- **The shell's skin is DARK** (white ink) whatever the system mode and whatever the wallpaper, since 2026-09-30, except where a surface follows the mode (the dock, the app grid); a light skin is to come back as a Setting, not defined yet. **Hyalo paints the glass**: the shell declares its panes' shapes and material (`nidara-material-v1`) and paints only content and state. The TEXT is white and turns dark per pane only where Hyalo measured the whole backdrop under it white (the ink, `references/hyalo.md` → "The ink"); the Control Center and the notifications stay white, the dock follows the system MODE. What the glass does to the backdrop is each kind of pane's TONE (ceiling, levels, saturation, wash, ambient), its BLUR a mix of three by the pane's size, and its shadow lies OUTSIDE its glass, by size — `references/hyalo.md` → "The tone", "The blur", "Each pane's shadow". The TS shell's painters (`common/ShellGlass.ts`, `trackGlass`…) were deleted in #1204.
- Sliders are **one component**: `makeSlider` (Cairo) in `ui/lib/nidara-kit/slider.ts` — horizontal or vertical, optional thumb, custom non-warp input. There is no native `Gtk.Scale`. It lives in the KIT, so it gets its accent and its surface mode from the **appearance seam** (`nidara-kit/appearance.ts`) that each bundle registers once in `app.ts` — never by importing `ThemeManager`. See `references/design-system.md`.

## The Rust kit in one screen

🔑 **Write `nk::`, never `Node::` (#1079, owner 2026-11-18).** Apps and the shell depend on the
`nidara-kit` package (`toolkit/crates/nidara-kit`, lib name `nk`) and build with its types
(`nk::Row`/`nk::Column`, not `Box`; `nk::Label`, `nk::Button`, `nk::ListRow`…; the whole table is
`toolkit/VIEW.md` → "How an app writes it", and `references/rust-kit.md` → "Shell views (nk-view)"
lists them with their sections). One form: `new` + setters + `.into()` into a `Vec<Node>`;
`use nk::prelude::*` for `grow`/`width`/`height`. `Node`'s constructors are crate-private. A new
component is born as an `nk::` type, never as a `Node::` function. **Two packages stand behind
`nk::`**: the toolkit (`crates/nk-view`, how a piece works, as GTK) and Nidara's library over it
(`crates/nk-library`, its own pieces and `nk::assemblies`, as libadwaita). The toolkit cannot name
the library; decide which one a piece belongs to first (`toolkit/VIEW.md` → "The toolkit and the
library").

The rest — native structural widgets, `nk-platform` appearance, every component's rules
(lists, fields, focus, pictures, the file chooser, dialogs), **glass only for what lies over
content**, **a component is done when it has a gallery page** (enforced by
`every_public_component_of_the_kit_is_on_a_page`), and **a kit name says what the piece is,
never who used it first** — is in `references/rust-kit.md`. The full list of `nk::` types is
`toolkit/VIEW.md` → "How an app writes it".

## Keep this skill current (part of "done", not a follow-up)

This skill is only useful if it matches reality. **When a change introduces or alters
something that needs explanation** — a new mechanism, a non-obvious pattern, a "why is it
done this way", a new shared component, or a gotcha that bit you — **update the skill in the
same change**:

- Put the *how/why* in the right `references/` file (architecture / design-system /
  state-and-ipc / dev-workflow), not just in the commit message. If a contributor's agent
  would need it to work correctly, it belongs here.
- Keep `references/tech-debt.md` honest: **add new debt or deferred work** you created or
  found, and when you resolve an item **move its body to `references/tech-debt-resolved.md`**,
  keeping its number and leaving its line in the live file's index. Do not renumber, and do not
  delete outright — several resolved items still carry a rule that binds. The live file must
  read as what is still owed.
- Fix any statement in `SKILL.md`/references that your change made wrong.
- Keep `SKILL.md` an entry page, under ~40k characters: the rules every change needs and the
  index of where to read next. Per-feature detail goes in a reference (`rust-shell.md`,
  `rust-kit.md`, `dev-loop.md`, `installer.md`, `history.md` or the older ones) with a pointer
  from the index; a long `SKILL.md` gets cut when a session's context is compacted.
