// SPDX-License-Identifier: GPL-3.0-or-later
//! AppWindow client for Bluetooth1 (#1103 8g). The shell renders pairing and file consent
//! for the whole session (`Bluetooth1.RegisterUi`); Settings never registers. While the page
//! is shown it holds a discovery and a visibility lease, so nearby devices appear without a
//! search button and this computer can be found from a phone: leaving the page closes this
//! client's connection, which releases both.
use crate::exports::Exports;
use nk::{Activated, Node, Space, Type, TypeScale, Value, Weight};
use nk_platform::bluetooth::{
    self, IFACE, PATH, Snapshot, device_icon, device_name, items, named, text as item_text,
};
use serde_json::Value as Json;
use std::{
    collections::BTreeMap,
    sync::mpsc::{self, Receiver, Sender},
    time::Duration,
};
use zbus::{
    blocking::{Connection, connection::Builder},
    zvariant::ObjectPath,
};

pub const PAGE: &str = "bluetooth";
const PREFIX: &str = "bluetooth:";
/// The radio's own lane; every device has a lane named by its path.
const RADIO: &str = "radio";

#[derive(Default)]
pub struct Bluetooth {
    client: Option<Client>,
    snapshot: Option<Snapshot>,
    loaded: bool,
    /// One operation at a time per lane (the radio, or a device's path): what, and its number.
    pending: BTreeMap<String, (Op, u64)>,
    sequence: u64,
    error: Option<&'static str>,
    /// The adapter the leases were asked for, in the service generation that holds them.
    leased: Option<(String, u64, String)>,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Op {
    Power,
    Pair,
    CancelPairing,
    Connect,
    Disconnect,
    Forget,
    Lease,
}

struct Client {
    conn: Connection,
    snapshots: Receiver<Option<Snapshot>>,
    replies: Receiver<Reply>,
    send: Sender<Reply>,
}

struct Reply {
    owner: String,
    epoch: u64,
    lane: String,
    sequence: u64,
    result: Result<(), String>,
}

impl Client {
    fn connect() -> Result<Self, String> {
        // Pair waits for the person at both ends: BlueZ and the service allow 120 s.
        let conn = Builder::session()
            .and_then(|builder| builder.method_timeout(Duration::from_secs(150)).build())
            .map_err(|e| e.to_string())?;
        let (tx, snapshots) = mpsc::channel();
        let read = conn.clone();
        std::thread::spawn(move || {
            if bluetooth::watch(&read, |value| tx.send(value).is_ok()).is_err() {
                let _ = tx.send(None);
            }
        });
        let (send, replies) = mpsc::channel();
        Ok(Self {
            conn,
            snapshots,
            replies,
            send,
        })
    }

    fn call(
        &self,
        snapshot: &Snapshot,
        lane: String,
        sequence: u64,
        call: Call,
        activation: Option<nk_wayland::ActivationToken>,
    ) {
        let conn = self.conn.clone();
        let send = self.send.clone();
        let owner = snapshot.owner.clone();
        let epoch = snapshot.epoch;
        std::thread::spawn(move || {
            let result = call.send(
                &conn,
                &owner,
                activation.as_ref().map(|token| token.as_str()),
            );
            let _ = send.send(Reply {
                owner,
                epoch,
                lane,
                sequence,
                result,
            });
        });
    }
}

impl Drop for Client {
    fn drop(&mut self) {
        // The service ends a lease whose holder leaves the bus.
        let _ = self.conn.clone().close();
    }
}

enum Call {
    Power(String, bool),
    Pair(String),
    CancelPairing(String),
    Connect(String),
    Disconnect(String),
    Forget(String),
    Lease(String),
}

impl Call {
    fn send(self, conn: &Connection, owner: &str, activation: Option<&str>) -> Result<(), String> {
        if bluetooth::owner(conn)? != owner {
            return Err("Bluetooth1 owner changed".into());
        }
        fn path(value: &str) -> Result<ObjectPath<'_>, String> {
            ObjectPath::try_from(value).map_err(|e| e.to_string())
        }
        let token = activation.unwrap_or("");
        match &self {
            Self::Pair(device) if !token.is_empty() => {
                method(conn, owner, "PairWithActivation", &(path(device)?, token))
            }
            Self::Connect(device) if !token.is_empty() => method(
                conn,
                owner,
                "ConnectWithActivation",
                &(path(device)?, token),
            ),
            Self::Power(adapter, on) => method(conn, owner, "SetPowered", &(path(adapter)?, *on)),
            Self::Pair(device) => method(conn, owner, "Pair", &(path(device)?,)),
            Self::CancelPairing(device) => method(conn, owner, "CancelPairing", &(path(device)?,)),
            Self::Connect(device) => method(conn, owner, "Connect", &(path(device)?,)),
            Self::Disconnect(device) => method(conn, owner, "Disconnect", &(path(device)?,)),
            Self::Forget(device) => method(conn, owner, "Forget", &(path(device)?,)),
            Self::Lease(adapter) => {
                // Both leases live as long as this connection; their numbers are not needed.
                method(conn, owner, "HoldDiscovery", &(path(adapter)?,))?;
                method(conn, owner, "HoldDiscoverable", &(path(adapter)?,))
            }
        }
    }
}

fn method(
    conn: &Connection,
    owner: &str,
    name: &str,
    body: &(impl serde::Serialize + zbus::zvariant::DynamicType),
) -> Result<(), String> {
    conn.call_method(Some(owner), PATH, Some(IFACE), name, body)
        .map(drop)
        .map_err(|e| e.to_string())
}

/// The adapter this page shows: the first, as the Control Center's tile.
fn adapter(data: &Json) -> Option<&Json> {
    items(data, "adapters").next()
}

fn device<'a>(data: &'a Json, path: &str) -> Option<&'a Json> {
    items(data, "devices").find(|d| item_text(d, "path") == path)
}

impl Bluetooth {
    pub fn visit(&mut self) {
        match Client::connect() {
            Ok(client) => self.client = Some(client),
            Err(error) => {
                self.loaded = true;
                eprintln!("nidara-settings-view: Bluetooth1 subscription failed: {error}");
            }
        }
    }

    pub fn poll(&mut self) -> bool {
        let Some(client) = &self.client else {
            return false;
        };
        let mut changed = false;
        let snapshot = client.snapshots.try_iter().last();
        let replies: Vec<_> = client.replies.try_iter().collect();
        if let Some(snapshot) = snapshot {
            self.loaded = true;
            if self
                .snapshot
                .as_ref()
                .zip(snapshot.as_ref())
                .is_none_or(|(a, b)| a.owner != b.owner || a.epoch != b.epoch)
            {
                // Another service generation: nothing asked of the old one is answered here.
                self.pending.clear();
                self.leased = None;
                self.error = None;
            }
            self.snapshot = snapshot;
            changed = true;
        }
        for reply in replies {
            if self
                .snapshot
                .as_ref()
                .is_none_or(|s| s.owner != reply.owner || s.epoch != reply.epoch)
                || self.pending.get(&reply.lane).map(|(_, n)| *n) != Some(reply.sequence)
            {
                continue;
            }
            let (op, _) = self.pending.remove(&reply.lane).expect("checked above");
            self.error = reply.result.err().and_then(|error| failure(op, &error));
            changed = true;
        }
        self.lease();
        changed
    }

    /// Asks for the leases once per service generation, when the radio is on: a powered-off
    /// adapter cannot discover. The service keeps them across the radio going off and on.
    fn lease(&mut self) {
        let Some(snapshot) = &self.snapshot else {
            return;
        };
        let Some(adapter) = adapter(&snapshot.data).filter(|a| a["powered"] == true) else {
            return;
        };
        let wanted = (
            snapshot.owner.clone(),
            snapshot.epoch,
            item_text(adapter, "path").to_owned(),
        );
        if self.leased.as_ref() != Some(&wanted) {
            let call = Call::Lease(wanted.2.clone());
            self.leased = Some(wanted);
            self.request("lease".into(), Op::Lease, call, None);
        }
    }

    fn request(
        &mut self,
        lane: String,
        op: Op,
        call: Call,
        activation: Option<nk_wayland::ActivationToken>,
    ) -> bool {
        if let (Some(snapshot), Some(client)) = (&self.snapshot, &self.client)
            && !self.pending.contains_key(&lane)
        {
            self.sequence += 1;
            self.pending.insert(lane.clone(), (op, self.sequence));
            if op != Op::Lease {
                self.error = None;
            }
            client.call(snapshot, lane, self.sequence, call, activation);
            true
        } else {
            false
        }
    }

    /// Pairing and connecting may ask the person something in the shell's prompt, which then
    /// needs an activation token to come forward.
    pub fn may_prompt(action: &Activated) -> bool {
        action
            .action
            .strip_prefix(PREFIX)
            .and_then(|text| text.split('|').nth(2))
            .is_some_and(|verb| matches!(verb, "pair" | "connect"))
    }

    pub fn activate(
        &mut self,
        activated: &Activated,
        activation: Option<nk_wayland::ActivationToken>,
    ) -> bool {
        let Some(action) = activated.action.strip_prefix(PREFIX) else {
            return false;
        };
        let Some(snapshot) = self
            .snapshot
            .as_ref()
            .filter(|s| s.data["available"] == true)
        else {
            return true;
        };
        let mut fields = action.split('|');
        let [Some(owner), Some(epoch), Some(verb), Some(target)] =
            std::array::from_fn(|_| fields.next())
        else {
            return true;
        };
        if fields.next().is_some()
            || owner != snapshot.owner
            || epoch.parse::<u64>() != Ok(snapshot.epoch)
        {
            return true;
        }
        let data = &snapshot.data;
        let shown = adapter(data).map(|a| item_text(a, "path"));
        let found = device(data, target).filter(|d| Some(item_text(d, "adapter")) == shown);
        let paired = found.is_some_and(|d| d["paired"] == true);
        let command = match (verb, &activated.value) {
            ("power", Some(Value::Bool(on))) => shown
                .filter(|path| *path == target)
                .map(|_| (RADIO.to_owned(), Op::Power, Call::Power(target.into(), *on))),
            ("pair", _) if found.is_some() && !paired => {
                Some((target.into(), Op::Pair, Call::Pair(target.into())))
            }
            // Its own lane: the pairing it cancels holds the device's.
            ("cancel-pairing", _)
                if self
                    .pending
                    .get(target)
                    .is_some_and(|(op, _)| *op == Op::Pair) =>
            {
                Some((
                    format!("cancel:{target}"),
                    Op::CancelPairing,
                    Call::CancelPairing(target.into()),
                ))
            }
            ("connect", _) if paired => {
                Some((target.into(), Op::Connect, Call::Connect(target.into())))
            }
            ("disconnect", _) if paired => Some((
                target.into(),
                Op::Disconnect,
                Call::Disconnect(target.into()),
            )),
            ("forget", _) if paired => {
                Some((target.into(), Op::Forget, Call::Forget(target.into())))
            }
            _ => None,
        };
        if let Some((lane, op, call)) = command {
            let activation = activation.filter(|_| matches!(op, Op::Pair | Op::Connect));
            self.request(lane, op, call, activation);
        }
        true
    }

    pub fn rows(&self, types: &TypeScale, e: &Exports) -> Result<Vec<Node>, String> {
        let Some(snapshot) = &self.snapshot else {
            return Ok(vec![label(
                "bluetooth/status",
                if self.loaded {
                    "settings.bluetooth.error.no-service"
                } else {
                    "settings.native.loading"
                },
                types,
                e,
            )?]);
        };
        let data = &snapshot.data;
        let Some(radio) = adapter(data).filter(|_| data["available"] == true) else {
            return Ok(vec![label(
                "bluetooth/status",
                "settings.bluetooth.error.no-adapter",
                types,
                e,
            )?]);
        };
        let cx = Context(snapshot);
        let mut rows = Vec::new();
        if let Some(error) = self.error {
            rows.push(label("bluetooth/error", error, types, e)?);
        }
        let path = item_text(radio, "path");
        let powered = radio["powered"] == true;
        let title = e.text("settings.bluetooth.enable")?;
        let details = if powered && radio["discoverable"] == true {
            e.text("settings.bluetooth.visible-as")?
                .replace("{0}", item_text(radio, "alias"))
        } else {
            e.text("settings.bluetooth.enable.desc")?.to_owned()
        };
        let switch = nk::Switch::new("bluetooth/power", title, cx.action("power", path), powered)
            .enabled(!self.pending.contains_key(RADIO));
        rows.push(
            nk::Group::new(
                "bluetooth/radio",
                nk::Column::new(
                    "bluetooth/radio/rows",
                    vec![row(
                        "bluetooth/radio/row",
                        title,
                        &details,
                        None,
                        vec![switch.into()],
                        types,
                    )],
                ),
            )
            .into(),
        );
        if !powered {
            return Ok(rows);
        }
        let on_radio = || items(data, "devices").filter(|d| item_text(d, "adapter") == path);
        let mut mine: Vec<_> = on_radio().filter(|d| d["paired"] == true).collect();
        mine.sort_by_key(|d| (d["connected"] != true, device_name(d).to_lowercase()));
        let mut body = Vec::new();
        for d in mine {
            body.push(self.paired_row(&cx, d, types, e)?);
        }
        group(
            &mut rows,
            "bluetooth/paired",
            "settings.bluetooth.group.paired",
            body,
            types,
            e,
        )?;
        // Only devices that say what they are: the rest of what a scan hears is addresses.
        let mut nearby: Vec<_> = on_radio()
            .filter(|d| d["paired"] != true && named(d))
            .collect();
        nearby.sort_by_key(|d| {
            (
                std::cmp::Reverse(d["rssi"].as_i64().unwrap_or(i64::MIN)),
                device_name(d).to_lowercase(),
            )
        });
        let mut body = Vec::new();
        for d in nearby.into_iter().take(64) {
            body.push(self.nearby_row(&cx, d, types, e)?);
        }
        if body.is_empty() {
            body.push(label(
                "bluetooth/nearby/empty",
                if radio["discovering"] == true {
                    "settings.bluetooth.searching"
                } else {
                    "settings.bluetooth.no-devices"
                },
                types,
                e,
            )?);
        }
        group(
            &mut rows,
            "bluetooth/nearby",
            "settings.bluetooth.group.detected",
            body,
            types,
            e,
        )?;
        Ok(rows)
    }

    fn paired_row(
        &self,
        cx: &Context<'_>,
        d: &Json,
        types: &TypeScale,
        e: &Exports,
    ) -> Result<Node, String> {
        let path = item_text(d, "path");
        let key = format!("bluetooth/device/{}", identity(path));
        let pending = self.pending.get(path).map(|(op, _)| *op);
        let connected = d["connected"] == true;
        let mut details = vec![
            e.text(match pending {
                Some(Op::Connect) => "settings.bluetooth.connecting",
                Some(Op::Disconnect) => "settings.bluetooth.disconnecting",
                _ if connected => "settings.bluetooth.connected",
                _ => "settings.bluetooth.not-connected",
            })?
            .to_owned(),
        ];
        if let Some(percent) = d["batteryPercent"].as_u64() {
            details.push(
                e.text("settings.bluetooth.battery")?
                    .replace("{0}", &percent.to_string()),
            );
        }
        let idle = pending.is_none();
        let (verb, title) = if connected {
            ("disconnect", "settings.bluetooth.disconnect")
        } else {
            ("connect", "settings.bluetooth.connect")
        };
        let controls = vec![
            button(
                &format!("{key}/forget"),
                "settings.bluetooth.forget",
                cx.action("forget", path),
                idle,
                types,
                e,
            )?
            .appearance(nk::ButtonAppearance::Destructive)
            .into(),
            button(
                &format!("{key}/{verb}"),
                title,
                cx.action(verb, path),
                idle,
                types,
                e,
            )?
            .into(),
        ];
        Ok(row(
            &key,
            device_name(d),
            &details.join(" · "),
            Some(device_icon(d)),
            controls,
            types,
        ))
    }

    fn nearby_row(
        &self,
        cx: &Context<'_>,
        d: &Json,
        types: &TypeScale,
        e: &Exports,
    ) -> Result<Node, String> {
        let path = item_text(d, "path");
        let key = format!("bluetooth/device/{}", identity(path));
        let pairing = self
            .pending
            .get(path)
            .is_some_and(|(op, _)| *op == Op::Pair);
        let (details, control) = if pairing {
            (
                e.text("settings.bluetooth.pairing")?,
                button(
                    &format!("{key}/cancel"),
                    "settings.bluetooth.pairing.cancel",
                    cx.action("cancel-pairing", path),
                    !self.pending.contains_key(&format!("cancel:{path}")),
                    types,
                    e,
                )?,
            )
        } else {
            (
                "",
                button(
                    &format!("{key}/pair"),
                    "settings.bluetooth.pair",
                    cx.action("pair", path),
                    !self.pending.contains_key(path),
                    types,
                    e,
                )?
                .appearance(nk::ButtonAppearance::Default),
            )
        };
        Ok(row(
            &key,
            device_name(d),
            details,
            Some(device_icon(d)),
            vec![control.into()],
            types,
        ))
    }
}

/// What an answer that is not a success says on the page; a cancellation says nothing.
fn failure(op: Op, error: &str) -> Option<&'static str> {
    if error.contains("Cancelled") || op == Op::Lease {
        return None;
    }
    Some(if error.contains("TimedOut") {
        "settings.bluetooth.native.timed-out"
    } else if op == Op::Pair && error.contains("Incomplete") {
        "settings.bluetooth.native.incomplete"
    } else {
        "settings.bluetooth.native.error"
    })
}

/// A device's path as a key: the object path's own characters are fine for one.
fn identity(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

struct Context<'a>(&'a Snapshot);
impl Context<'_> {
    fn action(&self, verb: &str, target: &str) -> String {
        format!("{PREFIX}{}|{}|{verb}|{target}", self.0.owner, self.0.epoch)
    }
}

fn label(key: &str, text: &str, types: &TypeScale, e: &Exports) -> Result<Node, String> {
    Ok(nk::Label::new(key, e.text(text)?, types.style(Type::Body, Weight::Regular)).into())
}

fn button(
    key: &str,
    title: &str,
    action: String,
    enabled: bool,
    types: &TypeScale,
    e: &Exports,
) -> Result<nk::Button, String> {
    Ok(nk::Button::new(
        key,
        e.text(title)?,
        action,
        types.style(Type::Body, Weight::Regular),
    )
    .enabled(enabled))
}

fn group(
    rows: &mut Vec<Node>,
    key: &str,
    title: &str,
    body: Vec<Node>,
    types: &TypeScale,
    e: &Exports,
) -> Result<(), String> {
    if !body.is_empty() {
        rows.push(
            nk::Label::new(
                format!("{key}/title"),
                e.text(title)?,
                types.style(Type::Body, Weight::Medium),
            )
            .into(),
        );
        rows.push(nk::Group::new(key, nk::Column::new(format!("{key}/rows"), body)).into());
    }
    Ok(())
}

fn row(
    key: &str,
    title: &str,
    details: &str,
    icon: Option<&str>,
    controls: Vec<Node>,
    types: &TypeScale,
) -> Node {
    let body = types.style(Type::Body, Weight::Regular);
    let mut row = nk::ListRow::new(key, title, body);
    if let Some(icon) = icon {
        row = row.leading(nk::Image::new(format!("{key}/icon"), icon, 18.));
    }
    if !details.is_empty() {
        row = row.subtitle(details, types.style(Type::Small, Weight::Regular));
    }
    if !controls.is_empty() {
        row = row.trailing(nk::Row::new(format!("{key}/actions"), controls).gap(Space::S2));
    }
    row.into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn only_pairing_and_connecting_may_bring_the_shells_prompt_forward() {
        let action = |verb: &str| Activated {
            key: "k".into(),
            action: format!("{PREFIX}:1.4|3|{verb}|/org/bluez/hci0/dev_AA"),
            value: None,
        };
        assert!(Bluetooth::may_prompt(&action("pair")));
        assert!(Bluetooth::may_prompt(&action("connect")));
        assert!(!Bluetooth::may_prompt(&action("forget")));
        assert!(!Bluetooth::may_prompt(&action("power")));
    }

    #[test]
    fn a_cancelled_pairing_says_nothing_and_a_lease_never_shows() {
        assert_eq!(
            failure(Op::Pair, "org.nidara.Bluetooth1.Error.Cancelled"),
            None
        );
        assert_eq!(
            failure(Op::Lease, "org.nidara.Bluetooth1.Error.Failed"),
            None
        );
        assert_eq!(
            failure(Op::Pair, "org.nidara.Bluetooth1.Error.Incomplete"),
            Some("settings.bluetooth.native.incomplete")
        );
        assert_eq!(
            failure(Op::Connect, "org.nidara.Bluetooth1.Error.TimedOut"),
            Some("settings.bluetooth.native.timed-out")
        );
    }

    const ADAPTER: &str = "/org/bluez/hci0";

    fn shown(powered: bool) -> Bluetooth {
        let device = |n: u8, alias: &str, paired: bool| {
            json!({
                "path": format!("{ADAPTER}/dev_0{n}"), "adapter": ADAPTER,
                "address": format!("00:00:00:00:00:0{n}"), "alias": alias, "name": "",
                "icon": "audio-headphones", "paired": paired, "connected": paired,
                "batteryPercent": if paired { json!(80) } else { json!(null) }, "rssi": -40,
            })
        };
        let data = json!({
            "schemaVersion": 1, "available": true,
            "adapters": [{"path": ADAPTER, "alias": "nidara-pc", "powered": powered,
                "discoverable": powered, "discovering": powered}],
            "devices": [
                device(1, "Headphones", true),
                device(2, "Phone", false),
                // What a scan hears from a device with no name: only its address.
                device(3, "00-00-00-00-00-03", false),
            ],
        });
        Bluetooth {
            snapshot: Some(Snapshot {
                owner: ":1.4".into(),
                epoch: 3,
                revision: 1,
                data,
            }),
            loaded: true,
            ..Default::default()
        }
    }

    fn page(b: &Bluetooth) -> String {
        let root = std::env::var_os("NK_SETTINGS_DATA")
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|| {
                std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                    .join("../../build/settings-data")
            });
        let e = Exports::load(&root).expect("generate settings-data before running Settings tests");
        let appearance = nk_platform::portal::Appearance {
            accent: [0., 136. / 255., 1.],
            dark: true,
            reduce_transparency: false,
            window_background: "tinted".into(),
            reduced_motion: false,
            font: "Inter 11".into(),
            text_scale: 1.,
        };
        let types = TypeScale::load(&e, &appearance).unwrap();
        format!("{:?}", b.rows(&types, &e).unwrap())
    }

    #[test]
    fn the_page_lists_paired_devices_then_the_named_ones_nearby() {
        let mut b = shown(true);
        let text = page(&b);
        let act = |verb: &str, n: u8| format!("|{verb}|{ADAPTER}/dev_0{n}");
        assert!(
            text.contains("nidara-pc"),
            "the name this computer is visible as"
        );
        assert!(text.contains("Headphones") && text.contains("Battery 80%"));
        assert!(text.contains(&act("disconnect", 1)) && text.contains(&act("forget", 1)));
        assert!(text.contains(&act("pair", 2)));
        assert!(!text.contains("dev_03"), "an unnamed device is not listed");
        // A pairing under way offers its cancellation instead of another pairing.
        b.pending.insert(format!("{ADAPTER}/dev_02"), (Op::Pair, 1));
        let text = page(&b);
        assert!(text.contains(&act("cancel-pairing", 2)) && !text.contains(&act("pair", 2)));
    }

    #[test]
    fn with_the_radio_off_only_its_switch_is_left() {
        let text = page(&shown(false));
        assert!(text.contains(&format!("|power|{ADAPTER}")));
        assert!(!text.contains("dev_0"));
    }
}
