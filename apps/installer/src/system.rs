// SPDX-License-Identifier: GPL-3.0-or-later
//! System choices from the live PCI inventory.
use super::i18n::{number, t, tf};
use super::room::Room;
use nk::{Ink, Node, Space, Type, Weight, WindowStyle, prelude::*};

pub const KERNELS: [(&str, &str); 3] = [
    ("Linux", "system.linux"),
    ("Linux LTS", "system.lts"),
    ("Linux Zen", "system.zen"),
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Adapter {
    Mesa(String),
    NvidiaOpen(String),
    Legacy(String),
    Virtual(String),
    Unknown(String),
}
use Adapter::*;

#[derive(Default)]
pub struct Setup {
    preview: Option<usize>,
    pub platform: super::hardware::Platform,
    pub kernel: usize,
    pub adapters: Vec<Adapter>,
    opted_out: bool,
}
impl Setup {
    pub fn preview(&mut self, n: usize) {
        let cards = match n {
            0 => vec![Virtual("VirtIO GPU".into())],
            1 => vec![Mesa("AMD Radeon".into())],
            2 => vec![
                Mesa("Intel Iris Xe".into()),
                NvidiaOpen("GeForce RTX 4060".into()),
            ],
            3 => vec![Legacy("GeForce GTX 1060".into())],
            4 => vec![Unknown(String::new())],
            _ => return,
        };
        self.detect(cards);
        self.preview = Some(n);
    }
    pub fn detect(&mut self, adapters: Vec<Adapter>) {
        self.preview = None;
        if self.adapters != adapters {
            self.opted_out = false;
            self.adapters = adapters;
        }
    }
    fn adapters(&self) -> &[Adapter] {
        &self.adapters
    }
    fn supports_open(&self) -> bool {
        self.adapters().iter().any(|a| matches!(a, NvidiaOpen(_)))
    }
    pub fn enabled(&self) -> bool {
        self.supports_open() && !self.opted_out
    }
    pub fn act(&mut self, key: &str, value: Option<nk::Value>) {
        match (key, value) {
            ("preview-gpu", Some(nk::Value::Index(i))) if self.preview.is_some() => self.preview(i),
            ("kernel", Some(nk::Value::Index(i))) if i < KERNELS.len() => self.kernel = i,
            ("nvidia", Some(nk::Value::Bool(on))) if self.supports_open() => self.opted_out = !on,
            _ => {}
        }
    }
    pub fn summary(&self, plan: &nidara_installer::InstallPlan) -> String {
        use nidara_installer::Kernel;
        let kernel = KERNELS[match plan.kernel {
            Kernel::Linux => 0,
            Kernel::Lts => 1,
            Kernel::Zen => 2,
        }]
        .0;
        if self.supports_open() && !plan.nvidia {
            let mesa = if self.adapters().iter().any(|a| matches!(a, Mesa(_))) {
                "Mesa · "
            } else {
                ""
            };
            return format!("{kernel} · {mesa}{}", t("system.open-off"));
        }
        let drivers = self
            .adapters()
            .iter()
            .map(|a| match a {
                Mesa(_) => "Mesa",
                NvidiaOpen(_) => "NVIDIA Open",
                Legacy(_) => t("system.graphics-basic"),
                Virtual(_) => t("system.graphics-virtual"),
                Unknown(_) => t("system.graphics-default"),
            })
            .collect::<Vec<_>>()
            .join(" + ");
        format!("{kernel} · {drivers}")
    }
    fn feedback(&self) -> (&'static str, Option<String>, Ink) {
        let review = t("system.review");
        let standard = if self.kernel == 0 {
            t("system.recommended")
        } else {
            t("system.changed")
        };
        let warning = match self.adapters() {
            list if list.iter().any(|a| matches!(a, Legacy(_))) => t("system.legacy"),
            [Unknown(_)] => t("system.unknown-note"),
            _ if self.enabled() => {
                let note = tf("system.open-note", &[("kernel", KERNELS[self.kernel].0)]);
                return (standard, Some(note), Ink::Secondary);
            }
            _ if self.supports_open() => t("system.no-open"),
            _ => return (standard, None, Ink::Secondary),
        };
        (review, Some(warning.into()), Ink::Warning)
    }
}

pub fn view(look: &WindowStyle, s: &Setup, room: Room, compact: bool) -> Vec<Node> {
    let body = look.types.style(Type::Body, Weight::Regular);
    let small = look.types.style(Type::Small, Weight::Regular);
    let (intro, note, ink) = s.feedback();
    let hero = nk::Column::new(
        "system-hero",
        vec![
            nk::Image::new(
                "cpu",
                "nd-cpu",
                if compact { 48. } else { room.scale(58., 72.) },
            )
            .into(),
            nk::Label::new(
                "heading",
                t("system.title"),
                look.types.style(Type::Title1, Weight::Semibold),
            )
            .into(),
            nk::Label::new("hint", intro, body.clone())
                .ink(Ink::Secondary)
                .wrap()
                .into(),
        ],
    )
    .align(nk::Align::Center)
    .gap(Space::S2);
    let kernel = nk::ListRow::new("kernel-row", t("system.kernel"), body.clone())
        .subtitle(t(KERNELS[s.kernel].1), small.clone())
        .trailing(
            nk::DropDown::new(
                "kernel",
                t("system.kernel"),
                "kernel",
                KERNELS.iter().map(|k| k.0.into()).collect(),
                s.kernel,
            )
            .width(138.),
        );
    let first_open = s.adapters.iter().position(|a| matches!(a, NvidiaOpen(_)));
    let rows = s
        .adapters()
        .iter()
        .enumerate()
        .map(|(i, a)| {
            let (name, desc) = match a {
                Mesa(name) => (name.as_str(), t("system.mesa")),
                NvidiaOpen(name) => (name.as_str(), t("system.install-open")),
                Legacy(name) => (name.as_str(), t("system.basic")),
                Virtual(name) => (name.as_str(), t("system.virtual")),
                Unknown(name) if name.is_empty() => (t("system.unidentified"), t("system.unknown")),
                Unknown(name) => (name.as_str(), t("system.unknown")),
            };
            let row = nk::ListRow::new(format!("gpu/{i}"), name, body.clone())
                .leading(nk::Image::new(
                    format!("gpu/{i}/icon"),
                    "nd-video-display",
                    28.,
                ))
                .subtitle(desc, small.clone());
            if Some(i) == first_open {
                row.trailing(nk::Switch::new(
                    "nvidia",
                    t("system.install-open"),
                    "nvidia",
                    s.enabled(),
                ))
                .into()
            } else {
                row.into()
            }
        })
        .collect();
    let mut cards = vec![
        nk::Group::new("linux", kernel).into(),
        nk::Group::new("graphics", nk::Column::new("adapters", rows)).into(),
    ];
    if let Some(text) = note {
        let mut line = vec![];
        if ink == Ink::Warning {
            line.push(nk::Image::new("warning", "nd-dialog-warning", 18.).into());
        }
        line.push(
            nk::Label::new("driver-note", text, small.clone())
                .ink(if ink == Ink::Warning && !look.dark {
                    Ink::Primary
                } else {
                    ink
                })
                .wrap()
                .grow()
                .into(),
        );
        cards.push(
            nk::Row::new("driver-feedback", line)
                .gap(Space::S2)
                .align(nk::Align::Center)
                .margin_resolved(0., 12., 0., 12.)
                .into(),
        );
    }
    if let Some(i) = s.preview {
        cards.push(
            nk::ListRow::new("examples", "Preview computer", body.clone())
                .trailing(
                    nk::DropDown::new(
                        "preview-gpu",
                        "Preview computer",
                        "preview-gpu",
                        [
                            "Virtual",
                            "AMD",
                            "Intel + NVIDIA",
                            "NVIDIA (old)",
                            "Unknown",
                        ]
                        .iter()
                        .map(|s| s.to_string())
                        .collect(),
                        i,
                    )
                    .width(160.),
                )
                .into(),
        );
    }
    if let Some(cpu) = &s.platform.cpu {
        let description = match s.platform.ram_mib {
            Some(mib) => {
                let size = number(format!("{:.1}", mib as f64 / 1024.));
                format!("{cpu} · {}", tf("system.ram", &[("size", &size)]))
            }
            None => cpu.clone(),
        };
        cards.push(
            nk::Label::new("hardware", description, small.clone())
                .ink(Ink::Secondary)
                .wrap()
                .into(),
        );
    }
    for (id, show, msg) in [
        (
            "memory-low",
            s.platform.ram_mib.is_some_and(|m| m < 2800),
            t("system.low-memory"),
        ),
        (
            "secure-boot",
            s.platform.secure_boot == Some(true),
            t("system.secure-boot"),
        ),
    ] {
        if show {
            cards.push(
                nk::Label::new(id, msg, small.clone())
                    .ink(Ink::Warning)
                    .wrap()
                    .into(),
            );
        }
    }
    vec![
        hero.into(),
        nk::Column::new("settings", cards).gap(Space::S3).into(),
    ]
}
