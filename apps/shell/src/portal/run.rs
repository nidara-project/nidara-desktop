// SPDX-License-Identifier: GPL-3.0-or-later
//! One portal question on screen: a parentless system dialog of the kit in the shared prompt
//! slot (behind polkit, never beside Wi-Fi, Bluetooth or an alert), on its own Wayland
//! connection with the session prompt's identity. Whatever ends it without the user's answer
//! (the session locking, the portal withdrawing it, a failure) answers `ended`.
use crate::prompts::{
    Slot, SlotKind,
    surface::{dialog_host, dialog_options},
};
use crate::shell1::Status;
use nk::assemblies::{Dialog, DialogAnswer, DialogButton, DialogContent, DialogUpdate};
use nk::{Activated, Node, Window, WindowAppearance};
use nk_platform::exports::Exports;
use nk_wayland::Result;
use std::sync::Arc;
use zbus::blocking::Connection;

/// What a question shows and how it reads the user's response.
pub(crate) trait Prompt: Send + 'static {
    type Answer: Send + 'static;
    fn content(&mut self, host: &Window, exports: &Exports) -> Node;
    fn activated(&mut self, action: Activated);
    /// Whether the content changed since last asked.
    fn take_changed(&mut self) -> bool;
    fn buttons(&self, exports: &Exports) -> Vec<DialogButton>;
    /// The user's response, or `None` when the dialog ended without one.
    fn answer(&self, response: Option<&DialogAnswer>) -> Self::Answer;
    /// The answer of a question nobody answered: never a grant.
    fn ended(&self) -> Self::Answer;
    /// Before the window maps: its pictures, taken while it cannot show itself.
    fn prepare(&mut self, _host: &mut Window) {}
    /// The title again, in a language that changed while it was open.
    fn title(&self, _exports: &Exports) -> Option<String> {
        None
    }
}

struct Content<'a, P: Prompt> {
    prompt: P,
    exports: &'a Exports,
    status: &'a Status,
    generation: usize,
    withdrawn: &'a async_channel::Receiver<()>,
    appearance: WindowAppearance,
    locale_generation: u64,
    revoked: bool,
}

impl<P: Prompt> Content<'_, P> {
    fn current(&self) -> bool {
        self.status.unlocked_generation() == Some(self.generation) && !self.withdrawn.is_closed()
    }
}

impl<P: Prompt> DialogContent for Content<'_, P> {
    fn content(&mut self, host: &Window) -> Node {
        self.prompt.content(host, self.exports)
    }

    fn activated(&mut self, action: Activated) -> Result<()> {
        if !self.revoked {
            self.prompt.activated(action);
        }
        Ok(())
    }

    fn buttons(&self) -> Option<Vec<DialogButton>> {
        Some(self.prompt.buttons(self.exports))
    }

    fn withdrawn(&self) -> bool {
        self.revoked
    }

    fn poll(&mut self) -> Result<DialogUpdate> {
        self.revoked = !self.current();
        let mut update = DialogUpdate::default();
        if self.revoked {
            return Ok(update);
        }
        let generation = crate::i18n::generation();
        if self.locale_generation != generation {
            self.locale_generation = generation;
            update.title = self.prompt.title(self.exports);
            update.close_label = Some(crate::i18n::text_for(self.exports, "settings.window.close"));
            update.content_changed = true;
        }
        update.content_changed |= self.prompt.take_changed();
        update.appearance = self.appearance.poll(self.exports);
        Ok(update)
    }
}

/// Ask `prompt` as `dialog`; its answer arrives once on the returned channel. `withdrawn`
/// closing (the portal's `Close`, the caller gone) takes the question back.
pub(crate) fn ask<P: Prompt>(
    status: Arc<Status>,
    name: &'static str,
    withdrawn: async_channel::Receiver<()>,
    prompt: P,
    dialog: impl FnOnce(&Exports) -> Dialog + Send + 'static,
    size: (u32, u32),
) -> async_channel::Receiver<P::Answer> {
    let (answer, result) = async_channel::bounded(1);
    // Asked while locked: nobody can answer, so nobody does.
    let Some(generation) = status.unlocked_generation() else {
        let _ = answer.try_send(prompt.ended());
        return result;
    };
    let spawned = std::thread::Builder::new()
        .name(format!("portal-{name}"))
        .spawn(move || {
            let current =
                || status.unlocked_generation() == Some(generation) && !withdrawn.is_closed();
            let slot = Slot::wait(&status, SlotKind::Other, current);
            let ended = prompt.ended();
            let run = || -> Result<P::Answer> {
                if slot.is_none() || !current() {
                    return Ok(prompt.ended());
                }
                let bus = Connection::session().map_err(|e| e.to_string())?;
                let exports = Exports::load(&Exports::root())?;
                let (appearance, look, reduced_motion) =
                    WindowAppearance::start_dark(&bus, &exports)?;
                let dialog = dialog(&exports);
                let mut host = dialog_host(look, &dialog.title, reduced_motion)?;
                let mut prompt = prompt;
                prompt.prepare(&mut host);
                let mut content = Content {
                    prompt,
                    exports: &exports,
                    status: &status,
                    generation,
                    withdrawn: &withdrawn,
                    appearance,
                    locale_generation: crate::i18n::generation(),
                    revoked: false,
                };
                if !content.current() {
                    return Ok(content.prompt.ended());
                }
                let mut options = dialog_options();
                options.size = size;
                let response = dialog.run_parentless(host, options, None, &mut content)?;
                // An answer given as the session locked, or after the question was taken
                // back, is nobody's.
                Ok(if content.revoked || !content.current() {
                    content.prompt.ended()
                } else {
                    content.prompt.answer(Some(&response))
                })
            };
            let given = run().unwrap_or_else(|error| {
                eprintln!("nidara-shell: {name} prompt: {error}");
                ended
            });
            drop(slot);
            let _ = answer.try_send(given);
        });
    if let Err(error) = spawned {
        eprintln!("nidara-shell: {name} prompt not started: {error}");
    }
    result
}
