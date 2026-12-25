# Glass: the rules, in one page

What is glass, which kinds there are, what may be done with it and what each piece uses. The other
documents point at this page; a rule is changed here and nowhere else.

| What | Where |
|---|---|
| The rules, the kinds, the exceptions, the table of pieces | this page |
| The values of each kind, each with its source | `tokens/glass.json` |
| How a control answers the backdrop, its hover, press and inks | `tokens/control.json` |
| How Hyalo draws it: each stage, the blur, the shadow, the ink, how it was measured | `.claude/skills/nidara/references/hyalo.md` |

## What is glass

The topmost layer of the interface: the bar's capsules, panels, menus, popovers, the dock, the
Control Center, the notifications, and what floats over a window's content (its buttons, control
capsules, the sidebar, the controls over a map or a picture). **Content is never glass**, and a
**window** is not either: its shadow and the blur behind it are its decoration.

## The kinds

Every kind is drawn the same way: its tone over the blurred backdrop, its shadow outside its own
shape, a light on the edges that face up and
down and a thin dark line outside its sides. It appears by forming (blur, tone and edge grow), never by opacity.
A piece takes the values of its kind and has none of its own.

| Kind | What | Tone | Shadow | Behind it |
|---|---|---|---|---|
| `control` | the bar's capsules, window buttons, every control that is glass | dark or light, by size | by size | nothing |
| `panel` | menus, popovers, search, system menu, app grid, sidebars | the same glass, denser as it grows | by size | nothing |
| `dock` | the dock | its own | none | nothing |
| `controlCenter` | the Control Center's tiles and the notifications | its own, one in both modes | none | a veil, 10 % black |

`control` and `panel` are one material: what differs, the dark ceiling, follows the pane's size.
"None" means measured none.

**What a control does with its backdrop** (`set_response`): its tone and its ink move together
towards the light face as the backdrop gets light, and its shadow grows with them.

**Exceptions**, and there are no others:

- The bar's capsules and the dock follow the system's mode, not the backdrop. The bar's is
  provisional.
- The Control Center and the notifications always have white text. The kind says so, not the
  surface: a frame of `nk::GlassKind::ControlCenter` (every `Tile`, `SliderTile` and
  `NotificationCard`) draws what lies on it in the dark appearance's colours, in any window and
  in both modes. No tile and no surface asks for a colour. The veil is the panel's, not the
  tile's: a tile in a window has none.
- Reduce transparency makes every pane solid, in the colour of its mode.

## The rules

1. **Hyalo draws the glass and every colour on it.** An app or a component says where there is
   glass and what it asks (`nidara-material-v1`). It never paints blur, tone, edge or shadow, nor a
   fill over glass.
2. **What is glass is tinted.** A glass button's accent, its hover, its press, a red one: the glass
   takes the colour and what is behind still shows in it.
3. **What lies on glass has its own colour, exactly.** A menu's lit row, a chosen segment, tab or
   day, a field's ground, a button inside a popover: a fill, never a second glass on the first.
4. **What is on or chosen is exact too, even when it is glass itself**: a tile that is on is plain
   white over any backdrop.
5. **Glass is a property of a component**: `.glass()`. Its outline, its states and its focus ring
   are one shape. A glass `nk::Frame` is for a card that holds things, never a wrapper to make a
   control glass.
6. **Never glass on glass.** A panel that covers other glass takes it out of the way.
7. **Glass over what the same window draws** (a map's buttons, a bar over a picture) is a
   `nk::Frame` with `.glass().over_content()`. Hyalo's glass lies under everything its surface
   draws, so the host gives such a frame a layer of its own, where its glass shows that content.
   The view stays one: pointer, focus, Tab and readers do not change. Glass inside a painted
   card (`nk::Group`, a frame that is not glass) gets this by itself.
8. **Content is painted by the app**: text, glyphs, pictures, a slider's or a switch's track, a
   gauge, the caret, the text's selection, the focus ring, a border.
9. **Off glass the kit paints the same colours itself**, from the same tokens. That, and a
   compositor without the protocol, are the only cases where the kit paints a fill.
10. **The window's buttons are Hyalo's entirely**: glyphs, clicks, order and side
    (`nidara-window-controls-v1`). Each is a glass circle of its own, 24 across and 12 apart, and
    its hover and press tint the whole circle. An app with its own header reserves the room.

## Which colour each piece takes

| Piece | At rest | Under the pointer | On, chosen or default |
|---|---|---|---|
| Glass button (`.glass()`) | glass | tinted | default: tinted with the accent |
| Destructive glass button | glass | red glass | |
| Button lying on glass | its fill, exact | its fill, exact | the accent, exact |
| Tile of the Control Center | glass | tinted | white, exact; its glyph in the accent |
| Row of a menu | nothing | the accent, exact | a tick |
| Segment, tab, day, chosen tile | its fill, exact | its fill, exact | its colour, exact |
| Field, dropdown | its ground, exact | its ground, exact | |
| Buttons over a map or a picture | glass, on their own layer | tinted | |

Measured on the reference: a tile that is on is 255 white over seven backdrops, black to white and
four colours (glass-probe run 38119286883); a menu's lit row is plain accent (its published kit);
its accented glass button lets 5 % of the backdrop through in dark and 10 % in light (catalogue run
38116434211). Its published guidance says the same: a colour given to glass is a tint, never an
opaque fill, and what is placed on glass uses fills, not another glass.

## In a component

`Component::glass` answers with the colour, its priority and whether it is `solid`;
`Component::corner` and `silhouette` give its shape. `Read::over_glass()` says whether it lies on
glass (in a pane, a menu or a popover) and `Read::is_glass()` whether it is glass itself.
`filled` asks for an exact colour, `tinted` for a tint:

```rust
fn glass(&self, cx: &Read<'_>) -> Glass {
    match self.fill(cx).filter(|_| cx.over_glass()) {
        Some(fill) => filled(1, fill),
        None => Glass::default(),
    }
}
fn paint(&self, cx: &mut Paint<'_>, phase: PaintPhase) {
    if !cx.read.over_glass() {
        // the same fill, painted
    }
}
```

An exact colour is a state region whose lift and gain are one (`StateRegion::solid`); a tint is one
without levels, which Hyalo derives (`tone_of`, `hyalo/compositor/src/protocols/material.rs`).
Both are drawn under the light of the edge and ease the same way.

Hyalo answers at most eight of these per pane. The kit drops the least important first: 0 is a
press or a choice, 1 a hover, 2 what is fading or an accent at rest, 3 a ground at rest.

## What keeps it so

- `a_colour_tints_the_glass_and_never_covers_it` (Hyalo): a tint lets what is behind show.
- `a_solid_colour_is_itself_over_any_glass` (`nk-wayland`): an exact colour does not.
- `glass_is_tinted_and_what_lies_on_it_or_is_on_is_exact` (`nk-view`): which piece asks for which.
- `on_glass_a_fill_is_asked_of_hyalo_and_never_painted` and
  `every_fill_of_a_component_answers_for_the_glass` (`nk-view`): a component that starts painting
  a fill either asks whether it lies on glass or is listed as content, with the reason.
- `a_pane_over_content_has_a_layer_or_a_ground` (`nk-view`).
