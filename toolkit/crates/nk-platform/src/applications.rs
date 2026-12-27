// SPDX-License-Identifier: LGPL-3.0-or-later
//! Applications1 (`session/design/APPLICATIONS1-DOCK.md`), read the same way by every
//! program: the paged snapshot, its hydration rules, Search, and GetIcon with its error
//! classes. Each reader keeps its own model of the records and its own icon cache; this is
//! only the transport and the rules for when to read again.
use std::collections::HashMap;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::time::{Duration, Instant};
use zbus::blocking::{Connection, MessageIterator};
use zbus::export::serde::Serialize;
use zbus::zvariant::{DynamicDeserialize, DynamicType, OwnedValue};
use zbus::{MatchRule, message::Type};

pub const NAME: &str = "org.nidara.Applications";
pub const PATH: &str = "/org/nidara/Applications";
pub const IFACE: &str = "org.nidara.Applications1";
pub const DEADLINE: Duration = Duration::from_secs(2);

/// One record, or the snapshot's top level, as the service sends it.
pub type Dict = HashMap<String, OwnedValue>;

/// One whole generation of the catalogue: every page read, under one unique owner.
#[derive(Debug, Default, PartialEq)]
pub struct Snapshot {
    pub owner: String,
    pub epoch: u64,
    pub revision: u64,
    pub capabilities: Vec<String>,
    /// The snapshot's own fields (Layout, IconRevision, DefaultDirectoryApp…).
    pub state: Dict,
    pub apps: Vec<Dict>,
    pub window_matches: Vec<Dict>,
}

impl Snapshot {
    pub fn can(&self, capability: &str) -> bool {
        self.capabilities.iter().any(|c| c == capability)
    }
}

#[derive(Debug, PartialEq)]
pub enum Update {
    Snapshot(Snapshot),
    Unavailable(String),
}

pub fn connect() -> Result<Connection, String> {
    zbus::blocking::connection::Builder::session()
        .and_then(|b| b.method_timeout(DEADLINE).build())
        .map_err(|e| e.to_string())
}

enum Poke {
    Changed { epoch: u64, revision: u64 },
    Owner(String),
}

/// Every new snapshot, in order, until `emit` says stop or the connection closes. A
/// reader that wants to stop at will gives this a connection of its own and closes it.
pub fn watch(conn: Connection, emit: impl FnMut(Update) -> bool) {
    let (tx, rx) = channel();
    let mut emit = emit;
    if let Err(e) = subscribe(&conn, tx) {
        emit(Update::Unavailable(format!(
            "cannot subscribe to Applications1: {e}"
        )));
        return;
    }
    run(&rx, || read(&conn), emit);
}

fn subscribe(conn: &Connection, tx: Sender<Poke>) -> zbus::Result<()> {
    let changed = MatchRule::builder()
        .msg_type(Type::Signal)
        .interface(IFACE)?
        .member("Changed")?
        .path(PATH)?
        .build();
    let owner = MatchRule::builder()
        .msg_type(Type::Signal)
        .sender("org.freedesktop.DBus")?
        .interface("org.freedesktop.DBus")?
        .member("NameOwnerChanged")?
        .add_arg(NAME)?
        .build();
    // Both iterators exist before the first snapshot is read: nothing is missed between.
    let changed = MessageIterator::for_match_rule(changed, conn, Some(64))?;
    let owner = MessageIterator::for_match_rule(owner, conn, Some(16))?;
    let t = tx.clone();
    std::thread::Builder::new()
        .name("apps-changed".into())
        .spawn(move || {
            for m in changed.flatten() {
                if let Ok((epoch, revision, _)) = m.body().deserialize::<(u64, u64, Vec<String>)>()
                    && t.send(Poke::Changed { epoch, revision }).is_err()
                {
                    return;
                }
            }
        })?;
    std::thread::Builder::new()
        .name("apps-owner".into())
        .spawn(move || {
            for m in owner.flatten() {
                if let Ok((_, _, new)) = m.body().deserialize::<(String, String, String)>()
                    && tx.send(Poke::Owner(new)).is_err()
                {
                    return;
                }
            }
        })?;
    Ok(())
}

/// The hydration rules, apart from the bus so they can be tested with a fake reader.
fn run(
    rx: &Receiver<Poke>,
    mut read: impl FnMut() -> Result<Snapshot, String>,
    mut emit: impl FnMut(Update) -> bool,
) {
    let mut known: Option<(u64, u64)> = None;
    let mut retry: Option<Instant> = Some(Instant::now());
    let mut backoff = Duration::from_secs(1);
    loop {
        let poke = match retry {
            Some(at) => match rx.recv_timeout(at.saturating_duration_since(Instant::now())) {
                Ok(p) => Some(p),
                Err(RecvTimeoutError::Timeout) => None,
                Err(RecvTimeoutError::Disconnected) => return,
            },
            None => match rx.recv() {
                Ok(p) => Some(p),
                Err(_) => return,
            },
        };
        match poke {
            // Already seen, or from an owner we no longer read: nothing to do.
            Some(Poke::Changed { epoch, revision })
                if known.is_some_and(|(e, r)| e != epoch || r >= revision) && retry.is_none() =>
            {
                continue;
            }
            Some(Poke::Owner(new)) if new.is_empty() => {
                known = None;
                retry = None;
                if !emit(Update::Unavailable("Applications1 has no owner".into())) {
                    return;
                }
                continue;
            }
            // News of a catalogue that could not be read waits for the retry: a service that
            // is failing is not asked again, nor reported, once per change it announces.
            Some(Poke::Changed { .. }) if retry.is_some_and(|at| at > Instant::now()) => continue,
            // A new owner, a newer revision, or a retry: read again.
            _ => {}
        }
        let update = match read() {
            Ok(snapshot) => {
                known = Some((snapshot.epoch, snapshot.revision));
                retry = None;
                backoff = Duration::from_secs(1);
                Update::Snapshot(snapshot)
            }
            Err(e) => {
                known = None;
                retry = Some(Instant::now() + backoff);
                backoff = (backoff * 2).min(Duration::from_secs(60));
                Update::Unavailable(e)
            }
        };
        if !emit(update) {
            return;
        }
    }
}

/// One method of Applications1, by its well-known name.
pub fn call<B: Serialize + DynamicType, R>(
    conn: &Connection,
    method: &str,
    body: &B,
) -> Result<R, String>
where
    R: for<'d> DynamicDeserialize<'d>,
{
    call_at(conn, NAME, method, body)
}

/// One method of Applications1, asked of the owner a snapshot came from: a call meant for
/// one generation is never answered by the next.
pub fn call_at<B: Serialize + DynamicType, R>(
    conn: &Connection,
    owner: &str,
    method: &str,
    body: &B,
) -> Result<R, String>
where
    R: for<'d> DynamicDeserialize<'d>,
{
    conn.call_method(Some(owner), PATH, Some(IFACE), method, body)
        .and_then(|m| m.body().deserialize::<R>())
        .map_err(|e| format!("{method}: {e}"))
}

/// The ids Applications1's Search ranks for `query` (its tiers, APPLICATIONS1-DOCK.md §3),
/// best first, at most `limit` (1..=100). Asked against the catalogue revision it has now;
/// a catalogue that changed between the two is asked again, once.
pub fn search(
    conn: &Connection,
    epoch: u64,
    query: &str,
    limit: u32,
) -> Result<Vec<String>, String> {
    let props = zbus::blocking::Proxy::new(conn, NAME, PATH, IFACE).map_err(|e| e.to_string())?;
    let mut last = String::new();
    for _ in 0..2 {
        let revision: u64 = props
            .get_property("CatalogueRevision")
            .map_err(|e| e.to_string())?;
        match call::<_, (u64, Vec<Dict>)>(
            conn,
            "Search",
            &(epoch, revision, query, limit.clamp(1, 100), false),
        ) {
            Ok((_, records)) => {
                return Ok(records
                    .iter()
                    .map(|r| text(r, "DesktopId"))
                    .filter(|id| !id.is_empty())
                    .collect());
            }
            Err(e) => last = e,
        }
    }
    Err(last)
}

fn owner(conn: &Connection) -> Result<String, String> {
    conn.call_method(
        Some("org.freedesktop.DBus"),
        "/org/freedesktop/DBus",
        Some("org.freedesktop.DBus"),
        "GetNameOwner",
        &(NAME,),
    )
    .and_then(|r| r.body().deserialize())
    .map_err(|e| e.to_string())
}

/// The whole snapshot, every page, refused if the owner changed while it was read.
pub fn read(conn: &Connection) -> Result<Snapshot, String> {
    let before = owner(conn)?;
    let mut snapshot = pages(conn)?;
    if before != owner(conn)? {
        return Err("Applications1 owner changed during hydration".into());
    }
    snapshot.owner = before;
    Ok(snapshot)
}

fn pages(conn: &Connection) -> Result<Snapshot, String> {
    let props = zbus::blocking::Proxy::new(conn, NAME, PATH, IFACE).map_err(|e| e.to_string())?;
    let capabilities: Vec<String> = props
        .get_property("Capabilities")
        .map_err(|e| e.to_string())?;
    let (epoch, revision, state): (u64, u64, Dict) = call(conn, "GetSnapshot", &())?;
    let mut apps: Vec<Dict> = records(&state, "Apps");
    let mut next = text(&state, "AppsNext");
    let first = next.clone();
    let mut count = 0;
    while !next.is_empty() {
        count += 1;
        if count > 128 {
            return Err("Applications1 snapshot has too many pages".into());
        }
        let (page, token): (Vec<Dict>, String) =
            call(conn, "ReadSnapshotPage", &(epoch, next.as_str()))?;
        apps.extend(page);
        next = token;
    }
    let mut window_matches = records(&state, "WindowMatches");
    let mut next = text(&state, "WindowMatchesNext");
    let matching_first = next.clone();
    while !next.is_empty() {
        count += 1;
        if count > 256 {
            return Err("Applications1 snapshot has too many pages".into());
        }
        let (page, token): (Vec<Dict>, String) =
            call(conn, "ReadSnapshotPage", &(epoch, next.as_str()))?;
        window_matches.extend(page);
        next = token;
    }
    let close = if first.is_empty() {
        &matching_first
    } else {
        &first
    };
    if !close.is_empty() {
        let _: () = call(conn, "CloseSnapshot", &(epoch, close.as_str()))?;
    }
    Ok(Snapshot {
        owner: String::new(),
        epoch,
        revision,
        capabilities,
        state,
        apps,
        window_matches,
    })
}

pub fn text(d: &Dict, key: &str) -> String {
    d.get(key)
        .and_then(|v| <&str>::try_from(v).ok())
        .unwrap_or_default()
        .to_string()
}
pub fn number(d: &Dict, key: &str) -> u64 {
    d.get(key)
        .and_then(|v| u64::try_from(v).ok())
        .unwrap_or_default()
}
pub fn flag(d: &Dict, key: &str) -> bool {
    d.get(key)
        .and_then(|v| bool::try_from(v).ok())
        .unwrap_or_default()
}
pub fn dict(d: &Dict, key: &str) -> Option<Dict> {
    d.get(key)
        .and_then(|v| v.try_clone().ok())
        .and_then(|v| Dict::try_from(v).ok())
}
pub fn records(d: &Dict, key: &str) -> Vec<Dict> {
    d.get(key)
        .and_then(|v| v.try_clone().ok())
        .and_then(|v| Vec::<Dict>::try_from(v).ok())
        .unwrap_or_default()
}

/// Straight-alpha RGBA, as the service sends it.
#[derive(Clone, Debug, PartialEq)]
pub struct Icon {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
    /// The theme's generic application icon, sent in place of an app's own when that is
    /// missing or unreadable (its token starts `generic:`).
    pub generic: bool,
}

impl Icon {
    /// The art, once its size is inside the service's bounds and its bytes match it.
    pub fn raster(&self) -> Option<nk_render::Raster> {
        if self.width == 0
            || self.height == 0
            || self.width > 1024
            || self.height > 1024
            || self.rgba.len() != self.width as usize * self.height as usize * 4
        {
            return None;
        }
        nk_render::Raster::from_rgba(self.width as u16, self.height as u16, self.rgba.clone()).ok()
    }
}

/// What a failed icon read means for asking again.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum IconError {
    /// The service is decoding too much right now: ask again shortly.
    Busy,
    /// The bus or the reply failed: ask again later.
    Retry,
    /// This art does not exist for this request: asking again will not help.
    Unavailable,
}

pub fn icon_error(e: zbus::Error) -> IconError {
    if let zbus::Error::MethodError(name, _, _) = &e {
        if name.as_str().ends_with(".Busy") {
            return IconError::Busy;
        }
        if [
            ".NotFound",
            ".Unavailable",
            ".Stale",
            ".Invalid",
            ".Unsupported",
            ".AccessDenied",
        ]
        .iter()
        .any(|s| name.as_str().ends_with(s))
        {
            return IconError::Unavailable;
        }
    }
    IconError::Retry
}

/// The service's bounds (APPLICATIONS1-DOCK.md §2 GetIcon): 16..512 logical, scale 1..4.
/// Below 16 the caller asks for 16 and scales the art down itself.
pub fn icon_request(logical: f64, scale: f64) -> (u32, f64) {
    ((logical.ceil() as u32).clamp(16, 512), scale.clamp(1., 4.))
}

/// One app's icon, asked of the owner and generation the caller's snapshot named.
pub fn get_icon(
    conn: &Connection,
    owner: &str,
    epoch: u64,
    id: &str,
    generation: u64,
    logical: u32,
    scale: f64,
) -> Result<Icon, IconError> {
    let destination = if owner.is_empty() { NAME } else { owner };
    let reply = conn
        .call_method(
            Some(destination),
            PATH,
            Some(IFACE),
            "GetIcon",
            &(epoch, id, generation, logical, scale),
        )
        .map_err(icon_error)?;
    let (token, width, height, rgba): (String, u32, u32, Vec<u8>) = reply
        .body()
        .deserialize()
        .map_err(|_| IconError::Unavailable)?;
    Ok(Icon {
        width,
        height,
        rgba,
        generic: token.starts_with("generic:"),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    fn snapshot(epoch: u64, revision: u64) -> Snapshot {
        Snapshot {
            epoch,
            revision,
            ..Default::default()
        }
    }

    #[test]
    fn hydration_rereads_only_for_news_and_reports_loss() {
        let (tx, rx) = channel();
        let reads = RefCell::new(vec![
            Ok(snapshot(1, 5)),
            Ok(snapshot(1, 6)),
            Ok(snapshot(2, 1)),
        ]);
        let seen = RefCell::new(vec![]);
        // Queued while the first snapshot is read: one older, one equal, one newer.
        for revision in [4, 5, 6] {
            tx.send(Poke::Changed { epoch: 1, revision }).unwrap();
        }
        tx.send(Poke::Owner(String::new())).unwrap();
        tx.send(Poke::Owner(":1.9".into())).unwrap();
        drop(tx);
        run(
            &rx,
            || reads.borrow_mut().remove(0),
            |u| {
                seen.borrow_mut().push(u);
                true
            },
        );
        assert_eq!(
            seen.into_inner(),
            [
                Update::Snapshot(snapshot(1, 5)),
                Update::Snapshot(snapshot(1, 6)),
                Update::Unavailable("Applications1 has no owner".into()),
                Update::Snapshot(snapshot(2, 1)),
            ]
        );
        assert!(reads.into_inner().is_empty());
    }

    #[test]
    fn a_failed_read_is_unavailable_then_retried() {
        let (tx, rx) = channel::<Poke>();
        let reads = RefCell::new(vec![Err("no".to_string()), Ok(snapshot(1, 1))]);
        let seen = RefCell::new(vec![]);
        let t = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(1500));
            drop(tx);
        });
        run(
            &rx,
            || reads.borrow_mut().remove(0),
            |u| {
                seen.borrow_mut().push(u);
                true
            },
        );
        t.join().unwrap();
        assert_eq!(
            seen.into_inner(),
            [
                Update::Unavailable("no".into()),
                Update::Snapshot(snapshot(1, 1))
            ]
        );
    }

    #[test]
    fn a_burst_of_changes_does_not_hurry_a_failed_read() {
        let (tx, rx) = channel();
        for revision in 1..=500 {
            tx.send(Poke::Changed { epoch: 1, revision }).unwrap();
        }
        // A new owner is a new service: read at once, whatever the wait.
        tx.send(Poke::Owner(":1.9".into())).unwrap();
        drop(tx);
        let reads = RefCell::new(vec![Err("lost".to_string()), Ok(snapshot(2, 1))]);
        let seen = RefCell::new(vec![]);
        run(
            &rx,
            || reads.borrow_mut().remove(0),
            |u| {
                seen.borrow_mut().push(u);
                true
            },
        );
        assert_eq!(
            seen.into_inner(),
            [
                Update::Unavailable("lost".into()),
                Update::Snapshot(snapshot(2, 1))
            ]
        );
    }

    #[test]
    fn a_reader_that_says_stop_is_not_read_for_again() {
        let (tx, rx) = channel();
        let reads = RefCell::new(vec![Ok(snapshot(1, 1)), Ok(snapshot(1, 2))]);
        tx.send(Poke::Changed {
            epoch: 1,
            revision: 2,
        })
        .unwrap();
        let mut seen = 0;
        run(
            &rx,
            || reads.borrow_mut().remove(0),
            |_| {
                seen += 1;
                false
            },
        );
        assert_eq!(seen, 1);
        assert_eq!(
            reads.into_inner().len(),
            1,
            "the newer revision was not read"
        );
    }

    #[test]
    fn icon_sizes_stay_inside_the_service_bounds() {
        assert_eq!(icon_request(64., 1.25), (64, 1.25));
        assert_eq!(icon_request(3.2, 1.), (16, 1.));
        assert_eq!(icon_request(900., 9.), (512, 4.));
        assert_eq!(icon_request(63.2, 0.5), (64, 1.));
    }

    #[test]
    fn art_whose_bytes_do_not_match_its_size_is_refused() {
        let icon = |width, height, bytes| Icon {
            width,
            height,
            rgba: vec![0; bytes],
            generic: false,
        };
        assert!(icon(2, 2, 16).raster().is_some());
        assert!(icon(2, 2, 15).raster().is_none());
        assert!(icon(0, 2, 0).raster().is_none());
        assert!(icon(2048, 1, 2048 * 4).raster().is_none());
    }
}
