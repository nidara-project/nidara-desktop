// SPDX-License-Identifier: LGPL-3.0-or-later
//! The table page (#1271): the Hipstapaper pilot's bookmarks in an `nk::Table` sorted from its
//! headers, and a folder tree that opens and sorts by size. Fictional data.
use crate::hipstapaper::{BOOKMARKS, Bookmark};
use nk::{
    Ink, Key, Node, SortOrder, Space, TableColumn, TableRow, TableSort, TableSource, Type,
    TypeScale, Value, Weight,
};
use std::collections::BTreeSet;

/// The part of a table in view, from the host (`Table::scroll_key`).
type Window = Option<(f64, f64)>;

pub const BOOKMARKS_KEY: &str = "tb/bookmarks";
pub const FOLDERS_KEY: &str = "tb/folders";

/// What the page's two tables hold: the app's side of them.
pub struct Tables {
    query: String,
    sort: Option<TableSort>,
    chosen: Option<Key>,
    folder_sort: Option<TableSort>,
    open: BTreeSet<&'static str>,
    folder: Option<Key>,
}
impl Default for Tables {
    fn default() -> Self {
        Self {
            query: String::new(),
            // Most recent first, as the pilot's picker starts.
            sort: Some(TableSort {
                column: "created".into(),
                order: SortOrder::Descending,
            }),
            chosen: None,
            folder_sort: Some(TableSort {
                column: "size".into(),
                order: SortOrder::Descending,
            }),
            open: BTreeSet::from(["documents"]),
            folder: None,
        }
    }
}

/// A folder of the tree: its name, its size in MB, what is inside.
struct Folder {
    id: &'static str,
    name: &'static str,
    mb: u32,
    inside: &'static [Folder],
}
const FOLDERS: &[Folder] = &[
    Folder {
        id: "documents",
        name: "Documents",
        mb: 4_200,
        inside: &[
            Folder {
                id: "documents/invoices",
                name: "Invoices",
                mb: 1_100,
                inside: &[],
            },
            Folder {
                id: "documents/projects",
                name: "Projects",
                mb: 3_100,
                inside: &[
                    Folder {
                        id: "documents/projects/kit",
                        name: "Kit",
                        mb: 1_100,
                        inside: &[],
                    },
                    Folder {
                        id: "documents/projects/hyalo",
                        name: "Hyalo",
                        mb: 2_000,
                        inside: &[],
                    },
                ],
            },
        ],
    },
    Folder {
        id: "music",
        name: "Music",
        mb: 12_500,
        inside: &[
            Folder {
                id: "music/albums",
                name: "Albums",
                mb: 12_000,
                inside: &[],
            },
            Folder {
                id: "music/playlists",
                name: "Playlists",
                mb: 500,
                inside: &[],
            },
        ],
    },
    Folder {
        id: "pictures",
        name: "Pictures",
        mb: 8_300,
        inside: &[],
    },
];

fn size(mb: u32) -> String {
    if mb >= 1_000 {
        format!("{:.1} GB", f64::from(mb) / 1_000.)
    } else {
        format!("{mb} MB")
    }
}

impl Tables {
    /// The bookmarks the search leaves, in the order the headers chose.
    fn bookmarks(&self) -> Vec<&'static Bookmark> {
        let query = self.query.trim().to_lowercase();
        let mut rows: Vec<_> = BOOKMARKS
            .iter()
            .filter(|b| {
                query.is_empty()
                    || b.title.to_lowercase().contains(&query)
                    || b.url.to_lowercase().contains(&query)
            })
            .collect();
        if let Some(sort) = &self.sort {
            rows.sort_by_key(|b| match sort.column.0.as_str() {
                "url" => b.url,
                "created" => b.created,
                _ => b.title,
            });
            if sort.order == SortOrder::Descending {
                rows.reverse();
            }
        }
        rows
    }
    /// The tree flattened: each folder, then what is inside it while it is open, each level
    /// in the order the headers chose.
    fn folders(&self) -> Vec<TableRow> {
        let mut out = vec![];
        self.flatten(FOLDERS, 0, &mut out);
        out
    }
    fn flatten(&self, level: &'static [Folder], depth: usize, out: &mut Vec<TableRow>) {
        let mut sorted: Vec<_> = level.iter().collect();
        if let Some(sort) = &self.folder_sort {
            match sort.column.0.as_str() {
                "size" => sorted.sort_by_key(|f| f.mb),
                _ => sorted.sort_by_key(|f| f.name),
            }
            if sort.order == SortOrder::Descending {
                sorted.reverse();
            }
        }
        for f in sorted {
            let mut row = TableRow::new(
                f.id,
                vec![
                    f.name.into(),
                    size(f.mb),
                    if f.inside.is_empty() {
                        "—".into()
                    } else {
                        f.inside.len().to_string()
                    },
                ],
            )
            .level(depth);
            if !f.inside.is_empty() {
                let open = self.open.contains(f.id);
                row = row.opens(open);
                out.push(row);
                if open {
                    self.flatten(f.inside, depth + 1, out);
                }
            } else {
                out.push(row);
            }
        }
    }
    /// The page's actions; false when it is not one of them.
    pub fn act(&mut self, action: &str, value: Option<Value>) -> bool {
        match (action, value) {
            ("table-filter", Some(Value::Text(q))) => self.query = q,
            ("table-sort", Some(Value::Text(c))) => {
                self.sort = Some(TableSort::clicked(self.sort.as_ref(), &c));
            }
            ("table-choose", Some(Value::Text(id))) => self.chosen = Some(id.into()),
            ("folders-sort", Some(Value::Text(c))) => {
                self.folder_sort = Some(TableSort::clicked(self.folder_sort.as_ref(), &c));
            }
            ("folders-open", Some(Value::Text(id))) => {
                if let Some(f) = all(FOLDERS).find(|f| f.id == id)
                    && !self.open.remove(f.id)
                {
                    self.open.insert(f.id);
                }
            }
            ("folders-choose", Some(Value::Text(id))) => self.folder = Some(id.into()),
            _ => return false,
        }
        true
    }
}
fn all(level: &'static [Folder]) -> Box<dyn Iterator<Item = &'static Folder>> {
    Box::new(
        level
            .iter()
            .flat_map(|f| std::iter::once(f).chain(all(f.inside))),
    )
}

struct BookmarkRows<'a>(&'a [&'static Bookmark]);
impl TableSource for BookmarkRows<'_> {
    fn row(&self, index: usize) -> TableRow {
        let b = self.0[index];
        TableRow::new(b.id, vec![b.title.into(), b.url.into(), b.created.into()])
    }
}
struct FolderRows<'a>(&'a [TableRow]);
impl TableSource for FolderRows<'_> {
    fn row(&self, index: usize) -> TableRow {
        self.0[index].clone()
    }
}

/// The page: the bookmarks with their search, the folder tree, each with what it reports.
pub fn page(m: &Tables, t: &TypeScale, row: f64, windows: (Window, Window)) -> Vec<Node> {
    let body = t.style(Type::Body, Weight::Regular);
    let note = |key: &str, text: String| -> Node {
        nk::Label::new(key, text, body.clone())
            .ink(Ink::Secondary)
            .into()
    };
    let bookmarks = m.bookmarks();
    let chosen = m
        .chosen
        .as_ref()
        .and_then(|k| BOOKMARKS.iter().find(|b| b.id == k.0));
    let bookmark_rows = BookmarkRows(&bookmarks);
    let table = nk::Table::new(
        BOOKMARKS_KEY,
        "Bookmarks",
        "table-choose",
        &bookmark_rows,
        bookmarks.iter().map(|b| Key::from(b.id)).collect(),
        row,
        m.chosen.as_ref(),
    )
    .columns(vec![
        TableColumn::new("title", "Title").sortable(),
        // Measured: a URL of the fixture, and a date.
        TableColumn::new("url", "URL")
            .width(256.)
            .sortable()
            .secondary(),
        TableColumn::new("created", "Created")
            .width(112.)
            .sortable()
            .secondary(),
    ])
    .sort(m.sort.clone(), "table-sort")
    .window(windows.0)
    .height(row * 4.);
    let flat = nk::Column::new(
        "tb/flat",
        vec![
            nk::SearchEntry::new(
                "tb/search",
                "Search bookmarks",
                "table-filter",
                &m.query,
                "Clear search",
            )
            .placeholder("Search bookmarks")
            .into(),
            table.into(),
            note(
                "tb/chosen",
                format!("Chosen: {}", chosen.map_or("none", |b| b.title)),
            ),
        ],
    )
    .gap(Space::S3);

    let folders = m.folders();
    let folder = m
        .folder
        .as_ref()
        .and_then(|k| all(FOLDERS).find(|f| f.id == k.0));
    let folder_rows = FolderRows(&folders);
    let tree = nk::Table::new(
        FOLDERS_KEY,
        "Folders",
        "folders-choose",
        &folder_rows,
        folders.iter().map(|r| r.key.clone()).collect(),
        row,
        m.folder.as_ref(),
    )
    .columns(vec![
        TableColumn::new("name", "Name").sortable(),
        // Measured: "12.5 GB", and a count.
        TableColumn::new("size", "Size")
            .width(96.)
            .sortable()
            .secondary(),
        TableColumn::new("items", "Items").width(64.).secondary(),
    ])
    .sort(m.folder_sort.clone(), "folders-sort")
    .opens("folders-open")
    .window(windows.1)
    .height(row * 7.);
    let tree = nk::Column::new(
        "tb/tree",
        vec![
            tree.into(),
            note(
                "tb/folder",
                format!("Chosen: {}", folder.map_or("none", |f| f.name)),
            ),
        ],
    )
    .gap(Space::S3);
    vec![
        crate::pages::section(
            "table",
            "Bookmarks · headers sort, Up from the first row reaches them · the choice stays on its bookmark",
            t,
            flat.into(),
        ),
        crate::pages::section(
            "tree",
            "Folders · Left and Right close and open, Left goes to the parent",
            t,
            tree.into(),
        ),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn titles(m: &Tables) -> Vec<&'static str> {
        m.bookmarks().iter().map(|b| b.title).collect()
    }

    #[test]
    fn sorting_from_a_header_moves_the_chosen_bookmark_and_keeps_it_chosen() {
        let mut m = Tables::default();
        assert_eq!(
            titles(&m),
            ["Zonas de render", "Manual de Hyalo", "Rutas de Wayland"]
        );
        assert!(m.act("table-choose", Some(Value::Text("hyalo-manual".into()))));
        assert!(m.act("table-sort", Some(Value::Text("title".into()))));
        assert_eq!(
            titles(&m),
            ["Manual de Hyalo", "Rutas de Wayland", "Zonas de render"]
        );
        assert_eq!(m.chosen, Some("hyalo-manual".into()));
        // The same header again: the other order.
        assert!(m.act("table-sort", Some(Value::Text("title".into()))));
        assert_eq!(titles(&m)[2], "Manual de Hyalo");
        // A filter hides it and brings it back; the choice does not move.
        assert!(m.act("table-filter", Some(Value::Text("zonas".into()))));
        assert_eq!(titles(&m), ["Zonas de render"]);
        assert!(m.act("table-filter", Some(Value::Text(String::new()))));
        assert_eq!(m.chosen, Some("hyalo-manual".into()));
    }

    #[test]
    fn the_folder_tree_shows_what_is_open_sorted_at_each_level() {
        let mut m = Tables::default();
        let names = |m: &Tables| -> Vec<(String, usize)> {
            m.folders()
                .into_iter()
                .map(|r| (r.cells[0].clone(), r.level))
                .collect()
        };
        assert_eq!(
            names(&m),
            [
                ("Music".into(), 0),
                ("Pictures".into(), 0),
                ("Documents".into(), 0),
                ("Projects".into(), 1),
                ("Invoices".into(), 1),
            ]
        );
        assert!(m.act(
            "folders-open",
            Some(Value::Text("documents/projects".into()))
        ));
        assert!(m.act("folders-sort", Some(Value::Text("name".into()))));
        assert_eq!(
            names(&m),
            [
                ("Documents".into(), 0),
                ("Invoices".into(), 1),
                ("Projects".into(), 1),
                ("Hyalo".into(), 2),
                ("Kit".into(), 2),
                ("Music".into(), 0),
                ("Pictures".into(), 0),
            ]
        );
        assert!(m.act("folders-open", Some(Value::Text("documents".into()))));
        assert_eq!(m.folders().len(), 3);
    }
}
