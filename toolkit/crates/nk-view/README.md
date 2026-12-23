<!-- SPDX-License-Identifier: LGPL-3.0-or-later -->
# nk-view

The toolkit under `nk::`. Nidara's own pieces and assemblies are `nk-library`, over it (`toolkit/VIEW.md`,
"The toolkit and the library").

The shared view vocabulary for apps and shell surfaces, as `toolkit/VIEW.md` contracts it (#1048). It holds pieces 1
to 6 and 8 of the 2026-11-10 shell inventory: the layout box, the shared interaction state, the
pane, motion (reveals and slides), scrolling, the overlay and swipe to dismiss. Window hosts the gallery and application views; the notification centre and Control Center
use ViewState on shell surfaces.

A surface builds a `Node` tree from its model on every change, with each node's `Key` taken
from the model. `ViewState` keeps what lasts between rebuilds:

| Call | What it does |
|---|---|
| `layout(view, size, scale, look, text, now)` | Measures, then places. Measured sizes are rounded up to whole device pixels and every edge is snapped to the device grid, so equal cards have equal sizes wherever they are. Texts are cached by key, string, style, line limit and width. A reveal whose `open` changed starts to ease, and a pane the rebuild moved slides from where it was drawn. |
| `layout_in(view, bounds, scale, look, text, now)` | `layout` for a view that takes only `bounds` of its surface; everything it gives back is in surface coordinates. |
| `tick(look, text, now)` | Advances reveals, slides, swipes, scrolls and scroll bars, and lays the view out again. It returns `Ticked`: whether anything still moves (while it does, the surface asks for frames), and the cards whose swipe just took them off the surface, as `Activated` with the swipe's action. |
| `pointer_motion`, `pointer_leave`, `button(pressed, now)`, `key`, `reconcile_pointer` | Derive hover (the innermost shown, enabled control), press (cancelled by a release elsewhere), focus (Tab order), swipes, and the scroll bars' drags. The surface gets back only `Activated { key, action, value }`. |
| `scroll(ScrollBy)`, `window(key)` | Scroll the region under the pointer, by pixels or wheel detents; and say what of a region's content shows, so the surface builds only those rows. |
| `frame(tokens, now)` | Returns a `DeclaredPane` per visible pane (its whole shape, its clip, and its glass opacity, which is its content's), plus the state regions (see below). `Frame::groups(tone, shadow)` turns the panes into material groups. |
| `semantics(root, first_id)` | Builds the AT-SPI tree: a scroll pane per scroll region, a panel per pane, a button per control, a label per text outside a control (whole, never cut). |
| `semantic_keys()`, `request(key, activate)` | Which control each semantic id is (ids stay with their key and role), and a reader's focus or activation on it. |
| `paint(canvas, look, icons, fallback)` | Paints texts, icons, the keyboard focus ring and the scroll bars. With `fallback` it also paints the washes (D5, no material protocol). |

**State regions.** Each pane's lit regions come first: press, then hover, then those still
fading, then markers. Every other shown control follows at rest, with alpha 0. Hyalo shows a
new region id at once and eases a known one, so a region declared at rest is what lets a hover
fade in. Hyalo also draws only the first eight lit regions over a shape, so no pane is given
more than eight (`Frame::BUDGET`). The overflow is dropped and logged once. A control with
`Wash::None` declares nothing, and a control revealed with a pane declares nothing while it
is hidden.

**Motion.** A `Reveal` unrolls its child downward, clipped, with its content's opacity
following the progress. It opens with `ease-emphasized` over `dur-slow`, and closes with
`ease` over `dur-base`. While it is closed, its controls leave the Tab order and the semantics.
Panes below a reveal follow it frame by frame. A slide (`ease` over `dur-base`) starts only
when a rebuilt view moves a pane, unless the surface turned slides off (`set_slides(false)`,
for glass it places itself, as the CC's grid). With `set_reduced_motion` everything lands at
once. A pane
cut by a reveal is declared whole with a clip, so it is cut straight, and its glass fades with
its content.

**Swipe.** A control marked `swipe(action)` (a notification card) becomes a swipe when a press
on it travels more than 8 px across, and more across than down; a press on a button inside it
never swipes. The press is cancelled, and the card (its nearest pane, with all it holds)
follows the pointer: freely for 140 px, then 15 % of further travel, fading to 1 − distance/320,
never below 0.15. Released 90 px or more away, it is flung off the surface; short of that, it
settles back (`ease-emphasized` over `dur-base`). `tick` reports the fling when it ends, and
the card stays hidden until the surface drops it. These distances come from the TS shell
(`ScaleRevealer.ts`). `cascade(keys, stagger, action, now)` flings several cards that way, top
to bottom, and reports `action` once, when the last is gone (a clear-all).

**Texts.** `lines(n)` wraps an outside text to `n` lines with an ellipsis; `reserve(n)` makes it
that tall whatever it fills; `hidden_with(pane)` hides it while the pane is hovered or focused,
keeping its room (the inverse of a control's `revealed_with`). The texts inside a control are not
labels of their own: a control's `description` is what a reader says after its name.

**Scroll.** A `Scroll` region is as tall as its content where there is room; a column that runs
short takes the height from its scroll regions first. Its offset is kept by key and clamped.
The wheel moves the innermost region under the pointer (a detent is the viewport's height to
the 2/3, as GTK's; `ScrollBy::from` an `nk-wayland` scroll event takes its detents), Page Up and Page Down move 0.9 of a page, Ctrl+Home and Ctrl+End go to the
ends, and Tab onto a control out of view scrolls it in. On a rebuild, a scrolled region keeps
its first pane in view where it was. Rows outside `window(key)` are left unbuilt, as
`nk::Placeholder::new(key, height)` at the height they had. The bar is the kit's one scroll bar
(`src/scrollbar.rs`), from `tokens/scrollbar.json`.

**Overlay.** `nk::Overlay::new(key, base).layer(across, down, inset, child)` places layers over a
base, as `Gtk.Overlay`: the base alone gives the size; each layer is aligned on each axis
within it and kept an inset (spacing tokens) from its edges. Layers come after the base: over
it for the pointer, after it in the Tab order, painted over it. The NC's close over a card's
top-left corner is one.

**Tokens, never literals.** Gaps and paddings are `Space` steps, corners are `Pill` or a
`Radius` step (`ts.RADIUS`), and motion uses the kit's curves and durations, all from
`tokens/static.json`. Washes come from `tokens/glass.json` (the control piece's `states`), and
text colours from the platform's colour rules (`nk_platform::colors`); the single keyboard outline reads colour, width and gap from `components.focus`. Components lend geometry through `FocusOutline`, including four joined corners and a clip, and ViewState paints it after their content. Fields keep their normal border. The scroll bar's look is
`components.json`'s `scrollbar`, loaded with the rest of the host's `Tokens`. Icon sizes are still passed in by the surface
from its tokens.


**Components (#1103 steps 1–2).** `look` is `tokens.with_types(&types)`, a borrowed
ComponentContext from the same appearance; rebuild on look changes. The button, slider, dropdown,
menu row, display field, surface and marks implement Component, with Part::component as the
single concrete dispatch. Body compositions own choice/slider rows. State is reconciled by
key + type, including disabled keys; capture is cancelled when disabled, gone or retyped.
Read/Input lend only the component's context/state and effects. Activated carries the typed
value; compatibility accessors delegate to the trait. Window implements Host for generic
component-built list requests with the existing popup and reader behavior. See VIEW.md
§§14–15 for the full contract, evidence bar and deferred layer-host/editing/clipboard/IME work.

Reader request bindings follow the IDs/roles actually published by the component and are
filtered to live controls of the same component type. A display field publishing Password
therefore binds its real ID; old bindings retire on the next publication or type replacement.


**Disclosure.** `components::Disclosure { label, expanded }.node(key, action, content)`
is an app-owned Bool toggle and a common Reveal. Apply Activated.value and rebuild before
committing the window. The header alone is available with `.header(key, action)`; it exposes
expandable/expanded reader state and responds across its whole row. No Configure addition is
needed for a new component. See VIEW.md §16 for Settings token provenance and motion.


**Editable/search fields.** Build `components::EditableField::new(text).node(key, name,
changed_action)`, optionally setting placeholder and submit action. Apply its Text value and
rebuild; model echoes preserve the keyed Editor, selection, composition and undo. Search is
a composition over that same entry, including clear and Escape behavior. The host handles
clipboard replies with key/type/instance/revision identity and wire IDs, and updates IME
surrounding text/caret geometry. Read.part uses actual body geometry; Inset fills a frame's
inner box. Backends implement fork for retained editors; preparation errors are explicit.
Owner-edited secret fields are unchanged. See VIEW.md §17 for the full lifecycle and limits.

**Long lists (#1103 step 5).** `LongList` uses a transient `ListSource` for stable item
metadata and decorative row nodes, constructing only the uniform-height visible range
plus overscan. Its root owns single selection, keyboard reveal and ListBox semantics;
see `VIEW.md` §18 for exclusions. Pass the Page builder to `Window::commit`; the host
settles retained rebuild requests internally and falls back to the last built view with
one warning if the builder does not converge. Source builders append
stable suffixes to the supplied row namespace. The source is never retained in the node.

For `Window::commit`, borrow the model fields separately before the call and pass a
builder that takes `&Window` plus those data references and returns a `WindowContent`:

```rust
let (model, catalogue) = (&self.model, &self.catalogue);
self.window.commit(window, |host| build_page(host, model, catalogue))
```

The fields can remain in one application struct. Copy navigation counters before the
call too. Capturing all of `self` or calling `self.rebuild()` inside the closure would
conflict with the mutable borrow of `self.window`. The host applies the returned page;
model updates stay in the event/idle handler before commit. The gallery's
`src/main.rs` shows the complete pattern with its history and appearance inputs.

To measure the CPU path with 5,000 rows at scales 1 and 1.25, run
`NK_SETTINGS_DATA=/path/to/export cargo run --release -p nk-view --example long-list-cost`.
The JSON lines separate application build, expansion, remaining layout, CPU canvas
paint/finish and shaped-count deltas. These opt-in clocks do not run in normal layout.
Compare totals to the measured output interval; the probe does not measure compositor
presentation, physical-session fluidity or Orca acceptance.
