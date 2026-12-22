# Glass: the rules, in one page

Everything about what may be done with glass is here. The other documents point at this page; a
rule is changed here and nowhere else. How Hyalo makes the glass is
`.claude/skills/nidara/references/hyalo.md`; its measured values are `tokens/glass.json`.

## The rules

1. **Hyalo makes the glass.** An app or a component says where there is glass and what it asks of
   it (`nidara-material-v1`). It never paints blur, tone, rim or shadow of its own.
2. **Nothing is laid over the glass.** A component on glass asks for "glass of this colour" at a
   strength: a hover, a press, a switched-on tile, the accent of a button, the lit row of a menu.
   Hyalo turns any such colour into levels of the glass, so what is behind still shows in it.
   No client can ask for an opaque colour: `tone_of` in
   `hyalo/compositor/src/protocols/material.rs` has no such answer.
3. **Glass is a property of a component**: `.glass()`. Its outline, its states and its focus ring
   are one shape. A glass `nk::Frame` is for a card that holds things, never a wrapper to make a
   control glass.
4. **Glass over what the same window draws** (a map's buttons, a bar over a picture) is a
   `nk::Frame` with `.glass().over_content()`. Hyalo's glass lies under everything its surface
   draws, so the host gives such a frame a layer of its own, where its glass shows that content.
   The view stays one: pointer, focus, Tab and readers do not change.
5. **Content is painted by the app**: text, glyphs, pictures, a slider's or a switch's track, a
   gauge, the caret, the text's selection, the focus ring, a border.
6. **Off glass the kit paints the same colours itself**, from the same tokens. That, and a
   compositor without the protocol, are the only cases where the kit paints a fill.

## In a component

`Component::glass` answers with the colour and its priority; `Component::corner` and
`silhouette` give its shape. `Read::over_glass()` says whether it lies on glass (in a pane, a menu
or a popover) and `Read::is_glass()` whether it is glass itself. The pattern is always the same:

```rust
fn glass(&self, cx: &Read<'_>) -> Glass {
    match self.fill(cx).filter(|_| cx.over_glass()) {
        Some(fill) => tinted(1, fill),
        None => Glass::default(),
    }
}
fn paint(&self, cx: &mut Paint<'_>, phase: PaintPhase) {
    if !cx.read.over_glass() {
        // the same fill, painted
    }
}
```

Hyalo answers at most eight of these per pane. The kit drops the least important first: 0 is a
press or a choice, 1 a hover, 2 what is fading or an accent at rest, 3 a ground at rest.

## What keeps it so

- `a_colour_tints_the_glass_and_never_covers_it` (Hyalo): no colour hides what is behind.
- `on_glass_a_fill_is_asked_of_hyalo_and_never_painted` and
  `every_fill_of_a_component_answers_for_the_glass` (`nk-view`): a component that starts painting
  a fill either asks whether it lies on glass or is listed as content, with the reason.
- `a_pane_over_content_has_a_layer_or_a_ground` (`nk-view`).
