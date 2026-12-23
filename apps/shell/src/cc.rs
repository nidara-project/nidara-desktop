// SPDX-License-Identifier: GPL-3.0-or-later
//! The Control Center (B2.1, #959): a panel on the bar's own surface (#708: the bar is the
//! one surface every panel hangs from), hanging below the right group's glass, its tiles
//! laid out as the TS shell's grid (cclayout.rs) and drawn with the TS tiles' vocabulary
//! (`ui/shell/common/widget-kit/tile.ts`, `BaseIsland.tsx`): a 1×1 is a circle, a 2×1 a
//! capsule, a 2×2 a square with the Control Center's corner, a 4×1 a pill.
//!
//! Each tile is a pane of glass in the `controlCenter` tone, and the panel lies on its
//! fixed veil; what is ON (a tile's white, its badge's white) and the one hover are washes
//! Hyalo draws over that glass (commandment 12). The content is ours, in white ink, the
//! icon of something on in the accent.
//!
//! What a tile does here: the toggles toggle (Appearance, Night Light, Focus, Bluetooth),
//! the sliders move (volume, brightness), the player plays. A tile whose action is its
//! detail panel (Wi-Fi's body, screenshot, recording) opens it in B2.2.
#[path = "ccdetail.rs"]
pub mod detail;
#[path = "ccedit.rs"]
pub mod edit;

use crate::cclayout::{self as layout, Size, Tile};
use crate::popup::Look;
use crate::status::Status;
use nk::shell::HostView;
use nk::shell::prelude::*;
use nk_render::{Canvas, Color, ImageFit, Raster};
use nk_text::{Rect, TextBackend, TextStyle};
use nk_wayland::{Group, MaterialRect, Pane, StateRegion, Veil};
use std::collections::HashMap;
use std::sync::Arc;

/// The panel's content inset from its edge (`CC_PANEL_PAD`).
pub const PAD: f64 = 16.;
/// Where the reader ids of the grid's tiles start, as the kit numbers them.
pub const GRID_IDS: u64 = 1 << 52;
/// Below the bar's glass (`PANEL_HANG`).
pub const HANG: f64 = 8.;
/// The Control Center's corner: a 2×2's, 38 — the kit tile's
/// `cornerSquare` (`toolkit/tokens/tile.json`; a test keeps them one).
pub const SQUARE_RADIUS: f64 = 38.;
/// The sizes of a slider's value (the kit tile's title and small sizes; a test keeps them one).
const TEXT: f32 = 14.;
const SMALL: f32 = 12.;
const BOLD: f32 = 700.;
/// The dim ink tier of the dark skin.
const DIM: f32 = 0.55;
/// `--nidara-surface`: a badge at rest.
const SURFACE: f64 = 0.08;

/// What a click can land on.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Target {
    Edit(edit::Target),
    Detail(u64),
    OpenDetail(&'static str),
    /// The whole tile: a toggle that is only a toggle.
    Tile(&'static str),
    /// A capsule's badge: the quick toggle of a tile whose body opens its detail.
    Badge(&'static str),
    Previous,
    PlayPause,
    Next,
    Slider(&'static str),
}

/// What the Control Center asks a service to do.
#[derive(Clone, Debug, PartialEq)]
pub enum Act {
    Layout(layout::Stored, layout::Stored),
    OpenDetail(&'static str),
    Detail(detail::Action),
    Dark(bool),
    Night(bool),
    Dnd(bool),
    Bluetooth {
        adapter: String,
        powered: bool,
    },
    /// `SelectedPrevious`, `SelectedPlayPause`, `SelectedNext` on Media1.
    Media(&'static str),
    /// 0..1.
    Volume(f64),
    /// The default output muted, or not (a bar panel's mute, #1305).
    Mute(bool),
    Brightness {
        device: String,
        epoch: u64,
        raw: u32,
    },
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Placed {
    tile: Tile,
    /// Its glass, surface-local.
    rect: [f64; 4],
}

/// Where the grid's state regions start: past the detail's and the editor's.
const REGIONS: u32 = 200_000;

pub struct Cc {
    pub editor: edit::Editor,
    tiles: Vec<Placed>,
    pub detail: Option<detail::Detail>,
    pub detail_height: f64,
    /// The output's scale, which the grid and the detail lay out for.
    pub detail_scale: f64,
    detail_generation: u64,
    panel: [f64; 4],
    appearance: Option<nk_platform::portal::Appearance>,
    /// The tile to focus once the grid is laid out again (back from a detail), and whether
    /// it shows the ring: only when the keyboard went back.
    refocus: Option<(Target, bool)>,
    icons: Option<nk_icons::Icons>,
    glyphs: HashMap<(String, u32), Option<Arc<nk_icons::Icon>>>,
    /// The cover being shown and its picture.
    art: Option<(String, Option<Arc<Raster>>)>,
    /// Each edit layer's own view: a tile drawn alone, on its own surface.
    layers: HashMap<&'static str, nk::shell::ViewState>,
    /// What a toggle tile was last asked for, and when: shown, and acted on, until its
    /// service says so, a write fails or `detail::PENDING` passes. A click decided from a
    /// snapshot that has not caught up would only ask for the same thing again.
    wanted: HashMap<&'static str, (bool, std::time::Instant)>,
    /// What each slider was last set to (0..1), until its service says the same: a slider
    /// shows, and tells a reader, the value asked of it at once, as a toggle does its state.
    held: HashMap<&'static str, (f64, std::time::Instant)>,
}

impl Default for Cc {
    fn default() -> Self {
        Self::new()
    }
}

impl Cc {
    pub fn new() -> Self {
        Self {
            editor: Default::default(),
            tiles: vec![],
            detail: None,
            detail_height: 1080.,
            detail_scale: 1.,
            detail_generation: 0,
            panel: [0.; 4],
            appearance: None,
            refocus: None,
            icons: nk_icons::Icons::new("", &[], &crate::paths::icon_reference())
                .map_err(|e| eprintln!("nidara-shell: no icons for the Control Center: {e}"))
                .ok(),
            glyphs: HashMap::new(),
            art: None,
            layers: HashMap::new(),
            wanted: HashMap::new(),
            held: HashMap::new(),
        }
    }

    /// The tiles for this frame, under the right group's glass ending at `right`.
    pub fn place(
        &mut self,
        view: &mut HostView,
        right: f64,
        top: f64,
        status: &Status,
        stored: &layout::Stored,
        look: Option<&mut Look>,
    ) {
        self.settle(status, std::time::Instant::now());
        let seen = self.seen(status);
        let status = &*seen;
        self.tiles = self
            .editor
            .sync(stored, status, right, top, self.detail_height);
        self.panel = self.editor.panel;
        if let Some(detail) = &mut self.detail {
            detail.max_height = self.detail_height;
            detail.scale = self.detail_scale;
            detail.refresh(view, status, self.panel, look);
            self.panel = detail.panel;
        } else if let Some(look) = look {
            self.lay(view, status, look);
        }
    }

    /// The grid laid out where the editor puts it: from the viewport's left, scrolled by the
    /// editor's offset, as tall as the rows the tiles reach.
    fn lay(&mut self, view: &mut HostView, status: &Status, look: &mut Look) {
        if self.appearance.as_ref() != Some(&look.appearance) {
            self.appearance = Some(look.appearance.clone());
            let types = nk::TypeScale::load(&look.exports, &look.appearance)
                .map_err(|e| eprintln!("nidara-shell: the view has no type scale: {e}"));
            let tokens = crate::nc_view::tokens(&look.exports, &look.appearance)
                .map_err(|e| eprintln!("nidara-shell: the CC grid has no tokens: {e}"));
            match (tokens, types) {
                (Ok(t), Ok(ty)) => view.set_style(t, ty, look.appearance.reduced_motion),
                _ => view.clear_style(),
            }
        }
        let Some(tokens) = view.tokens().cloned() else {
            return;
        };
        let base = look.base.clone();
        // The editor's panel first: its scroll region places the grid (VIEW.md §12.7).
        let views = self.editor.build(status, Some(look), &base);
        self.editor.lay_out(
            views,
            tokens.with_types(view.types().expect("loaded look")),
            &mut look.text,
            self.detail_scale,
        );
        self.tiles = self.editor.tiles.clone();
        let tree = grid_tree(&self.tiles, status, Some(look), &base, &tokens.tile());
        self.lay_tree(view, &tree, &mut look.text);
    }
    fn lay_tree(&mut self, view: &mut HostView, tree: &nk::Node, text: &mut dyn TextBackend) {
        let rows = self
            .tiles
            .iter()
            .map(|p| (p.tile.y + p.tile.size.cells().1) as usize)
            .max()
            .unwrap_or(0);
        let (x, y) = self.editor.origin;
        let bounds = [
            x,
            y,
            layout::GRID_WIDTH,
            rows as f64 * (layout::UNIT + layout::GAP) - layout::GAP,
        ];
        view.show(tree, bounds, self.detail_scale, text);
        if let Some((t, ring)) = self.refocus.take() {
            self.focus(view, t);
            if !ring {
                view.state_mut().hide_ring();
            }
        }
    }

    pub fn open_detail(
        &mut self,
        view: &mut HostView,
        page: &'static str,
        status: &Status,
        look: Option<&mut Look>,
    ) {
        if self.editor.active {
            return;
        }
        self.detail_generation += 1;
        let mut detail = detail::Detail::new(page, self.detail_generation);
        detail.max_height = self.detail_height;
        detail.scale = self.detail_scale;
        // The panel's view shows the page now, from nothing: its own regions, no hover, no
        // focus and no scroll carried over from the grid.
        *view = detail::view();
        detail.refresh(view, status, self.panel, look);
        self.panel = detail.panel;
        self.detail = Some(detail);
    }
    pub fn view_id(&self) -> u64 {
        self.detail_generation
    }
    /// Back from a detail or edit mode, the ring on the tile it returns to as its page's own
    /// focus had it: a Back row pressed with the keyboard shows it, with the pointer not.
    pub fn back(&mut self, view: &mut HostView) -> bool {
        let keyboard = self.detail.as_ref().is_some() && view.state().focus_visible();
        self.back_by(view, keyboard)
    }
    /// Back, `keyboard` saying whether a key asked (Escape) or not (the panel closing).
    pub fn back_by(&mut self, view: &mut HostView, keyboard: bool) -> bool {
        if self.editor.active {
            view.state_mut().blur();
            self.editor.toggle();
            return true;
        }
        let detail = self.detail.take();
        if let Some(detail) = detail {
            // The grid again, laid out anew on the next `place`, its style read again.
            *view = grid_view();
            self.appearance = None;
            self.detail_generation += 1;
            self.editor.set_focus(None, false);
            self.refocus = Some((Target::OpenDetail(detail.page), keyboard));
            true
        } else {
            false
        }
    }
    pub fn focus(&mut self, view: &mut HostView, target: Target) {
        if let Target::Edit(t) = target {
            view.state_mut().blur();
            self.editor.reveal(t);
            self.editor.set_focus(Some(t), true);
            return;
        }
        if let Target::Detail(id) = target {
            if let Some(d) = &mut self.detail {
                d.focus_row(view, id);
            }
        } else {
            self.editor.set_focus(None, false);
            if let Some(key) = key_of(target) {
                view.state_mut().request(&key, false);
            }
            if let Target::Tile(id)
            | Target::OpenDetail(id)
            | Target::Slider(id)
            | Target::Badge(id) = target
            {
                self.editor.reveal(edit::Target::Tile(id));
            }
        }
    }
    /// The grid's focus, as a target.
    fn focused(&self, view: &HostView) -> Option<Target> {
        view.state().focus().and_then(target_of)
    }
    pub fn key(
        &mut self,
        view: &mut HostView,
        key: &nk_wayland::Key,
        status: &Status,
    ) -> Option<Act> {
        if self.editor.active {
            return self.editor.key(key, status);
        }
        if let Some(d) = &mut self.detail {
            return d.key(view, key).map(Act::Detail);
        }
        use nk::shell::KeyInput as K;
        if [0xff09, 0xfe20].contains(&key.sym) {
            // The Tab order is the readers': the editor's button, then the tiles.
            let choices: Vec<_> = self
                .nodes(view, 0, status, None)
                .into_iter()
                .filter(|(n, _)| !n.actions.is_empty())
                .map(|(_, t)| t)
                .collect();
            if choices.is_empty() {
                return None;
            }
            let current = self
                .editor
                .focus()
                .map(Target::Edit)
                .or_else(|| self.focused(view))
                .and_then(|f| choices.iter().position(|t| *t == f));
            let index = match current {
                Some(i) if key.shift || key.sym == 0xfe20 => {
                    (i + choices.len() - 1) % choices.len()
                }
                Some(i) => (i + 1) % choices.len(),
                None => 0,
            };
            self.focus(view, choices[index]);
            return None;
        }
        let input = match key.sym {
            0xff51 => K::Left,
            0xff53 => K::Right,
            0xff52 => K::Up,
            0xff54 => K::Down,
            0xff0d | 0x20 => K::Activate,
            _ => return None,
        };
        if input == K::Activate {
            let target = self.focused(view)?;
            return self.action(view, target, status, None);
        }
        let a = view.state_mut().key(input)?;
        self.activated(view, a, status)
    }
    pub fn action(
        &mut self,
        view: &mut HostView,
        target: Target,
        status: &Status,
        value: Option<f64>,
    ) -> Option<Act> {
        match target {
            Target::Edit(t) => {
                view.state_mut().blur();
                self.editor.action(t, status)
            }
            Target::Detail(id) => self.detail.as_mut()?.action(id, value).map(Act::Detail),
            other => self.toggle(other, status),
        }
    }
    /// What a control the view reports asks of the services.
    fn activated(&mut self, view: &mut HostView, a: nk::Activated, status: &Status) -> Option<Act> {
        match target_of(&a.key)? {
            Target::Slider(id) => {
                let value = view.state_mut().value(&a.key)? / 100.;
                let act = set_value(id, value, status)?;
                self.held.insert(id, (value, std::time::Instant::now()));
                Some(act)
            }
            t => self.toggle(t, status),
        }
    }
    /// A tile's act, decided from what it shows; a toggle remembers what it asked for.
    fn toggle(&mut self, t: Target, status: &Status) -> Option<Act> {
        let act = act_of(t, &self.seen(status))?;
        if let Some((id, on)) = asks(&act) {
            self.wanted.insert(id, (on, std::time::Instant::now()));
        }
        Some(act)
    }
    /// The status as the tiles show it: each toggle at what it was last asked for.
    fn seen<'a>(&self, s: &'a Status) -> std::borrow::Cow<'a, Status> {
        let now = std::time::Instant::now();
        let mut seen = std::borrow::Cow::Borrowed(s);
        for (&id, &(on, at)) in &self.wanted {
            if active(id, s) != on && now.saturating_duration_since(at) < detail::PENDING {
                wear(seen.to_mut(), id, on);
            }
        }
        for (&id, &(value, at)) in &self.held {
            if !same_value(id, value, s) && now.saturating_duration_since(at) < detail::PENDING {
                wear_value(seen.to_mut(), id, value);
            }
        }
        seen
    }
    /// The services caught up, or gave no answer in time: the tiles show what they say.
    fn settle(&mut self, s: &Status, now: std::time::Instant) {
        self.wanted.retain(|&id, &mut (on, at)| {
            active(id, s) != on && now.saturating_duration_since(at) < detail::PENDING
        });
        self.held.retain(|&id, &mut (value, at)| {
            !same_value(id, value, s) && now.saturating_duration_since(at) < detail::PENDING
        });
    }
    /// A toggle waits past `PENDING` for its service: the grid must be laid again.
    pub fn pending_due(&self) -> bool {
        let now = std::time::Instant::now();
        let late = |at: std::time::Instant| now.saturating_duration_since(at) >= detail::PENDING;
        self.wanted.values().any(|&(_, at)| late(at)) || self.held.values().any(|&(_, at)| late(at))
    }
    /// A write failed: no tile keeps showing what it asked for.
    pub fn write_failed(&mut self) {
        self.wanted.clear();
        self.held.clear();
    }
    pub fn scroll_detail(
        &mut self,
        view: &mut HostView,
        amount: nk_wayland::ScrollAmount,
        status: &Status,
    ) -> bool {
        let delta = amount.pixels;
        if self.editor.active {
            return self.editor.scroll(delta * 32., status);
        }
        let Some(d) = &mut self.detail else {
            return self.editor.scroll(delta * 32., status);
        };
        d.scroll(view, amount.into());
        true
    }
    pub fn detail_at(&self, p: (f64, f64)) -> Option<&'static str> {
        if self.editor.active {
            return None;
        }
        if self.detail.is_none() && !inside(self.editor.viewport, p) {
            return None;
        }
        if let Some(d) = &self.detail {
            return Some(d.page);
        }
        if !inside(self.editor.viewport, p) {
            return None;
        }
        self.tiles
            .iter()
            .find(|t| inside(t.rect, p))
            .map(|t| t.tile.id)
            .filter(|id| has_detail(id))
    }
    pub fn panel(&self) -> [f64; 4] {
        self.panel
    }

    pub fn contains(&self, (x, y): (f64, f64)) -> bool {
        let p = self.panel;
        x >= p[0] && x < p[0] + p[2] && y >= p[1] && y < p[1] + p[3]
    }

    /// A slider is held by the pointer, or a tile by the editor.
    pub fn dragging(&self, view: &HostView) -> bool {
        self.holding(view) || self.editor.dragging()
    }
    fn holding(&self, view: &HostView) -> bool {
        self.detail.is_none()
            && view
                .state()
                .press()
                .and_then(target_of)
                .is_some_and(|t| matches!(t, Target::Slider(_)))
    }

    /// What is under `p`, when it does something.
    pub fn target_at(&self, view: &HostView, p: (f64, f64)) -> Option<Target> {
        if self.detail.is_none()
            && let Some(t) = self.editor.target(p)
        {
            return Some(Target::Edit(t));
        }
        if self.editor.active {
            return None;
        }
        if let Some(d) = &self.detail {
            return d.target(view, p).map(Target::Detail);
        }
        if !inside(self.editor.viewport, p) {
            return None;
        }
        // The innermost control the pointer reaches, as the view hit-tests.
        view.state()
            .placed()
            .iter()
            .rfind(|n| match &n.what {
                nk::shell::What::Control(c) => {
                    c.enabled && c.pointer && n.visible().is_some_and(|r| inside(r, p))
                }
                _ => false,
            })
            .and_then(|n| target_of(&n.key))
    }

    /// The pointer moved: the hover, and a held slider's value.
    pub fn motion(
        &mut self,
        view: &mut HostView,
        p: (f64, f64),
        status: &Status,
    ) -> (bool, Option<Act>) {
        if self.editor.active {
            return (self.editor.motion(p, status), None);
        }
        // The page's pointer is the host's (it clips the grid to the viewport, and a held
        // slider follows the pointer anywhere): only what a held slider's move asks is here.
        if let Some(detail) = &mut self.detail {
            let act = detail.slid(view).map(Act::Detail);
            return (act.is_some(), act);
        }
        let act = view
            .state_mut()
            .slid()
            .and_then(|a| self.activated(view, a, status));
        (act.is_some(), act)
    }

    pub fn leave(&mut self) -> bool {
        self.editor.leave()
    }

    /// A press on `p`: what it asks for at once (a slider's value); a button acts on release.
    pub fn press(&mut self, view: &mut HostView, p: (f64, f64), status: &Status) -> Option<Act> {
        if self.detail.is_none() && (self.editor.active || self.editor.target(p).is_some()) {
            view.state_mut().blur();
            return self.editor.press(p, status);
        }
        // The page's press is the host's: `pressed` says what it asks.
        None
    }

    /// Whether the panel's view takes the pointer: the grid or a detail page, with no edit
    /// mode over it.
    pub fn view_shown(&self) -> bool {
        !self.editor.active
    }

    /// Where the panel's view is seen: the grid through the editor's viewport, which it
    /// scrolls in; a detail page whole (it scrolls its own list).
    pub fn view_clip(&self) -> Option<[f64; 4]> {
        self.detail.is_none().then_some(self.editor.viewport)
    }

    /// Whether the editor takes a press at `p` before the grid (its Edit button).
    pub fn editor_at(&self, p: (f64, f64)) -> bool {
        self.detail.is_none() && self.editor.target(p).is_some()
    }

    /// The host gave the panel's view a press: on the grid, the editor's focus goes; what the
    /// press asked at once (a slider's value), if anything.
    pub fn pressed(
        &mut self,
        view: &mut HostView,
        a: Option<nk::Activated>,
        status: &Status,
    ) -> Option<Act> {
        if let Some(d) = &mut self.detail {
            return d.pressed(view, a).map(Act::Detail);
        }
        self.editor.set_focus(None, false);
        a.and_then(|a| self.activated(view, a, status))
    }

    /// The host gave the panel's view the release: what it asks (a button or row released
    /// over itself, a slider's last value).
    pub fn released(
        &mut self,
        view: &mut HostView,
        a: Option<nk::Activated>,
        status: &Status,
    ) -> Option<Act> {
        if let Some(d) = &mut self.detail {
            return d.released(view, a).map(Act::Detail);
        }
        a.and_then(|a| self.activated(view, a, status))
    }

    pub fn release_edit(&mut self, status: &Status) -> Option<Act> {
        self.editor.release(status)
    }
    pub fn named(&mut self, target: Target, name: &str, status: &Status) -> Option<Act> {
        if let Target::Edit(edit::Target::Tile(id)) = target {
            self.editor.named(id, name, status)
        } else if let Target::Detail(id) = target {
            self.detail.as_mut()?.named(id, name).map(Act::Detail)
        } else {
            None
        }
    }
    pub fn context(&mut self, p: (f64, f64), _status: &Status) -> Option<Act> {
        if self.editor.active {
            if let Some(edit::Target::Tile(id)) = self.editor.target(p) {
                self.editor.menu = Some(id);
                self.editor.set_focus(Some(edit::Target::Tile(id)), false);
            }
            None
        } else {
            self.detail_at(p).map(Act::OpenDetail)
        }
    }

    /// The value a slider shows: the held one while it is held.
    #[cfg(test)]
    fn shown(&self, view: &HostView, id: &'static str, status: &Status) -> f64 {
        key_of(Target::Slider(id))
            .and_then(|k| view.state().value(&k))
            .map_or_else(|| value_of(id, status), |v| v / 100.)
    }

    /// The tiles' glass, each a pane of the `controlCenter` piece stepped by its short
    /// side, and the veil under them.
    pub fn glass(
        &self,
        tokens: &serde_json::Value,
        reduce_transparency: bool,
    ) -> (Vec<Group>, Vec<Veil>) {
        if let Some(d) = &self.detail {
            let pane = Pane {
                x: d.panel[0],
                y: d.panel[1],
                width: d.panel[2],
                height: d.panel[3],
                radius: SQUARE_RADIUS,
                exponent: 2.,
                pointer: None,
            };
            let groups =
                crate::material::piece(tokens, "controlCenter", true, reduce_transparency, pane)
                    .map(|m| Group {
                        clip: None,
                        opacity: 1.,
                        tone: m.tone,
                        shadow: m.shadow,
                        shapes: vec![pane],
                    })
                    .into_iter()
                    .collect();
            return (
                groups,
                self.veil(tokens, reduce_transparency).into_iter().collect(),
            );
        }
        let mut groups: Vec<Group> = self
            .tiles
            .iter()
            .filter(|_| !self.editor.layered)
            .filter_map(|p| {
                let pane = pane_of(p);
                let m = crate::material::piece(
                    tokens,
                    "controlCenter",
                    true,
                    reduce_transparency,
                    pane,
                )?;
                Some(Group {
                    clip: Some(MaterialRect {
                        x: self.editor.viewport[0],
                        y: self.editor.viewport[1],
                        width: self.editor.viewport[2],
                        height: self.editor.viewport[3],
                    }),
                    opacity: 1.,
                    tone: m.tone,
                    shadow: m.shadow,
                    shapes: vec![pane],
                })
            })
            .collect();
        groups.extend(self.editor.glass(tokens, reduce_transparency));
        (
            groups,
            self.veil(tokens, reduce_transparency).into_iter().collect(),
        )
    }

    /// The fixed veil: the tiles' box, `inset` inside it.
    fn veil(&self, tokens: &serde_json::Value, reduce_transparency: bool) -> Option<Veil> {
        let v = tokens["variants"].as_array()?.iter().find(|v| {
            v["dark"].as_bool() == Some(true)
                && v["reduceTransparency"].as_bool() == Some(reduce_transparency)
        })?["veil"]
            .clone();
        let n = |k: &str| v[k].as_f64();
        let inset = n("inset")?;
        let x0 = self
            .tiles
            .iter()
            .map(|t| t.rect[0])
            .fold(f64::MAX, f64::min)
            + inset;
        let y0 = self
            .tiles
            .iter()
            .map(|t| t.rect[1])
            .fold(f64::MAX, f64::min)
            + inset;
        let x1 = self
            .tiles
            .iter()
            .map(|t| t.rect[0] + t.rect[2])
            .fold(f64::MIN, f64::max)
            - inset;
        let y1 = self
            .tiles
            .iter()
            .map(|t| t.rect[1] + t.rect[3])
            .fold(f64::MIN, f64::max)
            - inset;
        let (x0, y0, x1, y1) = if self.detail.is_some() || self.editor.active {
            let p = self.panel;
            (
                p[0] + inset,
                p[1] + inset,
                p[0] + p[2] - inset,
                p[1] + p[3] - inset,
            )
        } else {
            (x0, y0, x1, y1)
        };
        (x1 > x0 && y1 > y0 && n("strength")? > 0.).then(|| Veil {
            x: x0,
            y: y0,
            width: x1 - x0,
            height: y1 - y0,
            falloff: n("falloff").unwrap_or(0.),
            strength: n("strength").unwrap_or(0.),
            exponent: n("exponent").unwrap_or(1.),
        })
    }

    /// The washes over the glass the last painted frame declared: badges at rest, what is
    /// on, the hover and the press (nk-view's, VIEW.md §12.4).
    pub fn states(&self, view: &HostView, _status: &Status) -> Vec<StateRegion> {
        if let Some(d) = &self.detail {
            return d.states(view);
        }
        if self.editor.active {
            return self.editor.states();
        }
        let mut out = view.frame().states.clone();
        out.extend(self.editor.states());
        out
    }

    /// The selected player's cover, decoded once per file.
    fn cover(&mut self, status: &Status) -> Option<Arc<Raster>> {
        let path = status.media.as_ref()?.art.clone()?;
        if self.art.as_ref().map(|(p, _)| p) != Some(&path) {
            let picture = decode(&path)
                .and_then(|(w, h, px)| Raster::from_rgba(w, h, px))
                .map_err(|e| eprintln!("nidara-shell: the cover {path}: {e}"))
                .ok()
                .map(Arc::new);
            self.art = Some((path, picture));
        }
        self.art.as_ref()?.1.clone()
    }

    /// Everything inside the panel. Without the compositor's glass, `fallback` is the
    /// tiles' own opaque base and the washes, painted here (D5).
    pub fn paint(
        &mut self,
        view: &mut HostView,
        c: &mut Canvas,
        look: &mut Look,
        status: &Status,
        fallback: Option<Color>,
    ) {
        if let Some(d) = &mut self.detail {
            d.paint(view, c, look, fallback);
            return;
        }
        self.editor.paint_under(c, fallback);
        c.clip(rect(self.editor.viewport));
        if !self.editor.layered && view.tokens().is_some() {
            if let Some(base) = fallback {
                for p in &self.tiles {
                    c.rounded_rect(rect(p.rect), radius_of(p), base);
                }
            }
            let cover = self.cover(status);
            let (icons, glyphs) = (&mut self.icons, &mut self.glyphs);
            let mut glyph = |name: &str, size: f64| glyph(icons, glyphs, name, size);
            if let Err(e) = view.paint(c, &mut glyph, fallback.is_none()) {
                eprintln!("nidara-shell: the CC grid cannot be drawn: {e}");
            }
            paint_slots(c, look, view.state(), status, cover.as_deref(), &mut glyph);
        }
        c.pop_clip();
        self.editor.paint(c, look, fallback);
    }

    pub fn edit_tiles(&self) -> Vec<(&'static str, [f64; 4], Size)> {
        self.tiles
            .iter()
            .map(|p| (p.tile.id, p.rect, p.tile.size))
            .collect()
    }
    /// One tile drawn alone on its edit layer, 6 in from the layer's corner, as the grid
    /// draws it, with its Remove mark when it can be removed.
    pub fn paint_edit_layer(
        &mut self,
        view: &mut HostView,
        id: &'static str,
        c: &mut Canvas,
        look: &mut Look,
        status: &Status,
    ) -> nk_wayland::Result<()> {
        let Some(mut placed) = self.tiles.iter().find(|p| p.tile.id == id).copied() else {
            return Ok(());
        };
        let (Some(tokens), Some(types)) = (view.tokens().cloned(), view.types().cloned()) else {
            return Ok(());
        };
        placed.rect[0] = 6.;
        placed.rect[1] = 6.;
        let base = look.base.clone();
        let tree = tile_view(&placed, status, Some(look), &base, &tokens.tile());
        let state = self.layers.entry(id).or_insert_with(|| {
            let mut s = nk::shell::ViewState::new(REGIONS);
            s.set_slides(false);
            s
        });
        state.layout_in(
            &tree,
            placed.rect,
            self.detail_scale,
            tokens.with_types(&types),
            &mut look.text,
            std::time::Instant::now(),
        );
        let cover = {
            let path = status.media.as_ref().and_then(|m| m.art.clone());
            self.art
                .as_ref()
                .filter(|(p, _)| Some(p) == path.as_ref())
                .and_then(|(_, a)| a.clone())
        };
        let state = &self.layers[id];
        let (icons, glyphs) = (&mut self.icons, &mut self.glyphs);
        let mut glyph = |name: &str, size: f64| glyph(icons, glyphs, name, size);
        state.paint(c, tokens.with_types(&types), &mut glyph, None)?;
        paint_slots(c, look, state, status, cover.as_deref(), &mut glyph);
        if !layout::meta_of(id).unwrap().fixed {
            crate::notification_card::text(
                c,
                look,
                "×",
                &TextStyle {
                    size: 16.,
                    ..look.base.clone()
                },
                [placed.rect[2] - 14., 6., 20., 24.],
                1,
                1.,
            );
        }
        Ok(())
    }

    /// What a reader is told by hand, ids from `first` on: the open detail's rows, or edit
    /// mode's; on the grid only edit mode's own controls (its Edit button), since the tiles
    /// are the view's and the kit says them (`grid_reader`, `HostView::semantics`).
    pub fn nodes(
        &self,
        view: &HostView,
        first: nk_a11y::NodeId,
        _status: &Status,
        look: Option<&Look>,
    ) -> Vec<(nk_a11y::Node, Target)> {
        if let Some(d) = &self.detail {
            return d.nodes(view, first, look);
        }
        self.editor.controls_nodes(first, look)
    }

    /// Whether the tiles are on screen as the view lays them: the kit describes them to a
    /// reader and answers its requests (neither a detail nor edit mode is open).
    pub fn grid_reader(&self) -> bool {
        self.detail.is_none() && !self.editor.active
    }

    /// What a reader's request on a tile asked for, once the host answered it: as the
    /// pointer's release would.
    pub fn reader(
        &mut self,
        view: &mut HostView,
        a: Option<nk::Activated>,
        status: &Status,
    ) -> Option<Act> {
        self.released(view, a, status)
    }

    /// A reader's value for a slider, 0..100.
    pub fn set_from_reader(
        &mut self,
        id: &'static str,
        percent: f64,
        status: &Status,
    ) -> Option<Act> {
        set_value(id, (percent / 100.).clamp(0., 1.), status)
    }
}

/// A glyph by name, looked up once per size; the empty name of a slot is nothing.
fn glyph(
    icons: &mut Option<nk_icons::Icons>,
    glyphs: &mut HashMap<(String, u32), Option<Arc<nk_icons::Icon>>>,
    name: &str,
    size: f64,
) -> Option<Arc<nk_icons::Icon>> {
    if name.is_empty() {
        return None;
    }
    let px = size.round() as u32;
    glyphs
        .entry((name.to_string(), px))
        .or_insert_with(|| {
            icons.as_mut().and_then(|i| {
                i.get(name, px)
                    .map_err(|e| eprintln!("nidara-shell: no {name}: {e}"))
                    .ok()
            })
        })
        .clone()
}

/// A tile's controls by key: `t:` the whole tile, `d:` its detail, `b:` its badge, `s:` its
/// slider, `m:` the player's buttons.
fn key_of(t: Target) -> Option<nk::Key> {
    Some(nk::Key(match t {
        Target::Tile(id) => format!("t:{id}"),
        Target::OpenDetail(id) => format!("d:{id}"),
        Target::Badge(id) => format!("b:{id}"),
        Target::Slider(id) => format!("s:{id}"),
        Target::Previous => "m:previous".into(),
        Target::PlayPause => "m:play".into(),
        Target::Next => "m:next".into(),
        Target::Edit(_) | Target::Detail(_) => return None,
    }))
}
fn target_of(k: &nk::Key) -> Option<Target> {
    let (kind, rest) = k.0.split_once(':')?;
    let id = || layout::REGISTRY.iter().find(|m| m.id == rest).map(|m| m.id);
    Some(match kind {
        "t" => Target::Tile(id()?),
        "d" => Target::OpenDetail(id()?),
        "b" => Target::Badge(id()?),
        "s" => Target::Slider(id()?),
        "m" => match rest {
            "previous" => Target::Previous,
            "play" => Target::PlayPause,
            "next" => Target::Next,
            _ => return None,
        },
        _ => return None,
    })
}

/// What a tile is first, for a reader: its slider, its toggle, its badge, else its detail.
fn primary(id: &'static str, size: Size) -> Target {
    match (id, size) {
        ("volume" | "brightness", Size::FullWidth | Size::Tall) => Target::Slider(id),
        ("media", _) => Target::OpenDetail(id),
        (id, Size::Single) if toggles(id) => Target::Tile(id),
        ("dark_mode" | "focus", _) => Target::Tile(id),
        ("night_light" | "bt" | "ethernet", Size::Wide | Size::Square) => Target::Badge(id),
        (id, _) if has_detail(id) => Target::OpenDetail(id),
        _ => Target::Tile(id),
    }
}

/// Whether a player's button can act now.
fn enabled(t: Target, s: &Status) -> bool {
    s.media.as_ref().is_some_and(|m| match t {
        Target::Previous => m.can_control && m.can_previous,
        Target::Next => m.can_control && m.can_next,
        _ => m.can_control,
    })
}

/// A tile's corner, as `radius_of` gives its glass and the kit's tile takes it: a 2×2 the
/// square corner, the 4×1 the dock's, the rest capsules and circles (the editor's cells).
fn corner_of(size: Size) -> nk::Corner {
    match size {
        Size::Square => nk::Corner::Fixed(SQUARE_RADIUS as u32),
        Size::FullWidth => nk::Corner::Fixed(wide_radius().round() as u32),
        _ => nk::Corner::Pill,
    }
}

/// The grid: each tile on its cells, the editor's placement (VIEW.md §12.4).
fn grid_tree(
    tiles: &[Placed],
    status: &Status,
    look: Option<&Look>,
    base: &TextStyle,
    style: &nk::shell::TileStyle,
) -> nk::Node {
    let cells = tiles
        .iter()
        .map(|p| nk::Cell {
            at: (p.tile.x as usize, p.tile.y as usize),
            span: (
                p.tile.size.cells().0 as usize,
                p.tile.size.cells().1 as usize,
            ),
            child: tile_view(p, status, look, base, style),
        })
        .collect();
    nk::Grid::new(
        "grid",
        layout::COLS as usize,
        layout::UNIT,
        layout::GAP,
        cells,
    )
    .into()
}

/// Room of `px`, for a measure of the tiles' own the spacing scale has no step for.
fn strut(key: String, px: f64) -> nk::DrawingArea {
    nk::DrawingArea::new(key, px)
}

/// `child` laid in the middle of the tile, both ways.
fn centred_in(key: String, child: nk::Node) -> nk::Node {
    use nk::{Align, Justify};
    nk::Column::new(key, vec![child])
        .justify(Justify::Center)
        .align(Align::Center)
        .into()
}

/// One tile: a pane of the CC's glass in its size's corner, holding its controls and what
/// they show, as the TS tiles laid them (`tile.ts`, `BaseIsland.tsx`).
fn tile_view(
    p: &Placed,
    status: &Status,
    look: Option<&Look>,
    base: &TextStyle,
    style: &nk::shell::TileStyle,
) -> nk::Node {
    use nk::shell::{TileContent, TileSize};
    use nk::{Align, Ink, Justify, Node};
    let id = p.tile.id;
    let size = match p.tile.size {
        Size::Single => TileSize::Single,
        Size::Wide => TileSize::Wide,
        Size::Square => TileSize::Square,
        Size::Tall => TileSize::Tall,
        Size::FullWidth => TileSize::Full,
    };
    let k = |part: &str| format!("{id}/{part}");
    let on = active(id, status);
    let (title, sub) = look.map_or((id.to_string(), String::new()), |l| texts(id, status, l));
    let text = |part: &str, t: String, size: f32, weight: f32| {
        nk::Label::new(k(part), t).style(sized(base, size, weight))
    };
    let detail = has_detail(id).then(|| key_of(Target::OpenDetail(id)).unwrap());
    let said =
        |k: &'static str| look.map_or(k.to_string(), |l| l.text_of(&crate::menu::Label::Key(k)));
    // What a reader calls the second action, the one that opens the tile's details.
    let open = format!("{} · {}", said(name_key(id)), said("cc.detail.open"));
    let description = sub.clone();
    let tile = |content: TileContent| {
        nk::shell::Tile::new(id, size, content, style, base)
            .full_corner(wide_radius())
            .description(description.clone())
    };
    match (id, p.tile.size) {
        ("cpu_memory", _) => {
            let large = p.tile.size == Size::Square;
            let ring = if large { 56. } else { 34. };
            let names: &[&str] = if p.tile.size == Size::Single {
                &["shell.cc.cpu"]
            } else {
                &["shell.cc.cpu", "shell.cc.ram"]
            };
            let mut row: Vec<Node> = vec![];
            for (n, name) in names.iter().enumerate() {
                if n > 0 {
                    row.push(strut(k("between"), 96. - ring).into());
                }
                row.push(
                    nk::Column::new(
                        k(&format!("gauge{n}")),
                        vec![
                            nk::DrawingArea::new(k(&format!("ring{n}")), ring).into(),
                            strut(k(&format!("under{n}")), 3.).into(),
                            text(
                                &format!("name{n}"),
                                crate::i18n::text(name),
                                style.small,
                                400.,
                            )
                            .ink(Ink::Secondary)
                            .into(),
                        ],
                    )
                    .align(Align::Center)
                    .into(),
                );
            }
            // The rings are painted: the tile is heard as one group, its values said.
            tile(TileContent::Custom(Box::new(centred_in(
                k("centre"),
                nk::Row::new(k("gauges"), row).align(Align::Start).into(),
            ))))
            .named(title.clone())
            .into()
        }
        ("battery", sz) => {
            let percent = status
                .battery
                .map_or(String::new(), |b| format!("{:.0}%", b.fraction * 100.));
            let state = battery_text(status, look);
            let body = match sz {
                Size::Single => centred_in(
                    k("centre"),
                    nk::Column::new(
                        k("stack"),
                        vec![
                            nk::DrawingArea::new(k("glyph"), style.icon).into(),
                            strut(k("under"), 3.).into(),
                            text("percent", percent, style.title, 400.).into(),
                        ],
                    )
                    .align(Align::Center)
                    .into(),
                ),
                Size::Square => {
                    let mut centre = sized(base, style.small, 400.);
                    centre.alignment = nk_text::Alignment::Center;
                    nk::Column::new(
                        k("stack"),
                        vec![
                            nk::DrawingArea::new(k("glyph"), 56.).into(),
                            strut(k("under"), 3.).into(),
                            text("percent", percent, style.title, 400.).into(),
                            nk::Row::new(
                                k("state-row"),
                                vec![
                                    strut(k("state-l"), 12.).into(),
                                    nk::Label::new(k("state"), state)
                                        .style(centre)
                                        .lines(2)
                                        .ink(Ink::Dim)
                                        .grow()
                                        .into(),
                                    strut(k("state-r"), 12.).into(),
                                ],
                            )
                            .into(),
                        ],
                    )
                    .justify(Justify::Center)
                    .align(Align::Center)
                    .into()
                }
                _ => nk::Row::new(
                    k("row"),
                    vec![
                        strut(k("lead"), 18.).into(),
                        nk::DrawingArea::new(k("glyph"), style.icon).into(),
                        strut(k("gap"), 16.).into(),
                        nk::Column::new(
                            k("texts"),
                            vec![
                                text("percent", percent, style.title, 400.).into(),
                                text("state", state, style.small, 400.)
                                    .lines(2)
                                    .ink(Ink::Dim)
                                    .into(),
                            ],
                        )
                        .justify(Justify::Center)
                        .grow()
                        .into(),
                        strut(k("end"), 14.).into(),
                    ],
                )
                .align(Align::Center)
                .into(),
            };
            tile(TileContent::Custom(Box::new(body)))
                .control(key_of(Target::OpenDetail(id)).unwrap(), title)
                .into()
        }
        ("media", _) => {
            let media = status.media.clone().unwrap_or_default();
            let action = |t: Target, icon: &str, primary: bool| nk::shell::TileAction {
                key: key_of(t).unwrap(),
                action: String::new(),
                icon: icon.into(),
                name: said(match t {
                    Target::Previous => "cc.detail.previous",
                    Target::Next => "cc.detail.next",
                    _ => "cc.detail.play-pause",
                }),
                enabled: enabled(t, status),
                primary,
            };
            let play = if media.playing {
                "nd-media-playback-pause"
            } else {
                "nd-media-playback-start"
            };
            tile(TileContent::Picture {
                title: title.clone(),
                subtitle: media.artist.clone(),
                actions: vec![
                    action(Target::Previous, "nd-media-skip-backward", false),
                    action(Target::PlayPause, play, true),
                    action(Target::Next, "nd-media-skip-forward", false),
                ],
            })
            .control(key_of(Target::OpenDetail(id)).unwrap(), title)
            .into()
        }
        ("volume" | "brightness", Size::FullWidth | Size::Tall) => {
            let icons = if id == "brightness" {
                ("nd-display-brightness-low", 14., "nd-display-brightness")
            } else if p.tile.size == Size::Tall {
                let high = status
                    .volume
                    .map_or("nd-audio-volume-high", crate::status::volume_icon);
                ("nd-audio-volume-low", 16., high)
            } else {
                ("nd-audio-volume-low", 16., "nd-audio-volume-high")
            };
            nk::shell::SliderTile::new(
                id,
                size,
                key_of(Target::Slider(id)).unwrap(),
                nk::SliderRange::new(0., 100., 5., (value_of(id, status) * 100.).round()),
                icons,
                style,
            )
            .named(said(name_key(id)), "")
            .detail(key_of(Target::OpenDetail(id)).unwrap(), open)
            .full_corner(wide_radius())
            .into()
        }
        (_, Size::Single) => {
            let t = tile(TileContent::Icon(icon_of(id, status).into()));
            if toggles(id) {
                let t = t
                    .control(key_of(Target::Tile(id)).unwrap(), title)
                    .toggle(on);
                match detail {
                    Some(d) => t.detail(d, open),
                    None => t,
                }
                .into()
            } else {
                t.control(key_of(primary(id, p.tile.size)).unwrap(), title)
                    .into()
            }
        }
        _ => {
            // A capsule: the badge, then the title over its subtitle.
            let badge = match primary(id, p.tile.size) {
                Target::Badge(_) => key_of(Target::Badge(id)),
                _ => None,
            };
            let (key, name) = match primary(id, p.tile.size) {
                Target::Tile(_) => (key_of(Target::Tile(id)), title.clone()),
                // Beside a badge that is the toggle, the tile only opens its details.
                _ => (key_of(Target::OpenDetail(id)), open.clone()),
            };
            let t = tile(TileContent::Badge {
                icon: icon_of(id, status).into(),
                title: title.clone(),
                subtitle: sub,
                toggle: badge,
                lit: on && has_state(id),
            })
            .control(key.unwrap(), name);
            if toggles(id) && primary(id, p.tile.size) == Target::Tile(id) {
                t.toggle_in_badge()
            } else {
                t
            }
            .into()
        }
    }
}

/// What the surface paints itself in the view's slots: covers, the battery's glyph, the
/// resource rings and their numbers, a slider's value as it moves.
fn paint_slots(
    c: &mut Canvas,
    look: &mut Look,
    state: &nk::shell::ViewState,
    status: &Status,
    cover: Option<&Raster>,
    glyph: &mut dyn FnMut(&str, f64) -> Option<Arc<nk_icons::Icon>>,
) {
    let inks = look.window.tokens.look;
    let ink = |alpha: f32| inks.primary.multiply_alpha(alpha);
    for n in state.placed() {
        let (Some((id, part)), Some(visible)) = (n.key.0.split_once('/'), n.visible()) else {
            continue;
        };
        if n.alpha <= 0. || !matches!(n.what, nk::shell::What::Icon(ref i) if i.name.is_empty()) {
            continue;
        }
        let r = n.rect;
        c.push_opacity(n.alpha);
        c.clip(rect(visible));
        let painted = (|| -> nk_text::Result<()> {
            match (id, part) {
                ("media", "cover") => {
                    let radius = if r[2] >= layout::UNIT {
                        r[2] / 2.
                    } else if r[2] > 50. {
                        15.
                    } else {
                        10.
                    };
                    match cover {
                        Some(art) => {
                            c.clip_rounded_rect(rect(r), radius);
                            c.image(art, rect(r), ImageFit::Cover);
                            c.pop_clip();
                        }
                        None if r[2] >= layout::UNIT => {
                            if let Some(i) = glyph("nd-media-playback-start", 22.) {
                                c.icon(&i, centred(r, 22.), ink(1.));
                            }
                        }
                        None => c.rounded_rect(rect(r), radius, ink(SURFACE as f32)),
                    }
                }
                ("battery", "glyph") => {
                    if let Some(b) = status.battery {
                        crate::bar::paint_battery(c, rect(r), b, &inks);
                    }
                }
                ("cpu_memory", ring) if ring.starts_with("ring") => {
                    let (cpu, ram) = status.aux.resources.unwrap_or((0., 0.));
                    let value = if ring == "ring0" { cpu } else { ram };
                    let large = r[2] > 40.;
                    let (cx, cy) = (r[0] + r[2] / 2., r[1] + r[3] / 2.);
                    let width = if large { 5. } else { 4. };
                    c.progress_arc((cx, cy), r[2] / 2. - 3., width, 1., ink(0.18));
                    c.progress_arc((cx, cy), r[2] / 2. - 3., width, value, ink(1.));
                    let number = if status.aux.resources.is_some() {
                        format!("{:.0}", value * 100.)
                    } else {
                        "—".into()
                    };
                    let style = TextStyle {
                        size: if large { 18. } else { 12. },
                        ..look.base.clone()
                    };
                    let l = lay_out(look, &number, &style, f32::MAX)?;
                    let m = l.measured_size();
                    c.layout(
                        &l,
                        (
                            (cx - f64::from(m.width) / 2.) as f32,
                            (cy - f64::from(m.height) / 2.) as f32,
                        ),
                        ink(1.),
                    )?;
                }
                ("volume" | "brightness", "value") => {
                    let key = key_of(Target::Slider(if id == "volume" {
                        "volume"
                    } else {
                        "brightness"
                    }))
                    .unwrap();
                    let value = state.value(&key).unwrap_or(0.);
                    let label = format!("{value}%");
                    let tall = state.rect(&key).is_some_and(|s| s[3] > s[2]);
                    let style = if tall {
                        style(look, TEXT, BOLD)
                    } else {
                        style(look, SMALL, 400.)
                    };
                    let l = lay_out(look, &label, &style, f32::MAX)?;
                    let m = l.measured_size();
                    let (w, h) = (f64::from(m.width), f64::from(m.height));
                    let y = r[1] + (r[3] - h) / 2.;
                    if tall {
                        // Over the fill it turns dark, as nk-view's own content does.
                        let s = state.rect(&key).unwrap_or(r);
                        let top = s[1] + s[3] * (1. - value / 100.);
                        let colour = if y + h / 2. >= top {
                            Color::new([0., 0., 0., 0.85])
                        } else {
                            ink(1.)
                        };
                        c.layout(&l, ((r[0] + (r[2] - w) / 2.) as f32, y as f32), colour)?;
                    } else {
                        c.layout(&l, ((r[0] + r[2] - w) as f32, y as f32), ink(DIM))?;
                    }
                }
                _ => {}
            }
            Ok(())
        })();
        c.pop_clip();
        c.pop_opacity();
        if let Err(error) = painted {
            nk::diagnostics::warning(format!("paint Control Center {}: {error}", n.key.0));
        }
    }
}

/// Whether a tile can be shown: its service there, its hardware present. A widget the
/// Rust shell does not draw yet (B2.3) is left out.
pub fn available(id: &str, s: &Status) -> bool {
    match id {
        "battery" => s.battery.is_some(),
        "clipboard" => crate::ccaux::clipboard_available(),
        "cpu_memory" => {
            std::path::Path::new("/proc/stat").exists()
                && std::path::Path::new("/proc/meminfo").exists()
        }
        "ethernet" => wired(s).is_some(),
        "vpn" => vpn_profiles(s).next().is_some(),
        "wifi" => s.wifi.is_some(),
        "bt" => s.bluetooth.is_some(),
        "brightness" => s.brightness.is_some(),
        "media" | "volume" | "screenshot" | "screenrecord" | "dark_mode" | "night_light"
        | "focus" => true,
        _ => false,
    }
}

/// On: what the tile's white (or its badge's) says.
pub fn active(id: &str, s: &Status) -> bool {
    use crate::status::Wifi;
    match id {
        "wifi" => matches!(s.wifi, Some(Wifi::Connected(_) | Wifi::Connecting)),
        "ethernet" => wired(s).is_some_and(|d| d["wiredEnabled"] == true),
        "vpn" => vpn_active(s).next().is_some(),
        "bt" => s.bluetooth.as_ref().is_some_and(|b| b.powered),
        "dark_mode" => s.dark,
        "night_light" => s.night.is_some_and(|n| n.enabled),
        "focus" => s.dnd,
        "screenrecord" => s.capture.running,
        _ => false,
    }
}

/// A tile with an on and an off: its badge (or its 1×1) wears it.
fn has_state(id: &str) -> bool {
    matches!(
        id,
        "wifi" | "bt" | "ethernet" | "dark_mode" | "night_light" | "focus"
    )
}

/// A tile that is a toggle: at 1×1 the whole tile is the button.
fn toggles(id: &str) -> bool {
    matches!(
        id,
        "bt" | "ethernet" | "dark_mode" | "night_light" | "focus"
    )
}

pub fn act_of(t: Target, s: &Status) -> Option<Act> {
    let id = match t {
        Target::Edit(_) => return None,
        Target::OpenDetail(id) => return Some(Act::OpenDetail(id)),
        Target::Detail(_) => return None,
        Target::Tile(id) | Target::Badge(id) => id,
        Target::Previous => return Some(Act::Media("SelectedPrevious")),
        Target::PlayPause => return Some(Act::Media("SelectedPlayPause")),
        Target::Next => return Some(Act::Media("SelectedNext")),
        Target::Slider(_) => return None,
    };
    Some(match id {
        "ethernet" => {
            let device = wired(s)?;
            let owner = s.details.network.as_ref()?.get("_serviceOwner")?.as_str()?;
            Act::Detail(detail::Action::Call {
                owner: owner.into(),
                action: Box::new(detail::Action::WiredPower(
                    device["path"].as_str()?.into(),
                    device["wiredEnabled"] != true,
                )),
            })
        }
        "dark_mode" => Act::Dark(!s.dark),
        "focus" => Act::Dnd(!s.dnd),
        "night_light" => Act::Night(!s.night?.enabled),
        "bt" => {
            let b = s.bluetooth.as_ref()?;
            Act::Bluetooth {
                adapter: b.adapter.clone(),
                powered: !b.powered,
            }
        }
        id if has_detail(id) => Act::OpenDetail(id),
        _ => return None,
    })
}

/// The tile a toggle act is for, and what it asks: the inverse of `act_of`.
fn asks(act: &Act) -> Option<(&'static str, bool)> {
    Some(match act {
        Act::Dark(on) => ("dark_mode", *on),
        Act::Dnd(on) => ("focus", *on),
        Act::Night(on) => ("night_light", *on),
        Act::Bluetooth { powered, .. } => ("bt", *powered),
        Act::Detail(detail::Action::Call { action, .. }) => match **action {
            detail::Action::WiredPower(_, on) => ("ethernet", on),
            _ => return None,
        },
        _ => return None,
    })
}

/// `s` with tile `id` at `on`, where `active` reads it.
fn wear(s: &mut Status, id: &str, on: bool) {
    match id {
        "dark_mode" => s.dark = on,
        "focus" => s.dnd = on,
        "night_light" => {
            if let Some(n) = &mut s.night {
                n.enabled = on;
            }
        }
        "bt" => {
            if let Some(b) = &mut s.bluetooth {
                b.powered = on;
            }
        }
        "ethernet" => {
            let Some(path) = wired(s).and_then(|d| d["path"].as_str()).map(str::to_owned) else {
                return;
            };
            if let Some(network) = &mut s.details.network
                && let Some(devices) = Arc::make_mut(network)["devices"].as_array_mut()
                && let Some(d) = devices.iter_mut().find(|d| d["path"] == path.as_str())
            {
                d["wiredEnabled"] = serde_json::Value::Bool(on);
            }
        }
        _ => {}
    }
}

fn has_detail(id: &str) -> bool {
    matches!(
        id,
        "battery"
            | "clipboard"
            | "ethernet"
            | "vpn"
            | "wifi"
            | "bt"
            | "volume"
            | "media"
            | "brightness"
            | "night_light"
            | "screenshot"
            | "screenrecord"
    )
}

fn value_of(id: &str, s: &Status) -> f64 {
    match id {
        "volume" => s.volume.map_or(0., |v| v.level.clamp(0., 1.)),
        "brightness" => s.brightness.as_ref().map_or(0., |b| b.fraction()),
        _ => 0.,
    }
}

/// Whether a slider's service already says `value` (0..1), at the slider's whole percent.
fn same_value(id: &str, value: f64, s: &Status) -> bool {
    (value_of(id, s) * 100.).round() == (value * 100.).round()
}

/// The status as a slider set to `value` (0..1) shows it.
fn wear_value(s: &mut Status, id: &str, value: f64) {
    match id {
        "volume" => {
            if let Some(v) = &mut s.volume {
                v.level = value;
            }
        }
        "brightness" => {
            if let Some(b) = &mut s.brightness {
                b.current = b.raw(value);
            }
        }
        _ => {}
    }
}

fn set_value(id: &str, value: f64, s: &Status) -> Option<Act> {
    match id {
        "volume" => Some(Act::Volume(value)),
        "brightness" => {
            let b = s.brightness.as_ref()?;
            Some(Act::Brightness {
                device: b.device.clone(),
                epoch: b.epoch,
                raw: b.raw(value),
            })
        }
        _ => None,
    }
}

pub(super) fn wired(s: &Status) -> Option<&serde_json::Value> {
    s.details.network.as_ref()?["devices"]
        .as_array()?
        .iter()
        .filter(|d| d["kind"] == 1)
        .max_by_key(|d| d["state"] == 100)
}
pub(super) fn vpn_profiles(s: &Status) -> impl Iterator<Item = &serde_json::Value> {
    s.details
        .network
        .as_ref()
        .and_then(|n| n["profiles"].as_array())
        .into_iter()
        .flatten()
        .filter(|p| matches!(p["type"].as_str(), Some("vpn" | "wireguard")))
}
pub(super) fn vpn_active(s: &Status) -> impl Iterator<Item = &serde_json::Value> {
    s.details
        .network
        .as_ref()
        .and_then(|n| n["active"].as_array())
        .into_iter()
        .flatten()
        .filter(|p| p["vpn"] == true || matches!(p["type"].as_str(), Some("vpn" | "wireguard")))
}
fn pane_of(p: &Placed) -> Pane {
    let r = p.rect;
    Pane {
        x: r[0],
        y: r[1],
        width: r[2],
        height: r[3],
        radius: radius_of(p),
        exponent: 2.,
        pointer: None,
    }
}

/// A 4×1's corner: not a capsule but the dock's shape, its corner at the dock's default
/// icon. The notification cards take it too.
pub(crate) fn wide_radius() -> f64 {
    crate::geometry::capsule_radius(64.)
}

/// A 1×1 is a circle, a 2×1 or 1×2 a capsule, a 2×2 the corner; a 4×1 is `wide_radius`.
fn radius_of(p: &Placed) -> f64 {
    let r = p.rect;
    match p.tile.size {
        Size::Square => SQUARE_RADIUS,
        Size::FullWidth => wide_radius(),
        _ => r[2].min(r[3]) / 2.,
    }
}

fn icon_of(id: &str, s: &Status) -> &'static str {
    match id {
        "battery" => "nd-battery",
        "cpu_memory" => "nd-cpu",
        "clipboard" => "nd-clipboard",
        "ethernet" => "nd-network-wired",
        "vpn" => {
            if vpn_active(s).next().is_some() {
                "nd-network-vpn"
            } else {
                "nd-network-vpn-disconnected"
            }
        }
        "wifi" => s
            .wifi
            .map_or("nd-network-wireless-disabled", crate::status::wifi_icon),
        "bt" => {
            if s.bluetooth.as_ref().is_some_and(|b| b.powered) {
                "nd-bluetooth-active"
            } else {
                "nd-bluetooth-disabled"
            }
        }
        "dark_mode" => {
            if s.dark {
                "nd-dark-mode"
            } else {
                "nd-light-mode"
            }
        }
        "night_light" => "nd-night-light",
        "focus" => {
            if s.dnd {
                "nd-notifications-disabled"
            } else {
                "nd-notifications"
            }
        }
        "screenshot" => "nd-screenshot",
        "screenrecord" => "nd-media-record",
        "volume" => s
            .volume
            .map_or("nd-audio-volume-high", crate::status::volume_icon),
        "brightness" => "nd-display-brightness",
        _ => "nd-media-playback-start",
    }
}

pub(crate) fn name_key(id: &str) -> &'static str {
    match id {
        "battery" => "widget.battery.name",
        "cpu_memory" => "widget.cpu-memory.name",
        "clipboard" => "widget.clipboard.name",
        "ethernet" => "cc.ethernet.name",
        "vpn" => "widget.vpn.name",
        "volume" => "cc.volume.name",
        "brightness" => "widget.brightness.name",
        "media" => "cc.media.name",
        "screenshot" => "widget.screenshot.name",
        "screenrecord" => "widget.screenrecord.name",
        "wifi" => "cc.wifi.name",
        "bt" => "widget.bluetooth.name",
        "dark_mode" => "widget.dark-mode.name",
        "night_light" => "widget.night-light.name",
        _ => "widget.focus.name",
    }
}

/// A capsule's title and subtitle, as the TS tiles word them.
fn texts(id: &str, s: &Status, look: &Look) -> (String, String) {
    use crate::status::Wifi;
    let t = |k: &'static str| look.text_of(&crate::menu::Label::Key(k));
    match id {
        "battery" => (
            t(name_key(id)),
            s.battery
                .map_or(String::new(), |b| format!("{:.0}%", b.fraction * 100.)),
        ),
        "clipboard" => (t(name_key(id)), format!("{}", s.aux.clips.len())),
        "cpu_memory" => (
            t(name_key(id)),
            s.aux
                .resources
                .map_or("—".into(), |(cpu, ram)| resource_values(cpu, ram)),
        ),
        "ethernet" => (
            t(name_key(id)),
            wired(s).map_or("—".into(), |d| {
                format!(
                    "{} · {}",
                    d["interface"].as_str().unwrap_or(""),
                    if d["state"] == 100 {
                        t("cc.ethernet.sub.connected")
                    } else if d["wiredEnabled"] != true {
                        t("cc.ethernet.sub.off")
                    } else {
                        t("cc.ethernet.sub.disconnected")
                    }
                )
            }),
        ),
        "vpn" => (
            t(name_key(id)),
            vpn_active(s)
                .next()
                .and_then(|a| a["uuid"].as_str())
                .and_then(|uuid| vpn_profiles(s).find(|p| p["uuid"] == uuid))
                .and_then(|p| p["name"].as_str())
                .map_or_else(|| t("settings.network.status.disconnected"), str::to_owned),
        ),
        "wifi" => (
            t("cc.wifi.name"),
            match s.wifi {
                Some(Wifi::Connected(_)) => s.wifi_name.clone(),
                Some(Wifi::Connecting) if !s.wifi_name.is_empty() => s.wifi_name.clone(),
                Some(Wifi::Connecting) => t("settings.network.ap.connecting"),
                Some(Wifi::Disconnected) => t("cc.wifi.sub.disconnected"),
                _ => t("cc.wifi.sub.off"),
            },
        ),
        "bt" => (
            t("widget.bluetooth.name"),
            if active(id, s) {
                t("widget.bluetooth.sub.active")
            } else {
                t("widget.bluetooth.sub.inactive")
            },
        ),
        "dark_mode" => (
            t("widget.dark-mode.name"),
            if s.dark {
                t("widget.dark-mode.sub.dark")
            } else {
                t("widget.dark-mode.sub.light")
            },
        ),
        "night_light" => (
            t("widget.night-light.name"),
            match s.night {
                Some(n) if n.enabled => format!("{}K", n.temperature),
                _ => t("widget.night-light.sub.off"),
            },
        ),
        "focus" => {
            if s.dnd {
                (t("cc.focus.title.on"), t("cc.focus.sub.on"))
            } else {
                (t("cc.focus.title.off"), String::new())
            }
        }
        "media" => (
            s.media
                .as_ref()
                .filter(|m| !m.title.is_empty())
                .map_or_else(|| t("cc.media.no-media"), |m| m.title.clone()),
            String::new(),
        ),
        other => (t(name_key(other)), String::new()),
    }
}

fn style(look: &Look, size: f32, weight: f32) -> TextStyle {
    sized(&look.base, size, weight)
}
fn sized(base: &TextStyle, size: f32, weight: f32) -> TextStyle {
    let mut s = base.clone();
    s.size = size;
    s.weight = weight;
    s
}

/// A text laid out; a weight its font has no face for falls back to the regular one
/// (the text backend refuses synthetic bold).
pub(crate) fn lay_out(
    look: &mut Look,
    text: &str,
    style: &TextStyle,
    max_width: f32,
) -> nk_text::Result<nk_text::Layout> {
    look.text.layout(text, style, max_width).or_else(|e| {
        if style.weight == 400. {
            return Err(e);
        }
        let mut regular = style.clone();
        regular.weight = 400.;
        look.text.layout(text, &regular, max_width)
    })
}

/// A capsule's text column in `b`: the title in bold over its subtitle, both centred on
/// the tile's middle. Without a subtitle the title may take two lines, when its longest
/// word fits the column (`makeCapsuleInner`); else one, cut.
fn resource_values(cpu: f64, ram: f64) -> String {
    crate::i18n::format(
        "shell.cc.resources",
        &[
            ("cpu", &format!("{:.0}", cpu * 100.)),
            ("ram", &format!("{:.0}", ram * 100.)),
        ],
    )
}
pub(super) fn battery_text(s: &Status, look: Option<&Look>) -> String {
    let key = match s.battery_state {
        1 | 5 => "widget.battery.state.charging",
        2 | 6 => "widget.battery.state.discharging",
        3 => "shell.cc.battery-empty",
        4 => "widget.battery.state.charged",
        _ => "cc.detail.unavailable",
    };
    let state = look.map_or_else(
        || crate::i18n::text(key),
        |l| l.text_of(&crate::menu::Label::Key(key)),
    );
    if let Some(seconds) = s.battery_time.filter(|seconds| *seconds > 0) {
        crate::i18n::format(
            "shell.cc.battery-time",
            &[
                ("state", &state),
                ("hours", &(seconds / 3600).to_string()),
                ("minutes", &format!("{:02}", seconds % 3600 / 60)),
            ],
        )
    } else {
        state
    }
}

/// A cover file as a picture: its format read from its bytes (Media1 caches them as
/// `.img`), at most 256 a side.
fn decode(path: &str) -> Result<(u16, u16, Vec<u8>), String> {
    let i = image::ImageReader::open(path)
        .map_err(|e| e.to_string())?
        .with_guessed_format()
        .map_err(|e| e.to_string())?
        .decode()
        .map_err(|e| e.to_string())?
        .thumbnail(256, 256)
        .to_rgba8();
    Ok((i.width() as u16, i.height() as u16, i.into_raw()))
}

fn inside(r: [f64; 4], (x, y): (f64, f64)) -> bool {
    x >= r[0] && x < r[0] + r[2] && y >= r[1] && y < r[1] + r[3]
}

fn centred(r: [f64; 4], size: f64) -> Rect {
    rect([
        r[0] + (r[2] - size) / 2.,
        r[1] + (r[3] - size) / 2.,
        size,
        size,
    ])
}

fn rect(r: [f64; 4]) -> Rect {
    Rect {
        x: r[0] as f32,
        y: r[1] as f32,
        width: r[2] as f32,
        height: r[3] as f32,
    }
}

/// The writes, on a thread of their own: a slider's drag is a burst, and only its latest
/// value of each kind is sent.
pub struct Writer {
    jobs: std::sync::mpsc::Sender<(u64, Act)>,
    pub replies: std::sync::mpsc::Receiver<(u64, Result<(), String>)>,
}

impl Writer {
    pub fn new(conn: zbus::blocking::Connection, waker: nk_wayland::Waker) -> Self {
        let (tx, rx) = std::sync::mpsc::channel::<(u64, Act)>();
        let (results, replies) = std::sync::mpsc::channel();
        let connecting = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let clipboard_busy = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let _ = std::thread::Builder::new()
            .name("cc-writes".into())
            .spawn(move || {
                while let Ok(first) = rx.recv() {
                    let mut batch = vec![first];
                    batch.extend(rx.try_iter());
                    let key = |act: &Act| match act {
                        Act::Volume(_) => Some("default-volume".to_owned()),
                        Act::Mute(_) => Some("default-mute".to_owned()),
                        Act::Brightness { device, epoch, .. } => {
                            Some(format!("brightness:{device}:{epoch}"))
                        }
                        Act::Detail(action) => action.coalescing_key(),
                        _ => None,
                    };
                    let last: HashMap<String, usize> = batch
                        .iter()
                        .enumerate()
                        .filter_map(|(i, (_, act))| key(act).map(|key| (key, i)))
                        .collect();
                    for (i, (version, act)) in batch.into_iter().enumerate() {
                        let stale = key(&act).is_some_and(|key| last.get(&key) != Some(&i));
                        if !stale {
                            // Bounded clipboard children still belong on a separate lane:
                            // a stalled decode must not hold layout or hardware writes.
                            if let Act::Detail(
                                action @ (detail::Action::ClipboardList
                                | detail::Action::Clipboard { .. }),
                            ) = &act
                            {
                                if clipboard_busy.swap(true, std::sync::atomic::Ordering::AcqRel) {
                                    let _ = results
                                        .send((version, Err("clipboard operation pending".into())));
                                    let _ = waker.wake();
                                    continue;
                                }
                                let (action, conn, busy, clip_results, clip_waker) = (
                                    action.clone(),
                                    conn.clone(),
                                    clipboard_busy.clone(),
                                    results.clone(),
                                    waker.clone(),
                                );
                                let failed = std::thread::Builder::new()
                                    .name("cc-clipboard".into())
                                    .spawn(move || {
                                        let result = detail::write(&conn, &action);
                                        busy.store(false, std::sync::atomic::Ordering::Release);
                                        let _ = clip_results.send((version, result));
                                        let _ = clip_waker.wake();
                                    });
                                if let Err(error) = failed {
                                    clipboard_busy
                                        .store(false, std::sync::atomic::Ordering::Release);
                                    let _ = results.send((version, Err(error.to_string())));
                                    let _ = waker.wake();
                                }
                            // Connecting may await a password; never block the reply/control lane.
                            } else if matches!(&act,Act::Detail(action) if action.connects()) {
                                if connecting.swap(true, std::sync::atomic::Ordering::AcqRel) {
                                    let _ = results
                                        .send((version, Err("network connection pending".into())));
                                    let _ = waker.wake();
                                    continue;
                                }
                                let connecting = connecting.clone();
                                let (results, waker) = (results.clone(), waker.clone());
                                let _ = std::thread::Builder::new()
                                    .name("cc-connect".into())
                                    .spawn(move || {
                                        let result = zbus::blocking::connection::Builder::session()
                                            .map_err(|e| e.to_string())
                                            .and_then(|builder| {
                                                builder
                                                    .method_timeout(std::time::Duration::from_secs(
                                                        180,
                                                    ))
                                                    .build()
                                                    .map_err(|e| e.to_string())
                                            })
                                            .and_then(|connection| write(&connection, &act));
                                        connecting
                                            .store(false, std::sync::atomic::Ordering::Release);
                                        let _ = results.send((version, result));
                                        let _ = waker.wake();
                                    });
                            } else {
                                let _ = results.send((version, write(&conn, &act)));
                                let _ = waker.wake();
                            }
                        }
                    }
                }
            });
        Self { jobs: tx, replies }
    }

    pub fn send(&self, version: u64, act: Act) {
        let _ = self.jobs.send((version, act));
    }
}

fn layout_write_error(raw: String) -> String {
    eprintln!("nidara-shell: Control Center layout write failed: {raw}");
    match raw.as_str() {
        "Control Center layout is read-only" => "cc.grid.write-read-only",
        "Control Center layout changed; retry the edit" => "cc.grid.write-changed",
        _ => "cc.grid.write-failed",
    }
    .into()
}

fn write(conn: &zbus::blocking::Connection, act: &Act) -> Result<(), String> {
    use zbus::zvariant::ObjectPath;
    const SESSION: &str = crate::status::SESSION;
    match act {
        Act::Layout(before, after) => {
            crate::prefs::write_cc(before, after).map_err(layout_write_error)
        }
        Act::OpenDetail(_) => Ok(()),
        Act::Detail(action) => detail::write(conn, action),
        Act::Dark(on) => crate::prefs::apply(
            conn,
            "appearance.darkMode",
            &crate::menu::PrefValue::Bool(*on),
        ),
        Act::Night(on) => crate::prefs::apply(
            conn,
            "nightlight.enabled",
            &crate::menu::PrefValue::Bool(*on),
        ),
        Act::Dnd(on) => crate::prefs::set_dnd(*on),
        Act::Bluetooth { adapter, powered } => {
            let adapter = ObjectPath::try_from(adapter.as_str()).map_err(|e| e.to_string())?;
            call(
                conn,
                "org.nidara.Bluetooth",
                "/org/nidara/Bluetooth",
                "org.nidara.Bluetooth1",
                "SetPowered",
                &(adapter, *powered),
            )
        }
        Act::Media(method) => call(
            conn,
            SESSION,
            crate::status::MEDIA_PATH,
            crate::status::MEDIA_IFACE,
            method,
            &(),
        ),
        Act::Volume(v) => call(
            conn,
            SESSION,
            "/org/nidara/Audio",
            "org.nidara.Audio1",
            "SetVolume",
            &(default_output(conn)?, v.clamp(0., 1.)),
        ),
        Act::Mute(on) => call(
            conn,
            SESSION,
            "/org/nidara/Audio",
            "org.nidara.Audio1",
            "SetMuted",
            &(default_output(conn)?, *on),
        ),
        Act::Brightness { device, epoch, raw } => call(
            conn,
            SESSION,
            "/org/nidara/DisplayBrightness",
            "org.nidara.DisplayBrightness1",
            "SetBrightness",
            &(device.as_str(), *epoch, *raw),
        ),
    }
}

/// The default output's node, or an error when there is none.
fn default_output(
    conn: &zbus::blocking::Connection,
) -> Result<zbus::zvariant::OwnedObjectPath, String> {
    let root = zbus::blocking::Proxy::new(
        conn,
        crate::status::SESSION,
        "/org/nidara/Audio",
        "org.nidara.Audio1",
    )
    .map_err(|e| e.to_string())?;
    let out: zbus::zvariant::OwnedObjectPath = root
        .get_property("DefaultOutput")
        .map_err(|e| e.to_string())?;
    if out.as_str() == "/" {
        return Err("no default output".into());
    }
    Ok(out)
}

fn call<B: serde::Serialize + zbus::zvariant::DynamicType>(
    conn: &zbus::blocking::Connection,
    dest: &str,
    path: &str,
    iface: &str,
    method: &str,
    body: &B,
) -> Result<(), String> {
    conn.call_method(Some(dest), path, Some(iface), method, body)
        .map(|_| ())
        .map_err(|e| e.to_string())
}

/// The grid's view, before it is laid out: the editor places the tiles' glass and scrolls it,
/// and the content goes with it, so nothing slides on its own.
pub fn grid_view() -> nk::shell::HostView {
    let mut v = nk::shell::HostView::new(REGIONS);
    v.state_mut().set_slides(false);
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The control centre with its grid on a host, its pointer routed as the bar routes it.
    struct Laid {
        m: Cc,
        host: nk::shell::Host,
        id: nk::shell::ViewId,
    }
    impl std::ops::Deref for Laid {
        type Target = Cc;
        fn deref(&self) -> &Cc {
            &self.m
        }
    }
    impl std::ops::DerefMut for Laid {
        fn deref_mut(&mut self) -> &mut Cc {
            &mut self.m
        }
    }
    impl Laid {
        fn new() -> Self {
            let mut host = nk::shell::Host::new();
            let id = host.add(grid_view(), nk::shell::Takes::Bounds);
            Self {
                m: Cc::new(),
                host,
                id,
            }
        }
        fn sync(&mut self) {
            self.host.show(self.id, self.m.view_shown());
            self.host.clip(self.id, self.m.view_clip());
        }
        fn motion(&mut self, p: (f64, f64), s: &Status) -> (bool, Option<Act>) {
            self.sync();
            let moved = self.host.motion(p);
            let (changed, act) = self.m.motion(self.host.view_mut(self.id), p, s);
            (moved || changed, act)
        }
        fn press(&mut self, p: (f64, f64), s: &Status) -> Option<Act> {
            self.sync();
            let editor = self.host.at(p) == Some(self.id) && self.m.editor_at(p);
            if !editor && let Some((_, a)) = self.host.press(p, std::time::Instant::now()) {
                return self.m.pressed(self.host.view_mut(self.id), a, s);
            }
            self.m.press(self.host.view_mut(self.id), p, s)
        }
        fn release(&mut self, s: &Status) -> (bool, Option<Act>) {
            if let Some((_, a)) = self.host.release(std::time::Instant::now()) {
                return (true, self.m.released(self.host.view_mut(self.id), a, s));
            }
            (false, None)
        }
        fn dragging(&self) -> bool {
            self.m.dragging(self.host.view(self.id))
        }
    }
    use crate::status::{Brightness, Night, Volume};

    fn status() -> Status {
        Status {
            volume: Some(Volume {
                level: 0.4,
                muted: false,
            }),
            night: Some(Night {
                enabled: false,
                temperature: 4000,
            }),
            ..Default::default()
        }
    }

    fn placed(cc: &Laid, id: &str) -> Placed {
        *cc.tiles.iter().find(|p| p.tile.id == id).unwrap()
    }

    #[test]
    fn layout_write_diagnostics_map_to_translatable_keys_not_raw_backend_text() {
        for (raw, key) in [
            (
                "Control Center layout is read-only",
                "cc.grid.write-read-only",
            ),
            (
                "Control Center layout changed; retry the edit",
                "cc.grid.write-changed",
            ),
            ("GSettings backend diagnostic", "cc.grid.write-failed"),
            ("no control-center schema", "cc.grid.write-failed"),
        ] {
            assert_eq!(layout_write_error(raw.into()), key);
        }
    }

    #[test]
    fn edit_detail_back_and_refocus_never_publish_two_focused_nodes() {
        let mut cc = Laid::new();
        let status = status();
        let stored = layout::Stored::default();
        let mut snapshot = nk_a11y::Snapshot::default();
        for step in 0..6 {
            match step {
                0 => {
                    cc.editor.toggle();
                    cc.m.focus(
                        cc.host.view_mut(cc.id),
                        Target::Edit(edit::Target::Tile("screenshot")),
                    );
                }
                1 => {
                    cc.m.back(cc.host.view_mut(cc.id));
                }
                2 => {
                    cc.m.open_detail(cc.host.view_mut(cc.id), "screenshot", &status, None);
                }
                3 => {
                    cc.m.back(cc.host.view_mut(cc.id));
                }
                4 => {
                    cc.m.focus(cc.host.view_mut(cc.id), Target::Edit(edit::Target::Toggle));
                }
                _ => {
                    cc.editor.toggle();
                    cc.m.focus(
                        cc.host.view_mut(cc.id),
                        Target::Edit(edit::Target::Tile("media")),
                    );
                }
            }
            cc.m.place(cc.host.view_mut(cc.id), 900., 36., &status, &stored, None);
            let Some(tree) = reader_tree(&mut cc, &status) else {
                return;
            };
            assert!(tree.nodes.len() > 4, "the tiles are in the tree: {tree:?}");
            snapshot.accept(tree).unwrap();
        }
    }

    #[test]
    fn semantic_ids_survive_hardware_arrival_and_a_slider_becoming_a_detail_button() {
        let mut cc = Laid::new();
        let mut status = status();
        let mut stored = layout::Stored::default();
        let mut snapshot = nk_a11y::Snapshot::default();
        for step in 0..3 {
            if step == 1 {
                status.bluetooth = Some(crate::status::Bluetooth {
                    adapter: "/adapter/1".into(),
                    powered: true,
                });
            }
            if step == 2 {
                stored.sizes.insert("volume".into(), "1x1".into());
            }
            cc.m.place(cc.host.view_mut(cc.id), 900., 36., &status, &stored, None);
            let Some(tree) = reader_tree(&mut cc, &status) else {
                return;
            };
            assert!(tree.nodes.len() > 4, "the tiles are in the tree: {tree:?}");
            snapshot.accept(tree).unwrap();
        }
    }

    #[test]
    fn a_cover_is_read_by_its_bytes_not_its_name() {
        let dir = std::env::temp_dir().join(format!("nk-cc-cover-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("cover.img");
        image::RgbaImage::from_pixel(512, 300, image::Rgba([255, 0, 0, 255]))
            .save_with_format(&path, image::ImageFormat::Png)
            .unwrap();
        let (w, h, px) = decode(path.to_str().unwrap()).unwrap();
        assert_eq!((w, h, &px[..4]), (256, 150, &[255, 0, 0, 255][..]));
        std::fs::write(&path, b"not a picture").unwrap();
        assert!(decode(path.to_str().unwrap()).is_err());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn the_panel_hangs_under_the_right_group_and_holds_the_grid() {
        let mut cc = Laid::new();
        cc.m.place(
            cc.host.view_mut(cc.id),
            1916.,
            36.,
            &status(),
            &Default::default(),
            None,
        );
        // Without Wi-Fi, Bluetooth and a backlight: four rows.
        assert_eq!(
            cc.panel,
            [1916. - 396., 44., 396., 4. * 96. - 20. + 32. + 48.]
        );
        let media = placed(&cc, "media");
        assert_eq!(media.rect, [1520. + 16., 60., 172., 172.]);
        assert_eq!(radius_of(&media), 38.);
        let volume = placed(&cc, "volume");
        // The 4×1 is the dock's shape, not a capsule.
        assert_eq!(radius_of(&volume), 24.);
        assert_eq!(volume.rect[2], 364.);
        let shot = placed(&cc, "screenshot");
        assert_eq!(radius_of(&shot), 38.);
    }

    /// The grid laid out as the bar lays it, with the exported tokens; None (skipped)
    /// without them.
    fn laid(s: &Status, stored: &layout::Stored) -> Option<(Laid, nk::Tokens)> {
        let mut cc = Laid::new();
        cc.m.place(cc.host.view_mut(cc.id), 1916., 36., s, stored, None);
        relaid(&mut cc, s).map(|t| (cc, t))
    }
    fn relaid(cc: &mut Laid, s: &Status) -> Option<nk::Tokens> {
        let tokens = crate::nc_view::exported_tokens()?;
        cc.host
            .view_mut(cc.id)
            .set_style(tokens.clone(), crate::nc_view::exported_types()?, false);
        let tree = grid_tree(&cc.tiles, s, None, &TextStyle::default(), &tokens.tile());
        let mut text =
            nk_text::ParleyBackend::new(Arc::new(nk_text::FontSet::discover_required().unwrap()))
                .unwrap();
        cc.m.lay_tree(cc.host.view_mut(cc.id), &tree, &mut text);
        Some(tokens)
    }
    /// The panel as the bar tells a reader: the kit's nodes for the tiles on the grid, the
    /// hand-made ones of a detail or edit mode. None without exported tokens.
    fn reader_tree(cc: &mut Laid, s: &Status) -> Option<nk_a11y::Tree> {
        use nk_a11y::{Node, Role, Tree};
        let mut root = Node::new(1, Role::Panel, "Control Center");
        let mut nodes = std::collections::BTreeMap::new();
        if cc.m.grid_reader() {
            let seen = cc.m.seen(s).into_owned();
            relaid(cc, &seen)?;
            let mut tiles = cc
                .host
                .view_mut(cc.id)
                .semantics(Node::new(GRID_IDS - 1, Role::Panel, ""), GRID_IDS);
            if let Some(grid) = tiles.nodes.remove(&tiles.root) {
                root.children.extend(grid.children);
            }
            nodes.extend(tiles.nodes);
        }
        for (node, _) in cc.m.nodes(cc.host.view(cc.id), 100, s, None) {
            root.children.push(node.id);
            nodes.insert(node.id, node);
        }
        nodes.insert(1, root);
        Some(Tree { root: 1, nodes })
    }
    fn centre(r: [f64; 4]) -> (f64, f64) {
        (r[0] + r[2] / 2., r[1] + r[3] / 2.)
    }
    fn rect_of(cc: &Laid, t: Target) -> [f64; 4] {
        cc.host
            .view(cc.id)
            .state()
            .rect(&key_of(t).unwrap())
            .unwrap()
    }
    /// A press and its release where it went down: what either asked.
    fn click(cc: &mut Laid, p: (f64, f64), s: &Status) -> Option<Act> {
        let pressed = cc.press(p, s);
        cc.release(s).1.or(pressed)
    }

    #[test]
    fn a_toggle_tile_shows_what_was_asked_and_never_repeats_it_on_a_stale_snapshot() {
        let s = status();
        let Some((mut cc, _)) = laid(&s, &Default::default()) else {
            return;
        };
        let badge = rect_of(&cc, Target::Badge("night_light"));
        // What the kit tells a reader of the badge, laid out as the tile shows it.
        let checked = |cc: &mut Laid, s: &Status| {
            let seen = cc.m.seen(s).into_owned();
            relaid(cc, &seen)?;
            let tree = cc.host.view_mut(cc.id).semantics(
                nk_a11y::Node::new(GRID_IDS - 1, nk_a11y::Role::Panel, ""),
                GRID_IDS,
            );
            let key = key_of(Target::Badge("night_light"))?;
            let view = cc.host.view(cc.id);
            tree.nodes
                .values()
                .find(|n| view.key_of(n.id) == Some(&key))
                .map(|n| n.states.checked)
        };
        assert_eq!(checked(&mut cc, &s), Some(false));
        assert_eq!(click(&mut cc, centre(badge), &s), Some(Act::Night(true)));
        // The service has not answered: the tile shows on, and the next click turns it off
        // rather than asking for on a second time.
        assert_eq!(checked(&mut cc, &s), Some(true));
        assert_eq!(click(&mut cc, centre(badge), &s), Some(Act::Night(false)));
        assert_eq!(checked(&mut cc, &s), Some(false));
        assert_eq!(click(&mut cc, centre(badge), &s), Some(Act::Night(true)));
        // The service says on: what it says is shown from then on, also when it changes.
        let mut on = s.clone();
        on.night.as_mut().unwrap().enabled = true;
        cc.settle(&on, std::time::Instant::now());
        assert!(cc.wanted.is_empty());
        assert_eq!(checked(&mut cc, &s), Some(false));
        // No answer in time: the tile goes back to what the service says.
        assert_eq!(click(&mut cc, centre(badge), &s), Some(Act::Night(true)));
        assert!(!cc.pending_due());
        cc.settle(&s, std::time::Instant::now() + detail::PENDING);
        assert_eq!(checked(&mut cc, &s), Some(false));
        // A failed write forgets what was asked.
        assert_eq!(click(&mut cc, centre(badge), &s), Some(Act::Night(true)));
        cc.write_failed();
        assert_eq!(checked(&mut cc, &s), Some(false));
    }

    #[test]
    fn a_reader_drives_the_tiles_through_the_kits_own_nodes() {
        let s = status();
        let Some((mut cc, _)) = laid(&s, &Default::default()) else {
            return;
        };
        let tree = reader_tree(&mut cc, &s).expect("laid");
        let id_of = |cc: &Laid, t: Target| {
            let key = key_of(t).unwrap();
            let view = cc.host.view(cc.id);
            tree.nodes
                .keys()
                .copied()
                .find(|&id| view.key_of(id) == Some(&key))
                .unwrap_or_else(|| panic!("{t:?} has no node"))
        };
        let badge = id_of(&cc, Target::Badge("night_light"));
        let volume = id_of(&cc, Target::Slider("volume"));
        let node = &tree.nodes[&badge];
        assert_eq!(node.role, nk_a11y::Role::ToggleButton);
        assert!(!node.name.is_empty(), "the badge has a name");
        assert_eq!(tree.nodes[&volume].role, nk_a11y::Role::Slider);
        let ask = |cc: &mut Laid, request| {
            let (_, answer) = cc.host.answer(request)?;
            cc.m.reader(cc.host.view_mut(cc.id), answer, &s)
        };
        assert_eq!(
            ask(&mut cc, nk_a11y::Request::Activate(badge)),
            Some(Act::Night(true))
        );
        match ask(&mut cc, nk_a11y::Request::SetValue(volume, 70.)) {
            Some(Act::Volume(v)) => assert!((v - 0.7).abs() < 1e-9, "{v}"),
            other => panic!("the slider asked for {other:?}"),
        }
    }

    #[test]
    fn a_slider_tells_a_reader_what_it_was_set_to_before_its_service_answers() {
        let s = status();
        let Some((mut cc, _)) = laid(&s, &Default::default()) else {
            return;
        };
        let value = |cc: &mut Laid, s: &Status| {
            let tree = reader_tree(cc, s)?;
            let key = key_of(Target::Slider("volume"))?;
            let view = cc.host.view(cc.id);
            tree.nodes
                .values()
                .find(|n| view.key_of(n.id) == Some(&key))
                .and_then(|n| n.value.as_ref().map(|v| v.current))
        };
        let id = {
            let tree = reader_tree(&mut cc, &s).expect("laid");
            let key = key_of(Target::Slider("volume")).unwrap();
            let view = cc.host.view(cc.id);
            *tree
                .nodes
                .keys()
                .find(|&&id| view.key_of(id) == Some(&key))
                .unwrap()
        };
        let before = value(&mut cc, &s).unwrap();
        let set = |cc: &mut Laid, v: f64| {
            let (_, answer) = cc.host.answer(nk_a11y::Request::SetValue(id, v))?;
            cc.m.reader(cc.host.view_mut(cc.id), answer, &s)
        };
        assert!(matches!(set(&mut cc, 70.), Some(Act::Volume(_))));
        // The service has not answered: the slider says 70, not what it said before.
        assert_eq!(value(&mut cc, &s), Some(70.));
        assert_ne!(before, 70.);
        // The service says 70: nothing is held any more.
        let mut at = s.clone();
        at.volume.as_mut().unwrap().level = 0.7;
        cc.m.settle(&at, std::time::Instant::now());
        assert!(cc.m.held.is_empty());
        // No answer in time: the slider goes back to what the service says.
        assert!(matches!(set(&mut cc, 30.), Some(Act::Volume(_))));
        assert_eq!(value(&mut cc, &s), Some(30.));
        cc.m.settle(&s, std::time::Instant::now() + detail::PENDING);
        assert_eq!(value(&mut cc, &s), Some(before));
    }

    #[test]
    fn a_gauge_tile_is_one_named_group_for_a_reader() {
        let s = status();
        let mut stored = layout::Stored::default();
        stored.placement.insert("cpu_memory".into(), (false, true));
        let Some((mut cc, _)) = laid(&s, &stored) else {
            return;
        };
        let tree = reader_tree(&mut cc, &s).expect("laid");
        let gauge = tree
            .nodes
            .values()
            .find(|n| n.name == "cpu_memory")
            .expect("the CPU and memory tile is heard by its title");
        assert_eq!(gauge.role, nk_a11y::Role::Grouping);
    }

    #[test]
    fn every_toggle_tile_wears_what_it_asked_for() {
        let mut s = status();
        s.bluetooth = Some(crate::status::Bluetooth {
            adapter: "/org/bluez/hci0".into(),
            powered: true,
        });
        s.details.network = Some(Arc::new(serde_json::json!({
            "_serviceOwner": ":1.5",
            "devices": [{"kind": 1, "state": 100, "path": "/d/2", "wiredEnabled": true}],
        })));
        for id in ["dark_mode", "focus", "night_light", "bt", "ethernet"] {
            let act = act_of(Target::Tile(id), &s).unwrap();
            let (asked, on) = asks(&act).unwrap();
            assert_eq!((asked, on), (id, !active(id, &s)), "{act:?}");
            let mut worn = s.clone();
            wear(&mut worn, id, on);
            assert_eq!(active(id, &worn), on, "{id}");
            // Turned back, from what it now shows.
            assert_eq!(
                asks(&act_of(Target::Tile(id), &worn).unwrap()),
                Some((id, !on))
            );
        }
    }

    #[test]
    fn the_cc_grid_and_corner_are_the_kit_tiles() {
        let Some((_, tokens)) = laid(&status(), &Default::default()) else {
            return;
        };
        let t = &tokens.tile();
        assert_eq!((layout::UNIT, layout::GAP), (t.cell, t.gap));
        assert_eq!(SQUARE_RADIUS, t.corner_square);
        assert_eq!((TEXT, SMALL, BOLD), (t.title, t.small, t.title_weight));
    }

    #[test]
    fn clicks_land_on_what_acts() {
        let mut s = status();
        let Some((mut cc, tokens)) = laid(&s, &Default::default()) else {
            return;
        };
        let t = &tokens.tile();
        // Appearance at 2×1: the whole capsule.
        let dark = placed(&cc, "dark_mode");
        assert_eq!(click(&mut cc, centre(dark.rect), &s), Some(Act::Dark(true)));
        // Night Light at 2×1: only its badge; the body is its detail's (B2.2).
        let night = placed(&cc, "night_light");
        let badge = rect_of(&cc, Target::Badge("night_light"));
        assert_eq!(
            badge,
            [
                night.rect[0] + t.pad + t.badge_inset,
                night.rect[1] + (night.rect[3] - t.badge) / 2.,
                t.badge,
                t.badge
            ]
        );
        assert_eq!(click(&mut cc, centre(badge), &s), Some(Act::Night(true)));
        assert_eq!(
            click(&mut cc, centre(night.rect), &s),
            Some(Act::OpenDetail("night_light"))
        );
        // A screenshot at 1×1 is a real detail entry.
        let shot = placed(&cc, "screenshot").rect;
        assert_eq!(
            click(&mut cc, centre(shot), &s),
            Some(Act::OpenDetail("screenshot"))
        );
        // A press that leaves its button before it is released does nothing.
        assert_eq!(cc.press(centre(shot), &s), None);
        cc.motion((shot[0] - 30., shot[1] - 30.), &s);
        assert_eq!(cc.release(&s).1, None);
        // The volume's track: the value under the pointer, held while dragged.
        let t = rect_of(&cc, Target::Slider("volume"));
        let v = placed(&cc, "volume").rect;
        assert!(t[0] > v[0] + 40. && t[0] + t[2] < v[0] + v[2] - 80.);
        assert_eq!(
            cc.press((t[0] + t[2] - 1., t[1] + t[3] / 2.), &s),
            Some(Act::Volume(1.))
        );
        assert!(cc.dragging());
        let (_, act) = cc.motion((t[0] - 50., t[1]), &s);
        assert_eq!(act, Some(Act::Volume(0.)));
        assert_eq!(cc.m.shown(cc.host.view(cc.id), "volume", &s), 0.);
        assert!(cc.release(&s).0);
        assert!(!cc.dragging());
        // Released, it shows where it was let go until the service's value is laid out.
        assert_eq!(cc.m.shown(cc.host.view(cc.id), "volume", &s), 0.);
        relaid(&mut cc, &s);
        assert_eq!(cc.m.shown(cc.host.view(cc.id), "volume", &s), 0.4);
        // Brightness: the device's raw range.
        s.brightness = Some(Brightness {
            device: "panel".into(),
            epoch: 3,
            min: 0,
            max: 400,
            current: 100,
        });
        cc.m.place(
            cc.host.view_mut(cc.id),
            1916.,
            36.,
            &s,
            &Default::default(),
            None,
        );
        relaid(&mut cc, &s);
        let t = rect_of(&cc, Target::Slider("brightness"));
        assert_eq!(
            cc.press((t[0] + t[2] - 1., t[1] + t[3] / 2.), &s),
            Some(Act::Brightness {
                device: "panel".into(),
                epoch: 3,
                raw: 400
            })
        );
    }

    #[test]
    fn the_keyboard_walks_the_readers_order_and_moves_a_slider_by_its_step() {
        let s = status();
        let Some((mut cc, _)) = laid(&s, &Default::default()) else {
            return;
        };
        let key = |sym: u32| nk_wayland::Key {
            serial: None,
            sym,
            text: String::new(),
            shift: false,
            ctrl: false,
            alt: false,
        };
        let order: Vec<_> =
            cc.m.nodes(cc.host.view(cc.id), 0, &s, None)
                .into_iter()
                .filter(|(n, _)| !n.actions.is_empty())
                .map(|(_, t)| t)
                .collect();
        for t in &order {
            cc.m.key(cc.host.view_mut(cc.id), &key(0xff09), &s);
            assert_eq!(
                cc.editor
                    .focus()
                    .map(Target::Edit)
                    .or_else(|| cc.m.focused(cc.host.view(cc.id))),
                Some(*t)
            );
            let focused: Vec<_> =
                cc.m.nodes(cc.host.view(cc.id), 0, &s, None)
                    .into_iter()
                    .filter(|(n, _)| n.states.focused)
                    .map(|(_, t)| t)
                    .collect();
            if !matches!(t, Target::Edit(_)) {
                assert_eq!(focused, vec![*t]);
            }
        }
        // Focus on the volume: the arrows move it by its step from what the service says.
        cc.m.focus(cc.host.view_mut(cc.id), Target::Slider("volume"));
        assert_eq!(
            cc.m.key(cc.host.view_mut(cc.id), &key(0xff53), &s),
            Some(Act::Volume(0.45))
        );
        // Enter on a toggle toggles it.
        cc.m.focus(cc.host.view_mut(cc.id), Target::Tile("dark_mode"));
        assert_eq!(
            cc.m.key(cc.host.view_mut(cc.id), &key(0xff0d), &s),
            Some(Act::Dark(true))
        );
    }

    #[test]
    fn back_from_a_detail_focuses_the_tile_that_opened_it() {
        let s = status();
        let Some((mut cc, _)) = laid(&s, &Default::default()) else {
            return;
        };
        // The pointer pressed Back: the tile has the focus, without its ring.
        cc.m.open_detail(cc.host.view_mut(cc.id), "screenshot", &s, None);
        assert!(cc.m.back(cc.host.view_mut(cc.id)));
        cc.m.place(
            cc.host.view_mut(cc.id),
            1916.,
            36.,
            &s,
            &Default::default(),
            None,
        );
        relaid(&mut cc, &s);
        assert_eq!(
            cc.m.focused(cc.host.view(cc.id)),
            Some(Target::OpenDetail("screenshot"))
        );
        assert!(!cc.host.view(cc.id).state().focus_visible());
        // Escape: with it.
        cc.m.open_detail(cc.host.view_mut(cc.id), "screenshot", &s, None);
        assert!(cc.m.back_by(cc.host.view_mut(cc.id), true));
        cc.m.place(
            cc.host.view_mut(cc.id),
            1916.,
            36.,
            &s,
            &Default::default(),
            None,
        );
        relaid(&mut cc, &s);
        assert_eq!(
            cc.m.focused(cc.host.view(cc.id)),
            Some(Target::OpenDetail("screenshot"))
        );
        assert!(cc.host.view(cc.id).state().focus_visible());
    }

    #[test]
    fn what_is_on_is_white_and_the_hover_is_one_wash() {
        let mut s = status();
        s.dnd = true;
        let mut stored = layout::Stored::default();
        stored.positions.insert("focus".into(), (0, 0));
        stored.sizes.insert("focus".into(), "1x1".into());
        stored.positions.insert("dark_mode".into(), (1, 0));
        stored.sizes.insert("dark_mode".into(), "2x1".into());
        let Some((mut cc, tokens)) = laid(&s, &stored) else {
            return;
        };
        let t = &tokens.tile();
        let washes = |cc: &mut Laid| {
            cc.host.view_mut(cc.id).declare();
            cc.m.states(cc.host.view(cc.id), &s)
        };
        let at = |w: &[StateRegion], r: [f64; 4]| {
            w.iter()
                .filter(|x| [x.bounds.x, x.bounds.y, x.bounds.width, x.bounds.height] == r)
                .map(|x| x.wash)
                .collect::<Vec<_>>()
        };
        let w = washes(&mut cc);
        // A 1×1 that is on: its whole tile white.
        let focus = placed(&cc, "focus");
        assert_eq!(at(&w, focus.rect), vec![[1., 1., 1., 1.]]);
        // Appearance (light) at 2×1: its badge at rest in the surface, its tile clear.
        let dark = placed(&cc, "dark_mode");
        assert!(at(&w, dark.rect).iter().all(|x| x[3] == 0.));
        let badge = [
            dark.rect[0] + t.pad + t.badge_inset,
            dark.rect[1] + (dark.rect[3] - t.badge) / 2.,
            t.badge,
            t.badge,
        ];
        let rest = at(&w, badge);
        assert_eq!(rest.len(), 1);
        assert!((rest[0][3] - SURFACE).abs() < 0.005);
        // Hovered: the one hover wash over the tile, nothing else lit.
        cc.motion((dark.rect[0] + 100., dark.rect[1] + 30.), &s);
        let w = washes(&mut cc);
        assert_eq!(at(&w, dark.rect), vec![tokens.washes.hover]);
        assert_eq!(
            w.iter().filter(|x| x.wash == tokens.washes.hover).count(),
            1
        );
    }

    #[test]
    fn a_tile_past_the_viewport_takes_no_hover_and_no_press() {
        let s = status();
        let Some((mut cc, tokens)) = laid(&s, &Default::default()) else {
            return;
        };
        // An output short enough that the last row lies past the viewport.
        cc.detail_height = 300.;
        cc.m.place(
            cc.host.view_mut(cc.id),
            1916.,
            36.,
            &s,
            &Default::default(),
            None,
        );
        relaid(&mut cc, &s);
        let v = cc.editor.viewport;
        let bottom = v[1] + v[3];
        let hidden = cc
            .tiles
            .iter()
            .find(|p| p.rect[1] + p.rect[3] > bottom + 10.)
            .copied()
            .expect("a row past the viewport");
        let p = (
            hidden.rect[0] + hidden.rect[2] / 2.,
            bottom.max(hidden.rect[1]) + 5.,
        );
        cc.motion(p, &s);
        cc.host.view_mut(cc.id).declare();
        assert!(
            cc.m.states(cc.host.view(cc.id), &s)
                .iter()
                .all(|x| x.wash != tokens.washes.hover)
        );
        assert_eq!(click(&mut cc, p, &s), None);
    }
}
