# The Rust Control Center, B2.1–B2.3 (#959)

**Status: B2.1 built, 2026-11-03.** The owner approved it in Claude's chat ("Yes, start
B2.1"). Like the bar (`BAR.md`), it runs with `--bar`. The early B2.4 switch
(#1017, owner 2026-11-05) activates it in Hyalo: see `SESSION.md`.
B2.2 is implemented by #1015; B2.3 is implemented by #1016 (private validation below).
Physical-session acceptance remains separate. Activation does not imply their completion.

| Step | What |
|---|---|
| **B2.1** (this) | the panel, the grid read from GSettings, the ten default tiles working, opened from the bar's Control Center button |
| **B2.2** (#1015) | same-surface detail panels, native Wi-Fi secrets, output/player choice, screenshot and owned recording |
| B2.3 (#1016) | edit mode (sizes, moves, add/remove), battery, clipboard, CPU/memory, Ethernet and VPN |
| B2.4 | early switch (#1017), without waiting for B2.2/B2.3 |

🔑 Owner rules for what comes next (2026-11-03): **right click changes a tile's size only in
edit mode** (the TS gets this wrong); outside edit mode a tile's menu offers only its own
things (its detail, its panel, its control), never editing.

## What opens it

The bar's Control Center button, and Super+C (`nidara-ipc toggleCC keyboard`). The
shortcut reaches the shell as Shell1 `ToggleSurface("cc")` (capability `surface:cc`).
The hub numbers each request and names the bar on the focused window's output
(`BarFrame::cc_toggle`); that bar opens or closes its own panel when it sees a number it
has not acted on, and one started later never replays an old request. Opened from the
keyboard, the panel holds the keyboard while it is open (Tab reaches its controls,
Escape closes it); opened by the pointer, the bar keeps the on-demand keyboard.

## Where it lives

| File | What |
|---|---|
| `cclayout.rs` | Pure and unit-tested: the registry, `DEFAULT_LAYOUT`, membership, and the layout (DEFAULT = flow-packed; PERSONAL = the stored cells, clashes moved to the first free cell). Moves, resizing, gravity, lift and membership edits share these pure rules |
| `cc.rs` | The panel: placement, glass, reader nodes, coalesced writes; the grid's view on nk-view |
| `ccdetail.rs` | Detail rows, stable identities and typed actions; its view, made of the kit's rows |
| `ccedit.rs` | View-local edit mode, preview, gallery, keyboard and named reader actions |
| `ccaux.rs` | Mapped-only resources, bounded clipboard helpers and visible image previews |
| `ccdata.rs` | Audio/Media object snapshots from the status workers |
| `prompts.rs`, `prompts/`, `ccauth.rs` | Session Network1 and Bluetooth1 prompt registrations, shared layer and allowlisted Wi-Fi fields |
| `capture.rs` | Screenshot jobs and one recorder shared across outputs |
| `status.rs` | The tiles' sources beside the bar's widgets (below) |
| `prefs.rs` | `watch_cc`: dark mode, Night Light, the layout keys |

## On the bar's surface

The panel is a piece of the bar's own surface (rule #708): while it is open the surface
grows down to the panel and its shadow's room, never further (`Bar::reach`,
`set_shell_surface_placement`, anchor and exclusive zone unchanged). A widget's own panel (volume, Wi-Fi, battery) is not:
it floats on a layer of the bar's surface (`Host::float`), so the bar stays its strip while one is
open, and the layer takes that panel's pointer. Its input region is the glass;
a press outside the panel ends the focus grab, which closes it, or Escape does. The editor
and a compositor without the grab still take the whole output.
A press on a bar item closes it and clicks the item. A frame that hides the bar closes it.

It hangs 8 below the bar's glass, its right edge flush with the right capsule's.
Grid: 4 columns × up to 8 rows of 76 with gaps of 20; padding 16.
Shapes: a 1×1 a circle, a 2×1 or 1×2 a capsule, a 2×2 corner 38 (half a cell), and the
4×1 the dock's shape, corner 24 — never a capsule. Every corner is the desktop's one
continuous corner, drawn by Hyalo (and by `nk-render` in the fallback).

## Glass

The material carries more than one kind of pane now (`nk-wayland` `Material`):

- `groups` — further panes, each group with its own tone and shadow. The bar's capsules
  are the first group; each tile is its own group in the `controlCenter` piece's tone.
- `veils` — the variant's `veil` (`glass.json`, now exported; null with reduce
  transparency) over the tiles' bounding box, inset by its `inset`.
- `states` — Hyalo-drawn washes (commandment 12): an active 1×1 tile white, a badge's
  rest and "on", the hover, the press. They are the grid view's frame (below): region ids
  from 200000, the fade and the washes from the exported tokens, eight per tile at most.

## The grid on nk-view (#1048, step 3)

Outside edit mode the grid is an nk-view view (`VIEW.md` §12.4): `cc.rs` builds a pane per
tile in its size's corner on its cells, and nk-view lays it out and owns hover, press,
focus, keys and the washes. The controls are keyed by what they do: `t:` the whole tile (a
toggle), `d:` its detail, `b:` a capsule's badge, `s:` a slider, `m:` the player's
buttons. A 1×1 toggle with a detail carries that detail as a keys-only control, so the
pointer toggles and Tab and readers still reach the detail.

- **Buttons act on release** over themselves; a press that leaves does nothing. A slider
  acts on its press and on every move, and shows where it was let go until the service's
  value is laid out.
- **The editor's panel places the grid**: its scroll region (step 4, below) says where
  the grid's top is, so the grid view lays panes where they are (`set_slides(false)`) and
  the pointer outside the viewport leaves the grid, unless it holds a slider.
- **Tab** follows the readers' order: the Edit button, then each tile's primary control,
  its player buttons, then its Details entry.
- **Back** from a detail focuses the tile that opened it; its ring shows only when a key
  went back (Escape, or the Back row pressed with the keyboard), never after the pointer.
- **The surface paints nothing of a tile.** The battery is `nk::BatteryIcon`, the processor and
  memory rings `nk::LevelRing`, the cover the tile's own picture (`COVER`, supplied with
  `Glyphs::set_pictures` by `Cc::supply_cover`), a slider's value `nk::shell::SliderTile`'s. The
  bar lays the grid again as a held slider moves, so the value beside it follows.
- **Edit mode's pointer** asks the view what is under it (`ViewState::control_at`).
- The reader tree is still built by hand with the same ids and names; its bounds and
  focus come from the view.

## Tiles and their sources

| Tile | Reads | Writes |
|---|---|---|
| Wi-Fi | Network1 snapshot, current/saved networks and radio | SetWifiEnabled, Scan, ConnectDefault, Activate, Disconnect, secrets replies |
| Bluetooth | Bluetooth1 `Snapshot` (first adapter) | `SetPowered`, paired-device `Connect` / `Disconnect` |
| Brightness | DisplayBrightness1 `GetState` (logind's device first) | `SetBrightness` |
| Volume | Audio1 (the bar's) | `SetDefaultOutput`, per-node `SetVolume` / `SetMuted` |
| Media | Media1 `Selected` → its player's title, artists, status, cover | `SetSelection`, selected transport and track-revision seek |
| Dark mode, Night Light | GSettings | Config1 `Apply` |
| Focus | GSettings DND | the key |
| Screenshot, Recording | owned capture state and recording preferences | area.rs / grim / wl-copy, one owned wf-recorder |

Writes run on one worker thread; a slider sends only its latest value. Covers are decoded
by their bytes, not their name: Media1 caches them as `.img`.

The bold text weight falls back to regular where the font has no bold (the harness's), since
synthetic emboldening panics in the text stack.

## Evidence

`check-bar-headless.sh` opens the panel from the bar's button, checks the tiles in the
reader tree, toggles Focus there and sees the GSettings key and the tile's checked state
follow, then closes it with a click outside and sees the surface shrink back to 48.
Shots: `cc.png`, `cc-focus-on.png`.

What it cannot cover: media, brightness, audio and Bluetooth have no service in the harness;
their reading is unit-tested and their D-Bus signatures were checked against the live bus
where it serves them.

## B2.2 details (#1015)

The body/right click of a tile with a detail opens it on this same surface. Its
quick toggle/slider/player controls keep their action; reader nodes expose a
separate Details entry where needed. Outside edit mode no edit menu is added.
Back or Escape returns to the grid; a click outside closes the whole CC. Tab and
Up/Down navigate (in a time field Up/Down turn the hour or the minute, and digits type
it), Enter/Space activate, Left/Right step a slider (Night Light's temperature by 100),
sliders accept SetValue. Lists fit the output and scroll;
offscreen rows remain in the reader tree and Focus reveals them.

A bar widget's capsule never opens the Control Center (#1305): it opens its own panel,
`bar_panel.rs` (`BAR.md`). Wi-Fi's and battery's hold this same page (`Detail::alone`: no
back button) on their own glass under their capsule, as TS's `buildBarExpanded` did.

The page is an nk-view view (`VIEW.md`, #1048): `ccdetail.rs` keeps the model
(rows, identities, typed actions, the secret form) and nk-view lays it out and
owns hover, press, focus, keys, the held slider and the scroll. A row acts on
release over itself, as every nk-view control does; a slider reports while
dragged and on release, and its thumb stays where it was let go until the
service's value arrives.

Every page is the kit's pieces (#1430), laid by `Detail::tree` in one shape:

- **The title's line** stays while the rest scrolls: a round back button in the panel's own
  face (`Button::surface`, as a tile's badge), the page's name, and the page's master switch
  at its end (`Place::Title`: Wi-Fi, Bluetooth, Ethernet, Night Light). The switch is never
  repeated below. On the bar's own panel it is the same line without the back button.
- **Lines lie on the glass**, never in cards; `Row::ruled` draws a separator before one.
- **What a line does is a button at its end**, saying so (`Row::verb`: Connect, Disconnect, Set
  as default); the line itself answers nothing and says how the thing stands under its name.
  Further controls of a line are rows of their own at `Place::End` (mute, a player's source).
- `Place::Tool` rows stand side by side: a player's transport, a page's last buttons, whose
  main one is `ButtonAppearance::Default`.
- A setting ends in a switch, a time in an `nk::TimeField`, a fact in its value; a level is an
  `nk::SliderEnd` as wide as the line; the modes of a capture are one
  `nk::SegmentedControl`, under the first mode's key. `Action::Fold` unfolds a part of the
  page in place (`nk::Expander`): a network's details, the other networks, the players.

Per page: Wi-Fi lists the network it is on with its details folded, the known ones, then the
others folded (unfolded when nothing stands above them), and opens Settings' page last;
opening it asks for a scan (`on_open`). Media is the large tile's player: cover, track and
artist, the source at their end, the position with its times and the transport. Media's
position and a recording's clock are built again every second while they run
(`Detail::running`).

Readers hear the kit's own nodes (`HostView::semantics`), as on the grid: a line's button is
described by its line. Each page opened takes ids of its own (`Cc::view_ids`), since an id a
reader knows keeps its role and an update that breaks that is discarded whole.

A switch and a toggle tile (Ethernet, Bluetooth, Night Light, Appearance, Focus) show
what they were last asked for, and their next click asks for the opposite of it, until
the service reports that state, a write fails or six seconds pass; then they show what
the service says. A click is never decided from a snapshot alone: one that had not
caught up asked for the same thing again (#1074).

Wi-Fi retains the current AP, otherwise the strongest AP for each raw SSID,
including saved hidden profiles. It joins supported existing profiles and ordinary
networks, and disconnects the current one. New enterprise/hidden profile editing is
not invented here. Bluetooth reconnects paired devices, as the TS detail does;
pairing/forgetting is a Settings responsibility. Volume selects an output and
provides capability-gated device/application volume and mute. Media offers Auto,
player selection, transport, and seek with the actual player/track revision. Night
Light includes temperature and schedule times; its master switch stays usable while
the schedule is on, since the schedule acts only when it crosses a boundary and a
change by hand lasts until the next one (#957). Brightness has a detail slider at 1×1. Focus and Appearance
have no TS detail and remain quick toggles.

Object lists/actions pin the unique service owner that supplied them; network and
Bluetooth row identities also include the snapshot epoch. A replacement's same
path never becomes an old row's target. Requests against retired node identities
are dropped. Seek identity includes the track revision. Backend values remain
authoritative, with only a held slider following the pointer. Writes coalesce by
owner/destination/key; a long Connect has its own bounded lane so Disconnect and
secret replies remain usable. Errors are visible in the view that issued them,
never a subsequently opened detail.

### Session prompts

The Rust shell registers once per service owner for Network1 secrets and Bluetooth1
consent, independently of the Control Center and Settings. Each connection subscribes
before registration and is renewed on service replacement. Replies target the unique
owner and request ID (plus the Bluetooth epoch). The dialog lane stays separate from
the Connect writer and the compositor's input thread.

One standalone Wayland toplevel displays the first live request. It uses Window and
the kit's PasswordEntry. Wi-Fi metadata chooses allowlisted PSK, WEP or enterprise
secret fields. Bluetooth supports PIN and passkey entry, code confirmation and
display (with progress), connection authorization and incoming file consent.
For incoming files the dialog shows the peer, filename and size or unknown size.

The authenticated shell's `nidara-session-prompt` toplevel is centred by Hyalo and
stacked above fullscreen windows. The close control is compositor-rendered. A
request without a valid Wayland activation token marks the window as demanding
attention and leaves the current keyboard focus in place. Connect and Pair
initiators can route a token for this app-id through the service; a bare request
carries no token. Esc and the close control both cancel the request.

The service withdraws the dialog on its close signal or owner loss. Lock removes
the surface and its input state. If the original request is still pending on
unlock, the shell builds it with empty inputs. Escape or the Cancel button sends
the appropriate service cancellation. Reject sends a negative Bluetooth consent
reply for confirmation, authorization or incoming files. Leaving the Control Center does not affect
registration or a pending request.

Wi-Fi, Bluetooth and polkit prompts use the kit's dark appearance reader.
When the portal refresh fails, the open prompt keeps its appearance and input
while the reader retries.

Run `NK_SESSION_PROMPTS_ONLY=1 apps/shell/check-cc-headless.sh` for the
private-bus prompt check, including Wi-Fi owner replacement and Bluetooth progress.
With an authenticated shell and matching Hyalo, `NK_SESSION_PROMPT_TRUSTED=1`
also asserts that a spontaneous dialog asks for attention above the active
fullscreen window, that focusing it preserves fullscreen, and that lock withdraws it. Set
`NK_SESSION_PROMPT_SETTINGS_BIN` to the native Settings binary to also test
a user-initiated connection taking focus through its activation grant.
Set `NK_SESSION_PROMPT_CC=1` with the trusted prompt check to run only the
Control Center path. It clicks a protected Wi-Fi network and checks that the
dialog takes focus with the activation grant and has its translated title at map.

### Screenshot and recording

Screenshot has no page: its tile closes the panel and opens `area.rs`'s layer, where the area,
the screen or a window is chosen, and Save or Copy. The capture passes literal argv to grim, saves
under the XDG Pictures directory,
and offers PNG explicitly through wl-copy. Temporary files are only owned files and
are removed after copying/failure. File names reserve a new path without clobbering.

Recording's page has its audio, its button, its clock and Stop; what it takes (an area or the
screen) is chosen on the same layer. It reads org.nidara.recording preferences
(format/quality/framerate/hardware/audio-source/save-dir), and owns one wf-recorder
across outputs. Start means a child was spawned; failure/exit remains observable.
Stop sends SIGINT only to that unreaped child; a second Stop kills only that child.
setpriv --pdeathsig INT also ends it if the Rust shell dies. No global pkill.
Helpers have deadlines, drain bounded output and are reaped. Screenshot has a
separate lane, so taking one cannot block recording Stop. A quiet controller sleeps.
Actual codec/frames, audio hardware and physical-display acceptance are distinct.

### Verification

check-bar-headless.sh includes B2.2 by default (NK_CC_DETAILS_CHECK=0 retains the
older baseline). check-cc-headless.sh runs the same path and stops after the CC checks.
The extended private bar harness serves: a stand-in Network1
with a suspended Connect/password exchange, Bluetooth devices, real Media1 observing
private MPRIS players. NK_CC_CAPTURE=1 additionally invokes real screenshot/video
tools on software Hyalo; it requires a wf-recorder compatible with the advertised
DMA-BUF version. Stock wf-recorder 0.6 unconditionally binds v4, while software
winit without an EGL render node advertises v3: that extended recording check
fails at the client bind, not at Start/Stop. Keep that failure visible; do not
change the compositor protocol for the test. Its bus,
settings, user directories and output files are private. Set HYALO_BIN,
NK_DOCK_BIN, NK_SESSIOND_BIN and NK_SETTINGS_DATA to this branch's builds/exports;
export both settings data and tokens. Never compile during a headless check.
cc-details.json and cc-*.png are its evidence; physical/hardware acceptance remains
pending. A private real-D-Bus unit test checks Audio1 types, selection, volume,
mute, removal and owner replacement without using the desktop bus.

Product comparison and explicit gaps are recorded in [B2.2.md](B2.2.md): quick
connection plus password (GNOME), per-device/application audio (KDE), and visible
Stop/capture choices. An enterprise/hidden profile editor and new-device
Bluetooth pairing are not silently approximated by TS.

## Edit mode on nk-view (#1048, step 4)

Edit mode is two nk-view views built by `ccedit.rs` (`VIEW.md` §12.7): the panel, a scroll
region with the grid and the rows to add, the error and Edit/Done; and the size menu, on its
own layer in Hyalo. They are two views of one `nk::Host` (#1296 step 2b): it routes the
pointer to the view under it, to the one pressed while a press lasts, and lifts the menu onto
its layer (`Host::lift`), whose pointer events the bar hands back (`Editor::menu_event`);
nothing translates the pointer by hand. Their keys: `e:done`, `e:t:` a tile, `e:x:` its remove badge, `e:a:` a
row to add, `e:f:x:y` a free cell, `e:z:` a size in the menu and `e:zx` its Remove. The
editor keeps the model (hold, preview, write barrier, named actions); the views place,
hit-test, focus, wash and paint. Edit/Done and the menu's rows act on release over
themselves, as every nk-view control does. Outside edit mode the panel view holds only the
scroll region the grid is laid in and the Edit button. A reader is told of both views by the
kit (`Editor::semantics`), a tile's move, resize and remove as its `reader_action`s.
Outside edit mode Tab goes from Edit through the tiles' controls (`Cc::stops`).

## B2.3 editing and widgets (#1016)

Edit/Done stays below the scrollable grid. Edit shows all eight rows, their empty
slots, removable tile badges and a list of available nonmembers. Escape leaves
edit mode while keeping the CC open and focusing Edit; closing the CC ends edit.
Outside edit, right click opens only a tile's own detail. In edit, it opens all
three size tiers, including an unavailable tier with its refusal reason. Fixed
tiles have no remove action. Child controls are inactive while their tile moves.

A drag preserves its press offset. Preview uses the same pure layout operations
as keyboard/reader actions and performs no settings writes. An equal-footprint
single overlap swaps the other tile to the origin; other direct conflicts move
to the nearest free cell, with priority below, same row, then above. Resize is
anchored and clamped left/up to fit. Shrink/remove lifts only within freed columns,
never sideways or above their top. DEFAULT add/remove repacks without creating
positions; first move/resize personalizes all cells. Hardware absence never edits
membership, stored positions or sizes. A full grid refuses an edit visibly and
through an Alert node. CPU/RAM and missing hardware retain their source semantics.

Tab focuses tiles, Ctrl+arrows moves, Menu/Shift+F10 opens sizes, Delete removes.
AT-SPI declares named Move up/down/left/right, Resize and nonfixed Remove actions.
Editor IDs occupy a separate high range from detail/list rows; only one view owns
focus. A settings write disables further edits until its matching echo or successful
write acknowledgement. Acknowledgement releases the barrier even if another
writer replaced the layout before the echo; the next sync takes the actual state.
Replies from an earlier write serial cannot unlock a later edit.

### Persistence and motion

Both hosts use the existing wire keys: control-center `positions a{s(ii)}` and
`sizes a{ss}` with `WxH`; widgets `placement a{s(bb)}` with `(bar,cc)`. Edits merge
the latest bar flags, including the registry default for an unstored pair.
GSettings `delay/apply` is **per schema**, so it cannot be one transaction across
these two schemas. Remove writes membership first, then geometry; add writes
geometry first, then membership; move/resize applies geometry once. Every
intermediate layout remains valid. Removal with lift can have a valid intermediate
position distinct from both endpoints. Watchers coalesce key notifications; the
editor retains its pending model until the matching echo or the write reply rather
than showing intermediate phases. A successful reply always releases pending,
including when a concurrent writer makes the final echo different.

Hyalo moves both ink and material in synchronized tile layers. The unpublished
layers v1 protocol appends a parent-space clip, fixed to the viewport while the tile
moves, for glass, ink, shadows and input including descendants. Old/new model positions can cross
the viewport edge during a return. Layer identity survives preview retargeting;
no client timer paints glass or drives motion. Both interfaces stay at v1 with no
capability/version gate; Hyalo and the toolkit must be updated together. See
toolkit/CONTRACT.md.

The bar tracks each tile or size-menu layer from the moment it is created. If
setup or layer painting fails, it retires the editor's layers, ends their
settling interval, and draws the editor on the bar for the rest of that edit.
The next edit starts with fresh layers.

### Additional sources

Battery reads Power1's display device, state and known time remaining, using the
bar's custom glyph. Ethernet and VPN consume Network1 snapshots, pin their unique
owner/epoch, and call SetWiredEnabled or Activate/Deactivate with literal typed
arguments. There is no nmcli path. CPU/RAM reads /proc only while the resources tile
is mapped in a grid, and sleeps without a timer while hidden. CPU uses counter
deltas; RAM uses MemAvailable. An unavailable value is shown as unknown.

Clipboard uses literal cliphist list/decode/delete/wipe and wl-copy. Parsing strips
C0 bytes before UTF-8 conversion without truncating at NUL; positively identified
UTF-16 text becomes UTF-8, while image bytes are reoffered unchanged. The list is
bounded to 200 records/2 MiB; decode is bounded to 32 MiB. Each child has a five
second deadline, nonblocking owned pipes, and is killed/reaped on failure. Clipboard
writes have a separate lane from layout/hardware writes. Clear asks for confirmation;
individual rows expose Remove. Only visible image rows request decoded previews,
through one worker with a 32-entry cache, bounded allocation/dimensions and 40px
thumbnails. List revisions retire old rows and previews. A missing cliphist makes
the widget unavailable.

### Verification

`check-cc-edit-headless.sh` extends the private notification harness with real
pointer, keyboard, AT-SPI and GSettings, plus private Network1 and clipboard helper
fixtures. No installed clipboard, desktop bus, preferences or session is used.
Set matching HYALO_BIN, NK_DOCK_BIN, NK_SESSIOND_BIN and exported NK_SETTINGS_DATA.
Never build while it runs. The longer walk is a nightly proposal; no CI job is
added here. Physical display, hardware, Orca and installed-session acceptance
remain separate from this local evidence.

The TS wire check bundles the unchanged CCLayoutManager, WidgetConfig and
configFile readers with declaration-only metadata extracted from the actual TS
widget sources. It compares their read cells and `(bar,cc)` placement against the
Rust writes, without booting the TS shell. This proves wire/read compatibility,
not GTK presentation. `cc_layout_controls.py` compiles four actual source mutations
and requires each to fail the layout tests; contradictory observation controls in
the graphical report additionally check its predicates. They are distinct evidence.

Local acceptance for this cut: 188 shell, 18 AT-SPI, 4 renderer and 14 Hyalo
layer tests; workspace/all-target clippy; 23 English and 10 Spanish graphical
assertion/control pairs;
four discriminating layout source mutations. The B2.2 wrapper currently stops
before CC at dock-check.py:602: GetState also contains `nc` after B3.2, while its
assertion expects only `app-grid`. Reproduced on B2.3 and on the clean B3.2 base
281e88f4 (shell sources identical to main 03bc8fcc). Its harness is unchanged.
All eleven new keys are translated in all twelve catalogs; the existing 124-key
debt in ten catalogs is unchanged. Local evidence is evidence-1016 under the
owner's ChatGPT workspace; physical/Orca acceptance remains pending.

Editing refusals distinguish out-of-grid targets (silent arrow no-op / pointer
rollback) from a genuine capacity refusal (`cc.menu.size-full`). Layout write
errors are translated read-only/changed/save-failed messages; raw diagnostics stay
in the log. AT-SPI stable English action identifiers are independent of their
localized names/descriptions, supplied by each current semantic node.

`cc_edit_locale_check.py` runs a short private Spanish reader walk via
`check-notifications-headless.sh` with `NK_HARNESS_CHECK` selecting that file.
It checks stable English action IDs against localized names/descriptions and the
existing capacity key. The normal edit walk also covers keyboard and pointer
out-of-grid targets; pure tests cover write acknowledgement versus a concurrent
layout change and stale write replies. `Meta::default_in_bar` owns each widget's
bar default alongside its CC default.
