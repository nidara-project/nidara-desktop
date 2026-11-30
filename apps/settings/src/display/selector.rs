// SPDX-License-Identifier: GPL-3.0-or-later
//! The Super+P projection selector (`nidara-display-selector`): a window of one page of the
//! kit's (`nk::AppWindow::single_page`), drawn from the Display page's model
//! (`view::Display::selector_rows`). A projection chosen is previewed at once, and the
//! session's alert asks to keep it, as Settings' Apply does (#1185); Escape closes the window
//! and its Display1 connection with it, which ends a preview still waiting.
//!
//! Hyalo raises an instance already open from the shortcut; this client never forges an
//! activation of its own window. The one token it asks for is the alert's.
use super::view::{Display, PROJECTION, diagram_metrics};
use crate::{exports::Exports, portal::Portal};
use nk::{Activated, AppWindow, Glyphs, Labels, Padding, Page, Space, WindowLook};
use nk_text::{FontSet, ParleyBackend};
use nk_wayland::{
    Application, Event, Frame, Material, Options, Result, TokenRequest, Window, WindowBackground,
};
use std::{collections::HashMap, sync::Arc, time::Instant};

/// The action the session's alert needs a token for.
const CHOOSE: &str = "display:projection";

struct Selector {
    exports: Exports,
    portal: Portal,
    host: AppWindow,
    display: Display,
    /// Choices waiting for the token that lets the alert take the focus.
    tokens: HashMap<TokenRequest, Activated>,
    dirty: bool,
    configured: bool,
    /// The keyboard starts on the projection the outputs are in, once.
    focused: bool,
}

fn page(display: &Display, host: &AppWindow, e: &Exports) -> std::result::Result<Page, String> {
    Ok(Page {
        sidebar: nk::Spacer::new("selector/no-sidebar").into(),
        content: nk::Column::new("selector-content", display.selector_rows(host, e)?)
            .gap(Space::S3)
            .padding(Padding::all(Space::S3))
            .into(),
        title: e.text("settings.display.title")?.to_owned(),
        can_back: false,
        can_forward: false,
    })
}

impl Selector {
    fn commit(&mut self, window: &mut Window) -> Result<()> {
        if self.dirty {
            self.host
                .show(page(&self.display, &self.host, &self.exports)?);
            self.dirty = false;
            if self.configured
                && !self.focused
                && let Some(i) = self.display.current_projection()
            {
                self.focused = self.host.focus_first_under(format!("{PROJECTION}/{i}"));
            }
        }
        let (display, e) = (&self.display, &self.exports);
        self.host.commit(window, |host| {
            page(display, host, e).expect("validated selector page")
        })
    }

    fn actions(
        &mut self,
        actions: Vec<Activated>,
        window: &mut Window,
        serial: Option<u32>,
    ) -> Result<()> {
        self.dirty |= !actions.is_empty();
        for a in actions {
            if a.action == CHOOSE {
                let target = Some(nk_platform::SESSION_PROMPT_APP_ID);
                let token = match serial {
                    Some(serial) => window.request_activation_token(serial, target),
                    None => window.request_focused_activation_token(target),
                };
                if let Ok(request) = token {
                    self.tokens.insert(request, a);
                    continue;
                }
            }
            self.choose(&a, None);
        }
        Ok(())
    }

    fn choose(&mut self, a: &Activated, token: Option<String>) {
        let (size, inset) = diagram_metrics(&self.host);
        self.display.activate(a, false, size, inset, token);
        self.dirty = true;
    }
}

impl Application for Selector {
    fn window_controls(&self) -> bool {
        true
    }
    fn poll_interval_ms(&self) -> u32 {
        // Display1's answers are polled: a preview's state reaches the list within this.
        self.host.poll_interval_ms().min(100)
    }
    fn idle(&mut self, window: &mut Window) -> Result<()> {
        if self.portal.changed() {
            let appearance = self.portal.read()?;
            self.host.set_look(
                WindowLook::load(&self.exports, &appearance)?,
                appearance.reduced_motion,
            );
            self.dirty = true;
        }
        if self.display.poll() {
            self.host.cancel_menu();
            self.dirty = true;
        }
        let actions = self.host.idle()?;
        self.actions(actions, window, None)?;
        self.commit(window)
    }
    fn event(&mut self, event: Event, window: &mut Window) -> Result<()> {
        if matches!(event, Event::Configure) {
            self.configured = true;
            self.dirty = true;
        }
        let serial = match &event {
            Event::Button { serial, .. } => Some(*serial),
            Event::Key(key) => key.serial,
            _ => None,
        };
        let escape = matches!(&event, Event::Key(key) if key.sym == 0xff1b);
        let token = match &event {
            Event::ActivationToken { request, token } => {
                Some((*request, Some(token.clone().into_string())))
            }
            Event::ActivationTokenFailed { request, .. } => Some((*request, None)),
            _ => None,
        };
        if let Some((request, token)) = token
            && let Some(a) = self.tokens.remove(&request)
        {
            self.choose(&a, token);
        }
        let (taken, actions) = self.host.event(event, window)?;
        if escape && !taken {
            // Closing drops the Display1 connection: a preview still waiting is ended.
            window.close();
            return Ok(());
        }
        self.actions(actions, window, serial)?;
        self.commit(window)
    }
    fn paint(&mut self, frame: Frame) -> Result<Vec<u8>> {
        self.host.paint(frame)
    }
    fn material(&self) -> Option<Material> {
        self.host.material()
    }
    fn window_background(&self) -> Option<WindowBackground> {
        self.host.window_background()
    }
}

pub fn run() -> Result<()> {
    let start = Instant::now();
    let bus = zbus::blocking::Connection::session().map_err(|e| e.to_string())?;
    // One selector, apart from Settings. It answers nothing: a second start finds the name
    // taken and leaves, and Hyalo raises the window already open.
    let owned = bus
        .request_name_with_flags(
            "org.nidara.DisplaySelector",
            zbus::fdo::RequestNameFlags::DoNotQueue.into(),
        )
        .map_err(|e| e.to_string())?;
    if !matches!(owned, zbus::fdo::RequestNameReply::PrimaryOwner) {
        return Ok(());
    }
    let exports = Exports::load(&Exports::root())?;
    let portal = Portal::watch(&bus)?;
    let appearance = portal.read()?;
    let title = exports.text("settings.display.title")?.to_owned();
    // One page: the band has no sidebar to show, nor back and forward, to name.
    let labels = Labels {
        show_sidebar: String::new(),
        hide_sidebar: String::new(),
        back: String::new(),
        forward: String::new(),
    };
    let host = AppWindow::new(
        WindowLook::load(&exports, &appearance)?,
        labels,
        title.as_str(),
        Box::new(ParleyBackend::with_system_fonts(Arc::new(
            FontSet::discover_required()?,
        ))?),
        Glyphs::new(nk_icons::Icons::new(
            "",
            &[],
            &crate::exports::icon_reference(),
        )?),
        appearance.reduced_motion,
    )
    .single_page();
    let size = crate::exports::selector_size(&exports)?;
    let mut display = Display::default();
    display.visit();
    let mut selector = Selector {
        exports,
        portal,
        host,
        display,
        tokens: HashMap::new(),
        dirty: true,
        configured: false,
        focused: false,
    };
    selector
        .host
        .show(page(&selector.display, &selector.host, &selector.exports)?);
    nk_wayland::run(
        selector,
        Options {
            app_id: "nidara-display-selector",
            title: Box::leak(title.into_boxed_str()),
            size,
            map: true,
            material: true,
            require_material: None,
        },
        start,
    )
}
