// SPDX-License-Identifier: LGPL-3.0-or-later
use super::*;
/// A tile slider keeps its content in the same ink as its fill.
const FILL_INK: crate::Ink = crate::Ink::Primary;
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SliderControl {
    pub range: crate::view::Slider,
    pub surface: Surface,
    /// What a tile slider holds, over its fill.
    #[serde(default)]
    pub content: Option<Box<Node>>,
}
#[derive(Default)]
struct State {
    held: Option<f64>,
    set: Option<f64>,
    slid: Option<Value>,
}
impl SliderControl {
    fn current(&self, state: Option<&dyn Any>) -> f64 {
        let s = state.and_then(|s| s.downcast_ref::<State>());
        s.and_then(|s| s.held.or(s.set))
            .unwrap_or_else(|| self.range.shown(self.range.value))
    }
    fn top(&self, cx: &Read<'_>) -> Option<f64> {
        if !self.range.fill {
            return None;
        }
        let s = &self.range;
        let f =
            ((self.current(cx.state) - s.min) / (s.max - s.min).max(f64::EPSILON)).clamp(0., 1.);
        Some(cx.rect[1] + cx.rect[3] * (1. - f))
    }
    fn thumb(&self, cx: &Read<'_>) -> Option<Rect> {
        if self.range.fill {
            return None;
        }
        let s = &self.range;
        let radius = cx.look.tokens.slider.thumb_radius;
        let r = cx.rect;
        let f =
            ((self.current(cx.state) - s.min) / (s.max - s.min).max(f64::EPSILON)).clamp(0., 1.);
        let x = r[0] + radius + f * (r[2] - 2. * radius).max(0.);
        let y = r[1] + r[3] / 2.;
        Some([x - radius, y - radius, 2. * radius, 2. * radius])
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
    }
}
impl Component for SliderControl {
    fn focus_outline(&self, cx: &Read<'_>) -> Option<FocusOutline> {
        // Ancestors clip the outline after painting, without rounding a cut edge.
        let bounds = self.thumb(cx).unwrap_or(cx.rect);
        Some(FocusOutline::rounded(
            bounds,
            self.surface
                .corner
                .of(bounds[2], bounds[3], &cx.look.tokens.radii),
        ))
    }
    fn body(&self, cx: &Build<'_>) -> Node {
        match &self.content {
            Some(content) => (**content).clone(),
            None => Node::spacer(cx.key("track")),
        }
    }
    fn frame(&self, look: ComponentContext<'_>) -> FrameSpec {
        FrameSpec {
            least: (0., 2. * look.tokens.slider.thumb_radius),
        }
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
        self.range.live
    }
    fn take_changed(&self, state: Option<&mut dyn Any>) -> Option<Value> {
        state?.downcast_mut::<State>()?.slid.take()
    }
    fn value(&self, state: Option<&dyn Any>) -> Option<Value> {
        Some(Value::Number(self.current(state)))
    }
    fn configure(&self, p: Configure) -> Option<Part> {
        let mut next = self.clone();
        next.surface.update(p);
        Some(Part::Slider(next))
    }
    fn selected(&self) -> bool {
        self.surface.marked
    }
    fn corner(&self) -> Corner {
        self.surface.corner
    }
    fn glass(&self, cx: &Read<'_>) -> Glass {
        self.surface.glass(cx)
    }
    fn silhouette(&self, cx: &Read<'_>) -> Rect {
        self.thumb(cx)
            .and_then(|r| crate::layout::intersect(r, cx.visible))
            .unwrap_or(cx.visible)
    }
    fn content_ink(&self, cx: &Read<'_>, at: Rect, ink: Color) -> Color {
        if self.surface.on || (self.surface.marked && self.surface.accent) {
            return self.surface.content_ink(cx, at, ink);
        }
        if self.top(cx).is_some_and(|top| at[1] + at[3] / 2. >= top) {
            Color::new([0., 0., 0., 0.85])
        } else {
            ink
        }
    }
    fn drag_behavior(&self, cx: &Input<'_>) -> Option<Drag> {
        let read = cx.context?;
        let [x, y, width, height] = read.rect;
        if self.range.fill {
            let span = height.max(1.);
            return Some(Drag::track(
                &self.range,
                crate::Axis::Vertical,
                y + span,
                -span,
            ));
        }
        let thumb = read.look.tokens.slider.thumb_radius;
        let span = (width - 2. * thumb).max(1.);
        Some(Drag::track(
            &self.range,
            crate::Axis::Horizontal,
            x + thumb,
            span,
        ))
    }
    fn drag_value(&self, cx: &mut Input<'_>, value: DragValue) {
        match value {
            DragValue::Started(value) => self.change(cx, value, true, false),
            DragValue::Changed(value) => self.change(cx, value, true, true),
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
        let page_steps = cx.context?.look.tokens.slider.page_steps;
        Some(Step::range(
            &self.range,
            self.current(cx.state.as_deref()),
            page_steps,
        ))
    }
    fn step_value(&self, cx: &mut Input<'_>, value: f64) {
        self.change(cx, value, false, false);
    }
    fn request(&self, cx: &mut Input<'_>, request: Request) {
        if let Request::Set(value) = request
            && let Some(value) = value.number()
        {
            self.change(
                cx,
                self.range
                    .shown(value)
                    .clamp(self.range.min, self.range.max),
                false,
                false,
            );
            cx.effects.handled = true;
        }
    }
    fn semantics(&self, cx: &Read<'_>, n: &mut nk_a11y::Node, _: &mut Vec<SemanticChild>) {
        let s = &self.range;
        let current = self.current(cx.state);
        n.value = Some(nk_a11y::ValueInfo {
            min: s.min,
            max: s.max,
            current,
            step: s.step,
            text: s.range().text(current as f32),
        });
        n.actions = vec![nk_a11y::Action::Focus, nk_a11y::Action::SetValue];
    }
    fn paint(&self, cx: &mut Paint<'_>, phase: PaintPhase) {
        if phase != PaintPhase::Under {
            return;
        }
        self.surface.under(cx);
        let r = cx.rect;
        let visible = cx.visible;
        let tokens = cx.look.tokens;
        let disabled = !cx.interaction.enabled;
        let alpha = if disabled {
            cx.alpha * tokens.slider.disabled_opacity
        } else {
            cx.alpha
        };
        let ink = |c: Color| c.with_alpha(c.components[3] * alpha as f32);
        if let Some(top) = self.top(&cx.read) {
            let primary = tokens.look.ink(FILL_INK);
            let fill =
                primary.with_alpha(primary.components[3] * tokens.slider.fill_opacity as f32);
            cx.canvas.clip(rect(&visible));
            cx.canvas
                .clip_rounded_rect(rect(&r), self.corner().of(r[2], r[3], &tokens.radii));
            cx.canvas
                .rect(rect(&[r[0], top, r[2], r[1] + r[3] - top]), ink(fill));
            cx.canvas.pop_clip();
            cx.canvas.pop_clip();
        }
        if self.range.hue
            && let Some(thumb) = self.thumb(&cx.read)
        {
            // Every hue along the track, as tall as the thumb's ring is wide, and the thumb the
            // hue it holds: the colour editor's (`nk::ColorEditor`).
            let height = thumb[3];
            let track = [r[0], r[1] + (r[3] - height) / 2., r[2], height];
            cx.canvas.clip(rect(&visible));
            cx.canvas.clip_rounded_rect(rect(&track), height / 2.);
            if let Some(hues) = super::color_plane::hue_raster() {
                if alpha < 1. {
                    cx.canvas.push_opacity(alpha);
                }
                cx.canvas
                    .image(&hues, rect(&track), nk_render::ImageFit::Stretch);
                if alpha < 1. {
                    cx.canvas.pop_opacity();
                }
            }
            cx.canvas.pop_clip();
            let hue = super::Hsv::new(self.current(cx.state) as f32, 1., 1.);
            let centre = (thumb[0] + thumb[2] / 2., thumb[1] + thumb[3] / 2.);
            let ancestors = std::mem::replace(&mut cx.alpha, 1.);
            if alpha < 1. {
                cx.canvas.push_opacity(alpha);
            }
            super::color_plane::paint_thumb(cx, centre, thumb[2], hue.color());
            if alpha < 1. {
                cx.canvas.pop_opacity();
            }
            cx.alpha = ancestors;
            cx.canvas.pop_clip();
            return;
        }
        if let Some(thumb) = self.thumb(&cx.read) {
            let s = &tokens.slider;
            let y = r[1] + (r[3] - s.track) / 2.;
            let track = [r[0], y, r[2], s.track];
            let centre = thumb[0] + thumb[2] / 2.;
            let ink_of = |a: f64| {
                let c = tokens.look.ink(FILL_INK);
                c.with_alpha(c.components[3] * a as f32)
            };
            cx.canvas.clip(rect(&visible));
            // Faded whole: the track never shows through the thumb.
            if alpha < 1. {
                cx.canvas.push_opacity(alpha);
            }
            cx.canvas
                .rounded_rect(rect(&track), s.track / 2., ink_of(0.18));
            cx.canvas.rounded_rect(
                rect(&[r[0], y, centre - r[0], s.track]),
                s.track / 2.,
                ink_of(s.fill_opacity),
            );
            let inner = [thumb[0] + 1., thumb[1] + 1., thumb[2] - 2., thumb[3] - 2.];
            cx.canvas
                .rounded_rect(rect(&inner), inner[2] / 2., ink_of(1.));
            if alpha < 1. {
                cx.canvas.pop_opacity();
            }
            cx.canvas.pop_clip();
        }
    }
}
