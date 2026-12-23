// SPDX-License-Identifier: GPL-3.0-or-later
//! The ordinary renderer's Config1 binding and all-or-nothing page admission.
use nidara_settings::{
    Value,
    client::Editor,
    exports::Exports,
    manifest,
    session::{ApplyError, Command, Raw, Session},
    view_settings::{IconFor, Model, SEARCH, listed, ordinary},
};
use nk::Activated;
use nk::prelude::*;
use serde_json::json;
use std::{
    path::PathBuf,
    time::{Duration, Instant},
};
struct Fake {
    session: Session,
    sent: Vec<(String, Value)>,
}
impl Editor for Fake {
    fn session(&self) -> &Session {
        &self.session
    }
    fn apply(&mut self, key: &str, value: Value) -> Result<(), ApplyError> {
        if let Some(Command::Apply { key, value, .. }) = self.session.apply(key, value)? {
            self.sent.push((key, value));
        }
        Ok(())
    }
}
fn fixture(release: bool) -> (Fake, Exports, Model) {
    let root = std::env::var_os("NK_SETTINGS_DATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../build/settings-data")
        });
    let mut e = Exports::load(&root).expect("generate settings-data before running Settings tests");
    e.pages=manifest::parse(&json!([
        {"id":"one","kind":"preference","label":"settings.native.application","groups":[{"items":["switch","segment","slider","dropdown"]}]},
        {"id":"two","kind":"preference","label":"settings.native.application","groups":[{"items":["switch"]}]}
    ])).unwrap();
    let (mut session, _) = Session::start();
    session.handle(Raw::Snapshot(Ok((7,1,json!({"schemaVersion":1,"keys":{
        "switch":{"type":"boolean","value":false,"available":true,"writable":true,"ui":{"control":"toggle","title":"Toggle"}},
        "segment":{"type":"string","value":"a","available":true,"writable":true,"ui":{"control":"segmented","title":"Segment","options":[{"value":"a","label":"A"},{"value":"b","label":"B"}]}},
        "slider":{"type":"number","value":0.2,"min":0,"max":1,"available":true,"writable":true,"ui":{"control":"slider","title":"Slider","slider":{"pct":true,"commitOnRelease":release,"debounce":32}}},
        "dropdown":{"type":"string","value":"unknown","available":true,"writable":true,"ui":{"control":"dropdown","title":"Dropdown","options":[{"value":"a","label":"A"},{"value":"b","label":"B"}]}}
    }}).to_string()))));
    let mut model = Model::default();
    model.reconcile(&e, &session);
    (
        Fake {
            session,
            sent: vec![],
        },
        e,
        model,
    )
}
fn action(name: &str, value: Option<nk::Value>) -> Activated {
    Activated {
        key: "test".into(),
        action: name.into(),
        value,
    }
}
#[test]
fn page_admission_is_recursive_and_does_not_hide_unsupported_items() {
    let (f, e, _) = fixture(false);
    assert!(ordinary(&e.pages[0], &f.session));
    for patch in [
        json!({"custom":"unknown"}),
        json!({"items":[{"custom":"unknown"}]}),
        json!({"items":[{"decoration":"unknown"}]}),
        json!({"items":[{"disclosure":"settings.native.application","items":[{"custom":"unknown"}]}]}),
    ] {
        let pages=manifest::parse(&json!([{"id":"mixed","kind":"preference","label":"settings.native.application","groups":[{"items":["switch"]},patch]}])).unwrap();
        assert!(!ordinary(&pages[0], &f.session));
    }
    let mut p = e.pages[0].clone();
    p.kind = "browser".into();
    assert!(!ordinary(&p, &f.session));
    p.kind = "preference".into();
    p.header = Some("custom".into());
    assert!(!ordinary(&p, &f.session));
    p.header = None;
    p.builder = Some("custom".into());
    assert!(!ordinary(&p, &f.session));
    p.builder = None;
    p.groups[0].items = vec![manifest::Item::Key {
        key: "missing".into(),
        visible_when: None,
        sensitive_when: None,
    }];
    assert!(!ordinary(&p, &f.session));
}
#[test]
fn switch_segment_and_dropdown_use_the_same_session_and_keep_unknown_values() {
    let (mut f, e, mut m) = fixture(false);
    let now = Instant::now();
    m.activate(action("set:switch", None), false, &mut f, &e, now)
        .unwrap();
    m.activate(
        action("set:segment:1", Some(nk::Value::Index(1))),
        false,
        &mut f,
        &e,
        now,
    )
    .unwrap();
    m.activate(
        action("set:dropdown", Some(nk::Value::Index(1))),
        false,
        &mut f,
        &e,
        now,
    )
    .unwrap();
    assert_eq!(
        f.sent,
        vec![
            ("switch".into(), Value::Bool(true)),
            ("segment".into(), Value::Text("b".into())),
            ("dropdown".into(), Value::Text("b".into()))
        ]
    );
}
#[test]
fn release_slider_never_writes_a_drag_and_commits_the_final_scaled_value() {
    let (mut f, e, mut m) = fixture(true);
    let now = Instant::now();
    m.activate(
        action("set:slider", Some(nk::Value::Number(30.))),
        true,
        &mut f,
        &e,
        now,
    )
    .unwrap();
    m.activate(
        action("set:slider", Some(nk::Value::Number(70.))),
        true,
        &mut f,
        &e,
        now + Duration::from_millis(20),
    )
    .unwrap();
    m.flush(&mut f, &e, now + Duration::from_secs(10));
    assert!(f.sent.is_empty());
    m.activate(
        action("set:slider", Some(nk::Value::Number(70.))),
        false,
        &mut f,
        &e,
        now + Duration::from_millis(30),
    )
    .unwrap();
    assert_eq!(f.sent, vec![("slider".into(), Value::Number(0.7))]);
}
#[test]
fn debounce_sends_only_the_latest_value_and_navigation_cancels_held_work() {
    let (mut f, e, mut m) = fixture(false);
    let now = Instant::now();
    for (ms, n) in [(0, 30.), (20, 70.)] {
        m.activate(
            action("set:slider", Some(nk::Value::Number(n))),
            true,
            &mut f,
            &e,
            now + Duration::from_millis(ms),
        )
        .unwrap();
    }
    m.flush(&mut f, &e, now + Duration::from_millis(50));
    assert!(f.sent.is_empty());
    m.flush(&mut f, &e, now + Duration::from_millis(53));
    assert_eq!(f.sent, vec![("slider".into(), Value::Number(0.7))]);
    let (mut f, e, mut m) = fixture(false);
    m.activate(
        action("set:slider", Some(nk::Value::Number(70.))),
        true,
        &mut f,
        &e,
        now,
    )
    .unwrap();
    assert!(
        m.activate(action("page:two", None), false, &mut f, &e, now)
            .unwrap()
    );
    m.flush(&mut f, &e, now + Duration::from_secs(1));
    assert!(f.sent.is_empty());
    assert!(
        m.activate(
            action(nk::assemblies::SidebarLayout::BACK, None),
            false,
            &mut f,
            &e,
            now
        )
        .unwrap()
    );
    assert_eq!(m.selected(), Some("one"));
    assert!(
        m.activate(
            action(nk::assemblies::SidebarLayout::FORWARD, None),
            false,
            &mut f,
            &e,
            now
        )
        .unwrap()
    );
    assert_eq!(m.selected(), Some("two"));
}
#[test]
fn owner_loss_and_hidden_or_insensitive_rows_never_send_pending_values() {
    let (mut f, mut e, mut m) = fixture(false);
    let now = Instant::now();
    let predicate = manifest::Predicate {
        key: "switch".into(),
        any_of: vec!["true".into()],
    };
    if let manifest::Item::Key { sensitive_when, .. } = &mut e.pages[0].groups[0].items[2] {
        *sensitive_when = Some(predicate);
    }
    m.activate(
        action("set:slider", Some(nk::Value::Number(70.))),
        false,
        &mut f,
        &e,
        now,
    )
    .unwrap();
    m.flush(&mut f, &e, now + Duration::from_secs(1));
    assert!(f.sent.is_empty());
    let (mut f, e, mut m) = fixture(false);
    m.activate(
        action("set:slider", Some(nk::Value::Number(70.))),
        true,
        &mut f,
        &e,
        now,
    )
    .unwrap();
    let (notices, _) = f.session.handle(Raw::Owner(false));
    m.notices(&notices, &e);
    m.flush(&mut f, &e, now + Duration::from_secs(1));
    assert!(f.sent.is_empty());
}
/// #1103 8b: the Region page writes its two keys, and only from that page. A city chosen
/// from the search is its IANA zone; the regional format is an ordinary dropdown.
#[test]
fn the_region_page_writes_the_zone_of_the_city_chosen_and_its_format() {
    let root = std::env::var_os("NK_SETTINGS_DATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../build/settings-data")
        });
    let mut e = Exports::load(&root).expect("generate settings-data before running Settings tests");
    let region = e
        .page("region")
        .expect("the manifest has a Region page")
        .clone();
    e.pages = manifest::parse(&json!([
        {"id":"one","kind":"preference","label":"settings.native.application","groups":[{"items":["switch"]}]}
    ]))
    .unwrap();
    e.pages.push(region);
    let (mut session, _) = Session::start();
    session.handle(Raw::Snapshot(Ok((7,1,json!({"schemaVersion":1,"keys":{
        "switch":{"type":"boolean","value":false,"available":true,"writable":true,"ui":{"control":"toggle","title":"Toggle"}},
        "region.timezone":{"type":"string","value":"America/Managua","available":true,"writable":true,
            "catalogue":["America/Managua","Europe/Madrid","US/Pacific"],"ui":{"title":"Change timezone"}},
        "region.language":{"type":"enum","value":"en_US.UTF-8","available":true,"writable":true,
            "values":["en_US.UTF-8","es_ES.UTF-8"],"ui":{"control":"dropdown","title":"Language",
            "options":[{"value":"en_US.UTF-8","label":"en_US.UTF-8"},{"value":"es_ES.UTF-8","label":"es_ES.UTF-8"}]}},
        "region.regionalFormat":{"type":"enum","value":"","available":true,"writable":true,
            "values":["","es_ES.UTF-8"],"ui":{"control":"dropdown","title":"Regional format",
            "options":[{"value":"","label":"Same as language"},{"value":"es_ES.UTF-8","label":"es_ES.UTF-8"}]}}
    }}).to_string()))));
    let mut f = Fake {
        session,
        sent: vec![],
    };
    let mut m = Model::default();
    m.reconcile(&e, &f.session);
    let now = Instant::now();
    let act = |m: &mut Model, f: &mut Fake, name: &str, value: Option<nk::Value>| {
        m.activate(action(name, value), false, f, &e, now).unwrap();
    };
    // From another page, the search's actions write nothing.
    act(
        &mut m,
        &mut f,
        "region:tz-edit",
        Some(nk::Value::Text("madr".into())),
    );
    act(
        &mut m,
        &mut f,
        "region:tz-choose",
        Some(nk::Value::Index(0)),
    );
    assert!(f.sent.is_empty());
    act(&mut m, &mut f, "page:region", None);
    assert_eq!(m.selected(), Some("region"));
    act(
        &mut m,
        &mut f,
        "region:tz-edit",
        Some(nk::Value::Text("madr".into())),
    );
    act(
        &mut m,
        &mut f,
        "region:tz-choose",
        Some(nk::Value::Index(0)),
    );
    act(
        &mut m,
        &mut f,
        "set:region.regionalFormat",
        Some(nk::Value::Index(1)),
    );
    // A key the page does not name is not written from it.
    act(&mut m, &mut f, "set:switch", None);
    assert_eq!(
        f.sent,
        vec![
            (
                "region.timezone".into(),
                Value::Text("Europe/Madrid".into())
            ),
            (
                "region.regionalFormat".into(),
                Value::Text("es_ES.UTF-8".into())
            ),
        ]
    );
    // The page builds with its strings: the zone in force as city and area, the matches
    // of what is typed under the search, and the language row.
    let appearance = nk_platform::portal::Appearance {
        accent: [0., 136. / 255., 1.],
        dark: true,
        reduce_transparency: false,
        window_background: "tinted".into(),
        reduced_motion: false,
        font: "Inter 11".into(),
        fixed_width_font: "monospace 11".into(),
        text_scale: 1.,
    };
    let reference = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets/icons/nidara");
    let host = nk::Window::new(
        nk::WindowStyle::load(&e, &appearance).unwrap(),
        "Settings",
        Box::new(
            nk_text::ParleyBackend::with_system_fonts(std::sync::Arc::new(
                nk_text::FontSet::discover_required().unwrap(),
            ))
            .unwrap(),
        ),
        nk::Glyphs::new(nk_icons::Icons::new("", &[], &reference).unwrap()),
        false,
    )
    .with_sidebar(nk::SidebarLabels {
        show_sidebar: "Show sidebar".into(),
        hide_sidebar: "Hide sidebar".into(),
        back: "Back".into(),
        forward: "Forward".into(),
    });
    act(
        &mut m,
        &mut f,
        "region:tz-edit",
        Some(nk::Value::Text("ma".into())),
    );
    let page = m.page(&host, &f.session, &e).unwrap();
    let text = format!("{:?}", page.content);
    assert!(
        text.contains("Madrid — "),
        "the zone just chosen, as a city under its area"
    );
    assert!(
        text.contains("region/tz/matches"),
        "the matches under the search"
    );
    assert!(!text.contains("Pacific"), "an alias is not offered");
    assert!(
        text.contains("set:region.language"),
        "the ordinary language row"
    );
    assert!(!text.contains("region:lang-apply"));

    let (notices, _) = f.session.handle(Raw::Reply {
        key: "region.timezone".into(),
        epoch: 7,
        result: Err(ApplyError::Denied("private service reason".into())),
    });
    m.notices(&notices, &e);
    let text = format!("{:?}", m.page(&host, &f.session, &e).unwrap().content);
    assert!(text.contains("Managua — "));
    assert!(text.contains(e.text("settings.native.denied").unwrap()));
    assert!(!text.contains("private service reason"));

    act(
        &mut m,
        &mut f,
        "region:tz-edit",
        Some(nk::Value::Text("madr".into())),
    );
    act(
        &mut m,
        &mut f,
        "region:tz-choose",
        Some(nk::Value::Index(0)),
    );
    let (notices, _) = f.session.handle(Raw::Reply {
        key: "region.timezone".into(),
        epoch: 7,
        result: Ok((2, Value::Text("Europe/Madrid".into()))),
    });
    m.notices(&notices, &e);
    let text = format!("{:?}", m.page(&host, &f.session, &e).unwrap().content);
    assert!(text.contains("Madrid — "));
    assert!(!text.contains(e.text("settings.native.denied").unwrap()));
}

/// #1103 8c: Appearance draws its rows from the kit (swatches, time fields, font buttons)
/// without the wallpaper, which gets its own page, and writes only the keys it names.
#[test]
fn the_appearance_page_writes_its_accent_schedule_and_fonts_and_has_no_wallpaper() {
    let root = std::env::var_os("NK_SETTINGS_DATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../build/settings-data")
        });
    let e = Exports::load(&root).expect("generate settings-data before running Settings tests");
    assert!(
        e.page("appearance").is_some(),
        "the built-in pages have Appearance"
    );
    let (mut session, _) = Session::start();
    session.handle(Raw::Snapshot(Ok((7,1,json!({"schemaVersion":1,"keys":{
        "appearance.darkMode":{"type":"boolean","value":true,"available":true,"writable":true,"ui":{"control":"toggle","title":"Dark mode"}},
        "appearance.accent":{"type":"enum","value":"blue","available":true,"writable":true,"values":["blue","teal","green"]},
        "appearance.customAccent":{"type":"string","value":"","available":true,"writable":true},
        "nightlight.enabled":{"type":"boolean","value":false,"available":true,"writable":true,"ui":{"control":"toggle","title":"Night light"}},
        "nightlight.scheduleEnabled":{"type":"boolean","value":true,"available":true,"writable":true,"ui":{"control":"toggle","title":"Automatic"}},
        "nightlight.scheduleFrom":{"type":"string","value":"20:00","available":true,"writable":true},
        "nightlight.scheduleTo":{"type":"string","value":"06:30","available":true,"writable":true},
        "appearance.interfaceFont":{"type":"string","value":"Inter 11","available":true,"writable":true},
        "appearance.monoFont":{"type":"string","value":"JetBrains Mono 10","available":true,"writable":true},
        "wallpaper.transition":{"type":"enum","value":"fade","available":true,"writable":true,"values":["fade","grow"],
            "ui":{"control":"dropdown","title":"Transition","options":[{"value":"fade","label":"Fade"},{"value":"grow","label":"Grow"}]}}
    }}).to_string()))));
    let mut f = Fake {
        session,
        sent: vec![],
    };
    let mut m = Model::default();
    m.reconcile(&e, &f.session);
    let now = Instant::now();
    let act = |m: &mut Model, f: &mut Fake, name: &str, value: Option<nk::Value>| {
        m.activate(action(name, value), false, f, &e, now).unwrap();
    };
    act(&mut m, &mut f, "page:appearance", None);
    assert_eq!(m.selected(), Some("appearance"));
    let appearance = nk_platform::portal::Appearance {
        accent: [0., 136. / 255., 1.],
        dark: true,
        reduce_transparency: false,
        window_background: "tinted".into(),
        reduced_motion: false,
        font: "Inter 11".into(),
        fixed_width_font: "monospace 11".into(),
        text_scale: 1.,
    };
    let reference = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets/icons/nidara");
    let fonts = std::sync::Arc::new(nk_text::FontSet::discover_required().unwrap());
    let host = nk::Window::new(
        nk::WindowStyle::load(&e, &appearance).unwrap(),
        "Settings",
        Box::new(nk_text::ParleyBackend::with_system_fonts(fonts.clone()).unwrap()),
        nk::Glyphs::new(nk_icons::Icons::new("", &[], &reference).unwrap()),
        false,
    )
    .with_sidebar(nk::SidebarLabels {
        show_sidebar: "s".into(),
        hide_sidebar: "h".into(),
        back: "b".into(),
        forward: "f".into(),
    });
    let page = m.page(&host, &f.session, &e).unwrap();
    let look = host.look();
    let mut text = nk_text::ParleyBackend::with_system_fonts(fonts).unwrap();
    let mut state = nk::shell::ViewState::new(1);
    state.layout(
        &page.content,
        (800., 720.),
        1.,
        look.tokens.with_types(&look.types),
        &mut text,
        now,
    );
    let accent = state
        .request(&nk::Key::from("key/appearance.accent/2"), true)
        .expect("the built Green swatch exposes its action");
    m.activate(accent, false, &mut f, &e, now).unwrap();
    // The swatch after the three named ones is the custom colour: it asks for the colour
    // dialog, starting at the accent now (Green, pressed above), and writes nothing itself.
    let custom = state
        .request(&nk::Key::from("key/appearance.accent/3"), true)
        .expect("the built Custom swatch exposes its action");
    m.activate(custom, false, &mut f, &e, now).unwrap();
    let initial = m
        .take_accent_request()
        .expect("the custom swatch asks for its dialog");
    assert_eq!(initial.hex(), "#79b757");
    // Choose keeps the colour; Cancel puts back what was there, here no custom colour.
    m.accent_chosen(nk::Hsv::from_hex("#3A7BD5", 0.), "", &mut f, &e);
    m.accent_chosen(None, "", &mut f, &e);
    // One write of a key in flight at a time: Cancel's value waits behind Choose's, and is
    // the one that goes when the reply comes.
    assert_eq!(
        f.session.shown("appearance.customAccent"),
        Some(&Value::Text(String::new()))
    );
    act(
        &mut m,
        &mut f,
        "appearance:time:nightlight.scheduleFrom",
        Some(nk::Value::Text("21:15".into())),
    );
    act(
        &mut m,
        &mut f,
        "appearance:font:appearance.interfaceFont",
        None,
    );
    let (key, choice) = m
        .take_font_request()
        .expect("the font row asks for its dialog");
    assert_eq!(
        (key.as_str(), choice.family.as_str()),
        ("appearance.interfaceFont", "Inter")
    );
    let bold = choice.face(nk::FontFace {
        name: "Bold".into(),
        weight: 700.,
        ..Default::default()
    });
    m.font_chosen(&key, &bold, &mut f, &e).unwrap();
    // The wallpaper's transition is no longer this page's; a time for another key neither.
    act(
        &mut m,
        &mut f,
        "set:wallpaper.transition",
        Some(nk::Value::Index(1)),
    );
    act(
        &mut m,
        &mut f,
        "appearance:time:wallpaper.transition",
        Some(nk::Value::Text("21:15".into())),
    );
    assert_eq!(
        f.sent,
        vec![
            ("appearance.accent".into(), Value::Text("green".into())),
            (
                "appearance.customAccent".into(),
                Value::Text("#3a7bd5".into())
            ),
            (
                "nightlight.scheduleFrom".into(),
                Value::Text("21:15".into())
            ),
            (
                "appearance.interfaceFont".into(),
                Value::Text("Inter Bold 11".into())
            ),
        ]
    );
    // The page builds: the swatches, both times while the schedule is on, both fonts, and
    // nothing of the wallpaper.
    let page = format!("{:?}", m.page(&host, &f.session, &e).unwrap().content);
    for expected in [
        "key/appearance.accent",
        "key/nightlight.scheduleFrom",
        "key/nightlight.scheduleTo",
        "key/appearance.interfaceFont",
        "key/appearance.monoFont",
    ] {
        assert!(page.contains(expected), "{expected}");
    }
    assert!(
        !page.contains("wallpaper"),
        "the wallpaper has its own page"
    );
}

/// Settings → Top bar on Window (#1103 8e): the window title's switch, the system menu's
/// icon back to the mark, a tray icon hidden and shown, and the Clock subpage's three keys,
/// each written only from the page that shows it.
#[test]
fn the_top_bar_page_writes_its_items_tray_and_clock() {
    let root = std::env::var_os("NK_SETTINGS_DATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../build/settings-data")
        });
    let e = Exports::load(&root).expect("generate settings-data before running Settings tests");
    let (mut session, _) = Session::start();
    session.handle(Raw::Snapshot(Ok((7,1,json!({"schemaVersion":1,"keys":{
        "bar.appTitle":{"type":"boolean","value":true,"available":true,"writable":true,"ui":{"i18n":"settings.bar.app-title"}},
        "bar.launcherIcon":{"type":"string","value":"/home/a/mark.png","available":true,"writable":true},
        "bar.trayHidden":{"type":"list","value":["steam"],"available":true,"writable":true,"values":["nm-applet","steam"],
            "ui":{"items":[{"value":"nm-applet","title":"Network","icon":"nm-device-wireless"},{"value":"steam","title":"Steam","icon":"/home/a/steam.png"}]}},
        "region.timeFormat":{"type":"enum","value":"24h","available":true,"writable":true,"values":["24h","12h"],
            "ui":{"control":"dropdown","title":"Time format","options":[{"value":"24h","label":"24"},{"value":"12h","label":"12"}]}},
        "region.dateFormat":{"type":"enum","value":"short","available":true,"writable":true,"values":["none","short"],
            "ui":{"control":"dropdown","title":"Date format","options":[{"value":"none","label":"None"},{"value":"short","label":"Short"}]}},
        "region.showSeconds":{"type":"boolean","value":false,"available":true,"writable":true,"ui":{"control":"toggle","title":"Seconds"}}
    }}).to_string()))));
    let mut f = Fake {
        session,
        sent: vec![],
    };
    let mut m = Model::default();
    m.reconcile(&e, &f.session);
    let now = Instant::now();
    let act = |m: &mut Model, f: &mut Fake, name: &str, value: Option<nk::Value>| {
        m.activate(action(name, value), false, f, &e, now).unwrap();
    };
    // The clock's keys are not the Top bar page's own: only its subpage writes them.
    act(&mut m, &mut f, "page:bar", None);
    assert_eq!(m.selected(), Some("bar"));
    act(&mut m, &mut f, "set:region.showSeconds", None);
    act(&mut m, &mut f, "bar:appTitle", None);
    act(&mut m, &mut f, "bar:icon:default", None);
    act(&mut m, &mut f, "bar:tray:nm-applet", None);
    act(&mut m, &mut f, "bar:tray:steam", None);
    act(&mut m, &mut f, "bar:tray:not-offered", None);
    act(&mut m, &mut f, "bar:icon:change", None);
    let whose = m.take_icon_request();
    assert_eq!(whose, Some(IconFor::Bar), "Change icon opens the chooser");
    m.icon_chosen(
        &whose.unwrap(),
        std::path::Path::new("/home/a/new.svg"),
        &mut f,
        &e,
    );
    act(&mut m, &mut f, "page:bar/clock", None);
    assert_eq!(m.selected(), Some("bar/clock"));
    act(&mut m, &mut f, "set:region.showSeconds", None);
    act(
        &mut m,
        &mut f,
        "set:region.dateFormat",
        Some(nk::Value::Index(0)),
    );
    // And the bar's own keys are not the subpage's.
    act(&mut m, &mut f, "bar:appTitle", None);
    assert_eq!(
        f.sent,
        vec![
            ("bar.appTitle".into(), Value::Bool(false)),
            ("bar.launcherIcon".into(), Value::Text("nidara".into())),
            (
                "bar.trayHidden".into(),
                Value::List(vec!["nm-applet".into(), "steam".into()])
            ),
            ("region.showSeconds".into(), Value::Bool(true)),
            ("region.dateFormat".into(), Value::Text("none".into())),
        ]
    );
    // A key's next value waits for Config1's answer to the first; the page reads it.
    assert_eq!(
        f.session.shown("bar.trayHidden"),
        Some(&Value::List(vec!["nm-applet".into()]))
    );
    assert_eq!(
        f.session.shown("bar.launcherIcon"),
        Some(&Value::Text("/home/a/new.svg".into()))
    );
    // Both build: the Top bar's rows and the tray apps, then the subpage's preview and keys.
    let appearance = nk_platform::portal::Appearance {
        accent: [0., 136. / 255., 1.],
        dark: true,
        reduce_transparency: false,
        window_background: "tinted".into(),
        reduced_motion: false,
        font: "Inter 11".into(),
        fixed_width_font: "monospace 11".into(),
        text_scale: 1.,
    };
    let reference = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets/icons/nidara");
    let host = nk::Window::new(
        nk::WindowStyle::load(&e, &appearance).unwrap(),
        "Settings",
        Box::new(
            nk_text::ParleyBackend::with_system_fonts(std::sync::Arc::new(
                nk_text::FontSet::discover_required().unwrap(),
            ))
            .unwrap(),
        ),
        nk::Glyphs::new(nk_icons::Icons::new("", &[], &reference).unwrap()),
        false,
    )
    .with_sidebar(nk::SidebarLabels {
        show_sidebar: "s".into(),
        hide_sidebar: "h".into(),
        back: "b".into(),
        forward: "f".into(),
    });
    let clock = m.page(&host, &f.session, &e).unwrap();
    let text = format!("{:?}", clock.content);
    for expected in [
        "bar/clock/preview",
        "key/region.dateFormat",
        "key/region.timeFormat",
        "key/region.showSeconds",
    ] {
        assert!(text.contains(expected), "{expected}");
    }
    assert_eq!(clock.title, e.text("settings.bar.item.clock").unwrap());
    act(&mut m, &mut f, nk::assemblies::SidebarLayout::BACK, None);
    let bar = format!("{:?}", m.page(&host, &f.session, &e).unwrap().content);
    for expected in [
        "bar/row/clock",
        "bar/row/control-center",
        "key/bar.appTitle",
        "bar/row/system-menu",
        "bar/picture//home/a/new.svg",
        "bar/tray/nm-applet",
        "bar/picture//home/a/steam.png",
    ] {
        assert!(bar.contains(expected), "{expected}");
    }
}

#[test]
fn the_apps_hub_leads_only_to_subpages_drawn_here_and_none_is_in_the_sidebar() {
    let root = std::env::var_os("NK_SETTINGS_DATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../build/settings-data")
        });
    let e = Exports::load(&root).expect("generate settings-data before running Settings tests");
    let (mut session, _) = Session::start();
    session.handle(Raw::Snapshot(Ok((
        7,
        1,
        json!({"schemaVersion":1,"keys":{}}).to_string(),
    ))));
    let mut f = Fake {
        session,
        sent: vec![],
    };
    let mut m = Model::default();
    m.reconcile(&e, &f.session);
    let now = Instant::now();
    let act = |m: &mut Model, f: &mut Fake, name: &str| {
        m.activate(action(name, None), false, f, &e, now).unwrap();
    };
    let appearance = nk_platform::portal::Appearance {
        accent: [0., 136. / 255., 1.],
        dark: true,
        reduce_transparency: false,
        window_background: "tinted".into(),
        reduced_motion: false,
        font: "Inter 11".into(),
        fixed_width_font: "monospace 11".into(),
        text_scale: 1.,
    };
    let reference = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets/icons/nidara");
    let host = nk::Window::new(
        nk::WindowStyle::load(&e, &appearance).unwrap(),
        "Settings",
        Box::new(
            nk_text::ParleyBackend::with_system_fonts(std::sync::Arc::new(
                nk_text::FontSet::discover_required().unwrap(),
            ))
            .unwrap(),
        ),
        nk::Glyphs::new(nk_icons::Icons::new("", &[], &reference).unwrap()),
        false,
    )
    .with_sidebar(nk::SidebarLabels {
        show_sidebar: "s".into(),
        hide_sidebar: "h".into(),
        back: "b".into(),
        forward: "f".into(),
    });
    act(&mut m, &mut f, "page:apps");
    assert_eq!(m.selected(), Some("apps"));
    let hub = m.page(&host, &f.session, &e).unwrap();
    let content = format!("{:?}", hub.content);
    assert!(content.contains("page:apps/autostart") && content.contains("page:apps/default"));
    assert!(content.contains("page:apps/icons"));
    let sidebar = format!("{:?}", hub.sidebar);
    assert!(sidebar.contains("page:apps\"") && !sidebar.contains("page:apps/"));
    act(&mut m, &mut f, "page:apps/icons");
    assert_eq!(m.selected(), Some("apps/icons"));
    let icons = m.page(&host, &f.session, &e).unwrap();
    assert_eq!(icons.title, e.text("settings.apps.title").unwrap());
    assert!(format!("{:?}", icons.content).contains(e.text("settings.autostart.loading").unwrap()));
    // An app's own page is under App icons, as its sidebar entry and Back say.
    act(&mut m, &mut f, "page:apps/icons/firefox.desktop");
    assert_eq!(m.selected(), Some("apps/icons/firefox.desktop"));
    act(&mut m, &mut f, nk::assemblies::SidebarLayout::BACK);
    assert_eq!(m.selected(), Some("apps/icons"));
    act(&mut m, &mut f, nk::assemblies::SidebarLayout::BACK);
    assert_eq!(m.selected(), Some("apps"));
    act(&mut m, &mut f, "page:apps/default");
    assert_eq!(m.selected(), Some("apps/default"));
    let defaults = m.page(&host, &f.session, &e).unwrap();
    assert_eq!(
        defaults.title,
        e.text("settings.defaultapps.title").unwrap()
    );
    assert!(
        format!("{:?}", defaults.content).contains(e.text("settings.autostart.loading").unwrap())
    );
    act(&mut m, &mut f, nk::assemblies::SidebarLayout::BACK);
    assert_eq!(m.selected(), Some("apps"));
    act(&mut m, &mut f, "page:apps/autostart");
    act(&mut m, &mut f, "page:apps/autostart/add");
    assert_eq!(m.selected(), Some("apps/autostart/add"));
    let picker = m.page(&host, &f.session, &e).unwrap();
    assert_eq!(
        picker.title,
        e.text("settings.autostart.add.title").unwrap()
    );
    // No Applications1 connection in a test: the picker says it is still loading.
    assert!(
        format!("{:?}", picker.content).contains(e.text("settings.autostart.loading").unwrap())
    );
    act(&mut m, &mut f, nk::assemblies::SidebarLayout::BACK);
    assert_eq!(m.selected(), Some("apps/autostart"));
}

/// Settings → AI (#1103 8k): the gates are drawn as switches and written from here although
/// Config1 lists them read-only (`settingsOnly`); the Assistant's own groups are neither
/// drawn nor written until it is ported.
#[test]
fn the_ai_page_writes_the_gates_and_leaves_the_assistant_s_settings_to_it() {
    let root = std::env::var_os("NK_SETTINGS_DATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../build/settings-data")
        });
    let e = Exports::load(&root).expect("generate settings-data before running Settings tests");
    let gate = |title: &str| {
        json!({"type":"boolean","value":false,"available":true,"writable":false,
            "settingsOnly":true,"ui":{"control":"toggle","title":title}})
    };
    let (mut session, _) = Session::start();
    session.handle(Raw::Snapshot(Ok((
        7,
        1,
        json!({"schemaVersion":1,"keys":{
            "ai.allowConfigWrite": gate("Settings"),
            "ai.allowScreenshot": gate("Screenshots"),
            "ai.allowWindowClose": gate("Close windows"),
            "ai.allowComputerUse": gate("See other apps"),
            "ai.allowComputerControl": gate("Act in other apps"),
            "ai.allowMcp": gate("MCP"),
            "ai.assistantGlow":{"type":"boolean","value":true,"available":true,"writable":true,
                "ui":{"control":"toggle","title":"Glow"}},
            "ai.allowFileRead":{"type":"boolean","value":true,"available":true,"writable":true,
                "ui":{"control":"toggle","title":"Read files"}}
        }})
        .to_string(),
    ))));
    let mut f = Fake {
        session,
        sent: vec![],
    };
    let mut m = Model::default();
    m.reconcile(&e, &f.session);
    let now = Instant::now();
    let act = |m: &mut Model, f: &mut Fake, name: &str| {
        m.activate(action(name, None), false, f, &e, now).unwrap();
    };
    act(&mut m, &mut f, "page:ai");
    assert_eq!(m.selected(), Some("ai"));
    act(&mut m, &mut f, "set:ai.allowComputerControl");
    assert_eq!(
        f.session.shown("ai.allowComputerControl"),
        Some(&Value::Bool(false))
    );
    act(&mut m, &mut f, "set:ai.allowComputerControl");
    act(&mut m, &mut f, "set:ai.assistantGlow");
    act(&mut m, &mut f, "set:ai.allowFileRead");
    assert_eq!(
        f.sent,
        vec![("ai.allowComputerControl".into(), Value::Bool(true))]
    );
    let appearance = nk_platform::portal::Appearance {
        accent: [0., 136. / 255., 1.],
        dark: true,
        reduce_transparency: false,
        window_background: "tinted".into(),
        reduced_motion: false,
        font: "Inter 11".into(),
        fixed_width_font: "monospace 11".into(),
        text_scale: 1.,
    };
    let reference = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets/icons/nidara");
    let host = nk::Window::new(
        nk::WindowStyle::load(&e, &appearance).unwrap(),
        "Settings",
        Box::new(
            nk_text::ParleyBackend::with_system_fonts(std::sync::Arc::new(
                nk_text::FontSet::discover_required().unwrap(),
            ))
            .unwrap(),
        ),
        nk::Glyphs::new(nk_icons::Icons::new("", &[], &reference).unwrap()),
        false,
    )
    .with_sidebar(nk::SidebarLabels {
        show_sidebar: "s".into(),
        hide_sidebar: "h".into(),
        back: "b".into(),
        forward: "f".into(),
    });
    let page = format!("{:?}", m.page(&host, &f.session, &e).unwrap().content);
    for expected in [
        "key/ai.allowConfigWrite",
        "key/ai.allowScreenshot",
        "key/ai.allowWindowClose",
        "key/ai.allowComputerUse",
        "key/ai.allowComputerControl",
        "key/ai.allowMcp",
        nidara_settings::ai::CONNECT,
        e.text("settings.ai.auth-pending").unwrap(),
        e.text("settings.ai.group.access.scope").unwrap(),
        e.text("settings.ai.exposed-settings").unwrap(),
        e.text("settings.ai.state-read.value").unwrap(),
        e.text("settings.ai.group.other-apps.scope").unwrap(),
    ] {
        assert!(page.contains(expected), "{expected}");
    }
    for absent in ["key/ai.assistantGlow", "key/ai.allowFileRead"] {
        assert!(!page.contains(absent), "{absent}");
    }
    let (notices, retries) = f.session.handle(Raw::Reply {
        key: "ai.allowComputerControl".into(),
        epoch: 7,
        result: Err(ApplyError::Unconfirmed),
    });
    assert!(retries.is_empty());
    m.notices(&notices, &e);
    let page = format!("{:?}", m.page(&host, &f.session, &e).unwrap().content);
    assert!(page.contains(e.text("settings.ai.unconfirmed").unwrap()));
    assert!(!page.contains(e.text("settings.ai.auth-pending").unwrap()));
    assert_eq!(
        f.session.shown("ai.allowComputerControl"),
        Some(&Value::Bool(false))
    );
    act(&mut m, &mut f, "set:ai.allowComputerControl");
    // A copy of Settings that is not the installed one is refused: the row says so in words,
    // not in the daemon's, and the switch goes back.
    let (notices, _) = f.session.handle(Raw::Reply {
        key: "ai.allowComputerControl".into(),
        epoch: 7,
        result: Err(ApplyError::Denied(
            "AccessDenied: ChangeConsent: what agents may do is changed only in Settings → AI"
                .into(),
        )),
    });
    m.notices(&notices, &e);
    assert_eq!(
        f.session.shown("ai.allowComputerControl"),
        Some(&Value::Bool(false))
    );
    let page = format!("{:?}", m.page(&host, &f.session, &e).unwrap().content);
    assert!(page.contains(e.text("settings.native.denied").unwrap()));
    assert!(!page.contains("AccessDenied"));
}

/// Settings → Wallpaper (#1146), a page of its own after Appearance: a picture, how it fits,
/// the transition, the change by itself and its folder and interval, each written only from
/// this page; the file chooser asked for a picture and for a folder.
#[test]
fn the_wallpaper_page_writes_its_keys_and_asks_for_a_picture_and_a_folder() {
    let root = std::env::var_os("NK_SETTINGS_DATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../build/settings-data")
        });
    let e = Exports::load(&root).expect("generate settings-data before running Settings tests");
    let order: Vec<&str> = e.pages.iter().map(|p| p.id.as_str()).collect();
    let at = order.iter().position(|p| *p == "appearance").unwrap();
    assert_eq!(order.get(at + 1), Some(&"wallpaper"), "{order:?}");
    let (mut session, _) = Session::start();
    session.handle(Raw::Snapshot(Ok((7,1,json!({"schemaVersion":1,"keys":{
        "appearance.darkMode":{"type":"boolean","value":true,"available":true,"writable":true,"ui":{"control":"toggle","title":"Dark mode"}},
        "wallpaper.current":{"type":"string","value":"/w/b.jpg","available":true,"writable":true,"catalogue":["/w/a.jpg","/w/b.jpg"]},
        "wallpaper.fit":{"type":"enum","value":"fill","available":true,"writable":true,"values":["fill","fit","center","color"]},
        "wallpaper.color":{"type":"string","value":"#000000","available":true,"writable":true,
            "ui":{"control":"swatches","options":[{"value":"#000000","i18n":"settings.wallpaper.color.black"}]}},
        "wallpaper.perMonitor":{"type":"boolean","value":false,"available":true,"writable":true,"ui":{"control":"toggle","title":"One per screen"}},
        "wallpaper.monitors":{"type":"string","value":"{}","available":true,"writable":true},
        "wallpaper.transition":{"type":"enum","value":"fade","available":true,"writable":true,"values":["fade","grow"],
            "ui":{"control":"dropdown","title":"Transition","options":[{"value":"fade","label":"Fade"},{"value":"grow","label":"Grow"}]}},
        "wallpaper.rotate":{"type":"boolean","value":false,"available":true,"writable":true,"ui":{"control":"toggle","title":"Change automatically"}},
        "wallpaper.rotateFolder":{"type":"string","value":"","available":true,"writable":true},
        "wallpaper.rotateMinutes":{"type":"number","value":30,"min":1,"max":1440,"available":true,"writable":true}
    }}).to_string()))));
    let mut f = Fake {
        session,
        sent: vec![],
    };
    let mut m = Model::default();
    m.reconcile(&e, &f.session);
    let now = Instant::now();
    let act = |m: &mut Model, f: &mut Fake, name: &str, value: Option<nk::Value>| {
        m.activate(action(name, value), false, f, &e, now).unwrap();
    };
    // From another page the wallpaper's actions write nothing.
    act(&mut m, &mut f, "page:appearance", None);
    act(
        &mut m,
        &mut f,
        "wallpaper:picture",
        Some(nk::Value::Index(0)),
    );
    act(&mut m, &mut f, "wallpaper:browse", None);
    assert_eq!(m.take_icon_request(), None);
    assert!(f.sent.is_empty());
    act(&mut m, &mut f, "page:wallpaper", None);
    assert_eq!(m.selected(), Some("wallpaper"));

    // The page as it opens: the TS page's rows, then how it fits, the transition and the
    // change by itself; no colour while the picture fills the screen, no screens with none
    // known.
    let appearance = nk_platform::portal::Appearance {
        accent: [0., 136. / 255., 1.],
        dark: true,
        reduce_transparency: false,
        window_background: "tinted".into(),
        reduced_motion: false,
        font: "Inter 11".into(),
        fixed_width_font: "monospace 11".into(),
        text_scale: 1.,
    };
    let reference = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets/icons/nidara");
    let host = nk::Window::new(
        nk::WindowStyle::load(&e, &appearance).unwrap(),
        "Settings",
        Box::new(
            nk_text::ParleyBackend::with_system_fonts(std::sync::Arc::new(
                nk_text::FontSet::discover_required().unwrap(),
            ))
            .unwrap(),
        ),
        nk::Glyphs::new(nk_icons::Icons::new("", &[], &reference).unwrap()),
        false,
    )
    .with_sidebar(nk::SidebarLabels {
        show_sidebar: "s".into(),
        hide_sidebar: "h".into(),
        back: "b".into(),
        forward: "f".into(),
    });
    let built = m.page(&host, &f.session, &e).unwrap();
    assert_eq!(built.title, e.text("settings.wallpaper.title").unwrap());
    let sidebar = format!("{:?}", built.sidebar);
    assert!(sidebar.contains("page/wallpaper"), "{sidebar}");
    let page = format!("{:?}", built.content);
    for expected in [
        "wallpaper/preview",
        "wallpaper/pictures",
        "wallpaper/browse",
        "wallpaper/fit",
        "key/wallpaper.transition",
        "key/wallpaper.rotate",
        "wallpaper/folder",
        "wallpaper/every",
    ] {
        assert!(page.contains(expected), "{expected}");
    }
    for absent in [
        "wallpaper/color",
        "key/wallpaper.perMonitor",
        "wallpaper/screen",
    ] {
        assert!(!page.contains(absent), "{absent}");
    }

    act(
        &mut m,
        &mut f,
        "wallpaper:picture",
        Some(nk::Value::Index(0)),
    );
    act(&mut m, &mut f, "wallpaper:fit", Some(nk::Value::Index(1)));
    act(
        &mut m,
        &mut f,
        "set:wallpaper.transition",
        Some(nk::Value::Index(1)),
    );
    act(&mut m, &mut f, "set:wallpaper.rotate", None);
    act(&mut m, &mut f, "wallpaper:every", Some(nk::Value::Index(0)));
    // Config1 answers the picture chosen, so the next one is sent rather than held.
    f.session.handle(Raw::Reply {
        key: "wallpaper.current".into(),
        epoch: 7,
        result: Ok((2, Value::Text("/w/a.jpg".into()))),
    });
    act(&mut m, &mut f, "wallpaper:browse", None);
    let whose = m.take_icon_request().expect("Browse opens the chooser");
    assert_eq!(whose, IconFor::Wallpaper);
    m.icon_chosen(&whose, std::path::Path::new("/home/me/own.png"), &mut f, &e);
    act(&mut m, &mut f, "wallpaper:folder", None);
    let whose = m.take_icon_request().expect("Choose… opens the chooser");
    assert_eq!(whose, IconFor::WallpaperFolder);
    m.icon_chosen(
        &whose,
        std::path::Path::new("/home/me/Pictures"),
        &mut f,
        &e,
    );
    assert_eq!(
        f.sent,
        vec![
            ("wallpaper.current".into(), Value::Text("/w/a.jpg".into())),
            ("wallpaper.fit".into(), Value::Text("fit".into())),
            ("wallpaper.transition".into(), Value::Text("grow".into())),
            ("wallpaper.rotate".into(), Value::Bool(true)),
            ("wallpaper.rotateMinutes".into(), Value::Number(1.)),
            (
                "wallpaper.current".into(),
                Value::Text("/home/me/own.png".into())
            ),
            (
                "wallpaper.rotateFolder".into(),
                Value::Text("/home/me/Pictures".into())
            ),
        ]
    );
}
#[test]
fn gaming_is_one_switch_that_works_and_is_drawn_only_while_config1_serves_it() {
    let root = std::env::var_os("NK_SETTINGS_DATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../build/settings-data")
        });
    let e = Exports::load(&root).expect("generate settings-data before running Settings tests");
    let gaming = e.page("gaming").unwrap();
    // Only what the desktop does: the game art and the power profile have no one to act on
    // them, so the page does not offer them.
    let keys: Vec<String> = gaming
        .groups
        .iter()
        .flat_map(|g| g.items.iter())
        .map(|i| match i {
            manifest::Item::Key { key, .. } => key.clone(),
            other => panic!("only Config1 rows on Gaming, found {other:?}"),
        })
        .collect();
    assert_eq!(keys, ["gaming.silenceNotifications"]);
    let snapshot = |keys: serde_json::Value| {
        let (mut session, _) = Session::start();
        session.handle(Raw::Snapshot(Ok((
            7,
            1,
            json!({"schemaVersion": 1, "keys": keys}).to_string(),
        ))));
        session
    };
    assert!(!listed(gaming, &snapshot(json!({}))), "no key, no page");
    let mut f = Fake {
        session: snapshot(
            json!({"gaming.silenceNotifications": {"type": "boolean", "value": true,
            "available": true, "writable": true,
            "ui": {"control": "toggle", "i18n": "settings.gaming.silence-notifications"}}}),
        ),
        sent: vec![],
    };
    assert!(listed(gaming, &f.session));
    let mut m = Model::default();
    m.reconcile(&e, &f.session);
    let now = Instant::now();
    m.activate(action("page:gaming", None), false, &mut f, &e, now)
        .unwrap();
    assert_eq!(m.selected(), Some("gaming"));
    m.activate(
        action("set:gaming.silenceNotifications", None),
        false,
        &mut f,
        &e,
        now,
    )
    .unwrap();
    assert_eq!(
        f.sent,
        vec![("gaming.silenceNotifications".into(), Value::Bool(false))]
    );
}

fn settings_host(e: &Exports) -> nk::Window {
    let appearance = nk_platform::portal::Appearance {
        accent: [0., 136. / 255., 1.],
        dark: true,
        reduce_transparency: false,
        window_background: "tinted".into(),
        reduced_motion: false,
        font: "Inter 11".into(),
        fixed_width_font: "monospace 11".into(),
        text_scale: 1.,
    };
    let reference = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets/icons/nidara");
    nk::Window::new(
        nk::WindowStyle::load(e, &appearance).unwrap(),
        "Settings",
        Box::new(
            nk_text::ParleyBackend::with_system_fonts(std::sync::Arc::new(
                nk_text::FontSet::discover_required().unwrap(),
            ))
            .unwrap(),
        ),
        nk::Glyphs::new(nk_icons::Icons::new("", &[], &reference).unwrap()),
        false,
    )
    .with_sidebar(nk::SidebarLabels {
        show_sidebar: "s".into(),
        hide_sidebar: "h".into(),
        back: "b".into(),
        forward: "f".into(),
    })
}

#[test]
fn a_failed_page_build_leaves_sidebar_and_history_available() {
    let (mut f, mut e, mut m) = fixture(false);
    e.pages[1].groups[0].i18n = Some("test.missing-group-label".into());
    let host = settings_host(&e);
    let now = Instant::now();
    assert!(m.page(&host, &f.session, &e).is_ok());
    m.activate(action("page:two", None), false, &mut f, &e, now)
        .unwrap();
    assert!(m.page(&host, &f.session, &e).is_err());
    let fallback = m.page_or_unavailable(&host, &f.session, &e);
    let content = format!("{:?}", fallback.content);
    assert!(content.contains("settings-page-unavailable"));
    assert!(!content.contains("set:switch"));
    let sidebar = format!("{:?}", fallback.sidebar);
    assert!(sidebar.contains("page:one") && sidebar.contains("page:two"));
    assert!(fallback.can_back);
    m.activate(
        action(nk::assemblies::SidebarLayout::BACK, None),
        false,
        &mut f,
        &e,
        now,
    )
    .unwrap();
    assert_eq!(m.selected(), Some("one"));
    let recovered = m.page_or_unavailable(&host, &f.session, &e);
    assert!(format!("{:?}", recovered.content).contains("set:switch"));
    assert!(recovered.can_forward);
    e.pages[1].groups[0].i18n = None;
    m.activate(
        action(nk::assemblies::SidebarLayout::FORWARD, None),
        false,
        &mut f,
        &e,
        now,
    )
    .unwrap();
    assert_eq!(m.selected(), Some("two"));
    let recovered = m.page_or_unavailable(&host, &f.session, &e);
    assert!(format!("{:?}", recovered.content).contains("set:switch"));
}

/// The search over the sidebar (#1103 8z): its words replace the page with what they match
/// among the pages drawn here, unselect the sidebar, and a result chosen opens its page and
/// empties the field.
#[test]
fn the_search_shows_what_matches_here_and_a_result_opens_its_page() {
    let root = std::env::var_os("NK_SETTINGS_DATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../build/settings-data")
        });
    let e = Exports::load(&root).expect("generate settings-data before running Settings tests");
    let (mut session, _) = Session::start();
    session.handle(Raw::Snapshot(Ok((
        7,
        1,
        json!({"schemaVersion":1,"keys":{}}).to_string(),
    ))));
    let mut f = Fake {
        session,
        sent: vec![],
    };
    let mut m = Model::default();
    m.reconcile(&e, &f.session);
    let now = Instant::now();
    let host = settings_host(&e);
    let search = |m: &mut Model, f: &mut Fake, text: &str| {
        m.activate(
            action(SEARCH, Some(nk::Value::Text(text.into()))),
            false,
            f,
            &e,
            now,
        )
        .unwrap()
    };
    m.activate(action("page:about", None), false, &mut f, &e, now)
        .unwrap();
    let about = e.text(&e.page("about").unwrap().label).unwrap();
    let results = e.text("settings.search.results").unwrap();
    let none = e.text("settings.search.no-results").unwrap();
    let sidebar = format!("{:?}", m.page(&host, &f.session, &e).unwrap().sidebar);
    assert!(
        sidebar.contains("marked: true"),
        "About is chosen in the sidebar"
    );

    assert!(search(&mut m, &mut f, about));
    assert!(
        !search(&mut m, &mut f, about),
        "the same words draw nothing new"
    );
    let page = m.page(&host, &f.session, &e).unwrap();
    assert_eq!(page.title, results);
    let content = format!("{:?}", page.content);
    assert!(content.contains("\"page:about\""), "{content}");
    assert!(!content.contains(none));
    assert!(!format!("{:?}", page.sidebar).contains("marked: true"));

    // Widgets is not drawn here until it is ported (8j), so its name finds no page.
    let widgets = e.text(&e.page("widgets").unwrap().label).unwrap();
    search(&mut m, &mut f, widgets);
    let content = format!("{:?}", m.page(&host, &f.session, &e).unwrap().content);
    assert!(!content.contains("page:widgets"), "{content}");

    search(&mut m, &mut f, "zzqx");
    let content = format!("{:?}", m.page(&host, &f.session, &e).unwrap().content);
    assert!(content.contains(none), "{content}");

    // Choosing the page already open still leaves the results for it, and empties the field.
    search(&mut m, &mut f, about);
    assert!(
        m.activate(action("page:about", None), false, &mut f, &e, now)
            .unwrap()
    );
    let page = m.page(&host, &f.session, &e).unwrap();
    assert_ne!(page.title, results);
    assert!(format!("{:?}", page.sidebar).contains("marked: true"));
    assert!(search(&mut m, &mut f, about), "the field was emptied");

    // A result on another page opens it; clearing the field returns to the page it was on.
    m.activate(action("page:region", None), false, &mut f, &e, now)
        .unwrap();
    assert_eq!(m.selected(), Some("region"));
    search(&mut m, &mut f, "zzqx");
    assert!(search(&mut m, &mut f, ""));
    assert_eq!(m.selected(), Some("region"));
    assert_ne!(m.page(&host, &f.session, &e).unwrap().title, results);
}

/// The focus and pointer rules (`nk::audit`) on every control of the pages. `NK_SETTINGS_SCHEMA` names a
/// saved `nidara-ipc describeConfig` to try every page of the manifest with it; without it, the
/// fixture's page has one of each kind of control.
#[test]
fn every_control_of_every_page_keeps_the_rules() {
    let (mut f, fixture_exports, mut m) = fixture(false);
    let mut e = fixture_exports;
    if let Some(path) = std::env::var_os("NK_SETTINGS_SCHEMA") {
        let mut schema: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
        if schema.get("keys").is_none() {
            schema = json!({"schemaVersion": 1, "keys": schema});
        }
        e.pages = Exports::load(&Exports::root()).unwrap().pages;
        let words = Exports::load(&Exports::root()).unwrap();
        nidara_settings::session::set_translator(Box::new(move |k| {
            words.text(k).ok().map(str::to_owned)
        }));
        let (mut session, _) = Session::start();
        session.handle(Raw::Snapshot(Ok((7, 1, schema.to_string()))));
        f.session = session;
        m = Model::default();
        m.reconcile(&e, &f.session);
    }
    let look = nk::WindowStyle::load(
        &e,
        &nk_platform::portal::Appearance {
            accent: [0., 0.5, 1.],
            dark: true,
            reduce_transparency: false,
            window_background: "opaque".into(),
            reduced_motion: true,
            font: "Inter 11".into(),
            fixed_width_font: "monospace 11".into(),
            text_scale: 1.,
        },
    )
    .unwrap();
    let fonts = std::sync::Arc::new(nk_text::FontSet::discover_required().unwrap());
    let backend = || nk_text::ParleyBackend::new(fonts.clone()).unwrap();
    let host = nk::Window::new(
        look,
        "Settings",
        Box::new(backend()),
        nk::Glyphs::new(
            nk_icons::Icons::new("", &[], &nidara_settings::exports::icon_reference()).unwrap(),
        ),
        true,
    );
    let look = host.look();
    let mut text = backend();
    let now = Instant::now();
    let (mut clicked, mut broken, mut failed) = (0, vec![], vec![]);
    for page in e.pages.clone() {
        let id = &page.id;
        m.activate(action(&format!("page:{id}"), None), false, &mut f, &e, now)
            .unwrap();
        if m.selected() != Some(id) {
            failed.push(id.clone());
            continue;
        }
        let content = match m.page(&host, &f.session, &e) {
            Ok(content) => content.content,
            Err(why) => {
                failed.push(format!("{id}: {why}"));
                continue;
            }
        };
        for rules in [nk::audit::focus, nk::audit::pointer] {
            let found = rules(&content, 800., &look.tokens, &look.types, &mut text);
            clicked += found.clicked;
            broken.extend(found.broken.into_iter().map(|b| format!("{id}: {b}")));
        }
    }
    eprintln!("{clicked} clicked; not shown here: {failed:?}");
    assert!(clicked > 4, "{clicked} clicked");
    assert!(broken.is_empty(), "{}", broken.join("\n"));
}
