// SPDX-License-Identifier: LGPL-3.0-or-later
//! The outlines a map draws and picks, and where it is looking from. Painting and picking go
//! through the same `Lens`, so what lies under the pointer is what was drawn there.
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    sync::{Arc, OnceLock},
};

/// Degrees of longitude and latitude, or logical pixels.
pub(super) type Point = (f64, f64);
type Ring = Vec<Point>;

/// A degree of latitude is drawn this much taller than one of longitude: the middle
/// latitudes, where most places are, keep their shapes.
const ASPECT: f64 = 1.24;

/// One piece of land: a ring round it, then a ring round each hole in it, in degrees of
/// longitude and latitude. An archipelago is one shape for each island, all of one `area`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MapShape {
    /// The area it belongs to, by the identifier the app knows it by. None: land that is
    /// drawn and cannot be chosen.
    pub area: Option<String>,
    pub rings: Vec<Vec<(f64, f64)>>,
}

pub(super) struct Land {
    pub shape: MapShape,
    /// West, south, east, north.
    pub bounds: [f64; 4],
}
impl Land {
    fn new(mut shape: MapShape) -> Option<Self> {
        shape
            .rings
            .retain(|r| r.len() > 2 && r.iter().all(|p| p.0.is_finite() && p.1.is_finite()));
        let mut b = [f64::MAX, f64::MAX, f64::MIN, f64::MIN];
        for &(x, y) in shape.rings.first()? {
            b = [b[0].min(x), b[1].min(y), b[2].max(x), b[3].max(y)];
        }
        Some(Self { shape, bounds: b })
    }
    fn extent(&self) -> f64 {
        (self.bounds[2] - self.bounds[0]) * (self.bounds[3] - self.bounds[1])
    }
    fn holds(&self, (x, y): Point) -> bool {
        let [w, s, e, n] = self.bounds;
        if x < w || x > e || y < s || y > n {
            return false;
        }
        let mut inside = false;
        for ((ax, ay), (bx, by)) in edges(&self.shape.rings) {
            if (ay > y) != (by > y) && x < ax + (bx - ax) * (y - ay) / (by - ay) {
                inside = !inside;
            }
        }
        inside
    }
    /// How far inside its coast `p` is: negative outside.
    fn depth(&self, p: Point) -> f64 {
        let near = edges(&self.shape.rings)
            .map(|(a, b)| to_edge(p, a, b))
            .fold(f64::MAX, f64::min);
        if self.holds(p) { near } else { -near }
    }
    /// The middle of its widest part, where a name reads as its own: the centre of the
    /// largest circle inside it, found on a grid refined round its best points. The centre of
    /// its bounds can lie at sea (Norway, Italy, Croatia).
    fn heart(&self) -> Point {
        // A coast of thousands of points has the same middle as one of a few hundred.
        const POINTS: usize = 300;
        let thin = |ring: &Ring| {
            let every = ring.len().div_ceil(POINTS);
            ring.iter().copied().step_by(every).collect::<Ring>()
        };
        let rings: Vec<Ring> = self.shape.rings.iter().map(thin).collect();
        let coarse = Self {
            shape: MapShape { area: None, rings },
            bounds: self.bounds,
        };
        let heart = coarse.widest();
        if self.holds(heart) {
            heart
        } else {
            self.widest()
        }
    }
    fn widest(&self) -> Point {
        let [w, s, e, n] = self.bounds;
        let mut best = ((w + e) / 2., (s + n) / 2.);
        let mut depth = self.depth(best);
        let mut around = best;
        let mut half = ((e - w) / 2., (n - s) / 2.);
        const CELLS: i32 = 6;
        for _ in 0..4 {
            for i in -CELLS..=CELLS {
                for j in -CELLS..=CELLS {
                    let at = |c: i32, half: f64| half * f64::from(c) / f64::from(CELLS);
                    let p = (around.0 + at(i, half.0), around.1 + at(j, half.1));
                    let d = self.depth(p);
                    if d > depth {
                        (best, depth) = (p, d);
                    }
                }
            }
            around = best;
            half = (half.0 / 4., half.1 / 4.);
        }
        best
    }
}
fn edges(rings: &[Ring]) -> impl Iterator<Item = (Point, Point)> + '_ {
    rings
        .iter()
        .flat_map(|r| r.iter().copied().zip(r.iter().copied().cycle().skip(1)))
}
fn to_edge(p: Point, a: Point, b: Point) -> f64 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let long = dx * dx + dy * dy;
    let t = if long > 0. {
        (((p.0 - a.0) * dx + (p.1 - a.1) * dy) / long).clamp(0., 1.)
    } else {
        0.
    };
    (p.0 - a.0 - t * dx).hypot(p.1 - a.1 - t * dy)
}

struct Area {
    /// Its largest piece: the one that carries its name.
    main: usize,
    heart: OnceLock<Point>,
}
#[derive(Default)]
struct Atlas {
    land: Vec<Land>,
    areas: BTreeMap<String, Area>,
}

/// The outlines a map draws, shared: a view built again holds the same ones, never a copy.
/// `nk-world` has the countries of the world; an app can bring its own.
#[derive(Clone, Default)]
pub struct MapShapes(Arc<Atlas>);

impl MapShapes {
    pub fn new(shapes: impl IntoIterator<Item = MapShape>) -> Self {
        let land: Vec<Land> = shapes.into_iter().filter_map(Land::new).collect();
        let mut areas: BTreeMap<String, Area> = BTreeMap::new();
        for (i, l) in land.iter().enumerate() {
            let Some(id) = &l.shape.area else { continue };
            let area = areas.entry(id.clone()).or_insert(Area {
                main: i,
                heart: OnceLock::new(),
            });
            if l.extent() > land[area.main].extent() {
                area.main = i;
            }
        }
        Self(Arc::new(Atlas { land, areas }))
    }
    /// The areas' identifiers, in order.
    pub fn areas(&self) -> impl Iterator<Item = &str> {
        self.0.areas.keys().map(String::as_str)
    }
    /// The area at a place, by its longitude and latitude.
    pub fn at(&self, longitude: f64, latitude: f64) -> Option<&str> {
        let p = (longitude, latitude);
        // The last drawn is the one on top: a small area inside a larger one.
        let land = self.0.land.iter().rev().find(|l| l.holds(p))?;
        land.shape.area.as_deref()
    }
    /// The middle of an area, by longitude and latitude: a point inside it.
    pub fn center(&self, area: &str) -> Option<(f64, f64)> {
        let a = self.0.areas.get(area)?;
        Some(*a.heart.get_or_init(|| self.0.land[a.main].heart()))
    }
    /// Whether a place lies on its area's largest piece, not on an island or an exclave of it:
    /// an app may answer differently there (the Canaries keep another time than Madrid).
    pub fn mainland(&self, longitude: f64, latitude: f64) -> bool {
        self.at(longitude, latitude)
            .and_then(|id| self.0.areas.get(id))
            .is_some_and(|a| self.0.land[a.main].holds((longitude, latitude)))
    }
    pub(super) fn land(&self) -> &[Land] {
        &self.0.land
    }
    /// The bounds of the piece that carries an area's name.
    pub(super) fn main(&self, area: &str) -> Option<[f64; 4]> {
        Some(self.0.land[self.0.areas.get(area)?.main].bounds)
    }
    /// The area under a point on screen. An island smaller than the pointer's reach is
    /// taken from beside it, and only where there is nothing else.
    pub(super) fn under(&self, lens: &Lens, at: Point) -> Option<&str> {
        const REACH: f64 = 10.;
        let (lon, lat) = lens.place(at);
        if self.0.land.iter().any(|l| l.holds((lon, lat))) {
            return self.at(lon, lat);
        }
        self.0
            .land
            .iter()
            .filter_map(|l| {
                let id = l.shape.area.as_deref()?;
                let [w, s, e, n] = l.bounds;
                let (a, b) = (lens.point((w, n)), lens.point((e, s)));
                let small = b.0 - a.0 < REACH && b.1 - a.1 < REACH;
                let away = ((a.0 + b.0) / 2. - at.0).hypot((a.1 + b.1) / 2. - at.1);
                (small && away <= REACH).then_some((away, id))
            })
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, id)| id)
    }
}
impl PartialEq for MapShapes {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}
impl std::fmt::Debug for MapShapes {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "MapShapes({} areas)", self.0.areas.len())
    }
}

/// Where a map looks: the place at its middle and how close, in times the whole world's size.
/// Independent of the map's size, so a window that grows keeps the place and shows more.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct MapView {
    pub longitude: f64,
    pub latitude: f64,
    pub zoom: f64,
}
impl MapView {
    pub const WORLD: Self = Self {
        longitude: 0.,
        latitude: 0.,
        zoom: 1.,
    };
    /// Part of the way to `to`: the zoom by proportion, so it closes in evenly.
    pub(super) fn towards(self, to: Self, t: f64) -> Self {
        let mix = |a: f64, b: f64| a + (b - a) * t;
        Self {
            longitude: mix(self.longitude, to.longitude),
            latitude: mix(self.latitude, to.latitude),
            zoom: self.zoom * (to.zoom / self.zoom).powf(t),
        }
    }
}

/// A view on a map of a given size: places to points and back.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Lens {
    pub view: MapView,
    pub size: Point,
}
impl Lens {
    /// `view` kept to the world: no closer than `most`, no farther than the whole of it, and
    /// never past an edge that the map could fill.
    pub fn new(view: MapView, size: Point, most: f64) -> Self {
        let sane = |v: f64, or: f64| if v.is_finite() { v } else { or };
        let mut lens = Self {
            view: MapView {
                zoom: sane(view.zoom, 1.).clamp(1., most.max(1.)),
                ..view
            },
            size: (size.0.max(1.), size.1.max(1.)),
        };
        let (w, h) = lens.size;
        let x = (180. - w / 2. / lens.scale()).max(0.);
        let y = (90. - h / 2. / lens.scale() / ASPECT).max(0.);
        lens.view.longitude = sane(view.longitude, 0.).clamp(-x, x);
        lens.view.latitude = sane(view.latitude, 0.).clamp(-y, y);
        lens
    }
    /// Logical pixels to a degree of longitude.
    pub fn scale(&self) -> f64 {
        let (w, h) = self.size;
        (w / 360.).min(h / (180. * ASPECT)) * self.view.zoom
    }
    pub fn point(&self, (x, y): Point) -> Point {
        let k = self.scale();
        (
            self.size.0 / 2. + (x - self.view.longitude) * k,
            self.size.1 / 2. - (y - self.view.latitude) * k * ASPECT,
        )
    }
    pub fn place(&self, (x, y): Point) -> Point {
        let k = self.scale();
        (
            self.view.longitude + (x - self.size.0 / 2.) / k,
            self.view.latitude - (y - self.size.1 / 2.) / k / ASPECT,
        )
    }
    /// The view after the map is pulled by `(dx, dy)` pixels.
    pub fn pulled(&self, dx: f64, dy: f64) -> MapView {
        let k = self.scale();
        MapView {
            longitude: self.view.longitude - dx / k,
            latitude: self.view.latitude + dy / k / ASPECT,
            ..self.view
        }
    }
    /// The view `factor` times closer, the place under `at` staying there.
    pub fn zoomed(&self, factor: f64, at: Point, most: f64) -> MapView {
        let held = self.place(at);
        let zoom = (self.view.zoom * factor).clamp(1., most.max(1.));
        let closer = Self {
            view: MapView { zoom, ..self.view },
            ..*self
        };
        let now = closer.point(held);
        closer.pulled(at.0 - now.0, at.1 - now.1)
    }
}
