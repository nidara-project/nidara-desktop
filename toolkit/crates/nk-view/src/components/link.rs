// SPDX-License-Identifier: LGPL-3.0-or-later
//! The link (`nk::Link`, `Gtk.LinkButton`, SwiftUI's `Link`): text that goes to an address.
//! Activated (a press, Enter, Space or a reader), it asks its host to open the address in the
//! app the person chose for it, through the desktop's portal; an app that handles the address
//! itself gives it an action instead, which is reported with the address. Its text is
//! underlined; its hover and pressed tones are the button's (`button.json` `link`). A reader
//! hears a link.
use super::*;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Link {
    pub label: String,
    pub style: nk_text::TextStyle,
    pub uri: String,
    /// The app takes it: activating reports the control's action with the address, and the
    /// host opens nothing.
    pub reports: bool,
}

impl Component for Link {
    /// Its tones and its focus ring share one corner.
    fn corner(&self) -> Corner {
        Corner::Token(crate::tokens::Radius::Sm)
    }
    fn press_behavior(&self) -> Option<Press> {
        Some(Press)
    }
    fn activate(&self, cx: &mut Input<'_>) {
        if self.reports {
            cx.effects.activate = true;
        } else {
            cx.effects.host.push(HostRequest::OpenUri {
                uri: self.uri.clone(),
            });
        }
    }
    /// Disabled, its text fades as a disabled button's does.
    fn ink(&self, look: ComponentContext<'_>, interaction: Interaction, _: bool) -> Option<Color> {
        let text = look.tokens.look.primary;
        (!interaction.enabled).then(|| {
            text.with_alpha(text.components[3] * look.tokens.button.disabled_opacity as f32)
        })
    }
    fn value(&self, _state: Option<&dyn Any>) -> Option<Value> {
        Some(Value::Text(self.uri.clone()))
    }
    fn semantics(&self, _cx: &Read<'_>, n: &mut nk_a11y::Node, _: &mut Vec<SemanticChild>) {
        n.attributes.insert("uri".into(), self.uri.clone());
    }
    fn body(&self, cx: &Build<'_>) -> Node {
        let b = &cx.look.tokens.button;
        Node::text(cx.key("label"), self.label.clone(), self.style.clone())
            .lines(1)
            .across(crate::Align::Center)
            .down(crate::Align::Center)
            .margin_px(b.link_padding.0, b.link_padding.1)
    }
    fn glass(&self, cx: &Read<'_>) -> Glass {
        let i = cx.interaction;
        if !cx.over_glass() || !i.enabled || !(i.hover || i.pressed) {
            return Glass::default();
        }
        let b = &cx.look.tokens.button;
        super::menu_row::filled(1, if i.pressed { b.pressed } else { b.hover })
    }
    fn paint(&self, cx: &mut Paint<'_>, phase: PaintPhase) {
        if phase != PaintPhase::Under {
            return;
        }
        let b = cx.look.tokens.button;
        let radius = cx.corner.of(cx.rect[2], cx.rect[3], &cx.look.tokens.radii);
        let interaction = cx.interaction;
        let alpha = cx.alpha as f32;
        let ink = |c: nk_render::Color| c.with_alpha(c.components[3] * alpha);
        let visible = cx.visible;
        let r = cx.rect;
        let label = cx.read.part("label").map(|p| (p.key.clone(), p.rect));
        let baseline = label
            .as_ref()
            .and_then(|(key, _)| cx.read.text.baseline(key));
        let text = cx.look.tokens.look.primary;
        cx.canvas.clip(rect(&visible));
        if !cx.read.over_glass()
            && interaction.enabled
            && (interaction.pressed || interaction.hover)
        {
            let tone = if interaction.pressed {
                b.pressed
            } else {
                b.hover
            };
            cx.canvas.rounded_rect(rect(&r), radius, ink(tone));
        }
        if let (Some((_, t)), Some(baseline)) = (label, baseline) {
            let line = [t[0], t[1] + baseline + b.link_gap, t[2], b.link_underline];
            let colour = if interaction.enabled {
                text
            } else {
                text.with_alpha(text.components[3] * b.disabled_opacity as f32)
            };
            cx.canvas.rect(rect(&line), ink(colour));
        }
        cx.canvas.pop_clip();
    }
}
