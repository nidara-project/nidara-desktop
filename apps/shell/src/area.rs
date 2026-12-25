// SPDX-License-Identifier: GPL-3.0-or-later
//! What a screenshot or a recording takes: an area, the screen or a window, chosen on a layer
//! over the output in use, veiled but for what is chosen, with a bar of the kit's controls. An
//! area is drawn, moved and resized with the pointer or the arrow keys, and keeps the
//! proportion chosen in the bar (free, square, widescreen, vertical) while it is. What was
//! taken last and the proportion are remembered until the shell ends. `pick` runs the layer on
//! the caller's thread and returns once it has left the screen, so what is captured next never
//! holds it. Print, the Control Center's tile and a recording all come here.
use nk::shell::prelude::*;
use nk::shell::{ShellSurfaceModel, ShellSurfaceOptions};
use nk::{Activated, Align, CursorShape, DrawingInput, Node, Padding, Space};
use nk_wayland::{
    Edges, KeyboardMode, ShellSurfaceLevel, ShellSurfacePlacement, ShellSurfaceSpec, WakeSource,
    Waker,
};
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::{Duration, Instant};

pub const NAMESPACE: &str = "nidara-capture";
const AREA: &str = "area";
const BAR: &str = "bar";
const KIND: &str = "kind";
const SHAPE: &str = "shape";
const COPY: &str = "copy";
const SAVE: &str = "save";
const RECORD: &str = "record";
const CANCEL: &str = "cancel";
const ESCAPE: u32 = 0xff1b;
const RETURN: u32 = 0xff0d;
const KEYPAD_ENTER: u32 = 0xff8d;
const LEFT: u32 = 0xff51;
const UP: u32 = 0xff52;
const RIGHT: u32 = 0xff53;
const DOWN: u32 = 0xff54;
/// How near an edge the pointer takes hold of it.
const REACH: f64 = 10.;
const HANDLE: f64 = 5.;
/// The bar's corner: round with one row, and the same with two.
const BAR_CORNER: u32 = 24;
/// The smallest box: less is a click, not an area.
const LEAST: f64 = 8.;
/// What an arrow key moves the box, and with Ctrl.
const STEP: f64 = 10.;
const FINE: f64 = 1.;

/// Width over height, and the text that names it. The order is the bar's.
const SHAPES: [(&str, Option<f64>); 4] = [
    ("shell.capture.free", None),
    ("shell.capture.square", Some(1.)),
    ("shell.capture.wide", Some(16. / 9.)),
    ("shell.capture.vertical", Some(9. / 16.)),
];
static LAST_SHAPE: AtomicUsize = AtomicUsize::new(0);

#[derive(Clone, Copy, Debug, PartialEq)]
enum Kind {
    Area,
    Screen,
    Window,
}
const KINDS: [(&str, Kind); 3] = [
    ("widget.screenshot.mode.area", Kind::Area),
    ("widget.screenshot.mode.screen", Kind::Screen),
    ("widget.screenshot.mode.window", Kind::Window),
];
static LAST_KIND: AtomicUsize = AtomicUsize::new(0);

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Purpose {
    /// `copy`: what Enter does; the bar offers both.
    Picture { copy: bool },
    /// Not of a window: it may move, and the recording would not follow it.
    Recording,
}
impl Purpose {
    fn kinds(self) -> &'static [(&'static str, Kind)] {
        match self {
            Self::Picture { .. } => &KINDS,
            Self::Recording => &KINDS[..2],
        }
    }
}
#[derive(Clone, Debug, PartialEq)]
pub struct Picked {
    pub source: Source,
    /// A window, brought forward by `pick` before the picture: another may stand over it.
    window: Option<nidara_hyalo_ipc::WindowId>,
    /// To the clipboard rather than to a file.
    pub copy: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Source {
    /// `x,y WxH` in Hyalo's global logical pixels.
    Geometry(String),
    /// An output, by its name.
    Output(String),
}

type Point = (f64, f64);

/// A window on the output, front first.
#[derive(Clone, Debug, PartialEq)]
struct Shown {
    id: nidara_hyalo_ipc::WindowId,
    /// Its whole box, title bar included, in the layer's own pixels.
    rect: nk::Rect,
    focused: bool,
}
/// `windows` as they stand on the output `name`, whose corner is `at` and whose size `room`.
/// A box reaches no further than the screen.
fn shown(
    windows: &[nidara_hyalo_ipc::WindowInfo],
    (name, at): (&str, (i32, i32)),
    room: Point,
) -> Vec<Shown> {
    use nidara_hyalo_ipc::Fullscreen;
    let mut there: Vec<_> = windows
        .iter()
        .filter(|w| w.visible && w.output == name)
        .collect();
    // What floats or fills the screen stands over the tiles; then the last one used.
    there.sort_by_key(|w| {
        let over = w.floating || w.fullscreen != Fullscreen::default();
        std::cmp::Reverse((over, w.focus_order))
    });
    let span = |low: i32, long: i32, room: f64| {
        let end = f64::from(low + long).clamp(0., room);
        let low = f64::from(low).clamp(0., room);
        (low, end - low)
    };
    there
        .into_iter()
        .filter_map(|w| {
            let (x, width) = span(w.x - at.0, w.width, room.0);
            let (y, height) = span(w.y - w.title_bar - at.1, w.height + w.title_bar, room.1);
            (width >= 1. && height >= 1.).then_some(Shown {
                id: w.id,
                rect: [x, y, width, height],
                focused: w.focused,
            })
        })
        .collect()
}

/// What the pointer has hold of.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Grip {
    /// A new box, from this corner.
    New(Point),
    /// The box, by this offset from its corner.
    Move(Point),
    /// A side or a corner: -1 left or top, 1 right or bottom, 0 not this axis.
    Edge(i8, i8),
}

/// The box and its rules, in the layer's own pixels.
#[derive(Clone, Debug, Default, PartialEq)]
struct Area {
    room: Point,
    ratio: Option<f64>,
    rect: Option<nk::Rect>,
    /// The box and the hold when the pointer went down.
    held: Option<(Grip, Option<nk::Rect>)>,
}

/// The largest box from `anchor` towards `to` with `ratio`, inside `room`. The longer of the
/// pointer's two distances decides, so the box always reaches the pointer on one axis.
fn drawn(anchor: Point, to: Point, ratio: Option<f64>, room: Point) -> nk::Rect {
    let (left, up) = (to.0 < anchor.0, to.1 < anchor.1);
    let most = (
        if left { anchor.0 } else { room.0 - anchor.0 },
        if up { anchor.1 } else { room.1 - anchor.1 },
    );
    let mut w = (to.0 - anchor.0).abs().min(most.0);
    let mut h = (to.1 - anchor.1).abs().min(most.1);
    if let Some(r) = ratio {
        w = w.max(h * r).min(most.0).min(most.1 * r);
        h = w / r;
    }
    [
        if left { anchor.0 - w } else { anchor.0 },
        if up { anchor.1 - h } else { anchor.1 },
        w,
        h,
    ]
}

impl Area {
    fn moved(&self, r: nk::Rect, x: f64, y: f64) -> nk::Rect {
        [
            x.clamp(0., (self.room.0 - r[2]).max(0.)),
            y.clamp(0., (self.room.1 - r[3]).max(0.)),
            r[2],
            r[3],
        ]
    }
    /// A box in the middle, where there is none yet.
    fn middle(&self) -> nk::Rect {
        let (w, h) = (self.room.0 * 0.5, self.room.1 * 0.5);
        self.about((self.room.0 / 2., self.room.1 / 2.), w, h)
    }
    /// A box of about `w` by `h` around `centre`, in the proportion.
    fn about(&self, centre: Point, w: f64, h: f64) -> nk::Rect {
        let (mut w, mut h) = (w, h);
        if let Some(r) = self.ratio {
            // As much screen as before, in the new proportion.
            w = (w * h * r).sqrt().min(self.room.0).min(self.room.1 * r);
            h = w / r;
        }
        self.moved([0., 0., w, h], centre.0 - w / 2., centre.1 - h / 2.)
    }
    fn set_ratio(&mut self, ratio: Option<f64>) {
        self.ratio = ratio;
        if ratio.is_some() {
            self.rect = Some(match self.rect {
                Some(r) => self.about((r[0] + r[2] / 2., r[1] + r[3] / 2.), r[2], r[3]),
                None => self.middle(),
            });
        }
    }
    fn grip_at(&self, p: Point) -> Grip {
        let Some(r) = self.rect else {
            return Grip::New(p);
        };
        let near = |at: f64, low: f64, long: f64| {
            // The nearer end, so a small box can still be made larger.
            let (a, b) = ((at - low).abs(), (at - low - long).abs());
            match a.min(b) <= REACH {
                true if a < b => -1,
                true => 1,
                false => 0,
            }
        };
        let along = |at: f64, low: f64, long: f64| at > low - REACH && at < low + long + REACH;
        if !along(p.0, r[0], r[2]) || !along(p.1, r[1], r[3]) {
            return Grip::New(p);
        }
        match (near(p.0, r[0], r[2]), near(p.1, r[1], r[3])) {
            (0, 0) => Grip::Move((p.0 - r[0], p.1 - r[1])),
            (x, y) => Grip::Edge(x, y),
        }
    }
    fn press(&mut self, p: Point) {
        self.held = Some((self.grip_at(p), self.rect));
    }
    fn drag(&mut self, p: Point) {
        let Some((grip, before)) = self.held else {
            return;
        };
        let p = (p.0.clamp(0., self.room.0), p.1.clamp(0., self.room.1));
        self.rect = match (grip, before) {
            (Grip::New(from), _) => Some(drawn(from, p, self.ratio, self.room)),
            (Grip::Move(by), Some(r)) => Some(self.moved(r, p.0 - by.0, p.1 - by.1)),
            (Grip::Edge(x, y), Some(r)) => Some(self.resized(r, (x, y), p)),
            (_, None) => None,
        };
    }
    /// `r` with one side or corner taken to `p`; the opposite one stays.
    fn resized(&self, r: nk::Rect, (x, y): (i8, i8), p: Point) -> nk::Rect {
        let anchor = (
            if x < 0 { r[0] + r[2] } else { r[0] },
            if y < 0 { r[1] + r[3] } else { r[1] },
        );
        // A side alone leaves the other axis as it was; in a proportion it follows.
        let to = match (x, y, self.ratio) {
            (0, _, None) => (r[0] + r[2], p.1),
            (_, 0, None) => (p.0, r[1] + r[3]),
            (0, _, Some(_)) => (anchor.0, p.1),
            (_, 0, Some(_)) => (p.0, anchor.1),
            _ => p,
        };
        drawn(anchor, to, self.ratio, self.room)
    }
    /// The pointer let go: a click leaves the box as it was.
    fn release(&mut self) {
        if let Some((_, before)) = self.held.take()
            && self.rect.is_some_and(|r| r[2] < LEAST || r[3] < LEAST)
        {
            self.rect = before;
        }
    }
    /// The arrow keys: the box moves, or its far corner does.
    fn nudge(&mut self, by: Point, resize: bool) {
        let Some(r) = self.rect else {
            self.rect = Some(self.middle());
            return;
        };
        self.rect = Some(if resize {
            let side = if by.0 != 0. { (1, 0) } else { (0, 1) };
            let to = (
                (r[0] + r[2] + by.0).max(r[0] + LEAST).min(self.room.0),
                (r[1] + r[3] + by.1).max(r[1] + LEAST).min(self.room.1),
            );
            self.resized(r, side, to)
        } else {
            self.moved(r, r[0] + by.0, r[1] + by.1)
        });
    }
    /// Whole pixels, the proportion as near as they allow and never past the room.
    fn whole(&self) -> Option<[i32; 4]> {
        let r = self.rect?;
        let w = r[2].round().max(1.);
        let h = self.ratio.map_or(r[3], |ratio| w / ratio).round().max(1.);
        let x = r[0].round().min(self.room.0 - w).max(0.);
        let y = r[1].round().min(self.room.1 - h).max(0.);
        Some([x as i32, y as i32, w as i32, h as i32])
    }
    fn cursor(&self, p: Point) -> CursorShape {
        match self.held.map_or_else(|| self.grip_at(p), |h| h.0) {
            Grip::New(_) => CursorShape::Crosshair,
            Grip::Move(_) => CursorShape::Move,
            Grip::Edge(0, _) => CursorShape::NsResize,
            Grip::Edge(_, 0) => CursorShape::EwResize,
            Grip::Edge(x, y) if x == y => CursorShape::NwseResize,
            Grip::Edge(..) => CursorShape::NeswResize,
        }
    }
}

/// Which output Hyalo put the layer on.
#[derive(Clone, Debug, PartialEq)]
struct Place {
    output: String,
    at: (i32, i32),
}

struct Picker {
    purpose: Purpose,
    kind: Kind,
    /// Known once the layer is on the screen, and the windows with it.
    place: Option<Place>,
    windows: Vec<Shown>,
    window: Option<nidara_hyalo_ipc::WindowId>,
    area: Area,
    shape: usize,
    pointer: Point,
    inputs: Rc<RefCell<Vec<DrawingInput>>>,
    scale: f64,
    /// The last press was on the screen, not in the bar: the arrows are the box's.
    on_screen: bool,
    /// How much of the screen's bottom the dock takes.
    dock: f64,
    close: std::sync::Arc<AtomicBool>,
    answer: Rc<RefCell<Option<Answer>>>,
}
type Answer = Result<Option<Picked>, String>;

impl Picker {
    /// What Enter does.
    fn usual(&self) -> &'static str {
        match self.purpose {
            Purpose::Picture { copy: true } => COPY,
            Purpose::Picture { copy: false } => SAVE,
            Purpose::Recording => RECORD,
        }
    }

    /// What would be taken now, in whole pixels of the layer.
    fn chosen(&self) -> Option<[i32; 4]> {
        match self.kind {
            Kind::Area => self.area.whole(),
            Kind::Screen => {
                let (w, h) = self.area.room;
                Some([0, 0, w as i32, h as i32])
            }
            Kind::Window => {
                let w = self.windows.iter().find(|w| Some(w.id) == self.window)?;
                Some(w.rect.map(|v| v.round() as i32))
            }
        }
    }

    /// The size in the picture's own pixels: what a site that asks for one means.
    fn measure(&self) -> String {
        self.chosen().map_or(String::new(), |r| {
            let px = |v: i32| (f64::from(v) * self.scale).round();
            format!("{} × {}", px(r[2]), px(r[3]))
        })
    }

    fn window_at(&self, p: Point) -> Option<nidara_hyalo_ipc::WindowId> {
        let holds =
            |r: nk::Rect| p.0 >= r[0] && p.1 >= r[1] && p.0 < r[0] + r[2] && p.1 < r[1] + r[3];
        self.windows.iter().find(|w| holds(w.rect)).map(|w| w.id)
    }

    fn cursor(&self) -> CursorShape {
        match self.kind {
            Kind::Area => self.area.cursor(self.pointer),
            Kind::Window if self.window_at(self.pointer).is_some() => CursorShape::Pointer,
            _ => CursorShape::Default,
        }
    }

    /// The layer is on the screen: where, and the windows there. The one in use is chosen.
    fn settle(&mut self) -> bool {
        if self.place.is_some() {
            return false;
        }
        let Ok(Some(layer)) = layer() else {
            return false;
        };
        let place = Place {
            output: layer.output,
            at: (layer.x, layer.y),
        };
        match nidara_hyalo_ipc::client::windows() {
            Ok(all) => {
                self.windows = shown(&all, (&place.output, place.at), self.area.room);
                self.window = self.windows.iter().find(|w| w.focused).map(|w| w.id);
            }
            Err(e) => eprintln!("nidara-shell: no windows to capture: {e}"),
        }
        self.place = Some(place);
        true
    }

    /// The hint over the screen, while nothing is chosen.
    fn hint(&self) -> Option<&'static str> {
        if self.chosen().is_some() {
            return None;
        }
        Some(match self.kind {
            Kind::Window if self.windows.is_empty() => "shell.capture.no-windows",
            Kind::Window => "shell.capture.window-hint",
            _ => "shell.capture.hint",
        })
    }

    /// `look`: over a picture, as the kit's cropper: the same veil and the same edge.
    fn view(&self, look: std::sync::Arc<nk::shell::CropperStyle>) -> Node {
        let text = crate::i18n::text;
        let inputs = self.inputs.clone();
        let area = self.kind == Kind::Area;
        let rect = if area {
            self.area.rect
        } else {
            self.chosen().map(|r| r.map(f64::from))
        };
        let corners_only = self.area.ratio.is_some();
        let cursor = self.cursor();
        let room = self.area.room;
        let screen = nk::DrawingArea::painted(AREA, text("shell.capture.area"), room, {
            move |c, f| {
                let whole = f.rect();
                let Some(r) = rect else {
                    c.rect(whole, look.veil);
                    return;
                };
                let hole = [f.origin.0 + r[0], f.origin.1 + r[1], r[2], r[3]];
                c.rect_around(as_rect(whole), as_rect(hole), 0., look.veil);
                let e = look.edge_width;
                if !area {
                    // Inside: the edge of a whole screen would lie past it.
                    let inner = [hole[0] + e, hole[1] + e, hole[2] - 2. * e, hole[3] - 2. * e];
                    c.rect_around(as_rect(hole), as_rect(inner), 0., look.edge);
                    return;
                }
                let edge = [hole[0] - e, hole[1] - e, hole[2] + 2. * e, hole[3] + 2. * e];
                c.rect_around(as_rect(edge), as_rect(hole), 0., look.edge);
                for (x, y) in [0., 0.5, 1.]
                    .iter()
                    .flat_map(|x| [0., 0.5, 1.].map(|y| (*x, y)))
                {
                    let sides = usize::from(x == 0.5) + usize::from(y == 0.5);
                    if sides == 2 || (sides == 1 && corners_only) {
                        continue;
                    }
                    let (cx, cy) = (hole[0] + x * hole[2], hole[1] + y * hole[3]);
                    let dot = [cx - HANDLE, cy - HANDLE, 2. * HANDLE, 2. * HANDLE];
                    c.rounded_rect(dot, HANDLE, look.edge);
                }
            }
        })
        .description(self.measure())
        .cursors(cursor, cursor)
        .on_input(move |input| inputs.borrow_mut().push(input));

        let some = self.chosen().is_some();
        let button = |key: &'static str, label: &str| -> Node {
            let look = if key == self.usual() {
                nk::ButtonAppearance::Default
            } else {
                nk::ButtonAppearance::Normal
            };
            nk::Button::new(key, text(label), key)
                .appearance(look)
                .enabled(some)
                .into()
        };
        let kinds = self.purpose.kinds();
        let mut row: Vec<Node> = vec![
            nk::SegmentedControl::new(
                KIND,
                text("shell.capture.kind"),
                KIND,
                kinds.iter().map(|(key, _)| text(key)).collect(),
                kinds.iter().position(|k| k.1 == self.kind).unwrap_or(0),
            )
            .into(),
            nk::Label::new("size", self.measure())
                .room(vec!["0000 × 0000".into()])
                .ink(nk::Ink::Secondary)
                .into(),
        ];
        match self.purpose {
            Purpose::Picture { .. } => {
                row.push(button(COPY, "widget.screenshot.action.copy"));
                row.push(button(SAVE, "widget.screenshot.action.save"));
            }
            Purpose::Recording => row.push(button(RECORD, "widget.screenrecord.start")),
        }
        row.push(
            nk::Button::icon(
                CANCEL,
                text("settings.native.cancel"),
                "nd-window-close",
                CANCEL,
            )
            .into(),
        );
        let mut rows: Vec<Node> = vec![];
        if area {
            // Over the row that is always there, which so stays where it is.
            rows.push(
                nk::SegmentedControl::new(
                    SHAPE,
                    text("shell.capture.shape"),
                    SHAPE,
                    SHAPES.iter().map(|(key, _)| text(key)).collect(),
                    self.shape,
                )
                .into(),
            );
        }
        rows.push(
            nk::Row::new("bar/content", row)
                .align(Align::Center)
                .gap(Space::S3)
                .into(),
        );
        let bar = nk::Frame::new(
            BAR,
            nk::Corner::Fixed(BAR_CORNER),
            nk::Column::new("bar/rows", rows)
                .align(Align::Center)
                .gap(Space::S2)
                .padding(nk::Padding::symmetric(Space::S2, Space::S3)),
        )
        .glass();
        let mut over = nk::Overlay::new("capture", screen);
        if let Some(hint) = self.hint() {
            over = over.layer(
                Align::Center,
                Align::Center,
                Padding::default(),
                nk::Label::new("hint", text(hint)),
            );
        }
        // Clear of the dock: its icons would show through the bar's glass.
        let bar: Node = bar.into();
        over.layer(
            Align::Center,
            Align::End,
            Padding::all(Space::S4),
            bar.margin_resolved(0., 0., self.dock, 0.),
        )
        .into()
    }

    fn finish(&mut self, answer: Answer) {
        self.answer.borrow_mut().get_or_insert(answer);
    }

    fn take(&mut self, action: &str) {
        let Some([x, y, width, height]) = self.chosen() else {
            return;
        };
        self.settle();
        let copy = action == COPY;
        let kind = self.kind;
        let window = self.window.filter(|_| kind == Kind::Window);
        self.finish(match &self.place {
            None => Err("the capture layer is not on the screen".into()),
            Some(p) => Ok(Some(Picked {
                source: if kind == Kind::Screen {
                    Source::Output(p.output.clone())
                } else {
                    let (left, top) = (p.at.0 + x, p.at.1 + y);
                    Source::Geometry(format!("{left},{top} {width}x{height}"))
                },
                window,
                copy,
            })),
        });
    }

    /// The window before (or after) the chosen one, for the arrow keys.
    fn step(&mut self, by: isize) {
        let count = self.windows.len() as isize;
        if count == 0 {
            return;
        }
        let now = self.windows.iter().position(|w| Some(w.id) == self.window);
        let next = now.map_or(0, |n| (n as isize + by).rem_euclid(count));
        self.window = Some(self.windows[next as usize].id);
    }
}

impl ShellSurfaceModel for Picker {
    fn content(&self, look: &nk::WindowStyle) -> Node {
        self.view(look.tokens.cropper())
    }

    fn activate(&mut self, a: Activated) -> bool {
        self.on_screen = false;
        match a.action.as_str() {
            CANCEL => self.finish(Ok(None)),
            action @ (COPY | SAVE | RECORD) => self.take(action),
            // A segment reports its control's action and its place in it.
            action => {
                let Some((control, n)) = action.split_once(':') else {
                    return true;
                };
                let n = n.parse::<usize>().unwrap_or(usize::MAX);
                if control == KIND
                    && let Some((_, kind)) = self.purpose.kinds().get(n)
                {
                    self.kind = *kind;
                    LAST_KIND.store(n, Ordering::Relaxed);
                } else if control == SHAPE
                    && let Some((_, ratio)) = SHAPES.get(n)
                {
                    self.shape = n;
                    LAST_SHAPE.store(n, Ordering::Relaxed);
                    self.area.set_ratio(*ratio);
                }
            }
        }
        true
    }

    /// What the pointer did on the screen, and whether the session let the area go.
    fn poll(&mut self) -> bool {
        if self.close.load(Ordering::SeqCst) {
            self.finish(Ok(None));
        }
        let settled = self.settle();
        let inputs = self.inputs.take();
        if inputs.is_empty() {
            return settled;
        }
        let was = (self.area.clone(), self.window, self.cursor());
        let area = self.kind == Kind::Area;
        for input in inputs {
            match input {
                DrawingInput::Hover(x, y) => self.pointer = (x, y),
                DrawingInput::Press(x, y) => {
                    self.pointer = (x, y);
                    self.on_screen = true;
                    if area {
                        self.area.press((x, y));
                    } else if self.kind == Kind::Window {
                        self.window = self.window_at((x, y)).or(self.window);
                    }
                }
                DrawingInput::Drag(x, y) => {
                    self.pointer = (x, y);
                    if area {
                        self.area.drag((x, y));
                    }
                }
                DrawingInput::Release(..) => self.area.release(),
                DrawingInput::Leave | DrawingInput::Scroll(_) => {}
            }
        }
        settled || was != (self.area.clone(), self.window, self.cursor())
    }

    fn resized(&mut self, size: (f64, f64), scale: f64) {
        (self.area.room, self.scale) = (size, scale);
    }

    fn key(&mut self, key: &nk_wayland::Key, focus: Option<&nk::Key>) -> bool {
        let by = if key.ctrl { FINE } else { STEP };
        let arrow = match key.sym {
            LEFT => Some((-by, 0.)),
            RIGHT => Some((by, 0.)),
            UP => Some((0., -by)),
            DOWN => Some((0., by)),
            _ => None,
        };
        let focus = focus.filter(|_| !self.on_screen).map(|k| k.0.as_str());
        let on_button = focus.is_some_and(|k| [COPY, SAVE, RECORD, CANCEL].contains(&k));
        match (key.sym, arrow) {
            (ESCAPE, _) => self.finish(Ok(None)),
            (RETURN | KEYPAD_ENTER, _) if !on_button => self.take(self.usual()),
            // The arrows are the box's unless a control of the bar has the keyboard.
            (_, Some(by)) if focus.is_none_or(|k| k == AREA) => match self.kind {
                Kind::Area => self.area.nudge(by, key.shift),
                Kind::Window => self.step(if by.0 + by.1 > 0. { 1 } else { -1 }),
                Kind::Screen => {}
            },
            _ => {
                self.on_screen = false;
                return false;
            }
        }
        true
    }

    fn lifted(&self) -> Option<nk::Key> {
        Some(BAR.into())
    }

    fn done(&self) -> bool {
        self.answer.borrow().is_some()
    }
}

fn as_rect(r: nk::Rect) -> nk_text::Rect {
    nk_text::Rect {
        x: r[0] as f32,
        y: r[1] as f32,
        width: r[2] as f32,
        height: r[3] as f32,
    }
}

fn layers() -> Result<Vec<nidara_hyalo_ipc::LayerInfo>, String> {
    use nidara_hyalo_ipc::{Request, Response, client};
    match client::request(&Request::Layers).map_err(|e| e.to_string())? {
        Response::Layers { layers } => Ok(layers),
        _ => Err("Hyalo did not answer with its layers".into()),
    }
}
/// The layer in Hyalo's list, while it is there.
fn layer() -> Result<Option<nidara_hyalo_ipc::LayerInfo>, String> {
    Ok(layers()?.into_iter().find(|l| l.namespace == NAMESPACE))
}
/// The height of the tallest dock, with the room its icons grow into.
fn dock() -> f64 {
    let layers = layers().unwrap_or_default();
    let docks = layers
        .iter()
        .filter(|l| l.namespace == crate::dock::NAMESPACE);
    f64::from(docks.map(|l| l.height).max().unwrap_or(0))
}
static OPEN: Mutex<Option<(std::sync::Arc<AtomicBool>, Waker)>> = Mutex::new(None);

/// Lets the area go: nothing of the shell stays over the lock screen.
pub fn dismiss() {
    if let Some((close, waker)) = &*OPEN.lock().unwrap_or_else(|p| p.into_inner()) {
        close.store(true, Ordering::SeqCst);
        let _ = waker.wake();
    }
}

/// The area the person chose, or `None` when they let it go. Blocks until then.
pub fn pick(purpose: Purpose) -> Result<Option<Picked>, String> {
    let (waker, source) = nk_wayland::wake_channel().map_err(|e| e.to_string())?;
    let close = std::sync::Arc::new(AtomicBool::new(false));
    {
        let mut open = OPEN.lock().unwrap_or_else(|p| p.into_inner());
        if open.is_some() {
            return Err("an area is being chosen already".into());
        }
        *open = Some((close.clone(), waker));
    }
    let ran = run(purpose, close, source);
    *OPEN.lock().unwrap_or_else(|p| p.into_inner()) = None;
    // Its fonts and its full-screen frames are gone, but glibc keeps what a thread freed: tens
    // of megabytes the shell would hold until it ends.
    // SAFETY: no arguments to get wrong; it may be called at any time from any thread.
    unsafe { libc::malloc_trim(0) };
    let picked = ran?;
    if let Some(picked) = &picked {
        // Hyalo has let the layer go, and drawn a frame without it.
        let until = Instant::now() + Duration::from_secs(1);
        while layer()?.is_some() && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(10));
        }
        if let Some(id) = picked.window {
            bring_forward(id);
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    Ok(picked)
}

/// Window `id` in front of the others, and done moving there.
fn bring_forward(id: nidara_hyalo_ipc::WindowId) {
    use nidara_hyalo_ipc::{Request, client};
    let focused =
        |id| client::windows().is_ok_and(|all| all.iter().any(|w| w.id == id && w.focused));
    if focused(id) {
        return;
    }
    if let Err(e) = client::handled(&Request::Do {
        command: format!("focus-window {id}"),
    }) {
        eprintln!("nidara-shell: the window was captured where it stood: {e}");
        return;
    }
    let until = Instant::now() + Duration::from_secs(1);
    while !focused(id) && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(20));
    }
    // What tells a window in use from the rest fades in.
    std::thread::sleep(Duration::from_millis(250));
}

fn run(
    purpose: Purpose,
    close: std::sync::Arc<AtomicBool>,
    source: WakeSource,
) -> Result<Option<Picked>, String> {
    let title = crate::i18n::text("shell.capture.area");
    let answer = Rc::new(RefCell::new(None));
    let shape = LAST_SHAPE.load(Ordering::Relaxed);
    let kinds = purpose.kinds();
    let kind = LAST_KIND.load(Ordering::Relaxed).min(kinds.len());
    let picker = Picker {
        purpose,
        kind: kinds.get(kind).map_or(Kind::Area, |k| k.1),
        place: None,
        windows: vec![],
        window: None,
        area: Area {
            ratio: SHAPES[shape].1,
            ..Area::default()
        },
        shape,
        pointer: (-1., -1.),
        inputs: Rc::default(),
        scale: 1.,
        on_screen: true,
        dock: dock(),
        close,
        answer: answer.clone(),
    };
    nk::shell::run_shell_surface(
        ShellSurfaceOptions {
            title: &title,
            layer: ShellSurfaceSpec {
                namespace: NAMESPACE,
                output: None,
                layer: ShellSurfaceLevel::Overlay,
                placement: ShellSurfacePlacement {
                    anchor: Edges::TOP | Edges::BOTTOM | Edges::LEFT | Edges::RIGHT,
                    size: (0, 0),
                    exclusive_zone: -1,
                    margin: [0; 4],
                    keyboard: KeyboardMode::Exclusive,
                },
            },
            dark: true,
            bus: None,
            wake: Some(source),
        },
        |_| Ok(picker),
    )?;
    // Hyalo closed it (its output went away): nothing was chosen.
    answer.take().unwrap_or(Ok(None))
}

#[cfg(test)]
mod tests {
    use super::*;

    const ROOM: Point = (1000., 600.);
    fn area(ratio: Option<f64>, rect: Option<nk::Rect>) -> Area {
        Area {
            room: ROOM,
            ratio,
            rect,
            held: None,
        }
    }
    fn dragged(a: &mut Area, from: Point, to: Point) -> nk::Rect {
        a.press(from);
        a.drag(to);
        a.release();
        a.rect.unwrap()
    }

    /// In a wide proportion a box is thinner than `LEAST`, so at the bottom edge the least it
    /// may be reaches past the room.
    #[test]
    fn a_thin_box_at_the_edge_is_resized_by_the_keys() {
        let mut a = area(Some(16. / 9.), Some([10., ROOM.1 - 4.5, 8., 4.5]));
        for by in [(-1., 0.), (1., 0.), (0., -1.), (0., 1.)] {
            a.nudge(by, true);
            let r = a.rect.unwrap();
            assert!(r[1] + r[3] <= ROOM.1 + 1e-6, "{r:?}");
        }
    }

    #[test]
    fn a_box_is_drawn_in_any_direction() {
        let mut a = area(None, None);
        assert_eq!(
            dragged(&mut a, (300., 200.), (100., 50.)),
            [100., 50., 200., 150.]
        );
    }

    #[test]
    fn a_proportion_holds_however_it_is_drawn_and_never_leaves_the_screen() {
        for (_, ratio) in SHAPES.iter().filter(|s| s.1.is_some()) {
            let r = ratio.unwrap();
            for to in [
                (990., 590.),
                (0., 0.),
                (-50., 900.),
                (700., 310.),
                (505., 20.),
            ] {
                let b = dragged(&mut area(*ratio, None), (500., 300.), to);
                assert!((b[2] / b[3] - r).abs() < 1e-6, "{b:?}");
                assert!(b[0] >= 0. && b[1] >= 0., "{b:?}");
                assert!(
                    b[0] + b[2] <= 1000. + 1e-6 && b[1] + b[3] <= 600. + 1e-6,
                    "{b:?}"
                );
            }
        }
    }

    #[test]
    fn a_square_is_square_to_the_pixel() {
        let a = area(Some(1.), Some([10.4, 20.6, 333.5, 333.5]));
        let [_, _, w, h] = a.whole().unwrap();
        assert_eq!(w, h);
        let edge = area(Some(1.), Some([700.5, 0., 299.5, 299.5]))
            .whole()
            .unwrap();
        assert!(edge[0] + edge[2] <= 1000, "{edge:?}");
    }

    #[test]
    fn the_box_moves_whole_and_stays_on_the_screen() {
        let mut a = area(None, Some([100., 100., 200., 100.]));
        assert_eq!(
            dragged(&mut a, (200., 150.), (990., 10.)),
            [800., 0., 200., 100.]
        );
    }

    #[test]
    fn a_side_moves_alone_and_a_corner_keeps_the_opposite_one() {
        let mut a = area(None, Some([100., 100., 200., 100.]));
        assert_eq!(
            dragged(&mut a, (300., 150.), (400., 400.)),
            [100., 100., 300., 100.]
        );
        assert_eq!(
            dragged(&mut a, (100., 100.), (50., 60.)),
            [50., 60., 350., 140.]
        );
        let mut wide = area(Some(16. / 9.), Some([100., 100., 320., 180.]));
        let r = dragged(&mut wide, (420., 190.), (580., 190.));
        assert_eq!([r[0], r[1]], [100., 100.]);
        assert!(
            (r[2] - 480.).abs() < 1e-6 && (r[3] - 270.).abs() < 1e-6,
            "{r:?}"
        );
    }

    #[test]
    fn a_click_leaves_the_box_as_it_was() {
        let old = Some([100., 100., 200., 100.]);
        let mut a = area(None, old);
        a.press((800., 500.));
        a.drag((801., 501.));
        a.release();
        assert_eq!(a.rect, old);
    }

    #[test]
    fn choosing_a_proportion_reshapes_the_box_where_it_is() {
        let mut a = area(None, Some([300., 200., 200., 100.]));
        a.set_ratio(Some(1.));
        let r = a.rect.unwrap();
        assert!((r[2] - r[3]).abs() < 1e-6);
        assert!((r[0] + r[2] / 2. - 400.).abs() < 1e-6);
        a.set_ratio(None);
        assert_eq!(a.rect, Some(r));
        let mut none = area(None, None);
        none.set_ratio(Some(9. / 16.));
        assert!(none.rect.is_some_and(|r| r[3] > r[2] && r[3] <= 600.));
    }

    #[test]
    fn the_keys_start_move_and_resize_it() {
        let mut a = area(None, None);
        a.nudge((STEP, 0.), false);
        assert_eq!(a.rect, Some([250., 150., 500., 300.]));
        a.nudge((STEP, 0.), false);
        a.nudge((0., -STEP), true);
        assert_eq!(a.rect, Some([260., 150., 500., 290.]));
    }

    #[test]
    fn windows_are_offered_front_first_whole_and_no_further_than_the_screen() {
        let window = |id: u64, x: i32, floating: bool, focus_order: u64| {
            serde_json::from_value::<nidara_hyalo_ipc::WindowInfo>(serde_json::json!({
                "id": id, "output": "A", "visible": true, "floating": floating,
                "focus_order": focus_order, "x": x, "y": 130, "width": 400, "height": 300,
                "title_bar": 30, "title": "", "app_id": "", "workspace": 1,
            }))
            .unwrap()
        };
        let mut elsewhere = window(9, 0, true, 99);
        elsewhere.output = "B".into();
        let mut hidden = window(8, 0, true, 98);
        hidden.visible = false;
        let all = [
            window(1, 2000, false, 50),
            window(2, 2800, true, 3),
            window(3, 1900, true, 7),
            elsewhere,
            hidden,
        ];
        let shown = shown(&all, ("A", (2000, 0)), ROOM);
        let ids: Vec<_> = shown.iter().map(|w| w.id).collect();
        assert_eq!(ids, [3, 2, 1]);
        assert_eq!(shown[0].rect, [0., 100., 300., 330.]);
        assert_eq!(shown[1].rect, [800., 100., 200., 330.]);
    }
}
