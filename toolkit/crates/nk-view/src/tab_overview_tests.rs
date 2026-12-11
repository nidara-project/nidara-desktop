// SPDX-License-Identifier: LGPL-3.0-or-later
//! `nk::TabOverview` (VIEW.md §30): every tab as a card in the view's place, the strip out of
//! the way; choosing and closing a card by pointer, keys and reader; the search.
use crate::{assemblies::*, components::*, *};
use std::time::Instant;

const TITLES: [(&str, &str); 3] = [("home", "Home"), ("docs", "Documents"), ("music", "Music")];

/// The view with every tab, `docs` on show, its overview open or not with `query` typed.
fn view(open: bool, query: &str) -> Node {
    let tabs = TITLES
        .iter()
        .map(|&(k, title)| {
            let tab = if k == "docs" {
                Tab::new(k, title, Column::new("page/docs", vec![]))
            } else {
                Tab::lazy(k, title)
            };
            if k == "home" { tab.fixed() } else { tab }
        })
        .collect();
    TabView::new("tv", "Places", tabs, "docs", "choose")
        .close("close", "Close")
        .overview(
            TabOverview::new(open, "toggle", "Open tabs")
                .new_tab("new", "New tab")
                .search("search", query, "Search tabs", "Clear search")
                .no_matches("No tabs found"),
        )
        .into()
}

fn lay(s: &mut ViewState, n: &Node) {
    s.layout(
        n,
        (640., 400.),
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

fn card(i: usize) -> Key {
    format!("tv/overview/grid/card/{i}").into()
}

fn centre(r: Rect) -> (f64, f64) {
    (r[0] + r[2] / 2., r[1] + r[3] / 2.)
}

fn key(sym: u32) -> nk_wayland::Key {
    nk_wayland::Key {
        serial: None,
        sym,
        text: String::new(),
        shift: false,
        ctrl: false,
        alt: false,
    }
}

#[test]
fn open_it_takes_the_pages_place_with_a_card_per_tab_in_columns() {
    let mut s = ViewState::new(100);
    lay(&mut s, &view(false, ""));
    assert!(s.rect(&card(0)).is_none(), "closed: no cards");
    assert!(s.rect(&"tv/tabs/tab/0".into()).is_some());
    assert!(
        s.rect(&"tv/tabs/reveal".into()).is_some_and(|r| r[3] >= 1.),
        "the strip shows in its reveal"
    );
    lay(&mut s, &view(true, ""));
    let cards: Vec<Rect> = (0..3).map(|i| s.rect(&card(i)).unwrap()).collect();
    // 640 wide at 220 a card: two across, the third under the first.
    assert!(cards[1][0] > cards[0][0] && (cards[1][1] - cards[0][1]).abs() < 1.);
    assert!(cards[2][1] > cards[0][1] && (cards[2][0] - cards[0][0]).abs() < 1.);
    assert!(
        (cards[1][2] - cards[0][2]).abs() < 1.,
        "one width: {cards:?}"
    );
    assert!(s.rect(&"page/docs".into()).is_none(), "the page is hidden");
    assert!(
        s.rect(&format!("{}/close", card(0).0).into()).is_none(),
        "a fixed tab's card has no close button"
    );
    assert!(s.rect(&format!("{}/close", card(1).0).into()).is_some());
    // Once its reveal has closed, the strip is out of the way.
    s.layout(
        &view(true, ""),
        (640., 400.),
        1.,
        crate::tests::tokens().with_types(&crate::tests::types()),
        &mut crate::tests::backend(),
        Instant::now() + std::time::Duration::from_secs(2),
    );
    let strip = s.rect(&"tv/tabs/reveal".into());
    assert!(
        strip.is_none_or(|r| r[3] < 1.),
        "the strip is out of the way: {strip:?}"
    );
}

#[test]
fn the_search_keeps_the_tabs_whose_title_has_every_word() {
    let mut s = ViewState::new(100);
    lay(&mut s, &view(true, "MU"));
    assert!(s.rect(&card(0)).is_some() && s.rect(&card(1)).is_none());
    assert_eq!(
        s.text()
            .get(&Key::from(format!("{}/title", card(0).0)))
            .map(|t| t.shown.as_str()),
        Some("Music")
    );
    lay(&mut s, &view(true, "pictures"));
    assert!(s.rect(&card(0)).is_none());
    assert!(s.rect(&"tv/overview/grid/none".into()).is_some());
}

#[test]
fn a_card_is_chosen_on_release_and_closed_by_its_button() {
    let mut s = ViewState::new(100);
    lay(&mut s, &view(true, ""));
    let (x, y) = centre(s.rect(&card(2)).unwrap());
    s.pointer_motion(x, y);
    assert!(
        s.button(true, Instant::now()).is_none(),
        "nothing on the press"
    );
    let a = s.button(false, Instant::now()).expect("chosen on release");
    assert_eq!(
        (a.action.as_str(), a.value),
        ("choose", Some(Value::Text("music".into())))
    );
    let (x, y) = centre(s.rect(&format!("{}/close", card(1).0).into()).unwrap());
    s.pointer_motion(x, y);
    s.button(true, Instant::now());
    let a = s.button(false, Instant::now()).expect("closed on release");
    assert_eq!(
        (a.action.as_str(), a.value),
        ("close", Some(Value::Text("docs".into())))
    );
}

#[test]
fn from_the_keys_the_arrows_walk_the_grid_enter_chooses_delete_closes_escape_leaves() {
    let mut s = ViewState::new(100);
    lay(&mut s, &view(true, ""));
    s.request(&card(1), false);
    let (_, a) = s.key_event(&key(0xffff));
    assert_eq!(
        a.map(|a| (a.action, a.value)),
        Some(("close".into(), Some(Value::Text("docs".into()))))
    );
    let (_, a) = s.key_event(&key(0xff1b));
    assert_eq!(
        a.map(|a| (a.action, a.value)),
        Some(("toggle".into(), Some(Value::Bool(false))))
    );
    // Down: the card under it, in the next row.
    s.request(&card(0), false);
    s.key(KeyInput::Down);
    assert_eq!(s.focus(), Some(&card(2)));
    let a = s.key(KeyInput::Activate).expect("Enter chooses");
    assert_eq!(a.value, Some(Value::Text("music".into())));
}

#[test]
fn the_cards_are_one_tab_stop_and_the_keys_pass_their_close_buttons_by() {
    let mut s = ViewState::new(100);
    lay(&mut s, &view(true, ""));
    // From the new-tab button, Tab lands on the card on show.
    s.request(&"tv/overview/grid/new".into(), false);
    s.key(KeyInput::Tab);
    assert_eq!(s.focus(), Some(&card(1)));
    // The next stop is neither another card nor a close button.
    s.key(KeyInput::Tab);
    let next = s.focus().cloned().unwrap();
    assert!(
        !next.0.starts_with("tv/overview/grid/card/"),
        "{next:?} is a card or its close button"
    );
    s.key(KeyInput::ShiftTab);
    assert_eq!(s.focus(), Some(&card(1)));
}

#[test]
fn a_reader_hears_a_list_of_tabs_the_shown_one_selected_each_with_its_close_button() {
    let mut s = ViewState::new(100);
    lay(&mut s, &view(true, ""));
    let t = s.semantics(nk_a11y::Node::new(1, nk_a11y::Role::Window, "Test"), 2);
    let list = t
        .nodes
        .values()
        .find(|n| n.name == "Open tabs")
        .expect("the grid is a list");
    let cards: Vec<&nk_a11y::Node> = list
        .children
        .iter()
        .map(|id| &t.nodes[id])
        .filter(|n| n.role == nk_a11y::Role::Option)
        .collect();
    assert_eq!(
        cards
            .iter()
            .map(|n| (n.name.as_str(), n.states.selected))
            .collect::<Vec<_>>(),
        [("Home", false), ("Documents", true), ("Music", false)]
    );
    let close = &t.nodes[&cards[2].children[0]];
    assert_eq!(
        (close.role, close.name.as_str()),
        (nk_a11y::Role::Button, "Close Music")
    );
    let keys = s.semantic_keys();
    let a = s.request(&keys[&close.id].clone(), true).unwrap();
    assert_eq!(
        (a.action.as_str(), a.value),
        ("close", Some(Value::Text("music".into())))
    );
}

#[test]
fn the_tab_button_reports_its_action() {
    let mut s = ViewState::new(100);
    lay(
        &mut s,
        &crate::TabButton::new("all", "View open tabs", 3, "toggle").into(),
    );
    assert_eq!(
        s.text()
            .get(&Key::from("all/count"))
            .map(|t| t.shown.as_str()),
        Some("3")
    );
    let (x, y) = centre(s.rect(&"all".into()).unwrap());
    s.pointer_motion(x, y);
    s.button(true, Instant::now());
    let a = s.button(false, Instant::now()).unwrap();
    assert_eq!(a.action, "toggle");
}
