// SPDX-License-Identifier: LGPL-3.0-or-later
//! A layer-shell root (the dock, the bar): placement changes reconfigure the SAME
//! wl_surface, so moving to another edge never recreates it (SHELL-SURFACES.md §1).
use crate::{Event, Result, Surface, err};
use wayland_client::{Connection, Dispatch, QueueHandle, delegate_noop};
pub(crate) use wayland_protocols_wlr::layer_shell::v1::client::{
    zwlr_layer_shell_v1, zwlr_layer_surface_v1,
};

bitflags::bitflags! {
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub struct Edges: u32 {
        const TOP = 1;
        const BOTTOM = 2;
        const LEFT = 4;
        const RIGHT = 8;
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShellSurfaceLevel {
    Background,
    Bottom,
    Top,
    Overlay,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyboardMode {
    None,
    OnDemand,
    Exclusive,
}
impl KeyboardMode {
    fn send(self, surface: &zwlr_layer_surface_v1::ZwlrLayerSurfaceV1) {
        use zwlr_layer_surface_v1::KeyboardInteractivity;
        surface.set_keyboard_interactivity(match self {
            Self::None => KeyboardInteractivity::None,
            Self::OnDemand => KeyboardInteractivity::OnDemand,
            Self::Exclusive => KeyboardInteractivity::Exclusive,
        });
    }
}
/// Everything here may change on the same surface with `set_shell_surface_placement`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ShellSurfacePlacement {
    pub anchor: Edges,
    /// Logical size; 0 on an axis anchored to both of its sides means stretch.
    pub size: (u32, u32),
    pub exclusive_zone: i32,
    /// Top, right, bottom, left.
    pub margin: [i32; 4],
    pub keyboard: KeyboardMode,
}
/// One output instance as one `OutputWatch` reported it. The registry global number
/// alone is not identity (the server reuses freed numbers), so each `Added` gets a
/// generation that is never repeated in this process: a re-added output never
/// compares equal to the one it replaces, even with the same number.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct OutputId {
    pub(crate) global: u32,
    pub(crate) generation: u64,
}
impl OutputId {
    /// The wl_registry global name, for logs; not identity.
    pub fn global(&self) -> u32 {
        self.global
    }
}
/// A dock's own connection with one output instance bound on it, checked against the
/// watcher (`OutputWatch::bind_output`). The dock runs alone on that connection, which
/// closes with it. If the output is removed later, the surface closes (`Event::Closed`).
#[derive(Debug)]
pub struct ShellSurfaceOutput {
    pub(crate) id: OutputId,
    pub(crate) connection: wayland_client::Connection,
    pub(crate) proxy: wayland_client::protocol::wl_output::WlOutput,
}
impl ShellSurfaceOutput {
    pub fn id(&self) -> OutputId {
        self.id
    }
}
/// Namespace and output are fixed for the surface's lifetime (protocol).
#[derive(Debug)]
pub struct ShellSurfaceSpec {
    pub namespace: &'static str,
    /// One output INSTANCE from the watcher; None lets the compositor choose.
    pub output: Option<ShellSurfaceOutput>,
    pub layer: ShellSurfaceLevel,
    pub placement: ShellSurfacePlacement,
}

impl ShellSurfacePlacement {
    /// The protocol's own rule: a zero size needs both opposite anchors on that axis.
    pub(crate) fn validate(&self) -> Result<()> {
        let horizontal = self.anchor.contains(Edges::LEFT | Edges::RIGHT);
        let vertical = self.anchor.contains(Edges::TOP | Edges::BOTTOM);
        if self.size.0 == 0 && !horizontal {
            return Err("layer width 0 needs both left and right anchors".into());
        }
        if self.size.1 == 0 && !vertical {
            return Err("layer height 0 needs both top and bottom anchors".into());
        }
        if self.size.0 > 16384 || self.size.1 > 16384 {
            return Err("layer size exceeds 16384".into());
        }
        Ok(())
    }
    pub(crate) fn send(&self, s: &zwlr_layer_surface_v1::ZwlrLayerSurfaceV1) {
        use zwlr_layer_surface_v1::Anchor;
        s.set_anchor(Anchor::from_bits_truncate(self.anchor.bits()));
        s.set_size(self.size.0, self.size.1);
        s.set_exclusive_zone(self.exclusive_zone);
        let [top, right, bottom, left] = self.margin;
        s.set_margin(top, right, bottom, left);
        self.keyboard.send(s);
    }
}
pub(crate) fn level(l: ShellSurfaceLevel) -> zwlr_layer_shell_v1::Layer {
    use zwlr_layer_shell_v1::Layer;
    match l {
        ShellSurfaceLevel::Background => Layer::Background,
        ShellSurfaceLevel::Bottom => Layer::Bottom,
        ShellSurfaceLevel::Top => Layer::Top,
        ShellSurfaceLevel::Overlay => Layer::Overlay,
    }
}

impl Surface {
    /// Apply a modal menu's keyboard policy with the next root commit.
    pub(super) fn sync_layer_menu_keyboard(&mut self) {
        if let Some(surface) = &self.layer_surface {
            let mode = if self.menu_uses_layer_keyboard() {
                KeyboardMode::Exclusive
            } else {
                self.layer_keyboard
            };
            mode.send(surface);
            self.redraw();
        }
    }

    /// Move/resize this layer root in place: anchor, size, exclusive zone, margin and
    /// keyboard mode change on the same wl_surface. The new size arrives with the
    /// compositor's configure (`Event::Configure`); until then the old frame stays.
    pub fn set_shell_surface_placement(
        &mut self,
        mut placement: ShellSurfacePlacement,
    ) -> Result<()> {
        placement.validate()?;
        let s = self
            .layer_surface
            .as_ref()
            .ok_or("layer placement requires a layer root")?;
        self.layer_keyboard = placement.keyboard;
        if self.menu_uses_layer_keyboard() {
            placement.keyboard = KeyboardMode::Exclusive;
        }
        placement.send(s);
        self.surface.as_ref().ok_or("no root surface")?.commit();
        crate::flush::connection(&self.connection).map_err(err)?;
        Ok(())
    }
    /// Change the stacking layer in place (zwlr_layer_surface_v1 v2).
    pub fn set_shell_surface_level(&mut self, layer: ShellSurfaceLevel) -> Result<()> {
        let s = self
            .layer_surface
            .as_ref()
            .ok_or("layer level requires a layer root")?;
        if wayland_client::Proxy::version(s) < 2 {
            return Err("compositor's layer shell cannot change layers in place".into());
        }
        s.set_layer(level(layer));
        self.surface.as_ref().ok_or("no root surface")?.commit();
        crate::flush::connection(&self.connection).map_err(err)?;
        Ok(())
    }
    /// Logical input rectangles in root coordinates; None restores the whole surface.
    /// Applied with the next root commit, together with the frame it describes.
    pub fn set_input_region(&mut self, rects: Option<&[[i32; 4]]>) -> Result<()> {
        let surface = self.surface.as_ref().ok_or("no root surface")?;
        match rects {
            None => surface.set_input_region(None),
            Some(rects) => {
                if rects.len() > 256 {
                    return Err("input region has more than 256 rectangles".into());
                }
                let c = self.compositor.as_ref().ok_or("no compositor")?;
                let region = c.create_region(&self.qh, ());
                for [x, y, w, h] in rects {
                    if *w > 0 && *h > 0 {
                        region.add(*x, *y, *w, *h);
                    }
                }
                surface.set_input_region(Some(&region));
                region.destroy();
            }
        }
        self.dirty = true;
        Ok(())
    }
    pub fn is_shell_surface(&self) -> bool {
        self.layer_surface.is_some()
    }
}

impl Dispatch<zwlr_layer_surface_v1::ZwlrLayerSurfaceV1, ()> for Surface {
    fn event(
        w: &mut Self,
        s: &zwlr_layer_surface_v1::ZwlrLayerSurfaceV1,
        e: zwlr_layer_surface_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match e {
            zwlr_layer_surface_v1::Event::Configure {
                serial,
                width,
                height,
            } => {
                s.ack_configure(serial);
                if width > 0 {
                    w.width = width;
                }
                if height > 0 {
                    w.height = height;
                }
                w.configured = true;
                w.dirty = true;
                w.events.push(Event::Configure);
            }
            zwlr_layer_surface_v1::Event::Closed => {
                w.tokens.close_all(&mut w.events);
                w.captures.close_all(&mut w.events);
                w.events.push(Event::Closed);
            }
            _ => {}
        }
    }
}
delegate_noop!(Surface: ignore zwlr_layer_shell_v1::ZwlrLayerShellV1);
delegate_noop!(Surface: ignore wayland_client::protocol::wl_region::WlRegion);

#[cfg(test)]
mod tests {
    use super::*;
    fn p(anchor: Edges, size: (u32, u32)) -> ShellSurfacePlacement {
        ShellSurfacePlacement {
            anchor,
            size,
            exclusive_zone: 0,
            margin: [0; 4],
            keyboard: KeyboardMode::None,
        }
    }
    #[test]
    fn zero_size_needs_both_anchors() {
        assert!(p(Edges::BOTTOM, (400, 80)).validate().is_ok());
        assert!(p(Edges::BOTTOM, (0, 80)).validate().is_err());
        assert!(
            p(Edges::BOTTOM | Edges::LEFT | Edges::RIGHT, (0, 80))
                .validate()
                .is_ok()
        );
        assert!(p(Edges::LEFT, (80, 0)).validate().is_err());
        assert!(
            p(Edges::LEFT | Edges::TOP | Edges::BOTTOM, (80, 0))
                .validate()
                .is_ok()
        );
        assert!(p(Edges::all(), (0, 0)).validate().is_ok());
        assert!(p(Edges::BOTTOM, (20000, 80)).validate().is_err());
    }
}
