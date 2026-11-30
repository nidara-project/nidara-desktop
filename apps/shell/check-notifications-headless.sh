#!/bin/bash
# SPDX-License-Identifier: GPL-3.0-or-later
# Notification fixture, private bus/settings/software compositor. No installed-session changes.
set -euo pipefail
repo=$(cd "$(dirname "$0")/../.." && pwd)
: "${HYALO_BIN:?provide the matching Hyalo binary}"
: "${NK_DOCK_BIN:?provide this worktree's nidara-shell}"
: "${NK_SESSIOND_BIN:?provide this worktree's nidara-sessiond}"
: "${NK_SETTINGS_DATA:?provide exported settings data}"
export NK_HARNESS_LOG=${NK_HARNESS_LOG:-$repo/toolkit/target/notification-evidence}
export NK_HARNESS_CHECK="${NK_HARNESS_CHECK:-../../apps/shell/notification_check.py}"
mkdir -p "$NK_HARNESS_LOG" "$repo/toolkit/target/notification-runtime-tmp"
if [ "${NK_NOTIFICATION_HIDPI_CHECK:-0}" = 1 ]; then
    printf '[outputs.winit]\nscale = 1.5\n' > "$NK_HARNESS_LOG/hidpi.toml"
    export NK_HARNESS_HYALO_CONFIG="$NK_HARNESS_LOG/hidpi.toml"
fi
exec bwrap --die-with-parent --unshare-pid --bind / / --dev-bind /dev /dev --proc /proc \
    --tmpfs "/run/user/$(id -u)" --setenv TMPDIR "$repo/toolkit/target/notification-runtime-tmp" \
    --setenv LIBGL_ALWAYS_SOFTWARE 1 --setenv WLR_RENDERER pixman \
    "$repo/toolkit/harness/check-headless.sh"
