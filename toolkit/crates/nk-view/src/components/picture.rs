// SPDX-License-Identifier: LGPL-3.0-or-later
//! A picture shown at a size (`nk::Picture`, `Gtk.Picture`): the raster its surface holds under
//! `picture`, cut to the frame's corner and filling it (cover), in the kit's border; the frame's
//! background while it is not there yet. A reader hears an image, by its description.
use super::*;
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Picture {
    /// The raster's identifier (`Window::set_pictures`).
    pub picture: String,
    pub description: String,
    pub size: (f64, f64),
    /// Cut to this corner with no border, instead of the tokens' frame: a cover.
    #[serde(default)]
    pub corner: Option<Corner>,
    /// The glyph shown in its middle, and its size, while the raster is not there. The view
    /// leaves it out once it is.
    #[serde(default)]
    pub icon: Option<(String, f64)>,
}
impl Component for Picture {
    fn body(&self, cx: &Build<'_>) -> Node {
        let art = match &self.icon {
            Some((name, size)) => Node::row(
                cx.key("art"),
                vec![Node::icon(cx.key("glyph"), name.clone(), *size).ink(crate::Ink::Dim)],
            )
            .align(crate::Align::Center)
            .justify(crate::Justify::Center),
            None => Node::spacer(cx.key("art")),
        };
        art.width(self.size.0).height(self.size.1)
    }
    fn picture(&self) -> Option<&str> {
        Some(&self.picture)
    }
    fn image(&self) -> Option<&str> {
        (!self.description.is_empty()).then_some(&*self.description)
    }
    fn paint(&self, cx: &mut Paint<'_>, phase: PaintPhase) {
        if phase != PaintPhase::Under {
            return;
        }
        let s = &cx.look.tokens.picture;
        let (background, border) = (cx.ink(s.background), cx.ink(s.border_color));
        let r = cx.rect;
        if let Some(corner) = self.corner {
            let radius = corner.of(r[2], r[3], &cx.look.tokens.radii);
            cx.canvas.clip(rect(&cx.visible));
            if cx.picture.is_none() {
                cx.canvas.rounded_rect(rect(&r), radius, background);
            }
            framed(cx, r, radius, 0.);
            cx.canvas.pop_clip();
            return;
        }
        let radius = s.radius.min(r[2].min(r[3]) / 2.);
        cx.canvas.clip(rect(&cx.visible));
        cx.canvas.rounded_rect(rect(&r), radius, background);
        framed(cx, r, radius, s.border);
        cx.canvas.rounded_ring(rect(&r), radius, s.border, border);
        cx.canvas.pop_clip();
    }
}
/// The picture inside `r`'s `border`, cut to the corner inside it; nothing while the surface
/// does not hold it.
pub(super) fn framed(cx: &mut Paint<'_>, r: Rect, radius: f64, border: f64) {
    let Some(art) = cx.picture.clone() else {
        return;
    };
    let inner = [
        r[0] + border,
        r[1] + border,
        (r[2] - 2. * border).max(0.),
        (r[3] - 2. * border).max(0.),
    ];
    cx.canvas
        .clip_rounded_rect(rect(&inner), (radius - border).max(0.));
    if cx.alpha < 1. {
        cx.canvas.push_opacity(cx.alpha);
    }
    cx.canvas
        .image(&art, rect(&inner), nk_render::ImageFit::Cover);
    if cx.alpha < 1. {
        cx.canvas.pop_opacity();
    }
    cx.canvas.pop_clip();
}
