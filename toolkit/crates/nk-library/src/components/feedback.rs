// SPDX-License-Identifier: LGPL-3.0-or-later
//! A short message next to what it is about: a field's error, a warning, a note (`Gtk.Label`
//! with `.error` and the field's described-by relation; AppKit's inline validation text). Its
//! glyph and its words take the kind's colour; an error is announced when it appears, and
//! marks the field it describes invalid.
use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum FeedbackKind {
    /// Something to know: dim, with the information glyph.
    Info,
    /// Something to watch: the warning colour.
    Warning,
    /// What is wrong: the danger colour; read out at once and the field marked invalid.
    Error,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct InlineFeedback {
    pub kind: FeedbackKind,
    pub text: String,
    pub style: nk_text::TextStyle,
    /// The field it is about: described by it, and invalid while it is an error.
    pub field: Option<Key>,
}
impl InlineFeedback {
    pub(crate) fn node(self, key: impl Into<Key>) -> Node {
        Node::drawing(key, Part::custom(self))
    }
    fn ink(&self) -> nk_view::Ink {
        match self.kind {
            FeedbackKind::Info => nk_view::Ink::Dim,
            FeedbackKind::Warning => nk_view::Ink::Warning,
            FeedbackKind::Error => nk_view::Ink::Danger,
        }
    }
}
impl Component for InlineFeedback {
    fn body(&self, cx: &Build<'_>) -> Node {
        let t = &cx.look.tokens.notice();
        let glyph = match self.kind {
            FeedbackKind::Info => t.feedback_info.clone(),
            FeedbackKind::Warning | FeedbackKind::Error => t.feedback_warning.clone(),
        };
        Node::row(
            cx.key("row"),
            vec![
                Node::icon(cx.key("glyph"), glyph, t.feedback_icon).ink(self.ink()),
                Node::row(cx.key("gap"), vec![]).width(t.feedback_gap),
                Node::text(cx.key("text"), self.text.clone(), self.style.clone())
                    .ink(self.ink())
                    .lines(t.feedback_lines)
                    .grow(),
            ],
        )
        .align(nk_view::Align::Start)
    }
    fn label(&self) -> Option<&str> {
        Some(&self.text)
    }
    fn role(&self) -> Option<nk_a11y::Role> {
        Some(match self.kind {
            FeedbackKind::Error => nk_a11y::Role::Alert,
            _ => nk_a11y::Role::Label,
        })
    }
    fn describes(&self) -> Option<(&Key, bool)> {
        self.field
            .as_ref()
            .map(|f| (f, self.kind == FeedbackKind::Error))
    }
}
