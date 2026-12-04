// SPDX-License-Identifier: LGPL-3.0-or-later
//! The window loop for a single page built from an application's model.

use crate::{
    Activated, AppWindow, Glyphs, Labels, Node, Page, Spacer, WindowAppearance, WindowLook,
};
use nk_platform::exports::Exports;
use nk_text::{FontSet, ParleyBackend};
use nk_wayland::{Application, Event, Frame, Material, Options, Result, Window, WindowBackground};
use std::{sync::Arc, time::Instant};

/// The identity and initial logical size of a resizable single-page window.
pub struct SinglePageOptions<'a> {
    pub app_id: &'static str,
    pub title: &'a str,
    pub size: (u32, u32),
}

/// Run a single-page window with the kit's appearance and window lifecycle. Escape
/// closes the window if its controls leave the key unhandled. The app builds its
/// content from the model and returns `true` from `update` when an action changes it.
pub fn run_single_page<Model>(
    options: SinglePageOptions<'_>,
    model: Model,
    content: impl Fn(&Model, &WindowLook) -> Node,
    update: impl FnMut(&mut Model, Activated) -> bool,
) -> Result<()> {
    let start = Instant::now();
    let exports = Exports::load(&Exports::root())?;
    let bus = zbus::blocking::Connection::session().map_err(|error| error.to_string())?;
    let (appearance, look, reduced_motion) = WindowAppearance::start(&bus, &exports)?;
    let mut host = AppWindow::new(
        look,
        Labels {
            show_sidebar: String::new(),
            hide_sidebar: String::new(),
            back: String::new(),
            forward: String::new(),
        },
        options.title,
        Box::new(ParleyBackend::with_system_fonts(Arc::new(
            FontSet::discover_required()?,
        ))?),
        Glyphs::new(nk_icons::Icons::nidara()?),
        reduced_motion,
    )
    .single_page();
    host.show(page(options.title, content(&model, host.look())));

    nk_wayland::run(
        SinglePage {
            host,
            exports,
            appearance,
            title: options.title,
            model,
            content,
            update,
            dirty: false,
        },
        Options {
            app_id: options.app_id,
            title: options.title,
            size: options.size,
            material: true,
            map: true,
            require_material: None,
        },
        start,
    )
}

fn page(title: &str, content: Node) -> Page {
    Page {
        sidebar: Spacer::new("single-page/no-sidebar").into(),
        content,
        title: title.into(),
        can_back: false,
        can_forward: false,
    }
}

struct SinglePage<'a, Model, Content, Update> {
    host: AppWindow,
    exports: Exports,
    appearance: WindowAppearance,
    title: &'a str,
    model: Model,
    content: Content,
    update: Update,
    dirty: bool,
}

impl<Model, Content, Update> SinglePage<'_, Model, Content, Update>
where
    Content: Fn(&Model, &WindowLook) -> Node,
    Update: FnMut(&mut Model, Activated) -> bool,
{
    fn actions(&mut self, actions: Vec<Activated>) {
        for action in actions {
            self.dirty |= (self.update)(&mut self.model, action);
        }
    }

    fn commit(&mut self, window: &mut Window) -> Result<()> {
        let (title, content, model) = (self.title, &self.content, &self.model);
        let build = |host: &AppWindow| page(title, content(model, host.look()));
        if std::mem::take(&mut self.dirty) {
            self.host.show(build(&self.host));
        }
        self.host.commit(window, build)
    }
}

impl<Model, Content, Update> Application for SinglePage<'_, Model, Content, Update>
where
    Content: Fn(&Model, &WindowLook) -> Node,
    Update: FnMut(&mut Model, Activated) -> bool,
{
    fn window_controls(&self) -> bool {
        true
    }

    fn poll_interval_ms(&self) -> u32 {
        self.host.poll_interval_ms()
    }

    fn idle(&mut self, window: &mut Window) -> Result<()> {
        if let Some((look, reduced_motion)) = self.appearance.poll(&self.exports) {
            self.host.set_look(look, reduced_motion);
            self.dirty = true;
        }
        let actions = self.host.idle()?;
        self.actions(actions);
        self.commit(window)
    }

    fn event(&mut self, event: Event, window: &mut Window) -> Result<()> {
        let escape = matches!(&event, Event::Key(key) if key.sym == 0xff1b);
        let (taken, actions) = self.host.event(event, window)?;
        if escape && !taken {
            window.close();
            return Ok(());
        }
        self.actions(actions);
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
