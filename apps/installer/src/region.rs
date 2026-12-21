// SPDX-License-Identifier: GPL-3.0-or-later
//! Offline region picker. IANA zones and keyboard suggestions.

use super::i18n::{self, LANGUAGES, t};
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
