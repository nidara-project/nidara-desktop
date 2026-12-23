// SPDX-License-Identifier: LGPL-3.0-or-later
use super::*;
use crate::{Align, Ink};
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SliderRow {
    pub owner: Key,
    pub end: crate::view::SliderEnd,
}
impl Component for SliderRow {
    fn contains_controls(&self) -> bool {
        true
    }
    fn body(&self, cx: &Build<'_>) -> Node {
        let end = self.end.clone();
        let key = self.owner.clone();
        let style = &cx.look.tokens.slider;
        let k = |part: &str| format!("{}/{part}", key.0);
        let range = end.slider.range();
        let shown = range.text(end.slider.shown(end.slider.value) as f32);
        let room = vec![
            range.text(end.slider.min as f32),
            range.text(end.slider.max as f32),
        ];
        let ink = if end.disabled {
            Ink::Disabled
        } else {
            Ink::Primary
        };
        let glyph = |part: &str, name: &str| {
            Node::icon(k(part), name, style.icon_size)
                .ink(ink)
                .alpha(style.icon_opacity)
        };
        // The gaps are margins, never spacers: a spacer would take the room of a slider that
        // grows (`full_width`).
        let (before, after) = match end.icons {
            Some(_) => (style.icon_gap, style.icon_gap),
            None => (0., 0.),
        };
        let slider = Node::slider(key.clone(), end.name, end.action, end.slider);
        let slider = if end.full_width {
            slider.grow()
        } else {
            slider.width(style.width)
        };
        let mut parts = vec![
            slider
                .margin_resolved(0., after, 0., before)
                .enabled(!end.disabled),
        ];
        if let Some([lesser, greater]) = &end.icons {
            parts.insert(0, glyph("lesser", lesser));
            parts.push(glyph("greater", greater));
        }
        parts.push(
            Node::text(k("value"), shown, crate::TypeStyle::BODY)
                .ink(ink)
                .room(room)
                .margin_resolved(0., 0., 0., style.value_gap),
        );
        Node::row(cx.key("body"), parts).align(Align::Center)
    }
}
