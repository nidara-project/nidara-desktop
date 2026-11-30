<!-- SPDX-License-Identifier: GPL-3.0-or-later -->
# Real input methods on the new Settings fields

`nk-settings-ime-check.py` drives the kit's `SearchEntry` in an `AppWindow`
and the search field built by `FontDialog`, the components used by Settings.
The font mode opens the kit's dialog as the process's sole toplevel so the
checker can resolve its candidate geometry by PID. The dialog uses the same
draft, system-font catalogue, filter and editor as the app-modal picker.
The probe covers real Wayland input on these fields. Config1 and the installed
Settings session are outside its scope.

Rows: Mozc, Pinyin and Hangul, at 1 and 1.25, on both search and font search.
Each checks real preedit, committed text, cancellation retaining the preceding
query, and the cursor rectangle against classicui candidate pixels. Hangul's
candidate row opens its real Hanja list with F9; ordinary Hangul composition has
no candidate list. Candidate placement uses the shared phase-0 pixel oracle.

The private classicui theme uses `#d1ffd9` for its panel background and blue for
its selection (`nk-real-common.CANDIDATE_BACKGROUND`). The oracle requires both
colours in one connected component and measures the whole pane, excluding the
caret. A client accent alone, missing theme or ambiguous panes fails setup. It
never chooses the component nearest the expected caret or trims the box to it.
The probe uses Nidara's orange accent so the focused field's outline cannot
join the blue candidate selection in the pixel oracle.
The former white flood also accepted the light Settings background (250/250/250)
and swallowed the entire window, causing #958's false candidate-placement failure.
No production theme, client geometry or placement tolerance changes with this fix.

Run `python scripts/ci/nk-ime-pixels-test.py` for offline colour/extent regressions:
light client plus an earlier accent, full-pane bounds at multiple scales,
displaced panes, missing background/selection, and ambiguity. Real-engine cursor
faults still have to fail the ordinary placement predicate.

The default-off `nk-view/ime-gates` feature lets the probe observe the focused
editor at the normal AppWindow dispatch and text-input cursor boundaries.
The executable owns the fault flags and the `IME_STATE` log. It reports the
editor's unmodified rectangle even when transmitting the displaced rectangle.

Each row has a separate applied fault: ignore preedit, drop commit, retain
composition across cancellation, or displace only the transmitted cursor by 80
logical pixels. A control passes only when its own ordinary predicate fails and
the actual branch reports it applied. Process exits, missing panes, setup errors
and deadlines fail the run. All 48 baseline and 48 control target rows must pass;
controls also rerun their prerequisite assertions. Missing required rows prevent
`complete_matrix`.

The fresh fcitx5 profile/theme/startup is shared with phase 0 through
`nk-real-common.start_ime`. The probe starts reporting `catalogue_ready` after
the field exists and the first IME batch arrives. Mapping can precede the
engine's keyboard grab on a cold compositor. Snapshot barriers wait for
received IME batches and a fresh idle after seat dispatch. Clipboard seeds
require a new offer with exact bytes. The checker drives the Wayland seat
and clipboard.

CI builds and runs the new binary only when `HYALO_ANIMATION_CHECKS=true`, which
ci.yml already sets only on schedule/workflow_dispatch. This gate has no PR
baseline or control cost. It adds no workflow step. Artifacts include the
assertion table, both wire logs, state snapshots and candidate screenshots under
`hyalo-out/toolkit-settings-ime`. Existing phase-0 rows retain their scope policy.

Local disposable container, using the #945 runner (also present on main):

```
scripts/dev/real-gates.sh settings-ime
```

It uses the same cage → nested Hyalo and portal fixture as the widgets checks,
on a private bus/runtime; neither the live compositor nor the host input method
is used. `REAL_GATES_CONTROLS=0` is diagnostic only; it cannot claim the complete
matrix. This headless run is not the live D7 oracle or the owner's acceptance.

Hangul commits its preedit then forwards Escape. The retained editor consumes
that Escape at the one-shot finished-composition boundary, preserving the
committed query. A subsequent Escape can clear the query. In the dialog, the
focused field handles composition before the dialog handles responses.
