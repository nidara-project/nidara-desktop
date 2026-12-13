// SPDX-License-Identifier: GPL-3.0-or-later
//! One Settings request per authentication. Never wait for the user on the GLib
//! thread. Revocation can overtake a pending grant, including a no-op reset.
use super::{
    ConfigError,
    registry::{self, Key},
};
use nidara_hyalo_ipc::tokio_client::ActiveSession;
use std::sync::{Arc, Mutex, Weak};
use tokio::{
    sync::watch,
    time::{Duration, Instant},
};
use zbus::{Connection, fdo::DBusProxy, names::UniqueName};

mod polkit;
#[cfg(test)]
mod tests;

const SIGHT: &str = "ai.allowComputerUse";
pub(super) const CONTROL: &str = "ai.allowComputerControl";
const LIMIT: Duration = Duration::from_secs(90);

pub(super) fn unconfirmed() -> ConfigError {
    ConfigError::Unconfirmed("The permission was not confirmed".into())
}

#[derive(Default)]
pub(super) struct Prompts(Mutex<Weak<Request>>);

struct Request {
    key: &'static str,
    sender: String,
    cancelled: watch::Sender<bool>,
    deadline: Instant,
}

impl Prompts {
    fn start(&self, key: &'static str, sender: &str) -> Result<Arc<Request>, ConfigError> {
        let mut slot = self.0.lock().unwrap();
        if slot.upgrade().is_some() {
            return Err(unconfirmed());
        }
        let request = Arc::new(Request {
            key,
            sender: sender.to_owned(),
            cancelled: watch::channel(false).0,
            deadline: Instant::now() + LIMIT,
        });
        *slot = Arc::downgrade(&request);
        Ok(request)
    }

    pub(super) fn changed(&self, key: &str) {
        if let Some(request) = self.0.lock().unwrap().upgrade()
            && (request.key == key
                || matches!(request.key, SIGHT | CONTROL) && matches!(key, SIGHT | CONTROL))
        {
            request.cancelled.send_replace(true);
        }
    }

    pub(super) fn disconnected(&self, sender: &str) {
        if let Some(request) = self.0.lock().unwrap().upgrade()
            && request.sender == sender
        {
            request.cancelled.send_replace(true);
        }
    }

    /// The caller has checked ChangeConsent. The same pinned process is checked
    /// again on the store thread, immediately before consuming this grant.
    pub(super) async fn ask(
        &self,
        key: &'static Key,
        connection: &Connection,
        sender: &UniqueName<'_>,
    ) -> Result<Grant, ConfigError> {
        let action = action(key).ok_or_else(unconfirmed)?;
        let request = self.start(key.name, sender.as_str())?;
        let session = ActiveSession::start().await.map_err(|_| unconfirmed())?;
        let dbus = DBusProxy::new(connection)
            .await
            .map_err(|_| unconfirmed())?;
        let present = || dbus.name_has_owner(sender.clone().into());
        if !matches!(present().await, Ok(true)) || !request.valid(key.name) {
            return Err(unconfirmed());
        }
        let cancelled = async {
            tokio::select! {
                () = session.revoked() => (),
                () = request.revoked() => (),
            }
        };
        if !polkit::authenticate(&action, cancelled).await
            || !matches!(present().await, Ok(true))
            || !session.current().await
            || !request.valid(key.name)
        {
            return Err(unconfirmed());
        }
        Ok(Grant { request, session })
    }
}

/// The identifier comes from the registered schema key, never from a D-Bus
/// argument. An unregistered action cannot get a challenge from polkit.
fn action(key: &Key) -> Option<String> {
    match key.watch {
        [("org.nidara.ai", name)]
            if registry::settings_only(key) && key.kind == registry::Kind::Boolean =>
        {
            Some(format!("org.nidara.ai.{name}"))
        }
        _ => None,
    }
}

impl Request {
    fn valid(&self, key: &str) -> bool {
        self.key == key && !*self.cancelled.borrow() && Instant::now() < self.deadline
    }
    async fn revoked(&self) {
        let mut stop = self.cancelled.subscribe();
        tokio::select! {
            _ = stop.wait_for(|cancelled| *cancelled) => (),
            () = tokio::time::sleep_until(self.deadline) => (),
        }
    }
}

/// Not cloneable, serializable or offered to a client. Only the successful
/// interactive path can construct one. The registry consumes it on one write.
pub(super) struct Grant {
    request: Arc<Request>,
    session: ActiveSession,
}

impl Grant {
    pub(super) fn allows(&self, key: &str) -> bool {
        self.session.valid() && self.request.valid(key)
    }
}
