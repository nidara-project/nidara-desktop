// SPDX-License-Identifier: GPL-3.0-or-later
//! Offline region picker. IANA zones, the map's answers and keyboard suggestions.

use super::i18n::{self, LANGUAGES, t, tf};
use std::{collections::HashMap, sync::LazyLock};

pub struct Zone {
    pub id: &'static str,
    pub lon: f64,
    pub lat: f64,
}
impl Zone {
    pub fn label(&self) -> &'static str {
        places().zones[self.id]
    }
    pub fn time(&self, now: jiff::Timestamp) -> String {
        now.in_tz(self.id)
            .map(|t| t.strftime("%H:%M").to_string())
            .unwrap_or_else(|_| "—".into())
    }
}
pub struct Country {
    pub code: &'static str,
    pub zones: Vec<Zone>,
}
impl Country {
    pub fn name(&self) -> &'static str {
        places().names[self.code]
    }
}
pub static COUNTRIES: LazyLock<Vec<Country>> = LazyLock::new(|| {
    let mut list: Vec<Country> = Vec::new();
    for line in include_str!("../data/zones.tsv").lines() {
        let mut fields = line.split('\t');
        let mut next = || fields.next().expect("generated zone table");
        let (code, id) = (next(), next());
        if list.last().is_none_or(|c| c.code != code) {
            list.push(Country {
                code,
                zones: Vec::new(),
            });
        }
        list.last_mut().unwrap().zones.push(Zone {
            id,
            lon: next().parse().unwrap(),
            lat: next().parse().unwrap(),
        });
    }
    list
});
pub fn find(id: &str) -> Option<(usize, usize)> {
    COUNTRIES
        .iter()
        .enumerate()
        .find_map(|(i, c)| c.zones.iter().position(|z| z.id == id).map(|n| (i, n)))
}

/// A country and one of its zones, by their indices.
pub type Place = (usize, usize);
pub fn zone((country, zone): Place) -> &'static Zone {
    &COUNTRIES[country].zones[zone]
}
pub fn name(p: Place) -> String {
    format!("{} · {}", COUNTRIES[p.0].name(), zone(p).label())
}
/// The zone a country is proposed with, where it is not the first of tzdata's table: that one
/// runs from east to west in some, and starts on an island or an exclave.
fn main_zone(country: usize) -> usize {
    let id = match COUNTRIES[country].code {
        "AU" => "Australia/Sydney",
        "BR" => "America/Sao_Paulo",
        "CA" => "America/Toronto",
        "RU" => "Europe/Moscow",
        "UA" => "Europe/Kyiv",
        "UZ" => "Asia/Tashkent",
        _ => return 0,
    };
    let zones = &COUNTRIES[country].zones;
    zones.iter().position(|z| z.id == id).unwrap_or(0)
}
pub fn proposed_in(country: usize) -> Place {
    (country, main_zone(country))
}
/// Whether a zone's city is on its country's mainland. A city on the coast can lie just off
/// the drawn land: a little of it round the city is enough.
fn on_mainland(z: &Zone) -> bool {
    const NEAR: f64 = 0.15;
    let world = nk_world::countries();
    let home = COUNTRIES
        .iter()
        .find(|c| c.zones.iter().any(|o| o.id == z.id));
    [(0., 0.), (NEAR, 0.), (-NEAR, 0.), (0., NEAR), (0., -NEAR)]
        .iter()
        .map(|(x, y)| (z.lon + x, z.lat + y))
        .any(|(x, y)| world.mainland(x, y) && world.at(x, y) == home.map(|c| c.code))
}
/// The place a click on the map proposes: the nearest reference city. On a country's mainland
/// its islands and exclaves do not count, for they may keep another clock (Cádiz is nearer to
/// Ceuta than to Madrid). They are suggestions, never legal time zone boundaries.
pub fn proposed(at: &nk::MapPlace) -> Option<Place> {
    let country = COUNTRIES.iter().position(|c| c.code == at.area)?;
    let world = nk_world::countries();
    let mainland = world.mainland(at.longitude, at.latitude);
    let away = |z: &Zone| {
        let across = (z.lon - at.longitude) * at.latitude.to_radians().cos();
        across.hypot(z.lat - at.latitude)
    };
    COUNTRIES[country]
        .zones
        .iter()
        .enumerate()
        .filter(|(_, z)| !mainland || on_mainland(z))
        .min_by(|(_, a), (_, b)| away(a).total_cmp(&away(b)))
        .map(|(n, _)| (country, n))
        .or(Some(proposed_in(country)))
}
/// The map with `p` chosen, looking at it; a new `request` looks again.
pub fn map(p: Place, request: u64) -> nk::Map {
    /// Close enough to see a country among its neighbours.
    const NEAR: f64 = 6.;
    let z = zone(p);
    nk::Map::new(
        "map",
        tf("map", &[("place", &name(p))]),
        "map-place",
        nk_world::countries(),
        nk::MapLabels {
            zoom_in: t("map.closer").into(),
            zoom_out: t("map.farther").into(),
            world: t("map.world").into(),
        },
    )
    .names(COUNTRIES.iter().map(|c| (c.code, c.name())))
    .selected(Some(COUNTRIES[p.0].code))
    .markers(vec![nk::MapMarker {
        longitude: z.lon,
        latitude: z.lat,
        label: z.label().into(),
    }])
    .look_at(
        nk::MapView {
            longitude: z.lon,
            latitude: z.lat,
            zoom: NEAR,
        },
        request,
    )
}

pub use nidara_installer::KEYBOARDS;
pub fn suggested(code: &str) -> usize {
    let by_code = |id: &str| {
        KEYBOARDS
            .iter()
            .position(|k| k.code.eq_ignore_ascii_case(id))
    };
    by_code(code)
        .or_else(|| {
            KEYBOARDS
                .iter()
                .position(|k| k.regions.split(',').any(|region| region == code))
        })
        .or_else(|| {
            by_code(match code {
                "UY" | "EC" | "BO" | "CR" | "CU" | "DO" | "GT" | "HN" | "NI" | "PA" | "PY"
                | "SV" => "latam",
                "KE" => "gb",
                _ => "us",
            })
        })
        .unwrap_or_else(|| by_code("us").unwrap())
}
/// What one language calls the places and the keyboards, and the order it lists them in.
#[derive(Default)]
pub struct Places {
    names: HashMap<&'static str, &'static str>,
    zones: HashMap<&'static str, &'static str>,
    keyboards: HashMap<(&'static str, &'static str), &'static str>,
    /// Indices of `COUNTRIES` and `KEYBOARDS`, as the lists show them.
    pub countries: Vec<usize>,
    pub layouts: Vec<usize>,
    pub months: Vec<&'static str>,
    /// Short names, from Monday.
    pub weekdays: Vec<&'static str>,
    /// Days after Monday the week starts.
    pub week: usize,
    /// The short date, as strftime writes it.
    pub date: &'static str,
}
static PLACES: [LazyLock<Places>; 12] = {
    macro_rules! each { ($($n:literal)*) => { [$(LazyLock::new(|| load($n))),*] } }
    each!(0 1 2 3 4 5 6 7 8 9 10 11)
};
pub fn places() -> &'static Places {
    &PLACES[i18n::index()]
}
fn load(language: usize) -> Places {
    let mut p = Places::default();
    let mut layout = "";
    for &[kind, id, name] in LANGUAGES[language].places.iter() {
        match kind {
            "c" => {
                p.names.insert(id, name);
                p.countries
                    .extend(COUNTRIES.iter().position(|c| c.code == id));
            }
            "z" => {
                p.zones.insert(id, name);
            }
            "k" => {
                layout = id;
                p.keyboards.insert((id, ""), name);
                p.layouts
                    .extend(KEYBOARDS.iter().position(|k| k.code == id));
            }
            "m" => p.months.push(name),
            "w" => p.weekdays.push(name),
            "f" if id == "week" => p.week = name.parse::<usize>().expect("first day") - 1,
            "f" => p.date = name,
            _ => {
                p.keyboards.insert((layout, id), name);
            }
        }
    }
    p
}
pub fn layout(k: usize) -> &'static str {
    places().keyboards[&(KEYBOARDS[k].code, "")]
}
pub fn variants(k: usize) -> Vec<&'static str> {
    KEYBOARDS[k]
        .variants()
        .map(|variant| match variant {
            "" => t("region.default"),
            _ => places().keyboards[&(KEYBOARDS[k].code, variant)],
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalog_matches_map_and_layouts() {
        let mut codes = std::collections::HashSet::new();
        for (i, c) in COUNTRIES.iter().enumerate() {
            assert!(codes.insert(c.code));
            assert!(!variants(suggested(c.code)).is_empty());
            for (n, z) in c.zones.iter().enumerate() {
                assert_eq!(find(z.id), Some((i, n)));
                assert!(z.lat.abs() <= 90. && z.lon.abs() <= 180.);
            }
        }
        assert!(codes.len() >= 247);
    }

    #[test]
    fn the_map_proposes_the_country_and_an_islands_own_clock() {
        let at = |area: &str, longitude, latitude| {
            proposed(&nk::MapPlace {
                area: area.into(),
                longitude,
                latitude,
            })
        };
        // Cádiz is nearer to Ceuta than to Madrid.
        assert_eq!(at("ES", -6.1, 36.6), find("Europe/Madrid"));
        assert_eq!(at("ES", -15.55, 27.97), find("Atlantic/Canary"));
        assert_eq!(at("FR", 2., 47.), find("Europe/Paris"));
        assert_eq!(at("-", 0., 0.), None);
        assert_eq!(at("RU", 39., 56.), find("Europe/Moscow"));
        assert_eq!(at("US", -119., 36.), find("America/Los_Angeles"));
        assert_eq!(at("US", -74.5, 40.6), find("America/New_York"));
        assert_eq!(at("AU", 150., -33.), find("Australia/Sydney"));
        for id in [
            "Europe/Moscow",
            "America/Toronto",
            "Europe/Madrid",
            "Asia/Shanghai",
        ] {
            let place = find(id).unwrap();
            assert_eq!(proposed_in(place.0), place);
        }
        // Alaska and Nova Scotia are pieces of their own, and Kaliningrad an exclave.
        assert_eq!(at("US", -150., 61.5), find("America/Anchorage"));
        assert_eq!(at("CA", -64., 45.), find("America/Halifax"));
        assert_eq!(at("RU", 21., 54.7), find("Europe/Kaliningrad"));
        assert_eq!(at("BR", -47., -23.), find("America/Sao_Paulo"));
        // Every area that can be clicked is a country of the list.
        for area in nk_world::countries().areas() {
            assert!(COUNTRIES.iter().any(|c| c.code == area), "{area}");
        }
    }

    #[test]
    fn every_language_names_and_orders_every_choice() {
        for language in 0..LANGUAGES.len() {
            i18n::set(language);
            for (order, len) in [
                (&places().countries, COUNTRIES.len()),
                (&places().layouts, KEYBOARDS.len()),
            ] {
                let mut order = order.clone();
                order.sort_unstable();
                assert!(order.into_iter().eq(0..len));
            }
            for zone in COUNTRIES.iter().flat_map(|c| &c.zones) {
                assert!(!zone.label().is_empty());
            }
            for k in 0..KEYBOARDS.len() {
                assert!(!layout(k).is_empty());
                let labels = variants(k);
                let mut unique = labels.clone();
                unique.sort_unstable();
                unique.dedup();
                assert_eq!(labels.len(), unique.len(), "{}", KEYBOARDS[k].code);
            }
        }
    }
}
