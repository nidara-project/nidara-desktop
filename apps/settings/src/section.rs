// SPDX-License-Identifier: GPL-3.0-or-later
//! A page's section: a heading over a group of rows, and a note under it (`nk::Section`).
//! Every titled group of Settings is one, so headings and notes line up with the rows'
//! text and each page keeps the kit's rhythm: close inside a section, apart between them.
use nk::{Ink, Node, TextStyle};

/// `title` over the rows, in a card keyed `group_key` around a column keyed `rows_key`; the
/// section itself is keyed after the card.
pub fn section(
    title: &str,
    group_key: impl Into<String>,
    rows_key: impl Into<String>,
    rows: Vec<Node>,
) -> nk::Section {
    let group_key = group_key.into();
    nk::Section::new(
        format!("{group_key}/section"),
        title,
        nk::Group::new(group_key, nk::Column::new(rows_key.into(), rows)),
    )
}

/// A note that stands on its own, as a section's: dim small text that wraps to the content's width. On one line, a long
/// note sets the width of the whole column and pushes the page past the window's edge.
pub fn note(key: impl Into<String>, text: &str, style: TextStyle) -> nk::Label {
    nk::Label::new(key.into(), text)
        .style(style)
        .ink(Ink::Dim)
        .wrap()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_note_wraps_instead_of_widening_the_page() {
        let style = TextStyle::default();
        let text = "A note long enough to need more than one line in any window";
        assert_eq!(
            Node::from(note("ai/0/footer", text, style.clone())),
            Node::from(
                nk::Label::new("ai/0/footer", text)
                    .style(style)
                    .ink(Ink::Dim)
                    .lines(usize::MAX)
            )
        );
    }
}
