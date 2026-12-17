// SPDX-License-Identifier: LGPL-3.0-or-later
//! The separator (`nk::Separator`, `Gtk.Separator`, SwiftUI's `Divider`): a line between two
//! things, across what holds it, or down it when vertical. It is the kit's one line, the
//! rule a list draws between its rows (`list.separator`), so every separator in a window is
//! the same width and colour. Drawn, never a control; a reader hears a separator.
use super::*;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Separator {
    /// Down what holds it (between two things in a row), not across.
    pub vertical: bool,
}

impl Component for Separator {
    fn body(&self, cx: &Build<'_>) -> Node {
        let line = Node::rule(cx.key("line"));
        if self.vertical {
            line.width(1.)
        } else {
            line.height(1.)
        }
    }
    fn role(&self) -> Option<nk_a11y::Role> {
        Some(nk_a11y::Role::Separator)
    }
}
