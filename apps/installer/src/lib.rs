// SPDX-License-Identifier: GPL-3.0-or-later
//! Pure offline planning. No device discovery, IO, passwords or execution.
use serde_json::{Value, json};

/// Borrow the already protected hash until the backend writes --creds.
/// Never attach this payload to the plan, diagnostics or the normal config.
#[derive(serde::Serialize)]
pub struct Credentials<'a> {
    users: [User<'a>; 1],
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

pub fn account_problem(u: &str, h: &str) -> Option<&'static str> {
    if u.is_empty() {
        Some("Escribe un nombre de usuario")
    } else if RESERVED.contains(&u) {
        Some("Este usuario está reservado. Elige otro.")
    } else if u.len() > 32
        || u.starts_with(|c: char| c == '-' || c.is_ascii_digit())
        || !u
            .bytes()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, b'_' | b'-'))
    {
        Some(
            "Usuario de hasta 32 caracteres. Empieza con minúscula o guion bajo y usa minúsculas, números o guiones.",
        )
    } else if h.is_empty()
        || h.len() > 63
        || h.starts_with('-')
        || h.ends_with('-')
        || !h.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-')
    {
        Some(
            "Revisa el nombre del equipo en Opciones adicionales. Usa letras sin acentos, números y guiones interiores.",
        )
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
pub enum Filesystem {
    Btrfs,
    Ext4,
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mode {
    Entire,
    Alongside,
    Manual,
}

/// Determined by inventory, never inferred from the device name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TargetKind {
    WholeDisk,
    Partition,
    LiveMedium,
    Preview,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Target {
    pub path: String,
    pub identity: Option<String>,
    pub bytes: u64,
    pub sector_bytes: u32,
    pub empty: bool,
    pub kind: TargetKind,
}

#[derive(Clone, Debug)]
pub struct InstallPlan {
    pub target: Target,
    pub mode: Mode,
    pub filesystem: Filesystem,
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
}
/// One source for the choices shown by Region and the values in the plan.
pub struct Layout {
    pub code: &'static str,
    pub name: &'static str,
    pub regions: &'static str,
    pub labels: Vec<&'static str>,
    choices: Vec<Keyboard>,
}
pub static KEYBOARDS: std::sync::LazyLock<Vec<Layout>> = std::sync::LazyLock::new(|| {
    let mut list = Vec::new();
    for row in include_str!("../data/keyboards.tsv").lines() {
        let mut fields = row.split('\t');
        let mut field = || fields.next().expect("generated XKB table");
        let (layout, variant, name, console, regions) =
            (field(), field(), field(), field(), field());
        if variant.is_empty() {
            list.push(Layout {
                code: layout,
                name,
                regions,
                labels: vec![],
                choices: vec![],
            });
        }
        let group = list.last_mut().unwrap();
        assert_eq!(group.code, layout);
        group.labels.push(if variant.is_empty() {
            "Predeterminada"
        } else {
            name
        });
        group.choices.push(Keyboard {
            layout,
            variant,
            console,
        });
    }
    list
});
impl Keyboard {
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
const ROOT_START: u64 = 1 + ESP_MIB;
const MIN_ROOT: u64 = 8 * 1024;

impl InstallPlan {
    /// Check the fresh inventory against the exact selection shown at review.
    /// The first VM path supports only an empty, whole disk without encryption.
    pub fn root_mib(&self, current: &Target) -> Result<u64, PlanError> {
        if self.mode != Mode::Entire || self.encrypted || !self.target.empty {
            return Err(PlanError::UnsupportedLayout);
        }
        if current != &self.target {
            return Err(PlanError::InvalidTarget);
        }
        current.empty_root_mib()
    }
}
impl Target {
    /// Shared by discovery and final planning. Never offer an invalid target.
    pub fn empty_root_mib(&self) -> Result<u64, PlanError> {
        if !self.empty {
            return Err(PlanError::UnsupportedLayout);
        }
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
        // Reserve the final MiB for the backup GPT and round down.
        (self.bytes / MIB)
            .checked_sub(ROOT_START + 1)
            .filter(|n| *n >= MIN_ROOT)
            .ok_or(PlanError::TooSmall)
    }
}
impl InstallPlan {
    fn disk_config(&self, current: &Target) -> Result<Value, PlanError> {
        let root = self.root_mib(current)?;
        let mib = |n: u64| json!({"value":n,"unit":"MiB","sector_size":{"value":current.sector_bytes,"unit":"B"}});
        let btrfs = self.filesystem == Filesystem::Btrfs;
        let mut volumes = Vec::new();
        if btrfs {
            for (name, path) in [
                ("@", "/"),
                ("@home", "/home"),
                ("@log", "/var/log"),
                ("@pkg", "/var/cache/pacman/pkg"),
                ("@snapshots", "/.snapshots"),
            ] {
                volumes.push(json!({"name":name,"mountpoint":path}));
            }
        }
        // obj_id is a plan-local reference, not a GPT or filesystem UUID.
        let esp = json!({
            "obj_id": "00000000-0000-4000-8000-000000000001",
            "status": "create", "type": "primary", "dev_path": null,
            "start": mib(1), "size": mib(ESP_MIB), "fs_type": "fat32",
            "mountpoint": "/boot", "mount_options": [], "flags": ["boot","esp"], "btrfs": []
        });
        let system = json!({
            "obj_id": "00000000-0000-4000-8000-000000000002",
            "status": "create", "type": "primary", "dev_path": null,
            "start": mib(ROOT_START), "size": mib(root),
            "fs_type": if btrfs { "btrfs" } else { "ext4" },
            "mountpoint": (!btrfs).then_some("/"),
            "mount_options": if btrfs { vec!["compress=zstd"] } else { vec![] },
            "flags": [], "btrfs": volumes
        });
        Ok(json!({
            "config_type": "manual_partitioning",
            "device_modifications": [{
                "device": current.path, "wipe": true, "partitions": [esp, system]
            }]
        }))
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

    /// A single administrative user. Leave the root password unset.
    pub fn credentials<'a>(&'a self, hash: &'a str) -> Result<Credentials<'a>, PlanError> {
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
        })
    }
}

#[cfg(test)]
mod plan_tests;
