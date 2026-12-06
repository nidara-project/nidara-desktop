// SPDX-License-Identifier: LGPL-3.0-or-later
//! Existing server controls protocol, opt-in per toplevel; no geometry or palette defaults.
use super::*;
pub(super) use crate::protocol::controls::{
    nidara_window_controls_manager_v1, nidara_window_controls_v1,
};
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ControlsSide {
    Left,
    Right,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ControlsLayout {
    pub side: ControlsSide,
    pub width: f64,
    pub height: f64,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ControlsButtons {
    #[default]
    All,
    Close,
}
#[derive(Clone, Copy, Debug)]
pub enum WindowAction {
    Close,
    Minimize,
    ToggleMaximize,
}
#[derive(Default)]
pub(super) struct Controls {
    pub manager: Option<nidara_window_controls_manager_v1::NidaraWindowControlsManagerV1>,
    proxy: Option<nidara_window_controls_v1::NidaraWindowControlsV1>,
    layout: Option<ControlsLayout>,
    last_bad_layout: Option<&'static str>,
    sent: Option<(f64, f64, bool)>,
}
impl Controls {
    fn update_layout(
        &mut self,
        side: WEnum<nidara_window_controls_v1::Side>,
        width: f64,
        height: f64,
    ) -> Option<ControlsLayout> {
        let layout = match decode_layout(side, width, height) {
            Ok(layout) => layout,
            Err(reason) => {
                if self.last_bad_layout != Some(reason) {
                    eprintln!("nk-wayland: discarded window control layout: {reason}");
                    self.last_bad_layout = Some(reason);
                }
                return None;
            }
        };
        self.last_bad_layout = None;
        if self.layout == Some(layout) {
            return None;
        }
        self.layout = Some(layout);
        Some(layout)
    }
}

fn decode_layout(
    side: WEnum<nidara_window_controls_v1::Side>,
    width: f64,
    height: f64,
) -> std::result::Result<ControlsLayout, &'static str> {
    let side = match side {
        WEnum::Value(nidara_window_controls_v1::Side::Left) => ControlsSide::Left,
        WEnum::Value(nidara_window_controls_v1::Side::Right) => ControlsSide::Right,
        _ => return Err("unknown side"),
    };
    if !width.is_finite() || !height.is_finite() || width <= 0. || height <= 0. {
        return Err("invalid dimensions");
    }
    Ok(ControlsLayout {
        side,
        width,
        height,
    })
}

impl Toplevel {
    /// The caller supplies the serial of the initiating pointer press, not a
    /// later configure, keyboard event or release from the drained event queue.
    pub fn move_from_pointer_press(&mut self, serial: u32) -> Result<()> {
        let top = self.toplevel.as_ref().ok_or("move requires a toplevel")?;
        let seat = self.seat.as_ref().ok_or("move requires a seat")?;
        top._move(seat, serial);
        Ok(())
    }

    /// Opt in after a toplevel exists. Layout arrives asynchronously on this event queue.
    pub fn request_window_controls(&mut self) -> bool {
        let Some(manager) = &self.controls.manager else {
            return false;
        };
        if self.controls.proxy.is_none() {
            let Some(surface) = &self.surface else {
                return false;
            };
            self.controls.proxy = Some(manager.get_window_controls(surface, &self.qh, ()));
            self.redraw();
        }
        true
    }
    pub fn set_window_control_buttons(&mut self, buttons: ControlsButtons) {
        if let Some(proxy) = &self.controls.proxy {
            proxy.set_buttons(match buttons {
                ControlsButtons::All => nidara_window_controls_v1::Button::all(),
                ControlsButtons::Close => nidara_window_controls_v1::Button::Close,
            });
            self.redraw();
        }
    }
    pub fn window_controls_layout(&self) -> Option<ControlsLayout> {
        self.controls.layout
    }
    /// Position is root-surface local and lands with the next painted root commit.
    pub fn place_window_controls(&mut self, x: f64, y: f64, dark_ink: bool) -> Result<()> {
        if ![x, y]
            .iter()
            .all(|v| v.is_finite() && *v >= -8_388_608. && *v <= 8_388_607.996_093_75)
        {
            return Err("invalid window control position".into());
        }
        let Some(proxy) = &self.controls.proxy else {
            return Ok(());
        };
        if self.controls.sent != Some((x, y, dark_ink)) {
            proxy.set_position(x, y);
            proxy.set_ink(if dark_ink {
                nidara_window_controls_v1::Ink::Dark
            } else {
                nidara_window_controls_v1::Ink::Light
            });
            self.controls.sent = Some((x, y, dark_ink));
            self.redraw();
        }
        Ok(())
    }
    /// Used by client fallback buttons, through the same action as pointer/AT-SPI activation.
    pub fn window_action(&mut self, action: WindowAction) {
        match action {
            WindowAction::Close => self.close(),
            WindowAction::Minimize => {
                if let Some(top) = &self.toplevel {
                    top.set_minimized();
                }
            }
            WindowAction::ToggleMaximize => {
                if let Some(top) = &self.toplevel {
                    if self.maximized {
                        top.unset_maximized();
                    } else {
                        top.set_maximized();
                    }
                }
            }
        }
    }
}
impl Dispatch<nidara_window_controls_v1::NidaraWindowControlsV1, ()> for Toplevel {
    fn event(
        w: &mut Self,
        _: &nidara_window_controls_v1::NidaraWindowControlsV1,
        event: nidara_window_controls_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let nidara_window_controls_v1::Event::Layout {
            side,
            width,
            height,
        } = event;
        if let Some(layout) = w.controls.update_layout(side, width, height) {
            w.events.push(Event::ControlsLayout(layout));
            w.redraw();
        }
    }
}
delegate_noop!(Toplevel: ignore nidara_window_controls_manager_v1::NidaraWindowControlsManagerV1);

#[cfg(test)]
mod tests {
    use super::*;
    use nidara_window_controls_v1::Side;

    #[test]
    fn malformed_control_layouts_keep_the_last_valid_box() {
        let mut controls = Controls::default();
        assert!(
            controls
                .update_layout(WEnum::Unknown(42), 96., 24.)
                .is_none()
        );
        assert!(controls.layout.is_none());

        let right = controls.update_layout(WEnum::Value(Side::Right), 96., 24.);
        assert_eq!(right.unwrap().side, ControlsSide::Right);
        for (width, height) in [(0., 24.), (-1., 24.), (96., 0.), (f64::NAN, 24.)] {
            assert!(
                controls
                    .update_layout(WEnum::Value(Side::Left), width, height)
                    .is_none()
            );
            assert_eq!(controls.layout, right);
        }
        assert!(
            controls
                .update_layout(WEnum::Unknown(42), 96., 24.)
                .is_none()
        );
        assert_eq!(controls.layout, right);
        let left = controls.update_layout(WEnum::Value(Side::Left), 60., 24.);
        assert_eq!(left.unwrap().side, ControlsSide::Left);
        assert_eq!(controls.layout, left);
        assert!(
            controls
                .update_layout(WEnum::Value(Side::Left), 60., 24.)
                .is_none()
        );
    }
}
