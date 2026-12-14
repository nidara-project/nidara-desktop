// SPDX-License-Identifier: GPL-3.0-or-later
//! Global switches are ceilings, never a substitute for an individual decision.
//! Only the broker talks to Config1. Losing the owner or the signal stream ends
//! the task, even if a replacement daemon reports identical values.
use futures_util::StreamExt;
use std::collections::HashMap;
use zbus::{Connection, Proxy, fdo::DBusProxy, zvariant::OwnedValue};

const NAME: &str = "org.nidara.Config";
const USE: &str = "ai.allowComputerUse";
const CONTROL: &str = "ai.allowComputerControl";
type Values = HashMap<String, OwnedValue>;

pub struct Policy {
    proxy: Proxy<'static>,
    control: bool,
}

impl Policy {
    pub async fn subscribe(control: bool) -> zbus::Result<(Self, impl Future<Output = ()>)> {
        let bus = Connection::session().await?;
        let dbus = DBusProxy::new(&bus).await?;
        let mut owners = dbus
            .receive_name_owner_changed_with_args(&[(0, NAME)])
            .await?;
        let owner = dbus.get_name_owner(NAME.try_into()?).await?;
        let proxy =
            Proxy::new_owned(bus, owner, "/org/nidara/Config", "org.nidara.Config1").await?;
        let mut changes = proxy.receive_signal("Changed").await?;
        let revoked = async move {
            loop {
                tokio::select! {
                    _ = owners.next() => return,
                    message = changes.next() => {
                        let Some(message) = message else { return };
                        let Ok(values) = message.body().deserialize::<Values>() else { return };
                        if values.contains_key(USE) || (control && values.contains_key(CONTROL)) {
                            return;
                        }
                    }
                }
            }
        };
        Ok((Self { proxy, control }, revoked))
    }

    pub async fn current(&self) -> bool {
        let keys = if self.control {
            &[USE, CONTROL][..]
        } else {
            &[USE][..]
        };
        let Ok(values) = self.proxy.call::<_, _, Values>("Get", &(keys,)).await else {
            return false;
        };
        keys.iter()
            .all(|key| values.get(*key).and_then(|v| bool::try_from(v).ok()) == Some(true))
    }
}
