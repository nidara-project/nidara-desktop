// SPDX-License-Identifier: GPL-3.0-or-later
//! A bar widget's own panel (#1305): what a capsule on the bar opens, under itself. It is not
//! the Control Center and never opens it: a bar control's panel is
//! its own, close to the Control Center's page for the same thing or nothing like it. Each is
//! the TS bar's `buildBarExpanded` for its widget:
//! - volume: mute, the level, its value, one row (`ui/shell/widgets/volume.ts`), made only of
//!   the kit's widgets and placed by the host (`HostView::show_under`);
//! - Wi-Fi and battery: what TS showed there was the panel its Control Center page showed too
//!   (`wifi.ts`, `battery.ts`), so the panel holds that page (`ccdetail.rs`), alone: no Back
//!   row, its own glass under its own capsule, growing from it.
//!
//! The panel is one view of the bar's host; it never opens or touches the Control Center.
use crate::cc::detail::{self, Detail};
use crate::popup::Look;
use crate::status::{Status, Volume, volume_icon};
use nk_a11y::{NodeId, Role};
use nk_render::{Canvas, Color};
use nk_wayland::{Group, Pane, StateRegion};

/// Its view's state regions, clear of the Control Center's, the centre's and the banners'.
pub const REGIONS: u32 = 400_000;
/// Its root for a reader; its controls take the ids after it.
pub const PANEL: NodeId = 1 << 50;
/// A page's row `id` is this far past `PANEL` for a reader (`Detail::nodes`).
const ROWS: NodeId = 10_000;

/// Which panel it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Which {
    Volume,
    Wifi,
    Battery,
}

impl Which {
    /// The page it holds, when it holds one.
    fn page(self) -> Option<&'static str> {
        match self {
            Which::Volume => None,
            Which::Wifi => Some("wifi"),
            Which::Battery => Some("battery"),
        }
    }
}

/// What an activation in the panel asks the bar for.
#[derive(Clone, Debug, PartialEq)]
pub enum Act {
    /// The default output's level, 0..1.
    Volume(f64),
    /// The default output muted, or not.
    Mute(bool),
    /// A row of its page: written as the Control Center's own rows are.
    Page(detail::Action),
}

/// What a reader asks of one of its nodes.
#[derive(Clone, Copy, Debug)]
pub enum Ask<'a> {
    Activate,
    Focus,
    SetValue(f64),
    Named(&'a str),
}

const LEVEL: &str = "volume/level";
const MUTE: &str = "volume/mute";

pub struct Panel {
    pub which: Which,
    /// Where it hangs from: the middle of its capsule's bottom edge, a little below.
    pub under: (f64, f64),
    /// The output's height: a page scrolls past it.
    pub max_height: f64,
    appearance: Option<nk_platform::portal::Appearance>,
    page: Option<Detail>,
}

impl Panel {
    /// `generation` keeps its page's row ids apart from every page before it.
    pub fn new(which: Which, under: (f64, f64), generation: u64) -> Self {
        Self {
            which,
            under,
            max_height: 1080.,
            appearance: None,
            page: which.page().map(|page| {
                let mut d = Detail::new(page, generation);
                d.alone = true;
                d
            }),
        }
    }

    /// What a reader calls it.
    pub fn name(&self) -> String {
        crate::i18n::text(match self.which.page() {
            None => "cc.volume.name",
            Some(page) => crate::cc::name_key(page),
        })
    }

    /// Volume's tree for this status.
    pub fn tree(&self, status: &Status) -> nk::Node {
        volume(status.volume)
    }

    /// Laid out under its capsule, inside `room` (left, right): its style read again when the
    /// appearance changed.
    pub fn lay(
        &mut self,
        view: &mut nk::shell::HostView,
        status: &Status,
        look: &mut Look,
        room: (f64, f64),
        scale: f64,
    ) {
        if let Some(d) = &mut self.page {
            // The Control Center's width, under its own capsule.
            let w = crate::cclayout::GRID_WIDTH.min((room.1 - room.0).max(1.));
            let x = (self.under.0 - w / 2.).clamp(room.0, (room.1 - w).max(room.0));
            d.max_height = self.max_height;
            d.scale = scale;
            d.refresh(view, status, [x, self.under.1, w, 0.], Some(look));
            return;
        }
        if self.appearance.as_ref() != Some(&look.appearance) || view.tokens().is_none() {
            self.appearance = Some(look.appearance.clone());
            let types = nk::TypeScale::load(&look.exports, &look.appearance)
                .map_err(|e| eprintln!("nidara-shell: the bar's panel has no type scale: {e}"));
            let tokens = crate::nc_view::tokens(&look.exports, &look.appearance)
                .map_err(|e| eprintln!("nidara-shell: the bar's panel has no tokens: {e}"));
            match (tokens, types) {
                (Ok(t), Ok(ty)) => view.set_style(t, ty, look.appearance.reduced_motion),
                _ => view.clear_style(),
            }
        }
        let tree = self.tree(status);
        view.show_under(&tree, self.under, room, scale, &mut look.text);
    }

    /// Where it is.
    pub fn bounds(&self, view: &nk::shell::HostView) -> [f64; 4] {
        self.page
            .as_ref()
            .map_or_else(|| view.bounds(), |d| d.panel)
    }

    /// What the press the host gave it asks at once (a slider's value), if anything.
    pub fn pressed(
        &mut self,
        view: &mut nk::shell::HostView,
        a: Option<nk::Activated>,
        status: &Status,
    ) -> Option<Act> {
        match &mut self.page {
            Some(d) => d.pressed(view, a).map(Act::Page),
            None => a.and_then(|a| self.activated(view, &a, status)),
        }
    }
    /// What the release asks: a button released over itself, a slider's last value.
    pub fn released(
        &mut self,
        view: &mut nk::shell::HostView,
        a: Option<nk::Activated>,
        status: &Status,
    ) -> Option<Act> {
        match &mut self.page {
            Some(d) => d.released(view, a).map(Act::Page),
            None => a.and_then(|a| self.activated(view, &a, status)),
        }
    }
    /// What a held slider asks as the pointer moves it.
    pub fn slid(&mut self, view: &mut nk::shell::HostView, status: &Status) -> Option<Act> {
        match &mut self.page {
            Some(d) => d.slid(view).map(Act::Page),
            None => {
                let a = view.state_mut().slid()?;
                self.activated(view, &a, status)
            }
        }
    }
    /// A key: moving between its controls, using them. `None` when it was not the panel's.
    pub fn key(
        &mut self,
        view: &mut nk::shell::HostView,
        key: &nk_wayland::Key,
        status: &Status,
    ) -> Option<Option<Act>> {
        if let Some(d) = &mut self.page {
            return Some(d.key(view, key).map(Act::Page));
        }
        use nk::shell::KeyInput as K;
        let input = match key.sym {
            0xff09 if key.shift => K::ShiftTab,
            0xff09 => K::Tab,
            0xfe20 => K::ShiftTab,
            0xff51 => K::Left,
            0xff53 => K::Right,
            0xff0d | 0xff8d | 0x20 => K::Activate,
            _ => return None,
        };
        let a = view.state_mut().key(input);
        Some(a.and_then(|a| self.activated(view, &a, status)))
    }
    /// A page scrolls its rows; volume has nothing to scroll.
    pub fn scroll(&mut self, view: &mut nk::shell::HostView, by: nk::shell::ScrollBy) -> bool {
        self.page.as_mut().is_some_and(|d| d.scroll(view, by))
    }
    /// Whether something in it still moves.
    pub fn animating(&self, view: &nk::shell::HostView) -> bool {
        match &self.page {
            Some(d) => d.animating(view),
            None => view.animating(),
        }
    }
    /// A frame of its motion; true when it must be drawn again.
    pub fn tick(
        &mut self,
        view: &mut nk::shell::HostView,
        text: &mut dyn nk_text::TextBackend,
    ) -> bool {
        match &mut self.page {
            Some(d) => d.tick(view, text),
            None => view.tick(text).is_some(),
        }
    }
    /// A switch waits past its time for its service: built again to show what it says.
    pub fn pending_due(&self) -> bool {
        self.page.as_ref().is_some_and(Detail::pending_due)
    }
    /// What a write it asked for came to: a page says a failure on its first row.
    pub fn write_finished(&mut self, result: &Result<(), String>) {
        if let Some(d) = &mut self.page {
            d.error = result.clone().err().unwrap_or_default();
            if result.is_err() {
                d.write_failed();
            }
        }
    }

    /// Its content. Without the compositor's glass, a page draws its own opaque base
    /// (`fallback`) and the washes (D5).
    pub fn paint(
        &mut self,
        view: &mut nk::shell::HostView,
        c: &mut Canvas,
        look: &mut Look,
        glyph: &mut dyn FnMut(&str, f64) -> Option<std::sync::Arc<nk_icons::Icon>>,
        fallback: Option<Color>,
    ) {
        match &mut self.page {
            Some(d) => d.paint(view, c, look, fallback),
            None => {
                if let Err(e) = view.paint(c, glyph, fallback.is_none()) {
                    eprintln!("nidara-shell: the bar's panel cannot be drawn: {e}");
                }
            }
        }
    }

    /// Its glass, a `controlCenter` piece, and the washes over it.
    pub fn glass(
        &self,
        view: &nk::shell::HostView,
        tokens: &serde_json::Value,
        reduce_transparency: bool,
    ) -> (Vec<Group>, Vec<StateRegion>) {
        let piece = |pane: Pane| {
            crate::material::piece(tokens, "controlCenter", true, reduce_transparency, pane)
        };
        match &self.page {
            Some(d) => {
                let pane = Pane {
                    x: d.panel[0],
                    y: d.panel[1],
                    width: d.panel[2],
                    height: d.panel[3],
                    radius: crate::cc::SQUARE_RADIUS,
                    exponent: 2.,
                    pointer: None,
                };
                let groups = piece(pane)
                    .map(|m| Group {
                        clip: None,
                        opacity: 1.,
                        tone: m.tone,
                        shadow: m.shadow,
                        shapes: vec![pane],
                    })
                    .into_iter()
                    .collect();
                (groups, d.states(view))
            }
            None => match view.first_pane().and_then(piece) {
                Some(m) => view.glass(m.tone, m.shadow),
                None => (vec![], vec![]),
            },
        }
    }

    /// What an activation of volume's controls asks for.
    pub fn activated(
        &self,
        view: &nk::shell::HostView,
        a: &nk::Activated,
        status: &Status,
    ) -> Option<Act> {
        match a.key.0.as_str() {
            LEVEL => view
                .state()
                .value(&a.key)
                .filter(|v| v.is_finite())
                .map(|v| Act::Volume((v / 100.).clamp(0., 1.))),
            MUTE => status.volume.map(|v| Act::Mute(!v.muted)),
            _ => None,
        }
    }

    /// Its nodes for a reader, under a panel named for it; its ids start after `PANEL`.
    pub fn semantics(&self, view: &mut nk::shell::HostView, look: Option<&Look>) -> nk_a11y::Tree {
        let mut root = nk_a11y::Node::new(PANEL, Role::Panel, self.name());
        let b = self.bounds(view);
        root.bounds = nk_a11y::Bounds {
            x: b[0],
            y: b[1],
            width: b[2],
            height: b[3],
        };
        let Some(d) = &self.page else {
            return view.semantics(root, PANEL + 1);
        };
        let mut nodes = std::collections::BTreeMap::new();
        for (n, _) in d.nodes(view, PANEL, look) {
            root.children.push(n.id);
            nodes.insert(n.id, n);
        }
        nodes.insert(PANEL, root);
        nk_a11y::Tree { root: PANEL, nodes }
    }

    /// Whether a reader's id is one of the panel's.
    pub fn knows(&self, view: &nk::shell::HostView, id: NodeId) -> bool {
        match &self.page {
            Some(d) => id
                .checked_sub(PANEL + ROWS)
                .is_some_and(|row| d.rows.iter().any(|r| r.id == row)),
            None => view.knows(id),
        }
    }

    /// A reader's request on one of its nodes: `None` when the id is not the panel's; else
    /// what it asks for, if anything.
    pub fn request(
        &mut self,
        view: &mut nk::shell::HostView,
        id: NodeId,
        ask: Ask<'_>,
        status: &Status,
    ) -> Option<Option<Act>> {
        if !self.knows(view, id) {
            return None;
        }
        if let Some(d) = &mut self.page {
            let row = id - PANEL - ROWS;
            return Some(match ask {
                Ask::Activate => d.action(row, None).map(Act::Page),
                Ask::SetValue(v) => d.action(row, Some(v)).map(Act::Page),
                Ask::Named(name) => d.named(row, name).map(Act::Page),
                Ask::Focus => {
                    d.focus_row(view, row);
                    None
                }
            });
        }
        let activate = matches!(ask, Ask::Activate);
        let answer = view.request(id, activate)?;
        Some(answer.and_then(|a| self.activated(view, &a, status)))
    }
}

/// Volume: mute, the level and its value, one row on the panel's glass.
fn volume(v: Option<Volume>) -> nk::Node {
    let v = v.unwrap_or(Volume {
        level: 0.,
        muted: false,
    });
    let mute = nk::Button::with_child(
        MUTE,
        crate::i18n::text("cc.detail.mute"),
        "mute",
        nk::Image::new("volume/mute/glyph", volume_icon(v), 16.),
    )
    .role(nk::Role::Toggle)
    .marked(v.muted)
    .corner(nk::Corner::Pill);
    let level = nk::SliderEnd::new(
        LEVEL,
        crate::i18n::text("cc.volume.name"),
        "level",
        nk::SliderRange::new(0., 100., 1., (v.level * 100.).round()).unit(" %"),
    );
    nk::Frame::new(
        "volume",
        nk::Corner::Token(nk::Radius::Lg),
        nk::Row::new("volume/row", vec![mute.into(), level.into()])
            .gap(nk::Space::S2)
            .padding(nk::Padding::all(nk::Space::S3))
            .align(nk::Align::Center),
    )
    .glass()
    .into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use std::time::Instant;

    fn status(level: f64, muted: bool) -> Status {
        let mut s = Status::default();
        s.apply(crate::status::Update::Volume(Some(Volume { level, muted })));
        s
    }

    /// The panel on a host as the bar has it, laid out with the exported tokens; None
    /// (skipped) without them.
    fn laid(p: &Panel, s: &Status) -> Option<(nk::shell::Host, nk::shell::ViewId)> {
        let tokens = crate::nc_view::exported_tokens()?;
        let types = crate::nc_view::exported_types()?;
        let mut host = nk::shell::Host::new();
        let id = host.add(nk::shell::HostView::new(REGIONS), nk::shell::Takes::Bounds);
        host.view_mut(id).set_style(tokens, types, false);
        let mut text =
            nk_text::ParleyBackend::new(Arc::new(nk_text::FontSet::discover_required().ok()?))
                .ok()?;
        let tree = p.tree(s);
        assert!(
            host.view_mut(id)
                .show_under(&tree, p.under, (4., 1916.), 1., &mut text)
        );
        Some((host, id))
    }

    fn centre(host: &nk::shell::Host, id: nk::shell::ViewId, key: &str) -> (f64, f64) {
        let r = host
            .view(id)
            .state()
            .rect(&nk::Key::from(key))
            .unwrap_or_else(|| panic!("no {key}"));
        (r[0] + r[2] / 2., r[1] + r[3] / 2.)
    }

    #[test]
    fn volume_is_its_own_panel_under_its_capsule_mute_then_the_level() {
        let p = Panel::new(Which::Volume, (1700., 44.), 1);
        let s = status(0.4, false);
        let Some((mut host, id)) = laid(&p, &s) else {
            return;
        };
        let b = host.view(id).bounds();
        assert!(
            (b[0] + b[2] / 2. - 1700.).abs() < 0.5,
            "centred under its capsule: {b:?}"
        );
        assert_eq!(b[1], 44.);
        let (mute, level) = (centre(&host, id, MUTE), centre(&host, id, LEVEL));
        assert!(mute.0 < level.0, "mute first, then the level");
        // Mute toggles what the status says.
        host.motion(mute);
        let (_, a) = host.press(mute, Instant::now()).unwrap();
        assert_eq!(a, None, "a button acts on release");
        let (_, a) = host.release(Instant::now()).unwrap();
        let a = a.expect("mute activates");
        assert_eq!(p.activated(host.view(id), &a, &s), Some(Act::Mute(true)));
        assert_eq!(
            p.activated(host.view(id), &a, &status(0.4, true)),
            Some(Act::Mute(false))
        );
        // The level takes the value under the pointer, as a fraction of one.
        let r = host.view(id).state().rect(&nk::Key::from(LEVEL)).unwrap();
        let end = (r[0] + r[2] - 1., r[1] + r[3] / 2.);
        host.motion(end);
        let (_, a) = host.press(end, Instant::now()).unwrap();
        match a.and_then(|a| p.activated(host.view(id), &a, &s)) {
            Some(Act::Volume(v)) => assert!(v > 0.9 && v <= 1., "{v}"),
            other => panic!("the level did not move: {other:?}"),
        }
        host.release(Instant::now());
    }

    #[test]
    fn a_reader_finds_the_panel_named_for_what_it_is_with_its_two_controls() {
        let p = Panel::new(Which::Volume, (1700., 44.), 1);
        let Some((mut host, id)) = laid(&p, &status(0.4, true)) else {
            return;
        };
        let tree = p.semantics(host.view_mut(id), None);
        let root = &tree.nodes[&tree.root];
        assert_eq!(root.id, PANEL);
        assert_eq!(root.role, Role::Panel);
        let roles: Vec<_> = tree.nodes.values().map(|n| n.role).collect();
        assert!(roles.contains(&Role::Slider), "{roles:?}");
        let mute = tree
            .nodes
            .values()
            .find(|n| n.role == Role::ToggleButton)
            .expect("mute is a toggle");
        assert!(mute.states.checked, "muted: {mute:?}");
    }

    #[test]
    fn wifi_is_its_own_panel_holding_the_page_with_no_way_back_to_a_centre() {
        let mut s = Status::default();
        s.apply(crate::status::Update::Network(Arc::new(
            serde_json::json!({
            "wirelessEnabled": true, "profiles": [],
            "devices": [{"path": "/wifi/1", "kind": 2, "state": 30, "activeAp": "/",
                "accessPoints": [{"path": "/ap/home", "label": "Home", "ssid": [72],
                    "strength": 90}]}]}),
        )));
        let mut p = Panel::new(Which::Wifi, (1500., 44.), 3);
        let mut view = nk::shell::HostView::new(REGIONS);
        let d = p.page.as_mut().expect("Wi-Fi holds its page");
        assert!(d.alone, "nothing to go back to");
        d.refresh(&mut view, &s, [1300., 44., 396., 0.], None);
        let tree = p.semantics(&mut view, None);
        let root = &tree.nodes[&tree.root];
        assert_eq!((root.id, root.role), (PANEL, Role::Panel));
        assert_eq!(root.name, crate::i18n::text("cc.wifi.name"));
        let d = p.page.as_ref().unwrap();
        assert!(
            !d.rows
                .iter()
                .any(|r| r.action == Some(detail::Action::Back)),
            "no Back row"
        );
        // A network's row, asked for by a reader, connects through the panel.
        let home = d
            .rows
            .iter()
            .find(|r| matches!(r.action, Some(detail::Action::Connect { .. })))
            .expect("Home's row")
            .id;
        assert!(tree.nodes.contains_key(&(PANEL + ROWS + home)));
        let answer = p.request(&mut view, PANEL + ROWS + home, Ask::Activate, &s);
        assert!(
            matches!(
                answer,
                Some(Some(Act::Page(detail::Action::Connect { .. })))
            ),
            "{answer:?}"
        );
        // An id that is not the panel's is left to the rest of the bar.
        assert_eq!(p.request(&mut view, 7, Ask::Activate, &s), None);
    }
}
