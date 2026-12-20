// SPDX-License-Identifier: GPL-3.0-or-later
use super::region::*;
use super::{atlas, location::Detection, model::*};
use nk::{Ink, Node, Padding, Space, Type, Weight, WindowContent, WindowStyle, prelude::*};

struct Page<'a> {
    look: &'a WindowStyle,
    model: &'a Model,
}
impl Page<'_> {
    fn style(&self, size: Type) -> nk_text::TextStyle {
        self.look.types.style(size, Weight::Regular)
    }
    fn intro(&self, title: &str, hint: &str) -> Node {
        nk::Column::new(
            "intro",
            vec![
                nk::Label::new(
                    "heading",
                    title,
                    self.look.types.style(Type::Title1, Weight::Bold),
                )
                .wrap()
                .into(),
                nk::Label::new("hint", hint, self.style(Type::Body))
                    .ink(Ink::Secondary)
                    .wrap()
                    .into(),
            ],
        )
        .gap(Space::S2)
        .into()
    }
    fn section(&self, id: &str, title: &str, rows: Vec<Node>) -> Node {
        nk::Section::new(
            format!("{id}/section"),
            nk::Label::new(
                format!("{id}/label"),
                title,
                self.look.types.style(Type::Small, Weight::Semibold),
            ),
            nk::Group::new(
                format!("{id}/group"),
                nk::Column::new(format!("{id}/rows"), rows),
            ),
        )
        .into()
    }
    fn row(&self, id: &str, label: &str) -> nk::ListRow {
        nk::ListRow::new(format!("row/{id}"), label, self.style(Type::Body))
    }
    fn fact(&self, id: &str, label: &str, value: &str) -> Node {
        self.row(id, label)
            .trailing(
                nk::Label::new(format!("value/{id}"), value, self.style(Type::Body))
                    .ink(Ink::Secondary)
                    .lines(1),
            )
            .into()
    }
    fn select(
        &self,
        id: &str,
        title: &str,
        options: Vec<nk::ListBoxOption>,
        selected: usize,
    ) -> Node {
        nk::ListBox::new(id, title, id, options, self.style(Type::Body))
            .subtitle_style(self.style(Type::Small))
            .selected(Some(selected))
            .into()
    }
    fn local_time(&self, zone: &Zone) -> Node {
        let m = self.model;
        let label = |id: &str, text: &str| nk::Label::new(id, text, self.style(Type::Body));
        let button = |id: &str, text: &str| nk::Button::new(id, text, id, self.style(Type::Small));
        let mut line = vec![
            label("clock-label", "Hora local").into(),
            label("time", &zone.time(jiff::Timestamp::now()))
                .ink(Ink::Secondary)
                .grow()
                .into(),
        ];
        if m.online {
            match m.detection {
                Detection::Idle => line.push(
                    button("detect", "Detectar mi ubicación")
                        .tooltip("Consulta la zona horaria aproximada por IP en geoip.kde.org")
                        .into(),
                ),
                Detection::Waiting => line.push(button("dismiss", "Cancelar detección").into()),
                Detection::Failed => {
                    line.push(label("failed", "Sin resultado").ink(Ink::Secondary).into());
                    line.push(button("detect", "Reintentar").into());
                }
                Detection::Suggest(p) => {
                    line = vec![
                        label("suggestion", &format!("Sugerencia · {}", atlas::name(p)))
                            .wrap()
                            .grow()
                            .into(),
                        button("dismiss", "Descartar").into(),
                        button("accept", "Usar")
                            .appearance(nk::ButtonAppearance::Default)
                            .into(),
                    ];
                }
            }
        }
        nk::Row::new("clock", line)
            .align(nk::Align::Center)
            .gap(Space::S3)
            .padding(Padding::symmetric(Space::S1, Space::S3))
            .into()
    }
    fn region(&self) -> Vec<Node> {
        let m = self.model;
        if let Some(level) = m.zoom.last() {
            let places = level.places();
            let count = places.len();
            return vec![
                self.intro(
                    "Elige tu zona horaria",
                    "Pulsa un número para ampliar el grupo o un punto para elegir la zona.",
                ),
                nk::Column::new(
                    "atlas-center",
                    vec![
                        level.draw(self.look, (m.region, m.zone)),
                        nk::Label::new(
                            "scale",
                            format!("{count} zonas · Nivel {}", m.zoom.len()),
                            self.style(Type::Small),
                        )
                        .ink(Ink::Secondary)
                        .into(),
                        nk::DropDown::new(
                            "zone-list",
                            "Zonas de este grupo",
                            "zone-list",
                            std::iter::once("Elegir de la lista".to_string())
                                .chain(places.into_iter().map(atlas::name))
                                .collect(),
                            0,
                        )
                        .width(260.)
                        .into(),
                    ],
                )
                .align(nk::Align::Center)
                .gap(Space::S3)
                .into(),
            ];
        }
        let c = &COUNTRIES[m.region];
        let zone = &c.zones[m.zone];
        let row = |id: &str, title: &str, end: Node| -> Node {
            nk::Row::new(
                format!("row/{id}"),
                vec![
                    nk::Label::new(format!("label/{id}"), title, self.style(Type::Body))
                        .grow()
                        .into(),
                    end,
                ],
            )
            .align(nk::Align::Center)
            .padding(Padding::symmetric(
                if m.compact { Space::S1 } else { Space::S2 },
                Space::S3,
            ))
            .into()
        };
        let choice = |id: &str, title: &str, items: Vec<String>, selected: usize| -> Node {
            row(
                id,
                title,
                nk::DropDown::new(id, title, id, items, selected)
                    .width(206.)
                    .into(),
            )
        };
        let header = nk::Column::new(
            "region-intro",
            vec![
                nk::Overlay::new(
                    "map-tools",
                    nk::Row::new("map-room", vec![map(zone, m.compact)])
                        .padding(Padding::symmetric(Space::S1, Space::S10)),
                )
                .layer(
                    nk::Align::End,
                    nk::Align::Start,
                    Padding::default(),
                    nk::Button::with_child(
                        "open-map",
                        "Ampliar mapa",
                        "open-map",
                        nk::Row::new(
                            "zoom-icon",
                            vec![
                                nk::Image::new("zoom-glyph", "nd-zoom-in", self.look.frame.icon)
                                    .into(),
                            ],
                        )
                        .align(nk::Align::Center)
                        .justify(nk::Justify::Center),
                    )
                    .width(32.)
                    .height(32.)
                    .tooltip("Ampliar mapa"),
                )
                .into(),
                nk::Label::new(
                    "heading",
                    "Región y teclado",
                    self.look.types.style(Type::Title1, Weight::Bold),
                )
                .into(),
                nk::Label::new(
                    "hint",
                    "Elige dónde estás y cómo quieres escribir.",
                    self.style(Type::Body),
                )
                .ink(Ink::Secondary)
                .wrap()
                .into(),
            ],
        )
        .align(nk::Align::Center)
        .gap(Space::S1);
        vec![
            header.into(),
            self.section(
                "location",
                "Ubicación",
                vec![
                    choice(
                        "choose-region",
                        "País o región",
                        COUNTRIES.iter().map(|c| c.name.into()).collect(),
                        m.region,
                    ),
                    choice(
                        "choose-zone",
                        "Zona horaria",
                        c.zones.iter().map(Zone::label).collect(),
                        m.zone,
                    ),
                    self.local_time(zone),
                ],
            ),
            self.section(
                "input",
                "Teclado",
                vec![
                    choice(
                        "layout",
                        "Distribución",
                        KEYBOARDS.iter().map(|k| k.1.into()).collect(),
                        m.keyboard,
                    ),
                    choice(
                        "variant",
                        "Variante",
                        variants(m.keyboard).iter().map(|s| s.to_string()).collect(),
                        m.variant,
                    ),
                    nk::Entry::new(
                        "try-keyboard",
                        "Prueba del teclado",
                        "try-keyboard",
                        &m.sample_text,
                    )
                    .bare()
                    .placeholder("Escribe aquí para probar tu teclado…")
                    .margin_resolved(5., 12., 7., 12.)
                    .into(),
                ],
            ),
        ]
    }
    fn system(&self) -> Vec<Node> {
        vec![
            self.intro("Sistema", "Elige el núcleo que usará Nidara al arrancar."),
            self.section(
                "linux",
                "Núcleo",
                vec![
                    self.select(
                        "kernel",
                        "Núcleo",
                        KERNELS
                            .iter()
                            .map(|(k, desc)| nk::ListBoxOption::new(*k).subtitle(*desc))
                            .collect(),
                        self.model.kernel,
                    ),
                ],
            ),
            self.section(
                "gpu",
                "Gráficos",
                vec![self.fact("driver", "AMD Radeon", "Mesa")],
            ),
        ]
    }
    fn summary(&self) -> Vec<Node> {
        let m = self.model;
        let plan = m.storage.plan().expect("summary requires a disk plan");
        let disk = plan.drive;
        let country = COUNTRIES[m.region].name;
        let zone = COUNTRIES[m.region].zones[m.zone].id;
        let keyboard = format!(
            "{} · {}",
            KEYBOARDS[m.keyboard].1,
            variants(m.keyboard)[m.variant]
        );
        vec![
            self.intro(
                "Revisa tus elecciones",
                "Puedes volver a cualquier paso. La simulación no escribe en el disco.",
            ),
            self.section(
                "review",
                "Instalación sin conexión",
                vec![
                    self.fact(
                        "target",
                        "Destino",
                        &format!("{} · {}", disk.name, disk.path),
                    ),
                    self.fact(
                        "allocation",
                        &plan.mode.label(disk),
                        &format!("{} para Nidara", super::disk::size(plan.volume)),
                    ),
                    self.fact("filesystem", "Sistema de archivos", &m.storage.filesystem()),
                    nk::Label::new("impact", plan.message, self.style(Type::Small))
                        .ink(if plan.erased {
                            Ink::Warning
                        } else {
                            Ink::Secondary
                        })
                        .wrap()
                        .margin_resolved(8., 12., 8., 12.)
                        .into(),
                    self.fact(
                        "system",
                        "Sistema",
                        &format!("{} · Mesa", KERNELS[m.kernel].0),
                    ),
                ],
            ),
            self.section(
                "personal",
                "Preferencias",
                vec![
                    self.fact(
                        "language",
                        "Idioma y país",
                        &format!("{} · {country}", LANGUAGES[m.language]),
                    ),
                    self.fact("zone", "Zona horaria", zone),
                    self.fact("keyboard", "Teclado", &keyboard),
                    self.fact("user", "Cuenta", &m.account.summary()),
                ],
            ),
        ]
    }
    fn run(&self) -> Vec<Node> {
        let percent = self.model.progress;
        let phase = usize::from(percent) * PHASES.len() / 100;
        let complete = percent == 100;
        let thickness = self.look.tokens.spacing.px(Space::S2);
        let progress = nk::ProgressBar {
            value: f64::from(percent) / 100.,
            thickness,
            ink: self
                .look
                .tokens
                .look
                .accent
                .components
                .map(|v| (v * 255.).round() as u8),
        };
        let rows = PHASES
            .iter()
            .enumerate()
            .map(|(i, title)| {
                self.fact(
                    &format!("phase/{i}"),
                    title,
                    if i < phase {
                        "Completado"
                    } else if i == phase {
                        "En curso"
                    } else {
                        "Pendiente"
                    },
                )
            })
            .collect();
        vec![
            self.intro(
                if complete {
                    "Simulación completada"
                } else {
                    "Simulando la instalación"
                },
                "El equipo y sus archivos permanecen intactos.",
            ),
            nk::Column::new(
                "progress",
                vec![
                    nk::Label::new(
                        "percent",
                        format!("{percent} %"),
                        self.look.types.style(Type::Title2, Weight::Semibold),
                    )
                    .into(),
                    progress.node("bar").height(thickness),
                ],
            )
            .gap(Space::S2)
            .into(),
            self.section(
                "phases",
                self.model
                    .storage
                    .drive()
                    .expect("simulation requires a disk")
                    .name,
                rows,
            ),
        ]
    }
}

pub fn view(look: &WindowStyle, model: &Model, mark: &nk_icons::Icon) -> WindowContent {
    use Step::*;
    let p = Page { look, model };
    let i = model.step.index();
    let nav = STEPS.iter().map(|step| {
        let (key, title, icon) = step.info();
        nk::SidebarEntry::new(
            format!("steps/{key}"),
            title,
            icon,
            key,
            p.style(Type::Body),
            look.frame.icon,
        )
        .enabled(model.available(*step))
        .selected(*step == model.step)
    });
    let welcome = model.step == Welcome;
    let (visible, first, rest) = if welcome {
        (
            "deck/welcome",
            nk::DeckPage::new(
                "deck/welcome",
                super::welcome::content(look, model, mark).grow(),
            ),
            nk::DeckPage::lazy("deck/steps"),
        )
    } else {
        (
            "deck/steps",
            nk::DeckPage::lazy("deck/welcome"),
            nk::DeckPage::new("deck/steps", p.steps().grow()),
        )
    };
    WindowContent {
        sidebar: nk::SidebarList::new("steps").entries(nav).into(),
        content: nk::PageDeck::new("installer", visible, vec![first, rest]).into(),
        title: if welcome {
            String::new()
        } else {
            "Instalar Nidara · Simulación".into()
        },
        can_back: i > 0,
        can_forward: !welcome && STEPS.get(i + 1).is_some_and(|s| model.available(*s)),
    }
}

impl Page<'_> {
    fn steps(&self) -> nk::Column {
        use Step::*;
        let p = self;
        let model = self.model;
        let look = self.look;
        let i = model.step.index();
        let body = match model.step {
            Welcome => unreachable!("welcome has its own page"),
            Region => p.region(),
            Disk => super::disk::view(look, &model.storage, model.compact),
            Account => {
                super::account::view(look, &model.account, model.compact, model.storage.encrypted)
            }
            System => p.system(),
            Summary => p.summary(),
            Run => p.run(),
        };
        let (label, action) = match model.step {
            Region if !model.zoom.is_empty() => ("Cerrar mapa", "close-map"),
            Summary => ("Simular instalación", "next"),
            Run if model.progress == 100 => ("Volver al inicio", "welcome"),
            Run => ("Repetir", "repeat"),
            _ => ("Continuar", "next"),
        };
        let footer = nk::ActionBar::new("commands", "Navegación")
            .start(nk::Button::new("back", "Atrás", "back", p.style(Type::Body)).enabled(i > 0))
            .center(
                nk::Label::new(
                    "counter",
                    format!("{} de {}", i + 1, STEPS.len()),
                    p.style(Type::Small),
                )
                .ink(Ink::Secondary),
            )
            .end(
                nk::Button::new(
                    "continue",
                    label,
                    action,
                    look.types.style(Type::Body, Weight::Medium),
                )
                .enabled(STEPS.get(i + 1).is_none_or(|step| model.available(*step)))
                .appearance(nk::ButtonAppearance::Default),
            );
        let body = nk::Column::new(format!("body/{}", model.step.info().0), body);
        let body = if model.step == Account {
            let padding = if model.account.expanded {
                Space::S2
            } else if model.compact || model.storage.encrypted {
                Space::S6
            } else {
                Space::S10
            };
            nk::Column::new(
                "account-center",
                vec![
                    body.align(nk::Align::Center)
                        .gap(if model.compact { Space::S1 } else { Space::S2 })
                        .padding(Padding::symmetric(padding, Space::S4))
                        .margin_resolved(if model.account.expanded { 0. } else { 30. }, 0., 0., 0.)
                        .centered_width(402.)
                        .into(),
                ],
            )
        } else if model.step == Disk {
            let gap = if model.compact { Space::S2 } else { Space::S3 };
            nk::Column::new(
                "disk-center",
                vec![
                    body.gap(gap)
                        .padding(Padding::symmetric(
                            if model.storage.selected.is_none() {
                                Space::S10
                            } else {
                                gap
                            },
                            Space::S4,
                        ))
                        .centered_width(770.)
                        .into(),
                ],
            )
        } else if model.step == Region {
            nk::Column::new(
                "region-center",
                vec![
                    body.gap(if model.compact { Space::S1 } else { Space::S3 })
                        .padding(Padding::symmetric(Space::S2, Space::S4))
                        .centered_width(632.)
                        .into(),
                ],
            )
        } else {
            body.gap(nk::Section::SPACING)
                .padding(Padding::all(Space::S6))
                .centered_width(look.frame.content)
        };
        nk::Column::new(
            "page",
            vec![
                nk::Scroll::new(format!("scroll/{i}"), body).grow().into(),
                footer.into(),
            ],
        )
    }
}
