// SPDX-License-Identifier: GPL-3.0-or-later
use nk::{
    Activated, Align, AppActivation, Button, Column, Image, Label, MenuSeparator, Node, Padding,
    Row, SinglePageModel, SinglePageOptions, Space, Type, Weight, WindowLook,
};
use nk_platform::exports::Exports;
use nk_settings::{bar, routing::ACTIVATION_ARG, system_info};
use std::sync::mpsc;
use zbus::blocking::Connection;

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
    bus: Connection,
    labels: Vec<String>,
    more_label: String,
    unknown_label: String,
    values: [String; 6],
    graphics: Option<mpsc::Receiver<String>>,
}

fn content(
    look: &WindowLook,
    labels: &[String],
    values: &[String],
    more: &str,
    unknown: &str,
) -> Node {
    let types = &look.types;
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
    Column::new("about/card", rows)
        .gap(Space::S4)
        .padding(Padding {
            bottom: Some(Space::S6),
            left: Some(Space::S6),
            right: Some(Space::S6),
            top: None,
        })
        .into()
}

impl About {
    fn new(bus: Connection, exports: &Exports) -> Result<Self, String> {
        let mut labels = KEYS
            .iter()
            .map(|key| exports.text(key).map(str::to_owned))
            .collect::<Result<Vec<_>, _>>()?;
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
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let _ = tx.send(system_info::graphics());
        });
        Ok(Self {
            bus,
            labels,
            more_label,
            unknown_label,
            values,
            graphics: Some(rx),
        })
    }
}

impl SinglePageModel for About {
    fn content(&self, look: &WindowLook) -> Node {
        content(
            look,
            &self.labels,
            &self.values,
            &self.more_label,
            &self.unknown_label,
        )
    }

    fn activate(&mut self, action: Activated, activation: &mut AppActivation<'_>) -> bool {
        if action.action == MORE {
            let bus = self.bus.clone();
            activation.request("nidara-settings", move |token| open_settings(bus, token));
        }
        false
    }

    fn poll(&mut self) -> bool {
        let Some(rx) = &self.graphics else {
            return false;
        };
        self.values[3] = match rx.try_recv() {
            Ok(value) => value,
            Err(mpsc::TryRecvError::Disconnected) => String::new(),
            Err(mpsc::TryRecvError::Empty) => return false,
        };
        self.graphics = None;
        true
    }
}

fn open_settings(bus: Connection, token: Option<String>) {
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

fn run(startup_token: Option<String>) -> Result<(), String> {
    let bus = Connection::session().map_err(|e| e.to_string())?;
    match bus.request_name_with_flags(
        "org.nidara.About",
        zbus::fdo::RequestNameFlags::DoNotQueue.into(),
    ) {
        Ok(zbus::fdo::RequestNameReply::PrimaryOwner) => {}
        Ok(_) | Err(zbus::Error::NameTaken) => return Ok(()),
        Err(e) => return Err(e.to_string()),
    }
    let mark_path = bar::mark_path();
    let mark = std::fs::read(&mark_path).map_err(|e| format!("{}: {e}", mark_path.display()))?;
    nk::run_single_page(
        SinglePageOptions::fit_content(APP_ID, TITLE, CARD_WIDTH, Space::S6)
            .band_title("")
            .glyph(bar::MARK, &mark)
            .session_bus(&bus)
            .startup_activation(startup_token),
        |exports| About::new(bus.clone(), exports),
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
    use nk::{AppWindow, Glyphs, Labels, ViewState};
    use nk_platform::portal::Appearance;
    use nk_text::{FontSet, ParleyBackend};
    use std::{sync::Arc, time::Instant};

    #[test]
    fn about_wraps_complete_values_beside_one_shared_key_column() {
        let exports = Exports::load(&Exports::root()).unwrap();
        let look = nk::WindowLook::load(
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
        let p = content(
            host.look(),
            &labels,
            &values,
            "Plus d’informations…",
            "Indisponible",
        );
        let mut pending = values.clone();
        pending[3] = "…".into();
        let pending = content(
            host.look(),
            &labels,
            &pending,
            "Plus d’informations…",
            "Indisponible",
        );
        let (width, height) = host.single_page_size(&p, CARD_WIDTH, Space::S6, (0, 0), 1.25);
        let (_, pending_height) =
            host.single_page_size(&pending, CARD_WIDTH, Space::S6, (0, 0), 1.25);
        assert_eq!(width, 508);
        assert!(height > pending_height);
        assert_eq!(
            host.single_page_size(&p, CARD_WIDTH, Space::S6, (0, pending_height), 1.25),
            (width, pending_height)
        );
        let look = host.look();
        let mut state = ViewState::new(0);
        state.layout(
            &p,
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
