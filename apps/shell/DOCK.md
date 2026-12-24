# The Rust dock, D1–D2 (#959)

**Status: DESIGN, reviewed by Codex (Palomar #959 #741), 2026-10-31.** The owner authorized D1 in Claude's chat
("fusiona A1 y empieza D1"). The contract it implements is
`session/design/APPLICATIONS1-DOCK.md` (A1, #976) §8 and the D1 row of §10. This file only
says how D1 is built and what it leaves to D2/D3/D4; where the two disagree, the contract
wins and this file is wrong.

D1 is the visible baseline: one dock per output with pins, running apps, minimized
windows and Trash; Files as the default directory handler; click to launch, focus,
minimize and restore; the fixed margin and uniform shrink; keyboard and AT-SPI;
`Shell1` `focus:dock`.

D2 adds what the contract's D2 row lists: the app, window and dock menus; the bounded
window chooser; new window, middle click and scroll; indicators, attention, Unity counts
and progress; tooltips; magnification; auto-hide; resizing from the separator, with its
accessible adjuster; and the Dock page of the native Settings. Each has its paragraph
below. D3's first part is in: reordering, pinning and unpinning by dragging within the
dock (**Reorder**, below). Still to come in D3: foreground usage and drops from outside
the dock (files, folders, apps from the launcher), and keyboard reordering; then the Apps
launcher (D4).

**Apps (D4, `launcher.rs`) is a layer of this process, not a window** (owner, 2026-11-02):
the TS grid's panel without its workspace strip, on an overlay layer that takes the
keyboard, centred on the output the compositor picks. It opens like an app — its entry
`org.nidara.Apps.desktop` runs `nidara-ipc toggleAppGrid`, so it is in its own grid, in
search and pinnable — and from the launcher shortcut; both reach Shell1
`ToggleSurface("app-grid")` (capability `surface:app-grid`, its visibility in GetState),
which opens it or closes it when open. It lists the catalogue's visible apps A–Z (a dot on
the new ones), asks Applications1's Search as you type, launches with a token from the
click or key and closes; Escape clears the search, then closes; a click outside closes;
locking closes it. A tile held and moved becomes a drag of that app: the panel steps aside
(no input, nothing drawn) so the dock can take it, and closes when the drag ends. Its own
AT-SPI tree: a window "Apps", the search field, a list of the apps shown. The nested check
(§8, `NK_APPS_ONLY=1`) opens it, finds the apps, types, cuts and pastes through Wayland,
clicks the clear button, verifies focus by typing again, then clears and closes with Escape.
The launcher handles its grid shortcuts and passes other keys and paste replies to
`ShellSurface::event`. The host returns the query changes through `Routed::actions()`.
If the search or graded blur layer fails to initialise or paint, Apps retires
both and draws the search on its root until it closes. The search keeps its
query and keyboard focus.

**The bar (B1) is in the same process**, started with `--bar`: [`BAR.md`](BAR.md).

## 1. Where it lives

`apps/shell`, package and binary **`nidara-shell`** (the contract's working name; the
installed path will be `/usr/bin/nidara-shell`, role `shell` in nidara-access). It is an
ordinary member of the toolkit workspace and uses only toolkit crates: `nk-wayland` (the
layer roots, outputs, tokens, captures), `nk-render`/`nk-text` (pixels, labels),
`nk-a11y` (the semantic tree), plus `zbus` for Applications1/Config1 and the existing
JSON socket for Hyalo. No second Wayland host, no TS bridge, no GTK.

**In a real Hyalo session (#1017).** `nidara-shell.service` runs
`/usr/bin/nidara-shell --bar`, drawing bar, dock and implemented panels together.
Sessiond supplies Applications1 and Config1 by default. The preview key and the
separate nidara-dock.service are no longer used by Hyalo. The package and dev
install ship the Rust shell; see `SESSION.md` for installation and remaining gaps.

## 2. Threads and data flow

```
            Applications1 (zbus)   Hyalo socket (EventStream)   Config1 / org.nidara.dock
                     \                     |                            /
                      +------------- hub thread (owns all sources) ----+
                                           |  DockView (Arc, immutable) + Waker per dock
                     +---------------------+---------------------+
               dock thread (output A)            dock thread (output B)     ...
               run_layer(ShellSurfaceOutput A)          run_layer(ShellSurfaceOutput B)
```

- **Supervisor (main thread).** `outputs()` then an `OutputWatch`. On `Added` it binds
  the instance (`bind_output`), starts that output's dock thread and registers its
  `Waker` with the hub. On `Removed(id)` it wakes that dock to stop and **joins** it
  before handling any later event for the same output (SHELL-SURFACES.md §2). `Lost`
  ends the process (the compositor is gone).
- **Hub thread.** Owns every source and the pure model. Each change recomputes one
  immutable `DockView` and hands the same `Arc` to every dock (an mpsc per dock plus its
  `Waker`). Docks never call a service on their own loop thread; requests (launch,
  focus, minimize, minimize targets) go back to the hub over a channel, and their
  outcomes come back in the next view or as an explicit notice.
- **Dock thread.** One `run_layer` per output. It reads the latest view on
  `Event::Wake`, lays out, paints, owns input/focus/a11y for its surface, and publishes
  its minimize targets through the hub.

Blocking calls get deadlines (zbus calls 2 s, the Hyalo socket 2 s as in sessiond).
A source that fails marks its part of the view unavailable; nothing waits forever.

## 3. Sources

- **Applications1.** Subscribe to `Changed` and `NameOwnerChanged`, then `GetSnapshot`;
  follow `AppsNext` with `ReadSnapshotPage` and `CloseSnapshot` when done; queue
  signals during hydration and reread if a newer revision arrived (contract §2).
  Icons with `GetIcon(epoch, id, generation, size, scale)`: the service takes 16..512
  logical and scale 1..4 (at most 1024 physical), so a dock shrunk below 16 asks for 16
  and scales the art down itself; the layout has no 16 floor. The pixels are straight
  alpha and are converted to the renderer's format once, when cached by (id, generation,
  IconRevision, pixel size). With magnification on, each icon is fetched twice, at the
  icon size and at the largest magnified size, and drawn from the second once it grows
  past the first: the resting art stretched to twice its size came out pixelated. A miss never shows another app's
  art, and nothing drawn is replaced by a placeholder ([`ICONS.md`](ICONS.md)). A lost owner or a new epoch drops pending handles and rereads. A click may
  launch only when the app is `Launchable` AND the service advertises `launch` (A2's
  capability; `open-directory` for folders). `LauncherAvailable` is Unity's and stays
  false in D1; it says nothing about launching.
- **Hyalo.** `event_stream` first, and only after its acknowledgement `windows` on a
  second connection; events that arrive during hydration are reconciled, not dropped
  (contract §2, "Before H1"). Each event carries the whole list, so the newest wins: `WindowsChanged`, `FocusChanged`,
  `OutputsChanged`, lock and fullscreen state. A disconnect marks windows unknown and
  reconnects with backoff; window IDs from an old connection are never reused.
- **Preferences.** Read-only from GSettings `org.nidara.dock` on a GLib thread with its
  change signals (Config1 has no `dock.*` keys yet; it becomes the writer in D2). Never
  `pinned`/`layout`: the layout is Applications1's alone. Only position, icon size and
  indicators act in D1.

**The first picture is the whole dock.** Its surface stays transparent, glass included, until
the catalogue, the open windows and whose they are, the Trash and every icon are known
(`Hub::icons_are_ready`); then it appears at once and at rest, with nothing sliding into
place. If the service never answers, it shows what there is after `STARTUP_WAIT` (twelve seconds:
the service gives its own first read ten). An entry animation belongs to that moment.

## 4. The model (pure, unit-tested)

`model.rs` turns (layout, catalogue, windows, preferences) into a `DockView` with
three groups (#1026, owner 2026-11-05): **pinned apps | running unpinned apps |
minimized windows + pinned folders/files + Trash**. The right side is one group:
minimized slots come first, places retain their stored order beside Trash, and Trash
stays last. There are at most two separators; an empty group contributes none.
A pinned app the catalogue does not have is not shown: Applications1 keeps the pin, so
an upgrade that briefly removes the entry, or a reinstall, brings it back in its place
(#1053). Its windows, if any, show as a running app.

**An app with no icon** in the theme gets the theme's generic application icon from
Applications1 (`application-x-executable`; Papirus draws a gear), marked as generic. Apps (the app grid,
`org.nidara.Apps.desktop`, `Icon=view-app-grid`) first tries the theme's symbolic
`view-app-grid-symbolic`, as the TS dock did: Papirus has only that one, its 3×3 dots. About
(`nidara-about.desktop`, `Icon=help-about`) takes the Nidara icon theme's information glyph,
the one a notification with no icon of its own shows. They take their glyph wherever the
answer is that generic icon or there is none (`dock_art`). The hub paints these glyphs in
the dock's ink for its skin (`inked_fallback`, `Hub::inked_glyph`) and keeps each painted
copy until the theme, the size or the skin changes.

**The dock's skin follows the system's colour scheme** (`color-scheme`, `Hub::dark_skin`):
its glass, its ink, its separators and its inked art are dark or light together.

Every local preview, dropped-order hold, unpin suppression and external drop is
composed before `present()` normalizes the groups once. No shown view has adjacent
separators or a separator at either end. Boundary keys follow their right-hand group
(`separator:1`, `separator:2`), never an item index, so the surviving line keeps its
identity and slides with the icons through `reslot`/`Slide`. No ghost line is drawn.
Any count change still goes through relayout (#1024). The surface is as long as the side of the
screen it lies along (`along_the_side`), so a slot more or fewer never resizes it, and the glass's
two ends slide with the icons (`Dock::glass`). When it was as long as the strip, every window
closed or restored moved the dock for a frame, left the Trash outside the glass and cut the
icons at both ends. Focus changes never reorder.

A minimized slot draws the window's **picture** (`thumbs.rs`): captured once per minimize
through nk-wayland's capture client (Hyalo lists the window under its id in hex and gives
the picture it kept as it was minimized, see-through where the window was), at most 256 px a side, its proportions kept, with the app's icon at 45 %
in the bottom-right corner. Each dock captures only the minimized slots it shows: at most 8
pending and 32 MiB kept. A restored or closed window loses its picture; a lock or a
fullscreen window hides the dock and wipes every picture (zeroed before it is freed). A
failed capture keeps the app's icon for that minimize and is not retried; never an older
picture. A window Hyalo has not listed to the dock yet is not a failure: a dock started (or
restarted) with windows already minimized asks before the list arrives, so it asks again
every 100 ms for 2 s (`thumbs::LISTING`) before keeping the icon.

**One picture** (owner, 2026-11-04). While Hyalo draws the window shrinking into its slot
(the window's `drawn`, `Frame::flying`), the slot stays open and draws nothing: the window
that travels is the picture, and the dock's own, which is the same one, replaces it where it lands.
The slot also stays empty while its picture is on its way, never the app's icon first; Hyalo
holds the landed window there meanwhile. The app's icon then grows in at its corner (`ARRIVE`). Hyalo
lists the window again when its animation ends, which is how the dock knows. Before, the
picture appeared at once and a second one flew into it.

Window → app identity comes exclusively from Applications1 WindowMatches (#998).
The reader hydrates app and matching pages before closing their shared snapshot.
The hub accepts matches only for the current compositor run and clears them on
source loss; it does not resolve names locally. Its H1 snapshot supplies the
compositor run; the separate local reconnection counter still scopes view keys. The daemon's token, sandbox,
package, launch-unit, names and parent tiers are documented in
`session/daemon/src/applications/WINDOW-IDENTITY.md`. Ambiguous/unknown stays window
backed. Matching updates alone can bring an unpinned app's icon into the dock.

**A window waits for its answer (#1127).** Hyalo announces a window to the dock directly,
and whose it is comes from Applications1 on another channel, so the window arrives first:
measured 18 to 309 ms earlier. Drawn at once it showed as an unknown app, then jumped to
its own. So while the service is live and has not answered for a window (no match, or
`MatchKind` "pending"), the hub keeps it out of the dock's view (`Hub::dock_windows`).
An answer of "unknown" is an answer. A service that never answers hides nothing for
ever: after the shell's own deadline for a window answer (`hyalo::DEADLINE`) the window
is shown as what it is. Without the service there is nothing to wait for.

**Signals (D2).** Each slot carries a `Signal` beside its windows: a **count** and a
**progress** from the app's Unity record in Applications1 (`Launcher`, shown only while
the app makes it visible; a zero count is no badge), and **attention**, true when Hyalo
flags any of the slot's windows (`demands_attention`, refreshed on `attention_changed`)
or the app's Unity `urgent` is set. Display only: attention never focuses anything. The
count is a pill in `--nidara-danger` (carried into the glass tokens as `danger`) in the
icon's top-right corner, inside its square (owner, 2026-11-02: out of it, it reached into
the gap and touched the separator; a long figure grows it leftward), its figure in the menus' font and weight (the fonts have no
bold, and the text engine refuses to fake one); the progress is a bar along the icon's
foot, a dark rim around a faint ink track so it reads over light and dark art. Attention
never changes the running dot (owner, 2026-11-02: the dash it used to draw broke the
dock's look; the reference dock only bounces); each new false→true edge lifts the icon three times in 3 s (`attention.rs`), by at most half the capsule's
padding so the icon and its count stay inside the surface; repeated `true` restarts
nothing. Reduced motion (`org.gnome.desktop.interface` `enable-animations` off, the key
the appearance portal reads) drops the lift, and with it the only visible sign. A reader hears the
same: "3 pending, 50% done, wants attention". The private check sends a real
`LauncherEntry.Update` signal and checks that all of it goes when the sender does.

## 5. Geometry

From the existing TS dock, so the two look alike: padding 10 and gap 4 at every icon size
(owner, 2026-11-01, after the reference dock, which keeps both fixed; they were 0.22 and
0.16 × icon); 14 from an icon's canvas to a separator's line on each side
(`SEPARATOR_AIR`, owner 2026-11-03: with the gap fixed at 4 it had shrunk to 6); capsule
radius concentric with the icons (`capsule_radius`, 24 at icon 64, the one continuous
corner); screen gap
`DOCK_SCREEN_GAP` = 4 logical px, dot 5 px. The gap is INSIDE the surface
(`geometry::to_edge`): the surface reaches the screen edge, its layer margin is 0 at rest
and the exclusive zone carries the gap. It was the layer's margin, so the four rows before
the edge were outside the dock: a pointer thrown to the edge lost the magnification, and
with auto-hide started the hide clock (#1127). The glass is Hyalo's: one glass `Frame` per dock
with the exported `dock` tone (`tokens/glass.json`, by mode and reduce transparency); the
client paints only icons, dots and the separator (commandment 12).
Dots and the separator are placed on whole device pixels where they rest (crisp), and from
there are carried exactly as far as their icon moves, never rounded again (`follow` in
`dock.rs`): they glide with the icons and keep one constant sub-pixel offset from them.
At rest they sit on a rounding edge (a 5 px dot, a 1 px line), so snapping where they are
flipped them a pixel at the first hundredth of movement, and snapping the movement still
stepped them while the icons glided.
The separator, a single pixel, would read blurred split evenly between two pixels while it
moves; it stays whole in one pixel most of the way and crosses to the next over the
middle 0.6 of a pixel, easing in and out (`hand_over`): continuous, never a jump, split only briefly.
Stopped mid hand-over (the pointer resting with the strip grown) it would stay split, so
once the strip has not moved for 50 ms it slides onto the nearer whole pixel over a few
frames, and back as soon as the strip moves again (`settle`).

**Magnification (D2).** With `magnification` on, resting the pointer on the strip grows
the icons under it on a bell: a gaussian of sigma 1.1 slots, icons toward
`max-icon-size` (absolute logical px), separators growing 0.4 of that. Each slot grows by the
bell's AREA over it, on a strip where a separator counts 0.4 of its length (`geometry::growth`):
the areas add up to the same wherever the pointer is, so the dock keeps one length while the
pointer travels along it and only shrinks toward its ends. Sampled at each slot's middle, the
bell lost what the separator under it did not grow, and the dock shrank and grew again there. The surface is an
**envelope** laid out once per configure (`geometry::envelope`): headroom across the
dock (at most a third of the output) and slack at both ends of the main axis, so a grown
icon never needs a new surface size; the exclusive zone stays the rest capsule's. Input is
ONE band (`Layout::input`): at rest the glass, out to the screen edge, so the envelope's
empty room passes clicks through; once an icon has grown out of the glass, the surface's
whole headroom. It was the glass plus each icon's square, and then the tallest icon's
height: between two icons the bell's peak dips, so either way a pointer travelling
sideways near the top of an icon left the dock and the magnification collapsed (#1127,
measured). In that band a press counts only from an icon's own far side to the edge
(`Layout::hit`): above a lower neighbour it keeps the magnification, it presses nothing.
Beside the resting glass there is a **reach**,
at its height, three sigmas long (where the bell is down to about 1 %): there the pointer
coming in from a side already grows the end icons, as on the TS dock (which took the
pointer 250 px past each end). A press there does nothing; only the glass opens the dock
menu. The strip stays **centred** where it rests and grows the same on both sides,
whichever side the pointer comes from, as on the TS dock (owner, 2026-11-01). It was
anchored at the pointer until then: it grew only away from it, followed the pointer out
by a side and jumped back to the middle once the magnification eased out. Centred, the
item under the pointer still stays under it (the bell grows it more than its neighbours
push it), which the unit tests check at both ends and in the middle. Presence eases in on entry and out on leave on
the TS dock's spring (`spring.rs`: stiffness 320, damping 38, from rest, no overshoot;
snapped under reduced motion) at the TS dock's speed, 2.4× wall time (`SIM_SPEED`, so
mostly there in 125 ms), its clock started with the change and a frame advancing at most
1/25 s of it (`MAX_DT`). At the nested session's 25–30 frames a second that cap slows it
about threefold, as it would the TS dock; at 144 Hz it never bites. The 60 ms exponential it replaced started at full speed,
and its first step was measured from the last settled frame, so it landed at once
(owner, 2026-11-01); the reader's bounds follow what is drawn, throttled to
100 ms while moving and exact once settled. Targets published to Hyalo stay the rest
rects.

While a menu or the chooser is open the strip stays grown as it was, though the pointer has
gone to the popup (`pointer_left`): shrunk under it, the icon left its popup hanging where the
grown one had reached. One opened before its icon was done growing follows it (`reshape`).

Closing a menu or chooser reconciles presence with
`Window::root_pointer_position()` **before** retiring the popup. Modal input
filtering can hide the parent's motion/leave events while the transport still
tracks focus. Outside uses the same pointer-leave cleanup (presence, auto-hide,
hover, tooltip and pending presses); over the root keeps magnification at the
fresh root-local position. Never treat a destroyed popup's local position as
the dock's, and never wait for another enter/leave or add a timer (#1030).

**Auto-hide (D2).** With `auto-hide` on the dock reserves nothing (exclusive zone 0)
and slides out past its screen edge once the pointer has been gone `hide-delay` ms
(`autohide.rs`). It slides as the TS dock did, by the layer's margin on its anchored
edge (0 in place, negative on the way out), eased with an 80 ms time constant (snapped
under reduced motion), so the surface and its layout never change for it. A slide is
timed from the tick that finds it started, never from the loop's last wake: the idle loop
sleeps up to a minute, and measured from there the first step was the whole way, so the
dock appeared at once (#1127). Once out, its input region is only a 2 px strip
along the screen edge, as long as the glass: the pointer pressed against that edge
brings it back. An open menu, the chooser or the keyboard (Shell1 `focus:dock`) keeps
it out until they let go, and the delay starts again from then. Turning the
preference off brings it back. A fullscreen window hides it either way.

**Resize (D2).** A separator is the dock's size adjuster (`resize.rs`). Pressed and
dragged away from the screen edge or toward it, it changes the `icon-size` preference
one logical pixel for one, within Config1's 32..96, measured from the anchored edge so
the surface resizing under the pointer does not feed back. The dock shows only what
Config1 committed: the hub keeps one Apply in flight and the latest value waiting,
dropping the ones in between. Escape or another button mid-drag asks for the size the
gesture started from, through the same Apply. The fit's shrink never writes the
preference. For the keyboard and readers the separator takes the roving focus (the
focus never starts on one); there the arrow away from the edge grows the icons by 8 px
and the arrow toward it shrinks them, and a reader's `SetValue` is clamped and sent the
same way. No resize cursor yet: the toolkit has no cursor shapes.

A menu or the chooser belongs to the item it opened over (`Host::hold_for`, VIEW.md §34):
a reader hears that item expanded and the popup's rows under it, and a popup opened from
the keyboard gives the focus back to its item when it closes. The menu opened on the dock's
empty part belongs to no item and is heard under the dock's window.

**Folders and files (D3).** Pinned folders and files share the right-hand section with
minimized windows and Trash (#1026). They follow minimized windows and stay beside
Trash, with no separator inside that group. The stored layout is one list; `model.rs` puts
each kind in its section and keeps its order. A click opens a folder with the folder app
(`OpenDirectory`) and a file with the default app for its type (`OpenFile`); their art is
the theme's icon for them, by layout key (`GetLayoutIcon`: a special folder's own icon, a
file's content type).

**Drops (D3).** Files and folders dragged from a file manager (`text/uri-list`, local
`file:` URIs only, at most 128) are taken by the strip (`drops.rs`). From the separator
after the last app, running app or minimized window on, a slot opens among the folders and files
where they would land, and the drop pins them there (`insert-folder`/`insert-file`, one after
another, each against the revision the previous one made). Over an app with a real Exec file field
(`SupportsFileDrop`) whose `MimeTypes` accept EVERY dragged type, the whole of
its icon opens them with it (Launch, `open` mode) and is highlighted while the
drop is accepted. GIO matches aliases, parent types and wildcards; directories
are `inode/directory`, and scheme-handler declarations never admit local files.
Applications1 rechecks types on open admission, including D-Bus Open, while
`SupportsOpen` retains its separate general activation meaning. Never half an icon for the slot, as a
pin being moved has: a file over an app is the app's to open (owner). The launch carries
an activation token made with the drop's serial, so the app comes to the front; Hyalo
honours it for the drop's target, once, shortly after the drop (`activation.rs`). Anywhere else the drag is refused,
and the pointer shows it. Both pin and open negotiate Wayland Copy: the wire has
no Link (GTK maps GDK Link to Copy). The optional `nidara-drag-feedback-v1`
intent makes pinning show Alias (link arrow), opening Copy ("+"), and a refused
slot the plain arrow. The SDK sends the root surface and this visit's drag-enter
serial; Hyalo rejects foreign/stale feedback and clears it on leave/drop/cancel.
Without that optional protocol, pinning safely keeps Copy/"+". See hyalo.md,
"The cursor through a drag is Hyalo's". Until 2026-11-04 the
"+" the file manager set as the drag began stayed over the whole dock, and after the drop.
A pinning drop's slot stays open after the drop until the service's view has one more pin
in that section (`drops::landed`, at most `reorder::HOLD`): closing it at once and opening it
again when the pin arrives read as a flicker.
The offer is pre-read once during hover, capped at 1 MiB/2 s by nk-wayland;
Drop reuses those bytes and finishes once. The whole local URI list (at most
128/256 KiB) is validated or refused, never filtered/truncated into a partial
request. A single process-wide worker classifies actual GIO types outside the
UI loop, with one queued offer and a 2 s query deadline. Until complete, no
pin/open action is offered. A departed offer drops its result receiver; neither
late bytes nor a late classification can accept its replacement.
Nothing is launched or written while hovering. An app dragged from Apps
(`application/x-nidara-app`, `nidara_shell_ipc::drag`: its DesktopId and generation) opens a
pin's slot among the pins and is pinned there through EditLayout, once the dock finds the id
in its own catalogue; the MIME data grants nothing by itself.

**Reorder (D3).** A long press (`reorder::LONG_PRESS`, 400 ms within `SLOP` 6 px) picks
up a pin, or a running app that is not pinned (`reorder.rs`). A folder or file moves only
among the folders and files (`reorder::section`), an app pin among pinned or running apps. The picked icon leaves the
strip for a layer of its own (nk-wayland `create_layer`, an empty input region so the strip
keeps the pointer), follows the pointer, and the others slide to make room where it would
land (`reslot`: each slides from where it was drawn on the magnification's spring, which
starts slowly — the 60 ms exponential before it started at full speed and read as a jump;
the strip is laid out again on every order change, or a pin beside a separator that moved
is drawn in the separator's 1 px slot). Where it would land is how many of the other pins have their centre
behind the pointer, on the strip as drawn (`reorder::aim`): its own open slot sits between
them, so the answer holds while the pointer stays in it, and past the last pin's centre it
is the end of the section. A running app is over the pinned section up to half a slot past
the last pin, as wide as that pin is drawn (magnified, it is wider than at rest). Until
2026-11-02 it was the nearest centre, and a running app could never be pinned after the
last pin (owner). Dropped:

- **on the pinned section**, a pin moves there (`EditLayout move`, before the pin that
  follows it), and a running app is pinned there (`insert-app` with that `BeforeKey`). The
  dropped order is held over the service's views until it has it (`reorder::hold`, at most
  `HOLD` 2 s), so nothing jumps back meanwhile;
- **among running apps**, an app pin is removed with `EditLayout remove`. Its live
  group keeps its windows at the dropped position; the hub changes the shared session
  running order, so all docks agree and later focus updates cannot undo it. A pin with
  no windows disappears. The local preview leaves the pinned group and opens the
  running slot before the drop; it is held until acknowledgement or `HOLD` expires.
  A default-directory pin lands under its resolved app's group key. Folders/files
  dropped over apps return without an edit;
- **off the strip**, past `OUT` (¾ of an icon) away from the screen edge, a pin is
  unpinned (`remove`). "Remove" is shown over the icon while a drop would do it (owner,
  2026-11-02: clearer than the faint icon that came before). A running app keeps its
  windows: its icon waits in the air until the service's view has its running slot, then
  slides there (`Landing`). Any other pin goes up in a puff where it was let go (`Poof`,
  0.3 s; none with reduced motion);
- **on the Trash**, a pin is unpinned the same way, with "Remove from Dock" over the Trash:
  it only leaves the dock, the app is not uninstalled;
- **anywhere else**, or with Escape or another button, it goes back with no edit.

If the floating icon's layer cannot be prepared or moved, the dock cancels the
gesture, retires the layer and restores the original order.

When a local `held`/`gone`/`dropped` hold expires without a service update, use
`reslot` too: presentation, resting layout, magnification and slides must agree on
one slot list. Restoring a suppressed pin adds a slot; closing a drop preview removes
one. `present` + `reshape` alone leaves stale geometry and caused #1024's dock-thread
panic. Drawing skips missing geometry defensively, including counts, dots and separators;
that guard does not replace relayout.

Changes that come from the service (a pin or unpin from a menu, a new window) glide too:
`drain` slides every item from where it was drawn (`glide`), the surface's recentring
included.

**The Dock page (D2).** The native Settings draws `dock` from its manifest page alone
(`routing::MANIFEST`, beside `appearance`): position, icon size, magnification and its
maximum, indicators, auto-hide and its delay, all Config1 keys. The maximum is
insensitive while magnification is off and the delay while auto-hide is off. The dock
menu's "Dock Settings…" opens it. The private check drives it when given
`NK_SETTINGS_BIN` (with a stand-in for the portal's Settings on the private bus): every
row is there, the delay is insensitive, the page's auto-hide switch hides the dock and
makes the delay sensitive, and switching it off brings the dock back.

**Pointers.** The tooltip, the menus and the chooser point at their item, as the TS
kit's glass bubble does (`nk::bubble`, `toolkit/crates/nk-view/src/bubble.rs`, after
glass-bubble.ts `bubbleGeometry`: 16 × 8, tip radius 4, base radius 8). Each opens 8 px
larger toward its item; once Hyalo has placed it, the pointer goes on the side that faces
the item (Hyalo may have flipped it) and slides to the item's centre (Hyalo may have slid
it), never into the corner arcs. Hyalo draws body and pointer as one glass
(`Pane::pointer`, `add_shape_pointed`). A menu is the kit's (`nk::PopupMenu`, VIEW.md §19),
which lays its rows out in the body; the chooser's tiles are painted for the body alone and
copied beside the pointer's room. Their input and accessible bounds move by the same offset. Without compositor glass the opaque fallback has
no pointer (D5).

**Tooltip (D2).** Hovering an item names it with the Kit's tooltip (`nk::Tooltip`,
VIEW.md §27; `tooltip.rs` only remembers which item it names), **pointing** (owner,
2026-12-06: the pointer says which of the row's alike icons it names), on a **passive** popup: no
grab, an empty input region (the pointer passes through it), no motion of its own (Hyalo shows and
hides such a popup at once: forming over 220 ms, it was seen settling from where its icon had
been), opened only while no menu is up, closed by any press. Its look and its timing are the
Kit's tokens (`toolkit/tokens/tooltip.json`: 500 ms at rest). Moving to a neighbour while
one is shown, or just after it closed (the tokens' grace), switches at once (warm), and the
tooltip keeps a fixed gap over the grown icon (popups anchor from the screen edge to
`POPUP_GAP` past the icon or the capsule, whichever reaches further), following it frame by frame as magnification moves it (the strip grows
centred, so the icon under a still pointer shifts). Every popup (tooltip, menu, chooser)
anchors on an even span centred on the icon's rounded centre and has an even size across
it: the compositor halves both in whole pixels, and the floor and ceil of the icon's ends
put popups up to a pixel and a half to its left. Icon art that is not centred in its own
square (Papirus' Trash sits 1.6 % right) still reads off-centre. When the compositor dismisses it the dock retires the
popup at once, or the next menu would find a stale parent.

Fit (contract §8): with L the allowed main-axis length (output minus 2 × gap, and for a
side dock minus the top-bar reservation), use the largest `0 < s <= 1` with `W(s) <= L`
applied to every icon, gap, padding, separator, minimized slot and Trash. No minimum
size, no scrolling, no dropped items. Until a Rust bar exists, the top reservation is
ONE provisional value held by the hub (the TS bar's `BAR_H` = 36, its exclusive zone,
which already includes its own top margin), replaced by the real reservation later. It
is never inferred from a layer's height, the 4 px gap is not added twice, and it is not
subtracted again when the configured size already left it out. Checked with corners at
scales 1, 1.25 and 2.

Position changes go through `set_shell_surface_placement` on the same surface (T1); no
recreation. The input region is the band described under magnification.

## 6. Actions

- **Launch.** Applications1 `Launch(epoch, id, generation, {Mode: activate, ActivationToken,
  RequestId})` with a token from the click's real serial (`request_activation_token`).
  The answer is admission only, never focus or a ready window. Until A2 advertises
  `launch`, a click on an app with no windows
  reports the launch as unavailable (a visible, accessible state) and does nothing
  else: there is no fallback through Exec, uwsm, gtk-launch or the TS shell (Codex,
  Palomar #959 #739). Tests use a fake Applications1 on a private bus.
- **Focus, minimize, restore.** Hyalo `do focus-window ID` and `do minimize ID`,
  re-reading the window first so a reused ID is never acted on. A restore is
  `focus-window` too, which brings a minimized window back AND focuses it; `unminimize`
  alone leaves the focus where it was (owner: a restored window must take it). The
  rules of contract §8 "Clicks": one visible window → focus, or minimize if focused;
  only minimized → restore the most recently minimized; two or more visible → focus the
  most recently focused (the chooser is D2).
- **Minimize targets.** `minimize_targets(output, "nidara-dock", {id: rect})` from the
  slots as drawn (magnified, `shown`), in layer-local logical coordinates, sent again
  whenever magnification moves them, through one thread that sends only the newest
  (`hub::send_targets`, so an older list never lands after a newer one). Hyalo moves a
  window already on its way along with its slot. Until 2026-11-04 they were the slots at
  rest: a window minimized by a click on its app's icon, the pointer magnifying the strip,
  flew to whatever icon had been pushed over that place (the last pin, often). Every dock shows every app, so the
  HUB picks one dock per window (its current output's, else a fixed remaining one) and
  only that dock publishes it; docks never overwrite each other's targets.
- **Folders.** Applications1 `OpenDirectory` (A2, `open-directory`), local directories only.
- **Trash.** Its slot is always there. Opening it is `Launch` of the DefaultDirectoryApp
  with `Mode: open` and `Uris: [trash:///]`, which A2 accepts only when that handler
  takes URIs/inode-directory; otherwise the slot says it cannot open (A2 closes this in
  the contract, #741). Never the physical Trash/files folder, never xdg-open.
  Full/empty comes from GIO's `trash:///` item count (every volume, gvfs); without gvfs, the
  home Trash alone, which the accessible description calls partial; unknown is said too.
  Its art is the icon theme's, both looks fetched up front (Applications1 `GetTrashIcon`),
  so filling or emptying swaps it at once; Nidara's `nd-user-trash` on a faint tile only when
  the theme has none. Emptying is D2 (it needs the menu).

## 7. Keyboard and accessibility

One roving focus with a visible ring; arrows along the axis, Tab/Shift+Tab wrap,
Enter/Space act, Escape leaves. `nk-a11y` exposes the dock as a toolbar of buttons with
name, state (running, minimized, launch unavailable) and the same action dispatch as a
click. `Super+Ctrl+D` reaches it through `Shell1` `focus:dock`, the typed contract of
`crates/nidara-shell-ipc` (IPC B, merged in #978).

As built:
- The focus is drawn as an ink ring just outside the icon (the dark skin's white), not the
  accent. The dock takes the keyboard (layer-shell `exclusive`) only on a focus request and
  gives it back on Escape, after acting, or when the compositor moves the focus away. A
  click never takes it from the app.
- This process serves Shell1 (`shell1.rs`) on a connection of its own: capabilities
  `focus:dock` only; `FocusSurface("dock")` goes to the focused window's output's dock,
  Unavailable while locked or with no dock, `bar` Unavailable, anything else Invalid; the
  other members answer Unavailable, never a silent no-op. GetState is the hub's lock with
  no surfaces and no island; StateChanged follows the lock. Both are the common
  Read/OpenSurface policy, open to any caller. When the name is taken (the TS shell owns
  `org.nidara.Shell` in its session) the dock runs without it. In the preview both start at
  once and either may get there first, so the dock asks with AllowReplacement and the TS
  shell with REPLACE: the name always ends with the TS shell, which `nidara-ipc`, the
  portal's consent and the screen-share chooser need. Without that, a lost race left
  `nidara-ipc` answering UnknownInterface for the whole session.
- Hyalo gives an `exclusive` top/overlay layer the keyboard at once and keeps it there
  (as sway, KDE and niri do), so the dock gives it back itself: Escape, acting, losing
  the focus, or the focused window changing under it (a click on another window).
- The tree (built by the kit from the strip's `nk::ControlArea` controls, published
  through `nk::Host`, #1296 step 3b): a `Window` named Dock, one `Button` per item in drawn order
  (separators as a `Slider` named Icon size, the size adjuster: its value is the
  committed size in px, `SetValue` asks Config1 for a new one), the state in the description (running, minimized window,
  has minimized windows, not installed, cannot be opened now), disabled when a click
  would do nothing, the roving focus as `focused`. Activate does what a click does, with
  no activation token (there is no input event behind it). The roving focus is the kit's
  focus on that control, and Enter is answered by it (a disabled item does nothing).
  Requests made against an older tree are dropped. The dock uses the shared settings-data translation catalogue.
- The skin stays dark whatever the system mode (owner's decision). Reduce transparency
  (`org.nidara.appearance`) picks the tokens' solid variant.
- Once the dock has a valid look, menu opening can use it while the kit's reader
  refreshes the portal. The dock applies the new look between popups.

### Popup regression probe (#1040)

`check-dock-popup-headless.sh` runs the full check's shared popup-presence
assertions with the bar present. An outside click must land on blank space:
`(10,10)` opens the bar's System menu, whose grab correctly blocks dock motion.
See [POPUP-REENTRY.md](POPUP-REENTRY.md) for the diagnosis, history and nightly-only
CI proposal. `NK_DOCK_POINTER_TRACE=1` records client Wayland events on failure.

## 8. Evidence for D1

- Unit tests: matching, sections, ordering, fit scale, view diffing, Applications1
  hydration with queued signals (fake), click rules.
- A nested check (`apps/shell/check-dock-headless.sh`, the T1 harness): private Hyalo
  + private sessiond `--applications` + fake desktop files; the dock surface persists
  across bottom/left/right, follows output hotplug, reads back windows, publishes target
  rectangles inside its slots, and libatspi walks every item. It also requires the Trash's
  theme art (both looks) and its fill (a file trashed in the private session), and a
  minimized window's picture. Other output scales: pass a Hyalo config with
  `[outputs.winit] scale = 1.25` (or 2) as `NK_HARNESS_HYALO_CONFIG`; 1, 1.25 and 2 pass. D2's steps
  pass at all three too (2026-11-01); at scale 2 the nested output is only 636×344
  logical, so magnification grows a 64 px icon to 85 rather than 121, as the envelope's
  bounds say, and the check asks only that it grows.
- A private nested session (`scripts/dev/rust-session.sh --applications nidara-shell`)
  for the owner to look at. Not the daily session, no install, no sudo.

### Focused section/drag evidence (#1026)

Run `NK_DOCK_SECTIONS_ONLY=1 apps/shell/check-dock-headless.sh` with
`NK_DOCK_BIN` pointing to the compiled shell and `NK_SESSIOND_BIN` to sessiond.
This uses the same private Cage/Hyalo harness, never the installed session. It
drags the only running app into pins, a live pin back among running apps, and a
pin without windows into running. It reads back the stored layout and AT-SPI
order, checks no adjacent/end separators during the drag, and keeps screenshots
and a JSON report in `NK_HARNESS_LOG`. The ordinary D1/D2 checker remains unchanged
when the variable is absent.

Local software rendering and unit spring checks do not establish the owner's
visual acceptance at the physical display's refresh rate. That remains a live
Rust-only check; do not silently switch back to the TS shell for it.

### Private file-drop check (#1031)

`check-drops-headless.sh` uses the existing private Cage/Hyalo harness and real
Nautilus. Set `HYALO_BIN`, `NK_DOCK_BIN` and `NK_SESSIOND_BIN` to this branch's
builds. It checks folder refusals over PDF/scheme-only apps, accepted PDF
handoff through a private D-Bus receiver, one URI pre-read per offer, Pin/Alias
versus Open/Copy, refused/finished cursors and a reference to the original
folder with unchanged source data. Its fixture catalogue and settings never
reach the installed session. Physical-session Nautilus visual acceptance is
still the owner's check, not a conclusion from this harness.
