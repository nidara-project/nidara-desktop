// SPDX-License-Identifier: LGPL-3.0-or-later
//! `nk::WindowChooser` (VIEW.md §31): rows of at most the tokens' columns, the arrows walking
//! them, a choice reporting its window, and a reader hearing a list of buttons.
use crate::{assemblies::*, *};
use nk_view::{making::Make, *};
use std::time::Instant;

fn view(n: usize) -> Node {
    let windows = (0..n)
        .map(|i| WindowEntry::new(format!("Window {i}"), (i % 2 == 0).then(|| format!("p{i}"))))
        .collect();
    WindowChooser::new("wc", "Files", "window", windows, Some("icon".into())).into()
}

fn lay(s: &mut ViewState, n: &Node) {
    s.layout(
        n,
        (1200., 700.),
        1.,
        nk_view::testing::tokens().with_types(&nk_view::testing::types()),
        &mut nk_view::testing::backend(),
        Instant::now(),
    );
    assert!(
        s.component_errors().is_empty(),
        "{:?}",
        s.component_errors()
    );
}

fn tile(i: usize) -> Key {
    format!("wc/window/{i}").into()
}

#[test]
fn it_lays_at_most_the_tokens_columns_and_grows_in_rows() {
    let tokens = nk_view::testing::tokens();
    let c = tokens.chooser();
    let mut s = ViewState::new(100);
    lay(&mut s, &view(6));
    let r: Vec<Rect> = (0..6).map(|i| s.rect(&tile(i)).unwrap()).collect();
    // Four across, then a second row under the first.
    assert!((0..4).all(|i| r[i][1] == r[0][1]));
    assert!(r[4][1] > r[0][1] && r[4][0] == r[0][0] && r[5][1] == r[4][1]);
    assert_eq!(r[0][2], c.picture.0 + 2. * c.padding);
    // The picture's box is inside the padding, so two pictures never touch.
    let art = s.rect(&"wc/window/0/art".into()).unwrap();
    assert_eq!(
        art,
        [
            r[0][0] + c.padding,
            r[0][1] + c.padding,
            c.picture.0,
            c.picture.1
        ]
    );
    assert_eq!(
        widgets::WindowChooser::width(&tokens, 6),
        4. * r[0][2],
        "the width the dock asks its popover for is the row's"
    );
    assert_eq!(widgets::WindowChooser::width(&tokens, 2), 2. * r[0][2]);
}

#[test]
fn a_page_narrower_than_the_row_gets_fewer_columns() {
    let tokens = nk_view::testing::tokens();
    let mut s = ViewState::new(100);
    let wide = widgets::WindowChooser::width(&tokens, 3);
    for (width, across) in [(wide, 3), (wide - 1., 2), (10., 1)] {
        s.layout(
            &view(6),
            (width, 700.),
            1.,
            tokens.with_types(&nk_view::testing::types()),
            &mut nk_view::testing::backend(),
            Instant::now(),
        );
        let top = s.rect(&tile(0)).unwrap()[1];
        let first = (0..6).filter(|i| s.rect(&tile(*i)).unwrap()[1] == top);
        assert_eq!(first.count(), across, "{width} px");
    }
}

#[test]
fn an_app_can_ask_for_fewer_across_and_the_arrows_follow() {
    let windows = (0..6)
        .map(|i| WindowEntry::new(format!("Window {i}"), None))
        .collect();
    let view: Node = WindowChooser::new("wc", "Files", "window", windows, None)
        .columns(3)
        .into();
    let mut s = ViewState::new(100);
    lay(&mut s, &view);
    let r = |i| s.rect(&tile(i)).unwrap();
    assert!(r(2)[1] == r(0)[1] && r(3)[1] > r(0)[1] && r(3)[0] == r(0)[0]);
    s.request(&tile(1), false);
    s.key(KeyInput::Down);
    assert_eq!(s.focus(), Some(&tile(4)));
}

#[test]
fn the_arrows_walk_the_rows_and_enter_chooses_the_window() {
    let mut s = ViewState::new(100);
    lay(&mut s, &view(6));
    s.request(&tile(0), false);
    assert_eq!(s.focus(), Some(&tile(0)));
    s.key(KeyInput::Right);
    assert_eq!(s.focus(), Some(&tile(1)));
    s.key(KeyInput::Down);
    assert_eq!(s.focus(), Some(&tile(5)));
    let a = s.key(KeyInput::Activate).unwrap();
    assert_eq!(
        (a.action.as_str(), a.value),
        ("window", Some(Value::Index(5)))
    );
}

#[test]
fn a_reader_hears_a_list_of_buttons_named_by_the_windows() {
    let mut s = ViewState::new(100);
    lay(&mut s, &view(3));
    let t = s.semantics(nk_a11y::Node::new(1, nk_a11y::Role::Window, "Test"), 2);
    let list = t
        .nodes
        .values()
        .find(|n| n.name == "Files" && n.role == nk_a11y::Role::ListBox)
        .expect("a list named by the app");
    let mut names = vec![];
    let mut walk = list.children.clone();
    while let Some(id) = walk.pop() {
        let n = &t.nodes[&id];
        if n.role == nk_a11y::Role::Button {
            names.push(n.name.clone());
        }
        walk.extend(n.children.iter().copied());
    }
    names.sort();
    assert_eq!(names, ["Window 0", "Window 1", "Window 2"]);
}

#[test]
fn a_window_without_a_title_is_named_by_its_app() {
    let mut s = ViewState::new(100);
    let windows = vec![
        WindowEntry::new("  ", None),
        WindowEntry::new("Downloads", None),
    ];
    lay(
        &mut s,
        &WindowChooser::new("wc", "Files", "window", windows, None).into(),
    );
    let t = s.semantics(nk_a11y::Node::new(1, nk_a11y::Role::Window, "Test"), 2);
    let mut names: Vec<&str> = t
        .nodes
        .values()
        .filter(|n| n.role == nk_a11y::Role::Button)
        .map(|n| n.name.as_str())
        .collect();
    names.sort();
    assert_eq!(names, ["Downloads", "Files"]);
}

#[test]
fn a_chooser_that_marks_is_a_list_of_options_its_mark_selected() {
    let mut s = ViewState::new(100);
    let windows = (0..3)
        .map(|i| WindowEntry::new(format!("Window {i}"), None))
        .collect();
    lay(
        &mut s,
        &WindowChooser::new("wc", "Screens", "screen", windows, None)
            .marking(Some(1))
            .into(),
    );
    let t = s.semantics(nk_a11y::Node::new(1, nk_a11y::Role::Window, "Test"), 2);
    let mut options: Vec<(&str, bool)> = t
        .nodes
        .values()
        .filter(|n| n.role == nk_a11y::Role::Option)
        .map(|n| (n.name.as_str(), n.states.selected))
        .collect();
    options.sort();
    assert_eq!(
        options,
        [("Window 0", false), ("Window 1", true), ("Window 2", false)]
    );
    assert!(
        !t.nodes.values().any(|n| n.role == nk_a11y::Role::Button),
        "no tile is a button that takes its window"
    );
    // Choosing reports the window, as the menu does: the app marks it.
    s.request(&tile(2), false);
    let a = s.key(KeyInput::Activate).unwrap();
    assert_eq!(
        (a.action.as_str(), a.value),
        ("screen", Some(Value::Index(2)))
    );
}

#[test]
fn a_menu_of_windows_marks_nothing() {
    let mut s = ViewState::new(100);
    lay(&mut s, &view(3));
    let t = s.semantics(nk_a11y::Node::new(1, nk_a11y::Role::Window, "Test"), 2);
    assert!(t.nodes.values().all(|n| !n.states.selected));
}

#[test]
fn a_dialog_wraps_the_marking_grid_and_scrolls_to_the_last_row() {
    let mut s = ViewState::new(100);
    let windows = (0..10)
        .map(|i| WindowEntry::new(format!("Window {i}"), None))
        .collect();
    let chooser = WindowChooser::new("wc", "Windows", "select", windows, None).marking(None);
    let root = Node::scroll("dialog/scroll", chooser.into());
    s.layout(
        &root,
        (800., 320.),
        1.,
        nk_view::testing::tokens().with_types(&nk_view::testing::types()),
        &mut nk_view::testing::backend(),
        Instant::now(),
    );
    // The dialog caps the view at 800 px. Four 208 px tiles cannot fit.
    assert!(s.rect(&tile(3)).unwrap()[1] > s.rect(&tile(0)).unwrap()[1]);
    s.request(&tile(0), false);
    for i in [3, 6, 9] {
        assert!(s.key(KeyInput::Down).is_none());
        assert_eq!(s.focus(), Some(&tile(i)));
    }
    assert!(s.scroll_offset(&"dialog/scroll".into()).unwrap() > 0.);
    let tree = s.semantics(nk_a11y::Node::new(1, nk_a11y::Role::Dialog, "Test"), 2);
    assert!(tree.nodes.values().all(|n| !n.states.selected));
    let (handled, action) = s.enter();
    assert!(handled);
    assert_eq!(action.unwrap().value, Some(Value::Index(9)));
}

fn icons(n: usize, chosen: usize) -> Node {
    let icons = (0..n)
        .map(|i| IconEntry::new(format!("App {i}"), format!("a{i}")))
        .collect();
    IconChooser::new("ic", "Applications", "app", icons, chosen).into()
}

#[test]
fn icons_go_on_in_rows() {
    let t = nk_view::testing::tokens().chooser();
    let side = t.icon + 2. * t.icon_padding;
    let mut s = ViewState::new(100);
    lay(&mut s, &icons(4, 1));
    let r = |s: &ViewState, i: usize| s.rect(&format!("ic/icon/{i}").into()).unwrap();
    assert!((0..4).all(|i| r(&s, i)[1] == r(&s, 0)[1] && r(&s, i)[2] == side));
    let across = (1200. / side).floor() as usize;
    lay(&mut s, &icons(across + 1, 0));
    assert_eq!(r(&s, across)[0], r(&s, 0)[0]);
    assert_eq!(r(&s, across)[1], r(&s, 0)[1] + side);
}

#[test]
fn a_reader_hears_which_icon_is_chosen() {
    let mut s = ViewState::new(100);
    lay(&mut s, &icons(3, 2));
    let tree = s.semantics(nk_a11y::Node::new(1, nk_a11y::Role::Window, "Test"), 10);
    let chosen: Vec<_> = tree
        .nodes
        .values()
        .filter(|n| n.states.selected)
        .map(|n| n.name.clone())
        .collect();
    assert_eq!(chosen, ["App 2"]);
}

#[test]
fn a_row_of_desktops_goes_to_one_and_says_where_its_pictures_go() {
    let tokens = nk_view::testing::tokens();
    let c = tokens.chooser();
    let size = widgets::DesktopChooser::picture_size(&tokens, 5, (1920., 1080.), 1800.);
    assert_eq!(
        size,
        ((c.desktop_height * 16. / 9.).floor(), c.desktop_height)
    );
    let (w, h) = widgets::DesktopChooser::picture_size(&tokens, 5, (1920., 1080.), 600.);
    assert_eq!(w, 120. - 2. * c.padding, "less where the row would not fit");
    assert_eq!(h, (w * 9. / 16.).round());
    let desktops = (1..=5)
        .map(|n| DesktopEntry::new(format!("Desktop {n}")).icon("nd-window-tiling", "Tiling"))
        .collect();
    let view: Node = DesktopChooser::new("dc", "Desktops", "desktop", desktops, 1, size)
        .target(Some(3))
        .into();
    let mut s = ViewState::new(100);
    lay(&mut s, &view);
    let art: Vec<Rect> = (0..5)
        .map(|n| {
            s.rect(&widgets::DesktopChooser::picture_key("dc", n))
                .unwrap()
        })
        .collect();
    assert!(
        art.iter()
            .all(|r| (r[2], r[3], r[1]) == (size.0, size.1, art[0][1])),
        "{size:?} {art:?}"
    );
    assert_eq!(art[1][0] - art[0][0], size.0 + 2. * c.padding);
    s.pointer_motion(art[2][0] + 5., art[2][1] + 5.);
    s.button(true, Instant::now());
    let a = s.button(false, Instant::now()).unwrap();
    assert_eq!(
        (a.action.as_str(), a.value),
        ("desktop", Some(Value::Index(2)))
    );
}
