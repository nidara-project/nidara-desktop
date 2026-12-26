// SPDX-License-Identifier: LGPL-3.0-or-later
//! The window loop for a single page built from an application's model.

use crate::drag;
use crate::{
    Activated, Glyphs, Node, Space, Spacer, Window, WindowAppearance, WindowContent, WindowStyle,
};
use nk_platform::{
    exports::Exports,
    file_chooser::{Chooser, FileAnswer, FileQuestion, Operation, StartError},
};
use nk_text::{FontSet, ParleyBackend};
use nk_wayland::{
    Application, ControlsButtons, Event, ForeignParent, Frame, Material, Options, Result, Surface,
    TokenRequest, WindowBackground,
};
use std::{sync::Arc, time::Instant};
use zbus::blocking::Connection;

#[derive(Clone, Copy)]
enum PageSize {
    Resizable((u32, u32)),
    FitContent { width: u32, padding: Space },
}

/// Window identity, sizing policy and optional launch data for a single page.
pub struct WindowOptions<'a> {
    app_id: &'static str,
    title: &'a str,
    band_title: &'a str,
    size: PageSize,
    glyphs: Vec<(&'a str, &'a [u8])>,
    bus: Option<&'a Connection>,
    startup_token: Option<String>,
}

impl<'a> WindowOptions<'a> {
    /// A resizable window with the given initial logical size.
    pub fn new(app_id: &'static str, title: &'a str, size: (u32, u32)) -> Self {
        Self {
            app_id,
            title,
            band_title: title,
            size: PageSize::Resizable(size),
            glyphs: Vec::new(),
            bus: None,
            startup_token: None,
        }
    }

    /// A close-only window that fits its content within the compositor's bounds.
    /// The preferred logical width excludes one spacing token of padding per side.
    pub fn fit_content(app_id: &'static str, title: &'a str, width: u32, padding: Space) -> Self {
        Self {
            size: PageSize::FitContent { width, padding },
            ..Self::new(app_id, title, (width, 0))
        }
    }

    /// Change the visible band title independently of the compositor and reader title.
    pub fn band_title(mut self, title: &'a str) -> Self {
        self.band_title = title;
        self
    }

    /// Register an app-specific SVG alongside the standard interface glyphs.
    pub fn glyph(mut self, name: &'a str, svg: &'a [u8]) -> Self {
        self.glyphs.push((name, svg));
        self
    }

    /// Reuse an app's existing session bus connection.
    pub fn session_bus(mut self, bus: &'a Connection) -> Self {
        self.bus = Some(bus);
        self
    }

    /// Pass an owned launch token to the Kit's first-frame activation.
    pub fn startup_activation(mut self, token: Option<String>) -> Self {
        self.startup_token = token;
        self
    }
}

/// Keys that do in a window what one of its controls does.
#[derive(Clone, Debug, PartialEq)]
pub struct WindowShortcut {
    accelerator: String,
    action: String,
}
impl WindowShortcut {
    /// `accelerator` in GTK's syntax (`<Control>s`; those that do the same separated by
    /// spaces). `action` arrives at `WindowModel::activate` as a button's does, with no value.
    pub fn new(accelerator: impl Into<String>, action: impl Into<String>) -> Self {
        Self {
            accelerator: accelerator.into(),
            action: action.into(),
        }
    }
}

/// What `key` asks for among `shortcuts`. A repeat has no serial, and asks for nothing.
pub(crate) fn shortcut(shortcuts: &[WindowShortcut], key: &nk_wayland::Key) -> Option<Activated> {
    key.serial?;
    let found = shortcuts.iter().find(|s| key.matches(&s.accelerator))?;
    Some(Activated {
        key: "".into(),
        action: found.action.clone(),
        value: None,
    })
}

/// Whether `key`, pressed or held, is one of `shortcuts`.
pub(crate) fn is_shortcut(shortcuts: &[WindowShortcut], key: &nk_wayland::Key) -> bool {
    shortcuts.iter().any(|s| key.matches(&s.accelerator))
}

/// Content and actions for a window. Return true from an update to rebuild the page.
pub trait WindowModel {
    /// Choose a layout before the first page is built.
    fn configure_window(&self, window: Window) -> Window {
        window
    }

    /// The window's sidebar, when it has the layout for one
    /// (`nk::assemblies::SidebarLayout`): an `nk::SidebarList`.
    fn sidebar(&self, _look: &WindowStyle) -> Option<Node> {
        None
    }

    /// The title of what the page shows now, when it is not the window's own.
    fn title(&self) -> Option<String> {
        None
    }

    /// What the title band holds in place of the title, from the navigation to the window
    /// controls: a path, a search, a choice of view (`nk::HeaderCapsule`). It keeps the
    /// keyboard, the lists and the tooltips it has in the page, and the empty band between
    /// its pieces still moves the window. `title` is still the page's name for a reader.
    fn header(&self, _look: &WindowStyle) -> Option<Node> {
        None
    }

    /// What stays at the foot of the window, over the page that scrolls under it: its messages
    /// (`nk::ToastOverlay::foot`). Return it always, with or without a message, so one that
    /// goes is seen to go.
    fn foot(&self) -> Option<Node> {
        None
    }

    /// Supply navigation and band state around the page returned by content.
    fn decorate(&self, _look: &WindowStyle, _page: &mut WindowContent) {}

    /// Update responsive layout and animation state after the first configure.
    /// Called before committing a batch of actions or an idle frame.
    fn update_window(&mut self, _host: &mut Window, _size: (u32, u32), _reduced: bool) -> bool {
        false
    }

    /// Shorten the host's idle interval during animations or background work.
    fn poll_interval_ms(&self) -> u32 {
        u32::MAX
    }

    /// Optional commands pinned below the title band.
    fn menu_bar(&self) -> Option<crate::menu::Model> {
        None
    }
    /// The window's keyboard shortcuts, each with the action it stands for. The control with
    /// the focus answers first: one it takes (a field's Ctrl+A) never arrives here. Holding the
    /// keys does it once. A window with a shortcut on Escape is not closed by it.
    fn shortcuts(&self) -> Vec<WindowShortcut> {
        vec![]
    }
    /// The menu of what the secondary button is pressed on, or of the control with the keyboard
    /// (the Menu key, Shift+F10). `on` is the key of the control there, a list's for its rows,
    /// and empty on the page where there is none. A list has already chosen the row and `activate` heard it,
    /// so the menu is about what is chosen now. The command chosen arrives at `activate`, as a
    /// button's. Empty, as it is by default, no menu opens.
    ///
    /// ```ignore
    /// fn context_menu(&self, on: &nk::Key) -> Vec<nk::menu::Item> {
    ///     match on.0.as_str() {
    ///         "notes" => vec![nk::menu::Item::action("delete", "Delete", "delete")],
    ///         _ => vec![],
    ///     }
    /// }
    /// ```
    fn context_menu(&self, _on: &crate::Key) -> Vec<crate::menu::Item> {
        vec![]
    }
    fn content(&self, look: &WindowStyle) -> Node;
    fn activate(&mut self, action: Activated, activation: &mut ActivationRequest<'_>) -> bool;

    /// The compositor or an unhandled Escape asked to close. Keep the request to
    /// ask for confirmation, then accept or cancel it from an action or `poll`.
    /// Further requests wait for that answer. Dropping it cancels.
    /// An answer from a worker thread does not wake the window. The loop sees
    /// it on the next event or idle poll.
    fn close_requested(&mut self, request: crate::CloseRequest) {
        request.accept();
    }

    /// A question that stops the window until it is answered, with the control of the page
    /// that asked it: the focus returns there. With an empty key it returns to where it was,
    /// for a question no control asked (closing the window, a shortcut). The loop opens it as a modal window over this
    /// one once the page is committed, then calls `answered`. Return it from the state that
    /// waits for the answer, and None as soon as `answered` has taken it: it opens again
    /// while it is returned. An alert that cannot open answers `Cancel`.
    fn alert(&self) -> Option<(crate::Key, crate::dialogs::Alert)> {
        None
    }
    /// The answer to `alert`. The page is rebuilt after it.
    fn answered(&mut self, _answer: crate::dialogs::DialogAnswer) {}

    /// The dialog that is open over the window, if any: a ready-made one, or one of the app's
    /// own (`nk::WindowDialog`). It names the control that asked, as `alert` does, and takes
    /// its answer itself. Return it from the state that keeps it open, and None once
    /// answered: it opens again while it is returned. `poll` goes on being called meanwhile.
    ///
    /// ```ignore
    /// let about = nk::assemblies::About::new("Notes");
    /// self.about.then(|| about.over("about", |app: &mut App, _| app.about = false))
    /// ```
    fn dialog(&self) -> Option<crate::WindowDialog<Self>>
    where
        Self: Sized,
    {
        None
    }

    /// What dragging away from `from` carries, if anything: what a press on it reports (a
    /// list's row: the list's key and the row's index), already told to `activate`. A row of
    /// several chosen ones carries them all.
    fn drag(&self, _from: &Activated) -> Option<drag::Carried> {
        None
    }
    /// What letting go of what is dragged on `on` would do; None, nothing can be dropped
    /// there. `on` is what a press there reports, with an empty key where there is nothing.
    /// It is asked again as the pointer goes to something else, and what it is over is
    /// outlined.
    fn drop_over(&self, _on: &Activated, _over: &drag::Over<'_>) -> Option<drag::Take> {
        None
    }
    /// It was let go on `on`. True when it changes the page.
    fn dropped(&mut self, _on: Activated, _what: drag::Dropped) -> bool {
        false
    }

    /// The clipboard holds something else, in these types: whether there is something to paste
    /// here. It is told when it changes and the window has the keyboard, the app's own copies
    /// included. True when it changes the page.
    fn clipboard_changed(&mut self, _types: &[String]) -> bool {
        false
    }
    /// What `ActivationRequest::paste` asked for: the type it came in and its data. None when
    /// the clipboard has none of those types or could not be read. True when it changes the page.
    fn pasted(&mut self, _what: Option<(String, Vec<u8>)>) -> bool {
        false
    }

    /// The files the person is being asked for (`nk::FileQuestion`), if any: which to open, or
    /// where to save one. The desktop shows it over this window, which goes on working, then the
    /// loop calls `file_answered`. Return it from the state that waits for the answer; None
    /// before that withdraws it.
    fn file_question(&self) -> Option<FileQuestion> {
        None
    }
    /// The answer to `file_question`. The page is rebuilt after it.
    fn file_answered(&mut self, _answer: FileAnswer) {}

    /// Read any ready background results without blocking.
    fn poll(&mut self) -> bool {
        false
    }
}

/// A request to transfer focus from a user action to another app.
pub struct ActivationRequest<'a> {
    /// None in a story (`check::Story`): nothing leaves the app.
    pub(crate) window: Option<&'a mut Surface>,
    serial: Option<u32>,
    pending: &'a mut Option<PendingActivation>,
    focus: &'a mut Option<crate::Key>,
    clipboard: &'a mut ClipboardAsk,
}

/// What an action asked of the clipboard.
#[derive(Default)]
pub(crate) struct ClipboardAsk {
    /// Copied in a story, where there is no window to do it.
    pub(crate) copied: Option<Vec<(String, Vec<u8>)>>,
    pub(crate) paste: Option<Vec<String>>,
}

/// `model.activate` with no surface: where the focus goes, and what it asks of the clipboard.
pub(crate) fn activate_alone(
    model: &mut impl WindowModel,
    action: Activated,
) -> (Option<crate::Key>, ClipboardAsk) {
    let (mut pending, mut focus) = (None, None);
    let mut clipboard = ClipboardAsk::default();
    model.activate(
        action,
        &mut ActivationRequest {
            window: None,
            serial: None,
            pending: &mut pending,
            focus: &mut focus,
            clipboard: &mut clipboard,
        },
    );
    (focus, clipboard)
}

struct PendingActivation {
    request: TokenRequest,
    then: Box<dyn FnOnce(Option<String>)>,
}

impl ActivationRequest<'_> {
    /// Moves the keyboard to the control `key`, or to the first one inside it, on the page
    /// built after this action: what the user will go on with (the text of a note just made).
    pub fn focus(&mut self, key: impl Into<crate::Key>) {
        *self.focus = Some(key.into());
    }

    /// Copy text in response to a user action.
    pub fn try_copy(&mut self, text: String) -> Result<()> {
        match &mut self.window {
            Some(window) => window.try_copy(text),
            None => Ok(()),
        }
    }

    /// Copies something that is not only text, in each type another app may ask for, the one
    /// that says most first. With none, the clipboard is left empty: what was cut has gone.
    pub fn try_copy_data(&mut self, offers: Vec<(String, Vec<u8>)>) -> Result<()> {
        match &mut self.window {
            Some(window) => window.try_copy_data(offers),
            None => {
                self.clipboard.copied = Some(offers);
                Ok(())
            }
        }
    }

    /// Reads what was copied, here or in another app, in the first of `types` it has.
    /// `WindowModel::pasted` is told once.
    pub fn paste(&mut self, types: &[&str]) {
        self.clipboard.paste = Some(types.iter().map(|t| (*t).into()).collect());
    }

    /// Run `then` with a compositor-issued token, or with None on failure.
    /// While a request is pending, repeat actions leave it in place.
    pub fn request(&mut self, app_id: &str, then: impl FnOnce(Option<String>) + 'static) {
        let Some(window) = &mut self.window else {
            return then(None);
        };
        if self.pending.is_some() || window.is_closed() {
            return;
        }
        let target = Some(app_id);
        let token = match self.serial {
            Some(serial) => window.request_activation_token(serial, target),
            None => window.request_focused_activation_token(target),
        };
        match token {
            Ok(request) => {
                *self.pending = Some(PendingActivation {
                    request,
                    then: Box::new(then),
                });
            }
            Err(_) => then(None),
        }
    }
}

impl WindowOptions<'_> {
    pub(crate) fn heading(&self) -> &str {
        self.band_title
    }
    /// The size asked for; a height of 0 follows the content.
    pub(crate) fn asked_size(&self) -> (u32, u32) {
        match self.size {
            PageSize::Resizable(size) => size,
            PageSize::FitContent { width, .. } => (width, 0),
        }
    }
    /// The interface glyphs, and the app's own.
    pub(crate) fn icons(&self) -> std::result::Result<Glyphs, String> {
        let mut glyphs = Glyphs::new(nk_icons::Icons::nidara()?);
        for &(name, svg) in &self.glyphs {
            glyphs.add(name, svg)?;
        }
        Ok(glyphs)
    }
}

/// Run a window with the Kit's appearance and window lifecycle.
/// Unhandled Escape asks the model to close, accepted by default.
pub fn run_window<Model: WindowModel>(
    options: WindowOptions<'_>,
    init: impl FnOnce(&Exports) -> Result<Model>,
) -> Result<()> {
    run_page(options, init, None)
}

pub(crate) fn run_page<Model: WindowModel>(
    options: WindowOptions<'_>,
    init: impl FnOnce(&Exports) -> Result<Model>,
    child: Option<crate::auxiliary::Child>,
) -> Result<()> {
    let start = Instant::now();
    let exports = Exports::load(&Exports::root())?;
    let bus = match options.bus {
        Some(bus) => bus.clone(),
        None => Connection::session().map_err(|error| error.to_string())?,
    };
    let (appearance, look, reduced_motion) = WindowAppearance::start(&bus, &exports)?;
    let glyphs = options.icons()?;
    let host = Window::new(
        look,
        options.title,
        Box::new(ParleyBackend::with_system_fonts(Arc::new(
            FontSet::discover_required()?,
        ))?),
        glyphs,
        reduced_motion,
    );
    let model = init(&exports)?;
    let mut host = model.configure_window(host);
    host.set_menu_bar(model.menu_bar());
    let page = page(options.band_title, &model, host.look());
    let initial_size = match options.size {
        PageSize::Resizable(size) => size,
        PageSize::FitContent { width, padding } => {
            host.fit_size(&page.content, width, padding, (0, 0), 1.)
        }
    };
    host.show(page);

    let mut app = WindowLoop {
        inbox: None,
        bus,
        files: Chooser::default(),
        files_asked: 0,
        host,
        exports,
        appearance,
        band_title: options.band_title,
        model,
        size: options.size,
        requested_size: initial_size,
        startup_token: options.startup_token,
        activation: None,
        focus: None,
        clipboard: vec![],
        dirty: false,
        configured: false,
        reduced_motion,
    };
    let options = Options {
        app_id: options.app_id,
        title: options.title,
        size: initial_size,
        material: true,
        map: true,
        require_material: None,
    };
    if let Some(child) = child {
        app.inbox = Some(child.inbox);
        nk_wayland::run_auxiliary(app, options, child.parent, child.wake)
    } else {
        nk_wayland::run(app, options, start)
    }
}

pub(crate) fn page(title: &str, model: &impl WindowModel, look: &WindowStyle) -> WindowContent {
    let mut page = WindowContent {
        sidebar: model
            .sidebar(look)
            .unwrap_or_else(|| Spacer::new("single-page/no-sidebar").into()),
        content: model.content(look),
        title: model.title().unwrap_or_else(|| title.into()),
        header: model.header(look),
        can_back: false,
        can_forward: false,
        foot: model.foot(),
    };
    model.decorate(look, &mut page);
    page
}

struct WindowLoop<'a, Model> {
    inbox: Option<crate::auxiliary::Inbox>,
    bus: Connection,
    files: Chooser,
    /// How many file questions this window has asked: an answer is only the last one's.
    files_asked: u64,
    host: Window,
    exports: Exports,
    appearance: WindowAppearance,
    band_title: &'a str,
    model: Model,
    size: PageSize,
    requested_size: (u32, u32),
    startup_token: Option<String>,
    activation: Option<PendingActivation>,
    focus: Option<crate::Key>,
    /// The types the clipboard had when the model was last told.
    clipboard: Vec<String>,
    dirty: bool,
    configured: bool,
    reduced_motion: bool,
}

impl<Model: WindowModel> WindowLoop<'_, Model> {
    fn actions(&mut self, actions: Vec<Activated>, serial: Option<u32>, window: &mut Surface) {
        let mut clipboard = ClipboardAsk::default();
        let mut activation = ActivationRequest {
            window: Some(window),
            serial,
            pending: &mut self.activation,
            focus: &mut self.focus,
            clipboard: &mut clipboard,
        };
        for action in actions {
            self.dirty |= self.model.activate(action, &mut activation);
        }
        if let Some(types) = clipboard.paste
            && window.paste_data(&types).is_err()
        {
            self.dirty |= self.model.pasted(None);
        }
    }

    /// What the pointer drags out of the window or over it.
    fn drags(&mut self, window: &mut Surface) {
        if let Some(from) = self.host.drag_asked() {
            let carried = self.model.drag(from);
            self.host.start_drag(carried, window);
        }
        if let Some((on, over)) = self.host.drop_asked() {
            let take = self.model.drop_over(on, &over);
            self.host.answer_drop(take, window);
        }
        if let Some((on, what)) = self.host.take_dropped() {
            self.dirty |= self.model.dropped(on, what);
        }
    }

    fn refresh_page(&mut self, window: &mut Surface) -> bool {
        self.dirty = false;
        self.host.set_menu_bar(self.model.menu_bar());
        let page = page(self.band_title, &self.model, self.host.look());
        let mut resized = false;
        if let PageSize::FitContent { width, padding } = self.size {
            let size = self.host.fit_size(
                &page.content,
                width,
                padding,
                window.configure_bounds(),
                window.scale(),
            );
            if size != self.requested_size || size != window.size() {
                match window.set_fixed_size(size) {
                    Ok(changed) => {
                        self.requested_size = size;
                        resized = changed;
                    }
                    Err(error) => crate::diagnostics::warning(format!(
                        "single-page window could not apply its content size: {error}"
                    )),
                }
            }
        }
        self.host.show(page);
        resized
    }

    fn refresh_if_dirty(&mut self, window: &mut Surface) -> Result<()> {
        if self.dirty && self.refresh_page(window) {
            let (_, actions) = self.host.event(Event::Configure, window)?;
            self.actions(actions, None, window);
        }
        Ok(())
    }

    fn commit(&mut self, window: &mut Surface) -> Result<()> {
        if self.configured {
            self.dirty |=
                self.model
                    .update_window(&mut self.host, window.size(), self.reduced_motion);
        }
        self.refresh_if_dirty(window)?;
        if let Some(key) = self.focus.take() {
            self.host.focus_first_under(key);
        }
        let (title, model) = (self.band_title, &self.model);
        self.host
            .commit(window, |host| page(title, model, host.look()))
    }

    /// Shows the model's file question, or hands it the answer once there is one.
    fn ask_files(&mut self, window: &mut Surface) -> Result<()> {
        if !self.configured || window.is_closed() {
            return Ok(());
        }
        let question = self.model.file_question();
        let asked = |request| Operation { mount: 1, request };
        let answer = match (question, self.files.pending()) {
            (None, pending) => {
                if pending {
                    self.files.cancel();
                }
                return Ok(());
            }
            (Some(_), true) => match self.files.poll(asked(self.files_asked)) {
                None => return Ok(()),
                Some(Ok(Some(paths))) => FileAnswer::Chosen(paths),
                Some(Ok(None)) => FileAnswer::Cancelled,
                Some(Err(e)) => FileAnswer::Failed(e),
            },
            (Some(question), false) => {
                let parent = match window.portal_parent()? {
                    ForeignParent::Pending => return Ok(()),
                    ForeignParent::Unsupported => "",
                    ForeignParent::Ready(parent) => parent,
                };
                self.files_asked += 1;
                let asked = asked(self.files_asked);
                match self.files.start(&self.bus, asked, parent, &question) {
                    // Busy: another window of the app is asking. This one waits its turn.
                    Ok(()) | Err(StartError::Busy) => return Ok(()),
                    Err(StartError::Failed(e)) => FileAnswer::Failed(e),
                }
            }
        };
        if let FileAnswer::Failed(error) = &answer {
            crate::diagnostics::warning(format!("a file question failed: {error}"));
        }
        self.model.file_answered(answer);
        self.dirty = true;
        self.commit(window)
    }

    fn ask(&mut self, window: &mut Surface) -> Result<()> {
        if !self.configured || window.is_closed() {
            return Ok(());
        }
        let Some((launcher, alert)) = self.model.alert() else {
            return Ok(());
        };
        let (title, model) = (self.band_title, &self.model);
        let (appearance, exports) = (&mut self.appearance, &self.exports);
        let reduced_motion = &mut self.reduced_motion;
        let answer = self.host.run_alert(
            window,
            &launcher,
            alert,
            || {
                let appearance = appearance.poll(exports);
                if let Some((_, reduced)) = &appearance {
                    *reduced_motion = *reduced;
                }
                Ok(crate::dialogs::DialogUpdate {
                    appearance,
                    ..Default::default()
                })
            },
            |host| page(title, model, host.look()),
        )?;
        if window.is_closed() {
            return Ok(());
        }
        self.model.answered(answer);
        self.dirty = true;
        self.commit(window)
    }

    /// The dialog the model has open, over the committed page.
    fn open_dialog(&mut self, window: &mut Surface) -> Result<()> {
        if !self.configured || window.is_closed() {
            return Ok(());
        }
        let Some(dialog) = self.model.dialog() else {
            return Ok(());
        };
        let title = self.band_title;
        let (appearance, exports) = (&mut self.appearance, &self.exports);
        let reduced_motion = &mut self.reduced_motion;
        let model = crate::DialogModel::new(&mut self.model);
        let launcher = dialog.launcher.clone();
        dialog.run(crate::DialogHost {
            host: &mut self.host,
            window,
            launcher: &launcher,
            updates: &mut || {
                let appearance = appearance.poll(exports);
                if let Some((_, reduced)) = &appearance {
                    *reduced_motion = *reduced;
                }
                Ok(crate::dialogs::DialogUpdate {
                    appearance,
                    parent_changed: model.poll(),
                    ..Default::default()
                })
            },
            page: &mut |host| model.read(|m| page(title, m, host.look())),
            model: &model,
            close: exports.text("settings.window.close").unwrap_or("Close"),
        })?;
        self.dirty = true;
        self.commit(window)
    }
}

impl<Model: WindowModel> Application for WindowLoop<'_, Model> {
    fn close_requested(&mut self, request: crate::CloseRequest, _: &mut Surface) -> Result<()> {
        self.model.close_requested(request);
        self.dirty = true;
        Ok(())
    }

    fn window_controls(&self) -> bool {
        true
    }

    fn window_control_buttons(&self) -> ControlsButtons {
        match self.size {
            PageSize::Resizable(_) => ControlsButtons::All,
            PageSize::FitContent { .. } => ControlsButtons::Close,
        }
    }

    fn initial_size_limits(&self) -> Option<((u32, u32), (u32, u32))> {
        matches!(self.size, PageSize::FitContent { .. })
            .then_some((self.requested_size, self.requested_size))
    }

    fn take_startup_activation(&mut self) -> Option<String> {
        self.startup_token.take()
    }

    fn poll_interval_ms(&self) -> u32 {
        let files = match self.model.file_question() {
            Some(_) => 50,
            None => u32::MAX,
        };
        self.host
            .poll_interval_ms()
            .min(self.model.poll_interval_ms())
            .min(files)
    }

    fn idle(&mut self, window: &mut Surface) -> Result<()> {
        if let Some(inbox) = &self.inbox {
            if inbox.dispatch(window) {
                window.request_close(self)?;
            }
            if window.is_closed() {
                return Ok(());
            }
        }
        if let Some((look, reduced_motion)) = self.appearance.poll(&self.exports) {
            self.reduced_motion = reduced_motion;
            self.host.set_look(look, reduced_motion);
            self.dirty = true;
        }
        self.dirty |= self.model.poll();
        if self.clipboard != window.clipboard_types() {
            self.clipboard = window.clipboard_types().to_vec();
            self.dirty |= self.model.clipboard_changed(&self.clipboard);
        }
        self.refresh_if_dirty(window)?;
        let actions = self.host.idle()?;
        self.actions(actions, None, window);
        self.drags(window);
        self.commit(window)?;
        self.ask_files(window)?;
        self.ask(window)?;
        self.open_dialog(window)
    }

    fn event(&mut self, event: Event, window: &mut Surface) -> Result<()> {
        if window.is_closed() {
            return Ok(());
        }
        self.configured |= matches!(event, Event::Configure);
        if matches!(event, Event::Configure | Event::PreferredScale(_))
            && matches!(self.size, PageSize::FitContent { .. })
        {
            self.refresh_page(window);
        }
        let (serial, escape) = match &event {
            Event::Button { serial, .. } => (Some(*serial), false),
            Event::Key(key) => (
                key.serial,
                key.sym == 0xff1b && !is_shortcut(&self.model.shortcuts(), key),
            ),
            _ => (None, false),
        };
        if let Some(pending) = &self.activation {
            let token = match &event {
                Event::ActivationToken { request, token } if *request == pending.request => {
                    Some(Some(token.clone().into_string()))
                }
                Event::ActivationTokenFailed { request, .. } if *request == pending.request => {
                    Some(None)
                }
                _ => None,
            };
            if let Some(token) = token
                && let Some(pending) = self.activation.take()
            {
                (pending.then)(token);
            }
        }
        let asked = match &event {
            Event::Key(key) => shortcut(&self.model.shortcuts(), key),
            _ => None,
        };
        let event = match event {
            Event::PasteData { mime, data } => {
                self.dirty |= self.model.pasted(data.map(|data| (mime, data)));
                return self.commit(window);
            }
            event => event,
        };
        if self.clipboard != window.clipboard_types() {
            self.clipboard = window.clipboard_types().to_vec();
            self.dirty |= self.model.clipboard_changed(&self.clipboard);
        }
        let (taken, mut actions) = self.host.event(event, window)?;
        if escape && !taken {
            return window.request_close(self);
        }
        if !taken {
            actions.extend(asked);
        }
        self.actions(actions, serial, window);
        if let Some(on) = self.host.context_asked() {
            let rows = self.model.context_menu(on);
            self.host.show_context_menu(rows);
        }
        self.drags(window);
        self.commit(window)?;
        self.ask_files(window)?;
        self.ask(window)?;
        self.open_dialog(window)
    }

    fn paint(&mut self, frame: Frame) -> Result<nk_wayland::Painted> {
        self.host.paint(frame)
    }

    fn material(&self) -> Option<Material> {
        self.host.material()
    }

    fn window_background(&self) -> Option<WindowBackground> {
        self.host.window_background()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_shortcut_asks_for_its_action_once_however_long_it_is_held() {
        let shortcuts = [
            WindowShortcut::new("<Control>n", "new"),
            WindowShortcut::new("<Control>s", "save"),
        ];
        let mut key = nk_wayland::Key {
            serial: Some(7),
            sym: 0x73,
            text: String::new(),
            shift: false,
            ctrl: true,
            alt: false,
        };
        assert_eq!(shortcut(&shortcuts, &key).unwrap().action, "save");
        key.serial = None;
        assert!(shortcut(&shortcuts, &key).is_none());
    }
}
