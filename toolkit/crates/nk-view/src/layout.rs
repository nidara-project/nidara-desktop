// SPDX-License-Identifier: LGPL-3.0-or-later
//! Two passes (VIEW.md §3): each node is measured under a width, keeping
//! the text layout paint will use; then it is placed. The placed rectangles feed paint,
//! hit-testing, semantics and the material, so nothing computes a position twice.
use crate::components::{ComponentContext, FrameSpec, Part};
use crate::constraint::Direction;
use crate::tokens::Spacing;
use crate::view::Place;
use crate::view::{Align, Axis, Control, Corner, Icon, Ink, Justify, Key, Kind, Node, Stack};
use nk_text::{Layout, TextBackend, TextStyle};
use std::collections::HashMap as Map;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use unicode_segmentation::UnicodeSegmentation;

/// Wide enough that a text never breaks: its natural, one-line width.
const UNBOUNDED: f32 = 100_000.;

/// A rectangle in logical pixels: x, y, width, height. Every edge is on the output's
/// device-pixel grid.
pub type Rect = [f64; 4];

/// A text's layout, as measured and as painted.
pub struct Fitted {
    /// What is drawn: the text, or its cut ending in an ellipsis.
    pub shown: String,
    pub layout: Layout,
    /// It did not fit: `shown` is its cut.
    pub cut: bool,
}
struct CachedFit {
    text: String,
    style: TextStyle,
    lines: Option<usize>,
    width: f32,
    /// Available width before a centred or end-aligned box was narrowed.
    narrowed_from: Option<f32>,
    fitted: Fitted,
}
impl CachedFit {
    fn matches(&self, text: &crate::view::Text, style: &TextStyle) -> bool {
        self.text == text.text && self.style == *style && self.lines == text.lines
    }
}
struct CachedRoom {
    samples: Vec<String>,
    style: TextStyle,
    width: f64,
}
#[derive(Default)]
struct CachedText {
    natural: Option<(String, TextStyle, f64)>,
    word: Option<(String, TextStyle, f64)>,
    fitted: Option<CachedFit>,
    room: Option<CachedRoom>,
}
impl CachedText {
    fn fit_at(
        &mut self,
        backend: &mut dyn TextBackend,
        text: &crate::view::Text,
        style: &TextStyle,
        width: f32,
        shaped: &mut usize,
    ) -> Option<&mut CachedFit> {
        let fresh = self
            .fitted
            .as_ref()
            .is_some_and(|entry| entry.matches(text, style) && entry.width == width);
        if !fresh {
            let (fitted, layouts) = fit(backend, &text.text, style, text.lines, width)?;
            *shaped += layouts;
            self.fitted = Some(CachedFit {
                text: text.text.clone(),
                style: style.clone(),
                lines: text.lines,
                width,
                narrowed_from: None,
                fitted,
            });
        }
        self.fitted.as_mut()
    }
}
/// Text layouts by key. A text keeps its layout while its string, style, line limit and width
/// are unchanged, and is dropped when its key leaves the view.
#[derive(Default)]
pub struct TextCache {
    entries: HashMap<Key, CachedText>,
    /// How many layouts were made since the cache was created (tests and the cost check).
    pub shaped: usize,
}
impl TextCache {
    /// Where the first line of the text placed under `key` sits, down from its top: the
    /// baseline a link's underline hangs from. None before it is laid out.
    pub fn baseline(&self, key: &Key) -> Option<f64> {
        let layout = &self.entries.get(key)?.fitted.as_ref()?.fitted.layout;
        layout
            .glyph_runs()
            .iter()
            .find(|run| run.line == 0)
            .and_then(|run| run.glyphs.first())
            .map(|glyph| f64::from(glyph.2))
    }
    fn natural(
        &mut self,
        backend: &mut dyn TextBackend,
        key: &Key,
        text: &str,
        style: &TextStyle,
    ) -> f64 {
        let e = self.entries.entry(key.clone()).or_default();
        if let Some((t, s, w)) = &e.natural
            && t == text
            && s == style
        {
            return *w;
        }
        let line = one_line(text);
        let shaped = backend
            .layout(&line, style, UNBOUNDED)
            .or_else(|e| match regular(style) {
                Some(r) => backend.layout(&line, &r, UNBOUNDED),
                None => Err(e),
            });
        let w = match shaped {
            Ok(l) => {
                self.shaped += 1;
                natural_width(&l)
            }
            Err(_) => 0.,
        };
        e.natural = Some((text.into(), style.clone(), w));
        w
    }
    /// How wide the longest word of a text is: a row does not make the text narrower than this
    /// while something else in it can give way. Zero for a script that breaks between any two
    /// characters.
    fn word(
        &mut self,
        backend: &mut dyn TextBackend,
        key: &Key,
        text: &str,
        style: &TextStyle,
    ) -> f64 {
        let e = self.entries.entry(key.clone()).or_default();
        if let Some((t, s, w)) = &e.word
            && t == text
            && s == style
        {
            return *w;
        }
        let words = text.split_whitespace();
        let longest = words.max_by_key(|w| w.chars().count()).unwrap_or("");
        let w = if longest.chars().any(|c| c >= '\u{2e80}') {
            0.
        } else {
            let shaped = backend.layout(longest, style, UNBOUNDED);
            shaped.map_or(0., |l| {
                self.shaped += 1;
                natural_width(&l)
            })
        };
        e.word = Some((text.into(), style.clone(), w));
        w
    }
    fn fit_text(
        &mut self,
        backend: &mut dyn TextBackend,
        key: &Key,
        text: &crate::view::Text,
        style: &TextStyle,
        width: f32,
    ) -> (Option<&Fitted>, bool) {
        let e = self.entries.entry(key.clone()).or_default();
        if e.fitted
            .as_ref()
            .is_some_and(|entry| entry.matches(text, style) && entry.narrowed_from == Some(width))
        {
            return (e.fitted.as_ref().map(|entry| &entry.fitted), false);
        }

        // Aligned text is fitted a second time in its own narrower box.
        // Remember the original constraint so a remeasurement can reuse that fit.
        let aligned = matches!(
            style.alignment,
            nk_text::Alignment::Center | nk_text::Alignment::End
        );
        let mut failed = false;
        let mut fit_width = width;
        if aligned {
            if let Some(entry) = e.fit_at(backend, text, style, width, &mut self.shaped) {
                let widest = entry
                    .fitted
                    .layout
                    .lines()
                    .iter()
                    .map(|line| line.bounds.width)
                    .fold(0., f32::max);
                fit_width = width.min(widest.ceil() + 1.);
            } else {
                failed = true;
            }
        }
        let fitted = e
            .fit_at(backend, text, style, fit_width, &mut self.shaped)
            .map(|entry| {
                entry.narrowed_from = (aligned && !failed).then_some(width);
                &entry.fitted
            });
        (fitted, failed)
    }

    /// The widest reservation sample in the label's style.
    fn room(
        &mut self,
        backend: &mut dyn TextBackend,
        key: &Key,
        text: &crate::view::Text,
        style: &TextStyle,
    ) -> (f64, bool) {
        if text.room.is_empty() {
            return (0., false);
        }
        let entry = self.entries.entry(key.clone()).or_default();
        if let Some(room) = &entry.room
            && room.samples == text.room
            && room.style == *style
        {
            return (room.width, false);
        }
        let mut width: f64 = 0.;
        let mut failed = false;
        for sample in &text.room {
            match backend.layout(sample, style, UNBOUNDED) {
                Ok(layout) => {
                    width = width.max(natural_width(&layout));
                    self.shaped += 1;
                }
                Err(_) => failed = true,
            }
        }
        if !failed {
            entry.room = Some(CachedRoom {
                samples: text.room.clone(),
                style: style.clone(),
                width,
            });
        }
        (width, failed)
    }
    pub fn get(&self, key: &Key) -> Option<&Fitted> {
        self.entries
            .get(key)
            .and_then(|e| e.fitted.as_ref())
            .map(|cached| &cached.fitted)
    }
    fn retain(&mut self, live: &std::collections::HashSet<Key>) {
        self.entries.retain(|k, _| live.contains(k));
    }
}

fn one_line(s: &str) -> String {
    s.replace(['\r', '\n'], " ")
}
fn natural_width(l: &Layout) -> f64 {
    l.lines()
        .iter()
        .map(|line| (line.bounds.x + line.bounds.width) as f64)
        .fold(0., f64::max)
}

/// The style a text falls back to when its weight has no face in the font set (no bold
/// installed, no variable font): the regular weight, as the shell's own text does
/// (`cc::lay_out`). A text is never dropped for its weight.
fn regular(style: &TextStyle) -> Option<TextStyle> {
    (style.weight != 400.).then(|| TextStyle {
        weight: 400.,
        ..style.clone()
    })
}

/// A text laid out to `width`, in its style or, failing that, in the regular weight. An
/// interface label is one line, whole. A text with a line limit wraps, and if it needs more
/// lines it is cut at a grapheme and ends in an ellipsis.
fn fit(
    backend: &mut dyn TextBackend,
    text: &str,
    style: &TextStyle,
    lines: Option<usize>,
    width: f32,
) -> Option<(Fitted, usize)> {
    fit_as(backend, text, style, lines, width)
        .or_else(|| fit_as(backend, text, &regular(style)?, lines, width))
}

fn fit_as(
    backend: &mut dyn TextBackend,
    text: &str,
    style: &TextStyle,
    lines: Option<usize>,
    width: f32,
) -> Option<(Fitted, usize)> {
    let width = width.max(1.);
    let Some(n) = lines else {
        let s = one_line(text);
        let layout = backend.layout(&s, style, UNBOUNDED).ok()?;
        let whole = Fitted {
            shown: s,
            layout,
            cut: false,
        };
        return Some((whole, 1));
    };
    if n == usize::MAX {
        let layout = backend.layout_wrapped(text, style, width).ok()?;
        return Some((
            Fitted {
                shown: text.to_owned(),
                layout,
                cut: false,
            },
            1,
        ));
    }
    let s = if n == 1 {
        one_line(text)
    } else {
        text.to_string()
    };
    let mut shaped = 1;
    let layout = backend.layout(&s, style, width).ok()?;
    if layout.lines().len() <= n && natural_width(&layout) <= width as f64 + 0.5 {
        let whole = Fitted {
            shown: s,
            layout,
            cut: false,
        };
        return Some((whole, shaped));
    }
    let cuts: Vec<usize> = s
        .grapheme_indices(true)
        .map(|(i, _)| i)
        .chain([s.len()])
        .collect();
    let candidate = |i: usize| format!("{}…", s[..cuts[i]].trim_end());
    let (mut lo, mut hi) = (0, cuts.len().saturating_sub(1));
    while lo < hi {
        let mid = (lo + hi).div_ceil(2);
        shaped += 1;
        let fits = backend
            .layout(&candidate(mid), style, width)
            .is_ok_and(|l| l.lines().len() <= n && natural_width(&l) <= width as f64 + 0.5);
        if fits {
            lo = mid;
        } else {
            hi = mid - 1;
        }
    }
    let shown = candidate(lo);
    shaped += 1;
    let layout = backend.layout(&shown, style, width).ok()?;
    let cut = Fitted {
        shown,
        layout,
        cut: true,
    };
    Some((cut, shaped))
}

/// A measured node: its size, the smallest width it can take, where its first text line's
/// centre lies below its top, and its children's measures.
#[derive(Clone)]
pub(crate) struct Measure {
    w: f64,
    h: f64,
    first_line: Option<f64>,
    children: Rc<[Measured]>,
    /// A horizontal stack with `FirstLine`: each child's offset from the top.
    cross: Vec<f64>,
    /// A row that wraps (`Stack::wrap`): each child's line, as its left and top inside the
    /// padding and the line's height.
    flow: Vec<[f64; 3]>,
    constraints: Option<Rc<[crate::constraint::Plan; 2]>>,
    /// How much height it can give up when its column runs short: its scroll regions'.
    give: f64,
}

/// A reusable intrinsic measure and the width it was measured at. Equal stacks
/// may set a different assigned width on their copy of the root measure.
#[derive(Clone)]
pub(crate) struct Measured {
    available: f64,
    intrinsic_width: f64,
    geometry: Measure,
}
impl std::ops::Deref for Measured {
    type Target = Measure;
    fn deref(&self) -> &Measure {
        &self.geometry
    }
}

#[derive(Clone, Copy)]
struct Previous<'a> {
    node: &'a Node,
    measure: &'a Measured,
}
impl<'a> Previous<'a> {
    fn child(self, index: usize) -> Option<Self> {
        Some(Self {
            node: child_at(self.node, index)?,
            measure: self.measure.children.get(index)?,
        })
    }
}

fn child_at(node: &Node, index: usize) -> Option<&Node> {
    match &node.kind {
        Kind::Stack(n) => n.children.get(index),
        Kind::Overlay(n) => match index {
            0 => Some(&n.base),
            i => n.layers.get(i - 1).map(|l| &l.child),
        },
        Kind::Constraints(g) => g.items.get(index).map(|c| &c.child),
        Kind::Grid(n) => n.cells.get(index).map(|c| &c.child),
        Kind::Control(n) if index == 0 => Some(&n.child),
        Kind::Drawing(n) if index == 0 => Some(&n.child),
        Kind::Group(n) if index == 0 => Some(&n.child),
        Kind::Frame(n) if index == 0 => Some(&n.child),
        Kind::Scroll(n) if index == 0 => Some(&n.child),
        Kind::Reveal(n) if index == 0 => Some(&n.child),
        _ => None,
    }
}

/// One text key owns one fitted layout. A malformed view with a shared key
/// retains the ordinary traversal and its last-writer behaviour.
pub(crate) fn unique_text_keys(root: &Node) -> bool {
    fn visit<'a>(node: &'a Node, seen: &mut HashSet<&'a Key>) -> bool {
        if matches!(node.kind, Kind::Text(_)) && !seen.insert(&node.key) {
            return false;
        }
        (0..)
            .map_while(|i| child_at(node, i))
            .all(|child| visit(child, seen))
    }
    visit(root, &mut HashSet::new())
}

/// One placed node, in tree order.
#[derive(Clone, Debug)]
pub struct Placed {
    pub key: Key,
    pub presentation: bool,
    pub rect: Rect,
    pub what: What,
    pub progress: Option<f64>,
    pub parent: Option<usize>,
    /// A pane over what its own surface draws: it says so (`Node::over_content`) or lies in a
    /// painted card.
    pub over: bool,
    /// The nearest pane this node lies in.
    pub pane: Option<usize>,
    /// The kind of glass it is or lies in: whose colours it takes (`Tokens::on`).
    pub glass_kind: crate::GlassKind,
    /// The group of glass it is or lies in (`Node::glass_group`).
    pub(crate) glass_group: Option<usize>,
    /// What a group of glass shows, on the group's own node.
    pub(crate) glass_change: Option<String>,
    /// The nearest control this node lies in (itself for a control).
    pub control: Option<usize>,
    /// What of it may show: the reveals it lies in, intersected. None: all of it.
    pub clip: Option<Rect>,
    /// Like clip, with room for an exterior ring at constraint edges only.
    pub(crate) focus_clip: Option<Rect>,
    /// Its content's opacity: the reveals it lies in (`transition::formation`'s content) and the
    /// panes' own opacity.
    pub alpha: f64,
    /// How formed the glass it lies in (or is) is: the reveals' progress — glass forms over the
    /// whole reveal, its content comes over the second half (#764, `appear`).
    pub formed: f64,
    /// The nearest scroll region it lies in.
    pub scroll: Option<usize>,
    /// An `nk::ListRow` (`Node::list_row`).
    pub list_row: bool,
    /// A rule (`Node::rule`).
    pub rule: bool,
    /// What its tooltip says (`Node::tooltip`).
    pub tooltip: Option<String>,
    pub tooltip_points: bool,
    /// A pane that is a notice (`Node::notice`).
    pub notice: Option<crate::Notice>,
}
impl Placed {
    /// Its rectangle as far as it shows; None when nothing of it does.
    pub fn visible(&self) -> Option<Rect> {
        match self.clip {
            None => Some(self.rect),
            Some(c) => intersect(self.rect, c),
        }
    }
}
pub fn intersect(a: Rect, b: Rect) -> Option<Rect> {
    let (x0, y0) = (a[0].max(b[0]), a[1].max(b[1]));
    let (x1, y1) = (
        (a[0] + a[2]).min(b[0] + b[2]),
        (a[1] + a[3]).min(b[1] + b[3]),
    );
    (x1 > x0 && y1 > y0).then_some([x0, y0, x1 - x0, y1 - y0])
}
#[derive(Clone, Debug)]
pub enum What {
    Stack,
    ListBox(String),
    /// A stack a reader hears as a tool bar, a split pane or a group, with its name.
    Region(crate::view::RegionRole, String, String),
    /// A frame of glass, declared to Hyalo.
    Pane(Corner),
    /// A frame without glass: its background and border painted by the view.
    Frame(Corner),
    /// A group's card: painted by the view, never glass.
    Group,
    Text {
        full: String,
        ink: Ink,
        hidden_with: Option<Key>,
    },
    Icon(Icon),
    Spacer,
    Control(Box<Control>),
    Reveal {
        progress: f64,
    },
    Drawing(Box<Part>),
    /// A scroll region: how far it is scrolled, its content's height, and the band at its
    /// top that something floats over.
    Scroll {
        offset: f64,
        content: f64,
        /// Where its content is cut.
        shows: Rect,
        floating: f64,
        follows_choice: bool,
    },
}

/// Where a node is placed from: its parent, the pane and control it lies in, its clip and
/// its opacity.
#[derive(Clone, Copy)]
struct Ctx {
    parent: Option<usize>,
    pane: Option<usize>,
    glass_kind: crate::GlassKind,
    glass_group: Option<usize>,
    control: Option<usize>,
    clip: Option<Rect>,
    focus_clip: Option<Rect>,
    alpha: f64,
    formed: f64,
    scroll: Option<usize>,
    /// Placed off the device-pixel grid (`OverlayChild::frame`).
    exact: bool,
    /// The top a scroll region's lines fade at (`Scroll::soft_top`).
    soft_top: Option<f64>,
    /// Where the page starts beside a sidebar over it, and the edge it draws up to
    /// (`Scroll::starts_in`).
    under: Option<(f64, f64)>,
}
impl Ctx {
    fn clipped(mut self, bounds: Rect, focus_bounds: Rect) -> Self {
        let clip = |outer: Option<Rect>, r: Rect| {
            Some(match outer {
                Some(parent) => intersect(parent, r).unwrap_or([r[0], r[1], 0., 0.]),
                None => r,
            })
        };
        self.clip = clip(self.clip, bounds);
        self.focus_clip = clip(self.focus_clip, focus_bounds);
        self
    }
}

impl Placed {
    pub fn part(&self) -> Option<&Part> {
        match &self.what {
            What::Control(c) => c.part.as_deref(),
            What::Drawing(p) => Some(p.as_ref()),
            _ => None,
        }
    }
}
pub struct Layouter<'a> {
    pub spacing: &'a Spacing,
    /// Each reveal's progress by key; a reveal not in it is at its `open` state.
    pub reveals: &'a Map<Key, f64>,
    /// Each scroll region's offset by key; one not in it is at the top. Clamped here.
    pub offsets: &'a Map<Key, f64>,
    pub text: &'a mut dyn TextBackend,
    pub cache: &'a mut TextCache,
    pub scale: f64,
    pub look: ComponentContext<'a>,
    /// The kit's row height (`row_floor`).
    pub row: f64,
    pub remeasured: usize,
    pub text_failed: bool,
}

impl Layouter<'_> {
    /// A node's margins, left, top, right and bottom, in pixels.
    fn margins(&self, place: &Place) -> (f64, f64, f64, f64) {
        match place.margin {
            crate::Margin::Spacing(m) => {
                let sp = self.spacing;
                (sp.of(m.left), sp.of(m.top), sp.of(m.right), sp.of(m.bottom))
            }
            crate::Margin::Resolved([top, right, bottom, left]) => (left, top, right, bottom),
        }
    }
    /// The body's Place applies to the whole control or drawing. Both axes stretch by default.
    fn body_rect(&self, place: &Place, child: &Measure, room: Rect) -> Rect {
        let (left, top, right, bottom) = self.margins(place);
        let horizontal = left + right;
        let vertical = top + bottom;
        let width = (room[2] - horizontal).max(0.);
        let height = (room[3] - vertical).max(0.);
        let (x, w) = settle(
            place.across.unwrap_or(Align::Stretch),
            room[0] + left,
            width,
            width.min(child.w - horizontal),
        );
        let (y, h) = settle(
            place.down.unwrap_or(Align::Stretch),
            room[1] + top,
            height,
            child.h - vertical,
        );
        // A body that fills the box keeps its exact origin, even off the pixel grid.
        // Return the outer box because place() removes the margins as it enters the body.
        let (x, y) = if place.is_default() {
            (x, y)
        } else {
            (self.round(x), self.round(y))
        };
        [x - left, y - top, w + horizontal, h + vertical]
    }
    fn control_frame(&self, c: &Control) -> FrameSpec {
        c.part
            .as_ref()
            .map(|p| p.component().frame(self.look))
            .unwrap_or_default()
    }
    fn preferred(&self, part: Option<&crate::Part>) -> f64 {
        part.map_or(0., |p| p.component().preferred_width(self.look))
    }
    /// Lays the view out in a `size` box at the origin; returns every node placed, in tree
    /// order. Texts whose key left the view are dropped from the cache.
    pub(crate) fn run(
        &mut self,
        root: &Node,
        bounds: Rect,
        previous: Option<(&Node, &Measured)>,
    ) -> (Vec<Placed>, Measured) {
        let previous = previous.map(|(node, measure)| Previous { node, measure });
        let m = self.measure(root, bounds[2], previous);
        let mut out = Vec::new();
        let ctx = Ctx {
            parent: None,
            pane: None,
            glass_kind: crate::GlassKind::Panel,
            glass_group: None,
            control: None,
            clip: None,
            focus_clip: None,
            alpha: 1.,
            formed: 1.,
            scroll: None,
            exact: false,
            soft_top: None,
            under: None,
        };
        self.place(root, &m, bounds, ctx, &mut out);
        let live: std::collections::HashSet<Key> = out.iter().map(|p| p.key.clone()).collect();
        self.cache.retain(&live);
        (out, m)
    }

    pub(crate) fn size_metrics(&mut self, root: &Node, width: f64) -> ((f64, f64), f64) {
        let m = self.measure(root, width, None);
        ((m.w, m.h), m.h - m.give)
    }

    fn measure_frame(
        &mut self,
        body: &Node,
        width: f64,
        (f, preferred): (FrameSpec, f64),
        previous: Option<Previous<'_>>,
    ) -> Measure {
        let c = self.measure(body, width, previous);
        let h = c.h.max(self.up(f.least.1));
        Measure {
            w: c.w.max(self.up(f.least.0.max(preferred.min(width)))),
            h,
            first_line: c.first_line.map(|v| v + (h - c.h) / 2.),
            give: if f.least == (0., 0.) { c.give } else { 0. },
            children: [c].into(),
            cross: vec![],
            flow: vec![],
            constraints: None,
        }
    }
    fn natural(&mut self, n: &Node) -> f64 {
        let w = self.natural_unbounded(n);
        let (l, _, r, _) = self.margins(&n.place);
        n.max_width.map_or(w, |m| w.min(m)) + l + r
    }
    fn natural_unbounded(&mut self, n: &Node) -> f64 {
        if let Some(w) = n.width {
            return w;
        }
        match &n.kind {
            Kind::Group(g) => self.natural(&g.child),
            Kind::Text(t) => {
                let style = t.style.of(self.look.types);
                let own = self.cache.natural(self.text, &n.key, &t.text, style);
                own.max(self.room(&n.key, t))
            }
            Kind::Icon(i) => i.size,
            Kind::Spacer => 0.,
            Kind::Frame(p) => self.natural(&p.child),
            Kind::Control(c) => self
                .natural(&c.child)
                .max(self.control_frame(c).least.0)
                .max(self.preferred(c.part.as_deref())),
            Kind::Reveal(r) => self.natural(&r.child),
            Kind::Scroll(sc) => self.natural(&sc.child),
            Kind::Overlay(o) => self.natural(&o.base),
            Kind::Constraints(g) => {
                let sizes = g
                    .items
                    .iter()
                    .map(|c| self.natural(&c.child))
                    .collect::<Vec<_>>();
                g.solve(Direction::Across, self.spacing, &sizes).minimum
            }
            Kind::Grid(g) => g.span(g.columns),
            Kind::Drawing(d) => {
                let f = d.part.component().frame(self.look);
                self.natural(&d.child)
                    .max(f.least.0)
                    .max(self.preferred(Some(&d.part)))
            }
            Kind::Placeholder(_) => 0.,
            Kind::Stack(s) => {
                let pad = self.spacing.of(s.padding.left) + self.spacing.of(s.padding.right);
                let mut ws: Vec<f64> = s.children.iter().map(|c| self.natural(c)).collect();
                if s.wrap.is_some() {
                    // As its children are placed, or the last would go on to a line of its own.
                    ws.iter_mut().for_each(|w| *w = self.up(*w));
                }
                pad + self.combine(s, &ws)
            }
        }
    }
    fn room(&mut self, key: &Key, text: &crate::view::Text) -> f64 {
        let style = text.style.of(self.look.types);
        let (width, failed) = self.cache.room(self.text, key, text, style);
        self.text_failed |= failed;
        width
    }
    fn min(&mut self, n: &Node) -> f64 {
        self.least(n, false)
    }
    /// The narrowest a node can be; with `whole`, without breaking a word or cutting a
    /// button's label.
    fn least(&mut self, n: &Node, whole: bool) -> f64 {
        let w = self.least_unbounded(n, whole);
        let (l, _, r, _) = self.margins(&n.place);
        n.max_width.map_or(w, |m| w.min(m)) + l + r
    }
    fn least_unbounded(&mut self, n: &Node, whole: bool) -> f64 {
        if let Some(w) = n.width {
            return w;
        }
        match &n.kind {
            Kind::Group(g) => self.least(&g.child, whole),
            Kind::Text(t) if whole && t.lines.is_some_and(|n| n > 1) => {
                let style = t.style.of(self.look.types);
                self.cache.word(self.text, &n.key, &t.text, style)
            }
            Kind::Text(t) if t.lines.is_some() => 0.,
            Kind::Text(_) | Kind::Icon(_) => self.natural_unbounded(n),
            Kind::Spacer => 0.,
            Kind::Drawing(d) => {
                let f = d.part.component().frame(self.look);
                self.least(&d.child, whole).max(f.least.0)
            }
            Kind::Frame(p) => self.least(&p.child, whole),
            Kind::Control(c)
                if whole
                    && c.part.as_deref().is_some_and(|p| {
                        let p = p.component();
                        p.keeps_width(self.look) && p.preferred_width(self.look) == 0.
                    }) =>
            {
                self.natural_unbounded(n)
            }
            Kind::Control(c) => self
                .least(&c.child, whole)
                .max(self.control_frame(c).least.0),
            Kind::Reveal(r) => self.least(&r.child, whole),
            Kind::Scroll(sc) => self.least(&sc.child, whole),
            Kind::Overlay(o) => self.least(&o.base, whole),
            Kind::Constraints(g) => {
                let sizes = g
                    .items
                    .iter()
                    .map(|c| self.least(&c.child, whole))
                    .collect::<Vec<_>>();
                g.solve(Direction::Across, self.spacing, &sizes).minimum
            }
            Kind::Grid(g) => g.span(g.columns),
            Kind::Placeholder(_) => 0.,
            Kind::Stack(s) => {
                let pad = self.spacing.of(s.padding.left) + self.spacing.of(s.padding.right);
                let ws: Vec<f64> = s.children.iter().map(|c| self.least(c, whole)).collect();
                if s.wrap.is_some() && s.axis == Axis::Horizontal {
                    // A row that wraps needs only room for its widest child.
                    return pad + ws.iter().copied().fold(0., f64::max);
                }
                pad + self.combine(s, &ws)
            }
        }
    }
    /// Children's widths combined along a stack's axis: summed with gaps, or the widest.
    fn combine(&self, s: &Stack, ws: &[f64]) -> f64 {
        match s.axis {
            Axis::Horizontal => {
                ws.iter().sum::<f64>() + self.spacing.of(s.gap) * ws.len().saturating_sub(1) as f64
            }
            Axis::Vertical => ws.iter().copied().fold(0., f64::max),
        }
    }

    fn measure(&mut self, n: &Node, width: f64, previous: Option<Previous<'_>>) -> Measured {
        let (ml, mt, mr, mb) = self.margins(&n.place);
        let available = n
            .width
            .unwrap_or((width - ml - mr).max(0.))
            .min(n.max_width.unwrap_or(f64::INFINITY));
        let previous = previous.filter(|p| {
            p.node.key == n.key
                && std::mem::discriminant(&p.node.kind) == std::mem::discriminant(&n.kind)
        });
        if let Some(p) = previous
            && p.measure.available == available
            && (std::ptr::eq(n, p.node) || n == p.node)
        {
            let mut cached = p.measure.clone();
            cached.geometry.w = cached.intrinsic_width;
            return cached;
        }
        self.remeasured += 1;
        let mut m = self.measure_kind(n, available, previous);
        if let Some(w) = n.width {
            m.w = self.up(w);
        }
        if let Some(h) = n.height {
            m.h = self.up(h);
            m.give = n
                .height_floor
                .map_or(0., |floor| (m.h - self.up(floor)).max(0.));
        } else if n.row_floor {
            m.h = m.h.max(self.up(self.row));
        }
        if !n.place.margin.is_none() {
            m.w += ml + mr;
            m.h += mt + mb;
            m.first_line = m.first_line.map(|f| f + mt);
        }
        Measured {
            available,
            intrinsic_width: m.w,
            geometry: m,
        }
    }

    fn measure_kind(&mut self, n: &Node, width: f64, previous: Option<Previous<'_>>) -> Measure {
        let prior = |i| previous.and_then(|p| p.child(i));
        let leaf = |w, h, first_line| Measure {
            w,
            h,
            first_line,
            children: Rc::default(),
            cross: vec![],
            flow: vec![],
            constraints: None,
            give: 0.,
        };
        match &n.kind {
            Kind::Spacer => leaf(0., 0., None),
            Kind::Icon(i) => leaf(self.up(i.size), self.up(i.size), None),
            Kind::Drawing(d) => self.measure_frame(
                &d.child,
                width,
                (
                    d.part.component().frame(self.look),
                    self.preferred(Some(&d.part)),
                ),
                prior(0),
            ),
            Kind::Text(t) => {
                let style = t.style.of(self.look.types);
                let (fitted, failed) =
                    self.cache
                        .fit_text(self.text, &n.key, t, style, width as f32);
                self.text_failed |= failed;
                let (w, h, first) = match fitted {
                    Some(f) => {
                        let size = f.layout.measured_size();
                        let line = f.layout.lines().first().map(|l| l.bounds);
                        let first = line.map(|l| (l.y + l.height / 2.) as f64);
                        // An empty label keeps its room too: a line of its style.
                        let line_height = line
                            .map_or(f64::from(style.size) * f64::from(style.line_height), |l| {
                                l.height as f64
                            });
                        let reserved = line_height * t.reserve as f64;
                        let h = (size.height as f64).max(reserved);
                        (natural_width(&f.layout).max(0.), h, first)
                    }
                    None => {
                        self.text_failed = true;
                        (0., 0., None)
                    }
                };
                // A reserved label still keeps its stable width when it fits;
                // line-limited text may give up that room under constraint.
                let w = if t.lines.is_some() {
                    w.max(self.room(&n.key, t)).min(width)
                } else {
                    w.max(self.room(&n.key, t))
                };
                leaf(self.up(w), self.up(h), first)
            }
            Kind::Group(g) => {
                let c = self.measure(&g.child, width, prior(0));
                Measure {
                    w: c.w,
                    h: c.h,
                    first_line: c.first_line,
                    give: c.give,
                    children: [c].into(),
                    cross: vec![],
                    flow: vec![],
                    constraints: None,
                }
            }
            Kind::Frame(p) => {
                let c = self.measure(&p.child, width, prior(0));
                Measure {
                    w: c.w,
                    h: c.h,
                    first_line: c.first_line,
                    give: c.give,
                    children: [c].into(),
                    cross: vec![],
                    flow: vec![],
                    constraints: None,
                }
            }
            Kind::Scroll(sc) => {
                // As tall as its content where there is room; it gives all of it up first.
                let c = self.measure(&sc.child, width, prior(0));
                Measure {
                    w: c.w,
                    h: c.h,
                    first_line: None,
                    give: c.h,
                    children: [c].into(),
                    cross: vec![],
                    flow: vec![],
                    constraints: None,
                }
            }
            Kind::Placeholder(h) => leaf(0., self.up(*h), None),
            Kind::Overlay(o) => {
                // The base gives the size; each layer is measured within it, never added.
                let base = self.measure(&o.base, width, prior(0));
                let mut children = Vec::with_capacity(o.layers.len() + 1);
                for (i, l) in o.layers.iter().enumerate() {
                    let sp = self.spacing;
                    let room =
                        (base.w.max(width) - sp.of(l.inset.left) - sp.of(l.inset.right)).max(0.);
                    let w = if let Some(f) = l.frame {
                        f[2]
                    } else if l.at.is_some() {
                        self.natural(&l.child)
                    } else if l.child.place.across.unwrap_or(l.across) == Align::Stretch {
                        room
                    } else {
                        self.natural(&l.child).min(room)
                    };
                    children.push(self.measure(&l.child, w, prior(i + 1)));
                }
                children.insert(0, base);
                Measure {
                    w: children[0].w,
                    h: children[0].h,
                    first_line: children[0].first_line,
                    give: children[0].give,
                    children: children.into(),
                    cross: vec![],
                    flow: vec![],
                    constraints: None,
                }
            }
            Kind::Reveal(r) => {
                let p = self.progress(&n.key, r.open);
                let c = self.measure(&r.child, width, prior(0));
                Measure {
                    w: c.w,
                    h: self.round(c.h * p),
                    first_line: if p >= 1. { c.first_line } else { None },
                    children: [c].into(),
                    cross: vec![],
                    flow: vec![],
                    constraints: None,
                    give: 0.,
                }
            }
            Kind::Control(ctl) => {
                let frame = (self.control_frame(ctl), self.preferred(ctl.part.as_deref()));
                self.measure_frame(&ctl.child, width, frame, prior(0))
            }

            Kind::Constraints(g) => {
                let widths = g
                    .items
                    .iter()
                    .map(|c| {
                        let w = self.natural(&c.child);
                        self.up(w)
                    })
                    .collect::<Vec<_>>();
                let x = g.solve(Direction::Across, self.spacing, &widths);
                let children = g
                    .items
                    .iter()
                    .enumerate()
                    .map(|(i, c)| self.measure(&c.child, x.interval(i, width).1, prior(i)))
                    .collect::<Vec<_>>();
                // A collapsed interval cannot show text. Its zero-width wrap
                // must not push the next row down by one line per character.
                let heights = children
                    .iter()
                    .enumerate()
                    .map(|(i, m)| {
                        if x.interval(i, width).1 == 0.
                            && matches!(g.items[i].across, crate::constraint::Rule::Between(..))
                        {
                            0.
                        } else {
                            m.h
                        }
                    })
                    .collect::<Vec<_>>();
                let y = g.solve(Direction::Down, self.spacing, &heights);
                Measure {
                    w: width,
                    h: self.up(y.minimum),
                    first_line: None,
                    children: children.into(),
                    cross: vec![],
                    flow: vec![],
                    constraints: Some(Rc::new([x, y])),
                    give: 0.,
                }
            }
            Kind::Grid(g) => {
                // Its size is its cells'; each tile is measured at the width it spans.
                let children = g
                    .cells
                    .iter()
                    .enumerate()
                    .map(|(i, c)| self.measure(&c.child, g.span(c.span.0), prior(i)))
                    .collect::<Vec<_>>();
                Measure {
                    w: g.span(g.columns),
                    h: g.span(g.rows()),
                    first_line: None,
                    children: children.into(),
                    cross: vec![],
                    flow: vec![],
                    constraints: None,
                    give: 0.,
                }
            }
            Kind::Stack(s) => self.measure_stack(s, width, previous),
        }
    }

    fn measure_stack(&mut self, s: &Stack, width: f64, previous: Option<Previous<'_>>) -> Measure {
        let prior = |i| previous.and_then(|p| p.child(i));
        let sp = self.spacing;
        let (pt, pr, pb, pl) = (
            sp.of(s.padding.top),
            sp.of(s.padding.right),
            sp.of(s.padding.bottom),
            sp.of(s.padding.left),
        );
        let gap = sp.of(s.gap);
        let inner = (width - pl - pr).max(0.);
        let gaps = gap * s.children.len().saturating_sub(1) as f64;
        match s.axis {
            Axis::Horizontal if s.wrap.is_some() => {
                // Each child at its natural width, no wider than the row; a child that would
                // pass the row's end starts a new line, `wrap` below the last.
                let line_gap = sp.of(s.wrap);
                let mut children = Vec::with_capacity(s.children.len());
                let mut flow: Vec<[f64; 3]> = Vec::with_capacity(s.children.len());
                let (mut x, mut y, mut line, mut first) = (0., 0., 0., 0);
                let mut widest = 0f64;
                for (i, c) in s.children.iter().enumerate() {
                    let w = self.natural(c).min(inner);
                    let m = self.measure(c, w, prior(i));
                    if i > first && x + gap + m.w > inner + 1e-6 {
                        for f in &mut flow[first..] {
                            f[2] = line;
                        }
                        y += line + line_gap;
                        (x, line, first) = (0., 0., i);
                    } else if i > first {
                        x += gap;
                    }
                    flow.push([x, y, 0.]);
                    x += m.w;
                    widest = widest.max(x);
                    line = line.max(m.h);
                    children.push(m);
                }
                for f in &mut flow[first..] {
                    f[2] = line;
                }
                Measure {
                    w: self.up(widest + pl + pr),
                    h: self.up(y + line + pt + pb),
                    first_line: None,
                    children: children.into(),
                    cross: vec![],
                    flow,
                    constraints: None,
                    give: 0.,
                }
            }
            Axis::Horizontal => {
                // Each child starts at its natural width; if the row is short, those that can
                // shrink give up width in proportion to how much they can give.
                let mut nat: Vec<f64> = s.children.iter().map(|c| self.natural(c)).collect();
                let min: Vec<f64> = s.children.iter().map(|c| self.min(c)).collect();
                if !s.equal && s.children.iter().any(|c| c.grow) {
                    let available = (inner - gaps).max(0.);
                    // Everything as wide as it wants to be when it all fits: only a short row
                    // keeps a control to its share. A row measured at its own natural width
                    // would otherwise cut a control that has room.
                    let short = nat.iter().sum::<f64>() > available + 1e-6;
                    for (i, c) in s.children.iter().enumerate() {
                        if short
                            && !c.grow
                            && c.width.is_none()
                            && let Some(part) = crate::components::part(c)
                        {
                            let limit = part.component().row_width_limit(available);
                            nat[i] = nat[i].min(limit.max(min[i]));
                        }
                    }
                    // A field keeps its width while the words beside it can go on to another
                    // line, so the fields of a form stay in one column: the words give way
                    // first, down to a third of it. So does a button, whose label is one line.
                    let look = self.look;
                    let field = s.children.iter().any(|c| {
                        c.width.is_none()
                            && !c.grow
                            && crate::components::part(c)
                                .is_some_and(|p| p.component().keeps_width(look))
                    });
                    if field {
                        let mut over = (nat.iter().sum::<f64>() - available).max(0.);
                        for i in (0..nat.len()).filter(|&i| s.children[i].grow) {
                            let give = (nat[i] - min[i].max(available / 3.)).clamp(0., over);
                            nat[i] -= give;
                            over -= give;
                        }
                    }
                }
                let total: f64 = nat.iter().sum::<f64>() + gaps;
                let give: f64 = nat.iter().zip(&min).map(|(n, m)| n - m).sum();
                let deficit = (total - inner).max(0.);
                let mut widths: Vec<f64> = if s.equal && !s.children.is_empty() {
                    vec![(inner - gaps).max(0.) / s.children.len() as f64; s.children.len()]
                } else {
                    nat.iter()
                        .zip(&min)
                        .map(|(n, m)| {
                            if deficit > 0. && give > 0. {
                                n - (n - m) * (deficit / give).min(1.)
                            } else {
                                *n
                            }
                        })
                        .collect()
                };
                // No word is broken, nor a button's label cut, while a neighbour has room to give.
                if deficit > 0. && !s.equal {
                    let whole = s.children.iter().map(|c| self.least(c, true));
                    let whole: Vec<f64> = whole.zip(&nat).map(|(w, n)| w.min(*n)).collect();
                    let gap = |want: fn(f64) -> f64, widths: &[f64]| -> f64 {
                        let each = whole.iter().zip(widths);
                        each.map(|(whole, w)| want(whole - w)).sum()
                    };
                    let short = gap(|d| d.max(0.), &widths);
                    let spare = gap(|d| (-d).max(0.), &widths);
                    if short > 0. && spare > 0. {
                        let given = short.min(spare);
                        for (w, whole) in widths.iter_mut().zip(&whole) {
                            let d = whole - *w;
                            *w += d * given / if d > 0. { short } else { spare };
                        }
                    }
                }
                let children: Vec<Measured> = s
                    .children
                    .iter()
                    .zip(&widths)
                    .enumerate()
                    .map(|(i, (c, w))| {
                        let mut measure = self.measure(c, *w, prior(i));
                        if s.equal {
                            measure.geometry.w = *w;
                        }
                        measure
                    })
                    .collect();
                let w = children.iter().map(|c| c.w).sum::<f64>() + gaps + pl + pr;
                let (h, cross, first_line) = if s.align == Align::FirstLine {
                    // The reference is the lowest first line; a child with text puts its
                    // first line on it, one without is centred on it.
                    let reference = children
                        .iter()
                        .filter_map(|c| c.first_line)
                        .fold(f64::NAN, f64::max);
                    if reference.is_nan() {
                        let h = children.iter().map(|c| c.h).fold(0., f64::max);
                        (h, children.iter().map(|c| (h - c.h) / 2.).collect(), None)
                    } else {
                        let ys: Vec<f64> = children
                            .iter()
                            .map(|c| reference - c.first_line.unwrap_or(c.h / 2.))
                            .collect();
                        let top = ys.iter().copied().fold(0., f64::min);
                        let ys: Vec<f64> = ys.iter().map(|y| y - top).collect();
                        let h = children
                            .iter()
                            .zip(&ys)
                            .map(|(c, y)| y + c.h)
                            .fold(0., f64::max);
                        (h, ys, Some(reference - top + pt))
                    }
                } else {
                    let h = children.iter().map(|c| c.h).fold(0., f64::max);
                    let first = children.iter().enumerate().find_map(|(i, c)| {
                        c.first_line.map(|f| {
                            pt + f
                                + match cross_align(s, &s.children[i]) {
                                    Align::Center => (h - c.h) / 2.,
                                    Align::End => h - c.h,
                                    _ => 0.,
                                }
                        })
                    });
                    (h, vec![], first)
                };
                Measure {
                    w: self.up(w),
                    h: self.up(h + pt + pb),
                    first_line,
                    children: children.into(),
                    cross,
                    flow: vec![],
                    constraints: None,
                    give: 0.,
                }
            }
            Axis::Vertical => {
                let mut children = Vec::with_capacity(s.children.len());
                for (i, c) in s.children.iter().enumerate() {
                    let w = if cross_align(s, c) == Align::Stretch {
                        inner
                    } else {
                        self.natural(c).min(inner)
                    };
                    children.push(self.measure(c, w, prior(i)));
                }
                let mut first_line = None;
                let mut y = pt;
                for c in &children {
                    if first_line.is_none() {
                        first_line = c.first_line.map(|f| y + f);
                    }
                    y += c.h + gap;
                }
                let w = children.iter().map(|c| c.w).fold(0., f64::max) + pl + pr;
                Measure {
                    // Stretched, it takes the width it is given, as placed by its parent.
                    w: if s.align == Align::Stretch {
                        width.max(self.up(w))
                    } else {
                        self.up(w)
                    },
                    h: self.up(children.iter().map(|c| c.h).sum::<f64>() + gaps + pt + pb),
                    first_line,
                    give: children.iter().map(|c| c.give).sum(),
                    children: children.into(),
                    cross: vec![],
                    flow: vec![],
                    constraints: None,
                }
            }
        }
    }

    fn progress(&self, key: &Key, open: bool) -> f64 {
        self.reveals
            .get(key)
            .copied()
            .unwrap_or(if open { 1. } else { 0. })
            .clamp(0., 1.)
    }

    /// A measured size, rounded up to whole device pixels: a node measures the same wherever
    /// it is placed, so equal cards have equal sizes, and sums of sizes stay on the grid.
    fn up(&self, v: f64) -> f64 {
        let s = self.scale.max(f64::MIN_POSITIVE);
        (v * s - 1e-6).ceil().max(0.) / s
    }
    fn round(&self, v: f64) -> f64 {
        let s = self.scale.max(f64::MIN_POSITIVE);
        (v * s).round() / s
    }

    fn snap(&self, r: Rect) -> Rect {
        let s = self.scale.max(f64::MIN_POSITIVE);
        let edge = |v: f64| (v * s).round() / s;
        let (x0, y0, x1, y1) = (edge(r[0]), edge(r[1]), edge(r[0] + r[2]), edge(r[1] + r[3]));
        [x0, y0, (x1 - x0).max(0.), (y1 - y0).max(0.)]
    }

    fn place(&mut self, n: &Node, m: &Measure, r: Rect, mut ctx: Ctx, out: &mut Vec<Placed>) {
        let r = if n.place.margin.is_none() {
            r
        } else {
            let (l, t, rt, b) = self.margins(&n.place);
            [
                r[0] + l,
                r[1] + t,
                (r[2] - l - rt).max(0.),
                (r[3] - t - b).max(0.),
            ]
        };
        let index = out.len();
        // A line leaving a soft top is gone by the time half of it is past.
        if let Some(edge) = ctx.soft_top.filter(|_| {
            matches!(
                n.kind,
                Kind::Control(_) | Kind::Text(_) | Kind::Icon(_) | Kind::Drawing(_)
            )
        }) {
            let half = (r[3] / 2.).max(1.);
            ctx.alpha *= ((r[1] + half - edge) / half).clamp(0., 1.);
            ctx.soft_top = None;
        }
        let what = match &n.kind {
            Kind::Stack(s) => match (&s.list_name, &s.region) {
                (Some(name), _) => What::ListBox(name.clone()),
                (None, Some(region)) => {
                    What::Region(region.role, region.name.clone(), region.description.clone())
                }
                (None, None) => What::Stack,
            },
            Kind::Frame(p) if p.glass => What::Pane(p.corner),
            Kind::Frame(p) => What::Frame(p.corner),
            Kind::Group(_) => What::Group,
            Kind::Text(t) => What::Text {
                full: t.text.clone(),
                ink: t.ink,
                hidden_with: t.hidden_with.clone(),
            },
            Kind::Icon(i) => What::Icon(i.clone()),
            Kind::Spacer => What::Spacer,
            Kind::Control(c) => What::Control(Box::new(Control {
                child: Box::new(Node::spacer("")),
                ..c.clone()
            })),
            Kind::Reveal(rv) => What::Reveal {
                progress: self.progress(&n.key, rv.open),
            },
            Kind::Drawing(d) => What::Drawing(d.part.clone()),
            Kind::Placeholder(_) => What::Spacer,
            Kind::Overlay(_) | Kind::Grid(_) | Kind::Constraints(_) => What::Stack,
            Kind::Scroll(s) => What::Scroll {
                offset: 0.,
                shows: r,
                content: m.children[0].h,
                floating: s.floating,
                follows_choice: s.follows_choice,
            },
        };
        let rect = if ctx.exact { r } else { self.snap(r) };
        // Glass inside a card the view paints lies over what this surface draws, whether or
        // not it says so: the card would be laid over glass left under the surface.
        let on_card = ctx.pane.is_none()
            && std::iter::successors(ctx.parent, |&i| out[i].parent)
                .any(|i| matches!(out[i].what, What::Frame(_) | What::Group));
        out.push(Placed {
            key: n.key.clone(),
            presentation: n.presentation,
            tooltip: n.tooltip.clone(),
            tooltip_points: n.tooltip_points,
            notice: match &n.kind {
                Kind::Frame(p) => p.notice.clone(),
                _ => None,
            },
            rect,
            progress: crate::components::part(n)
                .and_then(|p| p.component().target())
                .map(|t| self.reveals.get(&n.key).copied().unwrap_or(t)),
            what,
            parent: ctx.parent,
            over: matches!(&n.kind, Kind::Frame(p) if p.glass && (p.over || on_card)),
            pane: ctx.pane,
            glass_kind: match &n.kind {
                Kind::Frame(p) if p.glass => p.kind,
                _ => ctx.glass_kind,
            },
            glass_group: n.glass_group.as_ref().map(|_| index).or(ctx.glass_group),
            glass_change: n.glass_group.clone(),
            control: if matches!(n.kind, Kind::Control(_)) {
                Some(index)
            } else {
                ctx.control
            },
            clip: ctx.clip,
            focus_clip: ctx.focus_clip,
            alpha: ctx.alpha,
            formed: ctx.formed,
            scroll: ctx.scroll,
            list_row: n.list_row,
            rule: n.rule,
        });
        let mut inner = Ctx {
            parent: Some(index),
            glass_group: out[index].glass_group,
            ..ctx
        };
        match &n.kind {
            Kind::Frame(p) => {
                if p.glass {
                    inner.pane = Some(index);
                    inner.glass_kind = p.kind;
                }
                out[index].alpha *= p.opacity;
                inner.alpha *= p.opacity;
                out[index].formed *= p.opacity;
                inner.formed *= p.opacity;
                self.place(&p.child, &m.children[0], r, inner, out)
            }
            Kind::Group(g) => self.place(&g.child, &m.children[0], r, inner, out),
            Kind::Control(c) => {
                inner.control = Some(index);
                let at = self.body_rect(&c.child.place, &m.children[0], r);
                self.place(&c.child, &m.children[0], at, inner, out)
            }
            Kind::Drawing(d) => {
                let at = self.body_rect(&d.child.place, &m.children[0], r);
                self.place(&d.child, &m.children[0], at, inner, out)
            }
            Kind::Reveal(rv) => {
                // The child at its full height, top-anchored, clipped to the reveal.
                let p = self.progress(&n.key, rv.open);
                inner = inner.clipped(rect, rect);
                let (formed, content) = crate::transition::formation(p);
                inner.alpha *= content;
                inner.formed *= formed;
                let child = &m.children[0];
                self.place(&rv.child, child, [r[0], r[1], r[2], child.h], inner, out)
            }
            Kind::Scroll(sc) => {
                // The child at its full height, moved up by the offset, clipped to the region.
                let child = &m.children[0];
                let height = if sc.fill {
                    child.h.max(rect[3])
                } else {
                    child.h
                };
                let offset = self.round(
                    self.offsets
                        .get(&n.key)
                        .copied()
                        .unwrap_or(0.)
                        .clamp(0., (height - rect[3]).max(0.)),
                );
                let (floating, follows_choice) = match &n.kind {
                    Kind::Scroll(s) => (s.floating, s.follows_choice),
                    _ => (0., false),
                };
                let mut shows = rect;
                if let Some((start, edge)) = inner.under
                    && (rect[0] - start).abs() < 1.
                {
                    shows = [edge, rect[1], rect[0] + rect[2] - edge, rect[3]];
                }
                if sc.starts_in > 0. {
                    inner.under = Some((rect[0] + sc.starts_in, rect[0]));
                }
                inner = inner.clipped(shows, shows);
                out[index].what = What::Scroll {
                    offset,
                    content: height,
                    shows: inner.clip.unwrap_or(shows),
                    floating,
                    follows_choice,
                };
                inner.scroll = Some(index);
                if sc.soft_top {
                    inner.soft_top = Some(rect[1]);
                }
                self.place(
                    &sc.child,
                    child,
                    [r[0], r[1] - offset, r[2], height],
                    inner,
                    out,
                )
            }
            Kind::Overlay(o) => {
                self.place(&o.base, &m.children[0], r, inner, out);
                let sp = self.spacing;
                for (l, lm) in o.layers.iter().zip(&m.children[1..]) {
                    let (x0, x1) = (
                        r[0] + sp.of(l.inset.left),
                        r[0] + r[2] - sp.of(l.inset.right),
                    );
                    let (y0, y1) = (
                        r[1] + sp.of(l.inset.top),
                        r[1] + r[3] - sp.of(l.inset.bottom),
                    );
                    if let Some([x, y, w, h]) = l.frame {
                        let exact = Ctx {
                            exact: true,
                            ..inner
                        };
                        self.place(&l.child, lm, [r[0] + x, r[1] + y, w, h], exact, out);
                        continue;
                    }
                    let (x, w, y, h) = match l.at {
                        Some((x, y)) => (r[0] + x, lm.w, r[1] + y, lm.h),
                        None => {
                            let across = l.child.place.across.unwrap_or(l.across);
                            let down = l.child.place.down.unwrap_or(l.down);
                            let (x, w) = settle(across, x0, x1 - x0, lm.w);
                            let (y, h) = settle(down, y0, y1 - y0, lm.h);
                            (x, w, y, h)
                        }
                    };
                    self.place(&l.child, lm, [x, y, w, h], inner, out);
                }
            }
            Kind::Constraints(g) => {
                let [across, down] = m.constraints.as_deref().expect("measured constraints");
                for (i, (c, cm)) in g.items.iter().zip(m.children.iter()).enumerate() {
                    let (x, w) = across.interval(i, r[2]);
                    let (y, h) = down.interval(i, r[3]);
                    let area = [r[0] + x, r[1] + y, w, h];
                    let bounds = if inner.exact { area } else { self.snap(area) };
                    let child_ctx = inner.clipped(bounds, self.look.tokens.focus.outside(bounds));
                    self.place(&c.child, cm, area, child_ctx, out);
                }
            }
            Kind::Grid(g) => {
                for (c, cm) in g.cells.iter().zip(m.children.iter()) {
                    let (x, w) = settle(
                        c.child.place.across.unwrap_or(Align::Stretch),
                        r[0] + g.start(c.at.0),
                        g.span(c.span.0),
                        cm.w,
                    );
                    let (y, h) = settle(
                        c.child.place.down.unwrap_or(Align::Stretch),
                        r[1] + g.start(c.at.1),
                        g.span(c.span.1),
                        cm.h,
                    );
                    self.place(&c.child, cm, [x, y, w, h], inner, out);
                }
            }
            Kind::Stack(s) => {
                let mut r = r;
                if let Some(deck) = &s.deck {
                    // A page coming on show forms as a reveal's content does (§20), and a
                    // sliding deck's comes in from its side by S10, clipped to the deck.
                    let p = self.progress(&n.key, true);
                    if deck.fade {
                        let (formed, content) = crate::transition::formation(p);
                        inner.alpha *= content;
                        inner.formed *= formed;
                    }
                    let side = self
                        .reveals
                        .get(&crate::motion::slide_key(&n.key))
                        .copied()
                        .unwrap_or(0.);
                    if side != 0. {
                        inner = inner.clipped(rect, rect);
                        r[0] = self.round(
                            r[0] + side * (1. - p) * self.spacing.px(crate::tokens::Space::S10),
                        );
                    }
                }
                self.place_stack(s, m, r, inner, out)
            }
            _ => {}
        }
    }

    fn place_stack(&mut self, s: &Stack, m: &Measure, r: Rect, ctx: Ctx, out: &mut Vec<Placed>) {
        let sp = self.spacing;
        let (pt, pr, pb, pl) = (
            sp.of(s.padding.top),
            sp.of(s.padding.right),
            sp.of(s.padding.bottom),
            sp.of(s.padding.left),
        );
        let gap = sp.of(s.gap);
        let inner = [
            r[0] + pl,
            r[1] + pt,
            (r[2] - pl - pr).max(0.),
            (r[3] - pt - pb).max(0.),
        ];
        if !m.flow.is_empty() {
            // A row that wraps: each child where its line put it, on the line by its own
            // alignment down (the stack's by default), at its measured width.
            for ((c, cm), f) in s.children.iter().zip(m.children.iter()).zip(&m.flow) {
                let (y, h) = settle(cross_align(s, c), inner[1] + f[1], f[2], cm.h);
                let w = cm.w.min(inner[2]);
                self.place(c, cm, [inner[0] + f[0], y, w, h], ctx, out);
            }
            return;
        }
        let horizontal = s.axis == Axis::Horizontal;
        let (main, cross) = if horizontal {
            (inner[2], inner[3])
        } else {
            (inner[3], inner[2])
        };
        let mut sizes: Vec<f64> = m
            .children
            .iter()
            .map(|c| if horizontal { c.w } else { c.h })
            .collect();
        let mut used = sizes.iter().sum::<f64>() + gap * sizes.len().saturating_sub(1) as f64;
        // A column that runs short takes the height from its scroll regions, each in
        // proportion to what it can give.
        let give: f64 = m.children.iter().map(|c| c.give).sum();
        if !horizontal && used > main && give > 0. {
            let take = (used - main).min(give);
            for (size, c) in sizes.iter_mut().zip(m.children.iter()) {
                *size -= c.give * take / give;
            }
            used -= take;
        }
        let left = (main - used).max(0.);
        let spacers = s
            .children
            .iter()
            .filter(|c| matches!(c.kind, Kind::Spacer))
            .count();
        let growers = s.children.iter().filter(|c| c.grow).count();
        let mut extra = vec![0.; sizes.len()];
        let mut start = 0.;
        if left > 0. {
            if let Some([a, b]) = s.center_gaps
                && a < b
                && b < sizes.len()
            {
                // Balance the occupied ends, including gaps. If the wider end
                // reaches the middle, give it priority over exact centring.
                let start_width = sizes[..a].iter().sum::<f64>() + gap * a as f64;
                let end_width =
                    sizes[b + 1..].iter().sum::<f64>() + gap * (sizes.len() - b - 1) as f64;
                extra[a] = ((left + end_width - start_width) / 2.).clamp(0., left);
                extra[b] = left - extra[a];
            } else if spacers > 0 {
                for (i, c) in s.children.iter().enumerate() {
                    if matches!(c.kind, Kind::Spacer) {
                        extra[i] = left / spacers as f64;
                    }
                }
            } else if growers > 0 {
                for (i, c) in s.children.iter().enumerate() {
                    if c.grow {
                        extra[i] = left / growers as f64;
                    }
                }
            } else {
                start = match s.justify {
                    Justify::Start => 0.,
                    Justify::Center => left / 2.,
                    Justify::End => left,
                };
            }
        }
        let mut at = start;
        for (i, (c, cm)) in s.children.iter().zip(m.children.iter()).enumerate() {
            let len = sizes[i] + extra[i];
            let size = if horizontal { cm.h } else { cm.w };
            let (offset, across) = match (horizontal, cross_align(s, c), c.max_width) {
                (true, Align::FirstLine, _) => (m.cross.get(i).copied().unwrap_or(0.), size),
                // Match the width used for wrapping during measurement.
                (false, Align::Stretch, Some(limit)) => {
                    settle(Align::Center, 0., cross, cross.min(limit))
                }
                (_, align, _) => settle(align, 0., cross, size),
            };
            let rect = if horizontal {
                [inner[0] + at, inner[1] + offset, len, across]
            } else {
                [inner[0] + offset, inner[1] + at, across, len]
            };
            self.place(c, cm, rect, ctx, out);
            at += len + gap;
        }
    }
}

/// Where something `size` long goes along one axis of the room `lo .. lo + room` its parent
/// gives it (VIEW.md "One placement"). Every node is placed by this one rule: in a stack, over
/// an overlay's base, in a grid's cells and in a control's box. `FirstLine` is `Start` here; a
/// row with it moves each child to the reference line itself.
pub(crate) fn settle(align: Align, lo: f64, room: f64, size: f64) -> (f64, f64) {
    match align {
        Align::Stretch => (lo, room.max(0.)),
        Align::Center => (lo + (room - size) / 2., size),
        Align::End => (lo + room - size, size),
        Align::Start | Align::FirstLine => (lo, size),
    }
}

/// A node's cross-axis alignment in a stack: its own, else the stack's.
fn cross_align(s: &Stack, child: &Node) -> Align {
    match s.axis {
        Axis::Horizontal => child.place.down.unwrap_or(s.align),
        // A labelled button keeps its own width in a column that stretches the rest, as a
        // `Gtk.Button` with `halign: start` and SwiftUI's `Button` do: a button as wide as
        // the page reads as a bar, not as a control. A column that centres or ends its
        // children places it so too.
        Axis::Vertical => child.place.across.unwrap_or(match s.align {
            Align::Stretch if labelled_button(child) => Align::Start,
            align => align,
        }),
    }
}

fn labelled_button(n: &Node) -> bool {
    matches!(&n.kind, Kind::Control(c) if matches!(c.part.as_deref(), Some(Part::Button(_))))
}

/// The first line's centre of a placed text, for checks: its layout's first line, in the
/// text's rect.
pub fn first_line_centre(cache: &TextCache, p: &Placed) -> Option<f64> {
    let f = cache.get(&p.key)?;
    let l = f.layout.lines().first()?;
    Some(p.rect[1] + (l.bounds.y + l.bounds.height / 2.) as f64)
}

/// Minimum vertical offset needed to expose a content-space extent. Oversized items
/// align their leading edge. Callers validate finite input and clamp to content bounds.
/// `reveal_offset` in a region whose top `floating` lies under something else.
pub(crate) fn reveal_under(
    offset: f64,
    viewport: f64,
    floating: f64,
    top: f64,
    height: f64,
) -> f64 {
    let f = floating.min(viewport);
    reveal_offset(offset + f, viewport - f, top, height) - f
}
pub(crate) fn reveal_offset(offset: f64, viewport: f64, top: f64, height: f64) -> f64 {
    if top < offset || height > viewport {
        top
    } else if top + height > offset + viewport {
        top + height - viewport
    } else {
        offset
    }
}
