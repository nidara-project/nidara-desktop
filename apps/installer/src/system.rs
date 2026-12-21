// SPDX-License-Identifier: GPL-3.0-or-later
//! System choices from the live PCI inventory.
use super::room::Room;
use nk::{Ink, Node, Space, Type, Weight, WindowStyle, prelude::*};

pub const KERNELS: [(&str, &str); 3] = [
    ("Linux", "Recomendado para uso general"),
    ("Linux LTS", "Mantenimiento a largo plazo"),
    ("Linux Zen", "Prioriza la respuesta del escritorio"),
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
            4 => vec![Unknown("Sin identificar".into())],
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
            return format!("{kernel} · {mesa}NVIDIA Open desactivado");
        }
        let drivers = self
            .adapters()
            .iter()
            .map(|a| match a {
                Mesa(_) => "Mesa",
                NvidiaOpen(_) => "NVIDIA Open",
                Legacy(_) => "Gráficos básicos",
                Virtual(_) => "Gráficos virtuales",
                Unknown(_) => "Gráficos predeterminados",
            })
            .collect::<Vec<_>>()
            .join(" + ");
        format!("{kernel} · {drivers}")
    }
    fn feedback(&self) -> (&'static str, Option<String>, Ink) {
        let review = "Revisa la configuración gráfica antes de continuar.";
        let standard = if self.kernel == 0 {
            "Puedes continuar con los ajustes recomendados."
        } else {
            "Puedes revisar los ajustes antes de continuar."
        };
        let warning = match self.adapters() {
            list if list.iter().any(|a| matches!(a, Legacy(_))) => {
                "No se ha confirmado la compatibilidad con NVIDIA Open. La aceleración gráfica puede ser limitada."
            }
            [Unknown(_)] => {
                "Se usará la configuración gráfica predeterminada. Comprueba la pantalla al iniciar Nidara."
            }
            _ if self.enabled() => {
                let note = format!(
                    "Se instalará la versión de NVIDIA Open para {}.",
                    KERNELS[self.kernel].0
                );
                return (standard, Some(note), Ink::Secondary);
            }
            _ if self.supports_open() => {
                "Sin NVIDIA Open, algunas funciones gráficas podrían no estar disponibles."
            }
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
                "Configura tu sistema",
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
    let kernel = nk::ListRow::new("kernel-row", "Núcleo del sistema", body.clone())
        .subtitle(KERNELS[s.kernel].1, small.clone())
        .trailing(
            nk::DropDown::new(
                "kernel",
                "Núcleo del sistema",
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
                Mesa(name) => (name.as_str(), "Controlador Mesa · Automático"),
                NvidiaOpen(name) => (name.as_str(), "Instalar NVIDIA Open"),
                Legacy(name) => (name.as_str(), "Controlador básico"),
                Virtual(name) => (name.as_str(), "Adaptador virtual · Automático"),
                Unknown(name) => (name.as_str(), "No se ha reconocido el adaptador gráfico"),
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
                    "Instalar NVIDIA Open",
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
            nk::ListRow::new("examples", "Equipo de prueba", body.clone())
                .trailing(
                    nk::DropDown::new(
                        "preview-gpu",
                        "Equipo de prueba",
                        "preview-gpu",
                        [
                            "Virtual",
                            "AMD",
                            "Intel + NVIDIA",
                            "NVIDIA antigua",
                            "Sin identificar",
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
            Some(mib) => format!("{cpu} · {:.1} GiB de RAM", mib as f64 / 1024.),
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
            "La memoria disponible es inferior a la recomendada para instalar Nidara.",
        ),
        (
            "secure-boot",
            s.platform.secure_boot == Some(true),
            "Secure Boot está activo. Puede impedir el arranque de Nidara.",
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
