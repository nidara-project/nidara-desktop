// SPDX-License-Identifier: GPL-3.0-or-later
//! The progress screen. The live job and the preview's timed fixture both fill a `Status`.
use super::{
    i18n::{number, t, tf},
    model::Model,
    room::Room,
    welcome,
};
use nk::{Align, Ink, Justify, Node, Padding, Space, Type, Value, Weight, WindowStyle, prelude::*};
use std::time::{Duration, Instant};

pub const DURATION: Duration = Duration::from_secs(32);
const SCENARIOS: [&str; 3] = ["Normal", "Disk full", "Damaged USB"];
// The times are the preview's. A live job takes its own from the helper's events.
pub const PHASES: [(u64, &str, &str, usize); 5] = [
    (0, "phase.medium", "phase.medium-now", 0),
    (2560, "phase.disk", "phase.disk-now", 0),
    (5120, "phase.base", "phase.base-now", 428),
    (17920, "phase.desktop", "phase.desktop-now", 248),
    (28480, "phase.setup", "phase.setup-now", 0),
];

const DONE: (&str, &str) = ("run.restart-hint", "run.usb-hint");

#[derive(Default, Copy, Clone, PartialEq, Debug)]
enum Outcome {
    #[default]
    Success,
    Space,
    Usb,
}
impl Outcome {
    fn limit(self) -> Duration {
        match self {
            Self::Success => DURATION,
            Self::Space => Duration::from_millis(21760),
            Self::Usb => Duration::from_millis(1600),
        }
    }
    fn message(self) -> (&'static str, &'static str) {
        match self {
            Self::Success => DONE,
            Self::Space => (
                "There is not enough space for the desktop.",
                "The disk had already been prepared. Check the space of the target partition.",
            ),
            Self::Usb => (
                "The files on the USB drive could not be verified.",
                "The target disk is untouched. Check the image and create the USB drive again.",
            ),
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum End {
    Done,
    /// What happened, and what it means for the disk.
    Failed(&'static str, &'static str),
}
#[derive(Default)]
pub struct Status {
    pub phase: usize,
    pub elapsed: Duration,
    pub spent: [Duration; PHASES.len()],
    pub fraction: f64,
    /// How many packages are in, out of how many, while they go in.
    pub packages: Option<(usize, usize)>,
    pub end: Option<End>,
}
impl Status {
    fn percent(&self) -> u8 {
        (self.fraction * 100.) as u8
    }
    /// The key of a phase's state.
    fn state(&self, i: usize) -> &'static str {
        if i > self.phase {
            "run.pending"
        } else if i < self.phase || self.end == Some(End::Done) {
            "run.complete"
        } else if self.end.is_none() {
            "run.active"
        } else {
            "run.error"
        }
    }
    fn count(&self) -> String {
        let (key, n, total) = match self.packages {
            Some((n, total)) => ("run.packages", n, total),
            None => ("run.phase", self.phase + 1, PHASES.len()),
        };
        tf(key, &[("n", &n.to_string()), ("total", &total.to_string())])
    }
    pub fn report(&self, title: &str) -> String {
        use std::fmt::Write;
        let mut text = format!("{title} · {} ms\n", self.elapsed.as_millis());
        for (i, (_, label, _, _)) in PHASES.iter().enumerate() {
            let _ = writeln!(
                text,
                "{} · {} · {} ms",
                t(label),
                t(self.state(i)),
                self.spent[i].as_millis()
            );
        }
        match self.end {
            None => text.push_str(&self.count()),
            Some(End::Failed(what, _)) => text.push_str(t(what)),
            Some(End::Done) => {}
        }
        text
    }
}

#[derive(Default)]
pub struct Simulation {
    start: Option<Instant>,
    elapsed: Duration,
    outcome: Outcome,
    pub details: bool,
    pub notice: Option<&'static str>,
}
fn clock(d: Duration) -> String {
    let s = d.as_secs();
    if s < 3600 {
        format!("{:02}:{:02}", s / 60, s % 60)
    } else {
        format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
    }
}
fn bounds(i: usize) -> (Duration, Duration) {
    (
        Duration::from_millis(PHASES[i].0),
        PHASES
            .get(i + 1)
            .map_or(DURATION, |p| Duration::from_millis(p.0)),
    )
}
impl Simulation {
    pub fn start(&mut self, now: Instant) {
        *self = Self {
            start: Some(now),
            outcome: self.outcome,
            ..Default::default()
        };
    }
    pub fn running(&self) -> bool {
        self.start.is_some()
    }
    pub fn tick(&mut self, now: Instant) -> bool {
        let Some(start) = self.start else {
            return false;
        };
        let next = now
            .saturating_duration_since(start)
            .min(self.outcome.limit());
        if next <= self.elapsed {
            return false;
        }
        self.elapsed = next;
        if next == self.outcome.limit() {
            self.start = None;
        }
        true
    }
    #[cfg(test)]
    pub fn percent(&self) -> u8 {
        (self.elapsed.as_millis() * 100 / DURATION.as_millis()) as u8
    }
    fn phase(&self) -> usize {
        PHASES.partition_point(|p| u128::from(p.0) <= self.elapsed.as_millis()) - 1
    }
    fn spent(&self, i: usize) -> Duration {
        let (start, end) = bounds(i);
        self.elapsed.min(end).saturating_sub(start)
    }
    fn packages(&self) -> Option<(usize, usize)> {
        let i = self.phase();
        let total = PHASES[i].3;
        let (start, end) = bounds(i);
        let n = 1 + self.spent(i).as_millis() * total as u128 / (end - start).as_millis();
        (total > 0).then_some((n as usize, total))
    }
    fn status(&self) -> Status {
        Status {
            phase: self.phase(),
            elapsed: self.elapsed,
            spent: std::array::from_fn(|i| self.spent(i)),
            fraction: self.elapsed.as_secs_f64() / DURATION.as_secs_f64(),
            packages: self.packages(),
            end: (!self.running()).then(|| match self.outcome {
                Outcome::Success => End::Done,
                failed => {
                    let (what, advice) = failed.message();
                    End::Failed(what, advice)
                }
            }),
        }
    }
    pub fn report(&self) -> String {
        self.status().report("Nidara · Preview")
    }
    pub fn act(&mut self, key: &str, v: Option<Value>, now: Instant) {
        self.notice = None;
        match (key, v) {
            ("simulation", Some(Value::Index(n))) if n < SCENARIOS.len() => {
                self.outcome = [Outcome::Success, Outcome::Space, Outcome::Usb][n];
                self.start(now);
            }
            ("repeat", _) => {
                self.outcome = Outcome::Success;
                self.start(now);
            }
            ("repeat-preview", _) => self.start(now),
            ("run-details", _) => self.details = !self.details,
            ("restart" | "shutdown", _) if self.elapsed == DURATION => {
                self.notice = Some(if key == "restart" {
                    "Restart simulated. The computer stays on."
                } else {
                    "Shutdown simulated. The computer stays on."
                })
            }
            _ => {}
        }
    }
}

fn percent(s: &Status) -> String {
    tf("percent", &[("n", &s.percent().to_string())])
}

struct Screen<'a> {
    look: &'a WindowStyle,
    status: &'a Status,
    /// A real installation, not the preview.
    live: bool,
    room: Room,
}
impl Screen<'_> {
    fn label(&self, key: &str, text: impl Into<String>, ty: Type) -> nk::Label {
        nk::Label::new(key, text, self.look.types.style(ty, Weight::Regular))
    }
    fn button(&self, key: &str, text: &str) -> nk::Button {
        nk::Button::new(
            key,
            text,
            key,
            self.look.types.style(Type::Body, Weight::Medium),
        )
    }
    fn progress(&self) -> Node {
        let s = self.status;
        let bar = nk::ProgressBar {
            value: s.fraction,
            thickness: 7.,
            ink: self
                .look
                .tokens
                .look
                .accent
                .components
                .map(|v| (v * 255.).round() as u8),
        };
        let metrics = nk::Row::new(
            "metrics",
            vec![
                self.label("count", s.count(), Type::Small)
                    .ink(Ink::Secondary)
                    .grow()
                    .into(),
                self.label(
                    "elapsed",
                    tf("run.time", &[("time", &clock(s.elapsed))]),
                    Type::Small,
                )
                .ink(Ink::Secondary)
                .into(),
                self.label("percent", percent(s), Type::Small).into(),
            ],
        )
        .gap(Space::S4)
        .align(Align::Center);
        nk::Column::new("meter", vec![bar.node("bar").height(7.), metrics.into()])
            .gap(Space::S2)
            .width(self.room.scale(420., 560.))
            .margin_resolved(12., 0., 8., 0.)
            .into()
    }
    fn details(&self, m: &Model) -> Vec<Node> {
        let s = self.status;
        let rows = PHASES
            .iter()
            .enumerate()
            .map(|(i, (_, title, _, _))| {
                let state = s.state(i);
                let ink = match state {
                    "run.error" => Ink::Danger,
                    "run.active" => Ink::Primary,
                    _ => Ink::Secondary,
                };
                let duration = if i > s.phase {
                    "—".to_string()
                } else {
                    {
                        let n = number(format!("{:.2}", s.spent[i].as_secs_f64()));
                        tf("seconds", &[("n", &n)])
                    }
                };
                nk::Row::new(
                    format!("phase/{i}"),
                    vec![
                        self.label(&format!("title/{i}"), t(title), Type::Body)
                            .grow()
                            .into(),
                        self.label(&format!("state/{i}"), t(state), Type::Small)
                            .ink(ink)
                            .into(),
                        self.label(&format!("time/{i}"), duration, Type::Small)
                            .into(),
                    ],
                )
                .align(Align::Center)
                .gap(Space::S5)
                .into()
            })
            .collect();
        let drive = m.storage.drive().expect("installation requires a drive");
        let status = match s.end {
            None => format!("{} {}", t(PHASES[s.phase].2), s.count()),
            Some(End::Done) => t("run.done").into(),
            Some(End::Failed(what, _)) => t(what).into(),
        };
        vec![
            self.label("title", t("details"), Type::Title1).into(),
            self.label(
                "device",
                format!(
                    "{} · {} · {}",
                    drive.name,
                    drive.target.path,
                    tf("run.total", &[("time", &clock(s.elapsed))])
                ),
                Type::Body,
            )
            .ink(Ink::Secondary)
            .into(),
            nk::Group::new(
                "timings",
                nk::Column::new("phases", rows)
                    .gap(Space::S5)
                    .padding(Padding::all(Space::S5))
                    .grow(),
            )
            .width(self.room.scale(510., 640.))
            .into(),
            self.label("status", status, Type::Small)
                .ink(Ink::Secondary)
                .wrap()
                .into(),
            nk::Row::new(
                "actions",
                vec![
                    self.button("copy-report", t("run.copy")).into(),
                    self.button("run-details", t("run.close"))
                        .appearance(nk::ButtonAppearance::Default)
                        .into(),
                ],
            )
            .gap(Space::S2)
            .into(),
        ]
    }
    fn content(&self, m: &Model, mark: &nk_icons::Icon) -> Vec<Node> {
        let s = self.status;
        if m.installation.details {
            return self.details(m);
        }
        let running = s.end.is_none();
        let success = s.end == Some(End::Done);
        let title = if running {
            t("run.installing")
        } else if success {
            t("run.ready")
        } else {
            t("run.failed")
        };
        let (phase, advice) = match s.end {
            None => (PHASES[s.phase].2, ""),
            Some(End::Done) => DONE,
            Some(End::Failed(what, advice)) => (what, advice),
        };
        let edge = if m.compact {
            92.
        } else {
            m.room.scale(110., 140.)
        };
        let icon: Node = if running {
            let pulse = if m.reduced {
                1.
            } else {
                0.915 + 0.085 * (s.elapsed.as_secs_f64() * std::f64::consts::TAU / 3.8).cos()
            };
            welcome::logo(self.look, mark, edge, pulse).into()
        } else if success {
            let face = welcome::logo(self.look, mark, edge, 1.);
            let badge =
                nk::DrawingArea::painted("badge", t("run.complete"), (36., 36.), |canvas, f| {
                    let (x, y) = f.origin;
                    canvas.dot((x + 18., y + 18.), 36., f.ink.success);
                });
            let check = nk::Overlay::new("check", badge).layer(
                Align::Center,
                Align::Center,
                Padding::default(),
                nk::Image::new("ok", "nd-emblem-default", 22.),
            );
            nk::Overlay::new("ready", face)
                .layer(Align::End, Align::End, Padding::default(), check)
                .into()
        } else {
            nk::Image::new("error", "nd-dialog-warning", 66.).into()
        };
        let mut nodes = vec![
            icon,
            nk::Label::new(
                "heading",
                title,
                self.look.types.style(Type::Title1, Weight::Semibold),
            )
            .margin_resolved(10., 0., 0., 0.)
            .into(),
            self.label("phase", t(phase), Type::Body)
                .ink(Ink::Secondary)
                .wrap()
                .into(),
        ];
        if running {
            nodes.push(self.progress());
        } else {
            nodes.push(
                nk::Label::new("advice", t(advice), {
                    let mut style = self.look.types.style(Type::Small, Weight::Regular);
                    style.alignment = nk_text::Alignment::Center;
                    style
                })
                .ink(Ink::Secondary)
                .width(m.room.scale(470., 600.))
                .wrap()
                .into(),
            );
            let timing = if success {
                tf("run.total", &[("time", &clock(s.elapsed))])
            } else {
                format!(
                    "{} · {} · {}",
                    t(PHASES[s.phase].1),
                    clock(s.elapsed),
                    percent(s)
                )
            };
            nodes.push(self.label("elapsed", timing, Type::Body).into());
            let (left, right) = if success {
                (
                    self.button("shutdown", t("run.shutdown")),
                    self.button("restart", t("run.restart")),
                )
            } else {
                (
                    self.button("copy-report", t("run.copy")),
                    if self.live {
                        self.button("try-again", t("run.retry"))
                    } else {
                        self.button("repeat", "Run again without errors")
                    },
                )
            };
            nodes.push(
                nk::Row::new(
                    "actions",
                    vec![
                        left.into(),
                        right.appearance(nk::ButtonAppearance::Default).into(),
                    ],
                )
                .gap(Space::S3)
                .into(),
            );
        }
        let more = if running || success {
            t("run.show-details")
        } else {
            t("run.error-details")
        };
        nodes.push(
            nk::Button::with_child(
                "run-details",
                more,
                "run-details",
                nk::Row::new(
                    "more",
                    vec![
                        nk::Image::new("arrow", "nd-pan-end", 14.).into(),
                        self.label("detail-label", more, Type::Small)
                            .ink(Ink::Secondary)
                            .into(),
                    ],
                )
                .align(Align::Center)
                .gap(Space::S1),
            )
            .height(32.)
            .into(),
        );
        nodes
    }
}
pub fn view(look: &WindowStyle, m: &Model, mark: &nk_icons::Icon) -> Node {
    let sim = &m.installation;
    let preview;
    let status = match &m.job {
        Some(job) => job.status(),
        None => {
            preview = sim.status();
            &preview
        }
    };
    let ui = Screen {
        look,
        status,
        live: m.job.is_some(),
        room: m.room,
    };
    let visible = if sim.details {
        "log"
    } else if status.end.is_none() {
        "active"
    } else {
        "result"
    };
    let pages = ["active", "result", "log"]
        .into_iter()
        .map(|key| {
            if key == visible {
                nk::DeckPage::new(
                    key,
                    nk::Column::new(format!("stage/{key}"), ui.content(m, mark))
                        .align(Align::Center)
                        .justify(Justify::Center)
                        .gap(if m.compact { Space::S3 } else { Space::S4 })
                        .grow(),
                )
            } else {
                nk::DeckPage::lazy(key)
            }
        })
        .collect();
    let controls = nk::Row::new(
        "preview-actions",
        vec![
            ui.button("summary", t("to-summary")).into(),
            ui.label("preview-label", "Example", Type::Small)
                .ink(Ink::Secondary)
                .into(),
            nk::DropDown::new(
                "simulation",
                "Simulated scenario",
                "simulation",
                SCENARIOS.iter().map(|v| v.to_string()).collect(),
                sim.outcome as usize,
            )
            .width(188.)
            .into(),
            ui.button("repeat-preview", "Repeat").into(),
        ],
    )
    .align(Align::Center)
    .gap(Space::S3);
    let mut nodes: Vec<Node> = vec![
        nk::PageDeck::new("run-states", visible, pages)
            .grow()
            .into(),
    ];
    let notice = if m.job.is_some() {
        sim.notice
    } else {
        Some(sim.notice.unwrap_or("Preview · No disk is changed"))
    };
    if let Some(notice) = notice {
        nodes.push(
            ui.label("notice", t(notice), Type::Small)
                .ink(Ink::Secondary)
                .into(),
        );
    }
    if m.job.is_none() {
        nodes.push(controls.into());
    }
    nk::Column::new("installation", nodes)
        .align(Align::Center)
        .gap(Space::S3)
        .padding(Padding::all(Space::S5))
        .grow()
        .into()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn elapsed_is_monotonic_through_details_and_stops_at_each_outcome() {
        let now = Instant::now();
        for (index, phase, end_ms, percent) in
            [(0, 4, 32000, 100), (1, 3, 21760, 68), (2, 0, 1600, 5)]
        {
            let mut s = Simulation::default();
            s.act("simulation", Some(Value::Index(index)), now);
            s.act("run-details", None, now);
            assert!(s.tick(now + Duration::from_secs(1)));
            assert!(!s.tick(now));
            assert_eq!(s.elapsed, Duration::from_secs(1));
            assert!(s.tick(now + DURATION * 2));
            assert_eq!(s.phase(), phase);
            assert_eq!(s.percent(), percent);
            assert_eq!(s.elapsed, Duration::from_millis(end_ms));
            assert_eq!((0..5).map(|i| s.spent(i)).sum::<Duration>(), s.elapsed);
            assert!(!s.running());
            assert!(!s.tick(now + DURATION * 3));
            assert_eq!(
                s.status().state(phase),
                if index == 0 {
                    "run.complete"
                } else {
                    "run.error"
                }
            );
            assert!(s.report().contains(&format!("{end_ms} ms")));
            if index != 0 {
                assert_eq!(s.status().state(phase + 1), "run.pending");
            }
            s.act("repeat", None, now + DURATION * 3);
            assert_eq!(s.percent(), 0);
            assert!(!s.details);
            assert!(s.tick(now + DURATION * 4));
            assert_eq!(s.percent(), 100);
        }
    }
    #[test]
    fn milestones_advance_without_double_counting() {
        let now = Instant::now();
        let mut s = Simulation::default();
        s.start(now);
        for i in 1..PHASES.len() {
            let edge = now + bounds(i).0;
            s.tick(edge - Duration::from_millis(1));
            assert_eq!(s.phase(), i - 1);
            s.tick(edge);
            assert_eq!(s.phase(), i);
            assert_eq!(s.spent(i), Duration::ZERO);
            assert_eq!(s.status().state(i - 1), "run.complete");
        }
        assert_eq!(clock(Duration::from_secs(3599)), "59:59");
        assert_eq!(clock(Duration::from_secs(3662)), "1:01:02");
    }
}
