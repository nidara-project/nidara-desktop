// SPDX-License-Identifier: GPL-3.0-or-later
//! Design fixture only. No devices, credentials, subprocesses or persistent state.
use nk::{Value, assemblies::SidebarLayout};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Step {
    #[default]
    Welcome,
    Region,
    Disk,
    Account,
    System,
    Summary,
    Run,
}
use Step::*;
pub const STEPS: [Step; 7] = [Welcome, Region, Disk, Account, System, Summary, Run];
impl Step {
    pub fn info(self) -> (&'static str, &'static str, &'static str) {
        match self {
            Welcome => ("welcome", "Bienvenida", "nd-hand"),
            Region => ("region", "Región", "nd-globe"),
            Disk => ("disk", "Disco", "nd-drive-harddisk"),
            Account => ("account", "Cuenta", "nd-avatar-default"),
            System => ("system", "Sistema", "nd-cpu"),
            Summary => ("summary", "Resumen", "nd-clipboard-list"),
            Run => ("run", "Instalación", "nd-rocket"),
        }
    }
    pub fn index(self) -> usize {
        STEPS.iter().position(|s| *s == self).unwrap()
    }
}

pub const LANGUAGES: [&str; 12] = [
    "Español",
    "English",
    "Deutsch",
    "Français",
    "Italiano",
    "Nederlands",
    "Polski",
    "Português (Brasil)",
    "Português (Portugal)",
    "Русский",
    "中文（简体）",
    "日本語",
];
pub const REGIONS: [(&str, &str, &str); 5] = [
    ("España", "Europa / Madrid", "Español"),
    ("México", "América / Ciudad de México", "Latinoamericano"),
    ("Argentina", "América / Buenos Aires", "Latinoamericano"),
    ("Estados Unidos", "América / Nueva York", "Inglés (EE. UU.)"),
    ("Francia", "Europa / París", "Francés"),
];
pub const DISKS: [(&str, &str); 2] = [("Nidara SSD", "512 GB"), ("Atlas NVMe", "1 TB")];
pub const KERNELS: [(&str, &str); 3] = [
    ("Linux", "Versión estable de Arch Linux"),
    ("Linux LTS", "Mantenimiento a largo plazo"),
    (
        "Linux Zen",
        "Optimizado para una respuesta rápida del escritorio",
    ),
];
pub const PHASES: [&str; 5] = [
    "Verificar el medio",
    "Preparar el disco",
    "Instalar la base",
    "Instalar el escritorio",
    "Configurar el sistema",
];
pub const DURATION: Duration = Duration::from_secs(12);

#[derive(Default)]
pub struct Model {
    pub step: Step,
    pub language: usize,
    pub region: usize,
    pub disk: usize,
    pub encrypted: bool,
    pub kernel: usize,
    pub name: String,
    pub username: String,
    pub hostname: String,
    pub progress: u8,
    started: Option<Instant>,
    pub logo: f64,
    logo_start: Option<Instant>,
}

impl Model {
    pub fn sample() -> Self {
        Self {
            name: "Laura García".into(),
            username: "laura".into(),
            hostname: "nidara".into(),
            ..Self::default()
        }
    }
    // Start once the first frame is configured, not while fonts and the portal load.
    pub fn tick_logo(&mut self, now: Instant, slow: Duration, reduced: bool) -> bool {
        if self.logo >= 1. {
            return false;
        }
        // Give the mark three slow beats without delaying the controls or the page transition.
        let duration = slow * 3;
        let start = *self.logo_start.get_or_insert(now);
        let elapsed = now.saturating_duration_since(start);
        let next = if reduced || elapsed >= duration || self.step != Welcome {
            1.
        } else {
            elapsed.as_secs_f64() / duration.as_secs_f64()
        };
        let changed = next != self.logo;
        self.logo = next;
        changed
    }
    fn go(&mut self, step: Step, now: Instant) {
        self.step = step;
        self.started = (step == Run).then_some(now);
        self.progress = 0;
    }
    pub fn tick(&mut self, now: Instant) -> bool {
        let Some(start) = self.started else {
            return false;
        };
        let next = (now.duration_since(start).min(DURATION).as_millis() * 100
            / DURATION.as_millis()) as u8;
        if next == 100 {
            self.started = None
        }
        let changed = self.progress != next;
        self.progress = next;
        changed
    }
    pub fn act(&mut self, action: &str, value: Option<Value>, now: Instant) {
        let i = self.step.index();
        match (action, value) {
            ("next" | SidebarLayout::FORWARD, _) if i + 1 < STEPS.len() => {
                self.go(STEPS[i + 1], now)
            }
            ("back" | SidebarLayout::BACK, _) if i > 0 => self.go(STEPS[i - 1], now),
            ("repeat", _) if self.step == Run => self.go(Run, now),
            ("language", Some(Value::Index(n))) if n < LANGUAGES.len() => self.language = n,
            ("choose-region", Some(Value::Index(n))) if n < REGIONS.len() => self.region = n,
            ("choose-disk", Some(Value::Index(n))) if n < DISKS.len() => self.disk = n,
            ("encryption", _) => self.encrypted = !self.encrypted,
            ("kernel", Some(Value::Index(n))) if n < KERNELS.len() => self.kernel = n,
            ("name", Some(Value::Text(s))) => self.name = s,
            ("username", Some(Value::Text(s))) => self.username = s,
            ("hostname", Some(Value::Text(s))) => self.hostname = s,
            (key, _) => {
                if let Some(step) = STEPS.iter().find(|s| s.info().0 == key)
                    && self.step != *step
                {
                    self.go(*step, now)
                }
            }
        }
    }
}
