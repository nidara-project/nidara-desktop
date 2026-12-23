// SPDX-License-Identifier: LGPL-3.0-or-later
//! An app-owned disclosure: a whole-row toggle header followed by an ordinary Reveal.
use super::*;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Disclosure {
    pub label: String,
    pub expanded: bool,
}
#[derive(Default)]
struct State {
    pending: Option<bool>,
}
impl Disclosure {
    /// Just the header, for a standalone row or a gallery state specimen.
    pub(crate) fn header(self, key: impl Into<Key>, action: impl Into<String>) -> Node {
        let key = key.into();
        let mut node = Node::control(
            key.clone(),
            self.label.clone(),
            action,
            Node::spacer(format!("{}/body", key.0)),
        )
        .role(crate::Role::Toggle);
        if let Kind::Control(c) = &mut node.kind {
            c.part = Some(Box::new(Part::Disclosure(self)));
        }
        node
    }
    fn current(&self, state: Option<&dyn Any>) -> bool {
        state
            .and_then(|s| s.downcast_ref::<State>())
            .and_then(|s| s.pending)
            .unwrap_or(self.expanded)
    }
    fn set(&self, cx: &mut Input<'_>, expanded: bool) {
        if self.current(cx.state.as_deref()) == expanded {
            cx.effects.handled = true;
            return;
        }
        if let Some(s) = cx
            .state
            .as_deref_mut()
            .and_then(|s| s.downcast_mut::<State>())
        {
            s.pending = Some(expanded);
        }
        cx.effects.handled = true;
        cx.effects.activate = true;
        cx.effects.redraw = true;
        cx.effects.value = Some(Value::Bool(expanded));
    }
}
/// How much ink its wash has: twice the hover's while pressed, as a tab's close button.
fn wash_share(t: &crate::DisclosureStyle, i: Interaction) -> f64 {
    t.hover_opacity * if i.pressed { 2. } else { 1. }
}
impl Component for Disclosure {
    fn press_behavior(&self) -> Option<Press> {
        Some(Press)
    }
    fn focus_outline(&self, cx: &Read<'_>) -> Option<FocusOutline> {
        // The corner of an activatable list row, the row it is drawn as (VIEW.md §13.6).
        Some(FocusOutline::rounded(
            self.silhouette(cx),
            cx.look.tokens.radii.px(crate::Radius::Sm),
        ))
    }
    fn body(&self, cx: &Build<'_>) -> Node {
        Node::row(
            cx.key("body"),
            vec![
                Node::text(
                    cx.key("label"),
                    self.label.clone(),
                    cx.look
                        .types
                        .style(crate::Type::Body, crate::Weight::Regular),
                )
                .grow(),
                Node::row(cx.key("chevron"), vec![])
                    .width(cx.look.tokens.disclosure.icon_size)
                    .height(cx.look.tokens.disclosure.icon_size),
            ],
        )
        .align(crate::Align::Center)
        .margin_px(
            cx.look.tokens.disclosure.padding,
            cx.look.tokens.disclosure.padding,
        )
    }
    fn frame(&self, look: ComponentContext<'_>) -> FrameSpec {
        FrameSpec {
            least: (0., look.tokens.disclosure.height),
        }
    }
    fn target(&self) -> Option<f64> {
        Some(f64::from(self.expanded))
    }
    fn state(&self) -> Option<Box<dyn Any>> {
        Some(Box::<State>::default())
    }
    fn reconcile(&self, state: Option<&mut dyn Any>) {
        self.cancel(state);
    }
    fn cancel(&self, state: Option<&mut dyn Any>) {
        if let Some(s) = state.and_then(|s| s.downcast_mut::<State>()) {
            s.pending = None;
        }
    }
    fn value(&self, state: Option<&dyn Any>) -> Option<Value> {
        Some(Value::Bool(self.current(state)))
    }
    fn activate(&self, cx: &mut Input<'_>) {
        self.set(cx, !self.current(cx.state.as_deref()));
    }
    fn request(&self, cx: &mut Input<'_>, request: Request) {
        match request {
            Request::Activate => self.activate(cx),
            Request::Set(Value::Bool(v)) | Request::Expanded(v) => self.set(cx, v),
            _ => {}
        }
    }
    fn semantics(&self, cx: &Read<'_>, node: &mut nk_a11y::Node, _: &mut Vec<SemanticChild>) {
        node.role = nk_a11y::Role::ToggleButton;
        node.states.expandable = true;
        node.states.expanded = self.current(cx.state);
    }
    fn glass(&self, cx: &Read<'_>) -> Glass {
        let i = cx.interaction;
        if !cx.over_glass() || !i.enabled || !(i.hover || i.pressed) {
            return Glass::default();
        }
        let t = &cx.look.tokens.disclosure;
        let ink = cx.look.tokens.look.primary;
        super::menu_row::filled(1, ink.with_alpha(wash_share(t, i) as f32))
    }
    fn corner(&self) -> Corner {
        Corner::Token(crate::Radius::Sm)
    }
    fn paint(&self, cx: &mut Paint<'_>, phase: PaintPhase) {
        if phase != PaintPhase::Under {
            return;
        }
        let t = &cx.look.tokens.disclosure;
        let r = cx.rect;
        let ink = if cx.interaction.enabled {
            cx.look.tokens.look.primary
        } else {
            cx.look.tokens.look.disabled
        };
        cx.canvas.clip(rect(&cx.visible));
        if !cx.read.over_glass()
            && cx.interaction.enabled
            && (cx.interaction.hover || cx.interaction.pressed)
        {
            cx.canvas.rounded_rect(
                rect(&r),
                cx.look.tokens.radii.px(crate::Radius::Sm),
                cx.ink(ink.with_alpha(wash_share(t, cx.interaction) as f32)),
            );
        }
        let Some(slot) = cx.read.part("chevron") else {
            return;
        };
        // Dimmer than the title, as the arrow of a row that opens something.
        let arrow = if cx.interaction.enabled {
            cx.look.tokens.look.dim
        } else {
            ink
        };
        let side = t.icon_size.min(slot.rect[2]).min(slot.rect[3]);
        let center = (
            slot.rect[0] + slot.rect[2] / 2.,
            slot.rect[1] + slot.rect[3] / 2.,
        );
        let angle = cx
            .progress
            .unwrap_or(f64::from(self.expanded))
            .clamp(0., 1.)
            * std::f64::consts::FRAC_PI_2;
        let (sin, cos) = angle.sin_cos();
        let points = t.points.map(|(x, y)| {
            let x = (x / t.view_box - 0.5) * side;
            let y = (y / t.view_box - 0.5) * side;
            (center.0 + x * cos - y * sin, center.1 + x * sin + y * cos)
        });
        cx.canvas
            .polyline(&points, t.stroke * side / t.view_box, cx.ink(arrow));
        cx.canvas.pop_clip();
    }
}
