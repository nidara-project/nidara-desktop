// SPDX-License-Identifier: GPL-3.0-or-later
use super::*;
use crate::session::Raw;

fn session(keys: Json) -> Session {
    let (mut session, _) = Session::start();
    session.handle(Raw::Snapshot(Ok((
        7,
        1,
        json!({"schemaVersion": 1, "keys": keys}).to_string(),
    ))));
    session
}
fn key(value: Json) -> Json {
    json!({"type": "string", "value": value, "available": true, "writable": true})
}
/// Two screens, one wallpaper for all unless `per_screen`; A has a picture of its own.
fn keys(per_screen: bool) -> Json {
    json!({
        "wallpaper.current": {"type": "string", "value": "/w/b.jpg", "available": true,
            "writable": true, "catalogue": ["/w/a.jpg", "/w/b.jpg"]},
        "wallpaper.fit": {"type": "enum", "value": "fit", "available": true, "writable": true,
            "values": ["fill", "fit", "center", "color"]},
        "wallpaper.color": {"type": "string", "value": "#000000", "available": true,
            "writable": true, "ui": {"control": "swatches", "options": [
                {"value": "#000000", "i18n": "settings.wallpaper.color.black"},
                {"value": "#1c2a48", "i18n": "settings.wallpaper.color.navy"}]}},
        "wallpaper.perMonitor": {"type": "boolean", "value": per_screen, "available": true,
            "writable": true},
        "wallpaper.monitors": key(json!(r##"{"DEL A":{"path":"/home/me/own.png","color":"#1c2a48"},"BOE B":{"fit":"color"}}"##)),
        "wallpaper.rotateMinutes": {"type": "number", "value": 45, "available": true,
            "writable": true, "min": 1, "max": 1440},
    })
}
fn output(identity: &str, number: u32) -> Output {
    Output {
        id: format!("o{number}"),
        identity: identity.into(),
        connector: format!("DP-{number}"),
        internal: false,
        enabled: true,
        powered: true,
        make: "Make".into(),
        model: "Model".into(),
        serial: String::new(),
        physical_width_mm: 0,
        physical_height_mm: 0,
        modes: vec![],
        current_mode: String::new(),
        scale: 1.,
        transform: "normal".into(),
        x: 0,
        y: 0,
        vrr_supported: false,
        vrr: "off".into(),
        vrr_enabled: false,
        number,
    }
}
fn page() -> Wallpaper {
    Wallpaper {
        outputs: vec![output("DEL A", 1), output("BOE B", 2)],
        ..Default::default()
    }
}
fn monitors_written(effect: Effect) -> Json {
    match effect {
        Effect::Apply(MONITORS, Value::Text(t)) => serde_json::from_str(&t).unwrap(),
        other => panic!("expected wallpaper.monitors, got {other:?}"),
    }
}

#[test]
fn a_screen_shows_its_own_fields_and_every_screen_s_for_the_rest() {
    let s = session(keys(true));
    let mut p = page();
    // The first screen until another is chosen: its own picture and colour, the common fit.
    assert_eq!(
        p.choice(&s),
        Choice {
            path: "/home/me/own.png".into(),
            fit: "fit".into(),
            color: "#1c2a48".into()
        }
    );
    assert_eq!(
        p.act("screen", Some(nk::Value::Index(1)), &s),
        Effect::Redraw
    );
    assert_eq!(
        p.choice(&s),
        Choice {
            path: "/w/b.jpg".into(),
            fit: "color".into(),
            color: "#000000".into()
        }
    );
    // With one wallpaper for all, the screens' own entries are kept but not shown.
    let all = session(keys(false));
    assert_eq!(p.choice(&all).path, "/w/b.jpg");
    assert_eq!(p.choice(&all).fit, "fit");
    // One per screen before Display1 has named the screens: every screen's.
    assert_eq!(Wallpaper::default().choice(&s).path, "/w/b.jpg");
}

#[test]
fn one_screen_s_choice_goes_into_its_entry_and_leaves_the_other_s() {
    let s = session(keys(true));
    let mut p = page();
    let written = monitors_written(p.act("picture", Some(nk::Value::Index(0)), &s));
    assert_eq!(
        written,
        json!({"DEL A": {"path": "/w/a.jpg", "color": "#1c2a48"}, "BOE B": {"fit": "color"}})
    );
    p.act("screen", Some(nk::Value::Index(1)), &s);
    let written = monitors_written(p.act("fit", Some(nk::Value::Index(2)), &s));
    assert_eq!(written["BOE B"], json!({"fit": "center"}));
    assert_eq!(written["DEL A"]["path"], "/home/me/own.png");
    let written = monitors_written(p.act("color", Some(nk::Value::Index(1)), &s));
    assert_eq!(
        written["BOE B"],
        json!({"fit": "color", "color": "#1c2a48"})
    );
    let written = monitors_written(p.chosen(Path::new("/home/me/new.png"), &s));
    assert_eq!(written["BOE B"]["path"], "/home/me/new.png");
    // A screen with no entry yet gets one.
    let none = session(json!({
        "wallpaper.current": {"type": "string", "value": "", "available": true, "writable": true,
            "catalogue": ["/w/a.jpg"]},
        "wallpaper.perMonitor": {"type": "boolean", "value": true, "available": true, "writable": true},
        "wallpaper.monitors": key(json!("{}")),
    }));
    let written = monitors_written(page().act("picture", Some(nk::Value::Index(0)), &none));
    assert_eq!(written, json!({"DEL A": {"path": "/w/a.jpg"}}));
}

#[test]
fn one_wallpaper_for_all_is_written_to_its_own_keys() {
    let s = session(keys(false));
    let mut p = page();
    assert_eq!(
        p.act("picture", Some(nk::Value::Index(0)), &s),
        Effect::Apply(CURRENT, Value::Text("/w/a.jpg".into()))
    );
    assert_eq!(
        p.act("fit", Some(nk::Value::Index(3)), &s),
        Effect::Apply(FIT, Value::Text("color".into()))
    );
    assert_eq!(
        p.act("color", Some(nk::Value::Index(1)), &s),
        Effect::Apply(COLOR, Value::Text("#1c2a48".into()))
    );
    assert_eq!(
        p.chosen(Path::new("/home/me/x.png"), &s),
        Effect::Apply(CURRENT, Value::Text("/home/me/x.png".into()))
    );
    assert_eq!(p.act("browse", None, &s), Effect::ChoosePicture);
    assert_eq!(p.act("folder", None, &s), Effect::ChooseFolder);
    // An index past the end, or no index, writes nothing.
    for (action, value) in [
        ("picture", Some(nk::Value::Index(9))),
        ("fit", Some(nk::Value::Index(9))),
        ("color", Some(nk::Value::Index(9))),
        ("every", Some(nk::Value::Index(9))),
        ("screen", Some(nk::Value::Index(9))),
        ("picture", None),
        ("unknown", None),
    ] {
        assert_eq!(p.act(action, value, &s), Effect::None, "{action}");
    }
}

#[test]
fn the_tiles_are_nidara_s_wallpapers_then_the_picture_shown_if_it_is_none_of_them() {
    let all = session(keys(false));
    let p = page();
    assert_eq!(p.tiles(&all), vec!["/w/a.jpg", "/w/b.jpg"]);
    let own = session(keys(true));
    assert_eq!(
        p.tiles(&own),
        vec!["/w/a.jpg", "/w/b.jpg", "/home/me/own.png"]
    );
    assert_eq!(named("/home/me/own.png"), "own");
}

#[test]
fn colours_are_config1_s_then_the_one_shown_and_intervals_include_the_one_set() {
    let s = session(keys(false));
    assert_eq!(
        color_options(&s, "#abcdef").unwrap(),
        vec![
            (
                "#000000".into(),
                Some("settings.wallpaper.color.black".into())
            ),
            (
                "#1c2a48".into(),
                Some("settings.wallpaper.color.navy".into())
            ),
            ("#abcdef".into(), None),
        ]
    );
    assert_eq!(color_options(&s, "#000000").unwrap().len(), 2);
    // 45, set elsewhere, sits among the offered intervals in order.
    assert_eq!(Wallpaper::every(&s), vec![1, 5, 15, 30, 45, 60, 1440]);
    assert_eq!(
        page().act("every", Some(nk::Value::Index(4)), &s),
        Effect::Apply(MINUTES, Value::Number(45.))
    );
    assert_eq!(
        page().act("every", Some(nk::Value::Index(6)), &s),
        Effect::Apply(MINUTES, Value::Number(1440.))
    );
}

#[test]
fn the_pictures_are_decoded_off_the_page_and_the_colour_alone_is_its_colour() {
    let dir = std::env::temp_dir().join(format!("nk-wallpaper-page-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("red.png");
    image::RgbImage::from_pixel(32, 18, image::Rgb([200, 10, 10]))
        .save(&file)
        .unwrap();
    let path = file.to_string_lossy().into_owned();
    let s = session(json!({
        "wallpaper.current": {"type": "string", "value": path, "available": true,
            "writable": true, "catalogue": [path]},
        "wallpaper.fit": {"type": "enum", "value": "fill", "available": true, "writable": true,
            "values": ["fill", "color"]},
        "wallpaper.color": key(json!("#1c2a48")),
    }));
    let mut p = Wallpaper::default();
    let first = p.pictures(&s, (16, 9));
    assert!(first.is_empty(), "nothing is decoded on the page's thread");
    assert!(p.busy());
    let limit = std::time::Instant::now() + std::time::Duration::from_secs(10);
    let mut shown = HashMap::new();
    while shown.len() < 2 {
        assert!(
            std::time::Instant::now() < limit,
            "the decoder never answered"
        );
        if p.poll() {
            shown = p.pictures(&s, (16, 9));
        }
        std::thread::yield_now();
    }
    let tile = &shown[&id("tile", &path)];
    assert_eq!(tile.size(), (16, 9));
    let preview = &shown[&id("preview", &path)];
    assert_eq!(preview.size(), PREVIEW_DECODE);
    assert!(!p.busy());
    // A file that does not decode is asked for once, and shows its frame.
    let bad = dir.join("bad.png");
    std::fs::write(&bad, b"not a picture").unwrap();
    let bad = bad.to_string_lossy().into_owned();
    let broken = session(json!({
        "wallpaper.current": {"type": "string", "value": bad, "available": true,
            "writable": true, "catalogue": []},
    }));
    let mut p = Wallpaper::default();
    p.pictures(&broken, (16, 9));
    while p.busy() {
        assert!(
            std::time::Instant::now() < limit,
            "the decoder never answered"
        );
        p.poll();
        std::thread::yield_now();
    }
    assert!(p.pictures(&broken, (16, 9)).is_empty());
    assert!(!p.busy(), "a failed picture is not asked for again");
    // The colour alone: one pixel of it, nothing to decode.
    let colour = session(json!({
        "wallpaper.current": key(json!(path)),
        "wallpaper.fit": {"type": "enum", "value": "color", "available": true, "writable": true,
            "values": ["fill", "color"]},
        "wallpaper.color": key(json!("#1c2a48")),
    }));
    let mut p = Wallpaper::default();
    let shown = p.pictures(&colour, (16, 9));
    let one = &shown[&id("color", "#1c2a48")];
    assert_eq!(one.size(), (1, 1));
    assert_eq!(pixel("#1c2a48"), Some([0x1c, 0x2a, 0x48, 255]));
    assert_eq!(pixel("#1c2a4"), None);
    assert_eq!(pixel("1c2a48"), None);
    assert!(!shown.contains_key(&id("preview", &path)));
    let _ = std::fs::remove_dir_all(&dir);
}
