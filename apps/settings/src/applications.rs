// SPDX-License-Identifier: GPL-3.0-or-later
//! The Apps pages on AppWindow (#1103 8h): the hub that leads to each of them, Startup apps
//! with its picker, Default apps, and Installed apps with a page for each app. What opens at login is Applications1's XDG autostart
//! preference (`session/daemon/src/applications/A2.md`): one switch per app, kept by the
//! service, run by the session's own XDG autostart at the next login. Which app opens each
//! kind of file or link is the service's too (`DefaultApps`, `SetDefaultApp`): its categories
//! and their content types live in `session/daemon/src/applications/defaults.rs`, so this page
//! names them and the service decides what each one means. An app's own icon is the service's
//! as well (`SetIconOverride`, `ResetIconOverride`, `IconOverrides`): this page picks the image
//! and the service decodes it, keeps it and draws it everywhere. The catalogue and the icons
//! are read through the shared reader (`nk_platform::applications`), on a connection of this
//! page's.
use crate::exports::Exports;
use crate::permissions::{Change, DECISIONS, Event, Facts, INSTALL, PORTAL, Portal, Watch};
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
/// Installed apps: every app a person opens, each leading to its own page.
pub const ICONS: &str = "apps/icons";
/// An app's own page is this and its desktop ID: in the history like a page, under Installed
/// apps in the sidebar.
const APP: &str = "apps/icons/";
/// The images an app's icon may be: what the service decodes.
pub const ICON_IMAGES: &[&str] = &["image/svg+xml", "image/png"];
const PREFIX: &str = "apps:";
const SEARCH: &str = "apps:search";
const ICONS_SEARCH: &str = "apps:icons-search";
/// App icons in lists are drawn at this size, and every icon is asked for at twice its size,
/// for a scale-2 output.
const ICON: f64 = 32.;
const ICON_SCALE: f64 = 2.;
/// An app's own page shows its icon larger: at this size in its header, and at `PREVIEW` where
/// it is changed, from the one picture.
const HEADER: f64 = 56.;
const PREVIEW: f64 = 40.;

/// Whether `page` is one of those this module draws with its catalogue.
pub fn reads_catalogue(page: Option<&str>) -> bool {
    matches!(page, Some(STARTUP | ADD | DEFAULTS | ICONS)) || page.and_then(app_of).is_some()
}

/// The page of the app `id`.
pub fn app_page(id: &str) -> String {
    format!("{APP}{id}")
}

/// The app whose page `page` is.
pub fn app_of(page: &str) -> Option<&str> {
    page.strip_prefix(APP).filter(|id| !id.is_empty())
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
    /// Where it is installed from: `flatpak` and `snap` tell two apps of one name apart, and
    /// a Flatpak is the one kind that runs sandboxed.
    origin: String,
    /// Its icon is one a person chose for it, which Restore takes away.
    own_icon: bool,
    /// Its Flatpak ID when it is a Flatpak: what its permissions are kept under.
    flatpak: String,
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
    /// The service offers Set/ResetIconOverride at all.
    icons_writable: bool,
    /// Its icons' revision: art asked for before a change is asked for again.
    icon_revision: u64,
    apps: Vec<App>,
    categories: Vec<Category>,
}

fn catalogue(snapshot: &Snapshot) -> Catalogue {
    let own: HashSet<String> = strings(snapshot.state.get("IconOverrides"))
        .into_iter()
        .collect();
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
                own_icon: own.contains(&text(a, "DesktopId")),
                flatpak: if text(a, "Origin") == "flatpak" {
                    text(a, "OriginId")
                } else {
                    String::new()
                },
            }
        })
        .filter(|a| !a.id.is_empty() && !a.name.is_empty())
        .collect();
    let categories = records(&snapshot.state, "DefaultApps")
        .iter()
        .map(|r| Category {
            id: text(r, "Category"),
            default: text(r, "Default"),
            candidates: strings(r.get("Candidates")),
        })
        .filter(|c| !c.id.is_empty())
        .collect();
    Catalogue {
        owner: snapshot.owner.clone(),
        epoch: snapshot.epoch,
        revision: snapshot.revision,
        writable: snapshot.can("autostart"),
        choosable: snapshot.can("default-apps"),
        icons_writable: snapshot.can("icon-overrides"),
        icon_revision: number(&snapshot.state, "IconRevision"),
        apps,
        categories,
    }
}

/// A list of strings (`as`) the service sent; none when it sent something else.
fn strings(value: Option<&zbus::zvariant::OwnedValue>) -> Vec<String> {
    value
        .and_then(|v| v.try_clone().ok())
        .and_then(|v| Vec::<String>::try_from(v).ok())
        .unwrap_or_default()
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
    /// This app's own icon.
    Icon(String),
}

struct Ask {
    owner: String,
    epoch: u64,
    id: String,
    generation: u64,
    /// Its logical size.
    size: u32,
}

struct Art {
    owner: String,
    epoch: u64,
    id: String,
    generation: u64,
    size: u32,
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
                    size: ask.size,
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

    /// Makes the image at `uri` the app's own icon, or with None takes its own icon away.
    fn icon(&self, catalogue: &Catalogue, app: &App, uri: Option<String>, sequence: u64) {
        let (id, generation) = (app.id.clone(), app.generation);
        self.ask(
            catalogue,
            Asked::Icon(id.clone()),
            sequence,
            move |conn, owner, epoch| match uri {
                Some(uri) => {
                    let source = HashMap::from([
                        ("Kind", zbus::zvariant::Value::from("file")),
                        ("Value", zbus::zvariant::Value::from(uri.as_str())),
                    ]);
                    service::call_at::<_, u64>(
                        conn,
                        owner,
                        "SetIconOverride",
                        &(epoch, id.as_str(), generation, source),
                    )
                }
                None => service::call_at::<_, u64>(
                    conn,
                    owner,
                    "ResetIconOverride",
                    &(epoch, id.as_str(), generation),
                ),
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

/// One app's art at its size; a service too busy to decode now is asked again shortly.
fn icon(conn: &Connection, ask: &Ask) -> Option<Raster> {
    let (logical, scale) = service::icon_request(f64::from(ask.size), ICON_SCALE);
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

/// An app's own icon asked of the service and not yet seen in a snapshot: shown as asked
/// meanwhile.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Iconing {
    /// Whether it will be an icon of the app's own.
    own: bool,
    sequence: u64,
    /// Answered at this revision: the next snapshot says what is true.
    answered: Option<u64>,
}

/// The permissions of the Flatpak whose page is shown, while it is.
struct Permissions {
    /// Its desktop ID.
    app: String,
    flatpak: String,
    /// None for an ID that is not a Flatpak's: nothing is read, and nothing shown.
    watch: Option<Watch>,
    /// None until the worker first reads them.
    facts: Option<Facts>,
    /// Asked and not yet read back, in the order asked.
    asked: Vec<(u64, Change)>,
    error: Option<&'static str>,
}

impl Permissions {
    /// What is true, with what was asked since laid over it in order.
    fn shown(&self) -> Option<Facts> {
        let mut f = self.facts.clone()?;
        for (_, c) in &self.asked {
            match *c {
                Change::Portal(p, d) => {
                    if let Some(x) = &mut f.portal {
                        x[PORTAL.iter().position(|q| *q == p).unwrap_or(0)] = d;
                    }
                }
                Change::Install(i, on) => {
                    if let Some(g) = &mut f.install {
                        g.effective[INSTALL.iter().position(|q| *q == i).unwrap_or(0)] = on;
                    }
                }
                Change::Reset => {
                    if let Some(g) = &mut f.install {
                        g.effective = g.declared;
                    }
                }
            }
        }
        Some(f)
    }

    /// A portal permission's change is under way.
    fn deciding(&self, p: Portal) -> bool {
        self.asked
            .iter()
            .any(|(_, c)| matches!(c, Change::Portal(q, _) if *q == p))
    }

    /// An install permission's change, or Restore, is under way: they write one file.
    fn granting(&self) -> bool {
        self.asked
            .iter()
            .any(|(_, c)| matches!(c, Change::Install(..) | Change::Reset))
    }

    /// Takes the worker's news; whether there is anything to draw.
    fn take(&mut self, events: Vec<Event>) -> bool {
        let changed = !events.is_empty();
        for event in events {
            match event {
                Event::Facts(f) => {
                    self.asked.retain(|(sequence, _)| *sequence > f.after);
                    self.facts = Some(f);
                }
                Event::Failed { .. } => self.error = Some("settings.apps.permissions.error"),
            }
        }
        changed
    }
}

/// What a press on these pages asks of the window.
#[derive(Debug, PartialEq)]
pub enum Effect {
    None,
    Redraw,
    /// An app was added from the picker: back to the list it was added to.
    Added,
    /// "Choose image…" for this app: the window opens the file chooser, and gives the image
    /// it answers to `icon_chosen`.
    ChooseIcon(String),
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
    /// By app.
    iconing: BTreeMap<String, Iconing>,
    /// An app page's own: an icon that could not be changed.
    icon_error: Option<&'static str>,
    query: String,
    /// Installed apps' own search.
    icons_query: String,
    /// By app, generation and logical size.
    art: HashMap<(String, u64, u32), Arc<Raster>>,
    asked: HashSet<(String, u64, u32)>,
    permissions: Option<Permissions>,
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
            self.adopt(latest);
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
                self.art.insert((a.id, a.generation, a.size), raster);
                changed = true;
            }
        }
        self.ask_icons(page);
        self.follow_permissions(page) || changed
    }

    /// Follows the permissions of the Flatpak whose page `page` is, and only while it is
    /// shown; whether there is anything new to draw.
    fn follow_permissions(&mut self, page: Option<&str>) -> bool {
        let wanted = page
            .and_then(app_of)
            .and_then(|id| self.catalogue.as_ref()?.apps.iter().find(|a| a.id == id))
            .filter(|a| !a.flatpak.is_empty())
            .map(|a| (a.id.clone(), a.flatpak.clone()));
        let mut changed = false;
        let following = self
            .permissions
            .as_ref()
            .map(|p| (p.app.clone(), p.flatpak.clone()));
        if following != wanted {
            self.permissions = wanted.map(|(app, flatpak)| Permissions {
                watch: Watch::start(&flatpak),
                app,
                flatpak,
                facts: None,
                asked: Vec::new(),
                error: None,
            });
            changed = true;
        }
        if let Some(p) = &mut self.permissions {
            let events = p.watch.as_ref().map(Watch::events).unwrap_or_default();
            changed |= p.take(events);
        }
        changed
    }

    /// The service's latest snapshot, or that there is none.
    fn adopt(&mut self, latest: Option<Catalogue>) {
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
            self.iconing.clear();
            self.art.clear();
            self.asked.clear();
            self.error = None;
            self.default_error = None;
            self.icon_error = None;
        } else if self
            .catalogue
            .as_ref()
            .zip(latest.as_ref())
            .is_some_and(|(a, b)| a.icon_revision != b.icon_revision)
        {
            // An icon changed, or the theme: what is shown is asked for again, and the old
            // art stays until the new comes, so nothing blinks.
            self.asked.clear();
        }
        self.catalogue = latest;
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
            Asked::Icon(id) => {
                if self.iconing.get(id).map(|i| i.sequence) != Some(reply.sequence) {
                    return false;
                }
                match reply.result {
                    Ok(()) => {
                        if let Some(i) = self.iconing.get_mut(id) {
                            i.answered = Some(revision);
                        }
                    }
                    Err(error) => {
                        self.iconing.remove(id);
                        eprintln!("nidara-settings-view: changing the icon failed: {error}");
                        self.icon_error = Some("settings.apps.icon.error");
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
        self.iconing.retain(|id, i| match i.answered {
            None => true,
            Some(at) => {
                c.revision <= at
                    && c.apps
                        .iter()
                        .find(|a| &a.id == id)
                        .is_some_and(|a| a.own_icon != i.own)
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
        let (shown, size) = match page {
            Some(STARTUP) => (self.starting(), ICON),
            Some(ADD) => (self.offered(), ICON),
            Some(ICONS) => (self.installed(), ICON),
            Some(DEFAULTS) => (
                c.categories
                    .iter()
                    .filter_map(|k| {
                        let chosen = self.chosen(k);
                        c.apps.iter().find(|a| a.id == chosen)
                    })
                    .collect(),
                ICON,
            ),
            Some(page) => match app_of(page) {
                Some(id) => (c.apps.iter().filter(|a| a.id == id).collect(), HEADER),
                None => return,
            },
            None => return,
        };
        let size = size as u32;
        let new: Vec<(String, u64, u32)> = shown
            .into_iter()
            .map(|app| (app.id.clone(), app.generation, size))
            .filter(|key| !self.asked.contains(key))
            .collect();
        for (id, generation, size) in new {
            let ask = Ask {
                owner: c.owner.clone(),
                epoch: c.epoch,
                id: id.clone(),
                generation,
                size,
            };
            if client.asks.send(ask).is_err() {
                return;
            }
            self.asked.insert((id, generation, size));
        }
    }

    /// Every picture the shown page names, by the id its node names.
    pub fn pictures(&self) -> HashMap<String, Arc<Raster>> {
        self.art
            .iter()
            .map(|((id, generation, size), raster)| {
                (picture(id, *generation, f64::from(*size)), raster.clone())
            })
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
        if activated.action == SEARCH || activated.action == ICONS_SEARCH {
            if let Some(nk::Value::Text(text)) = &activated.value {
                if activated.action == SEARCH {
                    self.query = text.clone();
                } else {
                    self.icons_query = text.clone();
                }
                return Effect::Redraw;
            }
            return Effect::None;
        }
        let (Some(c), Some(client)) = (&self.catalogue, &self.client) else {
            return Effect::None;
        };
        let Some((verb, id)) = action_target(c, &activated.action) else {
            return Effect::None;
        };
        if verb == "default" {
            return self.choose(id, activated.value.as_ref());
        }
        if verb.starts_with("portal-") || verb.starts_with("install-") {
            return self.permit(verb, id, activated.value.as_ref());
        }
        if verb == "icon" || verb == "restore" {
            if !c.icons_writable || self.iconing.contains_key(id) {
                return Effect::None;
            }
            let Some(app) = c.apps.iter().find(|a| a.id == id) else {
                return Effect::None;
            };
            if verb == "icon" {
                return Effect::ChooseIcon(app.id.clone());
            }
            if !self.own_icon(app) {
                return Effect::None;
            }
            let app = app.clone();
            self.ask_icon(&app, None);
            return Effect::Redraw;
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

    /// A permission of the shown Flatpak changed on its page.
    fn permit(&mut self, verb: &str, id: &str, value: Option<&nk::Value>) -> Effect {
        let Some(p) = self.permissions.as_ref().filter(|p| p.app == id) else {
            return Effect::None;
        };
        let Some(change) = permission_change(p, verb, value) else {
            return Effect::None;
        };
        self.sequence += 1;
        let p = self.permissions.as_mut().expect("checked above");
        if !p
            .watch
            .as_ref()
            .is_some_and(|w| w.ask(self.sequence, change))
        {
            return Effect::None;
        }
        p.asked.push((self.sequence, change));
        p.error = None;
        Effect::Redraw
    }

    /// The image chosen for the app `id`'s icon: the service makes it the app's own.
    pub fn icon_chosen(&mut self, id: &str, path: &std::path::Path) -> bool {
        let (Some(c), Some(_)) = (&self.catalogue, &self.client) else {
            return false;
        };
        if !c.icons_writable || self.iconing.contains_key(id) {
            return false;
        }
        let Some(app) = c.apps.iter().find(|a| a.id == id).cloned() else {
            return false;
        };
        let Some(uri) = crate::file_chooser::file_uri(path) else {
            self.icon_error = Some("settings.apps.icon.error");
            return true;
        };
        self.ask_icon(&app, Some(uri));
        true
    }

    /// Asks the service for the app's own icon, from `uri`, or for its theme icon back.
    fn ask_icon(&mut self, app: &App, uri: Option<String>) {
        let (Some(c), Some(client)) = (&self.catalogue, &self.client) else {
            return;
        };
        self.sequence += 1;
        let own = uri.is_some();
        client.icon(c, app, uri, self.sequence);
        self.iconing.insert(
            app.id.clone(),
            Iconing {
                own,
                sequence: self.sequence,
                answered: None,
            },
        );
        self.icon_error = None;
    }

    /// Whether the app's icon is its own, as asked if a change is under way.
    fn own_icon(&self, app: &App) -> bool {
        self.iconing.get(&app.id).map_or(app.own_icon, |i| i.own)
    }

    /// The apps a person opens, by name, that Installed apps' search finds: by name or by
    /// desktop ID.
    fn installed(&self) -> Vec<&App> {
        let query = fold(self.icons_query.trim());
        let mut apps: Vec<_> = self
            .catalogue
            .iter()
            .flat_map(|c| &c.apps)
            .filter(|a| a.listed)
            .filter(|a| {
                query.is_empty() || fold(&a.name).contains(&query) || fold(&a.id).contains(&query)
            })
            .collect();
        apps.sort_by_cached_key(|a| (fold(&a.name), a.id.clone()));
        apps
    }

    /// The name of the app whose page `page` is: its page's title.
    pub fn app_title(&self, page: &str) -> Option<&str> {
        let id = app_of(page)?;
        self.catalogue
            .iter()
            .flat_map(|c| &c.apps)
            .find(|a| a.id == id)
            .map(|a| a.name.as_str())
    }

    /// Installed apps: a search, and every app a person opens, each leading to its own page.
    pub fn icons_rows(&self, types: &TypeScale, e: &Exports) -> Result<Vec<Node>, String> {
        if self.catalogue.is_none() {
            return Ok(vec![self.status(types, e)?]);
        }
        let mut rows = vec![
            nk::SearchEntry::new(
                "apps/icons/search",
                e.text("settings.autostart.search")?,
                ICONS_SEARCH,
                self.icons_query.clone(),
                e.text("settings.autostart.search.clear")?,
            )
            .placeholder(e.text("settings.apps.entry.search")?)
            .into(),
        ];
        let mut body = Vec::new();
        for app in self.installed() {
            let key = format!("apps/icons/row/{}", app.id);
            let mut ends: Vec<Node> = Vec::new();
            if self.own_icon(app) {
                ends.push(
                    nk::Label::new(
                        format!("{key}/own"),
                        e.text("settings.apps.badge.override")?,
                        types.style(Type::Small, Weight::Regular),
                    )
                    .ink(nk::Ink::Secondary)
                    .into(),
                );
            }
            // Only the sandboxed are marked in the list: "Not sandboxed" on nearly every row
            // would be noise, and the app's own page says it either way.
            if app.origin == "flatpak" {
                ends.push(isolation(&key, app, types, e)?);
            }
            ends.push(
                nk::Image::new(format!("{key}/more"), "nd-pan-end", 16.)
                    .alpha(0.4)
                    .into(),
            );
            body.push(
                nk::ListRow::new(
                    key.as_str(),
                    &app.name,
                    types.style(Type::Body, Weight::Regular),
                )
                .subtitle(&app.id, types.style(Type::Small, Weight::Regular))
                .leading(
                    nk::Image::new(
                        format!("{key}/icon"),
                        picture(&app.id, app.generation, ICON),
                        ICON,
                    )
                    .picture(),
                )
                .trailing(
                    nk::Row::new(format!("{key}/ends"), ends)
                        .gap(Space::S4)
                        .align(nk::Align::Center),
                )
                .action(format!("page:{}", app_page(&app.id)))
                .into(),
            );
        }
        if body.is_empty() {
            body.push(label(
                "apps/icons/empty",
                "settings.autostart.no-match",
                types,
                e,
            )?);
        }
        rows.push(
            nk::Group::new("apps/icons/group", nk::Column::new("apps/icons/rows", body)).into(),
        );
        Ok(rows)
    }

    /// An app's own page: who it is and where it comes from, and its icon.
    pub fn app_rows(
        &self,
        page: &str,
        types: &TypeScale,
        e: &Exports,
    ) -> Result<Vec<Node>, String> {
        let Some(c) = &self.catalogue else {
            return Ok(vec![self.status(types, e)?]);
        };
        let Some(app) = app_of(page).and_then(|id| c.apps.iter().find(|a| a.id == id)) else {
            return Ok(vec![label(
                "apps/app/missing",
                "settings.apps.detail.missing",
                types,
                e,
            )?]);
        };
        let shown = picture(&app.id, app.generation, HEADER);
        let origin = match app.origin.as_str() {
            "flatpak" => Some("settings.apps.origin.flatpak"),
            "snap" => Some("settings.apps.origin.snap"),
            "user" => Some("settings.apps.origin.user"),
            "system" => Some("settings.apps.origin.system"),
            _ => None,
        };
        let subtitle = match origin {
            Some(o) => format!("{} · {}", app.id, e.text(o)?),
            None => app.id.clone(),
        };
        // Who the app is: not a control.
        let mut header = nk::ListRow::new(
            "apps/app/header",
            &app.name,
            types.style(Type::Body, Weight::Medium),
        )
        .subtitle(subtitle, types.style(Type::Small, Weight::Regular))
        .leading(nk::Image::new("apps/app/header/icon", shown.clone(), HEADER).picture());
        if matches!(app.origin.as_str(), "flatpak" | "system" | "user") {
            header = header.trailing(isolation("apps/app/header", app, types, e)?);
        }
        let mut rows = vec![
            nk::Group::new(
                "apps/app/header/group",
                nk::Column::new("apps/app/header/rows", vec![header.into()]),
            )
            .into(),
        ];
        if let Some(p) = self.permissions.as_ref().filter(|p| p.app == app.id) {
            rows.extend(permission_rows(c, p, types, e)?);
        }
        if let Some(error) = self.icon_error {
            rows.push(label("apps/app/error", error, types, e)?);
        }
        let own = self.own_icon(app);
        let free = c.icons_writable && !self.iconing.contains_key(&app.id);
        let buttons = nk::Row::new(
            "apps/app/icon/buttons",
            vec![
                nk::Button::new(
                    "apps/app/icon/choose",
                    e.text("settings.apps.choose-image")?,
                    action(c, "icon", &app.id),
                    types.style(Type::Body, Weight::Regular),
                )
                .appearance(nk::ButtonAppearance::Default)
                .enabled(free)
                .into(),
                nk::Button::new(
                    "apps/app/icon/restore",
                    e.text("settings.apps.restore")?,
                    action(c, "restore", &app.id),
                    types.style(Type::Body, Weight::Regular),
                )
                .enabled(free && own)
                .into(),
            ],
        )
        .gap(Space::S2)
        .align(nk::Align::Center);
        rows.push(
            nk::Label::new(
                "apps/app/icon/title",
                e.text("settings.apps.detail.group.icon")?,
                types.style(Type::Body, Weight::Medium),
            )
            .into(),
        );
        rows.push(
            nk::Group::new(
                "apps/app/icon/group",
                nk::Column::new(
                    "apps/app/icon/rows",
                    vec![
                        // Not `apps/app/icon`: a row's title is keyed `<row>/title`, which is
                        // the section's title above.
                        nk::ListRow::new(
                            "apps/app/icon/row",
                            e.text("settings.apps.dialog.icon")?,
                            types.style(Type::Body, Weight::Regular),
                        )
                        .subtitle(
                            e.text("settings.apps.detail.icon.desc")?,
                            types.style(Type::Small, Weight::Regular),
                        )
                        .leading(nk::Image::new("apps/app/icon/preview", shown, PREVIEW).picture())
                        .trailing(buttons)
                        .into(),
                    ],
                ),
            )
            .into(),
        );
        Ok(rows)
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
                    picture(&app.id, app.generation, ICON),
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
                    picture(&app.id, app.generation, ICON),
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

fn picture(id: &str, generation: u64, size: f64) -> String {
    format!("apps/icon/{size}/{generation}/{id}")
}

/// Whether the app runs sandboxed, as a badge: a Flatpak reaches the camera, the microphone
/// and the files only through the portals, so what Settings allows binds it; anything else
/// runs unconfined. A Snap's confinement varies, so it is called neither.
fn isolation(key: &str, app: &App, types: &TypeScale, e: &Exports) -> Result<Node, String> {
    let (text, glyph) = if app.origin == "flatpak" {
        ("settings.apps.badge.sandboxed", "nd-network-vpn")
    } else {
        (
            "settings.apps.badge.unsandboxed",
            "nd-network-vpn-disconnected",
        )
    };
    Ok(nk::Badge::new(
        format!("{key}/isolation"),
        e.text(text)?,
        types.style(Type::Caption, Weight::Medium),
    )
    .icon(glyph)
    .into())
}

/// What a press on a permission's control asks for; none when it changes nothing, or a
/// change of the same permission is under way.
fn permission_change(p: &Permissions, verb: &str, value: Option<&nk::Value>) -> Option<Change> {
    let shown = p.shown()?;
    if let Some(name) = verb.strip_prefix("portal-") {
        let at = PORTAL.iter().position(|q| q.name() == name)?;
        let Some(nk::Value::Index(i)) = value else {
            return None;
        };
        let wanted = *DECISIONS.get(*i)?;
        return (!p.deciding(PORTAL[at]) && shown.portal?[at] != wanted)
            .then_some(Change::Portal(PORTAL[at], wanted));
    }
    let g = shown.install?;
    if p.granting() {
        return None;
    }
    match verb.strip_prefix("install-")? {
        "reset" => g.changed().then_some(Change::Reset),
        name => {
            let at = INSTALL.iter().position(|q| q.name() == name)?;
            Some(Change::Install(INSTALL[at], !g.effective[at]))
        }
    }
}

/// A Flatpak's permissions: what the portal asks for, and what it was given at install.
/// Nothing until they are first read; a layer that cannot be read is left out.
fn permission_rows(
    c: &Catalogue,
    p: &Permissions,
    types: &TypeScale,
    e: &Exports,
) -> Result<Vec<Node>, String> {
    let Some(shown) = p.shown() else {
        return Ok(Vec::new());
    };
    let body = || types.style(Type::Body, Weight::Regular);
    let small = || types.style(Type::Small, Weight::Regular);
    let title = |key: &str, text: &str| -> Node {
        nk::Label::new(key, text, types.style(Type::Body, Weight::Medium)).into()
    };
    let footer = |key: &str, text: &str| -> Node {
        nk::Label::new(key, text, small()).ink(nk::Ink::Dim).into()
    };
    let mut rows = Vec::new();
    if let Some(error) = p.error {
        rows.push(label("apps/app/permissions/error", error, types, e)?);
    }
    if let Some(decisions) = shown.portal {
        let options = [
            "settings.apps.permissions.ask",
            "settings.apps.permissions.allow",
            "settings.apps.permissions.deny",
        ]
        .iter()
        .map(|k| e.text(k).map(str::to_owned))
        .collect::<Result<Vec<_>, _>>()?;
        let mut body_rows = Vec::new();
        for (permission, decision) in PORTAL.iter().zip(decisions) {
            let key = format!("apps/app/permissions/{}", permission.name());
            let name = e.text(&format!("settings.apps.permissions.{}", permission.name()))?;
            let index = DECISIONS.iter().position(|d| *d == decision).unwrap_or(0);
            body_rows.push(
                nk::ListRow::new(key.as_str(), name, body())
                    .trailing(
                        nk::DropDown::new(
                            format!("{key}/choice"),
                            name,
                            action(c, &format!("portal-{}", permission.name()), &p.app),
                            options.clone(),
                            index,
                        )
                        .enabled(!p.deciding(*permission)),
                    )
                    .into(),
            );
        }
        rows.push(title(
            "apps/app/permissions/title",
            e.text("settings.apps.permissions.group")?,
        ));
        rows.push(
            nk::Group::new(
                "apps/app/permissions/group",
                nk::Column::new("apps/app/permissions/rows", body_rows),
            )
            .into(),
        );
        rows.push(footer(
            "apps/app/permissions/footer",
            e.text("settings.apps.permissions.footer")?,
        ));
    }
    if let Some(g) = shown.install {
        let free = !p.granting();
        let mut body_rows = Vec::new();
        for (at, permission) in INSTALL.iter().enumerate() {
            let key = format!("apps/app/install/{}", permission.name());
            let name = e.text(&format!("settings.apps.install.{}", permission.name()))?;
            let asked = if g.declared[at] {
                "settings.apps.install.requested"
            } else {
                "settings.apps.install.not-requested"
            };
            body_rows.push(
                nk::ListRow::new(key.as_str(), name, body())
                    .subtitle(e.text(asked)?, small())
                    .trailing(
                        nk::Switch::new(
                            format!("{key}/switch"),
                            name,
                            action(c, &format!("install-{}", permission.name()), &p.app),
                            g.effective[at],
                        )
                        .enabled(free),
                    )
                    .into(),
            );
        }
        body_rows.push(
            nk::ListRow::new(
                "apps/app/install/reset",
                e.text("settings.apps.install.restore")?,
                body(),
            )
            .subtitle(e.text("settings.apps.install.restore.desc")?, small())
            .trailing(
                nk::Button::new(
                    "apps/app/install/reset/button",
                    e.text("settings.apps.restore")?,
                    action(c, "install-reset", &p.app),
                    body(),
                )
                .enabled(free && g.changed()),
            )
            .into(),
        );
        rows.push(title(
            "apps/app/install/title",
            e.text("settings.apps.install.group")?,
        ));
        rows.push(
            nk::Group::new(
                "apps/app/install/group",
                nk::Column::new("apps/app/install/rows", body_rows),
            )
            .into(),
        );
        rows.push(footer(
            "apps/app/install/footer",
            e.text("settings.apps.install.footer")?,
        ));
    }
    Ok(rows)
}

fn action(c: &Catalogue, verb: &str, id: &str) -> String {
    format!("{PREFIX}{}|{}|{verb}|{id}", c.owner, c.epoch)
}

fn action_target<'a>(c: &Catalogue, action: &'a str) -> Option<(&'a str, &'a str)> {
    let mut fields = action.strip_prefix(PREFIX)?.split('|');
    let [Some(owner), Some(epoch), Some(verb), Some(id)] = std::array::from_fn(|_| fields.next())
    else {
        return None;
    };
    let epoch = epoch.parse::<u64>().ok()?;
    // Opening the picker is local. activate resolves the ID and checks writability
    // again in the current catalogue; mutations and indexed actions stay epoch-bound.
    (fields.next().is_none() && owner == c.owner && (verb == "icon" || epoch == c.epoch))
        .then_some((verb, id))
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
            own_icon: false,
            flatpak: String::new(),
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
                icons_writable: true,
                icon_revision: 1,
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
        assert!(page.contains(&picture("loupe.desktop", 1, ICON)));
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
        let state: HashMap<String, OwnedValue> = [
            ("DefaultApps", v(Value::from(vec![category]))),
            ("IconOverrides", v(Value::from(vec!["foot.desktop"]))),
            ("IconRevision", v(4u64.into())),
        ]
        .into_iter()
        .map(|(k, x)| (k.to_owned(), x))
        .collect();
        let snapshot = Snapshot {
            owner: ":1.7".into(),
            epoch: 2,
            revision: 5,
            capabilities: vec![
                "autostart".into(),
                "default-apps".into(),
                "icon-overrides".into(),
            ],
            state,
            apps: vec![record],
            ..Default::default()
        };
        let c = catalogue(&snapshot);
        assert!(c.writable && c.choosable && c.icons_writable);
        assert_eq!(c.icon_revision, 4);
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
        assert!(foot.own_icon, "named among the icons of their own");
    }

    /// Sample's apps, Signal a Flatpak and Firefox with an icon of its own.
    fn with_icons() -> Applications {
        let mut a = sample();
        let c = a.catalogue.as_mut().unwrap();
        c.apps[0].origin = "flatpak".into();
        c.apps[1].own_icon = true;
        a
    }

    /// Whether the node for `action` in `page` is enabled, as its Debug form says.
    fn enabled(page: &str, action: &str) -> bool {
        let at = page
            .find(&format!("action: \"{action}\""))
            .unwrap_or_else(|| panic!("{action} not on the page"));
        let rest = &page[at..];
        let flag = rest.find("enabled: ").unwrap();
        rest[flag..].starts_with("enabled: true")
    }

    #[test]
    fn an_app_s_page_is_under_app_icons_by_its_desktop_id() {
        let page = app_page("org.signal.Signal.desktop");
        assert_eq!(app_of(&page), Some("org.signal.Signal.desktop"));
        assert_eq!(app_of(ICONS), None);
        assert_eq!(app_of("apps/icons/"), None);
        assert!(reads_catalogue(Some(&page)) && reads_catalogue(Some(ICONS)));
    }

    #[test]
    fn app_icons_lists_every_app_a_person_opens_each_leading_to_its_page() {
        let (e, types) = exports();
        let a = with_icons();
        let list = format!("{:?}", a.icons_rows(&types, &e).unwrap());
        // Every app a person opens, startup apps and those that cannot open at login alike.
        for name in ["Signal", "Firefox", "Ánima", "Files"] {
            assert!(list.contains(name), "{name}");
        }
        assert!(!list.contains("Network applet"), "not offered to a person");
        assert!(list.contains(&format!("page:{}", app_page("firefox.desktop"))));
        assert!(list.contains(&picture("firefox.desktop", 1, ICON)));
        // Said once each: Firefox's own icon, and Signal's sandbox; the rest say nothing.
        let count = |key: &str| list.matches(e.text(key).unwrap()).count();
        assert_eq!(count("settings.apps.badge.override"), 1);
        assert_eq!(count("settings.apps.badge.sandboxed"), 1);
        assert_eq!(count("settings.apps.badge.unsandboxed"), 0);
        let at = |name: &str| list.find(name).unwrap();
        assert!(at("Ánima") < at("Files") && at("Files") < at("Firefox"));
        assert!(at("Firefox") < at("Signal"));
    }

    #[test]
    fn app_icons_search_finds_an_app_by_name_or_desktop_id() {
        let (e, types) = exports();
        let mut a = with_icons();
        let search = |a: &mut Applications, text: &str| {
            a.activate(&Activated {
                key: "k".into(),
                action: ICONS_SEARCH.into(),
                value: Some(nk::Value::Text(text.into())),
            })
        };
        assert_eq!(search(&mut a, "NAUTILUS"), Effect::Redraw);
        let list = format!("{:?}", a.icons_rows(&types, &e).unwrap());
        assert!(list.contains("Files") && !list.contains("Firefox"));
        // Its own search: the startup picker's is not touched.
        assert!(a.query.is_empty());
        search(&mut a, "anima");
        let list = format!("{:?}", a.icons_rows(&types, &e).unwrap());
        assert!(list.contains("Ánima") && !list.contains("Files"));
        search(&mut a, "zzz");
        let list = format!("{:?}", a.icons_rows(&types, &e).unwrap());
        assert!(list.contains(e.text("settings.autostart.no-match").unwrap()));
    }

    #[test]
    fn an_app_s_page_says_who_it_is_and_offers_its_icon() {
        let (e, types) = exports();
        let mut a = with_icons();
        let c = a.catalogue.clone().unwrap();
        let signal = app_page("org.signal.Signal.desktop");
        assert_eq!(a.app_title(&signal), Some("Signal"));
        let page = format!("{:?}", a.app_rows(&signal, &types, &e).unwrap());
        assert!(page.contains(&format!(
            "org.signal.Signal.desktop · {}",
            e.text("settings.apps.origin.flatpak").unwrap()
        )));
        assert!(page.contains(e.text("settings.apps.badge.sandboxed").unwrap()));
        assert!(page.contains(&picture("org.signal.Signal.desktop", 1, HEADER)));
        // Its theme's icon: an image can be chosen, there is nothing to restore.
        assert!(enabled(
            &page,
            &action(&c, "icon", "org.signal.Signal.desktop")
        ));
        assert!(!enabled(
            &page,
            &action(&c, "restore", "org.signal.Signal.desktop")
        ));
        // A package from the system says it is not sandboxed; its own icon can be restored.
        let firefox = app_page("firefox.desktop");
        let page = format!("{:?}", a.app_rows(&firefox, &types, &e).unwrap());
        assert!(page.contains(e.text("settings.apps.badge.unsandboxed").unwrap()));
        assert!(enabled(&page, &action(&c, "restore", "firefox.desktop")));
        // A service that cannot change icons offers neither.
        a.catalogue.as_mut().unwrap().icons_writable = false;
        let page = format!("{:?}", a.app_rows(&firefox, &types, &e).unwrap());
        assert!(!enabled(&page, &action(&c, "icon", "firefox.desktop")));
        assert!(!enabled(&page, &action(&c, "restore", "firefox.desktop")));
        // An app no longer there says so.
        let gone = app_page("gone.desktop");
        assert_eq!(a.app_title(&gone), None);
        let page = format!("{:?}", a.app_rows(&gone, &types, &e).unwrap());
        assert!(page.contains(e.text("settings.apps.detail.missing").unwrap()));
    }

    #[test]
    fn an_icon_picker_press_survives_a_catalogue_epoch_change_from_the_same_owner() {
        let mut a = with_icons();
        let mut next = a.catalogue.clone().unwrap();
        let id = "firefox.desktop";
        let choose = action(&next, "icon", id);
        let restore = action(&next, "restore", id);

        next.epoch += 1;
        a.adopt(Some(next.clone()));
        let current = a.catalogue.as_ref().unwrap();
        assert_eq!(action_target(current, &choose), Some(("icon", id)));
        assert_eq!(action_target(current, &restore), None);

        next.owner = ":1.8".into();
        a.adopt(Some(next));
        assert_eq!(action_target(a.catalogue.as_ref().unwrap(), &choose), None);
    }

    #[test]
    fn an_icon_change_shows_as_asked_until_a_snapshot_says_what_is_true() {
        let (e, types) = exports();
        let mut a = with_icons();
        let c = a.catalogue.clone().unwrap();
        // No client: nothing is asked of a service that is not there.
        assert_eq!(
            a.activate(&pressed(action(&c, "icon", "org.signal.Signal.desktop"))),
            Effect::None
        );
        assert!(!a.icon_chosen(
            "org.signal.Signal.desktop",
            std::path::Path::new("/home/a/signal.svg")
        ));
        assert!(a.iconing.is_empty());
        a.iconing.insert(
            "org.signal.Signal.desktop".into(),
            Iconing {
                own: true,
                sequence: 1,
                answered: Some(5),
            },
        );
        let signal = app_page("org.signal.Signal.desktop");
        let page = format!("{:?}", a.app_rows(&signal, &types, &e).unwrap());
        // As asked meanwhile, and nothing more is asked while it is under way.
        let list = format!("{:?}", a.icons_rows(&types, &e).unwrap());
        assert_eq!(
            list.matches(e.text("settings.apps.badge.override").unwrap())
                .count(),
            2
        );
        assert!(!enabled(
            &page,
            &action(&c, "icon", "org.signal.Signal.desktop")
        ));
        assert!(!enabled(
            &page,
            &action(&c, "restore", "org.signal.Signal.desktop")
        ));
        // The service publishes before it answers: the snapshot that shows it settles it.
        a.catalogue.as_mut().unwrap().apps[0].own_icon = true;
        a.settle();
        assert!(a.iconing.is_empty());
        // A newer snapshot that says otherwise is the truth.
        a.iconing.insert(
            "org.signal.Signal.desktop".into(),
            Iconing {
                own: false,
                sequence: 2,
                answered: Some(5),
            },
        );
        a.catalogue.as_mut().unwrap().revision = 6;
        a.settle();
        assert!(a.iconing.is_empty());
        assert!(a.own_icon(&a.catalogue.as_ref().unwrap().apps[0]));
    }

    #[test]
    fn a_failed_icon_change_is_said_on_the_app_s_page_only() {
        let (e, types) = exports();
        let mut a = with_icons();
        a.iconing.insert(
            "firefox.desktop".into(),
            Iconing {
                own: false,
                sequence: 3,
                answered: None,
            },
        );
        let reply = |sequence| Reply {
            owner: ":1.7".into(),
            epoch: 2,
            asked: Asked::Icon("firefox.desktop".into()),
            sequence,
            result: Err("Failed".into()),
        };
        // An answer to an older press changes nothing.
        assert!(!a.answer(reply(2)));
        assert!(a.iconing.contains_key("firefox.desktop"));
        assert!(a.answer(reply(3)));
        assert!(a.iconing.is_empty());
        assert_eq!(a.icon_error, Some("settings.apps.icon.error"));
        assert_eq!((a.error, a.default_error), (None, None));
        let error = e.text("settings.apps.icon.error").unwrap();
        let page = format!(
            "{:?}",
            a.app_rows(&app_page("firefox.desktop"), &types, &e)
                .unwrap()
        );
        assert!(page.contains(error));
        let startup = format!("{:?}", a.startup_rows(&types, &e).unwrap());
        assert!(!startup.contains(error));
    }

    #[test]
    fn a_new_icon_revision_asks_for_art_again_and_keeps_the_old_meanwhile() {
        let mut a = with_icons();
        let key = ("firefox.desktop".to_owned(), 1, ICON as u32);
        let raster = Arc::new(Raster::from_rgba(1, 1, vec![0; 4]).unwrap());
        a.art.insert(key.clone(), raster);
        a.asked.insert(key.clone());
        let mut next = a.catalogue.clone().unwrap();
        next.revision += 1;
        a.adopt(Some(next.clone()));
        assert!(a.asked.contains(&key), "the icons did not change");
        next.icon_revision += 1;
        a.adopt(Some(next.clone()));
        assert!(a.asked.is_empty());
        assert!(
            a.pictures()
                .contains_key(&picture("firefox.desktop", 1, ICON))
        );
        // Another service generation: its art and its answers are not this one's.
        a.icon_error = Some("settings.apps.icon.error");
        next.epoch += 1;
        a.adopt(Some(next));
        assert!(a.art.is_empty() && a.icon_error.is_none());
    }

    /// The keys of a page's nodes that more than one node has. A node is what has a key and a
    /// kind; the kit's own parts of a node (a row's title, its line) are nodes too.
    fn shared_keys(rows: &[Node]) -> Vec<String> {
        fn walk(v: &serde_json::Value, keys: &mut Vec<String>) {
            match v {
                serde_json::Value::Object(o) => {
                    if let (Some(serde_json::Value::String(k)), true) =
                        (o.get("key"), o.contains_key("kind"))
                    {
                        keys.push(k.clone());
                    }
                    o.values().for_each(|v| walk(v, keys));
                }
                serde_json::Value::Array(a) => a.iter().for_each(|v| walk(v, keys)),
                _ => {}
            }
        }
        let mut keys = Vec::new();
        walk(&serde_json::to_value(rows).unwrap(), &mut keys);
        keys.sort();
        let mut shared: Vec<_> = keys
            .windows(2)
            .filter(|w| w[0] == w[1])
            .map(|w| w[0].clone())
            .collect();
        shared.dedup();
        shared
    }

    /// Two nodes with one key are one node to the reader, under two parents: the kit refused
    /// that tree and Settings closed on every app's page (the icon row's title was keyed like
    /// the section's title).
    #[test]
    fn no_two_nodes_of_an_apps_page_share_a_key() {
        let (e, types) = exports();
        let a = with_permissions();
        let pages = [
            ("icons", a.icons_rows(&types, &e).unwrap()),
            (
                "flatpak",
                a.app_rows(&app_page("org.signal.Signal.desktop"), &types, &e)
                    .unwrap(),
            ),
            (
                "system",
                a.app_rows(&app_page("firefox.desktop"), &types, &e)
                    .unwrap(),
            ),
            ("defaults", a.default_rows(&types, &e).unwrap()),
            ("startup", a.startup_rows(&types, &e).unwrap()),
            ("picker", a.picker_rows(&types, &e).unwrap()),
        ];
        for (page, rows) in pages {
            assert!(!rows.is_empty(), "{page}: nothing built");
            assert_eq!(shared_keys(&rows), Vec::<String>::new(), "{page}");
        }
    }

    /// Signal as a Flatpak with its permissions read: the camera allowed, the wallpaper never
    /// asked; it asked for network, sound and the GPU, and its sound was taken away.
    fn with_permissions() -> Applications {
        use crate::permissions::{Decision, Granted};
        let mut a = with_icons();
        a.catalogue.as_mut().unwrap().apps[0].flatpak = "org.signal.Signal".into();
        a.permissions = Some(Permissions {
            app: "org.signal.Signal.desktop".into(),
            flatpak: "org.signal.Signal".into(),
            watch: None,
            facts: Some(Facts {
                after: 0,
                portal: Some([Decision::Allow, Decision::Ask]),
                install: Some(Granted {
                    declared: [true, true, true, false],
                    effective: [true, false, true, false],
                }),
            }),
            asked: Vec::new(),
            error: None,
        });
        a
    }

    #[test]
    fn a_flatpak_s_page_shows_what_the_portal_asks_and_what_it_was_given() {
        let (e, types) = exports();
        let a = with_permissions();
        let c = a.catalogue.clone().unwrap();
        let page = format!(
            "{:?}",
            a.app_rows(&app_page("org.signal.Signal.desktop"), &types, &e)
                .unwrap()
        );
        for key in [
            "settings.apps.permissions.group",
            "settings.apps.permissions.camera",
            "settings.apps.permissions.wallpaper",
            "settings.apps.permissions.deny",
            "settings.apps.install.group",
            "settings.apps.install.home",
            "settings.apps.install.footer",
        ] {
            assert!(page.contains(e.text(key).unwrap()), "{key}");
        }
        // Each says whether the app asked for it.
        let count = |key: &str| page.matches(e.text(key).unwrap()).count();
        assert_eq!(count("settings.apps.install.requested"), 3);
        assert_eq!(count("settings.apps.install.not-requested"), 1);
        // Sound differs from what it asked for: Restore has something to undo.
        let id = "org.signal.Signal.desktop";
        assert!(enabled(&page, &action(&c, "install-reset", id)));
        assert!(enabled(&page, &action(&c, "install-sound", id)));
        assert!(enabled(&page, &action(&c, "portal-camera", id)));
        // In the order the page shows them, before the icon.
        let at = |key: &str| page.find(key).unwrap();
        assert!(at("apps/app/header/group") < at("apps/app/permissions/title"));
        assert!(at("apps/app/permissions/title") < at("apps/app/install/title"));
        assert!(at("apps/app/install/title") < at("apps/app/icon/title"));
        // Not a Flatpak: nothing of the kind.
        let firefox = format!(
            "{:?}",
            a.app_rows(&app_page("firefox.desktop"), &types, &e)
                .unwrap()
        );
        assert!(!firefox.contains(e.text("settings.apps.permissions.group").unwrap()));
        assert!(!firefox.contains(e.text("settings.apps.install.group").unwrap()));
    }

    #[test]
    fn a_press_asks_for_what_it_changes_and_nothing_else() {
        use crate::permissions::{Decision, Install};
        let a = with_permissions();
        let p = a.permissions.as_ref().unwrap();
        let index = |i| Some(nk::Value::Index(i));
        assert_eq!(
            permission_change(p, "portal-camera", index(2).as_ref()),
            Some(Change::Portal(Portal::Camera, Decision::Deny))
        );
        // Allow is what it is already.
        assert_eq!(
            permission_change(p, "portal-camera", index(1).as_ref()),
            None
        );
        assert_eq!(
            permission_change(p, "portal-camera", index(9).as_ref()),
            None
        );
        assert_eq!(permission_change(p, "portal-camera", None), None);
        assert_eq!(
            permission_change(p, "portal-location", index(1).as_ref()),
            None
        );
        // A switch turns over what the app gets now.
        assert_eq!(
            permission_change(p, "install-sound", None),
            Some(Change::Install(Install::Sound, true))
        );
        assert_eq!(
            permission_change(p, "install-network", None),
            Some(Change::Install(Install::Network, false))
        );
        assert_eq!(
            permission_change(p, "install-reset", None),
            Some(Change::Reset)
        );
        assert_eq!(permission_change(p, "install-disk", None), None);
        // No worker: nothing is asked of one that is not there.
        let mut a = with_permissions();
        assert_eq!(
            a.permit("install-sound", "org.signal.Signal.desktop", None),
            Effect::None
        );
        assert!(a.permissions.as_ref().unwrap().asked.is_empty());
        // A press for another app's page does nothing.
        assert_eq!(
            a.permit("install-sound", "firefox.desktop", None),
            Effect::None
        );
    }

    #[test]
    fn a_permission_change_shows_as_asked_until_the_worker_reads_it_back() {
        use crate::permissions::{Decision, Install};
        let (e, types) = exports();
        let mut a = with_permissions();
        let c = a.catalogue.clone().unwrap();
        let id = "org.signal.Signal.desktop";
        let p = a.permissions.as_mut().unwrap();
        p.asked.push((3, Change::Install(Install::Sound, true)));
        assert!(p.shown().unwrap().install.unwrap().effective[1]);
        // One file: nothing else of the install layer while it is written.
        assert_eq!(permission_change(p, "install-network", None), None);
        assert_eq!(permission_change(p, "install-reset", None), None);
        // The portal's are another store.
        assert!(permission_change(p, "portal-wallpaper", Some(&nk::Value::Index(2))).is_some());
        let page = format!("{:?}", a.app_rows(&app_page(id), &types, &e).unwrap());
        assert!(!enabled(&page, &action(&c, "install-network", id)));
        assert!(!enabled(&page, &action(&c, "install-reset", id)));
        assert!(enabled(&page, &action(&c, "portal-wallpaper", id)));
        // Facts read before it are not the answer; those after it are the truth.
        let p = a.permissions.as_mut().unwrap();
        let mut facts = p.facts.clone().unwrap();
        facts.after = 2;
        assert!(p.take(vec![Event::Facts(facts.clone())]));
        assert_eq!(p.asked.len(), 1);
        facts.after = 3;
        p.take(vec![Event::Facts(facts)]);
        assert!(p.asked.is_empty());
        assert!(!p.shown().unwrap().install.unwrap().effective[1]);
        // A change that could not be made says so on the page.
        p.asked
            .push((4, Change::Portal(Portal::Camera, Decision::Deny)));
        p.take(vec![Event::Failed {
            sequence: 4,
            error: "denied".into(),
        }]);
        assert_eq!(p.error, Some("settings.apps.permissions.error"));
        let page = format!("{:?}", a.app_rows(&app_page(id), &types, &e).unwrap());
        assert!(page.contains(e.text("settings.apps.permissions.error").unwrap()));
    }

    #[test]
    fn permissions_are_followed_only_on_a_flatpak_s_own_page() {
        let mut a = with_permissions();
        // The list is no app's page: the worker goes.
        assert!(a.follow_permissions(Some(ICONS)));
        assert!(a.permissions.is_none());
        assert!(!a.follow_permissions(Some(&app_page("firefox.desktop"))));
        assert!(a.permissions.is_none());
        // An ID that is not a Flatpak's: followed by no worker, and asked only once.
        a.catalogue.as_mut().unwrap().apps[0].flatpak = "../x".into();
        let signal = app_page("org.signal.Signal.desktop");
        assert!(a.follow_permissions(Some(&signal)));
        assert!(a.permissions.as_ref().unwrap().watch.is_none());
        assert!(!a.follow_permissions(Some(&signal)));
    }
}
