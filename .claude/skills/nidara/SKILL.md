---
name: nidara
description: "Authoritative reference for working on the Nidara desktop environment codebase — a full Wayland session for Arch Linux on its own compositor, Hyalo (Rust, Smithay), with a Rust shell and a TypeScript/GJS Settings on GTK4 (no AGS, no Astal, no Hyprland). Use this skill whenever the user mentions Nidara, nidara-project, the shell bar, dock, control center, notification center, prism/search, app grid, overview, system menu, settings window, lockscreen, or greeter; asks to edit files under `ui/shell/`, `session/login/`, `apps/lockscreen/`, or `ui/lib/nidara-kit/`; wants to modify `hyalo.toml`, SCSS in `styles/`, a `core/` service, or run `install.sh`. Also trigger on questions about reloading the UI (Super+Shift+R), `nidara-ipc` IPC, `Status.ts`, the build bundles, or the Nidara design system. ALWAYS consult this skill BEFORE editing files in this repo — strict conventions (no `Adw.OverlaySplitView`, no transform scale on clickables, no hardcoded colors, scoped CSS only, IPC via `ShellActions` not `globalThis`) are easy to violate without it."
---

# Nidara

> Repo: `github.com/nidara-project/nidara-desktop` · License: GPL-3.0-or-later, except the kits = LGPL-3.0-or-later: `toolkit/` (the Rust kit; the applications on it live in `apps/` and are GPL) and `ui/lib/nidara-kit/` (every kit file carries the SPDX line; CI checks it) · Version: read `VERSION` at the repo root (do not restate it here — this line said 0.1.0 while the file said 0.7.2).

## What this project is

Nidara is a **full Wayland desktop environment** for Arch Linux — not a theme, not a set of scripts. It registers as a proper Wayland session (like GNOME/KDE) and is launched by the display manager. The compositor is **Hyalo**, our own (below); the shell is Rust (`apps/shell`) on the kit in `toolkit/`; what is still TypeScript (Settings, the installer, the kit they share) is **TypeScript → GJS** on **GTK4 + gtk4-layer-shell** (libadwaita fully removed), hosted by **our own `Gtk.Application` in `ui/lib/nidara-kit/platform/host.ts`** and bundled by **our own `scripts/bundle.sh`** (esbuild), styled with **SCSS** and painted with **Cairo** where shapes get custom (dock squircles, workspace dots, resource rings, schematic).

⚠️ **Hyprland is GONE since #685** (owner's decision, 2026-11-28; the move was decided
2026-10-01). The compositor is **Hyalo**, Nidara's own, on Smithay (Rust), in `hyalo/`; the plan
with the parity table was issue #680, the evidence #679. The package no longer depends on
Hyprland, hypridle, hyprsunset or xdg-desktop-portal-hyprland; `config/hypr/`, the Hyprland
session (`bin/nidara`, `nidara.desktop`), the TS shell's launcher and units (`bin/nidara-ui`,
`nidara.service`, `nidara-sessiond-legacy.service`) and hypridle's sleep hooks are deleted. The
login is ours too (#1195): `nidara-login`, running `nidara-lock` on Hyalo in login mode. The
next release (Rust, Hyalo only) is a CLEAN INSTALL — no upgrade path from the TS release is
built; old personal config it does not understand is ignored, never fatal.

What is left of the TS shell is SOURCE: `ui/shell/` stays because Settings is built from it and
the icon theme lives in its `assets/`; its bundle is not built or shipped. **Much of the
references still describe the Hyprland session and the TS shell** (HyprlandState, hyprland.lua,
layer rules, `nidara-ui`…): read those passages as history, never as how the desktop runs. Where
a piece of the desktop was shaped around a Hyprland limit, #708 decides the structural change.

⚠️ **AGS is GONE, entirely, since 2026-08-18** — runtime first (`ui/lib/{host,process,file,app-id}.ts` replaced its four modules), toolchain the same day:

| was | is | what it actually was |
|---|---|---|
| `ags bundle` | `scripts/bundle.sh` | esbuild with a fixed flag set (the JS API, `scripts/bundle.mjs`, since #108 phase 3) + a bash wrapper around the JS. `--kit-external=<dir>` makes the app LOAD nidara-kit from `<dir>` instead of bundling it — the shell, greeter and lock ship that way (`architecture.md` → "The kit's CODE is loaded, not bundled") |
| `ags run` | `scripts/run.sh` | the same bundle; shell uses its native libgjs host, other entries use `gjs` |
| `ags types -d .` | `scripts/gen-types.sh` | one `npx @ts-for-gir/cli generate` call |
| `ags request` | `nidara-ipc` | a D-Bus call to `io.Astal.ags`, now `org.nidara.Shell` |

The flags in `bundle.sh` are AGS's, transcribed and **verified**: all three bundles come out
byte-identical to what `ags bundle` produced. Two of them are load-bearing and their comments say
so — `--tsconfig` (via `target: ES2020` it turns `useDefineForClassFields` OFF, and define-semantics
on a GObject subclass would shadow the property accessors) and the wrapper's `LD_PRELOAD` (no
gtk4-layer-shell ⇒ no bar, no dock, nothing in the log). See `references/architecture.md` →
"The application host is OURS" and `references/dev-workflow.md` → "The toolchain is ours".

⚠️ **Hyalo starts the Rust shell by default** (#1017, owner 2026-11-05):
`nidara-shell.service` runs `nidara-shell --bar` after the full session daemon.
No TS shell or separate dock in Hyalo; `nidara-ipc` defaults to native routes.
B2.3 is implemented with private validation; installed MCP transition/acceptance remains a gap. B2.2 details are
implemented with private validation, not installed acceptance. See
`apps/shell/SESSION.md`. B3.1 banners use the bar surface and one hub stack;
read `apps/shell/B3.1.md` before changing notification timers, actions or cards.
B3.2 adds the NC/calendar, `nc` route and journal; read `apps/shell/B3.2.md`
before changing history, hydration, bulk dismissal, restoration or retention.
History snapshots have a sequence barrier; never replay them as fresh banners.
Notification store errors must not stop sessiond or live delivery/dismissal.
Preserve damaged input, log write outages once and compact the live model on recovery.
Only viewport cards are built. The NC is drawn by `nc_view.rs` on nk-view: one
pane per card, so each card has Hyalo's eight washes to itself (#1048).
Notification ownership is signal-driven; do not add idle GetNameOwner polling.
Sender expiry is presentation-only for ordinary records; transient records expire with their banner. Token actions are
revision checked and directed to the sender. App/place/tray/banner artwork uses one process-wide
`apps/shell/src/icon_memory.rs`; surfaces keep shared references and never
start their own GetIcon worker or decoded cache (#1041). Interface glyphs and
album/window pictures are separate resources. Read `apps/shell/ICONS.md` and
`session/design/APPLICATIONS1-DOCK.md` before adding an app-icon consumer; use its
readiness API, invalidation and Busy retry rather than a surface-local loader.
Daemon icon reads validate against `session/daemon/src/applications/icon_view.rs`,
the atomically published icon metadata; do not put their pre/post-decode checks
back on `Store::call`, behind synchronous catalogue refresh. Actor effects publish
before reply; override writes withdraw/re-publish, and actor exit retires the view.
Applications1 registry invalidations are domain-specific (#1127): GIO owns standard
app/default notices; custom/missing targets use filtered, reused watches. Reuse must
rearm a retired directory instance even when its pathname is unchanged. The 100 ms
debounce is a select deadline, never a sleep in an actor branch. Only one filesystem
candidate is read off-actor; apply each finished catalogue/default/autostart result
and reread only domains dirtied since it started, so mixed/long bursts cannot starve
publication. Icon portions alone revalidate the captured theme/revision and selected
app→icon map. Current H1/usage/effects remain with GLib. Set/ResetIconOverride waits
asynchronously for that same reader to commit its icon baseline before replying;
do not acknowledge the file write then let its monitor invalidate an ensuing decode. Never put icon-tree walks or whole-monitor rebuilds back on a window,
launch, layout or default-handler path. Read applications/README.md and WINDOW-IDENTITY.md.
The TS conventions below still apply to the remaining
TS applications and frozen Hyprland source.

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

## The repo is THREE separate TS bundles, not one app

This is the single most important fact to internalize before touching anything:

| Bundle | Source | Output binary | Role |
|---|---|---|---|
| **Shell** | `ui/shell/` | `build/nidara` | Desktop: bar, dock, overlays |
| **Settings** | `apps/settings/` (Rust since #1103 8z; `ui/settings/` no longer ships) | `/usr/bin/nidara-settings` | Independent settings application (#571) |
| ~~Greeter~~ | — | — | **Gone in #1195 step 4**: the login screen is `nidara-lock` in login mode, under our own login manager `session/login` (`nidara-login`); greetd is not used (`references/dev-workflow.md` → "The login manager") |
| ~~Lockscreen~~ | — | — | **Rust since #1195**: `apps/lockscreen/` → `/usr/lib/nidara/nidara-lock`, an ext-session-lock-v1 client of the kit, started by Hyalo through `bin/nidara-lock` (`references/dev-workflow.md` → "The lock screen") |
| **Installer** | `ui/installer/` | `build/nidara-installer` | The live medium's installer — a GTK4 front-end over `archinstall` |

Each has its own `app.ts`, its own `package.json`, its own `scripts/bundle.sh` invocation. The lock screen left the TS bundles for Rust in #1195, and the greeter went with greetd in its step 4.

⚠️ **The installer does not ship with the desktop.** `packaging/nidara/PKGBUILD` is a SPLIT
package (since 2026-08-25): it builds `nidara-desktop`, `nidara-kit` (the platform library the
desktop depends on and outside apps can too — since 2026-09-23, `architecture.md` → "The kit's own
package") and `nidara-installer`, and only nidara-iso's `packages.x86_64` ever names the last — a
system somebody is using must not carry a program whose job is to erase a disk. Two consequences
that bite silently:

- anything picking "the package makepkg just built" has to say WHICH. `install.sh` installs
  `nidara-desktop` + `nidara-kit` by name, in one `pacman -U`; nidara-repo's `build-repo.sh` copies
  every package produced instead of the newest one. The old `ls -t … | head -1` would have
  installed an installer onto somebody's Arch.
- `install=` and `backup=` live INSIDE `package_nidara-desktop()`. At the top level of a split PKGBUILD
  they apply to every package.

The installer is a bundle of the desktop's toolkit, but **what it installs is not in this repo**:
its base archinstall config is airootfs content in nidara-iso
(`/usr/share/nidara-installer/base.json`), so the product's package list changes without
rebuilding anything here. `nidara-iso/INSTALLER.md` is the decision record — including why it is
not Calamares.

⚠️ **archinstall owns the disk, in both modes.** Between 2026-08-28 and 2026-09-04 `steps/run.ts`
ran `sgdisk`/`mkfs.*`/`mount` itself; #310 gave partitioning back, and `lib/disk-config.ts` now
only EMITS the `disk_config` archinstall carries out. What the bundle still writes itself is the
boot side, after archinstall: `lib/bootloader.ts` edits the loader entries, the kernel cmdline
and the mkinitcpio hook. Read `references/dev-workflow.md` → "Who owns the disk — archinstall, in
both modes" and "The installer runs in a VM, or it does not run" (the arming rule) before
touching either file.

⚠️ **Every refusal belongs on the page that asked, never on the run page.** `assemblePlan` is
first called after Install is pressed, so a rule that lives only there refuses a disk the person
already confirmed erasing. The size floor was that bug until 2026-09-17: the disk page now asks
`entireDiskFits` (and `manualProblems` holds a manual `/` to the same `MIN_ROOT_MIB`), and the
throw inside `entireDiskConfig` is the last word, not the first.

## The thirteen inviolable commandments

These are non-negotiable. Violating them produces bugs that are hard to debug because the symptoms don't point at the cause.

1. **Never use `Adw.OverlaySplitView` in Settings** — use `NidaraSplitView` from `ui/lib/nidara-kit/`. Adw's version breaks capsule margins.
2. **Never write unscoped global CSS** — a surface's CSS goes inside its window's selector
   (`#nidara-bar, .nidara-bar-window` — every panel, island and app grid included / `#nidara-dock …` /
   `window.nidara-settings-window`). The design system's global layer is the sole exception:
   `_base.scss` tokens, the TWO `_components.scss` (`ui/lib/nidara-kit/styles/` = the kit's, shared with the
   other bundles; `ui/shell/styles/` = the shell's half), `_reset.scss`, `@keyframes`. Scope table and
   the two traps in `references/design-system.md`.
3. **Kill zombies before debugging.** A stuck terminal or "styles won't refresh" almost always means a zombie GJS is still drawing the dead UI. Run `killall nidara-shell` before changing code in a loop.
4. **`core/` never touches the UI.** All visibility changes flow through `Status.ts`. Widgets never flip each other directly.
5. **Every panel lives inside the Bar's window** via `Gtk.Overlay` — the Control Center, the Notification Center, Prism, the system menu, the Activity Island (capsule, chips AND every mode) and the app grid. **No exceptions** since #708 point 3 (owner, 2026-10-06: the bar is the one surface every panel hangs from; the dock stays a surface of its own). Show/hide animations are GTK-side (`common/ScaleRevealer.ts`, `common/MorphRevealer.ts`); on Hyalo the compositor paints their glass from the shapes they declare.
   - **Why one surface.** Hyalo draws each surface's glass on its own, under ALL of that surface's content, so pieces can only melt into one silhouette (capsule ↔ panel morphs, fusion, #705) within one surface — and a panel on its own surface over the bar would be glass on glass, which the reference material avoids.
   - **The rule that replaces the island's old reason** (it had a layer of its own so its modes could blur the bar's capsules under them): a panel that grows over the bar's row takes the groups it covers OUT of the way — they fade with the capsule's content (`MorphRevealer` companions, `ActivityIsland` → `coveredBy`). Never stack glass on glass. Today only the overview is that wide.
   - **The app grid's old reason** (Hyprland charging a layer's blur by its BOX) does not exist on Hyalo, which charges per declared shape. Over a fullscreen window the grid still opens: the bar's surface rises to OVERLAY for as long as it is up, with the row hidden (`liftForGrid` in `Bar.tsx`).
   - A further surface of its own needs a reason of this kind, decided with the owner — not convenience. The agent pointer (a click-through cursor overlay, not a panel) is the one other shell layer. See `architecture.md`.
6. **IPC goes through `nidara-ipc` + `core/ShellActions`** — never reintroduce `globalThis` coupling.
7. **A window that is an APPLICATION window declares its own app-id.** Nidara's regular windows (Settings, About, Settings' modal dialogs) call `setWindowAppId(win, "nidara-settings")` from `ui/lib/nidara-kit/platform/app-id.ts` — or pass `appId` to `NidaraWindow` — so Hyprland files them under a name the desktop registry actually has. Do NOT go back to remapping a class in `AppService`: that remap existed only because AGS forced the app-id to `io.Astal.ags`, and it is deleted. Two silent traps live in `app-id.ts` (the `GdkWayland` import, and `map` vs `realize`) — read its header before touching it. *(This commandment used to say the opposite; the AGS host went on 2026-08-18.)*
8. **`AboutWindow` is create+destroy, not hide. Settings exits on close** since #571: it is a separate application, relaunched on demand. Its page cache lives only while it is open.
9. **No CSS `transform: scale` or `transform: translate` on clickable widgets.** GTK respects them but they break hit-testing. Use `margin`, scale in Cairo, or `common/ScaleRevealer.ts` for transient show/hide grow animations (snapshot-time, ends at identity — see `references/design-system.md`).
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
    protocol, never copy it in the client (owner, 2026-10-26). Full rule and the known
    departures: `references/design-system.md`, "Who draws what on glass".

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
    A level 3 assembly lives in `nk::assemblies` (the dialogs, the file views, the tiles, the
    icon grid, the notification card, the choosers, `SidebarLayout`), never at the root of
    `nk::` beside `Button`; the gallery's catalogue test reads that module.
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
- **Editing TSX widgets, adding overlays, changing dock/bar/CC behaviour** → read `references/architecture.md` first, then `references/state-and-ipc.md`.
- **Editing SCSS, restyling anything, working on the design tokens** → read `references/design-system.md`.
- **Anything about how the glass behaves** (its kinds, shadows, veil, a control's answer to its backdrop) → `references/design-system.md` → "The glass material": the ONE base and its exceptions. Do not give a piece behaviour of its own.
- **Adding a new core service or modifying state** → read `references/architecture.md` (core/ section) and `references/state-and-ipc.md` (Status.ts).
- **Working on the installer, build, or session boot** → read `references/dev-workflow.md`.
- **Touching the Assistant** (`bin/nidara-agent`, a wire lane, or what it can perceive) → read `references/dev-workflow.md`: the fake-brain walk, the wire-lane re-sync procedure, and the terminal bench for perception claims (a model that answers from a stale read looks identical in the island — only the log tells you).
- **Porting an existing GTK or SwiftUI app to the Kit** (by hand, with an agent, or translating `.ui`/Blueprint) → `references/porting.md`, with `toolkit/gallery/catalogue.json` as the component map.
- **Debugging something weird, or considering a refactor** → check `references/tech-debt.md` first — it might already be a known issue, or a **standing decision** telling you not to do what you were about to do. It holds only what is still owed; the bodies of resolved items live beside it in `references/tech-debt-resolved.md` (same numbers, never reused, indexed at the bottom of the live file).
- **Working on Hyalo** (`hyalo/`, the compositor of our own — a preview session until #685),
  or on anything in the shell that must work on BOTH compositors → `references/hyalo.md`.
- **Adding an event a user's scripts can react to, or asked "can I run something when X happens?"** → `references/user-hooks.md`. The event table lives in `bin/nidara-hook` and nowhere else.
- **Helping a user customize their OWN installed copy** (not the canonical repo) → read `references/agent-contribution.md` FIRST. It tells you whether a change is personal (→ config layer), should become a Setting, or is a global improvement worth proposing back upstream as a PR.

The references are short and load-on-demand. Don't try to hold the whole project in context; read the specific reference you need.

## The dev loop in one screen

```bash
./install.sh --dev                       # one-time setup: system binaries + ~/.config/nidara/.dev
# it ends by try-restarting the running sessiond and Rust shell: a service
# left on a replaced binary runs the DELETED file, and Hyalo denies its calls (#1076)
# ... edit TSX/SCSS in ui/shell/ ...
# In a graphical session:
Super+Shift+R                            # restart the Rust shell (systemctl --user restart nidara-shell.service)
journalctl --user -u nidara-shell -u 'wayland-wm@*' -f   # the shell's and Hyalo's logs
killall nidara-shell                              # nuke a stuck shell when the restart misbehaves
cd ui/shell && npm run typecheck        # local typecheck (needs the git-ignored @girs/)
cd ui/shell && npm run build            # SCSS compile + scripts/bundle.sh (needs the `esbuild` package)
nidara-ipc listActions                  # discover the shell's IPC surface (JSON)
nidara-ipc dumpState                    # live shell state as JSON (overlays, version, effective compositor layout `compositorLayout`…)
nidara-ipc describeConfig               # agent-facing settings: schema + current values (JSON)
nidara-ipc setConfig <key> <value>      # change a setting officially through Config1 (validated; refused unless Settings → AI allows agents to change settings, a switch only the installed Settings can flip)
nidara-ipc screenshot [path]            # capture the focused monitor → PNG path (visual verification; gated)
nidara-a11y [app]                       # computer-use perception: a THIRD-PARTY app's UI via AT-SPI, same shape as queryUI (read-only; gated by allowComputerUse, default OFF)
nidara-act <app> <node> <action>        # computer-use action: invoke a named AT-SPI action on a named control (deterministic, no synthetic input; gated by allowComputerControl, default OFF, requires perception)
nidara-type text|key <app> <payload>    # computer-use synthetic keyboard via wtype (focus-verified: <app> must be the active window); same allowComputerControl gate. Focus the WINDOW with focusWindow — NOT with nidara-act … SetFocus (a control-level action GTK4 mostly does not expose; a refusal hands back the target's address in `focus`). A number goes in with nidara-act … set-value=N, no keyboard at all
nidara-click <mode> <app> …            # computer-use synthetic POINTER. EVERY verb has both forms — *-app names an AT-SPI node, *-at takes a window-relative point: app/at = left-click; rclick-app/rclick-at = right-click; hover-app/hover-at = pointer move, NO button; scroll-app/scroll-at = wheel scroll (signed dx/dy notches); drag-app/drag-at = press→glide→release between two nodes / two points (DnD / rubber-band / sliders). nidara-input.c (zwlr_virtual_pointer, compiled by install.sh) is the injector; the CLI mode is the wrapper's vocabulary and MODES[mode].action the injector's (hover-* → the C verb `move`). Focus-verified; same gate. HOVER is not a lesser click: it is the only way to reach state that does not exist until the pointer is there (tooltips, hover-revealed controls, submenus) — read the a11y tree AFTER hovering. Every action plays the fake-AI-cursor visual (accent arrow + AI badge, `agentPointer` IPC, land→confirm; a hover lingers and does NOT ripple — it pressed nothing) and ABORTS if the user moves the mouse >10 px or the kill switch fires during the animation — the user always wins; the visual is an enhancement, never a gate (shell down = silent no-op)
nidara-ipc listWindows                  # window/workspace mgmt (UNGATED — shell driving its own compositor, not computer-use): open windows as JSON [{address,class,title,workspace,floating,…}]
nidara-ipc listWorkspaces               # workspaces as JSON [{id,name,windows,active,special}]; focusWorkspace <id|±1|name>/focusDirection <l|r|u|d>/focusWindow/closeWindow/moveWindowToWorkspace/getWorkspaceMode <id>/setWorkspaceMode <id> <floating|tiling>/toggleWorkspaceMode [id]/toggleFloat|Fullscreen/…/setLayout act on them (window arg = address from listWindows OR class/title); each = one HyprlandState dispatch method. movewindow-directional + resize deliberately NOT added (active-window-only/focus-dependent + unverified Lua)
nidara-ipc focusWindow <window>         # raise/focus a window by address or class — a WM op Hyalo authorizes: for an agent it needs allowComputerControl, and success means accepted, not that focus stayed (check `focused` in listWindows); also the precondition for the synthetic keyboard (which stays gated)
nidara-ipc disableComputerControl       # kill switch: revoke AI control instantly (also: click the bar indicator, or Super+Shift+Esc)
nidara-hook --list                # the desktop events a user's own scripts can react to, and what each passes (~/.config/nidara/hooks/<event>.d/*). `nidara-hook <event> [args]` fires one by hand — that is how a hook gets tested. The table in bin/nidara-hook is the ONLY list; CI checks it against the call sites
nidara-doctor                     # Markdown diagnostic report (bug/PR evidence)
nidara-doctor --log               # the shell log's CRITICAL/WARNINGs since the shell last started, one line per KIND with its count — read this after a reload, not a tail (a tail shows what fired last, a count shows what is broken). In dev mode you are also TOLD: a CRITICAL in the shell log raises a critical notification (`core/DevLogWatch.ts`)
nidara-agent                      # the built-in Assistant's BRAIN: a BYOK LLM tool-use loop (Anthropic Messages / OpenAI-compatible via curl-SSE) whose desktop tools ARE `nidara-ipc` — so for those the assistant is just another client of the gated surface. A stdio child of the shell (spawned by core/AgentService; the island Agent mode / Super+A is its face), NOT run by hand; API key in the DE keyring (libsecret schema org.nidara.Assistant), brain config in GSettings org.nidara.ai (brain-backend/brain-model/brain-endpoint). Test with scripts/dev/fake-brain.py
                                  # ALSO reaches THIRD-PARTY apps through the same four computer-use helpers as nidara-mcp, with the same tool names — but only while the matching gate is on (`query_app` behind allowComputerUse; the ten action tools behind allowComputerControl), because the schemas cost ~2.2k tokens per step and a model told about a tool it cannot use promises what it cannot deliver. Gate re-read at the TURN boundary (grants mid-conversation take effect); a helper refusal is reported as a FAILED tool result, not an "ok" containing an error
                                  # ALSO owns a DAEMON-LOCAL file layer ("tier 1", 2026-07-27) that does NOT go through `nidara-ipc` — read_file/list_dir/search_files/edit_file/write_file/load_skill, implemented with GLib/Gio (no subprocess; only search_files spawns grep, fixed argv, never a shell). Deliberate exception to the IPC rule: MCP clients bring their own file tools, and file contents through the IPC socket would put blocking I/O on the shell's main loop. Two frontiers in the daemon — READ = prefix roots (~/.config/{nidara,uwsm,hypr}, /usr/share/nidara, the shell log), WRITE = an EXACT 3-file allowlist. Gated by allowFileRead / allowFileWrite (both default OFF since F7, like every gate; write implies read). Paths are canonicalised before the prefix check; writes refuse symlinks and refuse to touch the @autostart block; write_file refuses a file not read this session; every write commits to a git repo auto-created in ~/.config/nidara (baseline BEFORE the first write — see references/state-and-ipc.md)
nidara-mcp                        # all of the above as MCP tools over stdio (incl. list_windows/list_workspaces (reads), focus_window (Hyalo-authorized WM op), query_app → nidara-a11y, do_app_action → nidara-act, type_text/press_key → nidara-type, click_app/click_at (left + button:"right") / hover_app/hover_at / scroll_app/scroll_at / drag_app/drag_at → nidara-click; WM action verbs via run_action; .mcp.json: repo root for dev; installer-managed copy in ~/.config/nidara/ for users)
                                  # Native Rust shell and Settings expose their UI through query_app (AT-SPI); query_ui reads the legacy GTK widget snapshot.
                                  # A refusal is an ERROR to the client: a helper's `{error}` or `ok:false` answer and a non-zero nidara-ipc exit come back with isError (`helperResult`, the Assistant's rule). launch_app waits for DISPATCH only and reports `windowConfirmed`/`focusConfirmed`; a timeout is an unknown result, never a reason to launch again
```

The CI jobs stand in for a test runner (`.github/workflows/ci.yml`, every
one with a `timeout-minutes`):

| job | gates |
|---|---|
| `styles` | the SCSS of the shell, Settings, the greeter/lock sheet, the installer and the kit's own sheet (`kit.scss` → `kit.css`, loaded at runtime by the others: #108) compiles — **and the token contract holds in BOTH directions**: every bundle defines the `--nidara-*` its rules paint with (`token-contract-check.mjs`; an undefined custom property is silently dropped by GTK4, never an error), every token a bundle defines is read by something (`token-orphan-check.mjs`, with a control — an orphan is a value that drifts from the one on screen, which is how `--nidara-edge` was retuned in #600 and changed no pixel: tech-debt #106), and **the kit draws what the kit builds** (`style-ownership-check.mjs`, two controls — a kit component styled only in `ui/shell/styles/` is INVISIBLE in every other bundle, because those bundles load no GTK theme at all: tech-debt #59, commandment 11). **And the client-painted glass's model holds its numbers** (`scripts/dev/glass-legibility-probe.ts`, with a control that moves a tooltip floor — the least glass whose text reads 4.5:1 over any backdrop) |
| `typecheck` | `tsc --noEmit` over the TS bundles (the installer in full since 2026-09-22 — their one shim is `ui/lib/nidara-kit/gi-cairo.d.ts`, which must be FIRST in `include` or it is silently ignored), against a compressed `@girs/` snapshot pulled from the repo's `ci-assets` release (`@girs/` itself stays git-ignored, ≈58 MB generated; a maintainer refreshes the snapshot when it goes stale) |
| `widgets-gen` | the generated widget registry matches `widgets/` — **and the widget boundary holds**: `widgets/` imports nothing from `surfaces/`, and `common/widget-kit/` stays a leaf. Neither is a compile error (28 widget→surface imports type-checked on 2026-09-01) and the second one crashes the shell at BOOT, which `tsc` cannot see. **Also the Settings import closure** (`settings-closure-check.mjs`, #571): what Settings.tsx reaches transitively may not include another surface, a widget or a shell-only module beyond a shrink-only allowlist. **And the kit is a package** (`kit-boundary-check.mjs`, #108): nothing under `ui/lib/nidara-kit/` imports from outside it — an app outside this repo has the kit and nothing else. **And a child process never inherits our `GTK_THEME=Empty`** (`child-env-check.mjs`, with a control: every process starts through `spawn()`, commandment 11) |
| `smoke` | **a real headless boot** — official Arch packages in a container, build both C libraries (`libnidara-wl`, `libnidara-auth` + its eight signals), bundle the shell, boot it on real Hyprland over a virtual display (kernel vkms + llvmpipe); fails on death, silent IPC, JS errors or **a toolkit CRITICAL** (Gtk/Gdk/Gsk/GLib/Gjs — a failed assertion is a bug that draws nothing wrong on the spot; only a missing accessibility bus is exempt, that is the container), prints the grouped warning summary every run, and uploads screenshots as artifacts |
| `i18n` | translation parity + the ledger (`scripts/ci/i18n-check.mjs --check`) — see `dev-workflow.md` — **and the export the native Settings reads** — its tokens too: `scripts/export-tokens.mjs` (styles job) runs the token ENGINE itself over all 72 inputs (accent × mode × reduce/window transparency) over `_base.scss` COMPILED, plus `_tokens.scss`'s variables (`meta.module-variables`) and `tokens.ts`'s data; a `gi://` stub loader runs the frozen kit untouched; `settings-tokens-check.py` requires every `var(--nidara-*)` of the Settings/kit sheets in every set; and `tokens/glass.json`, the kit's glass material ASKED through its own source (`registerGlassMaterial` with a stub host; `./material` and `gi://GLib`/`Gtk` stubbed in the loader): tone/ink/shadow by pane side as steps, per dark/light × reduce transparency (a dropped-`panel` copy must fail) — (`scripts/export-settings-data.mjs` → `build/settings-data/{manifest.json,i18n/*.json}`, from the same `manifest.ts` and `i18n/locales/*.json`; `settings-data-check.py` compares it with a pattern reading of the sources, and a dropped-key copy must fail). The strings are DATA since #1204 step 1: `i18n/locales/<locale>.json`, one pair per line (`i18n/README.md`); edit those, never the exported copy |
| `skill-docs` | seven prose/consistency checks: no repeated headings anywhere under `.claude/skills` (a duplicated section is how a reference comes to contradict itself) — and ONE copy of the skill: `.agents/skills/nidara` must be a symlink to it, `AGENTS.md` must exist and `CLAUDE.md` must only import it (`@AGENTS.md`), so every agent, Claude Code or not, starts from the same text (until 2026-10-12 another agent read a hand-made copy weeks behind); `wrapping-prose-check` (a wrapping `GtkLabel` must FILL its column — documented, then violated six times, because the failure only appears in someone else's locale), `same-app-check` (the four `bin/nidara-{a11y,act,click,type}` copies of `sameApp`/`nameTokens` must not drift from `core/app-search.ts`, or perception and action disagree about what an app is called), `chrome-scope-check`, `hook-events-check` (the user-hook event table in `bin/nidara-hook` and the `fireHook(…)` call sites must be the same set — an event fired but undeclared is refused by the runner, one declared but never fired is a directory that can only stay empty), and `icon-registry-check` (every name in the table of `assets/icons/nidara/SPEC.md` — the Nidara icon spec theme authors build against, and THE list since #1204 — is an `nd-` name listed once with its shipped drawing, no drawing is orphaned, and the spec version is the same in SPEC.md, nk-icons and the theme's index.theme; a missing glyph is never an error, just a hole on screen) |
| `pkgbuild` | `bash -n` on the PKGBUILD + `depends=()` still sources as an array of ≥40 (v0.6.0 shipped with an unquoted `hyprland>=0.56` that bash read as a redirection and silently truncated the array) + **config migrations are valid bash, no-op on a fresh install and idempotent with the marker cleared** (`migrations-check.mjs`; a migration mutates a user's config once, on a machine nobody can inspect afterwards) |
| `hypr-config` | (named for Hyprland, kept because it is a required check) **game mode's session is undone** (`scripts/dev/game-session-probe.ts` drives `core/game-session-logic.ts` against a fake world, with a control) + **every window rule names something the source declares** — Hyalo's, in `config/hyalo/hyalo.toml` (`hypr-rule-check.mjs`: a rule is a string matched against a string a GTK window announces, and our windows change class at MAP — a STATIC effect sees only the birth class, a DYNAMIC one only the current one, and both traps are silent) |
| `sessiond` | `session/` (and `crates/nidara-hyalo-ipc`, a member of its workspace: Hyalo's IPC contract): locked Rust build, clippy `-D warnings`, unit tests and a private D-Bus integration with the real GJS notification client. A prior step disables `replaces_id` adoption and requires the integration to catch it. Tests history compatibility, sender signals/history retention/actions, images, and shell/daemon restart without banner replay. |
| `toolkit` | `toolkit/`: font preflight (`fc-match` must not substitute a required family), locked build and clippy `-D warnings` for the whole workspace, then nk-text's corpus on Parley and nk-render's pixel tests. The native Settings' tests read the real exports (`NK_REQUIRE_EXPORT`, generated in the job) and run a `Config1` on a private `dbus-daemon`. Two prior steps break a rule and require it caught: backspace by scalar (`combining-marks`, `scripts/ci/nk-text-control.py`) and a renderer that drops glyph runs (`scripts/ci/nk-render-control.py`). The window itself is checked in the `hyalo` job (`scripts/ci/nk-phase0-check.py`: mapped, committed glass, virtual keyboard, preedit, clipboard, at scale 1 and 1.25, each with its control). **Not required** yet |
| `agent-loop` | drives `bin/nidara-agent` against a mock provider (`scripts/ci/agent-loop-test.py`) |
| `hyalo` | Hyalo (`hyalo/`, the compositor of our own): clippy `-D warnings` and unit tests, then **the package** — `packaging/nidara/PKGBUILD` built by `makepkg -e` in the checkout and installed with `pacman -U` (desktop, kit, Hyalo) — and a boot of its tty backend (DRM/KMS through seatd) on the same vkms with the INSTALLED shell on it (`nidara-shell --bar`, `XDG_CURRENT_DESKTOP=Nidara`); a file the package lacks fails here, not at release; held to the smoke's log bar; screenshots over Hyalo's IPC. **Not required** while Hyalo is a preview (`scripts/ci/hyalo-smoke.sh`, `references/hyalo.md`). Its Rust builds are cached in `hyalo/target`, `session/target` and `toolkit/target`; a PR can only restore its own branch's cache or main's, and `ci.yml` has no push trigger, so `hyalo-cache.yml` warms main's on every push that touches `hyalo/`, `session/`, `toolkit/` or `crates/` — it tests nothing. The job's own toolkit build takes makepkg's `RUSTFLAGS` (`makepkg_rustflags`): with other flags, it and the package's build threw each other's crates away, the toolkit compiling twice per run |
| `installer-logic` | the installer's rules as pure functions — no disk, no window, no GTK. The `disk_config` it emits and the layouts `manualProblems` must REFUSE (`disk-config-probe.ts`); what the account form accepts and refuses (`account-rules-probe.ts`), whose rules are all that stand between a capitalised username and a `useradd` failure inside the chroot; and what we may touch on an EFI partition that is **not only ours** (`bootloader-rules-probe.ts`) — a shared ESP is the one case whose damage lands on somebody else's operating system, and it is unreachable from this repo. And what the run page COUNTS (`run-progress-probe.ts`), fed lines from a real install — a bar that fell back to the start would read as the install starting over. ⚠️ Each probe is preceded by a step that deletes one of its rules and requires the probe to CATCH it — a probe that has only ever printed "ok" has been run, not tested, and both of these exited 0 while printing `N FAILURE(S)` until 2026-09-05 |

⚠️ A REQUIRED check skipped by a path filter never reports, and that **stalls the merge queue** —
skip the *work* inside a job, never the job. A job skipped by its `if:` DOES report (as a pass),
which is how `scope` (`scripts/ci/ci-scope.sh`, its own self-test first) gates the long jobs:
`code=false` (every changed path a `.md`) skips smoke/hyalo/hyalo-real/toolkit/sessiond. `gates=true`
starts `hyalo-real`, the job with the real fcitx5/Orca matrices (~40 min of checks, split out of
the Hyalo job in #1126 so the nightly run fits its ceiling) ONLY when a changed path is one
they use — `needs_gates()`, a list of what RUNS them: Hyalo's input, focus, a11y, handlers,
shortcuts, binds, control, layers and focus-grab files and its Cargo files; the toolkit (not the
Settings slice); the layers protocol; Hyalo's config; the matrix checks. `full=true` adds their
controls (each assertion re-run with a fault) and scale 1.25, and the AT-SPI check's controls
(`nk-a11y-check.py`, ~2 of its ~3 min; `NK_A11Y_CONTROLS=0` otherwise) — only when the checks or the test
window's faults change (`needs_full()`; `NK_REAL_FULL=false` → `NK_FCITX5_SCALES=1
NK_REAL_CONTROLS=0`). Until 2026-10-19 `gates` was a SKIP list and almost every Hyalo PR ran
the 35 minutes (owner: "we can't lose an hour on tests that give the same result"). What a skip
lets through, the **nightly** full run on main finds (`schedule`, no base, so everything runs);
`nightly-report` opens/updates the issue "Nightly CI failed", and closes it when green. A file
the matrices start depending on? Add it to `needs_gates()` with a self-test line.

🔑 **The PR budget** (owner, 2026-10-19: "we keep adding tests and have more and more CI
problems"). A PR's CI aims at **15 minutes**. A NEW check goes to the nightly run by default;
it runs on PRs only scoped to the paths it can catch (a `ci-scope.sh` output with self-test
lines), and only if its result does not depend on the runner's speed — CI's GL is software,
and a check that races an animation, a capture or a `gjs` start against the clock fails on a
correct change and teaches everyone to re-run. Such a check is fixed (read the moment from
Hyalo — a capture's `capture.json` says where moving windows were in it) or removed, never
retried. A check's CONTROLS prove it can fail: they belong with the check's own changes and
the nightly run, not every PR. **The checks that watch an animation on screen** — minimize, motion, layer
motion (Hyalo's and the toolkit's) — run only nightly (`HYALO_ANIMATION_CHECKS`, true on
`schedule`/`workflow_dispatch` and in a local run): CI's software GL draws a frame in 2-4 s at
times, and they failed correct PRs for a whole day (owner: "I want to work on the project, not
on the CI"). A PR touching animation is checked locally (the headless cage) and by the night.

⚠️ **`apt-get` in CI only through `scripts/ci/apt.sh install …`.** A bare `apt-get update` waits
forever on a stalled Ubuntu mirror: twice on 2026-10-01 a job sat silent for 45 minutes until
Actions cancelled it, and the merge queue threw the entry out. The script sets apt's network
timeouts, caps each attempt and tries three times. Details in `references/dev-workflow.md`. vkms is loaded by `scripts/ci/load-vkms.sh`: the module if the kernel
already has it, else `linux-modules-extra-$(uname -r)`, else a plain error — on 2026-10-19 some
runners booted a kernel (7.0.0-1017-azure) with no such package in the archive at all, which
apt.sh used to report as "the mirror is not answering" while every retry was doomed.

## When in doubt

- **The TypeScript kit (`ui/lib/nidara-kit/`) is FROZEN** (owner, 2026-10-15, #818): fixes only, no new components, no new features. Nidara is getting its own toolkit, in Rust, designed together with Hyalo, starting with Settings. Anything added to the TS kit now would only be rewritten. If a task seems to need a new kit component, say so and point at #818 instead of building it here. The kit's design rules (measurements, tokens, the measured glass) stay valid: they are the new kit's specification. The new kit lives in `toolkit/`; the desktop's applications on it (shell, Settings, lock screen, file chooser) in `apps/`, members of the same Cargo workspace (`toolkit/Cargo.toml`, each app names it with `package.workspace`) so both build once with one `Cargo.lock` and one `toolkit/target`. A file under `toolkit/` is LGPL, under `apps/` GPL; what each of its pieces offers the others is `toolkit/CONTRACT.md`, changed before the code that depends on it. Its text layout is **Parley** (owner, 2026-10-15, after phase 0's corpus against Pango, #824): `toolkit/crates/nk-text`, whose README says why and how to run the corpus. The first native window is `toolkit/phase0` (`nk-phase0`, #826): `nk-render` paints nk-text's glyph runs with `vello_cpu`, `nk-wayland` is the Wayland transport (xdg-shell, shm, seat/xkb, text-input-v3, clipboard, `nidara-material-v1`). `nk-wayland` carries NO look: the app hands it the `Material` (glass, tone, shadow, shapes) with each frame. It is the ONE transport — the Settings slice runs on it too, with its own app-id (`Options`) and the window background of D6 (`Application::window_background`) — and it runs on any compositor (`capabilities()`, PHASE1.md D5: four protocols required, every other one has a fallback, unit-tested; `Options::require_material` for an app that needs Hyalo). Never give an app a Wayland host of its own: add what it lacks to `nk-wayland`. Its README has the owner's live fcitx5 steps; it needs Hyalo (the glass is Hyalo's). Accessibility is `toolkit/crates/nk-a11y`: a semantic tree the app owns (`TextInfo` is plain byte-offset data the app fills from `Editor`/`Layout`; nk-a11y converts to characters and depends on nothing of ours) projected by a **direct AT-SPI provider over zbus** (owner, 2026-10-15, #830 — AccessKit lost the comparison). A password's text is redacted in the tree before the provider sees it. Text extents come from the painted Layout as plain `TextInfo.geometry`; see `references/architecture.md` → "Native toolkit text geometry" for Unicode, coordinate and flat-review rules. The `hyalo` job drives the form through libatspi as Orca would (`scripts/ci/nk-a11y-check.py`, 18 checks each with its control — `active` included: Orca ignores focus inside a window that is not active; and a combo box's value goes through AT-SPI `Selection`, its change through `selection-changed`). Motion is Hyalo's: a layer is a synchronized `wl_subsurface` the app hands over through `nidara-layers-v1` (`Window::create_layer`, `set_position/scale/opacity`, `set_transition`, all landing with ONE parent commit); Hyalo animates it and hit-tests it where it is SEEN, even while the app is blocked (test 5, #831, `scripts/ci/nk-layer-motion-check.py`). A text field inside a layer names its layer for the IME cursor (`set_layer_text_input`): text-input-v3 focus stays on the root, and Hyalo maps the rectangle every frame. The native Settings is `apps/settings` (package `nidara-settings`, formerly `nk-settings`; #915, split Claude/Sol there): its data layer — `session.rs` holds every `Config1` ordering rule of PHASE1.md [A3] as a pure state machine (no bus, unit-tested), `client.rs` is only the transport; the portal picks the token set, never `Config1`; the manifest parser refuses a field it does not know. What a builder may read and call is `CONTRACT.md` → "The native Settings"; `examples/data-report.rs` prints Appearance's rows against the live session, read-only.
- The codebase is intentionally **pure GTK4 + Cairo** for anything custom-painted (Dock, Bar, dots, rings, schematic) and **GTK + custom CSS** for floating overlays. **libadwaita has been fully removed** — windows are `Gtk.Window`, `Adw.AlertDialog` → `showNidaraAlert`, `Adw.Clamp` → `NidaraClamp`, and dark/light is driven by `Gtk.Settings.gtk_application_prefer_dark_theme` in the shell (no `Adw.init()`). Every OTHER process — installer, lock screen, any app — learns the accent, the mode and the opacities from the **Settings portal and only from it**; the greeter, outside any session, reads the mirror. That is the appearance contract in `references/architecture.md` — read it before a new window needs a colour. Don't reintroduce any `Adw.*`. See `references/design-system.md`.
- The state model is **one central GObject (`Status.ts`)** with mutually-exclusive overlay setters. Subscribe via `notify::prop`. See `references/state-and-ipc.md`.
- The dock H/V split is **already deduplicated**: `DockHorizontal.tsx` and `DockVertical.tsx` are 7-line wrappers; shared logic lives in `DockCore.tsx` with axis differences isolated in `DockAxis.ts`. Edit those, not the wrappers — see `references/tech-debt.md`.
- Dock springs integrate via `stepSpring` in `DockPhysics.ts`, which **substeps internally (≤1/60 s per substep)**. Never integrate a spring with a raw frame `dt`: semi-implicit Euler diverges when `damping·dt > 2`, and the frame clock can stall/fall back to ~60 Hz (e.g. a fullscreen window occludes the dock) pushing `dt` to the `MAX_DT` clamp — that exact combination exploded the auto-hide slide to 1e+68 px (2026-07-18). Stability comes from the substep, not from `MAX_DT`.
- **The shell's skin is DARK** (white ink) whatever the system mode and whatever the wallpaper, since 2026-09-30, except where a surface follows the mode (the dock, the app grid); a light skin is to come back as a Setting, not defined yet. A Cairo painter on shell chrome therefore asks `chromeIsDarkFor(itsArea)` / `glassAlphaFor(itsArea, role)` / `glassTintFor(itsArea)` from `common/ShellGlass.ts` — never the global `Theme.chromeIsDark` / `Theme.overlayOpacity` or a bare `GLASS_TINT.dark` (`references/design-system.md` → "The shell's glass, as a painter asks for it"). The ADAPTIVE glass (#673: measure the backdrop, thicken the tint) went with #762. **On Hyalo the compositor paints the glass itself**: a glass painter registers its shapes with `trackGlass` and, while `compositorPaintsGlass(itsArea)` is true, paints only content and state (it is false for glass inside glass, `nested`, and for the greeter, still on Hyprland) — see `references/hyalo.md` → "The shell's glass is declared". And there the TEXT is white and turns dark per pane only where Hyalo measured the whole backdrop under it white (the ink): `chromeIsDarkFor` already answers it, CSS follows `INK_DARK_CLASS` — `references/hyalo.md` → "The ink". Not every pane takes it (owner, 2026-10-08, after measuring the reference): the Control Center and the notifications stay white (`trackNoInk`), the dock follows the system MODE (`trackModeGlass` + `skinFromMode`), glass buttons follow the backdrop, the bar row is undecided — "WHO takes the ink" there. What the glass does to the backdrop is each pane's TONE — the reference's own filter, stage by stage as it was measured (ceiling, levels, saturation, wash, ambient), with each kind of pane's values (`trackGlassPiece`: control, panel, controlCenter, dock; the table is `TONES` in `glass-material.ts`); the BLUR is the reference's, measured: one capture, three blurs mixed per pane by its size, small to large on the reference's own ramp (`BlurMix`, `references/hyalo.md` → "The blur"); there is no adaptive tint and no shadow under the glass any more, only the CC/NC's FIXED veil (`trackVeilRegion`) — and each pane's own shadow OUTSIDE its glass, measured, by size (`set_shadow`, `references/hyalo.md` → "Each pane's shadow") — `references/hyalo.md` → "The tone".
- Sliders are **one component**: `makeSlider` (Cairo) in `ui/lib/nidara-kit/slider.ts` — horizontal or vertical, optional thumb, custom non-warp input. There is no native `Gtk.Scale`. It lives in the KIT, so it gets its accent and its surface mode from the **appearance seam** (`nidara-kit/appearance.ts`) that each bundle registers once in `app.ts` — never by importing `ThemeManager`. See `references/design-system.md`.

### Native structural widgets

The Rust structural layer is `nk-view`, which apps reach as `nk::` (`crates/nidara-kit`): start at
`toolkit/VIEW.md` ("The kit's levels" first, then §13) and the gallery (`toolkit/gallery`, its `catalogue.json` says where each
component stands and what GTK4, AppKit and SwiftUI call it: start there when porting an app). The old retained layer `nk-widgets` (#873) and its demo were deleted in #1103
8z (d6); sections of `references/architecture.md` that describe its Tree are its record, not
code. The checks' headless harness is `toolkit/harness/check-headless.sh`: a private cage →
nested Hyalo running the check named by `NK_HARNESS_CHECK` against `NK_HARNESS_BIN`, evidence in
`NK_HARNESS_LOG`. Builds, evidence and logs for this work belong in target/ or ~/Nidara/ChatGPT/,
never /tmp.

The phase0 pixel check confirms each typed key before saving its committed reference:
at 1.25, the first glyph alone can pass the two-key ink threshold. Keep the original
whole-text threshold and exact preedit-cancel comparison; synchronise the keys rather
than waiting a fixed time. IPC failures must show stdout/stderr (the CLI prints its
structured rejection on stdout). See `toolkit/phase0/README.md`.

### Appearance for a native program (nk-platform)

Any Rust program of ours learns its appearance from `toolkit/crates/nk-platform` (#1072): the
portal, the exported tokens and strings, the token readers and the glass readers; the kit's
`nk::WindowLook` is loaded from them (the shell's in its dark skin, `apps/shell/src/popup.rs`).
Never depend on `nidara-settings` for that — it is an application, and the shell compiled it in
until #1072. `toolkit/CONTRACT.md` → "The platform".

### Shell views (nk-view)

🔑 **Write `nk::`, never `Node::` (#1079, owner 2026-11-18).** Apps and the shell depend on the
`nidara-kit` package (`toolkit/crates/nidara-kit`, lib name `nk`) and build with its types:
`nk::Row`/`nk::Column` (not `Box`), `nk::Label`, `nk::Image`, `nk::Button` (`with_child` for any
content), `nk::Switch`, `nk::CheckButton`, `nk::DropDown`, `nk::Segmented`, `nk::Slider`,
`nk::Scroll`, `nk::Expander`, `nk::PageDeck` (§20), `nk::NavigationStack` (§21), `nk::Spinner` and `nk::EmptyState` (§22), `nk::ToastOverlay` (§23), `nk::Adaptive` (§24), `nk::Table` (§25), `nk::TabView` (§26) with `nk::assemblies::TabOverview` and `nk::TabButton` (§30), `.tooltip(text)` and `.pointing_tooltip(text)` (§27), `nk::PopoverButton` and `nk::Popover` (§28), `nk::ShortcutHint` and `nk::assemblies::ShortcutsDialog` (§29), `nk::assemblies::WindowChooser` (§31), `nk::Slot::painted` (§12.3), `nk::ListView`, `nk::ListRow`… (table in `VIEW.md`, "How an app
writes it"). One form: `new` + setters + `.into()` into a `Vec<Node>`; `use nk::prelude::*` for
`grow`/`width`/`height`. `Node`'s constructors are crate-private. A new component is born as an
`nk::` type in `crates/nk-view/src/widgets.rs`, never as a `Node::` function.

New shell surfaces and ports are built on `toolkit/crates/nk-view` (#1048), not by placing,
hit-testing and painting by hand. Its contract is `toolkit/VIEW.md` and its README covers the
API. Gaps, corners and motion are tokens read from `tokens/static.json` (`Space`, `Radius`, the
kit's curves and durations). Hover, press and focus are derived by key. A `Reveal` opens and
closes in place, moved panes slide, and a `swipe(action)` control is swiped off and reported by
`tick` when it is gone; the surface calls `tick` while `animating()`. A `Scroll` region builds
only the rows inside `window(key)` (placeholders for the rest), keeps what is read in place on a
rebuild, and draws the kit's one scroll bar (`nk-view`'s `scrollbar.rs`, VIEW.md §8). An `Overlay` places layers (a card's floating close) over a base without changing its size. Panes are declared whole,
with their clip and their content's opacity. A pane never declares more than Hyalo's eight lit
washes, and every other shown control is declared at rest so its hover fades in. `layout_in`
lays a view in part of its surface; `semantic_keys` + `request` answer a reader; `cascade` flings
several cards off in turn and reports once. The NC is the first consumer and the only NC:
`apps/shell/src/nc_view.rs` (#1048), separate glass cards with the calendar as one more;
`nc.rs` keeps only the month shown, the bulk-dismissal targets and the age and group names.
`nk::Slider` is the Settings slider's rules (one `ValueRange`); `nk::Field` only SHOWS a
field (the owner edits it, and a secret reaches the view as bullets, never its text);
`nk::Slot::new` is room the surface paints itself, `nk::Slot::painted` room an app paints from its own painter (`VIEW.md` §12.3). The CC's detail pages are the
second consumer: `ccdetail.rs` keeps the detail model, and its rows act on
release, like every nk-view control (`apps/shell/CC.md`). The CC's grid is the third:
`nk::Grid::new` places tiles on cells the editor computes; a control can be `on` (white, content
in the accent), a `surface` well, or `keys_only` (Tab and readers, no pointer; `pointer_only`
is the opposite, a tab's close button); `Slider::fill`
is the 1×2 tile slider. Edit mode is the fourth: `ccedit.rs` builds the panel and the size menu as two
views of one `nk::Host` (the menu lifted onto a layer in Hyalo; the bar hands its `Event::Layer` to
`Editor::menu_event`) (`nk::Overlay::layer_at` places a badge or the menu at a point, `nk::Pane::opacity` dims a free cell)
and keeps the model; the panel's scroll region places the grid, so the grid view calls
`set_slides(false)`: a moved pane must not slide away from glass it does not move.
`nk::Switch::drawn(key, on)` is the native switch (`components.json` `switch`, 44×24), drawn only:
the row around it is the control (`Role::Toggle`, `marked(on)`). It slides over `base`/`ease`
both ways, faded at `disabledOpacity` while its row is disabled (`VIEW.md` §12.6). A setting
that is on or off ends its row with one; a choice among several keeps its mark slot.
`nk::CheckButton::new` / `nk::CheckButton::radio` are the CheckButton (`components.json` `check`,
`VIEW.md` §13.5): the mark is the control, its label is not; off glass, so nk-view paints every
state; the radios next to each other are one group, one Tab stop, the arrows moving the choice.
`nk::ListRow` is the kit's general row in a list or a group of rows, for any app (`VIEW.md`
§13.6; it was `SettingRow` until #1156, named after its first user): at least
`ROW_HEIGHT.single` (`row_floor`), NOT activatable unless the app gives it an `action` — then the
whole row is the control and what it ends with must be drawn only (a chevron, `nk::Switch::drawn`).
The kit draws the separator between two `nk::ListRow`s next to each other (a group's rows, an
`nk::ListBox`) and hides it next to a lit row: never draw one by hand, and use `nk::ListRow`
(not a hand-built `nk::Row` of labels) for anything shaped like a row, or it gets none.
A tile on the tile grid is `nk::assemblies::Tile` (#1156 step 4; the CC's, any surface's): a glass pane,
the whole of it one control, sized `nk::assemblies::TileSize` (1×1, 2×1, 2×2, 1×2, 4×1), its content an
icon, a badge with its titles, a picture with up to three actions (a player, a download), or the
surface's own; `nk::assemblies::SliderTile` is a 4×1 or 1×2 slider tile. Every measure is in
`toolkit/tokens/tile.json` (`Tokens::tile`); pictures and values are slots its surface paints
(`{id}/cover`, `{id}/value`). Never compose a tile by hand from buttons, rows and struts.
A notification on its own glass is `nk::assemblies::NotificationCard` (#1156; the NC's, any surface's that
lists notices): the app's icon, the title with its age (a chevron in its place on hover when it
opens), the body, a thumbnail or a picture across the open card, `nk::assemblies::NotificationAction`s, and
its close on hover; the whole card one control, a swipe its close. Measures in
`toolkit/tokens/notification.json` (`Tokens::notification`); icons and pictures are slots its
surface paints (`{id}/app`, `{id}/thumb`, `{id}/hero`).
An icon with its name under it on a square cell is `nk::assemblies::IconItem` on `nk::Grid` (#1168; Apps',
any icon view's): one control, a themed icon or a slot its surface paints (`{key}/icon`), a dot
`{key}/new` when new. `nk::assemblies::panel_layout` places a panel of them under a floating search: at most
`grid.columns` × `grid.rows`, fewer on a smaller output, the same panel on any larger one; the
grid sits inside the search's rounded ends. Measures in `toolkit/tokens/icon-grid.json`
(`Tokens::icon_grid`). Apps lifts the search pane onto a layer of its own (`Host::lift_pane`, as a window's sidebar)
with a graded blur layer under it, so rows scroll under the glass and leave through the panel's
top blurred; `nk::Scroll::floating_top` starts the scroll bar and keyboard reveals below it.
A slider row is a list row ending in `nk::SliderEnd`
(§13.7): measures from `range.slider`, its value in room for its widest text (`nk::Label::room`).
A window's sidebar is ONE kit component, `nk::SidebarList` (§13.8), holding `nk::SidebarEntry`
rows: the selected one in the ACCENT (D1, a control's `accent` flag), never the neutral grey
wash. The list owns the scrolling, padding, spacing and section headings. Never wrap the entries
in your own `Column`/`Scroll`: before #1148 the gallery, Settings and the chooser each did, and
showed three different sidebars, one unscrollable. A search field over the entries is the
list's too: `.search(SearchEntry)` puts it in line with them and outside their scroll (Settings).
`nk::assemblies::PlacesSidebar` is built on it.
**Kit criticals** (`nk_view::diagnostics`): a setting a part does not take (`Node::value` on a
control whose part drops it) prints `nk-CRITICAL: …` once. It panics under the kit's own
`cargo test` and with `NK_DEBUG=fatal-criticals`, like GTK's `G_DEBUG=fatal-criticals`. When a
control "does nothing when clicked", run the app with that variable before writing a test.
`nk::ListBox` is the short single-selection list inside a `Group`: Up/Down move focus,
Enter/Space choose a row and report its index, and the caller supplies the selected index.
For single selection that survives filtering or sorting, `ListBox::with_keys` and
`ListView::with_keys` accept the app's active key and report `Value::Text` with the chosen
key. Keep the active key in the model while it is hidden. For a `ListBox`, a
nonfatal duplicate-key critical retains the options with index actions and no mark.
In a virtual list pass the ordered keys of the current projection, matching its
`RowInfo`. The Kit still builds only the viewport range (`VIEW.md` §18, Plain notes
and Hipstapaper in the Gallery).
Reader activation of a list option sends the component its published value. A keyed
`ListView` resolves that key in the current projection before choosing the row.
Settings' Power profiles use this control and the exported selected-row tint. Its options
may carry a subtitle (city over region). A search with suggestions is a `SearchEntry` that
names its list (`.suggestions(key)`) and a `ListBox` under it in the flow, never the dropdown
popup, which takes the keyboard: Down goes from the field to the first row, Up from that row back.
`nk::TimeField` (#1103 8c) is a time of day as one field and one Tab stop (owner, 23-11: one
field, not two steppers): Left/Right pick hours or minutes, Up/Down step round the clock,
digits type a part (a digit no second can follow, "7" for an hour, completes it). Every change
reports "HH:MM" (24 h); readers get that text with the chosen part as its selection, and
SetText sets it. Its frame is the entry's (`editable::chrome`).
`nk::files` (#1148) is the file model shared by the chooser and file manager. File browsing
is read-only. Thumbnail generation is confined to the freedesktop cache.
Poll `Listing` for sorted batches and keep selection by path when the snapshot changes.
`nk::assemblies::PlacesSidebar`, `nk::assemblies::PathBar`, and virtualized `nk::assemblies::FileList` report snapshot indices;
in multiple mode click replaces the selection, Ctrl+click and Space toggle, Shift+click
extends from the anchor, and Ctrl+A selects all. Keep the cursor and anchor by path.
File type icons use the application theme; places use the `nd-` interface spec.
The date column currently uses a local calendar date in ISO order.
`nidara-file-chooser` hosts the FileChooser portal (OpenFile, SaveFile, SaveFiles) in a separate process. Hyalo exports and
imports xdg-foreign-v2 windows. `run_foreign_dialog` logs and opens independently when a parent
cannot be imported. A successfully linked window closes when the export is revoked. The pinned Smithay revision clears
parentage without sending the revocation event, so Hyalo closes its chooser on parent loss.
FileList's icon grid shares list selection. The chooser uses a height-filling Window page
and reads its labels from the exported locale. Ctrl+H uses the same action as the hidden-files switch.
The worker reads fresh thumbnails or writes ordinary freedesktop PNGs atomically with the
canonical URI and mtime. GTK's chooser handles only X11 parents (ours cannot be parented to them).
SaveFile shows a Name field (focused; a file picked in the list lends its name; a folder's name
typed enters it) and asks with an `Alert` whose Replace is destructive before writing over a file;
SaveFiles chooses a folder and numbers a name that is taken (`a (2).txt`), never asking. New
Folder (saving or choosing folders) makes the folder and enters it.
If a new listing worker cannot start, the chooser reports the failure and keeps
its current directory, selection, history and view options. Both save methods
leave the dialog open when a destination lookup fails. A dangling symlink
occupies a name for SaveFiles and requires confirmation for SaveFile.
`nk::FontButton` previews the current face with its explicit pt/px unit. `nk::assemblies::FontDialog`
uses the parent text backend's own catalogue and loads faces only for the selected family.
Monospace filtering checks one default face per family. Choose returns the draft; the size field
accepts a decimal point or comma. Points become logical pixels at 96 DPI before output scaling.
`nk::DropDown` (§13.9) is only the TRIGGER:
`Window` opens its list as a popup and reports the dropdown's action only on a choice (read
the index with `Window::value`). Outside an `Window` nothing opens it — a surface hosting a
`ViewState` itself must open the list as `Window::open_menu` does. It is a combo box with its
options for readers even closed.
`nk::Segmented` (§13.10) is a row of RADIOS:
segment `n` reports `"{action}:{n}"` and the arrows move the choice. Plain radios next to each
other are one group to the keys; a segmented choice is always a group of its own (its named group
uses the row key), so rows of them may follow one another.
`nk::Swatches` (§13.11) uses the same group rule:
coloured radios, named by the palette and described by the group, one Tab stop, arrow choices
reporting `"{action}:{n}"`. It paints off glass; the selected band and outer keyboard focus ring
are separate. Read every measure, tone and disabled opacity from `choices.swatch`; the gallery
reads its named palette from `Exports::colors` (the built-in palette, `toolkit/tokens/palette.json`) in `accentOrder` (required, complete and
unique), never the object-map order or a second list of accent colours.
**Components (#1103 steps 1–4, `VIEW.md` §§14–17):** button, range, dropdown/menu row,
display field, surface/glass and marks live in `nk-view/src/components/`; Part::component is
the only concrete dispatch. State/layout/motion never name components; the Window list host
knows no dropdown. Control keeps only common attributes. Node constructors/modifiers configure
component data; choice and slider-end rows expand as compositions, with no SwatchGap helper or
segment index/count geometry. Segments retain only joins and their activation index value.
Pass tokens.with_types(&types) to layout/tick/paint and rebuild on look changes, including open
lists. Bodies expand once per rebuild and ticks/anchor relayout reuse them. FrameSpec gives
inset/minimum/placement; round minimums to device pixels BEFORE accumulating sibling positions.
Drawing inherits resolved Interaction without its own input/semantic node; compositions declare
when their bodies contain controls. Marks own selection and check/radio request no extra wash.
Read/Input lend context + typed keyed state and effects, never mutable ViewState. Reconcile runs
once per rebuild; disabled keys survive, capture cancels when disabled/gone/retyped. Outcomes
compose value/redraw/activation/capture/host effects. Activated carries an optional Value;
compatibility accessors delegate and the gallery reads values. Semantic request bindings use
the actual published IDs/roles plus component identity, never a role guessed from Control
after the component changed it (e.g. Password). Window implements Host for
component-built ListSpec requests, with owner/data revalidation and generic popup/reader rules.
PaintPhase::Over is over the current normal/lifted pass; 0..1 targets honour reduced motion.
A component that paints a picture names it (`Component::picture`) and gets the surface's
raster as `Paint::picture`, never a raster of its own. `nk::ImageCropper` (#1103 8i) is
the first: the app owns its `nk::Crop` (a square in the picture's own pixels), both the
picture (`Value::Crop`) and its zoom slider (`Value::Number`) report on one action, and
`ImageCropper::apply` turns either into the square. `nk::Picture` and `nk::PictureGrid`
(#1146, `VIEW.md` §13.12) are the others: a picture at its caller's size, the one drawing a
reader hears (`Component::image`), and pictures to choose one of, whose tiles are
`Membership::Grid` (arrows move the focus across rows and down columns and never choose;
choosing reports `Value::Index` as `nk::ListBox` does). Decode at `tokens.picture.grid.decode`.
A framed `nk::Entry` asks for five field
heights of width (`FIELD_LEAST`, as `PasswordEntry` does), so at a row's end it never folds
to its padding: give a field no width of its own. A spacer takes a stack's spare room
before any grower does: a composition that wants a grower gives its gaps fixed widths.
Disclosure is the first new component on that interface: data comes in its constructor,
never a new Configure property. Disclosure.node builds its header plus a common Reveal;
the app applies the Bool activation and rebuilds before commit. Pending header values and
reader expansion last until reconciliation. Its row/icon
measures and path come from rows/common/static exports, with the same neutral hover and
focus. A fixed empty row reserves an icon slot; Spacer consumes spare space in a stack.
Changing to reduced motion midflight must clear existing eases too, not just stop new ones.
EditableField owns Editor by key/type. Echoing the current text acknowledges its pending report
without resetting the editor. External replacements retire that report too: an old reported
value must not shadow a later model replacement. Replacements end composition. Prepare receives look/backend; TextBackend.fork
keeps the same font source/system-font policy. Check component_errors when hosting ViewState.
Model/placeholder, reader text, paste and IME commit share single-line normalization: remove
one final logical break, map interior breaks/tabs to spaces, remove other controls. Never
turn these external characters into a fatal preparation error. Preedit keeps its original
offset validation; secrets keep their separate owner policy. See VIEW.md §17.
Keyboard focus (#1103 step 5b) is painted once by ViewState after component content,
from components.focus (solid accent, width 2, gap 2). Components lend FocusOutline
geometry, including joined corners, mark bounds, search chrome or the selected list row;
never paint a component-local focus ring or read a component-private focus token. Menu
rows keep their selection. Fields keep their normal border on focus. Keep semantic/input
bounds unchanged and clip rings at ancestor/list viewports. Keyboard/reader scroll reveal
includes the original control box plus its external outline; do not reveal only the box
and cut the ring at the viewport edge. Geometry must remain available for offscreen
marks before reveal; clipping is applied by paint. The renderer bounds the inward stroke:
CPU rasterization can otherwise emit tails outside its rectangle. Frameless DisplayField
lends the existing entry metrics around its text; input bounds do not grow. See VIEW.md §13.4.
LongList (#1103 step 5, VIEW.md §18) builds only a uniform-height scroll range from a
transient ListSource; its selected offscreen metadata stays fresh without building content.
Apply Index actions and supply a Page builder to Window::commit. The host owns the
bounded retry loop and retained acknowledgements; apps never route a magic rebuild action.
Non-convergence paints the last built view and warns once without closing the window.
Retained key/type/instance/revision guards layout replies; disabled components
still arrange, hidden/satisfied ranges retire requests. Input eligibility is stricter than
retained identity. Pointer-motion/leave and reveal-rectangle effects are generic; never add
list names to state/layout/motion. Presentational structure omits only its own reader node.
Gallery acceptance including the long list runs in the scheduled Hyalo nightly and
explicit workflow_dispatch (NK_GALLERY_NIGHTLY); no extra PR matrix. Artifacts include actual
elapsed_seconds in toolkit-gallery/duration.json; local cage timing is not runner timing.
Use the opt-in long-list-cost CPU probe for 5,000 rows at 1/1.25 before proposing GPU,
partial damage or retained layout. Do not infer physical frame rate from CPU timings.
Read.part and Inset frame placement use actual body geometry, not repeated position arithmetic.
Raw key/IME/arrange/blur questions stay generic; blur must not cancel another control's pending
input. Changes carry Text, Enter has an optional distinct action, and no-op requests do not activate.
Finish component turns through `Host::dispatch` (#1296, VIEW.md §17). Window and dialog
share this path with LayerSurface. Pass the layer its keys and PasteReply events and route
all `Routed::actions()`. Sending keys straight to ViewState can consume a shortcut and leave
its requests queued. `Host::dispatch_locked` refuses clipboard access. Repeat it after
each requested layout until the host reports no rebuild. The host stops after eight
passes so a stalled request cannot keep rebuilding on cursor blinks.
Cut mutates the field only after `Surface::try_copy` admits its selection offer.
The host binds a paste to its view, key/type/process-unique instance/revision and Surface
request ID. A newer intent invalidates an older reply. Never reuse a wire ID after replacing a host.
Both Wayland paste paths discard invalid UTF-8, text over 16 MiB and stalled reads after five
seconds. An identified request that ends without text releases its host target.
Search composes the same editor, glyph and clear control with one chrome, returning focus;
Escape finishes composition, then clears, then leaves. Use freshly exported search.clearIcon.
Display/secret fields keep their owner's editing, never this editor or its IME context.
See VIEW.md §17 before extending the field. Multiline and numeric editing remain later work.
Settings' `nidara-settings-view` (#1103 7a; THE installed Settings since 8z) is the
Window entry; the old `nk-settings` window is gone (8z (c)). Its recursive admission rule reads
its OWN page list (`apps/settings/pages.json`, built in; owner 18-11: the exported
TS `manifest.json` is frozen and no longer read) + Config1 control metadata; edit pages
there, naming the native keys; never list pages by name or fabricate keys
missing from the native service. Step 7b adds the fourteen native Notifications,
Accessibility and Input keys: reuse their existing GSettings homes and Hyalo settings
IPC, never write a second configuration file. Verify the merged values after an Input
write, including both pointer and touchpad fields for unified controls. The Config1
reduce-motion follower must also reach Hyalo at startup, on change and after reload/
reconnect: false while reducing, null to release the override when restoring; never
force true over the user's lower layers. Reuse effect lanes/reset and Hyalo's
idempotent settings merge. The Xcursor follower recognizes the exact legacy shell
and marked daemon forms of `default/index.theme` (#1248). Explicit theme changes
update the file. The theme `default` leaves it in place. The existing
compositor monitor reads idle/input together and guards stale reads with one serial.
Step 8 (the rest of Settings, plan in #1103) gives a page with code of its own a module of
`settings-view`, admitted by its `builder` in `view_settings::own` (About first, 8a), never
a builder on the old `Tree`. Machine facts have one reader, `apps/settings/src/system_info.rs`
(the Rust twin of `SystemInfo.ts`: a surface asks, never reads; unknown is ""), and slow
facts come from a worker the window polls. The shell opens the independent `nidara-about`
binary from the same crate. About uses a one-page Window. Its specification
values use `Label::wrap` to fit complete text, including long words. It measures again
when the graphics result or appearance changes and fits the new height to the
compositor's suggested bounds, leaving overflow in the page's scroll region. More
information opens the native Settings About page. Settings, About and parentless
system dialogs hand their launch token to `Application::take_startup_activation`.
nk-wayland tries it once after flushing the first painted root commit. A rejected
token or missing activation protocol is logged while the window stays open.
Settings reports unsupported or rejected activation in its later instance replies.
A count in words is `Exports::count(key, n)`:
`{key}.one|few|many|other` by the locale's CLDR category (`nk_platform::exports::plural`),
falling back to `.other` and then English; add only the categories a language has.
A page module writes only the Config1 keys it names (Region: `region::KEYS`, checked in
`Model::editable`); its own actions are `region:…`, and an ordinary key on it is drawn by
`Model::items` like any other row. Invalid metadata that prevents an ordinary row from
being built leaves a disabled row with the unavailable label and logs the key and error.
Settings drops actions rejected while decoding that metadata. When a running Settings
window cannot build the current page or search results, it logs the failure and shows
the unavailable label with the sidebar and history navigation still usable. The same
fallback applies when a modal rebuilds its parent. Instance navigation can reply that
a known page is unavailable. Region (8b) picks the zone by city: a `SearchEntry` with
its suggestions `ListBox` (cities under their area, tzdata aliases left out), and choosing one
applies it. Language is a per-user Config1 dropdown (#1193). Settings waits for a
missing input engine to install before applying the language.
The timezone row shows Config1 rejections alongside the restored value. Area
names fall back to tzdata. Missing translations for Config1 diagnostics and the
language worker's status are logged once and use English text so Settings can
show the failure.
Appearance (8c) is a page module too (`appearance.rs`): its schema-control keys are ordinary
rows; the accent is `nk::Swatches` in Config1's value order with the exported colours. Each swatch
emits its action with `:index` and an index value, which Settings resolves against the current
Config1 catalogue before applying `appearance.accent`. The night schedule two `nk::TimeField`s, each font an `nk::FontButton` whose press asks the window
(`Model::take_font_request`) to run `nk::assemblies::FontDialog` modally, the answer written in points as
a Pango description (`font_value`). The wallpaper is not there: it has its own page.
Wallpaper (#1146) is `wallpaper_page.rs`, after Appearance. It holds Config1's nine `wallpaper.*`
keys, and no other page writes them.
- **The picture group:** an `nk::Picture` preview and an `nk::PictureGrid` of the catalogue,
  then the picture shown if it is none of them. Below are Browse… (the file chooser), the fit
  and the colour (`nk::Swatches` of Config1's named options; it is hidden with `fill`).
- **The screen list** shows only with one per screen. That switch has its own group, drawn
  when there is more than one output or the switch is on. With it on, every choice goes into
  the chosen screen's entry of `wallpaper.monitors`, keyed by Display1's `identity`; with it
  off, choices go to the common keys.
- **The automatic change:** a folder through the chooser with `file_chooser::Open { directory:
  true }` (the portal's `directory` option), and the interval as presets, plus the value set
  if it is not one of them.
- **Pictures** decode on `image_load`'s workers, one `Load` per picture and size, with a
  budget. A file that fails is not asked for again. Colour-only is a 1×1 raster of the colour.
- **Nothing chosen:** `wallpaper.current` reads the shipped wallpaper (sessiond, `shown`), so
  a new account sees it marked.
Gaming (8d) is an ordinary page with one row, `gaming.silenceNotifications` (owner, 29-11:
only what works). The Rust shell already holds banners back during a game; the game art and
the power profile have no one to act on them, so the page does not offer them.
Top bar (8e) is `bar.rs`. It holds only what belongs to the bar itself, right to left: the
clock, whose Configure opens the **Clock subpage** `bar/clock`; the Control Center, fixed; the
window title; the system menu's icon, changed through the portal's file chooser
(`take_icon_request`). Below them are the apps' tray icons, each with a switch.
- Where each control appears is the Controls page's (#1144), not this page's. There is no
  search row while the shell has no global search (#1109).
- A subpage is a history entry that is not a manifest page (`parent_of`): the sidebar keeps
  its parent selected, and only the subpage writes its keys (`CLOCK_KEYS`).
- The preview is the bar's own text: `nk_platform::clock`, shared with `barmodel.rs`.
- `bar.trayHidden` is Config1's first **list** key (`Value::List`).
- The mark is a glyph Settings brings itself (`Glyphs::add`, drawn in the ink). A custom icon
  and a tray icon given as a file are pictures (`bar::Pictures`, through `nk_icons::read_app_icon`).
- The Rust bar follows these homes in #1177.
Displays (8f) is a page module under `display/view.rs`. The same model draws the
Super+P projection selector (`selector_rows`), an `nk::Window` without a
sidebar (VIEW.md §13.2): a projection chosen there is previewed at once, with
the same alert as Apply.
The selector can rebuild after a Display1 failure or a preview state change
even with incomplete translations. Its controls and statuses fall back to
English and report each missing label once. The Displays page shares the
fallback for failure and pending-preview notices.
The kit's `nk::Arrangement` reports displacements in the diagram's logical
coordinates. The Settings page owns the draft and applies snapping on release.
Keep the Display1 client dedicated to the visit so leaving the page releases
its preview lease. The shell displays a parentless Alert using Display1's
monotonic deadline and returns the choice to the original Settings connection.
Display1 owns automatic rollback. See `apps/settings/src/display/README.md`.
Sound (8g) uses `nk_platform::audio` for the ordered Audio1 graph shared
with the bar and Control Center. Subscribe before reading root properties and
managed objects. Apply sparse changes in bus order and discard the graph on
an owner change. Sound's dedicated connection lasts for the page visit. Its
controls carry the owner, graph generation and object path, and volume writes
respect the service's limit even when an external volume reads above it.
Sound opts in to live slider reports. Its writer keeps the newest pending
drag value per owner, path and control, and preserves release writes.
Balance is offered only on capable outputs. Profiles belong to devices, ports
to endpoints, and app routing uses the playback stream's requested target.
Keep dropdown choices bound to their ordered object paths so a graph update
cannot retarget a stale selection.
Network (8g) uses `nk_platform::network` for Network1 snapshots, AP
selection and saved profile matching shared by Settings and the shell.
Subscribe before hydrating and apply only newer revisions from the current
owner and epoch. Settings uses `GetIp` and `ApplyIp` with an explicit draft
and pins each action to the current service owner and request ID. The shell
owns the Network1 secret renderer. The explicit Wi-Fi profile editor sends
`ConnectProfile` when the user submits a hidden or WPA-Enterprise profile.
Use the kit's `PasswordEntry` and a portal-selected CA for PEAP and TTLS.
Its secret is never part of the view declaration, reader text or IME context.
Bluetooth (8g) reads Bluetooth1 through `nk_platform::bluetooth`, which shares
`nk_platform::document` (one ordered schemaVersion-1 document per service) with
Network. The shell renders pairing and file consent for the whole session;
Settings never calls `RegisterUi`. Pair and Connect carry an activation token
for the shell's prompt. While the page is shown it holds a discovery and a
visibility lease on its own connection, so leaving the page (which drops that
connection) ends both: never release them by hand from somewhere else. The
service keeps a held lease across the radio going off and on.
Apps (8h) reads Applications1 through `nk_platform::applications`, the reader
the dock uses. Each process keeps its own model and icon cache: the shell's is
`icon_memory`, Settings' lives as long as its Apps pages. A subpage's parent is
the manifest's `parent`; only pages the manifest does not declare (Clock, the
Startup apps picker) are in `undeclared_parent`, and no subpage is in the
sidebar. Startup apps is Applications1's XDG autostart preference, which the
session's XDG autostart runs at the next login. D-Bus-activated, terminal,
Flatpak and Snap apps cannot be added yet. Only the installed native Settings
is granted SetAutostart. Default apps is Applications1's `DefaultApps` and
`SetDefaultApp`; the categories and their types live in the daemon's
`applications/defaults.rs`, never in a page. GIO lists a type's apps from
`mimeinfo.cache`, not from the desktop files: a fixture must write that index.
App icons lists every app a person opens; an app's page (`apps/icons/<desktop-id>`,
`app_page`/`app_of`) is in `undeclared_parent`. Its own icon is the snapshot's
`IconOverrides`, from the off-actor icon audit (never a stat on the actor); a shared
legacy override is not the app's own. The image picker resolves the desktop ID
again in the current snapshot when the service owner agrees, even if the
frame's epoch changed. Catalogue writes still use the current owner and epoch.
Settings sends the image as a `file://` URI
(`file_chooser::file_uri`); `IconFor` says what the chooser is open for (an icon, a photo,
the wallpaper or its folder). Art is
keyed by size and asked again on an `IconRevision` change, the old kept meanwhile.
Sandboxed / Not sandboxed is `nk::Badge`: drawn, no focus, its text a label.
A Flatpak's page shows its permissions (`permissions.rs`), read and written where Flatseal
and GNOME Settings do, not through Applications1: the portal's PermissionStore (Ask = no
entry, so Ask deletes it) and `flatpak override --user` over metadata + override
keyfiles. The ID is the record's `OriginId`, checked as a Flatpak ID before any path or
argument. Its worker lives while the page is shown and follows the store's Changed and
inotify on the user overrides dir. `scripts/dev/permissions-probe.sh` runs it against the
real store and flatpak on a private bus; it is not in CI.
Users (8i) is `users.rs` over AccountsService on the system bus (`users/accounts.rs`, a
worker the page polls): the caller's own name and photo need no password, everything else
is polkit's `auth_admin`, so those calls carry `AllowInteractiveAuth` and have no time
limit, and `Denied` comes back as a row error. Another account is its own page
(`users/<uid>`, in `undeclared_parent`). The photo goes through the portal's file chooser,
then `nk::ImageCropper` in a dialog; the square is written to `~/.face` (256 px) and handed
to `SetIconFile`. Creating an account sends a crypt(3) hash from libcrypt, never the
password. Your OWN password is changed by `passwd`, as GNOME does, because AccountsService
would ask a standard account for an administrator's (`users/passwd.rs`): PAM reads ONE
line per prompt, so each answer is written only once its prompt has shown (an answer
written ahead is swallowed; the test's fake `passwd` reads that way). A dialog that sends
changes borrows the page's worker (`dialogs::Lent`) and hands back what it did not use.
Never test any of it against a real account: run the tests, not `passwd`.
AI (8k) is `ai.rs`. The six agent gates are ordinary Key rows: Config1 serves them
`writable: false` + `settingsOnly: true`, which `Key::writable()` counts as writable for
THIS window only (state-and-ipc.md, "The same registry on the bus"). Three facts sit at the
row's end: the MCP manifest path, how many settings agents may change (no row before the
first snapshot: "0" would be a claim), and "state is always readable". The Assistant's
groups (model and key, glow, file access) are neither drawn nor written (`ai::drawn`, also
in `editable`) until the Assistant is ported. A refusal (`Config1.Error.AccessDenied`)
shows `settings.native.denied`, never the daemon's text — so a dev build, which is not the
installed Settings, is refused the gates on screen. The Rust shell has no "agent may act"
bar indicator yet, only the Super+Shift+Esc kill switch; the strings no longer promise one.
`power.profile` is PPD's ActiveProfile on the system bus, announced by PPD's own
signals; Config1 tests set `DBUS_SYSTEM_BUS_ADDRESS` to their private bus.
`region.timezone` is timedated's, set asynchronously behind polkit: `Apply` answers the old zone and the new one is
announced when set. `region.language` and `region.regionalFormat` share the user's environment.d file.
The shell follows language changes live; apps inherit it at the next login.
Step 7c adds the six Desktop workspace-mode keys in Hyalo's `[workspaces]` layer; a
write also clears runtime modes so Settings wins, as TS did.
Read session/daemon/src/config/README.md for homes, followers, keyboard catalogue and
physical-session limits. A dropdown reserves its widest option only within its available
row width: keep its single-line shrink/ellipsis and complete semantic options when
changing its body. apps/settings/README.md distinguishes 7a fixture evidence
from 7b native-service checks. Reuse Session/Client,
the shared Editor and row_values conversions. Failed+Changed in one reply batch
keeps the failure after restoring the canonical value. Cancel unsent slider intent
on unmount/service loss, and base release commits on that control's capture, not
any pointer press. `Window::cancel_menu` is the generic external-context barrier:
commit it before handling input against replaced options. Idle Page rebuilds need
a model/appearance change; ordinary host commits still service internal requests.
The display field still leaves editing to its owner, including the CC's secret rules. Layer
hosts, editable fields, clipboard/IME remain later work. A conversion requires main↔main first,
named unstable captures, exact stable pixels and isolated mutation controls; never change the
CI harness to make a conversion pass.
A new token file goes into `scripts/export-tokens.mjs` AND `scripts/ci/settings-tokens-check.py`;
until the owner reinstalls, `/usr/share/nidara/settings-data` lacks it, so run tests and the
headless gallery against a fresh export (`SASS=sass node --experimental-strip-types
scripts/export-tokens.mjs <dir>` over a copy of the installed data, then `NK_SETTINGS_DATA=<dir>`).
Both exporters take one folder or none (`build/settings-data`) and refuse an option; `--help`
prints the usage. An option used to be taken for the folder: a stray `--help/` export was committed.

**nk-view is the kit's one way to build, for apps too (#1079, `VIEW.md` §13).**
For a single-page window, use `nk::run_window` (#1265) with
`WindowOptions` and a `WindowModel`. The Kit supplies the window loop,
standard glyphs and fonts, appearance refresh and recovery, sizing and focus
handoff. The Gallery shows a resizable page. About uses `fit_content` to size the
same window from its content and `ActivationRequest` to launch Settings from an action.
For unsaved edits, keep the `nk::CloseRequest` in `WindowModel::close_requested`
until the decision is ready. Accept it to close or cancel it to continue editing.
An answer from another thread waits for the next event or idle poll. A client
using `run_woken` can call `Waker::wake` after sending the answer.
The default accepts both a compositor close and an unhandled Escape. In a
lower-level application, keep the request across a confirmation dialog so
repeated parent requests coalesce. A first request during an unrelated dialog
returns to the owner after that dialog. A final close or lost connection still
ends the modal loop. See `toolkit/VIEW.md` §13.2 and `toolkit/DIALOGS.md`.
An application window belongs to the kit's `nk_view::Window` (§13.2). At the lower level, the app keeps
its model, gives the window a `WindowContent` (sidebar, content, title, back/forward) on each change,
acts on the activations `event`/`idle` give back, and calls `commit` with its Page builder
at the end of the turn; Window owns retained rebuild scheduling and convergence.
The window owns the rest — the frame (`FrameStyle`: the sidebar on a layer of its own over the
page with Settings' panel glass, the content scrolling under a header band whose graded blur
and glass buttons are layers, Hyalo's window controls on the user's side), the slide and the
narrow mode, the band moving the window, Escape, the reader (`nk_a11y::bridge::Bridge`), the
paint. Never wire layers, a frame or a sidebar by hand in an app: that is what made the
gallery's sidebar opaque while Settings' was glass (2026-11-13).
With the sidebar lifted and the header on its own layer, Window can crop the
transparent columns left of the content viewport from the root raster (#1244).
It keeps the scene's coordinates and emits a complete Wayland buffer. Check
fractional-scale pixels against the full raster when changing that paint path.
Window commits input and reader updates promptly and prepares its layers
after the input batch, when nk-wayland can submit another frame (#1262).
The layer-only path also waits for a root frame callback.
Every layer Window or the host paints keeps its last frame too: it is painted through
`Surface::repaint_layer` with an `nk_render::RetainedFrame` (`repaint_at`), so a sidebar,
band or blur whose pixels did not change is not rastered, copied or attached again (it may
still commit, for its position, material or viewport), and one that did damages only the
changed rectangle. Never go back to `paint_layer` with a fresh `Canvas` for a layer that
repaints each frame (#1262: it cost as much as the whole window while scrolling).
The root works the same way: `Application::paint` returns `nk_wayland::Painted`. A window
on `nk::Window` gives `Painted::kept` (the RetainedFrame's shared pixels and the rectangle
that changed), so nk-wayland neither compares frames nor copies the whole buffer: each
buffer remembers what of it is stale and only that is copied. A painter of its own returns
`Vec<u8>` with `.into()` and is compared as before. Never copy the kept pixels to hand them
over: the `Arc` is released at once so the next frame writes in place (#1262).
A component that fails preparation logs once and leaves an empty layout slot. Its controls
and reader nodes stay absent until a later build succeeds. Window retries AT-SPI
publication after two seconds when the bus or registry is lost, including while idle.
A rejected snapshot leaves the last valid tree available to the reader.
A local chrome layer failure retires the three layers together and moves painting and
pointer input to the root. A local popup failure dismisses the menu and restores eligible
owner focus. A malformed scale update leaves the popup at its last usable scale.
An unusable configure dismisses its own popup in either transport. A text rasterization
error reports the affected node while the view draws the
rest. A local failure in an Window dialog cancels the draft and restores the parent's
reader publication and eligible launcher focus. Parent-loop and connection failures
propagate. Settings prepares each dialog before lending account state or changing
the parent's pictures. Invalid dialog options, a failed file chooser start, and an
invalid returned font choice log the failed action while the parent remains usable.
After the first valid frame of an ordinary Window, the bar, the dock or Apps,
nk-wayland keeps the committed pixels through a local repaint failure and retries
the latest state after 250 ms.
A malformed keymap or server control layout leaves the last valid map or layout in use.
Settings, About, the display selector and the file chooser use
`nk::WindowAppearance` to keep the applied look through a failed portal update.
Their app-modal dialogs poll the same reader and update with their parent. A signal
starts one background read with a two-second deadline. A failed read or token
selection retries after one second, even without another signal. The first look
requires valid portal data and tokens.
Wi-Fi, Bluetooth and polkit prompts and system alerts use
`WindowAppearance::start_dark`.
The fixed skin applies at launch and on refresh, while other appearance
settings follow the portal. A failed refresh leaves an open prompt usable.
System alert countdowns continue through appearance failures.
Bar and dock menus use the same reader through `nk::AppearanceRefresh` with
their shell-specific font and tokens. They keep the current look while a
refresh runs and apply the replacement between popups.
See the native window exit paths in `toolkit/WINDOW-ERRORS.md`.
The shared view layout retains measured subtrees while their expanded content, width and
layout inputs hold. It places the current tree against the current scroll offsets and clips
(`VIEW.md` §3).
The text cache retains the final centred or end-aligned fit for its original width
and reuses the measured width of unchanged reservation samples.
The Wayland root reports changes relative to the last submitted buffer in device pixels.
It fills each released buffer completely, since the pool can return an older frame.
Window retains its root paint commands and pixels. When the raster geometry and
paint scopes match, replay bounds include both the old and new draws that changed
(`toolkit/CONTRACT.md`, nk-render). A changed clip, transform or opacity scope takes
the full paint path.
**Glass only for what lies over content** (sidebar, menu, popover, tooltip, button); a page's
section is `nk::Group`, not a pane. A button IN a page's content is `nk::Button` (no glass:
Settings' row button from `button.json`, painted by nk-view); only one OVER content (the band, a
toolbar over a page) is a control in a pane. A ROW of a group has no glass either, and nk-view
paints its hover, press and marked wash itself (Hyalo draws washes
only on glass; never extend the protocol for this — `VIEW.md` §4 "Off glass"). A disabled control
with an action draws its content in `--nidara-text-disabled`; a marked row holding a switch is
not lit. **How every component behaves is `VIEW.md` §13.4** (owner, 2026-11-12): three layers —
mechanism (fixed), property (the app's, with a default), look (tokens) — never mixed; the control
responds, not its row; the owner's product defaults are the table there. Read it before building
or changing a component. Glyph names in a view are
`nd-…` WITHOUT `-symbolic` (nk-icons appends it; with it nothing is drawn and the log says "no
drawing for icon"). **The gallery (`nk-gallery`, installed as `nidara-kit-gallery` with its own
entry in Apps) is where a component is proven**: a page per component with its states side by side
(`Control::shown`, gallery only), and `toolkit/gallery/catalogue.json` says where each catalogue
entry stands, naming its `nk::` types (`"nk": [...]`), which the page shows under its title. A
component is done when it is in nk-view with a page there. **Enforced** (#1156): the gallery's
`every_public_component_of_the_kit_is_on_a_page` test fails when a public component of nk-view
(`pub use widgets::{…}`, `file_views::{…}`, the window and font types) is on no page, or when the
catalogue names a type the kit lacks. A new component and its page land in the same PR.
**A kit name says what the piece is, never who used it first**: `nk::ListRow` was
`nk::SettingRow` until #1156, though any app uses it for any list. Check it with
`toolkit/gallery/check-headless.sh` (on the shared private harness: pages opened by a reader,
screenshots at 1 and 1.25, the live samples driven, an inert control that must be caught); look at
the screenshots, not only the PASS lines.

### Applications1 catalogue and native dock pins

`nidara-sessiond --applications` opts into A1's catalogue, search, full-colour app
icons/overrides and typed app/folder pin layout. Its first catalogue read is not part of
sessiond's readiness, and a service other than notifications and Config1 that fails to
register is logged, never fatal: the shell must not wait for, or die with, one domain
(`applications/README.md` → "Not part of the session's readiness"). Start at
`session/daemon/src/applications/README.md` and `session/design/APPLICATIONS1-DOCK.md`.
A2 adds launch/actions/open/default-directory and XDG autostart preferences;
read `session/daemon/src/applications/A2.md`. Exec uses systemd transient services
with literal argv, per-launch token and explicit environment; D-Bus activation
never falls back to Exec. Admission/dispatch never confirms a window or focus.
`LaunchAvailable` is distinct from Unity's `LauncherAvailable`. A3 consumes H1's
snapshot barrier and focus_transition for usage/matching/correlation; never use
coalesced focus_changed for accounting. Read `session/daemon/src/applications/A3.md`.
#998's only window-identity resolver lives in Applications1 (`WINDOW-IDENTITY.md`): token,
sandbox, package ownership, launch unit, names and parent, with bounded set
narrowing. The dock consumes WindowMatches for the current Hyalo run; never add
a local matcher. Proc/pacman reads run outside GLib/H1 and painting, cached per
window identity and invalidated by package monitors. One exclusive identity collector
prepares packages before Applications1 publication/H1 and reloads even with no windows;
window queries never load the index. Pending preparation waits off-actor for pacman's
db.lck and rechecks version/lock after reading; no polling when idle or lock removal.
An unavailable database is attempted once per version. HTTP-handler packages are
excluded to preserve PWA identity. Inherited environment and executable
substrings never choose an app. A token can identify several windows while its
foreground activation grant remains single-use and reuse is confined to the first
presenting Wayland client. X11 startup IDs stay single-use. Packages belong to the
window PID's own exe; a unit requires matching recorded Exec/main-process exe,
so a child cannot inherit the dock-launched terminal's identity.
Keep tentative watch time out of persistence so idle caps watch-start +30 s. Unity
is a signal on arbitrary object paths, never an Update method; retire its actual
sender and use one ordered stream so a queued signal cannot resurrect a dead owner.
Autostart changes preferences only; the existing session runner executes them, never a second daemon startup loop.
The ordinary session and TS UI remain unchanged. Native pins use separate
`org.nidara.dock layout`/`layout-version`; legacy `pinned` is read once, never
written by Rust (the TS orphan-pruner would erase typed tokens). A blocking
GLib MainLoop handles bounded jobs/monitors, coalesces events for 100 ms and retries
only failed scans/monitors with 1–60 s backoff; no healthy rescan or portal polling.
Portal theme follows ReadOne + current-owner SettingChanged. Only a complete healthy catalogue may
prune a missing app, including migrated pins. Known export-root/mount loss must
survive restart as degraded state, never uninstall. Desktop Generation, icon
revision and layout CAS are independent; do not use an icon refresh to overwrite
another client's order. App art uses the full-colour resolver, not nk-icons'
symbolic-shape parser. All mutations retain original kernel sender identity and
scoped nidara-access policy; Launcher gains no general Shell privileges and its
installed path becomes active only when D4 ships nidara-apps.

### Rust shell IPC client

`session/ipc` builds the installed Rust `nidara-ipc` (#959 B); default TS Request
compatibility is unchanged. `NIDARA_SESSION=rust` / `--session=rust` routes directly
to Config1, Hyalo and the typed contract in `crates/nidara-shell-ipc`; there is no
fallback, broker or TS bridge. B runs no Shell1 renderer: visual actions are
Unavailable until their renderer exists (C is OSD only). A2 routes listApps/launchApp
to Applications1 as External and waits only for dispatch. Wallpaper preview remains
Unavailable. Start at `references/state-and-ipc.md` → "The native Rust
routes" and `session/ipc/README.md` before extending a route. The CLI grants no
privilege; owners retain the shared consent policy. No OSD over ext-session-lock.

### Shell surfaces (the Rust dock and bar)

`nk-wayland` hosts layer-shell roots too (#959 T1): `run_layer(app, options, LayerSpec,
wake, start)`, with `run` unchanged. Read `toolkit/SHELL-SURFACES.md` before building a
dock or bar. Its gotchas:
- A `wl_output` global number is NOT identity. Hyalo reuses freed numbers, so a removed
  and re-added screen can get the same one. Use `OutputId`, from `OutputWatch`.
- A dock on one screen gets that exact instance with `OutputWatch::bind_output`. The
  `LayerOutput` it returns is single-use and brings the dock's own connection.
- Another thread reaches the loop only through `wake_channel()` (`Event::Wake`), never
  by blocking it.
- Every wait in it has a deadline.
- Drops from other apps reach the ROOT surface only (`Event::DragEnter`…`Drop`), never a
  layer or a popup; nothing is taken until the app calls `accept_drop`.
- Hyalo closes a layer surface whose named output is gone; it never moves it to the
  output under the pointer.

The checks are nested, not in CI: `toolkit/crates/nk-wayland/check-layer-headless.sh`
with `NK_LAYER_CHECK`. Before acting, they wait for Hyalo's "Xwayland ready".

The native tray uses the SNI Title first, then the title in Tray1's
`ToolTip (sss)` metadata. The Id stays the preference and identity key.

The Rust dock is `apps/shell` (binary `nidara-shell`, D1–D2 of #959). Read
`apps/shell/DOCK.md` first: what each step of the series owns, and what is not there yet.
Apps draws its search on the root for the rest of that opening if either
search or blur layer fails. Retire both layers and restore the whole frame and
text input to the root.
The Rust bar (B1) is the same process, started with `--bar`: `apps/shell/BAR.md`. Its
check is `apps/shell/check-bar-headless.sh` (the dock's check plus the bar).
Its row of capsules is a view of the bar's `nk::Host` (`bar_row.rs`, #1296 step 2b): kit
`Button`s in three `Pane`s placed at barmodel's points, hit-tested, washed and read by the kit,
acting on release. Never paint a hover pill or hit-test an item by hand again; a picture in a
host view goes through `HostView::paint_with_glyphs`. `BAR.md` → "The row on the kit".
The bar uses nk-view's `TransientGroup` for the CC, NC and its menus. A menu
replaces an open panel when it is ready, including menus opened through
AT-SPI. Delayed Tray1 replies use the group's current open request; a
superseded reply releases any session it opened. The parent menu keeps its
session while a submenu loads. Bar actions stay available to the reader
while either kind of menu is open. nk-wayland accepts keyboard focus on
its own modal popups. A layer menu opened through AT-SPI borrows its
root's keyboard and releases it on dismissal.
Manually drawn bar, notification and Control Center labels report render
errors through `nk::diagnostics::warning`. Restore any clip and opacity for the
affected text before drawing further content.
Its Control Center (B2) is `apps/shell/CC.md`. Its own icon and Super+C (Shell1
`surface:cc`, CC.md → "What opens it") open it; no other bar control does. **A bar
control's panel is its own, never the Control Center** (owner, #1305): volume opens
`bar_panel.rs`, a view of the bar's host made only of kit widgets and placed by the
host (`HostView::show_under`), as TS's `buildBarExpanded`; Wi-Fi and battery open
the same file holding their page (`Detail::alone`, no Back row) on their own glass,
writing on the panel's own lane (`WIDGET_WRITES`). Never open the centre for a widget. Bar menus keep the capsules' gap from the output's
edges (`PopoverPlacement::room`).
The Control Center editor registers every layer before preparing it. If a
layer fails, the bar retires the editor's layers and draws it on the root until
the current edit ends.
B2.2 details replace the grid on this same surface. Read CC.md before editing:
row identities pin service owners/epochs (seek also pins its track); stale replies
belong only to their issuing view; slider writes coalesce per destination.
The shell holds Network1 and Bluetooth1 prompt registrations for the session.
`prompts/` subscribes before registering with each unique service owner and answers
only its current ticket, on a worker separate from the view and Connect.
Both services use one Window toplevel with kit components. Hyalo authenticates
the Rust shell before granting the prompt centred placement above fullscreen and
attention-only mapping. Input initiators use a real xdg-activation token carried
through the operation; the compositor alone decides keyboard activation.
Window supplies reader, IME and clipboard routing without window navigation.
Lock drops the surface and input state; a pending request is rebuilt empty on
unlock. Never put a password in Debug, accessibility text or IME surrounding text.
The capture controller owns its recorder child, signals only that child and preserves
recording preferences; screenshot and Stop use independent lanes. The extended
private check is check-cc-headless.sh; export settings **and** tokens for it.
B2.3 editing uses pure cclayout operations, a write barrier released by echo or
acknowledgement (including concurrent external changes), and
parent-space clipping appended into unpublished layers v1 (update both ends together).
Membership and geometry use two ordered
schema applies, never a claimed cross-schema transaction. Clipboard children and
visible thumbnail decoding run off the surface/control lanes; CPU reads stop
when its grid tile is unmapped. Read CC.md before modifying any of these. The
private edit/widget walk is check-cc-edit-headless.sh. Stable Named action IDs
stay in English; Node::action_labels supplies localized reader names/descriptions.
Layout write diagnostics stay in the log, with translated messages in the view.
Out-of-grid moves are no-op/rollback; only capacity refusals use cc.menu.size-full.

- A tray item that registers with a SYNCHRONOUS call blocks its own main loop while the
  watcher reads its properties back: the registration fails with "No such interface".
  Apps register asynchronously; a fake must too (`TRAY_ITEM` in `dock-check.py`).
- Software Hyalo draws a state change a beat late: wait ~1.5 s before a screenshot, or it
  shows the previous frame (the reader tree is already right).
- A reader list read while it updates carries rows without names yet: wait for a settled
  one (every name non-empty), not just a shorter one.
- The bar's readers (`status.rs`, `tray.rs`) log one line per failure, "the bar shows no
  …": start there when a widget or the tray is missing.
- Look at it with `scripts/dev/rust-session.sh --applications nidara-shell`. Check it with
  `apps/shell/check-dock-headless.sh`; other scales take
  `NK_HARNESS_HYALO_CONFIG` = a Hyalo config with `[outputs.winit] scale = 1.25`.
- A private schema overlay must link `*.enums.xml` too. Without them, every schema that
  names an enum is silently dropped, `org.gnome.desktop.interface` among them, and the
  icon theme reads as none (hicolor only). This cost two rounds.
- In the headless harness Hyalo refuses `msg do …` from an unidentified caller
  (AccessDenied). A check makes the client act itself, e.g. a window that minimizes itself.
- Window pictures come from each dock's own layer root (`capture_window`, id in hex); the
  pixels are wiped on lock (`Raster::wipe`).
- With magnification on, measure an item AT REST: move the pointer away and wait for an
  item's extent to equal its rest one before reading where anything is. Read under the
  pointer, the strip is magnified around it, and the click lands on a neighbour (the
  separator menu and the chooser steps each cost a round to this).
- A popup the compositor dismisses (Done) must still be closed by the client
  (`close_menu_popup`); a stale overlay makes the next menu fail with "menu parent must
  be the active popup". The tooltip is the Kit's (`nk::Tooltip`, VIEW.md §27), a passive
  popup (`open_passive_popup`): no grab, and only while no other popup is open.
- Modal menus filter root motion/leave delivery. On close, sample
  `Window::root_pointer_position()` before destroying the popup and reconcile
  presence/auto-hide/hover; a retired popup's local coordinates are not the root's
  (#1030). The dock shares its ordinary leave cleanup and adds no timer.
- File drops use Applications1 `SupportsFileDrop` plus `MimeTypes`, never `%U`
  alone or the broader `SupportsOpen`. All GIO types must match (directory =
  `inode/directory`); scheme handlers do not authorize local files. The transport
  pre-reads once, with byte/time bounds and no finish until Drop; UI classification
  is off-loop and a late result belongs only to its original offer. See DOCK.md.
  Pin/Open both negotiate Copy. Optional `nidara-drag-feedback-v1` conveys only
  cursor intent (Alias/Copy/Default), scoped to the destination surface and its
  current drag-enter serial; unsupported compositors keep standard Copy.
- `check-dock-popup-headless.sh` shares the full bar check's popup assertions.
  Its outside click uses blank space below the bar: `(10,10)` opens the System
  menu and legitimately prevents dock re-entry while its grab remains (#1040).
  A screenshot showing that menu is not evidence of a magnification regression.
  See `apps/shell/POPUP-REENTRY.md`; CI inclusion is only a nightly proposal.
- A nested Hyalo older than the winit swap fix (`references/hyalo.md`, "The nested (winit)
  backend swaps only a frame it drew") stops drawing ~1.6 s in, and the bar's later commits
  never land (the tray menu, the CC's grown surface time out). Until it is installed, pass
  `HYALO_BIN=<repo>/hyalo/target/release/nidara-hyalo`.
- A reader's activation (`do_action`) gives a layer no keyboard: a check that then sends keys to
  the CC first clicks into it with the pointer, as a person does.
- Focus goes to a CONTROL: `nk::SearchEntry` is a drawing whose field is `{key}/input`, so a
  surface that asks `request(&search_key)` gets no focus and typing does nothing (Apps did,
  until 2026-12-07; the lock screen names `…/input` too).
- Hyalo gives an exclusive layer the keyboard once it is mapped (~200 ms after the reader sees
  it, in software): Apps reports `active` only while it holds the keyboard, and a check waits
  for that before typing, or the keys go to whatever had the keyboard.
- The hub's Hyalo event stream survives a read that runs out of `DEADLINE` (software Hyalo is
  slow): the failed read is logged and asked again; only a closed stream or a new run drops it.
- Never build while the headless check runs: on this machine the load alone makes
  `nidara-hyalo msg` time out and the check fail for no reason of its own.
- The fonts have no bold and the text engine refuses to fake one: a figure that must
  stand out (a count) uses the menus' weight.
- `NK_SETTINGS_BIN` adds the native Settings' Dock page to the check. Settings paints from
  the portal's Settings, so the check serves a stand-in for it on the private bus.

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

### Native dock drag hold expiry (#1024)

In `apps/shell/src/dock.rs`, expiring a local `held`/`gone`/`dropped` hold uses
`reslot`, even when Applications1 has sent no new frame: presentation can add or
remove slots. `present` + `reshape` leaves the resting layout stale and can panic
when painting the restored last pin. Keep frame and geometry together through
`present_layout`; missing drawing geometry is skipped defensively. See
`apps/shell/DOCK.md`, Reorder, and `hold_expiry_tests` for the regression.
Only start a reorder once the floating icon's non-interactive layer can paint.
If the layer fails, retire it and restore the order without submitting an edit.

### Native dock sections (#1026)

The three groups are pinned apps | running apps | minimized + folders/files + Trash.
Only two boundaries, no internal right-hand separators. `present()` normalizes after
all previews/holds/suppression; stable boundary keys keep the surviving separator on
the icon spring, without a ghost line. Places are found by kind, not separators.
Dropping an app pin among running apps removes the pin and puts its surviving group
at the dropped position in the hub's shared session order; no windows means it goes.
Folders/files dropped over apps return. Keep count changes on relayout (#1024),
including hold expiry, and check Rust alone. See `apps/shell/DOCK.md` §4/Reorder.
