// SPDX-License-Identifier: GPL-3.0-or-later
//! The momentary indicator (#1106): what a hardware key just changed (the volume, a screen's
//! brightness, the keyboard's light, the microphone, game mode), on a capsule under the middle
//! of the bar for a moment. Not a notification: it leaves by itself, it is in no history, and
//! it takes no pointer and no key. The key's helper changes the thing and reports the value it
//! reads back (`ShowOSD`); the hub picks the bar of the output in use, whose clock takes it
//! away. Never over the lock screen.
use crate::popup::Look;
use crate::status::Volume;
use nk::prelude::*;
use nk_render::{Canvas, Color};
use nk_wayland::{Group, StateRegion};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Its view's state regions, clear of the other panels'.
pub const REGIONS: u32 = 600_000;
/// How long it stays after the last change.
pub const HOLD: Duration = Duration::from_millis(1500);
/// From the panel to the output's sides, at least.
const MARGIN: f64 = 48.;
/// How long a level's bar is.
const LEVEL: f64 = 160.;

/// What it can say. The names are `ShowOSD`'s, and its capabilities'.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Volume,
    Brightness,
    KeyboardLight,
    Microphone,
    GameMode,
}

impl Kind {
    pub fn named(name: &str) -> Option<Self> {
        Some(match name {
            "volume" => Self::Volume,
            "brightness" => Self::Brightness,
            "keyboard-light" => Self::KeyboardLight,
            "microphone" => Self::Microphone,
            "game-mode" => Self::GameMode,
            _ => return None,
        })
    }
}

/// One change to show.
#[derive(Clone, Debug, PartialEq)]
pub struct Change {
    pub kind: Kind,
    /// 0..=1. Game mode is on above 0.
    pub value: f64,
    pub muted: bool,
}

/// It, on an output, since when.
#[derive(Clone, Debug, PartialEq)]
pub struct Indicator {
    pub change: Change,
    pub output: String,
    pub at: Instant,
}

impl Change {
    fn icon(&self) -> &'static str {
        match self.kind {
            Kind::Volume => crate::status::volume_icon(Volume {
                level: self.value,
                muted: self.muted,
            }),
            Kind::Brightness if self.value < 0.5 => "nd-display-brightness-low",
            Kind::Brightness => "nd-display-brightness",
            Kind::KeyboardLight => "nd-input-keyboard",
            Kind::Microphone => "nd-audio-input-microphone",
            Kind::GameMode => "nd-input-gaming",
        }
    }
    /// The words of a change that is on or off; None: a level.
    fn words(&self) -> Option<String> {
        let key = match (self.kind, self.muted, self.value > 0.) {
            (Kind::Microphone, true, _) => "shell.indicator.microphone-off",
            (Kind::Microphone, false, _) => "shell.indicator.microphone-on",
            (Kind::GameMode, _, true) => "shell.indicator.game-mode-on",
            (Kind::GameMode, _, false) => "shell.indicator.game-mode-off",
            _ => return None,
        };
        Some(crate::i18n::text(key))
    }
    fn tree(&self, icon: f64) -> nk::Node {
        let mut row = vec![nk::Image::new("indicator/icon", self.icon(), icon).into()];
        match self.words() {
            Some(words) => row.push(nk::Label::new("indicator/words", words).into()),
            None => {
                // Muted, it says the silence, not the level the sound comes back to.
                let share = if self.muted { 0. } else { self.value };
                let percent = |v: f64| format!("{:.0}%", v * 100.);
                row.push(
                    nk::LevelBar::new("indicator/level", share)
                        .width(LEVEL)
                        .into(),
                );
                row.push(
                    nk::Label::new("indicator/value", percent(share))
                        .room(vec![percent(1.)])
                        .into(),
                );
            }
        }
        nk::Frame::new(
            "indicator",
            nk::Corner::Pill,
            nk::Row::new("indicator/content", row)
                .align(nk::Align::Center)
                .gap(nk::Space::S3)
                .padding(nk::Padding::symmetric(nk::Space::S3, nk::Space::S4)),
        )
        .glass()
        .into()
    }
}

/// The bar's side of it.
#[derive(Default)]
pub struct Panel {
    now: Option<Arc<Indicator>>,
    appearance: Option<nk_platform::portal::Appearance>,
    glyphs: Option<nk::Glyphs>,
}

impl Panel {
    /// How long the one the hub says has left.
    pub fn left(now: Option<&Arc<Indicator>>) -> Option<Duration> {
        HOLD.checked_sub(now?.at.elapsed()).filter(|d| !d.is_zero())
    }
    /// What the hub says now: true when there is something new to draw. One that is over is
    /// kept, for the bar to draw while it fades.
    pub fn follow(&mut self, now: Option<&Arc<Indicator>>) -> bool {
        if Self::left(now).is_none() || self.now.as_ref() == now {
            return false;
        }
        self.now = now.cloned();
        true
    }
    pub fn clear(&mut self) {
        self.now = None;
    }
    pub fn any(&self) -> bool {
        self.now.is_some()
    }

    /// Laid out centred on `at`, its top edge there.
    pub fn lay(
        &mut self,
        view: &mut nk::shell::HostView,
        look: &mut Look,
        at: (f64, f64),
        width: f64,
        scale: f64,
    ) {
        if self.appearance.as_ref() != Some(&look.appearance) || view.tokens().is_none() {
            self.appearance = Some(look.appearance.clone());
            let types = nk::TypeScale::load(&look.exports, &look.appearance);
            let tokens = crate::nc_view::tokens(&look.exports, &look.appearance);
            match (tokens, types) {
                (Ok(t), Ok(ty)) => view.set_style(t, ty, look.appearance.reduced_motion),
                (Err(e), _) | (_, Err(e)) => {
                    eprintln!("nidara-shell: the indicator has no style: {e}");
                    view.clear_style();
                }
            }
        }
        if let Some(now) = &self.now {
            let tree = now.change.tree(crate::barmodel::ICON);
            let room = (MARGIN, width - MARGIN);
            view.show_under(&tree, at, room, scale, &mut look.text);
        }
    }

    pub fn paint(
        &mut self,
        view: &mut nk::shell::HostView,
        c: &mut Canvas,
        fallback: Option<Color>,
    ) -> Result<(), String> {
        if self.glyphs.is_none() {
            let icons = nk_icons::Icons::new("", &[], &crate::paths::icon_reference());
            self.glyphs = Some(nk::Glyphs::new(icons.map_err(|e| e.to_string())?));
        }
        match &mut self.glyphs {
            Some(glyphs) => view.paint_with_glyphs(c, glyphs, fallback.is_none()),
            None => Ok(()),
        }
    }

    /// Its glass, a `controlCenter` piece.
    pub fn glass(
        &self,
        view: &nk::shell::HostView,
        tokens: &serde_json::Value,
        reduce_transparency: bool,
    ) -> Option<(Vec<Group>, Vec<StateRegion>)> {
        let pane = view.first_pane()?;
        let m = crate::material::piece(tokens, "controlCenter", true, reduce_transparency, pane)?;
        Some(view.glass(m.tone, m.shadow))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn change(kind: Kind, value: f64, muted: bool) -> Change {
        Change { kind, value, muted }
    }

    #[test]
    fn muted_it_says_the_silence() {
        let tree = format!("{:?}", change(Kind::Volume, 0.6, true).tree(16.));
        assert!(tree.contains("\"0%\"") && tree.contains("nd-audio-volume-muted"));
        let tree = format!("{:?}", change(Kind::Volume, 0.6, false).tree(16.));
        assert!(tree.contains("\"60%\"") && tree.contains("nd-audio-volume-medium"));
    }

    #[test]
    fn what_is_on_or_off_says_it_in_words() {
        assert!(change(Kind::Brightness, 0., false).words().is_none());
        for kind in [Kind::Microphone, Kind::GameMode] {
            let on = change(kind, 1., false).words();
            assert!(on.is_some() && on != change(kind, 0., true).words());
        }
    }

    #[test]
    fn it_is_over_after_a_moment_and_a_new_change_starts_it_again() {
        let mut panel = Panel::default();
        let at = |at| {
            Some(Arc::new(Indicator {
                change: change(Kind::Volume, 0.5, false),
                output: "DP-1".into(),
                at,
            }))
        };
        let old = at(Instant::now() - HOLD);
        assert!(!panel.follow(old.as_ref()) && Panel::left(old.as_ref()).is_none());
        let new = at(Instant::now());
        assert!(panel.follow(new.as_ref()) && !panel.follow(new.as_ref()));
        assert!(Panel::left(new.as_ref()).is_some() && panel.any());
    }
}
