// SPDX-License-Identifier: GPL-3.0-or-later
//! The computer's clock. Without a network it is only as good as its battery, and a wrong date
//! outlives the installation, so the person can correct it. Once synchronised it is the
//! network's. The preview moves only its own idea of the time.
use super::location::{background, offline, poll};
use jiff::{SignedDuration, Timestamp, civil, tz::TimeZone};
use std::{
    process::Command,
    sync::mpsc::Receiver,
    time::{Duration, Instant},
};

/// The person may still be typing the minutes.
const SETTLE: Duration = Duration::from_secs(1);

#[derive(Default)]
pub struct Clock {
    /// What the person's correction adds to the system's time, until the system has it.
    offset: SignedDuration,
    edited: Option<Instant>,
    setting: Option<(SignedDuration, Receiver<bool>)>,
    status: Option<Receiver<bool>>,
    next: Option<Instant>,
    pub synced: bool,
    pub failed: bool,
}
fn synchronised() -> bool {
    !offline()
        && Command::new("/usr/bin/timedatectl")
            .args(["show", "--property=NTPSynchronized", "--value"])
            .output()
            .is_ok_and(|o| o.status.success() && o.stdout.trim_ascii() == b"yes")
}
impl Clock {
    pub fn now(&self) -> Timestamp {
        Timestamp::now()
            .saturating_add(self.offset)
            .unwrap_or_default()
    }
    /// A correction is on its way to the system, whatever page shows.
    pub fn busy(&self, live: bool) -> bool {
        self.setting.is_some() || live && self.edited.is_some()
    }
    /// A time ("HH:MM") or a date ("YYYY-MM-DD") chosen in a zone; the other half stays.
    pub fn choose(&mut self, text: &str, zone: &str, now: Instant) {
        let Ok(zone) = TimeZone::get(zone) else {
            return;
        };
        if self.synced {
            return;
        }
        let shown = self.now().to_zoned(zone.clone()).datetime();
        let next = if let Ok(date) = text.parse::<civil::Date>() {
            shown.with().date(date).build()
        } else if let Ok(time) = civil::Time::strptime("%H:%M", text) {
            shown.with().time(time).build()
        } else {
            return;
        };
        if let Ok(next) = next.and_then(|n| n.to_zoned(zone)) {
            self.offset = next.timestamp().duration_since(Timestamp::now());
            self.edited = Some(now);
            self.failed = false;
        }
    }
    /// `asking` while its page shows. True when what the page says of it changed.
    pub fn update(&mut self, live: bool, asking: bool, now: Instant) -> bool {
        let before = (self.synced, self.failed);
        if let Some(synced) = poll(&mut self.status) {
            self.synced = synced;
            if synced {
                self.offset = SignedDuration::ZERO;
                self.edited = None;
            }
        }
        if asking && self.status.is_none() && self.next.is_none_or(|t| t <= now) {
            self.status = Some(background(synchronised));
            self.next = Some(now + Duration::from_secs(5));
        }
        if let Some((applied, answer)) = self.setting.take() {
            let mut answer = Some(answer);
            match poll(&mut answer) {
                // A correction made meanwhile is still to come, over the clock as it now is.
                Some(true) => self.offset -= applied,
                Some(false) => {
                    self.failed = true;
                    if self.edited.is_none() {
                        self.offset = SignedDuration::ZERO;
                    }
                }
                None => self.setting = answer.map(|a| (applied, a)),
            }
        }
        if live
            && self.setting.is_none()
            && self
                .edited
                .is_some_and(|t| now.saturating_duration_since(t) >= SETTLE)
        {
            self.edited = None;
            let to = self.now();
            self.setting = Some((self.offset, background(move || super::backend::clock(to))));
        }
        before != (self.synced, self.failed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_correction_keeps_the_other_half_and_gives_way_to_the_network() {
        let mut c = Clock::default();
        let now = Instant::now();
        let shown = |c: &Clock| c.now().in_tz("Asia/Tokyo").unwrap().datetime();
        c.choose("2031-02-03", "Asia/Tokyo", now);
        c.choose("07:05", "Asia/Tokyo", now);
        let at = shown(&c);
        assert_eq!(at.date(), civil::date(2031, 2, 3));
        assert_eq!((at.hour(), at.minute()), (7, 5));
        for nothing in ["", "25:00", "2031-02-30"] {
            c.choose(nothing, "Asia/Tokyo", now);
        }
        assert_eq!(shown(&c).date(), at.date());
        // The preview never touches the system's clock.
        c.update(false, false, now + SETTLE * 2);
        assert!(c.setting.is_none());
        let (tx, rx) = std::sync::mpsc::channel();
        tx.send(true).unwrap();
        c.status = Some(rx);
        assert!(c.update(false, false, now));
        assert!(c.synced && c.offset.is_zero());
        c.choose("07:05", "Asia/Tokyo", now);
        assert!(c.offset.is_zero());
    }
    #[test]
    fn a_correction_leaves_when_the_system_takes_it_or_refuses() {
        for (taken, failed) in [(true, false), (false, true)] {
            let mut c = Clock::default();
            c.choose("2031-02-03", "UTC", Instant::now());
            c.edited = None;
            let (tx, rx) = std::sync::mpsc::channel();
            c.setting = Some((c.offset, rx));
            assert!(!c.update(true, false, Instant::now()));
            assert!(!c.offset.is_zero());
            tx.send(taken).unwrap();
            c.update(true, false, Instant::now());
            assert!(c.offset.is_zero());
            assert_eq!(c.failed, failed);
        }
    }
}
