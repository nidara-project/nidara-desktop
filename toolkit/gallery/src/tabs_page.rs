// SPDX-License-Identifier: LGPL-3.0-or-later
//! The tabs page (#1275): folders open in tabs as in a file manager, each page with a field
//! that keeps its text while another tab shows. Home is fixed; the others close; New tab opens
//! the next folder. The tab button opens the overview of every tab, each card with its page as
//! last seen, with a search over the titles. Fictional folders.
use nk::{Ink, Node, Space, Type, TypeScale, Value, Weight, Widget};

/// Every folder the page can open: its key, its title, its glyph and what it holds.
const FOLDERS: [(&str, &str, &str, &str); 5] = [
    ("home", "Home", "nd-home", "12 folders, 3 files"),
    ("documents", "Documents", "nd-folder", "48 files, 210 MB"),
    (
        "pictures",
        "Pictures",
        "nd-folder",
        "1,204 pictures, 6.1 GB",
    ),
    ("music", "Music", "nd-folder", "316 songs, 1.9 GB"),
    ("projects", "Projects", "nd-folder", "9 folders"),
];

pub const VIEW_KEY: &str = "tb2/view";

/// The app's side: which folders are open, in order, which shows, and the note on each.
pub struct Tabs {
    open: Vec<&'static str>,
    shown: &'static str,
    notes: std::collections::HashMap<&'static str, String>,
    /// Whether the overview of every tab is open, and its search.
    overview: bool,
    query: String,
}
impl Default for Tabs {
    fn default() -> Self {
        Self {
            open: vec!["home", "documents", "pictures"],
            shown: "documents",
            notes: Default::default(),
            overview: false,
            query: String::new(),
        }
    }
}
impl Tabs {
    fn folder(
        key: &str,
    ) -> Option<&'static (&'static str, &'static str, &'static str, &'static str)> {
        FOLDERS.iter().find(|f| f.0 == key)
    }
    /// What an action of the page does; false when it is not the page's.
    pub fn act(&mut self, action: &str, value: Option<Value>) -> bool {
        let key = match &value {
            Some(Value::Text(k)) => Self::folder(k).map(|f| f.0),
            _ => None,
        };
        if let Some(folder) = action.strip_prefix("tabs-note:").and_then(Self::folder) {
            if let Some(Value::Text(text)) = value {
                self.notes.insert(folder.0, text);
            }
            return true;
        }
        match action {
            "tabs-choose" => {
                if let Some(k) = key.filter(|k| self.open.contains(k)) {
                    self.shown = k;
                    // A tab chosen in the overview is the one to work on: the overview closes.
                    self.close_overview();
                }
            }
            "tabs-overview" => match value {
                Some(Value::Bool(false)) => self.close_overview(),
                _ if self.overview => self.close_overview(),
                _ => self.overview = true,
            },
            "tabs-search" => {
                if let Some(Value::Text(q)) = value {
                    self.query = q;
                }
            }
            "tabs-close" => {
                let Some(at) = key.and_then(|k| self.open.iter().position(|o| *o == k)) else {
                    return true;
                };
                let closed = self.open.remove(at);
                // Closing a tab forgets what was typed on it.
                self.notes.remove(closed);
                if self.shown == key.unwrap_or_default() {
                    // The tab beside takes its place: the next one, or the one before the last.
                    self.shown = self.open[at.min(self.open.len() - 1)];
                }
            }
            "tabs-new" => {
                if let Some(f) = FOLDERS.iter().find(|f| !self.open.contains(&f.0)) {
                    self.open.push(f.0);
                    self.shown = f.0;
                    self.close_overview();
                }
            }
            _ => return false,
        }
        true
    }
    fn close_overview(&mut self) {
        self.overview = false;
        self.query.clear();
    }
}

pub fn page(m: &Tabs, t: &TypeScale) -> Vec<Node> {
    let body = t.style(Type::Body, Weight::Regular);
    let tabs = m
        .open
        .iter()
        .filter_map(|k| Tabs::folder(k))
        .map(|&(key, title, glyph, holds)| {
            let tab = if key == m.shown {
                let content = nk::Column::new(
                    format!("tb2/page/{key}"),
                    vec![
                        nk::Label::new(format!("tb2/page/{key}/holds"), holds, body.clone())
                            .ink(Ink::Secondary)
                            .into(),
                        nk::Entry::new(
                            format!("tb2/page/{key}/note"),
                            format!("A note on {title}"),
                            format!("tabs-note:{key}"),
                            m.notes.get(key).cloned().unwrap_or_default(),
                        )
                        .placeholder("A note on this folder")
                        .into(),
                    ],
                )
                .gap(Space::S3)
                .padding(nk::Padding::all(Space::S3));
                nk::Tab::new(key, title, content)
            } else {
                nk::Tab::lazy(key, title)
            };
            let tab = tab.icon(glyph);
            // Home stays: the window's first place.
            if key == "home" { tab.fixed() } else { tab }
        })
        .collect();
    let view = nk::TabView::new(VIEW_KEY, "Open folders", tabs, m.shown, "tabs-choose")
        .close("tabs-close", "Close")
        .overview(
            nk::assemblies::TabOverview::new(m.overview, "tabs-overview", "Open tabs")
                .new_tab("tabs-new", "New tab")
                .search("tabs-search", &m.query, "Search tabs", "Clear search")
                .no_matches("No tabs found"),
        );
    let all_open = FOLDERS.iter().all(|f| m.open.contains(&f.0));
    vec![crate::pages::section(
        "tb2",
        "Folders in tabs",
        t,
        nk::Column::new(
            "tb2/col",
            vec![
                nk::Row::new(
                    "tb2/bar",
                    vec![
                        nk::Button::new("tb2/new", "New tab", "tabs-new", body.clone())
                            .enabled(!all_open)
                            .into(),
                        nk::TabButton::new(
                            "tb2/all",
                            "View open tabs",
                            m.open.len(),
                            "tabs-overview",
                        )
                        .tooltip("View open tabs")
                        .into(),
                    ],
                )
                .gap(Space::S2)
                .align(nk::Align::Center)
                .into(),
                Node::from(view).height(320.),
                nk::Label::new(
                    "tb2/note",
                    "Type a note, choose another tab and come back: the note is still there. \
                     Closing a tab forgets it. The arrows choose a tab and Delete closes it. \
                     The button with the number shows every tab as a card, with its page as it \
                     was last seen; a folder not shown yet has its glyph. Choose a card, or \
                     press Escape, to go back.",
                    body,
                )
                .ink(Ink::Secondary)
                .wrap()
                .into(),
            ],
        )
        .gap(Space::S3)
        .into(),
    )]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(k: &str) -> Option<Value> {
        Some(Value::Text(k.into()))
    }

    #[test]
    fn closing_the_shown_tab_shows_the_one_beside_and_new_opens_the_next_folder() {
        let mut m = Tabs::default();
        assert!(m.act("tabs-note:documents", text("kept")));
        assert!(m.act("tabs-choose", text("pictures")));
        assert_eq!(m.notes.get("documents").map(String::as_str), Some("kept"));
        assert!(m.act("tabs-close", text("documents")));
        assert!(m.notes.is_empty(), "closing forgets the note");
        assert_eq!(
            (m.open.clone(), m.shown),
            (vec!["home", "pictures"], "pictures")
        );
        assert!(m.act("tabs-close", text("pictures")));
        assert_eq!(m.shown, "home", "the last closed: the one before it");
        assert!(m.act("tabs-new", None));
        assert_eq!(
            (m.open.clone(), m.shown),
            (vec!["home", "documents"], "documents")
        );
        assert!(m.act("tabs-choose", text("home")));
        assert_eq!(m.shown, "home");
        assert!(
            m.act("tabs-choose", text("music")),
            "not open: nothing changes"
        );
        assert_eq!(m.shown, "home");
        assert!(!m.act("other", None));
    }

    #[test]
    fn the_overview_closes_on_a_choice_a_new_tab_or_escape_and_forgets_its_search() {
        let mut m = Tabs::default();
        assert!(m.act("tabs-overview", None));
        assert!(m.overview);
        assert!(m.act("tabs-search", text("pic")));
        assert!(m.act("tabs-choose", text("pictures")));
        assert!(!m.overview && m.query.is_empty() && m.shown == "pictures");
        m.act("tabs-overview", None);
        m.act("tabs-overview", Some(Value::Bool(false)));
        assert!(!m.overview, "Escape closes it");
        m.act("tabs-overview", None);
        m.act("tabs-overview", None);
        assert!(!m.overview, "the button again closes it");
        m.act("tabs-overview", None);
        m.act("tabs-new", None);
        assert!(!m.overview && m.shown == "music");
    }
}
