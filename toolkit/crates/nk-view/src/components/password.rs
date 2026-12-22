// SPDX-License-Identifier: LGPL-3.0-or-later
//! A password editor whose view, reader tree and input context contain no secret.
use super::*;
use nk_text::{Layout, Movement, Point};
use unicode_segmentation::UnicodeSegmentation;

/// What each character of a password is drawn as: GTK's own choice for its password
/// entries (U+25CF BLACK CIRCLE, `gtk_text` invisible char), large enough to count.
/// U+2022 BULLET, before, is a text-sized dot, hard to tell apart at body size.
pub(crate) const DOT: char = '●';

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct PasswordEntry {
    /// Inside a `PasswordSubmit`, which draws the chrome around it and its button.
    #[serde(default)]
    pub bare: bool,
    /// The characters are drawn as typed instead of as dots (`PasswordEntry::revealed`).
    /// Readers and the input method still get a password with no text.
    #[serde(default)]
    pub revealed: bool,
    /// What it shows while empty. Never part of the secret.
    #[serde(default)]
    pub placeholder: String,
}

#[derive(Default)]
struct State {
    secret: Secret,
    caret: usize,
    anchor: usize,
    revision: u64,
    rebuild: bool,
    /// What is drawn, a dot for each character or the characters themselves, and what the
    /// field says while empty.
    drawn: Option<Layout>,
    placeholder: Option<Layout>,
    /// How far the text is scrolled to keep the cursor in the field.
    scroll: f32,
    dragging: bool,
}

impl State {
    fn selection(&self) -> std::ops::Range<usize> {
        self.caret.min(self.anchor)..self.caret.max(self.anchor)
    }

    fn move_to(&mut self, offset: usize, extend: bool) {
        self.caret = offset;
        if !extend {
            self.anchor = offset;
        }
    }

    fn boundaries(&self) -> Vec<usize> {
        self.secret
            .as_str()
            .grapheme_indices(true)
            .map(|(at, _)| at)
            .chain(std::iter::once(self.secret.as_str().len()))
            .collect()
    }

    /// What the secret is drawn as.
    fn text(&self, revealed: bool) -> String {
        if revealed {
            self.secret.as_str().to_owned()
        } else {
            DOT.to_string().repeat(self.boundaries().len() - 1)
        }
    }

    /// The place in what is drawn of a place in the secret, and back.
    fn drawn_at(&self, offset: usize, revealed: bool) -> usize {
        if revealed {
            return offset;
        }
        let boundaries = self.boundaries();
        boundaries.partition_point(|b| *b < offset) * DOT.len_utf8()
    }
    fn secret_at(&self, drawn: usize, revealed: bool) -> usize {
        let boundaries = self.boundaries();
        if revealed {
            // Never inside a character of several parts.
            let next = boundaries.partition_point(|b| *b <= drawn);
            return boundaries[next.saturating_sub(1)];
        }
        boundaries[(drawn / DOT.len_utf8()).min(boundaries.len() - 1)]
    }

    fn replace(&mut self, range: std::ops::Range<usize>, text: &str) -> bool {
        if text.chars().any(char::is_control)
            || self.secret.as_str().len() - range.len() + text.len() > 4096
        {
            return false;
        }
        let end = range.start + text.len();
        self.secret.replace_range(range, text);
        let next = self
            .boundaries()
            .into_iter()
            .find(|offset| *offset >= end)
            .unwrap_or(self.secret.as_str().len());
        self.move_to(next, false);
        true
    }
}

#[cfg(test)]
pub(crate) fn drawn(state: &dyn Any) -> Option<String> {
    Some(state.downcast_ref::<State>()?.drawn.as_ref()?.text().into())
}

impl PasswordEntry {
    fn update(&self, cx: &mut Input<'_>, edit: impl FnOnce(&mut State) -> bool) {
        let Some(state) = cx
            .state
            .as_deref_mut()
            .and_then(|s| s.downcast_mut::<State>())
        else {
            return;
        };
        let changed = edit(state);
        state.rebuild = true;
        state.revision += 1;
        cx.effects.handled = true;
        if changed {
            cx.effects.activate = true;
            cx.effects.value = Some(Value::Secret(state.secret.clone()));
        }
        if let Some(read) = cx.context {
            cx.effects.host.push(HostRequest::Rebuild {
                target: read.reply_target(self.type_id(), state.revision),
            });
        }
    }

    fn viewport(&self, cx: &Read<'_>) -> Rect {
        cx.part("viewport").map_or(cx.rect, |p| p.rect)
    }

    fn origin(&self, cx: &Read<'_>, state: &State, layout: &Layout) -> (f32, f32) {
        let r = self.viewport(cx);
        (
            r[0] as f32 - state.scroll,
            r[1] as f32 + (r[3] as f32 - layout.measured_size().height) / 2.,
        )
    }

    /// The cursor in the drawn text, while what is drawn is what the secret says.
    fn caret_in(&self, state: &State) -> Option<nk_text::Rect> {
        state
            .drawn
            .as_ref()?
            .caret_rect(
                state.drawn_at(state.caret, self.revealed),
                nk_text::Affinity::Downstream,
            )
            .ok()
    }

    /// The place in the secret the pointer is at.
    fn hit(&self, cx: &Input<'_>, at: (f64, f64)) -> Option<usize> {
        let read = cx.context?;
        let state = cx.state.as_deref()?.downcast_ref::<State>()?;
        let layout = state.drawn.as_ref()?;
        let xy = self.origin(&read, state, layout);
        let hit = layout
            .hit_test(Point {
                x: at.0 as f32 - xy.0,
                y: at.1 as f32 - xy.1,
            })
            .ok()?;
        Some(state.secret_at(hit.offset, self.revealed))
    }
}

impl Component for PasswordEntry {
    fn state(&self) -> Option<Box<dyn Any>> {
        Some(Box::<State>::default())
    }

    fn revision(&self, state: Option<&dyn Any>) -> Option<u64> {
        Some(state?.downcast_ref::<State>()?.revision)
    }

    fn rebuild_pending(&self, state: Option<&dyn Any>) -> bool {
        state
            .and_then(|s| s.downcast_ref::<State>())
            .is_some_and(|s| s.rebuild)
    }

    fn reconcile(&self, state: Option<&mut dyn Any>) {
        if let Some(state) = state.and_then(|s| s.downcast_mut::<State>()) {
            state.rebuild = false;
        }
    }

    fn prepare(&self, cx: &mut Prepare<'_>) -> Result<(), String> {
        let state = cx
            .state
            .as_deref_mut()
            .and_then(|s| s.downcast_mut::<State>())
            .ok_or("missing password state")?;
        let mut style = cx
            .look
            .types
            .style(crate::Type::Body, crate::Weight::Regular);
        style.alignment = nk_text::Alignment::Left;
        let hint = super::editable::normalize_single_line(&self.placeholder);
        let state_text = state.text(self.revealed);
        for (kept, text) in [
            (&mut state.placeholder, hint.into_owned()),
            (&mut state.drawn, state_text),
        ] {
            if kept
                .as_ref()
                .is_none_or(|l| l.text() != text || l.style() != &style)
            {
                *kept = Some(cx.text.layout(&text, &style, f32::MAX)?);
            }
        }
        Ok(())
    }

    fn body(&self, cx: &Build<'_>) -> Node {
        let h = cx
            .state
            .and_then(|s| s.downcast_ref::<State>())
            .and_then(|s| s.drawn.as_ref())
            .map_or(0., |l| f64::from(l.measured_size().height));
        let viewport = Node::row(cx.key("viewport"), vec![])
            .height(h)
            .down(crate::Align::Center);
        if self.bare {
            viewport
        } else {
            let t = &cx.look.tokens.entry;
            viewport.margin_px(t.border, t.padding_x + t.border)
        }
    }

    fn arrange(&self, cx: &mut Input<'_>) {
        let Some(read) = cx.context else { return };
        let width = self.viewport(&read)[2] as f32;
        let Some(state) = cx
            .state
            .as_deref_mut()
            .and_then(|s| s.downcast_mut::<State>())
        else {
            return;
        };
        let (Some(caret), Some(drawn)) = (self.caret_in(state), &state.drawn) else {
            return;
        };
        let before = state.scroll;
        // No empty room at the end while there is text before the start.
        let most = (drawn.measured_size().width + caret.width - width).max(0.);
        state.scroll = state
            .scroll
            .min(caret.x)
            .max(caret.x + caret.width - width)
            .clamp(0., most);
        cx.effects.redraw |= before != state.scroll;
    }

    fn corner(&self) -> Corner {
        super::editable::FORM_CORNER
    }
    fn focus_outline(&self, cx: &Read<'_>) -> Option<FocusOutline> {
        Some(super::editable::field_outline(cx, self.bare))
    }

    fn frame(&self, look: ComponentContext<'_>) -> FrameSpec {
        let style = &look.tokens.entry;
        if self.bare {
            return FrameSpec {
                least: (
                    style.min_height * 4.,
                    (style.min_height - 2. * style.border).max(0.),
                ),
            };
        }
        FrameSpec {
            least: (
                style.min_height * super::editable::FIELD_LEAST,
                style.min_height,
            ),
        }
    }

    fn press(&self, cx: &mut Input<'_>, at: (f64, f64)) {
        self.press_with_modifiers(cx, at, Default::default());
    }

    /// A press puts the cursor there and Shift carries the selection there. Twice takes it
    /// all: where its words end is not said.
    fn press_with_modifiers(
        &self,
        cx: &mut Input<'_>,
        at: (f64, f64),
        modifiers: nk_wayland::PointerModifiers,
    ) {
        let hit = self.hit(cx, at);
        let all = cx.context.is_some_and(|read| read.clicks > 1);
        self.update(cx, |state| {
            let end = state.secret.as_str().len();
            state.dragging = !all;
            if all {
                state.anchor = 0;
                state.caret = end;
            } else {
                state.move_to(hit.unwrap_or(end), modifiers.shift);
            }
            false
        });
        cx.effects.capture = Capture::Take;
        cx.effects.focus = true;
    }

    fn drag(&self, cx: &mut Input<'_>, at: (f64, f64)) {
        let dragging = cx
            .state
            .as_deref()
            .and_then(|s| s.downcast_ref::<State>())
            .is_some_and(|s| s.dragging);
        if let Some(hit) = self.hit(cx, at).filter(|_| dragging) {
            self.update(cx, |state| {
                state.move_to(hit, true);
                false
            });
            cx.effects.redraw = true;
        }
    }

    fn release(&self, cx: &mut Input<'_>, _at: (f64, f64)) {
        if let Some(state) = cx
            .state
            .as_deref_mut()
            .and_then(|s| s.downcast_mut::<State>())
        {
            state.dragging = false;
        }
        cx.effects.capture = Capture::Release;
        cx.effects.handled = true;
    }

    fn cancel(&self, state: Option<&mut dyn Any>) {
        if let Some(state) = state.and_then(|s| s.downcast_mut::<State>()) {
            state.dragging = false;
        }
    }

    fn edit_behavior(&self) -> Option<Edit> {
        Some(Edit::Password)
    }

    fn edit_command(&self, cx: &mut Input<'_>, command: EditCommand<'_>) {
        use EditCommand::*;

        if matches!(command, Paste) {
            if let Some(read) = cx.context
                && let Some(state) = cx
                    .state
                    .as_deref_mut()
                    .and_then(|s| s.downcast_mut::<State>())
            {
                state.revision += 1;
                cx.effects.host.push(HostRequest::Paste {
                    target: read.reply_target(self.type_id(), state.revision),
                });
            }
            cx.effects.handled = true;
            return;
        }
        if matches!(command, Copy | Cut) {
            cx.effects.handled = true;
            return;
        }
        self.update(cx, |state| {
            let range = state.selection();
            let boundaries = state.boundaries();
            let previous = boundaries
                .iter()
                .rev()
                .copied()
                .find(|at| *at < state.caret)
                .unwrap_or(0);
            let next = boundaries
                .iter()
                .copied()
                .find(|at| *at > state.caret)
                .unwrap_or(state.secret.as_str().len());
            match command {
                SelectAll => {
                    state.anchor = 0;
                    state.caret = state.secret.as_str().len();
                }
                Move {
                    movement: Movement::Left,
                    extend,
                } => state.move_to(
                    if !extend && !range.is_empty() {
                        range.start
                    } else {
                        previous
                    },
                    extend,
                ),
                Move {
                    movement: Movement::Right,
                    extend,
                } => state.move_to(
                    if !extend && !range.is_empty() {
                        range.end
                    } else {
                        next
                    },
                    extend,
                ),
                Move {
                    movement: Movement::LineStart,
                    extend,
                } => state.move_to(0, extend),
                Move {
                    movement: Movement::LineEnd,
                    extend,
                } => {
                    state.move_to(state.secret.as_str().len(), extend);
                }
                Delete { backward: true, .. } => {
                    return state.replace(
                        if range.is_empty() {
                            previous..state.caret
                        } else {
                            range
                        },
                        "",
                    );
                }
                Delete {
                    backward: false, ..
                } => {
                    return state.replace(
                        if range.is_empty() {
                            state.caret..next
                        } else {
                            range
                        },
                        "",
                    );
                }
                Insert(text) => return state.replace(range, text),
                _ => {}
            }
            false
        });
    }

    fn enter(&self, _cx: &mut Input<'_>) {
        // The single-line field leaves Enter to the dialog's default response.
    }

    fn request(&self, cx: &mut Input<'_>, request: Request) {
        if let Request::Paste(text) = request {
            self.update(cx, |state| state.replace(state.selection(), &text));
        }
    }

    fn text_input(&self, cx: &Read<'_>) -> Option<nk_wayland::TextInput> {
        let rect = self.caret(cx).unwrap_or_else(|| {
            let entry = &cx.look.tokens.entry;
            [cx.rect[0] + entry.padding_x, cx.rect[1], 1., cx.rect[3]]
        });
        Some(nk_wayland::TextInput {
            focused: true,
            password: true,
            text: String::new(),
            cursor: 0,
            anchor: 0,
            rect: rect.map(|value| value.round() as i32),
        })
    }

    fn blur(&self, state: Option<&mut dyn Any>) {
        if let Some(state) = state.and_then(|s| s.downcast_mut::<State>()) {
            state.revision += 1;
            state.dragging = false;
        }
    }

    fn caret(&self, cx: &Read<'_>) -> Option<Rect> {
        let state = cx.state?.downcast_ref::<State>()?;
        let xy = self.origin(cx, state, state.drawn.as_ref()?);
        let r = nk_render::offset(self.caret_in(state)?, xy);
        Some([r.x, r.y, r.width, r.height].map(f64::from))
    }

    fn semantics(&self, _cx: &Read<'_>, node: &mut nk_a11y::Node, _: &mut Vec<SemanticChild>) {
        node.role = nk_a11y::Role::Password;
        node.description = super::editable::normalize_single_line(&self.placeholder).into_owned();
        node.actions = vec![nk_a11y::Action::Focus];
    }

    fn paint(&self, cx: &mut Paint<'_>, phase: PaintPhase) {
        if phase != PaintPhase::Under {
            return;
        }
        if !self.bare {
            super::editable::chrome(cx);
        }
        let Some(state) = cx.state.and_then(|s| s.downcast_ref::<State>()) else {
            return;
        };
        let (Some(drawn), Some(hint)) = (&state.drawn, &state.placeholder) else {
            return;
        };
        let Some(clip) = super::editable::intersection(self.viewport(&cx.read), cx.visible) else {
            return;
        };
        let t = &cx.look.tokens.entry;
        let xy = self.origin(&cx.read, state, drawn);
        let color = if cx.interaction.enabled {
            t.text
        } else {
            cx.look.tokens.look.disabled
        };
        cx.canvas.clip(rect(&clip));
        if drawn.text().is_empty() {
            let _ = cx.canvas.layout(hint, xy, cx.ink(t.dim));
        } else {
            let _ = cx.canvas.layout(drawn, xy, cx.ink(color));
        }
        if cx.read.focused || cx.interaction.focus_ring {
            let range = state.selection();
            let range = state.drawn_at(range.start, self.revealed)
                ..state.drawn_at(range.end, self.revealed);
            for r in drawn.selection_rects(range).unwrap_or_default() {
                let r = nk_render::offset(r, xy);
                cx.canvas.rect(r, cx.ink(t.selection));
                cx.canvas.clip(r);
                let _ = cx.canvas.layout(drawn, xy, cx.ink(t.selection_text));
                cx.canvas.pop_clip();
            }
            if cx.caret
                && let Some(r) = self.caret_in(state)
            {
                cx.canvas.caret(nk_render::offset(r, xy), cx.ink(color));
            }
        }
        cx.canvas.pop_clip();
    }
}

/// A password field with buttons inside it, at its end: one that shows or hides its
/// characters, one that submits it, or both. The submit button is the pointer's way to do
/// what Enter does (#1195: "Unlock" on the lock screen, "Log in" on the login screen). The
/// field reports `changed` with the secret, as `PasswordEntry`; the button reports `submit`.
/// Enter itself is the host's, as for every single-line field.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PasswordSubmit {
    pub name: String,
    pub changed: String,
    pub submit_label: String,
    /// Its submit button's action. None: it has no such button.
    pub submit: Option<String>,
    pub disabled: bool,
    /// A button before the submit one that shows or hides the characters (GTK's
    /// `show-peek-icon`): its action, and its names for readers while they are hidden and
    /// while they are shown. The app keeps whether they are shown (`revealed`).
    #[serde(default)]
    pub peek: Option<Peek>,
    #[serde(default)]
    pub revealed: bool,
    #[serde(default)]
    pub placeholder: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Peek {
    pub action: String,
    pub show_label: String,
    pub hide_label: String,
}
impl PasswordSubmit {
    pub(crate) fn node(self, key: impl Into<Key>) -> Node {
        Node::drawing(key, Part::PasswordSubmit(self))
    }
}
impl Component for PasswordSubmit {
    fn editor_radius(&self, look: ComponentContext<'_>, bounds: Rect) -> Option<f64> {
        Some(super::editable::form_radius(look, bounds))
    }
    fn contains_controls(&self) -> bool {
        true
    }
    fn body(&self, cx: &Build<'_>) -> Node {
        let mut input = Node::control(
            cx.key("input"),
            self.name.clone(),
            self.changed.clone(),
            Node::spacer(cx.key("input/body")),
        )
        .role(crate::Role::Field)
        .enabled(!self.disabled)
        .grow();
        if let Kind::Control(c) = &mut input.kind {
            c.part = Some(Box::new(Part::Password(PasswordEntry {
                bare: true,
                revealed: self.revealed,
                placeholder: self.placeholder.clone(),
            })));
        }
        let peek = self.peek.as_ref().map(|p| {
            let mut peek = Node::control(
                cx.key("peek"),
                if self.revealed {
                    p.hide_label.clone()
                } else {
                    p.show_label.clone()
                },
                p.action.clone(),
                Node::spacer(cx.key("peek/body")),
            )
            .enabled(!self.disabled);
            if let Kind::Control(c) = &mut peek.kind {
                c.part = Some(Box::new(Part::SubmitButton(SubmitButton {
                    glyph: if self.revealed {
                        Glyph::Conceal
                    } else {
                        Glyph::Reveal
                    },
                })));
            }
            peek
        });
        let submit = self.submit.as_ref().map(|action| {
            let mut submit = Node::control(
                cx.key("submit"),
                self.submit_label.clone(),
                action.clone(),
                Node::spacer(cx.key("submit/body")),
            )
            .enabled(!self.disabled);
            if let Kind::Control(c) = &mut submit.kind {
                c.part = Some(Box::new(Part::SubmitButton(SubmitButton::default())));
            }
            submit
        });
        let children = std::iter::once(input).chain(peek).chain(submit).collect();
        let t = &cx.look.tokens.entry;
        // The last button sits at the end, as close to the edge as Search's clear button.
        Node::row(cx.key("body"), children)
            .align(crate::Align::Center)
            .down(crate::Align::Center)
            .margin_px(t.border, t.padding_x + t.border)
    }
    fn frame(&self, look: ComponentContext<'_>) -> FrameSpec {
        FrameSpec {
            least: (0., look.tokens.entry.min_height),
        }
    }
    fn paint(&self, cx: &mut Paint<'_>, phase: PaintPhase) {
        if phase == PaintPhase::Under {
            super::editable::chrome(cx);
        }
    }
}

/// A button inside a `PasswordSubmit`: a glyph in a round hover wash, as Search's clear
/// button. Activating it reports its action: the field's submit, or showing or hiding.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct SubmitButton {
    #[serde(default)]
    pub glyph: Glyph,
}

/// What a button inside a password field draws.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub enum Glyph {
    #[default]
    Submit,
    /// Show the characters: they are hidden now.
    Reveal,
    /// Hide them again.
    Conceal,
}
impl Component for SubmitButton {
    fn silhouette(&self, cx: &Read<'_>) -> Rect {
        super::search::round_wash(cx)
    }
    /// On glass (its field made of glass, or in a pane) its hover and press are Hyalo's.
    fn glass(&self, cx: &Read<'_>) -> Glass {
        if !cx.over_glass() {
            return Glass::default();
        }
        let washes = &cx.look.tokens.washes;
        let rest = [washes.hover[0], washes.hover[1], washes.hover[2], 0.];
        let lit = if !cx.interaction.enabled {
            (4, rest)
        } else if cx.interaction.pressed {
            (0, washes.press)
        } else if cx.interaction.hover {
            (1, washes.hover)
        } else if cx.fading {
            (2, rest)
        } else {
            (4, rest)
        };
        Glass {
            lit: Some(lit),
            levels: None,
        }
    }
    fn focus_outline(&self, cx: &Read<'_>) -> Option<FocusOutline> {
        let bounds = self.silhouette(cx);
        Some(FocusOutline::rounded(bounds, bounds[3] / 2.))
    }
    fn body(&self, cx: &Build<'_>) -> Node {
        let t = &cx.look.tokens.entry;
        let icon = match self.glyph {
            Glyph::Submit => &t.submit_icon,
            Glyph::Reveal => &t.reveal_icon,
            Glyph::Conceal => &t.conceal_icon,
        };
        super::search::round_wash_body(cx, Node::icon(cx.key("glyph"), icon.clone(), t.icon_size))
    }
    fn frame(&self, look: ComponentContext<'_>) -> FrameSpec {
        super::search::round_wash_frame(look)
    }
    fn paint(&self, cx: &mut Paint<'_>, phase: PaintPhase) {
        if phase != PaintPhase::Under {
            return;
        }
        if cx.read.over_glass() {
            return;
        }
        let r = super::search::round_wash(&cx.read);
        if cx.interaction.enabled && (cx.interaction.hover || cx.interaction.pressed) {
            cx.canvas
                .rounded_rect(rect(&r), r[3] / 2., cx.ink(cx.look.tokens.button.hover));
        }
    }
}
