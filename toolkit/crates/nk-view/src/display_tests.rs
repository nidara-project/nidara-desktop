// SPDX-License-Identifier: LGPL-3.0-or-later
//! The separator, the level bar and the link (VIEW.md §35): where they are placed and what a
//! reader hears of them.
use crate::{tests::style, *};
use std::time::Instant;

fn lay(view: &Node) -> ViewState {
    let mut s = ViewState::new(100);
    s.layout(
        view,
        (400., 300.),
        1.,
        crate::tests::tokens().with_types(&crate::tests::types()),
        &mut crate::tests::backend(),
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
fn a_separator_is_the_kits_one_line_across_or_down_and_a_reader_hears_it() {
    let view = Node::column(
        "page",
        vec![
            Label::new("above", "Above", style(14.)).into(),
            Separator::new("across").into(),
            Node::row(
                "pair",
                vec![
                    Label::new("left", "Left", style(14.)).into(),
                    Separator::vertical("down").into(),
                    Label::new("right", "Right", style(14.)).into(),
                ],
            ),
        ],
    );
    let mut s = lay(&view);
    let across = s.rect(&"across/line".into()).unwrap();
    assert_eq!(across[3], 1.);
    assert_eq!(across[2], 400., "a separator spans what holds it");
    let down = s.rect(&"down/line".into()).unwrap();
    let right = s.rect(&"right".into()).unwrap();
    assert_eq!(down[2], 1.);
    assert_eq!(down[3], s.rect(&"pair".into()).unwrap()[3]);
    assert!(down[0] < right[0]);
    assert!(
        s.placed()
            .iter()
            .any(|p| p.key.0 == "across/line" && p.rule)
    );
    let tree = tree(&mut s);
    assert_eq!(said(&tree, nk_a11y::Role::Separator).len(), 2);
}

#[test]
fn a_level_bar_fills_its_share_and_a_reader_hears_its_value() {
    let view = Node::column(
        "page",
        vec![
            LevelBar::new("battery", 30.)
                .range(0., 100.)
                .low(25., 10.)
                .name("Battery")
                .into(),
        ],
    );
    let mut s = lay(&view);
    let r = s.rect(&"battery".into()).unwrap();
    let tk = crate::tests::tokens();
    assert!(r[3] >= tk.status.level_thickness && r[2] >= tk.status.level_width);
    let tree = tree(&mut s);
    let bars = said(&tree, nk_a11y::Role::LevelBar);
    assert_eq!(bars.len(), 1);
    assert_eq!(bars[0].name, "Battery");
    let value = bars[0].value.as_ref().expect("a value for the reader");
    assert_eq!((value.min, value.max, value.current), (0., 100., 30.));
    assert_eq!(value.text, "30%");
    assert!(
        !bars[0].actions.contains(&nk_a11y::Action::SetValue),
        "read only"
    );
}

#[test]
fn a_reader_hears_progress_with_its_share() {
    let mut s = lay(&Node::column(
        "page",
        vec![
            crate::ProgressIndicator::new("copy", 0.4)
                .name("Copying")
                .into(),
        ],
    ));
    let tree = tree(&mut s);
    assert!(said(&tree, nk_a11y::Role::LevelBar).is_empty());
    let bars = said(&tree, nk_a11y::Role::ProgressBar);
    assert_eq!(bars.len(), 1);
    assert_eq!(bars[0].name, "Copying");
    assert_eq!(bars[0].value.as_ref().unwrap().text, "40%");
}

#[test]
fn a_level_turns_warning_then_critical_past_its_marks_either_way() {
    use crate::components::{LevelBar, LevelMarks};
    let bar = |value, high| LevelBar {
        value,
        min: 0.,
        max: 100.,
        marks: Some(LevelMarks {
            warning: if high { 75. } else { 25. },
            critical: if high { 90. } else { 10. },
            high,
        }),
        name: None,
        text: None,
        progress: false,
    };
    use crate::components::Level;
    assert_eq!(bar(50., false).level(), Level::Normal);
    assert_eq!(bar(25., false).level(), Level::Warning);
    assert_eq!(bar(10., false).level(), Level::Critical);
    assert_eq!(bar(50., true).level(), Level::Normal);
    assert_eq!(bar(75., true).level(), Level::Warning);
    assert_eq!(bar(95., true).level(), Level::Critical);
    let mut empty = bar(5., false);
    empty.max = 0.;
    assert_eq!(empty.share(), 0., "an empty range is empty, not NaN");
}

#[test]
fn a_link_is_a_control_a_reader_hears_as_a_link_with_its_address() {
    let view = Node::column(
        "page",
        vec![Link::new("site", "Nidara", "https://nidara.org", style(14.)).into()],
    );
    let mut s = lay(&view);
    let tree = tree(&mut s);
    let links = said(&tree, nk_a11y::Role::Link);
    assert_eq!(links.len(), 1);
    assert_eq!(links[0].name, "Nidara");
    assert_eq!(links[0].attributes["uri"], "https://nidara.org");
    assert!(links[0].actions.contains(&nk_a11y::Action::Activate));
    assert!(
        s.text()
            .baseline(&"site/label".into())
            .is_some_and(|b| b > 0.)
    );
}

#[test]
fn inline_feedback_takes_its_kinds_colour_and_an_error_marks_its_field_invalid() {
    let field = || -> Node {
        let mut f = crate::components::EditableField::new("ann@");
        f.placeholder = "Address".into();
        f.node("mail", "Email", "mail")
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
    assert!(matches!(&glyph.what, crate::layout::What::Icon(i) if i.ink == Ink::Danger));
    let words = s.placed().iter().find(|p| p.key.0 == "bad/text").unwrap();
    assert!(matches!(
        &words.what,
        crate::layout::What::Text {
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
