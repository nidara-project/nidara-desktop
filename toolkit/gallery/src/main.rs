// SPDX-License-Identifier: LGPL-3.0-or-later
//! nk-gallery: the kit's gallery (VIEW.md §13.3, #1079), as gtk4-widget-factory is GTK's. A
//! component exists in the kit once it has a page here, in each of its states, built with the
//! kit alone. It is also the reference for an application on nk-view (§13.2): the window is
//! the kit's (`Window`); the app keeps its model, builds its page from it, and acts on what
//! the window gives back.
mod chooser_page;
mod code;
mod dialogs;
mod document;
mod drawing_page;
mod examples;
mod files;
mod hipstapaper;
mod inspector;
mod layer_panel;
mod map_page;
mod one_page;
mod pages;
mod plain_notes;
mod popover_page;
mod shortcut_page;
mod table_page;
mod tabs_page;
mod tooltip_page;

use nk::assemblies::SidebarLayout;
use nk::shell::prelude::*;
use nk::{Activated, Glyphs, SidebarLabels, Window, WindowContent, WindowStyle};
use nk_platform::{exports::Exports, portal::Portal};
use nk_text::{FontSet, ParleyBackend};
use nk_wayland::{Application, Event, Frame, Material, Options, Result, Surface, WindowBackground};
use pages::{Catalogue, Model, PAGES};
use std::{sync::Arc, time::Instant};

struct Gallery {
    exports: Exports,
    portal: Portal,
    window: Window,
    catalogue: Catalogue,
    colors: Vec<(String, nk_render::Color)>,
    model: Model,
    /// The pages visited, and where in them back and forward stand.
    history: Vec<usize>,
    at: usize,
    ready: bool,
    /// A page change waiting for its first commit, which the check screenshots.
    announce: Option<&'static str>,
    inert: bool,
    fault: Option<String>,
    paste_replies: usize,
    dialog_request: Option<(nk::Key, String)>,
    system_dialog: Option<
        std::sync::mpsc::Receiver<std::result::Result<nk::assemblies::DialogAnswer, String>>,
    >,
    samples: std::collections::HashMap<String, std::thread::JoinHandle<()>>,
    inspector: nk::AuxiliaryWindow,
    inspected_page: Arc<std::sync::atomic::AtomicUsize>,
    inspector_focus: Option<nk_wayland::TokenRequest>,
}

impl Gallery {
    /// The app supplies data; Window owns rebuild scheduling and convergence.
    fn page(
        host: &Window,
        model: &Model,
        catalogue: &Catalogue,
        colors: &[(String, nk_render::Color)],
        at: usize,
        history_len: usize,
    ) -> WindowContent {
        let look = host.look();
        let v = pages::view(
            model,
            catalogue,
            &look.types,
            &pages::Measures {
                look,
                content_width: look.frame.content,
                dropdown: &look.tokens.dropdown,
                tile: &look.tokens.tile(),
                notification: &look.tokens.notification(),
                icon_grid: &look.tokens.icon_grid(),
                picture: &look.tokens.picture,
                colors,
                files_window: host
                    .scroll_window(&nk::assemblies::FileList::scroll_key(&model.files.key())),
                row_height: look.tokens.row_height,
                list_window: host.scroll_window(&nk::ListView::scroll_key(&"ll/live".into())),
                disabled_list_window: host
                    .scroll_window(&nk::ListView::scroll_key(&"ll/disabled".into())),
                bookmarks_window: host
                    .scroll_window(&nk::Table::scroll_key(&table_page::BOOKMARKS_KEY.into())),
                folders_window: host
                    .scroll_window(&nk::Table::scroll_key(&table_page::FOLDERS_KEY.into())),
            },
        );
        WindowContent {
            sidebar: v.sidebar,
            content: v.content,
            title: v.title.into(),
            header: None,
            can_back: at > 0,
            can_forward: at + 1 < history_len,
            foot: None,
        }
    }
    fn rebuild(&mut self) {
        let page = Self::page(
            &self.window,
            &self.model,
            &self.catalogue,
            &self.colors,
            self.at,
            self.history.len(),
        );
        self.window.set_menu_bar(pages::menu_bar(&self.model));
        self.window.show(page);
    }
    fn commit(&mut self, window: &mut Surface) -> Result<()> {
        let (model, catalogue, colors, at, history_len) = (
            &self.model,
            &self.catalogue,
            &self.colors,
            self.at,
            self.history.len(),
        );
        self.window.commit(window, |host| {
            Self::page(host, model, catalogue, colors, at, history_len)
        })?;
        if let Some((key, kind)) = self.dialog_request.take() {
            self.open_modal(window, key, &kind)?;
        }
        Ok(())
    }

    /// What an activation asks of the model.
    /// What the drag page gives and takes.
    fn drags(&mut self, window: &mut Surface) {
        const TEXT: &str = "text/plain";
        if let Some(from) = self.window.drag_asked() {
            let carried = pages::carried(&from.key);
            self.window.start_drag(carried, window);
        }
        if let Some((on, over)) = self.window.drop_asked() {
            // Only its own: a text from elsewhere is none of its things.
            let ours = over.data(TEXT).is_some() && pages::dropped_in(&on.key).is_some();
            let take = ours.then(|| nk::drag::Take::moving(TEXT));
            self.window.answer_drop(take, window);
        }
        if let Some((on, what)) = self.window.take_dropped() {
            let thing = String::from_utf8(what.data).ok();
            let thing = thing.and_then(|t| t.parse::<usize>().ok());
            if let Some(thing) = thing.and_then(|i| self.model.boxed.get_mut(i)) {
                *thing = pages::dropped_in(&on.key);
                self.show(self.model.page);
            }
        }
    }
    fn activated(&mut self, a: Activated, window: &mut Surface) {
        let action = a.action.as_str();
        if let Some(id) = action.strip_prefix("page:") {
            if let Some(i) = PAGES.iter().position(|(p, _, _)| *p == id) {
                self.go(i);
            }
            return;
        }
        match action {
            SidebarLayout::BACK if self.at > 0 => {
                self.at -= 1;
                return self.show(self.history[self.at]);
            }
            SidebarLayout::FORWARD if self.at + 1 < self.history.len() => {
                self.at += 1;
                return self.show(self.history[self.at]);
            }
            SidebarLayout::BACK | SidebarLayout::FORWARD => return,
            _ => {}
        }
        // The check's control (scripts/ci/nk-gallery-check.py): the samples stop answering.
        if self.inert {
            eprintln!("CONTROL_APPLIED inert");
            return;
        }
        if let Some(nk::Value::Index(i)) = &a.value {
            if a.key.0 == format!("sw/live/g/{i}") {
                self.model.accent = *i;
                return self.rebuild();
            }
            if a.key.0 == format!("sg/live/g/{i}") {
                self.model.size = *i;
                return self.rebuild();
            }
            if a.key.0 == format!("dk/switch/{i}") {
                self.model.deck = *i;
                return self.rebuild();
            }
            if a.key.0 == format!("ck/live/r{i}/mark") {
                self.model.choice = *i;
                return self.rebuild();
            }
        }
        if let Some(i) = action.strip_prefix("shows:").and_then(|i| i.parse().ok()) {
            self.model.shows = i;
            return self.rebuild();
        }
        if let Some(id) = action.strip_prefix("win-side:") {
            self.model.window_side = id.into();
            return self.rebuild();
        }
        if let Some(index) = action
            .strip_prefix("arrange:")
            .and_then(|index| index.parse::<usize>().ok())
        {
            self.model.arrangement_selected = index;
            if let Some(nk::Value::Displacement(x, y)) = a.value {
                if self.window.captured() == Some(&a.key) {
                    self.model.arrangement_preview = (x, y);
                } else {
                    let position = &mut self.model.arrangement_offsets[index];
                    position.0 += x;
                    position.1 += y;
                    self.model.arrangement_preview = (0., 0.);
                }
            }
            return self.rebuild();
        }
        if action == "crop" {
            if let Some(crop) =
                nk::ImageCropper::apply(self.model.crop, pages::PHOTO, a.value.as_ref())
            {
                self.model.crop = crop;
                let decode = self.window.look().tokens.picture.grid.decode;
                self.window
                    .set_pictures(pages::photo_pictures(crop, decode));
            }
            return self.rebuild();
        }
        if (action.starts_with("table-") || action.starts_with("folders-"))
            && self.model.tables.act(action, a.value.clone())
        {
            self.rebuild();
            return;
        }
        if action.starts_with("tabs-") && self.model.tabs.act(action, a.value.clone()) {
            return self.rebuild();
        }
        if action.starts_with("chooser-") && self.model.chooser.act(action, a.value.clone()) {
            return self.rebuild();
        }
        if self.model.map.act(action, a.value.as_ref()) {
            return self.rebuild();
        }
        if action.starts_with("pop-")
            && let Some(close) = self.model.popovers.act(action, a.value.clone())
        {
            if close {
                self.window.dismiss_popover();
            }
            return self.rebuild();
        }
        // A segment reports its group's action and its place: `drawing-week:1`.
        if let Some(Ok(week)) = action
            .strip_prefix(drawing_page::WEEK_ACTION)
            .and_then(|rest| rest.strip_prefix(':'))
            .map(str::parse::<usize>)
        {
            self.model.drawing_week = week;
            return self.rebuild();
        }
        if action.starts_with("files-") {
            self.model.files.activate(a);
            self.rebuild();
            return;
        }
        match action {
            "code-open" => {
                self.model.code_open = !self.model.code_open;
                self.model.code_copied = false;
            }
            "code-copy" => {
                let code = code::example(pages::PAGES[self.model.page].0).unwrap_or_default();
                match window.try_copy(code) {
                    Ok(()) => self.model.code_copied = true,
                    Err(error) => eprintln!("nk-gallery: copy: {error}"),
                }
            }
            "picture" => {
                if let Some(nk::Value::Index(index)) = a.value {
                    self.model.picture = Some(index);
                }
            }
            "film" => {
                if let Some(nk::Value::Index(index)) = a.value {
                    self.model.film = index;
                }
            }
            "toggle-title" => self.model.long_title = !self.model.long_title,
            "short-title" => self.model.long_title = false,
            "menu-reset" => {
                self.model.menu_action = "No command chosen";
                self.model.menu_details = false;
                self.model.menu_compact = false;
            }
            "drag-reset" => self.model.boxed = [None; 3],
            "menu-new" => self.model.menu_action = "Chose New document",
            "menu-print" => self.model.menu_action = "Chose Print",
            "menu-undo" => self.model.menu_action = "Chose Undo",
            "menu-redo" => self.model.menu_action = "Chose Redo",
            "menu-details" => {
                self.model.menu_details = !self.model.menu_details;
                self.model.menu_action = if self.model.menu_details {
                    "Details shown"
                } else {
                    "Details hidden"
                };
            }
            "menu-compact" | "menu-regular" => {
                self.model.menu_compact = action == "menu-compact";
                self.model.menu_action = if self.model.menu_compact {
                    "Compact spacing"
                } else {
                    "Regular spacing"
                };
            }
            "inspector-open" => return self.open_inspector(window),
            "inspector-close" => {
                if let Err(error) = self.inspector.request_close() {
                    eprintln!("nk-gallery: inspector: {error}");
                }
                return;
            }
            "one-page-open" => {
                self.open_sample(action, one_page::run);
                return;
            }
            "document-open" => {
                self.open_sample(action, document::run);
                return;
            }
            "layer-panel-open" => {
                self.open_sample(action, layer_panel::run);
                return;
            }
            "plain-notes-open" => {
                self.open_sample(action, plain_notes::run);
                return;
            }
            "hipstapaper-open" => {
                self.open_sample(action, hipstapaper::run);
                return;
            }
            "system-dialog-open" | "system-alert-open" | "system-alert-timed" => {
                self.open_system_dialog(
                    action != "system-dialog-open",
                    action == "system-alert-timed",
                );
                return;
            }
            "dialog-open" | "alert-open" | "alert-timed" | "alert-delete" | "alert-save"
            | "font-open" | "color-open" | "shortcuts-open" | "about-open" => {
                self.dialog_request = Some((a.key, action.to_owned()));
                return;
            }
            "list-select" => {
                if let Some(nk::Value::Index(index)) = a.value {
                    self.model.selected_row = index;
                }
            }
            "list-open" => {
                self.model.list_opened += 1;
            }
            "color-edit" => {
                if let Some(color) = nk::ColorEditor::apply(self.model.color, a.value.as_ref()) {
                    self.model.color = color;
                }
            }
            "toast-show" => {
                self.model.toasts += 1;
                self.model.toast = Some(self.model.toasts);
                self.model.toast_note.clear();
            }
            "toast-dismiss" => {
                // Only the toast on show: one dismissed after another took its place stays.
                if let (Some(nk::Value::Text(id)), Some(n)) = (&a.value, self.model.toast)
                    && *id == format!("saved-{n}")
                {
                    self.model.toast = None;
                }
            }
            "toast-undo" => {
                if let Some(n) = self.model.toast.take() {
                    self.model.toast_note = format!("Undone: document {n} is as it was.");
                }
            }
            "status-toggle" => {
                self.model.status_loading = !self.model.status_loading;
            }
            "nav-push" => {
                let n = self.model.nav_path.len();
                self.model.nav_path.push(format!("folder-{n}"));
            }
            "nav-back" => {
                if self.model.nav_path.len() > 1 {
                    self.model.nav_path.pop();
                }
            }
            "deck-note" => {
                if let Some(nk::Value::Text(text)) = a.value {
                    self.model.deck_note = text;
                }
            }
            "note-edit" => {
                if let Some(nk::Value::Text(text)) = a.value {
                    self.model.note = text;
                }
            }
            "entry-edit" => {
                if let Some(nk::Value::Text(text)) = a.value {
                    self.model.entry = text;
                }
            }
            "search-edit" => {
                if let Some(nk::Value::Text(text)) = a.value {
                    self.model.search = text;
                }
            }
            "split-set" => {
                if let Some(nk::Value::Number(v)) = a.value {
                    self.model.split = v;
                }
            }
            "font-set" => {
                if let Some(nk::Value::Text(text)) = a.value {
                    self.model.font_name = text;
                }
            }
            "copies-set" => {
                if let Some(nk::Value::Number(v)) = a.value {
                    self.model.copies = v;
                }
            }
            "date-set" => {
                if let Some(nk::Value::Text(text)) = a.value
                    && let Ok(date) = text.parse()
                {
                    self.model.date = date;
                }
            }
            "time-set" => {
                if let Some(nk::Value::Text(text)) = a.value {
                    self.model.time = text;
                }
            }
            "win-side-search" => {
                if let Some(nk::Value::Text(text)) = a.value {
                    self.model.window_search = text;
                }
            }
            "city-edit" => {
                if let Some(nk::Value::Text(text)) = a.value {
                    self.model.city = text;
                }
            }
            "city-choose" => {
                if let Some(nk::Value::Index(index)) = a.value
                    && let Some(&city) = crate::pages::city_matches(&self.model.city).get(index)
                {
                    self.model.city = crate::pages::CITIES[city].0.into();
                    self.model.city_chosen = Some(city);
                }
            }
            "entry-submit" | "search-submit" => self.model.submitted += 1,
            "press" => self.model.presses += 1,
            "check" => self.model.check = !self.model.check,
            "row-open" => self.model.opened += 1,
            "row-flip" => self.model.row_on = !self.model.row_on,
            "profile-select" => {
                if let Some(nk::Value::Index(index)) = a.value {
                    self.model.profile = index;
                }
            }
            "toggle" => self.model.toggle = !self.model.toggle,
            "switch" => self.model.switch = !self.model.switch,
            "reveal" => self.model.open = !self.model.open,
            "disclosure" => {
                if let Some(nk::Value::Bool(expanded)) = a.value {
                    self.model.expanded = expanded;
                }
            }
            "slider" => {
                if let Some(v) = a.value.as_ref().and_then(nk::Value::number) {
                    self.model.slider = v;
                }
            }
            "speed" => {
                if let Some(v) = a.value.as_ref().and_then(nk::Value::number) {
                    self.model.speed = v as usize;
                }
            }
            "shows-alone" => self.model.shows_alone = !self.model.shows_alone,
            "command" => {
                if let Some(nk::Value::Index(n)) = a.value {
                    self.model.command = Some(n);
                }
            }
            "toggles" => {
                if let Some(nk::Value::Index(n)) = a.value {
                    let on = &mut self.model.toggles;
                    match on.iter().position(|&r| r == n) {
                        Some(at) => {
                            on.remove(at);
                        }
                        None => on.push(n),
                    }
                }
            }
            "bright" => {
                if let Some(v) = a.value.as_ref().and_then(nk::Value::number) {
                    self.model.bright = v;
                }
            }
            "tile" => {
                if let Some(v) = a.value.as_ref().and_then(nk::Value::number) {
                    self.model.tile = v;
                }
            }
            _ => return,
        }
        self.rebuild();
    }

    /// A page chosen from the sidebar: a step in the history.
    fn go(&mut self, page: usize) {
        if page == self.model.page {
            return;
        }
        self.history.truncate(self.at + 1);
        self.history.push(page);
        self.at = self.history.len() - 1;
        self.show(page);
    }

    fn show(&mut self, page: usize) {
        self.model.page = page;
        self.model.code_copied = false;
        self.inspected_page
            .store(page, std::sync::atomic::Ordering::Relaxed);
        if PAGES[page].0 == "files" {
            self.window.set_app_icon_theme(&app_icon_theme());
            self.model.files.start();
        }
        self.rebuild();
        // A new page opens at its top.
        self.window.to_top();
        self.announce = Some(PAGES[page].0);
    }
}

impl Application for Gallery {
    fn window_controls(&self) -> bool {
        true
    }
    fn poll_interval_ms(&self) -> u32 {
        let interval = self.window.poll_interval_ms();
        if self.system_dialog.is_some()
            || (PAGES[self.model.page].0 == "files" && self.model.files.loading())
        {
            interval.min(16)
        } else {
            interval
        }
    }
    fn idle(&mut self, window: &mut Surface) -> Result<()> {
        self.poll_system_dialog();
        if let Some(Err(error)) = self.inspector.poll() {
            eprintln!("nk-gallery: inspector: {error}");
        }
        if self.portal.changed() {
            let a = self.portal.read()?;
            self.window
                .set_look(WindowStyle::load(&self.exports, &a)?, a.reduced_motion);
            self.rebuild();
        }
        for a in self.window.idle()? {
            self.activated(a, window);
        }
        self.drags(window);
        if PAGES[self.model.page].0 == "files" && self.model.files.poll() {
            self.rebuild();
        }
        self.commit(window)
    }
    fn event(&mut self, event: Event, window: &mut Surface) -> Result<()> {
        self.inspector_event(&event);
        if matches!(event, Event::PointerLeave | Event::Focus(false))
            && self.model.arrangement_preview != (0., 0.)
        {
            self.model.arrangement_preview = (0., 0.);
            self.rebuild();
        }
        if pages::PAGES[self.model.page].0 == "entry" {
            if matches!(&event, Event::PasteReply { .. }) {
                self.paste_replies += 1;
            }
            let drop = match (&event, self.fault.as_deref()) {
                (Event::Key(k), Some("editor-no-keyboard")) => !k.ctrl && !k.text.is_empty(),
                (Event::Ime(_), Some("editor-no-ime")) => true,
                (Event::Ime(b), Some("editor-no-replace")) => {
                    b.preedit.as_ref().is_some_and(|p| p.0 == "日本語")
                }
                (Event::Ime(b), Some("editor-no-cancel")) => {
                    b.commit.is_none()
                        && b.delete.is_none()
                        && b.preedit.as_ref().is_none_or(|p| p.0.is_empty())
                }
                (Event::Ime(b), Some("editor-no-commit")) => b.commit.is_some(),
                (Event::Key(k), Some("editor-no-select")) => k.ctrl && matches!(k.sym, 0x61 | 0x41),
                (Event::Key(k), Some("editor-no-copy")) => k.ctrl && matches!(k.sym, 0x63 | 0x43),
                (Event::Key(k), Some("editor-no-cut")) => k.ctrl && matches!(k.sym, 0x78 | 0x58),
                (Event::PasteReply { .. }, Some("editor-no-paste")) => self.paste_replies > 1,
                (Event::Key(k), Some("editor-no-undo")) => {
                    k.ctrl && !k.shift && matches!(k.sym, 0x7a | 0x5a)
                }
                (Event::Key(k), Some("editor-no-redo")) => {
                    k.ctrl && k.shift && matches!(k.sym, 0x7a | 0x5a)
                }
                _ => false,
            };
            if drop {
                eprintln!("CONTROL_APPLIED {}", self.fault.as_deref().unwrap_or(""));
                return self.commit(window);
            }
        }
        // Ctrl+Page Down and Up: the pages in turn, as a notebook's tabs go.
        if let Event::Key(key) = &event
            && key.ctrl
            && matches!(key.sym, 0xff55 | 0xff56)
        {
            let n = PAGES.len();
            let step = if key.sym == 0xff56 { 1 } else { n - 1 };
            self.go((self.model.page + step) % n);
            return self.commit(window);
        }
        let (_, activated) = self.window.event(event, window)?;
        for a in activated {
            self.activated(a, window);
        }
        if self.window.context_asked().is_some() {
            let shown = PAGES[self.model.page].0 == "menu";
            let rows = shown.then(|| pages::context_menu(&self.model));
            self.window.show_context_menu(rows.unwrap_or_default());
        }
        self.drags(window);
        self.commit(window)
    }
    fn paint(&mut self, frame: Frame) -> Result<nk_wayland::Painted> {
        self.window.paint(frame)
    }
    fn material(&self) -> Option<Material> {
        self.window.material()
    }
    fn window_background(&self) -> Option<WindowBackground> {
        self.window.window_background()
    }
    fn committed(&mut self, commit: u64) {
        #[cfg(feature = "visual-inspector")]
        if std::env::var("NK_INSPECT_KIT").as_deref() == Ok("1")
            && std::env::var("NK_GALLERY_INSPECT").as_deref() == Ok("1")
            && std::env::var_os("NK_HARNESS_RUN").is_some()
        {
            // The harness redirects stderr to this fixture's own private log.
            // Format in memory before writing to unbuffered stderr.
            let record = serde_json::json!({
                "pid": std::process::id(), "page": PAGES[self.model.page].0,
                "commit": commit, "views": self.window.inspection_geometry()
            })
            .to_string();
            eprintln!("KIT_GEOMETRY {record}");
        }
        if !self.ready {
            eprintln!("CONTENT_READY commit={commit}");
            self.ready = true;
        }
        if let Some(page) = self.announce.take() {
            eprintln!("PAGE {page} commit={commit}");
        }
    }
}

fn app_icon_theme() -> String {
    use gio::prelude::*;
    gio::SettingsSchemaSource::default()
        .and_then(|src| src.lookup("org.gnome.desktop.interface", true))
        .filter(|schema| schema.has_key("icon-theme"))
        .map_or_else(
            || "hicolor".into(),
            |_| {
                gio::Settings::new("org.gnome.desktop.interface")
                    .string("icon-theme")
                    .to_string()
            },
        )
}

fn run() -> Result<()> {
    let start = Instant::now();
    let page = std::env::args()
        .find_map(|a| a.strip_prefix("--page=").map(str::to_owned))
        .map(|p| {
            PAGES
                .iter()
                .position(|(id, _, _)| *id == p)
                .ok_or_else(|| format!("no page {p}"))
        })
        .transpose()?
        .unwrap_or(0);
    let bus = zbus::blocking::Connection::session().map_err(|e| e.to_string())?;
    let portal = Portal::watch(&bus)?;
    let appearance = portal.read()?;
    let exports = Exports::load(&Exports::root())?;
    let look = WindowStyle::load(&exports, &appearance)?;
    let fonts = Arc::new(FontSet::discover_required()?);
    let window = Window::new(
        look,
        "Nidara Kit Gallery",
        Box::new(ParleyBackend::with_system_fonts(fonts)?),
        Glyphs::new(nk_icons::Icons::nidara()?),
        appearance.reduced_motion,
    )
    .with_layout(nk::assemblies::SidebarLayout::new(SidebarLabels {
        show_sidebar: "Show sidebar".into(),
        hide_sidebar: "Hide sidebar".into(),
        back: "Back".into(),
        forward: "Forward".into(),
    }));
    let colors = pages::colors_from(&exports.colors)?;
    let mut gallery = Gallery {
        colors,
        exports,
        portal,
        window,
        catalogue: Catalogue::load()?,
        model: Model {
            page,
            ..Default::default()
        },
        history: vec![page],
        at: 0,
        ready: false,
        announce: Some(PAGES[page].0),
        inert: std::env::var("NK_GALLERY_FAULT").as_deref() == Ok("inert"),
        fault: std::env::var("NK_GALLERY_FAULT").ok(),
        paste_replies: 0,
        dialog_request: None,
        system_dialog: None,
        samples: Default::default(),
        inspector: Default::default(),
        inspected_page: Arc::new(std::sync::atomic::AtomicUsize::new(page)),
        inspector_focus: None,
    };
    if PAGES[page].0 == "files" {
        gallery.window.set_app_icon_theme(&app_icon_theme());
        gallery.model.files.start();
    }
    let decode = gallery.window.look().tokens.picture.grid.decode;
    let pictures = pages::photo_pictures(gallery.model.crop, decode);
    gallery.window.set_pictures(pictures);
    gallery.rebuild();
    nk_wayland::run(
        gallery,
        Options {
            material: true,
            map: true,
            app_id: "nidara-kit-gallery",
            title: "Nidara Kit Gallery",
            size: (1100, 760),
            require_material: None,
        },
        start,
    )
}

fn main() {
    if let Err(e) = run() {
        eprintln!("nidara-kit-gallery: {e}");
        std::process::exit(1);
    }
}
