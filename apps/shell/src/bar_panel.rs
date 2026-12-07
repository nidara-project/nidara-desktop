// SPDX-License-Identifier: GPL-3.0-or-later
//! A bar widget's own panel (#1305): what a capsule on the bar opens, under itself. It is not
//! the Control Center and never opens it: the owner's rule is that a bar control's panel is
//! its own, close to the Control Center's page for the same thing or nothing like it. Volume
//! is the TS bar's: mute, the level, its value, one row (`ui/shell/widgets/volume.ts`,
//! `buildBarExpanded`).
//!
//! Made only of the kit's widgets (`nk::Pane`, `nk::Row`, `nk::Button`, `nk::Image`,
//! `nk::SliderEnd`) on a view of the bar's host, which places it (`HostView::show_under`):
//! nothing here computes a rect.
use crate::popup::Look;
use crate::status::{Status, Volume, volume_icon};
use nk_a11y::{NodeId, Role};
use nk_text::TextStyle;

/// Its view's state regions, clear of the Control Center's, the centre's and the banners'.
pub const REGIONS: u32 = 400_000;
/// Its root for a reader; its controls take the ids after it.
pub const PANEL: NodeId = 1 << 50;

/// Which panel it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Which {
    Volume,
}

/// What an activation in the panel asks the bar for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Act {
    /// The default output's level, 0..1.
    Volume(f64),
    /// The default output muted, or not.
    Mute(bool),
}

const LEVEL: &str = "volume/level";
const MUTE: &str = "volume/mute";

pub struct Panel {
    pub which: Which,
    /// Where it hangs from: the middle of its capsule's bottom edge, a little below.
    pub under: (f64, f64),
    appearance: Option<nk_platform::portal::Appearance>,
}

impl Panel {
    pub fn new(which: Which, under: (f64, f64)) -> Self {
        Self {
            which,
            under,
            appearance: None,
        }
    }

    /// What a reader calls it.
    pub fn name(&self) -> String {
        crate::i18n::text(match self.which {
            Which::Volume => "cc.volume.name",
        })
    }

    /// The panel's tree for this status, its text from `base`.
    pub fn tree(&self, status: &Status, base: &TextStyle) -> nk::Node {
        match self.which {
            Which::Volume => volume(status.volume, base),
        }
    }

    /// Laid out under its capsule, inside `room` (left, right): its style read again when the
    /// appearance changed.
    pub fn lay(
        &mut self,
        view: &mut nk::HostView,
        status: &Status,
        look: &mut Look,
        room: (f64, f64),
        scale: f64,
    ) {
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
        let tree = self.tree(status, &look.base);
        view.show_under(&tree, self.under, room, scale, &mut look.text);
    }

    /// What an activation (a press, a release, a drag, a key) asks for.
    pub fn activated(
        &self,
        view: &nk::HostView,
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
    pub fn semantics(&self, view: &mut nk::HostView) -> nk_a11y::Tree {
        let mut root = nk_a11y::Node::new(PANEL, Role::Panel, self.name());
        let b = view.bounds();
        root.bounds = nk_a11y::Bounds {
            x: b[0],
            y: b[1],
            width: b[2],
            height: b[3],
        };
        view.semantics(root, PANEL + 1)
    }
}

/// Volume: mute, the level and its value, one row on the panel's glass.
fn volume(v: Option<Volume>, base: &TextStyle) -> nk::Node {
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
        base.clone(),
    );
    nk::Pane::new(
        "volume",
        nk::Corner::Token(nk::Radius::Lg),
        nk::Row::new("volume/row", vec![mute.into(), level.into()])
            .gap(nk::Space::S2)
            .padding(nk::Padding::all(nk::Space::S3))
            .align(nk::Align::Center),
    )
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
    fn laid(p: &Panel, s: &Status) -> Option<(nk::Host, nk::ViewId)> {
        let tokens = crate::nc_view::exported_tokens()?;
        let types = crate::nc_view::exported_types()?;
        let mut host = nk::Host::new();
        let id = host.add(nk::HostView::new(REGIONS), nk::Takes::Bounds);
        host.view_mut(id).set_style(tokens, types, false);
        let mut text =
            nk_text::ParleyBackend::new(Arc::new(nk_text::FontSet::discover_required().ok()?))
                .ok()?;
        let tree = p.tree(s, &TextStyle::default());
        assert!(
            host.view_mut(id)
                .show_under(&tree, p.under, (4., 1916.), 1., &mut text)
        );
        Some((host, id))
    }

    fn centre(host: &nk::Host, id: nk::ViewId, key: &str) -> (f64, f64) {
        let r = host
            .view(id)
            .state()
            .rect(&nk::Key::from(key))
            .unwrap_or_else(|| panic!("no {key}"));
        (r[0] + r[2] / 2., r[1] + r[3] / 2.)
    }

    #[test]
    fn volume_is_its_own_panel_under_its_capsule_mute_then_the_level() {
        let p = Panel::new(Which::Volume, (1700., 44.));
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
        let p = Panel::new(Which::Volume, (1700., 44.));
        let Some((mut host, id)) = laid(&p, &status(0.4, true)) else {
            return;
        };
        let tree = p.semantics(host.view_mut(id));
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
}
