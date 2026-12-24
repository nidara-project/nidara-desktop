#!/bin/bash
# SPDX-License-Identifier: GPL-3.0-or-later
# A translucent window minimized into the real dock and brought back, in a private nested Hyalo
# (minimize_check.py). Not a CI job. Pictures and logs land in $NK_HARNESS_LOG.
export NK_HARNESS_CHECK=../../apps/shell/minimize_check.py
exec "$(dirname "$0")/check-switcher-headless.sh"
