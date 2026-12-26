// SPDX-License-Identifier: LGPL-3.0-or-later
//! An app used step by step with no desktop, as its person would: `Story`.
use super::{DIALOG, Studio, picture};
use crate::audit::Nowhere;
use crate::dialogs::DialogAnswer;
use crate::host_view::{Host, HostView, Takes, ViewId};
use crate::{
    Activated, Key, KeyInput, Node, ViewState, What, WindowModel, WindowOptions, drag, window_loop,
};
use nk_platform::{file_chooser::FileAnswer, strings};
use std::fmt::Write;
use std::path::PathBuf;
use std::time::{Duration, Instant};

/// Where a view of the window lies.
#[derive(Clone, Copy, PartialEq)]
enum Part {
    Page,
    Header,
    Sidebar,
    Foot,
    Dialog,
}
struct Seen {
    part: Part,
    host: Host,
    id: ViewId,
    tree: Node,
    width: f64,
}
impl Seen {
    fn state(&self) -> &ViewState {
        self.host.view(self.id).state()
    }
    fn state_mut(&mut self) -> &mut ViewState {
        self.host.view_mut(self.id).state_mut()
    }
}

/// An app used step by step, in its own tests and with no desktop: each step does what a person
/// does and the model answers as it does in the window. A step that cannot be done, or a word that
/// is not there, stops the test and says what the window shows.
///
/// ```ignore
/// nk::check::Story::new("adding", window(), App::default())
///     .click("add")
///     .write("what", "Bread")
///     .choose("category", "Food")
///     .answer("save")
///     .sees("Bread")
///     .picture("added");
/// ```
///
/// Controls are named by their key. With `NK_PICTURES=<folder>`, `picture` leaves
/// `<story>-<n>-<what>.png` there. An alert, a file question and a dialog of the app's own are
/// answered with `answer` and `file`; the kit's own dialogs (About, a colour) are not opened: write
/// what they would with `change`. Lists choose with `choose`, not by opening them.
pub struct Story<'a, M> {
    name: String,
    options: WindowOptions<'a>,
    model: M,
    studio: Studio,
    seen: Vec<Seen>,
    /// The language it is told in; empty, the app's first.
    language: &'static str,
    taken: usize,
    closed: bool,
    /// A close the app has not answered yet.
    closing: Option<std::sync::mpsc::Receiver<()>>,
    clipboard: Vec<(String, Vec<u8>)>,
}

impl<'a, M: WindowModel> Story<'a, M> {
    /// Opens the window of `model`. `name` is the story's, for its pictures.
    #[track_caller]
    pub fn new(name: impl Into<String>, options: WindowOptions<'a>, model: M) -> Self {
        let studio = Studio::open(&options).expect("the kit's data loads");
        let mut story = Self {
            name: name.into(),
            options,
            model,
            studio,
            seen: vec![],
            language: "",
            taken: 0,
            closed: false,
            closing: None,
            clipboard: vec![],
        };
        story.show(None);
        story
    }
    /// Goes on in another of the app's languages (`"es"`).
    pub fn speaking(mut self, language: &'static str) -> Self {
        self.language = language;
        self.show(None);
        self
    }
    /// The app's model as it is now, for what the window does not say.
    pub fn model(&self) -> &M {
        &self.model
    }
    /// Changes the model from outside the window, as a result from elsewhere would.
    pub fn change(mut self, change: impl FnOnce(&mut M)) -> Self {
        let language = self.language;
        strings::heard(language, || change(&mut self.model));
        self.show(None);
        self
    }

    /// Another app copies this, in each of its types.
    pub fn copied_elsewhere(mut self, offers: Vec<(String, Vec<u8>)>) -> Self {
        self.copied(offers);
        self.show(None);
        self
    }
    /// What the clipboard holds as `mime`.
    pub fn clipboard(&self, mime: &str) -> Option<&[u8]> {
        let found = self.clipboard.iter().find(|(m, _)| m == mime)?;
        Some(&found.1)
    }
    fn copied(&mut self, offers: Vec<(String, Vec<u8>)>) {
        self.clipboard = offers;
        let types: Vec<_> = self.clipboard.iter().map(|o| o.0.clone()).collect();
        let language = self.language;
        strings::heard(language, || self.model.clipboard_changed(&types));
    }

    /// Clicks the control `key` in its middle.
    #[track_caller]
    pub fn click(mut self, key: impl Into<Key>) -> Self {
        let (key, n) = self.control(key.into());
        self.press(n, &key);
        let actions = self.settle(n);
        self.activated(n, actions);
        self
    }
    /// Drags the control `from` to `to` and lets go there, both by their middles, with Control
    /// held for a `copy`. A list's row is `list/item/<its key>`; an empty `to` is the page where
    /// there is no control.
    #[track_caller]
    pub fn drag(mut self, from: impl Into<Key>, to: impl Into<Key>, copy: bool) -> Self {
        let (from, n) = self.control(from.into());
        let actions = self.hold(n, &from);
        self.activated(n, actions);
        let held = self.under(&from);
        self.seen[n].state_mut().let_go();
        let Some(carried) = held.and_then(|h| self.model.drag(&h)) else {
            self.stop(&format!("{} cannot be dragged", from.0));
        };
        let to = to.into();
        let on = if to.0.is_empty() {
            Activated {
                key: to.clone(),
                action: String::new(),
                value: None,
            }
        } else {
            let (to, _) = self.control(to.clone());
            self.under(&to).unwrap_or_else(|| {
                self.stop(&format!("{} is not under the pointer", to.0));
            })
        };
        let over = drag::Over::of(&carried, copy);
        let Some((take, data)) = (self.model.drop_over(&on, &over))
            .and_then(|take| carried.data(&take.mime).map(|d| (take.clone(), d.to_vec())))
        else {
            self.stop(&format!("nothing can be dropped on {}", to.0));
        };
        let what = drag::Dropped {
            mime: take.mime,
            data,
            action: take.action,
        };
        let language = self.language;
        strings::heard(language, || self.model.dropped(on, what));
        self.show(None);
        self
    }
    /// What a press in the middle of the control `key` reports.
    fn under(&self, key: &Key) -> Option<Activated> {
        self.seen.iter().find_map(|s| {
            let r = s.state().rect(key)?;
            let at = (r[0] + r[2] / 2., r[1] + r[3] / 2.);
            Some(s.state().pressable(at)?.0)
        })
    }
    /// Presses the secondary button on the control `key`, in its middle, and chooses `label` in
    /// the menu it opens. An empty key is the page where there is no control.
    #[track_caller]
    pub fn choose_in_menu(self, key: impl Into<Key>, label: &str) -> Self {
        let key = key.into();
        let (mut story, on) = self.context(&key);
        let rows = strings::heard(story.language, || story.model.context_menu(&on)).0;
        let Some(row) = rows.iter().find(|r| r.label == label) else {
            let labels: Vec<_> = rows.iter().map(|r| &r.label).collect();
            story.stop(&format!("the menu has no \"{label}\", but {labels:?}"));
        };
        let Some(action) = row.activated() else {
            story.stop(&format!("\"{label}\" is disabled"));
        };
        story.activated(0, vec![action]);
        story
    }
    #[track_caller]
    fn context(mut self, key: &Key) -> (Self, Key) {
        if key.0.is_empty() {
            self.nothing_waits();
            return (self, "".into());
        }
        let (key, n) = self.control(key.clone());
        let state = self.seen[n].state_mut();
        let r = state.rect(&key).unwrap_or_default();
        state.pointer_motion(r[0] + r[2] / 2., r[1] + r[3] / 2.);
        let (on, told) = state.context_press();
        let mut actions: Vec<_> = told.into_iter().collect();
        actions.extend(self.settle(n));
        self.activated(n, actions);
        (self, on.unwrap_or(key))
    }
    /// Replaces what the field `key` holds with `text`, as typed. The focus stays in it.
    #[track_caller]
    pub fn write(mut self, key: impl Into<Key>, text: &str) -> Self {
        // A piece with a field in it (a number's) is named by its own key.
        let key = key.into();
        let within = Key(format!("{}/input", key.0));
        let has = |key: &Key| self.seen.iter().any(|s| s.state().rect(key).is_some());
        let (key, n) = self.control(if has(&within) { within } else { key });
        self.press(n, &key);
        let seen = &mut self.seen[n];
        if seen.state().focus() != Some(&key) {
            self.stop(&format!("{} is not a field to write in", key.0));
        }
        let all = nk_wayland::Key::of("<Control>a").expect("an accelerator");
        let typed = nk_wayland::ImeBatch {
            commit: Some(text.to_owned()),
            ..Default::default()
        };
        let mut actions: Vec<_> = seen
            .host
            .key_event(&all)
            .1
            .map(|(_, a)| a)
            .into_iter()
            .collect();
        if text.is_empty() {
            let delete = nk_wayland::Key::of("BackSpace").expect("a key");
            actions.extend(seen.host.key_event(&delete).1.map(|(_, a)| a));
        } else {
            actions.extend(seen.host.ime(&typed).map(|(_, a)| a));
        }
        actions.extend(self.settle(n));
        self.activated(n, actions);
        self
    }
    /// Chooses the row `label` of the list that the drop-down or the menu button `key` opens.
    #[track_caller]
    pub fn choose(mut self, key: impl Into<Key>, label: &str) -> Self {
        let (key, n) = self.control(key.into());
        let Some(list) = self.seen[n].state().list(&key) else {
            self.stop(&format!("{} opens no list", key.0));
        };
        let labels: Vec<&str> = list.items.iter().map(|i| i.name.as_str()).collect();
        let Some(row) = labels.iter().position(|l| *l == label) else {
            self.stop(&format!("{} has no \"{label}\", but {labels:?}", key.0));
        };
        let mut actions: Vec<_> = self.seen[n]
            .state_mut()
            .choose(&key, row)
            .into_iter()
            .collect();
        actions.extend(self.settle(n));
        self.activated(n, actions);
        self
    }
    /// Sets what has a range to `value`: a slider.
    #[track_caller]
    pub fn set(mut self, key: impl Into<Key>, value: f64) -> Self {
        let (key, n) = self.control(key.into());
        let mut actions: Vec<_> = self.seen[n]
            .state_mut()
            .request_value(&key, value)
            .into_iter()
            .collect();
        actions.extend(self.settle(n));
        self.activated(n, actions);
        self
    }
    /// Presses a key where the focus is, else a shortcut of the window's: `"Return"`, `"Tab"`,
    /// `"<Control>n"`. Escape nothing takes asks the window, or the dialog, to close.
    #[track_caller]
    pub fn key(mut self, accelerator: &str) -> Self {
        let Some(key) = nk_wayland::Key::of(accelerator) else {
            self.stop(&format!("{accelerator} is not a key"));
        };
        self.nothing_waits();
        let modal = self.seen.iter().position(|s| s.part == Part::Dialog);
        let focused = self.seen.iter().position(|s| s.state().focus().is_some());
        let n = modal.or(focused).unwrap_or(0);
        let seen = &mut self.seen[n];
        seen.host.focus(Some(seen.id));
        let (taken, action) = seen.host.key_event(&key);
        let mut actions: Vec<_> = action.map(|(_, a)| a).into_iter().collect();
        actions.extend(self.settle(n));
        let escape = KeyInput::from_key(&key).is_none()
            && key.matches("Escape")
            && (modal.is_some() || !window_loop::is_shortcut(&self.model.shortcuts(), &key));
        if !taken && modal.is_none() {
            actions.extend(window_loop::shortcut(&self.model.shortcuts(), &key));
        }
        self.activated(n, actions);
        match (taken, escape, modal) {
            (false, true, Some(_)) => self.answered(DialogAnswer::Cancel),
            (false, true, None) => self.close(),
            _ => self,
        }
    }
    /// Answers the alert or the dialog that is open with the button `id`.
    #[track_caller]
    pub fn answer(self, id: &str) -> Self {
        let buttons = match self.model.alert() {
            Some((_, alert)) => alert.buttons,
            None => match self.own() {
                Some(own) => own.buttons.map(|b| b(&self.model)).unwrap_or_default(),
                None => self.stop("nothing is asked"),
            },
        };
        match buttons.iter().find(|b| b.id == id) {
            None => {
                let ids: Vec<_> = buttons.iter().map(|b| b.id.as_str()).collect();
                self.stop(&format!("there is no answer {id}, but {ids:?}"))
            }
            Some(b) if !b.enabled => self.stop(&format!("the answer {id} is disabled")),
            Some(b) if b.cancel => self.answered(DialogAnswer::Cancel),
            Some(_) => self.answered(DialogAnswer::Button(id.to_owned())),
        }
    }
    /// Answers the file question that is open with `path`.
    #[track_caller]
    pub fn file(mut self, path: impl Into<PathBuf>) -> Self {
        if self.model.file_question().is_none() {
            self.stop("no file is asked for");
        }
        let (language, path) = (self.language, path.into());
        strings::heard(language, || {
            self.model.file_answered(FileAnswer::Chosen(vec![path]));
        });
        self.show(None);
        self
    }
    /// Asks the window to close, as its button does.
    pub fn close(mut self) -> Self {
        let (request, accepted) = nk_wayland::CloseRequest::untied();
        strings::heard(self.language, || self.model.close_requested(request));
        self.show(None);
        // An app may keep it until it has asked: the answer to that closes the window.
        self.closed = accepted.try_recv().is_ok();
        self.closing = (!self.closed).then_some(accepted);
        self
    }
    /// Waits for the background, at most ten seconds, until `done`.
    #[track_caller]
    pub fn until(mut self, done: impl Fn(&M) -> bool) -> Self {
        let end = Instant::now() + Duration::from_secs(10);
        loop {
            strings::heard(self.language, || self.model.poll());
            if done(&self.model) {
                break;
            }
            if Instant::now() > end {
                self.show(None);
                self.stop("ten seconds went by");
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        self.show(None);
        self
    }

    /// `words` are in the window, or in what is open over it.
    #[track_caller]
    pub fn sees(self, words: &str) -> Self {
        if !self.read().contains(words) {
            self.stop(&format!("\"{words}\" is not there"));
        }
        self
    }
    /// `words` are nowhere in the window.
    #[track_caller]
    pub fn sees_no(self, words: &str) -> Self {
        if self.read().contains(words) {
            self.stop(&format!("\"{words}\" is there"));
        }
        self
    }
    /// The window has closed.
    #[track_caller]
    pub fn is_closed(self) -> Self {
        if !self.closed {
            self.stop("the window is open");
        }
        self
    }
    /// With `NK_PICTURES=<folder>`, a picture of the window there, or of the form open over it.
    #[track_caller]
    pub fn picture(mut self, what: &str) -> Self {
        self.taken += 1;
        let Some(dir) = picture::folder().expect("the folder for the pictures") else {
            return self;
        };
        let (story, what) = (picture::slug(&self.name), picture::slug(what));
        let file = dir.join(format!("{story}-{}-{what}.png", self.taken));
        strings::heard(self.language, || {
            let (options, model) = (&self.options, &mut self.model);
            if !self.studio.dialog(&file, options, model)? {
                self.studio.window(&file, options, model, false, None)?;
            }
            Ok::<_, String>(())
        })
        .0
        .expect("a picture");
        self
    }
    /// The window in words: its texts, and its controls by key with what they hold.
    pub fn read(&self) -> String {
        strings::heard(self.language, || self.words()).0
    }

    fn words(&self) -> String {
        let mut out = String::new();
        if self.closed {
            return "the window is closed\n".into();
        }
        let title = self.model.title();
        let _ = writeln!(
            out,
            "# {}",
            title.as_deref().unwrap_or(self.options.heading())
        );
        for seen in &self.seen {
            if seen.part == Part::Dialog {
                let title = self.own().map(|own| own.title).unwrap_or_default();
                let _ = writeln!(out, "# dialog: {title}");
            }
            seen.state().say(&mut out);
        }
        let mut buttons = vec![];
        if let Some((_, alert)) = self.model.alert() {
            let _ = writeln!(out, "# alert: {}\n{}", alert.title, alert.message);
            if let Some(detail) = &alert.detail {
                let _ = writeln!(out, "{detail}");
            }
            buttons = alert.buttons;
        } else if let Some(own) = self.own() {
            buttons = own.buttons.map(|b| b(&self.model)).unwrap_or_default();
        } else if self.model.dialog().is_some() {
            let _ = writeln!(out, "# a dialog of the kit's");
        }
        for b in buttons {
            let off = if b.enabled { "" } else { ", disabled" };
            let _ = writeln!(out, "answer [{}] {}{off}", b.id, b.label);
        }
        if self.model.file_question().is_some() {
            let _ = writeln!(out, "# a file is asked for");
        }
        out
    }
    fn own(&self) -> Option<crate::window_dialog::Own<M>> {
        self.model.dialog()?.own()
    }
    #[track_caller]
    fn stop(&self, why: &str) -> ! {
        panic!("{}: {why}. The window:\n{}", self.name, self.read())
    }
    /// An alert, a file question or a dialog of the kit's is over everything else.
    #[track_caller]
    fn nothing_waits(&self) {
        let waits = self.model.alert().is_some()
            || self.model.file_question().is_some()
            || (self.model.dialog().is_some() && self.own().is_none());
        if self.closed || waits {
            self.stop("the window does not answer: what is over it does");
        }
    }
    /// The control `key` where it can be used now, and the view it is in.
    #[track_caller]
    fn control(&self, key: Key) -> (Key, usize) {
        self.nothing_waits();
        let modal = self.seen.iter().any(|s| s.part == Part::Dialog);
        let found = self.seen.iter().enumerate().find_map(|(n, seen)| {
            let here = !modal || seen.part == Part::Dialog;
            (here && seen.state().rect(&key).is_some()).then_some(n)
        });
        match found {
            None => self.stop(&format!("there is no {}", key.0)),
            Some(n) => match self.seen[n].state().refuses(&key) {
                Some(why) => self.stop(&format!("{} {why}", key.0)),
                None => (key, n),
            },
        }
    }
    fn press(&mut self, n: usize, key: &Key) {
        let mut actions = self.hold(n, key);
        let released = self.seen[n].host.release(Instant::now());
        actions.extend(released.and_then(|(_, a)| a));
        self.activated(n, actions);
    }
    /// The button goes down on `key` and stays down.
    fn hold(&mut self, n: usize, key: &Key) -> Vec<Activated> {
        for (i, seen) in self.seen.iter_mut().enumerate() {
            if i != n {
                seen.state_mut().blur();
            }
        }
        let seen = &mut self.seen[n];
        let r = seen.state().rect(key).unwrap_or_default();
        let at = (r[0] + r[2] / 2., r[1] + r[3] / 2.);
        seen.host.focus(Some(seen.id));
        let pressed = seen.host.press(at, Instant::now()).and_then(|(_, a)| a);
        let mut actions: Vec<_> = pressed.into_iter().collect();
        actions.extend(self.settle(n));
        actions
    }
    /// The components' own requests after an input, and what they told the app.
    fn settle(&mut self, n: usize) -> Vec<Activated> {
        let mut told = vec![];
        for _ in 0..4 {
            let turn = self.seen[n].host.dispatch_with(&mut Nowhere::default());
            told.extend(turn.activated.into_iter().map(|(_, a)| a));
            let again = turn.rebuild;
            self.lay(n);
            if !again {
                break;
            }
        }
        told
    }
    fn lay(&mut self, n: usize) {
        let mut text = self.studio.text().expect("the fonts load");
        let Seen {
            host,
            id,
            tree,
            width,
            ..
        } = &mut self.seen[n];
        // Tall enough that nothing is scrolled out.
        host.view_mut(*id)
            .show(tree, [0., 0., *width, 12_000.], 1., &mut *text);
    }
    /// Hands the app what its controls told, one at a time, and builds the window again.
    fn activated(&mut self, n: usize, actions: Vec<Activated>) {
        if actions.is_empty() {
            return;
        }
        let dialog = self.seen[n].part == Part::Dialog;
        let mut focus = None;
        let mut asked = vec![];
        strings::heard(self.language, || {
            for action in actions {
                if dialog {
                    if let Some(mut changed) = self.own().and_then(|own| own.changed) {
                        changed(&mut self.model, action);
                    }
                } else {
                    let (to, clipboard) = window_loop::activate_alone(&mut self.model, action);
                    focus = to.or(focus.take());
                    asked.push(clipboard);
                }
            }
        });
        for ask in asked {
            if let Some(offers) = ask.copied {
                self.copied(offers);
            }
            if let Some(types) = ask.paste {
                let mut held = types.iter().filter_map(|t| {
                    let data = self.clipboard(t)?.to_vec();
                    Some((t.clone(), data))
                });
                let what = held.next();
                drop(held);
                strings::heard(self.language, || self.model.pasted(what));
            }
        }
        self.show(focus);
    }
    fn answered(mut self, answer: DialogAnswer) -> Self {
        strings::heard(self.language, || {
            if self.model.alert().is_some() {
                self.model.answered(answer);
            } else if let Some(own) = self.own() {
                (own.answered)(&mut self.model, answer);
            }
        });
        self.show(None);
        self
    }
    /// Builds the window from the model again, keeping what its controls hold.
    fn show(&mut self, focus: Option<Key>) {
        if let Some(closing) = &self.closing {
            match closing.try_recv() {
                Ok(()) => (self.closed, self.closing) = (true, None),
                Err(std::sync::mpsc::TryRecvError::Disconnected) => self.closing = None,
                Err(std::sync::mpsc::TryRecvError::Empty) => {}
            }
        }
        let look = &self.studio.light;
        let mut window = self
            .studio
            .host(&self.options, look)
            .map(|host| self.model.configure_window(host))
            .expect("the kit's data loads");
        let size = self.options.asked_size();
        strings::heard(self.language, || {
            self.model.update_window(&mut window, size, true)
        });
        let (parts, _) = strings::heard(self.language, || {
            let model = &self.model;
            let page = window_loop::page(self.options.heading(), model, look);
            let width = f64::from(self.options.asked_size().0);
            let sidebar = model.sidebar(look).is_some();
            let side = sidebar.then_some((Part::Sidebar, page.sidebar, look.frame.sidebar));
            let mut parts = vec![(Part::Page, page.content, width)];
            parts.extend(page.header.map(|header| (Part::Header, header, width)));
            parts.extend(side);
            parts.extend(page.foot.map(|foot| (Part::Foot, foot, width)));
            let form = self.own().and_then(|own| Some(own.content?(model, look)));
            parts.extend(form.map(|form| (Part::Dialog, form, DIALOG)));
            parts
        });
        let mut before = std::mem::take(&mut self.seen);
        for (part, tree, width) in parts {
            let seen = match before.iter().position(|s| s.part == part) {
                Some(n) => Seen {
                    tree,
                    ..before.swap_remove(n)
                },
                None => {
                    let mut host = Host::default();
                    let mut view = HostView::new(4096);
                    view.set_style(look.tokens.clone(), look.types.clone(), true);
                    let id = host.add(view, Takes::Bounds);
                    host.show(id, true);
                    Seen {
                        part,
                        host,
                        id,
                        tree,
                        width,
                    }
                }
            };
            self.seen.push(seen);
        }
        for n in 0..self.seen.len() {
            self.lay(n);
        }
        if let Some(key) = focus {
            for seen in &mut self.seen {
                seen.state_mut().focus_first_under(&key);
            }
        }
    }
}

impl ViewState {
    /// Why the control `key` cannot be used now.
    fn refuses(&self, key: &Key) -> Option<&'static str> {
        let i = self.index(key)?;
        match &self.placed()[i].what {
            What::Control(c) if !c.enabled => Some("is disabled"),
            What::Control(_) if !self.shown(i) => Some("is not shown"),
            What::Control(_) => None,
            _ => Some("is not a control"),
        }
    }
    /// The view in words, a line for each text and control.
    fn say(&self, out: &mut String) {
        for (i, p) in self.placed().iter().enumerate() {
            if !self.shown(i) {
                continue;
            }
            let _ = match &p.what {
                What::Text { full, .. } if p.control.is_none() && !full.is_empty() => {
                    writeln!(out, "{full}")
                }
                What::Control(c) => {
                    let mut line = format!("[{}] {}", p.key.0, c.name);
                    if !c.description.is_empty() {
                        let _ = write!(line, " · {}", c.description);
                    }
                    let _ = write!(line, " ({:?}", c.role);
                    match self.typed_value(&p.key) {
                        Some(crate::Value::Secret(_)) => line.push_str(", a secret"),
                        Some(crate::Value::Text(t)) => line.push_str(&format!(", holds \"{t}\"")),
                        Some(crate::Value::Number(n)) => line.push_str(&format!(", {n}")),
                        _ => {}
                    }
                    if let Some(list) = self.list(&p.key) {
                        let row = |i: &crate::components::ListItem| i.name.clone();
                        let rows: Vec<_> = list.items.iter().map(row).collect();
                        let at = rows.get(list.selected).cloned().unwrap_or_default();
                        line.push_str(&format!(", \"{at}\" of {rows:?}"));
                    }
                    if c.selected() {
                        line.push_str(", on");
                    }
                    if !c.enabled {
                        line.push_str(", disabled");
                    }
                    writeln!(out, "{line})")
                }
                _ => Ok(()),
            };
        }
    }
}
