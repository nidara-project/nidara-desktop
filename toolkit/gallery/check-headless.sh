#!/bin/bash
# SPDX-License-Identifier: LGPL-3.0-or-later
# The gallery's check (VIEW.md §13.3) on the shared private harness (toolkit/harness/): a headless cage,
# a nested Hyalo, a private bus with a portal fixture, no live session touched.
set -euo pipefail
repo=$(cd "$(dirname "$0")/../.." && pwd)
export NK_HARNESS_BIN=${NK_HARNESS_BIN:-$repo/toolkit/target/debug/nidara-kit-gallery}
export NK_HARNESS_CHECK=nk-gallery-check.py
export NK_HARNESS_LOG=${NK_HARNESS_LOG:-$repo/toolkit/target/gallery-evidence}
exec "$repo/toolkit/harness/check-headless.sh" "$@"
