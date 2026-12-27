// SPDX-License-Identifier: GPL-3.0-or-later
//! What the items say, on a bus connection of its own.
//!
//! zbus stops reading a connection while one of its streams is full, and the bus drops a
//! connection that stops reading. An item may signal without end, so its signals never share
//! the connection the session's services answer on, and the task that reads them waits for
//! nothing else: it notes what changed in the state and goes back to reading. Reading the
//! item, telling our clients and retiring menus are other tasks' work, each at most once per
//! `INTERVAL`.
use super::*;

const RECONNECT: Duration = Duration::from_secs(1);
const RECONNECT_MAX: Duration = Duration::from_secs(60);

/// The items' connection and its signals.
pub struct Link {
    /// Keeps the connection open for the streams.
    _conn: Connection,
    signals: futures_util::stream::SelectAll<zbus::MessageStream>,
}
impl Link {
    pub async fn open() -> zbus::Result<Self> {
        let conn = Connection::session().await?;
        // Match at the bus: unrelated apps' signals must not wake this service.
        let mut signals = futures_util::stream::SelectAll::new();
        for rule in signal_rules()? {
            signals.push(zbus::MessageStream::for_match_rule(rule, &conn, Some(256)).await?);
        }
        Ok(Self {
            _conn: conn,
            signals,
        })
    }
}
/// Reads the items' signals for as long as the daemon lives.
pub async fn run(tray: Tray, mut link: Link) {
    loop {
        while let Some(Ok(message)) = link.signals.next().await {
            tray.heard(&message);
        }
        eprintln!("[tray] the items' bus connection was lost; reconnecting");
        let mut wait = RECONNECT;
        link = loop {
            tokio::time::sleep(wait).await;
            wait = (wait * 2).min(RECONNECT_MAX);
            if let Ok(link) = Link::open().await {
                break link;
            }
        };
        tray.missed();
    }
}
impl Tray {
    /// Whatever the items said while nobody listened: ask them all again.
    fn missed(&self) {
        let mut s = self.state.write().unwrap();
        let keys = s.items.keys().cloned().collect::<Vec<_>>();
        for k in keys {
            s.pending
                .entry(k)
                .or_default()
                .extend(FIELDS.iter().map(|f| f.to_string()));
        }
        let tokens = s.menus.keys().cloned().collect::<Vec<_>>();
        s.stale_menus.extend(tokens);
        self.jobs.notify_one();
        self.menu_changes.notify_one();
    }
    /// Notes one signal. Never waits: see the module.
    fn heard(&self, msg: &zbus::Message) {
        let h = msg.header();
        let (Some(owner), Some(path), Some(iface), Some(member)) =
            (h.sender(), h.path(), h.interface(), h.member())
        else {
            return;
        };
        let (iface, member) = (iface.as_str(), member.as_str());
        if iface == "com.canonical.dbusmenu" {
            if matches!(member, "LayoutUpdated" | "ItemsPropertiesUpdated") {
                self.note_menus(owner.as_str(), path.as_str());
            }
            return;
        }
        let mut fields = BTreeSet::new();
        let mut inline = Props::new();
        if ITEM_IFACES.contains(&iface) {
            fields.extend(model::fields(member).iter().map(|s| s.to_string()));
            if member == "NewStatus"
                && let Ok((status,)) = msg.body().deserialize::<(String,)>()
            {
                fields.remove("Status");
                inline.insert("Status".into(), val(status));
            }
            if member == "XAyatanaNewLabel"
                && let Ok((label, guide)) = msg.body().deserialize::<(String, String)>()
            {
                fields.clear();
                inline.insert("XAyatanaLabel".into(), val(label));
                inline.insert("XAyatanaLabelGuide".into(), val(guide));
            }
        }
        if iface == "org.freedesktop.DBus.Properties"
            && member == "PropertiesChanged"
            && let Ok((item_iface, changed, invalidated)) =
                msg.body().deserialize::<(String, Props, Vec<String>)>()
            && ITEM_IFACES.contains(&item_iface.as_str())
        {
            inline.extend(
                changed
                    .into_iter()
                    .filter(|(k, _)| FIELDS.contains(&k.as_str())),
            );
            fields.extend(
                invalidated
                    .into_iter()
                    .filter(|s| FIELDS.contains(&s.as_str())),
            );
        }
        if fields.is_empty() && inline.is_empty() {
            return;
        }
        let mut s = self.state.write().unwrap();
        let keys = s
            .items
            .iter()
            .filter(|(_, i)| i.owner == owner.as_str() && i.path == path.as_str())
            .map(|(k, _)| k.clone())
            .collect::<Vec<_>>();
        let mut updated = false;
        for k in keys {
            let other = s
                .items
                .iter()
                .filter(|(key, _)| **key != k)
                .map(|(_, i)| i.bytes())
                .sum();
            if let Some(i) = s.items.get_mut(&k) {
                // A read under way must not undo these. What was only invalidated is read
                // again anyway, so a read under way still counts: a flood of
                // invalidations would otherwise discard every one.
                i.version += 1;
                for field in inline.keys() {
                    i.field_versions.insert(field.clone(), i.version);
                }
                i.apply(inline.clone(), other);
                updated |= i.ready && !inline.is_empty();
            }
            if let Some(pending) = s.pending.get_mut(&k) {
                for field in inline.keys() {
                    pending.remove(field);
                }
            }
            if !fields.is_empty() {
                s.pending.entry(k).or_default().extend(fields.clone());
                self.jobs.notify_one();
            }
        }
        if updated {
            self.changed();
        }
    }
    /// The open menus at `path` hold rows that are no longer the app's.
    fn note_menus(&self, owner: &str, path: &str) {
        let mut s = self.state.write().unwrap();
        let tokens = s
            .menus
            .iter()
            .filter(|(_, m)| {
                m.path == path && s.items.get(&m.handle).is_some_and(|i| i.owner == owner)
            })
            .map(|(t, _)| t.clone())
            .collect::<Vec<_>>();
        if !tokens.is_empty() {
            s.stale_menus.extend(tokens);
            self.menu_changes.notify_one();
        }
    }
}
