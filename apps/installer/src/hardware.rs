// SPDX-License-Identifier: GPL-3.0-or-later
//! Read-only inventory for the live ISO. No mounts, partitioning or installation.
use super::{disk::Drive, system::Adapter};
#[cfg(any(feature = "qemu-offline", test))]
use nidara_installer::{PlanError, Target, TargetKind};
use serde_json::Value;
use std::sync::mpsc::{self, Receiver, TryRecvError};
#[cfg(feature = "qemu-offline")]
use std::{fs, path::Path};

#[derive(Default)]
pub struct Platform {
    pub cpu: Option<String>,
    pub ram_mib: Option<u64>,
    pub secure_boot: Option<bool>,
}
#[cfg(any(feature = "qemu-offline", test))]
fn platform(cpu: &str, memory: &str, efi: impl Fn(&str) -> Option<u8>) -> Platform {
    let cpu = cpu
        .lines()
        .filter_map(|line| line.split_once(':'))
        .find(|(k, _)| k.trim() == "model name")
        .map(|(_, v)| v.trim().to_owned());
    let ram_mib = memory.lines().find_map(|line| {
        let kib = line
            .strip_prefix("MemTotal:")?
            .trim()
            .strip_suffix("kB")?
            .trim()
            .parse::<u64>()
            .ok()?;
        Some(kib.saturating_add(512) / 1024)
    });
    let secure_boot = match (efi("SecureBoot"), efi("SetupMode")) {
        (Some(1), Some(0)) => Some(true),
        (Some(0), _) | (_, Some(1)) => Some(false),
        _ => None,
    };
    Platform {
        cpu,
        ram_mib,
        secure_boot,
    }
}

pub struct Inventory {
    pub platform: Platform,
    pub drives: Vec<Drive>,
    pub adapters: Vec<Adapter>,
    pub base: Value,
}
pub type Scan = Result<Inventory, &'static str>;
const FAILED: &str = "No se pudo leer el inventario de discos. Vuelve a detectar las unidades.";
#[cfg(any(feature = "qemu-offline", test))]
const ORIGIN: &str =
    "No se ha podido identificar el medio de arranque. La selección está bloqueada.";
#[cfg(any(feature = "qemu-offline", test))]
const USED: &str = "Contiene particiones o datos. Solo se admiten discos vacíos.";
#[cfg(any(feature = "qemu-offline", test))]
const UNVERIFIED: &str = "No se ha podido verificar que la unidad esté vacía.";

#[derive(Default)]
pub struct Worker(Option<Receiver<Scan>>);
impl Worker {
    pub fn poll(&mut self) -> Option<Scan> {
        if self.0.is_none() {
            let (send, recv) = mpsc::channel();
            self.0 = Some(recv);
            let _ = std::thread::Builder::new().spawn(move || {
                let _ = send.send(scan());
            });
        }
        let result = match self.0.as_ref()?.try_recv() {
            Err(TryRecvError::Empty) => return None,
            Err(TryRecvError::Disconnected) => Err(FAILED),
            Ok(result) => result,
        };
        self.0 = None;
        Some(result)
    }
}

#[cfg(feature = "qemu-offline")]
fn output(args: &[&str]) -> Option<Vec<u8>> {
    let result = std::process::Command::new("/usr/bin/timeout")
        .args(["--kill-after=1", "5"])
        .args(args)
        .env("LC_ALL", "C")
        .output()
        .ok()?;
    (result.status.success() && result.stderr.is_empty()).then_some(result.stdout)
}

#[cfg(not(feature = "qemu-offline"))]
fn scan() -> Scan {
    Err(FAILED)
}

#[cfg(feature = "qemu-offline")]
fn scan() -> Scan {
    if !super::backend::armed() {
        return Err(
            "La detección de discos solo está disponible al arrancar desde la ISO de Nidara.",
        );
    }
    if !Path::new("/sys/firmware/efi").is_dir() {
        return Err("Inicia la ISO en modo UEFI para instalar Nidara.");
    }
    let base = fs::read("/usr/share/nidara-installer/base.json")
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .ok_or("Falta el perfil de instalación de la ISO o no se puede leer.")?;
    let cmdline = fs::read_to_string("/proc/cmdline").map_err(|_| ORIGIN)?;
    let bytes = output(&[
        "/usr/bin/lsblk",
        "--json",
        "--bytes",
        "--tree",
        "--output",
        concat!(
            "NAME,PATH,TYPE,SIZE,LOG-SEC,DISK-SEQ,WWN,SERIAL,MODEL,TRAN,ROTA,RO,",
            "FSTYPE,PTTYPE,PTUUID,UUID,LABEL,MOUNTPOINTS"
        ),
    ])
    .ok_or(FAILED)?;
    let tree: Value = serde_json::from_slice(&bytes).map_err(|_| FAILED)?;
    let mut drives = disks(&tree, &cmdline, signatures)?;
    drives.retain(|d| super::backend::matches_disk(&d.target));
    if drives.len() != 1 {
        return Err("Se necesita el disco VirtIO de prueba de 32 GiB de Nidara.");
    }
    let pci = output(&["/usr/bin/lspci", "-Dnn"]).unwrap_or_default();
    let platform = platform(
        &fs::read_to_string("/proc/cpuinfo").unwrap_or_default(),
        &fs::read_to_string("/proc/meminfo").unwrap_or_default(),
        |key| {
            fs::read(format!(
                "/sys/firmware/efi/efivars/{key}-8be4df61-93ca-11d2-aa0d-00e098032b8c"
            ))
            .ok()?
            .get(4)
            .copied()
        },
    );
    Ok(Inventory {
        platform,
        drives,
        adapters: graphics(&String::from_utf8_lossy(&pci)),
        base,
    })
}

// lsblk may have no udev metadata for an unpartitioned device. Ask util-linux
// to LIST signatures, explicitly read-only. Only the live user can read raw
// block devices through its non-interactive sudo policy. Never prompt.
#[cfg(feature = "qemu-offline")]
fn signatures(path: &str) -> Option<bool> {
    let out = output(&[
        "/usr/bin/sudo",
        "-n",
        "/usr/bin/wipefs",
        "--no-act",
        "--json",
        "--output",
        "TYPE",
        "--",
        path,
    ])?;
    parse_signatures(&out)
}
#[cfg(any(feature = "qemu-offline", test))]
fn parse_signatures(out: &[u8]) -> Option<bool> {
    let report: Value = serde_json::from_slice(out).ok()?;
    Some(!report["signatures"].as_array()?.is_empty())
}

#[cfg(any(feature = "qemu-offline", test))]
fn number(v: &Value) -> Option<u64> {
    v.as_u64().or_else(|| v.as_str()?.parse().ok())
}
#[cfg(any(feature = "qemu-offline", test))]
fn text<'a>(node: &'a Value, key: &str) -> &'a str {
    node[key].as_str().unwrap_or("").trim()
}
#[cfg(any(feature = "qemu-offline", test))]
fn carries_medium(n: &Value, cmdline: &str) -> bool {
    n["mountpoints"].as_array().is_some_and(|a| {
        a.iter()
            .filter_map(Value::as_str)
            .any(|m| m == "/run/archiso" || m.starts_with("/run/archiso/"))
    }) || cmdline.split_ascii_whitespace().any(|arg| {
        let Some((key, value)) = arg.split_once('=') else {
            return false;
        };
        !value.is_empty()
            && match key {
                "archisosearchuuid" => value.eq_ignore_ascii_case(text(n, "uuid")),
                "archisolabel" => value == text(n, "label"),
                _ => false,
            }
    }) || n["children"]
        .as_array()
        .is_some_and(|a| a.iter().any(|c| carries_medium(c, cmdline)))
}

#[cfg(any(feature = "qemu-offline", test))]
fn disks(
    tree: &Value,
    cmdline: &str,
    probe: impl Fn(&str) -> Option<bool>,
) -> Result<Vec<Drive>, &'static str> {
    let nodes = tree["blockdevices"].as_array().ok_or(FAILED)?;
    // A mounted loop image is not evidence that we found the physical source.
    if !nodes
        .iter()
        .any(|n| matches!(text(n, "type"), "rom" | "disk") && carries_medium(n, cmdline))
    {
        return Err(ORIGIN);
    }
    let mut list = Vec::new();
    for n in nodes {
        let name = text(n, "name");
        if text(n, "type") != "disk"
            || carries_medium(n, cmdline)
            || name.starts_with("zram")
            || name.starts_with("ram")
        {
            continue;
        }
        let path = text(n, "path");
        if name.is_empty()
            || path.strip_prefix("/dev/") != Some(name)
            || !name.bytes().all(|c| c.is_ascii_alphanumeric())
        {
            continue;
        }
        let Some(bytes) = number(&n["size"]).filter(|b| *b > 0) else {
            continue;
        };
        let sector_bytes = number(&n["log-sec"])
            .and_then(|s| s.try_into().ok())
            .unwrap_or_default();
        // DISK-SEQ changes on reattachment, even on a VM without serial/WWN.
        let identity = number(&n["disk-seq"])
            .filter(|seq| *seq != 0)
            .map(|seq| format!("{seq}:{}:{}", text(n, "wwn"), text(n, "serial")));
        let mut target = Target {
            path: path.to_owned(),
            identity,
            bytes,
            sector_bytes,
            kind: TargetKind::WholeDisk,
            empty: true,
        };
        let blocked = if n["ro"] != false && n["ro"] != 0 {
            Some("Unidad de solo lectura o sin permisos verificables.")
        } else if !n["mountpoints"]
            .as_array()
            .is_some_and(|a| a.iter().all(Value::is_null))
        {
            Some("Unidad montada o en uso.")
        } else if n
            .get("children")
            .is_some_and(|v| !v.as_array().is_some_and(Vec::is_empty))
            || ["fstype", "pttype", "ptuuid", "uuid", "label"]
                .iter()
                .any(|k| !n.get(*k).is_some_and(Value::is_null))
        {
            Some(USED)
        } else if let Err(e) = target.empty_root_mib() {
            Some(if e == PlanError::TooSmall {
                "Capacidad insuficiente para instalar Nidara."
            } else {
                "No se ha podido verificar la identidad o geometría del disco."
            })
        } else {
            match probe(path) {
                Some(false) => None,
                Some(true) => Some(USED),
                None => Some(UNVERIFIED),
            }
        };
        target.empty = blocked.is_none();
        let kind = match text(n, "tran") {
            "nvme" => "NVMe",
            "usb" => "USB",
            "sata" if n["rota"] == true => "HDD SATA",
            "sata" => "SSD SATA",
            _ if name.starts_with("vd") => "VirtIO",
            _ => "Disco",
        };
        let model = text(n, "model");
        let size = u32::try_from((bytes.saturating_add(500_000_000) / 1_000_000_000).max(1))
            .map_err(|_| FAILED)?;
        list.push(Drive {
            name: if model.is_empty() { name } else { model }.to_owned(),
            kind,
            target,
            size,
            blocked,
            os: "",
            occupied: 0,
        });
    }
    Ok(list)
}

#[cfg(any(feature = "qemu-offline", test))]
fn graphics(pci: &str) -> Vec<Adapter> {
    use Adapter::*;
    let mut cards = Vec::new();
    for line in pci.lines() {
        let Some((class, device)) = line.split_once("]: ") else {
            continue;
        };
        if !matches!(
            class.rsplit_once('[').map(|p| p.1),
            Some("0300" | "0302" | "0380")
        ) {
            continue;
        }
        let Some((description, id)) = device.rsplit_once(" [") else {
            continue;
        };
        let Some((vendor, _)) = id.split_once(':') else {
            continue;
        };
        let name = description
            .trim()
            .strip_suffix(']')
            .and_then(|v| v.rsplit_once('['))
            .map(|(_, model)| model)
            .filter(|m| !matches!(*m, "AMD/ATI" | "ATI" | "AMD"))
            .unwrap_or(description.trim())
            .to_owned();
        let card = match vendor {
            "8086" | "1002" => Mesa(name),
            "1af4" | "1b36" | "1234" | "15ad" | "80ee" => Virtual(name),
            "10de" => {
                // Be conservative with missing PCI names and older chips.
                let supported =
                    description
                        .split(|c: char| !c.is_ascii_alphanumeric())
                        .any(|word| {
                            let Some(prefix) = word.get(..2) else {
                                return false;
                            };
                            matches!(prefix, "TU" | "GA" | "AD" | "GH" | "GB")
                                && word[2..].bytes().take_while(u8::is_ascii_digit).count() >= 3
                        });
                if supported {
                    NvidiaOpen(name)
                } else {
                    Legacy(name)
                }
            }
            _ => Unknown(name),
        };
        cards.push(card);
    }
    if cards.is_empty() {
        cards.push(Unknown("Gráficos sin identificar".into()));
    }
    cards
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Model, Step};
    use nk::Value as Choice;
    use serde_json::json;
    use std::time::Instant;

    fn blank() -> Value {
        json!({"name":"vda","path":"/dev/vda","type":"disk","size":34359738368_u64,"log-sec":512,
            "disk-seq":14,"model":null,"ro":false,"mountpoints":[null],"wwn":null,"serial":"NIDARA-QEMU-TEST",
            "fstype":null,"pttype":null,"ptuuid":null,"uuid":null,"label":null})
    }
    fn cdrom() -> Value {
        json!({"type":"rom","mountpoints":["/run/archiso/bootmnt"]})
    }
    fn scan_disk(node: Value) -> Vec<Drive> {
        disks(&json!({"blockdevices":[cdrom(),node]}), "", |_| Some(false)).unwrap()
    }

    #[test]
    fn usb_excluded_even_when_booted_into_ram_or_marked_fixed() {
        for (args, part) in [
            (
                "quiet archisosearchuuid=NIDARA-1 copytoram=y",
                json!({"uuid":"nidara-1"}),
            ),
            ("archisolabel=LIVE", json!({"label":"LIVE"})),
            ("", json!({"mountpoints":[null,"/run/archiso/bootmnt"]})),
        ] {
            let tree = json!({"blockdevices":[
                {"type":"loop","mountpoints":["/run/archiso/airootfs"]},
                {"type":"disk","name":"sda","path":"/dev/sda","size":16000000000_u64,"rm":false,"children":[part]},
                blank()
            ]});
            let drives = disks(&tree, args, |path| {
                assert_eq!(path, "/dev/vda");
                Some(false)
            })
            .unwrap();
            assert_eq!(drives.len(), 1);
            let d = &drives[0];
            assert_eq!(d.target.path, "/dev/vda");
            assert!(d.blocked.is_none());
            assert_eq!(
                d.target.empty_root_mib(),
                Ok(32768 - nidara_installer::ESP_MIB - 2)
            );
        }
    }

    #[test]
    fn cannot_infer_live_source_from_a_loop_device() {
        let tree = json!({"blockdevices":[{"type":"loop","mountpoints":["/run/archiso/airootfs"]},blank()]});
        assert_eq!(
            disks(&tree, "archisosearchuuid=MISSING", |_| panic!()).err(),
            Some(ORIGIN)
        );
        assert_eq!(disks(&Value::Null, "", |_| panic!()).err(), Some(FAILED));
    }

    #[test]
    fn signature_probe_requires_an_explicit_empty_list() {
        assert_eq!(parse_signatures(br#"{"signatures":[]}"#), Some(false));
        assert_eq!(
            parse_signatures(br#"{"signatures":[{"type":"gpt"}]}"#),
            Some(true)
        );
        for output in ["", "{}", "null", r#"{"signatures":null}"#] {
            assert_eq!(parse_signatures(output.as_bytes()), None);
        }
    }

    #[test]
    fn used_unreadable_mounted_and_small_disks_are_unselectable() {
        for (field, val) in [
            ("ro", json!(true)),
            ("mountpoints", json!(["[SWAP]"])),
            ("mountpoints", Value::Null),
            ("children", json!([{"type":"part"}])),
            ("fstype", json!("crypto_LUKS")),
            ("pttype", json!("gpt")),
            ("ptuuid", json!("old")),
            ("uuid", json!("old")),
            ("disk-seq", Value::Null),
            ("log-sec", json!(0)),
            ("size", json!(1048576)),
        ] {
            let mut node = blank();
            node[field] = val;
            let drives = disks(&json!({"blockdevices":[cdrom(),node]}), "", |_| {
                panic!("probed {field}")
            })
            .unwrap();
            assert!(drives[0].blocked.is_some());
            assert!(!drives[0].target.empty);
            let mut m = Model::new(true);
            m.storage.drives = drives;
            m.storage.act("choose-disk", Some(Choice::Index(0)));
            assert!(m.storage.drive().is_none());
        }
        for state in [Some(true), None] {
            let drives = disks(&json!({"blockdevices":[cdrom(),blank()]}), "", |_| state).unwrap();
            assert!(drives[0].blocked.is_some() && !drives[0].target.empty);
        }
    }

    #[test]
    fn pci_class_and_chip_gate_nvidia_open() {
        use Adapter::*;
        let cards=graphics("0000:00:02.0 VGA [0300]: Intel Corporation Iris [8086:1111]
0000:01:00.0 3D controller [0302]: NVIDIA Corporation AD107M [GeForce RTX 4060 Laptop GPU] [10de:28a0] (rev a1)
0000:01:00.1 Audio [0403]: NVIDIA AD107 [10de:1234]
0000:02:00.0 Display [0380]: AMD [AMD/ATI] Navi 10 [Radeon RX 5700] [1002:731f]
0000:03:00.0 VGA [0300]: NVIDIA GP106 [GeForce GTX 1060] [10de:1c03]
0000:04:00.0 VGA [0300]: NVIDIA Device [10de:ffff]
0000:05:00.0 VGA [0300]: Red Hat, Inc. Virtio GPU [1af4:1050]");
        assert!(
            matches!(&cards[..],[Mesa(_),NvidiaOpen(n),Mesa(a),Legacy(_),Legacy(_),Virtual(_)] if n=="GeForce RTX 4060 Laptop GPU" && a=="Radeon RX 5700")
        );
        assert!(matches!(&graphics("")[..], [Unknown(_)]));
    }

    #[test]
    fn platform_distinguishes_setup_mode_from_enforcement() {
        let p = platform(
            "model name : Virtual CPU",
            "MemTotal:    2097152 kB",
            |key| Some(u8::from(key == "SecureBoot")),
        );
        assert_eq!(p.cpu.as_deref(), Some("Virtual CPU"));
        assert_eq!(p.ram_mib, Some(2048));
        assert_eq!(p.secure_boot, Some(true));
        assert_eq!(platform("", "", |_| Some(1)).secure_boot, Some(false));
        let unknown = platform("", "bad", |_| None);
        assert!(unknown.ram_mib.is_none() && unknown.secure_boot.is_none());
    }

    fn inventory(node: Value) -> Inventory {
        Inventory {
            platform: Platform::default(),
            drives: scan_disk(node),
            adapters: graphics("0000:00:02.0 VGA [0300]: Virtio GPU [1af4:1050]"),
            base: json!({"version":"4.5","script":"guided","kernels":["linux"],"packages":[],
                "profile_config":{"profile":{"main":"Minimal"}},"network_config":{"type":"nm"},
                "bootloader_config":{"bootloader":"Systemd-boot"},"swap":{"enabled":true,"algorithm":"zstd"}}),
        }
    }
    fn review(now: Instant) -> Model {
        let mut m = Model::new(true);
        m.act("disk", None, now);
        assert!(m.scanning() && m.storage.drives.is_empty());
        m.inventory(Ok(inventory(blank())), now);
        m.act("choose-disk", Some(Choice::Index(0)), now);
        m.act("manual", None, now);
        assert!(!m.storage.ready());
        m.act("whole", None, now);
        m.act("encryption", None, now);
        assert!(!m.storage.encrypted);
        m.act("run", None, now);
        assert_eq!(m.step, Step::Disk);
        m.act("account", None, now);
        m.act("name", Some(Choice::Text("Ana".into())), now);
        for action in ["password", "password-confirm"] {
            m.act(
                action,
                Some(Choice::Secret("prueba de cuenta".to_owned().into())),
                now,
            );
        }
        m.act("run", None, now);
        assert_eq!(m.step, Step::Summary);
        m
    }
    #[test]
    fn only_creds_carries_the_verifier_and_renaming_requires_a_new_password() {
        let now = Instant::now();
        let mut m = review(now);
        let disk = m.storage.plan().unwrap();
        let plan = m.install_plan(&disk).unwrap();
        let creds = serde_json::to_value(m.account.credentials(&plan).unwrap()).unwrap();
        let user = &creds["users"][0];
        let hash = user["enc_password"].as_str().unwrap();
        assert!(hash.starts_with("$6$"));
        assert_eq!(user["username"], "ana");
        assert_eq!(user["sudo"], true);
        assert!(creds.get("root_enc_password").is_none());
        assert!(!creds.to_string().contains("prueba de cuenta"));
        let config = plan
            .offline_config(&inventory(blank()).base, &disk.drive.target)
            .unwrap();
        for public in [
            format!("{plan:?}"),
            config.to_string(),
            m.installation.report(),
        ] {
            assert!(!public.contains(hash) && !public.contains("prueba de cuenta"));
        }
        m.act("edit", Some(Choice::Index(Step::Account.index())), now);
        m.act("hostname", Some(Choice::Text("equipo".into())), now);
        m.act("next", None, now);
        assert_eq!(m.step, Step::Summary);
        assert!(m.account.credentials(&plan).is_ok());
        m.act("edit", Some(Choice::Index(Step::Account.index())), now);
        m.act("username", Some(Choice::Text("bea".into())), now);
        m.act("next", None, now);
        assert_eq!(m.step, Step::Account);
        assert!(m.account.credentials(&plan).is_err());
    }
    #[test]
    fn recheck_uses_new_identity_and_requires_valid_base_and_same_gpu() {
        let now = Instant::now();
        for case in 0..6 {
            let mut m = review(now);
            m.act("next", None, now);
            assert!(!m.verifying && m.review == crate::model::Review::Confirm);
            m.act("confirm-erase", None, now);
            assert!(m.verifying);
            let mut data = inventory(blank());
            match case {
                0 => data.drives[0].target.identity = Some("replacement".into()),
                1 => data.drives.clear(),
                2 => data.adapters = graphics(""),
                3 => data.base = Value::Null,
                4 => data.drives[0].blocked = Some(USED),
                _ => {}
            }
            m.inventory(if case == 5 { Err(FAILED) } else { Ok(data) }, now);
            assert_eq!(m.step, Step::Disk);
            assert!(!m.storage.ready() && m.storage.notice.is_some());
        }
        let mut m = review(now);
        m.act("next", None, now);
        m.act("confirm-erase", None, now);
        m.inventory(Ok(inventory(blank())), now);
        assert_eq!(m.step, Step::Run);
        assert!(m.busy() && !m.installation.running());
        m.act("summary", None, now);
        assert_eq!(m.step, Step::Run);
        m.tick(now);
        assert_eq!(m.job.as_ref().unwrap().result, Some(false));
    }
    #[test]
    fn refresh_tracks_the_device_instead_of_the_row() {
        let now = Instant::now();
        let mut m = review(now);
        m.act("disk", None, now);
        let mut other = blank();
        other["name"] = json!("vdb");
        other["path"] = json!("/dev/vdb");
        other["disk-seq"] = json!(17);
        let mut data = inventory(other);
        data.drives.extend(scan_disk(blank()));
        m.inventory(Ok(data), now);
        assert_eq!(m.storage.selected, Some(1));
        assert_eq!(m.storage.drive().unwrap().target.path, "/dev/vda");
        m.act("rescan", None, now);
        assert!(!m.storage.ready());
        m.inventory(Err(ORIGIN), now);
        assert!(m.storage.drives.is_empty() && m.storage.selected.is_none());
    }
}
