// SPDX-License-Identifier: LGPL-3.0-or-later
//! The exported tokens' readers, done here once for every Nidara program alike (`CONTRACT.md` →
//! "The platform"): a colour of the set the portal picked, a number, a font. A value missing is
//! an error, never a default.

use crate::exports::Tokens;
use nk_render::{Color, rgba};
use serde_json::Value as Json;

/// A colour the export names: a `--nidara-*` token of the set, or a literal `#rrggbb` /
/// `rgba(…)` (a value the kit's sheet writes as one, like the checked switch's edge).
pub fn colour(tokens: &Tokens<'_>, name: &str) -> Result<Color, String> {
    if name.starts_with("--") {
        let v = tokens
            .colors
            .get(name)
            .ok_or_else(|| format!("missing {name}"))?;
        return parse(
            v.as_str()
                .ok_or_else(|| format!("{name} is not a colour"))?,
        );
    }
    parse(name)
}

/// `#rrggbb` or `rgba(r, g, b, a)` as the export writes them.
pub fn parse(text: &str) -> Result<Color, String> {
    if let Some(h) = text.strip_prefix('#')
        && h.len() == 6
    {
        let n = u32::from_str_radix(h, 16).map_err(|e| e.to_string())?;
        return Ok(rgba((n >> 16) as u8, (n >> 8) as u8, n as u8, 255));
    }
    if let Some(inner) = text.strip_prefix("rgba(").and_then(|s| s.strip_suffix(')')) {
        let v = inner
            .split(',')
            .map(|s| s.trim().parse::<f32>().map_err(|e| e.to_string()))
            .collect::<Result<Vec<_>, _>>()?;
        if v.len() == 4 && v.iter().all(|n| n.is_finite()) {
            return Ok(rgba(
                v[0] as u8,
                v[1] as u8,
                v[2] as u8,
                (v[3] * 255.).round() as u8,
            ));
        }
    }
    Err(format!("unsupported exported colour {text}"))
}

pub fn number(v: &Json) -> Result<f32, String> {
    v.as_f64()
        .map(|n| n as f32)
        .ok_or_else(|| format!("missing exported number (found {v})"))
}

/// A Pango description (`Family [Style] Size`, points) at a text scale, as pixels at 96 dpi.
pub fn font_style(
    description: &str,
    scale: f64,
    line_height: f32,
) -> Result<nk_text::TextStyle, String> {
    let font = crate::font_description::Description::parse(description)?;
    font.attributes
        .text_style(&font.family, font.points, scale, line_height)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fonts_are_points_and_the_scale_applies() {
        let style = font_style("Noto Sans Hebrew Bold 12", 1.5, 1.3).unwrap();
        assert_eq!(style.family, "Noto Sans Hebrew");
        assert_eq!(style.size, 24.);
        assert_eq!(style.weight, 700.);
        assert!(font_style("Noto Sans 12", f64::NAN, 1.3).is_err());
    }

    #[test]
    fn colours_as_exported() {
        assert_eq!(parse("#0088FF").unwrap(), rgba(0, 136, 255, 255));
        assert_eq!(parse("rgba(0, 0, 0, 0.1)").unwrap(), rgba(0, 0, 0, 26));
        assert!(parse("blue").is_err());
    }
}
