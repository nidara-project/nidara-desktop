// SPDX-License-Identifier: GPL-3.0-or-later
//! Offline zoom. Each branch partitions the current set of IANA reference points.
//! A branch fits its own bounds so even neighbouring cities eventually separate.
use super::region::{COUNTRIES, Zone};
use nk::{Node, Type, Weight, WindowStyle, prelude::*};
use std::sync::LazyLock;

const W: f64 = 528.;
const H: f64 = 264.;
const HIT: f64 = 28.;
pub type Place = (usize, usize);
pub fn zone((i, n): Place) -> &'static Zone {
    &COUNTRIES[i].zones[n]
}
pub fn name(p: Place) -> String {
    format!("{} · {}", COUNTRIES[p.0].name, zone(p).label())
}

// Coast crossings from Natural Earth, stored in hundredths of a degree from 180°W.
static COASTS: LazyLock<Vec<Vec<u16>>> = LazyLock::new(|| {
    include_str!("../data/land.txt")
        .lines()
        .map(|line| {
            line.split_terminator(',')
                .map(|x| x.parse().unwrap())
                .collect()
        })
        .collect()
});
#[derive(Clone, Copy)]
pub struct Viewport {
    left: f64,
    top: f64,
    scale: f64,
}
impl Viewport {
    pub fn thumbnail(width: f64) -> Self {
        Self {
            left: -180.,
            top: 85.,
            scale: width / 360.,
        }
    }
    fn fit(points: &[Place]) -> Self {
        let (mut west, mut east, mut south, mut north) = (180_f64, -180_f64, 90_f64, -90_f64);
        for &p in points {
            let z = zone(p);
            west = west.min(z.lon);
            east = east.max(z.lon);
            south = south.min(z.lat);
            north = north.max(z.lat);
        }
        let scale = ((W - 2. * HIT) / (east - west)).min((H - 2. * HIT) / (north - south));
        Self {
            left: (west + east - W / scale) * 0.5,
            top: (north + south + H / scale) * 0.5,
            scale,
        }
    }
    fn contains_land(self, x: f64, y: f64) -> bool {
        let row = (90. - self.top + y / self.scale) * 4.;
        if !(0.0..720.).contains(&row) {
            return false;
        }
        let lon = ((self.left + x / self.scale + 180.).rem_euclid(360.) * 100.) as u16;
        COASTS[row as usize].partition_point(|&b| b <= lon) % 2 == 1
    }
    pub fn land(self, width: f64, height: f64, step: f64, title: String) -> nk::DrawingArea {
        nk::DrawingArea::painted("land", title, (width, height), move |canvas, f| {
            let size = step * 0.72;
            for row in 0..(height / step).round() as usize {
                for col in 0..(width / step).round() as usize {
                    let x = (col as f64 + 0.5) * step;
                    let y = (row as f64 + 0.5) * step;
                    if self.contains_land(x, y) {
                        canvas.rounded_rect(
                            nk_text::Rect {
                                x: (f.origin.0 + x - size / 2.) as f32,
                                y: (f.origin.1 + y - size / 2.) as f32,
                                width: size as f32,
                                height: size as f32,
                            },
                            size / 2.,
                            f.ink.disabled,
                        );
                    }
                }
            }
        })
    }
}
pub struct Pin {
    x: f64,
    y: f64,
    pub places: Vec<Place>,
}
pub struct Level {
    view: Viewport,
    pub pins: Vec<Pin>,
}
impl Level {
    pub fn world() -> Self {
        let all: Vec<_> = COUNTRIES
            .iter()
            .enumerate()
            .flat_map(|(i, c)| (0..c.zones.len()).map(move |n| (i, n)))
            .collect();
        Self::new(
            &all,
            Viewport {
                left: -180.,
                top: 90.,
                scale: W / 360.,
            },
        )
    }
    fn new(points: &[Place], view: Viewport) -> Self {
        let mut pins: Vec<Pin> = vec![];
        for &p in points {
            let z = zone(p);
            let x = ((z.lon - view.left) * view.scale).clamp(HIT / 2., W - HIT / 2.);
            let y = ((view.top - z.lat) * view.scale).clamp(HIT / 2., H - HIT / 2.);
            if let Some(pin) = pins
                .iter_mut()
                .filter(|a| (a.x - x).abs() < HIT && (a.y - y).abs() < HIT)
                .min_by(|a, b| {
                    (a.x - x)
                        .hypot(a.y - y)
                        .total_cmp(&(b.x - x).hypot(b.y - y))
                })
            {
                pin.places.push(p);
            } else {
                pins.push(Pin {
                    x,
                    y,
                    places: vec![p],
                });
            }
        }
        Self { view, pins }
    }
    pub fn expand(points: &[Place]) -> Self {
        Self::new(points, Viewport::fit(points))
    }
    pub fn places(&self) -> Vec<Place> {
        let mut places: Vec<_> = self
            .pins
            .iter()
            .flat_map(|pin| pin.places.iter().copied())
            .collect();
        places.sort_unstable();
        places
    }
    pub fn draw(&self, look: &WindowStyle, selected: Place) -> Node {
        let mut map = nk::Overlay::new("atlas", self.view.land(W, H, 3., "Zonas horarias".into()));
        for (i, pin) in self.pins.iter().enumerate() {
            let key = format!("pin/{i}");
            let count = pin.places.len();
            let active = pin.places.contains(&selected);
            let title = if count == 1 {
                name(pin.places[0])
            } else {
                let examples = pin
                    .places
                    .iter()
                    .take(3)
                    .map(|p| zone(*p).label())
                    .collect::<Vec<_>>()
                    .join(", ");
                format!(
                    "Ampliar · {count} zonas · {examples}{}",
                    if count > 3 { "…" } else { "" }
                )
            };
            let dark = look.dark;
            let face =
                nk::DrawingArea::painted(format!("{key}/dot"), "", (HIT, HIT), move |canvas, f| {
                    let center = (f.origin.0 + HIT / 2., f.origin.1 + HIT / 2.);
                    if active {
                        canvas.dot(center, 27., f.ink.accent);
                    }
                    if count > 1 {
                        if !active {
                            canvas.dot(center, 25., f.ink.dim);
                        }
                        canvas.dot(
                            center,
                            23.,
                            if dark {
                                nk_render::Color::BLACK
                            } else {
                                nk_render::Color::WHITE
                            },
                        );
                        canvas.dot(center, 23., f.ink.surface);
                    } else {
                        canvas.dot(center, 9., f.ink.primary);
                    }
                });
            let mut inside = nk::Overlay::new(format!("{key}/face"), face);
            if count > 1 {
                inside = inside.layer(
                    nk::Align::Center,
                    nk::Align::Center,
                    nk::Padding::default(),
                    nk::Label::new(
                        format!("{key}/count"),
                        count.to_string(),
                        look.types.style(Type::Small, Weight::Semibold),
                    ),
                );
            }
            let button = nk::Button::with_child(key.clone(), &title, key, inside)
                .corner(nk::Corner::Pill)
                .width(HIT)
                .height(HIT)
                .tooltip(title);
            map = map.layer_in([pin.x - HIT / 2., pin.y - HIT / 2., HIT, HIT], button);
        }
        map.into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn every_zone_has_a_unique_reachable_target() {
        fn visit(level: Level, seen: &mut std::collections::BTreeSet<Place>, depth: usize) {
            assert!(depth <= 10 && level.pins.len() > 1);
            for (i, p) in level.pins.iter().enumerate() {
                assert!(
                    p.x >= HIT / 2.
                        && p.x <= W - HIT / 2.
                        && p.y >= HIT / 2.
                        && p.y <= H - HIT / 2.
                );
                for q in &level.pins[..i] {
                    assert!((p.x - q.x).abs() >= HIT || (p.y - q.y).abs() >= HIT);
                }
                if let &[place] = p.places.as_slice() {
                    assert!(seen.insert(place));
                } else {
                    visit(Level::expand(&p.places), seen, depth + 1);
                }
            }
        }
        let mut seen = std::collections::BTreeSet::new();
        visit(Level::world(), &mut seen, 0);
        assert_eq!(
            seen.len(),
            COUNTRIES.iter().map(|c| c.zones.len()).sum::<usize>()
        );
        assert_eq!(COASTS.len(), 720);
    }
}
