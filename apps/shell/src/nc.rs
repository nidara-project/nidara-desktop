// SPDX-License-Identifier: GPL-3.0-or-later
//! What the notification centre keeps besides its view (`nc_view.rs`): the month its calendar
//! shows, the targets that change it or dismiss in bulk, and how a group and an age are named.
use crate::notifications::Banner;
use nk::calendar::{Date, Weekday};
use std::sync::OnceLock;

/// The centre's panel in the bar's semantic tree; its controls' ids follow it.
pub const PANEL: u64 = 1 << 54;
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Target {
    Month(Date),
    ClearAll,
    ClearGroup(String),
}
/// The month the calendar shows, by a day of it.
pub struct Month(pub Date);
impl Default for Month {
    fn default() -> Self {
        Self(nk::calendar::today())
    }
}
pub fn group(b: &Banner) -> String {
    let key = b.notice.hint("desktop-entry");
    if key.is_empty() {
        b.notice.app_name.clone()
    } else {
        key.into()
    }
}
pub fn age(time: u64, now: u64) -> String {
    let seconds = now.saturating_sub(time);
    match seconds {
        0..60 => crate::i18n::text("shell.nc.age.now"),
        60..3600 => crate::i18n::format(
            "shell.nc.age.minutes",
            &[("count", &(seconds / 60).to_string())],
        ),
        3600..86400 => crate::i18n::format(
            "shell.nc.age.hours",
            &[("count", &(seconds / 3600).to_string())],
        ),
        _ => crate::i18n::format(
            "shell.nc.age.days",
            &[("count", &(seconds / 86400).to_string())],
        ),
    }
}
fn parse_week_start(text: &str) -> Option<usize> {
    let mut values = text.split_whitespace();
    let first: i32 = values.next()?.parse().ok()?;
    let reference: i32 = values.next()?.parse().ok()?;
    if !(1..=7).contains(&first) {
        return None;
    }
    let base = glib::DateTime::from_local(
        reference / 10000,
        reference / 100 % 100,
        reference % 100,
        0,
        0,
        0.,
    )
    .ok()?
    .day_of_week();
    Some(((base + first - 2) % 7 + 1) as usize)
}
fn week_start() -> usize {
    static FIRST: OnceLock<usize> = OnceLock::new();
    // glibc's locale tool exposes both the reference date and relative first
    // weekday. Read once, not on paint; no extra library dependency or FFI.
    *FIRST.get_or_init(|| {
        std::process::Command::new("locale")
            .args(["first_weekday", "week-1stday"])
            .output()
            .ok()
            .filter(|r| r.status.success())
            .and_then(|r| parse_week_start(&String::from_utf8_lossy(&r.stdout)))
            .unwrap_or(1)
    })
}
/// A date in the session's language, as `strftime` writes it.
fn written(d: Date, format: &str) -> String {
    glib::DateTime::from_local(d.year().into(), d.month().into(), d.day().into(), 0, 0, 0.)
        .and_then(|d| d.format(format))
        .map(|s| s.to_string())
        .unwrap_or_default()
}
pub(crate) fn month_name(d: Date) -> String {
    written(d, "%B %Y")
}
pub(crate) fn weekday_labels() -> [String; 7] {
    // The first of January of 2024 was a Monday.
    std::array::from_fn(|i| {
        let day = (week_start() - 1 + i) % 7;
        written(Date::constant(2024, 1, day as i8 + 1), "%a")
    })
}
/// The day a week starts on, where the person is.
pub(crate) fn first_weekday() -> Weekday {
    Weekday::from_monday_one_offset(week_start() as i8).unwrap_or(Weekday::Monday)
}
impl Month {
    /// Moves the month; a bulk dismissal is returned for the hub (None: every group).
    pub fn change(&mut self, target: &Target) -> Option<Option<String>> {
        match target {
            Target::Month(day) => self.0 = *day,
            Target::ClearAll => return Some(None),
            Target::ClearGroup(key) => return Some(Some(key.clone())),
        }
        None
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_locale_s_first_weekday_and_relative_minutes() {
        assert_eq!(parse_week_start("1\n19971130\n"), Some(7));
        assert_eq!(parse_week_start("2\n19971130\n"), Some(1));
        assert_eq!(parse_week_start("1\n19971201\n"), Some(1));
        assert_eq!(parse_week_start("8\n19971130\n"), None);
        assert_eq!(age(100, 159), "now");
        assert_eq!(age(100, 160), "1 min");
        assert_eq!(age(500, 100), "now");
    }
    #[test]
    fn the_month_changes_here_and_clears_go_to_the_hub() {
        let mut m = Month(Date::constant(2026, 12, 24));
        let next = Date::constant(2027, 1, 24);
        assert_eq!(m.change(&Target::Month(next)), None);
        assert_eq!(m.0, next);
        assert_eq!(m.change(&Target::ClearAll), Some(None));
        assert_eq!(
            m.change(&Target::ClearGroup("mail".into())),
            Some(Some("mail".into()))
        );
    }
}
