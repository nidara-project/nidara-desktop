// SPDX-License-Identifier: GPL-3.0-or-later
use super::model::*;
use nk::{Align, Ink, Node, Padding, Space, Type, Weight, WindowContent, WindowStyle, prelude::*};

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
    fn welcome(&self) -> Vec<Node> {
        vec![
            nk::Column::new(
                "hero",
                vec![
                    nk::Image::new("mark", "nidara-mark", self.look.frame.icon * 4.).into(),
                    nk::Label::new(
                        "welcome/title",
                        "Te damos la bienvenida a Nidara",
                        self.look.types.style(Type::Title1, Weight::Bold),
                    )
                    .wrap()
                    .into(),
                    nk::Label::new(
                        "welcome/hint",
                        "Prepara tu nuevo escritorio en unos pasos.",
                        self.style(Type::Body),
                    )
                    .ink(Ink::Secondary)
                    .into(),
                ],
            )
            .align(Align::Center)
            .gap(Space::S3)
            .padding(Padding::all(Space::S4))
            .into(),
            self.section(
                "locale",
                "Preferencias",
                vec![
                    self.row("language", "Idioma del sistema")
                        .leading(nk::Image::new(
                            "language/icon",
                            "nd-globe",
                            self.look.frame.icon,
                        ))
                        .trailing(nk::DropDown::new(
                            "language",
                            "Idioma",
                            "language",
                            LANGUAGES.iter().map(|s| s.to_string()).collect(),
                            self.model.language,
                        ))
                        .into(),
                ],
            ),
            self.section(
                "source",
                "Medio de instalación",
                vec![
                    self.row("media", "Nidara Live")
                        .subtitle(
                            "Paquetes incluidos para instalar sin conexión",
                            self.style(Type::Small),
                        )
                        .leading(nk::Image::new(
                            "media/icon",
                            "nd-drive-harddisk",
                            self.look.frame.icon,
                        ))
                        .into(),
                ],
            ),
        ]
    }
    fn region(&self) -> Vec<Node> {
        let (_, zone, keyboard) = REGIONS[self.model.region];
        vec![
            self.intro(
                "Región y teclado",
                "Al elegir un país cambian la zona horaria y la distribución del teclado.",
            ),
            self.section(
                "location",
                "Ubicación",
                vec![
                    self.row("country", "País")
                        .trailing(nk::DropDown::new(
                            "choose-region",
                            "País",
                            "choose-region",
                            REGIONS.iter().map(|r| r.0.into()).collect(),
                            self.model.region,
                        ))
                        .into(),
                    self.fact("zone", "Zona horaria", zone),
                ],
            ),
            self.section(
                "input",
                "Teclado",
                vec![self.fact("keyboard", "Distribución", keyboard)],
            ),
        ]
    }
    fn disk(&self) -> Vec<Node> {
        vec![
            self.intro(
                "Elige un disco",
                "Los discos son ficticios. La simulación utiliza el disco completo.",
            ),
            self.section(
                "target",
                "Discos disponibles",
                vec![
                    self.select(
                        "choose-disk",
                        "Discos",
                        DISKS
                            .iter()
                            .map(|(name, size)| {
                                nk::ListBoxOption::new(*name)
                                    .subtitle(*size)
                                    .icon("nd-drive-harddisk")
                            })
                            .collect(),
                        self.model.disk,
                    ),
                ],
            ),
            self.section(
                "storage",
                "Configuración",
                vec![
                    self.fact("fs", "Sistema de archivos", "Btrfs"),
                    self.row("encryption", "Cifrar el disco")
                        .trailing(nk::Switch::new(
                            "encryption",
                            "Cifrar el disco",
                            "encryption",
                            self.model.encrypted,
                        ))
                        .into(),
                ],
            ),
        ]
    }
    fn account(&self) -> Vec<Node> {
        let field = |id: &str, title: &str, text: &str| -> Node {
            self.row(id, title)
                .trailing(nk::Entry::new(id, title, id, text).width(self.look.frame.content / 3.))
                .into()
        };
        vec![self.intro("Tu cuenta","Prueba con datos ficticios. Los cambios se guardan solo mientras esta ventana esté abierta."),
             self.section("profile","Usuario",vec![field("name","Nombre completo",&self.model.name),field("username","Nombre de usuario",&self.model.username)]),
             self.section("machine","Equipo",vec![field("hostname","Nombre del equipo",&self.model.hostname)])]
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
        let (disk, size) = DISKS[m.disk];
        let (country, zone, keyboard) = REGIONS[m.region];
        vec![
            self.intro(
                "Revisa tus elecciones",
                "Puedes volver a cualquier paso. La simulación no escribe en el disco.",
            ),
            self.section(
                "review",
                "Instalación sin conexión",
                vec![
                    self.fact("target", "Destino", &format!("{disk} · {size}")),
                    self.fact(
                        "filesystem",
                        "Disco completo",
                        if m.encrypted {
                            "Btrfs cifrado"
                        } else {
                            "Btrfs"
                        },
                    ),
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
                    self.fact("keyboard", "Teclado", keyboard),
                    self.fact(
                        "user",
                        "Cuenta",
                        &format!("{} · {}@{}", m.name, m.username, m.hostname),
                    ),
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
            self.section("phases", DISKS[self.model.disk].0, rows),
        ]
    }
}

pub fn view(look: &WindowStyle, model: &Model) -> WindowContent {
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
        .selected(*step == model.step)
    });
    let body = match model.step {
        Welcome => p.welcome(),
        Region => p.region(),
        Disk => p.disk(),
        Account => p.account(),
        System => p.system(),
        Summary => p.summary(),
        Run => p.run(),
    };
    let (label, action) = match model.step {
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
            .appearance(nk::ButtonAppearance::Default),
        );
    let body = nk::Column::new(format!("body/{}", model.step.info().0), body)
        .gap(nk::Section::SPACING)
        .padding(Padding::all(Space::S6))
        .centered_width(look.frame.content);
    WindowContent {
        sidebar: nk::SidebarList::new("steps").entries(nav).into(),
        content: nk::Column::new(
            "page",
            vec![
                nk::Scroll::new(format!("scroll/{i}"), body).grow().into(),
                footer.into(),
            ],
        )
        .into(),
        title: format!("{} · Simulación", model.step.info().1),
        can_back: i > 0,
        can_forward: i + 1 < STEPS.len(),
    }
}
