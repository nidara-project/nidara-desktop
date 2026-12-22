// SPDX-License-Identifier: LGPL-3.0-or-later
//! A count badge (`nk::CountBadge`, SwiftUI's `.badge(n)`): how many of something wait, such
//! as unread messages, in a pill in the danger colour (`--nidara-danger`) over a corner of what
//! it counts. Not `nk::Badge`, which states a fact in a quiet pill. Drawn, never a control:
//! the control it sits on says the count to a reader.
use super::*;

/// The pill fills its rectangle; `figure` is where the figure's text starts, from the pill's
/// top-left, and the room it is laid out in.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CountBadge {
    pub text: String,
    pub style: nk_view::TypeStyle,
    pub figure: Rect,
}

impl Component for CountBadge {
    fn body(&self, cx: &Build<'_>) -> Node {
        Node::overlay(cx.key("count"), Node::spacer(cx.key("room"))).layer_in(
            self.figure,
            Node::text(cx.key("figure"), self.text.clone(), self.style.clone())
                .ink(nk_view::Ink::OnColor),
        )
    }
    fn paint(&self, cx: &mut Paint<'_>, phase: PaintPhase) {
        if phase != PaintPhase::Under {
            return;
        }
        let back = cx.ink(cx.look.tokens.look.danger);
        let r = cx.rect;
        cx.canvas.rounded_rect(rect(&r), r[3] / 2., back);
    }
}

impl CountBadge {
    /// The badge as a node, to place where its pill is drawn (`Overlay::layer_in`).
    pub fn node(self, key: impl Into<Key>) -> Node {
        Node::drawing(key, Part::custom(self))
    }
}
