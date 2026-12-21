// SPDX-License-Identifier: GPL-3.0-or-later
//! A real installation always requires explicit confirmation.
use super::{
    disk::{self, Mode, size},
    model::*,
    region::*,
    welcome,
};
use nk::{Align, Ink, Node, Space, Type, Value, Weight, WindowStyle, prelude::*};

pub fn view(look: &WindowStyle, m: &Model, mark: &nk_icons::Icon) -> Vec<Node> {
    let plan = m.storage.plan().expect("summary requires a disk plan");
    let install = m
        .install_plan(&plan)
        .expect("review requires validated choices");
    if m.review == Review::Details {
        return details(look, m, &plan, &install);
    }
    let drive = plan.drive;
    let title = format!("{} · {}", drive.name, size(drive.size));
    let body = look.types.style(Type::Body, Weight::Regular);
    let small = look.types.style(Type::Small, Weight::Regular);
    let heading = look.types.style(Type::Title1, Weight::Semibold);
    let compact = m.compact;
    if m.review == Review::Confirm {
        let question = match (m.live, plan.erased) {
            (true, true) => "¿Borrar el disco e instalar Nidara?",
            (true, false) => "¿Instalar Nidara?",
            (false, _) => "¿Simular el borrado del disco?",
        };
        return vec![
            nk::Column::new(
                "confirm-panel",
                vec![
                    nk::Image::new("warning", "nd-dialog-warning", m.room.scale(48., 64.)).into(),
                    nk::Label::new("question", question, heading).wrap().into(),
                    nk::Label::new(
                        "device",
                        format!("{title} · {}", drive.target.path),
                        body.clone(),
                    )
                    .into(),
                    nk::Label::new("impact", plan.message, body.clone())
                        .wrap()
                        .into(),
                    nk::Label::new(
                        "simulation",
                        if m.live && plan.erased {
                            "Haz antes una copia de lo que quieras guardar. Esta acción no se puede deshacer."
                        } else if m.live {
                            "La instalación empezará en cuanto confirmes."
                        } else {
                            "Esta simulación no modifica ningún disco."
                        },
                        small,
                    )
                    .ink(Ink::Secondary)
                    .wrap()
                    .into(),
                    nk::Row::new(
                        "decide",
                        vec![
                            nk::Button::new(
                                "cancel-erase",
                                "Cancelar",
                                "cancel-erase",
                                body.clone(),
                            )
                            .into(),
                            nk::Button::new(
                                "confirm-erase",
                                match (m.live, plan.erased) {
                                    (true, true) => "Borrar e instalar",
                                    (true, false) => "Instalar",
                                    (false, _) => "Simular borrado",
                                },
                                "confirm-erase",
                                body,
                            )
                            .appearance(if plan.erased {
                                nk::ButtonAppearance::Destructive
                            } else {
                                nk::ButtonAppearance::Default
                            })
                            .into(),
                        ],
                    )
                    .gap(Space::S3)
                    .justify(nk::Justify::Center)
                    .into(),
                ],
            )
            .align(Align::Center)
            .gap(Space::S4)
            .into(),
        ];
    }
    let edit = |step: Step| {
        let (key, title, _) = step.info();
        nk::Button::new(format!("edit-{key}"), "Editar", "edit", small.clone())
            .value(Value::Index(step.index()))
            .tooltip(format!("Editar {title}"))
    };
    let hero = nk::Column::new(
        "review-heading",
        vec![
            welcome::logo(
                look,
                mark,
                if compact { 38. } else { m.room.scale(50., 64.) },
                1.,
            )
            .into(),
            nk::Label::new("heading", "Todo listo para instalar Nidara", heading)
                .wrap()
                .into(),
            nk::Label::new(
                "intro",
                "Revisa la configuración antes de comenzar la instalación.",
                body.clone(),
            )
            .ink(Ink::Secondary)
            .wrap()
            .into(),
        ],
    )
    .gap(if compact { Space::S1 } else { Space::S2 })
    .align(Align::Center);
    let fs = disk::filesystem(install.encrypted);
    let subtitle = format!(
        "{} · {fs}{}",
        disk::mode_label(install.mode, drive),
        if install.encrypted {
            ""
        } else {
            " · Sin cifrado"
        }
    );
    let target = nk::ListRow::new(
        "target",
        title,
        look.types.style(Type::Body, Weight::Semibold),
    )
    .leading(disk::drive_icon("device-icon"))
    .subtitle(subtitle, small.clone())
    .trailing(edit(Step::Disk));
    let impact = nk::Row::new(
        "impact-row",
        vec![
            nk::Image::new(
                "impact-icon",
                if plan.erased {
                    "nd-dialog-warning"
                } else {
                    "nd-dialog-information"
                },
                18.,
            )
            .into(),
            nk::Label::new("impact", &plan.message, body.clone())
                .ink(if plan.erased && look.dark {
                    Ink::Danger
                } else {
                    Ink::Primary
                })
                .wrap()
                .grow()
                .into(),
        ],
    )
    .gap(Space::S2)
    .align(Align::Center);
    let distribution = nk::Column::new(
        "distribution",
        vec![
            disk::allocation(look, &m.storage, compact, &plan),
            impact.into(),
        ],
    )
    .gap(if compact { Space::S2 } else { Space::S3 })
    .margin_resolved(0., 16., 12., 16.);
    let disk_card = nk::Group::new(
        "destination",
        nk::Column::new("disk-content", vec![target.into(), distribution.into()]),
    );
    let country = &COUNTRIES[m.region];
    let zone = &country.zones[m.zone];
    let row = |step: Step, text: String| -> Node {
        let (key, label, icon) = step.info();
        nk::ListRow::new(format!("row/{key}"), label, body.clone())
            .leading(nk::Image::new(format!("icon/{key}"), icon, 20.))
            .trailing(
                nk::Row::new(
                    format!("choice/{key}"),
                    vec![
                        nk::Label::new(format!("value/{key}"), text, body.clone())
                            .ink(Ink::Secondary)
                            .lines(1)
                            .into(),
                        edit(step).into(),
                    ],
                )
                .align(Align::Center)
                .gap(Space::S2),
            )
            .into()
    };
    let preferences = nk::Group::new(
        "preferences",
        nk::Column::new(
            "choices",
            vec![
                row(
                    Step::Region,
                    format!(
                        "{} · {} · {}",
                        country.name,
                        LANGUAGES[m.language],
                        zone.label()
                    ),
                ),
                row(
                    Step::Account,
                    super::account::summary(&install.full_name, &install.username),
                ),
                row(Step::System, m.system.summary(&install)),
            ],
        ),
    );
    let label = "Detalles de la instalación";
    let toggle = nk::Button::with_child(
        "details",
        label,
        "details",
        nk::Row::new(
            "details-face",
            vec![
                nk::Image::new("arrow", "nd-pan-end", 14.).into(),
                nk::Label::new("details-title", label, body)
                    .ink(Ink::Secondary)
                    .into(),
            ],
        )
        .align(Align::Center)
        .gap(Space::S1),
    )
    .height(32.);
    vec![
        hero.into(),
        disk_card.into(),
        preferences.into(),
        nk::Row::new("disclosure", vec![toggle.into()])
            .justify(nk::Justify::Center)
            .into(),
    ]
}

fn details(
    look: &WindowStyle,
    m: &Model,
    plan: &disk::Plan,
    install: &nidara_installer::InstallPlan,
) -> Vec<Node> {
    let small = look.types.style(Type::Small, Weight::Regular);
    let efi = format!(
        "Nueva · {} MiB · /boot{}",
        nidara_installer::ESP_MIB,
        if install.mode == Mode::Alongside {
            " · La actual se conserva"
        } else {
            ""
        }
    );
    let values = [
        (
            "Origen",
            "Repositorio local de la ISO · Sin conexión".to_string(),
        ),
        ("Unidad", install.target.path.clone()),
        ("Espacio para Nidara", disk::capacity(plan.root_bytes)),
        ("Partición EFI", efi),
        ("Raíz (/)", disk::filesystem(install.encrypted).into()),
        ("Gestor de arranque", "systemd-boot".into()),
        ("Intercambio", "zram · zstd".into()),
        (
            "Paquetes destacados",
            "nidara-desktop · yay · base-devel".into(),
        ),
        ("Núcleo y gráficos", m.system.summary(install)),
        ("Zona horaria", install.timezone.into()),
        (
            "Configuración regional",
            format!("{}.UTF-8", install.locale),
        ),
        (
            "Teclado",
            format!(
                "{} · {}",
                KEYBOARDS[m.keyboard].name,
                variants(m.keyboard)[m.variant]
            ),
        ),
        ("Teclado de consola", install.keyboard.console.into()),
        ("Nombre del equipo", install.hostname.clone()),
    ];

    let rows = values
        .into_iter()
        .enumerate()
        .map(|(i, (key, value))| {
            nk::Row::new(
                format!("fact/{i}"),
                vec![
                    nk::Label::new(format!("fact-key/{i}"), key, small.clone())
                        .grow()
                        .into(),
                    nk::Label::new(format!("fact-value/{i}"), value, small.clone())
                        .ink(Ink::Secondary)
                        .wrap()
                        .into(),
                ],
            )
            .align(Align::Center)
            .gap(Space::S2)
            .into()
        })
        .collect();
    vec![
        nk::Row::new(
            "detail-header",
            vec![
                nk::Label::new(
                    "detail-title",
                    "Detalles de la instalación",
                    look.types.style(Type::Title3, Weight::Semibold),
                )
                .into(),
            ],
        )
        .justify(nk::Justify::Center)
        .into(),
        nk::Group::new(
            "technical",
            nk::Column::new("facts", rows)
                .gap(if m.compact { Space::S3 } else { Space::S4 })
                .padding(nk::Padding::all(Space::S4)),
        )
        .into(),
    ]
}
