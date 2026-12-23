// SPDX-License-Identifier: GPL-3.0-or-later
//! Same-surface detail views. Row identities follow backend paths, never list positions.
use super::*;
use crate::menu::Label;
use nk::prelude::*;
use nk::shell::HostView;
use serde_json::Value;

#[derive(Clone, Debug, PartialEq)]
pub enum Action {
    WiredPower(String, bool),
    Deactivate(String),
    ClipboardList,
    ClipboardConfirm(bool),
    Clipboard {
        id: Option<String>,
        revision: u64,
        remove: bool,
        wipe: bool,
    },
    Call {
        owner: String,
        action: Box<Action>,
    },
    WithActivation {
        action: Box<Action>,
        token: nk_wayland::ActivationToken,
    },
    Back,
    Number(&'static str, i32),
    Time(&'static str, i32),
    Brightness {
        device: String,
        epoch: u64,
        min: u32,
        max: u32,
        percent: f64,
    },
    WifiPower(bool),
    Scan(String),
    Connect {
        device: String,
        ap: String,
        uuid: String,
    },
    Disconnect(String),
    Activate(String),
    Bluetooth {
        device: String,
        connect: bool,
    },
    AudioDefault(String),
    AudioVolume(String, f64),
    AudioMute(String, bool),
    Player(String),
    Media(&'static str),
    Seek {
        player: String,
        revision: u64,
        seconds: f64,
    },
    BluetoothPower(String, bool),
    Pref(&'static str, crate::menu::PrefValue),
    SetMode(&'static str),
    ToggleAudio,
    Capture {
        mode: &'static str,
        copy: bool,
    },
    Record {
        mode: &'static str,
        audio: bool,
    },
    StopRecording,
}
impl Action {
    pub fn coalescing_key(&self) -> Option<String> {
        Some(match self {
            Self::Call { owner, action } => format!("{owner}:{}", action.coalescing_key()?),
            Self::AudioVolume(path, _) => format!("volume:{path}"),
            Self::Number(key, _) | Self::Time(key, _) => format!("config:{key}"),
            Self::Brightness { device, epoch, .. } => format!("brightness:{device}:{epoch}"),
            Self::Seek {
                player, revision, ..
            } => format!("seek:{player}:{revision}"),
            _ => return None,
        })
    }
    /// The same switch action, asking for `on`: what a click on a switch the user has just
    /// moved sends next, whatever the service last said.
    fn toward(self, on: bool) -> Self {
        match self {
            Self::WiredPower(device, _) => Self::WiredPower(device, on),
            Self::WifiPower(_) => Self::WifiPower(on),
            Self::BluetoothPower(adapter, _) => Self::BluetoothPower(adapter, on),
            Self::AudioMute(node, _) => Self::AudioMute(node, on),
            Self::Pref(key, crate::menu::PrefValue::Bool(_)) => {
                Self::Pref(key, crate::menu::PrefValue::Bool(on))
            }
            other => other,
        }
    }
    pub fn connects(&self) -> bool {
        match self {
            Self::Connect { .. } | Self::Activate(_) | Self::Bluetooth { connect: true, .. } => {
                true
            }
            Self::Call { action, .. } | Self::WithActivation { action, .. } => action.connects(),
            _ => false,
        }
    }
}

#[derive(Clone, Debug)]
pub struct Row {
    key: String,
    label: Label,
    description: String,
    pub action: Option<Action>,
    pub value: Option<(f64, f64, f64)>,
    checked: Option<bool>,
    /// Whether `checked` is shown as a switch at the row's end (VIEW.md §12.6) rather than as
    /// a choice's mark at its start.
    switch: bool,
    /// Whether `checked` is one choice of several, a radio mark, and not a check of its own.
    exclusive: bool,
    /// A fact, not a control: what stands at the end of the row, beside its name.
    fact: Option<String>,
    /// Its name and nothing to do or to know beside it: a page with nothing to show, an error.
    note: bool,
    /// What it acts on, over the rows that act on the same (an output, a program).
    section: Option<String>,
    /// How it stands now, before its description.
    state: Option<&'static str>,
    max_write: Option<f64>,
    owner: String,
    pub id: u64,
    thumbnail: Option<(u64, String)>,
}
impl Row {
    fn new(key: impl Into<String>, label: Label, action: Option<Action>) -> Self {
        Self {
            key: key.into(),
            label,
            description: String::new(),
            action,
            value: None,
            checked: None,
            switch: false,
            exclusive: false,
            fact: None,
            note: false,
            section: None,
            state: None,
            max_write: None,
            owner: String::new(),
            id: 0,
            thumbnail: None,
        }
    }
    fn button(key: impl Into<String>, label: impl Into<String>, action: Action) -> Self {
        Self::new(key, Label::Text(label.into()), Some(action))
    }
    fn key(key: &'static str, action: Action) -> Self {
        Self::new(key, Label::Key(key), Some(action))
    }
    fn owner(mut self, owner: &str) -> Self {
        self.owner = owner.to_owned();
        self
    }
    fn max_write(mut self, value: f64) -> Self {
        self.max_write = Some(value);
        self
    }
    fn section(mut self, name: &str) -> Self {
        self.section = Some(name.to_owned());
        self
    }
    fn fact(key: impl Into<String>, label: Label, value: impl Into<String>) -> Self {
        let mut row = Self::new(key, label, None);
        row.fact = Some(value.into());
        row
    }
    fn note(key: impl Into<String>, label: Label) -> Self {
        let mut row = Self::new(key, label, None);
        row.note = true;
        row
    }
    /// What it is called, and the second line under it.
    fn words(&self, look: Option<&Look>) -> Words {
        let text = |label: &Label| {
            look.map_or_else(
                || match label {
                    Label::Key(k) => k.to_string(),
                    Label::Text(t) => t.clone(),
                },
                |l| l.text_of(label),
            )
        };
        let state = self.state.map(|key| text(&Label::Key(key)));
        let under = [state, Some(self.description.clone())];
        let title = text(&self.label);
        Words {
            said: match &self.section {
                Some(on) if *on != title => format!("{title} · {on}"),
                _ => title.clone(),
            },
            title,
            under: under
                .into_iter()
                .flatten()
                .filter(|t| !t.is_empty())
                .collect::<Vec<_>>()
                .join(" · "),
        }
    }
    /// Something connected or not, which a click turns: a check at the row's start.
    fn toggle(mut self, checked: bool) -> Self {
        self.checked = Some(checked);
        self
    }
    /// One choice of several: a radio mark at the row's start.
    fn choice(mut self, chosen: bool) -> Self {
        self.exclusive = true;
        self.toggle(chosen)
    }
    /// A setting that is on or off: a switch at the row's end, where TS had a `Gtk.Switch`.
    fn switch(mut self, on: bool) -> Self {
        self.checked = Some(on);
        self.switch = true;
        self
    }
    fn slider(mut self, min: f64, max: f64, current: f64) -> Self {
        self.value = Some((min, max, current.clamp(min, max)));
        self
    }
}

/// The page's own words: its name, over its rows, and what takes an entry away.
struct Named {
    page: String,
    remove: String,
}
/// A row's text, translated.
struct Words {
    title: String,
    /// What a reader calls its control: with what it acts on, when a page has several alike.
    said: String,
    under: String,
}

pub struct Detail {
    pub page: &'static str,
    /// FixedState alone, as a bar widget's own panel: no Back row, nothing to go back to.
    pub alone: bool,
    pub rows: Vec<Row>,
    pub panel: [f64; 4],
    ids: HashMap<String, u64>,
    next_id: u64,
    pub mode: &'static str,
    pub audio: bool,
    pub clipboard_confirm: bool,
    pub error: String,
    pub max_height: f64,
    /// The output's scale, for crisp edges.
    pub scale: f64,
    appearance: Option<nk_platform::portal::Appearance>,
    /// Switches the user moved, by row key: the state asked for and when. A switch shows it,
    /// and its next click asks for the other, until the service reports it or `PENDING`
    /// passes (VIEW.md §12.6); a stale snapshot never turns a click into a repeat.
    pending: HashMap<String, (bool, std::time::Instant)>,
}
/// How long a switch shows what was asked for without the service confirming it.
pub(super) const PENDING: std::time::Duration = std::time::Duration::from_secs(6);
/// The view's scroll region: the rows past the output's height scroll.
const LIST: &str = "list";
/// Ids for the view's few regions, under the CC's other washes.
const REGIONS: u32 = 100000;
fn row_key(id: u64) -> nk::Key {
    nk::Key::from(format!("r{id}"))
}
fn row_of(key: &nk::Key) -> Option<u64> {
    key.0.strip_prefix('r')?.split('/').next()?.parse().ok()
}
/// A time of day, in minutes, as the kit's field reads it; and back.
fn clock(minutes: i32) -> String {
    format!("{:02}:{:02}", minutes / 60, minutes % 60)
}
fn minutes(clock: &str) -> Option<i32> {
    let (h, m) = clock.split_once(':')?;
    Some(h.parse::<i32>().ok()? * 60 + m.parse::<i32>().ok()?)
}
impl Detail {
    pub fn new(page: &'static str, generation: u64) -> Self {
        Self {
            page,
            alone: false,
            rows: vec![],
            panel: [0.; 4],
            ids: HashMap::new(),
            next_id: generation * 10000,
            mode: if page == "screenshot" {
                "area"
            } else {
                "screen"
            },
            audio: false,
            clipboard_confirm: false,
            error: String::new(),
            max_height: 1080.,
            scale: 1.,
            appearance: None,
            pending: HashMap::new(),
        }
    }
    /// The rows for `status`, laid out in `panel` when the look is there (without it, as in
    /// tests that lay out themselves, only the model changes).
    pub fn refresh(
        &mut self,
        view: &mut HostView,
        status: &Status,
        panel: [f64; 4],
        look: Option<&mut Look>,
    ) {
        self.model(status);
        self.panel = panel;
        let Some(look) = look else {
            return;
        };
        if self.appearance.as_ref() != Some(&look.appearance) {
            self.appearance = Some(look.appearance.clone());
            let types = nk::TypeScale::load(&look.exports, &look.appearance)
                .map_err(|e| eprintln!("nidara-shell: the view has no type scale: {e}"));
            let tokens = crate::nc_view::tokens(&look.exports, &look.appearance)
                .map_err(|e| eprintln!("nidara-shell: the CC detail has no tokens: {e}"));
            match (tokens, types) {
                (Ok(t), Ok(ty)) => view.set_style(t, ty, look.appearance.reduced_motion),
                _ => view.clear_style(),
            }
        }
        let words: Vec<_> = self.rows.iter().map(|r| r.words(Some(look))).collect();
        let named = Named {
            page: look.text_of(&Label::Key(name_key(self.page))),
            remove: super::edit::Editor::action_label("Remove", Some(look)),
        };
        self.lay(view, &mut look.text, &words, &named, panel);
    }
    fn model(&mut self, status: &Status) {
        let mut rows = rows(self.page, status, self.mode, self.audio);
        if self.page == "clipboard" && self.clipboard_confirm {
            rows.retain(|r| !matches!(r.action, Some(Action::ClipboardConfirm(_))));
            rows.push(Row::key(
                "widget.clipboard.clear.cancel",
                Action::ClipboardConfirm(false),
            ));
            rows.push(Row::key(
                "widget.clipboard.clear.confirm",
                Action::Clipboard {
                    id: None,
                    revision: status.aux.clip_revision,
                    remove: false,
                    wipe: true,
                },
            ));
        }
        if !self.error.is_empty() {
            rows.insert(0, Row::note("error", Label::Key("shell.cc.action-failed")));
        }
        // Alone, the capsule under which it hangs names the page, and the reader hears it as
        // the panel's name.
        if !self.alone {
            rows.insert(0, Row::key("cc.detail.back", Action::Back));
        }
        for row in &mut rows {
            let identity = format!("{}:{}", row.owner, row.key);
            row.id = *self.ids.entry(identity).or_insert_with(|| {
                self.next_id += 1;
                self.next_id
            });
        }
        let now = std::time::Instant::now();
        for row in rows.iter_mut().filter(|r| r.switch) {
            let (Some(truth), Some(&(want, at))) = (row.checked, self.pending.get(&row.key)) else {
                continue;
            };
            if truth == want || now.saturating_duration_since(at) >= PENDING {
                self.pending.remove(&row.key);
            } else if row.action.is_some() {
                row.checked = Some(want);
                row.action = row.action.take().map(|a| a.toward(!want));
            }
        }
        self.rows = rows;
    }
    /// A switch waits past `PENDING` for its service: the page must be built again to show
    /// what the service says.
    pub fn pending_due(&self) -> bool {
        let now = std::time::Instant::now();
        self.pending
            .values()
            .any(|&(_, at)| now.saturating_duration_since(at) >= PENDING)
    }
    /// A write failed: no switch keeps showing what it asked for.
    pub fn write_failed(&mut self) {
        self.pending.clear();
    }

    /// The view: the page's name with the way back, then its rows in the kit's groups, in a
    /// region that scrolls when the output is short.
    fn tree(&self, words: &[Words], named: &Named) -> nk::Node {
        use nk::{Node, Padding, Space, Type};
        let mut parts: Vec<Node> = vec![];
        // A section's title, unless its first row is already it (an output, chosen there).
        let mut groups: Vec<(Option<&str>, bool, u64, Vec<Node>)> = vec![];
        for (row, words) in self.rows.iter().zip(words) {
            if row.action == Some(Action::Back) {
                parts.push(
                    nk::Row::new(
                        "header",
                        vec![
                            nk::Button::icon(row_key(row.id), &words.title, "nd-pan-start", "row")
                                .into(),
                            nk::Label::new("header/title", &named.page)
                                .style(Type::Subtitle)
                                .lines(1)
                                .grow()
                                .into(),
                        ],
                    )
                    .gap(Space::S2)
                    .align(nk::Align::Center)
                    .into(),
                );
                continue;
            }
            let section = row.section.as_deref();
            let node = self.row_node(row, words, named);
            match groups.last_mut() {
                Some((s, _, _, rows)) if *s == section => rows.push(node),
                _ => {
                    let titled = section.is_some_and(|s| s != words.title);
                    groups.push((section, titled, row.id, vec![node]));
                }
            }
        }
        for (section, titled, id, rows) in groups {
            let group = nk::Group::new(
                format!("group/{id}"),
                nk::Column::new(format!("group/{id}/rows"), rows),
            );
            parts.push(match section.filter(|_| titled) {
                Some(title) => nk::Section::new(format!("section/{id}"), title, group).into(),
                None => group.into(),
            });
        }
        nk::Scroll::new(
            LIST,
            nk::Column::new("rows", parts)
                .gap(Space::S4)
                .padding(Padding::all(Space::S4)),
        )
        .into()
    }
    /// One row, the kit's: its control bears the row's key.
    fn row_node(&self, row: &Row, words: &Words, named: &Named) -> nk::Node {
        use nk::{Ink, Role, Space};
        let key = row_key(row.id);
        let id = row.id;
        let k = move |part: &str| format!("r{id}/{part}");
        let enabled = row.action.is_some();
        let titled = |r: nk::ListRow| {
            if words.under.is_empty() {
                r
            } else {
                r.subtitle(&words.under)
            }
        };
        // What it ends with responds; the row around it does not (VIEW.md §13.6).
        let holds = |end: nk::Node| {
            titled(nk::ListRow::new(k("row"), &words.title))
                .enabled(enabled)
                .trailing(end)
                .into()
        };
        if let Some(value) = &row.fact {
            return nk::ListRow::new(key, &words.title)
                .trailing(nk::Label::new(k("value"), value).ink(Ink::Secondary))
                .into();
        }
        if row.note {
            return titled(nk::ListRow::new(key, &words.title)).into();
        }
        if let Some(Action::Time(_, at)) = row.action {
            return holds(nk::TimeField::new(key, &words.said, "time", &clock(at)).into());
        }
        if let Some((min, max, current)) = row.value {
            let (step, unit) = match row.action {
                Some(Action::Number("nightlight.temperature", _)) => (100., " K"),
                Some(Action::AudioVolume(..) | Action::Brightness { .. }) => (1., " %"),
                _ => (1., ""),
            };
            let range = nk::SliderRange::new(min, max, step, current).unit(unit);
            return holds(
                nk::SliderEnd::new(key, &words.said, "row", range)
                    .enabled(enabled)
                    .into(),
            );
        }
        if let (true, Some(on)) = (row.switch, row.checked) {
            return holds(
                nk::Switch::new(key, &words.said, "row", on)
                    .enabled(enabled)
                    .description(&words.under)
                    .into(),
            );
        }
        let mut control = titled(nk::ListRow::new(key, &words.title))
            .action("row")
            .enabled(enabled);
        if let Some(on) = row.checked {
            let mark = if row.exclusive {
                nk::CheckButton::radio_drawn(k("check"), on)
            } else {
                nk::CheckButton::drawn(k("check"), on)
            };
            control = control.leading(mark).role(Role::Toggle).marked(on);
        }
        if let Some((revision, clip)) = &row.thumbnail
            && let Some(image) = crate::ccaux::thumbnail(*revision, clip)
        {
            control = control.leading(nk::DrawingArea::painted(
                k("thumb"),
                "",
                (THUMB, THUMB),
                move |c, f| {
                    c.image(
                        &image,
                        rect([f.origin.0, f.origin.1, THUMB, THUMB]),
                        ImageFit::Contain,
                    )
                },
            ));
        }
        if matches!(
            row.action,
            Some(Action::Clipboard {
                wipe: false,
                remove: false,
                ..
            })
        ) {
            return nk::Row::new(
                k("line"),
                vec![
                    nk::Node::from(control).grow(),
                    nk::Button::icon(k("remove"), &named.remove, "nd-window-close", "remove")
                        .into(),
                ],
            )
            .gap(Space::S2)
            .align(nk::Align::Center)
            .into();
        }
        control.into()
    }

    /// Laid out with the English words and no look, for a test.
    #[cfg(test)]
    pub fn lay_untranslated(&mut self, view: &mut HostView, s: &Status, panel: [f64; 4]) {
        self.refresh(view, s, panel, None);
        let words: Vec<_> = self.rows.iter().map(|r| r.words(None)).collect();
        let named = Named {
            page: crate::i18n::text(name_key(self.page)),
            remove: "Remove".into(),
        };
        let fonts = Arc::new(nk_text::FontSet::discover_required().unwrap());
        let mut text = nk_text::ParleyBackend::new(fonts).unwrap();
        self.lay(view, &mut text, &words, &named, panel);
    }

    /// Lays the rows out in `panel`: as tall as they are, up to the output's bottom, where
    /// they scroll.
    fn lay(
        &mut self,
        view: &mut HostView,
        text: &mut dyn nk_text::TextBackend,
        words: &[Words],
        named: &Named,
        panel: [f64; 4],
    ) {
        if view.types().is_none() {
            return;
        }
        let tree = self.tree(words, named);
        let room = (self.max_height - panel[1]).max(ROW_MIN);
        let mut bounds = [panel[0], panel[1], panel[2], room];
        view.show(&tree, bounds, self.scale, text);
        let content = view.state_mut().rect(&"rows".into()).map_or(room, |r| r[3]);
        if content < room {
            bounds[3] = content;
            view.show(&tree, bounds, self.scale, text);
        }
        self.panel = bounds;
    }
    /// The row the focus is on.
    pub fn focused(&self, view: &HostView) -> Option<u64> {
        view.state().focus().and_then(row_of)
    }
    fn row(&self, id: u64) -> Option<&Row> {
        self.rows.iter().find(|r| r.id == id)
    }
    pub fn key(&mut self, view: &mut HostView, key: &nk_wayland::Key) -> Option<Action> {
        use nk::shell::KeyInput as K;
        // Up and Down walk the rows; in a time field they turn the hour or the minute.
        let in_time = self
            .focused(view)
            .and_then(|id| self.row(id))
            .is_some_and(|r| matches!(r.action, Some(Action::Time(..))));
        let walk = match key.sym {
            0xffff => return self.focused(view).and_then(|id| self.named(id, "Remove")),
            0xff09 if key.shift => Some(K::ShiftTab),
            0xff09 => Some(K::Tab),
            0xfe20 => Some(K::ShiftTab),
            0xff54 if !in_time => Some(K::Tab),
            0xff52 if !in_time => Some(K::ShiftTab),
            _ => None,
        };
        if view.state_mut().focus().is_none() && walk.is_some() {
            // The first Tab lands on the first row that does something, as before.
            let first = self
                .rows
                .iter()
                .find(|r| r.action.is_some())
                .map(|r| r.id)?;
            self.focus_row(view, first);
            return None;
        }
        let a = match walk {
            Some(input) => view.state_mut().key(input),
            None => view.state_mut().key_event(key).1,
        };
        a.and_then(|a| self.activated(view, &a))
    }
    pub fn focus_row(&mut self, view: &mut HostView, id: u64) {
        if self.row(id).is_some() {
            view.state_mut().request(&row_key(id), false);
        }
    }
    /// Whether something in the page still moves (a switch sliding, the scroll bar fading):
    /// the bar keeps calling `tick` while it does.
    pub fn animating(&self, view: &HostView) -> bool {
        view.state().animating()
    }
    /// A frame of motion; true when anything changed and the page must be drawn again.
    pub fn tick(&mut self, view: &mut HostView, text: &mut dyn nk_text::TextBackend) -> bool {
        self.tick_at(view, text, std::time::Instant::now())
    }
    fn tick_at(
        &mut self,
        view: &mut HostView,
        text: &mut dyn nk_text::TextBackend,
        now: std::time::Instant,
    ) -> bool {
        let (Some(tokens), Some(types)) = (view.tokens(), view.types()) else {
            return false;
        };
        if !view.animating() {
            return false;
        }
        let (tokens, types) = (tokens.clone(), types.clone());
        view.state_mut().tick(tokens.with_types(&types), text, now);
        true
    }
    pub fn scroll(&mut self, view: &mut HostView, by: nk::shell::ScrollBy) -> bool {
        view.state_mut().scroll(by)
    }
    /// The list's offset into its rows.
    pub fn offset(&self, view: &HostView) -> f64 {
        view.state().window(&LIST.into()).map_or(0., |w| w.0)
    }
    /// The row a semantic target or the pointer names, at `p`.
    pub fn target(&self, view: &HostView, p: (f64, f64)) -> Option<u64> {
        view.state()
            .placed()
            .iter()
            .rev()
            .filter(|pl| matches!(pl.what, nk::shell::What::Control(_)) && pl.alpha > 0.)
            .find(|pl| pl.visible().is_some_and(|v| inside(v, p)))
            .and_then(|pl| row_of(&pl.key))
    }
    /// What a held slider asks as the pointer moves it; the host moves the pointer.
    pub fn slid(&mut self, view: &mut HostView) -> Option<Action> {
        let a = view.state_mut().slid()?;
        self.activated(view, &a)
    }
    /// What a press the host gave the page asks at once: a slider takes the value under the
    /// pointer; a field takes the focus.
    pub fn pressed(&mut self, view: &mut HostView, a: Option<nk::Activated>) -> Option<Action> {
        a.and_then(|a| self.activated(view, &a))
    }
    /// What the release asks: a row activates when released over itself; a slider reports
    /// its last value.
    pub fn released(&mut self, view: &mut HostView, a: Option<nk::Activated>) -> Option<Action> {
        a.and_then(|a| self.activated(view, &a))
    }
    /// What an activation of the view asks for.
    fn activated(&mut self, view: &mut HostView, a: &nk::Activated) -> Option<Action> {
        let id = row_of(&a.key)?;
        match a.action.as_str() {
            "remove" => self.named(id, "Remove"),
            "time" => match &a.value {
                Some(nk::Value::Text(t)) => self.action(id, minutes(t).map(f64::from)),
                _ => None,
            },
            _ => {
                let value = view.state_mut().value(&row_key(id));
                self.action(id, value)
            }
        }
    }
    pub fn action(&mut self, id: u64, value: Option<f64>) -> Option<Action> {
        if value.is_some_and(|v| !v.is_finite()) {
            return None;
        }
        let row = self.rows.iter().find(|r| r.id == id)?;
        let mut a = row.action.clone()?;
        let owner = row.owner.clone();
        if row.switch
            && let Some(on) = row.checked
        {
            self.pending
                .insert(row.key.clone(), (!on, std::time::Instant::now()));
        }
        if let (Action::Time(key, _), Some(v)) = (&a, value) {
            a = Action::Time(key, (v.round() as i32).clamp(0, 1439));
        } else if let Some((min, max, current)) = row.value {
            let v = value.unwrap_or(current).clamp(min, max);
            a = match a {
                Action::Seek {
                    player, revision, ..
                } => Action::Seek {
                    player,
                    revision,
                    seconds: v,
                },
                Action::AudioVolume(path, _) => {
                    Action::AudioVolume(path, v.min(row.max_write.unwrap_or(100.)) / 100.)
                }
                Action::Number(key, _) => Action::Number(key, v.round() as i32),
                Action::Brightness {
                    device,
                    epoch,
                    min,
                    max,
                    ..
                } => Action::Brightness {
                    device,
                    epoch,
                    min,
                    max,
                    percent: v,
                },
                other => other,
            };
        }
        match a {
            Action::ClipboardConfirm(on) => {
                self.clipboard_confirm = on;
                None
            }
            Action::Clipboard { wipe: true, .. } => {
                self.clipboard_confirm = false;
                Some(a)
            }
            Action::SetMode(mode) => {
                self.mode = mode;
                None
            }
            Action::ToggleAudio => {
                self.audio = !self.audio;
                None
            }
            other => Some(if owner.is_empty() {
                other
            } else {
                Action::Call {
                    owner,
                    action: Box::new(other),
                }
            }),
        }
    }
    pub fn named(&mut self, id: u64, name: &str) -> Option<Action> {
        let row = self.rows.iter().find(|r| r.id == id)?;
        match (&row.action, name) {
            (Some(Action::Clipboard { id, revision, .. }), "Remove") => Some(Action::Clipboard {
                id: id.clone(),
                revision: *revision,
                remove: true,
                wipe: false,
            }),
            _ => None,
        }
    }
    /// The page as the kit draws it, over its own base where the compositor draws no glass.
    pub fn paint(
        &mut self,
        view: &mut HostView,
        c: &mut Canvas,
        glyph: &mut dyn FnMut(&str, f64) -> Option<Arc<nk_icons::Icon>>,
        fallback: Option<Color>,
    ) {
        if view.tokens().is_none() {
            return;
        }
        if let Some(base) = fallback {
            c.rounded_rect(rect(self.panel), SQUARE_RADIUS, base);
        }
        if let Err(e) = view.paint(c, glyph, fallback.is_none()) {
            eprintln!("nidara-shell: the CC detail cannot be drawn: {e}");
        }
    }
    /// The washes the last painted frame declared.
    pub fn states(&self, view: &HostView) -> Vec<StateRegion> {
        view.frame().states.clone()
    }
}
/// A clipboard picture beside its entry.
const THUMB: f64 = 32.;
/// The least room a detail gets, on an output too short for it.
const ROW_MIN: f64 = 48.;
fn text(v: &Value, k: &str) -> String {
    v[k].as_str().unwrap_or("").to_owned()
}
fn array<'a>(v: &'a Value, k: &str) -> impl Iterator<Item = &'a Value> {
    v[k].as_array().into_iter().flatten()
}
fn rows(page: &str, s: &Status, mode: &'static str, audio: bool) -> Vec<Row> {
    let mut out = vec![];
    match page {
        "battery" => {
            if let Some(b) = s.battery {
                out.push(Row::note(
                    "battery-value",
                    Label::Text(format!("{:.0}%", b.fraction * 100.)),
                ));
                out.push(Row::note(
                    "battery-state",
                    Label::Text(super::battery_text(s, None)),
                ));
            }
        }
        "clipboard" => {
            out.push(Row::key("cc.detail.refresh", Action::ClipboardList));
            for entry in s.aux.clips.iter() {
                let mut row = Row::button(
                    format!("clip:{}:{}", s.aux.clip_revision, entry.id),
                    if entry.image {
                        crate::i18n::format("shell.cc.clip-image", &[("format", &entry.label)])
                    } else {
                        entry.label.clone()
                    },
                    Action::Clipboard {
                        id: Some(entry.id.clone()),
                        revision: s.aux.clip_revision,
                        remove: false,
                        wipe: false,
                    },
                );
                if entry.image {
                    row.thumbnail = Some((s.aux.clip_revision, entry.id.clone()));
                }
                out.push(row);
            }
            if s.aux.clips.is_empty() {
                out.push(Row::note(
                    "clipboard-empty",
                    Label::Key("widget.clipboard.empty"),
                ));
            } else {
                out.push(Row::key(
                    "widget.clipboard.clear",
                    Action::ClipboardConfirm(true),
                ));
            }
        }
        "ethernet" => {
            if let Some(d) = wired(s) {
                out.push(
                    Row::key(
                        "cc.ethernet.name",
                        Action::WiredPower(text(d, "path"), d["wiredEnabled"] != true),
                    )
                    .switch(d["wiredEnabled"] == true),
                );
                for (key, value) in [
                    (
                        "shell.cc.network-status",
                        if d["state"] == 100 {
                            crate::i18n::text("settings.network.status.connected")
                        } else {
                            crate::i18n::text("settings.network.status.disconnected")
                        },
                    ),
                    ("shell.cc.network-interface", text(d, "interface")),
                    (
                        "shell.cc.network-ip",
                        d["ip4"]["addresses"][0]["address"]
                            .as_str()
                            .unwrap_or("—")
                            .into(),
                    ),
                    (
                        "shell.cc.network-gateway",
                        d["ip4"]["gateway"].as_str().unwrap_or("—").into(),
                    ),
                ] {
                    out.push(Row::fact(key, Label::Key(key), value));
                }
            }
        }
        "vpn" => {
            for p in vpn_profiles(s) {
                let uuid = text(p, "uuid");
                let active = vpn_active(s).find(|a| a["uuid"] == uuid);
                let action = active.map_or_else(
                    || Action::Activate(uuid.clone()),
                    |a| Action::Deactivate(text(a, "path")),
                );
                out.push(
                    Row::button(format!("vpn:{uuid}"), text(p, "name"), action)
                        .toggle(active.is_some()),
                );
            }
        }
        "wifi" => {
            if let Some(n) = &s.details.network {
                out.push(
                    Row::key(
                        "cc.wifi.name",
                        Action::WifiPower(!n["wirelessEnabled"].as_bool().unwrap_or(false)),
                    )
                    .switch(n["wirelessEnabled"] == true),
                );
                let profiles: Vec<_> = array(n, "profiles").collect();
                for d in array(n, "devices").filter(|d| d["kind"] == 2) {
                    out.push(Row::key(
                        "settings.network.ap.scan",
                        Action::Scan(text(d, "path")),
                    ));
                }
                let networks = nk_platform::network::access_points(n);
                for (d, ap) in networks.into_iter().take(128) {
                    let current = d["activeAp"] == ap["path"];
                    let connected = current && d["state"] == 100;
                    let saved = nk_platform::network::saved_ap(n, d, ap);
                    let action = if !n["wirelessEnabled"].as_bool().unwrap_or(false) {
                        None
                    } else if current {
                        Some(Action::Disconnect(text(d, "path")))
                    } else if ap["needsEnterprise"] == true && saved.is_none() {
                        None
                    } else {
                        Some(Action::Connect {
                            device: text(d, "path"),
                            ap: text(ap, "path"),
                            uuid: saved.map(|p| text(p, "uuid")).unwrap_or_default(),
                        })
                    };
                    let mut row = Row::new(
                        format!(
                            "wifi:{}:{}:{}",
                            text(d, "path"),
                            ap["ssid"],
                            saved.map(|p| text(p, "uuid")).unwrap_or_default()
                        ),
                        Label::Text(text(ap, "label")),
                        action,
                    )
                    .toggle(connected);
                    row.description = format!("{}%", ap["strength"].as_u64().unwrap_or(0));
                    if current {
                        row.state = Some(if connected {
                            "settings.network.status.connected"
                        } else {
                            "settings.network.ap.connecting"
                        });
                    }
                    out.push(row);
                }
                for p in profiles
                    .into_iter()
                    .filter(|p| p["hidden"] == true)
                    .take(32)
                {
                    out.push(Row::button(
                        format!("hidden:{}", text(p, "uuid")),
                        text(p, "name"),
                        Action::Activate(text(p, "uuid")),
                    ));
                }
            }
        }
        "bt" => {
            if let Some(b) = &s.bluetooth {
                out.push(
                    Row::key(
                        "widget.bluetooth.name",
                        Action::BluetoothPower(b.adapter.clone(), !b.powered),
                    )
                    .switch(b.powered),
                );
                if let Some(snapshot) = &s.details.bluetooth {
                    for d in array(snapshot, "devices")
                        .filter(|d| d["adapter"] == b.adapter && d["paired"] == true && b.powered)
                        .take(128)
                    {
                        let connected = d["connected"] == true;
                        out.push(
                            Row::button(
                                format!("bt:{}", text(d, "path")),
                                text(d, "alias"),
                                Action::Bluetooth {
                                    device: text(d, "path"),
                                    connect: !connected,
                                },
                            )
                            .toggle(connected),
                        );
                    }
                }
            }
        }
        "volume" => {
            for n in s
                .details
                .audio
                .iter()
                .filter(|n| matches!(n.kind.as_str(), "output" | "playback"))
                .take(128)
            {
                if n.kind == "output" {
                    out.push(
                        Row::button(
                            format!("default:{}", n.path),
                            n.name.clone(),
                            Action::AudioDefault(n.path.clone()),
                        )
                        .owner(&n.owner)
                        .section(&n.name)
                        .choice(n.path == s.details.default_output),
                    );
                }
                if n.capabilities.iter().any(|c| c == "volume") {
                    out.push(
                        Row::new(
                            format!("volume:{}", n.path),
                            Label::Key("cc.volume.name"),
                            Some(Action::AudioVolume(n.path.clone(), n.volume)),
                        )
                        .owner(&n.owner)
                        .section(&n.name)
                        .max_write(n.volume_limit * 100.)
                        .slider(
                            0.,
                            n.volume_limit.max(n.volume) * 100.,
                            n.volume * 100.,
                        ),
                    );
                }
                if n.capabilities.iter().any(|c| c == "mute") {
                    out.push(
                        Row::new(
                            format!("mute:{}", n.path),
                            Label::Key("cc.detail.mute"),
                            Some(Action::AudioMute(n.path.clone(), !n.muted)),
                        )
                        .owner(&n.owner)
                        .section(&n.name)
                        .switch(n.muted),
                    );
                }
            }
        }
        "media" => {
            if s.media.is_none() {
                return vec![Row::note(
                    "unavailable",
                    Label::Key("cc.detail.unavailable"),
                )];
            }
            out.push(
                Row::key("cc.media.source.auto", Action::Player(String::new()))
                    .choice(s.details.pinned.is_empty()),
            );
            for p in s.details.players.iter().take(128) {
                out.push(
                    Row::button(
                        format!("player:{}", p.path),
                        p.name.clone(),
                        Action::Player(p.bus.clone()),
                    )
                    .choice(p.path == s.details.selected),
                );
            }
            if let Some(m) = &s.media {
                if !m.title.is_empty() {
                    let mut track = Row::note("track", Label::Text(m.title.clone()));
                    track.description = m.artist.clone();
                    out.push(track);
                }
                if m.can_previous {
                    out.push(Row::key(
                        "cc.detail.previous",
                        Action::Media("SelectedPrevious"),
                    ));
                }
                if m.can_control {
                    out.push(Row::key(
                        "cc.detail.play-pause",
                        Action::Media("SelectedPlayPause"),
                    ));
                }
                if m.can_next {
                    out.push(Row::key("cc.detail.next", Action::Media("SelectedNext")));
                }
                if let Some(p) = s
                    .details
                    .players
                    .iter()
                    .find(|p| p.path == s.details.selected && p.seek && p.length > 0)
                {
                    let now = glib::monotonic_time().max(0) as u64;
                    let elapsed = if p.playing {
                        now.saturating_sub(p.anchor) as f64 * p.rate
                    } else {
                        0.
                    };
                    let seconds = (p.position as f64 + elapsed) / 1e6;
                    out.push(
                        Row::key(
                            "cc.detail.position",
                            Action::Seek {
                                player: p.path.clone(),
                                revision: p.track_revision,
                                seconds,
                            },
                        )
                        .slider(0., p.length as f64 / 1e6, seconds),
                    );
                }
            }
        }
        "brightness" => {
            if let Some(b) = &s.brightness {
                out.push(
                    Row::key(
                        "widget.brightness.name",
                        Action::Brightness {
                            device: b.device.clone(),
                            epoch: b.epoch,
                            min: b.min,
                            max: b.max,
                            percent: b.fraction() * 100.,
                        },
                    )
                    .slider(0., 100., b.fraction() * 100.),
                );
            }
        }
        "night_light" => {
            if let Some(n) = s.night {
                out.push(
                    Row::key(
                        "settings.appearance.night-light",
                        Action::Pref(
                            "nightlight.enabled",
                            crate::menu::PrefValue::Bool(!n.enabled),
                        ),
                    )
                    .switch(n.enabled),
                );
                // The schedule acts only when it crosses a boundary, so the switch stays
                // usable while it is on: a change by hand lasts until the next one (#957).
                out.push(
                    Row::key(
                        "settings.appearance.night-light-temp",
                        Action::Number("nightlight.temperature", n.temperature),
                    )
                    .slider(2700., 6500., n.temperature as f64),
                );
                out.push(
                    Row::key(
                        "settings.appearance.night-light-schedule",
                        Action::Pref(
                            "nightlight.scheduleEnabled",
                            crate::menu::PrefValue::Bool(!s.night_schedule.0),
                        ),
                    )
                    .switch(s.night_schedule.0),
                );
                if s.night_schedule.0 {
                    for (value, key, pref) in [
                        (
                            &s.night_schedule.1,
                            "settings.appearance.night-light-from",
                            "nightlight.scheduleFrom",
                        ),
                        (
                            &s.night_schedule.2,
                            "settings.appearance.night-light-to",
                            "nightlight.scheduleTo",
                        ),
                    ] {
                        let minutes = minutes(value).unwrap_or(0);
                        out.push(Row::key(key, Action::Time(pref, minutes)));
                    }
                }
            }
        }
        "screenshot" => {
            if !s.capture.screenshot.error.is_empty() {
                out.push(Row::note(
                    "screenshot-error",
                    Label::Key("shell.cc.screenshot-failed"),
                ));
            }
            if !s.capture.screenshot.path.is_empty() {
                let mut saved =
                    Row::note("screenshot-saved", Label::Key("widget.screenshot.saved"));
                saved.description = s.capture.screenshot.path.clone();
                out.push(saved);
            }
            if s.capture.screenshot.busy {
                out.push(Row::note(
                    "screenshot-busy",
                    Label::Key("settings.native.loading"),
                ));
                return out;
            }
            for (m, key) in [
                ("area", "widget.screenshot.mode.area"),
                ("screen", "widget.screenshot.mode.screen"),
                ("window", "widget.screenshot.mode.window"),
            ] {
                out.push(Row::key(key, Action::SetMode(m)).choice(mode == m));
            }
            out.push(Row::key(
                "widget.screenshot.action.copy",
                Action::Capture { mode, copy: true },
            ));
            out.push(Row::key(
                "widget.screenshot.action.save",
                Action::Capture { mode, copy: false },
            ));
        }
        "screenrecord" => {
            if let Some(key) = s.capture.notice {
                out.push(Row::note("recording-notice", Label::Key(key)));
            }
            if s.capture.starting {
                out.push(Row::note(
                    "recording-starting",
                    Label::Key("settings.native.loading"),
                ));
                return out;
            }
            if !s.capture.error.is_empty() {
                out.push(Row::note(
                    "capture-error",
                    Label::Key("widget.screenrecord.failed"),
                ));
            }
            if s.capture.running {
                out.push(Row::key("widget.screenrecord.stop", Action::StopRecording));
                return out;
            }
            for (m, key) in [
                ("screen", "widget.screenrecord.mode.screen"),
                ("region", "widget.screenrecord.mode.region"),
            ] {
                out.push(Row::key(key, Action::SetMode(m)).choice(mode == m));
            }
            out.push(Row::key("widget.screenrecord.audio", Action::ToggleAudio).switch(audio));
            out.push(Row::key(
                "widget.screenrecord.start",
                Action::Record { mode, audio },
            ));
        }
        _ => {}
    }
    let owner = match page {
        "wifi" | "ethernet" | "vpn" => s.details.network.as_ref().map(|n| text(n, "_serviceOwner")),
        "bt" => s
            .details
            .bluetooth
            .as_ref()
            .map(|n| text(n, "_serviceOwner")),
        "media" => s.media.as_ref().map(|m| m.owner.clone()),
        "brightness" => Some(s.details.brightness_owner.clone()),
        _ => None,
    };
    if let Some(owner) = owner {
        let epoch = match page {
            "wifi" | "ethernet" | "vpn" => s
                .details
                .network
                .as_ref()
                .map(|v| v["_serviceEpoch"].to_string()),
            "bt" => s
                .details
                .bluetooth
                .as_ref()
                .map(|v| v["_serviceEpoch"].to_string()),
            _ => None,
        };
        for row in &mut out {
            row.owner = owner.clone();
            if let Some(epoch) = &epoch {
                row.key = format!("{epoch}:{}", row.key);
            }
            if let Some(Action::Seek {
                player, revision, ..
            }) = &row.action
            {
                row.key = format!("seek:{player}:{revision}");
            }
            if let Some(Action::Brightness { device, epoch, .. }) = &row.action {
                row.key = format!("brightness:{device}:{epoch}");
            }
        }
    }
    if out.is_empty() {
        out.push(Row::note(
            "unavailable",
            Label::Key("cc.detail.unavailable"),
        ));
    }
    out
}

pub(crate) fn write(conn: &zbus::blocking::Connection, action: &Action) -> Result<(), String> {
    write_to(conn, action, None, None)
}
fn write_to(
    conn: &zbus::blocking::Connection,
    action: &Action,
    owner: Option<&str>,
    activation: Option<&str>,
) -> Result<(), String> {
    let dest = |default| owner.unwrap_or(default);
    use zbus::zvariant::{ObjectPath, Value as Variant};
    let path = |s: &str| ObjectPath::try_from(s.to_owned()).map_err(|e| e.to_string());
    let token = activation.unwrap_or("");
    match action {
        Action::Call { owner, action } => {
            if !owner.starts_with(':') {
                return Err("invalid snapshot service owner".into());
            }
            write_to(conn, action, Some(owner), activation)
        }
        Action::WithActivation { action, token } => {
            write_to(conn, action, owner, Some(token.as_str()))
        }
        Action::ClipboardList => crate::ccaux::refresh_clipboard(),
        Action::Clipboard {
            id,
            revision,
            remove,
            wipe,
        } => crate::ccaux::clipboard(id.as_deref(), *revision, *remove, *wipe),
        Action::WiredPower(device, on) => call(
            conn,
            dest("org.nidara.Network"),
            "/org/nidara/Network",
            "org.nidara.Network1",
            "SetWiredEnabled",
            &(path(device)?, *on),
        ),
        Action::Deactivate(active) => call(
            conn,
            dest("org.nidara.Network"),
            "/org/nidara/Network",
            "org.nidara.Network1",
            "Deactivate",
            &(path(active)?,),
        ),
        Action::WifiPower(on) => call(
            conn,
            dest("org.nidara.Network"),
            "/org/nidara/Network",
            "org.nidara.Network1",
            "SetWifiEnabled",
            on,
        ),
        Action::Scan(device) => call(
            conn,
            dest("org.nidara.Network"),
            "/org/nidara/Network",
            "org.nidara.Network1",
            "Scan",
            &(path(device)?,),
        ),
        Action::Connect { device, ap, uuid } if !token.is_empty() => call(
            conn,
            dest("org.nidara.Network"),
            "/org/nidara/Network",
            "org.nidara.Network1",
            "ConnectDefaultWithActivation",
            &(path(device)?, path(ap)?, uuid.as_str(), token),
        ),
        Action::Activate(uuid) if !token.is_empty() => call(
            conn,
            dest("org.nidara.Network"),
            "/org/nidara/Network",
            "org.nidara.Network1",
            "ActivateWithActivation",
            &(uuid.as_str(), path("/")?, token),
        ),
        Action::Bluetooth {
            device,
            connect: true,
        } if !token.is_empty() => call(
            conn,
            dest("org.nidara.Bluetooth"),
            "/org/nidara/Bluetooth",
            "org.nidara.Bluetooth1",
            "ConnectWithActivation",
            &(path(device)?, token),
        ),
        Action::Connect { device, ap, uuid } => call(
            conn,
            dest("org.nidara.Network"),
            "/org/nidara/Network",
            "org.nidara.Network1",
            "ConnectDefault",
            &(path(device)?, path(ap)?, uuid.as_str()),
        ),
        Action::Disconnect(device) => call(
            conn,
            dest("org.nidara.Network"),
            "/org/nidara/Network",
            "org.nidara.Network1",
            "Disconnect",
            &(path(device)?,),
        ),
        Action::Activate(uuid) => call(
            conn,
            dest("org.nidara.Network"),
            "/org/nidara/Network",
            "org.nidara.Network1",
            "Activate",
            &(uuid.as_str(), path("/")?),
        ),
        Action::Bluetooth { device, connect } => call(
            conn,
            dest("org.nidara.Bluetooth"),
            "/org/nidara/Bluetooth",
            "org.nidara.Bluetooth1",
            if *connect { "Connect" } else { "Disconnect" },
            &(path(device)?,),
        ),
        Action::AudioDefault(p) => call(
            conn,
            dest(crate::status::SESSION),
            "/org/nidara/Audio",
            "org.nidara.Audio1",
            "SetDefault",
            &(path(p)?,),
        ),
        Action::AudioVolume(p, v) => call(
            conn,
            dest(crate::status::SESSION),
            "/org/nidara/Audio",
            "org.nidara.Audio1",
            "SetVolume",
            &(path(p)?, *v),
        ),
        Action::AudioMute(p, on) => call(
            conn,
            dest(crate::status::SESSION),
            "/org/nidara/Audio",
            "org.nidara.Audio1",
            "SetMuted",
            &(path(p)?, *on),
        ),
        Action::BluetoothPower(adapter, on) => call(
            conn,
            dest("org.nidara.Bluetooth"),
            "/org/nidara/Bluetooth",
            "org.nidara.Bluetooth1",
            "SetPowered",
            &(path(adapter)?, *on),
        ),
        Action::Media(method) => call(
            conn,
            dest(crate::status::SESSION),
            crate::status::MEDIA_PATH,
            crate::status::MEDIA_IFACE,
            method,
            &(),
        ),
        Action::Seek {
            player,
            revision,
            seconds,
        } => call(
            conn,
            dest(crate::status::SESSION),
            crate::status::MEDIA_PATH,
            crate::status::MEDIA_IFACE,
            "SelectedSeekTo",
            &(path(player)?, *revision, (seconds * 1e6).round() as i64),
        ),
        Action::Player(bus) => call(
            conn,
            dest(crate::status::SESSION),
            crate::status::MEDIA_PATH,
            crate::status::MEDIA_IFACE,
            "SetSelection",
            &(bus.as_str(),),
        ),
        Action::Pref(key, value) => crate::prefs::apply(conn, key, value),
        Action::Brightness {
            device,
            epoch,
            min,
            max,
            percent,
        } => call(
            conn,
            dest(crate::status::SESSION),
            "/org/nidara/DisplayBrightness",
            "org.nidara.DisplayBrightness1",
            "SetBrightness",
            &(
                device.as_str(),
                *epoch,
                min + ((max - min) as f64 * percent / 100.).round() as u32,
            ),
        ),
        Action::Time(key, minutes) => call(
            conn,
            "org.nidara.Config",
            "/org/nidara/Config",
            "org.nidara.Config1",
            "Apply",
            &(
                key,
                Variant::from(format!("{:02}:{:02}", minutes / 60, minutes % 60)),
            ),
        ),
        Action::Number(key, value) => call(
            conn,
            "org.nidara.Config",
            "/org/nidara/Config",
            "org.nidara.Config1",
            "Apply",
            &(key, Variant::from(*value)),
        ),
        Action::Capture { .. } | Action::Record { .. } | Action::StopRecording => {
            Err("capture requires its current bar surface".into())
        }
        Action::Back | Action::ClipboardConfirm(_) | Action::SetMode(_) | Action::ToggleAudio => {
            Ok(())
        }
    }
}

/// The control centre's view while a detail page shows: its region ids, under the grid's.
pub fn view() -> nk::shell::HostView {
    nk::shell::HostView::new(REGIONS)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// A page on a host, its pointer routed as the bar routes it.
    struct Laid {
        m: Detail,
        host: nk::shell::Host,
        id: nk::shell::ViewId,
        /// Where the pointer last moved: where a press lands.
        at: (f64, f64),
    }
    impl std::ops::Deref for Laid {
        type Target = Detail;
        fn deref(&self) -> &Detail {
            &self.m
        }
    }
    impl std::ops::DerefMut for Laid {
        fn deref_mut(&mut self) -> &mut Detail {
            &mut self.m
        }
    }
    impl Laid {
        fn new(page: &'static str, generation: u64) -> Self {
            let mut host = nk::shell::Host::new();
            let id = host.add(view(), nk::shell::Takes::Bounds);
            Self {
                m: Detail::new(page, generation),
                host,
                id,
                at: (0., 0.),
            }
        }
        fn motion(&mut self, p: (f64, f64)) -> (bool, Option<Action>) {
            self.at = p;
            let moved = self.host.motion(p);
            (moved, self.m.slid(self.host.view_mut(self.id)))
        }
        fn press(&mut self) -> Option<Action> {
            let (_, a) = self.host.press(self.at, std::time::Instant::now())?;
            self.m.pressed(self.host.view_mut(self.id), a)
        }
        fn release(&mut self) -> Option<Action> {
            let (_, a) = self.host.release(std::time::Instant::now())?;
            self.m.released(self.host.view_mut(self.id), a)
        }
    }
    /// Lays `d` out as the bar would, with the exported tokens; false (skipped) without them.
    fn laid(d: &mut Laid, s: &Status, panel: [f64; 4]) -> bool {
        let Some(tokens) = crate::nc_view::exported_tokens() else {
            return false;
        };
        let Some(types) = crate::nc_view::exported_types() else {
            return false;
        };
        d.host.view_mut(d.id).set_style(tokens, types, false);
        d.m.lay_untranslated(d.host.view_mut(d.id), s, panel);
        true
    }
    fn status() -> Status {
        let mut s = Status::default();
        s.apply(crate::status::Update::Network(Arc::new(json!({"wirelessEnabled":true,"profiles":[],"devices":[{"path":"/wifi/1","kind":2,"state":30,"activeAp":"/","accessPoints":[
            {"path":"/ap/weak","label":"Home","ssid":[72],"strength":20},
            {"path":"/ap/strong","label":"Home","ssid":[72],"strength":90},
            {"path":"/ap/other","label":"Other","ssid":[79],"strength":40},
            {"path":"/ap/enterprise","label":"Enterprise","ssid":[69],"strength":100,"needsEnterprise":true}]}]}))));
        s
    }
    #[test]
    fn network_rows_keep_the_strongest_ap_and_never_invent_enterprise_credentials() {
        let rows = rows("wifi", &status(), "screen", false);
        let home: Vec<_> = rows
            .iter()
            .filter(|r| matches!(&r.label,Label::Text(t) if t=="Home"))
            .collect();
        assert_eq!(home.len(), 1);
        assert!(
            matches!(&home[0].action,Some(Action::Connect {device,ap,..}) if device=="/wifi/1" && ap=="/ap/strong")
        );
        assert!(rows.iter().any(|r|matches!(&r.label,Label::Text(t) if t=="Enterprise") && r.action.is_none()));
    }
    #[test]
    fn an_active_ap_during_activation_is_pending_until_nm_reports_connected() {
        let mut state = status();
        let mut network = (**state.details.network.as_ref().unwrap()).clone();
        network["devices"][0]["activeAp"] = json!("/ap/strong");
        network["devices"][0]["state"] = json!(50);
        state.apply(crate::status::Update::Network(Arc::new(network.clone())));
        let pending = rows("wifi", &state, "screen", false);
        let row = pending
            .iter()
            .find(|r| matches!(&r.label, Label::Text(t) if t=="Home"))
            .unwrap();
        assert_eq!(row.checked, Some(false));
        assert_eq!(row.state, Some("settings.network.ap.connecting"));
        assert!(matches!(row.action, Some(Action::Disconnect(_))));
        network["devices"][0]["state"] = json!(100);
        state.apply(crate::status::Update::Network(Arc::new(network)));
        let connected = rows("wifi", &state, "screen", false);
        assert_eq!(
            connected
                .iter()
                .find(|r| matches!(&r.label, Label::Text(t) if t=="Home"))
                .unwrap()
                .checked,
            Some(true)
        );
    }
    #[test]
    fn a11y_targets_keep_identity_after_service_reorder_and_disappear_on_owner_loss() {
        let mut s = status();
        let mut d = Laid::new("wifi", 1);
        d.m.refresh(d.host.view_mut(d.id), &s, [0., 50., 396., 400.], None);
        let home = d
            .rows
            .iter()
            .find(|r| matches!(&r.label,Label::Text(t) if t=="Home"))
            .unwrap()
            .id;
        let other = d
            .rows
            .iter()
            .find(|r| matches!(&r.label,Label::Text(t) if t=="Other"))
            .unwrap()
            .id;
        let mut data = (**s.details.network.as_ref().unwrap()).clone();
        data["devices"][0]["accessPoints"]
            .as_array_mut()
            .unwrap()
            .reverse();
        s.apply(crate::status::Update::Network(Arc::new(data)));
        d.m.refresh(d.host.view_mut(d.id), &s, d.m.panel, None);
        assert!(matches!(d.action(home,None),Some(Action::Connect {ap,..}) if ap=="/ap/strong"));
        assert!(matches!(d.action(other,None),Some(Action::Connect {ap,..}) if ap=="/ap/other"));
        s.apply(crate::status::Update::Wifi(None, String::new()));
        d.m.refresh(d.host.view_mut(d.id), &s, d.m.panel, None);
        assert!(d.action(home, None).is_none());
    }
    #[test]
    fn short_outputs_scroll_and_every_detail_exposes_a_back_action() {
        let s = status();
        for page in [
            "wifi",
            "bt",
            "volume",
            "media",
            "brightness",
            "night_light",
            "screenshot",
            "screenrecord",
        ] {
            let mut d = Laid::new(page, 1);
            d.max_height = 230.;
            if !laid(&mut d, &s, [0., 50., 396., 400.]) {
                return;
            }
            assert!(d.panel[1] + d.panel[3] <= 230.);
            let back = d.rows[0].id;
            assert_eq!(d.action(back, None), Some(Action::Back));
            if page == "screenshot" {
                d.m.key(
                    d.host.view_mut(d.id),
                    &nk_wayland::Key {
                        serial: None,
                        sym: 0xff09,
                        text: String::new(),
                        shift: false,
                        ctrl: false,
                        alt: false,
                    },
                );
                assert!(d.m.focused(d.host.view(d.id)).is_some());
                // The wheel scrolls the list under the pointer.
                d.motion((100., 100.));
                assert!(d.m.scroll(d.host.view_mut(d.id), nk::shell::ScrollBy::Steps(1.)));
                assert!(d.m.offset(d.host.view(d.id)) > 0.);
            }
        }
    }
    #[test]
    fn in_a_switch_row_only_the_switch_takes_the_pointer_and_its_release_acts() {
        let mut d = Laid::new("night_light", 1);
        let mut s = status();
        s.night = Some(crate::status::Night {
            enabled: false,
            temperature: 4000,
        });
        if !laid(&mut d, &s, [0., 50., 396., 400.]) {
            return;
        }
        let id = d.rows[1].id;
        let line = d
            .host
            .view(d.id)
            .state()
            .rect(&format!("r{id}/row").into())
            .unwrap();
        let switch = d.host.view(d.id).state().rect(&row_key(id)).unwrap();
        assert!(
            switch[2] < line[2] / 4.,
            "the control is the switch, not the row"
        );
        // Over the row's text: nothing answers, and a click does nothing.
        let text = (line[0] + 20., line[1] + line[3] / 2.);
        d.motion(text);
        assert_eq!(
            d.host.view(d.id).state().hover(),
            None,
            "the row's text must not light"
        );
        d.press();
        assert_eq!(d.release(), None, "a click on the text must not flip it");
        // Over the switch: it lights and its release asks the row's action.
        d.motion((switch[0] + switch[2] / 2., switch[1] + switch[3] / 2.));
        assert_eq!(d.host.view(d.id).state().hover(), Some(&row_key(id)));
        d.press();
        assert!(d.release().is_some(), "the switch's release must act");
    }
    #[test]
    fn a_switch_the_service_turned_on_slides_there_as_the_page_is_ticked() {
        let mut d = Laid::new("night_light", 1);
        let mut s = status();
        s.night = Some(crate::status::Night {
            enabled: false,
            temperature: 4000,
        });
        if !laid(&mut d, &s, [0., 50., 396., 400.]) {
            return;
        }
        let id = d.rows[1].id;
        let progress = |d: &Laid| {
            let key = format!("r{id}/track").into();
            match d
                .host
                .view(d.id)
                .state()
                .placed()
                .iter()
                .find(|p| p.key == key)
            {
                Some(p) if matches!(&p.what, nk::shell::What::Drawing(part) if matches!(part.as_ref(),nk::shell::Part::Switch(_))) => {
                    p.progress.unwrap()
                }
                w => panic!("no switch: {w:?}"),
            }
        };
        assert_eq!(progress(&d), 0.);
        assert!(!d.m.animating(d.host.view(d.id)));
        s.night = Some(crate::status::Night {
            enabled: true,
            temperature: 4000,
        });
        laid(&mut d, &s, [0., 50., 396., 400.]);
        assert!(
            d.m.animating(d.host.view(d.id)),
            "the bar must keep ticking the page"
        );
        let mut text =
            nk_text::ParleyBackend::new(Arc::new(nk_text::FontSet::discover_required().unwrap()))
                .unwrap();
        let later = std::time::Instant::now() + std::time::Duration::from_secs(1);
        assert!(
            d.m.tick_at(d.host.view_mut(d.id), &mut text, later),
            "a frame to draw"
        );
        assert_eq!(progress(&d), 1., "on, once ticked");
        assert!(!d.m.animating(d.host.view(d.id)));
        assert!(
            !d.m.tick_at(d.host.view_mut(d.id), &mut text, later),
            "nothing left to draw"
        );
    }
    #[test]
    fn a_click_the_page_acts_on_itself_asks_the_bar_to_build_it_again() {
        let s = status();
        let mut d = Laid::new("screenrecord", 1);
        if !laid(&mut d, &s, [0., 50., 396., 400.]) {
            return;
        }
        let audio = d
            .rows
            .iter()
            .find(|r| r.action == Some(Action::ToggleAudio))
            .unwrap()
            .id;
        let r = d.host.view(d.id).state().rect(&row_key(audio)).unwrap();
        let at = (r[0] + 20., r[1] + r[3] / 2.);
        d.motion(at);
        d.press();
        let before = d.audio;
        // Audio is the page's own: no action for the bar, and yet the page changed (the bar
        // builds the page again after every release the host gives it).
        assert_eq!(d.release(), None);
        assert_ne!(d.audio, before);
        // A release that held nothing reaches no view.
        assert_eq!(d.host.release(std::time::Instant::now()), None);
    }
    #[test]
    fn a_switch_shows_what_was_asked_and_never_repeats_it_on_a_stale_snapshot() {
        let s = status(); // Wi-Fi on, and the service has not answered yet.
        let mut d = Laid::new("wifi", 1);
        d.m.refresh(d.host.view_mut(d.id), &s, [0., 50., 396., 400.], None);
        let power = |d: &Detail| {
            d.rows
                .iter()
                .find(|r| matches!(r.label, Label::Key("cc.wifi.name")))
                .unwrap()
                .clone()
        };
        let id = power(&d).id;
        assert_eq!(d.action(id, None), Some(Action::WifiPower(false)));
        d.m.refresh(d.host.view_mut(d.id), &s, d.m.panel, None);
        assert_eq!(power(&d).checked, Some(false), "shows off at once");
        // Clicked again before the service answered: on, not off a second time.
        assert_eq!(d.action(id, None), Some(Action::WifiPower(true)));
        d.m.refresh(d.host.view_mut(d.id), &s, d.m.panel, None);
        assert_eq!(power(&d).checked, Some(true));
        assert!(d.pending.is_empty(), "the service already says on");
        // Off again; the service confirms it: nothing is pending any more.
        assert_eq!(d.action(id, None), Some(Action::WifiPower(false)));
        let mut off = s.clone();
        let mut n = (**off.details.network.as_ref().unwrap()).clone();
        n["wirelessEnabled"] = json!(false);
        off.apply(crate::status::Update::Network(Arc::new(n)));
        d.m.refresh(d.host.view_mut(d.id), &off, d.m.panel, None);
        assert!(d.pending.is_empty());
        assert_eq!(power(&d).checked, Some(false));
        // Never confirmed: after PENDING the switch shows what the service says.
        assert_eq!(d.action(id, None), Some(Action::WifiPower(true)));
        assert!(!d.pending_due());
        for v in d.pending.values_mut() {
            v.1 -= PENDING;
        }
        assert!(d.pending_due());
        d.m.refresh(d.host.view_mut(d.id), &off, d.m.panel, None);
        assert_eq!(power(&d).checked, Some(false));
        assert_eq!(power(&d).action, Some(Action::WifiPower(true)));
        assert!(!d.pending_due());
        // A failed write drops it at once.
        d.action(id, None);
        d.write_failed();
        d.m.refresh(d.host.view_mut(d.id), &off, d.m.panel, None);
        assert_eq!(power(&d).checked, Some(false));
    }
    #[test]
    fn the_night_light_switch_stays_usable_while_the_schedule_is_on() {
        let mut s = status();
        s.night = Some(crate::status::Night {
            enabled: true,
            temperature: 4000,
        });
        s.night_schedule = (true, "22:00".into(), "07:00".into());
        let rows = rows("night_light", &s, "screen", false);
        let master = rows
            .iter()
            .find(|r| matches!(r.label, Label::Key("settings.appearance.night-light")))
            .unwrap();
        assert!(master.switch && master.checked == Some(true));
        assert_eq!(
            master.action,
            Some(Action::Pref(
                "nightlight.enabled",
                crate::menu::PrefValue::Bool(false)
            )),
            "turned off by hand until the next boundary"
        );
    }
    #[test]
    fn a_slider_action_is_explicit_and_clamped_and_mode_changes_have_no_effect() {
        let mut d = Laid::new("night_light", 1);
        let mut s = status();
        s.night = Some(crate::status::Night {
            enabled: false,
            temperature: 4000,
        });
        d.m.refresh(d.host.view_mut(d.id), &s, [0., 50., 396., 400.], None);
        let id = d.rows.iter().find(|r| r.value.is_some()).unwrap().id;
        assert_eq!(
            d.action(id, Some(9000.)),
            Some(Action::Number("nightlight.temperature", 6500))
        );
        let mut d = Laid::new("screenshot", 2);
        d.m.refresh(d.host.view_mut(d.id), &s, d.m.panel, None);
        let id = d
            .rows
            .iter()
            .find(|r| matches!(r.action, Some(Action::SetMode("window"))))
            .unwrap()
            .id;
        assert_eq!(d.action(id, None), None);
        assert_eq!(d.mode, "window");
    }
    #[test]
    fn a_setting_that_is_on_or_off_ends_with_a_switch_and_a_choice_keeps_its_mark() {
        let mut d = Laid::new("screenrecord", 1);
        if !laid(&mut d, &status(), [0., 50., 396., 400.]) {
            return;
        }
        let id = |a: Action| {
            d.rows
                .iter()
                .find(|r| r.action == Some(a.clone()))
                .unwrap()
                .id
        };
        let (audio, region) = (id(Action::ToggleAudio), id(Action::SetMode("region")));
        let at = |key: String| d.host.view(d.id).state().rect(&key.into());
        // The switch is the row's control; the row around it is only its line.
        let row = at(format!("r{audio}/row")).expect("the audio row's line");
        let switch = d
            .host
            .view(d.id)
            .state()
            .rect(&row_key(audio))
            .expect("the audio row's switch");
        assert!(at(format!("r{audio}/check")).is_none(), "no mark beside it");
        assert!(
            (row[0] + row[2]) - (switch[0] + switch[2]) < 20.,
            "at the row's end: {row:?} {switch:?}"
        );
        assert!(
            switch[2] < row[2] / 4.,
            "the switch, not the row: {switch:?}"
        );
        assert!(
            at(format!("r{region}/check")).is_some(),
            "a mode keeps its mark"
        );
        assert!(at(format!("r{region}/track")).is_none());
        // Said once, by the kit: the switch, bearing the row's name.
        let id = d.id;
        let tree = d
            .host
            .view_mut(id)
            .semantics(nk_a11y::Node::new(1, nk_a11y::Role::Panel, ""), 2);
        let said: Vec<_> = tree
            .nodes
            .values()
            .filter(|n| n.role == nk_a11y::Role::ToggleButton && n.bounds.width == switch[2])
            .collect();
        assert_eq!(said.len(), 1, "the switch");
        assert!(!said[0].name.is_empty(), "named after its row");
    }
    fn node(path: &str, name: &str, kind: &str) -> nk_platform::audio::Node {
        nk_platform::audio::Node {
            path: path.into(),
            name: name.into(),
            kind: kind.into(),
            capabilities: vec!["volume".into(), "mute".into()],
            volume: 0.4,
            volume_limit: 1.,
            owner: String::new(),
            icon: String::new(),
            muted: false,
            balance: None,
            routes: vec![],
            active_route: String::new(),
            requested_target: String::new(),
        }
    }
    #[test]
    fn each_output_is_named_once_and_its_controls_say_whose_they_are() {
        let mut s = status();
        s.details.default_output = "/out/1".into();
        s.details.audio = Arc::new(vec![
            node("/out/1", "Speakers", "output"),
            node("/out/2", "Headphones", "output"),
            node("/app/1", "Music", "playback"),
        ]);
        let mut d = Laid::new("volume", 1);
        d.max_height = 1000.;
        if !laid(&mut d, &s, [0., 50., 396., 400.]) {
            return;
        }
        let id = d.id;
        let tree = d
            .host
            .view_mut(id)
            .semantics(nk_a11y::Node::new(1, nk_a11y::Role::Panel, ""), 2);
        let said = |role: nk_a11y::Role| -> Vec<String> {
            let mut at: Vec<_> = tree.nodes.values().filter(|n| n.role == role).collect();
            at.sort_by(|a, b| a.bounds.y.total_cmp(&b.bounds.y));
            at.iter().map(|n| n.name.clone()).collect()
        };
        let level = "cc.volume.name"; // laid out untranslated
        assert_eq!(
            said(nk_a11y::Role::Slider),
            ["Speakers", "Headphones", "Music"].map(|n| format!("{level} · {n}"))
        );
        // An output is chosen in the row that names it; a program's group needs a title.
        let titles: Vec<_> = tree
            .nodes
            .values()
            .filter(|n| n.role != nk_a11y::Role::Label && n.name == "Speakers")
            .collect();
        assert_eq!(titles.len(), 1, "{titles:?}");
        assert!(titles[0].states.checked);
    }
    #[test]
    fn a_page_never_reuses_a_reader_id_of_the_one_before() {
        use crate::cc::{Cc, VIEW_ID_SPAN};
        let mut m = Cc::new();
        let mut host = nk::shell::Host::new();
        let id = host.add(crate::cc::grid_view(), nk::shell::Takes::Bounds);
        let before = m.view_ids();
        m.open_detail(host.view_mut(id), "wifi", &status(), None);
        let page = m.view_ids();
        assert!(page >= before + VIEW_ID_SPAN);
        m.back(host.view_mut(id));
        assert!(m.view_ids() >= page + VIEW_ID_SPAN);
    }
    #[test]
    fn a_time_is_typed_or_turned_in_its_own_field() {
        let mut s = status();
        s.night = Some(crate::status::Night {
            enabled: true,
            temperature: 4000,
        });
        s.night_schedule = (true, "22:00".into(), "07:00".into());
        let mut d = Laid::new("night_light", 1);
        if !laid(&mut d, &s, [0., 50., 396., 400.]) {
            return;
        }
        let (row, pref) = d
            .rows
            .iter()
            .find_map(|r| match r.action {
                Some(Action::Time(pref, 1320)) => Some((r.id, pref)),
                _ => None,
            })
            .expect("when it turns on");
        let key = |sym: u32, text: &str| nk_wayland::Key {
            serial: None,
            sym,
            text: text.into(),
            shift: false,
            ctrl: false,
            alt: false,
        };
        let id = d.id;
        d.m.focus_row(d.host.view_mut(id), row);
        assert_eq!(
            d.m.key(d.host.view_mut(id), &key(0xff52, "")),
            Some(Action::Time(pref, 1380)),
            "Up turns the hour and does not leave the field"
        );
        assert_eq!(
            d.m.key(d.host.view_mut(id), &key(0x37, "7")),
            Some(Action::Time(pref, 420)),
            "a typed 7 is seven o'clock"
        );
    }
    #[test]
    fn a_row_acts_when_released_over_itself_and_not_elsewhere() {
        let mut d = Laid::new("screenshot", 1);
        if !laid(&mut d, &status(), [0., 50., 396., 400.]) {
            return;
        }
        let window = d
            .rows
            .iter()
            .find(|r| matches!(r.action, Some(Action::SetMode("window"))))
            .unwrap()
            .id;
        let r = d.host.view(d.id).state().rect(&row_key(window)).unwrap();
        d.motion((r[0] + 20., r[1] + r[3] / 2.));
        assert_eq!(
            d.m.target(d.host.view(d.id), (r[0] + 20., r[1] + r[3] / 2.)),
            Some(window)
        );
        assert_eq!(d.press(), None, "a press alone does nothing");
        assert_eq!(d.release(), None, "the mode is the view's own");
        assert_eq!(d.mode, "window");
        // Pressed, then released off the row: nothing.
        let back = d.rows[0].id;
        let b = d.host.view(d.id).state().rect(&row_key(back)).unwrap();
        d.motion((b[0] + 20., b[1] + b[3] / 2.));
        d.press();
        d.motion((r[0] + 20., r[1] + r[3] / 2.));
        assert_eq!(d.release(), None);
        d.motion((b[0] + 20., b[1] + b[3] / 2.));
        d.press();
        assert_eq!(d.release(), Some(Action::Back));
    }
    #[test]
    fn a_slider_row_reports_its_value_while_dragged_and_on_release() {
        let mut d = Laid::new("night_light", 1);
        let mut s = status();
        s.night = Some(crate::status::Night {
            enabled: true,
            temperature: 4000,
        });
        if !laid(&mut d, &s, [0., 50., 396., 400.]) {
            return;
        }
        let row = d.rows.iter().find(|r| r.value.is_some()).unwrap();
        let (min, max, _) = row.value.unwrap();
        let t = d.host.view(d.id).state().rect(&row_key(row.id)).unwrap();
        let y = t[1] + t[3] / 2.;
        d.motion((t[0] + 1., y));
        assert_eq!(
            d.press(),
            Some(Action::Number("nightlight.temperature", min as i32))
        );
        let (_, slid) = d.motion((t[0] + t[2] + 50., y));
        assert_eq!(
            slid,
            Some(Action::Number("nightlight.temperature", max as i32))
        );
        assert_eq!(
            d.release(),
            Some(Action::Number("nightlight.temperature", max as i32))
        );
        // A key steps it by its own step.
        let left = nk_wayland::Key {
            serial: None,
            sym: 0xff51,
            text: String::new(),
            shift: false,
            ctrl: false,
            alt: false,
        };
        assert_eq!(
            d.m.key(d.host.view_mut(d.id), &left),
            Some(Action::Number("nightlight.temperature", max as i32 - 100))
        );
    }
}
