// SPDX-License-Identifier: LGPL-3.0-or-later
//! Pictures in one row that scrolls across (`nk::FilmStrip`): the wheel and a
//! touchpad's sideways scroll move it, the arrows choose, and the chosen one comes to the
//! middle. It draws past its own start, up to the window's edge, so it passes under a sidebar.
use super::*;
use nk_view::{KeyInput, Radius, Space};
use std::any::TypeId;
use std::time::{Duration, Instant};

/// One picture of the strip: its raster's identifier (`Window::set_pictures`), what it is
/// called, and the glyph that stands for it while there is no raster.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Film {
    pub picture: String,
    pub name: String,
    pub icon: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FilmStrip {
    pub films: Vec<Film>,
    pub selected: Option<usize>,
    /// Each picture's side.
    pub side: f64,
    /// Reported with the index on a second click or Enter.
    pub open: Option<String>,
}

struct Glide {
    from: f64,
    to: f64,
    since: Option<Instant>,
}
#[derive(Default)]
struct Memory {
    offset: f64,
    /// The strip's width, and how far its start is from the window's.
    width: f64,
    before: f64,
    /// The first picture that shows beside what lies before the strip.
    first: usize,
    glide: Option<Glide>,
    /// What was last brought to the middle.
    shown: Option<(usize, usize)>,
    clicked: Option<(usize, Instant)>,
    revision: u64,
}
fn memory<'a>(cx: &'a mut Input<'_>) -> Option<&'a mut Memory> {
    cx.state.as_deref_mut().and_then(|s| s.downcast_mut())
}

const GAP: Space = Space::S2;
/// How long it takes to bring the chosen picture to the middle.
const GLIDE: Duration = Duration::from_millis(220);
/// The ring round the chosen picture.
pub(crate) const RING: f64 = 3.;

impl FilmStrip {
    fn step(&self, look: ComponentContext<'_>) -> f64 {
        self.side + look.tokens.spacing.px(GAP)
    }
    /// How far it can scroll: its last picture ends where the strip does.
    fn most(&self, look: ComponentContext<'_>, width: f64) -> f64 {
        let all = self.films.len() as f64 * self.step(look) - look.tokens.spacing.px(GAP);
        (all - width).max(0.)
    }
    /// The offset that leaves picture `i` in the middle.
    fn middle(&self, look: ComponentContext<'_>, width: f64, i: usize) -> f64 {
        let at = i as f64 * self.step(look) - (width - self.side) / 2.;
        at.clamp(0., self.most(look, width))
    }
    /// The pictures that show, those under what lies before the strip included.
    fn range(&self, look: ComponentContext<'_>, m: &Memory, width: f64) -> std::ops::Range<usize> {
        let step = self.step(look);
        let first = ((m.offset - m.before) / step).floor().max(0.) as usize;
        let last = ((m.offset + width) / step).ceil().max(0.) as usize;
        first.min(self.films.len())..last.min(self.films.len())
    }
    fn at(&self, cx: &mut Input<'_>, at: (f64, f64)) -> Option<usize> {
        let read = cx.context?;
        let (x, step, rect) = (at.0, self.step(read.look), read.rect);
        let x = x - rect[0] + memory(cx)?.offset;
        let i = (x / step).floor();
        (i >= 0. && x - i * step <= self.side && (i as usize) < self.films.len())
            .then_some(i as usize)
    }
    fn choose(cx: &mut Input<'_>, i: usize) {
        cx.effects.handled = true;
        cx.effects.activate = true;
        cx.effects.value = Some(Value::Index(i));
    }
    fn open(&self, cx: &mut Input<'_>, i: usize) {
        if let Some(open) = &self.open {
            Self::choose(cx, i);
            cx.effects.action = Some(open.clone());
        }
    }
    fn rebuilt(&self, cx: &mut Input<'_>) {
        let Some(read) = cx.context else { return };
        let Some(m) = memory(cx) else { return };
        m.revision += 1;
        let revision = m.revision;
        cx.effects.redraw = true;
        cx.effects.host.push(HostRequest::Rebuild {
            target: read.reply_target(TypeId::of::<Self>(), revision),
        });
    }
}

impl Component for FilmStrip {
    fn state(&self) -> Option<Box<dyn Any>> {
        Some(Box::<Memory>::default())
    }
    fn revision(&self, state: Option<&dyn Any>) -> Option<u64> {
        state?.downcast_ref::<Memory>().map(|m| m.revision)
    }
    /// The first picture that shows: what an app decodes the pictures from.
    fn value(&self, state: Option<&dyn Any>) -> Option<Value> {
        let m = state?.downcast_ref::<Memory>()?;
        Some(Value::Number(m.first as f64))
    }
    fn takes_glass(&self) -> bool {
        false
    }
    fn frame(&self, _: ComponentContext<'_>) -> FrameSpec {
        FrameSpec {
            least: (self.side, self.side + 2. * RING),
        }
    }
    fn body(&self, cx: &Build<'_>) -> Node {
        let empty = Memory::default();
        let m = (cx.state)
            .and_then(|s| s.downcast_ref::<Memory>())
            .unwrap_or(&empty);
        let width = if m.width > 0. { m.width } else { cx.width };
        let base = Node::column(cx.key("strip"), vec![])
            .height(self.side + 2. * RING)
            .grow();
        self.range(cx.look, m, width).fold(
            Node::overlay(cx.key("films"), base).grow(),
            |strip, i| {
                let film = &self.films[i];
                let picture = nk_view::Picture::new(
                    cx.key(&format!("film/{i}")),
                    film.picture.clone(),
                    "",
                    (self.side, self.side),
                )
                .corner(Corner::Token(Radius::Sm))
                .icon(film.icon.clone(), self.side / 2.);
                let x = (i as f64 * self.step(cx.look) - m.offset).round();
                strip.layer_at(x, RING, picture.into())
            },
        )
    }
    fn arrange(&self, cx: &mut Input<'_>) {
        let (now, reduced) = (cx.now, cx.reduced);
        let Some(read) = cx.context else { return };
        let Some(m) = memory(cx) else { return };
        let (width, before) = (read.rect[2], read.rect[0]);
        let was = m.offset;
        let resized = (m.width - width).abs() > 0.5 || (m.before - before).abs() > 0.5;
        (m.width, m.before) = (width, before);
        let wanted = self.selected.map(|i| (i, self.films.len()));
        if m.shown != wanted {
            let first = m.shown.is_none();
            m.shown = wanted;
            if let Some((i, _)) = wanted {
                let to = self.middle(read.look, width, i);
                if first || reduced {
                    m.offset = to;
                } else if to != m.offset {
                    m.glide = Some(Glide {
                        from: m.offset,
                        to,
                        since: None,
                    });
                }
            }
        } else if resized && let Some((i, _)) = wanted {
            m.glide = None;
            m.offset = self.middle(read.look, width, i);
        }
        if let Some(g) = &mut m.glide {
            let since = now.saturating_duration_since(*g.since.get_or_insert(now));
            let t = (since.as_secs_f64() / GLIDE.as_secs_f64()).min(1.);
            m.offset = g.from + (g.to - g.from) * (1. - (1. - t).powi(3));
            if t >= 1. {
                m.glide = None;
            }
        }
        m.offset = m.offset.clamp(0., self.most(read.look, width));
        m.first = (m.offset / self.step(read.look)) as usize;
        let moving = m.glide.is_some();
        if moving || resized || m.offset != was {
            self.rebuilt(cx);
        }
    }
    fn scroll(&self, cx: &mut Input<'_>, pixels: f64) {
        let Some(read) = cx.context else { return };
        let most = self.most(read.look, read.rect[2]);
        let Some(m) = memory(cx) else { return };
        let to = (m.offset + pixels).clamp(0., most);
        if to != m.offset {
            m.offset = to;
            m.glide = None;
            cx.effects.handled = true;
            self.rebuilt(cx);
        }
    }
    fn scroll_across(&self, cx: &mut Input<'_>, pixels: f64) {
        self.scroll(cx, pixels);
    }
    fn press(&self, cx: &mut Input<'_>, at: (f64, f64)) {
        let now = cx.now;
        let Some(i) = self.at(cx, at) else { return };
        let Some(m) = memory(cx) else { return };
        let again = m.clicked.take().is_some_and(|(j, then)| {
            i == j && now.saturating_duration_since(then) < Duration::from_millis(400)
        });
        if again && self.open.is_some() {
            return self.open(cx, i);
        }
        m.clicked = Some((i, now));
        cx.effects.focus = true;
        Self::choose(cx, i);
    }
    fn context(&self, cx: &mut Input<'_>, _: Option<usize>, at: (f64, f64)) {
        cx.effects.focus = true;
        if let Some(i) = self.at(cx, at).filter(|&i| Some(i) != self.selected) {
            Self::choose(cx, i);
        }
    }
    fn key(&self, cx: &mut Input<'_>, key: KeyInput) {
        let Some(last) = self.films.len().checked_sub(1) else {
            return;
        };
        let to = match (key, self.selected) {
            (KeyInput::Left, Some(i)) => i.saturating_sub(1),
            (KeyInput::Right, Some(i)) => (i + 1).min(last),
            (KeyInput::Home | KeyInput::LineStart, _) => 0,
            (KeyInput::End | KeyInput::LineEnd, _) => last,
            (KeyInput::Left | KeyInput::Right, None) => 0,
            (KeyInput::Activate, Some(i)) => {
                cx.effects.keyboard_focus = true;
                return self.open(cx, i);
            }
            _ => return,
        };
        cx.effects.keyboard_focus = true;
        Self::choose(cx, to);
    }
    fn request(&self, cx: &mut Input<'_>, request: Request) {
        if matches!(request, Request::Activate) {
            self.key(cx, KeyInput::Activate);
        }
    }
    /// A reader hears a list box, and the chosen picture's name as its description.
    fn semantics(&self, _: &Read<'_>, n: &mut nk_a11y::Node, _: &mut Vec<SemanticChild>) {
        n.role = nk_a11y::Role::ListBox;
        if let Some(film) = self.selected.and_then(|i| self.films.get(i)) {
            n.description = film.name.clone();
        }
    }
    fn focus_outline(&self, _: &Read<'_>) -> Option<FocusOutline> {
        // The chosen picture has its ring; the strip has no edge of its own to draw one round.
        None
    }
    fn paint(&self, cx: &mut Paint<'_>, phase: PaintPhase) {
        let Some(i) = self.selected.filter(|_| phase == PaintPhase::Over) else {
            return;
        };
        let Some(m) = cx.state.and_then(|s| s.downcast_ref::<Memory>()) else {
            return;
        };
        let look = cx.look.tokens;
        let x = cx.rect[0] + (i as f64 * self.step(cx.look) - m.offset).round();
        if x + self.side < -RING {
            return;
        }
        let ring = [
            x - RING,
            cx.rect[1],
            self.side + 2. * RING,
            self.side + 2. * RING,
        ];
        let radius = Corner::Token(Radius::Sm).of(self.side, self.side, &look.radii) + RING;
        let (accent, ink) = (cx.ink(look.look.accent), cx.ink(look.look.primary));
        let color = if cx.interaction.focus_ring {
            ink
        } else {
            accent
        };
        cx.canvas.rounded_ring(rect(&ring), radius, RING, color);
    }
}
