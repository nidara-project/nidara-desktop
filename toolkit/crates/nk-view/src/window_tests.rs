// SPDX-License-Identifier: LGPL-3.0-or-later
//! The window's own layout and picture cache, without a display.
use super::*;
use crate::{Column, Tab, TabView, Widget, assemblies::TabOverview, components::thumbnail_id};

#[path = "close_tests.rs"]
mod close;

pub(super) fn window() -> Window {
    let glass =
        serde_json::from_str(include_str!("../../nk-platform/tests/fixtures/glass.json")).unwrap();
    let look = WindowStyle {
        tokens: crate::tests::tokens(),
        types: crate::tests::types(),
        panel: PanelMaterial::load(glass, true, false).unwrap(),
        frame: crate::tests::frame_style(),
        background: [0.; 3],
        dark: true,
    };
    let mut w = Window::new(
        look,
        "Test",
        Box::new(crate::tests::backend()),
        crate::painted_tests::glyphs(),
        true,
    );
    w.size = (820., 960.);
    w
}

fn show(w: &mut Window, groups: Vec<Node>) {
    w.show(WindowContent {
        sidebar: Node::spacer("unused"),
        content: Column::new("groups", groups).into(),
        title: "Test".into(),
        can_back: false,
        can_forward: false,
    });
    assert!(
        page_ref!(w).component_errors().is_empty(),
        "{:?}",
        page_ref!(w).component_errors()
    );
}

fn group(id: &str, open: bool, query: &str) -> Node {
    let page = Column::new(format!("{id}/content"), vec![]).height(160.);
    let tabs = vec![
        Tab::lazy("other", "Other"),
        Tab::new("doc", "Document", page),
    ];
    TabView::new(id, id, tabs, "doc", "choose")
        .overview(
            TabOverview::new(open, "toggle", "Open tabs").search("find", query, "Find", "Clear"),
        )
        .into()
}

#[test]
fn opening_the_first_group_does_not_focus_the_last_groups_card() {
    let mut w = window();
    show(
        &mut w,
        vec![group("one", false, ""), group("two", false, "")],
    );
    show(
        &mut w,
        vec![group("one", false, ""), group("two", true, "")],
    );
    assert_eq!(
        page_ref!(w).focus(),
        Some(&"two/overview/grid/card/1".into())
    );
    let id = |group: &str| thumbnail_id(&group.into(), &"doc".into());
    let second = w.glyphs.picture(&id("two")).unwrap();
    assert!(w.glyphs.picture(&id("one")).is_none());
    // The filter changes the selected card's position. The other overview is still open.
    show(
        &mut w,
        vec![group("one", true, "doc"), group("two", true, "")],
    );
    assert_eq!(
        page_ref!(w).focus(),
        Some(&"one/overview/grid/card/0".into())
    );
    assert!(w.glyphs.picture(&id("one")).is_some());
    assert!(std::sync::Arc::ptr_eq(
        &second,
        &w.glyphs.picture(&id("two")).unwrap()
    ));
    show(&mut w, vec![group("two", true, "")]);
    assert!(w.glyphs.picture(&id("one")).is_none());
    assert!(w.glyphs.picture(&id("two")).is_some());
}

#[test]
fn private_node_names_can_change_between_capture_and_focus() {
    let mut w = window();
    w.scale = 1.25;
    // Rename the widget's internal nodes together with its declarations. Even the
    // source name changes between trees. Only the group and page identities last.
    let renamed = |open, source: &str| {
        let tree = serde_json::to_string(&group("one", open, ""))
            .unwrap()
            .replace("one/tabs", "choices")
            .replace("one/pages", source)
            .replace("one/overview/grid", "items");
        serde_json::from_str::<Node>(&tree).unwrap()
    };
    show(&mut w, vec![renamed(false, "old-body")]);
    show(&mut w, vec![renamed(true, "new-body")]);
    let picture = w
        .glyphs
        .picture(&thumbnail_id(&"one".into(), &"doc".into()))
        .unwrap();
    let t = &w.look.tokens.tabs;
    assert_eq!(
        picture.size(),
        (
            (t.card_width * w.scale).round() as u16,
            (t.card_width * t.thumbnail_ratio * w.scale).round() as u16
        )
    );
    assert_eq!(page_ref!(w).focus(), Some(&"items/card/1".into()));
}

#[test]
fn simultaneous_openings_prefer_the_focused_group_and_relayouts_keep_focus() {
    let mut w = window();
    show(
        &mut w,
        vec![group("one", false, ""), group("two", false, "")],
    );
    assert!(w.focus_first_under("two"));
    show(&mut w, vec![group("one", true, ""), group("two", true, "")]);
    assert_eq!(
        page_ref!(w).focus(),
        Some(&"two/overview/grid/card/1".into())
    );
    assert!(w.focus_first_under("two/overview/grid/card/0"));
    w.lay(Instant::now());
    assert_eq!(
        page_ref!(w).focus(),
        Some(&"two/overview/grid/card/0".into())
    );
    // No target for a filtered-out selection. Do not borrow the other group's.
    show(
        &mut w,
        vec![group("one", false, ""), group("two", true, "")],
    );
    show(
        &mut w,
        vec![group("one", true, "Other"), group("two", true, "")],
    );
    assert_eq!(
        page_ref!(w).focus(),
        Some(&"two/overview/grid/card/0".into())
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
