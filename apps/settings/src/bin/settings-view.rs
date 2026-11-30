// SPDX-License-Identifier: GPL-3.0-or-later
//! Settings, the application (#1103 8z): installed as `/usr/lib/nidara/nidara-settings-native`,
//! the one path Config1 trusts as Settings, and started by `nidara-settings` or by D-Bus
//! activation of `org.nidara.Settings` (`entry`).
use nk::{AppWindow, Glyphs, Labels, WindowLook};
use nk_settings::{
    client::Client,
    entry::{self, Asked},
    exports::Exports,
    portal::Portal,
    view_settings::{Model, listed},
};
use nk_text::{FontSet, ParleyBackend};
use nk_wayland::{Application, Event, Frame, Material, Options, Result, Window, WindowBackground};
use std::{collections::HashMap, path::PathBuf, sync::Arc, time::Instant};
struct Settings {
    exports: Exports,
    portal: Portal,
    client: Client,
    model: Model,
    host: AppWindow,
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
    chooser: nk_settings::file_chooser::Chooser,
    choosing: u64,
    /// Whose icon the chooser is open for.
    icon_for: Option<nk_settings::view_settings::IconFor>,
    /// What `org.nidara.Settings` is asked: by the shell, or by a second start.
    requests: async_channel::Receiver<entry::Request>,
    /// Requests that came with a token, and their answers: answered once the window is
    /// raised, which it can be only after its first painted frame.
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
        if changed || self.model.selected() == Some(id) {
            return Ok(None);
        }
        let s = self.client.session();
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
                self.show(&format!("{}/{id}", nk_settings::applications::ICONS))?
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
                    self.show(&format!("{}/{id}", nk_settings::applications::ICONS))?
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
    /// Raises the window for the tokens waiting, once it has painted.
    fn raise(&mut self, window: &mut Window) -> Result<()> {
        // The first commit is the empty one that configures the window.
        if window.commits() < 2 {
            return Ok(());
        }
        if let Some(token) = self.startup_activation.take()
            && window.activate(token)? == nk_wayland::Activation::Unsupported
        {
            eprintln!("nidara-settings: the compositor has no xdg-activation");
        }
        for (mut request, answer) in std::mem::take(&mut self.raising) {
            let Some(token) = request.activation.take() else {
                continue;
            };
            request.respond(match window.activate(token) {
                Ok(_) => answer,
                Err(error) => format!("{answer}; not raised: {error}"),
            });
        }
        Ok(())
    }
    fn commit(&mut self, window: &mut Window) -> Result<()> {
        self.model.reconcile(&self.exports, self.client.session());
        let selected = self.model.selected().map(str::to_owned);
        if selected != self.shown {
            if self.shown.as_deref() == Some("display") {
                // Closing this dedicated Display1 connection also releases any preview.
                self.model.display = Default::default();
            }
            if self.shown.as_deref() == Some(nk_settings::audio::PAGE) {
                self.model.audio = Default::default();
            }
            if self.shown.as_deref() == Some("display") {
                for (request, _) in self.display_tokens.drain() {
                    window.cancel_activation_token(request);
                }
            }
            if matches!(
                self.shown.as_deref(),
                Some(nk_settings::network::PAGE | nk_settings::bluetooth::PAGE)
            ) {
                for (request, _) in self.prompt_tokens.drain() {
                    window.cancel_activation_token(request);
                }
            }
            if self.shown.as_deref() == Some(nk_settings::network::PAGE) {
                self.model.network = Default::default();
            }
            if self.shown.as_deref() == Some(nk_settings::bluetooth::PAGE) {
                // Closing its connection ends the discovery and visibility leases.
                self.model.bluetooth = Default::default();
            }
            let catalogue = nk_settings::applications::reads_catalogue;
            if catalogue(self.shown.as_deref()) && !catalogue(selected.as_deref()) {
                // Startup apps and its picker share one connection, closed when both are left.
                self.model.applications = Default::default();
            }
            if catalogue(selected.as_deref()) && !catalogue(self.shown.as_deref()) {
                self.model.applications.visit();
            }
            // Users and its people's pages share one worker, ended when both are left.
            let users = nk_settings::users::shown;
            if users(self.shown.as_deref()) && !users(selected.as_deref()) {
                self.model.users = Default::default();
            }
            if users(selected.as_deref()) && !users(self.shown.as_deref()) {
                self.model.users.visit();
            }
            if self.shown.as_deref() == Some(nk_settings::wallpaper_page::PAGE) {
                // Ends its Display1 connection and lets its pictures go.
                self.model.wallpaper = Default::default();
            }
            match selected.as_deref() {
                Some(nk_settings::network::PAGE) => self.model.network.visit(),
                Some(nk_settings::bluetooth::PAGE) => self.model.bluetooth.visit(),
                Some(nk_settings::audio::PAGE) => self.model.audio.visit(),
                Some("display") => self.model.display.visit(),
                Some("about") => self.model.about.visit(),
                Some(nk_settings::wallpaper_page::PAGE) => self.model.wallpaper.visit(),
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
            if self.model.selected() == Some(nk_settings::bar::PAGE) {
                self.host.set_pictures(self.model.bar_pictures.current(s));
            }
            if nk_settings::applications::reads_catalogue(self.model.selected()) {
                self.host.set_pictures(self.model.applications.pictures());
            }
            if nk_settings::users::shown(self.model.selected()) {
                self.host.set_pictures(self.model.users.pictures());
            }
            if self.model.selected() == Some(nk_settings::wallpaper_page::PAGE) {
                let tile = self.host.look().tokens.picture.grid.decode;
                self.host
                    .set_pictures(self.model.wallpaper.pictures(s, tile));
            }
        }
        let (m, e, s) = (&self.model, &self.exports, self.client.session());
        if self.dirty {
            self.host.show(m.page(&self.host, s, e)?);
            self.dirty = false;
        }
        // Build errors are checked above; the same immutable input is used for host retries.
        self.host.commit(window, |host| {
            m.page(host, s, e).expect("validated manifest page")
        })?;
        Ok(())
    }
    fn actions(
        &mut self,
        actions: Vec<nk::Activated>,
        window: &mut Window,
        serial: Option<u32>,
    ) -> Result<()> {
        self.dirty |= !actions.is_empty();
        for a in actions {
            let launcher = a.key.clone();
            let dragging = self.pointer_down && self.host.captured() == Some(&a.key);
            if self.model.selected() == Some("display") && a.action == "display:apply" {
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
                || self.model.selected() == Some(nk_settings::audio::PAGE)
                    && self.model.audio.activate(&a, dragging)
            {
                continue;
            }
            if self.model.selected() == Some(nk_settings::network::PAGE) {
                if nk_settings::network::Network::may_prompt(&a)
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
            if self.model.selected() == Some(nk_settings::bluetooth::PAGE) {
                if nk_settings::bluetooth::Bluetooth::may_prompt(&a)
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
            if self
                .model
                .activate(a, dragging, &mut self.client, &self.exports, Instant::now())?
            {
                self.host.to_top();
            }
            if let Some((key, initial)) = self.model.take_font_request() {
                self.choose_font(window, &launcher, &key, initial)?;
            }
            if let Some(whose) = self.model.take_icon_request() {
                self.choose_icon(whose)?;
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
        window: &mut Window,
        launcher: &nk::Key,
        request: nk_settings::users::Request,
    ) -> Result<()> {
        use nk::{DialogAnswer, DialogButton};
        use nk_settings::users::{Request, dialogs};
        if let Request::Photo = request {
            return self.choose_icon(nk_settings::view_settings::IconFor::Photo);
        }
        let (portal, e) = (&self.portal, &self.exports);
        let mut appearance = || -> Result<Option<(WindowLook, bool)>> {
            Ok(if portal.changed() {
                let a = portal.read()?;
                Some((WindowLook::load(e, &a)?, a.reduced_motion))
            } else {
                None
            })
        };
        let (model, client) = (&self.model, &self.client);
        let parent = |host: &AppWindow| {
            model
                .page(host, client.session(), e)
                .expect("validated manifest page")
        };
        match request {
            Request::Photo => {}
            Request::Frame(photo) => {
                let mut pictures = model.users.pictures();
                pictures.insert(dialogs::CROP_PICTURE.into(), photo.preview.clone());
                self.host.set_pictures(pictures);
                let mut frame = dialogs::Frame::new(e, &mut appearance, photo.size());
                let answer = self.host.run_dialog(
                    window,
                    launcher,
                    dialogs::Frame::spec(e)?,
                    &mut frame,
                    parent,
                );
                let crop = frame.crop;
                self.host.set_pictures(self.model.users.pictures());
                if answer? == DialogAnswer::Button("use".into()) {
                    self.model.users.framed(photo, crop);
                }
            }
            Request::OwnPassword => {
                let mut own = dialogs::OwnPassword::new(e, &mut appearance);
                self.host.run_dialog(
                    window,
                    launcher,
                    dialogs::OwnPassword::spec(e)?,
                    &mut own,
                    parent,
                )?;
            }
            Request::Password(uid) => {
                let Some(name) = model.users.person(uid).map(|p| p.name.clone()) else {
                    return Ok(());
                };
                let spec = dialogs::SetPassword::spec(e, &name)?;
                let Some(mut lent) = self.model.users.lend() else {
                    return Ok(());
                };
                let answer = {
                    let (model, client) = (&self.model, &self.client);
                    let mut set = dialogs::SetPassword::new(&mut lent, e, &mut appearance, uid);
                    self.host
                        .run_dialog(window, launcher, spec, &mut set, |host| {
                            model
                                .page(host, client.session(), e)
                                .expect("validated manifest page")
                        })
                };
                self.model.users.restore(lent);
                answer?;
            }
            Request::Add => {
                let spec = dialogs::AddUser::spec(e)?;
                let Some(mut lent) = self.model.users.lend() else {
                    return Ok(());
                };
                let answer = {
                    let (model, client) = (&self.model, &self.client);
                    let mut add = dialogs::AddUser::new(&mut lent, e, &mut appearance);
                    self.host
                        .run_dialog(window, launcher, spec, &mut add, |host| {
                            model
                                .page(host, client.session(), e)
                                .expect("validated manifest page")
                        })
                };
                self.model.users.restore(lent);
                answer?;
            }
            Request::Delete(uid) => {
                let Some(p) = model.users.person(uid).cloned() else {
                    return Ok(());
                };
                let alert = nk::Alert {
                    title: e
                        .text("settings.users.other.delete.confirm.title")?
                        .to_owned(),
                    message: e
                        .text("settings.users.other.delete.confirm.message")?
                        .replace("{0}", &p.name),
                    detail: Some(
                        e.text("settings.users.other.delete.confirm.detail")?
                            .replace("{0}", &p.user),
                    ),
                    countdown: None,
                    buttons: vec![
                        dialogs::button(e, "cancel", "settings.users.other.cancel", false, true)?,
                        DialogButton {
                            destructive: true,
                            ..dialogs::button(
                                e,
                                "delete",
                                "settings.users.other.delete",
                                false,
                                true,
                            )?
                        },
                    ],
                };
                let answer = self.host.run_alert(
                    window,
                    launcher,
                    alert,
                    || {
                        Ok(nk::DialogUpdate {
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
    /// The system menu's icon or an app's, from the portal's file chooser; the model writes
    /// the answer.
    fn choose_icon(&mut self, whose: nk_settings::view_settings::IconFor) -> Result<()> {
        use nk_settings::file_chooser::{Open, Operation, StartError};
        use nk_settings::view_settings::IconFor;
        // One chooser at a time: a second press while it is open does nothing.
        if self.chooser.pending() {
            return Ok(());
        }
        let e = &self.exports;
        let open = match &whose {
            IconFor::Bar => Open {
                parent: String::new(),
                title: e.text("settings.bar.change-icon")?.to_owned(),
                images_label: e.text("settings.bar.icon-custom")?.to_owned(),
                mimes: nk_settings::bar::ICON_IMAGES,
                current_folder: None,
                directory: false,
            },
            IconFor::Photo => Open {
                parent: String::new(),
                title: e.text("settings.users.avatar.pick")?.to_owned(),
                images_label: e.text("settings.users.avatar.filter")?.to_owned(),
                mimes: nk_settings::users::PHOTO_IMAGES,
                current_folder: None,
                directory: false,
            },
            IconFor::App(_) => Open {
                parent: String::new(),
                title: e.text("settings.apps.dialog.select-icon")?.to_owned(),
                images_label: e.text("settings.apps.filter.images")?.to_owned(),
                mimes: nk_settings::applications::ICON_IMAGES,
                current_folder: None,
                directory: false,
            },
            IconFor::Wallpaper => Open {
                parent: String::new(),
                title: e.text("settings.appearance.dialog.wallpaper")?.to_owned(),
                images_label: e.text("settings.appearance.filter.images")?.to_owned(),
                mimes: nk_settings::file_chooser::WALLPAPER_IMAGES,
                current_folder: None,
                directory: false,
            },
            IconFor::WallpaperFolder => Open {
                parent: String::new(),
                title: e.text("settings.wallpaper.folder.dialog")?.to_owned(),
                images_label: e.text("settings.appearance.filter.images")?.to_owned(),
                mimes: nk_settings::file_chooser::WALLPAPER_IMAGES,
                // Where it changes through now, when that is still a folder.
                current_folder: self
                    .client
                    .session()
                    .shown("wallpaper.rotateFolder")
                    .and_then(|v| v.as_text())
                    .map(PathBuf::from)
                    .filter(|p| p.is_absolute() && p.is_dir()),
                directory: true,
            },
        };
        self.choosing += 1;
        match self.chooser.start(
            &self.bus,
            Operation {
                mount: 1,
                request: self.choosing,
            },
            open,
        ) {
            Ok(()) => {
                self.icon_for = Some(whose);
                Ok(())
            }
            Err(StartError::Busy) => Ok(()),
            Err(StartError::Failed(e)) => Err(e),
        }
    }
    fn chosen_icon(&mut self) -> Result<()> {
        let current = nk_settings::file_chooser::Operation {
            mount: 1,
            request: self.choosing,
        };
        match self.chooser.poll(current) {
            Some(Ok(Some(path))) => {
                if let Some(whose) = self.icon_for.take() {
                    self.model
                        .icon_chosen(&whose, &path, &mut self.client, &self.exports)?;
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
        Ok(())
    }
    /// A font row's dialog, modal over the window; its answer is written by the model.
    fn choose_font(
        &mut self,
        window: &mut Window,
        launcher: &nk::Key,
        key: &str,
        initial: nk::FontChoice,
    ) -> Result<()> {
        let e = &self.exports;
        let t = |k: &str| e.text(k).map(str::to_owned);
        let title = if key == "appearance.monoFont" {
            "settings.appearance.mono-font"
        } else {
            "settings.appearance.interface-font"
        };
        let labels = nk::FontDialogLabels {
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
        };
        let (portal, model, client) = (&self.portal, &self.model, &self.client);
        let chosen = nk::FontDialog::new(initial)
            .labels(labels)
            .monospace_only(key == "appearance.monoFont")
            .choose(
                &mut self.host,
                window,
                launcher,
                || {
                    Ok(if portal.changed() {
                        let a = portal.read()?;
                        nk::DialogUpdate {
                            appearance: Some((WindowLook::load(e, &a)?, a.reduced_motion)),
                            ..Default::default()
                        }
                    } else {
                        nk::DialogUpdate::default()
                    })
                },
                |host| {
                    model
                        .page(host, client.session(), e)
                        .expect("validated manifest page")
                },
            )?;
        if let Some(choice) = chosen {
            self.model
                .font_chosen(key, &choice, &mut self.client, &self.exports)?;
        }
        self.dirty = true;
        Ok(())
    }
}
impl Application for Settings {
    fn window_controls(&self) -> bool {
        true
    }
    fn poll_interval_ms(&self) -> u32 {
        let ms = self
            .model
            .poll_interval_ms(Instant::now(), self.host.poll_interval_ms());
        if self.chooser.pending()
            || self.shown.as_deref() == Some(nk_settings::wallpaper_page::PAGE)
                && self.model.wallpaper.busy()
            || nk_settings::applications::reads_catalogue(self.shown.as_deref())
            || nk_settings::users::shown(self.shown.as_deref())
            || matches!(
                self.shown.as_deref(),
                Some(
                    "display"
                        | nk_settings::audio::PAGE
                        | nk_settings::network::PAGE
                        | nk_settings::bluetooth::PAGE
                )
            )
        {
            ms.min(200)
        } else {
            ms
        }
    }
    fn idle(&mut self, window: &mut Window) -> Result<()> {
        self.requests()?;
        let notices = self.client.poll();
        self.model.notices(&notices, &self.exports)?;
        if !notices.is_empty() {
            self.dirty = true;
            self.host.cancel_menu();
            self.commit(window)?;
        }
        if self.portal.changed() {
            self.dirty = true;
            let appearance = self.portal.read()?;
            self.host.set_look(
                WindowLook::load(&self.exports, &appearance)?,
                appearance.reduced_motion,
            );
        }
        self.dirty |= self.model.about.poll();
        self.dirty |= self.model.poll_region(&mut self.client, &self.exports)?;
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
        self.chosen_icon()?;
        let actions = self.host.idle()?;
        self.actions(actions, window, None)?;
        self.dirty |= self
            .model
            .flush(&mut self.client, &self.exports, Instant::now())?;
        self.commit(window)?;
        self.raise(window)
    }
    fn event(&mut self, event: Event, window: &mut Window) -> Result<()> {
        if matches!(event, Event::Wake) {
            self.requests()?;
            self.commit(window)?;
            return self.raise(window);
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
        self.model.notices(&notices, &self.exports)?;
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
                Some(nk_settings::network::PAGE) => {
                    self.dirty |= self.model.network.activate(&action, &self.exports, token);
                }
                Some(nk_settings::bluetooth::PAGE) => {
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
        self.raise(window)
    }
    fn paint(&mut self, frame: Frame) -> Result<Vec<u8>> {
        self.host.paint(frame)
    }
    fn material(&self) -> Option<Material> {
        self.host.material()
    }
    fn window_background(&self) -> Option<WindowBackground> {
        self.host.window_background()
    }
    fn committed(&mut self, commit: u64) {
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
        handed.extend([nk_settings::routing::ACTIVATION_ARG.to_owned(), t.clone()]);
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
    nk_settings::session::set_translator(Box::new(move |key| {
        catalogue.text(key).ok().map(str::to_owned)
    }));
    let portal = Portal::watch(&bus)?;
    let appearance = portal.read()?;
    let client = Client::start(bus.clone())?;
    let look = WindowLook::load(&exports, &appearance)?;
    let reference = std::env::var_os("NK_ICON_REFERENCE")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            let installed = PathBuf::from("/usr/share/icons/nidara");
            if installed.is_dir() {
                installed
            } else {
                PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets/icons/nidara")
            }
        });
    let title = exports.text("settings.native.application")?.to_owned();
    let labels = Labels {
        show_sidebar: exports.text("settings.window.sidebar-toggle")?.to_owned(),
        hide_sidebar: exports.text("settings.window.sidebar-toggle")?.to_owned(),
        back: exports.text("settings.nav.back")?.to_owned(),
        forward: exports.text("settings.nav.forward")?.to_owned(),
    };
    let host = AppWindow::new(
        look,
        labels,
        title.as_str(),
        Box::new(ParleyBackend::with_system_fonts(Arc::new(
            FontSet::discover_required()?,
        ))?),
        {
            let mut glyphs = Glyphs::new(nk_icons::Icons::new("", &[], &reference)?);
            let mark = nk_settings::bar::mark_path();
            match std::fs::read(&mark) {
                Ok(svg) => glyphs.add(nk_settings::bar::MARK, &svg)?,
                Err(e) => eprintln!(
                    "nidara-settings-view: no Nidara mark at {}: {e}",
                    mark.display()
                ),
            }
            glyphs
        },
        appearance.reduced_motion,
    );
    let size = nk_settings::exports::open_size(&exports)?;
    let mut settings = Settings {
        exports,
        portal,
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
