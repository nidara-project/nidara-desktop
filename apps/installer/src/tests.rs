// SPDX-License-Identifier: GPL-3.0-or-later
use super::{i18n::LANGUAGES, installation::DURATION, model::*};
use nk::{Value, assemblies::SidebarLayout};
use std::time::Instant;

#[test]
fn footer_and_header_stop_at_the_ends() {
    let now = Instant::now();
    for (forward, back) in [
        ("next", "back"),
        (SidebarLayout::FORWARD, SidebarLayout::BACK),
    ] {
        let mut m = Model::sample();
        for step in STEPS {
            assert_eq!(m.step, step);
            if step == Step::Disk {
                m.act("choose-disk", Some(Value::Index(0)), now);
                m.act("alongside", None, now);
            }
            m.act(forward, None, now);
        }
        for step in STEPS.into_iter().rev() {
            assert_eq!(m.step, step);
            m.act(back, None, now);
        }
        assert_eq!(m.step, Step::Welcome);
    }
}

#[test]
fn sidebar_is_direct_and_choices_survive_navigation() {
    let mut m = Model::sample();
    let now = Instant::now();
    let shown = super::region::places()
        .countries
        .iter()
        .position(|c| *c == 2);
    let shown = shown.unwrap();
    for (step, action, value) in [
        (Step::Disk, "choose-disk", Value::Index(1)),
        (Step::Region, "choose-region", Value::Index(shown)),
        (Step::Account, "username", Value::Text("ana".into())),
        (Step::System, "kernel", Value::Index(2)),
        (Step::Welcome, "language", Value::Index(3)),
    ] {
        m.act(step.info().0, None, now);
        assert_eq!(m.step, step);
        m.act(action, Some(value), now);
        if step == Step::Account {
            fill_password(&mut m, "prueba", "prueba", now);
        }
        if step == Step::Disk {
            m.act("whole", None, now);
        }
        assert_eq!(m.step, step);
    }
    m.act("disk", None, now);
    m.act("encryption", None, now);
    m.act("summary", None, now);
    assert_eq!(m.step, Step::Disk, "the passphrase is missing");
    for key in ["phrase", "phrase-confirm"] {
        let secret = Value::Secret("clave de prueba".to_owned().into());
        m.act(key, Some(secret), now);
    }
    m.act("summary", None, now);
    assert_eq!(m.step, Step::Summary);
    assert_eq!(
        (m.storage.selected, m.region, m.system.kernel, m.language),
        (Some(1), 2, 2, 3)
    );
    assert_eq!(m.account.username, "ana");
    assert!(m.storage.encrypted);
}

#[test]
fn simulation_stops_when_leaving_and_can_be_replayed() {
    let now = Instant::now();
    let mut m = Model::sample();
    m.act("disk", None, now);
    m.act("choose-disk", Some(Value::Index(2)), now);
    m.act("whole", None, now);
    m.act("summary", None, now);
    m.act("next", None, now);
    assert_eq!(m.step, Step::Run);
    assert!(m.tick(now + DURATION / 2));
    assert_eq!(m.installation.percent(), 50);
    m.act("back", None, now + DURATION / 2);
    assert!(!m.tick(now + DURATION));
    assert_eq!(m.installation.percent(), 0);
    m.act("run", None, now + DURATION);
    m.act("repeat", None, now + DURATION * 2);
    assert!(m.tick(now + DURATION * 4));
    assert_eq!(m.installation.percent(), 100);
    assert!(!m.tick(now + DURATION * 5));
    m.act("welcome", None, now + DURATION * 5);
    assert_eq!(m.step, Step::Welcome);
}

#[test]
fn logo_plays_once_and_does_not_delay_navigation() {
    let now = Instant::now();
    let slow = std::time::Duration::from_millis(260);
    let duration = slow * 3;
    let mut m = Model::sample();
    assert!(!m.tick_logo(now, slow, false));
    assert!(m.tick_logo(now + slow, slow, false));
    assert!(m.logo > 0. && m.logo < 0.5);
    assert!(m.tick_logo(now + duration / 2, slow, false));
    assert_eq!(m.logo, 0.5);
    m.act("language", Some(Value::Index(3)), now);
    m.act("next", None, now + duration / 2);
    assert_eq!(m.step, Step::Region);
    assert!(m.tick_logo(now + duration / 2, slow, false));
    m.act("back", None, now + duration);
    assert_eq!(m.step, Step::Welcome);
    assert_eq!(m.language, 3);
    assert!(!m.tick_logo(now + duration, slow, false));
    assert_eq!(m.logo, 1.);
}

#[test]
fn logo_finishes_on_deadline_or_when_motion_is_reduced() {
    let now = Instant::now();
    let slow = std::time::Duration::from_millis(260);
    for (elapsed, reduced) in [
        (slow * 3, false),
        (slow, true),
        (std::time::Duration::ZERO, true),
    ] {
        let mut m = Model::sample();
        m.tick_logo(now, slow, false);
        assert!(m.tick_logo(now + elapsed, slow, reduced));
        assert_eq!(m.logo, 1.);
        assert!(!m.tick_logo(now + elapsed, slow, false));
    }
}

#[test]
fn region_and_manual_keyboard_survive_navigation() {
    use super::region::*;
    let mut m = Model::sample();
    let now = Instant::now();
    m.act("region", None, now);
    m.select_location(find("America/Mexico_City").unwrap().0, 0);
    assert_eq!(COUNTRIES[m.region].code, "MX");
    assert_eq!(KEYBOARDS[m.keyboard].code, "latam");
    let us = suggested("US");
    let shown = places().layouts.iter().position(|k| *k == us).unwrap();
    m.act("layout", Some(Value::Index(shown)), now);
    m.act("variant", Some(Value::Index(1)), now);
    m.select_location(find("Europe/Madrid").unwrap().0, 0);
    m.act("choose-zone", Some(Value::Index(2)), now);
    m.act("next", None, now);
    m.act("back", None, now);
    for id in ["choose-region", "choose-zone", "layout", "variant"] {
        m.act(id, Some(Value::Index(usize::MAX)), now);
    }
    assert_eq!(COUNTRIES[m.region].zones[m.zone].id, "Atlantic/Canary");
    assert_eq!((m.keyboard, m.variant), (us, 1));
}

#[test]
fn regional_clock_uses_zone_rules_and_seasonal_offsets() {
    use super::region::*;
    let madrid = &COUNTRIES[find("Europe/Madrid").unwrap().0].zones[0];
    for (date, expected) in [
        ("2026-01-15T12:00Z", "13:00"),
        ("2026-07-15T12:00Z", "14:00"),
    ] {
        assert_eq!(madrid.time(date.parse().unwrap()), expected);
    }
}

#[test]
fn disk_requires_an_explicit_plan_even_with_sidebar_and_shortcuts() {
    let now = Instant::now();
    let mut m = Model::sample();
    m.act("disk", None, now);
    assert_eq!(m.storage.selected, None);
    for action in [
        "whole",
        "next",
        SidebarLayout::FORWARD,
        "account",
        "summary",
        "run",
    ] {
        m.act(action, None, now);
        assert_eq!(m.step, Step::Disk);
    }
    m.act("choose-disk", Some(Value::Index(1)), now);
    assert!(!m.storage.ready(""));
    m.act("choose-disk", Some(Value::Index(2)), now);
    m.act("whole", None, now);
    let p = m.storage.plan().unwrap();
    assert_eq!(super::disk::capacity(p.root_bytes), "1998,9 GB");
    assert!(!p.erased);
    m.act("next", None, now);
    assert_eq!(m.step, Step::Account);
}

fn fill_password(m: &mut Model, password: &str, confirm: &str, now: Instant) {
    for (key, value) in [("password", password), ("password-confirm", confirm)] {
        m.act(key, Some(Value::Secret(value.to_owned().into())), now);
    }
}
#[test]
fn account_guards_navigation_and_resets_reveals() {
    let mut m = Model::sample();
    let now = Instant::now();
    m.act("disk", None, now);
    m.act("choose-disk", Some(Value::Index(0)), now);
    m.act("alongside", None, now);
    m.act("next", None, now);
    m.act("change-password", None, now);
    for (password, confirm) in [("", ""), ("clave", ""), ("clave", "otra")] {
        fill_password(&mut m, password, confirm, now);
        for action in ["next", SidebarLayout::FORWARD, "system", "summary", "run"] {
            m.act(action, None, now);
            assert_eq!(m.step, Step::Account);
        }
    }
    fill_password(&mut m, "sol", "sol", now);
    m.act("repeat", None, now);
    assert_eq!(m.account.visible, [false, true]);
    m.act("next", None, now);
    assert_eq!(m.step, Step::System);
    assert_eq!(m.account.visible, [false; 2]);
}

#[test]
fn system_tracks_live_adapters_and_preserves_opt_out_on_refresh() {
    use super::system::Adapter::*;
    let mut m = review_plan(2, "whole");
    let now = Instant::now();
    m.act("system", None, now);
    let graphics = |m: &Model| {
        m.system
            .summary(&m.install_plan(&m.storage.plan().unwrap()).unwrap())
    };
    for (card, desc) in [
        (Mesa("AMD".into()), "Mesa"),
        (Legacy("GP106".into()), "Gráficos básicos"),
        (Unknown("PCI".into()), "Gráficos predeterminados"),
        (Virtual("Virtio".into()), "Gráficos virtuales"),
    ] {
        m.system.detect(vec![card]);
        m.act("nvidia", Some(Value::Bool(true)), now);
        assert!(!m.system.enabled());
        assert_eq!(graphics(&m), format!("Linux · {desc}"));
    }
    let hybrid = vec![Mesa("Intel".into()), NvidiaOpen("AD107".into())];
    m.system.detect(hybrid.clone());
    assert_eq!(graphics(&m), "Linux · Mesa + NVIDIA Open");
    m.act("nvidia", Some(Value::Bool(false)), now);
    m.system.detect(hybrid);
    m.act("kernel", Some(Value::Index(2)), now);
    m.act("next", None, now);
    m.act("nvidia", Some(Value::Bool(true)), now);
    assert_eq!(graphics(&m), "Linux Zen · Mesa · NVIDIA Open desactivado");
    m.act("back", None, now);
    m.act("kernel", Some(Value::Index(usize::MAX)), now);
    m.system.detect(vec![NvidiaOpen("TU104".into())]);
    assert_eq!(graphics(&m), "Linux Zen · NVIDIA Open");
}

fn review_plan(drive: usize, mode: &str) -> Model {
    let now = Instant::now();
    let mut m = Model::sample();
    m.act("disk", None, now);
    m.act("choose-disk", Some(Value::Index(drive)), now);
    m.act(mode, None, now);
    m.act("summary", None, now);
    assert_eq!(m.step, Step::Summary);
    m
}

#[test]
fn edit_returns_to_review_only_with_valid_choices() {
    let now = Instant::now();
    let mut m = review_plan(0, "alongside");
    for step in [Step::Region, Step::Account, Step::System, Step::Disk] {
        m.act("edit", Some(Value::Index(step.index())), now);
        assert_eq!(m.step, step);
        if step == Step::Disk {
            m.act("choose-disk", Some(Value::Index(1)), now);
            m.act("next", None, now);
            assert_eq!(m.step, Step::Disk);
            m.act("alongside", None, now);
        }
        m.act("next", None, now);
        assert_eq!(m.step, Step::Summary);
        assert_eq!(m.review, Review::Overview);
    }
    m.act("details", None, now);
    assert_eq!(m.review, Review::Details);
    m.act("details", None, now);
    assert_eq!(m.review, Review::Overview);
    m.act("next", None, now);
    assert_eq!(m.step, Step::Run);
}

#[test]
fn erase_requires_a_separate_confirmation_on_every_route() {
    let now = Instant::now();
    for (drive, mode) in [(0, "whole"), (1, "whole")] {
        let mut m = review_plan(drive, mode);
        m.act("system", None, now);
        m.act("run", None, now);
        assert_eq!(m.step, Step::Summary);
        for action in ["run", SidebarLayout::FORWARD, "next"] {
            m.act(action, None, now);
            assert_eq!(m.review, Review::Confirm);
            let alert = crate::summary::question(&m).unwrap();
            let [cancel, erase] = &alert.buttons[..] else {
                panic!("two answers")
            };
            assert!(cancel.cancel && !cancel.destructive);
            assert!(erase.id == "confirm-erase" && erase.destructive && !erase.default);
            for other in ["next", "run", SidebarLayout::FORWARD, "disk", "details"] {
                m.act(other, None, now);
                assert_eq!(m.step, Step::Summary);
                assert_eq!(m.review, Review::Confirm);
            }
            m.act("cancel-erase", None, now);
            assert_eq!(m.review, Review::Overview);
            m.act("confirm-erase", None, now);
            assert_eq!(m.step, Step::Summary);
        }
        m.act("next", None, now);
        m.act("confirm-erase", None, now);
        assert_eq!(m.step, Step::Run);
        assert!(m.tick(now + DURATION));
    }
}

#[test]
fn review_tracks_edits_and_cannot_compile_a_display_device() {
    use nidara_installer::{Kernel, PlanError};
    let mut m = review_plan(2, "whole");
    let snapshot = |m: &Model| m.install_plan(&m.storage.plan().unwrap()).unwrap();
    let first = snapshot(&m);
    assert_eq!(first.area(&first.target), Err(PlanError::InvalidTarget));
    assert_eq!(first.kernel, Kernel::Linux);
    let now = Instant::now();
    m.act("edit", Some(Value::Index(Step::System.index())), now);
    m.act("kernel", Some(Value::Index(2)), now);
    m.system
        .detect(vec![super::system::Adapter::NvidiaOpen("AD107".into())]);
    m.act("next", None, now);
    let edited = snapshot(&m);
    assert_eq!(edited.kernel, Kernel::Zen);
    assert!(edited.nvidia && !first.nvidia);
    assert_eq!(edited.target, first.target);
    m.account.username = "root".into();
    assert!(m.install_plan(&m.storage.plan().unwrap()).is_none());
}

#[test]
fn all_region_choices_have_an_install_mapping() {
    use super::region::{KEYBOARDS, variants};
    let mut m = review_plan(2, "whole");
    let disk = m.storage.plan().unwrap();
    for lang in 0..LANGUAGES.len() {
        m.language = lang;
        assert!(m.install_plan(&disk).is_some());
    }
    for (i, layout) in KEYBOARDS.iter().enumerate() {
        m.keyboard = i;
        for v in 0..variants(i).len() {
            m.variant = v;
            let plan = m.install_plan(&disk).unwrap();
            assert_eq!(plan.keyboard.layout, layout.code);
            assert_eq!(plan.keyboard.variant.is_empty(), v == 0);
        }
    }
}

#[test]
fn preview_never_requests_inventory_or_a_real_job() {
    let mut m = Model::new(false);
    let now = Instant::now();
    for action in ["disk", "rescan"] {
        m.act(action, None, now);
        assert!(!m.scanning());
    }
    m.act("choose-disk", Some(Value::Index(2)), now);
    m.act("whole", None, now);
    m.act("account", None, now);
    m.act("name", Some(Value::Text("Prueba".into())), now);
    fill_password(&mut m, "ejemplo", "ejemplo", now);
    m.act("summary", None, now);
    m.act("next", None, now);
    assert_eq!(m.step, Step::Run);
    assert!(m.installation.running() && m.job.is_none() && !m.scanning());
    assert!(
        m.storage
            .drive()
            .unwrap()
            .target
            .area(nidara_installer::Mode::Entire)
            .is_err()
    );
}

#[test]
fn the_language_answers_until_the_person_does() {
    use super::region::*;
    let now = Instant::now();
    let mut m = Model::sample();
    let at = |m: &Model| COUNTRIES[m.region].zones[m.zone].id;
    for (i, language) in LANGUAGES.iter().enumerate() {
        m.act("language", Some(Value::Index(i)), now);
        assert_eq!(at(&m), language.zone);
    }
    assert_eq!(KEYBOARDS[m.keyboard].code, "jp");
    m.select_location(find("Europe/Lisbon").unwrap().0, 0);
    m.act("language", Some(Value::Index(2)), now);
    assert_eq!(at(&m), "Europe/Lisbon");
    assert_eq!(KEYBOARDS[m.keyboard].code, "pt");
}

/// The sample answers up to `step`, over the preview's eight disks.
fn at(step: Step) -> Model {
    let now = Instant::now();
    let mut m = Model::sample();
    m.storage.drives = super::disk::drives(8);
    if step.index() > Step::Disk.index() {
        m.step = Step::Disk;
        m.act("choose-disk", Some(Value::Index(1)), now);
        m.act("whole", None, now);
    }
    m.step = step;
    m
}
fn running(outcome: usize, share: u32) -> Model {
    let now = Instant::now();
    let mut m = at(Step::Run);
    m.act("simulation", Some(Value::Index(outcome)), now);
    m.installation.start(now);
    m.installation.tick(now + DURATION * share / 100);
    m
}
type State = (&'static str, fn() -> Model);
/// The window at each step, and in each state a step has.
const STATES: [State; 14] = [
    ("1 welcome", || at(Step::Welcome)),
    ("2 region", || at(Step::Region)),
    ("3 disk", || at(Step::Disk)),
    ("3 disk whole and encrypted", || {
        let now = Instant::now();
        let mut m = at(Step::Disk);
        m.act("choose-disk", Some(Value::Index(1)), now);
        m.act("whole", None, now);
        m.act("encryption", None, now);
        m.keyboard = nidara_installer::KEYBOARDS
            .iter()
            .position(|l| l.code == "cz")
            .unwrap();
        for (key, text) in [("phrase", "clave; prueba"), ("phrase-confirm", "otra")] {
            m.act(key, Some(Value::Secret(text.to_owned().into())), now);
        }
        m
    }),
    ("4 account", || at(Step::Account)),
    ("4 account empty", || {
        let mut m = at(Step::Account);
        m.account = Default::default();
        m
    }),
    ("4 account more", || {
        let now = Instant::now();
        let mut m = at(Step::Account);
        m.act("change-password", None, now);
        m.act("options", None, now);
        fill_password(&mut m, "corta", "otra", now);
        m
    }),
    ("5 system", || at(Step::System)),
    ("6 summary", || at(Step::Summary)),
    ("6 summary details", || {
        let mut m = at(Step::Summary);
        m.act("details", None, Instant::now());
        m
    }),
    ("7 installing", || running(0, 50)),
    ("7 done", || running(0, 200)),
    ("7 failed", || running(1, 200)),
    ("7 details", || {
        let mut m = running(0, 50);
        m.installation.details = true;
        m
    }),
];

/// Every step and state, in every language, at the window's own size and in a narrow one.
/// `NK_PICTURES=<folder>` leaves pictures, at NIDARA_INSTALLER_SIZE.
#[test]
fn every_step_works_in_every_language() {
    let codes: Vec<_> = LANGUAGES.iter().map(|l| l.code).collect();
    let next = std::sync::atomic::AtomicUsize::new(0);
    let work = || {
        let mut broken = vec![];
        let options = nk::WindowOptions::new("nidara-installer", "Nidara", super::preview_size());
        while let Some((what, state)) =
            STATES.get(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed))
        {
            let mut window = super::Installer::new(state()).unwrap();
            broken.extend(nk::check::window(what, &options, &mut window, &codes));
        }
        broken
    };
    let broken = std::thread::scope(|s| {
        let threads: Vec<_> = (0..4).map(|_| s.spawn(work)).collect();
        threads
            .into_iter()
            .flat_map(|t| t.join().unwrap())
            .collect()
    });
    nk::check::none(broken);
}

/// The focus and pointer rules (`nk::audit`) on every control of every step, plain and encrypted.
#[test]
fn every_control_of_every_step_keeps_the_rules() {
    let root = std::env::var_os("NK_SETTINGS_DATA").map_or_else(
        || std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../build/settings-data"),
        std::path::PathBuf::from,
    );
    let exports = nk_platform::exports::Exports::load(&root).expect("export settings-data first");
    let look = nk::WindowStyle::load(
        &exports,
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
    let mark =
        nk_icons::Icon::parse(include_bytes!("../../../assets/brand/nidara-logo.svg")).unwrap();
    let fonts = nk_text::FontSet::discover_required().unwrap();
    let mut text = nk_text::ParleyBackend::new(std::sync::Arc::new(fonts)).unwrap();
    let now = Instant::now();
    let mut broken = vec![];
    let mut clicked = 0;
    let mut m = Model::sample();
    for step in STEPS {
        if step == Step::Run {
            // Reached by confirming; the page is the same.
            m.step = step;
        }
        assert_eq!(m.step, step);
        if step == Step::Disk {
            m.act("choose-disk", Some(Value::Index(1)), now);
            m.act("whole", None, now);
            m.act("encryption", None, now);
            for key in ["phrase", "phrase-confirm"] {
                let secret = Value::Secret("clave de prueba".to_owned().into());
                m.act(key, Some(secret), now);
            }
        }
        let tree = super::pages::content(&look, &m, &mark);
        for rules in [nk::audit::focus, nk::audit::pointer] {
            let found = rules(&tree, 800., &look.tokens, &look.types, &mut text);
            clicked += found.clicked;
            broken.extend(found.broken.into_iter().map(|b| format!("{step:?}: {b}")));
        }
        m.act("next", None, now);
    }
    assert!(clicked > 20, "{clicked} clicked");
    assert!(broken.is_empty(), "{}", broken.join("\n"));
}
