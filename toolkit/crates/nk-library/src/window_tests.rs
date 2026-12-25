// SPDX-License-Identifier: LGPL-3.0-or-later
//! The sidebar's layout and the tab overview in a window, without a display.
use crate::{assemblies::*, *};
use nk_view::{making::Make, testing::*, *};
use std::time::Instant;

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
        w.page_state().component_errors().is_empty(),
        "{:?}",
        w.page_state().component_errors()
    );
}

fn group(id: &str, open: bool, query: &str) -> Node {
    let page = Column::new(format!("{id}/content"), vec![]).height(160.);
    let tabs = vec![
        Tab::lazy("other", "Other"),
        Tab::new("doc", "Document", page),
    ];
    TabOverview::new(open, "toggle", "Open tabs")
        .search("find", query, "Find", "Clear")
        .over(TabView::new(id, id, tabs, "doc", "choose"))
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
        w.page_state().focus(),
        Some(&"two/overview/grid/card/1".into())
    );
    let id = |group: &str| nk_view::testing::thumbnail_id(&group.into(), &"doc".into());
    let second = w.held_picture(&id("two")).unwrap();
    assert!(w.held_picture(&id("one")).is_none());
    // The filter changes the selected card's position. The other overview is still open.
    show(
        &mut w,
        vec![group("one", true, "doc"), group("two", true, "")],
    );
    assert_eq!(
        w.page_state().focus(),
        Some(&"one/overview/grid/card/0".into())
    );
    assert!(w.held_picture(&id("one")).is_some());
    assert!(std::sync::Arc::ptr_eq(
        &second,
        &w.held_picture(&id("two")).unwrap()
    ));
    show(&mut w, vec![group("two", true, "")]);
    assert!(w.held_picture(&id("one")).is_none());
    assert!(w.held_picture(&id("two")).is_some());
}

#[test]
fn private_node_names_can_change_between_capture_and_focus() {
    let mut w = window();
    w.resize(w.size(), 1.25);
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
        .held_picture(&nk_view::testing::thumbnail_id(
            &"one".into(),
            &"doc".into(),
        ))
        .unwrap();
    let t = &w.look().tokens.tabs;
    assert_eq!(
        picture.size(),
        (
            (t.card_width * 1.25).round() as u16,
            (t.card_width * t.thumbnail_ratio * 1.25).round() as u16
        )
    );
    assert_eq!(w.page_state().focus(), Some(&"items/card/1".into()));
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
        w.page_state().focus(),
        Some(&"two/overview/grid/card/1".into())
    );
    assert!(w.focus_first_under("two/overview/grid/card/0"));
    w.lay_now();
    assert_eq!(
        w.page_state().focus(),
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
        w.page_state().focus(),
        Some(&"two/overview/grid/card/0".into())
    );
}

#[test]
fn standalone_page_has_no_sidebar_or_history_and_restores_the_split_layout() {
    let mut w = window().with_sidebar(SidebarLabels::default());
    let wide = w.look().frame.sidebar + w.look().frame.content;
    let resize = |w: &mut Window, width: f64| {
        w.resize((width, w.size().1), 1.);
        let frame = w.look().frame.clone();
        w.edit_layout::<SidebarLayout>(|l| WindowLayout::adapt(l, width, &frame));
    };
    w.set_navigation_visible(false);
    resize(&mut w, wide);
    show(&mut w, vec![]);
    let has_toggle = |w: &Window| w.band_state().rect(&"band/sidebar".into()).is_some();
    assert!(!w.sidebar_open());
    assert!(!has_toggle(&w));
    assert_eq!(w.page_state().rect(&Window::CONTENT.into()).unwrap()[0], 0.);
    w.set_navigation_visible(true);
    show(&mut w, vec![]);
    assert!(w.sidebar_open());
    assert!(has_toggle(&w));
    assert!(!w.layout_animating(Instant::now()));
    assert_eq!(
        w.page_state()
            .rect(&nk_view::WindowChromeStyle::PAGE.into())
            .unwrap()[0],
        w.look().frame.sidebar
    );
    w.set_navigation_visible(false);
    resize(&mut w, wide - 1.);
    w.set_navigation_visible(true);
    show(&mut w, vec![]);
    assert!(!w.sidebar_open());
    assert!(has_toggle(&w));
}

#[test]
fn restoring_navigation_slides_once_even_when_the_page_rebuilds() {
    let w = window();
    let mut layout = SidebarLayout::new(SidebarLabels::default());
    let f = &w.look().frame;
    let motion = &w.look().tokens.motion;
    let now = Instant::now();
    let at = |now| LayoutTime {
        now,
        motion,
        reduced: false,
    };
    WindowLayout::adapt(&mut layout, f.sidebar + f.content, f);
    layout.set_navigation(false, at(now));
    layout.set_navigation(true, at(now));
    assert_eq!(layout.page_room(f, at(now)), 0.);
    let half = now + motion.base / 2;
    layout.set_navigation(true, at(half));
    let room = layout.page_room(f, at(half));
    assert!(room > 0. && room < f.sidebar);
    assert_eq!(layout.page_room(f, at(now + motion.base)), f.sidebar);
}

#[test]
fn sidebar_toggle_can_stand_alone_without_history() {
    let mut w = window()
        .with_layout(SidebarLayout::new(SidebarLabels::default()).without_history_buttons());
    for visible in [true, false, true] {
        w.set_navigation_visible(visible);
        show(&mut w, vec![]);
        let band = w.band_state();
        assert_eq!(band.rect(&"band/sidebar".into()).is_some(), visible);
        assert!(band.rect(&"band/back".into()).is_none());
        assert!(band.rect(&"band/forward".into()).is_none());
    }
}

#[test]
fn a_windows_messages_stay_at_its_foot_over_a_short_or_a_long_page() {
    let page = |height: f64| WindowContent {
        sidebar: Node::spacer("unused"),
        content: Column::new("content", vec![]).height(height).into(),
        title: "Test".into(),
        header: None,
        can_back: false,
        can_forward: false,
        foot: Some(
            ToastOverlay::foot("said", Some(Toast::new("a", "Saved", "gone", "Close"))).into(),
        ),
    };
    let foot = |w: &Window| {
        let r = w.page_state().rect(&"said/pane".into()).unwrap();
        (r[0] + r[2] / 2., r[1] + r[3])
    };
    let mut w = window();
    w.show(page(10.));
    let short = foot(&w);
    let size = w.size();
    assert!(
        (short.0 - size.0 / 2.).abs() < 1.,
        "centred: {short:?} in {size:?}"
    );
    assert!(size.1 - short.1 < 40., "at the foot: {short:?} in {size:?}");
    w.show(page(5000.));
    assert_eq!(foot(&w), short);
}

/// What a page draws before its start: seen under the sidebar when the page is one layer,
/// also from a list inside it, and cut at the sidebar's room when the two are split.
#[test]
fn a_page_goes_under_the_sidebar_unless_the_two_are_split() {
    let shown_from = |split: bool, nested: bool| {
        let layout = SidebarLayout::new(SidebarLabels::default());
        let layout = if split { layout.split() } else { layout };
        let mut w = window().with_layout(layout);
        let frame = w.look().frame.clone();
        let width = frame.sidebar + frame.content;
        w.resize((width, w.size().1), 1.);
        w.edit_layout::<SidebarLayout>(|l| WindowLayout::adapt(l, width, &frame));
        let wide: Node = Column::new("wide", vec![]).height(40.).into();
        let past = Node::overlay("past", Node::spacer("base").height(40.)).layer_at(-60., 0., wide);
        let content = if nested {
            Scroll::new("list", past).height(200.).into()
        } else {
            past
        };
        show(&mut w, vec![content]);
        let page = w.page_state();
        assert_eq!(
            page.rect(&nk_view::WindowChromeStyle::PAGE.into()).unwrap()[0],
            frame.sidebar
        );
        let wide = page.placed().iter().find(|p| p.key == "wide".into());
        (wide.unwrap().clip.unwrap()[0], frame.sidebar)
    };
    for nested in [false, true] {
        assert_eq!(shown_from(false, nested).0, 0., "nested: {nested}");
        let (cut, sidebar) = shown_from(true, nested);
        assert_eq!(cut, sidebar, "nested: {nested}");
    }
}
