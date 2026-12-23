// SPDX-License-Identifier: LGPL-3.0-or-later
//! `nk::TabView` (VIEW.md §26): the strip, choosing and closing by pointer, keys and reader,
//! and pages that keep their state while hidden.
use crate::{components::*, *};
use std::time::Instant;

const TITLES: [(&str, &str); 3] = [("home", "Home"), ("docs", "Documents"), ("music", "Music")];

/// The view with `open` tabs, `shown` on show; each page holds a field keyed by its tab.
fn view(open: &[&str], shown: &str, closes: bool) -> Node {
    let tabs = TITLES
        .iter()
        .filter(|(k, _)| open.contains(k))
        .map(|&(k, title)| {
            let tab = if k == shown {
                let page = Column::new(
                    format!("page/{k}"),
                    vec![Entry::new(format!("field/{k}"), title, "edit", String::new()).into()],
                );
                Tab::new(k, title, page)
            } else {
                Tab::lazy(k, title)
            };
            if k == "home" { tab.fixed() } else { tab }
        })
        .collect();
    let mut v = TabView::new("tv", "Places", tabs, shown, "choose");
    if closes {
        v = v.close("close", "Close");
    }
    v.into()
}

fn lay(s: &mut ViewState, n: &Node) {
    s.layout(
        n,
        (640., 300.),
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

fn tree(s: &mut ViewState) -> nk_a11y::Tree {
    s.semantics(nk_a11y::Node::new(1, nk_a11y::Role::Window, "Test"), 2)
}

fn centre(r: Rect) -> (f64, f64) {
    (r[0] + r[2] / 2., r[1] + r[3] / 2.)
}

const ALL: [&str; 3] = ["home", "docs", "music"];
const STRIP: &str = "tv/tabs";

#[test]
fn the_strip_lays_one_tab_per_page_and_builds_only_the_page_on_show() {
    let mut s = ViewState::new(100);
    lay(&mut s, &view(&ALL, "docs", true));
    let tabs: Vec<Rect> = (0..3)
        .map(|i| s.rect(&format!("{STRIP}/tab/{i}").into()).unwrap())
        .collect();
    let t = crate::tests::tokens().tabs;
    for (i, r) in tabs.iter().enumerate() {
        assert_eq!(r[3], t.height, "tab {i} at the strip's height");
    }
    let strip = s.rect(&STRIP.into()).unwrap();
    assert!(
        (tabs[2][0] + tabs[2][2] - (strip[0] + strip[2])).abs() <= 1.,
        "the tabs fill the strip: {tabs:?} in {strip:?}"
    );
    assert!(
        tabs[0][0] < tabs[1][0] && tabs[1][0] < tabs[2][0],
        "in order"
    );
    assert!(
        tabs.iter().all(|r| (r[2] - tabs[0][2]).abs() <= 1.),
        "sharing the strip evenly, whatever the titles: {tabs:?}"
    );
    assert!(
        s.rect(&format!("{STRIP}/tab/0/close").into()).is_none(),
        "a fixed tab has no close button"
    );
    // Each title is laid out in the room its tab has, not at the width the tab started from:
    // "Documents" is whole, not cut to an ellipsis.
    for (i, (_, title)) in TITLES.iter().enumerate() {
        let shown = &s
            .text()
            .get(&Key::from(format!("{STRIP}/tab/{i}/title")))
            .unwrap()
            .shown;
        assert_eq!(shown, title, "tab {i}'s title is whole");
    }
    assert!(s.rect(&format!("{STRIP}/tab/1/close").into()).is_some());
    assert!(s.rect(&"field/docs".into()).is_some(), "the page on show");
    assert!(
        s.rect(&"field/home".into()).is_none(),
        "the others are not built"
    );
    // Without a close action no tab has one.
    lay(&mut s, &view(&ALL, "docs", false));
    assert!(s.rect(&format!("{STRIP}/tab/1/close").into()).is_none());
}

#[test]
fn a_tab_is_chosen_by_a_press_and_closed_by_its_button_on_release() {
    let mut s = ViewState::new(100);
    lay(&mut s, &view(&ALL, "docs", true));
    let (x, y) = centre(s.rect(&format!("{STRIP}/tab/2/title").into()).unwrap());
    s.pointer_motion(x, y);
    let a = s.button(true, Instant::now()).expect("chosen on the press");
    assert_eq!(
        (a.action.as_str(), a.value),
        ("choose", Some(Value::Text("music".into())))
    );
    s.button(false, Instant::now());
    // The tab already shown says nothing.
    let (x, y) = centre(s.rect(&format!("{STRIP}/tab/1/title").into()).unwrap());
    s.pointer_motion(x, y);
    assert!(s.button(true, Instant::now()).is_none());
    s.button(false, Instant::now());
    // The close button closes on release over it, not on the press, and not when the
    // pointer leaves it first.
    let close = s.rect(&format!("{STRIP}/tab/2/close").into()).unwrap();
    let (x, y) = centre(close);
    s.pointer_motion(x, y);
    assert!(s.button(true, Instant::now()).is_none());
    let a = s.button(false, Instant::now()).expect("closed on release");
    assert_eq!(
        (a.action.as_str(), a.value),
        ("close", Some(Value::Text("music".into())))
    );
    s.pointer_motion(x, y);
    assert!(s.button(true, Instant::now()).is_none());
    s.pointer_motion(close[0] - 40., y);
    assert!(
        s.button(false, Instant::now()).is_none(),
        "released elsewhere"
    );
}

fn tab(i: usize) -> Key {
    format!("{STRIP}/tab/{i}").into()
}

#[test]
fn the_keys_choose_the_tab_beside_and_delete_closes_the_chosen_one() {
    let mut s = ViewState::new(100);
    lay(&mut s, &view(&ALL, "docs", true));
    s.request(&tab(1), false);
    let a = s.key(KeyInput::Right).unwrap();
    assert_eq!(a.value, Some(Value::Text("music".into())));
    assert_eq!(s.focus(), Some(&tab(2)), "the focus goes with the choice");
    lay(&mut s, &view(&ALL, "music", true));
    // The last tab is the end: Right says nothing more.
    assert!(s.key(KeyInput::Right).is_none());
    let a = s.key(KeyInput::Left).unwrap();
    assert_eq!(a.value, Some(Value::Text("docs".into())));
    lay(&mut s, &view(&ALL, "docs", true));
    assert_eq!(
        s.key(KeyInput::Home).unwrap().value,
        Some(Value::Text("home".into()))
    );
    lay(&mut s, &view(&ALL, "home", true));
    assert!(
        s.key(KeyInput::Left).is_none(),
        "the first tab is the other end"
    );
    assert!(s.key(KeyInput::Home).is_none(), "already the first");
    assert_eq!(
        s.key(KeyInput::LineEnd).unwrap().value,
        Some(Value::Text("music".into()))
    );
    lay(&mut s, &view(&ALL, "docs", true));
    s.request(&tab(1), false);
    let delete = nk_wayland::Key {
        serial: None,
        sym: 0xffff,
        text: String::new(),
        shift: false,
        ctrl: false,
        alt: false,
    };
    let (_, a) = s.key_event(&delete);
    assert_eq!(
        a.map(|a| (a.action, a.value)),
        Some(("close".into(), Some(Value::Text("docs".into()))))
    );
    // Ctrl+Page Down: the next tab, and the focus with it.
    let (_, a) = s.key_event(&nk_wayland::Key {
        sym: 0xff56,
        ctrl: true,
        ..delete.clone()
    });
    assert_eq!(a.unwrap().value, Some(Value::Text("music".into())));
    assert!(
        s.take_host_requests()
            .iter()
            .any(|r| matches!(r, HostRequest::Focus { owner } if *owner == tab(2)))
    );
    // Home is fixed: Delete closes nothing while it is the chosen one, whichever tab has
    // the focus.
    lay(&mut s, &view(&ALL, "home", true));
    let (_, a) = s.key_event(&delete);
    assert!(a.is_none());
}

#[test]
fn the_tabs_are_one_tab_stop_and_the_keys_pass_their_close_buttons_by() {
    let mut s = ViewState::new(100);
    lay(&mut s, &view(&ALL, "docs", true));
    // From before the strip, Tab lands on the chosen tab.
    s.key(KeyInput::Tab);
    assert_eq!(s.focus(), Some(&tab(1)));
    // The next stop is the page's field: not another tab, and no close button.
    s.key(KeyInput::Tab);
    assert_eq!(s.focus(), Some(&Key::from("field/docs")));
    s.key(KeyInput::ShiftTab);
    assert_eq!(s.focus(), Some(&tab(1)));
}

#[test]
fn a_reader_sees_a_tab_list_chooses_a_tab_and_presses_its_close_button() {
    let mut s = ViewState::new(100);
    lay(&mut s, &view(&ALL, "docs", true));
    let t = tree(&mut s);
    let list = t
        .nodes
        .values()
        .find(|n| n.role == nk_a11y::Role::TabList)
        .expect("a tab list");
    assert_eq!(list.name, "Places");
    let tabs: Vec<&nk_a11y::Node> = list.children.iter().map(|id| &t.nodes[id]).collect();
    assert_eq!(
        tabs.iter()
            .map(|n| (n.role, n.name.as_str(), n.states.selected))
            .collect::<Vec<_>>(),
        [
            (nk_a11y::Role::Tab, "Home", false),
            (nk_a11y::Role::Tab, "Documents", true),
            (nk_a11y::Role::Tab, "Music", false),
        ]
    );
    assert!(
        tabs[0].children.is_empty(),
        "a fixed tab has no close button"
    );
    let close = &t.nodes[&tabs[2].children[0]];
    assert_eq!(
        (close.role, close.name.as_str()),
        (nk_a11y::Role::Button, "Close Music")
    );
    let keys = s.semantic_keys();
    let a = s.request(&keys[&tabs[0].id].clone(), true).unwrap();
    assert_eq!(
        (a.action.as_str(), a.value),
        ("choose", Some(Value::Text("home".into())))
    );
    let a = s.request(&keys[&close.id].clone(), true).unwrap();
    assert_eq!(
        (a.action.as_str(), a.value),
        ("close", Some(Value::Text("music".into())))
    );
    // The page on show is under the strip, as a reader walks it.
    assert!(
        t.nodes
            .values()
            .any(|n| n.name == "Documents" && n.role == nk_a11y::Role::TextInput)
    );
}

#[test]
fn a_hidden_page_keeps_its_field_and_a_closed_one_comes_back_new() {
    let mut s = ViewState::new(100);
    lay(&mut s, &view(&ALL, "docs", true));
    let field = s.component_instance(&Key::from("field/docs"));
    assert_ne!(field, 0);
    lay(&mut s, &view(&ALL, "music", true));
    assert!(s.rect(&"field/docs".into()).is_none(), "hidden: not placed");
    lay(&mut s, &view(&ALL, "docs", true));
    assert_eq!(
        s.component_instance(&Key::from("field/docs")),
        field,
        "kept while hidden"
    );
    // Closed, then opened again: a new page.
    lay(&mut s, &view(&["home", "music"], "music", true));
    lay(&mut s, &view(&ALL, "docs", true));
    assert_ne!(s.component_instance(&Key::from("field/docs")), field);
}

#[test]
#[should_panic(expected = "which is not one of its tabs")]
fn a_view_showing_a_tab_it_does_not_have_reports_it() {
    let _ = Node::from(TabView::new(
        "tv",
        "Places",
        vec![Tab::new(
            "home",
            "Home",
            Label::new("l", "x", crate::TypeStyle::BODY),
        )],
        "nowhere",
        "choose",
    ));
}
