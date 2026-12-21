// SPDX-License-Identifier: GPL-3.0-or-later
//! Timed design fixture. No device, package, reboot or shutdown operations.
use super::{model::Model, room::Room, welcome};
use nk::{Align, Ink, Justify, Node, Padding, Space, Type, Value, Weight, WindowStyle, prelude::*};
use std::time::{Duration, Instant};

pub const DURATION: Duration = Duration::from_secs(32);
const SCENARIOS: [&str; 3] = ["Instalación normal", "Falta de espacio", "USB dañado"];
// Synthetic milestones only. Real timings must come from installer events.
const PHASES: [(u64, &str, &str, usize); 5] = [
    (
        0,
        "Verificar el medio",
        "Comprobando los archivos de instalación…",
        0,
    ),
    (2560, "Preparar el disco", "Preparando el disco…", 0),
    (
        5120,
        "Instalar el sistema base",
        "Instalando el sistema base…",
        684,
    ),
    (
        17920,
        "Instalar el escritorio",
        "Instalando el escritorio de Nidara…",
        248,
    ),
    (28480, "Configurar el equipo", "Configurando tu equipo…", 0),
];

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
            Self::Success => (
                "Reinicia el equipo para comenzar a utilizar Nidara.",
                "Retira el USB cuando el equipo se apague o comience a reiniciarse.",
            ),
            Self::Space => (
                "No hay espacio suficiente para instalar el escritorio.",
                "La preparación del disco ya había comenzado. Revisa el espacio de la partición de destino.",
            ),
            Self::Usb => (
                "No se han podido verificar los archivos del USB.",
                "El disco de destino permanece intacto. Comprueba la imagen y vuelve a crear el USB.",
            ),
        }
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
    fn count(&self) -> String {
        let i = self.phase();
        let total = PHASES[i].3;
        if total == 0 {
            return format!("Fase {} de {}", i + 1, PHASES.len());
        }
        let (start, end) = bounds(i);
        let n = 1 + self.spent(i).as_millis() * total as u128 / (end - start).as_millis();
        format!("{n} de {total} paquetes")
    }
    fn state(&self, i: usize) -> &'static str {
        if i > self.phase() {
            "Pendiente"
        } else if i < self.phase() || self.elapsed == DURATION {
            "Completado"
        } else if self.running() {
            "En curso"
        } else {
            "Error"
        }
    }
    pub fn report(&self) -> String {
        use std::fmt::Write;
        let mut text = format!(
            "Nidara · Simulación sin conexión · {} ms\n",
            self.elapsed.as_millis()
        );
        for (i, (_, label, _, _)) in PHASES.iter().enumerate() {
            let _ = writeln!(
                text,
                "{label} · {} · {} ms",
                self.state(i),
                self.spent(i).as_millis()
            );
        }
        if self.running() {
            text.push_str(&self.count());
        } else if self.outcome != Outcome::Success {
            text.push_str(self.outcome.message().0);
        }
        text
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
                    "Reinicio simulado. El equipo seguirá encendido."
                } else {
                    "Apagado simulado. El equipo seguirá encendido."
                })
            }
            _ => {}
        }
    }
}

struct Screen<'a> {
    look: &'a WindowStyle,
    sim: &'a Simulation,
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
        let s = self.sim;
        let bar = nk::ProgressBar {
            value: s.elapsed.as_secs_f64() / DURATION.as_secs_f64(),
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
                    format!("Tiempo · {}", clock(s.elapsed)),
                    Type::Small,
                )
                .ink(Ink::Secondary)
                .into(),
                self.label("percent", format!("{} %", s.percent()), Type::Small)
                    .into(),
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
        let s = self.sim;
        let rows = PHASES
            .iter()
            .enumerate()
            .map(|(i, (_, title, _, _))| {
                let state = s.state(i);
                let ink = match state {
                    "Error" => Ink::Danger,
                    "En curso" => Ink::Primary,
                    _ => Ink::Secondary,
                };
                let duration = if i > s.phase() {
                    "—".to_string()
                } else {
                    format!("{:.2} s", s.spent(i).as_secs_f64()).replace('.', ",")
                };
                nk::Row::new(
                    format!("phase/{i}"),
                    vec![
                        self.label(&format!("title/{i}"), *title, Type::Body)
                            .grow()
                            .into(),
                        self.label(&format!("state/{i}"), state, Type::Small)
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
        let status = if s.running() {
            format!("{} {}", PHASES[s.phase()].2, s.count())
        } else if s.outcome == Outcome::Success {
            "Simulación completada".into()
        } else {
            s.outcome.message().0.into()
        };
        vec![
            self.label("title", "Detalles de la instalación", Type::Title1)
                .into(),
            self.label(
                "device",
                format!(
                    "{} · {} · Tiempo total {}",
                    drive.name,
                    drive.target.path,
                    clock(s.elapsed)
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
                    self.button("copy-report", "Copiar registro").into(),
                    self.button("run-details", "Cerrar")
                        .appearance(nk::ButtonAppearance::Default)
                        .into(),
                ],
            )
            .gap(Space::S2)
            .into(),
        ]
    }
    fn content(&self, m: &Model, mark: &nk_icons::Icon) -> Vec<Node> {
        let s = self.sim;
        if s.details {
            return self.details(m);
        }
        let running = s.running();
        let success = !running && s.outcome == Outcome::Success;
        let title = if running {
            "Instalando Nidara"
        } else if success {
            "Nidara está listo"
        } else {
            "No se pudo completar la instalación"
        };
        let phase = if running {
            PHASES[s.phase()].2
        } else {
            s.outcome.message().0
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
            let badge = nk::DrawingArea::painted("badge", "Completado", (36., 36.), |canvas, f| {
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
            self.label("phase", phase, Type::Body)
                .ink(Ink::Secondary)
                .wrap()
                .into(),
        ];
        if running {
            nodes.push(self.progress());
        } else {
            nodes.push(
                nk::Label::new("advice", s.outcome.message().1, {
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
                format!("Tiempo total · {}", clock(s.elapsed))
            } else {
                format!(
                    "{} · {} · {} %",
                    PHASES[s.phase()].1,
                    clock(s.elapsed),
                    s.percent()
                )
            };
            nodes.push(self.label("elapsed", timing, Type::Body).into());
            let (left, right) = if success {
                (
                    self.button("shutdown", "Apagar"),
                    self.button("restart", "Reiniciar ahora"),
                )
            } else {
                (
                    self.button("copy-report", "Copiar registro"),
                    self.button("repeat", "Simular de nuevo sin errores"),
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
            "Mostrar detalles"
        } else {
            "Ver detalles del error"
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
    if let Some(job) = &m.job {
        let title = match job.result {
            Some(true) => "Nidara está instalado",
            Some(false) => "No se pudo completar la instalación",
            None => "Instalando Nidara",
        };
        let message = match job.result {
            Some(true) => {
                "Apaga la máquina virtual y arranca desde el disco sin la ISO.".to_owned()
            }
            Some(false) => format!(
                "Error en «{}». Revisa la máquina virtual antes de volver a intentarlo.",
                job.phase
            ),
            None => format!("{}…", job.phase),
        };
        let mut nodes = vec![
            welcome::logo(look, mark, 92., 1.).into(),
            nk::Label::new("title", title, look.types.style(Type::Title1, Weight::Bold)).into(),
            nk::Label::new(
                "phase",
                message,
                look.types.style(Type::Body, Weight::Regular),
            )
            .wrap()
            .into(),
            nk::Label::new(
                "elapsed",
                format!("Tiempo transcurrido · {}", clock(job.elapsed)),
                look.types.style(Type::Small, Weight::Medium),
            )
            .into(),
        ];
        if job.result.is_none() {
            nodes.push(nk::Spinner::new("working", 24.).into());
        }
        nodes.push(
            nk::Button::new(
                "copy-report",
                "Copiar registro",
                "copy-report",
                look.types.style(Type::Body, Weight::Regular),
            )
            .into(),
        );
        if let Some(note) = m.installation.notice {
            nodes.push(
                nk::Label::new(
                    "notice",
                    note,
                    look.types.style(Type::Small, Weight::Regular),
                )
                .into(),
            );
        }
        return nk::Column::new("live-install", nodes)
            .align(Align::Center)
            .justify(Justify::Center)
            .gap(Space::S4)
            .grow()
            .into();
    }
    let sim = &m.installation;
    let ui = Screen {
        look,
        sim,
        room: m.room,
    };
    let visible = if sim.details {
        "log"
    } else if sim.running() {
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
            ui.button("summary", "Volver al resumen").into(),
            ui.label("preview-label", "Ejemplo", Type::Small)
                .ink(Ink::Secondary)
                .into(),
            nk::DropDown::new(
                "simulation",
                "Escenario simulado",
                "simulation",
                SCENARIOS.iter().map(|v| v.to_string()).collect(),
                sim.outcome as usize,
            )
            .width(188.)
            .into(),
            ui.button("repeat-preview", "Repetir ejemplo").into(),
        ],
    )
    .align(Align::Center)
    .gap(Space::S3);
    nk::Column::new(
        "installation",
        vec![
            nk::PageDeck::new("run-states", visible, pages)
                .grow()
                .into(),
            ui.label(
                "notice",
                sim.notice.unwrap_or("Simulación · No se modifica el disco"),
                Type::Small,
            )
            .ink(Ink::Secondary)
            .into(),
            controls.into(),
        ],
    )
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
                s.state(phase),
                if index == 0 { "Completado" } else { "Error" }
            );
            assert!(s.report().contains(&format!("{end_ms} ms")));
            if index != 0 {
                assert_eq!(s.state(phase + 1), "Pendiente");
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
            assert_eq!(s.state(i - 1), "Completado");
        }
        assert_eq!(clock(Duration::from_secs(3599)), "59:59");
        assert_eq!(clock(Duration::from_secs(3662)), "1:01:02");
    }
}
