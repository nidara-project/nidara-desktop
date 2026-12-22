// SPDX-License-Identifier: LGPL-3.0-or-later
use super::*;
use crate::components::Switch;
use crate::tokens::{
    button_from, check_from, disclosure_from, dropdown_from, entry_from, scrollbar_from,
    segmented_from, slider_from, swatch_from, switch_from,
};
use crate::view::{
    ColorSwatches, Dropdown, EntryState, ListRow, SegmentedControl, SidebarEntry, Slider, SliderEnd,
};
use nk_text::{FontSet, ParleyBackend, TextStyle};
use serde_json::json;
use std::sync::Arc;
use std::time::{Duration, Instant};

pub(crate) fn backend() -> ParleyBackend {
    ParleyBackend::new(Arc::new(FontSet::discover_required().unwrap())).unwrap()
}
fn statics() -> serde_json::Value {
    json!({"scss": {"space-1": "4px", "space-2": "8px", "space-3": "12px", "space-4": "16px",
        "space-5": "20px", "space-6": "24px", "space-8": "32px", "space-10": "40px",
        "ease": "cubic-bezier(0.4, 0, 0.2, 1)", "ease-emphasized": "cubic-bezier(0.2, 0, 0, 1)",
        "dur-fast": "100ms", "dur-base": "180ms", "dur-slow": "260ms"},
        "ts": {"RADIUS": {"xs": 6, "sm": 10, "md": 16, "lg": 24, "xl": 32}}})
}
fn glass() -> serde_json::Value {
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
pub(crate) fn tokens() -> Tokens {
    let set = json!({"tokens": {"--nidara-text": "#ffffff", "--nidara-text-secondary": "rgba(255, 255, 255, 0.8)",
        "--nidara-text-dim": "rgba(255, 255, 255, 0.6)", "--nidara-accent": "#0088FF",
        "--nidara-state-selected": "rgba(0, 136, 255, 0.22)",
        "--nidara-surface-raised": "rgba(255, 255, 255, 0.24)", "--nidara-on": "#ffffff",
        "--nidara-surface": "rgba(255, 255, 255, 0.08)", "--nidara-border": "rgba(255, 255, 255, 0.2)",
        "--nidara-thumb": "#ffffff", "--nidara-text-disabled": "rgba(255, 255, 255, 0.3)",
        "--nidara-surface-hover": "rgba(255, 255, 255, 0.12)",
        "--nidara-surface-active": "rgba(255, 255, 255, 0.18)",
        "--nidara-surface-strong": "rgba(255, 255, 255, 0.30)", "--nidara-accent-fg": "#ffffff",
        "--nidara-surface-back": "rgba(255, 255, 255, 0.04)", "--nidara-accent-30": "rgba(0, 136, 255, 0.3)", "--nidara-radius-pill": "9999px", "--nidara-bg": "rgba(23, 23, 23, 1.00)", "--nidara-danger":"#ff3b30", "--nidara-warning": "#ff9500", "--nidara-success": "#30d158"}});
    Tokens {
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
        badge: crate::tokens::badge_from(&badge(), &set).unwrap(),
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
        chooser: crate::tokens::chooser_from(
            &serde_json::from_str::<serde_json::Value>(include_str!(
                "../../../tokens/chooser.json"
            ))
            .unwrap()["default"],
            &set,
        )
        .unwrap(),
        cropper: crate::tokens::cropper_from(&json!({"size": 320, "veil": "rgba(0, 0, 0, 0.55)",
            "edge": "rgba(255, 255, 255, 0.9)", "edgeWidth": 2, "keyStep": 0.05}))
        .unwrap(),
        map: crate::tokens::map_from(
            &serde_json::from_str::<serde_json::Value>(include_str!("../../../tokens/map.json"))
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
        swatch: swatch_from(
            &serde_json::from_str::<serde_json::Value>(include_str!(
                "../../../tokens/choices.json"
            ))
            .unwrap()["default"]["swatch"],
            &set,
        )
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
        tile: crate::tokens::tile_from(
            &serde_json::from_str::<serde_json::Value>(include_str!("../../../tokens/tile.json"))
                .unwrap()["default"],
        )
        .unwrap(),
        icon_grid: crate::tokens::icon_grid_from(
            &serde_json::from_str::<serde_json::Value>(include_str!(
                "../../../tokens/icon-grid.json"
            ))
            .unwrap()["default"],
        )
        .unwrap(),
        notification: crate::tokens::notification_from(
            &serde_json::from_str::<serde_json::Value>(include_str!(
                "../../../tokens/notification.json"
            ))
            .unwrap()["default"],
        )
        .unwrap(),
        picture: crate::tokens::picture_from(
            &serde_json::from_str::<serde_json::Value>(include_str!(
                "../../../tokens/picture.json"
            ))
            .unwrap()["default"],
            &set,
            &Radii::from_static(&statics()).unwrap(),
        )
        .unwrap(),
        row_height: 48.,
        double_click: std::time::Duration::from_millis(400),
    }
}
/// `components.json` `choices.segmented`, as `toolkit/tokens/choices.json` exports it.
fn segmented() -> serde_json::Value {
    json!({"paddingX": 14, "paddingY": 5, "border": 1, "minContentHeight": 20, "radius": "sm",
        "borderColor": "--nidara-border", "fontSize": "fse-small", "fontWeight": "fw-medium",
        "selectedColor": "--nidara-accent", "selectedText": "--nidara-accent-fg",
        "background": "--nidara-surface", "hover": "--nidara-surface-hover",
        "pressed": "--nidara-surface-active", "text": "--nidara-text", "focus": "--nidara-accent",
        "selectedHoverWhite": 0.15, "selectedPressedBlack": 0.3, "disabledOpacity": 0.45})
}
/// `components.json` `switch`, as `toolkit/tokens/switch.json` exports it.
fn switch() -> serde_json::Value {
    json!({"width": 44, "height": 24, "border": 1, "borderColor": "--nidara-border",
        "checkedBorderColor": "rgba(0, 0, 0, 0.1)", "trackColor": "--nidara-surface",
        "checkedColor": "--nidara-accent", "thumbColor": "--nidara-thumb", "thumbMargin": 3,
        "disabledOpacity": 0.45})
}
/// `components.json` `badge`, as `toolkit/tokens/badge.json` exports it.
fn badge() -> serde_json::Value {
    json!({"paddingX": 10, "paddingY": 3, "gap": 6, "iconSize": 14, "border": 1,
        "background": "--nidara-surface", "borderColor": "--nidara-border"})
}
/// `components.json` `frame`, as `toolkit/tokens/frame.json` exports it.
fn frame() -> serde_json::Value {
    serde_json::from_str::<serde_json::Value>(include_str!("../../../tokens/frame.json"))
        .unwrap()["default"]
        .clone()
}
/// `components.json` `shortcut`, as `toolkit/tokens/shortcut.json` exports it.
fn shortcut() -> serde_json::Value {
    serde_json::from_str::<serde_json::Value>(include_str!("../../../tokens/shortcut.json"))
        .unwrap()["default"]
        .clone()
}
/// `components.json` `check`, as `toolkit/tokens/check.json` exports it.
fn check() -> serde_json::Value {
    json!({"size": 18, "border": 1.5, "radius": "xs", "background": "--nidara-surface",
        "borderColor": "--nidara-border", "hover": "--nidara-surface-hover",
        "hoverBorder": "--nidara-surface-strong", "pressed": "--nidara-surface-active",
        "checked": "--nidara-accent", "tick": "--nidara-accent-fg", "tickWidth": 2,
        "dotBand": 4, "dotBandColor": "--nidara-bg", "disabledOpacity": 0.45})
}
/// `components.json` `button`, as `toolkit/tokens/button.json` exports it.
fn button() -> serde_json::Value {
    serde_json::from_str::<serde_json::Value>(include_str!("../../../tokens/button.json")).unwrap()
        ["default"]
        .clone()
}
/// `components.json` `dropdown`, as `toolkit/tokens/dropdown.json` exports it.
fn dropdown() -> serde_json::Value {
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
fn scrollbar() -> serde_json::Value {
    json!({"lane": 12, "thumbRest": 4, "thumbHover": 8, "thumbMin": 28, "edgeClear": 4,
        "cornerClear": 4, "hideMs": 1100, "fadeMs": 250, "widthTauMs": 45, "trackOpacity": 0.18,
        "color": "--nidara-surface-raised", "active": "--nidara-text-dim"})
}
pub(crate) fn style(size: f32) -> TextStyle {
    TextStyle {
        size,
        line_height: 1.3,
        ..TextStyle::default()
    }
}
fn laid(view: &Node, size: (f64, f64), scale: f64) -> ViewState {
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
fn rect(s: &ViewState, k: &str) -> Rect {
    s.rect(&Key::from(k))
        .unwrap_or_else(|| panic!("{k} not placed"))
}
fn placed<'a>(s: &'a ViewState, k: &str) -> &'a Placed {
    s.placed().iter().find(|p| p.key == Key::from(k)).unwrap()
}

#[test]
fn a_shrinkable_list_yields_to_the_fields_and_responses_below_it() {
    let view = Node::column(
        "dialog",
        vec![
            Node::row("header", vec![]).height(40.),
            Node::scroll(
                "list",
                Node::column("rows", vec![Node::placeholder("families", 1000.)]),
            )
            .shrinkable_height(240., 48.),
            Node::row("size", vec![]).height(48.),
            Node::row("preview", vec![]).height(32.),
            Node::row("responses", vec![]).height(40.),
        ],
    );
    let state = laid(&view, (800., 245.), 1.);
    assert_eq!(state.rect(&"list".into()).unwrap()[3], 85.);
    let size = state.rect(&"size".into()).unwrap();
    let preview = state.rect(&"preview".into()).unwrap();
    let responses = state.rect(&"responses".into()).unwrap();
    assert_eq!(size[1] + size[3], preview[1]);
    assert_eq!(preview[1] + preview[3], responses[1]);
    assert_eq!(responses[1] + responses[3], 245.);
}

/// A notification card as the NC pilot will build it: an icon beside a title and a body
/// that wraps, a close button revealed with the card, the whole card a control without wash.
fn card(id: &str, body: &str, align: Align) -> Node {
    let content = Node::row(
        format!("{id}/row"),
        vec![
            Node::icon(format!("{id}/icon"), "nd-app", 32.),
            Node::column(
                format!("{id}/text"),
                vec![
                    Node::text(format!("{id}/title"), "Title", style(14.)),
                    Node::text(format!("{id}/body"), body, style(12.))
                        .lines(3)
                        .ink(Ink::Secondary),
                ],
            )
            .gap(Space::S1)
            .grow(),
            Node::control(
                format!("{id}/close"),
                "Close",
                "close",
                Node::icon(format!("{id}/x"), "nd-window-close", 16.),
            )
            .revealed_with(format!("{id}/pane"))
            .wash(Wash::Destructive),
        ],
    )
    .gap(Space::S3)
    .padding(Padding::symmetric(Space::S3, Space::S4))
    .align(align);
    Node::pane(
        format!("{id}/pane"),
        Corner::Token(Radius::Xl),
        Node::control(format!("{id}/card"), "Open", "open", content)
            .wash(Wash::None)
            .corner(Corner::Token(Radius::Xl)),
    )
}
const LONG: &str = "A body long enough to wrap onto a second and a third line in a card of this width, \
    and then some more words so that it has to be cut with an ellipsis at the end.";

#[test]
fn the_spacing_scale_is_read_whole_and_a_missing_step_is_an_error() {
    let s = Spacing::from_static(&statics()).unwrap();
    assert_eq!(
        Space::ALL.map(|x| s.px(x)),
        [4., 8., 12., 16., 20., 24., 32., 40.]
    );
    let mut v = statics();
    v["scss"].as_object_mut().unwrap().remove("space-8");
    assert!(Spacing::from_static(&v).unwrap_err().contains("space-8"));
    v = statics();
    v["scss"]["space-2"] = json!("0.5rem");
    assert!(Spacing::from_static(&v).is_err());
}

#[test]
fn washes_and_colours_come_from_their_exports() {
    let w = Washes::from_glass(&glass(), true, false).unwrap();
    assert_eq!(w.hover, [1., 1., 1., 0.08]);
    assert_eq!(w.fade_ms, 150);
    assert_eq!(
        Washes::from_glass(&glass(), false, false).unwrap().hover[3],
        0.06
    );
    assert!(
        Washes::from_glass(&glass(), true, true).is_err(),
        "no such variant"
    );
    assert_eq!(
        parse_color("rgba(255, 255, 255, 0.8)").unwrap(),
        nk_render::rgba(255, 255, 255, 204)
    );
    assert_eq!(
        parse_color("#0088FF").unwrap(),
        nk_render::rgba(0, 0x88, 0xff, 255)
    );
    assert!(parse_color("blue").is_err());
}

#[test]
fn a_stack_places_by_gap_padding_justify_spacer_and_grow() {
    let row = |children| {
        Node::row("row", children)
            .gap(Space::S2)
            .padding(Padding::all(Space::S3))
    };
    let s = laid(
        &row(vec![
            Node::icon("a", "nd-a", 16.),
            Node::icon("b", "nd-b", 16.),
        ]),
        (200., 40.),
        1.,
    );
    assert_eq!(rect(&s, "a"), [12., 12., 16., 16.]);
    assert_eq!(rect(&s, "b"), [36., 12., 16., 16.], "a + 16 + gap 8");
    let s = laid(
        &row(vec![
            Node::icon("a", "nd-a", 16.),
            Node::spacer("sp"),
            Node::icon("b", "nd-b", 16.),
        ]),
        (200., 40.),
        1.,
    );
    assert_eq!(
        rect(&s, "b")[0],
        200. - 12. - 16.,
        "the spacer takes what is left"
    );
    let s = laid(
        &row(vec![
            Node::icon("a", "nd-a", 16.),
            Node::icon("b", "nd-b", 16.),
        ])
        .justify(Justify::End),
        (200., 40.),
        1.,
    );
    assert_eq!(rect(&s, "b")[0], 200. - 12. - 16.);
    let s = laid(
        &row(vec![
            Node::icon("a", "nd-a", 16.).grow(),
            Node::icon("b", "nd-b", 16.),
        ]),
        (200., 40.),
        1.,
    );
    assert_eq!(
        rect(&s, "a")[2],
        200. - 24. - 8. - 16.,
        "a grower takes the rest"
    );
    let s = laid(
        &Node::column(
            "col",
            vec![Node::icon("a", "nd-a", 16.), Node::icon("b", "nd-b", 16.)],
        )
        .gap(Space::S4)
        .align(Align::Center),
        (100., 100.),
        1.,
    );
    assert_eq!(rect(&s, "a"), [42., 0., 16., 16.]);
    assert_eq!(rect(&s, "b"), [42., 32., 16., 16.]);
}

/// One placement (VIEW.md "One placement"): a node's own `Place` wins over its parent's
/// default wherever it sits, in a stack, over an overlay's base and in a grid's cells.
#[test]
fn a_nodes_own_place_wins_over_its_parents_default_wherever_it_sits() {
    let s = laid(
        &Node::column(
            "col",
            vec![
                Node::icon("a", "nd-a", 16.),
                Node::icon("b", "nd-b", 16.).across(Align::End),
            ],
        )
        .align(Align::Center),
        (100., 100.),
        1.,
    );
    assert_eq!(rect(&s, "a"), [42., 0., 16., 16.], "the column's default");
    assert_eq!(rect(&s, "b"), [84., 16., 16., 16.], "its own");
    let s = laid(
        &Node::overlay("over", Node::spacer("base").width(100.).height(100.)).layer(
            Align::Start,
            Align::Start,
            Padding::default(),
            Node::icon("i", "nd-i", 16.).down(Align::End),
        ),
        (100., 100.),
        1.,
    );
    assert_eq!(rect(&s, "i"), [0., 84., 16., 16.], "over the layer's");
    let cell = Cell {
        at: (1, 0),
        span: (1, 1),
        child: Node::icon("c", "nd-c", 16.)
            .across(Align::Center)
            .down(Align::Center),
    };
    let s = laid(&Node::grid("g", 2, 40., 0., vec![cell]), (100., 100.), 1.);
    assert_eq!(
        rect(&s, "c"),
        [52., 12., 16., 16.],
        "centred in its cell, not filling it"
    );
}

/// A labelled button in a column that stretches keeps its own width at the start; the rest
/// stretch, and a centring column centres it.
#[test]
fn a_labelled_button_keeps_its_width_in_a_stretching_column() {
    let column = |align| {
        Node::column(
            "col",
            vec![
                Node::button("b", "Open", "open", style(14.)),
                Node::spacer("s").height(10.),
                Node::control("c", "Card", "card", Node::spacer("card").height(20.)),
            ],
        )
        .align(align)
    };
    let s = laid(&column(Align::Stretch), (400., 200.), 1.);
    let b = rect(&s, "b");
    assert_eq!(b[0], 0.);
    assert!(
        b[2] > 20. && b[2] < 200.,
        "its own width, not the column's: {b:?}"
    );
    assert_eq!(rect(&s, "s")[2], 400.);
    assert_eq!(
        rect(&s, "c")[2],
        400.,
        "a button of other content still stretches"
    );
    let s = laid(&column(Align::Center), (400., 200.), 1.);
    let c = rect(&s, "b");
    assert_eq!(c[2], b[2]);
    assert!((c[0] - (400. - c[2]) / 2.).abs() < 1.);
}

/// A margin is room kept outside the node: its parent places it with the margin, and it is
/// drawn inside it.
#[test]
fn placement_margin_reads_existing_spacing_and_round_trips_resolved_tokens() {
    let old = serde_json::json!({ "margin": { "left": "S3" } });
    let decoded: crate::Place = serde_json::from_value(old).unwrap();
    let crate::Margin::Spacing(padding) = decoded.margin else {
        panic!("existing spacing uses the token form");
    };
    assert_eq!(padding.left, Some(Space::S3));

    let node = Node::spacer("margin").margin_px(1.5, 6.);
    let json = serde_json::to_string(&node).unwrap();
    let decoded: Node = serde_json::from_str(&json).unwrap();
    assert_eq!(decoded.place, node.place);
}

#[test]
fn a_margin_is_room_kept_outside_the_node() {
    let s = laid(
        &Node::column(
            "col",
            vec![
                Node::icon("a", "nd-a", 16.)
                    .across(Align::Start)
                    .margin(Padding::all(Space::S4)),
                Node::icon("b", "nd-b", 16.).across(Align::Start),
            ],
        ),
        (100., 100.),
        1.,
    );
    assert_eq!(rect(&s, "a"), [16., 16., 16., 16.]);
    assert_eq!(
        rect(&s, "b"),
        [0., 48., 16., 16.],
        "below a's bottom margin"
    );
}

#[test]
fn a_margin_counts_once_when_a_row_shrinks() {
    let row = |margin| {
        Node::row(
            "row",
            vec![
                Node::icon("icon", "nd-a", 16.).margin_px(0., margin),
                Node::text("label", "A long label in a narrow row", style(14.)).lines(1),
            ],
        )
    };
    let plain = laid(&row(0.), (90., 100.), 1.);
    let padded = laid(&row(8.), (106., 100.), 1.);
    let [x, y, width, height] = rect(&plain, "label");
    assert_eq!(rect(&padded, "label"), [x + 16., y, width, height]);
}

/// The acceptance check of VIEW.md §11: on every card, the icon's centre and the title's
/// first line agree to one device pixel, at scale 1 and 1.25. Its control: `Center`.
#[test]
fn first_line_puts_the_icon_level_with_the_title_and_center_does_not() {
    for scale in [1., 1.25] {
        for (align, holds) in [(Align::FirstLine, true), (Align::Center, false)] {
            let s = laid(&card("n", LONG, align), (360., 400.), scale);
            let icon = rect(&s, "n/icon");
            let line = first_line_centre(s.text(), placed(&s, "n/title")).unwrap();
            let off = (icon[1] + icon[3] / 2. - line).abs() * scale;
            assert_eq!(
                off <= 1.,
                holds,
                "scale {scale}, {align:?}: off by {off} device px"
            );
        }
    }
}

#[test]
fn edges_land_on_device_pixels_so_equal_cards_end_on_the_same_pixel() {
    let scale = 1.25;
    let view = Node::column(
        "list",
        vec![
            card("a", "One", Align::FirstLine),
            card("b", "One", Align::FirstLine),
        ],
    )
    .gap(Space::S2)
    .align(Align::Stretch);
    let s = laid(&view, (333.3, 600.), scale);
    for p in s.placed() {
        for v in [
            p.rect[0],
            p.rect[1],
            p.rect[0] + p.rect[2],
            p.rect[1] + p.rect[3],
        ] {
            assert!(
                ((v * scale) - (v * scale).round()).abs() < 1e-6,
                "{:?} edge {v} is off the grid",
                p.key
            );
        }
    }
    let (a, b) = (rect(&s, "a/pane"), rect(&s, "b/pane"));
    assert_eq!((a[0], a[2], a[3]), (b[0], b[2], b[3]));
}

#[test]
fn outside_text_wraps_to_its_lines_and_ends_in_an_ellipsis_keeping_its_whole_text_for_readers() {
    let mut s = laid(&card("n", LONG, Align::FirstLine), (360., 400.), 1.);
    let body = s.text().get(&Key::from("n/body")).unwrap();
    assert!(body.shown.ends_with('…'), "{:?}", body.shown);
    assert!(body.layout.lines().len() <= 3);
    let tree = s.semantics(nk_a11y::Node::new(1, nk_a11y::Role::Window, "NC"), 2);
    // The body is inside the card's control: the control's name speaks for it. A text outside
    // any control is a label with its whole text.
    let mut s = laid(&Node::text("t", LONG, style(12.)).lines(1), (120., 40.), 1.);
    assert!(s.text().get(&Key::from("t")).unwrap().shown.ends_with('…'));
    let tree2 = s.semantics(nk_a11y::Node::new(1, nk_a11y::Role::Window, "x"), 2);
    assert!(tree2.nodes.values().any(|n| n.name == LONG));
    assert!(
        tree.nodes
            .values()
            .any(|n| n.role == nk_a11y::Role::Button && n.name == "Close")
    );
    assert!(tree.nodes.values().any(|n| n.role == nk_a11y::Role::Panel));
}

/// Settings keyed an app page's icon row so that the row's title had the key of the section's
/// title above it: the reader's tree held one id under two parents, nk-a11y refused it, and
/// Settings closed. A key built twice is still the app's mistake, but the reader now gets the
/// first node and the tree stands.
#[test]
fn a_key_built_twice_gives_the_reader_the_first_node_and_a_tree_that_stands() {
    let view = Node::column(
        "page",
        vec![
            Node::text("same", "First", style(12.)),
            Node::text("same", "Second", style(12.)),
            Node::text("other", "Other", style(12.)),
        ],
    );
    let mut s = laid(&view, (200., 120.), 1.);
    let tree = s.semantics(nk_a11y::Node::new(1, nk_a11y::Role::Window, "W"), 2);
    tree.validate().unwrap();
    let mut labels: Vec<_> = tree
        .nodes
        .values()
        .filter(|n| n.role == nk_a11y::Role::Label)
        .map(|n| n.name.as_str())
        .collect();
    labels.sort();
    assert_eq!(labels, ["First", "Other"]);
}

#[test]
fn a_text_keeps_its_layout_until_its_string_style_or_width_changes() {
    let mut s = ViewState::new(0);
    let mut text = backend();
    let t = tokens();
    s.layout(
        &card("n", LONG, Align::FirstLine),
        (360., 400.),
        1.,
        t.with_types(&types()),
        &mut text,
        Instant::now(),
    );
    let after_first = s.text().shaped;
    s.layout(
        &card("n", LONG, Align::FirstLine),
        (360., 400.),
        1.,
        t.with_types(&types()),
        &mut text,
        Instant::now(),
    );
    assert_eq!(
        s.text().shaped,
        after_first,
        "an unchanged view shapes nothing"
    );
    s.layout(
        &card("n", "Short", Align::FirstLine),
        (360., 400.),
        1.,
        t.with_types(&types()),
        &mut text,
        Instant::now(),
    );
    assert!(s.text().shaped > after_first, "a new string is shaped");
}

#[test]
fn aligned_labels_keep_the_narrowed_fit_when_remeasured_at_the_same_width() {
    let t = tokens();
    let types = types();
    let look = t.with_types(&types);
    let mut text = backend();
    let now = Instant::now();
    for alignment in [nk_text::Alignment::Center, nk_text::Alignment::End] {
        let view = Node::text(
            "label",
            "A label held in its own box",
            TextStyle {
                alignment,
                ..style(14.)
            },
        )
        .lines(2);
        let mut state = ViewState::new(0);
        state.set_profile(true);
        state.layout(&view, (280., 100.), 1., look, &mut text, now);
        assert!(state.layout_metrics().shaped > 0);
        let label = Key::from("label");
        let glyphs = state
            .text()
            .get(&label)
            .unwrap()
            .layout
            .glyph_runs()
            .to_vec();

        state.layout(&view, (280., 100.), 1.25, look, &mut text, now);
        assert_eq!(state.layout_metrics().remeasured, 1);
        assert_eq!(state.layout_metrics().shaped, 0);
        assert_eq!(
            state.text().get(&label).unwrap().layout.glyph_runs(),
            glyphs
        );

        let new_size = (90., 100.);
        state.layout(&view, new_size, 1.25, look, &mut text, now);
        assert!(state.layout_metrics().shaped > 0);
        let fresh = laid(&view, new_size, 1.25);
        let a = state.text().get(&label).unwrap();
        let b = fresh.text().get(&label).unwrap();
        assert_eq!(a.shown, b.shown);
        assert_eq!(a.layout.glyph_runs(), b.layout.glyph_runs());
    }
}

#[test]
fn a_label_reuses_its_reservation_samples_until_they_change() {
    let t = tokens();
    let types = types();
    let look = t.with_types(&types);
    let mut text = backend();
    let now = Instant::now();
    let label = |value: &str, room: Vec<String>| Node::text("value", value, style(13.)).room(room);
    let samples = vec!["1000 K".into(), "9999 K".into()];
    let mut state = ViewState::new(0);
    state.set_profile(true);
    let size = (240., 80.);
    state.layout(
        &label("4100 K", samples.clone()),
        size,
        1.,
        look,
        &mut text,
        now,
    );
    assert_eq!(state.layout_metrics().shaped, 3);

    state.layout(&label("4200 K", samples), size, 1., look, &mut text, now);
    assert_eq!(state.layout_metrics().shaped, 1);

    state.layout(
        &label("4200 K", vec!["10000 K".into()]),
        size,
        1.,
        look,
        &mut text,
        now,
    );
    assert_eq!(state.layout_metrics().shaped, 1);
}

#[test]
fn unchanged_subtrees_keep_their_measures_and_place_like_a_fresh_view() {
    let view = |label: &str| {
        Node::scroll(
            "scroll",
            Node::column(
                "page",
                vec![
                    Node::text("changed", label, style(13.)).lines(3),
                    Node::column(
                        "unchanged",
                        (0..12)
                            .map(|i| Node::text(format!("label/{i}"), LONG, style(13.)).lines(2))
                            .collect(),
                    )
                    .align(Align::Stretch),
                ],
            )
            .align(Align::Stretch),
        )
    };
    let t = tokens();
    let types = types();
    let look = t.with_types(&types);
    let mut text = backend();
    let mut state = ViewState::new(0);
    state.set_profile(true);
    let now = Instant::now();
    for scale in [1., 1.25] {
        let size = (240., 100.);
        let first = view("Short");
        let later = view(LONG);
        state.layout(&first, size, scale, look, &mut text, now);
        let all = state.layout_metrics().remeasured;
        assert_eq!(all, 16);
        state.layout(&later, size, scale, look, &mut text, now);
        let changed = state.layout_metrics().remeasured;
        assert_eq!(changed, 3);
        state.layout(&later, size, scale, look, &mut text, now);
        assert_eq!(state.layout_metrics().remeasured, 0);

        for size in [size, (160., 100.)] {
            state.layout(&later, size, scale, look, &mut text, now);
            let mut fresh = ViewState::new(0);
            fresh.layout(&later, size, scale, look, &mut text, now);
            for s in [&mut state, &mut fresh] {
                assert!(s.scroll_region(&Key::from("scroll"), ScrollBy::Pixels(24.)));
                s.tick(look, &mut text, now);
            }
            let geometry = |s: &ViewState| {
                s.placed()
                    .iter()
                    .map(|p| (p.key.clone(), p.rect, p.visible()))
                    .collect::<Vec<_>>()
            };
            assert_eq!(geometry(&state), geometry(&fresh));
            let paint = |s: &ViewState| {
                let mut canvas =
                    nk_render::Canvas::new((size.0 * scale) as u16, (size.1 * scale) as u16, scale);
                s.paint(&mut canvas, look, &mut |_: &str, _: f64| None, None)
                    .unwrap();
                canvas.finish()
            };
            assert!(paint(&state) == paint(&fresh), "pixels differ at {scale}×");
            for s in [&mut state, &mut fresh] {
                assert!(s.scroll_region(&Key::from("scroll"), ScrollBy::Pixels(-24.)));
                s.tick(look, &mut text, now);
            }
        }
    }
}

#[test]
fn an_added_duplicate_text_key_preserves_the_full_measurement_order() {
    let page = |duplicate: &str| {
        Node::column(
            "page",
            vec![
                Node::text(duplicate, "First", style(12.)),
                Node::text("same", "Second", style(12.)),
            ],
        )
    };
    let mut state = ViewState::new(0);
    let mut text = backend();
    let t = tokens();
    let types = types();
    let look = t.with_types(&types);
    let now = Instant::now();
    let size = (200., 100.);
    state.set_profile(true);
    state.layout(&page("unique"), size, 1., look, &mut text, now);
    state.layout(&page("same"), size, 1., look, &mut text, now);
    assert_eq!(state.layout_metrics().remeasured, 3);
    assert_eq!(
        state.text().get(&Key::from("same")).unwrap().shown,
        "Second"
    );
}

#[test]
fn hover_is_the_innermost_control_and_a_release_outside_cancels() {
    let mut s = laid(&card("n", "Body", Align::FirstLine), (360., 400.), 1.);
    let close = rect(&s, "n/close");
    let pane = rect(&s, "n/pane");
    // Over the card but away from the close: the card.
    s.pointer_motion(pane[0] + 40., pane[1] + 4.);
    assert_eq!(s.hover(), Some(&Key::from("n/card")));
    // The close is revealed now, and it is innermost.
    s.pointer_motion(close[0] + 2., close[1] + 2.);
    assert_eq!(s.hover(), Some(&Key::from("n/close")));
    s.button(true, Instant::now());
    assert_eq!(
        s.button(false, Instant::now()),
        Some(Activated {
            key: Key::from("n/close"),
            action: "close".into(),
            value: None,
        })
    );
    s.button(true, Instant::now());
    s.pointer_motion(pane[0] + 40., pane[1] + 4.);
    assert_eq!(
        s.button(false, Instant::now()),
        None,
        "released over another control"
    );
    s.pointer_motion(-10., -10.);
    s.button(true, Instant::now());
    assert_eq!(s.button(false, Instant::now()), None);
}

#[test]
fn a_revealed_control_shows_only_with_its_pane_or_its_focus_and_is_always_in_tab_order() {
    // In a list, so the card is its measured height and the surface goes on below it.
    let mut s = laid(
        &Node::column("list", vec![card("n", "Body", Align::FirstLine)]),
        (360., 400.),
        1.,
    );
    let close = rect(&s, "n/close");
    let i = s
        .placed()
        .iter()
        .position(|p| p.key == Key::from("n/close"))
        .unwrap();
    assert!(!s.shown(i));
    // Below the card: outside its pane, so not shown.
    s.pointer_motion(close[0] + 2., 399.);
    assert!(!s.shown(i));
    s.pointer_motion(close[0] + 2., close[1] + 2.);
    assert!(s.shown(i));
    s.pointer_leave();
    assert!(!s.shown(i));
    assert_eq!(s.hover(), None);
    // Tab reaches it while hidden, and focus reveals it.
    s.key(KeyInput::Tab);
    s.key(KeyInput::Tab);
    assert_eq!(s.focus(), Some(&Key::from("n/close")));
    assert!(s.shown(i));
    assert_eq!(s.key(KeyInput::Activate).unwrap().action, "close");
    s.key(KeyInput::Tab);
    assert_eq!(s.focus(), Some(&Key::from("n/card")), "it wraps");
    s.key(KeyInput::ShiftTab);
    assert_eq!(s.focus(), Some(&Key::from("n/close")));
}

#[test]
fn a_disabled_control_takes_no_hover_and_leaves_the_tab_order() {
    let view = Node::row(
        "r",
        vec![
            Node::control("a", "A", "a", Node::icon("ai", "nd-a", 16.)).enabled(false),
            Node::control("b", "B", "b", Node::icon("bi", "nd-b", 16.)),
        ],
    );
    let mut s = laid(&view, (100., 20.), 1.);
    s.pointer_motion(2., 2.);
    assert_eq!(s.hover(), None);
    s.key(KeyInput::Tab);
    assert_eq!(s.focus(), Some(&Key::from("b")));
    s.key(KeyInput::Tab);
    assert_eq!(s.focus(), Some(&Key::from("b")));
}

#[test]
fn a_card_without_wash_declares_nothing_and_its_close_declares_the_destructive_hover() {
    let mut s = laid(&card("n", "Body", Align::FirstLine), (360., 400.), 1.);
    let tk = tokens();
    let w = tk.washes;
    let f = s.frame(&tk, Instant::now());
    assert_eq!(f.panes.len(), 1);
    assert!(
        f.states.is_empty(),
        "the card has no wash and the close is hidden"
    );
    let pane = rect(&s, "n/pane");
    s.pointer_motion(pane[0] + 40., pane[1] + 4.);
    let f = s.frame(&tk, Instant::now());
    assert_eq!(f.states.len(), 1, "the revealed close, at rest");
    assert_eq!(f.states[0].wash[3], 0.);
    let close = rect(&s, "n/close");
    s.pointer_motion(close[0] + 2., close[1] + 2.);
    let f = s.frame(&tk, Instant::now());
    assert_eq!(f.states[0].wash, w.destructive_hover);
    s.button(true, Instant::now());
    assert_eq!(
        s.frame(&tk, Instant::now()).states[0].wash,
        w.destructive_press
    );
}

#[test]
fn a_pane_never_declares_more_than_eight_washes_and_the_hover_wins_over_markers() {
    let days: Vec<Node> = (0..9)
        .map(|d| {
            Node::control(
                format!("d{d}"),
                format!("{d}"),
                "day",
                Node::icon(format!("i{d}"), "nd-a", 16.),
            )
            .marked(true)
        })
        .collect();
    let view = Node::pane("p", Corner::Token(Radius::Md), Node::row("r", days));
    let mut s = laid(&view, (400., 40.), 1.);
    let tk = tokens();
    let w = tk.washes;
    let lit = |f: &Declaration| f.states.iter().filter(|r| r.wash[3] > 0.).count();
    let f = s.frame(&tk, Instant::now());
    assert_eq!(lit(&f), crate::Frame::BUDGET, "nine markers, eight shown");
    let last = rect(&s, "d8");
    s.pointer_motion(last[0] + 2., last[1] + 2.);
    let f = s.frame(&tk, Instant::now());
    assert_eq!(lit(&f), crate::Frame::BUDGET);
    assert_eq!(f.states[0].wash, w.hover, "the hover is declared first");
    // Hyalo takes the first eight lit regions in order: every lit one precedes every rest one.
    let first_rest = f
        .states
        .iter()
        .position(|r| r.wash[3] == 0.)
        .unwrap_or(f.states.len());
    assert!(f.states[first_rest..].iter().all(|r| r.wash[3] == 0.));
}

#[test]
fn a_hover_that_left_still_counts_while_it_fades() {
    let view = Node::pane(
        "p",
        Corner::Token(Radius::Md),
        Node::row(
            "r",
            (0..9)
                .map(|d| {
                    Node::control(
                        format!("d{d}"),
                        "d",
                        "d",
                        Node::icon(format!("i{d}"), "nd-a", 16.),
                    )
                })
                .collect(),
        ),
    );
    let mut s = laid(&view, (400., 40.), 1.);
    let tk = tokens();
    let t0 = Instant::now();
    let r0 = rect(&s, "d0");
    s.pointer_motion(r0[0] + 2., r0[1] + 2.);
    let lit = s.frame(&tk, t0).states[0].id;
    s.pointer_leave();
    let f = s.frame(&tk, t0);
    assert!(
        f.states.iter().all(|r| r.wash[3] == 0.),
        "it fades in Hyalo, declared at rest"
    );
    // While it fades it is ordered before the rest: it holds one of Hyalo's eight.
    assert_eq!(f.states[0].id, lit);
    let ids = s
        .frame(&tk, t0 + Duration::from_millis(100))
        .states
        .iter()
        .map(|r| r.id)
        .collect::<Vec<_>>();
    assert_eq!(ids[0], lit, "still fading at 100 ms of 150");
    // Once faded, it is at rest like the others, in tree order (d0 is first anyway): check
    // through a later hover on d8 that it no longer takes a place.
    let r8 = rect(&s, "d8");
    s.pointer_motion(r8[0] + 2., r8[1] + 2.);
    let later = s.frame(&tk, t0 + Duration::from_millis(200));
    assert_eq!(later.states.iter().filter(|r| r.wash[3] > 0.).count(), 1);
    assert_eq!(later.states.len(), 9);
}

#[test]
fn region_ids_follow_keys_across_rebuilds_and_states_clear_when_the_control_goes() {
    let mut s = ViewState::new(500);
    let mut text = backend();
    let t = tokens();
    // On glass, where Hyalo draws the washes.
    let two = Node::pane(
        "glass",
        Corner::Pill,
        Node::row(
            "r",
            vec![
                Node::control("a", "A", "a", Node::icon("ai", "nd-a", 16.)),
                Node::control("b", "B", "b", Node::icon("bi", "nd-b", 16.)),
            ],
        ),
    );
    s.layout(
        &two,
        (100., 20.),
        1.,
        t.with_types(&types()),
        &mut text,
        Instant::now(),
    );
    let ids = |s: &mut ViewState| {
        s.frame(&t, Instant::now())
            .states
            .iter()
            .map(|r| r.id)
            .collect::<Vec<_>>()
    };
    let before = ids(&mut s);
    assert!(before.iter().all(|&id| id >= 500));
    s.key(KeyInput::Tab);
    s.key(KeyInput::Tab);
    assert_eq!(s.focus(), Some(&Key::from("b")));
    let swapped = Node::pane(
        "glass",
        Corner::Pill,
        Node::row(
            "r",
            vec![
                Node::control("b", "B", "b", Node::icon("bi", "nd-b", 16.)),
                Node::control("a", "A", "a", Node::icon("ai", "nd-a", 16.)),
            ],
        ),
    );
    s.layout(
        &swapped,
        (100., 20.),
        1.,
        t.with_types(&types()),
        &mut text,
        Instant::now(),
    );
    let after = ids(&mut s);
    assert_eq!(before, [after[1], after[0]], "each key kept its id");
    assert_eq!(s.focus(), Some(&Key::from("b")), "focus followed the key");
    s.layout(
        &Node::pane(
            "glass",
            Corner::Pill,
            Node::row(
                "r",
                vec![Node::control("a", "A", "a", Node::icon("ai", "nd-a", 16.))],
            ),
        ),
        (100., 20.),
        1.,
        t.with_types(&types()),
        &mut text,
        Instant::now(),
    );
    assert_eq!(s.focus(), None);
}

#[test]
fn only_panes_in_the_viewport_are_declared() {
    let view = Node::column(
        "list",
        (0..10)
            .map(|i| card(&format!("c{i}"), "Body", Align::FirstLine))
            .collect(),
    )
    .gap(Space::S2);
    let mut s = laid(&view, (360., 200.), 1.);
    let f = s.frame(&tokens(), Instant::now());
    assert!(
        !f.panes.is_empty() && f.panes.len() < 10,
        "{} panes",
        f.panes.len()
    );
    assert!(f.panes.iter().all(|p| p.pane.y < 200.));
}

#[test]
fn a_view_is_serializable() {
    let v = card("n", "Body", Align::FirstLine);
    let back: Node = serde_json::from_str(&serde_json::to_string(&v).unwrap()).unwrap();
    assert_eq!(back, v);
}

#[test]
fn the_focus_ring_is_painted_only_after_keyboard_focus_and_the_fallback_paints_washes() {
    let view = Node::pane(
        "glass",
        Corner::Pill,
        Node::control("a", "A", "a", Node::icon("ai", "nd-a", 16.)).corner(Corner::Pill),
    );
    let mut s = laid(&view, (40., 40.), 1.);
    let t = tokens();
    let mut none = |_: &str, _: f64| None;
    let paint = |s: &ViewState,
                 fallback: Option<&Declaration>,
                 none: &mut dyn FnMut(&str, f64) -> Option<Arc<nk_icons::Icon>>| {
        let mut c = nk_render::Canvas::new(40, 40, 1.);
        s.paint(&mut c, t.with_types(&types()), none, fallback)
            .unwrap();
        c.finish().chunks(4).filter(|p| p[3] > 0).count()
    };
    assert_eq!(paint(&s, None, &mut none), 0);
    s.key(KeyInput::Tab);
    assert!(paint(&s, None, &mut none) > 0, "the ring");
    let mut s = laid(&view, (40., 40.), 1.);
    s.pointer_motion(5., 5.);
    let f = s.frame(&t, Instant::now());
    assert_eq!(paint(&s, None, &mut none), 0, "Hyalo draws the hover");
    assert!(
        paint(&s, Some(&f), &mut none) > 0,
        "the D5 fallback draws it"
    );
}

#[test]
fn a_shown_state_holds_whatever_the_pointer_and_the_focus_do() {
    let one = |k: &str, shown: Option<FixedState>| {
        let n =
            Node::control(k, k, k, Node::icon(format!("{k}/i"), "nd-a", 16.)).corner(Corner::Pill);
        match shown {
            Some(state) => n.shown(state),
            None => n,
        }
    };
    let view = Node::pane(
        "glass",
        Corner::Pill,
        Node::row(
            "row",
            vec![
                one("h", Some(FixedState::Hover)),
                one("p", Some(FixedState::Press)),
                one("f", Some(FixedState::Focus)),
                one("n", None),
            ],
        ),
    );
    let mut s = laid(&view, (200., 40.), 1.);
    let t = tokens();
    let f = s.frame(&t, Instant::now());
    let wash = |k: &str| {
        let r = rect(&s, k);
        f.states
            .iter()
            .find(|st| (st.bounds.x - r[0]).abs() < 0.5 && st.wash[3] > 0.)
            .map(|st| st.wash)
    };
    assert_eq!(
        wash("h"),
        Some(t.washes.hover),
        "shown hovered with no pointer"
    );
    assert_eq!(
        wash("p"),
        Some(t.washes.press),
        "shown pressed with no button"
    );
    assert_eq!(wash("n"), None, "a live control at rest shows nothing");
    // The ring of the one shown focused, with no keyboard focus anywhere.
    let mut c = nk_render::Canvas::new(200, 40, 1.);
    s.paint(&mut c, t.with_types(&types()), &mut |_, _| None, None)
        .unwrap();
    let r = rect(&s, "f");
    let px = c.finish();
    let lit = (r[0] as usize..(r[0] + r[2]) as usize)
        .flat_map(|x| (0..40).map(move |y| (x, y)))
        .filter(|&(x, y)| px[(y * 200 + x) * 4 + 3] > 0)
        .count();
    assert!(lit > 0, "the focus ring of the one shown focused");
    // A pointer over the plain one lights it as ever, and leaves the shown ones as they are.
    let n = rect(&s, "n");
    s.pointer_motion(n[0] + n[2] / 2., n[1] + n[3] / 2.);
    let f = s.frame(&t, Instant::now());
    let lit = f.states.iter().filter(|st| st.wash[3] > 0.).count();
    assert_eq!(lit, 3, "hover, press and the real hover");
}

#[test]
fn motion_and_radius_tokens_are_read_from_their_exports() {
    let m = Motion::from_static(&statics()).unwrap();
    assert_eq!(m.base, Duration::from_millis(180));
    assert_eq!(m.slow, Duration::from_millis(260));
    assert_eq!(m.ease.at(0.), 0.);
    assert!((m.ease.at(1.) - 1.).abs() < 1e-9);
    let path: Vec<f64> = (0..=20).map(|i| m.ease.at(i as f64 / 20.)).collect();
    assert!(path.windows(2).all(|w| w[1] >= w[0]), "monotonic");
    assert!(m.ease.at(0.5) > 0.6, "decelerates: {}", m.ease.at(0.5));
    let mut v = statics();
    v["scss"]["dur-base"] = json!("0.18s");
    assert!(Motion::from_static(&v).is_err());
    assert!(Bezier::parse("ease-in").is_err());
    assert_eq!(Radii::from_static(&statics()).unwrap().px(Radius::Xl), 32.);
    assert_eq!(
        Corner::Token(Radius::Xl).of(100., 40., &tokens().radii),
        20.,
        "never past half the side"
    );
}

/// A group: its header, and its cards in a reveal; another card below it.
fn group(open: bool) -> Node {
    Node::column(
        "list",
        vec![
            Node::control(
                "head",
                "Group",
                "toggle",
                Node::text("head/t", "Group", style(13.)),
            ),
            Node::reveal(
                "cards",
                open,
                Node::column(
                    "cards/list",
                    vec![
                        card("a", "One", Align::FirstLine),
                        card("b", "Two", Align::FirstLine),
                    ],
                )
                .gap(Space::S2),
            ),
            card("below", "Three", Align::FirstLine),
        ],
    )
    .gap(Space::S2)
}

#[test]
fn a_reveal_first_seen_takes_its_state_at_once_and_closed_it_hides_its_controls() {
    let t = tokens();
    let mut s = laid(&group(false), (360., 800.), 1.);
    assert!(!s.animating());
    assert_eq!(rect(&s, "cards")[3], 0.);
    let tree = s.semantics(nk_a11y::Node::new(1, nk_a11y::Role::Window, "NC"), 2);
    assert_eq!(
        tree.nodes
            .values()
            .filter(|n| n.role == nk_a11y::Role::Panel)
            .count(),
        1,
        "only the card below"
    );
    let f = s.frame(&t, Instant::now());
    assert_eq!(f.panes.len(), 1);
    s.key(KeyInput::Tab);
    s.key(KeyInput::Tab);
    assert_eq!(
        s.focus(),
        Some(&Key::from("below/card")),
        "the hidden cards are not in Tab order"
    );
    let s = laid(&group(true), (360., 800.), 1.);
    assert!(!s.animating());
    assert!(rect(&s, "cards")[3] > 100.);
}

#[test]
fn a_reveal_unrolls_with_the_tokens_and_what_is_below_follows_without_sliding() {
    let t = tokens();
    let mut text = backend();
    let mut s = ViewState::new(0);
    let t0 = Instant::now();
    s.layout(
        &group(false),
        (360., 800.),
        1.,
        t.with_types(&types()),
        &mut text,
        t0,
    );
    let below0 = rect(&s, "below/pane")[1];
    s.layout(
        &group(true),
        (360., 800.),
        1.,
        t.with_types(&types()),
        &mut text,
        t0,
    );
    assert!(s.animating());
    assert_eq!(rect(&s, "cards")[3], 0., "it starts closed");
    let half = t0 + t.motion.slow / 2;
    assert!(s.tick(t.with_types(&types()), &mut text, half).animating);
    let mid = rect(&s, "cards")[3];
    let full = rect(&s, "cards/list")[3];
    assert!(mid > 0. && mid < full, "{mid} of {full}");
    assert!(
        mid > full / 2.,
        "ease-emphasized is past half at half time: {mid} of {full}"
    );
    // The card below follows the reveal, frame by frame: it is the reveal's height lower.
    assert_eq!(rect(&s, "below/pane")[1], below0 + mid);
    // Content is clipped and fading: a pane cut by the reveal is declared cut.
    let a = placed(&s, "a/pane").alpha;
    assert!(a > 0. && a < 1.);
    let f = s.frame(&t, half);
    // Declared whole, cut straight where the reveal ends; its glass formed as far as the reveal
    // is open, ahead of its content (#764, `appear`).
    let cards = rect(&s, "cards");
    let b = rect(&s, "b/pane");
    assert!(
        b[1] < cards[1] + cards[3] && b[1] + b[3] > cards[1] + cards[3],
        "b is cut"
    );
    let fb = f
        .panes
        .iter()
        .find(|p| p.key == Key::from("b/pane"))
        .unwrap();
    assert_eq!(fb.pane.height, b[3]);
    let formed = placed(&s, "b/pane").formed;
    assert_eq!(fb.opacity, formed);
    assert!(
        formed > a,
        "the glass forms ahead of what lies on it ({formed} vs {a})"
    );
    let cut = fb
        .clip
        .expect("a pane cut by the reveal is declared with its clip");
    assert_eq!(cut[1] + cut[3], cards[1] + cards[3]);
    let below = f
        .panes
        .iter()
        .find(|p| p.key == Key::from("below/pane"))
        .unwrap();
    assert_eq!((below.clip, below.opacity), (None, 1.));
    assert!(
        !s.tick(t.with_types(&types()), &mut text, t0 + t.motion.slow)
            .animating
    );
    assert_eq!(rect(&s, "cards")[3], full);
    assert_eq!(placed(&s, "a/pane").alpha, 1.);
}

#[test]
fn a_reveal_turned_back_midway_eases_from_where_it_is() {
    let t = tokens();
    let mut text = backend();
    let mut s = ViewState::new(0);
    let t0 = Instant::now();
    s.layout(
        &group(false),
        (360., 800.),
        1.,
        t.with_types(&types()),
        &mut text,
        t0,
    );
    s.layout(
        &group(true),
        (360., 800.),
        1.,
        t.with_types(&types()),
        &mut text,
        t0,
    );
    let t1 = t0 + t.motion.slow / 2;
    s.tick(t.with_types(&types()), &mut text, t1);
    let mid = rect(&s, "cards")[3];
    s.layout(
        &group(false),
        (360., 800.),
        1.,
        t.with_types(&types()),
        &mut text,
        t1,
    );
    assert_eq!(rect(&s, "cards")[3], mid, "no jump");
    s.tick(t.with_types(&types()), &mut text, t1 + t.motion.base / 2);
    let closing = rect(&s, "cards")[3];
    assert!(closing < mid && closing > 0.);
    assert!(
        !s.tick(t.with_types(&types()), &mut text, t1 + t.motion.base)
            .animating
    );
    assert_eq!(rect(&s, "cards")[3], 0.);
}

#[test]
fn a_pane_the_model_moved_slides_from_where_it_was_drawn() {
    let t = tokens();
    let mut text = backend();
    let mut s = ViewState::new(0);
    let t0 = Instant::now();
    let list = |ids: &[&str]| {
        Node::column(
            "list",
            ids.iter()
                .map(|i| card(i, "Body", Align::FirstLine))
                .collect(),
        )
        .gap(Space::S2)
    };
    s.layout(
        &list(&["a", "b"]),
        (360., 800.),
        1.,
        t.with_types(&types()),
        &mut text,
        t0,
    );
    let was = rect(&s, "b/pane");
    let close_was = rect(&s, "b/close");
    s.layout(
        &list(&["b"]),
        (360., 800.),
        1.,
        t.with_types(&types()),
        &mut text,
        t0,
    );
    assert_eq!(rect(&s, "b/pane"), was, "drawn where it was");
    assert_eq!(rect(&s, "b/close"), close_was, "with what is in it");
    s.tick(t.with_types(&types()), &mut text, t0 + t.motion.base / 2);
    let mid = rect(&s, "b/pane")[1];
    assert!(mid > 0. && mid < was[1], "{mid}");
    assert!(
        !s.tick(t.with_types(&types()), &mut text, t0 + t.motion.base)
            .animating
    );
    assert_eq!(rect(&s, "b/pane")[1], 0.);
}

#[test]
fn without_slides_a_moved_pane_is_laid_where_it_is() {
    let t = tokens();
    let mut text = backend();
    let mut s = ViewState::new(0);
    s.set_slides(false);
    let t0 = Instant::now();
    let list = |ids: &[&str]| {
        Node::column(
            "list",
            ids.iter()
                .map(|i| card(i, "Body", Align::FirstLine))
                .collect(),
        )
        .gap(Space::S2)
    };
    s.layout(
        &list(&["a", "b"]),
        (360., 800.),
        1.,
        t.with_types(&types()),
        &mut text,
        t0,
    );
    s.layout(
        &list(&["b"]),
        (360., 800.),
        1.,
        t.with_types(&types()),
        &mut text,
        t0,
    );
    assert_eq!(rect(&s, "b/pane")[1], 0.);
    assert!(!s.animating());
}

#[test]
fn with_reduced_motion_everything_lands_at_once() {
    let t = tokens();
    let mut text = backend();
    let mut s = ViewState::new(0);
    s.set_reduced_motion(true);
    let t0 = Instant::now();
    s.layout(
        &group(false),
        (360., 800.),
        1.,
        t.with_types(&types()),
        &mut text,
        t0,
    );
    s.layout(
        &group(true),
        (360., 800.),
        1.,
        t.with_types(&types()),
        &mut text,
        t0,
    );
    assert!(!s.animating());
    assert!(rect(&s, "cards")[3] > 100.);
}

fn swipeable(id: &str) -> Node {
    let mut n = card(id, "Body", Align::FirstLine);
    if let Kind::Frame(p) = &mut n.kind {
        let c = std::mem::replace(&mut *p.child, Node::spacer("_"));
        *p.child = c.swipe("dismiss");
    }
    n
}
fn swipe_list(ids: &[&str]) -> Node {
    Node::column("list", ids.iter().map(|i| swipeable(i)).collect()).gap(Space::S2)
}
/// A point on the card's body, away from its close button.
fn on_card(s: &ViewState, id: &str) -> (f64, f64) {
    let r = rect(s, &format!("{id}/pane"));
    (r[0] + 60., r[1] + r[3] / 2.)
}

#[test]
fn a_card_swiped_past_the_threshold_leaves_and_is_reported_when_gone() {
    let t = tokens();
    let mut text = backend();
    let mut s = ViewState::new(0);
    let t0 = Instant::now();
    s.layout(
        &swipe_list(&["a", "b"]),
        (360., 800.),
        1.,
        t.with_types(&types()),
        &mut text,
        t0,
    );
    let (a0, b0) = (rect(&s, "a/pane"), rect(&s, "b/pane"));
    let placed_before_title = rect(&s, "a/title")[0];
    let (x, y) = on_card(&s, "a");
    s.pointer_motion(x, y);
    s.button(true, t0);
    assert_eq!(s.press(), Some(&Key::from("a/card")));
    s.pointer_motion(x + 5., y);
    assert_eq!(rect(&s, "a/pane"), a0, "not a swipe yet");
    assert!(s.pointer_motion(x + 60., y + 2.));
    assert_eq!(s.press(), None, "the swipe cancels the press");
    assert_eq!(rect(&s, "a/pane")[0], a0[0] + 60.);
    assert_eq!(
        rect(&s, "a/title")[0],
        placed_before_title + 60.,
        "with all it holds"
    );
    let alpha = placed(&s, "a/title").alpha;
    assert!(alpha < 1. && alpha > 0.5, "{alpha}");
    assert_eq!(rect(&s, "b/pane"), b0, "the others stay");
    s.pointer_motion(x + 120., y);
    assert_eq!(s.button(false, t0), None, "the release opens nothing");
    assert!(s.animating());
    let mid = s.tick(t.with_types(&types()), &mut text, t0 + t.motion.base / 2);
    assert!(mid.animating && mid.activated.is_empty());
    let xm = rect(&s, "a/pane")[0];
    assert!(xm > a0[0] + 120. && xm < 360., "{xm}");
    let end = s.tick(t.with_types(&types()), &mut text, t0 + t.motion.base);
    assert_eq!(
        end.activated,
        vec![Activated {
            key: Key::from("a/card"),
            action: "dismiss".into(),
            value: None,
        }]
    );
    assert_eq!(
        placed(&s, "a/pane").alpha,
        0.,
        "gone until the model drops it"
    );
    let f = s.frame(&t, t0 + t.motion.base);
    assert!(f.panes.iter().all(|p| p.key != Key::from("a/pane")));
    // The model drops it: the card below slides up from where it was drawn.
    let t1 = t0 + t.motion.base;
    s.layout(
        &swipe_list(&["b"]),
        (360., 800.),
        1.,
        t.with_types(&types()),
        &mut text,
        t1,
    );
    assert_eq!(rect(&s, "b/pane"), b0);
    assert!(
        !s.tick(t.with_types(&types()), &mut text, t1 + t.motion.base)
            .animating
    );
    assert_eq!(rect(&s, "b/pane")[1], a0[1]);
}

#[test]
fn a_swipe_short_of_the_threshold_settles_back() {
    let t = tokens();
    let mut text = backend();
    let mut s = ViewState::new(0);
    let t0 = Instant::now();
    s.layout(
        &swipe_list(&["a"]),
        (360., 800.),
        1.,
        t.with_types(&types()),
        &mut text,
        t0,
    );
    let a0 = rect(&s, "a/pane");
    let (x, y) = on_card(&s, "a");
    s.pointer_motion(x, y);
    s.button(true, t0);
    s.pointer_motion(x - 50., y);
    assert_eq!(rect(&s, "a/pane")[0], a0[0] - 50.);
    assert_eq!(s.button(false, t0), None);
    let end = s.tick(t.with_types(&types()), &mut text, t0 + t.motion.base);
    assert!(!end.animating && end.activated.is_empty());
    assert_eq!(rect(&s, "a/pane"), a0);
    assert_eq!(placed(&s, "a/title").alpha, 1.);
}

#[test]
fn a_drag_more_down_than_across_stays_a_press() {
    let mut s = laid(&swipe_list(&["a"]), (360., 800.), 1.);
    let a0 = rect(&s, "a/pane");
    let (x, y) = on_card(&s, "a");
    s.pointer_motion(x, y);
    s.button(true, Instant::now());
    s.pointer_motion(x + 10., y + 20.);
    assert_eq!(rect(&s, "a/pane"), a0);
    assert_eq!(
        s.button(false, Instant::now()),
        Some(Activated {
            key: Key::from("a/card"),
            action: "open".into(),
            value: None,
        })
    );
}

#[test]
fn a_press_on_a_button_inside_the_card_never_swipes() {
    let mut s = laid(&swipe_list(&["a"]), (360., 800.), 1.);
    let a0 = rect(&s, "a/pane");
    let (x, y) = on_card(&s, "a");
    s.pointer_motion(x, y);
    let c = rect(&s, "a/close");
    let (cx, cy) = (c[0] + c[2] / 2., c[1] + c[3] / 2.);
    s.pointer_motion(cx, cy);
    assert_eq!(s.hover(), Some(&Key::from("a/close")));
    s.button(true, Instant::now());
    s.pointer_motion(cx - 100., cy);
    assert_eq!(rect(&s, "a/pane"), a0);
    assert_eq!(s.button(false, Instant::now()), None);
}

#[test]
fn the_drag_resists_past_its_free_travel() {
    let mut s = laid(&swipe_list(&["a"]), (360., 800.), 1.);
    let a0 = rect(&s, "a/pane");
    let (x, y) = on_card(&s, "a");
    s.pointer_motion(x, y);
    s.button(true, Instant::now());
    s.pointer_motion(x + 300., y);
    // 140 px follow freely, then 15 % of the other 160: 164, on the pixel grid.
    assert_eq!(rect(&s, "a/pane")[0], a0[0] + 164.);
    let alpha = placed(&s, "a/title").alpha;
    assert!((alpha - (1. - 164. / 320.)).abs() < 1e-9, "{alpha}");
}

#[test]
fn with_reduced_motion_a_fling_is_reported_on_release() {
    let t = tokens();
    let mut text = backend();
    let mut s = ViewState::new(0);
    s.set_reduced_motion(true);
    let t0 = Instant::now();
    s.layout(
        &swipe_list(&["a"]),
        (360., 800.),
        1.,
        t.with_types(&types()),
        &mut text,
        t0,
    );
    let (x, y) = on_card(&s, "a");
    s.pointer_motion(x, y);
    s.button(true, t0);
    s.pointer_motion(x + 100., y);
    assert_eq!(
        s.button(false, t0),
        Some(Activated {
            key: Key::from("a/card"),
            action: "dismiss".into(),
            value: None,
        })
    );
    assert!(!s.animating());
    assert_eq!(placed(&s, "a/pane").alpha, 0.);
}

#[test]
fn frame_groups_share_a_group_per_clip_and_opacity() {
    let t = tokens();
    let mut s = laid(&swipe_list(&["a", "b"]), (360., 800.), 1.);
    let f = s.frame(&t, Instant::now());
    let tone = nk_wayland::Tone {
        saturation: 1.,
        ceiling: 1.,
        lift: 0.,
        gain: 1.,
        wash: [0.; 4],
        ambient: 0.,
        ambient_lift: 0.,
        ambient_gain: 0.,
    };
    let shadow = nk_wayland::Shadow {
        opacity_small: 0.,
        opacity_large: 0.,
        blur_small: 0.,
        blur_large: 0.,
        offset: 0.,
    };
    let g = f.groups(tone, shadow);
    assert_eq!(g.len(), 1);
    assert_eq!(g[0].shapes.len(), 2);
    assert!(g[0].clip.is_none() && g[0].opacity == 1.);
}

fn feed_of(rows: Vec<Node>) -> Node {
    Node::column(
        "page",
        vec![
            Node::text("head", "Notifications", style(14.)),
            Node::scroll("feed", Node::column("list", rows).gap(Space::S2)),
        ],
    )
    .gap(Space::S2)
}
fn feed(n: usize) -> Node {
    feed_of(
        (0..n)
            .map(|i| card(&format!("c{i}"), "Body", Align::FirstLine))
            .collect(),
    )
}
/// Ticks every 16 ms from `from` until nothing moves (at most 3 s); returns when it stopped.
fn settle(s: &mut ViewState, t: &Tokens, text: &mut ParleyBackend, from: Instant) -> Instant {
    let mut now = from;
    while s.animating() && now < from + Duration::from_secs(3) {
        now += Duration::from_millis(16);
        s.tick(t.with_types(&types()), text, now);
    }
    now
}
fn offset(s: &ViewState) -> f64 {
    s.window(&Key::from("feed")).unwrap().0
}

#[test]
fn a_scroll_region_takes_its_content_height_and_gives_it_up_when_its_column_runs_short() {
    let roomy = laid(&feed(10), (360., 2000.), 1.);
    let content = 10. * rect(&roomy, "c0/pane")[3] + 9. * 8.;
    assert_eq!(
        rect(&roomy, "feed")[3],
        content,
        "with room, as tall as its content"
    );
    let s = laid(&feed(10), (360., 400.), 1.);
    let feed = rect(&s, "feed");
    assert_eq!(
        feed[1] + feed[3],
        400.,
        "short of room, it takes what the column leaves"
    );
    assert_eq!(rect(&s, "head")[1], 0., "and the rest keeps its place");
    assert_eq!(s.window(&Key::from("feed")), Some((0., feed[3])));
    assert!(matches!(placed(&s, "feed").what, What::Scroll { content: c, .. } if c == content));
    // What lies past the viewport is cut away: not declared, not hit.
    let mut s = s;
    let f = s.frame(&tokens(), Instant::now());
    assert!(f.panes.iter().all(|p| p.pane.y < 400.));
    let last = f.panes.last().unwrap();
    assert_eq!(
        last.clip.map(|c| c[1] + c[3]),
        Some(400.),
        "a card the viewport cuts is cut straight"
    );
}

#[test]
fn the_wheel_scrolls_the_region_under_the_pointer_within_its_content() {
    let t = tokens();
    let mut text = backend();
    let mut s = ViewState::new(0);
    let t0 = Instant::now();
    s.layout(
        &feed(10),
        (360., 400.),
        1.,
        t.with_types(&types()),
        &mut text,
        t0,
    );
    let (h, c0) = (rect(&s, "feed")[3], rect(&s, "c0/pane"));
    let content = match placed(&s, "feed").what {
        What::Scroll { content, .. } => content,
        _ => unreachable!(),
    };
    assert!(
        !s.scroll(ScrollBy::Pixels(100.)),
        "no pointer, nothing scrolls"
    );
    s.pointer_motion(5., 5.);
    assert!(
        !s.scroll(ScrollBy::Pixels(100.)),
        "the header does not scroll"
    );
    s.pointer_motion(60., 200.);
    assert!(!s.scroll(ScrollBy::Pixels(-100.)), "already at the top");
    assert!(s.scroll(ScrollBy::Pixels(100.)));
    assert!(s.animating(), "laid out at the next tick");
    s.tick(
        t.with_types(&types()),
        &mut text,
        t0 + Duration::from_millis(16),
    );
    assert_eq!(rect(&s, "c0/pane")[1], c0[1] - 100.);
    assert_eq!(offset(&s), 100.);
    // A detent is the viewport's height to the 2/3, as GTK's.
    assert!(s.scroll(ScrollBy::Steps(1.)));
    s.tick(
        t.with_types(&types()),
        &mut text,
        t0 + Duration::from_millis(32),
    );
    assert_eq!(offset(&s), (100. + h.powf(2. / 3.)).round());
    assert!(s.scroll(ScrollBy::Pixels(1e6)));
    s.tick(
        t.with_types(&types()),
        &mut text,
        t0 + Duration::from_millis(48),
    );
    assert_eq!(offset(&s), content - h, "never past its content");
    assert!(!s.scroll(ScrollBy::Pixels(10.)), "already at the end");
    // Hover follows what moved under the pointer.
    let under = s
        .placed()
        .iter()
        .filter(|p| matches!(p.what, What::Control(_)) && p.key.0.ends_with("/card"))
        .find(|p| {
            p.visible()
                .is_some_and(|r| r[1] <= 200. && 200. < r[1] + r[3])
        })
        .map(|p| p.key.clone());
    assert_eq!(s.hover().cloned(), under);
}

#[test]
fn page_keys_move_the_focused_region_and_tab_scrolls_the_focus_into_view() {
    let t = tokens();
    let mut text = backend();
    let mut s = ViewState::new(0);
    let t0 = Instant::now();
    s.layout(
        &feed(10),
        (360., 400.),
        1.,
        t.with_types(&types()),
        &mut text,
        t0,
    );
    let feed = rect(&s, "feed");
    // Tab walks card, close, card, close...: the ninth stop is c4's card, below the view.
    for _ in 0..9 {
        s.key(KeyInput::Tab);
    }
    assert_eq!(s.focus(), Some(&Key::from("c4/card")));
    let now = settle(&mut s, &t, &mut text, t0);
    let r = rect(&s, "c4/card");
    assert_eq!(
        r[1] + r[3],
        feed[1] + feed[3] - t.focus.gap - t.focus.width,
        "scrolled by as little as shows the whole external ring"
    );
    let at = offset(&s);
    s.key(KeyInput::PageDown);
    let now = settle(&mut s, &t, &mut text, now);
    assert_eq!(offset(&s), (at + 0.9 * feed[3]).round());
    s.key(KeyInput::End);
    let now = settle(&mut s, &t, &mut text, now);
    let content = match placed(&s, "feed").what {
        What::Scroll { content, .. } => content,
        _ => unreachable!(),
    };
    assert_eq!(offset(&s), content - feed[3]);
    s.key(KeyInput::PageUp);
    let now = settle(&mut s, &t, &mut text, now);
    assert_eq!(offset(&s), (content - feed[3] - 0.9 * feed[3]).round());
    s.key(KeyInput::Home);
    settle(&mut s, &t, &mut text, now);
    assert_eq!(offset(&s), 0.);
    // Shift+Tab back to c0's card: already in view, nothing moves.
    s.key(KeyInput::Tab);
    assert_eq!(offset(&s), 0.);
}

#[test]
fn the_bar_shows_on_scroll_hides_after_its_delay_and_its_lane_takes_presses_and_drags() {
    let t = tokens();
    let mut text = backend();
    let mut s = ViewState::new(0);
    let t0 = Instant::now();
    s.layout(
        &feed(20),
        (360., 400.),
        1.,
        t.with_types(&types()),
        &mut text,
        t0,
    );
    let feed = rect(&s, "feed");
    let lane = (feed[0] + feed[2] - 6., feed[1] + feed[3] - 20.);
    // Hidden, the lane is the content's: a press there presses the card under it.
    s.pointer_leave();
    let now = settle(&mut s, &t, &mut text, t0);
    s.pointer_motion(lane.0, lane.1);
    let now = settle(&mut s, &t, &mut text, now);
    s.pointer_leave();
    let now = settle(&mut s, &t, &mut text, now);
    s.pointer_motion(lane.0, lane.1);
    s.button(true, now);
    assert!(
        s.press().is_some(),
        "motion over the region reveals it from the next tick only"
    );
    s.button(false, now);
    // FixedState (motion over the region revealed it), the lane takes the press: it jumps there
    // and presses nothing below.
    s.tick(
        t.with_types(&types()),
        &mut text,
        now + Duration::from_millis(16),
    );
    let now = now + Duration::from_millis(16);
    s.button(true, now);
    assert_eq!(s.press(), None);
    let now = now + Duration::from_millis(16);
    s.tick(t.with_types(&types()), &mut text, now);
    let jumped = offset(&s);
    assert!(jumped > 0., "a press low on the track jumps down");
    // It drags from there, the thumb following the pointer.
    s.pointer_motion(lane.0, lane.1 - 50.);
    let now = now + Duration::from_millis(16);
    s.tick(t.with_types(&types()), &mut text, now);
    assert!(offset(&s) < jumped, "dragging up scrolls up");
    assert_eq!(s.hover(), None, "the lane keeps its hover from the content");
    assert_eq!(s.button(false, now), None);
    // Off the region, it fades after its delay; then the lane is the content's again.
    s.pointer_leave();
    let gone = settle(&mut s, &t, &mut text, now);
    assert!(
        gone - now >= Duration::from_millis(1100),
        "{:?}",
        gone - now
    );
    assert!(gone - now < Duration::from_millis(1100 + 250 + 64));
    let y = s
        .placed()
        .iter()
        .filter(|p| p.key.0.ends_with("/card"))
        .find_map(|p| {
            p.visible()
                .filter(|r| r[3] == p.rect[3])
                .map(|r| r[1] + r[3] / 2.)
        })
        .unwrap();
    s.pointer_motion(lane.0, y);
    s.button(true, gone);
    assert!(s.press().is_some());
}

#[test]
fn a_rebuild_keeps_the_first_card_in_view_where_it_was() {
    let t = tokens();
    let mut text = backend();
    let mut s = ViewState::new(0);
    let t0 = Instant::now();
    s.layout(
        &feed(10),
        (360., 400.),
        1.,
        t.with_types(&types()),
        &mut text,
        t0,
    );
    s.pointer_motion(60., 200.);
    s.scroll(ScrollBy::Pixels(200.));
    let now = settle(&mut s, &t, &mut text, t0);
    let first = s
        .placed()
        .iter()
        .filter(|p| matches!(p.what, What::Pane(_)))
        .find(|p| p.visible().is_some())
        .map(|p| (p.key.clone(), p.rect))
        .unwrap();
    // A notification arrives at the top while the reader is down the list.
    let mut rows = vec![card("new", "Body", Align::FirstLine)];
    rows.extend((0..10).map(|i| card(&format!("c{i}"), "Body", Align::FirstLine)));
    s.layout(
        &feed_of(rows),
        (360., 400.),
        1.,
        t.with_types(&types()),
        &mut text,
        now,
    );
    assert_eq!(s.rect(&first.0), Some(first.1), "what was read stays put");
    assert_eq!(offset(&s), 200. + rect(&s, "new/pane")[3] + 8.);
    s.tick(t.with_types(&types()), &mut text, now + t.motion.base / 2);
    assert_eq!(s.rect(&first.0), Some(first.1), "and nothing slides");
    // At the top, a new card pushes the list down as it always did.
    let mut s = ViewState::new(0);
    s.layout(
        &feed(3),
        (360., 400.),
        1.,
        t.with_types(&types()),
        &mut text,
        now,
    );
    let c0 = rect(&s, "c0/pane");
    let mut rows = vec![card("new", "Body", Align::FirstLine)];
    rows.extend((0..3).map(|i| card(&format!("c{i}"), "Body", Align::FirstLine)));
    s.layout(
        &feed_of(rows),
        (360., 400.),
        1.,
        t.with_types(&types()),
        &mut text,
        now,
    );
    assert_eq!(offset(&s), 0.);
    let later = settle(&mut s, &t, &mut text, now);
    assert!(later > now);
    assert!(rect(&s, "c0/pane")[1] > c0[1]);
}

#[test]
fn placeholders_stand_in_for_rows_outside_the_window_at_the_height_they_had() {
    let t = tokens();
    let mut text = backend();
    let mut s = ViewState::new(0);
    let t0 = Instant::now();
    s.layout(
        &feed(30),
        (360., 400.),
        1.,
        t.with_types(&types()),
        &mut text,
        t0,
    );
    let whole = placed(&s, "feed").what.clone();
    let heights: Vec<f64> = (0..30)
        .map(|i| rect(&s, &format!("c{i}/pane"))[3])
        .collect();
    // The surface builds what its window shows and keeps the rest's heights.
    let (top, h) = s.window(&Key::from("feed")).unwrap();
    let mut y = 0.;
    let rows: Vec<Node> = (0..30)
        .map(|i| {
            let shown = y < top + h && y + heights[i] > top;
            y += heights[i] + 8.;
            if shown {
                card(&format!("c{i}"), "Body", Align::FirstLine)
            } else {
                Node::placeholder(format!("c{i}/pane"), heights[i])
            }
        })
        .collect();
    let built = rows
        .iter()
        .filter(|n| matches!(n.kind, Kind::Frame(_)))
        .count();
    assert!(built < 10, "{built} built");
    s.layout(
        &feed_of(rows),
        (360., 400.),
        1.,
        t.with_types(&types()),
        &mut text,
        t0,
    );
    assert!(
        matches!((placed(&s, "feed").what.clone(), whole), (What::Scroll { content: a, .. }, What::Scroll { content: b, .. }) if a == b),
        "the content keeps its height"
    );
    assert_eq!(rect(&s, "c29/pane")[3], heights[29]);
    assert!(
        s.text().get(&Key::from("c29/title")).is_none(),
        "nothing unbuilt is shaped"
    );
}

#[test]
fn the_reader_can_find_rows_outside_the_viewport_without_hearing_them_as_showing() {
    let row =
        |key, name| Node::control(key, name, key, Node::spacer(format!("{key}/inner"))).height(40.);
    let scroller = Node::scroll(
        "list",
        Node::column(
            "rows",
            vec![row("first", "First row"), row("second", "Second row")],
        ),
    )
    .height(50.);
    let mut state = laid(
        &Node::column("root", vec![scroller.clone()]),
        (240., 80.),
        1.,
    );
    let tree = state.semantics(nk_a11y::Node::new(1, nk_a11y::Role::Window, "Test"), 2);
    let node = |name| tree.nodes.values().find(|node| node.name == name).unwrap();
    assert!(!node("First row").states.offscreen);
    assert!(!node("Second row").states.offscreen);

    let mut state = laid(
        &Node::column("root", vec![scroller.height(40.)]),
        (240., 80.),
        1.,
    );
    let tree = state.semantics(nk_a11y::Node::new(1, nk_a11y::Role::Window, "Test"), 2);
    let second = tree
        .nodes
        .values()
        .find(|n| n.name == "Second row")
        .unwrap();
    assert!(second.states.offscreen);
    assert!(second.actions.contains(&nk_a11y::Action::Activate));
}

#[test]
fn a_scroll_region_is_a_scroll_pane_holding_its_cards() {
    let mut s = laid(&feed(3), (360., 400.), 1.);
    let tree = s.semantics(nk_a11y::Node::new(1, nk_a11y::Role::Panel, "NC"), 2);
    let (&pane_id, _) = tree
        .nodes
        .iter()
        .find(|(_, n)| n.role == nk_a11y::Role::ScrollPane)
        .expect("a scroll pane");
    let held = &tree.nodes[&pane_id].children;
    assert_eq!(held.len(), 3);
    assert!(
        held.iter()
            .all(|id| tree.nodes[id].role == nk_a11y::Role::Panel)
    );
}

/// A card as TS built it: its content, and over it the close at its top-left corner and an
/// action column at its right edge, centred, as `Gtk.Overlay` layers.
fn floating(id: &str, layers: bool) -> Node {
    let content = Node::row(
        format!("{id}/row"),
        vec![
            // Under the close, as the app's icon was in TS.
            Node::control(
                format!("{id}/app"),
                "App",
                "app",
                Node::icon(format!("{id}/icon"), "nd-app", 32.),
            ),
            Node::text(format!("{id}/title"), "Title", style(14.)).grow(),
        ],
    )
    .gap(Space::S3)
    .padding(Padding::symmetric(Space::S3, Space::S4))
    .align(Align::FirstLine);
    let mut body = Node::overlay(format!("{id}/over"), content);
    if layers {
        body = body
            .layer(
                Align::Start,
                Align::Start,
                Padding::all(Space::S1),
                Node::control(
                    format!("{id}/close"),
                    "Close",
                    "close",
                    Node::icon(format!("{id}/x"), "nd-window-close", 16.),
                )
                .revealed_with(format!("{id}/pane"))
                .wash(Wash::Destructive),
            )
            .layer(
                Align::End,
                Align::Center,
                Padding {
                    right: Some(Space::S3),
                    ..Padding::default()
                },
                Node::control(
                    format!("{id}/reply"),
                    "Reply",
                    "reply",
                    Node::text(format!("{id}/reply-label"), "Reply", style(12.)),
                ),
            )
            .layer(
                Align::Stretch,
                Align::End,
                Padding::default(),
                Node::text(format!("{id}/strip"), "", style(1.)),
            );
    }
    // In a list, so the card takes the height it measures.
    Node::column(
        "list",
        vec![Node::pane(
            format!("{id}/pane"),
            Corner::Token(Radius::Xl),
            Node::control(format!("{id}/card"), "Open", "open", body).wash(Wash::None),
        )],
    )
}

#[test]
fn an_overlay_is_the_size_of_its_base_and_places_each_layer_by_its_alignment_and_inset() {
    let plain = laid(&floating("n", false), (360., 400.), 1.);
    let s = laid(&floating("n", true), (360., 400.), 1.);
    let pane = rect(&s, "n/pane");
    assert!(pane[3] < 400., "measured, not the surface's height");
    assert_eq!(pane, rect(&plain, "n/pane"), "layers never add to the size");
    assert_eq!(
        rect(&s, "n/row"),
        rect(&plain, "n/row"),
        "nor move the base"
    );
    let close = rect(&s, "n/close");
    assert_eq!(
        [close[0], close[1]],
        [pane[0] + 4., pane[1] + 4.],
        "the close over the top-left corner"
    );
    assert_eq!(close[2], 16.);
    let reply = rect(&s, "n/reply");
    assert_eq!(
        reply[0] + reply[2],
        pane[0] + pane[2] - 12.,
        "at the right edge"
    );
    assert!(
        ((reply[1] + reply[3] / 2.) - (pane[1] + pane[3] / 2.)).abs() <= 0.5,
        "centred down"
    );
    let strip = rect(&s, "n/strip");
    assert_eq!(
        [strip[0], strip[2], strip[1] + strip[3]],
        [pane[0], pane[2], pane[1] + pane[3]],
        "stretched across, at the bottom"
    );
}

#[test]
fn a_layer_at_a_point_is_placed_there_at_its_natural_size_outside_its_base_too() {
    let base = Node::spacer("base");
    let badge = Node::control(
        "badge",
        "Remove",
        "remove",
        Node::icon("x", "nd-window-close", 16.),
    );
    let view = Node::column(
        "col",
        vec![
            Node::spacer("top"),
            Node::overlay("over", Node::pane("tile", Corner::Pill, base))
                .layer_at(300., -3., badge),
        ],
    );
    let s = laid(&view, (360., 400.), 1.);
    let tile = rect(&s, "tile");
    let b = rect(&s, "badge");
    assert_eq!(
        [b[0], b[1]],
        [tile[0] + 300., tile[1] - 3.],
        "at the point, from the base"
    );
    assert_eq!([b[2], b[3]], [16., 16.], "its natural size, not stretched");
    assert_eq!(rect(&s, "over"), tile, "and adds nothing to the overlay");
}

#[test]
fn a_layer_in_a_frame_stays_where_it_is_put_off_the_pixel_grid_with_what_it_holds() {
    let icon = Node::icon("icon", "nd-window-close", 16.);
    let inner = Node::overlay("inner", Node::spacer("room")).layer_in([0.25, 0.5, 4.5, 2.5], icon);
    let view = Node::overlay("over", Node::spacer("base"))
        .layer_in([10.3, 20.7, 33.4, 31.9], inner)
        .layer_at(5.3, 5.3, Node::icon("snapped", "nd-window-close", 16.));
    let s = laid(&view, (200., 100.), 1.);
    assert_eq!(
        rect(&s, "inner"),
        [10.3, 20.7, 33.4, 31.9],
        "exactly the frame"
    );
    assert_eq!(
        rect(&s, "icon"),
        [10.3 + 0.25, 20.7 + 0.5, 4.5, 2.5],
        "what it holds is off the grid too"
    );
    assert_eq!(
        rect(&s, "snapped")[0],
        5.,
        "a layer at a point stays on the grid"
    );
}

/// A body without a Place fills even an off-grid frame. A placed control body and a
/// drawing's body start on device pixels, counting the body's margins once.
#[test]
fn a_component_body_fills_its_exact_box_or_uses_its_own_place() {
    let area = [4.25, 20.25, 40., 32.];
    let fill = Node::control("fill", "Fill", "fill", Node::spacer("body"));
    let icon = Node::icon("glyph", "nd-window-close", 16.)
        .across(Align::End)
        .down(Align::Center)
        .margin_px(2., 4.);
    let button = Node::control("button", "Close", "close", icon);
    let view = Node::overlay("view", Node::spacer("base"))
        .layer_in(area, fill)
        .layer_in([52.25, 20.25, 40., 32.], button)
        .layer_in([100.25, 20.25, 40., 32.], Node::spinner("busy", 16.));
    let state = laid(&view, (150., 80.), 1.25);
    assert_eq!(rect(&state, "body"), area);
    assert_eq!(rect(&state, "glyph"), [72., 28., 16., 16.]);
    assert_eq!(rect(&state, "busy/room"), [112., 28., 16., 16.]);
}

/// The dock's items (#1296 step 3b): a button and the size slider, heard with their state,
/// focused without a ring of the kit's, activated by the keys and by a reader, never by the
/// pointer, which passes through to the dock.
#[test]
fn a_control_area_is_heard_focused_without_a_ring_and_lets_the_pointer_through() {
    use crate::{ControlArea, ControlRange};
    let item = |name: &str, enabled| ControlArea {
        name: name.into(),
        description: "running".into(),
        enabled,
        range: None,
    };
    let size = ControlArea {
        name: "Icon size".into(),
        description: String::new(),
        enabled: true,
        range: Some(ControlRange {
            min: 32.,
            max: 96.,
            current: 64.,
            step: 4.,
            text: "64 pixels".into(),
        }),
    };
    let view = Node::overlay("dock", Node::spacer("room"))
        .layer_in(
            [0., 0., 40., 40.],
            item("Files", true).node("files", "open"),
        )
        .layer_in([40., 0., 4., 40.], size.node("size", "open"))
        .layer_in(
            [44., 0., 40., 40.],
            item("Mail", false).node("mail", "open"),
        );
    let mut s = laid(&view, (84., 40.), 1.);
    let root = nk_a11y::Node::new(1, nk_a11y::Role::Window, "Dock");
    let t = s.semantics(root, 2);
    t.validate().unwrap();
    let said: Vec<_> = t.nodes[&1].children.iter().map(|c| &t.nodes[c]).collect();
    assert_eq!(
        said.iter()
            .map(|n| (n.role, n.name.as_str(), n.states.disabled))
            .collect::<Vec<_>>(),
        [
            (nk_a11y::Role::Button, "Files", false),
            (nk_a11y::Role::Slider, "Icon size", false),
            (nk_a11y::Role::Button, "Mail", true),
        ]
    );
    assert_eq!(said[0].description, "running");
    assert_eq!(said[1].value.as_ref().map(|v| v.current), Some(64.));
    assert!(said[1].actions.contains(&nk_a11y::Action::SetValue));
    // At rest no item is heard expandable; its menu open (`Host::hold_for`), it is expanded.
    assert!(
        said.iter()
            .all(|n| !n.states.expandable && !n.states.expanded)
    );
    let heard = |s: &mut ViewState| {
        let root = nk_a11y::Node::new(1, nk_a11y::Role::Window, "Dock");
        let t = s.semantics(root, 2);
        t.nodes[&1]
            .children
            .iter()
            .map(|c| (t.nodes[c].states.expandable, t.nodes[c].states.expanded))
            .collect::<Vec<_>>()
    };
    s.set_expanded(Some(Key::from("files")));
    assert_eq!(
        heard(&mut s),
        [(true, true), (false, false), (false, false)]
    );
    s.set_expanded(None);
    assert_eq!(heard(&mut s), [(false, false); 3]);
    // The pointer passes through: no hover, no press, nothing activated.
    s.pointer_motion(20., 20.);
    assert!(s.hover().is_none());
    assert!(s.button(true, Instant::now()).is_none() && s.button(false, Instant::now()).is_none());
    // Focused by the dock's keys or a reader: focused, with no ring drawn.
    assert!(s.request(&Key::from("files"), false).is_none());
    assert_eq!(s.focus(), Some(&Key::from("files")));
    let t = tokens();
    let mut c = nk_render::Canvas::new(84, 40, 1.);
    s.paint(
        &mut c,
        t.with_types(&types()),
        &mut |_: &str, _: f64| None,
        None,
    )
    .unwrap();
    assert_eq!(
        c.finish().chunks(4).filter(|p| p[3] > 0).count(),
        0,
        "no ring"
    );
    // Enter, and a reader, activate it; a disabled one does nothing.
    assert_eq!(
        s.key(KeyInput::Activate).map(|a| a.action),
        Some("open".into())
    );
    assert!(s.request(&Key::from("mail"), true).is_none());
    assert!(s.request(&Key::from("files"), true).is_some());
}

#[test]
fn a_pane_at_an_opacity_forms_its_glass_and_content_at_it_times_a_reveal() {
    let cell = |k: &str, o: f64| {
        Node::pane(
            format!("{k}/pane"),
            Corner::Pill,
            Node::text(format!("{k}/t"), "Free", style(13.)),
        )
        .opacity(o)
    };
    let view = Node::column(
        "col",
        vec![
            cell("a", 0.16),
            Node::reveal("r", true, cell("b", 0.5)),
            cell("c", 1.),
        ],
    );
    let mut s = laid(&view, (360., 400.), 1.);
    let frame = s.frame(&tokens(), Instant::now());
    let opacity = |k: &str| {
        frame
            .panes
            .iter()
            .find(|p| p.key == Key::from(k))
            .map(|p| p.opacity)
    };
    assert_eq!(opacity("a/pane"), Some(0.16));
    assert_eq!(opacity("b/pane"), Some(0.5));
    assert_eq!(opacity("c/pane"), Some(1.));
    assert_eq!(placed(&s, "a/t").alpha, 0.16, "its content with it");
}

#[test]
fn a_layer_is_over_its_base_for_the_pointer_and_after_it_in_the_tab_order() {
    let mut s = laid(&floating("n", true), (360., 400.), 1.);
    let (close, app) = (rect(&s, "n/close"), rect(&s, "n/app"));
    let both = crate::layout::intersect(close, app).expect("the close overlaps the icon");
    s.pointer_motion(both[0] + both[2] / 2., both[1] + both[3] / 2.);
    assert_eq!(
        s.hover(),
        Some(&Key::from("n/close")),
        "the close, not the app's icon under it"
    );
    let pane = rect(&s, "n/pane");
    s.pointer_motion(pane[0] + 100., pane[1] + pane[3] / 2.);
    assert_eq!(s.hover(), Some(&Key::from("n/card")));
    let order: Vec<Key> = (0..4)
        .filter_map(|_| {
            s.key(KeyInput::Tab);
            s.focus().cloned()
        })
        .collect();
    assert_eq!(
        order,
        ["n/card", "n/app", "n/close", "n/reply"]
            .map(Key::from)
            .to_vec(),
        "base first, then the layers in order"
    );
    let v = floating("n", true);
    let back: Node = serde_json::from_str(&serde_json::to_string(&v).unwrap()).unwrap();
    assert_eq!(back, v);
}

#[test]
fn a_wheel_scrolls_by_its_detents_and_a_touchpad_by_its_pixels() {
    use nk_wayland::ScrollAmount;
    // Hyalo's wheel: 15 px and one detent (axis_value120 of 120) per notch.
    let wheel = ScrollAmount {
        pixels: 15.,
        detents: Some(1.),
    };
    assert_eq!(ScrollBy::from(wheel), ScrollBy::Steps(1.));
    assert_eq!(
        ScrollBy::from(ScrollAmount::pixels(15.)),
        ScrollBy::Pixels(15.)
    );
    let t = tokens();
    let mut text = backend();
    let mut s = ViewState::new(0);
    let t0 = Instant::now();
    s.layout(
        &feed(10),
        (360., 400.),
        1.,
        t.with_types(&types()),
        &mut text,
        t0,
    );
    let h = rect(&s, "feed")[3];
    s.pointer_motion(60., 200.);
    s.scroll(wheel.into());
    s.tick(
        t.with_types(&types()),
        &mut text,
        t0 + Duration::from_millis(16),
    );
    assert_eq!(
        offset(&s),
        h.powf(2. / 3.).round(),
        "a notch is GTK's step, not 15 px"
    );
}

#[test]
fn a_view_laid_in_bounds_answers_in_surface_coordinates() {
    let view = Node::column("list", vec![card("a", "Body", Align::FirstLine)]);
    let t = tokens();
    let mut s = ViewState::new(1000);
    s.layout_in(
        &view,
        [600., 40., 360., 400.],
        1.,
        t.with_types(&types()),
        &mut backend(),
        Instant::now(),
    );
    let pane = rect(&s, "a/pane");
    assert_eq!((pane[0], pane[1], pane[2]), (600., 40., 360.));
    // The pointer is in surface coordinates: the card is under it there, not at the origin.
    s.pointer_motion(620., 60.);
    assert_eq!(s.hover(), Some(&Key::from("a/card")));
    s.pointer_motion(20., 20.);
    assert_eq!(s.hover(), None);
    // The regions are declared where the view lies.
    let f = s.frame(&t, Instant::now());
    assert_eq!(f.panes.len(), 1);
    assert_eq!((f.panes[0].pane.x, f.panes[0].pane.y), (600., 40.));
}

#[test]
fn a_readers_request_finds_its_control_by_semantic_id() {
    let view = Node::column(
        "list",
        vec![
            card("a", "Body", Align::FirstLine),
            card("b", "Body", Align::FirstLine),
        ],
    )
    .gap(Space::S2);
    let mut s = laid(&view, (360., 600.), 1.);
    let root = nk_a11y::Node::new(1, nk_a11y::Role::Panel, "Centre");
    let tree = s.semantics(root, 100);
    let keys = s.semantic_keys();
    // Every id the map names is a button in the tree, by the same name, and every button is
    // in the map.
    let buttons: Vec<_> = tree
        .nodes
        .values()
        .filter(|n| n.role == nk_a11y::Role::Button)
        .collect();
    assert_eq!(buttons.len(), keys.len());
    for n in buttons {
        let key = &keys[&n.id];
        assert!(
            key.0.ends_with("/card") || key.0.ends_with("/close"),
            "{key:?}"
        );
        assert_eq!(
            n.name,
            if key.0.ends_with("/card") {
                "Open"
            } else {
                "Close"
            }
        );
    }
    let close = keys
        .iter()
        .find(|(_, k)| k.0 == "b/close")
        .map(|(id, _)| *id)
        .unwrap();
    assert_eq!(
        s.request(&keys[&close], true),
        Some(Activated {
            key: Key::from("b/close"),
            action: "close".into(),
            value: None,
        })
    );
    assert_eq!(s.request(&Key::from("b/close"), false), None);
    assert_eq!(s.focus(), Some(&Key::from("b/close")));
    assert_eq!(
        s.request(&Key::from("b/pane"), true),
        None,
        "a pane is not a control"
    );
}

#[test]
fn a_weight_without_a_face_falls_back_to_regular_and_is_never_dropped() {
    // The test fonts carry no bold face of Noto Sans: weight 700 cannot be shaped as asked.
    let bold = TextStyle {
        weight: 700.,
        ..style(13.)
    };
    use nk_text::TextBackend;
    assert!(
        backend().layout("Title", &bold, 200.).is_err(),
        "the control needs no bold face"
    );
    let view = Node::row(
        "head",
        vec![
            Node::text("title", "Title", bold.clone()).lines(1).grow(),
            Node::text("label", "Month", bold),
        ],
    );
    let s = laid(&view, (300., 100.), 1.);
    for k in ["title", "label"] {
        let r = rect(&s, k);
        assert!(r[2] > 0. && r[3] > 10., "{k}: {r:?}");
    }
}

#[test]
fn a_semantic_id_stays_with_its_node_when_the_view_changes_around_it() {
    // A reader holds ids between updates, and nk-a11y refuses an id that comes back as
    // another role: a rebuild that drops a card before another must not renumber it.
    let list = |keys: &[&str]| {
        Node::column(
            "list",
            keys.iter()
                .map(|k| card(k, "Body", Align::FirstLine))
                .collect(),
        )
        .gap(Space::S2)
    };
    let mut s = laid(&list(&["a", "b"]), (360., 600.), 1.);
    let root = || nk_a11y::Node::new(1, nk_a11y::Role::Panel, "Centre");
    let first = s.semantics(root(), 100);
    let ids = |s: &ViewState| {
        s.semantic_keys()
            .into_iter()
            .map(|(id, k)| (k, id))
            .collect::<std::collections::HashMap<_, _>>()
    };
    let before = ids(&s);
    s.layout(
        &list(&["b"]),
        (360., 600.),
        1.,
        tokens().with_types(&types()),
        &mut backend(),
        Instant::now(),
    );
    let second = s.semantics(root(), 100);
    let after = ids(&s);
    assert_eq!(after[&Key::from("b/close")], before[&Key::from("b/close")]);
    assert_eq!(after[&Key::from("b/card")], before[&Key::from("b/card")]);
    let mut snapshot = nk_a11y::Snapshot::default();
    snapshot.accept(first).unwrap();
    snapshot.accept(second).expect("no id changes role");
}

#[test]
fn a_cascade_flings_the_shown_cards_top_to_bottom_and_reports_once_when_the_last_is_gone() {
    let t = tokens();
    let mut text = backend();
    let mut s = ViewState::new(0);
    let t0 = Instant::now();
    s.layout(
        &swipe_list(&["a", "b", "c"]),
        (360., 800.),
        1.,
        t.with_types(&types()),
        &mut text,
        t0,
    );
    let at_rest: Vec<_> = ["a", "b", "c"]
        .iter()
        .map(|k| rect(&s, &format!("{k}/pane")))
        .collect();
    let stagger = Duration::from_millis(45);
    // Named bottom first: the cascade still starts at the top.
    let keys: Vec<Key> = ["c/card", "b/card", "a/card"]
        .iter()
        .map(|k| Key::from(*k))
        .collect();
    assert_eq!(s.cascade(&keys, stagger, "clear-all", t0), None);
    assert!(s.animating());
    let t1 = t0 + stagger / 2;
    let first = s.tick(t.with_types(&types()), &mut text, t1);
    assert!(first.activated.is_empty());
    assert!(
        rect(&s, "a/pane")[0] > at_rest[0][0],
        "the top one has left"
    );
    assert_eq!(rect(&s, "b/pane"), at_rest[1], "the next waits its turn");
    assert_eq!(rect(&s, "c/pane"), at_rest[2]);
    let t2 = t0 + t.motion.base;
    assert!(
        s.tick(t.with_types(&types()), &mut text, t2)
            .activated
            .is_empty(),
        "only the last reports"
    );
    assert_eq!(placed(&s, "a/pane").alpha, 0., "and the first stays gone");
    let end = s.tick(
        t.with_types(&types()),
        &mut text,
        t0 + stagger * 2 + t.motion.base,
    );
    assert_eq!(
        end.activated,
        vec![Activated {
            key: Key::from("c/card"),
            action: "clear-all".into(),
            value: None,
        }]
    );
    for k in ["a", "b", "c"] {
        assert_eq!(placed(&s, &format!("{k}/pane")).alpha, 0., "{k}");
    }
    assert!(!end.animating);
}

#[test]
fn a_cascade_with_nothing_shown_or_reduced_motion_reports_at_once() {
    let t = tokens();
    let mut text = backend();
    let t0 = Instant::now();
    let stagger = Duration::from_millis(45);
    let mut s = ViewState::new(0);
    s.layout(
        &swipe_list(&["a"]),
        (360., 800.),
        1.,
        t.with_types(&types()),
        &mut text,
        t0,
    );
    let gone = s.cascade(&[Key::from("nowhere")], stagger, "clear-all", t0);
    assert_eq!(gone.map(|a| a.action), Some("clear-all".into()));
    s.set_reduced_motion(true);
    let at_once = s.cascade(&[Key::from("a/card")], stagger, "clear-all", t0);
    assert_eq!(
        at_once,
        Some(Activated {
            key: Key::from("a/card"),
            action: "clear-all".into(),
            value: None,
        })
    );
    assert!(!s.animating());
    assert_eq!(placed(&s, "a/pane").alpha, 0.);
}

#[test]
fn a_reserved_text_is_as_tall_as_its_lines_however_few_it_fills() {
    let body = |id: &str, words: &str| {
        Node::text(format!("{id}/body"), words, style(12.))
            .lines(2)
            .reserve(2)
    };
    let s = laid(
        &Node::column(
            "list",
            vec![
                body("short", "One line"),
                body("long", LONG),
                Node::text("plain/body", "One line", style(12.)).lines(2),
            ],
        ),
        (360., 800.),
        1.,
    );
    let (short, long, plain) = (
        rect(&s, "short/body"),
        rect(&s, "long/body"),
        rect(&s, "plain/body"),
    );
    assert_eq!(short[3], long[3], "one height whatever the text");
    assert!(
        short[3] >= plain[3] * 2. - 1.,
        "two lines: {} vs {}",
        short[3],
        plain[3]
    );
}

#[test]
fn a_text_hidden_with_its_pane_hides_on_hover_and_focus_and_keeps_its_room() {
    let row = |id: &str| {
        let pane = format!("{id}/pane");
        Node::pane(
            pane.clone(),
            Corner::Token(Radius::Xl),
            Node::control(
                format!("{id}/card"),
                "Open",
                "open",
                Node::overlay(
                    format!("{id}/slot"),
                    Node::text(format!("{id}/age"), "12m", style(11.)).hidden_with(pane.clone()),
                )
                .layer(
                    Align::Center,
                    Align::Center,
                    Padding::default(),
                    Node::control(
                        format!("{id}/more"),
                        "Show more",
                        "more",
                        Node::icon(format!("{id}/chevron"), "nd-pan-down", 13.),
                    )
                    .revealed_with(pane),
                ),
            )
            .wash(Wash::None),
        )
    };
    let mut s = laid(&Node::column("list", vec![row("n")]), (360., 400.), 1.);
    let index = |s: &ViewState, k: &str| {
        s.placed()
            .iter()
            .position(|p| p.key == Key::from(k))
            .unwrap()
    };
    let (age, more) = (index(&s, "n/age"), index(&s, "n/more"));
    let room = rect(&s, "n/age");
    assert!(
        s.shown(age) && !s.shown(more),
        "at rest: the age, not the chevron"
    );
    let r = rect(&s, "n/pane");
    assert!(
        s.pointer_motion(r[0] + 2., r[1] + 2.),
        "the swap is a change to draw"
    );
    assert!(
        !s.shown(age) && s.shown(more),
        "hovered: the chevron in its place"
    );
    assert_eq!(rect(&s, "n/age"), room, "and the age keeps its room");
    s.pointer_leave();
    assert!(s.shown(age));
    s.key(KeyInput::Tab);
    assert!(!s.shown(age), "focus inside hides it too");
}

#[test]
fn a_controls_description_reaches_its_reader() {
    let view = Node::column(
        "list",
        vec![
            Node::control(
                "a",
                "Summary",
                "open",
                Node::text("a/t", "Summary", style(13.)),
            )
            .description("2 min, the body"),
        ],
    );
    let mut s = laid(&view, (360., 600.), 1.);
    let tree = s.semantics(nk_a11y::Node::new(1, nk_a11y::Role::Panel, "Centre"), 100);
    let button = tree
        .nodes
        .values()
        .find(|n| n.role == nk_a11y::Role::Button)
        .unwrap();
    assert_eq!(
        (button.name.as_str(), button.description.as_str()),
        ("Summary", "2 min, the body")
    );
    // A flung card stays out of a second cascade.
    let t = tokens();
    let mut text = backend();
    let mut s = ViewState::new(0);
    let t0 = Instant::now();
    s.layout(
        &swipe_list(&["a"]),
        (360., 800.),
        1.,
        t.with_types(&types()),
        &mut text,
        t0,
    );
    let keys = [Key::from("a/card")];
    let stagger = Duration::from_millis(45);
    assert_eq!(s.cascade(&keys, stagger, "clear", t0), None);
    s.tick(t.with_types(&types()), &mut text, t0 + t.motion.base);
    assert_eq!(
        s.cascade(&keys, stagger, "again", t0 + t.motion.base)
            .map(|a| a.action),
        Some("again".into()),
        "nothing left to fling: it reports at once"
    );
    assert!(!s.animating());
}

/// A pane holding a 0–100 slider, 220 wide with a 16 px inset, at `value`.
fn slider_view(value: f64) -> Node {
    Node::pane(
        "p",
        Corner::Token(Radius::Lg),
        Node::column(
            "c",
            vec![
                Node::slider(
                    "vol",
                    "Volume",
                    "volume",
                    Slider::new(0., 100., 1., value).unit(" %"),
                ),
                Node::control("b", "Mute", "mute", Node::text("b/t", "Mute", style(12.))),
            ],
        )
        .padding(Padding::all(Space::S4)),
    )
}
/// The x where a 0–100 slider's thumb centre stands at `value`.
fn slider_x(s: &ViewState, value: f64) -> f64 {
    let r = rect(s, "vol");
    r[0] + 9. + value / 100. * (r[2] - 18.)
}

#[test]
fn a_slider_takes_the_value_under_the_pointer_and_holds_it_until_release() {
    let t = tokens();
    let mut s = laid(&slider_view(20.), (360., 400.), 1.);
    let r = rect(&s, "vol");
    assert_eq!(r[3], 18., "as tall as its thumb");
    let y = r[1] + r[3] / 2.;
    let vol = Key::from("vol");
    s.pointer_motion(slider_x(&s, 60.), y);
    let a = s
        .button(true, Instant::now())
        .expect("the press changes it");
    assert_eq!((a.key.0.as_str(), a.action.as_str()), ("vol", "volume"));
    assert_eq!(s.value(&vol), Some(60.));
    // Dragged, each change is reported; past the end it stops at the end.
    assert!(s.pointer_motion(slider_x(&s, 75.), y + 40.));
    assert_eq!(s.slid().map(|a| a.key), Some(vol.clone()));
    assert_eq!(s.value(&vol), Some(75.));
    assert!(s.slid().is_none(), "asked once");
    s.pointer_motion(r[0] + r[2] + 200., y);
    assert_eq!(s.value(&vol), Some(100.));
    // A rebuild with the model's older value does not move what the pointer holds.
    s.layout(
        &slider_view(20.),
        (360., 400.),
        1.,
        t.with_types(&types()),
        &mut backend(),
        Instant::now(),
    );
    assert_eq!(s.value(&vol), Some(100.));
    // Released, it reports once more, and the view's value counts again.
    let a = s
        .button(false, Instant::now())
        .expect("the release reports");
    assert_eq!(a.key, vol);
    assert_eq!(
        s.value(&vol),
        Some(100.),
        "where it was let go, until the rebuild"
    );
    s.layout(
        &slider_view(100.),
        (360., 400.),
        1.,
        t.with_types(&types()),
        &mut backend(),
        Instant::now(),
    );
    assert_eq!(s.value(&vol), Some(100.));
    s.pointer_motion(slider_x(&s, 10.), y);
    assert!(s.slid().is_none(), "no longer held");
    assert_eq!(s.value(&vol), Some(100.));
}

#[test]
fn a_focused_slider_steps_with_the_keys_and_stops_at_its_ends() {
    // Each key is reported from the view's value, the model's, which the surface writes back
    // before the next key, as ccdetail does today.
    let vol = Key::from("vol");
    let key = |v: f64, k| {
        let mut s = laid(&slider_view(v), (360., 400.), 1.);
        s.key(KeyInput::Tab);
        assert_eq!(s.focus(), Some(&vol));
        let a = s.key(k)?;
        assert_eq!((&a.key, a.action.as_str()), (&vol, "volume"));
        s.value(&vol)
    };
    for (k, to) in [
        (KeyInput::Right, 51.),
        (KeyInput::Up, 51.),
        (KeyInput::Left, 49.),
        (KeyInput::PageUp, 60.),
        (KeyInput::PageDown, 40.),
        (KeyInput::LineStart, 0.),
        (KeyInput::LineEnd, 100.),
    ] {
        assert_eq!(key(50., k), Some(to), "{k:?}");
    }
    // The value a key set holds until the surface rebuilds, so the next key steps from it.
    let mut s = laid(&slider_view(50.), (360., 400.), 1.);
    s.key(KeyInput::Tab);
    s.key(KeyInput::Right);
    s.key(KeyInput::Right);
    assert_eq!(s.value(&vol), Some(52.));
    assert_eq!(key(0., KeyInput::Left), None, "at its start");
    assert_eq!(key(100., KeyInput::LineEnd), None, "at its end");
    // With the button focused, the arrows leave the slider alone.
    let mut s = laid(&slider_view(50.), (360., 400.), 1.);
    s.key(KeyInput::Tab);
    s.key(KeyInput::Tab);
    assert_eq!(s.focus(), Some(&Key::from("b")));
    assert!(s.key(KeyInput::Right).is_none());
}

#[test]
fn a_reader_hears_a_slider_and_sets_its_value() {
    let mut s = laid(&slider_view(40.), (360., 400.), 1.);
    let tree = s.semantics(nk_a11y::Node::new(1, nk_a11y::Role::Panel, "root"), 10);
    let n = tree.nodes.values().find(|n| n.name == "Volume").unwrap();
    assert_eq!(n.role, nk_a11y::Role::Slider);
    let v = n.value.as_ref().unwrap();
    assert_eq!((v.min, v.max, v.current, v.step), (0., 100., 40., 1.));
    assert_eq!(v.text, "40 %");
    assert!(n.actions.contains(&nk_a11y::Action::SetValue));
    let vol = Key::from("vol");
    assert_eq!(s.semantic_keys().get(&n.id), Some(&vol));
    assert_eq!(
        s.request_value(&vol, 62.4).map(|a| a.key),
        Some(vol.clone())
    );
    assert_eq!(s.value(&vol), Some(62.), "on a step");
    let s0 = laid(&slider_view(40.), (360., 400.), 1.);
    let mut s = s0;
    assert!(s.request_value(&vol, 40.).is_none(), "its value already");
}

#[test]
fn a_sliders_hover_lights_its_thumb_not_its_track() {
    let t = tokens();
    let mut s = laid(&slider_view(50.), (360., 400.), 1.);
    let r = rect(&s, "vol");
    s.pointer_motion(r[0] + 2., r[1] + r[3] / 2.);
    assert_eq!(
        s.hover(),
        Some(&Key::from("vol")),
        "the whole track takes the pointer"
    );
    let frame = s.frame(&t, Instant::now());
    let lit: Vec<_> = frame.states.iter().filter(|st| st.wash[3] > 0.).collect();
    assert_eq!(lit.len(), 1);
    let b = lit[0].bounds;
    let centre = slider_x(&s, 50.);
    assert_eq!((b.width, b.height), (18., 18.));
    assert!((b.x + 9. - centre).abs() < 1e-9, "{b:?}");
    assert_eq!(lit[0].radius, 9.);
}

fn field_view(shown: &str, caret: usize, anchor: usize, secret: bool) -> Node {
    Node::pane(
        "p",
        Corner::Token(Radius::Lg),
        Node::column(
            "c",
            vec![
                Node::field(
                    "pw",
                    "Password",
                    "join",
                    EntryState {
                        shown: shown.into(),
                        caret,
                        anchor,
                        secret,
                    },
                    style(13.),
                ),
                Node::control("b", "Join", "join", Node::text("b/t", "Join", style(12.))),
            ],
        )
        .padding(Padding::all(Space::S4)),
    )
}

#[test]
fn a_press_on_a_field_types_into_it_and_activates_nothing() {
    let mut s = laid(&field_view("ab", 2, 2, false), (360., 400.), 1.);
    let r = rect(&s, "pw");
    s.pointer_motion(r[0] + 4., r[1] + r[3] / 2.);
    assert!(s.button(true, Instant::now()).is_none());
    assert!(
        s.button(false, Instant::now()).is_none(),
        "a release activates nothing"
    );
    let pw = Key::from("pw");
    assert_eq!(s.editing(), Some(&pw));
    // Enter is its action.
    let a = s.key(KeyInput::Activate).expect("Enter");
    assert_eq!((a.key, a.action.as_str()), (pw.clone(), "join"));
    // A press elsewhere ends the typing.
    let b = rect(&s, "b");
    s.pointer_motion(b[0] + 2., b[1] + b[3] / 2.);
    s.button(true, Instant::now());
    assert!(s.editing().is_none());
}

#[test]
fn a_fields_caret_stands_after_the_text_it_follows() {
    let mut s = laid(&field_view("abc", 0, 0, false), (360., 400.), 1.);
    let pw = Key::from("pw");
    let at0 = s.caret(&pw).expect("a caret");
    let text = rect(&s, "pw/text");
    assert!((at0[0] - text[0]).abs() < 0.5, "{at0:?} {text:?}");
    assert_eq!(at0[2], 1.);
    s = laid(&field_view("abc", 3, 3, false), (360., 400.), 1.);
    let at3 = s.caret(&pw).unwrap();
    assert!(at3[0] > at0[0] + 10., "{at0:?} {at3:?}");
    assert!(s.selection(&pw).is_empty());
    s = laid(&field_view("abc", 3, 1, false), (360., 400.), 1.);
    let sel = s.selection(&pw);
    assert_eq!(sel.len(), 1);
    assert!(sel[0][0] > at0[0] && (sel[0][0] + sel[0][2] - at3[0]).abs() < 0.5);
}

#[test]
fn a_reader_hears_a_secret_field_as_a_password_with_no_text() {
    let mut s = laid(&field_view("●●●", 9, 9, true), (360., 400.), 1.);
    let tree = s.semantics(nk_a11y::Node::new(1, nk_a11y::Role::Panel, "root"), 10);
    let n = tree.nodes.values().find(|n| n.name == "Password").unwrap();
    assert_eq!(n.role, nk_a11y::Role::Password);
    let t = n.text.as_ref().unwrap();
    assert_eq!((t.text.as_str(), t.caret), ("", 0));
    assert!(n.actions.contains(&nk_a11y::Action::SetText));
    let mut s = laid(&field_view("me", 2, 0, false), (360., 400.), 1.);
    let tree = s.semantics(nk_a11y::Node::new(1, nk_a11y::Role::Panel, "root"), 10);
    let n = tree.nodes.values().find(|n| n.name == "Password").unwrap();
    assert_eq!(n.role, nk_a11y::Role::TextInput);
    let t = n.text.as_ref().unwrap();
    assert_eq!((t.text.as_str(), t.caret, t.anchor), ("me", 2, 0));
}

/// The CC's grid: four cells of 76 across, 20 apart (VIEW.md §12.4).
fn grid_view(cells: Vec<Cell>) -> Node {
    Node::grid("g", 4, 76., 20., cells)
}
fn tile(key: &str, at: (usize, usize), span: (usize, usize), child: Node) -> Cell {
    Cell {
        at,
        span,
        child: Node::pane(key, Corner::Pill, child),
    }
}

#[test]
fn a_grid_places_each_tile_on_its_cells_and_is_as_tall_as_the_rows_they_reach() {
    let s = laid(
        &grid_view(vec![
            tile("a", (0, 0), (2, 1), Node::spacer("a/s")),
            tile("b", (2, 0), (1, 1), Node::spacer("b/s")),
            tile("c", (0, 1), (4, 1), Node::spacer("c/s")),
            tile("d", (3, 2), (1, 1), Node::spacer("d/s")),
        ]),
        (400., 600.),
        1.,
    );
    assert_eq!(rect(&s, "a"), [0., 0., 172., 76.]);
    assert_eq!(rect(&s, "b"), [192., 0., 76., 76.]);
    assert_eq!(rect(&s, "c"), [0., 96., 364., 76.]);
    assert_eq!(rect(&s, "d"), [288., 192., 76., 76.]);
    // What a tile holds fills its cells.
    assert_eq!(rect(&s, "c/s"), [0., 96., 364., 76.]);
    let mut column = laid(
        &Node::column(
            "col",
            vec![
                grid_view(vec![tile("a", (0, 0), (1, 2), Node::spacer("a/s"))]),
                Node::spacer("after"),
            ],
        ),
        (400., 600.),
        1.,
    );
    assert_eq!(rect(&column, "g")[3], 172., "two rows and the gap between");
    column.pointer_leave();
}

fn on_view(on: bool, surface: bool) -> Node {
    let t = Node::control("t", "Focus", "focus", Node::icon("t/i", "nd-focus", 28.)).on(on);
    let t = if surface { t.surface() } else { t };
    grid_view(vec![tile("p", (0, 0), (1, 1), t)])
}

#[test]
fn an_on_control_is_white_under_the_hover_and_the_press() {
    let t = tokens();
    let mut s = laid(&on_view(true, false), (400., 400.), 1.);
    s.pointer_motion(38., 38.);
    s.button(true, Instant::now());
    let white = |s: &mut ViewState| {
        s.frame(&t, Instant::now())
            .states
            .iter()
            .find(|r| r.bounds.width == 76.)
            .map(|r| r.wash)
    };
    assert_eq!(white(&mut s), Some([1., 1., 1., 1.]));
    // Off, the same press shows the press wash.
    let mut s = laid(&on_view(false, false), (400., 400.), 1.);
    s.pointer_motion(38., 38.);
    s.button(true, Instant::now());
    assert_eq!(white(&mut s).map(|w| w[3]), Some(t.washes.press[3]));
}

#[test]
fn a_well_rests_in_the_surface_wash_and_its_hover_lies_over_it() {
    let t = tokens();
    let mut s = laid(&on_view(false, true), (400., 400.), 1.);
    let alpha = |s: &mut ViewState| {
        s.frame(&t, Instant::now())
            .states
            .iter()
            .find(|r| r.bounds.width == 76.)
            .map(|r| r.wash[3])
            .unwrap()
    };
    let well = f64::from(t.look.surface.components[3]);
    assert!((well - 0.08).abs() < 0.005);
    assert!((alpha(&mut s) - well).abs() < 1e-6, "at rest, the well");
    s.pointer_motion(38., 38.);
    let hover = t.washes.hover[3];
    let expected = hover + well * (1. - hover);
    assert!((alpha(&mut s) - expected).abs() < 1e-6, "the hover over it");
    // On, it is white whatever lies under it.
    let mut s = laid(&on_view(true, true), (400., 400.), 1.);
    assert_eq!(alpha(&mut s), 1.);
}

#[test]
fn a_keys_only_control_lets_the_pointer_through_and_keeps_its_tab_stop() {
    let base = Node::control("t", "Bluetooth", "toggle", Node::spacer("t/s"));
    let detail =
        Node::control("d", "Bluetooth · Details", "detail", Node::spacer("d/s")).keys_only();
    let view = grid_view(vec![tile(
        "p",
        (0, 0),
        (1, 1),
        Node::overlay("o", base).layer(Align::Stretch, Align::Stretch, Padding::default(), detail),
    )]);
    let mut s = laid(&view, (400., 400.), 1.);
    s.pointer_motion(38., 38.);
    assert_eq!(
        s.hover(),
        Some(&Key::from("t")),
        "the pointer reaches the toggle"
    );
    s.key(KeyInput::Tab);
    assert_eq!(s.focus(), Some(&Key::from("t")));
    s.key(KeyInput::Tab);
    assert_eq!(
        s.focus(),
        Some(&Key::from("d")),
        "the keys reach the detail"
    );
    let a = s.key(KeyInput::Activate).unwrap();
    assert_eq!(a.action, "detail");
}

#[test]
fn a_tile_slider_takes_the_value_up_its_height_and_its_hover_is_the_tile() {
    let t = tokens();
    let view = grid_view(vec![tile(
        "p",
        (0, 0),
        (1, 2),
        Node::slider(
            "v",
            "Volume",
            "volume",
            Slider::new(0., 100., 5., 40.).fill(),
        ),
    )]);
    let mut s = laid(&view, (400., 400.), 1.);
    let r = rect(&s, "v");
    assert_eq!(r, [0., 0., 76., 172.], "the whole tile");
    s.pointer_motion(38., r[1] + r[3] * 0.25);
    let a = s.button(true, Instant::now()).expect("the press sets it");
    assert_eq!(a.action, "volume");
    assert_eq!(
        s.value(&Key::from("v")),
        Some(75.),
        "a quarter down is three quarters up"
    );
    let frame = s.frame(&t, Instant::now());
    let lit: Vec<_> = frame.states.iter().filter(|st| st.wash[3] > 0.).collect();
    assert_eq!(lit.len(), 1);
    assert_eq!((lit[0].bounds.width, lit[0].bounds.height), (76., 172.));
    s.pointer_motion(38., r[1] + r[3] + 50.);
    assert_eq!(s.value(&Key::from("v")), Some(0.), "past the bottom");
    // Up steps it on, as the row slider's keys do.
    s.button(false, Instant::now());
    let a = s.key(KeyInput::Up).unwrap();
    assert_eq!(a.action, "volume");
    assert_eq!(s.value(&Key::from("v")), Some(5.));
}

/// A row that ends with a switch, as the CC's detail pages build one (VIEW.md §12.6).
fn switch_row(on: bool, enabled: bool) -> Node {
    Node::control("row", "Wi-Fi", "toggle", Node::switch("sw", on))
        .role(Role::Toggle)
        .marked(on)
        .enabled(enabled)
}
fn switch_progress(s: &ViewState) -> f64 {
    let p = placed(s, "sw");
    match &p.what {
        What::Drawing(part) if matches!(part.as_ref(), Part::Switch(_)) => p.progress.unwrap(),
        w => panic!("not a switch: {w:?}"),
    }
}

#[test]
fn a_switch_is_the_tokens_size_and_its_row_is_what_is_pressed() {
    let view = Node::row(
        "line",
        vec![
            Node::text("t", "Wi-Fi", style(13.)),
            Node::switch("sw", true),
        ],
    )
    .align(Align::Center);
    let s = laid(&view, (300., 40.), 1.);
    let r = rect(&s, "sw");
    assert_eq!((r[2], r[3]), (44., 24.));
    let s = laid(&switch_row(true, true), (44., 24.), 1.);
    let row = s
        .placed()
        .iter()
        .position(|p| p.key == Key::from("row"))
        .unwrap();
    assert_eq!(placed(&s, "sw").control, Some(row), "the row holds it");
    assert!(matches!(
        placed(&s, "sw").what,
        What::Drawing(ref part) if matches!(part.as_ref(),Part::Switch(Switch {on:true}))
    ));
    assert_eq!(switch_progress(&s), 1., "seen first, it is at its state");
    assert!(!s.animating());
}

#[test]
fn a_switch_slides_the_same_both_ways_from_where_it_is() {
    let t = tokens();
    let mut text = backend();
    let mut s = ViewState::new(0);
    let t0 = Instant::now();
    s.layout(
        &switch_row(false, true),
        (44., 24.),
        1.,
        t.with_types(&types()),
        &mut text,
        t0,
    );
    s.layout(
        &switch_row(true, true),
        (44., 24.),
        1.,
        t.with_types(&types()),
        &mut text,
        t0,
    );
    assert!(s.animating());
    s.tick(t.with_types(&types()), &mut text, t0 + t.motion.base / 2);
    let mid = switch_progress(&s);
    assert!(mid > 0. && mid < 1., "{mid}");
    s.layout(
        &switch_row(false, true),
        (44., 24.),
        1.,
        t.with_types(&types()),
        &mut text,
        t0 + t.motion.base / 2,
    );
    assert_eq!(switch_progress(&s), mid, "no jump");
    let t1 = t0 + t.motion.base / 2;
    assert!(
        !s.tick(t.with_types(&types()), &mut text, t1 + t.motion.base)
            .animating,
        "base, not slow"
    );
    assert_eq!(switch_progress(&s), 0.);
    s.layout(
        &switch_row(true, true),
        (44., 24.),
        1.,
        t.with_types(&types()),
        &mut text,
        t1 + t.motion.base,
    );
    assert!(
        !s.tick(t.with_types(&types()), &mut text, t1 + t.motion.base * 2)
            .animating,
        "opening takes base too"
    );
    assert_eq!(switch_progress(&s), 1.);
    let mut s = ViewState::new(0);
    s.set_reduced_motion(true);
    s.layout(
        &switch_row(false, true),
        (44., 24.),
        1.,
        t.with_types(&types()),
        &mut text,
        t0,
    );
    s.layout(
        &switch_row(true, true),
        (44., 24.),
        1.,
        t.with_types(&types()),
        &mut text,
        t0,
    );
    assert!(!s.animating());
    assert_eq!(switch_progress(&s), 1.);
}

#[test]
fn a_switch_is_painted_with_the_native_switch_colours_and_fades_when_disabled() {
    let t = tokens();
    let mut none = |_: &str, _: f64| None;
    // The canvas's BGRA at (x, y) of the switch row painted alone.
    let mut pixel = |on: bool, enabled: bool, x: usize, y: usize| {
        let s = laid(&switch_row(on, enabled), (44., 24.), 1.);
        let mut c = nk_render::Canvas::new(44, 24, 1.);
        s.paint(&mut c, t.with_types(&types()), &mut none, None)
            .unwrap();
        let px = c.finish();
        let i = (y * 44 + x) * 4;
        [px[i], px[i + 1], px[i + 2], px[i + 3]]
    };
    // Off: the thumb at the left, white; the right of the track the faint surface.
    let thumb = pixel(false, true, 12, 12);
    assert!(
        thumb[0] > 240 && thumb[2] > 240 && thumb[3] > 240,
        "{thumb:?}"
    );
    assert!(
        pixel(false, true, 32, 12)[3] < 60,
        "the track at rest is faint"
    );
    // On: the thumb at the right; where it was, the accent.
    let track = pixel(true, true, 12, 12);
    assert!(
        track[2] < 20 && track[0] > 240 && track[3] > 240,
        "{track:?}"
    );
    let thumb = pixel(true, true, 32, 12);
    assert!(thumb[0] > 240 && thumb[3] > 240, "{thumb:?}");
    // Stretched taller by its stack, it is drawn at its own size, centred.
    let s = laid(
        &Node::row("line", vec![switch_row(false, true)]),
        (44., 40.),
        1.,
    );
    assert_eq!(rect(&s, "sw")[3], 40.);
    let mut c = nk_render::Canvas::new(44, 40, 1.);
    s.paint(
        &mut c,
        t.with_types(&types()),
        &mut |_: &str, _: f64| None,
        None,
    )
    .unwrap();
    let px = c.finish();
    assert_eq!(px[(2 * 44 + 22) * 4 + 3], 0, "nothing above the track");
    assert!(px[(20 * 44 + 12) * 4] > 240, "the thumb in the middle");
    // Disabled: the same, at the disabled opacity.
    let faded = pixel(true, false, 12, 12)[3] as f64;
    assert!((faded / 255. - 0.45).abs() < 0.03, "{faded}");
}

#[test]
fn the_switch_tokens_are_read_from_their_export_with_nothing_defaulted() {
    let set = json!({"tokens": {"--nidara-border": "#ffffff", "--nidara-surface": "#000000",
        "--nidara-accent": "#0088ff", "--nidara-thumb": "#ffffff"}});
    let sw = switch_from(&switch(), &set).unwrap();
    assert_eq!((sw.width, sw.height, sw.thumb_margin), (44., 24., 3.));
    assert!(
        (sw.checked_border_color.components[3] - 0.1).abs() < 0.01,
        "an rgba() written out"
    );
    for k in [
        "width",
        "thumbColor",
        "disabledOpacity",
        "checkedBorderColor",
    ] {
        let mut c = switch();
        c.as_object_mut().unwrap().remove(k);
        assert!(switch_from(&c, &set).is_err(), "{k} missing");
    }
    let mut c = switch();
    c["thumbMargin"] = json!(12);
    assert!(switch_from(&c, &set).is_err(), "no room for the thumb");
}

pub(crate) fn frame_style() -> crate::WindowChromeStyle {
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

#[test]
fn a_badge_is_a_pill_around_its_text_that_readers_hear_and_tab_passes_by() {
    let view = Node::column(
        "col",
        vec![
            Node::badge("b", "Sandboxed", style(12.)),
            crate::Badge::new("i", "Custom icon", style(12.))
                .icon("nd-network-vpn")
                .into(),
            Node::button("after", "After", "after", style(14.)),
        ],
    );
    let mut s = laid(&view, (300., 200.), 1.);
    let (b, t) = (rect(&s, "b"), rect(&s, "b/text"));
    // Its padding and border around its text (toolkit/tokens/badge.json: 10 and 3, border 1),
    // the text centred across whatever room its stack gives it.
    assert_eq!(b[3], t[3] + 8.);
    assert!(((t[0] - b[0]) - (b[0] + b[2] - t[0] - t[2])).abs() <= 1.);
    // The glyph leads, the token's gap before the text.
    let (g, it) = (rect(&s, "i/icon"), rect(&s, "i/text"));
    assert_eq!(g[2], 14.);
    assert_eq!(it[0] - (g[0] + g[2]), 6.);
    // Never glass, never a stop: Tab goes from nothing straight to the button.
    let f = s.frame(&tokens(), Instant::now());
    assert!(f.panes.is_empty());
    s.key(KeyInput::Tab);
    assert_eq!(s.focus(), Some(&Key::from("after")));
    // A reader hears each badge's text as a label of its own.
    let tree = s.semantics(nk_a11y::Node::new(1, nk_a11y::Role::Window, "x"), 2);
    for text in ["Sandboxed", "Custom icon"] {
        assert!(
            tree.nodes
                .values()
                .any(|n| n.name == text && n.role == nk_a11y::Role::Label),
            "{text}"
        );
    }
}

#[test]
fn a_group_is_painted_by_the_view_and_never_declared_as_glass() {
    let view = Node::column(
        "col",
        vec![
            Node::group("g", Node::text("g/t", "In a group", style(14.))),
            Node::pane("p", Corner::Pill, Node::text("p/t", "On glass", style(14.))),
        ],
    );
    let mut s = laid(&view, (300., 200.), 1.);
    let f = s.frame(&tokens(), Instant::now());
    let keys: Vec<&str> = f.panes.iter().map(|p| p.key.0.as_str()).collect();
    assert_eq!(keys, ["p"], "only the pane is glass");
    assert!(matches!(placed(&s, "g").what, What::Group));
    let (g, t) = (rect(&s, "g"), rect(&s, "g/t"));
    assert!(t[1] >= g[1] && t[1] + t[3] <= g[1] + g[3]);
}

#[test]
fn a_card_that_is_one_button_takes_the_groups_corner_for_its_states() {
    let card = |key: &str| {
        crate::Button::with_child(
            key,
            "Disk",
            "pick",
            Node::text(format!("{key}/t"), "Disk", style(14.)),
        )
    };
    let view = Node::column(
        "col",
        vec![
            crate::Group::new("g", card("in")).into(),
            card("out").into(),
        ],
    );
    let s = laid(&view, (300., 200.), 1.);
    let corner = |key: &str| placed(&s, key).part().unwrap().component().corner();
    // Hover, press and the focus ring are drawn from the control's corner: inside a group
    // it is the card's own, so the state follows the card's edge, never a pill in it.
    assert_eq!(corner("in"), crate::Group::CORNER);
    assert_eq!(corner("out"), Corner::Pill);
    let (g, b) = (rect(&s, "g"), rect(&s, "in"));
    let radii = &tokens().radii;
    assert_eq!(
        corner("in").of(b[2], b[3], radii),
        crate::Group::CORNER.of(g[2], g[3], radii),
        "the button fills the card, so both curves are the same"
    );
}

#[test]
fn a_filling_scroll_lets_a_short_page_centre_and_a_long_one_scroll() {
    let page = |key: &str, lines: usize| -> Node {
        crate::Column::new(
            format!("{key}/page"),
            (0..lines)
                .map(|i| Node::text(format!("{key}/{i}"), "Line", style(14.)).height(40.))
                .collect(),
        )
        .justify(crate::Justify::Center)
        .into()
    };
    let scroll = |key: &str, lines: usize, fill: bool| -> Node {
        let s = crate::Scroll::new(key, page(key, lines));
        (if fill { s.fill() } else { s }).grow().into()
    };
    let view = Node::row(
        "row",
        vec![
            scroll("short", 2, true),
            scroll("plain", 2, false),
            scroll("long", 20, true),
        ],
    );
    let s = laid(&view, (600., 400.), 1.);
    // Filled, the page is the region's height and its two lines sit in its middle.
    assert_eq!(rect(&s, "short/page")[3], 400.);
    assert_eq!(rect(&s, "short/0")[1], 160.);
    // Without it the page keeps its own height, its lines at the top.
    assert_eq!(rect(&s, "plain/page")[3], 80.);
    assert_eq!(rect(&s, "plain/0")[1], 0.);
    // Taller than the region, the page keeps its height and still scrolls from the top.
    assert_eq!(rect(&s, "long/page")[3], 800.);
    assert_eq!(rect(&s, "long/0")[1], 0.);
}

#[test]
fn a_chosen_card_is_painted_by_the_kit_with_a_border_and_fill_of_the_accent() {
    let card = |key: &str, chosen: bool| -> Node {
        crate::Group::new(
            format!("{key}/card"),
            crate::Button::with_child(
                key,
                "Disk",
                "pick",
                Node::text(format!("{key}/t"), "Disk", style(14.)).padding(Padding::all(Space::S5)),
            )
            .role(Role::Radio)
            .marked(chosen),
        )
        .into()
    };
    let view = Node::row("r", vec![card("a", true), card("b", false)])
        .gap(Space::S4)
        .padding(Padding::all(Space::S2));
    let (s, img) = painted(&view, 400, 120);
    let (a, b) = (rect(&s, "a"), rect(&s, "b"));
    let px = |at| bgra(&img, 400, at);
    let accent = |p: [u8; 4]| p[0] > 200 && p[2] < 80 && p[3] > 200;
    let edge = |r: Rect| (r[0] + 0.75, r[1] + r[3] / 2.);
    let inside = |r: Rect| (r[0] + 6., r[1] + r[3] - 6.);
    assert!(
        accent(px(edge(a))),
        "the chosen card's border: {:?}",
        px(edge(a))
    );
    assert!(
        !accent(px(edge(b))),
        "the other card has none: {:?}",
        px(edge(b))
    );
    assert_ne!(
        px(inside(a)),
        px(inside(b)),
        "the chosen card is tinted with the accent"
    );
    let mut s2 = laid(&view, (400., 120.), 1.);
    assert!(
        s2.frame(&tokens(), Instant::now()).states.is_empty(),
        "a card is not glass: nothing for Hyalo"
    );
}

#[test]
fn the_window_frame_floats_the_sidebar_and_lets_the_content_reach_the_edges() {
    let f = frame_style();
    let open = |shown: f64, narrow: bool| {
        let view = f.view(
            (1100., 700.),
            shown,
            narrow,
            Node::column("s", vec![]),
            Node::text("c", "Content", style(14.)),
        );
        laid(&view, (1100., 700.), 1.)
    };
    let s = open(1., false);
    assert_eq!(
        rect(&s, "frame/side"),
        [8., 8., 234., 684.],
        "inset on every side"
    );
    assert_eq!(
        rect(&s, "frame/content"),
        [250., 0., 850., 700.],
        "to the window's top, right and bottom edges"
    );
    assert_eq!(
        rect(&s, "frame/content/top")[3],
        64.,
        "rows start below the band"
    );
    assert_eq!(
        rect(&s, "frame/side/top")[3],
        40.,
        "the sidebar's top keeps the band"
    );
    // Half way out, the sidebar and the page's edge move together.
    let s = open(0.5, false);
    assert_eq!(rect(&s, "frame/side")[0], 8. - 125.);
    assert_eq!(rect(&s, "frame/content")[0], 125.);
    // Closed: no glass, the page from the window's edge.
    let mut s = open(0., false);
    assert!(s.frame(&tokens(), Instant::now()).panes.is_empty());
    assert_eq!(rect(&s, "frame/content")[0], 0.);
    // Narrow: open over the page, which keeps the whole width.
    let s = open(1., true);
    assert_eq!(rect(&s, "frame/side")[0], 8.);
    assert_eq!(rect(&s, "frame/content")[0], 0.);
    // Over the page the band's buttons still start past the sidebar's glass, never over it:
    // the band follows the sidebar's edge (`slid`), not the page's room, which is none.
    let side = rect(&s, "frame/side");
    let b = band(&f, f.slid(1.), Some(nk_wayland::ControlsSide::Right));
    assert!(rect(&b, "band/sidebar/glass")[0] >= side[0] + side[2]);
    assert_eq!(f.header_rect((1100., 700.), 250.), [250., 0., 850., 68.]);
    let graded = f.graded(850., 68., 1.);
    assert_eq!(graded.len(), 3);
    assert_eq!(graded[2].pane.y + graded[2].pane.height, 68.);
}

#[test]
fn graded_blur_skips_bands_smaller_than_a_device_pixel() {
    for scale in [1., 1.25] {
        let panes = crate::frame::graded_panes(&[1., 0.6, 0.], 1., 1., scale);
        assert_eq!(panes.len(), 1);
        assert_eq!(panes[0].pane.y, 0.);
        assert_eq!(panes[0].pane.height, 1. / scale);
        assert_eq!((panes[0].top, panes[0].bottom), (1., 0.6));
    }
}

fn band(
    f: &crate::WindowChromeStyle,
    room: f64,
    side: Option<nk_wayland::ControlsSide>,
) -> ViewState {
    band_of(f, room, side, true)
}

fn band_of(
    f: &crate::WindowChromeStyle,
    room: f64,
    side: Option<nk_wayland::ControlsSide>,
    navigation: bool,
) -> ViewState {
    let controls = side.map(|side| nk_wayland::ControlsLayout {
        side,
        width: 72.,
        height: 24.,
    });
    let v = f.band(
        (1100., 48.),
        room,
        controls,
        crate::HeaderBar {
            title: Node::text("band/title/text", "Title", style(14.)).lines(1),
            navigation,
            sidebar: "Sidebar",
            back: "Back",
            forward: "Forward",
            can_back: true,
            can_forward: false,
        },
    );
    laid(&v, (1100., 48.), 1.)
}

#[test]
fn the_band_places_the_toggle_back_forward_and_title_around_the_users_controls() {
    use nk_wayland::ControlsSide::{Left, Right};
    let f = frame_style();
    let c = |side| nk_wayland::ControlsLayout {
        side,
        width: 72.,
        height: 24.,
    };
    assert_eq!(f.controls_at((1100., 700.), c(Right)), (1018., 12.));
    assert_eq!(f.controls_at((1100., 700.), c(Left)), (10., 12.));
    // Controls on the right: the toggle, back and forward and the title from the page's
    // edge, in the band, never over the sidebar; the title clear of the controls.
    let s = band(&f, 250., Some(Right));
    assert_eq!(rect(&s, "band/sidebar/glass"), [258., 8., 32., 32.]);
    assert_eq!(rect(&s, "band/nav/glass"), [298., 8., 72., 32.]);
    // Back and forward shaped as the bar's items (#1156): pad + glyph + pad wide, the
    // capsule less its edges high, and a rule as tall as the glyph in the gap between them.
    assert_eq!(rect(&s, "band/back"), [302., 12., 30., 24.]);
    assert_eq!(rect(&s, "band/forward"), [336., 12., 30., 24.]);
    assert_eq!(rect(&s, "band/nav/gap"), [332., 16., 4., 16.]);
    assert!(placed(&s, "band/nav/gap").rule);
    let t = rect(&s, "band/title");
    assert_eq!((t[0], t[0] + t[2]), (384., 1018. - 12.));
    // On the left, with the sidebar open, the controls sit over it and the band is as above.
    let s = band(&f, 250., Some(Left));
    assert_eq!(rect(&s, "band/sidebar/glass")[0], 258.);
    let t = rect(&s, "band/title");
    assert_eq!(t[0] + t[2], 1100. - 8.);
    // Sidebar closed: from the window's edge, or after controls on the left.
    let s = band(&f, 0., Some(Right));
    assert_eq!(rect(&s, "band/sidebar/glass")[0], 8.);
    assert_eq!(rect(&s, "band/nav/glass")[0], 8. + 32. + 8.);
    let s = band(&f, 0., Some(Left));
    assert_eq!(rect(&s, "band/sidebar/glass")[0], 10. + 72. + 12.);
    // Each is a button readers and the pointer reach; forward with nowhere to go is not.
    let mut s = band(&f, 250., Some(Right));
    let f2 = s.frame(&tokens(), Instant::now());
    let glass: Vec<&str> = f2.panes.iter().map(|p| p.key.0.as_str()).collect();
    assert_eq!(glass, ["band/sidebar/glass", "band/nav/glass"]);
    let r = rect(&s, "band/sidebar");
    s.pointer_motion(r[0] + 4., r[1] + 4.);
    assert_eq!(s.button(true, Instant::now()), None);
    assert_eq!(
        s.button(false, Instant::now()).map(|a| a.action),
        Some(crate::assemblies::SidebarLayout::SIDEBAR.to_string())
    );
    let r = rect(&s, "band/forward");
    s.pointer_motion(r[0] + 4., r[1] + 4.);
    s.button(true, Instant::now());
    assert_eq!(s.button(false, Instant::now()), None, "forward is disabled");
}

/// A window of one page: no toggle and no back and forward, glass or reader's; the title
/// from the band's inset, or past the window controls on the left, and clear of them on the
/// right.
#[test]
fn a_band_of_one_page_holds_the_title_alone() {
    use nk_wayland::ControlsSide::{Left, Right};
    let f = frame_style();
    let mut s = band_of(&f, 0., Some(Right), false);
    for key in [
        "band/sidebar",
        "band/back",
        "band/forward",
        "band/nav/glass",
    ] {
        assert!(
            s.rect(&crate::view::Key::from(key)).is_none(),
            "{key} in a band of one page"
        );
    }
    assert!(s.frame(&tokens(), Instant::now()).panes.is_empty());
    let t = rect(&s, "band/title");
    assert_eq!((t[0], t[0] + t[2]), (8. + 14., 1018. - 12.));
    let t = rect(&band_of(&f, 0., Some(Left), false), "band/title");
    assert_eq!((t[0], t[0] + t[2]), (10. + 72. + 12., 1100. - 8.));
}

#[test]
fn the_sidebar_closes_when_the_window_narrows_and_slides_when_toggled() {
    let f = frame_style();
    let motion = tokens().motion;
    let t0 = Instant::now();
    let mut sb = crate::Sidebar::default();
    assert!(sb.adapt(1100., &f) && sb.open() && !sb.narrow());
    assert!(!sb.adapt(1090., &f), "no change on the same side");
    assert!(sb.adapt(1000., &f) && !sb.open() && sb.narrow());
    assert_eq!(sb.shown(t0, &motion), 0., "at once, not slid");
    sb.set(true, t0, &motion, false);
    assert!(sb.over_content());
    let mid = sb.shown(t0 + motion.base / 2, &motion);
    assert!(mid > 0. && mid < 1., "half way: {mid}");
    assert!(sb.animating(t0, &motion));
    assert_eq!(sb.shown(t0 + motion.base, &motion), 1.);
    assert!(!sb.animating(t0 + motion.base, &motion));
    sb.set(false, t0, &motion, true);
    assert_eq!(sb.shown(t0, &motion), 0., "reduced motion: at once");
}

/// Painted pixels and their summed colour over a box of the canvas.
fn lit(c: &[u8], width: usize, r: [usize; 4]) -> (usize, u64) {
    let mut n = 0;
    let mut sum = 0u64;
    for y in r[1]..r[1] + r[3] {
        for x in r[0]..r[0] + r[2] {
            let p = &c[(y * width + x) * 4..(y * width + x) * 4 + 4];
            if p[3] > 0 {
                n += 1;
                sum += p[..3].iter().map(|&v| v as u64).sum::<u64>();
            }
        }
    }
    (n, sum)
}

#[test]
fn a_control_off_glass_has_its_hover_painted_by_the_view_not_declared_to_hyalo() {
    // A row in a group: no glass under it, so Hyalo would draw nothing there.
    let view = Node::group(
        "g",
        Node::control("row", "Row", "row", Node::text("row/t", "Row", style(14.)))
            .corner(Corner::Token(Radius::Sm)),
    );
    let t = tokens();
    let mut none = |_: &str, _: f64| None;
    let paint = |s: &ViewState, none: &mut dyn FnMut(&str, f64) -> Option<Arc<nk_icons::Icon>>| {
        let mut c = nk_render::Canvas::new(200, 60, 1.);
        s.paint(&mut c, t.with_types(&types()), none, None).unwrap();
        c.finish()
    };
    let mut s = laid(&view, (200., 60.), 1.);
    let at_rest = s.frame(&t, Instant::now());
    let rest = paint(&s, &mut none);
    let r = rect(&s, "row");
    s.pointer_motion(r[0] + 2., r[1] + 2.);
    let hovered = s.frame(&t, Instant::now());
    assert!(
        at_rest.states.is_empty() && hovered.states.iter().all(|r| r.wash[3] == 0.),
        "nothing off glass is declared to Hyalo"
    );
    let lit_now = paint(&s, &mut none);
    // A corner of the row, clear of its text: the wash brightens it.
    let corner = [r[0] as usize + 1, r[1] as usize + 1, 3, 3];
    assert!(
        lit(&lit_now, 200, corner).1 > lit(&rest, 200, corner).1,
        "the view paints the hover"
    );
}

#[test]
fn a_disabled_control_draws_its_content_in_the_disabled_ink_and_a_marker_does_not() {
    let t = tokens();
    let row = |key: &str, action: &str, enabled: bool| {
        Node::control(
            key,
            key,
            action,
            Node::text(format!("{key}/t"), "Wi-Fi", style(14.)),
        )
        .enabled(enabled)
    };
    let mut none = |_: &str, _: f64| None;
    let ink_of = |view: Node, none: &mut dyn FnMut(&str, f64) -> Option<Arc<nk_icons::Icon>>| {
        let s = laid(&view, (120., 30.), 1.);
        let mut c = nk_render::Canvas::new(120, 30, 1.);
        s.paint(&mut c, t.with_types(&types()), none, None).unwrap();
        lit(&c.finish(), 120, [0, 0, 120, 30])
    };
    let on = ink_of(row("a", "go", true), &mut none);
    let off = ink_of(row("a", "go", false), &mut none);
    let marker = ink_of(row("a", "", false), &mut none);
    assert!(
        on.0 > 0 && off.1 < on.1 / 2,
        "dimmed: {off:?} against {on:?}"
    );
    assert_eq!(marker, on, "no action: a marker, drawn as it is");
}

#[test]
fn a_content_button_is_padded_to_its_height_and_painted_by_the_view_in_the_surface_tones() {
    let t = tokens();
    let view = |shown: Option<FixedState>, enabled: bool| {
        let b = Node::button("b", "Browse", "browse", style(14.)).enabled(enabled);
        let b = match shown {
            Some(s) => b.shown(s),
            None => b,
        };
        Node::row("r", vec![b]).align(Align::Start)
    };
    let s = laid(&view(None, true), (300., 60.), 1.);
    let (b, label) = (rect(&s, "b"), rect(&s, "b/label"));
    assert_eq!(b[3], 32., "the content's floor, the padding and the border");
    let natural = rect(
        &laid(
            &Node::row("r", vec![Node::text("t", "Browse", style(14.))]).align(Align::Start),
            (300., 60.),
            1.,
        ),
        "t",
    )[2];
    assert_eq!(label[2], natural, "the label at its own width");
    assert_eq!(
        b[2],
        natural + 30.,
        "14 of padding and 1 of border on each side"
    );
    assert_eq!(label[0] - b[0], 15.);
    assert!(
        (label[1] + label[3] / 2. - (b[1] + b[3] / 2.)).abs() <= 0.5,
        "centred"
    );
    // Its fill at a point clear of the label and the border, in each state.
    let at = |shown: Option<FixedState>, enabled: bool| {
        let mut s = laid(&view(shown, enabled), (300., 60.), 1.);
        let f = s.frame(&t, Instant::now());
        assert!(
            f.states.is_empty() && f.panes.is_empty(),
            "nothing for Hyalo"
        );
        let mut c = nk_render::Canvas::new(300, 60, 1.);
        s.paint(
            &mut c,
            t.with_types(&types()),
            &mut |_: &str, _: f64| None,
            None,
        )
        .unwrap();
        let px = c.finish();
        let (x, y) = (b[0] as usize + 6, b[1] as usize + 4);
        px[(y * 300 + x) * 4 + 3]
    };
    let (rest, hover, press) = (
        at(None, true),
        at(Some(FixedState::Hover), true),
        at(Some(FixedState::Press), true),
    );
    assert!(
        rest > 0,
        "filled at rest: no glass under it to show through"
    );
    assert!(rest < hover && hover < press, "{rest} < {hover} < {press}");
    assert!(at(None, false) < rest, "faded while disabled");
    // Focus: shared external ring; the original border is untouched.
    let edge = |shown: Option<FixedState>| {
        let mut s = laid(&view(shown, true), (300., 60.), 1.);
        let mut c = nk_render::Canvas::new(300, 60, 1.);
        s.frame(&t, Instant::now());
        s.paint(
            &mut c,
            t.with_types(&types()),
            &mut |_: &str, _: f64| None,
            None,
        )
        .unwrap();
        let px = c.finish();
        let (x, y) = ((b[0] + b[2] / 2.) as usize, (b[1] + b[3] + 2.) as usize);
        [px[(y * 300 + x) * 4], px[(y * 300 + x) * 4 + 2]]
    };
    let (plain, ringed) = (edge(None), edge(Some(FixedState::Focus)));
    // BGRA: the accent is blue.
    assert!(
        ringed[0] > ringed[1] && ringed != plain,
        "{plain:?} then {ringed:?}"
    );
}

#[test]
fn in_a_list_row_only_the_switch_responds_and_it_bears_the_rows_name() {
    let t = tokens();
    let view = Node::row(
        "row",
        vec![
            Node::text("row/text", "Wi-Fi", style(14.)).grow(),
            Node::switch_control("wifi", "Wi-Fi", "flip", true),
        ],
    )
    .align(Align::Center);
    let mut s = laid(&view, (300., 40.), 1.);
    let (text, switch) = (rect(&s, "row/text"), rect(&s, "wifi"));
    assert_eq!(switch[2], 44., "the switch's own width, not the row's");
    // Over the row's text: nothing responds, nothing is hovered, a press does nothing.
    s.pointer_motion(text[0] + 4., text[1] + text[3] / 2.);
    assert_eq!(s.hover(), None, "the row takes no hover");
    s.button(true, Instant::now());
    assert!(s.button(false, Instant::now()).is_none(), "nor a press");
    // Over the switch: hover, and a press flips it.
    s.pointer_motion(switch[0] + 22., switch[1] + switch[3] / 2.);
    assert_eq!(s.hover(), Some(&Key::from("wifi")));
    s.button(true, Instant::now());
    let a = s.button(false, Instant::now()).expect("the switch flips");
    assert_eq!(a.action, "flip");
    // On, it is not lit as a selection: the switch shows it.
    let f = s.frame(&t, Instant::now());
    assert!(f.states.is_empty(), "off glass: nothing for Hyalo");
    // A reader finds one toggle, checked, named by the row.
    let tree = s.semantics(nk_a11y::Node::new(1, nk_a11y::Role::Window, "W"), 2);
    let toggles: Vec<_> = tree
        .nodes
        .values()
        .filter(|n| n.role == nk_a11y::Role::ToggleButton)
        .collect();
    assert_eq!(toggles.len(), 1);
    assert_eq!(toggles[0].name, "Wi-Fi");
    // Focused, its ring stands outside the track, which would cover one inside it.
    let ring = |shown: Option<FixedState>| {
        let mut v = view.clone();
        if let Some(sh) = shown {
            v = Node::row(
                "row",
                vec![
                    Node::text("row/text", "Wi-Fi", style(14.)).grow(),
                    Node::switch_control("wifi", "Wi-Fi", "flip", true).shown(sh),
                ],
            )
            .align(Align::Center);
        }
        let mut s = laid(&v, (300., 40.), 1.);
        let mut c = nk_render::Canvas::new(300, 40, 1.);
        s.frame(&t, Instant::now());
        s.paint(
            &mut c,
            t.with_types(&types()),
            &mut |_: &str, _: f64| None,
            None,
        )
        .unwrap();
        let px = c.finish();
        let (x, y) = (
            (switch[0] - 3.) as usize,
            (switch[1] + switch[3] / 2.) as usize,
        );
        [px[(y * 300 + x) * 4], px[(y * 300 + x) * 4 + 2]]
    };
    let (plain, ringed) = (ring(None), ring(Some(FixedState::Focus)));
    // BGRA: the accent is blue.
    assert!(
        ringed[0] > ringed[1] && ringed != plain,
        "{plain:?} then {ringed:?}"
    );
}

#[test]
fn the_check_tokens_are_read_from_their_export_with_nothing_defaulted() {
    let t = tokens();
    let c = t.check;
    assert_eq!((c.size, c.border, c.radius, c.dot_band), (18., 1.5, 6., 4.));
    let set = json!({"tokens": {"--nidara-surface": "#000000", "--nidara-border": "#ffffff",
        "--nidara-surface-hover": "#111111", "--nidara-surface-strong": "#222222",
        "--nidara-surface-active": "#333333", "--nidara-accent": "#0088ff",
        "--nidara-accent-fg": "#ffffff", "--nidara-bg": "#000000"}});
    let radii = Radii::from_static(&statics()).unwrap();
    assert!(check_from(&check(), &set, &radii).is_ok());
    for k in [
        "size",
        "radius",
        "tick",
        "dotBand",
        "dotBandColor",
        "disabledOpacity",
    ] {
        let mut c = check();
        c.as_object_mut().unwrap().remove(k);
        assert!(check_from(&c, &set, &radii).is_err(), "{k} missing");
    }
    let mut c = check();
    c["dotBand"] = json!(9);
    assert!(check_from(&c, &set, &radii).is_err(), "no room for the dot");
}

/// A row of a checkbox or a radio and its label, as a settings page builds one.
fn mark_row(key: &str, label: &str, mark: Node) -> Node {
    Node::row(
        format!("{key}/row"),
        vec![
            mark,
            Node::text(format!("{key}/label"), label, style(14.)).grow(),
        ],
    )
    .gap(Space::S2)
    .align(Align::Center)
}

#[test]
fn a_checkbox_responds_only_on_its_box_and_a_reader_finds_it_checked() {
    let t = tokens();
    let view = mark_row(
        "wrap",
        "Wrap lines",
        Node::check_control("wrap", "Wrap lines", "wrap", true),
    );
    let mut s = laid(&view, (300., 40.), 1.);
    let (label, mark) = (rect(&s, "wrap/label"), rect(&s, "wrap"));
    assert_eq!(
        (mark[2], mark[3]),
        (18., 18.),
        "the box at the tokens' size"
    );
    s.pointer_motion(label[0] + 4., label[1] + label[3] / 2.);
    assert_eq!(s.hover(), None, "the label takes no hover");
    s.button(true, Instant::now());
    assert!(s.button(false, Instant::now()).is_none(), "nor a press");
    s.pointer_motion(mark[0] + 9., mark[1] + 9.);
    assert_eq!(s.hover(), Some(&Key::from("wrap")));
    s.button(true, Instant::now());
    assert_eq!(s.button(false, Instant::now()).unwrap().action, "wrap");
    let f = s.frame(&t, Instant::now());
    assert!(f.states.is_empty(), "off glass: nothing for Hyalo");
    let tree = s.semantics(nk_a11y::Node::new(1, nk_a11y::Role::Window, "W"), 2);
    let boxes: Vec<_> = tree
        .nodes
        .values()
        .filter(|n| n.role == nk_a11y::Role::CheckBox)
        .collect();
    assert_eq!(boxes.len(), 1);
    assert_eq!(boxes[0].name, "Wrap lines");
    assert!(boxes[0].states.checked);
}

/// The view's pixels, BGRA, `w` by `h`.
fn painted(view: &Node, w: u16, h: u16) -> (ViewState, Vec<u8>) {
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
fn bgra(px: &[u8], w: usize, (x, y): (f64, f64)) -> [u8; 4] {
    let i = (y as usize * w + x as usize) * 4;
    [px[i], px[i + 1], px[i + 2], px[i + 3]]
}

#[test]
fn a_checked_box_is_the_accent_with_a_tick_and_a_chosen_radio_a_dot_in_a_band() {
    let row = |on: bool, radio: bool| {
        let c = if radio {
            Node::radio_control("m", "M", "m", on)
        } else {
            Node::check_control("m", "M", "m", on)
        };
        mark_row("m", "M", c)
    };
    let at = |on: bool, radio: bool, (fx, fy): (f64, f64)| {
        let (s, px) = painted(&row(on, radio), 100, 30);
        let r = rect(&s, "m");
        bgra(&px, 100, (r[0] + fx * r[2], r[1] + fy * r[3]))
    };
    // Off: the surface, dark over nothing. On: the accent (blue) near the corner, and the
    // tick (white) on its stroke.
    let corner = (0.2, 0.2);
    let (off, on) = (at(false, false, corner), at(true, false, corner));
    assert!(on[0] > 200 && on[2] < 50, "the accent: {on:?}");
    assert!(off[0] < 100, "the surface: {off:?}");
    let tick = at(true, false, (0.44, 0.67));
    assert!(
        tick[0] > 200 && tick[1] > 200 && tick[2] > 200,
        "the tick: {tick:?}"
    );
    // The radio: the accent dot at its centre, the band of the background between it and the
    // border.
    let dot = at(true, true, (0.5, 0.5));
    assert!(dot[0] > 200 && dot[2] < 50, "the dot: {dot:?}");
    let band = at(true, true, (0.5, 0.2));
    assert!(band[0] < 60, "the band: {band:?}");
    let unchosen = at(false, true, (0.5, 0.5));
    assert!(
        unchosen[0] < 100,
        "an unchosen radio's centre: {unchosen:?}"
    );
}

#[test]
fn a_radio_group_is_one_tab_stop_and_the_arrows_move_its_choice() {
    let radios = |chosen: usize| {
        let r = |i: usize| {
            let k = format!("r{i}");
            mark_row(
                &k,
                &k,
                Node::radio_control(k.clone(), k.clone(), format!("pick{i}"), i == chosen),
            )
        };
        Node::column(
            "c",
            vec![
                Node::button("before", "Before", "before", style(14.)),
                r(0),
                r(1),
                r(2),
                Node::button("after", "After", "after", style(14.)),
            ],
        )
    };
    let mut s = laid(&radios(1), (200., 200.), 1.);
    let focus = |s: &ViewState| s.focus().map(|k| k.0.clone());
    s.key(KeyInput::Tab);
    assert_eq!(focus(&s).as_deref(), Some("before"));
    s.key(KeyInput::Tab);
    assert_eq!(
        focus(&s).as_deref(),
        Some("r1"),
        "the group's stop is its chosen radio"
    );
    s.key(KeyInput::Tab);
    assert_eq!(
        focus(&s).as_deref(),
        Some("after"),
        "one stop for the whole group"
    );
    s.key(KeyInput::ShiftTab);
    assert_eq!(focus(&s).as_deref(), Some("r1"));
    let a = s.key(KeyInput::Down).expect("Down chooses the next");
    assert_eq!(
        (a.action.as_str(), focus(&s).as_deref()),
        ("pick2", Some("r2"))
    );
    let a = s.key(KeyInput::Down).expect("and wraps");
    assert_eq!(a.action, "pick0");
    let a = s.key(KeyInput::Left).expect("Left the previous");
    assert_eq!(a.action, "pick2");
    // Off a radio the arrows choose nothing.
    s.key(KeyInput::Tab);
    assert!(s.key(KeyInput::Down).is_none());
    // A reader finds three radio buttons, one checked.
    let tree = s.semantics(nk_a11y::Node::new(1, nk_a11y::Role::Window, "W"), 2);
    let r: Vec<_> = tree
        .nodes
        .values()
        .filter(|n| n.role == nk_a11y::Role::RadioButton)
        .collect();
    assert_eq!(r.len(), 3);
    assert_eq!(r.iter().filter(|n| n.states.checked).count(), 1);
}

#[test]
fn a_focused_mark_rings_outside_its_border() {
    let row = |shown: Option<FixedState>| {
        let mut c = Node::check_control("m", "M", "m", true);
        if let Some(sh) = shown {
            c = c.shown(sh);
        }
        mark_row("m", "M", c).padding(Padding::all(Space::S3))
    };
    let (s, plain) = painted(&row(None), 100, 30);
    let (_, ringed) = painted(&row(Some(FixedState::Focus)), 100, 30);
    let r = rect(&s, "m");
    let p = (r[0] - 3., r[1] + r[3] / 2.);
    let (a, b) = (bgra(&plain, 100, p), bgra(&ringed, 100, p));
    assert!(b[0] > b[2] && a != b, "{a:?} then {b:?}");
}

fn setting(
    title: &str,
    subtitle: Option<&str>,
    trailing: Option<Node>,
    action: Option<&str>,
) -> ListRow {
    ListRow {
        title: title.into(),
        title_style: style(14.),
        subtitle: subtitle.map(Into::into),
        subtitle_style: style(12.),
        trailing,
        leading: None,
        action: action.map(Into::into),
        disabled: false,
    }
}

#[test]
fn a_list_row_is_the_kits_row_height_and_grows_with_a_second_line() {
    let one = Node::column(
        "c",
        vec![Node::list_row("r", setting("Wi-Fi", None, None, None))],
    );
    let s = laid(&one, (400., 200.), 1.);
    assert_eq!(rect(&s, "r")[3], 48., "the kit's row height");
    // The title centred in it.
    let (r, t) = (rect(&s, "r"), rect(&s, "r/title"));
    assert!(
        ((t[1] + t[3] / 2.) - (r[1] + r[3] / 2.)).abs() < 1.,
        "{r:?} {t:?}"
    );
    let two = Node::column(
        "c",
        vec![Node::list_row(
            "r",
            setting(
                "Wi-Fi",
                Some("Connected to Home, and a long second line"),
                None,
                None,
            ),
        )],
    );
    let s = laid(&two, (400., 200.), 1.);
    let (r, t, sub) = (rect(&s, "r"), rect(&s, "r/title"), rect(&s, "r/subtitle"));
    assert!(r[3] > 48., "taller with a second line: {r:?}");
    assert!(sub[1] >= t[1] + t[3] - 0.5, "under the title");
    assert_eq!(
        r[3],
        t[3] + sub[3] + 24.,
        "the kit's padding round its text"
    );
}

#[test]
fn a_list_row_is_not_activatable_by_default_only_its_control_responds() {
    let view = Node::list_row(
        "r",
        setting(
            "Wi-Fi",
            Some("Home"),
            Some(Node::switch_control("r/sw", "Wi-Fi", "flip", true)),
            None,
        ),
    );
    let mut s = laid(&view, (400., 80.), 1.);
    let t = rect(&s, "r/title");
    s.pointer_motion(t[0] + 4., t[1] + 4.);
    assert_eq!(s.hover(), None, "the row takes no hover");
    s.button(true, Instant::now());
    assert!(s.button(false, Instant::now()).is_none(), "nor a press");
    let tree = s.semantics(nk_a11y::Node::new(1, nk_a11y::Role::Window, "W"), 2);
    let controls: Vec<_> = tree
        .nodes
        .values()
        .filter(|n| matches!(n.role, nk_a11y::Role::Button | nk_a11y::Role::ToggleButton))
        .collect();
    assert_eq!(controls.len(), 1, "one control, the switch");
    assert_eq!(controls[0].role, nk_a11y::Role::ToggleButton);
}

#[test]
fn an_activatable_list_row_responds_as_a_whole_and_is_painted_off_glass() {
    let row = |disabled: bool| {
        let mut r = setting(
            "Wi-Fi",
            Some("Home"),
            Some(Node::switch("r/sw", true)),
            Some("flip"),
        );
        r.disabled = disabled;
        Node::group(
            "g",
            Node::column(
                "c",
                vec![Node::list_row("r", r).role(Role::Toggle).marked(true)],
            ),
        )
    };
    let mut s = laid(&row(false), (400., 80.), 1.);
    let t = rect(&s, "r/title");
    s.pointer_motion(t[0] + 4., t[1] + 4.);
    assert_eq!(s.hover(), Some(&Key::from("r")), "its title is the row");
    s.button(true, Instant::now());
    assert_eq!(s.button(false, Instant::now()).unwrap().action, "flip");
    let tree = s.semantics(nk_a11y::Node::new(1, nk_a11y::Role::Window, "W"), 2);
    let toggles: Vec<_> = tree
        .nodes
        .values()
        .filter(|n| n.role == nk_a11y::Role::ToggleButton)
        .collect();
    assert_eq!(toggles.len(), 1, "one toggle: the row");
    assert_eq!(
        (toggles[0].name.as_str(), toggles[0].description.as_str()),
        ("Wi-Fi", "Home")
    );
    assert!(toggles[0].states.checked);
    // Its hover is the view's to paint: no glass under it, nothing for Hyalo.
    let tok = tokens();
    let paint = |s: &mut ViewState| {
        let mut c = nk_render::Canvas::new(400, 80, 1.);
        let f = s.frame(&tok, Instant::now());
        assert!(f.states.is_empty(), "off glass: nothing for Hyalo");
        s.paint(
            &mut c,
            tok.with_types(&types()),
            &mut |_: &str, _: f64| None,
            None,
        )
        .unwrap();
        c.finish()
    };
    let hovered = paint(&mut s);
    let mut rest = laid(&row(false), (400., 80.), 1.);
    let plain = paint(&mut rest);
    let r = rect(&s, "r");
    let at = (r[0] + r[2] / 2., r[1] + 4.);
    assert_ne!(
        bgra(&hovered, 400, at),
        bgra(&plain, 400, at),
        "the hover is painted"
    );
    // Disabled: it does not respond, and its text says so.
    let mut s = laid(&row(true), (400., 80.), 1.);
    s.pointer_motion(t[0] + 4., t[1] + 4.);
    s.button(true, Instant::now());
    assert!(
        s.button(false, Instant::now()).is_none(),
        "a disabled row does nothing"
    );
    match &placed(&s, "r/title").what {
        What::Text { ink, .. } => assert_eq!(*ink, Ink::Disabled),
        w => panic!("{w:?}"),
    }
}

#[test]
#[should_panic(expected = "an activatable row is the control")]
fn an_activatable_row_never_holds_a_control_of_its_own() {
    let _ = Node::list_row(
        "r",
        setting(
            "Wi-Fi",
            None,
            Some(Node::switch_control("r/sw", "Wi-Fi", "flip", true)),
            Some("flip"),
        ),
    );
}

fn slider_row(value: f64, icons: bool, disabled: bool) -> Node {
    let end = SliderEnd {
        name: "Brightness".into(),
        action: "bright".into(),
        slider: Slider::new(0., 100., 1., value).unit(" %"),
        value_style: style(14.),
        icons: icons.then(|| {
            [
                "nd-display-brightness-low".into(),
                "nd-display-brightness".into(),
            ]
        }),
        disabled,
    };
    Node::column(
        "c",
        vec![Node::list_row(
            "r",
            ListRow {
                trailing: Some(Node::slider_end("r/slider", end)),
                disabled,
                ..setting("Brightness", None, None, None)
            },
        )],
    )
}

#[test]
fn a_slider_row_ends_in_the_kits_slider_and_its_value_which_never_moves_it() {
    let at = |v: f64| {
        let s = laid(&slider_row(v, false, false), (500., 100.), 1.);
        (
            rect(&s, "r/slider"),
            rect(&s, "r/slider/value"),
            rect(&s, "r"),
        )
    };
    let (slider, value, row) = at(5.);
    assert_eq!(slider[2], 140., "the kit's slider width");
    assert_eq!(
        value[0],
        slider[0] + 140. + 12.,
        "its value the kit's gap after it"
    );
    assert_eq!(row[3], 48., "a row's height");
    let (slider2, value2, _) = at(100.);
    assert_eq!(
        (slider[0], value[0], value[2]),
        (slider2[0], value2[0], value2[2]),
        "5 % and 100 % take the same room"
    );
    // A reader finds the slider named by its row, and the row is no control.
    let mut s = laid(&slider_row(40., false, false), (500., 100.), 1.);
    let tree = s.semantics(nk_a11y::Node::new(1, nk_a11y::Role::Window, "W"), 2);
    let controls: Vec<_> = tree
        .nodes
        .values()
        .filter(|n| {
            !matches!(
                n.role,
                nk_a11y::Role::Window | nk_a11y::Role::Label | nk_a11y::Role::Panel
            )
        })
        .collect();
    assert_eq!(controls.len(), 1, "{controls:?}");
    assert_eq!(
        (controls[0].role, controls[0].name.as_str()),
        (nk_a11y::Role::Slider, "Brightness")
    );
    assert!(
        tree.nodes.values().any(|n| n.name == "40 %"),
        "its value is read too"
    );
}

#[test]
fn a_slider_rows_glyphs_flank_it_faded_and_disabled_dims_all_of_it() {
    let s = laid(&slider_row(40., true, false), (500., 100.), 1.);
    let (lesser, slider, greater) = (
        rect(&s, "r/slider/lesser"),
        rect(&s, "r/slider"),
        rect(&s, "r/slider/greater"),
    );
    assert_eq!((lesser[2], greater[2]), (16., 16.));
    assert_eq!(slider[0], lesser[0] + 16. + 12.);
    assert_eq!(greater[0], slider[0] + 140. + 12.);
    match &placed(&s, "r/slider/lesser").what {
        What::Icon(i) => assert_eq!(i.alpha, 0.5),
        w => panic!("{w:?}"),
    }
    let s = laid(&slider_row(40., true, true), (500., 100.), 1.);
    for k in ["r/title", "r/slider/value"] {
        match &placed(&s, k).what {
            What::Text { ink, .. } => assert_eq!(*ink, Ink::Disabled, "{k}"),
            w => panic!("{w:?}"),
        }
    }
    match &placed(&s, "r/slider/lesser").what {
        What::Icon(i) => assert_eq!(i.ink, Ink::Disabled),
        w => panic!("{w:?}"),
    }
    let mut s = s;
    let r = rect(&s, "r/slider");
    s.pointer_motion(r[0] + 70., r[1] + r[3] / 2.);
    s.button(true, Instant::now());
    assert!(
        s.button(false, Instant::now()).is_none(),
        "a disabled slider does not move"
    );
}

#[test]
fn the_slider_tokens_need_the_row_measures() {
    for k in [
        "width",
        "valueGap",
        "iconSize",
        "iconOpacity",
        "iconGap",
        "disabledOpacity",
    ] {
        let mut v = json!({"slider": {"width": 140, "track": 6, "thumbRadius": 9, "valueGap": 12,
            "fillOpacity": 0.9, "disabledOpacity": 0.45, "pageSteps": 10, "iconSize": 16, "iconOpacity": 0.5, "iconGap": 12}});
        assert!(slider_from(&v).is_ok());
        v["slider"].as_object_mut().unwrap().remove(k);
        assert!(slider_from(&v).is_err(), "{k} missing");
    }
}

/// A sidebar of three entries on glass, `selected` the page shown.
fn sidebar(selected: usize) -> Node {
    let f = frame_style();
    let entries = ["General", "Display", "Sound"]
        .iter()
        .enumerate()
        .map(|(i, title)| {
            Node::sidebar_entry(
                format!("nav/{i}"),
                SidebarEntry {
                    title: (*title).into(),
                    glyph: "nd-globe".into(),
                    action: format!("page:{i}"),
                    selected: i == selected,
                    style: style(14.),
                },
                f.icon,
            )
        })
        .collect();
    Node::pane(
        "side",
        Corner::Token(Radius::Lg),
        Node::column("side/col", entries),
    )
}

#[test]
fn the_selected_sidebar_entry_is_the_accent_and_stays_so_under_the_pointer() {
    let t = tokens();
    let mut s = laid(&sidebar(1), (240., 200.), 1.);
    let wash_at = |s: &mut ViewState, k: &str| {
        let r = rect(s, k);
        let f = s.frame(&t, Instant::now());
        f.states
            .iter()
            .find(|st| (st.bounds.y - r[1]).abs() < 0.5)
            .map(|st| st.wash)
    };
    let accent = t.look.accent.components.map(f64::from);
    assert_eq!(
        wash_at(&mut s, "nav/1"),
        Some(accent),
        "selected: the accent, declared to Hyalo"
    );
    assert!(
        wash_at(&mut s, "nav/0").is_none_or(|w| w[3] == 0.),
        "the others rest"
    );
    let r = rect(&s, "nav/1");
    s.pointer_motion(r[0] + 10., r[1] + r[3] / 2.);
    assert_eq!(
        wash_at(&mut s, "nav/1"),
        Some(accent),
        "the pointer does not grey it"
    );
    let r = rect(&s, "nav/2");
    s.pointer_motion(r[0] + 10., r[1] + r[3] / 2.);
    let hover = wash_at(&mut s, "nav/2").unwrap();
    assert!(
        hover != accent && hover[3] > 0.,
        "another entry's hover is the neutral one"
    );
    // A reader: three toggles, the selected one checked.
    let tree = s.semantics(nk_a11y::Node::new(1, nk_a11y::Role::Window, "W"), 2);
    let checked: Vec<_> = tree
        .nodes
        .values()
        .filter(|n| n.role == nk_a11y::Role::ToggleButton && n.states.checked)
        .map(|n| n.name.clone())
        .collect();
    assert_eq!(checked, vec!["Display".to_string()]);
}

#[test]
fn the_selected_sidebar_entrys_text_is_the_accents_foreground() {
    // A foreground unlike the text's, so the two can be told apart.
    let mut t = tokens();
    t.look.accent_fg = nk_render::Color::new([0., 0., 0., 1.]);
    let darkest = |selected: usize, k: &str| {
        let mut s = laid(&sidebar(selected), (240., 200.), 1.);
        let mut c = nk_render::Canvas::new(240, 200, 1.);
        s.frame(&t, Instant::now());
        s.paint(
            &mut c,
            t.with_types(&types()),
            &mut |_: &str, _: f64| None,
            None,
        )
        .unwrap();
        let px = c.finish();
        let r = rect(&s, k);
        // The most opaque pixel of the title: its ink.
        let mut best = [0u8; 4];
        for y in r[1] as usize..(r[1] + r[3]) as usize {
            for x in r[0] as usize..(r[0] + r[2]) as usize {
                let p = bgra(&px, 240, (x as f64, y as f64));
                if p[3] > best[3] {
                    best = p;
                }
            }
        }
        best
    };
    let on = darkest(1, "nav/1/text");
    let off = darkest(0, "nav/1/text");
    assert!(
        on[3] > 128 && on[0] < 40 && on[1] < 40 && on[2] < 40,
        "the accent's foreground: {on:?}"
    );
    assert!(off[0] > 200, "unselected: the text's ink: {off:?}");
}

#[test]
fn a_row_with_a_switch_is_not_lit_as_selected() {
    let t = tokens();
    let row = |key: &str, child: Node| {
        Node::control(key, key, key, child)
            .role(Role::Toggle)
            .marked(true)
    };
    let view = Node::pane(
        "glass",
        Corner::Token(Radius::Lg),
        Node::column(
            "c",
            vec![
                row("choice", Node::text("choice/t", "Choice", style(14.))),
                row("wifi", Node::switch("wifi/sw", true)),
            ],
        ),
    );
    let mut s = laid(&view, (200., 80.), 1.);
    let f = s.frame(&t, Instant::now());
    let lit_at = |k: &str| {
        let r = rect(&s, k);
        f.states
            .iter()
            .any(|st| (st.bounds.y - r[1]).abs() < 0.5 && st.wash[3] > 0.)
    };
    assert!(lit_at("choice"), "a selected choice is lit");
    assert!(!lit_at("wifi"), "the switch shows it; the row is not lit");

    let rebuilt = Node::pane(
        "glass",
        Corner::Token(Radius::Lg),
        row("wifi", Node::text("wifi/t", "Wi-Fi", style(14.))),
    );
    let now = Instant::now();
    s.layout(
        &rebuilt,
        (200., 80.),
        1.,
        t.with_types(&types()),
        &mut backend(),
        now,
    );
    assert!(
        s.frame(&t, now).states.iter().any(|st| st.wash[3] > 0.),
        "a rebuilt plain row with the same key paints its own mark"
    );
}

#[test]
fn a_frame_stepped_by_its_slide_puts_the_glass_where_it_says_only_with_slides_off() {
    let f = frame_style();
    let t = tokens();
    let step = |s: &mut ViewState, shown: f64, at: Instant| {
        let view = f.view(
            (1100., 700.),
            shown,
            false,
            Node::column("s", vec![]),
            Node::pane(
                "pill",
                Corner::Pill,
                Node::text("pill/t", "Button", style(14.)),
            ),
        );
        s.layout(
            &view,
            (1100., 700.),
            1.,
            t.with_types(&types()),
            &mut backend(),
            at,
        );
    };
    let drift = |slides: bool| {
        let mut s = ViewState::new(500);
        s.set_slides(slides);
        let at = Instant::now();
        step(&mut s, 1., at);
        let pill = rect(&s, "pill")[0] - rect(&s, "frame/content")[0];
        let mut worst: f64 = 0.;
        for (n, shown) in [0.9, 0.75, 0.5, 0.25].into_iter().enumerate() {
            step(
                &mut s,
                shown,
                at + Duration::from_millis(16 * (n as u64 + 1)),
            );
            let side = 8. - (250. - (250. * shown).round());
            let edge = rect(&s, "frame/content")[0];
            worst = worst
                .max((rect(&s, "frame/side")[0] - side).abs())
                .max((rect(&s, "frame/side")[2] - 234.).abs())
                .max((rect(&s, "pill")[0] - (edge + pill)).abs());
        }
        worst
    };
    assert!(
        drift(false) < 0.5,
        "off: each step lands where the frame put it, the glass's width kept"
    );
    assert!(
        drift(true) > 10.,
        "on: the glass trails behind the page's edge"
    );
}

#[test]
fn a_sidebar_sliding_out_of_its_window_has_its_glass_cut_at_the_window_edge() {
    let f = frame_style();
    let view = f.view(
        (1100., 700.),
        0.5,
        false,
        Node::column("s", vec![]),
        Node::text("c", "Content", style(14.)),
    );
    let mut s = laid(&view, (1100., 700.), 1.);
    let frame = s.frame(&tokens(), Instant::now());
    let side = frame
        .panes
        .iter()
        .find(|p| p.key == Key::from("frame/side"))
        .unwrap();
    assert!(
        side.pane.x < 0.,
        "the pane itself is half out: {}",
        side.pane.x
    );
    let clip = side.clip.expect("cut");
    assert_eq!(clip[0], 0., "no glass left of the window");
    assert_eq!(clip[0] + clip[2], side.pane.x + side.pane.width);
    // A panel's view is not cut at its bounds: a card swiped off it leaves with its glass.
    let mut p = ViewState::new(1000);
    p.layout_in(
        &view,
        [0., 0., 1100., 700.],
        1.,
        tokens().with_types(&types()),
        &mut backend(),
        Instant::now(),
    );
    let frame = p.frame(&tokens(), Instant::now());
    assert!(frame.panes.iter().all(|p| p.clip.is_none()));
}

#[test]
fn a_lifted_pane_leaves_the_windows_glass_and_paint_for_its_own_layer() {
    let t = tokens();
    // A sidebar's pane over a page, as the window frame lays them.
    let entry = Node::control(
        "side/entry",
        "Entry",
        "go",
        Node::text("side/entry/text", "Entry", style(14.)),
    )
    .shown(FixedState::Hover);
    let page = Node::control(
        "page/button",
        "Button",
        "press",
        Node::text("page/button/text", "Button", style(14.)),
    )
    .shown(FixedState::Hover);
    let view = Node::overlay(
        "w",
        Node::row(
            "page",
            vec![
                Node::column("room", vec![]).width(120.),
                Node::pane("page/glass", Corner::Pill, page),
            ],
        ),
    )
    .layer_at(
        8.,
        8.,
        Node::pane(
            "side",
            Corner::Fixed(12),
            Node::column("side/col", vec![entry]),
        )
        .width(100.)
        .height(80.),
    );
    let mut s = laid(&view, (300., 100.), 1.);
    s.lift(Some("side".into()));
    let mut f = s.frame(&t, Instant::now());
    let before = (f.panes.len(), f.states.len());
    let lifted = s.lift_out(&mut f).expect("the sidebar is laid out");
    assert_eq!(s.lifted_rect(), Some([8., 8., 100., 80.]));
    // A choice in it is known as the sidebar's (one open over the page closes on it).
    assert!(s.lifts(&"side/entry".into()));
    assert!(!s.lifts(&"page/button".into()));
    // The window keeps the page's glass and wash; the layer has the sidebar's, at its origin.
    assert!(f.panes.iter().all(|p| p.key != Key::from("side")));
    assert_eq!(lifted.panes.len(), 1);
    assert_eq!((lifted.panes[0].pane.x, lifted.panes[0].pane.y), (0., 0.));
    assert_eq!(
        lifted.states.len(),
        1,
        "the entry's hover rides on the layer"
    );
    let entry_at = rect(&s, "side/entry");
    assert_eq!(lifted.states[0].bounds.x, entry_at[0] - 8.);
    assert_eq!(
        (f.panes.len() + 1, f.states.len() + 1),
        before,
        "nothing lost, nothing doubled"
    );
    // The window's paint leaves the sidebar's text out; the layer's has it, at its origin.
    let text = rect(&s, "side/entry/text");
    let ink = |px: &[u8], w: usize, (dx, dy): (f64, f64)| {
        let mut lit = 0;
        for y in (text[1] - dy) as usize..(text[1] + text[3] - dy) as usize {
            for x in (text[0] - dx) as usize..(text[0] + text[2] - dx) as usize {
                lit += usize::from(px[(y * w + x) * 4 + 3] > 0);
            }
        }
        lit
    };
    let mut c = nk_render::Canvas::new(300, 100, 1.);
    s.paint(
        &mut c,
        t.with_types(&types()),
        &mut |_: &str, _: f64| None,
        None,
    )
    .unwrap();
    let window = ink(&c.finish(), 300, (0., 0.));
    let mut c = nk_render::Canvas::at(100, 80, 1., (8., 8.));
    s.paint_lifted(&mut c, t.with_types(&types()), &mut |_: &str, _: f64| None)
        .unwrap();
    let layer = ink(&c.finish(), 100, (8., 8.));
    assert_eq!(window, 0, "the window draws none of the sidebar");
    assert!(layer > 20, "the layer draws its text: {layer}");
}

/// The type scale over `style(14.)`, as `static.json` exports its steps.
pub(crate) fn types() -> TypeScale {
    types_with(14.)
}
pub(crate) fn types_with(size: f32) -> TypeScale {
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
fn speed(options: &[&str], chosen: usize, disabled: bool) -> Node {
    let d = Node::dropdown(
        "d",
        Dropdown {
            name: "Speed".into(),
            options: options.iter().map(|o| o.to_string()).collect(),
            chosen,
            action: "speed".into(),
            disabled,
        },
    );
    // At its own width, as it sits at the end of a row.
    Node::column(
        "c",
        vec![
            Node::button("before", "Before", "before", style(14.)),
            Node::row("r", vec![d]),
        ],
    )
    .align(Align::Start)
}
const SPEEDS: [&str; 3] = ["Slow", "Medium speed", "Fast"];

#[test]
fn the_dropdown_tokens_are_read_whole_or_refused() {
    let (set, radii, spacing) = (
        json!({"tokens": {"--nidara-text": "#ffffff", "--nidara-text-dim": "#aaaaaa",
            "--nidara-accent": "#0088FF", "--nidara-accent-fg": "#ffffff", "--nidara-bg": "#171717",
            "--nidara-border": "#333333", "--nidara-surface": "#222222",
            "--nidara-surface-hover": "#2a2a2a", "--nidara-surface-active": "#303030"}}),
        Radii::from_static(&statics()).unwrap(),
        Spacing::from_static(&statics()).unwrap(),
    );
    let d = dropdown_from(&dropdown(), &set, &radii, &spacing).unwrap();
    assert_eq!(d.trigger.inset(), (16., 6., 32.));
    assert_eq!(d.trigger.label_margin, 8., "space-2");
    assert_eq!(
        (d.trigger.radius, d.menu.radius, d.menu.row_radius),
        (10., 16., 10.)
    );
    assert_eq!(d.trigger.font, (Type::Small, Weight::Medium));
    assert_eq!(d.menu.font, (Type::Small, Weight::Regular));
    assert_eq!(d.menu.edge(), 7.);
    for (part, k) in [
        ("trigger", "paddingX"),
        ("trigger", "arrow"),
        ("trigger", "labelMargin"),
        ("menu", "accent"),
        ("menu", "checkSize"),
        ("menu", "fontWeight"),
    ] {
        let mut c = dropdown();
        c[part].as_object_mut().unwrap().remove(k);
        assert!(
            dropdown_from(&c, &set, &radii, &spacing).is_err(),
            "{part}.{k} missing"
        );
    }
    for (part, k, v) in [
        ("trigger", "radius", "huge"),
        ("trigger", "fontSize", "fse-giant"),
        ("menu", "fontWeight", "fw-heavy"),
        ("trigger", "labelMargin", "space-7"),
    ] {
        let mut c = dropdown();
        c[part][k] = json!(v);
        assert!(
            dropdown_from(&c, &set, &radii, &spacing).is_err(),
            "{part}.{k} = {v}"
        );
    }
    let mut c = dropdown();
    c.as_object_mut().unwrap().remove("menu");
    assert!(
        dropdown_from(&c, &set, &radii, &spacing).is_err(),
        "no menu"
    );
}

#[test]
fn dropdown_measures_the_selection_unless_asked_to_reserve_the_widest_label() {
    let r = |chosen: usize| rect(&laid(&speed(&SPEEDS, chosen, false), (400., 200.), 1.), "d");
    let (slow, medium) = (r(0), r(1));
    assert_eq!(slow[3], 32.);
    assert!(slow[2] < medium[2]);
    let short = rect(
        &laid(&speed(&["Slow", "Fast"], 0, false), (400., 200.), 1.),
        "d",
    );
    assert_eq!(short, slow);
    for chosen in 0..SPEEDS.len() {
        let d = DropDown::new(
            "d",
            "Speed",
            "speed",
            SPEEDS.map(String::from).to_vec(),
            chosen,
        )
        .reserve_widest();
        let state = laid(&Node::row("row", vec![d.into()]), (400., 200.), 1.);
        assert_eq!(rect(&state, "d")[2], medium[2]);
    }
    // The label after the margin, the arrow at the end inside the padding.
    let s = laid(&speed(&SPEEDS, 0, false), (400., 200.), 1.);
    let (label, arrow) = (rect(&s, "d/label"), rect(&s, "d/arrow"));
    assert_eq!(label[0] - slow[0], 16. + 8.);
    assert_eq!(slow[0] + slow[2] - (arrow[0] + arrow[2]), 16.);
    assert_eq!(arrow[2], 16.);
}

#[test]
fn popup_measures_unselected_options_independently_of_the_trigger() {
    for scale in [1., 1.25, 2.] {
        let options = ["1 min", "Keep the screen on until the next login"];
        let state = laid(&speed(&options, 0, false), (400., 200.), scale);
        let width = rect(&state, "d")[2];
        let list = state.list(&"d".into()).unwrap();
        let mut popup = ViewState::new(2000);
        let (w, _) = crate::popup_menu::measure(
            &mut popup,
            &list,
            width,
            (800., 400.),
            scale,
            tokens().with_types(&types()),
            &mut backend(),
        );
        assert!(w > width);
        assert_eq!(list.items[1].name, options[1]);
        assert_eq!(list.selected, 0);
    }
}

#[test]
fn a_long_dropdown_fits_its_list_row_without_losing_options_or_the_title() {
    let long = "English (international, with a very long keyboard variant description) ".repeat(8);
    let options = vec!["US".to_owned(), long.clone()];
    for scale in [1., 1.25] {
        for width in [400., 800.] {
            let mut previous: Option<Rect> = None;
            for chosen in [0, 1] {
                let view = Node::list_row(
                    "row",
                    ListRow {
                        title: "Keyboard layout".into(),
                        title_style: style(14.),
                        trailing: Some(Node::dropdown(
                            "d",
                            Dropdown {
                                name: "Keyboard layout".into(),
                                options: options.clone(),
                                chosen,
                                action: "layout".into(),
                                disabled: false,
                            },
                        )),
                        ..Default::default()
                    },
                );
                let mut s = laid(&view, (width, 100.), scale);
                let row = rect(&s, "row");
                let trigger = rect(&s, "d");
                let arrow = rect(&s, "d/arrow");
                assert!(row[2] <= width, "row overflow at {scale}: {row:?}");
                assert!(
                    trigger[0] + trigger[2] <= width,
                    "trigger overflow: {trigger:?}"
                );
                assert!(arrow[0] + arrow[2] <= trigger[0] + trigger[2]);
                assert!(trigger[2] <= width / 2. + 1.);
                let title = rect(&s, "row/title");
                assert!(title[2] >= trigger[2] - 1.);
                if let Some(before) = previous {
                    assert!(trigger[2] > before[2]);
                    assert!((trigger[0] + trigger[2] - before[0] - before[2]).abs() <= 1.);
                }
                previous = Some(trigger);
                if chosen == 1 {
                    let text = &s.text().get(&"d/label".into()).unwrap().shown;
                    assert!(
                        text.ends_with('…'),
                        "long trigger was not shortened: {text}"
                    );
                }
                assert_eq!(s.choice(&"d".into()), Some((options.clone(), chosen)));
                let tree = s.semantics(nk_a11y::Node::new(1, nk_a11y::Role::Window, "W"), 2);
                let combo = tree
                    .nodes
                    .values()
                    .find(|n| n.role == nk_a11y::Role::ComboBox)
                    .unwrap();
                assert_eq!(combo.name, "Keyboard layout");
                assert_eq!(tree.nodes[&combo.children[1]].name, long);
            }
        }
    }
}

#[test]
fn a_reader_finds_a_combo_box_holding_its_options_the_chosen_one_selected() {
    let mut s = laid(&speed(&SPEEDS, 1, false), (400., 200.), 1.);
    let tree = s.semantics(nk_a11y::Node::new(1, nk_a11y::Role::Window, "W"), 2);
    let combo = tree
        .nodes
        .values()
        .find(|n| n.role == nk_a11y::Role::ComboBox)
        .expect("a combo box");
    assert_eq!(combo.name, "Speed");
    assert!(combo.states.expandable && !combo.states.expanded);
    let options: Vec<_> = combo.children.iter().map(|id| &tree.nodes[id]).collect();
    assert_eq!(
        options.iter().map(|o| o.name.as_str()).collect::<Vec<_>>(),
        SPEEDS
    );
    assert!(options.iter().all(|o| o.role == nk_a11y::Role::Option));
    assert_eq!(
        options
            .iter()
            .map(|o| o.states.selected)
            .collect::<Vec<_>>(),
        [false, true, false]
    );
    assert_eq!(s.option(combo.children[2]), Some(("d".into(), 2)));
    assert_eq!(s.option_id(&"d".into(), 2), Some(combo.children[2]));
    // Open, it is heard expanded; the ids stay.
    s.set_expanded(Some("d".into()));
    let again = s.semantics(nk_a11y::Node::new(1, nk_a11y::Role::Window, "W"), 2);
    let open = again
        .nodes
        .values()
        .find(|n| n.role == nk_a11y::Role::ComboBox)
        .unwrap();
    assert!(open.states.expanded);
    assert_eq!(open.children, combo.children);
}

#[test]
fn choosing_an_option_reports_only_a_change_and_holds_it_until_the_rebuild() {
    let mut s = laid(&speed(&SPEEDS, 0, false), (400., 200.), 1.);
    let d = Key::from("d");
    assert_eq!(s.value(&d), Some(0.));
    assert_eq!(s.choice(&d), Some((SPEEDS.map(String::from).to_vec(), 0)));
    let a = s.choose(&d, 2).expect("another option");
    assert_eq!((a.key.0.as_str(), a.action.as_str()), ("d", "speed"));
    assert_eq!(s.value(&d), Some(2.));
    assert_eq!(s.choice(&d).unwrap().1, 2, "shown chosen until the rebuild");
    assert!(s.choose(&d, 2).is_none(), "the one it holds");
    assert!(s.choose(&d, 3).is_none(), "no such option");
    assert!(s.choose(&"before".into(), 0).is_none(), "not a dropdown");
    s.layout(
        &speed(&SPEEDS, 1, false),
        (400., 200.),
        1.,
        tokens().with_types(&types()),
        &mut backend(),
        Instant::now(),
    );
    assert_eq!(s.value(&d), Some(1.), "the model's, once rebuilt");
    let mut off = laid(&speed(&SPEEDS, 0, true), (400., 200.), 1.);
    assert!(off.choose(&d, 1).is_none(), "disabled");
}

#[test]
fn enter_space_and_the_arrows_open_a_dropdown_and_a_disabled_one_is_skipped() {
    let mut s = laid(&speed(&SPEEDS, 0, false), (400., 200.), 1.);
    s.key(KeyInput::Tab);
    s.key(KeyInput::Tab);
    assert_eq!(s.focus().map(|k| k.0.as_str()), Some("d"));
    for k in [KeyInput::Activate, KeyInput::Down, KeyInput::Up] {
        let a = s.key(k).expect("opens");
        assert_eq!(a.key.0, "d");
    }
    assert!(s.focus_visible());
    let mut off = laid(&speed(&SPEEDS, 0, true), (400., 200.), 1.);
    off.key(KeyInput::Tab);
    off.key(KeyInput::Tab);
    assert_eq!(off.focus().map(|k| k.0.as_str()), Some("before"));
}

#[test]
fn a_dropdowns_trigger_is_painted_off_glass_and_uses_the_shared_external_ring() {
    let t = tokens();
    let view = |shown: Option<FixedState>| {
        let mut d = Node::dropdown(
            "d",
            Dropdown {
                name: "Speed".into(),
                options: SPEEDS.map(String::from).to_vec(),
                chosen: 0,
                action: "speed".into(),
                disabled: false,
            },
        );
        if let Some(sh) = shown {
            d = d.shown(sh);
        }
        Node::row("r", vec![d])
    };
    let (s, rest) = painted(&view(None), 300, 40);
    let r = rect(&s, "d");
    // Its fill inside the border, nothing Hyalo draws.
    let inside = (r[0] + 5., r[1] + r[3] / 2.);
    assert!(bgra(&rest, 300, inside)[3] > 0, "the trigger's fill");
    let mut s2 = laid(&view(None), (300., 40.), 1.);
    assert!(
        s2.frame(&t, Instant::now()).states.is_empty(),
        "no washes for Hyalo"
    );
    let (_, hover) = painted(&view(Some(FixedState::Hover)), 300, 40);
    assert_ne!(bgra(&rest, 300, inside), bgra(&hover, 300, inside), "hover");
    // Shared ring is beyond a clear 2px gap, leaving the border alone.
    let edge = (r[0] + r[2] + 2., r[1] + r[3] / 2.);
    let (_, ringed) = painted(&view(Some(FixedState::Focus)), 300, 40);
    let ring = bgra(&ringed, 300, edge);
    assert!(ring[0] > 200 && ring[2] < 50, "the accent: {ring:?}");
    assert_eq!(bgra(&rest, 300, edge)[3], 0, "no ring at rest");
}

#[test]
fn a_menu_row_is_lit_in_the_accent_and_the_chosen_one_ticked() {
    let row = |chosen: bool, shown: Option<FixedState>| {
        let mut r = Node::menu_row("m", "Fast", "choose", chosen);
        if let Some(sh) = shown {
            r = r.shown(sh);
        }
        Node::column("c", vec![r])
    };
    let (s, rest) = painted(&row(false, None), 200, 40);
    let r = rect(&s, "m");
    let left = (r[0] + 3., r[1] + r[3] / 2.);
    assert_eq!(bgra(&rest, 200, left)[3], 0, "at rest: nothing under it");
    let (_, lit) = painted(&row(false, Some(FixedState::Hover)), 200, 40);
    let accent = bgra(&lit, 200, left);
    assert!(
        accent[0] > 200 && accent[2] < 50,
        "lit: the accent {accent:?}"
    );
    let (_, pressed) = painted(&row(false, Some(FixedState::Press)), 200, 40);
    let dark = bgra(&pressed, 200, left);
    assert!(dark[0] < accent[0], "pressed: the accent darker {dark:?}");
    // The tick on its stroke's middle point, only when chosen.
    let tick = rect(&s, "m/tick");
    let mid = (
        tick[0] + 9. * tick[2] / 24.,
        tick[1] + 17. * tick[3] / 24. - 0.5,
    );
    let (_, chosen) = painted(&row(true, None), 200, 40);
    assert!(
        bgra(&chosen, 200, mid)[3] > 100,
        "ticked: {:?}",
        bgra(&chosen, 200, mid)
    );
    assert_eq!(bgra(&rest, 200, mid)[3], 0, "not chosen: no tick");
    // A reader hears an option, selected when chosen.
    let mut s = laid(&row(true, None), (200., 40.), 1.);
    let tree = s.semantics(nk_a11y::Node::new(1, nk_a11y::Role::Window, "W"), 2);
    assert!(
        tree.nodes
            .values()
            .any(|n| n.role == nk_a11y::Role::Option && n.name == "Fast")
    );
}

/// A segmented choice of three sizes, `chosen` in the accent, between two buttons.
fn sizes(chosen: usize, disabled: bool) -> Node {
    Node::column(
        "c",
        vec![
            Node::button("before", "Before", "before", style(14.)),
            Node::segmented(
                "g",
                SegmentedControl {
                    name: "Dock size".into(),
                    options: ["Small", "Medium", "Large"].map(String::from).to_vec(),
                    chosen,
                    action: "size".into(),
                    disabled,
                },
            ),
            Node::button("after", "After", "after", style(14.)),
        ],
    )
    .gap(Space::S2)
}

#[test]
fn the_segmented_tokens_are_read_whole_or_refused() {
    let set = json!({"tokens": {"--nidara-text": "#ffffff", "--nidara-accent": "#0088FF",
        "--nidara-accent-fg": "#ffffff", "--nidara-border": "#333333",
        "--nidara-surface": "#222222", "--nidara-surface-hover": "#2a2a2a",
        "--nidara-surface-active": "#303030"}});
    let radii = Radii::from_static(&statics()).unwrap();
    let s = segmented_from(&segmented(), &set, &radii).unwrap();
    assert_eq!(s.inset(), (15., 6., 32.));
    assert_eq!(s.radius, 10., "sm");
    assert_eq!(s.font, (Type::Small, Weight::Medium));
    for k in [
        "radius",
        "fontWeight",
        "hover",
        "selectedColor",
        "selectedPressedBlack",
        "disabledOpacity",
    ] {
        let mut c = segmented();
        c.as_object_mut().unwrap().remove(k);
        assert!(segmented_from(&c, &set, &radii).is_err(), "without {k}");
    }
    let mut c = segmented();
    c["selectedHoverWhite"] = json!(1.5);
    assert!(
        segmented_from(&c, &set, &radii).is_err(),
        "more than all white"
    );
    assert!(segmented_from(&json!(null), &set, &radii).is_err());
}

fn sample_colors() -> Vec<(String, nk_render::Color)> {
    vec![
        ("Red".into(), nk_render::rgba(255, 0, 0, 255)),
        ("Green".into(), nk_render::rgba(0, 255, 0, 255)),
        ("Blue".into(), nk_render::rgba(0, 0, 255, 255)),
    ]
}
fn samples(key: &str, chosen: usize, disabled: bool) -> Node {
    Node::swatches(
        key,
        ColorSwatches {
            name: "Accent colour".into(),
            colors: sample_colors(),
            chosen,
            action: "accent".into(),
            disabled,
        },
    )
}
fn sample_row(chosen: usize, disabled: bool) -> Node {
    Node::row(
        "sw-row",
        vec![
            Node::button("before", "Before", "before", style(14.)),
            samples("sw", chosen, disabled),
            Node::button("after", "After", "after", style(14.)),
        ],
    )
    .gap(Space::S2)
}
#[test]
fn swatch_tokens_are_whole_or_rejected() {
    let all: serde_json::Value =
        serde_json::from_str(include_str!("../../../tokens/choices.json")).unwrap();
    let source = &all["default"]["swatch"];
    let set = json!({"tokens":{"--nidara-text":"#ffffff","--nidara-text-dim":"#999999","--nidara-accent":"#0088ff"}});
    let s = swatch_from(source, &set).unwrap();
    assert_eq!(
        (s.diameter, s.border, s.ring, s.gap, s.disabled_opacity),
        (30., 3., 2., 8., 0.45)
    );
    for key in [
        "diameter",
        "border",
        "ring",
        "gap",
        "selectedColor",
        "hoverColor",
        "disabledOpacity",
    ] {
        let mut c = source.clone();
        c.as_object_mut().unwrap().remove(key);
        assert!(swatch_from(&c, &set).is_err(), "missing {key}");
    }
    for (key, value) in [
        ("diameter", 0.),
        ("border", 15.),
        ("ring", -1.),
        ("gap", 0.),
        ("disabledOpacity", 1.1),
    ] {
        let mut c = source.clone();
        c[key] = json!(value);
        assert!(swatch_from(&c, &set).is_err(), "bad {key}");
    }
    assert!(swatch_from(source, &json!({"tokens":{}})).is_err());
    assert!(swatch_from(&json!(null), &set).is_err());
}
#[test]
fn swatches_measure_diameter_ring_and_gap_from_tokens() {
    let mut t = tokens();
    t.swatch.diameter = 40.;
    t.swatch.ring = 4.;
    t.swatch.gap = 12.;
    let n = Node::swatches(
        "sw",
        ColorSwatches {
            name: "Accent".into(),
            colors: sample_colors(),
            chosen: 0,
            action: "pick".into(),
            disabled: false,
        },
    );
    let mut s = ViewState::new(1000);
    s.layout(
        &n,
        (400., 100.),
        1.,
        t.with_types(&types()),
        &mut backend(),
        Instant::now(),
    );
    let a = rect(&s, "sw/0");
    let b = rect(&s, "sw/1");
    let c = rect(&s, "sw/2");
    assert_eq!((a[2], a[3]), (48., 48.));
    assert_eq!(b[0] - a[0] - a[2], 12.);
    assert_eq!(c[0] - b[0] - b[2], 12.);
}
#[test]
fn swatches_are_one_stop_and_arrows_wrap_inside_their_own_group() {
    let mut s = laid(&sample_row(1, false), (500., 80.), 1.);
    s.key(KeyInput::Tab);
    s.key(KeyInput::Tab);
    assert_eq!(s.focus().map(|k| k.0.as_str()), Some("sw/1"));
    assert_eq!(s.key(KeyInput::Right).unwrap().action, "accent:2");
    assert_eq!(s.key(KeyInput::Right).unwrap().action, "accent:0");
    assert_eq!(s.key(KeyInput::Left).unwrap().action, "accent:2");
    s.key(KeyInput::Tab);
    assert_eq!(s.focus().map(|k| k.0.as_str()), Some("after"));
    s.key(KeyInput::ShiftTab);
    assert_eq!(s.focus().map(|k| k.0.as_str()), Some("sw/1"));
    // Adjacent independent rows, a segment group, and plain radios must not merge.
    let n = Node::column(
        "mixed",
        vec![
            samples("a", 0, false),
            samples("b", 2, false),
            Node::segmented(
                "seg",
                SegmentedControl {
                    name: "Size".into(),
                    options: vec!["Small".into(), "Large".into()],
                    chosen: 1,
                    action: "size".into(),
                    disabled: false,
                },
            ),
            Node::radio_control("plain", "Plain", "plain", true),
        ],
    );
    let mut s = laid(&n, (500., 250.), 1.);
    let mut stops = Vec::new();
    for _ in 0..4 {
        s.key(KeyInput::Tab);
        stops.push(s.focus().unwrap().0.clone());
    }
    assert_eq!(stops, ["a/0", "b/2", "seg/1", "plain"]);
    s.key(KeyInput::ShiftTab);
    assert_eq!(s.key(KeyInput::Right).unwrap().action, "size:0");
    s.key(KeyInput::ShiftTab);
    assert_eq!(s.key(KeyInput::Right).unwrap().key.0, "b/0");
}
#[test]
fn swatches_readers_and_pointer_report_named_radio_choices() {
    let mut s = laid(&sample_row(1, false), (500., 80.), 1.);
    let tree = s.semantics(nk_a11y::Node::new(1, nk_a11y::Role::Window, "W"), 2);
    let radios: Vec<_> = tree
        .nodes
        .values()
        .filter(|n| n.role == nk_a11y::Role::RadioButton)
        .collect();
    assert_eq!(radios.len(), 3);
    assert!(radios.iter().all(|n| n.description == "Accent colour"));
    assert_eq!(
        radios
            .iter()
            .filter(|n| n.states.checked)
            .map(|n| n.name.as_str())
            .collect::<Vec<_>>(),
        ["Green"]
    );
    assert_eq!(
        s.request(&Key::from("sw/2"), true).unwrap().action,
        "accent:2"
    );
    let r = rect(&s, "sw/0");
    s.pointer_motion(r[0] + r[2] / 2., r[1] + r[3] / 2.);
    s.button(true, Instant::now());
    assert_eq!(s.button(false, Instant::now()).unwrap().action, "accent:0");
    let mut off = laid(&sample_row(1, true), (500., 80.), 1.);
    off.key(KeyInput::Tab);
    off.key(KeyInput::Tab);
    assert_eq!(off.focus().map(|k| k.0.as_str()), Some("after"));
    assert!(off.request(&Key::from("sw/2"), true).is_none());
    let tree = off.semantics(nk_a11y::Node::new(1, nk_a11y::Role::Window, "W"), 2);
    assert!(
        tree.nodes
            .values()
            .filter(|n| n.role == nk_a11y::Role::RadioButton)
            .all(|n| n.states.disabled)
    );
}
fn sample_picture(chosen: usize, disabled: bool, shown: Option<FixedState>) -> Node {
    let mut n = samples("sw", chosen, disabled);
    if let Some(shown) = shown {
        n = n.sample_state(0, shown);
    }
    Node::row("picture", vec![n]).padding(Padding::all(Space::S3))
}
#[test]
fn swatches_paint_palette_border_selection_hover_disabled_and_outer_focus() {
    let (s, rest) = painted(&sample_picture(0, false, None), 200, 70);
    let a = rect(&s, "sw/0");
    let b = rect(&s, "sw/1");
    let middle = |r: Rect, dx: f64| (r[0] + dx, r[1] + r[3] / 2.);
    assert_eq!(bgra(&rest, 200, middle(a, a[2] / 2.)), [0, 0, 255, 255]);
    assert_eq!(bgra(&rest, 200, middle(b, b[2] / 2.)), [0, 255, 0, 255]);
    assert_eq!(
        bgra(&rest, 200, middle(a, 1.)),
        [255, 255, 255, 255],
        "outer selection ring"
    );
    assert_eq!(
        bgra(&rest, 200, middle(a, 4.)),
        [255, 255, 255, 255],
        "selection border"
    );
    assert_eq!(
        bgra(&rest, 200, (a[0] + 0.5, a[1] + 0.5))[3],
        0,
        "round corner"
    );
    let (_, plain) = painted(&sample_picture(2, false, None), 200, 70);
    assert_eq!(bgra(&plain, 200, middle(a, 3.))[3], 0);
    let (_, hover) = painted(&sample_picture(2, false, Some(FixedState::Hover)), 200, 70);
    assert!(
        (150..=155).contains(&bgra(&hover, 200, middle(a, 3.))[3]),
        "hover border"
    );
    let (_, off) = painted(&sample_picture(0, true, Some(FixedState::Hover)), 200, 70);
    let alpha = bgra(&off, 200, middle(a, a[2] / 2.))[3];
    assert!((112..=117).contains(&alpha), "disabled fill alpha {alpha}");
    let alpha = bgra(&off, 200, middle(a, 1.))[3];
    assert!(
        (112..=117).contains(&alpha),
        "disabled selection alpha {alpha}"
    );
    let (_, focused) = painted(&sample_picture(0, false, Some(FixedState::Focus)), 200, 70);
    let at = middle(a, -3.);
    assert_eq!(bgra(&rest, 200, at)[3], 0);
    assert!(
        bgra(&focused, 200, at)[3] > 200,
        "focus clears selection band"
    );
    let (_, off_focus) = painted(&sample_picture(0, true, Some(FixedState::Focus)), 200, 70);
    assert_eq!(bgra(&off_focus, 200, at)[3], 0);
    let mut s = laid(&sample_picture(0, false, None), (200., 70.), 1.);
    assert!(
        s.frame(&tokens(), Instant::now()).states.is_empty(),
        "no client glass/washes"
    );
}

#[test]
fn a_segmented_choice_lays_its_segments_side_by_side_as_tall_as_a_button() {
    let s = laid(&sizes(1, false), (400., 200.), 1.);
    let (a, b, c) = (rect(&s, "g/0"), rect(&s, "g/1"), rect(&s, "g/2"));
    assert_eq!((a[3], b[3], c[3]), (32., 32., 32.));
    assert_eq!(b[0], a[0] + a[2], "no gap between segments");
    assert_eq!(c[0], b[0] + b[2]);
    assert!(b[2] > a[2], "each as wide as its label");
    // The label inside the padding.
    let l = rect(&s, "g/1/label");
    assert!(l[0] - b[0] >= 15. - 0.5, "inside its padding");
}

#[test]
fn a_segmented_choice_is_one_tab_stop_the_arrows_move_its_choice_and_a_reader_hears_radios() {
    let mut s = laid(&sizes(1, false), (400., 200.), 1.);
    let focus = |s: &ViewState| s.focus().map(|k| k.0.clone());
    s.key(KeyInput::Tab);
    s.key(KeyInput::Tab);
    assert_eq!(focus(&s).as_deref(), Some("g/1"), "the chosen segment");
    let a = s.key(KeyInput::Right).expect("Right chooses the next");
    assert_eq!((a.key.0.as_str(), a.action.as_str()), ("g/2", "size:2"));
    let a = s.key(KeyInput::Right).expect("and wraps");
    assert_eq!(a.action, "size:0");
    s.key(KeyInput::Tab);
    assert_eq!(
        focus(&s).as_deref(),
        Some("after"),
        "one stop for the group"
    );
    let tree = s.semantics(nk_a11y::Node::new(1, nk_a11y::Role::Window, "W"), 2);
    let mut r: Vec<_> = tree
        .nodes
        .values()
        .filter(|n| n.role == nk_a11y::Role::RadioButton)
        .collect();
    r.sort_by_key(|n| n.name.clone());
    assert_eq!(
        r.iter().map(|n| n.name.as_str()).collect::<Vec<_>>(),
        ["Large", "Medium", "Small"]
    );
    assert!(
        r.iter().all(|n| n.description == "Dock size"),
        "the group's name"
    );
    assert_eq!(
        r.iter().map(|n| n.states.checked).collect::<Vec<_>>(),
        [false, true, false]
    );
    // Two choices in a row, and a radio after them: three groups, three stops.
    let two = Node::column(
        "two",
        vec![
            sizes(0, false),
            Node::segmented(
                "h",
                SegmentedControl {
                    name: "Gaming mode".into(),
                    options: ["Off", "On"].map(String::from).to_vec(),
                    chosen: 1,
                    action: "mode".into(),
                    disabled: false,
                },
            ),
            Node::radio_control("x", "X", "x", true),
        ],
    );
    let mut s = laid(&two, (400., 300.), 1.);
    let mut stops = vec![];
    for _ in 0..5 {
        s.key(KeyInput::Tab);
        stops.push(focus(&s).unwrap());
    }
    assert_eq!(
        stops,
        ["before", "g/0", "after", "h/1", "x"],
        "each group one stop"
    );
    let a = s.key(KeyInput::ShiftTab);
    assert!(a.is_none());
    let a = s.key(KeyInput::Right).expect("Right in the second");
    assert_eq!(a.action, "mode:0", "wraps inside its own group");
    // Disabled, Tab passes it by.
    let mut off = laid(&sizes(1, true), (400., 200.), 1.);
    off.key(KeyInput::Tab);
    off.key(KeyInput::Tab);
    assert_eq!(focus(&off).as_deref(), Some("after"));
}

#[test]
fn a_segmented_choice_is_painted_off_glass_the_chosen_one_in_the_accent() {
    let t = tokens();
    let view = |shown: &[(usize, FixedState)]| {
        let mut n = Node::segmented(
            "g",
            SegmentedControl {
                name: "Dock size".into(),
                options: ["Small", "Medium", "Large"].map(String::from).to_vec(),
                chosen: 1,
                action: "size".into(),
                disabled: false,
            },
        );
        for (index, shown) in shown {
            n = n.sample_state(*index, *shown);
        }
        Node::row("r", vec![n]).padding(Padding::all(Space::S2))
    };
    let (s, rest) = painted(&view(&[]), 400, 60);
    let (a, b, c) = (rect(&s, "g/0"), rect(&s, "g/1"), rect(&s, "g/2"));
    let mid = |r: Rect, dx: f64| (r[0] + dx, r[1] + r[3] / 2.);
    let px = |img: &[u8], at| bgra(img, 400, at);
    let accent = |p: [u8; 4]| p[0] > 200 && p[2] < 50 && p[3] > 200;
    assert!(
        accent(px(&rest, mid(b, 3.))),
        "the chosen segment: {:?}",
        px(&rest, mid(b, 3.))
    );
    assert!(
        !accent(px(&rest, mid(a, 5.))) && px(&rest, mid(a, 5.))[3] > 0,
        "another: its tone"
    );
    assert_ne!(
        px(&rest, mid(c, 0.)),
        px(&rest, mid(c, 5.)),
        "the line after the chosen one"
    );
    // Only the group's ends are rounded.
    assert_eq!(
        px(&rest, (a[0] + 0.5, a[1] + 0.5))[3],
        0,
        "the first's outer corner"
    );
    assert!(
        accent(px(&rest, (b[0] + 0.5, b[1] + 0.5))),
        "a join is square: {:?} at {b:?}",
        px(&rest, (b[0] + 0.5, b[1] + 0.5))
    );
    let mut s2 = laid(&view(&[]), (400., 60.), 1.);
    assert!(
        s2.frame(&t, Instant::now()).states.is_empty(),
        "nothing for Hyalo"
    );
    // Hover and press change the tone, the chosen one's too.
    let (_, hover) = painted(
        &view(&[(0, FixedState::Hover), (1, FixedState::Hover)]),
        400,
        60,
    );
    assert_ne!(px(&rest, mid(a, 5.)), px(&hover, mid(a, 5.)), "hover");
    assert_ne!(
        px(&rest, mid(b, 3.)),
        px(&hover, mid(b, 3.)),
        "the chosen one's hover"
    );
    let (_, press) = painted(&view(&[(1, FixedState::Press)]), 400, 60);
    assert_ne!(
        px(&hover, mid(b, 3.)),
        px(&press, mid(b, 3.)),
        "the chosen one pressed"
    );
    // The ring round the whole control, never over a neighbour of the focused segment
    // (#1156): outside its two ends, and nothing new where the segments join.
    let (_, ringed) = painted(&view(&[(1, FixedState::Focus)]), 400, 60);
    for at in [mid(a, -3.), mid(c, c[2] + 3.)] {
        assert!(
            accent(px(&ringed, at)),
            "ring at {at:?}: {:?}",
            px(&ringed, at)
        );
        assert!(!accent(px(&rest, at)), "no ring at rest");
    }
    for at in [mid(b, -3.), mid(b, b[2] + 3.)] {
        assert_eq!(
            px(&ringed, at),
            px(&rest, at),
            "no ring over a neighbour at {at:?}"
        );
    }
}

#[test]
fn component_bodies_rebuild_from_the_look_without_changing_the_declaration() {
    let n = Node::segmented(
        "late",
        SegmentedControl {
            name: "Late".into(),
            options: vec!["One".into(), "Two".into()],
            chosen: 0,
            action: "choose".into(),
            disabled: false,
        },
    );
    let before = serde_json::to_value(&n).unwrap();
    let mut s = ViewState::new(1000);
    let mut t = tokens();
    let ts = types();
    let now = Instant::now();
    s.layout(&n, (400., 80.), 1., t.with_types(&ts), &mut backend(), now);
    let first = rect(&s, "late/0");
    t.segmented.padding_x += 11.;
    s.layout(&n, (400., 80.), 1., t.with_types(&ts), &mut backend(), now);
    assert_eq!(rect(&s, "late/0")[2], first[2] + 22.);
    assert_eq!(serde_json::to_value(&n).unwrap(), before);
    assert!(
        s.placed()
            .iter()
            .any(|p| p.key == Key::from("late/0/label"))
    );
}

#[test]
fn changing_a_component_type_at_the_same_key_does_not_inherit_its_animation() {
    let mut s = laid(&Node::switch("part", false), (60., 30.), 1.);
    let now = Instant::now();
    s.layout(
        &Node::switch("part", true),
        (60., 30.),
        1.,
        tokens().with_types(&types()),
        &mut backend(),
        now,
    );
    assert!(s.animating());
    s.layout(
        &Node::check("part", true),
        (60., 30.),
        1.,
        tokens().with_types(&types()),
        &mut backend(),
        now,
    );
    assert_eq!(placed(&s, "part").progress, Some(1.));
    assert!(!s.animating());
}

#[test]
fn component_input_routes_pointer_keys_and_reader_without_changing_activation() {
    let n = Node::button("route", "Run", "go", style(14.));
    let mut s = laid(&n, (120., 40.), 1.);
    let now = Instant::now();
    s.pointer_motion(10., 10.);
    assert!(s.button(true, now).is_none());
    assert_eq!(s.button(false, now).unwrap().action, "go");
    s.key(KeyInput::Tab);
    assert_eq!(s.key(KeyInput::Activate).unwrap().action, "go");
    assert_eq!(s.request(&"route".into(), true).unwrap().action, "go");
    s.layout(
        &n.enabled(false),
        (120., 40.),
        1.,
        tokens().with_types(&types()),
        &mut backend(),
        now,
    );
    assert!(s.key(KeyInput::Activate).is_none());
    assert!(s.request(&"route".into(), true).is_none());
}

#[test]
fn adjacent_segmented_groups_do_not_join() {
    let group = |key: &str, chosen| {
        Node::segmented(
            key,
            SegmentedControl {
                name: key.into(),
                options: vec!["A".into(), "B".into()],
                chosen,
                action: key.into(),
                disabled: false,
            },
        )
    };
    let n = Node::column("two", vec![group("first", 0), group("second", 1)]);
    let mut s = laid(&n, (400., 120.), 1.);
    s.key(KeyInput::Tab);
    assert_eq!(s.focus(), Some(&"first/0".into()));
    s.key(KeyInput::Tab);
    assert_eq!(s.focus(), Some(&"second/1".into()));
    assert_eq!(s.key(KeyInput::Right).unwrap().action, "second:0");
    s.key(KeyInput::ShiftTab);
    assert_eq!(s.focus(), Some(&"first/0".into()));
    assert_eq!(s.key(KeyInput::Left).unwrap().action, "first:1");
}

#[test]
fn a_component_rebuild_uses_the_new_type_scale_with_the_same_tokens() {
    let n = Node::segmented(
        "type",
        SegmentedControl {
            name: "Size".into(),
            options: vec!["Wide label".into()],
            chosen: 0,
            action: "size".into(),
            disabled: false,
        },
    );
    let mut s = laid(&n, (600., 120.), 1.);
    let first = rect(&s, "type/0/label");
    s.layout(
        &n,
        (600., 120.),
        1.,
        tokens().with_types(&types_with(24.)),
        &mut backend(),
        Instant::now(),
    );
    let next = rect(&s, "type/0/label");
    assert!(
        next[2] > first[2] && next[3] > first[3],
        "body text must use the rebuilt type scale"
    );
}

#[test]
fn a_press_composes_typed_value_capture_and_redraw_and_a_hold_survives_rebuild() {
    let n = || Node::slider("capture", "Volume", "volume", Slider::new(0., 100., 1., 0.));
    let mut s = laid(&n(), (120., 32.), 1.);
    let now = Instant::now();
    s.pointer_motion(90., 16.);
    let pressed = s.button(true, now).expect("the press changes the value");
    assert_eq!(s.captured(), Some(&Key::from("capture")));
    assert_eq!(
        pressed.value.as_ref().and_then(Value::number),
        s.value(&"capture".into())
    );
    assert!(
        s.animating(),
        "the value change schedules its redraw as well as capture"
    );
    let held = s.value(&"capture".into());
    s.layout(
        &n(),
        (120., 32.),
        1.,
        tokens().with_types(&types()),
        &mut backend(),
        now,
    );
    assert_eq!(
        s.value(&"capture".into()),
        held,
        "a model echo must not end the hold"
    );
    assert!(s.pointer_motion(1000., 16.));
    assert_eq!(s.slid().unwrap().value, Some(Value::Number(100.)));
    let released = s
        .button(false, now)
        .expect("capture releases even beyond the control");
    assert_eq!(released.value, Some(Value::Number(100.)));
    assert!(s.captured().is_none());
}

#[test]
fn capture_is_cancelled_on_disable_disappearance_and_component_type_change() {
    for change in 0..3 {
        let control = |value| {
            Node::slider(
                "owner",
                "Volume",
                "volume",
                Slider::new(0., 100., 1., value),
            )
        };
        let mut s = laid(&control(0.), (120., 32.), 1.);
        let now = Instant::now();
        s.pointer_motion(90., 16.);
        s.button(true, now);
        s.pointer_motion(100., 16.);
        assert!(s.captured().is_some());
        let replacement = match change {
            0 => control(12.).enabled(false),
            1 => Node::spacer("empty"),
            _ => Node::button("owner", "Other", "other", style(14.)),
        };
        s.layout(
            &replacement,
            (120., 32.),
            1.,
            tokens().with_types(&types()),
            &mut backend(),
            now,
        );
        assert!(s.captured().is_none(), "stale capture: case {change}");
        assert!(s.slid().is_none(), "cancel drops the pending drag report");
        if change == 0 {
            assert_eq!(
                s.value(&"owner".into()),
                Some(12.),
                "cancel tells the component to drop its hold"
            );
        }
        assert!(
            s.button(false, now).is_none(),
            "a stale release must not activate the replacement"
        );
        s.layout(
            &control(7.),
            (120., 32.),
            1.,
            tokens().with_types(&types()),
            &mut backend(),
            now,
        );
        assert_eq!(s.value(&"owner".into()), Some(7.));
    }
}

#[test]
fn a_list_request_is_generic_and_revalidated_at_the_host_boundary() {
    #[derive(Default)]
    struct TestHost {
        requests: Vec<HostRequest>,
    }
    impl crate::components::RequestSink for TestHost {
        fn request(&mut self, request: HostRequest) {
            self.requests.push(request);
        }
    }
    let view = || {
        Node::dropdown(
            "list",
            Dropdown {
                name: "Speed".into(),
                options: vec!["Slow".into(), "Fast".into()],
                chosen: 1,
                action: "speed".into(),
                disabled: false,
            },
        )
    };
    let mut s = laid(&view(), (240., 64.), 1.);
    let owner = Key::from("list");
    let now = Instant::now();
    let activated = s.request(&owner, true).unwrap();
    assert_eq!(activated.value, Some(Value::Index(1)));
    let mut host = TestHost::default();
    for request in s.take_host_requests() {
        host.request(request);
    }
    assert_eq!(host.requests.len(), 1);
    let HostRequest::OpenList {
        owner: receiver,
        list,
    } = host.requests.pop().unwrap()
    else {
        panic!("expected list request");
    };
    assert_eq!(receiver, owner);
    assert_eq!(
        list.items
            .iter()
            .map(|i| (&*i.name, &i.value))
            .collect::<Vec<_>>(),
        [("Slow", &Value::Index(0)), ("Fast", &Value::Index(1))]
    );
    assert_eq!(list.selected, 1);
    assert!(s.resolve_list(&owner, &list).is_some());
    let mut t = tokens();
    t.dropdown.menu.radius += 3.;
    s.layout(
        &view(),
        (240., 64.),
        1.,
        t.with_types(&types()),
        &mut backend(),
        now,
    );
    assert_eq!(
        s.resolve_list(&owner, &list).unwrap().radius,
        t.dropdown.menu.radius,
        "the host receives current presentation"
    );
    s.layout(
        &view().enabled(false),
        (240., 64.),
        1.,
        t.with_types(&types()),
        &mut backend(),
        now,
    );
    assert!(s.resolve_list(&owner, &list).is_none(), "disabled owner");
    s.layout(
        &Node::spacer("empty"),
        (240., 64.),
        1.,
        t.with_types(&types()),
        &mut backend(),
        now,
    );
    assert!(s.resolve_list(&owner, &list).is_none(), "absent owner");
    let changed = Node::dropdown(
        "list",
        Dropdown {
            name: "New".into(),
            options: vec!["Other".into()],
            chosen: 0,
            action: "other".into(),
            disabled: false,
        },
    );
    s.layout(
        &changed,
        (240., 64.),
        1.,
        t.with_types(&types()),
        &mut backend(),
        now,
    );
    assert!(
        s.resolve_list(&owner, &list).is_none(),
        "the list data changed before the host answered"
    );
}

#[test]
fn stale_semantic_items_cannot_target_a_new_component_at_the_same_key() {
    let view = Node::dropdown(
        "owner",
        Dropdown {
            name: "Speed".into(),
            options: vec!["Slow".into(), "Fast".into()],
            chosen: 0,
            action: "speed".into(),
            disabled: false,
        },
    );
    let mut s = laid(&view, (200., 50.), 1.);
    s.semantics(nk_a11y::Node::new(1, nk_a11y::Role::Window, "W"), 2);
    let id = s.option_id(&"owner".into(), 1).unwrap();
    assert!(s.option(id).is_some());
    let replacement = Node::button("owner", "Other", "other", style(14.));
    s.layout(
        &replacement,
        (200., 50.),
        1.,
        tokens().with_types(&types()),
        &mut backend(),
        Instant::now(),
    );
    assert!(s.option(id).is_none());
    assert!(
        s.semantic_value_id(&"owner".into(), &Value::Index(1))
            .is_none()
    );
}

#[test]
fn an_application_payload_and_pending_reader_values_are_reported_without_action_parsing() {
    let control = Node::radio_control("radio", "Large", "size:2", true).value(Value::Index(2));
    let mut s = laid(&control, (40., 40.), 1.);
    s.key(KeyInput::Tab);
    assert_eq!(
        s.key(KeyInput::Activate).unwrap().value,
        Some(Value::Index(2))
    );
    let n = Node::slider("range", "Volume", "volume", Slider::new(0., 100., 5., 10.));
    s.layout(
        &n,
        (160., 40.),
        1.,
        tokens().with_types(&types()),
        &mut backend(),
        Instant::now(),
    );
    assert_eq!(
        s.request_value(&"range".into(), 73.).unwrap().value,
        Some(Value::Number(75.))
    );
    assert_eq!(s.value(&"range".into()), Some(75.));
    s.layout(
        &n,
        (160., 40.),
        1.,
        tokens().with_types(&types()),
        &mut backend(),
        Instant::now(),
    );
    assert_eq!(
        s.value(&"range".into()),
        Some(10.),
        "pending input resets on the model rebuild, as before"
    );
}

#[test]
#[should_panic(expected = "an activatable row is the control")]
fn an_activatable_list_row_still_refuses_a_composed_child_with_controls() {
    Node::list_row(
        "row",
        ListRow {
            title: "Size".into(),
            action: Some("open".into()),
            trailing: Some(Node::segmented(
                "groups",
                SegmentedControl {
                    name: "Size".into(),
                    options: vec!["Small".into()],
                    chosen: 0,
                    action: "size".into(),
                    disabled: false,
                },
            )),
            ..ListRow::default()
        },
    );
}

#[test]
fn a_slider_minimum_height_rounds_up_before_its_column_is_placed() {
    let view = Node::column(
        "stack",
        vec![
            Node::slider("first", "First", "first", Slider::new(0., 100., 1., 0.)),
            Node::slider("second", "Second", "second", Slider::new(0., 100., 1., 0.)),
        ],
    );
    let s = laid(&view, (200., 100.), 1.25);
    assert_eq!(
        rect(&s, "first")[3],
        18.4,
        "23 device pixels, the legacy slider minimum"
    );
    assert_eq!(
        rect(&s, "second")[1],
        18.4,
        "minimums round before siblings accumulate their positions"
    );
    assert_eq!(
        rect(&s, "second")[3],
        18.4,
        "both siblings keep the full 23 device pixels"
    );
}

#[test]
fn marks_do_not_request_a_second_surface_wash() {
    for mark in [
        Node::check_control("mark", "Check", "check", false),
        Node::radio_control("mark", "Radio", "radio", false),
    ] {
        let view = Node::pane(
            "pane",
            Corner::Token(Radius::Lg),
            mark.shown(FixedState::Hover),
        );
        let mut s = laid(&view, (100., 40.), 1.);
        assert!(
            s.frame(&tokens(), Instant::now()).states.is_empty(),
            "the mark paints its hover; no underlying surface wash"
        );
    }
}

#[test]
fn a_display_field_paints_the_owner_selection_and_caret_without_editing_its_text() {
    let mut s = laid(&field_view("  ", 2, 0, false), (360., 100.), 1.);
    let key = Key::from("pw");
    s.request(&key, false);
    s.hide_ring();
    let caret = s.caret(&key).unwrap();
    let selection = s.selection(&key)[0];
    let mut c = nk_render::Canvas::new(360, 100, 1.);
    s.frame(&tokens(), Instant::now());
    s.paint(
        &mut c,
        tokens().with_types(&types()),
        &mut |_, _| None,
        None,
    )
    .unwrap();
    let pixels = c.finish();
    let at = (
        selection[0] + selection[2] / 2.,
        selection[1] + selection[3] / 2.,
    );
    let selected = bgra(&pixels, 360, at);
    assert!(
        (65..85).contains(&selected[3]) && selected[0] > selected[2],
        "selection is the translucent accent: {selected:?}"
    );
    let y = caret[1] + caret[3] / 2.;
    let alpha = [caret[0].floor(), caret[0].ceil()]
        .into_iter()
        .map(|x| bgra(&pixels, 360, (x, y))[3])
        .max()
        .unwrap();
    assert!(alpha > 100, "the owner caret is painted: {alpha}");
    assert_eq!(s.text().get(&Key::from("pw/text")).unwrap().shown, "  ");
}

#[test]
fn row_and_tile_sliders_paint_their_track_thumb_and_fill() {
    let (_, row) = painted(
        &Node::slider("slider", "Volume", "volume", Slider::new(0., 100., 1., 50.)),
        200,
        40,
    );
    assert_eq!(
        bgra(&row, 200, (100., 20.)),
        [255, 255, 255, 255],
        "the native thumb"
    );
    let filled = bgra(&row, 200, (50., 20.));
    let rest = bgra(&row, 200, (180., 20.));
    assert!(
        filled[3] > 200 && rest[3] < 60,
        "filled track versus rest: {filled:?} {rest:?}"
    );
    let (_, tile) = painted(
        &Node::slider(
            "tile",
            "Volume",
            "volume",
            Slider::new(0., 100., 1., 50.).fill(),
        ),
        100,
        100,
    );
    assert!(
        bgra(&tile, 100, (50., 75.))[3] > 200,
        "the tile fills upwards"
    );
    assert_eq!(
        bgra(&tile, 100, (50., 25.))[3],
        0,
        "the unfilled tile stays clear"
    );
}

#[test]
fn semantic_keys_bind_the_actual_component_role_and_retire_old_bindings() {
    let owner = Key::from("pw");
    let root = || nk_a11y::Node::new(1, nk_a11y::Role::Window, "W");
    let mut s = laid(&field_view("●●●", 9, 9, true), (360., 100.), 1.);
    let tree = s.semantics(root(), 2);
    let password = tree
        .nodes
        .values()
        .find(|n| n.role == nk_a11y::Role::Password)
        .unwrap()
        .id;
    assert_eq!(
        s.semantic_keys().get(&password),
        Some(&owner),
        "requests use the actual role published by the component"
    );
    s.layout(
        &field_view("abc", 3, 3, false),
        (360., 100.),
        1.,
        tokens().with_types(&types()),
        &mut backend(),
        Instant::now(),
    );
    let tree = s.semantics(root(), 2);
    let text = tree
        .nodes
        .values()
        .find(|n| n.role == nk_a11y::Role::TextInput)
        .unwrap()
        .id;
    assert_ne!(text, password);
    assert_eq!(s.semantic_keys().get(&text), Some(&owner));
    assert!(
        !s.semantic_keys().contains_key(&password),
        "only the current publication binds requests"
    );
    let replacement = Node::button("pw", "Other", "other", style(14.));
    s.layout(
        &replacement,
        (360., 100.),
        1.,
        tokens().with_types(&types()),
        &mut backend(),
        Instant::now(),
    );
    assert!(
        !s.semantic_keys().contains_key(&text),
        "a queued request cannot bind a new component before publication"
    );
}

fn disclosure(open: bool) -> Node {
    crate::Expander::new("detail", "Advanced", "detail-toggle", open)
        .child(Node::button("detail-child", "Child", "child", style(14.)))
        .into()
}
#[test]
fn disclosure_header_uses_settings_measures_and_clicks_across_the_whole_row() {
    for scale in [1., 1.25] {
        let mut s = laid(&disclosure(false), (360., 200.), scale);
        let r = rect(&s, "detail/header");
        assert_eq!(r[3], 48.);
        assert_eq!(rect(&s, "detail/header/body")[0], 12.);
        assert_eq!(rect(&s, "detail/header/chevron")[2], 16.);
        for x in [r[0] + 1., r[0] + r[2] / 2., r[0] + r[2] - 1.] {
            s.pointer_motion(x, r[1] + r[3] / 2.);
            assert!(s.button(true, Instant::now()).is_none());
            let a = s
                .button(false, Instant::now())
                .expect("whole header activates");
            assert_eq!(a.action, "detail-toggle");
            assert!(matches!(a.value, Some(Value::Bool(_))));
        }
    }
}
#[test]
fn disclosure_reports_pending_expansion_to_the_model_and_reader_until_rebuild() {
    let mut s = laid(&disclosure(false), (360., 200.), 1.);
    s.key(KeyInput::Tab);
    let a = s.key(KeyInput::Activate).unwrap();
    assert_eq!(a.value, Some(Value::Bool(true)));
    let tree = s.semantics(nk_a11y::Node::new(1, nk_a11y::Role::Window, "W"), 2);
    let header = tree.nodes.values().find(|n| n.name == "Advanced").unwrap();
    assert_eq!(header.role, nk_a11y::Role::ToggleButton);
    assert!(header.states.expandable && header.states.expanded);
    assert_eq!(
        s.semantic_keys().get(&header.id),
        Some(&Key::from("detail/header"))
    );
    assert_eq!(
        s.key(KeyInput::Activate).unwrap().value,
        Some(Value::Bool(false))
    );
    assert_eq!(
        s.respond(
            &"detail/header".into(),
            crate::components::Request::Expanded(true)
        )
        .unwrap()
        .value,
        Some(Value::Bool(true))
    );
    s.layout(
        &disclosure(false),
        (360., 200.),
        1.,
        tokens().with_types(&types()),
        &mut backend(),
        Instant::now(),
    );
    assert_eq!(
        s.typed_value(&"detail/header".into()),
        Some(Value::Bool(false)),
        "the owner model remains authoritative"
    );
}
#[test]
fn disclosure_reports_activation_from_default_response_enter_and_reader() {
    let mut s = laid(&disclosure(false), (360., 200.), 1.);
    let key = Key::from("detail/header");

    assert_eq!(s.enter(), (false, None));
    s.request(&key, false);
    let (handled, activation) = s.enter();
    assert!(handled);
    assert_eq!(activation.unwrap().value, Some(Value::Bool(true)));

    let activation = s.request(&key, true).unwrap();
    assert_eq!(activation.key, key);
    assert_eq!(activation.value, Some(Value::Bool(false)));
}

#[test]
fn disclosure_closed_content_leaves_the_reader_and_tab_order() {
    let root = || nk_a11y::Node::new(1, nk_a11y::Role::Window, "W");
    for expanded in [false, true] {
        let mut s = laid(&disclosure(expanded), (360., 200.), 1.);
        let tree = s.semantics(root(), 2);
        assert_eq!(tree.nodes.values().any(|n| n.name == "Child"), expanded);
        s.key(KeyInput::Tab);
        assert_eq!(s.focus(), Some(&Key::from("detail/header")));
        s.key(KeyInput::Tab);
        assert_eq!(
            s.focus(),
            Some(&Key::from(if expanded {
                "detail-child"
            } else {
                "detail/header"
            }))
        );
    }
    let header = crate::components::Disclosure {
        label: "Disabled".into(),
        expanded: false,
    }
    .header("disabled", "toggle")
    .enabled(false);
    let mut s = laid(&header, (360., 60.), 1.);
    s.pointer_motion(100., 24.);
    s.button(true, Instant::now());
    assert!(s.button(false, Instant::now()).is_none());
    assert!(
        s.respond(&"disabled".into(), crate::components::Request::Activate)
            .is_none()
    );
    let tree = s.semantics(root(), 2);
    assert!(
        tree.nodes
            .values()
            .find(|n| n.name == "Disabled")
            .unwrap()
            .states
            .disabled
    );
}
#[test]
fn disclosure_chevron_and_reveal_share_generic_motion_and_stop_with_reduced_motion() {
    let t = tokens();
    let ty = types();
    let mut b = backend();
    let now = Instant::now();
    let mut s = ViewState::new(1000);
    s.layout(
        &disclosure(false),
        (360., 200.),
        1.25,
        t.with_types(&ty),
        &mut b,
        now,
    );
    s.layout(
        &disclosure(true),
        (360., 200.),
        1.25,
        t.with_types(&ty),
        &mut b,
        now,
    );
    s.tick(t.with_types(&ty), &mut b, now + t.motion.base / 2);
    let p = placed(&s, "detail/header").progress.unwrap();
    assert!(p > 0. && p < 1.);
    let content = rect(&s, "detail/content")[3];
    assert!(content > 0. && content < rect(&s, "detail-child")[3]);
    s.set_reduced_motion(true);
    s.tick(t.with_types(&ty), &mut b, now + t.motion.base / 2);
    assert_eq!(placed(&s, "detail/header").progress, Some(1.));
    assert_eq!(rect(&s, "detail/content")[3], rect(&s, "detail-child")[3]);
    assert!(!s.animating());
    s.layout(
        &disclosure(false),
        (360., 200.),
        1.25,
        t.with_types(&ty),
        &mut b,
        now + t.motion.base,
    );
    assert_eq!(placed(&s, "detail/header").progress, Some(0.));
    assert_eq!(rect(&s, "detail/content")[3], 0.);
}
#[test]
fn disclosure_chevron_paints_the_settings_icon_and_changes_orientation() {
    let h = |open| {
        crate::components::Disclosure {
            label: String::new(),
            expanded: open,
        }
        .header("header", "toggle")
    };
    let (_, closed) = painted(&h(false), 120, 48);
    let (_, open) = painted(&h(true), 120, 48);
    assert_ne!(closed, open);
    // nd-pan-end's tip is (15,12) at 16/24, centred at (100,24).
    assert!(bgra(&closed, 120, (98., 20.))[3] > 0);
    assert_eq!(bgra(&open, 120, (98., 20.))[3], 0);
    assert!(bgra(&open, 120, (96., 22.))[3] > 0);
    assert_eq!(bgra(&closed, 120, (96., 22.))[3], 0);
    let (_, hovered) = painted(&h(false).shown(FixedState::Hover), 120, 48);
    assert!(
        bgra(&hovered, 120, (2., 24.))[3] > 0,
        "the whole row is lit"
    );
    assert_eq!(bgra(&closed, 120, (2., 24.))[3], 0);
    // At an activatable list row's corner, not square (#1156).
    assert_eq!(bgra(&hovered, 120, (0., 0.))[3], 0, "its corner is rounded");
}
#[test]
fn disclosure_tokens_are_shared_settings_exports_without_fallbacks() {
    let rows: serde_json::Value =
        serde_json::from_str(include_str!("../../../tokens/rows.json")).unwrap();
    let mut c = json!({"rows":rows["default"], "common":{"padding":12}, "list":{"highlight":{"hoverOpacity":0.08}}});
    let statics = json!({"ts":{"ROW_HEIGHT":{"single":48}}});
    let t = disclosure_from(&c, &statics).unwrap();
    assert_eq!(
        (t.padding, t.height, t.icon_size, t.stroke, t.view_box),
        (12., 48., 16., 2., 24.)
    );
    assert_eq!(t.points, [(9., 18.), (15., 12.), (9., 6.)]);
    c["rows"]["disclosure"]["iconSize"] = json!(0);
    assert!(disclosure_from(&c, &statics).is_err());
    c["rows"]["disclosure"]["iconSize"] = json!(16);
    c["rows"]["disclosure"]["chevron"]["closedPoints"][0] = json!([999, 6]);
    assert!(disclosure_from(&c, &statics).is_err());
}

#[test]
fn disclosure_endpoints_match_settings_chevron_vectors_at_both_scales() {
    for scale in [1., 1.25] {
        for (open, svg) in [
            (
                false,
                include_bytes!("../../../../ui/lib/nidara-kit/assets/nd-pan-end-symbolic.svg")
                    .as_slice(),
            ),
            (
                true,
                include_bytes!("../../../../ui/lib/nidara-kit/assets/nd-pan-down-symbolic.svg")
                    .as_slice(),
            ),
        ] {
            let t = tokens();
            let header = crate::components::Disclosure {
                label: String::new(),
                expanded: open,
            }
            .header("header", "toggle");
            let s = laid(&header, (120., 48.), scale);
            let (w, h) = ((120. * scale) as u16, (48. * scale) as u16);
            let mut actual = nk_render::Canvas::new(w, h, scale);
            s.paint(
                &mut actual,
                t.with_types(&types()),
                &mut |_: &str, _: f64| None,
                None,
            )
            .unwrap();
            let mut reference = nk_render::Canvas::new(w, h, scale);
            let icon = nk_icons::Icon::parse(svg).unwrap();
            reference.icon(
                &icon,
                nk_text::Rect {
                    x: 92.,
                    y: 16.,
                    width: 16.,
                    height: 16.,
                },
                t.look.primary,
            );
            assert_eq!(
                actual.finish(),
                reference.finish(),
                "Settings endpoint: scale={scale}, expanded={open}"
            );
        }
    }
}

#[test]
fn modal_enter_leaves_plain_field_unhandled_but_preserves_composition_and_submit() {
    use crate::components::EditableField;
    let field = || EditableField::new("draft").node("name", "Name", "changed");
    let mut state = laid(&field(), (320., 100.), 1.);
    state.request(&"name".into(), false);
    assert_eq!(state.enter(), (false, None));
    state.ime(&nk_wayland::ImeBatch {
        preedit: Some(("語".into(), 3, 3)),
        ..Default::default()
    });
    assert!(state.enter().0, "composition cannot submit the dialog");
    let mut editor = EditableField::new("draft");
    editor.submit = Some("own-submit".into());
    let mut state = laid(&editor.node("name", "Name", "changed"), (320., 100.), 1.);
    state.request(&"name".into(), false);
    let (handled, action) = state.enter();
    assert!(handled);
    assert_eq!(action.unwrap().action, "own-submit");
}

#[test]
fn modal_focus_lease_requires_the_same_shown_enabled_component_instance() {
    let control = || Node::button("launch", "Open", "open", style(14.));
    let mut state = laid(&control(), (320., 100.), 1.);
    state.request(&"launch".into(), false);
    let lease = state.focus_lease(&"launch".into()).unwrap();
    let update = |state: &mut ViewState, node: Node| {
        state.layout(
            &node,
            (320., 100.),
            1.,
            tokens().with_types(&types()),
            &mut backend(),
            Instant::now(),
        );
    };
    update(&mut state, control());
    assert!(state.restore_focus(&lease));
    update(&mut state, control().enabled(false));
    assert!(!state.restore_focus(&lease));
    update(&mut state, Node::spacer("launch"));
    assert!(!state.restore_focus(&lease));
    assert!(state.focus_lease(&"launch".into()).is_none());
    update(&mut state, Node::spacer("gone"));
    assert!(!state.restore_focus(&lease));
    update(&mut state, control());
    assert!(
        !state.restore_focus(&lease),
        "a recycled key is a new component"
    );
}

#[test]
fn a_launcher_scrolled_out_of_view_still_holds_a_modal_lease_and_comes_back() {
    let page = |open| {
        let mut rows: Vec<Node> = (0..10)
            .map(|i| card(&format!("c{i}"), "Body", Align::FirstLine))
            .collect();
        rows.push(Node::button("launch", "Open", "open", style(14.)));
        rows.push(Node::reveal(
            "more",
            open,
            Node::button("hidden", "More", "more", style(14.)),
        ));
        feed_of(rows)
    };
    let mut state = laid(&page(false), (360., 200.), 1.);
    assert!(
        placed(&state, "launch").visible().is_none(),
        "below the fold"
    );
    // Activated through accessibility, nothing scrolled it into view first.
    let lease = state
        .focus_lease(&"launch".into())
        .expect("still on the page");
    assert!(state.restore_focus(&lease));
    assert_eq!(state.focus(), Some(&"launch".into()));
    assert!(offset(&state) > 0., "focus scrolls it back");
    assert!(
        state.focus_lease(&"hidden".into()).is_none(),
        "a closed reveal hides it"
    );
}

#[test]
fn an_entry_at_the_end_of_a_row_keeps_a_field_s_width() {
    let row = |field: Node| {
        Node::row("row", vec![Node::text("label", "Name", style(14.)), field])
            .align(crate::Align::Center)
    };
    let entry = laid(
        &row(crate::Entry::new("f", "Name", "edit", "").into()),
        (400., 100.),
        1.,
    );
    let [_, _, w, h] = rect(&entry, "f");
    assert_eq!(w, 5. * h, "empty, it is not folded to its padding");
    let password = laid(
        &row(crate::PasswordEntry::new("f", "Name", "edit").into()),
        (400., 100.),
        1.,
    );
    assert_eq!(rect(&password, "f")[2], w, "as wide as a password field");
    let bare = laid(
        &row(crate::Entry::new("f", "Name", "edit", "").bare().into()),
        (400., 100.),
        1.,
    );
    assert!(
        rect(&bare, "f")[2] < w,
        "a bare one is sized by what frames it"
    );
}

#[test]
fn keyed_list_box_marks_the_model_key_and_reports_it_even_with_duplicate_labels() {
    let active = Key::from("a/b");
    let list = |keys: &[&str]| {
        crate::ListBox::with_keys(
            "notes",
            "Notes",
            "choose",
            keys.iter()
                .map(|&key| (key.into(), crate::ListBoxOption::new("Ideas")))
                .collect(),
            style(14.),
            Some(&active),
        )
        .into()
    };
    let marked = |view: &mut ViewState| {
        let tree = view.semantics(nk_a11y::Node::new(1, nk_a11y::Role::Window, "Pilot"), 2);
        let list = tree
            .nodes
            .values()
            .find(|node| node.role == nk_a11y::Role::ListBox)
            .unwrap();
        list.children
            .iter()
            .map(|id| tree.nodes[id].states.selected)
            .collect::<Vec<_>>()
    };
    let mut view = laid(&list(&["a%2Fb", "a/b"]), (400., 200.), 1.);
    assert_eq!(marked(&mut view), [false, true]);
    view.key(KeyInput::Tab);
    let action = view.key(KeyInput::Activate).unwrap();
    assert_eq!(action.value, Some(Value::Text("a/b".into())));

    let mut hidden = laid(&list(&["a%2Fb"]), (400., 200.), 1.);
    assert_eq!(marked(&mut hidden), [false]);
    let mut reordered = laid(&list(&["a/b", "a%2Fb"]), (400., 200.), 1.);
    assert_eq!(marked(&mut reordered), [true, false]);
}

#[test]
fn list_box_moves_focus_before_activating_and_publishes_one_selected_row() {
    let list = |selected| {
        crate::ListBox::new(
            "profiles",
            "Power profile",
            "choose",
            ["Performance", "Balanced", "Power Saver"]
                .into_iter()
                .map(crate::ListBoxOption::new)
                .collect(),
            style(14.),
        )
        .selected(Some(selected))
        .into()
    };
    let selected_names = |view: &mut ViewState| {
        use nk_a11y::Role;
        let tree = view.semantics(nk_a11y::Node::new(1, Role::Window, "Settings"), 2);
        let list = tree
            .nodes
            .values()
            .find(|n| n.role == Role::ListBox)
            .unwrap();
        assert_eq!(list.children.len(), 3);
        assert!(
            list.children
                .iter()
                .all(|id| tree.nodes[id].role == Role::Option)
        );
        tree.selected_children(list.id)
            .iter()
            .map(|id| tree.nodes[id].name.clone())
            .collect::<Vec<_>>()
    };
    let mut view = laid(&list(1), (400., 200.), 1.);
    view.key(KeyInput::Tab);
    assert_eq!(view.focus(), Some(&Key::from("profiles/1")));
    assert!(view.key(KeyInput::Down).is_none());
    assert_eq!(view.focus(), Some(&Key::from("profiles/2")));
    assert_eq!(selected_names(&mut view), ["Balanced"]);
    let action = view.key(KeyInput::Activate).unwrap();
    assert_eq!(action.action, "choose");
    let Some(Value::Index(index)) = action.value else {
        panic!("expected a row index")
    };
    assert_eq!(index, 2);
    let mut rebuilt = laid(&list(index), (400., 200.), 1.);
    assert_eq!(selected_names(&mut rebuilt), ["Power Saver"]);
}

/// An option the list cannot give now (a projection this machine lacks) is in the list, dimmed
/// and named unavailable, and the arrows pass over it.
#[test]
fn a_list_box_option_that_cannot_be_chosen_is_skipped_and_named_so() {
    let list: Node = crate::ListBox::new(
        "projection",
        "Projection",
        "choose",
        vec![
            crate::ListBoxOption::new("Internal only"),
            crate::ListBoxOption::new("Duplicate").enabled(false),
            crate::ListBoxOption::new("Extend"),
        ],
        style(14.),
    )
    .selected(Some(0))
    .into();
    let mut view = laid(&list, (400., 200.), 1.);
    view.key(KeyInput::Tab);
    assert_eq!(view.focus(), Some(&Key::from("projection/0")));
    assert!(view.key(KeyInput::Down).is_none());
    assert_eq!(view.focus(), Some(&Key::from("projection/2")));
    let tree = view.semantics(nk_a11y::Node::new(1, nk_a11y::Role::Window, "Display"), 2);
    let state = |name: &str| {
        tree.nodes
            .values()
            .find(|n| n.name == name && n.role == nk_a11y::Role::Option)
            .unwrap()
            .states
            .disabled
    };
    assert!(state("Duplicate"));
    assert!(!state("Extend"));
}

/// #1103 8b: a search field and the suggestions under it are one column to the arrows, as a
/// city search with its matches is; the suggestions still report the row chosen.
#[test]
fn down_from_a_search_reaches_its_suggestions_and_up_comes_back() {
    let view: Node = crate::Column::new(
        "root",
        vec![
            crate::SearchEntry::new("city", "City", "typed", "Ma", "Clear")
                .suggestions("matches")
                .into(),
            crate::ListBox::new(
                "matches",
                "Matching cities",
                "choose",
                vec![
                    crate::ListBoxOption::new("Madrid").subtitle("Europe"),
                    crate::ListBoxOption::new("Managua").subtitle("Americas"),
                ],
                style(14.),
            )
            .subtitle_style(style(12.))
            .into(),
        ],
    )
    .into();
    let mut view = laid(&view, (400., 300.), 1.);
    view.key(KeyInput::Tab);
    assert_eq!(view.focus(), Some(&Key::from("city/input")));
    assert!(view.key(KeyInput::Down).is_none());
    assert_eq!(view.focus(), Some(&Key::from("matches/0")));
    view.key(KeyInput::Down);
    assert_eq!(view.focus(), Some(&Key::from("matches/1")));
    view.key(KeyInput::Up);
    view.key(KeyInput::Up);
    assert_eq!(view.focus(), Some(&Key::from("city/input")));
    view.key(KeyInput::Down);
    let action = view.key(KeyInput::Activate).unwrap();
    assert_eq!(action.action, "choose");
    assert!(matches!(action.value, Some(Value::Index(0))));
    // A field that names no list keeps Down to itself.
    let plain: Node = crate::Column::new(
        "root",
        vec![
            crate::SearchEntry::new("city", "City", "typed", "Ma", "Clear").into(),
            crate::ListBox::new(
                "matches",
                "Matching cities",
                "choose",
                vec![crate::ListBoxOption::new("Madrid")],
                style(14.),
            )
            .into(),
        ],
    )
    .into();
    let mut plain = laid(&plain, (400., 300.), 1.);
    plain.key(KeyInput::Tab);
    plain.key(KeyInput::Down);
    assert_eq!(plain.focus(), Some(&Key::from("city/input")));
}

/// #1148: a crumb said which folder and a switch which state only in the app's head; the
/// click reached the app with no value, and the app ignored it.
#[test]
fn a_path_crumb_and_a_switch_report_their_value_when_clicked() {
    let path = std::path::PathBuf::from("/home/u/Docs");
    let view: Node = crate::Column::new(
        "root",
        vec![
            crate::assemblies::PathBar::new("bar", &path, "crumb", style(14.)).into(),
            crate::ListRow::new("row", "Hidden", style(14.))
                .trailing(crate::Switch::new("sw", "Hidden", "hidden", false))
                .into(),
        ],
    )
    .into();
    let mut s = laid(&view, (600., 200.), 1.);
    let mut click = |k: &str| {
        let r = rect(&s, k);
        s.pointer_motion(r[0] + r[2] / 2., r[1] + r[3] / 2.);
        assert!(s.button(true, Instant::now()).is_none());
        s.button(false, Instant::now()).expect("activates").value
    };
    assert_eq!(click("bar/part/0"), Some(Value::Index(0)));
    assert_eq!(click("bar/part/2"), Some(Value::Index(2)));
    assert_eq!(click("sw"), Some(Value::Bool(true)));
}

/// Whether the kit's separator (pure red in the test tokens) shows on the pixel rows around `y`.
/// The canvas gives native-endian ARGB: B, G, R, A in memory here.
fn separator_at(px: &[u8], width: usize, y: f64) -> bool {
    let y = y.round() as usize;
    (y.saturating_sub(1)..=y).any(|row| {
        (0..width).any(|x| {
            let p = &px[(row * width + x) * 4..][..4];
            p[2] > 0 && p[1] == 0 && p[0] == 0
        })
    })
}

#[test]
fn the_kit_draws_a_separator_between_list_rows_and_nowhere_else() {
    let t = tokens();
    let row = |k: &str| -> Node {
        crate::ListRow::new(k, k, style(14.))
            .subtitle("under it", style(12.))
            .into()
    };
    let view = Node::column(
        "list",
        vec![
            row("a"),
            row("b"),
            row("c"),
            Node::text("after", "Not a row", style(14.)),
            row("d"),
        ],
    );
    let s = laid(&view, (300., 400.), 1.);
    let mut c = nk_render::Canvas::new(300, 400, 1.);
    s.paint(&mut c, t.with_types(&types()), &mut |_, _| None, None)
        .unwrap();
    let px = c.finish();
    let bottom = |k: &str| rect(&s, k)[1] + rect(&s, k)[3];
    assert!(separator_at(&px, 300, bottom("a")), "between a and b");
    assert!(separator_at(&px, 300, bottom("b")), "between b and c");
    assert!(
        !separator_at(&px, 300, bottom("c")),
        "none before what is not a row"
    );
    assert!(
        !separator_at(&px, 300, bottom("after")),
        "none after it either"
    );
    assert!(
        !separator_at(&px, 300, bottom("d")),
        "none after the last row"
    );
    // It starts where the row's text does, not at the row's edge.
    let y = bottom("a").round() as usize;
    let first = (0..300)
        .find(|&x| {
            [y - 1, y].iter().any(|&r| {
                let p = &px[(r * 300 + x) * 4..][..4];
                p[2] > 0 && p[1] == 0 && p[0] == 0
            })
        })
        .unwrap();
    assert!((first as f64 - rect(&s, "a/text")[0]).abs() < 1.);

    // In a list box, the selected row's highlight is the boundary: no line next to it.
    let options = ["One", "Two", "Three", "Four"]
        .into_iter()
        .map(crate::ListBoxOption::new)
        .collect();
    let view: Node = crate::ListBox::new("lb", "Choices", "pick", options, style(14.))
        .selected(Some(1))
        .into();
    let s = laid(&view, (300., 400.), 1.);
    let mut c = nk_render::Canvas::new(300, 400, 1.);
    s.paint(&mut c, t.with_types(&types()), &mut |_, _| None, None)
        .unwrap();
    let px = c.finish();
    let bottom = |k: &str| rect(&s, k)[1] + rect(&s, k)[3];
    assert!(
        !separator_at(&px, 300, bottom("lb/0")),
        "above the selected row"
    );
    assert!(
        !separator_at(&px, 300, bottom("lb/1")),
        "below the selected row"
    );
    assert!(
        separator_at(&px, 300, bottom("lb/2")),
        "between two plain rows"
    );
}

#[test]
fn a_list_row_wraps_its_text_to_its_width_and_never_widens_it() {
    let long = "a second line far longer than the column it sits in, so that it has to wrap";
    let view = Node::column(
        "list",
        vec![
            crate::ListRow::new("a", "A title", style(14.))
                .subtitle(long, style(12.))
                .into(),
        ],
    );
    let s = laid(&view, (200., 400.), 1.);
    let row = rect(&s, "a");
    let sub = rect(&s, "a/subtitle");
    assert!(row[2] <= 200.5, "the row stays in its column: {row:?}");
    assert!(
        sub[0] + sub[2] <= row[0] + row[2] + 0.5,
        "its text stays in the row"
    );
    assert!(
        sub[3] > 2. * 12.,
        "the second line wraps rather than running on: {sub:?}"
    );
}

#[test]
fn a_rule_draws_the_kit_separator_and_hides_beside_a_lit_neighbour() {
    let t = tokens();
    let button = |k: &str| {
        Node::control(
            k,
            k,
            "noop",
            Node::spacer(format!("{k}/b")).width(30.).height(24.),
        )
    };
    let view = |lit: bool| {
        let a = button("a");
        Node::row(
            "r",
            vec![
                if lit { a.shown(FixedState::Hover) } else { a },
                Node::rule("line").width(4.).height(16.),
                button("b"),
            ],
        )
        .align(Align::Center)
    };
    let paint = |lit: bool| {
        let s = laid(&view(lit), (100., 40.), 1.);
        let mut c = nk_render::Canvas::new(100, 40, 1.);
        s.paint(&mut c, t.with_types(&types()), &mut |_, _| None, None)
            .unwrap();
        (rect(&s, "line"), c.finish())
    };
    let red = |px: &[u8], x: usize, y: usize| {
        let p = &px[(y * 100 + x) * 4..][..4];
        p[2] > 0 && p[1] == 0 && p[0] == 0
    };
    let (r, px) = paint(false);
    let (cx, cy) = ((r[0] + r[2] / 2.) as usize, (r[1] + r[3] / 2.) as usize);
    assert!(
        red(&px, cx, cy) || red(&px, cx - 1, cy),
        "a vertical line in the middle of the rule"
    );
    assert!(
        !red(&px, cx, (r[1] - 2.) as usize),
        "no longer than the rule"
    );
    let (_, px) = paint(true);
    assert!(
        !red(&px, cx, cy) && !red(&px, cx - 1, cy),
        "hidden beside a lit button"
    );
}

/// #1103 8c: a time of day is one field and one Tab stop; the arrows pick and step its
/// parts round the clock, digits type them, and every change reports "HH:MM".
#[test]
fn a_time_field_steps_and_types_its_hours_and_minutes() {
    let view: Node = crate::Column::new(
        "root",
        vec![
            crate::TimeField::new("from", "Turns on", "set", "23:30", style(14.)).into(),
            crate::Button::new("after", "After", "after", style(14.)).into(),
        ],
    )
    .into();
    let mut view = laid(&view, (300., 100.), 1.);
    let digit = |view: &mut ViewState, d: &str| {
        let key = nk_wayland::Key {
            serial: None,
            sym: 0x30 + d.parse::<u32>().unwrap(),
            text: d.into(),
            shift: false,
            ctrl: false,
            alt: false,
        };
        let (handled, action) = view.key_event(&key);
        assert!(handled, "{d}");
        action.and_then(|a| a.value)
    };
    let text = |v: Option<Value>| match v {
        Some(Value::Text(t)) => t,
        other => panic!("{other:?}"),
    };
    view.key(KeyInput::Tab);
    assert_eq!(view.focus(), Some(&Key::from("from")));
    let up = view.key(KeyInput::Up).unwrap();
    assert_eq!(up.action, "set");
    assert_eq!(text(up.value), "00:30", "the hour goes round");
    view.key(KeyInput::Right);
    assert_eq!(text(view.key(KeyInput::Down).unwrap().value), "00:29");
    view.key(KeyInput::Left);
    assert_eq!(text(digit(&mut view, "1")), "01:29");
    assert_eq!(
        text(digit(&mut view, "5")),
        "15:29",
        "two digits make the hour"
    );
    assert_eq!(
        text(digit(&mut view, "7")),
        "15:07",
        "then the minutes; a 7 cannot start two"
    );
    view.key(KeyInput::Left);
    assert_eq!(text(digit(&mut view, "7")), "07:07");
    assert_eq!(
        text(digit(&mut view, "4")),
        "07:04",
        "an hour of 7 is whole: the next digit is a minute"
    );
    assert!(
        view.key(KeyInput::Tab).is_none() && view.focus() == Some(&Key::from("after")),
        "one Tab stop"
    );
}

#[test]
fn arrangement_reports_logical_drag_and_can_cancel_it() {
    let items = vec![crate::ArrangementItem {
        key: "monitor".into(),
        label: "Output 1".into(),
        name: "Output 1: eDP-1".into(),
        action: "select-output".into(),
        bounds: [-100., 20., 400., 200.],
        selected: true,
        movable: true,
    }];
    let size = (220., 120.);
    let projection = crate::ArrangementProjection::fit(&items, size, 10.);
    let node =
        crate::Arrangement::view("arrangement", size, projection, items, TextStyle::default());
    let mut state = ViewState::new(1);
    let now = Instant::now();
    state.layout(
        &node,
        size,
        1.25,
        tokens().with_types(&types()),
        &mut backend(),
        now,
    );
    assert_eq!(
        state.rect(&"monitor".into()),
        Some([10.4, 10.4, 200., 100.])
    );
    state.pointer_motion(40., 50.);
    assert_eq!(
        state.button(true, now).unwrap().value,
        Some(Value::Displacement(0., 0.))
    );
    state.pointer_motion(55., 45.);
    assert_eq!(
        state.take_drag_change().unwrap().value,
        Some(Value::Displacement(30., -10.))
    );
    assert!(state.take_drag_change().is_none());
    assert_eq!(
        state.button(false, now).unwrap().value,
        Some(Value::Displacement(30., -10.))
    );
    state.button(true, now).unwrap();
    state.pointer_motion(60., 50.);
    state.cancel_reported_drag();
    assert!(state.captured().is_none());
    assert!(state.button(false, now).is_none());
    assert_eq!(
        state.request(&"monitor".into(), true).unwrap().action,
        "select-output"
    );
}

#[test]
fn an_offset_drag_stays_anchored_to_the_press_outside_the_control() {
    let size = (220., 120.);
    let items = vec![crate::ArrangementItem {
        key: "monitor".into(),
        label: "Output 1".into(),
        name: "Output 1: eDP-1".into(),
        action: "select-output".into(),
        bounds: [0., 0., 400., 200.],
        selected: true,
        movable: true,
    }];
    let projection = crate::ArrangementProjection::fit(&items, size, 10.);
    let node =
        crate::Arrangement::view("arrangement", size, projection, items, TextStyle::default());
    let mut state = laid(&node, size, 1.);
    let now = Instant::now();
    state.pointer_motion(50., 40.);
    state.button(true, now).unwrap();
    assert_eq!(state.captured(), Some(&Key::from("monitor")));
    state.pointer_motion(100., 90.);
    state.pointer_motion(240., -10.);
    assert_eq!(
        state.take_drag_change().unwrap().value,
        Some(Value::Displacement(380., -100.))
    );
    assert_eq!(
        state.button(false, now).unwrap().value,
        Some(Value::Displacement(380., -100.))
    );
    assert!(state.captured().is_none());

    state.pointer_motion(60., 55.);
    state.button(true, now).unwrap();
    state.pointer_motion(70., 60.);
    assert_eq!(
        state.button(false, now).unwrap().value,
        Some(Value::Displacement(20., 10.))
    );
}

#[test]
fn an_arrangement_names_each_display_in_the_middle_of_its_rectangle() {
    // A short name sits centred in its display; a long one is cut inside it, never past it.
    let size = (220., 120.);
    let items = [
        "1 · DP-1",
        "2 · A display name far too long to fit in its rectangle",
    ]
    .into_iter()
    .enumerate()
    .map(|(i, label)| crate::ArrangementItem {
        key: format!("monitor-{i}").into(),
        label: label.into(),
        name: label.into(),
        action: format!("select:{i}"),
        bounds: [f64::from(i as u8) * 100., 0., 100., 60.],
        selected: false,
        movable: true,
    })
    .collect::<Vec<_>>();
    let projection = crate::ArrangementProjection::fit(&items, size, 10.);
    let node = crate::Arrangement::view("arrangement", size, projection, items, style(14.));
    let view = laid(&node, size, 1.);
    for i in 0..2 {
        let display = view.rect(&format!("monitor-{i}").into()).unwrap();
        let label = view.rect(&format!("monitor-{i}/label").into()).unwrap();
        let left = label[0] - display[0];
        let right = display[0] + display[2] - (label[0] + label[2]);
        assert!(left > 0. && right > 0., "{i}: {label:?} in {display:?}");
        assert!(
            (left - right).abs() <= 1.,
            "{i}: {left} left, {right} right"
        );
        // The short name's box is its text, so the text itself is centred, not drawn from
        // the left of a box as wide as the display.
        if i == 0 {
            assert!(left > display[2] / 5., "0: {label:?} in {display:?}");
        }
    }
}

#[test]
fn arrangement_has_pointer_states_and_a_keyboard_choice_group() {
    let size = (220., 120.);
    let items = (0..2)
        .map(|i| crate::ArrangementItem {
            key: format!("monitor-{i}").into(),
            label: format!("Display {}", i + 1),
            name: format!("Display {}", i + 1),
            action: format!("select:{i}"),
            bounds: [f64::from(i) * 100., 0., 100., 100.],
            selected: i == 1,
            movable: true,
        })
        .collect::<Vec<_>>();
    let projection = crate::ArrangementProjection::fit(&items, size, 10.);
    let node = crate::Arrangement::view("arrangement", size, projection, items, style(14.));
    let mut view = laid(&node, size, 1.);
    let tree = view.semantics(nk_a11y::Node::new(1, nk_a11y::Role::Window, "Displays"), 2);
    for (i, name) in ["Display 1", "Display 2"].into_iter().enumerate() {
        let item = tree.nodes.values().find(|n| n.name == name).unwrap();
        assert_eq!(item.role, nk_a11y::Role::RadioButton);
        assert_eq!(item.states.selected, i == 1);
        assert_eq!(item.states.checked, i == 1);
        assert_eq!(item.attributes["posinset"], (i + 1).to_string());
        assert_eq!(item.attributes["setsize"], "2");
    }
    view.key(KeyInput::Tab);
    assert_eq!(view.focus(), Some(&"monitor-1".into()));
    assert_eq!(view.key(KeyInput::Left).unwrap().action, "select:0");

    let tokens = tokens();
    let types = types();
    let paint = |view: &ViewState, point| {
        let mut canvas = nk_render::Canvas::new(220, 120, 1.);
        view.paint(
            &mut canvas,
            tokens.with_types(&types),
            &mut |_, _| None,
            None,
        )
        .unwrap();
        bgra(&canvas.finish(), 220, point)
    };
    for point in [(30., 35.), (130., 35.)] {
        view.pointer_leave();
        let rest = paint(&view, point);
        view.pointer_motion(point.0, point.1);
        let hover = paint(&view, point);
        view.button(true, Instant::now()).unwrap();
        let press = paint(&view, point);
        assert_ne!(rest, hover);
        assert_ne!(hover, press);
        view.button(false, Instant::now()).unwrap();
    }
}

#[test]
fn a_glass_button_is_glass_in_its_own_shape_and_paints_no_rest_of_its_own() {
    // The same button twice: made of glass, and for content.
    let view = Node::row(
        "r",
        vec![
            Node::button("g", "Glass", "go", style(14.)).glass(),
            Node::button("c", "Content", "go", style(14.)),
        ],
    );
    let mut s = laid(&view, (400., 80.), 1.);
    let tk = tokens();
    let g = rect(&s, "g");
    let f = s.frame(&tk, Instant::now());
    assert_eq!(f.panes.len(), 1, "one glass, the glass button's");
    let p = &f.panes[0].pane;
    assert_eq!(
        [p.x, p.y, p.width, p.height],
        g,
        "the glass has the button's outline"
    );
    let radius = p.radius;
    assert_eq!(
        f.states.len(),
        1,
        "only the glass button has a state on glass"
    );
    assert_eq!(f.states[0].wash[3], 0., "at rest");
    // Its hover and press are Hyalo's.
    s.pointer_motion(g[0] + 4., g[1] + g[3] / 2.);
    let f = s.frame(&tk, Instant::now());
    assert_eq!(f.states[0].wash, tk.washes.hover);
    assert_eq!(
        [
            f.states[0].bounds.x,
            f.states[0].bounds.y,
            f.states[0].bounds.width,
            f.states[0].bounds.height
        ],
        g
    );
    assert_eq!(
        f.states[0].radius, radius,
        "the wash has the glass's corners"
    );
    s.pointer_motion(399., 79.);
    // It paints neither fill nor border; the content button paints both.
    let mut c = nk_render::Canvas::new(400, 80, 1.);
    s.paint(&mut c, tk.with_types(&types()), &mut |_, _| None, None)
        .unwrap();
    let px = c.finish();
    let alpha = |x: f64, y: f64| px[((y as usize) * 400 + x as usize) * 4 + 3];
    let c_rect = rect(&s, "c");
    assert_eq!(
        alpha(g[0] + 2., g[1] + g[3] / 2.),
        0,
        "nothing at the glass button's edge"
    );
    assert!(
        alpha(c_rect[0] + 2., c_rect[1] + c_rect[3] / 2.) > 0,
        "the content button's own"
    );
    // The glass is no panel to a reader: the button is.
    assert!(placed(&s, "g/glass").presentation);
}

#[test]
fn a_centred_text_in_a_narrower_column_is_drawn_on_the_columns_centre() {
    let mut centred = style(13.);
    centred.alignment = nk_text::Alignment::Center;
    let view = Node::column(
        "c",
        vec![
            Node::text("t", "Wrong password", centred)
                .lines(4)
                .reserve(2),
        ],
    )
    .align(Align::Center)
    .width(300.);
    let s = laid(&view, (300., 200.), 1.);
    let r = rect(&s, "t");
    let line = s.text().get(&Key::from("t")).unwrap().layout.lines()[0].bounds;
    let drawn = r[0] + f64::from(line.x) + f64::from(line.width) / 2.;
    assert!(
        (drawn - 150.).abs() < 1.5,
        "drawn centre {drawn}, rect {r:?}, line {line:?}"
    );
}

#[test]
fn a_focused_cursor_blinks_as_gtks_and_stays_after_ten_seconds_without_a_key() {
    let view: Node = crate::PasswordEntry::new("pw", "Password", "typed").into();
    let mut s = laid(&view, (360., 100.), 1.);
    s.request(&Key::from("pw"), false);
    let t0 = s.caret_since_for_tests();
    let at = |ms: u64| t0 + Duration::from_millis(ms);
    // With nothing to turn it on.
    assert_eq!(s.caret_phase(at(100)), (true, Some(at(800))));
    assert_eq!(s.caret_phase(at(900)), (false, Some(at(1200))));
    assert_eq!(s.caret_phase(at(1300)), (true, Some(at(2000))));
    assert_eq!(s.caret_phase(at(9500)), (false, Some(at(9600))));
    // The last stretch ends where the blinking does.
    assert_eq!(s.caret_phase(at(9900)), (true, Some(at(10_000))));
    assert_eq!(s.caret_phase(at(10_000)), (true, None));
    // Nothing focused that takes text: no cursor to blink.
    s.blur();
    assert_eq!(s.caret_phase(at(900)), (true, None));
}

/// A 400×200 picture: its left half red, its right half blue.
fn halves() -> std::sync::Arc<nk_render::Raster> {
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
const HALVES: (u32, u32) = (400, 200);
fn cropper(crop: crate::Crop) -> Node {
    crate::ImageCropper::new("c", "Picture", "Zoom", "crop", "photo", HALVES, crop)
        .description("Drag it, or use the arrow keys")
        .into()
}

#[test]
fn a_crop_is_a_square_inside_its_picture() {
    use crate::Crop;
    let whole = Crop::whole(HALVES);
    assert_eq!((whole.x, whole.y, whole.side), (100., 0., 200.));
    assert_eq!(whole.zoom(HALVES), 1.);
    let tall = Crop::whole((200, 400));
    assert_eq!((tall.x, tall.y, tall.side), (0., 100., 200.));
    // Zoomed round its centre, no further in than MAX_ZOOM nor out than the shorter side.
    let twice = whole.zoomed(HALVES, 2.);
    assert_eq!((twice.x, twice.y, twice.side), (150., 50., 100.));
    assert_eq!(whole.zoomed(HALVES, 9.).side, 50.);
    assert_eq!(twice.zoomed(HALVES, 0.5), whole);
    assert_eq!(whole.zoomed(HALVES, f64::NAN), whole);
    // Moved, never past an edge; a square larger than the picture is the whole of it.
    assert_eq!(whole.moved(HALVES, -500., 30.).x, 0.);
    assert_eq!(whole.moved(HALVES, 500., 0.).x, 200.);
    assert_eq!(whole.moved(HALVES, 0., 30.).y, 0.);
    let huge = Crop {
        x: -5.,
        y: f64::INFINITY,
        side: 900.,
    };
    assert_eq!(
        huge.kept(HALVES),
        Crop {
            x: 0.,
            y: 0.,
            side: 200.
        }
    );
    let odd = Crop {
        x: 199.6,
        y: 0.2,
        side: 200.4,
    };
    assert_eq!(odd.pixels(HALVES), [200, 0, 200]);
}

#[test]
fn the_picture_follows_the_pointer_and_the_arrows_and_the_slider_zooms() {
    let now = Instant::now();
    let mut s = laid(&cropper(crate::Crop::whole(HALVES)), (400., 420.), 1.);
    let area = rect(&s, "c");
    assert_eq!((area[2], area[3]), (320., 320.), "the kit's side");
    let zoom = rect(&s, "c/zoom");
    assert_eq!(
        (zoom[0], zoom[2]),
        (area[0] + 28., 264.),
        "the slider spans the picture's width between the glyphs and their gaps"
    );
    let centre = (area[0] + 160., area[1] + 160.);
    // Dragged 32 px right at 1.6 px a picture pixel: the picture 20 px right, the square
    // 20 px left of where it was.
    s.pointer_motion(centre.0, centre.1);
    assert!(
        s.button(true, now).is_none(),
        "a press alone reports nothing"
    );
    s.pointer_motion(centre.0 + 32., centre.1);
    let live = s.take_drag_change().expect("reported while it moves");
    assert_eq!(live.action, "crop");
    let moved = crate::Crop {
        x: 80.,
        y: 0.,
        side: 200.,
    };
    assert_eq!(live.value, Some(Value::Crop(moved)));
    // Past the picture's edge it stops there.
    s.pointer_motion(centre.0 + 300., centre.1);
    let edge = s.take_drag_change().unwrap();
    assert_eq!(
        edge.value,
        Some(Value::Crop(crate::Crop { x: 0., ..moved }))
    );
    let end = s.button(false, now).expect("released, it activates");
    assert_eq!(end.value, Some(Value::Crop(crate::Crop { x: 0., ..moved })));
    assert_eq!(
        s.typed_value(&"c".into()),
        Some(Value::Crop(crate::Crop { x: 0., ..moved })),
        "shown where it was left until the app shows its own"
    );

    // The app shows the whole picture again; the arrows move it a twentieth of the square.
    let mut s = laid(&cropper(crate::Crop::whole(HALVES)), (400., 420.), 1.);
    s.pointer_motion(centre.0, centre.1);
    s.button(true, now);
    s.button(false, now);
    assert_eq!(s.focus(), Some(&Key::from("c")));
    let left = s.key(KeyInput::Left).expect("an arrow moves it");
    assert_eq!(
        left.value,
        Some(Value::Crop(crate::Crop {
            x: 110.,
            y: 0.,
            side: 200.
        })),
        "the picture left: the square right"
    );
    assert!(
        s.key(KeyInput::Up).is_none(),
        "at the top edge already: nothing changes, nothing is reported"
    );

    // Tab goes on to the zoom slider, whose Page Up is ten steps; it reports on the same
    // action, and `apply` turns the zoom into the square, round its centre.
    assert!(s.key(KeyInput::Tab).is_none());
    assert_eq!(s.focus(), Some(&Key::from("c/zoom")));
    let zoom = s.key(KeyInput::PageUp).expect("the slider reports");
    assert_eq!(
        (zoom.action.as_str(), zoom.value.clone()),
        ("crop", Some(Value::Number(1.5)))
    );
    let zoom = s
        .request_value(&"c/zoom".into(), 2.)
        .expect("the slider reports on the same action");
    let crop = crate::ImageCropper::apply(crate::Crop::whole(HALVES), HALVES, zoom.value.as_ref());
    assert_eq!(
        crop,
        Some(crate::Crop {
            x: 150.,
            y: 50.,
            side: 100.
        })
    );
    assert_eq!(
        crate::ImageCropper::apply(crate::Crop::whole(HALVES), HALVES, Some(&Value::Bool(true))),
        None
    );
}

#[test]
fn a_reader_hears_the_picture_and_its_zoom_slider() {
    let mut s = laid(&cropper(crate::Crop::whole(HALVES)), (400., 420.), 1.);
    let tree = s.semantics(nk_a11y::Node::new(1, nk_a11y::Role::Window, "w"), 2);
    let picture = tree
        .nodes
        .values()
        .find(|n| n.name == "Picture")
        .expect("the picture is a node");
    assert_eq!(picture.role, nk_a11y::Role::Image);
    assert_eq!(picture.description, "Drag it, or use the arrow keys");
    assert_eq!(picture.actions, vec![nk_a11y::Action::Focus]);
    let zoom = tree.nodes.values().find(|n| n.name == "Zoom").unwrap();
    assert_eq!(zoom.role, nk_a11y::Role::Slider);
    assert_eq!(
        zoom.value.as_ref().map(|v| (v.min, v.max, v.current)),
        Some((1., 4., 1.))
    );
}

#[test]
fn the_picture_fills_the_circle_and_is_veiled_outside_it() {
    let node = cropper(crate::Crop::whole(HALVES));
    let t = tokens();
    let mut s = laid(&node, (400., 420.), 1.);
    let reference =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../assets/icons/nidara");
    let mut glyphs = crate::Glyphs::new(nk_icons::Icons::new("", &[], &reference).unwrap());
    glyphs.set_pictures([("photo".to_owned(), halves())].into());
    let mut c = nk_render::Canvas::new(400, 420, 1.);
    s.frame(&t, Instant::now());
    s.paint_with_glyphs(&mut c, t.with_types(&types()), &mut glyphs, None, false)
        .unwrap();
    let px = c.finish();
    let area = rect(&s, "c");
    let at = |fx: f64, fy: f64| bgra(&px, 400, (area[0] + fx * 320., area[1] + fy * 320.));
    // The square is the picture's middle: red on its left, blue on its right, in full
    // inside the circle.
    let (red, blue) = (at(0.3, 0.5), at(0.7, 0.5));
    assert!(red[2] > 240 && red[0] < 15, "red inside: {red:?}");
    assert!(blue[0] > 240 && blue[2] < 15, "blue inside: {blue:?}");
    // A corner is outside the circle: the same red, veiled to under half.
    let corner = at(0.03, 0.03);
    assert!(corner[2] > 80 && corner[2] < 140, "veiled red: {corner:?}");
    // The circle's edge, nearly white, on the square's top.
    let edge = at(0.5, 0.5 / 320.);
    assert!(edge.iter().take(3).all(|&c| c > 200), "the edge: {edge:?}");

    // Without its picture, the surface stands in, veiled the same.
    let (s2, plain) = painted(&node, 400, 420);
    let a2 = rect(&s2, "c");
    let mid = bgra(&plain, 400, (a2[0] + 160., a2[1] + 160.));
    assert!(mid[2] < 200, "no picture, no red: {mid:?}");
}

/// A deck of two pages: "a" scrolls a tall column under an entry, "b" is one line. `listed`
/// says whether "a" is still one of the deck's pages while "b" shows.
fn deck(visible: &str, listed: bool) -> Node {
    let a = || {
        crate::Column::new(
            "a",
            vec![
                crate::Entry::new("a/name", "Name", "edit", "").into(),
                Node::from(crate::Scroll::new(
                    "a/scroll",
                    crate::Column::new(
                        "a/rows",
                        (0..40)
                            .map(|i| Node::text(format!("a/{i}"), "Row", style(14.)))
                            .collect(),
                    ),
                ))
                .grow(),
            ],
        )
    };
    let b = || Node::text("b/line", "Other page", style(14.));
    let mut pages = vec![];
    if visible == "a" {
        pages.push(crate::DeckPage::new("a", a()));
    } else if listed {
        pages.push(crate::DeckPage::lazy("a"));
    }
    pages.push(if visible == "b" {
        crate::DeckPage::new("b", b())
    } else {
        crate::DeckPage::lazy("b")
    });
    crate::PageDeck::new("deck", visible, pages).into()
}
fn relaid(s: &mut ViewState, view: &Node, at: Instant) {
    s.layout(
        view,
        (360., 300.),
        1.,
        tokens().with_types(&types()),
        &mut backend(),
        at,
    );
}

#[test]
fn a_deck_keeps_a_hidden_pages_scroll_and_field_state_until_the_page_leaves() {
    let t0 = Instant::now();
    let mut s = laid(&deck("a", true), (360., 300.), 1.);
    let field = s.component_instance(&Key::from("a/name"));
    assert_ne!(field, 0);
    let r = rect(&s, "a/scroll");
    s.pointer_motion(r[0] + 10., r[1] + 10.);
    assert!(s.scroll(ScrollBy::Pixels(120.)));
    relaid(&mut s, &deck("a", true), t0);
    let scrolled = s.scroll_offset(&Key::from("a/scroll")).unwrap();
    assert!(scrolled > 100., "scrolled {scrolled}");
    // Hidden: nothing of it is placed, so nothing of it is hit, focused or read.
    relaid(&mut s, &deck("b", true), t0);
    assert!(s.rect(&Key::from("a/scroll")).is_none());
    assert!(s.rect(&Key::from("a/name")).is_none());
    // Back on show: the same field state and the same offset.
    relaid(&mut s, &deck("a", true), t0);
    assert_eq!(s.component_instance(&Key::from("a/name")), field);
    assert_eq!(s.scroll_offset(&Key::from("a/scroll")), Some(scrolled));
    // Out of the deck while hidden: its state goes, and it comes back new.
    relaid(&mut s, &deck("b", false), t0);
    relaid(&mut s, &deck("a", true), t0);
    assert_ne!(s.component_instance(&Key::from("a/name")), field);
    assert_eq!(s.scroll_offset(&Key::from("a/scroll")), Some(0.));
}

#[test]
fn a_deck_keeps_the_pages_of_a_deck_inside_a_hidden_page() {
    let t0 = Instant::now();
    let outer = |inner: bool| -> Node {
        let pages = if inner {
            vec![
                crate::DeckPage::new("in", deck("a", true)),
                crate::DeckPage::lazy("out"),
            ]
        } else {
            vec![
                crate::DeckPage::lazy("in"),
                crate::DeckPage::new("out", Node::text("out/line", "Out", style(14.))),
            ]
        };
        crate::PageDeck::new("outer", if inner { "in" } else { "out" }, pages).into()
    };
    let mut s = laid(&outer(true), (360., 300.), 1.);
    let field = s.component_instance(&Key::from("a/name"));
    for _ in 0..3 {
        relaid(&mut s, &outer(false), t0);
    }
    relaid(&mut s, &outer(true), t0);
    assert_eq!(s.component_instance(&Key::from("a/name")), field);
}

#[test]
fn a_page_coming_on_show_fades_in_unless_motion_is_reduced_or_fade_is_off() {
    let t0 = Instant::now();
    let alpha = |s: &ViewState| {
        s.placed()
            .iter()
            .find(|p| p.key == Key::from("b/line"))
            .map(|p| p.alpha)
            .unwrap()
    };
    let mut s = laid(&deck("a", true), (360., 300.), 1.);
    relaid(&mut s, &deck("b", true), t0);
    assert!(alpha(&s) < 0.05, "starts clear: {}", alpha(&s));
    assert!(s.animating());
    relaid(&mut s, &deck("b", true), t0 + Duration::from_secs(1));
    assert_eq!(alpha(&s), 1.);
    // The first page a deck shows is just there.
    let s = laid(&deck("b", true), (360., 300.), 1.);
    assert_eq!(alpha(&s), 1.);
    // Reduced motion, or a deck that does not fade: at once.
    let mut s = laid(&deck("a", true), (360., 300.), 1.);
    s.set_reduced_motion(true);
    relaid(&mut s, &deck("b", true), t0);
    assert_eq!(alpha(&s), 1.);
    let still = |v: &str| -> Node {
        let mut n = deck(v, true);
        if let Kind::Stack(st) = &mut n.kind {
            st.deck.as_mut().unwrap().fade = false;
        }
        n
    };
    let mut s = laid(&still("a"), (360., 300.), 1.);
    relaid(&mut s, &still("b"), t0);
    assert_eq!(alpha(&s), 1.);
}

#[test]
#[should_panic(expected = "shows x, which it holds no content for")]
fn a_deck_that_shows_a_page_it_does_not_hold_reports_it() {
    let _ = crate::PageDeck::new("d", "x", vec![crate::DeckPage::lazy("x")]);
}
#[test]
#[should_panic(expected = "repeats a page key")]
fn a_deck_that_repeats_a_page_reports_it() {
    let line = || Node::text("x/line", "X", style(14.));
    let _ = crate::PageDeck::new(
        "d",
        "x",
        vec![
            crate::DeckPage::new("x", line()),
            crate::DeckPage::lazy("x"),
        ],
    );
}

/// A path of pages: "list" at the bottom, then "item" pushed over it when `pushed`.
fn nav(pushed: bool) -> Node {
    let list = || -> Node {
        crate::Column::new(
            "list",
            vec![crate::Entry::new("list/filter", "Filter", "edit", "").into()],
        )
        .into()
    };
    let mut path = vec![if pushed {
        crate::NavigationPage::lazy("list", "Files")
    } else {
        crate::NavigationPage::new("list", "Files", list())
    }];
    if pushed {
        path.push(crate::NavigationPage::new(
            "item",
            "Properties",
            Node::text("item/line", "Size", style(14.)),
        ));
    }
    crate::NavigationStack::with_header("nav", path, "back", style(16.), style(14.)).into()
}

#[test]
fn a_navigation_stack_slides_a_pushed_page_in_from_the_end_and_a_popped_one_from_the_start() {
    let t0 = Instant::now();
    let x = |s: &ViewState, k: &str| rect(s, k)[0];
    let mut s = laid(&nav(false), (360., 300.), 1.);
    let field = s.component_instance(&Key::from("list/filter"));
    let home = x(&s, "list/filter");
    assert!(
        s.rect(&Key::from("nav/back")).is_none(),
        "nothing to go back to"
    );
    relaid(&mut s, &nav(true), t0);
    let start = x(&s, "item/line");
    relaid(&mut s, &nav(true), t0 + Duration::from_secs(1));
    let end = x(&s, "item/line");
    assert!(start > end + 30., "pushed: from the end, {start} → {end}");
    assert!(s.rect(&Key::from("nav/back")).is_some());
    // Popped: the page under it comes back from the start, with the state it had.
    relaid(&mut s, &nav(false), t0 + Duration::from_secs(2));
    let start = x(&s, "list/filter");
    assert!(
        start < home - 30.,
        "popped: from the start, {start} → {home}"
    );
    assert_eq!(s.component_instance(&Key::from("list/filter")), field);
    relaid(&mut s, &nav(false), t0 + Duration::from_secs(3));
    assert_eq!(x(&s, "list/filter"), home);
}

#[test]
fn with_reduced_motion_a_navigation_stack_does_not_slide() {
    let t0 = Instant::now();
    let mut s = laid(&nav(false), (360., 300.), 1.);
    let mut settled = laid(&nav(true), (360., 300.), 1.);
    settled.set_reduced_motion(true);
    s.set_reduced_motion(true);
    relaid(&mut s, &nav(true), t0);
    assert_eq!(rect(&s, "item/line"), rect(&settled, "item/line"));
}

#[test]
fn a_navigation_stacks_back_button_is_named_after_the_page_under_it() {
    let s = laid(&nav(true), (360., 300.), 1.);
    let back = s
        .placed()
        .iter()
        .find(|p| p.key == Key::from("nav/back"))
        .unwrap();
    let What::Control(c) = &back.what else {
        panic!("not a control")
    };
    assert_eq!(c.name, "Back to Files");
}

fn spinner_view(on: bool) -> Node {
    let mut row = vec![Node::text("label", "Loading", style(14.))];
    if on {
        row.push(crate::Spinner::new("spin", 32.).into());
    }
    Node::row("row", row)
}

#[test]
fn a_spinner_on_show_keeps_the_view_animating_even_with_reduced_motion() {
    let t0 = Instant::now();
    let mut s = laid(&spinner_view(false), (200., 60.), 1.);
    assert!(!s.animating());
    relaid(&mut s, &spinner_view(true), t0);
    assert!(s.animating(), "it turns while it is on show");
    s.set_reduced_motion(true);
    relaid(&mut s, &spinner_view(true), t0);
    assert!(s.animating(), "it is the only sign the work goes on");
    relaid(&mut s, &spinner_view(false), t0);
    assert!(!s.animating(), "gone, nothing left to turn");
}

#[test]
fn a_spinner_turns_with_the_views_clock() {
    let tk = tokens();
    let s0 = laid(&crate::Spinner::new("spin", 32.).into(), (40., 40.), 1.);
    let paint = |s: &mut ViewState, at: Instant| -> Vec<u8> {
        s.frame(&tk, at);
        let mut c = nk_render::Canvas::new(40, 40, 1.);
        s.paint(&mut c, tk.with_types(&types()), &mut |_, _| None, None)
            .unwrap();
        c.finish()
    };
    let mut s = s0;
    let now = Instant::now();
    let a = paint(&mut s, now);
    assert!(a.chunks(4).any(|p| p[3] > 0), "the spinner is drawn");
    let quarter = tk.status.period / 4;
    let b = paint(&mut s, now + quarter);
    assert_ne!(a, b, "a quarter turn later the arc has moved");
    let c = paint(&mut s, now + tk.status.period);
    assert_eq!(a, c, "a whole turn later it is where it was");
    assert_eq!(
        crate::components::spinner_phase(0.25, std::time::Duration::from_secs(1)),
        0.25
    );
}

fn empty(width: f64, offer: bool) -> ViewState {
    let mut e = crate::EmptyState::new("empty", "nd-folder", "No Files Here", style(20.))
        .description(
            "Files you put in this folder show up here. Drag some in, or make a new one from the menu.",
            style(14.),
        );
    if offer {
        e = e.child(crate::Button::new(
            "empty/new",
            "New Folder",
            "new-folder",
            style(14.),
        ));
    }
    laid(&e.into(), (width, 600.), 1.)
}

#[test]
fn an_empty_state_centres_its_texts_at_most_the_tokens_width() {
    let max = tokens().status.empty_width;
    let s = empty(900., false);
    let d = rect(&s, "empty/description");
    assert!(d[2] <= max + 0.5, "at most {max} wide, got {}", d[2]);
    assert!(
        d[2] > max / 2.,
        "and it uses that room to wrap, got {}",
        d[2]
    );
    let centre = |r: Rect| r[0] + r[2] / 2.;
    assert!((centre(d) - 450.).abs() < 1., "centred: {d:?}");
    assert!((centre(rect(&s, "empty/title")) - 450.).abs() < 1.);
    assert!((centre(rect(&s, "empty/icon")) - 450.).abs() < 1.);
    let icon = rect(&s, "empty/icon");
    assert_eq!(icon[2], tokens().status.empty_icon);
    assert!(icon[1] > 0., "centred down the page too");
    // Narrower than the tokens' width, it wraps in what it has.
    let s = empty(240., false);
    assert!(rect(&s, "empty/description")[2] <= 240.);
}

#[test]
fn an_empty_states_offer_is_a_live_control_under_its_texts() {
    let mut s = empty(600., true);
    let d = rect(&s, "empty/description");
    let b = rect(&s, "empty/new");
    assert!(b[1] >= d[1] + d[3], "under the description");
    s.key(KeyInput::Tab);
    assert_eq!(s.focus(), Some(&Key::from("empty/new")));
}

#[test]
fn a_loading_empty_state_shows_a_spinner_instead_of_its_glyph() {
    let e = crate::EmptyState::new("empty", "nd-folder", "Loading Files", style(20.)).loading();
    let s = laid(&e.into(), (600., 600.), 1.);
    assert!(s.rect(&Key::from("empty/icon")).is_none());
    assert!(s.rect(&Key::from("empty/spinner")).is_some());
    assert!(s.animating());
}

fn toasted(toast: Option<crate::Toast>) -> Node {
    crate::ToastOverlay::new(
        "page",
        Node::column(
            "content",
            vec![crate::Button::new("content/go", "Go", "go", style(14.)).into()],
        ),
        toast,
    )
    .into()
}
fn saved() -> crate::Toast {
    crate::Toast::new("saved", "File saved", style(14.), "dismiss", "Close").button("Undo", "undo")
}

#[test]
fn a_toast_reports_its_dismiss_action_with_its_id_when_its_time_is_up() {
    let t0 = Instant::now();
    let mut s = laid(&toasted(None), (400., 300.), 1.);
    relaid(&mut s, &toasted(Some(saved())), t0);
    let after = tokens().status.toast_timeout;
    assert!(s.due(t0 + after / 2).is_empty(), "not yet");
    let due = s.due(t0 + after + Duration::from_millis(1));
    assert_eq!(due.len(), 1);
    assert_eq!(due[0].action, "dismiss");
    assert_eq!(due[0].value, Some(Value::Text("saved".into())));
    assert!(
        s.due(t0 + after * 2).is_empty(),
        "reported once, until the app takes it away"
    );
    // A new toast in its place starts its own time.
    let next = crate::Toast::new("moved", "File moved", style(14.), "dismiss", "Close")
        .timeout(Duration::from_secs(1));
    relaid(&mut s, &toasted(Some(next)), t0 + after * 2);
    assert!(
        s.due(t0 + after * 2 + Duration::from_millis(900))
            .is_empty()
    );
    assert_eq!(s.due(t0 + after * 2 + Duration::from_secs(1)).len(), 1);
}

#[test]
fn a_toast_waits_while_the_pointer_is_on_it_and_one_that_stays_never_goes() {
    let t0 = Instant::now();
    let mut s = laid(&toasted(None), (400., 300.), 1.);
    relaid(&mut s, &toasted(Some(saved())), t0);
    let after = tokens().status.toast_timeout;
    relaid(&mut s, &toasted(Some(saved())), t0 + Duration::from_secs(1));
    let pane = rect(&s, "page/pane");
    s.pointer_motion(pane[0] + 4., pane[1] + pane[3] / 2.);
    assert!(s.due(t0 + after * 3).is_empty(), "held while pointed at");
    s.pointer_leave();
    assert!(
        s.due(t0 + after * 3 + after / 2).is_empty(),
        "its time starts again"
    );
    assert_eq!(s.due(t0 + after * 4 + Duration::from_millis(1)).len(), 1);
    let mut s = laid(&toasted(None), (400., 300.), 1.);
    relaid(&mut s, &toasted(Some(saved().stays())), t0);
    assert!(s.due(t0 + after * 10).is_empty());
}

#[test]
fn a_toast_sits_at_the_bottom_centre_over_the_content_with_live_buttons() {
    let t0 = Instant::now();
    let mut s = laid(&toasted(None), (360., 300.), 1.);
    assert!(s.announcement().is_none());
    relaid(&mut s, &toasted(Some(saved())), t0);
    settle(&mut s, &tokens(), &mut backend(), t0);
    let pane = rect(&s, "page/pane");
    assert!(
        (pane[0] + pane[2] / 2. - 180.).abs() < 1.,
        "centred: {pane:?}"
    );
    let inset = tokens().spacing.px(tokens().status.toast_inset);
    assert_eq!(pane[1] + pane[3], 300. - inset, "at the bottom: {pane:?}");
    assert!(
        rect(&s, "content/go")[1] < pane[1],
        "over the content, which stays"
    );
    assert_eq!(s.announcement().as_deref(), Some("File saved"));
    let close = s
        .placed()
        .iter()
        .find(|p| p.key == Key::from("page/close"))
        .unwrap();
    let What::Control(c) = &close.what else {
        panic!("not a control")
    };
    assert_eq!(c.name, "Close");
    assert!(s.rect(&Key::from("page/button")).is_some(), "its Undo");
}

#[test]
fn a_toast_going_away_is_drawn_from_memory_while_it_closes() {
    let t0 = Instant::now();
    let mut s = laid(&toasted(None), (400., 300.), 1.);
    relaid(&mut s, &toasted(Some(saved())), t0);
    relaid(&mut s, &toasted(Some(saved())), t0 + Duration::from_secs(2));
    relaid(&mut s, &toasted(None), t0 + Duration::from_secs(3));
    assert!(
        s.rect(&Key::from("page/title")).is_some(),
        "still there while it closes"
    );
    assert!(s.announcement().is_none(), "nothing more to say");
}

fn adaptive(with_medium: bool) -> Node {
    let field = || -> Node { crate::Entry::new("shared/field", "Name", "edit", "").into() };
    let mut a = crate::Adaptive::new(
        "forms",
        Node::column(
            "compact",
            vec![field(), Node::text("compact/note", "Narrow", style(14.))],
        ),
    )
    .expanded(Node::row(
        "expanded",
        vec![Node::text("expanded/note", "Wide", style(14.)), field()],
    ));
    if with_medium {
        a = a.medium(Node::column(
            "medium",
            vec![Node::text("medium/note", "Middle", style(14.)), field()],
        ));
    }
    a.into()
}
fn laid_at(s: &mut ViewState, view: &Node, width: f64) {
    s.layout(
        view,
        (width, 300.),
        1.,
        tokens().with_types(&types()),
        &mut backend(),
        Instant::now(),
    );
}

#[test]
fn an_adaptive_view_shows_the_form_for_its_width_class() {
    let t = tokens().adaptive;
    let mut s = ViewState::new(1000);
    let shown = |s: &ViewState| {
        ["compact", "medium", "expanded"]
            .into_iter()
            .filter(|k| s.rect(&Key::from(*k)).is_some())
            .collect::<Vec<_>>()
    };
    laid_at(&mut s, &adaptive(true), t.medium_from - 1.);
    assert_eq!(shown(&s), ["compact"]);
    laid_at(&mut s, &adaptive(true), t.medium_from);
    assert_eq!(shown(&s), ["medium"]);
    laid_at(&mut s, &adaptive(true), t.expanded_from);
    assert_eq!(shown(&s), ["expanded"]);
    // A form not given falls back to the next narrower one.
    laid_at(&mut s, &adaptive(false), t.medium_from);
    assert_eq!(shown(&s), ["compact"]);
    assert!(
        s.rect(&Key::from("expanded/note")).is_none(),
        "only the form on show is in the tree"
    );
}

#[test]
fn what_two_forms_share_keeps_its_state_and_focus_across_a_width() {
    let t = tokens().adaptive;
    let mut s = ViewState::new(1000);
    laid_at(&mut s, &adaptive(true), t.medium_from - 1.);
    let field = Key::from("shared/field");
    let instance = s.component_instance(&field);
    s.key(KeyInput::Tab);
    assert_eq!(s.focus(), Some(&field));
    let narrow = rect(&s, "shared/field");
    laid_at(&mut s, &adaptive(true), t.expanded_from + 100.);
    assert!(
        s.rect(&Key::from("expanded")).is_some(),
        "the wide form now"
    );
    assert!(s.rect(&Key::from("compact")).is_none());
    assert_ne!(rect(&s, "shared/field"), narrow, "moved into the wide form");
    assert_eq!(s.component_instance(&field), instance, "the same field");
    assert_eq!(s.focus(), Some(&field), "still focused");
}

/// A frame is glass only when asked (#1294): without `.glass()` the view paints it and Hyalo is
/// told nothing of it; with it, it is one pane declared to Hyalo, as `Node::pane` always was.
/// Both are a panel to a reader.
#[test]
fn a_frame_is_hyalo_glass_only_with_glass() {
    let frame = || {
        Node::frame(
            "f",
            Corner::Token(Radius::Md),
            Node::text("f/t", "Inside", style(14.)),
        )
    };
    let tk = tokens();
    let mut painted = laid(&frame(), (200., 80.), 1.);
    assert!(matches!(placed(&painted, "f").what, What::Frame(_)));
    assert!(painted.frame(&tk, Instant::now()).panes.is_empty());
    let mut glass = laid(&frame().glass(), (200., 80.), 1.);
    assert!(matches!(placed(&glass, "f").what, What::Pane(_)));
    assert_eq!(glass.frame(&tk, Instant::now()).panes.len(), 1);
    // `glass()` on a frame makes the frame the glass: no second pane wrapped round it.
    assert!(!frame().glass().glass);
}

#[path = "constraint_tests.rs"]
mod constraint_tests;

#[cfg(feature = "visual-inspector")]
#[test]
fn inspection_reports_rings_without_exporting_text_or_commands() {
    let view: Node = Button::new("probe", "Private sample", "private-action", style(14.)).into();
    let mut state = laid(&view, (240., 80.), 1.);
    let before = state.inspection_geometry();
    let dump = serde_json::to_string(&before).unwrap();
    assert!(!dump.contains("Private sample") && !dump.contains("private-action"));
    assert_eq!(before[0]["ring_requested"], false);
    state.key(KeyInput::Tab);
    let after = state.inspection_geometry();
    assert_eq!(after[0]["focused"], true);
    assert_eq!(after[0]["ring_requested"], true);
    assert!(after[0]["ring"].is_array());
}

#[test]
fn a_section_keeps_its_heading_and_note_close_and_sections_apart() {
    let section = |k: &str, note: &str| {
        Section::new(
            k,
            Label::new(format!("{k}/heading"), "Group", style(14.)),
            Group::new(
                format!("{k}/card"),
                crate::ListRow::new(format!("{k}/item"), "Item", style(14.)),
            ),
        )
        .footer(Label::new(format!("{k}/note"), note, style(12.)))
    };
    let long = "A note long enough to need more than one line in a narrow form, so that it \
                must wrap rather than widen the section past the room it was given";
    let form = Column::new(
        "form",
        vec![section("a", long).into(), section("b", "Short").into()],
    )
    .gap(Section::SPACING)
    .padding(Padding::all(Space::S3));
    let mut state = ViewState::new(1);
    let mut text = backend();
    state.layout(
        &form.into(),
        (320., 600.),
        1.,
        tokens().with_types(&types()),
        &mut text,
        Instant::now(),
    );
    let rect = |key: &str| state.rect(&key.into()).unwrap();
    let bottom = |key: &str| rect(key)[1] + rect(key)[3];
    // The note lines up with the heading and the rows' text, inside the card's width.
    assert_eq!(rect("a/note")[0], rect("a/heading")[0]);
    assert_eq!(rect("a/note")[0], rect("a/item/title")[0]);
    assert!(rect("a/note")[0] + rect("a/note")[2] <= rect("a/card")[0] + rect("a/card")[2]);
    // A long note wraps instead of widening the section.
    assert_eq!(rect("a")[2], rect("b")[2]);
    assert!(rect("a/note")[3] > rect("b/note")[3]);
    // Heading, group and note sit closer together than one section to the next.
    assert_eq!(rect("a/card")[1] - bottom("a/heading"), 8.);
    assert_eq!(rect("a/note")[1] - bottom("a/card"), 8.);
    assert_eq!(rect("b")[1] - bottom("a"), 24.);
}

#[test]
fn form_section_width_and_heading_follow_available_room_and_row_padding() {
    let section = Section::new(
        "section",
        Label::new("heading", "Group", style(14.)),
        Group::new("card", crate::ListRow::new("item", "Item", style(14.))),
    );
    let form = Column::new("form", vec![section.into()])
        .padding(Padding::all(Space::S3))
        .centered_width(600.);
    let root = Node::column("root", vec![form.into(), Node::column("full", vec![])]);
    let mut state = ViewState::new(1);
    let mut text = backend();
    for width in [960., 400., 600.] {
        state.layout(
            &root,
            (width, 500.),
            1.,
            tokens().with_types(&types()),
            &mut text,
            Instant::now(),
        );
        let rect = |key: &str| state.rect(&key.into()).unwrap();
        let capped = width.min(600.);
        assert_eq!(rect("form")[2], capped);
        assert_eq!(rect("form")[0], (width - capped) / 2.);
        assert_eq!(rect("full")[2], width);
        assert_eq!(rect("card")[2], capped - 24.);
        assert_eq!(rect("heading")[0], rect("item/title")[0]);
    }
}

#[test]
fn a_tile_with_no_control_is_one_named_group_saying_what_it_shows() {
    use crate::assemblies::{Tile, TileContent, TileSize};
    let t = tokens();
    let base = TextStyle::default();
    let gauge = Tile::new(
        "gauge",
        TileSize::Wide,
        TileContent::Custom(Box::new(Node::column(
            "gauge/rings",
            vec![Node::slot("gauge/ring", 34.)],
        ))),
        &t.tile,
        &base,
    )
    .named("CPU & memory")
    .description("CPU 12% · RAM 46%");
    let mut state = laid(&gauge.into(), (200., 100.), 1.);
    let tree = state.semantics(nk_a11y::Node::new(1, nk_a11y::Role::Window, "Test"), 2);
    let group = tree
        .nodes
        .values()
        .find(|n| n.name == "CPU & memory")
        .expect("the tile is heard by its name");
    assert_eq!(group.role, nk_a11y::Role::Grouping);
    assert_eq!(group.description, "CPU 12% · RAM 46%");
    // Its pane is glass only: no unnamed panel beside the group.
    assert!(
        tree.nodes
            .values()
            .all(|n| n.role != nk_a11y::Role::Panel || n.id == 1),
        "{tree:?}"
    );
}

#[test]
fn a_resolved_margin_keeps_the_room_a_strut_kept() {
    // The lock screen's and the app grid's shape: measured room above, between and below
    // children of a centred column, and beside a child in a row.
    let strut = |k: &str, px: f64| Node::slot(k, px);
    let label = |k: &str| Node::text(k, "Hello there", style(14.));
    let row = |inner: Node| Node::row("row", vec![inner]);
    let with_struts = Node::column(
        "col",
        vec![
            strut("top", 30.),
            label("a"),
            strut("gap", 12.),
            label("b"),
            Node::spacer("fill"),
            Node::row(
                "row",
                vec![strut("left", 18.), label("c"), strut("right", 18.)],
            ),
            strut("bottom", 20.),
        ],
    )
    .align(Align::Center)
    .width(300.)
    .height(400.);
    let with_margins = Node::column(
        "col",
        vec![
            label("a").margin_resolved(30., 0., 0., 0.),
            label("b").margin_resolved(12., 0., 0., 0.),
            Node::spacer("fill"),
            row(label("c").margin_resolved(0., 18., 0., 18.)).margin_resolved(0., 0., 20., 0.),
        ],
    )
    .align(Align::Center)
    .width(300.)
    .height(400.);
    let (s, m) = (
        laid(&with_struts, (300., 400.), 1.),
        laid(&with_margins, (300., 400.), 1.),
    );
    for k in ["a", "b", "c", "row"] {
        let (rs, rm) = (rect(&s, k), rect(&m, k));
        if k == "row" {
            // The struts' row is as wide as its struts; only where its child sits matters.
            assert_eq!(rs[1], rm[1], "{k}");
            continue;
        }
        assert_eq!(rs, rm, "{k}");
    }
}

/// A sidebar keeps its chosen page in view when the choice changes, as a page opened from
/// elsewhere would otherwise be chosen out of sight; the same choice laid out again leaves a
/// scroll the user made where it is.
#[test]
fn a_sidebar_brings_a_new_choice_into_view_and_leaves_the_users_scroll_alone() {
    let list = |chosen: usize| -> Node {
        crate::widgets::SidebarList::new("side")
            .entries((0..30).map(|i| {
                crate::widgets::SidebarEntry::new(
                    format!("side/{i}"),
                    format!("Page {i}"),
                    "nd-globe",
                    format!("page:{i}"),
                    style(14.),
                    16.,
                )
                .selected(i == chosen)
            }))
            .into()
    };
    let shows = |s: &ViewState, i: usize| {
        let r = rect(s, &format!("side/{i}"));
        let v = rect(s, "side/scroll");
        r[1] >= v[1] - 0.5 && r[1] + r[3] <= v[1] + v[3] + 0.5
    };
    let (t, ty) = (tokens(), types());
    let mut s = ViewState::new(1000);
    let lay = |s: &mut ViewState, n: &Node| {
        s.layout(
            n,
            (240., 300.),
            1.,
            t.with_types(&ty),
            &mut backend(),
            Instant::now(),
        )
    };
    lay(&mut s, &list(25));
    assert!(shows(&s, 25), "a launch on a page far down shows it");
    s.scroll_region(&"side/scroll".into(), ScrollBy::Pixels(-1e9));
    lay(&mut s, &list(25));
    assert!(shows(&s, 0) && !shows(&s, 25), "the user's scroll stays");
    lay(&mut s, &list(20));
    assert!(shows(&s, 20), "a new choice comes into view");
    // A window first laid out taller, then at its own size, still shows its choice; a
    // resize after the user scrolled it away leaves their scroll.
    let mut s = ViewState::new(1000);
    let at = |s: &mut ViewState, n: &Node, h: f64| {
        s.layout(
            n,
            (240., h),
            1.,
            t.with_types(&ty),
            &mut backend(),
            Instant::now(),
        )
    };
    at(&mut s, &list(29), 400.);
    at(&mut s, &list(29), 300.);
    assert!(shows(&s, 29), "a resize keeps the choice in view");
    s.scroll_region(&"side/scroll".into(), ScrollBy::Pixels(-1e9));
    at(&mut s, &list(29), 300.);
    at(&mut s, &list(29), 280.);
    assert!(!shows(&s, 29), "a resize leaves the user's scroll");
}

#[test]
fn a_component_scrolled_past_its_viewport_paints_nothing_outside_it() {
    let parts: [(&str, Node); 3] = [
        ("password", PasswordEntry::new("it", "Key", "key").into()),
        ("field", Entry::new("it", "Name", "name", "Ada").into()),
        (
            "time",
            TimeField::new("it", "Time", "time", "10:30", style(14.)).into(),
        ),
    ];
    for (what, part) in parts {
        // The viewport ends in the middle of it, over room that is another view's.
        let page = Column::new(
            "page",
            vec![
                Scroll::new(
                    "scroll",
                    Column::new("in", vec![Spacer::new("top").height(80.).into(), part]),
                )
                .height(96.)
                .into(),
                Spacer::new("below").height(104.).into(),
            ],
        )
        .into();
        let s = laid(&page, (200., 200.), 1.);
        let r = s.rect(&"it".into()).unwrap();
        assert!(r[1] < 96. && r[1] + r[3] > 100., "{what}: {r:?}");
        let mut c = nk_render::Canvas::new(200, 200, 1.);
        s.paint(
            &mut c,
            tokens().with_types(&types()),
            &mut |_, _| None,
            None,
        )
        .unwrap();
        let pixels = c.finish();
        let lit = |rows: std::ops::Range<usize>| {
            pixels[rows.start * 800..rows.end * 800]
                .chunks(4)
                .any(|p| p[3] > 0)
        };
        assert!(lit(80..96), "{what} shows in its viewport");
        assert!(!lit(96..200), "{what} is painted over what lies below");
    }
}

/// The accent of a default button made of glass is asked of Hyalo, never painted over it.
#[test]
fn a_default_glass_button_asks_the_glass_for_its_accent() {
    let view: Node = crate::Button::new("ok", "Save", "save", style(14.))
        .appearance(crate::ButtonAppearance::Default)
        .glass()
        .into();
    let mut s = laid(&view, (200., 60.), 1.);
    let tk = tokens();
    let b = tk.button.primary;
    let at = |s: &mut ViewState| {
        let f = s.frame(&tk, Instant::now());
        assert_eq!(f.states.len(), 1);
        f.states[0].wash
    };
    let of = |c: nk_render::Color| c.components.map(f64::from);
    assert_eq!(at(&mut s), of(b.background));
    let r = rect(&s, "ok");
    s.pointer_motion(r[0] + 4., r[1] + 4.);
    assert_eq!(at(&mut s), of(b.hover));
    s.button(true, Instant::now());
    assert_eq!(at(&mut s), of(b.pressed));
}

/// A piece of glass is tinted; what lies on glass, or is on, has its exact colour.
#[test]
fn glass_is_tinted_and_what_lies_on_it_or_is_on_is_exact() {
    let tk = tokens();
    let button = || crate::Button::new("it", "Save", "x", style(14.));
    let asked = |view: Node, on_glass: bool| {
        let mut s = laid(&view, (120., 60.), 1.);
        s.set_on_glass(on_glass);
        let r = rect(&s, "it");
        s.pointer_motion(r[0] + 4., r[1] + 4.);
        let state = s.frame(&tk, Instant::now()).states[0];
        (state.wash, state.levels)
    };
    let exact = |(wash, levels): ([f64; 4], Option<[f64; 6]>)| {
        assert!(wash[3] > 0.);
        levels == Some(nk_wayland::StateRegion::solid(wash))
    };
    for a in [
        crate::ButtonAppearance::Normal,
        crate::ButtonAppearance::Default,
    ] {
        assert_eq!(
            asked(button().appearance(a).glass().into(), false).1,
            None,
            "glass itself: {a:?}"
        );
        assert!(
            exact(asked(button().appearance(a).into(), true)),
            "on glass: {a:?}"
        );
    }
    let tile = |on: bool| {
        let face = Node::spacer("face").width(60.).height(40.);
        let control = Node::control("it", "Focus", "focus", face).on(on);
        Node::pane("tile", Corner::Fixed(8), control)
    };
    let on = asked(tile(true), false);
    assert_eq!(on.0, tk.look.on.components.map(f64::from));
    assert!(exact(on));
    assert_eq!(asked(tile(false), false).1, None);
}

/// Whatever fills itself with a colour, on glass it asks Hyalo for it and paints none.
#[test]
fn on_glass_a_fill_is_asked_of_hyalo_and_never_painted() {
    let button = |key: &str, a| -> Node {
        crate::Button::new(key, "", "x", style(14.))
            .appearance(a)
            .into()
    };
    let parts: Vec<(&str, Node)> = vec![
        ("normal", button("it", crate::ButtonAppearance::Normal)),
        ("default", button("it", crate::ButtonAppearance::Default)),
        ("red", button("it", crate::ButtonAppearance::Destructive)),
        ("menu row", {
            let mut n = Node::button("it", "", "x", style(14.));
            let Kind::Control(c) = &mut n.kind else {
                unreachable!()
            };
            c.part = Some(Box::new(crate::Part::MenuRow(crate::components::MenuRow {
                label: String::new(),
                selected: false,
                mark: crate::components::RowMark::Action,
            })));
            n
        }),
    ];
    let tk = tokens();
    for (what, node) in parts {
        let mut s = laid(&node.width(80.).height(40.), (80., 40.), 1.);
        s.pointer_motion(40., 20.);
        let middle = |s: &ViewState| {
            let mut c = nk_render::Canvas::new(80, 40, 1.);
            s.paint(&mut c, tk.with_types(&types()), &mut |_, _| None, None)
                .unwrap();
            c.finish()[(20 * 80 + 10) * 4 + 3]
        };
        assert!(s.frame(&tk, Instant::now()).states.is_empty(), "{what}");
        assert!(middle(&s) > 0, "{what} paints itself off glass");
        s.set_on_glass(true);
        let f = s.frame(&tk, Instant::now());
        assert_eq!(f.states.len(), 1, "{what}");
        assert!(f.states[0].wash[3] > 0., "{what}");
        assert_eq!(middle(&s), 0, "{what} lays a colour over the glass");
    }
}

/// A pane over what its own surface draws goes to a layer of its own, with its glass and what
/// is asked of it; without one the view paints it on a ground, so it never floats unseen.
#[test]
fn a_pane_over_content_has_a_layer_or_a_ground() {
    let tk = tokens();
    let look = tk.clone();
    let press = Node::button("press", "", "x", style(14.));
    let view = Node::overlay("w", Node::column("page", vec![]).width(200.).height(100.)).layer_at(
        20.,
        30.,
        Node::pane("over", Corner::Fixed(8), press.width(60.).height(40.)).over_content(),
    );
    // Glass in a painted card needs not say it.
    for (card, over) in [(true, 1), (false, 0)] {
        let glass = Node::pane(
            "glass",
            Corner::Fixed(8),
            Node::spacer("in").width(40.).height(20.),
        );
        let inside = if card {
            Node::frame("card", Corner::Fixed(8), glass)
        } else {
            Node::column("plain", vec![glass])
        };
        assert_eq!(laid(&inside, (200., 100.), 1.).over_panes().len(), over);
    }
    let mut s = laid(&view, (200., 100.), 1.);
    s.pointer_motion(50., 50.);
    let alpha = |s: &ViewState| {
        let mut c = nk_render::Canvas::new(200, 100, 1.);
        s.paint(&mut c, look.with_types(&types()), &mut |_, _| None, None)
            .unwrap();
        c.finish()[(50 * 200 + 30) * 4 + 3]
    };
    let key = Key::from("over");
    assert_eq!(s.over_panes(), vec![key.clone()]);
    let f = s.frame(&tk, Instant::now());
    assert!(
        f.panes.is_empty() && f.states.is_empty(),
        "not the window's"
    );
    assert!(alpha(&s) > 0, "painted on a ground");
    s.set_over([key.clone()].into());
    let f = s.frame(&tk, Instant::now());
    assert!(
        f.panes.is_empty() && f.states.is_empty(),
        "not the window's"
    );
    let (layer, _) = s.over_rect(&key).unwrap();
    assert_eq!(layer, [12., 22., 76., 56.]);
    let own = s.over_glass(&key).unwrap();
    assert_eq!((own.panes[0].pane.x, own.panes[0].pane.y), (8., 8.));
    assert_eq!(own.states.len(), 1, "the press is its layer's");
    assert_eq!(alpha(&s), 0, "the window draws none of it");
}

/// A component that paints a fill of its own says what it does on glass (`over_glass`), or is
/// here because what it paints is its content and not a colour on the glass.
#[test]
fn every_fill_of_a_component_answers_for_the_glass() {
    let content = [
        ("arrangement", "a drawing of the displays"),
        ("badge", "a label's plate"),
        ("capacity_bar", "a gauge"),
        ("check", "its mark"),
        ("color_plane", "the colours to choose from"),
        ("count_badge", "a label's plate"),
        ("cropper", "a picture and its frame"),
        ("field", "the text's selection and caret"),
        ("level_bar", "a gauge"),
        ("long_list", "rows of a page's list, any number of them"),
        ("map", "the map"),
        ("paned", "the divider's line"),
        ("password", "the caret and the hidden characters"),
        ("picture", "a picture"),
        ("picture_grid", "tiles of a page"),
        ("progress_bar", "a gauge"),
        ("shape", "a drawing"),
        ("shortcut_hint", "a key's cap"),
        ("slider", "a track and its thumb"),
        ("surface", "washes the view hands it off glass only"),
        ("swatch", "the colour to choose"),
        ("switch", "a track and its thumb"),
        ("tab_overview", "cards of a page"),
        ("text_view", "the text's selection and caret"),
        ("time_field", "the text's selection"),
    ];
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/src/components");
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_none_or(|e| e != "rs") {
            continue;
        }
        let name = path.file_stem().unwrap().to_string_lossy().into_owned();
        let source = std::fs::read_to_string(&path).unwrap();
        let fills = source.contains(".rounded_rect(") || source.contains("canvas.rect(");
        let answers = source.contains("over_glass()");
        let listed = content.iter().any(|(n, _)| *n == name);
        assert!(
            !fills || answers || listed,
            "{name} paints a fill and never asks whether it lies on glass (toolkit/GLASS.md)"
        );
        assert!(!listed || (fills && !answers), "{name} needs no exception");
    }
}
