// SPDX-License-Identifier: LGPL-3.0-or-later
//! Phase 0 uses the kit's dark colour tokens with the default accent, not a second
//! colour table. Live appearance/portal integration belongs to phase 1.
use nk_platform::colors::{ColorInputs, Palette as Colors, tokens};
use nk_render::{Color, rgba};
pub struct Palette {
    pub ink: Color,
    pub secondary: Color,
    pub field: Color,
    pub selection: Color,
}
impl Palette {
    pub fn startup() -> Result<Self, String> {
        let accent = Colors::get()
            .accents
            .first()
            .ok_or("the palette has no accent")?
            .rgb;
        let set = tokens(&ColorInputs {
            accent,
            dark: true,
            reduce_transparency: false,
            window_background: "opaque".into(),
        });
        let token = |name: &str| -> Result<Color, String> {
            let value = set
                .iter()
                .find(|(k, _)| k == name)
                .map(|(_, v)| v.as_str())
                .ok_or_else(|| format!("missing startup token {name}"))?;
            parse(value).ok_or_else(|| format!("startup token {name} is not a colour: {value}"))
        };
        Ok(Self {
            ink: token("--nidara-text")?,
            secondary: token("--nidara-text-secondary")?,
            field: token("--nidara-surface-back")?,
            selection: token("--nidara-accent-30")?,
        })
    }
}
/// `#rrggbb` or `rgba(r, g, b, a)`, the two forms the colour rules give.
fn parse(value: &str) -> Option<Color> {
    if value.starts_with('#') {
        let [r, g, b] = nk_platform::colors::hex_rgb(value)?;
        return Some(rgba(r, g, b, 255));
    }
    let inner = value.strip_prefix("rgba(")?.strip_suffix(')')?;
    let parts: Vec<f32> = inner
        .split(',')
        .map(|s| s.trim().parse().ok())
        .collect::<Option<_>>()?;
    let [r, g, b, a] = parts[..] else {
        return None;
    };
    Some(rgba(r as u8, g as u8, b as u8, (a * 255.).round() as u8))
}
