// SPDX-License-Identifier: LGPL-3.0-or-later
//! `nk::Table` (VIEW.md §25): columns, sorting from the headers, the tree, the reader's view.
use crate::{components::*, *};
use std::{cell::RefCell, time::Instant};

/// A model's rows in their current order: key, three cells, level, whether it opens.
#[derive(Default)]
struct Rows {
    rows: Vec<TableRow>,
    built: RefCell<Vec<usize>>,
    read: RefCell<Vec<usize>>,
}
impl TableSource for Rows {
    fn row(&self, index: usize) -> TableRow {
        self.read.borrow_mut().push(index);
        self.rows[index].clone()
    }
    fn cell(&self, index: usize, column: usize, _key: &Key) -> Option<Node> {
        if column == 0 {
            self.built.borrow_mut().push(index);
        }
        None
    }
}
fn many(n: usize) -> Rows {
    Rows {
        rows: (0..n)
            .map(|i| {
                TableRow::new(
                    format!("doc-{i}"),
                    vec![
                        format!("Documento {i}"),
                        format!("{i} KB"),
                        "2026-12-01".into(),
                    ],
                )
            })
            .collect(),
        ..Default::default()
    }
}
fn columns() -> Vec<TableColumn> {
    vec![
        TableColumn::new("title", "Título").sortable(),
        TableColumn::new("size", "Tamaño")
            .width(96.)
            .sortable()
            .secondary(),
        TableColumn::new("date", "Fecha").width(112.).secondary(),
    ]
}
const ROW: f64 = 32.;
fn lay(s: &mut ViewState, rows: &Rows, selected: Option<&str>, sort: Option<TableSort>) -> bool {
    let keys: Vec<Key> = rows.rows.iter().map(|r| r.key.clone()).collect();
    let tree = rows.rows.iter().any(|r| r.opens.is_some() || r.level > 0);
    let mut table = Table::new(
        "table",
        "Documentos",
        "choose",
        rows,
        keys,
        ROW,
        selected.map(Key::from).as_ref(),
    )
    .columns(columns())
    .sort(sort, "sort")
    .activate("open")
    .window(s.window(&Table::scroll_key(&"table".into())));
    if tree {
        table = table.opens("open-row");
    }
    let n = Node::from(table);
    s.layout(
        &n,
        (480., 256.),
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
        .any(|r| matches!(r, HostRequest::Rebuild { .. }))
}
fn settle(s: &mut ViewState, rows: &Rows, selected: Option<&str>, sort: Option<TableSort>) {
    for _ in 0..5 {
        if !lay(s, rows, selected, sort.clone()) {
            return;
        }
    }
    panic!("range rebuild did not converge");
}
fn tree(s: &mut ViewState) -> nk_a11y::Tree {
    s.semantics(nk_a11y::Node::new(1, nk_a11y::Role::Window, "Test"), 2)
}
fn kids<'t>(t: &'t nk_a11y::Tree, n: &nk_a11y::Node) -> Vec<&'t nk_a11y::Node> {
    n.children.iter().map(|id| &t.nodes[id]).collect()
}
fn table(t: &nk_a11y::Tree) -> &nk_a11y::Node {
    t.nodes
        .values()
        .find(|n| n.role.is_table())
        .expect("a table node")
}
fn centre(r: Rect) -> (f64, f64) {
    (r[0] + r[2] / 2., r[1] + r[3] / 2.)
}

#[test]
fn a_table_builds_only_rows_in_view_and_tells_a_reader_each_cell_and_its_column() {
    let rows = many(5000);
    let mut s = ViewState::new(100);
    settle(&mut s, &rows, None, Some(TableSort::ascending("title")));
    let built = rows.built.borrow().len();
    assert!(built < 24, "{built} rows built of 5000");
    assert!(rows.read.borrow().len() < 24, "rows read only in view");

    // The header's titles and each row's cells stand over the same columns.
    for c in 0..3 {
        let head = s.rect(&format!("table/head/{c}").into()).unwrap();
        let cell = s
            .rect(&format!("table/item/doc-0/cell/{c}").into())
            .unwrap();
        assert!(
            (head[0] - cell[0]).abs() < 0.5,
            "column {c}: {head:?} {cell:?}"
        );
        assert!(
            (head[2] - cell[2]).abs() < 0.5,
            "column {c}: {head:?} {cell:?}"
        );
    }
    assert_eq!(s.rect(&"table/item/doc-0/cell/1".into()).unwrap()[2], 96.);

    let t = tree(&mut s);
    let n = table(&t);
    assert_eq!(n.role, nk_a11y::Role::Table);
    assert_eq!(n.name, "Documentos");
    assert_eq!(n.attributes["rowcount"], "5000");
    assert_eq!(n.attributes["colcount"], "3");
    let children = kids(&t, n);
    let heads: Vec<_> = children
        .iter()
        .filter(|c| c.role == nk_a11y::Role::ColumnHeader)
        .collect();
    assert_eq!(
        heads.iter().map(|h| h.name.as_str()).collect::<Vec<_>>(),
        ["Título", "Tamaño", "Fecha"]
    );
    assert_eq!(heads[0].attributes["sort"], "ascending");
    assert!(!heads[1].attributes.contains_key("sort"));
    assert!(heads[1].actions.contains(&nk_a11y::Action::Activate));
    assert!(heads[2].actions.is_empty(), "a column that does not sort");
    let first = children
        .iter()
        .find(|c| c.role == nk_a11y::Role::TableRow)
        .unwrap();
    assert_eq!(first.attributes["rowindex"], "1");
    let cells = kids(&t, first);
    assert_eq!(
        cells.iter().map(|c| c.name.as_str()).collect::<Vec<_>>(),
        ["Documento 0", "0 KB", "2026-12-01"]
    );
    assert!(cells.iter().all(|c| c.role == nk_a11y::Role::TableCell));
    assert_eq!(cells[1].attributes["colindex"], "2");
    assert!(cells[1].bounds.width > 0.);
}

#[test]
fn a_header_sorts_by_pointer_keyboard_and_reader_and_the_choice_stays_on_its_key() {
    let rows = many(3);
    let mut s = ViewState::new(100);
    settle(&mut s, &rows, Some("doc-1"), None);
    s.request(&"table".into(), false);

    // Pointer: a press on the size header asks to sort by it.
    let head = s.rect(&"table/head/1".into()).unwrap();
    let (x, y) = centre(head);
    s.pointer_motion(x, y);
    let a = s.button(true, Instant::now()).unwrap();
    assert_eq!(a.action, "sort");
    assert_eq!(a.value, Some(Value::Text("size".into())));
    s.button(false, Instant::now());

    // The column that does not sort says nothing.
    let (x, y) = centre(s.rect(&"table/head/2".into()).unwrap());
    s.pointer_motion(x, y);
    assert!(s.button(true, Instant::now()).is_none());
    s.button(false, Instant::now());

    // Keyboard: Up from the first row goes to the headers, Right moves, Enter sorts.
    s.respond(&"table".into(), Request::Set(Value::Text("doc-0".into())));
    settle(&mut s, &rows, Some("doc-0"), None);
    assert!(s.key(KeyInput::Up).is_none());
    assert!(s.key(KeyInput::Right).is_none());
    let a = s.key(KeyInput::Activate).unwrap();
    assert_eq!(
        (a.action.as_str(), a.value),
        ("sort", Some(Value::Text("size".into())))
    );
    // Down goes back to the rows, where Enter activates the row again.
    s.key(KeyInput::Down);
    assert_eq!(s.key(KeyInput::Activate).unwrap().action, "open");

    // Reader: activating a header's node sorts.
    let t = tree(&mut s);
    let title = kids(&t, table(&t))
        .into_iter()
        .find(|c| c.name == "Título")
        .unwrap()
        .id;
    let (owner, value) = s.option_value(title).unwrap();
    let a = s.respond(&owner, Request::Set(value)).unwrap();
    assert_eq!(
        (a.action.as_str(), a.value),
        ("sort", Some(Value::Text("title".into())))
    );

    // The app sorts in reverse: the chosen row moves and stays chosen by its key.
    let mut reversed = many(3);
    reversed.rows.reverse();
    settle(
        &mut s,
        &reversed,
        Some("doc-0"),
        Some(TableSort {
            column: "title".into(),
            order: SortOrder::Descending,
        }),
    );
    let t = tree(&mut s);
    let rows_now: Vec<_> = kids(&t, table(&t))
        .into_iter()
        .filter(|c| c.role == nk_a11y::Role::TableRow)
        .collect();
    let chosen = rows_now.iter().find(|r| r.states.selected).unwrap();
    assert_eq!(chosen.attributes["rowindex"], "3");
    assert!(chosen.name.starts_with("Documento 0"));
    assert_eq!(
        kids(&t, table(&t))
            .into_iter()
            .find(|c| c.name == "Título")
            .unwrap()
            .attributes["sort"],
        "descending"
    );
}

#[test]
fn a_filter_hides_the_chosen_row_and_brings_it_back_without_choosing_another() {
    let rows = many(3);
    let mut s = ViewState::new(100);
    settle(&mut s, &rows, Some("doc-1"), None);
    let filtered = Rows {
        rows: rows
            .rows
            .iter()
            .filter(|r| r.key.0 != "doc-1")
            .cloned()
            .collect(),
        ..Default::default()
    };
    settle(&mut s, &filtered, Some("doc-1"), None);
    let t = tree(&mut s);
    assert!(
        kids(&t, table(&t)).iter().all(|c| !c.states.selected),
        "no other row is chosen while the chosen one is hidden"
    );
    settle(&mut s, &rows, Some("doc-1"), None);
    let t = tree(&mut s);
    let chosen: Vec<_> = kids(&t, table(&t))
        .into_iter()
        .filter(|c| c.states.selected)
        .collect();
    assert_eq!(chosen.len(), 1);
    assert_eq!(chosen[0].attributes["rowindex"], "2");
}

/// A folder `docs` (open, two files inside), a closed folder `music`, and a file.
fn folders(open: bool) -> Rows {
    let mut rows =
        vec![TableRow::new("docs", vec!["docs".into(), "2 MB".into(), "—".into()]).opens(open)];
    if open {
        rows.push(
            TableRow::new("docs/a", vec!["a.txt".into(), "1 MB".into(), "—".into()]).level(1),
        );
        rows.push(
            TableRow::new("docs/b", vec!["b.txt".into(), "1 MB".into(), "—".into()]).level(1),
        );
    }
    rows.push(TableRow::new("music", vec!["music".into(), "5 MB".into(), "—".into()]).opens(false));
    rows.push(TableRow::new(
        "notes",
        vec!["notes.md".into(), "1 KB".into(), "—".into()],
    ));
    Rows {
        rows,
        ..Default::default()
    }
}

#[test]
fn a_tree_opens_and_closes_its_rows_by_key_and_left_goes_to_the_parent() {
    let mut s = ViewState::new(100);
    let open = folders(true);
    settle(&mut s, &open, Some("docs/b"), None);
    s.request(&"table".into(), false);

    // The first cell moves in by level; a row inside is one deeper than its folder.
    let indent = crate::tests::tokens().table.indent;
    let top = s.rect(&"table/item/docs/cell/0/text".into()).unwrap()[0];
    let inner = s.rect(&"table/item/docs%2Fb/cell/0/text".into()).unwrap()[0];
    assert!((inner - top - indent).abs() < 0.5, "{top} {inner}");

    // Left on a row inside a folder goes to the folder.
    let a = s.key(KeyInput::Left).unwrap();
    assert_eq!(
        (a.action.as_str(), a.value),
        ("choose", Some(Value::Text("docs".into())))
    );
    settle(&mut s, &open, Some("docs"), None);
    // Left on an open folder closes it; the app hides its rows.
    let a = s.key(KeyInput::Left).unwrap();
    assert_eq!(
        (a.action.as_str(), a.value),
        ("open-row", Some(Value::Text("docs".into())))
    );
    let closed = folders(false);
    settle(&mut s, &closed, Some("docs"), None);
    // Right opens it again.
    let a = s.key(KeyInput::Right).unwrap();
    assert_eq!(
        (a.action.as_str(), a.value),
        ("open-row", Some(Value::Text("docs".into())))
    );
    settle(&mut s, &open, Some("docs"), None);
    // Right on an open folder goes to its first row.
    let a = s.key(KeyInput::Right).unwrap();
    assert_eq!(a.value, Some(Value::Text("docs/a".into())));

    // A press on a closed folder's chevron opens it, and chooses nothing.
    let chevron = s.rect(&"table/item/music/expander".into()).unwrap();
    let (x, y) = centre(chevron);
    s.pointer_motion(x, y);
    let a = s.button(true, Instant::now()).unwrap();
    assert_eq!(
        (a.action.as_str(), a.value),
        ("open-row", Some(Value::Text("music".into())))
    );
    s.button(false, Instant::now());

    let t = tree(&mut s);
    let n = table(&t);
    assert_eq!(n.role, nk_a11y::Role::TreeTable);
    let rows: Vec<_> = kids(&t, n)
        .into_iter()
        .filter(|c| c.role == nk_a11y::Role::TableRow)
        .collect();
    let docs = rows.iter().find(|r| r.name.starts_with("docs")).unwrap();
    assert!(docs.states.expandable && docs.states.expanded);
    assert_eq!(docs.attributes["level"], "1");
    let a = rows.iter().find(|r| r.name.starts_with("a.txt")).unwrap();
    assert_eq!(a.attributes["level"], "2");
    assert!(!a.states.expandable);
    let music = rows.iter().find(|r| r.name.starts_with("music")).unwrap();
    assert!(music.states.expandable && !music.states.expanded);
}

#[test]
fn a_row_without_a_cell_per_column_is_refused() {
    let mut rows = many(2);
    rows.rows[1].cells.pop();
    let keys: Vec<Key> = rows.rows.iter().map(|r| r.key.clone()).collect();
    let mut s = ViewState::new(100);
    let n = Node::from(
        Table::new("table", "Documentos", "choose", &rows, keys, ROW, None)
            .columns(columns())
            .window(Some((0., 256.))),
    );
    s.layout(
        &n,
        (480., 256.),
        1.,
        crate::tests::tokens().with_types(&crate::tests::types()),
        &mut crate::tests::backend(),
        Instant::now(),
    );
    assert!(!s.component_errors().is_empty());
}

#[test]
fn a_header_asks_for_the_other_order_only_on_the_sorted_column() {
    let by_title = TableSort::ascending("title");
    assert_eq!(
        TableSort::clicked(Some(&by_title), "title").order,
        SortOrder::Descending
    );
    assert_eq!(
        TableSort::clicked(Some(&by_title), "size"),
        TableSort::ascending("size")
    );
    assert_eq!(
        TableSort::clicked(None, "size"),
        TableSort::ascending("size")
    );
}
