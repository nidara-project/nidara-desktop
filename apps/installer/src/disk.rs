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
        (
            "Samsung 990 PRO",
            "NVMe",
            "/dev/nvme0n1",
            1000,
            "Windows 11",
            720,
        ),
        ("Crucial MX500", "SSD SATA", "/dev/sda", 512, "Linux", 352),
        ("Seagate BarraCuda", "HDD SATA", "/dev/sdb", 2000, "", 0),
    ]
    .into_iter()
    .map(|(name, kind, path, size, os, occupied)| Drive {
        name: name.into(),
        kind,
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
use nidara_installer::{ESP_MIB, Filesystem, Target, TargetKind};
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
    pub root_bytes: u64,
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
        !self.scanning && self.plan().is_some()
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
        if drive.target.kind != TargetKind::Preview
            && (mode != Mode::Entire || self.encrypted || self.replace || drive.occupied > 0)
        {
            return None;
        }
        let free = drive.size - drive.occupied;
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
                size(free)
            )
        };
        Some(Plan {
            drive,
            mode,
            root_bytes: if drive.occupied == 0 || mode == Mode::Entire {
                // Same initial and final GPT reservation as InstallPlan. Preview
                // targets have no verified identity and are never real targets.
                let mib = if drive.target.kind == TargetKind::Preview {
                    (drive.target.bytes / MIB).checked_sub(ESP_MIB + 2)?
                } else {
                    drive.target.empty_root_mib().ok()?
                };
                mib * MIB
            } else if self.replace {
                drive.system_bytes()
            } else {
                u64::from(free) * GB
            },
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

const GB: u64 = 1_000_000_000;
const MIB: u64 = 1 << 20;
const OLD_EFI: u64 = GB / 2;
impl Drive {
    fn system_bytes(&self) -> u64 {
        u64::from(self.occupied) * GB - OLD_EFI - if self.os == "Windows 11" { GB } else { 0 }
    }
}
pub fn capacity(bytes: u64) -> String {
    if bytes < GB {
        return format!("{} MB", bytes.div_ceil(1_000_000));
    }
    let tenths = (bytes + GB / 20) / (GB / 10);
    if tenths.is_multiple_of(10) {
        size((tenths / 10) as u32)
    } else {
        format!("{},{} GB", tenths / 10, tenths % 10)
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
/// Page size after sidebar allocation, in logical pixels.
#[derive(Clone, Copy, Default, PartialEq)]
pub struct Room(f64, f64);
impl Room {
    pub fn new((w, h): (f64, f64)) -> Self {
        Self(w, h)
    }
    pub fn large(self) -> bool {
        self.0 >= 1120. && self.1 >= 970.
    }
    fn wide(self) -> bool {
        self.0 >= 770.
    }
    pub fn padding(self) -> f64 {
        (self.0 / 30.).round().clamp(12., 68.)
    }
    pub fn gap(self) -> Space {
        if self.large() {
            Space::S6
        } else if self.1 < 660. {
            Space::S2
        } else {
            Space::S3
        }
    }
    fn inset(self) -> Space {
        if self.large() { Space::S6 } else { Space::S3 }
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Part {
    Efi,
    Os,
    Recovery,
    Free,
    Nidara,
}
struct Slice {
    part: Part,
    bytes: u64,
    change: &'static str,
}
impl Slice {
    fn new(part: Part, bytes: u64, change: &'static str) -> Self {
        Self {
            part,
            bytes,
            change,
        }
    }
    fn name(&self, d: &Drive) -> &'static str {
        match self.part {
            Part::Efi => "Arranque EFI",
            Part::Os => d.os,
            Part::Recovery => "Recuperación",
            Part::Free => "Sin asignar",
            Part::Nidara => "Nidara",
        }
    }
    fn color(&self, look: &WindowStyle) -> nk_render::Color {
        let ink = look.tokens.look;
        match self.part {
            Part::Efi => ink.warning,
            Part::Os => ink.secondary.with_alpha(0.68),
            Part::Recovery => ink.danger,
            Part::Free => ink.disabled,
            Part::Nidara => ink.accent,
        }
    }
    fn format(&self, d: &Drive, s: &Storage) -> String {
        match self.part {
            Part::Efi => "FAT32".into(),
            Part::Os if d.os == "Linux" => "ext4".into(),
            Part::Os | Part::Recovery => "NTFS".into(),
            Part::Free => "—".into(),
            Part::Nidara => format!(
                "{}{}",
                FILESYSTEMS[s.fs],
                if s.encrypted { " · LUKS" } else { "" }
            ),
        }
    }
}

/// Occupied disks only occur in the preview. Never invent partitions for
/// blocked devices. The live plan only supports a verified empty disk.
fn slices(d: &Drive, after: Option<&Plan>) -> Vec<Slice> {
    use Part::*;
    if d.blocked.is_some() {
        return Vec::new();
    }
    if let Some(p) = after
        && (d.occupied == 0 || p.mode == Mode::Entire)
    {
        return vec![
            Slice::new(Efi, ESP_MIB * MIB, "Crear"),
            Slice::new(Nidara, p.root_bytes, "Crear"),
        ];
    }
    let mut parts = Vec::new();
    if d.occupied > 0 {
        parts.push(Slice::new(Efi, OLD_EFI, "Conservar"));
        if let Some(p) = after
            && p.erased
        {
            parts.push(Slice::new(Nidara, p.root_bytes, "Formatear"));
        } else {
            parts.push(Slice::new(Os, d.system_bytes(), "Conservar"));
        }
        if d.os == "Windows 11" {
            parts.push(Slice::new(Recovery, GB, "Conservar"));
        }
    }
    if let Some(p) = after
        && !p.erased
    {
        parts.push(Slice::new(Nidara, p.root_bytes, "Crear"));
    } else {
        parts.push(Slice::new(
            Free,
            d.target.bytes - u64::from(d.occupied) * GB,
            "Disponible",
        ));
    }
    parts
}

fn bar(look: &WindowStyle, key: &str, parts: &[Slice], height: f64) -> Node {
    let spans: Vec<_> = parts
        .iter()
        .map(|p| (p.bytes as f64, p.color(look), p.part == Part::Free))
        .collect();
    let total = spans.iter().map(|p| p.0).sum::<f64>().max(1.);
    nk::DrawingArea::painted(key, "", (1., height), move |canvas, f| {
        let [x, y, w, h] = f.rect();
        let rect = |start: f64, width: f64| nk_text::Rect {
            x: start as f32,
            y: y as f32,
            width: width as f32,
            height: h as f32,
        };
        canvas.clip_rounded_rect(rect(x, w), h.min(16.) / 2.);
        let min = if h <= 10. { 2. } else { 5. };
        let mut start = x;
        // Reserve a few pixels for tiny EFI and recovery slices.
        let sum = spans
            .iter()
            .map(|(n, _, _)| (w * n / total).max(min))
            .sum::<f64>();
        for &(n, color, free) in &spans {
            let width = w * (w * n / total).max(min) / sum;
            let bounds = rect(start, (width - 1.).max(0.));
            canvas.rect(bounds, color);
            if free && h > 10. {
                canvas.clip(bounds);
                let mut a = start;
                while a < start + width + h {
                    canvas.polyline(
                        &[(a - h / 2., y + h), (a, y)],
                        1.5,
                        f.ink.primary.with_alpha(0.11),
                    );
                    a += 7.;
                }
                canvas.pop_clip();
            }
            start += width;
        }
        canvas.pop_clip();
    })
    .into()
}
fn dot(key: &str, color: nk_render::Color) -> Node {
    nk::DrawingArea::painted(key, "", (10., 10.), move |c, f| {
        c.dot((f.origin.0 + 5., f.origin.1 + 5.), 9., color)
    })
    .into()
}

struct View<'a> {
    look: &'a WindowStyle,
    storage: &'a Storage,
    room: Room,
}
impl View<'_> {
    fn text(&self, key: &str, text: &str) -> nk::Label {
        nk::Label::new(
            key,
            text,
            self.look.types.style(
                if self.room.large() {
                    Type::Body
                } else {
                    Type::Small
                },
                Weight::Regular,
            ),
        )
    }
    fn heading(&self, key: &str, text: &str) -> nk::Label {
        nk::Label::new(
            key,
            text,
            self.look.types.style(Type::Body, Weight::Semibold),
        )
    }
    fn drive(&self, i: usize, d: &Drive) -> Node {
        let active = self.storage.selected == Some(i);
        let k = |s: &str| format!("disk/{i}/{s}");
        let mut details = vec![self.heading(&k("name"), &d.name).wrap().into()];
        let full = self.room.large() || d.target.kind != TargetKind::Preview;
        let mut label = format!("{} · {}", size(d.size), d.kind);
        if full {
            label.push_str(&format!(" · {}", d.target.path));
        }
        details.push(
            self.text(&k("info"), &label)
                .ink(Ink::Secondary)
                .wrap()
                .into(),
        );
        let status = if d.occupied == 0 {
            "Disco vacío".into()
        } else if full {
            format!("{} · {} sin asignar", d.os, size(d.size - d.occupied))
        } else {
            d.os.into()
        };
        if !full {
            details.push(self.text(&k("os"), &status).ink(Ink::Secondary).into());
        }
        let gap = if full { Space::S4 } else { Space::S2 };
        let row = nk::Row::new(
            k("row"),
            vec![
                drive_icon(&k("icon"), d.kind),
                nk::Column::new(k("details"), details)
                    .gap(Space::S1)
                    .grow()
                    .into(),
                nk::CheckButton::radio_drawn(k("mark"), active).into(),
            ],
        )
        .align(Align::Center)
        .gap(gap);
        let mut children = vec![row.into()];
        if full {
            children.push(bar(self.look, &k("mini"), &slices(d, None), 8.));
            children.push(self.text(&k("os"), &status).ink(Ink::Secondary).into());
        }
        let content = nk::Column::new(k("content"), children)
            .gap(Space::S2)
            .padding(Padding::all(if self.room.large() {
                Space::S5
            } else {
                Space::S3
            }));
        let mut face = nk::Overlay::new(k("face"), content);
        if active {
            face = face.layer(
                Align::Stretch,
                Align::Stretch,
                Padding::default(),
                nk::DrawingArea::painted(k("selected"), "", (1., 1.), |canvas, f| {
                    let [x, y, w, h] = f.rect();
                    let r = nk_text::Rect {
                        x: x as f32,
                        y: y as f32,
                        width: w as f32,
                        height: h as f32,
                    };
                    canvas.rounded_rect(r, 16., f.ink.accent.with_alpha(0.12));
                    canvas.rounded_ring(r, 16., 1.5, f.ink.accent);
                }),
            );
        }
        let name = format!("{} · {} · {}", d.name, label, d.target.path);
        let button = nk::Button::with_child(k("select"), name, "choose-disk", face)
            .value(Value::Index(i))
            .role(nk::Role::Radio)
            .marked(active)
            .description(status);
        nk::Group::new(k("card"), button).into()
    }
    fn methods(&self, d: &Drive) -> Node {
        let preview = d.target.kind == TargetKind::Preview;
        let buttons = [
            ("alongside", Mode::Alongside),
            ("whole", Mode::Entire),
            ("manual", Mode::Manual),
        ]
        .into_iter()
        .map(|(key, mode)| {
            let selected = self.storage.mode == Some(mode);
            nk::Button::new(
                key,
                mode_label(mode, d),
                key,
                self.look.types.style(
                    if self.room.large() {
                        Type::Body
                    } else {
                        Type::Small
                    },
                    Weight::Medium,
                ),
            )
            .role(nk::Role::Radio)
            .marked(selected)
            .appearance(if selected {
                nk::ButtonAppearance::Default
            } else {
                nk::ButtonAppearance::Normal
            })
            .enabled(mode == Mode::Entire || preview && (mode != Mode::Alongside || d.occupied > 0))
            .into()
        })
        .collect();
        let controls: Node = if self.room.0 < 580. {
            nk::Column::new("methods", buttons).gap(Space::S1).into()
        } else {
            nk::Row::new("methods", buttons).gap(Space::S1).into()
        };
        let title = self.heading("method-title", "Método de instalación");
        if self.room.wide() {
            nk::Row::new("method-row", vec![title.grow().into(), controls])
                .align(Align::Center)
                .into()
        } else {
            nk::Column::new("method-row", vec![title.into(), controls])
                .gap(Space::S2)
                .into()
        }
    }
    fn panel(&self, d: &Drive, plan: Option<&Plan>) -> Node {
        let large = self.room.large();
        let key = if plan.is_some() { "after" } else { "before" };
        let k = |s: &str| format!("{key}/{s}");
        let parts = slices(d, plan);
        let (title, subtitle) = match plan {
            Some(p) => (
                "Después de instalar",
                format!("{} para Nidara", capacity(p.root_bytes)),
            ),
            None => ("Distribución actual", d.target.path.clone()),
        };
        let mut children = vec![
            nk::Row::new(
                k("top"),
                vec![
                    self.heading(&k("title"), title).grow().into(),
                    self.text(&k("note"), &subtitle).ink(Ink::Secondary).into(),
                ],
            )
            .align(Align::Center)
            .into(),
            bar(self.look, &k("bar"), &parts, if large { 36. } else { 20. }),
        ];
        let mut rows = vec![];
        for (i, p) in parts.iter().enumerate() {
            let name = |s: &str| k(&format!("{i}/{s}"));
            let mut cells = vec![
                dot(&name("dot"), p.color(self.look)),
                self.text(&name("label"), p.name(d)).into(),
            ];
            if large && self.room.0 >= 1400. && p.part != Part::Free {
                let sep = if d.kind == "NVMe" { "p" } else { "" };
                let device = d.target.path.trim_start_matches("/dev/");
                cells.push(
                    self.text(&name("device"), &format!("{device}{sep}{}", i + 1))
                        .ink(Ink::Secondary)
                        .into(),
                );
            }
            cells.push(nk::Spacer::new(name("space")).grow().into());
            cells.push(
                self.text(&name("type"), &p.format(d, self.storage))
                    .ink(Ink::Secondary)
                    .width(if large { 112. } else { 88. })
                    .into(),
            );
            if large {
                let action = if plan.is_some() {
                    p.change.into()
                } else if p.part == Part::Free {
                    "Espacio libre".into()
                } else {
                    format!("Partición {}", i + 1)
                };
                cells.push(
                    self.text(&name("action"), &action)
                        .ink(Ink::Secondary)
                        .width(106.)
                        .into(),
                );
            }
            cells.push(
                nk::Row::new(
                    name("amount"),
                    vec![self.text(&name("size"), &capacity(p.bytes)).into()],
                )
                .justify(nk::Justify::End)
                .width(if large { 96. } else { 72. })
                .into(),
            );
            rows.push(
                nk::Row::new(name("row"), cells)
                    .height(if large {
                        44.
                    } else if self.room.1 < 660. {
                        24.
                    } else {
                        30.
                    })
                    .gap(Space::S2)
                    .align(Align::Center)
                    .into(),
            );
        }
        if d.occupied == 0 && plan.is_none() {
            rows.push(self.text(&k("empty"),"Esta unidad no tiene particiones. Todo el espacio está disponible para Nidara.").ink(Ink::Secondary).wrap().margin_resolved(12.,0.,0.,0.).into());
        }
        children.push(nk::Column::new(k("parts"), rows).into());
        let inset = self.room.inset();
        nk::Group::new(
            k("card"),
            nk::Column::new(k("panel"), children)
                .gap(if large {
                    Space::S5
                } else if self.room.1 < 660. {
                    Space::S2
                } else {
                    Space::S3
                })
                .padding(Padding::all(inset)),
        )
        .grow()
        .into()
    }
    fn config(&self, d: &Drive) -> Vec<Node> {
        let s = self.storage;
        let mut body = vec![self.methods(d)];
        if s.mode == Some(Mode::Manual) {
            let mut choices = vec![format!("Sin asignar · {}", size(d.size - d.occupied))];
            if d.occupied > 0 {
                choices.push(format!(
                    "Formatear {} · {}",
                    d.os,
                    capacity(d.system_bytes())
                ));
            }
            body.push(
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
                            choices,
                            s.replace as usize,
                        )
                        .width(if self.room.wide() { 336. } else { 270. })
                        .into(),
                    ],
                )
                .align(Align::Center)
                .into(),
            );
        }
        let plan = s.plan();
        let before = self.panel(d, None);
        let after = if let Some(p) = &plan {
            self.panel(d, Some(p))
        } else {
            nk::Group::new(
                "pending",
                nk::Column::new(
                    "pending-content",
                    vec![
                        self.heading("after-title", "Después de instalar").into(),
                        self.text(
                            "how",
                            "Selecciona un método de instalación para ver los cambios previstos.",
                        )
                        .ink(Ink::Secondary)
                        .wrap()
                        .into(),
                    ],
                )
                .padding(Padding::all(self.room.inset()))
                .gap(Space::S4),
            )
            .grow()
            .into()
        };
        if self.room.wide() {
            let (gap, pixels) = if self.room.large() {
                (Space::S8, 32.)
            } else {
                (Space::S6, 24.)
            };
            let width = ((self.room.0 - 2. * self.room.padding() - pixels) / 2.).floor();
            let panel = |key: &str, n: Node| nk::Column::new(key, vec![n]).width(width).into();
            let pair = nk::Row::new(
                "compare",
                vec![panel("left", before), panel("right", after)],
            )
            .gap(gap);
            let arrow = nk::DrawingArea::painted("arrow", "", (18., 18.), |canvas, f| {
                let (x, y) = f.origin;
                canvas.polyline(&[(x + 2., y + 9.), (x + 16., y + 9.)], 1.6, f.ink.secondary);
                canvas.polyline(
                    &[(x + 10., y + 3.), (x + 16., y + 9.), (x + 10., y + 15.)],
                    1.6,
                    f.ink.secondary,
                );
            });
            body.push(
                nk::Overlay::new("pair", pair)
                    .layer(Align::Center, Align::Center, Padding::default(), arrow)
                    .into(),
            );
        } else {
            body.extend([before, after]);
        }
        let Some(p) = plan else { return body };
        let files = nk::Row::new(
            "files",
            vec![
                self.text("fs-title", "Sistema de archivos").into(),
                nk::DropDown::new(
                    "filesystem",
                    "Sistema de archivos",
                    "filesystem",
                    FILESYSTEMS.iter().map(|n| n.to_string()).collect(),
                    s.fs,
                )
                .width(115.)
                .into(),
            ],
        )
        .gap(Space::S3)
        .align(Align::Center);
        let crypt = nk::Row::new(
            "crypt",
            vec![
                self.text("enc-title", "Cifrar Nidara").into(),
                nk::Switch::new("encryption", "Cifrar Nidara", "encryption", s.encrypted)
                    .enabled(d.target.kind == TargetKind::Preview)
                    .into(),
            ],
        )
        .gap(Space::S2)
        .align(Align::Center);
        let inset = Padding::symmetric(
            if self.room.large() {
                Space::S4
            } else {
                Space::S2
            },
            self.room.inset(),
        );
        let settings: Node = if self.room.0 < 540. {
            nk::Column::new("settings", vec![files.into(), crypt.into()])
                .padding(inset)
                .gap(Space::S2)
                .into()
        } else {
            nk::Row::new("settings", vec![files.grow().into(), crypt.into()])
                .padding(inset)
                .align(Align::Center)
                .into()
        };
        body.push(nk::Group::new("settings-card", settings).into());
        body.push(
            nk::Row::new(
                "impact-row",
                vec![
                    nk::Image::new(
                        "impact-icon",
                        if p.erased {
                            "nd-dialog-warning"
                        } else {
                            "nd-dialog-information"
                        },
                        18.,
                    )
                    .into(),
                    self.text("impact", &p.message)
                        .ink(if p.erased {
                            Ink::Warning
                        } else {
                            Ink::Secondary
                        })
                        .wrap()
                        .grow()
                        .into(),
                ],
            )
            .gap(Space::S2)
            .align(Align::Center)
            .into(),
        );
        body
    }
}
pub fn view(look: &WindowStyle, storage: &Storage, room: Room) -> Vec<Node> {
    let v = View {
        look,
        storage,
        room,
    };
    let mut body = vec![
        nk::Column::new(
            "disk-intro",
            vec![
                nk::Label::new(
                    "heading",
                    "Disco de instalación",
                    look.types.style(Type::Title1, Weight::Bold),
                )
                .into(),
                nk::Label::new(
                    "hint",
                    "Elige una unidad y comprueba cómo quedaría después de instalar Nidara.",
                    look.types.style(Type::Body, Weight::Regular),
                )
                .ink(Ink::Secondary)
                .wrap()
                .into(),
            ],
        )
        .gap(Space::S1)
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
        body.push(v.text("inventory-notice", notice).wrap().into());
    }
    let available: Vec<_> = storage
        .drives
        .iter()
        .enumerate()
        .filter(|(_, d)| d.blocked.is_none())
        .collect();
    for (row, group) in available
        .chunks(if room.wide() { 3 } else { 1 })
        .enumerate()
    {
        let cards = group
            .iter()
            .map(|&(i, d)| {
                nk::Column::new(format!("slot/{i}"), vec![v.drive(i, d)])
                    .grow()
                    .into()
            })
            .collect();
        body.push(
            nk::Row::new(format!("drives/{row}"), cards)
                .gap(room.gap())
                .into(),
        );
    }
    if let Some(d) = storage.drive() {
        body.extend(v.config(d));
    } else if !available.is_empty() {
        body.push(
            v.text(
                "pick",
                "Selecciona un disco para ver las opciones de instalación.",
            )
            .ink(Ink::Secondary)
            .wrap()
            .into(),
        );
    }
    for (i, d) in storage.drives.iter().enumerate() {
        if let Some(reason) = d.blocked {
            body.push(
                nk::Group::new(
                    format!("blocked/{i}"),
                    nk::ListRow::new(
                        format!("protected/{i}"),
                        format!("{} · {} · {}", d.name, d.target.path, size(d.size)),
                        look.types.style(Type::Body, Weight::Medium),
                    )
                    .leading(drive_icon(&format!("blocked-icon/{i}"), d.kind))
                    .subtitle(reason, look.types.style(Type::Small, Weight::Regular)),
                )
                .into(),
            );
        }
    }
    if !storage
        .drives
        .iter()
        .any(|d| d.target.kind == TargetKind::Preview)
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
    body
}

pub fn allocation(look: &WindowStyle, storage: &Storage, compact: bool, plan: &Plan) -> Node {
    let d = plan.drive;
    let parts = slices(d, Some(plan));
    let v = View {
        look,
        storage,
        room: Room::default(),
    };
    let labels = parts
        .iter()
        .enumerate()
        .filter(|(_, p)| !matches!(p.part, Part::Efi | Part::Recovery))
        .map(|(i, p)| {
            nk::Row::new(
                format!("legend/{i}"),
                vec![
                    dot(&format!("dot/{i}"), p.color(look)),
                    v.text(
                        &format!("slice/{i}"),
                        &format!("{} · {}", p.name(d), capacity(p.bytes)),
                    )
                    .ink(Ink::Secondary)
                    .into(),
                ],
            )
            .align(Align::Center)
            .gap(Space::S1)
            .into()
        })
        .collect();
    nk::Column::new(
        "allocation",
        vec![
            bar(
                look,
                "allocation/track",
                &parts,
                if compact { 8. } else { 10. },
            ),
            nk::Row::new("allocation/legend", labels)
                .gap(Space::S3)
                .into(),
        ],
    )
    .gap(Space::S1)
    .into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn simulated_layouts_preserve_space_and_never_qualify_for_installation() {
        let mut s = Storage {
            drives: samples(),
            ..Storage::default()
        };
        for (i, d) in s.drives.iter().enumerate() {
            assert!(d.target.empty_root_mib().is_err());
            assert_eq!(
                slices(d, None).iter().map(|p| p.bytes).sum::<u64>(),
                d.target.bytes
            );
            assert_eq!(d.target.kind, TargetKind::Preview);
            assert_eq!(d.target.identity, None);
            assert_eq!(d.occupied == 0, i == 2);
        }
        for (i, free) in [(0, 280), (1, 160)] {
            s.act("choose-disk", Some(Value::Index(i)));
            for method in ["alongside", "manual"] {
                s.act(method, None);
                if method == "manual" {
                    s.act("root", Some(Value::Index(1)));
                }
                let plan = s.plan().unwrap();
                let d = plan.drive;
                assert_eq!(
                    plan.root_bytes,
                    if method == "manual" {
                        d.system_bytes()
                    } else {
                        free * GB
                    }
                );
                let parts = slices(d, Some(&plan));
                assert_eq!(parts.iter().map(|p| p.bytes).sum::<u64>(), d.target.bytes);
                assert_eq!(parts[0].bytes, OLD_EFI);
                assert_eq!(parts.iter().any(|p| p.part == Part::Recovery), i == 0);
            }
        }
    }

    #[test]
    fn verified_disk_uses_exact_geometry_and_rejects_preview_options() {
        let mut s = Storage {
            drives: samples(),
            ..Storage::default()
        };
        let d = &mut s.drives[2];
        d.target.kind = TargetKind::WholeDisk;
        d.target.path = "/dev/vda".into();
        d.target.bytes = 32 << 30;
        d.target.identity = Some("vm-disk".into());
        d.size = 34;
        s.act("choose-disk", Some(Value::Index(2)));
        s.act("manual", None);
        assert!(!s.ready());
        s.act("whole", None);
        s.act("encryption", None);
        assert!(!s.encrypted);
        let plan = s.plan().unwrap();
        assert_eq!(
            plan.root_bytes,
            plan.drive.target.empty_root_mib().unwrap() * MIB
        );
        assert_eq!(slices(plan.drive, Some(&plan))[0].bytes, ESP_MIB * MIB);
        s.encrypted = true;
        assert!(!s.ready());
    }
}
