// SPDX-License-Identifier: GPL-3.0-or-later
//! The shell's part of the desktops' overview (#1105). Hyalo zooms the desktop out and draws
//! every window, the wallpaper and each desktop's miniature (hyalo/compositor/src/wm/
//! overview.rs), keeps the keys and carries the windows; it says what it shows
//! (`Event::Overview`). The bar draws what is written round them:
//!
//! - the strip: the bar's middle capsule grown into a row of the desktops, the kit's
//!   `DesktopChooser`. It tells Hyalo where each miniature goes before it is ever opened
//!   (`Request::OverviewStrip`), so the zoom never waits for the bar;
//! - each window's title and icon, on its bottom edge, and the button that closes the one
//!   pointed at;
//! - under the reduced desktop, how it places its windows, and the list that changes it: the
//!   kit's floating `DropDown`. Hyalo leaves room for it (`OverviewStrip`'s `under`).
use crate::barmodel as m;
use crate::hyalo::Workspace;
use crate::popup::Look;
use nidara_hyalo_ipc::{Overview, Request, WorkspaceMode};
use nk::prelude::*;
use nk_render::{Canvas, Raster};
use nk_wayland::Pane;
use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Its views' state regions, clear of the other panels'.
pub const STRIP_REGIONS: u32 = 600_000;
pub const TITLES_REGIONS: u32 = 610_000;
pub const CLOSE_REGIONS: u32 = 620_000;
pub const MODE_REGIONS: u32 = 630_000;
/// Their roots for a reader; their controls take the ids after each.
pub const STRIP: nk_a11y::NodeId = 1 << 52;
pub const TITLES: nk_a11y::NodeId = 1 << 53;
pub const MODE: nk_a11y::NodeId = 3 << 52;
/// The rows of its list.
pub const MODE_LIST: nk_a11y::NodeId = MODE + (1 << 20);
/// Hyalo moves the miniatures by the same two, so they lie on the glass all the way.
const DURATION: Duration = Duration::from_millis(nidara_hyalo_ipc::OVERVIEW_MS);
const CURVE: nk::Bezier = nk::Bezier(nidara_hyalo_ipc::OVERVIEW_STRIP_CURVE);
/// How far in the strip's names and marks start to show. They are laid out where they rest, so
/// any sooner they are seen away from the miniatures, which are still on their way.
const CONTENT_FROM: f64 = 0.9;
/// How far in the bar's side groups are gone.
const GROUP_GONE: f64 = 0.6;
const TITLE_H: f64 = 32.;
const ICON: f64 = 20.;
/// A window's title never comes closer to its sides than this.
const TITLE_MARGIN: f64 = 12.;
/// The least room a title is written in: under it, only the icon.
const NAMED: f64 = 96.;
const CLOSE: f64 = 32.;
const CHOOSER: &str = "overview/desktops";
const GO: &str = "overview/go";
const FOCUS: &str = "overview/focus/";
const CLOSE_WINDOW: &str = "overview/close/";
const SET_MODE: &str = "overview/mode";
/// The modes a desktop has, in the list's order: each with its name and its glyph.
const MODES: [(WorkspaceMode, &str, &str); 2] = [
    (
        WorkspaceMode::Floating,
        "workspace.mode.floating",
        "nd-window-floating",
    ),
    (
        WorkspaceMode::Tiling,
        "workspace.mode.tiling",
        "nd-window-tiling",
    ),
];

/// What Hyalo shows, and what the shell knows of its windows.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Open {
    pub told: Overview,
    pub windows: Vec<Titled>,
}

/// A window of the overview: its title, or its app's name, and its app for the icon.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Titled {
    pub id: u64,
    pub title: String,
    pub app: Option<String>,
}

/// What an activation asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Act {
    /// To this desktop, the overview closed.
    Go(i32),
    Focus(u64),
    Close(u64),
    /// This desktop places its windows so; the overview stays.
    Mode(i32, WorkspaceMode),
}

/// The output's desktops as Hyalo lays them (`wm::overview::desktops`), before it says so.
pub fn desktops(workspaces: &[Workspace], output: &str) -> Vec<i32> {
    let numbered = |w: &&Workspace| !w.special && w.id > m::WORKSPACES;
    let more: Vec<i32> = workspaces.iter().filter(numbered).map(|w| w.id).collect();
    let mut row: Vec<i32> = (1..=m::WORKSPACES).chain(more).collect();
    row.sort_unstable();
    row.dedup();
    row.retain(|id| {
        workspaces
            .iter()
            .find(|w| w.id == *id)
            .is_none_or(|w| w.output.is_empty() || w.output == output)
    });
    row
}

const TITLES_FADE: nk::TransitionStyle = nk::TransitionStyle {
    scale_from: 1.,
    duration_in: Duration::from_millis(140),
    duration_out: Duration::from_millis(80),
};

/// The bar's middle: the capsule, the strip, or on its way between them.
pub struct Panel {
    shown: Option<Arc<Open>>,
    open: bool,
    /// Where the motion started, 0 the capsule and 1 the strip, before its curve.
    from: f64,
    start: Option<Instant>,
    moved: bool,
    desktops: Vec<i32>,
    /// The strip's corner, and the capsule it grows from.
    corner: f64,
    capsule: [f64; 4],
    appearance: Option<nk_platform::portal::Appearance>,
    glyphs: Option<nk::Glyphs>,
    pictures: HashMap<String, Arc<Raster>>,
    /// Some icon is still being read.
    pub waiting: bool,
    /// The titles coming and going with the zoom at rest.
    pub titles: nk::Transition,
    told: Option<Request>,
}

impl Default for Panel {
    fn default() -> Self {
        Self {
            shown: None,
            open: false,
            from: 0.,
            start: None,
            moved: false,
            desktops: vec![],
            corner: 0.,
            capsule: [0.; 4],
            appearance: None,
            glyphs: None,
            pictures: HashMap::new(),
            waiting: false,
            titles: nk::Transition::new(TITLES_FADE, false),
            told: None,
        }
    }
}

impl Panel {
    /// What Hyalo says now, and when it last opened or closed it. True when it changed.
    pub fn follow(&mut self, now: Option<&Arc<Open>>, turned: Instant, reduced: bool) -> bool {
        let at = Instant::now();
        let settled = now.is_some_and(|o| o.told.settled);
        if self.open == now.is_some() && (now.is_none() || self.shown.as_ref() == now) {
            return false;
        }
        if self.open != now.is_some() {
            self.from = self.linear(turned);
            self.open = now.is_some();
            self.start = (!reduced).then_some(turned);
        }
        self.moved = true;
        if let Some(open) = now {
            let desktop = |o: &Arc<Open>| o.told.desktop;
            if self.shown.as_ref().map(desktop) != Some(desktop(open)) {
                // The titles of the desktop left would lie over the windows of the one coming.
                self.titles = nk::Transition::new(TITLES_FADE, false);
            }
            self.shown = Some(open.clone());
        }
        self.titles.set(settled, at, reduced);
        true
    }

    pub fn is_open(&self) -> bool {
        self.open
    }

    /// Open and at rest: the titles are where their windows are.
    pub fn settled(&self) -> bool {
        self.open && self.shown.as_ref().is_some_and(|o| o.told.settled)
    }

    /// The share of the time gone, 0..1, toward the strip or back. Turned half-way, it goes
    /// back from there in the time it took to get there, as Hyalo's does.
    fn linear(&self, now: Instant) -> f64 {
        let to = if self.open { 1. } else { 0. };
        let Some(start) = self.start else { return to };
        let gone = now.saturating_duration_since(start).as_secs_f64() / DURATION.as_secs_f64();
        if self.open {
            (self.from + gone).min(1.)
        } else {
            (self.from - gone).max(0.)
        }
    }

    /// How far the capsule is from being the strip, 0..1.
    pub fn progress(&self, now: Instant) -> f64 {
        match self.linear(now) {
            x if x <= 0. => 0.,
            x if x >= 1. => 1.,
            x => CURVE.at(x),
        }
    }

    /// Something of it is to be drawn, so the capsule's dots are not.
    pub fn visible(&self, now: Instant) -> bool {
        self.open || self.progress(now) > 0.
    }

    pub fn moving(&self, now: Instant) -> bool {
        self.start
            .is_some_and(|s| now.saturating_duration_since(s) < DURATION)
            || self.titles.moving(now)
    }

    /// True once after each motion ends: laid out again at rest.
    pub fn landed(&mut self, now: Instant) -> bool {
        !self.moving(now) && std::mem::take(&mut self.moved)
    }

    /// How shown the strip's content is.
    pub fn content(&self, now: Instant) -> nk::TransitionState {
        let p = self.progress(now);
        nk::TransitionState {
            content: ((p - CONTENT_FROM) / (1. - CONTENT_FROM)).clamp(0., 1.),
            ..nk::TransitionState::SHOWN
        }
    }

    /// The glass of the bar's middle now: the capsule grown this far into the strip.
    pub fn pane(&self, strip: [f64; 4], now: Instant) -> Pane {
        let p = self.progress(now);
        let r: [f64; 4] =
            std::array::from_fn(|i| self.capsule[i] + (strip[i] - self.capsule[i]) * p);
        let pill = self.capsule[3] / 2.;
        Pane {
            x: r[0],
            y: r[1],
            width: r[2],
            height: r[3],
            radius: pill + (self.corner - pill) * p,
            exponent: 2.,
            pointer: None,
        }
    }

    /// How shown the bar's side groups are: they speak of the desktop as it is, and on a narrow
    /// output the strip lies over them.
    pub fn groups(&self, now: Instant) -> f64 {
        (1. - self.progress(now) / GROUP_GONE).max(0.)
    }

    fn style(&mut self, views: [&mut nk::shell::HostView; 4], look: &Look) {
        if self.appearance.as_ref() == Some(&look.appearance) {
            return;
        }
        self.appearance = Some(look.appearance.clone());
        for view in views {
            let types = nk::TypeScale::load(&look.exports, &look.appearance);
            let tokens = crate::nc_view::tokens(&look.exports, &look.appearance);
            match (tokens, types) {
                (Ok(t), Ok(ty)) => view.set_style(t, ty, look.appearance.reduced_motion),
                (Err(e), _) | (_, Err(e)) => {
                    eprintln!("nidara-shell: the overview has no style: {e}");
                    view.clear_style();
                }
            }
        }
    }

    /// Lays the strip under the bar's top edge, and the titles over their windows; asks Hyalo
    /// for the miniatures' places when they changed. `views` are the strip's, the titles',
    /// the close button's and the mode's.
    #[allow(clippy::too_many_arguments)]
    pub fn lay(
        &mut self,
        views: [&mut nk::shell::HostView; 4],
        look: &mut Look,
        workspaces: &[Workspace],
        output: (&str, (f64, f64)),
        capsule: [f64; 4],
        dots: &[m::Dot],
        scale: f64,
    ) -> Option<Request> {
        let [strip, titles, close, mode_view] = views;
        self.style(
            [&mut *strip, &mut *titles, &mut *close, &mut *mode_view],
            look,
        );
        self.capsule = capsule;
        self.corner = look.window.tokens.dropdown.menu.radius;
        let (name, size) = output;
        let shown = self
            .shown
            .clone()
            .filter(|_| self.open || self.start.is_some());
        self.desktops = match &shown {
            Some(open) => open.told.desktops.iter().map(|d| d.id).collect(),
            None => desktops(workspaces, name),
        };
        let active = workspaces
            .iter()
            .find(|w| w.active && !w.special && w.output == name)
            .map(|w| w.id);
        let current = shown.as_ref().map(|o| o.told.desktop).or(active);
        let at = |id: Option<i32>| self.desktops.iter().position(|d| Some(*d) == id);
        let tokens = strip.tokens()?;
        let padding = tokens.spacing.px(nk::Space::S2);
        let room = size.0 - 2. * m::MARGIN;
        let picture = nk::shell::DesktopChooser::picture_size(
            tokens,
            self.desktops.len(),
            size,
            room - 2. * padding,
        );
        let corner = nk::shell::prelude::LibraryTokens::chooser(tokens).placeholder_radius;
        let chooser = nk::shell::DesktopChooser::new(
            CHOOSER,
            crate::i18n::text("shell.bar.desktops"),
            GO,
            self.desktops
                .iter()
                .map(|d| entry(*d, mode(*d, shown.as_deref(), workspaces)))
                .collect(),
            at(current).unwrap_or(usize::MAX),
            picture,
        )
        .target(
            // Let go on the desktop on show, it stays where it was.
            at(shown
                .as_ref()
                .and_then(|o| o.told.over.filter(|d| *d != o.told.desktop))),
        );
        let tree: nk::Node = nk::Frame::new(
            "overview/strip",
            nk::Corner::Fixed(self.corner.round() as u32),
            nk::Row::new("overview/strip/content", vec![chooser.into()])
                .padding(nk::Padding::all(nk::Space::S2)),
        )
        .glass()
        .into();
        let middle = (size.0 / 2., m::TOP);
        let sides = (m::MARGIN, size.0 - m::MARGIN);
        strip.show_under(&tree, middle, sides, scale, &mut look.text);
        self.lay_titles(titles, close, look, size, scale);
        self.lay_mode(mode_view, look, sides, scale);
        let gap = mode_gap(strip)?;
        let under = strip.tokens()?.dropdown.floating.height() + gap;
        self.places(strip, name, dots, corner, under)
    }

    /// What Hyalo is told, when it is not what it was told last.
    fn places(
        &mut self,
        strip: &nk::shell::HostView,
        output: &str,
        dots: &[m::Dot],
        corner: f64,
        under: f64,
    ) -> Option<Request> {
        let dots = m::dot_rects(self.capsule, dots);
        let c = self.capsule;
        let middle = [c[0] + c[2] / 2., c[1] + c[3] / 2., 1., 1.];
        let mut slots = BTreeMap::new();
        for (n, desktop) in self.desktops.iter().enumerate() {
            let key = nk::shell::DesktopChooser::picture_key(CHOOSER, n);
            let to = strip.state().rect(&key)?;
            let dot = usize::try_from(desktop - 1).ok().and_then(|n| dots.get(n));
            slots.insert(desktop.to_string(), [*dot.unwrap_or(&middle), to]);
        }
        let request = Request::OverviewStrip {
            output: output.into(),
            namespace: crate::bar::NAMESPACE.into(),
            panel: strip.bounds(),
            under,
            corner,
            slots,
        };
        if self.told.as_ref() == Some(&request) {
            return None;
        }
        self.told = Some(request.clone());
        Some(request)
    }

    /// The current desktop's mode under it, from the moment the overview opens: every desktop
    /// is reduced to the same place, so it stays put from one to the next.
    fn lay_mode(
        &self,
        view: &mut nk::shell::HostView,
        look: &mut Look,
        sides: (f64, f64),
        scale: f64,
    ) {
        let Some(open) = self.shown.as_ref().filter(|_| self.open) else {
            return;
        };
        let (Some(mode), Some(gap)) = (mode(open.told.desktop, Some(open), &[]), mode_gap(view))
        else {
            return;
        };
        let tree = nk::DropDown::new(
            "overview/mode",
            crate::i18n::text("settings.desktop.group.workspaces"),
            SET_MODE,
            MODES.map(|(_, name, _)| crate::i18n::text(name)).to_vec(),
            MODES.iter().position(|(m, ..)| *m == mode).unwrap_or(0),
        )
        .icons(MODES.map(|(.., icon)| icon.into()).to_vec())
        .floating();
        let c = open.told.card;
        let y = ((c[1] + c[3] + gap) * scale).round() / scale;
        let middle = (c[0] + c[2] / 2., y);
        view.show_under(&tree.into(), middle, sides, scale, &mut look.text);
    }

    fn lay_titles(
        &mut self,
        titles: &mut nk::shell::HostView,
        close: &mut nk::shell::HostView,
        look: &mut Look,
        size: (f64, f64),
        scale: f64,
    ) {
        // Moving, they go as they were.
        let Some(open) = self.shown.clone().filter(|o| self.open && o.told.settled) else {
            return;
        };
        self.gather(&open, scale);
        let base = nk::Spacer::new("overview/room")
            .width(size.0)
            .height(size.1);
        let mut over = nk::Overlay::new("overview/titles", base);
        for w in &open.told.windows {
            let Some(titled) = open.windows.iter().find(|t| t.id == w.id) else {
                continue;
            };
            let room = w.at[2] - 2. * TITLE_MARGIN;
            if room < TITLE_H * 1.5 {
                continue;
            }
            let y = w.at[1] + w.at[3] - TITLE_H / 2.;
            over = over.layer_at(
                w.at[0] + TITLE_MARGIN,
                y.min(size.1 - TITLE_H),
                nk::Row::new(
                    format!("overview/{}/place", w.id),
                    vec![title(titled, room >= NAMED)],
                )
                .justify(nk::Justify::Center)
                .width(room),
            );
        }
        titles.show(
            &over.into(),
            [0., 0., size.0, size.1],
            scale,
            &mut look.text,
        );
        // The pointer is on the window, and the window is Hyalo's: it says which.
        let rests = open
            .told
            .selected
            .map(|id| format!("overview/{id}/go").into());
        titles.state_mut().rest_on(rests);
        let on = open
            .told
            .selected
            .and_then(|id| open.told.windows.iter().find(|w| w.id == id));
        if let Some(w) = on {
            let x = (w.at[0] + w.at[2] - CLOSE / 2.).min(size.0 - CLOSE);
            let y = w.at[1] - CLOSE / 2.;
            close.show(&closer(w.id), [x, y, CLOSE, CLOSE], scale, &mut look.text);
        }
    }

    /// Every window's icon, from the one icon memory.
    fn gather(&mut self, open: &Open, scale: f64) {
        self.waiting = false;
        self.pictures.clear();
        let memory = crate::icon_memory::global();
        for w in &open.windows {
            let key = w
                .app
                .as_ref()
                .and_then(|id| memory.as_ref()?.current_app(id, ICON as u32, scale));
            let asset = key.zip(memory.as_ref()).and_then(|(key, memory)| {
                memory.request(key.clone());
                let asset = memory.get(&key);
                self.waiting |= asset.is_none() && !memory.unavailable(&key);
                asset
            });
            let asset = asset.unwrap_or_else(crate::icon_memory::generic);
            self.pictures.insert(icon_id(w.id), asset.raster.clone());
        }
    }

    /// There is a window whose close button shows.
    pub fn closes(&self) -> bool {
        self.open
            && self.shown.as_ref().is_some_and(|o| {
                o.told.settled
                    && o.told.over.is_none()
                    && o.told
                        .selected
                        .is_some_and(|id| o.told.windows.iter().any(|w| w.id == id))
            })
    }

    /// Paints one of its views; `clip` is what of the strip has opened.
    pub fn paint(
        &mut self,
        view: &mut nk::shell::HostView,
        c: &mut Canvas,
        clip: Option<Pane>,
        fallback: Option<nk_render::Color>,
    ) -> Result<(), String> {
        if self.glyphs.is_none() {
            let icons = nk_icons::Icons::new("", &[], &crate::paths::icon_reference());
            self.glyphs = Some(nk::Glyphs::new(icons.map_err(|e| e.to_string())?));
        }
        let Some(glyphs) = &mut self.glyphs else {
            return Ok(());
        };
        glyphs.set_pictures(self.pictures.clone());
        let Some(p) = clip else {
            return view.paint_with_glyphs(c, glyphs, fallback.is_none());
        };
        let r = nk_text::Rect {
            x: p.x as f32,
            y: p.y as f32,
            width: p.width as f32,
            height: p.height as f32,
        };
        c.clip_rounded_rect(r, p.radius);
        let done = view.paint_with_glyphs(c, glyphs, fallback.is_none());
        c.pop_clip();
        done
    }

    pub fn act(&self, a: &nk::Activated) -> Option<Act> {
        if a.action == GO {
            let Some(nk::Value::Index(n)) = a.value else {
                return None;
            };
            return self.desktops.get(n).copied().map(Act::Go);
        }
        if a.action == SET_MODE {
            let Some(nk::Value::Index(n)) = a.value else {
                return None;
            };
            let told = &self.shown.as_ref().filter(|_| self.open)?.told;
            return MODES
                .get(n)
                .map(|(mode, ..)| Act::Mode(told.desktop, *mode));
        }
        let id = |prefix| a.action.strip_prefix(prefix)?.parse().ok();
        id(FOCUS)
            .map(Act::Focus)
            .or_else(|| id(CLOSE_WINDOW).map(Act::Close))
    }
}

/// How `desktop` places its windows: Hyalo's word while the overview is open, which knows it
/// of a desktop nothing has opened yet.
fn mode(desktop: i32, open: Option<&Open>, workspaces: &[Workspace]) -> Option<WorkspaceMode> {
    let told = open.and_then(|o| o.told.desktops.iter().find(|d| d.id == desktop));
    let known = || workspaces.iter().find(|w| w.id == desktop);
    told.map(|d| d.mode).or_else(|| Some(known()?.mode))
}

fn entry(desktop: i32, mode: Option<WorkspaceMode>) -> nk::shell::DesktopEntry {
    let name = format!("{} {desktop}", crate::i18n::text("overview.workspace"));
    let entry = nk::shell::DesktopEntry::new(name);
    match MODES.iter().find(|(m, ..)| Some(*m) == mode) {
        Some((_, name, _)) => entry.detail(crate::i18n::text(name)),
        None => entry,
    }
}

/// From the reduced desktop to its mode.
fn mode_gap(view: &nk::shell::HostView) -> Option<f64> {
    Some(view.tokens()?.spacing.px(nk::Space::S3))
}

fn icon_id(window: u64) -> String {
    format!("overview/icon/{window:x}")
}

/// A window's icon and title on a piece of glass, for a reader a button that goes to it.
fn title(w: &Titled, named: bool) -> nk::Node {
    let key = format!("overview/{}", w.id);
    let name = nk::Label::new(format!("{key}/title"), w.title.clone())
        .style(nk::Type::Small)
        .lines(1);
    let content = nk::Row::new(
        format!("{key}/content"),
        [nk::Image::new(format!("{key}/icon"), icon_id(w.id), ICON)
            .picture()
            .into()]
        .into_iter()
        .chain(named.then(|| name.into()))
        .collect(),
    )
    .gap(nk::Space::S2)
    .align(nk::Align::Center)
    .padding(nk::Padding::symmetric(nk::Space::S1, nk::Space::S3))
    .height(TITLE_H);
    let button = nk::Button::with_child(
        format!("{key}/go"),
        w.title.clone(),
        format!("{FOCUS}{}", w.id),
        content,
    )
    .wash(nk::Wash::None);
    // A title cut says itself whole (VIEW.md §27); one left out has to be told.
    let button = if named {
        button.into()
    } else {
        nk::Node::from(button).tooltip(w.title.clone())
    };
    nk::Frame::new(key, nk::Corner::Pill, button).glass().into()
}

fn closer(window: u64) -> nk::Node {
    let button = nk::Button::icon(
        format!("overview/{window}/close"),
        crate::i18n::text("dock.menu.close-window"),
        "nd-window-close",
        format!("{CLOSE_WINDOW}{window}"),
    )
    .width(CLOSE)
    .height(CLOSE);
    nk::Frame::new(
        format!("overview/{window}/closer"),
        nk::Corner::Pill,
        button,
    )
    .glass()
    .into()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn workspace(id: i32, output: &str) -> Workspace {
        Workspace {
            id,
            output: output.into(),
            ..Default::default()
        }
    }

    #[test]
    fn the_row_is_the_bars_desktops_and_any_higher_one_of_this_output() {
        let ws = [
            workspace(7, "A"),
            workspace(3, "B"),
            workspace(6, "B"),
            workspace(1, "A"),
        ];
        assert_eq!(desktops(&ws, "A"), [1, 2, 4, 5, 7]);
        assert_eq!(desktops(&[], "A"), [1, 2, 3, 4, 5]);
    }

    #[test]
    fn the_capsule_grows_into_the_strip_and_turns_back_from_where_it_is() {
        let strip = [400., 4., 1000., 160.];
        let mut p = Panel {
            capsule: [900., 4., 120., 32.],
            corner: 20.,
            ..Default::default()
        };
        let open = Arc::new(Open::default());
        assert!(p.follow(Some(&open), Instant::now(), false));
        assert!(!p.follow(Some(&open), Instant::now(), false), "nothing new");
        let start = p.start.unwrap();
        let first = p.pane(strip, start);
        assert_eq!((first.x, first.width, first.radius), (900., 120., 16.));
        let last = p.pane(strip, start + DURATION);
        assert_eq!((last.x, last.height, last.radius), (400., 160., 20.));
        let half = start + DURATION / 4;
        assert!((0.1..1.).contains(&p.progress(half)));
        // It sets off gently: the capsule is still seen two frames in.
        assert!(p.progress(start + Duration::from_millis(33)) < 0.1);
        // Turned back half-way, it is as far from the capsule as Hyalo's miniatures.
        let back = Panel {
            open: false,
            from: 0.5,
            start: Some(start),
            ..Default::default()
        };
        assert_eq!(back.progress(start), CURVE.at(0.5));
        assert!((back.progress(half) - CURVE.at(0.25)).abs() < 1e-9);
        assert_eq!(back.progress(start + DURATION / 2), 0.);
        assert_eq!((p.groups(start), p.groups(start + DURATION)), (1., 0.));
        assert!(p.follow(None, Instant::now(), true));
        assert!(!p.visible(Instant::now()), "at once with reduced motion");
    }

    #[test]
    fn a_desktops_titles_go_with_it_and_the_last_frame_is_drawn() {
        let on = |desktop, settled| {
            Arc::new(Open {
                told: nidara_hyalo_ipc::Overview {
                    desktop,
                    settled,
                    ..Default::default()
                },
                ..Default::default()
            })
        };
        let mut p = Panel::default();
        let now = Instant::now();
        p.follow(Some(&on(1, true)), now, true);
        assert!(p.titles.visible(now) && p.landed(now));
        p.follow(Some(&on(2, false)), now, false);
        assert!(!p.titles.visible(Instant::now()), "not over the next one");
        p.follow(Some(&on(2, true)), now, false);
        let shown = Instant::now();
        p.titles.frame(shown);
        assert!(!p.landed(shown), "still coming");
        let end = shown + DURATION * 2;
        assert!(p.landed(end) && !p.landed(end), "once, at its end");
    }

    #[test]
    fn an_activation_says_what_to_do() {
        let p = Panel {
            desktops: vec![1, 2, 7],
            ..Default::default()
        };
        let act = |action: &str, value| {
            p.act(&nk::Activated {
                key: "k".into(),
                action: action.into(),
                value,
            })
        };
        assert_eq!(act(GO, Some(nk::Value::Index(2))), Some(Act::Go(7)));
        assert_eq!(act(GO, Some(nk::Value::Index(9))), None);
        assert_eq!(act("overview/focus/12", None), Some(Act::Focus(12)));
        assert_eq!(act("overview/close/12", None), Some(Act::Close(12)));
        assert_eq!(act("row", None), None);
        assert_eq!(act(SET_MODE, Some(nk::Value::Index(1))), None, "closed");
        let mut p = p;
        let told = nidara_hyalo_ipc::Overview {
            desktop: 7,
            ..Default::default()
        };
        let open = Open {
            told,
            ..Default::default()
        };
        p.follow(Some(&Arc::new(open)), Instant::now(), true);
        let tiled = p.act(&nk::Activated {
            key: "k".into(),
            action: SET_MODE.into(),
            value: Some(nk::Value::Index(1)),
        });
        assert_eq!(tiled, Some(Act::Mode(7, WorkspaceMode::Tiling)));
    }
}
