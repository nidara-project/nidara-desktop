// SPDX-License-Identifier: GPL-3.0-or-later
//! NetworkManager's cached connectivity is local. Only a button press starts GeoIP.
use super::{
    model::{Model, Step},
    region::{Place, find},
};
use std::{
    process::Command,
    sync::mpsc::{self, Receiver, TryRecvError},
    time::{Duration, Instant},
};

#[derive(Default, PartialEq, Debug)]
pub enum Detection {
    #[default]
    Idle,
    Waiting,
    Failed,
    Suggest(Place),
}
/// The preview can be looked at as if the computer had no network.
pub fn offline() -> bool {
    cfg!(test) || std::env::var_os("NIDARA_INSTALLER_OFFLINE").is_some()
}
fn online() -> bool {
    !offline()
        && Command::new("/usr/bin/nmcli")
            .env("LC_ALL", "C")
            .args(["--wait", "2", "-t", "networking", "connectivity"])
            .output()
            .is_ok_and(|o| o.status.success() && o.stdout.trim_ascii() == b"full")
}
fn parse(bytes: &[u8]) -> Option<Place> {
    let json: serde_json::Value = serde_json::from_slice(bytes).ok()?;
    find(json.get("time_zone")?.as_str()?.trim())
}
fn detect() -> Option<Place> {
    let agent = format!("Nidara/{}", include_str!("../../../VERSION").trim());
    let out = Command::new("/usr/bin/curl")
        .args([
            "--disable",
            "--fail",
            "--silent",
            "--proto",
            "=https",
            "--connect-timeout",
            "3",
            "--max-time",
            "5",
            "--max-filesize",
            "4096",
            "--user-agent",
            &agent,
            "https://geoip.kde.org/v1/calamares",
        ])
        .output()
        .ok()?;
    if out.status.success() {
        parse(&out.stdout)
    } else {
        None
    }
}
pub fn background<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> Receiver<T> {
    let (tx, rx) = mpsc::channel();
    let _ = std::thread::Builder::new().spawn(move || {
        let _ = tx.send(work());
    });
    rx
}
pub fn poll<T: Default>(slot: &mut Option<Receiver<T>>) -> Option<T> {
    let value = match slot.as_ref()?.try_recv() {
        Err(TryRecvError::Empty) => return None,
        Err(TryRecvError::Disconnected) => T::default(),
        Ok(value) => value,
    };
    *slot = None;
    Some(value)
}

#[derive(Default)]
pub struct Location {
    status: Option<Receiver<bool>>,
    next: Option<Instant>,
    lookup: Option<Receiver<Option<Place>>>,
}
impl Location {
    pub fn update(&mut self, m: &mut Model, now: Instant) -> bool {
        if m.step != Step::Region {
            *self = Self::default();
            m.online = false;
            m.detection = Detection::Idle;
            return false;
        }
        let mut changed = false;
        if let Some(full) = poll(&mut self.status) {
            changed = m.online != full;
            m.online = full;
            if !full {
                m.detection = Detection::Idle;
            }
        }
        if self.status.is_none() && self.next.is_none_or(|t| t <= now) {
            self.status = Some(background(online));
            self.next = Some(now + Duration::from_secs(5));
        }
        // Dropping the receiver invalidates a late result after navigation or a manual choice.
        if m.detection != Detection::Waiting {
            self.lookup = None;
        } else if self.lookup.is_none() {
            self.lookup = Some(background(detect));
        } else if let Some(result) = poll(&mut self.lookup) {
            m.detection = result.map_or(Detection::Failed, Detection::Suggest);
            changed = true;
        }
        changed
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn ready<T>(result: T) -> Option<Receiver<T>> {
        let (tx, rx) = mpsc::channel();
        tx.send(result).unwrap();
        Some(rx)
    }
    #[test]
    fn no_implicit_lookup_and_only_confirmed_suggestions_change_the_country() {
        let mut m = Model::sample();
        let now = Instant::now();
        m.act("region", None, now);
        m.act("detect", None, now);
        assert_eq!(m.detection, Detection::Idle);
        let mut worker = Location {
            next: Some(now + Duration::from_secs(30)),
            status: ready(true),
            lookup: None,
        };
        assert!(worker.update(&mut m, now));
        assert!(m.online && worker.lookup.is_none());
        let before = (m.region, m.zone);
        m.act("detect", None, now);
        assert_eq!(m.detection, Detection::Waiting);
        let paris = parse(br#"{"time_zone":"Europe/Paris"}"#).unwrap();
        worker.lookup = ready(Some(paris));
        assert!(worker.update(&mut m, now));
        assert_eq!(m.detection, Detection::Suggest(paris));
        assert_eq!((m.region, m.zone), before);
        m.act("accept", None, now);
        assert_eq!((m.region, m.zone), paris);
        m.act("detect", None, now);
        worker.lookup = ready(Some(before));
        m.act("choose-zone", Some(nk::Value::Index(0)), now);
        worker.update(&mut m, now);
        assert!(worker.lookup.is_none());
        assert_eq!(m.detection, Detection::Idle);
        m.act("detect", None, now);
        worker.lookup = ready(None);
        assert!(worker.update(&mut m, now));
        assert_eq!(m.detection, Detection::Failed);
        worker.status = ready(false);
        assert!(worker.update(&mut m, now));
        assert!(!m.online);
        assert_eq!((m.region, m.zone), paris);
    }
    #[test]
    fn malformed_or_unknown_results_are_ignored() {
        for raw in [
            "",
            "{}",
            "<html>",
            r#"{"time_zone":"Not/AZone"}"#,
            r#"{"time_zone":123}"#,
        ] {
            assert_eq!(parse(raw.as_bytes()), None);
        }
    }
}
