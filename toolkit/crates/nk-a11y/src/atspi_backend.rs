// SPDX-License-Identifier: LGPL-3.0-or-later
use crate::*;
use atspi_common::{Role as AtRole, State, StateSet};
use futures_lite::StreamExt;
use std::{
    collections::HashMap,
    sync::{
        Mutex,
        atomic::{AtomicU64, Ordering},
    },
};

/// Snapshot-bound publication token captured when the request is authorized.
pub type VersionedCallback = Arc<dyn Fn(u64, Request) + Send + Sync>;
use zbus::{
    blocking::{Connection, Proxy, connection::Builder},
    fdo, interface,
    zvariant::{OwnedObjectPath, Value},
};
type Address = (String, OwnedObjectPath);
const REGISTRY: &str = "org.a11y.atspi.Registry";
const ROOT: &str = "/org/a11y/atspi/accessible/root";
const NULL: &str = "/org/a11y/atspi/null";
fn path(id: NodeId) -> String {
    if id == 0 {
        ROOT.into()
    } else {
        format!("/org/a11y/atspi/accessible/n{id}")
    }
}
fn error(e: impl std::fmt::Display) -> String {
    e.to_string()
}
#[derive(Clone)]
struct Object {
    id: NodeId,
    tree: Arc<Mutex<Tree>>,
    bus: String,
    callback: VersionedCallback,
    revision: Arc<AtomicU64>,
}
impl Object {
    fn node(&self) -> fdo::Result<Node> {
        self.tree
            .lock()
            .unwrap()
            .nodes
            .get(&self.id)
            .cloned()
            .ok_or_else(|| fdo::Error::UnknownObject("retired node".into()))
    }
    fn address(&self, id: NodeId) -> Address {
        (
            self.bus.clone(),
            OwnedObjectPath::try_from(path(id)).unwrap(),
        )
    }
    fn null(&self) -> Address {
        (String::new(), OwnedObjectPath::try_from(NULL).unwrap())
    }
    fn children(&self) -> Vec<NodeId> {
        if self.id == 0 {
            vec![self.tree.lock().unwrap().root]
        } else {
            self.node().map(|n| n.children).unwrap_or_default()
        }
    }
    fn parent_id(&self) -> Option<NodeId> {
        let tree = self.tree.lock().unwrap();
        if self.id == tree.root {
            Some(0)
        } else {
            tree.nodes
                .values()
                .find(|n| n.children.contains(&self.id))
                .map(|n| n.id)
        }
    }
    fn request(&self, action: Action, request: Request) -> bool {
        let revision = {
            let tree = self.tree.lock().unwrap();
            let Some(n) = tree.nodes.get(&self.id) else {
                return false;
            };
            if !n.actions.contains(&action) || n.states.disabled || n.states.hidden {
                return false;
            }
            // The publisher writes both tree and token under this very lock.
            self.revision.load(Ordering::Relaxed)
        };
        (self.callback)(revision, request);
        true
    }
    fn text(&self) -> fdo::Result<CharacterText> {
        let n = self.node()?;
        n.text
            .unwrap_or_default()
            .characters()
            .map_err(fdo::Error::InvalidArgs)
    }
    fn selection(&self, start: i32, end: i32) -> bool {
        let Ok(t) = self.text() else { return false };
        let (Ok(start), Ok(end)) = (
            usize::try_from(start)
                .ok()
                .and_then(|c| byte_offset(&t.text, c).ok())
                .ok_or(()),
            usize::try_from(end)
                .ok()
                .and_then(|c| byte_offset(&t.text, c).ok())
                .ok_or(()),
        ) else {
            return false;
        };
        self.request(
            Action::SetSelection,
            Request::SetSelection(self.id, start..end),
        )
    }
    fn text_extents(&self, start: i32, end: i32, coord: u32) -> fdo::Result<(i32, i32, i32, i32)> {
        if coord != 1 {
            return Err(fdo::Error::NotSupported(
                "text geometry uses window coordinates".into(),
            ));
        }
        let t = self
            .node()?
            .text
            .ok_or_else(|| fdo::Error::NotSupported("no text geometry".into()))?;
        let count = t.text.chars().count() as i32;
        let end = if end == -1 { count } else { end };
        if start < 0 || end < start || end > count {
            return Err(fdo::Error::InvalidArgs("text geometry range".into()));
        }
        let start = byte_offset(&t.text, start as usize).map_err(fdo::Error::InvalidArgs)?;
        let end = byte_offset(&t.text, end as usize).map_err(fdo::Error::InvalidArgs)?;
        let geometry = t
            .geometry
            .ok_or_else(|| fdo::Error::NotSupported("no text layout geometry".into()))?;
        let r = geometry
            .extents(start..end, t.text.len())
            .map_err(fdo::Error::InvalidArgs)?;
        let (x, y) = (r.x.floor(), r.y.floor());
        let (width, height) = ((r.x + r.width).ceil() - x, (r.y + r.height).ceil() - y);
        if [x, y]
            .iter()
            .any(|v| *v < i32::MIN as f64 || *v > i32::MAX as f64)
            || [width, height].iter().any(|v| *v > i32::MAX as f64)
        {
            return Err(fdo::Error::InvalidArgs(
                "text geometry exceeds AT-SPI integer coordinates".into(),
            ));
        }
        Ok((x as i32, y as i32, width as i32, height as i32))
    }
    fn slice(&self, start: i32, end: i32) -> fdo::Result<String> {
        let t = self.text()?;
        let count = t.text.chars().count() as i32;
        let end = if end == -1 { count } else { end };
        if start < 0 || end < start || end > count {
            return Err(fdo::Error::InvalidArgs("text range".into()));
        }
        Ok(t.text
            .chars()
            .skip(start as usize)
            .take((end - start) as usize)
            .collect())
    }
}
fn role(n: &Node) -> AtRole {
    match n.role {
        Role::Window => AtRole::Frame,
        Role::Dialog => AtRole::Dialog,
        Role::Label => AtRole::Label,
        Role::Image => AtRole::Image,
        Role::TextInput if n.attributes.contains_key("multiline") => AtRole::Text,
        Role::TextInput => AtRole::Entry,
        Role::Password => AtRole::PasswordText,
        Role::ComboBox => AtRole::ComboBox,
        Role::ListBox => AtRole::ListBox,
        Role::Option => AtRole::ListItem,
        Role::CheckBox => AtRole::CheckBox,
        Role::Button => AtRole::Button,
        Role::ToggleButton => AtRole::ToggleButton,
        Role::Panel => AtRole::Panel,
        Role::Notification => AtRole::Notification,
        Role::Alert => AtRole::Alert,
        Role::List => AtRole::List,
        Role::ScrollPane => AtRole::ScrollPane,
        Role::MenuBar => AtRole::MenuBar,
        Role::Menu => AtRole::Menu,
        Role::MenuItem => AtRole::MenuItem,
        Role::CheckMenuItem => AtRole::CheckMenuItem,
        Role::RadioMenuItem => AtRole::RadioMenuItem,
        Role::Separator => AtRole::Separator,
        Role::RadioButton => AtRole::RadioButton,
        Role::Slider => AtRole::Slider,
        Role::SpinButton => AtRole::SpinButton,
        Role::Table => AtRole::Table,
        Role::TreeTable => AtRole::TreeTable,
        Role::TableRow => AtRole::TableRow,
        Role::TableCell => AtRole::TableCell,
        Role::ColumnHeader => AtRole::ColumnHeader,
        Role::TabList => AtRole::PageTabList,
        Role::Tab => AtRole::PageTab,
        Role::Link => AtRole::Link,
        Role::LevelBar => AtRole::LevelBar,
        Role::ProgressBar => AtRole::ProgressBar,
        Role::ToolBar => AtRole::ToolBar,
        Role::SplitPane => AtRole::SplitPane,
        Role::Grouping => AtRole::Grouping,
    }
}
fn states(n: &Node) -> StateSet {
    let mut s = StateSet::empty();
    for (yes, state) in [
        (!n.states.hidden, State::Visible),
        (n.states.active, State::Active),
        (!n.states.hidden && !n.states.offscreen, State::Showing),
        (!n.states.disabled, State::Enabled),
        (!n.states.disabled, State::Sensitive),
        (n.actions.contains(&Action::Focus), State::Focusable),
        (n.states.focused, State::Focused),
        (n.states.checked, State::Checked),
        (
            matches!(
                n.role,
                Role::CheckBox | Role::ToggleButton | Role::RadioButton
            ),
            State::Checkable,
        ),
        (n.role == Role::Slider, State::Horizontal),
        (n.states.expanded, State::Expanded),
        (
            n.role == Role::ComboBox || n.states.expandable,
            State::Expandable,
        ),
        (n.states.selected, State::Selected),
        (
            n.attributes.contains_key("multiselectable"),
            State::Multiselectable,
        ),
        (
            matches!(n.role, Role::Option | Role::TableRow | Role::Tab),
            State::Selectable,
        ),
        (n.states.invalid, State::InvalidEntry),
        (n.actions.contains(&Action::SetText), State::Editable),
        (n.attributes.contains_key("multiline"), State::MultiLine),
        (n.role == Role::Dialog || n.states.modal, State::Modal),
    ] {
        if yes {
            s.insert(state);
        }
    }
    s
}
#[interface(name = "org.a11y.atspi.Accessible")]
impl Object {
    #[zbus(property)]
    fn name(&self) -> String {
        if self.id == 0 {
            let tree = self.tree.lock().unwrap();
            tree.nodes
                .get(&tree.root)
                .map(|n| n.attributes.get("application-name").unwrap_or(&n.name))
                .cloned()
                .unwrap_or_default()
        } else {
            self.node().map(|n| n.name).unwrap_or_default()
        }
    }
    #[zbus(property)]
    fn description(&self) -> String {
        self.node().map(|n| n.description).unwrap_or_default()
    }
    #[zbus(property)]
    fn parent(&self) -> Address {
        self.parent_id()
            .map(|id| self.address(id))
            .unwrap_or_else(|| {
                (
                    "org.a11y.atspi.Registry".into(),
                    OwnedObjectPath::try_from(ROOT).unwrap(),
                )
            })
    }
    #[zbus(property)]
    fn child_count(&self) -> i32 {
        self.children().len() as i32
    }
    #[zbus(property)]
    fn locale(&self) -> &str {
        "en_US.UTF-8"
    }
    #[zbus(property)]
    fn accessible_id(&self) -> String {
        format!("nk-{}", self.id)
    }
    fn get_child_at_index(&self, index: i32) -> (Address,) {
        (self
            .children()
            .get(index as usize)
            .map(|id| self.address(*id))
            .unwrap_or_else(|| self.null()),)
    }
    fn get_children(&self) -> Vec<Address> {
        self.children().iter().map(|id| self.address(*id)).collect()
    }
    fn get_index_in_parent(&self) -> i32 {
        let tree = self.tree.lock().unwrap();
        tree.nodes
            .values()
            .find_map(|n| n.children.iter().position(|id| *id == self.id))
            .unwrap_or(0) as i32
    }
    fn get_role(&self) -> u32 {
        if self.id == 0 {
            AtRole::Application as u32
        } else {
            self.node().map(|n| role(&n) as u32).unwrap_or(0)
        }
    }
    fn get_role_name(&self) -> String {
        self.node()
            .map(|n| format!("{:?}", role(&n)))
            .unwrap_or("application".into())
    }
    fn get_localized_role_name(&self) -> String {
        self.get_role_name()
    }
    fn get_state(&self) -> StateSet {
        self.node().map(|n| states(&n)).unwrap_or_default()
    }
    fn get_attributes(&self) -> HashMap<String, String> {
        self.node()
            .map(|n| n.attributes.into_iter().collect())
            .unwrap_or_default()
    }
    fn get_relation_set(&self) -> Vec<(u32, Vec<Address>)> {
        let mut relations: BTreeMap<u32, Vec<Address>> = BTreeMap::new();
        if let Ok(n) = self.node() {
            for r in n.relations {
                let (kind, target) = match r {
                    Relation::LabelledBy(id) => (atspi_common::RelationType::LabelledBy, id),
                    Relation::LabelFor(id) => (atspi_common::RelationType::LabelFor, id),
                    Relation::DescribedBy(id) => (atspi_common::RelationType::DescribedBy, id),
                    Relation::DescriptionFor(id) => {
                        (atspi_common::RelationType::DescriptionFor, id)
                    }
                };
                relations
                    .entry(kind as u32)
                    .or_default()
                    .push(self.address(target));
            }
        }
        relations.into_iter().collect()
    }
    fn get_application(&self) -> (Address,) {
        (self.address(0),)
    }
    fn get_interfaces(&self) -> Vec<String> {
        let mut v = vec!["org.a11y.atspi.Accessible".into()];
        if self.id == 0 {
            v.push("org.a11y.atspi.Application".into());
        } else {
            v.push("org.a11y.atspi.Component".into());
            if let Ok(n) = self.node() {
                if !n.actions.is_empty() {
                    v.push("org.a11y.atspi.Action".into());
                }
                if n.text.is_some() {
                    v.push("org.a11y.atspi.Text".into());
                }
                if n.actions.contains(&Action::SetText) {
                    v.push("org.a11y.atspi.EditableText".into());
                }
                if n.role.is_selection_container() {
                    v.push("org.a11y.atspi.Selection".into());
                }
                if n.value.is_some() {
                    v.push("org.a11y.atspi.Value".into());
                }
                if n.role.is_table() {
                    v.push("org.a11y.atspi.Table".into());
                }
                if n.role == Role::TableCell {
                    v.push("org.a11y.atspi.TableCell".into());
                }
            }
        }
        v
    }
}
struct AppInterface {
    id: i32,
}
#[interface(name = "org.a11y.atspi.Application")]
impl AppInterface {
    #[zbus(property)]
    fn toolkit_name(&self) -> &str {
        "Nidara Kit"
    }
    #[zbus(property)]
    fn version(&self) -> &str {
        env!("CARGO_PKG_VERSION")
    }
    #[zbus(property)]
    fn atspi_version(&self) -> &str {
        "2.1"
    }
    #[zbus(property)]
    fn id(&self) -> i32 {
        self.id
    }
    #[zbus(property)]
    fn set_id(&mut self, id: i32) {
        self.id = id;
    }
}
struct Component(Object);
#[interface(name = "org.a11y.atspi.Component")]
impl Component {
    fn grab_focus(&self) -> bool {
        self.0.request(Action::Focus, Request::Focus(self.0.id))
    }
    fn get_extents(&self, coord_type: u32) -> fdo::Result<((i32, i32, i32, i32),)> {
        if coord_type != 1 {
            return Err(fdo::Error::NotSupported(
                "phase 0 exposes window coordinates; Wayland supplies no global window origin"
                    .into(),
            ));
        }
        let n = self.0.node()?;
        Ok(((
            n.bounds.x as i32,
            n.bounds.y as i32,
            n.bounds.width as i32,
            n.bounds.height as i32,
        ),))
    }
    fn get_position(&self, c: u32) -> fdo::Result<(i32, i32)> {
        let (x, y, _, _) = self.get_extents(c)?.0;
        Ok((x, y))
    }
    fn get_size(&self) -> fdo::Result<(i32, i32)> {
        let (_, _, w, h) = self.get_extents(1)?.0;
        Ok((w, h))
    }
    fn get_layer(&self) -> u32 {
        3
    }
    fn get_alpha(&self) -> f64 {
        1.
    }
}
struct Actions(Object);
impl Actions {
    fn declared(&self) -> Vec<Action> {
        self.0
            .node()
            .ok()
            .filter(|n| !n.states.disabled)
            .map(|n| {
                n.actions
                    .into_iter()
                    .filter(|a| matches!(a, Action::Activate | Action::Named(_)))
                    .collect()
            })
            .unwrap_or_default()
    }
    fn named(&self, index: i32) -> Option<Action> {
        self.declared().get(usize::try_from(index).ok()?).cloned()
    }
}
#[interface(name = "org.a11y.atspi.Action")]
impl Actions {
    #[zbus(property)]
    fn n_actions(&self) -> i32 {
        self.declared().len() as i32
    }
    fn get_name(&self, index: i32) -> String {
        match self.named(index) {
            Some(Action::Activate) => "click".into(),
            Some(Action::Named(name)) => name.into(),
            _ => String::new(),
        }
    }
    fn get_localized_name(&self, index: i32) -> String {
        let name = self.get_name(index);
        if name.is_empty() {
            return name;
        }
        self.0
            .node()
            .ok()
            .and_then(|n| n.action_labels.get(&name).cloned())
            .unwrap_or(name)
    }
    fn get_description(&self, index: i32) -> String {
        self.get_localized_name(index)
    }
    fn get_key_binding(&self, _index: i32) -> &str {
        ""
    }
    fn get_actions(&self) -> Vec<(String, String, String)> {
        (0..self.n_actions())
            .map(|i| {
                let name = self.get_name(i);
                let description = if name == "click" {
                    "Activate".into()
                } else {
                    self.get_description(i)
                };
                (name, description, String::new())
            })
            .collect()
    }
    fn do_action(&self, index: i32) -> bool {
        match self.named(index) {
            Some(Action::Activate) => self
                .0
                .request(Action::Activate, Request::Activate(self.0.id)),
            Some(Action::Named(name)) => self
                .0
                .request(Action::Named(name), Request::Named(self.0.id, name.into())),
            _ => false,
        }
    }
}
/// Read from the tree; choosing goes through the app (`Request::Activate` on the option),
/// like a click. Deselecting has no meaning for a single-choice combo box.
struct Selection(Object);
impl Selection {
    fn selected(&self) -> Vec<NodeId> {
        self.0.tree.lock().unwrap().selected_children(self.0.id)
    }
    fn child(&self, index: i32) -> Option<NodeId> {
        let tree = self.0.tree.lock().unwrap();
        let n = tree.nodes.get(&self.0.id)?;
        n.children.get(usize::try_from(index).ok()?).copied()
    }
}
#[interface(name = "org.a11y.atspi.Selection")]
impl Selection {
    #[zbus(property)]
    fn n_selected_children(&self) -> i32 {
        self.selected().len() as i32
    }
    fn get_selected_child(&self, index: i32) -> (Address,) {
        let id = usize::try_from(index)
            .ok()
            .and_then(|i| self.selected().get(i).copied());
        (id.map_or_else(|| self.0.null(), |id| self.0.address(id)),)
    }
    fn select_child(&self, index: i32) -> bool {
        let (revision, id) = {
            let tree = self.0.tree.lock().unwrap();
            let Some(combo) = tree.nodes.get(&self.0.id) else {
                return false;
            };
            if !combo.role.is_selection_container() || combo.states.disabled || combo.states.hidden
            {
                return false;
            }
            let Some(id) = usize::try_from(index)
                .ok()
                .and_then(|i| combo.children.get(i))
                .copied()
            else {
                return false;
            };
            let Some(option) = tree.nodes.get(&id) else {
                return false;
            };
            if !option.actions.contains(&Action::Activate)
                || option.states.disabled
                || option.states.hidden
            {
                return false;
            }
            if combo.attributes.contains_key("multiselectable") && option.states.selected {
                return true;
            }
            (self.0.revision.load(Ordering::Relaxed), id)
        };
        // Selection authorizes the option, not the combo's separate "open" action.
        (self.0.callback)(revision, Request::Activate(id));
        true
    }
    fn deselect_selected_child(&self, _index: i32) -> bool {
        false
    }
    fn is_child_selected(&self, index: i32) -> bool {
        self.child(index)
            .is_some_and(|id| self.selected().contains(&id))
    }
    fn select_all(&self) -> bool {
        false
    }
    fn clear_selection(&self) -> bool {
        false
    }
    fn deselect_child(&self, _index: i32) -> bool {
        false
    }
}
/// Read from the tree; a value set from outside goes through the app (`Request::SetValue`),
/// which clamps and steps it as its keys do — never written here.
struct ValueIface(Object);
impl ValueIface {
    fn value(&self) -> fdo::Result<ValueInfo> {
        self.0
            .node()?
            .value
            .ok_or_else(|| fdo::Error::NotSupported("no value".into()))
    }
}
#[interface(name = "org.a11y.atspi.Value")]
impl ValueIface {
    #[zbus(property)]
    fn minimum_value(&self) -> fdo::Result<f64> {
        Ok(self.value()?.min)
    }
    #[zbus(property)]
    fn maximum_value(&self) -> fdo::Result<f64> {
        Ok(self.value()?.max)
    }
    #[zbus(property)]
    fn minimum_increment(&self) -> fdo::Result<f64> {
        Ok(self.value()?.step)
    }
    #[zbus(property)]
    fn current_value(&self) -> fdo::Result<f64> {
        Ok(self.value()?.current)
    }
    #[zbus(property)]
    fn set_current_value(&self, value: f64) -> zbus::Result<()> {
        if !value.is_finite()
            || !self
                .0
                .request(Action::SetValue, Request::SetValue(self.0.id, value))
        {
            return Err(fdo::Error::AccessDenied("value cannot be set".into()).into());
        }
        Ok(())
    }
    #[zbus(property)]
    fn text(&self) -> fdo::Result<String> {
        Ok(self.value()?.text)
    }
}
/// A table's shape and its cells, read from the tree: the table's `rowcount`/`colcount`, each
/// row's `rowindex`, each cell's and header's `colindex` (all 1-based, as ARIA has them). A
/// row the view has not built (out of view) has no cell to give: null, as GTK's do.
struct TableIface(Object);
fn index_attr(n: &Node, name: &str) -> Option<i32> {
    n.attributes
        .get(name)
        .and_then(|v| v.parse::<i32>().ok())
        .map(|v| v - 1)
}
impl TableIface {
    fn count(&self, name: &str) -> i32 {
        self.0
            .node()
            .ok()
            .and_then(|n| n.attributes.get(name).and_then(|v| v.parse().ok()))
            .unwrap_or(0)
    }
    /// The table's children of a role, with their 0-based index from `attr`.
    fn parts(&self, role: Role, attr: &str) -> Vec<(i32, Node)> {
        let tree = self.0.tree.lock().unwrap();
        let Some(table) = tree.nodes.get(&self.0.id) else {
            return vec![];
        };
        table
            .children
            .iter()
            .filter_map(|id| tree.nodes.get(id))
            .filter(|n| n.role == role)
            .filter_map(|n| Some((index_attr(n, attr)?, n.clone())))
            .collect()
    }
    fn row(&self, row: i32) -> Option<Node> {
        self.parts(Role::TableRow, "rowindex")
            .into_iter()
            .find(|(i, _)| *i == row)
            .map(|(_, n)| n)
    }
    fn cell(&self, row: i32, column: i32) -> Option<NodeId> {
        let row = self.row(row)?;
        let tree = self.0.tree.lock().unwrap();
        row.children.iter().copied().find(|id| {
            tree.nodes
                .get(id)
                .is_some_and(|c| index_attr(c, "colindex") == Some(column))
        })
    }
    fn header(&self, column: i32) -> Option<Node> {
        self.parts(Role::ColumnHeader, "colindex")
            .into_iter()
            .find(|(i, _)| *i == column)
            .map(|(_, n)| n)
    }
    fn selected_rows(&self) -> Vec<i32> {
        self.parts(Role::TableRow, "rowindex")
            .into_iter()
            .filter(|(_, n)| n.states.selected)
            .map(|(i, _)| i)
            .collect()
    }
    fn columns(&self) -> i32 {
        self.count("colcount").max(1)
    }
}
#[interface(name = "org.a11y.atspi.Table")]
impl TableIface {
    #[zbus(property)]
    fn n_rows(&self) -> i32 {
        self.count("rowcount")
    }
    #[zbus(property)]
    fn n_columns(&self) -> i32 {
        self.count("colcount")
    }
    #[zbus(property)]
    fn caption(&self) -> Address {
        self.0.null()
    }
    #[zbus(property)]
    fn summary(&self) -> Address {
        self.0.null()
    }
    #[zbus(property)]
    fn n_selected_rows(&self) -> i32 {
        self.selected_rows().len() as i32
    }
    #[zbus(property)]
    fn n_selected_columns(&self) -> i32 {
        0
    }
    fn get_accessible_at(&self, row: i32, column: i32) -> (Address,) {
        (self
            .cell(row, column)
            .map_or_else(|| self.0.null(), |id| self.0.address(id)),)
    }
    fn get_index_at(&self, row: i32, column: i32) -> i32 {
        row * self.columns() + column
    }
    fn get_row_at_index(&self, index: i32) -> i32 {
        index / self.columns()
    }
    fn get_column_at_index(&self, index: i32) -> i32 {
        index % self.columns()
    }
    fn get_row_description(&self, _row: i32) -> String {
        String::new()
    }
    fn get_column_description(&self, column: i32) -> String {
        self.header(column).map(|n| n.name).unwrap_or_default()
    }
    fn get_row_extent_at(&self, _row: i32, _column: i32) -> i32 {
        1
    }
    fn get_column_extent_at(&self, _row: i32, _column: i32) -> i32 {
        1
    }
    fn get_row_header(&self, _row: i32) -> (Address,) {
        (self.0.null(),)
    }
    fn get_column_header(&self, column: i32) -> (Address,) {
        (self
            .header(column)
            .map_or_else(|| self.0.null(), |n| self.0.address(n.id)),)
    }
    fn get_selected_rows(&self) -> Vec<i32> {
        self.selected_rows()
    }
    fn get_selected_columns(&self) -> Vec<i32> {
        vec![]
    }
    fn is_row_selected(&self, row: i32) -> bool {
        self.row(row).is_some_and(|n| n.states.selected)
    }
    fn is_column_selected(&self, _column: i32) -> bool {
        false
    }
    fn is_selected(&self, row: i32, _column: i32) -> bool {
        self.is_row_selected(row)
    }
    /// Choosing a row goes through the app, as activating it does: only a built one.
    fn add_row_selection(&self, row: i32) -> bool {
        let Some(n) = self.row(row) else {
            return false;
        };
        if n.states.selected {
            return true;
        }
        Object {
            id: n.id,
            ..self.0.clone()
        }
        .request(Action::Activate, Request::Activate(n.id))
    }
    fn add_column_selection(&self, _column: i32) -> bool {
        false
    }
    fn remove_row_selection(&self, _row: i32) -> bool {
        false
    }
    fn remove_column_selection(&self, _column: i32) -> bool {
        false
    }
    fn get_row_column_extents_at_index(&self, index: i32) -> (bool, i32, i32, i32, i32, bool) {
        let (row, column) = (index / self.columns(), index % self.columns());
        let found = self.cell(row, column).is_some();
        (found, row, column, 1, 1, found && self.is_row_selected(row))
    }
}
/// A cell's place, its table and its column's header, read from the tree (`TableIface`).
struct TableCellIface(Object);
impl TableCellIface {
    /// The cell's row and that row's table.
    fn row_and_table(&self) -> Option<(Node, Node)> {
        let tree = self.0.tree.lock().unwrap();
        let row = tree
            .nodes
            .values()
            .find(|n| n.children.contains(&self.0.id))?
            .clone();
        let table = tree
            .nodes
            .values()
            .find(|n| n.children.contains(&row.id))?
            .clone();
        Some((row, table))
    }
    fn place(&self) -> (i32, i32) {
        let column = self
            .0
            .node()
            .ok()
            .and_then(|n| index_attr(&n, "colindex"))
            .unwrap_or(-1);
        let row = self
            .row_and_table()
            .and_then(|(row, _)| index_attr(&row, "rowindex"))
            .unwrap_or(-1);
        (row, column)
    }
}
#[interface(name = "org.a11y.atspi.TableCell")]
impl TableCellIface {
    #[zbus(property)]
    fn column_span(&self) -> i32 {
        1
    }
    #[zbus(property)]
    fn row_span(&self) -> i32 {
        1
    }
    #[zbus(property)]
    fn position(&self) -> (i32, i32) {
        self.place()
    }
    #[zbus(property)]
    fn table(&self) -> Address {
        self.row_and_table()
            .map_or_else(|| self.0.null(), |(_, t)| self.0.address(t.id))
    }
    fn get_row_column_span(&self) -> (bool, i32, i32, i32, i32) {
        let (row, column) = self.place();
        (row >= 0 && column >= 0, row, column, 1, 1)
    }
    fn get_column_header_cells(&self) -> Vec<Address> {
        let (_, column) = self.place();
        let Some((_, table)) = self.row_and_table() else {
            return vec![];
        };
        let tree = self.0.tree.lock().unwrap();
        table
            .children
            .iter()
            .filter_map(|id| tree.nodes.get(id))
            .filter(|n| n.role == Role::ColumnHeader && index_attr(n, "colindex") == Some(column))
            .map(|n| self.0.address(n.id))
            .collect()
    }
    fn get_row_header_cells(&self) -> Vec<Address> {
        vec![]
    }
}
struct Text(Object);
#[interface(name = "org.a11y.atspi.Text")]
impl Text {
    #[zbus(property)]
    fn character_count(&self) -> fdo::Result<i32> {
        Ok(self.0.text()?.text.chars().count() as i32)
    }
    #[zbus(property)]
    fn caret_offset(&self) -> fdo::Result<i32> {
        Ok(self.0.text()?.caret as i32)
    }
    fn get_text(&self, start: i32, end: i32) -> fdo::Result<String> {
        self.0.slice(start, end)
    }
    fn get_range_extents(
        &self,
        start: i32,
        end: i32,
        coord_type: u32,
    ) -> fdo::Result<(i32, i32, i32, i32)> {
        self.0.text_extents(start, end, coord_type)
    }
    fn get_character_extents(
        &self,
        offset: i32,
        coord_type: u32,
    ) -> fdo::Result<(i32, i32, i32, i32)> {
        let end = offset
            .checked_add(1)
            .ok_or_else(|| fdo::Error::InvalidArgs("character offset".into()))?;
        self.0.text_extents(offset, end, coord_type)
    }
    fn get_character_at_offset(&self, offset: i32) -> fdo::Result<i32> {
        Ok(self
            .0
            .text()?
            .text
            .chars()
            .nth(offset as usize)
            .map_or(0, |c| c as i32))
    }
    fn set_caret_offset(&self, offset: i32) -> bool {
        self.0.selection(offset, offset)
    }
    fn get_n_selections(&self) -> fdo::Result<i32> {
        let t = self.0.text()?;
        Ok(i32::from(t.anchor != t.caret))
    }
    fn get_selection(&self, _index: i32) -> fdo::Result<(i32, i32)> {
        let t = self.0.text()?;
        Ok((t.anchor.min(t.caret) as i32, t.anchor.max(t.caret) as i32))
    }
    fn add_selection(&self, start: i32, end: i32) -> bool {
        self.0.selection(start, end)
    }
    fn set_selection(&self, index: i32, start: i32, end: i32) -> bool {
        index == 0 && self.0.selection(start, end)
    }
    fn remove_selection(&self, index: i32) -> bool {
        index == 0 && self.caret_offset().is_ok_and(|c| self.0.selection(c, c))
    }
    fn get_string_at_offset(
        &self,
        offset: i32,
        granularity: u32,
    ) -> fdo::Result<(String, i32, i32)> {
        let t = self.0.text()?;
        let i = usize::try_from(offset).map_err(|_| fdo::Error::InvalidArgs("offset".into()))?;
        let r = match granularity {
            0 => Some(i..i + 1),
            1 => t.words.into_iter().find(|r| r.contains(&i)),
            3 => t.lines.into_iter().find(|r| r.contains(&i)),
            _ => None,
        }
        .unwrap_or(i..i);
        Ok((
            self.0.slice(r.start as i32, r.end as i32)?,
            r.start as i32,
            r.end as i32,
        ))
    }
    fn get_text_at_offset(&self, offset: i32, boundary: u32) -> fdo::Result<(String, i32, i32)> {
        self.get_string_at_offset(
            offset,
            match boundary {
                0 => 0,
                1 | 2 => 1,
                5 | 6 => 3,
                _ => 4,
            },
        )
    }
    fn get_default_attributes(&self) -> HashMap<String, String> {
        HashMap::new()
    }
    fn get_attribute_run(
        &self,
        _offset: i32,
        _include: bool,
    ) -> fdo::Result<(HashMap<String, String>, i32, i32)> {
        Ok((HashMap::new(), 0, self.character_count()?))
    }
}
struct Editable(Object);
#[interface(name = "org.a11y.atspi.EditableText")]
impl Editable {
    fn set_text_contents(&self, text: &str) -> bool {
        self.0
            .request(Action::SetText, Request::SetText(self.0.id, text.into()))
    }
}
struct Cache;
#[interface(name = "org.a11y.atspi.Cache")]
impl Cache {
    fn get_items(&self) -> Vec<atspi_common::CacheItem> {
        vec![]
    }
}
pub struct Backend {
    connection: Connection,
    shared: Arc<Mutex<Tree>>,
    snapshot: Snapshot,
    callback: VersionedCallback,
    revision: Arc<AtomicU64>,
    registered: BTreeSet<NodeId>,
    registry_owner: String,
}
impl Backend {
    pub fn new(tree: Tree, callback: Callback) -> Result<Self> {
        Self::new_versioned(tree, 0, Arc::new(move |_, request| callback(request)))
    }
    pub fn new_versioned(tree: Tree, revision: u64, callback: VersionedCallback) -> Result<Self> {
        let session = Connection::session().map_err(error)?;
        let bus =
            Proxy::new(&session, "org.a11y.Bus", "/org/a11y/bus", "org.a11y.Bus").map_err(error)?;
        let address: String = bus.call("GetAddress", &()).map_err(error)?;
        Self::on_bus(&address, tree, revision, callback)
    }
    /// The backend on the accessibility bus at `address`, embedded in its registry.
    fn on_bus(
        address: &str,
        tree: Tree,
        revision: u64,
        callback: VersionedCallback,
    ) -> Result<Self> {
        let mut snapshot = Snapshot::default();
        let tree = snapshot.accept(tree)?;
        let connection = Builder::address(address)
            .map_err(error)?
            .build()
            .map_err(error)?;
        let mut b = Self {
            connection,
            shared: Arc::new(Mutex::new(tree.clone())),
            revision: Arc::new(AtomicU64::new(revision)),
            snapshot,
            callback,
            registered: BTreeSet::new(),
            registry_owner: String::new(),
        };
        b.connection
            .object_server()
            .at("/org/a11y/atspi/cache", Cache)
            .map_err(error)?;
        b.register(0)?;
        for id in tree.nodes.keys() {
            b.register(*id)?;
        }
        let root = b.object(0).address(0);
        let socket =
            Proxy::new(&b.connection, REGISTRY, ROOT, "org.a11y.atspi.Socket").map_err(error)?;
        let reply = socket.call_method("Embed", &(root,)).map_err(error)?;
        let _desktop: Address = reply.body().deserialize().map_err(error)?;
        b.registry_owner = reply
            .header()
            .sender()
            .ok_or("AT-SPI registry reply lacked an owner")?
            .to_string();
        b.snapshot.tree = Some(tree);
        Ok(b)
    }
    /// One notification for a replaced registry or disconnected accessibility bus.
    /// Dropping the task cancels the subscription with the worker.
    pub(crate) fn watch_registry(
        &self,
        status: std::sync::mpsc::Sender<Result<()>>,
    ) -> zbus::Task<()> {
        let connection = self.connection.inner().clone();
        let owner = self.registry_owner.clone();
        self.connection.inner().executor().spawn(
            async move {
                let watch = async {
                    let socket =
                        zbus::Proxy::new(&connection, REGISTRY, ROOT, "org.a11y.atspi.Socket")
                            .await
                            .map_err(error)?;
                    let mut changes = socket.receive_owner_changed().await.map_err(error)?;
                    let bus = fdo::DBusProxy::new(&connection).await.map_err(error)?;
                    let name = zbus::names::BusName::try_from(REGISTRY).map_err(error)?;
                    // Compare after subscribing in case the registry changed during Embed.
                    if bus.get_name_owner(name).await.map_err(error)?.as_str() == owner {
                        let _ = changes.next().await;
                    }
                    Ok::<(), String>(())
                };
                let reason = watch
                    .await
                    .err()
                    .unwrap_or_else(|| "AT-SPI registry disconnected or changed owner".into());
                let _ = status.send(Err(reason));
            },
            "nk-a11y registry watch",
        )
    }

    fn object(&self, id: NodeId) -> Object {
        Object {
            id,
            tree: self.shared.clone(),
            bus: self.connection.unique_name().unwrap().to_string(),
            callback: self.callback.clone(),
            revision: self.revision.clone(),
        }
    }
    fn register(&mut self, id: NodeId) -> Result<()> {
        if !self.registered.insert(id) {
            return Ok(());
        }
        let p = path(id);
        let s = self.connection.object_server();
        let o = self.object(id);
        s.at(p.clone(), o.clone()).map_err(error)?;
        if id == 0 {
            s.at(p, AppInterface { id: 0 }).map_err(error)?;
        } else {
            s.at(p.clone(), Component(o.clone())).map_err(error)?;
            s.at(p.clone(), Actions(o.clone())).map_err(error)?;
            let n = o.node().map_err(error)?;
            if n.text.is_some() {
                s.at(p.clone(), Text(o.clone())).map_err(error)?;
            }
            if n.role.is_selection_container() {
                s.at(p.clone(), Selection(o.clone())).map_err(error)?;
            }
            if n.value.is_some() {
                s.at(p.clone(), ValueIface(o.clone())).map_err(error)?;
            }
            if n.role.is_table() {
                s.at(p.clone(), TableIface(o.clone())).map_err(error)?;
            }
            if n.role == Role::TableCell {
                s.at(p.clone(), TableCellIface(o.clone())).map_err(error)?;
            }
            if n.actions.contains(&Action::SetText) {
                s.at(p, Editable(o)).map_err(error)?;
            }
        }
        Ok(())
    }
    /// Withdraw a node that left the tree: its object and every interface it was given.
    /// Only its id and role stay (`Snapshot`), so it can come back as the same thing, and
    /// a reader that still holds it is told it no longer exists (E3).
    fn unregister(&mut self, id: NodeId) -> Result<()> {
        if id == 0 || !self.registered.remove(&id) {
            return Ok(());
        }
        fn gone(removed: zbus::Result<bool>) -> Result<()> {
            match removed {
                Ok(_) | Err(zbus::Error::InterfaceNotFound) => Ok(()),
                Err(e) => Err(error(e)),
            }
        }
        let p = path(id);
        let s = self.connection.object_server();
        gone(s.remove::<Component, _>(p.as_str()))?;
        gone(s.remove::<Actions, _>(p.as_str()))?;
        gone(s.remove::<Text, _>(p.as_str()))?;
        gone(s.remove::<Selection, _>(p.as_str()))?;
        gone(s.remove::<ValueIface, _>(p.as_str()))?;
        gone(s.remove::<TableIface, _>(p.as_str()))?;
        gone(s.remove::<TableCellIface, _>(p.as_str()))?;
        gone(s.remove::<Editable, _>(p.as_str()))?;
        gone(s.remove::<Object, _>(p.as_str()))
    }
    fn emit(
        &self,
        id: NodeId,
        member: &str,
        kind: &str,
        a: i32,
        b: i32,
        value: Value<'_>,
    ) -> Result<()> {
        self.emit_on("org.a11y.atspi.Event.Object", id, member, kind, a, b, value)
    }
    #[allow(clippy::too_many_arguments)]
    fn emit_on(
        &self,
        interface: &str,
        id: NodeId,
        member: &str,
        kind: &str,
        a: i32,
        b: i32,
        value: Value<'_>,
    ) -> Result<()> {
        self.connection
            .emit_signal(
                None::<&str>,
                path(id),
                interface,
                member,
                &(kind, a, b, value, HashMap::<String, Value<'_>>::new()),
            )
            .map_err(error)
    }
}
pub(crate) enum UpdateError {
    InvalidTree(String),
    Backend(String),
}

impl From<String> for UpdateError {
    fn from(error: String) -> Self {
        Self::Backend(error)
    }
}

impl Backend {
    pub fn update_versioned(&mut self, revision: u64, tree: Tree) -> Result<()> {
        self.publish(revision, tree).map_err(|error| match error {
            UpdateError::InvalidTree(error) | UpdateError::Backend(error) => error,
        })
    }

    pub(crate) fn publish(
        &mut self,
        revision: u64,
        tree: Tree,
    ) -> std::result::Result<(), UpdateError> {
        let tree = self
            .snapshot
            .accept(tree)
            .map_err(UpdateError::InvalidTree)?;
        let events = diff(self.snapshot.tree.as_ref(), &tree).map_err(UpdateError::InvalidTree)?;
        {
            let mut shared = self.shared.lock().unwrap();
            *shared = tree.clone();
            self.revision.store(revision, Ordering::Relaxed);
        }
        for id in tree.nodes.keys() {
            self.register(*id)?;
        }
        for event in events {
            match event {
                Event::Focus(id, v) => {
                    self.emit(id, "StateChanged", "focused", i32::from(v), 0, 0i32.into())?
                }
                Event::State(id, s, v) => {
                    self.emit(id, "StateChanged", s, i32::from(v), 0, 0i32.into())?;
                    // window:activate / window:deactivate, as GTK sends with the state.
                    if s == "active" {
                        let member = if v { "Activate" } else { "Deactivate" };
                        let name = tree
                            .nodes
                            .get(&id)
                            .map(|n| n.name.clone())
                            .unwrap_or_default();
                        self.emit_on(
                            "org.a11y.atspi.Event.Window",
                            id,
                            member,
                            "",
                            0,
                            0,
                            name.as_str().into(),
                        )?;
                    }
                }
                Event::Announcement(id, s, critical) => self.emit(
                    id,
                    "Announcement",
                    "",
                    if critical { 2 } else { 1 },
                    0,
                    s.as_str().into(),
                )?,
                Event::Name(id, s) => self.emit(
                    id,
                    "PropertyChange",
                    "accessible-name",
                    0,
                    0,
                    s.as_str().into(),
                )?,
                Event::Description(id, s) => self.emit(
                    id,
                    "PropertyChange",
                    "accessible-description",
                    0,
                    0,
                    s.as_str().into(),
                )?,
                Event::Insert(id, start, s) => self.emit(
                    id,
                    "TextChanged",
                    "insert",
                    start as i32,
                    s.chars().count() as i32,
                    s.as_str().into(),
                )?,
                Event::Remove(id, start, s) => self.emit(
                    id,
                    "TextChanged",
                    "delete",
                    start as i32,
                    s.chars().count() as i32,
                    s.as_str().into(),
                )?,
                Event::Caret(id, c) => {
                    self.emit(id, "TextCaretMoved", "", c as i32, 0, 0i32.into())?
                }
                Event::Selection(id) => {
                    self.emit(id, "TextSelectionChanged", "", 0, 0, 0i32.into())?
                }
                Event::SelectionChanged(id) => {
                    self.emit(id, "SelectionChanged", "", 0, 0, 0i32.into())?
                }
                Event::Value(id) => {
                    let current = tree
                        .nodes
                        .get(&id)
                        .and_then(|n| n.value.as_ref())
                        .map_or(0., |v| v.current);
                    self.emit(
                        id,
                        "PropertyChange",
                        "accessible-value",
                        0,
                        0,
                        current.into(),
                    )?
                }
                Event::ActiveDescendant(id, child) => {
                    let address = child
                        .map(|child| self.object(child).address(child))
                        .unwrap_or_else(|| self.object(0).null());
                    self.emit(id, "ActiveDescendantChanged", "", 0, 0, Value::new(address))?;
                }
                Event::Children(id) => {
                    let before = self
                        .snapshot
                        .tree
                        .as_ref()
                        .and_then(|t| t.nodes.get(&id))
                        .map(|n| n.children.as_slice())
                        .unwrap_or(&[]);
                    let after = tree
                        .nodes
                        .get(&id)
                        .map(|n| n.children.as_slice())
                        .unwrap_or(&[]);
                    for (i, child) in before.iter().enumerate() {
                        if !after.contains(child) {
                            self.emit(
                                id,
                                "ChildrenChanged",
                                "remove",
                                i as i32,
                                0,
                                Value::new(self.object(*child).address(*child)),
                            )?;
                        }
                    }
                    for (i, child) in after.iter().enumerate() {
                        if !before.contains(child) {
                            self.emit(
                                id,
                                "ChildrenChanged",
                                "add",
                                i as i32,
                                0,
                                Value::new(self.object(*child).address(*child)),
                            )?;
                        }
                    }
                }
            }
        }
        // After the removals are said, so a reader is told before the object goes.
        let left: Vec<NodeId> = self
            .registered
            .iter()
            .copied()
            .filter(|id| !tree.nodes.contains_key(id))
            .collect();
        for id in left {
            self.unregister(id)?;
        }
        self.snapshot.tree = Some(tree);
        Ok(())
    }
}
impl A11yBackend for Backend {
    fn update(&mut self, tree: Tree) -> Result<()> {
        self.update_versioned(self.revision.load(Ordering::Relaxed), tree)
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    /// A private session bus (never the live one) with a registry that embeds anything.
    struct PrivateBus {
        child: std::process::Child,
        dir: std::path::PathBuf,
        address: String,
        _registry: Connection,
    }
    struct Registry;
    #[interface(name = "org.a11y.atspi.Socket")]
    impl Registry {
        fn embed(&self, _plug: Address) -> Address {
            (REGISTRY.into(), OwnedObjectPath::try_from(ROOT).unwrap())
        }
    }
    impl PrivateBus {
        fn new() -> Self {
            use std::io::BufRead;
            let dir = std::env::temp_dir().join(format!(
                "nk-a11y-bus-{}-{}",
                std::process::id(),
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap()
                    .as_nanos()
            ));
            std::fs::create_dir(&dir).unwrap();
            let mut child = std::process::Command::new("dbus-daemon")
                .args([
                    "--session",
                    "--nofork",
                    "--print-address=1",
                    &format!("--address=unix:path={}/bus", dir.display()),
                ])
                .stdout(std::process::Stdio::piped())
                .stderr(std::process::Stdio::null())
                .spawn()
                .unwrap();
            let mut address = String::new();
            std::io::BufReader::new(child.stdout.take().unwrap())
                .read_line(&mut address)
                .unwrap();
            let address = address.trim().to_owned();
            let registry = Builder::address(address.as_str())
                .unwrap()
                .name(REGISTRY)
                .unwrap()
                .serve_at(ROOT, Registry)
                .unwrap()
                .build()
                .unwrap();
            Self {
                child,
                dir,
                address,
                _registry: registry,
            }
        }
    }
    impl Drop for PrivateBus {
        fn drop(&mut self) {
            let _ = self.child.kill();
            let _ = self.child.wait();
            let _ = std::fs::remove_dir_all(&self.dir);
        }
    }

    /// A long list builds only the rows in view: rows `first..first + 30` of a list.
    fn window(first: u64) -> Tree {
        let rows: Vec<NodeId> = (first..first + 30).map(|i| 2 + i).collect();
        let mut list = Node::new(1, Role::List, "Files");
        list.children = rows.clone();
        let mut nodes: std::collections::BTreeMap<NodeId, Node> = rows
            .iter()
            .map(|id| (*id, Node::new(*id, Role::Label, format!("Row {}", id - 2))))
            .collect();
        nodes.insert(1, list);
        Tree { root: 1, nodes }
    }

    /// Scrolling a long list through its rows and back keeps only the built rows' objects
    /// on the bus; a row that scrolled out is gone for a reader, and comes back as itself
    /// (E3: before, every row ever built kept its objects for the window's life).
    #[test]
    fn a_row_that_scrolls_out_is_withdrawn_and_comes_back_as_itself() {
        let bus = PrivateBus::new();
        let mut backend = Backend::on_bus(&bus.address, window(0), 0, Arc::new(|_, _| {})).unwrap();
        let reader = Builder::address(bus.address.as_str())
            .unwrap()
            .build()
            .unwrap();
        let owner = backend.connection.unique_name().unwrap().to_string();
        let name = |id: NodeId| -> Option<String> {
            Proxy::new(
                &reader,
                owner.as_str(),
                path(id),
                "org.a11y.atspi.Accessible",
            )
            .unwrap()
            .get_property::<String>("Name")
            .ok()
        };
        assert_eq!(name(2).as_deref(), Some("Row 0"));
        let rows = 3_000;
        for first in (0..rows).step_by(7).chain((0..rows).rev().step_by(11)) {
            backend.update(window(first)).unwrap();
            assert!(
                backend.registered.len() <= 1 + 1 + 30,
                "only the built rows"
            );
        }
        backend.update(window(rows)).unwrap();
        assert_eq!(name(2), None, "a row out of view is not an object any more");
        assert_eq!(
            name(2 + rows).as_deref(),
            Some(format!("Row {rows}").as_str())
        );
        backend.update(window(0)).unwrap();
        assert_eq!(
            name(2).as_deref(),
            Some("Row 0"),
            "and comes back as itself"
        );
        assert_eq!(name(2 + rows), None);
    }
    #[test]
    fn named_actions_keep_declared_order_and_reject_disabled_or_retired_nodes() {
        let mut node = Node::new(1, Role::Button, "Tile");
        node.actions = vec![
            Action::Focus,
            Action::Named("Move up"),
            Action::Activate,
            Action::Named("Remove"),
        ];
        node.action_labels
            .insert("Move up".into(), "Mover arriba".into());
        node.action_labels
            .insert("Remove".into(), "Eliminar".into());
        let tree = Arc::new(Mutex::new(Tree {
            root: 1,
            nodes: [(1, node)].into(),
        }));
        let seen = Arc::new(Mutex::new(Vec::new()));
        let received = seen.clone();
        let actions = Actions(Object {
            id: 1,
            tree: tree.clone(),
            bus: String::new(),
            revision: Arc::new(AtomicU64::new(42)),
            callback: Arc::new(move |version, request| {
                received.lock().unwrap().push((version, request))
            }),
        });
        assert_eq!(actions.n_actions(), 3);
        assert_eq!(actions.get_name(0), "Move up");
        assert_eq!(actions.get_name(1), "click");
        assert_eq!(actions.get_name(2), "Remove");
        assert_eq!(actions.get_localized_name(0), "Mover arriba");
        assert_eq!(actions.get_description(2), "Eliminar");
        assert_eq!(actions.get_actions()[2].1, "Eliminar");
        assert!(actions.get_localized_name(-1).is_empty());
        tree.lock()
            .unwrap()
            .nodes
            .get_mut(&1)
            .unwrap()
            .action_labels
            .insert("Remove".into(), "Quitar".into());
        assert_eq!(actions.get_description(2), "Quitar");
        assert!(!actions.do_action(-1));
        assert!(!actions.do_action(3));
        assert!(actions.do_action(2));
        assert_eq!(
            *seen.lock().unwrap(),
            vec![(42, Request::Named(1, "Remove".into()))]
        );
        tree.lock()
            .unwrap()
            .nodes
            .get_mut(&1)
            .unwrap()
            .states
            .disabled = true;
        assert!(actions.get_actions().is_empty());
        assert!(!actions.do_action(2));
        tree.lock().unwrap().nodes.remove(&1);
        assert!(!actions.do_action(0));
        assert_eq!(seen.lock().unwrap().len(), 1);
    }

    #[test]
    fn selecting_a_modal_option_checks_its_action_and_both_nodes_under_one_snapshot() {
        let mut combo = Node::new(1, Role::ComboBox, "Language");
        combo.children = vec![2]; // Opening is suspended while modal: no combo action.
        let mut option = Node::new(2, Role::Option, "Español");
        option.actions = vec![Action::Activate];
        let tree = Arc::new(Mutex::new(Tree {
            root: 1,
            nodes: [(1, combo), (2, option)].into(),
        }));
        let seen = Arc::new(Mutex::new(Vec::new()));
        let received = seen.clone();
        let selection = Selection(Object {
            id: 1,
            tree: tree.clone(),
            bus: String::new(),
            revision: Arc::new(AtomicU64::new(31)),
            callback: Arc::new(move |revision, request| {
                received.lock().unwrap().push((revision, request))
            }),
        });
        assert!(selection.select_child(0));
        assert_eq!(*seen.lock().unwrap(), vec![(31, Request::Activate(2))]);
        tree.lock()
            .unwrap()
            .nodes
            .get_mut(&2)
            .unwrap()
            .states
            .disabled = true;
        assert!(!selection.select_child(0));
        tree.lock()
            .unwrap()
            .nodes
            .get_mut(&2)
            .unwrap()
            .states
            .disabled = false;
        tree.lock()
            .unwrap()
            .nodes
            .get_mut(&1)
            .unwrap()
            .states
            .hidden = true;
        assert!(!selection.select_child(0));
        tree.lock()
            .unwrap()
            .nodes
            .get_mut(&1)
            .unwrap()
            .states
            .hidden = false;
        tree.lock()
            .unwrap()
            .nodes
            .get_mut(&2)
            .unwrap()
            .actions
            .clear();
        assert!(!selection.select_child(0));
        assert!(!selection.select_child(-1));
        assert!(!selection.select_child(1));
        assert_eq!(seen.lock().unwrap().len(), 1);
    }
    #[test]
    fn a_table_finds_its_cells_and_a_cell_its_column_header_from_the_tree() {
        let mut table = Node::new(1, Role::Table, "Documentos");
        table.attributes.insert("rowcount".into(), "5000".into());
        table.attributes.insert("colcount".into(), "2".into());
        table.children = vec![2, 3, 4];
        let mut title = Node::new(2, Role::ColumnHeader, "Título");
        title.attributes.insert("colindex".into(), "1".into());
        let mut size = Node::new(3, Role::ColumnHeader, "Tamaño");
        size.attributes.insert("colindex".into(), "2".into());
        let mut row = Node::new(4, Role::TableRow, "Documento 7, 7 KB");
        row.attributes.insert("rowindex".into(), "8".into());
        row.actions = vec![Action::Activate];
        row.children = vec![5, 6];
        let mut name = Node::new(5, Role::TableCell, "Documento 7");
        name.attributes.insert("colindex".into(), "1".into());
        let mut kb = Node::new(6, Role::TableCell, "7 KB");
        kb.attributes.insert("colindex".into(), "2".into());
        let tree = Arc::new(Mutex::new(Tree {
            root: 1,
            nodes: [
                (1, table),
                (2, title),
                (3, size),
                (4, row),
                (5, name),
                (6, kb),
            ]
            .into(),
        }));
        let seen = Arc::new(Mutex::new(Vec::new()));
        let received = seen.clone();
        let object = |id| Object {
            id,
            tree: tree.clone(),
            bus: ":1.7".into(),
            revision: Arc::new(AtomicU64::new(3)),
            callback: Arc::new({
                let received = received.clone();
                move |revision, request| received.lock().unwrap().push((revision, request))
            }),
        };
        let path = |a: Address| a.1.to_string();
        let t = TableIface(object(1));
        assert_eq!((t.n_rows(), t.n_columns()), (5000, 2));
        assert_eq!(
            path(t.get_accessible_at(7, 1).0),
            path(object(1).address(6))
        );
        assert_eq!(path(t.get_accessible_at(0, 1).0), NULL, "a row out of view");
        assert_eq!(path(t.get_column_header(1).0), path(object(1).address(3)));
        assert_eq!(t.get_column_description(0), "Título");
        assert!(!t.is_row_selected(7));
        assert!(t.add_row_selection(7));
        assert_eq!(*seen.lock().unwrap(), vec![(3, Request::Activate(4))]);
        assert!(!t.add_row_selection(0));
        let cell = TableCellIface(object(6));
        assert_eq!(cell.place(), (7, 1));
        assert_eq!(path(cell.table()), path(object(1).address(1)));
        assert_eq!(
            cell.get_column_header_cells()
                .into_iter()
                .map(path)
                .collect::<Vec<_>>(),
            [path(object(1).address(3))]
        );
        assert_eq!(role(&Node::new(1, Role::TreeTable, "")), AtRole::TreeTable);
        assert_eq!(
            role(&Node::new(1, Role::ColumnHeader, "")),
            AtRole::ColumnHeader
        );
        assert!(states(&Node::new(4, Role::TableRow, "")).contains(State::Selectable));
    }
    #[test]
    fn a_tab_list_is_a_page_tab_list_whose_tabs_are_chosen_among() {
        assert_eq!(role(&Node::new(1, Role::TabList, "")), AtRole::PageTabList);
        assert!(
            Role::TabList.is_selection_container(),
            "a reader asks it which tab shows"
        );
        let mut tab = Node::new(2, Role::Tab, "Documents");
        assert_eq!(role(&tab), AtRole::PageTab);
        tab.states.selected = true;
        let s = states(&tab);
        assert!(s.contains(State::Selectable) && s.contains(State::Selected));
    }
    #[test]
    fn request_keeps_authorizing_snapshot_revision_when_callback_is_delayed() {
        use std::sync::{Barrier, mpsc};
        let mut node = Node::new(1, Role::Button, "Before");
        node.actions = vec![Action::Activate];
        let shared = Arc::new(Mutex::new(Tree {
            root: 1,
            nodes: [(1, node)].into(),
        }));
        let revision = Arc::new(AtomicU64::new(7));
        let entered = Arc::new(Barrier::new(2));
        let release = Arc::new(Barrier::new(2));
        let (send, receive) = mpsc::channel();
        let (at_callback, resume) = (entered.clone(), release.clone());
        let object = Object {
            id: 1,
            tree: shared.clone(),
            revision: revision.clone(),
            bus: String::new(),
            callback: Arc::new(move |token, request| {
                at_callback.wait();
                resume.wait();
                send.send((token, request)).unwrap();
            }),
        };
        let worker_object = object.clone();
        let worker = std::thread::spawn(move || {
            worker_object.request(Action::Activate, Request::Activate(1))
        });
        // Deterministic interleaving, no sleep: validation already authorized revision 7.
        entered.wait();
        {
            let mut tree = shared.lock().unwrap();
            tree.nodes.get_mut(&1).unwrap().states.disabled = true;
            revision.store(8, Ordering::Relaxed);
        }
        release.wait();
        assert!(worker.join().unwrap());
        assert_eq!(receive.recv().unwrap(), (7, Request::Activate(1)));
        assert!(!object.request(Action::Activate, Request::Activate(1)));
    }
    #[test]
    fn structural_roles_relations_and_offscreen_states_project_without_a_bus() {
        for (input, expected) in [
            (Role::ToggleButton, AtRole::ToggleButton),
            (Role::Panel, AtRole::Panel),
            (Role::List, AtRole::List),
            (Role::ScrollPane, AtRole::ScrollPane),
        ] {
            assert_eq!(role(&Node::new(1, input, "node")), expected);
        }
        let mut label = Node::new(2, Role::Label, "Label");
        let mut node = Node::new(1, Role::ToggleButton, "Control");
        node.children = vec![2];
        node.relations = vec![Relation::LabelledBy(2)];
        label.relations = vec![Relation::LabelFor(1)];
        node.states.offscreen = true;
        node.attributes
            .insert("application-name".into(), "Widgets demo".into());
        let state = states(&node);
        assert!(state.contains(State::Visible) && state.contains(State::Checkable));
        assert!(!state.contains(State::Showing));
        let object = Object {
            id: 1,
            tree: Arc::new(Mutex::new(Tree {
                root: 1,
                nodes: BTreeMap::from([(1, node.clone()), (2, label)]),
            })),
            bus: ":1.1".into(),
            revision: Arc::new(AtomicU64::new(0)),
            callback: Arc::new(|_, _| {}),
        };
        let mut app = object.clone();
        app.id = 0;
        assert_eq!(app.name(), "Widgets demo");
        app.tree
            .lock()
            .unwrap()
            .nodes
            .get_mut(&1)
            .unwrap()
            .attributes
            .remove("application-name");
        assert_eq!(app.name(), "Control");
        let relations = object.get_relation_set();
        assert_eq!(
            relations[0].0,
            atspi_common::RelationType::LabelledBy as u32
        );
        assert_eq!(
            relations[0].1[0].1.as_str(),
            "/org/a11y/atspi/accessible/n2"
        );
        node.states.hidden = true;
        assert!(!states(&node).contains(State::Visible));
    }
    #[test]
    fn extents_convert_scalar_offsets_union_clusters_and_round_outward() {
        let spans = [(0..3, 10.25, 20.5), (3..7, 30.75, 29.25), (7..10, 60., 12.)]
            .into_iter()
            .map(|(range, x, width)| TextSpan {
                range,
                bounds: Bounds {
                    x,
                    y: 4.5,
                    width,
                    height: 12.25,
                },
                caret: Bounds {
                    x,
                    y: 4.5,
                    width: 1.,
                    height: 12.25,
                },
            })
            .collect();
        let mut n = Node::new(1, Role::TextInput, "Name");
        n.text = Some(TextInfo {
            text: "日🙂e\u{301}".into(),
            geometry: Some(TextGeometry {
                spans,
                end_caret: Bounds {
                    x: 72.,
                    y: 4.5,
                    width: 1.,
                    height: 12.25,
                },
            }),
            ..Default::default()
        });
        let tree = Tree {
            root: 1,
            nodes: BTreeMap::from([(1, n)]),
        };
        tree.validate().unwrap();
        let object = Object {
            id: 1,
            tree: Arc::new(Mutex::new(tree)),
            bus: ":1.1".into(),
            revision: Arc::new(AtomicU64::new(0)),
            callback: Arc::new(|_, _| {}),
        };
        let text = Text(object.clone());
        assert_eq!(text.get_range_extents(0, 2, 1).unwrap(), (10, 4, 50, 13));
        assert_eq!(text.get_character_extents(1, 1).unwrap(), (30, 4, 30, 13));
        // Two scalars share a shaped combining cluster; no guessed half widths.
        assert_eq!(
            text.get_character_extents(2, 1).unwrap(),
            text.get_character_extents(3, 1).unwrap()
        );
        assert_eq!(text.get_range_extents(4, 4, 1).unwrap(), (72, 4, 1, 13));
        assert!(matches!(
            text.get_range_extents(0, 2, 0),
            Err(fdo::Error::NotSupported(_))
        ));
        assert!(matches!(
            text.get_range_extents(-1, 2, 1),
            Err(fdo::Error::InvalidArgs(_))
        ));
        assert!(text.get_range_extents(2, 1, 1).is_err());
        assert!(text.get_character_extents(4, 1).is_err());
        object
            .tree
            .lock()
            .unwrap()
            .nodes
            .get_mut(&1)
            .unwrap()
            .text
            .as_mut()
            .unwrap()
            .geometry = None;
        assert!(matches!(
            text.get_range_extents(0, 1, 1),
            Err(fdo::Error::NotSupported(_))
        ));
    }
    #[test]
    fn a_value_is_read_from_the_tree_and_set_only_through_the_app() {
        let mut n = Node::new(1, Role::Slider, "Temperature");
        n.value = Some(ValueInfo {
            min: 1000.,
            max: 6500.,
            current: 4500.,
            step: 100.,
            text: "4500 K".into(),
        });
        let asked = Arc::new(Mutex::new(vec![]));
        let seen = asked.clone();
        let object = Object {
            id: 1,
            tree: Arc::new(Mutex::new(Tree {
                root: 1,
                nodes: BTreeMap::from([(1, n)]),
            })),
            bus: ":1.1".into(),
            revision: Arc::new(AtomicU64::new(0)),
            callback: Arc::new(move |_, r| seen.lock().unwrap().push(r)),
        };
        assert!(
            object
                .get_interfaces()
                .iter()
                .any(|s| s == "org.a11y.atspi.Value")
        );
        assert_eq!(role(&object.node().unwrap()), AtRole::Slider);
        assert!(states(&object.node().unwrap()).contains(State::Horizontal));
        let v = ValueIface(object.clone());
        assert_eq!(
            (
                v.minimum_value().unwrap(),
                v.maximum_value().unwrap(),
                v.current_value().unwrap()
            ),
            (1000., 6500., 4500.)
        );
        assert_eq!(
            (v.minimum_increment().unwrap(), v.text().unwrap()),
            (100., "4500 K".into())
        );
        // Without the action the app did not offer, nothing is asked.
        assert!(v.set_current_value(5000.).is_err());
        assert!(asked.lock().unwrap().is_empty());
        object
            .tree
            .lock()
            .unwrap()
            .nodes
            .get_mut(&1)
            .unwrap()
            .actions = vec![Action::SetValue];
        assert!(v.set_current_value(9000.).is_ok());
        assert!(v.set_current_value(f64::NAN).is_err());
        assert_eq!(*asked.lock().unwrap(), vec![Request::SetValue(1, 9000.)]);
        // The tree is not written here: the app clamps and publishes.
        assert_eq!(v.current_value().unwrap(), 4500.);
        let radio = Node::new(2, Role::RadioButton, "Blue");
        assert!(states(&radio).contains(State::Checkable));
        assert_eq!(role(&radio), AtRole::RadioButton);
        assert_eq!(role(&Node::new(4, Role::Image, "Wallpaper")), AtRole::Image);
        assert_eq!(
            role(&Node::new(3, Role::SpinButton, "From hour")),
            AtRole::SpinButton
        );
    }
    #[test]
    fn password_queries_have_no_content_or_length() {
        let mut n = Node::new(1, Role::Password, "Password");
        n.text = Some(TextInfo {
            text: "secret日本🙂".into(),
            geometry: Some(TextGeometry {
                spans: vec![],
                end_caret: Bounds {
                    x: 42.,
                    y: 42.,
                    width: 1.,
                    height: 22.,
                },
            }),
            ..Default::default()
        });
        let tree = Tree {
            root: 1,
            nodes: BTreeMap::from([(1, n)]),
        }
        .filtered(|_| true);
        let o = Object {
            id: 1,
            tree: Arc::new(Mutex::new(tree)),
            bus: ":1.1".into(),
            revision: Arc::new(AtomicU64::new(0)),
            callback: Arc::new(|_, _| {}),
        };
        assert!(
            !o.get_interfaces()
                .iter()
                .any(|s| s == "org.a11y.atspi.Text")
        );
        assert_eq!(Text(o.clone()).character_count().unwrap(), 0);
        assert!(matches!(
            Text(o.clone()).get_range_extents(0, 0, 1),
            Err(fdo::Error::NotSupported(_))
        ));
        assert_eq!(Text(o).get_text(0, -1).unwrap(), "");
    }
}
