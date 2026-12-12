// SPDX-License-Identifier: GPL-3.0-or-later
//! A private bus and Wayland fixture for apps/shell/portal-check.py.
//! No test caller exemptions or dialog responses are added to the service.
use crate::shell1::{self, Status};
use nk_wayland::{Application, Event, Frame, Material, Options, Painted, Result, Surface};
use std::sync::{Arc, mpsc};

// A thumbnail of the sample is mostly this colour. On the enclosing
// output it occupies only a fraction of the frame. Check both without
// writing the pictures to disk.
const SAMPLE_RGB: [u8; 3] = [192, 104, 22];

pub(super) fn observe_preview(source: &super::share::Source, image: &nk_wayland::Image) {
    let (pixels, _) = image.rgba.as_chunks::<4>();
    let matches = pixels
        .iter()
        .filter(|p| {
            p[3] == 255
                && p[..3]
                    .iter()
                    .zip(SAMPLE_RGB)
                    .all(|(&v, expected)| v.abs_diff(expected) <= 8)
        })
        .count();
    let fraction = matches * 100 / pixels.len();
    let kind = match source {
        super::share::Source::Window { .. } => "window",
        super::share::Source::Screen { .. } => "screen",
    };
    eprintln!("preview before map: {kind} {fraction}% sample");
}

struct Sample;

impl Application for Sample {
    fn event(&mut self, _: Event, _: &mut Surface) -> Result<()> {
        Ok(())
    }

    fn paint(&mut self, frame: Frame) -> Result<Painted> {
        let pixels = usize::from(frame.pixel_width) * usize::from(frame.pixel_height);
        let [r, g, b] = SAMPLE_RGB;
        let argb = u32::from_be_bytes([255, r, g, b]);
        Ok(argb.to_ne_bytes().repeat(pixels).into())
    }

    fn material(&self) -> Option<Material> {
        None
    }
}

#[test]
#[ignore = "requires apps/shell/portal-check.py under the private Kit harness"]
fn shell() {
    let runtime =
        std::path::PathBuf::from(std::env::var_os("NK_HARNESS_RUN").unwrap()).join("runtime");
    assert_eq!(
        std::env::var_os("XDG_RUNTIME_DIR").as_deref(),
        Some(runtime.as_os_str())
    );
    assert_eq!(std::env::var("GSETTINGS_BACKEND").unwrap(), "keyfile");
    assert!(
        std::env::var("DBUS_SESSION_BUS_ADDRESS")
            .unwrap()
            .starts_with(&format!("unix:path={}/", runtime.display()))
    );
    assert!(std::env::var_os("WAYLAND_SOCKET").is_none());
    assert_eq!(
        std::path::Path::new(&std::env::var("WAYLAND_DISPLAY").unwrap())
            .components()
            .count(),
        1
    );
    let status = Arc::new(Status::default());
    status.update_alert_lock(false);
    let (events, _rx) = mpsc::channel();
    let _bus = shell1::serve(status.clone(), events).unwrap();
    // A real toplevel with a title containing parentheses for xdpw's window list.
    std::thread::spawn(|| {
        nk_wayland::run(
            Sample,
            Options {
                app_id: "nidara-portal-sample",
                title: "Portal sample (draft)",
                size: (480, 270),
                material: false,
                map: true,
                require_material: None,
            },
            std::time::Instant::now(),
        )
        .unwrap()
    });
    // Simulate the hub's lock notifications only in this test process.
    for command in std::io::stdin().lines() {
        let command = command.unwrap();
        match command.as_str() {
            "lock" => status.update_alert_lock(true),
            "unlock" => status.update_alert_lock(false),
            "stop" => break,
            _ => panic!("unexpected fixture command"),
        }
        eprintln!("processed {command}");
    }
}
