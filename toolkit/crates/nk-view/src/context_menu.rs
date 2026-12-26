// SPDX-License-Identifier: LGPL-3.0-or-later
//! The menu a window opens where the secondary button went down, or for the control with the
//! keyboard (the Menu key, Shift+F10). The window finds what it is about and lets a list choose
//! it; the app says what the menu holds; the window owns the popup and its reader subtree.
use super::*;
use crate::{
    Held, MenuOutcome, MenuPlacement, PopupMenu,
    menu::{Item, Model, Snapshot},
};
use nk_wayland::PopupSide;

/// The primary button of a pointer, and the secondary.
pub(super) const PRIMARY: u32 = 0x110;
pub(super) const SECONDARY: u32 = 0x111;
/// The one heading of the menu's model.
const HEADING: &str = "context";

/// A menu asked for, until the app says what is in it.
struct Asked {
    on: Key,
    view: ViewId,
    at: [i32; 4],
    keys: bool,
    serial: Option<u32>,
}

#[derive(Default)]
pub(super) struct ContextState {
    asked: Option<Asked>,
    /// Said, and opened with the next commit.
    wanted: Option<(Asked, Snapshot)>,
    open: Option<Snapshot>,
    /// The open one holds the keyboard.
    grabbed: bool,
    close: bool,
    next_id: u64,
}

/// Whether `key` asks for the menu of what has the keyboard.
fn asks(key: &nk_wayland::Key) -> bool {
    let plain = !key.ctrl && !key.alt;
    plain && (key.sym == 0xff67 || (key.shift && key.sym == 0xffc7))
}

impl Window {
    /// What a context menu has been asked for on, once: the key of the innermost control there
    /// (a list's, for its rows), or an empty one on the page where there is none. Answer with
    /// `show_context_menu`; not answered, no menu opens.
    pub fn context_asked(&self) -> Option<&Key> {
        self.context.asked.as_ref().map(|a| &a.on)
    }

    /// Opens the menu asked for with these commands, at the pointer or at the control. With
    /// none, or with two of the same key, nothing opens. The chosen one arrives as a button's.
    pub fn show_context_menu(&mut self, rows: Vec<Item>) {
        let Some(asked) = self.context.asked.take() else {
            return;
        };
        if rows.is_empty() {
            return;
        }
        let model = Model::new("").menu(HEADING, "", rows);
        if !model.valid() {
            return crate::diagnostics::warning("a context menu with a repeated key".into());
        }
        self.context.wanted = Some((asked, Snapshot::new(model)));
    }

    /// The secondary button at `p` on a view: what is there takes it, and its menu is asked for.
    /// Where there is nothing, only the page has one, not the title band or the sidebar.
    pub(super) fn ask_context(
        &mut self,
        view: ViewId,
        page: bool,
        p: (f64, f64),
        serial: u32,
        out: &mut Vec<Activated>,
    ) {
        let state = self.views.view_mut(view).state_mut();
        state.pointer_motion(p.0, p.1);
        let (on, activated) = state.context_press();
        let on = match on {
            Some(key) => key,
            None if page => "".into(),
            None => return,
        };
        self.give_keys(view);
        self.context.asked = Some(Asked {
            on,
            view,
            at: [p.0 as i32, p.1 as i32, 1, 1],
            keys: false,
            serial: Some(serial),
        });
        if let Some(a) = activated {
            self.route(a, out);
        }
        self.changed = true;
        self.paint_dirty = true;
        self.band_dirty |= view == self.band_view;
    }

    fn ask_context_at_focus(&mut self, serial: Option<u32>) -> bool {
        let Some(view) = self.views.focused() else {
            return false;
        };
        let Some((on, r)) = self.views.view(view).state().context_at_focus() else {
            return false;
        };
        self.context.asked = Some(Asked {
            on,
            view,
            at: r.map(|v| v.round() as i32),
            keys: true,
            serial,
        });
        self.changed = true;
        true
    }

    fn context_outcome(&mut self, outcome: MenuOutcome, out: &mut Vec<Activated>) {
        match outcome {
            MenuOutcome::Chosen(key, _) => {
                if !self.context.close
                    && let Some(menu) = &self.context.open
                {
                    out.extend(menu.resolve(menu, &HEADING.into(), &key));
                }
                self.context.close = true;
            }
            MenuOutcome::Closed | MenuOutcome::Tab(_) => self.context.close = true,
            MenuOutcome::None => {}
        }
        self.changed = true;
    }

    pub(super) fn context_reader(
        &mut self,
        id: u64,
        activate: bool,
        out: &mut Vec<Activated>,
    ) -> bool {
        if self.context.open.is_some()
            && let Some(Held::Menu(menu)) = self.views.held_mut()
            && menu.owns(id)
        {
            let outcome = menu.request(id, activate);
            self.context_outcome(outcome, out);
            return true;
        }
        false
    }

    /// The open menu's events, and the keys that ask for one.
    pub(super) fn context_event(&mut self, event: &Event, out: &mut Vec<Activated>) -> bool {
        if self.context.open.is_none() {
            return match event {
                Event::Key(key) if asks(key) => self.ask_context_at_focus(key.serial),
                _ => false,
            };
        }
        let Some(Held::Menu(menu)) = self.views.held_mut() else {
            return false;
        };
        let outcome = match event {
            Event::PopupOverlay { id, event } if menu.id() == Some(*id) => {
                menu.event(event.clone())
            }
            // Without a grab the keys still come here: they are the menu's while it is open.
            Event::Key(key) => menu.key(key.sym),
            // A press anywhere else closes it, and does nothing more.
            Event::Button { pressed: true, .. } => MenuOutcome::Closed,
            // Its own grab takes the keys from the window; losing that one ends the menu itself.
            Event::Focus(false) if self.context.grabbed => return false,
            Event::Focus(false) | Event::Configure | Event::PreferredScale(_) => {
                self.context.close = true;
                return false;
            }
            _ => return false,
        };
        self.context_outcome(outcome, out);
        true
    }

    fn retire_context(&mut self, window: &mut Surface) {
        self.context.close = false;
        if self.context.open.take().is_none() {
            return;
        }
        if let Some(Held::Menu(menu)) = self.views.held() {
            self.context.next_id = menu.next_reader_id();
        }
        self.views.close_held(window);
        self.lay(Instant::now());
    }

    fn open_context(&mut self, window: &mut Surface, asked: Asked, menu: Snapshot) -> Result<()> {
        self.close_menu(window);
        self.close_popover(window);
        let rows = &menu.model().menus[0].rows;
        let name = self.views.view(asked.view).state().name(&asked.on);
        let popup = PopupMenu::open(
            window,
            name.unwrap_or(&self.name).to_owned(),
            rows.iter().map(menu_bar::local_row).collect(),
            MenuPlacement {
                anchor: asked.at,
                side: PopupSide::Below,
                grab: asked.serial,
                keyboard: asked.keys,
                pointer: false,
                align_end: false,
                width: (160., 420.),
                room: None,
            },
            self.context.next_id.max(5_000_000),
            &self.look,
            self.text.as_mut(),
        )?;
        self.context.grabbed = asked.serial.is_some();
        let popup = Held::Menu(popup);
        if asked.on.0.is_empty() {
            self.views.hold(window, popup);
        } else {
            self.views
                .hold_for(window, popup, asked.view, asked.on, asked.keys);
        }
        self.context.open = Some(menu);
        self.lay(Instant::now());
        Ok(())
    }

    pub(super) fn sync_context(&mut self, window: &mut Surface) {
        if self.context.close || self.context.wanted.is_some() {
            self.retire_context(window);
        }
        if let Some((asked, menu)) = self.context.wanted.take()
            && let Err(e) = self.open_context(window, asked, menu)
        {
            crate::diagnostics::warning(format!("open context menu: {e}"));
        }
        if self.context.open.is_some()
            && let Some(Held::Menu(menu)) = self.views.held_mut()
        {
            match menu.sync(window, &self.look, self.text.as_mut()) {
                Ok(changed) => self.changed |= changed,
                Err(error) => {
                    crate::diagnostics::warning(format!("paint context menu: {error}"));
                    self.retire_context(window);
                }
            }
        }
    }

    pub(super) fn context_open(&self) -> bool {
        self.context.open.is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_menu_key_and_shift_f10_ask_and_f10_alone_does_not() {
        for (accelerator, yes) in [
            ("Menu", true),
            ("<Shift>F10", true),
            ("F10", false),
            ("<Control>Menu", false),
        ] {
            let key = nk_wayland::Key::of(accelerator).expect("an accelerator");
            assert_eq!(asks(&key), yes, "{accelerator}");
        }
    }
}
