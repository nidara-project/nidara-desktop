// SPDX-License-Identifier: GPL-3.0-or-later
//! Navigation and inventory state.
use super::{
    i18n::{self, LANGUAGES},
    location::Detection,
    region::*,
};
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
    /// Its key, the key of its name and its icon.
    pub fn info(self) -> (&'static str, &'static str, &'static str) {
        match self {
            Welcome => ("welcome", "step.welcome", "nd-hand"),
            Region => ("region", "step.region", "nd-globe"),
            Disk => ("disk", "step.disk", "nd-drive-harddisk"),
            Account => ("account", "step.account", "nd-avatar-default"),
            System => ("system", "step.system", "nd-cpu"),
            Summary => ("summary", "step.summary", "nd-clipboard-list"),
            Run => ("run", "step.run", "nd-rocket"),
        }
    }
    pub fn index(self) -> usize {
        STEPS.iter().position(|s| *s == self).unwrap()
    }
}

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
    pub room: super::room::Room,
    /// How often the map was asked to look at the chosen place.
    pub look: u64,
    pub online: bool,
    pub clock: super::clock::Clock,
    pub detection: Detection,
    pub keyboard: usize,
    manual_region: bool,
    manual_keyboard: bool,
    pub variant: usize,
    pub sample_text: String,
    minute: i64,
    pub storage: super::disk::Storage,
    pub verifying: bool,
    pub live: bool,
    pub job: Option<super::backend::Job>,
    pub system: super::system::Setup,
    pub account: super::account::Profile,
    pub installation: super::installation::Simulation,
    pub reduced: bool,
    pub logo: f64,
    logo_start: Option<Instant>,
}

impl Model {
    pub fn new(live: bool) -> Self {
        let mut m = Self {
            live,
            ..Self::default()
        };
        m.speak(i18n::index());
        if !live {
            m.storage.drives = super::disk::preview();
            m.system.preview(0);
        }
        m
    }
    #[cfg(test)]
    pub fn sample() -> Self {
        i18n::set(0);
        let mut m = Self::new(false);
        m.account = super::account::Profile::sample();
        m
    }
    pub fn busy(&self) -> bool {
        self.verifying || self.job.as_ref().is_some_and(super::backend::Job::running)
    }
    pub fn scanning(&self) -> bool {
        self.storage.scanning || self.verifying
    }

    pub fn inventory(&mut self, result: super::hardware::Scan, now: Instant) {
        if !self.live || !self.scanning() {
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
            let Ok(creds) = self.account.credentials(&plan, self.storage.passphrase()) else {
                self.enter(Account, now);
                return;
            };
            if let Ok(config) = plan.offline_config(&inventory.base, &inventory.drives[i].target) {
                let job = super::backend::launch(&plan, &config, creds, now);
                self.enter(Run, now);
                self.job = Some(job);
                return;
            }
            self.storage = Default::default();
            self.storage.notice = Some("scan.incompatible");
            self.step = Disk;
            self.review = Review::Overview;
            return;
        }
        self.system.platform = inventory.platform;
        self.system.detect(inventory.adapters);
        let notice = if changed {
            Some("scan.changed")
        } else if verifying {
            Some("scan.hardware")
        } else if inventory.drives.is_empty() {
            Some("scan.none")
        } else if inventory.drives.iter().all(|d| d.blocked.is_some()) {
            Some("scan.unavailable")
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

    /// The console map in use while the disk is unlocked, before the desktop's keyboard.
    /// The console map the passphrase is asked for with, and the characters it moves.
    pub fn startup_keys(&self) -> [&'static str; 2] {
        self.choice().map_or(["us", ""], |k| [k.console, k.away])
    }
    pub fn choice(&self) -> Option<nidara_installer::Keyboard> {
        nidara_installer::Keyboard::new(KEYBOARDS.get(self.keyboard)?.code, self.variant)
    }

    /// The reviewed snapshot is independent of the later verification scan.
    pub fn install_plan(&self, disk: &super::disk::Plan) -> Option<nidara_installer::InstallPlan> {
        use nidara_installer::{InstallPlan, Kernel};
        self.account.problem().is_none().then_some(())?;
        Some(InstallPlan {
            target: disk.drive.target.clone(),
            mode: disk.mode,
            encrypted: self.storage.encrypted,
            username: self.account.username.clone(),
            full_name: self.account.name.trim().into(),
            hostname: self.account.hostname.clone(),
            timezone: COUNTRIES.get(self.region)?.zones.get(self.zone)?.id,
            locale: LANGUAGES.get(self.language)?.locale,
            keyboard: self.choice()?,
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
            || (self.storage.ready(self.startup_keys()[1])
                && (step.index() <= Account.index() || self.account.problem().is_none()))
    }
    pub fn destructive(&self) -> bool {
        self.live || self.storage.plan().is_some_and(|p| p.erased)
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
        if !self.live {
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
        self.detection = Detection::Idle;
        self.account.visible = [false; 2];
        self.storage.visible = [false; 2];
        self.step = step;
        self.installation = Default::default();
        if step == Run && !self.live {
            self.installation.start(now);
        }
    }
    /// The language answers for the region, and the region for the keyboard, until the person does.
    fn speak(&mut self, language: usize) {
        self.language = language;
        i18n::set(language);
        if !self.manual_region {
            let (country, zone) = find(LANGUAGES[language].zone).unwrap();
            self.locate(country, zone);
        }
    }
    pub fn select_location(&mut self, country: usize, zone: usize) {
        self.manual_region = true;
        self.locate(country, zone);
    }
    fn locate(&mut self, country: usize, zone: usize) {
        self.look += 1;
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
            let minute = self.clock.now().as_second().div_euclid(60);
            return std::mem::replace(&mut self.minute, minute) != minute;
        }
        if let Some(job) = &mut self.job {
            return job.poll(now);
        }
        self.step == Step::Run && self.installation.tick(now)
    }
    pub fn act(&mut self, action: &str, value: Option<Value>, now: Instant) {
        if self.scanning() {
            return;
        }
        if let Some(job) = &self.job {
            use super::installation::End;
            match (action, job.status().end) {
                ("run-details", _) => self.installation.details = !self.installation.details,
                ("restart" | "shutdown", Some(End::Done)) => super::backend::power(action),
                // The disk has changed, so the choice starts again from a fresh inventory.
                ("try-again", Some(End::Failed(..))) => {
                    self.job = None;
                    self.enter(Disk, now);
                    self.storage.scanning = true;
                }
                _ => {}
            }
            return;
        }
        if self.live && self.step == Disk && action == "rescan" {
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
            ("clock" | "date", Some(Value::Text(text))) if self.step == Region => {
                let zone = COUNTRIES[self.region].zones[self.zone].id;
                self.clock.choose(&text, zone, now)
            }
            ("map-place", Some(value)) if self.step == Region => {
                let place = value.as_custom::<nk::MapPlace>();
                if let Some((country, zone)) = place.and_then(proposed) {
                    self.select_location(country, zone);
                }
            }
            ("detect", _) if self.step == Region && self.online => {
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
            ("language", Some(Value::Index(n))) if n < LANGUAGES.len() => self.speak(n),
            ("choose-region", Some(Value::Index(n))) if n < COUNTRIES.len() => {
                let (country, zone) = proposed_in(places().countries[n]);
                self.select_location(country, zone)
            }
            ("choose-zone", Some(Value::Index(n))) if n < COUNTRIES[self.region].zones.len() => {
                self.detection = Detection::Idle;
                self.select_location(self.region, n)
            }
            ("layout", Some(Value::Index(n))) if n < KEYBOARDS.len() => {
                self.keyboard = places().layouts[n];
                self.manual_keyboard = true;
                self.variant = 0;
            }
            ("variant", Some(Value::Index(n))) if n < KEYBOARDS[self.keyboard].len() => {
                self.variant = n;
                self.manual_keyboard = true;
            }
            ("try-keyboard", Some(Value::Text(s))) => self.sample_text = s,
            (
                key @ ("choose-disk" | "whole" | "alongside" | "encryption" | "phrase"
                | "phrase-confirm" | "phrase-reveal" | "phrase-repeat"),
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
