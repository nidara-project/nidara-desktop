// SPDX-License-Identifier: GPL-3.0-or-later
//! Only the inventory owns devices. Display capacities never enter the partition plan.
use nk::{Align, Ink, Node, Padding, Space, Type, Value, Weight, WindowStyle, prelude::*};

pub struct Drive {
    pub name: String,
    pub kind: &'static str,
    pub target: Target,
    pub size: u32,
    pub os: &'static str,
    pub occupied: u32,
    pub blocked: Option<&'static str>,
}

pub fn samples() -> Vec<Drive> {
    [
        ("demo-1", 1000, "Windows 11", 720),
        ("demo-2", 512, "Linux", 352),
        ("demo-3", 2000, "", 0),
    ]
    .into_iter()
    .map(|(path, size, os, occupied)| Drive {
        name: format!("Ejemplo · {path}"),
        kind: "Simulación",
        size,
        os,
        occupied,
        blocked: None,
        target: Target {
            path: path.into(),
            identity: None,
            bytes: u64::from(size) * 1_000_000_000,
            sector_bytes: 512,
            empty: occupied == 0,
            kind: nidara_installer::TargetKind::Preview,
        },
    })
    .collect()
}
const FILESYSTEMS: [&str; 2] = ["Btrfs", "ext4"];
pub fn size(gb: u32) -> String {
    if gb.is_multiple_of(1000) {
        format!("{} TB", gb / 1000)
    } else {
        format!("{gb} GB")
    }
}
pub use nidara_installer::Mode;
use nidara_installer::{Filesystem, Target};
pub fn mode_label(mode: Mode, d: &Drive) -> String {
    match mode {
        Mode::Entire => "Usar todo el disco".into(),
        Mode::Alongside if d.os.is_empty() => "Junto a otro sistema".into(),
        Mode::Alongside => format!("Junto a {}", d.os),
        Mode::Manual => "Particionado manual".into(),
    }
}
#[derive(Default)]
pub struct Storage {
    pub drives: Vec<Drive>,
    pub notice: Option<&'static str>,
    pub scanning: bool,
    pub selected: Option<usize>,
    mode: Option<Mode>,
    replace: bool,
    fs: usize,
    pub encrypted: bool,
}
pub struct Plan<'a> {
    pub drive: &'a Drive,
    pub mode: Mode,
    pub volume: u32,
    pub erased: bool,
    pub message: String,
}
pub fn filesystem(fs: Filesystem, encrypted: bool) -> String {
    let label = match fs {
        Filesystem::Btrfs => FILESYSTEMS[0],
        Filesystem::Ext4 => FILESYSTEMS[1],
    };
    if encrypted {
        format!("{label} · Cifrado")
    } else {
        label.into()
    }
}
impl Storage {
    pub fn drive(&self) -> Option<&Drive> {
        self.drives
            .get(self.selected?)
            .filter(|d| d.blocked.is_none())
    }
    pub fn ready(&self) -> bool {
        !self.scanning && self.mode.is_some() && self.drive().is_some()
    }
    pub fn root_fs(&self) -> Filesystem {
        if self.fs == 0 {
            Filesystem::Btrfs
        } else {
            Filesystem::Ext4
        }
    }
    pub fn plan(&self) -> Option<Plan<'_>> {
        let drive = self.drive()?;
        let mode = self.mode?;
        let erased = drive.occupied > 0 && (mode == Mode::Entire || self.replace);
        let volume = if mode == Mode::Entire {
            drive.size
        } else if self.replace {
            drive.occupied
        } else {
            drive.size - drive.occupied
        };
        let message = if drive.occupied == 0 {
            "Se crearán las particiones de Nidara en la unidad vacía.".into()
        } else if self.replace {
            format!(
                "Se formateará la partición de {} en {}.",
                drive.os, drive.target.path
            )
        } else if erased {
            format!(
                "Se borrará todo el contenido de {}, incluido {}.",
                drive.target.path, drive.os
            )
        } else {
            format!(
                "Se conservará {} y se usarán {} sin asignar.",
                drive.os,
                size(volume)
            )
        };
        Some(Plan {
            drive,
            mode,
            volume,
            erased,
            message,
        })
    }
    pub fn act(&mut self, action: &str, value: Option<Value>) {
        if self.scanning {
            return;
        }
        if let ("choose-disk", Some(Value::Index(n))) = (action, &value) {
            if self.drives.get(*n).is_some_and(|d| d.blocked.is_none()) && self.selected != Some(*n)
            {
                *self = Self {
                    selected: Some(*n),
                    drives: std::mem::take(&mut self.drives),
                    ..Self::default()
                };
            }
            return;
        }
        let Some(d) = self.drive() else { return };
        if d.target.kind != nidara_installer::TargetKind::Preview
            && !matches!(action, "whole" | "filesystem")
        {
            return;
        }
        let mode = match action {
            "whole" => Some(Mode::Entire),
            "alongside" if d.occupied > 0 => Some(Mode::Alongside),
            "manual" => Some(Mode::Manual),
            _ => None,
        };
        if let Some(mode) = mode {
            if self.mode != Some(mode) {
                self.replace = false;
                self.mode = Some(mode);
            }
        } else if self.ready() {
            match (action, value) {
                ("root", Some(Value::Index(n)))
                    if self.mode == Some(Mode::Manual) && n <= 1 && d.occupied > 0 =>
                {
                    self.replace = n == 1
                }
                ("filesystem", Some(Value::Index(n))) if n < FILESYSTEMS.len() => self.fs = n,
                ("encryption", _) => self.encrypted = !self.encrypted,
                _ => {}
            }
        }
    }
}

pub fn drive_icon(key: &str, kind: &'static str) -> Node {
    if kind == "HDD SATA" {
        return nk::Image::new(key, "nd-drive-harddisk", 28.).into();
    }
    nk::DrawingArea::painted(key, "", (28., 28.), move |canvas, f| {
        let (x, y) = f.origin;
        let ink = f.ink.primary;
        let rect = |dx: f32, dy: f32, width, height| nk_text::Rect {
            x: x as f32 + dx,
            y: y as f32 + dy,
            width,
            height,
        };
        if kind == "NVMe" {
            canvas.rounded_ring(rect(1., 6., 26., 16.), 3., 2., ink);
            for offset in [5., 10., 15.] {
                canvas.rounded_rect(rect(offset, 10., 3., 8.), 1., ink);
            }
            canvas.dot((x + 22., y + 14.), 3., ink);
        } else {
            canvas.rounded_ring(rect(4., 2., 20., 24.), 4., 2., ink);
            canvas.rounded_ring(rect(9., 7., 10., 10.), 2., 1.5, ink);
            canvas.rounded_rect(rect(9., 20., 10., 2.), 1., ink);
        }
    })
    .into()
}
struct Piece(&'static str, u32, nk_render::Color);
struct View<'a> {
    look: &'a WindowStyle,
    storage: &'a Storage,
    compact: bool,
}
impl View<'_> {
    fn text(&self, key: &str, text: &str) -> nk::Label {
        nk::Label::new(
            key,
            text,
            self.look.types.style(Type::Body, Weight::Regular),
        )
    }
    fn small(&self, key: &str, text: &str) -> nk::Label {
        nk::Label::new(
            key,
            text,
            self.look.types.style(Type::Small, Weight::Regular),
        )
        .ink(Ink::Secondary)
    }
    fn bar(&self, key: &str, d: &Drive, after: Option<&Plan>) -> Node {
        let mut pieces = vec![];
        let ink = self.look.tokens.look;
        if d.occupied > 0 && after.is_none_or(|p| !p.erased) {
            pieces.push(Piece(
                d.os,
                d.occupied,
                if d.os == "Linux" {
                    nk_render::rgba(171, 138, 238, 255)
                } else {
                    nk_render::rgba(82, 154, 245, 255)
                },
            ));
        }
        if let Some(plan) = after {
            pieces.push(Piece("Nidara", plan.volume, ink.success));
        }
        let free = d.size - pieces.iter().map(|p| p.1).sum::<u32>();
        if free > 0 {
            pieces.push(Piece("Sin asignar", free, ink.disabled));
        }
        let legend = pieces
            .iter()
            .enumerate()
            .map(|(i, Piece(name, n, color))| {
                let k = format!("{key}/{i}");
                let color = *color;
                let dot =
                    nk::DrawingArea::painted(format!("{k}/dot"), "", (8., 8.), move |canvas, f| {
                        canvas.dot((f.origin.0 + 4., f.origin.1 + 4.), 8., color)
                    });
                nk::Row::new(
                    format!("{k}/legend"),
                    vec![
                        dot.into(),
                        self.small(&k, &format!("{name} · {}", size(*n))).into(),
                    ],
                )
                .align(Align::Center)
                .gap(Space::S1)
                .into()
            })
            .collect();
        let total = d.size as f64;
        let track =
            nk::DrawingArea::painted(format!("{key}/track"), "", (1., 8.), move |canvas, f| {
                let [x, y, w, h] = f.rect();
                let mut start = x;
                for Piece(_, gb, color) in &pieces {
                    let span = w * (*gb as f64) / total;
                    canvas.rounded_rect(
                        nk_text::Rect {
                            x: start as f32,
                            y: y as f32,
                            width: (span - 1.).max(0.) as f32,
                            height: h as f32,
                        },
                        (span / 2.).min(4.),
                        *color,
                    );
                    start += span;
                }
            });
        nk::Column::new(
            key,
            vec![
                track.into(),
                nk::Row::new(format!("{key}/keys"), legend)
                    .gap(Space::S3)
                    .into(),
            ],
        )
        .gap(Space::S1)
        .grow()
        .into()
    }
    fn drive(&self, i: usize, d: &Drive) -> Node {
        if let Some(reason) = d.blocked {
            return nk::Group::new(
                format!("blocked/{i}"),
                nk::ListRow::new(
                    format!("protected/{i}"),
                    format!("{} · {} · {}", d.name, d.target.path, size(d.size)),
                    self.look.types.style(Type::Body, Weight::Medium),
                )
                .leading(drive_icon(&format!("blocked-icon/{i}"), d.kind))
                .subtitle(reason, self.look.types.style(Type::Small, Weight::Regular)),
            )
            .into();
        }
        let active = self.storage.selected == Some(i);
        let key = format!("drive/{i}");
        let k = |s: &str| format!("{key}/{s}");
        let mut lines = vec![
            nk::Label::new(
                k("name"),
                d.name.as_str(),
                self.look.types.style(Type::Body, Weight::Semibold),
            )
            .into(),
        ];
        if self.storage.selected.is_some() {
            lines.push(
                self.small(&k("kind"), &format!("{} · {}", d.kind, d.target.path))
                    .into(),
            );
        } else {
            lines.push(self.small(&k("kind"), d.kind).into());
            lines.push(self.small(&k("path"), &d.target.path).into());
        }
        let details = nk::Column::new(k("details"), lines).width(196.);
        let content = nk::Row::new(
            k("row"),
            vec![
                drive_icon(&k("icon"), d.kind),
                details.into(),
                self.bar(&k("before"), d, None),
                self.text(&k("size"), &size(d.size)).width(60.).into(),
                nk::CheckButton::radio_drawn(k("mark"), active).into(),
            ],
        )
        .align(Align::Center)
        .gap(Space::S4)
        .padding(Padding::symmetric(
            if self.compact { Space::S2 } else { Space::S3 },
            Space::S4,
        ));
        let mut face = nk::Overlay::new(k("face"), content);
        if active {
            let highlight = nk::DrawingArea::painted(k("highlight"), "", (1., 1.), |canvas, f| {
                let [x, y, w, h] = f.rect();
                let rect = nk_text::Rect {
                    x: x as f32,
                    y: y as f32,
                    width: w as f32,
                    height: h as f32,
                };
                canvas.push_opacity(0.55);
                canvas.rounded_rect(rect, 16., f.ink.selected);
                canvas.pop_opacity();
                canvas.rounded_ring(rect, 16., 1., f.ink.accent);
            });
            face = face.layer(
                Align::Stretch,
                Align::Stretch,
                Padding::default(),
                highlight,
            );
        }
        let name = format!(
            "{} · {} · {} · {}",
            d.name,
            d.kind,
            d.target.path,
            size(d.size)
        );
        let button = nk::Button::with_child(k("select"), name, "choose-disk", face)
            .value(Value::Index(i))
            .role(nk::Role::Radio)
            .marked(active)
            .description(if d.occupied == 0 {
                "Unidad vacía".into()
            } else {
                format!("{} · {} sin asignar", d.os, size(d.size - d.occupied))
            });
        let mut children = vec![button.into()];
        if active {
            children.push(self.config(d));
        }
        nk::Group::new(key.clone(), nk::Column::new(k("stack"), children)).into()
    }
    fn config(&self, d: &Drive) -> Node {
        let s = self.storage;
        let options = [
            ("whole", Mode::Entire),
            ("alongside", Mode::Alongside),
            ("manual", Mode::Manual),
        ]
        .into_iter()
        .map(|(id, mode)| {
            let selected = s.mode == Some(mode);
            nk::Button::new(
                id,
                mode_label(mode, d),
                id,
                self.look.types.style(Type::Small, Weight::Medium),
            )
            .role(nk::Role::Radio)
            .marked(selected)
            .appearance(if selected {
                nk::ButtonAppearance::Default
            } else {
                nk::ButtonAppearance::Normal
            })
            .enabled(
                mode == Mode::Entire
                    || (d.target.kind == nidara_installer::TargetKind::Preview
                        && (mode != Mode::Alongside || d.occupied > 0)),
            )
            .grow()
            .into()
        })
        .collect();
        let mut nodes = vec![nk::Row::new("methods", options).gap(Space::S1).into()];
        if let Some(plan) = s.plan() {
            if plan.mode == Mode::Manual {
                let mut roots = vec![format!("Sin asignar · {}", size(d.size - d.occupied))];
                if d.occupied > 0 {
                    roots.push(format!("Formatear {} · {}", d.os, size(d.occupied)));
                }
                nodes.push(
                    nk::Row::new(
                        "root-row",
                        vec![
                            self.text("root-title", "Destino de la raíz (/)")
                                .grow()
                                .into(),
                            nk::DropDown::new(
                                "root",
                                "Destino de la raíz",
                                "root",
                                roots,
                                s.replace as usize,
                            )
                            .width(275.)
                            .into(),
                        ],
                    )
                    .align(Align::Center)
                    .into(),
                );
            }
            nodes.push(
                nk::Row::new(
                    "settings",
                    vec![
                        self.text("fs-title", "Sistema de archivos").into(),
                        nk::DropDown::new(
                            "filesystem",
                            "Sistema de archivos",
                            "filesystem",
                            FILESYSTEMS.iter().map(|x| x.to_string()).collect(),
                            s.fs,
                        )
                        .into(),
                        nk::Column::new("flex", vec![]).grow().into(),
                        self.text("enc-title", "Cifrar la instalación").into(),
                        nk::Switch::new(
                            "encryption",
                            "Cifrar la instalación",
                            "encryption",
                            s.encrypted,
                        )
                        .enabled(d.target.kind == nidara_installer::TargetKind::Preview)
                        .into(),
                    ],
                )
                .align(Align::Center)
                .gap(Space::S3)
                .into(),
            );
            if s.encrypted {
                nodes.push(self.small("mock-key","Contraseña de cifrado   ••••••••      Confirmación   ••••••••      (simulación)").wrap().into());
            }
            nodes.push(
                nk::Row::new(
                    "result",
                    vec![
                        self.text("after-label", "Después").into(),
                        self.bar("after", d, Some(&plan)),
                    ],
                )
                .gap(Space::S4)
                .align(Align::Center)
                .into(),
            );
            nodes.push(
                self.small("impact", &plan.message)
                    .ink(if plan.erased {
                        Ink::Warning
                    } else {
                        Ink::Secondary
                    })
                    .wrap()
                    .into(),
            );
        } else {
            nodes.push(
                self.small(
                    "how",
                    "Elige un tipo de instalación para ver cómo quedaría el disco.",
                )
                .wrap()
                .into(),
            );
        }
        nk::Column::new("storage", nodes)
            .padding(Padding::symmetric(Space::S2, Space::S4))
            .gap(if self.compact { Space::S2 } else { Space::S3 })
            .into()
    }
}
pub fn view(look: &WindowStyle, storage: &Storage, compact: bool) -> Vec<Node> {
    let v = View {
        look,
        storage,
        compact,
    };
    let mut hero = vec![];
    if storage.selected.is_none() {
        hero.push(nk::Image::new("hero-disk", "nd-drive-harddisk", 44.).into());
    }
    hero.push(
        nk::Label::new(
            "heading",
            "¿Dónde quieres instalar Nidara?",
            look.types.style(Type::Title1, Weight::Bold),
        )
        .wrap()
        .into(),
    );
    if !compact || storage.selected.is_none() {
        hero.push(
            v.text(
                "hint",
                "Elige una unidad y cómo quieres utilizar su espacio.",
            )
            .ink(Ink::Secondary)
            .wrap()
            .into(),
        );
    }
    let mut body = vec![
        nk::Column::new("disk-intro", hero)
            .align(Align::Center)
            .gap(Space::S2)
            .into(),
    ];
    if storage.scanning {
        body.push(
            v.text("loading", "Buscando unidades y tarjetas gráficas…")
                .into(),
        );
        return body;
    }
    if let Some(notice) = storage.notice {
        body.push(v.small("inventory-notice", notice).wrap().into());
    }
    body.extend(
        storage
            .drives
            .iter()
            .enumerate()
            .map(|(i, d)| v.drive(i, d)),
    );
    if !storage
        .drives
        .iter()
        .any(|d| d.target.kind == nidara_installer::TargetKind::Preview)
    {
        body.push(
            nk::Button::new(
                "rescan",
                "Volver a detectar",
                "rescan",
                look.types.style(Type::Small, Weight::Medium),
            )
            .into(),
        );
    }
    if storage.selected.is_none() && storage.drives.iter().any(|d| d.blocked.is_none()) {
        body.push(
            nk::Column::new(
                "prompt",
                vec![
                    v.small(
                        "pick",
                        "Selecciona un disco para ver las opciones de instalación.",
                    )
                    .into(),
                ],
            )
            .align(Align::Center)
            .into(),
        );
    }
    body
}

pub fn allocation(look: &WindowStyle, storage: &Storage, compact: bool, plan: &Plan) -> Node {
    View {
        look,
        storage,
        compact,
    }
    .bar("allocation", plan.drive, Some(plan))
}
