// SPDX-License-Identifier: LGPL-3.0-or-later
//! The combo box (VIEW.md §37): a text field with a list of texts to choose from, one Tab
//! stop, which a reader hears as a text input that opens.
use crate::{components::Request, *};
use std::time::Instant;

const FONTS: [&str; 3] = ["Inter", "Noto Sans", "Cantarell"];

fn view(text: &str) -> Node {
    Column::new(
        "root",
        vec![
            ComboBox::new(
                "font",
                "Font",
                "font",
                text,
                FONTS.iter().map(|f| f.to_string()).collect(),
            )
            .width(200.)
            .into(),
            Button::new("after", "After", "after").into(),
        ],
    )
    .into()
}
fn fixture(text: &str) -> ViewState {
    let mut s = ViewState::new(100);
    s.layout(
        &view(text),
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
    s
}
fn text(a: Option<Activated>) -> String {
    match a.and_then(|a| a.value) {
        Some(Value::Text(t)) => t,
        other => panic!("{other:?}"),
    }
}
fn input() -> Key {
    "font/input".into()
}

#[test]
fn down_opens_its_list_of_offers_with_the_one_it_holds_marked() {
    let mut s = fixture("Noto Sans");
    s.key(KeyInput::Tab);
    assert_eq!(s.focus(), Some(&input()));
    s.take_host_requests();
    s.key(KeyInput::Down);
    let asked = s.take_host_requests();
    let [HostRequest::OpenList { owner, list }] = asked.as_slice() else {
        panic!("Down opens its list: {asked:?}");
    };
    assert_eq!(owner, &input());
    let names: Vec<_> = list.items.iter().map(|i| i.name.as_str()).collect();
    assert_eq!(names, FONTS);
    assert_eq!(list.selected, 1, "the one it holds");
    s.key(KeyInput::Tab);
    assert_eq!(
        s.focus(),
        Some(&Key::from("after")),
        "its arrow is the pointer's, not a Tab stop"
    );
}

#[test]
fn a_choice_becomes_its_text_and_is_reported_like_typing() {
    let mut s = fixture("Inter");
    let a = s.choose(&input(), 2);
    assert_eq!(a.as_ref().map(|a| a.action.as_str()), Some("font"));
    assert_eq!(text(a), "Cantarell");
    assert_eq!(
        s.typed_value(&input()),
        Some(Value::Text("Cantarell".into()))
    );
    assert!(s.choose(&input(), 9).is_none(), "no such offer");
    // Anything may still be typed.
    s.key(KeyInput::Tab);
    let press = |s: &mut ViewState, sym, text: &str| {
        let key = nk_wayland::Key {
            serial: None,
            sym,
            text: text.into(),
            ctrl: false,
            shift: false,
            alt: false,
        };
        s.key_event(&key).1
    };
    // Tab selected it; End goes after it.
    press(&mut s, 0xff57, "");
    assert_eq!(text(press(&mut s, 0x21, "!")), "Cantarell!");
}

#[test]
fn its_arrow_asks_its_input_to_open() {
    let mut s = fixture("Inter");
    s.take_host_requests();
    s.request(&"font/arrow".into(), true);
    let asked = s.take_host_requests();
    assert!(
        matches!(asked.as_slice(), [HostRequest::Respond { owner, request: Request::Activate }] if *owner == input()),
        "{asked:?}"
    );
    s.respond(&input(), Request::Activate);
    assert!(
        matches!(s.take_host_requests().as_slice(), [HostRequest::OpenList { owner, .. }] if *owner == input())
    );
}

#[test]
fn a_reader_hears_a_text_input_that_opens_with_its_offers_as_options() {
    let mut s = fixture("Inter");
    let tree = s.semantics(nk_a11y::Node::new(1, nk_a11y::Role::Window, "W"), 2);
    let field: Vec<_> = tree
        .nodes
        .values()
        .filter(|n| n.role == nk_a11y::Role::TextInput && n.name == "Font")
        .collect();
    assert_eq!(field.len(), 1);
    assert!(field[0].states.expandable && !field[0].states.expanded);
    let options: Vec<_> = field[0]
        .children
        .iter()
        .map(|id| &tree.nodes[id])
        .filter(|n| n.role == nk_a11y::Role::Option)
        .map(|n| (n.name.as_str(), n.states.selected))
        .collect();
    assert_eq!(
        options,
        [("Inter", true), ("Noto Sans", false), ("Cantarell", false)]
    );
    assert!(
        tree.nodes.values().any(|n| n.name == "Show Options"),
        "its arrow is a button a reader can press"
    );
}
