// SPDX-License-Identifier: GPL-3.0-or-later
//! Shell1 (`crates/nidara-shell-ipc`), served by the process that paints the Rust shell.
//! Implemented surfaces are the dock, Apps and the Notification Center; OpenSettings is
//! handed to Settings' own entry point. Other members answer Unavailable (or Invalid
//! outside the vocabulary) and is never a no-op. The state is the hub's: locked, Apps
//! open or not, no island.
//!
//! Policy: FocusSurface is the common OpenSurface rule and GetState is Read, both open to
//! any caller on the session bus (`nidara-access`), so no caller is identified here.
use crate::hub::{HubEvent, Request};
use nidara_shell_ipc::{Error, INTERFACE, NAME, PATH, State, SurfaceState};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::Sender;
use zbus::blocking::Connection;

pub const CAPABILITIES: &[&str] = &[
    "focus:dock",
    "surface:app-grid",
    "notifications:banners",
    "surface:nc",
    "surface:cc",
    // Hyalo draws it (#1105); the shell passes the request on.
    "surface:overview",
    "settings",
    "capture:area",
    "osd:volume",
    "osd:brightness",
    "osd:keyboard-light",
    "osd:microphone",
    "osd:game-mode",
];
const SURFACES: &[&str] = &[
    "cc",
    "nc",
    "prism",
    "app-grid",
    "overview",
    "player",
    "agent",
    "about",
    "bar-overlay",
];

/// What the hub knows and the service answers from.
#[derive(Default)]
pub struct Status {
    pub nc: AtomicBool,
    pub bars: AtomicUsize,
    pub notifications: std::sync::Mutex<String>,
    pub locked: AtomicBool,
    pub docks: AtomicUsize,
    /// Apps is open.
    pub apps: AtomicBool,
    pub(crate) system_alert: AtomicBool,
    pub(crate) prompt_slots: std::sync::Mutex<crate::prompts::Slots>,
    pub(crate) prompt_slot_changed: std::sync::Condvar,
    pub(crate) alert_unlocked: AtomicBool,
    pub(crate) lock_generation: AtomicUsize,
}

impl Status {
    pub(crate) fn unlocked_generation(&self) -> Option<usize> {
        let generation = self.lock_generation.load(Ordering::Acquire);
        self.alert_unlocked
            .load(Ordering::Acquire)
            .then_some(generation)
    }

    pub(crate) fn wake_prompt_waiters(&self) {
        // Synchronize a change in the lock or polkit ticket with a waiter
        // moving from its validity check into Condvar::wait.
        let _slots = self.prompt_slots.lock().unwrap();
        self.prompt_slot_changed.notify_all();
    }

    pub fn update_alert_lock(&self, locked: bool) {
        if locked {
            self.alert_unlocked.store(false, Ordering::Release);
            self.lock_generation.fetch_add(1, Ordering::AcqRel);
            self.wake_prompt_waiters();
        } else {
            self.alert_unlocked.store(true, Ordering::Release);
        }
    }
}

pub fn state(locked: bool, apps: bool, nc: bool) -> State {
    State {
        locked,
        surfaces: vec![
            SurfaceState {
                name: "app-grid".into(),
                visible: apps,
            },
            SurfaceState {
                name: "nc".into(),
                visible: nc,
            },
        ],
        island: String::new(),
    }
}

/// Whether a toggle request can be carried out now.
pub fn toggle(surface: &str, locked: bool) -> Result<(), Error> {
    match surface {
        "app-grid" | "nc" | "cc" | "overview" if locked => {
            Err(Error::Unavailable("the session is locked".into()))
        }
        "app-grid" | "nc" | "cc" | "overview" => Ok(()),
        s if SURFACES.contains(&s) => Err(Error::Unavailable(format!("this shell has no {s} yet"))),
        other => Err(Error::Invalid(format!("unknown surface {other:?}"))),
    }
}

/// Whether a focus request can be carried out now.
pub fn focus(surface: &str, locked: bool, docks: usize) -> Result<(), Error> {
    match surface {
        "dock" if locked => Err(Error::Unavailable("the session is locked".into())),
        "dock" if docks == 0 => Err(Error::Unavailable("no dock is shown".into())),
        "dock" => Ok(()),
        "bar" => Err(Error::Unavailable("this shell has no bar yet".into())),
        other => Err(Error::Invalid(format!("unknown focus target {other:?}"))),
    }
}

/// What `ShowOSD` asks to show, when it can be shown now.
fn change(
    kind: &str,
    value: f64,
    muted: bool,
    locked: bool,
) -> Result<crate::indicator::Change, Error> {
    let named = crate::indicator::Kind::named(kind)
        .ok_or_else(|| Error::Invalid(format!("unknown OSD kind {kind:?}")))?;
    if !value.is_finite() || !(0. ..=1.).contains(&value) {
        return Err(Error::Invalid(format!("{value} is not within 0 and 1")));
    }
    if locked {
        return Err(Error::Unavailable("the session is locked".into()));
    }
    Ok(crate::indicator::Change {
        kind: named,
        value,
        muted,
    })
}

struct Shell1 {
    status: Arc<Status>,
    hub: Sender<HubEvent>,
}

#[zbus::interface(name = "org.nidara.Shell1")]
impl Shell1 {
    #[zbus(property)]
    fn available(&self) -> bool {
        true
    }
    #[zbus(property)]
    fn capabilities(&self) -> Vec<&str> {
        CAPABILITIES.to_vec()
    }
    fn get_notification_state(&self) -> String {
        {
            let s = self.status.notifications.lock().unwrap();
            if s.is_empty() {
                "{\"available\":false,\"banners\":[]}".into()
            } else {
                s.clone()
            }
        }
    }
    fn get_state(&self) -> State {
        state(
            self.status.locked.load(Ordering::Acquire),
            self.status.apps.load(Ordering::Acquire),
            self.status.nc.load(Ordering::Acquire),
        )
    }
    /// Show a decision for a live Display1 preview. Settings keeps its lease and
    /// performs the selected action on the original connection.
    async fn confirm_display_preview(
        &self,
        display_owner: &str,
        lease: &str,
        activation: &str,
        #[zbus(header)] header: zbus::message::Header<'_>,
        #[zbus(connection)] connection: &zbus::Connection,
    ) -> Result<bool, Error> {
        use futures_lite::{StreamExt, future};
        use nidara_access::{Consent, Operation, Peer};
        use std::time::{Duration, Instant};

        let sender = header
            .sender()
            .ok_or_else(|| Error::AccessDenied("missing sender".into()))?;
        let dbus = zbus::fdo::DBusProxy::new(connection).await?;
        let credentials = dbus
            .get_connection_credentials(sender.clone().into())
            .await
            .map_err(|error| Error::AccessDenied(error.to_string()))?;
        let pid = credentials
            .process_id()
            .ok_or_else(|| Error::AccessDenied("missing PID".into()))?;
        let uid = credentials
            .unix_user_id()
            .ok_or_else(|| Error::AccessDenied("missing UID".into()))?;
        Peer::from_credentials(pid, uid)
            .map_err(|error| Error::AccessDenied(error.to_string()))?
            .authorize(Operation::Configure, Consent::default())
            .map_err(Error::AccessDenied)?;
        let settings = dbus
            .get_name_owner("org.nidara.SettingsNative".try_into().unwrap())
            .await
            .map_err(|error| Error::AccessDenied(error.to_string()))?;
        let settings_peer = dbus
            .get_connection_credentials(settings.into())
            .await
            .map_err(|error| Error::AccessDenied(error.to_string()))?;
        if settings_peer.process_id() != Some(pid) || settings_peer.unix_user_id() != Some(uid) {
            return Err(Error::AccessDenied(
                "native Settings owns the display alert request".into(),
            ));
        }

        let owner = dbus
            .get_name_owner("org.nidara.Display".try_into().unwrap())
            .await
            .map_err(|error| Error::Unavailable(error.to_string()))?;
        if owner.as_str() != display_owner || lease.is_empty() {
            return Err(Error::Unavailable("display owner or lease changed".into()));
        }
        let mut disconnected = dbus
            .receive_name_owner_changed_with_args(&[(0, sender.as_str())])
            .await?;
        if !dbus
            .name_has_owner(sender.clone().into())
            .await
            .unwrap_or(false)
        {
            return Ok(false);
        }
        let display = zbus::Proxy::new(
            connection,
            owner.as_str(),
            "/org/nidara/Display",
            "org.nidara.Display1",
        )
        .await?;
        let mut changed = display.receive_signal("Changed").await?;
        let Some(deadline) = display_confirmation_deadline(&display, lease).await? else {
            return Err(Error::Unavailable(
                "display preview is no longer active".into(),
            ));
        };
        let now = Instant::now();
        let remaining = deadline.saturating_sub(glib::monotonic_time().max(0) as u64);
        if remaining == 0 {
            return Ok(false);
        }
        let result = crate::session_alert::open(
            self.status.clone(),
            crate::session_alert::Kind::Display {
                deadline: now + Duration::from_micros(remaining),
            },
            (!activation.is_empty()).then(|| activation.to_owned()),
        )
        .map_err(|error| Error::Unavailable(error.to_string()))?;
        loop {
            let decision = future::race(
                async { Some(result.recv().await.unwrap_or(false)) },
                future::race(
                    async {
                        let _ = disconnected.next().await;
                        Some(false)
                    },
                    async { changed.next().await.is_none().then_some(false) },
                ),
            )
            .await;
            if let Some(keep) = decision {
                return Ok(
                    keep && display_confirmation_deadline(&display, lease).await? == Some(deadline)
                );
            }
            if display_confirmation_deadline(&display, lease).await? != Some(deadline) {
                return Ok(false);
            }
        }
    }
    fn focus_surface(&self, surface: &str) -> Result<(), Error> {
        focus(
            surface,
            self.status.locked.load(Ordering::Acquire),
            self.status.docks.load(Ordering::Acquire),
        )?;
        self.hub
            .send(HubEvent::Request(Request::FocusDock))
            .map_err(|_| Error::Failed("the shell is shutting down".into()))
    }
    fn toggle_surface(&self, surface: &str, keyboard: bool) -> Result<(), Error> {
        toggle(surface, self.status.locked.load(Ordering::Acquire))?;
        if surface == "overview" {
            // Hyalo draws it (#1105): the shell only passes the request on.
            crate::hyalo::toggle_overview();
            return Ok(());
        }
        self.hub
            .send(HubEvent::Request(match surface {
                "nc" | "cc" if self.status.bars.load(Ordering::Acquire) == 0 => {
                    return Err(Error::Unavailable("no bar is shown".into()));
                }
                "nc" => Request::ToggleNc { output: None },
                "cc" => Request::ToggleCc { keyboard },
                _ => Request::ToggleApps,
            }))
            .map_err(|_| Error::Failed("the shell is shutting down".into()))
    }
    fn set_island(&self, _mode: &str) -> Result<(), Error> {
        Err(Error::Unavailable("this shell has no island yet".into()))
    }
    /// Hands the request to Settings over its entry point, which starts it if it is not
    /// running. An IPC caller brings no input event, so no activation token: an open
    /// window turns to the page without rising.
    async fn open_settings(
        &self,
        page: &str,
        app: &str,
        #[zbus(connection)] connection: &zbus::Connection,
    ) -> Result<(), Error> {
        let args: Vec<&str> = match (page, app) {
            ("", "") => vec![],
            (page, "") => vec!["page", page],
            ("", app) => vec!["app", app],
            _ => return Err(Error::Invalid("a page or an app, not both".into())),
        };
        let reply = connection
            .call_method(
                Some("org.nidara.Settings"),
                "/org/nidara/Settings",
                Some("org.nidara.Settings"),
                "Request",
                &(args,),
            )
            .await
            .map_err(|e| Error::Unavailable(format!("Settings: {e}")))?;
        let answer: String = reply
            .body()
            .deserialize()
            .map_err(|e| Error::Failed(format!("Settings: {e}")))?;
        settings_answer(answer)
    }
    /// A picture of the area the person draws, to the clipboard or to Pictures. Only an area:
    /// it needs the person's hand, so no caller takes a screenshot unseen (that is Hyalo's
    /// `screenshot`, behind its permission). A notification says how it went.
    fn capture_area(&self, copy: bool) -> Result<(), Error> {
        if self.status.locked.load(Ordering::Acquire) {
            return Err(Error::Unavailable("the session is locked".into()));
        }
        crate::capture::send(crate::capture::Job::Screenshot {
            mode: "area",
            copy,
            output: String::new(),
            panel: false,
        })
        .map_err(Error::Unavailable)
    }
    /// The indicator (indicator.rs). `label` is a renderer's to use; this one names nothing.
    fn show_osd(&self, kind: &str, value: f64, muted: bool, _label: &str) -> Result<(), Error> {
        let change = change(
            kind,
            value,
            muted,
            self.status.locked.load(Ordering::Acquire),
        )?;
        if self.status.bars.load(Ordering::Acquire) == 0 {
            return Err(Error::Unavailable("no bar is shown".into()));
        }
        self.hub
            .send(HubEvent::Request(Request::Indicate(change)))
            .map_err(|_| Error::Failed("the shell is shutting down".into()))
    }
}

/// Settings answers in words: `ok` (and whether it rose), a page it does not have, or a
/// request it could not read.
fn settings_answer(answer: String) -> Result<(), Error> {
    if answer == "ok" || answer.starts_with("ok;") {
        Ok(())
    } else if answer.starts_with("unknown page") || answer.starts_with("usage") {
        Err(Error::Invalid(answer))
    } else {
        Err(Error::Failed(answer))
    }
}

async fn display_confirmation_deadline(
    display: &zbus::Proxy<'_>,
    lease: &str,
) -> Result<Option<u64>, Error> {
    let reply = display.call_method("GetState", &()).await?;
    preview_deadline(&reply, lease)
}

fn preview_deadline(reply: &zbus::Message, lease: &str) -> Result<Option<u64>, Error> {
    use zbus::zvariant::{Structure, Value};
    let body = reply.body();
    let snapshot: Structure<'_> = body.deserialize()?;
    // Display1's public snapshot ends with (token, phase, deadline_us) and last_error.
    let Some(Value::Structure(pending)) = snapshot.fields().get(5) else {
        return Err(Error::Unavailable(
            "display preview state unavailable".into(),
        ));
    };
    match pending.fields() {
        [Value::Str(token), Value::Str(phase), Value::U64(deadline)] => {
            Ok((token.as_str() == lease && phase.as_str() == "confirming").then_some(*deadline))
        }
        _ => Err(Error::Unavailable(
            "display preview state unavailable".into(),
        )),
    }
}

/// Owns `org.nidara.Shell` on a connection of its own. Fails, and the dock carries on
/// without it, when the name is already owned (the TS shell owns it in its session). It
/// yields the name to the TS shell even when it got there first: both start together in
/// the preview, and the TS shell answers for everything but the dock.
pub fn serve(status: Arc<Status>, hub: Sender<HubEvent>) -> Result<Connection, String> {
    zbus::blocking::connection::Builder::session()
        .and_then(|b| {
            b.serve_at(
                crate::portal::CONSENT_PATH,
                crate::portal::Consent::new(status.clone()),
            )
        })
        .and_then(|b| {
            b.serve_at(
                crate::portal::SHARE_PATH,
                crate::portal::ScreenShare::new(status.clone()),
            )
        })
        .and_then(|b| b.serve_at(PATH, Shell1 { status, hub }))
        .and_then(|b| b.allow_name_replacements(true).name(NAME))
        .and_then(|b| b.build())
        .map_err(|e| e.to_string())
}

pub fn changed(conn: &Connection, locked: bool, apps: bool, nc: bool) {
    if let Err(e) = conn.emit_signal(
        None::<&str>,
        PATH,
        INTERFACE,
        "StateChanged",
        &(state(locked, apps, nc),),
    ) {
        eprintln!("nidara-shell: StateChanged not sent: {e}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn timed_alert_reads_only_the_current_display1_confirmation_deadline() {
        let reply = |phase| {
            zbus::Message::signal("/org/nidara/Display", "org.nidara.Display1", "Changed")
                .unwrap()
                .build(&(
                    7u64,
                    2u64,
                    vec!["preview"],
                    Vec::<u64>::new(),
                    ("panel", 1u32),
                    ("lease", phase, 42u64),
                    "",
                ))
                .unwrap()
        };
        assert_eq!(
            preview_deadline(&reply("confirming"), "lease").unwrap(),
            Some(42)
        );
        assert_eq!(preview_deadline(&reply("saving"), "lease").unwrap(), None);
        assert_eq!(
            preview_deadline(&reply("confirming"), "older").unwrap(),
            None
        );
    }

    #[test]
    fn focus_follows_the_vocabulary_lock_and_docks() {
        assert!(focus("dock", false, 1).is_ok());
        assert!(matches!(focus("dock", true, 1), Err(Error::Unavailable(_))));
        assert!(matches!(
            focus("dock", false, 0),
            Err(Error::Unavailable(_))
        ));
        assert!(matches!(focus("bar", false, 1), Err(Error::Unavailable(_))));
        assert!(matches!(focus("Dock", false, 1), Err(Error::Invalid(_))));
    }

    #[test]
    fn settings_answers_map_to_ipc_errors() {
        assert!(settings_answer("ok".into()).is_ok());
        assert!(settings_answer("ok; no activation token, not raised".into()).is_ok());
        assert!(matches!(
            settings_answer("unknown page: widgets — valid: dock".into()),
            Err(Error::Invalid(_))
        ));
        assert!(matches!(
            settings_answer("usage: settingsPage <page-id>".into()),
            Err(Error::Invalid(_))
        ));
        assert!(matches!(
            settings_answer("unsupported: no queryUI".into()),
            Err(Error::Failed(_))
        ));
    }

    #[test]
    fn apps_toggles_unless_locked() {
        assert!(toggle("app-grid", false).is_ok());
        assert!(matches!(
            toggle("app-grid", true),
            Err(Error::Unavailable(_))
        ));
        assert!(toggle("nc", false).is_ok());
        assert!(matches!(toggle("nc", true), Err(Error::Unavailable(_))));
        assert!(toggle("cc", false).is_ok());
        assert!(matches!(toggle("cc", true), Err(Error::Unavailable(_))));
        assert!(matches!(toggle("prism", false), Err(Error::Unavailable(_))));
        assert!(matches!(toggle("grid", false), Err(Error::Invalid(_))));
    }
}
