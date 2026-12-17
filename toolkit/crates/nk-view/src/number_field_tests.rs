// SPDX-License-Identifier: LGPL-3.0-or-later
//! The number field (VIEW.md §36): one Tab stop that steps, types and reports a number in its
//! range, which a reader hears as a spin button.
use crate::{components::Request, tests::style, *};
use std::time::Instant;

fn view(value: f64) -> Node {
    Column::new(
        "root",
        vec![
            NumberField::new("n", "Copies", "copies", value)
                .range(2., 20.)
                .width(160.)
                .into(),
            Button::new("after", "After", "after", style(14.)).into(),
        ],
    )
    .into()
}
fn lay(s: &mut ViewState, view: &Node) {
    s.layout(
        view,
        (300., 120.),
        1.,
        crate::tests::tokens().with_types(&crate::tests::types()),
        &mut crate::tests::backend(),
        Instant::now(),
    );
    assert!(
        s.component_errors().is_empty(),
        "{:?}",
        s.component_errors()
    );
}
fn fixture(value: f64) -> ViewState {
    let mut s = ViewState::new(100);
    lay(&mut s, &view(value));
    s
}
fn number(a: Option<Activated>) -> f64 {
    match a.and_then(|a| a.value) {
        Some(Value::Number(v)) => v,
        other => panic!("{other:?}"),
    }
}
fn text(s: &ViewState) -> String {
    match s.typed_value(&"n/input".into()) {
        Some(Value::Text(t)) => t,
        other => panic!("{other:?}"),
    }
}
fn typed(s: &mut ViewState, sym: u32, text: &str, ctrl: bool) -> Option<Activated> {
    let (handled, a) = s.key_event(&nk_wayland::Key {
        serial: None,
        sym,
        text: text.into(),
        ctrl,
        shift: false,
        alt: false,
    });
    assert!(handled, "{text:?}");
    a
}

#[test]
fn a_number_field_is_one_tab_stop_that_steps_within_its_range() {
    let mut s = fixture(5.);
    assert_eq!(text(&s), "5");
    s.key(KeyInput::Tab);
    assert_eq!(s.focus(), Some(&Key::from("n/input")));
    let up = s.key(KeyInput::Up);
    assert_eq!(up.as_ref().unwrap().action, "copies");
    assert_eq!(number(up), 6.);
    assert_eq!(number(s.key(KeyInput::PageUp)), 16., "a page is ten steps");
    assert_eq!(number(s.key(KeyInput::PageUp)), 20., "never past its end");
    assert!(
        s.key(KeyInput::Up).is_none(),
        "at its end, nothing new to report"
    );
    assert_eq!(number(s.key(KeyInput::Home)), 2.);
    assert_eq!(number(s.key(KeyInput::End)), 20.);
    assert_eq!(number(s.key(KeyInput::Down)), 19.);
    s.key(KeyInput::Tab);
    assert_eq!(
        s.focus(),
        Some(&Key::from("after")),
        "its − and + are the pointer's, not Tab stops"
    );
}

#[test]
fn typing_reports_each_number_clamped_and_leaving_shows_the_last_one() {
    let mut s = fixture(5.);
    s.key(KeyInput::Tab);
    typed(&mut s, 0x61, "", true);
    assert!(
        typed(&mut s, 0x78, "x", false).is_none(),
        "a letter is no number"
    );
    assert_eq!(text(&s), "5");
    assert_eq!(
        number(typed(&mut s, 0x31, "1", false)),
        2.,
        "clamped to the range"
    );
    // The app's echo of 2 leaves "1" alone, on its way to "15".
    lay(&mut s, &view(2.));
    assert_eq!(text(&s), "1");
    assert_eq!(number(typed(&mut s, 0x35, "5", false)), 15.);
    lay(&mut s, &view(15.));
    assert_eq!(
        number(typed(&mut s, 0xff08, "", false)),
        2.,
        "deleting passes through \"1\", reported as its minimum"
    );
    assert!(
        typed(&mut s, 0xff08, "", false).is_none(),
        "an empty field is no number"
    );
    assert_eq!(text(&s), "");
    typed(&mut s, 0x2d, "-", false);
    assert_eq!(text(&s), "-", "a lone sign is typed but not reported");
    s.key(KeyInput::Tab);
    assert_eq!(
        text(&s),
        "2",
        "left with no number, it shows the last one it reported"
    );
    // A new number from the app replaces what is shown.
    lay(&mut s, &view(9.));
    assert_eq!(text(&s), "9");
}

#[test]
fn a_reader_hears_a_spin_button_with_its_value_and_sets_it() {
    let mut s = fixture(2.);
    let tree = s.semantics(nk_a11y::Node::new(1, nk_a11y::Role::Window, "W"), 2);
    let spin: Vec<_> = tree
        .nodes
        .values()
        .filter(|n| n.role == nk_a11y::Role::SpinButton)
        .collect();
    assert_eq!(spin.len(), 1);
    assert_eq!(spin[0].name, "Copies");
    let v = spin[0].value.as_ref().unwrap();
    assert_eq!((v.min, v.max, v.current, v.step), (2., 20., 2., 1.));
    assert_eq!(v.text, "2");
    assert!(spin[0].actions.contains(&nk_a11y::Action::SetValue));
    let buttons: Vec<_> = tree
        .nodes
        .values()
        .filter(|n| matches!(n.name.as_str(), "Decrease" | "Increase"))
        .map(|n| (n.name.as_str(), !n.states.disabled))
        .collect();
    assert!(
        buttons.contains(&("Decrease", false)),
        "at its minimum: {buttons:?}"
    );
    assert!(buttons.contains(&("Increase", true)));
    assert_eq!(number(s.request_value(&"n/input".into(), 7.4)), 7.);
    assert_eq!(number(s.request_value(&"n/input".into(), 99.)), 20.);
}

#[test]
fn its_plus_and_minus_step_its_input() {
    let mut s = fixture(5.);
    s.take_host_requests();
    s.request(&"n/increase".into(), true);
    let asked = s.take_host_requests();
    assert!(
        matches!(asked.as_slice(), [HostRequest::Respond { owner, request: Request::Step(1) }] if owner.0 == "n/input"),
        "{asked:?}"
    );
    assert_eq!(number(s.respond(&"n/input".into(), Request::Step(1))), 6.);
    assert_eq!(number(s.respond(&"n/input".into(), Request::Step(-1))), 5.);
}
