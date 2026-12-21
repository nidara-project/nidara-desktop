// SPDX-License-Identifier: GPL-3.0-or-later
//! Offline region picker. IANA zones and keyboard suggestions.

use std::sync::LazyLock;

pub struct Zone {
    pub id: &'static str,
    pub lon: f64,
    pub lat: f64,
}
impl Zone {
    pub fn label(&self) -> String {
        match self.id {
            "Atlantic/Canary" => "Canarias".into(),
            "America/Mexico_City" => "Ciudad de México".into(),
            "America/New_York" => "Nueva York".into(),
            "Europe/Paris" => "París".into(),
            "Europe/London" => "Londres".into(),
            "Asia/Tokyo" => "Tokio".into(),
            "Australia/Sydney" => "Sídney".into(),
            id => id.rsplit('/').next().unwrap().replace('_', " "),
        }
    }
    pub fn time(&self, now: jiff::Timestamp) -> String {
        now.in_tz(self.id)
            .map(|t| t.strftime("%H:%M").to_string())
            .unwrap_or_else(|_| "—".into())
    }
}
pub struct Country {
    pub name: &'static str,
    pub code: &'static str,
    pub zones: Vec<Zone>,
}
pub static COUNTRIES: LazyLock<Vec<Country>> = LazyLock::new(|| {
    let mut list: Vec<Country> = Vec::new();
    for line in include_str!("../data/zones.tsv").lines() {
        let mut fields = line.split('\t');
        let mut next = || fields.next().expect("generated zone table");
        let (name, code, id) = (next(), next(), next());
        if list.last().is_none_or(|c| c.code != code) {
            list.push(Country {
                name,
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
pub fn variants(k: usize) -> &'static [&'static str] {
    &KEYBOARDS[k].labels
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
}
