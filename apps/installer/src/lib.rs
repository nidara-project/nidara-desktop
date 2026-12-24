// SPDX-License-Identifier: GPL-3.0-or-later
//! Pure offline planning. No device discovery, IO, passwords or execution.
use serde_json::{Value, json};

/// Borrow the already protected hash until the backend writes --creds.
/// Never attach this payload to the plan, diagnostics or the normal config.
#[derive(serde::Serialize)]
pub struct Credentials<'a> {
    users: [User<'a>; 1],
    /// Only for an encrypted root. archinstall hands it to cryptsetup.
    #[serde(skip_serializing_if = "Option::is_none")]
    encryption_password: Option<&'a str>,
}
#[derive(serde::Serialize)]
struct User<'a> {
    username: &'a str,
    sudo: bool,
    enc_password: &'a str,
}

const RESERVED: &[&str] = &[
    "root",
    "daemon",
    "bin",
    "sys",
    "sync",
    "games",
    "man",
    "lp",
    "mail",
    "news",
    "uucp",
    "proxy",
    "www-data",
    "backup",
    "list",
    "irc",
    "gnats",
    "nobody",
    "systemd-network",
    "systemd-resolve",
    "messagebus",
    "systemd-timesync",
    "avahi",
    "polkitd",
    "rtkit",
    "live",
];

/// The key of what is wrong, in the interface's catalogue.
pub fn account_problem(u: &str, h: &str) -> Option<&'static str> {
    if u.is_empty() {
        Some("account.need-login")
    } else if RESERVED.contains(&u) {
        Some("account.reserved")
    } else if u.len() > 32
        || u.starts_with(|c: char| c == '-' || c.is_ascii_digit())
        || !u
            .bytes()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, b'_' | b'-'))
    {
        Some("account.bad-login")
    } else if h.is_empty()
        || h.len() > 63
        || h.starts_with('-')
        || h.ends_with('-')
        || !h.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-')
    {
        Some("account.bad-host")
    } else {
        None
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kernel {
    Linux,
    Lts,
    Zen,
}
impl Kernel {
    pub fn package(self) -> &'static str {
        match self {
            Self::Linux => "linux",
            Self::Lts => "linux-lts",
            Self::Zen => "linux-zen",
        }
    }
    fn drivers(self) -> &'static [&'static str] {
        match self {
            Self::Linux => &["nvidia-open"],
            Self::Lts => &["nvidia-open-lts"],
            Self::Zen => &["nvidia-open-dkms", "dkms", "linux-zen-headers"],
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mode {
    Entire,
    /// A new EFI partition and a new root in unallocated space. Nothing else changes.
    Alongside,
}

/// Determined by inventory, never inferred from the device name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TargetKind {
    WholeDisk,
    Preview,
}

/// What an existing partition is for, from its GPT type and its filesystem.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PartRole {
    Efi,
    Windows,
    Linux,
    Recovery,
    /// Microsoft's reserved partition or an MBR container: kept, but not shown.
    Reserved,
    Swap,
    Data,
}

/// A partition found by the inventory. Offsets are exact bytes from the start of the disk.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
pub struct Existing {
    pub path: String,
    pub start: u64,
    pub bytes: u64,
    pub fs: String,
    #[serde(skip)]
    pub role: PartRole,
}

/// The whole snapshot is compared again before writing, partitions included.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
pub struct Target {
    pub path: String,
    pub identity: Option<String>,
    pub bytes: u64,
    pub sector_bytes: u32,
    #[serde(skip)]
    pub kind: TargetKind,
    pub gpt: bool,
    /// Signatures outside any partition, such as a filesystem on the bare disk.
    pub data: bool,
    pub parts: Vec<Existing>,
}

/// Where Nidara goes: the EFI partition at `start`, the root right after it. In MiB.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Area {
    pub start: u64,
    pub root: u64,
}

#[derive(Clone, Debug)]
pub struct InstallPlan {
    pub target: Target,
    pub mode: Mode,
    pub encrypted: bool,
    pub username: String,
    pub full_name: String,
    pub hostname: String,
    pub timezone: &'static str,
    pub locale: &'static str,
    pub keyboard: Keyboard,
    pub kernel: Kernel,
    pub nvidia: bool,
}

/// XKB choices are retained for desktop setup, independently of vconsole.
#[derive(Clone, Debug)]
pub struct Keyboard {
    pub layout: &'static str,
    pub variant: &'static str,
    pub console: &'static str,
    /// The characters that map puts on other keys: the disk's passphrase, typed here with the
    /// layout and at startup with the map, cannot have them.
    pub away: &'static str,
    /// Whether it writes a to z, which a user name needs.
    pub latin: bool,
}
/// One source for the choices shown by Region and the values in the plan.
pub struct Layout {
    pub code: &'static str,
    pub regions: &'static str,
    choices: Vec<Keyboard>,
}
#[allow(clippy::len_without_is_empty)]
impl Layout {
    pub fn len(&self) -> usize {
        self.choices.len()
    }
    /// The first one has no name: it is the layout itself.
    pub fn variants(&self) -> impl Iterator<Item = &'static str> {
        self.choices.iter().map(|k| k.variant)
    }
}
pub static KEYBOARDS: std::sync::LazyLock<Vec<Layout>> = std::sync::LazyLock::new(|| {
    let mut list = Vec::new();
    for row in include_str!("../data/keyboards.tsv").lines() {
        let mut fields = row.split('\t');
        let mut field = || fields.next().expect("generated XKB table");
        let (layout, variant, console, companion, away, regions) =
            (field(), field(), field(), field(), field(), field());
        if variant.is_empty() {
            list.push(Layout {
                code: layout,
                regions,
                choices: vec![],
            });
        }
        let group = list.last_mut().unwrap();
        assert_eq!(group.code, layout);
        group.choices.push(Keyboard {
            layout,
            variant,
            console,
            away,
            latin: companion == "latin",
        });
    }
    list
});
impl Keyboard {
    /// XKB's layout, variant and options. A layout without Latin letters goes second to the US
    /// one, with Alt+Shift between them: alone it could not type the account's name.
    pub fn xkb(&self) -> [String; 3] {
        if self.latin {
            [self.layout.into(), self.variant.into(), String::new()]
        } else {
            [
                format!("us,{}", self.layout),
                format!(",{}", self.variant),
                "grp:alt_shift_toggle".into(),
            ]
        }
    }
    pub fn new(layout: &str, index: usize) -> Option<Self> {
        KEYBOARDS
            .iter()
            .find(|k| k.code == layout)?
            .choices
            .get(index)
            .cloned()
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum PlanError {
    UnsupportedLayout,
    InvalidTarget,
    TooSmall,
    InvalidAccount,
    InvalidBase,
    InvalidCredential,
}

const MIB: u64 = 1024 * 1024;
/// The EFI system partition, mounted at /boot: systemd-boot keeps every installed kernel and
/// its initramfs here, and no update can grow it after the install.
pub const ESP_MIB: u64 = 1024;
/// What unlocking costs at every boot. It is cryptsetup's own default; archinstall's is 10 s.
pub const LUKS_ITER_MS: u32 = 2000;
/// The system takes about 5 GiB. The rest is room for updates and their snapshots.
pub const MIN_ROOT_MIB: u64 = 16 * 1024;

impl InstallPlan {
    /// Check the fresh inventory against the exact selection shown at review.
    pub fn area(&self, current: &Target) -> Result<Area, PlanError> {
        if current != &self.target {
            return Err(PlanError::InvalidTarget);
        }
        current.area(self.mode)
    }
}
impl Target {
    pub fn empty(&self) -> bool {
        self.parts.is_empty() && !self.data
    }
    /// Shared by discovery and final planning. Never offer an invalid target.
    pub fn area(&self, mode: Mode) -> Result<Area, PlanError> {
        let name = self.path.strip_prefix("/dev/").unwrap_or_default();
        if self.kind != TargetKind::WholeDisk
            || self.identity.as_ref().is_none_or(|id| id.trim().is_empty())
            || name.is_empty()
            || !name.bytes().all(|b| b.is_ascii_alphanumeric())
            || !matches!(self.sector_bytes, 512 | 4096)
            || !self.bytes.is_multiple_of(u64::from(self.sector_bytes))
        {
            return Err(PlanError::InvalidTarget);
        }
        self.measure(mode)
    }
    /// The geometry alone, which the preview's sample drives use too.
    pub fn measure(&self, mode: Mode) -> Result<Area, PlanError> {
        // The first MiB holds the GPT, the last one its backup.
        let end = (self.bytes / MIB).saturating_sub(1);
        let (start, end) = match mode {
            Mode::Entire => (1, end),
            Mode::Alongside if !self.gpt || self.parts.is_empty() => {
                return Err(PlanError::UnsupportedLayout);
            }
            Mode::Alongside => self
                .gaps()
                .into_iter()
                .map(|(from, to)| (from.div_ceil(MIB).max(1), (to / MIB).min(end)))
                .max_by_key(|(from, to)| to.saturating_sub(*from))
                .unwrap_or_default(),
        };
        end.checked_sub(start + ESP_MIB)
            .filter(|root| *root >= MIN_ROOT_MIB)
            .map(|root| Area { start, root })
            .ok_or(PlanError::TooSmall)
    }
    /// Byte ranges no partition covers, in disk order.
    pub fn gaps(&self) -> Vec<(u64, u64)> {
        let mut parts: Vec<_> = self
            .parts
            .iter()
            .map(|p| (p.start, p.start + p.bytes))
            .collect();
        parts.sort_unstable();
        parts.push((self.bytes, self.bytes));
        let mut gaps = Vec::new();
        let mut cursor = 0;
        for (start, end) in parts {
            if start > cursor {
                gaps.push((cursor, start));
            }
            cursor = cursor.max(end);
        }
        gaps
    }
}
impl InstallPlan {
    fn disk_config(&self, current: &Target) -> Result<Value, PlanError> {
        let area = self.area(current)?;
        let mib = |n: u64| json!({"value":n,"unit":"MiB","sector_size":{"value":current.sector_bytes,"unit":"B"}});
        // The root is always Btrfs with these subvolumes: snapshots depend on them, and
        // adding one later means reinstalling.
        let volumes: Vec<Value> = [
            ("@", "/"),
            ("@home", "/home"),
            ("@log", "/var/log"),
            ("@pkg", "/var/cache/pacman/pkg"),
            ("@snapshots", "/.snapshots"),
        ]
        .into_iter()
        .map(|(name, path)| json!({"name":name,"mountpoint":path}))
        .collect();
        // obj_id is a plan-local reference, not a GPT or filesystem UUID.
        let esp = json!({
            "obj_id": "00000000-0000-4000-8000-000000000001",
            "status": "create", "type": "primary", "dev_path": null,
            "start": mib(area.start), "size": mib(ESP_MIB), "fs_type": "fat32",
            "mountpoint": "/boot", "mount_options": [], "flags": ["boot","esp"], "btrfs": []
        });
        let system = json!({
            "obj_id": "00000000-0000-4000-8000-000000000002",
            "status": "create", "type": "primary", "dev_path": null,
            "start": mib(area.start + ESP_MIB), "size": mib(area.root),
            "fs_type": "btrfs", "mountpoint": null,
            "mount_options": ["compress=zstd"],
            "flags": [], "btrfs": volumes
        });
        let encrypted = self.encrypted.then(
            || json!({"encryption_type":"luks","partitions":[system["obj_id"]],"lvm_volumes":[],"iter_time":LUKS_ITER_MS}),
        );
        let mut disk = json!({
            "config_type": "manual_partitioning",
            "device_modifications": [{
                "device": current.path, "wipe": self.mode == Mode::Entire,
                "partitions": [esp, system]
            }]
        });
        if let Some(encryption) = encrypted {
            disk["disk_encryption"] = encryption;
        }
        Ok(disk)
    }

    /// Compile the ISO's trusted base.json. Never inherit remote repositories,
    /// commands, credentials or a disk layout from the template.
    pub fn offline_config(&self, base: &Value, current: &Target) -> Result<Value, PlanError> {
        if account_problem(&self.username, &self.hostname).is_some() {
            return Err(PlanError::InvalidAccount);
        }
        if base["version"] != "4.5"
            || base["script"] != "guided"
            || base["kernels"] != json!(["linux"])
            || base["profile_config"]["profile"]["main"] != "Minimal"
            || base["network_config"]["type"] != "nm"
            || base["bootloader_config"]["bootloader"] != "Systemd-boot"
            || base["swap"]["enabled"] != true
            || base["swap"]["algorithm"] != "zstd"
        {
            return Err(PlanError::InvalidBase);
        }
        let mut packages = base["packages"]
            .as_array()
            .ok_or(PlanError::InvalidBase)?
            .clone();
        for entry in &packages {
            let name = entry.as_str().ok_or(PlanError::InvalidBase)?;
            if !name.starts_with(|c: char| c.is_ascii_lowercase() || c.is_ascii_digit())
                || !name
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b"@._+-".contains(&b))
            {
                return Err(PlanError::InvalidBase);
            }
        }
        if self.nvidia {
            for package in self.kernel.drivers().iter().chain(&[
                "nvidia-utils",
                "egl-wayland",
                "libva-nvidia-driver",
            ]) {
                if !packages.iter().any(|p| p == package) {
                    packages.push(json!(package));
                }
            }
        }
        let mut config = json!({
            "silent":true,"ntp":false,"hostname":self.hostname,"timezone":self.timezone,
            "locale_config":{"kb_layout":self.keyboard.console,"sys_lang":self.locale,"sys_enc":"UTF-8"},
            "kernels":[self.kernel.package()],"packages":packages,"disk_config":self.disk_config(current)?,
            "custom_commands":[],"mirror_config":{"mirror_regions":{},"custom_servers":[],"optional_repositories":[],"custom_repositories":[]}
        });
        for key in [
            "version",
            "script",
            "profile_config",
            "network_config",
            "bootloader_config",
            "swap",
            "pacman_config",
        ] {
            if let Some(value) = base.get(key) {
                config[key] = value.clone();
            }
        }
        Ok(config)
    }

    /// A single administrative user. Leave the root password unset. The passphrase is
    /// present exactly when the plan encrypts the root.
    pub fn credentials<'a>(
        &'a self,
        hash: &'a str,
        passphrase: Option<&'a str>,
    ) -> Result<Credentials<'a>, PlanError> {
        if self.encrypted != passphrase.is_some_and(|p| !p.is_empty()) {
            return Err(PlanError::InvalidCredential);
        }
        if account_problem(&self.username, &self.hostname).is_some() {
            return Err(PlanError::InvalidAccount);
        }
        let Some((salt, digest)) = hash.strip_prefix("$6$").and_then(|s| s.split_once('$')) else {
            return Err(PlanError::InvalidCredential);
        };
        if !(1..=16).contains(&salt.len())
            || digest.len() != 86
            || !salt
                .bytes()
                .chain(digest.bytes())
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'/'))
        {
            return Err(PlanError::InvalidCredential);
        }
        Ok(Credentials {
            users: [User {
                username: &self.username,
                sudo: true,
                enc_password: hash,
            }],
            encryption_password: passphrase,
        })
    }
}

#[cfg(test)]
mod plan_tests;
