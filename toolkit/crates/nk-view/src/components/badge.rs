// SPDX-License-Identifier: LGPL-3.0-or-later
//! The status badge (`nk::Badge`): a fact about what it sits beside, in a pill — "Sandboxed",
//! "Custom icon". Drawn, never a control: no pointer, no Tab stop, no hover, so it is a
//! `Drawing`. Its text is a label of its own to a reader where it stands, and the row's
//! when it lies in an activatable row, which is the control there.
use super::*;
use crate::Ink;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Badge {
    pub text: String,
    pub style: nk_text::TextStyle,
    /// A glyph before the text, by its `nd-` name, when the fact has a symbol of its own.
    pub icon: Option<String>,
}

impl Component for Badge {
    fn body(&self, cx: &Build<'_>) -> Node {
        let t = &cx.look.tokens.badge;
        let mut nodes = Vec::with_capacity(3);
        if let Some(icon) = &self.icon {
            nodes.push(Node::icon(cx.key("icon"), icon.clone(), t.icon_size).ink(Ink::Dim));
            nodes.push(Node::row(cx.key("gap"), vec![]).width(t.gap));
        }
        nodes.push(Node::text(cx.key("text"), self.text.clone(), self.style.clone()).ink(Ink::Dim));
        Node::row(cx.key("content"), nodes).align(crate::Align::Center)
    }
    fn frame(&self, look: ComponentLook<'_>) -> FrameSpec {
        let t = &look.tokens.badge;
        FrameSpec {
            inset: (t.padding_x + t.border, t.padding_y + t.border),
            least: (0., 0.),
            body: BodyPlacement::NaturalCentered,
        }
    }
    fn paint(&self, cx: &mut Paint<'_>, phase: PaintPhase) {
        if phase != PaintPhase::Under {
            return;
        }
        let t = cx.look.tokens.badge;
        let r = cx.rect;
        // At its own size, centred in what a stretching stack gave it, as its content is.
        let (w, h) = cx.read.part("content").map_or((r[2], r[3]), |c| {
            (
                (c.rect[2] + 2. * (t.padding_x + t.border)).min(r[2]),
                (c.rect[3] + 2. * (t.padding_y + t.border)).min(r[3]),
            )
        });
        let r = [r[0] + (r[2] - w) / 2., r[1] + (r[3] - h) / 2., w, h];
        let radius = h / 2.;
        let (fill, edge) = (cx.ink(t.background), cx.ink(t.border_color));
        let visible = cx.visible;
        cx.canvas.clip(rect(&visible));
        cx.canvas.rounded_rect(rect(&r), radius, fill);
        if t.border > 0. {
            cx.canvas.rounded_ring(rect(&r), radius, t.border, edge);
        }
        cx.canvas.pop_clip();
    }
}
