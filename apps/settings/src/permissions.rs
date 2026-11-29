// SPDX-License-Identifier: GPL-3.0-or-later
//! A Flatpak's permissions, on its own page in Apps (#1103 8h): what the portal asks the
//! person for while the app runs, and what Flatpak gave it when it was installed.
//!
//! Both are read and written where every other tool does (Flatseal, GNOME Settings, a
//! terminal), so a change made anywhere shows here, and the other way round:
//!
//! - **Run time.** xdg-desktop-portal keeps what was answered in a consent prompt in
//!   `org.freedesktop.impl.portal.PermissionStore`, one table per kind, keyed by Flatpak ID.
//!   No entry is Ask (the portal prompts the next time), `["yes"]` is Allow, `["no"]` Deny,
//!   so Ask deletes the entry. Measured with xdg-desktop-portal 1.22.1 from inside a
//!   Flatpak: the camera is `devices`/`camera`, the wallpaper `wallpaper`/`wallpaper`.
//!   The microphone is no portal permission at all: it is the `pulseaudio` socket, below.
//! - **Install.** The app's `metadata` [Context] is what it declared; the override keyfiles
//!   are what was changed, applied in flatpak's order (system `global`, system app, user
//!   `global`, user app), `!name` removing. `flatpak override --user` writes the last layer
//!   and `--reset` deletes it, which is "what the app requested". `flatpak info
//!   --show-permissions` prints the merged set, which cannot say what was declared.
//!   Measured with flatpak 1.18.2: `!home` alone leaves `host`, the whole disk, so revoking
//!   the home folder revokes both. Changes apply from the app's next launch.
//!
//! The worker reads both when the page opens, and again after each change it makes and
//! each one it is told of: the store's Changed signal, and inotify on the user overrides
//! directory. It lives as long as its `Watch`.
use futures_lite::{StreamExt, future::race};
use std::{
    collections::{BTreeMap, BTreeSet},
    ffi::CString,
    future::Future,
    io::Read,
    os::{
        fd::{AsRawFd, FromRawFd, OwnedFd},
        unix::ffi::OsStrExt,
    },
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::mpsc,
    time::{Duration, Instant},
};

const BUS: &str = "org.freedesktop.impl.portal.PermissionStore";
const PATH: &str = "/org/freedesktop/impl/portal/PermissionStore";
const IFACE: &str = "org.freedesktop.impl.portal.PermissionStore";
const NOT_FOUND: &str = "org.freedesktop.portal.Error.NotFound";

/// A decision in the portal's store.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Decision {
    /// No decision recorded: the portal asks the next time.
    Ask,
    Allow,
    Deny,
}
/// In the order a page offers them.
pub const DECISIONS: [Decision; 3] = [Decision::Ask, Decision::Allow, Decision::Deny];

/// What the portal asks a person for while a Flatpak runs, and Nidara can be asked on this
/// desktop. Background is not here: no backend serves it on Nidara (tech-debt #89).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Portal {
    Camera,
    Wallpaper,
}
/// In the order a page shows them; a `Facts::portal` is indexed by it.
pub const PORTAL: [Portal; 2] = [Portal::Camera, Portal::Wallpaper];

impl Portal {
    pub fn name(self) -> &'static str {
        match self {
            Portal::Camera => "camera",
            Portal::Wallpaper => "wallpaper",
        }
    }
    fn table(self) -> &'static str {
        match self {
            Portal::Camera => "devices",
            Portal::Wallpaper => "wallpaper",
        }
    }
    fn id(self) -> &'static str {
        match self {
            Portal::Camera => "camera",
            Portal::Wallpaper => "wallpaper",
        }
    }
}

/// What Flatpak gives an app at install, never asking.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Install {
    Network,
    /// The `pulseaudio` socket: playback AND recording, there is no separate microphone.
    Sound,
    Gpu,
    Home,
}
/// In the order a page shows them; a `Granted` is indexed by it.
pub const INSTALL: [Install; 4] = [
    Install::Network,
    Install::Sound,
    Install::Gpu,
    Install::Home,
];

struct Spec {
    group: &'static str,
    /// Any of these present = the app has it.
    granted_by: &'static [&'static str],
    /// The one a grant adds.
    grant: &'static str,
    on: &'static str,
    off: &'static str,
}

const GROUPS: [&str; 4] = ["shared", "sockets", "devices", "filesystems"];

impl Install {
    pub fn name(self) -> &'static str {
        match self {
            Install::Network => "network",
            Install::Sound => "sound",
            Install::Gpu => "gpu",
            Install::Home => "home",
        }
    }
    fn spec(self) -> Spec {
        match self {
            Install::Network => Spec {
                group: "shared",
                granted_by: &["network"],
                grant: "network",
                on: "--share",
                off: "--unshare",
            },
            Install::Sound => Spec {
                group: "sockets",
                granted_by: &["pulseaudio"],
                grant: "pulseaudio",
                on: "--socket",
                off: "--nosocket",
            },
            // `all` hands over every device node, the GPU's among them.
            Install::Gpu => Spec {
                group: "devices",
                granted_by: &["dri", "all"],
                grant: "dri",
                on: "--device",
                off: "--nodevice",
            },
            Install::Home => Spec {
                group: "filesystems",
                granted_by: &["home", "host"],
                grant: "home",
                on: "--filesystem",
                off: "--nofilesystem",
            },
        }
    }
    /// `flatpak override` arguments that give it, or take it away: revoking takes every name
    /// that grants it.
    fn flags(self, on: bool) -> Vec<String> {
        let s = self.spec();
        if on {
            vec![format!("{}={}", s.on, s.grant)]
        } else {
            s.granted_by
                .iter()
                .map(|n| format!("{}={n}", s.off))
                .collect()
        }
    }
}

/// What Flatpak gives the app, by `INSTALL`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Granted {
    /// What its manifest asked for.
    pub declared: [bool; 4],
    /// What it gets on its next launch.
    pub effective: [bool; 4],
}

impl Granted {
    /// Whether anything differs from what the app asked for: what Restore undoes.
    pub fn changed(&self) -> bool {
        self.declared != self.effective
    }
}

/// What is true of the app's permissions now.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Facts {
    /// Read after the change of this sequence was made, and every one before it.
    pub after: u64,
    /// By `PORTAL`; none when the store cannot be reached.
    pub portal: Option<[Decision; 2]>,
    /// None when the app is not installed as a Flatpak here.
    pub install: Option<Granted>,
}

/// A change asked of the worker.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Change {
    Portal(Portal, Decision),
    Install(Install, bool),
    /// Every install permission back to what the app asked for.
    Reset,
}

#[derive(Debug, PartialEq)]
pub enum Event {
    Facts(Facts),
    /// The change of this sequence could not be made; the facts after it follow.
    Failed {
        sequence: u64,
        error: String,
    },
}

/// One app's permissions followed while its page is shown. Dropping it ends the worker.
pub struct Watch {
    asks: async_channel::Sender<(u64, Change)>,
    events: mpsc::Receiver<Event>,
}

impl Watch {
    /// Follows the Flatpak `app`; none for a name that is not a Flatpak ID, which is never
    /// put in a path or handed to `flatpak`.
    pub fn start(app: &str) -> Option<Self> {
        if !valid(app) {
            return None;
        }
        let app = app.to_owned();
        let (asks, asked) = async_channel::unbounded();
        let (send, events) = mpsc::channel();
        std::thread::Builder::new()
            .name("app-permissions".into())
            .spawn(move || async_io::block_on(run(app, asked, send)))
            .map_err(|e| eprintln!("nidara-settings-view: permissions worker: {e}"))
            .ok()?;
        Some(Self { asks, events })
    }

    /// Asks for a change; false when the worker is gone.
    pub fn ask(&self, sequence: u64, change: Change) -> bool {
        self.asks.try_send((sequence, change)).is_ok()
    }

    /// What the worker said since last asked.
    pub fn events(&self) -> Vec<Event> {
        self.events.try_iter().collect()
    }
}

/// A Flatpak application ID as flatpak takes one: three or more dot-separated elements of
/// ASCII letters, digits, `_` and `-`, none starting with a digit or `-`.
pub fn valid(id: &str) -> bool {
    let elements: Vec<&str> = id.split('.').collect();
    id.len() <= 255
        && elements.len() >= 3
        && elements.iter().all(|e| {
            e.chars()
                .next()
                .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
                && e.chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
        })
}

// ── Install permissions: two layers of keyfiles ──────────────────────────────────────────

fn data_home() -> PathBuf {
    std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .unwrap_or_else(|| {
            PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".local/share")
        })
}

/// The user installation, where its overrides live too; `FLATPAK_USER_DIR` moves both.
fn user_dir() -> PathBuf {
    std::env::var_os("FLATPAK_USER_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| data_home().join("flatpak"))
}

fn system_dir() -> PathBuf {
    std::env::var_os("FLATPAK_SYSTEM_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/var/lib/flatpak"))
}

/// The `[Context]` lists of a flatpak keyfile (an app's metadata or an override), by key.
fn context(text: &str) -> BTreeMap<String, Vec<String>> {
    let mut out = BTreeMap::new();
    let mut inside = false;
    for line in text.lines() {
        let line = line.trim_start();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some(group) = line.strip_prefix('[') {
            inside = group.trim_end().strip_suffix(']') == Some("Context");
            continue;
        }
        let Some((key, value)) = line.split_once('=').filter(|_| inside) else {
            continue;
        };
        let key = key.trim_end();
        if GROUPS.contains(&key) {
            // A key given twice: the last one, as GKeyFile reads it.
            out.insert(key.to_owned(), list(value.trim_start()));
        }
    }
    out
}

/// A GKeyFile list: `;`-separated, `\;` a literal one, `\s` `\n` `\t` `\r` `\\` escapes.
fn list(value: &str) -> Vec<String> {
    let mut items = Vec::new();
    let mut item = String::new();
    let mut chars = value.chars();
    while let Some(c) = chars.next() {
        match c {
            '\\' => match chars.next() {
                Some('s') => item.push(' '),
                Some('n') => item.push('\n'),
                Some('t') => item.push('\t'),
                Some('r') => item.push('\r'),
                Some(';') => item.push(';'),
                Some('\\') => item.push('\\'),
                Some(other) => {
                    item.push('\\');
                    item.push(other);
                }
                None => item.push('\\'),
            },
            ';' => items.push(std::mem::take(&mut item)),
            c => item.push(c),
        }
    }
    items.push(item);
    items.retain(|i| !i.trim().is_empty());
    items
}

/// A filesystem entry carries a mode (`home:ro`, `xdg-download:create`); the name counts.
fn entry_name<'a>(group: &str, entry: &'a str) -> &'a str {
    if group != "filesystems" {
        return entry;
    }
    [":ro", ":rw", ":create"]
        .iter()
        .find_map(|m| entry.strip_suffix(m))
        .unwrap_or(entry)
}

type Sets = BTreeMap<&'static str, BTreeSet<String>>;

fn apply(sets: &mut Sets, layer: &BTreeMap<String, Vec<String>>) {
    for group in GROUPS {
        let set = sets.entry(group).or_default();
        for entry in layer.get(group).into_iter().flatten() {
            match entry.strip_prefix('!') {
                Some(name) => set.remove(entry_name(group, name)),
                None => set.insert(entry_name(group, entry).to_owned()),
            };
        }
    }
}

fn granted(sets: &Sets) -> [bool; 4] {
    INSTALL.map(|i| {
        let s = i.spec();
        s.granted_by
            .iter()
            .any(|n| sets.get(s.group).is_some_and(|set| set.contains(*n)))
    })
}

/// Both layers, from the metadata and the overrides of the installations at `user` and
/// `system`; none when the app is installed in neither.
fn read_install_in(app: &str, user: &Path, system: &Path) -> Option<Granted> {
    let metadata = [user, system]
        .iter()
        .map(|dir| dir.join("app").join(app).join("current/active/metadata"))
        .find(|p| p.exists())?;
    let mut sets = Sets::new();
    apply(
        &mut sets,
        &context(&std::fs::read_to_string(metadata).ok()?),
    );
    let declared = granted(&sets);
    for dir in [system, user] {
        for name in ["global", app] {
            if let Ok(text) = std::fs::read_to_string(dir.join("overrides").join(name)) {
                apply(&mut sets, &context(&text));
            }
        }
    }
    Some(Granted {
        declared,
        effective: granted(&sets),
    })
}

fn read_install(app: &str) -> Option<Granted> {
    read_install_in(app, &user_dir(), &system_dir())
}

/// Runs `flatpak override --user …`, the interface Flatseal and GNOME Settings drive too.
async fn flatpak(args: Vec<String>) -> Result<(), String> {
    let mut child = Command::new("flatpak")
        .arg("override")
        .arg("--user")
        .args(&args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("flatpak: {e}"))?;
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        if let Some(status) = child.try_wait().map_err(|e| format!("flatpak: {e}"))? {
            if status.success() {
                return Ok(());
            }
            let mut said = String::new();
            if let Some(mut stderr) = child.stderr.take() {
                let _ = stderr.read_to_string(&mut said);
            }
            return Err(format!("flatpak override: {status}: {}", said.trim()));
        }
        if Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            return Err("flatpak override took too long".into());
        }
        async_io::Timer::after(Duration::from_millis(20)).await;
    }
}

/// The user overrides directory, followed by inotify.
struct Notify(async_io::Async<OwnedFd>);

impl Notify {
    /// Creates the directory first: a directory that does not exist cannot be watched, and
    /// `flatpak override` creates this same one on its first write.
    fn new(dir: &Path) -> Result<Self, String> {
        std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        // SAFETY: a plain syscall; the result is checked before it is owned.
        let fd = unsafe { libc::inotify_init1(libc::IN_NONBLOCK | libc::IN_CLOEXEC) };
        if fd < 0 {
            return Err(format!("inotify: {}", std::io::Error::last_os_error()));
        }
        // SAFETY: `fd` was just opened and nothing else owns it.
        let fd = unsafe { OwnedFd::from_raw_fd(fd) };
        let path = CString::new(dir.as_os_str().as_bytes()).map_err(|e| e.to_string())?;
        let mask = libc::IN_CREATE
            | libc::IN_DELETE
            | libc::IN_CLOSE_WRITE
            | libc::IN_MOVED_TO
            | libc::IN_MOVED_FROM;
        // SAFETY: a valid inotify descriptor and a NUL-terminated path.
        if unsafe { libc::inotify_add_watch(fd.as_raw_fd(), path.as_ptr(), mask) } < 0 {
            return Err(format!("inotify: {}", std::io::Error::last_os_error()));
        }
        Ok(Self(async_io::Async::new(fd).map_err(|e| e.to_string())?))
    }

    /// Waits for anything in the directory to change, and takes every event waiting. Any
    /// change is read again: the files are a few lines, and another app's is rare.
    async fn changed(&self) -> Result<(), String> {
        self.0.readable().await.map_err(|e| e.to_string())?;
        let mut buffer = [0u8; 4096];
        loop {
            // SAFETY: reads into a buffer of the length given.
            let n = unsafe {
                libc::read(
                    self.0.get_ref().as_raw_fd(),
                    buffer.as_mut_ptr().cast(),
                    buffer.len(),
                )
            };
            if n > 0 {
                continue;
            }
            let error = std::io::Error::last_os_error();
            if n < 0 && error.kind() == std::io::ErrorKind::WouldBlock {
                return Ok(());
            }
            return Err(format!("inotify: {error}"));
        }
    }
}

// ── Run-time permissions: the portal's store ─────────────────────────────────────────────

enum Failure {
    /// The table or the entry does not exist: nobody was asked.
    NotFound,
    Other(String),
}

async fn bounded<T>(future: impl Future<Output = Result<T, Failure>>) -> Result<T, Failure> {
    race(future, async {
        async_io::Timer::after(Duration::from_secs(3)).await;
        Err(Failure::Other("the permission store did not answer".into()))
    })
    .await
}

async fn call<B>(conn: &zbus::Connection, method: &str, body: &B) -> Result<zbus::Message, Failure>
where
    B: serde::Serialize + zbus::zvariant::DynamicType,
{
    bounded(async {
        conn.call_method(Some(BUS), PATH, Some(IFACE), method, body)
            .await
            .map_err(|e| match e {
                zbus::Error::MethodError(name, _, _) if name.as_str() == NOT_FOUND => {
                    Failure::NotFound
                }
                e => Failure::Other(e.to_string()),
            })
    })
    .await
}

fn decision(values: &[String]) -> Decision {
    match values.first().map(String::as_str) {
        Some("yes") => Decision::Allow,
        Some("no") => Decision::Deny,
        _ => Decision::Ask,
    }
}

/// The app's decisions; none when the store cannot be reached.
async fn portal(conn: Option<&zbus::Connection>, app: &str) -> Option<[Decision; 2]> {
    let conn = conn?;
    let mut out = [Decision::Ask; 2];
    for (slot, p) in out.iter_mut().zip(PORTAL) {
        *slot = match call(conn, "GetPermission", &(p.table(), p.id(), app)).await {
            Ok(reply) => decision(&reply.body().deserialize::<Vec<String>>().ok()?),
            Err(Failure::NotFound) => Decision::Ask,
            Err(Failure::Other(error)) => {
                eprintln!("nidara-settings-view: the permission store: {error}");
                return None;
            }
        };
    }
    Some(out)
}

async fn change(conn: Option<&zbus::Connection>, app: &str, c: Change) -> Result<(), String> {
    let failed = |f| match f {
        Failure::NotFound => "no such permission".to_owned(),
        Failure::Other(e) => e,
    };
    match c {
        Change::Portal(p, d) => {
            let conn = conn.ok_or("no session bus")?;
            match d {
                // Ask is no decision: the entry goes. Nothing to delete is Ask already.
                Decision::Ask => {
                    match call(conn, "DeletePermission", &(p.table(), p.id(), app)).await {
                        Ok(_) | Err(Failure::NotFound) => Ok(()),
                        Err(f) => Err(failed(f)),
                    }
                }
                Decision::Allow | Decision::Deny => {
                    let value = if d == Decision::Allow { "yes" } else { "no" };
                    call(
                        conn,
                        "SetPermission",
                        &(p.table(), true, p.id(), app, vec![value]),
                    )
                    .await
                    .map(drop)
                    .map_err(failed)
                }
            }
        }
        Change::Install(i, on) => {
            let mut args = i.flags(on);
            args.push(app.to_owned());
            flatpak(args).await
        }
        Change::Reset => flatpak(vec!["--reset".into(), app.to_owned()]).await,
    }
}

/// Whether a Changed signal is of a permission the page shows:
/// `(s table, s id, b deleted, v data, a{sas} permissions)`.
fn ours(message: &zbus::Message) -> bool {
    type Changed = (
        String,
        String,
        bool,
        zbus::zvariant::OwnedValue,
        std::collections::HashMap<String, Vec<String>>,
    );
    message
        .body()
        .deserialize::<Changed>()
        .is_ok_and(|(table, id, ..)| PORTAL.iter().any(|p| p.table() == table && p.id() == id))
}

async fn run(
    app: String,
    asked: async_channel::Receiver<(u64, Change)>,
    send: mpsc::Sender<Event>,
) {
    let conn = race(
        async { zbus::Connection::session().await.map_err(|e| e.to_string()) },
        async {
            async_io::Timer::after(Duration::from_secs(3)).await;
            Err("the session bus did not answer".into())
        },
    )
    .await
    .map_err(|e| eprintln!("nidara-settings-view: permissions: {e}"))
    .ok();
    // Any sender: the store may be started again, and a Changed from elsewhere only makes it
    // read again.
    let mut changes = match &conn {
        Some(conn) => {
            let rule = zbus::MatchRule::builder()
                .msg_type(zbus::message::Type::Signal)
                .interface(IFACE)
                .and_then(|r| r.member("Changed"))
                .and_then(|r| r.path(PATH))
                .map(|r| r.build());
            match rule {
                Ok(rule) => zbus::MessageStream::for_match_rule(rule, conn, Some(16))
                    .await
                    .map_err(|e| eprintln!("nidara-settings-view: permissions: {e}"))
                    .ok(),
                Err(_) => None,
            }
        }
        None => None,
    };
    let mut facts = Facts {
        after: 0,
        portal: portal(conn.as_ref(), &app).await,
        install: read_install(&app),
    };
    let mut notify = facts
        .install
        .is_some()
        .then(|| Notify::new(&user_dir().join("overrides")))
        .and_then(|n| {
            n.map_err(|e| eprintln!("nidara-settings-view: permissions: {e}"))
                .ok()
        });
    if send.send(Event::Facts(facts.clone())).is_err() {
        return;
    }
    enum Next {
        Ask(Option<(u64, Change)>),
        Store(Option<zbus::Result<zbus::Message>>),
        Files(Result<(), String>),
    }
    loop {
        let next = race(
            race(async { Next::Ask(asked.recv().await.ok()) }, async {
                match &mut changes {
                    Some(stream) => Next::Store(stream.next().await),
                    None => std::future::pending().await,
                }
            }),
            async {
                match &notify {
                    Some(n) => Next::Files(n.changed().await),
                    None => std::future::pending().await,
                }
            },
        )
        .await;
        match next {
            // The page went away.
            Next::Ask(None) => return,
            Next::Ask(Some((sequence, c))) => {
                if let Err(error) = change(conn.as_ref(), &app, c).await {
                    eprintln!("nidara-settings-view: changing a permission of {app}: {error}");
                    if send.send(Event::Failed { sequence, error }).is_err() {
                        return;
                    }
                }
                facts.after = sequence;
                match c {
                    Change::Portal(..) => facts.portal = portal(conn.as_ref(), &app).await,
                    Change::Install(..) | Change::Reset => facts.install = read_install(&app),
                }
            }
            Next::Store(None) => {
                changes = None;
                continue;
            }
            Next::Store(Some(Ok(message))) if ours(&message) => {
                facts.portal = portal(conn.as_ref(), &app).await;
            }
            Next::Store(Some(_)) => continue,
            Next::Files(Ok(())) => facts.install = read_install(&app),
            Next::Files(Err(error)) => {
                eprintln!("nidara-settings-view: permissions: {error}");
                notify = None;
                continue;
            }
        }
        if send.send(Event::Facts(facts.clone())).is_err() {
            return;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_flatpak_id_is_followed() {
        for id in [
            "org.gnome.clocks",
            "com.valvesoftware.Steam",
            "io.github.a_b.My-App",
        ] {
            assert!(valid(id), "{id}");
        }
        for id in [
            "",
            "firefox",
            "org.gnome",
            "org..clocks",
            "org.gnome.clocks/../../x",
            "--reset.a.b",
            "org.gnome.1clocks",
            "org.gnome.clocks ",
        ] {
            assert!(!valid(id), "{id}");
        }
    }

    #[test]
    fn a_keyfile_s_context_lists_read_as_gkeyfile_reads_them() {
        let c = context(
            "[Application]\nname=org.example.App\nsockets=x11;\n\n# a comment\n[Context]\n\
             sockets=wayland;pulseaudio;\nfilesystems = xdg-download:ro;~/My\\sFiles;a\\;b\n\
             devices=dri;\ndevices=all;\n[Session Bus Policy]\nshared=network;\n",
        );
        assert_eq!(c["sockets"], ["wayland", "pulseaudio"]);
        assert_eq!(c["filesystems"], ["xdg-download:ro", "~/My Files", "a;b"]);
        // Twice: the last.
        assert_eq!(c["devices"], ["all"]);
        // Another group's keys are not the context's.
        assert!(!c.contains_key("shared"));
    }

    /// A scratch installation holding one app, its metadata only.
    fn installation(metadata: &str) -> (PathBuf, PathBuf) {
        static N: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let root = std::env::temp_dir().join(format!(
            "nk-permissions-{}-{}",
            std::process::id(),
            N.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        ));
        let _ = std::fs::remove_dir_all(&root);
        let active = root.join("user/app/org.example.Probe/x86_64/stable/active");
        std::fs::create_dir_all(&active).unwrap();
        std::fs::create_dir_all(root.join("sys")).unwrap();
        std::os::unix::fs::symlink(
            "x86_64/stable",
            root.join("user/app/org.example.Probe/current"),
        )
        .unwrap();
        std::fs::write(active.join("metadata"), metadata).unwrap();
        (root.join("user"), root.join("sys"))
    }

    #[test]
    fn what_the_app_asked_for_and_what_it_gets_are_read_apart() {
        let (user, system) = installation(
            "[Context]\nsockets=wayland;pulseaudio;\ndevices=all;\nfilesystems=host;xdg-download:ro;\n",
        );
        let read = || read_install_in("org.example.Probe", &user, &system).unwrap();
        let g = read();
        // Network, sound, GPU (through `all`), home (through `host`).
        assert_eq!(g.declared, [false, true, true, true]);
        assert_eq!(g.effective, g.declared);
        assert!(!g.changed());
        // The user's layer: sound and the home folder taken away, the network given.
        std::fs::create_dir_all(user.join("overrides")).unwrap();
        std::fs::write(
            user.join("overrides/org.example.Probe"),
            "[Context]\nshared=network;\nsockets=!pulseaudio;\nfilesystems=!home;!host;\n",
        )
        .unwrap();
        let g = read();
        assert_eq!(g.effective, [true, false, true, false]);
        assert!(g.changed());
        // `!home` alone leaves `host`: the home folder is still there.
        std::fs::write(
            user.join("overrides/org.example.Probe"),
            "[Context]\nfilesystems=!home;\n",
        )
        .unwrap();
        assert!(read().effective[3]);
        // The system's global layer comes first; the user's app layer last.
        std::fs::create_dir_all(system.join("overrides")).unwrap();
        std::fs::write(
            system.join("overrides/global"),
            "[Context]\nshared=network;\n",
        )
        .unwrap();
        std::fs::write(
            user.join("overrides/org.example.Probe"),
            "[Context]\nshared=!network;\n",
        )
        .unwrap();
        assert!(!read().effective[0]);
        // Not installed here.
        assert_eq!(read_install_in("org.example.Other", &user, &system), None);
        let _ = std::fs::remove_dir_all(user.parent().unwrap());
    }

    #[test]
    fn revoking_takes_every_name_that_grants_it() {
        assert_eq!(
            Install::Home.flags(false),
            ["--nofilesystem=home", "--nofilesystem=host"]
        );
        assert_eq!(
            Install::Gpu.flags(false),
            ["--nodevice=dri", "--nodevice=all"]
        );
        assert_eq!(Install::Home.flags(true), ["--filesystem=home"]);
        assert_eq!(Install::Sound.flags(true), ["--socket=pulseaudio"]);
        assert_eq!(Install::Network.flags(false), ["--unshare=network"]);
    }

    #[test]
    fn the_store_s_values_are_the_three_decisions() {
        let v = |s: &[&str]| s.iter().map(|x| x.to_string()).collect::<Vec<_>>();
        assert_eq!(decision(&v(&["yes"])), Decision::Allow);
        assert_eq!(decision(&v(&["no"])), Decision::Deny);
        assert_eq!(decision(&v(&[])), Decision::Ask);
        assert_eq!(decision(&v(&["ask"])), Decision::Ask);
    }
}
