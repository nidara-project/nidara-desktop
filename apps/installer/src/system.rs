// SPDX-License-Identifier: GPL-3.0-or-later
//! Preview hardware only. No PCI probes or package selection.
use nk::{Ink, Node, Space, Type, Weight, WindowStyle, prelude::*};

pub const KERNELS: [(&str, &str); 3] = [
    ("Linux", "Recomendado para uso general"),
    ("Linux LTS", "Mantenimiento a largo plazo"),
    ("Linux Zen", "Prioriza la respuesta del escritorio"),
];

enum Adapter {
    Mesa(&'static str),
    NvidiaOpen(&'static str),
    Legacy(&'static str),
    Unknown,
}
use Adapter::*;

const MACHINES: [(&str, &[Adapter]); 6] = [
    ("AMD", &[Mesa("AMD Radeon RX 7800 XT")]),
    ("Intel", &[Mesa("Intel Arc A750")]),
    ("NVIDIA", &[NvidiaOpen("NVIDIA GeForce RTX 4070")]),
    (
        "Intel + NVIDIA",
        &[
            Mesa("Intel Iris Xe Graphics"),
            NvidiaOpen("NVIDIA GeForce RTX 4060 Laptop GPU"),
        ],
    ),
    ("NVIDIA antigua", &[Legacy("NVIDIA GeForce GTX 1060")]),
    ("Sin identificar", &[Unknown]),
];

#[derive(Default)]
pub struct Setup {
    pub kernel: usize,
    machine: usize,
    opted_out: [bool; MACHINES.len()],
}

impl Setup {
    fn adapters(&self) -> &'static [Adapter] {
        MACHINES[self.machine].1
    }
    fn supports_open(&self) -> bool {
        self.adapters().iter().any(|a| matches!(a, NvidiaOpen(_)))
    }
    pub fn enabled(&self) -> bool {
        self.supports_open() && !self.opted_out[self.machine]
    }
    pub fn act(&mut self, key: &str, value: Option<nk::Value>) {
        match (key, value) {
            ("kernel", Some(nk::Value::Index(i))) if i < KERNELS.len() => self.kernel = i,
            ("machine", Some(nk::Value::Index(i))) if i < MACHINES.len() => self.machine = i,
            ("nvidia", Some(nk::Value::Bool(on))) if self.supports_open() => {
                self.opted_out[self.machine] = !on
            }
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
                Unknown => "Gráficos predeterminados",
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
            [Legacy(_)] => {
                "Esta tarjeta no admite NVIDIA Open. La aceleración gráfica puede ser limitada."
            }
            [Unknown] => {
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

pub fn view(look: &WindowStyle, s: &Setup, compact: bool) -> Vec<Node> {
    let body = look.types.style(Type::Body, Weight::Regular);
    let small = look.types.style(Type::Small, Weight::Regular);
    let (intro, note, ink) = s.feedback();
    let hero = nk::Column::new(
        "system-hero",
        vec![
            nk::Image::new("cpu", "nd-cpu", if compact { 48. } else { 58. }).into(),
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
    let rows = s
        .adapters()
        .iter()
        .enumerate()
        .map(|(i, a)| {
            let (name, desc) = match a {
                Mesa(name) => (*name, "Controlador Mesa · Automático"),
                NvidiaOpen(name) => (*name, "Instalar NVIDIA Open"),
                Legacy(name) => (*name, "Controlador básico"),
                Unknown => (
                    "Gráficos sin identificar",
                    "No se ha reconocido el adaptador gráfico",
                ),
            };
            let row = nk::ListRow::new(format!("gpu/{i}"), name, body.clone())
                .leading(nk::Image::new(
                    format!("gpu/{i}/icon"),
                    "nd-video-display",
                    28.,
                ))
                .subtitle(desc, small.clone());
            if matches!(a, NvidiaOpen(_)) {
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
    let picker = nk::Row::new(
        "simulation",
        vec![
            nk::Label::new("machine-label", "Equipo simulado", small)
                .ink(Ink::Secondary)
                .into(),
            nk::DropDown::new(
                "machine",
                "Equipo simulado",
                "machine",
                MACHINES.iter().map(|m| m.0.into()).collect(),
                s.machine,
            )
            .width(164.)
            .into(),
        ],
    )
    .gap(Space::S2)
    .align(nk::Align::Center)
    .justify(nk::Justify::Center);
    vec![
        hero.into(),
        nk::Column::new("settings", cards).gap(Space::S3).into(),
        picker.into(),
    ]
}
