// SPDX-License-Identifier: GPL-3.0-or-later
//! The ordinary manifest pages on Window. No old Tree or builder is mounted here.
use crate::{
    Value,
    client::Editor,
    exports::Exports,
    manifest::{Item, Page},
    row_values,
    session::{ApplyError, Notice, Session},
};
use nk::assemblies::SidebarLayout;
use nk::{Activated, Ink, Node, Padding, Space, Type, Weight, Window};
use std::{
    collections::BTreeMap,
    time::{Duration, Instant},
};

/// What the search field over the sidebar reports as its text changes.
pub const SEARCH: &str = "search:edit";

/// The sidebar: the search field over the pages' entries, as in the current Settings.
fn sidebar_list(search: nk::SearchEntry, entries: Vec<nk::SidebarEntry>) -> Node {
    nk::SidebarList::new("settings-sidebar")
        .search(search)
        .entries(entries)
        .into()
}

/// A page with a module of its own here rather than rows from the manifest.
fn own(page: &Page) -> bool {
    page.builder.as_deref() == Some("about")
        || page.id == "region"
        || page.id == "appearance"
        || page.id == crate::bar::PAGE
        || page.id == crate::display::view::ID
        || page.id == crate::audio::PAGE
        || page.id == crate::network::PAGE
        || page.id == crate::bluetooth::PAGE
        || page.id == crate::applications::PAGE
        || page.id == crate::applications::STARTUP
        || page.id == crate::applications::DEFAULTS
        || page.id == crate::applications::ICONS
        || page.id == crate::users::PAGE
        || page.id == crate::ai::PAGE
        || page.id == crate::wallpaper_page::PAGE
}
/// A subpage drawn here that the manifest does not declare, and the page it is under.
fn undeclared_parent(id: &str) -> Option<&'static str> {
    match id {
        crate::bar::CLOCK_PAGE => Some(crate::bar::PAGE),
        crate::applications::ADD => Some(crate::applications::STARTUP),
        _ if crate::applications::app_of(id).is_some() => Some(crate::applications::ICONS),
        _ if crate::users::person_of(id).is_some() => Some(crate::users::PAGE),
        _ => None,
    }
}
/// The page a subpage is under (Top bar → Clock, Apps → Startup apps): shown like a page,
/// under its top page's entry in the sidebar.
fn parent_of<'a>(id: &str, e: &'a Exports) -> Option<&'a str> {
    undeclared_parent(id).or_else(|| e.page(id).and_then(|p| p.parent.as_deref()))
}
/// The sidebar entry `id` is shown under.
fn top_of<'a>(id: &'a str, e: &'a Exports) -> &'a str {
    let mut id = id;
    for _ in 0..4 {
        match parent_of(id, e) {
            Some(parent) => id = parent,
            None => break,
        }
    }
    id
}
/// Whether the history may hold `id`: a page this window draws, and every page it is under.
fn shown_here(id: &str, e: &Exports, session: &Session) -> bool {
    let mut id = id;
    for _ in 0..4 {
        let drawn = match e.page(id) {
            Some(page) => listed(page, session),
            None => undeclared_parent(id).is_some(),
        };
        if !drawn {
            return false;
        }
        match parent_of(id, e) {
            Some(parent) => id = parent,
            None => return true,
        }
    }
    false
}
/// Whether this window draws `page`: its own module, or every row of it ordinary.
pub fn listed(page: &Page, session: &Session) -> bool {
    own(page) || ordinary(page, session)
}
/// All-or-nothing, recursively: a mixed page cannot silently lose a custom item.
pub fn ordinary(page: &Page, session: &Session) -> bool {
    fn supported(candidate: &Item, s: &Session) -> bool {
        match candidate {
            Item::Key { key, .. } => s.store().and_then(|s| s.key(key)).is_some_and(|k| {
                matches!(
                    k.entry["ui"]["control"].as_str(),
                    Some("toggle" | "segmented" | "preset" | "slider" | "dropdown" | "listbox")
                )
            }),
            Item::Disclosure { items, .. } => items.iter().all(|i| supported(i, s)),
            _ => false,
        }
    }
    page.kind != "browser"
        && page.builder.is_none()
        && page.header.is_none()
        && !page.groups.is_empty()
        && page
            .groups
            .iter()
            .all(|g| g.custom.is_none() && g.items.iter().all(|i| supported(i, session)))
}
/// What the file chooser is open for: an icon, a photo, or the wallpaper.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum IconFor {
    /// The system menu's, in the top bar.
    Bar,
    /// This app's own.
    App(String),
    /// Your photo, in Users: framed after it is chosen.
    Photo,
    /// The wallpaper: every screen's, or the one Wallpaper edits.
    Wallpaper,
    /// The folder the wallpaper changes through.
    WallpaperFolder,
}
struct Held {
    value: Value,
    at: Instant,
    release: bool,
}
#[derive(Default)]
pub struct Model {
    history: Vec<String>,
    at: usize,
    open: BTreeMap<String, bool>,
    errors: BTreeMap<String, String>,
    held: BTreeMap<String, Held>,
    status: Option<String>,
    pub about: crate::about::About,
    pub region: crate::region::Region,
    pub display: crate::display::view::Display,
    pub audio: crate::audio::Audio,
    pub network: crate::network::Network,
    pub bluetooth: crate::bluetooth::Bluetooth,
    pub applications: crate::applications::Applications,
    pub users: crate::users::Users,
    pub wallpaper: crate::wallpaper_page::Wallpaper,
    /// A font row pressed: its key and current choice, for the window to open the dialog.
    font_request: Option<(String, nk::assemblies::FontChoice)>,
    /// The custom accent's swatch pressed: the colour it starts at, for the window to open the
    /// colour dialog.
    accent_request: Option<nk::Hsv>,
    /// Top bar's pictures, decoded once per file.
    pub bar_pictures: crate::bar::Pictures,
    /// "Change icon" or "Choose image…" pressed: the window opens the file chooser.
    icon_request: Option<IconFor>,
    /// The Clock subpage's preview as last drawn.
    clock_text: String,
    /// What the search field over the sidebar holds. While it holds words, the page gives way
    /// to what they match; choosing a result or a sidebar entry empties it.
    query: String,
}
impl Model {
    /// The font row pressed since last asked: its key and its current choice.
    pub fn take_font_request(&mut self) -> Option<(String, nk::assemblies::FontChoice)> {
        self.font_request.take()
    }
    /// The font dialog's answer for `key`: written when it is a different font.
    pub fn font_chosen(
        &mut self,
        key: &str,
        choice: &nk::assemblies::FontChoice,
        editor: &mut dyn Editor,
        e: &Exports,
    ) -> Result<(), String> {
        if !crate::appearance::KEYS.contains(&key) || !self.editable(key, editor.session(), e) {
            return Ok(());
        }
        let value = crate::appearance::font_value(choice)?;
        let now = editor.session().shown(key).and_then(Value::as_text);
        let same = now.and_then(|n| nk_platform::font_description::Description::parse(n).ok())
            == nk_platform::font_description::Description::parse(&value).ok();
        if !same {
            self.send(key, Value::Text(value), editor, e);
        }
        Ok(())
    }
    /// The custom accent's swatch pressed since last asked: the colour the dialog starts at.
    pub fn take_accent_request(&mut self) -> Option<nk::Hsv> {
        self.accent_request.take()
    }
    /// Whether the custom accent can be written now, for the dialog's preview.
    pub fn custom_accent_editable(&self, editor: &dyn Editor, e: &Exports) -> bool {
        self.editable(crate::appearance::CUSTOM_ACCENT, editor.session(), e)
    }
    /// The colour dialog closed: `chosen` is kept, or on Cancel (`None`) the custom accent goes
    /// back to `before`, what it held when the dialog opened (empty for a named accent). The
    /// preview wrote each colour as it was chosen.
    pub fn accent_chosen(
        &mut self,
        chosen: Option<nk::Hsv>,
        before: &str,
        editor: &mut dyn Editor,
        e: &Exports,
    ) {
        let key = crate::appearance::CUSTOM_ACCENT;
        if !self.editable(key, editor.session(), e) {
            return;
        }
        // Always written: a preview still in flight would otherwise land after it.
        let value = chosen.map_or_else(|| before.to_owned(), nk::Hsv::hex);
        self.send(key, Value::Text(value), editor, e);
    }
    /// "Change icon" or "Choose image…" pressed since last asked: whose icon it is.
    pub fn take_icon_request(&mut self) -> Option<IconFor> {
        self.icon_request.take()
    }
    /// The file chosen for `whose` icon.
    pub fn icon_chosen(
        &mut self,
        whose: &IconFor,
        path: &std::path::Path,
        editor: &mut dyn Editor,
        e: &Exports,
    ) {
        match whose {
            IconFor::App(id) => {
                self.applications.icon_chosen(id, path);
                return;
            }
            IconFor::Photo => {
                self.users.photo_chosen(path);
                return;
            }
            IconFor::Wallpaper => {
                if let crate::wallpaper_page::Effect::Apply(key, value) =
                    self.wallpaper.chosen(path, editor.session())
                    && self.editable(key, editor.session(), e)
                {
                    self.send(key, value, editor, e);
                }
                return;
            }
            IconFor::WallpaperFolder => {
                let key = "wallpaper.rotateFolder";
                if self.editable(key, editor.session(), e) {
                    let folder = path.to_string_lossy().into_owned();
                    self.send(key, Value::Text(folder), editor, e);
                }
                return;
            }
            IconFor::Bar => {}
        }
        let key = "bar.launcherIcon";
        if !self.editable(key, editor.session(), e) {
            return;
        }
        let path = path.to_string_lossy().into_owned();
        self.bar_pictures.forget(&path);
        self.send(key, Value::Text(path), editor, e);
    }
    /// On the Clock subpage, whether its preview reads differently now.
    pub fn tick(&mut self, session: &Session) -> bool {
        if self.selected() != Some(crate::bar::CLOCK_PAGE) {
            return false;
        }
        let text = crate::bar::preview(&crate::bar::region(session), crate::bar::now());
        let changed = text != self.clock_text;
        self.clock_text = text;
        changed
    }
    pub fn display_action(
        &mut self,
        action: &Activated,
        held: bool,
        host: &Window,
        activation: Option<String>,
    ) -> bool {
        if self.selected() != Some(crate::display::view::ID) {
            return false;
        }
        let (size, inset) = crate::display::view::diagram_metrics(host);
        self.display.activate(action, held, size, inset, activation)
    }

    /// Back to `page` when it is where this page was reached from, else on to it.
    fn back_to(&mut self, page: &str) {
        if self.at > 0 && self.history[self.at - 1] == page {
            self.at -= 1;
        } else {
            self.history.truncate(self.at + 1);
            self.history.push(page.into());
            self.at = self.history.len() - 1;
        }
        self.held.clear();
    }

    pub fn selected(&self) -> Option<&str> {
        self.history.get(self.at).map(String::as_str)
    }
    pub fn reconcile(&mut self, exports: &Exports, session: &Session) {
        let eligible = |id: &str| shown_here(id, exports, session);
        if self.selected().is_some_and(eligible) {
            self.at = self
                .history
                .iter()
                .take(self.at)
                .filter(|id| eligible(id))
                .count();
            self.history.retain(|id| eligible(id));
        } else {
            self.history = exports
                .pages
                .iter()
                .find(|p| listed(p, session) && p.parent.is_none())
                .map(|p| vec![p.id.clone()])
                .unwrap_or_default();
            self.at = 0;
            self.held.clear();
        }
    }
    pub fn notices(&mut self, notices: &[Notice], exports: &Exports) {
        for notice in notices {
            match notice {
                Notice::Ready => {
                    self.held.clear();
                    self.errors.clear();
                    self.status = None;
                }
                Notice::Unavailable => {
                    self.held.clear();
                    self.status = Some(config_unavailable(exports).to_owned());
                }
                Notice::Changed(keys) => {
                    for key in keys {
                        self.errors.remove(key);
                    }
                }
                Notice::Failed { key, .. } => {
                    self.held.remove(key);
                }
                Notice::Error(message) => {
                    self.held.clear();
                    self.status = Some(message.clone());
                }
            }
        }
        // Session emits Failed followed by Changed to restore the canonical value.
        // Apply failures last so that same-batch Changed cannot erase their message.
        for notice in notices {
            if let Notice::Failed { key, error } = notice {
                self.errors.insert(key.clone(), failure(error, exports));
            }
        }
    }
    pub fn poll_interval_ms(&self, now: Instant, host: u32) -> u32 {
        self.held
            .values()
            .filter(|h| !h.release)
            .map(|h| {
                h.at.saturating_duration_since(now)
                    .as_millis()
                    .min(u128::from(u32::MAX)) as u32
            })
            .fold(host, u32::min)
            // A page's worker has yet to answer: look again soon.
            .min(if self.about.waiting() || self.region.waiting() {
                200
            } else {
                u32::MAX
            })
            // The Clock subpage's preview ticks with the clock.
            .min(if self.selected() == Some(crate::bar::CLOCK_PAGE) {
                let ms = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map_or(0, |d| d.subsec_millis());
                1000 - ms
            } else {
                u32::MAX
            })
    }
    fn send(&mut self, key: &str, value: Value, editor: &mut dyn Editor, e: &Exports) {
        self.errors.remove(key);
        if let Err(error) = editor.apply(key, value) {
            self.errors.insert(key.into(), failure(&error, e));
        }
    }
    /// Whether Users has anything new to draw; an account deleted leaves its page.
    pub fn poll_users(&mut self) -> bool {
        let changed = self.users.poll();
        if self.users.take_gone() && self.selected().and_then(crate::users::person_of).is_some() {
            self.back_to(crate::users::PAGE);
            return true;
        }
        changed
    }
    /// Whether the Apps pages have anything new to draw.
    pub fn poll_applications(&mut self) -> bool {
        let page = self.selected().map(str::to_owned);
        self.applications.poll(page.as_deref())
    }
    pub fn poll_region(&mut self, editor: &mut dyn Editor, e: &Exports) -> bool {
        let (changed, value) = self.region.poll(editor.session());
        if let Some(value) = value {
            self.send(crate::region::LANGUAGE, value, editor, e);
        }
        changed
    }
    pub fn flush(&mut self, editor: &mut dyn Editor, e: &Exports, now: Instant) -> bool {
        let ready: Vec<_> = self
            .held
            .iter()
            .filter(|(_, h)| !h.release && h.at <= now)
            .map(|(key, _)| key.clone())
            .collect();
        let changed = !ready.is_empty();
        for key in ready {
            let held = self.held.remove(&key).unwrap();
            if self.editable(&key, editor.session(), e) {
                self.send(&key, held.value, editor, e);
            }
        }
        changed
    }
    /// Pointer press/release is host input, never inferred from timing or a value change.
    pub fn activate(
        &mut self,
        a: Activated,
        pointer_down: bool,
        editor: &mut dyn Editor,
        e: &Exports,
        now: Instant,
    ) -> Result<bool, String> {
        if a.action == SEARCH {
            if let Some(nk::Value::Text(text)) = a.value
                && text != self.query
            {
                self.query = text;
                return Ok(true);
            }
            return Ok(false);
        }
        if let Some(page) = a.action.strip_prefix("page:") {
            if !shown_here(page, e, editor.session()) {
                return Ok(false);
            }
            // A result or a sidebar entry chosen while searching: the page, not the results.
            let searched = !std::mem::take(&mut self.query).trim().is_empty();
            if self.selected() != Some(page) {
                self.history.truncate(self.at + 1);
                self.history.push(page.into());
                self.at = self.history.len() - 1;
                self.held.clear();
                return Ok(true);
            }
            return Ok(searched);
        }
        match a.action.as_str() {
            SidebarLayout::BACK if self.at > 0 => {
                self.at -= 1;
                self.held.clear();
                return Ok(true);
            }
            SidebarLayout::FORWARD if self.at + 1 < self.history.len() => {
                self.at += 1;
                self.held.clear();
                return Ok(true);
            }
            _ => {}
        }
        if let Some(key) = a.action.strip_prefix("disclosure:") {
            if let Some(nk::Value::Bool(open)) = a.value {
                self.open.insert(key.into(), open);
            }
            return Ok(false);
        }
        if let Some(action) = a.action.strip_prefix("appearance:") {
            let session = editor.session();
            let named = session
                .store()
                .and_then(|s| s.key("appearance.accent"))
                .and_then(|k| k.entry["values"].as_array().map(Vec::len))
                .unwrap_or(0);
            let effect = match (action, a.value) {
                // The swatch after the named ones is the custom colour: it opens the dialog.
                (swatch, Some(nk::Value::Index(i)))
                    if i == named
                        && swatch.strip_prefix("accent:").and_then(|n| n.parse().ok())
                            == Some(i) =>
                {
                    if self.editable(crate::appearance::CUSTOM_ACCENT, session, e) {
                        self.accent_request = crate::appearance::accent_now(session, e);
                    }
                    None
                }
                (swatch, Some(nk::Value::Index(i)))
                    if swatch.strip_prefix("accent:").and_then(|n| n.parse().ok()) == Some(i) =>
                {
                    session
                        .store()
                        .and_then(|s| s.key("appearance.accent"))
                        .and_then(|k| k.entry["values"][i].as_str().map(str::to_owned))
                        .map(|v| ("appearance.accent".to_owned(), Value::Text(v)))
                }
                (time, Some(nk::Value::Text(t))) if time.starts_with("time:") => {
                    let key = &time["time:".len()..];
                    crate::appearance::KEYS
                        .contains(&key)
                        .then(|| (key.to_owned(), Value::Text(t)))
                }
                (font, _) if font.starts_with("font:") => {
                    let key = &font["font:".len()..];
                    if crate::appearance::KEYS.contains(&key) && self.editable(key, session, e) {
                        let raw = session
                            .shown(key)
                            .and_then(Value::as_text)
                            .unwrap_or_default();
                        let choice = crate::appearance::font_choice(raw).unwrap_or_else(|| {
                            nk::assemblies::FontChoice::new(
                                raw,
                                nk::assemblies::FontSize::Points(11.),
                            )
                        });
                        self.font_request = Some((key.to_owned(), choice));
                    }
                    None
                }
                _ => None,
            };
            if let Some((key, value)) = effect
                && self.editable(&key, editor.session(), e)
            {
                self.send(&key, value, editor, e);
            }
            return Ok(false);
        }
        if let Some(action) = a.action.strip_prefix("bar:") {
            match crate::bar::act(action, a.value, editor.session()) {
                crate::bar::Effect::Apply(key, value)
                    if self.editable(key, editor.session(), e) =>
                {
                    self.send(key, value, editor, e);
                }
                crate::bar::Effect::ChooseIcon
                    if self.editable("bar.launcherIcon", editor.session(), e) =>
                {
                    self.icon_request = Some(IconFor::Bar)
                }
                _ => {}
            }
            return Ok(false);
        }
        if a.action.starts_with("apps:") {
            match self.applications.activate(&a) {
                crate::applications::Effect::Added
                    if self.selected() == Some(crate::applications::ADD) =>
                {
                    self.back_to(crate::applications::STARTUP);
                    return Ok(true);
                }
                crate::applications::Effect::ChooseIcon(id) => {
                    self.icon_request = Some(IconFor::App(id))
                }
                _ => {}
            }
            return Ok(false);
        }
        if let Some(action) = a.action.strip_prefix("wallpaper:") {
            use crate::wallpaper_page::Effect;
            match self.wallpaper.act(action, a.value, editor.session()) {
                Effect::Apply(key, value) if self.editable(key, editor.session(), e) => {
                    self.send(key, value, editor, e);
                }
                Effect::ChoosePicture
                    if self.editable("wallpaper.current", editor.session(), e) =>
                {
                    self.icon_request = Some(IconFor::Wallpaper)
                }
                Effect::ChooseFolder
                    if self.editable("wallpaper.rotateFolder", editor.session(), e) =>
                {
                    self.icon_request = Some(IconFor::WallpaperFolder)
                }
                _ => {}
            }
            return Ok(false);
        }
        if a.action.starts_with("users:") {
            // What it asks for, the window opens (`Users::take_request`).
            self.users.activate(&a);
            return Ok(false);
        }
        if let Some(action) = a.action.strip_prefix("region:") {
            if let crate::region::Effect::Apply(key, value) =
                self.region.act(action, a.value, editor.session())
                && self.editable(key, editor.session(), e)
            {
                self.send(key, value, editor, e);
            }
            return Ok(false);
        }
        let Some(action) = a.action.strip_prefix("set:") else {
            return Ok(false);
        };
        // Segments append :index; keys themselves are matched against the current page,
        // not split on ':' or interpreted as arbitrary Config1 keys.
        let Some(store) = editor.session().store() else {
            return Ok(false);
        };
        let key = store
            .keys()
            .map(|(k, _)| k)
            .find(|k| action == *k || action.strip_prefix(*k).is_some_and(|s| s.starts_with(':')))
            .map(str::to_owned);
        let Some(key) = key.filter(|k| self.editable(k, editor.session(), e)) else {
            return Ok(false);
        };
        let entry = &store.key(&key).unwrap().entry;
        let kind = entry["ui"]["control"].as_str().unwrap_or_default();
        let value = match kind {
            "toggle" => Value::Bool(
                !editor
                    .session()
                    .shown(&key)
                    .and_then(Value::as_bool)
                    .unwrap_or(false),
            ),
            "segmented" | "preset" | "dropdown" | "listbox" => {
                let mut choices = choices(&key, entry, kind, editor.session().shown(&key))?;
                let index = match a.value {
                    Some(nk::Value::Index(i)) => i,
                    _ => return Ok(false),
                };
                if index >= choices.len() {
                    return Ok(false);
                }
                choices.remove(index).1
            }
            "slider" => {
                let Some(n) = a.value.as_ref().and_then(nk::Value::number) else {
                    return Ok(false);
                };
                let spec = row_values::slider(&key, entry)?;
                let release = spec.commit_on_release && pointer_down;
                let delay = if spec.commit_on_release {
                    Duration::ZERO
                } else {
                    spec.debounce
                };
                self.held.insert(
                    key,
                    Held {
                        value: Value::Number(n / f64::from(spec.factor)),
                        at: now + delay,
                        release,
                    },
                );
                self.flush(editor, e, now);
                return Ok(false);
            }
            _ => return Ok(false),
        };
        if key == crate::region::LANGUAGE {
            if let Value::Text(language) = value {
                self.errors.remove(&key);
                self.region.choose_language(language, editor.session());
            }
        } else {
            self.send(&key, value, editor, e);
        }
        Ok(false)
    }
    fn editable(&self, key: &str, s: &Session, e: &Exports) -> bool {
        fn allowed(
            items: &[Item],
            key: &str,
            s: &Session,
            open: &BTreeMap<String, bool>,
            prefix: &str,
        ) -> bool {
            items.iter().enumerate().any(|(i, item)| match item {
                Item::Key {
                    key: k,
                    visible_when,
                    sensitive_when,
                } => {
                    k == key
                        && visible_when.as_ref().is_none_or(|p| p.holds(s))
                        && sensitive_when.as_ref().is_none_or(|p| p.holds(s))
                }
                Item::Disclosure { items, .. } => {
                    let id = format!("{prefix}/{i}");
                    open.get(&id).copied().unwrap_or(true) && allowed(items, key, s, open, &id)
                }
                _ => false,
            })
        }
        s.available()
            && s.store().and_then(|s| s.key(key)).is_some_and(|k| {
                k.available && k.writable() && !(k.settings_only() && s.pending(key))
            })
            && (self.selected() == Some(crate::bar::CLOCK_PAGE)
                && crate::bar::CLOCK_KEYS.contains(&key)
                || self.selected().and_then(|id| e.page(id)).is_some_and(|p| {
                    // A page module writes the keys it names, and no other.
                    (p.id == "region" && crate::region::KEYS.contains(&key))
                        || (p.id == crate::bar::PAGE && crate::bar::KEYS.contains(&key))
                        || (p.id == "appearance" && crate::appearance::KEYS.contains(&key))
                        || (p.id == crate::wallpaper_page::PAGE
                            && crate::wallpaper_page::KEYS.contains(&key))
                        || p.groups.iter().enumerate().any(|(i, g)| {
                            // AI leaves the Assistant's groups out: not drawn, not written.
                            !(p.id == crate::ai::PAGE && !crate::ai::drawn(g))
                                && allowed(&g.items, key, s, &self.open, &format!("{}/{i}", p.id))
                        })
                }))
    }
    /// What the search field matches, among the pages this window draws: the pages first,
    /// then their rows, each with the page it is on. Choosing one opens that page.
    fn results(&self, host: &Window, session: &Session, e: &Exports) -> Result<Vec<Node>, String> {
        let types = &host.look().types;
        let found: Vec<_> = crate::search::find(e, session.store(), &self.query)?
            .into_iter()
            .filter(|m| shown_here(&m.page, e, session))
            .collect();
        if found.is_empty() {
            // As the current Settings has it: centred under the band, dimmed.
            let none = nk::Label::new(
                "search/none",
                e.text("settings.search.no-results")?,
                types.style(Type::Subtitle, Weight::Regular),
            )
            .ink(Ink::Dim);
            return Ok(vec![
                nk::Row::new("search/none-row", vec![none.into()])
                    .justify(nk::Justify::Center)
                    .padding(Padding {
                        top: Some(Space::S10),
                        right: None,
                        bottom: None,
                        left: None,
                    })
                    .into(),
            ]);
        }
        let rows = found
            .iter()
            .enumerate()
            .map(|(i, m)| {
                let key = format!("search/result/{i}");
                // A subpage without a glyph of its own shows its sidebar entry's.
                let icon = [m.page.as_str(), top_of(&m.page, e)]
                    .into_iter()
                    .find_map(|id| e.page(id).and_then(|p| p.icon.as_deref()))
                    .unwrap_or("nd-settings")
                    .trim_end_matches("-symbolic");
                let mut row = nk::ListRow::new(
                    key.clone(),
                    &m.label,
                    types.style(Type::Body, Weight::Regular),
                )
                .leading(
                    nk::Image::new(format!("{key}/icon"), icon, 18.).alpha(if m.is_page {
                        1.
                    } else {
                        0.6
                    }),
                )
                .action(format!("page:{}", m.page));
                if !m.subtitle.is_empty() {
                    row = row.subtitle(&m.subtitle, types.style(Type::Small, Weight::Regular));
                }
                let mut end: Vec<Node> = Vec::new();
                // A page's own result would only repeat its name.
                if !m.is_page {
                    end.push(
                        nk::Badge::new(
                            format!("{key}/page"),
                            &m.page_label,
                            types.style(Type::Caption, Weight::Medium),
                        )
                        .into(),
                    );
                }
                end.push(
                    nk::Image::new(format!("{key}/more"), "nd-pan-end", 16.)
                        .alpha(0.4)
                        .into(),
                );
                row.trailing(
                    nk::Row::new(format!("{key}/end"), end)
                        .gap(Space::S3)
                        .align(nk::Align::Center),
                )
                .into()
            })
            .collect();
        Ok(vec![
            nk::Group::new("search/group", nk::Column::new("search/rows", rows)).into(),
        ])
    }
    pub fn page(
        &self,
        host: &Window,
        session: &Session,
        e: &Exports,
    ) -> Result<nk::WindowContent, String> {
        let (content, title, gap) = self.page_content(host, session, e)?;
        Ok(self.page_frame(host, session, e, content, title, gap))
    }

    /// The window can still navigate while a selected page or the search results fail to build.
    pub fn page_or_unavailable(
        &self,
        host: &Window,
        session: &Session,
        e: &Exports,
    ) -> nk::WindowContent {
        self.page(host, session, e).unwrap_or_else(|error| {
            let context = if self.query.trim().is_empty() {
                self.selected().unwrap_or("initial page")
            } else {
                "search"
            };
            nk::diagnostics::warning(format!("Settings page {context}: {error}"));
            let notice = nk::Label::new(
                "settings-page-unavailable",
                e.optional_text("settings.about.unavailable", "Unavailable"),
                host.look().types.style(Type::Body, Weight::Regular),
            );
            self.page_frame(
                host,
                session,
                e,
                vec![notice.into()],
                e.optional_text("settings.native.application", "Settings")
                    .to_owned(),
                Space::S3,
            )
        })
    }

    fn page_frame(
        &self,
        host: &Window,
        session: &Session,
        e: &Exports,
        content: Vec<Node>,
        title: String,
        gap: Space,
    ) -> nk::WindowContent {
        let types = &host.look().types;
        let searching = !self.query.trim().is_empty();
        let sidebar = e
            .pages
            .iter()
            .filter(|p| listed(p, session) && p.parent.is_none())
            .map(|p| {
                nk::SidebarEntry::new(
                    format!("page/{}", p.id),
                    e.optional_text(&p.label, &p.id),
                    p.icon
                        .as_deref()
                        .unwrap_or("nd-settings")
                        .trim_end_matches("-symbolic"),
                    format!("page:{}", p.id),
                    types.style(Type::Body, Weight::Regular),
                    host.look().frame.icon,
                )
                .selected(
                    !searching && self.selected().map(|id| top_of(id, e)) == Some(p.id.as_str()),
                )
            })
            .collect();
        let prompt = e.optional_text("settings.search.placeholder", "Search");
        let search = nk::SearchEntry::new(
            "settings-search",
            prompt,
            SEARCH,
            self.query.clone(),
            e.optional_text("settings.native.font.clear", "Clear search"),
        )
        .placeholder(prompt);
        nk::WindowContent {
            sidebar: sidebar_list(search, sidebar),
            content: nk::Column::new("settings-content", content)
                .centered_width(host.look().frame.content)
                .gap(gap)
                .padding(Padding::all(Space::S3))
                .into(),
            title,
            can_back: self.at > 0,
            can_forward: self.at + 1 < self.history.len(),
        }
    }

    fn page_content(
        &self,
        host: &Window,
        session: &Session,
        e: &Exports,
    ) -> Result<(Vec<Node>, String, Space), String> {
        let types = &host.look().types;
        let body = || types.style(Type::Body, Weight::Regular);
        let small = || types.style(Type::Small, Weight::Regular);
        let page = self.selected().and_then(|id| e.page(id));
        let sub = self.selected().filter(|id| undeclared_parent(id).is_some());
        let mut content: Vec<Node> = Vec::new();
        if let Some(status) = &self.status {
            content.push(nk::Label::new("settings-status", status, body()).into());
        }
        if !self.query.trim().is_empty() {
            content.extend(self.results(host, session, e)?);
            return Ok((
                content,
                e.text("settings.search.results")?.to_owned(),
                Space::S3,
            ));
        }
        let sectioned = std::cell::Cell::new(false);
        let group = |content: &mut Vec<Node>,
                     id: &str,
                     title: &str,
                     rows: Vec<Node>,
                     footer: Option<&str>| {
            let mut section = nk::Section::new(
                format!("{id}/section"),
                nk::Label::new(
                    format!("{id}/title"),
                    title,
                    types.style(Type::Body, Weight::Medium),
                ),
                nk::Group::new(
                    format!("{id}/group"),
                    nk::Column::new(format!("{id}/rows"), rows),
                ),
            );
            if let Some(text) = footer {
                section = section.footer(group_footer(id, text, small()));
            }
            content.push(section.into());
        };
        if page.is_some_and(|p| p.id == crate::display::view::ID) {
            content.extend(self.display.rows(host, e)?);
        } else if page.is_some_and(|p| p.id == crate::audio::PAGE) {
            content.extend(self.audio.rows(types, e)?);
        } else if page.is_some_and(|p| p.id == crate::network::PAGE) {
            content.extend(self.network.rows(types, e)?);
        } else if page.is_some_and(|p| p.id == crate::bluetooth::PAGE) {
            content.extend(self.bluetooth.rows(types, e)?);
        } else if page.is_some_and(|p| p.id == crate::applications::PAGE) {
            // A row for each of its subpages this window draws, in the manifest's order.
            let mut rows = Vec::new();
            for p in e.pages.iter().filter(|p| {
                p.parent.as_deref() == Some(crate::applications::PAGE) && listed(p, session)
            }) {
                let key = format!("apps/hub/{}", p.id);
                let mut row = nk::ListRow::new(key.clone(), e.text(&p.label)?, body())
                    .trailing(nk::Image::new(format!("{key}/more"), "nd-pan-end", 16.).alpha(0.4))
                    .action(format!("page:{}", p.id));
                if let Some(subtitle) = &p.subtitle {
                    row = row.subtitle(e.text(subtitle)?, small());
                }
                rows.push(row.into());
            }
            content.push(
                nk::Group::new("apps/hub/group", nk::Column::new("apps/hub/rows", rows)).into(),
            );
        } else if page.is_some_and(|p| p.id == crate::applications::STARTUP) {
            content.extend(self.applications.startup_rows(types, e)?);
        } else if page.is_some_and(|p| p.id == crate::applications::DEFAULTS) {
            content.extend(self.applications.default_rows(types, e)?);
        } else if page.is_some_and(|p| p.id == crate::applications::ICONS) {
            content.extend(self.applications.icons_rows(types, e)?);
        } else if let Some(id) = sub.filter(|id| crate::applications::app_of(id).is_some()) {
            content.extend(self.applications.app_rows(id, types, e)?);
        } else if sub == Some(crate::applications::ADD) {
            content.extend(self.applications.picker_rows(types, e)?);
        } else if page.is_some_and(|p| p.id == crate::users::PAGE) {
            content.extend(self.users.rows(types, e)?);
        } else if let Some(id) = sub.filter(|id| crate::users::person_of(id).is_some()) {
            content.extend(self.users.person_rows(id, types, e)?);
        } else if sub == Some(crate::bar::CLOCK_PAGE) {
            let r = crate::bar::region(session);
            content.push(crate::bar::preview_rows(
                &crate::bar::preview(&r, crate::bar::now()),
                types,
                e,
            )?);
            let key = |k: &str| Item::Key {
                key: k.into(),
                visible_when: None,
                sensitive_when: None,
            };
            for (id, title, keys) in [
                (
                    "bar/clock/date",
                    "settings.region.date.group",
                    &["region.dateFormat"][..],
                ),
                (
                    "bar/clock/time",
                    "settings.region.time.group",
                    &["region.timeFormat", "region.showSeconds"][..],
                ),
            ] {
                let items: Vec<Item> = keys.iter().map(|k| key(k)).collect();
                let rows = self.items(&items, id, types, session, e)?;
                if !rows.is_empty() {
                    group(&mut content, id, e.text(title)?, rows, None);
                }
            }
        } else if page.is_some_and(|p| p.id == crate::bar::PAGE) {
            let shown = |key: &str| {
                self.held
                    .get(key)
                    .map(|h| h.value.clone())
                    .or_else(|| session.shown(key).cloned())
            };
            let error = |key: &str| self.errors.get(key).cloned();
            let rows = crate::bar::Rows {
                types,
                session,
                exports: e,
                shown: &shown,
                error: &error,
            };
            group(
                &mut content,
                "bar/items",
                e.text("settings.bar.group.items")?,
                rows.items()?,
                None,
            );
            let apps = rows.apps()?;
            if !apps.is_empty() {
                group(
                    &mut content,
                    "bar/apps",
                    e.text("settings.bar.group.apps")?,
                    apps,
                    None,
                );
            }
        } else if let Some(p) = page.filter(|p| p.id == "region") {
            content.extend(self.region.timezone(
                e,
                types,
                session,
                self.errors.get(crate::region::TIMEZONE).map(String::as_str),
            )?);
            let items = [crate::region::LANGUAGE, crate::region::FORMAT].map(|key| Item::Key {
                key: key.into(),
                visible_when: None,
                sensitive_when: None,
            });
            let rows = self.items(&items, &format!("{}/locale", p.id), types, session, e)?;
            group(
                &mut content,
                "region/locale",
                e.text("settings.region.locale.group")?,
                rows,
                None,
            );
        } else if let Some(p) = page.filter(|p| p.id == "appearance") {
            sectioned.set(true);
            for (i, g) in p.groups.iter().enumerate() {
                let id = format!("{}/{i}", p.id);
                let mut rows = vec![];
                for (n, item) in g.items.iter().enumerate() {
                    if item.visible_when().is_some_and(|w| !w.holds(session)) {
                        continue;
                    }
                    let shown = |key: &str| {
                        self.held
                            .get(key)
                            .map(|h| h.value.clone())
                            .or_else(|| session.shown(key).cloned())
                    };
                    let error = |key: &str| self.errors.get(key).cloned();
                    let row = crate::appearance::Row {
                        id: format!("{id}/{n}"),
                        types,
                        session,
                        exports: e,
                        shown: &shown,
                        error: &error,
                    };
                    match item {
                        Item::Custom { name, i18n, .. } if name == "accentPicker" => {
                            rows.extend(row.accent(item, i18n.as_deref().unwrap_or_default())?)
                        }
                        Item::Custom { name, i18n, .. } => rows.extend(row.font(
                            item,
                            name,
                            i18n.as_deref().unwrap_or_default(),
                        )?),
                        Item::Decoration { name, .. } if name == "nightScheduleTimes" => {
                            rows.extend(row.schedule(item)?)
                        }
                        Item::Decoration { name, .. } => {
                            return Err(format!("appearance: no decoration {name}"));
                        }
                        _ => rows.extend(self.items(
                            std::slice::from_ref(item),
                            &format!("{id}/{n}"),
                            types,
                            session,
                            e,
                        )?),
                    }
                }
                if rows.is_empty() {
                    continue;
                }
                if let Some(label) = g.i18n.as_ref().filter(|label| !label.is_empty()) {
                    group(&mut content, &id, e.text(label)?, rows, None);
                } else {
                    content.push(
                        nk::Group::new(
                            format!("{id}/group"),
                            nk::Column::new(format!("{id}/rows"), rows),
                        )
                        .into(),
                    );
                }
            }
        } else if page.is_some_and(|p| p.id == crate::wallpaper_page::PAGE) {
            let error = |key: &str| self.errors.get(key).cloned();
            let rows = crate::wallpaper_page::Rows {
                types,
                session,
                exports: e,
                page: &self.wallpaper,
                error: &error,
            };
            let key = |k: &str| Item::Key {
                key: k.into(),
                visible_when: None,
                sensitive_when: None,
            };
            let mut picture = rows.picture()?;
            picture.extend(self.items(
                &[key("wallpaper.transition")],
                "wallpaper/transition",
                types,
                session,
                e,
            )?);
            if !picture.is_empty() {
                group(
                    &mut content,
                    "wallpaper/picture",
                    e.text("settings.appearance.group.wallpaper")?,
                    picture,
                    None,
                );
            }
            if rows.screens() {
                let screens = self.items(
                    &[key("wallpaper.perMonitor")],
                    "wallpaper/screens",
                    types,
                    session,
                    e,
                )?;
                if !screens.is_empty() {
                    group(
                        &mut content,
                        "wallpaper/screens",
                        e.text("settings.wallpaper.group.screens")?,
                        screens,
                        None,
                    );
                }
            }
            let mut rotation = self.items(
                &[key("wallpaper.rotate")],
                "wallpaper/rotation",
                types,
                session,
                e,
            )?;
            rotation.extend(rows.rotation()?);
            if !rotation.is_empty() {
                group(
                    &mut content,
                    "wallpaper/rotation",
                    e.text("settings.wallpaper.group.rotation")?,
                    rotation,
                    None,
                );
            }
        } else if let Some(p) = page.filter(|p| p.id == crate::ai::PAGE) {
            for (i, g) in p
                .groups
                .iter()
                .enumerate()
                .filter(|(_, g)| crate::ai::drawn(g))
            {
                let id = format!("{}/{i}", p.id);
                let mut rows = vec![];
                for (n, item) in g.items.iter().enumerate() {
                    if item.visible_when().is_some_and(|w| !w.holds(session)) {
                        continue;
                    }
                    let at = format!("{id}/{n}");
                    match item {
                        Item::Custom { name, i18n, .. } => rows.extend(crate::ai::fact(
                            name,
                            i18n.as_deref().unwrap_or_default(),
                            &at,
                            session,
                            types,
                            e,
                        )?),
                        _ => rows.extend(self.items(
                            std::slice::from_ref(item),
                            &at,
                            types,
                            session,
                            e,
                        )?),
                    }
                }
                if rows.is_empty() {
                    continue;
                }
                sectioned.set(true);
                let footer = g
                    .footer
                    .as_ref()
                    .filter(|_| g.footer_when.as_ref().is_none_or(|p| p.holds(session)))
                    .map(|key| e.text(key))
                    .transpose()?;
                if let Some(label) = g.i18n.as_ref().filter(|label| !label.is_empty()) {
                    group(&mut content, &id, e.text(label)?, rows, footer);
                } else {
                    content.push(
                        nk::Group::new(
                            format!("{id}/group"),
                            nk::Column::new(format!("{id}/rows"), rows),
                        )
                        .into(),
                    );
                    if let Some(text) = footer {
                        content.push(group_footer(&id, text, small()).into());
                    }
                }
            }
        } else if page.is_some_and(own) {
            content.extend(self.about.content(e, types)?);
        } else if let Some(p) = page {
            for (i, g) in p.groups.iter().enumerate() {
                let id = format!("{}/{i}", p.id);
                let rows = self.items(&g.items, &id, types, session, e)?;
                sectioned.set(true);
                let footer = g
                    .footer
                    .as_ref()
                    .filter(|_| g.footer_when.as_ref().is_none_or(|p| p.holds(session)))
                    .map(|key| e.text(key))
                    .transpose()?;
                if let Some(label) = g.i18n.as_ref().filter(|label| !label.is_empty()) {
                    group(&mut content, &id, e.text(label)?, rows, footer);
                } else {
                    content.push(
                        nk::Group::new(
                            format!("{id}/group"),
                            nk::Column::new(format!("{id}/rows"), rows),
                        )
                        .into(),
                    );
                    if let Some(text) = footer {
                        content.push(group_footer(&id, text, small()).into());
                    }
                }
            }
        } else {
            content.push(
                nk::Label::new(
                    "loading",
                    if session.store().is_none() {
                        e.text("settings.native.loading")?
                    } else {
                        config_unavailable(e)
                    },
                    body(),
                )
                .into(),
            );
        }
        let title = if sub == Some(crate::bar::CLOCK_PAGE) {
            Some(e.text("settings.bar.item.clock")?)
        } else if sub == Some(crate::applications::ADD) {
            Some(e.text("settings.autostart.add.title")?)
        } else if let Some(name) = sub.and_then(|id| self.applications.app_title(id)) {
            Some(name)
        } else if let Some(name) = sub.and_then(|id| self.users.title(id)) {
            Some(name)
        } else {
            page.map(|p| e.text(&p.label)).transpose()?
        }
        .unwrap_or(e.text("settings.native.application")?)
        .to_owned();
        // A page made only of sections spaces them as sections; the pages that lay out
        // their own groups keep the plain gap until they are built from sections too.
        let gap = if sectioned.get() {
            nk::Section::SPACING
        } else {
            Space::S3
        };
        Ok((content, title, gap))
    }
    fn items(
        &self,
        items: &[Item],
        prefix: &str,
        types: &nk::TypeScale,
        s: &Session,
        e: &Exports,
    ) -> Result<Vec<Node>, String> {
        let mut nodes = Vec::new();
        for (i, item) in items.iter().enumerate() {
            let id = format!("{prefix}/{i}");
            match item {
                Item::Disclosure { i18n, items } => nodes.push(
                    nk::Expander::new(
                        id.clone(),
                        e.text(i18n)?.to_owned(),
                        format!("disclosure:{id}"),
                        self.open.get(&id).copied().unwrap_or(true),
                    )
                    .child(nk::Column::new(
                        format!("{id}/items"),
                        self.items(items, &id, types, s, e)?,
                    ))
                    .into(),
                ),
                Item::Key {
                    key,
                    visible_when,
                    sensitive_when,
                } => {
                    let Some(entry) = s.store().and_then(|s| s.key(key)) else {
                        continue;
                    };
                    if !entry.available || visible_when.as_ref().is_some_and(|p| !p.holds(s)) {
                        continue;
                    }
                    let language = key == crate::region::LANGUAGE;
                    let pending = entry.settings_only() && s.pending(key);
                    let disabled = !s.available()
                        || pending
                        || !entry.writable()
                        || language && (self.region.waiting() || s.pending(key))
                        || sensitive_when.as_ref().is_some_and(|p| !p.holds(s));
                    let ui = &entry.entry["ui"];
                    let result = (|| -> Result<(), String> {
                        let title = ui["title"]
                            .as_str()
                            .ok_or_else(|| format!("{key}: no title"))?;
                        let language_status =
                            language.then(|| self.region.language_status(e)).flatten();
                        let authenticating = pending && entry.value == Some(Value::Bool(false));
                        let subtitle = authenticating
                            .then(|| {
                                e.optional_text(
                                    "settings.ai.auth-pending",
                                    "Waiting for authentication…",
                                )
                            })
                            .or(language_status)
                            .or_else(|| self.errors.get(key).map(String::as_str))
                            .or(ui["subtitle"].as_str());
                        let shown = self
                            .held
                            .get(key)
                            .map(|h| &h.value)
                            .or_else(|| s.shown(key));
                        let name = format!("key/{key}");
                        let action = format!("set:{key}");
                        let kind = ui["control"].as_str().unwrap_or_default();
                        if kind == "listbox" {
                            let choices = choices(key, &entry.entry, kind, shown)?;
                            let selected = choices.iter().position(|(_, v)| Some(v) == shown);
                            let options = choices
                                .into_iter()
                                .enumerate()
                                .map(|(i, (label, _))| {
                                    let option = nk::ListBoxOption::new(label);
                                    match ui["options"][i]["icon"].as_str() {
                                        Some(icon) => option.icon(icon),
                                        None => option,
                                    }
                                })
                                .collect();
                            nodes.push(
                                nk::ListBox::new(
                                    name,
                                    title,
                                    action,
                                    options,
                                    types.style(Type::Body, Weight::Regular),
                                )
                                .selected(selected)
                                .enabled(!disabled)
                                .into(),
                            );
                            if let Some(subtitle) = subtitle {
                                nodes.push(
                                    nk::Label::new(
                                        format!("{id}/subtitle"),
                                        subtitle,
                                        types.style(Type::Small, Weight::Regular),
                                    )
                                    .ink(Ink::Dim)
                                    .into(),
                                );
                            }
                            return Ok(());
                        }
                        // What a reader says after the control's name: its row's second line.
                        let said = subtitle.unwrap_or_default();
                        let control: Node = match kind {
                            "toggle" => nk::Switch::new(
                                name,
                                title,
                                action,
                                shown.and_then(Value::as_bool).unwrap_or(false),
                            )
                            .enabled(!disabled)
                            .description(said)
                            .into(),
                            "segmented" | "preset" | "dropdown" => {
                                let choices = choices(key, &entry.entry, kind, shown)?;
                                let chosen = choices
                                    .iter()
                                    .position(|(_, v)| Some(v) == shown)
                                    .unwrap_or(0);
                                let options = choices.into_iter().map(|(label, _)| label).collect();
                                if kind == "dropdown" {
                                    nk::DropDown::new(name, title, action, options, chosen)
                                        .enabled(!disabled)
                                        .description(said)
                                        .into()
                                } else {
                                    nk::SegmentedControl::new(name, title, action, options, chosen)
                                        .enabled(!disabled)
                                        .into()
                                }
                            }
                            "slider" => {
                                let spec = row_values::slider(key, &entry.entry)?;
                                let mut slider = nk::SliderRange::new(
                                    spec.min.into(),
                                    spec.max.into(),
                                    spec.step.into(),
                                    shown.and_then(Value::as_number).unwrap_or(0.)
                                        * f64::from(spec.factor),
                                );
                                slider.decimals = spec.decimals;
                                slider.unit = spec.unit;
                                let icons = ui["slider"]["icons"]
                                    .as_array()
                                    .map(|a| {
                                        a.iter()
                                            .map(|i| {
                                                i.as_str()
                                                    .map(|i| {
                                                        i.trim_end_matches("-symbolic").to_owned()
                                                    })
                                                    .ok_or_else(|| format!("{key}: invalid icon"))
                                            })
                                            .collect::<Result<Vec<_>, _>>()
                                    })
                                    .transpose()?
                                    .map(|a| {
                                        a.try_into()
                                            .map_err(|_| format!("{key}: expected two icons"))
                                    })
                                    .transpose()?;
                                let end = nk::SliderEnd::new(
                                    name,
                                    title,
                                    action,
                                    slider,
                                    types.style(Type::Small, Weight::Regular),
                                )
                                .enabled(!disabled);
                                match icons {
                                    Some(icons) => end.icons(icons).into(),
                                    None => end.into(),
                                }
                            }
                            _ => return Err(format!("{key}: unsupported ordinary row")),
                        };
                        let mut row = nk::ListRow::new(
                            id.as_str(),
                            title,
                            types.style(Type::Body, Weight::Regular),
                        )
                        .trailing(control)
                        .enabled(!disabled);
                        if let Some(subtitle) = subtitle {
                            row = row.subtitle(subtitle, types.style(Type::Small, Weight::Regular));
                        }
                        nodes.push(row.into());
                        Ok(())
                    })();
                    if let Err(error) = result {
                        nk::diagnostics::warning(format!("Settings row {key}: {error}"));
                        nodes.push(
                            nk::ListRow::new(
                                id,
                                ui["title"].as_str().unwrap_or(key),
                                types.style(Type::Body, Weight::Regular),
                            )
                            .subtitle(
                                e.optional_text("settings.about.unavailable", "Unavailable"),
                                types.style(Type::Small, Weight::Regular),
                            )
                            .enabled(false)
                            .into(),
                        );
                    }
                }
                _ => return Err("custom item reached ordinary page".into()),
            }
        }
        Ok(nodes)
    }
}
fn choices(
    key: &str,
    entry: &serde_json::Value,
    kind: &str,
    shown: Option<&Value>,
) -> Result<Vec<(String, Value)>, String> {
    let current = shown.map(Value::predicate_text).unwrap_or_default();
    let mut options: Vec<(String, Value)> = if kind == "dropdown" {
        row_values::dropdown_options(entry, &current)?
            .into_iter()
            .map(|(value, label)| (label, Value::Text(value)))
            .collect()
    } else {
        row_values::choice_options(key, entry, kind)?
    };
    // A number key's options are written as text in the schema: compare and apply numbers.
    if entry["type"] == "number" {
        for (_, v) in &mut options {
            if let Value::Text(t) = v
                && let Ok(n) = t.parse::<f64>()
            {
                *v = Value::Number(n);
            }
        }
    }

    if let Some(value) = shown
        && !options.iter().any(|(_, v)| v == value)
    {
        options.push((value.predicate_text(), value.clone()));
    }
    Ok(options)
}
fn config_unavailable(e: &Exports) -> &str {
    e.optional_text(
        "settings.native.unavailable",
        "Settings service unavailable",
    )
}

fn failure(error: &ApplyError, e: &Exports) -> String {
    match error {
        ApplyError::Invalid(s) | ApplyError::Failed(s) => s,
        // The daemon's reason is for its log.
        ApplyError::Denied(_) => e.optional_text(
            "settings.native.denied",
            "Not allowed from this copy of Settings. Reopen Settings to change it.",
        ),
        ApplyError::Unconfirmed => e.optional_text(
            "settings.ai.unconfirmed",
            "Permission not confirmed. Try again to enable it.",
        ),
        ApplyError::NoReply | ApplyError::Unavailable => config_unavailable(e),
    }
    .to_owned()
}

/// A group's footer: dim small text that wraps to the content's width. On one line, a long
/// footer sets the width of the whole column and pushes the page past the window's edge.
fn group_footer(id: &str, text: &str, style: nk::TextStyle) -> nk::Label {
    nk::Label::new(format!("{id}/footer"), text, style)
        .ink(Ink::Dim)
        .wrap()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_group_footer_wraps_instead_of_widening_the_page() {
        let style = nk::TextStyle::default();
        let text = "A footer long enough to need more than one line in any window";
        assert_eq!(
            Node::from(group_footer("ai/0", text, style.clone())),
            Node::from(
                nk::Label::new("ai/0/footer", text, style)
                    .ink(Ink::Dim)
                    .lines(usize::MAX)
            )
        );
    }

    #[test]
    fn invalid_config_metadata_disables_only_its_row() {
        let exports = Exports::load(&Exports::root()).unwrap();
        let types = nk::TypeScale::load(
            &exports,
            &nk_platform::portal::Appearance {
                accent: [0., 136. / 255., 1.],
                dark: true,
                reduce_transparency: false,
                window_background: "tinted".into(),
                reduced_motion: true,
                font: "Inter 11".into(),
                text_scale: 1.,
            },
        )
        .unwrap();
        let (mut session, _) = Session::start();
        let snapshot = serde_json::json!({
            "schemaVersion": 1,
            "keys": {
                "slider": {
                    "type": "number", "value": 35, "min": 0,
                    "available": true, "writable": true,
                    "ui": {"title": "Test slider", "control": "slider"}
                },
                "switch": {
                    "type": "boolean", "value": false,
                    "available": true, "writable": true,
                    "ui": {"title": "Test switch", "control": "toggle"}
                }
            }
        });
        session.handle(crate::session::Raw::Snapshot(Ok((
            7,
            1,
            snapshot.to_string(),
        ))));
        let items = ["slider", "switch"].map(|key| Item::Key {
            key: key.into(),
            visible_when: None,
            sensitive_when: None,
        });
        let rows = Model::default()
            .items(&items, "test", &types, &session, &exports)
            .unwrap();
        let disabled = nk::ListRow::new(
            "test/0",
            "Test slider",
            types.style(Type::Body, Weight::Regular),
        )
        .subtitle(
            exports.optional_text("settings.about.unavailable", "Unavailable"),
            types.style(Type::Small, Weight::Regular),
        )
        .enabled(false);
        let healthy = nk::ListRow::new(
            "test/1",
            "Test switch",
            types.style(Type::Body, Weight::Regular),
        )
        .trailing(nk::Switch::new(
            "key/switch",
            "Test switch",
            "set:switch",
            false,
        ));
        assert_eq!(rows, [Node::from(disabled), Node::from(healthy)]);
    }

    #[test]
    fn a_failed_reply_keeps_its_error_while_restoring_the_canonical_value() {
        let root = std::env::var_os("NK_SETTINGS_DATA")
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|| {
                std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                    .join("../../build/settings-data")
            });
        let exports = Exports::load(&root).unwrap();
        let (mut session, _) = Session::start();
        session.handle(crate::session::Raw::Snapshot(Ok((7,1,serde_json::json!({"schemaVersion":1,"keys":{"switch":{"type":"boolean","value":false,"available":true,"writable":true}}}).to_string()))));
        session.apply("switch", Value::Bool(true)).unwrap();
        let (notices, _) = session.handle(crate::session::Raw::Reply {
            key: "switch".into(),
            epoch: 7,
            result: Err(ApplyError::Invalid("refused".into())),
        });
        let mut model = Model::default();
        model.notices(&notices, &exports);
        assert_eq!(session.shown("switch"), Some(&Value::Bool(false)));
        assert_eq!(
            model.errors.get("switch").map(String::as_str),
            Some("refused")
        );
        model.notices(&[Notice::Changed(vec!["switch".into()])], &exports);
        assert!(!model.errors.contains_key("switch"));
    }
}
