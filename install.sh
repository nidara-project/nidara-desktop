#!/bin/bash
# ─────────────────────────────────────────────────────────────────────────────
# Nidara — Developer installer
# Usage:
#   ./install.sh --dev      # Developer install (run the UI from this source tree)
#   ./install.sh --update   # Update a dev install (or use nidara-update)
#
# ⚠️ THIS IS NOT HOW THE DESKTOP IS INSTALLED. Since 2026-09-02 it does one job:
# put a working copy on a development machine. Installing Nidara Desktop on an
# Arch system is `pacman -S nidara-desktop` from the [nidara] repo — three
# commands, in the README, and pacman owns every file. The rule this follows is
# nidara-iso's PRODUCT.md, "What does NOT change": this script runs on a machine
# the project does not own, and the fewer ways it has to act like the owner, the
# less there is to get wrong. Running it with no arguments prints those commands.
#
# Update model: STABLE updates are STATELESS — `nidara-update` (bin/) shallow-clones
# the newest release tag from the remote into a throwaway temp dir, builds/installs
# from there, and discards it. No per-user source copy: the source of truth is the
# git remote + what's installed in /usr/share. (The runtime is system-wide, so a
# per-user clone made no sense and diverged between users.) Since 0.8.0 there are
# NO pinned upstream dependencies at all — every Astal/AGS package is gone, so
# there is nothing left for a pin file to gate and /usr/share/nidara/pins is no
# longer written or read. What phases still skip on an update is the pacman sync,
# and that has its own fingerprint ($PACMAN_SHA_FILE, below).
# A --dev install registers the developer's own clone (~/.config/nidara/.dev +
# .source) and updates from there, following its branch. A plain `./install.sh`
# (system) always rebuilds everything — the escape hatch — and migrates away any
# legacy ~/.local/share/nidara/src.
# Agent-carried local patches (clone path recorded in ~/.config/nidara/.patches —
# see the in-repo nidara skill, "Carrying a GLOBAL fix locally") make nidara-update
# refuse the blind stateless path: the agent rebases the patch branch onto the new
# release and re-runs --update-apply instead. --update likewise refuses to checkout
# a release over local-only commits rather than silently dropping them.
#
# Packaging model: system installs get Nidara itself as a pacman PACKAGE —
# prebuilt from the [nidara] repo when it serves this release, else built
# locally from packaging/nidara/PKGBUILD (§6) — so pacman owns every installed
# file. Dev installs keep copying source files into /usr directly (and remove
# the package first so pacman can't clobber the copies on -Syu).
# ─────────────────────────────────────────────────────────────────────────────

set -e

REPO_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" &>/dev/null && pwd)"
# When run via `sudo bash install.sh`, $HOME is /root. Use SUDO_USER's home instead.
REAL_USER="${SUDO_USER:-$USER}"
REAL_HOME="$(getent passwd "$REAL_USER" | cut -d: -f6)"

# ⚠️ EVERY PATH BELOW IS BUILT ON $REAL_HOME, and an empty one does not fail — it
# rebases the whole installer onto /. Guarded because that exact class of bug had been
# live in this file for four days (see PKG_CACHE below): an empty prefix produces a
# VALID path, so nothing errors at the point of the mistake. `$USER` is normally set
# even over ssh, so this guard is hardening rather than a fix for something observed —
# but it costs one comparison and it is the difference between a clear message and
# `mkdir /src`.
if [ -z "$REAL_USER" ] || [ -z "$REAL_HOME" ]; then
    echo "  [ERR] Cannot determine the installing user's home directory." >&2
    echo "        REAL_USER='${REAL_USER}' (from \$SUDO_USER or \$USER), REAL_HOME='${REAL_HOME}'." >&2
    echo "        Run the installer from a login shell, or pass it explicitly:" >&2
    echo "          sudo SUDO_USER=\"\$(id -un)\" ./install.sh" >&2
    exit 1
fi

CONFIG_DIR="${REAL_HOME}/.config/nidara"

# Where makepkg builds the local `nidara` package and caches its sources.
#
# ⚠️ RESTORED 2026-08-24 — it had been UNSET since #200 (2026-08-20). That PR removed
# the last from-source dependency and deleted this assignment along with the code that
# used it, but FOUR uses survived, in `ensure_pkg_cache`, `build_install_pkg` and
# `build_local_nidara_pkg`. All three are still reachable through the local-package
# fallback — the "correct but slow" path taken whenever the tree is not exactly the
# published release, which includes every branch, and every user whenever nidara-repo
# has not published the current version yet.
#
# With it empty, that path built `/src`, `/nidara` and `SRCDEST=/src`:
#   - run normally (install.sh runs as the USER and sudo's per command), it DIES at
#     `mkdir -p /src` — found in the VM, 2026-08-24;
#   - run as `sudo ./install.sh`, the same lines SUCCEED as root and write two
#     directories into the root filesystem, with `rm -rf "$pdir"` meaning `rm -rf
#     /nidara`.
#
# Four days without anyone noticing, because CI never runs install.sh on a real
# system and an empty prefix makes a valid path rather than an error. That is the
# whole argument for the REAL_HOME guard above, and for the VM.
PKG_CACHE="${REAL_HOME}/.cache/nidara/pkgbuild"

# Update plumbing (see header). SOURCE_FILE records a DEV install's source clone.
SOURCE_FILE="$CONFIG_DIR/.source"
REPO_URL="https://github.com/nidara-project/nidara-desktop.git"

# ── Mode selection ────────────────────────────────────────────────────────────
# update       = pull the registered source, then re-exec the NEW installer
# update-apply = internal: like system, but skips unchanged deps and never
#                touches the user's dev/source markers
MODE=""
for arg in "$@"; do
    case "$arg" in
        --dev)          MODE="dev" ;;
        --update)       MODE="update" ;;
        --update-apply) MODE="update-apply" ;;
        --help) echo "Usage: $0 [--dev|--update]"; exit 0 ;;
    esac
done

# No mode, or the retired --system: say how the desktop is actually installed and
# stop. A message rather than a default, because the default USED to install the
# desktop — anyone re-running an old command, or following an old page, must be
# told what replaced it instead of quietly getting a developer install.
if [ -z "$MODE" ]; then
    cat >&2 <<'USAGE'
install.sh installs a DEVELOPMENT copy of Nidara Desktop. To install the desktop
itself, use the package — pacman then owns every file, and upgrades and removal
are ordinary pacman:

    curl -O https://nidara-project.github.io/nidara-repo/nidara.gpg
    sudo pacman-key --add nidara.gpg
    sudo pacman-key --lsign-key 80B0AC8C36A43611A8619959B06B716279F755A9

    # then add to /etc/pacman.conf:
    #   [nidara]
    #   SigLevel = Required DatabaseOptional
    #   Server = https://nidara-project.github.io/nidara-repo/$arch

    sudo pacman -Syu nidara-desktop && nidara-setup

The full instructions, including what each step does, are in the README under
"Installation". To work ON the desktop instead, re-run this as:

    ./install.sh --dev
USAGE
    exit 1
fi

# ── User execution helper ────────────────────────────────────────────────────
# Run a command as the unprivileged user. makepkg refuses to run as root, so when
# the installer itself is invoked via `sudo` we drop back to $REAL_USER (with -H so
# npm caches land in the user's home, not /root).
run_user() {
    if [ "$(id -u)" -eq 0 ]; then sudo -u "$REAL_USER" -H "$@"; else "$@"; fi
}

# Create the build cache with the USER owning it — ANCESTORS INCLUDED. Under sudo
# a bare `mkdir -p "$PKG_CACHE/…"` creates ~/.cache and ~/.cache/nidara as root
# whenever they don't exist yet, and from then on everything the user's own
# session writes there fails silently (Astal's frequents cache, the album-art
# cache, and `nidara-update`'s work dir — the list and the repair for installs
# already poisoned are in bin/nidara-setup, beside the same fix for ~/.config).
# The trailing colon in `chown "$REAL_USER:"` here and below sets the group to the
# user's login group; without it chown leaves the group as root. See the longer note
# in bin/nidara-setup.
ensure_pkg_cache() {
    mkdir -p "$PKG_CACHE/src"
    chown "$REAL_USER:" "${REAL_HOME}/.cache" "${REAL_HOME}/.cache/nidara" 2>/dev/null || true
    chown -R "$REAL_USER:" "$PKG_CACHE" 2>/dev/null || true
}

# makepkg the PKGBUILD in dir $1, then hand the result to pacman. We --overwrite
# because earlier Nidara releases `meson install`-ed these libs straight into
# /usr as UNTRACKED files (invisible to `pacman -Qo`, unupgradable, unremovable —
# the exact blind spot that hid a stale, crashing appmenu-glib-translator, which
# is gone as of 2026-08-18). This
# transition gives those paths to pacman; from here they upgrade/remove cleanly.
# $2… (optional) NAME the split packages to install. It is not a refinement:
# packaging/nidara/PKGBUILD emits THREE packages — `nidara-desktop`, `nidara-kit`
# (which the desktop depends on) and `nidara-installer` — and this script must
# never hand somebody the third. It runs on an Arch that is already in use, where
# a program whose job is to erase a disk has no business being installed, and the
# old `ls -t | head -1` would have picked whichever file makepkg happened to write
# last. All the named packages go to ONE `pacman -U`: files moved from the desktop
# to the kit (#108 phase 4) only change owner cleanly inside a single transaction.
# ⚠️ No `makepkg --pkg`: pacman 7.0 removed it and makepkg 7.1 answers
# `invalid option '--pkg'`, so this path was dead until 2026-09-23. makepkg builds
# every package; the names below pick which ones are installed.
build_install_pkg() {
    local dir="$1"; shift
    ensure_pkg_cache
    chown -R "$REAL_USER:" "$dir" 2>/dev/null || true
    # -f rebuild, --nodeps (install order is managed below), --skipinteg (git sources)
    run_user bash -c "cd '$dir' && SRCDEST='$PKG_CACHE/src' makepkg -f --noconfirm --nodeps --skipinteg --noprogressbar"
    local pkgfiles=() want f
    if [ $# -gt 0 ]; then
        for want in "$@"; do
            # Anchored to the requested name — `nidara-*` would also match
            # `nidara-installer-*`, which is the exact mistake this guards.
            f="$(ls -t "$dir/$want"-[0-9]*.pkg.tar.* 2>/dev/null | head -1)"
            [ -n "$f" ] || { echo "  [ERR] makepkg produced no $want package in $dir" >&2; exit 1; }
            pkgfiles+=("$f")
        done
    else
        f="$(ls -t "$dir"/*.pkg.tar.* 2>/dev/null | head -1)"
        [ -n "$f" ] || { echo "  [ERR] makepkg produced no package in $dir" >&2; exit 1; }
        pkgfiles+=("$f")
    fi
    sudo pacman -U --noconfirm --overwrite '*' "${pkgfiles[@]}"
}

# Build the nidara package itself from THIS tree and install it (§6). Uses the
# same PKGBUILD releases ship (packaging/nidara/): makepkg finds a source file
# of the expected name in the build dir and skips the download, so we pack the
# working tree — as-is, uncommitted changes included: this is the escape-hatch/
# non-release path and must install what's here — under the tarball name and
# prefix the PKGBUILD expects. Build artifacts and node_modules are excluded
# because build() regenerates them. The SH transform flags keep symlink/hardlink
# TARGETS untouched (assets contain relative symlinks).
build_local_nidara_pkg() {
    local pdir="$PKG_CACHE/nidara" pkgver
    pkgver="$(grep '^pkgver=' "$REPO_DIR/packaging/nidara/PKGBUILD" | head -1 | cut -d= -f2)"
    if [ "$pkgver" != "$(cat "$REPO_DIR/VERSION")" ]; then
        echo "  [WARN] packaging/nidara/PKGBUILD pkgver=$pkgver ≠ VERSION=$(cat "$REPO_DIR/VERSION") —"
        echo "         these are bumped together in release commits; packaging this tree as $pkgver."
    fi
    ensure_pkg_cache
    rm -rf "$pdir"
    mkdir -p "$pdir"
    cp "$REPO_DIR/packaging/nidara/PKGBUILD" "$REPO_DIR/packaging/nidara/nidara.install" "$pdir/"
    tar -C "$REPO_DIR" -czf "$pdir/nidara-desktop-$pkgver.tar.gz" \
        --exclude='./.git' --exclude='./session/target' \
        --exclude='./lib/nidara-host/build' --exclude='./build/nidara-host' \
        --exclude='./ui/shell/node_modules' --exclude='./ui/shell/@girs' \
        --exclude='./ui/settings/build' --exclude='./ui/shell/build' \
        --exclude='./hyalo/target' --exclude='./toolkit/target' \
        --exclude='./packaging/nidara/src' --exclude='./packaging/nidara/pkg' \
        --exclude='./packaging/nidara/*.tar.*' \
        --transform "s|^\.|nidara-desktop-$pkgver|SH" .
    build_install_pkg "$pdir" nidara-desktop nidara-kit
}

echo ""
echo "  Nidara Installer"
echo "  Mode: $MODE"
echo "  Repo: $REPO_DIR"
echo ""

# ─────────────────────────────────────────────────────────────────────────────
# Update mode: refresh the registered source, then hand over to the NEW installer
# (--update-apply) so the update always runs with the just-pulled logic.
# ─────────────────────────────────────────────────────────────────────────────
if [ "$MODE" = "update" ]; then
    SRC=""
    [ -f "$SOURCE_FILE" ] && SRC="$(cat "$SOURCE_FILE")"
    if [ -z "$SRC" ] || [ ! -d "$SRC/.git" ]; then
        # Pre-registration installs: fall back to the checkout we're running from.
        if [ -d "$REPO_DIR/.git" ]; then
            SRC="$REPO_DIR"
        else
            echo "  [ERR] No registered source and this directory is not a git checkout." >&2
            echo "        Re-clone the repo and run ./install.sh once to (re)register it:" >&2
            echo "          git clone $REPO_URL && cd nidara-desktop && ./install.sh" >&2
            exit 1
        fi
    fi

    echo "  Updating source: $SRC"
    if [ -n "$(run_user git -C "$SRC" status --porcelain)" ]; then
        echo "  [ERR] $SRC has local changes — refusing to update over them." >&2
        echo "        Commit/stash them (or update manually with git), then retry. Local" >&2
        echo "        fixes meant to survive updates belong committed on a local/patches" >&2
        echo "        branch — see the nidara skill, 'Carrying a GLOBAL fix locally'." >&2
        exit 1
    fi
    # Fetch ONLY release tags (v*), never --tags: the repo also carries MOVING
    # utility tags (ci-assets, re-pointed on every typings republish) and git
    # refuses to clobber a changed local tag, aborting the whole update. Release
    # tags are immutable so the plain (non-forced) refspec is safe; the branch
    # itself is fetched by the pull below.
    run_user git -C "$SRC" fetch origin 'refs/tags/v*:refs/tags/v*'

    # Dev clones follow their branch; everyone else jumps to the newest release
    # tag when releases exist (the stable channel), or fast-forwards main before
    # the first release.
    latest_tag="$(run_user git -C "$SRC" tag -l 'v*' --sort=-v:refname | head -1)"
    if [ -f "$CONFIG_DIR/.dev" ] || [ -z "$latest_tag" ]; then
        run_user git -C "$SRC" pull --ff-only origin "$(run_user git -C "$SRC" rev-parse --abbrev-ref HEAD)" \
            || { echo "  [ERR] fast-forward pull failed (diverged history?) — update manually with git." >&2; exit 1; }
    else
        # Local commits the release doesn't include (agent-carried patches — see the
        # nidara skill, "Carrying a GLOBAL fix locally") would be silently dropped by
        # the checkout below. Refuse loudly; the carry flow rebases + --update-apply.
        local_commits="$(run_user git -C "$SRC" rev-list --count "$latest_tag..HEAD" --not --remotes=origin 2>/dev/null || echo 0)"
        if [ "${local_commits:-0}" -gt 0 ]; then
            echo "  [ERR] $SRC carries $local_commits local commit(s) that $latest_tag doesn't include —" >&2
            echo "        updating would silently stop applying them. Ask your agent to update:" >&2
            echo "        it rebases the patches onto $latest_tag and re-runs the apply pass" >&2
            echo "        (git rebase $latest_tag && ./install.sh --update-apply)." >&2
            exit 1
        fi
        run_user git -C "$SRC" checkout -q "$latest_tag"
        echo "  Source at release $latest_tag"
    fi

    exec bash "$SRC/install.sh" --update-apply
fi


# ─────────────────────────────────────────────────────────────────────────────
# Phase 1 (pacman) carries its own fingerprint: an update skips the sync when the
# package list has not changed, but a CHANGED list (e.g. a new runtime tool like
# playerctl) must still run — otherwise updated installs silently miss
# dependencies that fresh installs get.
#
# This used to sit beside a second fingerprint, the upstream pins, which decided
# whether the Astal stack had to be recompiled. There is no upstream stack left
# to recompile since 0.8.0, so this is the only one.
# ─────────────────────────────────────────────────────────────────────────────
PACMAN_SHA_FILE="/usr/share/nidara/pins-pacman"
SYNC_PACMAN="yes"
# ── The dependency list is DERIVED from the package, never kept beside it ────
# A second, hand-maintained list of 80 names used to live here. By 2026-09-02 it
# had drifted from `depends=()` in BOTH directions at once (#379): `dconf`, `git`
# and `libwireplumber` were real dependencies it never installed — the desktop
# worked because they happened to arrive transitively — while eight names it DID
# install had no use anywhere in the tree, left over from the Astal build
# toolchain whose packages were purged on 2026-08-24. Two hand-kept lists for one
# product is a promise to keep them in step, kept by nobody.
#
# So the PKGBUILD's arrays ARE the dependency statement, and this reads them.
# Only the two arrays are sourced — the same idiom the `pkgbuild` CI job uses —
# never the whole file, so none of its functions or top-level statements run.
#
# ⚠️ Version constraints are stripped. `foo>=1.0` is valid *dependency*
# syntax and is NOT a valid pacman target: passed through, it makes the install
# fail to parse its own arguments. The floor stays enforced where it belongs, by
# the package.
# ⚠️ The range MUST end on `/^)/` — a closing paren in column 1 — and both arrays
# are written to close that way for this reason. `depends=()` contains a comment
# line ending in `)` ("…native C/TS)"), so a looser end pattern stops the range
# there, sources an unterminated `depends=(` and yields an EMPTY array. Caught
# only because of the sanity check below; nothing else would have said a word.
_pkgbuild_array() {
    local name="$1" pkgbuild="$REPO_DIR/packaging/nidara/PKGBUILD"
    source <(sed -n "/^$name=(/,/^)/p" "$pkgbuild") 2>/dev/null || return 1
    local -n _arr="$name" 2>/dev/null || return 1
    printf '%s\n' "${_arr[@]}"
}
PACMAN_DEPS="$(
    { _pkgbuild_array depends; _pkgbuild_array makedepends; } \
        | sed 's/[<>=].*//' | grep -v '^$' | tr '\n' ' '
)"
# The ONLY names not derived, and both are build tools rather than dependencies:
# the package's build() runs under makepkg, which supplies `base-devel` on its
# own, and this script compiles the same C without makepkg — so it has to ask.
# `glib2-devel` carries the .pc files `pkg-config --cflags glib-2.0` needs; Arch
# split them out of `glib2`. Anything added here is a claim that the DEV path
# needs it and the package does not — if that is not true, it belongs in the
# PKGBUILD instead.
PACMAN_DEPS="$PACMAN_DEPS base-devel glib2-devel"

# Fail loudly rather than install a truncated list: a `depends=()` that stops
# sourcing (an unquoted `>` did exactly that in v0.6.0) would otherwise silently
# reduce this to the two build tools above.
if [ "$(printf '%s' "$PACMAN_DEPS" | wc -w)" -lt 40 ]; then
    echo "install.sh: could not read the dependency arrays from packaging/nidara/PKGBUILD" >&2
    echo "            (got: $PACMAN_DEPS)" >&2
    exit 1
fi
DEPS_LIST_SHA="$(printf '%s' "$PACMAN_DEPS" | sha256sum | awk '{print $1}')"
OLD_VERSION="$(cat /usr/share/nidara/VERSION 2>/dev/null || echo "?")"
# `--update-apply` is the second half of `--update`, and both only ever run against
# a dev install now — the stable channel that used to reach this script is gone
# with the system path (2026-09-02). Refuse rather than half-install: an
# --update-apply on a machine with no .dev used to mean "apply a system install",
# and that no longer exists.
if [ "$MODE" = "update-apply" ] && [ ! -f "$CONFIG_DIR/.dev" ]; then
    echo "install.sh --update-apply: this machine has no dev install to update" >&2
    echo "            ($CONFIG_DIR/.dev is missing). A packaged install updates with" >&2
    echo "            'nidara-update', and a fresh one is 'pacman -Syu nidara-desktop'." >&2
    exit 1
fi
if [ "$MODE" = "update-apply" ] || [ "$MODE" = "dev" ]; then
    if [ -f "$PACMAN_SHA_FILE" ] && [ "$DEPS_LIST_SHA" = "$(cat "$PACMAN_SHA_FILE")" ]; then
        SYNC_PACMAN="no"
    else
        echo "  Package list changed (or not yet recorded) — phase 1 will run."
    fi
fi

# (System environment detection — keyboard layout / timezone / locale — lives
# in bin/nidara-setup now, next to its only consumers: the per-user config
# seeds.)


# ─────────────────────────────────────────────────────────────────────────────
# 1. System dependencies
# ─────────────────────────────────────────────────────────────────────────────
if [ "$SYNC_PACMAN" = "no" ]; then
    echo "[1/5] System dependencies — skipped (package list unchanged)."
else
    echo "[1/5] System dependencies"
    # ── The upgrade is the USER'S, and it is shown ───────────────────────────
    # This runs on a machine we do not own — PRODUCT.md, "What does NOT change" —
    # and until 2026-09-02 it simply took it over: `-Syu --needed --noconfirm` is a
    # full, UNATTENDED system upgrade nobody asked for. Measured on one machine
    # that day: 44 packages, both kernels 7.1.11 → 7.2.2, which left the running
    # kernel with no modules directory on disk until a reboot (#378).
    #
    # The project already held the opposite position one file away, and said why:
    # bin/nidara-update's PACKAGE path drops --noconfirm on purpose because "this
    # is a FULL system upgrade, the user should see what it pulls in".
    #
    # ⚠️ Dropping the `-Syu` would be the WRONG fix and was considered first. Arch
    # does not support partial upgrades: installing against a freshly synced DB
    # without upgrading is exactly how a new library lands beside its old
    # dependants (aquamarine's soname against an installed hyprtoolkit did this).
    # So the upgrade stays and only its manner changes — it is now SHOWN, it can
    # be DECLINED, and declining STOPS the install instead of walking into the
    # very state the -Syu exists to avoid.
    #
    # Safe to make interactive: nothing calls this script unattended. Its only
    # non-human callers are nidara-update's dev and stable paths, both of which
    # run with the user at a terminal, and CI's headless smoke does its own
    # -Syu without going through here.
    echo "  Arch does not support partial upgrades, so Nidara's dependencies cannot"
    echo "  be installed without bringing the system up to date first. pacman will"
    echo "  show you the transaction; declining it stops the install."
    echo ""
    if ! sudo pacman -Syu; then
        echo "" >&2
        echo "install.sh: the system upgrade did not complete, so nothing was installed." >&2
        echo "            Nidara's dependencies would have landed against out-of-date" >&2
        echo "            libraries. Re-run this script once 'sudo pacman -Syu' succeeds." >&2
        exit 1
    fi
    echo ""
    echo "  Installing Nidara's dependencies..."
    # Unquoted on purpose: word-splitting wanted. The list is derived from the
    # package's own arrays — see the top of this script.
    sudo pacman -S --needed $PACMAN_DEPS
fi

# ─────────────────────────────────────────────────────────────────────────────
# 2. Configure GObject Introspection
# ─────────────────────────────────────────────────────────────────────────────
echo "[2/5] Configuring GObject Introspection..."
sudo ldconfig
# (GI_TYPELIB_PATH in /etc/environment is applied by nidara-setup, called in §5.)

# ─────────────────────────────────────────────────────────────────────────────
# 3. Build the Nidara UI bundle
# ─────────────────────────────────────────────────────────────────────────────
echo "[3/5] Building Nidara UI..."
cd "$REPO_DIR/ui/shell"
npm install
# The kit's sheet first: the shell, greeter and lock load it at runtime, in the
# same provider as their own (tech-debt #108 phase 2, ui/lib/nidara-kit/platform/kit-css.ts).
npx sass --no-charset ../lib/nidara-kit/styles/kit.scss ../lib/nidara-kit/kit.css && sed -i '/@charset/d' ../lib/nidara-kit/kit.css
npx sass --no-charset style.scss style.css && sed -i '/@charset/d' style.css
# The kit's modules (#108 phase 3): the shell, greeter and lock load them at
# runtime from /usr/share/nidara-kit/js instead of carrying a copy each.
node "$REPO_DIR/scripts/bundle.mjs" kit "$REPO_DIR/ui/lib/nidara-kit/build/js"

# Dev mode: generate the git-ignored @girs/ GI typings so typecheck + editor
# IntelliSense work straight after a clone — no manual step. Only if missing
# (regenerable, ~58MB); system mode doesn't typecheck so it's skipped.
if [ "$MODE" = "dev" ]; then
    echo "  Generating @girs/ TypeScript typings..."
    [ -d @girs ] || "$REPO_DIR/scripts/gen-types.sh" .
fi

# No GJS Settings since #1103 8z: Settings is the native application, built with the
# toolkit below.
cd "$REPO_DIR"
# What the native Settings reads besides Config1 (toolkit/PHASE1.md D4), as the PKGBUILD
# exports it: pages, strings and tokens with their format version.
node --experimental-strip-types "$REPO_DIR/scripts/export-settings-data.mjs" "$REPO_DIR/build/settings-data"
SASS="$REPO_DIR/ui/shell/node_modules/.bin/sass" \
    node --experimental-strip-types "$REPO_DIR/scripts/export-tokens.mjs" "$REPO_DIR/build/settings-data"



# ─────────────────────────────────────────────────────────────────────────────
# 4. Install system files
# ─────────────────────────────────────────────────────────────────────────────
echo "[4/5] Installing system files..."

# ── Dev installs copy source files straight into /usr ────────────────────────
# If the desktop PACKAGE is installed, pacman owns those paths and the next
# -Syu would clobber the dev copies — remove it first (files re-copied below).
#
# ⚠️ BOTH names, and this is not belt-and-braces. The package was renamed
# `nidara` → `nidara-desktop` on 2026-08-30, and a machine that has not yet taken
# the migrating upgrade still carries the old one. `pacman -Qq nidara` on such a
# machine does not error in a way anybody notices — it just says "not installed",
# so the removal would be SKIPPED and the next -Syu would quietly overwrite the
# dev copies with packaged files. Query by name; `provides` does not help here.
for _pkg in nidara-desktop nidara; do
    if pacman -Qq "$_pkg" >/dev/null 2>&1; then
        echo "  Removing the $_pkg package (dev installs manage /usr files directly)..."
        sudo pacman -R --noconfirm "$_pkg"
    fi
done

# Version file
sudo mkdir -p /usr/share/nidara
sudo cp "$REPO_DIR/VERSION" /usr/share/nidara/VERSION

# Hyprland is gone (#685): the session is Hyalo's. What the Hyprland session installed here
# goes with it, so a dev machine does not keep offering a session that cannot start.
sudo rm -rf /usr/share/nidara/config/hypr /usr/share/nidara/ui/shell/build
sudo rm -f /usr/bin/nidara /usr/bin/nidara-ui /usr/bin/nidara-before-sleep /usr/bin/nidara-after-sleep \
    /usr/lib/systemd/user/nidara.service /usr/lib/systemd/user/nidara-sessiond-legacy.service \
    /usr/share/wayland-sessions/nidara.desktop /usr/share/uwsm/env-hyprland.d/nidara-browser \
    /usr/share/xdg-terminal-exec/Hyprland-xdg-terminals.list \
    /etc/xdg-desktop-portal/hyprland-portals.conf

# Setup payloads consumed by nidara-setup (per-user seeds) —
# the same layout the nidara pacman package ships, so nidara-setup reads ONE
# place regardless of how Nidara was installed. defaults/wallpaper is excluded:
# the wallpaper already ships at its canonical /usr/share/nidara/wallpaper.jpg.
sudo rm -rf /usr/share/nidara/defaults /usr/share/nidara/config/greetd
sudo cp -r "$REPO_DIR/defaults" /usr/share/nidara/defaults
sudo rm -rf /usr/share/nidara/defaults/wallpaper

# Assistant skills: markdown playbooks bin/nidara-agent loads on demand (its
# load_skill tool). Replaced wholesale rather than merged, so a skill deleted
# upstream actually disappears. A --dev install reads the repo's skills/ directly
# (the .dev marker wins in skillsDir()), so this copy is what non-dev installs get.
sudo rm -rf /usr/share/nidara/skills
sudo cp -r "$REPO_DIR/skills" /usr/share/nidara/skills

# Default wallpapers (desktop, greeter, and bundled offline collection).
if [ -d "$REPO_DIR/defaults/wallpaper" ]; then
    sudo mkdir -p /usr/share/nidara/wallpapers
    sudo cp -f "$REPO_DIR/defaults/wallpaper/"*.jpg /usr/share/nidara/wallpapers/ 2>/dev/null || true
    if [ -f "$REPO_DIR/defaults/wallpaper/wallpaper.jpg" ]; then
        sudo cp "$REPO_DIR/defaults/wallpaper/wallpaper.jpg" /usr/share/nidara/wallpaper.jpg
    fi
    if [ -f "$REPO_DIR/defaults/wallpaper/wallpaper-greeter.jpg" ]; then
        sudo cp "$REPO_DIR/defaults/wallpaper/wallpaper-greeter.jpg" /usr/share/nidara/wallpaper-greeter.jpg
    fi
    sudo rm -f /usr/share/nidara/wallpaper.png
fi

# Shell UI bundle + style
# Migration: drop the pre-rename system tree (ui/ags-v3 → ui/shell, 2026-06)
sudo rm -rf /usr/share/nidara/ui/ags-v3
# The GJS Settings is gone (#1103 8z): its bundle and its runner leave with it.
sudo rm -rf /usr/share/nidara/ui/settings
sudo rm -f /usr/lib/nidara/nidara-settings
# Replaced whole, so a file the export no longer writes does not linger.
sudo rm -rf /usr/share/nidara/settings-data
sudo cp -r "$REPO_DIR/build/settings-data" /usr/share/nidara/settings-data
sudo cp "$REPO_DIR/ui/shell/style.css" /usr/share/nidara/ui/shell/
# Static assets (the icon theme, the brand mark): the repo's assets/ is /usr/share/nidara/assets,
# so a path relative to ui/shell or ui/installer finds them in both (core/Paths.ts).
sudo rm -rf /usr/share/nidara/ui/shell/assets /usr/share/nidara/assets
sudo cp -r "$REPO_DIR/assets" /usr/share/nidara/assets

# The Nidara icon theme (#587) lives inside assets/ — the only copy of those
# drawings. /usr/share/icons/nidara is a symlink to it, so the theme sits where
# themes are found (Settings lists it; theme authors start from it) without a
# second copy that could drift. The migration line drops the old generated
# nidara-symbolic theme, which was that second copy.
sudo rm -rf /usr/share/icons/nidara-symbolic
sudo rm -rf /usr/share/icons/nidara
sudo ln -s /usr/share/nidara/assets/icons/nidara /usr/share/icons/nidara

# The kit's compiled sheet, where every app that wears the kit finds it when it
# is not running from a checkout. Its own directory, not under nidara/: it is the
# kit package's file (tech-debt #108), and the greeter and lock always read it here.
sudo install -Dm644 "$REPO_DIR/ui/lib/nidara-kit/kit.css" /usr/share/nidara-kit/kit.css
# ...and its modules, which the greeter and lock (and the shell outside dev mode)
# import at runtime. Replaced whole: chunk names are content hashes, so copying
# over the old directory would keep chunks nothing imports any more.
sudo rm -rf /usr/share/nidara-kit/js
sudo cp -r "$REPO_DIR/ui/lib/nidara-kit/build/js" /usr/share/nidara-kit/js
# The rest of what the `nidara-kit` package ships (#108 phase 4): the API version
# and the sources an app outside this repo typechecks against. Same layout as the
# package's, so an app author's tsconfig works on either kind of install.
sudo install -Dm644 "$REPO_DIR/ui/lib/nidara-kit/package.json" /usr/share/nidara-kit/package.json
sudo rm -rf /usr/share/nidara-kit/src
(cd "$REPO_DIR/ui/lib/nidara-kit" && find . -name '*.ts' -not -path './build/*' -print0 |
    sudo xargs -0 -I{} install -Dm644 {} /usr/share/nidara-kit/src/{})
sudo chmod -R a+rX /usr/share/nidara-kit

# The TS greeter is gone (#1195 step 4): the login screen is nidara-lock on Hyalo.
sudo rm -rf /usr/share/nidara/ui/greeter /usr/bin/nidara-greeter /usr/bin/nidara-greeter-session

# Nidara installs NO GTK theme (commandment 11, tech-debt #107). Our processes ask
# for `Empty`, which GTK resolves out of its own gresource — see ui/lib/nidara-kit/platform/gtk-theme.ts
# for why a theme of ours on disk was worse than none. These two are the artefacts
# that used to be installed here; remove them so a machine upgraded from an older
# checkout stops offering them in every theme chooser on the system.
sudo rm -rf /usr/share/themes/nidara
sudo rm -rf /usr/share/themes/crystal-shell

# The TS lock screen is gone (#1195): the Rust client is installed with the toolkit below.
sudo rm -rf /usr/share/nidara/ui/lockscreen

# Session wrapper scripts
sudo cp "$REPO_DIR/bin/nidara-lock"      /usr/bin/nidara-lock
sudo install -Dm755 "$REPO_DIR/bin/nidara-display-brightness" /usr/bin/nidara-display-brightness
sudo cp "$REPO_DIR/bin/nidara-power-key" /usr/bin/nidara-power-key
sudo cp "$REPO_DIR/bin/nidara-kbd-light" /usr/bin/nidara-kbd-light
sudo cp "$REPO_DIR/bin/nidara-media-key" /usr/bin/nidara-media-key
sudo cp "$REPO_DIR/bin/nidara-game-mode" /usr/bin/nidara-game-mode
sudo cp "$REPO_DIR/bin/nidara-doctor" /usr/bin/nidara-doctor
sudo cp "$REPO_DIR/bin/nidara-portal"    /usr/bin/nidara-portal
sudo cp "$REPO_DIR/bin/nidara-share-chooser" /usr/bin/nidara-share-chooser
sudo cp "$REPO_DIR/bin/nidara-mcp" /usr/bin/nidara-mcp
sudo cp "$REPO_DIR/bin/nidara-agent" /usr/bin/nidara-agent
sudo cp "$REPO_DIR/bin/nidara-a11y"      /usr/bin/nidara-a11y
sudo cp "$REPO_DIR/bin/nidara-act"       /usr/bin/nidara-act
sudo cp "$REPO_DIR/bin/nidara-type"      /usr/bin/nidara-type
sudo cp "$REPO_DIR/bin/nidara-click"     /usr/bin/nidara-click
sudo cp "$REPO_DIR/bin/nidara-wm"        /usr/bin/nidara-wm
sudo cp "$REPO_DIR/bin/nidara-hook"      /usr/bin/nidara-hook
sudo cp "$REPO_DIR/bin/nidara-update" /usr/bin/nidara-update
sudo cp "$REPO_DIR/bin/nidara-setup" /usr/bin/nidara-setup
sudo cp "$REPO_DIR/bin/nidara-migrate" /usr/bin/nidara-migrate
sudo cp "$REPO_DIR/bin/nidara-language" /usr/bin/nidara-language
# The migration units, at the same path the package ships them to, so
# nidara-migrate reads ONE location in both modes.
sudo rm -rf /usr/share/nidara/migrations
sudo mkdir -p /usr/share/nidara/migrations
sudo cp "$REPO_DIR"/migrations/*.sh /usr/share/nidara/migrations/
sudo chmod +x /usr/bin/nidara-lock /usr/bin/nidara-game-mode /usr/bin/nidara-doctor /usr/bin/nidara-portal /usr/bin/nidara-share-chooser /usr/bin/nidara-mcp /usr/bin/nidara-agent /usr/bin/nidara-a11y /usr/bin/nidara-act /usr/bin/nidara-type /usr/bin/nidara-click /usr/bin/nidara-wm /usr/bin/nidara-hook /usr/bin/nidara-update /usr/bin/nidara-setup /usr/bin/nidara-migrate /usr/bin/nidara-language

# The private runners embed libgjs and keep each program's executable identity
# (lib/nidara-host/hosts). The installer's belongs to its own package, not here.
HOST_BUILD="$(mktemp -d)"
"$REPO_DIR/lib/nidara-host/build.sh" "$HOST_BUILD"
for host in "$HOST_BUILD"/nidara-*; do
    [ "${host##*/}" = nidara-installer ] && continue
    # Settings is the native application since #1103 8z.
    [ "${host##*/}" = nidara-settings ] && continue
    sudo install -Dm755 "$host" "/usr/lib/nidara/${host##*/}"
done
rm -rf "$HOST_BUILD"

# The native nidara-ipc client is built with sessiond below. Its default TS
# Request(as) compatibility route stays unchanged; Rust sessions opt in explicitly.

# Compile the synthetic-pointer backend (nidara-input): a tiny zwlr_virtual_pointer_v1
# Wayland client. wayland-scanner generates the protocol glue from wlr-protocols, then cc
# links it against libwayland-client. No new build system — the toolchain is already a dep.
VP_XML=/usr/share/wlr-protocols/unstable/wlr-virtual-pointer-unstable-v1.xml
VP_BUILD="$(mktemp -d)"
wayland-scanner client-header "$VP_XML" "$VP_BUILD/wlr-virtual-pointer-unstable-v1-client-protocol.h"
wayland-scanner private-code  "$VP_XML" "$VP_BUILD/wlr-virtual-pointer-unstable-v1-protocol.c"
cc -O2 "$REPO_DIR/bin/nidara-input.c" "$VP_BUILD/wlr-virtual-pointer-unstable-v1-protocol.c" \
    -I"$VP_BUILD" $(pkg-config --cflags --libs wayland-client) -o "$VP_BUILD/nidara-input"
sudo install -m755 "$VP_BUILD/nidara-input" /usr/bin/nidara-input
rm -rf "$VP_BUILD"

# libnidara-wl: the Wayland shim GJS cannot do without (window capture for real
# thumbnails, hyprland-surface set_visible_region for the layer-blur cost, and
# hyprland-focus-grab-v1 — which is MANDATORY since 2026-08-05, not an
# enhancement: the full-screen catcher buttons that used to fake "click outside
# closes" are gone, so without this library nothing dismisses. Hence the symbol
# check after the install: a tree that builds an older shim must fail HERE, not
# with a silent desktop.) Built
# the same way as nidara-input — no build system, just cc + wayland-scanner —
# plus g-ir-scanner so `import NidaraWl from "gi://NidaraWl"` resolves.
#
# The typelib goes to the DEFAULT girepository path, so nothing has to set
# GI_TYPELIB_PATH: the shell, the greeter and the lockscreen all find it.
WL_BUILD="$(mktemp -d)"
"$REPO_DIR/lib/nidara-wl/build.sh" "$WL_BUILD" >/dev/null
sudo install -Dm755 "$WL_BUILD/libnidara-wl.so.0.0.0" /usr/lib/libnidara-wl.so.0.0.0
sudo ln -sf libnidara-wl.so.0.0.0 /usr/lib/libnidara-wl.so.0
sudo ln -sf libnidara-wl.so.0    /usr/lib/libnidara-wl.so
sudo install -Dm644 "$WL_BUILD/NidaraWl-1.0.typelib" \
    /usr/lib/girepository-1.0/NidaraWl-1.0.typelib
sudo install -Dm644 "$WL_BUILD/NidaraWl-1.0.gir" \
    /usr/share/gir-1.0/NidaraWl-1.0.gir
sudo ldconfig
# The shim and the shell ship together but are separate artefacts, so "built from
# an older tree" is a real state. Assert the API the shell now REQUIRES.
if ! grep -q "focus_grab_acquire" "$WL_BUILD/NidaraWl-1.0.gir"; then
    echo "FATAL: libnidara-wl built without focus_grab_* — outside-click dismissal would be dead." >&2
    exit 1
fi
rm -rf "$WL_BUILD"

# libnidara-auth: PAM authentication for the lockscreen
AUTH_BUILD="$(mktemp -d)"
"$REPO_DIR/lib/nidara-auth/build.sh" "$AUTH_BUILD" >/dev/null
sudo install -Dm755 "$AUTH_BUILD/libnidara-auth.so.0.0.0" /usr/lib/libnidara-auth.so.0.0.0
sudo ln -sf libnidara-auth.so.0.0.0 /usr/lib/libnidara-auth.so.0
sudo ln -sf libnidara-auth.so.0    /usr/lib/libnidara-auth.so
sudo install -Dm644 "$AUTH_BUILD/NidaraAuth-1.0.typelib" \
    /usr/lib/girepository-1.0/NidaraAuth-1.0.typelib
sudo install -Dm644 "$AUTH_BUILD/NidaraAuth-1.0.gir" \
    /usr/share/gir-1.0/NidaraAuth-1.0.gir
# ⚠️ NEVER clobber an existing one. This file is in the package's `backup=()`
# precisely because it is where someone adds fprintd or a hardware key to the
# unlock stack — a promise the pacman path keeps and this one used to break on
# every re-run. Same three cases pacman has: absent → install; identical →
# nothing; changed → keep theirs, drop ours beside it, say so.
if [ ! -f /etc/pam.d/nidara-lock ]; then
    sudo install -Dm644 "$REPO_DIR/config/pam/nidara-lock" /etc/pam.d/nidara-lock
elif ! cmp -s "$REPO_DIR/config/pam/nidara-lock" /etc/pam.d/nidara-lock; then
    sudo install -Dm644 "$REPO_DIR/config/pam/nidara-lock" /etc/pam.d/nidara-lock.new
    echo "  [WARN] /etc/pam.d/nidara-lock differs from the shipped version and was KEPT."
    echo "         The new one is at /etc/pam.d/nidara-lock.new — diff them if unlocking misbehaves."
fi
sudo ldconfig
rm -rf "$AUTH_BUILD"

# The session daemon is always compiled, including --dev: it is a separate
# service and UI reloads do not rebuild or restart it (restart_session_services, at
# the end, does).
echo "  Building nidara-sessiond..."
(cd "$REPO_DIR/session" && run_user env CARGO_TARGET_DIR=target RUSTUP_TOOLCHAIN=stable cargo build --release --locked --workspace --features audio-native)
sudo install -Dm644 "$REPO_DIR/config/polkit/org.nidara.ai.policy" /usr/share/polkit-1/actions/org.nidara.ai.policy
sudo install -Dm755 "$REPO_DIR/session/target/release/nidara-sessiond" /usr/bin/nidara-sessiond
sudo install -Dm755 "$REPO_DIR/session/target/release/nidara-ipc" /usr/bin/nidara-ipc
# Register only this user's exact development executables, after an explicit dev
# install/update. The helper atomically writes a root-owned 0644 access.d file;
# package installations do not ship developer grants. No trust from .dev/env alone.
if [ "$MODE" = "dev" ] || [ "$MODE" = "update-apply" ]; then
    sudo /usr/bin/python3 "$REPO_DIR/scripts/dev/register-ipc-access.py" \
        --repo "$REPO_DIR" --uid "$(id -u "$REAL_USER")"
fi
# Settings, About, the Super+P selector, the Rust shell and the kit gallery.
echo "  Building Settings, About, nidara-display-selector, the Rust shell and the kit gallery..."
(cd "$REPO_DIR/toolkit" && run_user env CARGO_TARGET_DIR=target RUSTUP_TOOLCHAIN=stable cargo build --release --locked -p nidara-settings --bin nidara-settings-view --bin nidara-display-selector --bin nidara-about -p nidara-shell --bin nidara-shell -p nk-gallery --bin nidara-kit-gallery -p nidara-file-chooser --bin nidara-file-chooser -p nidara-lock --bin nidara-lock)
# At the one path Config1 trusts as Settings (nidara-access): the command itself, and what
# D-Bus activation of org.nidara.Settings starts. It used to sit behind a launcher script, at
# /usr/lib/nidara/nidara-settings-native; that copy goes.
sudo install -Dm755 "$REPO_DIR/toolkit/target/release/nidara-settings-view" /usr/bin/nidara-settings
sudo rm -f /usr/lib/nidara/nidara-settings-native
sudo install -Dm644 "$REPO_DIR/config/dbus/org.nidara.Settings.service" /usr/share/dbus-1/services/org.nidara.Settings.service
sudo install -Dm755 "$REPO_DIR/toolkit/target/release/nidara-display-selector" /usr/bin/nidara-display-selector
sudo install -Dm755 "$REPO_DIR/toolkit/target/release/nidara-about" /usr/bin/nidara-about
sudo install -Dm755 "$REPO_DIR/toolkit/target/release/nidara-shell" /usr/bin/nidara-shell
# The kit's gallery (#1079), an application Apps lists like any other.
sudo install -Dm755 "$REPO_DIR/toolkit/target/release/nidara-file-chooser" /usr/lib/nidara/nidara-file-chooser
sudo install -Dm755 "$REPO_DIR/toolkit/target/release/nidara-lock" /usr/lib/nidara/nidara-lock
sudo install -Dm755 "$REPO_DIR/toolkit/target/release/nidara-kit-gallery" /usr/bin/nidara-kit-gallery
sudo install -Dm644 "$REPO_DIR/toolkit/gallery/nidara-kit-gallery.desktop" /usr/share/applications/nidara-kit-gallery.desktop
# Hyalo, the session it runs, and the login (#1195 step 4): the files the package ships,
# from this checkout. What hyalo/scripts/install-preview.sh used to install by hand, plus
# the login manager, which is the display manager nidara-setup turns on below.
echo "  Building Hyalo..."
(cd "$REPO_DIR/hyalo" && run_user env CARGO_TARGET_DIR=target RUSTUP_TOOLCHAIN=stable cargo build --release --locked)
sudo install -Dm755 "$REPO_DIR/hyalo/target/release/nidara-hyalo" /usr/bin/nidara-hyalo
sudo install -Dm755 "$REPO_DIR/bin/nidara-hyalo-session" /usr/bin/nidara-hyalo-session
sudo install -Dm755 "$REPO_DIR/hyalo/session/start-shell" /usr/lib/nidara-hyalo/start-shell
sudo install -Dm644 "$REPO_DIR/config/hyalo/hyalo.toml" /usr/share/nidara/hyalo/hyalo.toml
sudo install -Dm644 "$REPO_DIR/config/wayland-sessions/nidara-hyalo.desktop" /usr/share/wayland-sessions/nidara-hyalo.desktop
sudo install -Dm755 "$REPO_DIR/session/target/release/nidara-login" /usr/lib/nidara/nidara-login
sudo install -Dm644 "$REPO_DIR/session/login/nidara-login.service" /usr/lib/systemd/system/nidara-login.service
sudo install -Dm644 "$REPO_DIR/session/login/org.nidara.Login.conf" /usr/share/dbus-1/system.d/org.nidara.Login.conf
sudo install -Dm644 "$REPO_DIR/session/login/nidara-login.sysusers" /usr/lib/sysusers.d/nidara-login.conf
sudo install -Dm644 "$REPO_DIR/session/login/nidara-login.tmpfiles" /usr/lib/tmpfiles.d/nidara-login.conf
# The PAM files: kept when edited here, as pacman's backup= would.
for p in nidara-login nidara-greeter nidara-autologin; do
    if [ ! -f "/etc/pam.d/$p" ]; then
        sudo install -Dm644 "$REPO_DIR/config/pam/$p" "/etc/pam.d/$p"
    elif ! cmp -s "$REPO_DIR/config/pam/$p" "/etc/pam.d/$p"; then
        sudo install -Dm644 "$REPO_DIR/config/pam/$p" "/etc/pam.d/$p.new"
        echo "  [WARN] /etc/pam.d/$p differs from the shipped version and was KEPT (new one: $p.new)."
    fi
done
sudo systemctl daemon-reload
sudo install -Dm644 "$REPO_DIR/config/wireplumber/nidara-audio.lua" /usr/share/wireplumber/scripts/nidara/audio.lua
sudo install -Dm644 "$REPO_DIR/config/wireplumber/60-nidara-audio.conf" /usr/share/wireplumber/wireplumber.conf.d/60-nidara-audio.conf

# systemd user units — the session daemon and the shell, which respawns on crash instead
# of leaving a bare compositor. Started by Hyalo's autostart (start-shell), never enabled.
sudo mkdir -p /usr/lib/systemd/user
sudo cp "$REPO_DIR/bin/nidara-sessiond.service" /usr/lib/systemd/user/nidara-sessiond.service
sudo cp "$REPO_DIR/bin/nidara-shell.service" /usr/lib/systemd/user/nidara-shell.service
# Units by former names, left by an earlier install.sh copy (a package removes its own):
# the shell's name until 0.14, and the native dock's own process before it joined the shell.
for old_unit in nidara-rust-shell.service nidara-dock.service; do
    f="/usr/lib/systemd/user/$old_unit"
    if [ -e "$f" ] && ! pacman -Qqo "$f" >/dev/null 2>&1; then
        sudo rm -f "$f"
    fi
done
# Only OPP asks our agent before receiving EACH file; FTP/PCSuite bypass it.
sudo install -Dm644 "$REPO_DIR/config/bluetooth/obex-opp-only.conf" \
    /usr/lib/systemd/user/obex.service.d/50-nidara-opp-only.conf

# uwsm env fragment: a system-wide $BROWSER must not contradict Settings → Default
# Apps. Shared file (config/uwsm/), also shipped by the pacman package.
sudo install -Dm644 "$REPO_DIR/config/uwsm/nidara-browser" /usr/share/uwsm/env-nidara-hyalo.d/nidara-browser
# Default terminal for Terminal=true entries (config/xdg-terminal-exec/, also shipped by
# the pacman package): a system default, so a user's own xdg-terminals.list still wins.
sudo install -Dm644 "$REPO_DIR/config/xdg-terminal-exec/Nidara-xdg-terminals.list" \
    /usr/share/xdg-terminal-exec/Nidara-xdg-terminals.list
# Default apps in the Nidara session (config/mimeapps/, also shipped by the pacman
# package): a system default, so a user's own mimeapps.list still wins.
sudo install -Dm644 "$REPO_DIR/config/mimeapps/nidara-mimeapps.list" \
    /usr/share/applications/nidara-mimeapps.list

# Application entries
sudo mkdir -p /usr/share/applications
sudo cp "$REPO_DIR/config/applications/"*.desktop /usr/share/applications/
sudo update-desktop-database /usr/share/applications/ 2>/dev/null || true

# XDG portals
# - nidara.portal declares Nidara's own Settings backend (nidara-portal
#   daemon, D-Bus-activated): serves org.freedesktop.appearance accent-color so
#   libadwaita/GNOME apps follow the Nidara accent. The Settings
#   portal AGGREGATES backends (verified in x-d-p 1.20 src/settings.c): nidara
#   serves the whole org.freedesktop.appearance namespace plus org.nidara.appearance
#   (the appearance contract, architecture.md); gtk keeps serving
#   org.gnome.desktop.interface (fonts, icons, cursor).
# - Config goes in /etc/xdg-desktop-portal/nidara-portals.conf (matched via
#   XDG_CURRENT_DESKTOP=Nidara; /etc outranks /usr/share). NOTE: the
#   portals/ subdir is for .portal files ONLY — a .conf there is dead (we
#   shipped one there by mistake once; remove it on upgrade).
# (Shared files: config/portal/, also shipped by the nidara pacman package —
# keep ONE source, don't reintroduce heredocs here.)
sudo mkdir -p /usr/share/xdg-desktop-portal/portals /usr/share/dbus-1/services /etc/xdg-desktop-portal
sudo rm -f /usr/share/xdg-desktop-portal/portals/nidara.conf  # misplaced legacy
sudo cp "$REPO_DIR/config/portal/nidara.portal" /usr/share/xdg-desktop-portal/portals/nidara.portal
sudo cp "$REPO_DIR/config/portal/org.freedesktop.impl.portal.desktop.nidara.service" /usr/share/dbus-1/services/org.freedesktop.impl.portal.desktop.nidara.service
# The Nidara session (Hyalo, XDG_CURRENT_DESKTOP=Nidara) reads nidara-portals.conf; its
# screen sharing is xdg-desktop-portal-wlr with Nidara's picker (bin/nidara-share-chooser).
sudo cp "$REPO_DIR/config/portal/nidara-portals.conf" /etc/xdg-desktop-portal/nidara-portals.conf
sudo install -Dm644 "$REPO_DIR/config/portal/xdpw-nidara.conf" /etc/xdg/xdg-desktop-portal-wlr/Nidara
# System dconf defaults (icon theme, accent, colour scheme) — the same two files the
# package installs, from the same generator, so a --dev machine is not the one place
# where a new account starts on Adwaita and nidara-setup warns on every run.
# /etc/dconf/profile/user is ours outright (no package owns it; see its header).
sudo install -Dm644 "$REPO_DIR/config/dconf/profile-user" /etc/dconf/profile/user
"$REPO_DIR/scripts/gen-dconf-defaults.sh" "$REPO_DIR/defaults/appearance.json" \
    | sudo install -Dm644 /dev/stdin /etc/dconf/db/local.d/00-nidara-appearance
sudo dconf update

# The desktop's settings schemas (#573). Same path as the package in BOTH modes:
# a copy in ~/.local/share/glib-2.0/schemas would SHADOW the system one (measured
# 2026-09-14), and outlive the dev checkout that put it there. Re-run this after
# editing config/gsettings/ — the shell reads the COMPILED schema, not the XML.
sudo install -Dm644 -t /usr/share/glib-2.0/schemas "$REPO_DIR"/config/gsettings/*.gschema.xml
sudo glib-compile-schemas /usr/share/glib-2.0/schemas
# Only now restart the portals: restarting xdg-desktop-portal re-activates nidara-portal at
# once, and one started before the schemas are compiled serves the OLD schema until it dies
# (it is D-Bus activated, so it outlives a session restart — seen live 2026-10-19).
pkill -f nidara-portal 2>/dev/null || true
systemctl --user restart xdg-desktop-portal 2>/dev/null || true

# fontconfig: per-language CJK variant. Arch's noto-fonts-cjk ships no
# fontconfig rules and fontconfig's own 65-nonlatin.conf hardcodes the KR face,
# so zh/ja sessions render their Han characters with Korean stroke forms.
# The rules prepend the regional face by text language; the 65-0- filename MUST
# sort before 65-nonlatin.conf (see the file's header comment). (Shared file:
# config/fontconfig/, also shipped by the nidara pacman package — keep ONE source.)
sudo mkdir -p /usr/share/fontconfig/conf.avail /etc/fonts/conf.d
sudo cp "$REPO_DIR/config/fontconfig/65-0-nidara-noto-cjk.conf" /usr/share/fontconfig/conf.avail/65-0-nidara-noto-cjk.conf
sudo ln -sf /usr/share/fontconfig/conf.avail/65-0-nidara-noto-cjk.conf /etc/fonts/conf.d/65-0-nidara-noto-cjk.conf

# The pacman list fingerprint — --update compares it to decide whether
# phase 1 (package sync) can be skipped.
printf '%s\n' "$DEPS_LIST_SHA" | sudo tee "$PACMAN_SHA_FILE" > /dev/null

# ─────────────────────────────────────────────────────────────────────────────
# 5. First-time setup — install-mode markers here; everything else is delegated
#    to nidara-setup (ONE implementation, shared with the pacman-package path).
# ─────────────────────────────────────────────────────────────────────────────
echo "[5/5] Initializing user configuration..."
mkdir -p "$CONFIG_DIR"
# Own the parent too: under sudo, `mkdir -p` can create ~/.config itself as
# root, which silently breaks the whole session (rationale in bin/nidara-setup).
chown "$REAL_USER:" "${REAL_HOME}/.config" "$CONFIG_DIR"

# Dev mode marker. An update never changes the install's mode: --update-apply
# leaves the marker exactly as it found it.
if [ "$MODE" = "dev" ]; then
    echo "$REPO_DIR" > "$CONFIG_DIR/.dev"
    chown "$REAL_USER:" "$CONFIG_DIR/.dev"
    echo "  [Dev] Settings will run from: $REPO_DIR"
fi

# ── Source registration ──────────────────────────────────────────────
# A dev install registers its own clone: that is the path `nidara-update` follows
# to update it. update-apply never re-registers — it runs FROM the clone it is
# updating, and rewriting the marker mid-update could only ever change it to the
# value it already has, or to a wrong one.
if [ "$MODE" = "dev" ]; then
    echo "$REPO_DIR" > "$SOURCE_FILE"
    chown "$REAL_USER:" "$SOURCE_FILE"
fi

# Everything else a first login needs — per-user config seeding, uwsm env +
# NVIDIA autodetect, the login manager (nidara-login), service enablement — lives in
# bin/nidara-setup: ONE idempotent implementation, shared with the package
# path (`pacman -S nidara-desktop && nidara-setup`) and with nidara-update. §6 just
# refreshed /usr/bin/nidara-setup and its /usr/share/nidara payloads, so run
# the installed copy.
bash /usr/bin/nidara-setup

# Restart what is running from the binaries just replaced, in both modes. A service left
# running keeps executing the deleted file: Hyalo then cannot identify it and denies its
# calls ("caller identity unavailable or changed"), and a sessiond fix does not apply
# until a restart nobody remembers to do (seen live 2026-11-12). try-restart touches only
# what is active, so another session's units stay as they are; the shell Requires=
# sessiond and is restarted with it. Greeter and lock pick theirs up on next use.
restart_session_services() {
    local uid units=() active=()
    uid="$(id -u "$REAL_USER")"
    units=(nidara-sessiond.service nidara-shell.service)
    [ -d "/run/user/$uid" ] || return 0
    # A session whose shell still runs as nidara-rust-shell.service (its name until 0.14):
    # that unit's file is gone, so restarting it with sessiond would leave no shell. Start
    # the shell by its name now; its Conflicts= stops the old one.
    if run_user env XDG_RUNTIME_DIR="/run/user/$uid" \
        systemctl --user is-active --quiet nidara-rust-shell.service 2>/dev/null; then
        run_user env XDG_RUNTIME_DIR="/run/user/$uid" systemctl --user daemon-reload || true
        if run_user env XDG_RUNTIME_DIR="/run/user/$uid" \
            systemctl --user start nidara-shell.service; then
            echo "  The shell now runs as nidara-shell.service."
        else
            echo "  [WARN] Could not start nidara-shell.service; log out and back in."
        fi
    fi
    for u in "${units[@]}"; do
        if run_user env XDG_RUNTIME_DIR="/run/user/$uid" \
            systemctl --user is-active --quiet "$u" 2>/dev/null; then
            active+=("$u")
        fi
    done
    [ "${#active[@]}" -gt 0 ] || return 0
    if run_user env XDG_RUNTIME_DIR="/run/user/$uid" \
        systemctl --user try-restart "${active[@]}"; then
        echo "  Restarted: ${active[*]}"
    else
        echo "  [WARN] Could not restart ${active[*]}; run:"
        echo "         systemctl --user restart ${active[*]}"
    fi
}

echo ""
restart_session_services
if [ "$MODE" = "update-apply" ]; then
    NEW_VERSION="$(cat "$REPO_DIR/VERSION" 2>/dev/null || echo "?")"
    if [ "$OLD_VERSION" = "$NEW_VERSION" ]; then
        echo "  ✓ Update complete (version $NEW_VERSION)"
    else
        echo "  ✓ Update complete: $OLD_VERSION → $NEW_VERSION"
    fi
else
    echo "  ✓ Dev install complete"
    echo "  Settings will run from source at $REPO_DIR"
    echo "  Select 'Nidara' at the login screen; update later with: nidara-update"
    echo ""
    # Leaving dev mode is no longer "run this script the other way" — this script
    # has no other way since 2026-09-02. It is: drop the marker, then install the
    # package, which then owns the files this dev install copied into /usr.
    echo "  To go back to a packaged install: rm $CONFIG_DIR/.dev, then"
    echo "  'sudo pacman -Syu nidara-desktop && nidara-setup' (see the README)."
fi
echo ""
