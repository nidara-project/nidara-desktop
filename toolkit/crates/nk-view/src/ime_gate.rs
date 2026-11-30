// SPDX-License-Identifier: LGPL-3.0-or-later
//! Opt-in observation at the AppWindow IME event and cursor boundaries.

pub struct Snapshot<'a> {
    pub text: &'a str,
    pub display: &'a str,
    pub preedit: &'a str,
    pub rect: [i32; 4],
}

pub trait Observer {
    /// Return whether the window should dispatch this event.
    fn dispatch(&mut self, event: &mut nk_wayland::Event, composing: bool) -> bool;

    /// Observe the focused editor and return the rectangle to send to Wayland.
    fn cursor(&mut self, snapshot: Snapshot<'_>) -> Result<[i32; 4], String>;
}
