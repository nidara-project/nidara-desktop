// SPDX-License-Identifier: GPL-3.0-or-later
//! Navigation and inventory state. The final progress screen is still simulated.
use super::{atlas::Level, location::Detection, region::*};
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
#[derive(Default, Debug, Clone, Copy, PartialEq, Eq)]
pub enum Review {
    #[default]
    Overview,
    Details,
    Editing,
    Confirm,
}

#[derive(Default)]
pub struct Model {
    pub step: Step,
    pub review: Review,
    pub language: usize,
    pub region: usize,
    pub zone: usize,
    pub compact: bool,
    pub zoom: Vec<Level>,
    pub online: bool,
    pub detection: Detection,
    pub keyboard: usize,
    manual_keyboard: bool,
    pub variant: usize,
    pub sample_text: String,
    minute: i64,
    pub storage: super::disk::Storage,
    pub verifying: bool,
    pub qemu: bool,
    pub job: Option<super::backend::Job>,
    pub system: super::system::Setup,
    pub account: super::account::Profile,
    pub installation: super::installation::Simulation,
    pub reduced: bool,
    pub logo: f64,
    logo_start: Option<Instant>,
}

impl Model {
    pub fn new(qemu: bool) -> Self {
        let mut m = Self {
            qemu,
            region: find("Europe/Madrid").unwrap().0,
            ..Self::default()
        };
        if !qemu {
            m.storage.drives = super::disk::samples();
            m.system.preview(0);
        }
        m
    }
    #[cfg(test)]
    pub fn sample() -> Self {
        let mut m = Self::new(false);
        m.account = super::account::Profile::sample();
        m
    }
    pub fn busy(&self) -> bool {
        self.verifying || self.job.as_ref().is_some_and(|job| job.result.is_none())
    }
    pub fn scanning(&self) -> bool {
        self.storage.scanning || self.verifying
    }

    pub fn inventory(&mut self, result: super::hardware::Scan, now: Instant) {
        if !self.qemu || !self.scanning() {
            return;
        }
        let verifying = std::mem::take(&mut self.verifying);
        self.storage.scanning = false;
        let inventory = match result {
            Ok(data) => data,
            Err(reason) => {
                self.storage = Default::default();
                self.storage.notice = Some(reason);
                self.step = Disk;
                self.review = Review::Overview;
                return;
            }
        };
        let selected = self.storage.drive().map(|d| &d.target);
        let fresh = inventory
            .drives
            .iter()
            .position(|d| d.blocked.is_none() && Some(&d.target) == selected);
        let changed = selected.is_some() && fresh.is_none();
        let graphics_changed = self.system.adapters != inventory.adapters;
        if verifying
            && !graphics_changed
            && let Some(i) = fresh
            && let Some(plan) = self.storage.plan().and_then(|d| self.install_plan(&d))
        {
            let Ok(creds) = self.account.credentials(&plan) else {
                self.enter(Account, now);
                return;
            };
            if super::backend::matches_disk(&plan.target)
                && let Ok(config) =
                    plan.offline_config(&inventory.base, &inventory.drives[i].target)
            {
                self.job = Some(super::backend::launch(&plan, &config, creds, now));
                self.enter(Run, now);
                return;
            }
            self.storage = Default::default();
            self.storage.notice =
                Some("La configuración no es compatible con el perfil offline de la ISO.");
            self.step = Disk;
            self.review = Review::Overview;
            return;
        }
        self.system.platform = inventory.platform;
        self.system.detect(inventory.adapters);
        let notice = if changed {
            Some("La unidad ha cambiado o ya no está disponible. Selecciona de nuevo el destino.")
        } else if verifying {
            Some("Ha cambiado el hardware. Revisa el disco y las opciones de sistema.")
        } else if inventory.drives.is_empty() {
            Some("No se han encontrado discos de destino. El medio de arranque está excluido.")
        } else if inventory.drives.iter().all(|d| d.blocked.is_some()) {
            Some("No hay destinos disponibles. Conecta un disco vacío y vuelve a detectar.")
        } else {
            None
        };
        if changed || verifying {
            self.storage = Default::default();
            self.review = Review::Overview;
        } else {
            self.storage.selected = fresh;
        }
        self.storage.notice = notice;
        self.storage.drives = inventory.drives;
        self.step = Disk;
    }

    /// The reviewed snapshot is independent of the later verification scan.
    pub fn install_plan(&self, disk: &super::disk::Plan) -> Option<nidara_installer::InstallPlan> {
        use nidara_installer::{InstallPlan, Kernel, Keyboard};
        self.account.problem().is_none().then_some(())?;
        let locales = [
            "es_ES", "en_US", "de_DE", "fr_FR", "it_IT", "nl_NL", "pl_PL", "pt_BR", "pt_PT",
            "ru_RU", "zh_CN", "ja_JP",
        ];
        Some(InstallPlan {
            target: disk.drive.target.clone(),
            mode: disk.mode,
            filesystem: self.storage.root_fs(),
            encrypted: self.storage.encrypted,
            username: self.account.username.clone(),
            full_name: self.account.name.trim().into(),
            hostname: self.account.hostname.clone(),
            timezone: COUNTRIES.get(self.region)?.zones.get(self.zone)?.id,
            locale: locales.get(self.language)?,
            keyboard: Keyboard::new(KEYBOARDS.get(self.keyboard)?.0, self.variant)?,
            kernel: *[Kernel::Linux, Kernel::Lts, Kernel::Zen].get(self.system.kernel)?,
            nvidia: self.system.enabled(),
        })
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
    pub fn available(&self, step: Step) -> bool {
        step.index() <= Disk.index()
            || (self.storage.ready()
                && (step.index() <= Account.index() || self.account.problem().is_none()))
    }
    pub fn destructive(&self) -> bool {
        self.qemu || self.storage.plan().is_some_and(|p| p.erased)
    }
    pub fn forward(&self) -> Option<Step> {
        if self.review == Review::Editing {
            Some(Summary)
        } else {
            STEPS.get(self.step.index() + 1).copied()
        }
    }
    fn go(&mut self, step: Step, now: Instant) {
        if step == Run && self.step != Run && self.destructive() && self.review != Review::Confirm {
            if self.step == Summary {
                self.review = Review::Confirm;
            } else {
                self.go(Summary, now);
            }
            return;
        }
        if !self.available(step) {
            return;
        }
        if self.step == Account
            && step != Account
            && !self.account.leave(step.index() > Account.index())
        {
            return;
        }
        if !self.qemu {
            self.enter(step, now);
            return;
        }
        if step == Run {
            if self.step != Summary {
                self.enter(Summary, now);
            } else {
                self.verifying = true;
            }
            return;
        }
        if step == Disk {
            self.storage.scanning = true;
        }
        self.enter(step, now);
    }
    fn enter(&mut self, step: Step, now: Instant) {
        self.review = Review::Overview;
        self.zoom.clear();
        self.detection = Detection::Idle;
        self.account.visible = [false; 2];
        self.step = step;
        self.installation = Default::default();
        if step == Run && !self.qemu {
            self.installation.start(now);
        }
    }
    pub fn select_location(&mut self, country: usize, zone: usize) {
        self.zoom.clear();
        self.detection = Detection::Idle;
        self.region = country;
        self.zone = zone;
        if !self.manual_keyboard {
            let layout = suggested(COUNTRIES[country].code);
            if self.keyboard != layout {
                self.keyboard = layout;
                self.variant = 0;
            }
        }
    }
    pub fn tick(&mut self, now: Instant) -> bool {
        if self.step == Step::Region {
            let minute = jiff::Timestamp::now().as_second().div_euclid(60);
            return std::mem::replace(&mut self.minute, minute) != minute;
        }
        if let Some(job) = &mut self.job {
            return job.poll(now);
        }
        self.step == Step::Run && self.installation.tick(now)
    }
    pub fn act(&mut self, action: &str, value: Option<Value>, now: Instant) {
        if self.job.is_some() || self.scanning() {
            return;
        }
        if self.qemu && self.step == Disk && action == "rescan" {
            self.storage.scanning = true;
            return;
        }
        let i = self.step.index();
        if self.review == Review::Details
            && matches!(
                action,
                "back" | "next" | "run" | SidebarLayout::BACK | SidebarLayout::FORWARD
            )
        {
            self.review = Review::Overview;
            return;
        }
        if self.review == Review::Confirm {
            match action {
                "confirm-erase" => self.go(Run, now),
                "cancel-erase" | "back" | SidebarLayout::BACK => self.review = Review::Overview,
                _ => {}
            }
            return;
        }
        match (action, value) {
            ("details", _) if self.step == Summary => {
                self.review = if self.review == Review::Details {
                    Review::Overview
                } else {
                    Review::Details
                };
            }
            ("edit", Some(Value::Index(n))) if self.step == Summary => {
                if let Some(&step @ (Region | Disk | Account | System)) = STEPS.get(n) {
                    self.go(step, now);
                    self.review = Review::Editing;
                }
            }
            ("open-map", _) if self.step == Region && self.zoom.is_empty() => {
                self.detection = Detection::Idle;
                self.zoom.push(Level::world());
            }
            ("close-map", _) => self.zoom.clear(),
            ("zone-list", Some(Value::Index(n))) if n > 0 => {
                if let Some(level) = self.zoom.last()
                    && let Some(&(i, z)) = level.places().get(n - 1)
                {
                    self.select_location(i, z);
                }
            }
            (SidebarLayout::FORWARD, _) if !self.zoom.is_empty() => {}
            ("back" | SidebarLayout::BACK, _) if !self.zoom.is_empty() => {
                self.zoom.pop();
            }
            (key, _) if key.starts_with("pin/") => {
                if let Some(pin) = key[4..]
                    .parse::<usize>()
                    .ok()
                    .and_then(|i| self.zoom.last()?.pins.get(i))
                {
                    if let &[(country, zone)] = pin.places.as_slice() {
                        self.select_location(country, zone);
                    } else {
                        self.zoom.push(Level::expand(&pin.places));
                    }
                }
            }
            ("detect", _) if self.step == Region && self.online && self.zoom.is_empty() => {
                self.detection = Detection::Waiting
            }
            ("dismiss", _) => self.detection = Detection::Idle,
            ("accept", _) => {
                if let Detection::Suggest((i, n)) = self.detection {
                    self.select_location(i, n);
                }
            }

            ("next" | SidebarLayout::FORWARD, _) if i + 1 < STEPS.len() => {
                self.go(self.forward().unwrap(), now)
            }
            ("back" | SidebarLayout::BACK, _) if i > 0 => self.go(STEPS[i - 1], now),
            (
                key @ ("repeat" | "repeat-preview" | "simulation" | "run-details" | "shutdown"
                | "restart"),
                v,
            ) if self.step == Run => self.installation.act(key, v, now),
            ("language", Some(Value::Index(n))) if n < LANGUAGES.len() => self.language = n,
            ("choose-region", Some(Value::Index(n))) if n < COUNTRIES.len() => {
                self.select_location(n, 0)
            }
            ("choose-zone", Some(Value::Index(n))) if n < COUNTRIES[self.region].zones.len() => {
                self.detection = Detection::Idle;
                self.zone = n
            }
            ("layout", Some(Value::Index(n))) if n < KEYBOARDS.len() => {
                self.keyboard = n;
                self.manual_keyboard = true;
                self.variant = 0;
            }
            ("variant", Some(Value::Index(n))) if n < variants(self.keyboard).len() => {
                self.variant = n;
                self.manual_keyboard = true;
            }
            ("try-keyboard", Some(Value::Text(s))) => self.sample_text = s,
            (key, _) if key.starts_with("map/") => {
                if let Some((country, zone)) = find(&key[4..]) {
                    self.select_location(country, zone);
                }
            }
            (
                key @ ("choose-disk" | "whole" | "alongside" | "manual" | "root" | "filesystem"
                | "encryption"),
                v,
            ) if self.step == Disk => self.storage.act(key, v),
            (key @ ("kernel" | "nvidia" | "preview-gpu"), v) if self.step == System => {
                self.system.act(key, v)
            }
            (key, value) => {
                if self.step == Account && self.account.act(key, value) {
                    return;
                }
                if let Some(step) = STEPS.iter().find(|s| s.info().0 == key)
                    && self.step != *step
                {
                    self.go(*step, now)
                }
            }
        }
    }
}
