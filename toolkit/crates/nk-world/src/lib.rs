// SPDX-License-Identifier: LGPL-3.0-or-later
//! The countries of the world as `nk::Map` draws them, offline. An area is a country's ISO
//! 3166 code ("ES", "JP"); its name is the app's, in the person's language. A crate of its own
//! because the outlines are a megabyte that only an app with a map should carry.
//!
//! The outlines are Natural Earth's (1:50m, public domain): `data/generate.py`.
use nk::{MapShape, MapShapes};
use std::sync::LazyLock;

static COUNTRIES: LazyLock<MapShapes> =
    LazyLock::new(|| MapShapes::new(include_str!("../data/countries.txt").lines().map(shape)));

/// The countries, read once: every call gives the same outlines, shared.
pub fn countries() -> MapShapes {
    COUNTRIES.clone()
}

fn shape(line: &str) -> MapShape {
    let mut fields = line.split(';');
    let area = fields.next().filter(|code| *code != "-").map(str::to_owned);
    let degrees = |v: &str| v.parse::<f64>().expect("a hundredth of a degree") / 100.;
    let rings = fields
        .map(|ring| {
            ring.split_whitespace()
                .map(|p| {
                    let (x, y) = p.split_once(',').expect("a longitude and a latitude");
                    (degrees(x), degrees(y))
                })
                .collect()
        })
        .collect();
    MapShape { area, rings }
}

#[cfg(test)]
mod tests {
    use super::countries;

    #[test]
    fn a_place_is_in_its_country() {
        let world = countries();
        for (name, at, code) in [
            ("Madrid", (-3.7, 40.4), Some("ES")),
            ("Gran Canaria", (-15.6, 27.95), Some("ES")),
            ("Paris", (2.35, 48.85), Some("FR")),
            ("Cayenne", (-52.6, 4.2), Some("GF")),
            // A country inside another, and the one round it.
            ("Maseru", (28.2, -29.5), Some("LS")),
            ("Bloemfontein", (26.2, -29.1), Some("ZA")),
            ("Mexico City", (-99.1, 19.4), Some("MX")),
            ("Tokyo", (139.5, 35.8), Some("JP")),
            ("the Atlantic", (-35., 35.), None),
        ] {
            assert_eq!(world.at(at.0, at.1), code, "{name}");
        }
        assert!(world.mainland(-3.7, 40.4));
        assert!(!world.mainland(-15.6, 27.95), "an island");
        assert!(!world.mainland(-35., 35.), "the sea");
    }

    #[test]
    fn a_name_lies_inside_its_country() {
        let world = countries();
        assert!(world.areas().count() > 200);
        // The centre of their bounds is at sea or in a neighbour's land.
        for code in ["NO", "IT", "HR", "GB", "VN", "CL", "JP", "ES", "US"] {
            let (x, y) = world.center(code).unwrap();
            assert_eq!(world.at(x, y), Some(code), "{code} at {x},{y}");
        }
    }
}
