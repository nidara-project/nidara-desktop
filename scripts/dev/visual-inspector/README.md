# Visual inspection of the Kit Gallery (#1445)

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

Only synthetic Button, Dropdown and Constraint layout samples run, in a
disposable Hyalo session with its own bus. Never substitute live windows or
authentication prompts. Capture checks the process, window, focus, output and
scale, then requires two identical frames and matching accessibility data.
Protected fields abort the sample. The direct AT-SPI walk reads names without calling the text or value interfaces. An unstable sample fails the run. Findings
are recorded for human review and do not change the process exit status.

## Kit geometry and focus

From the repository root, build the opt-in diagnostic binary and run the inspector:

```sh
cargo build --manifest-path toolkit/Cargo.toml -p nk-gallery --features visual-inspector
scripts/dev/inspect-gallery --kit
```

The feature is off by default. Only synthetic Gallery fixtures emit geometry.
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
