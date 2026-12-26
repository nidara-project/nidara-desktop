// SPDX-License-Identifier: LGPL-3.0-or-later
use crate::components::LongList;
use crate::{components::*, *};
use std::{cell::RefCell, time::Instant};
#[derive(Default)]
struct Source {
    built: RefCell<Vec<usize>>,
    metadata: RefCell<Vec<usize>>,
    generation: usize,
}
impl ListSource for Source {
    fn item(&self, i: usize) -> RowInfo {
        self.metadata.borrow_mut().push(i);
        RowInfo {
            key: format!("record-{i}").into(),
            name: format!("Row {i} generation {}", self.generation),
        }
    }
    fn build(&self, i: usize, key: &Key) -> Node {
        self.built.borrow_mut().push(i);
        Node::text(
            format!("{}/label", key.0),
            format!("Row {i}"),
            crate::TypeStyle::BODY,
        )
    }
}
fn lay(
    s: &mut ViewState,
    source: &Source,
    count: usize,
    selected: usize,
    enabled: bool,
) -> Vec<ReplyTarget> {
    let mut list = LongList::new(count, selected, 32.);
    list.activate = Some("open".into());
    let n = list
        .node(
            "list",
            "Records",
            "select",
            s.window(&LongList::scroll_key(&"list".into())),
            source,
        )
        .enabled(enabled);
    s.layout(
        &n,
        (320., 256.),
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
    s.take_host_requests()
        .into_iter()
        .filter_map(|r| match r {
            HostRequest::Rebuild { target } => Some(target),
            _ => None,
        })
        .collect()
}
fn settle(s: &mut ViewState, source: &Source, count: usize, selected: usize, enabled: bool) {
    for _ in 0..5 {
        if lay(s, source, count, selected, enabled).is_empty() {
            return;
        }
    }
    panic!("range rebuild did not converge");
}
fn fixture(count: usize, selected: usize) -> (ViewState, Source) {
    let mut s = ViewState::new(100);
    let source = Source::default();
    settle(&mut s, &source, count, selected, true);
    s.request(&"list".into(), false);
    (s, source)
}
fn tree(s: &mut ViewState) -> nk_a11y::Tree {
    s.semantics(nk_a11y::Node::new(1, nk_a11y::Role::Window, "Test"), 2)
}
#[test]
fn long_list_builds_only_viewport_and_overscan_for_five_thousand_rows() {
    let (mut s, source) = fixture(5000, 0);
    assert!(source.built.borrow().len() < 24);
    assert_eq!(
        s.rect(&"list/item/record-0/label".into()).unwrap()[0],
        crate::tests::tokens().list.inset + crate::tests::tokens().spacing.px(Space::S2)
    );
    let count = s.placed().len();
    assert!(count < 80, "{count} nodes");
    assert!(s.rect(&"list/item/record-0".into()).is_some());
    source.built.borrow_mut().clear();
    assert!(s.scroll_region(
        &LongList::scroll_key(&"list".into()),
        ScrollBy::Pixels(32. * 2000.)
    ));
    settle(&mut s, &source, 5000, 0, true);
    assert!(source.built.borrow().len() < 24);
    assert!(
        source
            .built
            .borrow()
            .iter()
            .all(|i| (1999..2010).contains(i))
    );
    assert!(s.placed().len() <= count + 8);
    let t = tree(&mut s);
    assert_eq!(
        t.nodes
            .values()
            .find(|n| n.role == nk_a11y::Role::ListBox)
            .unwrap()
            .attributes["setsize"],
        "5000"
    );
    let options: Vec<_> = t
        .nodes
        .values()
        .filter(|n| n.role == nk_a11y::Role::Option)
        .collect();
    assert_eq!(options.iter().filter(|n| n.states.selected).count(), 1);
    assert!(
        options
            .iter()
            .any(|n| n.states.selected && n.states.offscreen)
    );
    assert!(options.iter().all(|n| n.attributes["setsize"] == "5000"));
}
#[test]
fn keyed_long_list_reports_offscreen_navigation_without_building_the_row() {
    let rows = Source::default();
    let list = ListView::with_keys(
        "list",
        "Records",
        "select",
        &rows,
        (0..5000).map(|i| format!("record-{i}").into()).collect(),
        32.,
        Some(&"record-0".into()),
    )
    .window(Some((0., 96.)))
    .height(96.)
    .activate("open")
    .into();
    assert_eq!(*rows.built.borrow(), [0, 1, 2, 3]);
    assert_eq!(*rows.metadata.borrow(), [0, 1, 2, 3]);

    let mut view = ViewState::new(0);
    view.layout(
        &list,
        (320., 256.),
        1.,
        crate::tests::tokens().with_types(&crate::tests::types()),
        &mut crate::tests::backend(),
        Instant::now(),
    );
    assert!(view.component_errors().is_empty());
    view.request(&"list".into(), false);
    let action = view.key(KeyInput::End).unwrap();
    assert_eq!(action.action, "select");
    assert_eq!(action.value, Some(Value::Text("record-4999".into())));
    let action = view.key(KeyInput::Activate).unwrap();
    assert_eq!(action.action, "open");
    assert_eq!(action.value, Some(Value::Text("record-4999".into())));
    assert_eq!(*rows.built.borrow(), [0, 1, 2, 3]);
    assert_eq!(*rows.metadata.borrow(), [0, 1, 2, 3]);
}

#[test]
fn published_keyed_option_selects_the_same_row_after_reordering() {
    struct Projection<'a>(&'a [&'a str]);

    impl ListSource for Projection<'_> {
        fn item(&self, index: usize) -> RowInfo {
            RowInfo {
                key: self.0[index].into(),
                name: self.0[index].into(),
            }
        }

        fn build(&self, index: usize, key: &Key) -> Node {
            Node::text(
                format!("{}/title", key.0),
                self.0[index],
                crate::TypeStyle::BODY,
            )
        }
    }

    let node = |keys: &[&str]| {
        ListView::with_keys(
            "list",
            "Bookmarks",
            "select",
            &Projection(keys),
            keys.iter().map(|&key| key.into()).collect(),
            32.,
            None,
        )
        .window(Some((0., 128.)))
        .height(128.)
        .into()
    };
    let mut view = ViewState::new(0);
    let layout = |view: &mut ViewState, keys| {
        view.layout(
            &node(keys),
            (320., 256.),
            1.,
            crate::tests::tokens().with_types(&crate::tests::types()),
            &mut crate::tests::backend(),
            Instant::now(),
        );
    };
    layout(&mut view, &["notes", "manual"]);
    tree(&mut view);
    let key_value = Value::Text("manual".into());
    let id = view.semantic_value_id(&"list".into(), &key_value).unwrap();
    let (owner, value) = view.option_value(id).unwrap();
    assert_eq!(value, key_value);

    layout(&mut view, &["manual", "notes"]);
    assert_eq!(
        view.respond(&owner, Request::Set(value.clone()))
            .unwrap()
            .value,
        Some(key_value)
    );

    layout(&mut view, &["notes"]);
    assert!(view.respond(&owner, Request::Set(value)).is_none());
    assert_eq!(
        tree(&mut view)
            .nodes
            .values()
            .filter(|node| node.states.selected)
            .count(),
        0
    );
}

#[test]
fn long_list_end_home_and_pages_select_and_reveal_before_rebuild() {
    let (mut s, source) = fixture(5000, 0);
    let a = s.key(KeyInput::End).unwrap();
    assert_eq!(a.value, Some(Value::Index(4999)));
    assert_eq!(a.action, "select");
    assert_eq!(
        s.scroll_offset(&LongList::scroll_key(&"list".into())),
        Some(160000. - 256.)
    );
    settle(&mut s, &source, 5000, 4999, true);
    assert!(s.rect(&"list/item/record-4999".into()).is_some());
    assert!(s.key(KeyInput::End).is_none());
    assert_eq!(
        s.key(KeyInput::PageUp).unwrap().value,
        Some(Value::Index(4991))
    );
    settle(&mut s, &source, 5000, 4991, true);
    assert_eq!(s.key(KeyInput::Home).unwrap().value, Some(Value::Index(0)));
    settle(&mut s, &source, 5000, 0, true);
    assert_eq!(
        s.scroll_offset(&LongList::scroll_key(&"list".into())),
        Some(0.)
    );
    assert!(s.key(KeyInput::Up).is_none());
    assert_eq!(
        s.key(KeyInput::PageDown).unwrap().value,
        Some(Value::Index(8))
    );
}
#[test]
fn long_list_open_is_distinct_from_selection_and_space_does_not_open() {
    let (mut s, _) = fixture(100, 0);
    assert_eq!(s.key(KeyInput::Activate).unwrap().action, "open");
    assert!(
        s.key_event(&nk_wayland::Key {
            serial: None,
            sym: 0x20,
            text: " ".into(),
            ctrl: false,
            shift: false,
            alt: false
        })
        .1
        .is_none()
    );
    assert_eq!(
        s.respond(&"list".into(), Request::Set(Value::Index(20)))
            .unwrap()
            .action,
        "select"
    );
    assert!(
        s.respond(&"list".into(), Request::Set(Value::Index(100)))
            .is_none()
    );
}
#[test]
fn long_list_offscreen_selection_metadata_is_fresh_without_building_content() {
    let (mut s, mut source) = fixture(5000, 0);
    s.scroll_region(
        &LongList::scroll_key(&"list".into()),
        ScrollBy::Pixels(32000.),
    );
    settle(&mut s, &source, 5000, 0, true);
    source.generation = 1;
    source.built.borrow_mut().clear();
    source.metadata.borrow_mut().clear();
    settle(&mut s, &source, 5000, 0, true);
    assert!(!source.built.borrow().contains(&0));
    assert_eq!(
        source.metadata.borrow().iter().filter(|i| **i == 0).count(),
        1
    );
    let t = tree(&mut s);
    let selected = t
        .nodes
        .values()
        .find(|n| n.role == nk_a11y::Role::Option && n.states.selected)
        .unwrap();
    assert_eq!(selected.name, "Row 0 generation 1");
    assert_eq!(selected.attributes["posinset"], "1");
}
#[test]
fn long_list_disabled_still_materializes_and_stale_range_replies_are_retired() {
    let mut s = ViewState::new(100);
    let source = Source::default();
    let targets = lay(&mut s, &source, 5000, 0, false);
    assert!(!targets.is_empty());
    assert!(s.retained_target(&targets[0]));
    assert!(!s.accepts_target(&targets[0]));
    settle(&mut s, &source, 5000, 0, false);
    assert!(!s.retained_target(&targets[0]));
    assert!(s.placed().len() > 20);
    assert!(s.request(&"list".into(), true).is_none());
    assert!(lay(&mut s, &source, 5000, 0, false).is_empty());
}
#[test]
fn long_list_empty_and_shrunk_models_have_no_invalid_selection() {
    let (mut s, source) = fixture(5000, 4999);
    settle(&mut s, &source, 3, 4999, true);
    assert_eq!(s.typed_value(&"list".into()), Some(Value::Index(2)));
    assert!(s.rect(&"list/item/record-2".into()).is_some());
    settle(&mut s, &source, 0, 0, true);
    assert_eq!(s.typed_value(&"list".into()), None);
    assert!(
        !tree(&mut s)
            .nodes
            .values()
            .any(|n| n.role == nk_a11y::Role::Option)
    );
    assert!(s.key(KeyInput::End).is_none());
}
#[test]
fn long_list_rejects_interactive_rows_and_invalid_extent() {
    struct Bad;
    impl ListSource for Bad {
        fn item(&self, i: usize) -> RowInfo {
            RowInfo {
                key: format!("{i}").into(),
                name: "Bad".into(),
            }
        }
        fn build(&self, _: usize, k: &Key) -> Node {
            Node::control(k.clone(), "Bad", "bad", Node::spacer("body"))
        }
    }
    for height in [32., 0., f64::INFINITY] {
        let list = LongList::new(100, 0, height).node("list", "Records", "select", None, &Bad);
        let next = Node::control("next", "Next", "next", Node::spacer("next/body"));
        let n = Node::column("root", vec![list, next]);
        let mut s = ViewState::new(0);
        s.layout(
            &n,
            (320., 256.),
            1.,
            crate::tests::tokens().with_types(&crate::tests::types()),
            &mut crate::tests::backend(),
            Instant::now(),
        );
        assert_eq!(s.component_errors()[0].0, Key::from("list"));
        assert!(s.request(&"list".into(), true).is_none());
        assert_eq!(s.request(&"next".into(), true).unwrap().action, "next");
        assert!(
            tree(&mut s)
                .nodes
                .values()
                .all(|node| node.name != "Records" && node.name != "Bad")
        );
    }
}
#[test]
fn long_list_pointer_selects_on_press_and_double_click_opens_only_same_record() {
    let (mut s, source) = fixture(100, 0);
    s.set_double_click_ms(500);
    let now = Instant::now();
    s.pointer_motion(30., 48.);
    let a = s.button(true, now).unwrap();
    assert_eq!(a.value, Some(Value::Index(1)));
    assert_eq!(a.action, "select");
    assert!(s.button(false, now).is_none());
    settle(&mut s, &source, 100, 1, true);
    let a = s
        .button(true, now + std::time::Duration::from_millis(100))
        .unwrap();
    assert_eq!(a.action, "open");
    assert_eq!(
        a.value,
        Some(Value::Index(1)),
        "double-click opens the previously selected new row"
    );
    s.button(false, now + std::time::Duration::from_millis(110));
    s.pointer_motion(30., 80.);
    let a = s
        .button(true, now + std::time::Duration::from_millis(200))
        .unwrap();
    assert_eq!(a.action, "select");
    assert_eq!(a.value, Some(Value::Index(2)));
}
#[test]
fn long_list_removal_and_type_replacement_invalidate_a_pending_callback() {
    let source = Source::default();
    let mut s = ViewState::new(100);
    let target = lay(&mut s, &source, 5000, 0, true).pop().unwrap();
    let n = Node::spacer("empty");
    s.layout(
        &n,
        (320., 256.),
        1.,
        crate::tests::tokens().with_types(&crate::tests::types()),
        &mut crate::tests::backend(),
        Instant::now(),
    );
    assert!(!s.retained_target(&target));
    lay(&mut s, &source, 5000, 0, true);
    assert!(
        !s.retained_target(&target),
        "instance from removed list must not return"
    );
    let n = Node::control("list", "Replacement", "click", Node::spacer("child"));
    s.layout(
        &n,
        (320., 256.),
        1.,
        crate::tests::tokens().with_types(&crate::tests::types()),
        &mut crate::tests::backend(),
        Instant::now(),
    );
    assert!(!s.retained_target(&target));
}
#[test]
fn long_list_serializes_its_materialized_rows_without_the_application_source() {
    let source = Source::default();
    let n = LongList::new(5000, 0, 32.).node(
        "list",
        "Records",
        "select",
        Some((32000., 256.)),
        &source,
    );
    let encoded = serde_json::to_string(&n).unwrap();
    assert!(encoded.len() < 10000);
    assert_eq!(serde_json::from_str::<Node>(&encoded).unwrap(), n);
    assert!(!encoded.contains("Record 4999"));
}
#[test]
fn long_list_hover_selection_focus_and_disabled_are_painted_from_the_component() {
    fn pixels(s: &ViewState) -> Vec<u8> {
        let mut canvas = nk_render::Canvas::new(320, 256, 1.);
        s.paint(
            &mut canvas,
            crate::tests::tokens().with_types(&crate::tests::types()),
            &mut |_, _| None,
            None,
        )
        .unwrap();
        canvas.finish()
    }
    let (mut s, source) = fixture(100, 0);
    let normal = pixels(&s);
    s.pointer_motion(30., 48.);
    let hover = pixels(&s);
    assert!(normal != hover, "hover paints");
    s.pointer_motion(30., 80.);
    assert!(hover != pixels(&s), "hover follows the row");
    s.pointer_motion(500., 500.);
    assert!(normal == pixels(&s), "leaving clears hover");
    s.key(KeyInput::Down);
    settle(&mut s, &source, 100, 1, true);
    assert!(normal != pixels(&s), "selection or disabled paint changes");
    let keyboard = pixels(&s);
    s.blur();
    assert!(keyboard != pixels(&s), "blur removes the row focus ring");
    settle(&mut s, &source, 100, 1, false);
    assert!(normal != pixels(&s), "selection or disabled paint changes");
}
#[test]
fn long_list_selection_inside_the_viewport_reuses_shaped_text() {
    let (mut s, source) = fixture(5000, 0);
    let before = s.text().shaped;
    s.key(KeyInput::Down);
    settle(&mut s, &source, 5000, 1, true);
    assert_eq!(s.text().shaped, before);
    s.key(KeyInput::Down);
    settle(&mut s, &source, 5000, 2, true);
    assert_eq!(s.text().shaped, before);
}
#[test]
fn long_list_hidden_range_retires_callback_and_showing_requests_a_fresh_range() {
    let source = Source::default();
    let mut s = ViewState::new(100);
    s.set_reduced_motion(true);
    let target = lay(&mut s, &source, 5000, 0, true).pop().unwrap();
    let node = LongList::new(5000, 0, 32.).node("list", "Records", "select", None, &source);
    let hidden = Node::reveal("reveal", false, node);
    s.layout(
        &hidden,
        (320., 256.),
        1.,
        crate::tests::tokens().with_types(&crate::tests::types()),
        &mut crate::tests::backend(),
        Instant::now(),
    );
    assert!(!s.retained_target(&target));
    assert!(s.take_host_requests().is_empty());
    assert!(!lay(&mut s, &source, 5000, 0, true).is_empty());
    settle(&mut s, &source, 5000, 0, true);
}
#[test]
fn long_list_decorative_panes_do_not_add_automatic_reader_containers() {
    struct Panes;
    impl ListSource for Panes {
        fn item(&self, i: usize) -> RowInfo {
            RowInfo {
                key: format!("{i}").into(),
                name: format!("Item {i}"),
            }
        }
        fn build(&self, _: usize, k: &Key) -> Node {
            Node::pane(
                format!("{}/pane", k.0),
                Corner::Pill,
                Node::text(
                    format!("{}/label", k.0),
                    "Decorative",
                    crate::TypeStyle::BODY,
                ),
            )
        }
    }
    let n = LongList::new(3, 0, 32.).node("list", "Records", "select", Some((0., 256.)), &Panes);
    let mut s = ViewState::new(0);
    s.layout(
        &n,
        (320., 256.),
        1.,
        crate::tests::tokens().with_types(&crate::tests::types()),
        &mut crate::tests::backend(),
        Instant::now(),
    );
    assert!(s.component_errors().is_empty());
    let t = tree(&mut s);
    assert_eq!(t.nodes.len(), 5, "window, list, three options only");
}
#[test]
fn long_list_model_keys_with_slashes_or_percent_do_not_alias_content_namespaces() {
    struct Paths;
    impl ListSource for Paths {
        fn item(&self, i: usize) -> RowInfo {
            RowInfo {
                key: ["a", "a/label", "a%2Flabel"][i].into(),
                name: format!("Path {i}"),
            }
        }
        fn build(&self, _: usize, k: &Key) -> Node {
            Node::text(format!("{}/label", k.0), "File", crate::TypeStyle::BODY)
        }
    }
    let n = LongList::new(3, 1, 32.).node("list", "Paths", "select", Some((0., 256.)), &Paths);
    let mut s = ViewState::new(0);
    s.layout(
        &n,
        (320., 256.),
        1.,
        crate::tests::tokens().with_types(&crate::tests::types()),
        &mut crate::tests::backend(),
        Instant::now(),
    );
    let mut keys = std::collections::HashSet::new();
    assert!(
        s.placed().iter().all(|p| keys.insert(&p.key)),
        "row/content namespace collision"
    );
    assert!(s.rect(&"list/item/a%2Flabel".into()).is_some());
    assert!(s.rect(&"list/item/a%252Flabel".into()).is_some());
    assert_eq!(
        tree(&mut s)
            .nodes
            .values()
            .filter(|n| n.states.selected)
            .count(),
        1
    );
}
#[test]
fn long_list_range_uses_its_scroll_extent_when_an_outer_viewport_clips_it() {
    let source = Source::default();
    let mut s = ViewState::new(0);
    let mut target = None;
    for pass in 0..5 {
        let list = LongList::new(5000, 0, 32.)
            .node(
                "list",
                "Records",
                "select",
                s.window(&LongList::scroll_key(&"list".into())),
                &source,
            )
            .height(256.);
        let n = Node::scroll(
            "outer",
            Node::column(
                "outer/body",
                vec![Node::row("before", vec![]).height(160.), list],
            ),
        );
        s.layout(
            &n,
            (320., 256.),
            1.,
            crate::tests::tokens().with_types(&crate::tests::types()),
            &mut crate::tests::backend(),
            Instant::now(),
        );
        let requests = s.take_host_requests();
        if requests.is_empty() {
            assert!(pass > 0);
            assert!(
                !s.retained_target(&target.unwrap()),
                "range callback must be acknowledged despite outer clip"
            );
            return;
        }
        target = requests.into_iter().find_map(|r| {
            if let HostRequest::Rebuild { target } = r {
                Some(target)
            } else {
                None
            }
        });
    }
    panic!("nested clipping prevented range convergence");
}
#[test]
fn long_list_style_reads_exported_geometry_and_rejects_invalid_values() {
    let value = serde_json::json!({
        "highlight":{"inset":7,"hoverOpacity":0.12},
        "separator":{"physicalPixels":1,"color":"--nidara-border"}
    });
    let set = serde_json::json!({"tokens":{"--nidara-border":"rgba(255, 255, 255, 0.1)"}});
    let style = crate::tokens::list_from(&value, &set).unwrap();
    assert_eq!((style.inset, style.hover_opacity), (7., 0.12));
    assert_eq!(style.separator_px, 1.);
    for (path, bad) in [
        ("/highlight/inset", serde_json::json!(-1)),
        ("/highlight/hoverOpacity", serde_json::json!(2)),
        ("/separator/physicalPixels", serde_json::json!(0)),
        ("/separator/color", serde_json::json!("--nidara-missing")),
    ] {
        let mut broken = value.clone();
        *broken.pointer_mut(path).unwrap() = bad;
        assert!(crate::tokens::list_from(&broken, &set).is_err());
    }
    assert!(crate::tokens::list_from(&serde_json::json!({}), &set).is_err());
}

#[test]
fn long_list_host_keeps_unacknowledged_requests_and_retires_acknowledged_or_stale_ones() {
    let mut s = ViewState::new(0);
    let source = Source::default();
    let target = lay(&mut s, &source, 5000, 0, true).pop().unwrap();
    let mut requests = vec![target.clone(), target.clone()];
    assert!(crate::host_view::requests::retain_rebuilds(
        &s,
        &mut requests
    ));
    assert_eq!(
        requests.len(),
        1,
        "coalesce one host rebuild without losing its acknowledgement"
    );
    // A bad app rebuilds the same bootstrap data instead of consulting the scroll window.
    let n = LongList::new(5000, 0, 32.).node("list", "Records", "select", None, &source);
    s.layout(
        &n,
        (320., 256.),
        1.,
        crate::tests::tokens().with_types(&crate::tests::types()),
        &mut crate::tests::backend(),
        Instant::now(),
    );
    assert!(
        crate::host_view::requests::retain_rebuilds(&s, &mut requests),
        "unhandled callback must retry, not disappear"
    );
    settle(&mut s, &source, 5000, 0, true);
    assert!(!crate::host_view::requests::retain_rebuilds(
        &s,
        &mut requests
    ));
    requests.push(target);
    assert!(!crate::host_view::requests::retain_rebuilds(
        &s,
        &mut requests
    ));
}
#[test]
fn reveal_offset_is_minimal_for_visible_taller_and_outside_rows() {
    for (offset, viewport, top, height, wanted) in [
        (100., 80., 110., 20., 100.),
        (100., 80., 80., 20., 80.),
        (100., 80., 170., 20., 110.),
        (100., 80., 110., 100., 110.),
        (0., 256., 159968., 32., 159744.),
    ] {
        assert_eq!(
            crate::layout::reveal_offset(offset, viewport, top, height),
            wanted
        );
    }
}

/// #1148: a grid's tile is its own size at any window width (its wash was the column's,
/// stretching with the window), and a header row stands over the rows without scrolling.
#[test]
fn grid_tiles_keep_their_width_and_a_header_stays_over_the_rows() {
    let source = Source::default();
    let mut widths = Vec::new();
    for width in [400., 640.] {
        let mut s = ViewState::new(0);
        let mut list = LongList::new(6, 0, 100.);
        list.columns = 3;
        list.tile_width = Some(100.);
        let n = list.node("grid", "Files", "select", None, &source);
        s.layout(
            &n,
            (width, 400.),
            1.,
            crate::tests::tokens().with_types(&crate::tests::types()),
            &mut crate::tests::backend(),
            Instant::now(),
        );
        let tile = s.rect(&"grid/item/record-0".into()).unwrap();
        widths.push(tile[2]);
    }
    assert_eq!(widths, [100., 100.]);

    let mut s = ViewState::new(0);
    let mut list = LongList::new(40, 0, 32.);
    list.header = Some(Box::new(Node::text(
        "title",
        "Name",
        crate::TypeStyle::BODY,
    )));
    let n = list.node("list", "Files", "select", None, &source);
    s.layout(
        &n,
        (320., 256.),
        1.,
        crate::tests::tokens().with_types(&crate::tests::types()),
        &mut crate::tests::backend(),
        Instant::now(),
    );
    let header = s.rect(&"title".into()).unwrap();
    let first = s.rect(&"list/item/record-0".into()).unwrap();
    assert!(
        header[1] + header[3] <= first[1],
        "{header:?} over {first:?}"
    );
}

/// A multiple-selection list of 100 rows, `selected` chosen, `cursor` the current row.
fn lay_multiple(s: &mut ViewState, source: &Source, selected: &[usize], cursor: usize) {
    for _ in 0..5 {
        let mut list = LongList::new(100, cursor, 32.);
        list.multiple = Some(MultipleSelection {
            selected: selected.iter().copied().collect(),
            anchor: Some(cursor),
            changed: "selection".into(),
        });
        let n = list.node(
            "list",
            "Records",
            "select",
            s.window(&LongList::scroll_key(&"list".into())),
            source,
        );
        s.layout(
            &n,
            (320., 256.),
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
        if s.take_host_requests().is_empty() {
            return;
        }
    }
    panic!("range rebuild did not converge");
}

#[test]
fn a_row_is_picked_through_select_with_ctrl_and_shift_and_the_list_keeps_the_focus() {
    let mut s = ViewState::new(100);
    let source = Source::default();
    lay_multiple(&mut s, &source, &[1], 1);
    let at = |s: &mut ViewState, row: f64| s.pointer_motion(30., 16. + 32. * row);
    let ctrl = nk_wayland::PointerModifiers {
        ctrl: true,
        ..Default::default()
    };
    let shift = nk_wayland::PointerModifiers {
        shift: true,
        ..Default::default()
    };
    // Ctrl adds row 3; the list reports it, and has the focus, not the row.
    at(&mut s, 3.);
    let a = s
        .button_with_modifiers(true, Instant::now(), ctrl)
        .expect("picked on the press");
    assert_eq!(a.key, Key::from("list"));
    assert_eq!(a.action, "selection");
    assert_eq!(
        a.value,
        Some(Value::Selection {
            cursor: 3,
            anchor: 3,
            indices: [1, 3].into_iter().collect(),
        })
    );
    assert_eq!(s.focus(), Some(&Key::from("list")));
    assert!(
        s.button(false, Instant::now()).is_none(),
        "nothing on the release"
    );
    lay_multiple(&mut s, &source, &[1, 3], 3);
    // Shift extends from the anchor to row 5.
    at(&mut s, 5.);
    let a = s
        .button_with_modifiers(true, Instant::now(), shift)
        .unwrap();
    assert_eq!(
        a.value,
        Some(Value::Selection {
            cursor: 5,
            anchor: 3,
            indices: [3, 4, 5].into_iter().collect(),
        })
    );
    s.button(false, Instant::now());
    // The rows are no stops of their own: Tab leaves the list.
    s.request(&"list".into(), false);
    s.key(KeyInput::Tab);
    assert!(
        s.focus().is_none_or(|k| !k.0.starts_with("list/")),
        "{:?}",
        s.focus()
    );
}

/// Room kept clear before the first row and after the last scrolls with them, and a row
/// brought into view lands below what floats over the list's top.
#[test]
fn long_list_keeps_its_ends_clear_and_reveals_below_what_floats_over_it() {
    let source = Source::default();
    let mut s = ViewState::new(1);
    let show = |s: &mut ViewState, selected: usize| {
        for _ in 0..4 {
            let mut list = LongList::new(100, selected, 32.);
            list.clear = (72., 40.);
            let scroll = LongList::scroll_key(&"list".into());
            let node = list.node("list", "Records", "select", s.window(&scroll), &source);
            s.layout(
                &node,
                (320., 256.),
                1.,
                crate::tests::tokens().with_types(&crate::tests::types()),
                &mut crate::tests::backend(),
                Instant::now(),
            );
        }
        let row = |i: usize| s.rect(&format!("list/item/record-{i}").into());
        (row(selected), s.scroll_offset(&scroll_key()).unwrap())
    };
    fn scroll_key() -> Key {
        LongList::scroll_key(&"list".into())
    }
    let (first, offset) = show(&mut s, 0);
    assert_eq!((first.unwrap()[1], offset), (72., 0.), "below what floats");
    assert_eq!(s.gone_past_top(), 0., "nothing is under it at rest");
    let (last, offset) = show(&mut s, 99);
    let last = last.unwrap();
    assert_eq!(
        last[1] + last[3],
        256. - 40.,
        "clear of what is at the foot"
    );
    assert_eq!(offset, 72. + 100. * 32. + 40. - 256.);
    assert_eq!(s.gone_past_top(), offset);
    let (up, _) = show(&mut s, 50);
    assert_eq!(up.unwrap()[1], 72., "brought down to below what floats");
}

#[test]
fn the_secondary_button_picks_the_row_there_and_leaves_what_is_picked_already() {
    let mut s = ViewState::new(100);
    let source = Source::default();
    lay_multiple(&mut s, &source, &[1, 3], 3);
    s.pointer_motion(30., 16. + 32. * 3.);
    let (on, told) = s.context_press();
    assert_eq!(on, Some("list".into()));
    assert!(told.is_none(), "both stay");
    assert_eq!(s.focus(), Some(&Key::from("list")));
    s.pointer_motion(30., 16. + 32. * 5.);
    let (_, told) = s.context_press();
    assert_eq!(
        told.and_then(|a| a.value),
        Some(Value::Selection {
            cursor: 5,
            anchor: 5,
            indices: [5].into(),
        })
    );
    // From the keyboard, at the row with the ring.
    lay_multiple(&mut s, &source, &[5], 5);
    let (on, at) = s.context_at_focus().unwrap();
    assert_eq!(on, "list".into());
    let row = s.rect(&"list/item/record-5".into()).unwrap();
    assert!(at[1] >= row[1] && at[1] + at[3] <= row[1] + row[3]);
}

#[test]
fn a_press_where_no_row_is_empties_a_selection_of_several() {
    let source = Source::default();
    let empty = |s: &mut ViewState| {
        let mut list = LongList::new(2, 0, 32.);
        list.multiple = Some(MultipleSelection {
            selected: [0].into(),
            anchor: Some(0),
            changed: "selection".into(),
        });
        let n = list.node("list", "Records", "select", Some((0., 256.)), &source);
        s.layout(
            &n,
            (320., 256.),
            1.,
            crate::tests::tokens().with_types(&crate::tests::types()),
            &mut crate::tests::backend(),
            Instant::now(),
        );
        s.pointer_motion(30., 200.);
    };
    let none = Some(Value::Selection {
        cursor: 0,
        anchor: 0,
        indices: [].into(),
    });
    let mut s = ViewState::new(100);
    empty(&mut s);
    let told = s.button(true, Instant::now());
    assert_eq!(told.and_then(|a| a.value), none);
    s.button(false, Instant::now());
    empty(&mut s);
    let (on, told) = s.context_press();
    assert_eq!(on, Some("list".into()));
    assert_eq!(told.and_then(|a| a.value), none);
}

#[test]
fn a_press_on_one_of_several_picked_waits_for_the_release_and_a_drag_keeps_them() {
    let source = Source::default();
    let at = |s: &mut ViewState, row: f64| s.pointer_motion(30., 16. + 32. * row);
    let picked = |told: Option<Activated>| match told.and_then(|a| a.value) {
        Some(Value::Selection { indices, .. }) => Some(indices),
        _ => None,
    };
    let mut s = ViewState::new(100);
    lay_multiple(&mut s, &source, &[1, 3], 3);
    at(&mut s, 3.);
    assert_eq!(s.button(true, Instant::now()), None, "both stay");
    let (on, row) = s.pressable((30., 16. + 32. * 3.)).unwrap();
    assert_eq!((on.key, on.value), ("list".into(), Some(Value::Index(3))));
    assert!(s.set_drop_on(Some(&row)) && !s.set_drop_on(Some(&row)));
    assert!(s.set_drop_on(Some(&"list".into())), "never as a whole");
    assert!(!s.set_drop_on(None));
    s.let_go();
    assert_eq!(s.button(false, Instant::now()), None, "the drag took it");
    // Let go where it was, it is chosen alone.
    at(&mut s, 3.);
    s.button(true, Instant::now());
    let told = s.button(false, Instant::now());
    assert_eq!(picked(told), Some([3].into()));
    // One that is not chosen is at once.
    at(&mut s, 5.);
    let told = s.button(true, Instant::now());
    assert_eq!(picked(told), Some([5].into()));
}
