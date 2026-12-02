// SPDX-License-Identifier: GPL-3.0-or-later
use nk::{
    Activated, Align, AppWindow, Button, Column, Glyphs, Image, Label, Labels, MenuSeparator, Node,
    Padding, Page, Row, Space, Type, Weight, WindowLook,
};
use nk_settings::{bar, exports::Exports, portal::Portal, routing::ACTIVATION_ARG, system_info};
use nk_text::{FontSet, ParleyBackend};
use nk_wayland::{
    Application, Event, Frame, Material, Options, Result, TokenRequest, Window, WindowBackground,
};
use std::{
    sync::{Arc, mpsc},
    time::Instant,
};

const APP_ID: &str = "nidara-about";
const TITLE: &str = "About Nidara";
const CARD_WIDTH: u32 = 460;
const MORE: &str = "about:more-info";
const KEYS: [&str; 5] = [
    "settings.about.device",
    "settings.about.cpu",
    "settings.about.ram",
    "settings.about.graphics",
    "settings.about.os",
];

struct About {
    bus: zbus::blocking::Connection,
    exports: Exports,
    portal: Portal,
    host: AppWindow,
    labels: Vec<String>,
    more_label: String,
    unknown_label: String,
    values: [String; 6],
    graphics: Option<mpsc::Receiver<String>>,
    size: (u32, u32),
    startup_token: Option<String>,
    settings_token: Option<TokenRequest>,
}

fn page(host: &AppWindow, labels: &[String], values: &[String], more: &str, unknown: &str) -> Page {
    let types = &host.look().types;
    let mut rows = vec![
        Column::new(
            "about/brand",
            vec![
                Image::new("about/mark", bar::MARK, 72.).into(),
                Label::new(
                    "about/name",
                    "Nidara",
                    types.style(Type::Title3, Weight::Bold),
                )
                .into(),
            ],
        )
        .align(Align::Center)
        .gap(Space::S2)
        .into(),
    ];
    let key_style = types.style(Type::Caption, Weight::Medium);
    let value_style = types.style(Type::Caption, Weight::Regular);
    let mut specs = Vec::new();
    for (i, (key, value)) in labels.iter().zip(values).enumerate() {
        if i == 4 {
            specs.push(MenuSeparator::new("about/divider").into());
        }
        let value = if value.is_empty() { unknown } else { value };
        specs.push(
            Row::new(
                format!("about/row/{i}"),
                vec![
                    Label::new(format!("about/key/{i}"), key, key_style.clone())
                        .room(labels.to_vec())
                        .ink(nk::Ink::Secondary)
                        .into(),
                    Node::from(
                        Label::new(format!("about/value/{i}"), value, value_style.clone()).wrap(),
                    )
                    .grow(),
                ],
            )
            .align(Align::Start)
            .gap(Space::S2)
            .into(),
        );
    }
    rows.push(
        Column::new("about/specs", specs)
            .gap(Space::S2)
            .padding(Padding::symmetric(Space::S2, Space::S4))
            .into(),
    );
    rows.push(
        Column::new(
            "about/actions",
            vec![
                Button::new(
                    "about/more",
                    more,
                    MORE,
                    types.style(Type::Body, Weight::Medium),
                )
                .into(),
            ],
        )
        .align(Align::Center)
        .into(),
    );
    Page {
        sidebar: nk::Spacer::new("about/no-sidebar").into(),
        content: Column::new("about/card", rows)
            .gap(Space::S4)
            .padding(Padding {
                bottom: Some(Space::S6),
                left: Some(Space::S6),
                right: Some(Space::S6),
                top: None,
            })
            .into(),
        title: String::new(),
        can_back: false,
        can_forward: false,
    }
}

fn content_size(host: &mut AppWindow, page: &Page, bounds: (u32, u32), scale: f64) -> (u32, u32) {
    let fit = |size, bound| {
        if bound == 0 {
            size
        } else {
            u32::min(size, bound)
        }
    };
    let width = CARD_WIDTH + (2. * host.look().tokens.spacing.px(Space::S6)) as u32;
    let width = fit(width, bounds.0);
    let height = host.single_page_height(width, scale, &page.content);
    (width, fit(height, bounds.1))
}

impl About {
    fn refresh_page(&mut self, window: &mut Window) -> Result<bool> {
        let page = page(
            &self.host,
            &self.labels,
            &self.values,
            &self.more_label,
            &self.unknown_label,
        );
        let size = content_size(
            &mut self.host,
            &page,
            window.configure_bounds(),
            window.scale(),
        );
        let resized = size != self.size && window.set_fixed_size(size)?;
        self.size = size;
        self.host.show(page);
        Ok(resized)
    }

    fn open_settings(&self, token: Option<String>) {
        let bus = self.bus.clone();
        std::thread::spawn(move || {
            let mut args = vec![String::from("page"), String::from("about")];
            if let Some(token) = token {
                args.extend([ACTIVATION_ARG.into(), token]);
            }
            if let Err(e) = bus.call_method(
                Some("org.nidara.Settings"),
                "/org/nidara/Settings",
                Some("org.nidara.Settings"),
                "Request",
                &(args,),
            ) {
                eprintln!("nidara-about: open Settings: {e}");
            }
        });
    }

    fn actions(&mut self, actions: Vec<Activated>, serial: Option<u32>, window: &mut Window) {
        for a in actions {
            if a.action != MORE || self.settings_token.is_some() {
                continue;
            }
            let target = Some("nidara-settings");
            let token = match serial {
                Some(serial) => window.request_activation_token(serial, target),
                None => window.request_focused_activation_token(target),
            };
            match token {
                Ok(token) => self.settings_token = Some(token),
                Err(_) => self.open_settings(None),
            }
        }
    }

    fn commit(&mut self, window: &mut Window) -> Result<()> {
        if window.commits() >= 2
            && let Some(token) = self.startup_token.take()
        {
            window.activate(token)?;
        }
        let (labels, values) = (&self.labels, &self.values);
        let (more, unknown) = (&self.more_label, &self.unknown_label);
        self.host
            .commit(window, |host| page(host, labels, values, more, unknown))
    }
}

impl Application for About {
    fn initial_size_limits(&self) -> Option<((u32, u32), (u32, u32))> {
        Some((self.size, self.size))
    }
    fn window_control_buttons(&self) -> nk_wayland::ControlsButtons {
        nk_wayland::ControlsButtons::Close
    }
    fn window_controls(&self) -> bool {
        true
    }
    fn poll_interval_ms(&self) -> u32 {
        if self.graphics.is_some() {
            self.host.poll_interval_ms().min(100)
        } else {
            self.host.poll_interval_ms()
        }
    }

    fn idle(&mut self, window: &mut Window) -> Result<()> {
        let mut dirty = false;
        if self.portal.changed() {
            let appearance = self.portal.read()?;
            self.host.set_look(
                WindowLook::load(&self.exports, &appearance)?,
                appearance.reduced_motion,
            );
            dirty = true;
        }
        if let Some(rx) = &self.graphics {
            match rx.try_recv() {
                Ok(value) => {
                    self.values[3] = value;
                    self.graphics = None;
                    dirty = true;
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.values[3].clear();
                    self.graphics = None;
                    dirty = true;
                }
                Err(mpsc::TryRecvError::Empty) => {}
            }
        }
        if dirty && self.refresh_page(window)? {
            self.host.event(Event::Configure, window)?;
        }
        let actions = self.host.idle()?;
        self.actions(actions, None, window);
        self.commit(window)
    }

    fn event(&mut self, event: Event, window: &mut Window) -> Result<()> {
        if window.is_closed() {
            return Ok(());
        }
        if matches!(event, Event::Configure) {
            self.refresh_page(window)?;
        }
        let (serial, escape) = match &event {
            Event::Button { serial, .. } => (Some(*serial), false),
            Event::Key(key) => (key.serial, key.sym == 0xff1b),
            _ => (None, false),
        };
        match &event {
            Event::ActivationToken { request, token } if self.settings_token == Some(*request) => {
                self.settings_token = None;
                self.open_settings(Some(token.clone().into_string()));
            }
            Event::ActivationTokenFailed { request, .. }
                if self.settings_token == Some(*request) =>
            {
                self.settings_token = None;
                self.open_settings(None);
            }
            _ => {}
        }
        let (taken, actions) = self.host.event(event, window)?;
        if escape && !taken {
            window.close();
            return Ok(());
        }
        self.actions(actions, serial, window);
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

fn run(startup_token: Option<String>) -> Result<()> {
    let start = Instant::now();
    let bus = zbus::blocking::Connection::session().map_err(|e| e.to_string())?;
    match bus.request_name_with_flags(
        "org.nidara.About",
        zbus::fdo::RequestNameFlags::DoNotQueue.into(),
    ) {
        Ok(zbus::fdo::RequestNameReply::PrimaryOwner) => {}
        Ok(_) | Err(zbus::Error::NameTaken) => return Ok(()),
        Err(e) => return Err(e.to_string()),
    }
    let exports = Exports::load(&Exports::root())?;
    let portal = Portal::watch(&bus)?;
    let appearance = portal.read()?;
    let look = WindowLook::load(&exports, &appearance)?;
    let mut glyphs = Glyphs::new(nk_icons::Icons::new(
        "",
        &[],
        &nk_settings::exports::icon_reference(),
    )?);
    let mark = bar::mark_path();
    glyphs.add(
        bar::MARK,
        &std::fs::read(&mark).map_err(|e| format!("{}: {e}", mark.display()))?,
    )?;
    let mut host = AppWindow::new(
        look,
        Labels {
            show_sidebar: String::new(),
            hide_sidebar: String::new(),
            back: String::new(),
            forward: String::new(),
        },
        TITLE,
        Box::new(ParleyBackend::with_system_fonts(Arc::new(
            FontSet::discover_required()?,
        ))?),
        glyphs,
        appearance.reduced_motion,
    )
    .single_page();
    let mut labels = KEYS
        .iter()
        .map(|key| exports.text(key).map(str::to_owned))
        .collect::<Result<Vec<_>>>()?;
    labels.push("Nidara Desktop".into());
    let values = [
        system_info::device_name(),
        system_info::cpu_model(),
        system_info::total_ram(),
        "…".into(),
        system_info::os_name(),
        system_info::desktop_version(),
    ];
    let more_label = exports.text("settings.about.more-info")?.to_owned();
    let unknown_label = exports.text("settings.about.unavailable")?.to_owned();
    let initial = page(&host, &labels, &values, &more_label, &unknown_label);
    let size = content_size(&mut host, &initial, (0, 0), 1.);
    host.show(initial);
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let _ = tx.send(system_info::graphics());
    });
    nk_wayland::run(
        About {
            bus,
            exports,
            portal,
            host,
            labels,
            more_label,
            unknown_label,
            values,
            graphics: Some(rx),
            size,
            startup_token,
            settings_token: None,
        },
        Options {
            app_id: APP_ID,
            title: TITLE,
            size,
            map: true,
            material: true,
            require_material: None,
        },
        start,
    )
}

fn main() {
    let token = std::env::var("XDG_ACTIVATION_TOKEN").ok();
    // SAFETY: single-threaded at startup, before the bus or graphics reader starts.
    unsafe {
        std::env::remove_var("XDG_ACTIVATION_TOKEN");
    }
    if let Err(e) = run(token) {
        eprintln!("nidara-about: {e}");
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nk::ViewState;
    use nk_platform::portal::Appearance;

    #[test]
    fn about_wraps_complete_values_beside_one_shared_key_column() {
        let exports = Exports::load(&Exports::root()).unwrap();
        let look = WindowLook::load(
            &exports,
            &Appearance {
                accent: [0., 136. / 255., 1.],
                dark: true,
                reduce_transparency: false,
                window_background: "tinted".into(),
                reduced_motion: true,
                font: "Inter 11".into(),
                text_scale: 1.5,
            },
        )
        .unwrap();
        let fonts = Arc::new(FontSet::discover_required().unwrap());
        let mut text = ParleyBackend::with_system_fonts(fonts.clone()).unwrap();
        let labels = [
            "Nom de l’appareil",
            "Processeur",
            "Mémoire",
            "Carte graphique",
            "Système d’exploitation",
            "Nidara Desktop",
        ]
        .map(str::to_owned);
        let graphics =
            "Advanced Micro Devices Radeon RX 5600 OEM and Radeon 5700 Series graphics adapter";
        let hostname = "nidaratestmachinewithanamewithoutanyordinarybreakpoints";
        let values = [
            hostname,
            "AMD Ryzen",
            "32 GB",
            graphics,
            "Arch Linux",
            "1.0",
        ]
        .map(str::to_owned);
        let mut host = AppWindow::new(
            look,
            Labels {
                show_sidebar: String::new(),
                hide_sidebar: String::new(),
                back: String::new(),
                forward: String::new(),
            },
            TITLE,
            Box::new(ParleyBackend::with_system_fonts(fonts).unwrap()),
            Glyphs::new(
                nk_icons::Icons::new("", &[], &nk_settings::exports::icon_reference()).unwrap(),
            ),
            true,
        )
        .single_page();
        let p = page(
            &host,
            &labels,
            &values,
            "Plus d’informations…",
            "Indisponible",
        );
        let mut pending = values.clone();
        pending[3] = "…".into();
        let pending = page(
            &host,
            &labels,
            &pending,
            "Plus d’informations…",
            "Indisponible",
        );
        let (width, height) = content_size(&mut host, &p, (0, 0), 1.25);
        let (_, pending_height) = content_size(&mut host, &pending, (0, 0), 1.25);
        assert_eq!(width, 508);
        assert!(height > pending_height);
        assert_eq!(
            content_size(&mut host, &p, (0, pending_height), 1.25),
            (width, pending_height)
        );
        let look = host.look();
        let mut state = ViewState::new(0);
        state.layout(
            &p.content,
            (508., f64::from(height)),
            1.25,
            look.tokens.with_types(&look.types),
            &mut text,
            Instant::now(),
        );
        let x = state.rect(&"about/value/0".into()).unwrap()[0];
        for i in 1..values.len() {
            assert_eq!(
                state.rect(&format!("about/value/{i}").into()).unwrap()[0],
                x
            );
        }
        let value = state.text().get(&"about/value/3".into()).unwrap();
        assert_eq!(value.shown, graphics);
        assert!(value.layout.lines().len() > 1);
        let device = state.text().get(&"about/value/0".into()).unwrap();
        assert_eq!(device.shown, hostname);
        assert!(device.layout.lines().len() > 1);
    }
}
