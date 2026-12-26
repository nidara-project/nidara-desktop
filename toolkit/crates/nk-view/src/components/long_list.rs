// SPDX-License-Identifier: LGPL-3.0-or-later
//! Uniform-height virtualization: the app's source lives only during its rebuild.
use super::*;
use std::{collections::BTreeSet, ops::Range};
mod table;
pub(crate) use table::TableMode;
pub use table::{SortOrder, TableColumn, TableRow, TableSort, TableSource};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RowInfo {
    /// Stable model identity, scoped to this list; never a recycled viewport position.
    pub key: Key,
    pub name: String,
}
/// Model access during a rebuild only. `build` receives the row namespace; append
/// stable suffixes for its content nodes. Metadata keys must be unique within the model.
pub trait ListSource {
    fn item(&self, index: usize) -> RowInfo;
    fn build(&self, index: usize, key: &Key) -> Node;
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Row {
    index: usize,
    item: RowInfo,
    content: Node,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LongList {
    pub count: usize,
    pub selected: Option<usize>,
    pub row_height: f64,
    #[serde(default = "one")]
    pub columns: usize,
    /// A grid's tile width (`ListView::tile_width`): each tile keeps it, centred in its
    /// column, and the width left over goes between tiles. None: a tile fills its column.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tile_width: Option<f64>,
    /// What each column is (`ListView::header`): a row above the rows, with their padding so
    /// its titles stand over their columns, and not scrolled.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub header: Option<Box<Node>>,
    /// Room kept clear before the first row and after the last, that scrolls with them: what
    /// floats over the list's ends.
    #[serde(default)]
    pub clear: (f64, f64),
    pub activate: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub multiple: Option<MultipleSelection>,
    /// Ordered model keys for single selection by identity. No offscreen row is needed
    /// to report a keyboard jump to its key.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) selection_keys: Option<Vec<Key>>,
    /// Its rows a table's: cells under columns, headers that sort, rows that open (§25).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) table: Option<Box<TableMode>>,
    first: usize,
    rows: Vec<Row>,
    selected_item: Option<RowInfo>,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MultipleSelection {
    pub selected: BTreeSet<usize>,
    pub anchor: Option<usize>,
    pub changed: String,
}

fn one() -> usize {
    1
}

enum Select {
    Replace,
    Toggle,
    Extend { keep: bool },
    Add,
    All,
}

#[derive(Default)]
struct State {
    model: Option<(usize, Option<Key>)>,
    pending: Option<usize>,
    last_clicked: Option<Key>,
    reveal: bool,
    requested: Option<Range<usize>>,
    revision: u64,
    /// A table's header column holding the keyboard, and the one under the pointer.
    header: Option<usize>,
    head_hover: Option<usize>,
}
impl State {
    fn advance(&mut self) {
        self.revision = self
            .revision
            .checked_add(1)
            .expect("list revision exhausted");
    }
}
fn item_suffix(item: &Key) -> String {
    format!("item/{}", item.0.replace('%', "%25").replace('/', "%2F"))
}
pub(crate) fn item_key(owner: &Key, item: &Key) -> Key {
    format!("{}/{}", owner.0, item_suffix(item)).into()
}
fn inside(r: Rect, at: (f64, f64)) -> bool {
    at.0 >= r[0] && at.0 < r[0] + r[2] && at.1 >= r[1] && at.1 < r[1] + r[3]
}
fn decorative(node: &Node) -> bool {
    match &node.kind {
        Kind::Control(_) | Kind::Scroll(_) => false,
        Kind::Stack(s) => s.children.iter().all(decorative),
        Kind::Frame(p) => decorative(&p.child),
        Kind::Group(g) => decorative(&g.child),
        Kind::Reveal(r) => decorative(&r.child),
        Kind::Overlay(o) => decorative(&o.base) && o.layers.iter().all(|l| decorative(&l.child)),
        Kind::Constraints(g) => g.items.iter().all(|c| decorative(&c.child)),
        Kind::Grid(g) => g.cells.iter().all(|c| decorative(&c.child)),
        Kind::Drawing(d) => !d.part.component().contains_controls() && decorative(&d.child),
        _ => true,
    }
}
// Row names/selection come from the list; decorative structure must not introduce
// extra reader containers beside its Option nodes. Layout and material stay intact.
fn presentational(node: &mut Node) {
    node.presentation = true;
    match &mut node.kind {
        Kind::Stack(s) => s.children.iter_mut().for_each(presentational),
        Kind::Frame(p) => presentational(&mut p.child),
        Kind::Group(g) => presentational(&mut g.child),
        Kind::Reveal(r) => presentational(&mut r.child),
        Kind::Overlay(o) => {
            presentational(&mut o.base);
            for l in &mut o.layers {
                presentational(&mut l.child);
            }
        }
        Kind::Constraints(g) => {
            for c in &mut g.items {
                presentational(&mut c.child);
            }
        }
        Kind::Grid(g) => {
            for c in &mut g.cells {
                presentational(&mut c.child);
            }
        }
        Kind::Drawing(d) => presentational(&mut d.child),
        _ => {}
    }
}
impl LongList {
    pub fn new(count: usize, selected: usize, row_height: f64) -> Self {
        Self {
            count,
            selected: Some(selected),
            row_height,
            columns: 1,
            tile_width: None,
            header: None,
            clear: (0., 0.),
            activate: None,
            multiple: None,
            selection_keys: None,
            table: None,
            first: 0,
            rows: vec![],
            selected_item: None,
        }
    }
    pub fn scroll_key(key: &Key) -> Key {
        format!("{}/scroll", key.0).into()
    }
    pub fn range(&self, window: Option<(f64, f64)>) -> Range<usize> {
        if self.count == 0
            || self.columns == 0
            || !self.row_height.is_finite()
            || self.row_height <= 0.
        {
            return 0..0;
        }
        let Some((offset, height)) =
            window.filter(|(o, h)| o.is_finite() && h.is_finite() && *h > 0.)
        else {
            let start = self.current(None).unwrap_or_default() / self.columns * self.columns;
            return start..start.saturating_add(self.columns).min(self.count);
        };
        let offset = offset.max(0.) - self.lead();
        let start = (offset.max(0.) / self.row_height).floor() as usize;
        let end = ((offset + height).max(0.) / self.row_height).ceil() as usize;
        let first = start
            .saturating_sub(1)
            .saturating_mul(self.columns)
            .min(self.count);
        let last = end
            .saturating_add(1)
            .saturating_mul(self.columns)
            .min(self.count);
        first..last
    }
    /// Query metadata for visible rows (+ the selection), build only the requested range.
    pub(crate) fn node<S: ListSource + ?Sized>(
        mut self,
        key: impl Into<Key>,
        name: impl Into<String>,
        changed: impl Into<String>,
        window: Option<(f64, f64)>,
        source: &S,
    ) -> Node {
        let key = key.into();
        let range = self.range(window);
        self.first = range.start;
        self.rows = range
            .map(|index| {
                let item = source.item(index);
                let mut content = source.build(index, &item_key(&key, &item.key));
                presentational(&mut content);
                Row {
                    index,
                    item,
                    content,
                }
            })
            .collect();
        self.selected_item = self.current(None).map(|selected| {
            self.rows
                .iter()
                .find(|r| r.index == selected)
                .map_or_else(|| source.item(selected), |r| r.item.clone())
        });
        let mut n = Node::control(
            key.clone(),
            name,
            changed,
            Node::spacer(format!("{}/body", key.0)),
        );
        if let Kind::Control(c) = &mut n.kind {
            c.part = Some(Box::new(Part::LongList(self)));
        }
        n
    }
    /// The room before the first row that scrolls with it. Under a row naming the columns
    /// there is none: that row stays, below what floats, and the rows go under it.
    fn lead(&self) -> f64 {
        if self.table.is_some() || self.header.is_some() {
            0.
        } else {
            self.clear.0
        }
    }
    /// Where the row of `index` starts in what scrolls.
    fn row_top(&self, index: usize) -> f64 {
        self.lead() + (index / self.columns) as f64 * self.row_height
    }
    fn built(&self) -> Range<usize> {
        self.first..self.first + self.rows.len()
    }
    fn current(&self, state: Option<&dyn Any>) -> Option<usize> {
        let last = self.count.checked_sub(1)?;
        state
            .and_then(|s| s.downcast_ref::<State>())
            .and_then(|s| s.pending)
            .or(self.selected)
            .map(|index| index.min(last))
    }
    fn selection_value(&self, index: usize) -> Value {
        match &self.selection_keys {
            Some(keys) => Value::Text(keys[index].0.clone()),
            None => Value::Index(index),
        }
    }
    fn row_rect(&self, read: &Read<'_>, item: &RowInfo) -> Option<Rect> {
        read.part(&item_suffix(&item.key)).map(|p| p.rect)
    }
    fn viewport(&self, read: &Read<'_>) -> Option<(Rect, f64)> {
        let p = read.part("scroll")?;
        let crate::layout::What::Scroll { offset, .. } = p.what else {
            return None;
        };
        Some((p.rect, offset))
    }
    fn clip(&self, read: &Read<'_>) -> Option<Rect> {
        crate::layout::intersect(self.viewport(read)?.0, read.visible)
    }
    fn choose(&self, cx: &mut Input<'_>, index: usize) {
        cx.effects.handled = true;
        if self.count == 0 || index >= self.count {
            return;
        }
        let before = self.current(cx.state.as_deref());
        if let Some(s) = cx
            .state
            .as_deref_mut()
            .and_then(|s| s.downcast_mut::<State>())
        {
            s.pending = Some(index);
            s.reveal = true;
        }
        if let Some(read) = &cx.context {
            cx.effects.reveal = Some(RevealRect {
                region: Self::scroll_key(read.key),
                rect: [0., self.row_top(index), 0., self.row_height + self.clear.1],
            });
        }
        if before != Some(index) {
            cx.effects.redraw = true;
            cx.effects.activate = true;
            cx.effects.value = Some(self.selection_value(index));
        }
    }
    fn is_selected(&self, index: usize, state: Option<&dyn Any>) -> bool {
        self.multiple.as_ref().map_or_else(
            || self.current(state) == Some(index),
            |multi| multi.selected.contains(&index),
        )
    }
    fn select(&self, cx: &mut Input<'_>, index: usize, change: Select) {
        let Some(multi) = &self.multiple else {
            self.choose(cx, index);
            return;
        };
        let current = self.current(cx.state.as_deref());
        let anchor = multi
            .anchor
            .filter(|&i| i < self.count)
            .or(current)
            .unwrap_or(index);
        let mut indices = match change {
            Select::Replace | Select::Extend { keep: false } | Select::All => BTreeSet::new(),
            _ => multi.selected.clone(),
        };
        let anchor = match change {
            Select::Replace => {
                indices.insert(index);
                index
            }
            Select::Toggle => {
                if !indices.remove(&index) {
                    indices.insert(index);
                }
                index
            }
            Select::Extend { .. } => {
                indices.extend(anchor.min(index)..=anchor.max(index));
                anchor
            }
            Select::Add => {
                indices.insert(index);
                index
            }
            Select::All => {
                indices = (0..self.count).collect();
                anchor
            }
        };
        indices.retain(|&i| i < self.count);
        self.choose(cx, index);
        cx.effects.activate = true;
        cx.effects.redraw = true;
        cx.effects.action = Some(multi.changed.clone());
        cx.effects.value = Some(Value::Selection {
            cursor: index,
            anchor,
            indices,
        });
    }
    /// Where no row is: a selection of several is emptied, its place kept for the keyboard.
    fn unpick(&self, cx: &mut Input<'_>) {
        let Some(multi) = &self.multiple else { return };
        cx.effects.handled = true;
        cx.effects.focus = true;
        if multi.selected.is_empty() {
            return;
        }
        let cursor = self.current(cx.state.as_deref()).unwrap_or_default();
        cx.effects.activate = true;
        cx.effects.redraw = true;
        cx.effects.action = Some(multi.changed.clone());
        cx.effects.value = Some(Value::Selection {
            cursor,
            anchor: cursor,
            indices: BTreeSet::new(),
        });
    }
    fn info(&self, index: usize) -> Option<&RowInfo> {
        self.rows
            .iter()
            .find(|r| r.index == index)
            .map(|r| &r.item)
            .or_else(|| {
                (self.current(None) == Some(index))
                    .then_some(self.selected_item.as_ref())
                    .flatten()
            })
    }
}
impl Component for LongList {
    fn focus_outline(&self, cx: &Read<'_>) -> Option<FocusOutline> {
        if self.table.is_some()
            && let Some(outline) = self.table_outline(cx)
        {
            return Some(outline);
        }
        let viewport = self.viewport(cx)?.0;
        let selected = self.current(cx.state);
        let bounds = if let Some(selected) = selected {
            let row = self.rows.iter().find(|row| row.index == selected)?;
            let r = self.row_rect(cx, &row.item)?;
            let inset = cx.look.tokens.list.inset;
            [
                r[0] + inset,
                r[1] + inset,
                (r[2] - 2. * inset).max(0.),
                (r[3] - 2. * inset).max(0.),
            ]
        } else {
            viewport
        };
        let mut outline = FocusOutline::rounded(bounds, cx.look.tokens.radii.px(crate::Radius::Sm));
        // Clip a focused row to the viewport. Without a selection the ring
        // surrounds the viewport itself.
        outline.clip = selected.map(|_| viewport);
        Some(outline)
    }
    fn state(&self) -> Option<Box<dyn Any>> {
        Some(Box::<State>::default())
    }
    fn prepare(&self, _cx: &mut Prepare<'_>) -> Result<(), String> {
        if self.columns == 0
            || !self.row_height.is_finite()
            || self.row_height <= 0.
            || !(self.row_height * self.count as f64).is_finite()
        {
            return Err("list requires finite positive uniform row height".into());
        }
        if let Some(t) = &self.table {
            self.table_prepare(t)?;
        }
        if self.first > self.count || self.rows.len() > self.count - self.first {
            return Err("list range exceeds model".into());
        }
        if let Some(keys) = &self.selection_keys {
            if self.multiple.is_some() {
                return Err("keyed list selection requires single selection".into());
            }
            if keys.len() != self.count || keys.iter().collect::<HashSet<_>>().len() != self.count {
                return Err("keyed list selection requires one unique key per model row".into());
            }
        }
        let mut keys = HashSet::new();
        for (at, row) in self.rows.iter().enumerate() {
            if row.index != self.first + at || !keys.insert(&row.item.key) {
                return Err("list rows need ordered indices and unique model keys".into());
            }
            if !decorative(&row.content) {
                return Err(
                    "list row content must be decorative (no nested controls/scroll regions)"
                        .into(),
                );
            }
            if let Some(keys) = &self.selection_keys
                && keys[row.index] != row.item.key
            {
                return Err("keyed list selection disagrees with visible row identity".into());
            }
        }
        if let Some(index) = self.current(None) {
            let item = self
                .selected_item
                .as_ref()
                .ok_or("list selection has no metadata")?;
            if let Some(keys) = &self.selection_keys
                && keys[index] != item.key
            {
                return Err("keyed list selection disagrees with selected row identity".into());
            }
            if let Some(row) = self.rows.iter().find(|r| r.index == index) {
                if row.item != *item {
                    return Err("list selection identity disagrees with row".into());
                }
            } else if keys.contains(&item.key) {
                return Err("list selection reuses another item's key".into());
            }
        } else if self.selected_item.is_some() {
            return Err("list without a selection has selection metadata".into());
        }
        Ok(())
    }
    fn reconcile(&self, state: Option<&mut dyn Any>) {
        let Some(s) = state.and_then(|s| s.downcast_mut::<State>()) else {
            return;
        };
        let model = self
            .current(None)
            .map(|i| (i, self.selected_item.as_ref().map(|m| m.key.clone())));
        if s.model != model {
            s.reveal = true;
        }
        s.model = model;
        s.pending = None;
        if s.requested.as_ref() == Some(&self.built()) {
            s.requested = None;
            s.advance();
        }
    }
    fn revision(&self, state: Option<&dyn Any>) -> Option<u64> {
        state
            .and_then(|s| s.downcast_ref::<State>())
            .map(|s| s.revision)
    }
    fn body(&self, cx: &Build<'_>) -> Node {
        let inset = cx.look.tokens.list.inset + cx.look.tokens.spacing.px(crate::Space::S2);
        let mut nodes = vec![Node::placeholder(
            cx.key("before"),
            self.row_top(self.first),
        )];
        for band in self.rows.chunks(self.columns) {
            let mut cells = Vec::with_capacity(self.columns);
            for row in band {
                let key = item_key(cx.key, &row.item.key);
                // An `nk::ListRow` brings its own padding: the list adds only the highlight's
                // inset around it, so its text lines up with the same row in a group.
                let inset = if row.content.list_row {
                    cx.look.tokens.list.inset
                } else {
                    inset
                };
                // The row is a control the pointer picks (`Select`): the keys pass it by and
                // a reader hears it through the list, as an option.
                let mut cell = Node::control(
                    key.clone(),
                    row.item.name.clone(),
                    String::new(),
                    Node::row(
                        format!("{}/body", key.0),
                        vec![
                            Node::row(format!("{}/leading", key.0), vec![]).width(inset),
                            match &self.table {
                                Some(t) => self.table_cells(t, cx, row.index, &key),
                                None => row.content.clone(),
                            }
                            .grow(),
                            Node::row(format!("{}/trailing", key.0), vec![]).width(inset),
                        ],
                    )
                    .align(crate::Align::Center),
                )
                .height(self.row_height)
                .enabled(cx.enabled)
                .pointer_only()
                .presentational();
                if let Kind::Control(c) = &mut cell.kind {
                    c.part = Some(Box::new(Part::ListViewRow(ListViewRow {
                        owner: cx.key.clone(),
                        item: row.index,
                        selected: self.is_selected(row.index, cx.state),
                    })));
                }
                cells.push(match self.tile_width.filter(|_| self.columns > 1) {
                    // A tile of its own size, whatever the window's: its wash and its hit are
                    // the tile's, never the column's (#1148: a selected tile stretched with
                    // the window).
                    Some(width) => Node::row(format!("{}/slot", key.0), vec![cell.width(width)])
                        .justify(crate::Justify::Center)
                        .grow(),
                    None => cell.grow(),
                });
            }
            let band_key = cx.key(&format!("band/{}", band[0].index));
            if self.columns == 1 {
                nodes.push(cells.pop().expect("one cell"));
            } else {
                while cells.len() < self.columns {
                    cells.push(
                        Node::row(format!("{}/empty/{}", band_key.0, cells.len()), vec![]).grow(),
                    );
                }
                nodes.push(Node::equal_row(band_key, cells));
            }
        }
        nodes.push(Node::placeholder(
            cx.key("after"),
            (self.count.div_ceil(self.columns) - self.built().end.div_ceil(self.columns)) as f64
                * self.row_height
                + self.clear.1,
        ));
        let rows = Node::scroll(cx.key("scroll"), Node::column(cx.key("rows"), nodes))
            .floating_top(self.lead())
            .presentational()
            .grow();
        let (header, gap) = match (&self.table, &self.header) {
            (Some(t), _) => (self.table_header(t, cx), cx.look.tokens.table.header_gap),
            (None, Some(header)) => ((**header).clone(), crate::Space::S1),
            (None, None) => return rows.across(crate::Align::Stretch),
        };
        // Under a header a row fades out as it leaves, instead of being cut by its edge.
        let rows = rows.soft_top();
        let key = cx.key("header");
        let header = Node::row(
            key.clone(),
            vec![
                Node::row(format!("{}/leading", key.0), vec![]).width(inset),
                header.grow(),
                Node::row(format!("{}/trailing", key.0), vec![]).width(inset),
            ],
        )
        .align(crate::Align::Center)
        .margin_resolved(self.clear.0, 0., 0., 0.)
        .presentational();
        Node::column(cx.key("with-header"), vec![header, rows])
            .gap(gap)
            .grow()
            .across(crate::Align::Stretch)
    }
    fn frame(&self, _look: ComponentContext<'_>) -> FrameSpec {
        FrameSpec {
            least: (0., self.row_height),
        }
    }
    fn arrange(&self, cx: &mut Input<'_>) {
        let Some(read) = cx.context else {
            return;
        };
        if !read.showing || self.viewport(&read).is_none() {
            if let Some(s) = cx
                .state
                .as_deref_mut()
                .and_then(|s| s.downcast_mut::<State>())
                && s.requested.take().is_some()
            {
                s.advance();
            }
            return;
        }
        let (viewport, offset) = self.viewport(&read).unwrap();
        if viewport[3] <= 0. {
            return;
        }
        let selected = self.current(cx.state.as_deref());
        let Some(s) = cx
            .state
            .as_deref_mut()
            .and_then(|s| s.downcast_mut::<State>())
        else {
            return;
        };
        let mut wanted_offset = offset;
        if s.reveal
            && let Some(index) = selected
        {
            let top = self.row_top(index);
            let row = self.row_height + self.clear.1;
            wanted_offset = crate::layout::reveal_under(offset, viewport[3], self.lead(), top, row);
            cx.effects.reveal = Some(RevealRect {
                region: Self::scroll_key(read.key),
                rect: [0., top, 0., row],
            });
        }
        s.reveal = false;
        let range = self.range(Some((wanted_offset, viewport[3])));
        if self.built() == range {
            if s.requested.take().is_some() {
                s.advance();
            }
        } else if s.requested.as_ref() != Some(&range) {
            s.requested = Some(range);
            s.advance();
            cx.effects.host.push(HostRequest::Rebuild {
                target: read.reply_target(TypeId::of::<Self>(), s.revision),
            });
        }
    }
    fn value(&self, state: Option<&dyn Any>) -> Option<Value> {
        self.current(state).map(|index| self.selection_value(index))
    }
    fn contains_controls(&self) -> bool {
        true
    }
    fn pointer_motion(&self, cx: &mut Input<'_>, at: (f64, f64)) {
        if let Some(t) = &self.table {
            self.table_motion(t, cx, Some(at));
        }
    }
    fn pointer_leave(&self, cx: &mut Input<'_>) {
        if let Some(t) = &self.table {
            self.table_motion(t, cx, None);
        }
    }
    /// The pointer on the list but on no row: a table's header.
    fn press_with_modifiers(
        &self,
        cx: &mut Input<'_>,
        at: (f64, f64),
        _modifiers: nk_wayland::PointerModifiers,
    ) {
        if let Some(t) = &self.table
            && self.table_press(t, cx, at)
        {
            return;
        }
        self.unpick(cx);
    }
    /// A row not chosen is chosen; one of those chosen leaves them all. Where no row is,
    /// nothing is chosen.
    fn keeps_choice(&self) -> bool {
        true
    }
    fn keeps_picked(
        &self,
        state: Option<&dyn Any>,
        index: usize,
        modifiers: nk_wayland::PointerModifiers,
    ) -> bool {
        let several = self.multiple.as_ref().is_some_and(|m| m.selected.len() > 1);
        several && !modifiers.ctrl && !modifiers.shift && self.is_selected(index, state)
    }
    fn context(&self, cx: &mut Input<'_>, item: Option<usize>, _at: (f64, f64)) {
        match item {
            Some(i) if !self.is_selected(i, cx.state.as_deref()) => {
                self.select(cx, i, Select::Replace);
            }
            Some(_) => {}
            None => self.unpick(cx),
        }
        cx.effects.handled = true;
        cx.effects.focus = true;
    }
    /// A row was pressed (`Select`): chosen, or with Ctrl and Shift added to the selection;
    /// a second click on the same row activates it.
    fn pick(
        &self,
        cx: &mut Input<'_>,
        index: usize,
        at: (f64, f64),
        modifiers: nk_wayland::PointerModifiers,
    ) {
        cx.effects.handled = true;
        if let Some(t) = &self.table
            && self.table_press(t, cx, at)
        {
            return;
        }
        let Some(read) = cx.context else {
            return;
        };
        let Some(info) = self.info(index) else {
            return;
        };
        let plain = self.multiple.is_none() || (!modifiers.ctrl && !modifiers.shift);
        let double = plain
            && cx
                .state
                .as_deref()
                .and_then(|s| s.downcast_ref::<State>())
                .is_some_and(|s| s.last_clicked.as_ref() == Some(&info.key))
            && read.clicks == 2;
        if double {
            self.choose(cx, index);
        } else {
            let change = if modifiers.shift {
                Select::Extend {
                    keep: modifiers.ctrl,
                }
            } else if modifiers.ctrl {
                Select::Toggle
            } else {
                Select::Replace
            };
            self.select(cx, index, change);
        }
        cx.effects.focus = true;
        if let Some(s) = cx
            .state
            .as_deref_mut()
            .and_then(|s| s.downcast_mut::<State>())
        {
            s.last_clicked = plain.then(|| info.key.clone());
        }
        if double && let Some(action) = &self.activate {
            cx.effects.activate = true;
            cx.effects.action = Some(action.clone());
            cx.effects.value = Some(self.selection_value(index));
        }
    }
    fn release(&self, cx: &mut Input<'_>, _at: (f64, f64)) {
        cx.effects.handled = true;
    }
    fn enter(&self, cx: &mut Input<'_>) {
        if let Some(t) = &self.table
            && self.table_space(t, cx)
        {
            return;
        }
        if self.activate.is_some() && self.count > 0 {
            self.key(cx, crate::KeyInput::Activate);
        }
    }
    fn key_event(&self, cx: &mut Input<'_>, key: &nk_wayland::Key) {
        let space = key.sym == 0x20;
        if space
            && let Some(t) = &self.table
            && self.table_space(t, cx)
        {
            return;
        }
        let all = self.multiple.is_some() && key.ctrl && !key.alt && matches!(key.sym, 0x61 | 0x41);
        if !space && !all {
            return;
        }
        cx.effects.handled = true;
        if self.multiple.is_none() || self.count == 0 {
            return;
        }
        let index = self.current(cx.state.as_deref()).unwrap_or_default();
        self.select(cx, index, if all { Select::All } else { Select::Toggle });
        cx.effects.keyboard_focus = true;
    }
    fn key(&self, cx: &mut Input<'_>, key: crate::KeyInput) {
        use crate::KeyInput::*;
        if let Some(t) = &self.table
            && self.table_key(t, cx, key)
        {
            return;
        }
        if self.count == 0 {
            cx.effects.handled = matches!(
                key,
                Up | Down | Home | End | LineStart | LineEnd | PageUp | PageDown | Activate
            );
            return;
        }
        let current = self.current(cx.state.as_deref());
        let page = cx
            .context
            .as_ref()
            .and_then(|r| self.viewport(r))
            .map_or(1, |(r, _)| {
                let clear = self.lead() + self.clear.1;
                ((r[3] - clear) / self.row_height).floor().max(1.) as usize
            });
        let index = match key {
            Left if self.columns > 1 => current.map_or(0, |i| i.saturating_sub(1)),
            Right if self.columns > 1 => current.map_or(0, |i| (i + 1).min(self.count - 1)),
            Up => current.map_or(0, |i| i.saturating_sub(self.columns)),
            Down => current.map_or(0, |i| i.saturating_add(self.columns).min(self.count - 1)),
            Home | LineStart => 0,
            End | LineEnd => self.count - 1,
            PageUp => current.map_or(0, |i| i.saturating_sub(page.saturating_mul(self.columns))),
            PageDown => current.map_or(0, |i| {
                i.saturating_add(page.saturating_mul(self.columns))
                    .min(self.count - 1)
            }),
            Activate => {
                cx.effects.handled = true;
                if let (Some(action), Some(current)) = (&self.activate, current) {
                    cx.effects.activate = true;
                    cx.effects.action = Some(action.clone());
                    cx.effects.value = Some(self.selection_value(current));
                }
                return;
            }
            _ => return,
        };
        self.choose(cx, index);
        cx.effects.keyboard_focus = true;
    }
    fn request(&self, cx: &mut Input<'_>, request: Request) {
        if let (Some(t), Request::Set(Value::Column(column))) = (&self.table, &request) {
            self.table_request(t, cx, *column);
            return;
        }
        let index = match (&self.selection_keys, request) {
            (_, Request::Set(Value::Index(index))) => Some(index),
            (Some(keys), Request::Set(Value::Text(key))) => {
                keys.iter().position(|entry| entry.0 == key)
            }
            (_, Request::Activate) => {
                self.key(cx, crate::KeyInput::Activate);
                return;
            }
            _ => return,
        };
        if let Some(index) = index.filter(|&index| index < self.count) {
            self.select(cx, index, Select::Add);
            cx.effects.focus = true;
            cx.effects.keyboard_focus = true;
        } else {
            cx.effects.handled = true;
        }
    }
    fn content_ink(&self, cx: &Read<'_>, _at: Rect, ink: Color) -> Color {
        if !cx.interaction.enabled {
            return cx.look.tokens.look.disabled;
        }
        ink
    }
    fn paint(&self, cx: &mut Paint<'_>, phase: PaintPhase) {
        if phase != PaintPhase::Under {
            return;
        }
        let Some(viewport) = self.clip(&cx.read) else {
            return;
        };
        let style = &cx.look.tokens.list;
        let radius = cx.look.tokens.radii.px(crate::Radius::Sm);
        cx.canvas.clip(rect(&viewport));
        for row in &self.rows {
            let Some(mut bounds) = self.row_rect(&cx.read, &row.item) else {
                continue;
            };
            bounds = [
                bounds[0] + style.inset,
                bounds[1] + style.inset,
                (bounds[2] - 2. * style.inset).max(0.),
                (bounds[3] - 2. * style.inset).max(0.),
            ];
            if self.is_selected(row.index, cx.state) {
                let color = cx.ink(cx.look.tokens.look.accent).with_alpha(
                    cx.alpha as f32
                        * if cx.interaction.enabled {
                            1.
                        } else {
                            cx.look.tokens.button.disabled_opacity as f32
                        },
                );
                cx.canvas.rounded_rect(rect(&bounds), radius, color);
            }
        }
        cx.canvas.pop_clip();
        if let Some(t) = &self.table {
            self.table_paint(t, cx);
        }
    }
    fn semantics(
        &self,
        cx: &Read<'_>,
        node: &mut nk_a11y::Node,
        children: &mut Vec<SemanticChild>,
    ) {
        if let Some(t) = &self.table {
            self.table_semantics(t, cx, node, children);
            return;
        }
        node.role = nk_a11y::Role::ListBox;
        if self.multiple.is_some() {
            node.attributes
                .insert("multiselectable".into(), "true".into());
        }
        node.attributes
            .insert("setsize".into(), self.count.to_string());
        let selected = self.current(cx.state);
        let mut items: Vec<_> = self.rows.iter().map(|r| (r.index, &r.item)).collect();
        if let Some(index) = selected
            && !items.iter().any(|(i, _)| *i == index)
            && let Some(item) = self.info(index)
        {
            items.push((index, item));
            items.sort_by_key(|(i, _)| *i);
        }
        let viewport = self.clip(cx);
        for (index, item) in items {
            let mut n = nk_a11y::Node::new(0, nk_a11y::Role::Option, item.name.clone());
            n.states.selected = self.is_selected(index, cx.state);
            n.states.disabled = !cx.interaction.enabled;
            n.states.offscreen = true;
            n.actions = vec![nk_a11y::Action::Activate];
            n.attributes
                .insert("posinset".into(), (index + 1).to_string());
            n.attributes
                .insert("setsize".into(), self.count.to_string());
            if let Some(r) = self.row_rect(cx, item) {
                n.bounds = nk_a11y::Bounds {
                    x: r[0],
                    y: r[1],
                    width: r[2],
                    height: r[3],
                };
                n.states.offscreen =
                    viewport.is_none_or(|v| crate::layout::intersect(r, v).is_none());
            }
            children.push(SemanticChild {
                key: item_key(cx.key, &item.key),
                node: n,
                value: Some(self.selection_value(index)),
                children: vec![],
            });
        }
    }
}

/// A row of a long list: a control the pointer picks, its list choosing (`Select`). It paints
/// the pointer over it and the press; the list paints the selection.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ListViewRow {
    owner: Key,
    item: usize,
    selected: bool,
}

impl Component for ListViewRow {
    fn body(&self, cx: &Build<'_>) -> Node {
        cx.child.clone()
    }
    fn select_behavior(&self) -> Option<crate::state::Select> {
        Some(crate::state::Select {
            owner: self.owner.clone(),
            item: self.item,
        })
    }
    /// Its text over the accent the list fills the chosen row with.
    fn content_ink(&self, cx: &Read<'_>, _at: Rect, ink: Color) -> Color {
        let look = &cx.look.tokens.look;
        match (cx.interaction.enabled, self.selected) {
            (false, _) => look.disabled,
            (true, true) => look.accent_fg,
            (true, false) => ink,
        }
    }
    fn focus_outline(&self, _cx: &Read<'_>) -> Option<FocusOutline> {
        None
    }
    fn paint(&self, cx: &mut Paint<'_>, phase: PaintPhase) {
        let i = cx.interaction;
        if phase != PaintPhase::Under || self.selected || !i.enabled || !(i.hover || i.pressed) {
            return;
        }
        let style = &cx.look.tokens.list;
        let r = cx.rect;
        let bounds = [
            r[0] + style.inset,
            r[1] + style.inset,
            (r[2] - 2. * style.inset).max(0.),
            (r[3] - 2. * style.inset).max(0.),
        ];
        let color = cx
            .ink(cx.look.tokens.look.primary)
            .with_alpha(style.hover_opacity * cx.alpha as f32);
        cx.canvas.clip(rect(&cx.visible));
        cx.canvas.rounded_rect(
            rect(&bounds),
            cx.look.tokens.radii.px(crate::Radius::Sm),
            color,
        );
        cx.canvas.pop_clip();
    }
}
