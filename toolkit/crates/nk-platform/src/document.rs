// SPDX-License-Identifier: LGPL-3.0-or-later
//! A session service that publishes its whole state as one schemaVersion-1 document:
//! `Snapshot() → (t epoch, t revision, s JSON)` and the signal `Updated(t, t, s)`. Network1 and
//! Bluetooth1 both do; each reader subscribes first, pins the unique owner, then hydrates.
use serde_json::Value;
use zbus::{
    MatchRule,
    blocking::{Connection, MessageIterator},
    message::Type,
};

/// Where the service is: its well-known name, its object and its interface.
#[derive(Clone, Copy, Debug)]
pub struct Service {
    pub name: &'static str,
    pub path: &'static str,
    pub iface: &'static str,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Snapshot {
    pub owner: String,
    pub epoch: u64,
    pub revision: u64,
    pub data: Value,
}

impl Snapshot {
    fn decode(
        service: Service,
        owner: String,
        (epoch, revision, json): (u64, u64, String),
    ) -> Result<Self, String> {
        let data: Value = serde_json::from_str(&json).map_err(|e| e.to_string())?;
        if data["schemaVersion"] != 1 {
            return Err(format!("unsupported {} schema", service.iface));
        }
        Ok(Self {
            owner,
            epoch,
            revision,
            data,
        })
    }

    pub fn with_identity(self) -> Value {
        let mut data = self.data;
        data["_serviceOwner"] = Value::String(self.owner);
        data["_serviceEpoch"] = Value::from(self.epoch);
        data
    }
}

/// The service's unique owner now.
pub fn owner(conn: &Connection, service: Service) -> Result<String, String> {
    conn.call_method(
        Some("org.freedesktop.DBus"),
        "/org/freedesktop/DBus",
        Some("org.freedesktop.DBus"),
        "GetNameOwner",
        &(service.name,),
    )
    .and_then(|reply| reply.body().deserialize())
    .map_err(|e| e.to_string())
}

fn snapshot(conn: &Connection, service: Service, owner: &str) -> Result<Snapshot, String> {
    let packet = conn
        .call_method(
            Some(owner),
            service.path,
            Some(service.iface),
            "Snapshot",
            &(),
        )
        .and_then(|reply| reply.body().deserialize())
        .map_err(|e| e.to_string())?;
    Snapshot::decode(service, owner.into(), packet)
}

/// Every document, in order, until `emit` says stop; `None` while the service has no owner.
/// Use a dedicated connection so the caller can end the subscriptions at will.
pub fn watch(
    conn: &Connection,
    service: Service,
    mut emit: impl FnMut(Option<Snapshot>) -> bool,
) -> Result<(), String> {
    let mut messages = MessageIterator::from(conn);
    let dbus = zbus::blocking::fdo::DBusProxy::new(conn).map_err(|e| e.to_string())?;
    let signal = || MatchRule::builder().msg_type(Type::Signal);
    let updated = signal()
        .sender(service.name)
        .unwrap()
        .interface(service.iface)
        .unwrap()
        .member("Updated")
        .unwrap()
        .path(service.path)
        .unwrap()
        .build();
    let owner_changed = signal()
        .sender("org.freedesktop.DBus")
        .unwrap()
        .interface("org.freedesktop.DBus")
        .unwrap()
        .member("NameOwnerChanged")
        .unwrap()
        .add_arg(service.name)
        .unwrap()
        .build();
    for rule in [updated, owner_changed] {
        dbus.add_match_rule(rule).map_err(|e| e.to_string())?;
    }
    let mut current_owner = owner(conn, service).ok();
    let mut latest = current_owner
        .as_deref()
        .and_then(|name| snapshot(conn, service, name).ok());
    if !emit(latest.clone()) {
        return Ok(());
    }
    for message in &mut messages {
        let message = message.map_err(|e| e.to_string())?;
        let header = message.header();
        if header.message_type() != Type::Signal {
            continue;
        }
        let interface = header.interface().map(|value| value.as_str());
        let member = header.member().map(|value| value.as_str());
        match (interface, member) {
            (Some("org.freedesktop.DBus"), Some("NameOwnerChanged")) => {
                let (name, _, _): (String, String, String) =
                    message.body().deserialize().map_err(|e| e.to_string())?;
                if name != service.name {
                    continue;
                }
                let next = owner(conn, service).ok();
                if next == current_owner {
                    continue;
                }
                current_owner = next;
                if latest.take().is_some() && !emit(None) {
                    break;
                }
                latest = current_owner
                    .as_deref()
                    .and_then(|name| snapshot(conn, service, name).ok());
                if latest.is_some() && !emit(latest.clone()) {
                    break;
                }
            }
            (Some(iface), Some("Updated"))
                if iface == service.iface
                    && header
                        .path()
                        .is_some_and(|path| path.as_str() == service.path) =>
            {
                let Some(sender) = header.sender().map(|sender| sender.as_str()) else {
                    continue;
                };
                if current_owner.as_deref() != Some(sender) {
                    continue;
                }
                let packet: (u64, u64, String) =
                    message.body().deserialize().map_err(|e| e.to_string())?;
                if latest
                    .as_ref()
                    .is_some_and(|last| last.epoch != packet.0 || packet.1 <= last.revision)
                {
                    continue;
                }
                let Ok(next) = Snapshot::decode(service, sender.into(), packet) else {
                    continue;
                };
                latest = Some(next);
                if !emit(latest.clone()) {
                    break;
                }
            }
            _ => {}
        }
    }
    Ok(())
}

pub fn items<'a>(value: &'a Value, key: &str) -> impl Iterator<Item = &'a Value> {
    value[key].as_array().into_iter().flatten()
}

pub fn text<'a>(value: &'a Value, key: &str) -> &'a str {
    value[key].as_str().unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_document_keeps_its_owner_epoch_and_revision() {
        let network = crate::network::SERVICE;
        let snapshot = Snapshot::decode(
            network,
            ":1.5".into(),
            (7, 9, r#"{"schemaVersion":1}"#.into()),
        )
        .unwrap();
        assert_eq!((snapshot.epoch, snapshot.revision), (7, 9));
        let data = snapshot.with_identity();
        assert_eq!(data["_serviceOwner"], ":1.5");
        assert_eq!(data["_serviceEpoch"], 7);
        assert!(
            Snapshot::decode(
                network,
                ":1.5".into(),
                (7, 10, r#"{"schemaVersion":2}"#.into())
            )
            .is_err()
        );
    }
}
