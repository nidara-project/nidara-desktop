#!/bin/bash
# ─────────────────────────────────────────────────────────────────────────────
# headless-smoke.sh — what the package builds outside Cargo, from plain Arch packages.
#
# What this proves on every PR, with no GPU and no display:
#   1. The desktop's gsettings schemas compile, strictly.
#   2. libnidara-auth builds, with the eight signals the lock screen connects to in its GIR.
#   3. The native runners of bin/'s programs build and behave as gjs does
#      (native-host-check.py).
#
# It boots nothing: the boot that counts is hyalo-smoke.sh's. The job keeps its name
# ("Headless boot smoke") because it is a REQUIRED check: renaming it means changing the
# branch protection in the same move.
#
# Runs INSIDE an archlinux:latest container (docker run, see the `smoke` job in
# ci.yml), as root.
#
# ─────────────────────────────────────────────────────────────────────────────
set -euo pipefail

REPO="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"

log() { echo "[smoke] $*"; }

# ─────────────────────────────────────────────────────────────────────────────
# Phase: deps — pacman packages, all from official Arch repos (as root)
# ─────────────────────────────────────────────────────────────────────────────
phase_deps() {
    log "pacman deps…"
    # -Syu (never bare -Sy): same partial-upgrade rationale as install.sh.
    pacman -Syu --needed --noconfirm \
        base-devel gobject-introspection glib2-devel pam gjs python dbus

    ldconfig
}

# ─────────────────────────────────────────────────────────────────────────────
# Phase: build — of the COMMITTED tree (as root)
# ─────────────────────────────────────────────────────────────────────────────
phase_build() {
    # The desktop's settings schemas (#573), where the package puts them. Without
    # them every settings store falls back to memory.
    install -Dm644 -t /usr/share/glib-2.0/schemas "$REPO"/config/gsettings/*.gschema.xml
    glib-compile-schemas --strict /usr/share/glib-2.0/schemas
    log "gsettings schemas OK"

    # libnidara-auth authenticates the lock screen. A signal is looked up by name when the
    # lock connects to it, so one renamed or dropped is not a compile error anywhere: it
    # fails the first time someone locks their screen. These eight are the ones
    # the lock screen connects to (apps/lockscreen/src/auth.rs).
    log "libnidara-auth…"
    local auth_build="$REPO/build/nidara-auth"
    "$REPO/lib/nidara-auth/build.sh" "$auth_build" >/dev/null
    local sig
    for sig in success fail auth-prompt-hidden auth-prompt-visible \
               auth-info auth-error password-expired account-denied; do
        if ! grep -q "glib:signal name=\"$sig\"" "$auth_build/NidaraAuth-1.0.gir"; then
            log "FATAL: libnidara-auth exposes no \"$sig\" signal — the lockscreen connects to it."
            return 1
        fi
    done
    log "libnidara-auth OK (8 signals)"

    "$REPO/lib/nidara-host/build.sh" "$REPO/build/nidara-host"
    python "$REPO/scripts/ci/native-host-check.py" "$REPO/build/nidara-host"
    log "native runners OK"
}

case "${1:-all}" in
    all) phase_deps; phase_build; log "SMOKE PASSED" ;;
    *)   echo "usage: $0 [all]" >&2; exit 2 ;;
esac
