// SPDX-License-Identifier: LGPL-3.0-or-later
//! The colour tokens, derived (#1204 step 3). A small palette (`toolkit/tokens/palette.json`,
//! built in) and the rules below give every `--nidara-*` colour for any accent, dark or light,
//! reduce transparency and window background. The accent is any colour: the palette's list is
//! what Settings offers, not a limit.
//!
//! Each value is written as the CSS the readers in `styles` already parse, so a set from here
//! and a set of the old engine's export (`old_colors.json`, held by a test) are interchangeable.

use serde_json::Value as Json;
use std::sync::OnceLock;

const PALETTE_JSON: &str = include_str!("../../../tokens/palette.json");

/// What picks one set of colour tokens.
#[derive(Clone, Debug, PartialEq)]
pub struct ColorInputs {
    pub accent: [u8; 3],
    pub dark: bool,
    pub reduce_transparency: bool,
    /// `opaque`, `tinted` or `translucent`; anything else is opaque.
    pub window_background: String,
}

/// One accent of the palette's list.
#[derive(Clone, Debug, PartialEq)]
pub struct Accent {
    pub key: String,
    pub name: String,
    pub rgb: [u8; 3],
}

#[derive(Clone, Copy)]
struct Shadow {
    dy: f64,
    blur: f64,
    alpha: f64,
}

#[derive(Clone, Copy)]
struct ByMode<T> {
    dark: T,
    light: T,
}

impl<T: Copy> ByMode<T> {
    fn pick(&self, dark: bool) -> T {
        if dark { self.dark } else { self.light }
    }
}

/// The palette, read once from the built-in file.
pub struct Palette {
    pub accents: Vec<Accent>,
    danger: [u8; 3],
    danger_hex: String,
    warning_hex: String,
    /// Something good, whatever the accent: a battery charging, a check that passed.
    success_hex: String,
    glass_tint: ByMode<[u8; 3]>,
    specular: [u8; 3],
    secondary: ByMode<f64>,
    dim: ByMode<f64>,
    hover: ByMode<f64>,
    pressed: ByMode<f64>,
    shadow_sm: ByMode<[Shadow; 2]>,
    shadow_md: ByMode<[Shadow; 2]>,
    window_opacity: [(String, f64); 3],
    popover_floor: f64,
    radii: Vec<(String, u32)>,
}

/// `#rrggbb` → its three bytes.
pub fn hex_rgb(hex: &str) -> Option<[u8; 3]> {
    let h = hex.strip_prefix('#')?;
    if h.len() != 6 {
        return None;
    }
    let byte = |i: usize| u8::from_str_radix(h.get(i..i + 2)?, 16).ok();
    Some([byte(0)?, byte(2)?, byte(4)?])
}

/// WCAG relative luminance of an sRGB colour.
fn luminance(c: [u8; 3]) -> f64 {
    let lin = |v: u8| {
        let v = f64::from(v) / 255.0;
        if v <= 0.04045 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * lin(c[0]) + 0.7152 * lin(c[1]) + 0.0722 * lin(c[2])
}

/// The WCAG contrast of white text on `c`.
fn white_contrast(c: [u8; 3]) -> f64 {
    1.05 / (luminance(c) + 0.05)
}

/// `c`, darkened as little as white text needs to read on it (4.5:1).
pub fn under_white(c: [u8; 3]) -> [u8; 3] {
    (0..=100)
        .rev()
        .map(|k| c.map(|v| (u32::from(v) * k / 100) as u8))
        .find(|c| white_contrast(*c) >= 4.5)
        .unwrap_or_default()
}

fn rgb_list(c: [u8; 3]) -> String {
    format!("{}, {}, {}", c[0], c[1], c[2])
}

impl Palette {
    /// The built-in palette. A malformed file is a build defect, caught by the tests.
    pub fn get() -> &'static Palette {
        static PALETTE: OnceLock<Palette> = OnceLock::new();
        PALETTE.get_or_init(|| Palette::parse(PALETTE_JSON).expect("toolkit/tokens/palette.json"))
    }

    fn parse(text: &str) -> Result<Palette, String> {
        let j: Json = serde_json::from_str(text).map_err(|e| e.to_string())?;
        let num = |v: &Json, what: &str| v.as_f64().ok_or_else(|| format!("palette: {what}"));
        let rgb = |v: &Json, what: &str| -> Result<[u8; 3], String> {
            let a = v
                .as_array()
                .filter(|a| a.len() == 3)
                .ok_or_else(|| format!("palette: {what}"))?;
            let mut out = [0u8; 3];
            for (o, c) in out.iter_mut().zip(a) {
                *o = c
                    .as_u64()
                    .and_then(|c| u8::try_from(c).ok())
                    .ok_or_else(|| format!("palette: {what}"))?;
            }
            Ok(out)
        };
        let string = |v: &Json, what: &str| -> Result<String, String> {
            v.as_str()
                .map(str::to_owned)
                .ok_or_else(|| format!("palette: {what}"))
        };
        let by_mode = |v: &Json, what: &str| -> Result<ByMode<f64>, String> {
            Ok(ByMode {
                dark: num(&v["dark"], what)?,
                light: num(&v["light"], what)?,
            })
        };
        let shadows = |v: &Json, what: &str| -> Result<[Shadow; 2], String> {
            let a = v
                .as_array()
                .filter(|a| a.len() == 2)
                .ok_or_else(|| format!("palette: {what}"))?;
            let one = |s: &Json| -> Result<Shadow, String> {
                Ok(Shadow {
                    dy: num(&s["dy"], what)?,
                    blur: num(&s["blur"], what)?,
                    alpha: num(&s["alpha"], what)?,
                })
            };
            Ok([one(&a[0])?, one(&a[1])?])
        };
        let accents = j["accents"]
            .as_array()
            .ok_or("palette: accents")?
            .iter()
            .map(|a| {
                let hex = string(&a["hex"], "accent hex")?;
                Ok(Accent {
                    key: string(&a["key"], "accent key")?,
                    name: string(&a["name"], "accent name")?,
                    rgb: hex_rgb(&hex).ok_or("palette: accent hex")?,
                })
            })
            .collect::<Result<Vec<_>, String>>()?;
        let danger_hex = string(&j["danger"], "danger")?;
        let warning_hex = string(&j["warning"], "warning")?;
        hex_rgb(&warning_hex).ok_or("palette: warning")?;
        let success_hex = string(&j["success"], "success")?;
        hex_rgb(&success_hex).ok_or("palette: success")?;
        let w = &j["windowOpacity"];
        Ok(Palette {
            accents,
            danger: hex_rgb(&danger_hex).ok_or("palette: danger")?,
            danger_hex,
            warning_hex,
            success_hex,
            glass_tint: ByMode {
                dark: rgb(&j["glassTint"]["dark"], "glassTint")?,
                light: rgb(&j["glassTint"]["light"], "glassTint")?,
            },
            specular: rgb(&j["specular"], "specular")?,
            secondary: ByMode {
                dark: num(&j["textInk"]["dark"]["secondary"], "textInk")?,
                light: num(&j["textInk"]["light"]["secondary"], "textInk")?,
            },
            dim: ByMode {
                dark: num(&j["textInk"]["dark"]["dim"], "textInk")?,
                light: num(&j["textInk"]["light"]["dim"], "textInk")?,
            },
            hover: by_mode(&j["stateMix"]["hover"], "stateMix")?,
            pressed: by_mode(&j["stateMix"]["pressed"], "stateMix")?,
            shadow_sm: ByMode {
                dark: shadows(&j["shadows"]["dark"]["sm"], "shadows")?,
                light: shadows(&j["shadows"]["light"]["sm"], "shadows")?,
            },
            shadow_md: ByMode {
                dark: shadows(&j["shadows"]["dark"]["md"], "shadows")?,
                light: shadows(&j["shadows"]["light"]["md"], "shadows")?,
            },
            window_opacity: [
                ("opaque".into(), num(&w["opaque"], "windowOpacity")?),
                ("tinted".into(), num(&w["tinted"], "windowOpacity")?),
                (
                    "translucent".into(),
                    num(&w["translucent"], "windowOpacity")?,
                ),
            ],
            popover_floor: num(&j["popoverFloor"], "popoverFloor")?,
            radii: j["radii"]
                .as_object()
                .ok_or("palette: radii")?
                .iter()
                .map(|(k, v)| {
                    Ok((
                        k.clone(),
                        v.as_u64()
                            .and_then(|v| u32::try_from(v).ok())
                            .ok_or("palette: radii")?,
                    ))
                })
                .collect::<Result<Vec<_>, String>>()?,
        })
    }

    /// Whether text on `accent` is black: only when white would read worse on it than on any
    /// accent of the list, so the listed accents all keep white text.
    pub fn dark_text_on(&self, accent: [u8; 3]) -> bool {
        let floor = self
            .accents
            .iter()
            .map(|a| white_contrast(a.rgb))
            .fold(f64::INFINITY, f64::min);
        white_contrast(accent) < floor
    }

    /// The accent of the list with this colour, if it is one of them.
    pub fn accent_named(&self, rgb: [u8; 3]) -> Option<&Accent> {
        self.accents.iter().find(|a| a.rgb == rgb)
    }

    fn window_opacity(&self, background: &str) -> f64 {
        self.window_opacity
            .iter()
            .find(|(k, _)| k == background)
            .unwrap_or(&self.window_opacity[0])
            .1
    }

    /// Every colour token for these inputs, in a stable order, as CSS values.
    pub fn tokens(&self, i: &ColorInputs) -> Vec<(String, String)> {
        let d = i.dark;
        let [r, g, b] = i.accent;
        let accent = format!("#{r:02X}{g:02X}{b:02X}");
        let a = rgb_list(i.accent);
        let fg = if d { "255, 255, 255" } else { "0, 0, 0" };
        let tint = rgb_list(self.glass_tint.pick(d));
        // Reduce transparency makes every glass solid; otherwise a window has its background's opacity.
        let window = if i.reduce_transparency {
            1.0
        } else {
            self.window_opacity(&i.window_background)
        };
        let popover = window.max(self.popover_floor);
        // An icon button's hover and press: white ink on dark, the dark tint on light.
        let state = rgb_list(if d {
            self.specular
        } else {
            self.glass_tint.dark
        });
        let shadow = |layers: [Shadow; 2]| {
            layers
                .iter()
                .map(|l| format!("0 {}px {}px rgba(0,0,0,{:.2})", l.dy, l.blur, l.alpha))
                .collect::<Vec<_>>()
                .join(", ")
        };
        let mut out: Vec<(String, String)> = vec![
            ("accent".into(), accent),
            ("accent-rgb".into(), a.clone()),
            (
                "accent-fg".into(),
                if self.dark_text_on(i.accent) {
                    "#000000"
                } else {
                    "#ffffff"
                }
                .into(),
            ),
            ("accent-30".into(), format!("rgba({a}, 0.3)")),
            ("accent-10".into(), format!("rgba({a}, 0.1)")),
            ("bg".into(), format!("rgba({tint}, {window:.2})")),
            ("surface-back".into(), format!("rgba({fg}, 0.04)")),
            ("surface".into(), format!("rgba({fg}, 0.08)")),
            ("surface-hover".into(), format!("rgba({fg}, 0.12)")),
            ("surface-active".into(), format!("rgba({fg}, 0.16)")),
            (
                "state-selected".into(),
                format!("rgba({a}, {})", if d { "0.22" } else { "0.16" }),
            ),
            (
                "state-hover".into(),
                format!("rgba({state}, {})", self.hover.pick(d)),
            ),
            (
                "state-pressed".into(),
                format!("rgba({state}, {})", self.pressed.pick(d)),
            ),
            ("surface-raised".into(), format!("rgba({fg}, 0.20)")),
            ("surface-strong".into(), format!("rgba({fg}, 0.30)")),
            ("text".into(), if d { "#ffffff" } else { "#000000" }.into()),
            (
                "text-secondary".into(),
                format!("rgba({fg}, {})", self.secondary.pick(d)),
            ),
            (
                "text-dim".into(),
                format!("rgba({fg}, {})", self.dim.pick(d)),
            ),
            ("text-disabled".into(), format!("rgba({fg}, 0.3)")),
            ("thumb".into(), "#ffffff".into()),
            ("on".into(), "#ffffff".into()),
            ("danger".into(), self.danger_hex.clone()),
            ("danger-rgb".into(), rgb_list(self.danger)),
            ("warning".into(), self.warning_hex.clone()),
            ("success".into(), self.success_hex.clone()),
            ("popover-bg".into(), format!("rgba({tint}, {popover:.2})")),
            (
                "popover-border".into(),
                if d {
                    "rgba(255,255,255,0.14)"
                } else {
                    "rgba(0,0,0,0.10)"
                }
                .into(),
            ),
            ("shadow-sm".into(), shadow(self.shadow_sm.pick(d))),
            ("shadow-md".into(), shadow(self.shadow_md.pick(d))),
            ("border".into(), "rgba(127, 127, 127, 0.15)".into()),
        ];
        for (k, v) in &self.radii {
            out.push((format!("radius-{k}"), format!("{v}px")));
        }
        out.into_iter()
            .map(|(k, v)| (format!("--nidara-{k}"), v))
            .collect()
    }
}

/// Every colour token for these inputs, from the built-in palette.
pub fn tokens(i: &ColorInputs) -> Vec<(String, String)> {
    Palette::get().tokens(i)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn inputs(accent: [u8; 3], dark: bool) -> ColorInputs {
        ColorInputs {
            accent,
            dark,
            reduce_transparency: false,
            window_background: "opaque".into(),
        }
    }

    #[test]
    fn the_palette_reads() {
        let p = Palette::get();
        assert_eq!(p.accents.len(), 9);
        for a in &p.accents {
            let c = under_white(a.rgb);
            assert!(
                white_contrast(c) >= 4.5 && c.iter().max() > Some(&100),
                "{c:?}"
            );
        }
        assert_eq!(under_white([0, 0, 90]), [0, 0, 90]);
        assert_eq!(
            p.accent_named([0, 0x88, 0xff]).map(|a| a.key.as_str()),
            Some("blue")
        );
    }

    /// An accent outside the list gives a full set, the accent where it belongs.
    #[test]
    fn any_accent_gives_a_full_set() {
        let t = tokens(&inputs([0x12, 0x34, 0x56], false));
        let get = |k: &str| t.iter().find(|(n, _)| n == k).map(|(_, v)| v.as_str());
        assert_eq!(get("--nidara-accent"), Some("#123456"));
        assert_eq!(get("--nidara-accent-rgb"), Some("18, 52, 86"));
        assert_eq!(
            get("--nidara-state-selected"),
            Some("rgba(18, 52, 86, 0.16)")
        );
        assert_eq!(get("--nidara-text"), Some("#000000"));
        assert_eq!(get("--nidara-accent-fg"), Some("#ffffff"));
    }

    /// Text on an accent lighter than every listed one turns black; the listed ones keep white.
    #[test]
    fn a_light_accent_takes_dark_text() {
        let p = Palette::get();
        for a in &p.accents {
            assert!(!p.dark_text_on(a.rgb), "{}", a.key);
        }
        for pale in [[0xff, 0xf5, 0x9d], [0xf8, 0xbb, 0xd0], [0xff, 0xff, 0xff]] {
            assert!(p.dark_text_on(pale), "{pale:?}");
            let t = tokens(&inputs(pale, true));
            assert!(t.contains(&("--nidara-accent-fg".into(), "#000000".into())));
        }
    }

    /// Something good is the same green in both modes and whatever the accent.
    #[test]
    fn success_is_one_green_whatever_the_mode_and_accent() {
        for dark in [true, false] {
            for accent in [[0x00, 0x88, 0xff], [0xed, 0x5f, 0x5d]] {
                let t = tokens(&inputs(accent, dark));
                assert!(
                    t.contains(&("--nidara-success".into(), "#30d158".into())),
                    "{dark} {accent:?}"
                );
            }
        }
    }

    /// The rules give, value for value, every set the old TS engine exported (all 108 inputs).
    /// `old_colors.json` preserves the old rule outputs with the neutral tint substituted.
    #[test]
    fn the_rules_match_the_old_export() {
        let colors: Json = serde_json::from_str(include_str!("old_colors.json")).unwrap();
        let p = Palette::get();
        // The list, its order and its names are the old ones.
        let order: Vec<&str> = colors["accentOrder"]
            .as_array()
            .unwrap()
            .iter()
            .map(|k| k.as_str().unwrap())
            .collect();
        assert_eq!(
            order,
            p.accents.iter().map(|a| a.key.as_str()).collect::<Vec<_>>()
        );
        for a in &p.accents {
            assert_eq!(
                hex_rgb(colors["accents"][&a.key].as_str().unwrap()),
                Some(a.rgb),
                "{}",
                a.key
            );
            assert_eq!(colors["accentNames"][&a.key], *a.name, "{}", a.key);
        }
        let names = colors["names"].as_array().unwrap();
        let values = colors["values"].as_array().unwrap();
        let sets = colors["sets"].as_array().unwrap();
        assert_eq!(sets.len(), 108);
        for set in sets {
            let key = set[0].as_str().unwrap();
            let i = ColorInputs {
                accent: p.accents.iter().find(|a| a.key == key).unwrap().rgb,
                dark: set[1].as_bool().unwrap(),
                reduce_transparency: set[2].as_bool().unwrap(),
                window_background: set[3].as_str().unwrap().into(),
            };
            let old: serde_json::Map<String, Json> = names
                .iter()
                .zip(set[4].as_array().unwrap())
                .map(|(n, v)| {
                    let v = &values[v.as_u64().unwrap() as usize];
                    (n.as_str().unwrap().to_owned(), v.clone())
                })
                .collect();
            // Tokens the old engine never had: each is checked on its own.
            let since = ["--nidara-success"];
            let new: Vec<_> = p
                .tokens(&i)
                .into_iter()
                .filter(|(n, _)| !since.contains(&n.as_str()))
                .collect();
            for (name, value) in &new {
                let was = old
                    .get(name)
                    .and_then(Json::as_str)
                    .unwrap_or_else(|| panic!("{i:?}: {name} is new"));
                // The hex accent was written as the palette spells it; compare the colour.
                if name == "--nidara-accent" {
                    assert_eq!(hex_rgb(was), hex_rgb(value), "{i:?}: {name}");
                } else {
                    assert_eq!(was, value, "{i:?}: {name}");
                }
            }
            assert_eq!(
                old.len(),
                new.len(),
                "{i:?}: the old set has tokens the rules lack"
            );
        }
    }
}
