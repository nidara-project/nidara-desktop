// SPDX-License-Identifier: LGPL-3.0-or-later
//! A person (`nk::Avatar`): their picture cut to a circle or, without one, the initials of
//! their name on a disc of the name's own colour, so the same person looks the same
//! everywhere. With no name yet, the default avatar glyph on a neutral disc. Drawn, never a
//! control.
use super::*;
use nk_render::rgba;
use unicode_segmentation::UnicodeSegmentation;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Avatar {
    pub name: String,
    pub size: f64,
    /// The identifier of the raster the surface was supplied for them.
    pub picture: Option<String>,
    /// A dot on its lower right.
    pub mark: bool,
}

/// The first letter of the first word, and of the last when there is more than one.
pub(crate) fn initials(name: &str) -> String {
    let mut words = name.split_whitespace();
    let first = words.next();
    first
        .into_iter()
        .chain(words.next_back())
        .filter_map(|w| w.graphemes(true).next())
        .map(str::to_uppercase)
        .collect()
}

/// Which of the palette's `n` accents a name has: FNV-1a, the same in every program and run.
fn choice(name: &str, n: usize) -> usize {
    let name = name.split_whitespace().collect::<Vec<_>>().join(" ");
    let hash = name.to_lowercase().bytes().fold(0x811c_9dc5_u32, |h, b| {
        (h ^ u32::from(b)).wrapping_mul(0x0100_0193)
    });
    hash as usize % n.max(1)
}

impl Avatar {
    /// The mark: a dot in the ink on the circle's lower right, at 45 degrees, in a ring of the
    /// surface's well so it reads on any photograph.
    fn paint_mark(&self, cx: &mut Paint<'_>) {
        let (r, side) = (cx.rect, self.size);
        let radius = (side * 0.11).max(3.);
        let gap = (side * 0.035).max(1.5);
        let d = std::f64::consts::FRAC_1_SQRT_2 * side / 2.;
        let centre = (r[0] + r[2] / 2. + d, r[1] + r[3] / 2. + d);
        let look = &cx.look.tokens.look;
        let (ink, well) = (
            cx.ink(look.ink(nk_view::Ink::Primary)),
            cx.ink(look.surface),
        );
        cx.canvas.dot(centre, 2. * (radius + gap), well);
        cx.canvas.dot(centre, 2. * radius, ink);
    }
}

impl Component for Avatar {
    fn picture(&self) -> Option<&str> {
        self.picture.as_deref()
    }
    fn body(&self, cx: &Build<'_>) -> Node {
        let text = initials(&self.name);
        let ratio = &cx.look.tokens.notice();
        if self.picture.is_some() {
            return Node::row(cx.key("disc"), vec![])
                .width(self.size)
                .height(self.size)
                .presentational();
        }
        let inner = if text.is_empty() {
            Node::icon(
                cx.key("glyph"),
                "nd-avatar-default",
                (self.size * ratio.avatar_glyph).round(),
            )
            .ink(nk_view::Ink::Secondary)
        } else {
            let mut style = cx
                .look
                .types
                .style(nk_view::Type::Body, nk_view::Weight::Semibold);
            style.size = (self.size * ratio.avatar_text).round() as f32;
            Node::text(cx.key("text"), text, style).ink(nk_view::Ink::OnColor)
        };
        Node::row(cx.key("disc"), vec![inner.presentational()])
            .align(nk_view::Align::Center)
            .justify(nk_view::Justify::Center)
            .width(self.size)
            .height(self.size)
            .presentational()
    }
    fn paint(&self, cx: &mut Paint<'_>, phase: PaintPhase) {
        if phase != PaintPhase::Under {
            if self.mark {
                self.paint_mark(cx);
            }
            return;
        }
        if let Some(art) = cx.picture.clone() {
            // It fills its circle, never letterboxed, cut by what holds it.
            let r = cx.rect;
            cx.canvas.push_opacity(cx.alpha);
            cx.canvas.clip_rounded_rect(rect(&r), r[2].min(r[3]) / 2.);
            cx.canvas.image(&art, rect(&r), nk_render::ImageFit::Cover);
            cx.canvas.pop_clip();
            cx.canvas.pop_opacity();
            return;
        }
        let fill = if self.name.trim().is_empty() {
            cx.look.tokens.status.level_track
        } else {
            let palette = nk_platform::colors::Palette::get();
            let accent = palette.accents[choice(&self.name, palette.accents.len())].rgb;
            let [r, g, b] = nk_platform::colors::under_white(accent);
            rgba(r, g, b, 255)
        };
        let fill = cx.ink(fill);
        let r = cx.rect;
        let visible = cx.visible;
        cx.canvas.clip(rect(&visible));
        cx.canvas
            .dot((r[0] + r[2] / 2., r[1] + r[3] / 2.), self.size, fill);
        cx.canvas.pop_clip();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_gives_its_initials_and_keeps_its_colour() {
        for (name, text) in [
            ("Ada Lovelace", "AL"),
            ("  Ángela de León ", "ÁL"),
            ("ada", "A"),
            ("山田 太郎", "山太"),
            ("e\u{301}lise", "E\u{301}"),
            ("  ", ""),
        ] {
            assert_eq!(initials(name), text);
        }
        assert_eq!(choice(" Ada  Lovelace", 9), choice("ada lovelace", 9));
        let used: std::collections::BTreeSet<_> =
            ["Ada", "Grace", "Alan", "Edsger", "Barbara", "Donald", "Tim"]
                .map(|n| choice(n, 9))
                .into();
        assert!(used.len() > 3, "{used:?}");
    }

    #[test]
    fn a_picture_replaces_the_initials_and_leaves_the_size() {
        use nk_view::testing::laid;
        for (picture, letters) in [(None, 1), (Some("ada"), 0)] {
            let view: Node = crate::Avatar::new("ada", "Ada Lovelace", 48.)
                .picture(picture)
                .into();
            let s = laid(&view, (48., 48.), 1.);
            assert_eq!(nk_view::testing::rect(&s, "ada")[2..], [48., 48.]);
            let texts = s.placed().iter().filter(|p| p.key.0 == "ada/text").count();
            assert_eq!(texts, letters);
        }
    }
}
