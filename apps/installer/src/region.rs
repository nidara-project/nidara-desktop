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

// The preview only suggests layouts it knows. An explicit choice takes precedence.
pub const KEYBOARDS: &[(&str, &str)] = &[
    ("es", "Español"),
    ("latam", "Latinoamericano"),
    ("us", "Inglés (EE. UU.)"),
    ("gb", "Inglés (Reino Unido)"),
    ("fr", "Francés"),
    ("de", "Alemán"),
    ("it", "Italiano"),
    ("pt", "Portugués"),
    ("br", "Portugués (Brasil)"),
    ("jp", "Japonés"),
    ("in", "Indio"),
    ("pl", "Polaco"),
    ("ru", "Ruso"),
    ("nl", "Neerlandés"),
    ("ca", "Canadiense"),
    ("au", "Inglés (Australia)"),
];
pub fn suggested(code: &str) -> usize {
    let layout = match code {
        "MX" | "AR" | "CO" | "CL" | "PE" | "UY" | "VE" | "EC" | "BO" | "CR" | "CU" | "DO"
        | "GT" | "HN" | "NI" | "PA" | "PY" | "SV" => "latam".to_string(),
        "AT" => "de".into(),
        "KE" => "gb".into(),
        _ => code.to_ascii_lowercase(),
    };
    KEYBOARDS.iter().position(|k| k.0 == layout).unwrap_or(2)
}
pub fn variants(k: usize) -> &'static [&'static str] {
    match KEYBOARDS[k].0 {
        "es" | "latam" | "fr" | "de" | "br" | "pt" => &["Predeterminada", "Sin teclas muertas"],
        "us" => &["Predeterminada", "Internacional", "Dvorak"],
        _ => &["Predeterminada"],
    }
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
