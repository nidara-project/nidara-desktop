#!/usr/bin/env bash
# SPDX-License-Identifier: GPL-3.0-or-later
# build-installer-pkg.sh: the `nidara-installer` package from THIS tree, for a test ISO.
#
#     scripts/dev/build-installer-pkg.sh [-o NEW_OUTPUT_DIRECTORY]      # default: out-pkg
#     sudo ./build.sh -O … -L THAT_DIRECTORY                            # from nidara-iso
#
# It packages the same three files as package_nidara-installer() in packaging/nidara/PKGBUILD
# without building the rest of the desktop. It installs nothing: this program erases disks and
# never belongs on a machine somebody uses. Uncommitted changes are included on purpose.
#
# The pkgrel is stamped so the file can never collide, by name or version, with the published
# package in a shared pacman cache.
set -euo pipefail
root=$(cd "$(dirname "$0")/../.." && pwd)
out="$root/out-pkg"
while getopts 'o:h' opt; do
  case "$opt" in
    o) out=$OPTARG ;;
    h) sed -n '3,14p' "$0"; exit 0 ;;
    *) exit 1 ;;
  esac
done
[[ $EUID != 0 ]] || { echo "Run as an ordinary user: makepkg refuses root." >&2; exit 1; }
mkdir -p "$root/toolkit/target"
mkdir -- "$out"   # a new one: an older package beside this one would end up in the ISO too
out=$(realpath "$out")
work=$(mktemp -d "$root/toolkit/target/pkg-installer.XXXXXXXX")
trap 'rm -rf -- "$work"' EXIT
export CARGO_BUILD_JOBS="${CARGO_BUILD_JOBS:-2}"
cd "$root/toolkit"
cargo build --release --locked -p nidara-installer --features live
strip -o "$work/nidara-installer" target/release/nidara-installer
# Leave the preview build in target/, the one a developer runs.
cargo build --release --locked -p nidara-installer
cp "$root/packaging/nidara-installer/nidara-installer.desktop" "$work/"
cd "$work"
printf 'pkgver=%s\npkgrel=1.%s\n' "$(cat "$root/VERSION")" "$(date +%s)" > PKGBUILD
cat >> PKGBUILD <<'PKG'
pkgname=nidara-installer
pkgdesc="Nidara's graphical installer (live medium only, test build)"
arch=(x86_64)
license=(GPL-3.0-or-later)
depends=(nidara-desktop archinstall libxcrypt pciutils util-linux sudo python)
options=(!strip !debug)
package() {
    install -Dm755 "$startdir/nidara-installer" "$pkgdir/usr/bin/nidara-installer"
    install -Dm644 "$startdir/nidara-installer.desktop" "$pkgdir/usr/share/applications/nidara-installer.desktop"
    install -d "$pkgdir/usr/share/nidara-installer"
    sha256sum "$pkgdir/usr/bin/nidara-installer" | cut -d' ' -f1 > "$pkgdir/usr/share/nidara-installer/live.sha256"
}
PKG
PKGDEST="$out" makepkg --nodeps --nosign --noconfirm
