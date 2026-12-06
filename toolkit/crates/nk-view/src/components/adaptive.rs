// SPDX-License-Identifier: LGPL-3.0-or-later
//! Adaptive layout (`nk::Adaptive`): one of up to three forms of the same part of a view, by
//! the width class of the view it is laid out in — compact, medium or expanded, at the
//! tokens' widths (`toolkit/tokens/adaptive.json`, VIEW.md §24). The form is chosen as the view
//! is expanded, before layout, so only that form is in the tree: what has the same key in two
//! forms is one thing to the kit, and keeps its state, its focus and its scroll when the window
//! crosses a width (`Adw.MultiLayoutView` moves its children the same way).
use super::*;

/// A view's width class.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum WidthClass {
    Compact,
    Medium,
    Expanded,
}

impl WidthClass {
    pub fn of(width: f64, t: &crate::tokens::AdaptiveStyle) -> Self {
        if width >= t.expanded_from {
            Self::Expanded
        } else if width >= t.medium_from {
            Self::Medium
        } else {
            Self::Compact
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Adaptive {
    pub compact: Box<Node>,
    pub medium: Option<Box<Node>>,
    pub expanded: Option<Box<Node>>,
}

impl Adaptive {
    /// The form for `class`: its own, or the next narrower one given.
    pub fn form(&self, class: WidthClass) -> &Node {
        let medium = self.medium.as_deref().unwrap_or(&self.compact);
        match class {
            WidthClass::Compact => &self.compact,
            WidthClass::Medium => medium,
            WidthClass::Expanded => self.expanded.as_deref().unwrap_or(medium),
        }
    }
}

impl Component for Adaptive {
    fn contains_controls(&self) -> bool {
        [
            Some(&self.compact),
            self.medium.as_ref(),
            self.expanded.as_ref(),
        ]
        .into_iter()
        .flatten()
        .any(|n| n.holds_control())
    }
    fn body(&self, cx: &Build<'_>) -> Node {
        let class = WidthClass::of(cx.width, &cx.look.tokens.adaptive);
        self.form(class).clone()
    }
}
