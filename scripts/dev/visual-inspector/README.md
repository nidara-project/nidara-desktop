# Visual inspection of Kit surfaces (#1445)

Run `scripts/dev/inspect-gallery` from the repository root. It uses the
same prerequisites and environment overrides as
`toolkit/gallery/check-headless.sh` (built Gallery and Hyalo, Settings data,
cage, Python with GI and AT-SPI). It takes no window or application arguments.

The command creates a new run under `toolkit/target/visual-inspector/`
(or `NK_HARNESS_LOG`). Open its self-contained `index.html` locally. Pick a
page and scale, switch off overlays to inspect the original pixels, or select
a finding, rectangle or tree entry to see its role, states, actions and both
coordinate systems. Filter the tree by name, role, action or state. The tree
path identifies a node within one sample only. The report UI is in Spanish.

Each page and scale has a `screen.png` and `tree.json`. Geometry uses window
logical units and output-relative physical pixels, with edges rounded
independently. The Hyalo control strip is a separate reference. A missing
match in the client tree does not establish that the compositor lacks
accessibility. Partially visible controls in scrolling content are candidates
for review. Gallery examples can paint focus without holding keyboard focus.

The default run covers synthetic Button, Dropdown and Constraint layout samples in a
disposable Hyalo session with its own bus. Never substitute live windows or
authentication prompts. Capture checks the process, window, focus, output and
scale, then requires two identical frames and matching accessibility data.
A protected field is measured, never read: its place, size and states are kept, its name, actions and children are not asked for, and a later stage refuses any protected node that carries them. The direct AT-SPI walk reads names without calling the text or value interfaces. Under inspection the Kit's paint clock stands still and settling compares geometry, not the commit count, so a spinner settles. An unstable sample fails the run. Findings
are recorded for human review and do not change the process exit status.

## Kit geometry and focus

From the repository root, build the opt-in diagnostic binary and run the inspector:

```sh
cargo build --manifest-path toolkit/Cargo.toml -p nk-gallery --features visual-inspector
scripts/dev/inspect-gallery --kit
```

`NK_HARNESS_SCHEME=light` runs any mode in the light appearance (dark until then).

The feature is off by default. Only the synthetic fixtures emit geometry.
The trace includes stable fixture keys, parent and scroll indices, rectangles,
clips, visibility, focus and outline bounds. Keep keys free of personal data.
No control labels, text payloads or command names are serialized by the Kit.
The log must match the PID, page and commit throughout the stable capture.
In the report, switch sources to compare the Kit with AT-SPI. Only unambiguous
matches within one logical pixel on each coordinate are linked. Treat unmatched
boxes as review candidates. An outline's outer bounds and clipped bounds can
expose a problem even when the accessible control itself is entirely visible.

The Constraint layout fixture adds two steps at each scale. Click the title
toggle, then press Tab. The fixed Focus examples on other pages are excluded
from input-mode checks. To open the keyboard step directly, append
`#page=constraints/keyboard&scale=1.25` to the report URL.

The optional comparison calls the same permission-checked `nidara-a11y`
helper used by `query_app` on the isolated bus. The normal private session
has the gate off. The tool never enables it. A disabled or incomplete response
does not count as missing controls. For an available response only geometry,
roles and action names are retained. The projection is not a trace of an
actual agent conversation.

To add a fixture, use synthetic data, add its page to the allowlists in
`inspector.py` and the Gallery's commit handler, and add positive and negative
examples of each new rule. Run the standalone checks without opening a desktop:

```sh
python3 -B -m unittest discover -s scripts/dev/visual-inspector
```

## Settings and simulated authentication

```sh
cargo build --manifest-path toolkit/Cargo.toml -p nidara-settings --example inspect-surfaces --features visual-inspector
scripts/dev/inspect-gallery --surfaces
```

With a shared Cargo target set `NK_SURFACES_BIN` to its
`debug/examples/inspect-surfaces`. This mode needs Hyalo and the Settings
export but does not launch the Gallery. It checks a separate fixture app ID,
PID, title and page on each capture. It skips the agent projection.

The example uses the Settings page renderer with an in-memory manifest and
Config1 snapshot. It compares the same selection with short and long alternate
options at equal window width. The group growth check only describes the
tested interval. The inset measures text boxes, not the first ink pixel.

The dialog uses the shell's Polkit form and buttons and the Kit parentless
dialog runner. It never constructs a Polkit request, contacts PAM or accepts
credentials. The disabled ordinary entry replaces PasswordEntry. Its height,
focus and styling cannot establish the behavior of a protected field.
A non-square icon allocation warrants a pixel check. A scroll container
alone is not overflow. Compare the content height and viewport in the
initial and compact steps. The action gap is the bottom margin minus the
header's top inset, reported when the bottom margin exceeds twice that inset
plus one logical unit.

At 1×, 1.25× and 2× the harness resizes the window, clicks the toggle
and waits for the fixture to acknowledge activation before capturing the
pointer step, then sends Tab. The controls deliberately discard changes.
Long text also runs in dark mode. Review the initial focus separately,
since the simulated input is disabled. See `#page=auth/resize&scale=1`
or `#page=settings-long&scale=1.25` in the report.

## Reviewing findings across samples

Each run writes a grouped `findings.json` beside its standalone HTML report.
For a combined review of existing private Gallery and surface captures, use
a new directory and the two run directories printed by the harness.

```sh
python3 -B scripts/dev/visual-inspector/review.py --out "$HOME/Nidara/ChatGPT/review-1445" "$GALLERY_RUN" "$SURFACES_RUN"
```

This offline command reads the embedded data from the completed reports.
It does not launch a client, take new screenshots or run the input HTML.
Only use trusted synthetic runs. The importer refuses duplicate page/scale
pairs and protected nodes. It cannot determine what an arbitrary image shows.
The original runs retain the separate PNG and tree files.

Expand **Resumen** to select a finding and an occurrence. Groups use the
fixture family, severity, rule, view and unique Kit key. An ambiguous key or
an unlinked AT-SPI path stays local to the sample. Hyalo controls remain
separate, as one group for the whole run. A control cut at the top or bottom of a
scroll pane that the window shows whole is scrolled out of view and is not
reported; one cut at the side still is. Counts
describe observations, not confirmed defects. The JSON
includes the fragment for each occurrence and omits screenshots, process
IDs and accessible labels.

**Comparar con la referencia** shows the corresponding same-scale capture
on the left. The right pane has the selectable overlay. The window crop
uses a common physical extent to preserve relative sizes. For a unique
key in both views, inspect the change in position and size below the image.
Use **Enlace a esta selección** to revisit the same control and view.
The focus sequence shows the Kit's requested ring, excluding simulated
Gallery states. Disable overlays to check the actual painted pixels.

For #1370, record the command, page, scale, action sequence and observed
geometry. Review these examples before proposing a change.

- In Settings compare the short and long alternate option with the selection
  unchanged. Check readable line width and heading alignment separately.
- In the simulated dialog compare opening, resizing, clicking Details and Tab.
  Initial focus policy, ring color, field shape and desired margins need design
  review. The inactive mock field can change which control receives focus.
- In Constraint layout compare the pointer step with Tab. Inspect the requested
  outline and its clipped area on Reset. Check the original image as well.

Never publish a local report or treat absent agent data as a failed action.

## Virtualized lists and agent coverage

Run `scripts/dev/inspect-gallery --lists` with the ordinary Gallery binary.
Add its run directory to the offline review command to combine it with the
Gallery and Settings reports. The list probe uses AT-SPI and screenshots
without requiring a Kit trace. It exercises the 5000-row Records list at
1× and 1.25×, first at launch, then after End and Home. Each step waits
for the Gallery's selection counter and checks the selected row separately.
The inspector keeps only numeric `setsize` and `posinset` from attributes.

The three buttons show the total size, the published subset including buffered
rows, the rows marked SHOWING, and how many of those fit completely or partly
inside both the list and the window. Geometry describes bounding boxes and
does not account for occlusion. Inspect the selected row and compare steps.
The disabled and empty sibling lists are separate. Missing or duplicate
positions, a wrong total, an invisible or wrong selection, and a published
range outside the Gallery test's 1–20 row budget warrant review.
A missing or ambiguous Records container fails the probe.

The report counts SHOWING AT-SPI controls with focusability or actions.
Where Kit geometry exists it separately counts visible controls eligible
for matching, linked controls and hidden controls. Presentation-only items
are excluded. For an observed agent response, a match must be unique in
both directions within one logical unit. Review mismatched roles and actions.
The inspector does not change permissions. A disabled helper, an unavailable
response, or evidence of truncation does not establish a missing control.
The helper can stop before reporting an explicit truncation flag, so the
inspector conservatively treats the 500-node cap, four-second budget,
multiple window labels and unusable control bounds as incomplete. A matching
box alone cannot establish that an agent can operate the control.

## Repeat reviews for #1370

Every report writes local `review.md` notes with one reproduction per group.
The example uses the largest absolute measured delta, or the first observation
if no delta was recorded. Follow the scale links to inspect each occurrence.
Keep these files local, including when preparing a separate issue.

Compare a previous combined report with a fresh set of private runs. Use a
new output directory. No compositor or new permissions are needed for replay.

```sh
python3 -B scripts/dev/visual-inspector/review.py --baseline "$PREVIOUS_REPORT" \
  --out "$NEW_REPORT" "$GALLERY_RUN" "$SURFACES_RUN" "$LISTS_RUN"
```

The comparison panel and `changes.json` distinguish new observations, repeated
observations with identical or changed geometry, observations absent on a
still measurable target, and insufficient evidence. The unit is an observation
at a page, input step and scale. The table also lists added or missing samples,
even if they contain no findings. A new sample cannot establish a regression.
An absent observation does not establish a fix. Inspect the current target,
especially if a different rule now fires.

Comparison requires an unambiguous visible Kit key in the same view or a
measured Hyalo control region. AT-SPI paths remain local to one capture.
Window sizes and rule versions must agree. Legacy captures compare with
other unversioned captures only. Increment `changes.RULESET` if changing
the meaning of a finding. Reuse matching fonts, themes and fixture data.
The report compares measured rectangles and deltas, not screenshot pixels.
It does not embed the previous screenshots, accessibility labels or process IDs.

## Checking actual paint for #1444

With pycairo, replay the synthetic surface report or a combined report.

```sh
python3 -B scripts/dev/visual-inspector/review.py --pixels --out "$NEW_REPORT" "$SURFACES_RUN"
```

Open **Píxeles de la captura** on Settings or simulated authentication.
The crops use the original screenshot. Selecting one highlights the Kit
element. The two Settings text crops use the same horizontal origin and
magnification. The generic Gallery text field page contains protected inputs
and is outside this probe. No OCR, new screenshots or permission changes.

- On a uniform background, the tight ink rectangle uses a difference of at
  least 64 levels in any RGB channel. The title inset is the difference of
  first painted columns divided by scale. Font side bearings can explain a
  difference from layout. Compare the lock icon's ink with short and long
  messages at the same scale before concluding that it stretches.
- For the empty, disabled ordinary entry, compare all four corner profiles
  against a semicircle of radius half the control height. Check both vertical
  edges at the horizontal midpoint for a consistent shift of at most one
  physical pixel before fitting. Trace the first contrast of at least five
  levels from the background. The largest of the four RMS errors must be
  at most one physical pixel for a capsule candidate. Cancel provides a
  separate reference. A capsule finding requires human review.
- Clipped, low-contrast or inconsistent evidence stays unmeasured. Counts
  include skipped probes separately. These thresholds apply only to the
  named synthetic fixtures. A field's actual password behavior, design intent
  and accessibility cannot be inferred from its silhouette.

With `--baseline`, the same probes run on both reports. A missing measurement
cannot establish that a previous capsule finding disappeared. Review links
can restore the expanded panel with `&pixels=1`.

## Focus strokes and spacing across input states

Use the same offline `--pixels` command with the Kit and surface runs.
Select Constraints, Settings or simulated authentication. The timeline
separates the Kit request from exterior contrast at the focused control.
Inspect the individual crops even when focus moves to another control.
Compare opening and resize with click and Tab at the same scale.

The probes cover Reset (Kit key `rel/back`), the Settings switch, Details and Cancel. Each uses
three adjacent profiles at the midpoint of each side, extending six logical
units outwards. The outer two pixels must agree within eight RGB levels per
channel. After skipping the innermost rounded logical unit, look for a
contrast of at least 48 in one channel over at least one rounded logical
unit within the first 4.5 units. Contrast at most eight throughout this
band counts as no signal. Intermediate results, inconsistent profiles and
insufficient room are inconclusive. The mask in the review notes runs
clockwise from the top. A partial stroke, a stroke before keyboard input
or after a click, or a focused Tab target without a detectable stroke
warrants review. A stroke can be unrelated decoration. The probe does not
establish continuity around corners, color suitability or input intent.
For Reset, compare corner counts before and after Tab. Each corner needs
at least three pixels within the inner three logical units differing from
the outside diagonal background by at least 64 levels in one channel.
This can reveal remnants even when every side midpoint is clipped.

Expand **Separaciones y márgenes** for signed Kit box distances in logical
units. The fixture references are eight between icon and message or
between action buttons, twelve between the field and Details or between
Settings text and control. Compare both outer row margins as well. Allow
one unit of drift, flag any overlap separately, and skip clipped, ambiguous
or cross-axis disjoint pairs. These are local review references, not global
spacing rules. Box overlap alone cannot establish paint occlusion.

## Rules over every Kit sample (#1477)

`kitrules.py` runs in `review.py` over every sample that carries Kit geometry, the
Gallery's pages and the surface fixtures alike, not over named fixtures:

- `stretched-button`: a button far wider than its label (more than 96 units over it and
  2.5 times its width), so its container stretched it.
- `selection-hidden`: the one checked or selected entry among like siblings is laid out
  but off screen while the list itself shows. One group per run.
- `uneven-start`: stacked sliders or fields end together but start apart.
- `blank-icon` (pixels): an icon slot of 16 units or more with nothing painted in it.
  Smaller slots are spacers and reserved marks.
- `state-alike` (pixels): a Hover or Press sample paints like a resting control of its
  size, or a disabled control keeps an enabled one's brightest and most saturated colours.

Each threshold is a constant at the top of the module and each rule's test fails
without it.

## Repeatable review inventory (#1370)

Run the private commands above with their respective clients. `--kit`
inspects every page of the Gallery: the list is read from
`toolkit/gallery/src/pages.rs`, so a new page is covered without editing the
inspector, and each page reports its Kit geometry. Use a current Settings data
export. For example, an older structure token without `paned.handle` can stop
Gallery before CONTENT_READY. Check client.log. The sidebar stays open, and the
Files page lists a synthetic home folder inside the private run, never the
user's. On Time field a separate step requests AT-SPI focus on 29 February
2024. The day must be uniquely identified, focused, showing and inside the
window.
The initial page can leave Calendar below the viewport.

`--settings` opens the real Settings (`nidara-settings-view`, built with
`--features visual-inspector`; `NK_SETTINGS_BIN` overrides it) on every page of
`apps/settings/pages.json`, at 1× and 1.25×, over a Config1 of the private run's own
(`nidara-sessiond --config`; `NK_SESSIOND_BIN` overrides it) and a synthetic home.
Samples are named `settings.<id>`, a slash in the id becoming a dot. No system
service answers there, so the network, Bluetooth, sound and apps pages show their
unavailable states. A page Settings answers it does not draw is left out of the run,
named in its log and in `undrawn.json`, and the suite counts it missing.

`--shell` starts the Rust shell (`nidara-shell --bar`, built with `--features
visual-inspector`; `NK_SHELL_BIN` overrides it) over the private run's own session
daemon, at 1× and 1.25×. It reviews the bar and the dock as they open, then the Control
Center, the Notification Center and the app grid, each opened with `nidara-ipc` as a
keyboard shortcut would. A surface is a layer: its place and size come from Hyalo's
layer list, its reader frame by name (Bar, Dock, Apps), and its Kit geometry from the
shell's shared log, one record per surface naming its shown views (`page`, `cc`, `nc`…).
A reader frame whose size is not its surface's is reported (`frame-extents`). The app
grid lists the applications installed on the machine: keep its evidence local.

Combine the five output directories in a new private report:

```sh
python3 -B -m unittest discover -s scripts/dev/visual-inspector
python3 -B scripts/dev/visual-inspector/review.py --check-suite \
    --out "$NEW_REPORT" "$KIT_RUN" "$LISTS_RUN" "$SURFACES_RUN" "$SETTINGS_RUN" "$SHELL_RUN"
```

Add `--baseline "$PREVIOUS_REPORT"` to compare observations. The suite
checks every Gallery page at 1× and 1.25× with its extra steps, every Settings
page and every shell surface at both scales, 6 list and 39 surface samples.
It runs the pixel probes and writes the report before exiting with status
1 for gaps. Missing geometry, missing captures, skipped agent probes and
missing Records evidence are distinct. Omit `--check-suite` for partial
reviews. Open **Cobertura** or append `#suite=1` to navigate by group and
scale. The inventory in coverage.json contains fixed identifiers and counts.
Keep the entire report local. Completing the inventory does not imply
visual acceptance, full Gallery coverage or successful agent access.

The 42 Gallery and list probes use the permission-checked helper. Compare
only the states exposed by its STATE_CHECKS, ignoring other AT-SPI states.
The inspector discards unknown state strings. A disabled or incomplete
response remains unmeasured. Surface fixtures deliberately skip the helper.
The private bus has its own settings, independent of the desktop.
