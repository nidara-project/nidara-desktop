# The Rust bar, B1 (#959)

**Status: B1 built, 2026-11-02.** The owner approved B1's scope in Claude's chat ("Yes, start
B1"). The early switch (#1017, owner 2026-11-05) activates it in Hyalo with
`nidara-shell --bar`, together with the dock and implemented panels. See `SESSION.md`
for remaining panels and installation limits.

B1 is the bar's row, one layer along the top of each output, with the TS "B" bar's
measures (owner, 2026-10-06: 36 strip, 32 capsule, one 4 px rhythm, 18 px icons; its text is
the scale's Small, the app's name in Bold and the clock in Medium). Three pieces of glass, declared to Hyalo as the `control` piece of the exported
material (the shell is always dark: white ink). Each is a true capsule, circular ends
(exponent 2), never the dock's squircle (owner, 2026-11-02):

| Group | Items, left to right | A click |
|---|---|---|
| Left | Nidara's mark · the focused app's name, or the desktop's ("Desktop 3") | mark: the system menu; name: the app's menu (`menu::window_menu`: the window's size and place, the desktops it can go to, the app's page in Settings, close, quit). The desktop's name opens nothing. The menu closes when another window takes the focus |
| Centre | the island ("The island"): five workspace dots (active wide, occupied dim, empty faint), or what plays; what else is going on waits beside it as a chip | dots: the desktops' overview, the capsule grows into its strip ("The overview"); music: the player, its own panel under the capsule; a chip: it changes places with the capsule |
| Right | tray icons · focus · battery · Wi-Fi · volume · Control Center · clock | tray: below; focus: Do Not Disturb off; volume: its own panel under the capsule (`bar_panel.rs`: mute, the level, its value), never the Control Center (#1305); battery, Wi-Fi: their own panel too, holding the page TS showed there (the Control Center's page for it, `ccdetail.rs`, with no Back row) on its own glass; it never opens the centre; Control Center: its panel, the only item that opens it (`CC.md`); clock: Notification Center/calendar (`B3.2.md`) |

Left out of B1 (the owner's list): the overflow `»`, editing and reordering, the island's
recording, assistant and battery, the search icon (Prism is not in the Rust shell). The bar keeps the default order and widget placement.

The GLib bar preferences watcher follows `org.nidara.bar` and `org.nidara.widgets`
change signals from any writer (#1177). Turning off `show-app-title` removes its
layout and reader item. `launcher-icon` can use an absolute image path, decoded
by the shared picture workers at the bar's scale. The logo uses Nidara's mark
while the picture is pending or unavailable, including for legacy preset names.
`bar-hidden` filters the tray by keys of the form `tray:<Id>`, using the SNI Id.
Layout retains the Tray1 snapshot indices so pointer and reader actions resolve
against the same items.

## Where it lives

`apps/shell/src/`, in the `nidara-shell` process beside the docks and Apps:

| File | What |
|---|---|
| `barmodel.rs` | Pure and unit-tested: the measures, the dots, the groups' boxes, the title's room, the clock's text by `org.nidara.region` and the locale's date order |
| `bar.rs` | One bar per output on its own thread (`run_layer`, `nidara-bar`, Top, exclusive 36): layout, paint, input region (the glass only: `Host::input_region` and the CC's panel), menus, the reader tree |
| `island.rs` | Pure and unit-tested: what the island shows and which chips wait beside it |
| `bar_row.rs` | The row of capsules as a view of the bar's `nk::Host` (#1296 step 2b): its tree (three panes, each item a kit `Button`), its keys, its pictures and its reader nodes |
| `status.rs` | The widgets' sources (below), each on a watcher thread |
| `tray.rs` | The tray host (below) |
| `hub.rs` | One `BarFrame` per bar: the focused app on that output, the workspaces, hidden (locked, or a fullscreen window there), the widgets' status, the tray |
| `menu.rs` | `system_menu`, `window_menu` and `desktops_menu`, `confirm_menu`, `Command::System`, `Command::Tray` |

`main.rs` starts the bar before the dock on each output, and the widget and tray watchers,
only with `--bar`.

## The row on the kit (#1296 step 2b)

The row is one view of the bar's host (`Takes::Panes`, added first so every panel and banner is
over it). `barmodel.rs` still says where each capsule and item goes (`Bar::layout`, which menus,
panels and tray calls hang from); `bar_row::tree` places a glass `Frame` per capsule at those points
with an `Overlay`, the items in a `Row` with the 4 px rhythm (`Space::S1`), each button the
size of the item's old hover pill (`m::pill`). A test holds the kit's rects to barmodel's.
The view never slides a pane (`bar_row::view`, `set_slides(false)`): a capsule that grows (Do
Not Disturb, Wi-Fi, a tray icon) moves to its new point at once, as before. With slides on, the
items stayed where they were while the glass moved, until the view was ticked.

- **Paint and glass, every view's.** The bar's views, bottom to top, are the row, the Control
  Center, a capsule's own panel, the Notification Center and the banners. The host paints them
  in that order (`Host::paint`) and stacks their glass in the same order (`Host::glass`), so a
  banner's glass lies over a panel's as its content does. Each panel's appearing goes to the
  host every frame (`Host::set_appear`), which moves its paint and its glass alike, and keeps
  a panel drawn while it goes after it was hidden.
- **Input.** The host routes motion, press and release; an item acts on **release**, as every
  kit button does. A press on a capsule's glass between items closes what is open. Right and
  middle clicks and the wheel go to the item the row's view hovers (`Bar::item_hovered`).
- **Paint.** The kit paints glyphs (`Image`), the mark (a glyph the bar adds to the row's own
  `nk::Glyphs`), the launcher's and the tray's pictures (`Image::picture`, supplied each frame
  through `Glyphs::set_pictures`), the title and the clock (`Label`), the battery and the dots
  (painted `Slot`s). The hover is no longer painted: the row's washes are Hyalo's state regions,
  added to the bar's material (commandment 12). The island's button has
  `Wash::None`: the capsule is never lit.
- **Reader.** `bar_row::semantics` hoists each item straight under the bar's root, in the order
  drawn, as the harness reads them (`bar_point('Control Center')`); the panes and rows that
  place them are not published. Ids come from the kit, from 2 up, and the bar maps them back to
  items (`row_items`). The title is the row's one plain label; the island and its
  chips are buttons.

## The island

`island.rs` decides, `bar_row.rs` draws, `bar.rs` tells it what the player does (`Media1`).

- **What it shows.** The desktops' dots are always there. A track that plays takes the capsule from
  them (cover, title of at most 160 px, bars that move) and they wait as a chip. A pause shorter than
  12 s keeps it; a player that goes takes it away at once. While the window in use shows the track
  already (the player's own; for a browser, the page that plays and not another tab:
  `island::in_front`) the dots have the capsule and the music is the chip.
- **A chip pressed** changes places with the capsule and stays until the music starts again after
  having gone. `org.nidara.bar chip-opens-panel` also opens what it stands for, once it is there.
- **The capsule and its chips are one `nk::GlassGroup`** (VIEW.md): they join into one shape and part
  as they change. The group is centred on the output, not the capsule. Its glass is the row view's
  own (`fusion`), since only the view knows where its pieces are on the way; the other two capsules'
  is barmodel's. The input region is taken again on every step of that motion, or a chip is not
  pressed where it lies.
- **While the overview is open** the group keeps only its capsule's room, and the chips come out of it
  when the strip has gone back.
- **The moving bars** step ten times a second, only while they are seen, and stay still with Reduce
  motion. The player's panel is laid out again once a second.

## Sources

Every source is subscribed before its first read; a new owner reads again; no owner shows
nothing and retries, backing off; a failed read is logged once ("the bar shows no …").

| Widget | Source | Shown while | Icon (the TS widget's rule) |
|---|---|---|---|
| Focus | GSettings `org.nidara.notifications do-not-disturb` | Do Not Disturb is on (`defaultBarMode: "active"`) | `nd-notifications-disabled` |
| Battery | Power1 `DisplayDevice` → PowerDevice1 `Present`, `PercentageKnown`, `Percentage`, `State` | a battery is present | drawn: `nd-battery-symbolic` redrawn, filled by charge; green on AC (states 1 and 4), red at 15 % and below |
| Wi-Fi | Network1 `Snapshot`/`Updated` (JSON): the adapter on a network, else the first | there is an adapter | off / acquiring / 0–3 arcs (GNOME's 30/55/80) / the plain fan |
| Volume | Audio1 `DefaultOutput` → AudioNode1 `Volume`, `Muted` | there is a default output | muted at 0 or muted; low < 0.34; medium < 0.67; high |

Focus's click writes the key directly: it is the flag's only home (the TS NotifService's
rule), and the Rust Config1 has no `notifications.*` key.

## Notification banners (B3.1, #1050)

`notifications.rs` owns the bounded stack in the hub; `notification_wire.rs` subscribes
only to fresh events. `banner_view.rs` draws them on this bar's surface with the kit's
`nk::assemblies::NotificationCard` (#1186), one pane per card, with declared glass. The surface grows while
banners are present; only card/bar glass takes input, never the gaps. Its Overlay
level permits banners above fullscreen while the bar row stays hidden. Lock removes
all cards and pending activations. The CC and banners share right-dock avoidance.
Text shaping and glyph failures in the bar's own labels, the banners and the
Control Center's numeric labels are logged and contained at the affected text.
Each paint restores any local clip and opacity before drawing the rest.
See `B3.1.md` for timer/history/action semantics, accessibility and local validation.
No Notification Center, calendar or clock route is added in B3.1.

## The tray

The host side of `session/daemon/src/tray/README.md` (Tray1 v1); read that first.

- It registers as a host with each new daemon owner (`RegisterHost`), then reads
  `GetSnapshot` after every `Changed` or root `PropertiesChanged`. Passive items are left
  out; an item needing attention shows its attention icon.
- **Icons**: a themed name is looked up as GTK would — the interface icon theme
  (`org.gnome.desktop.interface icon-theme`), what it inherits, hicolor, then the item's
  `IconThemePath` and `/usr/share/pixmaps` as plain directories
  (`nk_icons::find_app_icon`). An SVG is drawn at 36 px (18 at scale 2), a PNG decoded as
  it is; a name that resolves to nothing, or no name, takes the item's pixmap
  (`GetIcon`). A `-symbolic` icon is drawn white. All on the watcher's thread, cached per
  item generation and name.
- **Left click**: the window of the item's process comes forward (Hyalo's windows carry
  their pid) — that process's, else one whose process it started, up to eight
  generations. Never the other way up: what started the app may be the terminal it ran
  in. With no such window, `Activate` at the item's global point. An item that is only a
  menu (`ItemIsMenu`) opens its menu instead.
- **Right click**: its menu (`OpenMenu`) in the shell's own popup, the same one the dock's
  menus use; with no readable menu, `ContextMenu`. **Middle**: `SecondaryActivate`.
  **Wheel**: `Scroll`.
- **Menus**: dbusmenu rows as the popup's rows — `_` mnemonics removed, checkmarks and
  radios, disabled rows, separators; a submenu row (`  ›`) opens its level in its parent's
  place (`ReadMenu`), in the same session; a row is clicked with `MenuEvent` and the
  session closed (`CloseMenu`), as it is when the menu closes unchosen. Every call runs on
  a worker; the level it reads comes back to the bar with a wake.
- Not yet: following `MenuChanged` while a menu is open (a stale row's click fails and the
  menu closes), the Ayatana label, the overlay icon, and the overflow.

## Where menus hang

The bar's menus have no pointer (the dock's do): they hang 12 below the strip
(`MENU_TOP`, the TS bar's `PANEL_TOP`), flush with their capsule's outer edge — the
system menu from the left capsule's left edge, the tray's from the right capsule's right
edge (`popup::Request` `pointer: false`, `align_end`).

A widget's own panel (`bar_panel.rs`: volume, Wi-Fi, battery) hangs at the same height with
the same corner, the menus' (`dropdown.menu`, `Panel::radius`), so everything the bar opens
under a capsule is one shape. Only the Control Center's own pages take a tile's corner.

## The switcher

Alt+Tab's panel hangs from the bar's surface too, on a floated layer of its own in the middle of
the output (`switcher.rs`; `references/rust-shell.md` → "The switcher").

## The overview

The middle capsule grown into a panel of the desktops, with the windows' titles under them
(`overview.rs`; `references/rust-shell.md` → "The overview"). The side groups fade with it, and
Hyalo takes the dock away. Under the reduced desktop, a
capsule says how it places its windows (floating or tiling) and changes it.

## The system menu

The TS system menu's rows, glyphs (`System::icon`) and strings (`bar.system-menu.*`): About this computer (its own kit window with a short hardware and version summary),
System settings… (enabled while
`org.nidara.Settings` answers; opened with a token from the click), Lock screen, Sleep,
Log out…, Restart…, Shut down…. The last three ask first, in a second popup in the same
place (the question, the verb, Cancel). The hub runs them: `nidara-lock`, `systemctl
suspend`, `uwsm stop`, `systemctl reboot`, `systemctl poweroff`.

The bar's CC, NC and menus share the Kit's `TransientGroup`. When a menu is
ready to open, it replaces the previous panel regardless of input source.
A delayed Tray1 response can open a menu only while its request still belongs
to the current interaction. The active menu keeps its tray session while a
submenu loads. A later interaction can close that session and discard the reply.

The bar opens menus with its last usable dark look while a portal refresh runs
on the kit's reader. It applies the refreshed look between menus.

## Accessibility

A window "Bar" with its items in the order drawn: the mark ("System menu"), the title (a
label), the island ("Desktops", "desktop N of 5"; with music, "Media", its title
and artist) and its chips, each tray item by its title
(with the Tray1 tooltip title, then SNI Id as fallbacks), each
widget with its state ("Wi-Fi", "connected, signal 3 of 3"), the Control Center (its
panel and tiles, `CC.md`) and the clock (Notification Center/calendar). An open menu's rows join under the root, as on the
dock (#971). An open menu keeps the bar's launch actions available so another
control can replace it. The tray retains its Tray1 session while its menu is
open. Activate does what a click does, without a token.

## Evidence

`apps/shell/check-bar-headless.sh` runs the dock's nested check with the bar
(`NK_SHELL_BAR=1`): a private sessiond with `--power-read-only --tray`, a stand-in Network1
and a stand-in tray item. It checks the bar's layer and reader tree; the system menu, the
log-out confirmation and Cancel (nothing ends); the island; the widgets this
machine has; Do Not Disturb on and its click turning it off; the Wi-Fi icon following
`Updated`; and the tray item's icon, its click, its menu with a checkmark, the submenu in
place and the row clicked through dbusmenu. Shots land in `$NK_HARNESS_LOG` (`bar*.png`).

What it cannot cover: the battery and volume in a real session (no battery here, no
PipeWire in the harness); their reading is unit-tested, and the battery glyph was checked
drawn offscreen.

## Notification Center (B3.2, #1050)

The clock and `nidara-ipc nc` toggle one NC on this surface. CC and NC exclude one
another across outputs; output loss closes the NC. Escape/outside close, lock
redacts it. The one Card component serves fresh banners and history, with history
roles rather than announcing the archive. Only visible cards are laid out/painted
and exposed to AT-SPI. Group disclosure, scrolling, month navigation and all clear
operations have reader and keyboard targets. See `B3.2.md` for hydration, journal,
retention, token actions, bounded rendering, clear animation and reproduction.
