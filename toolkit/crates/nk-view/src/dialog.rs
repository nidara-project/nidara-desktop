// SPDX-License-Identifier: LGPL-3.0-or-later
//! Modal window policy and publication namespace, owned by Window.
use super::*;
use nk_a11y::{NodeId, Tree};
use std::{
    cell::{Cell, RefCell},
    collections::BTreeMap,
    rc::Rc,
    sync::atomic::{AtomicU32, Ordering},
};

/// One answer of a dialog or an alert. Made by what it does, which also places and colours
/// it: `cancel` first, `accept` last in the accent, `destructive` in solid red.
#[non_exhaustive]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DialogButton {
    pub id: String,
    pub label: String,
    pub default: bool,
    pub cancel: bool,
    pub destructive: bool,
    pub enabled: bool,
}
impl DialogButton {
    /// An answer like any other.
    pub fn new(id: impl Into<String>, label: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            default: false,
            cancel: false,
            destructive: false,
            enabled: true,
        }
    }
    /// Leaves everything as it was: also what Escape and the window's close answer.
    pub fn cancel(id: impl Into<String>, label: impl Into<String>) -> Self {
        Self {
            cancel: true,
            ..Self::new(id, label)
        }
    }
    /// What the dialog is for: Enter answers it.
    pub fn accept(id: impl Into<String>, label: impl Into<String>) -> Self {
        Self {
            default: true,
            ..Self::new(id, label)
        }
    }
    /// Loses something: never answered by Enter unless it is focused.
    pub fn destructive(id: impl Into<String>, label: impl Into<String>) -> Self {
        Self {
            destructive: true,
            ..Self::new(id, label)
        }
    }
    pub fn enabled(mut self, on: bool) -> Self {
        self.enabled = on;
        self
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DialogAnswer {
    Button(String),
    Cancel,
}
#[derive(Clone, Debug)]
pub struct Dialog {
    pub title: String,
    pub buttons: Vec<DialogButton>,
    pub close_label: String,
}
impl Dialog {
    pub fn validate(&self) -> Result<()> {
        let mut ids = std::collections::HashSet::new();
        let mut defaults = 0;
        let mut cancels = 0;
        for button in &self.buttons {
            if button.id.is_empty()
                || button.id.contains('\0')
                || button.label.is_empty()
                || button.label.contains('\0')
                || !ids.insert(&button.id)
            {
                return Err("dialog response needs a unique id and label".into());
            }
            if button.default && button.destructive {
                return Err("a destructive response cannot be the default".into());
            }
            if button.default && button.cancel && self.buttons.len() > 1 {
                return Err("cancel-first and default-last require separate responses".into());
            }
            defaults += usize::from(button.default);
            cancels += usize::from(button.cancel);
        }
        if defaults > 1 || cancels > 1 {
            return Err("dialog has multiple default or cancel responses".into());
        }
        if self.title.contains('\0') {
            return Err("dialog title contains NUL".into());
        }
        Ok(())
    }
    fn ordered(&self) -> Vec<&DialogButton> {
        let mut buttons: Vec<_> = self.buttons.iter().collect();
        buttons.sort_by_key(|b| {
            if b.cancel {
                0
            } else if b.default {
                2
            } else {
                1
            }
        });
        buttons
    }
    fn initial_response(&self) -> Option<&DialogButton> {
        self.buttons
            .iter()
            .find(|b| b.default && b.enabled && !b.destructive)
            .or_else(|| {
                self.ordered()
                    .into_iter()
                    .find(|b| b.enabled && !b.destructive)
            })
    }
    fn answer(&self, id: &str) -> Option<DialogAnswer> {
        self.buttons
            .iter()
            .find(|b| b.id == id && b.enabled)
            .map(|b| {
                if b.cancel {
                    DialogAnswer::Cancel
                } else {
                    DialogAnswer::Button(b.id.clone())
                }
            })
    }
}

/// A dialog owns its draft. The parent model remains its caller's, and a response
/// is the caller's decision about whether to commit that draft.
pub trait DialogContent {
    /// Opt-in diagnostics for synthetic fixtures only. No default logging.
    #[cfg(feature = "visual-inspector")]
    fn inspection_committed(&mut self, _host: &Window, _commit: u64) {}

    fn content(&mut self, host: &Window) -> Node;
    fn activated(&mut self, action: Activated) -> Result<()>;
    /// The body manages its own scroll viewport and yields height to fixed controls.
    fn body_has_scroll(&self) -> bool {
        false
    }
    /// It shows pictures or columns that need a page's width, not a form's.
    fn wide(&self) -> bool {
        false
    }
    /// Called once after the first painted frame is committed to the compositor.
    fn opened(&mut self) -> Result<()> {
        Ok(())
    }
    /// Current response eligibility. Signal later changes with `content_changed`.
    fn buttons(&self) -> Option<Vec<DialogButton>> {
        None
    }
    /// Return false while an asynchronous response is pending or can be retried.
    /// A cancel button supplies its id; Escape and the window close have none.
    fn respond(&mut self, _answer: &DialogAnswer, _button: Option<&str>) -> Result<bool> {
        Ok(true)
    }
    /// External withdrawal (for example service loss), without a response.
    fn withdrawn(&self) -> bool {
        false
    }
    fn poll(&mut self) -> Result<DialogUpdate> {
        Ok(DialogUpdate::default())
    }
}
#[derive(Default)]
pub struct DialogUpdate {
    pub appearance: Option<(WindowStyle, bool)>,
    pub title: Option<String>,
    pub close_label: Option<String>,
    pub message: Option<String>,
    pub countdown_text: Option<String>,
    pub content_changed: bool,
    pub parent_changed: bool,
    /// Move focus to a newly built control without taking the window's focus.
    pub focus: Option<Key>,
    /// A status change for assistive technology.
    pub announcement: Option<String>,
}
#[derive(Clone, Debug)]
pub struct Alert {
    pub title: String,
    pub message: String,
    pub detail: Option<String>,
    pub buttons: Vec<DialogButton>,
    pub countdown: Option<AlertCountdown>,
}

/// Monotonic deadline and a localized message suffix containing `%d`.
#[derive(Clone, Debug)]
pub struct AlertCountdown {
    pub deadline: Instant,
    pub text: String,
    /// The enabled default response to invoke, or None for a deadline another
    /// service owns. An external deadline is displayed but stays in force on input.
    pub response: Option<String>,
}

/// What stops an alert's own countdown: the person acting IN the alert (a key, a press).
/// Going elsewhere is not an answer: the alert said what happens at zero, and it happens.
fn stops_countdown(event: &Event) -> bool {
    matches!(event, Event::Key(_) | Event::Button { pressed: true, .. })
}

struct Countdown {
    config: AlertCountdown,
    seconds: Option<u64>,
    announcement: Option<String>,
}

impl Countdown {
    fn seconds(config: &AlertCountdown, now: Instant) -> u64 {
        let remaining = config.deadline.saturating_duration_since(now);
        remaining.as_secs() + u64::from(remaining.subsec_nanos() != 0)
    }

    fn new(config: AlertCountdown) -> Self {
        let seconds = Self::seconds(&config, Instant::now());
        let announcement = Some(config.text.replace("%d", &seconds.to_string()));
        Self {
            config,
            seconds: Some(seconds),
            announcement,
        }
    }

    fn interrupt(&mut self) -> bool {
        if self.config.response.is_none() {
            return false;
        }
        self.announcement = None;
        self.seconds.take().is_some()
    }

    fn tick(&mut self, now: Instant) -> (bool, bool) {
        let Some(before) = self.seconds else {
            return (false, false);
        };
        if now >= self.config.deadline {
            return (true, true);
        }
        let seconds = Self::seconds(&self.config, now);
        if seconds == before {
            return (false, false);
        }
        self.seconds = Some(seconds);
        if [30, 10, 5]
            .iter()
            .any(|mark| seconds <= *mark && before > *mark)
        {
            self.announcement = self.message();
        }
        (true, false)
    }

    fn message(&self) -> Option<String> {
        self.seconds
            .map(|seconds| self.config.text.replace("%d", &seconds.to_string()))
    }
}

// Low 32 bits are an Window's existing local namespace. High bits give every
// modal lifetime a process-unique namespace, so a stale object cannot address a
// later dialog even when both have a response named "confirm".
static NEXT_MODAL: AtomicU32 = AtomicU32::new(1);
#[derive(Clone, Debug)]
pub(super) struct Namespace(u64);
impl Namespace {
    fn new() -> Result<Self> {
        let mut generation = NEXT_MODAL.load(Ordering::Relaxed);
        loop {
            let next = generation
                .checked_add(1)
                .ok_or("modal publication namespace exhausted")?;
            match NEXT_MODAL.compare_exchange_weak(
                generation,
                next,
                Ordering::Relaxed,
                Ordering::Relaxed,
            ) {
                Ok(_) => return Ok(Self(u64::from(generation) << 32)),
                Err(current) => generation = current,
            }
        }
    }
    fn id(&self, local: NodeId) -> Result<NodeId> {
        if local > u64::from(u32::MAX) {
            return Err("modal local semantic id overflow".into());
        }
        Ok(self.0 | local)
    }
    fn local(&self, id: NodeId) -> Option<NodeId> {
        (id & !u64::from(u32::MAX) == self.0).then_some(id & u64::from(u32::MAX))
    }
    fn tree(&self, tree: Tree) -> Result<Tree> {
        let root = self.id(tree.root)?;
        let mut nodes = BTreeMap::new();
        for (id, mut node) in tree.nodes {
            node.id = self.id(id)?;
            node.children = node
                .children
                .into_iter()
                .map(|id| self.id(id))
                .collect::<Result<_>>()?;
            node.active_descendant = node.active_descendant.map(|id| self.id(id)).transpose()?;
            node.relations = node
                .relations
                .into_iter()
                .map(|r| Ok(r.to(self.id(r.target())?)))
                .collect::<Result<_>>()?;
            nodes.insert(node.id, node);
        }
        Ok(Tree { root, nodes })
    }
    fn request(&self, request: Request) -> Option<Request> {
        Some(match request {
            Request::Named(id, name) => Request::Named(self.local(id)?, name),
            Request::Focus(id) => Request::Focus(self.local(id)?),
            Request::Activate(id) => Request::Activate(self.local(id)?),
            Request::SetText(id, text) => Request::SetText(self.local(id)?, text),
            Request::SetSelection(id, range) => Request::SetSelection(self.local(id)?, range),
            Request::SetValue(id, value) => Request::SetValue(self.local(id)?, value),
        })
    }
}
fn modal_tree(mut parent: Tree, child: Tree) -> Tree {
    for node in parent.nodes.values_mut() {
        if !node.actions.is_empty() {
            node.states.disabled = true;
        }
        node.actions.clear();
        node.states.active = false;
        node.states.focused = false;
    }
    parent
        .nodes
        .get_mut(&parent.root)
        .expect("parent root")
        .children
        .push(child.root);
    parent.nodes.extend(child.nodes);
    parent
}

pub(super) struct ModalFrame {
    pub(super) spec: Dialog,
    pub(super) alert: bool,
    pub(super) description: String,
    pub(super) namespace: Namespace,
    pub(super) parent: Option<Rc<RefCell<Tree>>>,
    pub(super) close_label: String,
    body_has_scroll: bool,
    countdown: Option<Countdown>,
    announcement: Option<String>,
}
impl ModalFrame {
    fn focus_initial(&self, state: &mut ViewState) {
        if !self.alert
            && let Some(key) = state.first_focusable_under(&"dialog/content".into())
        {
            state.focus_arriving(&key);
        } else if let Some(button) = self.spec.initial_response() {
            state.focus_automatically(&Key(format!("dialog/response/{}", button.id)));
        } else {
            // Do not lend Enter to a destructive choice without an explicit selection.
            state.blur();
        }
    }

    pub(super) fn request(&self, request: Request) -> Option<Request> {
        self.namespace.request(request)
    }
    pub(super) fn publish(&self, mut tree: Tree, active: bool) -> Result<Tree> {
        let root = tree
            .nodes
            .get_mut(&tree.root)
            .ok_or("dialog semantic root missing")?;
        root.role = if self.alert {
            nk_a11y::Role::Alert
        } else {
            nk_a11y::Role::Dialog
        };
        root.description = self.description.clone();
        root.announcement = self
            .countdown
            .as_ref()
            .and_then(|timer| timer.announcement.clone())
            .or_else(|| self.announcement.clone());
        root.states.modal = true;
        if !active {
            for node in tree.nodes.values_mut() {
                node.states.focused = false;
            }
        }
        let tree = self.namespace.tree(tree)?;
        Ok(match &self.parent {
            Some(parent) => modal_tree(parent.borrow().clone(), tree),
            None => tree,
        })
    }
    pub(super) fn content(
        &self,
        page: &WindowContent,
        look: &WindowStyle,
        controls: Option<ControlsLayout>,
        side_by_side: Option<f64>,
    ) -> Node {
        use crate::{Corner, Padding, Space};
        let mut header = vec![
            Node::text(
                "dialog/title",
                self.spec.title.clone(),
                look.types.style(Type::Subtitle, Weight::Semibold),
            )
            // An alert's title is its question: whole, on more lines when it is long.
            .lines(if self.alert { 3 } else { 1 })
            .grow(),
        ];
        if !self.alert {
            header.push(if let Some(c) = controls {
                Node::column("dialog/server-close", vec![])
                    .width(c.width)
                    .height(c.height)
            } else {
                Node::control(
                    "dialog/close",
                    self.close_label.clone(),
                    "dialog:cancel",
                    Node::icon("dialog/close/glyph", "nd-window-close", look.frame.icon),
                )
                .width(look.frame.button)
                .height(look.frame.button)
            });
            if controls.is_some_and(|c| c.side == nk_wayland::ControlsSide::Left) {
                header.reverse();
            }
        }
        let responses = self.responses(side_by_side);
        let body = Node::column("dialog/content", vec![page.content.clone()]);
        // The viewport reaches a step past the title and the responses, so the rings of the
        // controls at its edges fit in it and what it holds still lines up with both.
        let edge = Padding {
            left: Some(Space::S1),
            right: Some(Space::S1),
            ..Padding::default()
        };
        let body = if self.body_has_scroll {
            body.margin(edge)
        } else {
            Node::scroll("dialog/scroll", body.padding(Padding::all(Space::S1)))
        };
        let (room, gap) = if self.alert {
            let room = Padding {
                top: Some(Space::S5),
                ..Padding::all(ALERT_SIDE)
            };
            (room, ALERT_SIDE)
        } else {
            (Padding::symmetric(Space::S3, Space::S2), Space::S3)
        };
        Node::pane(
            "dialog/pane",
            // The corner Hyalo gives every window: another one shows two edges.
            Corner::Token(crate::Radius::Md),
            Node::column(
                "dialog/layout",
                vec![
                    Node::row("dialog/header", header)
                        .gap(Space::S3)
                        .align(crate::Align::Center)
                        .margin(edge),
                    // Keep the footer at the bottom, including when the body
                    // supplies its own viewport. Natural and minimum sizes stay intact.
                    body.grow(),
                    responses,
                ],
            )
            .gap(gap)
            .padding(room),
        )
    }
    /// The answers. A dialog's stand at its end, as wide as their words. An alert's are capsules
    /// that fill its width: each `side_by_side` wide in one row, or without it stacked, the one
    /// Enter gives on top and the way out at the bottom.
    fn responses(&self, side_by_side: Option<f64>) -> Node {
        use crate::{Padding, Space};
        let mut order = self.spec.ordered();
        let stacked = self.alert && side_by_side.is_none();
        if stacked {
            order.reverse();
        }
        let answers = order.into_iter().map(|b| {
            let button = self.response(b);
            match side_by_side.filter(|_| self.alert) {
                Some(width) => button.width(width),
                None if stacked => button.across(crate::Align::Stretch),
                None => button,
            }
        });
        let answers = answers.collect();
        if stacked {
            Node::column("dialog/responses", answers).gap(Space::S2)
        } else if self.alert {
            Node::row("dialog/responses", answers).gap(Space::S2)
        } else {
            Node::row("dialog/responses", answers)
                .gap(Space::S2)
                .justify(crate::Justify::End)
                .margin(Padding {
                    left: Some(Space::S1),
                    right: Some(Space::S1),
                    ..Padding::default()
                })
        }
    }
    fn response(&self, b: &DialogButton) -> Node {
        use crate::components::ButtonAppearance;
        // Beside an answer in the accent a red one stays faint: one alone asks to be pressed.
        let accented = self.spec.buttons.iter().any(|b| b.default);
        let button = crate::Button::new(
            format!("dialog/response/{}", b.id),
            b.label.clone(),
            format!("dialog:response:{}", b.id),
        )
        .enabled(b.enabled)
        .appearance(match (b.destructive, b.default) {
            (true, _) if accented => ButtonAppearance::Destructive,
            (true, _) => ButtonAppearance::ConfirmDestructive,
            (_, true) => ButtonAppearance::Default,
            _ => ButtonAppearance::Normal,
        });
        if self.alert {
            button.corner(crate::Corner::Pill).into()
        } else {
            button.into()
        }
    }
    /// How wide the widest answer is in its own words.
    fn widest_answer(
        &self,
        look: &WindowStyle,
        scale: f64,
        text: &mut dyn nk_text::TextBackend,
    ) -> f64 {
        let answers = self.spec.buttons.iter().map(|b| self.response(b)).collect();
        let probe = Node::row("dialog/probe", answers).align(crate::Align::Start);
        let mut state = ViewState::new(0);
        let tokens = look.tokens.with_types(&look.types);
        let room = (f64::from(u16::MAX), f64::from(u16::MAX));
        state.layout(&probe, room, scale, tokens, text, Instant::now());
        self.spec
            .buttons
            .iter()
            .filter_map(|b| state.rect(&format!("dialog/response/{}", b.id).into()))
            .fold(0., |widest, r| widest.max(r[2]))
    }
    /// How wide each answer of an alert `width` wide is when they stand in one row, in equal
    /// parts; none when they stack: three or more, or two whose words do not fit so.
    pub(super) fn side_by_side(
        &self,
        width: f64,
        look: &WindowStyle,
        scale: f64,
        text: &mut dyn nk_text::TextBackend,
    ) -> Option<f64> {
        let n = self.spec.buttons.len();
        if !self.alert || n == 0 || n > 2 {
            return None;
        }
        let px = |s| look.tokens.spacing.px(s);
        let gaps = (n - 1) as f64 * px(crate::Space::S2);
        let each = (width - 2. * px(ALERT_SIDE) - gaps) / n as f64;
        (self.widest_answer(look, scale, text) <= each).then_some(each)
    }
}

/// The room at an alert's sides and between its parts.
const ALERT_SIDE: crate::Space = crate::Space::S4;

struct SuspendedParent<'a> {
    host: &'a mut Window,
    rebuild: &'a mut dyn FnMut(&Window) -> WindowContent,
    snapshot: Rc<RefCell<Tree>>,
    dirty: bool,
    published: Rc<Cell<bool>>,
}
impl nk_wayland::Application for SuspendedParent<'_> {
    fn event(&mut self, event: Event, window: &mut Surface) -> Result<()> {
        self.host.event(event, window)?;
        Ok(())
    }
    fn idle(&mut self, window: &mut Surface) -> Result<()> {
        let changed = self.dirty || self.host.changed || self.host.paint_dirty;
        if self.dirty {
            let page = (self.rebuild)(self.host);
            self.host.show(page);
            self.dirty = false;
        }
        self.host.commit(window, &mut *self.rebuild)?;
        if changed {
            *self.snapshot.borrow_mut() = self.host.semantic_tree(window);
            self.published.set(true);
        }
        Ok(())
    }
    fn paint(&mut self, frame: Frame) -> Result<nk_wayland::Painted> {
        self.host.paint(frame)
    }
    fn material(&self) -> Option<Material> {
        self.host.material()
    }
    fn window_background(&self) -> Option<WindowBackground> {
        self.host.window_background()
    }
}
struct Runner<'a> {
    parent: Option<SuspendedParent<'a>>,
    activation: Option<String>,
    child: &'a mut Window,
    model: &'a mut dyn DialogContent,
    answer: &'a mut Option<DialogAnswer>,
    limits: ((u32, u32), (u32, u32)),
    first_focus: bool,
    pending_focus: Option<Key>,
    opened: bool,
    dirty: bool,
}
impl Runner<'_> {
    fn page(&mut self) -> WindowContent {
        WindowContent {
            sidebar: Node::spacer("dialog/unused-sidebar"),
            content: self.model.content(self.child),
            title: self.child.name.clone(),
            header: None,
            can_back: false,
            can_forward: false,
            foot: None,
        }
    }
    fn rebuild(&mut self) -> Result<()> {
        if let Some(buttons) = self.model.buttons() {
            self.child
                .modal_frame
                .as_mut()
                .expect("modal host")
                .spec
                .buttons = buttons;
        }
        self.child
            .modal_frame
            .as_ref()
            .expect("modal host")
            .spec
            .validate()?;
        let page = self.page();
        self.child.show(page);
        Ok(())
    }
    fn activated(&mut self, action: Activated, window: &mut Surface) -> Result<()> {
        // A batch can contain more than one already-accepted reader response.
        // The first completion owns the answer; later actions cannot replace it.
        if self.answer.is_some() || window.is_closed() {
            return Ok(());
        }
        self.interrupt_countdown();
        if action.action == "dialog:cancel" && action.key.0 == "dialog/close" {
            return self.respond(DialogAnswer::Cancel, None, window);
        }
        if let Some(id) = action.action.strip_prefix("dialog:response:")
            && action.key.0 == format!("dialog/response/{id}")
        {
            if let Some(answer) = self
                .child
                .modal_frame
                .as_ref()
                .expect("modal host")
                .spec
                .answer(id)
            {
                self.respond(answer, Some(id), window)?;
            }
            return Ok(());
        }
        self.model.activated(action)?;
        self.dirty = true;
        Ok(())
    }
    fn respond(
        &mut self,
        answer: DialogAnswer,
        button: Option<&str>,
        window: &mut Surface,
    ) -> Result<()> {
        if self.answer.is_none() && !window.is_closed() {
            if self.model.respond(&answer, button)? {
                *self.answer = Some(answer);
                window.close();
            } else {
                if let Some(frame) = &mut self.child.modal_frame {
                    frame.announcement = None;
                }
                // Disable or refresh responses before another queued action is handled.
                self.rebuild()?;
            }
        }
        Ok(())
    }
    fn interrupt_countdown(&mut self) {
        let modal = self.child.modal_frame.as_mut().expect("modal host");
        self.dirty |= modal.countdown.as_mut().is_some_and(Countdown::interrupt);
    }
    fn tick_countdown(&mut self, window: &mut Surface) -> Result<()> {
        let modal = self.child.modal_frame.as_mut().expect("modal host");
        let Some(timer) = &mut modal.countdown else {
            return Ok(());
        };
        let (changed, expired) = timer.tick(Instant::now());
        self.dirty |= changed;
        if expired {
            // The alert said what would happen at zero, so it happens: focus is no condition.
            let timer = modal.countdown.take().expect("expired countdown");
            if let Some(id) = timer.config.response
                && let Some(answer) = modal.spec.answer(&id)
            {
                self.respond(answer, Some(&id), window)?;
            } else {
                window.close();
            }
        }
        Ok(())
    }
    fn refresh(&mut self, window: &mut Surface) -> Result<()> {
        let update = self.model.poll()?;
        if self.model.withdrawn() {
            window.close();
            return Ok(());
        }
        if let Some((look, reduced)) = update.appearance {
            if let Some(parent) = &mut self.parent {
                parent.host.set_look(look.clone(), reduced);
                parent.dirty = true;
            }
            self.child.set_look(look, reduced);
            self.dirty = true;
        }
        let frame = self.child.modal_frame.as_mut().expect("modal host");
        if let Some(title) = update.title {
            self.child.name.clone_from(&title);
            window.set_title(&title)?;
            frame.spec.title = title;
            self.dirty = true;
        }
        if let Some(label) = update.close_label {
            frame.close_label = label;
            self.dirty = true;
        }
        if let Some(message) = update.message {
            frame.description = message;
            self.dirty = true;
        }
        if let Some(text) = update.countdown_text
            && let Some(countdown) = &mut frame.countdown
        {
            countdown.config.text = text;
            self.dirty = true;
        }
        self.dirty |= update.content_changed;
        if let Some(announcement) = update.announcement
            && let Some(frame) = &mut self.child.modal_frame
        {
            frame.announcement = Some(announcement);
            self.child.changed = true;
        }
        if let Some(parent) = &mut self.parent {
            parent.dirty |= update.parent_changed;
        }
        // Reconcile external changes before accepting queued reader actions.
        if self.dirty {
            self.rebuild()?;
            self.dirty = false;
        }
        if let Some(key) = update.focus {
            self.pending_focus = Some(key);
        }
        if !self.first_focus {
            self.apply_pending_focus();
        }
        Ok(())
    }
    fn apply_pending_focus(&mut self) {
        if self.child.active
            && let Some(key) = self.pending_focus.take()
        {
            self.child
                .views
                .view_mut(self.child.page_view)
                .state_mut()
                .focus_automatically(&key);
            self.child.changed = true;
        }
    }

    fn focus(&mut self) {
        let modal = self.child.modal_frame.as_ref().expect("modal host");
        modal.focus_initial(self.child.views.view_mut(self.child.page_view).state_mut());
    }
    fn commit(&mut self, window: &mut Surface) -> Result<()> {
        if window.is_closed() {
            return Ok(());
        }
        if self
            .parent
            .as_ref()
            .is_some_and(|parent| parent.published.replace(false))
        {
            self.child.changed = true;
        }
        if self.dirty {
            self.rebuild()?;
            self.dirty = false;
        }
        if self.first_focus && self.child.active {
            self.focus();
            self.first_focus = false;
            self.child.changed = true;
        }
        self.apply_pending_focus();
        let model = &mut self.model;
        self.child.commit(window, |host| WindowContent {
            sidebar: Node::spacer("dialog/unused-sidebar"),
            content: model.content(host),
            title: host.name.clone(),
            header: None,
            can_back: false,
            can_forward: false,
            foot: None,
        })
    }
}
impl nk_wayland::Application for Runner<'_> {
    fn close_requested(
        &mut self,
        request: nk_wayland::CloseRequest,
        window: &mut Surface,
    ) -> Result<()> {
        // The dialog owns completion. Its Cancel handler may decline while a
        // response is in flight, both standalone and with a suspended parent.
        request.cancel();
        self.interrupt_countdown();
        if self.parent.is_none() {
            self.refresh(window)?;
        }
        self.respond(DialogAnswer::Cancel, None, window)
    }

    fn modal_parent(&mut self) -> Option<&mut dyn nk_wayland::Application> {
        self.parent
            .as_mut()
            .map(|parent| parent as &mut dyn nk_wayland::Application)
    }
    fn window_controls(&self) -> bool {
        !self.child.modal_frame.as_ref().expect("modal host").alert
    }
    fn initial_size_limits(&self) -> Option<((u32, u32), (u32, u32))> {
        self.parent.is_none().then_some(self.limits)
    }
    fn take_startup_activation(&mut self) -> Option<String> {
        self.activation.take()
    }
    fn window_control_buttons(&self) -> nk_wayland::ControlsButtons {
        nk_wayland::ControlsButtons::Close
    }
    fn poll_interval_ms(&self) -> u32 {
        self.child.poll_interval_ms()
    }
    fn idle(&mut self, window: &mut Surface) -> Result<()> {
        self.refresh(window)?;
        if window.is_closed() {
            return Ok(());
        }
        for action in self.child.idle()? {
            self.activated(action, window)?;
        }
        if !window.is_closed() {
            if window.has_painted_frame() && !self.opened {
                self.opened = true;
                self.model.opened()?;
            }
            self.tick_countdown(window)?;
        }
        self.commit(window)
    }
    fn event(&mut self, event: Event, window: &mut Surface) -> Result<()> {
        if stops_countdown(&event) {
            self.interrupt_countdown();
        }
        if self.parent.is_none() {
            self.refresh(window)?;
            if window.is_closed() || matches!(event, Event::Closed) {
                return Ok(());
            }
        }
        if matches!(&event, Event::Configure) && self.parent.is_some() {
            window.set_title(&self.child.name)?;
            window.set_size_limits(self.limits.0, self.limits.1)?;
        }
        if let Event::Button {
            button: 0x110,
            pressed: true,
            serial,
            ..
        } = &event
            && let Some((x, y)) = window.root_pointer_position()
            && let Some([hx, hy, hw, hh]) = self
                .child
                .views
                .view_mut(self.child.page_view)
                .state_mut()
                .rect(&"dialog/header".into())
            && x >= hx
            && x < hx + hw
            && y >= hy
            && y < hy + hh
            && !self
                .child
                .views
                .view(self.child.page_view)
                .state()
                .rect(&"dialog/close".into())
                .is_some_and(|[cx, cy, cw, ch]| x >= cx && x < cx + cw && y >= cy && y < cy + ch)
        {
            window.move_from_pointer_press(*serial)?;
            return Ok(());
        }
        if let Event::Key(key) = &event
            && self.child.views.list().is_none()
            && matches!(key.sym, 0xff0d | 0xff8d)
            && !key.ctrl
            && !key.alt
        {
            let (handled, action) = self
                .child
                .views
                .view_mut(self.child.page_view)
                .state_mut()
                .enter();
            if let Some(action) = action {
                self.activated(action, window)?;
            }
            if !handled {
                let key = self
                    .child
                    .modal_frame
                    .as_ref()
                    .expect("modal host")
                    .spec
                    .buttons
                    .iter()
                    .find(|b| b.default && b.enabled)
                    .map(|b| Key(format!("dialog/response/{}", b.id)));
                if let Some(key) = key
                    && let Some(action) = self
                        .child
                        .views
                        .view_mut(self.child.page_view)
                        .state_mut()
                        .request(&key, true)
                {
                    self.activated(action, window)?;
                }
            }
            self.child.changed = true;
            self.child.paint_dirty = true;
            return self.commit(window);
        }
        let escape = matches!(&event,Event::Key(k) if k.sym==0xff1b);
        let (handled, actions) = self.child.event(event, window)?;
        for action in actions {
            self.activated(action, window)?;
        }
        if escape && !handled {
            self.respond(DialogAnswer::Cancel, None, window)?;
        }
        self.commit(window)
    }
    #[cfg(feature = "visual-inspector")]
    fn committed(&mut self, commit: u64) {
        self.model.inspection_committed(self.child, commit);
    }
    fn paint(&mut self, frame: Frame) -> Result<nk_wayland::Painted> {
        self.child.paint(frame)
    }
    fn material(&self) -> Option<Material> {
        self.child.material()
    }
    fn window_background(&self) -> Option<WindowBackground> {
        None
    }
}

fn size(value: (f64, f64)) -> (u32, u32) {
    (value.0.ceil().max(1.) as u32, value.1.ceil().max(1.) as u32)
}
fn fit_size(natural: (f64, f64), minimum: (f64, f64), maximum: (f64, f64)) -> Result<(f64, f64)> {
    if [
        natural.0, natural.1, minimum.0, minimum.1, maximum.0, maximum.1,
    ]
    .into_iter()
    .any(|n| !n.is_finite() || n < 0.)
        || minimum.0 > maximum.0
        || minimum.1 > maximum.1
        || maximum.0 < 1.
        || maximum.1 < 1.
    {
        return Err("dialog minimum does not fit the available size".into());
    }
    Ok((
        natural.0.clamp(minimum.0, maximum.0),
        natural.1.clamp(minimum.1, maximum.1),
    ))
}
impl Window {
    /// A modal draft on this window. The parent builder sees the latest owner model
    /// on appearance/explicit model updates, and once more before focus restoration.
    /// A local dialog failure cancels the draft. Parent and connection failures propagate.
    pub fn run_dialog(
        &mut self,
        window: &mut Surface,
        launcher: &Key,
        spec: Dialog,
        model: &mut dyn DialogContent,
        mut parent_page: impl FnMut(&Window) -> WindowContent,
    ) -> Result<DialogAnswer> {
        self.run_modal(
            window,
            launcher,
            spec,
            ModalKind::Dialog,
            model,
            &mut parent_page,
        )
    }
    pub fn run_alert(
        &mut self,
        window: &mut Surface,
        launcher: &Key,
        alert: Alert,
        mut updates: impl FnMut() -> Result<DialogUpdate>,
        mut parent_page: impl FnMut(&Window) -> WindowContent,
    ) -> Result<DialogAnswer> {
        let spec = Dialog {
            title: alert.title,
            buttons: alert.buttons,
            close_label: String::new(),
        };
        let description = alert.message.clone();
        let mut model = AlertContent {
            message: alert.message,
            detail: alert.detail,
            body: AlertBody::Updates(&mut updates),
        };
        self.run_modal(
            window,
            launcher,
            spec,
            ModalKind::Alert(description, alert.countdown),
            &mut model,
            &mut parent_page,
        )
    }
    fn run_modal(
        &mut self,
        window: &mut Surface,
        launcher: &Key,
        spec: Dialog,
        kind: ModalKind,
        model: &mut dyn DialogContent,
        parent_page: &mut dyn FnMut(&Window) -> WindowContent,
    ) -> Result<DialogAnswer> {
        if self.suspended || self.modal_frame.is_some() {
            return Ok(cancelled(launcher, "another modal host is already active"));
        }
        let page = self.views.view_mut(self.page_view).state_mut();
        let lease = if launcher.0.is_empty() {
            page.focus().cloned().and_then(|key| page.focus_lease(&key))
        } else {
            let lease = page.focus_lease(launcher).or_else(|| {
                // One in the title band (`WindowModel::header`).
                let band = self.views.view(self.band_view).state();
                band.focus_lease(launcher)
            });
            if lease.is_none() {
                return Ok(cancelled(
                    launcher,
                    "dialog launcher is not an eligible retained control",
                ));
            }
            lease
        };
        self.close_menu(window);
        let snapshot = Rc::new(RefCell::new(self.semantic_tree(window)));
        let prepared = (|| -> Result<_> {
            let mut child = Window::new(
                self.look.clone(),
                spec.title.clone(),
                self.text.fork()?,
                self.glyphs.clone(),
                self.reduced,
            );
            child.scale = self.scale;
            let limits = prepare(&mut child, spec, kind, model, Some(snapshot.clone()), None)?;
            Ok((child, limits))
        })();
        let (mut child, limits) = match prepared {
            Ok(prepared) => prepared,
            Err(error) => {
                self.focus_restore = lease;
                return Ok(cancelled(launcher, error));
            }
        };
        self.publish(window);
        self.suspended = true;
        self.active = false;
        self.changed = true;
        self.paint_dirty = true;
        self.band_dirty = true;
        self.views.view_mut(self.page_view).state_mut().blur();
        self.views.view_mut(self.band_view).state_mut().blur();
        self.views.cancel_paste();
        window.set_text_input(Default::default());
        *child.views.reader_mut() = std::mem::take(self.views.reader_mut());
        let mut answer = None;
        let options = nk_wayland::Options {
            material: true,
            map: true,
            app_id: "",
            title: "",
            size: size(child.size),
            require_material: Some("dialog requires Nidara material support"),
        };
        let result = nk_wayland::run_dialog_checked(
            Runner {
                parent: Some(SuspendedParent {
                    host: self,
                    rebuild: parent_page,
                    snapshot,
                    dirty: false,
                    published: Rc::new(Cell::new(false)),
                }),
                activation: None,
                child: &mut child,
                model,
                answer: &mut answer,
                limits,
                first_focus: true,
                pending_focus: None,
                opened: false,
                dirty: true,
            },
            window,
            options,
        );
        *self.views.reader_mut() = std::mem::take(child.views.reader_mut());
        self.suspended = false;
        let answer = match result {
            Ok(()) => answer.unwrap_or(DialogAnswer::Cancel),
            Err(nk_wayland::ModalRunError::Child(error)) => cancelled(launcher, error),
            Err(nk_wayland::ModalRunError::Fatal(error)) => return Err(error),
        };
        if !window.is_closed() {
            self.active = window.has_keyboard_focus();
            self.show(parent_page(self));
            self.focus_restore = lease;
            // Retire the modal publication even when focus has not returned yet.
            self.commit(window, &mut *parent_page)?;
        }
        Ok(answer)
    }
}

fn cancelled(launcher: &Key, error: impl std::fmt::Display) -> DialogAnswer {
    crate::diagnostics::warning(format!("dialog {} cancelled: {error}", launcher.0));
    DialogAnswer::Cancel
}

enum ModalKind {
    Dialog,
    Alert(String, Option<AlertCountdown>),
}

/// Prepare the same measured host for an independent or an app-modal toplevel.
fn prepare(
    child: &mut Window,
    mut spec: Dialog,
    kind: ModalKind,
    model: &mut dyn DialogContent,
    parent: Option<Rc<RefCell<Tree>>>,
    available: Option<(u32, u32)>,
) -> Result<((u32, u32), (u32, u32))> {
    let (alert, description, countdown) = match kind {
        ModalKind::Dialog => (false, String::new(), None),
        ModalKind::Alert(message, countdown) => (true, message, countdown),
    };
    if let Some(buttons) = model.buttons() {
        spec.buttons = buttons;
    }
    spec.validate()?;
    if !alert && (spec.close_label.is_empty() || spec.close_label.contains('\0')) {
        return Err("dialog requires a localized close label".into());
    }
    if let Some(timer) = &countdown
        && (!timer.text.contains("%d")
            || timer.response.as_ref().is_some_and(|id| {
                !spec
                    .buttons
                    .iter()
                    .any(|button| &button.id == id && button.default && button.enabled)
            }))
    {
        return Err(
            "alert countdown requires a localized template and an enabled default response".into(),
        );
    }
    child.modal_frame = Some(ModalFrame {
        close_label: spec.close_label.clone(),
        spec,
        alert,
        description,
        namespace: Namespace::new()?,
        parent,
        body_has_scroll: model.body_has_scroll(),
        countdown: countdown.map(Countdown::new),
        announcement: None,
    });
    // A parent sizes its own viewport. Hyalo fits the child to the work area of
    // the output where it maps the child, including reserved panel edges.
    let frame = &child.look.frame;
    let preferred = match (alert, model.wide()) {
        (true, _) => frame.alert,
        (_, true) => frame.content,
        _ => frame.dialog,
    };
    let room = available.map_or((frame.content, f64::from(u16::MAX)), |(w, h)| {
        (f64::from(w).min(frame.content), f64::from(h))
    });
    let modal = child.modal_frame.as_ref().expect("modal host");
    let chrome = WindowContent {
        sidebar: Node::spacer("unused"),
        content: Node::spacer("dialog/empty-measure"),
        title: child.name.clone(),
        header: None,
        can_back: false,
        can_forward: false,
        foot: None,
    };
    let root = modal.content(&chrome, &child.look, None, None);
    let mut measured = ViewState::new(0);
    let look = child.look.tokens.with_types(&child.look.types);
    let now = Instant::now();
    // Long answers, as some languages have, widen it: their row, laid with room to spare,
    // between the pane's own insets.
    measured.layout(&root, room, child.scale, look, child.text.as_mut(), now);
    let needed = if modal.alert {
        let widest = modal.widest_answer(&child.look, child.scale, child.text.as_mut());
        widest + 2. * child.look.tokens.spacing.px(ALERT_SIDE)
    } else {
        let inset = measured
            .rect(&"dialog/responses".into())
            .map_or(0., |r| r[0]);
        let answers = modal
            .spec
            .buttons
            .iter()
            .filter_map(|b| measured.rect(&format!("dialog/response/{}", b.id).into()));
        let (left, right) = answers.fold((f64::MAX, 0_f64), |(l, r), b| {
            (l.min(b[0]), r.max(b[0] + b[2]))
        });
        right - left + 2. * inset
    }
    .ceil();
    let maximum = (preferred.max(needed).min(room.0), room.1);
    let side_by_side = modal.side_by_side(maximum.0, &child.look, child.scale, child.text.as_mut());
    let root = modal.content(&chrome, &child.look, None, side_by_side);
    measured.layout(&root, maximum, child.scale, look, child.text.as_mut(), now);
    let mut minimum = measured.natural_size(child.text.as_mut());
    child.size = maximum;
    let page = WindowContent {
        sidebar: Node::spacer("dialog/unused-sidebar"),
        content: model.content(child),
        title: child.name.clone(),
        header: None,
        can_back: false,
        can_forward: false,
        foot: None,
    };
    child.show(page);
    let (natural, minimum_height) = child
        .views
        .view_mut(child.page_view)
        .state_mut()
        .size_metrics(child.text.as_mut());
    let modal = child.modal_frame.as_ref().expect("modal host");
    if modal.body_has_scroll {
        minimum.1 = minimum.1.max(minimum_height);
    }
    child.size = fit_size(natural, minimum, maximum)?;
    child.lay(Instant::now());
    let mut limits = size(maximum);
    if available.is_none() {
        limits.1 = 0;
    }
    Ok((size(minimum), limits))
}

impl Dialog {
    /// Run a parentless toplevel. The caller owns its model and supplies the app
    /// identity, size cap and optional Wayland grant. Hyalo decides focus and placement.
    pub fn run_parentless(
        self,
        host: Window,
        options: nk_wayland::Options<'_>,
        activation: Option<String>,
        model: &mut dyn DialogContent,
    ) -> Result<DialogAnswer> {
        run_parentless(self, ModalKind::Dialog, host, options, activation, model)
    }
}

impl Alert {
    /// Run a parentless alert. The model can supply detail below the alert text
    /// and handle asynchronous service responses.
    pub fn run_parentless(
        self,
        host: Window,
        options: nk_wayland::Options<'_>,
        activation: Option<String>,
        model: &mut dyn DialogContent,
    ) -> Result<DialogAnswer> {
        let spec = Dialog {
            title: self.title,
            buttons: self.buttons,
            close_label: String::new(),
        };
        let kind = ModalKind::Alert(self.message.clone(), self.countdown);
        let mut model = AlertContent {
            message: self.message,
            detail: self.detail,
            body: AlertBody::Content(model),
        };
        run_parentless(spec, kind, host, options, activation, &mut model)
    }
}

fn run_parentless(
    spec: Dialog,
    kind: ModalKind,
    mut child: Window,
    options: nk_wayland::Options<'_>,
    activation: Option<String>,
    model: &mut dyn DialogContent,
) -> Result<DialogAnswer> {
    child.name.clone_from(&spec.title);
    let title = spec.title.clone();
    let limits = prepare(&mut child, spec, kind, model, None, Some(options.size))?;
    let initial_size = size(child.size);
    let mut answer = None;
    nk_wayland::run(
        Runner {
            parent: None,
            activation,
            child: &mut child,
            model,
            answer: &mut answer,
            limits,
            first_focus: true,
            pending_focus: None,
            opened: false,
            dirty: false,
        },
        nk_wayland::Options {
            title: &title,
            size: initial_size,
            ..options
        },
        Instant::now(),
    )?;
    Ok(answer.unwrap_or(DialogAnswer::Cancel))
}

enum AlertBody<'a> {
    Updates(&'a mut dyn FnMut() -> Result<DialogUpdate>),
    Content(&'a mut dyn DialogContent),
}

struct AlertContent<'a> {
    message: String,
    detail: Option<String>,
    body: AlertBody<'a>,
}
impl DialogContent for AlertContent<'_> {
    fn opened(&mut self) -> Result<()> {
        match &mut self.body {
            AlertBody::Content(body) => body.opened(),
            AlertBody::Updates(_) => Ok(()),
        }
    }

    fn poll(&mut self) -> Result<DialogUpdate> {
        let update = match &mut self.body {
            AlertBody::Content(body) => body.poll(),
            AlertBody::Updates(updates) => updates(),
        }?;
        if let Some(message) = &update.message {
            self.message.clone_from(message);
        }
        Ok(update)
    }
    fn content(&mut self, host: &Window) -> Node {
        let message = host
            .modal_frame
            .as_ref()
            .and_then(|frame| frame.countdown.as_ref())
            .and_then(Countdown::message)
            .map_or_else(
                || self.message.clone(),
                |seconds| {
                    if self.message.is_empty() {
                        seconds
                    } else {
                        format!("{}\n{}", self.message, seconds)
                    }
                },
            );
        let mut nodes = vec![
            Node::text(
                "alert/message",
                message,
                host.look.types.style(Type::Body, Weight::Regular),
            )
            .lines(usize::MAX),
        ];
        if let Some(detail) = &self.detail {
            nodes.push(
                Node::text(
                    "alert/detail",
                    detail.clone(),
                    host.look.types.style(Type::Small, Weight::Regular),
                )
                .lines(usize::MAX)
                .ink(crate::Ink::Dim),
            );
        }
        if let AlertBody::Content(body) = &mut self.body {
            nodes.push(body.content(host));
        }
        Node::column("alert/content", nodes).gap(crate::Space::S3)
    }
    fn activated(&mut self, action: Activated) -> Result<()> {
        if let AlertBody::Content(body) = &mut self.body {
            body.activated(action)?;
        }
        Ok(())
    }
    fn buttons(&self) -> Option<Vec<DialogButton>> {
        match &self.body {
            AlertBody::Content(body) => body.buttons(),
            AlertBody::Updates(_) => None,
        }
    }
    fn respond(&mut self, answer: &DialogAnswer, button: Option<&str>) -> Result<bool> {
        match &mut self.body {
            AlertBody::Content(body) => body.respond(answer, button),
            AlertBody::Updates(_) => Ok(true),
        }
    }
    fn withdrawn(&self) -> bool {
        matches!(&self.body, AlertBody::Content(body) if body.withdrawn())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_response_is_made_by_what_it_does() {
        let dialog = Dialog {
            title: "Delete?".into(),
            close_label: "Close".into(),
            buttons: vec![
                DialogButton::accept("ok", "OK"),
                DialogButton::new("other", "Other"),
                DialogButton::cancel("no", "Cancel"),
            ],
        };
        dialog.validate().unwrap();
        let order: Vec<_> = dialog.ordered().iter().map(|b| b.id.as_str()).collect();
        assert_eq!(order, ["no", "other", "ok"]);
        assert_eq!(dialog.initial_response().unwrap().id, "ok");
        assert_eq!(dialog.answer("no"), Some(DialogAnswer::Cancel));
        let red = DialogButton::destructive("delete", "Delete").enabled(false);
        assert!(red.destructive && !red.default && !red.enabled);
    }

    fn button(id: &str, default: bool, cancel: bool, destructive: bool) -> DialogButton {
        DialogButton {
            id: id.into(),
            label: id.into(),
            default,
            cancel,
            destructive,
            enabled: true,
        }
    }
    #[test]
    fn natural_bounds_scroll_content_without_inventing_a_window_floor() {
        assert_eq!(
            fit_size((240., 90.), (200., 70.), (800., 600.)).unwrap(),
            (240., 90.)
        );
        assert_eq!(
            fit_size((1200., 1000.), (200., 70.), (800., 600.)).unwrap(),
            (800., 600.)
        );
        assert_eq!(
            fit_size((10., 10.), (200., 70.), (800., 600.)).unwrap(),
            (200., 70.)
        );
        assert!(fit_size((200., 90.), (200., 70.), (150., 600.)).is_err());
        assert!(fit_size((f64::NAN, 90.), (200., 70.), (800., 600.)).is_err());
    }
    #[test]
    fn responses_validate_and_order_cancel_before_default() {
        let mut d = Dialog {
            title: "Dialog".into(),
            close_label: "Close".into(),
            buttons: vec![
                button("ok", true, false, false),
                button("other", false, false, false),
                button("cancel", false, true, false),
            ],
        };
        d.validate().unwrap();
        assert_eq!(
            d.ordered()
                .iter()
                .map(|b| b.id.as_str())
                .collect::<Vec<_>>(),
            ["cancel", "other", "ok"]
        );
        assert_eq!(d.answer("ok"), Some(DialogAnswer::Button("ok".into())));
        assert_eq!(d.answer("cancel"), Some(DialogAnswer::Cancel));
        assert_eq!(d.answer("unknown"), None);
        d.buttons[0].destructive = true;
        assert!(d.validate().unwrap_err().contains("destructive"));
    }
    #[test]
    fn initial_response_skips_destructive_and_disabled_choices_without_inventing_a_default() {
        let mut d = Dialog {
            title: "Delete?".into(),
            close_label: "Close".into(),
            buttons: vec![
                button("delete", false, false, true),
                button("keep", false, false, false),
            ],
        };
        d.validate().unwrap();
        assert_eq!(d.initial_response().unwrap().id, "keep");
        assert!(
            d.buttons.iter().all(|b| !b.default),
            "focus does not declare a default"
        );
        d.buttons[1].enabled = false;
        assert!(d.initial_response().is_none());
        d.buttons.truncate(1);
        assert!(d.initial_response().is_none());
        d.buttons.push(button("other", false, false, false));
        d.buttons.push(button("safe-default", true, false, false));
        assert_eq!(d.initial_response().unwrap().id, "safe-default");
        d.buttons.last_mut().unwrap().enabled = false;
        assert_eq!(d.initial_response().unwrap().id, "other");
        d.buttons.push(button("cancel", false, true, false));
        assert_eq!(d.initial_response().unwrap().id, "cancel");
    }
    #[test]
    fn modal_namespace_never_reuses_ids_or_accepts_parent_requests() {
        let a = Namespace::new().unwrap();
        let b = Namespace::new().unwrap();
        assert_ne!(a.id(2).unwrap(), b.id(2).unwrap());
        assert!(a.request(Request::Activate(2)).is_none());
        assert!(b.request(Request::Activate(a.id(2).unwrap())).is_none());
        assert!(matches!(
            a.request(Request::Activate(a.id(2).unwrap())),
            Some(Request::Activate(2))
        ));
        assert!(a.id(u64::from(u32::MAX) + 1).is_err());
    }
    #[test]
    fn timed_alert_updates_the_message_and_announces_only_milestones() {
        let now = Instant::now();
        let deadline = now + std::time::Duration::from_secs(60);
        let mut timer = Countdown::new(AlertCountdown {
            deadline,
            text: "In %d seconds".into(),
            response: Some("yes".into()),
        });
        assert_eq!(timer.message().as_deref(), Some("In 60 seconds"));
        assert_eq!(
            timer.tick(now + std::time::Duration::from_secs(1)),
            (true, false)
        );
        assert_eq!(timer.message().as_deref(), Some("In 59 seconds"));
        assert_eq!(timer.announcement.as_deref(), Some("In 60 seconds"));
        timer.tick(now + std::time::Duration::from_secs(31));
        assert_eq!(timer.announcement.as_deref(), Some("In 29 seconds"));
        assert_eq!(timer.tick(deadline), (true, true));
    }

    #[test]
    fn only_acting_in_the_alert_stops_its_countdown_not_leaving_it() {
        assert!(!stops_countdown(&Event::Focus(false)));
        assert!(!stops_countdown(&Event::Focus(true)));
        assert!(stops_countdown(&Event::Button {
            button: 0x110,
            pressed: true,
            serial: 1,
            time: 0,
            modifiers: Default::default(),
        }));
    }

    #[test]
    fn timed_alert_input_stops_only_locally_owned_timeouts() {
        let now = Instant::now();
        let config = AlertCountdown {
            deadline: now + std::time::Duration::from_secs(15),
            text: "In %d seconds".into(),
            response: None,
        };
        let mut external = Countdown::new(config.clone());
        let mut local = Countdown::new(AlertCountdown {
            response: Some("yes".into()),
            ..config.clone()
        });
        assert!(!external.interrupt());
        assert!(local.interrupt());
        assert_eq!(local.tick(config.deadline), (false, false));
        assert_eq!(local.message(), None);
        assert_eq!(external.tick(config.deadline), (true, true));
    }

    fn test_frame() -> ModalFrame {
        ModalFrame {
            spec: Dialog {
                title: "System alert".into(),
                buttons: vec![button("confirm", true, false, false)],
                close_label: String::new(),
            },
            alert: true,
            description: "Confirm the request".into(),
            namespace: Namespace::new().unwrap(),
            parent: None,
            close_label: String::new(),
            body_has_scroll: false,
            countdown: None,
            announcement: None,
        }
    }
    #[test]
    fn response_row_tracks_the_bottom_with_either_scroll_owner() {
        let host = crate::testing::window();
        let mut frame = test_frame();
        let mut state = ViewState::new(1);
        let mut text = crate::tests::backend();
        for own in [false, true] {
            frame.body_has_scroll = own;
            frame.alert = own;
            let fields = Node::column("fields", vec![]).height(170.);
            let page = WindowContent {
                sidebar: Node::spacer("unused"),
                content: if own {
                    Node::scroll("custom", fields).grow()
                } else {
                    fields
                },
                title: String::new(),
                header: None,
                can_back: false,
                can_forward: false,
                foot: None,
            };
            let root = frame.content(&page, host.look(), None, None);
            for h in [400., 180.] {
                state.layout(
                    &root,
                    (440., h),
                    1.,
                    host.look().tokens.with_types(&host.look().types),
                    &mut text,
                    Instant::now(),
                );
                let header = state.rect(&"dialog/header".into()).unwrap();
                let row = state.rect(&"dialog/responses".into()).unwrap();
                let below = if own { 16. } else { header[1] };
                assert_eq!(row[1] + row[3], h - below);
                assert_eq!(state.rect(&"dialog/scroll".into()).is_none(), own);
            }
        }
    }
    #[test]
    fn an_alert_is_narrower_than_a_form_and_only_long_answers_widen_them() {
        struct Text(bool);
        impl DialogContent for Text {
            fn content(&mut self, _: &Window) -> Node {
                let text = "word ".repeat(100);
                Node::text("long", text, crate::tests::style(14.)).lines(20)
            }
            fn activated(&mut self, _: Activated) -> Result<()> {
                Ok(())
            }
            fn wide(&self) -> bool {
                self.0
            }
        }
        let width = |kind: ModalKind, wide: bool, answer: &str| {
            let mut child = crate::testing::window();
            let mut confirm = button("confirm", true, false, false);
            confirm.label = answer.into();
            let spec = Dialog {
                title: "Title".into(),
                buttons: vec![confirm],
                close_label: "Close".into(),
            };
            prepare(&mut child, spec, kind, &mut Text(wide), None, None).unwrap();
            child.size.0
        };
        let alert = || ModalKind::Alert("Message".into(), None);
        let frame = crate::testing::frame_style();
        assert_eq!(width(alert(), false, "OK"), frame.alert);
        assert_eq!(width(ModalKind::Dialog, false, "OK"), frame.dialog);
        assert_eq!(width(ModalKind::Dialog, true, "OK"), frame.content);
        let long = width(alert(), false, &"answer ".repeat(12));
        assert!(long > frame.alert && long <= frame.content, "{long}");
    }
    /// Two short answers share an alert's width in halves; three, or two long ones, stack with
    /// the default on top and the way out at the bottom. A dialog keeps its row.
    #[test]
    fn an_alert_stacks_the_answers_that_do_not_fit_side_by_side() {
        let placed = |kind: ModalKind, buttons: Vec<DialogButton>| {
            let ids: Vec<_> = buttons.iter().map(|b| b.id.clone()).collect();
            let mut child = crate::testing::window();
            let spec = Dialog {
                title: "Title".into(),
                buttons,
                close_label: "Close".into(),
            };
            struct Empty;
            impl DialogContent for Empty {
                fn content(&mut self, _: &Window) -> Node {
                    Node::spacer("empty")
                }
                fn activated(&mut self, _: Activated) -> Result<()> {
                    Ok(())
                }
            }
            prepare(&mut child, spec, kind, &mut Empty, None, None).unwrap();
            let state = child.views.view_mut(child.page_view).state_mut();
            ids.iter()
                .map(|id| {
                    let key = format!("dialog/response/{id}").into();
                    state.rect(&key).unwrap()
                })
                .collect::<Vec<_>>()
        };
        let alert = || ModalKind::Alert("Message".into(), None);
        let cancel = || DialogButton::cancel("cancel", "Cancel");
        let two = placed(alert(), vec![DialogButton::accept("ok", "Go"), cancel()]);
        assert_eq!(two[0][1], two[1][1], "one row");
        assert_eq!(two[0][2], two[1][2], "halves");
        assert!(two[1][0] < two[0][0], "the way out first");
        let three = vec![
            cancel(),
            DialogButton::destructive("discard", "Discard"),
            DialogButton::accept("save", "Save"),
        ];
        let stacked = placed(alert(), three.clone());
        assert!(stacked[2][1] < stacked[1][1] && stacked[1][1] < stacked[0][1]);
        assert!(stacked.iter().all(|r| r[2] == 280. - 32.), "{stacked:?}");
        let long = DialogButton::accept("ok", "Keep these settings");
        let long = placed(alert(), vec![long, cancel()]);
        assert!(long[0][1] < long[1][1], "words that do not fit in halves");
        let form = placed(ModalKind::Dialog, three);
        assert!(form.iter().all(|r| r[1] == form[0][1]), "a dialog's row");
    }
    /// A red answer is solid only when no accent answer stands beside it.
    #[test]
    fn a_red_answer_is_faint_beside_the_default_one() {
        use crate::components::ButtonAppearance::{ConfirmDestructive, Destructive};
        let red = |others: Vec<DialogButton>| {
            let mut frame = test_frame();
            let delete = DialogButton::destructive("delete", "Delete");
            frame.spec.buttons = vec![delete.clone()];
            frame.spec.buttons.extend(others);
            let node = frame.response(&delete);
            let crate::view::Kind::Control(c) = node.kind else {
                unreachable!()
            };
            let Some(crate::Part::Button(b)) = c.part.map(|p| *p) else {
                unreachable!()
            };
            b.appearance
        };
        assert_eq!(
            red(vec![DialogButton::cancel("no", "No")]),
            ConfirmDestructive
        );
        assert_eq!(red(vec![DialogButton::accept("save", "Save")]), Destructive);
    }
    #[test]
    fn automatic_dialog_focus_preserves_modality_including_late_fields() {
        let mut frame = test_frame();
        let button = |k: &str| Node::button(k, k, k, crate::tests::style(14.));
        let mut state = ViewState::new(1);
        state.layout(
            &Node::column(
                "root",
                vec![
                    Node::column("dialog/content", vec![button("details"), button("field")]),
                    button("dialog/response/confirm"),
                ],
            ),
            (400., 300.),
            1.,
            crate::tests::tokens().with_types(&crate::tests::types()),
            &mut crate::tests::backend(),
            Instant::now(),
        );
        frame.focus_initial(&mut state);
        assert_eq!(state.focus(), Some(&"dialog/response/confirm".into()));
        assert!(!state.focus_visible());
        frame.alert = false;
        frame.focus_initial(&mut state);
        assert_eq!(state.focus(), Some(&"details".into()));
        assert!(!state.focus_visible());
        state.focus_automatically(&"field".into());
        assert_eq!(state.focus(), Some(&"field".into()));
        assert!(!state.focus_visible());
        state.key(KeyInput::Tab);
        assert!(state.focus_visible());
        state.focus_automatically(&"field".into());
        assert!(state.focus_visible());
        state.hide_ring();
        state.request(&"details".into(), false);
        assert!(state.focus_visible());
    }

    #[test]
    fn parentless_alert_is_the_published_root_without_claiming_focus() {
        let namespace = Namespace::new().unwrap();
        let frame = ModalFrame {
            spec: Dialog {
                title: "System alert".into(),
                buttons: vec![button("confirm", true, false, false)],
                close_label: String::new(),
            },
            alert: true,
            description: "Confirm the request".into(),
            namespace: namespace.clone(),
            parent: None,
            close_label: String::new(),
            body_has_scroll: false,
            countdown: None,
            announcement: None,
        };
        let mut root = nk_a11y::Node::new(1, nk_a11y::Role::Window, "System alert");
        root.children.push(2);
        let mut response = nk_a11y::Node::new(2, nk_a11y::Role::Button, "Confirm");
        response.states.focused = true;
        let tree = Tree {
            root: 1,
            nodes: [(1, root), (2, response)].into(),
        };
        let inactive = frame.publish(tree.clone(), false).unwrap();
        inactive.validate().unwrap();
        let root = &inactive.nodes[&inactive.root];
        assert_eq!(root.id, namespace.id(1).unwrap());
        assert_eq!(root.role, nk_a11y::Role::Alert);
        assert_eq!(root.description, "Confirm the request");
        assert!(root.states.modal);
        let response = namespace.id(2).unwrap();
        assert!(!inactive.nodes[&response].states.focused);
        assert!(
            frame.publish(tree, true).unwrap().nodes[&response]
                .states
                .focused
        );
        assert!(frame.request(Request::Activate(2)).is_none());
        assert!(matches!(
            frame.request(Request::Activate(response)),
            Some(Request::Activate(2))
        ));
    }
    #[test]
    fn modal_projection_disables_parent_and_remaps_relations_and_selection() {
        let mut root = nk_a11y::Node::new(1, nk_a11y::Role::Window, "Parent");
        root.children.push(2);
        let mut opener = nk_a11y::Node::new(2, nk_a11y::Role::Button, "Open");
        opener.actions.push(nk_a11y::Action::Activate);
        opener.states.focused = true;
        let parent = Tree {
            root: 1,
            nodes: [(1, root), (2, opener)].into(),
        };
        let mut root = nk_a11y::Node::new(1, nk_a11y::Role::Dialog, "Dialog");
        root.children.push(2);
        root.active_descendant = Some(2);
        let mut item = nk_a11y::Node::new(2, nk_a11y::Role::Button, "Confirm");
        item.relations.push(nk_a11y::Relation::LabelledBy(1));
        item.actions.push(nk_a11y::Action::Activate);
        let n = Namespace::new().unwrap();
        let tree = modal_tree(
            parent,
            n.tree(Tree {
                root: 1,
                nodes: [(1, root), (2, item)].into(),
            })
            .unwrap(),
        );
        tree.validate().unwrap();
        assert!(tree.nodes[&2].actions.is_empty());
        assert!(tree.nodes[&2].states.disabled);
        assert!(!tree.nodes[&2].states.focused);
        assert_eq!(
            tree.nodes[&n.id(1).unwrap()].active_descendant,
            Some(n.id(2).unwrap())
        );
        assert_eq!(
            tree.nodes[&n.id(2).unwrap()].relations,
            vec![nk_a11y::Relation::LabelledBy(n.id(1).unwrap())]
        );
        assert!(!tree.nodes[&n.id(2).unwrap()].actions.is_empty());
    }
}
