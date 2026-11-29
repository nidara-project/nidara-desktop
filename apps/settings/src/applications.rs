// SPDX-License-Identifier: GPL-3.0-or-later
//! The Apps pages on AppWindow (#1103 8h): the hub that leads to each of them, Startup apps
//! with its picker, and Default apps. What opens at login is Applications1's XDG autostart
//! preference (`session/daemon/src/applications/A2.md`): one switch per app, kept by the
//! service, run by the session's own XDG autostart at the next login. Which app opens each
//! kind of file or link is the service's too (`DefaultApps`, `SetDefaultApp`): its categories
//! and their content types live in `session/daemon/src/applications/defaults.rs`, so this page
//! names them and the service decides what each one means. The catalogue and the icons are
//! read through the shared reader (`nk_platform::applications`), on a connection of this
//! page's.
use crate::exports::Exports;
use nk::{Activated, Node, Space, Type, TypeScale, Weight};
use nk_platform::applications::{
    self as service, Snapshot, Update, dict, flag, number, records, text,
};
use nk_render::Raster;
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    sync::{
        Arc,
        mpsc::{self, Receiver, Sender},
    },
    time::Duration,
};
use zbus::blocking::Connection;

/// The hub: a row for each Apps subpage this window draws.
pub const PAGE: &str = "apps";
pub const STARTUP: &str = "apps/autostart";
/// Startup apps' picker: in the history like a page, under Apps in the sidebar.
pub const ADD: &str = "apps/autostart/add";
pub const DEFAULTS: &str = "apps/default";
const PREFIX: &str = "apps:";
const SEARCH: &str = "apps:search";
/// App icons are drawn at this size and asked for at twice it, for a scale-2 output.
const ICON: f64 = 32.;
const ICON_SCALE: f64 = 2.;

/// Whether `page` is one of those this module draws with its catalogue.
pub fn reads_catalogue(page: Option<&str>) -> bool {
    matches!(page, Some(STARTUP | ADD | DEFAULTS))
}

/// Default apps' groups and their categories, by the service's category names, in the order
/// the page shows them.
/// A category's name at the service, and its title and details on the page.
type Entry = (&'static str, &'static str, &'static str);

const GROUPS: &[(&str, &[Entry])] = &[
    (
        "settings.defaultapps.group.web",
        &[
            (
                "browser",
                "settings.defaultapps.browser",
                "settings.defaultapps.browser.desc",
            ),
            (
                "email",
                "settings.defaultapps.email",
                "settings.defaultapps.email.desc",
            ),
        ],
    ),
    (
        "settings.defaultapps.group.media",
        &[
            (
                "files",
                "settings.defaultapps.files",
                "settings.defaultapps.files.desc",
            ),
            (
                "images",
                "settings.defaultapps.images",
                "settings.defaultapps.images.desc",
            ),
            (
                "video",
                "settings.defaultapps.video",
                "settings.defaultapps.video.desc",
            ),
            (
                "music",
                "settings.defaultapps.music",
                "settings.defaultapps.music.desc",
            ),
            (
                "pdf",
                "settings.defaultapps.pdf",
                "settings.defaultapps.pdf.desc",
            ),
            (
                "archive",
                "settings.defaultapps.archive",
                "settings.defaultapps.archive.desc",
            ),
        ],
    ),
    (
        "settings.defaultapps.group.text",
        &[
            (
                "editor",
                "settings.defaultapps.editor",
                "settings.defaultapps.editor.desc",
            ),
            (
                "calendar",
                "settings.defaultapps.calendar",
                "settings.defaultapps.calendar.desc",
            ),
        ],
    ),
];

#[derive(Clone, Debug, Default, PartialEq)]
struct App {
    id: String,
    name: String,
    generation: u64,
    /// Offered where a person picks an app: shown in the app grid, and it can be opened.
    listed: bool,
    /// A kind the session cannot start at login yet: D-Bus activated, in a terminal, or a
    /// Flatpak or Snap (A2.md, "XDG autostart preference ownership").
    unsupported: bool,
    /// SetAutostart may change it now.
    available: bool,
    /// An entry asks for it at login, whether or not it applies to this desktop.
    preference: bool,
    /// That entry applies to this desktop (OnlyShowIn and NotShowIn).
    applies: bool,
    /// Where it is installed from: `flatpak` and `snap` tell two apps of one name apart.
    origin: String,
}

/// A kind of file or link and the app that opens it, as the service answers.
#[derive(Clone, Debug, Default, PartialEq)]
struct Category {
    id: String,
    /// What opens it now; empty when the service names none.
    default: String,
    /// The apps a person may choose, by desktop ID.
    candidates: Vec<String>,
}

#[derive(Clone, Debug, PartialEq)]
struct Catalogue {
    owner: String,
    epoch: u64,
    revision: u64,
    /// The service offers SetAutostart at all.
    writable: bool,
    /// The service offers SetDefaultApp at all.
    choosable: bool,
    apps: Vec<App>,
    categories: Vec<Category>,
}

fn catalogue(snapshot: &Snapshot) -> Catalogue {
    let apps = snapshot
        .apps
        .iter()
        .map(|a| {
            let start = dict(a, "Autostart").unwrap_or_default();
            App {
                id: text(a, "DesktopId"),
                name: text(a, "Name"),
                generation: number(a, "Generation"),
                listed: flag(a, "Visible") && flag(a, "Launchable"),
                unsupported: flag(a, "DBusActivatable")
                    || flag(a, "Terminal")
                    || matches!(text(a, "Origin").as_str(), "flatpak" | "snap"),
                available: flag(&start, "Available") && flag(&start, "Writable"),
                preference: flag(&start, "PreferenceEnabled"),
                applies: flag(&start, "AppliesToDesktop"),
                origin: text(a, "Origin"),
            }
        })
        .filter(|a| !a.id.is_empty() && !a.name.is_empty())
        .collect();
    let categories = records(&snapshot.state, "DefaultApps")
        .iter()
        .map(|r| Category {
            id: text(r, "Category"),
            default: text(r, "Default"),
            candidates: r
                .get("Candidates")
                .and_then(|v| v.try_clone().ok())
                .and_then(|v| Vec::<String>::try_from(v).ok())
                .unwrap_or_default(),
        })
        .filter(|c| !c.id.is_empty())
        .collect();
    Catalogue {
        owner: snapshot.owner.clone(),
        epoch: snapshot.epoch,
        revision: snapshot.revision,
        writable: snapshot.can("autostart"),
        choosable: snapshot.can("default-apps"),
        apps,
        categories,
    }
}

struct Client {
    conn: Connection,
    catalogues: Receiver<Option<Catalogue>>,
    replies: Receiver<Reply>,
    send: Sender<Reply>,
    asks: Sender<Ask>,
    art: Receiver<Art>,
}

struct Reply {
    owner: String,
    epoch: u64,
    asked: Asked,
    sequence: u64,
    result: Result<(), String>,
}

/// What a reply answers.
#[derive(Clone, Debug, PartialEq)]
enum Asked {
    /// Whether this app opens at login.
    Autostart(String),
    /// Which app opens this category.
    Default(String),
}

struct Ask {
    owner: String,
    epoch: u64,
    id: String,
    generation: u64,
}

struct Art {
    owner: String,
    epoch: u64,
    id: String,
    generation: u64,
    raster: Option<Arc<Raster>>,
}

impl Client {
    fn connect() -> Result<Self, String> {
        let conn = service::connect()?;
        let (tx, catalogues) = mpsc::channel();
        let read = conn.clone();
        std::thread::spawn(move || {
            service::watch(read, |update| {
                tx.send(match update {
                    Update::Snapshot(snapshot) => Some(catalogue(&snapshot)),
                    Update::Unavailable(_) => None,
                })
                .is_ok()
            });
        });
        let (asks, asked) = mpsc::channel::<Ask>();
        let (drawn, art) = mpsc::channel();
        let icons = conn.clone();
        std::thread::spawn(move || {
            for ask in asked {
                let raster = icon(&icons, &ask).map(Arc::new);
                let answer = Art {
                    owner: ask.owner,
                    epoch: ask.epoch,
                    id: ask.id,
                    generation: ask.generation,
                    raster,
                };
                if drawn.send(answer).is_err() {
                    return;
                }
            }
        });
        let (send, replies) = mpsc::channel();
        Ok(Self {
            conn,
            catalogues,
            replies,
            send,
            asks,
            art,
        })
    }

    fn set(&self, catalogue: &Catalogue, app: &App, sequence: u64, enabled: bool) {
        let (id, generation) = (app.id.clone(), app.generation);
        self.ask(
            catalogue,
            Asked::Autostart(id.clone()),
            sequence,
            move |conn, owner, epoch| {
                service::call_at::<_, HashMap<String, zbus::zvariant::OwnedValue>>(
                    conn,
                    owner,
                    "SetAutostart",
                    &(epoch, id.as_str(), generation, enabled),
                )
            },
        );
    }

    fn choose(&self, catalogue: &Catalogue, category: &str, app: (String, u64), sequence: u64) {
        let category = category.to_owned();
        let (id, generation) = app;
        self.ask(
            catalogue,
            Asked::Default(category.clone()),
            sequence,
            move |conn, owner, epoch| {
                service::call_at::<_, HashMap<String, zbus::zvariant::OwnedValue>>(
                    conn,
                    owner,
                    "SetDefaultApp",
                    &(epoch, category.as_str(), id.as_str(), generation),
                )
            },
        );
    }

    /// Asks the service on a thread of its own, and answers on the replies channel.
    fn ask<T>(
        &self,
        catalogue: &Catalogue,
        asked: Asked,
        sequence: u64,
        call: impl FnOnce(&Connection, &str, u64) -> Result<T, String> + Send + 'static,
    ) {
        let conn = self.conn.clone();
        let send = self.send.clone();
        let (owner, epoch) = (catalogue.owner.clone(), catalogue.epoch);
        std::thread::spawn(move || {
            let result = call(&conn, &owner, epoch).map(drop);
            let _ = send.send(Reply {
                owner,
                epoch,
                asked,
                sequence,
                result,
            });
        });
    }
}

impl Drop for Client {
    fn drop(&mut self) {
        // Ends the watch and its subscriptions with the page.
        let _ = self.conn.clone().close();
    }
}

/// One app's art at the page's size; a service too busy to decode now is asked again shortly.
fn icon(conn: &Connection, ask: &Ask) -> Option<Raster> {
    let (logical, scale) = service::icon_request(ICON, ICON_SCALE);
    for _ in 0..20 {
        match service::get_icon(
            conn,
            &ask.owner,
            ask.epoch,
            &ask.id,
            ask.generation,
            logical,
            scale,
        ) {
            Ok(art) => return art.raster(),
            Err(service::IconError::Unavailable) => return None,
            Err(service::IconError::Busy | service::IconError::Retry) => {
                std::thread::sleep(Duration::from_millis(100))
            }
        }
    }
    None
}

/// A change asked of the service and not yet seen in a snapshot: shown as asked meanwhile.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Pending {
    wanted: bool,
    sequence: u64,
    /// Answered at this revision: the next snapshot says what is true.
    answered: Option<u64>,
}

/// A default app asked of the service and not yet seen in a snapshot: shown as chosen meanwhile.
#[derive(Clone, Debug, PartialEq)]
struct Choice {
    app: String,
    sequence: u64,
    /// Answered at this revision: the next snapshot says what is true.
    answered: Option<u64>,
}

/// What a press on these pages asks of the window.
#[derive(Debug, PartialEq)]
pub enum Effect {
    None,
    Redraw,
    /// An app was added from the picker: back to the list it was added to.
    Added,
}

#[derive(Default)]
pub struct Applications {
    client: Option<Client>,
    catalogue: Option<Catalogue>,
    /// The first answer from the reader came: a snapshot, or that there is none.
    loaded: bool,
    pending: BTreeMap<String, Pending>,
    /// By category.
    choosing: BTreeMap<String, Choice>,
    sequence: u64,
    error: Option<&'static str>,
    /// Default apps' own: a failed choice is not Startup apps' to show.
    default_error: Option<&'static str>,
    query: String,
    art: HashMap<(String, u64), Arc<Raster>>,
    asked: HashSet<(String, u64)>,
}

impl Applications {
    pub fn visit(&mut self) {
        match Client::connect() {
            Ok(client) => self.client = Some(client),
            Err(error) => {
                self.loaded = true;
                eprintln!("nidara-settings-view: Applications1 connection failed: {error}");
            }
        }
    }

    /// Whether there is anything new to draw on `page`.
    pub fn poll(&mut self, page: Option<&str>) -> bool {
        let Some(client) = &self.client else {
            return false;
        };
        let mut changed = false;
        let latest = client.catalogues.try_iter().last();
        let replies: Vec<_> = client.replies.try_iter().collect();
        let art: Vec<_> = client.art.try_iter().collect();
        if let Some(latest) = latest {
            self.loaded = true;
            if self
                .catalogue
                .as_ref()
                .zip(latest.as_ref())
                .is_none_or(|(a, b)| a.owner != b.owner || a.epoch != b.epoch)
            {
                // Another service generation: nothing asked of the old one is answered here,
                // and its generations of art are not this one's.
                self.pending.clear();
                self.choosing.clear();
                self.art.clear();
                self.asked.clear();
                self.error = None;
                self.default_error = None;
            }
            self.catalogue = latest;
            changed = true;
        }
        for reply in replies {
            if self.answer(reply) {
                changed = true;
            }
        }
        self.settle();
        for a in art {
            if self.current(&a.owner, a.epoch)
                && let Some(raster) = a.raster
            {
                self.art.insert((a.id, a.generation), raster);
                changed = true;
            }
        }
        self.ask_icons(page);
        changed
    }

    /// Takes the service's answer to a change still asked; whether there is anything to draw.
    fn answer(&mut self, reply: Reply) -> bool {
        if !self.current(&reply.owner, reply.epoch) {
            return false;
        }
        let revision = self.catalogue.as_ref().map_or(0, |c| c.revision);
        match &reply.asked {
            Asked::Autostart(id) => {
                if self.pending.get(id).map(|p| p.sequence) != Some(reply.sequence) {
                    return false;
                }
                match reply.result {
                    Ok(()) => {
                        if let Some(p) = self.pending.get_mut(id) {
                            p.answered = Some(revision);
                        }
                    }
                    Err(error) => {
                        self.pending.remove(id);
                        eprintln!("nidara-settings-view: SetAutostart failed: {error}");
                        self.error = Some("settings.autostart.error");
                    }
                }
            }
            Asked::Default(category) => {
                if self.choosing.get(category).map(|c| c.sequence) != Some(reply.sequence) {
                    return false;
                }
                match reply.result {
                    Ok(()) => {
                        if let Some(c) = self.choosing.get_mut(category) {
                            c.answered = Some(revision);
                        }
                    }
                    Err(error) => {
                        self.choosing.remove(category);
                        eprintln!("nidara-settings-view: SetDefaultApp failed: {error}");
                        self.default_error = Some("settings.defaultapps.error");
                    }
                }
            }
        }
        true
    }

    /// An answered change is settled once the snapshot shows it, or once one newer than the
    /// answer says what is true instead. The service publishes before it answers, so the
    /// snapshot may already show it when the answer comes.
    fn settle(&mut self) {
        let Some(c) = &self.catalogue else {
            return;
        };
        self.pending.retain(|id, p| match p.answered {
            None => true,
            Some(at) => {
                c.revision <= at
                    && c.apps
                        .iter()
                        .find(|a| &a.id == id)
                        .is_some_and(|a| a.preference != p.wanted)
            }
        });
        self.choosing
            .retain(|category, choice| match choice.answered {
                None => true,
                Some(at) => {
                    c.revision <= at
                        && c.categories
                            .iter()
                            .find(|k| &k.id == category)
                            .is_some_and(|k| k.default != choice.app)
                }
            });
    }

    fn current(&self, owner: &str, epoch: u64) -> bool {
        self.catalogue
            .as_ref()
            .is_some_and(|c| c.owner == owner && c.epoch == epoch)
    }

    /// Asks once for the art of every app `page` shows.
    fn ask_icons(&mut self, page: Option<&str>) {
        let (Some(client), Some(c)) = (&self.client, &self.catalogue) else {
            return;
        };
        let shown = match page {
            Some(STARTUP) => self.starting(),
            Some(ADD) => self.offered(),
            Some(DEFAULTS) => c
                .categories
                .iter()
                .filter_map(|k| {
                    let chosen = self.chosen(k);
                    c.apps.iter().find(|a| a.id == chosen)
                })
                .collect(),
            _ => return,
        };
        let new: Vec<(String, u64)> = shown
            .into_iter()
            .map(|app| (app.id.clone(), app.generation))
            .filter(|key| !self.asked.contains(key))
            .collect();
        for (id, generation) in new {
            let ask = Ask {
                owner: c.owner.clone(),
                epoch: c.epoch,
                id: id.clone(),
                generation,
            };
            if client.asks.send(ask).is_err() {
                return;
            }
            self.asked.insert((id, generation));
        }
    }

    /// Every picture the shown page names, by the id its node names.
    pub fn pictures(&self) -> HashMap<String, Arc<Raster>> {
        self.art
            .iter()
            .map(|((id, generation), raster)| (picture(id, *generation), raster.clone()))
            .collect()
    }

    /// Whether the app opens at login, as asked if a change is under way.
    fn starts(&self, app: &App) -> bool {
        match self.pending.get(&app.id) {
            Some(p) => p.wanted,
            None => app.preference && app.applies,
        }
    }

    /// The apps that open at login, by name.
    fn starting(&self) -> Vec<&App> {
        let mut apps: Vec<_> = self
            .catalogue
            .iter()
            .flat_map(|c| &c.apps)
            .filter(|a| self.starts(a))
            .collect();
        apps.sort_by_cached_key(|a| fold(&a.name));
        apps
    }

    /// The apps the picker offers for the search, by name: those not opening at login yet.
    fn offered(&self) -> Vec<&App> {
        let query = fold(self.query.trim());
        let mut apps: Vec<_> = self
            .catalogue
            .iter()
            .flat_map(|c| &c.apps)
            .filter(|a| a.listed && !self.starts(a))
            .filter(|a| query.is_empty() || fold(&a.name).contains(&query))
            .collect();
        apps.sort_by_cached_key(|a| fold(&a.name));
        apps
    }

    pub fn activate(&mut self, activated: &Activated) -> Effect {
        if activated.action == SEARCH {
            if let Some(nk::Value::Text(text)) = &activated.value {
                self.query = text.clone();
                return Effect::Redraw;
            }
            return Effect::None;
        }
        let Some(action) = activated.action.strip_prefix(PREFIX) else {
            return Effect::None;
        };
        let mut fields = action.split('|');
        let [Some(owner), Some(epoch), Some(verb), Some(id)] =
            std::array::from_fn(|_| fields.next())
        else {
            return Effect::None;
        };
        let (Some(c), Some(client)) = (&self.catalogue, &self.client) else {
            return Effect::None;
        };
        if fields.next().is_some() || owner != c.owner || epoch.parse::<u64>() != Ok(c.epoch) {
            return Effect::None;
        }
        if verb == "default" {
            return self.choose(id, activated.value.as_ref());
        }
        if !c.writable || self.pending.contains_key(id) {
            return Effect::None;
        }
        let Some(app) = c.apps.iter().find(|a| a.id == id && a.available) else {
            return Effect::None;
        };
        let wanted = match verb {
            "add" if !self.starts(app) && app.listed => true,
            "remove" if self.starts(app) => false,
            _ => return Effect::None,
        };
        self.sequence += 1;
        client.set(c, app, self.sequence, wanted);
        self.pending.insert(
            app.id.clone(),
            Pending {
                wanted,
                sequence: self.sequence,
                answered: None,
            },
        );
        self.error = None;
        if wanted {
            self.query.clear();
            Effect::Added
        } else {
            Effect::Redraw
        }
    }

    /// What opens `category` now, as chosen if a choice is under way.
    fn chosen<'a>(&'a self, category: &'a Category) -> &'a str {
        self.choosing
            .get(&category.id)
            .map_or(category.default.as_str(), |c| c.app.as_str())
    }

    /// The apps `category` offers, by name, and whether the list starts with None: nothing
    /// opens it now that a person could choose again.
    fn choices<'a>(&'a self, c: &'a Catalogue, category: &'a Category) -> (bool, Vec<&'a App>) {
        let mut apps: Vec<&App> = category
            .candidates
            .iter()
            .filter_map(|id| c.apps.iter().find(|a| &a.id == id))
            .collect();
        apps.sort_by_cached_key(|a| (fold(&a.name), a.id.clone()));
        let chosen = self.chosen(category);
        (!apps.iter().any(|a| a.id == chosen), apps)
    }

    /// A choice from a category's list: asks the service for it, and shows it as chosen.
    fn choose(&mut self, category: &str, value: Option<&nk::Value>) -> Effect {
        let (Some(c), Some(client)) = (&self.catalogue, &self.client) else {
            return Effect::None;
        };
        let (Some(k), Some(nk::Value::Index(index))) =
            (c.categories.iter().find(|k| k.id == category), value)
        else {
            return Effect::None;
        };
        if !c.choosable || self.choosing.contains_key(category) {
            return Effect::None;
        }
        let (none, apps) = self.choices(c, k);
        let Some(app) = index
            .checked_sub(usize::from(none))
            .and_then(|i| apps.get(i))
        else {
            return Effect::None;
        };
        if app.id == self.chosen(k) {
            return Effect::None;
        }
        let app = (app.id.clone(), app.generation);
        self.sequence += 1;
        client.choose(c, category, app.clone(), self.sequence);
        self.choosing.insert(
            category.to_owned(),
            Choice {
                app: app.0,
                sequence: self.sequence,
                answered: None,
            },
        );
        self.default_error = None;
        Effect::Redraw
    }

    /// Default apps: each kind of file or link, the app that opens it, and the others to choose.
    pub fn default_rows(&self, types: &TypeScale, e: &Exports) -> Result<Vec<Node>, String> {
        let Some(c) = &self.catalogue else {
            return Ok(vec![self.status(types, e)?]);
        };
        let mut rows = Vec::new();
        if let Some(error) = self.default_error {
            rows.push(label("apps/default/error", error, types, e)?);
        }
        for (group, categories) in GROUPS {
            let short = group.rsplit('.').next().unwrap_or(group);
            let mut body = Vec::new();
            for (id, title, details) in *categories {
                if let Some(k) = c.categories.iter().find(|k| k.id == *id) {
                    body.push(self.category_row(
                        c,
                        k,
                        e.text(title)?,
                        e.text(details)?,
                        types,
                        e,
                    )?);
                }
            }
            if body.is_empty() {
                continue;
            }
            rows.push(
                nk::Label::new(
                    format!("apps/default/{short}/title"),
                    e.text(group)?,
                    types.style(Type::Body, Weight::Medium),
                )
                .into(),
            );
            rows.push(
                nk::Group::new(
                    format!("apps/default/{short}"),
                    nk::Column::new(format!("apps/default/{short}/rows"), body),
                )
                .into(),
            );
        }
        if rows.is_empty() {
            rows.push(label(
                "apps/default/empty",
                "settings.defaultapps.empty",
                types,
                e,
            )?);
        }
        Ok(rows)
    }

    fn category_row(
        &self,
        c: &Catalogue,
        k: &Category,
        title: &str,
        details: &str,
        types: &TypeScale,
        e: &Exports,
    ) -> Result<Node, String> {
        let key = format!("apps/default/{}", k.id);
        let (none, apps) = self.choices(c, k);
        let chosen = self.chosen(k);
        let mut options = Vec::with_capacity(apps.len() + 1);
        if none {
            options.push(e.text("settings.defaultapps.none")?.to_owned());
        }
        options.extend(apps.iter().map(|a| shown_name(a, &apps)));
        let index = apps
            .iter()
            .position(|a| a.id == chosen)
            .map_or(0, |i| i + usize::from(none));
        let choice = nk::DropDown::new(
            format!("{key}/choice"),
            title,
            action(c, "default", &k.id),
            options,
            index,
        )
        .enabled(
            c.choosable && !self.choosing.contains_key(&k.id) && apps.len() + usize::from(none) > 1,
        );
        let mut row = nk::ListRow::new(
            key.as_str(),
            title,
            types.style(Type::Body, Weight::Regular),
        )
        .subtitle(details, types.style(Type::Small, Weight::Regular))
        .trailing(choice);
        if let Some(app) = apps.iter().find(|a| a.id == chosen) {
            row = row.leading(
                nk::Image::new(
                    format!("{key}/icon"),
                    picture(&app.id, app.generation),
                    ICON,
                )
                .picture(),
            );
        }
        Ok(row.into())
    }

    /// Startup apps: what opens at login, each with Remove, and the way to add one.
    pub fn startup_rows(&self, types: &TypeScale, e: &Exports) -> Result<Vec<Node>, String> {
        let Some(c) = &self.catalogue else {
            return Ok(vec![self.status(types, e)?]);
        };
        let mut rows = Vec::new();
        if let Some(error) = self.error {
            rows.push(label("apps/startup/error", error, types, e)?);
        }
        let mut body = Vec::new();
        for app in self.starting() {
            let key = format!("apps/startup/{}", app.id);
            let remove = nk::Button::new(
                format!("{key}/remove"),
                e.text("settings.autostart.tooltip.remove")?,
                action(c, "remove", &app.id),
                types.style(Type::Body, Weight::Regular),
            )
            .enabled(c.writable && app.available && !self.pending.contains_key(&app.id));
            body.push(self.app_row(&key, app, "", Some(remove.into()), types));
        }
        if body.is_empty() {
            body.push(label(
                "apps/startup/empty",
                "settings.autostart.empty",
                types,
                e,
            )?);
        }
        rows.push(
            nk::Label::new(
                "apps/startup/title",
                e.text("settings.autostart.group.entries")?,
                types.style(Type::Body, Weight::Medium),
            )
            .into(),
        );
        rows.push(
            nk::Group::new(
                "apps/startup/group",
                nk::Column::new("apps/startup/rows", body),
            )
            .into(),
        );
        rows.push(
            nk::Label::new(
                "apps/startup/note",
                e.text("settings.autostart.next-login")?,
                types.style(Type::Small, Weight::Regular),
            )
            .ink(nk::Ink::Secondary)
            .into(),
        );
        rows.push(
            nk::Row::new(
                "apps/startup/actions",
                vec![
                    nk::Button::new(
                        "apps/startup/add",
                        e.text("settings.autostart.add-app")?,
                        format!("page:{ADD}"),
                        types.style(Type::Body, Weight::Regular),
                    )
                    .enabled(c.writable)
                    .into(),
                ],
            )
            .into(),
        );
        Ok(rows)
    }

    /// The picker: a search, and the apps it finds that do not open at login yet.
    pub fn picker_rows(&self, types: &TypeScale, e: &Exports) -> Result<Vec<Node>, String> {
        let Some(c) = &self.catalogue else {
            return Ok(vec![self.status(types, e)?]);
        };
        let mut rows = vec![
            nk::SearchEntry::new(
                "apps/add/search",
                e.text("settings.autostart.search")?,
                SEARCH,
                self.query.clone(),
                e.text("settings.autostart.search.clear")?,
            )
            .placeholder(e.text("settings.apps.entry.search")?)
            .into(),
        ];
        let mut body = Vec::new();
        for app in self.offered() {
            let key = format!("apps/add/{}", app.id);
            let why = if app.available {
                ""
            } else if app.unsupported {
                "settings.autostart.unsupported"
            } else if app.preference && !app.applies {
                "settings.autostart.other-desktops"
            } else {
                "settings.autostart.locked"
            };
            let details = if why.is_empty() { "" } else { e.text(why)? };
            let add = nk::Button::new(
                format!("{key}/add"),
                e.text("settings.autostart.add")?,
                action(c, "add", &app.id),
                types.style(Type::Body, Weight::Regular),
            )
            .appearance(nk::ButtonAppearance::Default)
            .enabled(c.writable && app.available && !self.pending.contains_key(&app.id));
            body.push(self.app_row(&key, app, details, Some(add.into()), types));
        }
        if body.is_empty() {
            body.push(label(
                "apps/add/empty",
                "settings.autostart.no-match",
                types,
                e,
            )?);
        }
        rows.push(nk::Group::new("apps/add/group", nk::Column::new("apps/add/rows", body)).into());
        Ok(rows)
    }

    fn status(&self, types: &TypeScale, e: &Exports) -> Result<Node, String> {
        label(
            "apps/status",
            if self.loaded {
                "settings.autostart.error.no-service"
            } else {
                "settings.autostart.loading"
            },
            types,
            e,
        )
    }

    fn app_row(
        &self,
        key: &str,
        app: &App,
        details: &str,
        control: Option<Node>,
        types: &TypeScale,
    ) -> Node {
        let mut row = nk::ListRow::new(key, &app.name, types.style(Type::Body, Weight::Regular))
            .leading(
                nk::Image::new(
                    format!("{key}/icon"),
                    picture(&app.id, app.generation),
                    ICON,
                )
                .picture(),
            );
        if !details.is_empty() {
            row = row.subtitle(details, types.style(Type::Small, Weight::Regular));
        }
        if let Some(control) = control {
            row =
                row.trailing(nk::Row::new(format!("{key}/actions"), vec![control]).gap(Space::S2));
        }
        row.into()
    }
}

/// An app's name in a list, told apart from another of the same name by where it comes from:
/// a Flatpak or a Snap says so, and two of one kind say their desktop IDs.
fn shown_name(app: &App, among: &[&App]) -> String {
    let kind = |a: &App| match a.origin.as_str() {
        "flatpak" => Some("Flatpak"),
        "snap" => Some("Snap"),
        _ => None,
    };
    let same: Vec<&&App> = among.iter().filter(|a| a.name == app.name).collect();
    if same.len() < 2 {
        return app.name.clone();
    }
    if same.iter().filter(|a| kind(a) == kind(app)).count() > 1 {
        return format!(
            "{} ({})",
            app.name,
            app.id.strip_suffix(".desktop").unwrap_or(&app.id)
        );
    }
    match kind(app) {
        Some(kind) => format!("{} ({kind})", app.name),
        None => app.name.clone(),
    }
}

fn picture(id: &str, generation: u64) -> String {
    format!("apps/icon/{generation}/{id}")
}

fn action(c: &Catalogue, verb: &str, id: &str) -> String {
    format!("{PREFIX}{}|{}|{verb}|{id}", c.owner, c.epoch)
}

/// What a search and a sort compare: lower case, without accents.
fn fold(text: &str) -> String {
    text.chars()
        .flat_map(char::to_lowercase)
        .map(|c| match c {
            'á' | 'à' | 'â' | 'ä' | 'ã' => 'a',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'í' | 'ì' | 'î' | 'ï' => 'i',
            'ó' | 'ò' | 'ô' | 'ö' | 'õ' => 'o',
            'ú' | 'ù' | 'û' | 'ü' => 'u',
            'ñ' => 'n',
            'ç' => 'c',
            c => c,
        })
        .collect()
}

fn label(key: &str, text: &str, types: &TypeScale, e: &Exports) -> Result<Node, String> {
    Ok(nk::Label::new(key, e.text(text)?, types.style(Type::Body, Weight::Regular)).into())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app(id: &str, name: &str, preference: bool) -> App {
        App {
            id: id.into(),
            name: name.into(),
            generation: 1,
            listed: true,
            unsupported: false,
            available: true,
            preference,
            applies: true,
            origin: "system".into(),
        }
    }

    fn shown(apps: Vec<App>) -> Applications {
        Applications {
            catalogue: Some(Catalogue {
                owner: ":1.7".into(),
                epoch: 2,
                revision: 5,
                writable: true,
                choosable: true,
                apps,
                categories: Vec::new(),
            }),
            loaded: true,
            ..Default::default()
        }
    }

    fn sample() -> Applications {
        let mut gnome = app("org.gnome.Nautilus.desktop", "Files", false);
        gnome.available = false;
        gnome.unsupported = true;
        let mut hidden = app("nm-applet.desktop", "Network applet", false);
        hidden.listed = false;
        shown(vec![
            app("org.signal.Signal.desktop", "Signal", true),
            app("firefox.desktop", "Firefox", false),
            app("ánima.desktop", "Ánima", false),
            gnome,
            hidden,
        ])
    }

    fn exports() -> (Exports, TypeScale) {
        let root = std::env::var_os("NK_SETTINGS_DATA")
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|| {
                std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                    .join("../../build/settings-data")
            });
        let e = Exports::load(&root).expect("generate settings-data before running Settings tests");
        let appearance = nk_platform::portal::Appearance {
            accent: [0., 136. / 255., 1.],
            dark: true,
            reduce_transparency: false,
            window_background: "tinted".into(),
            reduced_motion: false,
            font: "Inter 11".into(),
            text_scale: 1.,
        };
        let types = TypeScale::load(&e, &appearance).unwrap();
        (e, types)
    }

    fn pressed(action: String) -> Activated {
        Activated {
            key: "k".into(),
            action,
            value: None,
        }
    }

    #[test]
    fn startup_apps_lists_what_opens_at_login_and_the_picker_the_rest() {
        let (e, types) = exports();
        let a = sample();
        let list = format!("{:?}", a.startup_rows(&types, &e).unwrap());
        assert!(list.contains("Signal") && list.contains("|remove|org.signal.Signal.desktop"));
        assert!(!list.contains("Firefox"));
        assert!(list.contains(&format!("page:{ADD}")));
        let picker = format!("{:?}", a.picker_rows(&types, &e).unwrap());
        assert!(picker.contains("|add|firefox.desktop") && !picker.contains("Signal"));
        assert!(
            !picker.contains("Network applet"),
            "not offered where apps are picked"
        );
        // Offered, but not addable yet: it says why.
        assert!(picker.contains("Files") && picker.contains("open at login yet"));
        // By name, ignoring accents: Ánima before Files before Firefox.
        let at = |name: &str| picker.find(name).unwrap();
        assert!(at("Ánima") < at("Files") && at("Files") < at("Firefox"));
    }

    #[test]
    fn the_search_ignores_case_and_accents() {
        let (e, types) = exports();
        let mut a = sample();
        a.activate(&Activated {
            key: "k".into(),
            action: SEARCH.into(),
            value: Some(nk::Value::Text("ANIMA".into())),
        });
        let picker = format!("{:?}", a.picker_rows(&types, &e).unwrap());
        assert!(picker.contains("Ánima") && !picker.contains("Firefox"));
    }

    #[test]
    fn a_change_shows_as_asked_until_a_snapshot_says_what_is_true() {
        let mut a = sample();
        let firefox = a.catalogue.as_ref().unwrap().apps[1].clone();
        // No client: nothing is asked of a service that is not there.
        assert_eq!(
            a.activate(&pressed(action(
                a.catalogue.as_ref().unwrap(),
                "add",
                &firefox.id
            ))),
            Effect::None
        );
        a.pending.insert(
            firefox.id.clone(),
            Pending {
                wanted: true,
                sequence: 1,
                answered: Some(5),
            },
        );
        assert!(a.starting().iter().any(|app| app.id == firefox.id));
        assert!(!a.offered().iter().any(|app| app.id == firefox.id));
        // A newer snapshot that says otherwise is the truth.
        a.catalogue.as_mut().unwrap().revision = 6;
        a.settle();
        assert!(a.pending.is_empty());
        assert!(!a.starting().iter().any(|app| app.id == firefox.id));
    }

    #[test]
    fn a_press_from_another_service_generation_does_nothing() {
        let mut a = sample();
        let stale = format!("{PREFIX}:1.7|1|remove|org.signal.Signal.desktop");
        assert_eq!(a.activate(&pressed(stale)), Effect::None);
        assert!(a.pending.is_empty());
    }

    /// Two image viewers, one of them twice (a Flatpak beside the package), and a browser.
    fn with_defaults() -> Applications {
        let mut flat = app("org.gnome.Loupe.desktop", "Image Viewer", false);
        flat.origin = "flatpak".into();
        let mut a = shown(vec![
            app("loupe.desktop", "Image Viewer", false),
            flat,
            app("gimp.desktop", "GIMP", false),
            app("firefox.desktop", "Firefox", false),
        ]);
        let c = a.catalogue.as_mut().unwrap();
        c.categories = vec![
            Category {
                id: "images".into(),
                default: "loupe.desktop".into(),
                candidates: vec![
                    "gimp.desktop".into(),
                    "loupe.desktop".into(),
                    "org.gnome.Loupe.desktop".into(),
                ],
            },
            Category {
                id: "browser".into(),
                default: String::new(),
                candidates: vec!["firefox.desktop".into()],
            },
        ];
        a
    }

    fn picked(category: &str, index: usize) -> Activated {
        Activated {
            key: "k".into(),
            action: format!("{PREFIX}:1.7|2|default|{category}"),
            value: Some(nk::Value::Index(index)),
        }
    }

    #[test]
    fn default_apps_shows_each_category_with_the_app_that_opens_it() {
        let (e, types) = exports();
        let a = with_defaults();
        let page = format!("{:?}", a.default_rows(&types, &e).unwrap());
        // Grouped as the page always was, only categories the service names.
        assert!(page.contains(e.text("settings.defaultapps.group.web").unwrap()));
        assert!(page.contains(e.text("settings.defaultapps.images").unwrap()));
        assert!(!page.contains(e.text("settings.defaultapps.music").unwrap()));
        // By name; two of one name told apart by where they come from.
        assert!(page.contains("\"GIMP\", \"Image Viewer\", \"Image Viewer (Flatpak)\""));
        // What opens it now is the one shown, and its art leads the row.
        assert!(page.contains(&picture("loupe.desktop", 1)));
        // Nothing opens links yet: the list says None before the one app there is.
        assert!(page.contains(&format!(
            "\"{}\", \"Firefox\"",
            e.text("settings.defaultapps.none").unwrap()
        )));
        let a = shown(vec![]);
        let empty = format!("{:?}", a.default_rows(&types, &e).unwrap());
        assert!(empty.contains(e.text("settings.defaultapps.empty").unwrap()));
    }

    #[test]
    fn a_choice_shows_as_chosen_until_a_snapshot_says_what_is_true() {
        let mut a = with_defaults();
        // No client: nothing is asked of a service that is not there.
        assert_eq!(a.activate(&picked("images", 0)), Effect::None);
        let images = a.catalogue.as_ref().unwrap().categories[0].clone();
        a.choosing.insert(
            "images".into(),
            Choice {
                app: "gimp.desktop".into(),
                sequence: 1,
                answered: Some(5),
            },
        );
        assert_eq!(a.chosen(&images), "gimp.desktop");
        // The service publishes before it answers: the snapshot that shows it settles it.
        a.catalogue.as_mut().unwrap().categories[0].default = "gimp.desktop".into();
        a.settle();
        assert!(a.choosing.is_empty());
        // A newer snapshot that says otherwise is the truth.
        a.choosing.insert(
            "images".into(),
            Choice {
                app: "org.gnome.Loupe.desktop".into(),
                sequence: 2,
                answered: Some(5),
            },
        );
        a.catalogue.as_mut().unwrap().revision = 6;
        a.settle();
        assert!(a.choosing.is_empty());
        assert_eq!(
            a.chosen(&a.catalogue.as_ref().unwrap().categories[0]),
            "gimp.desktop"
        );
    }

    #[test]
    fn a_failed_choice_is_said_on_default_apps_only() {
        let mut a = with_defaults();
        a.choosing.insert(
            "images".into(),
            Choice {
                app: "gimp.desktop".into(),
                sequence: 3,
                answered: None,
            },
        );
        let reply = |sequence| Reply {
            owner: ":1.7".into(),
            epoch: 2,
            asked: Asked::Default("images".into()),
            sequence,
            result: Err("Invalid".into()),
        };
        // An answer to an older press changes nothing.
        assert!(!a.answer(reply(2)));
        assert!(a.choosing.contains_key("images"));
        assert!(a.answer(reply(3)));
        assert!(a.choosing.is_empty());
        assert_eq!(a.default_error, Some("settings.defaultapps.error"));
        assert_eq!(a.error, None);
        let (e, types) = exports();
        let startup = format!("{:?}", a.startup_rows(&types, &e).unwrap());
        assert!(!startup.contains(e.text("settings.defaultapps.error").unwrap()));
    }

    #[test]
    fn a_choice_from_another_service_generation_does_nothing() {
        let mut a = with_defaults();
        let stale = Activated {
            key: "k".into(),
            action: format!("{PREFIX}:1.7|1|default|images"),
            value: Some(nk::Value::Index(0)),
        };
        assert_eq!(a.activate(&stale), Effect::None);
        assert!(a.choosing.is_empty());
    }

    #[test]
    fn the_service_s_records_become_apps() {
        use zbus::zvariant::{OwnedValue, Value};
        let v = |x: Value<'_>| OwnedValue::try_from(x).unwrap();
        let start: HashMap<String, OwnedValue> = [
            ("Available", v(true.into())),
            ("Writable", v(true.into())),
            ("PreferenceEnabled", v(true.into())),
            ("AppliesToDesktop", v(false.into())),
        ]
        .into_iter()
        .map(|(k, x)| (k.to_owned(), x))
        .collect();
        let record: HashMap<String, OwnedValue> = [
            ("DesktopId", v("foot.desktop".into())),
            ("Name", v("Foot".into())),
            ("Generation", v(3u64.into())),
            ("Visible", v(true.into())),
            ("Launchable", v(true.into())),
            ("Terminal", v(false.into())),
            ("Origin", v("flatpak".into())),
            ("Autostart", v(Value::from(start))),
        ]
        .into_iter()
        .map(|(k, x)| (k.to_owned(), x))
        .collect();
        let category: HashMap<String, OwnedValue> = [
            ("Category", v("pdf".into())),
            ("Default", v("foot.desktop".into())),
            ("Candidates", v(Value::from(vec!["foot.desktop"]))),
        ]
        .into_iter()
        .map(|(k, x)| (k.to_owned(), x))
        .collect();
        let state: HashMap<String, OwnedValue> =
            [("DefaultApps".to_owned(), v(Value::from(vec![category])))]
                .into_iter()
                .collect();
        let snapshot = Snapshot {
            owner: ":1.7".into(),
            epoch: 2,
            revision: 5,
            capabilities: vec!["autostart".into(), "default-apps".into()],
            state,
            apps: vec![record],
            ..Default::default()
        };
        let c = catalogue(&snapshot);
        assert!(c.writable && c.choosable);
        assert_eq!(
            c.categories,
            vec![Category {
                id: "pdf".into(),
                default: "foot.desktop".into(),
                candidates: vec!["foot.desktop".into()],
            }]
        );
        let foot = &c.apps[0];
        assert_eq!((foot.id.as_str(), foot.generation), ("foot.desktop", 3));
        assert!(foot.listed && foot.unsupported && foot.available);
        assert!(foot.preference && !foot.applies);
    }
}
