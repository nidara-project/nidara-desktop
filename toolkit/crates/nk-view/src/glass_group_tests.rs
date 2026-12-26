// SPDX-License-Identifier: LGPL-3.0-or-later
//! A group of glass on its way from one shape to another (`glass_group.rs`).
use crate::testing::{backend, tokens, types};
use crate::*;
use std::time::{Duration, Instant};

fn capsule(key: &str, what: &str, width: f64) -> Node {
    Frame::new(
        key,
        Corner::Pill,
        Spacer::new(format!("{key}/{what}"))
            .width(width)
            .height(32.),
    )
    .glass()
    .into()
}
fn group(shows: &str, width: f64, chips: &[&str]) -> Node {
    let mut row = vec![capsule("capsule", shows, width)];
    row.extend(chips.iter().map(|c| capsule(c, "glyph", 32.)));
    GlassGroup::new(Row::new("island", row).gap(Space::S2).align(Align::Start))
        .change(shows)
        .into()
}
struct Bench {
    state: ViewState,
    text: Box<dyn nk_text::TextBackend>,
    start: Instant,
}
impl Bench {
    fn new() -> Self {
        Self {
            state: ViewState::new(100),
            text: Box::new(backend()),
            start: Instant::now(),
        }
    }
    fn at(&self, ms: u64) -> Instant {
        self.start + Duration::from_millis(ms)
    }
    fn show(&mut self, view: &Node, ms: u64) -> Declaration {
        let (t, y) = (tokens(), types());
        let now = self.at(ms);
        let look = t.with_types(&y);
        self.state
            .layout(view, (600., 60.), 1., look, &mut *self.text, now);
        self.state.frame(&t, now)
    }
    fn tick(&mut self, ms: u64) -> Declaration {
        let (t, y) = (tokens(), types());
        let now = self.at(ms);
        self.state.tick(t.with_types(&y), &mut *self.text, now);
        self.state.frame(&t, now)
    }
}
fn pane<'a>(d: &'a Declaration, key: &str) -> &'a DeclaredPane {
    let found = d.panes.iter().find(|p| p.key.0 == key);
    found.unwrap_or_else(|| panic!("no {key}"))
}
fn merge(d: &Declaration) -> f64 {
    d.panes[0].fusion.expect("in a group").merge
}

#[test]
fn a_group_at_rest_is_one_silhouette_with_each_pane_in_its_place() {
    let mut b = Bench::new();
    let d = b.show(&group("dots", 100., &["a"]), 0);
    assert_eq!(d.panes.len(), 2);
    assert!(!b.state.animating(), "it appears as it is");
    let (first, second) = (d.panes[0].fusion.unwrap(), d.panes[1].fusion.unwrap());
    assert_eq!(first, second);
    assert_ne!(first.group, 0);
    assert_eq!(
        (first.merge, first.spacing),
        (0., tokens().glass_group.spacing)
    );
    // Outside a group glass is as it was.
    let d = b.show(&capsule("alone", "x", 50.), 1);
    assert_eq!(d.panes[0].fusion, None);
}

#[test]
fn a_new_pane_comes_out_of_the_edge_of_the_one_beside_it() {
    let mut b = Bench::new();
    b.show(&group("dots", 100., &[]), 0);
    let d = b.show(&group("dots", 100., &["a"]), 10);
    let (host, chip) = (pane(&d, "capsule").pane, pane(&d, "a").pane);
    assert_eq!(chip.x + chip.width, host.x + host.width, "within its end");
    let d = b.tick(10 + 210);
    let half = pane(&d, "a").pane;
    assert!(half.x > chip.x && half.x < 108., "on its way: {}", half.x);
    assert_eq!(merge(&d), 1., "one shape while it travels");
    let d = b.tick(10 + 420);
    assert_eq!(pane(&d, "a").pane.x, 108.);
    assert_eq!(merge(&d), 0.);
    assert!(!b.state.animating(), "it ends");
}

#[test]
fn a_pane_that_leaves_goes_back_into_the_one_that_stays() {
    let mut b = Bench::new();
    b.show(&group("dots", 100., &["a"]), 0);
    let d = b.show(&group("dots", 100., &[]), 10);
    assert_eq!(pane(&d, "a").pane.x, 108., "still where it was");
    assert!(b.state.placed().iter().all(|p| p.key.0 != "a"));
    let d = b.tick(10 + 200);
    let x = pane(&d, "a").pane.x;
    assert!(x > 68. && x < 108., "on its way: {x}");
    let d = b.tick(10 + 420);
    assert_eq!(d.panes.len(), 1);
}

#[test]
fn a_change_of_what_it_shows_grows_the_capsule_and_brings_the_new_content_in() {
    let mut b = Bench::new();
    b.show(&group("dots", 100., &["a"]), 0);
    b.show(&group("song", 200., &["a"]), 10);
    let alpha = |b: &Bench, k: &str| {
        let p = b.state.placed().iter().find(|p| p.key.0 == k);
        p.unwrap().alpha
    };
    assert_eq!(alpha(&b, "capsule/song"), 0.);
    assert_eq!(alpha(&b, "a/glyph"), 1., "what stays does not blink");
    let d = b.tick(10 + 150);
    let w = pane(&d, "capsule").pane.width;
    assert!(w > 100. && w < 200., "{w}");
    let song = b.state.placed().iter().find(|p| p.key.0 == "capsule/song");
    let v = song.unwrap().visible().unwrap();
    assert!(v[0] >= 0. && v[2] <= w + 1e-6, "cut at the glass: {v:?}");
    b.tick(10 + 420);
    assert_eq!(alpha(&b, "capsule/song"), 1.);
}

#[test]
fn a_rebuild_midway_goes_on_and_a_second_change_does_not_break_the_join() {
    let mut b = Bench::new();
    b.show(&group("dots", 100., &["a"]), 0);
    b.show(&group("song", 200., &["a"]), 10);
    let before = pane(&b.tick(200), "capsule").pane;
    let same = b.show(&group("song", 200., &["a"]), 200);
    assert_eq!(pane(&same, "capsule").pane.width, before.width);
    let parting = b.tick(10 + 360);
    let had = merge(&parting);
    assert!(had > 0. && had < 1.);
    let again = b.show(&group("dots", 100., &["a"]), 10 + 360);
    assert!((merge(&again) - had).abs() < 0.02);
    assert!(merge(&b.tick(10 + 400)) > had, "rising again");
}

#[test]
fn a_group_over_content_goes_on_one_layer_that_holds_it_as_it_moves() {
    let over = |chips: &[&str]| -> Node {
        Frame::new("card", Corner::Fixed(8), group("dots", 100., chips)).into()
    };
    let mut b = Bench::new();
    b.show(&over(&["a"]), 0);
    let key = Key::from("island");
    assert_eq!(b.state.over_panes(), vec![key.clone()]);
    b.state.set_over([key.clone()].into());
    let d = b.show(&over(&[]), 10);
    assert!(d.panes.is_empty(), "none of it is the surface's");
    let glass = b.state.over_glass(&key).unwrap();
    assert_eq!(
        glass.panes.len(),
        2,
        "the one that leaves is on the layer too"
    );
    let (rect, _) = b.state.over_rect(&key).unwrap();
    assert!(rect[2] >= 140., "{rect:?}");
}

#[test]
fn a_group_goes_with_the_page_that_moves_it_and_its_change_goes_on() {
    let page = |above: f64, chips: &[&str]| -> Node {
        let up = Spacer::new("up").width(10.).height(above);
        // In a page: outside one the spacer takes the height that is left.
        let col = Column::new("col", vec![up.into(), group("dots", 100., chips)]);
        Scroll::new("page", col).into()
    };
    let mut b = Bench::new();
    b.show(&page(0., &["a"]), 0);
    let d = b.show(&page(20., &["a"]), 10);
    assert_eq!(pane(&d, "a").pane.y, 20.);
    assert!(!b.state.animating(), "nothing of it changed");
    b.show(&page(20., &["a", "b"]), 20);
    let x = pane(&b.tick(120), "b").pane.x;
    let d = b.show(&page(0., &["a", "b"]), 120);
    let on = pane(&d, "b").pane;
    assert_eq!((on.x, on.y), (x, 0.), "still on its way, in its new place");
}

#[test]
fn a_scrolled_page_takes_its_group_with_it() {
    let page = |shows: &str| -> Node {
        let tall = |k: &str| Node::from(Spacer::new(k).width(10.).height(200.));
        let col = Column::new(
            "col",
            vec![tall("up"), group(shows, 100., &["a"]), tall("down")],
        );
        Scroll::new("page", col).into()
    };
    let mut b = Bench::new();
    b.show(&page("dots"), 0);
    b.state
        .scroll_region(&"page".into(), ScrollBy::Pixels(180.));
    let at = pane(&b.tick(5), "a").pane.y;
    assert!(at < 60., "scrolled to it: {at}");
    let d = b.show(&page("dots"), 10);
    assert_eq!(pane(&d, "a").pane.y, at, "nothing of it changed");
    let d = b.show(&page("song"), 20);
    assert_eq!(pane(&d, "a").pane.y, at, "it changes where it is");
}

#[test]
fn reduced_motion_lands_at_once() {
    let mut b = Bench::new();
    b.state.set_reduced_motion(true);
    b.show(&group("dots", 100., &["a"]), 0);
    let d = b.show(&group("song", 200., &[]), 10);
    assert_eq!(d.panes.len(), 1);
    assert_eq!(pane(&d, "capsule").pane.width, 200.);
    assert_eq!(merge(&d), 0.);
    assert!(!b.state.animating());
}
