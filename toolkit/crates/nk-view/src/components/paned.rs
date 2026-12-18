// SPDX-License-Identifier: LGPL-3.0-or-later
//! The divider of a split view (`nk::Paned`, `Gtk.Paned`, `NSSplitView`): the handle between
//! two panes, dragged or stepped to give one pane room from the other. Its value is the start
//! pane's length in logical pixels, which the app holds and gives back (as a slider's value):
//! the divider reports each length while it is dragged and the last when it is let go. Its
//! line is the kit's one line (`list.separator`); a reader hears a separator with a value it
//! may set, as GTK's paned handle is.
use super::*;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Divider {
    /// The start pane's length, as the app gave it.
    pub position: f64,
    /// The panes are one above the other, so the divider runs across and moves down.
    pub vertical: bool,
    /// The least each pane is made, start and end; `None`: the tokens' `paned.minPane`.
    pub min: (Option<f64>, Option<f64>),
}
#[derive(Default)]
struct State {
    /// The length while the pointer holds the divider.
    held: Option<f64>,
    /// A length set by a key or a reader, until the app answers.
    set: Option<f64>,
    /// A length reported while dragging, not yet taken by the view.
    slid: Option<Value>,
}
impl Divider {
    fn current(&self, state: Option<&dyn Any>) -> f64 {
        let s = state.and_then(|s| s.downcast_ref::<State>());
        s.and_then(|s| s.held.or(s.set)).unwrap_or(self.position)
    }
    /// The split view's own extent along the axis the divider moves on: where it starts, and
    /// how long it is. The divider lies directly in it (`nk::Paned`'s body).
    fn split(&self, cx: &Read<'_>) -> Option<(f64, f64)> {
        let me = cx.placed.iter().find(|p| &p.key == cx.key)?;
        let parent = cx.placed.get(me.parent?)?;
        let r = parent.rect;
        Some(if self.vertical {
            (r[1], r[3])
        } else {
            (r[0], r[2])
        })
    }
    /// The lengths the start pane may take, with both panes at least their least.
    fn bounds(&self, cx: &Read<'_>) -> Option<(f64, f64, f64)> {
        let t = &cx.look.tokens.structure;
        let (lo, total) = self.split(cx)?;
        let least = self.min.0.unwrap_or(t.paned_min);
        let most = (total - t.paned_handle - self.min.1.unwrap_or(t.paned_min)).max(least);
        Some((lo, least, most))
    }
    fn change(&self, cx: &mut Input<'_>, value: f64, hold: bool, drag: bool) {
        let before = self.current(cx.state.as_deref());
        let Some(state) = cx
            .state
            .as_deref_mut()
            .and_then(|s| s.downcast_mut::<State>())
        else {
            return;
        };
        if hold {
            state.held = Some(value);
        } else {
            state.set = Some(value);
        }
        if (value - before).abs() > f64::EPSILON {
            let value = Value::Number(value);
            cx.effects.value = Some(value.clone());
            cx.effects.redraw = true;
            if drag {
                state.slid = Some(value);
            } else {
                cx.effects.activate = true;
            }
        }
        cx.effects.handled = true;
    }
    /// Its value clamped to what both panes allow, once the split view is placed.
    fn clamped(&self, cx: &Input<'_>, value: f64) -> f64 {
        match cx.context.and_then(|read| self.bounds(&read)) {
            Some((_, least, most)) => value.clamp(least, most).round(),
            None => value.max(0.).round(),
        }
    }
}
impl Component for Divider {
    fn body(&self, cx: &Build<'_>) -> Node {
        // The rule fills the handle and the view draws its line down the middle, one device
        // pixel wide, as every rule's.
        Node::rule(cx.key("line"))
    }
    fn frame(&self, look: ComponentContext<'_>) -> FrameSpec {
        let handle = look.tokens.structure.paned_handle;
        FrameSpec {
            least: if self.vertical {
                (0., handle)
            } else {
                (handle, 0.)
            },
        }
    }
    fn focus_outline(&self, cx: &Read<'_>) -> Option<FocusOutline> {
        Some(FocusOutline::rounded(cx.rect, 0.))
    }
    fn state(&self) -> Option<Box<dyn Any>> {
        Some(Box::<State>::default())
    }
    fn reconcile(&self, state: Option<&mut dyn Any>) {
        if let Some(s) = state.and_then(|s| s.downcast_mut::<State>()) {
            s.set = None;
        }
    }
    fn cancel(&self, state: Option<&mut dyn Any>) {
        if let Some(s) = state.and_then(|s| s.downcast_mut::<State>()) {
            s.held = None;
            s.slid = None;
        }
    }
    fn reports_drag(&self) -> bool {
        true
    }
    fn take_changed(&self, state: Option<&mut dyn Any>) -> Option<Value> {
        state?.downcast_mut::<State>()?.slid.take()
    }
    fn value(&self, state: Option<&dyn Any>) -> Option<Value> {
        Some(Value::Number(self.current(state)))
    }
    fn drag_behavior(&self, cx: &Input<'_>) -> Option<Drag> {
        let read = cx.context?;
        let (lo, least, most) = self.bounds(&read)?;
        let half = read.look.tokens.structure.paned_handle / 2.;
        // The track is the split view itself: the pointer at `x` puts the divider's middle
        // there, so a press on the divider leaves it where it is.
        Some(Drag::track(
            &crate::view::Slider::new(least, most, 1., self.current(cx.state.as_deref())),
            if self.vertical {
                crate::Axis::Vertical
            } else {
                crate::Axis::Horizontal
            },
            lo + half + least,
            (most - least).max(1.),
        ))
    }
    fn drag_value(&self, cx: &mut Input<'_>, value: DragValue) {
        match value {
            DragValue::Started(v) | DragValue::Changed(v) => {
                let v = self.clamped(cx, v);
                self.change(cx, v, true, true);
            }
            DragValue::Finished => {
                let value = self.current(cx.state.as_deref());
                if let Some(s) = cx
                    .state
                    .as_deref_mut()
                    .and_then(|s| s.downcast_mut::<State>())
                {
                    s.held = None;
                    s.slid = None;
                    s.set = Some(value);
                }
                cx.effects.activate = true;
                cx.effects.value = Some(Value::Number(value));
            }
            _ => {}
        }
    }
    fn step_behavior(&self, cx: &Input<'_>) -> Option<Step> {
        let read = cx.context?;
        let (_, least, most) = self.bounds(&read)?;
        let t = &read.look.tokens.structure;
        let current = self.current(cx.state.as_deref());
        // Stepped from where it is, so the arrows never pull it onto a grid of steps: the
        // range runs whole steps from it past both ends, and the ends are clamped back.
        let below = ((current - least) / t.paned_step).ceil().max(0.);
        let above = ((most - current) / t.paned_step).ceil().max(0.);
        let range = crate::view::Slider::new(
            current - below * t.paned_step,
            current + above * t.paned_step,
            t.paned_step,
            current,
        );
        Some(Step::range(&range, current, t.paned_page_steps))
    }
    fn step_value(&self, cx: &mut Input<'_>, value: f64) {
        let value = self.clamped(cx, value);
        self.change(cx, value, false, false);
    }
    fn request(&self, cx: &mut Input<'_>, request: Request) {
        if let Request::Set(value) = request
            && let Some(value) = value.number()
        {
            let value = self.clamped(cx, value);
            self.change(cx, value, false, false);
        }
    }
    fn semantics(&self, cx: &Read<'_>, n: &mut nk_a11y::Node, _: &mut Vec<SemanticChild>) {
        n.role = nk_a11y::Role::Separator;
        n.actions = vec![nk_a11y::Action::Focus, nk_a11y::Action::SetValue];
        let current = self.current(cx.state);
        let (least, most) = self
            .bounds(cx)
            .map_or((0., current), |(_, least, most)| (least, most));
        n.value = Some(nk_a11y::ValueInfo {
            min: least,
            max: most,
            current,
            step: cx.look.tokens.structure.paned_step,
            text: format!("{current:.0}"),
        });
    }
    fn paint(&self, cx: &mut Paint<'_>, phase: PaintPhase) {
        if phase != PaintPhase::Over {
            return;
        }
        let active = cx.interaction.enabled
            && (cx.interaction.hover || cx.interaction.pressed || cx.read.focused);
        if !active {
            return;
        }
        // While it is the pointer's or the keyboard's, its line takes the active ink over the
        // rule the view draws at rest.
        let Some(line) = cx.read.part("line") else {
            return;
        };
        let r = line.rect;
        let r = if self.vertical {
            [r[0], r[1] + (r[3] - 1.) / 2., r[2], 1.]
        } else {
            [r[0] + (r[2] - 1.) / 2., r[1], 1., r[3]]
        };
        let ink = cx.ink(cx.look.tokens.structure.paned_active);
        let visible = cx.visible;
        cx.canvas.clip(rect(&visible));
        cx.canvas.rect(rect(&r), ink);
        cx.canvas.pop_clip();
    }
}
