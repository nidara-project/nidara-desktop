// SPDX-License-Identifier: LGPL-3.0-or-later
//! Opt-in layout diagnostics. Never serialize a Placed node or its payload.
use super::ViewState;
use crate::What;
use serde_json::{Value, json};

impl ViewState {
    pub(crate) fn inspection_geometry(&self) -> Vec<Value> {
        self.placed()
            .iter()
            .enumerate()
            .map(|(i, p)| {
                let kind = match &p.what {
                    What::Stack => "stack",
                    What::ListBox(_) => "list",
                    What::Region(..) => "region",
                    What::Pane(_) => "pane",
                    What::Frame(_) => "frame",
                    What::Group => "group",
                    What::Text { .. } => "text",
                    What::Icon(_) => "icon",
                    What::Spacer => "spacer",
                    What::Control(_) => "control",
                    What::Reveal { .. } => "reveal",
                    What::Drawing(_) => "drawing",
                    What::Scroll { .. } => "scroll",
                };
                let shown = self.shown(i) && p.alpha > 0.;
                let visible = if shown { p.visible() } else { None };
                let mut item = json!({
                    "key": p.key.0, "kind": kind, "box": p.rect, "parent": p.parent,
                    "clip": p.clip, "visible": visible, "presentation": p.presentation,
                    "scroll": p.scroll
                });
                if let What::Scroll { content, .. } = &p.what {
                    item["content_height"] = json!(content);
                }
                if let What::Control(control) = &p.what {
                    let state = self.interaction(i);
                    item["role"] = json!(control.role);
                    item["sample"] = json!(control.shown);
                    item["focused"] = json!(self.focus() == Some(&p.key));
                    item["ring_requested"] = json!(shown && state.enabled && state.focus_ring);
                    item["enabled"] = json!(state.enabled);
                    if shown
                        && state.enabled
                        && state.focus_ring
                        && let Some(part) = p.part()
                        && let Some(outline) = part.component().focus_outline(&self.context(i))
                    {
                        let style = &self.tokens.as_ref().expect("laid view").focus;
                        let outer = style.outside(outline.bounds);
                        item["ring"] = json!(outer);
                        let mut visible = Some(outer);
                        for clip in [outline.clip, p.focus_clip].into_iter().flatten() {
                            visible = visible.and_then(|r| crate::layout::intersect(r, clip));
                        }
                        item["ring_visible"] = json!(visible);
                    }
                }
                item
            })
            .collect()
    }
}
