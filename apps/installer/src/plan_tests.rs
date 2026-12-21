// SPDX-License-Identifier: GPL-3.0-or-later
use super::*;

fn plan() -> InstallPlan {
    InstallPlan {
        target: Target {
            path: "/dev/vda".into(),
            identity: Some("vm-disk".into()),
            bytes: 32768 * MIB,
            sector_bytes: 4096,
            empty: true,
            kind: TargetKind::WholeDisk,
        },
        mode: Mode::Entire,
        filesystem: Filesystem::Btrfs,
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
    let mut p = plan();
    for fs in [Filesystem::Btrfs, Filesystem::Ext4] {
        p.filesystem = fs;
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
        if fs == Filesystem::Btrfs {
            assert!(root["mountpoint"].is_null());
            assert_eq!(root["btrfs"].as_array().unwrap().len(), 5);
            assert_eq!(root["btrfs"][4]["mountpoint"], "/.snapshots");
        } else {
            assert_eq!(root["mountpoint"], "/");
            assert_eq!(root["btrfs"], json!([]));
            assert_eq!(root["mount_options"], json!([]));
        }
    }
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
    for kind in [
        TargetKind::LiveMedium,
        TargetKind::Partition,
        TargetKind::Preview,
    ] {
        p.target.kind = kind;
        assert_eq!(p.disk_config(&p.target), Err(PlanError::InvalidTarget));
    }
    p.target.kind = TargetKind::WholeDisk;
    p.target.identity = None;
    assert_eq!(p.disk_config(&p.target), Err(PlanError::InvalidTarget));
    p.target = original;
    p.target.bytes = (MIN_ROOT + ESP_MIB + 2) * MIB;
    assert_eq!(p.root_mib(&p.target), Ok(MIN_ROOT));
    p.target.bytes -= 4096;
    assert_eq!(p.root_mib(&p.target), Err(PlanError::TooSmall));
    for unsupported in [
        InstallPlan {
            mode: Mode::Alongside,
            ..plan()
        },
        InstallPlan {
            mode: Mode::Manual,
            ..plan()
        },
        InstallPlan {
            encrypted: true,
            ..plan()
        },
        InstallPlan {
            target: Target {
                empty: false,
                ..plan().target
            },
            ..plan()
        },
    ] {
        assert_eq!(
            unsupported.disk_config(&unsupported.target),
            Err(PlanError::UnsupportedLayout)
        );
    }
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
        p.credentials("plaintext"),
        Err(PlanError::InvalidCredential)
    ));
    assert_eq!(
        serde_json::to_value(p.credentials(&hash).unwrap()).unwrap(),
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
        p.credentials(&hash),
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
        assert_eq!(layout.labels.len(), layout.choices.len());
        for kb in &layout.choices {
            assert!(pairs.insert((kb.layout, kb.variant)));
            assert!(!kb.console.is_empty());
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
    assert!(Keyboard::new("bogus", 0).is_none());
    assert!(Keyboard::new("es", usize::MAX).is_none());
}
