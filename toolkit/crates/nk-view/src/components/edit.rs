// SPDX-License-Identifier: LGPL-3.0-or-later
use nk_text::Movement;
use nk_wayland::Key;

/// Keyboard and input-method policy for an editable component.
#[derive(Clone, Copy)]
pub enum Edit {
    Text,
    Password,
    Digits,
}

/// Input to the component's retained editor.
pub enum EditCommand<'a> {
    SelectAll,
    Move { movement: Movement, extend: bool },
    Delete { backward: bool, word: bool },
    Copy,
    Cut,
    Paste,
    Undo,
    Redo,
    Submit,
    Cancel,
    Insert(&'a str),
    Digit(u8),
    Refresh,
}

impl Edit {
    pub(super) fn command(self, key: &Key) -> Option<EditCommand<'_>> {
        use EditCommand::*;
        use Movement::*;

        if matches!(self, Self::Digits) {
            if key.ctrl || key.alt {
                return None;
            }
            let mut chars = key.text.chars();
            return match (chars.next(), chars.next()) {
                (Some(digit), None) => digit.to_digit(10).map(|digit| Digit(digit as u8)),
                _ => None,
            };
        }
        let plain = matches!(self, Self::Text);
        let move_caret = |movement| Move {
            movement,
            extend: key.shift,
        };
        match (key.sym, key.ctrl) {
            (0xff09 | 0xfe20, _) => None,
            (0x61 | 0x41, true) => Some(SelectAll),
            (0x63 | 0x43, true) => Some(Copy),
            (0x78 | 0x58, true) => Some(Cut),
            (0x76 | 0x56, true) => Some(Paste),
            (0xff0d | 0xff8d, _) => plain.then_some(Submit),
            (0xff1b, false) => plain.then_some(Cancel),
            (0x7a | 0x5a, true) if plain => Some(if key.shift { Redo } else { Undo }),
            (0x79 | 0x59, true) if plain => Some(Redo),
            (_, true) if !plain => None,
            (0xff51, true) => Some(move_caret(WordLeft)),
            (0xff53, true) => Some(move_caret(WordRight)),
            (0xff51, false) => Some(move_caret(Left)),
            (0xff53, false) => Some(move_caret(Right)),
            (0xff50, _) => Some(move_caret(LineStart)),
            (0xff57, _) => Some(move_caret(LineEnd)),
            (0xff08 | 0xffff, word) => Some(Delete {
                backward: key.sym == 0xff08,
                word,
            }),
            (_, false) if (!plain || !key.alt) && !key.text.is_empty() => Some(Insert(&key.text)),
            // Preserve the password field's handling of other unmodified keys.
            (_, false) if !plain => Some(Refresh),
            _ => None,
        }
    }
}
