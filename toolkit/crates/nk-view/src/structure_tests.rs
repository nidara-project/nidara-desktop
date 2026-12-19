// SPDX-License-Identifier: LGPL-3.0-or-later
//! The split view, the action bar and the flow box (VIEW.md §37): where they place what they
//! hold, how the divider moves, and what a reader hears of them.
use crate::{tests::style, *};
use std::time::Instant;

fn lay_at(view: &Node, size: (f64, f64)) -> ViewState {
    let mut s = ViewState::new(100);
    relay(&mut s, view, size);
    s
}
fn relay(s: &mut ViewState, view: &Node, size: (f64, f64)) {
    s.layout(
        view,
        size,
        1.,
        crate::tests::tokens().with_types(&crate::tests::types()),
        &mut crate::tests::backend(),
        Instant::now(),
    );
}
fn tree(s: &mut ViewState) -> nk_a11y::Tree {
    s.semantics(nk_a11y::Node::new(1, nk_a11y::Role::Window, "W"), 2)
}
fn said(tree: &nk_a11y::Tree, role: nk_a11y::Role) -> Vec<&nk_a11y::Node> {
    tree.nodes.values().filter(|n| n.role == role).collect()
}
fn rect(s: &ViewState, key: &str) -> crate::layout::Rect {
    s.rect(&key.into())
        .unwrap_or_else(|| panic!("{key} is placed"))
}

fn split(position: f64) -> Node {
    Node::column(
        "page",
        vec![
            Paned::new(
                "split",
                "Sidebar",
                "resize",
                Label::new("start", "Start", style(14.)),
                Label::new("end", "End", style(14.)),
            )
            .position(position)
            .grow()
            .into(),
        ],
    )
}

#[test]
fn a_paned_gives_its_start_the_apps_length_and_its_end_the_rest() {
    let s = lay_at(&split(120.), (400., 300.));
    let handle = crate::tests::tokens().structure.paned_handle;
    let (start, divider, end) = (
        rect(&s, "start"),
        rect(&s, "split/divider"),
        rect(&s, "end"),
    );
    assert_eq!(start[2], 120.);
    assert_eq!((divider[0], divider[2]), (120., handle));
    assert_eq!((end[0], end[2]), (120. + handle, 400. - 120. - handle));
    assert_eq!(divider[3], 300., "the divider runs the whole height");
    // Its line is the kit's one line, which the view draws down the middle of the handle.
    let line = rect(&s, "split/divider/line");
    assert_eq!(line, divider);
    assert!(
        s.placed()
            .iter()
            .any(|p| p.key.0 == "split/divider/line" && p.rule)
    );
}

#[test]
fn a_vertical_paned_puts_one_pane_above_the_other() {
    let view = Node::column(
        "page",
        vec![
            Paned::new(
                "split",
                "Preview",
                "resize",
                Label::new("start", "Start", style(14.)),
                Label::new("end", "End", style(14.)),
            )
            .vertical()
            .position(100.)
            .grow()
            .into(),
        ],
    );
    let s = lay_at(&view, (400., 300.));
    let handle = crate::tests::tokens().structure.paned_handle;
    assert_eq!(rect(&s, "start")[3], 100.);
    let divider = rect(&s, "split/divider");
    assert_eq!((divider[1], divider[3], divider[2]), (100., handle, 400.));
    assert_eq!(rect(&s, "end")[1], 100. + handle);
}

#[test]
fn dragging_the_divider_reports_each_length_and_stops_at_each_panes_least() {
    let tk = crate::tests::tokens();
    let (handle, least) = (tk.structure.paned_handle, tk.structure.paned_min);
    let mut s = lay_at(&split(120.), (400., 300.));
    let divider = Key::from("split/divider");
    let d = rect(&s, "split/divider");
    let y = 150.;
    s.pointer_motion(d[0] + d[2] / 2., y);
    s.button(true, Instant::now());
    assert_eq!(
        s.value(&divider),
        Some(120.),
        "a press leaves it where it is"
    );
    assert!(s.pointer_motion(d[0] + d[2] / 2. + 100., y));
    let a = s
        .slid()
        .expect("each length is reported while it is dragged");
    assert_eq!(
        (a.key.0.as_str(), a.action.as_str()),
        ("split/divider", "resize")
    );
    assert_eq!(s.value(&divider), Some(220.));
    // The app takes it and builds again: the panes follow.
    relay(&mut s, &split(220.), (400., 300.));
    assert_eq!(rect(&s, "start")[2], 220.);
    // Past the end, the end pane keeps its least; past the start, the start pane keeps its.
    s.pointer_motion(1000., y);
    assert_eq!(s.value(&divider), Some(400. - handle - least));
    s.pointer_motion(-1000., y);
    assert_eq!(s.value(&divider), Some(least));
    let a = s
        .button(false, Instant::now())
        .expect("letting go reports the last length");
    assert_eq!(a.key, divider);
    assert_eq!(s.value(&divider), Some(least));
}

#[test]
fn the_focused_divider_steps_with_the_keys_and_stops_at_the_ends() {
    let tk = crate::tests::tokens();
    let t = &tk.structure;
    let most = 400. - t.paned_handle - t.paned_min;
    let divider = Key::from("split/divider");
    let key = |k| {
        let mut s = lay_at(&split(120.), (400., 300.));
        s.key(KeyInput::Tab);
        assert_eq!(s.focus(), Some(&divider), "the divider is a Tab stop");
        let a = s.key(k)?;
        assert_eq!(a.action, "resize");
        s.value(&divider)
    };
    assert_eq!(key(KeyInput::Right), Some(120. + t.paned_step));
    assert_eq!(key(KeyInput::Left), Some(120. - t.paned_step));
    assert_eq!(
        key(KeyInput::PageUp),
        Some((120. + t.paned_step * t.paned_page_steps).min(most))
    );
    assert_eq!(key(KeyInput::LineStart), Some(t.paned_min));
    assert_eq!(key(KeyInput::LineEnd), Some(most));
}

#[test]
fn a_reader_hears_a_split_pane_holding_a_separator_it_may_set() {
    let tk = crate::tests::tokens();
    let t = &tk.structure;
    let mut s = lay_at(&split(120.), (400., 300.));
    let tree = tree(&mut s);
    let panes = said(&tree, nk_a11y::Role::SplitPane);
    assert_eq!(panes.len(), 1);
    assert_eq!(panes[0].name, "Sidebar");
    let dividers = said(&tree, nk_a11y::Role::Separator);
    assert_eq!(dividers.len(), 1);
    assert!(
        panes[0].children.contains(&dividers[0].id),
        "inside its split pane"
    );
    let value = dividers[0].value.as_ref().expect("its length as a value");
    assert_eq!(
        (value.min, value.max, value.current),
        (t.paned_min, 400. - t.paned_handle - t.paned_min, 120.)
    );
    assert!(dividers[0].actions.contains(&nk_a11y::Action::SetValue));
    // Both panes' text is under the split pane too.
    let labels: Vec<_> = said(&tree, nk_a11y::Role::Label)
        .into_iter()
        .filter(|n| panes[0].children.contains(&n.id))
        .map(|n| n.name.as_str())
        .collect();
    assert_eq!(labels, ["Start", "End"]);
}

fn bar(view_width: f64) -> ViewState {
    let button = |k: &str| Button::new(k, k, k, style(14.));
    let view = Node::column(
        "page",
        vec![
            Spacer::new("content").into(),
            ActionBar::new("bar", "Editing")
                .start(button("Add"))
                .start(button("Remove"))
                .center(Label::new("count", "3 items", style(14.)))
                .end(button("Share"))
                .end(button("Done"))
                .into(),
        ],
    );
    lay_at(&view, (view_width, 300.))
}

#[test]
fn an_action_bar_puts_its_commands_at_its_start_middle_and_end() {
    let mut s = bar(500.);
    let tk = crate::tests::tokens();
    let sp = |space| tk.spacing.px(space);
    let (pad_x, gap) = (sp(tk.structure.bar_padding.1), sp(tk.structure.bar_gap));
    let bar = rect(&s, "bar");
    assert_eq!(bar[1] + bar[3], 300., "along the bottom of the column");
    let (add, remove) = (rect(&s, "Add"), rect(&s, "Remove"));
    assert_eq!(add[0], pad_x);
    assert_eq!(remove[0], add[0] + add[2] + gap);
    // `end` is pack_end: the last given is the outermost.
    let (share, done) = (rect(&s, "Share"), rect(&s, "Done"));
    assert_eq!(share[0] + share[2], 500. - pad_x);
    assert!(done[0] + done[2] <= share[0]);
    let count = rect(&s, "count");
    let middle = count[0] + count[2] / 2.;
    assert!(
        (middle - 250.).abs() <= 1.,
        "the middle is centred on the whole bar: {middle}"
    );
    // The line runs along the edge it borders: above it, at the bottom.
    let line = rect(&s, "bar/line");
    assert_eq!((line[1], line[3], line[2]), (bar[1], 1., 500.));
    let tree = tree(&mut s);
    let bars = said(&tree, nk_a11y::Role::ToolBar);
    assert_eq!(bars.len(), 1);
    assert_eq!(bars[0].name, "Editing");
    let buttons: Vec<_> = said(&tree, nk_a11y::Role::Button)
        .into_iter()
        .filter(|n| bars[0].children.contains(&n.id))
        .map(|n| n.name.as_str())
        .collect();
    assert_eq!(
        buttons.len(),
        4,
        "each command is heard inside the tool bar"
    );
}

#[test]
fn an_action_bar_at_the_top_has_its_line_under_it() {
    let view = Node::column(
        "page",
        vec![
            ActionBar::new("bar", "Tools")
                .top()
                .start(Button::new("go", "Go", "go", style(14.)))
                .into(),
            Spacer::new("content").into(),
        ],
    );
    let s = lay_at(&view, (300., 200.));
    let (bar, line) = (rect(&s, "bar"), rect(&s, "bar/line"));
    assert_eq!(bar[1], 0.);
    assert_eq!(line[1] + line[3], bar[1] + bar[3]);
}

fn tags(names: &[&str], named: bool) -> Node {
    let flow = FlowBox::new(
        "tags",
        names
            .iter()
            .map(|n| Button::new(*n, *n, "tag", style(14.)).into())
            .collect(),
    );
    Node::column(
        "page",
        vec![if named { flow.name("Tags") } else { flow }.into()],
    )
}

#[test]
fn a_flow_box_goes_on_to_a_new_line_when_its_row_is_full() {
    let names = [
        "Rust", "Wayland", "Glass", "Kit", "Hyalo", "Desktop", "Arch",
    ];
    let wide = lay_at(&tags(&names, false), (2000., 300.));
    let one = rect(&wide, "Rust");
    assert!(
        names.iter().all(|n| rect(&wide, n)[1] == one[1]),
        "room for all: one line"
    );
    let s = lay_at(&tags(&names, false), (220., 300.));
    let tk = crate::tests::tokens();
    let (gap, line_gap) = (
        tk.spacing.px(tk.structure.flow_gap),
        tk.spacing.px(tk.structure.flow_line_gap),
    );
    let rects: Vec<_> = names.iter().map(|n| rect(&s, n)).collect();
    let tops: Vec<f64> = rects.iter().map(|r| r[1]).collect();
    assert!(
        tops.windows(2).all(|w| w[1] >= w[0]),
        "in order, line by line"
    );
    assert!(tops.last() > tops.first(), "more than one line");
    for (r, n) in rects.iter().zip(names) {
        assert!(r[0] + r[2] <= 220. + 1e-6, "{n} fits in the row");
        assert_eq!(r[2], rect(&wide, n)[2], "{n} keeps its natural width");
    }
    for w in rects.windows(2) {
        if w[1][1] == w[0][1] {
            assert_eq!(
                w[1][0],
                w[0][0] + w[0][2] + gap,
                "a gap between two in a line"
            );
        } else {
            assert_eq!(w[1][0], 0., "a new line starts at the start");
            assert_eq!(
                w[1][1],
                w[0][1] + w[0][3] + line_gap,
                "a line gap below the last"
            );
        }
    }
    let tags = rect(&s, "tags");
    let last = rects.last().unwrap();
    assert_eq!(tags[3], last[1] + last[3] - tags[1], "as tall as its lines");
}

#[test]
fn a_child_wider_than_the_row_takes_a_line_of_its_own_no_wider_than_the_row() {
    let view = Node::column(
        "page",
        vec![
            FlowBox::new(
                "flow",
                vec![
                    Label::new("short", "Hi", style(14.)).into(),
                    Label::new(
                        "long",
                        "A label far longer than the row it is in",
                        style(14.),
                    )
                    .into(),
                ],
            )
            .into(),
        ],
    );
    let s = lay_at(&view, (120., 300.));
    let (short, long) = (rect(&s, "short"), rect(&s, "long"));
    assert!(long[1] > short[1]);
    assert!(long[2] <= 120.);
}

#[test]
fn a_named_flow_box_is_a_group_for_a_reader_and_an_unnamed_one_says_nothing() {
    let mut s = lay_at(&tags(&["Rust", "Kit"], true), (400., 300.));
    let t = tree(&mut s);
    let groups = said(&t, nk_a11y::Role::Grouping);
    assert_eq!(groups.len(), 1);
    assert_eq!(groups[0].name, "Tags");
    assert_eq!(
        said(&t, nk_a11y::Role::Button)
            .iter()
            .filter(|b| groups[0].children.contains(&b.id))
            .count(),
        2
    );
    let mut s = lay_at(&tags(&["Rust", "Kit"], false), (400., 300.));
    assert!(said(&tree(&mut s), nk_a11y::Role::Grouping).is_empty());
}

#[test]
fn action_bar_centres_between_unequal_ends_and_yields_when_tight() {
    for (left, right) in [(140., 40.), (40., 140.)] {
        let block = |k: &str, w| Node::column(k, vec![]).width(w).height(20.);
        let view: Node = ActionBar::new("bar", "Bar")
            .start(block("left", left))
            .center(block("centre", 60.))
            .end(block("right", right))
            .into();
        for width in [600., 320.] {
            let state = lay_at(&view, (width, 60.));
            let [x, _, w, _] = rect(&state, "centre");
            let start = rect(&state, "left");
            let end = rect(&state, "right");
            assert!(x >= start[0] + start[2] && x + w <= end[0]);
            if width == 600. {
                assert!((x + w / 2. - width / 2.).abs() <= 1.);
            }
        }
    }
}
