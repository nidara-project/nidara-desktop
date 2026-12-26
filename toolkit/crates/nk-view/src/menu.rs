// SPDX-License-Identifier: LGPL-3.0-or-later
//! Window commands independent of their presentation. Only the owner resolves
//! a selection to an application action. No widget tree crosses this boundary.
use crate::{Activated, Key};
use serde::Serialize;
use std::{collections::HashSet, sync::Arc};

/// The state displayed next to a command, or a divider between groups.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub enum Kind {
    Action,
    Check { checked: bool },
    Radio { selected: bool },
    Separator,
}

/// One entry in a heading. The application supplies the next state on rebuild.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Item {
    pub key: Key,
    pub label: String,
    pub kind: Kind,
    pub enabled: bool,
    #[serde(skip)]
    action: String,
}

impl Item {
    pub fn action(
        key: impl Into<Key>,
        label: impl Into<String>,
        action: impl Into<String>,
    ) -> Self {
        Self {
            key: key.into(),
            label: label.into(),
            kind: Kind::Action,
            enabled: true,
            action: action.into(),
        }
    }

    pub fn check(
        key: impl Into<Key>,
        label: impl Into<String>,
        action: impl Into<String>,
        checked: bool,
    ) -> Self {
        Self {
            kind: Kind::Check { checked },
            ..Self::action(key, label, action)
        }
    }

    pub fn radio(
        key: impl Into<Key>,
        label: impl Into<String>,
        action: impl Into<String>,
        selected: bool,
    ) -> Self {
        Self {
            kind: Kind::Radio { selected },
            ..Self::action(key, label, action)
        }
    }

    pub fn separator(key: impl Into<Key>) -> Self {
        Self {
            kind: Kind::Separator,
            enabled: false,
            ..Self::action(key, "", "")
        }
    }

    #[must_use]
    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled && self.kind != Kind::Separator;
        self
    }

    /// What choosing it tells the app, if it can be chosen.
    pub(crate) fn activated(&self) -> Option<Activated> {
        (self.enabled && self.kind != Kind::Separator).then(|| Activated {
            key: self.key.clone(),
            action: self.action.clone(),
            value: None,
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Heading {
    pub key: Key,
    pub label: String,
    pub mnemonic: Option<char>,
    pub rows: Vec<Item>,
}

/// One window's application menu. Its name is announced by screen readers.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Model {
    pub name: String,
    pub menus: Vec<Heading>,
}

impl Model {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            menus: Vec::new(),
        }
    }

    /// Add a heading with commands and separators. Mark an
    /// Alt mnemonic with an underscore, or double it for a literal underscore.
    #[must_use]
    pub fn menu(mut self, key: impl Into<Key>, title: &str, rows: Vec<Item>) -> Self {
        let mut label = String::new();
        let mut mnemonic = None;
        let mut chars = title.chars().peekable();
        while let Some(c) = chars.next() {
            if c == '_'
                && let Some(&next) = chars.peek()
            {
                if next == '_' {
                    chars.next();
                } else if mnemonic.is_none() {
                    mnemonic = Some(next.to_ascii_lowercase());
                    continue;
                }
            }
            label.push(c);
        }
        if !rows.is_empty() {
            self.menus.push(Heading {
                key: key.into(),
                label,
                mnemonic,
                rows,
            });
        }
        self
    }

    /// Each heading and each command within a heading must have an unambiguous key.
    pub fn valid(&self) -> bool {
        let mut headings = HashSet::new();
        self.menus.iter().all(|heading| {
            let mut rows = HashSet::new();
            !heading.key.0.is_empty()
                && headings.insert(&heading.key)
                && !heading.rows.is_empty()
                && heading
                    .rows
                    .iter()
                    .all(|row| !row.key.0.is_empty() && rows.insert(&row.key))
        })
    }
}

/// A cheap, immutable handle to one installation of a model in one window.
/// A presenter retains this locally and sends only the model data to its peer.
#[derive(Clone, Debug)]
pub struct Snapshot(Arc<Model>);

impl Snapshot {
    pub(crate) fn new(model: Model) -> Self {
        Self(Arc::new(model))
    }

    pub fn model(&self) -> &Model {
        &self.0
    }

    /// Equal content installed again after removal is a different revision.
    pub fn same_revision(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }

    pub(crate) fn resolve(&self, source: &Self, heading: &Key, key: &Key) -> Option<Activated> {
        if !self.same_revision(source) {
            return None;
        }
        let menu = self.0.menus.iter().find(|m| &m.key == heading)?;
        menu.rows.iter().find(|r| &r.key == key)?.activated()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn presentation_data_excludes_action_names() {
        let model = Model::new("Commands").menu(
            "view",
            "_View",
            vec![
                Item::check("grid", "Grid", "toggle-grid", true),
                Item::radio("small", "Small", "resize-small", false).enabled(false),
                Item::separator("gap"),
            ],
        );
        assert_eq!(
            serde_json::to_value(model).unwrap(),
            serde_json::json!({
                "name":"Commands","menus":[{"key":"view","label":"View","mnemonic":"v","rows":[
                    {"key":"grid","label":"Grid","kind":{"Check":{"checked":true}},"enabled":true},
                    {"key":"small","label":"Small","kind":{"Radio":{"selected":false}},"enabled":false},
                    {"key":"gap","label":"","kind":"Separator","enabled":false}
                ]}]
            })
        );
    }

    #[test]
    fn keys_are_nonempty_and_scoped_to_their_parent() {
        let row = Item::action("run", "Run", "execute");
        let model = Model::new("Commands").menu("file", "File", vec![row.clone()]);
        assert!(
            model
                .clone()
                .menu("edit", "Edit", vec![row.clone()])
                .valid()
        );
        assert!(
            !model
                .clone()
                .menu("file", "File", vec![row.clone()])
                .valid()
        );
        assert!(!model.clone().menu("", "Edit", vec![row.clone()]).valid());
        assert!(
            !model
                .clone()
                .menu("edit", "Edit", vec![Item::separator("")])
                .valid()
        );
        assert!(!model.menu("edit", "Edit", vec![row.clone(), row]).valid());
    }
}
