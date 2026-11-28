// SPDX-License-Identifier: LGPL-3.0-or-later
//! Ordered Bluetooth1 snapshots (`session/daemon/src/bluetooth/README.md`) and how a device is
//! named and drawn, shared by every reader.
use serde_json::Value;
use zbus::blocking::Connection;

pub use crate::document::{Snapshot, items, text};

pub const NAME: &str = "org.nidara.Bluetooth";
pub const PATH: &str = "/org/nidara/Bluetooth";
pub const IFACE: &str = "org.nidara.Bluetooth1";
pub const SERVICE: crate::document::Service = crate::document::Service {
    name: NAME,
    path: PATH,
    iface: IFACE,
};

pub fn owner(conn: &Connection) -> Result<String, String> {
    crate::document::owner(conn, SERVICE)
}

/// Use a dedicated connection so the caller can end the subscriptions at will.
pub fn watch(conn: &Connection, emit: impl FnMut(Option<Snapshot>) -> bool) -> Result<(), String> {
    crate::document::watch(conn, SERVICE, emit)
}

/// What a device is called: the alias the user (or BlueZ) gave it, else its own name, else its
/// address. BlueZ makes an unnamed device's alias its address with dashes, which is no name.
pub fn device_name(device: &Value) -> &str {
    let address = text(device, "address");
    [text(device, "alias"), text(device, "name")]
        .into_iter()
        .find(|name| !name.is_empty() && name.replace('-', ":") != address)
        .unwrap_or(address)
}

/// Whether the device announced a name of its own, rather than only an address.
pub fn named(device: &Value) -> bool {
    device_name(device) != text(device, "address")
}

/// The interface icon for BlueZ's `Icon` (a freedesktop device name): only `nd-` names are
/// asked for (the Nidara icon spec, `SPEC.md`), so the kinds without one of their own share
/// Bluetooth's mark.
pub fn device_icon(device: &Value) -> &'static str {
    match text(device, "icon") {
        "audio-card" | "audio-speakers" => "nd-audio-speakers",
        "audio-headset" | "audio-headphones" => "nd-audio-x-generic",
        "audio-input-microphone" => "nd-audio-input-microphone",
        "input-keyboard" => "nd-input-keyboard",
        "input-gaming" => "nd-input-gaming",
        "input-mouse" | "input-tablet" => "nd-preferences-desktop-peripherals",
        "video-display" => "nd-video-display",
        _ => "nd-bluetooth-active",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_device_is_named_by_its_alias_then_its_name_then_its_address() {
        let address = "AA:BB:CC:DD:EE:FF";
        let named_one = json!({"address": address, "alias": "Desk speaker", "name": "JBL Go"});
        assert_eq!(device_name(&named_one), "Desk speaker");
        let unaliased = json!({"address": address, "alias": "", "name": "JBL Go"});
        assert_eq!(device_name(&unaliased), "JBL Go");
        let anonymous = json!({"address": address, "alias": "AA-BB-CC-DD-EE-FF", "name": ""});
        assert_eq!(device_name(&anonymous), address);
        assert!(named(&named_one) && !named(&anonymous));
    }

    #[test]
    fn a_device_kind_without_an_icon_of_its_own_gets_bluetooths() {
        assert_eq!(
            device_icon(&json!({"icon": "input-keyboard"})),
            "nd-input-keyboard"
        );
        assert_eq!(
            device_icon(&json!({"icon": "phone"})),
            "nd-bluetooth-active"
        );
        assert_eq!(device_icon(&json!({})), "nd-bluetooth-active");
    }
}
