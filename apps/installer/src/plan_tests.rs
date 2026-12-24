// SPDX-License-Identifier: GPL-3.0-or-later
use super::*;

fn plan() -> InstallPlan {
    InstallPlan {
        target: Target {
            path: "/dev/vda".into(),
            identity: Some("vm-disk".into()),
            bytes: 32768 * MIB,
            sector_bytes: 4096,
            kind: TargetKind::WholeDisk,
            gpt: false,
            data: false,
            parts: vec![],
        },
        mode: Mode::Entire,
        encrypted: false,
        username: "ana".into(),
        full_name: "Ana".into(),
        hostname: "equipo".into(),
        timezone: "America/Mexico_City",
        locale: "es_MX",
        keyboard: Keyboard::new("latam", 1).unwrap(),
        kernel: Kernel::Linux,
        nvidia: false,
    }
}
fn base() -> Value {
    json!({"version":"4.5","script":"guided","kernels":["linux"],
        "profile_config":{"profile":{"main":"Minimal"}},"network_config":{"type":"nm"},
        "bootloader_config":{"bootloader":"Systemd-boot"},"swap":{"enabled":true,"algorithm":"zstd"},
        "custom_commands":["online only"],"mirror_config":{"custom_servers":["remote"]},
        "packages":["example"],"users":["unwanted"],"disk_config":{"stale":true}})
}

#[test]
fn offline_matrix_has_exact_driver_sets_and_no_remote_steps() {
    for (kernel, drivers) in [
        (Kernel::Linux, vec!["nvidia-open"]),
        (Kernel::Lts, vec!["nvidia-open-lts"]),
        (
            Kernel::Zen,
            vec!["nvidia-open-dkms", "dkms", "linux-zen-headers"],
        ),
    ] {
        for enabled in [false, true] {
            let p = InstallPlan {
                kernel,
                nvidia: enabled,
                ..plan()
            };
            let config = p.offline_config(&base(), &p.target).unwrap();
            let mut expected = vec!["example"];
            if enabled {
                expected.extend(&drivers);
                expected.extend(["nvidia-utils", "egl-wayland", "libva-nvidia-driver"]);
            }
            assert_eq!(config["packages"], json!(expected));
            assert_eq!(config["kernels"], json!([kernel.package()]));
            assert_eq!(config["custom_commands"], json!([]));
            assert_eq!(
                config["mirror_config"],
                json!({"mirror_regions":{},"custom_servers":[],"optional_repositories":[],"custom_repositories":[]})
            );
            assert_eq!(config["ntp"], false);
            assert_eq!(
                config["locale_config"],
                json!({"kb_layout":"la-latin1","sys_lang":"es_MX","sys_enc":"UTF-8"})
            );
            assert_eq!(config["timezone"], p.timezone);
            assert_eq!(config["hostname"], p.hostname);
            assert!(config.get("users").is_none());
        }
    }
}

#[test]
fn partition_geometry_and_mountpoints() {
    let p = plan();
    let disk = p.disk_config(&p.target).unwrap();
    let device = &disk["device_modifications"][0];
    assert_eq!(device["device"], "/dev/vda");
    assert_eq!(device["wipe"], true);
    let esp = &device["partitions"][0];
    let root = &device["partitions"][1];
    assert_eq!(esp["mountpoint"], "/boot");
    assert_eq!(esp["flags"], json!(["boot", "esp"]));
    assert_eq!(esp["size"]["value"], 1024);
    assert_eq!(root["start"]["value"], 1025);
    assert_eq!(root["size"]["value"], 32768 - 1026);
    assert_eq!(
        root["size"]["sector_size"],
        json!({"value":4096,"unit":"B"})
    );
    assert_ne!(root["obj_id"], esp["obj_id"]);
    assert_eq!(root["fs_type"], "btrfs");
    assert!(root["mountpoint"].is_null());
    assert_eq!(root["btrfs"].as_array().unwrap().len(), 5);
    assert_eq!(root["btrfs"][4]["mountpoint"], "/.snapshots");
}

#[test]
fn refuse_unreviewed_or_unsupported_targets() {
    let mut p = plan();
    let original = p.target.clone();
    for change in [
        Target {
            identity: Some("replacement".into()),
            ..original.clone()
        },
        Target {
            bytes: original.bytes * 2,
            ..original.clone()
        },
        Target {
            path: "/dev/vdb".into(),
            ..original.clone()
        },
        Target {
            sector_bytes: 512,
            ..original.clone()
        },
    ] {
        assert_eq!(p.disk_config(&change), Err(PlanError::InvalidTarget));
    }
    p.target.kind = TargetKind::Preview;
    assert_eq!(p.disk_config(&p.target), Err(PlanError::InvalidTarget));
    p.target.kind = TargetKind::WholeDisk;
    p.target.identity = None;
    assert_eq!(p.disk_config(&p.target), Err(PlanError::InvalidTarget));
    p.target = original;
    p.target.bytes = (MIN_ROOT_MIB + ESP_MIB + 2) * MIB;
    assert_eq!(p.area(&p.target).unwrap().root, MIN_ROOT_MIB);
    p.target.bytes -= 4096;
    assert_eq!(p.area(&p.target), Err(PlanError::TooSmall));
}

/// Windows on a 100 GiB disk: a small gap, the system, and 40 GiB less a MiB unallocated.
fn shared() -> Target {
    let part = |path: &str, start: u64, size: u64, role| Existing {
        path: path.into(),
        start: start * MIB,
        bytes: size * MIB,
        fs: String::new(),
        role,
    };
    Target {
        bytes: 100 * 1024 * MIB,
        gpt: true,
        parts: vec![
            part("/dev/vda1", 1, 100, PartRole::Efi),
            part("/dev/vda2", 101, 16, PartRole::Reserved),
            // Ends off a MiB boundary, as Windows often leaves it.
            Existing {
                bytes: 59 * 1024 * MIB + 4096,
                ..part("/dev/vda3", 200, 0, PartRole::Windows)
            },
        ],
        ..plan().target
    }
}

#[test]
fn alongside_creates_two_partitions_in_the_largest_gap_and_wipes_nothing() {
    let p = InstallPlan {
        mode: Mode::Alongside,
        target: shared(),
        ..plan()
    };
    let disk = p.disk_config(&p.target).unwrap();
    let device = &disk["device_modifications"][0];
    assert_eq!(device["wipe"], false);
    let parts = device["partitions"].as_array().unwrap();
    assert_eq!(parts.len(), 2);
    assert!(parts.iter().all(|p| p["status"] == "create"));
    let first = 200 + 59 * 1024 + 1;
    assert_eq!(parts[0]["start"]["value"], first);
    assert_eq!(parts[1]["start"]["value"], first + ESP_MIB);
    let end =
        parts[1]["start"]["value"].as_u64().unwrap() + parts[1]["size"]["value"].as_u64().unwrap();
    assert_eq!(end, 100 * 1024 - 1);
    let refuse = |change: fn(&mut Target)| {
        let mut target = shared();
        change(&mut target);
        target.area(Mode::Alongside).unwrap_err()
    };
    assert_eq!(refuse(|t| t.gpt = false), PlanError::UnsupportedLayout);
    assert_eq!(refuse(|t| t.parts.clear()), PlanError::UnsupportedLayout);
    assert_eq!(
        refuse(|t| t.parts[2].bytes += 25 * 1024 * MIB),
        PlanError::TooSmall
    );
    // Entire replaces the same disk, whatever it holds.
    let entire = InstallPlan {
        mode: Mode::Entire,
        ..p
    };
    let disk = entire.disk_config(&entire.target).unwrap();
    assert_eq!(disk["device_modifications"][0]["wipe"], true);
    // A partition that moved since the review stops the plan.
    let mut moved = shared();
    moved.parts[2].bytes += MIB;
    assert_eq!(entire.disk_config(&moved), Err(PlanError::InvalidTarget));
}

#[test]
fn encryption_covers_the_root_and_the_passphrase_stays_in_the_credentials() {
    let p = InstallPlan {
        encrypted: true,
        ..plan()
    };
    let config = p.offline_config(&base(), &p.target).unwrap();
    let disk = &config["disk_config"];
    let root = &disk["device_modifications"][0]["partitions"][1];
    assert_eq!(
        disk["disk_encryption"],
        json!({"encryption_type":"luks","partitions":[root["obj_id"]],"lvm_volumes":[],"iter_time":2000})
    );
    let hash = format!("$6$salt${}", "a".repeat(86));
    let creds = serde_json::to_value(p.credentials(&hash, Some("frase larga")).unwrap()).unwrap();
    assert_eq!(creds["encryption_password"], "frase larga");
    assert!(!config.to_string().contains("frase larga"));
    for missing in [None, Some("")] {
        assert!(p.credentials(&hash, missing).is_err());
    }
    assert!(plan().credentials(&hash, Some("frase larga")).is_err());
    assert!(
        plan()
            .disk_config(&plan().target)
            .unwrap()
            .get("disk_encryption")
            .is_none()
    );
}

#[test]
fn reject_bad_base_or_credentials_and_keep_hash_separate() {
    let mut p = plan();
    for (key, value) in [
        ("version", json!("4.6")),
        ("packages", json!(["--overwrite"])),
        ("bootloader_config", Value::Null),
    ] {
        let mut template = base();
        template[key] = value;
        assert_eq!(
            p.offline_config(&template, &p.target),
            Err(PlanError::InvalidBase)
        );
    }
    let hash = format!("$6$salt${}", "a".repeat(86));
    assert!(matches!(
        p.credentials("plaintext", None),
        Err(PlanError::InvalidCredential)
    ));
    assert_eq!(
        serde_json::to_value(p.credentials(&hash, None).unwrap()).unwrap(),
        json!({"users":[{"username":"ana","sudo":true,"enc_password":hash}]})
    );
    assert!(
        !p.offline_config(&base(), &p.target)
            .unwrap()
            .to_string()
            .contains(&hash)
    );
    p.username = "root".into();
    assert!(matches!(
        p.credentials(&hash, None),
        Err(PlanError::InvalidAccount)
    ));
    assert_eq!(
        p.offline_config(&base(), &p.target),
        Err(PlanError::InvalidAccount)
    );
}

#[test]
fn xkb_pairs_are_unique_and_console_fallback_preserves_the_graphical_choice() {
    let mut pairs = std::collections::HashSet::new();
    for layout in KEYBOARDS.iter() {
        for kb in &layout.choices {
            assert!(pairs.insert((kb.layout, kb.variant)));
            assert!(!kb.console.is_empty());
            assert!(kb.away.chars().all(|c| matches!(c, ' '..='~')));
        }
    }
    assert!(pairs.len() >= 590);
    for pair in [
        ("es", "cat"),
        ("es", "dvorak"),
        ("latam", "colemak"),
        ("de", "T3"),
        ("jp", "OADG109A"),
    ] {
        assert!(pairs.contains(&pair));
    }
    // The same keys type the same passphrase in the installer and at startup.
    for (layout, variant, console) in [
        ("ch", "", "sg-latin1"),
        ("at", "", "de-latin1"),
        ("us", "colemak", "colemak"),
        ("de", "us", "us"),
    ] {
        let layout = KEYBOARDS.iter().find(|l| l.code == layout).unwrap();
        let kb = layout.choices.iter().find(|k| k.variant == variant);
        assert_eq!(kb.unwrap().console, console);
    }
    assert!(Keyboard::new("bogus", 0).is_none());
    assert!(Keyboard::new("es", usize::MAX).is_none());
}

/// The exact request the ISO's helper validates, for its own test to read:
/// `NIDARA_PLAN_DUMP=DIR cargo test -p nidara-installer --lib dump_requests`.
#[test]
fn dump_requests_for_the_helper() {
    let Some(dir) = std::env::var_os("NIDARA_PLAN_DUMP") else {
        return;
    };
    let dir = std::path::Path::new(&dir);
    let base: Value =
        serde_json::from_slice(&std::fs::read(dir.join("base.json")).unwrap()).unwrap();
    let hash = format!("$6$salt${}", "a".repeat(86));
    for (name, mode, encrypted, target) in [
        ("whole", Mode::Entire, false, plan().target),
        ("encrypted", Mode::Entire, true, shared()),
        ("alongside", Mode::Alongside, false, shared()),
    ] {
        let p = InstallPlan {
            mode,
            encrypted,
            target: Target {
                sector_bytes: 512,
                ..target
            },
            ..plan()
        };
        let request = json!({
            "config": p.offline_config(&base, &p.target).unwrap(),
            "creds": p.credentials(&hash, encrypted.then_some("clave de prueba")).unwrap(),
            "target": p.target, "layout": p.keyboard.layout, "variant": p.keyboard.variant,
            "full_name": p.full_name,
        });
        std::fs::write(dir.join(format!("{name}.json")), request.to_string()).unwrap();
    }
}
