#!/bin/bash
# Opens the installer's preview from this checkout. It never touches a disk: only a build made
# for the ISO can install (apps/installer/src/backend.rs).
#   scripts/dev/preview-installer.sh [disks]   how many sample disks, 8 (every case) by default
set -euo pipefail
root=$(cd "$(dirname "$0")/../.." && pwd)
target=${CARGO_TARGET_DIR:-$root/toolkit/target}
export NK_SETTINGS_DATA=${NK_SETTINGS_DATA:-$root/build/settings-data}
export NIDARA_INSTALLER_DISKS=${1:-8}
exec "$target/release/nidara-installer"
