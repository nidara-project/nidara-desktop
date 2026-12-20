// SPDX-License-Identifier: GPL-3.0-or-later
use super::model::*;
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
        assert_eq!(m.step, step);
    }
    m.act("disk", None, now);
    m.act("encryption", None, now);
    m.act("summary", None, now);
    assert_eq!(m.step, Step::Summary);
    assert_eq!((m.disk, m.region, m.kernel, m.language), (1, 2, 2, 3));
    assert_eq!(m.username, "ana");
    assert!(m.encrypted);
}

#[test]
fn simulation_stops_when_leaving_and_can_be_replayed() {
    let now = Instant::now();
    let mut m = Model::sample();
    m.act("summary", None, now);
    m.act("next", None, now);
    assert_eq!(m.step, Step::Run);
    assert!(m.tick(now + DURATION / 2));
    assert_eq!(m.progress, 50);
    m.act("back", None, now + DURATION / 2);
    assert!(!m.tick(now + DURATION));
    assert_eq!(m.progress, 0);
    m.act("run", None, now + DURATION);
    m.act("repeat", None, now + DURATION * 2);
    assert!(m.tick(now + DURATION * 4));
    assert_eq!(m.progress, 100);
    assert!(!m.tick(now + DURATION * 5));
    m.act("welcome", None, now + DURATION * 5);
    assert_eq!(m.step, Step::Welcome);
}
