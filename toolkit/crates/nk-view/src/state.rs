// SPDX-License-Identifier: LGPL-3.0-or-later
//! The interaction state the toolkit derives (VIEW.md §4): hover, press and focus, kept by key
//! across rebuilds; the panes and state regions a frame declares to Hyalo, within its budget;
//! the semantics; and the content paint (texts, icons, the focus ring, and the D5 washes).
use crate::components::{
    Capture, ComponentContext, HostRequest, Input, Interaction, ListSpec, Membership, Outcome,
    Paint, PaintPhase, Read, ReplyTarget, Request, SemanticChild, StateStore, Value,
};
use crate::layout::{Layouter, Measured, Placed, Rect, TextCache, What, unique_text_keys};
use crate::motion::{MotionState, SWIPE_CLAIM};
use crate::scrollbar::{BarGeometry, ScrollBar};
use crate::tokens::Tokens;
use crate::view::{FixedState, Key, Node, Role};
use nk_a11y::{Action, Bounds, NodeId, Tree};
use nk_render::Canvas;
use nk_wayland::{Group, MaterialRect, Pane, Shadow, StateRegion, Tone};
use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};

/// A placed component's countdown (`Component::timer`).
#[derive(Clone, Debug)]
struct Countdown {
    id: String,
    action: String,
    after: Duration,
    deadline: Option<Instant>,
}

/// What the surface receives when a control is activated, by pointer or keyboard.
#[derive(Clone, Debug, PartialEq)]
pub struct Activated {
    pub key: Key,
    pub action: String,
    pub value: Option<Value>,
}

impl Activated {
    /// Which of an app's own actions this is ([`actions!`](crate::actions)).
    pub fn of<A: AppAction>(&self) -> Option<A> {
        A::ALL.iter().copied().find(|a| a.name() == self.action)
    }
    /// The text it carries: what was typed, or the key that was chosen.
    pub fn text(&self) -> Option<&str> {
        match &self.value {
            Some(Value::Text(t)) => Some(t),
            _ => None,
        }
    }
    /// The place it carries: which of several was chosen.
    pub fn index(&self) -> Option<usize> {
        match self.value {
            Some(Value::Index(i)) => Some(i),
            _ => None,
        }
    }
}

/// An app's own actions, each with the fixed name that its menus, its shortcuts, a test and an
/// agent call it by. [`actions!`](crate::actions) writes it.
pub trait AppAction: Copy + 'static {
    const ALL: &'static [Self];
    fn name(self) -> &'static str;
}
/// Names an app's actions once, as an enum that every piece takes where it asks for an action:
///
/// ```
/// nk_view::actions! {
///     enum Do { New = "new", Filter = "filter" }
/// }
/// let button = nk_view::Button::new("new", "New note", Do::New);
/// let pressed = nk_view::Activated { key: "new".into(), action: "new".into(), value: None };
/// assert!(matches!(pressed.of(), Some(Do::New)));
/// ```
#[macro_export]
macro_rules! actions {
    ($(#[$m:meta])* $v:vis enum $name:ident { $($(#[$am:meta])* $action:ident = $id:literal),* $(,)? }) => {
        $(#[$m])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        $v enum $name { $($(#[$am])* $action),* }
        impl $crate::AppAction for $name {
            const ALL: &'static [Self] = &[$(Self::$action),*];
            fn name(self) -> &'static str {
                match self { $(Self::$action => $id),* }
            }
        }
        impl From<$name> for String {
            fn from(action: $name) -> String {
                $crate::AppAction::name(action).into()
            }
        }
    };
}

/// The keys that move focus, activate or scroll.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyInput {
    Tab,
    ShiftTab,
    /// Enter or Space on the focused control.
    Activate,
    /// Page Up and Page Down: the scroll region holding the focus (else the one under the
    /// pointer, else the first) moves by most of a page.
    PageUp,
    PageDown,
    /// Ctrl+Home and Ctrl+End: that region goes to its start or its end.
    Home,
    End,
    /// The arrows, and Home and End without Ctrl: a focused slider's steps and ends
    /// (VIEW.md §12.1). Page Up and Page Down move a focused slider too, before any region.
    Left,
    Right,
    Up,
    Down,
    LineStart,
    LineEnd,
}

/// Basic input behaviour for a widget that activates on release, Enter or Space.
#[derive(Clone, Copy, Debug, Default)]
pub struct Press;

/// Input behaviour for a member of a selection another control keeps: a list's row, as GTK's
/// list item is to its list view. The pointer going down on it hands `owner` the member's
/// `item` with the modifiers and the clicks it came with (`Component::pick`); the owner
/// decides what is chosen and has the keys and the reader. The member shows the pointer over
/// it and the press, as any control.
#[derive(Clone, Debug, PartialEq)]
pub struct Select {
    pub owner: Key,
    pub item: usize,
}

impl Press {
    fn arm(self, cx: &mut Input<'_>) {
        cx.effects.arm = true;
    }

    pub(crate) fn key(
        self,
        cx: &mut Input<'_>,
        key: KeyInput,
        activate: impl FnOnce(&mut Input<'_>),
    ) {
        if key == KeyInput::Activate {
            cx.effects.handled = true;
            activate(cx);
        }
    }
}

/// How far a wheel or a touchpad scrolled: in logical pixels (a touchpad), or in wheel
/// detents, each a step that grows with the viewport (VIEW.md §8).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ScrollBy {
    Pixels(f64),
    Steps(f64),
}

impl ScrollBy {
    fn pixels(self, height: f64) -> f64 {
        match self {
            Self::Pixels(d) => d,
            Self::Steps(n) => n * height.powf(STEP_POWER),
        }
    }
}
impl From<nk_wayland::ScrollAmount> for ScrollBy {
    /// A wheel's scroll goes by its detents; any other by its pixels.
    fn from(a: nk_wayland::ScrollAmount) -> Self {
        a.detents.map_or(Self::Pixels(a.pixels), Self::Steps)
    }
}

/// What of a page Page Up and Page Down move, and a wheel detent's step: the viewport's
/// height to this power. Both are GTK's (`GtkViewport`, `GtkScrolledWindow`), which the TS
/// shell scrolled with.
/// The least side a control takes a click over, whatever it draws (VIEW.md §13.4).
const TARGET: f64 = 24.;
const PAGE: f64 = 0.9;
const STEP_POWER: f64 = 2. / 3.;

/// What one frame declares to Hyalo: a shape per visible pane, and the state regions.
#[derive(Clone, Debug, Default)]
pub struct Declaration {
    pub panes: Vec<DeclaredPane>,
    pub states: Vec<StateRegion>,
}
/// One pane's shape at its whole size, what of it may show (cut straight where a reveal
/// ends), and how formed its glass is (its content's opacity, so glass and content come and
/// go together).
#[derive(Clone, Debug)]
pub struct DeclaredPane {
    pub key: Key,
    pub pane: Pane,
    pub clip: Option<Rect>,
    pub opacity: f64,
    pub kind: crate::GlassKind,
    /// The group of glass it is one silhouette with (`nk::GlassGroup`).
    pub fusion: Option<nk_wayland::Fusion>,
}
impl Declaration {
    /// The panes as material groups in the surface's tone and shadow, in order: one group
    /// per run of panes that share a clip, an opacity and a group of glass.
    pub fn groups(&self, tone: Tone, shadow: Shadow) -> Vec<Group> {
        self.kinds(tone, shadow).into_iter().map(|g| g.1).collect()
    }
    /// The same, each group with its kind of glass: a run of one kind is one group.
    pub fn kinds(&self, tone: Tone, shadow: Shadow) -> Vec<(crate::GlassKind, Group)> {
        type Shared = (
            crate::GlassKind,
            Option<Rect>,
            f64,
            Option<nk_wayland::Fusion>,
        );
        type Run = (Shared, Vec<Pane>);
        let mut out: Vec<Run> = vec![];
        for p in &self.panes {
            let shared = (p.kind, p.clip, p.opacity, p.fusion);
            match out.last_mut() {
                Some((same, shapes)) if *same == shared => shapes.push(p.pane),
                _ => out.push((shared, vec![p.pane])),
            }
        }
        out.into_iter()
            .map(|((kind, clip, opacity, fusion), shapes)| {
                (
                    kind,
                    Group {
                        clip: clip.map(|c| MaterialRect {
                            x: c[0],
                            y: c[1],
                            width: c[2],
                            height: c[3],
                        }),
                        opacity,
                        tone,
                        shadow,
                        fusion,
                        shapes,
                    },
                )
            })
            .collect()
    }
}

/// What `tick` reports: whether something still moves, and the controls swiped away whose
/// fling just ended.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Ticked {
    pub animating: bool,
    pub activated: Vec<Activated>,
}

/// The component holding a pointer sequence and where it began.
struct PointerCapture {
    key: Key,
    kind: std::any::TypeId,
    origin: (f64, f64),
}

/// A press on a swipeable control, until it is released.
struct Drag {
    key: Key,
    origin: (f64, f64),
    dx: f64,
    claimed: bool,
}

/// Opt-in timings for one owner rebuild; absent during normal application use.
#[derive(Clone, Copy, Debug, Default)]
pub struct LayoutMetrics {
    pub expansion: std::time::Duration,
    pub layout: std::time::Duration,
    pub shaped: usize,
    /// Expanded nodes measured during the last profiled rebuild.
    pub remeasured: usize,
}

/// A restoration lease, bound to the same key, component type and instance.
#[derive(Clone)]
pub(crate) struct FocusLease {
    key: Key,
    kind: std::any::TypeId,
    instance: u64,
    visible: bool,
}

/// A parked scroll region: its key, its offset, and the deck pages it lay in.
type ParkedOffset = (Key, f64, Vec<(Key, Key)>);

/// The tooltip due (`ViewState::tooltip`): what it names, what it says, the rectangle it
/// stands by in the surface's coordinates, and whether it points at it.
#[derive(Clone, Debug, PartialEq)]
pub struct TooltipAt {
    pub key: Key,
    pub text: String,
    pub rect: Rect,
    pub pointing: bool,
}

/// The longest cut text a tooltip gives whole, in characters: a name or a line, not a message.
const LONGEST_WHOLE: usize = 200;

pub struct ViewState {
    #[cfg(feature = "visual-inspector")]
    inspector: live_inspector::Inspector,
    /// When the cursor last had to be seen: the last key, press or focus.
    caret_since: Instant,
    /// Whether this frame draws the cursor, from `frame`'s time.
    caret_on: bool,
    /// When the view began, and seconds since then at the last `tick` or `frame`: the clock
    /// a spinner turns by (§22).
    epoch: Instant,
    clock: f64,
    /// A spinner is on show, so the view keeps animating while it is.
    spinning: bool,
    /// Each placed component's countdown (a toast's), by its key (§23).
    timers: HashMap<Key, Countdown>,
    profile: bool,
    metrics: LayoutMetrics,
    placed: Vec<Placed>,
    /// Mark ownership by controlling placement index. Swipes only change geometry.
    control_marks: Vec<bool>,
    /// The placement before swipes move it; what a rebuild compares panes against.
    laid: Vec<Placed>,
    now: Instant,
    drag: Option<Drag>,
    /// The tokens of the last layout, for input between frames.
    tokens: Option<Tokens>,
    types: Option<crate::TypeScale>,
    components: StateStore,
    /// Each scroll region's offset by key, as last clamped, or as input asked since.
    offsets: HashMap<Key, f64>,
    /// The chosen entry of each region that follows its choice, as last laid out
    /// (`Scroll::follows_choice`): one that changes is brought into view. With it, the
    /// region's height then and whether the entry showed: one that showed is kept in view
    /// when the region is resized.
    chosen: HashMap<Key, (Key, f64, bool)>,
    /// The deck pages each scroll region of the last view lay in (§20).
    scroll_homes: HashMap<Key, Vec<(Key, Key)>>,
    /// Offsets of scroll regions on a deck's hidden pages, by (deck, page), with their homes.
    parked_offsets: HashMap<(Key, Key), Vec<ParkedOffset>>,
    /// An offset changed since the last layout; the next `tick` lays the view out.
    pending: bool,
    bars: HashMap<Key, ScrollBar>,
    /// A bar is showing, fading or waiting to hide.
    bars_busy: bool,
    view: Option<Node>,
    measured: Option<(HashMap<Key, f64>, Measured)>,
    unique_text_keys: bool,
    /// Where the view lies on the surface: the root takes this whole rect.
    bounds: Rect,
    scale: f64,
    motion: MotionState,
    text: TextCache,
    pointer: Option<(f64, f64)>,
    /// What the pointer is on, when the view does not take it (`rest_on`).
    resting: Option<Key>,
    hover: Option<Key>,
    press: Option<Key>,
    /// The press is on one of several chosen: it is chosen alone on the release.
    pick_later: Option<((f64, f64), nk_wayland::PointerModifiers)>,
    /// What a drag over the view would be let go on.
    drop_on: Option<Key>,
    focus: Option<Key>,
    focus_visible: bool,
    ids: HashMap<Key, u32>,
    id_base: u32,
    /// Each semantic node's id, by key and kind, for the view's life: a reader holds ids
    /// across updates, and nk-a11y refuses an id that comes back as another role.
    semantic_ids: HashMap<(Key, nk_a11y::Role), NodeId>,
    next_semantic: NodeId,
    /// Keys the view gave two nodes of one role, said once each (`semantics`).
    shared_keys: HashSet<(Key, nk_a11y::Role)>,
    /// The bindings actually published by semantics, after a component resolves its role.
    published_controls: HashMap<NodeId, (Key, std::any::TypeId)>,
    /// The regions that showed a wash in the last frame.
    lit: HashSet<Key>,
    /// The washes of controls that are not on glass, by placed index: Hyalo draws a wash
    /// only where there is glass (`add_state_region`), so the view paints these itself,
    /// under the control's content (VIEW.md §13.2).
    painted: HashMap<usize, (Rect, f64, [f64; 4])>,
    /// Regions fading out, until when (they still take a place in Hyalo's eight).
    fading: HashMap<Key, Instant>,
    overflow_logged: bool,
    /// Off: a rebuild lays panes where they are, for a surface whose glass is placed by
    /// something else (the CC's grid, under its editor's glass and scroll).
    slides: bool,
    /// The view is its whole surface (`layout`): no glass is declared past its edges.
    whole: bool,
    /// A pane drawn on a layer of its own over the surface (`lift`): a window's sidebar,
    /// whose glass must show the page under it.
    lifted: Option<Key>,
    /// All of the view lies on the glass of its surface (`set_on_glass`).
    on_glass: bool,
    /// The panes over the surface's own content that the host put on layers.
    over: HashSet<Key>,
    /// Their glass and washes, in each layer's coordinates (`frame` sets them).
    over_glass: Vec<(Key, Declaration)>,
    /// The washes on such panes the view paints itself, no layer to be had.
    over_painted: HashMap<Key, Vec<StateRegion>>,
    capture: Option<PointerCapture>,
    host_requests: Vec<HostRequest>,
    clicks: u8,
    last_click: Option<(Key, Instant, (f64, f64))>,
    /// A test's own span; otherwise the tokens' (`Tokens::double_click`).
    double_click: Option<Duration>,
    /// Semantic item targets retain their owner key, component identity and value.
    options: HashMap<NodeId, (Key, std::any::TypeId, Value)>,
}

/// The room round a pane on a layer of its own for a focus ring outside it.
const OVER_ROOM: f64 = 8.;

impl ViewState {
    /// `id_base`: where this view's region ids start, so they never meet the surface's
    /// others on the same material.
    pub fn new(id_base: u32) -> Self {
        Self {
            #[cfg(feature = "visual-inspector")]
            inspector: Default::default(),
            caret_since: Instant::now(),
            caret_on: true,
            epoch: Instant::now(),
            clock: 0.,
            spinning: false,
            timers: HashMap::new(),
            profile: false,
            metrics: LayoutMetrics::default(),
            placed: vec![],
            control_marks: Vec::new(),
            laid: vec![],
            now: Instant::now(),
            drag: None,
            tokens: None,
            types: None,
            components: StateStore::default(),
            offsets: HashMap::new(),
            chosen: HashMap::new(),
            scroll_homes: HashMap::new(),
            parked_offsets: HashMap::new(),
            pending: false,
            bars: HashMap::new(),
            bars_busy: false,
            view: None,
            measured: None,
            unique_text_keys: true,
            bounds: [0.; 4],
            scale: 1.,
            motion: MotionState::default(),
            text: TextCache::default(),
            pointer: None,
            resting: None,
            hover: None,
            press: None,
            pick_later: None,
            drop_on: None,
            focus: None,
            focus_visible: false,
            ids: HashMap::new(),
            id_base,
            semantic_ids: HashMap::new(),
            next_semantic: 0,
            shared_keys: HashSet::new(),
            published_controls: HashMap::new(),
            lit: HashSet::new(),
            painted: HashMap::new(),
            fading: HashMap::new(),
            overflow_logged: false,
            slides: true,
            whole: false,
            lifted: None,
            on_glass: false,
            over: HashSet::new(),
            over_glass: vec![],
            over_painted: HashMap::new(),
            capture: None,
            host_requests: Vec::new(),
            clicks: 1,
            last_click: None,
            double_click: None,
            options: HashMap::new(),
        }
    }

    /// Draws the pane `key` on a layer of its own, over the surface (VIEW.md §13.2). A pane's
    /// glass is drawn under its whole surface, so it shows what is behind the window; on a
    /// layer over the surface it shows what is under it, as a window's sidebar over the page
    /// must. The view stays one: hit-testing, focus, Tab and the reader are unchanged. The
    /// surface paints it with `paint_lifted` into a layer at `lifted_rect`, gives the
    /// layer the glass and washes `lift_out` takes out of the frame, and passes the
    /// layer's pointer on in window coordinates.
    pub fn lift(&mut self, key: Option<Key>) {
        self.lifted = key;
    }
    /// Says the whole surface is one glass its host declares (a menu's, a popover's): what
    /// its controls ask of the glass comes in `frame`'s states, for that glass.
    pub fn set_on_glass(&mut self, on: bool) {
        self.on_glass = on;
    }
    fn lifted_root(&self) -> Option<usize> {
        let key = self.lifted.as_ref()?;
        self.placed
            .iter()
            .position(|p| &p.key == key && matches!(p.what, What::Pane(_)))
    }
    /// Whether node `i` lies in node `root`.
    fn under(&self, i: usize, root: usize) -> bool {
        let mut at = Some(i);
        while let Some(j) = at {
            if j == root {
                return true;
            }
            at = self.placed[j].parent;
        }
        false
    }
    /// Whether the node `key` lies in the lifted pane: a choice in a sidebar open over the
    /// page closes it.
    pub fn lifts(&self, key: &Key) -> bool {
        let Some(root) = self.lifted_root() else {
            return false;
        };
        self.placed
            .iter()
            .position(|p| &p.key == key)
            .is_some_and(|i| self.under(i, root))
    }
    pub fn is_in_subtree(&self, key: &Key, root: &Key) -> bool {
        let Some(root) = self.index(root) else {
            return false;
        };
        self.index(key).is_some_and(|index| self.under(index, root))
    }

    /// The lifted pane's rectangle in the surface, whole pixels: its layer's place and size.
    /// None when it is not laid out (a closed sidebar).
    pub fn lifted_rect(&self) -> Option<Rect> {
        let r = self.placed[self.lifted_root()?].rect;
        Some([r[0].round(), r[1].round(), r[2].round(), r[3].round()])
    }
    /// Takes the lifted pane's glass and washes out of `frame`, the surface's, and gives them
    /// back in the layer's coordinates.
    pub fn lift_out(&self, frame: &mut Declaration) -> Option<Declaration> {
        let root = self.lifted_root()?;
        Some(self.take_out(root, self.lifted_rect()?, frame))
    }
    /// The glass and washes of the pane `root` and what it holds, out of `frame` and into
    /// the coordinates of a layer at `o`.
    fn take_out(&self, root: usize, o: Rect, frame: &mut Declaration) -> Declaration {
        let keys: HashSet<&Key> = (0..self.placed.len())
            .filter(|&i| self.under(i, root))
            .map(|i| &self.placed[i].key)
            .chain(
                self.motion
                    .groups
                    .ghosts(&self.placed[root].key)
                    .map(|(k, _)| k),
            )
            .collect();
        let ids: HashSet<u32> = keys
            .iter()
            .filter_map(|k| self.ids.get(*k))
            .copied()
            .collect();
        let shift = |r: Rect| [r[0] - o[0], r[1] - o[1], r[2], r[3]];
        let (panes, kept): (Vec<_>, Vec<_>) = std::mem::take(&mut frame.panes)
            .into_iter()
            .partition(|p| keys.contains(&p.key));
        frame.panes = kept;
        let (states, kept): (Vec<_>, Vec<_>) = std::mem::take(&mut frame.states)
            .into_iter()
            .partition(|s| ids.contains(&s.id));
        frame.states = kept;
        Declaration {
            panes: panes
                .into_iter()
                .map(|mut p| {
                    p.pane.x -= o[0];
                    p.pane.y -= o[1];
                    p.clip = p.clip.map(shift);
                    p
                })
                .collect(),
            states: states
                .into_iter()
                .map(|mut s| {
                    s.bounds.x -= o[0];
                    s.bounds.y -= o[1];
                    s
                })
                .collect(),
        }
    }

    /// The panes over the surface's own content that show now, for the host to put on layers.
    pub(crate) fn over_panes(&self) -> Vec<Key> {
        let sidebar = self.lifted_root();
        (0..self.placed.len())
            .filter(|&i| {
                let p = &self.placed[i];
                p.over && p.alpha > 0. && self.shown(i) && Some(i) != sidebar
            })
            .map(|i| self.placed[i].key.clone())
            .collect()
    }
    /// Which of them are on layers.
    pub(crate) fn set_over(&mut self, keys: HashSet<Key>) {
        self.over = keys;
    }
    pub(crate) fn over_glass(&self, key: &Key) -> Option<&Declaration> {
        self.over_glass
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, d)| d)
    }
    /// The place of such a pane's layer in the surface, with room for a focus ring, and what
    /// of it may show.
    pub(crate) fn over_rect(&self, key: &Key) -> Option<(Rect, Option<Rect>)> {
        let i = self.index(key)?;
        let p = &self.placed[i];
        // A group of glass takes what its panes do while they move, past its own place too.
        let mut r = p.rect;
        let panes = self
            .placed
            .iter()
            .filter(|q| q.glass_group == Some(i) && matches!(q.what, What::Pane(_)))
            .map(|q| q.rect);
        for q in panes.chain(self.motion.groups.ghosts(key).map(|(_, g)| g.rect)) {
            let (x, y) = (r[0].min(q[0]), r[1].min(q[1]));
            r = [
                x,
                y,
                (r[0] + r[2]).max(q[0] + q[2]) - x,
                (r[1] + r[3]).max(q[1] + q[3]) - y,
            ];
        }
        let (x, y) = ((r[0] - OVER_ROOM).floor(), (r[1] - OVER_ROOM).floor());
        let right = (r[0] + r[2] + OVER_ROOM).ceil();
        let bottom = (r[1] + r[3] + OVER_ROOM).ceil();
        Some(([x, y, right - x, bottom - y], p.clip))
    }
    /// What a pane over the surface's own content goes on a layer with: its group of glass, or
    /// itself. None: it is the surface's.
    fn over_of<'a>(&'a self, p: &'a Placed) -> Option<&'a Key> {
        if p.over {
            return Some(&p.key);
        }
        let group = &self.placed[p.glass_group?];
        group.over.then_some(&group.key)
    }
    /// The pane on a layer that node `i` is drawn with. None: the surface.
    fn layer_of(&self, i: usize) -> Option<usize> {
        let sidebar = self.lifted_root();
        std::iter::successors(Some(i), |&j| self.placed[j].parent).find(|&j| {
            let p = &self.placed[j];
            Some(j) == sidebar || (p.over && self.over.contains(&p.key))
        })
    }
    /// Takes the glass over the surface's own content out of the surface's.
    fn split_over(&mut self, frame: &mut Declaration) {
        self.over_glass.clear();
        self.over_painted.clear();
        let sidebar = self.lifted_root();
        for i in 0..self.placed.len() {
            if !self.placed[i].over || Some(i) == sidebar {
                continue;
            }
            let key = self.placed[i].key.clone();
            if self.over.contains(&key) {
                if let Some((rect, _)) = self.over_rect(&key) {
                    let glass = self.take_out(i, rect, frame);
                    self.over_glass.push((key, glass));
                }
            } else {
                let glass = self.take_out(i, [0.; 4], frame);
                self.over_painted.insert(key, glass.states);
            }
        }
    }

    /// Enable measurement clocks for explicit CPU probes; normal layout leaves them off.
    pub fn set_profile(&mut self, enabled: bool) {
        self.profile = enabled;
    }
    /// Programmatic focus follows the current input modality. A reader
    /// request, in contrast, explicitly asks to show the indicator.
    pub(crate) fn focus_automatically(&mut self, key: &Key) {
        self.request_with_visibility(key, false, self.focus_visible);
    }

    /// `focus_automatically` for a control the person comes to for the first time.
    pub(crate) fn focus_arriving(&mut self, key: &Key) {
        self.focus_automatically(key);
        if let Some(i) = self.index(key)
            && self.focus.as_ref() == Some(key)
        {
            self.arrive(i);
        }
    }
    /// Tells the control the focus came to it.
    fn arrive(&mut self, i: usize) {
        self.component_input(i, |c, cx| c.arrive(cx));
    }

    pub(crate) fn first_focusable_under(&self, root: &Key) -> Option<Key> {
        let root = self.index(root)?;
        self.controls()
            .find(|&i| {
                self.enabled(i) && self.control(i).keys && self.shown(i) && self.under(i, root)
            })
            .map(|i| self.placed[i].key.clone())
    }
    pub(crate) fn focus_first_under(&mut self, root: &Key) -> bool {
        let key = self.first_focusable_under(root);
        if let Some(key) = key {
            self.focus_arriving(&key);
            true
        } else {
            false
        }
    }
    pub(crate) fn focus_lease(&self, key: &Key) -> Option<FocusLease> {
        let i = self.index(key)?;
        if !matches!(self.placed[i].what, What::Control(_)) || !self.enabled(i) || !self.on_page(i)
        {
            return None;
        }
        Some(FocusLease {
            key: key.clone(),
            kind: self.placed[i].part()?.component().type_id(),
            instance: self.components.instance(key),
            visible: self.focus_visible,
        })
    }
    pub(crate) fn restore_focus(&mut self, lease: &FocusLease) -> bool {
        let Some(i) = self.index(&lease.key) else {
            return false;
        };
        if !matches!(self.placed[i].what, What::Control(_))
            || !self.enabled(i)
            || !self.on_page(i)
            || self.components.instance(&lease.key) != lease.instance
            || self.placed[i]
                .part()
                .is_none_or(|p| p.component().type_id() != lease.kind)
        {
            return false;
        }
        self.request(&lease.key, false);
        self.focus_visible = lease.visible;
        true
    }
    /// Ask only the focused component about Enter; no unconditional activation
    /// fallback. A modal/default-action host owns the unhandled case.
    pub fn enter(&mut self) -> (bool, Option<Activated>) {
        let Some(i) = self
            .focus
            .as_ref()
            .and_then(|key| self.index(key))
            .filter(|&i| self.enabled(i))
        else {
            return (false, None);
        };
        let Some(effects) = self.component_input(i, |c, cx| c.enter(cx)) else {
            return (false, None);
        };
        let handled = effects.handled;
        (handled, self.activated(i, effects))
    }
    /// Natural size of the already expanded view; measuring never reconciles
    /// component state again or invents a second component tree.
    pub(crate) fn natural_size(&mut self, backend: &mut dyn nk_text::TextBackend) -> (f64, f64) {
        self.size_metrics(backend).0
    }

    pub(crate) fn size_metrics(
        &mut self,
        backend: &mut dyn nk_text::TextBackend,
    ) -> ((f64, f64), f64) {
        // A separate measurement can replace fitted text at another width.
        self.measured = None;
        let Some(view) = &self.view else {
            return ((0., 0.), 0.);
        };
        let tokens = self.tokens.as_ref().expect("laid view");
        let reveals = self.motion.progress(Instant::now());
        Layouter {
            spacing: &tokens.spacing,
            reveals: &reveals,
            offsets: &self.offsets,
            text: backend,
            cache: &mut self.text,
            scale: self.scale,
            look: tokens.with_types(self.types.as_ref().expect("laid types")),
            row: tokens.row_height,
            remeasured: 0,
            text_failed: false,
        }
        .size_metrics(view, self.bounds[2])
    }
    pub fn layout_metrics(&self) -> LayoutMetrics {
        self.metrics
    }

    /// Lays a rebuilt view out at `now`. A reveal whose `open` changed starts to ease, and a
    /// pane the rebuild moved slides from where it was drawn (VIEW.md §6). States whose control
    /// left, or was disabled, are cleared; hover is recomputed under the pointer, since the
    /// layout may have moved under it.
    pub fn layout(
        &mut self,
        view: &Node,
        size: (f64, f64),
        scale: f64,
        look: ComponentContext<'_>,
        text: &mut dyn nk_text::TextBackend,
        now: Instant,
    ) {
        self.layout_in(view, [0., 0., size.0, size.1], scale, look, text, now);
        self.whole = true;
    }

    /// `layout` for a view that takes only `bounds` of its surface (a panel along one edge):
    /// everything it gives back, from hit-testing to the regions, is in surface coordinates.
    /// A scroll region on a page its deck now hides keeps its offset until the page shows
    /// again; the page on show gets back what it had (§20). Same rule as the component state.
    fn park_offsets(&mut self, view: &Node) {
        let now = view.decks();
        let mut gone: Vec<ParkedOffset> = Vec::new();
        for (key, chain) in std::mem::take(&mut self.scroll_homes) {
            if !now.scrolls.contains_key(&key)
                && let Some(&offset) = self.offsets.get(&key)
            {
                gone.push((key, offset, chain));
            }
        }
        for ((deck, page), group) in std::mem::take(&mut self.parked_offsets) {
            match now.decks.get(&deck) {
                Some(d) if d.visible == page => {
                    for (key, offset, _) in group {
                        self.offsets.entry(key).or_insert(offset);
                    }
                }
                Some(d) if d.pages.contains(&page) => {
                    self.parked_offsets.insert((deck, page), group);
                }
                Some(_) => {}
                None => gone.extend(group),
            }
        }
        for (key, offset, chain) in gone {
            if let Some(spot) = now.hidden(&chain) {
                self.parked_offsets
                    .entry(spot)
                    .or_default()
                    .push((key, offset, chain));
            }
        }
        self.scroll_homes = now.scrolls;
    }
    pub fn layout_in(
        &mut self,
        view: &Node,
        bounds: Rect,
        scale: f64,
        look: ComponentContext<'_>,
        text: &mut dyn nk_text::TextBackend,
        now: Instant,
    ) {
        let tokens = look.tokens;
        self.whole = false;
        #[cfg(feature = "visual-inspector")]
        self.inspector_text(text);
        let before: HashMap<Key, Rect> = self
            .laid
            .iter()
            .filter(|p| matches!(p.what, What::Pane(_)))
            .map(|p| (p.key.clone(), p.rect))
            .collect();
        let start = self.profile.then(Instant::now);
        let shaped_before = self.text.shaped;
        self.components.width = bounds[2];
        let expanded = self.components.expand(view, look, text);
        let expanded_at = start.map(|_| Instant::now());
        self.motion.view(&expanded, now, &tokens.motion);
        self.park_offsets(&expanded);
        if self.tokens.as_ref() != Some(tokens)
            || self.types.as_ref() != Some(look.types)
            || self.scale != scale
        {
            self.measured = None;
        }
        self.unique_text_keys = unique_text_keys(&expanded);
        self.tokens = Some(tokens.clone());
        self.types = Some(look.types.clone());
        // Preserve a visible focus through a resize, but never undo a user's
        // deliberate scroll away from it (including a pending wheel event).
        let keep_focus = self.bounds[2..] != bounds[2..]
            && !self.pending
            && self
                .focus
                .as_ref()
                .and_then(|k| self.index(k))
                .is_some_and(|i| {
                    self.placed[i].scroll.is_some() && self.placed[i].visible().is_some()
                });
        let previous = self.view.replace(expanded);
        self.bounds = bounds;
        self.scale = scale;
        let before = Some((&before, self.slides));
        let mut remeasured = self.relayout(tokens, text, now, before, previous.as_ref());
        if keep_focus
            && let Some(i) = self.focus.as_ref().and_then(|k| self.index(k))
            && self.enabled(i)
        {
            self.scroll_to_focus(i);
            if self.pending {
                remeasured += self.relayout(tokens, text, now, None, None);
            }
        }
        if self.follow_choices() && self.pending {
            remeasured += self.relayout(tokens, text, now, None, None);
        }
        self.note_choices_shown();
        let live: HashSet<Key> = self
            .controls()
            .filter(|&i| self.enabled(i))
            .map(|i| self.placed[i].key.clone())
            .collect();
        if self.focus.as_ref().is_some_and(|k| !live.contains(k)) {
            self.blur_key(self.focus.clone());
        }
        for state in [&mut self.press, &mut self.focus] {
            if state.as_ref().is_some_and(|k| !live.contains(k)) {
                *state = None;
            }
        }
        self.ids.retain(|k, _| live.contains(k));
        if self.drag.as_ref().is_some_and(|d| !live.contains(&d.key)) {
            self.drag = None;
        }
        if let Some(PointerCapture { key, kind, .. }) = &self.capture {
            let valid = self.index(key).is_some_and(|i| {
                self.enabled(i)
                    && self.placed[i]
                        .part()
                        .is_some_and(|p| p.component().type_id() == *kind)
            });
            if !valid {
                self.components.cancel(key);
                self.press = None;
                self.capture = None;
            }
        }
        self.rehover();
        if let (Some(start), Some(expanded)) = (start, expanded_at) {
            self.metrics = LayoutMetrics {
                expansion: expanded.duration_since(start),
                layout: expanded.elapsed(),
                shaped: self.text.shaped - shaped_before,
                remeasured,
            };
        }
    }

    /// Advances the motion to `now` and lays the view out again if anything moved. Reports
    /// whether something still moves, so the surface asks for another frame, and each control
    /// whose swipe took it off the surface, with its swipe action: the surface drops it from
    /// its model, and the panes below slide up.
    pub fn tick(
        &mut self,
        look: ComponentContext<'_>,
        text: &mut dyn nk_text::TextBackend,
        now: Instant,
    ) -> Ticked {
        let tokens = look.tokens;
        self.set_clock(now);
        if !self.animating() {
            return Ticked::default();
        }
        let moving = self.motion.animating() || self.pending;
        let activated = self
            .motion
            .finished(now)
            .into_iter()
            .map(|(key, action)| Activated {
                key,
                action,
                value: None,
            })
            .collect();
        if moving {
            self.relayout(tokens, text, now, None, None);
            self.rehover();
        }
        self.bars_busy = false;
        for bar in self.bars.values_mut() {
            self.bars_busy |= bar.tick(&tokens.scrollbar, now).1;
        }
        Ticked {
            animating: self.animating(),
            activated,
        }
    }

    /// Whether a reveal eases, a pane slides, a scroll waits to be laid out, a scroll bar
    /// shows, or a spinner is on show: the surface keeps calling `tick`. A spinner turns with
    /// reduced motion too (§22).
    pub fn animating(&self) -> bool {
        self.motion.animating() || self.pending || self.bars_busy || self.spinning
    }

    /// Keep a countdown for each placed component that asks for one: a new one, or one for
    /// another identity, starts now; one whose component left stops.
    fn count_down(&mut self) {
        let Some(tokens) = self.tokens.as_ref() else {
            return;
        };
        let mut next = HashMap::new();
        for p in &self.placed {
            let Some(timer) = p.part().and_then(|part| part.component().timer(tokens)) else {
                continue;
            };
            let after = timer.after;
            let kept = self
                .timers
                .remove(&p.key)
                .filter(|c: &Countdown| c.id == timer.id);
            next.insert(
                p.key.clone(),
                kept.unwrap_or(Countdown {
                    id: timer.id,
                    action: timer.action,
                    after,
                    deadline: Some(self.now + after),
                }),
            );
        }
        self.timers = next;
    }

    /// The countdowns that ended by `now`, as their components' actions with their identity as
    /// the value. One with the pointer over it or the focus in it starts again (§23). A host
    /// calls this on each turn; `Window` does.
    pub fn due(&mut self, now: Instant) -> Vec<Activated> {
        let mut out = vec![];
        let keys: Vec<Key> = self.timers.keys().cloned().collect();
        for key in keys {
            let inside = |k: &Key| k.0.starts_with(&format!("{}/", key.0));
            let pointed = self.pointer.is_some_and(|(x, y)| {
                self.rect(&Key(format!("{}/pane", key.0)))
                    .is_some_and(|r| x >= r[0] && x < r[0] + r[2] && y >= r[1] && y < r[1] + r[3])
            });
            let held = pointed || self.focus.as_ref().is_some_and(inside);
            let c = self.timers.get_mut(&key).unwrap();
            let Some(deadline) = c.deadline else {
                continue;
            };
            if held {
                c.deadline = Some(deadline.max(now + c.after));
            } else if now >= deadline {
                c.deadline = None;
                out.push(Activated {
                    key: key.clone(),
                    action: c.action.clone(),
                    value: Some(Value::Text(c.id.clone())),
                });
            }
        }
        out
    }

    /// What a reader is told politely now: the message of a toast on show (§23).
    pub fn announcement(&self) -> Option<String> {
        self.placed
            .iter()
            .find_map(|p| p.part().and_then(|part| part.component().announcement()))
    }

    fn set_clock(&mut self, now: Instant) {
        // The visual inspector compares two frames to know a page has settled: a spinner
        // that keeps turning never settles, so under inspection the paint clock stands still.
        #[cfg(feature = "visual-inspector")]
        {
            if still() {
                self.clock = 0.;
                return;
            }
        }
        self.clock = now.saturating_duration_since(self.epoch).as_secs_f64();
    }

    /// Reduced motion: reveals and slides land at once.
    pub fn set_reduced_motion(&mut self, on: bool) {
        self.motion.reduced = on;
    }
    /// Whether a pane a rebuild moved slides from where it was drawn (VIEW.md §6); off for a
    /// view whose glass moves without it.
    pub fn set_slides(&mut self, on: bool) {
        self.slides = on;
    }

    fn relayout(
        &mut self,
        tokens: &Tokens,
        text: &mut dyn nk_text::TextBackend,
        now: Instant,
        // Where the panes were drawn before a rebuild, and whether they slide from there.
        rebuilt: Option<(&HashMap<Key, Rect>, bool)>,
        previous: Option<&Node>,
    ) -> usize {
        let Some(view) = &self.view else {
            return 0;
        };
        let reveals = self.motion.progress(now);
        let anchors = if rebuilt.is_some_and(|r| r.1) {
            self.anchors()
        } else {
            vec![]
        };
        let can_reuse = self.unique_text_keys && self.tokens.as_ref() == Some(tokens);
        let previous = self.measured.as_ref().and_then(|(old_reveals, m)| {
            (can_reuse && *old_reveals == reveals).then_some((previous.unwrap_or(view), m))
        });
        let mut layouter = Layouter {
            spacing: &tokens.spacing,
            reveals: &reveals,
            offsets: &self.offsets,
            text: &mut *text,
            cache: &mut self.text,
            scale: self.scale,
            look: tokens.with_types(self.types.as_ref().expect("layout supplies types")),
            row: tokens.row_height,
            remeasured: 0,
            text_failed: false,
        };
        let (mut placed, mut measured) = layouter.run(view, self.bounds, previous);
        let mut remeasured = layouter.remeasured;
        let mut text_failed = layouter.text_failed;
        // A rebuild keeps what the reader was looking at in place: each scrolled region's
        // first pane in view stays where it was drawn, whatever changed above it.
        let mut anchored = false;
        for (region, pane, was) in anchors {
            let at = |k: &Key| placed.iter().position(|p| &p.key == k);
            if let (Some(r), Some(p)) = (at(&region), at(&pane)) {
                let moved = placed[p].rect[1] - placed[r].rect[1] - was;
                if moved.abs() > 1e-6 {
                    *self.offsets.entry(region).or_default() += moved;
                    anchored = true;
                }
            }
        }
        if anchored {
            let mut layouter = Layouter {
                spacing: &tokens.spacing,
                reveals: &reveals,
                offsets: &self.offsets,
                text,
                cache: &mut self.text,
                scale: self.scale,
                look: tokens.with_types(self.types.as_ref().expect("layout supplies types")),
                row: tokens.row_height,
                remeasured: 0,
                text_failed: false,
            };
            (placed, measured) = layouter.run(
                view,
                self.bounds,
                (can_reuse && !text_failed).then_some((view, &measured)),
            );
            remeasured += layouter.remeasured;
            text_failed = layouter.text_failed;
        }
        self.measured = (can_reuse && !text_failed).then_some((reveals, measured));
        self.offsets = placed
            .iter()
            .filter_map(|p| match p.what {
                What::Scroll { offset, .. } => Some((p.key.clone(), offset)),
                _ => None,
            })
            .collect();
        self.bars.retain(|k, _| self.offsets.contains_key(k));
        self.pending = false;
        crate::glass_group::GlassGroups::lift(&mut placed);
        let still = self.motion.reduced;
        if let Some((before, slides)) = rebuilt {
            if slides {
                self.motion.moved(before, &placed, now);
            }
            self.motion
                .groups
                .rebuilt(before, &placed, now, &tokens.glass_group, still);
        }
        self.motion
            .slide(&mut placed, now, &tokens.motion, self.scale);
        self.motion.groups.place(
            &mut placed,
            now,
            &tokens.glass_group,
            &tokens.motion.ease,
            still,
        );
        self.now = now;
        self.control_marks.clear();
        self.control_marks.resize(placed.len(), false);
        for p in &placed {
            if let Some(owner) = p.control
                && p.part().is_some_and(|part| part.component().owns_mark())
            {
                self.control_marks[owner] = true;
            }
        }
        self.laid = placed;
        self.reswipe();
        if self
            .focus
            .as_ref()
            .and_then(|key| self.index(key))
            .is_some_and(|i| self.placed[i].alpha <= 0.)
        {
            self.blur();
        }
        for i in 0..self.placed.len() {
            if self.placed[i].part().is_some() {
                self.component_layout(i);
            }
        }
        remeasured
    }

    /// Each scrolled region's first pane in view, and how far below the region's top it is.
    fn anchors(&self) -> Vec<(Key, Key, f64)> {
        let laid = &self.laid;
        laid.iter()
            .enumerate()
            .filter_map(|(s, p)| {
                let What::Scroll { offset, .. } = p.what else {
                    return None;
                };
                let viewport = p.visible().filter(|_| offset > 0.)?;
                let a = laid.iter().find(|q| {
                    q.scroll == Some(s)
                        && matches!(q.what, What::Pane(_))
                        && q.visible().is_some_and(|v| overlaps(v, viewport))
                })?;
                Some((p.key.clone(), a.key.clone(), a.rect[1] - p.rect[1]))
            })
            .collect()
    }

    /// The placement with the swipes in force at the last instant laid out.
    fn reswipe(&mut self) {
        let mut placed = self.laid.clone();
        self.motion.swipe(
            &mut placed,
            self.now,
            self.bounds[0] + self.bounds[2],
            self.scale,
        );
        self.spinning = placed.iter().any(|p| {
            p.visible().is_some()
                && p.alpha > 0.
                && matches!(p.part(), Some(crate::Part::Spinner(_)))
        });
        self.placed = placed;
        self.count_down();
    }

    pub fn placed(&self) -> &[Placed] {
        &self.placed
    }
    pub fn text(&self) -> &TextCache {
        &self.text
    }
    pub(crate) fn cursor(&self) -> crate::CursorShape {
        let captured = self.captured();
        captured
            .or_else(|| self.hover())
            .and_then(|k| self.index(k))
            .and_then(|i| self.placed[i].part())
            .map_or(crate::CursorShape::Default, |p| {
                p.component().cursor(captured.is_some())
            })
    }
    pub fn hover(&self) -> Option<&Key> {
        self.hover.as_ref()
    }
    pub fn press(&self) -> Option<&Key> {
        self.press.as_ref()
    }
    pub fn focus(&self) -> Option<&Key> {
        self.focus.as_ref()
    }
    pub fn rect(&self, key: &Key) -> Option<Rect> {
        self.placed.iter().find(|p| &p.key == key).map(|p| p.rect)
    }

    fn controls(&self) -> impl Iterator<Item = usize> + '_ {
        self.placed
            .iter()
            .enumerate()
            .filter(|(_, p)| matches!(p.what, What::Control(_)) && p.alpha > 0.)
            .map(|(i, _)| i)
    }
    fn control(&self, i: usize) -> &crate::view::Control {
        match &self.placed[i].what {
            What::Control(c) => c,
            _ => unreachable!("not a control"),
        }
    }
    fn enabled(&self, i: usize) -> bool {
        self.control(i).enabled
    }

    pub fn typed_value(&self, key: &Key) -> Option<Value> {
        let i = self.index(key)?;
        self.placed[i]
            .part()?
            .component()
            .value(self.components.get(key))
    }
    /// The control holding the current pointer sequence, including outside its bounds.
    pub fn captured(&self) -> Option<&Key> {
        self.capture.as_ref().map(|capture| &capture.key)
    }
    pub fn value(&self, key: &Key) -> Option<f64> {
        self.typed_value(key)?.number()
    }
    fn context(&self, i: usize) -> Read<'_> {
        let p = &self.placed[i];
        Read {
            key: &p.key,
            look: self
                .tokens
                .as_ref()
                .expect("laid view")
                .with_types(self.types.as_ref().expect("laid type scale"))
                .on(p.glass_kind),
            rect: p.rect,
            visible: p.visible().unwrap_or(p.rect),
            interaction: self.interaction(i),
            role: p.control.map(|o| self.control(o).role),
            focused: self.focus.as_ref() == Some(&p.key),
            showing: p.alpha > 0. && p.visible().is_some(),
            focus: self.focus.as_ref(),
            instance: self.components.instance(&p.key),
            clicks: self.clicks,
            owns_mark: self.holds_mark(i),
            fading: self.fading.contains_key(&p.key),
            on_glass: self.on_glass,
            state: self.components.get(&p.key),
            placed: &self.placed,
            text: &self.text,
        }
    }
    /// The colour of the line at `i`. The separator's grey is lost over glass, which is grey
    /// itself over most of what lies behind it: there it is a step of the surface's own ink.
    fn line(&self, i: usize, tokens: &Tokens) -> nk_render::Color {
        if self.on_glass || self.placed[i].pane.is_some() {
            tokens.look.surface
        } else {
            tokens.list.separator
        }
    }
    /// Resolve the enclosing control state once, including the gallery fixture.
    fn interaction(&self, i: usize) -> Interaction {
        let Some(owner) = self.placed[i].control else {
            return Interaction {
                enabled: true,
                ..Interaction::default()
            };
        };
        let c = self.control(owner);
        let key = Some(&self.placed[owner].key);
        let open = self.enabled(owner)
            && self.placed[owner].part().is_some_and(|p| {
                p.component()
                    .open(self.components.get(&self.placed[owner].key))
            });
        Interaction {
            hover: self.hover.as_ref() == key || c.shown == Some(FixedState::Hover),
            pressed: (self.press.as_ref() == key && self.hover.as_ref() == key)
                || c.shown == Some(FixedState::Press)
                || open,
            focus_ring: (self.focus_visible && self.focus.as_ref() == key)
                || c.shown == Some(FixedState::Focus),
            enabled: self.enabled(owner),
            marked: c.selected(),
        }
    }
    fn component_input(
        &mut self,
        i: usize,
        event: impl FnOnce(&dyn crate::components::Component, &mut Input<'_>),
    ) -> Option<Outcome> {
        self.component_event(i, false, event)
    }
    fn component_layout(&mut self, i: usize) -> Option<Outcome> {
        self.component_event(i, true, |c, cx| c.arrange(cx))
    }
    fn component_event(
        &mut self,
        i: usize,
        layout: bool,
        event: impl FnOnce(&dyn crate::components::Component, &mut Input<'_>),
    ) -> Option<Outcome> {
        if !layout
            && matches!(self.placed[i].what, What::Control(_))
            && (!self.enabled(i) || self.placed[i].alpha <= 0.)
        {
            return None;
        }
        let part = self.placed[i].part()?;
        let key = self.placed[i].key.clone();
        let interaction = self.interaction(i);
        let owns_mark = self.holds_mark(i);
        let p = &self.placed[i];
        let read = Read {
            key: &p.key,
            look: self
                .tokens
                .as_ref()?
                .with_types(self.types.as_ref()?)
                .on(p.glass_kind),
            rect: p.rect,
            visible: p.visible().unwrap_or(p.rect),
            interaction,
            role: if let What::Control(c) = &p.what {
                Some(c.role)
            } else {
                None
            },
            focused: self.focus.as_ref() == Some(&key),
            showing: p.alpha > 0. && p.visible().is_some(),
            focus: self.focus.as_ref(),
            instance: self.components.instance(&p.key),
            clicks: self.clicks,
            owns_mark,
            fading: self.fading.contains_key(&key),
            on_glass: self.on_glass,
            state: None,
            placed: &self.placed,
            text: &self.text,
        };
        let mut effects = Outcome::default();
        let capture_origin = self
            .capture
            .as_ref()
            .filter(|capture| capture.key == key)
            .map(|capture| capture.origin);
        self.components.input_context(
            &key,
            &mut effects,
            read,
            capture_origin,
            (self.now, self.motion.reduced),
            |cx| {
                event(part.component(), cx);
            },
        );
        self.pending |= effects.redraw;
        match effects.capture {
            Capture::Take => {
                self.capture = Some(PointerCapture {
                    key: key.clone(),
                    kind: part.component().type_id(),
                    origin: self.pointer.unwrap_or_default(),
                });
            }
            Capture::Release => self.capture = None,
            Capture::Keep => {}
        }
        if effects.focus {
            if self.focus.as_ref() != Some(&key) {
                self.blur_key(self.focus.clone());
            }
            self.focus = Some(key);
            self.focus_visible = effects.keyboard_focus;
        }
        if let Some(reveal) = effects.reveal.take() {
            self.reveal_rect(&reveal.region, reveal.rect);
        }
        self.host_requests.append(&mut effects.host);
        Some(effects)
    }
    fn activated(&self, i: usize, effects: Outcome) -> Option<Activated> {
        effects.activate.then(|| Activated {
            key: self.placed[i].key.clone(),
            action: effects
                .action
                .unwrap_or_else(|| self.control(i).action.clone()),
            value: effects
                .value
                .or_else(|| self.typed_value(&self.placed[i].key)),
        })
    }
    /// Down from a search field that names a suggestion list goes to the list's first row; Up
    /// from that first row goes back to the field. Positions are in `order`.
    fn suggestion_step(&self, order: &[usize], at: Option<usize>, k: KeyInput) -> Option<usize> {
        let a = at?;
        let list_of = |search: &str| match self.placed[self.index(&search.into())?].part()? {
            crate::components::Part::Search(s) => s.suggestions.clone(),
            _ => None,
        };
        let in_list = |j: usize, list: &Key| matches!(self.membership(order[j]), Membership::List { key, .. } if &key == list);
        match k {
            KeyInput::Down => {
                let search = self.placed[order[a]].key.0.strip_suffix("/input")?;
                let list = list_of(search)?;
                (0..order.len()).find(|&j| in_list(j, &list))
            }
            KeyInput::Up => {
                let Membership::List { key: list, .. } = self.membership(order[a]) else {
                    return None;
                };
                if a > 0 && in_list(a - 1, &list) {
                    return None;
                }
                (0..order.len()).find(|&j| {
                    let key = &self.placed[order[j]].key.0;
                    key.strip_suffix("/input")
                        .is_some_and(|s| list_of(s).as_ref() == Some(&list))
                })
            }
            _ => None,
        }
    }
    fn membership(&self, i: usize) -> Membership {
        self.placed[i]
            .part()
            .map(|p| p.component().group(&self.context(i)))
            .unwrap_or(Membership::None)
    }
    pub fn component_errors(&self) -> Vec<(Key, String)> {
        self.components.errors()
    }
    /// Another span than the tokens', for a test's presses.
    #[cfg(test)]
    pub(crate) fn set_double_click_ms(&mut self, ms: u32) {
        self.double_click = Some(Duration::from_millis(ms.into()));
    }
    #[cfg(feature = "ime-gates")]
    pub(crate) fn probe_editor(&self) -> Option<&nk_text::Editor> {
        crate::components::probe_editor(self.components.get(self.focus.as_ref()?)?)
    }

    pub fn text_input(&self) -> nk_wayland::TextInput {
        self.focus
            .as_ref()
            .and_then(|k| self.index(k))
            .filter(|&i| self.enabled(i) && self.shown(i))
            .and_then(|i| {
                self.placed[i]
                    .part()?
                    .component()
                    .text_input(&self.context(i))
            })
            .unwrap_or_default()
    }
    fn target_component(&self, target: &ReplyTarget) -> Option<&dyn crate::components::Component> {
        let component = self.placed[self.index(&target.owner)?].part()?.component();
        (component.type_id() == target.kind
            && self.components.instance(&target.owner) == target.instance
            && component.revision(self.components.get(&target.owner)) == Some(target.revision))
        .then_some(component)
    }
    pub(crate) fn retained_target(&self, target: &ReplyTarget) -> bool {
        self.target_component(target).is_some()
    }
    pub(crate) fn pending_rebuild(&self, target: &ReplyTarget) -> bool {
        self.target_component(target)
            .is_some_and(|c| c.rebuild_pending(self.components.get(&target.owner)))
    }
    pub(crate) fn accepts_target(&self, target: &ReplyTarget) -> bool {
        self.retained_target(target)
            && self
                .index(&target.owner)
                .is_some_and(|i| self.enabled(i) && self.shown(i))
    }
    pub(crate) fn can_reply(&self, target: &ReplyTarget) -> bool {
        self.focus.as_ref() == Some(&target.owner) && self.accepts_target(target)
    }
    pub fn reply(&mut self, target: &ReplyTarget, request: Request) -> Option<Activated> {
        if !self.can_reply(target) {
            return None;
        }
        self.respond(&target.owner, request)
    }
    pub fn key_event(&mut self, key: &nk_wayland::Key) -> (bool, Option<Activated>) {
        #[cfg(feature = "visual-inspector")]
        if self.inspector_key(key) {
            return (true, None);
        }
        self.wake_caret();
        let ring = self.focus_visible;
        if let Some(i) = self
            .focus
            .as_ref()
            .and_then(|k| self.index(k))
            .filter(|&i| self.enabled(i))
            && let Some(effects) = self.component_input(i, |c, cx| c.key_event(cx, key))
            && effects.handled
        {
            self.focus_visible = ring || effects.keyboard_focus;
            return (true, self.activated(i, effects));
        }
        match crate::KeyInput::from_key(key) {
            Some(k) => (true, self.key(k)),
            None => (false, None),
        }
    }
    pub fn ime(&mut self, batch: &nk_wayland::ImeBatch) -> Option<Activated> {
        #[cfg(feature = "visual-inspector")]
        if self.inspecting() {
            self.inspector_type(batch.commit.as_deref().unwrap_or_default());
            return None;
        }
        self.wake_caret();
        let i = self
            .focus
            .as_ref()
            .and_then(|k| self.index(k))
            .filter(|&i| self.enabled(i))?;
        let effects = self.component_input(i, |c, cx| c.ime(cx, batch))?;
        self.activated(i, effects)
    }
    pub fn take_host_requests(&mut self) -> Vec<HostRequest> {
        std::mem::take(&mut self.host_requests)
    }
    pub(crate) fn queue_host_request(&mut self, request: HostRequest) {
        self.host_requests.push(request);
    }
    pub(crate) fn opening_overlay(&self, key: &Key) -> bool {
        self.host_requests.iter().any(|request| matches!(request,
            HostRequest::OpenList { owner, .. } | HostRequest::OpenPopover { owner } if owner == key
        ))
    }
    fn holds_mark(&self, i: usize) -> bool {
        self.control_marks[i]
    }
    fn silhouette(&self, i: usize) -> Option<Rect> {
        let p = &self.placed[i];
        let visible = p.visible()?;
        p.part().map_or(Some(visible), |p| {
            crate::layout::intersect(p.component().silhouette(&self.context(i)), visible)
        })
    }
    fn reported_drag(&self) -> Option<Key> {
        let key = self.captured()?;
        let part = self.placed[self.index(key)?].part()?;
        part.component().reports_drag().then(|| key.clone())
    }

    pub fn take_drag_change(&mut self) -> Option<Activated> {
        let key = self.reported_drag()?;
        let action = self.control(self.index(&key)?).action.clone();
        let value = self.components.take_changed(&key)?;
        Some(Activated {
            key,
            action,
            value: Some(value),
        })
    }

    pub(crate) fn cancel_drag_on_exit(&mut self) {
        if self
            .captured()
            .and_then(|key| self.index(key))
            .and_then(|index| self.placed[index].part())
            .is_some_and(|part| part.component().cancels_drag_on_exit())
        {
            self.cancel_reported_drag();
        }
    }

    pub(crate) fn cancel_reported_drag(&mut self) {
        if let Some(key) = self.reported_drag() {
            self.components.cancel(&key);
            self.press = None;
            self.capture = None;
        }
    }

    pub fn slid(&mut self) -> Option<Activated> {
        for i in self.controls().collect::<Vec<_>>() {
            let key = self.placed[i].key.clone();
            if let Some(value) = self.components.take_changed(&key) {
                return Some(Activated {
                    key,
                    action: self.control(i).action.clone(),
                    value: Some(value),
                });
            }
        }
        None
    }
    pub fn respond(&mut self, key: &Key, request: Request) -> Option<Activated> {
        let i = self
            .index(key)
            .filter(|&i| matches!(self.placed[i].what, What::Control(_)))?;
        let effects = self.component_input(i, |c, cx| c.request(cx, request))?;
        self.activated(i, effects)
    }
    pub fn request_value(&mut self, key: &Key, value: f64) -> Option<Activated> {
        self.respond(key, Request::Set(Value::Number(value)))
    }
    pub fn choose(&mut self, key: &Key, n: usize) -> Option<Activated> {
        self.respond(key, Request::Set(Value::Index(n)))
    }
    pub fn list(&self, key: &Key) -> Option<ListSpec> {
        let i = self
            .index(key)
            .filter(|&i| matches!(self.placed[i].what, What::Control(_)) && self.enabled(i))?;
        self.placed[i].part()?.component().list(&self.context(i))
    }
    /// The popover of the button `key`, while it is shown and enabled: what a reader calls
    /// it, and what it holds now (VIEW.md §28).
    pub fn popover(&self, key: &Key) -> Option<(String, Node)> {
        let i = self
            .index(key)
            .filter(|&i| matches!(self.placed[i].what, What::Control(_)) && self.enabled(i))?;
        self.placed[i].part()?.component().popover()
    }
    /// Revalidate a queued list at the host boundary. Missing, disabled or changed owners
    /// cannot open an old proposal; presentation comes from the current appearance.
    pub fn resolve_list(&self, owner: &Key, proposal: &ListSpec) -> Option<ListSpec> {
        let current = self.list(owner)?;
        (current.items == proposal.items).then_some(current)
    }
    pub fn choice(&self, key: &Key) -> Option<(Vec<String>, usize)> {
        let list = self.list(key)?;
        Some((
            list.items.into_iter().map(|i| i.name).collect(),
            list.selected,
        ))
    }
    pub fn set_expanded(&mut self, key: Option<Key>) {
        for i in self.controls().collect::<Vec<_>>() {
            let expanded = key.as_ref() == Some(&self.placed[i].key);
            self.component_input(i, |c, cx| c.request(cx, Request::Expanded(expanded)));
        }
    }
    /// Which component, and which of its indexed options, a semantic id is.
    pub fn option(&self, id: NodeId) -> Option<(Key, usize)> {
        let (key, value) = self.option_value(id)?;
        match value {
            Value::Index(index) => Some((key, index)),
            _ => None,
        }
    }

    pub(crate) fn option_value(&self, id: NodeId) -> Option<(Key, Value)> {
        let (key, kind, value) = self.options.get(&id)?;
        if self.placed[self.index(key)?].part()?.component().type_id() != *kind {
            return None;
        }
        Some((key.clone(), value.clone()))
    }
    pub fn option_id(&self, key: &Key, n: usize) -> Option<NodeId> {
        self.semantic_value_id(key, &Value::Index(n))
    }
    pub fn semantic_value_id(&self, key: &Key, value: &Value) -> Option<NodeId> {
        let kind = self.placed[self.index(key)?].part()?.component().type_id();
        self.options
            .iter()
            .find(|(_, (k, t, v))| k == key && *t == kind && v == value)
            .map(|(id, _)| *id)
    }
    /// Each `nk::ListRow` that follows another one in the same stack, to the one before it:
    /// the pairs the kit draws a separator between.
    pub(crate) fn separated_rows(&self) -> HashMap<usize, usize> {
        let mut last: HashMap<Option<usize>, usize> = HashMap::new();
        let mut above = HashMap::new();
        for (i, p) in self.placed.iter().enumerate() {
            if let Some(prev) = last.insert(p.parent, i)
                && p.list_row
                && self.placed[prev].list_row
            {
                above.insert(i, prev);
            }
        }
        above
    }
    pub(crate) fn index(&self, key: &Key) -> Option<usize> {
        self.placed.iter().position(|p| &p.key == key)
    }
    /// The panes a node lies in, innermost first.
    fn panes_of(&self, i: usize) -> impl Iterator<Item = usize> + '_ {
        std::iter::successors(self.placed[i].pane, |&p| self.placed[p].pane)
    }

    /// Whether a node is drawn as far as hover and focus go: a control revealed with a pane
    /// while it is under the pointer or holds the focus, a text hidden with one while it is
    /// not, anything else always; and nothing that does not show.
    pub fn shown(&self, i: usize) -> bool {
        self.placed[i].visible().is_some() && self.unhidden(i)
    }

    /// FixedState, or only scrolled out of its region's view: still on the page, where focus
    /// scrolls it back. A modal's launcher may be that, activated through accessibility
    /// rather than under the pointer. Under a reveal it has to show.
    pub(crate) fn on_page(&self, i: usize) -> bool {
        let scrolled_out = || {
            // Its clip is its region's own when nothing between them clips it.
            self.placed[i].scroll.is_some_and(|s| {
                let region = self.placed[s].visible();
                region.is_some() && self.placed[i].clip == region
            })
        };
        (self.placed[i].visible().is_some() || scrolled_out()) && self.unhidden(i)
    }

    /// Not hidden by what reveals or hides it with its pane's hover or focus.
    fn unhidden(&self, i: usize) -> bool {
        match &self.placed[i].what {
            What::Control(c) => c.revealed_with.as_ref().is_none_or(|k| self.hot(k)),
            What::Text { hidden_with, .. } => hidden_with.as_ref().is_none_or(|k| !self.hot(k)),
            _ => true,
        }
    }

    /// Whether a pane is under the pointer or holds the focus: what reveals the controls
    /// `revealed_with` it and hides the texts `hidden_with` it.
    fn hot(&self, pane: &Key) -> bool {
        let Some(p) = self.index(pane) else {
            return false;
        };
        let pointer = self
            .pointer
            .is_some_and(|pt| inside(self.placed[p].rect, pt));
        let focus = self
            .focus
            .as_ref()
            .and_then(|k| self.index(k))
            .is_some_and(|f| self.panes_of(f).any(|q| q == p));
        pointer || focus
    }

    /// The control a press at `pt` would reach, as the view's own pointer finds it: for a
    /// surface that handles a drag itself.
    pub fn control_at(&self, pt: (f64, f64)) -> Option<&Key> {
        self.hit(pt).map(|i| &self.placed[i].key)
    }

    /// The innermost shown, enabled control under a point; a shown scroll bar's lane takes
    /// the point from what lies under it.
    fn hit(&self, pt: (f64, f64)) -> Option<usize> {
        if self.on_bar(pt).is_some() {
            return None;
        }
        let live = |i: &usize| self.enabled(*i) && self.control(*i).pointer && self.shown(*i);
        let drawn = |i: &usize| self.placed[*i].visible().is_some_and(|r| inside(r, pt));
        let exact = self.controls().filter(live).filter(drawn).last();
        // Smaller than `TARGET`, a control takes a click a little around it: what lies there
        // and is no control, or the control it is in, gives way.
        let off = |i: usize| {
            let r = self.placed[i].visible()?;
            let far = |p: f64, at: f64, size: f64| (p - at - size / 2.).abs();
            let (x, y) = (far(pt.0, r[0], r[2]), far(pt.1, r[1], r[3]));
            let near = x <= (r[2] / 2.).max(TARGET / 2.) && y <= (r[3] / 2.).max(TARGET / 2.);
            let cut = self.placed[i].clip.is_some_and(|c| !inside(c, pt));
            (near && !cut).then_some((x - r[2] / 2.).max(0.) + (y - r[3] / 2.).max(0.))
        };
        let around = self
            .controls()
            .filter(live)
            .filter(|&i| exact.is_none_or(|e| i != e && self.under(i, e)))
            .filter_map(|i| Some((i, off(i)?)))
            .min_by(|a, b| a.1.total_cmp(&b.1));
        around.map(|(i, _)| i).or(exact)
    }

    /// What `check` finds wrong in the page as it is laid out, `width` wide: a key used twice,
    /// a control no reader can name, one that falls out of the window, and a text of the app's
    /// own (`said`) that is cut.
    pub(crate) fn audit_layout(
        &self,
        said: &std::collections::BTreeSet<String>,
        width: f64,
    ) -> Vec<String> {
        let mut found: Vec<String> = self
            .component_errors()
            .into_iter()
            .map(|(key, e)| format!("{}: {e}", key.0))
            .collect();
        let mut keys = HashSet::new();
        for (i, p) in self.placed.iter().enumerate() {
            let key = &p.key.0;
            if !keys.insert(key) {
                found.push(format!("the key {key} is used twice"));
            }
            match &p.what {
                What::Control(c) => {
                    if c.name.trim().is_empty() {
                        found.push(format!("{key} has no name for a screen reader"));
                    }
                    let out = p
                        .visible()
                        .is_some_and(|r| r[0] < -1. || r[0] + r[2] > width + 1.);
                    if out && self.shown(i) {
                        found.push(format!("{key} falls out of the window"));
                    }
                }
                What::Text { full, .. } if said.contains(full) && self.shown(i) => {
                    let shown = self.text.get(&p.key).map(|f| f.shown.as_str());
                    if let Some(shown) = shown.filter(|s| s.ends_with('…') && !full.ends_with('…'))
                    {
                        found.push(format!("\"{full}\" is cut to \"{shown}\" ({key})"));
                    }
                }
                _ => {}
            }
        }
        found
    }
    /// The interface glyphs (`nd-` names) the page asks for.
    pub(crate) fn audit_glyphs(&self) -> impl Iterator<Item = (&Key, &str, f64)> {
        self.placed.iter().filter_map(|p| match &p.what {
            What::Icon(icon) if !icon.picture && icon.name.starts_with("nd-") => {
                Some((&p.key, icon.name.as_str(), icon.size))
            }
            _ => None,
        })
    }
    /// The raster `nk::Picture` shows when the node at `i` is the glyph in its place.
    fn ancestor_picture(&self, i: usize) -> Option<&str> {
        let row = self.placed[i].parent?;
        let owner = self.placed[row].parent.unwrap_or(row);
        [row, owner]
            .into_iter()
            .find_map(|at| match self.placed[at].part() {
                Some(crate::Part::Picture(p)) if p.icon.is_some() => Some(p.picture.as_str()),
                _ => None,
            })
    }
    /// What `audit` clicks: every control the pointer reaches at its middle, and where. A
    /// sample held in one state (`shown`) is a picture of a control.
    pub(crate) fn audit_targets(&self) -> Vec<(Key, (f64, f64))> {
        self.controls()
            .filter(|&i| self.enabled(i) && self.control(i).shown.is_none())
            .filter_map(|i| {
                let r = self.placed[i].visible()?;
                let at = (r[0] + r[2] / 2., r[1] + r[3] / 2.);
                (self.hit(at) == Some(i)).then(|| (self.placed[i].key.clone(), at))
            })
            .collect()
    }
    /// Every live control the pointer would reach at its middle, disabled ones included.
    pub(crate) fn audit_controls(&self) -> Vec<crate::audit::Tried> {
        self.controls()
            .filter(|&i| self.control(i).shown.is_none() && self.control(i).pointer)
            .filter(|&i| self.control(i).revealed_with.is_none())
            .filter_map(|i| {
                let rect = self.placed[i].visible()?;
                let at = (rect[0] + rect[2] / 2., rect[1] + rect[3] / 2.);
                let enabled = self.enabled(i);
                if enabled && self.hit(at) != Some(i) {
                    return None;
                }
                let part = self.placed[i].part()?.component();
                let reach = TARGET / 2. - 0.1;
                let takes = |dx: f64, dy: f64| self.hit((at.0 + dx, at.1 + dy)).is_some();
                let roomy = takes(-reach, 0.) && takes(reach, 0.) && takes(0., -reach);
                Some(crate::audit::Tried {
                    key: self.placed[i].key.clone(),
                    rect,
                    at,
                    enabled,
                    roomy: roomy && takes(0., reach),
                    // A plain control (a switch, a checkbox, a card) is pressed as a whole; one
                    // that is swiped away follows the pointer instead.
                    presses: self.control(i).swipe.is_none()
                        && (part.press_behavior().is_some()
                            || matches!(self.placed[i].part(), Some(crate::Part::Surface(_)))),
                    on_press: part.activates_on_press(),
                    // A toggle that is on still flips; a choice already made does nothing, and
                    // neither does the one an accent fill marks (a sidebar's page).
                    selected: part.selected()
                        && (matches!(self.placed[i].part(), Some(crate::Part::Surface(s)) if s.accent)
                            || !matches!(
                                self.control(i).role,
                                crate::Role::Toggle | crate::Role::Check
                            )),
                    shows: part
                        .focus_outline(&self.context(i))
                        .map_or(rect, |outline| outline.bounds),
                })
            })
            .collect()
    }
    /// The controls Tab must stop at: all that take keys, but for a group's, which is one stop.
    pub(crate) fn audit_stops(&self) -> Vec<Key> {
        self.controls()
            .filter(|&i| {
                self.enabled(i)
                    && self.control(i).keys
                    && self.shown(i)
                    && matches!(self.membership(i), Membership::None)
            })
            .map(|i| self.placed[i].key.clone())
            .collect()
    }
    /// Whether the ring has an outline to draw on `key`.
    pub(crate) fn audit_ring(&self, key: &Key) -> bool {
        self.index(key).is_some_and(|i| {
            // A sample held in one state already shows it.
            if self.control(i).shown.is_some() {
                return true;
            }
            self.placed[i]
                .part()
                .and_then(|p| p.component().focus_outline(&self.context(i)))
                .is_some()
        })
    }

    /// The tooltip due where the pointer is, or else on what `rest_on` named or the keyboard
    /// focused (VIEW.md §27). Of the nodes under the pointer the innermost with something to
    /// say speaks, enabled or not, as GTK's: its own tooltip, or else the whole of a text
    /// that shows cut.
    pub fn tooltip(&self) -> Option<TooltipAt> {
        if let Some(pt) = self.pointer
            && self.on_bar(pt).is_none()
            && self.capture.is_none()
        {
            let hit = self.hit(pt);
            let under = (0..self.placed.len()).rev().find_map(|i| {
                let p = &self.placed[i];
                if !self.shown(i) || !p.visible().is_some_and(|r| inside(r, pt)) {
                    return None;
                }
                // A cut text that something else lies over says nothing.
                self.tooltip_of(i).or_else(|| {
                    self.whole_of(i)
                        .filter(|_| hit.is_none() || p.control == hit)
                })
            });
            // Under the pointer with none: the pointer speaks, not the keyboard.
            if under.is_some() || hit.is_some() {
                return under;
            }
        }
        if let Some(i) = self.resting.as_ref().and_then(|k| self.index(k)) {
            return self.tooltip_of(i).or_else(|| self.whole_of(i));
        }
        if !self.focus_visible {
            return None;
        }
        let focus = self.focus.as_ref().and_then(|k| self.index(k))?;
        let mut holders = std::iter::successors(Some(focus), |&i| self.placed[i].parent);
        self.tooltip_of(focus)
            .or_else(|| self.whole_of(focus))
            .or_else(|| holders.find_map(|i| self.tooltip_of(i)))
    }

    /// The thing the pointer is on, for a view that does not take it: the app knows from
    /// elsewhere (the compositor, a view beside).
    pub fn rest_on(&mut self, key: Option<Key>) {
        self.resting = key;
    }

    /// The tooltip node `i` was given.
    fn tooltip_of(&self, i: usize) -> Option<TooltipAt> {
        let p = &self.placed[i];
        if !self.shown(i) {
            return None;
        }
        Some(TooltipAt {
            key: p.key.clone(),
            text: p.tooltip.clone()?,
            rect: p.visible()?,
            pointing: p.tooltip_points,
        })
    }

    /// The whole of the first text cut in node `i`: itself or, in a control, one of its own. A control's own tooltip comes before it, and an excerpt is no name to finish.
    fn whole_of(&self, i: usize) -> Option<TooltipAt> {
        let holder = &self.placed[i];
        let holds = holder.control == Some(i);
        let text = (i..self.placed.len())
            .take_while(|&n| n == i || holds && self.lies_in(n, i))
            .filter(|&n| self.placed[n].control == holder.control)
            .find(|&n| {
                self.shown(n)
                    && matches!(self.placed[n].what, What::Text { .. })
                    && self.text.get(&self.placed[n].key).is_some_and(|f| f.cut)
            })?;
        if let Some(own) = holder.control.and_then(|c| self.tooltip_of(c)) {
            return Some(own);
        }
        let p = &self.placed[text];
        let What::Text { full, .. } = &p.what else {
            return None;
        };
        (full.chars().count() <= LONGEST_WHOLE).then_some(TooltipAt {
            key: p.key.clone(),
            text: full.clone(),
            rect: p.visible()?,
            pointing: false,
        })
    }

    fn lies_in(&self, n: usize, i: usize) -> bool {
        std::iter::successors(self.placed[n].parent, |&p| self.placed[p].parent).any(|p| p == i)
    }

    fn rehover(&mut self) -> bool {
        let before = self.hover.clone();
        self.hover = self
            .pointer
            .and_then(|pt| self.hit(pt))
            .map(|i| self.placed[i].key.clone());
        let mut changed = self.hover != before;
        if changed && let Some(i) = before.as_ref().and_then(|key| self.index(key)) {
            changed |= self
                .component_input(i, |c, cx| c.pointer_leave(cx))
                .is_some_and(|e| e.redraw);
        }
        if let Some(at) = self.pointer
            && let Some(i) = self.hover.as_ref().and_then(|key| self.index(key))
        {
            changed |= self
                .component_input(i, |c, cx| c.pointer_motion(cx, at))
                .is_some_and(|e| e.redraw);
        }
        changed
    }

    /// The pointer moved; whether anything shown changed (a hover, a revealed control, a
    /// card being swiped). A press on a swipeable control that has gone further across than
    /// down, past the claim distance, becomes a swipe: the press is cancelled, so its release
    /// activates nothing, and the card follows the pointer across (VIEW.md §7).
    pub fn pointer_motion(&mut self, x: f64, y: f64) -> bool {
        let revealed = self.revealed();
        self.pointer = Some((x, y));
        #[cfg(feature = "visual-inspector")]
        if self.inspecting() {
            return true;
        }
        if self.bar_motion((x, y)) {
            self.rehover();
            return true;
        }
        if let Some(i) = self.captured().and_then(|key| self.index(key)) {
            let effects = self.component_input(i, |c, cx| c.drag(cx, (x, y)));
            return self.rehover() | effects.is_some_and(|e| e.redraw);
        }
        if let Some(i) = self.press.as_ref().and_then(|k| self.index(k)) {
            self.component_input(i, |c, cx| c.drag(cx, (x, y)));
        }
        let mut swiped = false;
        if let Some(d) = &mut self.drag {
            let (dx, dy) = (x - d.origin.0, y - d.origin.1);
            if !d.claimed && dx.abs() > SWIPE_CLAIM && dx.abs() > dy.abs() {
                d.claimed = true;
                self.press = None;
            }
            if d.claimed {
                d.dx = dx;
                self.motion.swipe_follow(&d.key, dx);
                swiped = true;
            }
        }
        if swiped {
            self.reswipe();
        }
        self.rehover() | (revealed != self.revealed()) | swiped
    }
    /// The pointer left the surface: hover clears and its wash fades, and a swipe in progress
    /// settles back.
    pub fn pointer_leave(&mut self) -> bool {
        let revealed = self.revealed();
        self.pointer = None;
        self.press = None;
        for bar in self.bars.values_mut().filter(|b| !b.dragging()) {
            bar.set_in_lane(false);
        }
        let swiped = self.end_swipe(0., self.now).is_some();
        self.rehover() | (revealed != self.revealed()) | swiped
    }

    /// Ends the drag. A claimed swipe is released `dx` across (0 settles it back), and with
    /// reduced motion a fling reports at once. None: there was no swipe.
    fn end_swipe(&mut self, dx: f64, now: Instant) -> Option<Option<Activated>> {
        let d = self.drag.take().filter(|d| d.claimed)?;
        let motion = self.tokens.as_ref()?.motion;
        let action = self
            .index(&d.key)
            .and_then(|i| self.control(i).swipe.clone())
            .unwrap_or_default();
        let out = self.motion.swipe_release(
            &d.key,
            dx,
            self.bounds[0] + self.bounds[2],
            action,
            now,
            &motion,
        );
        self.reswipe();
        Some(out.map(|action| Activated {
            key: d.key,
            action,
            value: None,
        }))
    }
    /// Flings the cards of these swipeable controls off the surface top to bottom, `stagger`
    /// apart, as a clear-all does (VIEW.md §7); controls that do not show, or are already
    /// gone, are left out. The
    /// last one gone reports `action` from `tick`, or this returns it at once when nothing
    /// shows or motion is reduced.
    pub fn cascade(
        &mut self,
        keys: &[Key],
        stagger: Duration,
        action: impl Into<String>,
        now: Instant,
    ) -> Option<Activated> {
        let mut shown: Vec<(f64, Key)> = keys
            .iter()
            .filter_map(|k| {
                let i = self.index(k)?;
                self.control(i).swipe.as_ref()?;
                let v = self.placed[i]
                    .visible()
                    .filter(|_| self.placed[i].alpha > 0.)?;
                Some((v[1], k.clone()))
            })
            .collect();
        shown.sort_by(|a, b| a.0.total_cmp(&b.0));
        let shown: Vec<Key> = shown.into_iter().map(|(_, k)| k).collect();
        let action = action.into();
        let out = match self.tokens.as_ref().map(|t| t.motion) {
            Some(motion) => self.motion.cascade(
                &shown,
                stagger,
                self.bounds[0] + self.bounds[2],
                action,
                now,
                &motion,
            ),
            None => Some(action),
        };
        self.drag = None;
        self.press = None;
        self.reswipe();
        out.map(|action| Activated {
            key: shown.last().cloned().unwrap_or_else(|| Key::from("")),
            action,
            value: None,
        })
    }
    /// A modal menu closed: hover is recomputed from where the pointer was sampled before
    /// the popup went (`Window::root_pointer_position`, #1030).
    pub fn reconcile_pointer(&mut self, pointer: Option<(f64, f64)>) -> bool {
        match pointer {
            Some((x, y)) => self.pointer_motion(x, y),
            None => self.pointer_leave(),
        }
    }
    /// What hover and focus show and hide: compared before and after an event to tell
    /// whether to draw again.
    fn revealed(&self) -> Vec<bool> {
        let hidden = (0..self.placed.len()).filter(|&i| {
            matches!(
                self.placed[i].what,
                What::Text {
                    hidden_with: Some(_),
                    ..
                }
            )
        });
        self.controls()
            .chain(hidden)
            .map(|i| self.shown(i))
            .collect()
    }

    /// The primary button went down or up, at `now`. A release over the pressed control
    /// activates it; a release elsewhere cancels. A release that ends a swipe flings the card
    /// off past the dismiss distance or settles it back, and activates nothing then (`tick`
    /// reports the fling), except with reduced motion, where the fling lands at once.
    pub fn button(&mut self, pressed: bool, now: Instant) -> Option<Activated> {
        self.button_with_modifiers(pressed, now, nk_wayland::PointerModifiers::default())
    }
    pub fn button_with_modifiers(
        &mut self,
        pressed: bool,
        now: Instant,
        modifiers: nk_wayland::PointerModifiers,
    ) -> Option<Activated> {
        self.wake_caret();
        #[cfg(feature = "visual-inspector")]
        {
            if self.inspecting() {
                if pressed {
                    self.inspector_mark();
                }
                return None;
            }
            let activated = self.press_or_release(pressed, now, modifiers);
            if pressed {
                self.inspector_press();
            }
            activated
        }
        #[cfg(not(feature = "visual-inspector"))]
        self.press_or_release(pressed, now, modifiers)
    }
    /// What is pressed is no longer: a drag took it.
    pub(crate) fn let_go(&mut self) {
        (self.press, self.drag, self.pick_later) = (None, None, None);
        self.last_click = None;
        self.pointer_leave();
        self.pending = true;
    }
    /// What a press at `pt` would report, and the control it lands on. A list's row reports
    /// the list and the row's index; the list where it has none, no value.
    pub(crate) fn pressable(&self, pt: (f64, f64)) -> Option<(Activated, Key)> {
        let i = self.hit(pt)?;
        let key = self.placed[i].key.clone();
        let member = self.placed[i].part()?.component().select_behavior();
        let (owner, value) = match member {
            Some(select) => {
                let owner = self.index(&select.owner)?;
                (owner, Some(Value::Index(select.item)))
            }
            None if self.placed[i].part()?.component().keeps_choice() => (i, None),
            None => (i, self.typed_value(&key)),
        };
        let on = Activated {
            key: self.placed[owner].key.clone(),
            action: self.control(owner).action.clone(),
            value,
        };
        Some((on, key))
    }
    /// The control what is dragged would be let go on, outlined. True when it changes.
    pub(crate) fn set_drop_on(&mut self, key: Option<&Key>) -> bool {
        // A list is outlined by its rows, never as a whole.
        let one = key.and_then(|k| self.index(k)).filter(|&i| {
            let part = self.placed[i].part();
            part.is_some_and(|p| !p.component().keeps_choice())
        });
        let key = one.map(|i| self.placed[i].key.clone());
        let changed = self.drop_on != key;
        self.drop_on = key;
        changed
    }
    /// The top and bottom of what scrolls at `pt`.
    pub(crate) fn scrolls_between(&self, pt: (f64, f64)) -> Option<(f64, f64)> {
        let s = self.regions().filter(|&s| self.over(s, pt)).last()?;
        let r = self.placed[s].rect;
        Some((r[1], r[1] + r[3]))
    }
    /// The secondary button went down where the pointer is: the control there, or the list it is
    /// a row of, and what choosing it for a menu (`Component::context`) told the app.
    pub fn context_press(&mut self) -> (Option<Key>, Option<Activated>) {
        self.last_click = None;
        let Some(i) = self.pointer.and_then(|pt| self.hit(pt)) else {
            return (None, None);
        };
        let at = self.pointer.unwrap_or_default();
        let member = self.placed[i]
            .part()
            .and_then(|p| p.component().select_behavior());
        let (owner, item) = match member {
            Some(select) => match self.index(&select.owner) {
                Some(owner) => (owner, Some(select.item)),
                None => return (None, None),
            },
            None => (i, None),
        };
        let key = self.placed[owner].key.clone();
        self.focus_visible = false;
        let activated = self
            .component_input(owner, |c, cx| c.context(cx, item, at))
            .and_then(|effects| self.activated(owner, effects));
        (Some(key), activated)
    }

    /// What a reader calls the control `key`.
    pub(crate) fn name(&self, key: &Key) -> Option<&str> {
        match &self.placed[self.index(key)?].what {
            What::Control(c) => Some(&c.name),
            _ => None,
        }
    }

    /// The control with the keyboard and where its menu opens: what its focus is drawn round.
    pub fn context_at_focus(&self) -> Option<(Key, Rect)> {
        let key = self.focus.clone()?;
        let i = self.index(&key)?;
        let outline = self.placed[i]
            .part()
            .and_then(|p| p.component().focus_outline(&self.context(i)));
        let r = outline.map_or(self.placed[i].rect, |o| o.bounds);
        let seen = self.placed[i].visible()?;
        Some((key, crate::layout::intersect(r, seen).unwrap_or(seen)))
    }

    fn press_or_release(
        &mut self,
        pressed: bool,
        now: Instant,
        modifiers: nk_wayland::PointerModifiers,
    ) -> Option<Activated> {
        if pressed && let Some((s, g)) = self.pointer.and_then(|pt| self.on_bar(pt)) {
            // The bar's: a press on the empty track jumps there, then drags.
            let key = self.placed[s].key.clone();
            let offset = self.offset(s);
            let y = self.pointer.map_or(0., |p| p.1) as f32;
            let to = self
                .bars
                .entry(key)
                .or_default()
                .press(&g, y, offset as f32);
            self.scroll_by(s, to as f64 - offset);
            self.press = None;
            self.drag = None;
            return None;
        }
        if !pressed && self.bars.values_mut().any(|b| b.release()) {
            self.bars_busy = true;
            return None;
        }
        if !pressed && let Some(key) = self.captured().cloned() {
            self.press = None;
            self.drag = None;
            let i = self.index(&key)?;
            let at = self.pointer.unwrap_or_default();
            let effects = self.component_input(i, |c, cx| c.release(cx, at))?;
            return self.activated(i, effects);
        }
        if pressed {
            let i = self.hover.as_ref().and_then(|k| self.index(k))?;
            let at = self.pointer.unwrap_or_default();
            let key = self.placed[i].key.clone();
            self.clicks = if self.last_click.as_ref().is_some_and(|(k, t, pt)| {
                k == &key
                    && self
                        .double_click
                        .or_else(|| self.tokens.as_ref().map(|t| t.double_click))
                        .is_some_and(|span| now.saturating_duration_since(*t) <= span)
                    && (pt.0 - at.0).abs() <= 4.
                    && (pt.1 - at.1).abs() <= 4.
            }) {
                self.clicks.saturating_add(1)
            } else {
                1
            };
            self.last_click = Some((key.clone(), now, at));
            if let Some(select) = self.placed[i]
                .part()
                .and_then(|p| p.component().select_behavior())
            {
                let owner = self.index(&select.owner)?;
                self.press = Some(key);
                self.focus_visible = false;
                let state = self.components.get(&select.owner);
                let part = self.placed[owner].part()?;
                self.pick_later = part
                    .component()
                    .keeps_picked(state, select.item, modifiers)
                    .then_some((at, modifiers));
                if self.pick_later.is_some() {
                    return None;
                }
                let effects =
                    self.component_input(owner, |c, cx| c.pick(cx, select.item, at, modifiers))?;
                return self.activated(owner, effects);
            }
            let effects = self.component_input(i, |c, cx| {
                if let Some(press) = c.press_behavior() {
                    press.arm(cx);
                    cx.effects.focus = c.press_focus();
                    if c.activates_on_press() {
                        c.activate(cx);
                    }
                } else {
                    c.press_with_modifiers(cx, at, modifiers);
                }
            })?;
            self.press = effects.arm.then_some(key.clone());
            self.focus_visible = false;
            if self.text_input().focused {
                if self.focus.as_ref() != Some(&key) {
                    self.blur_key(self.focus.clone());
                }
                self.focus = Some(key.clone());
            }
            self.drag = self
                .press
                .as_ref()
                .zip(self.pointer)
                .filter(|_| self.control(i).swipe.is_some())
                .map(|(key, origin)| Drag {
                    key: key.clone(),
                    origin,
                    dx: 0.,
                    claimed: false,
                });
            return self.activated(i, effects);
        }
        let dx = self.drag.as_ref().map_or(0., |d| d.dx);
        if let Some(flung) = self.end_swipe(dx, now) {
            return flung;
        }
        self.drag = None;
        let pressed = self.press.take()?;
        let i = self.pointer.and_then(|pt| self.hit(pt))?;
        if self.placed[i].key != pressed {
            return None;
        }
        if self.placed[i]
            .part()
            .is_some_and(|p| p.component().select_behavior().is_some())
        {
            // The owner had it all on the press, but for one of several chosen.
            self.pending = true;
            let (at, modifiers) = self.pick_later.take()?;
            let select = self.placed[i].part()?.component().select_behavior()?;
            let owner = self.index(&select.owner)?;
            let effects =
                self.component_input(owner, |c, cx| c.pick(cx, select.item, at, modifiers))?;
            return self.activated(owner, effects);
        }
        let at = self.pointer.unwrap_or_default();
        let effects = self.component_input(i, |c, cx| {
            if c.press_behavior().is_some() {
                // One that activated on the press has nothing left for the release.
                if !c.activates_on_press() {
                    c.activate(cx);
                }
            } else {
                c.release(cx, at);
            }
        })?;
        self.activated(i, effects)
    }

    /// What Tab stops at, in order: each control that takes keys, a choice group once.
    fn tab_stops(&self) -> Vec<usize> {
        let order: Vec<usize> = self
            .controls()
            .filter(|&i| self.enabled(i) && self.control(i).keys)
            .collect();
        self.stops_of(&order)
            .into_iter()
            .map(|j| order[j])
            .collect()
    }
    /// The run of `order` that position `j` is in: its choice group, or itself.
    fn run_of(&self, order: &[usize], j: usize) -> std::ops::RangeInclusive<usize> {
        let grouped = |j: usize| !matches!(self.membership(order[j]), Membership::None);
        let joined = |j: usize| match (self.membership(order[j]), self.membership(order[j + 1])) {
            (Membership::Adjacent { .. }, Membership::Adjacent { .. }) => true,
            (Membership::Named { key: a, .. }, Membership::Named { key: b, .. })
            | (Membership::List { key: a, .. }, Membership::List { key: b, .. })
            | (Membership::Grid { key: a, .. }, Membership::Grid { key: b, .. })
            | (Membership::Strip { key: a, .. }, Membership::Strip { key: b, .. }) => a == b,
            _ => false,
        };
        let (mut a, mut b) = (j, j);
        while a > 0 && grouped(a - 1) && joined(a - 1) {
            a -= 1;
        }
        while b + 1 < order.len() && grouped(b + 1) && joined(b) {
            b += 1;
        }
        a..=b
    }
    /// The positions of `order` Tab stops at. A choice group is one: its chosen item, else its
    /// first.
    fn stops_of(&self, order: &[usize]) -> Vec<usize> {
        let grouped = |j: usize| !matches!(self.membership(order[j]), Membership::None);
        (0..order.len())
            .filter(|&j| {
                if !grouped(j) {
                    return true;
                }
                let g = self.run_of(order, j);
                match g.clone().find(|&r| {
                    matches!(
                        self.membership(order[r]),
                        Membership::Adjacent { selected: true }
                            | Membership::Named { selected: true, .. }
                            | Membership::List { selected: true, .. }
                            | Membership::Grid { selected: true, .. }
                            | Membership::Strip { selected: true, .. }
                    )
                }) {
                    Some(chosen) => chosen == j,
                    None => *g.start() == j,
                }
            })
            .collect()
    }
    /// Whether Tab (or, `back`, Shift+Tab) has nothing further in this view: the focus is on
    /// the last stop, or the first.
    pub(crate) fn tab_leaves(&self, back: bool) -> bool {
        let order: Vec<usize> = self
            .controls()
            .filter(|&i| self.enabled(i) && self.control(i).keys)
            .collect();
        let at = self
            .focus
            .as_ref()
            .and_then(|f| order.iter().position(|&i| &self.placed[i].key == f));
        let Some(at) = at else {
            // Nothing focused: Tab starts here, Shift+Tab goes to the other view's end.
            return back || order.is_empty();
        };
        let run = self.run_of(&order, at);
        let stops = self.stops_of(&order);
        let end = if back { stops.first() } else { stops.last() };
        end.is_none_or(|s| run.contains(s))
    }
    pub(crate) fn takes_tab(&self) -> bool {
        !self.tab_stops().is_empty()
    }
    /// Tab and Shift+Tab move focus through every enabled control in tree order, revealed or
    /// not, with one stop per choice group. Enter or Space activates the focused control.
    /// Arrows choose within radio groups and move focus within lists.
    pub fn key(&mut self, k: KeyInput) -> Option<Activated> {
        let before = self.focus.clone();
        let result = self.key_inner(k);
        if before != self.focus {
            self.blur_key(before);
        }
        result
    }
    fn key_inner(&mut self, k: KeyInput) -> Option<Activated> {
        let ring = self.focus_visible;
        if let Some(i) = self.focus.as_ref().and_then(|key| self.index(key))
            && let Some(effects) = self.component_input(i, |c, cx| {
                if let Some(press) = c.press_behavior() {
                    press.key(cx, k, |cx| c.activate(cx));
                }
                // A key the attached `Press` leaves is the widget's: a combo box's arrows.
                if !cx.effects.handled {
                    c.key(cx, k);
                }
            })
            && effects.handled
        {
            // A key never hides the ring, even where it moves the focus as a press would.
            self.focus_visible = ring || effects.keyboard_focus;
            return self.activated(i, effects);
        }
        if let Some(chosen) = self.strip_end(k) {
            return chosen;
        }
        if matches!(
            k,
            KeyInput::PageUp | KeyInput::PageDown | KeyInput::Home | KeyInput::End
        ) {
            let s = self.key_region()?;
            let (offset, h) = (self.offset(s), self.placed[s].rect[3]);
            let delta = match k {
                KeyInput::PageUp => -PAGE * h,
                KeyInput::PageDown => PAGE * h,
                KeyInput::Home => -offset,
                _ => f64::INFINITY,
            };
            self.scroll_by(s, delta);
            return None;
        }
        // A control the keys pass by (`pointer_only`) is not in the order: a group on either
        // side of it stays one.
        let order: Vec<usize> = self
            .controls()
            .filter(|&i| self.enabled(i) && self.control(i).keys)
            .collect();
        if order.is_empty() {
            return None;
        }
        let at = self
            .focus
            .as_ref()
            .and_then(|f| order.iter().position(|&i| &self.placed[i].key == f));
        // Adjacent radios and named choices each share a single Tab stop.
        let grouped = |j: usize| !matches!(self.membership(order[j]), Membership::None);
        let run = |j: usize| self.run_of(&order, j);
        match k {
            KeyInput::Left | KeyInput::Right | KeyInput::Up | KeyInput::Down => {
                // A search field and the list of its suggestions are one column to the arrows.
                if let Some(next) = self.suggestion_step(&order, at, k) {
                    let i = order[next];
                    self.focus = Some(self.placed[i].key.clone());
                    self.focus_visible = true;
                    self.scroll_to_focus(i);
                    return None;
                }
                // A list moves focus. A radio group also changes its choice.
                let a = at.filter(|&a| grouped(a))?;
                let g = run(a);
                // A grid moves focus across its rows and down its columns.
                if let Membership::Grid { columns, .. } = self.membership(order[a]) {
                    let (first, last, columns) = (*g.start(), *g.end(), columns.max(1));
                    let next = match k {
                        KeyInput::Left if a > first => a - 1,
                        KeyInput::Right if a < last => a + 1,
                        KeyInput::Up if a >= first + columns => a - columns,
                        KeyInput::Down if a + columns <= last => a + columns,
                        _ => return None,
                    };
                    let i = order[next];
                    self.focus = Some(self.placed[i].key.clone());
                    self.focus_visible = true;
                    self.scroll_to_focus(i);
                    return None;
                }
                if matches!(self.membership(order[a]), Membership::List { .. }) {
                    let next = match k {
                        KeyInput::Up if a > *g.start() => a - 1,
                        KeyInput::Down if a < *g.end() => a + 1,
                        _ => return None,
                    };
                    let i = order[next];
                    self.focus = Some(self.placed[i].key.clone());
                    self.focus_visible = true;
                    self.scroll_to_focus(i);
                    return None;
                }
                // A strip stops at its ends.
                if matches!(self.membership(order[a]), Membership::Strip { .. }) {
                    let next = match k {
                        KeyInput::Left | KeyInput::Up if a > *g.start() => a - 1,
                        KeyInput::Right | KeyInput::Down if a < *g.end() => a + 1,
                        _ => return None,
                    };
                    return self.choose_member(order[next]);
                }
                let (first, n) = (*g.start(), g.end() - g.start() + 1);
                let step = if matches!(k, KeyInput::Left | KeyInput::Up) {
                    n - 1
                } else {
                    1
                };
                let i = order[first + (a - first + step) % n];
                self.focus = Some(self.placed[i].key.clone());
                self.focus_visible = true;
                self.scroll_to_focus(i);
                Some(Activated {
                    key: self.placed[i].key.clone(),
                    action: self.control(i).action.clone(),
                    value: self.typed_value(&self.placed[i].key),
                })
            }
            KeyInput::Tab | KeyInput::ShiftTab => {
                let stops = self.stops_of(&order);
                let n = stops.len();
                let here = at.map(|a| {
                    let g = if grouped(a) { run(a) } else { a..=a };
                    stops.iter().position(|s| g.contains(s)).unwrap_or(0)
                });
                let next = match (here, k) {
                    (None, KeyInput::Tab) => 0,
                    (None, _) => n - 1,
                    (Some(a), KeyInput::Tab) => (a + 1) % n,
                    (Some(a), _) => (a + n - 1) % n,
                };
                let i = order[stops[next]];
                self.focus = Some(self.placed[i].key.clone());
                self.focus_visible = true;
                self.scroll_to_focus(i);
                self.arrive(i);
                None
            }
            KeyInput::Activate => {
                let i = order[at?];
                Some(Activated {
                    key: self.placed[i].key.clone(),
                    action: self.control(i).action.clone(),
                    value: self.typed_value(&self.placed[i].key),
                })
            }
            _ => None,
        }
    }

    /// Focus moves to a choice of a group and chooses it, as an arrow does.
    fn choose_member(&mut self, i: usize) -> Option<Activated> {
        self.focus = Some(self.placed[i].key.clone());
        self.focus_visible = true;
        self.scroll_to_focus(i);
        Some(Activated {
            key: self.placed[i].key.clone(),
            action: self.control(i).action.clone(),
            value: self.typed_value(&self.placed[i].key),
        })
    }
    /// Home and End (or the line's ends) on a strip's choice choose its first and last. None:
    /// the key is not that, or the focus is on no strip. Some(None): already at that end.
    fn strip_end(&mut self, k: KeyInput) -> Option<Option<Activated>> {
        let first = match k {
            KeyInput::Home | KeyInput::LineStart => true,
            KeyInput::End | KeyInput::LineEnd => false,
            _ => return None,
        };
        let order: Vec<usize> = self
            .controls()
            .filter(|&i| self.enabled(i) && self.control(i).keys)
            .collect();
        let focus = self.focus.as_ref()?;
        let a = order.iter().position(|&i| &self.placed[i].key == focus)?;
        let Membership::Strip { key, .. } = self.membership(order[a]) else {
            return None;
        };
        let same = |j: usize| matches!(self.membership(order[j]), Membership::Strip { key: k, .. } if k == key);
        let mut end = a;
        if first {
            while end > 0 && same(end - 1) {
                end -= 1;
            }
        } else {
            while end + 1 < order.len() && same(end + 1) {
                end += 1;
            }
        }
        Some((end != a).then(|| self.choose_member(order[end])).flatten())
    }

    /// The wheel or the touchpad scrolled the innermost region under the pointer. False when
    /// it could not move (nothing under the pointer scrolls, or it is at that end). The new
    /// offset is laid out at the next `tick`.
    pub fn scroll(&mut self, by: ScrollBy) -> bool {
        let Some(pt) = self.pointer else {
            return false;
        };
        if let Some(i) = self.hit(pt) {
            let pixels = by.pixels(self.placed[i].rect[3]);
            if self
                .component_input(i, |c, cx| c.scroll(cx, pixels))
                .is_some_and(|o| o.handled)
            {
                return true;
            }
        }
        let Some(s) = self.regions().filter(|&s| self.over(s, pt)).last() else {
            return false;
        };
        self.scroll_by(s, by.pixels(self.placed[s].rect[3]))
    }

    /// Scrolled sideways: only a component that scrolls across takes it.
    pub fn scroll_across(&mut self, by: ScrollBy) -> bool {
        let Some(i) = self.pointer.and_then(|pt| self.hit(pt)) else {
            return false;
        };
        let pixels = by.pixels(self.placed[i].rect[2]);
        self.component_input(i, |c, cx| c.scroll_across(cx, pixels))
            .is_some_and(|o| o.handled)
    }

    /// Reveal a content-space rectangle with the least vertical scroll, clamped to content.
    pub fn reveal_rect(&mut self, key: &Key, rect: Rect) -> bool {
        let Some(s) = self
            .index(key)
            .filter(|&s| matches!(self.placed[s].what, What::Scroll { .. }))
        else {
            return false;
        };
        if rect.iter().any(|v| !v.is_finite()) || rect[3] < 0. {
            return false;
        }
        let offset = self.offset(s);
        let height = self.placed[s].rect[3];
        let floating = match self.placed[s].what {
            What::Scroll { floating, .. } => floating,
            _ => 0.,
        };
        let target = crate::layout::reveal_under(offset, height, floating, rect[1], rect[3]);
        self.scroll_by(s, target - offset)
    }
    /// The surface scrolled the region `key` itself, the pointer anywhere: a panel whose
    /// wheel the surface routes, or one that brings something of its own into view. False
    /// when it could not move. Laid out at the next `tick` or layout, as a wheel's.
    pub fn scroll_region(&mut self, key: &Key, by: ScrollBy) -> bool {
        let Some(s) = self
            .index(key)
            .filter(|&s| matches!(self.placed[s].what, What::Scroll { .. }))
        else {
            return false;
        };
        self.scroll_by(s, by.pixels(self.placed[s].rect[3]))
    }
    #[cfg(any(test, feature = "testing"))]
    pub fn component_instance(&self, key: &Key) -> u64 {
        self.components.instance(key)
    }
    /// A region's offset: what was asked since the last layout, else what was laid out.
    pub fn scroll_offset(&self, key: &Key) -> Option<f64> {
        let s = self
            .index(key)
            .filter(|&s| matches!(self.placed[s].what, What::Scroll { .. }))?;
        Some(self.offset(s))
    }

    /// What of a scroll region's content shows: its offset and its viewport's height. The
    /// surface builds the rows inside it and leaves placeholders for the rest (VIEW.md §8).
    pub fn window(&self, key: &Key) -> Option<(f64, f64)> {
        let s = self.index(key)?;
        matches!(self.placed[s].what, What::Scroll { .. })
            .then(|| (self.offset(s), self.placed[s].rect[3]))
    }

    /// How far what scrolls at the very top of the view has gone past it: 0 at rest, and where
    /// nothing that scrolls starts there.
    pub(crate) fn gone_past_top(&self) -> f64 {
        self.regions()
            .filter(|&s| self.placed[s].rect[1] <= 0.5 && self.shown(s))
            .map(|s| self.offset(s))
            .fold(0., f64::max)
    }
    fn regions(&self) -> impl Iterator<Item = usize> + '_ {
        self.placed
            .iter()
            .enumerate()
            .filter(|(_, p)| matches!(p.what, What::Scroll { .. }) && p.alpha > 0.)
            .map(|(i, _)| i)
    }
    fn over(&self, s: usize, pt: (f64, f64)) -> bool {
        self.placed[s].visible().is_some_and(|r| inside(r, pt))
    }
    /// A region's offset: what input asked for since the last layout, or what was laid out.
    fn offset(&self, s: usize) -> f64 {
        let p = &self.placed[s];
        self.offsets.get(&p.key).copied().unwrap_or(match p.what {
            What::Scroll { offset, .. } => offset,
            _ => 0.,
        })
    }
    /// Moves region `s` by `delta`, within its content and on the device grid. False when it
    /// could not move. Its bar shows.
    fn scroll_by(&mut self, s: usize, delta: f64) -> bool {
        let What::Scroll { content, .. } = self.placed[s].what else {
            return false;
        };
        let old = self.offset(s);
        let max = (content - self.placed[s].rect[3]).max(0.);
        let to = ((old + delta).clamp(0., max) * self.scale).round() / self.scale;
        if to == old {
            return false;
        }
        let key = self.placed[s].key.clone();
        self.offsets.insert(key.clone(), to);
        self.pending = true;
        self.bars.entry(key).or_default().reveal();
        self.bars_busy = true;
        true
    }
    /// The region the scroll keys act on: the focus's, else the pointer's, else the first.
    fn key_region(&self) -> Option<usize> {
        let focus = self.focus.as_ref().and_then(|k| self.index(k));
        focus
            .and_then(|f| self.placed[f].scroll)
            .or_else(|| {
                let pt = self.pointer?;
                self.regions().filter(|&s| self.over(s, pt)).last()
            })
            .or_else(|| self.regions().next())
    }
    /// Brings the chosen entry of each region that follows its choice into view when it
    /// changed since the last layout, or when the region was resized while it showed
    /// (`Scroll::follows_choice`). True when one was.
    fn follow_choices(&mut self) -> bool {
        let regions: Vec<usize> = (0..self.placed.len())
            .filter(|&s| {
                matches!(
                    self.placed[s].what,
                    What::Scroll {
                        follows_choice: true,
                        ..
                    }
                )
            })
            .collect();
        let mut followed = false;
        for s in regions {
            let region = self.placed[s].key.clone();
            let chosen = self.controls().find(|&i| {
                self.placed[i].scroll == Some(s)
                    && self.placed[i]
                        .part()
                        .is_some_and(|p| p.component().selected())
            });
            let Some(i) = chosen else {
                self.chosen.remove(&region);
                continue;
            };
            let height = self.placed[s].rect[3];
            let follow = match self.chosen.get(&region) {
                Some((key, was, shown)) if *key == self.placed[i].key => {
                    *shown && (was - height).abs() > 0.5
                }
                _ => true,
            };
            if follow {
                self.scroll_to_focus(i);
                followed = true;
            }
            self.chosen
                .insert(region, (self.placed[i].key.clone(), height, false));
        }
        followed
    }
    /// Notes, after the last layout, whether each followed region's chosen entry shows.
    fn note_choices_shown(&mut self) {
        let keys: Vec<Key> = self.chosen.keys().cloned().collect();
        for region in keys {
            let (Some(s), Some(i)) = (
                self.index(&region),
                self.chosen.get(&region).and_then(|c| self.index(&c.0)),
            ) else {
                continue;
            };
            let (r, v) = (self.placed[i].rect, self.placed[s].rect);
            let shown = r[1] >= v[1] - 0.5 && r[1] + r[3] <= v[1] + v[3] + 0.5;
            if let Some(c) = self.chosen.get_mut(&region) {
                c.1 = v[3];
                c.2 = shown;
            }
        }
    }
    /// Keyboard focus that lands on a control out of its region's view scrolls it in, by as
    /// little as shows it (GTK's viewport did the same).
    fn scroll_to_focus(&mut self, i: usize) {
        let Some(s) = self.placed[i].scroll else {
            return;
        };
        let (mut r, mut v) = (self.placed[i].rect, self.placed[s].rect);
        // What floats over the region's top hides what lies under it.
        if let What::Scroll { floating, .. } = self.placed[s].what {
            let f = floating.min(v[3]);
            v = [v[0], v[1] + f, v[2], v[3] - f];
        }
        // Revealing only the input box cuts off an external keyboard outline.
        // Keep the original target (notably a list's viewport), plus any outline
        // outside it. Inner outline clips still apply; ancestor clips must not
        // shrink this reveal request before it has brought the control into view.
        if self.interaction(i).focus_ring
            && let Some(outline) = self.placed[i]
                .part()
                .and_then(|part| part.component().focus_outline(&self.context(i)))
        {
            let style = &self.tokens.as_ref().expect("laid view").focus;
            let outside = style.outside(outline.bounds);
            let outside = outline.clip.map_or(Some(outside), |clip| {
                crate::layout::intersect(outside, clip)
            });
            if let Some(b) = outside {
                let x = r[0].min(b[0]);
                let y = r[1].min(b[1]);
                r = [
                    x,
                    y,
                    (r[0] + r[2]).max(b[0] + b[2]) - x,
                    (r[1] + r[3]).max(b[1] + b[3]) - y,
                ];
            }
        }
        let delta = if r[1] < v[1] {
            r[1] - v[1]
        } else if r[1] + r[3] > v[1] + v[3] {
            (r[1] + r[3] - v[1] - v[3]).min(r[1] - v[1])
        } else {
            0.
        };
        if delta != 0. {
            self.scroll_by(s, delta);
        }
    }

    /// A region's bar, where it sits: its viewport at the region's visible rect, with the
    /// curve of its pane's corner at an end the region shares with that pane.
    fn bar_geometry(&self, s: usize) -> Option<BarGeometry> {
        let t = self.tokens.as_ref()?;
        let p = &self.placed[s];
        let What::Scroll {
            content, floating, ..
        } = p.what
        else {
            return None;
        };
        let v = p.visible()?;
        let (mut top, mut bottom) = (0., 0.);
        if let Some(q) = p.pane {
            let pane = &self.placed[q];
            if let What::Pane(c) = &pane.what {
                let r = c.of(pane.rect[2], pane.rect[3], &t.radii) as f32;
                let (y0, y1) = (pane.rect[1], pane.rect[1] + pane.rect[3]);
                if (v[1] - y0).abs() < 0.5 {
                    top = r;
                }
                if (v[1] + v[3] - y1).abs() < 0.5 {
                    bottom = r;
                }
            }
        }
        // The bar starts below what floats over the region's top.
        let top = top.max(floating as f32);
        t.scrollbar
            .geometry(rect(&v), content as f32, self.offset(s) as f32, top, bottom)
    }
    /// The innermost region whose shown bar's lane holds a point, and where its bar sits.
    fn on_bar(&self, pt: (f64, f64)) -> Option<(usize, BarGeometry)> {
        let regions: Vec<usize> = self.regions().collect();
        regions.into_iter().rev().find_map(|s| {
            let shown = self
                .bars
                .get(&self.placed[s].key)
                .is_some_and(|b| b.shown());
            let g = self.bar_geometry(s).filter(|_| shown)?;
            in_lane(&g, pt).then_some((s, g))
        })
    }
    /// The pointer moved: a bar being dragged takes it (true); otherwise the regions under it
    /// show their bars, and each bar learns whether the pointer is on its lane.
    fn bar_motion(&mut self, pt: (f64, f64)) -> bool {
        let regions: Vec<usize> = self.regions().collect();
        for &s in &regions {
            let key = self.placed[s].key.clone();
            let Some(g) = self.bar_geometry(s) else {
                continue;
            };
            if let Some(to) = self.bars.get(&key).and_then(|b| b.drag_to(&g, pt.1 as f32)) {
                let offset = self.offset(s);
                self.scroll_by(s, to as f64 - offset);
                return true;
            }
        }
        for s in regions {
            let key = self.placed[s].key.clone();
            let lane = self.bar_geometry(s).is_some_and(|g| in_lane(&g, pt));
            let over = self.over(s, pt);
            let bar = self.bars.entry(key).or_default();
            bar.set_in_lane(lane);
            if over {
                bar.reveal();
                self.bars_busy = true;
            }
        }
        false
    }

    fn id(&mut self, key: &Key) -> u32 {
        let next = self.id_base + self.ids.len() as u32;
        let used: HashSet<u32> = self.ids.values().copied().collect();
        *self
            .ids
            .entry(key.clone())
            .or_insert_with(|| (next..).find(|n| !used.contains(n)).unwrap_or(next))
    }

    /// The silhouette the glass of the group at `g` is drawn as.
    fn fusion(&self, g: usize, tokens: &Tokens) -> nk_wayland::Fusion {
        nk_wayland::Fusion {
            // One number per group on the surface: a view's region ids start apart too.
            group: self.id_base + g as u32 + 1,
            spacing: tokens.glass_group.spacing,
            merge: self.motion.groups.merge(&self.placed[g].key),
        }
    }
    /// The panes that left a group of glass and are still going back into it.
    fn leaving<'a>(&'a self, tokens: &'a Tokens) -> impl Iterator<Item = DeclaredPane> + 'a {
        self.placed
            .iter()
            .enumerate()
            .filter(|(_, p)| p.glass_change.is_some() && p.formed > 0.)
            .flat_map(move |(g, p)| {
                self.motion.groups.ghosts(&p.key).map(move |(key, ghost)| {
                    let [x, y, width, height] = ghost.rect;
                    DeclaredPane {
                        key: key.clone(),
                        pane: Pane {
                            x,
                            y,
                            width,
                            height,
                            radius: ghost.corner.of(width, height, &tokens.radii),
                            exponent: 2.,
                            pointer: None,
                        },
                        clip: p.clip,
                        opacity: p.formed,
                        kind: ghost.kind,
                        fusion: Some(self.fusion(g, tokens)),
                    }
                })
            })
    }

    /// The panes inside the viewport, and the state regions in Hyalo's order: per pane, the
    /// shown washes by priority (press, hover, fading, markers), never more than eight, then
    /// every other control at rest (alpha 0, so a hover fades in).
    pub fn frame(&mut self, tokens: &Tokens, now: Instant) -> Declaration {
        self.caret_on = self.caret_phase(now).0;
        self.set_clock(now);
        let washes = &tokens.washes;
        let fade = Duration::from_millis(washes.fade_ms as u64);
        self.fading.retain(|_, until| *until > now);
        let viewport = self.bounds;
        let panes = self
            .placed
            .iter()
            .filter_map(|p| match (&p.what, p.visible()) {
                (What::Pane(c), Some(v)) if p.formed > 0. && overlaps(v, viewport) => {
                    let r = p.rect;
                    Some(DeclaredPane {
                        key: p.key.clone(),
                        pane: Pane {
                            x: r[0],
                            y: r[1],
                            width: r[2],
                            height: r[3],
                            radius: c.of(r[2], r[3], &tokens.radii),
                            exponent: 2.,
                            pointer: None,
                        },
                        // What shows of it. A view that is its whole surface also cuts it at
                        // the surface's edge: a window's sidebar sliding out draws no glass
                        // past the window. A panel's view does not, so a card swiped off it
                        // leaves with its glass.
                        clip: if self.whole {
                            crate::layout::intersect(v, viewport)
                        } else {
                            Some(v)
                        }
                        .filter(|c| *c != r),
                        opacity: p.formed,
                        kind: p.glass_kind,
                        fusion: p.glass_group.map(|g| self.fusion(g, tokens)),
                    })
                }
                _ => None,
            })
            .chain(self.leaving(tokens))
            .collect();
        // What one control asks of the glass; priority 4 is rest.
        struct Asked {
            priority: u8,
            pane: Option<usize>,
            control: usize,
            wash: [f64; 4],
            solid: bool,
        }
        let mut regions: Vec<Asked> = vec![];
        for i in self.controls().collect::<Vec<_>>() {
            if !self.shown(i)
                || !self.placed[i]
                    .visible()
                    .is_some_and(|r| overlaps(r, viewport))
            {
                continue;
            }
            let Some(((priority, wash), solid)) = self.placed[i].part().and_then(|p| {
                let read = self.context(i);
                let glass = p.component().glass(&Read {
                    look: tokens
                        .with_types(read.look.types)
                        .on(self.placed[i].glass_kind),
                    ..read
                });
                glass.lit.map(|lit| (lit, glass.solid))
            }) else {
                continue;
            };
            regions.push(Asked {
                priority,
                pane: self.placed[i].pane,
                control: i,
                wash,
                solid,
            });
        }
        regions.sort_by_key(|r| r.priority);
        let mut spent: HashMap<Option<usize>, usize> = HashMap::new();
        let mut dropped = 0;
        let mut over = None;
        let on_glass = self.on_glass;
        // Hyalo's budget is per pane of glass; what is off glass the view paints, unbudgeted.
        for r in regions
            .iter_mut()
            .filter(|r| r.priority < 4 && (r.pane.is_some() || on_glass))
        {
            let n = spent.entry(r.pane).or_default();
            if *n >= crate::Frame::BUDGET {
                r.wash[3] = 0.;
                dropped += 1;
                over = r.pane;
            } else {
                *n += 1;
            }
        }
        if dropped > 0 && !self.overflow_logged {
            eprintln!(
                "nk-view: {dropped} state washes over the budget of {} per pane were dropped ({})",
                crate::Frame::BUDGET,
                over.map_or("", |i| self.placed[i].key.0.as_str())
            );
            self.overflow_logged = true;
        }
        let mut states = vec![];
        let mut lit = HashSet::new();
        self.painted.clear();
        for Asked {
            pane,
            control: i,
            wash,
            solid,
            ..
        } in regions
        {
            let key = self.placed[i].key.clone();
            if wash[3] > 0. {
                lit.insert(key.clone());
            } else if self.lit.contains(&key) {
                self.fading.insert(key.clone(), now + fade);
            }
            let Some(r) = self.silhouette(i) else {
                continue;
            };
            let corner = self.placed[i]
                .part()
                .map(|p| p.component().corner())
                .unwrap_or(crate::Corner::Pill);
            // A field that frames its editor has that frame's corner.
            let radius = self.placed[i]
                .part()
                .and_then(|p| p.component().editor_radius(self.context(i).look, r))
                .unwrap_or_else(|| corner.of(r[2], r[3], &tokens.radii));
            if pane.is_none() && !on_glass {
                if wash[3] > 0. {
                    self.painted.insert(i, (r, radius, wash));
                }
                continue;
            }
            states.push(StateRegion {
                id: self.id(&key),
                bounds: MaterialRect {
                    x: r[0],
                    y: r[1],
                    width: r[2],
                    height: r[3],
                },
                radius,
                wash,
                levels: if solid {
                    Some(StateRegion::solid(wash))
                } else {
                    tokens.on(self.placed[i].glass_kind).washes.levels_of(wash)
                },
                fade_ms: washes.fade_ms,
            });
        }
        self.lit = lit;
        let mut frame = Declaration { panes, states };
        self.split_over(&mut frame);
        frame
    }

    /// The semantic tree: `root` holds a panel per pane and, in tree order, each control (by
    /// its name) and each text outside a control (by its whole text, never its cut). Ids
    /// start at `first_id` and stay with their node's key and role while the view lives, so
    /// a rebuild that moves, adds or drops nodes never hands a reader's id to another node.
    /// The first reader id `semantics` has not given out yet.
    pub(crate) fn next_semantic_id(&self) -> NodeId {
        self.next_semantic
    }

    pub fn semantics(&mut self, root: nk_a11y::Node, first_id: NodeId) -> Tree {
        let mut nodes = std::collections::BTreeMap::new();
        let root_id = root.id;
        nodes.insert(root_id, root);
        let mut ids: HashMap<usize, NodeId> = HashMap::new();
        let mut options = HashMap::new();
        let mut published_controls = HashMap::new();
        self.next_semantic = self.next_semantic.max(first_id);
        for i in 0..self.placed.len() {
            if !self.in_semantics(i) {
                continue;
            }
            let p = &self.placed[i];
            let mut children = Vec::<SemanticChild>::new();
            let mut node = match &p.what {
                What::ListBox(name) => nk_a11y::Node::new(0, nk_a11y::Role::ListBox, name.clone()),
                What::Region(role, name, description) => {
                    let mut n = nk_a11y::Node::new(0, role.a11y(), name.clone());
                    n.description = description.clone();
                    n
                }
                What::Pane(_) | What::Frame(_) => match &p.notice {
                    Some(notice) => {
                        let mut n = nk_a11y::Node::new(
                            0,
                            if notice.alert {
                                nk_a11y::Role::Alert
                            } else {
                                nk_a11y::Role::Notification
                            },
                            notice.name.clone(),
                        );
                        n.description = notice.description.clone();
                        n
                    }
                    None => nk_a11y::Node::new(0, nk_a11y::Role::Panel, ""),
                },
                What::Scroll { .. } => nk_a11y::Node::new(0, nk_a11y::Role::ScrollPane, ""),
                What::Control(c) => {
                    let mut n = nk_a11y::Node::new(0, a11y_role(c.role), c.name.clone());
                    n.description = c.description.clone();
                    if c.role == Role::Menu {
                        n.states.expandable = true;
                        n.states.expanded = c.selected();
                    }
                    n.states.disabled = !c.enabled;
                    n.states.focused = self.focus.as_ref() == Some(&p.key);
                    n.actions = vec![Action::Focus, Action::Activate];
                    if let Some(part) = &c.part {
                        part.component()
                            .semantics(&self.context(i), &mut n, &mut children);
                    }
                    if c.enabled {
                        for (name, label) in &c.reader_actions {
                            n.actions.push(Action::Named(name));
                            n.action_labels.insert((*name).into(), label.clone());
                        }
                    }
                    n
                }
                What::Text { full, .. } if p.control.is_none() => {
                    nk_a11y::Node::new(0, nk_a11y::Role::Label, full.clone())
                }
                What::Drawing(part) if p.control.is_none() => {
                    let c = part.component();
                    let mut n = match (c.role(), c.image(), c.label()) {
                        (Some(role), _, said) => {
                            nk_a11y::Node::new(0, role, said.unwrap_or_default())
                        }
                        (None, Some(said), _) => nk_a11y::Node::new(0, nk_a11y::Role::Image, said),
                        (None, None, Some(said)) => {
                            nk_a11y::Node::new(0, nk_a11y::Role::Label, said)
                        }
                        (None, None, None) => continue,
                    };
                    c.semantics(&self.context(i), &mut n, &mut children);
                    n
                }
                _ => continue,
            };
            // A tooltip is what describes it to a reader too, as GTK's, unless it has a
            // description of its own or says no more than its name.
            if let Some(tip) = &p.tooltip
                && node.description.is_empty()
                && *tip != node.name
            {
                node.description = tip.clone();
            }
            let next_semantic = &mut self.next_semantic;
            let id = *self
                .semantic_ids
                .entry((p.key.clone(), node.role))
                .or_insert_with(|| {
                    *next_semantic += 1;
                    *next_semantic - 1
                });
            // A key the view built twice is the app's mistake, but one id under two parents is
            // a tree nk-a11y refuses, and the app's loop ends with it: the reader gets the
            // first node, and the log names the key.
            if nodes.contains_key(&id) {
                Self::said_shared(&mut self.shared_keys, &p.key, node.role);
                continue;
            }
            let offscreen = p
                .visible()
                .and_then(|visible| crate::layout::intersect(visible, self.bounds))
                .is_none();
            node.states.offscreen |= offscreen;
            node.id = id;
            node.bounds = Bounds {
                x: p.rect[0],
                y: p.rect[1],
                width: p.rect[2],
                height: p.rect[3],
            };
            let parent = std::iter::successors(p.parent, |&q| self.placed[q].parent)
                .filter(|&q| match &self.placed[q].what {
                    What::Pane(_)
                    | What::Frame(_)
                    | What::Scroll { .. }
                    | What::ListBox(_)
                    | What::Region(..) => true,
                    What::Control(_) => self.placed[q]
                        .part()
                        .is_some_and(|part| part.component().holds_controls()),
                    _ => false,
                })
                .find_map(|q| ids.get(&q).copied())
                .unwrap_or(root_id);
            nodes
                .get_mut(&parent)
                .expect("parent is placed first")
                .children
                .push(id);
            nodes.insert(id, node);
            ids.insert(i, id);
            if matches!(p.what, What::Control(_))
                && let Some(part) = p.part()
            {
                published_controls.insert(id, (p.key.clone(), part.component().type_id()));
            }
            if !children.is_empty() {
                let kind = p
                    .part()
                    .expect("semantic children belong to a component")
                    .component()
                    .type_id();
                let owner = p.key.clone();
                self.semantic_children(
                    &mut nodes,
                    &mut options,
                    (id, offscreen),
                    (&owner, kind),
                    children,
                );
            }
        }
        // An inline message and the field it describes each name the other, and an error
        // marks that field invalid.
        for (&i, &id) in &ids {
            let Some((field, invalid)) = self.placed[i]
                .part()
                .and_then(|p| p.component().describes().map(|(k, bad)| (k.clone(), bad)))
            else {
                continue;
            };
            let Some(target) = self.index(&field).and_then(|f| ids.get(&f).copied()) else {
                continue;
            };
            if let Some(n) = nodes.get_mut(&id) {
                n.relations.push(nk_a11y::Relation::DescriptionFor(target));
            }
            if let Some(n) = nodes.get_mut(&target) {
                n.relations.push(nk_a11y::Relation::DescribedBy(id));
                n.states.invalid |= invalid;
            }
        }
        self.options = options;
        self.published_controls = published_controls;
        Tree {
            root: root_id,
            nodes,
        }
    }

    /// A component's semantic children under `parent`, and theirs under them (a table's
    /// cells under its rows). A child with a value is one of the component's options.
    fn semantic_children(
        &mut self,
        nodes: &mut std::collections::BTreeMap<NodeId, nk_a11y::Node>,
        options: &mut HashMap<NodeId, (Key, std::any::TypeId, Value)>,
        (parent, offscreen): (NodeId, bool),
        (owner, kind): (&Key, std::any::TypeId),
        children: Vec<SemanticChild>,
    ) {
        for child in children {
            let next_semantic = &mut self.next_semantic;
            let oid = *self
                .semantic_ids
                .entry((child.key.clone(), child.node.role))
                .or_insert_with(|| {
                    *next_semantic += 1;
                    *next_semantic - 1
                });
            if nodes.contains_key(&oid) {
                Self::said_shared(&mut self.shared_keys, &child.key, child.node.role);
                continue;
            }
            let mut node = child.node;
            node.states.offscreen |= offscreen;
            let below = node.states.offscreen;
            node.id = oid;
            nodes.get_mut(&parent).expect("placed").children.push(oid);
            nodes.insert(oid, node);
            if let Some(value) = child.value {
                options.insert(oid, (owner.clone(), kind, value));
            }
            self.semantic_children(nodes, options, (oid, below), (owner, kind), child.children);
        }
    }

    fn said_shared(said: &mut HashSet<(Key, nk_a11y::Role)>, key: &Key, role: nk_a11y::Role) {
        if said.insert((key.clone(), role)) {
            eprintln!(
                "nk-view: two nodes have the key {:?}; the reader gets the first",
                key.0
            );
        }
    }

    /// Whether a placed node is a node of the semantic tree: a pane, a scroll region, a
    /// control, or a text or an image outside a control, while it shows at all.
    fn in_semantics(&self, i: usize) -> bool {
        let p = &self.placed[i];
        p.alpha > 0.
            && !p.presentation
            && match &p.what {
                What::Pane(_)
                | What::Frame(_)
                | What::Scroll { .. }
                | What::Control(_)
                | What::ListBox(_)
                | What::Region(..) => true,
                What::Text { .. } => p.control.is_none(),
                What::Drawing(part) => {
                    let c = part.component();
                    p.control.is_none()
                        && (c.image().is_some() || c.label().is_some() || c.role().is_some())
                }
                _ => false,
            }
    }

    /// Which control each id `semantics` gave is, for the controls placed now: what a
    /// reader's request names.
    pub fn semantic_keys(&self) -> HashMap<NodeId, Key> {
        let live: HashMap<&Key, std::any::TypeId> = self
            .placed
            .iter()
            .enumerate()
            .filter(|(i, p)| matches!(p.what, What::Control(_)) && self.in_semantics(*i))
            .filter_map(|(_, p)| p.part().map(|part| (&p.key, part.component().type_id())))
            .collect();
        self.published_controls
            .iter()
            .filter(|(_, (key, kind))| live.get(key) == Some(kind))
            .map(|(id, (key, _))| (*id, key.clone()))
            .collect()
    }

    /// A reader asked the control `key` for one of its own actions by name; None when it does
    /// not offer it now.
    pub(crate) fn named(&self, key: &Key, name: &str) -> Option<Activated> {
        let What::Control(c) = &self.placed[self.index(key)?].what else {
            return None;
        };
        (c.enabled && c.reader_actions.iter().any(|(n, _)| *n == name)).then(|| Activated {
            key: key.clone(),
            action: name.into(),
            value: None,
        })
    }

    /// Focus leaves the view: the surface moved it to something of its own.
    fn blur_key(&mut self, key: Option<Key>) {
        if let Some(key) = key {
            self.components.blur(&key);
            self.pending = true;
        }
    }
    pub fn blur(&mut self) {
        self.blur_key(self.focus.clone());
        self.focus = None;
        self.focus_visible = false;
    }
    /// Whether the focus shows its ring: it came from the keyboard.
    pub fn focus_visible(&self) -> bool {
        self.focus.is_some() && self.focus_visible
    }
    /// When the text cursor next shows or hides. It blinks in every view, as GTK's: on for two
    /// thirds of `CARET_BLINK`, off for the rest, and steady `CARET_BLINK_FOR` after the last
    /// key or press. A host wakes then and calls `blink_caret` (`Host::tick` does).
    pub fn caret_deadline(&self, now: Instant) -> Option<Instant> {
        self.caret_phase(now).1
    }

    /// What a password field draws: its dots, or its characters while revealed.
    #[cfg(test)]
    pub(crate) fn password_text(&self, key: &Key) -> Option<String> {
        crate::components::password::drawn(self.components.get(key)?)
    }

    #[cfg(test)]
    pub(crate) fn caret_since_for_tests(&self) -> Instant {
        self.caret_since
    }

    /// Shows or hides the cursor when its time has come; whether that changed.
    pub fn blink_caret(&mut self, now: Instant) -> bool {
        let shown = self.caret_phase(now).0;
        std::mem::replace(&mut self.caret_on, shown) != shown
    }

    pub(crate) fn wake_caret(&mut self) {
        self.caret_since = Instant::now();
        self.caret_on = true;
    }

    pub(crate) fn caret_phase(&self, now: Instant) -> (bool, Option<Instant>) {
        let writing = self.text_input().focused;
        #[cfg(feature = "visual-inspector")]
        let writing = writing || self.inspector_writing();
        if still() || !writing {
            return (true, None);
        }
        let since = now.saturating_duration_since(self.caret_since);
        if since >= CARET_BLINK_FOR {
            return (true, None);
        }
        let cycle = CARET_BLINK.as_millis() as u64;
        let at = since.as_millis() as u64;
        let start = at - at % cycle;
        let shown = at % cycle < cycle * 2 / 3;
        let next = if shown {
            start + cycle * 2 / 3
        } else {
            start + cycle
        };
        let next = self.caret_since + Duration::from_millis(next).min(CARET_BLINK_FOR);
        (shown, Some(next))
    }

    /// Whether the focus ring is showing: the keyboard brought the focus.
    pub fn ring_shown(&self) -> bool {
        self.focus_visible
    }

    /// A popover opened from the keyboard: its first control shows where the keys are.
    pub(crate) fn show_ring(&mut self) {
        self.focus_visible = self.focus.is_some();
    }

    pub fn hide_ring(&mut self) {
        self.focus_visible = false;
    }

    /// A reader's request on a control: focus moves to it (scrolled into view, its ring
    /// shown), or it is activated. A disabled or absent control does nothing.
    pub fn request(&mut self, key: &Key, activate: bool) -> Option<Activated> {
        self.request_with_visibility(key, activate, true)
    }

    fn request_with_visibility(
        &mut self,
        key: &Key,
        activate: bool,
        visible: bool,
    ) -> Option<Activated> {
        self.wake_caret();
        let i = self
            .index(key)
            .filter(|&i| matches!(self.placed[i].what, What::Control(_)) && self.enabled(i))?;
        if activate {
            let effects = self.component_input(i, |c, cx| c.request(cx, Request::Activate))?;
            return self.activated(i, effects);
        }
        if self.focus.as_ref() != Some(key) {
            self.blur_key(self.focus.clone());
        }
        self.focus = Some(key.clone());
        self.focus_visible = visible;
        self.scroll_to_focus(i);
        None
    }

    /// Paints the content: texts, icons, and the focus ring of the focused control when
    /// focus came from the keyboard. Glass and washes are Hyalo's; without the material
    /// protocol (D5), `fallback` paints the frame's washes too, from the same regions.
    pub fn paint(
        &self,
        canvas: &mut Canvas,
        look: ComponentContext<'_>,
        icons: &mut dyn FnMut(&str, f64) -> Option<std::sync::Arc<nk_icons::Icon>>,
        fallback: Option<&Declaration>,
    ) -> Result<(), String> {
        self.paint_part(canvas, look, icons, fallback, None, None)
    }
    /// What `paint` leaves out: the lifted pane and what it holds, in window coordinates, for
    /// a canvas whose origin is the layer's (`Canvas::at` with `lifted_rect`).
    pub fn paint_lifted(
        &self,
        canvas: &mut Canvas,
        look: ComponentContext<'_>,
        icons: &mut dyn FnMut(&str, f64) -> Option<std::sync::Arc<nk_icons::Icon>>,
    ) -> Result<(), String> {
        let Some(root) = self.lifted_root() else {
            return Ok(());
        };
        self.paint_part(canvas, look, icons, None, Some(root), None)
    }
    /// The pane `key` over the surface's own content, for its layer; `app_icons` holds the
    /// pictures and application icons in it.
    pub(crate) fn paint_over(
        &self,
        key: &Key,
        canvas: &mut Canvas,
        look: ComponentContext<'_>,
        icons: &mut dyn FnMut(&str, f64) -> Option<std::sync::Arc<nk_icons::Icon>>,
        app_icons: Option<&mut crate::Glyphs>,
    ) -> Result<(), String> {
        let Some(root) = self.index(key) else {
            return Ok(());
        };
        self.paint_part(canvas, look, icons, None, Some(root), app_icons)
    }
    /// `paint`, with the pictures and application icons `glyphs` holds as well as its
    /// interface glyphs.
    pub fn paint_with_glyphs(
        &self,
        canvas: &mut Canvas,
        look: ComponentContext<'_>,
        glyphs: &mut crate::Glyphs,
        fallback: Option<&Declaration>,
        lifted: bool,
    ) -> Result<(), String> {
        let layer = if lifted {
            let Some(root) = self.lifted_root() else {
                return Ok(());
            };
            Some(root)
        } else {
            None
        };
        let mut app_icons = glyphs.clone();
        self.paint_part(
            canvas,
            look,
            &mut |n, s| glyphs.get(n, s),
            fallback,
            layer,
            Some(&mut app_icons),
        )
    }
    /// Where what is dragged would be let go: the accent over it and round it.
    fn paint_drop(
        &self,
        canvas: &mut Canvas,
        look: ComponentContext<'_>,
        part: &dyn Fn(usize) -> bool,
    ) {
        let on = self.drop_on.as_ref().and_then(|key| self.index(key));
        let Some(i) = on.filter(|&i| part(i) && self.shown(i)) else {
            return;
        };
        let p = &self.placed[i];
        let Some(seen) = p.visible() else { return };
        let outline = p
            .part()
            .and_then(|part| part.component().focus_outline(&self.context(i)));
        let inset = look.tokens.list.inset;
        let (bounds, corners) = outline.map_or_else(
            || {
                let [x, y, w, h] = p.rect;
                let within = [x + inset, y + inset, w - 2. * inset, h - 2. * inset];
                (within, [look.tokens.radii.px(crate::Radius::Sm); 4])
            },
            |o| (o.bounds, o.corners),
        );
        let color = look.tokens.look.accent;
        canvas.clip(rect(&seen));
        canvas.rounded_rect(rect(&bounds), corners[0], color.with_alpha(0.22));
        canvas.rounded_ring_corners(rect(&bounds), corners, look.tokens.focus.width, color);
        canvas.pop_clip();
    }
    fn paint_focus(
        &self,
        canvas: &mut Canvas,
        look: ComponentContext<'_>,
        part: &dyn Fn(usize) -> bool,
    ) {
        self.paint_drop(canvas, look, part);
        for (i, p) in self.placed.iter().enumerate() {
            if !part(i)
                || !matches!(p.what, What::Control(_))
                || !self.shown(i)
                || p.alpha <= 0.
                || p.visible().is_none()
            {
                continue;
            }
            let interaction = self.interaction(i);
            if !interaction.enabled || !interaction.focus_ring {
                continue;
            }
            let look = look.on(p.glass_kind);
            let cx = Read {
                look,
                ..self.context(i)
            };
            let outline = p
                .part()
                .and_then(|part| part.component().focus_outline(&cx));
            if let Some(outline) = outline {
                if let Some(clip) = p.focus_clip {
                    canvas.clip(rect(&clip));
                }
                if let Some(clip) = outline.clip {
                    canvas.clip(rect(&clip));
                }
                let style = &look.tokens.focus;
                let out = style.gap + style.width;
                let bounds = style.outside(outline.bounds);
                canvas.rounded_ring_corners(
                    rect(&bounds),
                    outline.corners.map(|r| r + out),
                    style.width,
                    style
                        .color
                        .with_alpha(style.color.components[3] * p.alpha as f32),
                );
                if outline.clip.is_some() {
                    canvas.pop_clip();
                }
                if p.focus_clip.is_some() {
                    canvas.pop_clip();
                }
            }
        }
    }
    fn paint_part(
        &self,
        canvas: &mut Canvas,
        look: ComponentContext<'_>,
        icons: &mut dyn FnMut(&str, f64) -> Option<std::sync::Arc<nk_icons::Icon>>,
        fallback: Option<&Declaration>,
        layer: Option<usize>,
        mut app_icons: Option<&mut crate::Glyphs>,
    ) -> Result<(), String> {
        let tokens = look.tokens;
        let part = |i: usize| self.layer_of(i) == layer;
        if let Some(frame) = fallback {
            for s in frame.states.iter().filter(|s| s.wash[3] > 0.) {
                let c = nk_render::Color::new([
                    s.wash[0] as f32,
                    s.wash[1] as f32,
                    s.wash[2] as f32,
                    s.wash[3] as f32,
                ]);
                canvas.rounded_rect(
                    rect(&[s.bounds.x, s.bounds.y, s.bounds.width, s.bounds.height]),
                    s.radius,
                    c,
                );
            }
        }
        let interactions: Vec<Option<Interaction>> = self
            .placed
            .iter()
            .enumerate()
            .map(|(i, p)| matches!(p.what, What::Control(_)).then(|| self.interaction(i)))
            .collect();
        let interaction = |p: &Placed| {
            p.control
                .and_then(|o| interactions[o])
                .unwrap_or(Interaction {
                    enabled: true,
                    ..Interaction::default()
                })
        };
        let above = self.separated_rows();
        for (i, p) in self.placed.iter().enumerate() {
            if !part(i) || p.control.is_some_and(|c| !self.shown(c)) || !self.shown(i) {
                continue;
            }
            let Some(visible) = p.visible().filter(|_| p.alpha > 0.) else {
                continue;
            };
            if let What::Scroll { offset, shows, .. } = &p.what {
                canvas.scrolled(rect(shows), *offset);
            }
            // What lies on glass takes that glass's colours (`Tokens::on`).
            let look = look.on(p.glass_kind);
            let tokens = look.tokens;
            let ink = |c: nk_render::Color| c.with_alpha(c.components[3] * p.alpha as f32);
            // A rule: the same line along its longer side, hidden next to a lit neighbour.
            if p.rule {
                let same = |&j: &usize| self.placed[j].parent == p.parent;
                let lit = |j: Option<usize>| {
                    j.and_then(|j| self.placed[j].control)
                        .and_then(|c| interactions[c])
                        .is_some_and(|x| x.hover || x.pressed || x.marked)
                };
                let before = (0..i).rev().find(same);
                let after = (i + 1..self.placed.len()).find(same);
                if !lit(before) && !lit(after) {
                    let width = tokens.list.separator_px / self.scale.max(1.);
                    let r = p.rect;
                    let line = if r[2] < r[3] {
                        [r[0] + (r[2] - width) / 2., r[1], width, r[3]]
                    } else {
                        [r[0], r[1] + (r[3] - width) / 2., r[2], width]
                    };
                    canvas.clip(rect(&visible));
                    canvas.rect(rect(&line), ink(self.line(i, tokens)));
                    canvas.pop_clip();
                }
            }
            // The line between two `nk::ListRow`s, in the gap above this one: from where the
            // row's text starts to its padding on the other side, and not next to a row that is
            // lit — its highlight is the boundary there (VIEW.md §13.6).
            if let Some(&prev) = above.get(&i) {
                let lit =
                    |r: usize| interactions[r].is_some_and(|x| x.hover || x.pressed || x.marked);
                if !lit(prev) && !lit(i) && self.shown(prev) {
                    let start = self
                        .index(&Key(format!("{}/text", p.key.0)))
                        .map_or(p.rect[0], |t| self.placed[t].rect[0]);
                    let end = p.rect[0] + p.rect[2] - tokens.spacing.px(crate::Space::S3);
                    let width = tokens.list.separator_px / self.scale.max(1.);
                    let bottom = self.placed[prev].rect[1] + self.placed[prev].rect[3];
                    let y = (bottom + p.rect[1]) / 2. - width / 2.;
                    // The gap lies outside both rows: what clips it is the stack's own.
                    let clip = p.parent.and_then(|s| self.placed[s].visible());
                    if end > start
                        && let Some(clip) = clip
                    {
                        canvas.clip(rect(&clip));
                        canvas.rect(
                            rect(&[start, y, end - start, width]),
                            ink(self.line(i, tokens)),
                        );
                        canvas.pop_clip();
                    }
                }
            }
            // What a control holds takes the accent while it is on, and the fill's dark where a
            // tile slider's fill has reached its middle (VIEW.md §12.1, §12.4).
            let content = |c: nk_render::Color| {
                let Some(owner) = p.control.filter(|&o| o != i) else {
                    return ink(c);
                };
                // A disabled control's text and glyphs, in the disabled ink. A plain one
                // without an action is a marker, not a control turned off (the NC's today); a
                // popover's button reports none and is a control all the same.
                let o = self.control(owner);
                let marker = o.action.is_empty()
                    && matches!(self.placed[owner].part(), Some(crate::Part::Surface(_)));
                if !o.enabled && !marker {
                    return ink(tokens.look.disabled);
                }
                let c = self.placed[owner]
                    .part()
                    .map(|part| {
                        part.component().content_ink(
                            &Read {
                                look,
                                ..self.context(owner)
                            },
                            p.rect,
                            c,
                        )
                    })
                    .unwrap_or(c);
                ink(c)
            };
            if let Some(component) = p.part() {
                let corner = match &p.what {
                    What::Control(_) => p
                        .part()
                        .map(|part| part.component().corner())
                        .unwrap_or(crate::Corner::Pill),
                    _ => crate::Corner::Fixed(0),
                };
                // Cut once, here, by what it scrolls in: a component need not remember to.
                if let Some(cut) = p.clip {
                    canvas.clip(rect(&cut));
                }
                component.component().paint(
                    &mut Paint {
                        canvas,
                        look,
                        rect: p.rect,
                        visible,
                        alpha: p.alpha,
                        interaction: interaction(p),
                        progress: p.progress,
                        corner,
                        state: self.components.get(&p.key),
                        caret: self.caret_on,
                        clock: self.clock,
                        read: Read {
                            look,
                            ..self.context(i)
                        },
                        wash: self.painted.get(&i).copied(),
                        picture: component
                            .component()
                            .picture()
                            .and_then(|id| app_icons.as_deref()?.picture(id)),
                    },
                    PaintPhase::Under,
                );
                if p.clip.is_some() {
                    canvas.pop_clip();
                }
                continue;
            }
            match &p.what {
                What::Pane(corner) if layer.is_none() && self.over_of(p).is_some() => {
                    // Glass over the surface's own content with no layer to be had: a ground
                    // that hides it, as a menu's without the compositor's glass, and its washes.
                    let m = &tokens.dropdown.menu;
                    let r = corner.of(p.rect[2], p.rect[3], &tokens.radii);
                    canvas.clip(rect(&visible));
                    canvas.rounded_rect(rect(&p.rect), r, ink(m.background));
                    canvas.rounded_ring(rect(&p.rect), r, m.border, ink(m.border_color));
                    for s in self
                        .over_painted
                        .get(self.over_of(p).expect("over content"))
                        .into_iter()
                        .flatten()
                    {
                        let b = [s.bounds.x, s.bounds.y, s.bounds.width, s.bounds.height];
                        let wash = nk_render::Color::new(s.wash.map(|v| v as f32));
                        canvas.rounded_rect(rect(&b), s.radius, ink(wash));
                    }
                    canvas.pop_clip();
                }
                What::Frame(corner) => {
                    // A frame without glass: its background, and its border inside its edge.
                    let f = &tokens.frame;
                    let r = corner.of(p.rect[2], p.rect[3], &tokens.radii);
                    canvas.clip(rect(&visible));
                    canvas.rounded_rect(rect(&p.rect), r, ink(f.background));
                    if f.border > 0. {
                        canvas.rounded_ring(rect(&p.rect), r, f.border, ink(f.border_color));
                    }
                    canvas.pop_clip();
                }
                What::Group => {
                    // Not glass: the view paints the card itself, under what it holds.
                    canvas.clip(rect(&visible));
                    canvas.rounded_rect(
                        rect(&p.rect),
                        crate::Group::CORNER.of(p.rect[2], p.rect[3], &tokens.radii),
                        ink(tokens.look.surface),
                    );
                    canvas.pop_clip();
                }
                What::Text { ink: tier, .. } => {
                    if let Some(f) = self.text.get(&p.key) {
                        canvas.clip(rect(&visible));
                        let base = self
                            .component_ink(i, look, interaction(p), false)
                            .unwrap_or_else(|| tokens.look.ink(*tier));
                        let r = canvas.layout(
                            &f.layout,
                            (p.rect[0] as f32, p.rect[1] as f32),
                            content(base),
                        );
                        canvas.pop_clip();
                        if let Err(error) = r {
                            crate::diagnostics::warning(format!("paint text {}: {error}", p.key.0));
                        }
                    }
                }
                What::Icon(icon) => {
                    // A picture's glyph stands in for the raster it has not got.
                    if self.ancestor_picture(i).is_some_and(|id| {
                        app_icons
                            .as_deref()
                            .is_some_and(|g| g.picture(id).is_some())
                    }) {
                        continue;
                    }
                    let art = app_icons.as_deref_mut().and_then(|glyphs| {
                        if icon.picture {
                            glyphs.picture(&icon.name)
                        } else if icon.app_fallback.is_some() {
                            glyphs.app_icon(&icon.name, icon.size)
                        } else {
                            None
                        }
                    });
                    let c = self
                        .component_ink(i, look, interaction(p), true)
                        .unwrap_or_else(|| tokens.look.ink(icon.ink));
                    let c = c.with_alpha(c.components[3] * icon.alpha as f32);
                    if let Some(art) = art {
                        // Cut by what holds it, not by its own rectangle: a picture placed
                        // between pixels (`OverlayChild::frame`) keeps its edges' antialiasing.
                        if let Some(cut) = p.clip {
                            canvas.clip(rect(&cut));
                        }
                        let alpha = p.alpha * icon.alpha;
                        if alpha < 1. {
                            canvas.push_opacity(alpha);
                        }
                        canvas.image(&art, rect(&p.rect), nk_render::ImageFit::Contain);
                        if alpha < 1. {
                            canvas.pop_opacity();
                        }
                        if p.clip.is_some() {
                            canvas.pop_clip();
                        }
                        continue;
                    }
                    // A picture with no glyph to stand in for it (`app_fallback`) draws nothing.
                    if icon.picture && icon.app_fallback.is_none() {
                        continue;
                    }
                    let name = icon.app_fallback.as_deref().unwrap_or(&icon.name);
                    if let Some(glyph) = icons(name, icon.size) {
                        canvas.clip(rect(&visible));
                        canvas.icon(&glyph, rect(&p.rect), content(c));
                        canvas.pop_clip();
                    }
                }
                _ => {}
            }
        }
        for (i, p) in self.placed.iter().enumerate() {
            if !part(i) || !self.shown(i) || p.control.is_some_and(|c| !self.shown(c)) {
                continue;
            }
            if let (Some(component), Some(visible)) =
                (p.part(), p.visible().filter(|_| p.alpha > 0.))
            {
                let look = look.on(p.glass_kind);
                let corner = match &p.what {
                    What::Control(_) => p
                        .part()
                        .map(|part| part.component().corner())
                        .unwrap_or(crate::Corner::Pill),
                    _ => crate::Corner::Fixed(0),
                };
                if let Some(cut) = p.clip {
                    canvas.clip(rect(&cut));
                }
                component.component().paint(
                    &mut Paint {
                        canvas,
                        look,
                        rect: p.rect,
                        visible,
                        alpha: p.alpha,
                        interaction: interaction(p),
                        progress: p.progress,
                        corner,
                        state: self.components.get(&p.key),
                        caret: self.caret_on,
                        clock: self.clock,
                        read: Read {
                            look,
                            ..self.context(i)
                        },
                        wash: self.painted.get(&i).copied(),
                        picture: component
                            .component()
                            .picture()
                            .and_then(|id| app_icons.as_deref()?.picture(id)),
                    },
                    PaintPhase::Over,
                );
                if p.clip.is_some() {
                    canvas.pop_clip();
                }
            }
        }
        self.paint_focus(canvas, look, &part);
        for s in self.regions().filter(|&s| part(s)) {
            if let (Some(bar), Some(g)) = (self.bars.get(&self.placed[s].key), self.bar_geometry(s))
            {
                bar.paint(
                    &tokens.on(self.placed[s].glass_kind).scrollbar,
                    &g,
                    nk_text::Point { x: 0., y: 0. },
                    canvas,
                );
            }
        }
        #[cfg(feature = "visual-inspector")]
        self.inspector_paint(canvas, &part);
        Ok(())
    }
}

impl ViewState {
    fn component_ink(
        &self,
        i: usize,
        look: ComponentContext<'_>,
        interaction: Interaction,
        glyph: bool,
    ) -> Option<nk_render::Color> {
        let owner = self.placed[i].control.filter(|&o| o != i)?;
        self.placed[owner]
            .part()?
            .component()
            .ink(look, interaction, glyph)
    }
}
fn rect(r: &Rect) -> nk_text::Rect {
    nk_text::Rect {
        x: r[0] as f32,
        y: r[1] as f32,
        width: r[2] as f32,
        height: r[3] as f32,
    }
}
fn in_lane(g: &BarGeometry, p: (f64, f64)) -> bool {
    let l = g.lane;
    let (x, y) = (p.0 as f32, p.1 as f32);
    x >= l.x && y >= l.y && x < l.x + l.width && y < l.y + l.height
}
fn a11y_role(role: Role) -> nk_a11y::Role {
    match role {
        Role::Menu => nk_a11y::Role::Menu,
        Role::Button => nk_a11y::Role::Button,
        Role::Toggle => nk_a11y::Role::ToggleButton,
        Role::Slider => nk_a11y::Role::Slider,
        Role::Field => nk_a11y::Role::TextInput,
        Role::Check => nk_a11y::Role::CheckBox,
        Role::Radio => nk_a11y::Role::RadioButton,
        Role::Dropdown => nk_a11y::Role::ComboBox,
        Role::Option => nk_a11y::Role::Option,
        Role::Link => nk_a11y::Role::Link,
    }
}
fn inside(r: Rect, p: (f64, f64)) -> bool {
    p.0 >= r[0] && p.1 >= r[1] && p.0 < r[0] + r[2] && p.1 < r[1] + r[3]
}
fn overlaps(a: Rect, b: Rect) -> bool {
    a[0] < b[0] + b[2] && b[0] < a[0] + a[2] && a[1] < b[1] + b[3] && b[1] < a[1] + a[3]
}

#[cfg(test)]
#[path = "focus_tests.rs"]
mod focus_tests;

/// The inspector's private captures must be the same twice: nothing turns or blinks.
fn still() -> bool {
    #[cfg(feature = "visual-inspector")]
    {
        static STILL: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        *STILL.get_or_init(|| std::env::var("NK_INSPECT_KIT").as_deref() == Ok("1"))
    }
    #[cfg(not(feature = "visual-inspector"))]
    false
}
/// GTK's `gtk-cursor-blink-time`: one whole blink, shown then hidden.
const CARET_BLINK: Duration = Duration::from_millis(1200);
/// GTK's `gtk-cursor-blink-timeout`: after this long without a key the cursor stays.
const CARET_BLINK_FOR: Duration = Duration::from_secs(10);

#[cfg(feature = "visual-inspector")]
#[path = "inspection.rs"]
mod inspection;
#[cfg(feature = "visual-inspector")]
#[path = "live_inspector.rs"]
mod live_inspector;
