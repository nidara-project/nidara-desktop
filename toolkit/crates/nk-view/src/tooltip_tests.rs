// SPDX-License-Identifier: LGPL-3.0-or-later
//! Tooltips (VIEW.md §27): which one is due under the pointer or at the keyboard's focus,
//! and what a reader hears of one.
use crate::{tests::style, *};
use std::time::Instant;

fn view(disabled: bool) -> Node {
    Node::column(
        "page",
        vec![
            Node::row(
                "bar",
                vec![
                    Button::new("save", "Save", "save", style(14.))
                        .tooltip("Save the document")
                        .into(),
                    Button::new("print", "Print", "print", style(14.))
                        .enabled(!disabled)
                        .tooltip("Print it")
                        .into(),
                    Button::new("plain", "Plain", "plain", style(14.)).into(),
                ],
            )
            .tooltip("The document's commands"),
            Button::new("same", "Undo", "undo", style(14.))
                .tooltip("Undo")
                .into(),
            Node::text("note", "A note", style(14.)),
        ],
    )
}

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

fn centre(s: &ViewState, k: &str) -> (f64, f64) {
    let r = s.rect(&k.into()).unwrap();
    (r[0] + r[2] / 2., r[1] + r[3] / 2.)
}

fn due(s: &ViewState) -> Option<(String, String)> {
    s.tooltip().map(|t| (t.key.0, t.text))
}

#[test]
fn the_innermost_tooltip_under_the_pointer_is_due_and_it_points_at_its_node() {
    let mut s = lay(&view(true));
    assert_eq!(due(&s), None, "no pointer, no focus");
    let (x, y) = centre(&s, "save");
    s.pointer_motion(x, y);
    let TooltipAt {
        key,
        text,
        rect,
        pointing,
    } = s.tooltip().unwrap();
    assert!(!pointing, "plain unless asked");
    assert_eq!(
        (key.0.as_str(), text.as_str()),
        ("save", "Save the document")
    );
    assert_eq!(
        rect,
        s.rect(&"save".into()).unwrap(),
        "it points at the button"
    );
    // A disabled control still says what it is, as GTK's.
    let (x, y) = centre(&s, "print");
    s.pointer_motion(x, y);
    assert_eq!(due(&s), Some(("print".into(), "Print it".into())));
    // A control without one: the nearest node around it that has one.
    let (x, y) = centre(&s, "plain");
    s.pointer_motion(x, y);
    assert_eq!(
        due(&s),
        Some(("bar".into(), "The document's commands".into()))
    );
    // Over nothing that has one.
    let (x, y) = centre(&s, "note");
    s.pointer_motion(x, y);
    assert_eq!(due(&s), None);
    s.pointer_leave();
    assert_eq!(due(&s), None);
}

#[test]
fn the_keyboard_s_focus_has_its_tooltip_when_the_pointer_says_nothing() {
    let mut s = lay(&view(false));
    s.request(&"save".into(), false);
    assert!(s.focus_visible());
    assert_eq!(due(&s), Some(("save".into(), "Save the document".into())));
    // The pointer over another control that has one speaks instead.
    let (x, y) = centre(&s, "print");
    s.pointer_motion(x, y);
    assert_eq!(due(&s), Some(("print".into(), "Print it".into())));
    // Focus from a press is not the keyboard's: no tooltip once the pointer is off things.
    let (x, y) = centre(&s, "same");
    s.pointer_motion(x, y);
    s.button(true, Instant::now());
    s.button(false, Instant::now());
    let (x, y) = centre(&s, "note");
    s.pointer_motion(x, y);
    assert!(!s.focus_visible());
    assert_eq!(due(&s), None);
}

#[test]
fn a_reader_hears_a_tooltip_as_the_description_unless_it_repeats_the_name() {
    let mut s = lay(&view(false));
    let tree = s.semantics(nk_a11y::Node::new(1, nk_a11y::Role::Window, "W"), 2);
    let said = |name: &str| {
        tree.nodes
            .values()
            .find(|n| n.name == name && n.role == nk_a11y::Role::Button)
            .map(|n| n.description.clone())
            .unwrap()
    };
    assert_eq!(said("Save"), "Save the document");
    assert_eq!(
        said("Undo"),
        "",
        "a tooltip that says the name adds nothing"
    );
    assert_eq!(said("Plain"), "");
}

#[test]
fn an_empty_tooltip_is_none() {
    let n: Node = Button::new("b", "B", "b", style(14.)).tooltip("").into();
    assert_eq!(n.tooltip, None);
}

#[test]
fn a_pointing_tooltip_says_so_and_a_later_plain_one_does_not() {
    let n: Node = Button::new("dock", "Files", "open", style(14.))
        .pointing_tooltip("Files")
        .into();
    assert!(n.tooltip_points);
    let mut s = lay(&Node::column("page", vec![n.clone()]));
    let (x, y) = centre(&s, "dock");
    s.pointer_motion(x, y);
    assert!(s.tooltip().unwrap().pointing, "it points at the icon");
    // The last one set wins: a plain tooltip over a pointing one is plain.
    let n = n.tooltip("Files");
    assert!(!n.tooltip_points);
    // An empty one points at nothing.
    let n: Node = Button::new("b", "B", "b", style(14.))
        .pointing_tooltip("")
        .into();
    assert!(!n.tooltip_points);
}
