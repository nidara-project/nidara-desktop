// SPDX-License-Identifier: LGPL-3.0-or-later
use crate::{
    calendar::{Date, Weekday},
    *,
};
use std::time::Instant;

fn lay(s: &mut ViewState, date: &str, enabled: bool) {
    let calendar = Calendar::new("cal", "choose", date.parse().unwrap())
        .today(Date::new(2024, 2, 14).unwrap(), "Today")
        .weekdays(
            Weekday::Sunday,
            ["Su", "Mo", "Tu", "We", "Th", "Fr", "Sa"].map(String::from),
        )
        .enabled(enabled);
    let view = Column::new(
        "page",
        vec![
            calendar.into(),
            Button::new("after", "After", "after").into(),
        ],
    )
    .into();
    s.layout(
        &view,
        (560., 620.),
        1.,
        crate::tests::tokens().with_types(&crate::tests::types()),
        &mut crate::tests::backend(),
        Instant::now(),
    );
    assert!(
        s.component_errors().is_empty(),
        "{:?}",
        s.component_errors()
    );
}
#[test]
fn a_calendar_in_a_popover_shows_every_day_whole() {
    let calendar: Node = Calendar::new("cal", "choose", "2024-02-29".parse().unwrap())
        .heading("septiembre 2024", "Mes anterior", "Mes siguiente")
        .into();
    let mut s = ViewState::new(100);
    let page = Row::new(
        "page",
        vec![Column::new("popover", vec![calendar]).width(300.).into()],
    );
    s.layout(
        &page.into(),
        (400., 500.),
        1.,
        crate::tests::tokens().with_types(&crate::tests::types()),
        &mut crate::tests::backend(),
        Instant::now(),
    );
    let label = s.rect(&"cal/2024-02-28/label".into()).unwrap();
    let day = s.rect(&"cal/2024-02-28".into()).unwrap();
    assert!(label[0] >= day[0] && label[0] + label[2] <= day[0] + day[2]);
    assert!(label[2] > 14., "both figures: {label:?}");
    assert!(day[2] >= 32. && day[3] >= 32., "{day:?}");
}
fn expect(a: Option<Activated>, date: &str) {
    let a = a.expect("date reported");
    assert_eq!(a.action, "choose");
    assert_eq!(a.value, Some(Value::Text(date.into())));
}
#[test]
fn calendar_keys_keep_one_day_stop_across_months() {
    use KeyInput::*;
    let mut s = ViewState::new(100);
    lay(&mut s, "2024-01-31", true);
    for id in ["cal/previous", "cal/next", "cal/selected"] {
        s.key(Tab);
        assert_eq!(s.focus(), Some(&id.into()));
    }
    for (key, next) in [
        (PageDown, "2024-02-29"),
        (Right, "2024-03-01"),
        (Up, "2024-02-23"),
        (Down, "2024-03-01"),
        (Left, "2024-02-29"),
        (LineStart, "2024-02-01"),
        (PageUp, "2024-01-01"),
        (Left, "2023-12-31"),
        (LineStart, "2023-12-01"),
        (LineEnd, "2023-12-31"),
        (Activate, "2023-12-31"),
    ] {
        expect(s.key(key), next);
        lay(&mut s, next, true);
        assert_eq!(s.focus(), Some(&"cal/selected".into()));
    }
    s.key(Tab);
    assert_eq!(s.focus(), Some(&"after".into()));
}
#[test]
fn calendar_reader_has_only_real_days_and_one_checked_choice() {
    let mut s = ViewState::new(100);
    lay(&mut s, "2024-02-29", true);
    let tree = s.semantics(nk_a11y::Node::new(1, nk_a11y::Role::Window, "W"), 2);
    let days: Vec<_> = tree
        .nodes
        .values()
        .filter(|n| n.role == nk_a11y::Role::RadioButton)
        .collect();
    assert_eq!(days.len(), 29);
    assert_eq!(
        days.iter()
            .filter(|n| n.states.checked)
            .map(|n| n.name.as_str())
            .collect::<Vec<_>>(),
        ["2024-02-29"]
    );
    assert!(days.iter().any(|n| n.name == "Today, 2024-02-14"));
    expect(s.request(&"cal/2024-02-14".into(), true), "2024-02-14");
    expect(s.request(&"cal/previous".into(), true), "2024-01-29");
    lay(&mut s, "2024-02-29", false);
    for key in ["cal/previous", "cal/next", "cal/2024-02-14", "cal/selected"] {
        assert!(s.request(&key.into(), true).is_none());
    }
}
#[test]
fn calendar_sunday_first_sixth_week_and_pointer() {
    let mut s = ViewState::new(100);
    lay(&mut s, "2024-03-01", true);
    let [x, y, w, h] = s.rect(&"cal/2024-03-31".into()).unwrap();
    let first = s.rect(&"cal/2024-03-03".into()).unwrap();
    assert_eq!(x, first[0]);
    assert!(y > first[1] + 3. * h);
    assert!(s.rect(&"cal/selected".into()).unwrap()[0] > x + 4. * w);
    s.pointer_motion(x + w / 2., y + h / 2.);
    assert!(s.button(true, Instant::now()).is_none());
    expect(s.button(false, Instant::now()), "2024-03-31");
}

#[test]
fn calendar_stops_at_the_supported_years() {
    for (date, button, key) in [
        (Date::MIN, "cal/previous", KeyInput::Left),
        (Date::MAX, "cal/next", KeyInput::Right),
    ] {
        let mut s = ViewState::new(100);
        lay(&mut s, &date.to_string(), true);
        assert!(s.request(&button.into(), true).is_none());
        s.request(&"cal/selected".into(), false);
        assert!(s.key(key).is_none());
        assert_eq!(s.focus(), Some(&"cal/selected".into()));
    }
}

#[test]
fn a_calendar_and_a_time_keep_their_own_width_in_a_wide_column() {
    let mut s = ViewState::new(100);
    let view = Node::column(
        "content",
        vec![
            Calendar::new("own", "choose", Date::new(2024, 2, 29).unwrap()).into(),
            TimeField::new("time", "Time", "set", "09:30").into(),
        ],
    );
    s.layout(
        &view,
        (1040., 620.),
        1.,
        crate::tests::tokens().with_types(&crate::tests::types()),
        &mut crate::tests::backend(),
        Instant::now(),
    );
    let day = s.rect(&"own/2024-02-08".into()).unwrap();
    assert!(
        (day[2] - day[3]).abs() < 12.,
        "a day is about square: {day:?}"
    );
    let time = s.rect(&"time".into()).unwrap();
    assert!(time[0] < 1. && time[2] < 120., "{time:?}");
}

#[test]
fn calendar_partial_weeks_align_with_full_weeks_when_stretched() {
    let mut s = ViewState::new(100);
    let calendar = Node::from(Calendar::new(
        "wide",
        "choose",
        Date::new(2024, 2, 29).unwrap(),
    ))
    .across(Align::Stretch);
    let view = Node::group("card", Node::column("content", vec![calendar]));
    for scale in [1., 1.25] {
        s.layout(
            &view,
            (1040., 620.),
            scale,
            crate::tests::tokens().with_types(&crate::tests::types()),
            &mut crate::tests::backend(),
            Instant::now(),
        );
        let cell = |id: &str| s.rect(&format!("wide/{id}").into()).unwrap();
        let thursday = cell("2024-02-08");
        for key in ["2024-02-01", "selected", "column/3"] {
            let r = cell(key);
            assert!(
                (r[0] - thursday[0]).abs() < 1.,
                "{key} {r:?} vs {thursday:?}"
            );
            assert!((r[2] - thursday[2]).abs() < 1.);
        }
        assert!(
            thursday[2] > 125.,
            "the day shares the full width: {thursday:?}"
        );
    }
}
