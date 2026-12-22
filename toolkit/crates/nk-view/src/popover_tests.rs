// SPDX-License-Identifier: LGPL-3.0-or-later
//! The popover (VIEW.md §28): its button asks its window to open it, holds what it shows,
//! says to a reader that it opens something, and its content is measured inside the tokens'
//! widths.
use crate::components::HostRequest;
use crate::{tests::style, *};
use std::time::Instant;

fn content(value: f64) -> Node {
    Column::new(
        "pop/content",
        vec![
            Slider::new(
                "pop/slider",
                "Volume",
                "volume",
                SliderRange::new(0., 100., 1., value),
            )
            .into(),
            Switch::new("pop/mute", "Mute", "mute", false).into(),
        ],
    )
    .into()
}

fn view(enabled: bool, value: f64) -> Node {
    Node::column(
        "page",
        vec![
            PopoverButton::new("vol", "Volume", "nd-audio-volume-high", content(value))
                .enabled(enabled)
                .into(),
            Button::new("other", "Other", "other", style(14.)).into(),
        ],
    )
}

fn lay(s: &mut ViewState, n: &Node) {
    s.layout(
        n,
        (400., 300.),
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

fn opens(s: &mut ViewState) -> Vec<Key> {
    s.take_host_requests()
        .into_iter()
        .filter_map(|r| match r {
            HostRequest::OpenPopover { owner } => Some(owner),
            _ => None,
        })
        .collect()
}

#[test]
fn a_click_or_enter_on_its_button_asks_for_the_popover_and_reports_nothing() {
    let mut s = ViewState::new(100);
    lay(&mut s, &view(true, 40.));
    let r = s.rect(&"vol".into()).unwrap();
    s.pointer_motion(r[0] + r[2] / 2., r[1] + r[3] / 2.);
    assert!(s.button(true, Instant::now()).is_none());
    assert!(
        s.button(false, Instant::now()).is_none(),
        "nothing for the app"
    );
    assert_eq!(opens(&mut s), [Key::from("vol")]);
    s.request(&"vol".into(), false);
    assert!(s.key(KeyInput::Activate).is_none());
    assert_eq!(opens(&mut s), [Key::from("vol")], "Enter opens it too");
    // Another button asks for nothing of the kind.
    let r = s.rect(&"other".into()).unwrap();
    s.pointer_motion(r[0] + r[2] / 2., r[1] + r[3] / 2.);
    s.button(true, Instant::now());
    assert!(s.button(false, Instant::now()).is_some());
    assert!(opens(&mut s).is_empty());
}

/// Its button attaches `Press`: Enter and Space are the behaviour's, and the keys it leaves
/// reach the button, whose arrows open the popover too. A press released off it opens nothing.
#[test]
fn its_arrows_open_it_beside_press_and_a_release_off_it_does_not() {
    let mut s = ViewState::new(100);
    lay(&mut s, &view(true, 40.));
    s.request(&"vol".into(), false);
    s.key(KeyInput::Down);
    assert_eq!(opens(&mut s), [Key::from("vol")], "Down opens it");
    s.key(KeyInput::Left);
    assert!(opens(&mut s).is_empty(), "Left is not one of its keys");
    let r = s.rect(&"vol".into()).unwrap();
    s.pointer_motion(r[0] + r[2] / 2., r[1] + r[3] / 2.);
    s.button(true, Instant::now());
    let o = s.rect(&"other".into()).unwrap();
    s.pointer_motion(o[0] + o[2] / 2., o[1] + o[3] / 2.);
    s.button(false, Instant::now());
    assert!(opens(&mut s).is_empty(), "released off its button");
}

#[test]
fn the_window_reads_what_the_popover_holds_now_and_nothing_while_disabled() {
    let mut s = ViewState::new(100);
    lay(&mut s, &view(true, 40.));
    let (name, held) = s.popover(&"vol".into()).unwrap();
    assert_eq!(name, "Volume");
    assert_eq!(held, content(40.));
    // The app's model moved: the popover holds the new value.
    lay(&mut s, &view(true, 75.));
    assert_eq!(s.popover(&"vol".into()).unwrap().1, content(75.));
    assert!(s.popover(&"other".into()).is_none(), "a button has none");
    lay(&mut s, &view(false, 75.));
    assert!(
        s.popover(&"vol".into()).is_none(),
        "disabled: it does not open"
    );
}

#[test]
fn a_reader_hears_a_button_that_opens_something_and_whether_it_is_open() {
    let mut s = ViewState::new(100);
    lay(&mut s, &view(true, 40.));
    let find = |s: &mut ViewState| {
        s.semantics(nk_a11y::Node::new(1, nk_a11y::Role::Window, "W"), 2)
            .nodes
            .into_values()
            .find(|n| n.name == "Volume")
            .unwrap()
    };
    let n = find(&mut s);
    assert_eq!(n.role, nk_a11y::Role::Button);
    assert!(n.states.expandable && !n.states.expanded);
    s.set_expanded(Some("vol".into()));
    assert!(find(&mut s).states.expanded);
}

#[test]
fn its_content_is_measured_inside_the_tokens_widths_with_its_padding() {
    let t = crate::tests::tokens();
    let ty = crate::tests::types();
    let p = t.popover;
    let mut text = crate::tests::backend();
    let mut v = ViewState::new(3_000_000);
    let (w, h) = crate::popover::measure(
        &mut v,
        &content(40.),
        1.,
        t.with_types(&ty),
        &mut text,
        None,
    );
    assert!(
        f64::from(w) >= p.min_width && f64::from(w) <= p.max_width.ceil(),
        "{w} in {p:?}"
    );
    assert!(f64::from(h) > 2. * p.padding, "it holds its content: {h}");
    // A short label alone: the least width.
    let mut v = ViewState::new(3_000_000);
    let short: Node = Label::new("l", "Hi", style(14.)).into();
    let (w, _) = crate::popover::measure(&mut v, &short, 1., t.with_types(&ty), &mut text, None);
    assert_eq!(f64::from(w), p.min_width.ceil());
}

#[test]
fn a_labelled_button_shows_its_value_and_tells_it() {
    let mut s = ViewState::new(100);
    let button: Node = PopoverButton::new("date", "Date", "nd-pan-down", content(10.))
        .label("22/12/2026")
        .into();
    lay(&mut s, &Node::column("page", vec![button]));
    assert!(s.rect(&"date/label".into()).is_some());
    let tree = s.semantics(nk_a11y::Node::new(1, nk_a11y::Role::Window, "W"), 2);
    let node = tree.nodes.values().find(|n| n.name == "Date").unwrap();
    assert_eq!(node.description, "22/12/2026");
    assert!(node.states.expandable);
    s.key(KeyInput::Tab);
    s.key(KeyInput::Activate);
    assert_eq!(opens(&mut s), ["date".into()]);
}
