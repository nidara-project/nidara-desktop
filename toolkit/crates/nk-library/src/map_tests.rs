// SPDX-License-Identifier: LGPL-3.0-or-later
//! `nk::Map`: what a click, a drag, the wheel, the keys and its buttons do, and that a page
//! keeps its wheel when the map has no more to give.
use crate::*;
use nk_view::{testing::*, *};
use std::time::{Duration, Instant};

fn square(area: &str, x: f64, y: f64, side: f64) -> MapShape {
    MapShape {
        area: Some(area.into()),
        rings: vec![vec![
            (x, y),
            (x + side, y),
            (x + side, y + side),
            (x, y + side),
            (x, y),
        ]],
    }
}
/// A west and an east, a hole in the west, an islet.
fn land() -> MapShapes {
    let mut west = square("W", -100., -30., 60.);
    west.rings.push(vec![
        (-80., -10.),
        (-60., -10.),
        (-60., 10.),
        (-80., 10.),
        (-80., -10.),
    ]);
    MapShapes::new([west, square("E", 20., -30., 60.), square("I", 0., 60., 0.5)])
}
struct Bench {
    text: nk_text::ParleyBackend,
    s: ViewState,
    map: Map,
    now: Instant,
}
impl Bench {
    fn new(f: impl FnOnce(Map) -> Map) -> Self {
        let labels = MapLabels {
            zoom_in: "Closer".into(),
            zoom_out: "Farther".into(),
            world: "World".into(),
        };
        let map = Map::new("map", "Map", "pick", land(), labels)
            .names([("W", "West"), ("E", "East")])
            .width(720.)
            .height(446.4);
        let mut b = Self {
            text: backend(),
            s: ViewState::new(1000),
            map: f(map),
            now: Instant::now(),
        };
        b.lay();
        b
    }
    fn lay(&mut self) {
        let view = Column::new("page", vec![self.map.clone().into()]).into();
        self.s.layout(
            &view,
            (720., 500.),
            1.,
            tokens().with_types(&types()),
            &mut self.text,
            self.now,
        );
    }
    /// Lets `ms` pass, a frame at a time.
    fn pass(&mut self, ms: u64) {
        for _ in 0..ms / 16 + 1 {
            self.now += Duration::from_millis(16);
            self.s
                .tick(tokens().with_types(&types()), &mut self.text, self.now);
        }
    }
    /// The point on the surface of a place seen with the whole world (2 pixels a degree).
    fn at(&self, x: f64, y: f64) -> (f64, f64) {
        let r = self.s.rect(&"map".into()).unwrap();
        (r[0] + 360. + 2. * x, r[1] + 223.2 - 2. * 1.24 * y)
    }
    fn click(&mut self, p: (f64, f64)) -> Option<MapPlace> {
        self.s.pointer_motion(p.0, p.1);
        self.s.button(true, self.now);
        place(self.s.button(false, self.now))
    }
    fn key(&mut self, k: KeyInput) -> Option<MapPlace> {
        let a = place(self.s.key(k));
        self.pass(400);
        a
    }
    fn typed(&mut self, text: &str) {
        self.s.key_event(&nk_wayland::Key {
            serial: None,
            sym: 0,
            text: text.into(),
            shift: false,
            ctrl: false,
            alt: false,
        });
        self.pass(400);
    }
    /// What a reader hears of the map itself.
    fn heard(&mut self) -> String {
        let tree = self
            .s
            .semantics(nk_a11y::Node::new(1, nk_a11y::Role::Window, "Test"), 2);
        let map = tree.nodes.values().find(|n| n.name == "Map").unwrap();
        assert_eq!(map.role, nk_a11y::Role::Image);
        map.description.clone()
    }
}
fn place(a: Option<Activated>) -> Option<MapPlace> {
    let a = a?;
    assert_eq!(a.action, "pick");
    match a.value {
        Some(v) => Some(v.as_custom::<MapPlace>().expect("a place").clone()),
        None => panic!("no place"),
    }
}

#[test]
fn a_click_chooses_the_area_and_the_point_in_it() {
    let mut b = Bench::new(|m| m);
    let p = b.click(b.at(50., 10.)).unwrap();
    assert_eq!(p.area, "E");
    assert!(
        (p.longitude - 50.).abs() < 1. && (p.latitude - 10.).abs() < 1.,
        "{p:?}"
    );
    assert_eq!(b.click(b.at(-90., 0.)).unwrap().area, "W");
    // A hole is not the area round it, and the sea is nobody's.
    assert_eq!(b.click(b.at(-70., 0.)), None);
    assert_eq!(b.click(b.at(0., 0.)), None);
    // An islet of one pixel is taken from beside it.
    assert_eq!(b.click(b.at(2., 62.)).unwrap().area, "I");
}

#[test]
fn a_drag_moves_the_map_and_chooses_nothing() {
    let mut b = Bench::new(|m| {
        m.look_at(
            MapView {
                zoom: 4.,
                ..MapView::WORLD
            },
            0,
        )
    });
    let (x, y) = b.at(0., 0.);
    b.s.pointer_motion(x, y);
    b.s.button(true, b.now);
    // Eight pixels a degree: pulled 160 to the left, 20° east comes to the middle.
    b.s.pointer_motion(x - 160., y);
    b.pass(16);
    assert_eq!(place(b.s.button(false, b.now)), None);
    let p = b.click((x + 80., y)).unwrap();
    assert!(p.area == "E" && (p.longitude - 30.).abs() < 0.5, "{p:?}");
}

#[test]
fn the_wheel_zooms_round_the_pointer_and_leaves_the_page_its_own() {
    let mut b = Bench::new(|m| m);
    let p = b.at(50., 10.);
    b.s.pointer_motion(p.0, p.1);
    // Out of the whole world there is nowhere to go: the wheel is the page's.
    assert!(!b.s.scroll(ScrollBy::Pixels(100.)));
    for _ in 0..5 {
        assert!(b.s.scroll(ScrollBy::Pixels(-100.)));
        b.pass(16);
    }
    let q = b.click(p).unwrap();
    assert!(
        (q.longitude - 50.).abs() < 0.5 && (q.latitude - 10.).abs() < 0.5,
        "{q:?}"
    );
    let near = b.click((p.0 + 40., p.1)).unwrap();
    assert!(near.longitude - q.longitude < 5., "closer: {near:?}");
}

#[test]
fn the_keys_move_it_and_choose_what_is_in_the_middle() {
    let mut b = Bench::new(|m| m);
    b.s.key(KeyInput::Tab);
    assert_eq!(b.s.focus(), Some(&"map".into()));
    assert_eq!(b.key(KeyInput::Activate), None);
    assert_eq!(b.heard(), "");
    b.typed("+");
    b.typed("+");
    for _ in 0..3 {
        b.key(KeyInput::Right);
    }
    assert_eq!(b.heard(), "East");
    assert_eq!(b.key(KeyInput::Activate).unwrap().area, "E");
    b.key(KeyInput::Home);
    assert_eq!(b.heard(), "");
    // One stop: the buttons are the pointer's and a reader's.
    b.s.key(KeyInput::Tab);
    assert_eq!(b.s.focus(), Some(&"map".into()));
}

#[test]
fn it_glides_to_where_the_app_looks_and_jumps_with_reduced_motion() {
    let east = MapView {
        longitude: 50.,
        latitude: 0.,
        zoom: 6.,
    };
    let mut b = Bench::new(|m| m);
    b.map = b.map.clone().look_at(east, 0);
    b.lay();
    b.pass(100);
    assert!(b.s.animating());
    b.pass(400);
    assert!(!b.s.animating());
    let r = b.s.rect(&"map".into()).unwrap();
    let middle = (r[0] + r[2] / 2., r[1] + r[3] / 2.);
    assert!((b.click(middle).unwrap().longitude - 50.).abs() < 0.1);
    // The same place, asked again after the person moved it.
    b.s.respond(
        &"map".into(),
        nk_view::components::Request::Set(Value::custom(crate::components::map::MapMove::World)),
    );
    b.pass(400);
    assert_eq!(b.click(middle), None);
    b.s.set_reduced_motion(true);
    b.map = b.map.clone().look_at(east, 1);
    b.lay();
    b.pass(16);
    assert!(!b.s.animating());
    assert_eq!(b.click(middle).unwrap().area, "E");
}

#[test]
fn its_button_and_a_key_go_back_to_where_the_app_looks() {
    let east = MapView {
        longitude: 50.,
        latitude: 0.,
        zoom: 6.,
    };
    let mut b = Bench::new(|m| m.look_at(east, 0).back("East", "Back to the chosen place"));
    b.s.set_reduced_motion(true);
    let r = b.s.rect(&"map".into()).unwrap();
    let middle = (r[0] + r[2] / 2., r[1] + r[3] / 2.);
    let button = b.s.rect(&"map/back".into()).unwrap();
    assert!(button[0] < r[0] + 20. && button[1] + button[3] > r[1] + r[3] - 20.);
    let text = b.s.placed().iter().find(|p| p.key.0 == "map/back/text");
    let text = text.unwrap().rect;
    assert!(
        text[0] >= button[0] + 10. && text[2] + 20. <= button[2],
        "{text:?}"
    );
    for by_key in [false, true] {
        b.s.respond(
            &"map".into(),
            nk_view::components::Request::Set(Value::custom(
                crate::components::map::MapMove::World,
            )),
        );
        b.pass(16);
        assert_eq!(b.click(middle), None);
        if by_key {
            b.key(KeyInput::LineEnd);
        } else {
            // It chooses nothing under it.
            assert_eq!(b.click((button[0] + 5., button[1] + 5.)), None);
            for asked in b.s.take_host_requests() {
                if let HostRequest::Respond { owner, request } = asked {
                    b.s.respond(&owner, request);
                }
            }
        }
        b.pass(16);
        assert!(
            b.click(middle).is_some_and(|p| p.area == "E"),
            "by key: {by_key}"
        );
    }
}

#[test]
fn it_takes_nothing_while_disabled() {
    let mut b = Bench::new(|m| m.enabled(false));
    assert_eq!(b.click(b.at(50., 10.)), None);
    b.s.key(KeyInput::Tab);
    assert_eq!(b.s.focus(), None);
}

#[test]
fn the_chosen_area_is_in_the_accent_and_a_name_stays_on_its_land() {
    let mut b = Bench::new(|m| m.selected(Some("E")));
    let t = tokens();
    b.s.frame(&t, b.now);
    let mut glyphs = glyphs();
    let mut c = nk_render::Canvas::new(720, 500, 1.);
    b.s.paint_with_glyphs(&mut c, t.with_types(&types()), &mut glyphs, None, false)
        .unwrap();
    let px = c.finish();
    let blue = |(x, y): (f64, f64)| {
        let i = (y as usize * 720 + x as usize) * 4;
        // BGRA: the accent is #0088FF.
        px[i] == 255 && px[i + 1] == 136 && px[i + 2] == 0
    };
    assert!(blue(b.at(25., 25.)));
    assert!(!blue(b.at(-95., 25.)) && !blue(b.at(0., 0.)));
}
