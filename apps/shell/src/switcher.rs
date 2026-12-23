// SPDX-License-Identifier: GPL-3.0-or-later
//! The switcher between applications and windows (#669): Alt+Tab goes through the applications,
//! the last used first, and the key above Tab through the windows of one of them. Hyalo owns
//! the keys and says each step (`SwitchStep`, hyalo/compositor/src/wm/switcher.rs); the hub
//! holds what there is to choose and, when the keys are let go, asks for the chosen window's
//! focus, which restores it and goes to its desktop. The bar of the output in use shows it, in
//! the middle of the output on a layer of its own (`nk::shell::Host::float`), as a widget's
//! panel is (#1305).
//!
//! Applications are icons only, grouped as the dock groups them; an application's windows are
//! the kit's window chooser, with their pictures.
use crate::model::{App, Window, group_key};
use crate::popup::Look;
use nidara_hyalo_ipc::SwitchStep;
use nk::shell::prelude::LibraryTokens;
use nk_render::{Canvas, Color, Raster};
use nk_wayland::{CaptureId, Group, StateRegion, Surface};
use std::cmp::Reverse;
use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Its view's state regions, clear of the other panels'.
pub const REGIONS: u32 = 500_000;
/// Its root for a reader; its controls take the ids after it.
pub const PANEL: nk_a11y::NodeId = 1 << 51;
/// A tap of the keys switches without it: it shows when they are held longer than this.
pub const DELAY: Duration = Duration::from_millis(150);
/// From the panel to the output's sides, at least.
const MARGIN: f64 = 48.;
const ACTION: &str = "switch";

/// One application there is a window of.
#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    /// Its desktop id, for its icon; None when nobody claims its windows.
    pub app: Option<String>,
    pub name: String,
    /// Its windows, the last used first and the minimized ones after them.
    pub windows: Vec<(u64, String)>,
}

/// A switch under way: what there is to choose and what is chosen.
#[derive(Clone, Debug, PartialEq)]
pub struct Switcher {
    pub entries: Vec<Entry>,
    /// The application chosen, and its window while its windows are listed.
    pub app: usize,
    pub window: Option<usize>,
    /// The first application has the focus: the first step leaves it.
    focused: bool,
    begun: bool,
    pub output: String,
    pub epoch: u64,
    pub since: Instant,
}

impl Switcher {
    /// What there is to choose among now; None with no window at all.
    pub fn new(apps: &[App], windows: &[Window], epoch: u64, output: String) -> Option<Self> {
        let by_id: HashMap<u64, &Window> = windows.iter().map(|w| (w.id, w)).collect();
        // A dialog is the window it belongs to: that one is chosen, and is as recent.
        let owner = |w: &Window| {
            let mut at = w.id;
            for _ in 0..8 {
                match by_id.get(&at).and_then(|w| w.parent) {
                    Some(p) if by_id.contains_key(&p) => at = p,
                    _ => break,
                }
            }
            at
        };
        let mut recent: HashMap<u64, u64> = HashMap::new();
        let mut focus = None;
        for w in windows {
            let own = owner(w);
            let at = recent.entry(own).or_default();
            *at = (*at).max(w.focus_order);
            if w.focused {
                focus = Some(own);
            }
        }
        let mut groups: BTreeMap<String, (Option<usize>, Vec<&Window>)> = BTreeMap::new();
        for w in windows.iter().filter(|w| owner(w) == w.id) {
            let (key, app) = group_key(apps, w, epoch);
            groups.entry(key).or_insert_with(|| (app, vec![])).1.push(w);
        }
        let mut groups: Vec<_> = groups.into_values().collect();
        groups.sort_by_key(|(_, ws)| Reverse(ws.iter().map(|w| recent[&w.id]).max()));
        let entries: Vec<Entry> = groups
            .into_iter()
            .map(|(app, mut ws)| {
                ws.sort_by_key(|w| {
                    let order = if w.minimized {
                        w.minimized_order
                    } else {
                        recent[&w.id]
                    };
                    (w.minimized, Reverse(order))
                });
                let name = app
                    .map(|n| apps[n].name.clone())
                    .into_iter()
                    .chain([ws[0].app_id.clone(), ws[0].title.clone()])
                    .find(|n| !n.is_empty())
                    .unwrap_or_default();
                Entry {
                    app: app.map(|n| apps[n].id.clone()),
                    name,
                    windows: ws.iter().map(|w| (w.id, w.title.clone())).collect(),
                }
            })
            .collect();
        let focused = entries
            .first()?
            .windows
            .iter()
            .any(|(id, _)| Some(*id) == focus);
        Some(Self {
            entries,
            app: 0,
            window: None,
            focused,
            begun: false,
            output,
            epoch,
            since: Instant::now(),
        })
    }

    /// One step. The first leaves what has the focus, or stops at the last used when nothing
    /// has it.
    pub fn step(&mut self, step: SwitchStep) {
        let first = !std::mem::replace(&mut self.begun, true);
        let moved = |at: usize, n: usize, forward: bool| {
            if forward {
                (at + 1) % n
            } else {
                (at + n - 1) % n
            }
        };
        let (windows, forward) = match step {
            SwitchStep::NextApp => (false, true),
            SwitchStep::PreviousApp => (false, false),
            SwitchStep::NextWindow => (true, true),
            SwitchStep::PreviousWindow => (true, false),
            SwitchStep::Next => (self.window.is_some(), true),
            SwitchStep::Previous => (self.window.is_some(), false),
            SwitchStep::Accept | SwitchStep::Cancel => return,
        };
        let stay = first && forward && !self.focused;
        if !windows {
            self.window = None;
            if !stay {
                self.app = moved(self.app, self.entries.len(), forward);
            }
            return;
        }
        let n = self.entries[self.app].windows.len();
        self.window = Some(match self.window {
            Some(at) => moved(at, n, forward),
            // The windows of the application in use: past the one in use.
            None if self.app == 0 && !stay => moved(0, n, forward),
            None => 0,
        });
    }

    /// The window that gets the focus.
    pub fn target(&self) -> u64 {
        self.entries[self.app].windows[self.window.unwrap_or(0)].0
    }

    /// Icon or window `n` of what is listed.
    pub fn nth(&self, n: usize) -> Option<u64> {
        let window = match self.window {
            Some(_) => self.entries[self.app].windows.get(n),
            None => self.entries.get(n)?.windows.first(),
        };
        window.map(|(id, _)| *id)
    }

    /// What a reader is told of the choice.
    pub fn said(&self) -> String {
        let entry = &self.entries[self.app];
        self.window
            .map(|n| entry.windows[n].1.clone())
            .filter(|title| !title.trim().is_empty())
            .unwrap_or_else(|| entry.name.clone())
    }

    /// Forgets the windows that went; false when nothing is left to choose.
    pub fn retain(&mut self, live: impl Fn(u64) -> bool) -> bool {
        let (target, app) = (self.target(), self.entries[self.app].clone());
        for e in &mut self.entries {
            e.windows.retain(|(id, _)| live(*id));
        }
        self.entries.retain(|e| !e.windows.is_empty());
        if self.entries.is_empty() {
            return false;
        }
        let same = self.entries.iter().position(|e| {
            e.windows
                .iter()
                .any(|(id, _)| app.windows.iter().any(|(old, _)| old == id))
        });
        self.window = self.window.filter(|_| same.is_some());
        self.app = same.unwrap_or(self.app.min(self.entries.len() - 1));
        if let Some(n) = &mut self.window {
            let windows = &self.entries[self.app].windows;
            *n = windows
                .iter()
                .position(|(id, _)| *id == target)
                .unwrap_or((*n).min(windows.len() - 1));
        }
        true
    }

    /// The kit's chooser of what is listed, on the panel's glass.
    fn tree(&self, corner: f64, pictures: &HashMap<String, Arc<Raster>>) -> nk::Node {
        let chooser: nk::Node = match self.window {
            None => nk::shell::IconChooser::new(
                "switcher/apps",
                crate::i18n::text("dock.special.launcher.name"),
                ACTION,
                self.entries
                    .iter()
                    .enumerate()
                    .map(|(n, e)| nk::shell::IconEntry::new(e.name.clone(), icon_id(n)))
                    .collect(),
                self.app,
            )
            .into(),
            Some(n) => {
                let entry = &self.entries[self.app];
                nk::shell::WindowChooser::new(
                    "switcher/windows",
                    entry.name.clone(),
                    ACTION,
                    entry
                        .windows
                        .iter()
                        .map(|(id, title)| {
                            let id = picture_id(*id);
                            nk::shell::WindowEntry::new(
                                title.clone(),
                                pictures.contains_key(&id).then_some(id),
                            )
                        })
                        .collect(),
                    Some(icon_id(self.app)),
                )
                .marking(Some(n))
                .into()
            }
        };
        nk::Frame::new(
            "switcher",
            nk::Corner::Fixed(corner.round() as u32),
            nk::Column::new("switcher/content", vec![chooser])
                .align(nk::Align::Center)
                .padding(nk::Padding::all(nk::Space::S4)),
        )
        .glass()
        .into()
    }
}

fn icon_id(n: usize) -> String {
    format!("switcher/icon/{n}")
}
fn picture_id(window: u64) -> String {
    format!("switcher/window/{window:x}")
}

/// The bar's side: the panel in the middle of the output.
#[derive(Default)]
pub struct Panel {
    pub shown: Option<Arc<Switcher>>,
    appearance: Option<nk_platform::portal::Appearance>,
    glyphs: Option<nk::Glyphs>,
    /// Some icon is still being read: laid out again when it comes.
    pub waiting: bool,
    pictures: HashMap<String, Arc<Raster>>,
    /// The windows a picture was asked of, once each, and the answers on their way.
    asked: Vec<u64>,
    captures: HashMap<CaptureId, u64>,
}

impl Panel {
    /// What the hub says now, and whether it is to be seen yet. True when that changed.
    pub fn follow(&mut self, now: Option<&Arc<Switcher>>) -> bool {
        let due = now.filter(|s| self.shown.is_some() || s.since.elapsed() >= DELAY);
        if self.shown.as_ref() == due {
            return false;
        }
        self.shown = due.cloned();
        if self.shown.is_none() {
            // The pictures are of windows as they were: never kept for the next time.
            self.pictures.clear();
            self.asked.clear();
            self.waiting = false;
        }
        true
    }

    /// Asks for the pictures of the windows listed, and for every application's icon.
    fn gather(&mut self, w: &mut Surface, side: f64, scale: f64) {
        let Some(s) = self.shown.clone() else { return };
        self.pictures
            .retain(|id, _| !id.starts_with("switcher/icon"));
        self.waiting = false;
        let memory = crate::icon_memory::global();
        for (n, e) in s.entries.iter().enumerate() {
            let key = e
                .app
                .as_ref()
                .and_then(|id| memory.as_ref()?.current_app(id, side as u32, scale));
            let asset = key.zip(memory.as_ref()).and_then(|(key, memory)| {
                memory.request(key.clone());
                let asset = memory.get(&key);
                self.waiting |= asset.is_none() && !memory.unavailable(&key);
                asset
            });
            let asset = asset.unwrap_or_else(crate::icon_memory::generic);
            self.pictures.insert(icon_id(n), asset.raster.clone());
        }
        if s.window.is_none() {
            return;
        }
        for (id, _) in &s.entries[s.app].windows {
            if self.asked.contains(id) {
                continue;
            }
            self.asked.push(*id);
            let side = crate::dock::THUMB_SIDE;
            match w.capture_window(&format!("{id:x}"), (side, side)) {
                Ok(capture) => {
                    self.captures.insert(capture, *id);
                }
                Err(e) => eprintln!("nidara-shell: no picture of window {id:x}: {e:?}"),
            }
        }
    }

    /// A capture's answer: true when it was the switcher's.
    pub fn captured(&mut self, id: CaptureId, picture: Option<Raster>) -> bool {
        let Some(window) = self.captures.remove(&id) else {
            return false;
        };
        if self.shown.is_some()
            && let Some(p) = picture
        {
            self.pictures.insert(picture_id(window), Arc::new(p));
        }
        true
    }

    /// Laid out in the middle of an `output` this big.
    pub fn lay(
        &mut self,
        view: &mut nk::shell::HostView,
        w: &mut Surface,
        look: &mut Look,
        output: (f64, f64),
        scale: f64,
    ) {
        if self.appearance.as_ref() != Some(&look.appearance) || view.tokens().is_none() {
            self.appearance = Some(look.appearance.clone());
            let types = nk::TypeScale::load(&look.exports, &look.appearance);
            let tokens = crate::nc_view::tokens(&look.exports, &look.appearance);
            match (tokens, types) {
                (Ok(t), Ok(ty)) => view.set_style(t, ty, look.appearance.reduced_motion),
                (Err(e), _) | (_, Err(e)) => {
                    eprintln!("nidara-shell: the switcher has no style: {e}");
                    view.clear_style();
                }
            }
        }
        let Some(tokens) = view.tokens() else { return };
        let (icon, corner) = (tokens.chooser().icon, tokens.icon_grid().panel_corner);
        self.gather(w, icon, scale);
        if let Some(s) = &self.shown {
            place(
                view,
                &s.tree(corner, &self.pictures),
                output,
                scale,
                &mut look.text,
            );
        }
    }

    pub fn paint(
        &mut self,
        view: &mut nk::shell::HostView,
        c: &mut Canvas,
        fallback: Option<Color>,
    ) -> Result<(), String> {
        if self.glyphs.is_none() {
            let icons = nk_icons::Icons::new("", &[], &crate::paths::icon_reference());
            self.glyphs = Some(nk::Glyphs::new(icons.map_err(|e| e.to_string())?));
        }
        let Some(glyphs) = &mut self.glyphs else {
            return Ok(());
        };
        glyphs.set_pictures(self.pictures.clone());
        view.paint_with_glyphs(c, glyphs, fallback.is_none())
    }

    /// Its glass, a `controlCenter` piece, and the washes over it.
    pub fn glass(
        &self,
        view: &nk::shell::HostView,
        tokens: &serde_json::Value,
        reduce_transparency: bool,
    ) -> Option<(Vec<Group>, Vec<StateRegion>)> {
        let pane = view.first_pane()?;
        let m = crate::material::piece(tokens, "controlCenter", true, reduce_transparency, pane)?;
        Some(view.glass(m.tone, m.shadow))
    }
}

/// `tree` at its natural size in the middle of the output.
fn place(
    view: &mut nk::shell::HostView,
    tree: &nk::Node,
    output: (f64, f64),
    scale: f64,
    text: &mut dyn nk_text::TextBackend,
) {
    let room = (MARGIN, output.0 - MARGIN);
    if view.show_under(tree, (output.0 / 2., 0.), room, scale, text) {
        let b = view.bounds();
        let y = (((output.1 - b[3]) / 2.).max(0.) * scale).round() / scale;
        view.show(tree, [b[0], y, b[2], b[3]], scale, text);
    }
}

/// The window an activation in the panel chooses.
pub fn chosen(s: &Switcher, a: &nk::Activated) -> Option<u64> {
    match a.value {
        Some(nk::Value::Index(n)) if a.action == ACTION => s.nth(n),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use SwitchStep::*;

    fn app(id: &str) -> App {
        App {
            id: format!("{id}.desktop"),
            name: id.to_uppercase(),
            ..Default::default()
        }
    }
    fn win(id: u64, app: &str, focus_order: u64) -> Window {
        Window {
            id,
            app_id: app.into(),
            desktop_id: format!("{app}.desktop"),
            title: format!("{app} {id}"),
            focus_order,
            ..Default::default()
        }
    }
    /// a: 1 and 4, b: 2, c: 3 (minimized); 4 has the focus, then 2, 1.
    fn some() -> Switcher {
        let mut windows = [
            win(1, "a", 5),
            win(2, "b", 8),
            win(3, "c", 2),
            win(4, "a", 9),
        ];
        windows[3].focused = true;
        windows[2].minimized = true;
        windows[2].minimized_order = 1;
        Switcher::new(&[app("a"), app("b"), app("c")], &windows, 1, "DP-1".into()).unwrap()
    }

    #[test]
    fn applications_go_last_used_first_and_the_first_step_leaves_the_one_in_use() {
        let mut s = some();
        let names: Vec<_> = s.entries.iter().map(|e| e.name.as_str()).collect();
        assert_eq!(names, ["A", "B", "C"]);
        s.step(NextApp);
        assert_eq!(s.target(), 2, "a tap goes back to the one before");
        s.step(NextApp);
        assert_eq!(s.target(), 3, "one with only minimized windows is there");
        s.step(NextApp);
        assert_eq!(s.target(), 4);
        s.step(PreviousApp);
        assert_eq!(s.target(), 3);
        let mut back = some();
        back.step(PreviousApp);
        assert_eq!(back.target(), 3, "Shift goes from the end");
    }

    #[test]
    fn the_key_above_tab_goes_through_the_windows_of_the_chosen_application() {
        let mut s = some();
        s.step(NextWindow);
        assert_eq!((s.target(), s.said().as_str()), (1, "a 1"));
        s.step(Next);
        assert_eq!(s.target(), 4, "an arrow goes on among what is listed");
        s.step(NextApp);
        assert_eq!((s.target(), s.said().as_str()), (2, "B"));
        s.step(NextWindow);
        assert_eq!(
            s.target(),
            2,
            "another application's windows start at its last used"
        );
    }

    #[test]
    fn with_nothing_in_use_the_first_is_the_last_used() {
        let windows = [win(1, "a", 5), win(2, "b", 8)];
        let apps = [app("a"), app("b")];
        let new = || Switcher::new(&apps, &windows, 1, "DP-1".into()).unwrap();
        let mut s = new();
        s.step(NextApp);
        assert_eq!(s.target(), 2);
        s.step(NextApp);
        assert_eq!(s.target(), 1);
        let mut s = new();
        s.step(NextWindow);
        assert_eq!(s.target(), 2);
        assert!(Switcher::new(&apps, &[], 1, "DP-1".into()).is_none());
    }

    #[test]
    fn a_dialog_is_the_window_it_belongs_to() {
        let mut dialog = win(3, "a", 9);
        dialog.parent = Some(1);
        dialog.focused = true;
        let windows = [win(1, "a", 2), win(2, "b", 5), dialog];
        let mut s = Switcher::new(&[app("a"), app("b")], &windows, 1, String::new()).unwrap();
        assert_eq!(s.entries[0].windows, [(1, "a 1".to_string())]);
        s.step(NextApp);
        assert_eq!(s.target(), 2, "its window was in use");
    }

    #[test]
    fn a_window_that_goes_leaves_the_choice_where_it_was() {
        let mut s = some();
        s.step(NextApp);
        s.step(NextApp);
        assert!(s.retain(|id| id != 2));
        assert_eq!(s.target(), 3);
        assert!(s.retain(|id| id != 3));
        assert_eq!(s.target(), 4);
        assert!(!s.retain(|_| false));
    }

    #[test]
    fn a_quick_tap_shows_nothing() {
        let mut p = Panel::default();
        let mut s = some();
        assert!(!p.follow(Some(&Arc::new(s.clone()))));
        s.since -= DELAY;
        let s = Arc::new(s);
        assert!(p.follow(Some(&s)) && p.shown.is_some());
        assert!(!p.follow(Some(&s)), "nothing new");
        assert!(p.follow(None) && p.shown.is_none());
    }

    #[test]
    fn it_lies_in_the_middle_of_the_output() {
        let (Some(tokens), Some(types)) = (
            crate::nc_view::exported_tokens(),
            crate::nc_view::exported_types(),
        ) else {
            return;
        };
        let mut view = nk::shell::HostView::new(REGIONS);
        view.set_style(tokens, types, false);
        let fonts = Arc::new(nk_text::FontSet::discover_required().unwrap());
        let mut text = nk_text::ParleyBackend::new(fonts).unwrap();
        let mut s = some();
        for step in [NextApp, NextWindow] {
            s.step(step);
            place(
                &mut view,
                &s.tree(34., &HashMap::new()),
                (1920., 1080.),
                1.,
                &mut text,
            );
            let b = view.bounds();
            assert!((b[0] * 2. + b[2] - 1920.).abs() <= 1., "{b:?}");
            assert!((b[1] * 2. + b[3] - 1080.).abs() <= 1., "{b:?}");
            assert!(b[2] < 900. && b[3] < 400., "{b:?}");
        }
    }
}
