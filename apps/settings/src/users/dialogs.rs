// SPDX-License-Identifier: GPL-3.0-or-later
//! Users' dialogs, each a kit dialog window over Settings: adding an account, another
//! account's password, your own, and framing your photo. A dialog that waits on an answer
//! stays open while it waits (the administrator's prompt is up meanwhile), says what went
//! wrong in itself, and closes once the change is made.
use super::accounts::{Change, Crypted, Event, Facts, Failure, Watch};
use super::passwd::{self, Outcome};
use crate::exports::Exports;
use nk::assemblies::{DialogAnswer, DialogButton, DialogContent, DialogUpdate};
use nk::{Activated, Node, Secret, Space, Type, Value, Weight, Window, WindowStyle};

pub type Result<T> = std::result::Result<T, String>;
/// The window's appearance when it changed since last asked.
pub type Appearance<'a> = &'a mut dyn FnMut() -> Result<Option<(WindowStyle, bool)>>;

fn button(
    e: &Exports,
    id: &str,
    label: &str,
    default: bool,
    enabled: bool,
) -> Result<DialogButton> {
    Ok(DialogButton {
        id: id.into(),
        label: e.text(label)?.to_owned(),
        default,
        cancel: id == "cancel",
        destructive: false,
        enabled,
    })
}

pub fn delete_alert(e: &Exports, name: &str, user: &str) -> Result<nk::assemblies::Alert> {
    let title = e.text("settings.users.other.delete.confirm.title")?;
    let message = e.text("settings.users.other.delete.confirm.message")?;
    let detail = e.text("settings.users.other.delete.confirm.detail")?;
    Ok(nk::assemblies::Alert {
        title: title.to_owned(),
        message: message.replace("{0}", name),
        detail: Some(detail.replace("{0}", user)),
        countdown: None,
        buttons: vec![
            button(e, "cancel", "settings.users.other.cancel", false, true)?,
            DialogButton {
                destructive: true,
                ..button(e, "delete", "settings.users.other.delete", false, true)?
            },
        ],
    })
}

/// The worker lent to a dialog while it is open, and what the dialog did with it: events
/// that were not its own are kept for the page.
pub struct Lent {
    pub watch: Watch,
    pub sequence: u64,
    pub kept: Vec<Event>,
    pub facts: Option<Facts>,
}

impl Lent {
    fn ask(&mut self, change: Change) -> Option<u64> {
        self.sequence += 1;
        self.watch
            .ask(self.sequence, change)
            .then_some(self.sequence)
    }
    /// The answer to `asked`, keeping every other event.
    fn answer(&mut self, asked: u64) -> Option<std::result::Result<Option<u32>, Failure>> {
        let mut answer = None;
        for event in self.watch.events() {
            match event {
                Event::Done { sequence, result } if sequence == asked => answer = Some(result),
                Event::Facts(facts) => {
                    self.facts = Some(facts.clone());
                    self.kept.push(Event::Facts(facts));
                }
                other => self.kept.push(other),
            }
        }
        answer
    }
}

fn row(key: &str, title: &str, control: Node, host: &Window) -> Node {
    nk::ListRow::new(
        format!("{key}/row"),
        title,
        host.look().types.style(Type::Body, Weight::Regular),
    )
    .trailing(control)
    .into()
}

fn group(key: &str, rows: Vec<Node>) -> Node {
    nk::Group::new(
        format!("{key}/group"),
        nk::Column::new(format!("{key}/rows"), rows),
    )
    .into()
}

fn message(key: &str, text: &str, host: &Window) -> Node {
    nk::Label::new(
        key,
        text,
        host.look().types.style(Type::Small, Weight::Regular),
    )
    .into()
}

fn secret(value: Option<&Value>) -> Option<Secret> {
    match value {
        Some(Value::Secret(s)) => Some(s.clone()),
        _ => None,
    }
}

fn filled(s: &Option<Secret>) -> &str {
    s.as_ref().map_or("", Secret::as_str)
}

/// A login name as `useradd` takes one and AccountsService checks it: a lowercase letter or
/// `_` first, then lowercase letters, digits, `_` and `-`, at most 32.
pub fn valid_user(name: &str) -> bool {
    let mut chars = name.chars();
    name.len() <= 32
        && chars
            .next()
            .is_some_and(|c| c.is_ascii_lowercase() || c == '_')
        && chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '-')
}

/// A full name as the passwd file can hold it: no `:`, `,` or line breaks, trimmed.
pub fn plain_name(name: &str) -> String {
    name.chars()
        .filter(|c| !matches!(c, ':' | ',' | '\n' | '\r'))
        .collect::<String>()
        .trim()
        .to_owned()
}

/// "Add user…": a full name, a login name, a password or none (the account is made
/// locked), and whether it administers the machine.
pub struct AddUser<'a> {
    pub lent: &'a mut Lent,
    pub e: &'a Exports,
    pub appearance: Appearance<'a>,
    name: String,
    user: String,
    password: Option<Secret>,
    again: Option<Secret>,
    admin: bool,
    asked: Option<u64>,
    /// Made, without its password yet: Create only sets the password again.
    made: Option<u32>,
    error: Option<&'static str>,
    done: bool,
}

impl<'a> AddUser<'a> {
    pub fn new(lent: &'a mut Lent, e: &'a Exports, appearance: Appearance<'a>) -> Self {
        Self {
            lent,
            e,
            appearance,
            name: String::new(),
            user: String::new(),
            password: None,
            again: None,
            admin: false,
            asked: None,
            made: None,
            error: None,
            done: false,
        }
    }
    pub fn spec(e: &Exports) -> Result<nk::assemblies::Dialog> {
        Ok(nk::assemblies::Dialog {
            title: e
                .text("settings.users.other.add")?
                .trim_end_matches('…')
                .to_owned(),
            close_label: e.text("settings.window.close")?.to_owned(),
            buttons: vec![
                button(e, "cancel", "settings.users.other.cancel", false, true)?,
                button(e, "create", "settings.users.other.create", true, false)?,
            ],
        })
    }
    fn mismatch(&self) -> bool {
        self.again.is_some() && filled(&self.password) != filled(&self.again)
    }
    fn ready(&self) -> bool {
        self.asked.is_none()
            && valid_user(&self.user)
            && filled(&self.password) == filled(&self.again)
    }
    fn complaint(&self) -> Option<&'static str> {
        if !self.user.is_empty() && !valid_user(&self.user) {
            Some("settings.users.other.err.username")
        } else if self.mismatch() {
            Some("settings.users.other.err.pwmatch")
        } else {
            self.error
        }
    }
}

impl DialogContent for AddUser<'_> {
    fn content(&mut self, host: &Window) -> Node {
        let e = self.e;
        let t = |k: &str| e.text(k).unwrap_or(k).to_owned();
        let free = self.asked.is_none();
        let identity = free && self.made.is_none();
        let rows = vec![
            row(
                "users/add/name",
                &t("settings.users.other.fullname"),
                nk::Entry::new(
                    "users/add/name",
                    t("settings.users.other.fullname"),
                    "users:add:name",
                    &self.name,
                )
                .placeholder(t("settings.users.other.fullname.placeholder"))
                .enabled(identity)
                .into(),
                host,
            ),
            row(
                "users/add/user",
                &t("settings.users.other.username"),
                nk::Entry::new(
                    "users/add/user",
                    t("settings.users.other.username"),
                    "users:add:user",
                    &self.user,
                )
                .placeholder(t("settings.users.other.username.placeholder"))
                .enabled(identity)
                .into(),
                host,
            ),
            nk::ListRow::new(
                "users/add/password/row",
                t("settings.users.other.pw"),
                host.look().types.style(Type::Body, Weight::Regular),
            )
            .subtitle(
                t("settings.users.other.pw.placeholder"),
                host.look().types.style(Type::Small, Weight::Regular),
            )
            .trailing(
                nk::PasswordEntry::new(
                    "users/add/password",
                    t("settings.users.other.pw"),
                    "users:add:password",
                )
                .enabled(free),
            )
            .into(),
            row(
                "users/add/again",
                &t("settings.users.other.pw2"),
                nk::PasswordEntry::new(
                    "users/add/again",
                    t("settings.users.other.pw2"),
                    "users:add:again",
                )
                .enabled(free)
                .into(),
                host,
            ),
            row(
                "users/add/admin",
                &t("settings.users.other.admin"),
                nk::Switch::new(
                    "users/add/admin",
                    t("settings.users.other.admin"),
                    "users:add:admin",
                    self.admin,
                )
                .enabled(identity)
                .into(),
                host,
            ),
        ];
        let mut content = vec![group("users/add", rows)];
        if let Some(complaint) = self.complaint() {
            content.push(message("users/add/error", &t(complaint), host));
        }
        nk::Column::new("users/add/content", content)
            .gap(Space::S2)
            .into()
    }
    fn activated(&mut self, a: Activated) -> nk_wayland::Result<()> {
        match (a.action.as_str(), a.value.as_ref()) {
            ("users:add:name", Some(Value::Text(t))) => self.name.clone_from(t),
            ("users:add:user", Some(Value::Text(t))) => self.user = t.trim().to_owned(),
            ("users:add:password", v) => self.password = secret(v),
            ("users:add:again", v) => self.again = secret(v),
            ("users:add:admin", _) => self.admin = !self.admin,
            _ => return Ok(()),
        }
        self.error = None;
        Ok(())
    }
    fn buttons(&self) -> Option<Vec<DialogButton>> {
        let e = self.e;
        Some(vec![
            button(e, "cancel", "settings.users.other.cancel", false, true).ok()?,
            button(
                e,
                "create",
                "settings.users.other.create",
                true,
                self.ready(),
            )
            .ok()?,
        ])
    }
    fn respond(&mut self, answer: &DialogAnswer, _: Option<&str>) -> nk_wayland::Result<bool> {
        if *answer != DialogAnswer::Button("create".into()) {
            return Ok(true);
        }
        if !self.ready() {
            return Ok(false);
        }
        let password = match &self.password {
            Some(p) if !p.as_str().is_empty() => Some(Crypted::new(p)?),
            _ => None,
        };
        let change = match (self.made, password) {
            (Some(uid), Some(p)) => Change::Password(uid, p),
            // Made already, and now without a password: it stays locked.
            (Some(_), None) => return Ok(true),
            (None, password) => Change::Create {
                user: self.user.clone(),
                name: plain_name(&self.name),
                admin: self.admin,
                password,
            },
        };
        self.error = None;
        self.asked = self.lent.ask(change);
        if self.asked.is_none() {
            self.error = Some("settings.users.other.err.create");
        }
        Ok(false)
    }
    fn withdrawn(&self) -> bool {
        self.done
    }
    fn poll(&mut self) -> nk_wayland::Result<DialogUpdate> {
        let mut update = DialogUpdate {
            appearance: (self.appearance)()?,
            ..Default::default()
        };
        let Some(asked) = self.asked else {
            return Ok(update);
        };
        let Some(result) = self.lent.answer(asked) else {
            return Ok(update);
        };
        self.asked = None;
        update.content_changed = true;
        match result {
            Ok(_) => self.done = true,
            Err(Failure::Denied) => self.error = Some("settings.users.err.denied"),
            Err(Failure::Exists) => self.error = Some("settings.users.other.err.exists"),
            Err(Failure::Unset(uid)) => {
                self.made = Some(uid);
                self.error = Some("settings.users.other.err.pw-set");
            }
            Err(Failure::Other(_)) if self.made.is_some() => {
                self.error = Some("settings.users.other.err.pw-set")
            }
            Err(Failure::Other(_)) => self.error = Some("settings.users.other.err.create"),
        }
        Ok(update)
    }
}

/// Another account's password, set by an administrator: the new one twice.
pub struct SetPassword<'a> {
    pub lent: &'a mut Lent,
    pub e: &'a Exports,
    pub appearance: Appearance<'a>,
    uid: u32,
    password: Option<Secret>,
    again: Option<Secret>,
    asked: Option<u64>,
    error: Option<&'static str>,
    done: bool,
}

impl<'a> SetPassword<'a> {
    pub fn new(lent: &'a mut Lent, e: &'a Exports, appearance: Appearance<'a>, uid: u32) -> Self {
        Self {
            lent,
            e,
            appearance,
            uid,
            password: None,
            again: None,
            asked: None,
            error: None,
            done: false,
        }
    }
    pub fn spec(e: &Exports, name: &str) -> Result<nk::assemblies::Dialog> {
        Ok(nk::assemblies::Dialog {
            title: format!("{} · {name}", e.text("settings.users.other.pw.change")?),
            close_label: e.text("settings.window.close")?.to_owned(),
            buttons: vec![
                button(e, "cancel", "settings.users.other.cancel", false, true)?,
                button(e, "apply", "settings.users.other.pw.apply", true, false)?,
            ],
        })
    }
    fn ready(&self) -> bool {
        self.asked.is_none()
            && !filled(&self.password).is_empty()
            && filled(&self.password) == filled(&self.again)
    }
}

impl DialogContent for SetPassword<'_> {
    fn content(&mut self, host: &Window) -> Node {
        let t = |k: &str| self.e.text(k).unwrap_or(k).to_owned();
        let free = self.asked.is_none();
        let mut content = vec![group(
            "users/password",
            vec![
                row(
                    "users/password/new",
                    &t("settings.users.password.new"),
                    nk::PasswordEntry::new(
                        "users/password/new",
                        t("settings.users.password.new"),
                        "users:pw:new",
                    )
                    .enabled(free)
                    .into(),
                    host,
                ),
                row(
                    "users/password/again",
                    &t("settings.users.other.pw2"),
                    nk::PasswordEntry::new(
                        "users/password/again",
                        t("settings.users.other.pw2"),
                        "users:pw:again",
                    )
                    .enabled(free)
                    .into(),
                    host,
                ),
            ],
        )];
        let mismatch = self.again.is_some() && filled(&self.password) != filled(&self.again);
        if let Some(complaint) = mismatch
            .then_some("settings.users.other.err.pwmatch")
            .or(self.error)
        {
            content.push(message("users/password/error", &t(complaint), host));
        }
        nk::Column::new("users/password/content", content)
            .gap(Space::S2)
            .into()
    }
    fn activated(&mut self, a: Activated) -> nk_wayland::Result<()> {
        match a.action.as_str() {
            "users:pw:new" => self.password = secret(a.value.as_ref()),
            "users:pw:again" => self.again = secret(a.value.as_ref()),
            _ => return Ok(()),
        }
        self.error = None;
        Ok(())
    }
    fn buttons(&self) -> Option<Vec<DialogButton>> {
        let e = self.e;
        Some(vec![
            button(e, "cancel", "settings.users.other.cancel", false, true).ok()?,
            button(
                e,
                "apply",
                "settings.users.other.pw.apply",
                true,
                self.ready(),
            )
            .ok()?,
        ])
    }
    fn respond(&mut self, answer: &DialogAnswer, _: Option<&str>) -> nk_wayland::Result<bool> {
        if *answer != DialogAnswer::Button("apply".into()) {
            return Ok(true);
        }
        let Some(password) = self.password.as_ref().filter(|_| self.ready()) else {
            return Ok(false);
        };
        let crypted = Crypted::new(password)?;
        self.error = None;
        self.asked = self.lent.ask(Change::Password(self.uid, crypted));
        if self.asked.is_none() {
            self.error = Some("settings.users.other.err.pw");
        }
        Ok(false)
    }
    fn withdrawn(&self) -> bool {
        self.done
    }
    fn poll(&mut self) -> nk_wayland::Result<DialogUpdate> {
        let mut update = DialogUpdate {
            appearance: (self.appearance)()?,
            ..Default::default()
        };
        if let Some(asked) = self.asked
            && let Some(result) = self.lent.answer(asked)
        {
            self.asked = None;
            update.content_changed = true;
            match result {
                Ok(_) => self.done = true,
                Err(Failure::Denied) => self.error = Some("settings.users.err.denied"),
                Err(_) => self.error = Some("settings.users.other.err.pw"),
            }
        }
        Ok(update)
    }
}

/// Your own password: the current one, then the new one twice, given to `passwd`.
pub struct OwnPassword<'a> {
    pub e: &'a Exports,
    pub appearance: Appearance<'a>,
    current: Option<Secret>,
    password: Option<Secret>,
    again: Option<Secret>,
    change: Option<passwd::Change>,
    error: Option<&'static str>,
    /// Bumped to empty the fields a failure asks for again.
    attempt: u32,
    done: bool,
}

impl<'a> OwnPassword<'a> {
    pub fn new(e: &'a Exports, appearance: Appearance<'a>) -> Self {
        Self {
            e,
            appearance,
            current: None,
            password: None,
            again: None,
            change: None,
            error: None,
            attempt: 0,
            done: false,
        }
    }
    pub fn spec(e: &Exports) -> Result<nk::assemblies::Dialog> {
        Ok(nk::assemblies::Dialog {
            title: e.text("settings.users.other.pw.change")?.to_owned(),
            close_label: e.text("settings.window.close")?.to_owned(),
            buttons: vec![
                button(e, "cancel", "settings.users.other.cancel", false, true)?,
                button(e, "apply", "settings.users.other.pw.apply", true, false)?,
            ],
        })
    }
    fn ready(&self) -> bool {
        self.change.is_none()
            && !filled(&self.current).is_empty()
            && !filled(&self.password).is_empty()
            && filled(&self.password) == filled(&self.again)
    }
}

impl DialogContent for OwnPassword<'_> {
    fn content(&mut self, host: &Window) -> Node {
        let t = |k: &str| self.e.text(k).unwrap_or(k).to_owned();
        let free = self.change.is_none();
        let n = self.attempt;
        let field = |id: &str, title: &str, action: &str| {
            row(
                &format!("users/own/{id}"),
                &t(title),
                nk::PasswordEntry::new(format!("users/own/{id}/{n}"), t(title), action)
                    .enabled(free)
                    .into(),
                host,
            )
        };
        let mut content = vec![group(
            "users/own",
            vec![
                field(
                    "current",
                    "settings.users.password.current",
                    "users:own:current",
                ),
                field("new", "settings.users.password.new", "users:own:new"),
                field("again", "settings.users.other.pw2", "users:own:again"),
            ],
        )];
        let mismatch = self.again.is_some() && filled(&self.password) != filled(&self.again);
        if let Some(complaint) = mismatch
            .then_some("settings.users.other.err.pwmatch")
            .or(self.error)
        {
            content.push(message("users/own/error", &t(complaint), host));
        }
        nk::Column::new("users/own/content", content)
            .gap(Space::S2)
            .into()
    }
    fn activated(&mut self, a: Activated) -> nk_wayland::Result<()> {
        match a.action.as_str() {
            "users:own:current" => self.current = secret(a.value.as_ref()),
            "users:own:new" => self.password = secret(a.value.as_ref()),
            "users:own:again" => self.again = secret(a.value.as_ref()),
            _ => return Ok(()),
        }
        self.error = None;
        Ok(())
    }
    fn buttons(&self) -> Option<Vec<DialogButton>> {
        let e = self.e;
        Some(vec![
            button(e, "cancel", "settings.users.other.cancel", false, true).ok()?,
            button(
                e,
                "apply",
                "settings.users.other.pw.apply",
                true,
                self.ready(),
            )
            .ok()?,
        ])
    }
    fn respond(&mut self, answer: &DialogAnswer, _: Option<&str>) -> nk_wayland::Result<bool> {
        if *answer != DialogAnswer::Button("apply".into()) {
            // An answer under way finishes on its own; passwd is not killed half-way.
            return Ok(true);
        }
        if !self.ready() {
            return Ok(false);
        }
        let (Some(current), Some(new)) = (self.current.clone(), self.password.clone()) else {
            return Ok(false);
        };
        self.error = None;
        self.change = Some(passwd::Change::start(current, new));
        Ok(false)
    }
    fn withdrawn(&self) -> bool {
        self.done
    }
    fn poll(&mut self) -> nk_wayland::Result<DialogUpdate> {
        let mut update = DialogUpdate {
            appearance: (self.appearance)()?,
            ..Default::default()
        };
        let Some(outcome) = self.change.as_ref().and_then(passwd::Change::poll) else {
            return Ok(update);
        };
        self.change = None;
        update.content_changed = true;
        match outcome {
            Outcome::Changed => self.done = true,
            Outcome::WrongCurrent => {
                self.error = Some("settings.users.password.err.current");
                self.current = None;
                self.attempt += 1;
            }
            Outcome::Rejected => {
                self.error = Some("settings.users.password.err.rejected");
                (self.password, self.again) = (None, None);
                self.attempt += 1;
            }
            Outcome::Failed => self.error = Some("settings.users.password.err.failed"),
        }
        Ok(update)
    }
}

/// The picture under the window's pictures while the photo is framed.
pub const CROP_PICTURE: &str = "users/crop";

/// Framing a photo: the square of it your picture shows.
pub struct Frame<'a> {
    pub e: &'a Exports,
    pub appearance: Appearance<'a>,
    pub size: (u32, u32),
    pub crop: nk::Crop,
}

impl<'a> Frame<'a> {
    pub fn new(e: &'a Exports, appearance: Appearance<'a>, size: (u32, u32)) -> Self {
        Self {
            e,
            appearance,
            size,
            crop: nk::Crop::whole(size),
        }
    }
    pub fn spec(e: &Exports) -> Result<nk::assemblies::Dialog> {
        Ok(nk::assemblies::Dialog {
            title: e.text("settings.users.avatar.crop.title")?.to_owned(),
            close_label: e.text("settings.window.close")?.to_owned(),
            buttons: vec![
                button(e, "cancel", "settings.users.other.cancel", false, true)?,
                button(e, "use", "settings.users.avatar.crop.use", true, true)?,
            ],
        })
    }
}

impl DialogContent for Frame<'_> {
    fn content(&mut self, host: &Window) -> Node {
        let t = |k: &str| self.e.text(k).unwrap_or(k).to_owned();
        nk::Column::new(
            "users/crop/content",
            vec![
                nk::ImageCropper::new(
                    "users/crop",
                    t("settings.users.avatar.crop.title"),
                    t("settings.users.crop.zoom"),
                    "users:crop",
                    CROP_PICTURE,
                    self.size,
                    self.crop,
                )
                .description(t("settings.users.avatar.crop.hint"))
                .into(),
                message(
                    "users/crop/hint",
                    &t("settings.users.avatar.crop.hint"),
                    host,
                ),
            ],
        )
        .gap(Space::S2)
        .align(nk::Align::Center)
        .into()
    }
    fn activated(&mut self, a: Activated) -> nk_wayland::Result<()> {
        if a.action == "users:crop"
            && let Some(crop) = nk::ImageCropper::apply(self.crop, self.size, a.value.as_ref())
        {
            self.crop = crop;
        }
        Ok(())
    }
    fn poll(&mut self) -> nk_wayland::Result<DialogUpdate> {
        Ok(DialogUpdate {
            appearance: (self.appearance)()?,
            ..Default::default()
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn login_names_are_what_useradd_takes() {
        for good in ["jane", "_svc", "j-doe", "a1", "x_y-z"] {
            assert!(valid_user(good), "{good}");
        }
        for bad in [
            "",
            "Jane",
            "1jane",
            "-jane",
            "ja ne",
            "jané",
            &"a".repeat(33),
        ] {
            assert!(!valid_user(bad), "{bad}");
        }
    }

    #[test]
    fn a_full_name_loses_what_would_break_the_passwd_line() {
        assert_eq!(plain_name("  Jane: Smith,\nJr  "), "Jane SmithJr");
    }
}
