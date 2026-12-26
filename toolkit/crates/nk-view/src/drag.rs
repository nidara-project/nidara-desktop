// SPDX-License-Identifier: LGPL-3.0-or-later
//! Dragging out of a window and dropping on it. The window finds what the pointer took hold of
//! and what it is over, draws both, and scrolls what is under it near its edges; the app says
//! what is carried and what is done with what is let go (`WindowModel::drag`, `drop_over` and
//! `dropped`). Another app gets and gives the same.
use super::*;
use crate::{Align, Image, Label, Padding, Row, Space};
pub use nk_wayland::DropAction;
use nk_wayland::{DragIcon, PointerModifiers};

/// How far the pointer goes with the button held before it is a drag.
const SLOP: f64 = 6.;
/// Where the picture starts from the pointer, so that what is under it still shows.
const APART: i32 = 12;
/// How near an edge of what scrolls it starts to, and the most it goes in a turn.
const EDGE: f64 = 36.;
const FASTEST: f64 = 14.;

/// What a drag carries: its data, in each type it can be read as, and how it looks.
pub struct Carried {
    offers: Vec<(String, Vec<u8>)>,
    movable: bool,
    words: String,
    icon: Option<Image>,
}
impl Carried {
    /// `words` go with the pointer: a file's name, "3 notes".
    pub fn new(words: impl Into<String>) -> Self {
        Self {
            offers: vec![],
            movable: false,
            words: words.into(),
            icon: None,
        }
    }
    /// It can be read as `mime` (`text/uri-list`, `text/plain;charset=utf-8`). The first one
    /// says it best.
    pub fn offer(mut self, mime: impl Into<String>, data: impl Into<Vec<u8>>) -> Self {
        self.offers.push((mime.into(), data.into()));
        self
    }
    /// Whoever takes it may move it from where it is, not only copy it.
    pub fn movable(mut self) -> Self {
        self.movable = true;
        self
    }
    pub fn icon(mut self, icon: Image) -> Self {
        self.icon = Some(icon);
        self
    }
    /// What it carries read as `mime`.
    pub fn data(&self, mime: &str) -> Option<&[u8]> {
        self.offers
            .iter()
            .find(|(m, _)| m == mime)
            .map(|(_, d)| d.as_slice())
    }
    fn node(&self) -> crate::Node {
        let words = Label::new("drag/words", self.words.clone()).lines(1);
        let mut parts: Vec<crate::Node> = vec![];
        parts.extend(self.icon.clone().map(Into::into));
        parts.push(words.into());
        Row::new("drag", parts)
            .gap(Space::S2)
            .align(Align::Center)
            .padding(Padding::symmetric(Space::S2, Space::S3))
            .into()
    }
}

/// What is being dragged over the window, from it or from another app.
pub struct Over<'a> {
    mimes: &'a [String],
    own: Option<&'a Carried>,
    /// The person holds Control: they want a copy.
    pub copy: bool,
}
impl<'a> Over<'a> {
    /// `carried` over the window it comes from, for an app's own tests.
    pub fn of(carried: &'a Carried, copy: bool) -> Self {
        Self {
            mimes: &[],
            own: Some(carried),
            copy,
        }
    }
    pub fn offers(&self, mime: &str) -> bool {
        self.mimes.iter().any(|m| m == mime) || self.data(mime).is_some()
    }
    /// What it carries, where the drag started in this window; what comes from elsewhere is
    /// only read once dropped.
    pub fn data(&self, mime: &str) -> Option<&[u8]> {
        self.own?.data(mime)
    }
}

/// What letting go would do: read it as `mime`, and copy it or move it here.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Take {
    pub mime: String,
    pub action: DropAction,
}
impl Take {
    pub fn copy(mime: impl Into<String>) -> Self {
        Self {
            mime: mime.into(),
            action: DropAction::Copy,
        }
    }
    /// Moved, or copied where whoever drags it does not let it go.
    pub fn moving(mime: impl Into<String>) -> Self {
        Self {
            mime: mime.into(),
            action: DropAction::Move,
        }
    }
}

/// What was let go over the window.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Dropped {
    pub mime: String,
    pub data: Vec<u8>,
    pub action: DropAction,
}

struct Held {
    from: Activated,
    at: (f64, f64),
    serial: u32,
    asked: bool,
}
struct Hovering {
    mimes: Vec<String>,
    at: (f64, f64),
    /// What is there, and the view and the control drawn for it.
    on: Option<(Activated, ViewId, Key)>,
    copy: bool,
    /// The app has not said yet what it would do there.
    asked: bool,
}
#[derive(Default)]
pub(super) struct DragState {
    held: Option<Held>,
    own: Option<Carried>,
    over: Option<Hovering>,
    dropped: Option<(Activated, Dropped)>,
}

impl Window {
    /// What the pointer has taken hold of and pulled, once, as a press on it reports it (a
    /// list's row: the list's key and the row's index). Answer with `start_drag`.
    pub fn drag_asked(&self) -> Option<&Activated> {
        let held = self.drags.held.as_ref()?;
        held.asked.then_some(&held.from)
    }

    /// Starts the drag asked for, or none. The press is over for what was under it.
    pub fn start_drag(&mut self, carried: Option<Carried>, window: &mut Surface) {
        let Some(held) = self.drags.held.take() else {
            return;
        };
        let Some(carried) = carried.filter(|c| !c.offers.is_empty()) else {
            return;
        };
        let picture = self.drag_picture(&carried);
        let offers = carried.offers.clone();
        match window.start_drag(held.serial, offers, carried.movable, picture) {
            Ok(()) => {
                self.view_state(self.page_view).let_go();
                self.drags.own = Some(carried);
                self.paint_dirty = true;
            }
            Err(e) => crate::diagnostics::warning(format!("a drag did not start: {e:?}")),
        }
    }

    /// What a drag is over and has not been answered for: what a press there reports, or an
    /// empty key where there is nothing, and what is dragged. Answer with `answer_drop`.
    pub fn drop_asked(&self) -> Option<(&Activated, Over<'_>)> {
        let over = self.drags.over.as_ref().filter(|o| o.asked)?;
        let (on, ..) = over.on.as_ref()?;
        let told = Over {
            mimes: &over.mimes,
            own: self.drags.own.as_ref(),
            copy: over.copy,
        };
        Some((on, told))
    }

    pub fn answer_drop(&mut self, take: Option<Take>, window: &mut Surface) {
        let Some(over) = &mut self.drags.over else {
            return;
        };
        over.asked = false;
        let wanted = take.as_ref().filter(|t| over.mimes.contains(&t.mime));
        let mime = wanted.map(|t| t.mime.as_str());
        let action = wanted.map_or(DropAction::Copy, |t| t.action);
        let taken = window.accept_drop_as(mime, action).is_some();
        let on = over.on.clone().filter(|_| taken);
        self.show_drop(on.map(|(_, view, key)| (view, key)));
    }

    /// What has been let go over the window, once, and on what.
    pub fn take_dropped(&mut self) -> Option<(Activated, Dropped)> {
        self.drags.dropped.take()
    }

    /// The control what is dragged would be let go on is outlined.
    fn show_drop(&mut self, on: Option<(ViewId, Key)>) {
        for view in [self.page_view, self.band_view] {
            let key = on.as_ref().filter(|(v, _)| *v == view).map(|(_, k)| k);
            if self.view_state(view).set_drop_on(key) {
                self.dirty_view(view);
            }
        }
    }

    fn drop_spot(&self, p: (f64, f64)) -> Option<(Activated, ViewId, Key)> {
        let find = |view: ViewId| {
            let (on, key) = self.views.view(view).state().pressable(p)?;
            Some((on, view, key))
        };
        if self.has_band()
            && let Some(found) = find(self.band_view)
        {
            return Some(found);
        }
        // Over the header where it has nothing, what it covers is not what is meant.
        if self.has_band() && p.1 < self.look.frame.band {
            return None;
        }
        let nothing = Activated {
            key: "".into(),
            action: String::new(),
            value: None,
        };
        find(self.page_view).or(Some((nothing, self.page_view, "".into())))
    }

    fn drag_over(&mut self, at: (f64, f64), copy: bool) {
        let on = self.drop_spot(at);
        let Some(over) = &mut self.drags.over else {
            return;
        };
        over.at = at;
        if over.on == on && over.copy == copy {
            return;
        }
        // Nowhere to ask about: refused here and now.
        over.asked = on.is_some();
        (over.on, over.copy) = (on, copy);
        if !over.asked {
            self.show_drop(None);
        }
    }

    /// Whether `event` was a drag's.
    pub(super) fn drag_event(&mut self, event: &Event, window: &mut Surface) -> bool {
        let copy = |window: &Surface| {
            let PointerModifiers { ctrl, .. } = window.held_modifiers();
            ctrl
        };
        match event {
            Event::Motion(x, y) => {
                if let Some(held) = &mut self.drags.held {
                    let (dx, dy) = (x - held.at.0, y - held.at.1);
                    held.asked |= dx.hypot(dy) > SLOP;
                }
                return false;
            }
            Event::Button { .. } | Event::PointerLeave | Event::Focus(false) => {
                self.drags.held = None;
                return false;
            }
            Event::DragEnter { x, y, mimes } => {
                self.drags.over = Some(Hovering {
                    mimes: mimes.clone(),
                    at: (*x, *y),
                    on: None,
                    copy: false,
                    asked: false,
                });
                self.drag_over((*x, *y), copy(window));
            }
            Event::DragMotion(x, y) => self.drag_over((*x, *y), copy(window)),
            Event::Modifiers => {
                if let Some(at) = self.drags.over.as_ref().map(|o| o.at) {
                    self.drag_over(at, copy(window));
                }
                return false;
            }
            Event::DragLeave => {
                self.drags.over = None;
                self.show_drop(None);
            }
            Event::Drop {
                mime, data, action, ..
            } => {
                let over = self.drags.over.take();
                self.drags.dropped = over.and_then(|o| o.on).map(|(on, ..)| {
                    let (mime, data) = (mime.clone(), data.clone());
                    let action = *action;
                    (on, Dropped { mime, data, action })
                });
                self.show_drop(None);
            }
            Event::DragEnded { .. } => self.drags.own = None,
            _ => return false,
        }
        if !matches!(event, Event::DragEnded { .. })
            && self.drags.over.as_ref().is_some_and(|o| o.on.is_none())
        {
            window.accept_drop(None);
        }
        true
    }

    /// A press on the page may be the start of a drag.
    pub(super) fn drag_press(&mut self, serial: u32) {
        let Some(p) = self.pointer else { return };
        let state = self.views.view(self.page_view).state();
        if self.views.pressed() != Some(self.page_view) || state.captured().is_some() {
            return;
        }
        if let Some((from, _)) = state.pressable(p) {
            self.drags.held = Some(Held {
                from,
                at: p,
                serial,
                asked: false,
            });
        }
    }

    /// Whether what a drag is over scrolls now, near an edge.
    pub(super) fn drag_scrolls(&self) -> bool {
        self.drag_pull() != 0.
    }
    fn drag_pull(&self) -> f64 {
        let Some(over) = &self.drags.over else {
            return 0.;
        };
        if self.has_band() && over.at.1 < self.look.frame.band {
            return 0.;
        }
        let state = self.views.view(self.page_view).state();
        let Some((top, bottom)) = state.scrolls_between(over.at) else {
            return 0.;
        };
        let top = if self.has_band() {
            top.max(self.look.frame.band)
        } else {
            top
        };
        pull(over.at.1, top, bottom)
    }
    pub(super) fn drag_turn(&mut self) {
        let (pull, at) = (self.drag_pull(), self.drags.over.as_ref().map(|o| o.at));
        let Some(at) = at.filter(|_| pull != 0.) else {
            return;
        };
        let page = self.view_state(self.page_view);
        page.pointer_motion(at.0, at.1);
        let moved = page.scroll(ScrollBy::Pixels(pull));
        page.pointer_leave();
        if moved {
            self.paint_dirty = true;
            let copy = self.drags.over.as_ref().is_some_and(|o| o.copy);
            self.drag_over(at, copy);
        }
    }

    fn drag_picture(&mut self, carried: &Carried) -> Option<DragIcon> {
        let (scale, node) = (self.scale.max(1.), carried.node());
        let look = self.look.tokens.with_types(&self.look.types);
        let (text, now) = (&mut *self.text, Instant::now());
        let mut state = ViewState::new(0);
        state.layout_in(&node, [0., 0., 280., 1.], scale, look, text, now);
        let (w, h) = state.natural_size(text);
        let (w, h) = (w.clamp(1., 280.).ceil(), h.clamp(1., 120.).ceil());
        state.layout_in(&node, [0., 0., w, h], scale, look, text, now);
        let px = |v: f64| (v * scale).round() as u16;
        let mut canvas = nk_render::Canvas::new(px(w), px(h), scale);
        let whole = nk_text::Rect {
            x: 0.,
            y: 0.,
            width: w as f32,
            height: h as f32,
        };
        let radius = crate::Corner::Token(crate::Radius::Md).of(w, h, &look.tokens.radii);
        let ink = look.tokens.look.primary;
        // Whole: what it passes over is not read through it.
        let ground = look.tokens.dropdown.menu.background.with_alpha(1.);
        canvas.rounded_rect(whole, radius, ground);
        canvas.rounded_ring(whole, radius, 1., ink.with_alpha(0.16));
        if let Err(e) = state.paint_with_glyphs(&mut canvas, look, &mut self.glyphs, None, false) {
            crate::diagnostics::warning(format!("a drag's picture: {e}"));
            return None;
        }
        Some(DragIcon {
            pixel_width: px(w),
            pixel_height: px(h),
            width: w as u32,
            height: h as u32,
            hotspot: (-APART, -APART),
            pixels: canvas.finish(),
        })
    }
}

/// How far to scroll in a turn with the pointer at `y`: faster the nearer the edge.
fn pull(y: f64, top: f64, bottom: f64) -> f64 {
    let edge = EDGE.min((bottom - top) / 4.);
    if edge <= 0. || y < top || y > bottom {
        return 0.;
    }
    let near = |d: f64| ((edge - d) / edge).max(0.) * FASTEST;
    near(bottom - y) - near(y - top)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_scrolls_near_an_edge_and_faster_the_nearer() {
        assert_eq!(pull(200., 0., 400.), 0.);
        assert!(pull(390., 0., 400.) > pull(370., 0., 400.));
        assert!(pull(370., 0., 400.) > 0.);
        assert!(pull(5., 0., 400.) < 0.);
        assert_eq!(pull(-3., 0., 400.), 0.);
    }
}
