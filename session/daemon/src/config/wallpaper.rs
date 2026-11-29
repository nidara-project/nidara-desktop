// SPDX-License-Identifier: GPL-3.0-or-later
//! The wallpaper beyond its picture (#1146): how it fits, the colour around it or alone, and a
//! wallpaper per monitor. They live in the wallpaper's file beside `path` and `transition`;
//! Hyalo draws them (hyalo/compositor/src/render/wallpaper.rs), told by the follower
//! (followers.rs). A monitor is named by its Display1 identity (make/model/serial, or its EDID),
//! so it keeps its picture on another port.
use super::*;

const FITS: &[&str] = &["fill", "fit", "center", "color"];
const BLACK: &str = "#000000";

pub(super) fn keys() -> Vec<Key> {
    vec![
        Key {
            name: "wallpaper.fit",
            desc: "How the wallpaper meets a screen it is not the shape of: fill (covers it, the middle kept), fit (whole, wallpaper.color around it), center (at its own size, the colour around it) or color (no picture: wallpaper.color alone).",
            kind: Kind::Enum,
            writable: true,
            needs: &[],
            values: Some(|_| owned(FITS)),
            catalogue: None,
            validate: None,
            get: |st| Value::Text(fit(&read_wallpaper(st)).to_owned()),
            set: Some(|st, v| write_wallpaper(st, |c| c["fit"] = json!(text(v)))),
            ui: Some(|_| {
                json!({"i18n": "settings.wallpaper.fit", "control": "dropdown",
                "options": options_i18n(&owned(FITS), "settings.wallpaper.fit")})
            }),
            watch: &[],
            file: true,
        },
        Key {
            name: "wallpaper.color",
            desc: "The colour around a fitted or centred wallpaper, or the whole screen with wallpaper.fit color: #rrggbb.",
            kind: Kind::Text,
            writable: true,
            needs: &[],
            values: None,
            catalogue: None,
            validate: Some(valid_color),
            get: |st| Value::Text(color(&read_wallpaper(st)["color"])),
            set: Some(|st, v| write_wallpaper(st, |c| c["color"] = json!(text(v)))),
            ui: None,
            watch: &[],
            file: true,
        },
        Key {
            name: "wallpaper.perMonitor",
            desc: "Whether each monitor shows its own wallpaper (wallpaper.monitors) rather than one for all. Turned off, each monitor's choice is kept for when it is turned on again.",
            kind: Kind::Boolean,
            writable: true,
            needs: &[],
            values: None,
            catalogue: None,
            validate: None,
            get: |st| Value::Bool(per_monitor(&read_wallpaper(st))),
            set: Some(|st, v| {
                write_wallpaper(st, |c| c["perMonitor"] = json!(*v == Value::Bool(true)))
            }),
            ui: Some(|_| json!({"i18n": "settings.wallpaper.per-monitor", "control": "toggle"})),
            watch: &[],
            file: true,
        },
        Key {
            name: "wallpaper.monitors",
            desc: "Each monitor's own wallpaper, shown while wallpaper.perMonitor is on: a JSON object from a monitor's Display1 identity to {\"path\", \"fit\", \"color\"}, each of them optional (one left out is wallpaper.current, wallpaper.fit or wallpaper.color). Written whole.",
            kind: Kind::Text,
            writable: true,
            needs: &[],
            values: None,
            catalogue: None,
            validate: Some(valid_monitors),
            get: |st| Value::Text(monitors(&read_wallpaper(st)["monitors"]).to_string()),
            set: Some(|st, v| {
                let parsed: Json = serde_json::from_str(text(v)).map_err(|e| e.to_string())?;
                write_wallpaper(st, |c| c["monitors"] = parsed)
            }),
            ui: None,
            watch: &[],
            file: true,
        },
    ]
}

/// The file's fit, or `fill`: what every wallpaper did before there was a choice.
fn fit(file: &Json) -> &'static str {
    let saved = file["fit"].as_str().unwrap_or_default();
    FITS.iter()
        .find(|f| **f == saved)
        .copied()
        .unwrap_or("fill")
}

fn per_monitor(file: &Json) -> bool {
    file["perMonitor"].as_bool().unwrap_or(false)
}

/// A colour as kept: `#rrggbb` in lower case, or black.
fn color(saved: &Json) -> String {
    saved
        .as_str()
        .and_then(|c| valid_color(c).ok())
        .map(|v| text(&v).to_owned())
        .unwrap_or_else(|| BLACK.to_owned())
}

fn valid_color(raw: &str) -> Result<Value, String> {
    let raw = raw.trim();
    match raw.strip_prefix('#') {
        Some(hex) if hex.len() == 6 && hex.bytes().all(|b| b.is_ascii_hexdigit()) => {
            Ok(Value::Text(format!("#{}", hex.to_ascii_lowercase())))
        }
        _ => Err(format!("expected a colour as #rrggbb, got: {raw}")),
    }
}

/// The monitors' wallpapers as kept: what is not an identity with a choice is left out.
fn monitors(saved: &Json) -> Json {
    let Some(map) = saved.as_object() else {
        return json!({});
    };
    let kept: serde_json::Map<String, Json> = map
        .iter()
        .filter(|(id, _)| !id.is_empty())
        .filter_map(|(id, choice)| {
            let choice = choice.as_object()?;
            let mut out = serde_json::Map::new();
            if let Some(path) = choice.get("path").and_then(Json::as_str) {
                out.insert("path".into(), json!(path));
            }
            if let Some(fit) = choice
                .get("fit")
                .and_then(Json::as_str)
                .filter(|f| FITS.contains(f))
            {
                out.insert("fit".into(), json!(fit));
            }
            if let Some(c) = choice.get("color").filter(|c| c.is_string()) {
                out.insert("color".into(), json!(color(c)));
            }
            Some((id.clone(), Json::Object(out)))
        })
        .collect();
    Json::Object(kept)
}

/// A whole `wallpaper.monitors`: every picture readable, every fit and colour one of ours.
fn valid_monitors(raw: &str) -> Result<Value, String> {
    let parsed: Json =
        serde_json::from_str(raw).map_err(|e| format!("expected a JSON object: {e}"))?;
    let map = parsed
        .as_object()
        .ok_or_else(|| "expected a JSON object from monitor to wallpaper".to_owned())?;
    let mut out = serde_json::Map::new();
    for (id, choice) in map {
        if id.is_empty() {
            return Err("a monitor needs its Display1 identity".into());
        }
        let choice = choice
            .as_object()
            .ok_or_else(|| format!("{id}: expected an object with path, fit or color"))?;
        let mut kept = serde_json::Map::new();
        for (field, value) in choice {
            let value = value
                .as_str()
                .ok_or_else(|| format!("{id}: {field} must be a string"))?;
            let canonical = match field.as_str() {
                "path" => valid_wallpaper(value),
                "fit" if FITS.contains(&value) => Ok(Value::Text(value.to_owned())),
                "fit" => Err(format!("{id}: fit must be one of {}", FITS.join(", "))),
                "color" => valid_color(value),
                other => Err(format!("{id}: no field {other} (path, fit or color)")),
            }
            .map_err(|e| format!("{id}: {e}"))?;
            kept.insert(field.clone(), json!(text(&canonical)));
        }
        out.insert(id.clone(), Json::Object(kept));
    }
    Ok(Value::Text(Json::Object(out).to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_colour_is_six_hex_digits_kept_in_lower_case() {
        assert_eq!(valid_color(" #1E2f30 "), Ok(Value::Text("#1e2f30".into())));
        for bad in ["1e2f30", "#1e2f3", "#1e2f3g", "red", ""] {
            assert!(valid_color(bad).is_err(), "{bad}");
        }
        assert_eq!(color(&json!("#ABCDEF")), "#abcdef");
        assert_eq!(color(&json!("blue")), BLACK);
        assert_eq!(color(&Json::Null), BLACK);
    }

    #[test]
    fn an_unknown_fit_fills() {
        assert_eq!(fit(&json!({"fit": "center"})), "center");
        assert_eq!(fit(&json!({"fit": "tile"})), "fill");
        assert_eq!(fit(&json!({})), "fill");
    }

    #[test]
    fn each_monitor_s_wallpaper_is_checked_and_kept_in_one_form() {
        let dir = std::env::temp_dir().join(format!("nidara-monitors-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let picture = dir.join("a.png");
        std::fs::write(&picture, b"fixture").unwrap();
        let raw = json!({"Dell U2720Q 1234": {"path": format!("file://{}", picture.display()),
            "fit": "fit", "color": "#ABCDEF"}, "BOE 1": {}})
        .to_string();
        let Ok(Value::Text(kept)) = valid_monitors(&raw) else {
            panic!("refused");
        };
        assert_eq!(
            serde_json::from_str::<Json>(&kept).unwrap(),
            json!({"BOE 1": {}, "Dell U2720Q 1234": {"path": picture, "fit": "fit", "color": "#abcdef"}})
        );
        for bad in [
            json!([]),
            json!({"": {}}),
            json!({"A": "x.png"}),
            json!({"A": {"path": "/no/such.png"}}),
            json!({"A": {"fit": "tile"}}),
            json!({"A": {"color": "red"}}),
            json!({"A": {"scale": "2"}}),
        ] {
            assert!(valid_monitors(&bad.to_string()).is_err(), "{bad}");
        }
        let _ = std::fs::remove_dir_all(&dir);
        // Read back, a hand-edited file loses what is not ours rather than failing.
        assert_eq!(
            monitors(
                &json!({"A": {"fit": "tile", "color": "red", "path": "/x.png"}, "": {}, "B": 1})
            ),
            json!({"A": {"color": BLACK, "path": "/x.png"}})
        );
    }
}
