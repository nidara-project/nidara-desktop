// SPDX-License-Identifier: GPL-3.0-or-later
//! A fresh system authentication for one named permission. The shell's polkit agent
//! handles the password. Neither Config1 nor a client receives a password or a token.
use std::{collections::HashMap, time::Duration};
use tokio::time::timeout;
use zbus::{Connection, Proxy, fdo::DBusProxy, names::BusName, zvariant::Value};

const AUTHORITY: &str = "org.freedesktop.PolicyKit1";
const PATH: &str = "/org/freedesktop/PolicyKit1/Authority";
const INTERFACE: &str = "org.freedesktop.PolicyKit1.Authority";
const CANCEL: &str = "nidara-consent"; // One dedicated system connection per request.
const BUS_LIMIT: Duration = Duration::from_secs(3);

type Details = HashMap<String, String>;
type Answer = (bool, bool, Details);

fn accepted((authorized, challenge, details): &Answer, interactive: bool) -> bool {
    *authorized == interactive
        && *challenge != interactive
        && ![
            "polkit.temporary_authorization_id",
            "polkit.retains_authorization_after_challenge",
            "polkit.dismissed",
        ]
        .iter()
        .any(|key| details.contains_key(*key))
}

async fn check(proxy: &Proxy<'_>, action: &str, interactive: bool) -> zbus::Result<bool> {
    // The subject is our own unique system bus connection, never a caller-provided
    // PID, user, session or action description. polkit resolves its local session.
    let name = proxy
        .connection()
        .unique_name()
        .ok_or_else(|| zbus::Error::Failure("no system bus name".into()))?;
    let subject = (
        "system-bus-name",
        HashMap::from([("name", Value::from(name.as_str()))]),
    );
    let (answer,): (Answer,) = proxy
        .call(
            "CheckAuthorization",
            &(
                subject,
                action,
                Details::new(),
                u32::from(interactive),
                if interactive { CANCEL } else { "" },
            ),
        )
        .await?;
    Ok(accepted(&answer, interactive))
}

async fn verify(bus: &Connection, action: &str) -> zbus::Result<bool> {
    let dbus = DBusProxy::new(bus).await?;
    let name = BusName::try_from(AUTHORITY)?;
    let owner = match dbus.get_name_owner(name.clone()).await {
        Ok(owner) => owner,
        Err(zbus::fdo::Error::NameHasNoOwner(_)) => {
            dbus.start_service_by_name(AUTHORITY.try_into()?, 0).await?;
            dbus.get_name_owner(name.clone()).await?
        }
        Err(e) => return Err(e.into()),
    };
    let proxy = Proxy::new(bus, owner.clone(), PATH, INTERFACE).await?;
    // A site policy that already says yes, or would remember an answer, cannot prove
    // this particular activation. Only a challenge followed by a fresh yes counts.
    Ok(check(&proxy, action, false).await?
        && check(&proxy, action, true).await?
        && dbus.get_name_owner(name).await? == owner)
}

/// Cancellable by the caller. A dropped connection also cancels its pending checks
/// in polkitd. Do not retry an uncertain result on another authority.
pub(super) async fn authenticate(action: &str, cancelled: impl Future<Output = ()>) -> bool {
    let Ok(builder) = zbus::connection::Builder::address("unix:path=/run/dbus/system_bus_socket")
    else {
        return false;
    };
    let Ok(Ok(bus)) = timeout(BUS_LIMIT, builder.build()).await else {
        return false;
    };
    let result = wait(&bus, action, cancelled).await;
    let _ = bus.close().await;
    result
}

async fn wait(bus: &Connection, action: &str, cancelled: impl Future<Output = ()>) -> bool {
    tokio::select! {
        biased;
        () = cancelled => {
            let _ = timeout(BUS_LIMIT, bus.call_method(Some(AUTHORITY), PATH, Some(INTERFACE),
                "CancelCheckAuthorization", &(CANCEL,))).await;
            false
        }
        result = verify(bus, action) => result.unwrap_or(false),
    }
}

#[cfg(test)]
mod tests;
