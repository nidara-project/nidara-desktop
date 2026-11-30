// SPDX-License-Identifier: LGPL-3.0-or-later
//! A window of one page (`AppWindow::single_page`, VIEW.md §13.2), opened from the window's
//! page: no sidebar and no back and forward, the title alone in its band, as the display
//! selector is. On a thread and a connection of its own, as the system dialog samples are.
use super::*;
use nk::{Padding, Space, Type, Weight};

const SIZES: [&str; 3] = ["Small", "Medium", "Large"];

struct OnePage {
    exports: Exports,
    portal: Portal,
    host: AppWindow,
    chosen: usize,
    dirty: bool,
}

fn page(host: &AppWindow, chosen: usize) -> Page {
    let body = host.look().types.style(Type::Body, Weight::Regular);
    Page {
        sidebar: nk::Spacer::new("one-page/no-sidebar").into(),
        content: nk::Column::new(
            "one-page",
            vec![
                nk::Label::new(
                    "one-page/about",
                    "A window of one page: no sidebar, nowhere to go back to, so its band holds \
                     the title alone. Escape closes it.",
                    body.clone(),
                )
                .lines(3)
                .into(),
                nk::ListBox::new(
                    "one-page/size",
                    "Size",
                    "one-page-size",
                    SIZES.iter().map(|s| nk::ListBoxOption::new(*s)).collect(),
                    body,
                )
                .selected(Some(chosen))
                .into(),
            ],
        )
        .gap(Space::S3)
        .padding(Padding::all(Space::S3))
        .into(),
        title: "One page".into(),
        can_back: false,
        can_forward: false,
    }
}

impl OnePage {
    fn act(&mut self, actions: Vec<Activated>) {
        for a in actions {
            if a.action == "one-page-size"
                && let Some(nk::Value::Index(index)) = a.value
            {
                self.chosen = index;
                self.dirty = true;
            }
        }
    }
    fn commit(&mut self, window: &mut Window) -> Result<()> {
        if self.dirty {
            self.host.show(page(&self.host, self.chosen));
            self.dirty = false;
        }
        let chosen = self.chosen;
        self.host.commit(window, |host| page(host, chosen))
    }
}

impl Application for OnePage {
    fn window_controls(&self) -> bool {
        true
    }
    fn poll_interval_ms(&self) -> u32 {
        self.host.poll_interval_ms()
    }
    fn idle(&mut self, window: &mut Window) -> Result<()> {
        if self.portal.changed() {
            let a = self.portal.read()?;
            self.host
                .set_look(WindowLook::load(&self.exports, &a)?, a.reduced_motion);
            self.dirty = true;
        }
        let actions = self.host.idle()?;
        self.act(actions);
        self.commit(window)
    }
    fn event(&mut self, event: Event, window: &mut Window) -> Result<()> {
        let escape = matches!(&event, Event::Key(key) if key.sym == 0xff1b);
        let (taken, actions) = self.host.event(event, window)?;
        if escape && !taken {
            window.close();
            return Ok(());
        }
        self.act(actions);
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

fn one_page() -> Result<()> {
    let start = Instant::now();
    let bus = zbus::blocking::Connection::session().map_err(|e| e.to_string())?;
    let portal = Portal::watch(&bus)?;
    let exports = Exports::load(&Exports::root())?;
    let a = portal.read()?;
    let host = AppWindow::new(
        WindowLook::load(&exports, &a)?,
        // Nothing in its band to name but the title.
        Labels {
            show_sidebar: String::new(),
            hide_sidebar: String::new(),
            back: String::new(),
            forward: String::new(),
        },
        "One page",
        Box::new(ParleyBackend::with_system_fonts(Arc::new(
            FontSet::discover_required()?,
        ))?),
        Glyphs::new(icons()?),
        a.reduced_motion,
    )
    .single_page();
    let mut sample = OnePage {
        exports,
        portal,
        host,
        chosen: 1,
        dirty: true,
    };
    sample.host.show(page(&sample.host, sample.chosen));
    nk_wayland::run(
        sample,
        Options {
            material: true,
            map: true,
            app_id: "nidara-kit-gallery",
            title: "One page",
            size: (440, 320),
            require_material: None,
        },
        start,
    )
}

impl Gallery {
    /// Opens the sample, unless one is open already.
    pub(super) fn open_one_page(&mut self) {
        if self.one_page.as_ref().is_some_and(|t| !t.is_finished()) {
            return;
        }
        self.one_page = Some(std::thread::spawn(|| {
            if let Err(e) = one_page() {
                eprintln!("nk-gallery: the one-page window: {e}");
            }
        }));
    }
}
