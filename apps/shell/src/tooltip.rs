// SPDX-License-Identifier: GPL-3.0-or-later
//! The dock's tooltip (DOCK.md §6): the Kit's (`nk::shell::Tooltip`, VIEW.md §27), pointing: an
//! item's name on a glass bubble with a pointer at it, which says which of the row's alike
//! icons it names, after the pointer rests on it; moving to the next item
//! while one shows, or just after, names it at once. It never takes the pointer, the keyboard
//! or a click, and it gives way to a menu or the chooser (one popup at a time). What it looks
//! like and when it shows are the Kit's tokens (`toolkit/tokens/tooltip.json`); this file only
//! remembers which item it names.
use crate::popup::Look;
use nk_wayland::{PopupEvent, PopupId, PopupSide, Surface};
use std::time::{Duration, Instant};

pub struct Tooltip {
    tip: nk::shell::Tooltip,
    pub id: PopupId,
    /// The item it names, by key.
    pub anchor: String,
}

impl Tooltip {
    pub fn open(
        w: &mut Surface,
        look: &mut Look,
        text: &str,
        anchor: String,
        rect: [i32; 4],
        side: PopupSide,
    ) -> Result<Self, String> {
        let tip = nk::shell::Tooltip::open(w, &look.window, &mut look.text, text, rect, side, true)
            .map_err(|e| e.to_string())?;
        Ok(Self {
            id: tip.id(),
            tip,
            anchor,
        })
    }

    pub fn follow(
        &mut self,
        w: &mut Surface,
        rect: [i32; 4],
        side: PopupSide,
    ) -> Result<(), String> {
        self.tip.follow(w, rect, side).map_err(|e| e.to_string())
    }

    pub fn close(self, w: &mut Surface) {
        self.tip.close(w);
    }

    /// False once the compositor dismissed it.
    pub fn event(&mut self, event: PopupEvent) -> bool {
        self.tip.event(event)
    }

    pub fn sync(&mut self, w: &mut Surface, look: &Look) -> Result<(), String> {
        self.tip.sync(w, &look.window).map_err(|e| e.to_string())
    }
}

/// Where the pointer rests and whether its tooltip may show (`nk::shell::TooltipTiming`), with the
/// Kit's timing once the dock has its look; until then none is due.
#[derive(Default)]
pub struct Hover {
    timing: nk::shell::TooltipTiming<String>,
    style: Option<nk::shell::TooltipStyle>,
}

impl Hover {
    /// The Kit's timing, from the dock's look.
    pub fn set_style(&mut self, style: nk::shell::TooltipStyle) {
        self.style = Some(style);
    }
    /// The pointer is over `key` (None: over no item). True when it changed item.
    pub fn over(&mut self, key: Option<&str>, now: Instant) -> bool {
        self.timing.over(key.map(str::to_string).as_ref(), now)
    }
    /// A press: no tooltip on this item any more, and none warm.
    pub fn press(&mut self) {
        self.timing.press();
    }
    pub fn shown(&mut self) {
        self.timing.shown();
    }
    /// The one showing closed: the next item's shows at once for a while.
    pub fn hidden(&mut self, now: Instant) {
        if let Some(style) = &self.style {
            self.timing.hidden(now, style);
        }
    }
    /// The item whose tooltip is due now, if any.
    pub fn due(&self, now: Instant) -> Option<&str> {
        self.timing
            .due(now, self.style.as_ref()?)
            .map(String::as_str)
    }
    /// How long until `due` may say yes, while it is waiting.
    pub fn wait(&self, now: Instant) -> Option<Duration> {
        self.timing.wait(now, self.style.as_ref()?)
    }
}
