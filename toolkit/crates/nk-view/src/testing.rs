// SPDX-License-Identifier: LGPL-3.0-or-later
//! What tests build views with, here and in the crates over this one (feature `testing`): the
//! kit's own styles, a font, and what a laid view shows. Never in a program.
pub use crate::components::thumbnail_id;
pub use crate::layout::What;
use crate::tokens::*;
use crate::*;
use nk_text::{FontSet, ParleyBackend, TextStyle};
use serde_json::json;
use std::sync::Arc;
use std::time::{Duration, Instant};

pub fn backend() -> ParleyBackend {
    ParleyBackend::new(Arc::new(FontSet::discover_required().unwrap())).unwrap()
}
pub fn statics() -> serde_json::Value {
    json!({"scss": {"space-1": "4px", "space-2": "8px", "space-3": "12px", "space-4": "16px",
        "space-5": "20px", "space-6": "24px", "space-8": "32px", "space-10": "40px",
        "ease": "cubic-bezier(0.4, 0, 0.2, 1)", "ease-emphasized": "cubic-bezier(0.2, 0, 0, 1)",
        "dur-fast": "100ms", "dur-base": "180ms", "dur-slow": "260ms"},
        "ts": {"RADIUS": {"xs": 6, "sm": 10, "md": 16, "lg": 24, "xl": 32}}})
}
pub fn glass() -> serde_json::Value {
    let states = |a: f64| {
        json!({"fadeMs": 150,
            "hover": {"wash": {"r": 1, "g": 1, "b": 1, "a": a}},
            "press": {"wash": {"r": 1, "g": 1, "b": 1, "a": 0.2}},
            "destructiveHover": {"wash": {"r": 0.82, "g": 0.2, "b": 0.22, "a": 0.9}},
            "destructivePress": {"wash": {"r": 0.69, "g": 0.16, "b": 0.18, "a": 0.9}}})
    };
    json!({"variants": [
        {"dark": true, "reduceTransparency": false, "pieces": {"control": [{"states": states(0.08)}]}},
        {"dark": false, "reduceTransparency": false, "pieces": {"control": [{"states": states(0.06)}]}},
    ]})
}
fn colors() -> serde_json::Value {
    json!({"tokens": {"--nidara-text": "#ffffff", "--nidara-text-secondary": "rgba(255, 255, 255, 0.8)",
        "--nidara-text-dim": "rgba(255, 255, 255, 0.6)", "--nidara-accent": "#0088FF",
        "--nidara-state-selected": "rgba(0, 136, 255, 0.22)",
        "--nidara-surface-raised": "rgba(255, 255, 255, 0.24)", "--nidara-on": "#ffffff",
        "--nidara-surface": "rgba(255, 255, 255, 0.08)", "--nidara-border": "rgba(255, 255, 255, 0.2)",
        "--nidara-thumb": "#ffffff", "--nidara-text-disabled": "rgba(255, 255, 255, 0.3)",
        "--nidara-surface-hover": "rgba(255, 255, 255, 0.12)",
        "--nidara-surface-active": "rgba(255, 255, 255, 0.18)",
        "--nidara-surface-strong": "rgba(255, 255, 255, 0.30)", "--nidara-accent-fg": "#ffffff",
        "--nidara-surface-back": "rgba(255, 255, 255, 0.04)", "--nidara-accent-30": "rgba(0, 136, 255, 0.3)", "--nidara-radius-pill": "9999px", "--nidara-bg": "rgba(23, 23, 23, 1.00)", "--nidara-danger":"#ff3b30", "--nidara-warning": "#ff9500", "--nidara-success": "#30d158"}})
}
pub fn tokens() -> Tokens {
    let set = colors();
    Tokens {
        dark: None,
        focus: focus_from(&serde_json::from_str::<serde_json::Value>(include_str!("../../../tokens/focus.json")).unwrap()["default"], &set).unwrap(),
        list: crate::tokens::ListStyle{inset:4.,hover_opacity:0.08,separator_px:1.,separator:nk_render::Color::new([1.,0.,0.,1.])},
        spacing: Spacing::from_static(&statics()).unwrap(),
        radii: Radii::from_static(&statics()).unwrap(),
        motion: Motion::from_static(&statics()).unwrap(),
        look: InkStyle::from_colors(&set).unwrap(),
        washes: Washes::from_glass(&glass(), true, false).unwrap(),
        scrollbar: scrollbar_from(&scrollbar(), &set).unwrap(),
        slider: slider_from(
            &json!({"slider": {"width": 140, "track": 6, "thumbRadius": 9,
            "valueGap": 12, "fillOpacity": 0.9, "disabledOpacity": 0.45, "pageSteps": 10, "iconSize": 16,
            "iconOpacity": 0.5, "iconGap": 12}}),
        )
        .unwrap(),
        switch: switch_from(&switch(), &set).unwrap(),
        shortcut: crate::tokens::shortcut_from(&shortcut(), &set).unwrap(),
        frame: crate::tokens::frame_from(&frame(), &set).unwrap(),
        status: crate::tokens::status_from(
            &serde_json::from_str::<serde_json::Value>(include_str!("../../../tokens/status.json"))
                .unwrap()["default"],
            &set,
        )
        .unwrap(),
        structure: crate::tokens::structure_from(
            &serde_json::from_str::<serde_json::Value>(include_str!(
                "../../../tokens/structure.json"
            ))
            .unwrap()["default"],
            &set,
        )
        .unwrap(),
        adaptive: crate::tokens::adaptive_from(
            &serde_json::from_str::<serde_json::Value>(include_str!(
                "../../../tokens/adaptive.json"
            ))
            .unwrap()["default"],
        )
        .unwrap(),
        table: crate::tokens::table_from(
            &serde_json::from_str::<serde_json::Value>(include_str!("../../../tokens/table.json"))
                .unwrap()["default"],
        )
        .unwrap(),
        tabs: crate::tokens::tabs_from(
            &serde_json::from_str::<serde_json::Value>(include_str!("../../../tokens/tabs.json"))
                .unwrap()["default"],
        )
        .unwrap(),
        tooltip: crate::tokens::tooltip_from(
            &serde_json::from_str::<serde_json::Value>(include_str!(
                "../../../tokens/tooltip.json"
            ))
            .unwrap()["default"],
        )
        .unwrap(),
        popover: crate::tokens::popover_from(
            &serde_json::from_str::<serde_json::Value>(include_str!(
                "../../../tokens/popover.json"
            ))
            .unwrap()["default"],
        )
        .unwrap(),
        color: crate::tokens::color_from(
            &serde_json::from_str::<serde_json::Value>(include_str!("../../../tokens/color.json"))
                .unwrap()["default"],
        )
        .unwrap(),
        check: check_from(&check(), &set, &Radii::from_static(&statics()).unwrap()).unwrap(),
        button: button_from(&button(), &set).unwrap(),
        dropdown: dropdown_from(
            &dropdown(),
            &set,
            &Radii::from_static(&statics()).unwrap(),
            &Spacing::from_static(&statics()).unwrap(),
        )
        .unwrap(),
        segmented: segmented_from(&segmented(), &set, &Radii::from_static(&statics()).unwrap())
            .unwrap(),
        card: crate::tokens::card_from(
            &serde_json::from_str::<serde_json::Value>(include_str!(
                "../../../tokens/choices.json"
            ))
            .unwrap()["default"]["card"],
            &set,
        )
        .unwrap(),
        disclosure: disclosure_from(&json!({"common":{"padding":12}, "list":{"highlight":{"hoverOpacity":0.08}}, "rows":serde_json::from_str::<serde_json::Value>(include_str!("../../../tokens/rows.json")).unwrap()["default"]}), &json!({"ts":{"ROW_HEIGHT":{"single":48}}})).unwrap(),
        entry: entry_from(&serde_json::from_str::<serde_json::Value>(include_str!("../../../tokens/search.json")).unwrap()["default"], &set, &serde_json::from_str::<serde_json::Value>(include_str!("../../../tokens/header.json")).unwrap()["default"]["navigation"]).unwrap(),
        picture: crate::tokens::picture_from(
            &serde_json::from_str::<serde_json::Value>(include_str!(
                "../../../tokens/picture.json"
            ))
            .unwrap()["default"],
            &set,
            &Radii::from_static(&statics()).unwrap(),
        )
        .unwrap(),
        sheet: sheet(|_| {}),
        row_height: 48.,
        double_click: std::time::Duration::from_millis(400),
    }
}
/// `components.json` `choices.segmented`, as `toolkit/tokens/choices.json` exports it.
pub fn segmented() -> serde_json::Value {
    json!({"paddingX": 14, "paddingY": 5, "border": 1, "minContentHeight": 20, "radius": "sm",
        "borderColor": "--nidara-border", "fontSize": "fse-small", "fontWeight": "fw-medium",
        "selectedColor": "--nidara-accent", "selectedText": "--nidara-accent-fg",
        "background": "--nidara-surface", "hover": "--nidara-surface-hover",
        "pressed": "--nidara-surface-active", "text": "--nidara-text", "focus": "--nidara-accent",
        "selectedHoverWhite": 0.15, "selectedPressedBlack": 0.3, "disabledOpacity": 0.45})
}
/// `components.json` `switch`, as `toolkit/tokens/switch.json` exports it.
pub fn switch() -> serde_json::Value {
    json!({"width": 44, "height": 24, "border": 1, "borderColor": "--nidara-border",
        "checkedBorderColor": "rgba(0, 0, 0, 0.1)", "trackColor": "--nidara-surface",
        "checkedColor": "--nidara-accent", "thumbColor": "--nidara-thumb", "thumbMargin": 3,
        "disabledOpacity": 0.45})
}
/// The exported components the pieces of other crates read their styles from, as `edit` leaves
/// them.
pub fn sheet(edit: impl FnOnce(&mut serde_json::Value)) -> Sheet {
    let file =
        |raw: &str| serde_json::from_str::<serde_json::Value>(raw).unwrap()["default"].clone();
    let mut components = json!({
        "badge": file(include_str!("../../../tokens/badge.json")),
        "chooser": file(include_str!("../../../tokens/chooser.json")),
        "cropper": {"size": 320, "veil": "rgba(0, 0, 0, 0.55)",
            "edge": "rgba(255, 255, 255, 0.9)", "edgeWidth": 2, "keyStep": 0.05},
        "map": file(include_str!("../../../tokens/map.json")),
        "choices": file(include_str!("../../../tokens/choices.json")),
        "tile": file(include_str!("../../../tokens/tile.json")),
        "iconGrid": file(include_str!("../../../tokens/icon-grid.json")),
        "notification": file(include_str!("../../../tokens/notification.json")),
        "status": file(include_str!("../../../tokens/status.json")),
    });
    edit(&mut components);
    Sheet::new(components, colors())
}
/// `components.json` `frame`, as `toolkit/tokens/frame.json` exports it.
pub fn frame() -> serde_json::Value {
    serde_json::from_str::<serde_json::Value>(include_str!("../../../tokens/frame.json"))
        .unwrap()["default"]
        .clone()
}
/// `components.json` `shortcut`, as `toolkit/tokens/shortcut.json` exports it.
pub fn shortcut() -> serde_json::Value {
    serde_json::from_str::<serde_json::Value>(include_str!("../../../tokens/shortcut.json"))
        .unwrap()["default"]
        .clone()
}
/// `components.json` `check`, as `toolkit/tokens/check.json` exports it.
pub fn check() -> serde_json::Value {
    json!({"size": 18, "border": 1.5, "radius": "xs", "background": "--nidara-surface",
        "borderColor": "--nidara-border", "hover": "--nidara-surface-hover",
        "hoverBorder": "--nidara-surface-strong", "pressed": "--nidara-surface-active",
        "checked": "--nidara-accent", "tick": "--nidara-accent-fg", "tickWidth": 2,
        "dotBand": 4, "dotBandColor": "--nidara-bg", "disabledOpacity": 0.45})
}
/// `components.json` `button`, as `toolkit/tokens/button.json` exports it.
pub fn button() -> serde_json::Value {
    serde_json::from_str::<serde_json::Value>(include_str!("../../../tokens/button.json")).unwrap()
        ["default"]
        .clone()
}
/// `components.json` `dropdown`, as `toolkit/tokens/dropdown.json` exports it.
pub fn dropdown() -> serde_json::Value {
    json!({"trigger": {"paddingX": 14, "paddingY": 4, "border": 2, "minContentHeight": 20,
        "radius": "sm", "fontSize": "fse-small", "fontWeight": "fw-medium",
        "labelMargin": "space-2", "arrowSize": 16, "arrowGap": 6, "arrow": "nd-pan-down",
        "background": "--nidara-surface", "hover": "--nidara-surface-hover",
        "pressed": "--nidara-surface-active", "text": "--nidara-text",
        "arrowColor": "--nidara-text-dim", "focus": "--nidara-accent", "disabledOpacity": 0.45},
        "menu": {"border": 1, "radius": "md", "inset": 6, "paddingX": 9, "paddingY": 6,
        "rowRadius": "sm", "fontSize": "fse-small", "fontWeight": "fw-regular", "checkSize": 14,
        "checkGap": 8, "checkStroke": 2.2, "background": "--nidara-bg",
        "borderColor": "--nidara-border", "text": "--nidara-text", "accent": "--nidara-accent",
        "accentText": "--nidara-accent-fg", "pressedBlack": 0.15}})
}
/// `components.json` `scrollbar`, as `toolkit/tokens/scrollbar.json` exports it.
pub fn scrollbar() -> serde_json::Value {
    json!({"lane": 12, "thumbRest": 4, "thumbHover": 8, "thumbMin": 28, "edgeClear": 4,
        "cornerClear": 4, "hideMs": 1100, "fadeMs": 250, "widthTauMs": 45, "trackOpacity": 0.18,
        "color": "--nidara-surface-raised", "active": "--nidara-text-dim"})
}
pub fn style(size: f32) -> TextStyle {
    TextStyle {
        size,
        line_height: 1.3,
        ..TextStyle::default()
    }
}
pub fn laid(view: &Node, size: (f64, f64), scale: f64) -> ViewState {
    let mut s = ViewState::new(1000);
    s.layout(
        view,
        size,
        scale,
        tokens().with_types(&types()),
        &mut backend(),
        Instant::now(),
    );
    s
}
pub fn rect(s: &ViewState, k: &str) -> Rect {
    s.rect(&Key::from(k))
        .unwrap_or_else(|| panic!("{k} not placed"))
}
pub fn placed<'a>(s: &'a ViewState, k: &str) -> &'a Placed {
    s.placed().iter().find(|p| p.key == Key::from(k)).unwrap()
}
/// Ticks every 16 ms from `from` until nothing moves (at most 3 s); returns when it stopped.
pub fn settle(s: &mut ViewState, t: &Tokens, text: &mut ParleyBackend, from: Instant) -> Instant {
    let mut now = from;
    while s.animating() && now < from + Duration::from_secs(3) {
        now += Duration::from_millis(16);
        s.tick(t.with_types(&types()), text, now);
    }
    now
}
pub fn frame_style() -> crate::WindowChromeStyle {
    crate::WindowChromeStyle {
        band: 48.,
        inset: 8.,
        sidebar: 250.,
        sidebar_radius: 16.,
        content_gap: 16.,
        controls_inset: 10.,
        title_gap: 14.,
        blur: nk_wayland::Blur {
            size: 20.,
            passes: 2,
        },
        titlebar: 68.,
        curve: vec![1., 1., 0.5, 0.],
        background_opacity: 0.85,
        opaque: false,
        double_click_ms: 400,
        button: 32.,
        icon: 16.,
        nav_button: 24.,
        nav_edge: 4.,
        nav_gap: 4.,
        nav_height: 32.,
        nav_icon: 16.,
        nav_pad: 7.,
        gap: 12.,
        content: 800.,
    }
}
/// The view's pixels, BGRA, `w` by `h`.
pub fn painted(view: &Node, w: u16, h: u16) -> (ViewState, Vec<u8>) {
    let t = tokens();
    let mut s = laid(view, (f64::from(w), f64::from(h)), 1.);
    let mut c = nk_render::Canvas::new(w, h, 1.);
    s.frame(&t, Instant::now());
    s.paint(
        &mut c,
        t.with_types(&types()),
        &mut |_: &str, _: f64| None,
        None,
    )
    .unwrap();
    (s, c.finish())
}
pub fn bgra(px: &[u8], w: usize, (x, y): (f64, f64)) -> [u8; 4] {
    let i = (y as usize * w + x as usize) * 4;
    [px[i], px[i + 1], px[i + 2], px[i + 3]]
}
/// The type scale over `style(14.)`, as `static.json` exports its steps.
pub fn types() -> TypeScale {
    types_with(14.)
}
pub fn types_with(size: f32) -> TypeScale {
    TypeScale::from_static(
        &json!({"scss": {"fse-mini": "0.75em", "fse-caption": "0.8em", "fse-small": "0.93em",
            "fse-body": "1em", "fse-subtitle": "1.1em", "fse-title-3": "1.2em",
            "fse-title-2": "1.4em", "fse-title-1": "1.7em", "fw-regular": "400",
            "fw-medium": "500", "fw-semibold": "600", "fw-bold": "700",
            "fs-display": "88px", "fw-display": "200"}}),
        style(size),
    )
    .unwrap()
}
pub fn sample_colors() -> Vec<(String, nk_render::Color)> {
    vec![
        ("Red".into(), nk_render::rgba(255, 0, 0, 255)),
        ("Green".into(), nk_render::rgba(0, 255, 0, 255)),
        ("Blue".into(), nk_render::rgba(0, 0, 255, 255)),
    ]
}
/// A 400×200 picture: its left half red, its right half blue.
pub fn halves() -> std::sync::Arc<nk_render::Raster> {
    let (w, h) = (400usize, 200usize);
    let mut px = Vec::with_capacity(w * h * 4);
    for _ in 0..h {
        for x in 0..w {
            px.extend_from_slice(if x < w / 2 {
                &[255, 0, 0, 255]
            } else {
                &[0, 0, 255, 255]
            });
        }
    }
    std::sync::Arc::new(nk_render::Raster::from_rgba(400, 200, px).unwrap())
}
pub fn relaid(s: &mut ViewState, view: &Node, at: Instant) {
    s.layout(
        view,
        (360., 300.),
        1.,
        tokens().with_types(&types()),
        &mut backend(),
        at,
    );
}

/// The glyphs of the repository, whatever is installed.
pub fn glyphs() -> Glyphs {
    let reference =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../assets/icons/nidara");
    Glyphs::new(nk_icons::Icons::new("", &[], &reference).unwrap())
}

/// A window of the kit, without a display.
pub fn window() -> Window {
    let glass =
        serde_json::from_str(include_str!("../../nk-platform/tests/fixtures/glass.json")).unwrap();
    let look = WindowStyle {
        tokens: tokens(),
        types: types(),
        control_center: nk_platform::material::panel::PanelMaterial::load(
            &glass, "panel", true, false,
        )
        .unwrap(),
        panel: nk_platform::material::panel::PanelMaterial::load(&glass, "panel", true, false)
            .unwrap(),
        frame: frame_style(),
        background: [0.; 3],
        dark: true,
    };
    let mut w = Window::new(look, "Test", Box::new(backend()), glyphs(), true);
    w.resize((820., 960.), 1.);
    w
}
