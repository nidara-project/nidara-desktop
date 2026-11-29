// SPDX-License-Identifier: GPL-3.0-or-later
//! Users (#1103 8i): your account — picture, full name, password — and the machine's other
//! accounts, each on a page of its own (`users/<uid>`): administrator or not, its password,
//! deleting it. "Add user…" makes one.
//!
//! The accounts are AccountsService's (`accounts`), your password is `passwd`'s
//! (`passwd`), and every form is a kit dialog window (`dialogs`). The page holds no account
//! state of its own beyond what is being typed and what was asked and not yet answered.
pub mod accounts;
pub mod dialogs;
pub mod passwd;

use crate::exports::Exports;
use accounts::{Change, Event, Facts, Failure, Person, Watch};
use image::RgbaImage;
use nk::{Activated, Node, Space, Type, TypeScale, Weight};
use nk_render::Raster;
use std::{
    collections::{BTreeMap, HashMap},
    path::{Path, PathBuf},
    sync::{Arc, mpsc},
};

pub const PAGE: &str = "users";
const PERSON: &str = "users/";
const PREFIX: &str = "users:";
/// The images a person can pick a photo from.
pub const PHOTO_IMAGES: &[&str] = &[
    "image/png",
    "image/jpeg",
    "image/webp",
    "image/gif",
    "image/avif",
];
/// A photo is framed at this size at most: the picture written is far smaller, and the
/// cropper's square is a quarter of the shorter side at its closest.
const PHOTO: u32 = 2048;
/// The cropper's picture, at twice its square for a doubled screen.
const PREVIEW: u32 = 640;
const LARGE: f64 = 112.;
const HEADER: f64 = 64.;
const SMALL: f64 = 36.;

/// The page of the account `uid`.
pub fn person_page(uid: u32) -> String {
    format!("{PERSON}{uid}")
}

/// The account a page is of.
pub fn person_of(page: &str) -> Option<u32> {
    page.strip_prefix(PERSON)?.parse().ok()
}

/// Whether `page` is one of Users': the worker lives while one is shown.
pub fn shown(page: Option<&str>) -> bool {
    page == Some(PAGE) || page.and_then(person_of).is_some()
}

/// A photo picked for your picture, decoded and ready to frame.
pub struct Photo {
    pub image: Arc<RgbaImage>,
    pub preview: Arc<Raster>,
}

impl Photo {
    pub fn size(&self) -> (u32, u32) {
        self.image.dimensions()
    }
}

/// A dialog for the window to open.
pub enum Request {
    /// The file chooser, for a photo.
    Photo,
    /// Framing the photo picked.
    Frame(Photo),
    OwnPassword,
    Password(u32),
    Add,
    Delete(u32),
}

/// A change asked and not answered yet, and what the page shows meanwhile.
enum Asked {
    Name,
    Photo,
    Admin(u32, bool),
    Delete(u32),
}

#[derive(Default)]
pub struct Users {
    watch: Option<Watch>,
    facts: Option<Facts>,
    sequence: u64,
    /// The full name being typed, not applied yet.
    name: Option<String>,
    asked: BTreeMap<u64, Asked>,
    /// What went wrong last, and on whose page (none: yours).
    error: Option<(Option<u32>, &'static str)>,
    request: Option<Request>,
    photo: Option<mpsc::Receiver<Result<Photo, String>>>,
    /// An account just deleted: its page is left.
    gone: bool,
}

impl Users {
    /// Users shown: the accounts are followed from now.
    pub fn visit(&mut self) {
        if self.watch.is_none() {
            self.watch = Watch::start();
        }
    }

    /// Whether the page has anything new to draw.
    pub fn poll(&mut self) -> bool {
        let mut changed = false;
        if let Some(photo) = &self.photo
            && let Ok(result) = photo.try_recv()
        {
            self.photo = None;
            changed = true;
            match result {
                Ok(photo) => self.request = Some(Request::Frame(photo)),
                Err(error) => {
                    eprintln!("nidara-settings-view: users: the photo: {error}");
                    self.error = Some((None, "settings.users.err.picture"));
                }
            }
        }
        let events = self.watch.as_ref().map(Watch::events).unwrap_or_default();
        changed |= !events.is_empty();
        self.events(events);
        changed
    }

    fn events(&mut self, events: Vec<Event>) {
        for event in events {
            match event {
                Event::Facts(facts) => {
                    let you = facts.you.as_ref().map(|p| p.name.as_str());
                    if self.name.as_deref().is_some_and(|n| Some(n) == you) {
                        self.name = None;
                    }
                    self.facts = Some(facts);
                }
                Event::Done { sequence, result } => {
                    let Some(asked) = self.asked.remove(&sequence) else {
                        continue;
                    };
                    let denied = matches!(result, Err(Failure::Denied));
                    let error = |key| {
                        if denied {
                            "settings.users.err.denied"
                        } else {
                            key
                        }
                    };
                    match (asked, result) {
                        (Asked::Delete(_), Ok(_)) => self.gone = true,
                        (_, Ok(_)) => {}
                        (Asked::Name, Err(_)) => {
                            self.error = Some((None, error("settings.users.err.name")))
                        }
                        (Asked::Photo, Err(_)) => {
                            self.error = Some((None, error("settings.users.err.picture")))
                        }
                        (Asked::Admin(uid, _), Err(_)) => {
                            self.error = Some((Some(uid), error("settings.users.err.admin")))
                        }
                        (Asked::Delete(uid), Err(_)) => {
                            self.error = Some((Some(uid), error("settings.users.err.delete")))
                        }
                    }
                }
            }
        }
    }

    /// Whether an account was deleted since last asked: its page is left.
    pub fn take_gone(&mut self) -> bool {
        std::mem::take(&mut self.gone)
    }

    /// The dialog asked for since last asked.
    pub fn take_request(&mut self) -> Option<Request> {
        self.request.take()
    }

    /// The avatars, for the window's pictures.
    pub fn pictures(&self) -> HashMap<String, Arc<Raster>> {
        self.facts
            .as_ref()
            .map(|f| f.pictures.clone())
            .unwrap_or_default()
    }

    /// The account `uid`, as last read.
    pub fn person(&self, uid: u32) -> Option<&Person> {
        self.facts.as_ref()?.others.iter().find(|p| p.uid == uid)
    }

    /// A person page's title: their name.
    pub fn title(&self, page: &str) -> Option<&str> {
        self.person(person_of(page)?).map(|p| p.name.as_str())
    }

    fn ask(&mut self, change: Change, asked: Asked) -> bool {
        let Some(watch) = &self.watch else {
            return false;
        };
        self.sequence += 1;
        if !watch.ask(self.sequence, change) {
            return false;
        }
        self.asked.insert(self.sequence, asked);
        true
    }

    fn asked_admin(&self, uid: u32) -> Option<bool> {
        self.asked.values().find_map(|a| match a {
            Asked::Admin(u, on) if *u == uid => Some(*on),
            _ => None,
        })
    }

    fn deleting(&self, uid: u32) -> bool {
        self.asked
            .values()
            .any(|a| matches!(a, Asked::Delete(u) if *u == uid))
    }

    /// A press on the page. True when it has something new to draw.
    pub fn activate(&mut self, a: &Activated) -> bool {
        let Some(verb) = a.action.strip_prefix(PREFIX) else {
            return false;
        };
        let reachable = self.facts.as_ref().is_some_and(|f| f.reachable);
        let (verb, uid) = match verb.split_once(':') {
            Some((verb, uid)) => (verb, uid.parse::<u32>().ok()),
            None => (verb, None),
        };
        match (verb, uid) {
            ("name", _) => {
                if let Some(nk::Value::Text(t)) = &a.value {
                    self.name = Some(t.clone());
                }
                return false;
            }
            ("name-apply", _) => {
                let you = self.facts.as_ref().and_then(|f| f.you.as_ref());
                let name = self.name.as_deref().map(dialogs::plain_name);
                if let (Some(you), Some(name)) = (you, name)
                    && !name.is_empty()
                    && name != you.name
                    && !self.asked.values().any(|a| matches!(a, Asked::Name))
                {
                    self.error = None;
                    self.ask(Change::Name(name), Asked::Name);
                }
            }
            ("photo", _) if reachable => self.request = Some(Request::Photo),
            ("password", None) => self.request = Some(Request::OwnPassword),
            ("add", _) if reachable => self.request = Some(Request::Add),
            ("admin", Some(uid)) if self.asked_admin(uid).is_none() => {
                if let Some(person) = self.person(uid) {
                    let on = !person.admin;
                    self.error = None;
                    self.ask(Change::Admin(uid, on), Asked::Admin(uid, on));
                }
            }
            ("password", Some(uid)) if self.person(uid).is_some() => {
                self.request = Some(Request::Password(uid))
            }
            ("delete", Some(uid)) if self.person(uid).is_some() && !self.deleting(uid) => {
                self.request = Some(Request::Delete(uid))
            }
            _ => return false,
        }
        true
    }

    /// The photo picked in the file chooser: decoded off the window's thread, then framed.
    pub fn photo_chosen(&mut self, path: &Path) {
        let path: PathBuf = path.into();
        let (send, reply) = mpsc::channel();
        let spawned = std::thread::Builder::new()
            .name("users-photo".into())
            .spawn(move || {
                let _ = send.send(decode_photo(&path));
            });
        match spawned {
            Ok(_) => self.photo = Some(reply),
            Err(e) => {
                eprintln!("nidara-settings-view: users: {e}");
                self.error = Some((None, "settings.users.err.picture"));
            }
        }
    }

    /// The square of `photo` chosen in the cropper: it becomes your picture.
    pub fn framed(&mut self, photo: Photo, crop: nk::Crop) {
        self.error = None;
        if !self.ask(
            Change::Photo {
                image: photo.image,
                crop,
            },
            Asked::Photo,
        ) {
            self.error = Some((None, "settings.users.err.picture"));
        }
    }

    /// The account `uid` and its home folder, confirmed.
    pub fn delete(&mut self, uid: u32) {
        self.error = None;
        if !self.ask(Change::Delete(uid), Asked::Delete(uid)) {
            self.error = Some((Some(uid), "settings.users.err.delete"));
        }
    }

    /// The worker, lent to a dialog that waits on its answers; `restore` gives it back.
    pub fn lend(&mut self) -> Option<dialogs::Lent> {
        Some(dialogs::Lent {
            watch: self.watch.take()?,
            sequence: self.sequence,
            kept: Vec::new(),
            facts: None,
        })
    }

    pub fn restore(&mut self, lent: dialogs::Lent) {
        self.watch = Some(lent.watch);
        self.sequence = lent.sequence;
        self.events(lent.kept);
    }

    fn status(&self, types: &TypeScale, e: &Exports) -> Result<Option<Node>, String> {
        let key = match &self.facts {
            None => "settings.native.loading",
            Some(f) if !f.reachable => "settings.users.err.unreachable",
            Some(_) => return Ok(None),
        };
        Ok(Some(label("users/status", key, types, e)?))
    }

    fn error_row(
        &self,
        whose: Option<u32>,
        types: &TypeScale,
        e: &Exports,
    ) -> Result<Option<Node>, String> {
        match self.error {
            Some((w, key)) if w == whose => Ok(Some(label("users/error", key, types, e)?)),
            _ => Ok(None),
        }
    }

    /// Users: you, then the others.
    pub fn rows(&self, types: &TypeScale, e: &Exports) -> Result<Vec<Node>, String> {
        let body = || types.style(Type::Body, Weight::Regular);
        let small = || types.style(Type::Small, Weight::Regular);
        if let Some(status) = self.status(types, e)? {
            return Ok(vec![status]);
        }
        let facts = self.facts.as_ref().expect("read");
        let mut rows = Vec::new();
        if let Some(you) = &facts.you {
            let busy = |what: fn(&Asked) -> bool| self.asked.values().any(what);
            let picture = nk::Column::new(
                "users/you/picture/column",
                vec![
                    avatar("users/you/picture", you, LARGE),
                    nk::Button::new(
                        "users/you/picture/change",
                        e.text("settings.users.avatar.change")?,
                        "users:photo",
                        body(),
                    )
                    .enabled(self.photo.is_none() && !busy(|a| matches!(a, Asked::Photo)))
                    .into(),
                ],
            )
            .gap(Space::S2)
            .align(nk::Align::Center)
            .padding(nk::Padding::all(Space::S3));
            let name = self.name.as_deref().unwrap_or(&you.name);
            let naming = busy(|a| matches!(a, Asked::Name));
            let changed = self
                .name
                .as_deref()
                .map(dialogs::plain_name)
                .is_some_and(|n| !n.is_empty() && n != you.name);
            let name_row =
                nk::ListRow::new("users/you/name", e.text("settings.users.name")?, body())
                    .subtitle(e.text("settings.users.name.desc")?, small())
                    .trailing(
                        nk::Row::new(
                            "users/you/name/controls",
                            vec![
                                nk::Entry::new(
                                    "users/you/name/entry",
                                    e.text("settings.users.name")?,
                                    "users:name",
                                    name,
                                )
                                .submit("users:name-apply")
                                .enabled(!naming)
                                .into(),
                                nk::Button::new(
                                    "users/you/name/apply",
                                    e.text("settings.users.name.apply")?,
                                    "users:name-apply",
                                    body(),
                                )
                                .enabled(changed && !naming)
                                .into(),
                            ],
                        )
                        .gap(Space::S2)
                        .align(nk::Align::Center),
                    );
            group(
                &mut rows,
                "users/you",
                "settings.users.group.profile",
                vec![
                    picture.into(),
                    name_row.into(),
                    nk::ListRow::new("users/you/user", e.text("settings.users.username")?, body())
                        .trailing(
                            nk::Label::new("users/you/user/value", &you.user, body())
                                .ink(nk::Ink::Dim),
                        )
                        .into(),
                ],
                types,
                e,
            )?;
            if let Some(error) = self.error_row(None, types, e)? {
                rows.push(error);
            }
            group(
                &mut rows,
                "users/security",
                "settings.users.group.security",
                vec![
                    nk::ListRow::new(
                        "users/security/password",
                        e.text("settings.users.password")?,
                        body(),
                    )
                    .subtitle(e.text("settings.users.password.subtitle")?, small())
                    .trailing(nk::Button::new(
                        "users/security/password/change",
                        e.text("settings.users.password.change")?,
                        "users:password",
                        body(),
                    ))
                    .into(),
                ],
                types,
                e,
            )?;
        }
        let mut others: Vec<Node> = facts
            .others
            .iter()
            .map(|p| {
                let key = format!("users/other/{}", p.uid);
                let subtitle = if p.admin {
                    format!("{} · {}", p.user, e.text("settings.users.other.admin")?)
                } else {
                    p.user.clone()
                };
                Ok(nk::ListRow::new(key.clone(), &p.name, body())
                    .subtitle(subtitle, small())
                    .leading(avatar(&format!("{key}/picture"), p, SMALL))
                    .trailing(nk::Image::new(format!("{key}/more"), "nd-pan-end", 16.).alpha(0.4))
                    .action(format!("page:{}", person_page(p.uid)))
                    .into())
            })
            .collect::<Result<_, String>>()?;
        if others.is_empty() {
            others.push(
                nk::ListRow::new(
                    "users/other/none",
                    e.text("settings.users.other.empty")?,
                    body(),
                )
                .into(),
            );
        }
        others.push(
            nk::ListRow::new(
                "users/other/add",
                e.text("settings.users.other.add")?,
                body(),
            )
            .leading(nk::Image::new("users/other/add/icon", "nd-contact-new", 20.).alpha(0.7))
            .action("users:add")
            .into(),
        );
        group(
            &mut rows,
            "users/other",
            "settings.users.group.other",
            others,
            types,
            e,
        )?;
        Ok(rows)
    }

    /// One other account's page.
    pub fn person_rows(
        &self,
        page: &str,
        types: &TypeScale,
        e: &Exports,
    ) -> Result<Vec<Node>, String> {
        let body = || types.style(Type::Body, Weight::Regular);
        let small = || types.style(Type::Small, Weight::Regular);
        if let Some(status) = self.status(types, e)? {
            return Ok(vec![status]);
        }
        let Some(p) = person_of(page).and_then(|uid| self.person(uid)) else {
            return Ok(vec![label(
                "users/person/gone",
                "settings.users.other.gone",
                types,
                e,
            )?]);
        };
        let key = format!("users/person/{}", p.uid);
        let deleting = self.deleting(p.uid);
        let admin = self.asked_admin(p.uid);
        let mut rows = vec![
            nk::Group::new(
                format!("{key}/header/group"),
                nk::Column::new(
                    format!("{key}/header/rows"),
                    vec![
                        nk::ListRow::new(
                            format!("{key}/header"),
                            &p.name,
                            types.style(Type::Body, Weight::Medium),
                        )
                        .subtitle(&p.user, small())
                        .leading(avatar(&format!("{key}/picture"), p, HEADER))
                        .into(),
                    ],
                ),
            )
            .into(),
        ];
        let account = vec![
            nk::ListRow::new(
                format!("{key}/admin"),
                e.text("settings.users.other.admin")?,
                body(),
            )
            .subtitle(e.text("settings.users.other.admin.desc")?, small())
            .trailing(
                nk::Switch::new(
                    format!("{key}/admin/switch"),
                    e.text("settings.users.other.admin")?,
                    format!("users:admin:{}", p.uid),
                    admin.unwrap_or(p.admin),
                )
                .enabled(admin.is_none() && !deleting),
            )
            .into(),
            nk::ListRow::new(
                format!("{key}/password"),
                e.text("settings.users.password")?,
                body(),
            )
            .trailing(
                nk::Button::new(
                    format!("{key}/password/change"),
                    e.text("settings.users.password.change")?,
                    format!("users:password:{}", p.uid),
                    body(),
                )
                .enabled(!deleting),
            )
            .into(),
        ];
        rows.push(
            nk::Group::new(
                format!("{key}/account/group"),
                nk::Column::new(format!("{key}/account/rows"), account),
            )
            .into(),
        );
        if let Some(error) = self.error_row(Some(p.uid), types, e)? {
            rows.push(error);
        }
        rows.push(
            nk::Row::new(
                format!("{key}/delete/row"),
                vec![
                    nk::Button::new(
                        format!("{key}/delete"),
                        e.text("settings.users.other.delete")?,
                        format!("users:delete:{}", p.uid),
                        body(),
                    )
                    .appearance(nk::ButtonAppearance::Destructive)
                    .enabled(!deleting)
                    .into(),
                ],
            )
            .justify(nk::Justify::End)
            .into(),
        );
        Ok(rows)
    }
}

/// A person's picture, or the default glyph.
fn avatar(key: &str, p: &Person, size: f64) -> Node {
    let avatar = nk::Avatar::new(key, size);
    match &p.picture {
        Some(id) => avatar.picture(id.clone()).into(),
        None => avatar.into(),
    }
}

fn label(key: &str, text: &str, types: &TypeScale, e: &Exports) -> Result<Node, String> {
    Ok(nk::Label::new(key, e.text(text)?, types.style(Type::Body, Weight::Regular)).into())
}

fn group(
    rows: &mut Vec<Node>,
    key: &str,
    title: &str,
    items: Vec<Node>,
    types: &TypeScale,
    e: &Exports,
) -> Result<(), String> {
    rows.push(
        nk::Label::new(
            format!("{key}/title"),
            e.text(title)?,
            types.style(Type::Body, Weight::Medium),
        )
        .into(),
    );
    rows.push(
        nk::Group::new(
            format!("{key}/group"),
            nk::Column::new(format!("{key}/rows"), items),
        )
        .into(),
    );
    Ok(())
}

/// A photo for the cropper: decoded whole and upright, no larger than `PHOTO` across, with a
/// preview the cropper draws.
fn decode_photo(path: &Path) -> Result<Photo, String> {
    let image = crate::image_load::decode_whole(
        path,
        crate::image_load::Budget {
            encoded_bytes: 64 << 20,
            decoded_bytes: 512 << 20,
        },
    )?;
    let image = if image.width().max(image.height()) > PHOTO {
        image.resize(PHOTO, PHOTO, image::imageops::FilterType::Triangle)
    } else {
        image
    };
    let preview = image.thumbnail(PREVIEW, PREVIEW).into_rgba8();
    let (w, h) = preview.dimensions();
    let preview = Raster::from_rgba(
        w.try_into().map_err(|_| "preview width")?,
        h.try_into().map_err(|_| "preview height")?,
        preview.into_raw(),
    )?;
    Ok(Photo {
        image: Arc::new(image.into_rgba8()),
        preview: Arc::new(preview),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn person(uid: u32, name: &str, admin: bool) -> Person {
        Person {
            uid,
            user: name.to_lowercase(),
            name: name.into(),
            admin,
            picture: None,
        }
    }

    fn users() -> Users {
        Users {
            facts: Some(Facts {
                reachable: true,
                you: Some(person(1000, "Angel", true)),
                others: vec![person(1001, "Jane", false)],
                ..Facts::default()
            }),
            ..Users::default()
        }
    }

    fn press(action: &str, value: Option<nk::Value>) -> Activated {
        Activated {
            key: nk::Key("k".into()),
            action: action.into(),
            value,
        }
    }

    #[test]
    fn a_person_page_is_named_by_uid() {
        assert_eq!(person_page(1001), "users/1001");
        assert_eq!(person_of("users/1001"), Some(1001));
        assert_eq!(person_of("users/jane"), None);
        assert!(shown(Some("users")) && shown(Some("users/1001")));
        assert!(!shown(Some("apps")) && !shown(None));
    }

    #[test]
    fn the_buttons_ask_for_their_dialogs_and_only_for_accounts_that_exist() {
        let mut u = users();
        assert!(u.activate(&press("users:password", None)));
        assert!(matches!(u.take_request(), Some(Request::OwnPassword)));
        assert!(u.activate(&press("users:password:1001", None)));
        assert!(matches!(u.take_request(), Some(Request::Password(1001))));
        assert!(u.activate(&press("users:delete:1001", None)));
        assert!(matches!(u.take_request(), Some(Request::Delete(1001))));
        assert!(!u.activate(&press("users:delete:1999", None)));
        assert!(u.take_request().is_none());
        assert!(u.activate(&press("users:add", None)));
        assert!(matches!(u.take_request(), Some(Request::Add)));
        // Without the service there is nothing to add to.
        u.facts.as_mut().unwrap().reachable = false;
        assert!(!u.activate(&press("users:add", None)));
    }

    #[test]
    fn an_answer_ends_what_it_was_asked_for_and_says_what_went_wrong() {
        let mut u = users();
        u.asked.insert(4, Asked::Admin(1001, true));
        u.asked.insert(5, Asked::Delete(1001));
        assert_eq!(u.asked_admin(1001), Some(true));
        assert!(u.deleting(1001));
        u.events(vec![Event::Done {
            sequence: 4,
            result: Err(Failure::Denied),
        }]);
        assert_eq!(u.asked_admin(1001), None);
        assert_eq!(u.error, Some((Some(1001), "settings.users.err.denied")));
        u.events(vec![Event::Done {
            sequence: 5,
            result: Ok(None),
        }]);
        assert!(u.take_gone());
        assert!(!u.take_gone());
    }

    #[test]
    fn the_name_typed_is_kept_until_the_accounts_say_it() {
        let mut u = users();
        u.activate(&press(
            "users:name",
            Some(nk::Value::Text("Ángel A.".into())),
        ));
        assert_eq!(u.name.as_deref(), Some("Ángel A."));
        let mut facts = u.facts.clone().unwrap();
        facts.you.as_mut().unwrap().name = "Ángel A.".into();
        u.events(vec![Event::Facts(facts)]);
        assert_eq!(u.name, None);
    }
}
