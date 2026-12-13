// SPDX-License-Identifier: GPL-3.0-or-later
//! The two questions the desktop portals ask the user through the shell (#1194): may an app
//! use the camera, the microphone, the location… (`Consent`), and which screen or window may
//! it see (`ScreenShare`). The portal side has no window; the shell draws the question as a
//! system dialog of the kit, in the prompt slot polkit's and the alerts' dialogs share.
//!
//! ```text
//! app ─portal─▶ xdg-desktop-portal ─impl.Access─▶ nidara-portal ─Consent─▶ consent.rs
//! app ─portal─▶ xdg-desktop-portal ─ScreenCast─▶ xdpw ─▶ nidara-share-chooser ─ScreenShare─▶ share.rs
//! ```
//!
//! The trust boundary is polkit's kind:
//! - No Shell1 capability, IPC command or MCP verb answers a question.
//! - Each serves one caller, checked on every call: Consent the current owner of the portal
//!   backend's name, ScreenShare a chooser started by xdg-desktop-portal-wlr (its process
//!   ancestry, by full path). Both with our UID.
//! - Owning the backend's name, or starting a chooser, lets a process ASK, never answer.
//! - A refusal, Escape, window close, Consent.Close, loss of a caller, session lock or
//!   failure to open cannot grant access. ScreenShare receives no request handle:
//!   see apps/shell/PORTALS.md for the xdpw 0.8.4 withdrawal limitation.
//!
//! Keeping an agent with control of other apps from pressing Allow is not here: it is one rule
//! for every system dialog, made with the AI permissions' containment (#1069, owner 12-12).
pub(crate) mod consent;
mod run;
pub(crate) mod share;

use crate::shell1::Status;
use futures_lite::{StreamExt, future};
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};
use zbus::{
    fdo::{DBusProxy, Error},
    message::Header,
    names::UniqueName,
    zvariant::{OwnedValue, Value},
};

pub const CONSENT_PATH: &str = "/org/nidara/Shell/Consent";
pub const SHARE_PATH: &str = "/org/nidara/Shell/ScreenShare";
/// The portal backend (`bin/nidara-portal`) owns this name; only its owner may ask.
const BACKEND: &str = "org.freedesktop.impl.portal.desktop.nidara";
/// xdpw runs the chooser (`config/portal/xdpw-nidara.conf`) under `sh -c`.
const XDPW: &str = "/usr/lib/xdg-desktop-portal-wlr";
const WLR_BACKEND: &str = "org.freedesktop.impl.portal.desktop.wlr";
/// How far up from the chooser xdpw may be: the chooser, its `sh`, xdpw.
const ANCESTRY: usize = 4;

/// Portal response codes: granted, refused by the user, ended some other way.
const GRANTED: u32 = 0;
const REFUSED: u32 = 1;
const ENDED: u32 = 2;

fn uid() -> u32 {
    unsafe { libc::getuid() }
}

fn sender<'a>(header: &'a Header<'_>) -> Result<UniqueName<'a>, Error> {
    header
        .sender()
        .cloned()
        .ok_or_else(|| Error::AccessDenied("missing sender".into()))
}

/// Our UID, and the caller's PID.
async fn same_user(dbus: &DBusProxy<'_>, sender: &UniqueName<'_>) -> Result<u32, Error> {
    let credentials = dbus
        .get_connection_credentials(sender.clone().into())
        .await
        .map_err(|e| Error::AccessDenied(e.to_string()))?;
    if credentials.unix_user_id() != Some(uid()) {
        return Err(Error::AccessDenied("another user's process".into()));
    }
    credentials
        .process_id()
        .ok_or_else(|| Error::AccessDenied("missing PID".into()))
}

/// Is `sender` the portal backend now? Looked up per call: it is activated and restarts.
async fn from_backend(dbus: &DBusProxy<'_>, sender: &UniqueName<'_>) -> Result<(), Error> {
    let owner = dbus
        .get_name_owner(BACKEND.try_into().unwrap())
        .await
        .map_err(|_| Error::AccessDenied("the portal backend is not running".into()))?;
    if owner.as_str() != sender.as_str() {
        return Err(Error::AccessDenied(
            "only the Nidara portal backend may ask for consent".into(),
        ));
    }
    same_user(dbus, sender).await.map(|_| ())
}

/// One process as the ancestry walk sees it: its program, its parent and its owner.
pub(crate) struct Process {
    pub exe: PathBuf,
    pub parent: u32,
    pub uid: u32,
}

fn process(pid: u32) -> Option<Process> {
    let exe = std::fs::read_link(format!("/proc/{pid}/exe")).ok()?;
    let status = std::fs::read_to_string(format!("/proc/{pid}/status")).ok()?;
    let field = |name: &str| {
        status
            .lines()
            .find_map(|l| l.strip_prefix(name))
            .and_then(|v| v.split_whitespace().next()?.parse().ok())
    };
    Some(Process {
        exe,
        parent: field("PPid:")?,
        uid: field("Uid:")?,
    })
}

/// Does `pid`, or one of its first ancestors, run xdpw, all of them ours? A process gone
/// mid-walk, or one we may not read, is not the portal's.
pub(crate) fn started_by(
    pid: u32,
    portal: &Path,
    uid: u32,
    lookup: impl Fn(u32) -> Option<Process>,
) -> bool {
    let mut pid = pid;
    for _ in 0..ANCESTRY {
        if pid <= 1 {
            return false;
        }
        let Some(p) = lookup(pid) else { return false };
        if p.uid != uid {
            return false;
        }
        if p.exe == portal {
            return true;
        }
        pid = p.parent;
    }
    false
}

async fn from_xdpw(dbus: &DBusProxy<'_>, sender: &UniqueName<'_>) -> Result<(), Error> {
    let pid = same_user(dbus, sender).await?;
    if started_by(pid, Path::new(XDPW), uid(), process) {
        Ok(())
    } else {
        Err(Error::AccessDenied(
            "only a chooser started by xdg-desktop-portal-wlr may ask".into(),
        ))
    }
}

/// Captured at receipt, before the first bus round trip. A lock followed by
/// an unlock cannot revive a question, even while checking its caller.
#[derive(Clone)]
struct Request {
    status: Arc<Status>,
    generation: Option<usize>,
    withdrawn: async_channel::Receiver<()>,
}

impl Request {
    fn new(status: &Arc<Status>) -> (async_channel::Sender<()>, Self) {
        let (withdraw, withdrawn) = async_channel::bounded(1);
        (
            withdraw,
            Self {
                status: status.clone(),
                generation: status.unlocked_generation(),
                withdrawn,
            },
        )
    }

    fn current(&self) -> bool {
        self.generation.is_some()
            && self.status.unlocked_generation() == self.generation
            && !self.withdrawn.is_closed()
    }

    /// Subscribe before opening a window. The consent backend can lose its
    /// well-known name without leaving the bus. The chooser has only its
    /// unique name. In either case recheck after subscribing and before
    /// returning an answer, giving withdrawal priority over a ready reply.
    async fn wait<T>(
        &self,
        dbus: &DBusProxy<'_>,
        sender: &UniqueName<'_>,
        watched: &str,
        open: impl FnOnce(Self) -> async_channel::Receiver<T>,
    ) -> Result<Option<T>, Error> {
        if !self.current() {
            return Ok(None);
        }
        let mut gone = dbus
            .receive_name_owner_changed_with_args(&[(0, watched)])
            .await?;
        let owns_name = || async {
            dbus.get_name_owner(watched.try_into().expect("validated bus name"))
                .await
                .is_ok_and(|owner| owner.as_str() == sender.as_str())
        };
        if !owns_name().await || !self.current() {
            return Ok(None);
        }
        let ended = async {
            future::or(
                async {
                    let _ = gone.next().await;
                },
                async {
                    let _ = self.withdrawn.recv().await;
                },
            )
            .await;
            None
        };
        let answer = async {
            let answer = open(self.clone()).recv().await.ok()?;
            (owns_name().await && self.current()).then_some(answer)
        };
        Ok(future::or(ended, answer).await)
    }
}

/// `org.nidara.Shell.Consent`: an app may, or may not, use something only the user grants.
pub struct Consent {
    status: Arc<Status>,
    /// Open questions by the portal's request handle, so `Close` withdraws the right one.
    open: Mutex<HashMap<String, async_channel::Sender<()>>>,
}

impl Consent {
    pub fn new(status: Arc<Status>) -> Self {
        Self {
            status,
            open: Mutex::default(),
        }
    }
}

#[zbus::interface(name = "org.nidara.Shell.Consent")]
impl Consent {
    #[allow(clippy::too_many_arguments)]
    async fn access_dialog(
        &self,
        handle: String,
        app_id: String,
        // A system dialog has no parent (#1185): Hyalo centres it, above every window.
        _parent_window: String,
        title: String,
        subtitle: String,
        body: String,
        options: HashMap<String, OwnedValue>,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] connection: &zbus::Connection,
    ) -> Result<(u32, HashMap<String, OwnedValue>), Error> {
        let (withdraw, request) = Request::new(&self.status);
        let sender = sender(&header)?;
        let dbus = DBusProxy::new(connection).await?;
        from_backend(&dbus, &sender).await?;
        let question = consent::Question::read(app_id, title, subtitle, body, &options);
        let fixed = question.fixed.clone();
        if let Some(old) = self
            .open
            .lock()
            .unwrap()
            .insert(handle.clone(), withdraw.clone())
        {
            old.close();
            self.status.wake_prompt_waiters();
        }
        let result = request
            .wait(&dbus, &sender, BACKEND, |r| consent::open(r, question))
            .await;
        // A Close or replacement that won the handle also wins over a late answer.
        let current = {
            let mut open = self.open.lock().unwrap();
            if open.get(&handle).is_some_and(|s| s.same_channel(&withdraw)) {
                open.remove(&handle);
                request.current()
            } else {
                false
            }
        };
        withdraw.close();
        self.status.wake_prompt_waiters();
        let (code, mut choices) = match result?.filter(|_| current) {
            Some(consent::Answer::Granted(choices)) => (GRANTED, choices),
            Some(consent::Answer::Refused(choices)) => (REFUSED, choices),
            Some(consent::Answer::Ended) | None => (ENDED, Vec::new()),
        };
        // Every id the app asked about comes back, drawn or not.
        for (id, value) in fixed {
            if !choices.iter().any(|(c, _)| *c == id) {
                choices.push((id, value));
            }
        }
        let mut results = HashMap::new();
        if !choices.is_empty() {
            let value = OwnedValue::try_from(Value::from(choices))
                .map_err(|e| Error::Failed(e.to_string()))?;
            results.insert("choices".to_owned(), value);
        }
        Ok((code, results))
    }

    async fn close(
        &self,
        handle: String,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] connection: &zbus::Connection,
    ) -> Result<(), Error> {
        let sender = sender(&header)?;
        let dbus = DBusProxy::new(connection).await?;
        from_backend(&dbus, &sender).await?;
        // Withdrawing answers the open question as ended, never granted.
        if let Some(withdraw) = self.open.lock().unwrap().remove(&handle) {
            withdraw.close();
            self.status.wake_prompt_waiters();
        }
        Ok(())
    }
}

/// `org.nidara.Shell.ScreenShare`: which screen or window an app may see.
pub struct ScreenShare {
    status: Arc<Status>,
}

impl ScreenShare {
    pub fn new(status: Arc<Status>) -> Self {
        Self { status }
    }
}

#[zbus::interface(name = "org.nidara.Shell.ScreenShare")]
impl ScreenShare {
    /// The index of the line chosen, or -1: xdpw accepts only a line it offered.
    async fn choose(
        &self,
        lines: Vec<String>,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] connection: &zbus::Connection,
    ) -> Result<i32, Error> {
        let (withdraw, request) = Request::new(&self.status);
        let sender = sender(&header)?;
        let dbus = DBusProxy::new(connection).await?;
        // xdpw can die with its GJS child still waiting on Choose. Watch
        // its name before checking ancestry. The name can only withdraw
        // a question, never authorize one.
        let mut backend = dbus
            .receive_name_owner_changed_with_args(&[(0, WLR_BACKEND)])
            .await?;
        from_xdpw(&dbus, &sender).await?;
        let result = future::or(
            async {
                let _ = backend.next().await;
                Ok(None)
            },
            request.wait(&dbus, &sender, sender.as_str(), |r| share::open(r, lines)),
        )
        .await;
        // The chooser gone: a question still waiting for the slot stops waiting.
        withdraw.close();
        self.status.wake_prompt_waiters();
        Ok(match result? {
            Some(Some(index)) => i32::try_from(index).unwrap_or(-1),
            _ => -1,
        })
    }
}

#[cfg(test)]
mod bus_tests;
#[cfg(test)]
mod headless;

#[cfg(test)]
mod tests {
    use super::*;

    fn tree(pid: u32) -> Option<Process> {
        // 40 = xdpw (ours), 41 = its sh, 42 = the chooser; 50 = another user's xdpw and
        // 52 its chooser; 60 a shell started by hand, 62 a chooser under it.
        let (exe, parent, uid) = match pid {
            40 => (XDPW, 1, 1000),
            41 => ("/usr/bin/sh", 40, 1000),
            42 => ("/usr/lib/nidara/nidara-share-chooser", 41, 1000),
            50 => (XDPW, 1, 1001),
            52 => ("/usr/lib/nidara/nidara-share-chooser", 50, 1000),
            60 => ("/usr/bin/bash", 1, 1000),
            61 => ("/usr/local/bin/xdg-desktop-portal-wlr", 60, 1000),
            62 => ("/usr/lib/nidara/nidara-share-chooser", 61, 1000),
            _ => return None,
        };
        Some(Process {
            exe: exe.into(),
            parent,
            uid,
        })
    }

    #[test]
    fn only_a_chooser_under_our_xdpw_may_ask_which_screen() {
        let xdpw = Path::new(XDPW);
        assert!(
            started_by(42, xdpw, 1000, tree),
            "the chooser under xdpw's sh"
        );
        assert!(started_by(40, xdpw, 1000, tree), "xdpw itself");
        assert!(!started_by(52, xdpw, 1000, tree), "another user's xdpw");
        assert!(
            !started_by(62, xdpw, 1000, tree),
            "a program named like xdpw elsewhere"
        );
        assert!(!started_by(60, xdpw, 1000, tree), "anything else");
        assert!(!started_by(99, xdpw, 1000, tree), "a process gone mid-walk");
        assert!(!started_by(1, xdpw, 1000, tree), "init");
    }

    #[test]
    fn xdpw_more_than_four_levels_up_is_not_the_caller() {
        let deep = |pid: u32| {
            Some(Process {
                exe: if pid == 10 {
                    XDPW.into()
                } else {
                    "/usr/bin/sh".into()
                },
                parent: pid - 1,
                uid: 1000,
            })
        };
        assert!(started_by(13, Path::new(XDPW), 1000, deep));
        assert!(!started_by(14, Path::new(XDPW), 1000, deep));
    }
}
