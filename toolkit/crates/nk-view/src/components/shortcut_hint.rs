// SPDX-License-Identifier: LGPL-3.0-or-later
//! The shortcut hint (`nk::ShortcutHint`, `Gtk.ShortcutLabel`): the keys of a keyboard
//! shortcut, each on a keycap — Ctrl, Shift, N. Drawn, never a control: no pointer, no Tab
//! stop, no hover, so it is a `Drawing`. A reader hears it as one label, "Ctrl+Shift+N", not
//! as three words (VIEW.md §29).
//!
//! It takes GTK's accelerator syntax, which is what an app ported from GTK already has:
//! `<Control><Shift>n`, `<Primary>q`, `F1`, `<Alt>Left`. Shortcuts that do the same are
//! separated by spaces (`<Control>y <Control><Shift>z`: redo, either way) and are shown with
//! a mark between them.
use super::*;
use crate::Ink;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ShortcutHint {
    /// The shortcuts, each its keys' names in the order they are shown.
    pub keys: Vec<Vec<String>>,
    /// What a reader hears: the keys joined by "+", the shortcuts by ", ".
    pub spoken: String,
    pub style: nk_text::TextStyle,
}

impl ShortcutHint {
    pub fn new(accelerator: &str, style: nk_text::TextStyle) -> Self {
        let keys = parse(accelerator);
        let spoken = keys
            .iter()
            .map(|k| k.iter().map(|n| spoken(n)).collect::<Vec<_>>().join("+"))
            .collect::<Vec<_>>()
            .join(", ");
        Self {
            keys,
            spoken,
            style,
        }
    }
}

/// The modifiers in the order they are shown, by the names GTK's syntax knows them by.
const MODIFIERS: [(&[&str], &str); 4] = [
    (&["super", "meta", "mod4"], "Super"),
    (&["control", "ctrl", "primary", "ctl"], "Ctrl"),
    (&["alt", "mod1"], "Alt"),
    (&["shift"], "Shift"),
];

/// The shortcuts in `accelerator`, each its keys' names: modifiers first, in one order
/// whatever order they were written in, then the key. Something that is not GTK's syntax is
/// shown as it is, on one keycap, rather than dropped.
pub(crate) fn parse(accelerator: &str) -> Vec<Vec<String>> {
    accelerator
        .split_whitespace()
        .map(|one| {
            let mut rest = one;
            let mut held = [false; MODIFIERS.len()];
            while let Some(after) = rest.strip_prefix('<') {
                let Some((name, tail)) = after.split_once('>') else {
                    return vec![one.to_owned()];
                };
                let name = name.to_ascii_lowercase();
                match MODIFIERS
                    .iter()
                    .position(|(names, _)| names.contains(&name.as_str()))
                {
                    Some(i) => held[i] = true,
                    None => return vec![one.to_owned()],
                }
                rest = tail;
            }
            let mut keys: Vec<String> = MODIFIERS
                .iter()
                .zip(held)
                .filter(|(_, on)| *on)
                .map(|((_, shown), _)| (*shown).to_owned())
                .collect();
            if !rest.is_empty() {
                keys.push(key_name(rest));
            }
            keys
        })
        .filter(|keys| !keys.is_empty())
        .collect()
}

/// A key's name on its cap, from its X keysym name.
fn key_name(sym: &str) -> String {
    let named = match sym {
        "Return" | "KP_Enter" => "Enter",
        "Escape" => "Esc",
        "BackSpace" => "Backspace",
        "Delete" | "KP_Delete" => "Delete",
        "Insert" => "Insert",
        "Tab" | "ISO_Left_Tab" => "Tab",
        "space" => "Space",
        "Left" | "KP_Left" => "←",
        "Right" | "KP_Right" => "→",
        "Up" | "KP_Up" => "↑",
        "Down" | "KP_Down" => "↓",
        "Page_Up" | "Prior" => "Page Up",
        "Page_Down" | "Next" => "Page Down",
        "Home" => "Home",
        "End" => "End",
        "Print" => "Print",
        "Menu" => "Menu",
        "plus" | "KP_Add" => "+",
        "minus" | "KP_Subtract" => "−",
        "equal" => "=",
        "asterisk" | "KP_Multiply" => "*",
        "slash" | "KP_Divide" => "/",
        "backslash" => "\\",
        "question" => "?",
        "exclam" => "!",
        "comma" => ",",
        "period" => ".",
        "colon" => ":",
        "semicolon" => ";",
        "apostrophe" => "'",
        "grave" => "`",
        "bracketleft" => "[",
        "bracketright" => "]",
        "braceleft" => "{",
        "braceright" => "}",
        "parenleft" => "(",
        "parenright" => ")",
        "less" => "<",
        "greater" => ">",
        "numbersign" => "#",
        "at" => "@",
        _ => "",
    };
    if !named.is_empty() {
        return named.to_owned();
    }
    let mut chars = sym.chars();
    match (chars.next(), chars.next()) {
        // One letter or digit: as printed on the key.
        (Some(c), None) => c.to_uppercase().collect(),
        _ => sym.replace('_', " "),
    }
}

/// A key as a reader says it: the arrows by their names, the rest as on the cap.
fn spoken(name: &str) -> &str {
    match name {
        "←" => "Left",
        "→" => "Right",
        "↑" => "Up",
        "↓" => "Down",
        "−" => "Minus",
        "+" => "Plus",
        n => n,
    }
}

impl Component for ShortcutHint {
    fn body(&self, cx: &Build<'_>) -> Node {
        let t = &cx.look.tokens.shortcut;
        let space = |name: String, w: f64| Node::row(cx.key(&name), vec![]).width(w);
        let mut nodes = vec![];
        for (a, keys) in self.keys.iter().enumerate() {
            if a > 0 {
                nodes.push(space(format!("or{a}/l"), t.alternative_gap));
                nodes.push(
                    Node::text(cx.key(&format!("or{a}")), "/", self.style.clone())
                        .ink(Ink::Dim)
                        .presentational(),
                );
                nodes.push(space(format!("or{a}/r"), t.alternative_gap));
            }
            for (i, key) in keys.iter().enumerate() {
                if i > 0 {
                    nodes.push(space(format!("k{a}.{i}/gap"), t.gap));
                }
                // The cap's own padding, either side of its name; `paint` draws the cap round.
                nodes.push(space(format!("k{a}.{i}/l"), t.padding_x + t.border));
                nodes.push(
                    Node::text(
                        cx.key(&format!("k{a}.{i}")),
                        key.clone(),
                        self.style.clone(),
                    )
                    .ink(Ink::Secondary)
                    .presentational(),
                );
                nodes.push(space(format!("k{a}.{i}/r"), t.padding_x + t.border));
            }
        }
        Node::row(cx.key("content"), nodes).align(crate::Align::Center)
    }
    fn frame(&self, look: ComponentLook<'_>) -> FrameSpec {
        let t = &look.tokens.shortcut;
        FrameSpec {
            inset: (0., t.padding_y + t.border),
            least: (0., 0.),
            body: BodyPlacement::NaturalCentered,
        }
    }
    fn paint(&self, cx: &mut Paint<'_>, phase: PaintPhase) {
        if phase != PaintPhase::Under {
            return;
        }
        let t = cx.look.tokens.shortcut;
        let (fill, edge) = (cx.ink(t.background), cx.ink(t.border_color));
        let visible = cx.visible;
        let pad = (t.padding_x + t.border, t.padding_y + t.border);
        let mut caps = vec![];
        for (a, keys) in self.keys.iter().enumerate() {
            for i in 0..keys.len() {
                if let Some(text) = cx.read.part(&format!("k{a}.{i}")) {
                    let r = text.rect;
                    let h = r[3] + 2. * pad.1;
                    // Never narrower than tall: one letter sits on a square cap.
                    let w = (r[2] + 2. * pad.0).max(h);
                    caps.push([r[0] + r[2] / 2. - w / 2., r[1] - pad.1, w, h]);
                }
            }
        }
        cx.canvas.clip(rect(&visible));
        for r in caps {
            cx.canvas.rounded_rect(rect(&r), t.radius, fill);
            if t.border > 0. {
                cx.canvas.rounded_ring(rect(&r), t.radius, t.border, edge);
            }
        }
        cx.canvas.pop_clip();
    }
    fn label(&self) -> Option<&str> {
        (!self.spoken.is_empty()).then_some(self.spoken.as_str())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gtk_accelerators_read_as_their_keys_modifiers_first_in_one_order() {
        assert_eq!(parse("<Shift><Control>n"), vec![vec!["Ctrl", "Shift", "N"]]);
        assert_eq!(parse("<Primary>q"), vec![vec!["Ctrl", "Q"]]);
        assert_eq!(parse("F1"), vec![vec!["F1"]]);
        assert_eq!(parse("<Alt>Left"), vec![vec!["Alt", "←"]]);
        assert_eq!(parse("<Ctrl>Page_Down"), vec![vec!["Ctrl", "Page Down"]]);
        assert_eq!(
            parse("<Control>plus <Control>equal"),
            vec![vec!["Ctrl", "+"], vec!["Ctrl", "="]]
        );
        // Not GTK's syntax: shown as written, not dropped.
        assert_eq!(parse("<Hyper>x"), vec![vec!["<Hyper>x"]]);
        assert!(parse("  ").is_empty());
    }

    #[test]
    fn a_reader_hears_one_label_with_the_arrows_by_name() {
        let style = nk_text::TextStyle::default();
        assert_eq!(
            ShortcutHint::new("<Shift><Control>n", style.clone()).spoken,
            "Ctrl+Shift+N"
        );
        assert_eq!(
            ShortcutHint::new("<Alt>Left <Alt>Right", style).spoken,
            "Alt+Left, Alt+Right"
        );
    }
}
