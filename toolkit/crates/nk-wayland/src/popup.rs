// SPDX-License-Identifier: LGPL-3.0-or-later
//! Standard xdg-shell popups on the parent's connection; no layer protocol involved.
use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PopupPlacement {
    /// Parent window-geometry coordinates: x, y, width, height.
    pub anchor: [i32; 4],
    pub size: (u32, u32),
}

impl PopupPlacement {
    pub fn validate(self) -> Result<()> {
        let [x, y, width, height] = self.anchor;
        if width <= 0
            || height <= 0
            || x.checked_add(width).is_none()
            || y.checked_add(height).is_none()
            || self.size.0 == 0
            || self.size.1 == 0
            || self.size.0 > i32::MAX as u32
            || self.size.1 > i32::MAX as u32
        {
            return Err("invalid popup placement".into());
        }
        Ok(())
    }

    pub(super) fn apply(self, positioner: &xdg_positioner::XdgPositioner) -> Result<()> {
        self.apply_side(positioner, PopupSide::Below)
    }
    pub(super) fn apply_side(
        self,
        positioner: &xdg_positioner::XdgPositioner,
        side: PopupSide,
    ) -> Result<()> {
        self.validate()?;
        let [x, y, width, height] = self.anchor;
        if positioner.version() >= 3 {
            positioner.set_reactive();
        }
        positioner.set_size(self.size.0 as i32, self.size.1 as i32);
        positioner.set_anchor_rect(x, y, width, height);
        match side {
            PopupSide::Below => {
                positioner.set_anchor(xdg_positioner::Anchor::BottomLeft);
                positioner.set_gravity(xdg_positioner::Gravity::BottomRight);
            }
            PopupSide::Right => {
                positioner.set_anchor(xdg_positioner::Anchor::TopRight);
                positioner.set_gravity(xdg_positioner::Gravity::BottomRight);
            }
            PopupSide::Above => {
                positioner.set_anchor(xdg_positioner::Anchor::TopLeft);
                positioner.set_gravity(xdg_positioner::Gravity::TopRight);
            }
            PopupSide::Left => {
                positioner.set_anchor(xdg_positioner::Anchor::TopLeft);
                positioner.set_gravity(xdg_positioner::Gravity::BottomLeft);
            }
            PopupSide::AboveCentered => {
                positioner.set_anchor(xdg_positioner::Anchor::Top);
                positioner.set_gravity(xdg_positioner::Gravity::Top);
            }
            PopupSide::BelowCentered => {
                positioner.set_anchor(xdg_positioner::Anchor::Bottom);
                positioner.set_gravity(xdg_positioner::Gravity::Bottom);
            }
            PopupSide::RightCentered => {
                positioner.set_anchor(xdg_positioner::Anchor::Right);
                positioner.set_gravity(xdg_positioner::Gravity::Right);
            }
            PopupSide::LeftCentered => {
                positioner.set_anchor(xdg_positioner::Anchor::Left);
                positioner.set_gravity(xdg_positioner::Gravity::Left);
            }
        }
        positioner.set_constraint_adjustment(
            xdg_positioner::ConstraintAdjustment::FlipY
                | xdg_positioner::ConstraintAdjustment::FlipX
                | xdg_positioner::ConstraintAdjustment::ResizeX
                | xdg_positioner::ConstraintAdjustment::SlideX
                | xdg_positioner::ConstraintAdjustment::SlideY
                | xdg_positioner::ConstraintAdjustment::ResizeY,
        );
        Ok(())
    }
}

/// Run a popup until selection/cancellation closes it or the compositor dismisses it.
/// An unusable configure dismisses only this popup.
/// The optional serial must come from the initiating physical input event.
pub fn run_popup(
    app: impl Application,
    parent: &mut Surface,
    placement: PopupPlacement,
    grab_serial: Option<u32>,
) -> Result<()> {
    placement.validate()?;
    // A modal nested loop would starve a dock; layer roots use popup overlays.
    if parent.is_shell_surface() {
        return Err("run_popup needs an xdg parent; use a popup overlay on a layer root".into());
    }
    let last_serial = run_inner(
        app,
        Options {
            material: true,
            map: true,
            app_id: parent.app_id,
            title: "",
            size: placement.size,
            require_material: None,
        },
        Instant::now(),
        Some(parent),
        Some((placement, grab_serial)),
        None,
        None,
    )?;
    let serial = if last_serial == 0 {
        parent.serial
    } else {
        last_serial
    };
    parent.ignore_input_before = Some(serial);
    parent.keyboard.reset();
    Ok(())
}

/// xdg_popup.configure is pending until its matching xdg_surface.configure.
#[derive(Default)]
pub(super) struct Geometry {
    pending: Option<[i32; 4]>,
    pub(super) current: Option<[i32; 4]>,
}
impl Geometry {
    pub(super) fn stage(&mut self, rect: [i32; 4], scale: u32) -> Result<()> {
        let [x, y, width, height] = rect;
        if width <= 0
            || height <= 0
            || x.checked_add(width).is_none()
            || y.checked_add(height).is_none()
        {
            return Err("invalid popup configure rectangle".into());
        }
        layers::frame((width as u32, height as u32), scale)
            .map_err(|_| "popup configure exceeds buffer limits")?;
        self.pending = Some(rect);
        Ok(())
    }

    pub(super) fn allows_scale(&self, scale: u32) -> bool {
        scale > 0
            && layers::frame((1, 1), scale).is_ok()
            && [self.pending, self.current]
                .into_iter()
                .flatten()
                .all(|[_, _, w, h]| layers::frame((w as u32, h as u32), scale).is_ok())
    }

    pub(super) fn commit(&mut self) {
        if let Some(geometry) = self.pending.take() {
            self.current = Some(geometry);
        }
    }
}

impl Surface {
    fn dismiss_nested_popup(&mut self) {
        self.closed = true;
        // Deliver dismissal before any configure or input already queued for the child.
        self.events.insert(0, Event::PopupDone);
    }

    /// Latest acknowledged popup rectangle in parent window-geometry logical coordinates.
    /// None for toplevels and before the first popup configure acknowledgement.
    pub fn popup_geometry(&self) -> Option<[i32; 4]> {
        self.popup_geometry.current
    }

    /// Reposition this popup with an acknowledgement token. Older xdg-shell versions
    /// fail explicitly; they cannot implement the version-3 reposition request.
    pub fn reposition_popup(&mut self, placement: PopupPlacement, token: u32) -> Result<()> {
        placement.validate()?;
        let popup = self.popup.as_ref().ok_or("not a popup window")?;
        if popup.version() < 3 {
            return Err("xdg_popup.reposition requires xdg-shell version 3".into());
        }
        let positioner = self.positioner.as_ref().ok_or("popup has no positioner")?;
        placement.apply(positioner)?;
        popup.reposition(positioner, token);
        Ok(())
    }
}

impl Dispatch<xdg_popup::XdgPopup, ()> for Surface {
    fn event(
        w: &mut Self,
        _: &xdg_popup::XdgPopup,
        event: xdg_popup::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if w.closed {
            return;
        }
        match event {
            xdg_popup::Event::Configure {
                x,
                y,
                width,
                height,
            } => match w.popup_geometry.stage([x, y, width, height], w.scale) {
                Ok(()) => w.pending_size = Some((width as u32, height as u32)),
                Err(error) => {
                    eprintln!("nk-wayland: dismissing nested popup: {error}");
                    w.dismiss_nested_popup();
                }
            },
            xdg_popup::Event::PopupDone => w.dismiss_nested_popup(),
            xdg_popup::Event::Repositioned { token } => {
                w.events.push(Event::PopupRepositioned(token));
            }
            _ => {}
        }
    }
}

delegate_noop!(Surface: ignore xdg_positioner::XdgPositioner);

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn popup_geometry_is_atomic_with_surface_configure_and_keeps_signed_actual_origin() {
        let mut geometry = Geometry::default();
        assert_eq!(geometry.current, None);
        geometry.stage([-40, -180, 200, 120], 120).unwrap();
        assert_eq!(geometry.current, None);
        geometry.commit();
        assert_eq!(geometry.current, Some([-40, -180, 200, 120]));
        geometry.stage([31, 77, 190, 110], 150).unwrap();
        assert_eq!(geometry.current, Some([-40, -180, 200, 120]));
        assert!(geometry.stage([99, 88, 0, 90], 150).is_err());
        geometry.commit();
        assert_eq!(geometry.current, Some([31, 77, 190, 110]));
        geometry.commit();
        assert_eq!(geometry.current, Some([31, 77, 190, 110]));
    }
    #[test]
    fn popup_scale_must_fit_the_current_and_pending_buffers() {
        let mut geometry = Geometry::default();
        assert!(!geometry.allows_scale(0));
        assert!(geometry.allows_scale(150));
        geometry.stage([-20, 10, 300, 200], 150).unwrap();
        geometry.commit();
        geometry.stage([-20, 10, 6000, 200], 120).unwrap();
        assert!(geometry.allows_scale(150));
        assert!(!geometry.allows_scale(180));
        assert!(geometry.stage([0, 0, 6000, 200], 180).is_err());
        assert!(geometry.stage([i32::MAX, 0, 1, 200], 120).is_err());
        assert_eq!(geometry.current, Some([-20, 10, 300, 200]));
        geometry.commit();
        assert_eq!(geometry.current, Some([-20, 10, 6000, 200]));
    }

    #[test]
    fn positioner_requires_a_nonempty_anchor_and_size_without_integer_overflow() {
        let valid = PopupPlacement {
            anchor: [-20, 10, 80, 30],
            size: (240, 180),
        };
        valid.validate().unwrap();
        for anchor in [[0, 0, 0, 30], [0, 0, 80, -1], [i32::MAX, 0, 1, 1]] {
            assert!(PopupPlacement { anchor, ..valid }.validate().is_err());
        }
        for size in [(0, 180), (240, 0), (u32::MAX, 180)] {
            assert!(PopupPlacement { size, ..valid }.validate().is_err());
        }
    }
}
