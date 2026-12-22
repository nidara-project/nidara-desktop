// SPDX-License-Identifier: LGPL-3.0-or-later
//! The empty state (`nk::EmptyState`): a view with nothing to show yet — a large glyph (or a
//! spinner while it loads), a title, an optional description and an optional thing to do
//! about it, centred in what it is given (VIEW.md §22). Its measures are the tokens'
//! (`toolkit/tokens/status.json`), so it is a component, which reads them as it builds.
use super::*;
use nk_view::{Align, Ink, Justify, Type, Weight};

/// What an empty state shows above its title.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum EmptyArt {
    Icon(String),
    Spinner,
    None,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct EmptyState {
    pub art: EmptyArt,
    pub title: String,
    pub description: Option<String>,
    /// What it offers to do about it: the app's node, usually a button.
    pub offer: Option<Box<Node>>,
    pub compact: bool,
}

impl Component for EmptyState {
    fn contains_controls(&self) -> bool {
        self.offer.as_deref().is_some_and(Node::holds_control)
    }
    fn body(&self, cx: &Build<'_>) -> Node {
        let tokens = cx.look.tokens;
        let t = &tokens.notice();
        let size = if self.compact {
            t.empty_icon_compact
        } else {
            t.empty_icon
        };
        let gap = |name: &str, space: nk_view::Space| -> Node {
            Node::row(cx.key(name), vec![]).height(tokens.spacing.px(space))
        };
        let centred = |step, weight| {
            let mut style = cx.look.types.style(step, weight);
            style.alignment = nk_text::Alignment::Center;
            style
        };
        let mut body = Vec::with_capacity(7);
        match &self.art {
            EmptyArt::Icon(name) => {
                body.push(Node::icon(cx.key("icon"), name.clone(), size).ink(Ink::Dim));
                body.push(gap("icon-gap", t.icon_gap));
            }
            EmptyArt::Spinner => {
                body.push(Node::spinner(cx.key("spinner"), size / 2.));
                body.push(gap("icon-gap", t.icon_gap));
            }
            EmptyArt::None => {}
        }
        body.push(
            Node::text(
                cx.key("title"),
                self.title.clone(),
                centred(Type::Title2, Weight::Bold),
            )
            .lines(usize::MAX),
        );
        if let Some(text) = &self.description {
            body.push(gap("text-gap", t.text_gap));
            body.push(
                Node::text(
                    cx.key("description"),
                    text.clone(),
                    centred(Type::Body, Weight::Regular),
                )
                .lines(usize::MAX)
                .ink(Ink::Dim),
            );
        }
        if let Some(offer) = &self.offer {
            body.push(gap("offer-gap", t.child_gap));
            body.push((**offer).clone());
        }
        let column = Node::column(cx.key("column"), body)
            .align(Align::Center)
            .max_width(t.empty_width);
        Node::column(cx.key("centre"), vec![column])
            .justify(Justify::Center)
            .align(Align::Center)
    }
}
