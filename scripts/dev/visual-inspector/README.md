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
Protected fields abort the sample. Accessible names are included, text and
value interfaces are not queried. An unstable sample fails the run. Findings
are recorded for human review and do not change the process exit status.

This pilot measures AT-SPI geometry and the common right edge of the sample
dropdowns. It does not infer a visual defect from a screenshot alone or
measure the agent's filtered view. Test the rules without opening a desktop:

```sh
python3 -B scripts/dev/visual-inspector/test_inspector.py
```
