#!/bin/bash
# SPDX-License-Identifier: LGPL-3.0-or-later
# A private headless cage -> nested Hyalo, with no live bus, socket or settings.
# This local path supplies a portal fixture. CI uses the installed real portal.
# The check to run is NK_HARNESS_CHECK (a script in scripts/ci/ or a path), and its client
# NK_HARNESS_BIN; evidence goes to NK_HARNESS_LOG, on disk.
set -euo pipefail
repo=$(cd "$(dirname "$0")/../.." && pwd)
case "${1:-}" in
    --driver)
        set +e
        python "$repo/scripts/ci/$NK_HARNESS_CHECK" > "$NK_HARNESS_LOG/check.log" 2>&1
        rc=$?
        echo "$rc" > "$NK_HARNESS_RUN/result"
        exit "$rc"
        ;;
    --inner)
        [[ ${GSETTINGS_BACKEND:-} == keyfile && -n ${NK_HARNESS_RUN:-} &&
           ${XDG_CONFIG_HOME:-} == "$NK_HARNESS_RUN/config" &&
           ${XDG_RUNTIME_DIR:-} == "$NK_HARNESS_RUN/runtime" ]] || {
            echo 'The harness requires its own disposable keyfile and runtime' >&2
            exit 1
        }
        # Every gate starts off (F7). The private checks capture the screen, close their
        # windows and change settings, written when those three started on: grant them in
        # this disposable keyfile. Control stays off; a check that needs it turns it on.
        for gate in allow-screenshot allow-window-close allow-config-write; do
            gsettings set org.nidara.ai "$gate" true
        done
        # The real Settings IME probe switches workspace before starting its engines.
        if [[ $NK_HARNESS_CHECK == nk-settings-ime-check.py ]]; then
            gsettings set org.nidara.ai allow-computer-control true
        fi
        export HYALO_CONTROL="$NK_HARNESS_RUN/control"
        mkfifo "$HYALO_CONTROL"
        export HYALO_CONFIG=${NK_HARNESS_HYALO_CONFIG:-/dev/null} HYALO_SETTINGS="$NK_HARNESS_RUN/settings.toml" HYALO_A11Y_MANAGER=1
        "$HYALO_BIN" --winit -c "'$repo/toolkit/harness/check-headless.sh' --driver" > "$NK_HARNESS_LOG/hyalo.log" 2>&1 &
        compositor=$!
        trap 'kill "$compositor" 2>/dev/null || true; wait "$compositor" 2>/dev/null || true' EXIT
        for _ in $(seq 1 12000); do
            if [ -f "$NK_HARNESS_RUN/result" ]; then exit "$(cat "$NK_HARNESS_RUN/result")"; fi
            kill -0 "$compositor" || { echo 'Hyalo exited'; exit 1; }
            sleep .1
        done
        echo 'Timeout waiting for the check'; exit 1
        ;;
esac
export HYALO_BIN=${HYALO_BIN:-$repo/hyalo/target/release/nidara-hyalo}
: "${NK_HARNESS_CHECK:?Set the check to run}"
export NK_HARNESS_LOG=${NK_HARNESS_LOG:-$repo/toolkit/target/harness-evidence}
export NK_SETTINGS_DATA=${NK_SETTINGS_DATA:-$repo/build/settings-data}
mkdir -p "$NK_HARNESS_LOG" "$HOME/Nidara/ChatGPT"
export NK_HARNESS_RUN
NK_HARNESS_RUN=$(mktemp -d "$HOME/Nidara/ChatGPT/nkh.XXXXXX")
trap 'rm -rf "$NK_HARNESS_RUN"' EXIT
mkdir "$NK_HARNESS_RUN/runtime" "$NK_HARNESS_RUN/config" "$NK_HARNESS_RUN/data" "$NK_HARNESS_RUN/cache" "$NK_HARNESS_RUN/state"
chmod 700 "$NK_HARNESS_RUN/runtime"
# The local real-gates image has GLib but no installed Nidara schemas.
glib-compile-schemas --strict --targetdir="$NK_HARNESS_RUN" "$repo/config/gsettings"
export GSETTINGS_SCHEMA_DIR="$NK_HARNESS_RUN"
# Supplying the existing phase-0 checker is useful for compatibility validation;
# even its runtime and logs then live on disk. No phase-0 source is rewritten.
export NK_PHASE0_RUN="$NK_HARNESS_RUN" NK_PHASE0_LOG="$NK_HARNESS_LOG"
cat > "$NK_HARNESS_RUN/bus.conf" <<BUS
<busconfig><type>session</type><listen>unix:dir=$NK_HARNESS_RUN/runtime</listen>
<auth>EXTERNAL</auth><standard_session_servicedirs/>
<policy context="default"><allow send_destination="*"/><allow receive_sender="*"/><allow own="*"/></policy>
</busconfig>
BUS
status=0
env -u DISPLAY -u WAYLAND_DISPLAY -u HYALO_SOCKET -u HYPRLAND_INSTANCE_SIGNATURE -u DBUS_SESSION_BUS_ADDRESS \
    XDG_RUNTIME_DIR="$NK_HARNESS_RUN/runtime" XDG_CONFIG_HOME="$NK_HARNESS_RUN/config" \
    XDG_DATA_HOME="$NK_HARNESS_RUN/data" XDG_CACHE_HOME="$NK_HARNESS_RUN/cache" XDG_STATE_HOME="$NK_HARNESS_RUN/state" \
    GSETTINGS_BACKEND=keyfile WLR_BACKENDS=headless WLR_LIBINPUT_NO_DEVICES=1 \
    dbus-run-session --config-file "$NK_HARNESS_RUN/bus.conf" -- python "$repo/toolkit/harness/portal-fixture.py" -- \
        cage -- "$repo/toolkit/harness/check-headless.sh" --inner > "$NK_HARNESS_LOG/cage.log" 2>&1 || status=$?
cat "$NK_HARNESS_LOG/check.log" 2>/dev/null || true
exit "$status"
