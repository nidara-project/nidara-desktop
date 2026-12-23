//! Switching applications and windows from the keyboard (#669): Alt+Tab and the key above Tab.
//!
//! Hyalo has the keyboard, so it owns the gesture: it starts with the binding, goes on while
//! the binding's modifiers are held and ends when they are let go. What there is to choose,
//! which one is chosen and how it is shown are the shell's, which knows which windows are one
//! application: it hears each step on the event stream (`Event::Switcher`) and answers the last
//! with `focus-window`. With nobody on the stream, the binding goes to the next window as
//! `cycle` does.
//!
//! While it lasts no client has the keyboard: an app that saw Alt go down and come up with
//! nothing in between opens its menu bar. Whatever would take the keyboard meanwhile gets it at
//! the end (`set_keyboard_focus`).

use nidara_hyalo_ipc::{Event, SwitchStep};
use smithay::{
    input::keyboard::{Keysym, keysyms},
    reexports::wayland_server::protocol::wl_surface::WlSurface,
    utils::SERIAL_COUNTER,
};

use crate::{Hyalo, binds::Mods, ipc::server::broadcast};

/// What the binding asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Switch {
    /// The windows of the current application, instead of the applications.
    pub windows: bool,
    pub forward: bool,
}

impl Switch {
    fn step(self) -> SwitchStep {
        match (self.windows, self.forward) {
            (false, true) => SwitchStep::NextApp,
            (false, false) => SwitchStep::PreviousApp,
            (true, true) => SwitchStep::NextWindow,
            (true, false) => SwitchStep::PreviousWindow,
        }
    }
}

/// A switch under way.
#[derive(Debug)]
pub struct Switching {
    /// Held since the binding, Shift aside: it only turns the direction.
    mods: Mods,
    /// Who has the keyboard when it ends.
    pub resume: Option<WlSurface>,
}

/// What a key does while a switch is under way, when no switching binding has it.
pub fn key_step(sym: Keysym) -> Option<SwitchStep> {
    Some(match sym.raw() {
        keysyms::KEY_Right | keysyms::KEY_Down => SwitchStep::Next,
        keysyms::KEY_Left | keysyms::KEY_Up => SwitchStep::Previous,
        keysyms::KEY_Return | keysyms::KEY_KP_Enter => SwitchStep::Accept,
        keysyms::KEY_Escape => SwitchStep::Cancel,
        _ => return None,
    })
}

/// Whether all of `held` are still down.
fn still_held(held: Mods, now: Mods) -> bool {
    (!held.logo || now.logo) && (!held.ctrl || now.ctrl) && (!held.alt || now.alt)
}

impl Hyalo {
    pub fn switching(&self) -> bool {
        self.keys.switching.is_some()
    }

    /// The binding, or a client's `switch-apps`: a step, and the whole switch at once when no
    /// modifier is held to end it with.
    pub fn switch(&mut self, switch: Switch, bound: bool) -> Result<(), String> {
        if self.lock.is_locked() {
            return Err("nothing to switch to while locked".into());
        }
        if !self.ipc.has_subscribers() {
            self.cycle(switch.forward);
            return Ok(());
        }
        if self.keys.switching.is_none() && bound {
            let keyboard = self.seat.get_keyboard().unwrap();
            let mods = Mods { shift: false, ..Mods::from(&keyboard.modifier_state()) };
            if mods != Mods::default() {
                let resume = keyboard.current_focus().and_then(|f| f.surface());
                self.set_keyboard_focus(None, SERIAL_COUNTER.next_serial());
                self.keys.switching = Some(Switching { mods, resume });
            }
        }
        broadcast(self, &Event::Switcher { step: switch.step() });
        if self.keys.switching.is_none() {
            broadcast(self, &Event::Switcher { step: SwitchStep::Accept });
        }
        Ok(())
    }

    /// A key while a switch is under way.
    pub fn switch_key(&mut self, step: SwitchStep) {
        match step {
            SwitchStep::Accept | SwitchStep::Cancel => self.end_switch(step),
            step => broadcast(self, &Event::Switcher { step }),
        }
    }

    /// Ends it when its modifiers were let go.
    pub fn switch_released(&mut self) {
        let Some(s) = &self.keys.switching else { return };
        let now = Mods::from(&self.seat.get_keyboard().unwrap().modifier_state());
        if !still_held(s.mods, now) {
            self.end_switch(SwitchStep::Accept);
        }
    }

    /// Locking ends it with nothing chosen (`Cancel`).
    pub fn end_switch(&mut self, step: SwitchStep) {
        let Some(s) = self.keys.switching.take() else { return };
        let resume = s.resume.filter(|s| smithay::utils::IsAlive::alive(s));
        self.set_keyboard_focus(resume, SERIAL_COUNTER.next_serial());
        broadcast(self, &Event::Switcher { step });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_lasts_while_its_modifiers_do_and_shift_only_turns_it() {
        let alt = Mods { alt: true, ..Default::default() };
        assert!(still_held(alt, alt));
        assert!(still_held(alt, Mods { shift: true, ..alt }));
        assert!(!still_held(alt, Mods { shift: true, ..Default::default() }));
        let both = Mods { logo: true, ..alt };
        assert!(!still_held(both, alt), "one of them let go");
    }

    #[test]
    fn its_keys() {
        assert_eq!(key_step(Keysym::Escape), Some(SwitchStep::Cancel));
        assert_eq!(key_step(Keysym::Left), Some(SwitchStep::Previous));
        assert_eq!(key_step(Keysym::Return), Some(SwitchStep::Accept));
        assert_eq!(key_step(Keysym::q), None);
    }
}
