// SPDX-License-Identifier: LGPL-3.0-or-later
//! An owner's list as a view of its surface's host (VIEW.md §13.9, #1296 step 2c), for a
//! surface that cannot open popups: a lock surface has no `xdg_popup` (ext-session-lock), so
//! the login and lock screens' menus open here. The host lifts the view onto a layer of the
//! surface (`Host::lift`, `nidara-layers-v1`), its glass Hyalo's, so it sits on the content
//! and never under it, as a popup would; the host routes the layer's pointer to it.
//!
//! It is what `Window`'s popup is, without the popup: the same rows, the same keys (the
//! arrows, Home and End move; Enter and Space choose; Escape closes; Tab closes and moves
//! on), the same panel glass by its short side, the same size (as wide as the owner and its
//! rows, as tall as its rows, never past the surface). What differs is only what a popup has
//! for free: where it goes (below the owner, above it when there is no room, kept inside the
//! surface) and the click outside it that closes it, which the surface's host reports.
//!
//! The app gives it a view of its host to live in, and hands it the layer's pointer events
//! (`event`), the surface's keys while it is open (`key`) and a press elsewhere (`close`). A
//! row chosen comes back as its index, which `choose` hands to the owner as the popup's
//! choice is.
use crate::components::{ListSpec, Request as ComponentRequest};
use crate::host::Glyphs;
use crate::host_view::{Host, ViewId};
use crate::state::{Activated, ViewState};
use crate::view::Key;
use crate::window::WindowLook;
use nk_text::TextBackend;
use nk_wayland::{LayerEvent, LayerId, Pane, Result, Surface};
use std::time::Instant;

/// Where a list's region ids start, clear of the surface's own view: give its view these.
pub const MENU_REGIONS: u32 = 2_000_000;
/// Between the owner and its list.
const GAP: f64 = 4.;

/// What a key did to the open list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MenuKey {
    /// Not the list's: the surface handles it.
    Ignored,
    /// The lit row moved; repaint.
    Moved,
    /// Row `n` was chosen.
    Choose(usize),
    /// Escape: close it.
    Close,
    /// Tab (`false`) or Shift+Tab (`true`): close it, and move the focus on from its owner.
    Tab(bool),
}

/// The row a key moves to, from row `at` of `n`: the arrows wrap, Home and End go to the ends.
pub(crate) fn step(sym: u32, at: usize, n: usize) -> Option<usize> {
    if n == 0 {
        return None;
    }
    match sym {
        0xff52 => Some((at + n - 1) % n),
        0xff54 => Some((at + 1) % n),
        0xff50 => Some(0),
        0xff57 => Some(n - 1),
        _ => None,
    }
}

/// The list's rows laid out in `view` at `width`, and how big they ask to be: at least
/// `width` wide (the owner's), as wide as the widest row, as tall as the rows, inside `room`.
pub(crate) fn measure(
    view: &mut ViewState,
    list: &ListSpec,
    width: f64,
    room: (f64, f64),
    scale: f64,
    tokens: crate::components::ComponentLook<'_>,
    text: &mut dyn TextBackend,
) -> (f64, f64) {
    let edge = list.edge;
    let lay = |view: &mut ViewState, text: &mut dyn TextBackend, w: f64| {
        view.layout_in(
            &list.node,
            [edge, edge, (w - 2. * edge).max(1.), room.1.max(1.)],
            scale,
            tokens,
            text,
            Instant::now(),
        );
    };
    lay(view, text, width.max(2. * edge + 1.));
    let natural = view.natural_size(text).0 + 2. * edge;
    let width = width.max(natural).min(room.0).max(2. * edge + 1.);
    lay(view, text, width);
    let rows = view
        .placed()
        .iter()
        .find_map(|p| match p.what {
            crate::layout::What::Scroll { content, .. } if p.key == list.scroll => Some(content),
            _ => None,
        })
        .unwrap_or(0.);
    (width, (rows + 2. * edge).min(room.1).max(1.))
}

/// Row `n` of `owner`'s list chosen: the owner hears it as the popup's choice.
pub fn choose(state: &mut ViewState, owner: &Key, n: usize) -> Option<Activated> {
    let value = state.list(owner)?.items.get(n)?.value.clone();
    state.respond(owner, ComponentRequest::Set(value))
}

pub struct ListMenu {
    owner: Key,
    /// The view the owner is in.
    from: ViewId,
    /// The view the list is in, lifted onto a layer while it is open.
    view: ViewId,
    list: ListSpec,
}

/// Where a list of `size` goes for an owner at `owner`: below it, or above it when there is
/// less room below; its left edge on the owner's, or its right edge on the owner's when that
/// keeps it on the surface (a bar's menu at the right of the screen). The host's rule, so no
/// list computes its own place.
pub fn beside(owner: crate::Rect, size: (f64, f64), surface: (f64, f64)) -> (f64, f64) {
    let below = surface.1 - (owner[1] + owner[3] + GAP);
    let above = owner[1] - GAP;
    let y = if size.1 <= below || below >= above {
        owner[1] + owner[3] + GAP
    } else {
        owner[1] - GAP - size.1
    };
    let x = if owner[0] + size.0 <= surface.0 {
        owner[0]
    } else {
        (owner[0] + owner[2] - size.0).max(0.)
    };
    (x.round(), y.round())
}

impl ListMenu {
    /// Opens `owner`'s list (the owner in the host's view `from`) in the host's view `view`,
    /// lifted onto a layer of `window` beside the owner, kept inside `surface` (the surface's
    /// size). Opened from the keyboard (`keys`), its chosen row is lit from the start. `None`
    /// when the owner is not laid out, its list is empty or the compositor has no layers.
    #[allow(clippy::too_many_arguments)]
    pub fn open(
        host: &mut Host,
        window: &mut Surface,
        from: ViewId,
        view: ViewId,
        owner: Key,
        list: &ListSpec,
        keys: bool,
        surface: (f64, f64),
        scale: f64,
        look: &WindowLook,
        text: &mut dyn TextBackend,
    ) -> Result<Option<Self>> {
        if !window.supports_layers() {
            return Ok(None);
        }
        let state = host.view_mut(from).state_mut();
        let (Some(list), Some(r)) = (state.resolve_list(&owner, list), state.rect(&owner)) else {
            return Ok(None);
        };
        if list.items.is_empty() {
            return Ok(None);
        }
        let below = surface.1 - (r[1] + r[3] + GAP);
        let above = r[1] - GAP;
        let menu = host.view_mut(view);
        *menu.state_mut() = ViewState::new(MENU_REGIONS);
        menu.set_style(look.tokens.clone(), look.types.clone(), false);
        let (w, h) = measure(
            menu.state_mut(),
            &list,
            r[2],
            (surface.0, below.max(above).max(1.)),
            scale,
            look.tokens.with_types(&look.types),
            text,
        );
        let (x, y) = beside(r, (w, h), surface);
        let (w, h) = (w.ceil(), h.ceil());
        menu.set_bounds([0., 0., w, h]);
        let row = list.items[list.selected].key.clone();
        menu.state_mut().request(&row, false);
        if !keys {
            menu.state_mut().hide_ring();
        }
        let material = look.panel.at(w.min(h)).ok().map(|mut g| {
            g.shapes = vec![Pane {
                x: 0.,
                y: 0.,
                width: w,
                height: h,
                radius: list.radius,
                exponent: 2.,
                pointer: None,
            }];
            g
        });
        if !host.lift(window, view, [x, y, w, h], material.as_ref())? {
            return Ok(None);
        }
        host.view_mut(from)
            .state_mut()
            .set_expanded(Some(owner.clone()));
        Ok(Some(Self {
            owner,
            from,
            view,
            list,
        }))
    }

    pub fn owner(&self) -> &Key {
        &self.owner
    }

    /// The layer it is on, to route `Event::Layer` by.
    pub fn layer(&self, host: &Host) -> Option<LayerId> {
        host.lift_of(self.view).map(|(l, _)| l)
    }

    /// Whether a point of the surface falls on the list.
    pub fn contains(&self, host: &Host, x: f64, y: f64) -> bool {
        host.lift_of(self.view)
            .is_some_and(|(_, [rx, ry, w, h])| x >= rx && y >= ry && x < rx + w && y < ry + h)
    }

    /// The pointer on the list, through its host: a row under it lit, a row released on
    /// chosen.
    pub fn event(&mut self, host: &mut Host, event: LayerEvent) -> Option<usize> {
        let (_, lifted) = host.layer_event(self.layer(host)?, event)?;
        let a = lifted.activated?;
        self.list.items.iter().position(|i| i.key == a.key)
    }

    /// A key while it is open.
    pub fn key(&mut self, host: &mut Host, sym: u32) -> MenuKey {
        let n = self.list.items.len();
        let view = host.view_mut(self.view).state_mut();
        let at = view
            .focus()
            .and_then(|key| self.list.items.iter().position(|i| &i.key == key))
            .unwrap_or(self.list.selected)
            .min(n.saturating_sub(1));
        if let Some(to) = step(sym, at, n) {
            // The keyboard takes over from the pointer: only its row is lit.
            view.pointer_leave();
            view.request(&self.list.items[to].key, false);
            host.touch(self.view);
            return MenuKey::Moved;
        }
        match sym {
            0xff0d | 0xff8d | 0x20 => MenuKey::Choose(at),
            0xff1b => MenuKey::Close,
            0xff09 => MenuKey::Tab(false),
            0xfe20 => MenuKey::Tab(true),
            _ => MenuKey::Ignored,
        }
    }

    /// Whether its rows are still moving (a press fading), so the host keeps painting.
    pub fn animating(&self, host: &Host) -> bool {
        host.view(self.view).animating()
    }

    /// Paints the list when anything of it changed: its rows on the panel glass, its border
    /// drawn, and without the compositor's glass (D5) its own opaque ground. Called before the
    /// surface's redraw, which stages the layer with it.
    pub fn paint(
        &mut self,
        host: &mut Host,
        window: &mut Surface,
        look: &WindowLook,
        text: &mut dyn TextBackend,
        glyphs: Option<&mut Glyphs>,
    ) -> Result<()> {
        let tokens = look.tokens.with_types(&look.types);
        let style = self.list.clone();
        host.paint_lifted(window, self.view, |c, view, material| {
            if view.animating() {
                view.state_mut().tick(tokens, text, Instant::now());
            }
            let [_, _, w, h] = view.bounds();
            let whole = nk_text::Rect {
                x: 0.,
                y: 0.,
                width: w as f32,
                height: h as f32,
            };
            // Without the compositor's glass, its own ground.
            if !material {
                let mut ground = style.background;
                ground.components[3] = 1.;
                c.rounded_rect(whole, style.radius, ground);
            }
            match glyphs {
                Some(g) => view.state().paint_with_glyphs(c, tokens, g, None, false)?,
                None => view.state().paint(c, tokens, &mut |_, _| None, None)?,
            }
            c.rounded_ring(whole, style.radius, style.border, style.border_color);
            Ok(())
        })
    }

    /// Closes it: off its layer, the owner no longer expanded and the focus back on it, its
    /// ring shown only when the list was worked from the keyboard (`keys`).
    pub fn close(self, host: &mut Host, window: &mut Surface, keys: bool) {
        host.lower(window, self.view);
        let state = host.view_mut(self.from).state_mut();
        state.set_expanded(None);
        state.request(&self.owner, false);
        if !keys {
            state.hide_ring();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::beside;

    #[test]
    fn a_list_goes_below_its_owner_above_when_there_is_less_room_and_stays_on_the_surface() {
        let surface = (1280., 720.);
        // Below, its left edge on the owner's.
        assert_eq!(
            beside([100., 40., 40., 30.], (120., 90.), surface),
            (100., 74.)
        );
        // Near the bottom: above it.
        assert_eq!(
            beside([100., 650., 40., 30.], (120., 90.), surface),
            (100., 556.)
        );
        // At the right edge: its right edge on the owner's.
        assert_eq!(
            beside([1220., 20., 40., 30.], (120., 90.), surface),
            (1140., 54.)
        );
    }
}
