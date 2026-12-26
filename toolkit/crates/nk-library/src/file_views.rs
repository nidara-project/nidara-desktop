// SPDX-License-Identifier: LGPL-3.0-or-later
//! Compositions shared by file choosers and browsers.
use crate::components::{Crumb, PathTrail, Written};
use crate::widgets::{SidebarEntry, SidebarList};
use nk_view::making::Make;
use nk_view::{
    Align, Column, Image, Ink, Justify, Key, Label, ListSource, ListView, Node, Part, Row, RowInfo,
    Space, Type, TypeScale, TypeStyle, Value, Weight, prelude::*,
};

use nk_files::{Entry, Location, Place, PlaceKind};
use nk_text::TextStyle;
use std::{
    collections::{BTreeSet, HashMap},
    path::{Path, PathBuf},
};

/// The places as a window's sidebar (the kit's one sidebar, `SidebarList`): home and the
/// user's folders, bookmarks, drives, each under its heading, the current folder selected.
#[must_use]
pub struct PlacesSidebar<'a> {
    key: Key,
    places: &'a [Place],
    action: String,
    current: Option<&'a Path>,
    headings: [&'a str; 3],
    eject: Option<(&'a str, String)>,
}

impl<'a> PlacesSidebar<'a> {
    /// Pressing a place reports `action` with its index.
    pub fn new(key: impl Into<Key>, places: &'a [Place], action: impl Into<String>) -> Self {
        Self {
            key: key.into(),
            places,
            action: action.into(),
            current: None,
            headings: ["Places", "Bookmarks", "Drives"],
            eject: None,
        }
    }
    pub fn current(mut self, path: &'a Path) -> Self {
        self.current = Some(path);
        self
    }
    pub fn headings(mut self, headings: [&'a str; 3]) -> Self {
        self.headings = headings;
        self
    }
    /// A button on what can be taken out: `words` is what it is called, `action` is reported
    /// with the place's index.
    pub fn eject(mut self, words: &'a str, action: impl Into<String>) -> Self {
        self.eject = Some((words, action.into()));
        self
    }
}

fn glyph(kind: PlaceKind) -> &'static str {
    match kind {
        PlaceKind::Home => "nd-home",
        PlaceKind::UserDir => "nd-folder",
        PlaceKind::Bookmark => "nd-bookmarks",
        PlaceKind::Drive => "nd-drive-harddisk",
        PlaceKind::Trash => "nd-user-trash",
    }
}

impl From<PlacesSidebar<'_>> for Node {
    fn from(sidebar: PlacesSidebar<'_>) -> Self {
        let mut list = SidebarList::new(sidebar.key.clone());
        for (section, heading) in sidebar.headings.into_iter().enumerate() {
            let entries = sidebar
                .places
                .iter()
                .enumerate()
                .filter_map(|(index, place)| {
                    let group = match place.kind {
                        PlaceKind::Home | PlaceKind::UserDir | PlaceKind::Trash => 0,
                        PlaceKind::Bookmark => 1,
                        PlaceKind::Drive => 2,
                    };
                    (group == section).then(|| {
                        let entry = SidebarEntry::new(
                            format!("{}/place/{index}", sidebar.key.0),
                            &place.name,
                            glyph(place.kind),
                            &sidebar.action,
                        )
                        .selected(
                            place
                                .path()
                                .is_some_and(|path| Some(path) == sidebar.current),
                        )
                        .enabled(!matches!(place.location, Location::Remote(_)))
                        .value(Value::Index(index));
                        match &sidebar.eject {
                            Some((words, action)) if place.removable => {
                                entry.button(*words, "nd-media-eject", action)
                            }
                            _ => entry,
                        }
                    })
                })
                .collect::<Vec<_>>();
            list = list.section(heading, entries);
        }
        list.into()
    }
}

/// Where a folder is: the folders it lies in, each a button, `Value::Index` among
/// `PathBar::locations`. What does not fit goes in a menu at its start. Given `places`, it
/// starts at the home folder, the drive or the Trash the folder is in, by its name. With
/// `edit`, a press on the last folder or on the room beside it asks to write the path, and
/// `written` shows it as a field. `glass` makes it a capsule for a window's header.
#[must_use]
pub struct PathBar<'a> {
    key: Key,
    path: &'a Path,
    places: &'a [Place],
    trail: PathTrail,
}
impl<'a> PathBar<'a> {
    pub fn new(key: impl Into<Key>, path: &'a Path, action: impl Into<String>) -> Self {
        Self {
            key: key.into(),
            path,
            places: &[],
            trail: PathTrail {
                crumbs: vec![],
                start: 0,
                action: action.into(),
                more: "…".into(),
                edit: None,
                written: None,
                glass: false,
            },
        }
    }
    pub fn places(mut self, places: &'a [Place]) -> Self {
        self.places = places;
        self
    }
    /// What a reader calls the menu of the folders that do not fit.
    pub fn more(mut self, label: impl Into<String>) -> Self {
        self.trail.more = label.into();
        self
    }
    /// The path can be written by hand: `name` is what a reader calls that, `action` is
    /// reported when it is asked for. The app then gives `written` and focuses the bar's key.
    pub fn edit(mut self, name: impl Into<String>, action: impl Into<String>) -> Self {
        self.trail.edit = Some((name.into(), action.into()));
        self
    }
    /// The path being written, `text`, in place of the folders: `changed` is reported as it
    /// is typed and `submit` on Enter, each with the text.
    pub fn written(
        mut self,
        text: impl Into<String>,
        changed: impl Into<String>,
        submit: impl Into<String>,
    ) -> Self {
        self.trail.written = Some(Written {
            text: text.into(),
            changed: changed.into(),
            submit: submit.into(),
        });
        self
    }
    /// A capsule of glass, as tall as a header's buttons.
    pub fn glass(mut self) -> Self {
        self.trail.glass = true;
        self
    }

    pub fn locations(path: &Path) -> Vec<PathBuf> {
        let mut paths: Vec<_> = path
            .ancestors()
            .filter(|p| !p.as_os_str().is_empty())
            .map(Path::to_path_buf)
            .collect();
        paths.reverse();
        paths
    }
}
impl From<PathBar<'_>> for Node {
    fn from(bar: PathBar<'_>) -> Self {
        let paths = PathBar::locations(bar.path);
        let mut trail = bar.trail;
        // The user's folders are not where a path starts: they lie in the home folder.
        let starts = |path: &Path| {
            bar.places.iter().find(|p| {
                !matches!(p.kind, PlaceKind::UserDir | PlaceKind::Bookmark)
                    && p.path() == Some(path)
            })
        };
        trail.start = paths.iter().rposition(|p| starts(p).is_some()).unwrap_or(0);
        trail.crumbs = paths
            .iter()
            .map(|path| {
                let place = starts(path);
                let name = place.map_or_else(
                    || {
                        path.file_name()
                            .map_or_else(|| path.to_string_lossy(), |name| name.to_string_lossy())
                            .into_owned()
                    },
                    |p| p.name.clone(),
                );
                Crumb {
                    name,
                    icon: place.map(|p| glyph(p.kind).to_owned()),
                }
            })
            .collect();
        Node::drawing(bar.key, Part::custom(trail))
    }
}

struct FileRows<'a> {
    entries: &'a [Entry],
    style: TextStyle,
    zone: jiff::tz::TimeZone,
    thumbnails: Option<&'a HashMap<PathBuf, String>>,
}

impl ListSource for FileRows<'_> {
    fn item(&self, index: usize) -> RowInfo {
        let entry = &self.entries[index];
        // Preserve path identity even when names cannot be represented as UTF-8.
        let key: String = entry
            .path
            .as_os_str()
            .as_encoded_bytes()
            .iter()
            .flat_map(|&b| [b >> 4, b & 15])
            .map(|digit| char::from(b"0123456789abcdef"[usize::from(digit)]))
            .collect();
        RowInfo {
            key: key.into(),
            name: entry.name.clone(),
        }
    }
    fn build(&self, index: usize, key: &Key) -> Node {
        let entry = &self.entries[index];
        if let Some(thumbnails) = self.thumbnails {
            let icon = match thumbnails.get(&entry.path) {
                Some(id) => Image::new(format!("{}/image", key.0), id, 80.).picture(),
                None => Image::new(format!("{}/image", key.0), &entry.icon, 64.)
                    .app_theme(if entry.is_dir { "nd-folder" } else { "nd-file" }),
            };
            return Column::new(
                format!("{}/tile", key.0),
                vec![
                    // One slot for icons and pictures, so the names beside each other are level.
                    Column::new(format!("{}/art", key.0), vec![icon.into()])
                        .align(Align::Center)
                        .justify(Justify::Center)
                        .height(80.)
                        .into(),
                    Label::new(format!("{}/name", key.0), &entry.name)
                        .style(self.style.clone())
                        .lines(1)
                        .into(),
                ],
            )
            .align(Align::Center)
            .gap(Space::S1)
            .into();
        }
        let date = entry
            .modified
            .and_then(|time| jiff::Timestamp::try_from(time).ok())
            .map_or_else(
                || "—".into(),
                |stamp| stamp.to_zoned(self.zone.clone()).date().to_string(),
            );
        let size = if entry.is_dir {
            "—".into()
        } else {
            nk_files::size_text(entry.size)
        };
        let icon = Image::new(format!("{}/icon", key.0), &entry.icon, 20.)
            .app_theme(if entry.is_dir { "nd-folder" } else { "nd-file" })
            .into();
        columns(
            key.clone(),
            Some(icon),
            [entry.name.clone(), size, date],
            &self.style.clone().into(),
            f64::from(self.style.size),
            Ink::Primary,
        )
    }
}

/// A list row's columns, the header's too, so that each title stands over its column: the
/// icon's room, the name, the size, the date modified. `em` is the rows' type size, which
/// sizes the fixed columns in both.
fn columns(
    key: Key,
    icon: Option<Node>,
    [name, size, date]: [String; 3],
    style: &TypeStyle,
    em: f64,
    ink: Ink,
) -> Node {
    let k = &key.0;
    let icon = icon.unwrap_or_else(|| Row::new(format!("{k}/icon"), vec![]).width(20.).into());
    let label = |part: &str, text: String| {
        Label::new(format!("{k}/{part}"), text)
            .style(style.clone())
            .lines(1)
            .ink(ink)
    };
    Row::new(
        format!("{k}/row"),
        vec![
            icon,
            label("name", name).grow().into(),
            label("size", size).width(6. * em).into(),
            label("date", date).width(7. * em).into(),
        ],
    )
    .gap(Space::S2)
    .align(Align::Center)
    .into()
}

/// A virtualized, uniform-height file list. Its actions report indices into the supplied
/// snapshot. Retain selected paths in app state when the listing changes.
#[must_use]
pub struct FileList<'a> {
    key: Key,
    name: String,
    changed: String,
    open: String,
    rows: FileRows<'a>,
    cursor: Option<usize>,
    multiple: Option<nk_view::components::MultipleSelection>,
    row_height: f64,
    columns: usize,
    height: f64,
    fill_height: bool,
    viewport: Option<(f64, f64)>,
    headers: Option<[String; 3]>,
    clear: (f64, f64),
}

impl<'a> FileList<'a> {
    pub fn new(
        key: impl Into<Key>,
        name: impl Into<String>,
        entries: &'a [Entry],
        changed: impl Into<String>,
        open: impl Into<String>,
        types: &TypeScale,
        row_height: f64,
    ) -> Self {
        Self {
            key: key.into(),
            name: name.into(),
            changed: changed.into(),
            open: open.into(),
            rows: FileRows {
                entries,
                style: types.style(Type::Body, Weight::Regular),
                zone: jiff::tz::TimeZone::system(),
                thumbnails: None,
            },
            cursor: None,
            multiple: None,
            row_height,
            columns: 1,
            height: 8. * row_height,
            fill_height: false,
            viewport: None,
            headers: None,
            clear: (0., 0.),
        }
    }
    /// Room kept clear before the first and after the last, that scrolls away with them
    /// (`ListView::clear`).
    pub fn clear(mut self, top: f64, bottom: f64) -> Self {
        self.clear = (top, bottom);
        self
    }
    /// In the list, a row naming the columns: the name, the size and the date
    /// modified. Without it nothing says what the numbers are (#1148).
    pub fn headers(mut self, name: &str, size: &str, modified: &str) -> Self {
        self.headers = Some([name.into(), size.into(), modified.into()]);
        self
    }
    /// Use the same retained selection and scroll model in a grid of square tiles,
    /// `tile_height` on each side whatever the window's width. Images are identifiers from
    /// `Window::set_pictures`, indexed by the original path.
    pub fn grid(
        mut self,
        columns: usize,
        tile_height: f64,
        thumbnails: &'a HashMap<PathBuf, String>,
    ) -> Self {
        self.columns = columns.max(1);
        self.row_height = tile_height;
        self.rows.thumbnails = Some(thumbnails);
        self
    }
    pub fn cursor(mut self, index: Option<usize>) -> Self {
        self.cursor = index;
        self
    }
    pub fn multiple(
        mut self,
        indices: BTreeSet<usize>,
        anchor: Option<usize>,
        changed: impl Into<String>,
    ) -> Self {
        self.multiple = Some(nk_view::components::MultipleSelection {
            selected: indices,
            anchor,
            changed: changed.into(),
        });
        self
    }
    pub fn height(mut self, height: f64) -> Self {
        self.height = height;
        self
    }
    /// Use the surrounding column's remaining vertical space beyond `height`.
    pub fn fill_height(mut self) -> Self {
        self.fill_height = true;
        self
    }
    pub fn window(mut self, viewport: Option<(f64, f64)>) -> Self {
        self.viewport = viewport;
        self
    }
    pub fn scroll_key(key: &Key) -> Key {
        ListView::scroll_key(key)
    }
}
impl From<FileList<'_>> for Node {
    fn from(list: FileList<'_>) -> Self {
        let mut view = ListView::new(
            list.key,
            list.name,
            list.changed,
            &list.rows,
            list.rows.entries.len(),
            list.cursor.unwrap_or_default(),
            list.row_height,
        )
        .selected(list.cursor)
        .columns(list.columns)
        .tile_width(list.row_height)
        .height(list.height)
        .clear(list.clear.0, list.clear.1)
        .window(list.viewport.or(Some((0., list.height))))
        .activate(list.open);
        if let Some(multi) = list.multiple {
            view = view.multiple(multi.selected, multi.anchor, multi.changed);
        }
        if let (Some([name, size, date]), 1) = (list.headers, list.columns) {
            view = view.header(columns(
                "file-list-header".into(),
                None,
                [name, size, date],
                &(Type::Caption, Weight::Medium).into(),
                f64::from(list.rows.style.size),
                Ink::Secondary,
            ));
        }
        let node: Node = view.into();
        if list.fill_height { node.grow() } else { node }
    }
}
