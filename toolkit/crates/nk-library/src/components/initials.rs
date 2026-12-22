// SPDX-License-Identifier: LGPL-3.0-or-later
//! A person with no picture (`nk::InitialsAvatar`): the initials of their name on a disc of
//! the name's own colour, so the same person looks the same everywhere. With no name yet, the
//! default avatar glyph on a neutral disc. Drawn, never a control.
use super::*;
use nk_render::rgba;
use unicode_segmentation::UnicodeSegmentation;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Initials {
    pub name: String,
    pub size: f64,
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

impl Component for Initials {
    fn body(&self, cx: &Build<'_>) -> Node {
        let text = initials(&self.name);
        let ratio = &cx.look.tokens.notice();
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
}
