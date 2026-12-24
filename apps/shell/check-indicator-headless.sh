#!/bin/bash
# SPDX-License-Identifier: GPL-3.0-or-later
# Private exercise of the momentary indicator (indicator.rs), or of choosing what a screenshot
# takes (area.rs, capture.rs): `area`, or `windows` for the screen, a window and the
# Control Center's way there.
set -euo pipefail
repo=$(cd "$(dirname "$0")/../.." && pwd)
export NK_WALK=${1:-indicator}
export NK_HARNESS_CHECK="../../apps/shell/indicator_check.py"
export NK_HARNESS_LOG=${NK_HARNESS_LOG:-$repo/toolkit/target/$NK_WALK-evidence-$(date +%s)}
# A sound of its own, in a file of the private run: never the machine's.
tools=$NK_HARNESS_LOG/tools
mkdir -p "$tools"
cat > "$tools/wpctl" <<'WPCTL'
#!/usr/bin/env python3
import os, sys
path = os.path.join(os.environ['NK_HARNESS_RUN'], 'volume')
level, muted = open(path).read().split() if os.path.exists(path) else ('0.50', '1')
level, args = float(level), sys.argv[1:]
if args[0] == 'set-mute':
    muted = {'toggle': '0' if muted == '1' else '1'}.get(args[-1], args[-1])
elif args[0] == 'set-volume':
    step = float(args[-1][:-2]) / 100
    level = max(0, min(1, level + (step if args[-1].endswith('+') else -step)))
else:
    print(f'Volume: {level:.2f}' + (' [MUTED]' if muted == '1' else ''))
open(path, 'w').write(f'{level:.2f} {muted}')
WPCTL
chmod +x "$tools/wpctl"
export PATH="$tools:$repo/bin:$PATH"
exec "$(dirname "$0")/check-switcher-headless.sh"
