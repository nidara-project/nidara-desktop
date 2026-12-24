// SPDX-License-Identifier: LGPL-3.0-or-later
//! The separator, the level bar and the link (VIEW.md §35): where they are placed and what a
//! reader hears of them.
use crate::{tests::style, *};
use std::time::Instant;

fn lay(view: &Node) -> ViewState {
    let mut s = ViewState::new(100);
    s.layout(
        view,
        (400., 300.),
        1.,
        crate::tests::tokens().with_types(&crate::tests::types()),
        &mut crate::tests::backend(),
        Instant::now(),
    );
    s
}

fn tree(s: &mut ViewState) -> nk_a11y::Tree {
    s.semantics(nk_a11y::Node::new(1, nk_a11y::Role::Window, "W"), 2)
}

fn said(tree: &nk_a11y::Tree, role: nk_a11y::Role) -> Vec<&nk_a11y::Node> {
    tree.nodes.values().filter(|n| n.role == role).collect()
}

#[test]
fn a_separator_is_the_kits_one_line_across_or_down_and_a_reader_hears_it() {
    let view = Node::column(
        "page",
        vec![
            Label::new("above", "Above").style(style(14.)).into(),
            Separator::new("across").into(),
            Node::row(
                "pair",
                vec![
                    Label::new("left", "Left").style(style(14.)).into(),
                    Separator::vertical("down").into(),
                    Label::new("right", "Right").style(style(14.)).into(),
                ],
            ),
        ],
    );
    let mut s = lay(&view);
    let across = s.rect(&"across/line".into()).unwrap();
    assert_eq!(across[3], 1.);
    assert_eq!(across[2], 400., "a separator spans what holds it");
    let down = s.rect(&"down/line".into()).unwrap();
    let right = s.rect(&"right".into()).unwrap();
    assert_eq!(down[2], 1.);
    assert_eq!(down[3], s.rect(&"pair".into()).unwrap()[3]);
    assert!(down[0] < right[0]);
    assert!(
        s.placed()
            .iter()
            .any(|p| p.key.0 == "across/line" && p.rule)
    );
    let tree = tree(&mut s);
    assert_eq!(said(&tree, nk_a11y::Role::Separator).len(), 2);
}

#[test]
fn a_level_bar_fills_its_share_and_a_reader_hears_its_value() {
    let view = Node::column(
        "page",
        vec![
            LevelBar::new("battery", 30.)
                .range(0., 100.)
                .low(25., 10.)
                .name("Battery")
                .into(),
        ],
    );
    let mut s = lay(&view);
    let r = s.rect(&"battery".into()).unwrap();
    let tk = crate::tests::tokens();
    assert!(r[3] >= tk.status.level_thickness && r[2] >= tk.status.level_width);
    let tree = tree(&mut s);
    let bars = said(&tree, nk_a11y::Role::LevelBar);
    assert_eq!(bars.len(), 1);
    assert_eq!(bars[0].name, "Battery");
    let value = bars[0].value.as_ref().expect("a value for the reader");
    assert_eq!((value.min, value.max, value.current), (0., 100., 30.));
    assert_eq!(value.text, "30%");
    assert!(
        !bars[0].actions.contains(&nk_a11y::Action::SetValue),
        "read only"
    );
}

#[test]
fn a_level_ring_is_its_size_and_a_reader_hears_the_level_not_the_text_drawn_in_it() {
    let mut s = lay(&Node::column(
        "page",
        vec![
            crate::LevelRing::new("cpu", 0.62, 56.)
                .label("62")
                .name("CPU")
                .into(),
            crate::BatteryIcon::new("battery", 2., 24.)
                .charging(true)
                .into(),
        ],
    ));
    let r = s.rect(&"cpu".into()).unwrap();
    assert_eq!((r[2].min(r[3]), r[3]), (56., 56.));
    let tree = tree(&mut s);
    let rings = said(&tree, nk_a11y::Role::LevelBar);
    assert_eq!(rings.len(), 1);
    assert_eq!(rings[0].name, "CPU");
    assert_eq!(rings[0].value.as_ref().unwrap().text, "62%");
    assert!(!tree.nodes.values().any(|n| n.name == "62"));
}

#[test]
fn a_reader_hears_progress_with_its_share() {
    let mut s = lay(&Node::column(
        "page",
        vec![crate::ProgressBar::new("copy", 0.4).name("Copying").into()],
    ));
    let tree = tree(&mut s);
    assert!(said(&tree, nk_a11y::Role::LevelBar).is_empty());
    let bars = said(&tree, nk_a11y::Role::ProgressBar);
    assert_eq!(bars.len(), 1);
    assert_eq!(bars[0].name, "Copying");
    assert_eq!(bars[0].value.as_ref().unwrap().text, "40%");
}

/// Over a picture the control it belongs to says it, and it is as big as it was placed.
#[test]
fn progress_over_a_picture_is_silent_and_takes_its_rectangle() {
    let base = Node::spacer("icon").width(48.).height(48.);
    let mut s = lay(&Overlay::new("dock", base)
        .layer_in(
            [6., 40., 36., 4.],
            crate::ProgressBar::new("copy", 0.4).over_picture([255; 4]),
        )
        .into());
    let bar = s.placed().iter().find(|p| p.key.0 == "copy").unwrap().rect;
    assert_eq!((bar[2], bar[3]), (36., 4.));
    assert!(said(&tree(&mut s), nk_a11y::Role::ProgressBar).is_empty());
}

#[test]
fn a_level_turns_warning_then_critical_past_its_marks_either_way() {
    use crate::components::{LevelBar, LevelMarks};
    let bar = |value, high| LevelBar {
        value,
        min: 0.,
        max: 100.,
        marks: Some(LevelMarks {
            warning: if high { 75. } else { 25. },
            critical: if high { 90. } else { 10. },
            high,
        }),
        name: None,
        text: None,
    };
    use crate::components::Level;
    assert_eq!(bar(50., false).level(), Level::Normal);
    assert_eq!(bar(25., false).level(), Level::Warning);
    assert_eq!(bar(10., false).level(), Level::Critical);
    assert_eq!(bar(50., true).level(), Level::Normal);
    assert_eq!(bar(75., true).level(), Level::Warning);
    assert_eq!(bar(95., true).level(), Level::Critical);
    let mut empty = bar(5., false);
    empty.max = 0.;
    assert_eq!(empty.share(), 0., "an empty range is empty, not NaN");
}

#[test]
fn a_link_is_a_control_a_reader_hears_as_a_link_with_its_address() {
    let view = Node::column(
        "page",
        vec![Link::new("site", "Nidara", "https://nidara.org").into()],
    );
    let mut s = lay(&view);
    let tree = tree(&mut s);
    let links = said(&tree, nk_a11y::Role::Link);
    assert_eq!(links.len(), 1);
    assert_eq!(links[0].name, "Nidara");
    assert_eq!(links[0].attributes["uri"], "https://nidara.org");
    assert!(links[0].actions.contains(&nk_a11y::Action::Activate));
    assert!(
        s.text()
            .baseline(&"site/label".into())
            .is_some_and(|b| b > 0.)
    );
}

/// A piece names its step and the window's type scale sizes it, so one view follows the
/// user's font size; a label is written in the step its app asks for.
#[test]
fn a_piece_brings_its_type_and_follows_the_windows_scale() {
    let view: Node = Column::new(
        "root",
        vec![
            Button::new("own", "Restart now", "noop").into(),
            Label::new("body", "Restart now").into(),
        ],
    )
    .align(Align::Start)
    .into();
    let width = |size: f32, key: &str| {
        let (tokens, types) = (crate::tests::tokens(), crate::tests::types_with(size));
        let mut s = ViewState::new(100);
        s.layout(
            &view,
            (400., 200.),
            1.,
            tokens.with_types(&types),
            &mut crate::tests::backend(),
            Instant::now(),
        );
        let key: Key = key.into();
        s.placed().iter().find(|p| p.key == key).unwrap().rect[2]
    };
    assert!(width(28., "own/label") > width(14., "own/label") * 1.8);
    assert!(width(28., "body") > width(14., "body"));
}

/// Every labelled button is written in the tokens' step, the dropdown's beside it, whatever its
/// appearance; the icon one is as tall as they are, and square.
#[test]
fn buttons_share_one_type_and_one_height() {
    let tokens = crate::tests::tokens();
    assert_eq!(
        tokens.button.font,
        (crate::Type::Small, crate::Weight::Medium)
    );
    assert_eq!(tokens.button.font, tokens.dropdown.trigger.font);
    let make = |key: &str| Button::new(key, "Restart", "go");
    let mut s = lay(&crate::Row::new(
        "root",
        vec![
            make("normal").into(),
            make("default")
                .appearance(crate::ButtonAppearance::Default)
                .into(),
            make("off").enabled(false).into(),
            Button::icon("icon", "Search", "nd-system-search", "go").into(),
        ],
    )
    .align(Align::Start)
    .into());
    let rect = |s: &ViewState, key: &str| s.placed().iter().find(|p| p.key.0 == key).unwrap().rect;
    let normal = rect(&s, "normal");
    assert_eq!(rect(&s, "default")[2..], normal[2..]);
    assert_eq!(rect(&s, "off")[2..], normal[2..]);
    assert_eq!(rect(&s, "icon")[2..], [normal[3]; 2]);
    let tree = tree(&mut s);
    let names: Vec<_> = said(&tree, nk_a11y::Role::Button)
        .iter()
        .map(|n| n.name.clone())
        .collect();
    assert_eq!(names, ["Restart", "Restart", "Restart", "Search"]);
}

/// The small one is as tall as the small icon it stands beside, whatever its appearance.
#[test]
fn a_small_button_is_as_tall_as_a_small_icon() {
    let s = lay(&crate::Row::new(
        "root",
        vec![
            Button::new("small", "Change", "go").small().into(),
            Button::new("red", "Delete", "go")
                .small()
                .appearance(crate::ButtonAppearance::Destructive)
                .into(),
            Button::small_icon("icon", "Close", "nd-window-close", "go").into(),
        ],
    )
    .align(Align::Start)
    .into());
    let height = |key: &str| s.placed().iter().find(|p| p.key.0 == key).unwrap().rect[3];
    assert_eq!(height("small"), height("icon"));
    assert_eq!(height("red"), height("icon"));
}

/// The red words of a button read on what they stand on, in both modes: 4.5:1 or more.
#[test]
fn a_destructive_button_can_be_read() {
    let file: serde_json::Value =
        serde_json::from_str(include_str!("../../../tokens/button.json")).unwrap();
    // The lightest dark page and the darkest light one that a group of rows makes.
    for (dark, page) in [(true, 0x2b as f32 / 255.), (false, 0xe5 as f32 / 255.)] {
        let mut component = file["default"].clone();
        for v in file["variants"].as_array().unwrap() {
            if v["dark"] == dark {
                for (key, value) in v.as_object().unwrap() {
                    component[key] = value.clone();
                }
            }
        }
        let b = crate::testing::button_style(&component);
        let over = |c: nk_render::Color| {
            let [r, g, b, a] = c.components;
            [r, g, b].map(|x| x * a + page * (1. - a))
        };
        let luminance = |c: [f32; 3]| {
            let l = c.map(|x| {
                if x <= 0.04045 {
                    x / 12.92
                } else {
                    ((x + 0.055) / 1.055).powf(2.4)
                }
            });
            0.2126 * l[0] + 0.7152 * l[1] + 0.0722 * l[2]
        };
        let contrast = |text: nk_render::Color, under: nk_render::Color| {
            let (a, b) = (luminance(over(text)), luminance(over(under)));
            (a.max(b) + 0.05) / (a.min(b) + 0.05)
        };
        let solid = b.confirm_destructive;
        for (what, text, under) in [
            ("offered", b.destructive.text, b.destructive.background),
            ("offered, hover", solid.text, b.destructive.hover),
            ("offered, pressed", solid.text, b.destructive.pressed),
            ("confirmed", solid.text, solid.background),
            ("confirmed, hover", solid.text, solid.hover),
            ("confirmed, pressed", solid.text, solid.pressed),
        ] {
            let c = contrast(text, under);
            assert!(c >= 4.5, "{what}, dark {dark}: {c:.2}");
        }
    }
}
