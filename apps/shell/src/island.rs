// SPDX-License-Identifier: GPL-3.0-or-later
//! The bar's island: which of the things going on its capsule shows, and which wait beside it
//! as chips (#966). Pure: `bar.rs` tells it what is going on and `bar_row.rs` draws it.
//!
//! The desktops' dots are always there; what plays takes the capsule from them, unless the
//! window in use already shows it. A chip pressed changes places with the capsule, and stays
//! there while it has something to say.
use crate::model::{App, Window};
use std::time::{Duration, Instant};

/// A short pause (the next track) does not take the music away.
pub const GRACE: Duration = Duration::from_secs(12);

/// What the island can show, the least pressing first.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Activity {
    /// The desktops' dots.
    #[default]
    Desktops,
    /// What plays.
    Media,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Shown {
    pub front: Activity,
    /// The others with something to say, the most pressing first.
    pub chips: Vec<Activity>,
}

/// What is going on with the player chosen.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Playing {
    /// There is a track, playing or paused.
    pub track: bool,
    pub playing: bool,
    /// The window in use shows it.
    pub in_front: bool,
    /// Its panel is open under the island.
    pub panel: bool,
}

#[derive(Debug, Default)]
pub struct Island {
    now: Playing,
    /// Since when a track that played is paused.
    paused: Option<Instant>,
    /// Chosen by the person, by its chip.
    pinned: Option<Activity>,
}

impl Island {
    pub fn follow(&mut self, next: Playing, now: Instant) {
        let was = self.here(now);
        if next.playing || !next.track {
            self.paused = None;
        } else if self.now.playing {
            self.paused = Some(now);
        }
        self.now = next;
        let here = self.here(now);
        // What starts is news: it takes the capsule from what was chosen before.
        if here && !was || !here && self.pinned == Some(Activity::Media) {
            self.pinned = None;
        }
    }

    /// The music has something to say: it plays, it did a moment ago, or its panel is open.
    fn here(&self, now: Instant) -> bool {
        let p = self.now;
        p.track && (p.playing || p.panel || self.paused.is_some_and(|at| now < at + GRACE))
    }

    pub fn shown(&self, now: Instant) -> Shown {
        if !self.here(now) {
            return Shown::default();
        }
        let pressing = if self.now.in_front && !self.now.panel {
            Activity::Desktops
        } else {
            Activity::Media
        };
        let front = self.pinned.unwrap_or(pressing);
        let chips = [Activity::Media, Activity::Desktops]
            .into_iter()
            .filter(|a| *a != front)
            .collect();
        Shown { front, chips }
    }

    /// Its chip was pressed.
    pub fn pick(&mut self, a: Activity) {
        self.pinned = Some(a);
    }
}

/// Who plays what.
#[derive(Clone, Copy, Debug, Default)]
pub struct Track<'a> {
    /// The player's desktop entry, without `.desktop`, and the name it gives itself.
    pub entry: &'a str,
    pub player: &'a str,
    pub title: &'a str,
    pub artist: &'a str,
}

/// Whether the window in use already shows what plays: the player's own window, or, for what
/// opens web pages, the page that plays and not another tab.
pub fn in_front<'w>(
    apps: &[App],
    mut windows: impl Iterator<Item = &'w Window>,
    t: Track<'_>,
) -> bool {
    let Some(w) = windows.find(|w| w.focused && !w.minimized) else {
        return false;
    };
    let lower = |s: &str| s.trim().to_lowercase();
    let title = lower(&w.title);
    let says = |s: &str, least: usize| {
        let s = lower(s);
        s.chars().count() >= least && title.contains(&s)
    };
    let app = crate::model::resolved_app(apps, w).map(|n| &apps[n]);
    let entry = lower(t.entry.trim_end_matches(".desktop"));
    let ids = [w.app_id.as_str(), w.desktop_id.trim_end_matches(".desktop")];
    let own = !entry.is_empty() && ids.iter().any(|id| lower(id) == entry)
        || !t.player.is_empty() && app.is_some_and(|a| lower(&a.name) == lower(t.player));
    if !own {
        // A page kept as an app is a window of its own: it says the track whole.
        return says(t.title, 4);
    }
    let pages = app.is_some_and(|a| a.mime_types.iter().any(|m| m == "x-scheme-handler/https"));
    !pages || says(t.title, 1) || says(t.artist, 3)
}

#[cfg(test)]
mod tests {
    use super::*;
    use Activity::*;

    const ON: Playing = Playing {
        track: true,
        playing: true,
        in_front: false,
        panel: false,
    };

    fn shown(front: Activity, chips: &[Activity]) -> Shown {
        Shown {
            front,
            chips: chips.to_vec(),
        }
    }

    #[test]
    fn music_takes_the_capsule_and_a_short_pause_keeps_it() {
        let t = Instant::now();
        let mut i = Island::default();
        assert_eq!(i.shown(t), shown(Desktops, &[]));
        i.follow(ON, t);
        assert_eq!(i.shown(t), shown(Media, &[Desktops]));
        i.follow(
            Playing {
                playing: false,
                ..ON
            },
            t,
        );
        assert_eq!(i.shown(t + GRACE / 2).front, Media);
        assert_eq!(i.shown(t + GRACE), shown(Desktops, &[]));
        // The player gone: at once.
        i.follow(ON, t);
        i.follow(Playing::default(), t);
        assert_eq!(i.shown(t), shown(Desktops, &[]));
    }

    #[test]
    fn a_track_that_was_paused_all_along_says_nothing() {
        let t = Instant::now();
        let mut i = Island::default();
        i.follow(
            Playing {
                playing: false,
                ..ON
            },
            t,
        );
        assert_eq!(i.shown(t), shown(Desktops, &[]));
    }

    #[test]
    fn a_player_in_front_waits_as_a_chip() {
        let t = Instant::now();
        let mut i = Island::default();
        let front = Playing {
            in_front: true,
            ..ON
        };
        i.follow(front, t);
        assert_eq!(i.shown(t), shown(Desktops, &[Media]));
        i.follow(
            Playing {
                panel: true,
                ..front
            },
            t,
        );
        assert_eq!(i.shown(t).front, Media, "its panel hangs from it");
    }

    #[test]
    fn a_chosen_chip_stays_until_the_music_is_news_again() {
        let t = Instant::now();
        let mut i = Island::default();
        i.follow(ON, t);
        i.pick(Desktops);
        assert_eq!(i.shown(t), shown(Desktops, &[Media]));
        // Another window, the next track: still what was chosen.
        i.follow(
            Playing {
                in_front: true,
                ..ON
            },
            t,
        );
        i.follow(ON, t);
        assert_eq!(i.shown(t).front, Desktops);
        i.follow(Playing::default(), t);
        i.follow(ON, t);
        assert_eq!(i.shown(t).front, Media);
    }

    #[test]
    fn a_window_shows_the_track_when_it_is_the_player_or_its_page() {
        let app = |id: &str, name: &str, web: bool| App {
            id: format!("{id}.desktop"),
            name: name.into(),
            mime_types: web
                .then(|| "x-scheme-handler/https".to_owned())
                .into_iter()
                .collect(),
            ..Default::default()
        };
        let apps = [
            app("browser", "Browser", true),
            app("player", "Player", false),
        ];
        let window = |id: &str, title: &str| Window {
            app_id: id.into(),
            desktop_id: format!("{id}.desktop"),
            title: title.into(),
            focused: true,
            ..Default::default()
        };
        let sees = |w: Window, entry: &str| {
            let t = Track {
                entry,
                player: "",
                title: "Clair de lune",
                artist: "Debussy",
            };
            in_front(&apps, [w].iter(), t)
        };
        assert!(sees(window("player", "Library"), "player"));
        assert!(!sees(window("player", "Library"), "browser"));
        assert!(!sees(window("browser", "News"), "browser"), "another tab");
        assert!(sees(window("browser", "Clair de Lune - Videos"), "browser"));
        // A page kept as an app, played by the browser.
        assert!(sees(window("page", "Clair de lune"), "browser"));
        let away = Window {
            focused: false,
            ..window("player", "")
        };
        assert!(!sees(away, "player"));
    }
}
