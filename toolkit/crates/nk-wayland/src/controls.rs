// SPDX-License-Identifier: LGPL-3.0-or-later
//! Existing server controls protocol, opt-in per toplevel; no geometry or palette defaults.
use super::*;
pub(super) use crate::protocol::controls::{
    nidara_window_controls_manager_v1, nidara_window_controls_v1,
};
pub(super) use wayland_protocols::xdg::decoration::zv1::client::{
    zxdg_decoration_manager_v1, zxdg_toplevel_decoration_v1,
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
    /// The standard decoration, bound only when the manager above is absent: a sandboxed
    /// client (Hyalo shows our protocol only to unrestricted ones) or another compositor.
    pub decorations: Option<zxdg_decoration_manager_v1::ZxdgDecorationManagerV1>,
    decoration: Option<zxdg_toplevel_decoration_v1::ZxdgToplevelDecorationV1>,
    /// Whether "no window controls" was already said: once per window.
    told: bool,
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

    /// The decoration goes before its toplevel, or the compositor ends the connection
    /// (xdg-decoration's `orphaned`); its manager with it, each window binding its own.
    pub(super) fn destroy_decoration(&mut self) {
        if let Some(decoration) = self.decoration.take() {
            decoration.destroy();
        }
        if let Some(manager) = self.decorations.take() {
            manager.destroy();
        }
    }

    fn no_controls(&mut self, why: &str) {
        if !self.told {
            self.told = true;
            eprintln!(
                "nk-wayland: this window has no buttons to close, minimize or maximize it: {why}"
            );
        }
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

impl Surface {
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
    /// Without our controls, the compositor's own title bar and buttons, as any other app
    /// gets them. Hyalo draws them for a window that asks and carries none of ours
    /// (wm/mod.rs `wants_title_bar`). The choice of buttons cannot be expressed there: a
    /// close-only window gets the compositor's whole set.
    pub(super) fn request_server_decoration(&mut self) {
        if self.controls.decoration.is_some() {
            return;
        }
        let (Some(manager), Some(top)) = (&self.controls.decorations, &self.toplevel) else {
            self.controls
                .no_controls("the compositor offers neither our controls nor its own decoration");
            return;
        };
        let decoration = manager.get_toplevel_decoration(top, &self.qh, ());
        decoration.set_mode(zxdg_toplevel_decoration_v1::Mode::ServerSide);
        self.controls.decoration = Some(decoration);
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
impl Dispatch<nidara_window_controls_v1::NidaraWindowControlsV1, ()> for Surface {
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
delegate_noop!(Surface: ignore nidara_window_controls_manager_v1::NidaraWindowControlsManagerV1);
impl Dispatch<zxdg_toplevel_decoration_v1::ZxdgToplevelDecorationV1, ()> for Surface {
    fn event(
        w: &mut Self,
        _: &zxdg_toplevel_decoration_v1::ZxdgToplevelDecorationV1,
        event: zxdg_toplevel_decoration_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let zxdg_toplevel_decoration_v1::Event::Configure { mode } = event
            && mode != WEnum::Value(zxdg_toplevel_decoration_v1::Mode::ServerSide)
        {
            w.controls
                .no_controls("the compositor left the decoration to the client");
        }
    }
}
delegate_noop!(Surface: ignore zxdg_decoration_manager_v1::ZxdgDecorationManagerV1);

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
