# Nidara — Resolved tech debt (archive)

Everything here is **DONE**. It was split out of `tech-debt.md` on 2026-08-23, when that file
had grown to ~317 KB and more than half of it was items that no longer owed anything — an
agent looking for what is broken was paying to read what had already been fixed.

**Read `tech-debt.md` first.** Come here only when you are chasing a specific number, or when
you want to know how something was fixed and why. Nothing in this file is a task.

⚠️ **Item numbers are preserved and are never reused.** A cross-reference elsewhere in the skill
that says "tech-debt #71" means the number, not the file — if `tech-debt.md` does not have the
body, it has an index line pointing here. Do not renumber anything in either file.

⚠️ **Resolved does not always mean deletable.** Several of these carry a rule that still binds
(why a thing is shaped the way it is, or a trap that would be re-introduced by an innocent-looking
change). That is why they were archived rather than dropped. If you are about to undo something
one of these describes, read it first.

---

### 106. ✅ RESOLVED same day (2026-09-20) — the `material*` vocabulary and `--nidara-edge` are buried; the rim of light is Cairo's alone (2026-09-19)

**What it was.** `ui/shell/styles/_base.scss` carried three mixins nobody included —
`material-control`, `material-popover` and the `material($level)` vibrancy ladder (thin / regular /
thick / chrome, "pick a material, never hand-write background/border") — and the ladder was the last
reader of `--nidara-edge`, the rim of light. So the rim was a token the shell emitted, the greeter
and the installer defined, `token-contract-check` was satisfied by, and **no rule consumed**.

**How it got that way, which is the part worth keeping.** The CSS material vocabulary was written for
full-window layer-shell surfaces, and then Cairo took that job: a bar or an overlay paints
`background: transparent` (`ui/shell/styles/_bar.scss`) and the silhouette, the Fresnel rim ramp and
the shadow all come from `ui/lib/nidara-kit/platform/glass-paint.ts`, with the numbers mirrored as TS constants
(`LOCK_GLASS.rimSubtle` = white 0.14, "the shell's `--nidara-edge` colour exactly"). Two
representations of one decision, and the CSS one quietly lost its call sites. What kept it alive on
paper was that **one** CSS surface still painted the rim: the window card, `glass(floating)` →
`border: var(--nidara-edge)`. #600 removed that border — correctly, because Hyprland owns window
chrome (`border_size = 1`, squircle `rounding_power 3.2`, compositor shadow) — and in the same commit
also retuned the token's light value from white 0.50 to ink 0.08. That second edit is the tell: it
changed no pixel, and it left the greeter's #87(b) comment contradicting the value three lines
beneath it.

**What was deleted (2026-09-20, PR #605):** the three mixins; `--nidara-edge`,
`--nidara-material-thin/regular/thick/chrome` and `--nidara-shadow-popover`, in both their static
`_base.scss` fallbacks and the runtime emission in `ui/lib/nidara-kit/platform/theme-tokens.ts` (with the `matThin…
matChrome` ladder computation and the `sh.popover` shadow entry); and the greeter's two
`--nidara-edge` definitions. `--nidara-popover-bg` and `--nidara-popover-border` were KEPT: they look
like part of the same closure, but `ui/lib/nidara-kit/styles/_components.scss` reads them through the
two-argument form `var(--token, fallback)`, which a `var(--token)` grep does not see.

**The recipes, so that reviving is a lookup and not archaeology.** The ladder was anchored to our
blur profile (size 2, passes 2, vibrancy 0.4 → thin .30 / regular .45 / thick .65 / chrome .85), then
offset by the overlay opacity (`delta = bgAlpha − 0.25`) and clamped (.18–.50 / .30–.65 / .50–.85 /
.70–.95) so the ladder still answered the user's transparency slider while keeping blur visible and
text legible. The rim was `1px solid rgba(255,255,255,0.14)` in dark and `…,0.50)` in light — white
in both, stronger in light, because a specular has to survive a bright body.

**Standing rules this leaves:**
- ⚠️ **Window chrome is fixed in the window's own rules**, never in a shared token. A token reached
  by other surfaces is the wrong lever for a bug you can see in one.
- ⚠️ **Do not reintroduce a CSS material for a layer-shell surface without moving the painter too.**
  Two vocabularies for one surface is exactly how this one died.
- ✅ `token-contract-check` catches "I paint with a token I do not define". It did not catch the
  other direction — a token defined, emitted and read by nobody — and nothing else did, which is
  why this item existed at all. **`scripts/ci/token-orphan-check.mjs` now does** (2026-09-20, with
  a control in the `styles` job). On its first run it found ten more orphans, including
  `--nidara-shadow-lg`, which #600 had killed in the same commit as the rim and which the manual
  sweep for this item missed: `--nidara-icon-shadow` (last read by #37, 2026-07-15),
  `--nidara-glass` and `--nidara-warning` (#99, 2026-08-09), `--nidara-accent-15`/`-20` (#114,
  2026-08-10), and four that never had a reader in the whole history (`--nidara-bg-backdrop`,
  `--nidara-success`, `--nidara-warning-rgb`, `--nidara-accent-08`). All ten were deleted with it.

---

### 102 (the second one — the number was reused by a slip; cite it by title). In MANUAL mode the bootloader patching was a silent no-op whenever the ESP was not at /boot — FIXED with the migration that removed the question (2026-09-04)

`lib/bootloader.ts` patches the loader entries the install produced — the titles, the kernel
cmdline (`quiet splash …`) and `loader.conf`'s timeout. Every one of those paths was written
`/mnt/boot/loader/…`, hardcoded.

That is correct in entire-disk mode, where the ESP is ours to place and we place it at `/boot`.
The disk page's manual mode offered **three** EFI mount points at the time — `/boot`, `/boot/efi`
and `/efi` (it offers one now, #430) — and on the other two `/mnt/boot/loader/entries/*.conf` does
not exist. The `sed` glob then matched
nothing, `cat > /mnt/boot/loader/loader.conf` wrote a file no bootloader reads, and the machine
booted with the stock Arch title, no splash and no timeout policy.

🔑 **What made it silent rather than loud**: each of the three blocks is wrapped in a `try` whose
`catch` appends `[BOOTLOADER] Note: … skipped`, and the first one additionally ends in
`2>/dev/null || true`. A user reading the log saw three "Note:" lines that look like the normal
absence of something optional. Nothing distinguished "there was nothing to rename" from "we were
writing into the wrong directory the whole time".

**Fixed as the entry said it should be**, with the manual-mode migration rather than by globbing
all three paths: `espMount()` in `lib/disk-config.ts` is now the single answer to "which partition
is the ESP", and `loaderRoot()` derives `/mnt<mountpoint>` from it. The rule that still binds: the
page that validates the ESP, the layout that flags it for archinstall, the summary that names it
and the bootloader that patches it must all ask the same function. Four spellings of one rule is
what produced this.

---

### 93. About's key column was a fixed width — FIXED the same day it was found (2026-08-25)

`AboutWindow`'s spec rows are `[key | value]`, and the key label sat on a hardcoded 80px width
request. A key WIDER than that is not clipped here: it pushes its own value right, so that one
row stops lining up with the rest of the block.

Measured with `text-budget.js`'s rig re-pointed at this window's scope (shipped font, all twelve
locales), the widest key per locale runs from **53px (zh-CN)** to **150px (fr "Temps de
fonctionnement", pt-PT)**, with **English at 102px** once "Operating system" joined the block.
So the window was aligned in the language it is developed in and ragged in nine of the other
eleven — the failure mode nobody sees, because English fit.

**The fix is a `Gtk.SizeGroup` (HORIZONTAL) that every key label joins**, created per window (the
window is create+destroy — a module-level group would hold refs to destroyed labels and carry
stale widths into the next open). The column is then the widest key in whatever locale is running,
with `.about-spec-key`'s `min-width` left as a FLOOR so the 53px Chinese column does not crowd its
values, plus an 8px gutter so the longest key never touches its own value.

⚠️ **The rule that survives: a fixed width on a label that carries a translated string is a locale
bug with a delay on it.** It was found only because a new English row ("Nidara Desktop", 89px)
happened to be the first English key over the old number — the nine broken locales had been
shipping for months. Where GTK can measure it for you (`Gtk.SizeGroup`, `Gtk.Grid`), let it.

⚠️ And the `text-budget` CI gate does NOT cover this class, by construction: it walks slots whose
width is a hard constant and whose overflow CLIPS (the 250px Settings sidebar). These rows grow
instead, so nothing fails — it just looks wrong. Catching it would need a different assertion
("does every key fit its column"), not a different budget.

---

### 7. `pageHeader()` removed — RESOLVED
Settings page titles live in the **window header** as a breadcrumb (driven by
`Settings.tsx`, shown via `NidaraWindow`'s `headerTitle`). The in-body `pageHeader()`
stub, all ~19 `page.append(pageHeader(...))` call sites + their imports, and the
`.settings-page-title`/`-subtitle` CSS have been swept. The dead `settings.*.subtitle`
i18n keys were purged 2026-06-10 along with 13 other dead keys (32 total, both locales) —
detector: keys in `en.ts` minus literal `t("…")` uses; **dynamic lookups are the trap**
(`t(TIER_LABEL[tier])` keeps `cc.menu.size.*` alive), and the typecheck (`keyof typeof en`)
is the authoritative safety net: a wrongly-removed live key fails `npm run typecheck`.
Asset sweep verdict, same date: do NOT prune `assets/nidara/scalable/` by grep —
those SVGs are GTK theme assets resolved by NAME CONVENTION (checkbox/radio/window-control
glyphs), invisible to code search.

### 9. The per-boot Adwaita-WARNING — ✅ RESOLVED 2026-08-18 (the host went)
**It was AGS's, and it left with AGS.** `/usr/share/ags/js/lib/gtk4/app.ts` called `Adw.init()`
unconditionally (`catch`-guarded) whenever libadwaita existed on the system, with no way to opt
out — so libadwaita was initialised in a process whose widget tree had none. `ui/lib/nidara-kit/platform/host.ts` does
not. Verified on the live shell: the `Adwaita-WARNING … gtk-application-prefer-dark-theme … is
unsupported` line that fired at every boot is gone, and `Adw.is_initialized()` is false
(`scripts/dev/host-probe.ts` asserts it, and its `--astal` control shows the warning and the `true`).

`ThemeManager.setPreferDark()` keeps its `AdwStyleManager` probe **on purpose**: it is a
`probeAdwStyleManager()` that returns null when Adw is not initialised, so it costs one dynamic
import and then takes the plain `Gtk.Settings` path forever. Leaving it is what makes the file
correct in a process that some future bundle DOES initialise Adw in; deleting it would be a
correctness bet for no gain.

⚠️ **The anti-Adwaita resets (#2) are still needed, for a different reason than this item used to
give.** It said they were needed "because the Adwaita stylesheet IS loaded in-process" by
`Adw.init()`. That is now false and the resets still matter: GTK4 ships its OWN default theme, also
called Adwaita, and loads it regardless. Measured through the host probe — a bare `Gtk.Label`'s
colour was `rgb(255,255,255)` with libadwaita initialised and is `rgb(238,238,236)` without, which
is GTK's built-in dark foreground, not "no theme". So `_reset.scss`'s
`button, calendar { color: var(--nidara-text) }` is doing the same job against a different sheet.
**Concrete gotcha (cost a debugging pass, 2026-06-23):** Adwaita's in-process `button { color }`
(and `calendar` label colour) beat an *inherited* `color` by specificity — so a menu row that is a
`Gtk.Button` (`.nidara-menu-row`, `.window-menu-ws-btn`) or GtkCalendar day labels show **Adwaita's
button colour (white in a dark-prefer process), NOT the inherited `--nidara-text`**, even when an
ancestor (`.nidara-menu`) sets `color: var(--nidara-text)`. Symptom: white menu/calendar text on a
light-pinned shell skin (the `shellAppearance` scope only redefines the `--nidara-*` custom props; it
can't fix a real `color` Adwaita set on the element). **Fixed systematically (not per-element):**
`_reset.scss` binds `button, calendar { color: var(--nidara-text) }` in the neutralization layer — LOW
specificity but HIGH provider priority, so it beats Adwaita's element rule yet LOSES to our own classes
(`.nidara-btn--primary`, `.today`, `.nidara-text-secondary`, …) which keep their colours. So new shell
buttons/menus/calendar text follow the pin automatically; **don't** add per-element `color` overrides for
this. (Provider priority is the outer sort key in GTK — our USER-priority providers beat Adwaita's
THEME-priority sheet regardless of selector specificity; specificity only decides within our own sheet.)

### 11. Idle GPU spin on bar/dock — RESOLVED (two distinct causes)

**(B) `nidara-bar-zone` configure storm — RESOLVED 2026-06-15 (this was the residual ~30–47% GPU drain).**
The invisible exclusive-zone reservor (the "Zone reservor" block in `Bar.tsx`) was an EMPTY layer-shell
surface that Hyprland reconfigured **~60/s** (gdb + libgtk-4 debuginfo/addr2line: `gdk_wayland_surface_configure`
→ `gdk_surface_request_layout` 60/s on the 2560×1 zone surface), spinning its frame clock → continuous
recomposite + reblur of bar/dock. Content-bearing surfaces (bar, dock) never storm even with an exclusive
zone — only the empty spacer did. **FIX:** deleted `zoneWin`; the bar reserves its own top strip
(`set_exclusive_zone(win, 40)` instead of `-1`; the fullscreen/overlay toggles now operate on `win`).
Measured Hyprland gfx **47% → 4%**, `reserved [L,T,R,B]=[0,40,0,100]` intact, `nidara-bar-zone` layer gone.
Universal (no empty spacer for any dock position). **Trade-off:** a SIDE dock now squishes the bar (it
respects the dock's exclusive zone) instead of spanning full-width above it — acceptable / more correct.
**Method notes (costly, don't repeat):** Hyprland readouts LIE (`getoption` reported blur OFF while ON) →
trust per-process `drm-engine` in `/proc/*/fdinfo`, not readouts; transparency, concrete width, and
TOP-only anchor were each disproven LIVE (GPU stayed 47%); **NEVER `call gjs_dumpstack()` from a gdb
`Breakpoint.stop()`** — it core-dumped the shell (auto-restarted) — use the gdb frame API +
safe pure getters (`gdk_surface_get_width/height`). STILL OPEN: occasional idle GPU blips 0→5–10% with
nothing happening (intermittent damage → reblur; suspects: clock tick, wifi/battery widget churn via
generic `notify`, cursor); blur is the cost multiplier (inherent).

**(A) `HyprlandState "changed"` storm — FIXED 2026-06-14 (commit 6fcde4c).** On a live *armed* instance
(~125/s main-thread wakeups) `gsk_renderer_render` now fires **~2/s** (was ~120/s) — a 98% cut
in repaints, verified by gdb. The user-visible symptom (elevated GPU / continuous compositing)
is resolved.

✅ **The residual is gone too (2026-08-17).** It was an **AstalHyprland busy IO-watch on
socket2**: ~40–60% of fresh instances woke the main thread ~120/s because the lib re-emitted
`"event"` spuriously even though Hyprland sends ~4 real events/s, and reading its getters
during `_refresh` could feed that back into itself. AstalHyprland was replaced by
`core/hypr-ipc.ts` — the same two sockets, read directly — so there is no re-emitter left and
the loop cannot form. The dirty-check and the throttle below both STAY, for a different and
still-valid reason: **Hyprland itself bursts** (dragging a window across a workspace boundary
emits movewindow + activewindow + workspace within one frame), and several tracked events
describe the same settled state.

**The fix (3 parts, all in `core/HyprlandState.ts` + `surfaces/overview/WorkspaceOverview.tsx`):**
- **Dirty-check** (the load-bearing one): `_refresh()` computes a structural `_stateSignature()`
  (focus + per-client addr/class/geometry/**fullscreen**/workspace + workspace list; **excludes
  titles**) and only `emit("changed")` when it differs. Redundant events see identical state →
  no `"changed"` → no repaint. Titles arrive on the narrow `"title-changed"` signal instead, which
  only AppTitle listens to — measured live 2026-08-17: a terminal spinner produced **14
  `title-changed` and 0 `changed`** in 14 s. `fullscreen` joined the signature when
  AstalHyprland went: a maximized window toggling FSMODE does not have to move a pixel, and the
  bar and dock used to catch that with per-client `notify::fullscreen` handlers.
- **Throttle**: `_scheduleRefresh()` floors the interval between refreshes at
  `REFRESH_MIN_INTERVAL_MS = 60` — one refresh per burst (real events are sparse, so the floor is
  imperceptible).
- **Visibility gate**: `WorkspaceOverview` only runs `syncAll` (icon churn + schematic
  `queue_draw`) while `status.overview_open` — not on every `"changed"` while closed.

**Root cause (how it was found, gdb + `gjs_dumpstack()`):** the spinning surfaces are
**`nidara-bar` AND `nidara-dock`** (both 2560×1440), NOT the `nidara-bar-zone` reservor
(2560×**200**; ruled out via `gdk_surface_get_height` at a `gsk_renderer_render` breakpoint —
the old "zone" attribution was WRONG). Chain: `gsk_renderer_render` ← `queue_draw` ←
`WorkspaceOverview` schematic ← `syncAll` ← `HyprlandState` **"changed"** ← `_refresh()` running
~120/s. Activity-independent: spin persisted with blur OFF, with a STATIC title, and regardless
of focused window — so the earlier **blur and title leads were BOTH disproven** by live test.

**Validation method (reusable):** count repaints with gdb, NOT wakeups — wakeups can't tell a
fixed instance (cheap busy-loop handler) from a broken one. Recipe:
`break gsk_renderer_render` + a 2 s gdb-python `continue` loop counting hits. Restarting to
sample arming is rate-limited (`StartLimitBurst=5/30s`); a temp drop-in
`StartLimitIntervalSec=0` (then `daemon-reload`, remove after) lets you restart freely.

**Original full investigation trail (kept for the gdb/forensics recipes):** Found by attaching gdb
to a live *armed* instance (ptrace + Arch debuginfod) and reading the JS stack via
`gjs_dumpstack()`:
- The spinning surfaces are **`nidara-bar` AND `nidara-dock`** (both 2560×1440), repainting
  every frame — **NOT** the `nidara-bar-zone` reservor (its surface is 2560×**200**; verified
  by `gdk_surface_get_height` at a `gsk_renderer_render` breakpoint). The old "zone" attribution
  below was **WRONG**.
- `gsk_renderer_render` fires ~120/s. Walking up: `gtk_widget_queue_draw` ← `WorkspaceOverview`'s
  `ctx.schematic()` (`canvas.queue_draw()`) ← `syncAll` ← `HyprlandState` **"changed"**.
- `HyprlandState._refresh()` runs ~120/s in a **self-feeding loop**: `_refresh()` reads
  `hl.get_clients()/get_workspaces()/get_monitors()`, which makes **AstalHyprland re-emit
  `"event"`** → the `connect("event")` handler calls `refresh()` → `_scheduleRefresh()` →
  `idle_add` → `_refresh()` → … (15/15 idle-scheduler stacks were identical:
  event-handler → refresh → _scheduleRefresh). Hyprland's own `socket2` is nearly silent
  (~4 events/s — just the kitty title spinner), so this is NOT driven by real compositor events.
  It's the same AstalHyprland re-emission class the code already dodges for `notify::clients`
  (see `HyprlandState.ts:63-65`).
- **Instance-random (~40–60% of fresh shells arm; the rest read 0/s)** = whether that
  AstalHyprland re-emit race establishes at startup. Activity-independent: verified the spin
  persists with blur OFF, with a STATIC focused-window title, and regardless of which window is
  focused (so the earlier blur and title leads are BOTH disproven).

**Tooling note:** `strace`/`perf`/`bpftrace`/`ltrace` are NOT installed; `gdb` IS, and Arch
`debuginfod` (`DEBUGINFOD_URLS=https://debuginfod.archlinux.org`) gives symbols. `ptrace_scope`
defaults to `1` (only descendants) → attaching to the systemd-spawned shell needs
`sudo sysctl kernel.yama.ptrace_scope=0` (restore to 1 after; resets on reboot). Recipe that
cracked this: break `gsk_renderer_render` → `gdk_surface_get_height((void*)gsk_renderer_get_surface((void*)$rdi))`
to ID the surface; break `gtk_widget_queue_draw` / `g_idle_add_full` → `call (void)gjs_dumpstack()`
(prints the JS stack to `/tmp/nidara-ui.log`) to find the JS culprit; map bundle line
numbers by reading the bundle's decoded JS in `$XDG_RUNTIME_DIR` (the wrapper names it
`nidara-<hash>.js`; `scripts/run.sh` writes `nidara-run-app.js`).

Historical detail (SUPERSEDED — the "zone surface" claim is WRONG, see above):

Idle baseline is **0 wakeups/s** (genuinely event-driven — keep it that way; measure with
`awk '/voluntary/{s+=$2} END{print s}' /proc/$PID/task/$PID/status` deltas, or
`nidara-doctor` which now reports it). On 2026-06-09 several instances armed to a
permanent ~137/s (≈144 Hz refresh) during real desktop use — but an exhaustive controlled
hunt **failed to reproduce it**: all five overlay open/closes, Settings window, AppGrid,
dock context menus, grouped notifications + NC, workspace overview, system menu + power
menu, MPRIS media actively playing, tooltips, smooth + coarse cursor sweeps across dock and
bar, and the cursor parked on every interactive element — every one left 0/s.
**Methodology trap that created a false lead:** measurements taken while the user's cursor
sat wherever they left it (or mid-interaction) read 130–450/s and made it look like "opening
the CC leaks" — always park the cursor in a dead zone (`hyprctl dispatch movecursor`) before
sampling. CPU stays ~0.2% — battery concern, not perf.
**The spinning surface IS identified: `nidara-bar-zone`** (the invisible 40 px
exclusive-zone reservor window, `Bar.tsx` "Zone reservor" block — empty box, opacity 0,
TOP layer, always mapped). Proof on a live armed instance: with `hideForLock` unmapping
bar+dock, the rate persisted (~125/s — zone is the only shell surface left), and fullscreen
AppGrid occlusion collapses it (compositor stops frame callbacks). A DPMS off/on cycle does
NOT disarm it. **Unknown: what arms it** — fresh boots sometimes start armed, sometimes
clean, with no identified difference.
**Mitigation shipped (a6c00e8, 2026-06-09):** the zone is now invisible via scoped
transparent CSS instead of `set_opacity(0)` — toplevel opacity composits every frame and
was the prime spin suspect. **Status: under observation** — the trigger was never
on-demand reproducible, so only days of the doctor's wakeup section reading 0/s can confirm
the kill. If it arms again despite this, the remaining suspects are a GTK/GSK frame loop on
the (still 200 px tall — gtk4-layer-shell ignores child height) empty surface, or a
configure interaction with the compositor.
**Plan B (design change, not a patch):** delete the zoneWin hack entirely and reserve the
bar strip with Hyprland-native `addreserved`. Why it's not trivial: the current `hl.*` Lua
DSL exposes no reserved-area call (check the parser), the reservation must follow monitors
dynamically (bars are per-monitor), and monitor config is rewritten wholesale by
`MonitorConfig` (see #4's clobber risk). The zone window exists because a LEFT+RIGHT
anchored surface gets squished by the vertical dock's side exclusive zone, and the visible
bar (fullscreen overlay host, `exclusive_zone=-1`) must never be — the *mechanism* is
sound; only its GTK implementation details are in question.

**(C) Widget-level over-broad `notify` → bar re-blur — partially FIXED 2026-06-15.** Same
storm class as (A) but at the *widget* layer, not the state layer: a widget subscribes to the
generic `obj.connect("notify", …)` of an Astal object that churns properties on a timer, and the
handler re-assigns a `Gtk.Image.gicon` unconditionally → `gtk_image_clear` → `queue_draw` → a
full bar re-blur for an icon that never visually changed. **Fixed:** the always-visible bar
widgets — `widgets/wifi.ts` (narrowed to `notify::enabled`/`notify::ssid`, AstalNetwork.Wifi
churns `strength`/`scanning` on NM scans, commit dc42f44) and the bar **media** widget
(`widgets/media.ts buildBarContent`, guarded the play/pause `gicon` — AstalMpris polled position
every 1 s while PLAYING via `player.vala init_position_poll` → `notify::position`, so it re-blurred
at **1 Hz** while music played, commit d1803e2). **The media half of this lost its source on
2026-08-17**: `core/mpris.ts` extrapolates position instead of polling it, so a playing player
emits nothing at all (`scripts/dev/mpris-probe.ts` asserts 0 notifies in 3 s). The guards stay —
they are the right shape for a generic `notify`, which still fires for real metadata changes. **Rule:** guarding the `gicon` assignment
(`if (img.gicon !== want) img.gicon = want`; `Icons.*` are module-load cached refs so `===` holds)
is enough and is *safer* than narrowing — the generic `notify` stays robust to all metadata
changes, and with the only redraw-triggering setter guarded the 1 Hz wakeup queues no draw
(repaints are the cost, not wakeups — same principle as (A)). `label`/`sensitive`/`visible` are
already GTK equality-guarded. **Deferred items CLOSED in the 2026-07-02 optimization pass:**
- **Cover-art decode churn fixed** (`media.ts` rich panel + `MediaIsland.tsx`): `loadArt` now
  guards on the art PATH (decode only when it changes), `MediaState` carries an
  `artVersion` and every tile's `update()` gates `queue_draw` on it, and the play/pause `gicon`
  reassigns are identity-guarded. Before: 1 decode + full redraw per second while music played
  (AstalMpris position poll — gone since 2026-08-17), even with nothing visible: the media tile
  ships in the CC default.
- **CC toggle icons guarded at the funnel**: all Toggles.tsx icon writes go through `setIcon`,
  which now identity-guards (`if (img.gicon !== icon)`) — covers wifi/every capsule sync. If a
  `getIcon()` returns fresh instances the guard just falls through to assignment (no regression).
- **battery/ethernet re-checked**: no unguarded `gicon` reassign left (labels are GTK
  equality-guarded; battery paints via Cairo on low-freq UPower notifies). Nothing to do.
- **Same pass, same class (always-on pollers in built-once-hidden surfaces):** `brightness.ts`
  sliders used to spawn 2×`brightnessctl` every 2 s FOREVER once built (CC tiles hide, never
  unrealize, so `onExtChange`-cleanup-on-unrealize never fired). Now they poll via
  `pollWhileMapped` (zero spawns while hidden; map-tick doubles as the initial fetch) and
  `brightnessctl m` (max, immutable) is fetched once. **Rule:** a poller inside CC tile / bar
  expansion content must be `pollWhileMapped` (`common/poll.ts`), never a bare repeating
  `timeout_add` — cleanup wired to `unrealize` does NOT stop it, those widgets never unrealize.
  Known accepted residual: `widgets/vpn.ts` keeps ONE shared 10 s `nmcli` poll for the whole
  widget once first built (off-by-default tile; gate it on mapped if it ever matters), and
  brightness `watchActive` keeps a 2 s no-spawn wakeup for the TALL gauge.
- **Settings wallpaper previews** (`Appearance.tsx`/`Gaming.tsx`) now decode at 2× the 320×180
  preview box (`new_from_file_at_scale(path, 640, 360, true)`) instead of the full wallpaper
  (~17 MB decoded, retained forever because Settings hides instead of destroying).

### 12. Sporadic double-disconnect CRITICALs — RESOLVED (helper + sweep 2026-06-23; lifecycle half in 12b, 2026-08-02)
Rare bursts (≈2 in 30 h) of `GLib-GObject-CRITICAL … instance has no handler with id` (3–4
ids at once, 2 instances) and `GLib-CRITICAL … Source ID not found when attempting to
remove it`. Some cleanup path disconnects handlers / removes sources twice. Ruled out by
direct exercise (no critical emitted): all five overlay toggles, window open/close churn,
notifications (incl. `-r` replacement + NC open), DPMS off/on. Next occurrence: don't
theorize — run the shell once under `G_DEBUG=fatal-criticals` while reproducing the user's
action of that moment and read the coredump backtrace (recipe in `dev-workflow.md`).
**REPRODUCED 2026-06-20 (clean-VM first-run sweep).** The trigger is *rapid churn*, not a single
action: a script cycling every overlay on/off in a loop AND navigating every Settings page
back-to-back (`settingsPage <id>` for all pages, then `closeWindow`) emits the `has no handler with
id` bursts reliably (15+ at once). The earlier "ruled out by direct exercise" was too gentle — single,
spaced toggles don't trip it; quick successive Settings page build/destroy (and/or overlay
ScaleRevealer teardown) does.

**Root cause + fix (2026-06-21).** `obj.disconnect(staleId)` emits a `GLib-GObject-CRITICAL` at the
C level that a JS `try/catch` does NOT catch (it's a logged critical, not a thrown error) — so the
ubiquitous `try { obj.disconnect(id) } catch {}` was useless. Cleanups wired to `unrealize` run on
every realize/unrealize cycle (an overlay toggled open/closed, a Settings page rebuilt), so the
second run disconnects an already-stale id. Fix = `core/signals.ts` → `safeDisconnect(obj, id)`,
which guards with `GObject.signal_handler_is_connected` (idempotent). Migrated the reproducing
cluster — the CC/overlay/Settings widgets that recycle: `Sliders.tsx`, `MediaIsland.tsx`,
`widgets/{volume,battery,media,screenrecord,ethernet,night-light,dark-mode}.ts`, plus
`nidara-kit/slider.ts` and once-guarded the `onExt` cleanup in `SettingsHelpers.ts` toggleRow/dropdownRow.
**Full sweep done 2026-06-23.** Every remaining disconnect-in-cleanup site now goes through
`safeDisconnect` — both the useless `try{disconnect}catch{}` guards AND the bare unguarded
`obj.disconnect(id)` calls on `unrealize`/`destroy` (which were the actual repro pattern: `unrealize`
fires on every realize/unrealize cycle, so the second run disconnected a stale id). Migrated 21 files:
`core/{NetworkService,AudioService,BluetoothService}.ts`, `surfaces/bar/{Bar,AppTitle,Tray}.tsx`,
`surfaces/control-center/{Toggles,NotificationCenter}.tsx`, `surfaces/dock/{DockCore,DockItem}.tsx`,
`surfaces/overview/WorkspaceOverview.tsx` (WorkspacePreview.tsx was deleted 2026-07-19: orphaned,
Gtk.Popover-based), `surfaces/app-grid/AppGrid.tsx`,
`surfaces/about/AboutWindow.tsx`, `widgets/wifi.ts`, and the Settings pages
(Appearance, Display, Region, Input, Network, Bluetooth). Verified: zero `try{…disconnect…}catch`
left tree-wide, the only `.disconnect(` call is inside `safeDisconnect` itself; typecheck + build green.
**Rule still stands:** use `safeDisconnect` for ALL disconnect-in-cleanup code — never bare
`try{disconnect}catch{}` (it doesn't catch the C-level critical) and never a bare `obj.disconnect(id)`
in an `unrealize`/`destroy` handler.

#### 12c. …and `obj.disconnect(id)` was itself unsafe, because `disconnect` can be SHADOWED (2026-08-17)
`safeDisconnect` internally called `obj.disconnect(id)`. That is fine right up until the object owns a
method of its own by that name — `disconnect` is an ordinary identifier, not a reserved GObject slot.
**`NM.Device` owns one**: `nm_device_disconnect(device, cancellable)` **deactivates the interface**.
So on an NM device the cleanup call resolved to libnm's method with the handler id handed over as the
`GCancellable`. Found the moment `core/NetworkService.ts` started holding NM devices (#71): GJS
rejected it on type — `Expected an object of type GCancellable for argument 'cancellable' but got type
number` — surfacing as a failed cleanup instead of as a dropped network connection, which is a
coin-flip we should not have been taking. Fix (one line, `ui/lib/nidara-kit/platform/signals.ts`):
`GObject.signal_handler_disconnect(obj, id)`, which is unambiguous and cannot be shadowed. Benefits
all 40 call sites. **When reaching for a GObject method that a GI class might also define
(`disconnect`, `connect`, `emit`, `run`, `close`), prefer the `GObject.*` free function.** Checked at
the time: `connect`/`emit` are NOT shadowed on the NM classes we touch, only `disconnect` on
`NM.Device`.
⚠️ This also corrects the 06-23 claim above that "the only `.disconnect(` call is inside
`safeDisconnect` itself": three bare ones survived that sweep and still exist — `common/Tooltip.ts`
(×2: a layer surface and `Theme`) and `common/FocusGrab.ts` (a popup). None is an NM object so none is
shadowed, and each is guarded by its own null check rather than by `signal_handler_is_connected`. Left
alone on 2026-08-17 rather than widening an unrelated change, but they are the remaining EXCEPTIONS to
the rule, not evidence that the rule moved.

#### 12b. …but that sweep silenced the criticals without fixing the LIFECYCLE — RESOLVED 2026-08-02
The 06-23 sweep made double-cleanup *harmless*. It never made anything re-subscribe. Nothing above
is wrong; it was half the bug, and the silent half is the one users feel.

**The mechanism.** `showPage()` swaps pages with `contentArea.remove(current)` + `append(next)`, and
category pages are built once into `pageCache`. Removing a widget from its parent **unroots it →
`unrealize`**, but the page is not destroyed — coming back re-realizes *the same widget*. So
`page.connect("unrealize", dispose)` fires the first time the user navigates away and is never
undone: **the page comes back looking alive but frozen.** `safeDisconnect` and the `cleaned`
once-guards in `SettingsHelpers` turned that into a bug with no symptom in the log.

What it actually cost, before the fix (all confirmed by reading the disposal path of each page):
- **Audio** — `watchDevices`/`watchStreams` gone: plug in a headset after your first visit and the
  list never notices.
- **Bluetooth** — device list frozen AND `unregisterPairingAgent()` left standing: **pairing stops
  working for the rest of the session**.
- **Display** — monitor topology stale. **Appearance** — theme + night-light sync dead.
  **Dock**, **Power** — same shape.
- **Every `toggleRow`/`dropdownRow` with `onExt`** on every page — deaf to external config change.
- **Region** — the one page that still screamed, because a GLib *source* has no `safeDisconnect`
  equivalent: `GLib.source_remove(clockTimerId)` unguarded and never nulled → the clock preview died
  after one visit, and each later departure logged `GLib-CRITICAL … Source ID N was not found`
  (**always the same N** — the tell that a stale id is being re-removed rather than a new one leaking).

**Fix:** `bindWhileRealized(widget, subscribe)` (`nidara-kit/lifetime.ts` since 2026-08-16;
`SettingsHelpers.ts` re-exports it) — subscribes on every
`realize`, disposes on every `unrealize`, idempotent both ways. Put the initial refresh INSIDE
`subscribe`: a page you return to must re-read the world, not replay the state it had when the
window opened. All 8 sites migrated (Region, Audio, Bluetooth, Display, Appearance ×2, Dock, Power,
plus both `SettingsHelpers` row helpers, whose `cleaned` guards are gone).

🔑 **Rule: in Settings, `unrealize` means "I was taken out for a moment", NOT "I am being
destroyed".** Anything a page needs in order to stay CURRENT — service watches, signal handlers,
GLib timers — goes through `bindWhileRealized`. A bare unrealize-cleanup is only correct for things
that are genuinely per-realization and re-created on the way in (subpages qualify: `pushSubpage`
rebuilds them on every push — that is why `Network.tsx`'s AP-detail teardown was never affected).

⚠️ Diagnostic that generalises: **the same source/handler id repeating in a critical means a stale
id is being removed again; a leak shows different ids.** And `G_DEBUG=fatal-criticals` was never
needed here — the user naming the exact navigation (Language → Appearance) beat three rounds of
static analysis, two of which pointed at the wrong file.

⚠️ **This family is NOT confined to Settings, and the audit that found it did not look elsewhere**
(2026-08-17, found by the VM sweep of the released 0.7.1). The **Control Center's volume tile** had
it in its purest form: `Sliders.tsx` captured `default_speaker` when the widget SPEC was built — once,
at shell start — read `speaker.volume` into a `const` and handed the slider `() => current * 100`. A
CC widget spec is built at shell start, and at that moment AstalWp has not populated the endpoint's
properties, so that read was **0**: the slider showed 0% from login with the sink at 40% and
unmuted, and only corrected when something changed the volume from OUTSIDE. Four opens did not fix
it; a shell restart with the sink settled for minutes reproduced it exactly. Its neighbour survived
by accident — brightness `pollWhileMapped`s every 2 s, so it re-reads whether or not anyone primed
it. Fixed by resolving the endpoint through a getter (never captured), priming inside `onExtChange`,
and re-targeting on `notify::default-speaker` via `AudioSvc.watchDevices`.
🔑 **The rule for CC widgets specifically: a spec is built ONCE, at shell start, so nothing in it may
capture a service endpoint or a value read from one.** More precisely, `buildContent` re-runs on a CC
layout/size rebuild and NOT on open (the note in `MediaIsland.tsx` is the authority), so for a user
who never rearranges tiles, "once at shell start" is the whole session. The kit's slider already
states the contract (`nidara-kit/slider.ts`: callers whose `onExtChange` primes re-read on every
realize) — the volume tile simply did not hold it.

**✅ The rest of the CC WAS swept, 2026-08-17 (all 16 widgets + the CC surfaces), and there is no
second instance.** Recording the result so it is not re-run blindly:

- **Nothing else freezes a VALUE.** The volume tile was alone in reading into a `const` and handing
  the builder a closure over the number. Every other tile passes live getters —
  focus/bluetooth/night-light/dark-mode/vpn/screenrecord read through a function on each call, media
  keeps one shared subscribed state, and brightness `pollWhileMapped`s.
- **Captures that remain, and why each is not this bug:** `buildCCDetail`/`buildBarExpanded`
  (volume.ts) resolve when the panel is opened, by which time the endpoint exists;
  `NotificationPopups` used to capture the notifd singleton, which cannot be absent because the shell
  IS that daemon (it goes through `core/NotifService` since 2026-08-18 and captures nothing);
  `battery.ts`/`common/BatteryGlyph.ts` capture the UPower client at module import, but read
  `is_present`/`percentage` live through it, so only a null client at import would bite.
- ⚠️ **Wi-Fi and Ethernet look exactly like the family and must NOT be "fixed" the same way.**
  `Toggles.tsx` captures `AstalNetwork.get_default()?.wifi` / `?.wired` at spec build, and
  `widgets/wifi.ts` + `widgets/ethernet.ts` do the same — but re-resolving through a getter would
  change nothing, because the limitation is one layer DOWN: the service itself binds its device at
  init and never learns about one added later (**#22**, where the fix is written: watch NM's device
  list reactively in `core/NetworkService`, not at construction). A getter in the widget would be
  fix-shaped and inert — the tile would keep asking an object that never gains the device. The tell
  that these two are a different bug: the volume endpoint DID exist and populate later and the widget
  was the thing holding it wrong; here the widget is right and its source is empty.

⚠️ **The 2026-08-17 sweep asked the right question about VALUES and never asked it about
SUBSCRIPTIONS — and that is where the rest of the family was hiding** (found 2026-08-18, by running
the UI after `core/wireplumber.ts` replaced AstalWp). Four widgets drawing the default output wrote
`watchVolume(defaultSpeaker(), cb)` by hand, resolving the endpoint once at build or at realize:

- the **bar** volume icon, the **CC 1×1** icon, the **CC TALL** icon (via `makeVerticalFillTile`'s
  `iconSubscribe`), and `watchActive` — the CC gauge's REPAINT trigger.
- `watchVolume(null, …)` is a **silent no-op**, so each looked subscribed and never heard again.
  On screen: the bar icon stuck on MUTED with the sink at 95 %, and the TALL tile's label and icon
  keeping up while the pink fill stayed frozen at its first paint (86 % → 5 %, capsule still full).

🔑 **Why it was invisible until the library changed, and this generalises beyond audio:** AstalWp's
`default_speaker` was a PERMANENT proxy object that swapped its inner node underneath — never null,
so a subscription taken too early was still live and self-corrected on the first change. (It also
never emitted `notify::default-speaker`; nothing in the library emits it, so the re-target branches
those widgets carried had never once run.) A service that answers **null before its roster arrives**
— ours does, deliberately — turns the same code from "works by accident" into "dead for the
session". **When you replace a library, the bugs you inherit are the ones its shape was hiding.**

**Fix:** `AudioService.watchDefaultSpeaker(cb)` — subscribes to whichever endpoint is currently the
default, follows it when the default changes, and primes on subscribe. All four sites are one line
now. `makeVerticalFillTile` also moved its icon onto `bindWhileRealized`, which the VALUE beside it
had used since 0.7.1 and the icon never did.

Two more of the same shape, closed in the same pass:
- **Settings → Audio** opened with `if (!audio) return "no service"`. A page is cached for the
  window's lifetime, so that verdict was permanent; every accessor is now resolved live and the
  placeholder decision moved into `applyVisibility`.
- **`core/wireplumber.ts` emitted `speaker-added` BEFORE resolving the defaults**, so a handler that
  asked "who is the default?" for the very node that had just become it was answered "nobody".

### 14. Flat-menu row implementations migrated to `MenuRow.ts` (2026-06-11 → 2026-08-20)
`common/MenuRow.ts` (2026-06-11) is the shared builder for flat `nidara-menu-row`
lists; the CC context menu, the bar window menu, the bar overflow list (`Bar.tsx` `buildOverflowList`),
and widget menus (clipboard, media) use it. `NidaraMenu.ts` renders Gio menu models with its own dynamic
model iteration (`makeRow`), submenus, and section headers.

**The dock AND app-grid context menus were migrated off native `Gtk.PopoverMenu`
(dock 2026-06-27, app-grid 2026-06-28):** both are now plain `Gtk.Popover`s whose body is the
shared Cairo glass bubble (`common/GlassBubble.ts`, `paintGlassBubble` — same painter as the
tooltip, **with a pointer aimed back at the item**) + `renderMenuModel` rows, so they're themed
glass that blurs on the layer like the tooltip — no more raw GTK chrome. The tooltip's bubble
painter was extracted into `GlassBubble.ts` so there's ONE silhouette/arrow/0.38-floor
implementation, and the popover-chrome reset is the shared `.nidara-menu-popover` class
(`_components.scss`), used by both menus (the old per-surface `.dock-menu` rule is gone).
The app-grid menu, unlike the dock (edge-anchored, fixed direction), **chooses its own open
direction** per right-click — items low in the launcher flip the menu up so it stays on screen
and the fixed Cairo arrow still points at the item (`compute_bounds` vs root height, 0.65
threshold). **There are no more native `Gtk.PopoverMenu`s in the shell.**

### 15. Overlay scrollbar grew on pointer proximity and ate right-edge buttons — RESOLVED (2026-08-03)
GTK expanded the overlay slider on **proximity** (it adds `.hovering`/`.dragging` itself, not
the CSS `:hover`), so the bar reached toward the very control the user was aiming at — the NC
cards' close ✕, then the clipboard rows' ✕. CSS could never win it: Adwaita's
`scrollbar.overlay-indicator.hovering slider` beat every in-process override, its base slider
rule carries `border: 4px solid transparent` (8px of invisible width) that takes over exactly
when hovered, and `set_can_target(false)` was useless — proximity expansion is independent of
event targeting. Anchoring the bar flush to the wall was mitigation, not a fix.
**Fixed by `NidaraScrolled`** (`lib/nidara-kit/scrolled.ts`): `vscrollbar_policy: EXTERNAL` so
no scrollbar widget exists, plus our own fixed-width bar (transparent hit lane + 5px thumb)
that **still drags** — a first pass made it non-interactive and the user rejected that as a
regression; the drag was never the problem, the *growth* was. A second pass laid the bar out
with `margin_top`/`height_request` and produced a lagging drag plus flicker/ghosting, because a
scroll position is not a layout property (details in design-system.md); the bar is now a single
stationary DrawingArea that only repaints. Migrated everywhere including
windows: clipboard + CC detail, NC, Assistant transcript, all Settings pages, app grid. Their
`scrollbar` CSS blocks are deleted and `overlay_scrolling: false` is gone — don't reintroduce
either. See design-system.md, "Any ScrolledWindow". Same root as #9 (Adwaita loaded in-process).

### 16b. Adwaita button classes — RESOLVED, sweep complete (2026-08-02)
`widgets/vpn.ts`, `widgets/bluetooth.ts` and `widgets/screenshot.ts` all build `NidaraButton`s, and
connect/disconnect follows the Settings pages' intent mapping (connect = `primary`, **disconnect =
`secondary`, not `danger`** — it is reversible). `widgets/volume.ts` and `settings/pages/Widgets.tsx`
lost vestigial `flat`s riding along with `settings-icon-btn`, which already owns that look and is
unscoped.

The last holdout — `volume.ts`'s "set as default" text link (`["flat", "compact-btn"]`) — closed the
same day by **adding the size axis the swap needed**: `NidaraButton({ size: "compact" })` →
`nidara-btn--compact`, orthogonal to variant/pill/icon, one step down the ramp ($fs-caption, ~24px).
The link is now `ghost` + `compact`; `button.compact-btn` was deleted from `_control-center.scss`.
The vocabulary decision and its two guard rails (compact is editorial, not a fitting tool; the
modifier must stay declared LAST in `button.nidara-btn`) are written up in `design-system.md` —
read that before adding a third size.

Residual, deliberate: `button.flat` stays in `_control-center.scss` with **no author-side consumers**,
as a defensive normalizer for GTK composite widgets that carry `.flat` internally (night-light's
`SpinButton`). Deleting it would silently hand those internals back to Adwaita inside the panel. Not
debt to pay down; just don't write `flat` in page code.

NOT to be confused with `.nidara-seg-btn.suggested-action` (screenshot/screenrecord mode rows): there
the Adwaita class is not a button style but the SELECTED marker of a segmented control, and
`_components.scss` owns that rule. Legitimate, leave it.

### 18. ✅ CLOSED — the app grid left the dock's window, and the coupling that kept it there was TRADED, not lost (2026-08-09)

**What this entry used to say, and it was right at the time:** the grid was implemented inside the
dock window (`DockCore.tsx`, closure var `appGridPanelOpen`, exposed as `toggleAppGridPanel` /
`isAppGridPanelOpen`) rather than as a `Status.ts` overlay, **deliberately** (owner, 2026-06-20),
because launching it also **revealed the dock** — the way to reach the dock when auto-hide or a
fullscreen window had put it away. It warned: don't "fix" this by moving it into Status.

**It was not fixed; it was PRICED.** The owner asked for the move once the bill was named: Hyprland
charges layer blur by the surface's BOX, so a guest that can paint anywhere forced the dock to hand
back its whole monitor-sized region for as long as the grid was up (`DockAxis.ts` had a
`st.appGridPanelOpen` branch in each axis that did exactly that, plus an `appGridPainting` flag so
the close animation kept it). The §46 saving vanished at the busiest moment on screen. Told that
the reveal was the price, the owner chose the region — **"prefiero optimizar antes que mantener
eso"**.

**What shipped.** `surfaces/app-grid/AppGridWindow.ts`: its own OVERLAY layer surface per monitor,
namespace `nidara-app-grid`, UNMAPPED while closed. Measured on the real shell: it declares
**1110×834 of 2560×1440** (~25%) while open, and the dock now declares its pill rect in **every**
state — every `apply()` in both axes passes a blur rect, there is no branch left that clears it.

**Three things the move made possible or necessary, none of them optional:**
- **It IS a Status overlay now** (`status.app_grid_open`), because the dock coupling was the only
  thing keeping it out. That closes this entry's own "accepted consequence": the grid could sit open
  behind the Control Center, and now the exclusion is mutual both ways (verified live). `dumpState`
  reads the property; the window-scanning `isAppGridOpen` accessor in `app.ts` is gone.
- **The CSS scope moved with it** — `_app-grid.scss`, `_workspace.scss`'s shared block, and BOTH
  neutralization lists in `_reset.scss`. See §56: this is also how that file's half of §56 closed.
- **A Hyprland layer rule is not optional for a new namespace.** `nidara-app-grid` needs
  `blur + blur_popups + ignore_alpha` or the panel renders as unblurred glass. It keeps the DOCK's
  `0.04`, not the bar's `0.01`: 0.04 is what it has been blurred at all along, and the reason the
  dock is not at 0.01 is app ICONS haloing, which is most of what this surface paints.

🔑 **A coupling documented as "deliberate, don't fix" is a decision with a price nobody has quoted
yet.** This entry told three agents not to touch it and none of them asked what it cost. The move
took an afternoon once the question was "what does the reveal cost?" instead of "should the grid be
in Status?".

⚠️ **What was actually given up, so nobody re-adds it by accident:** Super no longer reveals the
dock. Two things soften it and both are verified live — the dock's windows are **peers** in the
grid's focus grab (its icons still launch with the grid open, and clicking one does not dismiss),
and with auto-hide on, an edge hover still slides the dock in **while the grid stays open**.

🔑 **Moving a surface into `Status` is THREE edits, not one, and the other two fail in silence**
(both found the same day, one by the user and one by chasing it). A new overlay property needs:
the setter + `EXCLUSIVE` map (obvious), **`isAnyOverlayOpen`** (it is the first line of the bar's
empty-strip dismissal handler AND what stops `AgentService` popping the island over something the
user opened — the grid was missing from both), and **`dismissOverlays()`** in `Bar.tsx` (only once
the bar is a grab peer, but then mandatory). Symptom of the first miss: the empty bar strip
dismissed every overlay except the new one, from the same pixel.

⚠️ **A grab CLAMPS pointer focus, so the peer list decides who can be HOVERED, not just clicked.**
The grid shipped with only the dock whitelisted and the bar's capsules went dead — user-caught
within the hour. Peers are now bar + island + dock, the set the bar and island already granted each
other.

⚠️ **Multi-monitor is unchanged, which means still imperfect.** Each surface takes its own focus
grab and there is one grab compositor-wide, so on two monitors the second open evicts the first and
closes it. That was already true of the two docks, and it is true of the island today — see the
`setModal` call in `Bar.tsx`. Not a regression; not fixed either.

### 19. Shipped default config was a personal snapshot — RESOLVED
The seeded `defaults/*.json` were a dump of the maintainer's personal config, not curated
defaults (caught by the clean-VM first-run test, 2026-06-20). **PR #27 curated `appearance.json`**
(accent → blue, iconTheme → Papirus, transparency → a deliberate 0.5 — was a slider-derived float)
and added the packaging that made it resolve: `papirus-icon-theme`/`adwaita-icon-theme`/`xdg-utils`,
the default file-manager association (`xdg-mime` `inode/directory` → nautilus, else the dock's Files
item `xdg-open`ed a terminal), and a wallpaper-on-first-run fallback in `hyprland.lua` (awww-daemon's
cache is empty on a fresh box). *(That fallback was itself replaced on 2026-07-26 — it raced the
daemon's async cache restore and could permanently overwrite the user's wallpaper with the shipped
default; see architecture.md "Wallpaper at login: never trust awww's cache".)*
**Now fully resolved (bar/CC placement):** `defaults/widgets.json` and `defaults/cc_layout.json` were
**deleted** — bar/CC placement no longer ships as a personal dump. It comes from the shell's **code
defaults** (`DEFAULT_PLACEMENT` from each widget's `defaultInBar`/`defaultInCc`, + `CC_DEFAULT_ORDER`,
both in `widgets/index.ts`), which are version-controlled, reviewable and **hardware-adaptive**:
- **Bar status cluster** = `defaultInBar: true` on `wifi`, `battery`, `volume`; the bar's hardware
  gate (`widgetAvailable`) prunes absent ones (desktop → no battery, etc.).
- **CC default** = universal tiles seeded in `CC_DEFAULT_ORDER` (media, dark_mode, focus, volume,
  cpu_memory, calculator) + hardware-adaptive tiles (`wifi`, `bt`, `brightness`: `defaultInCc` true
  but **not** in the seed) that `syncCCLayout` appends to a free cell **only when the hardware is
  present**. The load-bearing rule: never seed a hardware-gated tile, because `CCLayoutManager.remove()`
  does NOT reflow, so a tile removed on a hardware-less box would leave a hole (see the comment on
  `CC_DEFAULT_ORDER`). Off-by-default-but-addable (`defaultInCc: false`): ethernet, vpn, clipboard,
  screenshot, screenrecord, night-light.
⚠️ **Superseded 2026-09-28 — the "load-bearing rule" above no longer holds.** `CC_DEFAULT_ORDER`
became `CC_DEFAULT_LAYOUT` (ids + sizes), and the default grid is no longer saved on first run: it
is re-packed from that list whenever the CC's members change, until the person moves or resizes a
tile (`CCLayoutManager` "Two modes"). A missing hardware tile is skipped, so it leaves no hole and
hardware tiles may be listed anywhere — Wi-Fi now opens the grid. Defaults also changed that day:
Bluetooth and screen recording off the bar; screenshot and recording in the CC; CPU/memory out.
The runtime `~/.config/nidara/{widgets,cc_layout}.json` are still written by the managers once the user
customizes; only the shipped seeds are gone. NB `defaults/region.json` is NOT seeded from the repo
(install.sh derives it from the system locale), so it was never part of this.

### 20. ✅ CLOSED — AstalHyprland was removed (2026-06-20 → 2026-08-17)
AstalHyprland was completely eliminated from the codebase on 2026-08-17, replaced by native
`core/hypr-ipc.ts` and `core/HyprlandState.ts`. The startup assertion noise is gone with the library.
On a clean boot into an empty workspace, `libastal-hyprland` previously logged at startup `Json-CRITICAL …
json_node_get_string` + `astal_hyprland_hyprland_get_client`. With native socket communication,
this dependency failure mode no longer exists.

### 22. ✅ CLOSED — duplicate of #71 (2026-06-22 → 2026-08-17)

Found in the clean-VM nivel-3 sweep with `fake-wifi.sh`: a shell that started with no Wi-Fi device
never noticed one appearing later. Correctly guessed at the time ("init-time device binding in
`libastal-network` rather than a `device-added` subscription") and then re-found from the other end
in **#71**, which carries the diagnosis, the fix and the verification. Read that one.

### 23. `appearance.shellAppearance` covers the WHOLE shell skin — RESOLVED (2026-06-23)

> ⛔ **Superseded 2026-09-29 (#676): the pin itself is removed.** The adaptive glass (#673) keeps every surface legible and the bar row reads its skin from its backdrop, so the pin's reason — legibility — is gone. Read what follows as history; design-system.md → "Which skin each shell surface wears" is the current model.
The pin now applies to **bar + dock + every overlay** (CC/NC/Prism/system menu/overview/app grid), not just
bar/dock. App-mode windows (Settings `nidara-settings-window`, About `nidara-about`) are **excluded** — they
follow the system/app mode like any app. Mechanism: `generateChromeTokenScope` scopes
`window#nidara-bar *, window#nidara-dock *` (overlays live inside those windows; Settings/About are separate
toplevels), and `SquircleContainer` defaults `chrome:true` (= shell skin). The old "transient bar surfaces
excluded" caveat is gone — the expansion panel + system menu live in the bar window, so they follow the pin
now. No opacity floor (WYSIWYG). See `design-system.md` → "Shell-skin appearance & opacity".

### 24. Unified surface-appearance + opacity coherence — RESOLVED (2026-06-23)
The coherence redesign landed and was verified live. **Done:**
- **Appearance pin → whole shell** (see #23): the user chose to KEEP the pin (shell skin independent of app
  mode) over the simpler "shell = app mode"; it now covers all shell surfaces except Settings/About.
- **Opacity model rebuilt.** The three confusing sliders (`transparency`/`shellOpacity`/`dockOpacity`, one
  inverted, plus a surviving 0.40 light-mode floor) → **one "Glass" master + an "Advanced" disclosure** over
  four plain-opacity surfaces `barOpacity`/`overlayOpacity`/`dockOpacity`/`windowOpacity` (range [0.05,0.80],
  **floor removed entirely** — WYSIWYG). `windowOpacity` = the Settings/About CSS token path (`--nidara-bg`/
  materials/popovers in `nidaraVars`); the Cairo surfaces use the other three via
  `SquircleContainer({ opacityRole })` / `DockAxis`. `setGlassOpacity` is the master. See `design-system.md`.
- **Adwaita colour leak fixed** (#9): `button, calendar { color: var(--nidara-text) }` in `_reset.scss`.
- **Dead code removed** (#25): tint subsystem + orphan tokens.

**Phase 3 (legibility polish) — DONE 2026-06-23 (built + typecheck/build green; live-verify pending the user's reload):**
- **Washed-out light-mode text — FIXED.** `nidaraVars` now ramps `--nidara-text-secondary`/`-dim` to
  `rgba(fg, 0.85/0.72)` in light (was a flat 0.8/0.6); dark keeps 0.8/0.6. Propagates to the pinned shell
  skin automatically because `generateChromeTokenScope` reuses `nidaraVars(chromeIsDark)`.
- **Slider track now follows the surface skin — FIXED.** New `Theme.surfaceIsDark(widget)` (ThemeManager)
  resolves dark/light by the widget's root window name (`nidara-bar`/`nidara-dock` → `chromeIsDark`, else
  `isDark`); `nidara-kit/slider.ts` track uses it. Redraws on `Theme "changed"` (slider already subscribes).

**Residual (NOT Phase 3 — product decision / cosmetic, left as-is):**
- **Tray icon coherence (partly unsolvable).** Symbolic tray icons follow the theme/pin; pixmap-only ones
  can't (inherent to SNI — `core/tray.ts` decodes the ARGB32 pixels the app sent, and pixels have no
  theme). A uniform policy is a product decision, not a bug.
- Minor drift: `_base.scss` static `--nidara-bg: rgba(30,30,30,…)` vs the engine `rgba(36,36,36,…)` (only the
  instant before tokens load).

### 25. Accent-tint subsystem is dead code — RESOLVED (deleted 2026-06-23)
The "tint" feature (wash CC / app-grid panels with the accent colour) was wired end to end but had **zero
entry points** (no Settings UI, not in `config-entries.ts`, no IPC; defaults `0`/`false` → `generateTintCss`
always returned `/* No tint */`). **Deleted** in the theming-audit cleanup: `TintPanels`, `tintStrength`,
`tintPanels`, `PANEL_SELECTORS`, `generateTintCss` (NidaraTheme.ts) + `tintProvider`, `_lastTintCss`,
`refreshTintCss`, `setTintStrength`/`setTintPanel`, the getters, the imports, and the persisted keys in
save/load (ThemeManager.ts). Same pass removed other emitted-but-unconsumed tokens (verified 0 consumers
tree-wide): the `@define-color fc_*`/`sidebar_*` named colours and the `--nd-accent`/`--nd-transparency`/
`--accent-color`/`-bg-color`/`-fg-color` custom props (the `--accent-<key>` swatch palette and the libadwaita
`accent_*` bridge were KEPT — both have live consumers). Typecheck + build green. **Rule:** don't reintroduce
an accent-panel tint (or any token) without a real entry point — a Setting/`config-entries`/IPC — wired at the
same time. Side effect: the duplicate alpha/popover computation in `generateTokenHeader` is gone, so the
light-mode opacity floor now lives in exactly ONE place (`nidaraVars`) — see #24.

### 28. Settings → App Icons row is cramped — RESOLVED (2026-07-09)
Each row in Settings → Apps → **Installed Apps** (renamed from "App Icons") now drills into its
own subpage via `nav.pushSubpage` (`apps/icons/{id}` → `buildAppIconDetailPage`), replacing the
old modal dialog. The detail page applies instantly (choose image / restore, no Apply/Cancel),
mirroring the pattern already used for the Bar page's launcher icon. It's also the intended stable
surface for **future per-app settings** (window rules, default workspace, gaming profile,
autostart, permissions…) and for an agent to write per-app overrides — add another `listGroup` to
`buildAppIconDetailPage` when the next one lands. Row subtitle changed from the resolved icon
name/path to `app.id` — meaningful for a general app list, and the icon internals don't belong
there anymore now the page isn't icon-only. See memory `project_settings_apps_page`.

### 29. Ghost descenders on list mutation — ✅ RESOLVED at the root 2026-08-11 (#123 + #124)
Kept because the WRONG diagnosis held for a month and is easy to arrive at again.

**Symptom:** on `invalidate_filter` (App Icons / Installed Apps, the Autostart app picker) and
on ROW REMOVAL from a plain `.nidara-list` (deleting entries in Settings → Apps → Autostart),
GTK4 left the descender ink of `y/g/j/p` behind hidden rows and clipped it on visible ones.

**What it was read as:** a GskGL damage/re-raster bug. Every geometry-neutral attempt failed —
`queue_draw` at any scope, swaps, rebuild-fresh-rows, opacity toggle — and padding "fixed" it
by cutting the tail off. The shipped workaround grew one list's line box
(`.apps-list .nidara-row-subtitle { line-height: 1.35 }`), which is why it never reached the
row-removal trigger at all.

**What it was:** the LINE BOX was wrong. The font's ascent/descent were unrounded, so the box
the toolkit reported did not contain the ink it drew; any re-layout repainted the box and left
the rest on screen. The same defect shaved the tops of flat glyphs (T E F H I L) DE-wide —
"the T is cut but the G is not" was the same bug wearing different clothes. Fixed in #123
(`gtk-hint-font-metrics` + whole-pixel font sizes, see design-system.md); the line-height came
out in #124. Both triggers verified after: the filter cycle by pixel diff, the row removal by
the user on real hardware.

🔑 **The transferable lesson:** when ink survives a repaint, suspect the BOX before the
compositor. A widget whose reported geometry is smaller than what it draws produces damage
that cannot cover its own output, and no amount of invalidation from our side fixes it.
⚠️ And the trap that made this expensive: **hover re-render and window resize both clear the
ghost**, so an interaction-driven check reports a pass it did not earn. Park the pointer, or
have a human look.

### 30. ✅ FIXED — Form-dialog primitive in nidara-kit (2026-07-10 → 2026-08-20)

Built `showNidaraFormDialog` (`FormDialogHandle`, `FormResponse`, `NidaraFormDialogOpts`) in
`ui/lib/nidara-kit/form-dialog.ts`. Encapsulates undecorated floating-glass `Gtk.Window` chrome,
heading + optional subtitle, arbitrary content slot, horizontal separator, and `.nidara-alert-buttons`
footer with dynamic response sensitivity and labels (`setResponseSensitive`, `setResponseLabel`).
Migrated both Add User and Change Password dialogs in `Settings → Users` (`ui/shell/surfaces/settings/pages/Users.tsx`)
from unstyled raw `Gtk.Window`s onto `showNidaraFormDialog`.

### 35. ✅ RESOLVED — Focus & Tab-Aware Island Media Mutation (2026-07-19 → 2026-08-21)
Implemented in `surfaces/island/IslandActivities.tsx` (`mediaActivity`, `isPlayerForeground`, `isBrowserClass`).

The capsule's compact content only fronts the media player when playback is active AND the player
is running in the background. If the user focuses the native media app (e.g. Spotify, VLC), or focuses
the active playing tab in a web browser (matching `player.title`/`player.artist` against the browser's
window title), the capsule leaves the front for the workspace dots. When playing in a background browser
tab (e.g. YouTube while browsing PRs), the capsule recognizes the tab divergence and presents the compact
widget. Re-arbitrates live on `HyprlandState` "changed" and "title-changed" signals.

### 36. ✅ RESOLVED — Built-in Assistant v1 (2026-07-20 → 2026-08-20)
Brain (`bin/nidara-agent` + Settings → AI picker + keyring) and face (`core/AgentService.ts`
+ island **Agent mode** `surfaces/island/AgentIsland.tsx` `ISLAND_AGENT`, `agent` activity priority 25,
`Super+A → toggleAgent`, SCSS in `_bar.scss`, `island.agent.*` i18n) are both implemented and verified.
Residual items resolved:
- (a) Per-provider model memory in `ai.json` (`brainModels`).
- (b) Conversation context cap and transcript persistence (`MAX_PERSISTED = 120`).
- (c) Tool failure chip styling (`.agent-tool-fail`) and error dots (`.agent-error-dot`).
- (d) User turn alignment (`halign: Gtk.Align.END`) and bubble wrapping.

### 37. ✅ RESOLVED — `NidaraScrolled` in nidara-kit (2026-07-21 → 2026-08-20)
Built in `ui/lib/nidara-kit/scrolled.ts` (`NidaraScrolled`), owning the reserved hit lane (12px), stationary
DrawingArea painting (gesture drag coordinates are stable; zero layout looping), corner insets (`cornerRadius` +
`cornerInset`), and Adwaita hover growth suppression. Adopted across all scrollable surfaces in the desktop
(`AppGrid`, `NotificationCenter`, `AgentIsland`, `Settings`, `AppIcons`, `Autostart`, `clipboard`, `window`, and
`IslandGrid` detail panels).

### 41. ✅ FIXED — Keyring write timeout in Settings → AI (2026-07-26 → 2026-08-20)
Fixed in `surfaces/settings/pages/Ai.tsx` (`storeKey`, `clearKey`).

`storeKey` and `clearKey` now wrap asynchronous libsecret operations in a 12-second timeout guard
(`GLib.timeout_add` / `GLib.source_remove`). If `gcr-prompter` or the Secret Service hangs on an unlock
prompt or fails to respond, the operation is safely aborted, the UI (`saveBtn` / `clearBtn`) is re-enabled,
and a failure message is displayed in `keyStatus` instead of leaving the button disabled forever.

### 45. ✅ RESOLVED — `sameApp()` consistency enforced in CI (2026-08-01 → 2026-08-20)

`bin/nidara-{a11y,act,click,type}` each carry standalone copies of `sameApp`/`nameTokens`, and
`ui/shell/core/app-search.ts` implements the TypeScript counterpart for launcher search.

To prevent silent drift, `scripts/ci/same-app-check.mjs` was added to CI: it extracts the live
implementations directly from all four helper scripts and `app-search.ts`, asserts source and logic
parity, and executes a canonical test matrix of application name pairs (camelCase, digit seams,
reverse-DNS, packaging prefixes, and negative non-matches) across every implementation.

---

### 48. ✅ RESOLVED — Art rounding unified as THUMB_RADIUS_RATIO in squircleThumb (2026-08-03 → 2026-08-20)
Unified in `ui/shell/common/DrawingUtils.ts` (`squircleThumb`).

`squircleThumb` now defaults `radius` to `THUMB_RADIUS_RATIO = 0.25` (25% macOS squircle ratio applied
to `Math.min(w, h)`, with a 6px floor and `RADIUS.md` (16px) ceiling). Callers across `widgets/clipboard.ts`
and `NotificationCenter.tsx` (`createHeroWidget`, `createExpandedHeroWidget`) consume the default ratio
instead of hardcoding disparate pixel radii.

### 49. ✅ FIXED — The bubble menu is unified as GlassBubbleMenu (2026-08-03 → 2026-08-20)

Extracted into `common/GlassBubbleMenu.ts` (`GlassBubbleMenu`), encapsulating popover chrome,
Cairo glass bubble drawing, margin/halo calculations (`rowInsetFor(RADIUS.lg)`), and Theme
invalidation tracking. Adopted across all three surfaces: `DockItem.tsx`, `AppGrid.tsx`, and
`widgets/media.ts`.

`DockItem.tsx`, `AppGrid.tsx` and `widgets/media.ts` previously built the same popover by hand:
`new Gtk.Popover` → `Gtk.Grid` → a `DrawingArea` painted by `paintGlassBubble(…, { radiusMax: 16 })`
→ a `nidara-menu` rows `Gtk.Box` → a `Theme.connect("changed")` redraw (plus its disconnect
bookkeeping) → `set_child`/`set_parent` → `sideFor(position)` for the arrow side → a layout
function putting `BUF + PAD (+ ARROW_H on the arrow side)` on four margins. Unifying this into
`GlassBubbleMenu` ensures any future bubble menu reuses the shared component and tokens.

### 50. The dock froze its reconciliation under any overlay — FIXED (2026-08-04)
`DockCore.update()` began with `if (menuState.openCount > 0 || status.isAnyOverlayOpen) { needsUpdate
= true; return }`. The menu half is real (rebuilding the item row under an open context menu shifts
the tree the menu is anchored to — the "ghost menu"). The overlay half was a **perf guess from April
2026** ("skips full update() cycle when isAnyOverlayOpen to reduce GPU/CPU load", commit `0484c5c7`)
resting on the premise that an overlay consumes the screen. That premise was never true: CC, NC,
search, the system menu, the island and a bar expansion all live in the BAR's window and none of them
covers the dock — while the app grid, which does cover it, lives in the dock's own window and was
never in this guard (§18).

It became a user-visible bug the moment an overlay could stay open for minutes. `island_mode` counts
as an overlay, and the Assistant holds it for a whole conversation, so **every app the agent launched
got no dock icon until the user closed the island** (user-reported). Measured before the fix: open
the CC → `nidara-ipc launchApp org.gnome.Calculator` → window on screen, no dock icon; close the CC
→ icon appears. There was also a hidden 100ms retry loop for the whole time an overlay was open
(`update()`'s `finally` re-arms whenever `needsUpdate` is set, and the re-run hit the same guard).

Fixed by dropping the overlay clause; the `notify::cc-open`/`nc-open`/`prism-open`/`system-menu-open`/
`island-mode` listeners went with it, since they existed ONLY to flush the update the guard had
deferred. **Don't re-add an overlay guard here.** If dock rebuild cost ever needs paying down, the
lever is the rebuild itself (`widgetCache`, create-before-destroy), not suppressing correctness while
a surface the user is looking at is open.

### 53. ✅ CLOSED — every modal surface is on the focus grab, and it is the ONLY mechanism (2026-08-05)

`hyprland-focus-grab-v1` landed via `lib/nidara-wl` + `common/FocusGrab.ts`. **Migrated:** every
overlay in the bar's window (CC, notification centre, system menu, Prism, bar expansion) under ONE
grab on that surface, the Activity Island under its own, and the app grid under the dock's — and the
bar and island **whitelist each other's surface**, so capsule switching stays one click in both
directions. **Both catchers are GONE, and so is the layer-shell `EXCLUSIVE`/`ON_DEMAND` path they
backed** (2026-08-05): the protocol + libnidara-wl are a HARD REQUIREMENT, and their absence is a
loud `console.error` rather than a silent degrade — the user's call, so that a failure is seen
instead of being quietly covered up. Mechanism and traps in `architecture.md` → "Focus grab".

⚠️ **Deleting the fallback was a second pass, and the half-migrated state in between was misleading**
(2026-08-05). With the catchers gone but `EXCLUSIVE` still wired, the "fallback" gave the keyboard
and no dismissal — working enough to look intentional. It also hid a real defect: `Bar.tsx`'s
`islandGrabbing` still read `island.needsKeyboard()`, correct under `EXCLUSIVE` (only typing modes
took input) and wrong under a grab (every mode takes one, and a grab clamps POINTER focus), so an
ambient island mode held the pointer while `inputYield` reported no holder and computer-use clicks
would land on the island. 🔑 **When a mechanism is replaced, the leftover branch is not free
insurance — it is a second set of assumptions that stops being audited.**

The first live round produced three bugs worth knowing about, all fixed (2026-08-05) and all from the
same two roots: **the single grab had two independent owners** (fixed with ownership tokens +
notifying the evicted owner) and **removing the catcher removed the accidental full-screen input rect
that was covering panels GTK had not laid out yet** (fixed with `onAllocated` on both revealers).
Neither is a focus-grab quirk as such — they are what the catcher had been hiding.

**What is left, and why it is not just more of the same:**

- **Workspace switching from a shell surface goes through ONE method**,
  `HyprlandState.focusWorkspaceFromShell` — the app grid's strip and the island's workspace overview
  both call it, so they cannot drift apart again. It now just forwards to `focusWorkspace`, and is
  kept as the single door rather than inlined. The history is worth having: under `EXCLUSIVE`
  Hyprland refused to move window focus at all, so switching first landed you on a workspace with
  nothing focused, and the surface's later release made `refocusLastWindow` answer with the window
  you came from — dragging that workspace back over you (measured closing the grid from the dock
  button: `5 → 1 @425ms → 5 @454ms`). ⚠️ **A window on the target did not save you** (the "only empty
  targets bite" read predates the grid), and correcting it afterwards is what the user saw as the
  workspace animation setting off and changing its mind. 🔑 The fix was ORDER — hand the grab over,
  then switch — and a compositor focus grab has nothing to hand over, because it never refused focus
  moves in the first place. That is why the `drop`/`retake` lending pair is gone.
- ✅ **The app grid was the last surface to migrate.** It was held on layer-shell `EXCLUSIVE` by its
  `Gtk.Popover` context menus, which take the same single compositor grab slot — unblocked once
  `FocusGrab` learned to SUSPEND a lease for the life of a popup. Verified by injection: the grid
  takes the keyboard with the surface at NONE (`wtype` lands in its search entry), a right-click menu
  no longer dismisses it and the lease is retaken when the menu closes, an outside press dismisses
  and hands the window back, and the workspace strip switches cleanly.
- **All three surfaces now set layer-shell keyboard interactivity exactly ONCE, to `NONE`, at init**
  (bar, island, dock). If you find yourself calling `set_keyboard_mode` anywhere else, that is the
  bug: `EXCLUSIVE` re-adds the surface to `m_exclusiveLSes` and hands back the focus refusal the
  grab exists to remove.
- `core/InputYield` and `HyprlandState.afterGrabRelease` **do not die with the fallback**. A grab
  clamps POINTER focus to the grabbed surface, so computer-use still cannot reach the app it was
  aimed at until every holder lets go; all three surfaces route through `inputYield`, and a yield
  now drops the grab outright (with its dismissal) for the length of the truce. `afterGrabRelease`
  stays because `refocus()` runs on the compositor's clock, not ours — a focus-grab release is not
  double-buffered, so what it waits for is the announcement, not the old ~12 ms commit race.
- `cc_edit_mode` deliberately takes NO grab: it is the one open state that leaves the desktop
  interactive, and a grab would take that away. Do not "fix" the inconsistency.

**Do not migrate the dock's own menus.** They are popovers by design (the `#14` glass rows), so they
are the *other* side of the slot collision, not a candidate.

### 54. ✅ CLOSED — the overview's tile geometry was STALE while its capture was FRESH (2026-08-06)

Real thumbnails landed (`WindowCapture` + `WindowThumbnail`) and exposed a pre-existing bug the flat
schematic tiles had been hiding: resize a window under tiling and its thumbnail came back
**squashed**, because the capture reflects reality and the tile it was painted into did not.

**This entry asked which of two causes it was — a stale cache, or a "changed" that never fires. It is
neither, and both: they have one root, and it is that Hyprland emits NO event for a resize.** Not
one. The whole `socket2` list (0.56) carries `movewindow` (a *workspace* change), `openwindow`,
`closewindow`, `changefloatingmode`, `windowtitle`… and nothing geometric. So there was no signal to
re-sync on, and the cached list held whatever the last unrelated event happened to leave behind.
Measured, not reasoned: closing a third window on a tiled workspace left Telegram cached at **858 px**
wide against a real **1722** — `closewindow` is the one window event AstalHyprland handles *without*
re-reading the rest of the list.

**Fix:** `HyprlandState.readGeometry()` — a coalesced one-shot `hyprctl clients -j` — handed to
`SchematicHandle.sync(geom)` for that pass only, and awaited *before* the captures are requested (the
tile size is what a capture is sized to). Deliberately not cached anywhere; the reasoning, including
why a stored snapshot would eventually be *worse* than the cache it was meant to correct, is in
`architecture.md` → "Window GEOMETRY is the one piece of window state that no event announces".

Fixed alongside it: the overview's startup layout pass was firing a capture per window for a surface
nobody was looking at, and every one failed with `buffer_constraints` — the shell was starting, its
bar and dock were claiming their exclusive zones, and those windows were being resized underneath a
session that had just advertised the old size. `refresh()` now arms capturing, so nothing captures
until a surface says it is opening.

⚠️ **Residual, not worth fixing until something asks for it:** a capture taken *while* a window is
being resized can still fail with `buffer_constraints`, and the shim does not retry. Nothing in
flight resizes windows any more; a live switcher would.

### 55. ✅ CLOSED — the wallpaper IS the workspace backdrop (2026-08-06)

`WorkspaceSchematic`'s canvas painted a flat `rgba(0,0,0,0.3)`; it now paints the wallpaper actually
in use, dimmed by `WP_SCRIM` and clipped to a proportional rounded rect. Mechanism and rules in
`architecture.md` (the schematic's backdrop). Answering the cost question this entry opened with:

- **One decode for the whole shell**, shared by five overview cards and the app grid strip —
  `WallpaperManager.preview`, bounded to 960px = **2.07 MB measured** (vs ~33 MB for the 4K
  original), decoded **in a worker thread in 47 ms**. The naive per-tile decode was indeed the wrong
  version; reusing awww's image was not possible (awww paints in the compositor, it hands nothing
  back), so a bounded decode of our own is the answer.
- **One-shot, so the continuous-GPU rule is not engaged**: it is a pixbuf painted by an existing
  Cairo `draw_func`, not an animation.
- Because it costs nothing *per surface*, it is deliberately **not opt-in** the way captures are.

### 56. ✅ DONE (2026-08-07 → 2026-08-10) — unscoped partials; commandment 2 was never two-thirds kept

✅ **Follow-up closed the same day: the misleading `cc-*` vocabulary is renamed.** Three families
whose prefix claimed the Control Center owned them are now `nidara-atomic-*`, `nidara-media-*` and
`nidara-detail-*` — the rule and the survivors are in `design-system.md` ("A class prefix names its
OWNER"). It is worth knowing WHY this was debt and not tidying: the `cc-` prefix is what made
`.cc-media-*` look at home inside `_control-center.scss`'s `#nidara-bar` block, which is the bug
below that ran for months. **A name that misfiles a rule in a reader's head eventually misfiles it
in the sheet.** Verified by a compiled diff (new names normalised back → `style.css` byte identical),
`scope-audit` green on all six windows, and typecheck.

✅ **And `_dock.scss`'s `&>box` closed the same day** — measured dead, deleted, and the note that
warned about it corrected (see the sixth-dead-selector entry below; it was wrong).

✅ **And the last item closed 2026-08-10 too**: the four kit classes with no consumer turned out to
be TWO things, not one — three opt-in aliases whose element half is fully live (zero consumers is
their expected state), and `.nidara-tile`, an unfinished increment, now deleted. **§1 is the entry;
this line used to lump all four together and point at a list §1 no longer has.**

⚠️ **The scoping work left a casualty of its own, found 2026-08-10: the kit's alert dialog.**
`showNidaraAlert` builds its own toplevel `Gtk.Window` (transient, therefore a SIBLING root), and
its rules sat at column 0 in `_settings.scss` from 2026-05-24. #97 wrapped that sheet and swept them
inside, compiling `window.nidara-settings-window window.nidara-alert-dialog` — unmatchable — so
Bluetooth pairing, the Display resolution confirm and Delete user rendered as raw GTK for three days
(footer buttons `4 9` against their declared `14 16`, heading at weight 400 not 600; the entry alone
looked passable because the global `entry` rule in `_components.scss` caught it). Now `_alert.scss`
with its own root, the same shape `.about-*` got in the same sweep.

🔑 **Both casualties of #97 are the same lesson from opposite sides: wrapping a file changes the
meaning of what was inside it.** `_app-grid.scss` was an `&` that re-expanded; this was a second
WINDOW that happened to be filed in the sheet. And this one hid better — `.about-*` was in
`_bar.scss` "only by position", obviously misfiled, while the alert dialog is *called only from
Settings*, so filing it there looked correct. **Ask which window a widget IS, never which window
opens it.** `scope-audit.mjs` grew a pass 2 for the shape (a window scope root in non-initial
position is impossible by construction) precisely because pass 1 could not see it: it attributes
every `nidara-kit` class to Settings, so it read the dead rule as reachable and passed.

**Closed 2026-08-10 with `_bar.scss` + `_dock.scss`, the last two.** Earlier stages:
`_control-center` and `_prism` → the bar's window; `_settings` → its own; `_workspace` → **split
across two** windows (see below); `_app-grid` on 2026-08-09, by a route this entry did not foresee —
the grid got a WINDOW of its own (§18), so it is scoped to `#nidara-app-grid,
.nidara-app-grid-window`, not to `#nidara-dock` as planned here.

**"~10 rules" was wrong — measured 2026-08-09 at ~37** (`_bar.scss` 34, `_dock.scss` 3), and the
count was the least interesting part. What the final pass actually found:

🔑 **The window a class lands in is not the folder its TSX lives in.** `Bar.tsx` builds the capsule
row and hands it to `islandWin.mount()`, so `.bar-center` renders **only** in `#nidara-island`;
`.bar-centerbox` is built twice and needs both scopes (deliberately — `islandRow` reuses the class
so the 8px top margin and 40px row height come from one rule instead of a constant duplicated across
two windows); `.workspace-dot` is island-only, since `makeWorkspaceDot` is called from the island and
from the overview, which is mounted inside the island. Filing any of them under `#nidara-bar` on the
strength of the filename would have unstyled the capsule and every workspace dot, silently. The
method is grep the class → grep where its widget is `append`ed/`mount`ed.

🔑 **Two more DEAD selectors, bringing the total to five**: `#the-dock-bar` (`_dock`; no widget in the
shell carries that name) and `.bar-capsule` (`_bar`; survives only in a comment at
`surfaces/bar/capsule.ts` — it was the dead half of the tray focus-kill rule).

🔑 **A live bug fell out of the audit, in a file that was already "done".** `_app-grid.scss` had
`.app-grid-search-box:focus-within &` written inside `.app-grid-search-icon`. Correct while that rule
was top-level; after #102 wrapped the file in the window scope, `&` expanded to `#nidara-app-grid
.app-grid-search-icon` and the rule compiled to `.app-grid-search-box:focus-within #nidara-app-grid
.app-grid-search-icon` — a window nested inside a search box. The icon had stopped turning accent on
focus and nothing reported it. **Scoping a file is not a wrapper you can add without reading it**:
every parent-referencing `&` inside changes meaning. Cheap detector: grep the compiled `style.css`
for `#nidara-` anywhere other than the start of a selector.

🔑 **The reverse failure was live too, and older.** Scoping a sheet to a window it does not fully own
is the same bug pointed the other way, and `_control-center.scss` had it since #97: `.nidara-media-*`
sat inside its `#nidara-bar` block, but `widgets/media.ts`'s `buildMediaDetailPanel` is shown by the
bar pill expansion, the CC detail page **and the island's PLAYER mode** (`PlayerIsland.tsx:42`).
From the day the island became its own window the transport buttons and the source selector rendered
with raw GTK defaults, for months, silently (user-caught 2026-08-10). Fixed by giving the block both
scopes — kept window-scoped rather than made global on purpose, so the specificity balance is the
same in both windows (`.cc-island button` and `.bar-center button` are (1,1,1) and would beat a bare
`.nidara-media-*`). **Instrument, reusable:** for every class used by code that renders into a given
window, check the compiled `style.css` for at least one selector that is unscoped or scoped to that
window; classes with no CSS are Cairo-painted, classes whose only selectors name another window are
the bug. Found it in one pass over 54 classes.

**Two relocations rather than scopes**, both because the class had no surface to belong to:
`.nidara-confirm-*` (a `nidara-*` name = kit) and `.bar-popover-key/-val/-value/-icon-btn` (worn by
`widgets/`, which the USER places — bar today, CC grid today, plugin-placed tomorrow) → `_components`.
`.about-*` came out into its own `_about.scss` scoped to `window#nidara-about, .about-floating-window`:
it is a separate toplevel and was never part of the bar in anything but file position.

✅ **`_dock.scss`'s `&>box` was the SIXTH dead selector — measured and deleted 2026-08-10.** The dock
window's direct child is a `Gtk.Overlay` (`DockCore.tsx`: `win.set_child(windowOverlay)`), so
`window.nidara-dock-window > box` never matched.

🔑 **The warning this entry used to carry was WRONG, and the way it was wrong is the lesson.** It
said the redundant `windowOverlay` was tempting to remove and that removing it would make the
selector START matching — a silent behaviour change in the opposite direction. It would not:
`layout` is a `Gtk.Overlay` too (`DockAxis.ts`, both axes), so the direct child stays an overlay
either way, and that cleanup was safe the whole time. **The note was reasoned from one level of the
tree and guarded nothing for a day.** A caution written from a source read is a hypothesis, and it
gets the same burden of proof as the claim it cautions against.

🛠️ **How to settle "does this selector match anything?" — ask it, don't derive it.** Declare the
selector with a sentinel value nothing else uses (`padding: 37px`), rebuild the widget nesting on the
broadway backend (`gtk4-broadwayd :5`, `GDK_BACKEND=broadway`), walk the tree and print which nodes
came back with it. ~50 lines, no permanent script — the tree is bespoke per question, which is why
this is a technique in `dev-workflow.md` rather than a committed tool like `scope-audit.mjs`.
**Always run a control variant whose child really IS the node you are asking about**: 0 hits means
nothing until something has produced 1. Result here — control 1, today's tree 0, wrapper-removed 0.

⚠️ **A plain `Gtk.Window` probe does not stand in for a layer-shell surface**, so it was confirmed
against the running shell: `nidara-ipc queryUI .cd-layout` → `path: "GtkWindow.fullscreen >
GtkOverlay"`. `queryUI` reports ancestry for exactly this kind of question.

⚠️ **Only half the rule was provable.** `decoration, &>box { … }` kept its `decoration` half:
`decoration` is a GTK-internal **CSS node, not a widget**, so no widget-tree walk — probe or
`queryUI` — can see it, and nothing here says whether it is live. Deleting what you measured and
leaving what you did not is the honest split (same shape as `.bar-capsule`, where half a rule was
dead and half was not).

⚠️ **Nothing mechanical proves a scoping pass correct.** Compiled class coverage comes out identical
either way; a misfiled rule stays in the sheet and just stops matching. The 2026-08-10 pass diffed
old vs new `style.css` selector-by-selector (every old selector must reappear with a scope prefix and
the same body) — that catches deletions and typos, **not** a rule scoped to the wrong window. Only
looking at the running shell does. Live human validation is part of "done" for this kind of change,
as it was for #97.

**The original entry was wrong on three counts, and the corrections are the useful part:**

1. **Two of the six named files must STAY global, and are not debt.** `_base.scss` declares tokens on
   `*` — scoping breaks custom-property inheritance into every other window and popover.
   `_components.scss` is the shared widget kit (`entry`, `.nidara-*`) used by every shell window;
   scoping means duplicating it per window name. Same for `_reset.scss` and any `@keyframes` (not
   scopable in CSS at all). Commandment 2 now says so explicitly — it read as violated in six files,
   which teaches an agent to ignore one of the ten rules.
2. **The stated failure mode cannot happen.** It claimed a rule could leak "into the greeter or
   lockscreen sheets". `ui/greeter/style.scss` had **zero** `@use`/`@import` — it was standalone, and
   the lockscreen compiles that same file. No path existed. The real (and only preventive) risk is
   collision *between shell surfaces*.
   ⚠️ **Re-check this if you rely on it: since 2026-08-09 that sheet DOES `@use`** —
   `ui/lib/nidara-kit/styles/_tokens.scss` (see #57). The conclusion still holds, because that file emits
   no CSS of its own (variables plus one mixin the consumer includes), but "standalone, no path
   exists" is no longer the reason. The reason is now that the shared file is output-free, which
   is an invariant somebody has to keep.
3. **The scoped/unscoped split was inaccurate.** `_app-grid` and `_dock` were listed as scoped; both
   have top-level global rules, and `_app-grid` is almost entirely global.

**No live collision — verified rather than assumed.** Cross-referencing every class selector across
the 11 partials, the only names declared in more than one file (`.linked`, `.nidara-row-title`,
`.nidara-row-subtitle`) are all nested under a distinctive parent (`.nidara-detail-panel`,
`scrolledwindow.apps-list-scroll`). Nothing was overriding anything.

🔑 **Three DEAD selectors fell out of mapping classes to windows** — each named a window that does not
exist, so none had ever matched: `window#nidara-app-launcher` (`_app-grid`, plus two entries in
`_reset`'s neutralization lists) and `window#nidara-dock-vertical` (`_dock`; both dock orientations
are one window, `name: "nidara-dock"`). Also `.wo-schematic-win`, a rule for a class no widget
carries. **The app grid had no window of its own** — its panel was a child of the DOCK's window —
which is why its scope was going to be `#nidara-dock`. ⚠️ **That stopped being true on 2026-08-09**
(§18): the window exists now, `nidara-app-grid`, and `window#nidara-app-launcher` was never it. A
dead selector deleted here and a live one that appeared later are the same lesson twice — **the
window a partial belongs to is a fact about the TSX, and it can change under the sheet without a
single error.**

⚠️ **`_workspace.scss` needs TWO scopes and that is load-bearing.** `common/WorkspaceSchematic.ts`
renders into the island (overview) *and* the app grid (workspace strip). A `.wo-schematic-*` rule
left in the island-only block silently stops painting in the strip. The second scope was
`#nidara-dock` until 2026-08-09 and is `#nidara-app-grid` now — this warning caught its own rename.

⚠️ **What scoping silently changes, and the fix that shipped with it**: CSS resolved on an unrooted
widget *because* these rules were global. Anything reading a styled value from a widget outside a
matching window (`get_style_context().get_padding()` on a probe) now returns 0 — **no error**.
`scripts/dev/gtk-probe.js` therefore takes `SCOPE=settings|bar|island|dock|appgrid` and prints it.
Measured proof the hook is not cosmetic: the same dropdown row is **29px** under `SCOPE=settings` and
**28px** anywhere else, because Settings re-anchors control text to the relative `$fse-*` ramp.


### 57. ✅ CLOSED — the design system reaches the greeter and the lockscreen (2026-08-09)

The debt closed by #47's leftover bullet. `ui/greeter/style.scss` (shared by both bundles) had
its own `* { }` re-typing the radii and the palette, plus eleven freehand `font-size` values.
The mechanism and the rules now live in `design-system.md` → "The design system reaches the
greeter and the lockscreen"; what belongs HERE is what it cost and what it left open.

**Shape of the change:** `ui/lib/nidara-kit/styles/_tokens.scss` holds the mode-independent half of the
system (type ramp, weights, line heights, spacing, motion, radius ladder).
`ui/shell/styles/_base.scss` `@forward`s it — so every `@use 'base' as *` is untouched — and the
greeter sheet `@use`s it. `ui/lib/nidara-kit/platform/tokens.ts` grew `LOCK_GLASS`, the numeric half of the glass
mirror the lockscreen's painter needs. `ui/lib/nidara-kit/platform/icons.ts` gives the two `core/`-less bundles the
shipped icon set. New instrument: `scripts/dev/lock-probe.js`.

**Verified:** shell `style.css` diffed before/after → identical but for comments, zero
declarations moved. Both bundles build; `ui/shell` typechecks. Offscreen renders of the greeter
surface, dark and light backdrop, before and after.

🔑 **The lesson worth keeping is about the SHAPE of the drift, not the fix.** Nothing here was
broken and nothing had regressed — the surface had simply stopped moving, one shell decision at
a time, for as long as arriving required somebody to re-type the value by hand. It was invisible
in every individual diff and obvious in one ratio (13px date under an 88px clock). **When a
surface has its own copy of a shared decision, "it looks fine" is not evidence; compare it to
the system it is supposed to belong to.**

**What this deliberately did NOT touch, and why:**
- **Control-internal padding stayed literal.** Eleven of them, and they are height arithmetic
  toward a target box (`min-height` + border + line box), not gaps — the two-layer rule in
  `design-system.md`. Snapping them to `$space-*` would resize every control on both screens.
- **The `450ms` card entrance stayed off the `$dur-*` ladder**, with a comment saying so: those
  three time a control's state change, and this is a full-screen surface arriving. Only the
  CURVE was freehand (plain `ease`, now `$ease`).
- **The power bar's `4px 6px` inset stayed put.** It is the fill margin that keeps the buttons
  inside the bar, and it was fixed by hand the day before after being briefly removed.

**Left open (all pre-existing, now with evidence):**
1. ~~**The greeter's capsules should be PAINTED.**~~ ✅ **DONE 2026-08-09** — the painter moved
   to `ui/lib/nidara-kit/platform/glass-capsule.ts` with the backdrop OPTIONAL, and both bundles use it (entry,
   primary button, power bar, plus the greeter's locale bar). The `window.nidara-lock-window`
   CSS block is gone: there are no lock-only rules left. Doing it surfaced a real bug the lock
   could never have shown — see `design-system.md`, "the rim has to be a RING".
2. ~~**Bare text over a light wallpaper is illegible.**~~ ✅ **CLOSED 2026-08-09** — a
   `.greeter-scrim` gradient plus a shadow on the three bare labels, everything peaking at 0.28
   so the greeter's `ignore_alpha = 0.3` never triggers and both screens render the same. The
   candidates were rendered rather than argued (`lock-probe.js`, 87 %-luminance backdrop), and
   that settled it against the intuition: **the shadow alone was the WEAKEST of the five** — it
   outlines the glyph without lifting the contrast under it, so the hero went from invisible to
   ghostly. Mechanism and the 0.3 ceiling in `design-system.md`.
3. **`ui/greeter/style.css.map` is tracked while `style.css` is gitignored**
   (`.gitignore:110`), so every build dirties the tree with the `.map`. Cosmetic, but it makes a
   `git status` after a build look like it contains a change it does not.
4. ~~The greeter and lockscreen still **duplicate** `PowerBar.ts`, `Clock.ts` and their i18n
   scaffolding~~ — **RESOLVED 2026-08-10** for the widgets: `ui/lib/power-bar.ts`,
   `ui/lib/clock.ts` and `ui/lib/date-names.ts` (the last one had THREE copies — the shell's
   too). The **i18n catalogs stay per bundle on purpose** and that is now load-bearing rather
   than incidental; see §60.


### 58. ✅ CLOSED — `GlassCapsule` stopped owning what it should never have owned (2026-08-09)

`ui/lib/nidara-kit/platform/glass-capsule.ts` extended `Gtk.Widget` and parented its child by hand
(`child.set_parent(this)`), which in GTK4 obliges you to unparent it on disposal. Nothing did,
so every capsule logged a line per surface teardown — six per greeter render:

```
Gtk-WARNING: Finalizing NidaraGlassCapsule 0x…, but it still has children left:
   - GtkPasswordEntry 0x…
```

**Both halves of the answer are measured, and that is the point of the entry.**

1. The documented fix, a `dispose` override, really is unavailable — the old comment asserted
   it and it is now *verified*: GJS refuses to run a JS vfunc during garbage collection and
   says so out loud, `"Attempting to run a JS callback during garbage collection … The
   offending callback was dispose(), a vfunc … it has been blocked"`. Reproduced in a
   twenty-line specimen, with and without the override; identical warning either way.
2. Which is why the fix is **not to clean up better but to stop hand-parenting**. A `Gtk.Box`
   owns its children's lifetime. The class extends it now, `append()` replaces `set_parent()`,
   and `vfunc_measure` / `vfunc_size_allocate` / the never-called `destroyCapsule()` are gone
   with it — a one-child box already measures and allocates to the child. `vfunc_snapshot` is
   untouched.

Verified: **6 warnings → 0**, and the rendered surface is **byte-identical** (`compare -metric
AE` → 0 differing pixels, same bounds for card, entry and power bar). A pure lifecycle change
with no visual consequence, which is what it had to be.

🔑 **The generalisable part: when a cleanup hook is unavailable, ask why you needed one.** The
entry sat open because the search was for a way to run teardown code, and the answer was to
have nothing to tear down. It also *removed* code — the debt was paying for a container GTK
already ships.

⚠️ The CSS node is now `box`. Nothing in `ui/greeter/style.scss` selects a bare `box` (checked),
but a rule added there later would reach inside every capsule on both screens.


### 65. ✅ CLOSED — the hand-rolled rows are the component now (2026-08-11)

Twelve rows across Settings wore `.nidara-row` for the chrome while building their own box, so
they got the LOOK of a row and none of its contract. They are `NidaraRow` / the new
`NidaraEmptyRow` now. What the pass turned up, measured with `nidara-ipc queryUI .nidara-row`
on the live session before the change:

- **Settings → Sound: all six rows carried NO height class**, so their height was whatever
  `12 + content + 12` summed to (92 px).
- **Settings → Power: the three profile rows measured 44 px** — four pixels UNDER the 48 px
  `--single` token — sitting in a page whose other rows measured 72. That is exactly the "lists
  breathe differently from page to page" the height tokens were introduced to end, still present
  in a shipped page a week after the tokens landed.
- **Four titles had no `ellipsize`** (Apps → App icons' app name, Users' `displayName`, Power's
  profile label, the search result's label). `displayName` is free text the user types into the
  field one group above, so it is a row title with no upper bound at all.
- **The search result's subtitle used `max_width_chars: 50`** — the same character stub that had
  been removed from Sound three commits earlier for cutting strings the row had room for.
- **Three subtitles sat at `halign: START`**, which allocates a wrapping label its NATURAL width
  — the line-balancing heuristic that made descriptions break at 310–589 px at no consistent edge
  (the measurement in `row.ts`).

🔑 **And the find that was not a row at all: `.settings-placeholder` had been a dead class since
March.** `0307adf2` (2026-03-25) renamed it to `.settings-page-subtitle` **in the stylesheet
only**, leaving six TSX call sites asking for a class that no longer existed; the renamed rule was
then deleted along with `pageHeader()`. So every page-level empty state — Bluetooth's no-adapter
banner, Sound's no-hardware banner, Display's no-monitors, search's no-results — rendered as a
plain default label at full body size and undimmed, beside empty-list rows built with
`nidara-row-subtitle` that rendered small and dim. **Nothing errored and nothing logged: a CSS
class GTK cannot resolve is a silent no-op**, which is why a rename that touches only the
stylesheet is invisible until someone greps for the class. The rule is restored (scoped, in
`_settings.scss`) and the row-level cases moved to `NidaraEmptyRow`.

`NidaraEmptyRow(text)` is new in the kit. Five places built "this list is empty" by hand and had
already drifted three ways: dimmed-and-indented (Network, Users) vs centered-and-full-size
(Autostart, Bluetooth), with and without a height class. It is also **not selectable and not
activatable** — every hand-rolled copy was a plain row and took the hover state, so a message
claimed to be a control.

**Deliberately still hand-rolled** — each is a different widget wearing row chrome, not a row:

- `wallpaper-preview-row` (Appearance, Gaming) and the two `users-avatar-row`s: a `Gtk.Picture`
  as the row's DIRECT child, because wrapping it in a box makes its height-for-width natural
  explode (the reason is in Users.tsx and predates this pass).
- `settings-adv-revealer-row` (Appearance): a `Gtk.Revealer` holding more rows.
- Users' "Add user" row: a real `Gtk.Button` (`.settings-action-row`) filling a row, so the click
  works regardless of the list's `SelectionMode`.
- Autostart's custom-command row: an entry plus its Add button and **no title at all**. A row
  with no title is not a `NidaraRow`; if this shape recurs, it wants its own kit primitive.
- The dense bar/CC panel rows (`widgets/volume.ts`, `bluetooth.ts`, `vpn.ts`) — already documented
  in `row.ts` as opting out with their own tighter 10/14 padding.

⚠️ Rows built from live hardware or accounts use `NidaraRow` **directly, never `createRow`**:
`createRow` also registers the row in the Settings SEARCH INDEX, and a headset, an installed app
or a user account is not a setting. The index is built at page-construction time anyway, so a
device row would enter it only sometimes.

### 66. ✅ FIXED — The sidebar's rows opt out of theme padding (2026-08-11 → 2026-08-20)

Fixed in `ui/lib/nidara-kit/styles/_components.scss` (`.nidara-sidebar > row { padding: 0 }`), reclaiming the 4px
across the sidebar column and raising the text budget from 170px to 174px (verified in `sidebar.ts` and
`scripts/dev/text-budget.js`).

`.nidara-row` carries `padding: 0` for a documented reason: `nidara-reset` clears background, border,
shadow and outline but NOT padding, and Adwaita gives every `list > row` 2px of it. The **sidebar's**
rows were bare `Gtk.ListBoxRow`s (`ui/lib/nidara-kit/sidebar.ts`) with no such class, so they previously
paid 4px across on the one fixed-width column. Reclaiming the 4px gives every locale more headroom.

### 67. ✅ FIXED — the input yield was eating the focus its own caller had just set (2026-08-13)

Computer-use refused legitimate clicks from inside the Assistant. The model did everything right —
`focusWindow org.gnome.TextEditor`, confirmed by the compositor, by title — and 3.2 s later
`click_app` came back *"refused: … is not the focused window (active: kitty)"*. The terminal had
never been touched: the **pointer** was resting over it.

🔑 **We took the focus away ourselves, in `yieldInput begin`.** Hyprland 0.56.1
`CSeatManager::setGrab(nullptr)` branches on `input:follow_mouse` — `0 || 2 || 3` →
`refocusLastWindow`, **else (1) → `refocus()`**, i.e. the window under the cursor. `hyprland.lua`
shipped `follow_mouse = 1` at the time, so this was every install, not a local setting. (It ships
**`2`** since 2026-08-15 → the `refocusLastWindow` branch, which happens to hand the focus back on its
own; the fix below stays regardless, because a user override puts `1` back in one line.) Fixed in
`core/InputYield._restoreFocus`: read `focusedClient` before the notify, re-focus it in the
`afterGrabRelease` callback (the `activewindow` event it waits for IS the wrong focus arriving), and
await the dispatch before answering so the helper's own `hyprctl` cannot race it. Full write-up in
`state-and-ipc.md`.

⚠️ **The knowledge was already in this repo and stayed unconnected for a week.** `architecture.md`
has described "dropping a grab refocuses by POINTER" since 2026-08-05, and
`HyprlandState.restoreFocusAfterGrab` was written for the null-focus half of the very same sentence.
What was missing was noticing that the dismissal's policy ("the compositor found someone — leave it")
is exactly wrong for a caller that had already chosen the window. Cheap to have seen; nobody looked,
because the symptom was in a helper and the cause was in a compositor call two modules away.

Two things went with it:

- **A CRITICAL that could only fire when nothing was wrong.** `syncIslandGrab` in `Bar.tsx` logged
  *"island modality: NO compositor focus grab"* whenever `setModal` returned false with a mode open —
  but `setModal` itself applies `!inputYield.active`, so during the truce a DELIBERATE release read as
  a broken desktop. Five CRITICALs in one log, under two PIDs, next to a real bug they made look like
  one symptom. `syncKeyboardMode` had carried the yield term all along; the island's check had not.
- **The loop guard in `bin/nidara-agent` blamed the user** — *"try rewording what you asked for"* —
  for a desktop refusal. It now names the failing call and quotes what refused it, and prescribes
  nothing. A guard is well placed to report the reason it saw twice and badly placed to guess whose
  fault it is.

⛔ **Rejected: moving the pointer to the target before the focus check** (the obvious helper-side
fix). It does nothing for `nidara-type`, which never moves the pointer; it makes the agent-pointer
choreography's job visible in the wrong order; and it treats our defect as their ordering problem.

**Still open, and possibly next door:** the intermittent report that the island's inactive-mode icons
stop taking pointer input while only the closed active island responds. `updateInputRegion` +
`islandWin.updateInputRegion` hang off the same `notify::active` handler this entry is about, so a
region left stamped after a yield is the standing suspicion — unverified, and it needs a repro before
any code. Related: #40, #38.

### 69. ✅ FIXED — every `*-app` verb of `nidara-click` was dead on arrival (2026-08-13)

`nidara-click`'s node-targeting modes passed an **undefined variable** as the app filter —
`resolveNode(a, app, …)` at three call sites — so `app` / `rclick-app` / `hover-app` /
`scroll-app` / `drag-app` all threw `ReferenceError: a is not defined` before touching AT-SPI.
That is the whole pointer half of computer-use aimed BY NAME: MCP's `click_app`, `hover_app`,
`scroll_app`, `drag_app`, and the same tools inside the Assistant. Fixed to
`app.toLowerCase()` (the filter `findNodeCentres` expects — it compares against
already-lowercased AT-SPI application names; `app` stays as the original for error messages,
the same split `nidara-act`'s `findMatches` uses).

⚠️ **How it stayed hidden, and the debt that remains.** The `*-at` (coordinate) half shares the
whole pipeline — yield, focus check, injector, cursor choreography, JSON envelope — and works
perfectly, so every smoke of "does nidara-click work" passed. **Nothing exercises the `*-app`
half**: the CI smoke boots the shell and drives IPC, and these CLIs are not in it. Three
failures sat in the user's log for weeks as
`[nidara-agent] tool click_app … → FAIL nidara-click produced no output`, i.e. the agent
reported the failure faithfully and nobody read the log.

▶️ The cheap coverage that would have caught it: run each verb once against a node name that
does NOT exist and assert the output is the structured `no showing node named …` envelope
rather than empty output. It needs no real click, no focused app for the resolve step, and it
fails loudly on any ReferenceError — the entire class of "this code path was never executed".

### 70. ✅ FIXED — the bar and the island never heard the monitor change shape (2026-08-15)

Switching to 1080p live cut the Activity Island off, cut the bar's capsules, and opened the
AppTitle panel somewhere else (user-caught 2026-08-10). A clean 2×2, not a hypothesis: the dock
rebuilds on `notify::geometry` and the app grid refreshed on it — those two were fine; the bar and
the island each captured `const monGeo = gdkmonitor.get_geometry()` at build time and subscribed to
nothing. The surfaces resize for free (four anchors); what went stale are the numbers they cut with.

🔑 **The interesting part is WHY two of four forgot: subscribing was optional.** `get_geometry()` is
available to anyone holding the monitor, so caching it is the path of least resistance and nothing
ever says otherwise — the warning was even written out twice already (`app.ts:892` for the dock,
`AppGridWindow.ts:73` for the grid) and generalised neither time. Fixed with `createRegionStamper`
in `common/VisibleRegion.ts`: the stamper owns the geometry and CALLS the surface's producer with
the box to fit its rects in, so a surface that cannot reach the geometry cannot cache it. Full
contract in `architecture.md` → "Who owns the monitor's geometry".

⚠️ **Three numbers were not covered by a live `geo()`** and each needed its own answer — the bar's
solved-then-stored budgets (notification height, icon overflow count, app-title char cap), the
overview's card width baked into every card, and the island's INPUT region (the capsule is CENTRED,
so a width change MOVES it without resizing it — the one case its `resize` hook cannot see).

▶️ **What is left, deliberately.** `AppGrid.tsx:234` still solves its panel width from the monitor
at build time (`max(920, min(w*0.50, 950))`). It is a no-op for any monitor wider than ~1840 (both
ends clamp to 950), so it only misses on a change that crosses that line — e.g. 2560 → 1366, where
the panel stays 30px wider than intended and still fits. Fixing it means the same `onMonitorResized`
treatment; it was left out to keep this change to the surfaces that actually broke.

⚠️ **CI cannot catch this class at all.** The headless smoke boots at one resolution and never
changes it, exactly like the wallpaper-restore path. The bed is a VM (or a live mode switch), and
the A/B is worth re-running whenever a surface starts deriving a new number from the monitor.

### 71. ✅ CLOSED — AstalNetwork picked its devices ONCE, so the shell dropped it (2026-08-16 → 2026-08-17)

Found while auditing Settings → Network. `AstalNetwork.Network` resolved its `Wifi`/`Wired` wrappers
in `construct` — one `client.get_devices()` scan — and never re-scanned: it connected to
`primary-connection`, `activating-connection`, `state` and `connectivity`, but **not** to NM's
`device-added` / `device-removed`. So a USB dongle plugged in after login stayed invisible for the
rest of the session, in Settings AND in the bar AND in the Control Center, and no consumer could
repair it from outside (`internal Wifi(NM.DeviceWifi)` — GJS cannot build the missing wrapper;
`notify::wifi` / `notify::wired` exist in the API but nothing ever assigns them, so they cannot fire).
This closes **#22** as well — same bug, found twice.

**The fix was to stop wrapping the wrapper.** `core/NetworkService.ts` reads `libnm` (`gi://NM`)
directly now — the same C library Astal's Vala was wrapping, already installed as its own transitive
dependency, and already typed (`@girs/nm-1.0.d.ts`, present in the CI snapshot too). What made that
cheap rather than a rewrite:

- the **write half was never Astal's**: `connectAp`/`rescan`/`setWifiEnabled`/`forgetProfile`/VPN were
  always `nmcli`, so only the READ half moved;
- of the read half we used maybe a third — grep found **zero** uses of Astal's `is_hotspot`,
  `scanning`, `scan()`, `state_changed`, `primary`, `connectivity` or `icon_name` (icons are ours);
- `AstalNetwork.AccessPoint` was **pure pass-through** (`get { return ap.X; }`), so `bssid`,
  `strength`, `frequency`, `max_bitrate`, `flags`, `wpa_flags`, `rsn_flags` are read straight off
  `NM.AccessPoint` and the call sites did not change. The ONE thing NM gives rawer is `ssid`, which is
  `GLib.Bytes` (an SSID is arbitrary bytes) → `Net.apSsid()`.

⚠️ **Two things about the new module that are not obvious.**

1. **Presence is a subscription, not a fact.** `watchDevices()` re-resolves on every NM
   device-added/device-removed and notifies **only when the SELECTION changed**. That guard is
   correctness, not optimisation: NM emits device-added for every tun/bridge/veth, so a VPN going up
   or Docker starting would otherwise re-arm every network subscription in the shell. Every other
   watcher (`watchWifi`, `watchWifiEnabled`, `watchWifiNetwork`, `watchAccessPoints`, `watchWired`)
   is built on `rebindable()`, so it tears down and re-arms itself across a hot-plug — a caller
   subscribes once and stays correct.
2. **The watchers are deliberately granular**, which the old blunt `notify` could not be. The bar
   icon takes `watchWifiEnabled` (radio flag only — a wider one re-blurred the whole bar every frame
   during a scan), a CC capsule takes `watchWifiNetwork` (flag + SSID, no bitrate churn), an info
   panel showing an IP takes the full `watchWifi`.

Settings → Network is now built WHOLE with its sections switched live (the Bluetooth banner shape),
armed through `bindWhileRealized` — which also fixed a leak and a freeze the old page had: its
handlers were connected at build and never disconnected, so after the user left the page once it
never re-armed. **Do not put a device behind an `if` in that page again.**

Verified on a host with no wireless hardware at all, `mac80211_hwsim` as the dongle (2026-08-17):
A→B→A with the window open and no shell reload — placeholder → live Wi-Fi group on `wlan0` →
placeholder back; then `fake-wifi.sh` for a real WPA2 AP → the AP row rendered with its lock, `100%
• 2437 MHz`, and a real connect filled SSID / IP `10.42.0.19` / `54 Mbps` in place and flipped the row
to Disconnect. Log clean throughout. The bar icon tracked every step, which was the point: this was
never a Settings bug.

Left deliberately: `isAvailable` / `watchAvailable` on `AtomicWidget` are declared in
`surfaces/control-center/Types.ts` and **consumed by nothing** — the wifi/ethernet widgets have always
declared them (against `notify::wifi`, a signal that could not fire). They now point at
`Net.watchDevices`, so wiring the registry to them would work; that is a separate change.

Upstream note: **Aylur/astal#449** ("fix(network): network device hot-plugging", ScarsTRF, opened
2026-06-03) fixes the same bug in Vala and has sat without a human review since. It is a thorough
patch — it also adds the `disconnect_signals()` the wrappers never had — but it flips `wifi`/`wired`
from nullable to permanent wrappers plus an `is_active`, i.e. an API break we would have had to
absorb at the same five call sites. We did not need it in the end; if it lands, nothing here depends
on it.

### 72. ✅ FIXED — a cursor theme/size never reached the cursor already on screen (2026-08-17)

Reported as *"cursor style and size only change when I leave the window"*. One bug, not two — the
earlier write-up here split it into size (working) and theme (out of reach) and **both halves were
wrong**, each from a contaminated instrument. Fixed in `ui/shell/common/CursorRefresh.ts` (67 lines
of code across four files).

🔑 **The law, which is the only thing worth remembering.** Hyprland redraws the pointer **only when
it sees a different shape NAME**: `IHyprRenderer::setCursorFromName` opens with
`if (name == m_lastCursorData.name && !force) return;`, and `changeTheme()` reloads the theme and
schedules frames without ever re-issuing the shape. Read in 0.56.2 and byte-identical on `main`, so
no version bump fixes it. Measured, pointer parked and never moved:

| action | cursor px on screen |
|---|---|
| Adwaita on screen | 112 |
| `hyprctl setcursor Qogir-Dark` | 112 ← the bug |
| toggle `cursor:invisible` off and on | 112 ← does **not** repaint |
| a crossing that changes the NAME | 147 ← the only thing that does |

**The fix**: name a different shape and name the old one straight back, in one main-loop iteration —
the compositor applies both in one pass, nothing is composited between them, no flicker. A name is
exactly what `wp_cursor_shape_v1` carries, so this is the protocol's own vocabulary, not a trick.

**The hard half.** Only the client holding pointer focus may name a shape
(`InputManager.cpp:68-72`), and the cursor THEME is only reachable through a `Gtk.DropDown` — whose
popover is a real Wayland surface that is DESTROYED when you pick an item. Hyprland then hands focus
to nobody (it re-runs that pass on pointer motion only, and the pointer has not moved), so for a
while **no client on the desktop can repaint the pointer**. Verified on the wire across three
scripted selections: no `enter` ever arrives while the mouse is still. Closed by
`HyprlandState.reevaluatePointerFocus()` — `hl.dsp.cursor.move` to the position the pointer is
already at, which is `warpTo(pos, true)` + `simulateMouseMovement()` and therefore a pure focus
re-evaluation: the pointer does not move, no libinput event is generated, keyboard focus is untouched.

⛔ **Do not re-propose these**, all closed by measurement, not by taste:
- **`cursor:invisible` hide/show.** Hides fine, but restores the OLD picture — it does not repaint.
- **Settling timers** after the popover closes. There is no `enter` to wait for.
- **Waiting for the user to move the mouse.** Works, but one pixel is not enough on its own (GTK
  re-names `default`, which the dedupe drops), and the `Gtk.EventControllerMotion` used to make it
  one-shot had to be removed from inside its own handler — which **segfaulted the shell**.
- **Dropping the native dropdown for an in-window list.** `NidaraSelect` was deleted 2026-08-03
  (61c3e75c) precisely because a real popover gets compositor blur. That trade is what creates the
  focus gap; the user re-affirmed the blur is worth keeping.
- **Patching Hyprland.** It is genuinely the compositor's bug (a surface holding pointer focus is
  destroyed and focus is not reassigned), but out of scope for this project.

📌 `hyprctl setcursor` is documented as hyprcursor-only since 0.37.0 and every theme on a normal Arch
install is XCursor — it falls back and works, and converting with `hyprcursor-util` does **not** fix
the repaint. A note, not a fix.

⚠️ Before any further work here, read the cursor section of `dev-workflow.md`. **Five** separate
instruments lie about this and all of them lie in the direction of "your change did nothing".

### 73. ✅ FIXED — App search frequency ranking with temporal decay (2026-08-17 → 2026-08-20)

Fixed in `core/AppFrequency.ts` (`appFrequency`), `core/app-search.ts` (`scoreApp`, `rankApps`), and
`core/AppService.ts` (`recordLaunch`, `queryApps`, `search`).

- **Persistence & Decay**: Launches are recorded in `~/.config/nidara/app-frequency.json` and decayed with
  an exponential 14-day half-life ($S(t) = \text{count} \times 2^{-\Delta t / 1209600}$). Old/stale entries
  below $0.05$ are automatically pruned on save.
- **Search Scoring**: Frequency provides a bounded boost within matching tiers ($\le 0.45$ points) so frequently
  used apps take precedence over rarely used apps with slightly shorter names, while strictly preserving tier
  hierarchy (EXACT > PREFIX > WORD_PREFIX > SUBSTRING > ACRONYM).
- **Tie Breaking**: Equal match scores tie-break by frequency first, then alphabetically by name. Empty-query
  sort in `listApps()` remains strictly A→Z.
- **Instrumented Launch Sites**: Integrated at all launch origins: `AppGrid.tsx`, `Prism.tsx`, `DockItem.tsx`,
  `DockCore.tsx`, and `app.ts` (`launch_app` IPC). Tested in `scripts/dev/apps-probe.ts`.

### 74. ✅ FIXED — Tray context menus draw checkmarks, row icons and sensitivity (2026-08-18 → 2026-08-20)

Fixed in `core/dbusmenu.ts` (propagates `icon-name`, `toggle-type`, `toggle-state`, and `enabled` attributes
onto `Gio.MenuItem`) and `common/NidaraMenu.ts` (renders trailing `Icons.check` when `toggle-state` is true,
leading icons when provided, and sets row sensitivity from `enabled`).

`core/dbusmenu.ts` reads `toggle-type`/`toggle-state` and builds stateful actions for them, and it
reads `icon-name` per row. `common/NidaraMenu.ts` now reads these attributes and draws trailing checkmarks
and optional leading icons matching the universal menu design convention in `MenuRow.ts`.

Same file, same class: `disposition` (`informative`/`warning`/`alert`) is not requested and not drawn.
No app Nidara ships with has ever sent one.

### 75. ✅ FIXED — `readShellVersion()` fallback returns "unknown" instead of inventing "0.1.0" (2026-08-18 → 2026-08-20)

Fixed in `core/Paths.ts` (returns `"unknown"`) and `About.tsx`'s `isNewerVersion()` (guards against `"unknown"` / missing versions, declining update notifications when version is unresolvable).

Noticed from the CI smoke's own log line — `IPC OK — shell version 0.1.0` — which was correct
fallback behaviour and still read like a defect because the number was plausible.

`core/Paths.ts` resolves the shell's version in three steps: the `.dev` marker → the repo's
`VERSION` (0.7.2 on a dev box); then `/usr/share/nidara/VERSION`, written by `install.sh` §685 and
by the PKGBUILD's `install -Dm644 VERSION`; then `return "unknown"`. The smoke boots the bundle from
the committed tree with neither, so it lands on the third — and the gate is honest about it, since
it asserts the field EXISTS (`jq -e '.shell.version'`) and only prints the value.

**Why it was changed:** `"0.1.0"` was a lie that looked like an answer, and two things
consumed it. `surfaces/settings/pages/About.tsx` shows it as the version row, and — the one that
bit — line 98 fed it to `isNewerVersion(latest, readShellVersion())`, so a shell that fell
through would believe it is 0.1.0 and advertise an update **permanently**. `"unknown"` costs nothing, makes
`isNewerVersion` decline to compare, and tells the truth.

⚠️ Related and separate, found in the same look: **a dev box's `/usr/share/nidara/VERSION` goes
stale silently.** It is written only by an `install.sh --dev` run, and dev mode never reads it (the
`.dev` marker wins), so it sits at whatever version was current the last time the installer ran —
0.4.0 on the author's machine against a repo at 0.7.2. Harmless until someone flips back to system
mode and the shell starts reporting a version from months ago.

### 77. Native PAM Authentication & Zero-Astal State (2026-08-20)

`libastal-auth` was the very last external Astal dependency. It was vendored and replaced by **`lib/nidara-auth/`** (our own native C library + GObject Introspection typelib `NidaraAuth-1.0.typelib` / `gi://NidaraAuth`).

- **Architecture:** `NidaraAuthPam` runs PAM authentication in a background worker `GThread`, marshals conversation prompt callbacks via GLib `g_idle_add` to ensure thread-safe GJS signal delivery, blocks on `GMutex`/`GCond` until `supply_secret` is called, wipes secrets with `explicit_bzero`, and auto-resolves between `/etc/pam.d/nidara-lock` and `system-auth`.
- **Packaging:** `packaging/nidara/PKGBUILD` and `install.sh` compile and install `libnidara-auth` directly (via `build.sh`) alongside `libnidara-wl`.
- **Result:** Astal is 100% eliminated from the desktop environment — 0 external git clones, 0 external AUR packages, 0 pinned ASTAL_REF SHAs. All runtime services are pure TypeScript, native C, and standard Arch packages.

### 78. ✅ RESOLVED — GTK4 Height-for-Width Layout Safety & BlueZ Pairing Resilience (2026-08-21)

- **`ScaleRevealer` Height-for-Width Protection:** Added `Math.max(for_size, minW)` clamping in `vfunc_measure` and `vfunc_size_allocate` (`common/ScaleRevealer.ts`) so GTK4 never receives an undersized width constraint during vertical size allocation passes. In `NotificationCenter.tsx`, added `ellipsize: 3, lines: 1, max_width_chars: 24` to `GroupControlHeader`'s application name label, preventing notification cards from requesting widths beyond the notification column.
- **BlueZ Pairing Agent Resilience:** In `core/BluetoothService.ts`, handled `org.bluez.Error.AlreadyExists` by calling `UnregisterAgent` on `/org/bluez` for `/org/nidara/bluetooth/agent` and retrying registration automatically. Chained `RequestDefaultAgent` sequentially after `RegisterAgent` succeeds to avoid race conditions upon UI restarts (`Super+Shift+R`).
- **Build Cleanliness & Property Collisions:** Decoupled `ui/greeter` and `ui/lockscreen` build scripts from `../shell` directory hops, allowing each bundle to build and bundle cleanly in isolation. Renamed internal `GlassCapsule.hasFocus()` to `isFocused()` (`lib/nidara-kit/platform/glass-capsule.ts`) to avoid conflicting with `Gtk.Widget`/`Gtk.Box`'s `hasFocus` property accessor.
- **GTK4 CSS Syntax:** Removed invalid `margin: 0 auto;` declarations from `_settings.scss` (wallpaper preview and thumbnails box; centering is handled via `Gtk.CenterBox` and `halign`), keeping startup logs completely clean with 0 warnings.

### 79. ✅ RESOLVED — one rim ramp, and `GLASS_TINT.light` stopped disagreeing with itself (2026-08-23)

Both were found while syncing the skill to #225/#230, not while chasing a bug — neither had a
symptom anyone had reported, which is exactly why they had survived.

**The seven-stop rim gradient was copy-pasted.** `common/DrawingUtils.ts` (`drawSquircle`, dark
branch) and `common/GlassBubble.ts` carried byte-identical stop tables. #230's whole point was to
unify the rim into one continuous ramp; it unified the *shape* and left two copies of the
*numbers*, so a tweak to one would have been a silent divergence between the capsules and the
bubbles — visible in one mode only, months later, in a screenshot.

It is now **`glassRimGradient(cx, top, height, dark)`**, exported from `DrawingUtils.ts` and called
by both. It takes the mode rather than being a bare constant, because only the DARK ramp is shared:
light mode legitimately differs (`drawSquircle` fades white into a dark lower rim, the bubble paints
one flat `GLASS_TINT.dark` edge at .12), so the bubble passes `true` and keeps its own light branch
below. **Unifying that half is still a visual decision, not a refactor** — do not do it silently.

**`GLASS_TINT.light` said `#fafafa` and handed Cairo pure white.** The entry was
`{ r: 1, g: 1, b: 1, rgb: "250, 250, 250", hex: "#fafafa" }` — the float triple is `#ffffff`, the
strings are `#fafafa` — and consumers took different halves: the Cairo painters destructure
`{r,g,b}`, the CSS token engine reads `rgb`/`hex`. So light glass was ~2% brighter in the shell than
in Settings, in exactly the place the Deep Slate pass (#223/#224) was making the two agree, and the
comments citing "canonical `GLASS_TINT.light` (#fafafa)" were describing the strings rather than the
value being painted. It shipped that way from the day the token was born (#223).

`#fafafa` is the canonical one, and the history is what decided it rather than taste: the CSS half
had been `250, 250, 250` / `#fafafa` **before** the token existed (#223 only routed it through), the
Cairo half had been a bare `{ r: 1, g: 1, b: 1 }`, and light vibrancy is off-white in the prior art
this design follows. So the floats moved to `250 / 255`.

**The half that made this worth doing carefully: the rim's white is NOT the surface's white.** Both
painters were reading `GLASS_TINT.light` for the specular key light, so retinting light-mode glass
would have dimmed the highlight on every DARK capsule in the desktop — a change nobody asked for, in
the mode almost everyone runs, arriving as a side effect of an unrelated edit. The key light is now
its own token, **`GLASS_SPECULAR`** (pure white), because it is the colour of the *light*, not of
the *surface*. Two quantities that merely shared a number.

⚠️ **`GLASS_TINT.light` must stay above 0.8.** `drawSquircle` takes no mode argument: it infers one
by sniffing the fill (`color.r > 0.8 && color.g > 0.8 && color.b > 0.8`). A light tint taken below
that threshold does not look slightly darker — it silently takes the DARK branch and paints the
Fresnel rim on a light capsule. `250/255` = 0.98 has room; a future "warmer, deeper" light glass
might not. Both `tokens.ts` and the call site now say so.

**Verification — `scripts/dev/glass-probe.ts`, new here and reusable.** It bundles the REAL painters
and renders the dock's own capsule call to an offscreen Cairo `ImageSurface` (no display, no
compositor), then dumps two traverses per specimen: the centre COLUMN (the axis the gradient runs
along — top key light to bottom ground bounce) and the mid-height ROW (the only place the lateral
`.08` dip lands; it appears at neither end of the column). `diff before.txt after.txt` is then an
exact statement of what a change did.

Measured across 284 sampled pixels per specimen:

| specimen | pixels moved | max channel delta |
|---|---|---|
| dark capsule | **0 of 284** | 0 |
| light capsule | 284 of 284 | **2** |

Which is the whole claim, stated in pixels: dark mode is bit-identical, and light mode moved by at
most 2/255 — toward the value its own strings had always named.

⚠️ The probe was **proved able to fail first**: perturbing a single stop (the mid-flank `.08` → `.20`)
moved exactly the two flank pixels, `85 → 106`, and nothing else in either specimen. An instrument
that reports "no change" is worthless until you have seen it report a change.

### 81. ✅ RESOLVED — a dark step traced every curved edge, and it was `blur:brightness` (2026-08-23)

Reported by the owner as long-standing "pixelation / artefacts": **darker pixels along the ends of
the segments forming the side curvatures**, reproducing DIFFERENTLY on the search surface — which
was the clue that mattered, because Prism is the only surface at `n = 4.5`.

**Cairo was eliminated first, offscreen.** `scripts/dev/glass-probe.ts` renders the real painters to
an `ImageSurface` with no GTK and no compositor. Sweeping the whole contour of three curvatures
(n=3.2, n=4.5, pill) over a light and a dark backdrop, looking for any pixel darker than BOTH the
body and the backdrop: **zero, in all six combinations.** Neither the path, nor the antialiasing,
nor our compositing order makes them — which left GTK4's GskGL renderer and Hyprland's blur.

**Then bisected live, on the owner's screen, with a positive control.** The instrument is a guarded
A/B on the supported user-config layer (`hyprland-user.lua`, sourced after the `decoration` block, so
it wins) — each block restates the WHOLE blur table with one value changed, so `hl.config` merge
semantics cannot influence the result, and every apply prints the live `hyprctl getoption` values
because under the Lua parser **`ok` never means "it happened"**.

| run | enabled | noise | contrast | brightness | vib_dark | dark pixels |
|---|---|---|---|---|---|---|
| original | true | 0.01 | 1.2 | 0.8 | 0.1 | **yes** |
| blur off | false | — | — | — | — | no |
| all neutral | true | 0 | 1.0 | 1.0 | 0 | no |
| noise only | true | 0.01 | 1.0 | 1.0 | 0 | no |
| **brightness only** | true | 0 | 1.0 | **0.8** | 0 | **yes** |
| contrast only | true | 0 | 1.2 | 1.0 | 0 | no |
| **original again (control)** | true | 0.01 | 1.2 | 0.8 | 0.1 | **yes** |

⚠️ **The control row is the one that makes the rest mean anything.** Three negatives in a row is
also what "the reload fixed it" looks like; restoring the original config and watching the artefact
COME BACK is what separates a cause from a coincidence. Run it before believing a bisection.

**Mechanism.** Hyprland chooses WHERE to blur by an alpha threshold (`ignore_alpha`, per layer rule)
and applies `brightness` to the blurred backdrop **at full strength the instant a pixel clears that
threshold** — regardless of how little glass actually covers it. At the antialiased edge a pixel
with ~4% glass gets its backdrop dimmed 20% while its neighbour at ~3.9% gets none: a 20% luminance
step tracing the silhouette, worst where the curve crosses the pixel grid at a shallow angle, which
is exactly "the ends of the segments forming the curvature". It is the same root as the 2026-06-24
*bright halo* (blur decided by alpha, not geometry) with the sign flipped by the brightness value.

**Fix: `brightness = 0.8 → 1.0`.** That 0.8 was never a decision — it is in the first config this
project ever had (May 2026, pre-Lua, `hyprland.conf`) and was carried through the Lua migration
untouched. Confirmed on the owner's screen: artefact gone, and they preferred the result.

⚠️ **It does not ship alone.** Raising it removes 20% of body the glass was silently getting, so
`GLASS_RANGE.min` moved `0.05 → 0.24` in the same change and stored values migrate through
`0.2 + 0.8·α` (`readGlass`, gated by `GLASS_MODEL`). Move one without the other and every existing
desktop washes out. The migration is deliberately NOT paired with the matching tint compensation
(`tint · α/α'`) that would make the composite bit-identical — leaving the tint alone is what makes
the glass ~5/255 lighter, which is the improvement the owner asked to keep.

**Two things this uncovered rather than caused**, both now open: text legibility over thin glass on
a bright wallpaper (#82) and the mixer that cannot express per-surface floors (#83).

⚠️ **A found-on-the-way defect that is NOT this bug and is still open.** `createSquirclePath`
approximates the superellipse with cubic Béziers using two FIXED constants (`a = 0.3100`,
`b = 0.1950`) fitted for `n = 3.2` alone — the code's own comment claims "< 0.012px", true only at
3.2. Measured max radial error against the true superellipse at radius 32: **0.011px at n=3.2, but
0.322px at n=4.5**, outward, and Prism is the only surface at 4.5. A per-`n` minimax fit reaches
0.010px there (26×) and also improves 3.2 by 3×. It is a shape error, not a colour one, so it does
NOT produce dark pixels — it was simply why the search "reproduced differently". Not fixed here to
keep the artefact fix free of shape changes.

---

### 83. ✅ RESOLVED — the glass mixer could not express per-surface floors (2026-08-23 → 2026-09-30)

> **Queue entry: #317.** Reorder it, schedule it and close it there; what stays here is the rule and the measurements.

The owner asked the right question while #81 was landing: should the Settings window get a higher
floor than the shell? It should — it is a document surface and carries far more text — but it
**cannot**, and the reason is mechanical rather than aesthetic.

`ThemeManager.setGlassOpacity` writes ONE value to all four axes through ONE clamp, and the master
slider (`settings/pages/Appearance.tsx`) is an indeterminate control: it renders `—` and drops to
opacity 0.55 whenever `glassUniform()` is false. Give the window a floor of, say, 0.46 while the
shell sits at 0.24 and dragging the master anywhere below 46% clamps the window differently from
its three siblings — so the four never agree, and the master goes mixed and greys itself out across
the whole lower half of its travel, immediately after the user let go of it. The control would read
as broken because it would BE broken.

So the floor is uniform today (`GLASS_RANGE`, one range), and per-surface floors are blocked on
redesigning the mixer: either the master stops claiming uniformity (per-axis normalised position
rather than a shared value), or the floors become a display concern and the stored value stays raw.
The owner wants the mixers reviewed regardless.

✅ **Resolved 2026-09-30 (#674) by removing the mixer, not by redesigning it.** The five sliders
became ONE choice of three — `glass-material` = clear / regular / frosted — and a position is a
TABLE (`GLASS_FLOORS` in the kit's `theme-tokens.ts`), so the dock can sit thinner than a panel
full of text and nothing claims a uniformity it does not have. The windows the question began with
left the material altogether: they are not part of the glass material, and have their own switch
(`window-transparency`). The four opacities are derived, stored nowhere. 2026-10-11: the choice of
three is retired too (owner) — one set of values, its old `regular`; `design-system.md` → "What the
user picks: two switches, and no glass style" has the model.

### 84. ✅ RESOLVED — the bubble spoke a second dialect of the same curve, and of the same rim (2026-08-23)

Found by measurement while auditing Cairo after the artefact hunt (#81), not by looking. This file
and `design-system.md` both said the two rim techniques produced "the same 1px inner rim". They do
not.

`drawSquircle` offsets the path inward by half the line width and strokes at 1× — no clip, coverage
evaluated once. `GlassBubble` cannot do that (`bubblePath` takes no offset, and its arrow tip is why
it wants the clip), so it clips to the silhouette with AA and strokes at 2×, letting the clip
discard the outer half. **An antialiased clip multiplies coverages**: where the stroke's own AA is
fractional, the result is clip × stroke rather than stroke.

Rendered both idioms over the same real `createSquirclePath` geometry, same gradient, same fill:

| | pixels differing | max channel delta |
|---|---|---|
| straight runs | **0** | 0 |
| corners | **280** | **8/255** |

Exactly the split the mechanism predicts: on an axis-aligned edge the path lands on a pixel boundary,
coverage is 1 or 0, and squaring changes nothing; on the curve it is fractional everywhere.

Small in absolute terms, and nobody has reported it — but it is capsule-vs-bubble coherence, which
is what #230 and #234 were both about, and it lives in the curvature, which is where the eye was
already being drawn. The tooltip and the dock context menu are the two consumers.

**The fix is not "remove the clip"** — that is what the arrow tip needs. It is to give `bubblePath`
the `offset` parameter `createSquirclePath` already has, so the bubble can use the same
offset-and-stroke-1× idiom and the clip disappears entirely. Offsetting a path that contains a
tangent-joined arrow tip is the fiddly part: the tip radius has to shrink with the offset or the
point deforms. Not attempted here because it is a shape change to a surface nobody complained about,
and it deserves its own before/after render.

⚠️ **Do NOT "fix" it by setting the clip back to `ANTIALIAS_NONE`** (its value before #225). That
removes the multiplication, but it also puts back the hard, aliased clip edge #225 removed — trading
a measured 8/255 on the curve for a visibly stepped one.

#### How it was resolved — and the part of this entry that turned out to be wrong

Fixed the same day, with `scripts/dev/bubble-probe.ts` written first so the claim could be
checked rather than argued.

**The fix.** `bubblePath` grew a trailing `offset` parameter with `createSquirclePath`'s exact
semantics, so `paintGlassBubble` now paints its rim the capsule's way — path offset inward by half
the line width, stroked once, no clip. The clip survives only around the top bevel bloom, which is
a *fill* that has to stop at the silhouette; the doubling only ever bit a stroke straddling the
clip edge. Offsetting the pointer is the fiddly half this entry predicted: a triangle does not
offset like a box, so each of its three corners moves along its own bisector — the protrusion
changes by `offset·(L/(aw/2) − 1)` and not by `offset`, the base widens, the convex tip arc grows
by `offset` while the two reflex base joins shrink by it. The formulas are in the function.

**And the geometry was a second dialect nobody had noticed.** `bodyCorner` emitted each body corner
as 48 straight chords — the technique `createSquirclePath`'s own header says it replaced. So the
bubble and the capsule were not merely reflecting differently, they were not the same silhouette:
127 pixels of coverage differ at r=18, all of them in the corners, up to 17/255. Both now call
`squircleCorner`, extracted from `createSquirclePath` and the only thing in the repo that knows how
a rounded corner is shaped. The extraction was verified byte-for-byte: `glass-probe` renders
identical PNGs and identical pixel dumps before and after it.

🔑 **The part this entry got wrong.** It read a *difference* measurement as the bubble's rim being
WEAKER, and `design-system.md` repeated it. Difference is not strength. Measured directly — mean
|pixel − the same fill with no rim at all|, over the pixels the rim actually touches — the corners
go **15.34 → 15.36 (+0.1 %)** and the straight runs do not move. The two idioms disagree about
where the coverage lands, not about how much rim there is. Nothing about this change is visible,
and the first draft of the probe hid that: it counted which idiom came out *brighter*, which splits
roughly down the middle either way because the rim is bright at the top and dark at the flank — a
number that looks like a result and measures nothing.

So the reasons to have done it are the ones that survive: one silhouette instead of two, one rim
idiom instead of two to keep in step, and a path 11.6× cheaper to build (0.0023 ms vs 0.0268 ms at
300×100 — the three menu bubbles built theirs twice per draw). ⚠️ **Do not reach for this idiom to
make a rim read stronger.** It will not.

⚠️ **The chord polyline was the more accurate curve, not the less.** Against the true superellipse
its error is 0.0043 px at r=32 versus the Bézier fit's 0.0112 px — 2.6× closer, because its
vertices sit exactly on the curve while the fit runs consistently inside it. Unifying made the
bubble marginally *less* faithful to the ideal. At two orders of magnitude below a pixel that
buys coherence for nothing, but do not let a later reader think the chords were the sloppy option.

---

### 94. The two About surfaces were filled, not designed — RESOLVED the same day (2026-08-25)

Filed as deferred in the morning and taken deliberately in the afternoon, which is what it asked
for: the owner picked the rule before a single row moved.

**THE RULE, and everything else follows from it.** The About **window** is the glanceable summary
and Settings → **About** is the detail — macOS's own split, where "About This Mac" is a card with
`More Info…` under it and the full list lives in System Settings. Two consequences that are worth
stating as rules rather than as history:

- **The page is a strict SUPERSET of the window.** No fact may exist in the window and not in the
  page. That is what makes the summary safe to trim: nothing is lost, it is one click away.
- **The window has exactly one way through** — a `More information…` button wired to
  `shellActions.openSettingsPage("about")`. Without it, trimming the card just deletes information
  as far as the person reading is concerned.

Today: the window holds Device / CPU / RAM / Graphics, then the two versions (Operating system,
Nidara Desktop) and the button. The page holds all of those plus Kernel, Uptime, Hyprland, GTK,
GJS, Windowing system, and the one thing a card cannot carry — the update check.

**One reader for both surfaces: `ui/shell/core/SystemInfo.ts`.** ⚠️ This is the rule most likely to
be broken by an innocent-looking change: *a surface asks, it never reads.* The two surfaces each
had their own copy of the same regexes over /proc and /etc, and the divergence reached the user
before it reached us — the same machine said **31 GB** in one window and **31.3 GB** in the other,
because one rounded `MemTotal` and the other printed a decimal. **The duplication that produced
that was in the FORMATTING**, so formatting lives in the reader too, not at the call site. Unknown
is the empty string, never a human word; both surfaces render `settings.about.unavailable`.

The four defects the inventory listed, and what closed each:

1. **Hyprland three times in Settings** — the "Shell" row (whose value said "Hyprland WM" while its
   own subtitle described OUR shell) and the `XDG_CURRENT_DESKTOP` row are both gone. The
   compositor has one row, in Environment, beside the other component versions.
2. **The same fact rendering differently** — `SystemInfo` (above). RAM is one implementation and
   reports **installed** memory: `MemTotal` is what the kernel can hand out, so the raw number
   makes the desktop claim the person has less RAM than they bought (32778376 kB = 31.26 GiB of 32
   GiB). Ceiling to the whole GiB restores it; the reserve is a few percent, far under the 1 GiB it
   would take to round to the wrong number.
3. **Raw machine values as human text** — os-release's `ID` ("endeavouros") is gone from the OS
   row's subtitle. ⚠️ Its replacement, "Name and version", was wrong in the opposite direction and
   the owner caught it on screen: it **promises a number the row often cannot show**. `PRETTY_NAME`
   is by spec the presentable name INCLUDING the version, so where a version exists it is already
   in the value (Fedora Linux 42, Ubuntu 24.04.1 LTS, Nidara 0.1.0), and where the distro is
   rolling there is none anywhere (Arch and EndeavourOS: `BUILD_ID=rolling`, no `VERSION_ID`).
   It reads "Installed distribution" now. **A subtitle names what the value IS; it must not
   advertise a field.**
4. **The split had no rule** — it has one now, at the top of this entry.

🔑 **A row whose value is FIXED is filler wearing a fact's clothes**, and two left the Environment
group for that one reason. `XDG_CURRENT_DESKTOP` printed "Hyprland" a third time. "Windowing
system" could only ever read "Wayland" — Hyprland is a Wayland compositor and the shell cannot draw
without gtk4-layer-shell — so the row was a constant with a reader attached (`sessionType()` went
with it: it had exactly one consumer). GNOME ships that row and is right to: GNOME also runs on
X11. Copying a row from a desktop that can answer it two ways into one that cannot is how a surface
gets "filled rather than designed" in the first place.

**Three traps found while doing it, each of which cost a build:**

⚠️ **`width_request` on a window's content is a FLOOR, and neither `ellipsize` nor
`max_width_chars` may be the ceiling.** GTK sizes an undecorated window to its content's NATURAL
width, and a `Gtk.Label` reports its whole string as natural however it ellipsizes — so the raw GPU
string ("Advanced Micro Devices, Inc. [AMD/ATI] Navi 10 [Radeon RX 5600 OEM/5600 XT / 5700/5700
XT]") stretched the 380px card to ~750px. **GTK4's `max-width-chars` caps what the label ELLIPSIZES
to**, not just what it requests, so the obvious fix cut the value AND left the column half empty
("AMD Ryzen 5 5…" with 236px of room going spare). The ceiling is the PARENT —
`NidaraClamp(card, W, false, W)`, min = max.

🔑 **And the values WRAP; they are never cut.** Owner's rule the same day, when the first fix
shipped an ellipsis: *"no vamos a cortar la información que el usuario quiere consultar"* — a window
whose entire job is to be read may not eat the tail of what it is showing. So every value is
`halign: FILL, hexpand: true, xalign: 0, wrap: true, wrap_mode: WORD_CHAR` (the shape
`scripts/ci/wrapping-prose-check.mjs` enforces; WORD_CHAR so a device name with no spaces breaks
instead of overflowing), and the key label is `valign: START` so it stays level with the first line
of a value that wrapped.

The card is **460px, measured rather than chosen**: at `.about-spec-val` in the shipped font this
host's GPU needs 302px and its CPU 222px, against a key column running 89px (zh-CN) to 143px (ja).
460 − 32 margins − 8 gutter leaves 316px in English and 277px in Japanese, so every CPU and the
common GPU names sit on one line everywhere and only the multi-SKU AMD string takes two in the
three widest-key locales. Widening until that never happened would mean ~500px and still no
guarantee — some device names are longer than any width one picks, which is why **wrapping is the
mechanism and the width is only the comfort**.

⚠️ The wrap path could not be seen on this machine, because this host's string fits — the shape of
path that ships unlooked-at. It was verified by running the real shell against a **fake `lspci`**
(a systemd drop-in prepending a scratch dir to the unit's `PATH`, removed afterwards) reporting a
Navi 21 name: "AMD Radeon RX 6800/6800 XT / 6900 XT / W6800 Pro Graphics" took two lines, complete,
with the card the same width and the key still on the first line.

⚠️ **An unanchored vendor regex matched inside another word.** `/ati/i` for AMD hits
"Corpor**ati**on", so every Intel GPU came back branded AMD. It was caught by running `gpuName()`
over six real lspci strings (AMD, NVIDIA, two Intel, virtio, VMware) — this host has an AMD card,
so the machine that wrote the function could never have seen the bug. Ask Intel BEFORE AMD, and
anchor every alternative with `\b`.

⚠️ **`uptime -p` speaks the PROCESS's locale, not the desktop's** — a Spanish page printed "3 days,
8 hours, 3 minutes". It is also the row no `t()` key fixes cheaply, because day/hour/minute need
plural forms and Russian and Polish have three each. **GJS's `Intl` is ICU and already knows all of
them**: `Intl.NumberFormat(loc, {style:"unit", unit:"hour", unitDisplay:"long"})` +
`Intl.ListFormat` gives "3 días y 8 horas", "3 дня и 8 часов", "3 dni i 8 godzin" — zero new
translation keys. Reach for `Intl` before inventing keys for anything countable or date-shaped.

⚠️ Using it needed one line of `ui/shell/tsconfig.json`: `"lib": ["ES2020", "ES2021.Intl", "DOM"]`,
because `target` is pinned at ES2020 for an unrelated reason (`useDefineForClassFields`) and the
ES2020 lib does not DECLARE `Intl.ListFormat`. **`DOM` must stay in that list** — dropping it takes
`TextDecoder` with it. esbuild ignores `lib`, and the bundle was verified byte-identical (same
md5) before and after the line.

Verified on screen, in Spanish, on the real shell: both surfaces agreeing on 32 GB, Hyprland
appearing once, "Tiempo activo · 3 días y 8 horas", and the card holding a constant width with the
GPU value ellipsized in the summary and complete in the page.

### 98. ✅ RESOLVED — About declares its own app-id, and the rule that floats it became a CI gate (2026-08-30 → 2026-08-31)

Reported from the desktop: opening **About** from the system menu made it take over the pinned
**Settings** icon in the dock, and with Settings open too the dock showed them GROUPED under that
one icon — two windows, one identity, neither of them named About.

One line, not a dock bug: `AboutWindow.tsx` set `appId: "nidara-settings"`. Measured on a running
session, the window arrived as `class=nidara-settings title=About Nidara`, so anything grouping by
app id (the dock, the task switcher, a taskbar somebody else writes) was correct to put them
together. About and Settings ARE related — #94 settled that they are a summary and its detail — but
relation is not identity.

**What landed:** `appId: "nidara-about"`, plus `config/applications/nidara-about.desktop` with
`NoDisplay=true`. The entry is the whole answer to the objection the original comment recorded
("giving it a name of its own would cost it its icon everywhere"): `AppService` builds its registry
from `Gio.AppInfo.get_all()`, which KEEPS hidden entries and only marks them `visible: false`, so
About has a name and an icon in the dock and the overview while never appearing in the app grid as
a launcher. The pinned entry still says `nidara-settings` and still follows Settings — the pin was
never About's.

🔑 **THE RULE THAT BINDS, AND IT IS THE OPPOSITE OF WHAT #98 PREDICTED.** This item said the fix
"has to put the BIRTH class (`org.nidara.shell`) into the match alongside the new one". Both halves
of that were wrong, and both were caught only because the fix came with a checker:

1. **`org.nidara.shell` does not exist.** The shell is `org.nidara.desktop` (`ui/shell/app.ts`).
   A rule naming the other one matches nothing, silently.
2. **About's rule must NOT move to its new class, and must not name the birth class either.**
   `float`/`center` are STATIC effects: evaluated once at open, matched against `initialClass`.
   `nidara-about` does not exist yet then (it is stamped at MAP), and `org.nidara.desktop` is what
   *every* window of the shell process is born with — so floating on it would float **Settings**
   too, permanently, since a static effect is never re-evaluated and cannot be taken back. The
   initial title is the only thing that tells the two apart at that instant, and `^About Nidara$`
   stays.

⚠️ So "never match a title" is retired as an absolute: for two windows of one process there is
nothing else at creation. What replaced it is checkable — a matched title must be a literal some
window in `ui/` actually sets, which makes the real hazard (wrapping that title in `t()` for i18n,
breaking the rule in every locale including English) a CI failure instead of a silent one.

The gate is `scripts/ci/hypr-rule-check.mjs`, wired into the `hypr-config` job; the mechanism is in
`dev-workflow.md` → "A window rule matches an IDENTIFIER, and a static rule only ever sees the one
the window was BORN with".

**Not resolved with it:** the second half reported alongside — focusing a window through the shell
does not raise it — was never the same defect and is now item **#102**.

### 99. ✅ RESOLVED (measured 2026-09-22) — the installer cannot fit on a screen shorter than its own floor (2026-08-30)

> **Queue entry: #312.** Reorder it, schedule it and close it there; what stays here is the rule and the measurements.

Found while chasing the installer's window rule, not caused by it.

`ui/installer/widget/InstallerWindow.ts` sets `minWidth: 960, minHeight: 760` as well as the
defaults, and a `set_size_request` is a floor GTK will not go under. On a 1366x768 laptop — the
live medium boots on whatever hardware someone has — the usable height is 768 minus the bar (40)
and the dock (100), i.e. 628. The window asks for 760, the clamp added in #299 tries to shrink it
to 628, and GTK refuses; the excess goes out the top, which is the very shape #299 exists to
prevent.

Not measured on such a screen — derived from the numbers, and worth a VM at 1366x768 before
deciding anything. The fix is not the rule: it is either a smaller floor (does the wizard's content
survive a 1366x768 work area?) or a live-medium layout that gives the installer the screen. The
window rule is not where this lives — see `dev-workflow.md` → "A window rule matches an IDENTIFIER,
and a static rule only ever sees the one the window was BORN with".

✅ **Measured, and it fits** — on the live medium of `nidara-2026.09.21`, monitor set to
1366×768 before the installer launched. Hyprland reserves 40 px (bar) and 100 px (dock), leaving
628; the window opens at **[84,49] 1198×610** and stays that size on every page walked (Welcome,
Region, Select disk in both modes, Create account), with the header, the footer and Continue on
screen and nothing under the bar or the dock. What does not fit a page scrolls INSIDE it (the
time-zone card, the LUKS row, the partition table).

Two layers do it, and neither is the one this entry expected:
- **#312** took the 960×760 floor out: the width comes from WINDOW_LAYOUT, the height is measured,
  capped at 90 % of the smallest monitor, and the minimum is `WINDOW_LAYOUT.minHeight` (480).
- **our own Hyprland config** (`clampFloating` in `hyprland.lua`, #511) fits every floating window
  into the usable area minus `GAPS_OUT + BORDER_SIZE` per side: 628 − 2×9 = **610**, exactly
  what was measured. The installer's own cap (768 × 0.9 = 691) is the looser of the two; the
  compositor is what makes it fit, and it can because 480 < 610 — a client floor above the
  usable area is the case `lastAsk` exists for, and it would be back.


### 101. ✅ RESOLVED 2026-09-22 — nobody could read what the setup commands printed (2026-08-31)

> **Queue entry: nidara-iso#10.** Reorder it, schedule it and close it there; what stays here is the rule and the measurements.

✅ **The half this item was named for is fixed**, and the measurement that fixed it replaced the
premise: the log did not stop "one command short of the end". **No** custom command's output was
kept at all — archinstall 4.4 runs them without `peek_output` and drops a successful command's
output (read in its source, confirmed on the clean install of 2026-09-22: five commands, zero lines).
The old `cmd_output.txt` observation was from an earlier archinstall. The fix wraps each command to
keep its output in `/var/log/nidara-install-commands.log` and repeats its warnings in our own log —
see dev-workflow.md, "What `custom_commands` print reaches nobody unless we keep it". That is what
makes nidara-setup's icon-theme `[WARN]` (v0.10.1) reach a person at last.

✅ Also no longer true: "`nidara-setup` creates `.config/{hypr,kitty,nidara,uwsm}` as `1000:0`". Fixed
by #376 (`chown "$REAL_USER:"`, trailing colon — see the note in `bin/nidara-setup`).

✅ **And the two leftovers from the same review were already settled** when this was re-read on
2026-09-22: the progress bar has shown NAMED phases since #307 (four until 2026-09-23, five since,
with real package counts — dev-workflow.md, "The run page counts what it can"), and the
hostname's place was researched and DECIDED on 2026-09-03 (the comment in `steps/account.ts`:
Calamares and subiquity put it with the account, so it stays, with a line saying what it is for).

### 102. ✅ RESOLVED — the shell's one door now raises as well as focuses (2026-08-31, same day)

`HyprlandState.focusWindow()` dispatched `hl.dsp.focus({ window = … })` and stopped there, so
selecting the second of two grouped windows from a dock icon focused it **under** whatever was on
top. Clicking the window itself did both, and that asymmetry was ours: Hyprland's `Actions::focus`
(`src/config/shared/actions/ConfigActions.cpp`) ends at `fullWindowFocus()` and never touches the
stack — raising is a separate dispatcher. The method now sends `focus` and then
`hl.dsp.window.alter_zorder({ mode = 'top', window = … })`.

**One method, six routes.** Dock menu, window switcher, tray, notification actions,
`nidara-ipc focusWindow`, the MCP `focus_window` verb and the Assistant all arrive at this method,
which is why the fix is two lines and why verifying it through the dock alone would have proved
one route out of six. The IPC description had said "Focus/raise a window" since it was written;
it is true now.

**Deliberately NOT changed: `focusDirection`.** It reaches a window through the shell too, and
`alter_zorder` with no selector would raise whatever the move landed on — but the same verb is
bound to `Super + <arrow>` in `hyprland.lua`, where nothing raises either. Making the IPC form
raise would give one behaviour to the keybind and another to the identical verb next to it. If
that is ever revisited, revisit both.

**The schema, from the binary rather than from memory** — `strings /usr/bin/Hyprland` carries it:
`hl.window.alter_zorder: expected a table { mode, window? }`. `mode` is `'top'` or `'bottom'` and
an unrecognised value is an ERROR, not a silent no-op. ⚠️ The window field is only *nominally*
optional: `alterZOrder` resolves it through `xtract`, which falls back to the **focused** window
when it is absent — and a mistyped key is dropped in silence, which is the standing trap from
`architecture.md`. Both calls go through `_winSel()`.

🔑 **How it was measured, and the two instruments that had to be fixed first.** Driving the
owner's own session was not an option, so the experiment ran in a **nested Hyprland** — same
0.56.2, its own config, two identical `kitty` windows in flat red and flat blue, both centred and
both covering the output, so the frame's dominant colour names the window in front and nothing
else. The recipe and its two traps are in `dev-workflow.md` → "A nested Hyprland is the bench for
anything about windows". Result, from a clean state each time:

    bug state (blue on top, red focused)      focus only  → blue still on top   the defect
    same state, focus + alter_zorder(red)                 → red on top, red focused
    same state, focus + alter_zorder(blue)                → blue on top, blue focused

**The order of the two dispatchers was measured, not reasoned, and the first attempt to measure it
was worthless.** `alterZOrder` ends with `simulateMouseMovement()`, which looks like it must hand
focus back to whatever is under the pointer when `input:follow_mouse` is `1` — an argument for
raising first. Parking the pointer with `hl.dsp.cursor.move` and comparing both orders gave two
green branches; then the precondition was checked and **a warped cursor does not refocus at all**,
so the comparison had never exercised the mechanism. Re-run with real motion injected by
`nidara-input move` (positive control first: crossing the border between the two windows under
`follow_mouse = 1` *does* move focus), both orders kept the target focused, 3/3 each, under
`follow_mouse` 1 and 2. So the order is free. Focus goes first because its degraded form is the
harmless one: if a selector ever stopped resolving, the raise lands on the window just focused
instead of on a stranger.

`hyprctl --batch "dispatch … ; dispatch …"` was also tried and works in one process, and was NOT
used: the batch separator is `;`, so an argument that ever contained one would split into two
commands, and a batch merges the two error lines `_dispatch` would otherwise log separately.

---

### 92. ✅ RESOLVED (2026-09-07, PR for #323) — `--nidara-state-selected` never followed the accent on the login screens (2026-08-25)

> **Queue entry: #323.** Reorder it, schedule it and close it there; what stays here is the rule and the measurements.

Small, and found by trying to give it a light-mode value. `ui/greeter/style.scss` declares
`--nidara-state-selected: rgba(0, 136, 255, 0.22)` in its pre-load palette — the default blue —
and `accentCssFor()`, which overwrites every other accent token at runtime, **does not emit this
one**. So a user who picked green gets green everywhere on the login screen except the selected row
of a dropdown, which stays blue forever. The shell is unaffected: `nidaraVars` emits it from the
accent like everything else.

The fix is one line in `accentCssFor()` (emit `--nidara-state-selected` with the mode's alpha), and
it was NOT taken here on purpose: that function is shared with the shell's own token path, so it
needs checking against both consumers rather than being tacked onto a skin change. Left with the
alpha it has.

⚠️ It is also why the light skin does not redefine it. `window.skin-light *` out-specifies
`accentCssFor()`'s bare `*`, so a copy there would not be a lighter selection — it would PIN the
accent to whatever was typed, for every user who chose a different one.

**Fixed 2026-09-07.** `accentCssFor()` emits it now — TWICE, which is what the entry above was
circling without naming. The light half cannot live in the stylesheet (a value typed under
`window.skin-light *` PINS the selection for every user who chose another accent), so the emitter
writes both selectors from the SAME accent: the bare `*` at 0.22 and `window.skin-light *` at 0.16,
which are the shell's own two alphas from `ui/lib/nidara-kit/platform/theme-tokens.ts`. The sheet keeps the default blue
as the pre-load value, for the frame before the accent CSS lands and for a config with no accent.

🔑 The generalisable half: **a skin that is a CLASS out-specifies a runtime emitter's bare `*`, so
anything the skin needs to override must be emitted by that same emitter, not typed in the sheet.**
Verified by resolving the token through a real GTK cascade under both skins with a green accent
(`color: var(--nidara-state-selected)` read back off a label): rgba(121,183,87,0.22) dark,
rgba(121,183,87,0.16) light. Not yet seen on a real greeter — that needs the VM.

### 103. ✅ RESOLVED 2026-09-14 — three appearance keys had two homes (2026-09-13)

> **Queue entry: #536.** The rest of the portal (Secret unrouted, four interfaces with no backend,
> GTK3 dialogs) is **#535**.

The appearance contract (architecture.md) says every setting has ONE home, and #534 moved the accent
and the mode to gsettings. `icon-theme`, `cursor-theme` and `gtk-theme` still live in
`appearance.json` and are pushed over gsettings by `ThemeManager.applyAll()` on every start, so a
`gsettings set` of any of them reaches every app through the portal, never reaches the shell, and is
reverted at the next login. Do the same move #534 did; the cursor's listener also has to reach
Hyprland and the Xcursor default (#72).

**Resolved 2026-09-14 (#536, folded into #573).** `ThemeManager.loadSettings()` reads all three from
`org.gnome.desktop.interface` and follows `changed::gtk-theme` / `icon-theme` / `cursor-theme`; the
cursor's handler goes through `setCursorTheme`, so Hyprland and the Xcursor default follow too.
`applyAll()` no longer pushes anything over them, `gen-dconf-defaults.sh` now ships the GTK and
cursor theme as system defaults beside the icon theme, and `appearance.json` itself is gone — its
Nidara-only keys live in `org.nidara.appearance`. No migration was needed for these three: every
earlier start had already pushed the file's values into the keys.

### 100. ✅ RESOLVED 2026-09-15 (#581, closes #305) — the shell grew 460 MB over 21 hours, and it was undisposed Cairo contexts (2026-08-30)

🔑 **Cause (2026-09-15): undisposed Cairo contexts in draw functions, driven by animation.** A GJS
`cairo.Context` lives until its JS wrapper is collected, and GJS's collector runs on JS-heap pressure,
which a draw function barely creates — so every frame's context (and the surface
`Gdk.cairo_set_source_pixbuf` copies an icon into) waits in the NATIVE heap. Characterised live with a
10 s `/proc` sampler and one action per step: opening Settings +7 MB, a cursor theme +11 MB once (a
cache: the second switch +0), mode/accent/night light/widget toggles 0 — and **30 s of pointer over
the dock: +325, +309, +100 MB** (heap 140 → 874). Reproduced headless (ten 128 px icons repainted
while their size animates): 5 → 647 MB in 40 s without `cr.$dispose()`, 5 → 14 MB with it. The fix is
`ui/lib/nidara-kit/platform/cairo-draw.ts` (`set_draw_func(cairoDraw(…))`, dispose in a `finally`) on all 25 draw
functions plus `$dispose()` after `MorphRevealer`'s `append_cairo`, enforced by
`scripts/ci/cairo-dispose-check.mjs`. **Verified live on the fix, same protocol:** three 30 s dock passes, native heap 113 → 113 → 113 MB
(RSS 271 → 273), against +325/+309/+100 MB before. The rule that binds: every `set_draw_func` goes
through `cairoDraw`, every `append_cairo` is disposed — CI enforces both. Still open, and separate:
the dock animation costs ~40 % of a core while it runs. The history below is kept because the
measurements in it are still true.

> **Queue entry: #305.** Reorder it, schedule it and close it there; what stays here is the rule and the measurements.

Found while pricing whether Settings should be its own process. It should not be — but the number
that came out of the measurement is worth more than the question that prompted it.

⚠️ **That "should not be" was REVERSED on 2026-09-14** (#571): it priced memory only, and the case
for a separate process is failure isolation — four shell SIGSEGVs that day came from code Settings
runs. The split is now three phases (#573 settings to GSettings → #571 → #574); see architecture.md
→ "Where a setting lives". The memory measurement below still stands.

    fresh shell, Settings never opened      RSS 330.1 MB   PSS 202.7 MB   (stable over 30 s)
    the same unit after 21 h 21 m uptime    RSS 792.5 MB   PSS 637.9 MB

330 MB is the figure this project has always quoted as healthy, so the fresh number is right and the
old one is growth, not a bad baseline. Where it sits, from the old process's `smaps` before it was
restarted:

    [heap]                453.1 MB     native malloc
    /usr/lib/libLLVM      83.5 MB      Mesa's shader compiler, shared + clean, not ours
    [anon:js-gc-heap]     42.1 MB      the JS side, and it is SMALL

🔑 **So this is not widgets kept alive in JavaScript.** GJS's GC heap is 42 MB against 453 MB of C
heap, which points at native allocations — Cairo/pixman surfaces, GdkTextures, Pango layouts — that
something keeps a reference to, or that are never returned to the allocator.

For scale, the thing it was measured against: **the hidden Settings window retains 15.3 MB**
(345.4 with it built and hidden, 330.1 without it, and re-opening is free). Whatever is eating
460 MB is thirty times that and has nothing to do with it.

⚠️ Not yet characterised, and the evidence was destroyed by the restart that produced the clean
baseline: whether the growth is monotonic with uptime or driven by activity (that session had heavy
Settings, overlay and window-probe traffic), and what allocates it. The way to find out is to leave
a shell up and sample `smaps_rollup` on a schedule, with the desktop idle for one arm and exercised
for the other — an idle arm that also grows is a different bug from one that does not.

### 109. ✅ RESOLVED same day (2026-09-20) — Qt applications get our colour scheme and NOT our icon theme

Found while answering "why is Telegram always dark" — which turned out not to be ours, but this was
underneath it. `telegram-desktop`'s own log, on a normal launch into a healthy session, says
`Icon theme: hicolor` while the portal was serving `icon-theme` → `Papirus` the whole time.

**What was measured, and it is the part worth keeping.**

- **Qt reads nothing from GTK's `settings.ini` by itself.** `strings libQt6Gui.so.6` matches
  `gtk-icon-theme-name`, `gtk-font-name`, `gtk-application-prefer-dark-theme` and
  `gtk-3.0/settings.ini` **zero** times. So everything a Qt app knows about this desktop arrives
  through its platform theme plugin, and nothing else.
- **`libqxdgdesktopportal.so` carries the colour scheme and the FILE DIALOG, and nothing else.** Its
  symbols are dominated by `QXdgDesktopPortalFileDialog`; it matches `org.freedesktop.appearance`,
  `color-scheme` and `SettingChanged`, and has **no icon-theme strings at all**.
- **`libqgtk3.so` carries all of it**: `notify::gtk-icon-theme-name`, `notify::gtk-font-name`,
  `notify::gtk-application-prefer-dark-theme`, and it subclasses QGnomeTheme
  (`QGnomeTheme::updateColorScheme`, `requestColorScheme`), so the colour scheme comes with it.
- **The end-to-end proof used the app that raised it.** Telegram logs the icon theme it resolved, so
  it was run twice under `cage` with the headless wlroots backend and a throwaway `-workdir`:

  | `QT_QPA_PLATFORMTHEME` | Telegram resolved |
  |---|---|
  | `xdgdesktopportal` | `Icon theme: hicolor` |
  | `gtk3` | `Icon theme: Papirus` |

**Fixed** in the three places that set it — `defaults/uwsm/env`, `bin/nidara`, and the
`bin/nidara-setup` migration, which now rewrites a stale `qt6ct` **or** `xdgdesktopportal` to `gtk3`.
Sandboxed apps are unaffected: Qt detects flatpak/snap and uses the portal regardless of this value
(the plugin's own `flatpak`/`snap` strings). No new dependency — both plugins ship in `qt6-base`, and
`gtk3` was already in `depends`.

⚠️ **What was NOT measured, stated so nobody repeats the search.** Qt's `colorScheme` value itself,
under either plugin. There is no Qt application on a Nidara box that follows the system by default —
a freshly created Telegram renders DARK with the session in light mode, identically under both
plugins, because its Auto-Night Mode ships disabled — and the `qml` runtime refuses to load any
document on this machine ("Did not load any objects"), so the property could not be read directly.
The colour half rests on two things instead: `libqgtk3` carries the QGnomeTheme colour-scheme
machinery, and the GtkSettings value it reads is one we already write and have verified with a real
GTK3 app (light mode → `prefer-dark=false`, bg `rgb(246,245,244)`). If a Qt app ever comes out on
the wrong side of dark/light, that is the untested link.

🔑 **The comment that caused it** said "no qt6ct/Kvantum config is needed", which was true of COLOURS
and got read as true of everything. Icons and fonts were never covered by that sentence.

⚠️ **A silent near-miss in the fix itself.** The migration was first written as one `sed` with an
alternation — `s|^…=\(qt6ct\|xdgdesktopportal\)$|…|` — and the `s` command's delimiter is `|`, so
`\|` reads as an escaped delimiter and not as alternation. It matched nothing, and `bash -n` is
happy with it. Caught by running it against all four inputs (both stale values, the new value, and a
user's own custom value, which must not be touched). Two separate `-e` expressions now.

### 40. ✅ RESOLVED 2026-10-06 — the Activity Island on its own layer surface: residuals (2026-07-26)

**✅ RESOLVED 2026-10-06 by #708 point 3** — the island and the app grid are panels of the bar's
window again (commandment 5, no exceptions), and `IslandWindow.ts` / `AppGridWindow.ts` are gone.
Every residual below belonged to the separate surface and left with it. (The `dismantle()` leak noted at the end had been fixed in passing before.)


The whole Activity Island — compact capsule included — moved out of the bar's window into
`nidara-island` (`surfaces/island/IslandWindow.ts`, OVERLAY level) so Hyprland's blur finally
reaches the bar capsules underneath: a surface cannot blur its own siblings, which is why they
read sharp through the glass before. A deliberate, documented exception to commandment 5 (see
`architecture.md` / `state-and-ipc.md`).

**The capsule moved on the second pass, and the first pass is the lesson.** Leaving it on the bar's
surface while only the modes moved cost a cross-window coordinate bridge in `MorphRevealer` — and
made both surfaces paint glass over the same pixels mid-morph, whose blurs stacked into a seam the
user caught immediately on close. Splitting an object that morphs across two surfaces is the wrong
shape; the bridge is deleted, not refactored.

What it left behind:

- **The surface is MONITOR-SIZED and always mapped.** Anchored on all four edges with
  `exclusive_zone = -1` — anything else and the bar's own 40px reservation pushes the surface, and
  therefore the capsule, off the bar row. So there are now two permanently-mapped full-monitor
  blurred layers instead of one. Damage tracking should make the idle cost of a static transparent
  surface near zero (the bar has lived this way forever), but **that is reasoning, not a
  measurement** — if a GPU-idle regression appears, this is the first suspect, and the fix
  direction is a surface sized to the bar row when collapsed and to the monitor while a mode is
  open (resize on open/close, never per frame).
- ~~The capsule is now at the MONITOR centre, not the bar-surface centre.~~ **RETRACTED the same
  day — the premise was false.** It assumed a side dock's exclusive zone insets the bar's surface.
  It does not: layer-shell arranges a surface requesting `exclusive_zone > 0` against the FULL
  output area, and only surfaces asking for zone 0 are pushed into the remaining usable area. The
  bar asks for 40. Measured on DP-1: `hyprctl monitors -j` reports `reserved [0,40,0,100]` with a
  bottom dock, while `hyprctl layers -j` still puts `nidara-bar` at `0 0 2560 1440` — the full
  monitor. So **the bar and the island are the same rect in every dock configuration**, the capsule
  does not move, and `measureOverflow`'s budget is unaffected. (The first pass's `sourceOffset`
  therefore always computed 0 — dead code, correctly deleted with the rest of the bridge.) The
  misleading claim came from a stale "trade-off" comment in `Bar.tsx`, now corrected in place.
- **The island is above the DOCK now.** It used to be in the bar's window, which stacks below the
  dock; on OVERLAY it stacks above. An expanded mode tall enough to reach a bottom dock will draw
  over it instead of under. No mode is that tall today.
- **UNVERIFIED BY EYE: the double blur.** The bar blurs the wallpaper; the island blurs
  bar+wallpaper on top of that wherever it covers the bar's OTHER capsules (AppTitle, clock, tray).
  Whether their 1px inner white edge survives that or smears is a judgement only the user's eye can
  make (screenshots hide exactly this class of artifact).
- **Pre-existing leak found in passing, NOT fixed:** `MorphRevealer.dismantle()` calls
  `this.sourceGhost?.unparent()` — the field is `sourceGhosts` (an array), so the optional chain
  no-ops and every source-ghost twin leaks its parent link. Harmless today (island revealers are
  long-lived and `dismantle` is never called on them), one line to fix when someone is in there
  for a real reason.

### 51. ✅ RESOLVED 2026-10-06 — the island↔bar tracking (2026-08-04)

**✅ RESOLVED 2026-10-06 by #708 point 3** — the island and the app grid are panels of the bar's
window again (commandment 5, no exceptions), and `IslandWindow.ts` / `AppGridWindow.ts` are gone.
The "mechanical fix" the owner asked for turned out to be the simplest one: one surface. The capsule is a child of the bar's own overlay, so it is level with the bar by construction — no watch, no `layerTop`, no `setTopOffset`.

The watch in `Bar.tsx` is correct, costs nothing in a healthy session and is verified end to end
(`architecture.md`), but the owner's call after seeing it is explicit: **it is still too much logic
for what it buys**, and the direction to aim at is a mechanism that holds the island level *by
construction* rather than shell code that notices and corrects. Recorded so nobody mistakes the
current state for the intended end state.

What has already been tried and must not be re-proposed as-is (measured, `architecture.md`):
sharing the bar's `exclusive_zone`; `zone = 0` + `margin_top = -40` (perfect vertically, **50px
off-centre horizontally with a side dock** — half the dock's own reservation, demoed live).

The two avenues that are actually still open:

1. **Upstream Hyprland: an event when a monitor's reserved area changes.** This is the missing
   primitive and the honest fix — `arrangeLayersForMonitor` already knows the usable area changed,
   and today nothing on the IPC socket says so, which is the ONLY reason the shell polls. With it,
   the watch collapses into one `hs.connect(...)`. Nidara has landed upstream work before
   (Aylur/astal#451), so this is a realistic PR rather than a wish.
2. **`zone = 0` + negative margins cancelling OUR OWN reservations on all four edges.** Foreign
   reservations (the error bar) then come for free from the compositor and only our own dock needs
   bookkeeping — which the shell sets itself, so it is an event we own, not a poll. Two known
   catches, both real: it relies on the bar being arranged BEFORE the dock (creation order, not
   something Hyprland promises), and with `zone = 0` the compositor never tells the client where it
   put the surface, so `occupiedRect` loses the position it exists to report.

Considered and dead: making the island a Wayland **subsurface** of the bar (it would track the parent
perfectly and for free, but a subsurface is composited as part of its parent's layer surface, which
costs the island its own blur pass — the entire reason it is a separate surface at all).

### 68. ✅ RESOLVED 2026-10-06 — the island losing pointer input (2026-08-13)

**✅ RESOLVED 2026-10-06 by #708 point 3** — the island and the app grid are panels of the bar's
window again (commandment 5, no exceptions), and `IslandWindow.ts` / `AppGridWindow.ts` are gone.
Both halves had one root: a capsule and chips on a surface whose input region was MEASURED. They sit inside the bar strip now, a constant rect that cannot fail to measure, so the whole family (an empty stamp, a torn stamp, chips missing from a stamp) has no cause left, and its machinery (`holdRegion`, `scheduleVerify`, the `NIDARA_ISLAND_REGION_TRACE` trap) went with the file.


Two failures wearing one symptom. The trap armed for the second one caught the FIRST.

#### ✅ Fixed: the island goes fully dead on resume from suspend

Reported by the owner 2026-08-13: *"coming back from sleep the activity island was left with no input
until I reloaded the UI"*. The trap had it on the first occurrence:

```
05:16:56  stamp #421 rects=3 hitTargets=6      ← last before suspend (05:33)
09:20:15  stamp #422 rects=0 hitTargets=6      ← 8s after resume: an EMPTY region
[09:53:24] nidara-ui: DEV mode                  ← the owner's reload, 33 minutes later
```

🔑 **Six live targets, zero measurable, and an empty region stamped over a good one.** `boundsOf`
returns null for a widget that is not mapped or has no allocation, so the union came out empty and
`set_input_region` was handed nothing — which is not "click-through pending a correction", it is the
terminal state. **The capsule is permanent furniture that had no re-stamp trigger of its own:** the
revealers have `onAllocated`, the morph has `onDone`, and neither runs when no mode is open. Nothing
was ever going to correct it.

⚠️ **Why only this surface can die this way.** `Bar.tsx` unions an unconditional
`{0,0,monGeo.width,BAR_H}` strip — a constant that cannot fail to measure, so the bar always stamps
*something*. The island's capsule is CENTRED and changes width, so it has no such constant; it is
measured, and measurement has an unmeasurable state. Same file, same job, opposite failure mode.

**The numbers that sized the fix** (2435 stamps of the owner's log): only 7 stamps ever had
`rects=0`, and **6 of them are `stamp #1`** — the first of a session, before any layout, each
corrected milliseconds later. The 7th is #422. So the condition is real but never benign
mid-session, which is exactly what `everStamped` keys on.

**The fix** (`IslandWindow.ts`): `paintedBounds` now reports `targetsLive`/`targetsMeasured`, and
`updateInputRegion` **holds the region already on the surface** instead of blanking it when targets
are live but none measurable — plus a backing-off re-stamp ladder (`holdRegion`) and a
`row.connect("map")` hook, the trigger the permanent furniture never had.

🔑 **Holding is only correct because there is something to hold.** Before the first successful stamp
there is no region, and a Wayland surface with none takes input across its whole buffer — this one is
monitor-sized, so it would swallow every click on screen. That is why `everStamped` gates the guard
and why those six `stamp #1`s must keep stamping empty.

#### 🟡 The chips alone losing input — REPRODUCED AND MEASURED on a live session (2026-08-13), one cause fixed, root cause not yet proven

The original 2026-08-12 report — *"sometimes the inactive island's icons stop taking mouse input, only
the closed active island responds"* — describes the chips going dead while the capsule still works.
The resume bug kills the capsule too, so it is **not** established that they are the same thing.

🔑 **It was finally caught IN THE ACT** (user reported it live, 2026-08-13 15:24). What made that
possible was measuring the SYMPTOM instead of the suspected mechanism — see the probe below. On the
user's dead island:

- both chips: **0 pixels changed** on hover, at every pointer position — no input at all;
- the capsule: **19 pixels changed** on hover, and its response spanned exactly `[1091, 1385]`, i.e.
  **its stamped rect matched its painted rect perfectly** while the chips beside it were unreachable;
- the island had been at rest for ~3 minutes with **no stamp** since `#355 rects=3 hitTargets=6`;
- forcing a re-stamp revived them (**30.7 px** response) — which also proved the probe can fire, so
  the zeros before it were real and not a dead detector.

▶️ **The probe (reusable, and the thing to reach for next time).** Hover a chip with the RAW injector
and diff its pixels: `nidara-input move <x> <y> 2560 1440`, screenshot, `magick compare -metric AE`
on a crop of that chip. Alive = the chip repaints its hover border; dead = pixel-identical.
⚠️ **`nidara-click` cannot be used for this**: it yields the island's input region click-through
before acting, so it would test nothing. ⚠️ **And gate the probe on a SETTLED island**:
`islandBounds` unions the REVEALER rects, so a closing panel still reads as "the island" — a 474px
player panel sailed through a `<600` gate and got hovered at its edge, producing two false DEADs
before the gate was tightened to "geometry unchanged across 0.7 s AND no stamp in flight".

✅ **Fixed: the PARTIAL-measurement hole** (`IslandWindow.updateInputRegion`). `holdRegion` from the
whole-region half only engages when NOTHING measures — `targetsMeasured === 0`. The moment ONE target
survives, the region goes out **missing the others, with no retry and no trigger that would ever
re-cut it**. That is not theoretical: instrumented on this session, **116 stamps in ten minutes went
out dropping a chip the island was showing, two of them dropping the CAPSULE itself**, every one with
`measured > 0` so the guard stayed quiet. Now a stamp with any `missing` target keeps its stamp (the
best region describable that instant) and climbs the same retry ladder.

✅ **Fixed: the chips had no re-stamp trigger of their own.** The capsule re-stamps from its glass
`resize`, a mode from its revealer's `onAllocated` — the chips had only a fixed **400 ms** guess
(`Bar.tsx` → `onBackgroundChanged`), which has to be wrong only once, since nothing else re-cuts the
region for them. `ActivityIsland.onChipsSettled` now fires on each chip revealer's
`notify::child-revealed` — the frame the slide actually ends and the row's final rects exist. Both are
kept: the timer covers a reveal that never animates, the signal one that outlasts it.

✅ **Fixed: the row re-entering the hit set had no trigger either.** The `STALE` check fired
**organically for the first time** at 2026-08-13 04:38 — *"stamped 1 target(s), 6 are live now and
nothing re-stamped"* — which is a DIFFERENT path from the one above: `hitTargets()` returns the
capsule alone while the row is faded out, so every stamp taken with a mode open drops the chips' rects
**deliberately**, and the symptom appears the moment nothing re-stamps once they ramp back. That
re-stamp comes from `MorphRevealer.reveal`'s `onDone`, which does not run when the morph is
INTERRUPTED (a mode switched mid-close). `Bar.tsx` now also re-stamps when `indicatorRow.opacity`
crosses back off zero: opacity does not affect `compute_bounds`, so that crossing is already a
measurable layout, and it costs one stamp per morph. Note this path is invisible to both guards above
— the chips are not `missing`, they are legitimately *excluded*, so neither the retry ladder nor
`onChipsSettled` would ever have covered it.

⚠️ **None of the three was the cause**, and the trap said so within minutes of them landing — worth
keeping as the record of what "the fix is in, the bug is not fixed" looks like when the instrument is
good enough to tell you.

✅ **THE CAUSE: the stamp reads a TORN layout, and measuring more carefully cannot help.** Caught
2026-08-13 16:55, minutes after the triggers above were merged:

```
#61  capsule=1091 297x32   agent=1396  dots=1436     healthy
#62  capsule=1174 132x32   agent=1479  dots=1519     impossible
     MOVED, 600 ms later:  agent is at 1314, dots at 1354
#63  7.6 SECONDS later, still wrong          #64  correct again
```

🔑 **#62 is geometrically impossible and that is the whole proof.** A 132-wide capsule at 1174 IS a
212-wide group centred on 1280, so the chips belonged at 1314/1354 — the stamp recorded 1479/1519, a
**173 px gap** between the capsule and a chip the layout puts **8 px** apart. One pass of
`paintedBounds` read the capsule with its NEW allocation and the chips with their OLD one, because the
`glassArea "resize"` hook fires from **inside `size-allocate`**, before the row's siblings have been
re-allocated. Then nothing re-stamped for 7.6 s, and for 7.6 s the chips took no input.

None of the three triggers can see this: nothing is `missing` (everything measured), `child-revealed`
does not fire (the chips are not revealing, they MOVED), and the opacity crossing already happened.
**The measurement was wrong, not incomplete** — which is why every guard aimed at absence missed it.

**Fix**: after every stamp, re-measure once the tree is still and re-stamp if the geometry moved
(`scheduleVerify` in `IslandWindow.ts`). **DEBOUNCED, not merely coalesced**: during an animation
stamps arrive every ~7 ms, and verifying per stamp would double the work on a path the blur region
also pays for. Pushing the timer forward on each stamp buys **one** extra measurement per animation
instead of ~20, taken where it matters — after the last frame, on the state that will persist. The
yield path records an empty `stampedRects` and cancels the pending verify, so a yielded (deliberately
click-through) surface is never read as torn and stamped back over the agent's own clicks.

**Verified**: `TORN` fires (13 times over 32 cycles, i.e. the condition is real and frequent), and
after it **0 `MOVED` and 0 `STALE` survive** where `MOVED` had been reporting the stale region before.
32 cycles, 0 deaths, against a pre-fix reproduction that hit within 2 cycles. Cost measured in stamps
per cycle: overview ~13 before and after, agent ~93–106 before and after.

⚠️ 32 clean cycles is evidence, not proof — the pre-fix rate varied between 1-in-2 and 1-in-25. If it
returns, the trap now has a fourth column to check (`TORN` firing but the geometry still wrong would
mean the verify's own 50 ms window is too short).

🔑 **The mechanism it would have to be.** `ActivityIsland.hitTargets()` returns the capsule ALONE
while `indicatorRow.opacity === 0` — deliberately: leaving faded chips' rects stamped puts an
invisible dead patch in the bar, which under a grab is read as a press INSIDE and neither dismisses
nor passes through. So any stamp taken while a mode is open drops the chips, correctly, and becomes
the reported symptom **only if nothing re-stamps once they ramp back**. And nothing has to: the morph
ramps opacity in `applyProgress` without a relayout, so `onAllocated` never fires on the way out. The
one thing that re-stamps is `MorphRevealer.reveal`'s `onDone` (wired in `syncIslandModes`).

⚠️ **The blur region survives this same premise only because of `BLUR_PAD_X = 200`.** Its own comment
says so — *"a re-stamp mid-morph measures a union without them, and on the way back OUT they ramp up
again with no relayout to re-measure. They land inside the pad"*. **The input region has no pad.**
Same premise, no net. If this turns out to be the bug, that asymmetry is where to look first.

**Ruled out by measurement (2026-08-13), ~460 stamps, 99 of them capsule-only:** clean open/close of
all four modes; mode switches at 100 ms (mid-morph); close-then-reopen inside the closing morph;
computer-use yield with a mode open AND with the island closed; a chip changing while a mode is open
(the `onBackgroundChanged` 400 ms deferred stamp). **0 stale regions.** In every one of those the
`onDone` re-stamp arrives. So the failure is not in the deterministic paths, which is consistent with
"sometimes" and is why guessing at code next would be wrong.

▶️ **What is armed:** `NIDARA_ISLAND_REGION_TRACE=1` (`IslandWindow.traceStamp`) logs every stamp
**with the actual rect it put in the region, per named target** (`capsule=1091,8 297x32 agent=1396,8
32x32 …`; a trailing `-` on the name means the chip is deliberately collapsed, so its `NULL` is the
healthy resting state), plus `measured=` and `MISSING=`. It fires a CRITICAL on `STALE` (target count
later exceeded), on **`MOVED`** (the targets are at different coordinates 600 ms later with no stamp
in between — the region is at the old numbers), and logs `HELD` / **`PARTIAL`** whenever the guards
above decline to blank or complete the region.

🔑 **Why the counts alone could never have caught this, and the shape of the mistake.**
`hitTargets()` returns all five chips always, and three of them are legitimately collapsed at any
moment — so `hitTargets=6 measured=3` is BOTH the healthy resting state and the broken one. "Live but
unmeasurable" and "deliberately absent" are the same number. That is why every count-based check read
healthy while the chips took no input, and it is why the chips now carry `islandTargetId` /
`islandRevealed` tags: the trap needs the island's INTENT for each target, which no count can supply.
This is the third time in this bug that the detector was watching the wrong column (see the lesson
below, and the STALE check that missed #422). Off by default, no cost when off
(the trace call is guarded, not just the body). **Proven to fire** by disabling the `onDone` re-stamp
for one run; a silent trap nobody has seen trip proves nothing. Arm it with
`systemctl --user set-environment NIDARA_ISLAND_REGION_TRACE=1 && systemctl --user restart nidara.service`.

🔑 **The lesson from how it paid off: it was aimed at the wrong column.** The STALE check compares
`hitTargets()` counts, and on #422 that number was 6 on both sides — the trap never fired. What
caught the bug was the raw `rects=` it happened to log next to it. A detector narrowed to the
mechanism you suspect will miss the one you don't; log the neighbouring quantity too.

⚠️ **And the mirror lesson, from MOVED's first evening: 17 alarms, 17 of them false.** Its first
version compared the whole trace STRING across 600 ms. Opening a mode fades `indicatorRow` to nothing
and `hitTargets()` then correctly returns the capsule ALONE — so the strings differ for a reason that
is not a stale region at all. It now compares each target against ITSELF by id (`byId`), over the
targets present in both samples: **a target that left the set is not a target that moved.** A trap
that cries wolf is worse than no trap, because the real line arrives in a column of noise nobody
reads any more.

⚠️ **Reading the HELD/FORCE volume in this log correctly.** 661 `HELD` lines look alarming and are
not organic: they are all inside 10:07–10:16 on 2026-08-13, the window where a throwaway `FORCE`
harness (since removed — do not look for it in the source) deliberately held the island unmeasurable
for 120 s / 180 s to prove the #136 guard fires. Sessions since: **0**. Check the timestamps before
treating a count in this log as a rate.

⛔ **Do not "fix" the chip-level half on the strength of the reasoning above.** The next step is a log
line, not a patch: the mechanism explains the symptom but so did the `syncIslandGrab` CRITICAL, which
turned out to be a false alarm (#67).

### Toolkit phase-0 flat-review text geometry (2026-10-16)
The real Orca walk (#835/#841) exposed missing AT-SPI `GetRangeExtents`: flat
review finds the Unicode line but truncates its spoken presentation. This is
outside the gate's keyboard/form walk; Claude will take it separately. #839
fixed active-window/keyboard-monitor/candidate placement, and #842 fixed combo
Selection and its event. Hangul Escape commits by engine policy, explicitly
accepted in the contract; it is not toolkit debt. Current gate evidence and
controls live in `toolkit/phase0/EVIDENCE-832-835.md`.

**Resolution (#846, 2026-10-17):** `GetRangeExtents` and `GetCharacterExtents`
consume window-logical shaped-cluster geometry supplied from the same retained Parley
layout that is painted, with field padding applied. `nk-a11y` remains independent of
shaping and Wayland, converts scalar offsets at its edge, rounds integer extents outward,
and never substitutes a field box for missing text geometry. Password filtering removes
geometry with all other text data. Uncommitted IME replacement geometry is not attached
to a different committed buffer.

The real Orca driver now requires KP_Up to speak the complete `日本🙂 word` in a fresh
speech slice. Its test-window `text-extents` fault publishes wrong rectangles and logs
application after provider update; Orca's own returned-rectangle diagnostic must confirm
consumption, and the same full-line assertion must fail. The existing 25 form assertions
and 23 controls remain required; the complete matrix is now 26 assertions / 24 controls.
See `toolkit/phase0/EVIDENCE-846.md`; draft/CI status is recorded on #846's PR.

### 2. Resets still dense in two files — and since 2026-09-23 they fight the BASE LAYER, not Adwaita

**Moot since 2026-12-24:** the GTK desktop, its kit and its installer are gone from the tree (#1204).

`_control-center.scss` (~33 reset rules) and `_settings.scss` (~24). They were written against
Adwaita; with no theme loaded (#107) most of them now strip the base layer's paint (a `button`'s
`--nidara-surface` fill), which is live work, not dead weight — so they are NOT step-6 deletions.
What they still signal is widgets built bare and then undressed. **Don't add more resets** —
use `@mixin nidara-reset` or a kit component (`ui/lib/nidara-kit/`) that is born dressed.

### 5. Legacy TS i18n has no hot-reload

**Moot since 2026-12-24:** the GTK desktop, its kit and its installer are gone from the tree (#1204).

The legacy TS shell still detects its language at startup. The native Rust shell
uses the settings-data catalogue and observes the system language from locale1,
which Settings changes through localectl. See the native shell entry in
`architecture.md`.

### 13. Lockscreen GTK4 segfault when a wl_output vanishes — upstream, mitigated by watchdog

**Moot since 2026-12-24:** the GTK desktop, its kit and its installer are gone from the tree (#1204).

On wake-from-suspend the DP link re-trains and the wl_output disappears for ~1 s; GTK
destroys the session-lock window bound to that output and segfaults inside
`gtk_window_destroy` (stack is pure libgtk-4/libwayland — our JS is not in it; coredump
2026-06-10 11:53). With the lock client dead, Hyprland showed its red "lock app crashed"
screen. Mitigation shipped: `bin/nidara-lock` relaunches the bundle on abnormal exit
(≤5 attempts) and `misc.allow_session_lock_restore = true` lets the new instance take the
lock over. Real fix is upstream (GTK4 / gtk4-layer-shell `Gtk4SessionLock`); if a clean
reproducer emerges, file it there. Don't try to "handle" output removal in lockscreen JS —
the crash happens below us, during Wayland event dispatch.

### 34. Gtk-CRITICAL `gtk_widget_is_ancestor` on dock context-menu open — GTK bug, don't chase it (2026-07-16)

**Moot since 2026-12-24:** the GTK desktop, its kit and its installer are gone from the tree (#1204).

Every dock context-menu open logs `Gtk-CRITICAL … gtk_widget_is_ancestor: assertion
'GTK_IS_WIDGET (widget)' failed`. Diagnosed with a live gdb backtrace: it's a missing NULL
check inside GTK (`gtk_popover_focus`, gtkpopover.c:1126, still unfixed in GTK main as of
2026-07-16). When an `autohide` popover is shown, GTK tries to move keyboard focus into it;
if the popover has **no focusable children** AND **nothing in the root window holds keyboard
focus**, `gtk_root_get_focus` returns NULL and GTK passes it unchecked to
`gtk_widget_is_ancestor`. The dock menu always meets both conditions (custom non-focusable
glass rows + a layer-shell window that never holds keyboard focus) → exactly one CRITICAL
per open. 100% harmless: the assertion aborts that check and the menu works normally. The
same applies to any other autohide glass menu on a layer surface (tray, app-grid) if its
window has no focused widget. **Do NOT "fix" it in shell code** — making menu rows focusable
would change real focus behavior just to silence someone else's warning. The right fix is a
one-liner upstream (`if (!p || …)` at that line); reporting to GNOME/gtk is pending (no
GitLab account yet).

### 59. NTK — the kit's stylesheet is out of the shell; the other bundles do not import it YET (2026-08-10)

**Moot since 2026-12-24:** the GTK desktop, its kit and its installer are gone from the tree (#1204).

`ui/lib/nidara-kit/` has been importable from any bundle for a long time; its LOOK was not.
Every rule for it lived in `ui/shell/styles/_components.scss`, which only the shell compiles —
`.nidara-btn` appeared **16 times in the shell's compiled sheet and 0 times in the greeter's**,
so a greeter that imported `NidaraButton` would have rendered it as raw GTK. The code was
shared and the appearance was not.

**Done:** the kit's half is now `ui/lib/nidara-kit/styles/_components.scss`, with the mixins it needs in
`ui/lib/nidara-kit/styles/_mixins.scss` and the relative `$fse-*` ramp in `_tokens.scss`. `_base.scss`
`@forward`s both, so `@use 'base' as *` is unchanged. The split rule and the bundle-import
caveat are in `design-system.md` ("The kit's stylesheet").

🔑 **The verification could NOT be "byte identical", and pretending otherwise would have hidden
the risk.** Splitting one file in two necessarily reorders the output — 572 lines moved. What
was proved instead is stronger for this shape of change, in two steps: (1) the compiled sheet
holds **exactly the same 534 selector→body pairs**, none lost, none added; (2) of the 1892
pairs whose relative order flipped, **zero** could apply to the same element at equal
specificity with a shared property — so no cascade outcome can have changed. Keep that script
shape for any future extraction; a rule-set diff alone would have missed a real reorder bug.

⚠️ **2026-09-20 — the verification above checked the wrong DIRECTION, and it cost six weeks.**
"Same 534 selector→body pairs, none lost, none added" proves the SHELL did not change. It cannot
prove that everything a kit component needs ARRIVED in the kit's half, and one thing did not: every
rule that gives a `switch` a track and a thumb stayed in `ui/shell/styles/_components.scss`, while
`NidaraToggleRow` sits in the kit. Nobody noticed because no other bundle used a toggle row until
the installer's LUKS option became one.

⚠️ **What it actually cost — and this entry has now got it wrong TWICE, in opposite directions.**

The first version said the installer's NVIDIA toggle had been invisible. That was "corrected" the
same day to: the blank theme is the GREETER's, a real session seeds `Adwaita` and `ThemeManager`
unsets `GTK_THEME`, so the toggle wore ADWAITA's switch rather than nothing. **The correction is
the false one.** `ui/installer/app.ts` has selected a themeless GTK since #268 created the bundle —
one `GLib.setenv` at the top of the file, never read by the person writing the correction. The
original reading was right: with the switch's rules in the shell's sheet, the installer's toggle
drew nothing.

What was true in the correction, and is why the rule matters, is the SHELL: it alone wears the
user's gsettings theme, so a kit component missing its rules there wears somebody else's clothes
instead of disappearing. Both failures are the same one — generalising from conditions nobody
checked — and the second is worse for arriving dressed as a measurement. Moved to the kit's sheet
on 2026-09-20 (PR #608) either way, with `--nidara-thumb` following it into the token engine: a kit
component must not depend on the user's GTK theme to be drawn.
✅ **The check exists now: `scripts/ci/style-ownership-check.mjs`** (2026-09-20, in the `styles` job with
two controls). Every class the kit adds and every widget node it builds must be drawn by the kit's
own sheet or be listed there with a reason. It immediately found `.nidara-menu` and
`.nidara-menu-popover` in the same state as the switch — both moved, verified by the 584-pair
comparison and by each moved selector appearing exactly once in the compiled sheet. ⚠️ An earlier
draft of this entry also named `nidara-tooltip`; that was **wrong**, the kit's sheet has had
`.nidara-tooltip` all along. The check is what established which was which.

⚠️ **Three bugs in that check before it was trustworthy, all found by running it rather than
reading it, and the shape is worth remembering.** (1) It demanded a class be preceded by a space or
a comma and reported THIRTEEN false failures — every element- or class-qualified selector we write
(`window.nidara-alert-dialog`). (2) Its class scanner anchored straight to `[`, so
`css_classes: opts.cssClasses ?? ["nidara-menu-popover"]` walked past it, hiding one half of the
very component it had just caught. (3) It only failed when the SHELL styled the class, which leaves
a rule that has already moved into the kit unprotected: rename it there and the class becomes
"styled nowhere", which that draft accepted — the control caught a check written to protect
`.nidara-menu` passing with `.nidara-menu` deleted. The default is now "must be styled by the kit",
with an exception list where a human writes down which classes carry no paint on purpose (a name
for `queryUI` perception, a variant hook).

🔑 **AND THE BIGGER FRAME, owner, 2026-09-20 — this keeps resurfacing because the goal is wrong.**
"The kit is shared by our three bundles" is not what he wants it to be: he wants **something like
Adwaita** — a toolkit that serves the shell, Nidara's own applications, *and* anybody outside who
wants to build an application or a widget with it. Under that goal every item above is a symptom
rather than a task: a library whose look lives in one consumer's stylesheet is not a toolkit, it is
a shell-internal module with exports. ⚠️ The HOW is explicitly undecided — he said so — so do not
turn this paragraph into a plan or start migrating things toward it. What it settles is the
DIRECTION, so that the next person who finds a fourth instance files it here instead of
re-discovering the pattern. Prior art to read before proposing anything: libadwaita ships its own
compiled stylesheet with the library, exposes its tokens as named colours with a documented
contract, and versions its public API separately from any application. See also
`project_ntk_toolkit` / `project_own_toolkit_vs_gtk` in the maintainer's memory.

**Left open, in the order the NTK plan wants them:**
1. **The greeter's three raw `Gtk.DropDown` → `NidaraDropDown`.** This is what earns the kit
   import, and it must bring the TOKEN CONTRACT with it (17 of the 23 `--nidara-*` properties
   the kit reads are undefined there). ⚠️ Two of the three known selector collisions ARE the
   dropdown, so this migration removes them rather than fighting them. ⚠️ greeter/lock have no
   dev mode — fixed path to `/usr/share`, silent failure — so this one needs a VM pass.
2. **Deduplicate greeter↔lock** (`Clock.ts`, `PowerBar.ts`, the card) — see §57.4 above.
3. ✅ **DONE — `common/Slider.ts` → `nidara-kit/slider.ts` (2026-08-15).** 419 Cairo lines, and
   the first kit component that needed something only the BUNDLE knows. Three dependencies had
   to be resolved rather than carried: `safeDisconnect` and `hexToFloatRgb` were pure and simply
   moved down to `ui/lib/` (both re-exported from their old shell paths, so 46 import sites did
   not churn) — but `ThemeManager` could not move and could not be imported, which is what
   produced the **appearance seam** (`nidara-kit/appearance.ts`, see architecture.md). CSS: the
   mechanical test moved exactly ONE rule, `.slider-fill-value`, because `makeVerticalFillTile`
   builds that label; `.slider-text-endpoint` stayed in the shell's sheet because Settings'
   Accessibility page builds those. (`.slider-value-label` stayed too — until step 4 moved the
   slider ROW a day later and took it along.) No new token entered the kit's contract.
4. ✅ **DONE — the composed rows (2026-08-16).** `toggleRow` / `dropdownRow` / `sliderRow` are
   now `NidaraToggleRow` / `NidaraDropDownRow` / `NidaraSliderRow` in `nidara-kit/rows.ts`.
   (The counts written here — 29/20/32/91 — had drifted; measured on the day, they were
   21/17/14/81. Re-measure before quoting a number from this file.)

   🔑 **The blocker was real but smaller than it read.** `createRow` did not build anything —
   `NidaraRow` has been in the kit for a long time. What `createRow` added was three lines:
   pushing the row's label into Settings' **search index**, via an ambient page context that
   `Settings.tsx` opens and closes around each page's (synchronous, eager) construction. Every
   composed row ended there, so all of them were welded to a side effect only Settings wants.

   🔑 **The split is a PARAMETER, not another seam: `mkRow`.** A composed row now builds its
   control and hands it to whatever row builder it was given (default `plainRow`). Settings
   passes its own `createRow`, which registers then delegates — so all ~130 call sites are
   untouched and the search index behaves exactly as before (verified in the live session: a
   `toggleRow` label typed into Settings' search still resolves to its page).

   ⚠️ **Why a parameter and not a module-level seam like `appearance.ts`.** Appearance is
   per-BUNDLE — one accent per process. Registration is per-CALLER: the same shell has Settings
   rows that must be indexed and `widgets/screenrecord.ts` rows that must not. A global would
   have to be pushed and popped around every build, which is the ambient context being escaped.

   `bindWhileRealized` went to `nidara-kit/lifetime.ts` with them (the rows re-arm their
   external sync through it); `SettingsHelpers` re-exports it. What stayed in Settings:
   `createRow`/`createStackedRow` (they ARE the registration), `listGroup`, `pageBox`,
   `presetRow` (one consumer, and its `settings-*` classes are Settings') and `imagePickerRow`.

   🔑 **The proof that the move was real: `widgets/screenrecord.ts` stopped importing from
   `surfaces/settings/`.** A Control Center widget had been reaching into another surface for
   `pageBox`/`listGroup`/`createRow`/`toggleRow`/`dropdownRow`; it now calls the kit. Its
   `pageBox` was decoration in the CC anyway — `.settings-page` is scoped inside
   `window.nidara-settings-window`, so the class it added styled nothing there.

   CSS: `.slider-value-label` followed to the kit's sheet — `NidaraSliderRow` builds one, so a
   non-shell window would otherwise get an unstyled readout. It is now worn on BOTH sides, and
   that is fine: the shell compiles both sheets, a lone bundle does not. And
   `.nidara-atomic-scale-native` was DELETED rather than promoted: it suppressed the background
   of "the native Gtk.Scale trough", and there has been no `Gtk.Scale` since `d9dca37f` — the
   class rode along in `cssClasses` and spent months being applied to a `Gtk.DrawingArea`.
5. **`_alert.scss` stayed in the shell** even though `alert-dialog.ts` is in `ui/lib/` — the
   reasoning was that it is a window-SCOPED block (`window.nidara-alert-dialog`), a different
   animal from the kit's global layer, and that no other bundle showed a dialog yet.
   ✅ **Resolved 2026-09-05 (#440), and the second half of that sentence had already stopped being
   true when it was written**: the installer's quit dialog (#405) is a second consumer, and #436
   made it a third. Both rendered as raw GTK — the two response buttons plain text, 19px, side by
   side, with nothing telling the destructive one from the safe one. 🔑 The window-scoped/global
   distinction was never the deciding question: the file's own mechanical test is *does `ui/lib/`
   build the widget*, and a scoped selector inside the shared sheet is still one copy reaching
   every bundle. ⚠️ `token-contract-check` went 22 → 23 and passed everywhere; the greeter had
   already re-declared `--nidara-danger` for this exact component.

🔑 **The rule that governs all five: a component enters the kit when its SECOND real consumer
appears, and it enters migrating in the SAME change.** Never declared ahead. The proof is
inside one commit, `69cce101`: the half that promoted `createRow`/`listGroup` and migrated
every call site at once has 23 consumers today; the half that declared `.nidara-tile` and
deferred the migration to "increments 2-3" was never applied and was deleted in #111.

**Amended 2026-08-15 — a second, equally valid trigger, stated out loud rather than smuggled
in as an exception.** The slider had ten import sites and **all ten were inside `ui/shell/`**;
greeter and lockscreen had none, so by the letter of the rule it could not move, and it moved
anyway. The reason it is not a violation: what the rule protects against is designing an API
for consumers you are IMAGINING — and an API that ten real call sites have been exercising for
months is the opposite of imagined. So the trigger is either of:

- a **second consumer in another bundle**, migrated in the same change (the dropdown, the card);
  or
- **many real consumers in one bundle plus an API nothing is asking to change** — proven, not
  predicted.

What does NOT count, under either reading, is "we will need this later". `.crystal-tile` is
still the counter-example, and the ⚠️ that came with this amendment is that the second trigger
gives no free evidence about OTHER bundles: nothing in the ten shell call sites would have
revealed that the greeter cannot supply an accent. The seam exists because the move was done,
not because the consumers predicted it.

### 60. Greeter ↔ lockscreen: the widgets are one copy now, and injection is the shape (2026-08-10)

**Moot since 2026-12-24:** the GTK desktop, its kit and its installer are gone from the tree (#1204).

Step 2 of the NTK plan. `Clock.ts` and `PowerBar.ts` existed twice, and `dateNames.ts` **three
times** — the shell's copy carried a header naming the other two. Now: `ui/lib/clock.ts`,
`ui/lib/power-bar.ts`, `ui/lib/date-names.ts`. Net −71 lines, and three consumers for the date
formatter.

🔑 **THE DUPLICATION HAD ALREADY DRIFTED, which is the argument for doing the rest.** The
lockscreen's `PowerBar` still carried a comment describing the buttons as "accent and opaque" —
a design deleted in #99/#100 the day before, when accent went back to meaning state only. The
CODE was fixed in both copies and the EXPLANATION in one. That is the cheap version of the
failure; the expensive version is [the dropdown](design-system.md) — same disease, one
generation of unfixed bugs deep.

**The shape for anything promoted to `ui/lib/` that needs to speak: INJECT the bundle's i18n,
never reach for it.** `t()` lives in each bundle's `lib/i18n.ts` and stays there — the catalogs
are deliberately different sizes (greeter 12 keys, lockscreen 7) and read different config
paths — so `NidaraPowerBar({ t, onLocaleChange? })` takes them as parameters. Two details worth
copying:

- **`onLocaleChange` is optional, and that optionality IS the whole divergence.** Every
  difference between the two old copies came from one fact: the greeter can change language
  while it is on screen (a dropdown calling `setlocale()` live) and the lockscreen cannot. Pass
  the hook where it exists; omit it and the labels are simply built once.
- **Name the keys, do not take `any`.** `PowerBarKey = "suspend" | "restart" | "shutdown"` is
  what makes a future catalog missing one a break at the call site instead of three buttons
  quietly labelled with their own key.
- **`readRegion` is injected for a PRIVILEGE reason, not a preference.** The lockscreen runs as
  the user and reads its own config dir; the greeter is a system user that owns no such file, so
  it tries the last user's home and then the world-readable `/var/tmp/nidara` mirror.

🔑 **How it was verified, because none of these surfaces has a dev loop.** Three separate
answers for three shapes of risk, and the middle one is the reusable trick:

1. `formatDatePart` is PURE → old and new bundled side by side and run over 5 dates × 7 formats
   × **10 locales** (including the year-first CJK path and day-first vs month-first): **350/350
   identical strings**.
2. The widgets → built from the OLD bundle and the NEW one and their **CSS node trees dumped and
   diffed** (`scripts/dev/` harness, kept out of the repo): identical, 3/3 nodes for the clock
   and 14/14 for the power bar, same geometry, classes and strings. ⚠️ **Run the two sides in
   SEPARATE PROCESSES**: each esbuild bundle embeds its own `glass-capsule.ts`, and GObject
   refuses to register the type name `NidaraGlassCapsule` twice.
3. The greeter's live re-string → `setLocale()` on the built widget, asserting all three labels
   change. ⚠️ **The first two attempts at this test measured NOTHING** and both looked like a
   pass/fail about the code: once because the process locale was already the target language, and
   once because the widget bundle and the i18n bundle were two module instances, so `setLocale`
   ran against a different copy of the state. **A shared-module test has to be ONE module
   graph** — one esbuild entry re-exporting both.

**The CARD followed immediately** (`ui/lib/auth-card.ts`) — see §61, which also fixes the
backlog defect that lived in both copies.

### 95. The installer bundle ships two known gaps on purpose (2026-08-25)

**Moot since 2026-12-24:** the GTK desktop, its kit and its installer are gone from the tree (#1204).

`ui/installer/` landed as a skeleton — the frame, the step flow, the base-config seam and one
placeholder step — and it carries two things that must not be mistaken for oversights:

**(a) ~~Its strings are English literals, not `t()` keys.~~ CLOSED 2026-08-25 (#271):
`ui/installer/lib/i18n.ts` is a 42-key × 12-locale catalog, and it landed with the first real
screen, which is the rule this item was written to enforce.** The rule stands for the next
screen: a key that a step needs enters all twelve locales in the same PR. An installer that
only speaks English is the worst possible surface to leave untranslated — it is the first thing
a user meets, before they have any way to change the language.

**(b) It defines the `--nidara-*` custom properties a THIRD time.** The shell has them in
`styles/_base.scss`, the greeter/lock sheet re-declares them scoped to its own windows, and now
`ui/installer/style.scss` declares the subset it uses. This is the same duplication as #60 (the
greeter/lock split), one bundle wider: the ramp is not importable because each copy is scoped to
its own window selectors and GTK4 has no `:root`. If a token's VALUE moves, three files move.

⚠️ **The fix first written here — "a shared SCSS partial that emits the ramp for a
caller-supplied selector" — is the WRONG one, and 2026-08-26 is when that became clear.** A
static partial can carry the ink and the radii. It cannot carry the two values that actually
matter, because they are the USER's: the accent and the window opacity. So a bundle taking the
partial would still hand-roll the live half — which is precisely what `ui/installer/app.ts`
does today, in a `dynamicAppearanceCss()` that emits ~12 of the ~60 tokens, and got two of them
wrong on the way (a hover token it never defined, a `DANGER_HEX` retyped as a literal).

✅ **DONE for the installer, 2026-08-26 — and this is now a two-bundle item, not a three.**
The engine moved to `ui/lib/nidara-kit/platform/theme-tokens.ts` (`ui/shell/core/NidaraTheme.ts` re-exports it and
keeps only `CHROME_SCOPE_WINDOWS`, which is genuinely shell knowledge), `ui/lib/nidara-kit/platform/appearance.ts`
is the one reader, and `installAppearance()` wires a bundle up in one call. The installer's
`app.ts` went from 190 lines to 60 and its stylesheet lost both hand-typed ramps.

▶️ **STILL OWED: the greeter and the lockscreen.** They keep `accentCssFor()` (six tokens) and
their own two-mode ramp in `ui/greeter/style.scss`. The migration is the same three lines the
installer took, but the risk is not the same: those two surfaces have no dev mode, an installed
`style.css` outranks a source one, and getting it wrong locks somebody out of their desktop. Do
it against `scripts/dev/lock-probe.js` or a VM, seeing each screen, not by reasoning about the
diff — and note the greeter must pass `{ channel: "mirror" }` (it runs as another user, outside
any session; see architecture.md, "The appearance contract").

**The reasoning, kept because it is why the FIRST proposed fix was wrong:**
`ui/shell/core/NidaraTheme.ts` — `nidaraVars()`, mode-aware, opacity-aware, the full ramp —
imports `ui/lib/{file,accent,status-colors,tokens}` and NOTHING from the shell. It is shell-local
by history, not by coupling. Moving it to `ui/lib/` plus one shared reader for `appearance.json`
(three bundles have their own copy of `readAppearance()`) deletes `dynamicAppearanceCss()` AND
both hand-written ramps in `style.scss` AND `accentCssFor()`'s six-token subset in
`ui/lib/nidara-kit/platform/accent.ts`, and gives the greeter, the lock screen and the installer the user's live
accent and opacity for free — which is the actual complaint behind this item, not the
duplication itself. The kit's appearance seam (`nidara-kit/appearance.ts`) grows the opacity at
the same time, since Cairo widgets need it as a number and today it only carries the accent and
the mode.

**(c) Its exit is refused, not confirmed, while `archinstall` runs.** `Step.busy()` (2026-08-26)
is what the frame asks before the close button or Escape may quit: on the last step, from the
moment the plan is handed to a root process until it exits, the answer is no. Quitting there
would leave `archinstall` repartitioning with nobody watching, the plaintext credentials file
still in `/tmp`, and no window to say so. A confirmation dialog would be better than a greyed
button — it could offer "abandon anyway" for a hung install — and it needs strings, so it needs
twelve locales; that is why it is not there yet.

### 96. Window chrome: three of five windows are on the kit's base (2026-08-26)

**Moot since 2026-12-24:** the GTK desktop, its kit and its installer are gone from the tree (#1204).

`NidaraWindow` (architecture.md) is the one window now — sidebar optional — and **Settings, About
and the installer are on it**. Two are not, and the reason is the same one that keeps them out of every other migration:
**the greeter and the lockscreen have no dev mode**, their installed `style.css` outranks a
source one, and a mistake there locks somebody out of their own machine. They also want less of
the base than the others do — no header, no close button, no Escape — so the honest question is
whether they should wear it at all, not just when.

What is worth doing FIRST is smaller and testable: they are the last two places building an
undecorated toplevel by hand, so at minimum they should take the base's window construction (the
app-id, the size floor, the glass card) even if they pass no header. Do it against
`scripts/dev/lock-probe.js` or a VM, watching each screen.

⚠️ And a fact that cost an hour on 2026-08-26, recorded so nobody re-derives it: **`default_width`
is a request, and on Wayland the compositor answers it.** `win.get_width()` afterwards is the
allocation the compositor handed back, NOT what GTK asked for — so a window coming up at its
natural size is not evidence that GTK ignored anything. The installer floats and Hyprland gives it
its natural width; the Settings window was measured "too narrow" the same afternoon for the plain
reason that it was TILED. What survives a compositor is the MINIMUM (`set_size_request` →
`xdg_toplevel.set_min_size`), which is why both windows carry a size floor and neither relies on
its default.

### 108. the kit is a package now; only the installer still carries its own copy (2026-09-20, phases 1-4 done 2026-09-23)

**Moot since 2026-12-24:** the GTK desktop, its kit and its installer are gone from the tree (#1204).

Raised by the owner while deciding the theming question above: *"si nuestras apps siempre van a tener
nuestros estilos, tendríamos que tener esa hoja como dependencia de la app, cuando publiquemos apps
fuera del repo del shell"*. Right — and today it is worse than a dependency.

**Measured 2026-09-20.** `ui/shell/style.scss`, `ui/greeter/style.scss` and `ui/installer/style.scss`
each `@use '../lib/styles/components'` and compile it **into their own CSS**: three copies of the
same tissue, kept in step only because they share a working tree. And `ui/lib/nidara-kit/` has **no
`package.json` at all** — nothing outside this checkout can depend on it. A calculator published as
its own project could not import the kit; it would have to copy it, and that copy is the fourth one,
the one that drifts where nobody is looking.

So the decision that our apps carry their look as a dependency (see #107) has a precondition nobody
has built: **the kit has to BE a dependency** — the widgets, its sheet (`ui/lib/nidara-kit/styles/`), the
appearance seam (`nidara-kit/appearance.ts`) and the token engine, versioned and installed, with the
four in-repo bundles consuming the same artefact as an external app would. That is also the only
honest test that the seam works: a bundle in this tree can accidentally reach into `ui/shell/`, and an
external app cannot.

⚠️ Do NOT treat this as packaging polish. It is what makes #59's failure mode structural rather than
lucky: a kit component whose rules stayed behind renders bare in whoever imported it, and
`style-ownership-check` can only see the copies that live in this repo.

**Decided 2026-09-23 — option B, by phases.** The kit is a PLATFORM library installed once and
loaded by every app at start (like libadwaita), not a build-time dependency each app freezes a copy
of: one update reaches every app. The cost accepted with it: the kit becomes a public API (versioned,
never breaking a consumer silently), and GJS has to load it at runtime. Separate REPO: not yet — a
package can ship from this repo; it moves out once its API stops moving, or when outside authors
need their own release cadence.

1. ✅ **The package is delimited (2026-09-23).** `ui/lib/nidara-kit/` holds the widgets, `platform/`
   (host, gtk-theme, the appearance engine, icons, the token and drawing helpers) and `styles/`, with
   its own `package.json` version; `kit-boundary-check.mjs` fails if it imports anything outside
   itself. Layout and rule: `architecture.md` → "The kit is a package". Measured: the three sheets
   compile byte-identical apart from comments, all four bundles typecheck and bundle.
2. ✅ **One kit sheet, loaded at runtime (2026-09-23).** `kit.css`, compiled once, loaded by the
   shell, greeter and lock ahead of their own sheet IN THE SAME PROVIDER (`withKitSheet`; GTK does
   not compare specificity across providers — measured). Off-screen A/B: 0 changed pixels on every
   `shell-gallery-probe` scope, control 27 k–192 k; greeter rules identical in order. Mechanism:
   `architecture.md` → "The kit's sheet is loaded, not compiled in". The installer keeps its copy.
3. ✅ **The kit's code is loaded at runtime (2026-09-23).** Compiled as ES modules
   (`bundle.mjs kit`), installed at `/usr/share/nidara-kit/js`; the shell, greeter and lock import it
   by absolute `file://` URI (`--kit-external`), dev from the checkout's `build/js`. Start-up cost:
   none measurable (~210 ms both ways); pixels identical. Mechanism: `architecture.md` → "The kit's
   CODE is loaded, not bundled".
4. ✅ **The kit is its own package (2026-09-23).** `nidara-kit` (split package; the desktop
   depends on it) ships the modules, the sheet, its sources as its types and the API version,
   provided as `nidara-kit-api`. An app outside the repo imports it by
   `file:///usr/share/nidara-kit/js/<module>.js`; the guide is `ui/lib/nidara-kit/README.md`.
   Proved with an app built outside the tree against a scratch install. Mechanism:
   `architecture.md` → "The kit's own package".

What is left of #108 is the installer, below — which is why this item stays open.

⚠️ The INSTALLER keeps bundling its own copy until the ISO is published (it is the one program that
cannot be fixed by an update); it moves to B after.
✅ **Licence decided 2026-09-23 (owner):** the kit is LGPL-3.0-or-later, the rest of the repo
GPL-3.0-or-later (the PKGBUILD said `-only` while NOTICE said "or later"; now both say the latter).

Related: #59 (the kit's stylesheet split, and the direction its verification did not check), #107
(the theming decision this serves), #571 (Settings becoming its own process — the first consumer).

### 110. the shell's typecheck cannot see GLib, Gio or GObject (2026-09-22)

**Moot since 2026-12-24:** the GTK desktop, its kit and its installer are gone from the tree (#1204).

`ui/shell/gi.d.ts` declares `gi://GLib`, `gi://GObject`, `gi://Gio` and `gi://GdkPixbuf` as
`any`, on top of the real `@girs/` typings — and a module declared `any` is a module `tsc` stops
reading. That is how the installer shipped `GLib.strdup_printf` (varargs, so absent from the GIR
and `undefined` in GJS): it threw on the System and Summary pages of every machine with a
Turing-or-newer NVIDIA GPU. The installer lost those shims the same day and is now typechecked in
full, and so are the greeter and the lock screen (their one shim, `ui/lib/nidara-kit/gi-cairo.d.ts`, covers
`gi://cairo`, which ts-for-gir types from the cairo GIR instead of GJS's own cairo module). The
shell has not.

⚠️ A trap for whoever does this: when a shim and @girs both declare a module, the declaration tsc
reads FIRST decides the default export — the other is silently dropped. The shell's shims work only
because `**/*.ts` happens to precede `@girs/**/*` in its `include`. Measured with the cairo shim:
listed after @girs it did nothing (4 errors); listed first, 0.

A cheaper net meanwhile, run 2026-09-22: every `GLib.x` / `Gio.x` / `GObject.x` / `GdkPixbuf.x`
the source names (132) was asked of GJS itself (`typeof … === "undefined"`), and all exist — the two
hits were in comments. It sees top-level members only, not methods on instances.

Measured, deleting the four shims from the shell: **108 errors, all one shape** — TS2345,
`Argument of type '"…"' is not assignable to parameter of type 'keyof SignalSignatures'`. That is a
`connect()` on a signal the typings do not declare (our own subclasses' signals, and a few real
ones the snapshot lacks); none of the 108 is a call to something that does not exist. So the work
is typing our signals (or a narrow cast at those call sites), then dropping the shims — mechanical,
but 108 sites, and the payoff is the class of bug above.
