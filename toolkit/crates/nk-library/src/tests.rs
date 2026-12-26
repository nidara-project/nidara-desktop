// SPDX-License-Identifier: LGPL-3.0-or-later
//! The library's pieces laid out, drawn, read and pressed without a display.
use crate::{assemblies::*, *};
use nk_text::TextStyle;
use nk_view::{
    making::Make,
    testing::{rect, *},
    *,
};
use serde_json::json;
use std::time::{Duration, Instant};

#[test]
fn a_badge_is_a_pill_around_its_text_that_readers_hear_and_tab_passes_by() {
    let view = Node::column(
        "col",
        vec![
            Badge::new("b", "Sandboxed").into(),
            Badge::new("i", "Custom icon").icon("nd-network-vpn").into(),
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

/// Where the page starts to be read, beside the sidebar.
fn page_edge(s: &ViewState) -> f64 {
    rect(s, WindowChromeStyle::PAGE)[0]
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
        [0., 0., 1100., 700.],
        "one layer, to every edge of the window"
    );
    assert_eq!(page_edge(&s), 250., "clear of the sidebar");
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
    assert_eq!(page_edge(&s), 125.);
    // Closed: no glass, the page from the window's edge.
    let mut s = open(0., false);
    assert!(s.frame(&tokens(), Instant::now()).panes.is_empty());
    assert_eq!(page_edge(&s), 0.);
    // Narrow: open over the page, which keeps the whole width.
    let s = open(1., true);
    assert_eq!(rect(&s, "frame/side")[0], 8.);
    assert_eq!(page_edge(&s), 0.);
    // Over the page the band's buttons still start past the sidebar's glass, never over it:
    // the band follows the sidebar's edge (`slid`), not the page's room, which is none.
    let side = rect(&s, "frame/side");
    let b = band(&f, f.slid(1.), Some(nk_wayland::ControlsSide::Right));
    assert!(rect(&b, "band/sidebar/glass")[0] >= side[0] + side[2]);
    assert_eq!(f.header_rect((1100., 700.), 250.), [250., 0., 850., 68.]);
    let graded = f.graded(850., 68., 1., 1.);
    assert_eq!(graded.len(), 3);
    assert_eq!(graded[2].pane.y + graded[2].pane.height, 68.);
}

fn band(f: &WindowChromeStyle, room: f64, side: Option<nk_wayland::ControlsSide>) -> ViewState {
    band_of(f, room, side, true)
}

fn band_of(
    f: &WindowChromeStyle,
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
        HeaderBar {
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
        Some(SidebarLayout::SIDEBAR.to_string())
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
            s.rect(&Key::from(key)).is_none(),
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
    let mut sb = Sidebar::default();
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

/// A sidebar of three entries on glass, `selected` the page shown.
fn sidebar(selected: usize) -> Node {
    let entries = ["General", "Display", "Sound"]
        .iter()
        .enumerate()
        .map(|(i, title)| {
            SidebarEntry::new(format!("nav/{i}"), *title, "nd-globe", format!("page:{i}"))
                .selected(i == selected)
                .into()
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
        let pill = rect(&s, "pill")[0] - page_edge(&s);
        let mut worst: f64 = 0.;
        for (n, shown) in [0.9, 0.75, 0.5, 0.25].into_iter().enumerate() {
            step(
                &mut s,
                shown,
                at + Duration::from_millis(16 * (n as u64 + 1)),
            );
            let side = 8. - (250. - (250. * shown).round());
            let edge = page_edge(&s);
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

fn samples(key: &str, chosen: usize, disabled: bool) -> Node {
    ColorSwatches::new(key, "Accent colour", "accent", sample_colors(), chosen)
        .enabled(!disabled)
        .into()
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
    let s = crate::style::swatch_from(source, &set).unwrap();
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
        assert!(
            crate::style::swatch_from(&c, &set).is_err(),
            "missing {key}"
        );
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
        assert!(crate::style::swatch_from(&c, &set).is_err(), "bad {key}");
    }
    assert!(crate::style::swatch_from(source, &json!({"tokens":{}})).is_err());
    assert!(crate::style::swatch_from(&json!(null), &set).is_err());
}

#[test]
fn swatches_measure_diameter_ring_and_gap_from_tokens() {
    let mut t = tokens();
    t.sheet = sheet(|c| {
        let swatch = &mut c["choices"]["swatch"];
        swatch["diameter"] = json!(40);
        swatch["ring"] = json!(4);
        swatch["gap"] = json!(12);
    });
    let n: Node = ColorSwatches::new("sw", "Accent", "pick", sample_colors(), 0).into();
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
            SegmentedControl::new(
                "seg",
                "Size",
                "size",
                vec!["Small".into(), "Large".into()],
                1,
            )
            .into(),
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

/// #1148: a crumb said which folder and a switch which state only in the app's head; the
/// click reached the app with no value, and the app ignored it.
#[test]
fn a_path_crumb_and_a_switch_report_their_value_when_clicked() {
    let path = std::path::PathBuf::from("/home/u/Docs");
    let view: Node = Column::new(
        "root",
        vec![
            PathBar::new("bar", &path, "crumb").into(),
            ListRow::new("row", "Hidden")
                .trailing(Switch::new("sw", "Hidden", "hidden", false))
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

const HALVES: (u32, u32) = (400, 200);

fn cropper(crop: Crop) -> Node {
    ImageCropper::new("c", "Picture", "Zoom", "crop", "photo", HALVES, crop)
        .description("Drag it, or use the arrow keys")
        .into()
}

#[test]
fn a_crop_is_a_square_inside_its_picture() {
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
    let mut s = laid(&cropper(Crop::whole(HALVES)), (400., 420.), 1.);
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
    let moved = Crop {
        x: 80.,
        y: 0.,
        side: 200.,
    };
    assert_eq!(live.value, Some(Value::custom(moved)));
    // Past the picture's edge it stops there.
    s.pointer_motion(centre.0 + 300., centre.1);
    let edge = s.take_drag_change().unwrap();
    assert_eq!(edge.value, Some(Value::custom(Crop { x: 0., ..moved })));
    let end = s.button(false, now).expect("released, it activates");
    assert_eq!(end.value, Some(Value::custom(Crop { x: 0., ..moved })));
    assert_eq!(
        s.typed_value(&"c".into()),
        Some(Value::custom(Crop { x: 0., ..moved })),
        "shown where it was left until the app shows its own"
    );

    // The app shows the whole picture again; the arrows move it a twentieth of the square.
    let mut s = laid(&cropper(Crop::whole(HALVES)), (400., 420.), 1.);
    s.pointer_motion(centre.0, centre.1);
    s.button(true, now);
    s.button(false, now);
    assert_eq!(s.focus(), Some(&Key::from("c")));
    let left = s.key(KeyInput::Left).expect("an arrow moves it");
    assert_eq!(
        left.value,
        Some(Value::custom(Crop {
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
    let crop = ImageCropper::apply(Crop::whole(HALVES), HALVES, zoom.value.as_ref());
    assert_eq!(
        crop,
        Some(Crop {
            x: 150.,
            y: 50.,
            side: 100.
        })
    );
    assert_eq!(
        ImageCropper::apply(Crop::whole(HALVES), HALVES, Some(&Value::Bool(true))),
        None
    );
}

#[test]
fn a_reader_hears_the_picture_and_its_zoom_slider() {
    let mut s = laid(&cropper(Crop::whole(HALVES)), (400., 420.), 1.);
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
    let node = cropper(Crop::whole(HALVES));
    let t = tokens();
    let mut s = laid(&node, (400., 420.), 1.);
    let mut glyphs = glyphs();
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

/// A path of pages: "list" at the bottom, then "item" pushed over it when `pushed`.
fn nav(pushed: bool) -> Node {
    let list = || -> Node {
        Column::new(
            "list",
            vec![Entry::new("list/filter", "Filter", "edit", "").into()],
        )
        .into()
    };
    let mut path = vec![if pushed {
        NavigationPage::lazy("list", "Files")
    } else {
        NavigationPage::new("list", "Files", list())
    }];
    if pushed {
        path.push(NavigationPage::new(
            "item",
            "Properties",
            Node::text("item/line", "Size", style(14.)),
        ));
    }
    NavigationStack::with_header("nav", path, "back").into()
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

fn empty(width: f64, offer: bool) -> ViewState {
    let mut e = EmptyState::new("empty", "nd-folder", "No Files Here").description(
        "Files you put in this folder show up here. Drag some in, or make a new one from the menu.",
    );
    if offer {
        e = e.child(Button::new("empty/new", "New Folder", "new-folder"));
    }
    laid(&e.into(), (width, 600.), 1.)
}

#[test]
fn an_empty_state_centres_its_texts_at_most_the_tokens_width() {
    let max = tokens().notice().empty_width;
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
    assert_eq!(icon[2], tokens().notice().empty_icon);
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
    let e = EmptyState::new("empty", "nd-folder", "Loading Files").loading();
    let s = laid(&e.into(), (600., 600.), 1.);
    assert!(s.rect(&Key::from("empty/icon")).is_none());
    assert!(s.rect(&Key::from("empty/spinner")).is_some());
    assert!(s.animating());
}

fn toasted(toast: Option<Toast>) -> Node {
    ToastOverlay::new(
        "page",
        Node::column(
            "content",
            vec![Button::new("content/go", "Go", "go").into()],
        ),
        toast,
    )
    .into()
}

fn saved() -> Toast {
    Toast::new("saved", "File saved", "dismiss", "Close").button("Undo", "undo")
}

#[test]
fn a_toast_reports_its_dismiss_action_with_its_id_when_its_time_is_up() {
    let t0 = Instant::now();
    let mut s = laid(&toasted(None), (400., 300.), 1.);
    relaid(&mut s, &toasted(Some(saved())), t0);
    let after = tokens().notice().toast_timeout;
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
    let next =
        Toast::new("moved", "File moved", "dismiss", "Close").timeout(Duration::from_secs(1));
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
    let after = tokens().notice().toast_timeout;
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
fn a_long_message_wraps_and_its_button_keeps_its_label_whole() {
    let t0 = Instant::now();
    let button = |title: &str| {
        let toast = Toast::new("a", title, "dismiss", "Close").button("Undo this", "undo");
        let mut s = laid(&toasted(Some(toast)), (360., 300.), 1.);
        settle(&mut s, &tokens(), &mut backend(), t0);
        rect(&s, "page/button")[2]
    };
    assert_eq!(button(&"a long message ".repeat(8)), button("Short"));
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
    let inset = tokens().spacing.px(tokens().notice().toast_inset);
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

#[test]
fn a_tile_with_no_control_is_one_named_group_saying_what_it_shows() {
    use crate::assemblies::{Tile, TileContent, TileSize};
    let tile = tokens().tile();
    let base = TextStyle::default();
    let gauge = Tile::new(
        "gauge",
        TileSize::Wide,
        TileContent::Custom(Box::new(Node::column(
            "gauge/rings",
            vec![Node::slot("gauge/ring", 34.)],
        ))),
        &tile,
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

/// A toggle whose badge shows its state is told as on, and its glass is any other tile's.
#[test]
fn a_tile_lit_in_its_badge_leaves_its_own_glass_alone() {
    use crate::assemblies::{Tile, TileContent, TileSize};
    let tokens = tokens();
    let style = tokens.tile();
    let base = TextStyle::default();
    let tile = |lit| {
        Tile::new(
            "dark",
            TileSize::Wide,
            TileContent::Badge {
                icon: "nd-weather-clear-night".into(),
                title: "Appearance".into(),
                subtitle: "Dark".into(),
                toggle: None,
                lit,
            },
            &style,
            &base,
        )
        .control("dark/tile", "Appearance")
        .toggle_in_badge()
    };
    for lit in [false, true] {
        let mut state = laid(&tile(lit).into(), (200., 100.), 1.);
        let whole = state.rect(&Key::from("dark/tile")).unwrap();
        let frame = state.frame(&tokens, std::time::Instant::now());
        let over: Vec<_> = frame
            .states
            .iter()
            .filter(|s| [s.bounds.x, s.bounds.y, s.bounds.width, s.bounds.height] == whole)
            .collect();
        assert!(!over.is_empty());
        assert!(over.iter().all(|s| s.wash[3] == 0.), "lit {lit}: {over:?}");
        let tree = state.semantics(nk_a11y::Node::new(1, nk_a11y::Role::Window, "Test"), 2);
        let told = tree
            .nodes
            .values()
            .find(|n| n.name == "Appearance")
            .unwrap();
        assert_eq!(told.states.checked, lit);
    }
}

/// A sidebar keeps its chosen page in view when the choice changes, as a page opened from
/// elsewhere would otherwise be chosen out of sight; the same choice laid out again leaves a
/// scroll the user made where it is.
#[test]
fn a_sidebar_brings_a_new_choice_into_view_and_leaves_the_users_scroll_alone() {
    let list = |chosen: usize| -> Node {
        SidebarList::new("side")
            .entries((0..30).map(|i| {
                SidebarEntry::new(
                    format!("side/{i}"),
                    format!("Page {i}"),
                    "nd-globe",
                    format!("page:{i}"),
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
fn a_section_keeps_its_heading_and_note_close_and_sections_apart() {
    let section = |k: &str, note: &str| {
        Section::new(
            k,
            "Group",
            Group::new(
                format!("{k}/card"),
                ListRow::new(format!("{k}/item"), "Item"),
            ),
        )
        .footer(note)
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
        "Group",
        Group::new("card", ListRow::new("item", "Item")),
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
        assert_eq!(rect("section/heading")[0], rect("item/title")[0]);
    }
}

#[test]
fn a_sidebar_entrys_glyph_is_the_headers() {
    let r = rect(&laid(&sidebar(0), (300., 200.), 1.), "nav/0/icon");
    assert_eq!((r[2], r[3]), (frame_style().icon, frame_style().icon));
}

#[test]
fn a_tall_slider_shows_its_value_over_its_icon_inside_the_tile() {
    use crate::assemblies::{SliderTile, TileSize};
    let tile = tokens().tile();
    let base = TextStyle::default();
    let slider = SliderTile::new(
        "volume",
        TileSize::Tall,
        "volume/slider",
        nk_view::SliderRange::new(0., 100., 5., 80.).unit("%"),
        ("nd-audio-volume-low", 16., "nd-audio-volume-high"),
        &tile,
        &base,
    );
    let height = 2. * tile.cell + tile.gap;
    let s = laid(
        &Node::from(slider).width(tile.cell).height(height),
        (tile.cell, height),
        1.,
    );
    let at = |part: &str| s.rect(&Key::from(part)).unwrap();
    let (value, icon) = (at("volume/value"), at("volume/icon"));
    assert!(value[2] > 0. && value[3] > 0., "{value:?}");
    assert!(value[1] + value[3] <= icon[1], "{value:?} {icon:?}");
    assert!(icon[1] + icon[3] <= height, "{icon:?}");
    for r in [value, icon] {
        assert!((r[0] + r[2] / 2. - tile.cell / 2.).abs() <= 1., "{r:?}");
    }
}

/// The search over a sidebar's list is glass on a layer of its own; the list starts below it,
/// goes on under it, and a line leaving by the top fades out instead of being cut.
#[test]
fn a_sidebars_search_is_glass_its_list_passes_under() {
    let look = nk_view::testing::window().look().clone();
    let list = || -> Node {
        SidebarList::new("side")
            .search(
                SearchEntry::new("find", "Search", "find", "", "Clear"),
                &look,
            )
            .entries((0..30).map(|i| {
                SidebarEntry::new(format!("side/{i}"), format!("Page {i}"), "nd-globe", "page")
            }))
            .into()
    };
    let (t, ty) = (tokens(), types());
    let mut s = ViewState::new(1000);
    let lay = |s: &mut ViewState| {
        let look = t.with_types(&ty);
        s.layout(
            &list(),
            (240., 300.),
            1.,
            look,
            &mut backend(),
            Instant::now(),
        );
    };
    lay(&mut s);
    let field = rect(&s, "find/glass");
    let first = rect(&s, "side/0")[1];
    assert!(first >= field[1] + field[3], "below the field at rest");
    assert_eq!(rect(&s, "side/scroll")[1], 0., "the list goes under it");
    s.scroll_region(&"side/scroll".into(), ScrollBy::Pixels(first + 10.));
    lay(&mut s);
    assert!(rect(&s, "side/0")[1] < 0.);
    let alpha = |key: &str| placed(&s, key).alpha;
    assert!(alpha("side/0") > 0. && alpha("side/0") < 1.);
    assert_eq!(alpha("side/3"), 1.);
}

/// The strip brings its chosen picture to the middle, builds only what shows, goes on under
/// what lies before it, and answers the wheel, the pointer and the arrows.
#[test]
fn a_film_strip_centres_its_choice_and_scrolls_across() {
    let (t, ty) = (tokens(), types());
    let strip = |chosen: usize| -> Node {
        let films = (0..200).map(|i| (format!("p{i}"), format!("Picture {i}"), String::new()));
        let strip = FilmStrip::new("strip", "Pictures", "choose", films, Some(chosen), 72.);
        Node::from(nk_view::Row::new(
            "page",
            vec![strip.open("open").grow().into()],
        ))
        .margin_resolved(0., 0., 0., 100.)
    };
    let mut s = ViewState::new(1000);
    let settle = |s: &mut ViewState, chosen: usize| {
        for _ in 0..4 {
            let look = t.with_types(&ty);
            s.set_reduced_motion(true);
            s.layout(
                &strip(chosen),
                (500., 78.),
                1.,
                look,
                &mut backend(),
                Instant::now(),
            );
        }
    };
    settle(&mut s, 0);
    assert_eq!(rect(&s, "strip/film/0")[0], 100.);
    settle(&mut s, 50);
    let film = rect(&s, "strip/film/50");
    assert!(
        (film[0] + 36. - 300.).abs() <= 1.,
        "in the middle: {film:?}"
    );
    let first = (0..200).find(|i| s.rect(&format!("strip/film/{i}").into()).is_some());
    let first = rect(&s, &format!("strip/film/{}", first.unwrap()));
    assert!(first[0] < 100., "it goes on before its start");
    assert!(s.rect(&"strip/film/80".into()).is_none(), "only what shows");
    s.pointer_motion(300., 30.);
    assert!(s.scroll(ScrollBy::Pixels(80.)));
    settle(&mut s, 50);
    assert_eq!(rect(&s, "strip/film/50")[0], film[0] - 80.);
    assert!(s.scroll_across(ScrollBy::Pixels(-80.)));
    settle(&mut s, 50);
    assert_eq!(rect(&s, "strip/film/50")[0], film[0]);
    let press = |s: &mut ViewState| {
        let down = s.button(true, Instant::now());
        down.or(s.button(false, Instant::now()))
    };
    let chosen = press(&mut s).expect("a press chooses");
    assert_eq!(
        (chosen.action.as_str(), chosen.value),
        ("choose", Some(Value::Index(50)))
    );
    assert_eq!(press(&mut s).expect("again opens").action, "open");
    let next = s.key(nk_view::KeyInput::Right).expect("an arrow chooses");
    assert_eq!(next.value, Some(Value::Index(51)));
}
