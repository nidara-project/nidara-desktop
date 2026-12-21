// SPDX-License-Identifier: GPL-3.0-or-later
use super::{installation::DURATION, model::*};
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
    for (step, action, value) in [
        (Step::Disk, "choose-disk", Value::Index(1)),
        (Step::Region, "choose-region", Value::Index(2)),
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
fn map_shortcuts_and_manual_keyboard_survive_navigation() {
    use super::region::*;
    let mut m = Model::sample();
    let now = Instant::now();
    m.act("region", None, now);
    m.act("map/America/Mexico_City", None, now);
    assert_eq!(COUNTRIES[m.region].code, "MX");
    assert_eq!(KEYBOARDS[m.keyboard].0, "latam");
    m.act("layout", Some(Value::Index(2)), now);
    m.act("variant", Some(Value::Index(1)), now);
    m.act("map/Europe/Madrid", None, now);
    m.act("choose-zone", Some(Value::Index(2)), now);
    m.act("next", None, now);
    m.act("back", None, now);
    for id in [
        "choose-region",
        "choose-zone",
        "layout",
        "variant",
        "map/bogus",
    ] {
        m.act(id, Some(Value::Index(usize::MAX)), now);
    }
    assert_eq!(COUNTRIES[m.region].zones[m.zone].id, "Atlantic/Canary");
    assert_eq!((m.keyboard, m.variant), (2, 1));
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
fn zoom_back_close_and_list_selection_stay_in_region() {
    use super::{atlas, region::find};
    let now = Instant::now();
    let mut m = Model::sample();
    m.act("region", None, now);
    m.act("open-map", None, now);
    let world = m.zoom.last().unwrap();
    let i = world
        .pins
        .iter()
        .position(|pin| pin.places.len() > 1)
        .unwrap();
    let pin = format!("pin/{i}");
    m.act(&pin, None, now);
    assert_eq!(m.zoom.len(), 2);
    m.act("back", None, now);
    assert_eq!(m.zoom.len(), 1);
    m.act("close-map", None, now);
    assert!(m.zoom.is_empty());
    assert_eq!((m.region, m.zone), find("Europe/Madrid").unwrap());
    m.act("open-map", None, now);
    let places = m.zoom[0].places();
    let n = places
        .iter()
        .position(|p| atlas::zone(*p).id == "Atlantic/Canary")
        .unwrap();
    m.act("zone-list", Some(Value::Index(n + 1)), now);
    assert_eq!((m.region, m.zone), places[n]);
    assert!(m.zoom.is_empty());
    assert_eq!(m.step, Step::Region);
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
    m.act("choose-disk", Some(Value::Index(2)), now);
    m.act("alongside", None, now);
    assert!(!m.storage.ready());
    m.act("whole", None, now);
    let p = m.storage.plan().unwrap();
    assert_eq!(p.volume, 2000);
    assert!(!p.erased);
    m.act("next", None, now);
    assert_eq!(m.step, Step::Account);
}

#[test]
fn simulated_disk_plan_preserves_or_replaces_only_the_requested_space() {
    let mut s = Model::sample().storage;
    for (i, total, used) in [(0, 1000, 720), (1, 512, 352)] {
        s.act("choose-disk", Some(Value::Index(i)));
        assert!(!s.ready() && !s.encrypted);
        assert_eq!(super::disk::filesystem(s.root_fs(), s.encrypted), "Btrfs");
        for (action, amount, wipes) in [
            ("whole", total, true),
            ("alongside", total - used, false),
            ("manual", total - used, false),
        ] {
            s.act(action, None);
            let plan = s.plan().unwrap();
            assert_eq!((plan.volume, plan.erased), (amount, wipes));
        }
        s.act("root", Some(Value::Index(1)));
        let plan = s.plan().unwrap();
        assert_eq!((plan.volume, plan.erased), (used, true));
        assert!(plan.message.contains(&plan.drive.target.path));
        s.act("alongside", None);
        assert!(!s.plan().unwrap().erased);
        s.act("filesystem", Some(Value::Index(1)));
        s.act("encryption", None);
        assert_eq!(
            super::disk::filesystem(s.root_fs(), s.encrypted),
            "ext4 · Cifrado"
        );
    }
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
    if mode == "manual" {
        m.act("root", Some(Value::Index(1)), now);
    }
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
            m.act("choose-disk", Some(Value::Index(2)), now);
            m.act("next", None, now);
            assert_eq!(m.step, Step::Disk);
            m.act("whole", None, now);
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
    for (drive, mode) in [(0, "whole"), (1, "manual")] {
        let mut m = review_plan(drive, mode);
        m.act("system", None, now);
        m.act("run", None, now);
        assert_eq!(m.step, Step::Summary);
        for action in ["run", SidebarLayout::FORWARD, "next"] {
            m.act(action, None, now);
            assert_eq!(m.review, Review::Confirm);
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
    assert_eq!(first.root_mib(&first.target), Err(PlanError::InvalidTarget));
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
    for (i, (layout, _)) in KEYBOARDS.iter().enumerate() {
        m.keyboard = i;
        for v in 0..variants(i).len() {
            m.variant = v;
            let plan = m.install_plan(&disk).unwrap();
            assert_eq!(plan.keyboard.layout, *layout);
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
    assert!(m.storage.drive().unwrap().target.empty_root_mib().is_err());
}
