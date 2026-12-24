// SPDX-License-Identifier: GPL-3.0-or-later
//! Safe preview by default. Only the ISO's own build, on a running medium, can install.
mod account;
mod backend;
mod clock;
mod credentials;
mod disk;
mod hardware;
mod i18n;
mod installation;
mod location;
mod model;
mod pages;
mod region;
mod room;
mod summary;
mod system;
mod welcome;

use i18n::t;
use model::{Model, Step};
use nk::prelude::*;
use nk::{Window, WindowContent, WindowModel, WindowStyle};
use std::time::Instant;

fn labels() -> nk::SidebarLabels {
    nk::SidebarLabels {
        show_sidebar: t("sidebar.show").into(),
        hide_sidebar: t("sidebar.hide").into(),
        back: t("sidebar.back").into(),
        forward: t("sidebar.forward").into(),
    }
}
struct Installer {
    model: Model,
    location: location::Location,
    worker: hardware::Worker,
    mark: nk_icons::Icon,
    reset_scroll: bool,
    relabel: bool,
    /// The keyboard the live session types with.
    typing: (usize, usize),
}
impl Installer {
    fn new(model: Model) -> Result<Self, String> {
        let typing = (model.keyboard, model.variant);
        Ok(Self {
            model,
            worker: Default::default(),
            location: Default::default(),
            mark: nk_icons::Icon::parse(include_bytes!("../../../assets/brand/nidara-logo.svg"))?,
            reset_scroll: true,
            relabel: false,
            typing,
        })
    }
}
impl WindowModel for Installer {
    fn configure_window(&self, host: Window) -> Window {
        let mut host = host
            .with_layout(nk::assemblies::SidebarLayout::new(labels()).without_history_buttons());
        host.set_page_fills_window(true);
        host.set_navigation_visible(false);
        host
    }
    fn content(&self, look: &WindowStyle) -> nk::Node {
        pages::content(look, &self.model, &self.mark)
    }
    fn decorate(&self, _look: &WindowStyle, page: &mut WindowContent) {
        pages::decorate(&self.model, page);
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
        let language = m.language;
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
                    "run.copied"
                } else {
                    "run.copy-failed"
                },
            );
        } else {
            m.act(&action.action, action.value, Instant::now());
        }
        self.relabel |= language != self.model.language;
        self.reset_scroll |= old != (self.model.step, self.model.review);
        true
    }
    fn alert(&self) -> Option<(nk::Key, nk::assemblies::Alert)> {
        (self.model.review == model::Review::Confirm)
            .then(|| summary::question(&self.model))
            .flatten()
            .map(|alert| ("continue".into(), alert))
    }
    fn answered(&mut self, answer: nk::assemblies::DialogAnswer) {
        let action = match answer {
            nk::assemblies::DialogAnswer::Button(id) => id,
            nk::assemblies::DialogAnswer::Cancel => "cancel-erase".into(),
        };
        let step = self.model.step;
        self.model.act(&action, None, Instant::now());
        self.reset_scroll |= step != self.model.step;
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
        if m.live && std::mem::replace(&mut self.typing, (m.keyboard, m.variant)) != self.typing {
            backend::keyboard(&m.choice().unwrap());
        }
        if std::mem::take(&mut self.relabel) {
            host.set_sidebar_labels(labels());
        }
        if std::mem::take(&mut self.reset_scroll) {
            host.set_navigation_visible(!matches!(m.step, Step::Welcome | Step::Run));
            host.to_top();
        }
        if let Some(key) = m.account.focus.take() {
            host.focus_first_under(key);
        }
        // The passphrase's fields appear with the switch: they take the focus once built.
        if let Some(key) = m.storage.focus.take()
            && !host.focus_first_under(key.as_str())
            && m.step == Step::Disk
        {
            m.storage.focus = Some(key);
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
        let next = room::Room::new((w - sidebar, size.1 as f64));
        changed |= next != m.room;
        m.room = next;
        if !m.live {
            changed |= self.location.update(m, now);
        }
        changed |= m.clock.update(m.live, m.step == Step::Region, now);
        changed | m.tick(now)
    }
    fn poll_interval_ms(&self) -> u32 {
        let m = &self.model;
        if m.logo < 1. {
            16
        } else if m.step == Step::Run
            && (m.installation.running() || m.job.as_ref().is_some_and(backend::Job::running))
        {
            if m.reduced || m.installation.details {
                200
            } else {
                33
            }
        } else if m.step == Step::Region || m.scanning() || m.busy() || m.clock.busy(m.live) {
            200
        } else {
            u32::MAX
        }
    }
}
const SIZE: (u32, u32) = (1100, 680);
/// NIDARA_INSTALLER_SIZE=1600x1000 opens the preview at another size.
fn preview_size() -> (u32, u32) {
    let size = std::env::var("NIDARA_INSTALLER_SIZE").ok();
    size.and_then(|s| {
        let (w, h) = s.split_once('x')?;
        Some((w.parse().ok()?, h.parse().ok()?))
    })
    .unwrap_or(SIZE)
}
fn main() -> Result<(), String> {
    let live = backend::armed();
    let mut title = t("install").to_owned();
    if !live {
        title.push_str(" · Preview");
    }
    let options = nk::WindowOptions::new(
        if live {
            "nidara-installer"
        } else {
            "nidara-installer-preview"
        },
        &title,
        if live { SIZE } else { preview_size() },
    );
    nk::run_window(options, |_| Installer::new(Model::new(live)))
}
#[cfg(test)]
mod tests;
