// SPDX-License-Identifier: LGPL-3.0-or-later
//! One view on a surface (VIEW.md "The host", #1296 step 2): a tree laid out in a rect of the
//! surface, with its motion, input, reader nodes, glass and paint. What each panel of the shell
//! wrote by hand around a `ViewState` (the banners, the notification centre…) is here once:
//! an app gives the view a tree, a rect and its style, and acts on the activations it reports.
//!
//! A surface may carry several views (the bar's carries the row and every panel, commandment
//! 5): each has its own region range and semantic ids, so they never collide, and its own
//! rebuilds, so one view's model changing does not lay out the others.
use crate::state::{Activated, Frame, KeyInput, ScrollBy, Ticked, ViewState};
use crate::tokens::Tokens;
use crate::{Key, Node, Rect, TypeScale, What};
use nk_render::Canvas;
use nk_wayland::{Group, Pane, Shadow, StateRegion, Tone};
use std::{collections::HashMap, sync::Arc, time::Instant};

pub struct HostView {
    state: ViewState,
    /// The view's tokens and type scale, loaded together; nothing is laid out without both.
    style: Option<(Tokens, TypeScale)>,
    /// The view's rect on its surface.
    bounds: Rect,
    /// What the last painted frame declared: `glass` reads it after `paint`.
    last: Frame,
    /// Which control each published semantic id is.
    ids: HashMap<u64, Key>,
}

impl HostView {
    /// A view whose controls' region ids start at `regions`, clear of every other view's on
    /// the same surface.
    pub fn new(regions: u32) -> Self {
        Self {
            state: ViewState::new(regions),
            style: None,
            bounds: [0.; 4],
            last: Frame::default(),
            ids: HashMap::new(),
        }
    }

    /// The style the view is laid out and painted in, and whether motion is reduced.
    pub fn set_style(&mut self, tokens: Tokens, types: TypeScale, reduced_motion: bool) {
        self.style = Some((tokens, types));
        self.state.set_reduced_motion(reduced_motion);
    }

    /// Drops the style (it could not be read): the view shows nothing until it has one.
    pub fn clear_style(&mut self) {
        self.style = None;
    }

    pub fn tokens(&self) -> Option<&Tokens> {
        self.style.as_ref().map(|(t, _)| t)
    }

    pub fn types(&self) -> Option<&TypeScale> {
        self.style.as_ref().map(|(_, t)| t)
    }

    /// Lays `tree` out in `bounds` at `scale`. False when the view has no style yet.
    pub fn show(
        &mut self,
        tree: &Node,
        bounds: Rect,
        scale: f64,
        text: &mut dyn nk_text::TextBackend,
    ) -> bool {
        self.bounds = bounds;
        let Some((tokens, types)) = self.style.as_ref() else {
            return false;
        };
        self.state.layout_in(
            tree,
            bounds,
            scale,
            tokens.with_types(types),
            text,
            Instant::now(),
        );
        true
    }

    pub fn bounds(&self) -> Rect {
        self.bounds
    }

    /// The view's state, for what is particular to one view (a list's window, a cascade).
    pub fn state(&self) -> &ViewState {
        &self.state
    }

    pub fn state_mut(&mut self) -> &mut ViewState {
        &mut self.state
    }

    /// A frame of motion; Some when anything moved.
    pub fn tick(&mut self, text: &mut dyn nk_text::TextBackend) -> Option<Ticked> {
        let (tokens, types) = self.style.as_ref()?;
        self.state.animating().then(|| {
            self.state
                .tick(tokens.with_types(types), text, Instant::now())
        })
    }

    pub fn animating(&self) -> bool {
        self.state.animating()
    }

    /// Each pane the view placed, by its key: what takes the pointer on the surface.
    pub fn panes(&self) -> impl Iterator<Item = (&Key, Rect)> {
        self.state
            .placed()
            .iter()
            .filter(|p| matches!(p.what, What::Pane(_)))
            .map(|p| (&p.key, p.rect))
    }

    /// Whether `p` is over one of the view's panes, which take the pointer; the gaps between
    /// them do not.
    pub fn takes_pointer(&self, p: (f64, f64)) -> bool {
        self.panes().any(|(_, r)| inside(r, p))
    }

    pub fn key(&mut self, k: KeyInput) -> Option<Activated> {
        self.state.key(k)
    }

    pub fn scroll(&mut self, by: ScrollBy) -> bool {
        self.state.scroll(by)
    }

    /// The focus leaves the view.
    pub fn blur(&mut self) {
        self.state.blur();
    }

    /// The kit's paint of the view. Declares this frame's panes and regions (`glass` reads
    /// them), and without the material protocol paints the washes too (D5).
    pub fn paint(
        &mut self,
        c: &mut Canvas,
        icons: &mut dyn FnMut(&str, f64) -> Option<Arc<nk_icons::Icon>>,
        material: bool,
    ) -> Result<(), String> {
        let Some((tokens, types)) = self.style.as_ref() else {
            return Ok(());
        };
        self.last = self.state.frame(tokens, Instant::now());
        self.state.paint(
            c,
            tokens.with_types(types),
            icons,
            (!material).then_some(&self.last),
        )
    }

    /// What the last painted frame declared.
    pub fn frame(&self) -> &Frame {
        &self.last
    }

    /// The panes and regions for the compositor, from the frame `paint` declared.
    pub fn glass(&self, tone: Tone, shadow: Shadow) -> (Vec<Group>, Vec<StateRegion>) {
        (self.last.groups(tone, shadow), self.last.states.clone())
    }

    /// The first pane the last frame declared.
    pub fn first_pane(&self) -> Option<Pane> {
        self.last.panes.first().map(|p| p.pane)
    }

    /// The view's nodes for a reader, under `root`; its ids start at `first_id`.
    pub fn semantics(&mut self, root: nk_a11y::Node, first_id: u64) -> nk_a11y::Tree {
        let tree = self.state.semantics(root, first_id);
        self.ids = self.state.semantic_keys();
        tree
    }

    /// Whether a semantic id is one of the view's controls.
    pub fn knows(&self, id: u64) -> bool {
        self.ids.contains_key(&id)
    }

    /// A reader's request on one of the view's controls: None when the id is not the view's;
    /// else what an activation asks for, if anything.
    pub fn request(&mut self, id: u64, activate: bool) -> Option<Option<Activated>> {
        let key = self.ids.get(&id)?.clone();
        Some(self.state.request(&key, activate))
    }
}

fn inside(r: Rect, (x, y): (f64, f64)) -> bool {
    x >= r[0] && x < r[0] + r[2] && y >= r[1] && y < r[1] + r[3]
}

#[cfg(test)]
mod tests {
    use super::HostView;
    use crate::*;

    fn view() -> HostView {
        let mut v = HostView::new(100);
        v.set_style(crate::tests::tokens(), crate::tests::types(), false);
        v
    }

    fn panel(key: &str) -> Node {
        crate::Pane::new(
            format!("{key}/pane"),
            Corner::Pill,
            crate::Button::new(format!("{key}/ok"), "OK", "ok", crate::tests::style(14.)),
        )
        .into()
    }

    #[test]
    fn a_view_takes_the_pointer_only_on_its_panes_and_answers_for_its_own_ids() {
        let mut v = view();
        let tree: Node = crate::Column::new("col", vec![panel("a"), panel("b")])
            .gap(Space::S6)
            .into();
        assert!(v.show(
            &tree,
            [100., 50., 300., 400.],
            1.,
            &mut crate::tests::backend()
        ));
        let panes: Vec<_> = v.panes().map(|(k, r)| (k.0.clone(), r)).collect();
        assert_eq!(panes.len(), 2);
        let (a, b) = (panes[0].1, panes[1].1);
        assert!(v.takes_pointer((a[0] + 1., a[1] + 1.)));
        let gap = (a[1] + a[3] + b[1]) / 2.;
        assert!(
            !v.takes_pointer((a[0] + 1., gap)),
            "the gap between panes is not the view's"
        );
        assert!(!v.takes_pointer((10., 10.)), "outside the view");

        let root = nk_a11y::Node::new(1, nk_a11y::Role::Panel, "Panel");
        let tree = v.semantics(root, 2);
        let ok = tree
            .nodes
            .values()
            .find(|n| n.role == nk_a11y::Role::Button)
            .map(|n| n.id)
            .unwrap();
        assert!(v.knows(ok) && !v.knows(999_999));
        assert_eq!(
            v.request(999_999, true),
            None,
            "another view's id is not this one's"
        );
        let a = v.request(ok, true).unwrap().unwrap();
        assert_eq!(a.action, "ok");
    }

    #[test]
    fn a_view_without_a_style_shows_nothing() {
        let mut v = HostView::new(100);
        assert!(!v.show(
            &panel("a"),
            [0., 0., 100., 100.],
            1.,
            &mut crate::tests::backend()
        ));
        assert_eq!(v.panes().count(), 0);
    }
}
