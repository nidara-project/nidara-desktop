// SPDX-License-Identifier: LGPL-3.0-or-later
//! The loop for a layer surface built from an application's model (#1296 step 2b): what
//! `run_window` is to a window, for a panel or a widget board of the shell. The kit loads the
//! look and follows the appearance, lays the model's tree out across the surface, routes its
//! events, answers the screen reader and paints; the model gives its tree and says what an
//! activation means.
use crate::host_view::requests::Convergence;
use crate::{Activated, Glyphs, Node, ReaderRevision, ShellSurface, WindowAppearance, WindowStyle};
use nk_platform::exports::Exports;
use nk_text::{FontSet, ParleyBackend, TextBackend};
use nk_wayland::{Application, Event, Frame, Material, Options, Result, ShellSurfaceSpec, Surface};
use std::{sync::Arc, time::Instant};
use zbus::blocking::Connection;

/// Content and actions for a layer surface. Return true from an update to lay it out again.
pub trait ShellSurfaceModel {
    /// The surface's tree, laid out across the whole surface.
    fn content(&self, look: &WindowStyle) -> Node;
    fn activate(&mut self, action: Activated) -> bool;

    /// Read any ready background results without blocking.
    fn poll(&mut self) -> bool {
        false
    }

    /// The surface is done: it closes.
    fn done(&self) -> bool {
        false
    }
}

/// A layer surface's name, where it goes and how it looks.
pub struct ShellSurfaceOptions<'a> {
    /// The reader's name for the surface.
    pub title: &'a str,
    pub layer: ShellSurfaceSpec,
    /// Dark whatever the portal says, as the shell's surfaces are.
    pub dark: bool,
    /// Reuse an app's existing session bus connection.
    pub bus: Option<&'a Connection>,
}

/// Run a layer surface from a model with the kit's look, following the appearance.
pub fn run_shell_surface<Model: ShellSurfaceModel>(
    options: ShellSurfaceOptions<'_>,
    init: impl FnOnce(&Exports) -> Result<Model>,
) -> Result<()> {
    let start = Instant::now();
    let exports = Exports::load(&Exports::root())?;
    let bus = match options.bus {
        Some(bus) => bus.clone(),
        None => Connection::session().map_err(|error| error.to_string())?,
    };
    let (appearance, look, reduced) = if options.dark {
        WindowAppearance::start_dark(&bus, &exports)?
    } else {
        WindowAppearance::start(&bus, &exports)?
    };
    let mut surface = ShellSurface::new(options.title, 1, ReaderRevision::Every);
    surface.set_style(look.tokens.clone(), look.types.clone(), reduced);
    let model = init(&exports)?;
    nk_wayland::run_layer(
        LayerLoop {
            surface,
            look,
            reduced,
            exports,
            appearance,
            text: Box::new(ParleyBackend::with_system_fonts(Arc::new(
                FontSet::discover_required()?,
            ))?),
            glyphs: Glyphs::new(nk_icons::Icons::nidara()?),
            model,
            size: (0., 0.),
            scale: 1.,
            dirty: true,
            convergence: Convergence::default(),
        },
        Options {
            app_id: options.layer.namespace,
            title: options.title,
            size: options.layer.placement.size,
            material: true,
            map: true,
            require_material: None,
        },
        options.layer,
        None,
        start,
    )
}

struct LayerLoop<Model> {
    surface: ShellSurface,
    look: WindowStyle,
    reduced: bool,
    exports: Exports,
    appearance: WindowAppearance,
    text: Box<dyn TextBackend>,
    glyphs: Glyphs,
    model: Model,
    size: (f64, f64),
    scale: f64,
    /// The model changed: its tree is laid out again on this turn.
    dirty: bool,
    convergence: Convergence,
}

impl<Model: ShellSurfaceModel> LayerLoop<Model> {
    fn actions(&mut self, actions: Vec<Activated>) {
        for action in actions {
            self.dirty |= self.model.activate(action);
        }
    }

    /// The model's tree laid out again if it changed, the frame taken and drawn, the reader
    /// told; the surface closed once the model is done.
    fn commit(&mut self, w: &mut Surface, changed: bool) -> Result<()> {
        if self.model.done() {
            w.close();
            return Ok(());
        }
        if !changed && !self.dirty {
            return Ok(());
        }
        if self.size.0 > 0. && (self.dirty || self.surface.host().has_rebuilds()) {
            let mut convergence = std::mem::take(&mut self.convergence);
            let result = convergence.run(|again| {
                self.dirty = false;
                let tree = self.model.content(&self.look);
                let whole = [0., 0., self.size.0, self.size.1];
                self.surface
                    .show(&tree, whole, whole, self.scale, self.text.as_mut());
                let effects = self.surface.dispatch(w);
                for (_, action) in effects.activated {
                    self.dirty |= self.model.activate(action);
                }
                let retry = self.dirty || effects.rebuild;
                if !again {
                    self.dirty = false;
                    self.surface.host_mut().clear_rebuilds();
                }
                Ok(retry)
            });
            self.convergence = convergence;
            result?;
            w.set_text_input(self.surface.host().text_input());
        }
        let (look, glyphs) = (&self.look, &mut self.glyphs);
        self.surface
            .refresh(w, true, |f| look.glass(f), &mut |n, s| glyphs.get(n, s))?;
        self.surface.publish();
        Ok(())
    }
}

impl<Model: ShellSurfaceModel> Application for LayerLoop<Model> {
    fn poll_interval_ms(&self) -> u32 {
        self.surface.poll_interval_ms()
    }

    fn idle(&mut self, w: &mut Surface) -> Result<()> {
        if let Some((look, reduced)) = self.appearance.poll(&self.exports) {
            self.surface
                .set_style(look.tokens.clone(), look.types.clone(), reduced);
            (self.look, self.reduced) = (look, reduced);
            self.dirty = true;
        }
        self.dirty |= self.model.poll();
        let turned = self.surface.turn(w, self.text.as_mut());
        let changed = turned.changed;
        self.actions(turned.answered);
        self.actions(turned.ticked);
        self.commit(w, changed)?;
        if !w.is_closed() {
            self.surface
                .sync_tooltip(w, true, &self.look, self.text.as_mut());
        }
        Ok(())
    }

    fn event(&mut self, event: Event, w: &mut Surface) -> Result<()> {
        if w.is_closed() {
            return Ok(());
        }
        if self.surface.tooltip_event(&event) {
            return Ok(());
        }
        let changed = match &event {
            Event::Configure | Event::PreferredScale(_) => {
                let (width, height) = w.size();
                self.size = (f64::from(width), f64::from(height));
                self.scale = w.scale();
                self.dirty = true;
                true
            }
            Event::Error(e) => return Err(e.clone()),
            _ => {
                let routed = self.surface.event(&event, w);
                let changed = routed.changed;
                for (_, action) in routed.actions() {
                    self.dirty |= self.model.activate(action);
                }
                changed
            }
        };
        self.commit(w, changed)
    }

    fn paint(&mut self, frame: Frame) -> Result<nk_wayland::Painted> {
        let glyphs = &mut self.glyphs;
        self.surface
            .paint(&frame, &mut |n, s| glyphs.get(n, s), |_, _| Ok(()))
    }

    fn material(&self) -> Option<Material> {
        self.look.glass(self.surface.frame())
    }
}
