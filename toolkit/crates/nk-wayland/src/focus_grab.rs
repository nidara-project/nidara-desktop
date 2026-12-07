// SPDX-License-Identifier: LGPL-3.0-or-later
//! The focus grab (hyprland-focus-grab-v1, which Hyalo implements): while a surface holds
//! one, the keyboard comes to it, and a press anywhere outside it ends the grab, gives the
//! keyboard back to whoever had it, and reaches what is under it. The host holds it while
//! a panel is open, so a panel closes on an outside click without covering the screen
//! with input (VIEW.md, "The focus grab: the host holds it").
use crate::protocol::focus_grab::{hyprland_focus_grab_manager_v1, hyprland_focus_grab_v1};
use crate::{Event, Surface};
use wayland_client::{Connection, Dispatch, QueueHandle, delegate_noop};

pub(crate) use hyprland_focus_grab_manager_v1::HyprlandFocusGrabManagerV1 as Manager;

#[derive(Default)]
pub(crate) struct FocusGrab {
    pub(crate) manager: Option<Manager>,
    grab: Option<hyprland_focus_grab_v1::HyprlandFocusGrabV1>,
}
impl FocusGrab {
    pub(crate) fn destroy(&mut self) {
        if let Some(grab) = self.grab.take() {
            grab.destroy();
        }
        if let Some(manager) = self.manager.take() {
            manager.destroy();
        }
    }
}

impl Surface {
    /// Hold the focus grab on this surface (`true`) or let it go (`false`). Holding it
    /// again while held changes nothing. Returns whether the surface holds it now: false
    /// when the compositor has no focus grab, or there is no surface yet. A grab the
    /// compositor ends (a press outside) arrives as `Event::FocusGrabCleared`, after which
    /// this surface no longer holds it.
    pub fn set_focus_grab(&mut self, on: bool) -> bool {
        if !on {
            if let Some(grab) = self.focus_grab.grab.take() {
                grab.destroy();
            }
            return false;
        }
        if self.focus_grab.grab.is_some() {
            return true;
        }
        let (Some(manager), Some(surface)) = (&self.focus_grab.manager, &self.surface) else {
            return false;
        };
        let grab = manager.create_grab(&self.qh, ());
        grab.add_surface(surface);
        grab.commit();
        self.focus_grab.grab = Some(grab);
        true
    }

    /// Whether this surface holds the focus grab now.
    pub fn holds_focus_grab(&self) -> bool {
        self.focus_grab.grab.is_some()
    }
}

impl Dispatch<hyprland_focus_grab_v1::HyprlandFocusGrabV1, ()> for Surface {
    fn event(
        w: &mut Self,
        grab: &hyprland_focus_grab_v1::HyprlandFocusGrabV1,
        // `cleared` is the interface's one event.
        _: hyprland_focus_grab_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        // Only the grab held now is news; one let go of a moment ago is not.
        if w.focus_grab.grab.as_ref() == Some(grab) {
            w.focus_grab.grab = None;
            grab.destroy();
            w.events.push(Event::FocusGrabCleared);
        }
    }
}
delegate_noop!(Surface: ignore Manager);
