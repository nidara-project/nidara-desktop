// SPDX-License-Identifier: LGPL-3.0-or-later
//! A form's note and the bar of parts: where they are placed and what a reader hears of them.
use crate::*;
use nk_view::{making::Make, testing::*, *};
use std::time::Instant;

fn lay(view: &Node) -> ViewState {
    let mut s = ViewState::new(100);
    s.layout(
        view,
        (400., 300.),
        1.,
        nk_view::testing::tokens().with_types(&nk_view::testing::types()),
        &mut nk_view::testing::backend(),
        Instant::now(),
    );
    s
}

fn tree(s: &mut ViewState) -> nk_a11y::Tree {
    s.semantics(nk_a11y::Node::new(1, nk_a11y::Role::Window, "W"), 2)
}

fn said(tree: &nk_a11y::Tree, role: nk_a11y::Role) -> Vec<&nk_a11y::Node> {
    tree.nodes.values().filter(|n| n.role == role).collect()
}

#[test]
fn inline_feedback_takes_its_kinds_colour_and_an_error_marks_its_field_invalid() {
    let field = || -> Node {
        Entry::new("mail", "Email", "mail", "ann@")
            .placeholder("Address")
            .into()
    };
    let view = |feedback: InlineFeedback| -> Node {
        Node::column("page", vec![field(), feedback.for_field("mail").into()])
    };
    let mut s = lay(&view(InlineFeedback::error(
        "bad",
        "This is not an address.",
        style(12.),
    )));
    let glyph = s.placed().iter().find(|p| p.key.0 == "bad/glyph").unwrap();
    assert!(matches!(&glyph.what, What::Icon(i) if i.ink == Ink::Danger));
    let words = s.placed().iter().find(|p| p.key.0 == "bad/text").unwrap();
    assert!(matches!(
        &words.what,
        What::Text {
            ink: Ink::Danger,
            ..
        }
    ));
    let said_error = tree(&mut s);
    let alert = said(&said_error, nk_a11y::Role::Alert);
    assert_eq!(alert.len(), 1);
    assert_eq!(alert[0].name, "This is not an address.");
    let mail = said_error
        .nodes
        .values()
        .find(|n| n.name == "Email")
        .unwrap();
    assert!(mail.states.invalid, "an error marks its field invalid");
    assert_eq!(
        mail.relations,
        vec![nk_a11y::Relation::DescribedBy(alert[0].id)]
    );
    assert_eq!(
        alert[0].relations,
        vec![nk_a11y::Relation::DescriptionFor(mail.id)]
    );

    let mut s = lay(&view(InlineFeedback::info(
        "note",
        "We never share it.",
        style(12.),
    )));
    let tree = tree(&mut s);
    let mail = tree.nodes.values().find(|n| n.name == "Email").unwrap();
    assert!(!mail.states.invalid, "a note is no error");
    assert_eq!(mail.relations.len(), 1, "but it still describes the field");
    assert!(said(&tree, nk_a11y::Role::Alert).is_empty());
    assert_eq!(
        said(&tree, nk_a11y::Role::Label)[0].name,
        "We never share it."
    );
}

#[test]
fn a_capacity_bar_keeps_its_tiny_parts_and_says_them_all() {
    use crate::components::capacity_spans as spans;
    let w = spans(&[1., 1000., 1., 998.], 200., 5.);
    assert!((w.iter().sum::<f64>() - 200.).abs() < 1e-9, "{w:?}");
    assert_eq!((w[0], w[2]), (5., 5.));
    assert!((w[1] / w[3] - 1000. / 998.).abs() < 1e-9);
    // More parts than fit, an empty one, and no number at all: still inside the bar.
    assert_eq!(spans(&[1., 1.], 4., 5.), [2., 2.]);
    assert_eq!(spans(&[0., f64::NAN], 100., 5.), [5., 5.]);
    assert!(spans(&[], 100., 5.).is_empty());

    let bar = CapacityBar::new(
        "disk",
        "Disk",
        vec![
            CapacityPart::new("Windows", 300., CapacityInk::Neutral).detail("300 GB"),
            CapacityPart::new("Free", 200., CapacityInk::Free).detail("200 GB"),
        ],
    )
    .legend();
    let mut s = lay(&Column::new("page", vec![bar.into()]).into());
    let tree = tree(&mut s);
    let bars = said(&tree, nk_a11y::Role::Image);
    assert_eq!(bars.len(), 1);
    assert_eq!(bars[0].name, "Disk");
    assert_eq!(bars[0].description, "Windows · 300 GB, Free · 200 GB");
    // The legend is not heard a second time.
    assert!(said(&tree, nk_a11y::Role::Label).is_empty());

    let part = |name: &str| CapacityPart::new(name, 1., CapacityInk::Neutral);
    let dots = |parts: Vec<CapacityPart>| {
        let bar = CapacityBar::new("disk", "Disk", parts).legend();
        let s = lay(&Column::new("page", vec![bar.into()]).into());
        let placed = s.placed().iter();
        placed.filter(|p| p.key.0.ends_with("/entry")).count()
    };
    assert_eq!(dots(vec![part("a"), part("b")]), 2);
    assert_eq!(dots(vec![part("a").unlisted(), part("b")]), 1);
}
