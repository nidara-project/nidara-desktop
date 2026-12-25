// SPDX-License-Identifier: GPL-3.0-or-later
//! One output's dock (DOCK.md §2): a layer root on that output's own connection. It reads
//! the hub's latest frame on `Event::Wake`, lays out, paints icons/dots/separators (the
//! glass is Hyalo's), and sends what a click asks for back to the hub. It never calls a
//! service from its own loop.
use crate::actions::{Action, primary};
use crate::apps::{TRASH_EMPTY, TRASH_FULL};
use crate::chooser::{Candidate, Chooser};
use crate::geometry::{DOT, Layout, PAD, Position, Slot, capsule_radius, envelope, layout};
use crate::hub::{Frame, Request};
use crate::menu::Command;
use crate::model::{Item, Kind, View};
use crate::popup::{Look, Outcome, Overlay, Popup};
use crate::spring::Spring;
use nk_render::{Canvas, ImageFit, Raster, rgba};
use nk_text::{Rect, TextBackend};
use nk_wayland::{
    Application, Edges, Event, KeyboardMode, Material, Options, Pane, PopupSide, ShellSurfaceLevel,
    ShellSurfaceOutput, ShellSurfacePlacement, ShellSurfaceSpec, Surface, TokenRequest, WakeSource,
    Waker,
};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, TryRecvError};
use std::time::{Duration, Instant};

pub const NAMESPACE: &str = "nidara-dock";
const LEFT_BUTTON: u32 = 0x110;
/// Between the capsule and a popup it opens, logical pixels.
const POPUP_GAP: i32 = 6;
const RIGHT_BUTTON: u32 = 0x111;
const MIDDLE_BUTTON: u32 = 0x112;

pub struct Dock {
    locale_generation: u64,
    icon_start: Instant,
    icons_presented: bool,
    metrics_commit: u64,
    frames: Receiver<Arc<Frame>>,
    hub: Sender<Request>,
    output_name: String,
    /// The output's logical size, as the supervisor last saw it.
    output_size: (u32, u32),
    frame: Arc<Frame>,
    /// The resting layout (placement, exclusive zone, minimize targets), with room to
    /// magnify in when magnification is on.
    layout: Layout,
    /// What is drawn, hit and given to the screen reader now: `layout` magnified around
    /// the pointer, `presence` of the way in (geometry.rs `magnify`).
    shown: Layout,
    presence: Spring,
    presence_target: f64,
    presence_at: Instant,
    /// When `shown` last moved, and each separator's offset (device pixels) from where it
    /// moved to: it settles onto a whole pixel once the strip stands still (`settle`).
    moved_at: Instant,
    rules: HashMap<usize, f64>,
    rules_at: Instant,
    settling: bool,
    /// The input region last sent: the glass and the icons that grew out of it.
    input: Vec<[i32; 4]>,
    /// When the reader last heard where things are: at most 10 times a second while
    /// magnification moves them, and always once it settles.
    semantics_at: Instant,
    pointer: (f64, f64),
    pressed: Option<usize>,
    /// The middle button's press, released on the same slot to act.
    middle: Option<usize>,
    /// The wheel's walk through an app's windows (cycle.rs).
    cycle: crate::cycle::Cycle,
    /// Token requests in flight, and what each will start once it has its token.
    pending: HashMap<TokenRequest, Request>,
    /// The minimized windows' pictures this dock shows (thumbs.rs).
    thumbs: crate::thumbs::Thumbs,
    /// `None` before the first, which goes even with none minimized: by it Hyalo knows which
    /// layer is the dock.
    published: Option<Published>,
    /// The minimized windows whose slots have something in them: in the last frame painted,
    /// and on the screen.
    painted: BTreeSet<u64>,
    pictured: BTreeSet<u64>,
    /// The last keyboard-focus request taken, and the item holding the focus while the dock
    /// has the keyboard (by key: items move between frames).
    keyboard_seen: u64,
    focus: Option<String>,
    /// The focused window when the dock took the keyboard: once another window is focused
    /// (a click on it), the dock lets go, since an exclusive layer keeps the keys otherwise.
    focus_window: Option<u64>,
    /// Whether the reader's link has been woken through this dock's waker (set before the
    /// first tree, DOCK.md §7).
    reader_woken: bool,
    waker: Waker,
    /// The one popup (a menu), and what draws it: loaded with the first one.
    popup: Option<Overlay>,
    /// The last frame, kept so the next repaints only what changed.
    raster: nk_render::RetainedFrame,
    /// Holds the open popup's widget, the kit's menu or popover (`nk::shell::Host::hold`); the dock
    /// draws itself and has no views of its own.
    host: nk::shell::Host,
    /// The strip's view in `host`: the icons and their marks, laid out where the dock's
    /// geometry puts them and painted by the kit (#1296 step 3a).
    strip: nk::shell::ViewId,
    /// The strip's view has the look's style (false again when the look changes).
    strip_styled: bool,
    /// The scale the strip was last laid out at, for a tree built between frames.
    strip_scale: f64,
    /// The size the strip was last laid out at.
    strip_laid: Option<(u32, u32)>,
    /// The pictures the strip's icons name: each item's art, a minimized window's picture.
    strip_glyphs: Option<nk::Glyphs>,
    look: Option<Look>,
    /// Popups opened so far: each takes its own semantic ID range.
    popups: u64,
    /// A press that closed the popup is consumed, its release too: never replayed.
    swallow: bool,
    /// The attention bounce of each slot (attention.rs).
    attention: crate::attention::Attention,
    /// The look was asked for once (counts, tooltips), whether or not it came.
    look_tried: bool,
    /// Where the pointer rests, and the tooltip it brought (tooltip.rs).
    hover: crate::tooltip::Hover,
    tooltip: Option<crate::tooltip::Tooltip>,
    /// Auto-hide's state and slide (autohide.rs), and the placement last sent.
    hide: crate::autohide::Hide,
    placed: Option<ShellSurfacePlacement>,
    /// A separator's drag resizing the dock, while the button is held (resize.rs).
    drag: Option<crate::resize::Drag>,
    /// The latest frame from the hub; `frame` is it with a pin in the air or a dropped
    /// order still held over it (reorder.rs).
    source: Arc<Frame>,
    /// A left press on a pin while it may still become a long press: slot, where, when.
    long: Option<(usize, (f64, f64), Instant)>,
    reorder: Option<crate::reorder::Reorder>,
    /// The order a drop asked for, until the service's view has it.
    held: Option<(Vec<String>, Instant)>,
    /// A pin dropped off the strip: not drawn until the service's view has unpinned it.
    gone: Option<(String, Instant)>,
    unpin_preview: Option<crate::reorder::Reorder>,
    /// Files or folders dragged over the strip from another app, and where a drop would
    /// go now (drops.rs).
    dropping: Option<crate::drops::Target>,
    /// A drop just sent to pin: its slot stays open until the service's view has more pins
    /// in that section than it had then (or `HOLD` passes), so the strip does not close
    /// the gap and open it again a moment later.
    dropped: Option<(crate::drops::Target, usize, Instant)>,
    /// What the drag over the strip carries (files, or an app from Apps).
    drop_offer: crate::drops::Offer,
    drop_uris: Vec<String>,
    drop_types: Option<Vec<String>>,
    drop_probe: Option<Receiver<Option<Vec<String>>>>,
    /// The pin in the air, in a layer of its own so it can leave the strip.
    float: Option<nk_wayland::LayerId>,
    /// "Remove" over the pin in the air while a drop would unpin it.
    remove_tip: Option<crate::tooltip::Tooltip>,
    /// A running app dropped off the strip: its picture stays where it was let go until
    /// the service's view has it as a running slot, then slides there.
    landing: Option<Landing>,
    /// A pin dropped off the strip that is not running: it goes up in a puff where it was
    /// let go.
    poof: Option<Poof>,
    /// Each item's way still to go to its slot, after the order changed under it.
    slides: HashMap<String, Slide>,
    slides_at: Instant,
    /// Windows that have just landed in their slots: the app's icon grows in at the corner of
    /// each picture instead of appearing on it.
    arrived: HashMap<u64, Instant>,
}

/// Where the minimized windows' places are, and which show their picture.
type Published = (BTreeMap<u64, [f64; 4]>, BTreeSet<u64>);

/// The glass's two ends among the slides (`Dock::slides`).
const GLASS: [&str; 2] = ["glass:start", "glass:end"];

/// How long the app's icon takes to grow in over a window that has landed.
const ARRIVE: Duration = Duration::from_millis(180);

/// A window picture's longest side, in pixels: sharp in a 128 px slot (64 px icons at
/// scale 2), and 256 KiB at most each.
pub const THUMB_SIDE: u32 = 256;
/// The reader's bounds follow magnification at most this often while it moves.
const SEMANTICS_EVERY: std::time::Duration = std::time::Duration::from_millis(100);
/// The reader's node for the dock itself; its items' controls are numbered after it.
const DOCK_NODE: nk_a11y::NodeId = 1;
/// What an item's key is followed by in its control's (`item_control`).
const ITEM_CONTROL: &str = "/item";
/// What a reader's activation of an item reports.
const ITEM_ACTION: &str = "dock-item";

/// The key of item `key`'s control in the strip: what a reader and the keyboard reach.
fn item_control(key: &str) -> String {
    format!("{key}{ITEM_CONTROL}")
}
/// The app's icon on a minimized window's picture, as a share of the slot (DockIcon.ts).
const BADGE: f64 = 0.45;
/// How far attention lifts an icon, as a share of the capsule's padding: the icon and its
/// count stay inside the capsule, so the surface never grows for it.
const LIFT: f64 = 0.5;
/// A count's pill height, as a share of the icon. It sits inside the icon's square, in its
/// top-right corner: out of it, it reached into the gap and up to the next slot.
const COUNT: f64 = 0.36;

pub(crate) fn slots(view: &View) -> Vec<Slot> {
    view.items
        .iter()
        .map(|i| {
            if i.kind == Kind::Separator {
                Slot::Separator
            } else {
                Slot::Icon
            }
        })
        .collect()
}

/// Where the item at `slot` of `before` is in `after`, if it is still there.
fn place_after(slot: usize, before: &View, after: &View) -> Option<usize> {
    let key = &before.items.get(slot)?.key;
    after.items.iter().position(|i| i.key == *key)
}

/// The keyboard is the dock's only while it holds the roving focus (Shell1 `focus:dock`);
/// a click never takes it from the app. `gap` is the margin on the anchored edge: 0 in
/// place (the surface reaches the screen edge, `geometry::to_edge`), negative by however far
/// auto-hide has slid the dock out (autohide.rs).
pub fn placement(l: &Layout, keyboard: bool, gap: i32) -> ShellSurfacePlacement {
    let (anchor, margin) = match l.position {
        Position::Bottom => (Edges::BOTTOM, [0, 0, gap, 0]),
        Position::Left => (Edges::LEFT, [0, 0, 0, gap]),
        Position::Right => (Edges::RIGHT, [0, gap, 0, 0]),
    };
    ShellSurfacePlacement {
        anchor,
        size: l.size,
        exclusive_zone: l.exclusive_zone,
        margin,
        keyboard: if keyboard {
            KeyboardMode::Exclusive
        } else {
            KeyboardMode::None
        },
    }
}

impl Dock {
    pub fn new(
        frames: Receiver<Arc<Frame>>,
        hub: Sender<Request>,
        output_name: String,
        output_size: (u32, u32),
        frame: Arc<Frame>,
        waker: Waker,
    ) -> Self {
        let layout = Self::lay(&frame, output_size);
        let mut host = nk::shell::Host::new();
        let strip = host.add(nk::shell::HostView::new(1), nk::shell::Takes::Bounds);
        let hide = crate::autohide::Hide::new(frame.prefs.auto_hide);
        Self {
            locale_generation: crate::i18n::generation(),
            icon_start: Instant::now(),
            icons_presented: false,
            metrics_commit: 0,
            frames,
            hub,
            output_name,
            output_size,
            source: frame.clone(),
            long: None,
            reorder: None,
            held: None,
            gone: None,
            unpin_preview: None,
            dropping: None,
            dropped: None,
            drop_offer: crate::drops::Offer::Files,
            drop_uris: Vec::new(),
            drop_types: None,
            drop_probe: None,
            float: None,
            remove_tip: None,
            landing: None,
            poof: None,
            slides: HashMap::new(),
            arrived: HashMap::new(),
            slides_at: Instant::now(),
            frame,
            shown: layout.clone(),
            presence: Spring::default(),
            presence_target: 0.,
            presence_at: Instant::now(),
            moved_at: Instant::now(),
            rules: HashMap::new(),
            rules_at: Instant::now(),
            settling: false,
            input: vec![],
            semantics_at: Instant::now(),
            layout,
            pointer: (0., 0.),
            pressed: None,
            middle: None,
            cycle: Default::default(),
            pending: HashMap::new(),
            thumbs: Default::default(),
            published: None,
            painted: BTreeSet::new(),
            pictured: BTreeSet::new(),
            keyboard_seen: 0,
            focus: None,
            focus_window: None,
            reader_woken: false,
            waker,
            popup: None,
            raster: nk_render::RetainedFrame::default(),
            host,
            strip,
            strip_styled: false,
            strip_scale: 1.,
            strip_laid: None,
            strip_glyphs: None,
            look: None,
            popups: 0,
            swallow: false,
            attention: Default::default(),
            look_tried: false,
            hover: Default::default(),
            tooltip: None,
            hide,
            placed: None,
            drag: None,
        }
    }

    /// The pointer's distance from the dock's screen edge (resize.rs `depth`).
    fn depth(&self, w: &Surface) -> f64 {
        crate::resize::depth(self.layout.position, w.size(), self.pointer)
    }

    /// Ask for an icon size; the hub sends it through Config1, one Apply at a time.
    fn ask_icon_size(&self, size: u32) {
        let _ = self.hub.send(Request::IconSize(size));
    }

    /// Escape or a second button during a drag: back to the size it started from, through
    /// the same checked Apply.
    fn cancel_drag(&mut self) {
        if let Some(d) = self.drag.take() {
            eprintln!("nidara-shell: the resize was cancelled");
            self.ask_icon_size(d.start());
        }
    }

    fn hide_delay(&self) -> std::time::Duration {
        std::time::Duration::from_millis(self.frame.prefs.hide_delay_ms as u64)
    }

    /// Send the placement when it changed: the layout, the keyboard, or the slide.
    fn place(&mut self, w: &mut Surface) -> nk_wayland::Result<()> {
        let p = placement(
            &self.layout,
            self.focus.is_some(),
            crate::autohide::margin(&self.layout, self.hide.slide),
        );
        if self.placed.as_ref() != Some(&p) {
            w.set_shell_surface_placement(p)?;
            self.placed = Some(p);
        }
        Ok(())
    }

    /// Auto-hide's clock: hide when due unless a popup or the keyboard holds the dock,
    /// and slide toward where it is wanted.
    fn slide(&mut self, w: &mut Surface) -> nk_wayland::Result<()> {
        let held = self.popup.is_some() || self.focus.is_some();
        if self
            .hide
            .tick(Instant::now(), held, self.frame.prefs.reduce_motion)
        {
            self.place(w)?;
            self.reshape(w);
        }
        Ok(())
    }

    fn lay(frame: &Frame, output: (u32, u32)) -> Layout {
        let reserved = if frame.prefs.position.horizontal() {
            0.
        } else {
            frame.reserved_top
        };
        let slots = slots(&frame.view);
        let rest = layout(
            &slots,
            frame.prefs.icon_size,
            frame.prefs.position,
            output,
            reserved,
        );
        let mut l = crate::geometry::to_edge(if frame.prefs.magnification {
            envelope(rest, &slots, frame.prefs.max_icon_size, output, reserved)
        } else {
            rest
        });
        let side = if frame.prefs.position.horizontal() {
            output.0
        } else {
            output.1.saturating_sub(reserved as u32)
        };
        l = crate::geometry::along_the_side(l, side);
        if frame.prefs.auto_hide {
            // A dock that hides reserves nothing: windows keep the whole output.
            l.exclusive_zone = 0;
        }
        l
    }

    fn waiting_for_icons(&self) -> bool {
        !self.icons_presented
            && crate::icon_memory::global().is_some()
            && !self.frame.icons_ready
            && self.icon_start.elapsed() < crate::icon_memory::STARTUP_WAIT
    }
    /// Magnify around the pointer as things stand, and send the input region it covers.
    fn reshape(&mut self, w: &mut Surface) {
        let slots = slots(&self.frame.view);
        let shown = self
            .layout
            .magnify(&slots, self.pointer, self.presence.value.max(0.));
        let moved = shown.rects != self.shown.rects;
        if moved {
            self.moved_at = Instant::now();
        }
        self.shown = shown;
        if w.size() != self.layout.size {
            return;
        }
        if moved || self.published.is_none() {
            self.publish_targets();
        }
        let now = Instant::now();
        if moved
            && (self.presence.value == self.presence_target
                || now.saturating_duration_since(self.semantics_at) >= SEMANTICS_EVERY)
        {
            self.semantics_at = now;
            self.publish_semantics(w);
        }
        let input = if self.frame.hidden {
            vec![]
        } else if self.hide.out() {
            // Out of sight: only the strip along the screen edge calls it back.
            let m = crate::autohide::margin(&self.layout, self.hide.slide);
            vec![crate::autohide::band(&self.layout, m)]
        } else {
            // One band: what is drawn, the reach beside the resting glass that magnifies
            // first, and everything between them and the screen edge.
            vec![self.shown.input(&slots, self.layout.reach())]
        };
        if input != self.input {
            if let Err(e) = w.set_input_region(Some(&input)) {
                eprintln!("nidara-shell: the dock's input region: {e}");
            }
            self.input = input;
        }
        // The tooltip stays centred on its icon as magnification moves it: the strip
        // grows centred, so the icon under a still pointer shifts as it grows.
        // So does a popup opened before its icon was done growing.
        if moved {
            self.follow_tooltip(w);
            self.follow_popup(w);
        }
        w.redraw();
    }

    /// Magnification eases in under the pointer and out when it leaves, on the TS dock's
    /// spring (spring.rs); reduced motion keeps the enlargement as a state change.
    fn ease(&mut self, w: &mut Surface) {
        let now = Instant::now();
        let dt = now
            .saturating_duration_since(self.presence_at)
            .as_secs_f64();
        self.presence_at = now;
        if self.presence.value == self.presence_target {
            return;
        }
        if self.frame.prefs.reduce_motion {
            self.presence.snap(self.presence_target);
        } else {
            self.presence.advance(self.presence_target, dt);
        }
        self.reshape(w);
    }

    /// The latest frame wins; a closed channel ends the dock.
    fn drain(&mut self, w: &mut Surface) -> nk_wayland::Result<()> {
        let mut latest = None;
        loop {
            match self.frames.try_recv() {
                Ok(f) => latest = Some(f),
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    w.close();
                    return Ok(());
                }
            }
        }
        let Some(frame) = latest else { return Ok(()) };
        let generation = crate::i18n::generation();
        if self.locale_generation != generation {
            self.locale_generation = generation;
            self.close_popup(w);
            self.close_tooltip(w);
        }
        if let Some(size) = frame.output_sizes.get(&self.output_name) {
            self.output_size = *size;
        }
        let had_keyboard = self.focus.is_some();
        if frame.keyboard > self.keyboard_seen {
            self.keyboard_seen = frame.keyboard;
            self.focus_window = frame.focused;
            self.focus =
                crate::keys::first(&frame.view.items).map(|n| frame.view.items[n].key.clone());
            eprintln!(
                "nidara-shell: the dock on {} takes the keyboard",
                self.output_name
            );
        }
        // Where everything is drawn, before the new frame moves it.
        let before = self.positions();
        let order: Vec<String> = self
            .frame
            .view
            .items
            .iter()
            .map(|i| i.key.clone())
            .collect();
        let was = self.layout.size;
        let flew = self.frame.flying.clone();
        self.source = frame;
        self.present();
        if !self.frame.prefs.reduce_motion {
            let now = Instant::now();
            let landed = flew.difference(&self.frame.flying).map(|w| (*w, now));
            self.arrived.extend(landed);
        }
        let landing = self.landing.is_some();
        if landing {
            self.land(w, before.clone());
        }
        if let Some(r) = &self.reorder
            && !self.frame.view.items.iter().any(|i| i.key == r.key)
        {
            // The service dropped the item in the air (uninstalled, edited elsewhere).
            self.reorder = None;
            self.remove_label(w, None);
            if let Some(id) = self.float.take() {
                let _ = w.destroy_layer(id);
            }
        }
        self.attention
            .update(&self.frame.view.items, Instant::now());
        if self
            .frame
            .view
            .items
            .iter()
            .any(|i| i.signal.count.is_some())
        {
            // A count's figure is text: the menus' look carries the fonts.
            self.ensure_look("counts without figures");
        }
        if self.focus.is_some()
            && (self.frame.hidden
                || self.focused_slot().is_none()
                || self.frame.focused != self.focus_window)
        {
            eprintln!(
                "nidara-shell: the dock on {} lets the keyboard go",
                self.output_name
            );
            self.focus = None;
        }
        let now = Instant::now();
        self.hide
            .set_auto(self.frame.prefs.auto_hide, self.hide_delay(), now);
        match (had_keyboard, self.focus.is_some()) {
            (false, true) => self.hide.reveal(),
            (true, false) => self.hide.release(self.hide_delay(), now),
            _ => {}
        }
        self.layout = Self::lay(&self.frame, self.output_size);
        self.place(w)?;
        self.slide(w)?;
        self.reshape(w);
        // The service moved things (a pin from a menu, an unpin, a window): they glide to
        // their new slots instead of jumping there.
        // Before its first picture there is nothing to move: that picture is the dock at rest.
        if !landing
            && self.icons_presented
            && self.landing.is_none()
            && !self.frame.prefs.reduce_motion
            && !self
                .frame
                .view
                .items
                .iter()
                .map(|i| &i.key)
                .eq(order.iter())
        {
            self.glide(before, was);
        }
        self.follow_tooltip(w);
        self.follow_popup(w);
        self.capture(w);
        self.apply(w)
    }

    /// Each item slides from `before` (drawn on a surface `was` long) to its slot now.
    fn glide(&mut self, mut before: HashMap<String, (f64, f64)>, was: (u32, u32)) {
        let half = |n: u32, o: u32| (f64::from(n) - f64::from(o)) / 2.;
        let now = self.layout.size;
        let (dx, dy) = if self.layout.position.horizontal() {
            (half(now.0, was.0), 0.)
        } else {
            (0., half(now.1, was.1))
        };
        for p in before.values_mut() {
            *p = (p.0 + dx, p.1 + dy);
        }
        for (n, item) in self.frame.view.items.iter().enumerate() {
            let (Some(&(bx, by)), Some(&[x, y, _, _])) =
                (before.get(&item.key), self.shown.rects.get(n))
            else {
                continue;
            };
            let way = (bx - x, by - y);
            if way.0.abs() > 0.01 || way.1.abs() > 0.01 {
                Slide::set(&mut self.slides, &item.key, way);
            }
        }
        self.slide_glass(&before);
        self.slides_at = Instant::now();
    }

    /// The popup follows its item to wherever it is now, or closes with it (gone, hidden).
    fn follow_popup(&mut self, w: &mut Surface) {
        let Some(popup) = &self.popup else { return };
        let at = match popup.anchor() {
            Some(key) => self.frame.view.items.iter().position(|i| &i.key == key),
            None => None,
        };
        let gone = self.frame.hidden || self.frame.away;
        if gone || (popup.anchor().is_some() && at.is_none()) {
            self.close_popup(w);
            return;
        }
        // The chooser keeps only windows still there; under two, it has nothing to choose.
        if let (Some(Overlay::Chooser(c)), Some(n)) = (self.popup.as_mut(), at)
            && !c.retain(&self.frame.view.items[n].windows)
        {
            self.close_popup(w);
            return;
        }
        if let Some(n) = at {
            let (rect, side) = (self.anchor_rect(n), self.side());
            let popup = self.popup.as_mut().unwrap();
            if let Err(e) = popup.follow(&mut self.host, w, rect, side) {
                eprintln!("nidara-shell: the menu cannot follow its item ({e}); closing it");
                self.close_popup(w);
            }
        }
    }

    fn side(&self) -> PopupSide {
        match self.layout.position {
            Position::Bottom => PopupSide::AboveCentered,
            Position::Left => PopupSide::RightCentered,
            Position::Right => PopupSide::LeftCentered,
        }
    }

    /// Slot `n`'s place along the dock, from the screen edge to a gap beyond whichever
    /// reaches further out, the capsule or the icon as magnified now: a popup opens clear
    /// of the capsule at rest and keeps the same gap over a grown icon, as the TS dock's
    /// do from the icon itself. Across the whole surface instead, it kept the gap of the
    /// largest icon the surface has room for, however small the icon was.
    fn anchor_rect(&self, n: usize) -> [i32; 4] {
        let [x, y, w, h] = self.shown.rects[n];
        let [gx, gy, gw, _] = self.shown.glass;
        let (sw, sh) = (self.shown.size.0 as i32, self.shown.size.1 as i32);
        let g = POPUP_GAP;
        let along = centred_span;
        match self.layout.position {
            Position::Bottom => {
                let top = y.min(gy).floor() as i32 - g;
                let (ax, aw) = along(x, w);
                [ax, top, aw, sh - top]
            }
            Position::Left => {
                let right = (x + w).max(gx + gw).ceil() as i32 + g;
                let (ay, ah) = along(y, h);
                [0, ay, right, ah]
            }
            Position::Right => {
                let left = x.min(gx).floor() as i32 - g;
                let (ay, ah) = along(y, h);
                [left, ay, sw - left, ah]
            }
        }
    }

    /// The look, loaded once on the first thing that needs it; false when it cannot be.
    fn ensure_look(&mut self, why: &str) -> bool {
        if self.look.is_none() && !self.look_tried {
            self.look_tried = true;
            match zbus::blocking::Connection::session()
                .map_err(|e| e.to_string())
                .and_then(|bus| Look::load(&bus))
            {
                Ok(look) => self.look = Some(look),
                Err(e) => eprintln!("nidara-shell: {why}: {e}"),
            }
        }
        self.look.is_some()
    }

    /// The pointer moved: which item it rests on now (none over a separator, a hidden
    /// dock, or while a menu is open); a tooltip of another item goes.
    fn hover(&mut self, w: &mut Surface) {
        let key = (!self.frame.hidden && self.popup.is_none())
            .then(|| self.shown.hit(self.pointer.0, self.pointer.1))
            .flatten()
            .map(|n| &self.frame.view.items[n])
            .filter(|i| i.kind != Kind::Separator)
            .map(|i| i.key.clone());
        // The Kit's timing comes with the look; an item under the pointer is when it is needed.
        if key.is_some() && self.ensure_look("no tooltips") {
            let style = self.look.as_ref().unwrap().window.tokens.tooltip;
            self.hover.set_style(style);
        }
        if self.hover.over(key.as_deref(), Instant::now())
            && self
                .tooltip
                .as_ref()
                .is_some_and(|t| Some(&t.anchor) != key.as_ref())
        {
            self.close_tooltip(w);
        }
    }

    fn close_tooltip(&mut self, w: &mut Surface) {
        if let Some(t) = self.tooltip.take() {
            t.close(w);
            self.hover.hidden(Instant::now());
        }
    }

    /// The tooltip that is due, if none shows and no other popup is open.
    fn show_tooltip(&mut self, w: &mut Surface) {
        if self.tooltip.is_some() || self.popup.is_some() || self.frame.hidden || self.frame.away {
            return;
        }
        let Some(key) = self.hover.due(Instant::now()).map(str::to_string) else {
            return;
        };
        let Some(n) = self.frame.view.items.iter().position(|i| i.key == key) else {
            return;
        };
        if !self.ensure_look("no tooltips") {
            return;
        }
        let item = &self.frame.view.items[n];
        let look = self.look.as_mut().unwrap();
        let text = if item.kind == Kind::Trash {
            look.text_of(&crate::menu::Label::Key("dock.special.trash.name"))
        } else {
            item.label.clone()
        };
        if text.is_empty() {
            return;
        }
        let (rect, side) = (self.anchor_rect(n), self.side());
        let look = self.look.as_mut().unwrap();
        match crate::tooltip::Tooltip::open(w, look, &text, key, rect, side) {
            Ok(t) => {
                self.tooltip = Some(t);
                self.hover.shown();
            }
            Err(e) => {
                eprintln!("nidara-shell: no tooltip: {e}");
                self.hover.press();
            }
        }
    }

    /// The tooltip follows its item, or goes with it.
    fn follow_tooltip(&mut self, w: &mut Surface) {
        let Some(t) = &self.tooltip else { return };
        let at = self.frame.view.items.iter().position(|i| i.key == t.anchor);
        match at.filter(|_| !self.frame.hidden && !self.frame.away) {
            Some(n) => {
                let (rect, side) = (self.anchor_rect(n), self.side());
                if let Err(e) = self.tooltip.as_mut().unwrap().follow(w, rect, side) {
                    eprintln!("nidara-shell: the tooltip cannot follow its item ({e})");
                    self.close_tooltip(w);
                }
            }
            None => self.close_tooltip(w),
        }
    }

    fn sync_tooltip(&mut self, w: &mut Surface) {
        if let (Some(t), Some(look)) = (self.tooltip.as_mut(), self.look.as_ref())
            && let Err(e) = t.sync(w, look)
        {
            eprintln!("nidara-shell: the tooltip: {e}");
            self.close_tooltip(w);
        }
    }

    fn close_popup(&mut self, w: &mut Surface) {
        // One popup at a time: a menu or the chooser takes the tooltip's place.
        self.close_tooltip(w);
        if let Some(p) = self.popup.take() {
            // Sample before close clears the transport's popup focus. Modal
            // filtering can have hidden the parent's enter/motion/leave from us.
            let pointer = w.root_pointer_position();
            p.close(&mut self.host, w);
            self.popup_pointer(pointer);
            if pointer.is_some() && !self.frame.hidden {
                self.hover(w);
            }
            self.reshape(w);
            self.publish_semantics(w);
        }
    }

    fn popup_pointer(&mut self, pointer: Option<(f64, f64)>) {
        if let Some(pointer) = pointer.filter(|_| !self.frame.hidden) {
            self.pointer = pointer;
            self.hide.enter();
            let target = if self.layout.mag.is_some() { 1. } else { 0. };
            if target != self.presence_target {
                self.presence_target = target;
                self.presence_at = Instant::now();
            }
        } else {
            self.leave_pointer();
        }
    }

    /// Gone from the dock. Gone to the popup it opened, the strip stays grown as it was, so the
    /// popup points at the icon it came from; `popup_pointer` settles it when that closes.
    fn pointer_left(&mut self, now: Instant) {
        if self.popup.is_none() {
            self.leave_pointer();
        } else {
            self.forget_presses(now);
        }
    }

    /// Shared with an ordinary root leave, including a leave hidden by a menu grab.
    fn leave_pointer(&mut self) {
        let now = Instant::now();
        self.hide.leave(self.hide_delay(), now);
        self.presence_target = 0.;
        self.presence_at = now;
        self.forget_presses(now);
    }

    fn forget_presses(&mut self, now: Instant) {
        self.hover.over(None, now);
        self.pressed = None;
        self.middle = None;
        self.long = None;
        self.cycle.reset();
    }

    /// The menu of slot `n`, or the dock's own (None: the separator or empty space).
    fn open_menu(
        &mut self,
        w: &mut Surface,
        slot: Option<usize>,
        serial: Option<u32>,
        keyboard: bool,
    ) {
        self.close_popup(w);
        if self.look.is_none() {
            let look = zbus::blocking::Connection::session()
                .map_err(|e| e.to_string())
                .and_then(|bus| Look::load(&bus));
            match look {
                Ok(l) => self.look = Some(l),
                Err(e) => {
                    eprintln!("nidara-shell: no menus: {e}");
                    return;
                }
            }
        }
        let item = slot
            .map(|n| &self.frame.view.items[n])
            .filter(|i| i.kind != Kind::Separator);
        let rows = match item {
            Some(item) => {
                let app = match &item.kind {
                    Kind::App { id, .. } => self.frame.catalogue.get(id),
                    _ => None,
                };
                crate::menu::item_menu(
                    item,
                    &crate::menu::Context {
                        app,
                        titles: &self.frame.titles,
                        can_launch: self.frame.can_launch,
                        can_edit_layout: self.frame.can_edit_layout,
                        can_autostart: self.frame.can_autostart,
                        can_open_directory: self.frame.can_open_directory,
                        can_open_file: self.frame.can_open_file,
                        can_empty_trash: self.frame.trash.is_some_and(|t| !t.partial),
                        trash_full: self.frame.trash.is_some_and(|t| t.full),
                    },
                )
            }
            None => crate::menu::dock_menu(&self.frame.prefs, self.frame.can_settings),
        };
        if rows.is_empty() {
            return;
        }
        let rect = match (item, slot) {
            (Some(_), Some(n)) => self.anchor_rect(n),
            // The dock's own menu opens where it was asked for, along the dock.
            _ => {
                let (x, y) = (self.pointer.0 as i32, self.pointer.1 as i32);
                let (width, height) = (self.layout.size.0 as i32, self.layout.size.1 as i32);
                let [gx, gy, gw, _] = self.shown.glass;
                let g = POPUP_GAP;
                // From the screen edge to a gap beyond the capsule, as an item's.
                match self.layout.position {
                    Position::Bottom => {
                        let top = gy.floor() as i32 - g;
                        [x.clamp(0, width - 1), top, 1, height - top]
                    }
                    Position::Left => [0, y.clamp(0, height - 1), (gx + gw).ceil() as i32 + g, 1],
                    Position::Right => {
                        let left = gx.floor() as i32 - g;
                        [left, y.clamp(0, height - 1), width - left, 1]
                    }
                }
            }
        };
        let title = item.map_or_else(
            || crate::i18n::text("settings.dock.title"),
            |i| i.label.clone(),
        );
        let anchor = item.map(|i| i.key.clone());
        // The menu belongs to the item it opened over, the separator's (the dock's own menu)
        // included; from the empty dock it belongs to none.
        let owner = slot.map(|n| nk::Key(item_control(&self.frame.view.items[n].key)));
        let side = self.side();
        self.popups += 1;
        let look = self.look.as_mut().unwrap();
        look.refresh();
        let opened = Popup::open(
            w,
            look,
            crate::popup::Request {
                rows: &rows,
                title: &title,
                anchor,
                rect,
                side,
                serial,
                keyboard,
                ordinal: self.popups,
                pointer: true,
                align_end: false,
                room: None,
            },
        );
        match opened {
            Ok((p, menu)) => {
                let menu = nk::shell::Held::Menu(menu);
                match owner {
                    Some(key) => self.host.hold_for(w, menu, self.strip, key, keyboard),
                    None => self.host.hold(w, menu),
                }
                self.popup = Some(Overlay::Menu(Box::new(p)));
            }
            Err(e) => eprintln!("nidara-shell: the menu did not open: {e}"),
        }
    }

    /// The window chooser over slot `n`: its visible windows, each by its picture and title.
    fn open_chooser(
        &mut self,
        w: &mut Surface,
        slot: usize,
        windows: Vec<u64>,
        serial: Option<u32>,
        keyboard: bool,
    ) {
        self.close_popup(w);
        if self.look.is_none() {
            match zbus::blocking::Connection::session()
                .map_err(|e| e.to_string())
                .and_then(|bus| Look::load(&bus))
            {
                Ok(look) => self.look = Some(look),
                Err(e) => {
                    eprintln!("nidara-shell: no look for the chooser: {e}");
                    return;
                }
            }
        }
        let item = &self.frame.view.items[slot];
        let icon = match &item.kind {
            Kind::App { id, .. } => self.frame.icons.get(id).cloned(),
            _ => None,
        };
        let candidates = windows
            .into_iter()
            .map(|window| Candidate {
                window,
                title: self.frame.titles.get(&window).cloned().unwrap_or_default(),
            })
            .collect();
        let request = crate::chooser::Request {
            app: item.label.clone(),
            icon,
            candidates,
            anchor: item.key.clone(),
            rect: self.anchor_rect(slot),
            side: self.side(),
            serial,
            keyboard,
            first_id: {
                self.popups += 1;
                crate::popup::first_id(self.popups)
            },
        };
        let look = self.look.as_mut().unwrap();
        look.refresh();
        match Chooser::open(w, look, request) {
            Ok((c, popover)) => {
                let owner = nk::Key(item_control(&self.frame.view.items[slot].key));
                self.host.hold_for(
                    w,
                    nk::shell::Held::Popover(popover),
                    self.strip,
                    owner,
                    keyboard,
                );
                self.popup = Some(Overlay::Chooser(Box::new(c)));
            }
            Err(e) => eprintln!("nidara-shell: the chooser did not open: {e}"),
        }
    }

    fn popup_event(
        &mut self,
        w: &mut Surface,
        outcome: Result<Outcome, String>,
    ) -> nk_wayland::Result<()> {
        match outcome {
            Ok(Outcome::None) => {}
            Ok(Outcome::Closed) => self.close_popup(w),
            Ok(Outcome::Chosen(command, serial)) => {
                self.close_popup(w);
                self.choose(command, serial, w)?;
            }
            Err(e) => {
                eprintln!("nidara-shell: the menu failed: {e}");
                self.close_popup(w);
            }
        }
        Ok(())
    }

    /// A chosen row goes to the hub; what starts something gets a token from the input
    /// that chose it, and ends the dock's keyboard focus first, as a click does.
    fn choose(
        &mut self,
        command: Command,
        serial: Option<u32>,
        w: &mut Surface,
    ) -> nk_wayland::Result<()> {
        let starts = matches!(
            command,
            Command::Launch { .. }
                | Command::OpenWith { .. }
                | Command::OpenFolder(_)
                | Command::OpenFile(_)
                | Command::OpenTrash
                | Command::DockSettings
                | Command::AppSettings(_)
                | Command::Desktops
                | Command::MoveTo { .. }
        );
        if starts || matches!(command, Command::Window { .. } | Command::CloseAll(_)) {
            self.leave_keyboard(w)?;
        }
        let request = Request::Menu {
            command: command.clone(),
            token: None,
        };
        if starts && let Some(serial) = serial {
            let target = match &command {
                Command::Launch { id, .. } | Command::OpenWith { id, .. } => {
                    Some(id.trim_end_matches(".desktop").to_string())
                }
                _ => None,
            };
            match w.request_activation_token(serial, target.as_deref()) {
                Ok(t) => {
                    self.pending.insert(t, request);
                    return Ok(());
                }
                Err(e) => {
                    eprintln!("nidara-shell: no activation token ({e:?}); opening without one")
                }
            }
        }
        let _ = self.hub.send(request);
        Ok(())
    }

    /// Pictures for the minimized slots shown; each answer is one `Event::Capture`. Hyalo
    /// lists a window under its id in hex, and a minimized window still has its last frame.
    fn capture(&mut self, w: &mut Surface) {
        let shown: Vec<u64> = self
            .frame
            .view
            .items
            .iter()
            .filter_map(|i| match i.kind {
                Kind::Minimized { window, .. } => Some(window),
                _ => None,
            })
            .collect();
        for window in self.thumbs.sync(&shown, self.frame.hidden) {
            match w.capture_window(&format!("{window:x}"), (THUMB_SIDE, THUMB_SIDE)) {
                Ok(id) => self.thumbs.started(id, window),
                Err(nk_wayland::CaptureFailure::NotFound) => {
                    if self.thumbs.unlisted(window, Instant::now()) {
                        eprintln!("nidara-shell: window {window:x} was never listed: no picture");
                    }
                }
                Err(e) => {
                    eprintln!("nidara-shell: no picture of window {window:x}: {e:?}");
                    self.thumbs.refused(window);
                }
            }
        }
    }

    fn focused_slot(&self) -> Option<usize> {
        let key = self.focus.as_ref()?;
        self.frame.view.items.iter().position(|i| &i.key == key)
    }

    fn leave_keyboard(&mut self, w: &mut Surface) -> nk_wayland::Result<()> {
        if self.focus.take().is_some() {
            eprintln!(
                "nidara-shell: the dock on {} lets the keyboard go",
                self.output_name
            );
            self.place(w)?;
            self.hide.release(self.hide_delay(), Instant::now());
            w.redraw();
            self.publish_semantics(w);
        }
        Ok(())
    }

    fn key(&mut self, key: nk_wayland::Key, w: &mut Surface) -> nk_wayland::Result<()> {
        let nav = crate::keys::nav(key.sym, key.shift, self.layout.position);
        if self.drag.is_some() {
            if nav == Some(crate::keys::Nav::Leave) {
                self.cancel_drag();
            }
            return Ok(());
        }
        if self.reorder.is_some() {
            if nav == Some(crate::keys::Nav::Leave) {
                self.drop_pin(w, false);
            }
            return Ok(());
        }
        let Some(slot) = self.focused_slot() else {
            return Ok(());
        };
        let Some(nav) = nav else {
            return Ok(());
        };
        let on_separator = self.frame.view.items[slot].kind == Kind::Separator;
        match nav {
            crate::keys::Nav::Leave => self.leave_keyboard(w)?,
            // The size adjuster: away from the edge grows the icons, toward it shrinks
            // them, from the committed size (repeats included: it is a stepper).
            crate::keys::Nav::Outward | crate::keys::Nav::Inward if on_separator => {
                let up = nav == crate::keys::Nav::Outward;
                self.ask_icon_size(crate::resize::step(self.frame.prefs.icon_size, up));
            }
            crate::keys::Nav::Inward => {}
            // A repeat has no serial: only a real press opens it, with its grab.
            crate::keys::Nav::Menu | crate::keys::Nav::Outward => {
                if let Some(serial) = key.serial {
                    self.open_menu(w, Some(slot), Some(serial), true);
                }
            }
            crate::keys::Nav::Act => {
                // A repeat has no serial, so no token: only a real press acts. The focused
                // control answers it, so a disabled item does nothing.
                if let Some(serial) = key.serial {
                    self.sync_focus();
                    let view = self.host.view_mut(self.strip);
                    if view.key(nk::shell::KeyInput::Activate).is_some() {
                        self.click(slot, Some(serial), w);
                    }
                    self.leave_keyboard(w)?;
                }
            }
            nav => {
                if let Some(to) = crate::keys::moved(&self.frame.view.items, slot, nav) {
                    self.focus = Some(self.frame.view.items[to].key.clone());
                    w.redraw();
                    self.publish_semantics(w);
                }
            }
        }
        Ok(())
    }

    /// Input region, targets and a repaint for the current layout, once the surface has
    /// the size the layout asked for (a new size arrives with the configure).
    fn apply(&mut self, w: &mut Surface) -> nk_wayland::Result<()> {
        if w.size() != self.layout.size {
            return Ok(());
        }
        self.input = vec![[-1, -1, -1, -1]];
        self.reshape(w);
        self.publish_targets();
        w.redraw();
        // The strip is laid out with it: loaded only by the first paint, a reader was told of
        // an empty dock until something moved.
        if !self.frame.hidden {
            self.ensure_look("the dock's strip");
        }
        self.publish_semantics(w);
        Ok(())
    }

    /// The reader's tree (DOCK.md §7): a window named Dock holding the strip's items, the
    /// kit's controls, in the order drawn, published through the host.
    fn publish_semantics(&mut self, w: &Surface) {
        if !self.reader_woken {
            self.host.wake_on_reader(self.waker.clone());
            self.reader_woken = true;
        }
        // Between frames the strip is laid out again, so the tree is the dock as it is now;
        // not while the surface waits for a new size, whose frames show the strip as it was.
        if self.look.is_some() && w.size() == self.layout.size {
            self.lay_strip(self.strip_scale, Instant::now());
        }
        self.sync_focus();
        let mut root = nk_a11y::Node::new(
            DOCK_NODE,
            nk_a11y::Role::Window,
            crate::i18n::text("settings.dock.title"),
        );
        root.states.active = self.focus.is_some();
        root.bounds = nk_a11y::Bounds {
            x: 0.,
            y: 0.,
            width: f64::from(self.layout.size.0),
            height: f64::from(self.layout.size.1),
        };
        let mut tree = self
            .host
            .view_mut(self.strip)
            .semantics(root, DOCK_NODE + 1);
        let hidden = self.frame.hidden;
        for node in tree.nodes.values_mut() {
            node.states.hidden = hidden;
        }
        // An open popup's rows are heard under the item it belongs to: the dock's own items
        // keep their place but lose the focus and their actions while it is open (#971).
        if self.popup.is_some() && self.host.held().is_some() {
            for node in tree.nodes.values_mut() {
                node.actions.clear();
                node.states.focused = false;
            }
            self.host.place_held(&mut tree, w);
        }
        // A request stays good while the tree keeps its shape (a popup opened or closed,
        // items came or went renews it), not on every repaint, so an action a reader took is
        // not lost to a frame drawn after.
        self.host.publish(tree, nk::shell::ReaderRevision::Shape);
    }

    /// The kit holds the dock's roving focus: its item's control is the focused one.
    fn sync_focus(&mut self) {
        let state = self.host.view_mut(self.strip).state_mut();
        match &self.focus {
            Some(key) => {
                let control = nk::Key(item_control(key));
                if state.focus() != Some(&control) {
                    state.request(&control, false);
                }
            }
            None => {
                if state.focus().is_some() {
                    self.host.view_mut(self.strip).blur();
                }
            }
        }
    }

    /// Requests made against an older tree are dropped: the item may be another by now.
    fn a11y(&mut self, w: &mut Surface) -> nk_wayland::Result<()> {
        if self.host.reader_retry_due() {
            // The link was lost and its wait is over: the tree goes out again.
            self.publish_semantics(w);
        }
        for request in self.host.reader_requests() {
            if let nk_a11y::Request::SetValue(id, value) = request {
                // A reader sets the size adjuster: clamped, sent like a key's step.
                let separator = self
                    .item_of(id)
                    .is_some_and(|slot| self.frame.view.items[slot].kind == Kind::Separator);
                if separator && value.is_finite() {
                    self.ask_icon_size(crate::resize::clamp(value));
                }
                continue;
            }
            let (nk_a11y::Request::Activate(id) | nk_a11y::Request::Focus(id)) = request else {
                continue;
            };
            let activate = matches!(request, nk_a11y::Request::Activate(_));
            if let Some(popup) = self.popup.as_mut().filter(|p| p.owns(&self.host, id)) {
                let outcome = popup.request(&mut self.host, id, activate);
                self.popup_event(w, outcome)?;
                self.sync_popup(w);
                continue;
            }
            let Some(slot) = self.item_of(id) else {
                continue;
            };
            let answer = self.host.view_mut(self.strip).request(id, activate);
            if activate {
                // No input event behind it, so no activation token.
                if matches!(answer, Some(Some(_))) {
                    self.click(slot, None, w);
                }
            } else if self.focus.is_some() {
                self.focus = Some(self.frame.view.items[slot].key.clone());
                w.redraw();
                self.publish_semantics(w);
            }
        }
        Ok(())
    }

    /// The item a reader's id names: its control in the strip.
    fn item_of(&self, id: nk_a11y::NodeId) -> Option<usize> {
        let key = self.host.view(self.strip).key_of(id)?;
        let item = key.0.strip_suffix(ITEM_CONTROL)?;
        self.frame.view.items.iter().position(|i| i.key == item)
    }

    fn sync_popup(&mut self, w: &mut Surface) {
        let (Some(popup), Some(look)) = (self.popup.as_mut(), self.look.as_mut()) else {
            return;
        };
        match popup.sync(&mut self.host, w, look) {
            Ok(true) => self.publish_semantics(w),
            Ok(false) => {}
            Err(e) => {
                eprintln!("nidara-shell: the menu cannot be drawn: {e}");
                self.close_popup(w);
            }
        }
    }

    /// Where each minimized window this dock owns goes: its slot as drawn now, magnified
    /// or not, in surface coordinates. Its slot at rest was wrong under the pointer: a
    /// window minimized by a click on its app's icon flew to whichever icon magnification
    /// had pushed over that place (the last pin, often). Sent again whenever the strip moves
    /// (`reshape`), and Hyalo moves a window on its way along with it.
    fn publish_targets(&mut self) {
        let mut targets = BTreeMap::new();
        for (n, item) in self.frame.view.items.iter().enumerate() {
            if let (Kind::Minimized { window, .. }, Some(r)) = (&item.kind, self.shown.rects.get(n))
                && self.frame.targets.contains(window)
            {
                targets.insert(*window, *r);
            }
        }
        // Hyalo keeps a window that has landed drawn on its place until its picture is there.
        let pictured: BTreeSet<u64> = targets
            .keys()
            .copied()
            .filter(|w| self.frame.hidden || self.pictured.contains(w))
            .collect();
        let all = (targets, pictured);
        if self.published.as_ref() != Some(&all) {
            self.published = Some(all.clone());
            let (targets, pictured) = all;
            let _ = self.hub.send(Request::Targets {
                output: self.output_name.clone(),
                targets,
                pictured,
            });
        }
    }

    /// Its slot is still empty: Hyalo draws the window on its way there, or its picture is to come.
    fn awaited(&self, window: u64) -> bool {
        self.frame.flying.contains(&window) || self.thumbs.expected(window)
    }

    fn click(&mut self, slot: usize, serial: Option<u32>, w: &mut Surface) {
        let item = &self.frame.view.items[slot];
        let Some(action) = primary(item, self.frame.focused, self.frame.can_launch) else {
            return;
        };
        let epoch = self.frame.hyalo_epoch;
        let request = match action {
            Action::Focus(id) => Request::Window {
                verb: "focus-window",
                id,
                epoch,
            },
            Action::Minimize(id) => Request::Window {
                verb: "minimize",
                id,
                epoch,
            },
            // Restored AND focused: Hyalo's `unminimize` alone leaves the focus where it was.
            Action::Restore(id) => Request::Window {
                verb: "focus-window",
                id,
                epoch,
            },
            Action::Launch { id, generation } => Request::Launch {
                id,
                generation,
                token: None,
            },
            Action::Choose(windows) => {
                let keyboard = self.focus.is_some();
                self.open_chooser(w, slot, windows, serial, keyboard);
                return;
            }
            Action::OpenFolder(uri) => Request::OpenFolder { uri, token: None },
            Action::OpenFile(uri) => Request::OpenFile { uri, token: None },
            Action::OpenTrash => Request::OpenTrash { token: None },
            Action::Unavailable => {
                eprintln!("nidara-shell: {} cannot be opened now", item.label);
                return;
            }
        };
        // What starts something gets a token from this very click; focus and minimize do not.
        if matches!(
            request,
            Request::Launch { .. }
                | Request::OpenFolder { .. }
                | Request::OpenFile { .. }
                | Request::OpenTrash { .. }
        ) {
            let target = match &item.kind {
                Kind::App { id, .. } => Some(id.trim_end_matches(".desktop").to_string()),
                _ => None,
            };
            if let Some(serial) = serial {
                match w.request_activation_token(serial, target.as_deref()) {
                    Ok(t) => {
                        self.pending.insert(t, request);
                        return;
                    }
                    Err(e) => {
                        eprintln!("nidara-shell: no activation token ({e:?}); opening without one")
                    }
                }
            }
        }
        let _ = self.hub.send(request);
    }

    /// Middle-click: a new window where the app has one (the menu's own row), else what a
    /// primary click does.
    fn middle_click(
        &mut self,
        slot: usize,
        serial: u32,
        w: &mut Surface,
    ) -> nk_wayland::Result<()> {
        let item = &self.frame.view.items[slot];
        if let Kind::App {
            id,
            generation,
            launchable: true,
            ..
        } = &item.kind
            && self.frame.can_launch
            && self.frame.catalogue.get(id).is_some_and(|a| a.new_window)
        {
            let command = Command::Launch {
                id: id.clone(),
                generation: *generation,
                mode: crate::menu::Launch::NewWindow,
            };
            return self.choose(command, Some(serial), w);
        }
        self.click(slot, Some(serial), w);
        Ok(())
    }

    /// The wheel over an app focuses its windows one by one; elsewhere it does nothing.
    fn wheel(&mut self, delta: f64) {
        let Some(slot) = self.shown.hit(self.pointer.0, self.pointer.1) else {
            self.cycle.reset();
            return;
        };
        let item = &self.frame.view.items[slot];
        if let Some(id) = self
            .cycle
            .scroll(item, self.frame.focused, delta, Instant::now())
        {
            let _ = self.hub.send(Request::Window {
                verb: "focus-window",
                id,
                epoch: self.frame.hyalo_epoch,
            });
        }
    }

    fn with_token(request: Request, token: Option<String>) -> Request {
        match request {
            Request::Launch { id, generation, .. } => Request::Launch {
                id,
                generation,
                token,
            },
            Request::OpenFolder { uri, .. } => Request::OpenFolder { uri, token },
            Request::OpenFile { uri, .. } => Request::OpenFile { uri, token },
            Request::OpenTrash { .. } => Request::OpenTrash { token },
            Request::Menu { command, .. } => Request::Menu { command, token },
            other => other,
        }
    }

    /// Where attention has lifted a slot now, away from the screen edge.
    fn lift(&self, item: &Item, now: Instant) -> (f64, f64) {
        let share = self
            .attention
            .lift(&item.key, now, self.frame.prefs.reduce_motion);
        let d = share * LIFT * PAD * self.layout.scale;
        match self.layout.position {
            Position::Bottom => (0., -d),
            Position::Left => (d, 0.),
            Position::Right => (-d, 0.),
        }
    }

    /// An app's art for an icon `side` logical pixels across: the resting art (fetched at
    /// the icon size) while the icon is no bigger, the magnified art once it grows past it.
    fn art(&self, id: &str, side: f64) -> Option<&Arc<Raster>> {
        let base = self.frame.icons.get(id);
        match self.frame.large_icons.get(id) {
            Some(large) if base.is_none() || side > f64::from(self.frame.prefs.icon_size) + 0.5 => {
                Some(large)
            }
            _ => base,
        }
    }

    /// Slot `n` where it is drawn: lifted by attention.
    /// The frame drawn: the hub's, with a dropped order held over it while the service
    /// catches up, and the pin in the air moved to where it would land (reorder.rs).
    fn present(&mut self) {
        let mut view = None;
        if let Some((order, at)) = &self.held {
            view = (at.elapsed() < crate::reorder::HOLD)
                .then(|| crate::reorder::hold(&self.source.view, order))
                .flatten();
            if view.is_none() {
                self.held = None;
            }
        }
        if let Some((key, at)) = &self.gone
            && (at.elapsed() >= crate::reorder::HOLD
                || !self
                    .source
                    .view
                    .items
                    .iter()
                    .any(|i| i.key == *key && crate::reorder::is_pin(&i.kind)))
        {
            self.gone = None;
        }
        if self.gone.is_none() {
            self.unpin_preview = None;
        }
        if let Some(r) = &self.unpin_preview {
            view = Some(r.preview(view.as_ref().unwrap_or(&self.source.view)));
        }
        if let Some(r) = &self.reorder {
            view = Some(r.preview(view.as_ref().unwrap_or(&self.source.view)));
        }
        if let Some((target, pins, at)) = &self.dropped
            && (at.elapsed() >= crate::reorder::HOLD
                || crate::drops::landed(&self.source.view, target, *pins))
        {
            self.dropped = None;
        }
        let open = self
            .dropping
            .as_ref()
            .or(self.dropped.as_ref().map(|(t, _, _)| t));
        match open {
            Some(crate::drops::Target::Pin(to)) => {
                view = Some(crate::drops::preview(
                    view.as_ref().unwrap_or(&self.source.view),
                    *to,
                ));
            }
            Some(crate::drops::Target::PinApp(to)) => {
                view = Some(crate::drops::preview_app(
                    view.as_ref().unwrap_or(&self.source.view),
                    *to,
                ));
            }
            _ => {}
        }
        if let Some((key, _)) = &self.gone {
            // Its slot closes at once: the pin is in the air (Landing) or a puff (Poof).
            let mut v = view.unwrap_or_else(|| self.source.view.clone());
            if let Some(n) = v
                .items
                .iter()
                .position(|i| i.key == *key && crate::reorder::is_pin(&i.kind))
            {
                v.items.remove(n);
            }
            view = Some(v);
        }
        let mut composed = view.unwrap_or_else(|| self.source.view.clone());
        composed.normalize_sections();
        let view = (composed != self.source.view).then_some(composed);
        let before = std::mem::replace(
            &mut self.frame,
            match view {
                Some(view) => Arc::new(Frame {
                    view,
                    ..(*self.source).clone()
                }),
                None => self.source.clone(),
            },
        );
        // A press belongs to the item it landed on, not to the place that item had.
        let follow = |slot| place_after(slot, &before.view, &self.frame.view);
        self.pressed = self.pressed.and_then(follow);
        self.middle = self.middle.and_then(follow);
        self.long = (self.long).and_then(|(slot, at, since)| Some((follow(slot)?, at, since)));
    }

    /// Files dragged over the strip: it shows itself and magnifies as for the pointer, and
    /// the drop's target follows (drops.rs). The compositor is told whether a drop here
    /// would be taken whenever that changes.
    fn drop_over(
        &mut self,
        w: &mut Surface,
        at: (f64, f64),
        first: bool,
    ) -> nk_wayland::Result<()> {
        self.pointer = at;
        if !self.frame.hidden {
            self.hide.enter();
            self.slide(w)?;
        }
        if self.layout.mag.is_some() {
            if self.presence_target != 1. {
                self.presence_target = 1.;
                self.presence_at = Instant::now();
            }
            self.ease(w);
            self.reshape(w);
        }
        let horizontal = self.layout.position.horizontal();
        let along = if horizontal { at.0 } else { at.1 };
        let catalogue = &self.frame.catalogue;
        let mut target = match self.drop_offer {
            crate::drops::Offer::Files => crate::drops::target(
                &self.frame.view,
                &self.shown.hits,
                horizontal,
                along,
                if self.drop_types.is_some() {
                    &self.drop_uris
                } else {
                    &[]
                },
                |id| {
                    self.frame.can_launch
                        && catalogue.get(id).is_some_and(|a| {
                            self.drop_types
                                .as_ref()
                                .is_some_and(|types| crate::apps::accepts_drop(a, types))
                        })
                },
            ),
            crate::drops::Offer::App => {
                crate::drops::app_target(&self.frame.view, &self.shown.hits, horizontal, along)
            }
        };
        if matches!(
            target,
            crate::drops::Target::Pin(_) | crate::drops::Target::PinApp(_)
        ) && !self.frame.can_edit_layout
        {
            target = crate::drops::Target::None;
        }
        if self.frame.hidden {
            target = crate::drops::Target::None;
        }
        let was = self.dropping.replace(target.clone());
        if first || was.as_ref() != Some(&target) {
            let takes = target != crate::drops::Target::None;
            w.accept_drop_with_feedback(takes.then_some(self.drop_offer.mime()), target.feedback());
            self.reslot(w, None);
        }
        Ok(())
    }

    /// The drop: pinned where the slot opened, or opened by the app under it. What it
    /// asks of Applications1 is checked there again (a folder that is not one, an app that
    /// does not open these files is refused).
    fn drop_in(&mut self, w: &mut Surface, data: &[u8], serial: u32) -> nk_wayland::Result<()> {
        let Some(target) = self.dropping.take() else {
            return Ok(());
        };
        self.drop_probe = None;
        let offered = std::mem::take(&mut self.drop_uris);
        let types = self.drop_types.take().unwrap_or_default();
        if let crate::drops::Target::PinApp(to) = target {
            // Named by the data, checked against our own catalogue: an app it does not
            // have is not pinned, whoever offered it.
            match nidara_shell_ipc::drag::decode(data)
                .filter(|a| self.frame.catalogue.get(&a.id).is_some())
            {
                Some(app) => {
                    eprintln!("nidara-shell: {} pinned from Apps", app.id);
                    self.hold_drop(&target);
                    let _ = self.hub.send(Request::Menu {
                        command: Command::PinAt {
                            id: app.id,
                            before: crate::drops::before_app(&self.source.view, to),
                        },
                        token: None,
                    });
                }
                None => eprintln!("nidara-shell: an app drop named no app of the catalogue"),
            }
            self.presence_target = 0.;
            self.presence_at = Instant::now();
            self.reslot(w, None);
            return Ok(());
        }
        let uris = crate::drops::uris(data);
        if uris != offered || types.len() != uris.len() {
            self.reslot(w, None);
            return Ok(());
        }
        let command = |c| Request::Menu {
            command: c,
            token: None,
        };
        match target {
            crate::drops::Target::Pin(to) if !uris.is_empty() => {
                let places: Vec<(String, bool)> = uris
                    .into_iter()
                    .zip(types)
                    .map(|(uri, kind)| (uri, kind == "inode/directory"))
                    .collect();
                eprintln!("nidara-shell: {} dropped places pinned", places.len());
                self.hold_drop(&target);
                let _ = self.hub.send(command(Command::PinPlaces {
                    places,
                    before: crate::drops::before(&self.source.view, to),
                }));
            }
            // With a token from the drop, as a click's: the app comes to the front.
            crate::drops::Target::Open { id, generation } if !uris.is_empty() => {
                eprintln!("nidara-shell: {} files dropped on {id}", uris.len());
                self.choose(
                    Command::OpenWith {
                        id,
                        generation,
                        uris,
                    },
                    Some(serial),
                    w,
                )?;
            }
            _ => {}
        }
        self.presence_target = 0.;
        self.presence_at = Instant::now();
        self.reslot(w, None);
        Ok(())
    }

    /// Keeps a pinning drop's slot open until the service's view has the pin.
    fn hold_drop(&mut self, target: &crate::drops::Target) {
        if let Some(pins) = crate::drops::pins(&self.source.view, target) {
            self.dropped = Some((target.clone(), pins, Instant::now()));
        }
    }

    /// Not drawn on the strip: in the air, or dropped off it.
    fn away(&self, key: &str) -> bool {
        self.reorder.as_ref().is_some_and(|r| r.key == key)
            || self.gone.as_ref().is_some_and(|(k, _)| k == key)
            || key == crate::drops::KEY
    }

    /// Where each item is drawn now, its slide included.
    fn positions(&self) -> HashMap<String, (f64, f64)> {
        self.frame
            .view
            .items
            .iter()
            .enumerate()
            .filter_map(|(n, i)| {
                let [x, y, _, _] = *self.shown.rects.get(n)?;
                let (sx, sy) = self.slides.get(&i.key).map_or((0., 0.), Slide::offset);
                Some((i.key.clone(), (x + sx, y + sy)))
            })
            .chain({
                let [x, y, w, h] = self.glass();
                [
                    (GLASS[0].to_string(), (x, y)),
                    (GLASS[1].to_string(), (x + w, y + h)),
                ]
            })
            .collect()
    }

    /// The glass as drawn now: each end on its way to where it goes, with the icons.
    fn glass(&self) -> [f64; 4] {
        let [x, y, w, h] = self.shown.glass;
        let [(ax, ay), (bx, by)] =
            GLASS.map(|k| self.slides.get(k).map_or((0., 0.), Slide::offset));
        [x + ax, y + ay, w + bx - ax, h + by - ay]
    }

    /// The glass goes from its ends in `before` to where it is now, only along the dock.
    fn slide_glass(&mut self, before: &HashMap<String, (f64, f64)>) {
        let [x, y, w, h] = self.shown.glass;
        for (key, (nx, ny)) in GLASS.into_iter().zip([(x, y), (x + w, y + h)]) {
            let Some(&(bx, by)) = before.get(key) else {
                continue;
            };
            let way = if self.layout.position.horizontal() {
                (bx - nx, 0.)
            } else {
                (0., by - ny)
            };
            if way.0.abs() > 0.01 || way.1.abs() > 0.01 {
                Slide::set(&mut self.slides, key, way);
            } else {
                self.slides.remove(key);
            }
        }
    }

    /// Present the frame again, each item sliding from where it was drawn to its slot
    /// rather than jumping there. `from` names one that was drawn elsewhere (the pin
    /// coming down from the air).
    fn reslot(&mut self, w: &mut Surface, from: Option<(&str, (f64, f64))>) {
        let before = self.positions();
        self.reslot_from(w, before, from);
    }

    /// `reslot`, from positions taken before the frame changed under them.
    fn reslot_from(
        &mut self,
        w: &mut Surface,
        mut before: HashMap<String, (f64, f64)>,
        from: Option<(&str, (f64, f64))>,
    ) {
        if let Some((key, at)) = from {
            before.insert(key.to_string(), at);
        }
        let was = self.layout.size;
        // Laid out again for the new order, always: a slot more or fewer changes the strip's
        // length, and a separator that changes place changes which slot is a 1 px line (with
        // the old layout, the pin beside it was drawn in the separator's slot, shrunk to a
        // dot). What was drawn keeps its place on the screen.
        let (dx, dy) = self.relayout(w, was);
        for p in before.values_mut() {
            (p.0, p.1) = (p.0 + dx, p.1 + dy);
        }
        self.reshape(w);
        for (n, item) in self.frame.view.items.iter().enumerate() {
            let (Some(&(bx, by)), Some(&[x, y, _, _])) =
                (before.get(&item.key), self.shown.rects.get(n))
            else {
                continue;
            };
            let way = (bx - x, by - y);
            if way.0.abs() > 0.01 || way.1.abs() > 0.01 {
                Slide::set(&mut self.slides, &item.key, way);
            } else {
                self.slides.remove(&item.key);
            }
        }
        self.slide_glass(&before);
        self.slides_at = Instant::now();
        w.redraw();
    }

    /// The strip laid out again for the frame's slots; returns how far the surface's
    /// origin moved, as a shift of everything in it, and moves the layers in the air
    /// with it so they stay where they are on the screen.
    fn relayout(&mut self, w: &mut Surface, was: (u32, u32)) -> (f64, f64) {
        let shift = self.present_layout(was);
        if let Err(e) = self.place(w) {
            eprintln!("nidara-shell: placing the dock: {e}");
        }
        if let Some(l) = self.landing.as_mut() {
            l.at = (l.at.0 + shift.0, l.at.1 + shift.1);
            let _ = w.set_position(l.layer, l.at.0, l.at.1);
        }
        if let Some(p) = self.poof.as_mut() {
            p.at = (p.at.0 + shift.0, p.at.1 + shift.1);
            let _ = w.set_position(p.layer, p.at.0, p.at.1);
        }
        shift
    }

    /// Present and lay out one snapshot together, before magnifying or drawing it.
    /// Expiring a local drag hold can add or remove a slot without a service update.
    fn present_layout(&mut self, was: (u32, u32)) -> (f64, f64) {
        self.present();
        self.layout = Self::lay(&self.frame, self.output_size);
        let now = self.layout.size;
        let half = |n: u32, o: u32| (f64::from(n) - f64::from(o)) / 2.;
        if self.layout.position.horizontal() {
            (half(now.0, was.0), 0.)
        } else {
            (0., half(now.1, was.1))
        }
    }

    /// The slides, a frame further on: each eases to its slot on the magnification's
    /// spring, which starts slowly. The exponential before it (a 60 ms time constant)
    /// started at full speed and read as a jump.
    fn ease_slides(&mut self, now: Instant) {
        let dt = now.saturating_duration_since(self.slides_at).as_secs_f64();
        self.slides_at = now;
        self.slides.retain(|_, s| {
            let x = s.x.advance(0., dt);
            let y = s.y.advance(0., dt);
            x || y
        });
    }

    /// The pin at `slot` is picked up: it leaves the strip for a layer of its own that
    /// follows the pointer, and its slot stays open where it would land.
    fn pick_up(&mut self, w: &mut Surface, slot: usize) {
        if self.popup.is_some() || self.frame.hidden || slot >= self.frame.view.items.len() {
            return;
        }
        let item = self.frame.view.items[slot].clone();
        let Some([x, y, size, _]) = self.placed(slot, &item, Instant::now()) else {
            return;
        };
        let grab = (self.pointer.0 - x, self.pointer.1 - y);
        let Some(r) = crate::reorder::Reorder::new(&self.frame.view, slot, grab, size) else {
            return;
        };
        self.pressed = None;
        self.hover.press();
        self.close_tooltip(w);
        let side = size.ceil().max(1.) as u32;
        let id = match w.create_layer((side, side)) {
            Ok(id) => id,
            Err(error) => {
                nk::diagnostics::warning(format!("start dock reorder: {error}"));
                return;
            }
        };
        // A pinned folder or file's art is fetched by its layout key, as on the strip:
        // without it the pin in the air was an empty, see-through tile.
        let art = match &item.kind {
            Kind::App { id, .. } => self.art(id, size).cloned(),
            Kind::Folder { .. } | Kind::File { .. } => self.art(&item.key, size).cloned(),
            _ => None,
        };
        let faint = if self.frame.dark {
            rgba(255, 255, 255, 64)
        } else {
            rgba(0, 0, 0, 56)
        };
        // The picture must leave input on the strip. Only open a slot once
        // the non-interactive picture has a buffer ready to commit.
        let prepared = w.set_layer_input_region(id, Some(&[])).and_then(|()| {
            let painted = w.paint_layer(id, |f| {
                let mut c = Canvas::new(f.pixel_width, f.pixel_height, f.scale);
                let r = Rect {
                    x: 0.,
                    y: 0.,
                    width: size as f32,
                    height: size as f32,
                };
                match &art {
                    Some(art) => c.image(art, r, ImageFit::Contain),
                    None => c.rounded_rect(r, size * 0.22, faint),
                }
                Ok(c.finish())
            })?;
            painted
                .then_some(())
                .ok_or_else(|| "no buffer for the dragged icon".into())
        });
        if let Err(error) = prepared {
            let _ = w.destroy_layer(id);
            nk::diagnostics::warning(format!("start dock reorder: {error}"));
            return;
        }
        self.float = Some(id);
        self.reorder = Some(r);
        self.reslot(w, None);
        self.move_float(w);
    }

    /// The pin in the air follows the pointer; half there once a drop would unpin it.
    fn move_float(&mut self, w: &mut Surface) {
        let (Some(id), Some(r)) = (self.float, &self.reorder) else {
            return;
        };
        let at = (self.pointer.0 - r.grab.0, self.pointer.1 - r.grab.1);
        let (out, trash, size) = (r.unpins() && !r.trash, r.trash, r.size);
        if let Err(error) = w.set_position(id, at.0, at.1) {
            nk::diagnostics::warning(format!("move dock reorder icon: {error}"));
            self.float = None;
            let _ = w.destroy_layer(id);
            self.reorder = None;
            self.remove_label(w, None);
            self.reslot(w, None);
            return;
        }
        let label = if trash {
            self.frame
                .view
                .items
                .iter()
                .position(|i| i.kind == Kind::Trash)
                .map(|n| (self.anchor_rect(n), "dock.drag.remove-from-dock"))
        } else if out {
            Some((self.over_icon(at, size), "dock.drag.remove"))
        } else {
            None
        };
        self.remove_label(w, label);
        w.redraw();
    }

    /// The rect a label over the icon in the air is anchored to: the icon, and the gap
    /// on its far side from the screen edge.
    fn over_icon(&self, (x, y): (f64, f64), s: f64) -> [i32; 4] {
        let g = f64::from(POPUP_GAP);
        match self.layout.position {
            Position::Bottom => [x, y - g, s, s + g],
            Position::Left => [x, y, s + g, s],
            Position::Right => [x - g, y, s + g, s],
        }
        .map(|v| v.round() as i32)
    }

    /// What a drop would do to the pin in the air, said over where it would happen:
    /// "Remove" over the icon off the strip, "Remove from Dock" over the Trash (it is not
    /// put in the Trash: only the pin goes). `(rect, key)`, or none.
    fn remove_label(&mut self, w: &mut Surface, label: Option<([i32; 4], &'static str)>) {
        let Some((rect, key)) = label else {
            if let Some(t) = self.remove_tip.take() {
                t.close(w);
            }
            return;
        };
        // Another text: a new label.
        if self.remove_tip.as_ref().is_some_and(|t| t.anchor != key)
            && let Some(t) = self.remove_tip.take()
        {
            t.close(w);
        }
        let side = self.side();
        if let Some(t) = self.remove_tip.as_mut() {
            if let Err(e) = t.follow(w, rect, side) {
                eprintln!("nidara-shell: \"Remove\" cannot follow the pin ({e})");
                self.remove_label(w, None);
                return;
            }
            self.sync_remove_label(w);
            return;
        }
        if !self.ensure_look("no \"Remove\" label") {
            return;
        }
        let look = self.look.as_mut().unwrap();
        let text = look.text_of(&crate::menu::Label::Key(key));
        match crate::tooltip::Tooltip::open(w, look, &text, key.to_string(), rect, side) {
            Ok(t) => self.remove_tip = Some(t),
            Err(e) => eprintln!("nidara-shell: no \"Remove\" label: {e}"),
        }
    }

    /// Paints "Remove" once the compositor has placed it, as `sync_tooltip` does.
    fn sync_remove_label(&mut self, w: &mut Surface) {
        if let (Some(t), Some(look)) = (self.remove_tip.as_mut(), self.look.as_ref())
            && let Err(e) = t.sync(w, look)
        {
            eprintln!("nidara-shell: the \"Remove\" label: {e}");
            if let Some(t) = self.remove_tip.take() {
                t.close(w);
            }
        }
    }

    /// A drop off the strip: a running app's picture waits in the air for its new slot;
    /// any other pin goes up in a puff (or just goes, with reduced motion).
    fn let_go(
        &mut self,
        w: &mut Surface,
        key: &str,
        layer: nk_wayland::LayerId,
        at: (f64, f64),
        size: f64,
    ) {
        let running = self
            .source
            .view
            .items
            .iter()
            .any(|i| i.key == key && i.running());
        if running {
            self.landing = Some(Landing {
                key: self
                    .source
                    .view
                    .items
                    .iter()
                    .find(|i| i.key == key)
                    .and_then(|i| match &i.kind {
                        Kind::App { id, .. } => Some(format!("app:{id}")),
                        _ => None,
                    })
                    .unwrap_or_else(|| key.to_string()),
                layer,
                at,
                since: Instant::now(),
            });
            return;
        }
        let _ = w.destroy_layer(layer);
        if self.frame.prefs.reduce_motion {
            return;
        }
        let art = self
            .source
            .view
            .items
            .iter()
            .find(|i| i.key == key)
            .and_then(|i| match &i.kind {
                Kind::App { id, .. } => self.art(id, size).cloned(),
                Kind::Folder { .. } | Kind::File { .. } => self.art(&i.key, size).cloned(),
                _ => None,
            });
        let side = (2. * size).ceil();
        let corner = (at.0 + size / 2. - side / 2., at.1 + size / 2. - side / 2.);
        let layer = match w.create_layer((side as u32, side as u32)) {
            Ok(id) => id,
            Err(e) => {
                eprintln!("nidara-shell: no layer for the puff: {e}");
                return;
            }
        };
        let _ = w.set_layer_input_region(layer, Some(&[]));
        if let Err(e) = w.set_position(layer, corner.0, corner.1) {
            eprintln!("nidara-shell: the puff: {e}");
        }
        self.poof = Some(Poof {
            layer,
            at: corner,
            side,
            size,
            art,
            dark: self.frame.dark,
            since: Instant::now(),
        });
        self.puff(w);
    }

    /// The puff, a frame further on; gone when it is over.
    fn puff(&mut self, w: &mut Surface) {
        let Some(poof) = &self.poof else { return };
        let p = poof.since.elapsed().as_secs_f64() / POOF.as_secs_f64();
        if p >= 1. {
            let _ = w.destroy_layer(poof.layer);
            self.poof = None;
            return;
        }
        let painted = w.paint_layer(poof.layer, |f| {
            let mut c = Canvas::new(f.pixel_width, f.pixel_height, f.scale);
            poof.paint(&mut c, p);
            Ok(c.finish())
        });
        if let Err(e) = painted.and_then(|_| w.set_opacity(poof.layer, 1. - p * p)) {
            eprintln!("nidara-shell: the puff: {e}");
        }
        w.redraw();
    }

    /// A running app's picture lands: in its new slot once the service's view has it
    /// there (or back where it was if the unpin never came), sliding from the air.
    fn land(&mut self, w: &mut Surface, before: HashMap<String, (f64, f64)>) {
        let Some(l) = &self.landing else { return };
        let arrived = self.gone.is_none();
        if !arrived && l.since.elapsed() < crate::reorder::HOLD {
            return;
        }
        let l = self.landing.take().unwrap();
        self.gone = None;
        let _ = w.destroy_layer(l.layer);
        self.reslot_from(w, before, Some((l.key.as_str(), l.at)));
    }

    /// The pointer moved with a pin in the air: the strip magnifies around it as ever,
    /// the open slot moves to where it would land, and far enough off the strip a drop
    /// would unpin it.
    fn carry(&mut self, w: &mut Surface) {
        if self.layout.mag.is_some() {
            if self.presence_target != 1. {
                self.presence_target = 1.;
                self.presence_at = Instant::now();
            }
            self.ease(w);
            self.reshape(w);
        }
        let depth = self.depth(w);
        let (sw, sh) = (w.size().0 as f64, w.size().1 as f64);
        let [gx, gy, gw, _] = self.layout.glass;
        let horizontal = self.layout.position.horizontal();
        let far = match self.layout.position {
            Position::Bottom => sh - gy,
            Position::Left => gx + gw,
            Position::Right => sw - gx,
        };
        let icon = f64::from(self.frame.prefs.icon_size) * self.layout.scale;
        let out = depth > far + crate::reorder::OUT * icon;
        let along = if horizontal {
            self.pointer.0
        } else {
            self.pointer.1
        };
        let Some(_) = self.reorder.as_ref() else {
            return;
        };
        let trash = self
            .frame
            .view
            .items
            .iter()
            .position(|i| i.kind == Kind::Trash)
            .and_then(|n| self.shown.hits.get(n))
            .is_some_and(|&[x, y, w, h]| {
                let (px, py) = self.pointer;
                px >= x && px < x + w && py >= y && py < y + h
            });
        let Some(r) = self.reorder.as_mut() else {
            return;
        };
        let was = (r.to, r.into, r.trash, r.unpin_to, r.allowed);
        r.point(
            &self.frame.view,
            &self.shown.hits,
            horizontal,
            along,
            out,
            trash,
        );
        if (r.to, r.into, r.trash, r.unpin_to, r.allowed) != was {
            self.reslot(w, None);
        }
        self.move_float(w);
    }

    /// The pin comes down: on the strip it moves there, off it it is unpinned, and
    /// cancelled it goes back. It slides from where it was in the air to its slot.
    fn drop_pin(&mut self, w: &mut Surface, commit: bool) {
        let Some(r) = self.reorder.take() else {
            return;
        };
        let at = (self.pointer.0 - r.grab.0, self.pointer.1 - r.grab.1);
        self.remove_label(w, None);
        let float = self.float.take();
        let unpin = commit && r.unpins();
        if let Some(id) = float
            && !unpin
            && let Err(e) = w.destroy_layer(id)
        {
            eprintln!("nidara-shell: the pin in the air: {e}");
        }
        self.pressed = None;
        self.long = None;
        if unpin {
            eprintln!("nidara-shell: {} unpinned by a drag", r.key);
            self.gone = Some((r.key.clone(), Instant::now()));
            if let Some(id) = float {
                self.let_go(w, &r.key, id, at, r.size);
            }
            let item = self.source.view.items.iter().find(|i| i.key == r.key);
            if r.unpin_to.is_some()
                && let Some(Item {
                    kind: Kind::App { id, .. },
                    ..
                }) = item
            {
                if item.is_some_and(Item::running) {
                    self.unpin_preview = Some(r.clone());
                }
                let _ = self.hub.send(Request::UnpinAt {
                    key: r.key.clone(),
                    id: id.clone(),
                    before: r.running_before(),
                });
            } else {
                let _ = self.hub.send(Request::Menu {
                    command: Command::Unpin { key: r.key.clone() },
                    token: None,
                });
            }
        } else if commit && let (Some(id), Some(before)) = (r.running.clone(), r.pins_at()) {
            eprintln!("nidara-shell: {} pinned by a drag", r.key);
            self.held = Some((r.order(), Instant::now()));
            let _ = self.hub.send(Request::Menu {
                command: Command::PinAt { id, before },
                token: None,
            });
        } else if commit && let Some(before) = r.edit() {
            self.held = Some((r.order(), Instant::now()));
            let _ = self.hub.send(Request::Menu {
                command: Command::Move {
                    key: r.key.clone(),
                    before,
                },
                token: None,
            });
        }
        let from = (!unpin).then_some((r.key.as_str(), at));
        self.reslot(w, from);
    }

    fn placed(&self, n: usize, item: &Item, now: Instant) -> Option<[f64; 4]> {
        let [x, y, w, h] = *self.shown.rects.get(n)?;
        let (dx, dy) = self.lift(item, now);
        let (sx, sy) = self.slides.get(&item.key).map_or((0., 0.), Slide::offset);
        Some([x + dx + sx, y + dy + sy, w, h])
    }

    /// The running dot: on whole device pixels where it rests, carried from there exactly
    /// as far as its icon has moved (see `follow`).
    fn dot(&self, n: usize, d: f64, scale: f64) -> Option<Rect> {
        self.layout.rects.get(n)?;
        self.shown.rects.get(n)?;
        let item = self.frame.view.items.get(n)?;
        let rest = self.layout.dot(n);
        let (sx, sy) = self.slides.get(&item.key).map_or((0., 0.), Slide::offset);
        let now = self.shown.dot(n);
        let now = (now.0 + sx, now.1 + sy);
        let r = nk_render::snapped_dot(rest, d, scale);
        Some(Rect {
            x: follow(r.x, rest.0, now.0),
            y: follow(r.y, rest.1, now.1),
            ..r
        })
    }

    /// Where separator `n`, placed at `(x, y)`, starts along the dock in device pixels: on
    /// the grid where it rests, carried by what its neighbours moved (see `follow`).
    fn rule_at(&self, n: usize, (x, y): (f64, f64), scale: f64) -> Option<f64> {
        let [rx, ry, _, _] = *self.layout.rects.get(n)?;
        let grid = |v: f64| ((v * scale).round() / scale) as f32;
        let at = if self.layout.position.horizontal() {
            follow(grid(rx), rx, x)
        } else {
            follow(grid(ry), ry, y)
        };
        Some(f64::from(at) * scale)
    }

    /// Each separator's offset, a frame further on: none while the strip moves, and once it
    /// stands still, whatever puts the separator on a whole pixel (see `settle`).
    fn settle_rules(&mut self, scale: f64, now: Instant) {
        let dt = now.saturating_duration_since(self.rules_at).as_secs_f64();
        self.rules_at = now;
        let still = now.saturating_duration_since(self.moved_at) >= STILL;
        let mut settling = !still;
        let mut rules = HashMap::new();
        for (n, item) in self.frame.view.items.iter().enumerate() {
            if item.kind != Kind::Separator {
                continue;
            }
            let Some(&[x, y, _, _]) = self.shown.rects.get(n) else {
                continue;
            };
            let Some(at) = self.rule_at(n, (x, y), scale) else {
                continue;
            };
            let was = self.rules.get(&n).copied().unwrap_or(0.);
            let (offset, done) = settle(was, at, still, dt);
            settling |= !done;
            rules.insert(n, offset);
        }
        self.rules = rules;
        self.settling = settling;
    }

    /// The strip as the kit's view (#1296 step 3a): each item's art an `nk::Image` picture and
    /// its marks the kit's shapes, progress bar and count badge (`nk::Shape`, `nk::ProgressBar`,
    /// `nk::shell::CountBadge`), each placed exactly where the dock's geometry draws it, off the pixel grid, since magnification and slides move
    /// them continuously; the counts last, over every icon. With it, the pictures its images
    /// name.
    fn strip(&mut self, now: Instant, scale: f64) -> (nk::Node, HashMap<String, Arc<Raster>>) {
        use nk::Widget;
        let counts = self.count_figures(now);
        let (w, h) = self.layout.size;
        let mut strip = nk::Overlay::new(
            "dock",
            nk::Spacer::new("dock/room")
                .width(f64::from(w))
                .height(f64::from(h)),
        );
        let mut pictures = HashMap::new();
        let frame = self.frame.clone();
        for (n, item) in frame.view.items.iter().enumerate() {
            strip = self.strip_item(strip, &mut pictures, n, item, now, scale);
        }
        for (key, pill, count) in counts {
            strip = strip.layer_in(pill, count.node(format!("{key}/count")));
        }
        // What a reader and the keyboard reach: one control over each item, where it is now.
        for (n, item) in frame.view.items.iter().enumerate() {
            let Some(rect) = self.shown.rects.get(n).copied() else {
                continue;
            };
            strip = strip.layer_in(
                rect,
                self.reader_item(item)
                    .node(item_control(&item.key), ITEM_ACTION),
            );
        }
        (strip.into(), pictures)
    }

    /// Item `n`'s art and marks, in the order they are drawn: an accepted drop's highlight
    /// under the art, then the art, then the focus ring, the progress and the running dot.
    fn strip_item(
        &self,
        mut strip: nk::Overlay,
        pictures: &mut HashMap<String, Arc<Raster>>,
        n: usize,
        item: &Item,
        now: Instant,
        scale: f64,
    ) -> nk::Overlay {
        if self.away(&item.key) {
            return strip;
        }
        let Some([x, y, w, h]) = self.placed(n, item, now) else {
            return strip;
        };
        let r = Rect {
            x: x as f32,
            y: y as f32,
            width: w as f32,
            height: h as f32,
        };
        let at = |r: Rect| {
            [
                f64::from(r.x),
                f64::from(r.y),
                f64::from(r.width),
                f64::from(r.height),
            ]
        };
        let key = &item.key;
        let ink = if self.frame.dark {
            [255, 255, 255, 255]
        } else {
            [0, 0, 0, 255]
        };
        let faint = if self.frame.dark {
            [255, 255, 255, 64]
        } else {
            [0, 0, 0, 56]
        };
        if matches!((&self.dropping, &item.kind),
            (Some(crate::drops::Target::Open { id, generation }), Kind::App { id: app, generation: current, .. })
            if id == app && generation == current)
        {
            // Accepted drop target: the ordinary selection ink, around the full icon.
            let pad = (w * 0.06) as f32;
            let around = Rect {
                x: r.x - pad,
                y: r.y - pad,
                width: r.width + 2. * pad,
                height: r.height + 2. * pad,
            };
            strip = strip.layer_in(
                at(around),
                nk::Shape::Fill {
                    radius: w * 0.26,
                    ink: faint,
                }
                .node(format!("{key}/drop")),
            );
        }
        let mut picture = |strip: nk::Overlay, part: &str, art: &Arc<Raster>, rect: Rect| {
            let id = format!("{key}/{part}");
            pictures.insert(id.clone(), art.clone());
            strip.layer_in(
                at(rect),
                nk::Image::new(id.clone(), id, f64::from(rect.width)).picture(),
            )
        };
        match &item.kind {
            // One physical pixel, on the grid where it rests and carried from there as its
            // neighbours move (`nk::assemblies::nk::Shape::Rule`). Its ink is the TS dock's
            // `--nidara-text-disabled` (white at 0.3).
            Kind::Separator => {
                let Some(along) = self.rule_at(n, (x, y), scale) else {
                    return strip;
                };
                let v = if self.frame.dark { 255 } else { 0 };
                strip = strip.layer_in(
                    at(r),
                    nk::Shape::Line {
                        at: along + self.rules.get(&n).copied().unwrap_or(0.),
                        horizontal: self.layout.position.horizontal(),
                        ink: [v, v, v, 77],
                    }
                    .node(format!("{key}/rule")),
                );
            }
            Kind::Trash => {
                // The theme's Trash, full or empty as it is; Nidara's own symbol on a faint
                // tile only when the theme has none (or Applications1 cannot say).
                let full = self.frame.trash.is_some_and(|t| t.full);
                let name = if full { TRASH_FULL } else { TRASH_EMPTY };
                if let Some(art) = self.art(name, w) {
                    strip = picture(strip, "art", art, r);
                } else {
                    strip = strip.layer_in(
                        at(r),
                        nk::Shape::Fill {
                            radius: w * 0.22,
                            ink: faint,
                        }
                        .node(format!("{key}/tile")),
                    );
                    let inset = w * 0.22;
                    strip = strip.layer_in(
                        [x + inset, y + inset, w - 2. * inset, h - 2. * inset],
                        nk::Image::new(format!("{key}/glyph"), "nd-user-trash", w - 2. * inset),
                    );
                }
            }
            // A minimized window still on its way: nothing yet. Hyalo draws it shrinking into
            // this slot, and the picture takes its place as it lands, so one picture travels
            // and stays (two read as a copy appearing).
            // Nor the app's icon for a moment before a picture still on its way.
            Kind::Minimized { window, .. } if self.awaited(*window) => {}
            // A minimized window: its picture, proportions kept, with the app's icon small at
            // the bottom-right corner (the TS dock's BADGE share), so two windows of one app
            // tell which app and which window. The app's icon alone until the picture comes.
            Kind::Minimized { window, app } if self.thumbs.get(*window).is_some() => {
                if let Some(thumb) = self.thumbs.get(*window) {
                    strip = picture(strip, "window", thumb, r);
                }
                if let Some(icon) = app.as_deref().and_then(|a| self.frame.icons.get(a)) {
                    let grown = self.arrived.get(window).map_or(1., |at| {
                        let left = 1. - at.elapsed().as_secs_f64() / ARRIVE.as_secs_f64();
                        1. - left.clamp(0., 1.).powi(3)
                    });
                    let b = (w.min(h) * BADGE * grown) as f32;
                    let badge = Rect {
                        x: r.x + r.width - b,
                        y: r.y + r.height - b,
                        width: b,
                        height: b,
                    };
                    strip = picture(strip, "badge", icon, badge);
                }
            }
            kind => {
                let id = match kind {
                    Kind::App { id, .. } => Some(id.as_str()),
                    Kind::Minimized { app, .. } => app.as_deref(),
                    // A pinned folder or file: its art is fetched by its layout key.
                    Kind::Folder { .. } | Kind::File { .. } => Some(item.key.as_str()),
                    _ => None,
                };
                let generic = crate::icon_memory::generic();
                let art = id.and_then(|id| self.art(id, w)).unwrap_or(&generic.raster);
                strip = picture(strip, "art", art, r);
            }
        }
        if self.focused_slot() == Some(n) {
            // The roving focus: an ink ring just outside the icon.
            let grow = (3. * self.layout.scale.max(0.5)) as f32;
            let ring = Rect {
                x: r.x - grow,
                y: r.y - grow,
                width: r.width + 2. * grow,
                height: r.height + 2. * grow,
            };
            strip = strip.layer_in(
                at(ring),
                nk::Shape::Ring {
                    radius: w * 0.22 + grow as f64,
                    width: 2.,
                    ink,
                }
                .node(format!("{key}/focus")),
            );
        }
        if let Some(p) = item.signal.progress {
            // Along the icon's foot.
            let bar = (h * 0.09).max(2.);
            let track = Rect {
                x: (x + w * 0.12) as f32,
                y: (y + h * 0.88 - bar) as f32,
                width: (w * 0.76) as f32,
                height: bar as f32,
            };
            strip = strip.layer_in(
                at(track),
                nk::ProgressBar::new(format!("{key}/progress"), p).over_picture(ink),
            );
        }
        // The kit's `INK.solid` (0.9), as the TS dock's running dot.
        let mark = if self.frame.dark {
            [255, 255, 255, 230]
        } else {
            [0, 0, 0, 230]
        };
        let d = DOT * self.layout.scale.max(0.4);
        // Attention never changes the dot: it only lifts the icon.
        if self.frame.prefs.indicators
            && item.running()
            && !matches!(item.kind, Kind::Minimized { .. })
            && let Some(dot) = self.dot(n, d, scale)
        {
            strip = strip.layer_in(
                at(dot),
                nk::Shape::Fill {
                    radius: f64::from(dot.width) / 2.,
                    ink: mark,
                }
                .node(format!("{key}/dot")),
            );
        }
        strip
    }

    /// Lays the strip out for this frame: its tree, the pictures it names, and the look's
    /// style the first time. False when it cannot be shown (no interface glyphs).
    fn show_strip(&mut self, scale: f64) -> bool {
        let now = Instant::now();
        self.settle_rules(scale, now);
        self.ease_slides(now);
        self.strip_scale = scale;
        self.lay_strip(scale, now)
    }

    /// The strip's view, laid out as the dock is at `now`: what is painted, and what the
    /// reader is told between frames.
    fn lay_strip(&mut self, scale: f64, now: Instant) -> bool {
        if self.strip_glyphs.is_none() {
            match nk_icons::Icons::new("", &[], &crate::paths::icon_reference()) {
                Ok(icons) => self.strip_glyphs = Some(nk::Glyphs::new(icons)),
                Err(e) => {
                    eprintln!("nidara-shell: the dock's strip has no glyphs: {e}");
                    return false;
                }
            }
        }
        let (tree, pictures) = self.strip(now, scale);
        if let Some(glyphs) = self.strip_glyphs.as_mut() {
            glyphs.set_pictures(pictures);
        }
        let Some(look) = self.look.as_mut() else {
            return false;
        };
        let view = self.host.view_mut(self.strip);
        if !self.strip_styled {
            view.set_style(look.window.tokens.clone(), look.window.types.clone(), true);
            view.state_mut().set_slides(false);
            self.strip_styled = true;
        }
        let (w, h) = self.layout.size;
        let laid = view.show(
            &tree,
            [0., 0., f64::from(w), f64::from(h)],
            scale,
            &mut look.text,
        );
        self.strip_laid = laid.then_some((w, h));
        laid
    }

    /// What a reader hears of `item` (DOCK.md §7): its name, then its state; the separator is
    /// the dock's size adjuster, a slider.
    fn reader_item(&self, item: &Item) -> nk::ControlArea {
        if item.kind == Kind::Separator {
            let size = self.frame.prefs.icon_size;
            return nk::ControlArea {
                name: crate::i18n::text("settings.dock.icon-size"),
                description: String::new(),
                enabled: true,
                range: Some(nk::ControlRange {
                    min: f64::from(crate::resize::MIN),
                    max: f64::from(crate::resize::MAX),
                    current: f64::from(size.clamp(crate::resize::MIN, crate::resize::MAX)),
                    step: f64::from(crate::resize::STEP),
                    text: crate::i18n::format("shell.dock.size-px", &[("size", &size.to_string())]),
                }),
            };
        }
        let name = if item.kind == Kind::Trash {
            crate::i18n::text("dock.special.trash.name")
        } else {
            item.label.clone()
        };
        let mut click = primary(item, self.frame.focused, self.frame.can_launch);
        // The Trash and folders open through the launch service too.
        if matches!(
            click,
            Some(Action::OpenTrash | Action::OpenFolder(_) | Action::OpenFile(_))
        ) && !self.frame.can_launch
        {
            click = Some(Action::Unavailable);
        }
        nk::ControlArea {
            name,
            description: reader_state(item, click.as_ref(), self.frame.trash),
            enabled: !matches!(click, None | Some(Action::Unavailable)),
            range: None,
        }
    }

    /// Each count's item key, pill and figure: a pill in the icon's top-right corner, inside
    /// its square (a long figure grows it to the left), the danger colour with the figure in
    /// the primary ink, drawn after every icon, over its own icon's art.
    fn count_figures(&mut self, now: Instant) -> Vec<(String, [f64; 4], nk::shell::CountBadge)> {
        let mut out = Vec::new();
        let frame = self.frame.clone();
        for (n, item) in frame.view.items.iter().enumerate() {
            let Some(count) = item.signal.count else {
                continue;
            };
            if self.away(&item.key) {
                continue;
            }
            let Some([x, y, w, _]) = self.placed(n, item, now) else {
                continue;
            };
            let Some(look) = self.look.as_mut() else {
                continue;
            };
            let pill = w * COUNT;
            let text = if count > 999 {
                "999+".to_string()
            } else {
                count.to_string()
            };
            let mut style = look.base.clone();
            style.size = (pill * 0.62) as f32;
            // The menus' weight: the fonts have no bold of their own to reach for, and the
            // text engine refuses to fake one.
            style.weight = look.menu_text().weight;
            let size = match look.text.layout(&text, &style, 4096.) {
                Ok(layout) => layout.measured_size(),
                Err(e) => {
                    eprintln!("nidara-shell: a count's figure: {e}");
                    continue;
                }
            };
            let [bx, by, width, _] = count_rect([x, y, w], pill, f64::from(size.width));
            let figure = [
                (width - f64::from(size.width)) / 2.,
                (pill - f64::from(size.height)) / 2.,
                width,
                pill,
            ];
            out.push((
                item.key.clone(),
                [bx, by, width, pill],
                nk::shell::CountBadge {
                    text,
                    style: style.into(),
                    figure,
                },
            ));
        }
        out
    }
}

impl Application for Dock {
    fn poll_interval_ms(&self) -> u32 {
        if !self.icons_presented {
            return crate::icon_memory::STARTUP_WAIT
                .saturating_sub(self.icon_start.elapsed())
                .as_millis()
                .clamp(1, 1000) as u32;
        }
        // Everything arrives by Wake; a bounce wants its frames, and so does a menu's
        // motion.
        if self
            .attention
            .wants_frames(Instant::now(), self.frame.prefs.reduce_motion)
            || self.popup.as_ref().is_some_and(|p| p.animating(&self.host))
        {
            return crate::attention::FRAME.as_millis() as u32;
        }
        let base = 60_000;
        if self.presence.value != self.presence_target
            || self.settling
            || !self.slides.is_empty()
            || !self.arrived.is_empty()
            || self.poof.is_some()
        {
            return crate::attention::FRAME.as_millis() as u32;
        }
        // A press that may become a long press wakes the loop when it would; a held order
        // or a dropped pin is given up on after a while.
        if let Some((_, _, at)) = self.long {
            let left = crate::reorder::LONG_PRESS.saturating_sub(at.elapsed());
            return (left.as_millis() as u32).max(1);
        }
        if self.held.is_some() || self.gone.is_some() || self.dropped.is_some() {
            return 100;
        }
        // A minimized window the compositor has not listed yet is asked for again.
        let base = if self.thumbs.waiting() {
            base.min(crate::thumbs::RETRY.as_millis() as u32)
        } else {
            base
        };
        // Auto-hide: a frame while it slides, else wake when the hide is due.
        let base = match self.hide.wait(Instant::now(), crate::attention::FRAME) {
            Some(wait) => base.min(wait.as_millis() as u32 + 1),
            None => base,
        };
        // A pending tooltip wakes the loop when its dwell is over.
        match self
            .hover
            .wait(Instant::now())
            .filter(|_| self.tooltip.is_none())
        {
            Some(wait) => base.min(wait.as_millis() as u32 + 1),
            None => base,
        }
    }
    fn idle(&mut self, w: &mut Surface) -> nk_wayland::Result<()> {
        if self.popup.is_none()
            && self.tooltip.is_none()
            && self.remove_tip.is_none()
            && self.look.as_mut().is_some_and(Look::refresh)
        {
            self.strip_styled = false;
            w.redraw();
        }
        if !self.icons_presented && !self.waiting_for_icons() {
            w.redraw();
        }
        if let Some(result) = self
            .drop_probe
            .as_ref()
            .and_then(|probe| probe.try_recv().ok())
        {
            self.drop_probe = None;
            self.drop_types = result;
            if self.dropping.is_some() {
                self.drop_over(w, self.pointer, false)?;
            }
        }
        if self.thumbs.waiting() {
            self.capture(w);
        }
        if self.popup.as_ref().is_some_and(|p| p.animating(&self.host)) {
            self.sync_popup(w);
        }
        if self
            .attention
            .tick(Instant::now(), self.frame.prefs.reduce_motion)
        {
            w.redraw();
        }
        if let Some((slot, _, at)) = self.long
            && at.elapsed() >= crate::reorder::LONG_PRESS
        {
            self.long = None;
            self.pick_up(w, slot);
        }
        if self
            .held
            .as_ref()
            .is_some_and(|(_, at)| at.elapsed() >= crate::reorder::HOLD)
            || self
                .gone
                .as_ref()
                .is_some_and(|(_, at)| at.elapsed() >= crate::reorder::HOLD)
            || self
                .dropped
                .as_ref()
                .is_some_and(|(_, _, at)| at.elapsed() >= crate::reorder::HOLD)
        {
            self.held = None;
            if self.landing.is_some() {
                let before = self.positions();
                self.land(w, before);
            } else {
                self.gone = None;
                self.reslot(w, None);
            }
        }
        self.puff(w);
        if self.settling || !self.slides.is_empty() || !self.arrived.is_empty() {
            self.arrived.retain(|_, at| at.elapsed() < ARRIVE);
            w.redraw();
        }
        self.ease(w);
        self.slide(w)?;
        self.show_tooltip(w);
        self.sync_tooltip(w);
        self.sync_remove_label(w);
        Ok(())
    }
    fn event(&mut self, event: Event, w: &mut Surface) -> nk_wayland::Result<()> {
        if matches!(event, Event::FrameDone) {
            let commit = self.metrics_commit;
            crate::icon_metrics::emit(
                "frame-done",
                serde_json::json!({"surface":"dock","output":self.output_name,"commit":commit}),
            );
            if self.pictured != self.painted {
                self.pictured = self.painted.clone();
                self.publish_targets();
            }
        }
        if let Event::Button { pressed: true, .. } = event {
            // A press, wherever: no tooltip, and none again on this item.
            self.hover.press();
            self.close_tooltip(w);
        }
        match event {
            Event::Error(e) => return Err(e),
            Event::Wake => {
                self.drain(w)?;
                if self.dropping.is_some() {
                    self.drop_over(w, self.pointer, false)?;
                }
                self.a11y(w)?;
            }
            Event::Configure => {
                w.keep_last_frame_on_paint_error();
                self.apply(w)?;
            }
            Event::Motion(x, y) if self.reorder.is_some() => {
                self.pointer = (x, y);
                self.carry(w);
            }
            Event::Motion(x, y) if self.drag.is_some() => {
                // Resizing: the size follows the pointer; nothing magnifies or names.
                self.pointer = (x, y);
                let depth = self.depth(w);
                if let Some(size) = self.drag.as_mut().and_then(|d| d.to(depth)) {
                    self.ask_icon_size(size);
                }
            }
            Event::Motion(x, y) => {
                self.pointer = (x, y);
                if let Some((_, (px, py), _)) = self.long
                    && (x - px).hypot(y - py) > crate::reorder::SLOP
                {
                    self.long = None;
                }
                if !self.frame.hidden {
                    self.hide.enter();
                    self.slide(w)?;
                }
                if self.layout.mag.is_some() {
                    let target = if self.frame.hidden { 0. } else { 1. };
                    // The clock starts with the change: measured from the last settled
                    // frame, the first step spanned the whole pause and landed at once.
                    if target != self.presence_target {
                        self.presence_target = target;
                        self.presence_at = Instant::now();
                    }
                    self.ease(w);
                    self.reshape(w);
                }
                self.hover(w);
            }
            Event::Key(key) => self.key(key, w)?,
            // The compositor gave the keyboard elsewhere: the roving focus ends with it. Not
            // to the dock's own popup, which holds it for as long as it is open.
            Event::Focus(false) if self.popup.is_none() => self.leave_keyboard(w)?,
            Event::DragEnter { x, y, mimes } => match crate::drops::offer(&mimes) {
                Some(offer) => {
                    self.drop_offer = offer;
                    self.drop_uris.clear();
                    self.drop_types = None;
                    self.drop_probe = None;
                    self.dropping = Some(crate::drops::Target::None);
                    if offer == crate::drops::Offer::Files {
                        w.preview_drop(offer.mime());
                    }
                    self.drop_over(w, (x, y), true)?;
                }
                None => w.accept_drop(None),
            },
            Event::DragPreview { mime, data }
                if self.dropping.is_some()
                    && self.drop_offer == crate::drops::Offer::Files
                    && mime == crate::drops::URI_LIST =>
            {
                self.drop_uris = data.as_deref().map(crate::drops::uris).unwrap_or_default();
                self.drop_types = None;
                self.drop_probe =
                    crate::dropfiles::start(self.drop_uris.clone(), self.waker.clone());
                self.drop_over(w, self.pointer, false)?;
            }
            Event::DragMotion(x, y) if self.dropping.is_some() => {
                self.drop_over(w, (x, y), false)?;
            }
            Event::DragLeave => {
                self.drop_uris.clear();
                self.drop_types = None;
                self.drop_probe = None;
                if self.dropping.take().is_some() {
                    self.reslot(w, None);
                }
                self.hide.leave(self.hide_delay(), Instant::now());
                self.presence_target = 0.;
                self.presence_at = Instant::now();
            }
            Event::Drop { data, serial, .. } => self.drop_in(w, &data, serial)?,
            Event::PointerLeave => {
                self.pointer_left(Instant::now());
                self.close_tooltip(w);
            }
            Event::Scroll(nk_wayland::ScrollAmount { pixels: delta, .. })
                if !self.frame.hidden && self.popup.is_none() =>
            {
                self.wheel(delta)
            }
            Event::PopupOverlay { id, event }
                if self.tooltip.as_ref().is_some_and(|t| t.id == id) =>
            {
                // Dismissed by the compositor: retired here too, and not shown again on
                // this item.
                if !self.tooltip.as_mut().unwrap().event(event) {
                    eprintln!("nidara-shell: the compositor dismissed the tooltip");
                    self.close_tooltip(w);
                    self.hover.press();
                }
            }
            Event::PopupOverlay { id, event }
                if self.remove_tip.as_ref().is_some_and(|t| t.id == id) =>
            {
                if self.remove_tip.as_mut().unwrap().event(event) {
                    self.sync_remove_label(w);
                } else if let Some(t) = self.remove_tip.take() {
                    t.close(w);
                }
            }
            Event::PopupOverlay { id, event } => {
                if let Some(popup) = self.popup.as_mut().filter(|p| p.id(&self.host) == Some(id)) {
                    let outcome = popup.event(&mut self.host, event);
                    self.popup_event(w, outcome)?;
                }
            }
            // A pin in the air: another button puts it back, the left one's release drops it.
            Event::Button { pressed: true, .. } if self.reorder.is_some() => {
                self.drop_pin(w, false);
                self.swallow = true;
            }
            Event::Button {
                button: LEFT_BUTTON,
                pressed: false,
                ..
            } if self.reorder.is_some() => self.drop_pin(w, true),
            // Another button during a drag cancels it; its release ends it.
            Event::Button { pressed: true, .. } if self.drag.is_some() => self.cancel_drag(),
            Event::Button {
                button: LEFT_BUTTON,
                pressed: false,
                ..
            } if self.drag.is_some() => {
                self.drag = None;
                self.pressed = None;
            }
            // A press while the popup is open only closes it.
            Event::Button { pressed: true, .. } if self.popup.is_some() => {
                self.close_popup(w);
                self.swallow = true;
            }
            Event::Button { pressed: false, .. } if self.swallow => self.swallow = false,
            Event::Button {
                button: RIGHT_BUTTON,
                pressed: true,
                serial,
                ..
            } if !self.frame.hidden => {
                let slot = self.shown.hit(self.pointer.0, self.pointer.1);
                // Off an item, only the glass opens the dock's menu, not the reach beside it.
                let [gx, gy, gw, gh] = self.shown.glass;
                let (px, py) = self.pointer;
                if slot.is_some() || (px >= gx && px < gx + gw && py >= gy && py < gy + gh) {
                    self.open_menu(w, slot, Some(serial), false);
                }
            }
            Event::Button {
                button: MIDDLE_BUTTON,
                pressed: true,
                ..
            } if !self.frame.hidden => {
                self.middle = self.shown.hit(self.pointer.0, self.pointer.1);
            }
            Event::Button {
                button: MIDDLE_BUTTON,
                pressed: false,
                serial,
                ..
            } => {
                let here = self.shown.hit(self.pointer.0, self.pointer.1);
                if let Some(slot) = self.middle.take().filter(|s| Some(*s) == here) {
                    self.middle_click(slot, serial, w)?;
                }
            }
            Event::Button {
                button: LEFT_BUTTON,
                pressed: true,
                ..
            } if !self.frame.hidden => {
                self.pressed = self.shown.hit(self.pointer.0, self.pointer.1);
                // A pin, or a running app that is not pinned, held still long enough is
                // picked up (idle, LONG_PRESS).
                self.long = self
                    .pressed
                    .filter(|&n| {
                        self.frame.can_edit_layout
                            && crate::reorder::Reorder::new(&self.frame.view, n, (0., 0.), 0.)
                                .is_some()
                    })
                    .map(|n| (n, self.pointer, Instant::now()));
                // A separator's press starts the resize: the size follows the pointer
                // away from the edge or toward it until the button comes up.
                if let Some(n) = self.pressed
                    && self.frame.view.items[n].kind == Kind::Separator
                {
                    self.pressed = None;
                    self.drag = Some(crate::resize::Drag::new(
                        self.depth(w),
                        self.frame.prefs.icon_size,
                    ));
                    self.presence_target = 0.;
                    self.presence_at = Instant::now();
                }
            }
            Event::Button {
                button: LEFT_BUTTON,
                pressed: false,
                serial,
                ..
            } => {
                self.long = None;
                let here = self.shown.hit(self.pointer.0, self.pointer.1);
                if let Some(slot) = self.pressed.take().filter(|s| Some(*s) == here) {
                    self.click(slot, Some(serial), w);
                }
            }
            Event::ActivationToken { request, token } => {
                if let Some(r) = self.pending.remove(&request) {
                    let _ = self
                        .hub
                        .send(Self::with_token(r, Some(token.into_string())));
                }
            }
            Event::ActivationTokenFailed { request, reason } => {
                if let Some(r) = self.pending.remove(&request) {
                    eprintln!(
                        "nidara-shell: activation token failed ({reason:?}); opening without one"
                    );
                    let _ = self.hub.send(Self::with_token(r, None));
                }
            }
            Event::Capture { id, result } => {
                let picture = match result {
                    Ok(i) => Raster::from_rgba(i.width as u16, i.height as u16, i.rgba).ok(),
                    Err(e) => {
                        eprintln!("nidara-shell: a window picture failed: {e:?}");
                        None
                    }
                };
                let picture = match self.popup.as_mut() {
                    Some(Overlay::Chooser(c)) if c.captures.contains_key(&id) => {
                        if c.captured(id, picture) {
                            self.sync_popup(w);
                        }
                        return Ok(());
                    }
                    _ => picture,
                };
                if self.thumbs.finished(id, picture) {
                    w.redraw();
                }
            }
            Event::Closed => {}
            _ => {}
        }
        self.sync_popup(w);
        self.sync_tooltip(w);
        Ok(())
    }
    fn paint(&mut self, f: nk_wayland::Frame) -> nk_wayland::Result<nk_wayland::Painted> {
        let fits = f.width == self.layout.size.0 && f.height == self.layout.size.1;
        // Nor is the first picture one of another size, whose strip is not laid out.
        let resizing = !self.icons_presented
            && !fits
            && self.icon_start.elapsed() < crate::icon_memory::STARTUP_WAIT;
        if self.waiting_for_icons() || resizing {
            self.raster.reset();
            return Ok(Canvas::new(f.pixel_width, f.pixel_height, f.scale)
                .finish()
                .into());
        }
        self.icons_presented = true;
        // The strip, laid out by the kit where the dock's geometry puts it. A frame of the size
        // asked for before the last change (a resize, its configure still on the way) shows the
        // strip as it was laid out at that size: the frame before again, never a blank one.
        let strip = !self.frame.hidden
            && self.ensure_look("the dock's strip")
            && if fits {
                self.show_strip(f.scale)
            } else {
                self.strip_laid == Some((f.width, f.height))
            };
        let shown = !self.frame.hidden && (fits || strip);
        if fits && strip {
            let items = self.frame.view.items.iter();
            self.painted = items
                .filter_map(|i| match i.kind {
                    Kind::Minimized { window, .. } if !self.awaited(window) => Some(window),
                    _ => None,
                })
                .collect();
        }
        // Kept from frame to frame: a change repaints only what it changed (#1200 point 3).
        let (dark, glass) = (self.frame.dark, self.glass());
        let mut raster = std::mem::take(&mut self.raster);
        let (host, view, look, glyphs) = (
            &self.host,
            self.strip,
            self.look.as_ref(),
            self.strip_glyphs.as_mut(),
        );
        let kept = raster.paint((f.pixel_width, f.pixel_height), f.scale, 0, |c| {
            if !shown {
                return Ok(());
            }
            if !f.material {
                // No compositor glass (another compositor): an opaque base of our own (D5).
                let [x, y, w, h] = glass;
                let (x, y, w, h) = (x as f32, y as f32, w as f32, h as f32);
                let base = if dark {
                    rgba(40, 40, 44, 235)
                } else {
                    rgba(236, 236, 240, 235)
                };
                c.rounded_rect(
                    Rect {
                        x,
                        y,
                        width: w,
                        height: h,
                    },
                    (w.min(h) / 2.) as f64,
                    base,
                );
            }
            if let (true, Some(look), Some(glyphs)) = (strip, look, glyphs) {
                let view = host.view(view);
                let types = view.types().unwrap_or(&look.window.types);
                let tokens = view.tokens().unwrap_or(&look.window.tokens);
                view.state()
                    .paint_with_glyphs(c, tokens.with_types(types), glyphs, None, false)?;
            }
            Ok(())
        });
        self.raster = raster;
        let (pixels, changed) = kept?;
        Ok(nk_wayland::Painted::kept(pixels, changed))
    }
    fn committed(&mut self, commit: u64) {
        #[cfg(feature = "visual-inspector")]
        crate::inspection::record(
            "dock",
            commit,
            &[("page", self.host.inspection_view(self.strip))],
        );
        self.metrics_commit = commit;
        if !crate::icon_metrics::enabled() {
            return;
        }
        let mut wanted = 0;
        let mut ready = 0;
        for item in &self.frame.view.items {
            let id = match &item.kind {
                Kind::App { id, .. } => Some(id.as_str()),
                Kind::Folder { .. } | Kind::File { .. } => Some(item.key.as_str()),
                Kind::Trash => Some(if self.frame.trash.is_some_and(|t| t.full) {
                    TRASH_FULL
                } else {
                    TRASH_EMPTY
                }),
                _ => None,
            };
            if let Some(id) = id {
                wanted += 1;
                ready += usize::from(self.frame.icons.contains_key(id));
            }
        }
        crate::icon_metrics::emit(
            "frame",
            serde_json::json!({"surface":"dock","visible":self.icons_presented,"output":self.output_name,"commit":commit,"ready":ready,"wanted":wanted}),
        );
    }
    fn material(&self) -> Option<Material> {
        // Readiness may change after paint; glass must match that buffer.
        if self.frame.hidden || !self.icons_presented {
            return None;
        }
        // The capsule, wherever magnification has stretched it to.
        let [x, y, w, h] = self.glass();
        let pane = Pane {
            x,
            y,
            width: w,
            height: h,
            radius: capsule_radius(self.shown.icon),
            exponent: 2.,
            pointer: None,
        };
        self.frame.tokens.as_ref().and_then(|t| {
            crate::material::dock(
                t,
                self.frame.dark,
                self.frame.prefs.reduce_transparency,
                pane,
            )
        })
    }
}

/// One dock's whole life on its own thread; returns when its surface closes or the hub
/// drops it.
pub fn run(dock: Dock, output: ShellSurfaceOutput, wake: WakeSource) -> nk_wayland::Result<()> {
    let p = placement(
        &dock.layout,
        false,
        crate::autohide::margin(&dock.layout, dock.hide.slide),
    );
    nk_wayland::run_layer(
        dock,
        Options {
            material: true,
            map: true,
            app_id: NAMESPACE,
            title: "",
            size: p.size,
            require_material: None,
        },
        ShellSurfaceSpec {
            namespace: NAMESPACE,
            output: Some(output),
            layer: ShellSurfaceLevel::Top,
            placement: p,
        },
        Some(wake),
        Instant::now(),
    )
}

/// A mark placed on the pixel grid at rest (`snapped`, for `rest`), carried to `now` by
/// exactly what its icon moved: no rounding while it moves, so it glides with the icon
/// instead of stepping a pixel at a time, and keeps the same sub-pixel offset from it.
fn follow(snapped: f32, rest: f64, now: f64) -> f32 {
    (f64::from(snapped) + now - rest) as f32
}

/// One item on its way to its slot: how far from it it is drawn, on each axis.
#[derive(Clone, Copy, Debug)]
struct Slide {
    x: Spring,
    y: Spring,
}

impl Slide {
    fn offset(&self) -> (f64, f64) {
        (self.x.value, self.y.value)
    }

    /// `key` is drawn `way` from its slot now: it slides there from wherever it was, at
    /// the speed it already had, so a slide that changes course never jerks.
    fn set(slides: &mut HashMap<String, Slide>, key: &str, way: (f64, f64)) {
        let v = slides
            .get(key)
            .map_or((0., 0.), |s| (s.x.velocity, s.y.velocity));
        let spring = |value, velocity| Spring { value, velocity };
        slides.insert(
            key.to_string(),
            Slide {
                x: spring(way.0, v.0),
                y: spring(way.1, v.1),
            },
        );
    }
}
/// How long a pin dropped off the strip takes to go up in its puff.
const POOF: Duration = Duration::from_millis(300);

/// A running app unpinned by a drop, waiting in the air for its new slot.
struct Landing {
    key: String,
    layer: nk_wayland::LayerId,
    at: (f64, f64),
    since: Instant,
}

/// A pin going up in a puff: the icon shrinks and fades as a ring of soft puffs spreads
/// from it.
struct Poof {
    layer: nk_wayland::LayerId,
    /// The layer's corner and side: twice the icon, centred on it.
    at: (f64, f64),
    side: f64,
    size: f64,
    art: Option<Arc<Raster>>,
    dark: bool,
    since: Instant,
}

impl Poof {
    /// The frame `p` of the way (0..1): the icon at `1 - p/2` of its size, eight puffs
    /// spreading from under it and growing; the layer fades as a whole.
    fn paint(&self, c: &mut Canvas, p: f64) {
        let mid = self.side / 2.;
        let s = self.size * (1. - 0.5 * p);
        let ink = if self.dark { 255 } else { 0 };
        for k in 0..8 {
            let a = std::f64::consts::FRAC_PI_4 * k as f64 + 0.3;
            let d = self.size * (0.2 + 0.5 * p);
            let r = self.size * (0.1 + 0.14 * p);
            let (x, y) = (mid + d * a.cos(), mid + d * a.sin());
            c.rounded_rect(
                Rect {
                    x: (x - r) as f32,
                    y: (y - r) as f32,
                    width: (2. * r) as f32,
                    height: (2. * r) as f32,
                },
                r,
                rgba(ink, ink, ink, (110. * (1. - p)) as u8),
            );
        }
        let r = Rect {
            x: (mid - s / 2.) as f32,
            y: (mid - s / 2.) as f32,
            width: s as f32,
            height: s as f32,
        };
        match &self.art {
            Some(art) => c.image(art, r, ImageFit::Contain),
            None => c.rounded_rect(r, s * 0.22, rgba(ink, ink, ink, 60)),
        }
    }
}
/// How long the strip must not have moved to count as still.
const STILL: Duration = Duration::from_millis(50);
/// The time constant a separator settles onto (or leaves) a whole pixel with.
const SETTLE: f64 = 0.04;

/// A separator's offset (device pixels) from `at`, `dt` seconds after it was `was`: easing
/// to nothing while the strip moves, and once it is `still`, to what puts it on a whole
/// pixel. Stopped mid hand-over a line would stay split between two pixels, faint and
/// doubled; it slides the rest of the way in a few frames instead (never a jump), and back
/// as soon as the strip moves again. Also says whether it has arrived.
fn settle(was: f64, at: f64, still: bool, dt: f64) -> (f64, bool) {
    let target = if still { at.round() - at } else { 0. };
    let offset = was + (target - was) * (1. - (-dt / SETTLE).exp());
    if (target - offset).abs() < 0.005 {
        (target, true)
    } else {
        (offset, false)
    }
}

/// A count's pill for an icon at `x, y`, `w` across: `pill` high, wide enough for a figure
/// `figure` across (a round end each side), in the icon's top-right corner and never out of
/// its square, however long the figure.
fn count_rect([x, y, w]: [f64; 3], pill: f64, figure: f64) -> [f64; 4] {
    let width = (figure + pill * 0.6).clamp(pill, w);
    [x + w - width, y, width, pill]
}

/// Along the dock, an even span centred on `start + len / 2` rounded: the compositor
/// halves an anchor in whole pixels to find its centre (xdg_positioner), so the floor and
/// ceil of its ends put a popup up to a pixel off to one side.
fn centred_span(start: f64, len: f64) -> (i32, i32) {
    let span = 2 * ((len / 2.).ceil() as i32).max(1);
    ((start + len / 2.).round() as i32 - span / 2, span)
}

/// An item's state, as a reader hears it after its name.
fn reader_state(
    item: &Item,
    click: Option<&Action>,
    trash: Option<crate::trash::TrashState>,
) -> String {
    let mut words: Vec<String> = vec![];
    match &item.kind {
        Kind::Trash => words.push(match trash {
            Some(t) if t.full => crate::i18n::text("shell.dock.trash.full"),
            Some(t) if t.partial => crate::i18n::text("shell.dock.trash.partial"),
            Some(_) => crate::i18n::text("shell.dock.trash.empty"),
            None => crate::i18n::text("shell.dock.trash.unknown"),
        }),
        Kind::Minimized { .. } => words.push(crate::i18n::text("shell.dock.minimized")),
        Kind::MissingApp { .. } => words.push(crate::i18n::text("shell.dock.missing")),
        _ => {
            if item.running() {
                words.push(crate::i18n::text("shell.dock.running"));
            }
            if !item.minimized.is_empty() {
                words.push(crate::i18n::text("shell.dock.has-minimized"));
            }
        }
    }
    // What the app signals (DOCK.md §6): said, not only painted.
    if let Some(n) = item.signal.count {
        words.push(crate::i18n::count("shell.dock.pending", n));
    }
    if let Some(p) = item.signal.progress {
        words.push(crate::i18n::format(
            "shell.dock.progress",
            &[("percent", &(p * 100.).round().to_string())],
        ));
    }
    if item.signal.attention {
        words.push(crate::i18n::text("shell.dock.attention"));
    }
    if matches!(click, Some(Action::Unavailable)) {
        words.push(crate::i18n::text("shell.dock.unavailable"));
    }
    words.join(", ")
}

#[cfg(test)]
mod anchor_tests {
    #[test]
    fn a_dot_moves_exactly_as_far_as_its_icon() {
        use nk_render::snapped_dot;
        // At rest a 5 px dot's corner falls on a half pixel; it is drawn on the grid.
        let rest = 100.;
        let r = snapped_dot((rest, 0.), 5., 1.);
        assert_eq!(super::follow(r.x, rest, rest), r.x);
        // Snapping where it is would jump it a whole pixel at a hundredth of movement.
        assert_eq!(snapped_dot((rest - 0.01, 0.), 5., 1.).x, r.x - 1.);
        // Carried, it moves by what the icon moved, no more and no less, at any scale.
        for moved in [0.01, 0.3, 0.5, 0.7, 2.6] {
            let x = super::follow(r.x, rest, rest - moved);
            assert!((f64::from(r.x - x) - moved).abs() < 1e-4, "{moved}");
        }
        let r2 = snapped_dot((rest, 0.), 5., 2.);
        let x2 = super::follow(r2.x, rest, rest - 0.3);
        assert!((f64::from(r2.x - x2) - 0.3).abs() < 1e-4);
    }

    #[test]
    fn the_separator_moves_whole_most_of_the_way() {
        use nk::shell::hand_over;
        // On a pixel and up to just before the middle, all of it in one pixel.
        assert_eq!(hand_over(10.), (10., 0.));
        assert_eq!(hand_over(10.2), (10., 0.));
        // Across the middle it crosses over, continuously.
        assert_eq!(hand_over(10.5), (10., 0.5));
        let (_, a) = hand_over(10.45);
        let (_, b) = hand_over(10.55);
        assert!(a < 0.5 && b > 0.5 && b - a < 0.4);
        // Then it is whole in the next pixel, as at the start of the next.
        assert_eq!(hand_over(10.8), (10., 1.));
        // It eases in: just past the edge of the crossing it has barely begun.
        assert!(hand_over(10.25).1 < 0.03);
        assert_eq!(hand_over(11.), (11., 0.));
        // The way the mark goes never turns back.
        let mut last = 0.;
        for i in 0..=100 {
            let (p, n) = hand_over(10. + f64::from(i) / 100.);
            let pos = p + n;
            assert!(pos >= last, "{i}");
            last = pos;
        }
    }

    #[test]
    fn a_separator_stopped_between_pixels_settles_onto_one() {
        use super::settle;
        use nk::shell::hand_over;
        // Stopped mid hand-over: split between two pixels.
        let at = 10.5;
        assert_eq!(hand_over(at), (10., 0.5));
        // Still, it slides onto a whole pixel over a few frames, never in one step.
        let (first, done) = settle(0., at, true, 0.016);
        assert!(!done && first.abs() > 0. && first.abs() < 0.25, "{first}");
        let mut offset = first;
        for _ in 0..30 {
            offset = settle(offset, at, true, 0.016).0;
        }
        let (pixel, next) = hand_over(at + offset);
        assert!(next == 0. || next == 1., "{pixel} {next}");
        // Moving again, it eases back to where it is carried to.
        let (back, _) = settle(offset, at, false, 0.016);
        assert!(back.abs() < offset.abs() && back.signum() == offset.signum());
        let mut back = back;
        for _ in 0..30 {
            back = settle(back, at, false, 0.016).0;
        }
        assert_eq!(back, 0.);
    }

    #[test]
    fn a_count_stays_inside_its_icons_square() {
        use super::count_rect;
        let icon = [100., 10., 64.];
        let inside = |[bx, by, bw, bh]: [f64; 4]| {
            bx >= 100. && by >= 10. && bx + bw <= 164. && by + bh <= 74.
        };
        // A single figure: a round pill, in the top-right corner.
        let one = count_rect(icon, 23., 8.);
        assert_eq!(one, [141., 10., 23., 23.]);
        // Any figure, even one wider than the icon: never out of the square.
        for figure in [0., 8., 30., 50., 64., 200.] {
            assert!(inside(count_rect(icon, 23., figure)), "{figure}");
        }
    }

    #[test]
    fn a_popup_anchor_halves_to_the_icons_centre() {
        for (start, len) in [(878.6, 100.3), (10., 64.), (100.25, 63.5), (5.5, 1.)] {
            let (x, w) = super::centred_span(start, len);
            assert_eq!(w % 2, 0, "{start} {len}");
            assert!(w as f64 >= len);
            assert_eq!(
                x + w / 2,
                (start + len / 2.).round() as i32,
                "{start} {len}"
            );
        }
    }
}

#[cfg(test)]
mod hold_expiry_tests {
    use super::*;

    pub(super) fn dock() -> Dock {
        let mut frame = Frame::empty(crate::prefs::Prefs::default(), None);
        frame.view.items = (0..13)
            .map(|n| Item {
                key: format!("folder:{n}"),
                kind: Kind::Folder {
                    uri: format!("file:///folder-{n}"),
                },
                label: format!("Folder {n}"),
                windows: vec![],
                minimized: vec![],
                signal: Default::default(),
            })
            .collect();
        let (_, frames) = std::sync::mpsc::channel();
        let (hub, _) = std::sync::mpsc::channel();
        let (waker, _) = nk_wayland::wake_channel().unwrap();
        Dock::new(
            frames,
            hub,
            "test".into(),
            (1920, 1080),
            Arc::new(frame),
            waker,
        )
    }

    /// What a reader hears of each item, in the order drawn (DOCK.md §7): a button by its
    /// name with its state after it, disabled when it cannot act; the separator a slider
    /// holding the icon size.
    #[test]
    fn a_reader_hears_each_item_by_its_name_and_state_and_the_separator_as_the_size() {
        let mut dock = dock();
        let app = |key: &str, windows| Item {
            key: key.into(),
            kind: Kind::App {
                id: format!("{key}.desktop"),
                generation: 1,
                launchable: false,
                pinned: true,
            },
            label: key.into(),
            windows,
            minimized: vec![],
            signal: Default::default(),
        };
        let bare = |key: &str, kind| Item {
            key: key.into(),
            kind,
            label: key.into(),
            windows: vec![],
            minimized: vec![],
            signal: Default::default(),
        };
        let mut frame = (*dock.frame).clone();
        frame.view.items = vec![
            app("files", vec![]),
            bare("separator:0", Kind::Separator),
            app("term", vec![7]),
            bare("trash", Kind::Trash),
        ];
        frame.can_launch = false;
        frame.trash = Some(crate::trash::TrashState {
            full: true,
            partial: false,
        });
        frame.prefs.icon_size = 64;
        dock.frame = Arc::new(frame);
        let said: Vec<_> = dock
            .frame
            .view
            .items
            .iter()
            .map(|i| dock.reader_item(i))
            .collect();
        let trash = &said[3];
        assert_eq!(trash.name, "Trash");
        assert!(trash.description.starts_with("contains items"));
        assert!(
            !trash.enabled,
            "no launch service: the Trash cannot open either"
        );
        // No launch service: a closed app is said to be unavailable and is disabled; a
        // running one still focuses its window.
        assert!(!said[0].enabled && said[0].description.contains("cannot be opened now"));
        assert!(said[2].enabled && said[2].description == "running");
        let size = said[1]
            .range
            .as_ref()
            .expect("the separator is the size adjuster");
        assert_eq!(
            (size.min, size.max, size.current),
            (
                f64::from(crate::resize::MIN),
                f64::from(crate::resize::MAX),
                64.
            )
        );
        assert!(
            said.iter()
                .enumerate()
                .all(|(n, i)| i.range.is_some() == (n == 1))
        );
    }

    #[test]
    fn gone_expiry_can_restore_a_thirteenth_item_before_geometry_catches_up() {
        let mut dock = dock();
        dock.gone = Some(("folder:0".into(), Instant::now()));
        dock.present();
        dock.layout = Dock::lay(&dock.frame, dock.output_size);
        dock.shown = dock.layout.clone();
        assert_eq!(dock.shown.rects.len(), 12);
        // The service has not acknowledged the unpin when the local hold expires.
        dock.gone.as_mut().unwrap().1 = Instant::now() - crate::reorder::HOLD;
        dock.present();
        assert!(dock.gone.is_none());
        assert_eq!(dock.frame.view.items.len(), 13);
        // A stale drawing snapshot must never kill the output's dock thread.
        for (n, item) in dock.frame.view.items.iter().enumerate() {
            strip_of(&dock, n, item, Instant::now());
        }
    }

    #[test]
    fn expiry_relayouts_added_and_removed_slots_before_magnifying() {
        for position in [Position::Bottom, Position::Left, Position::Right] {
            for magnification in [false, true] {
                for dropped in [false, true] {
                    let mut dock = dock();
                    let mut frame = (*dock.source).clone();
                    frame.prefs.position = position;
                    frame.prefs.magnification = magnification;
                    dock.source = Arc::new(frame);
                    if dropped {
                        dock.dropped = Some((crate::drops::Target::Pin(0), 13, Instant::now()));
                    } else {
                        dock.gone = Some(("folder:0".into(), Instant::now()));
                    }
                    dock.present_layout(dock.layout.size);
                    let old_count = dock.frame.view.items.len();
                    let old_size = dock.layout.size;
                    let old_glass = dock.layout.glass;
                    let expired = Instant::now() - crate::reorder::HOLD;
                    if let Some((_, _, at)) = dock.dropped.as_mut() {
                        *at = expired;
                    }
                    if let Some((_, at)) = dock.gone.as_mut() {
                        *at = expired;
                    }
                    let shift = dock.present_layout(old_size);
                    assert_eq!(dock.frame.view.items.len(), 13);
                    assert_eq!(old_count, if dropped { 14 } else { 12 });
                    assert!(dock.gone.is_none() && dock.dropped.is_none());
                    dock.shown = dock
                        .layout
                        .magnify(&slots(&dock.frame.view), (200., 100.), 1.);
                    assert_eq!(dock.layout.rects.len(), 13);
                    assert_eq!(dock.shown.rects.len(), 13);
                    assert_eq!(dock.shown.hits.len(), 13);
                    // The strip changed length; the surface, and so what is on the screen, did not.
                    assert_eq!(shift, (0., 0.));
                    let long = |s: (u32, u32)| if position.horizontal() { s.0 } else { s.1 };
                    assert_eq!(long(dock.layout.size), long(old_size));
                    // The magnification envelope can reach the output's width cap.
                    let end = if position.horizontal() { 2 } else { 3 };
                    if !magnification {
                        assert_eq!(dock.layout.glass[end] < old_glass[end], dropped);
                    }
                    for (n, item) in dock.frame.view.items.iter().enumerate() {
                        assert!(dock.placed(n, item, Instant::now()).is_some());
                        strip_of(&dock, n, item, Instant::now());
                    }
                }
            }
        }
    }

    #[test]
    fn stale_geometry_skips_counts_dots_and_separators() {
        let mut dock = dock();
        let item = dock.frame.view.items[12].clone();
        dock.shown.rects.truncate(12);
        let mut frame = (*dock.frame).clone();
        frame.view.items[12].signal.count = Some(1);
        dock.frame = Arc::new(frame);
        assert!(dock.count_figures(Instant::now()).is_empty());
        let _ = item;
        assert!(dock.dot(12, DOT, 1.).is_none());
        dock.shown = dock.layout.clone();
        dock.layout.rects.truncate(12);
        assert!(dock.dot(12, DOT, 1.).is_none());
        assert!(dock.rule_at(12, (0., 0.), 1.).is_none());
        let mut frame = (*dock.frame).clone();
        frame.view.items[12].kind = Kind::Separator;
        dock.frame = Arc::new(frame);
        dock.settle_rules(1., Instant::now());
        strip_of(&dock, 12, &dock.frame.view.items[12], Instant::now());
        assert!(!dock.rules.contains_key(&12));
    }
}

/// Item `n` of the strip, as the kit's view would be given it.
#[cfg(test)]
fn strip_of(dock: &Dock, n: usize, item: &Item, now: Instant) -> nk::Node {
    dock.strip_item(
        nk::Overlay::new("test", nk::Spacer::new("test/room")),
        &mut HashMap::new(),
        n,
        item,
        now,
        1.,
    )
    .into()
}

#[cfg(test)]
mod popup_presence_tests {
    use super::*;

    fn magnified() -> Dock {
        let mut dock = super::hold_expiry_tests::dock();
        dock.presence_target = 1.;
        dock.presence.snap(1.);
        dock.pointer = (10., 20.);
        dock.hide = crate::autohide::Hide::new(true);
        dock.hide.enter();
        dock.hide.tick(Instant::now(), false, true);
        let tokens: serde_json::Value =
            serde_json::from_str(include_str!("../../../toolkit/tokens/tooltip.json")).unwrap();
        dock.hover
            .set_style(nk::shell::TooltipStyle::from_tokens(&tokens["default"]).unwrap());
        dock.hover.over(Some("folder:0"), Instant::now());
        assert!(
            dock.hover
                .due(Instant::now() + Duration::from_secs(60))
                .is_some(),
            "due before the popup was dismissed"
        );
        dock.pressed = Some(0);
        dock.middle = Some(0);
        dock.long = Some((0, dock.pointer, Instant::now()));
        dock
    }

    #[test]
    fn popup_dismissed_outside_clears_presence_and_pointer_state() {
        let mut dock = magnified();
        // The modal grab filtered the parent's leave. Only the transport knows it left.
        dock.popup_pointer(None);
        assert_eq!(dock.presence_target, 0.);
        assert!(dock.pressed.is_none() && dock.middle.is_none() && dock.long.is_none());
        assert!(
            dock.hover
                .due(Instant::now() + Duration::from_secs(60))
                .is_none()
        );
        dock.hide.tick(
            Instant::now() + dock.hide_delay() + Duration::from_millis(1),
            false,
            true,
        );
        assert!(dock.hide.out());
    }

    #[test]
    fn popup_dismissed_on_the_root_keeps_presence_at_the_fresh_position() {
        let mut dock = magnified();
        dock.popup_pointer(Some((25., 30.)));
        assert_eq!(dock.presence_target, 1.);
        assert_eq!(dock.pointer, (25., 30.));
        dock.hide.tick(
            Instant::now() + dock.hide_delay() + Duration::from_millis(1),
            false,
            true,
        );
        assert!(!dock.hide.out());
    }
}

#[cfg(test)]
mod sections_tests {
    use super::*;
    fn item(key: &str, kind: Kind) -> Item {
        Item {
            key: key.into(),
            kind,
            label: key.into(),
            windows: vec![],
            minimized: vec![],
            signal: Default::default(),
        }
    }
    fn app(key: &str, pinned: bool) -> Item {
        item(
            key,
            Kind::App {
                id: key.into(),
                generation: 1,
                launchable: true,
                pinned,
            },
        )
    }
    fn dock(position: Position, mag: bool) -> Dock {
        let mut dock = super::hold_expiry_tests::dock();
        let mut f = (*dock.source).clone();
        f.prefs.position = position;
        f.prefs.magnification = mag;
        f.view.items = vec![
            app("p", true),
            app("r", false),
            item(
                "m",
                Kind::Minimized {
                    window: 1,
                    app: None,
                },
            ),
            item(
                "f",
                Kind::Folder {
                    uri: "file:///f".into(),
                },
            ),
            item("trash", Kind::Trash),
        ];
        f.view.normalize_sections();
        dock.source = Arc::new(f);
        dock.present_layout(dock.layout.size);
        reshape(&mut dock);
        dock
    }
    fn reshape(d: &mut Dock) {
        d.shown = d
            .layout
            .magnify(&slots(&d.frame.view), d.pointer, d.presence.value.max(0.));
    }
    fn assert_sections(d: &Dock, count: usize) {
        let v = &d.frame.view.items;
        assert!(
            v.windows(2)
                .all(|p| p[0].kind != Kind::Separator || p[1].kind != Kind::Separator)
        );
        assert_eq!(
            v.iter().filter(|i| i.kind == Kind::Separator).count(),
            count
        );
        assert_eq!(d.shown.rects.len(), v.len());
    }
    #[test]
    fn composed_previews_holds_gone_and_drops_never_leave_an_empty_section() {
        for position in [Position::Bottom, Position::Left, Position::Right] {
            for mag in [false, true] {
                let mut d = dock(position, mag);
                let n = d
                    .source
                    .view
                    .items
                    .iter()
                    .position(|i| i.key == "r")
                    .unwrap();
                let mut r = crate::reorder::Reorder::new(&d.source.view, n, (0., 0.), 64.).unwrap();
                r.into = true;
                d.reorder = Some(r.clone());
                d.present_layout(d.layout.size);
                reshape(&mut d);
                assert_sections(&d, 1);
                d.reorder = None;
                d.held = Some((r.order(), Instant::now()));
                d.present_layout(d.layout.size);
                reshape(&mut d);
                assert_sections(&d, 1);
                d.held = None;
                d.gone = Some(("f".into(), Instant::now()));
                d.present_layout(d.layout.size);
                reshape(&mut d);
                assert_sections(&d, 2);
                d.dropping = Some(crate::drops::Target::Pin(0));
                d.present_layout(d.layout.size);
                reshape(&mut d);
                assert_sections(&d, 2);
            }
        }
    }
    #[test]
    fn surviving_boundary_glides_from_its_drawn_position_on_the_icon_spring() {
        for position in [Position::Bottom, Position::Left, Position::Right] {
            let mut d = dock(position, false);
            let key = "separator:2";
            let before = d.positions();
            let start = before[key];
            let was = d.layout.size;
            let n = d
                .frame
                .view
                .items
                .iter()
                .position(|i| i.key == "r")
                .unwrap();
            let mut r = crate::reorder::Reorder::new(&d.source.view, n, (0., 0.), 64.).unwrap();
            r.into = true;
            d.reorder = Some(r);
            let shift = d.present_layout(was);
            reshape(&mut d);
            d.glide(before, was);
            let first = d.positions()[key];
            assert!(
                (first.0 - start.0 - shift.0).abs() < 0.001
                    && (first.1 - start.1 - shift.1).abs() < 0.001
            );
            assert!(d.slides.contains_key(key));
            // The glass goes with them, and what slides never leaves the surface.
            let (long, end) = (d.glass(), d.layout.glass);
            assert!(long[2] + long[3] > end[2] + end[3], "it shrinks, not jumps");
            assert_eq!(
                d.layout.size, was,
                "the surface is never resized for a slot"
            );
            assert_sections(&d, 1);
            let mut now = d.slides_at;
            for _ in 0..180 {
                now += Duration::from_secs_f64(1. / 144.);
                d.ease_slides(now);
                assert_sections(&d, 1);
            }
            assert!(!d.slides.contains_key(key));
        }
    }
}

#[cfg(test)]
mod drop_highlight_tests {
    use super::*;

    #[test]
    fn only_the_accepted_current_app_gets_a_painted_drop_highlight() {
        let mut dock = super::hold_expiry_tests::dock();
        let mut frame = (*dock.frame).clone();
        frame.view.items.truncate(1);
        frame.view.items[0].kind = Kind::App {
            id: "pdf.desktop".into(),
            generation: 7,
            launchable: true,
            pinned: true,
        };
        dock.frame = Arc::new(frame);
        dock.layout = Dock::lay(&dock.frame, dock.output_size);
        dock.shown = dock.layout.clone();
        let now = Instant::now();
        let paint = |dock: &Dock| strip_of(dock, 0, &dock.frame.view.items[0], now);
        let plain = paint(&dock);
        dock.dropping = Some(crate::drops::Target::Open {
            id: "pdf.desktop".into(),
            generation: 7,
        });
        assert_ne!(paint(&dock), plain, "accepted icon needs visible feedback");
        dock.dropping = Some(crate::drops::Target::Open {
            id: "pdf.desktop".into(),
            generation: 6,
        });
        assert_eq!(
            paint(&dock),
            plain,
            "stale generations cannot highlight a replacement"
        );
        dock.dropping = Some(crate::drops::Target::Open {
            id: "other.desktop".into(),
            generation: 7,
        });
        assert_eq!(paint(&dock), plain);
        dock.dropping = Some(crate::drops::Target::Pin(0));
        assert_eq!(
            paint(&dock),
            plain,
            "pinning never highlights an app as an open target"
        );
    }
    /// An app closed with the button still down: what was under it opens, not its neighbour.
    #[test]
    fn a_press_stays_on_its_item_when_the_list_changes() {
        let mut dock = super::hold_expiry_tests::dock();
        let without = |dock: &mut Dock, n: usize| {
            let mut frame = (*dock.frame).clone();
            frame.view.items.remove(n);
            dock.source = Arc::new(frame);
            dock.present();
        };
        (dock.pressed, dock.middle) = (Some(5), Some(1));
        without(&mut dock, 2);
        assert_eq!((dock.pressed, dock.middle), (Some(4), Some(1)));
        without(&mut dock, 4);
        assert_eq!((dock.pressed, dock.middle), (None, Some(1)));
    }
}
