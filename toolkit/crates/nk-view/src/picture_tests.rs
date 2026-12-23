// SPDX-License-Identifier: LGPL-3.0-or-later
//! `nk::Picture` and `nk::PictureGrid` (#1146): their measures, keys, readers and paint.
use crate::tests::{backend, tokens, types};
use crate::{components::*, *};
use std::{sync::Arc, time::Instant};

const NAMES: [&str; 5] = ["Chroma", "Emerald", "Midnight", "Sunset", "Violet"];

fn grid(
    chosen: Option<usize>,
    columns: usize,
    on: bool,
    shown: Option<(usize, FixedState)>,
) -> Node {
    let pictures = NAMES
        .iter()
        .map(|n| (n.to_lowercase(), (*n).to_owned()))
        .collect();
    let mut g =
        crate::PictureGrid::new("g", "Wallpaper", "pick", pictures, chosen, columns).enabled(on);
    if let Some((i, s)) = shown {
        g = g.sample_state(i, s);
    }
    crate::Column::new(
        "page",
        vec![
            g.into(),
            crate::Button::new("after", "After", "after").into(),
        ],
    )
    .padding(Padding::all(Space::S3))
    .into()
}
fn laid(view: &Node, size: (f64, f64)) -> ViewState {
    let mut s = ViewState::new(1000);
    s.layout(
        view,
        size,
        1.,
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
fn focus(s: &ViewState) -> Option<&str> {
    s.focus().map(|k| k.0.as_str())
}
/// A 400×200 picture: its left half red, its right half blue.
fn halves() -> Arc<nk_render::Raster> {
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
    Arc::new(nk_render::Raster::from_rgba(400, 200, px).unwrap())
}
/// Painted at scale 1, with every picture of `names` supplied as `halves`, or none.
fn painted(view: &Node, (w, h): (u16, u16), names: &[&str]) -> (ViewState, Vec<u8>) {
    let t = tokens();
    let mut s = laid(view, (f64::from(w), f64::from(h)));
    let reference =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../assets/icons/nidara");
    let mut glyphs = crate::Glyphs::new(nk_icons::Icons::new("", &[], &reference).unwrap());
    glyphs.set_pictures(names.iter().map(|n| ((*n).to_owned(), halves())).collect());
    let mut c = nk_render::Canvas::new(w, h, 1.);
    s.frame(&t, Instant::now());
    s.paint_with_glyphs(&mut c, t.with_types(&types()), &mut glyphs, None, false)
        .unwrap();
    (s, c.finish())
}
fn bgra(px: &[u8], w: usize, (x, y): (f64, f64)) -> [u8; 4] {
    let i = (y as usize * w + x as usize) * 4;
    [px[i], px[i + 1], px[i + 2], px[i + 3]]
}
const ALL: [&str; 5] = ["chroma", "emerald", "midnight", "sunset", "violet"];

#[test]
fn picture_tokens_are_whole_or_rejected() {
    let set = serde_json::json!({"tokens": {"--nidara-border": "#ffffff",
        "--nidara-surface": "#000000", "--nidara-surface-strong": "#ffffff",
        "--nidara-accent": "#0088ff"}});
    let radii = crate::tokens::Radii::from_static(&serde_json::json!({"ts": {"RADIUS":
        {"xs": 4, "sm": 8, "md": 12, "lg": 16, "xl": 20}}}))
    .unwrap();
    let file: serde_json::Value =
        serde_json::from_str(include_str!("../../../tokens/picture.json")).unwrap();
    let whole = &file["default"];
    let s = crate::tokens::picture_from(whole, &set, &radii).unwrap();
    assert_eq!((s.radius, s.grid.radius), (12., 8.));
    assert_eq!(
        s.grid.tile(),
        (88., 53.),
        "the picture inside padding and border"
    );
    assert_eq!(s.grid.decode, (160, 90));
    let broken = |path: &[&str], v: serde_json::Value| {
        let mut c = whole.clone();
        let (last, parents) = path.split_last().unwrap();
        let at = parents.iter().fold(&mut c, |c, k| &mut c[*k]);
        at[*last] = v;
        crate::tokens::picture_from(&c, &set, &radii).is_err()
    };
    assert!(broken(&["grid", "width"], serde_json::Value::Null));
    assert!(broken(&["grid", "width"], 0.into()));
    assert!(broken(&["grid", "decodeWidth"], 160.5.into()));
    assert!(
        broken(&["grid", "innerInset"], 9.into()),
        "rounder inside than out"
    );
    assert!(broken(&["grid", "selected"], "--nidara-missing".into()));
    assert!(broken(&["radius"], "huge".into()));
}

#[test]
fn a_picture_grid_lays_its_tiles_in_rows_from_the_tokens() {
    let s = laid(&grid(Some(1), 3, true, None), (500., 300.));
    let (w, h) = tokens().picture.grid.tile();
    let gap = tokens().picture.grid.gap;
    let (a, b, d) = (rect(&s, "g/0"), rect(&s, "g/1"), rect(&s, "g/3"));
    assert_eq!((a[2], a[3]), (w, h));
    assert_eq!(b[0] - a[0] - a[2], gap, "across");
    assert_eq!(b[1], a[1]);
    assert_eq!(d[0], a[0], "the fourth starts the second row");
    assert_eq!(d[1] - a[1] - a[3], gap, "down");
}

#[test]
fn arrows_move_across_and_down_a_grid_and_never_choose() {
    let mut s = laid(&grid(Some(1), 3, true, None), (500., 300.));
    // One Tab stop: the chosen tile.
    s.key(KeyInput::Tab);
    assert_eq!(focus(&s), Some("g/1"));
    for (k, to) in [
        (KeyInput::Right, "g/2"),
        (KeyInput::Right, "g/3"),
        (KeyInput::Up, "g/0"),
        (KeyInput::Up, "g/0"),
        (KeyInput::Left, "g/0"),
        (KeyInput::Down, "g/3"),
        (KeyInput::Right, "g/4"),
        (KeyInput::Right, "g/4"),
        (KeyInput::Down, "g/4"),
        (KeyInput::Up, "g/1"),
        (KeyInput::Down, "g/4"),
        (KeyInput::Left, "g/3"),
    ] {
        assert!(s.key(k).is_none(), "{k:?} chose");
        assert_eq!(focus(&s), Some(to), "{k:?}");
    }
    let chosen = s.key(KeyInput::Activate).unwrap();
    assert_eq!(chosen.action, "pick");
    assert!(matches!(chosen.value, Some(Value::Index(3))));
    s.key(KeyInput::Tab);
    assert_eq!(focus(&s), Some("after"));
    s.key(KeyInput::ShiftTab);
    assert_eq!(focus(&s), Some("g/1"), "back to the chosen one");
    // Nothing chosen: the stop is the first.
    let mut none = laid(&grid(None, 3, true, None), (500., 300.));
    none.key(KeyInput::Tab);
    assert_eq!(focus(&none), Some("g/0"));
}

#[test]
fn a_reader_hears_a_list_box_of_options_the_chosen_one_selected() {
    use nk_a11y::Role;
    let mut s = laid(&grid(Some(2), 3, true, None), (500., 300.));
    let tree = s.semantics(nk_a11y::Node::new(1, Role::Window, "W"), 2);
    let list = tree
        .nodes
        .values()
        .find(|n| n.role == Role::ListBox)
        .expect("a list box");
    assert_eq!(list.name, "Wallpaper");
    let options: Vec<_> = list.children.iter().map(|id| &tree.nodes[id]).collect();
    assert_eq!(
        options.iter().map(|o| o.name.as_str()).collect::<Vec<_>>(),
        NAMES
    );
    assert!(options.iter().all(|o| o.role == Role::Option));
    assert_eq!(
        tree.selected_children(list.id)
            .iter()
            .map(|id| tree.nodes[id].name.as_str())
            .collect::<Vec<_>>(),
        ["Midnight"]
    );
    let asked = s.request(&Key::from("g/4"), true).unwrap();
    assert_eq!(asked.action, "pick");
    assert!(matches!(asked.value, Some(Value::Index(4))));
    let r = rect(&s, "g/0");
    s.pointer_motion(r[0] + r[2] / 2., r[1] + r[3] / 2.);
    s.button(true, Instant::now());
    let clicked = s.button(false, Instant::now()).unwrap();
    assert!(matches!(clicked.value, Some(Value::Index(0))));

    let mut off = laid(&grid(Some(2), 3, false, None), (500., 300.));
    off.key(KeyInput::Tab);
    assert_eq!(focus(&off), Some("after"), "no stop while it is off");
    assert!(off.request(&Key::from("g/4"), true).is_none());
    let tree = off.semantics(nk_a11y::Node::new(1, Role::Window, "W"), 2);
    assert!(
        tree.nodes
            .values()
            .filter(|n| n.role == Role::Option)
            .all(|n| n.states.disabled)
    );
}

#[test]
fn a_tile_shows_its_picture_and_its_border_marks_the_choice_and_the_pointer() {
    let size = (500, 300);
    let w = usize::from(size.0);
    let (s, px) = painted(&grid(Some(0), 3, true, None), size, &ALL);
    let (a, b) = (rect(&s, "g/0"), rect(&s, "g/1"));
    let mid = |r: Rect, dx: f64| (r[0] + dx, r[1] + r[3] / 2.);
    let edge = tokens().picture.grid.border + tokens().picture.grid.padding;
    // The picture covers the tile inside its padding: red on the left, blue on the right.
    let (red, blue) = (
        bgra(&px, w, mid(a, edge + 20.)),
        bgra(&px, w, mid(a, edge + 60.)),
    );
    assert!(red[2] > 240 && red[0] < 15, "red: {red:?}");
    assert!(blue[0] > 240 && blue[2] < 15, "blue: {blue:?}");
    // The chosen tile's border is the accent; another's is only the tile's background.
    assert_eq!(bgra(&px, w, mid(a, 1.)), [255, 136, 0, 255], "chosen");
    assert!(bgra(&px, w, mid(b, 1.))[3] < 40, "not chosen");
    // Never a wash over the picture, chosen or not.
    assert_eq!(bgra(&px, w, mid(b, edge + 20.)), red);

    let (_, hover) = painted(
        &grid(Some(0), 3, true, Some((1, FixedState::Hover))),
        size,
        &ALL,
    );
    let alpha = bgra(&hover, w, mid(b, 1.))[3];
    assert!((80..=100).contains(&alpha), "hover border {alpha}");
    let (_, off) = painted(&grid(Some(0), 3, false, None), size, &ALL);
    let alpha = bgra(&off, w, mid(a, 1.))[3];
    assert!((105..=125).contains(&alpha), "dimmed choice {alpha}");
    let (_, focused) = painted(
        &grid(Some(0), 3, true, Some((1, FixedState::Focus))),
        size,
        &ALL,
    );
    assert_eq!(bgra(&px, w, mid(b, -3.))[3], 0);
    assert!(
        bgra(&focused, w, mid(b, -3.))[3] > 200,
        "the kit's focus ring"
    );
    // Until its picture is supplied, a tile is its background.
    let (_, bare) = painted(&grid(Some(0), 3, true, None), size, &[]);
    let at = bgra(&bare, w, mid(a, edge + 20.));
    assert!(at[2] < 60, "no picture, no red: {at:?}");
}

#[test]
fn a_picture_fills_its_frame_and_is_heard_as_an_image() {
    let view: Node = crate::Row::new(
        "row",
        vec![crate::Picture::new("p", "photo", "The current wallpaper", (160., 90.)).into()],
    )
    .padding(Padding::all(Space::S3))
    // Where it sits is its row's to say: at its own size here, as a page centres it.
    .align(Align::Start)
    .into();
    let (mut s, px) = painted(&view, (220, 150), &["photo"]);
    let r = rect(&s, "p");
    assert_eq!((r[2], r[3]), (160., 90.));
    let at = |fx: f64| bgra(&px, 220, (r[0] + fx * r[2], r[1] + r[3] / 2.));
    let (red, blue) = (at(0.25), at(0.75));
    assert!(red[2] > 240 && red[0] < 15, "red: {red:?}");
    assert!(blue[0] > 240 && blue[2] < 15, "blue: {blue:?}");
    let border = bgra(&px, 220, (r[0] + 1., r[1] + r[3] / 2.));
    assert!(
        border[2] < 200 && border[3] > 0,
        "the border over the picture: {border:?}"
    );
    assert_eq!(
        bgra(&px, 220, (r[0] + 0.5, r[1] + 0.5))[3],
        0,
        "round corner"
    );
    let tree = s.semantics(nk_a11y::Node::new(1, nk_a11y::Role::Window, "W"), 2);
    let image = tree
        .nodes
        .values()
        .find(|n| n.role == nk_a11y::Role::Image)
        .expect("an image");
    assert_eq!(image.name, "The current wallpaper");
    let (_, bare) = painted(&view, (220, 150), &[]);
    let mid = bgra(&bare, 220, (r[0] + 0.25 * r[2], r[1] + r[3] / 2.));
    assert!(mid[2] < 60, "no picture, no red: {mid:?}");
}

#[test]
fn a_glass_pane_over_the_content_shows_its_pictures() {
    let pane = crate::Overlay::new("page", crate::Spacer::new("behind").height(100.)).layer(
        Align::Start,
        Align::Start,
        Padding::default(),
        crate::Frame::new(
            "pane",
            Corner::Fixed(0),
            crate::Picture::new("p", "chroma", "Half red", (80., 60.)),
        )
        .glass(),
    );
    // Glass over what the window paints is what goes on a layer: here, over a card.
    let view: Node = crate::Frame::new("card", Corner::Fixed(8), pane).into();
    let (mut s, _) = painted(&view, (200, 100), &[]);
    s.set_over([Key::from("pane")].into());
    let t = tokens();
    let mut glyphs = crate::Glyphs::new(
        nk_icons::Icons::new(
            "",
            &[],
            &std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../assets/icons/nidara"),
        )
        .unwrap(),
    );
    glyphs.set_pictures([("chroma".to_owned(), halves())].into());
    let mut c = nk_render::Canvas::new(200, 100, 1.);
    s.paint_over(
        &"pane".into(),
        &mut c,
        t.with_types(&types()),
        &mut |_, _| None,
        Some(&mut glyphs),
    )
    .unwrap();
    let r = rect(&s, "p");
    let at = (r[0] + r[2] / 4., r[1] + r[3] / 2.);
    assert_eq!(bgra(&c.finish(), 200, at), [0, 0, 255, 255]);
}

#[test]
fn a_row_starts_with_one_size_of_glyph() {
    let view: Node = crate::Column::new(
        "page",
        vec![crate::ListRow::new("row", "Region").icon("nd-globe").into()],
    )
    .into();
    let r = rect(&laid(&view, (300., 80.)), "row/icon");
    assert_eq!(
        (r[2], r[3]),
        (crate::view::ROW_GLYPH, crate::view::ROW_GLYPH)
    );
}
