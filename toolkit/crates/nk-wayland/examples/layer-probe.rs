// SPDX-License-Identifier: LGPL-3.0-or-later
//! Diagnostic only: a dock-shaped layer root moves bottom → left → right on the SAME
//! wl_surface (SHELL-SURFACES.md §1). A click inside its input region advances; the
//! driver also clicks inside the surface but outside the region, which must not arrive.
use nk_wayland::{
    Application, Edges, Event, Frame, KeyboardMode, Material, MenuPopupPlacement, Options,
    PopupEvent, PopupId, PopupPlacement, PopupSide, ShellSurfaceLevel, ShellSurfacePlacement,
    ShellSurfaceSpec, Surface,
};
use std::time::Instant;
type Result<T> = std::result::Result<T, String>;
const SHORT: u32 = 64;
/// The long side: 400, or what the driver says fits its output (NK_LAYER_LONG).
fn long() -> u32 {
    static LONG: std::sync::OnceLock<u32> = std::sync::OnceLock::new();
    *LONG.get_or_init(|| {
        std::env::var("NK_LAYER_LONG")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(400)
    })
}
const GAP: i32 = 4;

fn placement(step: usize) -> ShellSurfacePlacement {
    let (anchor, size, margin) = match step {
        0 => (Edges::BOTTOM, (long(), SHORT), [0, 0, GAP, 0]),
        1 => (Edges::LEFT, (SHORT, long()), [0, 0, 0, GAP]),
        _ => (Edges::RIGHT, (SHORT, long()), [0, GAP, 0, 0]),
    };
    ShellSurfacePlacement {
        anchor,
        size,
        exclusive_zone: SHORT as i32 + GAP,
        margin,
        keyboard: KeyboardMode::None,
    }
}
/// The resting shape is the middle half of the long axis.
fn region(step: usize) -> [i32; 4] {
    let (l, s) = (long() as i32, SHORT as i32);
    if step == 0 {
        [l / 4, 0, l / 2, s]
    } else {
        [0, l / 4, s, l / 2]
    }
}
/// A right click opens a bounded menu on the outward side: above a bottom dock,
/// right of a left dock, left of a right dock (SHELL-SURFACES.md §3).
fn menu(step: usize, x: f64, y: f64, serial: u32) -> MenuPopupPlacement {
    let (x, y) = (x as i32, y as i32);
    let (anchor, side) = match step {
        0 => ([x - 24, 0, 48, SHORT as i32], PopupSide::Above),
        1 => ([0, y - 24, SHORT as i32, 48], PopupSide::Right),
        _ => ([0, y - 24, SHORT as i32, 48], PopupSide::Left),
    };
    MenuPopupPlacement {
        placement: PopupPlacement {
            anchor,
            size: (180, 120),
        },
        workarea: None,
        side,
        parent: None,
        grab_serial: Some(serial),
    }
}
struct Probe {
    /// --token: the first left click makes an activation token instead of moving.
    token: bool,
    step: usize,
    pointer: (f64, f64),
    menu: Option<PopupId>,
}
impl Application for Probe {
    fn event(&mut self, event: Event, w: &mut Surface) -> Result<()> {
        match event {
            Event::Error(e) => return Err(e),
            Event::Configure => {
                eprintln!("CONFIGURE step={} size={:?}", self.step, w.size());
                let expected = placement(self.step).size;
                if w.size() == expected {
                    w.set_input_region(Some(&[region(self.step)]))?;
                    eprintln!("READY step={}", self.step);
                }
            }
            Event::Motion(x, y) => self.pointer = (x, y),
            Event::Button {
                button: 0x111,
                pressed: true,
                serial,
                ..
            } => {
                let id =
                    w.open_menu_popup(menu(self.step, self.pointer.0, self.pointer.1, serial))?;
                self.menu = Some(id);
                eprintln!("MENU_OPEN step={}", self.step);
            }
            Event::PopupOverlay { id, event } if Some(id) == self.menu => match event {
                PopupEvent::Configure => {
                    if let Some(frame) = w.popup_overlay_frame(id)? {
                        let bytes =
                            vec![
                                0xffu8;
                                frame.pixel_width as usize * frame.pixel_height as usize * 4
                            ];
                        w.paint_popup_overlay(id, frame, &bytes, None)?;
                    }
                    eprintln!(
                        "MENU_GEOMETRY step={} rect={:?}",
                        self.step,
                        w.popup_overlay_geometry(id)
                    );
                }
                PopupEvent::Done => {
                    w.close_menu_popup(id);
                    self.menu = None;
                    eprintln!("MENU_DONE step={}", self.step);
                }
                _ => {}
            },
            Event::Button {
                button: 0x110,
                pressed: true,
                serial,
                ..
            } if self.token => {
                let undelivered = w.request_activation_token(serial.wrapping_add(1000), None);
                eprintln!("TOKEN_UNDELIVERED {undelivered:?}");
                let r = w.request_activation_token(serial, Some("nk-token-target"));
                eprintln!("TOKEN_REQUESTED {}", r.is_ok());
            }
            Event::ActivationToken { token, .. } => {
                eprintln!("TOKEN_DONE {token:?}");
                let path = std::env::var("NK_TOKEN_FILE").map_err(|e| e.to_string())?;
                std::fs::write(&path, token.as_str()).map_err(|e| e.to_string())?;
            }
            Event::ActivationTokenFailed { reason, .. } => eprintln!("TOKEN_FAILED {reason:?}"),
            Event::Button {
                button: 0x110,
                pressed: true,
                ..
            } => {
                eprintln!("BUTTON step={}", self.step);
                if self.step == 2 {
                    eprintln!("DONE");
                    w.close();
                } else {
                    self.step += 1;
                    w.set_shell_surface_placement(placement(self.step))?;
                    eprintln!("MOVED step={}", self.step);
                    // Same size (left → right): the compositor need not configure again.
                    if w.size() == placement(self.step).size {
                        w.set_input_region(Some(&[region(self.step)]))?;
                        eprintln!("READY step={}", self.step);
                    }
                }
            }
            Event::Closed => eprintln!("CLOSED"),
            _ => {}
        }
        Ok(())
    }
    fn paint(&mut self, f: Frame) -> Result<nk_wayland::Painted> {
        let mut px = vec![0u8; f.pixel_width as usize * f.pixel_height as usize * 4];
        for p in px.as_chunks_mut::<4>().0 {
            p.copy_from_slice(&[0x40, 0x30, 0x20, 0xff]);
        }
        Ok(px.into())
    }
    fn material(&self) -> Option<Material> {
        None
    }
}
fn main() {
    let r = nk_wayland::run_layer(
        Probe {
            token: std::env::args().any(|a| a == "--token"),
            step: 0,
            pointer: (0., 0.),
            menu: None,
        },
        Options {
            material: false,
            map: true,
            app_id: "nk-layer-probe",
            title: "",
            size: (long(), SHORT),
            require_material: None,
        },
        ShellSurfaceSpec {
            namespace: "nk-layer-probe",
            output: None,
            layer: ShellSurfaceLevel::Top,
            placement: placement(0),
        },
        None,
        Instant::now(),
    );
    if let Err(e) = r {
        eprintln!("ERROR {e}");
        std::process::exit(1);
    }
}
