// SPDX-License-Identifier: LGPL-3.0-or-later
//! A table: a long list whose rows are cells under named columns the Kit lays out, sorted from
//! its headers and, when rows open, a tree (`nk::Table`, VIEW.md §25). The list does the rest:
//! only the rows in view are built, and the selection follows the row's key.
use super::*;
use std::cell::RefCell;

/// One row of a table, as its source gives it: the model's key, the text of each cell (what
/// the row shows, unless the source builds the cell, and what a reader says for it), and in a
/// tree its level and whether it opens.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TableRow {
    pub key: Key,
    pub cells: Vec<String>,
    /// 0 for a top row; a row inside an open one is one deeper.
    #[serde(default)]
    pub level: usize,
    /// None: it does not open. Some(open): it has rows inside, shown when open.
    #[serde(default)]
    pub opens: Option<bool>,
}
impl TableRow {
    pub fn new(key: impl Into<Key>, cells: Vec<String>) -> Self {
        Self {
            key: key.into(),
            cells,
            level: 0,
            opens: None,
        }
    }
    /// How deep in a tree the row is.
    pub fn level(mut self, level: usize) -> Self {
        self.level = level;
        self
    }
    /// The row has rows inside it, shown when `open`.
    pub fn opens(mut self, open: bool) -> Self {
        self.opens = Some(open);
        self
    }
}
/// A table's rows, during its rebuild only (like `ListSource`): the row at a position of the
/// current projection, and a cell's content when it is more than its text.
pub trait TableSource {
    fn row(&self, index: usize) -> TableRow;
    /// A cell drawn as more than its text (an icon and a label, a level bar). Decorative only:
    /// no control inside; the row's text for the cell is what a reader says. `key` is the
    /// cell's namespace. None: the Kit draws the text.
    fn cell(&self, _index: usize, _column: usize, _key: &Key) -> Option<Node> {
        None
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum SortOrder {
    Ascending,
    Descending,
}
impl SortOrder {
    pub fn reversed(self) -> Self {
        match self {
            Self::Ascending => Self::Descending,
            Self::Descending => Self::Ascending,
        }
    }
}
/// Which column the app sorted its rows by, and how. The app sorts; the table shows it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TableSort {
    pub column: Key,
    pub order: SortOrder,
}
impl TableSort {
    pub fn ascending(column: impl Into<Key>) -> Self {
        Self {
            column: column.into(),
            order: SortOrder::Ascending,
        }
    }
    /// What activating `column`'s header asks for: the other order on the column already
    /// sorted by, ascending on another one.
    pub fn clicked(current: Option<&TableSort>, column: &str) -> Self {
        match current {
            Some(s) if s.column.0 == column => Self {
                column: s.column.clone(),
                order: s.order.reversed(),
            },
            _ => Self::ascending(column),
        }
    }
}
/// A column: its key (what the sort action reports), its title, and how wide it is.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TableColumn {
    pub key: Key,
    pub title: String,
    /// None: it shares the width left with the other columns that have none.
    pub width: Option<f64>,
    pub sortable: bool,
    /// Its text in the secondary ink, for what is said about the first column's item.
    pub secondary: bool,
}
impl TableColumn {
    pub fn new(key: impl Into<Key>, title: impl Into<String>) -> Self {
        Self {
            key: key.into(),
            title: title.into(),
            width: None,
            sortable: false,
            secondary: false,
        }
    }
    /// This wide, for a measured reason (a date, a size).
    pub fn width(mut self, px: f64) -> Self {
        self.width = Some(px);
        self
    }
    /// Its header sorts the rows.
    pub fn sortable(mut self) -> Self {
        self.sortable = true;
        self
    }
    pub fn secondary(mut self) -> Self {
        self.secondary = true;
        self
    }
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct Entry {
    pub(crate) row: TableRow,
    /// The cells the source built, for a row in view; empty for the selection out of view.
    cells: Vec<Option<Node>>,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct TableMode {
    pub(crate) columns: Vec<TableColumn>,
    pub(crate) sort: Option<TableSort>,
    pub(crate) sort_action: Option<String>,
    /// The action a row's opening reports, with the row's key; set, the table is a tree.
    pub(crate) open_action: Option<String>,
    /// The rows met during the build, in view or selected, by position.
    pub(crate) entries: Vec<(usize, Entry)>,
    /// In a tree, the selected row's parent: where Left goes.
    pub(crate) parent: Option<usize>,
}
impl TableMode {
    pub(crate) fn new(columns: Vec<TableColumn>) -> Self {
        Self {
            columns,
            sort: None,
            sort_action: None,
            open_action: None,
            entries: vec![],
            parent: None,
        }
    }
    fn tree(&self) -> bool {
        self.open_action.is_some()
    }
    fn entry(&self, index: usize) -> Option<&Entry> {
        self.entries
            .iter()
            .find(|(i, _)| *i == index)
            .map(|(_, e)| e)
    }
    fn sorted(&self, column: usize) -> Option<SortOrder> {
        let sort = self.sort.as_ref()?;
        (self.columns[column].key == sort.column).then_some(sort.order)
    }
}
/// The table's source as the list's: rows are read once each and kept for the table.
struct Rows<'a, S: TableSource + ?Sized> {
    source: &'a S,
    columns: usize,
    seen: RefCell<Vec<(usize, Entry)>>,
}
impl<S: TableSource + ?Sized> Rows<'_, S> {
    fn row(&self, index: usize) -> TableRow {
        if let Some((_, e)) = self.seen.borrow().iter().find(|(i, _)| *i == index) {
            return e.row.clone();
        }
        let row = self.source.row(index);
        self.seen.borrow_mut().push((
            index,
            Entry {
                row: row.clone(),
                cells: vec![],
            },
        ));
        row
    }
}
impl<S: TableSource + ?Sized> ListSource for Rows<'_, S> {
    fn item(&self, index: usize) -> RowInfo {
        let row = self.row(index);
        RowInfo {
            key: row.key,
            name: row.cells.join(", "),
        }
    }
    fn build(&self, index: usize, key: &Key) -> Node {
        self.row(index);
        let cells = (0..self.columns)
            .map(|c| {
                self.source
                    .cell(index, c, &format!("{}/cell/{c}/content", key.0).into())
            })
            .collect();
        if let Some((_, e)) = self.seen.borrow_mut().iter_mut().find(|(i, _)| *i == index) {
            e.cells = cells;
        }
        // The table lays the cells out in its body, where its tokens are.
        Node::spacer(format!("{}/cells", key.0))
    }
}
impl LongList {
    /// The list's node, its rows a table's.
    pub(crate) fn table_node<S: TableSource + ?Sized>(
        mut self,
        key: impl Into<Key>,
        name: impl Into<String>,
        changed: impl Into<String>,
        window: Option<(f64, f64)>,
        source: &S,
        mut mode: TableMode,
    ) -> Node {
        let rows = Rows {
            source,
            columns: mode.columns.len(),
            seen: RefCell::default(),
        };
        let selected = self.current(None);
        self.table = Some(Box::new(mode.clone()));
        let mut node = self.node(key, name, changed, window, &rows);
        // Left on a row inside another goes to it: the nearest row above that is less deep.
        mode.parent = selected.filter(|_| mode.tree()).and_then(|s| {
            let level = rows.row(s).level;
            (0..s).rev().find(|&j| rows.row(j).level < level)
        });
        let mut entries = rows.seen.into_inner();
        entries.sort_by_key(|(i, _)| *i);
        mode.entries = entries;
        if let Kind::Control(c) = &mut node.kind
            && let Some(part) = c.part.as_deref_mut()
            && let Part::LongList(list) = part
        {
            list.table = Some(Box::new(mode));
        }
        node
    }
    pub(super) fn table_prepare(&self, t: &TableMode) -> Result<(), String> {
        if t.columns.is_empty() {
            return Err("a table needs a column".into());
        }
        if self.columns != 1 || self.header.is_some() {
            return Err("a table lays out its own columns and header".into());
        }
        let keys: HashSet<_> = t.columns.iter().map(|c| &c.key).collect();
        if keys.len() != t.columns.len() {
            return Err("table columns need unique keys".into());
        }
        if let Some(sort) = &t.sort
            && !t.columns.iter().any(|c| c.key == sort.column)
        {
            return Err("a table is sorted by a column it does not have".into());
        }
        for (_, e) in &t.entries {
            if e.row.cells.len() != t.columns.len() {
                return Err("a table row needs one cell per column".into());
            }
            if !t.tree() && (e.row.level > 0 || e.row.opens.is_some()) {
                return Err("rows that open need the table's open action".into());
            }
            if !e.cells.iter().flatten().all(decorative) {
                return Err("a table cell must be decorative (no nested controls)".into());
            }
        }
        Ok(())
    }
    /// A row's cells under the columns, the first one moved in by its level in a tree.
    pub(super) fn table_cells(
        &self,
        t: &TableMode,
        cx: &Build<'_>,
        index: usize,
        key: &Key,
    ) -> Node {
        let style = cx.look.tokens.table;
        let text = cx
            .look
            .types
            .style(crate::Type::Body, crate::Weight::Regular);
        let Some(entry) = t.entry(index) else {
            return Node::spacer(format!("{}/cells", key.0));
        };
        let cells = t
            .columns
            .iter()
            .enumerate()
            .map(|(c, column)| {
                let cell_key = format!("{}/cell/{c}", key.0);
                let mut content = entry.cells.get(c).cloned().flatten().unwrap_or_else(|| {
                    Node::text(
                        format!("{cell_key}/text"),
                        entry.row.cells[c].clone(),
                        text.clone(),
                    )
                    .lines(1)
                    .ink(if column.secondary {
                        crate::Ink::Secondary
                    } else {
                        crate::Ink::Primary
                    })
                });
                presentational(&mut content);
                let mut parts = vec![];
                if c == 0 && t.tree() {
                    parts.push(
                        Node::row(format!("{cell_key}/indent"), vec![])
                            .width(style.indent * entry.row.level as f64),
                    );
                    parts.push(
                        Node::row(format!("{}/expander", key.0), vec![])
                            .width(style.expander)
                            .height(style.expander),
                    );
                }
                parts.push(content.grow());
                let cell = Node::row(cell_key, parts)
                    .gap(crate::Space::S1)
                    .align(crate::Align::Center);
                match column.width {
                    Some(w) => cell.width(w),
                    None => cell.grow(),
                }
            })
            .collect();
        Node::row(format!("{}/cells", key.0), cells)
            .gap(style.cell_gap)
            .align(crate::Align::Center)
            .presentational()
    }
    /// The titles over the columns, with the sort arrow beside the sorted one.
    pub(super) fn table_header(&self, t: &TableMode, cx: &Build<'_>) -> Node {
        let style = cx.look.tokens.table;
        let text = cx
            .look
            .types
            .style(crate::Type::Body, crate::Weight::Medium);
        let heads = t
            .columns
            .iter()
            .enumerate()
            .map(|(c, column)| {
                let key = cx.key(&format!("head/{c}"));
                let mut parts = vec![
                    Node::text(
                        format!("{}/title", key.0),
                        column.title.clone(),
                        text.clone(),
                    )
                    .lines(1)
                    .ink(crate::Ink::Secondary),
                ];
                if t.sorted(c).is_some() {
                    parts.push(
                        Node::row(format!("{}/sort", key.0), vec![])
                            .width(style.sort_glyph)
                            .height(style.sort_glyph),
                    );
                }
                let head = Node::row(key, parts)
                    .gap(crate::Space::S1)
                    .align(crate::Align::Center)
                    .height(self.row_height);
                match column.width {
                    Some(w) => head.width(w),
                    None => head.grow(),
                }
            })
            .collect();
        Node::row(cx.key("heads"), heads)
            .gap(style.cell_gap)
            .align(crate::Align::Center)
    }
    fn head_at(&self, t: &TableMode, read: &Read<'_>, at: (f64, f64)) -> Option<usize> {
        (0..t.columns.len()).find(|c| {
            read.part(&format!("head/{c}"))
                .is_some_and(|p| inside(p.rect, at))
        })
    }
    fn expander_at(&self, t: &TableMode, read: &Read<'_>, at: (f64, f64)) -> Option<usize> {
        if !t.tree() || !self.clip(read).is_some_and(|v| inside(v, at)) {
            return None;
        }
        self.rows
            .iter()
            .filter(|r| t.entry(r.index).is_some_and(|e| e.row.opens.is_some()))
            .find(|r| {
                read.part(&format!("{}/expander", item_suffix(&r.item.key)))
                    .is_some_and(|p| inside(p.rect, at))
            })
            .map(|r| r.index)
    }
    fn table_state<'s>(cx: &'s mut Input<'_>) -> Option<&'s mut State> {
        cx.state
            .as_deref_mut()
            .and_then(|s| s.downcast_mut::<State>())
    }
    /// The rows sorted by a column, if its header sorts them.
    fn sort_by(&self, t: &TableMode, cx: &mut Input<'_>, column: usize) {
        cx.effects.handled = true;
        let (Some(action), Some(c)) = (&t.sort_action, t.columns.get(column)) else {
            return;
        };
        if !c.sortable {
            return;
        }
        cx.effects.activate = true;
        cx.effects.redraw = true;
        cx.effects.action = Some(action.clone());
        cx.effects.value = Some(Value::Text(c.key.0.clone()));
    }
    /// A row opened or closed: the app shows or hides the rows inside it.
    fn toggle(&self, t: &TableMode, cx: &mut Input<'_>, index: usize) {
        cx.effects.handled = true;
        let (Some(action), Some(e)) = (&t.open_action, t.entry(index)) else {
            return;
        };
        if e.row.opens.is_none() {
            return;
        }
        cx.effects.activate = true;
        cx.effects.redraw = true;
        cx.effects.action = Some(action.clone());
        cx.effects.value = Some(Value::Text(e.row.key.0.clone()));
    }
    /// A press on a header sorts; on a row's chevron, opens or closes it. False: the list's.
    pub(super) fn table_press(&self, t: &TableMode, cx: &mut Input<'_>, at: (f64, f64)) -> bool {
        let Some(read) = cx.context else {
            return false;
        };
        if let Some(column) = self.head_at(t, &read, at) {
            self.sort_by(t, cx, column);
            cx.effects.focus = true;
            if let Some(s) = Self::table_state(cx) {
                s.header = None;
            }
            return true;
        }
        if let Some(index) = self.expander_at(t, &read, at) {
            self.toggle(t, cx, index);
            cx.effects.focus = true;
            return true;
        }
        if let Some(s) = Self::table_state(cx) {
            s.header = None;
        }
        false
    }
    pub(super) fn table_motion(&self, t: &TableMode, cx: &mut Input<'_>, at: Option<(f64, f64)>) {
        let hover = at.and_then(|at| {
            let read = cx.context?;
            self.head_at(t, &read, at)
                .filter(|&c| t.columns[c].sortable && t.sort_action.is_some())
        });
        if let Some(s) = Self::table_state(cx)
            && s.head_hover != hover
        {
            s.head_hover = hover;
            cx.effects.redraw = true;
        }
    }
    /// The header's keys, and a tree's Left and Right. False: the list's own.
    pub(super) fn table_key(
        &self,
        t: &TableMode,
        cx: &mut Input<'_>,
        key: crate::KeyInput,
    ) -> bool {
        use crate::KeyInput::*;
        let last = t.columns.len() - 1;
        let current = self.current(cx.state.as_deref());
        let header = cx
            .state
            .as_deref()
            .and_then(|s| s.downcast_ref::<State>())
            .and_then(|s| s.header);
        if let Some(column) = header {
            let next = match key {
                Left => column.saturating_sub(1),
                Right => (column + 1).min(last),
                Home | LineStart => 0,
                End | LineEnd => last,
                Activate => {
                    self.sort_by(t, cx, column);
                    cx.effects.keyboard_focus = true;
                    return true;
                }
                Down | PageDown => {
                    if let Some(s) = Self::table_state(cx) {
                        s.header = None;
                    }
                    cx.effects.redraw = true;
                    if self.count > 0 {
                        self.choose(cx, current.unwrap_or(0));
                    }
                    cx.effects.handled = true;
                    cx.effects.keyboard_focus = true;
                    return true;
                }
                Up | PageUp => column,
                _ => return false,
            };
            if let Some(s) = Self::table_state(cx) {
                s.header = Some(next);
            }
            cx.effects.handled = true;
            cx.effects.redraw = true;
            cx.effects.keyboard_focus = true;
            return true;
        }
        // Up from the first row goes to the headers, as in a grid.
        if key == Up && current.is_none_or(|i| i == 0) {
            let column = t
                .sort
                .as_ref()
                .and_then(|s| t.columns.iter().position(|c| c.key == s.column))
                .unwrap_or(0);
            if let Some(s) = Self::table_state(cx) {
                s.header = Some(column);
            }
            cx.effects.handled = true;
            cx.effects.redraw = true;
            cx.effects.keyboard_focus = true;
            return true;
        }
        if !t.tree() || !matches!(key, Left | Right) {
            return false;
        }
        cx.effects.handled = true;
        let Some(index) = current else {
            return true;
        };
        let opens = t.entry(index).and_then(|e| e.row.opens);
        match (key, opens) {
            (Left, Some(true)) | (Right, Some(false)) => self.toggle(t, cx, index),
            (Left, _) => {
                if let Some(parent) = t.parent {
                    self.choose(cx, parent);
                }
            }
            (Right, Some(true)) if index + 1 < self.count => self.choose(cx, index + 1),
            _ => {}
        }
        cx.effects.keyboard_focus = true;
        true
    }
    /// Space on a header sorts by it.
    pub(super) fn table_space(&self, t: &TableMode, cx: &mut Input<'_>) -> bool {
        let header = cx
            .state
            .as_deref()
            .and_then(|s| s.downcast_ref::<State>())
            .and_then(|s| s.header);
        let Some(column) = header else {
            return false;
        };
        self.sort_by(t, cx, column);
        cx.effects.keyboard_focus = true;
        true
    }
    pub(super) fn table_request(&self, t: &TableMode, cx: &mut Input<'_>, column: usize) {
        self.sort_by(t, cx, column);
        cx.effects.focus = true;
    }
    pub(super) fn table_outline(&self, cx: &Read<'_>) -> Option<FocusOutline> {
        let column = cx.state.and_then(|s| s.downcast_ref::<State>())?.header?;
        let r = cx.part(&format!("head/{column}"))?.rect;
        Some(FocusOutline::rounded(
            r,
            cx.look.tokens.radii.px(crate::Radius::Sm),
        ))
    }
    /// The header's hover, the sort arrow and the chevrons of rows that open.
    pub(super) fn table_paint(&self, t: &TableMode, cx: &mut Paint<'_>) {
        let style = cx.look.tokens.table;
        let radius = cx.look.tokens.radii.px(crate::Radius::Sm);
        let state = cx.state.and_then(|s| s.downcast_ref::<State>());
        let hover = state.and_then(|s| s.head_hover);
        let enabled = cx.interaction.enabled;
        let ink = if enabled {
            cx.look.tokens.look.primary
        } else {
            cx.look.tokens.look.disabled
        };
        if enabled
            && cx.interaction.hover
            && let Some(c) = hover
            && let Some(p) = cx.read.part(&format!("head/{c}"))
        {
            let color = cx
                .ink(ink)
                .with_alpha(cx.look.tokens.list.hover_opacity * cx.alpha as f32);
            cx.canvas.rounded_rect(rect(&p.rect), radius, color);
        }
        for c in 0..t.columns.len() {
            let (Some(order), Some(slot)) = (t.sorted(c), cx.read.part(&format!("head/{c}/sort")))
            else {
                continue;
            };
            let angle = match order {
                SortOrder::Ascending => -std::f64::consts::FRAC_PI_2,
                SortOrder::Descending => std::f64::consts::FRAC_PI_2,
            };
            let r = slot.rect;
            chevron(cx, r, style.sort_glyph, angle, ink);
        }
        if !t.tree() {
            return;
        }
        let Some(viewport) = self.clip(&cx.read) else {
            return;
        };
        cx.canvas.clip(rect(&viewport));
        for row in &self.rows {
            let Some(open) = t.entry(row.index).and_then(|e| e.row.opens) else {
                continue;
            };
            let Some(slot) = cx
                .read
                .part(&format!("{}/expander", item_suffix(&row.item.key)))
            else {
                continue;
            };
            let ink = if enabled && self.is_selected(row.index, cx.state) {
                cx.look.tokens.look.accent_fg
            } else {
                ink
            };
            let angle = if open {
                std::f64::consts::FRAC_PI_2
            } else {
                0.
            };
            chevron(cx, slot.rect, style.expander, angle, ink);
        }
        cx.canvas.pop_clip();
    }
    /// Table, its column headers, rows and cells, for a reader (VIEW.md §25).
    pub(super) fn table_semantics(
        &self,
        t: &TableMode,
        cx: &Read<'_>,
        node: &mut nk_a11y::Node,
        children: &mut Vec<SemanticChild>,
    ) {
        node.role = if t.tree() {
            nk_a11y::Role::TreeTable
        } else {
            nk_a11y::Role::Table
        };
        if self.multiple.is_some() {
            node.attributes
                .insert("multiselectable".into(), "true".into());
        }
        node.attributes
            .insert("rowcount".into(), self.count.to_string());
        node.attributes
            .insert("colcount".into(), t.columns.len().to_string());
        let bounds = |r: Rect| nk_a11y::Bounds {
            x: r[0],
            y: r[1],
            width: r[2],
            height: r[3],
        };
        for (c, column) in t.columns.iter().enumerate() {
            let mut n = nk_a11y::Node::new(0, nk_a11y::Role::ColumnHeader, column.title.clone());
            n.attributes.insert("colindex".into(), (c + 1).to_string());
            if let Some(order) = t.sorted(c) {
                n.attributes.insert(
                    "sort".into(),
                    match order {
                        SortOrder::Ascending => "ascending",
                        SortOrder::Descending => "descending",
                    }
                    .into(),
                );
            }
            n.states.disabled = !cx.interaction.enabled;
            let sorts = column.sortable && t.sort_action.is_some();
            if sorts {
                n.actions = vec![nk_a11y::Action::Activate];
            }
            if let Some(p) = cx.part(&format!("head/{c}")) {
                n.bounds = bounds(p.rect);
            }
            children.push(SemanticChild {
                key: cx.key(&format!("head/{c}")),
                node: n,
                value: sorts.then_some(Value::Column(c)),
                children: vec![],
            });
        }
        let selected = self.current(cx.state);
        let viewport = self.clip(cx);
        let mut shown: Vec<usize> = self.rows.iter().map(|r| r.index).collect();
        if let Some(index) = selected
            && !shown.contains(&index)
        {
            shown.push(index);
            shown.sort_unstable();
        }
        for index in shown {
            let Some(entry) = t.entry(index) else {
                continue;
            };
            let key = item_key(cx.key, &entry.row.key);
            let mut row =
                nk_a11y::Node::new(0, nk_a11y::Role::TableRow, entry.row.cells.join(", "));
            row.states.selected = self.is_selected(index, cx.state);
            row.states.disabled = !cx.interaction.enabled;
            row.states.offscreen = true;
            row.actions = vec![nk_a11y::Action::Activate];
            row.attributes
                .insert("rowindex".into(), (index + 1).to_string());
            if t.tree() {
                row.attributes
                    .insert("level".into(), (entry.row.level + 1).to_string());
                row.states.expandable = entry.row.opens.is_some();
                row.states.expanded = entry.row.opens == Some(true);
            }
            if let Some(r) = self.row_rect(
                cx,
                &RowInfo {
                    key: entry.row.key.clone(),
                    name: String::new(),
                },
            ) {
                row.bounds = bounds(r);
                row.states.offscreen =
                    viewport.is_none_or(|v| crate::layout::intersect(r, v).is_none());
            }
            let cells = entry
                .row
                .cells
                .iter()
                .enumerate()
                .map(|(c, text)| {
                    let cell_key: Key = format!("{}/cell/{c}", key.0).into();
                    let mut n = nk_a11y::Node::new(0, nk_a11y::Role::TableCell, text.clone());
                    n.attributes.insert("colindex".into(), (c + 1).to_string());
                    n.states.disabled = row.states.disabled;
                    n.states.offscreen = row.states.offscreen;
                    if let Some(p) = cx.placed.iter().find(|p| p.key == cell_key) {
                        n.bounds = bounds(p.rect);
                    }
                    SemanticChild {
                        key: cell_key,
                        node: n,
                        value: None,
                        children: vec![],
                    }
                })
                .collect();
            children.push(SemanticChild {
                key,
                node: row,
                value: Some(self.selection_value(index)),
                children: cells,
            });
        }
    }
}
/// The disclosure chevron of the Kit's tokens, `side` wide, turned by `angle` (0: pointing
/// to the end), in the middle of `r`.
fn chevron(cx: &mut Paint<'_>, r: Rect, side: f64, angle: f64, ink: Color) {
    let t = &cx.look.tokens.disclosure;
    let side = side.min(r[2]).min(r[3]);
    let center = (r[0] + r[2] / 2., r[1] + r[3] / 2.);
    let (sin, cos) = angle.sin_cos();
    let points = t.points.map(|(x, y)| {
        let x = (x / t.view_box - 0.5) * side;
        let y = (y / t.view_box - 0.5) * side;
        (center.0 + x * cos - y * sin, center.1 + x * sin + y * cos)
    });
    let stroke = t.stroke * side / t.view_box;
    let color = cx.ink(ink);
    cx.canvas.polyline(&points, stroke, color);
}
