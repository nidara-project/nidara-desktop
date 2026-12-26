// SPDX-License-Identifier: LGPL-3.0-or-later
//! What a view measures and paints with, read from the exported tokens and never written in a
//! surface: the kit's spacing scale (`tokens/static.json`), the text and focus colours
//! (`nk_platform::colors`) and the washes of a control's states (`tokens/glass.json`).
use crate::host::{Type, Weight};
use crate::scrollbar::ScrollbarStyle;
use nk_render::Color;
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// The kit's spacing scale, `$space-1` … `$space-10` of `scale.json`. Closed: a view
/// holds no other measure for a gap or a padding.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Space {
    S1,
    S2,
    S3,
    S4,
    S5,
    S6,
    S8,
    S10,
}
impl Space {
    pub const ALL: [Space; 8] = [
        Space::S1,
        Space::S2,
        Space::S3,
        Space::S4,
        Space::S5,
        Space::S6,
        Space::S8,
        Space::S10,
    ];
    pub fn token(self) -> &'static str {
        match self {
            Space::S1 => "space-1",
            Space::S2 => "space-2",
            Space::S3 => "space-3",
            Space::S4 => "space-4",
            Space::S5 => "space-5",
            Space::S6 => "space-6",
            Space::S8 => "space-8",
            Space::S10 => "space-10",
        }
    }
}

/// The scale's values in logical pixels, as exported.
#[derive(Clone, Debug, PartialEq)]
pub struct Spacing([f64; 8]);
impl Spacing {
    /// From `tokens/static.json`: its `scss` map holds `"space-1": "4px"` and so on. Every
    /// step must be there.
    pub fn from_static(statics: &Value) -> Result<Self, String> {
        let mut out = [0.; 8];
        for (i, s) in Space::ALL.iter().enumerate() {
            let raw = statics["scss"][s.token()]
                .as_str()
                .ok_or_else(|| format!("static.json: no {}", s.token()))?;
            out[i] = raw
                .strip_suffix("px")
                .and_then(|n| n.trim().parse::<f64>().ok())
                .filter(|v| v.is_finite() && *v >= 0.)
                .ok_or_else(|| format!("static.json: {} is {raw:?}, not pixels", s.token()))?;
        }
        Ok(Self(out))
    }
    pub fn px(&self, s: Space) -> f64 {
        self.0[Space::ALL.iter().position(|x| *x == s).unwrap_or(0)]
    }
    pub fn of(&self, s: Option<Space>) -> f64 {
        s.map_or(0., |s| self.px(s))
    }
}

/// The kit's radius scale, `RADIUS` of `platform/tokens.ts`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Radius {
    Xs,
    Sm,
    Md,
    Lg,
    Xl,
}
impl Radius {
    pub const ALL: [Radius; 5] = [Radius::Xs, Radius::Sm, Radius::Md, Radius::Lg, Radius::Xl];
    pub fn token(self) -> &'static str {
        match self {
            Radius::Xs => "xs",
            Radius::Sm => "sm",
            Radius::Md => "md",
            Radius::Lg => "lg",
            Radius::Xl => "xl",
        }
    }
}
/// The radius scale's values in logical pixels, as exported.
#[derive(Clone, Debug, PartialEq)]
pub struct Radii([f64; 5]);
impl Radii {
    /// From `tokens/static.json`: its `ts.RADIUS` map, every step.
    pub fn from_static(statics: &Value) -> Result<Self, String> {
        let mut out = [0.; 5];
        for (i, r) in Radius::ALL.iter().enumerate() {
            out[i] = statics["ts"]["RADIUS"][r.token()]
                .as_f64()
                .filter(|v| v.is_finite() && *v >= 0.)
                .ok_or_else(|| format!("static.json: no RADIUS.{}", r.token()))?;
        }
        Ok(Self(out))
    }
    pub fn px(&self, r: Radius) -> f64 {
        self.0[Radius::ALL.iter().position(|x| *x == r).unwrap_or(0)]
    }
}

/// A CSS `cubic-bezier(x1, y1, x2, y2)` easing.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bezier(pub [f64; 4]);
impl Bezier {
    pub fn parse(s: &str) -> Result<Self, String> {
        let bad = || format!("not a cubic-bezier: {s:?}");
        let inner = s
            .trim()
            .strip_prefix("cubic-bezier(")
            .and_then(|r| r.strip_suffix(')'))
            .ok_or_else(bad)?;
        let v: Vec<f64> = inner
            .split(',')
            .map(|p| p.trim().parse::<f64>().map_err(|_| bad()))
            .collect::<Result<_, _>>()?;
        match v[..] {
            [x1, y1, x2, y2]
                if (0. ..=1.).contains(&x1)
                    && (0. ..=1.).contains(&x2)
                    && y1.is_finite()
                    && y2.is_finite() =>
            {
                Ok(Self([x1, y1, x2, y2]))
            }
            _ => Err(bad()),
        }
    }
    /// The eased value at time `t` in 0..1: the curve's y where its x is `t`.
    pub fn at(self, t: f64) -> f64 {
        if t <= 0. {
            return 0.;
        }
        if t >= 1. {
            return 1.;
        }
        let [x1, y1, x2, y2] = self.0;
        let cubic = |a: f64, b: f64, u: f64| {
            3. * (1. - u).powi(2) * u * a + 3. * (1. - u) * u * u * b + u.powi(3)
        };
        // x is monotonic in u for x1, x2 in 0..1: bisect.
        let (mut lo, mut hi) = (0., 1.);
        for _ in 0..40 {
            let mid = (lo + hi) / 2.;
            if cubic(x1, x2, mid) < t {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        cubic(y1, y2, (lo + hi) / 2.)
    }
}

/// The kit's motion: its two curves and its durations (`scale.json`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Motion {
    pub ease: Bezier,
    pub emphasized: Bezier,
    pub base: std::time::Duration,
    pub slow: std::time::Duration,
}
impl Motion {
    pub fn from_static(statics: &Value) -> Result<Self, String> {
        let scss = |k: &str| {
            statics["scss"][k]
                .as_str()
                .ok_or_else(|| format!("static.json: no {k}"))
        };
        let ms = |k: &str| -> Result<std::time::Duration, String> {
            let raw = scss(k)?;
            raw.strip_suffix("ms")
                .and_then(|n| n.trim().parse::<u64>().ok())
                .map(std::time::Duration::from_millis)
                .ok_or_else(|| format!("static.json: {k} is {raw:?}, not milliseconds"))
        };
        Ok(Self {
            ease: Bezier::parse(scss("ease")?)?,
            emphasized: Bezier::parse(scss("ease-emphasized")?)?,
            base: ms("dur-base")?,
            slow: ms("dur-slow")?,
        })
    }
}

/// Content inks and selection colours. Keyboard outlines use the shared FocusStyle.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct InkStyle {
    pub primary: Color,
    pub secondary: Color,
    pub dim: Color,
    /// What is on is filled with (`--nidara-on`), and a well in the glass at rest
    /// (`--nidara-surface`) (VIEW.md §12.4).
    pub on: Color,
    pub surface: Color,
    /// A selection in the accent (`--nidara-accent`) and what lies on it
    /// (`--nidara-accent-fg`): a sidebar's selected entry (D1).
    pub accent: Color,
    pub accent_fg: Color,
    /// Selected row tint (`--nidara-state-selected`).
    pub selected: Color,
    /// A disabled control's text and glyphs (`--nidara-text-disabled`).
    pub disabled: Color,
    /// What calls for attention or warns (`--nidara-danger`): a count on an app's icon, a
    /// destructive action.
    pub danger: Color,
    /// What warns without being wrong (`--nidara-warning`): an inline warning.
    pub warning: Color,
    /// Something good, whatever the accent (`--nidara-success`): a battery charging.
    pub success: Color,
}
impl InkStyle {
    /// From one colour set (`nk_platform::colors`) (the caller picks it: accent, mode, reduce
    /// transparency). The shell's is always the dark skin.
    pub fn from_colors(set: &Value) -> Result<Self, String> {
        let token = |name: &str| {
            set["tokens"][name]
                .as_str()
                .ok_or_else(|| format!("colour tokens: no {name}"))
                .and_then(parse_color)
        };
        Ok(Self {
            primary: token("--nidara-text")?,
            secondary: token("--nidara-text-secondary")?,
            dim: token("--nidara-text-dim")?,
            on: token("--nidara-on")?,
            surface: token("--nidara-surface")?,
            accent: token("--nidara-accent")?,
            accent_fg: token("--nidara-accent-fg")?,
            selected: token("--nidara-state-selected")?,
            disabled: token("--nidara-text-disabled")?,
            danger: token("--nidara-danger")?,
            warning: token("--nidara-warning")?,
            success: token("--nidara-success")?,
        })
    }
    pub fn ink(&self, ink: crate::Ink) -> Color {
        match ink {
            crate::Ink::Primary => self.primary,
            crate::Ink::Secondary => self.secondary,
            crate::Ink::Dim => self.dim,
            crate::Ink::Disabled => self.disabled,
            crate::Ink::Warning => self.warning,
            crate::Ink::Danger => self.danger,
            crate::Ink::Success => self.success,
            crate::Ink::OnColor => Color::WHITE,
        }
    }
}

/// `#rrggbb` or `rgba(r, g, b, a)`, the two forms the colour export writes.
pub fn parse_color(s: &str) -> Result<Color, String> {
    let bad = || format!("not a colour: {s:?}");
    if let Some(hex) = s.strip_prefix('#') {
        let byte = |i: usize| {
            hex.get(i..i + 2)
                .and_then(|h| u8::from_str_radix(h, 16).ok())
        };
        return match hex.len() {
            6 => Ok(nk_render::rgba(
                byte(0).ok_or_else(bad)?,
                byte(2).ok_or_else(bad)?,
                byte(4).ok_or_else(bad)?,
                255,
            )),
            _ => Err(bad()),
        };
    }
    let inner = s
        .strip_prefix("rgba(")
        .and_then(|r| r.strip_suffix(')'))
        .ok_or_else(bad)?;
    let parts: Vec<f64> = inner
        .split(',')
        .map(|p| p.trim().parse::<f64>().map_err(|_| bad()))
        .collect::<Result<_, _>>()?;
    match parts[..] {
        [r, g, b, a]
            if [r, g, b].iter().all(|c| (0. ..=255.).contains(c)) && (0. ..=1.).contains(&a) =>
        {
            Ok(nk_render::rgba(
                r as u8,
                g as u8,
                b as u8,
                (a * 255.).round() as u8,
            ))
        }
        _ => Err(bad()),
    }
}

/// The washes Hyalo lays for a control's states: `tokens/glass.json`, the `control` piece's
/// `states` for the variant in force.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Washes {
    pub hover: [f64; 4],
    pub press: [f64; 4],
    pub destructive_hover: [f64; 4],
    pub destructive_press: [f64; 4],
    /// The glass's own levels in the destructive states (lift rgb, gain rgb; `levels` in the
    /// export): a red glass, not red laid over it. None: an export without them.
    pub destructive_levels: [Option<[f64; 6]>; 2],
    pub fade_ms: u32,
}
impl Washes {
    /// The levels a state region of this wash shows the glass in: a destructive hover's or
    /// press's — matched by its colour, which no other state shares, so its fade-out (the same
    /// colour at no opacity) keeps them. The neutral washes are already levels of the glass (a
    /// white wash at a lifts it by a), so they need none.
    pub fn levels_of(&self, wash: [f64; 4]) -> Option<[f64; 6]> {
        [self.destructive_hover, self.destructive_press]
            .iter()
            .zip(self.destructive_levels)
            .find(|(w, _)| w[..3] == wash[..3])
            .and_then(|(_, l)| l)
    }
    pub fn from_glass(
        glass: &Value,
        dark: bool,
        reduce_transparency: bool,
    ) -> Result<Self, String> {
        let variant = glass["variants"]
            .as_array()
            .and_then(|vs| {
                vs.iter().find(|v| {
                    v["dark"].as_bool() == Some(dark)
                        && v["reduceTransparency"].as_bool() == Some(reduce_transparency)
                })
            })
            .ok_or("glass.json: no variant for this mode")?;
        let states = &variant["pieces"]["control"][0]["states"];
        let wash = |name: &str| -> Result<[f64; 4], String> {
            let w = &states[name]["wash"];
            let mut out = [0.; 4];
            for (i, c) in ["r", "g", "b", "a"].iter().enumerate() {
                out[i] = w[c]
                    .as_f64()
                    .filter(|v| (0. ..=1.).contains(v))
                    .ok_or_else(|| format!("glass.json: {name}.wash.{c}"))?;
            }
            Ok(out)
        };
        let levels = |name: &str| -> Result<Option<[f64; 6]>, String> {
            let l = &states[name]["levels"];
            if l.is_null() {
                return Ok(None);
            }
            let mut out = [0.; 6];
            for (k, part) in ["lift", "gain"].iter().enumerate() {
                for (i, c) in ["r", "g", "b"].iter().enumerate() {
                    out[3 * k + i] = l[part][c]
                        .as_f64()
                        .filter(|v| v.is_finite())
                        .ok_or_else(|| format!("glass.json: {name}.levels.{part}.{c}"))?;
                }
            }
            Ok(Some(out))
        };
        Ok(Self {
            hover: wash("hover")?,
            press: wash("press")?,
            destructive_hover: wash("destructiveHover")?,
            destructive_press: wash("destructivePress")?,
            destructive_levels: [levels("destructiveHover")?, levels("destructivePress")?],
            fade_ms: states["fadeMs"]
                .as_u64()
                .and_then(|v| u32::try_from(v).ok())
                .ok_or("glass.json: states.fadeMs")?,
        })
    }
}

/// The kit's scroll bar (`components.json` `scrollbar`, from `toolkit/tokens/scrollbar.json`),
/// its colours named by token and resolved in one colour set (`nk_platform::colors`).
pub(crate) fn scrollbar_from(component: &Value, set: &Value) -> Result<ScrollbarStyle, String> {
    let n = |k: &str| {
        component[k]
            .as_f64()
            .map(|v| v as f32)
            .ok_or_else(|| format!("scrollbar: no {k}"))
    };
    let colour = |k: &str| -> Result<Color, String> {
        let name = component[k]
            .as_str()
            .ok_or_else(|| format!("scrollbar: no {k}"))?;
        set["tokens"][name]
            .as_str()
            .ok_or_else(|| format!("colour tokens: no {name}"))
            .and_then(parse_color)
    };
    ScrollbarStyle {
        lane: n("lane")?,
        thumb_rest: n("thumbRest")?,
        thumb_hover: n("thumbHover")?,
        thumb_min: n("thumbMin")?,
        edge_clear: n("edgeClear")?,
        corner_clear: n("cornerClear")?,
        hide_ms: n("hideMs")?,
        fade_ms: n("fadeMs")?,
        width_tau_ms: n("widthTauMs")?,
        track_opacity: n("trackOpacity")?,
        color: colour("color")?,
        active: colour("active")?,
    }
    .checked()
}

/// The row slider's measures (`components.json` `range.slider`), the native Settings
/// slider's: the track's thickness, the thumb's radius, the fill's opacity, and how many steps
/// Page Up and Page Down move.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SliderStyle {
    /// A row slider's width, the gap to its value, and its flanking glyphs' size, opacity
    /// and gap (VIEW.md §13.7).
    pub width: f64,
    pub value_gap: f64,
    pub icon_size: f64,
    pub icon_opacity: f64,
    pub icon_gap: f64,
    pub track: f64,
    pub thumb_radius: f64,
    pub fill_opacity: f64,
    /// Of the track, the fill and the thumb while it takes no input.
    pub disabled_opacity: f64,
    pub page_steps: f64,
}

pub(crate) fn slider_from(range: &Value) -> Result<SliderStyle, String> {
    let s = &range["slider"];
    let n = |k: &str| {
        s[k].as_f64()
            .filter(|v| v.is_finite() && *v >= 0.)
            .ok_or_else(|| format!("range.slider: no {k}"))
    };
    let style = SliderStyle {
        width: n("width")?,
        value_gap: n("valueGap")?,
        icon_size: n("iconSize")?,
        icon_opacity: n("iconOpacity")?,
        icon_gap: n("iconGap")?,
        track: n("track")?,
        thumb_radius: n("thumbRadius")?,
        fill_opacity: n("fillOpacity")?,
        disabled_opacity: n("disabledOpacity")?,
        page_steps: n("pageSteps")?,
    };
    if style.fill_opacity > 1.
        || style.disabled_opacity > 1.
        || style.icon_opacity > 1.
        || style.thumb_radius <= 0.
        || style.width <= 2. * style.thumb_radius
    {
        return Err("range.slider: invalid measures".into());
    }
    Ok(style)
}

/// The on/off switch's measures and colours (`components.json` `switch`), the native
/// switch's (VIEW.md §12.6).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SwitchStyle {
    pub width: f64,
    pub height: f64,
    pub border: f64,
    pub border_color: Color,
    pub checked_border_color: Color,
    pub track: Color,
    pub checked: Color,
    pub thumb: Color,
    pub thumb_margin: f64,
    pub disabled_opacity: f64,
}

/// A button in a page's content, which no glass lies under (`components.json` `button`,
/// `toolkit/tokens/button.json`: Settings' row button). The view paints all of it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ButtonPaintStyle {
    pub background: Color,
    pub border: Color,
    pub hover: Color,
    pub pressed: Color,
    pub text: Color,
}
impl ButtonPaintStyle {
    /// Its fill while the pointer is on it or holds it; none at rest or disabled.
    pub(crate) fn answering(&self, i: crate::components::Interaction) -> Option<Color> {
        if !i.enabled {
            None
        } else if i.pressed {
            Some(self.pressed)
        } else {
            i.hover.then_some(self.hover)
        }
    }
}
/// The measures a small labelled button has instead of the usual ones.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SmallButtonStyle {
    pub padding_x: f64,
    pub padding_y: f64,
    pub min_content_height: f64,
    pub font: (Type, Weight),
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ButtonStyle {
    pub primary: ButtonPaintStyle,
    /// A toggle that is on: its text is the normal one, `text` is unused by it.
    pub on: ButtonPaintStyle,
    /// Offers to delete; under the pointer it is `confirm_destructive`, its text included.
    pub destructive: ButtonPaintStyle,
    /// Deletes: the last step.
    pub confirm_destructive: ButtonPaintStyle,
    /// The labelled button 24 px tall.
    pub small: SmallButtonStyle,
    pub padding_x: f64,
    pub padding_y: f64,
    pub border: f64,
    pub min_content_height: f64,
    pub font: (Type, Weight),
    pub background: Color,
    pub border_color: Color,
    pub hover: Color,
    pub pressed: Color,
    pub disabled_opacity: f64,
    /// `nk::Link`: its underline's width and its gap under the text, and the room around the
    /// text that its hover and pressed tones fill.
    pub link_underline: f64,
    pub link_gap: f64,
    pub link_padding: (f64, f64),
}
impl ButtonStyle {
    /// Its height at the least: the content's floor, the padding and the border.
    pub fn min_height(&self) -> f64 {
        self.min_content_height + 2. * (self.padding_y + self.border)
    }
    /// The small one's.
    pub fn small_height(&self) -> f64 {
        self.small.min_content_height + 2. * (self.small.padding_y + self.border)
    }
}

pub(crate) fn button_from(component: &Value, set: &Value) -> Result<ButtonStyle, String> {
    let n = |k: &str| {
        component[k]
            .as_f64()
            .filter(|v| v.is_finite() && *v >= 0.)
            .ok_or_else(|| format!("button: no {k}"))
    };
    let colour = |k: &str| -> Result<Color, String> {
        let name = component[k]
            .as_str()
            .ok_or_else(|| format!("button: no {k}"))?;
        if !name.starts_with("--") {
            return parse_color(name);
        }
        set["tokens"][name]
            .as_str()
            .ok_or_else(|| format!("colour tokens: no {name}"))
            .and_then(parse_color)
    };
    let colour_at = |v: &Value, key: &str| -> Result<Color, String> {
        let name = v[key]
            .as_str()
            .ok_or_else(|| format!("button appearance: no {key}"))?;
        if !name.starts_with("--") {
            return parse_color(name);
        }
        set["tokens"][name]
            .as_str()
            .ok_or_else(|| format!("colour tokens: no {name}"))
            .and_then(parse_color)
    };
    let fraction = |v: &Value, key: &str| -> Result<f32, String> {
        v[key]
            .as_f64()
            .filter(|n| n.is_finite() && (0. ..=1.).contains(n))
            .map(|n| n as f32)
            .ok_or_else(|| format!("button appearance: invalid {key}"))
    };
    let mixed = |base: Color, amount: f32, endpoint: f32| {
        let [r, g, b, a] = base.components;
        let c = |x: f32| x * (1. - amount) + endpoint * amount;
        Color::new([c(r), c(g), c(b), a])
    };
    // One full colour, lighter under the pointer and darker pressed.
    let filled = |v: &Value| -> Result<ButtonPaintStyle, String> {
        let base = colour_at(v, "color")?;
        let mix = |amount, endpoint| mixed(base, amount, endpoint);
        Ok(ButtonPaintStyle {
            background: base,
            border: base.with_alpha(fraction(v, "borderAlpha")?),
            hover: mix(fraction(v, "hoverWhite")?, 1.),
            pressed: mix(fraction(v, "pressedBlack")?, 0.),
            text: colour_at(v, "text")?,
        })
    };
    let confirm_destructive = filled(&component["confirmDestructive"])?;
    let destructive = &component["destructive"];
    let red = colour_at(destructive, "color")?;
    let on = &component["on"];
    let lit = colour_at(on, "color")?;
    let link = |k: &str| {
        component["link"][k]
            .as_f64()
            .filter(|v| v.is_finite() && *v >= 0.)
            .ok_or_else(|| format!("button: no link.{k}"))
    };
    let step = |k: &str| {
        component[k]
            .as_str()
            .ok_or_else(|| format!("button: no {k}"))
    };
    let font_of = |size: &str, weight: &str| -> Result<(Type, Weight), String> {
        Ok((
            Type::ALL
                .into_iter()
                .find(|x| x.token() == size)
                .ok_or_else(|| format!("button: {size:?} is not a type step"))?,
            Weight::ALL
                .into_iter()
                .find(|x| x.token() == weight)
                .ok_or_else(|| format!("button: {weight:?} is not a weight"))?,
        ))
    };
    let font = font_of(step("fontSize")?, step("fontWeight")?)?;
    let small = &component["small"];
    let small_px = |k: &str| {
        small[k]
            .as_f64()
            .filter(|v| v.is_finite() && *v >= 0.)
            .ok_or_else(|| format!("button: no small.{k}"))
    };
    let small_step = |k: &str| {
        small[k]
            .as_str()
            .ok_or_else(|| format!("button: no small.{k}"))
    };
    Ok(ButtonStyle {
        font,
        primary: filled(&component["primary"])?,
        on: ButtonPaintStyle {
            background: lit.with_alpha(fraction(on, "restAlpha")?),
            border: lit.with_alpha(fraction(on, "borderAlpha")?),
            hover: lit.with_alpha(fraction(on, "hoverAlpha")?),
            pressed: lit.with_alpha(fraction(on, "pressedAlpha")?),
            text: colour("text")?,
        },
        destructive: ButtonPaintStyle {
            background: red.with_alpha(fraction(destructive, "restAlpha")?),
            border: red.with_alpha(fraction(destructive, "borderAlpha")?),
            hover: confirm_destructive
                .background
                .with_alpha(fraction(destructive, "hoverAlpha")?),
            pressed: confirm_destructive
                .pressed
                .with_alpha(fraction(destructive, "pressedAlpha")?),
            text: {
                let lighter = fraction(destructive, "textWhite")?;
                let darker = fraction(destructive, "textBlack")?;
                let text = colour_at(destructive, "text")?;
                mixed(mixed(text, lighter, 1.), darker, 0.)
            },
        },
        confirm_destructive,
        small: SmallButtonStyle {
            padding_x: small_px("paddingX")?,
            padding_y: small_px("paddingY")?,
            min_content_height: small_px("minContentHeight")?,
            font: font_of(small_step("fontSize")?, small_step("fontWeight")?)?,
        },
        padding_x: n("paddingX")?,
        padding_y: n("paddingY")?,
        border: n("border")?,
        min_content_height: n("minContentHeight")?,
        background: colour("background")?,
        border_color: colour("borderColor")?,
        hover: colour("hover")?,
        pressed: colour("pressed")?,
        disabled_opacity: n("disabledOpacity")?,
        link_underline: link("underline")?,
        link_gap: link("underlineGap")?,
        link_padding: (link("paddingY")?, link("paddingX")?),
    })
}

/// The switch from its component, its colours named by token and resolved in one set of
/// the colour set (`nk_platform::colors`), or written out (`checkedBorderColor` is an `rgba()`).
pub(crate) fn switch_from(component: &Value, set: &Value) -> Result<SwitchStyle, String> {
    let n = |k: &str| {
        component[k]
            .as_f64()
            .filter(|v| v.is_finite() && *v >= 0.)
            .ok_or_else(|| format!("switch: no {k}"))
    };
    let colour = |k: &str| -> Result<Color, String> {
        let name = component[k]
            .as_str()
            .ok_or_else(|| format!("switch: no {k}"))?;
        if !name.starts_with("--") {
            return parse_color(name);
        }
        set["tokens"][name]
            .as_str()
            .ok_or_else(|| format!("colour tokens: no {name}"))
            .and_then(parse_color)
    };
    let style = SwitchStyle {
        width: n("width")?,
        height: n("height")?,
        border: n("border")?,
        border_color: colour("borderColor")?,
        checked_border_color: colour("checkedBorderColor")?,
        track: colour("trackColor")?,
        checked: colour("checkedColor")?,
        thumb: colour("thumbColor")?,
        thumb_margin: n("thumbMargin")?,
        disabled_opacity: n("disabledOpacity")?,
    };
    if style.disabled_opacity > 1.
        || style.height <= 2. * style.thumb_margin
        || style.width < style.height
    {
        return Err("switch: invalid measures".into());
    }
    Ok(style)
}

/// The width classes of adaptive layout (`components.json` `adaptive`, from
/// `toolkit/tokens/adaptive.json`): `nk::Adaptive` (VIEW.md §24).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AdaptiveStyle {
    /// A view at least this wide is medium; narrower, compact.
    pub medium_from: f64,
    /// A view at least this wide is expanded.
    pub expanded_from: f64,
}
pub fn adaptive_from(component: &Value) -> Result<AdaptiveStyle, String> {
    let n = |k: &str| {
        component[k]
            .as_f64()
            .filter(|v| v.is_finite() && *v > 0.)
            .ok_or_else(|| format!("adaptive: no {k}"))
    };
    let (medium_from, expanded_from) = (n("mediumFrom")?, n("expandedFrom")?);
    if expanded_from <= medium_from {
        return Err("adaptive: expandedFrom must be over mediumFrom".into());
    }
    Ok(AdaptiveStyle {
        medium_from,
        expanded_from,
    })
}
/// The table's measures (`components.json` `table`, from `toolkit/tokens/table.json`):
/// `nk::Table` (VIEW.md §25).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TableStyle {
    /// How far each level of a tree moves its first cell in.
    pub indent: f64,
    /// The chevron of a row that opens, and the arrow beside the sorted column's title.
    pub expander: f64,
    pub sort_glyph: f64,
    /// Between columns, and between the header and the rows.
    pub cell_gap: Space,
    pub header_gap: Space,
}
pub fn table_from(component: &Value) -> Result<TableStyle, String> {
    let n = |k: &str| {
        component[k]
            .as_f64()
            .filter(|v| v.is_finite() && *v >= 0.)
            .ok_or_else(|| format!("table: no {k}"))
    };
    let step = |k: &str| -> Result<Space, String> {
        let step = n(k)?;
        Space::ALL
            .into_iter()
            .find(|s| format!("{s:?}") == format!("S{step}"))
            .ok_or_else(|| format!("table: {k} is not a spacing step: {step}"))
    };
    let style = TableStyle {
        indent: n("indent")?,
        expander: n("expander")?,
        sort_glyph: n("sortGlyph")?,
        cell_gap: step("cellGap")?,
        header_gap: step("headerGap")?,
    };
    if style.expander <= 0. || style.sort_glyph <= 0. {
        return Err("table: glyphs need a size".into());
    }
    Ok(style)
}
/// The tabs' measures (`components.json` `tabs`, from `toolkit/tokens/tabs.json`):
/// `nk::TabView` (VIEW.md §26).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TabsStyle {
    /// The strip's height, and each tab's.
    pub height: f64,
    /// Between tabs, and inside a tab around its title.
    pub gap: Space,
    pub padding: Space,
    /// The square a tab's close button takes, and its glyph.
    pub close: f64,
    pub close_glyph: f64,
    /// The overview's cards (VIEW.md §30): a card's width, its picture's height to its
    /// width, the spacing step between cards and the one round a card's title.
    pub card_width: f64,
    pub thumbnail_ratio: f64,
    pub card_gap: Space,
    pub card_padding: Space,
    /// The tab's glyph on a card whose page has not been seen yet.
    pub card_glyph: f64,
    /// The tab button's counter: the rounded square round the number, its line and corner.
    pub counter_size: f64,
    pub counter_border: f64,
    pub counter_radius: f64,
}
pub fn tabs_from(component: &Value) -> Result<TabsStyle, String> {
    let n = |k: &str| {
        component[k]
            .as_f64()
            .filter(|v| v.is_finite() && *v > 0.)
            .ok_or_else(|| format!("tabs: no {k}"))
    };
    let step = |k: &str| -> Result<Space, String> {
        let step = n(k)?;
        Space::ALL
            .into_iter()
            .find(|s| format!("{s:?}") == format!("S{step}"))
            .ok_or_else(|| format!("tabs: {k} is not a spacing step: {step}"))
    };
    let style = TabsStyle {
        height: n("height")?,
        gap: step("gap")?,
        padding: step("padding")?,
        close: n("close")?,
        close_glyph: n("closeGlyph")?,
        card_width: n("cardWidth")?,
        thumbnail_ratio: n("thumbnailRatio")?,
        card_gap: step("cardGap")?,
        card_padding: step("cardPadding")?,
        card_glyph: n("cardGlyph")?,
        counter_size: n("counterSize")?,
        counter_border: n("counterBorder")?,
        counter_radius: n("counterRadius")?,
    };
    if style.close_glyph > style.close || style.close > style.height {
        return Err("tabs: the close glyph fits its button, the button its tab".into());
    }
    if style.thumbnail_ratio > 2. || style.counter_radius * 2. > style.counter_size {
        return Err("tabs: a card's picture is at most twice as tall as wide, and the counter's corner fits it".into());
    }
    Ok(style)
}
/// The tooltip's measures and timing (`components.json` `tooltip`, from
/// `toolkit/tokens/tooltip.json`): `nk::Tooltip` (VIEW.md §27).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TooltipStyle {
    /// Around its text, across and down.
    pub padding_x: f64,
    pub padding_y: f64,
    /// Its corner.
    pub radius: f64,
    /// How far a plain one (no pointer) stands from what it names.
    pub gap: f64,
    /// Past this its text wraps.
    pub max_width: f64,
    /// How long the pointer rests before the first shows, and how long after one closes the
    /// next shows at once.
    pub delay: std::time::Duration,
    pub grace: std::time::Duration,
}
pub(crate) fn tooltip_from(component: &Value) -> Result<TooltipStyle, String> {
    let n = |k: &str| {
        component[k]
            .as_f64()
            .filter(|v| v.is_finite() && *v >= 0.)
            .ok_or_else(|| format!("tooltip: no {k}"))
    };
    let ms = |k: &str| n(k).map(|v| std::time::Duration::from_millis(v as u64));
    let style = TooltipStyle {
        padding_x: n("paddingX")?,
        padding_y: n("paddingY")?,
        radius: n("radius")?,
        gap: n("gap")?,
        max_width: n("maxWidth")?,
        delay: ms("delayMs")?,
        grace: ms("graceMs")?,
    };
    if style.max_width <= 2. * style.padding_x {
        return Err("tooltip: its text needs room inside its padding".into());
    }
    Ok(style)
}
/// A group of glass's join and timing (`components.json` `glassGroup`, from
/// `toolkit/tokens/glass-group.json`): `nk::GlassGroup`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GlassGroupStyle {
    /// Two pieces closer than this join by themselves.
    pub spacing: f64,
    /// How long the group takes to change.
    pub duration: std::time::Duration,
    /// The share of it in which the pieces become one shape, and the same again to part.
    pub edge: f64,
    /// The share of it in which a piece reaches its new place.
    pub travel: f64,
    /// When what is new in a piece starts to show, and when it is all there.
    pub content_from: f64,
    pub content_to: f64,
}
pub(crate) fn glass_group_from(component: &Value) -> Result<GlassGroupStyle, String> {
    let n = |k: &str| {
        component[k]
            .as_f64()
            .filter(|v| v.is_finite() && *v >= 0.)
            .ok_or_else(|| format!("glassGroup: no {k}"))
    };
    let style = GlassGroupStyle {
        spacing: n("spacing")?,
        duration: std::time::Duration::from_millis(n("durationMs")? as u64),
        edge: n("edge")?,
        travel: n("travel")?,
        content_from: n("contentFrom")?,
        content_to: n("contentTo")?,
    };
    if style.edge <= 0.
        || style.edge > 0.5
        || style.travel <= 0.
        || style.travel > 1.
        || style.content_from >= style.content_to
        || style.content_to > 1.
    {
        return Err("glassGroup: its shares do not fit in its duration".into());
    }
    Ok(style)
}
/// The popover's measures (`components.json` `popover`, from `toolkit/tokens/popover.json`):
/// `nk::Popover` (VIEW.md §28). Its corner, ground and border are a menu's.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PopoverStyle {
    /// Round what it holds.
    pub padding: f64,
    /// The least and most it is wide.
    pub min_width: f64,
    pub max_width: f64,
}
pub(crate) fn popover_from(component: &Value) -> Result<PopoverStyle, String> {
    let n = |k: &str| {
        component[k]
            .as_f64()
            .filter(|v| v.is_finite() && *v >= 0.)
            .ok_or_else(|| format!("popover: no {k}"))
    };
    let style = PopoverStyle {
        padding: n("padding")?,
        min_width: n("minWidth")?,
        max_width: n("maxWidth")?,
    };
    if style.max_width < style.min_width || style.min_width <= 2. * style.padding {
        return Err("popover: its widths hold its padding, the least under the most".into());
    }
    Ok(style)
}
/// An item of a bar's capsule (`components.json` `bar`, from `toolkit/tokens/bar.json`):
/// `nk::shell::BarCapsule` and `nk::MenuButton::in_bar`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BarStyle {
    /// The item, which is its hover pill.
    pub item: (f64, f64),
    pub glyph: f64,
    /// Between the capsule and a menu under it.
    pub menu_gap: f64,
}
pub(crate) fn bar_from(component: &Value) -> Result<BarStyle, String> {
    let n = |k: &str| {
        component[k]
            .as_f64()
            .filter(|v| v.is_finite() && *v > 0.)
            .ok_or_else(|| format!("bar: no {k}"))
    };
    let style = BarStyle {
        item: (n("itemWidth")?, n("itemHeight")?),
        glyph: n("glyph")?,
        menu_gap: n("menuGap")?,
    };
    if style.glyph > style.item.0.min(style.item.1) {
        return Err("bar: its glyph is inside its item".into());
    }
    Ok(style)
}
/// `nk::LevelRing`'s measures, shares of its side unless said.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LevelRingStyle {
    pub stroke_ratio: f64,
    /// Never thinner than this, in px.
    pub min_stroke: f64,
    /// The track: the fill, at this opacity.
    pub track_opacity: f64,
    /// The text in the middle.
    pub text_ratio: f64,
}
/// The status pieces' measures and colours (`components.json` `status`, from
/// `toolkit/tokens/status.json`): `nk::Spinner` (VIEW.md §22) and `nk::LevelBar`.
#[derive(Clone, Debug, PartialEq)]
pub struct StatusStyle {
    /// The spinner's stroke, as a share of its size, and its least width in px.
    pub stroke_ratio: f64,
    pub min_stroke: f64,
    /// How much of the circle the turning arc covers.
    pub arc: f64,
    /// One turn.
    pub period: std::time::Duration,
    pub spinner: Color,
    pub track: Color,
    /// `nk::LevelBar`: its thickness, its least width, its fill, track, and the fills below
    /// the app's warning and critical marks.
    pub level_thickness: f64,
    pub level_width: f64,
    pub level: Color,
    pub level_track: Color,
    pub level_warning: Color,
    pub level_critical: Color,
    /// `nk::LevelRing`.
    pub level_ring: LevelRingStyle,
}
pub fn status_from(component: &Value, set: &Value) -> Result<StatusStyle, String> {
    let n = |part: &str, k: &str| {
        component[part][k]
            .as_f64()
            .filter(|v| v.is_finite() && *v >= 0.)
            .ok_or_else(|| format!("status: no {part}.{k}"))
    };
    let colour_in = |part: &str, k: &str| -> Result<Color, String> {
        let name = component[part][k]
            .as_str()
            .ok_or_else(|| format!("status: no {part}.{k}"))?;
        set["tokens"][name]
            .as_str()
            .ok_or_else(|| format!("colour tokens: no {name}"))
            .and_then(parse_color)
    };
    let period = n("spinner", "periodMs")?;
    if period <= 0. {
        return Err("status: spinner.periodMs must be over 0".into());
    }
    Ok(StatusStyle {
        stroke_ratio: n("spinner", "strokeRatio")?,
        min_stroke: n("spinner", "minStroke")?,
        arc: n("spinner", "arcFraction")?.clamp(0., 1.),
        period: std::time::Duration::from_secs_f64(period / 1000.),
        spinner: colour_in("spinner", "color")?,
        track: colour_in("spinner", "track")?,
        level_thickness: n("level", "thickness")?,
        level_width: n("level", "minWidth")?,
        level: colour_in("level", "color")?,
        level_track: colour_in("level", "track")?,
        level_warning: colour_in("level", "warning")?,
        level_critical: colour_in("level", "critical")?,
        level_ring: {
            let ring = |k: &str| {
                component["level"]["ring"][k]
                    .as_f64()
                    .filter(|x| x.is_finite() && *x > 0.)
                    .ok_or_else(|| format!("status.level.ring.{k}"))
            };
            LevelRingStyle {
                stroke_ratio: ring("strokeRatio")?,
                min_stroke: ring("minStroke")?,
                track_opacity: ring("trackOpacity")?,
                text_ratio: ring("textRatio")?,
            }
        },
    })
}
/// The structural pieces (`components.json` `structure`, from `toolkit/tokens/structure.json`):
/// `nk::Paned`, `nk::ActionBar` and `nk::FlowBox`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StructureStyle {
    /// `nk::Paned`'s divider: how wide it is, its line at rest and while active, the least a
    /// pane is made, and how far the arrows and Page Up and Down move it.
    pub paned_handle: f64,
    pub paned_line: Color,
    pub paned_active: Color,
    pub paned_min: f64,
    pub paned_step: f64,
    pub paned_page_steps: f64,
    /// `nk::ActionBar`: its commands' room from its edges, and between them.
    pub bar_padding: (Space, Space),
    pub bar_gap: Space,
    /// `nk::FlowBox`: its children's gap in a line, and between lines.
    pub flow_gap: Space,
    pub flow_line_gap: Space,
}
pub fn structure_from(component: &Value, set: &Value) -> Result<StructureStyle, String> {
    let n = |part: &str, k: &str| {
        component[part][k]
            .as_f64()
            .filter(|v| v.is_finite() && *v >= 0.)
            .ok_or_else(|| format!("structure: no {part}.{k}"))
    };
    let colour_in = |part: &str, k: &str| -> Result<Color, String> {
        let name = component[part][k]
            .as_str()
            .ok_or_else(|| format!("structure: no {part}.{k}"))?;
        set["tokens"][name]
            .as_str()
            .ok_or_else(|| format!("colour tokens: no {name}"))
            .and_then(parse_color)
    };
    let step = |part: &str, k: &str| -> Result<Space, String> {
        let step = n(part, k)?;
        Space::ALL
            .into_iter()
            .find(|s| format!("{s:?}") == format!("S{step}"))
            .ok_or_else(|| format!("structure: {part}.{k} is not a spacing step: {step}"))
    };
    Ok(StructureStyle {
        paned_handle: n("paned", "handle")?.max(1.),
        paned_line: colour_in("paned", "line")?,
        paned_active: colour_in("paned", "active")?,
        paned_min: n("paned", "minPane")?,
        paned_step: n("paned", "step")?.max(1.),
        paned_page_steps: n("paned", "pageSteps")?.max(1.),
        bar_padding: (
            step("actionBar", "paddingY")?,
            step("actionBar", "paddingX")?,
        ),
        bar_gap: step("actionBar", "gap")?,
        flow_gap: step("flow", "gap")?,
        flow_line_gap: step("flow", "lineGap")?,
    })
}
/// The shortcut hint's keycaps (`components.json` `shortcut`, from
/// `toolkit/tokens/shortcut.json`): `nk::ShortcutHint`, one keycap per key.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ShortcutStyle {
    /// Round a key's name, across and down.
    pub padding_x: f64,
    pub padding_y: f64,
    /// Between the keycaps of one shortcut.
    pub gap: f64,
    /// Either side of the mark between two shortcuts that do the same.
    pub alternative_gap: f64,
    pub radius: f64,
    pub border: f64,
    pub background: Color,
    pub border_color: Color,
}
pub(crate) fn shortcut_from(component: &Value, set: &Value) -> Result<ShortcutStyle, String> {
    let n = |k: &str| {
        component[k]
            .as_f64()
            .filter(|v| v.is_finite() && *v >= 0.)
            .ok_or_else(|| format!("shortcut: no {k}"))
    };
    let colour = |k: &str| -> Result<Color, String> {
        let name = component[k]
            .as_str()
            .ok_or_else(|| format!("shortcut: no {k}"))?;
        set["tokens"][name]
            .as_str()
            .ok_or_else(|| format!("colour tokens: no {name}"))
            .and_then(parse_color)
    };
    Ok(ShortcutStyle {
        padding_x: n("paddingX")?,
        padding_y: n("paddingY")?,
        gap: n("gap")?,
        alternative_gap: n("alternativeGap")?,
        radius: n("radius")?,
        border: n("border")?,
        background: colour("background")?,
        border_color: colour("borderColor")?,
    })
}
/// A frame without glass (`components.json` `frame`, from `toolkit/tokens/frame.json`):
/// `nk::Frame`'s background and the border inside its edge.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FrameStyle {
    pub border: f64,
    pub background: Color,
    pub border_color: Color,
}
pub(crate) fn frame_from(component: &Value, set: &Value) -> Result<FrameStyle, String> {
    let colour = |k: &str| -> Result<Color, String> {
        let name = component[k]
            .as_str()
            .ok_or_else(|| format!("frame: no {k}"))?;
        set["tokens"][name]
            .as_str()
            .ok_or_else(|| format!("colour tokens: no {name}"))
            .and_then(parse_color)
    };
    Ok(FrameStyle {
        border: component["border"]
            .as_f64()
            .filter(|v| v.is_finite() && *v >= 0.)
            .ok_or("frame: no border")?,
        background: colour("background")?,
        border_color: colour("borderColor")?,
    })
}
/// The colour editor's (`components.json` `color`, from `toolkit/tokens/color.json`):
/// `nk::ColorEditor` and `nk::assemblies::ColorDialog`, the area's height, its thumb and
/// how far a key moves it, and the side of the chosen colour's sample.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ColorStyle {
    /// The saturation and brightness area's height; it is as wide as it is given.
    pub plane: f64,
    /// The thumb's diameter, on the area and on the hue slider.
    pub thumb: f64,
    /// The thumb's ring, over whatever colour is under it.
    pub edge: Color,
    pub edge_width: f64,
    /// A hairline round the ring, so a white ring reads on a pale colour.
    pub outline: Color,
    /// The share of the area one arrow press moves the thumb.
    pub key_step: f64,
    /// The share a Page Up or Page Down moves it.
    pub page_step: f64,
    /// The side of the chosen colour's sample beside its #hex field.
    pub preview: f64,
}
pub fn color_from(component: &Value) -> Result<ColorStyle, String> {
    let n = |k: &str| {
        component[k]
            .as_f64()
            .filter(|v| v.is_finite() && *v > 0.)
            .ok_or_else(|| format!("color: no {k}"))
    };
    let colour = |k: &str| {
        component[k]
            .as_str()
            .ok_or_else(|| format!("color: no {k}"))
            .and_then(parse_color)
    };
    Ok(ColorStyle {
        plane: n("plane")?,
        thumb: n("thumb")?,
        edge: colour("edge")?,
        edge_width: n("edgeWidth")?,
        outline: colour("outline")?,
        key_step: n("keyStep")?,
        page_step: n("pageStep")?,
        preview: n("preview")?,
    })
}

/// The checkbox's and the radio's mark (`components.json` `check`, `toolkit/tokens/check.json`):
/// a CheckButton's, off glass. The view paints its fill, border and states itself.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CheckStyle {
    pub size: f64,
    pub border: f64,
    /// The checkbox's corner; the radio is round.
    pub radius: f64,
    pub background: Color,
    pub border_color: Color,
    pub hover: Color,
    pub hover_border: Color,
    pub pressed: Color,
    pub checked: Color,
    pub tick: Color,
    pub tick_width: f64,
    /// A chosen radio's band of `dot_band_color` inside its border, around the accent dot.
    pub dot_band: f64,
    pub dot_band_color: Color,
    pub disabled_opacity: f64,
}

/// The mark from its component, its colours named by token and resolved in one set of
/// the colour set (`nk_platform::colors`), its corner a step of `radii`.
pub(crate) fn check_from(
    component: &Value,
    set: &Value,
    radii: &Radii,
) -> Result<CheckStyle, String> {
    let n = |k: &str| {
        component[k]
            .as_f64()
            .filter(|v| v.is_finite() && *v >= 0.)
            .ok_or_else(|| format!("check: no {k}"))
    };
    let colour = |k: &str| -> Result<Color, String> {
        let name = component[k]
            .as_str()
            .ok_or_else(|| format!("check: no {k}"))?;
        if !name.starts_with("--") {
            return parse_color(name);
        }
        set["tokens"][name]
            .as_str()
            .ok_or_else(|| format!("colour tokens: no {name}"))
            .and_then(parse_color)
    };
    let radius = component["radius"]
        .as_str()
        .and_then(|r| Radius::ALL.into_iter().find(|x| x.token() == r))
        .ok_or("check: no radius")?;
    let style = CheckStyle {
        size: n("size")?,
        border: n("border")?,
        radius: radii.px(radius),
        background: colour("background")?,
        border_color: colour("borderColor")?,
        hover: colour("hover")?,
        hover_border: colour("hoverBorder")?,
        pressed: colour("pressed")?,
        checked: colour("checked")?,
        tick: colour("tick")?,
        tick_width: n("tickWidth")?,
        dot_band: n("dotBand")?,
        dot_band_color: colour("dotBandColor")?,
        disabled_opacity: n("disabledOpacity")?,
    };
    if style.disabled_opacity > 1.
        || style.size <= 2. * (style.border + style.dot_band)
        || style.radius > style.size / 2.
    {
        return Err("check: invalid measures".into());
    }
    Ok(style)
}

/// A dropdown's closed trigger (`components.json` `dropdown.trigger`,
/// `toolkit/tokens/dropdown.json`): Settings' dropdown button, off glass. The view paints it.
#[derive(Clone, Debug, PartialEq)]
pub struct TriggerStyle {
    pub padding_x: f64,
    pub padding_y: f64,
    pub border: f64,
    pub min_content_height: f64,
    pub radius: f64,
    pub font: (Type, Weight),
    /// Room before the label, inside the padding.
    pub label_margin: f64,
    pub arrow_size: f64,
    pub arrow_gap: f64,
    /// The arrow's `nd-` name.
    pub arrow: String,
    pub background: Color,
    pub hover: Color,
    pub pressed: Color,
    pub text: Color,
    pub arrow_color: Color,
    pub disabled_opacity: f64,
}
impl TriggerStyle {
    /// Its inset on each side across (border and padding) and down, and its least height.
    pub fn inset(&self) -> (f64, f64, f64) {
        let down = self.border + self.padding_y;
        (
            self.border + self.padding_x,
            down,
            self.min_content_height + 2. * down,
        )
    }
}

/// A dropdown's open list (`components.json` `dropdown.menu`): a popup on panel glass, each
/// option a row, the one under the pointer or the keyboard filled with the accent, the chosen
/// one ticked.
#[derive(Clone, Debug, PartialEq)]
pub struct MenuStyle {
    pub border: f64,
    pub radius: f64,
    /// Room between the menu's border and its rows.
    pub inset: f64,
    pub padding_x: f64,
    pub padding_y: f64,
    pub row_radius: f64,
    pub font: (Type, Weight),
    pub check_size: f64,
    pub check_gap: f64,
    /// The tick's stroke, in the 24-unit box it is drawn in.
    pub check_stroke: f64,
    /// A row's glyph, and its gap to the label.
    pub icon_size: f64,
    pub icon_gap: f64,
    /// Under the rows without the compositor's glass (D5).
    pub background: Color,
    pub border_color: Color,
    pub text: Color,
    pub accent: Color,
    pub accent_text: Color,
    /// How much darker a pressed row's accent is.
    pub pressed_black: f64,
}
impl MenuStyle {
    /// A row's inset across and down, and its least height.
    pub fn row_inset(&self) -> (f64, f64, f64) {
        (
            self.padding_x,
            self.padding_y,
            self.check_size + 2. * self.padding_y,
        )
    }
    /// Its rows' distance from its edge.
    pub fn edge(&self) -> f64 {
        self.border + self.inset
    }
}

/// The dropdown's form over content (`components.json` `dropdown.floating`): a glass capsule,
/// the label from one end and a disc with a glyph at the other.
#[derive(Clone, Debug, PartialEq)]
pub struct FloatingStyle {
    /// The disc's side, and its distance from the capsule's edge.
    pub disc: f64,
    pub inset: f64,
    pub icon_size: f64,
    /// Between the label and the disc.
    pub gap: f64,
    pub label_margin: f64,
    pub disc_color: Color,
}
impl FloatingStyle {
    pub fn height(&self) -> f64 {
        self.disc + 2. * self.inset
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct DropdownStyle {
    pub trigger: TriggerStyle,
    pub floating: FloatingStyle,
    pub menu: MenuStyle,
}

/// The dropdown from its component: colours named by token and resolved in one set of
/// the colour set (`nk_platform::colors`), corners steps of `radii`, the label's margin a step of `spacing`,
/// the fonts steps of the type scale.
/// A segmented choice's look (VIEW.md §13.10; `components.json` `choices.segmented`, from
/// `toolkit/tokens/choices.json`): Settings' linked preset buttons, off glass. The view paints
/// it; the chosen segment is the accent.
#[derive(Clone, Debug, PartialEq)]
pub struct SegmentStyle {
    pub padding_x: f64,
    pub padding_y: f64,
    pub border: f64,
    /// The text line's least height inside the padding (the button's).
    pub min_content_height: f64,
    /// The group's corner: its two ends are rounded, the joins between segments are not.
    pub radius: f64,
    pub font: (Type, Weight),
    pub background: Color,
    pub hover: Color,
    pub pressed: Color,
    pub text: Color,
    pub border_color: Color,
    pub selected: Color,
    pub selected_text: Color,
    /// How much white the chosen segment takes under the pointer, and black while pressed.
    pub selected_hover_white: f64,
    pub selected_pressed_black: f64,
    pub disabled_opacity: f64,
}
impl SegmentStyle {
    /// A segment's padding across and down, and its least height (as `TriggerStyle::inset`).
    pub fn inset(&self) -> (f64, f64, f64) {
        let down = self.border + self.padding_y;
        (
            self.border + self.padding_x,
            down,
            self.min_content_height + 2. * down,
        )
    }
}

/// The segmented choice's look from the exported `choices.segmented` (`component`), its colours
/// resolved in `set` (one colour set) and its corner in `radii`. A field missing or out of
/// range is an error: there is no default here.
pub(crate) fn segmented_from(
    component: &Value,
    set: &Value,
    radii: &Radii,
) -> Result<SegmentStyle, String> {
    let c = component;
    if !c.is_object() {
        return Err("choices: no segmented".into());
    }
    let n = |k: &str| {
        c[k].as_f64()
            .filter(|v| v.is_finite() && *v >= 0.)
            .ok_or_else(|| format!("segmented: no {k}"))
    };
    let word = |k: &str| {
        c[k].as_str()
            .map(str::to_owned)
            .ok_or_else(|| format!("segmented: no {k}"))
    };
    let colour = |k: &str| -> Result<Color, String> {
        let name = word(k)?;
        if !name.starts_with("--") {
            return parse_color(&name);
        }
        set["tokens"][&name]
            .as_str()
            .ok_or_else(|| format!("colour tokens: no {name}"))
            .and_then(parse_color)
    };
    let corner = word("radius")?;
    let (size, weight) = (word("fontSize")?, word("fontWeight")?);
    let s = SegmentStyle {
        padding_x: n("paddingX")?,
        padding_y: n("paddingY")?,
        border: n("border")?,
        min_content_height: n("minContentHeight")?,
        radius: Radius::ALL
            .into_iter()
            .find(|r| r.token() == corner)
            .map(|r| radii.px(r))
            .ok_or_else(|| format!("segmented: radius {corner:?} is not a radius"))?,
        font: (
            Type::ALL
                .into_iter()
                .find(|x| x.token() == size)
                .ok_or_else(|| format!("segmented: {size:?} is not a type step"))?,
            Weight::ALL
                .into_iter()
                .find(|x| x.token() == weight)
                .ok_or_else(|| format!("segmented: {weight:?} is not a weight"))?,
        ),
        background: colour("background")?,
        hover: colour("hover")?,
        pressed: colour("pressed")?,
        text: colour("text")?,
        border_color: colour("borderColor")?,
        selected: colour("selectedColor")?,
        selected_text: colour("selectedText")?,
        selected_hover_white: n("selectedHoverWhite")?,
        selected_pressed_black: n("selectedPressedBlack")?,
        disabled_opacity: n("disabledOpacity")?,
    };
    if s.disabled_opacity > 1. || s.selected_hover_white > 1. || s.selected_pressed_black > 1. {
        return Err("segmented: invalid measures".into());
    }
    Ok(s)
}

/// A chosen card (`choices.card`): a group whose whole child is one control, chosen. The
/// group's corner, a border of `selected` inside its edge, over `selected` at `fill` opacity.
#[derive(Clone, Debug, PartialEq)]
pub struct CardStyle {
    pub border: f64,
    pub selected: Color,
    pub fill: f64,
}
pub(crate) fn card_from(c: &Value, set: &Value) -> Result<CardStyle, String> {
    let n = |k: &str| {
        c[k].as_f64()
            .filter(|v| v.is_finite() && *v >= 0.)
            .ok_or_else(|| format!("card: no {k}"))
    };
    let word = c["selectedColor"]
        .as_str()
        .ok_or("card: no selectedColor")?;
    let value = if word.starts_with("--") {
        set["tokens"][word]
            .as_str()
            .ok_or_else(|| format!("colour tokens: no {word}"))?
    } else {
        word
    };
    let s = CardStyle {
        border: n("border")?,
        selected: parse_color(value)?,
        fill: n("selectedFill")?,
    };
    if s.border <= 0. || s.fill > 1. {
        return Err("card: invalid measures".into());
    }
    Ok(s)
}

pub(crate) fn dropdown_from(
    component: &Value,
    set: &Value,
    radii: &Radii,
    spacing: &Spacing,
) -> Result<DropdownStyle, String> {
    let part = |name: &str| {
        let c = &component[name];
        c.is_object()
            .then_some(c)
            .ok_or_else(|| format!("dropdown: no {name}"))
    };
    let (t, f, m) = (part("trigger")?, part("floating")?, part("menu")?);
    let n = |c: &Value, k: &str| {
        c[k].as_f64()
            .filter(|v| v.is_finite() && *v >= 0.)
            .ok_or_else(|| format!("dropdown: no {k}"))
    };
    let word = |c: &Value, k: &str| {
        c[k].as_str()
            .map(str::to_owned)
            .ok_or_else(|| format!("dropdown: no {k}"))
    };
    let colour = |c: &Value, k: &str| -> Result<Color, String> {
        let name = word(c, k)?;
        if !name.starts_with("--") {
            return parse_color(&name);
        }
        set["tokens"][&name]
            .as_str()
            .ok_or_else(|| format!("colour tokens: no {name}"))
            .and_then(parse_color)
    };
    let radius = |c: &Value, k: &str| {
        let w = word(c, k)?;
        Radius::ALL
            .into_iter()
            .find(|r| r.token() == w)
            .map(|r| radii.px(r))
            .ok_or_else(|| format!("dropdown: {k} {w:?} is not a radius"))
    };
    let font = |c: &Value| -> Result<(Type, Weight), String> {
        let (size, weight) = (word(c, "fontSize")?, word(c, "fontWeight")?);
        Ok((
            Type::ALL
                .into_iter()
                .find(|x| x.token() == size)
                .ok_or_else(|| format!("dropdown: {size:?} is not a type step"))?,
            Weight::ALL
                .into_iter()
                .find(|x| x.token() == weight)
                .ok_or_else(|| format!("dropdown: {weight:?} is not a weight"))?,
        ))
    };
    let margin = word(t, "labelMargin")?;
    let trigger = TriggerStyle {
        padding_x: n(t, "paddingX")?,
        padding_y: n(t, "paddingY")?,
        border: n(t, "border")?,
        min_content_height: n(t, "minContentHeight")?,
        radius: radius(t, "radius")?,
        font: font(t)?,
        label_margin: Space::ALL
            .into_iter()
            .find(|s| s.token() == margin)
            .map(|s| spacing.px(s))
            .ok_or_else(|| format!("dropdown: {margin:?} is not a space"))?,
        arrow_size: n(t, "arrowSize")?,
        arrow_gap: n(t, "arrowGap")?,
        arrow: word(t, "arrow")?,
        background: colour(t, "background")?,
        hover: colour(t, "hover")?,
        pressed: colour(t, "pressed")?,
        text: colour(t, "text")?,
        arrow_color: colour(t, "arrowColor")?,
        disabled_opacity: n(t, "disabledOpacity")?,
    };
    let menu = MenuStyle {
        border: n(m, "border")?,
        radius: radius(m, "radius")?,
        inset: n(m, "inset")?,
        padding_x: n(m, "paddingX")?,
        padding_y: n(m, "paddingY")?,
        row_radius: radius(m, "rowRadius")?,
        font: font(m)?,
        check_size: n(m, "checkSize")?,
        check_gap: n(m, "checkGap")?,
        check_stroke: n(m, "checkStroke")?,
        icon_size: n(m, "iconSize")?,
        icon_gap: n(m, "iconGap")?,
        background: colour(m, "background")?,
        border_color: colour(m, "borderColor")?,
        text: colour(m, "text")?,
        accent: colour(m, "accent")?,
        accent_text: colour(m, "accentText")?,
        pressed_black: n(m, "pressedBlack")?,
    };
    let floating = FloatingStyle {
        disc: n(f, "disc")?,
        inset: n(f, "inset")?,
        icon_size: n(f, "iconSize")?,
        gap: n(f, "gap")?,
        label_margin: n(f, "labelMargin")?,
        disc_color: colour(f, "discColor")?,
    };
    if trigger.disabled_opacity > 1.
        || floating.icon_size <= 0.
        || floating.icon_size > floating.disc
        || menu.icon_size <= 0.
        || menu.pressed_black > 1.
        || trigger.arrow_size <= 0.
        || menu.check_size <= 0.
        || menu.check_stroke <= 0.
        || trigger.arrow.is_empty()
    {
        return Err("dropdown: invalid measures".into());
    }
    Ok(DropdownStyle {
        trigger,
        floating,
        menu,
    })
}

/// Settings' disclosure row, from rows/common/list and the shared row-height token.
#[derive(Clone, Debug, PartialEq)]
pub struct DisclosureStyle {
    pub padding: f64,
    pub height: f64,
    pub icon_size: f64,
    pub view_box: f64,
    pub stroke: f64,
    pub points: [(f64, f64); 3],
    pub hover_opacity: f64,
}
pub(crate) fn disclosure_from(
    components: &Value,
    statics: &Value,
) -> Result<DisclosureStyle, String> {
    let n = |v: &Value, field: &str, positive: bool| {
        v.as_f64()
            .filter(|v| v.is_finite() && if positive { *v > 0. } else { *v >= 0. })
            .ok_or_else(|| format!("disclosure: invalid {field}"))
    };
    let d = &components["rows"]["disclosure"];
    let c = &d["chevron"];
    let mut points = [(0., 0.); 3];
    let raw = c["closedPoints"]
        .as_array()
        .filter(|v| v.len() == 3)
        .ok_or("disclosure: invalid chevron points")?;
    let view_box = n(&c["viewBox"], "viewBox", true)?;
    for (out, point) in points.iter_mut().zip(raw) {
        let p = point
            .as_array()
            .filter(|v| v.len() == 2)
            .ok_or("disclosure: invalid point")?;
        *out = (n(&p[0], "point x", false)?, n(&p[1], "point y", false)?);
        if out.0 > view_box || out.1 > view_box {
            return Err("disclosure: point outside viewBox".into());
        }
    }
    let hover_opacity = n(
        &components["list"]["highlight"]["hoverOpacity"],
        "hoverOpacity",
        false,
    )?;
    if hover_opacity > 1. {
        return Err("disclosure: hoverOpacity exceeds one".into());
    }
    Ok(DisclosureStyle {
        padding: n(&components["common"]["padding"], "padding", false)?,
        height: n(&statics["ts"]["ROW_HEIGHT"]["single"], "height", true)?,
        icon_size: n(&d["iconSize"], "iconSize", true)?,
        view_box,
        points,
        stroke: n(&c["strokeWidth"], "strokeWidth", true)?,
        hover_opacity,
    })
}

/// Single-line entry/search chrome, shared with Settings' existing search export.
#[derive(Clone, Debug, PartialEq)]
pub struct EntryStyle {
    pub padding_x: f64,
    pub border: f64,
    pub min_height: f64,
    pub radius: f64,
    pub icon_size: f64,
    pub icon_gap: f64,
    pub icon: String,
    pub clear_icon: String,
    pub decrease_icon: String,
    pub increase_icon: String,
    /// The button inside a field that submits it (a password's "Unlock").
    pub submit_icon: String,
    /// The buttons inside a password field that show its characters and hide them again.
    pub reveal_icon: String,
    pub conceal_icon: String,
    /// The visible circle of a field's own button (clear, reveal); the hit frame is unchanged.
    pub clear_button: f64,
    pub clear_edge: f64,
    pub background: Color,
    pub border_color: Color,
    pub text: Color,
    pub dim: Color,
    pub selection: Color,
    pub selection_text: Color,
}
pub(crate) fn entry_from(component: &Value, set: &Value) -> Result<EntryStyle, String> {
    let n = |k: &str| {
        component[k]
            .as_f64()
            .filter(|v| v.is_finite() && *v >= 0.)
            .ok_or_else(|| format!("entry: invalid {k}"))
    };
    let name = |k: &str| {
        component[k]
            .as_str()
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
            .ok_or_else(|| format!("entry: missing {k}"))
    };
    let color = |k: &str| -> Result<Color, String> {
        let token = name(k)?;
        set["tokens"][&token]
            .as_str()
            .ok_or_else(|| format!("entry: no {token}"))
            .and_then(parse_color)
    };
    let radius = set["tokens"][name("radius")?]
        .as_str()
        .and_then(|s| s.strip_suffix("px"))
        .and_then(|s| s.parse::<f64>().ok())
        .filter(|v| v.is_finite() && *v >= 0.)
        .ok_or("entry: invalid radius")?;
    let style = EntryStyle {
        padding_x: n("paddingX")?,
        border: n("border")?,
        min_height: n("minHeight")?,
        radius,
        icon_size: n("iconSize")?,
        icon_gap: n("iconGap")?,
        icon: name("icon")?,
        clear_icon: name("clearIcon")?,
        decrease_icon: name("decreaseIcon")?,
        increase_icon: name("increaseIcon")?,
        submit_icon: name("submitIcon")?,
        reveal_icon: name("revealIcon")?,
        conceal_icon: name("concealIcon")?,
        clear_button: n("clearButton")?,
        clear_edge: n("clearEdge")?,
        background: color("background")?,
        border_color: color("borderColor")?,
        text: color("text")?,
        dim: color("dim")?,
        selection: color("selection")?,
        selection_text: color("selectionText")?,
    };
    if style.min_height <= 0.
        || style.icon_size <= 0.
        || style.clear_button + 2. * style.clear_edge > style.min_height
        || style.icon_size > style.clear_button
    {
        return Err("entry: empty control".into());
    }
    Ok(style)
}

/// Everything a view is laid out and drawn with.
#[derive(Clone, Debug, PartialEq)]
pub struct Tokens {
    pub focus: FocusStyle,
    pub list: ListStyle,
    pub spacing: Spacing,
    pub radii: Radii,
    pub motion: Motion,
    pub look: InkStyle,
    pub washes: Washes,
    pub scrollbar: ScrollbarStyle,
    pub slider: SliderStyle,
    pub switch: SwitchStyle,
    /// The shortcut hint's keycaps (`toolkit/tokens/shortcut.json`).
    pub shortcut: ShortcutStyle,
    /// A frame without glass (`toolkit/tokens/frame.json`).
    pub frame: FrameStyle,
    /// The status pieces' (`toolkit/tokens/status.json`).
    pub status: StatusStyle,
    /// The structural pieces' (`toolkit/tokens/structure.json`).
    pub structure: StructureStyle,
    /// The width classes' (`toolkit/tokens/adaptive.json`).
    pub adaptive: AdaptiveStyle,
    pub table: TableStyle,
    /// The tabs' (`toolkit/tokens/tabs.json`).
    pub tabs: TabsStyle,
    /// The tooltip's (`toolkit/tokens/tooltip.json`).
    pub tooltip: TooltipStyle,
    /// The popover's (`toolkit/tokens/popover.json`).
    pub popover: PopoverStyle,
    /// A group of glass's (`toolkit/tokens/glass-group.json`).
    pub glass_group: GlassGroupStyle,
    /// A bar's items (`toolkit/tokens/bar.json`).
    pub bar: BarStyle,
    /// The colour editor's (`toolkit/tokens/color.json`).
    pub color: ColorStyle,
    pub check: CheckStyle,
    pub button: ButtonStyle,
    pub dropdown: DropdownStyle,
    pub segmented: SegmentStyle,
    pub card: CardStyle,
    pub disclosure: DisclosureStyle,
    pub entry: EntryStyle,
    /// The pictures' (`toolkit/tokens/picture.json`).
    pub picture: PictureStyle,
    /// A list row's least height (`static.json` `ts.ROW_HEIGHT.single`).
    pub row_height: f64,
    /// How long after a press a second one in the same place counts as a double click
    /// (`toolkit/tokens/header.json` `titlebar.doubleClickMs`): the same on every surface.
    pub double_click: std::time::Duration,
    /// The dark appearance's, while this one is light: for what lies on glass that is dark in
    /// both modes (`Tokens::on`). None when these are dark.
    pub dark: Option<std::sync::Arc<Tokens>>,
    /// The components as exported, for the styles of the pieces other crates make.
    pub sheet: crate::Sheet,
}

pub(crate) fn double_click_from(header: &Value) -> Result<std::time::Duration, String> {
    header["titlebar"]["doubleClickMs"]
        .as_u64()
        .filter(|v| (1..=u64::from(u32::MAX)).contains(v))
        .map(std::time::Duration::from_millis)
        .ok_or_else(|| "components.json: no header.titlebar.doubleClickMs".into())
}

/// The kit's pictures (`components.json` `picture`, from `toolkit/tokens/picture.json`):
/// `nk::Picture`'s frame round a picture of its caller's size, and `nk::PictureGrid`'s tiles.
#[derive(Clone, Debug, PartialEq)]
pub struct PictureStyle {
    pub radius: f64,
    pub border: f64,
    pub border_color: Color,
    /// What shows where the picture is not drawn yet.
    pub background: Color,
    pub grid: PictureGridStyle,
}
/// A tile of `nk::PictureGrid`: the picture (`width` × `height`, decoded at `decode`) inside
/// `padding` and a `border` drawn in `hover` under the pointer and `selected` when chosen.
#[derive(Clone, Debug, PartialEq)]
pub struct PictureGridStyle {
    pub width: f64,
    pub height: f64,
    /// The size a surface decodes each picture at: twice the shown one, for a scale-2 screen.
    pub decode: (u16, u16),
    pub radius: f64,
    /// How much rounder the tile's corner is than its picture's.
    pub inner_inset: f64,
    pub padding: f64,
    pub border: f64,
    pub picture_border: f64,
    pub picture_border_color: Color,
    /// Between two tiles, across and down.
    pub gap: f64,
    pub background: Color,
    pub hover: Color,
    pub selected: Color,
    pub disabled_opacity: f64,
}
impl PictureGridStyle {
    /// A tile's whole size: the picture inside its padding and border.
    pub fn tile(&self) -> (f64, f64) {
        let edge = 2. * (self.padding + self.border);
        (self.width + edge, self.height + edge)
    }
}
pub(crate) fn picture_from(c: &Value, set: &Value, radii: &Radii) -> Result<PictureStyle, String> {
    let n = |v: &Value, k: &str| {
        v[k].as_f64()
            .filter(|x| x.is_finite() && *x >= 0.)
            .ok_or_else(|| format!("picture: no {k}"))
    };
    let color = |v: &Value, k: &str| -> Result<Color, String> {
        let word = v[k].as_str().ok_or_else(|| format!("picture: no {k}"))?;
        let value = if word.starts_with("--") {
            set["tokens"][word]
                .as_str()
                .ok_or_else(|| format!("colour tokens: no {word}"))?
        } else {
            word
        };
        parse_color(value)
    };
    let radius = |v: &Value| {
        v["radius"]
            .as_str()
            .and_then(|r| Radius::ALL.into_iter().find(|x| x.token() == r))
            .map(|r| radii.px(r))
            .ok_or("picture: no radius")
    };
    let g = &c["grid"];
    let decode = |k: &str| {
        let v = n(g, k)?;
        (v >= 1. && v.fract() == 0. && v <= f64::from(u16::MAX))
            .then_some(v as u16)
            .ok_or_else(|| format!("picture: grid.{k} is not a size"))
    };
    let grid = PictureGridStyle {
        width: n(g, "width")?,
        height: n(g, "height")?,
        decode: (decode("decodeWidth")?, decode("decodeHeight")?),
        radius: radius(g)?,
        inner_inset: n(g, "innerInset")?,
        padding: n(g, "padding")?,
        border: n(g, "border")?,
        picture_border: n(g, "pictureBorder")?,
        picture_border_color: color(g, "pictureBorderColor")?,
        gap: n(g, "gap")?,
        background: color(g, "background")?,
        hover: color(g, "hover")?,
        selected: color(g, "selected")?,
        disabled_opacity: n(g, "disabledOpacity")?,
    };
    if grid.width <= 0.
        || grid.height <= 0.
        || grid.disabled_opacity > 1.
        || grid.inner_inset > grid.radius
    {
        return Err("picture: invalid grid measures".into());
    }
    Ok(PictureStyle {
        radius: radius(c)?,
        border: n(c, "border")?,
        border_color: color(c, "borderColor")?,
        background: color(c, "background")?,
        grid,
    })
}

#[derive(Clone, Debug, PartialEq)]
pub struct ListStyle {
    pub inset: f64,
    pub hover_opacity: f32,
    /// The line between two rows: its width in physical pixels and its colour.
    pub separator_px: f64,
    pub separator: Color,
}
pub(crate) fn list_from(value: &Value, set: &Value) -> Result<ListStyle, String> {
    let inset = value["highlight"]["inset"]
        .as_f64()
        .filter(|v| v.is_finite() && *v >= 0.)
        .ok_or("list.highlight.inset")?;
    let hover = value["highlight"]["hoverOpacity"]
        .as_f64()
        .filter(|v| v.is_finite() && (0.0..=1.0).contains(v))
        .ok_or("list.highlight.hoverOpacity")?;
    let separator_px = value["separator"]["physicalPixels"]
        .as_f64()
        .filter(|v| v.is_finite() && *v > 0.)
        .ok_or("list.separator.physicalPixels")?;
    let name = value["separator"]["color"]
        .as_str()
        .ok_or("list.separator.color")?;
    let separator = set["tokens"][name]
        .as_str()
        .ok_or_else(|| "list.separator.color token".to_owned())
        .and_then(parse_color)?;
    Ok(ListStyle {
        inset,
        hover_opacity: hover as f32,
        separator_px,
        separator,
    })
}

/// Shared keyboard focus tokens, from components.focus.
#[derive(Clone, Debug, PartialEq)]
pub struct FocusStyle {
    pub width: f64,
    pub gap: f64,
    pub color: Color,
}
pub fn focus_from(value: &Value, set: &Value) -> Result<FocusStyle, String> {
    let width = value["width"]
        .as_f64()
        .filter(|v| v.is_finite() && *v > 0.)
        .ok_or("focus.width")?;
    let gap = value["gap"]
        .as_f64()
        .filter(|v| v.is_finite() && *v >= 0.)
        .ok_or("focus.gap")?;
    let name = value["color"].as_str().ok_or("focus.color")?;
    let color = set["tokens"][name]
        .as_str()
        .ok_or_else(|| "focus.color token".to_owned())
        .and_then(parse_color)?;
    Ok(FocusStyle { width, gap, color })
}

impl FocusStyle {
    pub(crate) fn outside(&self, bounds: crate::Rect) -> crate::Rect {
        let out = self.gap + self.width;
        [
            bounds[0] - out,
            bounds[1] - out,
            bounds[2] + 2. * out,
            bounds[3] + 2. * out,
        ]
    }
}

/// The measures a surface that is not hosted by the kit reads itself (#1296 point 6: a widget
/// takes its style from its host's tokens; these few are for what has none, a test included).
/// Each reads the component's entry of its token file (`toolkit/tokens/<name>.json`).
impl TooltipStyle {
    pub fn from_tokens(component: &Value) -> Result<Self, String> {
        tooltip_from(component)
    }
}

impl PictureStyle {
    /// Its colours from the colour `set`, its corners from `radii`.
    pub fn from_tokens(component: &Value, set: &Value, radii: &Radii) -> Result<Self, String> {
        picture_from(component, set, radii)
    }
}

impl DropdownStyle {
    /// Its colours from the colour `set`, its corners and spaces from `radii` and `spacing`.
    pub fn from_tokens(
        component: &Value,
        set: &Value,
        radii: &Radii,
        spacing: &Spacing,
    ) -> Result<Self, String> {
        dropdown_from(component, set, radii, spacing)
    }
}
