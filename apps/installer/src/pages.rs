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
    fn detection(&self) -> Node {
        let m = self.model;
        let label = |id: &str, text: &str| nk::Label::new(id, text, self.style(Type::Body));
        let button = |id: &str, text: &str| nk::Button::new(id, text, id, self.style(Type::Small));
        let mut line = Vec::new();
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
                if m.compact {
                    Space::S1
                } else if m.atlas.large() {
                    Space::S3
                } else {
                    Space::S2
                },
                Space::S3,
            ))
            .into()
        };
        let choice = |id: &str, title: &str, items: Vec<String>, selected: usize| -> Node {
            row(
                id,
                title,
                nk::DropDown::new(id, title, id, items, selected)
                    .width(if m.atlas.wide() {
                        ((m.atlas.room.0 - 2. * m.atlas.padding()) * 0.26).clamp(151., 410.)
                    } else {
                        170.
                    })
                    .into(),
            )
        };
        let title = self
            .intro(
                "Región y teclado",
                "Selecciona tu ubicación en el mapa o elige un país de la lista.",
            )
            .grow();
        let mut head = vec![title];
        if m.online {
            head.push(self.detection());
        }
        let header: Node = if m.atlas.wide() {
            nk::Row::new("region-intro", head)
                .align(nk::Align::Center)
                .gap(Space::S2)
                .into()
        } else {
            nk::Column::new("region-intro", head).into()
        };
        let sections = vec![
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
                    row(
                        "clock",
                        "Hora local",
                        nk::Label::new(
                            "time",
                            zone.time(jiff::Timestamp::now()),
                            self.style(Type::Body),
                        )
                        .ink(Ink::Secondary)
                        .into(),
                    ),
                ],
            ),
            self.section(
                "input",
                "Teclado",
                vec![
                    choice(
                        "layout",
                        "Distribución",
                        KEYBOARDS.iter().map(|k| k.name.into()).collect(),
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
                    .placeholder("Escribe aquí para probar tu teclado…")
                    .margin_resolved(5., 12., 7., 12.)
                    .into(),
                ],
            ),
        ];
        let settings: Node = if m.atlas.wide() {
            nk::Row::new(
                "regional-settings",
                sections
                    .into_iter()
                    .enumerate()
                    .map(|(i, n)| nk::Column::new(format!("wrap/{i}"), vec![n]).grow().into())
                    .collect(),
            )
            .gap(if m.atlas.large() {
                Space::S8
            } else {
                Space::S5
            })
            .into()
        } else {
            nk::Column::new("regional-settings", sections)
                .gap(Space::S3)
                .into()
        };
        vec![
            header,
            m.atlas.view(self.look, (m.region, m.zone)),
            settings,
        ]
    }
}

pub fn decorate(look: &WindowStyle, model: &Model, page: &mut WindowContent) {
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
        .enabled(!model.scanning() && model.review != Review::Confirm && model.available(*step))
        .selected(*step == model.step)
    });
    let welcome = model.step == Welcome;
    let run = model.step == Run;
    page.sidebar = nk::SidebarList::new("steps").entries(nav).into();
    if welcome {
        page.title.clear();
    }
    page.can_back = i > 0 && !run;
    page.can_forward = !welcome
        && model.review != Review::Confirm
        && model.forward().is_some_and(|s| model.available(s));
}

pub fn content(look: &WindowStyle, model: &Model, mark: &nk_icons::Icon) -> Node {
    use Step::*;
    let p = Page { look, model };
    let welcome = model.step == Welcome;
    let run = model.step == Run;
    let visible = match model.step {
        Welcome => "deck/welcome",
        Run => "deck/run",
        _ => "deck/steps",
    };
    let first = if welcome {
        nk::DeckPage::new(
            "deck/welcome",
            super::welcome::content(look, model, mark).grow(),
        )
    } else {
        nk::DeckPage::lazy("deck/welcome")
    };
    let rest = if !welcome && !run {
        nk::DeckPage::new("deck/steps", p.steps(mark).grow())
    } else {
        nk::DeckPage::lazy("deck/steps")
    };
    let installation = if run {
        nk::DeckPage::new("deck/run", super::installation::view(look, model, mark))
    } else {
        nk::DeckPage::lazy("deck/run")
    };
    nk::PageDeck::new("installer", visible, vec![first, rest, installation]).into()
}

impl Page<'_> {
    fn steps(&self, mark: &nk_icons::Icon) -> nk::Column {
        use Step::*;
        let p = self;
        let model = self.model;
        let look = self.look;
        let i = model.step.index();
        let body = match model.step {
            Welcome => unreachable!("welcome has its own page"),
            Region => p.region(),
            Disk => super::disk::view(look, &model.storage, model.room),
            Account => super::account::view(
                look,
                &model.account,
                model.room,
                model.compact,
                model.storage.encrypted,
            ),
            System => super::system::view(look, &model.system, model.room, model.compact),
            Summary => super::summary::view(look, model, mark),
            Run => unreachable!("installation has its own page"),
        };
        let (label, action) = match model.step {
            Summary if model.verifying => ("Comprobando destino…", "next"),
            Summary if model.review == Review::Details => ("Volver al resumen", "details"),
            Summary if model.qemu => ("Instalar Nidara", "next"),
            Summary => ("Simular instalación", "next"),
            _ if model.review == Review::Editing => ("Volver al resumen", "next"),

            _ => ("Continuar", "next"),
        };
        let footer = nk::ActionBar::new("commands", "Navegación")
            .start(
                nk::Button::new("back", "Atrás", "back", p.style(Type::Body))
                    .enabled(i > 0 && !model.scanning()),
            )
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
                .enabled(
                    !model.scanning() && model.forward().is_none_or(|step| model.available(step)),
                )
                .appearance(
                    if model.step == Summary
                        && model.destructive()
                        && model.review == Review::Overview
                    {
                        nk::ButtonAppearance::Destructive
                    } else {
                        nk::ButtonAppearance::Default
                    },
                ),
            );
        let body = nk::Column::new(format!("body/{}", model.step.info().0), body);
        let room = model.room;
        // A form stands in the middle of the page and grows with the room; it scrolls only
        // once the window is too short for it.
        let form = |key: &str, body: nk::Column, width: f64, gap: Space, padding: Space| {
            nk::Column::new(
                key,
                vec![
                    body.gap(gap)
                        .padding(Padding::symmetric(padding, Space::S4))
                        .centered_width(width)
                        .into(),
                ],
            )
            .justify(nk::Justify::Center)
        };
        let large = |regular: Space, more: Space| if room.large() { more } else { regular };
        let body = if model.step == Summary {
            form(
                "summary-center",
                body,
                room.scale(632., 800.),
                if model.compact {
                    Space::S2
                } else {
                    large(Space::S3, Space::S4)
                },
                if model.compact { Space::S3 } else { Space::S6 },
            )
        } else if model.step == System {
            form(
                "system-center",
                body,
                room.scale(536., 680.),
                if model.compact {
                    Space::S4
                } else {
                    large(Space::S6, Space::S8)
                },
                Space::S4,
            )
        } else if model.step == Account {
            form(
                "account-center",
                body.align(nk::Align::Center),
                room.scale(402., 500.),
                if model.compact {
                    Space::S1
                } else {
                    large(Space::S2, Space::S3)
                },
                if model.account.expanded {
                    Space::S2
                } else {
                    Space::S6
                },
            )
        } else if model.step == Disk {
            let pad = room.padding();
            let top = if room.large() { 38. } else { 12. };
            let gap = if !room.large()
                && model
                    .storage
                    .plan()
                    .is_some_and(|p| p.mode == super::disk::Mode::Manual)
            {
                Space::S2
            } else {
                room.gap()
            };
            body.gap(gap).margin_resolved(top, pad, 10., pad)
        } else if model.step == Region {
            let pad = model.atlas.padding();
            let top = if model.atlas.large() { 42. } else { 14. };
            body.gap(if model.atlas.large() {
                Space::S8
            } else {
                Space::S4
            })
            .margin_resolved(top, pad, 12., pad)
        } else {
            body.gap(nk::Section::SPACING)
                .padding(Padding::all(Space::S6))
                .centered_width(look.frame.content)
        };
        let centred = matches!(model.step, Summary | System | Account);
        let scroll = nk::Scroll::new(format!("scroll/{i}"), body);
        let scroll = if centred { scroll.fill() } else { scroll };
        let mut children = vec![scroll.grow().into()];
        if model.review != Review::Confirm {
            children.push(footer.into());
        }
        nk::Column::new("page", children)
    }
}
