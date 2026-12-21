// SPDX-License-Identifier: GPL-3.0-or-later
//! Offline map. Painting and picking share the projection and polygon rings.
use super::{
    i18n::{t, tf},
    region::{COUNTRIES, Zone},
};
use nk::{DrawingInput, Node, Type, Weight, WindowStyle, prelude::*};
use std::{cell::RefCell, rc::Rc, sync::LazyLock, time::Instant};

pub type Place = (usize, usize);
type Point = (f64, f64);
fn zone((i, n): Place) -> &'static Zone {
    &COUNTRIES[i].zones[n]
}
/// A Chinese or Japanese letter takes the room of two.
fn text_width(text: &str, letter: f64) -> f64 {
    let wide = |c| matches!(c, '\u{2E80}'..='\u{FFEF}');
    let units: usize = text.chars().map(|c| 1 + usize::from(wide(c))).sum();
    units as f64 * letter
}
pub fn name(p: Place) -> String {
    format!("{} · {}", COUNTRIES[p.0].name(), zone(p).label())
}

struct Shape {
    country: Option<usize>,
    rings: Vec<Vec<Point>>,
    bounds: [f64; 4],
}
static LAND: LazyLock<Vec<Shape>> = LazyLock::new(|| {
    include_str!("../data/countries.txt")
        .lines()
        .map(|line| {
            let mut fields = line.split(';');
            let code = fields.next().unwrap();
            let mut bounds = [180., 90., -180., -90.];
            let rings = fields
                .map(|ring| {
                    ring.split_whitespace()
                        .map(|p| {
                            let (x, y) = p.split_once(',').unwrap();
                            let x = x.parse::<f64>().unwrap() / 100.;
                            let y = y.parse::<f64>().unwrap() / 100.;
                            bounds = [
                                x.min(bounds[0]),
                                y.min(bounds[1]),
                                x.max(bounds[2]),
                                y.max(bounds[3]),
                            ];
                            (x, y)
                        })
                        .collect()
                })
                .collect();
            Shape {
                country: COUNTRIES.iter().position(|c| c.code == code),
                bounds,
                rings,
            }
        })
        .collect()
});

// Keep one label per country, even for an archipelago.
static LABELS: LazyLock<Vec<Option<[f64; 4]>>> = LazyLock::new(|| {
    let mut bounds = vec![None; COUNTRIES.len()];
    let mut areas = vec![0.; COUNTRIES.len()];
    for shape in LAND.iter() {
        let Some(i) = shape.country else { continue };
        let [l, b, r, t] = shape.bounds;
        let area = (r - l) * (t - b);
        if area > areas[i] {
            areas[i] = area;
            bounds[i] = Some(shape.bounds);
        }
    }
    bounds
});

fn pick((x, y): Point) -> Option<Place> {
    LAND.iter().rev().find_map(|s| {
        let [w, b, e, t] = s.bounds;
        if x < w || x > e || y < b || y > t {
            return None;
        }
        let mut inside = false;
        for edge in s.rings.iter().flat_map(|r| r.windows(2)) {
            let ((a, b), (c, d)) = (edge[0], edge[1]);
            if (b > y) != (d > y) && x < a + (c - a) * (y - b) / (d - b) {
                inside = !inside;
            }
        }
        if !inside {
            return None;
        }
        let i = s.country?;
        // A detached island may use a different clock (e.g. the Canaries).
        // Reference points are suggestions, never legal timezone boundaries.
        let n = if LABELS[i] == Some(s.bounds) {
            0
        } else {
            let distance = |z: &Zone| (z.lon - x).hypot(z.lat - y);
            COUNTRIES[i]
                .zones
                .iter()
                .enumerate()
                .min_by(|(_, a), (_, b)| distance(a).total_cmp(&distance(b)))
                .map_or(0, |(n, _)| n)
        };
        Some((i, n))
    })
}
const ASPECT: f64 = 1.24;
#[derive(Clone, Copy, Debug, PartialEq)]
struct Camera {
    x: f64,
    y: f64,
    scale: f64,
}
impl Camera {
    fn city(p: Place, h: f64) -> Self {
        let z = zone(p);
        Self {
            x: z.lon,
            y: z.lat - 1.8,
            scale: h / 37.,
        }
    }
    fn world((w, h): Point) -> Self {
        Self {
            x: 0.,
            y: 0.,
            scale: (w / 360.).min(h / (180. * ASPECT)),
        }
    }
    fn project(self, (x, y): Point, (w, h): Point) -> Point {
        (
            w / 2. + (x - self.x) * self.scale,
            h / 2. - (y - self.y) * self.scale * ASPECT,
        )
    }
    fn geo(self, (x, y): Point, (w, h): Point) -> Point {
        (
            self.x + (x - w / 2.) / self.scale,
            self.y - (y - h / 2.) / self.scale / ASPECT,
        )
    }
    fn shift(&mut self, dx: f64, dy: f64) {
        self.x = (self.x - dx / self.scale).clamp(-180., 180.);
        self.y = (self.y + dy / self.scale / ASPECT).clamp(-90., 90.);
    }
    fn zoom(&mut self, factor: f64, at: Point, size: Point) {
        let anchor = self.geo(at, size);
        self.scale = (self.scale * factor).clamp(Self::world(size).scale, 200.);
        let (x, y) = self.project(anchor, size);
        self.shift(at.0 - x, at.1 - y);
    }
}
#[derive(Default)]
pub struct Atlas {
    pub room: Point,
    input: Rc<RefCell<Vec<DrawingInput>>>,
    camera: Option<Camera>,
    transition: Option<(Instant, Camera, Camera)>,
    pointer: Option<Point>,
    hover: Option<usize>,
    press: Option<(Point, Camera, bool)>,
}
impl Atlas {
    pub fn reset(&mut self) {
        *self = Self::default();
    }
    pub fn wide(&self) -> bool {
        self.room.0 >= 730.
    }
    pub fn large(&self) -> bool {
        self.room.0 >= 1200. && self.room.1 >= 850.
    }
    pub fn padding(&self) -> f64 {
        (28. + (self.room.0 - 850.) * 36. / 820.)
            .clamp(16., 64.)
            .round()
    }
    fn size(&self) -> Point {
        let (w, h) = self.room;
        // The extra height goes primarily to the map. Leave room for
        // the chrome, heading, two panels and their responsive spacing.
        let reserved = if self.wide() {
            401. + ((h - 680.) * 0.30).clamp(0., 120.)
        } else {
            575.
        };
        (
            (w - 2. * self.padding()).max(160.),
            (h - reserved).max(190.),
        )
    }
    fn current(&self, p: Place) -> Camera {
        self.camera
            .unwrap_or_else(|| Camera::city(p, self.size().1))
    }
    pub fn animating(&self) -> bool {
        self.transition.is_some()
    }
    pub fn center(&mut self, p: Place, reduced: bool) {
        let dest = Camera::city(p, self.size().1);
        self.move_to(dest, reduced);
    }
    fn move_to(&mut self, dest: Camera, reduced: bool) {
        self.transition = None;
        self.hover = None;
        self.press = None;
        if !reduced
            && let Some(from) = self.camera
            && from != dest
        {
            self.transition = Some((Instant::now(), from, dest));
        } else {
            self.camera = Some(dest);
        }
    }
    pub fn tool(&mut self, key: &str, p: Place, reduced: bool) {
        let size = self.size();
        let mut c = self.current(p);
        match key {
            "center" => return self.center(p, reduced),
            "world" => c = Camera::world(size),
            _ => c.zoom(
                if key == "closer" { 1.5 } else { 1. / 1.5 },
                (size.0 / 2., size.1 / 2.),
                size,
            ),
        }
        self.move_to(c, reduced);
    }
    pub fn update(
        &mut self,
        room: Point,
        p: Place,
        now: Instant,
        reduced: bool,
    ) -> (bool, Option<Place>) {
        let resize = self.room != room;
        let old = self.size();
        self.room = room;
        let size = self.size();
        let mut cam = self.current(p);
        if resize {
            if self.camera.is_none() || self.transition.is_some() {
                cam = Camera::city(p, size.1);
            } else if cam == Camera::world(old) {
                cam = Camera::world(size);
            } else {
                cam.scale = (cam.scale * size.1 / old.1).clamp(Camera::world(size).scale, 200.);
            }
            self.transition = None;
            self.press = None;
        }
        if let Some((start, a, b)) = self.transition {
            let t = if reduced {
                1.
            } else {
                (now.saturating_duration_since(start).as_secs_f64() / 0.32).min(1.)
            };
            let blend = |a: f64, b: f64| a + (b - a) * (1. - (1. - t).powi(3));
            cam = Camera {
                x: blend(a.x, b.x),
                y: blend(a.y, b.y),
                scale: blend(a.scale, b.scale),
            };
            if t >= 1. {
                self.transition = None;
                cam = b;
            }
        }
        let mut choice = None;
        let mut hover = self.hover;
        for event in self.input.borrow_mut().drain(..) {
            use DrawingInput::*;
            match event {
                Hover(x, y) => {
                    // Layout reconciliation can send Hover again at the same
                    // point. Skip another polygon search for a stationary map.
                    let moved = self.pointer.replace((x, y)) != Some((x, y));
                    if self.press.is_none()
                        && self.transition.is_none()
                        && (moved || resize || Some(cam) != self.camera)
                    {
                        hover = pick(cam.geo((x, y), size)).map(|p| p.0);
                    }
                }
                Leave => {
                    hover = None;
                    self.pointer = None;
                }
                Press(x, y) => {
                    self.transition = None;
                    self.press = Some(((x, y), cam, false));
                }
                Drag(x, y) => {
                    if let Some(((a, b), start, moved)) = &mut self.press
                        && (*moved || (x - *a).hypot(y - *b) > 3.)
                    {
                        *moved = true;
                        cam = *start;
                        cam.shift(x - *a, y - *b);
                        hover = None;
                    }
                }
                Release(x, y) => {
                    if let Some(((a, b), _, false)) = self.press.take()
                        && (x - a).hypot(y - b) <= 3.
                        && x >= 0.
                        && y >= 0.
                        && x < size.0
                        && y < size.1
                    {
                        choice = pick(cam.geo((x, y), size));
                    }
                }
                Scroll(d) => {
                    if let Some(at) = self.pointer {
                        self.transition = None;
                        self.press = None;
                        cam.zoom((-d * 0.006).clamp(-1., 1.).exp(), at, size);
                        hover = pick(cam.geo(at, size)).map(|p| p.0);
                    }
                }
            }
        }
        let changed = resize || Some(cam) != self.camera || hover != self.hover;
        self.camera = Some(cam);
        self.hover = hover;
        (changed, choice)
    }
    pub fn view(&self, look: &WindowStyle, p: Place) -> Node {
        let size = self.size();
        let cam = self.current(p);
        let hover = self.hover;
        let events = self.input.clone();
        let dark = look.dark;
        let z = zone(p);
        let (x, y) = cam.project((z.lon, z.lat), size);
        let label = z.label();
        let badge_width = (text_width(label, 8.5) + 24.).min(size.0);
        let badge_x = (x - badge_width / 2.).clamp(0., size.0 - badge_width);
        let show_label = x > 40. && x < size.0 - 40. && y > 46. && y < size.1;
        let surface = if dark {
            nk_render::Color::BLACK
        } else {
            nk_render::Color::WHITE
        };
        let area = nk::DrawingArea::painted(
            "land",
            tf("map", &[("place", &name(p))]),
            size,
            move |canvas, f| {
                let (ox, oy) = f.origin;
                let rect = nk_text::Rect {
                    x: ox as f32,
                    y: oy as f32,
                    width: size.0 as f32,
                    height: size.1 as f32,
                };
                canvas.clip_rounded_rect(rect, 18.);
                let ink = f.ink;
                let sea = ink.primary.with_alpha(if dark { 0.05 } else { 0.09 });
                canvas.rect(rect, sea);
                let (west, north) = cam.geo((0., 0.), size);
                let (east, south) = cam.geo(size, size);
                for shape in LAND.iter() {
                    let [l, b, r, t] = shape.bounds;
                    if l > east || r < west || b > north || t < south {
                        continue;
                    }
                    let color = if shape.country == Some(p.0) {
                        ink.accent
                    } else if hover.is_some() && shape.country == hover {
                        ink.primary.with_alpha(0.39)
                    } else if dark {
                        ink.primary.with_alpha(0.17)
                    } else {
                        nk_render::Color::WHITE
                    };
                    let rings: Vec<Vec<_>> = shape
                        .rings
                        .iter()
                        .map(|ring| {
                            ring.iter()
                                .map(|&pt| {
                                    let (u, v) = cam.project(pt, size);
                                    (ox + u, oy + v)
                                })
                                .collect()
                        })
                        .collect();
                    canvas.polygon(&rings, color);
                    for ring in rings {
                        canvas.polyline(
                            &ring,
                            0.8,
                            if dark {
                                nk_render::Color::BLACK.with_alpha(0.36)
                            } else {
                                ink.dim.with_alpha(0.36)
                            },
                        );
                    }
                }
                let point = (ox + x, oy + y);
                canvas.dot(point, 27., ink.accent.with_alpha(0.25));
                canvas.dot(point, 16., ink.accent_fg);
                canvas.dot(point, 12., ink.accent);
                if show_label {
                    canvas.rounded_rect(
                        nk_text::Rect {
                            x: (ox + badge_x) as f32,
                            y: (oy + y - 45.) as f32,
                            width: badge_width as f32,
                            height: 28.,
                        },
                        11.,
                        surface.with_alpha(if dark { 0.78 } else { 0.96 }),
                    );
                }
                // Keep the tool icons legible when panning over a border.
                for (offset, height) in [(12., 76.), (92., 36.)] {
                    canvas.rounded_rect(
                        nk_text::Rect {
                            x: (ox + size.0 - 50.) as f32,
                            y: (oy + offset) as f32,
                            width: 38.,
                            height,
                        },
                        12.,
                        surface.with_alpha(if dark { 0.6 } else { 0.96 }),
                    );
                }
                canvas.pop_clip();
            },
        )
        .cursors(
            if hover.is_some() {
                nk::CursorShape::Pointer
            } else {
                nk::CursorShape::Grab
            },
            nk::CursorShape::Grabbing,
        )
        .on_input(move |e| events.borrow_mut().push(e));
        let mut map = nk::Overlay::new("atlas", area);
        let style = look.types.style(Type::Small, Weight::Medium);
        if show_label {
            map = map.layer_at(
                badge_x,
                y - 45.,
                nk::Row::new(
                    "city-row",
                    vec![nk::Label::new("city", label, style.clone()).into()],
                )
                .justify(nk::Justify::Center)
                .align(nk::Align::Center)
                .width(badge_width)
                .height(28.),
            );
        }
        let mut taken = vec![(x, y - 20., badge_width + 18.), (size.0 - 29., 47., 42.)];
        if let Some(i) = hover
            && i != p.0
        {
            map = map.layer_at(
                12.,
                12.,
                nk::Group::new(
                    "hover-bg",
                    nk::Row::new(
                        "hover-row",
                        vec![
                            nk::Label::new("hover-name", COUNTRIES[i].name(), style.clone()).into(),
                        ],
                    )
                    .padding(nk::Padding::symmetric(nk::Space::S2, nk::Space::S3)),
                ),
            );
            taken.push((90., 30., 180.));
        }
        if cam.scale > 4. {
            let (u, v) = cam.project((-33., 39.), size);
            if u > 80. && u < size.0 - 150. && v > 45. && v < size.1 - 60. && (u - x).abs() > 125. {
                map = map.layer_at(
                    u - 65.,
                    v - 9.,
                    nk::Label::new("ocean", t("map.ocean"), style.clone()).ink(nk::Ink::Secondary),
                );
            }
        }
        for (i, c) in COUNTRIES.iter().enumerate() {
            if i == p.0 || cam.scale < 5. {
                continue;
            }
            let Some([l, b, r, t]) = LABELS[i] else {
                continue;
            };
            let w = text_width(c.name(), 7.) + 12.;
            if (r - l) * cam.scale < w * 0.78 || (t - b) * cam.scale < 24. {
                continue;
            }
            let anchor = match c.code {
                "MA" => (-6., 32.),
                "IT" => (12.6, 42.),
                "GB" => (-3., 55.),
                "NO" => (9., 62.),
                _ => ((l + r) / 2., (b + t) / 2.),
            };
            let (u, v) = cam.project(anchor, size);
            if u < w / 2.
                || u > size.0 - w / 2.
                || v < 14.
                || v > size.1 - 20.
                || u > size.0 - 70. && v < 150.
                || v > size.1 - 60. && u < 220.
                || taken
                    .iter()
                    .any(|&(a, b, d)| (a - u).abs() < (d + w) / 2. && (b - v).abs() < 32.)
            {
                continue;
            }
            taken.push((u, v, w));
            map = map.layer_at(
                u - w / 2.,
                v - 9.,
                nk::Row::new(
                    format!("text/{i}"),
                    vec![
                        nk::Label::new(format!("country/{i}"), c.name(), style.clone())
                            .ink(nk::Ink::Secondary)
                            .into(),
                    ],
                )
                .width(w)
                .justify(nk::Justify::Center),
            );
        }
        let tools = [
            ("closer", "nd-zoom-in", t("map.closer")),
            ("farther", "nd-zoom-out", t("map.farther")),
            ("world", "nd-globe", t("map.world")),
        ]
        .map(|(key, icon, hint)| {
            nk::Button::with_child(
                key,
                hint,
                key,
                nk::Row::new(
                    format!("{key}/row"),
                    vec![nk::Image::new(format!("{key}/icon"), icon, look.frame.icon).into()],
                )
                .align(nk::Align::Center)
                .justify(nk::Justify::Center),
            )
            .width(38.)
            .height(36.)
            .tooltip(hint)
            .into()
        });
        map.layer(
            nk::Align::End,
            nk::Align::Start,
            nk::Padding::all(nk::Space::S3),
            nk::Column::new("tools", tools.into()).gap(nk::Space::S1),
        )
        .layer(
            nk::Align::Start,
            nk::Align::End,
            nk::Padding::all(nk::Space::S3),
            nk::Button::new(
                "center",
                format!(
                    "{}   ·   {}",
                    COUNTRIES[p.0].name(),
                    z.time(jiff::Timestamp::now())
                ),
                "center",
                style,
            )
            .tooltip(t("map.center")),
        )
        .into()
    }
}

#[cfg(test)]
mod tests {
    use super::super::region::find;
    use super::*;
    use DrawingInput::*;

    #[test]
    fn polygons_match_countries_islands_holes_and_ocean() {
        for (pt, code) in [
            ((-3.68, 40.4), "ES"),
            ((-15.55, 27.97), "ES"),
            ((2., 47.), "FR"),
            ((28.3, -29.5), "LS"),
            ((-99.15, 19.4), "MX"),
            ((139.7, 35.7), "JP"),
        ] {
            assert_eq!(pick(pt).map(|(i, _)| COUNTRIES[i].code), Some(code));
        }
        assert_eq!(pick((-30., 39.)), None);
        assert_eq!(pick((-15.55, 27.97)), find("Atlantic/Canary"));
    }
    #[test]
    fn wheel_keeps_the_geographic_anchor() {
        let size = (794., 279.);
        let at = (92., 155.);
        let mut c = Camera::city(find("Europe/Madrid").unwrap(), size.1);
        let point = c.geo(at, size);
        c.zoom(2., at, size);
        let (x, y) = c.project(point, size);
        assert!((x - at.0).hypot(y - at.1) < 1e-8);
    }
    #[test]
    fn click_selects_drag_only_pans_and_resize_grows_the_map() {
        let mut a = Atlas::default();
        let p = find("Europe/Madrid").unwrap();
        let now = Instant::now();
        let room = (850., 680.);
        a.update(room, p, now, true);
        assert_eq!(a.size(), (794., 279.));
        let (x, y) = a.current(p).project((2., 47.), a.size());
        a.input.borrow_mut().extend([Press(x, y), Release(x, y)]);
        assert_eq!(a.update(room, p, now, true).1, find("Europe/Paris"));
        a.input
            .borrow_mut()
            .extend([Press(x, y), Drag(x + 30., y), Release(x, y)]);
        assert_eq!(a.update(room, p, now, true).1, None);
        assert!(a.current(p).x < zone(p).lon);
        a.tool("world", p, true);
        a.update((1670., 1080.), p, now, true);
        assert_eq!(a.size(), (1542., 559.));
        assert_eq!(a.current(p), Camera::world(a.size()));
        a.tool("center", p, false);
        assert!(a.animating());
        a.update(a.room, p, now, true);
        assert!(!a.animating());
        assert_eq!(a.current(p), Camera::city(p, 559.));
        a.update((659., 710.), p, now, true);
        assert!(!a.wide());
    }
}
