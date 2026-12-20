// SPDX-License-Identifier: GPL-3.0-or-later
//! Independent, simulated Rust front end. The ISO still ships the GJS installer.
mod account;
mod atlas;
mod disk;
mod installation;
mod location;
mod model;
mod pages;
mod region;
mod summary;
mod system;
mod welcome;

use model::{Model, Step};
use nk::{Glyphs, SidebarLabels, Window, WindowStyle};
use nk_platform::{exports::Exports, portal::Portal};
use nk_text::{FontSet, ParleyBackend};
use nk_wayland::{
    Application, Event, Frame, Material, Options, Painted, Result, Surface, WindowBackground,
};
use std::{sync::Arc, time::Instant};

const TITLE: &str = "Instalar Nidara · Simulación";
struct Preview {
    host: Window,
    exports: Exports,
    portal: Portal,
    model: Model,
    location: location::Location,
    mark: nk_icons::Icon,
    reduced: bool,
    configured: bool,
}
impl Preview {
    fn rebuild(&mut self) {
        self.host
            .set_navigation_visible(!matches!(self.model.step, Step::Welcome | Step::Run));
        self.host
            .show(pages::view(self.host.look(), &self.model, &self.mark));
    }
    fn update(
        &mut self,
        surface: &mut Surface,
        actions: Vec<nk::Activated>,
        refresh: bool,
    ) -> Result<()> {
        let old = self.model.step;
        let review = self.model.review;
        let depth = self.model.zoom.len();
        let now = Instant::now();
        let compact = surface.size().1 < 660;
        let rebuild = refresh || !actions.is_empty() || compact != self.model.compact;
        self.model.compact = compact;
        self.model.reduced = self.reduced;
        for action in actions {
            if self.model.step == Step::Run && action.action == "copy-report" {
                let report = self.model.installation.report();
                self.model.installation.notice = Some(if surface.try_copy(report).is_ok() {
                    "Registro copiado"
                } else {
                    "No se pudo copiar el registro"
                });
            } else {
                self.model.act(&action.action, action.value, now);
            }
        }
        let logo = self.configured
            && self
                .model
                .tick_logo(now, self.host.look().tokens.motion.slow, self.reduced);
        if self.location.update(&mut self.model, now) || self.model.tick(now) || rebuild || logo {
            self.rebuild();
        }
        if review != self.model.review || old != self.model.step || depth != self.model.zoom.len() {
            self.host.to_top();
        }
        self.host.commit(surface, |host| {
            pages::view(host.look(), &self.model, &self.mark)
        })
    }
}
impl Application for Preview {
    fn window_controls(&self) -> bool {
        true
    }
    fn poll_interval_ms(&self) -> u32 {
        let interval = self.host.poll_interval_ms();
        if self.configured && self.model.logo < 1. {
            interval.min(16)
        } else if self.model.step == Step::Run && self.model.installation.running() {
            interval.min(if self.reduced || self.model.installation.details {
                200
            } else {
                33
            })
        } else if self.model.step == Step::Region {
            interval.min(200)
        } else {
            interval
        }
    }
    fn idle(&mut self, surface: &mut Surface) -> Result<()> {
        let changed = self.portal.changed();
        if changed {
            let appearance = self.portal.read()?;
            self.reduced = appearance.reduced_motion;
            self.host.set_look(
                WindowStyle::load(&self.exports, &appearance)?,
                appearance.reduced_motion,
            );
        }
        let actions = self.host.idle()?;
        self.update(surface, actions, changed)
    }
    fn event(&mut self, event: Event, surface: &mut Surface) -> Result<()> {
        self.configured |= matches!(event, Event::Configure);
        let (_, actions) = self.host.event(event, surface)?;
        self.update(surface, actions, false)
    }
    fn paint(&mut self, frame: Frame) -> Result<Painted> {
        self.host.paint(frame)
    }
    fn material(&self) -> Option<Material> {
        self.host.material()
    }
    fn window_background(&self) -> Option<WindowBackground> {
        self.host.window_background()
    }
}

fn main() -> Result<()> {
    let start = Instant::now();
    let bus = zbus::blocking::Connection::session().map_err(|e| e.to_string())?;
    let portal = Portal::watch(&bus)?;
    let appearance = portal.read()?;
    let exports = Exports::load(&Exports::root())?;
    let fonts = Arc::new(FontSet::discover_required()?);
    let glyphs = Glyphs::new(nk_icons::Icons::nidara()?);
    let mark = nk_icons::Icon::parse(include_bytes!("../../../assets/brand/nidara-logo.svg"))?;
    let mut host = Window::new(
        WindowStyle::load(&exports, &appearance)?,
        TITLE,
        Box::new(ParleyBackend::with_system_fonts(fonts)?),
        glyphs,
        appearance.reduced_motion,
    )
    .with_layout(
        nk::assemblies::SidebarLayout::new(SidebarLabels {
            show_sidebar: "Mostrar pasos".into(),
            hide_sidebar: "Ocultar pasos".into(),
            back: "Paso anterior".into(),
            forward: "Paso siguiente".into(),
        })
        .without_history_buttons(),
    );
    host.set_page_fills_window(true);
    let mut preview = Preview {
        host,
        exports,
        portal,
        model: Model::sample(),
        location: location::Location::default(),
        mark,
        reduced: appearance.reduced_motion,
        configured: false,
    };
    preview.rebuild();
    nk_wayland::run(
        preview,
        Options {
            material: true,
            map: true,
            app_id: "nidara-installer-preview",
            title: TITLE,
            size: (1100, 680),
            require_material: None,
        },
        start,
    )
}

#[cfg(test)]
mod tests;
