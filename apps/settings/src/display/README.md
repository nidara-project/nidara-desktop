<!-- SPDX-License-Identifier: GPL-3.0-or-later -->
# Native displays and projection selector

The native Settings sidebar draws `display` directly from Display1 and
DisplayBrightness1. These are hardware services, not Config1 keys. Appearance
still comes only from the Settings portal and the existing complete exports.
There is no TS bridge or takeover of the legacy Settings entry point.

In `nidara-settings-view`, `view::Display` builds the page from kit
components. The arrangement uses `nk::Arrangement`, with the same logical
output coordinates used by the coordinate fields and before/after buttons.
X and Y accept signed integers. Scale lists quarter-step values and keeps the
current scale if it falls between steps. The page holds a dedicated Display1
connection while selected. The shell presents the active preview as a system alert.

Its output list publishes selection and the compositor's snapshot numbers/names;
the diagram uses the same logical coordinates. Select an output, drag it beside
another, or use the X/Y fields and before/after controls with keyboard or AT-SPI.
A change is applied as it is made, as the TS Settings did (owner, 2026-12-13; there
is no Apply button): a mode, scale, transform, VRR, enablement, primary, preset or
before/after chosen, an output dropped in the arrangement, or Enter in X or Y. Typing in
X or Y and a drag that has not been dropped only change the page's draft. Unsupported
presets are disabled. No preview is made on discovery, selection or styling. A change
refused shows the outputs as they are again (`poll` replaces the draft), since no draft
waits to be applied. Each change asks for its own alert; while one is up the page takes
no other change. `Display::previews` names the actions that apply, and the window asks
an activation token for each of them first, so the alert takes the focus.

A change sends Validate and then Preview using the captured unique owner, epoch and
revision. Geometry/resource validation and durable profiles remain Hyalo's job.
Observed layout changes replace stale drafts. The native Settings page asks Shell1
to present a system alert and returns Revert or Keep to the connection that owns
the preview. Its accessible countdown reads the compositor's CLOCK_MONOTONIC
deadline. The selector's preview is confirmed in the same alert. A
foreign preview can be observed but not adopted. Closing, unmounting, navigation away or an
uncertain Preview closes the dedicated lease connection, including replies that
arrive late. A definite remote MethodError leaves the connection usable for a
corrected draft; NoReply/Timeout and transport/decoding errors remain uncertain.
Hyalo owns rollback and the timeout, not a UI timer.

`client::Client` subscribes to changes/owner changes before GetState and runs
bounded calls on one worker. Its connection is separate from Config1/SettingsNative;
Drop closes it immediately, ending subscription iterators as well as the lease.
Brightness uses observed raw ranges and only renders a slider for an available,
writable channel. Pending slider values coalesce per device/generation, retaining
the final value. The worker rechecks generation/device/epoch/availability before
SetBrightness; sessiond still owns the rate gate, policy and hardware readback.
Each observation carries the number of completed UI commands. An older Changed
observation cannot release the busy state of a later queued action. No UI error or
timeout retries a mutation. There is no OSD or software brightness.

`nidara-display-selector` is a separate toplevel with app-id
`nidara-display-selector`: a window of the kit's without a
sidebar (`nk::Window`, #1103 8z step d), drawn by `view::Display::selector_rows`
from the same model as the page. It lists the monitors and the projections; the
keyboard starts on the projection in use, Up and Down skip one the outputs cannot
take, and Enter or a click previews the one chosen with the same system alert as a
change on the page (an activation token is asked for the alert only). Escape closes the window
and its Display1 connection, which ends a preview still waiting. Hyalo's
`display-selector` action refuses while locked and focuses an existing mapped
instance, otherwise starting the selector; a second start finds
`org.nidara.DisplaySelector` taken and leaves.
The selector uses fallback labels for its controls and statuses if a catalogue
entry is missing. This keeps Refresh available after a service read failure and
lets the selector show the error of a refused preview and the state of a live
lease. The Displays page shares the two status labels.

The page runs in the separate Rust session. Build `nidara-settings-view` and
`nidara-display-selector` and run `scripts/dev/rust-session.sh`, optionally with
`HYALO_BIN`, `SESSIOND_BIN`, `NK_SETTINGS_BIN`, `DISPLAY_SELECTOR_BIN` and
`NK_SETTINGS_DATA` selecting exact development binaries/exports. Its wrapper records
shortcut-launched selector PIDs in the session's existing child cleanup list.
The script loads the factory configuration without modifying its bindings.
Factory Hyalo binds Super+P to the selector and Super+Shift+P to pseudo. Its
app-id rule makes the selector floating and centered even in a tiling workspace.
PKGBUILD and install.sh build and install the selector beside native Settings,
with the complete data export and required fonts/libraries.

Verification uses pure preset/geometry/deadline tests, private Display1/brightness
services, and the page's and the selector's activations with real exports. The manual
`scripts/dev/check-display-settings-headless.sh` runs the actual clients inside
rust-session.sh, headless Cage, a private PID namespace, bus, runtime, configuration
and portal fixture. It requires a final success marker, has a bounded lifetime and
tears down all children; a timeout or setup exception fails, never counts as a
negative control. Pass the matching shell as NK_SHELL_BIN for Display checks.
The private environment must recognize the shell and native Settings binaries
with their ordinary installed or authorized development identities. Evidence is
stored under target/display-settings. One nested
winit output does not validate physical multi-monitor, KMS, EDID, DDC, docks, lid,
Orca speech or installed-package behavior.
