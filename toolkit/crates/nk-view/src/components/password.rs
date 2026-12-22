// SPDX-License-Identifier: LGPL-3.0-or-later
//! A password editor whose view, reader tree and input context contain no secret.
use super::*;
use nk_text::{Movement, Point};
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

    fn first_visible(&self, boundaries: &[usize]) -> usize {
        const VISIBLE: usize = 16;
        let caret = boundaries.partition_point(|boundary| *boundary < self.caret);
        caret
            .saturating_sub(VISIBLE - 1)
            .min(boundaries.len().saturating_sub(VISIBLE + 1))
    }

    /// What each of the graphemes from `first` on is drawn as: a dot each, or itself.
    fn drawn(
        &self,
        boundaries: &[usize],
        first: usize,
        count: usize,
        revealed: bool,
    ) -> Vec<String> {
        (first..first + count)
            .map(|g| {
                if revealed {
                    self.secret.as_str()[boundaries[g]..boundaries[g + 1]].to_string()
                } else {
                    DOT.to_string()
                }
            })
            .collect()
    }

    fn shown(&self, revealed: bool) -> crate::view::EntryState {
        let boundaries = self.boundaries();
        let first = self.first_visible(&boundaries);
        let count = (boundaries.len() - 1 - first).min(16);
        let drawn = self.drawn(&boundaries, first, count, revealed);
        let offset = |at| {
            let g = boundaries
                .partition_point(|boundary| *boundary < at)
                .saturating_sub(first)
                .min(count);
            drawn[..g].iter().map(String::len).sum()
        };
        crate::view::EntryState {
            shown: drawn.concat(),
            caret: offset(self.caret),
            anchor: offset(self.anchor),
            secret: true,
        }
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

    fn display(&self, read: &Read<'_>) -> Option<super::field::DisplayField> {
        let state = read.state?.downcast_ref::<State>()?;
        Some(super::field::DisplayField {
            field: state.shown(self.revealed),
            style: read
                .look
                .types
                .style(crate::Type::Body, crate::Weight::Regular),
            surface: Surface::default(),
        })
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

    fn body(&self, cx: &Build<'_>) -> Node {
        let text = cx
            .state
            .and_then(|s| s.downcast_ref::<State>())
            .map_or_else(String::new, |state| state.shown(self.revealed).shown);
        let mut style = cx
            .look
            .types
            .style(crate::Type::Body, crate::Weight::Regular);
        style.alignment = nk_text::Alignment::Left;
        let t = &cx.look.tokens.entry;
        // With nothing typed the caret and a press are at the start of either text.
        let empty = text.is_empty();
        let text = if empty {
            super::editable::normalize_single_line(&self.placeholder).into_owned()
        } else {
            text
        };
        let mut text = Node::text(cx.key("text"), text, style)
            .lines(1)
            .down(crate::Align::Center);
        if empty {
            text = text.ink(crate::Ink::Dim);
        }
        if self.bare {
            text
        } else {
            text.margin_px(t.border, t.padding_x + t.border)
        }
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
        let offset = cx.context.and_then(|read| {
            let (part, text) = read.text("text")?;
            text.layout
                .hit_test(Point {
                    x: (at.0 - part.rect[0]) as f32,
                    y: (at.1 - part.rect[1]) as f32,
                })
                .ok()
                .map(|hit| hit.offset)
        });
        let revealed = self.revealed;
        self.update(cx, |state| {
            let boundaries = state.boundaries();
            let first = state.first_visible(&boundaries);
            let count = (boundaries.len() - 1 - first).min(16);
            // The byte the pointer hit in what is drawn, back to the grapheme it belongs to.
            let at = offset
                .map(|hit| {
                    let mut end = 0;
                    let g = state
                        .drawn(&boundaries, first, count, revealed)
                        .iter()
                        .take_while(|d| {
                            end += d.len();
                            end <= hit
                        })
                        .count();
                    boundaries[first + g]
                })
                .unwrap_or(state.secret.as_str().len());
            state.move_to(at, false);
            false
        });
        cx.effects.focus = true;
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
        let rect = self.display(cx)?.caret(cx).unwrap_or_else(|| {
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
        }
    }

    fn semantics(&self, _cx: &Read<'_>, node: &mut nk_a11y::Node, _: &mut Vec<SemanticChild>) {
        node.role = nk_a11y::Role::Password;
        node.description = super::editable::normalize_single_line(&self.placeholder).into_owned();
        node.actions = vec![nk_a11y::Action::Focus];
    }

    fn paint(&self, cx: &mut Paint<'_>, phase: PaintPhase) {
        if phase == PaintPhase::Under {
            if !self.bare {
                super::editable::chrome(cx);
            }
            if let Some(field) = self.display(&cx.read) {
                field.paint(cx, phase);
            }
        }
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
        Glass { lit: Some(lit) }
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
