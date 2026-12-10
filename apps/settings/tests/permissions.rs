// SPDX-License-Identifier: GPL-3.0-or-later
//! The permissions worker against the real `xdg-permission-store` and the real `flatpak
//! override`, never the user's own: `scripts/dev/permissions-probe.sh` runs it on a private
//! bus, with private store files and a scratch Flatpak installation holding one fake app.
use nidara_settings::permissions::{Change, Decision, Event, Facts, Install, Portal, Watch};
use std::{
    path::PathBuf,
    process::Command,
    time::{Duration, Instant},
};

const APP: &str = "org.example.Probe";

/// The next facts the worker reads, skipping none that are older than `after`.
fn next(watch: &Watch, after: u64, failed: &mut Vec<u64>) -> Facts {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        for event in watch.events() {
            match event {
                Event::Facts(f) if f.after >= after => return f,
                Event::Facts(_) => {}
                Event::Failed { sequence, error } => {
                    eprintln!("change {sequence} failed: {error}");
                    failed.push(sequence);
                }
            }
        }
        assert!(Instant::now() < deadline, "no facts after {after}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// Facts until one satisfies `holds`: what another tool changed arrives on its own.
fn until(watch: &Watch, holds: impl Fn(&Facts) -> bool) -> Facts {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        for event in watch.events() {
            if let Event::Facts(f) = event
                && holds(&f)
            {
                return f;
            }
        }
        assert!(Instant::now() < deadline, "the change was never seen");
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[test]
#[ignore = "real store and flatpak: run through scripts/dev/permissions-probe.sh"]
fn the_worker_reads_writes_and_follows_the_real_store_and_overrides() {
    assert_eq!(
        std::env::var("NK_PERMISSIONS_PRIVATE").as_deref(),
        Ok("1"),
        "only on the probe's private bus and scratch installation"
    );
    let user = PathBuf::from(std::env::var_os("FLATPAK_USER_DIR").unwrap());
    let active = user.join(format!("app/{APP}/x86_64/stable/active"));
    std::fs::create_dir_all(&active).unwrap();
    let _ = std::os::unix::fs::symlink("x86_64/stable", user.join(format!("app/{APP}/current")));
    std::fs::write(
        active.join("metadata"),
        format!(
            "[Application]\nname={APP}\n\n[Context]\nshared=network;\nsockets=wayland;pulseaudio;\ndevices=all;\nfilesystems=host;xdg-download:ro;\n"
        ),
    )
    .unwrap();

    let watch = Watch::start(APP).unwrap();
    let mut failed = Vec::new();
    let first = next(&watch, 0, &mut failed);
    assert_eq!(
        first.portal,
        Some([Decision::Ask, Decision::Ask]),
        "nobody asked yet"
    );
    let install = first
        .install
        .expect("installed in the scratch installation");
    assert_eq!(install.declared, [true, true, true, true]);
    assert_eq!(install.effective, install.declared);

    // The portal's store: a decision, and Ask taking it away again.
    assert!(watch.ask(1, Change::Portal(Portal::Camera, Decision::Allow)));
    let f = next(&watch, 1, &mut failed);
    assert_eq!(f.portal, Some([Decision::Allow, Decision::Ask]));
    assert!(watch.ask(2, Change::Portal(Portal::Wallpaper, Decision::Deny)));
    assert_eq!(
        next(&watch, 2, &mut failed).portal,
        Some([Decision::Allow, Decision::Deny])
    );
    assert!(watch.ask(3, Change::Portal(Portal::Camera, Decision::Ask)));
    assert_eq!(
        next(&watch, 3, &mut failed).portal,
        Some([Decision::Ask, Decision::Deny])
    );

    // The user's override layer: the home folder taken away takes `host` with it.
    assert!(watch.ask(4, Change::Install(Install::Home, false)));
    let g = next(&watch, 4, &mut failed).install.unwrap();
    assert_eq!(g.effective, [true, true, true, false]);
    assert!(watch.ask(5, Change::Install(Install::Sound, false)));
    assert_eq!(
        next(&watch, 5, &mut failed).install.unwrap().effective,
        [true, false, true, false]
    );
    assert!(watch.ask(6, Change::Reset));
    let g = next(&watch, 6, &mut failed).install.unwrap();
    assert_eq!(g.effective, g.declared, "Restore is what the app asked for");
    assert!(failed.is_empty(), "changes that failed: {failed:?}");

    // What another tool changes shows here on its own: a terminal's `flatpak override`…
    let status = Command::new("flatpak")
        .args(["override", "--user", "--unshare=network", APP])
        .status()
        .unwrap();
    assert!(status.success());
    until(&watch, |f| f.install.is_some_and(|g| !g.effective[0]));
    // …and a consent prompt's answer in the store.
    let bus = zbus::blocking::Connection::session().unwrap();
    bus.call_method(
        Some("org.freedesktop.impl.portal.PermissionStore"),
        "/org/freedesktop/impl/portal/PermissionStore",
        Some("org.freedesktop.impl.portal.PermissionStore"),
        "SetPermission",
        &("devices", true, "camera", APP, vec!["yes"]),
    )
    .unwrap();
    until(&watch, |f| {
        f.portal.is_some_and(|p| p[0] == Decision::Allow)
    });
}
