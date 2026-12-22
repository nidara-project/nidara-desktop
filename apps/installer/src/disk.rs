// SPDX-License-Identifier: GPL-3.0-or-later
//! Only the inventory owns devices. Display capacities never enter the partition plan.
use nk::{Align, Ink, Node, Padding, Space, Type, Value, Weight, WindowStyle, prelude::*};

pub struct Drive {
    pub name: String,
    /// Its bus. Empty when unknown.
    pub kind: &'static str,
    pub target: Target,
    pub size: u32,
    pub blocked: Option<&'static str>,
}

/// The preview's drives: three, or as many as NIDARA_INSTALLER_DISKS says. Eight show every
/// case a disk can be in.
pub fn preview() -> Vec<Drive> {
    let n = std::env::var("NIDARA_INSTALLER_DISKS").ok();
    let n = n.and_then(|n| n.parse().ok()).unwrap_or(3);
    let mut drives: Vec<_> = std::iter::repeat_with(|| samples().into_iter().chain(cases()))
        .flatten()
        .take(n)
        .collect();
    for (i, d) in drives.iter_mut().enumerate().skip(3) {
        d.target.path = format!("/dev/sd{}", char::from(b'c' + (i - 3) as u8 % 24));
    }
    drives
}
type Sample = (&'static str, u64, PartRole);
type SampleDrive<'a> = (&'static str, &'static str, &'static str, u32, &'a [Sample]);
/// Disks harder to place Nidara on than the first three.
fn cases() -> Vec<Drive> {
    use PartRole::*;
    let shared = |files| {
        [
            ("vfat", GB / 2, Efi),
            ("", 16 * MIB, Reserved),
            ("ntfs", 400 * GB, Windows),
            ("ntfs", GB, Recovery),
            ("ext4", 200 * GB, Linux),
            ("ntfs", files, Data),
        ]
    };
    let mut drives = build(&[
        (
            "Kingston KC3000",
            "NVMe",
            "/dev/sdc",
            1000,
            &shared(393 * GB),
        ),
        ("WD Blue SN580", "NVMe", "/dev/sdd", 2000, &shared(900 * GB)),
        (
            "Toshiba P300",
            "HDD SATA",
            "/dev/sde",
            1000,
            &[("ntfs", 800 * GB, Data)],
        ),
        ("SanDisk Ultra", "USB", "/dev/sdf", 16, &[]),
        (
            "Intel 660p",
            "NVMe",
            "/dev/sdg",
            512,
            &[("", 16 * MIB, Reserved), ("ntfs", 511 * GB, Windows)],
        ),
    ]);
    drives[2].target.gpt = false;
    drives[3].blocked = Some("scan.small");
    drives
}
fn samples() -> Vec<Drive> {
    use PartRole::*;
    let windows: &[Sample] = &[
        ("vfat", GB / 2, Efi),
        ("", 16 * MIB, Reserved),
        ("ntfs", 718 * GB, Windows),
        ("ntfs", GB, Recovery),
    ];
    let linux: &[Sample] = &[("vfat", GB / 2, Efi), ("ext4", 351 * GB, Linux)];
    build(&[
        ("Samsung 990 PRO", "NVMe", "/dev/nvme0n1", 1000, windows),
        ("Crucial MX500", "SSD SATA", "/dev/sda", 512, linux),
        ("Seagate BarraCuda", "HDD SATA", "/dev/sdb", 2000, &[]),
    ])
}
/// Without an identity they never qualify for installation.
fn build(list: &[SampleDrive]) -> Vec<Drive> {
    list.iter()
        .map(|&(name, kind, path, size, content)| {
            let mut start = MIB;
            let parts = content
                .iter()
                .enumerate()
                .map(|(i, &(fs, bytes, role))| {
                    let part = Existing {
                        path: format!("{path}{}{}", if kind == "NVMe" { "p" } else { "" }, i + 1),
                        start,
                        bytes,
                        fs: fs.into(),
                        role,
                    };
                    start += bytes;
                    part
                })
                .collect();
            Drive {
                name: name.into(),
                kind,
                size,
                blocked: None,
                target: Target {
                    path: path.into(),
                    identity: None,
                    bytes: u64::from(size) * GB,
                    sector_bytes: 512,
                    kind: TargetKind::Preview,
                    gpt: true,
                    data: false,
                    parts,
                },
            }
        })
        .collect()
}
pub fn size(gb: u32) -> String {
    if gb.is_multiple_of(1000) {
        tf("size.tb", &[("n", &(gb / 1000).to_string())])
    } else {
        tf("size.gb", &[("n", &gb.to_string())])
    }
}
use crate::{
    i18n::{number, t, tf},
    room::Room,
};
pub use nidara_installer::Mode;
use nidara_installer::{
    Area, ESP_MIB, Existing, MIN_ROOT_MIB, PartRole, PlanError, Target, TargetKind,
};
pub fn mode_label(mode: Mode, d: &Drive) -> String {
    match mode {
        Mode::Entire => t("disk.whole").into(),
        Mode::Alongside => match d.os() {
            Some(os) => tf("disk.beside", &[("os", os)]),
            None => t("disk.in-free").into(),
        },
    }
}
#[derive(Default)]
pub struct Storage {
    pub drives: Vec<Drive>,
    pub notice: Option<&'static str>,
    pub scanning: bool,
    pub selected: Option<usize>,
    mode: Option<Mode>,
    pub encrypted: bool,
    phrase: [nk::Secret; 2],
    pub visible: [bool; 2],
    pub focus: Option<String>,
}
pub struct Plan<'a> {
    pub drive: &'a Drive,
    pub mode: Mode,
    pub root_bytes: u64,
    start: u64,
    pub erased: bool,
    encrypted: bool,
    pub message: String,
}
/// The root is always Btrfs: snapshots need it, so it is not a question.
pub fn filesystem(encrypted: bool) -> &'static str {
    if encrypted { t("crypt.on") } else { "Btrfs" }
}
impl Storage {
    pub fn drive(&self) -> Option<&Drive> {
        self.drives
            .get(self.selected?)
            .filter(|d| d.blocked.is_none())
    }
    pub fn ready(&self) -> bool {
        !self.scanning && self.plan().is_some() && self.phrase_problem().is_none()
    }
    /// Read by the launcher only. Never part of a plan, a report or a log.
    pub fn passphrase(&self) -> Option<&str> {
        self.encrypted.then(|| self.phrase[0].as_str())
    }
    /// It is typed in the boot splash, before any desktop keyboard is loaded.
    fn phrase_problem(&self) -> Option<(&'static str, Ink)> {
        let [phrase, again] = [0, 1].map(|i| self.phrase[i].as_str());
        if !self.encrypted {
            None
        } else if phrase.is_empty() {
            Some(("crypt.need", Ink::Secondary))
        } else if !phrase.bytes().all(|b| matches!(b, b' '..=b'~')) {
            Some(("crypt.plain", Ink::Danger))
        } else if phrase.len() < 8 {
            Some(("crypt.short", Ink::Secondary))
        } else if phrase.len() > super::credentials::MAX_BYTES {
            // cryptsetup reads no more than 512 bytes of a typed passphrase.
            Some(("account.too-long", Ink::Danger))
        } else if again.is_empty() {
            Some(("crypt.need-again", Ink::Secondary))
        } else if phrase != again {
            Some(("crypt.differ", Ink::Danger))
        } else {
            None
        }
    }
    /// A Windows on another disk that has no EFI partition of its own: it may start from the
    /// one on `erased`.
    fn loses_boot(&self, erased: &Drive) -> Option<&Drive> {
        self.drives.iter().find(|d| {
            erased.has(PartRole::Efi)
                && d.target.path != erased.target.path
                && d.target.gpt
                && d.has(PartRole::Windows)
                && !d.has(PartRole::Efi)
        })
    }
    pub fn plan(&self) -> Option<Plan<'_>> {
        let drive = self.drive()?;
        let mode = self.mode?;
        let area = drive.area(mode).ok()?;
        let root_bytes = area.root * MIB;
        let erased = !drive.target.empty() && mode == Mode::Entire;
        let path = &drive.target.path;
        let size = || capacity(root_bytes + ESP_MIB * MIB);
        let mut message = match (drive.os(), mode) {
            _ if drive.target.empty() => t("impact.empty").into(),
            (Some(os), Mode::Entire) => tf("impact.erase-os", &[("path", path), ("os", os)]),
            (None, Mode::Entire) => tf("impact.erase", &[("path", path)]),
            (Some("Windows"), Mode::Alongside) => tf("impact.windows", &[("size", &size())]),
            (_, Mode::Alongside) => tf("impact.beside", &[("size", &size())]),
        };
        if mode == Mode::Alongside && drive.os().is_some() {
            message = format!("{message} {}", t("impact.boot"));
        }
        if erased && let Some(other) = self.loses_boot(drive) {
            let other = tf(
                "impact.boot-lost",
                &[("path", &other.target.path), ("os", "Windows")],
            );
            message = format!("{message} {other}");
        }
        Some(Plan {
            drive,
            mode,
            root_bytes,
            start: area.start * MIB,
            erased,
            encrypted: self.encrypted,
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
                // An empty disk has nothing to decide.
                if self.drives[*n].target.empty() {
                    self.mode = Some(Mode::Entire);
                }
            }
            return;
        }
        let Some(d) = self.drive() else { return };
        match (action, value) {
            ("whole", _) => self.mode = Some(Mode::Entire),
            ("alongside", _) if d.area(Mode::Alongside).is_ok() => {
                self.mode = Some(Mode::Alongside)
            }
            ("encryption", _) if self.mode.is_some() => {
                self.encrypted = !self.encrypted;
                self.phrase = Default::default();
                self.visible = [false; 2];
                // What it asks for next, brought into view.
                self.focus = self.encrypted.then(|| PHRASE[0].0.into());
            }
            ("phrase" | "phrase-confirm", Some(Value::Secret(secret))) if self.encrypted => {
                let i = usize::from(action == "phrase-confirm");
                self.phrase[i] = secret;
            }
            ("phrase-reveal" | "phrase-repeat", _) if self.encrypted => {
                let i = usize::from(action == "phrase-repeat");
                self.visible[i] = !self.visible[i];
                self.focus = Some(PHRASE[i].0.into());
            }
            _ => {}
        }
    }
}
/// Key, label, action and reveal button of the two passphrase fields.
const PHRASE: [(&str, &str, &str, &str); 2] = [
    ("phrase/0", "crypt.phrase", "phrase", "phrase-reveal"),
    ("phrase/1", "crypt.again", "phrase-confirm", "phrase-repeat"),
];

const GB: u64 = 1_000_000_000;
const MIB: u64 = 1 << 20;
/// Alignment leaves a few MiB between partitions. Only a real gap is worth showing.
const MIN_GAP: u64 = 64 * MIB;
impl Drive {
    pub fn area(&self, mode: Mode) -> Result<Area, PlanError> {
        if self.target.kind == TargetKind::Preview {
            self.target.measure(mode)
        } else {
            self.target.area(mode)
        }
    }
    /// What the disk boots today, as far as its partitions tell.
    pub fn os(&self) -> Option<&'static str> {
        match (self.has(PartRole::Windows), self.has(PartRole::Linux)) {
            (true, true) => Some("Windows + Linux"),
            (true, false) => Some("Windows"),
            (false, true) => Some("Linux"),
            (false, false) => None,
        }
    }
    fn has(&self, role: PartRole) -> bool {
        self.target.parts.iter().any(|p| p.role == role)
    }
    fn free(&self) -> u64 {
        self.target
            .gaps()
            .iter()
            .map(|(from, to)| to - from)
            .filter(|n| *n >= MIN_GAP)
            .sum()
    }
    fn status(&self) -> String {
        if self.target.empty() {
            return t("disk.empty").into();
        }
        let content = self.os().unwrap_or(t("disk.has-data"));
        match self.free() {
            0 => content.into(),
            free => format!(
                "{content} · {}",
                tf("disk.free", &[("size", &capacity(free))])
            ),
        }
    }
}
pub fn mib(n: u64) -> String {
    tf("size.mib", &[("n", &n.to_string())])
}
pub fn capacity(bytes: u64) -> String {
    if bytes < GB {
        return tf("size.mb", &[("n", &bytes.div_ceil(1_000_000).to_string())]);
    }
    let tenths = (bytes + GB / 20) / (GB / 10);
    if tenths.is_multiple_of(10) {
        size((tenths / 10) as u32)
    } else {
        tf(
            "size.gb",
            &[("n", &number(format!("{}.{}", tenths / 10, tenths % 10)))],
        )
    }
}

/// The theme's disk: the card already says the kind of drive (NVMe, SSD, HDD) in words.
pub fn drive_icon(key: &str) -> Node {
    nk::Image::new(key, "nd-drive-harddisk", 28.).into()
}
#[derive(Clone, Copy, PartialEq)]
enum Part {
    Existing(PartRole),
    Boot,
    Free,
    Nidara,
}
struct Slice {
    part: Part,
    start: u64,
    bytes: u64,
    fs: String,
    path: String,
    change: &'static str,
}
impl Slice {
    fn new(part: Part, start: u64, bytes: u64, fs: &str, change: &'static str) -> Self {
        Self {
            part,
            start,
            bytes,
            fs: fs.into(),
            path: String::new(),
            change,
        }
    }
    fn name(&self) -> &'static str {
        match self.part {
            Part::Existing(role) => match role {
                PartRole::Efi => t("part.efi"),
                PartRole::Windows => "Windows",
                PartRole::Linux => "Linux",
                PartRole::Recovery => t("part.recovery"),
                PartRole::Reserved => t("part.reserved"),
                PartRole::Swap => t("part.swap"),
                PartRole::Data => t("part.data"),
            },
            Part::Boot => t("part.boot"),
            Part::Free => t("part.free"),
            Part::Nidara => "Nidara",
        }
    }
    fn ink(&self) -> nk::CapacityInk {
        use nk::CapacityInk::*;
        match self.part {
            Part::Existing(PartRole::Efi) | Part::Boot => Warning,
            Part::Existing(PartRole::Recovery) => Danger,
            Part::Existing(_) => Neutral,
            Part::Free => Free,
            Part::Nidara => Accent,
        }
    }
    fn format(&self) -> &str {
        match self.fs.as_str() {
            "" => "—",
            "vfat" => "FAT32",
            "ntfs" => "NTFS",
            "crypto_LUKS" => "LUKS",
            "LVM2_member" => "LVM",
            fs => fs,
        }
    }
}

/// Partitions and gaps in disk order. Never invent content for a blocked device.
fn slices(d: &Drive, after: Option<&Plan>) -> Vec<Slice> {
    if d.blocked.is_some() {
        return Vec::new();
    }
    let mut parts = Vec::new();
    if after.is_none_or(|p| p.mode == Mode::Alongside) {
        for p in &d.target.parts {
            let mut slice = Slice::new(
                Part::Existing(p.role),
                p.start,
                p.bytes,
                &p.fs,
                t("part.keep"),
            );
            slice.path = p.path.clone();
            if p.role != PartRole::Reserved {
                parts.push(slice);
            }
        }
    }
    if let Some(p) = after {
        let boot = ESP_MIB * MIB;
        parts.push(Slice::new(
            Part::Boot,
            p.start,
            boot,
            "vfat",
            t("part.create"),
        ));
        let mut root = Slice::new(
            Part::Nidara,
            p.start + boot,
            p.root_bytes,
            "Btrfs",
            t("part.create"),
        );
        if p.encrypted {
            root.fs = "Btrfs · LUKS".into();
        }
        parts.push(root);
    }
    if after.is_none_or(|p| p.mode == Mode::Alongside) {
        for (from, to) in d.target.gaps() {
            // The new partitions fill the gap they were placed in.
            let used = after.is_some_and(|p| (from..to).contains(&p.start));
            if to - from >= MIN_GAP && !used {
                parts.push(Slice::new(
                    Part::Free,
                    from,
                    to - from,
                    "",
                    t("part.available"),
                ));
            }
        }
    }
    parts.sort_by_key(|p| p.start);
    parts
}

fn bar(key: &str, parts: &[Slice], height: f64) -> nk::CapacityBar {
    let parts = parts
        .iter()
        .map(|p| {
            let part =
                nk::CapacityPart::new(p.name(), p.bytes as f64, p.ink()).detail(capacity(p.bytes));
            match p.part {
                Part::Boot | Part::Existing(PartRole::Efi | PartRole::Recovery) => part.unlisted(),
                _ => part,
            }
        })
        .collect();
    nk::CapacityBar::new(key, t("step.disk"), parts).thickness(height)
}

struct View<'a> {
    look: &'a WindowStyle,
    storage: &'a Storage,
    room: Room,
    /// The console keymap that will be active when the passphrase is asked for.
    keymap: &'a str,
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
    fn drive(&self, i: usize, d: &Drive, narrow: bool) -> Node {
        let active = self.storage.selected == Some(i);
        let k = |s: &str| format!("disk/{i}/{s}");
        let mut details = vec![self.heading(&k("name"), &d.name).wrap().into()];
        let full = self.room.large() || d.target.kind != TargetKind::Preview;
        let kind = if d.kind.is_empty() {
            t("disk.generic")
        } else {
            d.kind
        };
        let mut label = format!("{} · {kind}", size(d.size));
        if full {
            label.push_str(&format!(" · {}", d.target.path));
        }
        details.push(
            self.text(&k("info"), &label)
                .ink(Ink::Secondary)
                .wrap()
                .into(),
        );
        let status = d.status();
        if !full {
            // Three in a row leave no width for both: each on a line of its own.
            let lines = if narrow {
                status.replace(" · ", "\n")
            } else {
                status.clone()
            };
            details.push(
                self.text(&k("os"), &lines)
                    .ink(Ink::Secondary)
                    .wrap()
                    .into(),
            );
        }
        let gap = if full { Space::S4 } else { Space::S2 };
        let row = nk::Row::new(
            k("row"),
            vec![
                drive_icon(&k("icon")),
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
            children.push(bar(&k("mini"), &slices(d, None), 8.).into());
            children.push(
                self.text(&k("os"), &status)
                    .ink(Ink::Secondary)
                    .wrap()
                    .into(),
            );
        }
        let content = nk::Column::new(k("content"), children)
            .gap(Space::S2)
            .justify(nk::Justify::Center)
            .padding(Padding::all(if self.room.large() {
                Space::S5
            } else {
                Space::S3
            }));
        let name = format!("{} · {} · {}", d.name, label, d.target.path);
        let button = nk::Button::with_child(k("select"), name, "choose-disk", content)
            .value(Value::Index(i))
            .role(nk::Role::Radio)
            .marked(active)
            .description(status);
        nk::Group::new(k("card"), button).into()
    }
    /// The two ways to use a disk that holds something, each with what it does to it.
    fn methods(&self, d: &Drive) -> Node {
        let keep = match d.area(Mode::Alongside) {
            Ok(area) => {
                let size = capacity((area.root + ESP_MIB) * MIB);
                match d.os() {
                    Some(os) => tf("disk.keep", &[("os", os), ("size", &size)]),
                    None => tf("disk.keep-data", &[("size", &size)]),
                }
            }
            // Why the way that keeps the other system is off, and how to get it.
            Err(PlanError::TooSmall) => {
                let size = capacity((MIN_ROOT_MIB + ESP_MIB + 1) * MIB);
                format!(
                    "{} {}",
                    tf("disk.no-room", &[("size", &size)]),
                    if d.has(PartRole::Windows) {
                        t("disk.shrink-windows")
                    } else {
                        t("disk.shrink-other")
                    }
                )
            }
            Err(_) => t("disk.mbr").into(),
        };
        let ways = [
            ("alongside", Mode::Alongside, keep),
            ("whole", Mode::Entire, t("disk.erase").into()),
        ];
        let columns = if self.room.wide() { 2 } else { 1 };
        let cards = ways.into_iter().map(|(key, mode, what)| {
            let k = |s: &str| format!("{key}/{s}");
            let on = self.storage.mode == Some(mode);
            let able = d.area(mode).is_ok();
            let ink = if able { Ink::Primary } else { Ink::Disabled };
            let words = nk::Column::new(
                k("words"),
                vec![
                    self.heading(&k("title"), &mode_label(mode, d))
                        .ink(ink)
                        .wrap()
                        .into(),
                    self.text(&k("what"), &what)
                        .ink(Ink::Secondary)
                        .wrap()
                        .into(),
                ],
            )
            .gap(Space::S1)
            .grow();
            let content = nk::Row::new(
                k("row"),
                vec![
                    words.into(),
                    nk::CheckButton::radio_drawn(k("mark"), on).into(),
                ],
            )
            .align(Align::Center)
            .gap(Space::S3)
            .padding(Padding::symmetric(Space::S2, self.room.inset()));
            nk::Group::new(
                k("card"),
                nk::Button::with_child(key, mode_label(mode, d), key, content)
                    .role(nk::Role::Radio)
                    .marked(on)
                    .description(what)
                    .enabled(able),
            )
            .into()
        });
        let cards = self.cards("methods", cards.collect(), columns, self.pair_gap());
        nk::Column::new(
            "method",
            [self.heading("method-title", t("disk.method")).into()]
                .into_iter()
                .chain(cards)
                .collect(),
        )
        .gap(Space::S2)
        .into()
    }
    /// Between the disk now and as it will be, with the arrow in it. The methods above keep it
    /// too, so that the edges of the four cards meet.
    fn pair_gap(&self) -> Space {
        if self.room.large() {
            Space::S8
        } else if self.room.wide() {
            Space::S6
        } else {
            self.room.gap()
        }
    }
    /// Cards in rows of `columns`, all as wide, and in a row all as tall.
    fn cards(&self, key: &str, cards: Vec<Node>, columns: usize, gap: Space) -> Vec<Node> {
        let room = self.room;
        let width = room.column(columns, room.padding(), self.look.tokens.spacing.px(gap));
        let mut cards = cards.into_iter().enumerate().peekable();
        let mut rows = Vec::new();
        while cards.peek().is_some() {
            let row = cards
                .by_ref()
                .take(columns)
                .map(|(i, card)| {
                    nk::Column::new(format!("{key}/slot/{i}"), vec![card.grow()])
                        .width(width)
                        .into()
                })
                .collect();
            let row = nk::Row::new(format!("{key}/{}", rows.len()), row).gap(gap);
            rows.push(row.into());
        }
        rows
    }
    fn panel(&self, d: &Drive, plan: Option<&Plan>) -> Node {
        let large = self.room.large();
        let key = if plan.is_some() { "after" } else { "before" };
        let k = |s: &str| format!("{key}/{s}");
        let parts = slices(d, plan);
        let (title, subtitle) = match plan {
            Some(p) => (
                t("disk.after"),
                tf("disk.for-nidara", &[("size", &capacity(p.root_bytes))]),
            ),
            None => (t("disk.before"), d.target.path.clone()),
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
            bar(&k("bar"), &parts, if large { 36. } else { 20. }).into(),
        ];
        let mut rows = vec![];
        for (i, p) in parts.iter().enumerate() {
            let name = |s: &str| k(&format!("{i}/{s}"));
            let mut cells = vec![
                nk::CapacityBar::dot(name("dot"), p.ink()),
                self.text(&name("label"), p.name()).into(),
            ];
            if large && self.room.width() >= 1400. && !p.path.is_empty() {
                cells.push(
                    self.text(&name("device"), p.path.trim_start_matches("/dev/"))
                        .ink(Ink::Secondary)
                        .into(),
                );
            }
            cells.push(nk::Spacer::new(name("space")).grow().into());
            cells.push(
                self.text(&name("type"), p.format())
                    .ink(Ink::Secondary)
                    .width(if large { 112. } else { 88. })
                    .into(),
            );
            if large {
                let action = if plan.is_some() {
                    p.change
                } else if p.part == Part::Free {
                    t("part.space")
                } else {
                    t("part.partition")
                };
                cells.push(
                    self.text(&name("action"), action)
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
                    } else if self.room.height() < 660. {
                        24.
                    } else {
                        26.
                    })
                    .gap(Space::S2)
                    .align(Align::Center)
                    .into(),
            );
        }
        children.push(nk::Column::new(k("parts"), rows).into());
        let inset = self.room.inset();
        nk::Group::new(
            k("card"),
            nk::Column::new(k("panel"), children)
                .gap(if large {
                    Space::S5
                } else if self.room.height() < 660. {
                    Space::S2
                } else {
                    Space::S3
                })
                .padding(Padding::all(inset)),
        )
        .grow()
        .into()
    }
    fn phrase(&self) -> Vec<Node> {
        let s = self.storage;
        let width = self.room.scale(370., 460.);
        let mut rows: Vec<Node> = PHRASE
            .iter()
            .enumerate()
            .map(|(i, &(key, label, action, reveal))| {
                super::credentials::field(
                    self.look,
                    super::credentials::Field {
                        key,
                        label: t(label),
                        action,
                        reveal,
                        visible: s.visible[i],
                    },
                    width,
                )
            })
            .collect();
        let hint = tf("crypt.note", &[("keymap", self.keymap)]);
        let (note, ink) = s
            .phrase_problem()
            .map_or((hint.as_str(), Ink::Secondary), |(key, ink)| (t(key), ink));
        rows.push(
            self.text("phrase-note", note)
                .ink(ink)
                .wrap()
                .margin_resolved(4., 12., 12., 12.)
                .into(),
        );
        rows
    }
    fn config(&self, d: &Drive) -> Vec<Node> {
        let s = self.storage;
        let mut body = Vec::new();
        if !d.target.empty() {
            body.push(self.methods(d));
        }
        let plan = s.plan();
        body.extend(plan.as_ref().and_then(|p| self.impact(p)));
        let before = self.panel(d, None);
        let after = if let Some(p) = &plan {
            self.panel(d, Some(p))
        } else {
            nk::Group::new(
                "pending",
                nk::Column::new(
                    "pending-content",
                    vec![
                        self.heading("after-title", t("disk.after")).into(),
                        self.text("how", t("disk.how"))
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
            let gap = self.pair_gap();
            let width = self
                .room
                .column(2, self.room.padding(), self.look.tokens.spacing.px(gap));
            let panel = |key: &str, n: Node| nk::Column::new(key, vec![n]).width(width).into();
            let pair = nk::Row::new(
                "compare",
                vec![panel("left", before), panel("right", after)],
            )
            .gap(gap);
            let arrow = nk::Image::new("arrow", "nd-pan-end", 18.).ink(Ink::Secondary);
            body.push(
                nk::Overlay::new("pair", pair)
                    .layer(Align::Center, Align::Center, Padding::default(), arrow)
                    .into(),
            );
        } else {
            body.extend([before, after]);
        }
        if plan.is_some() {
            body.push(self.encryption());
        }
        body
    }
    fn encryption(&self) -> Node {
        let s = self.storage;
        let label = t("crypt.switch");
        let switch = nk::ListRow::new(
            "crypt",
            label,
            self.look.types.style(Type::Body, Weight::Semibold),
        )
        .subtitle(
            t("crypt.hint"),
            self.look.types.style(Type::Small, Weight::Regular),
        )
        .trailing(nk::Switch::new(
            "encryption",
            label,
            "encryption",
            s.encrypted,
        ));
        let mut card = vec![switch.into()];
        if s.encrypted {
            card.extend(self.phrase());
        }
        nk::Group::new("encryption-card", nk::Column::new("options", card)).into()
    }
    /// What the chosen method's card has not said: what is lost, or how to reach Windows.
    fn impact(&self, p: &Plan) -> Option<Node> {
        let small = self.look.types.style(Type::Small, Weight::Regular);
        if p.erased {
            Some(nk::InlineFeedback::warning("impact", p.message.as_str(), small).into())
        } else if p.mode == Mode::Alongside && p.drive.os().is_some() {
            Some(nk::InlineFeedback::info("impact", t("impact.boot"), small).into())
        } else {
            None
        }
    }
}
/// How many drives stand in a row: as many as fit, in rows as even as they can be (four are
/// two and two, never three and one). The page scrolls down for the rest.
fn columns(drives: usize, width: f64, gap: f64) -> usize {
    const LEAST: f64 = 236.;
    let fit = (((width + gap) / (LEAST + gap)) as usize).clamp(1, 4);
    let rows = drives.div_ceil(fit).max(1);
    drives.div_ceil(rows).max(1)
}
pub fn view(look: &WindowStyle, storage: &Storage, room: Room, keymap: &str) -> Vec<Node> {
    let v = View {
        look,
        storage,
        room,
        keymap,
    };
    let mut body = vec![
        nk::Column::new(
            "disk-intro",
            vec![
                nk::Label::new(
                    "heading",
                    t("disk.title"),
                    look.types.style(Type::Title1, Weight::Bold),
                )
                .into(),
                nk::Label::new(
                    "hint",
                    t("disk.hint"),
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
        body.push(v.text("loading", t("disk.loading")).into());
        return body;
    }
    if let Some(notice) = storage.notice {
        body.push(v.text("inventory-notice", t(notice)).wrap().into());
    }
    let available: Vec<_> = storage
        .drives
        .iter()
        .enumerate()
        .filter(|(_, d)| d.blocked.is_none())
        .collect();
    let columns = columns(
        available.len(),
        room.width() - 2. * room.padding(),
        look.tokens.spacing.px(room.gap()),
    );
    let narrow = columns > 2 && !room.large();
    let cards = available
        .iter()
        .map(|&(i, d)| v.drive(i, d, narrow))
        .collect();
    body.extend(v.cards("drives", cards, columns, room.gap()));
    if let Some(d) = storage.drive() {
        body.extend(v.config(d));
    } else if !available.is_empty() {
        body.push(
            v.text("pick", t("disk.pick"))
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
                    .leading(drive_icon(&format!("blocked-icon/{i}")))
                    .subtitle(t(reason), look.types.style(Type::Small, Weight::Regular)),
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
                t("disk.rescan"),
                "rescan",
                look.types.style(Type::Small, Weight::Medium),
            )
            .into(),
        );
    }
    body
}

pub fn allocation(compact: bool, plan: &Plan) -> Node {
    let parts = slices(plan.drive, Some(plan));
    bar("allocation", &parts, if compact { 8. } else { 10. })
        .legend()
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
            for mode in [Mode::Entire, Mode::Alongside] {
                assert!(d.target.area(mode).is_err());
            }
            assert_eq!(d.target.identity, None);
            assert_eq!(d.target.empty(), i == 2);
            assert_eq!(d.os(), [Some("Windows"), Some("Linux"), None][i]);
        }
        for i in [0, 1] {
            s.act("choose-disk", Some(Value::Index(i)));
            assert!(!s.ready(), "a disk with data waits for a decision");
            s.act("alongside", None);
            let plan = s.plan().unwrap();
            assert!(!plan.erased);
            let before = slices(plan.drive, None);
            let after = slices(plan.drive, Some(&plan));
            for kept in before.iter().filter(|p| p.part != Part::Free) {
                assert!(
                    after
                        .iter()
                        .any(|p| p.path == kept.path && p.bytes == kept.bytes)
                );
            }
            assert!(after.iter().any(|p| p.part == Part::Boot));
            assert!(!after.iter().any(|p| p.part == Part::Free));
            for pair in after.windows(2) {
                assert!(pair[0].start + pair[0].bytes <= pair[1].start);
            }
            s.act("whole", None);
            let plan = s.plan().unwrap();
            assert!(plan.erased && plan.message.contains(plan.drive.os().unwrap()));
            assert_eq!(slices(plan.drive, Some(&plan)).len(), 2);
        }
        s.act("choose-disk", Some(Value::Index(2)));
        assert!(s.ready() && !s.plan().unwrap().erased);
    }

    #[test]
    fn any_number_of_drives_fills_even_rows() {
        let row = |width| [1, 2, 3, 4, 5, 6, 7, 9].map(|n| columns(n, width, 12.));
        assert_eq!(row(794.), [1, 2, 3, 2, 3, 3, 3, 3]);
        assert_eq!(row(1500.), [1, 2, 3, 4, 3, 3, 4, 3]);
        assert_eq!(row(500.), [1, 2, 2, 2, 2, 2, 2, 2]);
        assert_eq!(row(300.), [1; 8]);
    }

    #[test]
    fn every_system_on_a_disk_is_named_and_the_free_space_decides() {
        let mut s = Storage {
            drives: cases(),
            ..Storage::default()
        };
        // 5 GB free beside Windows, Linux and files: only the whole disk, saying what goes.
        s.act("choose-disk", Some(Value::Index(0)));
        s.act("alongside", None);
        assert!(s.plan().is_none(), "nothing is chosen for the person");
        assert!(matches!(
            s.drives[0].area(Mode::Alongside),
            Err(PlanError::TooSmall)
        ));
        s.act("whole", None);
        let message = s.plan().unwrap().message;
        assert!(message.contains("Windows") && message.contains("Linux"));
        // With room, every partition stays and Nidara takes the free part alone.
        s.act("choose-disk", Some(Value::Index(1)));
        s.act("alongside", None);
        let plan = s.plan().unwrap();
        assert!(!plan.erased && plan.message.contains(t("impact.boot")));
        let end = plan.drive.target.parts.last().unwrap();
        assert!(plan.start >= end.start + end.bytes);
        // MBR: the whole disk or nothing. Too small: not offered.
        s.act("choose-disk", Some(Value::Index(2)));
        s.act("alongside", None);
        assert!(s.plan().is_none());
        s.act("choose-disk", Some(Value::Index(3)));
        assert_eq!(s.selected, Some(2));
    }

    #[test]
    fn erasing_the_boot_partition_of_a_windows_elsewhere_is_said() {
        let mut s = Storage {
            drives: cases(),
            ..Storage::default()
        };
        let other = s.drives[4].target.path.clone();
        for (i, said) in [(0, true), (2, false), (4, false)] {
            s.act("choose-disk", Some(Value::Index(i)));
            s.act("whole", None);
            let message = s.plan().unwrap().message;
            // A disk's own erase names its own path once.
            assert_eq!(message.contains(&other) && i != 4, said, "{message}");
        }
        s.act("choose-disk", Some(Value::Index(1)));
        s.act("alongside", None);
        assert!(!s.plan().unwrap().message.contains(&other));
        s.act("whole", None);
        assert!(s.plan().unwrap().message.contains(&other));
    }

    #[test]
    fn a_disk_without_room_keeps_only_the_whole_disk() {
        let mut s = Storage {
            drives: samples(),
            ..Storage::default()
        };
        s.drives[0].target.parts[3].bytes += 270 * GB;
        s.drives[1].target.gpt = false;
        for i in [0, 1] {
            s.act("choose-disk", Some(Value::Index(i)));
            s.act("alongside", None);
            assert!(s.plan().is_none());
            s.act("whole", None);
            assert!(s.ready());
        }
    }

    #[test]
    fn encryption_needs_a_typeable_passphrase_twice() {
        let mut s = Storage {
            drives: samples(),
            ..Storage::default()
        };
        let secret = |text: &str| Some(Value::Secret(text.to_owned().into()));
        s.act("choose-disk", Some(Value::Index(2)));
        assert_eq!(s.passphrase(), None);
        s.act("encryption", None);
        assert!(!s.ready());
        for (first, second, ready) in [
            ("corta", "corta", false),
            ("contraseña larga", "contraseña larga", false),
            ("clave de prueba", "", false),
            ("clave de prueba", "clave de pruebA", false),
            ("clave de prueba", "clave de prueba", true),
        ] {
            s.act("phrase", secret(first));
            s.act("phrase-confirm", secret(second));
            assert_eq!(s.ready(), ready, "{first} / {second}");
        }
        for (length, ready) in [(511, true), (512, false)] {
            let mut s = Storage {
                drives: samples(),
                ..Storage::default()
            };
            s.act("choose-disk", Some(Value::Index(2)));
            s.act("encryption", None);
            s.act("phrase", secret(&"a".repeat(length)));
            s.act("phrase-confirm", secret(&"a".repeat(length)));
            assert_eq!(s.ready(), ready, "{length} bytes");
        }
        assert_eq!(s.passphrase(), Some("clave de prueba"));
        s.act("encryption", None);
        s.act("encryption", None);
        assert!(!s.ready(), "turning it off forgets the passphrase");
        s.act("phrase", secret("clave de prueba"));
        s.act("choose-disk", Some(Value::Index(1)));
        assert_eq!(s.passphrase(), None);
    }

    #[test]
    fn verified_disk_uses_exact_geometry() {
        let mut s = Storage {
            drives: samples(),
            ..Storage::default()
        };
        let d = &mut s.drives[2];
        d.target.kind = TargetKind::WholeDisk;
        d.target.path = "/dev/vda".into();
        d.target.bytes = 32 << 30;
        s.act("choose-disk", Some(Value::Index(2)));
        assert!(!s.ready(), "a real disk needs an identity");
        s.drives[2].target.identity = Some("vm-disk".into());
        let plan = s.plan().unwrap();
        assert_eq!(plan.root_bytes, (32768 - ESP_MIB - 2) * MIB);
        assert_eq!(slices(plan.drive, Some(&plan))[0].bytes, ESP_MIB * MIB);
    }
}
