#!/usr/bin/env bash
# SPDX-License-Identifier: GPL-3.0-or-later
# Local test package only. No installation, root, signing or publication.
set -euo pipefail
root=$(cd "$(dirname "$0")/../.." && pwd)
[[ $EUID != 0 && $# == 1 ]] || { echo "usage: $0 NEW_OUTPUT_DIRECTORY" >&2; exit 1; }
mkdir -- "$1"
out=$(realpath "$1")
cd "$root/toolkit"
mkdir -p "$root/toolkit/target"
work=$(mktemp -d "$root/toolkit/target/pkg-qemu.XXXXXXXX")
trap 'rm -rf -- "$work"' EXIT
export CARGO_BUILD_JOBS=2 CARGO_PROFILE_RELEASE_DEBUG=0
cargo build --release --locked -p nidara-installer --features qemu-offline
strip -o "$work/nidara-installer" target/release/nidara-installer
# Restore the developer artifact to the preview-only build.
cargo build --release --locked -p nidara-installer
sed 's/^Exec=nidara-installer$/Exec=nidara-installer --qemu-offline/' \
  "$root/packaging/nidara-installer/nidara-installer.desktop" > "$work/installer.desktop"
cd "$work"
printf 'pkgver=%s\npkgrel=1.%s\n' "$(cat "$root/VERSION")" "$(date +%s)" > PKGBUILD
cat >> PKGBUILD <<'PKG'
pkgname=nidara-installer
pkgdesc='Nidara offline installer for a disposable QEMU guest'
arch=(x86_64)
license=(GPL-3.0-or-later)
depends=(nidara-desktop archinstall libxcrypt pciutils util-linux sudo python)
options=(!strip !debug)
package() {
    install -Dm755 "$startdir/nidara-installer" "$pkgdir/usr/bin/nidara-installer"
    install -Dm644 "$startdir/installer.desktop" "$pkgdir/usr/share/applications/nidara-installer.desktop"
    install -d "$pkgdir/usr/share/nidara-installer"
    sha256sum "$pkgdir/usr/bin/nidara-installer" | cut -d' ' -f1 > "$pkgdir/usr/share/nidara-installer/qemu-v1.sha256"
}
PKG
PKGDEST="$out" makepkg --nodeps --nosign --noconfirm
