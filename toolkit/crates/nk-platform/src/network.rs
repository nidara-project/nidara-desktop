// SPDX-License-Identifier: LGPL-3.0-or-later
//! Ordered Network1 snapshots and presentation shared by the shell and Settings.
use serde_json::Value;
use std::{cmp::Reverse, collections::BTreeMap};
use zbus::blocking::Connection;

pub use crate::document::{Snapshot, items, text};

pub const NAME: &str = "org.nidara.Network";
pub const PATH: &str = "/org/nidara/Network";
pub const IFACE: &str = "org.nidara.Network1";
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

/// How a network is protected: a text to translate, or a standard's own name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Security {
    Said(&'static str),
    Named(String),
}

/// Whether joining it asks for a secret.
pub fn secured(ap: &Value) -> bool {
    ap["flags"].as_u64().unwrap_or(0) & 1 != 0
        || ap["wpaFlags"].as_u64().unwrap_or(0) != 0
        || ap["rsnFlags"].as_u64().unwrap_or(0) != 0
}

pub fn security(ap: &Value) -> Security {
    if ap["needsEnterprise"] == true {
        return Security::Said("settings.network.security.enterprise");
    }
    if !secured(ap) {
        return Security::Said("settings.network.security.open");
    }
    let wpa = ap["wpaFlags"].as_u64().unwrap_or(0);
    let rsn = ap["rsnFlags"].as_u64().unwrap_or(0);
    let alternatives: Vec<_> = [(rsn & 0x400 != 0, "WPA3"), (rsn & 0x800 != 0, "OWE")]
        .into_iter()
        .filter_map(|(present, label)| present.then_some(label))
        .collect();
    Security::Named(if !alternatives.is_empty() {
        alternatives.join(" / ")
    } else if rsn != 0 {
        "WPA2".into()
    } else if wpa != 0 {
        "WPA".into()
    } else {
        "WEP".into()
    })
}

/// The band and the channel of a frequency in MHz; none outside the Wi-Fi bands.
pub fn channel(frequency: u64) -> Option<(&'static str, u64)> {
    Some(match frequency {
        2484 => ("2.4 GHz", 14),
        2412..=2472 => ("2.4 GHz", (frequency - 2407) / 5),
        5000..=5924 => ("5 GHz", (frequency - 5000) / 5),
        5955..=7115 => ("6 GHz", (frequency - 5950) / 5),
        _ => return None,
    })
}

/// Prefer the currently active profile, then a saved profile with the same
/// SSID and authentication family.
pub fn saved_ap<'a>(data: &'a Value, device: &Value, ap: &Value) -> Option<&'a Value> {
    let active = items(data, "active").find(|a| a["path"] == device["active"]);
    let saved = || {
        items(data, "profiles")
            .filter(|p| p["type"] == "802-11-wireless" && p["ssid"] == ap["ssid"])
    };
    active
        .and_then(|link| saved().find(|profile| profile["uuid"] == link["uuid"]))
        .or_else(|| {
            let secured = secured(ap);
            saved()
                .find(|p| p["secured"] == secured && p["needsEnterprise"] == ap["needsEnterprise"])
        })
}

/// Keep the active AP for an SSID, otherwise the strongest. Identity is the
/// original byte array so different non-UTF-8 SSIDs never collapse together.
pub fn access_points(data: &Value) -> Vec<(&Value, &Value)> {
    let mut networks: BTreeMap<Vec<u8>, (&Value, &Value)> = BTreeMap::new();
    for device in items(data, "devices").filter(|d| d["kind"] == 2) {
        for ap in items(device, "accessPoints").filter(|ap| !text(ap, "label").is_empty()) {
            let Some(ssid) = ap["ssid"]
                .as_array()
                .and_then(|bytes| {
                    bytes
                        .iter()
                        .map(|byte| u8::try_from(byte.as_u64()?).ok())
                        .collect::<Option<Vec<_>>>()
                })
                .filter(|ssid| !ssid.is_empty())
            else {
                continue;
            };
            if networks
                .get(&ssid)
                .is_none_or(|(previous_device, previous)| {
                    device["activeAp"] == ap["path"]
                        || (previous_device["activeAp"] != previous["path"]
                            && previous["strength"].as_u64() < ap["strength"].as_u64())
                })
            {
                networks.insert(ssid, (device, ap));
            }
        }
    }
    let mut networks: Vec<_> = networks.into_values().collect();
    networks.sort_by_key(|(device, ap)| {
        (
            device["activeAp"] != ap["path"],
            Reverse(ap["strength"].as_u64().unwrap_or(0)),
            text(ap, "label"),
        )
    });
    networks
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Wifi {
    Off,
    /// Joining a network.
    Connecting,
    /// On a network, its signal in 0–3 arcs.
    Connected(u8),
    /// On, on no network.
    Disconnected,
}

/// Signal strength (0–100) as arcs: GNOME's thresholds on our four glyphs.
pub fn signal_level(strength: u64) -> u8 {
    match strength {
        80.. => 3,
        55.. => 2,
        30.. => 1,
        _ => 0,
    }
}

/// The Wi-Fi adapter's state from a Network1 snapshot: the one on a network if any, else
/// the first. None without an adapter.
pub fn wifi_of(snapshot: &Value) -> Option<Wifi> {
    // NM_DEVICE_TYPE_WIFI; NM_DEVICE_STATE_PREPARE and _ACTIVATED.
    const WIFI: u64 = 2;
    const PREPARE: u64 = 40;
    const ACTIVATED: u64 = 100;
    let devices = snapshot["devices"].as_array()?;
    let adapters: Vec<&Value> = devices
        .iter()
        .filter(|d| d["kind"].as_u64() == Some(WIFI))
        .collect();
    let device = adapters
        .iter()
        .find(|d| d["state"].as_u64() == Some(ACTIVATED))
        .or(adapters.first())?;
    if !snapshot["wirelessEnabled"].as_bool().unwrap_or(false) {
        return Some(Wifi::Off);
    }
    let state = device["state"].as_u64().unwrap_or(0);
    let active = device["activeAp"].as_str().unwrap_or("/");
    let ap = device["accessPoints"]
        .as_array()
        .and_then(|aps| aps.iter().find(|a| a["path"].as_str() == Some(active)));
    Some(match (state, ap) {
        (ACTIVATED, Some(ap)) => {
            Wifi::Connected(signal_level(ap["strength"].as_u64().unwrap_or(0)))
        }
        (s, _) if (PREPARE..ACTIVATED).contains(&s) => Wifi::Connecting,
        _ => Wifi::Disconnected,
    })
}

/// The network the Wi-Fi adapter is on or joining: its access point's name.
pub fn wifi_name(snapshot: &Value) -> String {
    const WIFI: u64 = 2;
    let Some(devices) = snapshot["devices"].as_array() else {
        return String::new();
    };
    devices
        .iter()
        .filter(|d| d["kind"].as_u64() == Some(WIFI))
        .find_map(|d| {
            let active = d["activeAp"].as_str()?;
            d["accessPoints"]
                .as_array()?
                .iter()
                .find(|a| a["path"].as_str() == Some(active))?["label"]
                .as_str()
                .map(str::to_string)
        })
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_frequency_says_its_band_and_channel() {
        assert_eq!(channel(2412), Some(("2.4 GHz", 1)));
        assert_eq!(channel(2484), Some(("2.4 GHz", 14)));
        assert_eq!(channel(5180), Some(("5 GHz", 36)));
        assert_eq!(channel(5955), Some(("6 GHz", 1)));
        assert_eq!(channel(900), None);
    }
    #[test]
    fn aps_keep_the_active_radio_and_saved_credentials_match_authentication() {
        let snapshot = json!({
            "devices": [{
              "kind": 2, "active": "/active", "activeAp": "/weak", "accessPoints": [
                {"ssid":[70], "label":"F", "path":"/weak", "strength":30, "flags":1, "needsEnterprise":true},
                {"ssid":[70], "label":"F", "path":"/strong", "strength":90, "flags":1, "needsEnterprise":true},
                {"ssid":[255], "label":"�", "path":"/raw1", "strength":65},
                {"ssid":[254], "label":"�", "path":"/raw2", "strength":60}
              ]
            }],
            "active": [{"path":"/active", "uuid":"active-enterprise"}],
            "profiles": [
                {"uuid":"open", "type":"802-11-wireless", "ssid":[70], "secured":false, "needsEnterprise":false},
                {"uuid":"enterprise", "type":"802-11-wireless", "ssid":[70], "secured":true, "needsEnterprise":true},
                {"uuid":"active-enterprise", "type":"802-11-wireless", "ssid":[70], "secured":true, "needsEnterprise":true}
            ]
        });
        let aps = access_points(&snapshot);
        assert_eq!(aps.len(), 3);
        let (device, ap) = aps[0];
        assert_eq!(ap["path"], "/weak");
        assert_eq!(
            saved_ap(&snapshot, device, ap).unwrap()["uuid"],
            "active-enterprise"
        );
        assert_eq!(
            saved_ap(&snapshot, &json!({"active":"/"}), ap).unwrap()["uuid"],
            "enterprise"
        );
    }
}
