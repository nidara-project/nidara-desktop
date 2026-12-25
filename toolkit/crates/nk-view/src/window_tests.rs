// SPDX-License-Identifier: LGPL-3.0-or-later
//! The window's own layout and picture cache, without a display.
use super::*;
use crate::{Column, testing::window};

#[path = "close_tests.rs"]
mod close;

fn show(w: &mut Window, groups: Vec<Node>) {
    w.show(WindowContent {
        sidebar: Node::spacer("unused"),
        content: Column::new("groups", groups).into(),
        title: "Test".into(),
        header: None,
        can_back: false,
        can_forward: false,
        foot: None,
    });
    assert!(
        page_ref!(w).component_errors().is_empty(),
        "{:?}",
        page_ref!(w).component_errors()
    );
}

#[test]
fn the_menu_bar_stays_above_scrolling_content_and_counts_towards_fit() {
    let mut w = window();
    let content = Node::column("long", vec![]).height(1600.);
    let height = w.fit_height(420, 1., &content);
    w.set_menu_bar(Some(crate::PopoverMenuBar::new("Commands").menu(
        "file",
        "_File",
        vec![crate::menu::Item::action("new", "New", "create")],
    )));
    assert!(w.fit_height(420, 1., &content) > height);
    show(&mut w, vec![content]);
    let rect = page_ref!(w).rect(&"file".into()).unwrap();
    assert!(rect[1] >= w.look.frame.band);
    assert!(page!(w).scroll_region(&Window::CONTENT.into(), ScrollBy::Pixels(160.)));
    assert_eq!(page_ref!(w).rect(&"file".into()).unwrap(), rect);
    w.to_top();
    w.set_page_fills_window(true);
    let fill = page_ref!(w).rect(&"groups".into()).unwrap();
    assert!((fill[1] + fill[3] - w.size.1).abs() <= 1., "{fill:?}");
    w.set_menu_bar(None);
    assert!(page_ref!(w).rect(&"file".into()).is_none());
}

#[test]
fn menu_selections_belong_to_one_window_and_one_revision() {
    use crate::menu::{Item, Model};
    let build = |name: &str, enabled: bool| {
        Model::new("Commands").menu(
            "file",
            "_File",
            vec![
                Item::action("save", "Save", name).enabled(enabled),
                Item::separator("gap"),
            ],
        )
    };
    let mut w = window();
    let mut other = window();
    let save = |w: &Window, s: &crate::menu::Snapshot| {
        w.resolve_menu_command(s, &"file".into(), &"save".into())
    };
    w.set_menu_bar(Some(build("local-save", true)));
    let first = w.menu_snapshot().unwrap();
    other.set_menu_bar(Some(build("local-save", true)));
    assert!(save(&other, &first).is_none());
    w.set_menu_bar(Some(build("local-save", true)));
    assert_eq!(save(&w, &first).unwrap().action, "local-save");
    assert!(
        w.resolve_menu_command(&first, &"edit".into(), &"save".into())
            .is_none()
    );
    assert!(
        w.resolve_menu_command(&first, &"file".into(), &"gap".into())
            .is_none()
    );
    w.set_menu_bar(Some(build("save-copy", true)));
    let second = w.menu_snapshot().unwrap();
    assert_eq!(
        serde_json::to_value(first.model()).unwrap(),
        serde_json::to_value(second.model()).unwrap()
    );
    assert!(save(&w, &first).is_none());
    assert_eq!(save(&w, &second).unwrap().action, "save-copy");
    w.set_menu_bar(None);
    assert!(save(&w, &second).is_none());
    w.set_menu_bar(Some(build("save-copy", true)));
    assert!(save(&w, &second).is_none());
    w.set_menu_bar(Some(build("save-copy", false)));
    assert!(save(&w, &w.menu_snapshot().unwrap()).is_none());
}

/// The header's edge effect is on what has gone under it, and never there at rest.
#[test]
fn a_headers_edge_effect_comes_in_with_the_scroll() {
    let f = window().look.frame;
    assert_eq!(f.edge(0.), 0.);
    assert!(f.graded(400., 76., 1., 0.).is_empty());
    assert_eq!(f.fade(0., false), (0., 0.));
    let half = f.edge(f.content_gap / 2.);
    assert!(half > 0. && half < 1.);
    assert_eq!(f.edge(f.content_gap), 1.);
    assert_eq!(f.edge(4000.), 1.);
    assert!(f.fade(1., true).0 < f.fade(1., false).0);
}

/// A page to the edges takes the window's whole height, the header's band included.
#[test]
fn a_page_to_the_edges_goes_under_the_header() {
    let mut w = window().with_page_to_edges();
    show(&mut w, vec![Node::column("rows", vec![]).height(40.)]);
    let page = page_ref!(w).rect(&"groups".into()).unwrap();
    assert_eq!((page[1], page[3]), (0., w.size.1));
}

/// A header of the app's own is worked from the keyboard: Tab goes on from the page to it,
/// and back.
#[test]
fn tab_goes_between_the_page_and_the_headers_own_controls() {
    let mut w = window();
    let button = |key: &str| Node::button(key, key, key, crate::TypeStyle::BODY);
    w.show(WindowContent {
        sidebar: Node::spacer("unused"),
        content: Column::new("groups", vec![button("in-page")]).into(),
        title: "Test".into(),
        header: Some(button("in-header")),
        can_back: false,
        can_forward: false,
        foot: None,
    });
    assert!(band_ref!(w).rect(&"in-header".into()).is_some());
    assert!(page!(w).focus_first_under(&"in-page".into()));
    w.give_keys(w.page_view);
    let tab = |shift| nk_wayland::Key {
        serial: None,
        sym: 0xff09,
        text: String::new(),
        shift,
        ctrl: false,
        alt: false,
    };
    assert!(w.tab_across(&tab(false)));
    assert_eq!(w.views.focused(), Some(w.band_view));
    assert!(
        w.tab_across(&tab(true)),
        "Tab arrived at the band's first stop"
    );
    assert_eq!(w.views.focused(), Some(w.page_view));
    assert_eq!(page_ref!(w).focus(), Some(&"in-page".into()));
}
