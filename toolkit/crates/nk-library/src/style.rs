// SPDX-License-Identifier: LGPL-3.0-or-later
//! The styles of the library's pieces, read from the same exported sheet as the toolkit's
//! (`Tokens::sheet`), which carries them without knowing them.
use nk_render::Color;
use nk_view::{Radius, Sheet, SheetStyle, Space, Tokens, parse_color};
use serde_json::Value;
use std::sync::Arc;

/// The library's styles, in a set of tokens.
pub trait LibraryTokens {
    fn badge(&self) -> Arc<BadgeStyle>;
    fn chooser(&self) -> Arc<ChooserStyle>;
    fn cropper(&self) -> Arc<CropperStyle>;
    fn map(&self) -> Arc<MapStyle>;
    fn swatch(&self) -> Arc<SwatchStyle>;
    fn tile(&self) -> Arc<TileStyle>;
    fn icon_grid(&self) -> Arc<IconGridStyle>;
    fn notification(&self) -> Arc<NotificationStyle>;
    fn notice(&self) -> Arc<NoticeStyle>;
}
impl LibraryTokens for Tokens {
    fn badge(&self) -> Arc<BadgeStyle> {
        self.sheet.style()
    }
    fn chooser(&self) -> Arc<ChooserStyle> {
        self.sheet.style()
    }
    fn cropper(&self) -> Arc<CropperStyle> {
        self.sheet.style()
    }
    fn map(&self) -> Arc<MapStyle> {
        self.sheet.style()
    }
    fn swatch(&self) -> Arc<SwatchStyle> {
        self.sheet.style()
    }
    fn tile(&self) -> Arc<TileStyle> {
        self.sheet.style()
    }
    fn icon_grid(&self) -> Arc<IconGridStyle> {
        self.sheet.style()
    }
    fn notification(&self) -> Arc<NotificationStyle> {
        self.sheet.style()
    }
    fn notice(&self) -> Arc<NoticeStyle> {
        self.sheet.style()
    }
}
impl SheetStyle for BadgeStyle {
    fn read(sheet: &Sheet) -> Result<Self, String> {
        badge_from(&sheet.components()["badge"], sheet.colors())
    }
}
impl SheetStyle for ChooserStyle {
    fn read(sheet: &Sheet) -> Result<Self, String> {
        chooser_from(&sheet.components()["chooser"], sheet.colors())
    }
}
impl SheetStyle for CropperStyle {
    fn read(sheet: &Sheet) -> Result<Self, String> {
        cropper_from(&sheet.components()["cropper"])
    }
}
impl SheetStyle for MapStyle {
    fn read(sheet: &Sheet) -> Result<Self, String> {
        map_from(&sheet.components()["map"])
    }
}
impl SheetStyle for SwatchStyle {
    fn read(sheet: &Sheet) -> Result<Self, String> {
        swatch_from(&sheet.components()["choices"]["swatch"], sheet.colors())
    }
}
impl SheetStyle for TileStyle {
    fn read(sheet: &Sheet) -> Result<Self, String> {
        tile_from(&sheet.components()["tile"])
    }
}
impl SheetStyle for IconGridStyle {
    fn read(sheet: &Sheet) -> Result<Self, String> {
        icon_grid_from(&sheet.components()["iconGrid"])
    }
}
impl SheetStyle for NotificationStyle {
    fn read(sheet: &Sheet) -> Result<Self, String> {
        notification_from(&sheet.components()["notification"])
    }
}
impl SheetStyle for NoticeStyle {
    fn read(sheet: &Sheet) -> Result<Self, String> {
        notice_from(&sheet.components()["status"])
    }
}

/// `nk::WindowChooser` (VIEW.md §31, `toolkit/tokens/chooser.json`): an app's windows, each its
/// picture over its title. The lit tile is a menu's row; one that marks its choice rings hover.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ChooserStyle {
    /// The box a window's picture is fitted in.
    pub picture: (f64, f64),
    /// The most across before it grows in rows.
    pub columns: usize,
    /// Round a window's picture and title inside its tile, and between the two.
    pub padding: f64,
    pub title_gap: f64,
    /// The app's icon, for a window with no picture, as a share of the box's height.
    pub icon_share: f64,
    /// The corner of the quiet box drawn when there is neither picture nor icon.
    pub placeholder_radius: f64,
    /// The ring round the tile under the pointer in a chooser that marks its choice: its width
    /// and colour.
    pub hover_border: f64,
    pub hover: Color,
    /// The plate under the tile pointed at, in a chooser of windows or of icons, and under the
    /// pointer where the choice moves with the keys.
    pub plate: Color,
    pub plate_hover: Color,
    /// `nk::shell::IconChooser`: an icon and the plate round it.
    pub icon: f64,
    pub icon_padding: f64,
    /// `nk::shell::DesktopChooser`: a desktop's picture's height, and the glyph by its name.
    pub desktop_height: f64,
    pub desktop_glyph: f64,
}
fn chooser_from(component: &Value, set: &Value) -> Result<ChooserStyle, String> {
    let n = |k: &str| {
        component[k]
            .as_f64()
            .filter(|v| v.is_finite() && *v >= 0.)
            .ok_or_else(|| format!("chooser: no {k}"))
    };
    let of = |set: &str, k: &str| {
        component[set][k]
            .as_f64()
            .filter(|v| v.is_finite() && *v >= 0.)
            .ok_or_else(|| format!("chooser: no {set}.{k}"))
    };
    let color = |value: &Value, what: &str| {
        let name = value
            .as_str()
            .ok_or_else(|| format!("chooser: no {what}"))?;
        set["tokens"][name]
            .as_str()
            .ok_or_else(|| format!("colour tokens: no {name}"))
            .and_then(parse_color)
    };
    let style = ChooserStyle {
        picture: (n("pictureWidth")?, n("pictureHeight")?),
        columns: n("columns")? as usize,
        padding: n("padding")?,
        title_gap: n("titleGap")?,
        icon_share: n("iconShare")?,
        placeholder_radius: n("placeholderRadius")?,
        hover_border: n("hoverBorder")?,
        hover: color(&component["hoverColor"], "hoverColor")?,
        icon: of("icons", "size")?,
        icon_padding: of("icons", "padding")?,
        desktop_height: of("desktops", "height")?,
        desktop_glyph: of("desktops", "glyph")?,
        plate: color(&component["plateColor"], "plateColor")?,
        plate_hover: color(&component["plateHoverColor"], "plateHoverColor")?,
    };
    if style.columns == 0
        || style.icon_share > 1.
        || style.picture.0 < 1.
        || style.picture.1 < 1.
        || style.hover_border > style.padding
    {
        return Err(
            "chooser: at least one column, a picture box, an icon inside it, a ring inside the padding"
                .into(),
        );
    }
    Ok(style)
}

/// The status badge's measures and colours (`components.json` `badge`, from
/// `toolkit/tokens/badge.json`): `nk::Badge`, a pill as tall as its text and its padding.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BadgeStyle {
    pub padding_x: f64,
    pub padding_y: f64,
    /// Between its glyph and its text.
    pub gap: f64,
    pub icon_size: f64,
    pub border: f64,
    pub background: Color,
    pub border_color: Color,
}
fn badge_from(component: &Value, set: &Value) -> Result<BadgeStyle, String> {
    let n = |k: &str| {
        component[k]
            .as_f64()
            .filter(|v| v.is_finite() && *v >= 0.)
            .ok_or_else(|| format!("badge: no {k}"))
    };
    let colour = |k: &str| -> Result<Color, String> {
        let name = component[k]
            .as_str()
            .ok_or_else(|| format!("badge: no {k}"))?;
        set["tokens"][name]
            .as_str()
            .ok_or_else(|| format!("colour tokens: no {name}"))
            .and_then(parse_color)
    };
    Ok(BadgeStyle {
        padding_x: n("paddingX")?,
        padding_y: n("paddingY")?,
        gap: n("gap")?,
        icon_size: n("iconSize")?,
        border: n("border")?,
        background: colour("background")?,
        border_color: colour("borderColor")?,
    })
}

/// The image cropper's (`components.json` `cropper`, from `toolkit/tokens/cropper.json`):
/// `nk::ImageCropper`, its square's side, the veil outside the circle and the circle's edge,
/// and how far an arrow press moves the picture.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CropperStyle {
    pub size: f64,
    pub veil: Color,
    pub edge: Color,
    pub edge_width: f64,
    /// The share of the square shown that one arrow press moves the picture.
    pub key_step: f64,
}
fn cropper_from(component: &Value) -> Result<CropperStyle, String> {
    let n = |k: &str| {
        component[k]
            .as_f64()
            .filter(|v| v.is_finite() && *v > 0.)
            .ok_or_else(|| format!("cropper: no {k}"))
    };
    let colour = |k: &str| {
        component[k]
            .as_str()
            .ok_or_else(|| format!("cropper: no {k}"))
            .and_then(parse_color)
    };
    Ok(CropperStyle {
        size: n("size")?,
        veil: colour("veil")?,
        edge: colour("edge")?,
        edge_width: n("edgeWidth")?,
        key_step: n("keyStep")?,
    })
}

/// The map's (`components.json` `map`, from `toolkit/tokens/map.json`): `nk::Map`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MapStyle {
    pub min_width: f64,
    pub min_height: f64,
    pub sea: Color,
    pub land: Color,
    pub hover: Color,
    pub border: Color,
    pub border_width: f64,
    /// What a name or a button over the map lies on.
    pub plate: Color,
    pub plate_edge: Color,
    pub plate_edge_width: f64,
    pub marker: f64,
    pub marker_ring: f64,
    pub halo: f64,
    pub halo_opacity: f64,
    pub button: f64,
    pub glyph: f64,
    pub inset: f64,
    /// Times closer, one press of a button or a key.
    pub step: f64,
    /// The share of the map an arrow moves it.
    pub key_step: f64,
    /// The closest it goes, in times the whole world's size.
    pub max_zoom: f64,
}
fn map_from(component: &Value) -> Result<MapStyle, String> {
    let n = |k: &str| {
        component[k]
            .as_f64()
            .filter(|v| v.is_finite() && *v > 0.)
            .ok_or_else(|| format!("map: no {k}"))
    };
    let colour = |k: &str| {
        component[k]
            .as_str()
            .ok_or_else(|| format!("map: no {k}"))
            .and_then(parse_color)
    };
    Ok(MapStyle {
        min_width: n("minWidth")?,
        min_height: n("minHeight")?,
        sea: colour("sea")?,
        land: colour("land")?,
        hover: colour("hover")?,
        border: colour("border")?,
        border_width: n("borderWidth")?,
        plate: colour("plate")?,
        plate_edge: colour("plateEdge")?,
        plate_edge_width: n("plateEdgeWidth")?,
        marker: n("marker")?,
        marker_ring: n("markerRing")?,
        halo: n("halo")?,
        halo_opacity: n("haloOpacity")?,
        button: n("button")?,
        glyph: n("glyph")?,
        inset: n("inset")?,
        step: n("step")?,
        key_step: n("keyStep")?,
        max_zoom: n("maxZoom")?,
    })
}

/// Colour samples, outside glass; every field comes from `choices.swatch`.
#[derive(Clone, Debug, PartialEq)]
pub struct SwatchStyle {
    pub diameter: f64,
    pub border: f64,
    pub ring: f64,
    pub gap: f64,
    pub selected: Color,
    pub hover: Color,
    pub disabled_opacity: f64,
}
pub(crate) fn swatch_from(c: &Value, set: &Value) -> Result<SwatchStyle, String> {
    let n = |k: &str| {
        c[k].as_f64()
            .filter(|v| v.is_finite() && *v >= 0.)
            .ok_or_else(|| format!("swatch: no {k}"))
    };
    let color = |k: &str| -> Result<Color, String> {
        let word = c[k].as_str().ok_or_else(|| format!("swatch: no {k}"))?;
        let value = if word.starts_with("--") {
            set["tokens"][word]
                .as_str()
                .ok_or_else(|| format!("colour tokens: no {word}"))?
        } else {
            word
        };
        parse_color(value)
    };
    let s = SwatchStyle {
        diameter: n("diameter")?,
        border: n("border")?,
        ring: n("ring")?,
        gap: n("gap")?,
        selected: color("selectedColor")?,
        hover: color("hoverColor")?,
        disabled_opacity: n("disabledOpacity")?,
    };
    if [s.diameter, s.border, s.ring, s.gap]
        .iter()
        .any(|v| *v <= 0.)
        || s.border * 2. >= s.diameter
        || s.disabled_opacity > 1.
    {
        return Err("swatch: invalid measures".into());
    }
    Ok(s)
}

/// The kit's tiles (`components.json` `tile`, from `toolkit/tokens/tile.json`): `nk::Tile` and
/// `nk::SliderTile`, and the grid they lie on.
#[derive(Clone, Debug, PartialEq)]
pub struct TileStyle {
    /// A grid cell and the gap between two.
    pub cell: f64,
    pub gap: f64,
    /// A 2×2's corner.
    pub corner_square: f64,
    /// A row's distance from the tile's edge; a tall slider's fill from the glass.
    pub pad: f64,
    pub tall_pad: f64,
    /// A badge's circle, its gap to the titles and its inset from the pad.
    pub badge: f64,
    pub badge_gap: f64,
    pub badge_inset: f64,
    /// A tile's glyph.
    pub icon: f64,
    /// Title and subtitle sizes, the title's weight, the small size.
    pub title: f32,
    pub title_weight: f32,
    pub subtitle: f32,
    pub small: f32,
    /// A picture tile: its picture wide and square, the row's lead and gap, its actions'
    /// glyph and the room each takes wide and square, the square's text side.
    pub picture_wide: f64,
    pub picture_square: f64,
    /// The picture's own corner wide and square, and the glyph in its place without one.
    pub picture_corner_wide: f64,
    pub picture_corner_square: f64,
    pub picture_icon: f64,
    pub picture_lead: f64,
    pub picture_gap: f64,
    pub action_glyph: f64,
    pub action_room_wide: f64,
    pub action_room_square: f64,
    pub picture_side: f64,
    /// Above and below a square picture tile's titles.
    pub picture_between: f64,
    /// A 1×2 slider: its value's distance from the top and its height, its icon's from the
    /// bottom.
    pub tall_top: f64,
    pub tall_value: f64,
    pub tall_bottom: f64,
    /// A 4×1 slider: its lead, its icons, their gap to the slider, the value's width.
    pub slider_lead: f64,
    pub slider_icon: f64,
    pub slider_gap: f64,
    pub slider_value: f64,
}
fn tile_from(v: &Value) -> Result<TileStyle, String> {
    let n = |path: &[&str]| -> Result<f64, String> {
        path.iter()
            .fold(v, |v, k| &v[*k])
            .as_f64()
            .filter(|x| x.is_finite() && *x >= 0.)
            .ok_or_else(|| format!("tile: no {}", path.join(".")))
    };
    Ok(TileStyle {
        cell: n(&["grid", "cell"])?,
        gap: n(&["grid", "gap"])?,
        corner_square: n(&["cornerSquare"])?,
        pad: n(&["pad"])?,
        tall_pad: n(&["tallPad"])?,
        badge: n(&["badge", "size"])?,
        badge_gap: n(&["badge", "gap"])?,
        badge_inset: n(&["badge", "inset"])?,
        icon: n(&["icon"])?,
        title: n(&["text", "title"])? as f32,
        title_weight: n(&["text", "titleWeight"])? as f32,
        subtitle: n(&["text", "subtitle"])? as f32,
        small: n(&["text", "small"])? as f32,
        picture_wide: n(&["picture", "wide"])?,
        picture_square: n(&["picture", "square"])?,
        picture_corner_wide: n(&["picture", "cornerWide"])?,
        picture_corner_square: n(&["picture", "cornerSquare"])?,
        picture_icon: n(&["picture", "icon"])?,
        picture_lead: n(&["picture", "lead"])?,
        picture_gap: n(&["picture", "gap"])?,
        action_glyph: n(&["picture", "glyph"])?,
        action_room_wide: n(&["picture", "roomWide"])?,
        action_room_square: n(&["picture", "roomSquare"])?,
        picture_side: n(&["picture", "side"])?,
        picture_between: n(&["picture", "between"])?,
        tall_top: n(&["tall", "top"])?,
        tall_value: n(&["tall", "value"])?,
        tall_bottom: n(&["tall", "bottom"])?,
        slider_lead: n(&["slider", "lead"])?,
        slider_icon: n(&["slider", "icon"])?,
        slider_gap: n(&["slider", "gap"])?,
        slider_value: n(&["slider", "value"])?,
    })
}

/// `nk::NotificationCard`'s measures (`toolkit/tokens/notification.json`).
#[derive(Clone, Debug, PartialEq)]
pub struct NotificationStyle {
    /// The card's corner, and an open card's big picture's, on the radius scale.
    pub corner: Radius,
    pub hero_corner: Radius,
    /// The app icon and the thumbnail beside the text.
    pub art: f64,
    pub line_height: f32,
    pub title: f32,
    pub title_weight: f32,
    pub age: f32,
    pub count: f32,
    pub count_weight: f32,
    pub body: f32,
    pub action: f32,
    pub error: f32,
    /// The body's lines folded (and the room it keeps however short) and open; an error's.
    pub lines_folded: usize,
    pub lines_open: usize,
    pub lines_error: usize,
    /// The close and show-more glyphs.
    pub glyph: f64,
    /// A picture spans an open card when its source is at least this wide, at a height
    /// between the two bounds.
    pub hero_source: u32,
    pub hero_min: f64,
    pub hero_max: f64,
}
impl NotificationStyle {
    /// How tall a `w`×`h` picture is across `across` px of an open card: None when it is too
    /// small to span it (a chat avatar), and keeps its thumbnail.
    pub fn hero_height(&self, across: f64, (w, h): (u32, u32)) -> Option<f64> {
        (w >= self.hero_source && w > 0 && across > 0.).then(|| {
            (across * f64::from(h) / f64::from(w))
                .round()
                .clamp(self.hero_min, self.hero_max)
        })
    }
}
fn notification_from(v: &Value) -> Result<NotificationStyle, String> {
    let n = |path: &[&str]| -> Result<f64, String> {
        path.iter()
            .fold(v, |v, k| &v[*k])
            .as_f64()
            .filter(|x| x.is_finite() && *x >= 0.)
            .ok_or_else(|| format!("notification: no {}", path.join(".")))
    };
    let radius = |k: &str| -> Result<Radius, String> {
        let name = v[k]
            .as_str()
            .ok_or_else(|| format!("notification: no {k}"))?;
        Radius::ALL
            .into_iter()
            .find(|r| r.token() == name)
            .ok_or_else(|| format!("notification: {k} {name} is not on the radius scale"))
    };
    let (min, max) = (n(&["hero", "min"])?, n(&["hero", "max"])?);
    if min > max {
        return Err("notification: hero.min above hero.max".into());
    }
    Ok(NotificationStyle {
        corner: radius("corner")?,
        hero_corner: radius("heroCorner")?,
        art: n(&["art"])?,
        line_height: n(&["lineHeight"])? as f32,
        title: n(&["text", "title"])? as f32,
        title_weight: n(&["text", "titleWeight"])? as f32,
        age: n(&["text", "age"])? as f32,
        count: n(&["text", "count"])? as f32,
        count_weight: n(&["text", "countWeight"])? as f32,
        body: n(&["text", "body"])? as f32,
        action: n(&["text", "action"])? as f32,
        error: n(&["text", "error"])? as f32,
        lines_folded: n(&["lines", "folded"])? as usize,
        lines_open: n(&["lines", "open"])? as usize,
        lines_error: n(&["lines", "error"])? as usize,
        glyph: n(&["glyph"])?,
        hero_source: n(&["hero", "source"])? as u32,
        hero_min: min,
        hero_max: max,
    })
}

/// `nk::IconItem`'s and an icon grid's measures (`toolkit/tokens/icon-grid.json`).
#[derive(Clone, Debug, PartialEq)]
pub struct IconGridStyle {
    /// A square cell, its icon, from its top to the icon and from the icon to the name.
    pub cell: f64,
    pub icon: f64,
    pub top: f64,
    pub name_gap: f64,
    pub name: f32,
    pub name_weight: f32,
    pub lines: usize,
    /// The highlight's corner, and the "new" dot's size.
    pub corner: f64,
    pub dot: f64,
    /// Between two cells; at most this many columns and rows in view.
    pub gap: f64,
    pub columns: usize,
    pub rows: usize,
    /// A panel of icons under a floating search: from its edge to the search (top, side),
    /// the search's height, from it to the first row at rest, the panel's corner, and the
    /// graded blur from the panel's top edge to the search's bottom.
    pub inset_top: f64,
    pub inset_side: f64,
    pub search: f64,
    pub below: f64,
    pub panel_corner: f64,
    pub blur_curve: Vec<f64>,
}
fn icon_grid_from(v: &Value) -> Result<IconGridStyle, String> {
    let n = |path: &[&str]| -> Result<f64, String> {
        path.iter()
            .fold(v, |v, k| &v[*k])
            .as_f64()
            .filter(|x| x.is_finite() && *x >= 0.)
            .ok_or_else(|| format!("iconGrid: no {}", path.join(".")))
    };
    let count = |path: &[&str]| -> Result<usize, String> {
        n(path).and_then(|x| {
            (x >= 1.)
                .then_some(x as usize)
                .ok_or_else(|| format!("iconGrid: {} below 1", path.join(".")))
        })
    };
    let blur_curve: Vec<f64> = v["panel"]["blurCurve"]
        .as_array()
        .ok_or("iconGrid: no panel.blurCurve")?
        .iter()
        .map(|x| {
            x.as_f64()
                .filter(|x| (0.0..=1.0).contains(x))
                .ok_or_else(|| "iconGrid: panel.blurCurve outside 0..1".to_string())
        })
        .collect::<Result<_, _>>()?;
    if blur_curve.len() < 2 {
        return Err("iconGrid: panel.blurCurve needs two steps".into());
    }
    Ok(IconGridStyle {
        cell: n(&["item", "cell"])?,
        icon: n(&["item", "icon"])?,
        top: n(&["item", "top"])?,
        name_gap: n(&["item", "nameGap"])?,
        name: n(&["item", "name"])? as f32,
        name_weight: n(&["item", "nameWeight"])? as f32,
        lines: count(&["item", "lines"])?,
        corner: n(&["item", "corner"])?,
        dot: n(&["item", "dot"])?,
        gap: n(&["grid", "gap"])?,
        columns: count(&["grid", "columns"])?,
        rows: count(&["grid", "rows"])?,
        inset_top: n(&["panel", "inset", "top"])?,
        inset_side: n(&["panel", "inset", "side"])?,
        search: n(&["panel", "search"])?,
        below: n(&["panel", "below"])?,
        panel_corner: n(&["panel", "corner"])?,
        blur_curve,
    })
}

impl TileStyle {
    pub fn from_tokens(component: &Value) -> Result<Self, String> {
        tile_from(component)
    }
}

impl IconGridStyle {
    pub fn from_tokens(component: &Value) -> Result<Self, String> {
        icon_grid_from(component)
    }
}

impl NotificationStyle {
    pub fn from_tokens(component: &Value) -> Result<Self, String> {
        notification_from(component)
    }
}

/// What the pieces that tell something are measured by (`components.json` `status`, from
/// `toolkit/tokens/status.json`): `nk::EmptyState` (VIEW.md §22), `nk::Toast` (§23),
/// `nk::CapacityBar`, `nk::Avatar` and `nk::InlineFeedback`.
#[derive(Clone, Debug, PartialEq)]
pub struct NoticeStyle {
    pub empty_icon: f64,
    pub empty_icon_compact: f64,
    /// The empty state's texts are at most this wide.
    pub empty_width: f64,
    pub icon_gap: Space,
    pub text_gap: Space,
    pub child_gap: Space,
    /// A toast's room from its view's edge, its padding, the gap between its parts, the width
    /// its text wraps at, how long it stays, and its close glyph.
    pub toast_inset: Space,
    pub toast_padding: (Space, Space),
    pub toast_gap: Space,
    pub toast_width: f64,
    pub toast_timeout: std::time::Duration,
    pub toast_close: f64,
    /// `nk::CapacityBar`: its height and most rounded corner, the room between parts and the
    /// least a part is wide, the free room's hatching, a legend's dot, and how strong the
    /// colour of an ordinary part is.
    pub capacity_thickness: f64,
    pub capacity_radius: f64,
    pub capacity_gap: f64,
    pub capacity_least: f64,
    pub capacity_hatch: f64,
    pub capacity_hatch_width: f64,
    pub capacity_dot: f64,
    pub capacity_neutral: f64,
    /// `nk::Avatar`: its text's and its glyph's size, over its own.
    pub avatar_text: f64,
    pub avatar_glyph: f64,
    /// `nk::InlineFeedback`: its glyph's size and gap, the most lines its words wrap to, and
    /// its glyphs for a note and for a warning or an error.
    pub feedback_icon: f64,
    pub feedback_gap: f64,
    pub feedback_lines: usize,
    pub feedback_info: String,
    pub feedback_warning: String,
}
fn notice_from(component: &Value) -> Result<NoticeStyle, String> {
    let n = |part: &str, k: &str| {
        component[part][k]
            .as_f64()
            .filter(|v| v.is_finite() && *v >= 0.)
            .ok_or_else(|| format!("status: no {part}.{k}"))
    };
    let step = |part: &str, k: &str| -> Result<Space, String> {
        let step = n(part, k)?;
        Space::ALL
            .into_iter()
            .find(|s| format!("{s:?}") == format!("S{step}"))
            .ok_or_else(|| format!("status: {part}.{k} is not a spacing step: {step}"))
    };
    let space = |k: &str| step("empty", k);
    let glyph = |k: &str| -> Result<String, String> {
        component["feedback"][k]
            .as_str()
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
            .ok_or_else(|| format!("status: no feedback.{k}"))
    };
    Ok(NoticeStyle {
        empty_icon: n("empty", "iconSize")?,
        empty_icon_compact: n("empty", "compactIconSize")?,
        empty_width: n("empty", "maxWidth")?,
        icon_gap: space("iconGap")?,
        text_gap: space("textGap")?,
        child_gap: space("childGap")?,
        toast_inset: step("toast", "inset")?,
        toast_padding: (step("toast", "paddingY")?, step("toast", "paddingX")?),
        toast_gap: step("toast", "gap")?,
        toast_width: n("toast", "maxWidth")?,
        toast_timeout: std::time::Duration::from_secs_f64(n("toast", "timeoutMs")? / 1000.),
        toast_close: n("toast", "closeIconSize")?,
        capacity_thickness: n("capacity", "thickness")?,
        capacity_radius: n("capacity", "radius")?,
        capacity_gap: n("capacity", "gap")?,
        capacity_least: n("capacity", "minPart")?,
        // The hatching is drawn a step at a time: never none.
        capacity_hatch: n("capacity", "hatch")?.max(1.),
        capacity_hatch_width: n("capacity", "hatchWidth")?,
        capacity_dot: n("capacity", "dot")?,
        capacity_neutral: n("capacity", "neutralOpacity")?.min(1.),
        avatar_text: n("avatar", "textRatio")?,
        avatar_glyph: n("avatar", "glyphRatio")?,
        feedback_icon: n("feedback", "iconSize")?,
        feedback_gap: n("feedback", "gap")?,
        feedback_lines: (n("feedback", "lines")? as usize).max(1),
        feedback_info: glyph("info")?,
        feedback_warning: glyph("warning")?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use nk_platform::{exports::Exports, portal::Appearance};

    /// A style is read when its piece is first drawn, so what an install would get wrong is
    /// found here, on the real export and in every look.
    #[test]
    fn every_style_reads_from_the_generated_export() {
        let root = std::env::var_os("NK_SETTINGS_DATA").map_or_else(
            || {
                std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                    .join("../../../build/settings-data")
            },
            std::path::PathBuf::from,
        );
        if !root.join("version").exists() && std::env::var_os("NK_REQUIRE_EXPORT").is_none() {
            eprintln!("skipped: no build/settings-data (set NK_REQUIRE_EXPORT to require it)");
            return;
        }
        let exports = Exports::load(&root).unwrap();
        for dark in [true, false] {
            for reduce_transparency in [true, false] {
                let look = nk_view::WindowStyle::load(
                    &exports,
                    &Appearance {
                        accent: [0., 0.5, 1.],
                        dark,
                        reduce_transparency,
                        window_background: "opaque".into(),
                        reduced_motion: false,
                        font: "Inter 11".into(),
                        fixed_width_font: "monospace 11".into(),
                        text_scale: 1.,
                    },
                )
                .unwrap();
                let sheet = &look.tokens.sheet;
                sheet.check::<BadgeStyle>().unwrap();
                sheet.check::<ChooserStyle>().unwrap();
                sheet.check::<CropperStyle>().unwrap();
                sheet.check::<MapStyle>().unwrap();
                sheet.check::<SwatchStyle>().unwrap();
                sheet.check::<TileStyle>().unwrap();
                sheet.check::<IconGridStyle>().unwrap();
                sheet.check::<NotificationStyle>().unwrap();
                sheet.check::<NoticeStyle>().unwrap();
            }
        }
    }
}
