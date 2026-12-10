#!/usr/bin/env bash
# permissions-probe.sh — Settings' permissions worker (apps/settings/src/permissions.rs)
# against the real xdg-permission-store and the real `flatpak override`, never the user's.
#
# A private bus with its env on the daemon line, private XDG_DATA_HOME (the store's files),
# and FLATPAK_USER_DIR/FLATPAK_SYSTEM_DIR on a scratch installation the test fills with one
# fake app (its metadata only: `flatpak override` does not need more). It refuses to pass if
# the real user overrides directory or the real store files changed while it ran.
# Short runtime dir on purpose: socket paths are capped at 108 bytes.
set -euo pipefail
repo="$(cd "$(dirname "$0")/../.." && pwd)"
target="${CARGO_TARGET_DIR:-$repo/toolkit/target}"
work="$(mktemp -d /tmp/npp.XXXX)"; trap 'rm -rf "$work"' EXIT
mkdir -p "$work/rt" "$work/data" "$work/user" "$work/sys"; chmod 700 "$work/rt"
real_overrides="${XDG_DATA_HOME:-$HOME/.local/share}/flatpak/overrides"
real_db="${XDG_DATA_HOME:-$HOME/.local/share}/flatpak/db"
state() { ls -la --time-style=full-iso "$real_overrides" "$real_db" 2>/dev/null || true; }
before="$(state)"

( cd "$repo/toolkit" && CARGO_TARGET_DIR="$target" cargo test --locked -p nidara-settings \
    --test permissions --no-run ) >/dev/null 2>&1
test_bin="$(cd "$repo/toolkit" && CARGO_TARGET_DIR="$target" cargo test --locked -p nidara-settings \
    --test permissions --no-run --message-format=json 2>/dev/null \
    | grep -o '"executable":"[^"]*permissions-[^"]*"' | tail -1 | cut -d'"' -f4)"
[ -x "$test_bin" ] || { echo "FAIL no test binary"; exit 1; }

rc=0
env -u DBUS_SESSION_BUS_ADDRESS -u WAYLAND_DISPLAY -u DISPLAY \
  XDG_RUNTIME_DIR="$work/rt" XDG_DATA_HOME="$work/data" GIO_USE_VFS=local \
  FLATPAK_USER_DIR="$work/user" FLATPAK_SYSTEM_DIR="$work/sys" NK_PERMISSIONS_PRIVATE=1 \
  dbus-run-session -- "$test_bin" --ignored --nocapture || rc=$?
echo "private store files: $(ls "$work/data/flatpak/db" 2>/dev/null | tr '\n' ' ')"
echo "private overrides: $(ls "$work/user/overrides" 2>/dev/null | tr '\n' ' ')"

[ "$before" = "$(state)" ] || { echo "FAIL the real overrides or store changed"; exit 1; }
echo "real overrides and store untouched"
exit $rc
