// SPDX-License-Identifier: GPL-3.0-or-later
//! Files: the person's folders and what is in them, on the kit's own file views.
mod folder;
mod job;
mod open;
mod ops;
mod pictures;

use folder::Folder;
use job::{Job, Outcome, Task, Trouble};
use nk::assemblies::{DialogAnswer, DialogButton, FileList, PathBar, PlacesSidebar, SidebarLayout};
use nk::files::{Location, Place, PlaceKind, Sort, Sources};
use nk::prelude::*;
use nk::{
    Activated, ActivationRequest, Align, EmptyState, Ink, Key, Node, Padding, Space, Toast, Value,
    Window, WindowContent, WindowDialog, WindowModel, WindowOptions, WindowShortcut, WindowStyle,
};
use ops::Trashed;
use pictures::{Job as Picture, Pictures};
use std::{
    collections::{HashMap, VecDeque},
    io::ErrorKind,
    path::{Path, PathBuf},
    sync::Arc,
};

nk::strings!("en", "es");

nk::actions! {
    enum Do {
        Place = "place",
        Breadcrumb = "breadcrumb",
        Pick = "pick",
        Cursor = "cursor",
        OpenRow = "open-row",
        Open = "open",
        Layout = "layout",
        AsList = "layout:0",
        AsIcons = "layout:1",
        Search = "search",
        Find = "find",
        More = "more",
        Up = "up",
        Back = "back",
        Forward = "forward",
        Refresh = "refresh",
        Hidden = "hidden",
        NewFolder = "new-folder",
        Rename = "rename",
        Name = "name",
        Copy = "copy",
        Cut = "cut",
        Paste = "paste",
        Trash = "trash",
        PutBack = "put-back",
        Undo = "undo",
        Said = "said",
        Stop = "stop",
        Leave = "leave",
    }
}

/// The side of a tile when the folder is shown as icons.
const TILE: f64 = 116.;
/// From here on, what can be done with what is picked has buttons too, not only the menu.
const ROOMY: f64 = 640.;

/// What is being named, in its dialog.
#[derive(Clone, PartialEq)]
enum Naming {
    Folder,
    File(PathBuf),
}

struct App {
    sources: Sources,
    places: Vec<Place>,
    folder: Folder,
    icons: bool,
    /// Cut or copied here, until it is pasted.
    held: Option<(Vec<PathBuf>, bool)>,
    naming: Option<(Naming, String, Option<&'static str>)>,
    job: Option<Job>,
    waiting: VecDeque<Task>,
    /// What has just been done or went wrong, said once, with what `Undo` puts back.
    said: Option<(u64, String, Vec<Trashed>)>,
    said_before: u64,
    pictures: Pictures,
    viewport: Option<(f64, f64)>,
    width: f64,
    height: f64,
}

impl App {
    fn new(sources: Sources, start: Option<PathBuf>) -> Result<Self, String> {
        let mut places = sources.places();
        if let Some(home) = places.iter_mut().find(|p| p.kind == PlaceKind::Home) {
            home.name = t("home").into();
        }
        places.push(Place {
            kind: PlaceKind::Trash,
            name: t("trash").into(),
            location: Location::Local(trash_files(&sources)),
        });
        let path = start.unwrap_or_else(|| sources.home.clone());
        Ok(Self {
            folder: Folder::new(path, Arc::new(sources.mime_db())),
            pictures: Pictures::new(sources.clone())?,
            sources,
            places,
            icons: true,
            held: None,
            naming: None,
            job: None,
            waiting: VecDeque::new(),
            said: None,
            said_before: 0,
            viewport: None,
            width: 0.,
            height: 620.,
        })
    }

    fn in_trash(&self) -> bool {
        self.folder.path == trash_files(&self.sources)
    }
    /// Nothing is made, pasted or renamed in the Trash.
    fn writable(&self) -> bool {
        !self.in_trash() && !self.folder.failed()
    }
    fn picked(&self) -> Vec<PathBuf> {
        self.folder.chosen().map(|e| e.path.clone()).collect()
    }
    fn page_width(&self) -> f64 {
        // The open sidebar is beside the page; in a narrow window it lies over it.
        if self.width >= 700. {
            self.width - 260.
        } else {
            self.width
        }
    }
    fn columns(&self) -> usize {
        if self.icons {
            (((self.page_width() - 32.) / (TILE + 8.)) as usize).max(2)
        } else {
            1
        }
    }
    fn list_key(&self) -> Key {
        format!("files/{}/{}", self.folder.generation, self.columns()).into()
    }

    fn say(&mut self, words: String, undo: Vec<Trashed>) {
        self.said_before += 1;
        self.said = Some((self.said_before, words, undo));
    }
    fn trouble(&mut self, trouble: &Trouble) {
        let words = match trouble {
            Trouble::IntoItself => t("into_itself").into(),
            Trouble::Said(why) => tf("failed", &[("why", why)]),
            Trouble::Io(e) => match e.kind() {
                // Stopped by hand: the person knows.
                ErrorKind::Interrupted => return,
                ErrorKind::PermissionDenied | ErrorKind::ReadOnlyFilesystem => {
                    t("no_permission").into()
                }
                ErrorKind::StorageFull | ErrorKind::QuotaExceeded => t("no_space").into(),
                ErrorKind::AlreadyExists => t("taken").into(),
                _ => tf("failed", &[("why", &e.to_string())]),
            },
        };
        self.say(words, vec![]);
    }

    fn work(&mut self, task: Task) {
        self.waiting.push_back(task);
        self.next_job();
    }
    fn next_job(&mut self) {
        while self.job.is_none()
            && let Some(task) = self.waiting.pop_front()
        {
            match Job::start(task) {
                Ok(job) => self.job = Some(job),
                Err(e) => self.trouble(&e.into()),
            }
        }
    }
    fn finished(&mut self, outcome: Outcome) {
        let n = outcome.trashed.len() as u64;
        if n > 0 {
            self.say(tn("trashed", n), outcome.trashed);
        } else if outcome.restored > 0 {
            self.say(tn("restored", outcome.restored as u64), vec![]);
        }
        if let Some(trouble) = &outcome.error {
            self.trouble(trouble);
        }
        let here = |p: &PathBuf| p.parent() == Some(&self.folder.path);
        let made: Vec<_> = outcome.made.into_iter().filter(here).collect();
        if !made.is_empty() {
            self.folder.pick_next(made);
        }
        self.folder.refresh();
        self.next_job();
    }

    fn open_paths(&mut self, picked: &[PathBuf]) {
        let folders: HashMap<_, _> = (self.folder.rows.iter())
            .map(|e| (e.path.clone(), e.is_dir))
            .collect();
        match picked {
            [one] if folders.get(one) == Some(&true) => self.folder.go(one.clone()),
            _ => {
                for path in picked.iter().filter(|p| folders.get(*p) == Some(&false)) {
                    self.work(Task::Open(path.clone()));
                }
            }
        }
    }

    fn name_it(&mut self) {
        let Some((what, name, _)) = self.naming.clone() else {
            return;
        };
        let to = self.folder.path.join(&name);
        let done = match &what {
            Naming::Folder => std::fs::create_dir(&to),
            Naming::File(from) if *from == to => Ok(()),
            Naming::File(from) => ops::rename(from, &to),
        };
        self.naming = None;
        match done {
            Ok(()) => {
                self.folder.pick_next(vec![to]);
                self.folder.refresh();
            }
            Err(e) => self.trouble(&e.into()),
        }
    }

    /// The menu's rows: what can be done now, each with its action.
    fn commands(&self) -> Vec<(&'static str, Do)> {
        let picked = self.folder.chosen().count();
        let mut rows = vec![];
        let mut add = |when: bool, key, action| {
            if when {
                rows.push((t(key), action));
            }
        };
        let trash = self.in_trash();
        add(picked > 0 && !trash, "open", Do::Open);
        add(self.writable(), "new_folder", Do::NewFolder);
        add(self.writable() && self.held.is_some(), "paste", Do::Paste);
        add(picked > 0, "copy", Do::Copy);
        add(picked > 0 && !trash, "cut", Do::Cut);
        add(picked == 1 && !trash, "rename", Do::Rename);
        add(picked > 0 && trash, "put_back", Do::PutBack);
        add(picked > 0 && !trash, "to_trash", Do::Trash);
        rows
    }
    const VIEWS: [(&'static str, Sort); 3] = [
        ("sort_name", Sort::Name),
        ("sort_modified", Sort::Modified),
        ("sort_size", Sort::Size),
    ];

    fn chosen_from_menu(&mut self, row: usize, activation: &mut ActivationRequest<'_>) -> bool {
        let commands = self.commands();
        if let Some(&(_, action)) = commands.get(row) {
            return self.act(action, activation);
        }
        match Self::VIEWS.get(row - commands.len()) {
            Some(&(_, sort)) => self.folder.sort(sort),
            None => self.folder.show_hidden(!self.folder.options.show_hidden),
        }
        true
    }

    fn act(&mut self, action: Do, activation: &mut ActivationRequest<'_>) -> bool {
        let picked = self.picked();
        match action {
            Do::Open if !self.in_trash() => self.open_paths(&picked),
            Do::Find => activation.focus("search"),
            Do::Up => {
                if let Some(up) = self.folder.path.parent().map(Path::to_path_buf) {
                    let from = self.folder.path.clone();
                    self.folder.go(up);
                    self.folder.pick_next(vec![from]);
                }
            }
            Do::Back => self.folder.step(true),
            Do::Forward => self.folder.step(false),
            Do::Refresh => self.folder.refresh(),
            Do::Hidden => self.folder.show_hidden(!self.folder.options.show_hidden),
            Do::AsList => self.icons = false,
            Do::AsIcons => self.icons = true,
            Do::NewFolder if self.writable() => {
                self.naming = Some((Naming::Folder, String::new(), None));
            }
            Do::Rename if self.writable() && picked.len() == 1 => {
                let name = picked[0].file_name().unwrap_or_default();
                // A name that is not text cannot be shown to be changed.
                let Some(name) = name.to_str().map(str::to_owned) else {
                    self.trouble(&std::io::Error::from(ErrorKind::InvalidData).into());
                    return true;
                };
                self.naming = Some((Naming::File(picked[0].clone()), name, None));
            }
            Do::Copy if !picked.is_empty() => self.held = Some((picked, false)),
            Do::Cut if !picked.is_empty() && self.writable() => self.held = Some((picked, true)),
            Do::Paste if self.writable() => {
                let Some((from, cut)) = self.held.clone() else {
                    return false;
                };
                let to = self.folder.path.clone();
                if cut {
                    self.held = None;
                    self.work(Task::Move { from, to });
                } else {
                    self.work(Task::Copy { from, to });
                }
            }
            Do::Trash if !picked.is_empty() && self.writable() => self.work(Task::Trash {
                from: picked,
                data: self.sources.data.clone(),
            }),
            Do::PutBack if self.in_trash() => {
                let known: Vec<_> = picked
                    .iter()
                    .filter_map(|file| {
                        let from = ops::origin(file)?;
                        Some(Trashed {
                            file: file.clone(),
                            from,
                        })
                    })
                    .collect();
                if known.len() < picked.len() {
                    self.say(t("no_origin").into(), vec![]);
                }
                if !known.is_empty() {
                    self.work(Task::Restore(known));
                }
            }
            Do::Undo => {
                if let Some((_, _, undo)) = self.said.take()
                    && !undo.is_empty()
                {
                    self.work(Task::Restore(undo));
                }
            }
            // Out of the search, then out of what is picked. It never closes the window.
            Do::Leave if !self.folder.query.is_empty() => self.folder.search(String::new()),
            Do::Leave => self.folder.clear_picked(),
            Do::Said => self.said = None,
            Do::Stop => {
                self.waiting.clear();
                if let Some(job) = &self.job {
                    job.stop();
                }
            }
            _ => return false,
        }
        true
    }

    fn tools(&self) -> Node {
        let mut rows: Vec<String> = self.commands().iter().map(|r| r.0.to_owned()).collect();
        let commands = rows.len();
        rows.extend(Self::VIEWS.iter().map(|(key, _)| t(key).to_owned()));
        rows.push(t("hidden").into());
        let sorted = Self::VIEWS
            .iter()
            .position(|(_, s)| {
                std::mem::discriminant(s) == std::mem::discriminant(&self.folder.options.sort)
            })
            .unwrap_or(0);
        let mut on = vec![commands + sorted];
        if self.folder.options.show_hidden {
            on.push(rows.len() - 1);
        }
        nk::row![
            nk::column![
                nk::SearchEntry::new(
                    "search",
                    t("search"),
                    Do::Search,
                    &self.folder.query,
                    t("clear"),
                )
                .placeholder(t("search"))
            ]
            .grow(),
            nk::SegmentedControl::new(
                "layout",
                t("view"),
                Do::Layout,
                vec![t("list").into(), t("icons").into()],
                usize::from(self.icons),
            ),
            nk::MenuButton::new("more", t("more"), Do::More, "nd-pan-down", rows).checks(on),
        ]
        .align(Align::Center)
        .gap(Space::S2)
        .into()
    }

    fn list(&self, look: &WindowStyle, thumbnails: &HashMap<PathBuf, String>) -> Node {
        let rows = &self.folder.rows;
        let picked = rows
            .iter()
            .enumerate()
            .filter_map(|(i, e)| self.folder.picked.contains(&e.path).then_some(i))
            .collect();
        let height = if self.icons {
            TILE
        } else {
            look.tokens.row_height
        };
        let mut list = FileList::new(
            self.list_key(),
            t("files"),
            rows,
            Do::Cursor,
            Do::OpenRow,
            &look.types,
            look.tokens.row_height,
        )
        .height(height)
        // Before it has been laid out once: as if it had the whole window.
        .window(self.viewport.or(Some((0., self.height))))
        .cursor(self.folder.position(self.folder.cursor.as_ref()))
        .headers(t("name"), t("size"), t("modified"))
        .multiple(
            picked,
            self.folder.position(self.folder.anchor.as_ref()),
            Do::Pick,
        );
        if self.icons {
            list = list.grid(self.columns(), TILE, thumbnails);
        }
        list.fill_height().into()
    }

    /// In place of the list, when there is none to show.
    fn nothing(&self) -> Option<Node> {
        let state = if self.folder.failed() {
            EmptyState::new("nothing", "nd-dialog-warning", t("cannot_read"))
                .description(t("cannot_read_text"))
        } else if !self.folder.rows.is_empty() {
            return None;
        } else if self.folder.loading() {
            EmptyState::new("nothing", "nd-folder", t("loading")).loading()
        } else if !self.folder.query.trim().is_empty() {
            EmptyState::new("nothing", "nd-system-search", t("nothing_found"))
                .description(t("nothing_found_text"))
        } else if self.in_trash() {
            EmptyState::new("nothing", "nd-user-trash", t("empty_trash"))
        } else {
            EmptyState::new("nothing", "nd-folder", t("empty")).description(t("empty_text"))
        };
        Some(nk::column![state].grow().into())
    }

    fn bar(&self) -> Node {
        let picked = self.folder.chosen().count();
        let words = if picked > 0 {
            tn("selected", picked as u64)
        } else if self.folder.failed() {
            String::new()
        } else {
            tn("items", self.folder.rows.len() as u64)
        };
        let bar = nk::ActionBar::new("bar", t("more"));
        let label = nk::Label::new("count", words).ink(Ink::Secondary);
        if let Some((job, moving)) = self.job.as_ref().and_then(|j| Some((j, j.moving?))) {
            let words = if moving { t("moving") } else { t("copying") };
            return bar
                .start(nk::text(words))
                .center(
                    nk::ProgressBar::new("progress", job.progress().unwrap_or(0.))
                        .name(words)
                        .width(180.),
                )
                .end(nk::Button::new("stop", t("cancel"), Do::Stop))
                .into();
        }
        let bar = bar.start(label);
        if self.page_width() < ROOMY {
            return bar.into();
        }
        let button = |key: &'static str, words, action, on| -> Node {
            nk::Button::new(key, t(words), action).enabled(on).into()
        };
        let some = picked > 0;
        let buttons = if self.in_trash() {
            vec![button("put-back", "put_back", Do::PutBack, some)]
        } else {
            vec![
                button(
                    "paste",
                    "paste",
                    Do::Paste,
                    self.held.is_some() && self.writable(),
                ),
                button("copy", "copy", Do::Copy, some),
                button("cut", "cut", Do::Cut, some),
                button("trash", "to_trash", Do::Trash, some),
            ]
        };
        bar.end(nk::Row::new("buttons", buttons).gap(Space::S2))
            .into()
    }

    fn toast(&self) -> Option<Toast> {
        self.said.as_ref().map(|(id, words, undo)| {
            let toast = Toast::new(format!("said/{id}"), words, Do::Said, t("close"));
            if undo.is_empty() {
                toast
            } else {
                toast.button(t("undo"), Do::Undo)
            }
        })
    }

    fn wanted_pictures(&self) -> Vec<Picture> {
        if !self.icons {
            return vec![];
        }
        let (offset, height) = self.viewport.unwrap_or((0., self.height));
        let first = ((offset / TILE).floor() as usize).saturating_sub(1) * self.columns();
        let count = ((height / TILE).ceil() as usize + 3) * self.columns();
        (self.folder.rows.iter())
            .skip(first)
            .take(count)
            .filter(|e| !e.is_dir && e.mime.starts_with("image/"))
            .map(|e| Picture {
                generation: self.folder.generation,
                path: e.path.clone(),
                large: false,
            })
            .collect()
    }
}

fn trash_files(sources: &Sources) -> PathBuf {
    ops::home_trash(&sources.data).join("files")
}

impl WindowModel for App {
    fn configure_window(&self, window: Window) -> Window {
        window
            .with_layout(SidebarLayout::new(nk::SidebarLabels::system()).page_width(440.))
            .with_full_page()
    }

    fn sidebar(&self, _: &WindowStyle) -> Option<Node> {
        Some(
            PlacesSidebar::new("places", &self.places, Do::Place)
                .headings([t("places"), t("bookmarks"), t("drives")])
                .current(&self.folder.path)
                .into(),
        )
    }

    fn title(&self) -> Option<String> {
        let place = (self.places.iter()).find(|p| p.path() == Some(&self.folder.path));
        Some(place.map_or_else(
            || match self.folder.path.file_name() {
                Some(name) => name.to_string_lossy().into_owned(),
                None => "/".into(),
            },
            |p| p.name.clone(),
        ))
    }

    fn decorate(&self, _: &WindowStyle, page: &mut WindowContent) {
        page.can_back = !self.folder.back.is_empty();
        page.can_forward = !self.folder.forward.is_empty();
    }

    fn content(&self, look: &WindowStyle) -> Node {
        let files = self.nothing().unwrap_or_else(|| {
            let list = self.list(look, &self.pictures.thumbnails());
            nk::column![list].grow().into()
        });
        nk::column![
            (!self.in_trash()).then(|| PathBar::new("path", &self.folder.path, Do::Breadcrumb)),
            self.tools(),
            // Over the files, never over the buttons under them.
            nk::ToastOverlay::new("told", files, self.toast()),
            self.bar(),
        ]
        .gap(Space::S3)
        .padding(Padding {
            top: None,
            ..Padding::all(Space::S3)
        })
        .grow()
        .into()
    }

    fn shortcuts(&self) -> Vec<WindowShortcut> {
        [
            ("<Control>c", Do::Copy),
            ("<Control>x", Do::Cut),
            ("<Control>v", Do::Paste),
            ("<Control><Shift>n", Do::NewFolder),
            // check: allow, a key's name
            ("Escape", Do::Leave),
            ("F2", Do::Rename),
            // check: allow, a key's name
            ("Delete", Do::Trash),
            ("<Control>f", Do::Find),
            ("<Control>h", Do::Hidden),
            ("<Control>1", Do::AsList),
            ("<Control>2", Do::AsIcons),
            ("<Control>r F5", Do::Refresh),
            ("<Alt>Up", Do::Up),
        ]
        .map(|(keys, action)| WindowShortcut::new(keys, action))
        .into()
    }

    fn activate(&mut self, action: Activated, activation: &mut ActivationRequest<'_>) -> bool {
        match action.action.as_str() {
            SidebarLayout::BACK => return self.act(Do::Back, activation),
            SidebarLayout::FORWARD => return self.act(Do::Forward, activation),
            _ => {}
        }
        let Some(what) = action.of() else {
            return false;
        };
        match (what, action.value.clone()) {
            (Do::Place, Some(Value::Index(i))) => {
                if let Some(path) = self.places.get(i).and_then(Place::path) {
                    let path = path.to_owned();
                    // The Trash of someone who has thrown nothing away yet.
                    if path == trash_files(&self.sources) {
                        let _ = std::fs::create_dir_all(&path);
                    }
                    self.folder.go(path);
                }
            }
            (Do::Breadcrumb, Some(Value::Index(i))) => {
                if let Some(path) = PathBar::locations(&self.folder.path).into_iter().nth(i) {
                    self.folder.go(path);
                }
            }
            (Do::Cursor, Some(Value::Index(i))) => self.folder.pick(i, i, [i].into()),
            (
                Do::Pick,
                Some(Value::Selection {
                    cursor,
                    anchor,
                    indices,
                }),
            ) => {
                self.folder.pick(cursor, anchor, indices);
            }
            (Do::OpenRow, Some(Value::Index(i))) if !self.in_trash() => {
                if let Some(path) = self.folder.rows.get(i).map(|e| e.path.clone()) {
                    let picked = self.picked();
                    let several = picked.len() > 1 && picked.contains(&path);
                    self.open_paths(if several {
                        &picked
                    } else {
                        std::slice::from_ref(&path)
                    });
                }
            }
            (Do::Search, Some(Value::Text(query))) => self.folder.search(query),
            (Do::More, Some(Value::Index(i))) => return self.chosen_from_menu(i, activation),
            (what, _) => return self.act(what, activation),
        }
        true
    }

    fn dialog(&self) -> Option<WindowDialog<Self>> {
        let (what, ..) = self.naming.as_ref()?;
        let (title, field, go) = match what {
            Naming::Folder => (t("new_folder"), t("folder_name"), t("create")),
            Naming::File(_) => (t("rename"), t("new_name"), t("rename")),
        };
        Some(
            WindowDialog::new("more", title)
                .content(move |app: &App, _| {
                    let (name, wrong) = app
                        .naming
                        .as_ref()
                        .map_or(("", None), |(_, name, wrong)| (name, *wrong));
                    nk::column![
                        nk::Entry::new("name", field, Do::Name, name).placeholder(field),
                        wrong.map(|w| nk::InlineFeedback::error("wrong", t(w)).for_field("name")),
                    ]
                    .gap(Space::S2)
                    .into()
                })
                .changed(|app, action| {
                    let here = app.folder.path.clone();
                    if let (Some(text), Some((what, name, wrong))) =
                        (action.text(), &mut app.naming)
                    {
                        *name = text.into();
                        let to = here.join(text);
                        let same = matches!(what, Naming::File(from) if *from == to);
                        *wrong = if text.is_empty() || same {
                            None
                        } else if !ops::valid_name(text) {
                            Some("bad_name")
                        } else {
                            to.symlink_metadata().is_ok().then_some("taken")
                        };
                    }
                })
                .buttons(move |app| {
                    let ready = (app.naming.as_ref())
                        .is_some_and(|(_, name, wrong)| !name.is_empty() && wrong.is_none());
                    vec![
                        DialogButton::cancel("cancel", t("cancel")),
                        DialogButton::accept("ok", go).enabled(ready),
                    ]
                })
                .answered(|app, answer| match answer {
                    DialogAnswer::Button(id) if id == "ok" => app.name_it(),
                    _ => app.naming = None,
                }),
        )
    }

    fn poll_interval_ms(&self) -> u32 {
        if self.folder.busy() || self.pictures.pending() {
            16
        } else if self.job.is_some() {
            100
        } else {
            1000
        }
    }

    fn poll(&mut self) -> bool {
        let mut changed = self.folder.poll();
        if let Some(job) = &self.job {
            changed |= job.moving.is_some();
            if let Some(outcome) = job.poll() {
                self.job = None;
                self.finished(outcome);
                changed = true;
            }
        }
        changed
    }

    fn update_window(&mut self, host: &mut Window, size: (u32, u32), _: bool) -> bool {
        let before = (self.columns(), self.page_width() < ROOMY, self.viewport);
        (self.width, self.height) = (size.0.into(), size.1.into());
        self.viewport = host.scroll_window(&FileList::scroll_key(&self.list_key()));
        let pictures = self.pictures.update(&self.wanted_pictures());
        if pictures {
            host.set_pictures(self.pictures.rasters());
        }
        pictures || before != (self.columns(), self.page_width() < ROOMY, self.viewport)
    }
}

fn window() -> WindowOptions<'static> {
    WindowOptions::new("nidara-files", t("app"), (940, 620))
}

fn main() {
    // A folder to open, as a path or as its address.
    let start = std::env::args_os().nth(1).map(PathBuf::from).and_then(|p| {
        let path = match p.to_str().and_then(|s| s.strip_prefix("file://")) {
            Some(address) => ops::decode(address),
            None => p,
        };
        path.canonicalize().ok().filter(|p| p.is_dir())
    });
    let run = Sources::user()
        .map_err(|e| e.to_string())
        .and_then(|sources| nk::run_window(window(), |_| App::new(sources, start)));
    if let Err(e) = run {
        eprintln!("nidara-files: {e}");
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests;
