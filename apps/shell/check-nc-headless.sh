#!/bin/bash
# SPDX-License-Identifier: GPL-3.0-or-later
set -euo pipefail
export NK_HARNESS_CHECK="../../apps/shell/nc_check.py"
exec "$(dirname "$0")/check-notifications-headless.sh"
