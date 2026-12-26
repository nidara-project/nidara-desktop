# Nidara — The Rust shell: bar, dock, notifications and Applications1

Moved out of `SKILL.md` (2026-12-18). The Rust shell is `apps/shell/`; start with its own notes
(`SESSION.md`, `BAR.md`, `CC.md`, `DOCK.md`, `ICONS.md`, `B3.*.md`) and come here for the rules
that bind across them.

## How the session starts the shell, and the B2/B3 notes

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

## Applications1 catalogue and native dock pins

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

**When something does not open, the daemon says so** (`applications/notice.rs`), whoever asked: a
notice with the app's name and icon and why — it is gone, nothing opens that kind of file, or it
closed with an error before showing a window (its unit's last signals, followed from before it
starts, for 10 s). Refused for lack of permission, or an outcome nobody knows: no notice. Its
strings are the `apps1.` keys, embedded in the daemon with Power1's (`build.rs`).

## Rust shell IPC client

`session/ipc` builds the installed Rust `nidara-ipc` (#959 B); default TS Request
compatibility is unchanged. `NIDARA_SESSION=rust` / `--session=rust` routes directly
to Config1, Hyalo and the typed contract in `crates/nidara-shell-ipc`; there is no
fallback, broker or TS bridge. B runs no Shell1 renderer: visual actions are
Unavailable until their renderer exists (the OSD has one: "The indicator"). A2 routes listApps/launchApp
to Applications1 as External and waits only for dispatch. Wallpaper preview remains
Unavailable. Start at `references/state-and-ipc.md` → "The native Rust
routes" and `session/ipc/README.md` before extending a route. The CLI grants no
privilege; owners retain the shared consent policy. No OSD over ext-session-lock.

## Shell surfaces (the Rust dock and bar)

`nk-wayland` hosts layer-shell roots too (#959 T1): `run_layer(app, options, ShellSurfaceSpec,
wake, start)`, with `run` unchanged. Read `toolkit/SHELL-SURFACES.md` before building a
dock or bar. Its gotchas:
- A `wl_output` global number is NOT identity. Hyalo reuses freed numbers, so a removed
  and re-added screen can get the same one. Use `OutputId`, from `OutputWatch`.
- A dock on one screen gets that exact instance with `OutputWatch::bind_output`. The
  `ShellSurfaceOutput` it returns is single-use and brings the dock's own connection.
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
Its row of capsules is a view of the bar's `nk::shell::Host` (`bar_row.rs`, #1296 step 2b): kit
`Button`s in three glass `Frame`s placed at barmodel's points, hit-tested, washed and read by the kit,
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
  be the active popup". The tooltip is the Kit's (`nk::shell::Tooltip`, VIEW.md §27), a passive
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

## The switcher (Alt+Tab, #669)

`switcher.rs`. Hyalo says the steps (`references/hyalo.md`, "Switching applications and
windows"); the hub keeps the choice in `BarFrame.switcher` from the first step to the last, for
the bar of the output in use. Applications are grouped as in the dock (`model.rs` `group_key`),
over every desktop, by Hyalo's `focus_order`; one with only minimized windows is listed and comes
back. A dialog counts as the window it belongs to.

- The panel is a floated layer of the bar's surface, seen only after 150 ms: a quick tap shows
  nothing. Over a fullscreen window the bar rises to Overlay for it.
- Applications are the kit's `IconChooser`, windows its `WindowChooser` with pictures captured
  once per showing and dropped with it; a picture that does not come leaves the icon.
- The keys never reach the shell. The pointer and a reader choose through `Request::Switch`, whose
  `epoch` refuses an answer to a switch that has ended.
- `apps/shell/check-switcher-headless.sh` drives the whole gesture in a private Hyalo (`HYALO_BIN`
  must have the switcher) and leaves captures in `NK_HARNESS_LOG`.

## The island (#966)

The capsule in the middle shows the most pressing thing going on and the rest are chips beside it:
`apps/shell/BAR.md` → "The island". To add an activity: a value of `island::Activity`, its rule in
`island.rs` (with a test), its width in `barmodel.rs`, its content and its chip's glyph in
`bar_row.rs`, and what a press opens in `Item::own_panel`. The pieces are one `nk::GlassGroup`; never
give a chip glass outside it. To see it privately, `Media1` needs a player on the private bus: any
`org.mpris.MediaPlayer2.*` name that says `Playing` (`cc_check.py`'s `MPRIS`).
`NK_HARNESS_REDUCED_MOTION=1` makes the harness's portal ask for no motion.

## The overview (#1105)

`overview.rs`, on the bar's own surface. Hyalo draws the desktops, windows and miniatures and
says what it shows (`references/hyalo.md`, "The overview"); the hub adds each window's title and app
(`BarFrame.overview`, only for that output's bar) and the bar draws four views:

- **The strip** is the middle capsule grown: `Panel::pane` is that capsule's glass on its way to the
  strip's box: one glass, never two. Its time and curve are the protocol's (`OVERVIEW_MS`,
  `OVERVIEW_STRIP_CURVE` in `nidara-hyalo-ipc`), from the event's `time_us` (`hyalo.rs` `happened`), and
  Hyalo moves the miniatures by the same two, closing by the opening backwards: change the motion there,
  never on one side. The names and marks lie where they rest, so they show only at the end of it. ⚠️ In a debug build the bar paints a frame in 50 to 120 ms and trails
  them; release takes 1 to 2 ms, so judge the motion only there. The row
  drops its middle item meanwhile, and the side groups fade on every output (`Panel::groups`,
  `bar_row::Content::shown`): they speak of the desktop as it is, and on a narrow one the strip would
  lie on them. The desktops are the kit's `DesktopChooser`;
  its pictures' rects go to Hyalo (`Request::OverviewStrip`) every time the bar is laid out and
  they changed, open or not.
- **The titles**, one glass pill per window on its bottom edge, take no pointer (`Takes::Nothing`):
  the press is for the window under them, and Hyalo's. A reader gets a button per window.
  Under 96 px a window has only its icon. The window selected shows its whole title in a tooltip
  when it is cut or left out (`rest_on`, VIEW.md §27).
- **The close button** of the window selected. Titles and button show while Hyalo says `settled`.
- **The desktop's mode** (`lay_mode`), under the reduced desktop: the kit's floating `DropDown`.
  Every desktop is reduced to the same place, so it stays put from one to the next. Its list is the
  only one the bar opens through the kit (`Bar::mode_act`, `list_event`, `Host::open_list`). A choice
  leaves the overview open, and is written as Settings writes it (`prefs::set_desktop_mode`,
  `workspaces.workspaceNMode`, one of `registry::shell_key`), so it is kept; a desktop past the fifth, or one whose setting
  could not be written, has it for the session (`set-workspace-mode`).
- A desktop chosen in the strip is gone to and the overview closes. A panel of the bar's opened
  meanwhile closes it, and so does Apps (`Hub::toggle_apps`). Over a fullscreen window the bar comes
  back for as long as it is open (`Hub::overview_is_on`). The dock is off the screen
  (`Frame::away`): it closes its menu and tooltip and does not take the keyboard.

## Native dock drag hold expiry (#1024)

In `apps/shell/src/dock.rs`, expiring a local `held`/`gone`/`dropped` hold uses
`reslot`, even when Applications1 has sent no new frame: presentation can add or
remove slots. `present` + `reshape` leaves the resting layout stale and can panic
when painting the restored last pin. Keep frame and geometry together through
`present_layout`; missing drawing geometry is skipped defensively. See
`apps/shell/DOCK.md`, Reorder, and `hold_expiry_tests` for the regression.
Only start a reorder once the floating icon's non-interactive layer can paint.
If the layer fails, retire it and restore the order without submitting an edit.

## Native dock sections (#1026)

The three groups are pinned apps | running apps | minimized + folders/files + Trash.
Only two boundaries, no internal right-hand separators. `present()` normalizes after
all previews/holds/suppression; stable boundary keys keep the surviving separator on
the icon spring, without a ghost line. Places are found by kind, not separators.
Dropping an app pin among running apps removes the pin and puts its surviving group
at the dropped position in the hub's shared session order; no windows means it goes.
Folders/files dropped over apps return. Keep count changes on relayout (#1024),
including hold expiry, and check Rust alone. See `apps/shell/DOCK.md` §4/Reorder.

## The indicator

`apps/shell/src/indicator.rs`: what a hardware key changed, for a moment (`HOLD`), under the bar's
centre on the output in use. The bar draws it as one of its views (`Takes::Nothing`), on a float
layer of its own with no input. A key's helper changes the thing first and then calls
`nidara-indicate <kind> <value> <muted>`, which is `Shell1.ShowOsd`: `nidara-volume-key`,
`nidara-display-brightness`, `nidara-kbd-light`, `nidara-game-mode`. A new kind is an entry of
`indicator::Kind` and a capability `osd:<kind>` in `shell1.rs`; what is only on or off says it in
words, the rest as a level. Nothing shows while the session is locked.

## Choosing what a picture takes

`apps/shell/src/area.rs`: the one place where a screenshot or a recording is told what to take.
Print, Shift+Print, the Control Center's screenshot tile (it has no page of its own) and the
recording page's button all open it. `area::pick(purpose)` runs it on the caller's thread and
returns once Hyalo no longer lists the layer, so `grim` and `wf-recorder` never find it in the
picture. Its bar chooses:

- **Area**: drawn, moved and resized with the pointer or the arrows (Shift resizes, Ctrl by one
  pixel), with the proportion chosen above (free, square, 16:9, 9:16). The rules are pure
  (`Area`) and tested there.
- **Screen**: the output the layer is on.
- **Window**: the one in use, or the one clicked (the arrows go through them); it is brought
  forward before the picture. Not offered to a recording: the window may move.

What was chosen last and the proportion are remembered until the shell ends. Enter does what was
asked (`captureArea copy` from Print, `save` from Shift+Print and the tile); Escape lets go.
`Shell1.CaptureArea` only opens it: it takes the person's hand, so a caller never gets a picture
unseen (that is Hyalo's `screenshot`, gated). The indicator and this have private walks:
`apps/shell/check-indicator-headless.sh [indicator|area|windows]`.
