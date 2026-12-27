// SPDX-License-Identifier: GPL-3.0-or-later
//! What the players say, on a bus connection of its own.
//!
//! zbus stops reading a connection while one of its streams is full, and the bus drops a
//! connection that stops reading. A player may announce changes without end, so its signals
//! never share the connection the session's services answer on, and the task that reads them
//! does nothing else: it notes who changed and goes back to reading. A second task reads
//! the players again, each at most once per `INTERVAL`.
use super::*;
use std::collections::BTreeSet;
use tokio::time::Instant;

const PREFIX: &str = "org.mpris.MediaPlayer2";
/// A player's first change is read at once; while it goes on changing, no oftener than this.
const INTERVAL: Duration = Duration::from_millis(250);
const RECONNECT: Duration = Duration::from_secs(1);
const RECONNECT_MAX: Duration = Duration::from_secs(60);

#[derive(Default)]
struct Change {
    properties: bool,
    position: Option<i64>,
}
/// What changed since it was last read: one entry per player however much it said.
#[derive(Default)]
struct Changes {
    /// Bus names that came, went or passed to another owner.
    names: BTreeSet<String>,
    /// By unique owner.
    players: BTreeMap<String, Change>,
}
#[derive(Default)]
pub struct Inbox {
    changes: std::sync::Mutex<Changes>,
    wake: tokio::sync::Notify,
}
impl Inbox {
    fn name(&self, name: &str) {
        if self.changes.lock().unwrap().names.insert(name.into()) {
            self.wake.notify_one();
        }
    }
    fn player(&self, owner: &str, note: impl FnOnce(&mut Change)) {
        let mut changes = self.changes.lock().unwrap();
        let new = !changes.players.contains_key(owner);
        note(changes.players.entry(owner.into()).or_default());
        // One already noted has its reading due: a flood wakes nobody.
        if new {
            self.wake.notify_one();
        }
    }
    /// The changes whose turn has come. The others stay, and `Some` says when the first is.
    fn due(&self, read: &HashMap<String, Instant>) -> (Changes, Option<Instant>) {
        let mut changes = self.changes.lock().unwrap();
        let mut due = Changes::default();
        let waits = |key: &str| read.get(key).map(|at| *at + INTERVAL);
        let mut next: Option<Instant> = None;
        let mut later = |at: Instant| next = Some(next.map_or(at, |n| n.min(at)));
        let now = Instant::now();
        for name in std::mem::take(&mut changes.names) {
            match waits(&name).filter(|at| *at > now) {
                Some(at) => {
                    later(at);
                    changes.names.insert(name);
                }
                None => drop(due.names.insert(name)),
            }
        }
        for (owner, change) in std::mem::take(&mut changes.players) {
            match waits(&owner).filter(|at| *at > now) {
                Some(at) => {
                    later(at);
                    changes.players.insert(owner, change);
                }
                None => drop(due.players.insert(owner, change)),
            }
        }
        (due, next)
    }
}

/// The players' connection and its signals, subscribed before anything is asked.
struct Link {
    conn: Connection,
    signals: zbus::MessageStream,
    owners: zbus::MessageStream,
}
impl Link {
    async fn open() -> zbus::Result<Self> {
        let conn = Connection::session().await?;
        let signals = zbus::MatchRule::builder()
            .msg_type(zbus::message::Type::Signal)
            .path(MPRIS_PATH)?
            .build();
        let owners = zbus::MatchRule::builder()
            .msg_type(zbus::message::Type::Signal)
            .sender("org.freedesktop.DBus")?
            .interface("org.freedesktop.DBus")?
            .member("NameOwnerChanged")?
            .arg0ns(PREFIX)?
            .build();
        Ok(Self {
            signals: zbus::MessageStream::for_match_rule(signals, &conn, Some(256)).await?,
            owners: zbus::MessageStream::for_match_rule(owners, &conn, Some(64)).await?,
            conn,
        })
    }
    async fn names(&self) -> zbus::Result<Vec<String>> {
        Ok(zbus::fdo::DBusProxy::new(&self.conn)
            .await?
            .list_names()
            .await?
            .iter()
            .filter(|n| player_name(n.as_str()))
            .map(|n| n.to_string())
            .collect())
    }
    /// Until the bus drops the connection. Nothing here waits for anything but the bus.
    async fn read(mut self, inbox: &Inbox) {
        loop {
            tokio::select! {
                message = self.signals.next() => {
                    let Some(Ok(message)) = message else { return };
                    let header = message.header();
                    let (Some(sender), Some(iface), Some(member)) =
                        (header.sender(), header.interface(), header.member())
                    else {
                        continue;
                    };
                    match (iface.as_str(), member.as_str()) {
                        (PLAYER, "Seeked") => {
                            if let Ok((position,)) = message.body().deserialize::<(i64,)>() {
                                inbox.player(sender, |c| c.position = Some(position));
                            }
                        }
                        ("org.freedesktop.DBus.Properties", _) => {
                            inbox.player(sender, |c| c.properties = true);
                        }
                        _ => {}
                    }
                }
                message = self.owners.next() => {
                    let Some(Ok(message)) = message else { return };
                    if let Ok((name, _, _)) =
                        message.body().deserialize::<(String, String, String)>()
                        && player_name(&name)
                    {
                        inbox.name(&name);
                    }
                }
            }
        }
    }
}
fn player_name(name: &str) -> bool {
    name.strip_prefix(PREFIX)
        .is_some_and(|rest| rest.starts_with('.'))
}

/// The connection to reach players on, and the task that keeps one open and read.
/// The players already there are in the roster when `watch` returns.
pub struct Watch {
    link: Link,
}
impl Watch {
    pub async fn open() -> zbus::Result<(Self, Connection)> {
        let link = Link::open().await?;
        let conn = link.conn.clone();
        Ok((Self { link }, conn))
    }
    pub async fn start(self, media: &Media) -> zbus::Result<()> {
        let names = self.link.names().await?;
        let inbox = Arc::new(Inbox::default());
        let (m, notes) = (media.clone(), inbox.clone());
        tokio::spawn(async move {
            let mut link = self.link;
            loop {
                link.read(&notes).await;
                eprintln!("[media] the players' bus connection was lost; reconnecting");
                link = reopen(&m, &notes).await;
            }
        });
        for name in names {
            media.follow(&name).await;
        }
        tokio::spawn(apply(media.clone(), inbox));
        Ok(())
    }
}
async fn reopen(media: &Media, inbox: &Inbox) -> Link {
    let mut wait = RECONNECT;
    loop {
        tokio::time::sleep(wait).await;
        wait = (wait * 2).min(RECONNECT_MAX);
        let Ok(link) = Link::open().await else {
            continue;
        };
        let Ok(names) = link.names().await else {
            continue;
        };
        *media.players.write().unwrap() = link.conn.clone();
        // Whoever came or went while nobody listened.
        let known: Vec<_> = {
            let roster = media.roster.read().unwrap();
            roster.players.values().map(|p| p.bus.clone()).collect()
        };
        for name in names.iter().chain(&known) {
            inbox.name(name);
        }
        return link;
    }
}
async fn apply(media: Media, inbox: Arc<Inbox>) {
    // When each name and owner was last read; one past its interval is forgotten.
    let mut read: HashMap<String, Instant> = HashMap::new();
    loop {
        read.retain(|_, at| at.elapsed() < INTERVAL);
        let (due, next) = inbox.due(&read);
        if due.names.is_empty() && due.players.is_empty() {
            let turn = async {
                match next {
                    Some(at) => tokio::time::sleep_until(at).await,
                    None => std::future::pending().await,
                }
            };
            tokio::select! { _ = inbox.wake.notified() => {}, _ = turn => {} }
            continue;
        }
        for name in due.names {
            media.follow(&name).await;
            read.insert(name, Instant::now());
        }
        for (owner, change) in due.players {
            media.changed(&owner, change).await;
            read.insert(owner, Instant::now());
        }
    }
}
impl Media {
    /// Bring the roster to who owns `name` now.
    async fn follow(&self, name: &str) {
        let owner = async {
            let bus = zbus::names::BusName::try_from(name).ok()?;
            let dbus = zbus::fdo::DBusProxy::new(&self.players()).await.ok()?;
            Some(dbus.get_name_owner(bus).await.ok()?.to_string())
        }
        .await;
        let gone: Vec<_> = {
            let roster = self.roster.read().unwrap();
            let players = roster.players.values();
            players
                .filter(|p| p.bus == name && Some(&p.owner) != owner.as_ref())
                .map(|p| p.owner.clone())
                .collect()
        };
        for old in gone {
            let _ = self.remove(name, &old).await;
        }
        if let Some(owner) = owner {
            let _ = self.refresh(name, &owner).await;
        }
    }
    async fn changed(&self, owner: &str, change: Change) {
        let players: Vec<_> = {
            let roster = self.roster.read().unwrap();
            let players = roster.players.values();
            players.filter(|p| p.owner == owner).cloned().collect()
        };
        for player in players {
            if change.properties {
                let _ = self.refresh(&player.bus, &player.owner).await;
            }
            if let Some(position) = change.position {
                let _guard = self.updates.lock().await;
                if let Some(live) = self.roster.write().unwrap().players.get_mut(&player.path) {
                    live.anchor(position, now());
                }
                let _ = bus::publish(self).await;
            }
        }
    }
}
