// SPDX-License-Identifier: LGPL-3.0-or-later
//! The shortcuts dialog (`nk::ShortcutsDialog`, `Adw.ShortcutsDialog`): an app's keyboard
//! shortcuts in its sections, each a row with what it does and its keys, and a search over
//! them. A window of its own (the kit's dialog), with nothing to answer: Close, Escape or the
//! window's close button end it (VIEW.md §29).
use crate::system_words;
use nk_view::dialogs::{Dialog, DialogAnswer, DialogButton, DialogContent, DialogUpdate};
use nk_view::{
    Activated, Column, Group, Ink, Key, Label, ListRow, Node, Scroll, SearchEntry, ShortcutHint,
    Space, Type, Value, Weight, Window, WindowContent,
};
use nk_view::{DialogHost, WindowDialog, WindowModel, window_dialog};

use nk_wayland::Surface;

/// One shortcut: what it does, an optional word more, and its keys in GTK's accelerator
/// syntax (`<Control>n`; shortcuts that do the same separated by spaces).
#[derive(Clone, Debug, PartialEq)]
pub struct Shortcut {
    pub title: String,
    pub subtitle: Option<String>,
    pub accelerator: String,
}
impl Shortcut {
    pub fn new(title: impl Into<String>, accelerator: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            subtitle: None,
            accelerator: accelerator.into(),
        }
    }
    pub fn subtitle(mut self, text: impl Into<String>) -> Self {
        self.subtitle = Some(text.into());
        self
    }
}

/// A titled group of shortcuts ("General", "Editing"). A section with no title lists its
/// shortcuts with none above them.
#[derive(Clone, Debug, PartialEq)]
pub struct ShortcutsSection {
    pub title: String,
    pub shortcuts: Vec<Shortcut>,
}
impl ShortcutsSection {
    pub fn new(title: impl Into<String>, shortcuts: Vec<Shortcut>) -> Self {
        Self {
            title: title.into(),
            shortcuts,
        }
    }
}

/// Localizable strings for a shortcuts dialog.
pub struct ShortcutsDialogLabels {
    pub title: String,
    pub close: String,
    pub search: String,
    pub clear_search: String,
    pub no_matches: String,
}
impl ShortcutsDialogLabels {
    /// The desktop's own words, in the session's language.
    pub fn system() -> Self {
        let text = system_words();
        Self {
            title: text("dialogs.shortcuts", "Keyboard Shortcuts"),
            close: text("settings.window.close", "Close"),
            search: text("dialogs.shortcuts.search", "Search shortcuts"),
            clear_search: text("shell.search.clear", "Clear search"),
            no_matches: text("dialogs.shortcuts.none", "No shortcuts found"),
        }
    }
}
impl Default for ShortcutsDialogLabels {
    fn default() -> Self {
        Self {
            title: "Keyboard Shortcuts".into(),
            close: "Close".into(),
            search: "Search shortcuts".into(),
            clear_search: "Clear search".into(),
            no_matches: "No shortcuts found".into(),
        }
    }
}

/// An app's keyboard shortcuts, shown in a dialog over its window.
#[must_use]
pub struct ShortcutsDialog {
    sections: Vec<ShortcutsSection>,
    labels: ShortcutsDialogLabels,
}
impl ShortcutsDialog {
    pub fn new(sections: Vec<ShortcutsSection>) -> Self {
        Self {
            sections,
            labels: ShortcutsDialogLabels::system(),
        }
    }
    pub fn labels(mut self, labels: ShortcutsDialogLabels) -> Self {
        self.labels = labels;
        self
    }
    /// Shows it over `host`'s window, opened from `launcher`, until it is closed.
    pub fn show(
        self,
        host: &mut Window,
        window: &mut Surface,
        launcher: &Key,
        updates: impl FnMut() -> Result<DialogUpdate, String>,
        parent_page: impl FnMut(&Window) -> WindowContent,
    ) -> Result<(), String> {
        let mut draft = Draft {
            sections: self.sections,
            labels: self.labels,
            query: String::new(),
            updates,
        };
        let spec = Dialog {
            title: draft.labels.title.clone(),
            close_label: draft.labels.close.clone(),
            buttons: vec![],
        };
        host.run_dialog(window, launcher, spec, &mut draft, parent_page)?;
        Ok(())
    }
    /// It, over a window of `nk::run_window`: return it from `WindowModel::dialog`. `launcher`
    /// is the control that asked, or empty for a key. `closed` ends it.
    pub fn over<M: WindowModel>(
        self,
        launcher: impl Into<Key>,
        closed: impl FnOnce(&mut M) + 'static,
    ) -> WindowDialog<M> {
        window_dialog(launcher, move |at: DialogHost<'_, M>| {
            self.show(at.host, at.window, at.launcher, at.updates, at.page)?;
            at.model.change(closed);
            Ok(())
        })
    }
}

/// A section shown, by its index, with the shortcuts in it that match, each by its index.
type Shown<'a> = (usize, &'a ShortcutsSection, Vec<(usize, &'a Shortcut)>);

struct Draft<U> {
    sections: Vec<ShortcutsSection>,
    labels: ShortcutsDialogLabels,
    query: String,
    updates: U,
}

impl<U> Draft<U> {
    /// The sections with what matches the search, each keeping its index; the empty ones
    /// left out.
    fn matching(&self) -> Vec<Shown<'_>> {
        let words: Vec<String> = self
            .query
            .split_whitespace()
            .map(str::to_lowercase)
            .collect();
        self.sections
            .iter()
            .enumerate()
            .filter_map(|(s, section)| {
                let shown: Vec<_> = section
                    .shortcuts
                    .iter()
                    .enumerate()
                    .filter(|(_, sc)| {
                        let text = format!(
                            "{} {}",
                            sc.title.to_lowercase(),
                            sc.subtitle.as_deref().unwrap_or_default().to_lowercase()
                        );
                        words.iter().all(|w| text.contains(w.as_str()))
                    })
                    .collect();
                (!shown.is_empty()).then_some((s, section, shown))
            })
            .collect()
    }
}

impl<U: FnMut() -> Result<DialogUpdate, String>> DialogContent for Draft<U> {
    fn body_has_scroll(&self) -> bool {
        true
    }

    fn content(&mut self, host: &Window) -> Node {
        let look = host.look();
        let search = SearchEntry::new(
            "shortcuts/search",
            &self.labels.search,
            "shortcuts-search",
            &self.query,
            &self.labels.clear_search,
        )
        .placeholder(&self.labels.search);
        let matching = self.matching();
        let list: Node = if matching.is_empty() {
            Label::new("shortcuts/no-matches", &self.labels.no_matches)
                .ink(Ink::Secondary)
                .into()
        } else {
            let sections = matching
                .into_iter()
                .map(|(s, section, shown)| {
                    let rows = shown
                        .into_iter()
                        .map(|(i, sc)| {
                            let key = format!("shortcuts/{s}/{i}");
                            let mut row = ListRow::new(&key, &sc.title).trailing(
                                ShortcutHint::new(format!("{key}/keys"), &sc.accelerator),
                            );
                            if let Some(sub) = &sc.subtitle {
                                row = row.subtitle(sub);
                            }
                            row.into()
                        })
                        .collect();
                    let group: Node = Group::new(
                        format!("shortcuts/{s}/group"),
                        Column::new(format!("shortcuts/{s}/rows"), rows),
                    )
                    .into();
                    let mut parts = vec![];
                    if !section.title.is_empty() {
                        parts.push(
                            Label::new(format!("shortcuts/{s}/title"), &section.title)
                                .style((Type::Caption, Weight::Semibold))
                                .ink(Ink::Secondary)
                                .into(),
                        );
                    }
                    parts.push(group);
                    Column::new(format!("shortcuts/{s}"), parts)
                        .gap(Space::S2)
                        .into()
                })
                .collect();
            let height = 8. * look.tokens.row_height;
            Node::from(Scroll::new(
                "shortcuts/scroll",
                Column::new("shortcuts/sections", sections).gap(Space::S4),
            ))
            .shrinkable_height(height, 3. * look.tokens.row_height)
        };
        Column::new("shortcuts", vec![search.into(), list])
            .gap(Space::S3)
            .into()
    }

    fn activated(&mut self, action: Activated) -> Result<(), String> {
        if let ("shortcuts-search", Some(Value::Text(query))) =
            (action.action.as_str(), action.value)
        {
            self.query = query;
        }
        Ok(())
    }
    fn buttons(&self) -> Option<Vec<DialogButton>> {
        Some(vec![])
    }
    fn respond(&mut self, _answer: &DialogAnswer, _button: Option<&str>) -> Result<bool, String> {
        Ok(true)
    }
    fn poll(&mut self) -> Result<DialogUpdate, String> {
        (self.updates)()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn draft(query: &str) -> Draft<fn() -> Result<DialogUpdate, String>> {
        Draft {
            sections: vec![
                ShortcutsSection::new(
                    "General",
                    vec![
                        Shortcut::new("New window", "<Control>n"),
                        Shortcut::new("Quit", "<Control>q"),
                    ],
                ),
                ShortcutsSection::new(
                    "Editing",
                    vec![
                        Shortcut::new("Undo", "<Control>z"),
                        Shortcut::new("Redo", "<Control><Shift>z").subtitle("Undo the undo"),
                    ],
                ),
            ],
            labels: ShortcutsDialogLabels::default(),
            query: query.into(),
            updates: || Ok(DialogUpdate::default()),
        }
    }

    fn shown(query: &str) -> Vec<(usize, Vec<usize>)> {
        draft(query)
            .matching()
            .into_iter()
            .map(|(s, _, rows)| (s, rows.into_iter().map(|(i, _)| i).collect()))
            .collect()
    }

    #[test]
    fn the_search_keeps_the_sections_with_a_match_and_reads_subtitles_too() {
        assert_eq!(shown(""), vec![(0, vec![0, 1]), (1, vec![0, 1])]);
        assert_eq!(shown("NEW"), vec![(0, vec![0])]);
        // Both words, in any order, in the title or the subtitle.
        assert_eq!(shown("the redo"), vec![(1, vec![1])]);
        assert_eq!(shown("undo"), vec![(1, vec![0, 1])]);
        assert!(shown("print").is_empty());
    }
}
