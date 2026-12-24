#!/bin/bash
# SPDX-License-Identifier: GPL-3.0-or-later
# Private exercise of Alt+Tab (switcher.rs, #669): Hyalo's keys, the bar's panel and the focus.
# Needs a Hyalo with the switcher (HYALO_BIN).
set -euo pipefail
repo=$(cd "$(dirname "$0")/../.." && pwd)
export HYALO_BIN=${HYALO_BIN:-$repo/hyalo/target/release/nidara-hyalo}
export NK_DOCK_BIN=${NK_DOCK_BIN:-$repo/toolkit/target/debug/nidara-shell}
export NK_SESSIOND_BIN=${NK_SESSIOND_BIN:-/usr/bin/nidara-sessiond}
export NK_SETTINGS_DATA=${NK_SETTINGS_DATA:-$repo/build/settings-data}
export NK_HARNESS_HYALO_CONFIG=${NK_HARNESS_HYALO_CONFIG:-$repo/config/hyalo/hyalo.toml}
export NK_HARNESS_LOG=${NK_HARNESS_LOG:-$repo/toolkit/target/switcher-evidence-$(date +%s)}
mkdir -p "$NK_HARNESS_LOG" "$repo/toolkit/target/popup-runtime-tmp"
export NK_HARNESS_CHECK=${NK_HARNESS_CHECK:-../../apps/shell/switcher_check.py}
exec bwrap --die-with-parent --unshare-pid --bind / / --dev-bind /dev /dev --proc /proc \
    --tmpfs "/run/user/$(id -u)" \
    --setenv TMPDIR "$repo/toolkit/target/popup-runtime-tmp" \
    --setenv LIBGL_ALWAYS_SOFTWARE 1 --setenv WLR_RENDERER pixman \
    "$repo/toolkit/harness/check-headless.sh"
