// SPDX-License-Identifier: GPL-3.0-or-later
//! Offline region picker. The small map is a shortcut, never a country boundary oracle.
use nk::{Node, prelude::*};
use std::sync::LazyLock;

pub struct Zone {
    pub id: &'static str,
    lon: f64,
    lat: f64,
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
    fn point(&self, width: f64) -> (f64, f64) {
        let scale = width / 360.;
        (
            (180. + self.lon) * scale,
            (85. - self.lat).clamp(0., 144.) * scale,
        )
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

const SHORTCUTS: &[&str] = &[
    "Europe/Madrid",
    "America/New_York",
    "America/Mexico_City",
    "America/Argentina/Buenos_Aires",
    "Africa/Nairobi",
    "Asia/Kolkata",
    "Asia/Tokyo",
    "Australia/Sydney",
    "America/Vancouver",
    "Asia/Novosibirsk",
];
pub fn map(selected: &Zone, compact: bool) -> Node {
    let width = if compact { 240. } else { 300. };
    let height = width * 0.4;
    let (px, py) = selected.point(width);
    let dot = width / 120.;
    let base = nk::DrawingArea::painted(
        "land",
        format!("Mapa · {}", selected.label()),
        (width, height),
        move |canvas, f| {
            let (x, y) = f.origin;
            for (row, line) in include_str!("../data/land.txt").lines().enumerate() {
                for (col, b) in line.bytes().enumerate() {
                    if b == b'#' {
                        // Fractional spacing keeps the raster even at 1x and 2x.
                        let size = dot * 0.72;
                        canvas.rounded_rect(
                            nk_text::Rect {
                                x: (x + (col as f64 + 0.14) * dot) as f32,
                                y: (y + (row as f64 + 0.14) * dot) as f32,
                                width: size as f32,
                                height: size as f32,
                            },
                            size / 2.,
                            f.ink.disabled,
                        );
                    }
                }
            }
            let center = (x + px.clamp(5., width - 5.), y + py.clamp(5., height - 5.));
            canvas.dot(center, 20., f.ink.selected);
            canvas.dot(center, 10., nk_render::Color::WHITE);
            canvas.dot(center, 7., f.ink.accent);
        },
    );
    let mut map = nk::Overlay::new("world", base);
    for id in SHORTCUTS {
        let Some((i, n)) = find(id) else { continue };
        let country = &COUNTRIES[i];
        let zone = &country.zones[n];
        let (x, y) = zone.point(width);
        let key = format!("map/{id}");
        let text = format!("{} · {}", country.name, zone.label());
        let shown = (x - px).hypot(y - py) > 10.;
        let marker =
            nk::DrawingArea::painted(format!("{key}/dot"), "", (16., 16.), move |canvas, f| {
                if shown {
                    canvas.dot((f.origin.0 + 8., f.origin.1 + 8.), 6., f.ink.secondary);
                }
            });
        if !shown && *id != selected.id {
            continue;
        }
        let button = nk::Button::with_child(key.clone(), &text, key, marker)
            .wash(nk::Wash::None)
            .width(16.)
            .height(16.)
            .tooltip(text);
        map = map.layer_in([x - 8., y - 8., 16., 16.], button);
    }
    map.into()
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
        for id in SHORTCUTS {
            assert!(find(id).is_some(), "{id}");
        }
    }
}
