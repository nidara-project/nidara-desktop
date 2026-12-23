// SPDX-License-Identifier: LGPL-3.0-or-later
//! The dialogs a window of `nk::run_window` asks for (`WindowModel::dialog`).

use crate::dialogs::{Dialog, DialogAnswer, DialogButton, DialogContent, DialogUpdate};
use crate::{Activated, Key, Node, Window, WindowContent, WindowModel, WindowStyle};
use nk_wayland::{Result, Surface};
use std::cell::{Cell, RefCell};

type Run<M> = Box<dyn FnOnce(DialogHost<'_, M>) -> Result<()>>;

/// A dialog over an app's window, from `WindowModel::dialog`: a ready-made one
/// (`nk::assemblies::About::over` and its like), or one of the app's own.
///
/// ```ignore
/// nk::WindowDialog::new("rename", "Rename")
///     .content(|app: &App, _| nk::Entry::new("name", "Name", "name", &app.draft).into())
///     .changed(|app, action| app.draft = action.text().unwrap_or_default().to_owned())
///     .buttons(|app| vec![
///         DialogButton::cancel("cancel", "Cancel"),
///         DialogButton::accept("ok", "Rename").enabled(!app.draft.is_empty()),
///     ])
///     .answered(|app, answer| app.renamed(answer))
/// ```
#[must_use]
pub struct WindowDialog<M> {
    pub(crate) launcher: Key,
    made: Made<M>,
}
enum Made<M> {
    Run(Run<M>),
    Own(Own<M>),
}
impl<M: WindowModel> WindowDialog<M> {
    pub(crate) fn run(self, at: DialogHost<'_, M>) -> Result<()> {
        match self.made {
            Made::Run(run) => run(at),
            Made::Own(own) => own.run(at),
        }
    }
    /// One of the app's own, for `check`.
    pub(crate) fn own(self) -> Option<Own<M>> {
        match self.made {
            Made::Run(_) => None,
            Made::Own(own) => Some(own),
        }
    }
}

/// For a crate that makes dialogs: one opened from `launcher` by `run`.
pub fn window_dialog<M>(
    launcher: impl Into<Key>,
    run: impl FnOnce(DialogHost<'_, M>) -> Result<()> + 'static,
) -> WindowDialog<M> {
    WindowDialog {
        launcher: launcher.into(),
        made: Made::Run(Box::new(run)),
    }
}

/// The app's model while one of its dialogs is open.
pub struct DialogModel<'a, M> {
    model: RefCell<&'a mut M>,
    changed: Cell<bool>,
}
impl<'a, M> DialogModel<'a, M> {
    pub(crate) fn new(model: &'a mut M) -> Self {
        Self {
            model: RefCell::new(model),
            changed: Cell::new(false),
        }
    }
    pub fn read<T>(&self, f: impl FnOnce(&M) -> T) -> T {
        f(&self.model.borrow())
    }
    /// Changes it. The window under the dialog shows it at once.
    pub fn change<T>(&self, f: impl FnOnce(&mut M) -> T) -> T {
        self.changed.set(true);
        f(&mut self.model.borrow_mut())
    }
    /// Background results the app read, and whether it changed since the last time.
    pub(crate) fn poll(&self) -> bool
    where
        M: WindowModel,
    {
        let read = self.model.borrow_mut().poll();
        self.changed.replace(false) || read
    }
}

/// What a dialog's `run` opens it with: the arguments of `Window::run_dialog`, and the model.
pub struct DialogHost<'a, M> {
    pub host: &'a mut Window,
    pub window: &'a mut Surface,
    pub launcher: &'a Key,
    pub updates: &'a mut dyn FnMut() -> Result<DialogUpdate>,
    pub page: &'a mut dyn FnMut(&Window) -> WindowContent,
    pub model: &'a DialogModel<'a, M>,
    /// What closes it is called, in the session's language.
    pub close: &'a str,
}

type ContentOf<M> = Box<dyn Fn(&M, &WindowStyle) -> Node>;
type Buttons<M> = Box<dyn Fn(&M) -> Vec<DialogButton>>;
type Changed<M> = Box<dyn FnMut(&mut M, Activated)>;
type Answered<M> = Box<dyn FnOnce(&mut M, DialogAnswer)>;

/// An app's own dialog being described. `answered` ends it.
#[must_use]
pub struct OwnDialog<M> {
    launcher: Key,
    title: String,
    content: Option<ContentOf<M>>,
    buttons: Option<Buttons<M>>,
    changed: Option<Changed<M>>,
}

impl<M: WindowModel + 'static> WindowDialog<M> {
    /// A dialog of the app's own. `launcher` is the control that asked, as in
    /// `WindowModel::alert`. The app's model keeps what is being edited in it.
    #[expect(clippy::new_ret_no_self, reason = "`answered` makes the dialog")]
    pub fn new(launcher: impl Into<Key>, title: impl Into<String>) -> OwnDialog<M> {
        OwnDialog {
            launcher: launcher.into(),
            title: title.into(),
            content: None,
            buttons: None,
            changed: None,
        }
    }
}
impl<M: WindowModel + 'static> OwnDialog<M> {
    /// What it shows, built again after each change.
    pub fn content(mut self, content: impl Fn(&M, &WindowStyle) -> Node + 'static) -> Self {
        self.content = Some(Box::new(content));
        self
    }
    /// Its answers, asked for again after each change: which can be pressed follows the model.
    /// With none, it only closes.
    pub fn buttons(mut self, buttons: impl Fn(&M) -> Vec<DialogButton> + 'static) -> Self {
        self.buttons = Some(Box::new(buttons));
        self
    }
    /// What its controls do, as `WindowModel::activate` for the page's. It closes by itself
    /// when `WindowModel::dialog` returns None after it.
    pub fn changed(mut self, changed: impl FnMut(&mut M, Activated) + 'static) -> Self {
        self.changed = Some(Box::new(changed));
        self
    }
    /// Its answer: a button's id, or `Cancel`, which Escape and closing it also are. Not
    /// called when the app took the dialog away itself.
    pub fn answered(
        self,
        answered: impl FnOnce(&mut M, DialogAnswer) + 'static,
    ) -> WindowDialog<M> {
        WindowDialog {
            launcher: self.launcher,
            made: Made::Own(Own {
                title: self.title,
                content: self.content,
                buttons: self.buttons,
                changed: self.changed,
                answered: Box::new(answered),
            }),
        }
    }
}

/// A dialog of the app's own, described.
pub(crate) struct Own<M> {
    pub(crate) title: String,
    pub(crate) content: Option<ContentOf<M>>,
    pub(crate) buttons: Option<Buttons<M>>,
    pub(crate) changed: Option<Changed<M>>,
    pub(crate) answered: Answered<M>,
}
impl<M: WindowModel> Own<M> {
    fn run(self, at: DialogHost<'_, M>) -> Result<()> {
        let mut open = Open {
            model: at.model,
            content: self.content,
            buttons: self.buttons,
            changed: self.changed,
            updates: at.updates,
        };
        let spec = Dialog {
            title: self.title,
            buttons: vec![],
            close_label: at.close.to_owned(),
        };
        let answer = at
            .host
            .run_dialog(at.window, at.launcher, spec, &mut open, at.page)?;
        if !open.withdrawn() {
            at.model.change(|m| (self.answered)(m, answer));
        }
        Ok(())
    }
}

struct Open<'a, M> {
    model: &'a DialogModel<'a, M>,
    content: Option<ContentOf<M>>,
    buttons: Option<Buttons<M>>,
    changed: Option<Changed<M>>,
    updates: &'a mut dyn FnMut() -> Result<DialogUpdate>,
}
impl<M: WindowModel> DialogContent for Open<'_, M> {
    fn content(&mut self, host: &Window) -> Node {
        match &self.content {
            Some(content) => self.model.read(|m| content(m, host.look())),
            None => crate::Spacer::new("dialog/no-content").into(),
        }
    }
    fn activated(&mut self, action: Activated) -> Result<()> {
        if let Some(changed) = &mut self.changed {
            self.model.change(|m| changed(m, action));
        }
        Ok(())
    }
    fn buttons(&self) -> Option<Vec<DialogButton>> {
        let buttons = self.buttons.as_ref()?;
        Some(self.model.read(|m| buttons(m)))
    }
    fn withdrawn(&self) -> bool {
        self.model.read(|m| m.dialog().is_none())
    }
    fn poll(&mut self) -> Result<DialogUpdate> {
        let mut update = (self.updates)()?;
        update.content_changed |= update.parent_changed;
        Ok(update)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct App {
        draft: Option<String>,
        ready: bool,
    }
    impl WindowModel for App {
        fn content(&self, _: &WindowStyle) -> Node {
            crate::Spacer::new("page").into()
        }
        fn activate(&mut self, _: Activated, _: &mut crate::ActivationRequest<'_>) -> bool {
            false
        }
        fn poll(&mut self) -> bool {
            std::mem::take(&mut self.ready)
        }
        fn dialog(&self) -> Option<WindowDialog<Self>> {
            self.draft.as_ref().map(|_| {
                WindowDialog::new("rename", "Rename").answered(|app: &mut App, _| app.draft = None)
            })
        }
    }

    #[test]
    fn a_dialog_of_the_apps_own_follows_its_model_and_leaves_with_it() {
        let mut app = App {
            draft: Some("a".into()),
            ready: true,
        };
        let model = DialogModel::new(&mut app);
        let mut updates = || {
            Ok(DialogUpdate {
                parent_changed: model.poll(),
                ..Default::default()
            })
        };
        let mut own = Open {
            model: &model,
            content: None,
            buttons: Some(Box::new(|app: &App| {
                let named = app.draft.as_ref().is_some_and(|d| !d.is_empty());
                vec![DialogButton::accept("ok", "Rename").enabled(named)]
            })),
            changed: Some(Box::new(|app, action| match action.action.as_str() {
                "name" => app.draft = action.text().map(str::to_owned),
                _ => app.draft = None,
            })),
            updates: &mut updates,
        };
        let act = |action: &str| Activated {
            key: "name".into(),
            action: action.into(),
            value: Some(crate::Value::Text(String::new())),
        };
        // What the app read in the background reaches both windows, once.
        let update = own.poll().unwrap();
        assert!(update.parent_changed && update.content_changed);
        assert!(!own.poll().unwrap().content_changed);
        // An edit changes the model, the page under it and which answers can be pressed.
        assert!(own.buttons().unwrap()[0].enabled);
        own.activated(act("name")).unwrap();
        assert!(!own.buttons().unwrap()[0].enabled && !own.withdrawn());
        assert!(own.poll().unwrap().parent_changed);
        // A control in it that ends it.
        own.activated(act("done")).unwrap();
        assert!(own.withdrawn());
    }
}
