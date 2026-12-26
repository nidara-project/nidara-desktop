// SPDX-License-Identifier: LGPL-3.0-or-later
//! What every window or surface built on a view needs from the kit (VIEW.md §13.2): the
//! tokens in an appearance, the keys the view understands, and the interface glyphs.
use crate::state::KeyInput;
use crate::tokens::{
    InkStyle, Motion, Radii, Spacing, Tokens, Washes, button_from, check_from, disclosure_from,
    dropdown_from, entry_from, list_from, scrollbar_from, segmented_from, slider_from, switch_from,
};
use nk_platform::{exports::Exports, portal::Appearance};
use serde::{Deserialize, Serialize};
use std::{collections::HashMap, sync::Arc};

impl Tokens {
    /// The kit's tokens in `appearance`, from the exported settings data. The shell passes
    /// its always-dark skin; an application passes the portal's appearance as it is.
    pub fn load(e: &Exports, appearance: &Appearance) -> Result<Self, String> {
        let mut own = Self::load_one(e, appearance)?;
        if !appearance.dark {
            let dark = Appearance {
                dark: true,
                ..appearance.clone()
            };
            own.dark = Some(std::sync::Arc::new(Self::load_one(e, &dark)?));
        }
        Ok(own)
    }
    fn load_one(e: &Exports, appearance: &Appearance) -> Result<Self, String> {
        let set = e.tokens(appearance)?;
        let colors = serde_json::json!({ "tokens": set.colors });
        let radii = Radii::from_static(&e.statics)?;
        Ok(Self {
            focus: crate::tokens::focus_from(&set.components["focus"], &colors)?,
            list: list_from(&set.components["list"], &colors)?,
            spacing: Spacing::from_static(&e.statics)?,
            check: check_from(&set.components["check"], &colors, &radii)?,
            dropdown: dropdown_from(
                &set.components["dropdown"],
                &colors,
                &radii,
                &Spacing::from_static(&e.statics)?,
            )?,
            segmented: segmented_from(&set.components["choices"]["segmented"], &colors, &radii)?,
            card: crate::tokens::card_from(&set.components["choices"]["card"], &colors)?,
            entry: entry_from(&set.components["search"], &colors)?,
            disclosure: disclosure_from(set.components, &e.statics)?,
            radii,
            motion: Motion::from_static(&e.statics)?,
            look: InkStyle::from_colors(&colors)?,
            washes: Washes::from_glass(&e.glass, appearance.dark, appearance.reduce_transparency)?,
            scrollbar: scrollbar_from(&set.components["scrollbar"], &colors)?,
            slider: slider_from(&set.components["range"])?,
            switch: switch_from(&set.components["switch"], &colors)?,
            shortcut: crate::tokens::shortcut_from(&set.components["shortcut"], &colors)?,
            frame: crate::tokens::frame_from(&set.components["frame"], &colors)?,
            status: crate::tokens::status_from(&set.components["status"], &colors)?,
            structure: crate::tokens::structure_from(&set.components["structure"], &colors)?,
            adaptive: crate::tokens::adaptive_from(&set.components["adaptive"])?,
            table: crate::tokens::table_from(&set.components["table"])?,
            tabs: crate::tokens::tabs_from(&set.components["tabs"])?,
            tooltip: crate::tokens::tooltip_from(&set.components["tooltip"])?,
            glass_group: crate::tokens::glass_group_from(&set.components["glassGroup"])?,
            popover: crate::tokens::popover_from(&set.components["popover"])?,
            bar: crate::tokens::bar_from(&set.components["bar"])?,
            color: crate::tokens::color_from(&set.components["color"])?,
            button: button_from(&set.components["button"], &colors)?,
            picture: crate::tokens::picture_from(
                &set.components["picture"],
                &colors,
                &Radii::from_static(&e.statics)?,
            )?,

            dark: None,
            sheet: crate::Sheet::new(set.components.clone(), colors),
            row_height: e.statics["ts"]["ROW_HEIGHT"]["single"]
                .as_f64()
                .filter(|v| v.is_finite() && *v > 0.)
                .ok_or("static.json: no ROW_HEIGHT.single")?,
            double_click: crate::tokens::double_click_from(&set.components["header"])?,
        })
    }
}

impl KeyInput {
    /// What a key means to a view, by its keysym: Tab and Shift+Tab, Enter or Space, the
    /// arrows, Page Up and Page Down, Home and End (with Ctrl: a region's ends). None for a
    /// key the view has no meaning for; the surface handles that one itself. A surface that
    /// gives an arrow another meaning (a list's Down as the next row) maps it before this.
    /// None with Alt held: Alt and an arrow is a shortcut, never a step in a list.
    pub fn from_key(key: &nk_wayland::Key) -> Option<Self> {
        if key.alt {
            return None;
        }
        Some(match key.sym {
            0xff09 if key.shift => Self::ShiftTab,
            0xff09 => Self::Tab,
            0xfe20 => Self::ShiftTab,
            0xff0d | 0xff8d | 0x20 => Self::Activate,
            0xff51 => Self::Left,
            0xff52 => Self::Up,
            0xff53 => Self::Right,
            0xff54 => Self::Down,
            0xff55 => Self::PageUp,
            0xff56 => Self::PageDown,
            0xff50 if key.ctrl => Self::Home,
            0xff57 if key.ctrl => Self::End,
            0xff50 => Self::LineStart,
            0xff57 => Self::LineEnd,
            _ => return None,
        })
    }
}

/// The interface glyphs (`nd-` names) a view draws, each looked up once per size. What is
/// not found is logged once and drawn as nothing.
#[derive(Clone)]
pub struct Glyphs {
    inner: std::rc::Rc<std::cell::RefCell<GlyphCache>>,
}
struct GlyphCache {
    icons: nk_icons::Icons,
    /// Symbolic glyphs an app brings itself, by name, before the theme's (`add`).
    own: HashMap<String, Arc<nk_icons::Icon>>,
    cache: HashMap<(String, u32), Option<Arc<nk_icons::Icon>>>,
    pictures: HashMap<String, Arc<nk_render::Raster>>,
    /// The pictures the kit takes itself: a tab's page as last seen (VIEW.md §30), apart from
    /// the app's so `set_pictures` never drops them.
    thumbnails: HashMap<String, Arc<nk_render::Raster>>,
    app_theme: String,
    app_cache: HashMap<(String, u32), Option<Arc<nk_render::Raster>>>,
}
impl Glyphs {
    pub fn new(icons: nk_icons::Icons) -> Self {
        Self {
            inner: std::rc::Rc::new(std::cell::RefCell::new(GlyphCache {
                icons,
                own: HashMap::new(),
                cache: HashMap::new(),
                pictures: HashMap::new(),
                thumbnails: HashMap::new(),
                app_theme: "hicolor".into(),
                app_cache: HashMap::new(),
            })),
        }
    }
    /// A symbolic glyph of the app's own (a product mark), drawn in the ink like any other.
    /// `name` must not be an `nd-` name: those are the theme's.
    pub fn add(&mut self, name: &str, svg: &[u8]) -> Result<(), String> {
        if name.starts_with("nd-") {
            return Err(format!("{name}: nd- names are the icon theme's"));
        }
        let icon = nk_icons::Icon::parse(svg)?;
        let mut inner = self.inner.borrow_mut();
        inner.cache.retain(|(n, _), _| n != name);
        inner.own.insert(name.to_owned(), Arc::new(icon));
        Ok(())
    }
    /// Rasters an `nk::Image::picture` or a component names, by identifier: what a
    /// surface that is not an `Window` supplies itself (the lock screen's avatars).
    pub fn set_pictures(&mut self, pictures: HashMap<String, Arc<nk_render::Raster>>) {
        self.inner.borrow_mut().pictures = pictures;
    }
    pub(crate) fn picture(&self, name: &str) -> Option<Arc<nk_render::Raster>> {
        let cache = self.inner.borrow();
        cache
            .pictures
            .get(name)
            .or_else(|| cache.thumbnails.get(name))
            .cloned()
    }
    /// A picture the kit took, under `id` (a tab's page, `TabOverview::thumbnail_id`).
    pub(crate) fn set_thumbnail(&self, id: String, raster: Arc<nk_render::Raster>) {
        self.inner.borrow_mut().thumbnails.insert(id, raster);
    }
    /// Drops the kit's pictures `keep` says no to: a closed tab's page.
    pub(crate) fn retain_thumbnails(&self, keep: impl Fn(&str) -> bool) {
        self.inner.borrow_mut().thumbnails.retain(|id, _| keep(id));
    }
    pub fn set_app_icon_theme(&mut self, theme: &str) {
        let mut cache = self.inner.borrow_mut();
        if cache.app_theme != theme {
            cache.app_theme = theme.to_owned();
            cache.app_cache.clear();
        }
    }

    pub(crate) fn app_icon(&mut self, name: &str, size: f64) -> Option<Arc<nk_render::Raster>> {
        if name.is_empty() || name.contains('/') {
            return None;
        }
        let px = size.round() as u32;
        let mut inner = self.inner.borrow_mut();
        let GlyphCache {
            app_theme,
            app_cache,
            ..
        } = &mut *inner;
        let key = (name.to_owned(), px);
        if let Some(cached) = app_cache.get(&key) {
            return cached.clone();
        }
        let art = nk_icons::find_app_icon(app_theme, name, px, &nk_icons::search_path(), &[])
            .and_then(|path| nk_icons::read_app_icon(&path, px))
            .and_then(|(w, h, pixels)| {
                nk_render::Raster::from_rgba(w as u16, h as u16, pixels).ok()
            })
            .map(Arc::new);
        app_cache.insert(key, art.clone());
        art
    }

    pub fn get(&mut self, name: &str, size: f64) -> Option<Arc<nk_icons::Icon>> {
        if name.is_empty() {
            return None;
        }
        let px = size.round() as u32;
        let mut inner = self.inner.borrow_mut();
        if let Some(own) = inner.own.get(name) {
            return Some(own.clone());
        }
        let GlyphCache { icons, cache, .. } = &mut *inner;
        cache
            .entry((name.to_string(), px))
            .or_insert_with(|| {
                icons
                    .get(name, px)
                    .map_err(|e| eprintln!("nk-view: no glyph {name}: {e}"))
                    .ok()
            })
            .clone()
    }
}

/// A step of the type scale (`$fse-*`): sizes relative to the user's interface font.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Type {
    Mini,
    Caption,
    Small,
    Body,
    Subtitle,
    Title3,
    Title2,
    Title1,
}
impl Type {
    pub const ALL: [Type; 8] = [
        Type::Mini,
        Type::Caption,
        Type::Small,
        Type::Body,
        Type::Subtitle,
        Type::Title3,
        Type::Title2,
        Type::Title1,
    ];
    pub fn token(self) -> &'static str {
        match self {
            Type::Mini => "fse-mini",
            Type::Caption => "fse-caption",
            Type::Small => "fse-small",
            Type::Body => "fse-body",
            Type::Subtitle => "fse-subtitle",
            Type::Title3 => "fse-title-3",
            Type::Title2 => "fse-title-2",
            Type::Title1 => "fse-title-1",
        }
    }
}

/// A weight of the scale (`$fw-*`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Weight {
    Regular,
    Medium,
    Semibold,
    Bold,
}
impl Weight {
    pub const ALL: [Weight; 4] = [
        Weight::Regular,
        Weight::Medium,
        Weight::Semibold,
        Weight::Bold,
    ];
    pub fn token(self) -> &'static str {
        match self {
            Weight::Regular => "fw-regular",
            Weight::Medium => "fw-medium",
            Weight::Semibold => "fw-semibold",
            Weight::Bold => "fw-bold",
        }
    }
}

/// How a text is written: a step and weight of the type scale, which every piece has of its
/// own (VIEW.md, "Every piece brings its type"), or a style given whole. It is found in the
/// window's scale when the text is laid out, so a view names it without having the scale.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum TypeStyle {
    Scale(Type, Weight),
    /// The step with its lines centred on each other (`nk::Label::centered`).
    Centred(Type, Weight),
    Given(Box<nk_text::TextStyle>),
}
impl TypeStyle {
    pub const BODY: Self = Self::Scale(Type::Body, Weight::Regular);
    pub const SMALL: Self = Self::Scale(Type::Small, Weight::Regular);
    pub const CAPTION: Self = Self::Scale(Type::Caption, Weight::Regular);
    pub fn of<'a>(&'a self, types: &'a TypeScale) -> &'a nk_text::TextStyle {
        match self {
            Self::Scale(t, w) => types.step(*t, *w),
            Self::Centred(t, w) => types.centred(*t, *w),
            Self::Given(style) => style,
        }
    }
    pub(crate) fn centered(self) -> Self {
        match self {
            Self::Scale(t, w) | Self::Centred(t, w) => Self::Centred(t, w),
            Self::Given(mut style) => {
                style.alignment = nk_text::Alignment::Center;
                Self::Given(style)
            }
        }
    }
    pub(crate) fn is_centered(&self) -> bool {
        match self {
            Self::Scale(..) => false,
            Self::Centred(..) => true,
            Self::Given(style) => style.alignment == nk_text::Alignment::Center,
        }
    }
}
impl From<nk_text::TextStyle> for TypeStyle {
    fn from(style: nk_text::TextStyle) -> Self {
        Self::Given(Box::new(style))
    }
}
/// The step at its regular weight.
impl From<Type> for TypeStyle {
    fn from(t: Type) -> Self {
        Self::Scale(t, Weight::Regular)
    }
}
impl From<(Type, Weight)> for TypeStyle {
    fn from((t, w): (Type, Weight)) -> Self {
        Self::Scale(t, w)
    }
}

/// The type scale on the user's interface font: `style(Type::Small, Weight::Medium)` is
/// that font at `$fse-small` and `$fw-medium`. A text's size is never a number in a view.
#[derive(Clone, Debug, PartialEq)]
pub struct TypeScale {
    base: nk_text::TextStyle,
    /// Every step at every weight, then all of them centred.
    steps: Vec<nk_text::TextStyle>,
    /// `$fs-display` (px) and `$fw-display`: the hero clock's register, outside the ramp.
    display: (f32, f32),
    fixed_width: String,
}
/// The line height of interface text.
const LINE_HEIGHT: f32 = 1.3;
impl TypeScale {
    /// From the exported statics and the appearance's interface font and text scale.
    pub fn load(e: &Exports, appearance: &Appearance) -> Result<Self, String> {
        let base =
            nk_platform::styles::font_style(&appearance.font, appearance.text_scale, LINE_HEIGHT)?;
        let mut scale = Self::from_static(&e.statics, base)?;
        // Only its family: its size follows the text beside it, as every step does.
        if let Ok(font) = nk_platform::styles::font_style(&appearance.fixed_width_font, 1., 1.) {
            scale.fixed_width = font.family;
        }
        Ok(scale)
    }
    /// From `static.json` (`"fse-small": "0.93em"`, `"fw-medium": "500"`) over `base`.
    pub fn from_static(
        statics: &serde_json::Value,
        base: nk_text::TextStyle,
    ) -> Result<Self, String> {
        let read = |key: &str, suffix: &str| -> Result<f32, String> {
            let raw = statics["scss"][key]
                .as_str()
                .ok_or_else(|| format!("static.json: no {key}"))?;
            raw.strip_suffix(suffix)
                .unwrap_or(raw)
                .trim()
                .parse::<f32>()
                .ok()
                .filter(|v| v.is_finite() && *v > 0.)
                .ok_or_else(|| format!("static.json: {key} is {raw:?}"))
        };
        let mut sizes = [0.; 8];
        for (i, t) in Type::ALL.iter().enumerate() {
            sizes[i] = read(t.token(), "em")?;
        }
        let mut weights = [0.; 4];
        for (i, w) in Weight::ALL.iter().enumerate() {
            weights[i] = read(w.token(), "")?;
        }
        let display = (read("fs-display", "px")?, read("fw-display", "")?);
        let mut steps: Vec<_> = sizes
            .iter()
            .flat_map(|size| weights.iter().map(move |weight| (size, weight)))
            .map(|(size, weight)| nk_text::TextStyle {
                size: base.size * size,
                weight: *weight,
                ..base.clone()
            })
            .collect();
        steps.extend(steps.clone().into_iter().map(|style| nk_text::TextStyle {
            alignment: nk_text::Alignment::Center,
            ..style
        }));
        Ok(Self {
            base,
            steps,
            display,
            fixed_width: "monospace".into(),
        })
    }
    /// The DISPLAY register (`scale.json`): the lock and login screens' hero clock, the one
    /// text deliberately outside the type scale, in the user's font at a fixed size and its
    /// own hairline weight, with titles' tight line height.
    pub fn display(&self) -> nk_text::TextStyle {
        nk_text::TextStyle {
            size: self.display.0,
            weight: self.display.1,
            line_height: 1.2,
            ..self.base.clone()
        }
    }
    /// A step in the fixed-width font the person chose, for code, paths or columns of figures:
    /// `nk::text(code).style(look.types.fixed_width(Type::Body, Weight::Regular))`.
    pub fn fixed_width(&self, t: Type, w: Weight) -> nk_text::TextStyle {
        nk_text::TextStyle {
            family: self.fixed_width.clone(),
            ..self.style(t, w)
        }
    }
    pub fn style(&self, t: Type, w: Weight) -> nk_text::TextStyle {
        self.step(t, w).clone()
    }
    fn step(&self, t: Type, w: Weight) -> &nk_text::TextStyle {
        &self.steps[t as usize * Weight::ALL.len() + w as usize]
    }
    fn centred(&self, t: Type, w: Weight) -> &nk_text::TextStyle {
        &self.steps[self.steps.len() / 2 + t as usize * Weight::ALL.len() + w as usize]
    }
}
