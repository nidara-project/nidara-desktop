//! Windows (xdg-shell) and their popups. Layer surfaces — the shell's bar, dock and panels —
//! are in `layer.rs`; who draws a window's title bar, in `decoration.rs`.

pub mod decoration;
pub mod layer;

use smithay::wayland::seat::WaylandFocus;
use smithay::{
    desktop::{
        PopupKeyboardGrab, PopupKind, PopupPointerGrab, PopupUngrabStrategy, Window, WindowSurfaceType,
        find_popup_root_surface, get_popup_toplevel_coords,
        layer_map_for_output,
    },
    input::{
        Seat,
        pointer::{Focus, GrabStartData as PointerGrabStartData},
    },
    reexports::{
        wayland_protocols::xdg::shell::server::xdg_toplevel,
        wayland_server::{
            Resource,
            protocol::{wl_seat, wl_surface::WlSurface},
        },
    },
    utils::{SERIAL_COUNTER, Serial},
    wayland::{
        compositor::{get_parent, with_states},
        input_method::InputMethodKeyboardGrab,
        shell::xdg::{
            PopupSurface, PositionerState, ToplevelSurface, XdgShellHandler, XdgShellState,
            XdgToplevelSurfaceData, XdgPopupSurfaceData,
        },
    },
};

use crate::{
    Hyalo,
    wm::{Fullscreen, grabs::Kind},
};

impl XdgShellHandler for Hyalo {
    fn xdg_shell_state(&mut self) -> &mut XdgShellState {
        &mut self.xdg_shell_state
    }

    fn new_toplevel(&mut self, surface: ToplevelSurface) {
        // Known from now on; placed on its first buffer (`window_mapped`).
        self.window_created(Window::new_wayland_window(surface));
    }

    fn toplevel_destroyed(&mut self, surface: ToplevelSurface) {
        if let Some(window) = self.window_for_surface(surface.wl_surface()) {
            self.window_destroyed(&window);
        }
    }

    fn parent_changed(&mut self, surface: ToplevelSurface) {
        if surface.parent().is_none()
            && self.window_for_surface(surface.wl_surface()).is_some_and(|window| {
                crate::wm::app_id(&window) == "nidara-file-chooser"
            })
        {
            // The pinned Smithay rev clears the relation without emitting
            // zxdg_imported_v2.destroyed on revocation. Close our chooser rather
            // than leave a file-selection prompt from a vanished requester.
            surface.send_close();
        }
    }

    fn new_popup(&mut self, surface: PopupSurface, _positioner: PositionerState) {
        self.unconstrain_popup(&surface);
        crate::render::forming::begin(surface.wl_surface(), self.config.animations.enabled);
        let _ = self.popups.track_popup(PopupKind::Xdg(surface));
    }

    fn reposition_request(&mut self, surface: PopupSurface, positioner: PositionerState, token: u32) {
        surface.with_pending_state(|state| {
            state.geometry = positioner.get_geometry();
            state.positioner = positioner;
        });
        self.unconstrain_popup(&surface);
        surface.send_repositioned(token);
    }

    fn popup_destroyed(&mut self, surface: PopupSurface) {
        crate::backend::keep_menu_going(self, surface.wl_surface());
        self.popup_gave_keyboard_back(&surface);
        self.queue_redraw(None);
    }

    fn move_request(&mut self, surface: ToplevelSurface, seat: wl_seat::WlSeat, serial: Serial) {
        let seat = Seat::from_resource(&seat).unwrap();
        let Some(start_data) = check_grab(&seat, surface.wl_surface(), serial) else { return };
        let Some(id) = self.wm.by_surface(surface.wl_surface()).map(|m| m.id) else { return };
        let button = start_data.button;
        self.start_window_grab(id, Kind::Move, start_data, button);
    }

    fn resize_request(
        &mut self,
        surface: ToplevelSurface,
        seat: wl_seat::WlSeat,
        serial: Serial,
        edges: xdg_toplevel::ResizeEdge,
    ) {
        let seat = Seat::from_resource(&seat).unwrap();
        let Some(start_data) = check_grab(&seat, surface.wl_surface(), serial) else { return };
        let Some(id) = self.wm.by_surface(surface.wl_surface()).map(|m| m.id) else { return };
        let button = start_data.button;
        self.start_window_grab(id, Kind::Resize(edges.into()), start_data, button);
    }

    fn maximize_request(&mut self, surface: ToplevelSurface) {
        // Granted, as Hyalo's title bar and the capsule grant it: the maximize button an app
        // draws itself, or a double click on its own header (Chrome's web apps, Telegram), does
        // what the same click does on Hyalo's. Refused, the client laid itself out maximized,
        // got its old size back and jumped. Not before it is mapped — an
        // app restoring its last state opens at the size it is given — nor from fullscreen.
        match self.wm.by_surface(surface.wl_surface()).map(|m| (m.id, m.mapped, m.fullscreen)) {
            Some((id, true, Fullscreen::None)) => self.set_fullscreen(id, Fullscreen::Maximized),
            _ => {
                if surface.is_initial_configure_sent() {
                    surface.send_configure();
                }
            }
        }
    }

    fn minimize_request(&mut self, surface: ToplevelSurface) {
        // An app's own minimize button (Chrome's web apps, Telegram, a GTK header bar) does what
        // the capsule's does (wm/minimize.rs). The protocol sends no answer: the window simply
        // stops being shown. Not before it is mapped; a dialog goes with its window.
        if let Some(id) = self.wm.by_surface(surface.wl_surface()).filter(|m| m.mapped).map(|m| m.id)
            && let Err(err) = self.minimize(id)
        {
            tracing::debug!(%err, "minimize request");
        }
    }

    fn unmaximize_request(&mut self, surface: ToplevelSurface) {
        match self.wm.by_surface(surface.wl_surface()).map(|m| (m.id, m.fullscreen)) {
            Some((id, Fullscreen::Maximized)) => self.set_fullscreen(id, Fullscreen::None),
            _ => {
                if surface.is_initial_configure_sent() {
                    surface.send_configure();
                }
            }
        }
    }

    fn fullscreen_request(&mut self, surface: ToplevelSurface, _output: Option<smithay::reexports::wayland_server::protocol::wl_output::WlOutput>) {
        // A video player or a game asking for the whole screen: granted, on the output its
        // workspace is on.
        match self.wm.by_surface(surface.wl_surface()).map(|m| (m.id, m.mapped)) {
            Some((id, true)) => self.set_fullscreen(id, Fullscreen::Fullscreen),
            _ => {
                if surface.is_initial_configure_sent() {
                    surface.send_configure();
                }
            }
        }
    }

    fn unfullscreen_request(&mut self, surface: ToplevelSurface) {
        if let Some(id) = self.wm.by_surface(surface.wl_surface()).map(|m| m.id) {
            self.set_fullscreen(id, Fullscreen::None);
        }
    }

    fn app_id_changed(&mut self, surface: ToplevelSurface) {
        self.wm.dirty_windows = true;
        if let Some(id) = self.wm.by_surface(surface.wl_surface()).map(|m| m.id) {
            self.window_app_id_changed(id);
        }
    }

    fn title_changed(&mut self, surface: ToplevelSurface) {
        if let Some(id) = self.wm.by_surface(surface.wl_surface()).map(|m| m.id) {
            self.window_title_changed(id);
        }
    }

    /// A menu that closes when the user clicks or types outside it: the popup gets the
    /// keyboard and the pointer until it is dismissed. (The shell's own panels close through
    /// hyprland-focus-grab-v1, a different mechanism — protocols/focus_grab.rs.)
    fn grab(&mut self, surface: PopupSurface, seat: wl_seat::WlSeat, serial: Serial) {
        let seat: Seat<Hyalo> = Seat::from_resource(&seat).unwrap();
        let kind = PopupKind::Xdg(surface);
        let Ok(root) = find_popup_root_surface(&kind) else { return };
        // Locked: only the lock screen's own menus may take the input (lock.rs).
        if self.lock.is_locked() && !self.belongs_to_lock(&root) {
            return;
        }
        let mut grab = match self.popups.grab_popup(crate::focus::KeyboardFocus::Surface(root), kind, &seat, serial) {
            Ok(grab) => grab,
            Err(err) => {
                tracing::debug!(?err, "popup grab refused");
                return;
            }
        };
        if let Some(keyboard) = seat.get_keyboard() {
            // An input method (fcitx5) holds the keyboard for as long as a text field has the
            // focus. A menu opened then takes it over, as it takes the focus from the field: the
            // field loses the focus and the input method lets go. Refused, the menu stayed open
            // with no grab at all, and a click in another app no longer closed it.
            let input_method_holds = keyboard.with_grab(|_, g| g.is::<InputMethodKeyboardGrab>()).unwrap_or(false);
            // Any other grab (a window being dragged) is not taken over.
            if keyboard.is_grabbed()
                && !input_method_holds
                && !(keyboard.has_grab(serial) || keyboard.has_grab(grab.previous_serial().unwrap_or(serial)))
            {
                tracing::debug!("popup dismissed: the keyboard is grabbed by something else");
                grab.ungrab(PopupUngrabStrategy::All);
                return;
            }
            self.set_keyboard_focus(grab.current_grab().and_then(|f| f.surface()), serial);
            keyboard.set_grab(self, PopupKeyboardGrab::new(&grab), serial);
        }
        if let Some(pointer) = seat.get_pointer() {
            if pointer.is_grabbed()
                && !(pointer.has_grab(serial) || pointer.has_grab(grab.previous_serial().unwrap_or_else(|| grab.serial())))
            {
                tracing::debug!("popup dismissed: the pointer is grabbed by something else");
                grab.ungrab(PopupUngrabStrategy::All);
                return;
            }
            pointer.set_grab(self, PopupPointerGrab::new(&grab), serial, Focus::Keep);
        }
    }
}

impl Hyalo {
    /// A menu is open with the keyboard and the pointer its own (`grab`): what else would take
    /// them first (the overview) leaves them to it.
    pub fn menu_holds_input(&self) -> bool {
        let keyboard = self.seat.get_keyboard();
        keyboard.is_some_and(|k| k.with_grab(|_, g| g.is::<PopupKeyboardGrab<Hyalo>>()).unwrap_or(false))
    }

    /// The last menu of a chain closed: the keyboard leaves it for what the menu was opened
    /// from — if that takes the keyboard. A menu of the dock or the bar gives it back to the
    /// focused window instead: smithay's grab hands it to the menu's root, the dock, and what
    /// was typed next went nowhere until the window was clicked. Also when the grab was unset
    /// before the menu closed (smithay unsets any keyboard grab when an input method lets go of
    /// its own, see `grab`), which left the keyboard on the menu itself.
    fn popup_gave_keyboard_back(&mut self, surface: &PopupSurface) {
        // A submenu closing under a menu still open: the grab goes on, and moves the keyboard
        // to that menu itself.
        if surface.get_parent_surface().is_some_and(|p| self.popups.find_popup(&p).is_some()) {
            return;
        }
        let keyboard = self.seat.get_keyboard().unwrap();
        let root = find_popup_root_surface(&PopupKind::Xdg(surface.clone())).ok();
        let focus = keyboard.current_focus().and_then(|f| f.surface());
        let on_menu = focus.as_ref() == Some(surface.wl_surface());
        let on_root = focus.is_some() && focus == root;
        if !(on_menu || on_root) {
            return;
        }
        // The menu's grab ignores every focus change until it sees, on its next event, that its
        // menus are gone: end it now. (The pointer's ends itself on the next motion.)
        if self.menu_holds_input() {
            keyboard.unset_grab(self);
        }
        match root.filter(|r| self.takes_keyboard(r)) {
            Some(root) if on_menu => self.set_keyboard_focus(Some(root), SERIAL_COUNTER.next_serial()),
            Some(_) => {}
            None => self.focus_window_keyboard(),
        }
    }
}

fn check_grab(seat: &Seat<Hyalo>, surface: &WlSurface, serial: Serial) -> Option<PointerGrabStartData<Hyalo>> {
    let pointer = seat.get_pointer()?;
    if !pointer.has_grab(serial) {
        return None;
    }
    let start_data = pointer.grab_start_data()?;
    let (focus, _) = start_data.focus.as_ref()?;
    if !focus.id().same_client_as(&surface.id()) {
        return None;
    }
    Some(start_data)
}

/// The surface a hit belongs to: up through subsurfaces and popups to its toplevel or layer
/// surface, which is what a client names (focus grab whitelist, window lookups).
pub fn root_surface(state: &Hyalo, surface: &WlSurface) -> WlSurface {
    let mut s = surface.clone();
    loop {
        while let Some(parent) = get_parent(&s) {
            s = parent;
        }
        match state.popups.find_popup(&s).and_then(|p| find_popup_root_surface(&p).ok()) {
            Some(root) if root != s => s = root,
            _ => return s,
        }
    }
}

impl Hyalo {
    /// Called on every commit: first configures, popups, the first placement of a window.
    pub fn xdg_commit(&mut self, surface: &WlSurface) {
        // An X11 window has no configure to begin with: placed by its first frame
        // (xwayland.rs).
        if let Some(window) = self.window_for_surface(surface).filter(|w| w.x11_surface().is_some()) {
            let mapped = self.wm.by_window(&window).is_some_and(|m| m.mapped);
            let drawn = smithay::backend::renderer::utils::with_renderer_surface_state(surface, |s| s.buffer().is_some()).unwrap_or(false);
            if !mapped && drawn {
                self.window_mapped(&window);
            } else if mapped {
                self.window_committed(&window);
            }
            return;
        }
        if let Some(window) = self.window_for_surface(surface) {
            let initial_configure_sent = with_states(surface, |states| {
                states
                    .data_map
                    .get::<XdgToplevelSurfaceData>()
                    .unwrap()
                    .lock()
                    .unwrap()
                    .initial_configure_sent
            });
            let mapped = self.wm.by_window(&window).is_some_and(|m| m.mapped);
            if !initial_configure_sent {
                self.initial_configure(&window);
            } else if !mapped && window.geometry().size.w > 0 {
                self.window_mapped(&window);
            } else if mapped {
                self.window_committed(&window);
            }
        }

        self.popups.commit(surface);
        if let Some(PopupKind::Xdg(xdg)) = self.popups.find_popup(surface) {
            if !xdg.is_initial_configure_sent() {
                self.unconstrain_popup(&xdg);
                xdg.send_configure().expect("initial configure failed");
            } else if popup_geometry_changed(&xdg) {
                // A repaint is not a placement change. Only this popup's
                // descendants depend on its newly committed configured geometry.
                let kind = PopupKind::Xdg(xdg);
                if let Ok(root) = find_popup_root_surface(&kind) {
                    for (popup, _) in smithay::desktop::PopupManager::popups_for_surface(&root) {
                        if let PopupKind::Xdg(popup) = popup
                            && popup_has_ancestor(&popup, surface) {
                                self.unconstrain_popup(&popup);
                                if popup.is_initial_configure_sent() { let _ = popup.send_pending_configure(); }
                            }
                    }
                }
            }
        }
    }

    /// Reevaluate live reactive popups after output, reservation or root placement
    /// changes. Smithay suppresses unchanged configures and refuses nonreactive clients.
    pub(crate) fn reconstrain_popups(&self) {
        let mut roots = self.wm.windows.iter()
            .filter_map(|m| m.window.wl_surface().map(|s| s.into_owned())).collect::<Vec<_>>();
        for output in self.space.outputs() {
            roots.extend(layer_map_for_output(output).layers().map(|l| l.wl_surface().clone()));
        }
        for root in roots {
            for (popup, _) in smithay::desktop::PopupManager::popups_for_surface(&root) {
                if let PopupKind::Xdg(popup) = popup {
                    self.unconstrain_popup(&popup);
                    if popup.is_initial_configure_sent() { let _ = popup.send_pending_configure(); }
                }
            }
        }
    }

    pub(crate) fn unconstrain_popup(&self, popup: &PopupSurface) {
        let Ok(root) = find_popup_root_surface(&PopupKind::Xdg(popup.clone())) else {
            return;
        };
        // The popup's parent is a window or a layer surface; either way it must stay on the
        // output its root is on.
        let normal_window = self.wm.by_surface(&root).is_some();
        let (root_loc, output) = if let Some(m) = self.wm.by_surface(&root) {
            let output = self.wm.workspaces.get(&m.workspace).and_then(|w| self.output_named(&w.output));
            (m.rect.loc, output)
        } else {
            let found = self.space.outputs().find_map(|o| {
                let map = layer_map_for_output(o);
                let layer = map.layer_for_surface(&root, WindowSurfaceType::TOPLEVEL)?;
                let geo = layer::layer_geometry(&map, layer)?;
                Some((geo.loc + self.space.output_geometry(o)?.loc, o.clone()))
            });
            let Some((loc, output)) = found else { return };
            (loc, Some(output))
        };
        let Some(output) = output.or_else(|| self.space.outputs().next().cloned()) else { return };
        let Some(output_geo) = self.space.output_geometry(&output) else { return };

        // The positioner's target is relative to the parent's geometry.
        let target = popup_target(output_geo, layer::usable_zone(&output), normal_window,
            root_loc, get_popup_toplevel_coords(&PopupKind::Xdg(popup.clone())));
        popup.with_pending_state(|state| {
            state.geometry = state.positioner.get_unconstrained_geometry(target);
        });
    }
}

#[derive(Default)]
struct CommittedPopupGeometry(std::sync::Mutex<Option<smithay::utils::Rectangle<i32, smithay::utils::Logical>>>);

fn popup_geometry_changed(popup: &PopupSurface) -> bool {
    let geometry = popup.with_committed_state(|state| state.map(|s| s.geometry));
    with_states(popup.wl_surface(), |states| {
        states.data_map.insert_if_missing_threadsafe(CommittedPopupGeometry::default);
        let mut previous = states.data_map.get::<CommittedPopupGeometry>().unwrap().0.lock().unwrap();
        update_popup_geometry(&mut previous, geometry)
    })
}

fn update_popup_geometry(
    previous: &mut Option<smithay::utils::Rectangle<i32, smithay::utils::Logical>>,
    current: Option<smithay::utils::Rectangle<i32, smithay::utils::Logical>>,
) -> bool {
    let changed = *previous != current;
    *previous = current;
    changed
}

fn popup_has_ancestor(popup: &PopupSurface, ancestor: &WlSurface) -> bool {
    let mut parent = popup.get_parent_surface();
    while let Some(surface) = parent {
        if &surface == ancestor { return true; }
        parent = with_states(&surface, |states| states.data_map.get::<XdgPopupSurfaceData>()
            .and_then(|data| data.lock().unwrap().parent.clone()));
    }
    false
}

/// The usable zone is output-local; both the window and popup ancestry are global
/// offsets removed to reach the immediate parent's window-geometry coordinates.
fn popup_target(
    output: smithay::utils::Rectangle<i32, smithay::utils::Logical>,
    usable: smithay::utils::Rectangle<i32, smithay::utils::Logical>,
    normal: bool,
    root: smithay::utils::Point<i32, smithay::utils::Logical>,
    ancestry: smithay::utils::Point<i32, smithay::utils::Logical>,
) -> smithay::utils::Rectangle<i32, smithay::utils::Logical> {
    let mut target = if normal {
        smithay::utils::Rectangle::new(output.loc + usable.loc, usable.size)
    } else { output };
    target.loc -= root;
    target.loc -= ancestry;
    target
}

#[cfg(test)]
mod popup_area_tests {
    use super::*;
    use smithay::{utils::Rectangle, reexports::wayland_protocols::xdg::shell::server::xdg_positioner as p};
    #[test]
    fn repaint_commits_do_not_reconstrain_descendants() {
        let geometry = Rectangle::new((20, 30).into(), (200, 400).into());
        let mut previous = None;
        assert!(!update_popup_geometry(&mut previous, None));
        assert!(update_popup_geometry(&mut previous, Some(geometry)));
        for _ in 0..100 { assert!(!update_popup_geometry(&mut previous, Some(geometry))); }
        assert!(update_popup_geometry(&mut previous, Some(Rectangle::new((30, 40).into(), geometry.size))));
    }
    #[test]
    fn tall_popup_excludes_both_exclusive_zones_and_reconstrains_after_they_change() {
        let output = Rectangle::new((-1000, 200).into(), (800, 600).into());
        let root = (-900, 300).into();
        let ancestry = (25, 20).into();
        let positioner = PositionerState {
            rect_size: (200, 2000).into(), anchor_rect: Rectangle::new((0, 0).into(), (50, 30).into()),
            anchor_edges: p::Anchor::BottomLeft, gravity: p::Gravity::BottomRight,
            constraint_adjustment: p::ConstraintAdjustment::FlipY | p::ConstraintAdjustment::SlideY | p::ConstraintAdjustment::ResizeY,
            reactive: true, ..Default::default()
        };
        for usable in [Rectangle::new((0, 40).into(), (800, 510).into()), Rectangle::new((0, 100).into(), (800, 400).into())] {
            let target = popup_target(output, usable, true, root, ancestry);
            let configured = positioner.get_unconstrained_geometry(target);
            assert!(configured.loc.y >= target.loc.y);
            assert!(configured.loc.y + configured.size.h <= target.loc.y + target.size.h);
            assert!(configured.size.h <= usable.size.h);
            let layer = popup_target(output, usable, false, root, ancestry);
            assert_eq!(layer.size, output.size, "a bar's own reservation cannot exclude its menu");
        }
    }
}
