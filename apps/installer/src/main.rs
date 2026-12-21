// SPDX-License-Identifier: GPL-3.0-or-later
//! Safe preview by default. Only the ISO's own build, on a running medium, can install.
mod account;
mod atlas;
mod backend;
mod credentials;
mod disk;
mod hardware;
mod installation;
mod location;
mod model;
mod pages;
mod region;
mod room;
mod summary;
mod system;
mod welcome;

use model::{Model, Step};
use nk::{Window, WindowContent, WindowModel, WindowStyle};
use std::time::Instant;

struct Installer {
    model: Model,
    location: location::Location,
    worker: hardware::Worker,
    mark: nk_icons::Icon,
    reset_scroll: bool,
}
impl WindowModel for Installer {
    fn configure_window(&self, host: Window) -> Window {
        let mut host = host.with_layout(
            nk::assemblies::SidebarLayout::new(nk::SidebarLabels {
                show_sidebar: "Mostrar pasos".into(),
                hide_sidebar: "Ocultar pasos".into(),
                back: "Paso anterior".into(),
                forward: "Paso siguiente".into(),
            })
            .without_history_buttons(),
        );
        host.set_page_fills_window(true);
        host.set_navigation_visible(false);
        host
    }
    fn content(&self, look: &WindowStyle) -> nk::Node {
        pages::content(look, &self.model, &self.mark)
    }
    fn decorate(&self, look: &WindowStyle, page: &mut WindowContent) {
        pages::decorate(look, &self.model, page);
    }
    fn close_requested(&mut self, request: nk::CloseRequest) {
        if self.model.busy() {
            request.cancel()
        } else {
            request.accept()
        }
    }
    fn activate(
        &mut self,
        action: nk::Activated,
        activation: &mut nk::ActivationRequest<'_>,
    ) -> bool {
        let m = &mut self.model;
        let old = (m.step, m.review);
        if m.step == Step::Run && action.action == "copy-report" {
            m.installation.notice = Some(
                if activation
                    .try_copy(
                        m.job
                            .as_ref()
                            .map_or_else(|| m.installation.report(), backend::Job::report),
                    )
                    .is_ok()
                {
                    "Registro copiado"
                } else {
                    "No se pudo copiar el registro"
                },
            );
        } else {
            m.act(&action.action, action.value, Instant::now());
        }
        self.reset_scroll |= old != (m.step, m.review);
        true
    }
    fn update_window(&mut self, host: &mut Window, size: (u32, u32), reduced: bool) -> bool {
        let now = Instant::now();
        let m = &mut self.model;
        let mut scanned = false;
        if m.live
            && m.scanning()
            && let Some(result) = self.worker.poll()
        {
            m.inventory(result, now);
            scanned = true;
            self.reset_scroll = true;
        }
        if std::mem::take(&mut self.reset_scroll) {
            host.set_navigation_visible(!matches!(m.step, Step::Welcome | Step::Run));
            host.to_top();
        }
        if let Some(key) = m.account.focus.take().or_else(|| m.storage.focus.take()) {
            host.focus_first_under(key);
        }
        let compact = size.1 < 660;
        let mut changed = scanned || m.compact != compact || m.reduced != reduced;
        m.compact = compact;
        m.reduced = reduced;
        changed |= m.tick_logo(now, host.look().tokens.motion.slow, reduced);
        let frame = &host.look().frame;
        let w = size.0 as f64;
        let sidebar = if host.sidebar_open() && w >= frame.sidebar + frame.content {
            frame.sidebar
        } else {
            0.
        };
        let room = (w - sidebar, size.1 as f64);
        let next = room::Room::new(room);
        changed |= next != m.room;
        m.room = next;
        if m.step == Step::Region {
            let (dirty, choice) = m.atlas.update(room, (m.region, m.zone), now, reduced);
            changed |= dirty;
            if let Some((country, zone)) = choice {
                m.select_location(country, zone);
                changed = true;
            }
        }
        if !m.live {
            changed |= self.location.update(m, now);
        }
        changed | m.tick(now)
    }
    fn poll_interval_ms(&self) -> u32 {
        let m = &self.model;
        if m.logo < 1. || m.atlas.animating() {
            16
        } else if m.step == Step::Run
            && (m.installation.running() || m.job.as_ref().is_some_and(backend::Job::running))
        {
            if m.reduced || m.installation.details {
                200
            } else {
                33
            }
        } else if m.step == Step::Region || m.scanning() || m.busy() {
            200
        } else {
            u32::MAX
        }
    }
}
fn main() -> Result<(), String> {
    let live = backend::armed();
    let options = nk::WindowOptions::new(
        if live {
            "nidara-installer"
        } else {
            "nidara-installer-preview"
        },
        if live {
            "Instalar Nidara"
        } else {
            "Instalar Nidara · Simulación"
        },
        (1100, 680),
    );
    nk::run_window(options, |_| {
        Ok(Installer {
            model: Model::new(live),
            worker: Default::default(),
            location: Default::default(),
            mark: nk_icons::Icon::parse(include_bytes!("../../../assets/brand/nidara-logo.svg"))?,
            reset_scroll: false,
        })
    })
}
#[cfg(test)]
mod tests;
