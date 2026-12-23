// SPDX-License-Identifier: GPL-3.0-or-later
//! Settings, the application (#1103 8z): installed as `/usr/bin/nidara-settings`, the one
//! path Config1 trusts as Settings, and started as that command or by D-Bus activation of
//! `org.nidara.Settings` (`entry`).
use nidara_settings::{
    client::Client,
    entry::{self, Asked},
    exports::Exports,
    view_settings::{IconFor, Model, listed},
    wallpaper_page::WALLPAPER_IMAGES,
};
use nk::{Glyphs, SidebarLabels, Window, WindowAppearance};
use nk_platform::file_chooser::{Chooser, FileQuestion, Operation, StartError};
use nk_text::{FontSet, ParleyBackend};
use nk_wayland::{
    Activation, Application, Event, Frame, Material, Options, Result, Surface, WindowBackground,
};
use std::{collections::HashMap, path::PathBuf, sync::Arc, time::Instant};

/// Preparation is local to the requested dialog. The modal runner still owns
/// errors from the parent and its Wayland connection once invoked.
fn dialog_options<T>(name: &str, options: Result<T>) -> Option<T> {
    options
        .map_err(|error| eprintln!("nidara-settings-view: could not prepare {name}: {error}"))
        .ok()
}

struct Settings {
    exports: Exports,
    appearance: WindowAppearance,
    client: Client,
    model: Model,
    host: Window,
    pointer_down: bool,
    display_tokens: HashMap<nk_wayland::TokenRequest, nk::Activated>,
    /// Network's and Bluetooth's actions waiting for a token for the shell's prompt.
    prompt_tokens: HashMap<nk_wayland::TokenRequest, nk::Activated>,
    ready: bool,
    dirty: bool,
    /// The page shown last: arriving on a page is what asks its slow facts again.
    shown: Option<String>,
    bus: zbus::blocking::Connection,
    /// An icon being chosen in the portal's file chooser: the system menu's, or an app's.
    chooser: Chooser,
    choosing: u64,
    /// Whose icon the chooser is open for.
    icon_for: Option<IconFor>,
    /// What `org.nidara.Settings` is asked: by the shell, or by a second start.
    requests: async_channel::Receiver<entry::Request>,
    /// Replies to requests with a token wait for the attempt to raise the painted window.
    raising: Vec<(entry::Request, String)>,
    /// The token this process was started with.
    startup_activation: Option<String>,
    /// The page this process was started for, shown once Config1 has answered.
    first: Option<Asked>,
}
impl Settings {
    /// Shows `id`, as its sidebar entry or a search result does; what to answer when this
    /// window does not draw it (as the GJS Settings answered).
    fn show(&mut self, id: &str) -> Result<Option<String>> {
        let page = nk::Activated {
            key: "settings/request".into(),
            action: format!("page:{id}"),
            value: None,
        };
        let changed =
            self.model
                .activate(page, false, &mut self.client, &self.exports, Instant::now())?;
        self.dirty |= changed;
        let s = self.client.session();
        if changed || self.model.selected() == Some(id) {
            return Ok(self
                .model
                .page(&self.host, s, &self.exports)
                .err()
                .map(|_| format!("page unavailable: {id}")));
        }
        let valid: Vec<&str> = (self.exports.pages.iter())
            .filter(|p| p.parent.is_none() && listed(p, s))
            .map(|p| p.id.as_str())
            .collect();
        Ok(Some(format!(
            "unknown page: {id} — valid: {}",
            valid.join(", ")
        )))
    }
    /// What was asked, once the pages drawn from Config1 are known.
    fn requests(&mut self) -> Result<()> {
        if !self.client.session().settled() {
            return Ok(());
        }
        let first = match self.first.take() {
            Some(Asked::Page(id)) => self.show(&id)?,
            Some(Asked::App(id)) => {
                self.show(&format!("{}/{id}", nidara_settings::applications::ICONS))?
            }
            _ => None,
        };
        if let Some(unknown) = first {
            eprintln!("nidara-settings: {unknown}");
        }
        while let Ok(request) = self.requests.try_recv() {
            let answer = match &request.asked {
                Asked::Open => None,
                Asked::Page(id) => self.show(id)?,
                Asked::App(id) => {
                    self.show(&format!("{}/{id}", nidara_settings::applications::ICONS))?
                }
                Asked::Query => {
                    request.respond(
                        "unsupported: this Settings has no queryUI; read its window through AT-SPI",
                    );
                    continue;
                }
            };
            let answer = answer.unwrap_or_else(|| "ok".into());
            if request.activation.is_some() {
                self.raising.push((request, answer));
            } else if answer == "ok" {
                request.respond("ok; no activation token, not raised");
            } else {
                request.respond(answer);
            }
        }
        Ok(())
    }
    /// Sends the waiting instance tokens once the window has painted and replies to each request.
    fn raise(&mut self, window: &mut Surface) {
        if !window.has_painted_frame() {
            return;
        }
        for (mut request, answer) in std::mem::take(&mut self.raising) {
            let Some(token) = request.activation.take() else {
                continue;
            };
            request.respond(match window.activate(token) {
                Ok(Activation::Requested) => answer,
                Ok(Activation::Unsupported) => {
                    format!("{answer}; not raised: the compositor has no xdg-activation")
                }
                Err(error) => format!("{answer}; not raised: {error}"),
            });
        }
    }
    fn commit(&mut self, window: &mut Surface) -> Result<()> {
        self.model.reconcile(&self.exports, self.client.session());
        let selected = self.model.selected().map(str::to_owned);
        if selected != self.shown {
            if self.shown.as_deref() == Some("display") {
                // Closing this dedicated Display1 connection also releases any preview.
                self.model.display = Default::default();
            }
            if self.shown.as_deref() == Some(nidara_settings::audio::PAGE) {
                self.model.audio = Default::default();
            }
            if self.shown.as_deref() == Some("display") {
                for (request, _) in self.display_tokens.drain() {
                    window.cancel_activation_token(request);
                }
            }
            if matches!(
                self.shown.as_deref(),
                Some(nidara_settings::network::PAGE | nidara_settings::bluetooth::PAGE)
            ) {
                for (request, _) in self.prompt_tokens.drain() {
                    window.cancel_activation_token(request);
                }
            }
            if self.shown.as_deref() == Some(nidara_settings::network::PAGE) {
                self.model.network = Default::default();
            }
            if self.shown.as_deref() == Some(nidara_settings::bluetooth::PAGE) {
                // Closing its connection ends the discovery and visibility leases.
                self.model.bluetooth = Default::default();
            }
            let catalogue = nidara_settings::applications::reads_catalogue;
            if catalogue(self.shown.as_deref()) && !catalogue(selected.as_deref()) {
                // Startup apps and its picker share one connection, closed when both are left.
                self.model.applications = Default::default();
            }
            if catalogue(selected.as_deref()) && !catalogue(self.shown.as_deref()) {
                self.model.applications.visit();
            }
            // Users and its people's pages share one worker, ended when both are left.
            let users = nidara_settings::users::shown;
            if users(self.shown.as_deref()) && !users(selected.as_deref()) {
                self.model.users = Default::default();
            }
            if users(selected.as_deref()) && !users(self.shown.as_deref()) {
                self.model.users.visit();
            }
            if self.shown.as_deref() == Some(nidara_settings::wallpaper_page::PAGE) {
                // Ends its Display1 connection and lets its pictures go.
                self.model.wallpaper = Default::default();
            }
            match selected.as_deref() {
                Some(nidara_settings::network::PAGE) => self.model.network.visit(),
                Some(nidara_settings::bluetooth::PAGE) => self.model.bluetooth.visit(),
                Some(nidara_settings::audio::PAGE) => self.model.audio.visit(),
                Some("display") => self.model.display.visit(),
                Some("about") => self.model.about.visit(),
                Some(nidara_settings::wallpaper_page::PAGE) => self.model.wallpaper.visit(),
                _ => {}
            }
            self.shown = selected;
            self.dirty = true;
        }
        if self.dirty {
            let s = self.client.session();
            if let Some(theme) = s.shown("appearance.iconTheme").and_then(|v| v.as_text()) {
                self.host.set_app_icon_theme(theme);
            }
            if self.model.selected() == Some(nidara_settings::bar::PAGE) {
                self.host.set_pictures(self.model.bar_pictures.current(s));
            }
            if nidara_settings::applications::reads_catalogue(self.model.selected()) {
                self.host.set_pictures(self.model.applications.pictures());
            }
            if nidara_settings::users::shown(self.model.selected()) {
                self.host.set_pictures(self.model.users.pictures());
            }
            if self.model.selected() == Some(nidara_settings::wallpaper_page::PAGE) {
                let tile = self.host.look().tokens.picture.grid.decode;
                self.host
                    .set_pictures(self.model.wallpaper.pictures(s, tile));
            }
        }
        let (m, e, s) = (&self.model, &self.exports, self.client.session());
        if self.dirty {
            self.host.show(m.page_or_unavailable(&self.host, s, e));
            self.dirty = false;
        }
        self.host
            .commit(window, |host| m.page_or_unavailable(host, s, e))?;
        Ok(())
    }
    fn actions(
        &mut self,
        actions: Vec<nk::Activated>,
        window: &mut Surface,
        serial: Option<u32>,
    ) -> Result<()> {
        self.dirty |= !actions.is_empty();
        for a in actions {
            let launcher = a.key.clone();
            let dragging = self.pointer_down && self.host.captured() == Some(&a.key);
            if self.model.selected() == Some("display")
                && nidara_settings::display::view::Display::previews(&a, dragging)
            {
                let target = Some(nk_platform::SESSION_PROMPT_APP_ID);
                let token = match serial {
                    Some(serial) => window.request_activation_token(serial, target),
                    None => window.request_focused_activation_token(target),
                };
                if let Ok(request) = token {
                    self.display_tokens.insert(request, a);
                    continue;
                }
            }
            if self.model.display_action(&a, dragging, &self.host, None)
                || self.model.selected() == Some(nidara_settings::audio::PAGE)
                    && self.model.audio.activate(&a, dragging)
            {
                continue;
            }
            if self.model.selected() == Some(nidara_settings::network::PAGE) {
                if nidara_settings::network::Network::may_prompt(&a)
                    && let Some(serial) = serial
                    && let Ok(request) = window
                        .request_activation_token(serial, Some(nk_platform::SESSION_PROMPT_APP_ID))
                {
                    self.prompt_tokens.insert(request, a);
                    continue;
                }
                if self.model.network.activate(&a, &self.exports, None) {
                    continue;
                }
            }
            if self.model.selected() == Some(nidara_settings::bluetooth::PAGE) {
                if nidara_settings::bluetooth::Bluetooth::may_prompt(&a)
                    && let Some(serial) = serial
                    && let Ok(request) = window
                        .request_activation_token(serial, Some(nk_platform::SESSION_PROMPT_APP_ID))
                {
                    self.prompt_tokens.insert(request, a);
                    continue;
                }
                if self.model.bluetooth.activate(&a, None) {
                    continue;
                }
            }
            match self
                .model
                .activate(a, dragging, &mut self.client, &self.exports, Instant::now())
            {
                Ok(true) => self.host.to_top(),
                Ok(false) => {}
                Err(error) => {
                    nk::diagnostics::warning(format!("Settings action {}: {error}", launcher.0));
                    continue;
                }
            }
            if let Some((key, initial)) = self.model.take_font_request() {
                self.choose_font(window, &launcher, &key, initial)?;
            }
            if let Some(initial) = self.model.take_accent_request() {
                self.choose_accent(window, &launcher, initial)?;
            }
            if let Some(whose) = self.model.take_icon_request() {
                self.choose_icon(whose);
            }
            if let Some(request) = self.model.users.take_request() {
                self.users_dialog(window, &launcher, request)?;
            }
        }
        Ok(())
    }
    /// What Users asked for: the file chooser for a photo, or one of its dialogs, modal over
    /// the window. What a dialog decides is the page's to ask of the accounts.
    fn users_dialog(
        &mut self,
        window: &mut Surface,
        launcher: &nk::Key,
        request: nidara_settings::users::Request,
    ) -> Result<()> {
        use nidara_settings::users::{Request, dialogs};
        use nk::assemblies::DialogAnswer;
        if let Request::Photo = request {
            self.choose_icon(IconFor::Photo);
            return Ok(());
        }
        let e = &self.exports;
        let appearance = &mut self.appearance;
        let mut appearance = || Ok(appearance.poll(e));
        let (model, client) = (&self.model, &self.client);
        let parent = |host: &Window| model.page_or_unavailable(host, client.session(), e);
        match request {
            Request::Photo => {}
            Request::Frame(photo) => {
                let Some(spec) = dialog_options("photo crop dialog", dialogs::Frame::spec(e))
                else {
                    return Ok(());
                };
                let mut pictures = model.users.pictures();
                pictures.insert(dialogs::CROP_PICTURE.into(), photo.preview.clone());
                self.host.set_pictures(pictures);
                let mut frame = dialogs::Frame::new(e, &mut appearance, photo.size());
                let answer = self
                    .host
                    .run_dialog(window, launcher, spec, &mut frame, parent);
                let crop = frame.crop;
                self.host.set_pictures(self.model.users.pictures());
                if answer? == DialogAnswer::Button("use".into()) {
                    self.model.users.framed(photo, crop);
                }
            }
            Request::OwnPassword => {
                let Some(spec) = dialog_options("password dialog", dialogs::OwnPassword::spec(e))
                else {
                    return Ok(());
                };
                let mut own = dialogs::OwnPassword::new(e, &mut appearance);
                self.host
                    .run_dialog(window, launcher, spec, &mut own, parent)?;
            }
            Request::Password(uid) => {
                let Some(name) = model.users.person(uid).map(|p| p.name.clone()) else {
                    return Ok(());
                };
                let Some(spec) =
                    dialog_options("password dialog", dialogs::SetPassword::spec(e, &name))
                else {
                    return Ok(());
                };
                let Some(mut lent) = self.model.users.lend() else {
                    return Ok(());
                };
                let answer = {
                    let (model, client) = (&self.model, &self.client);
                    let mut set = dialogs::SetPassword::new(&mut lent, e, &mut appearance, uid);
                    self.host
                        .run_dialog(window, launcher, spec, &mut set, |host| {
                            model.page_or_unavailable(host, client.session(), e)
                        })
                };
                self.model.users.restore(lent);
                answer?;
            }
            Request::Add => {
                let Some(spec) = dialog_options("add user dialog", dialogs::AddUser::spec(e))
                else {
                    return Ok(());
                };
                let Some(mut lent) = self.model.users.lend() else {
                    return Ok(());
                };
                let answer = {
                    let (model, client) = (&self.model, &self.client);
                    let mut add = dialogs::AddUser::new(&mut lent, e, &mut appearance);
                    self.host
                        .run_dialog(window, launcher, spec, &mut add, |host| {
                            model.page_or_unavailable(host, client.session(), e)
                        })
                };
                self.model.users.restore(lent);
                answer?;
            }
            Request::Delete(uid) => {
                let Some(p) = model.users.person(uid).cloned() else {
                    return Ok(());
                };
                let Some(alert) = dialog_options(
                    "delete user alert",
                    dialogs::delete_alert(e, &p.name, &p.user),
                ) else {
                    return Ok(());
                };
                let answer = self.host.run_alert(
                    window,
                    launcher,
                    alert,
                    || {
                        Ok(nk::assemblies::DialogUpdate {
                            appearance: appearance()?,
                            ..Default::default()
                        })
                    },
                    parent,
                )?;
                if answer == DialogAnswer::Button("delete".into()) {
                    self.model.users.delete(uid);
                }
            }
        }
        self.dirty = true;
        Ok(())
    }
    fn file_chooser_options(&self, whose: &IconFor) -> Result<FileQuestion> {
        let (title, images, mimes) = match whose {
            IconFor::Bar => (
                "settings.bar.change-icon",
                "settings.bar.icon-custom",
                nidara_settings::bar::ICON_IMAGES,
            ),
            IconFor::Photo => (
                "settings.users.avatar.pick",
                "settings.users.avatar.filter",
                nidara_settings::users::PHOTO_IMAGES,
            ),
            IconFor::App(_) => (
                "settings.apps.dialog.select-icon",
                "settings.apps.filter.images",
                nidara_settings::applications::ICON_IMAGES,
            ),
            IconFor::Wallpaper => (
                "settings.appearance.dialog.wallpaper",
                "settings.appearance.filter.images",
                WALLPAPER_IMAGES,
            ),
            IconFor::WallpaperFolder => (
                "settings.wallpaper.folder.dialog",
                "settings.appearance.filter.images",
                WALLPAPER_IMAGES,
            ),
        };
        let title = self.exports.text(title)?;
        let images = self.exports.text(images)?;
        if !matches!(whose, IconFor::WallpaperFolder) {
            return Ok(FileQuestion::open(title).types(images, mimes.iter().copied()));
        }
        let question = FileQuestion::folder(title).types(images, mimes.iter().copied());
        // Start the folder choice in the configured folder while it still exists.
        let now = self
            .client
            .session()
            .shown("wallpaper.rotateFolder")
            .and_then(|v| v.as_text())
            .map(PathBuf::from)
            .filter(|p| p.is_absolute() && p.is_dir());
        Ok(match now {
            Some(folder) => question.start_in(folder),
            None => question,
        })
    }

    /// Ask the portal for an icon, a photo, or a wallpaper file or folder.
    fn choose_icon(&mut self, whose: IconFor) {
        if self.chooser.pending() {
            return;
        }
        let Some(question) = dialog_options("file chooser", self.file_chooser_options(&whose))
        else {
            return;
        };
        self.choosing += 1;
        match self.chooser.start(
            &self.bus,
            Operation {
                mount: 1,
                request: self.choosing,
            },
            "",
            &question,
        ) {
            Ok(()) => self.icon_for = Some(whose),
            Err(StartError::Busy) => {}
            Err(StartError::Failed(e)) => {
                eprintln!("nidara-settings-view: could not start file chooser: {e}");
            }
        }
    }
    fn chosen_icon(&mut self) {
        let current = Operation {
            mount: 1,
            request: self.choosing,
        };
        match self.chooser.poll(current) {
            Some(Ok(Some(paths))) => {
                if let (Some(whose), Some(path)) = (self.icon_for.take(), paths.first()) {
                    self.model
                        .icon_chosen(&whose, path, &mut self.client, &self.exports);
                    self.dirty = true;
                }
            }
            Some(Ok(None)) => self.icon_for = None,
            None => {}
            Some(Err(e)) => {
                self.icon_for = None;
                eprintln!("nidara-settings-view: the icon chooser failed: {e}")
            }
        }
    }
    /// A font row's dialog, modal over the window; its answer is written by the model.
    fn choose_font(
        &mut self,
        window: &mut Surface,
        launcher: &nk::Key,
        key: &str,
        initial: nk::assemblies::FontChoice,
    ) -> Result<()> {
        let e = &self.exports;
        let t = |k: &str| e.text(k).map(str::to_owned);
        let title = if key == "appearance.monoFont" {
            "settings.appearance.mono-font"
        } else {
            "settings.appearance.interface-font"
        };
        let labels = (|| {
            Ok(nk::assemblies::FontDialogLabels {
                title: t(title)?,
                close: t("settings.window.close")?,
                cancel: t("settings.native.cancel")?,
                choose: t("settings.native.select")?,
                search: t("settings.native.font.search")?,
                clear_search: t("settings.native.font.clear")?,
                family: t("settings.native.font.families")?,
                style: t("settings.native.font.styles")?,
                size: t("settings.native.font.points")?,
                no_matches: t("settings.native.font.none")?,
                sample: t("settings.native.font.preview")?,
            })
        })();
        let Some(labels) = dialog_options("font chooser", labels) else {
            return Ok(());
        };
        let (appearance, model, client) = (&mut self.appearance, &self.model, &self.client);
        let chosen = nk::assemblies::FontDialog::new(initial)
            .labels(labels)
            .monospace_only(key == "appearance.monoFont")
            .choose(
                &mut self.host,
                window,
                launcher,
                || {
                    Ok(nk::assemblies::DialogUpdate {
                        appearance: appearance.poll(e),
                        ..Default::default()
                    })
                },
                |host| model.page_or_unavailable(host, client.session(), e),
            )?;
        if let Some(choice) = chosen
            && let Err(error) =
                self.model
                    .font_chosen(key, &choice, &mut self.client, &self.exports)
        {
            eprintln!("nidara-settings-view: could not apply font choice for {key}: {error}");
        }
        self.dirty = true;
        Ok(())
    }
}
impl Settings {
    /// The custom accent's dialog, modal over the window. Each colour chosen in it is written
    /// as it is chosen, so every window shows it; Cancel writes back what was there before.
    fn choose_accent(
        &mut self,
        window: &mut Surface,
        launcher: &nk::Key,
        initial: nk::Hsv,
    ) -> Result<()> {
        use nidara_settings::{Value, appearance::CUSTOM_ACCENT};
        use std::cell::RefCell;
        let e = &self.exports;
        let t = |k: &str| e.text(k).map(str::to_owned);
        let labels = (|| {
            Ok(nk::assemblies::ColorDialogLabels {
                title: t("settings.appearance.accent-custom-title")?,
                close: t("settings.window.close")?,
                cancel: t("settings.native.cancel")?,
                choose: t("settings.native.select")?,
                editor: nk::ColorEditorLabels {
                    area: t("settings.native.color.area")?,
                    saturation: t("settings.native.color.saturation")?,
                    brightness: t("settings.native.color.brightness")?,
                    hue: t("settings.native.color.hue")?,
                },
                hex: t("settings.native.color.hex")?,
            })
        })();
        let Some(labels) = dialog_options("colour chooser", labels) else {
            return Ok(());
        };
        let before = self
            .client
            .session()
            .shown(CUSTOM_ACCENT)
            .and_then(Value::as_text)
            .unwrap_or_default()
            .to_owned();
        let preview = self.model.custom_accent_editable(&self.client, e);
        // The dialog's three callbacks share the client: one reads it for the page under the
        // dialog, one writes the preview, one hands on what Config1 answered. Never at once.
        let client = RefCell::new(&mut self.client);
        let notices = RefCell::new(Vec::new());
        let (appearance, model) = (&mut self.appearance, &self.model);
        let chosen = nk::assemblies::ColorDialog::new(initial)
            .labels(labels)
            .choose(
                &mut self.host,
                window,
                launcher,
                || {
                    notices.borrow_mut().extend(client.borrow_mut().poll());
                    Ok(nk::assemblies::DialogUpdate {
                        appearance: appearance.poll(e),
                        ..Default::default()
                    })
                },
                |host| model.page_or_unavailable(host, client.borrow().session(), e),
                |color| {
                    if preview
                        && let Err(error) = client
                            .borrow_mut()
                            .apply(CUSTOM_ACCENT, Value::Text(color.hex()))
                    {
                        eprintln!("nidara-settings-view: could not preview the accent: {error:?}");
                    }
                },
            )?;
        let notices = notices.into_inner();
        self.model.notices(&notices, &self.exports);
        self.model
            .accent_chosen(chosen, &before, &mut self.client, &self.exports);
        self.dirty = true;
        Ok(())
    }
}
impl Application for Settings {
    fn take_startup_activation(&mut self) -> Option<String> {
        self.startup_activation.take()
    }

    fn window_controls(&self) -> bool {
        true
    }
    fn poll_interval_ms(&self) -> u32 {
        let ms = self
            .model
            .poll_interval_ms(Instant::now(), self.host.poll_interval_ms());
        if self.chooser.pending()
            || self.shown.as_deref() == Some(nidara_settings::wallpaper_page::PAGE)
                && self.model.wallpaper.busy()
            || nidara_settings::applications::reads_catalogue(self.shown.as_deref())
            || nidara_settings::users::shown(self.shown.as_deref())
            || matches!(
                self.shown.as_deref(),
                Some(
                    "display"
                        | nidara_settings::audio::PAGE
                        | nidara_settings::network::PAGE
                        | nidara_settings::bluetooth::PAGE
                )
            )
        {
            ms.min(200)
        } else {
            ms
        }
    }
    fn idle(&mut self, window: &mut Surface) -> Result<()> {
        self.requests()?;
        let notices = self.client.poll();
        self.model.notices(&notices, &self.exports);
        if !notices.is_empty() {
            self.dirty = true;
            self.host.cancel_menu();
            self.commit(window)?;
        }
        if let Some((look, reduced_motion)) = self.appearance.poll(&self.exports) {
            self.host.set_look(look, reduced_motion);
            self.dirty = true;
        }
        self.dirty |= self.model.about.poll();
        self.dirty |= self.model.poll_region(&mut self.client, &self.exports);
        self.dirty |= self.model.audio.poll();
        self.dirty |= self.model.network.poll();
        self.dirty |= self.model.bluetooth.poll();
        self.dirty |= self.model.poll_applications();
        self.dirty |= self.model.poll_users();
        self.dirty |= self.model.wallpaper.poll();
        if self.model.display.poll() {
            self.host.cancel_menu();
            self.dirty = true;
        }
        self.dirty |= self.model.tick(self.client.session());
        self.chosen_icon();
        let actions = self.host.idle()?;
        self.actions(actions, window, None)?;
        self.dirty |= self
            .model
            .flush(&mut self.client, &self.exports, Instant::now());
        self.commit(window)?;
        self.raise(window);
        Ok(())
    }
    fn event(&mut self, event: Event, window: &mut Surface) -> Result<()> {
        if matches!(event, Event::Wake) {
            self.requests()?;
            self.commit(window)?;
            self.raise(window);
            return Ok(());
        }
        if matches!(event, Event::PointerLeave | Event::Focus(false)) {
            self.dirty |= self.model.display.cancel_drag();
        }
        if let Event::Button {
            button: 0x110,
            pressed,
            ..
        } = &event
        {
            self.pointer_down = *pressed;
        }
        let notices = self.client.poll();
        self.model.notices(&notices, &self.exports);
        if !notices.is_empty() {
            self.dirty = true;
            self.host.cancel_menu();
            self.commit(window)?;
        }
        if self.model.audio.poll()
            | self.model.network.poll()
            | self.model.bluetooth.poll()
            | self.model.poll_applications()
            | self.model.poll_users()
            | self.model.wallpaper.poll()
        {
            self.dirty = true;
            self.commit(window)?;
        }
        let serial = match &event {
            Event::Button { serial, .. } => Some(*serial),
            Event::Key(key) => key.serial,
            _ => None,
        };
        let outcome = match &event {
            Event::ActivationToken { request, token } => Some((request, Some(token.clone()))),
            Event::ActivationTokenFailed { request, .. } => Some((request, None)),
            _ => None,
        };
        if let Some((request, token)) = outcome
            && let Some(action) = self.prompt_tokens.remove(request)
        {
            match self.model.selected() {
                Some(nidara_settings::network::PAGE) => {
                    self.dirty |= self.model.network.activate(&action, &self.exports, token);
                }
                Some(nidara_settings::bluetooth::PAGE) => {
                    self.dirty |= self.model.bluetooth.activate(&action, token);
                }
                _ => {}
            }
        }
        let display_token = match &event {
            Event::ActivationToken { request, token } => {
                Some((request, Some(token.clone().into_string())))
            }
            Event::ActivationTokenFailed { request, .. } => Some((request, None)),
            _ => None,
        };
        if let Some((request, token)) = display_token
            && let Some(action) = self.display_tokens.remove(request)
        {
            self.dirty |= self.model.display_action(&action, false, &self.host, token);
        }
        let (_, actions) = self.host.event(event, window)?;
        self.actions(actions, window, serial)?;
        self.commit(window)?;
        self.raise(window);
        Ok(())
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
    fn committed(&mut self, commit: u64) {
        // The visual inspector's private run reads each committed frame's Kit geometry.
        #[cfg(feature = "visual-inspector")]
        if std::env::var("NK_INSPECT_KIT").as_deref() == Ok("1")
            && std::env::var_os("NK_HARNESS_RUN").is_some()
            && let Some(page) = self.model.selected()
        {
            // Format in memory before writing to unbuffered stderr.
            let record = serde_json::json!({
                "pid": std::process::id(), "page": page,
                "commit": commit, "views": self.host.inspection_geometry()
            })
            .to_string();
            eprintln!("KIT_GEOMETRY {record}");
        }
        if !self.ready {
            eprintln!("SETTINGS_VIEW_READY commit={commit}");
            self.ready = true;
        }
    }
}
fn run(activation: Option<String>) -> Result<()> {
    let start = Instant::now();
    // The command line is a request's words: `page <id>`, `app <desktop-id>`, or nothing.
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (asked, token) = entry::asked(&args)?;
    // A launcher's token (the dock, Apps) came in the environment: a window already open is
    // the one it must raise, so it goes with the request handed over.
    let mut handed = args.clone();
    if token.is_none()
        && let Some(t) = &activation
    {
        handed.extend([
            nidara_settings::routing::ACTIVATION_ARG.to_owned(),
            t.clone(),
        ]);
    }
    let (waker, wake) = nk_wayland::wake_channel()?;
    let (bus, requests) = match entry::start(
        &handed,
        Box::new(move || {
            let _ = waker.wake();
        }),
    )? {
        entry::Started::Here(bus, requests) => (bus, requests),
        entry::Started::Handed => return Ok(()),
    };
    let exports = Exports::load(&Exports::root())?;
    let catalogue = Exports::load(&Exports::root())?;
    nidara_settings::session::set_translator(Box::new(move |key| {
        catalogue.text(key).ok().map(str::to_owned)
    }));
    let (appearance, look, reduced_motion) = WindowAppearance::start(&bus, &exports)?;
    let client = Client::start(bus.clone())?;
    let reference = nidara_settings::exports::icon_reference();
    let title = exports.text("settings.native.application")?.to_owned();
    let labels = SidebarLabels {
        show_sidebar: exports.text("settings.window.sidebar-toggle")?.to_owned(),
        hide_sidebar: exports.text("settings.window.sidebar-toggle")?.to_owned(),
        back: exports.text("settings.nav.back")?.to_owned(),
        forward: exports.text("settings.nav.forward")?.to_owned(),
    };
    let host = Window::new(
        look,
        title.as_str(),
        Box::new(ParleyBackend::with_system_fonts(Arc::new(
            FontSet::discover_required()?,
        ))?),
        {
            let mut glyphs = Glyphs::new(nk_icons::Icons::new("", &[], &reference)?);
            let mark = nidara_settings::bar::small_mark_path();
            match std::fs::read(&mark) {
                Ok(svg) => glyphs.add(nidara_settings::bar::MARK, &svg)?,
                Err(e) => eprintln!(
                    "nidara-settings-view: no Nidara mark at {}: {e}",
                    mark.display()
                ),
            }
            glyphs
        },
        reduced_motion,
    )
    .with_layout(nk::assemblies::SidebarLayout::new(labels));
    let size = nidara_settings::exports::open_size(&exports)?;
    let mut settings = Settings {
        exports,
        appearance,
        client,
        model: Model::default(),
        host,
        pointer_down: false,
        prompt_tokens: HashMap::new(),
        display_tokens: HashMap::new(),
        ready: false,
        dirty: true,
        shown: None,
        bus,
        chooser: Default::default(),
        choosing: 0,
        icon_for: None,
        requests,
        raising: Vec::new(),
        startup_activation: token.or(activation),
        first: Some(asked),
    };
    settings.host.show(settings.model.page(
        &settings.host,
        settings.client.session(),
        &settings.exports,
    )?);
    nk_wayland::run_woken(
        settings,
        Options {
            material: true,
            map: true,
            // The id the desktop entry and Hyalo's window rules know Settings by.
            app_id: "nidara-settings",
            title: Box::leak(title.to_owned().into_boxed_str()),
            size,
            require_material: None,
        },
        wake,
        start,
    )
}
fn main() {
    let activation = std::env::var_os("XDG_ACTIVATION_TOKEN");
    // SAFETY: this is the binary entry, before any bus, font, portal or worker
    // initialization: no other thread exists yet. Children never inherit the token.
    unsafe {
        std::env::remove_var("XDG_ACTIVATION_TOKEN");
    }
    let activation = activation.and_then(|v| v.into_string().ok());
    if let Err(error) = run(activation) {
        eprintln!("SETTINGS_VIEW_ERROR {error}");
        std::process::exit(1);
    }
}
