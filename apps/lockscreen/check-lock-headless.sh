#!/bin/bash
# SPDX-License-Identifier: GPL-3.0-or-later
# A private look at the lock screen's menus (#1296 step 2d): software Hyalo nested in a headless
# Cage, private bus, nidara-lock in login mode so its bar shows. Nothing is chosen from a menu:
# the power menu's rows would reach the real logind. Not a CI job; evidence in $NK_HARNESS_LOG.
set -euo pipefail
repo=$(cd "$(dirname "$0")/../.." && pwd)
export HYALO_BIN=${HYALO_BIN:-/usr/bin/nidara-hyalo}
export NK_LOCK_BIN=${NK_LOCK_BIN:-$repo/toolkit/target/debug/nidara-lock}
export NK_SETTINGS_DATA=${NK_SETTINGS_DATA:-/usr/share/nidara/settings-data}
export NK_HARNESS_LOG=${NK_HARNESS_LOG:-$repo/toolkit/target/lock-evidence-$(date +%s)}
mkdir -p "$NK_HARNESS_LOG" "$repo/toolkit/target/popup-runtime-tmp"
export NK_HARNESS_CHECK="../../apps/lockscreen/lock_check.py"
exec bwrap --die-with-parent --unshare-pid --bind / / --dev-bind /dev /dev --proc /proc \
    --tmpfs "/run/user/$(id -u)" \
    --setenv TMPDIR "$repo/toolkit/target/popup-runtime-tmp" \
    --setenv LIBGL_ALWAYS_SOFTWARE 1 --setenv WLR_RENDERER pixman \
    "$repo/toolkit/harness/check-headless.sh"
