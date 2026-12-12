// SPDX-License-Identifier: LGPL-3.0-or-later
use crate::{
    Affinity, Caret, Layout, Point, Rect, Result, TextBackend, TextStyle, grapheme_boundaries,
    validate_offset, validate_range,
};
use std::{collections::VecDeque, ops::Range};
use unicode_segmentation::UnicodeSegmentation;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Movement {
    Left,
    Right,
    WordLeft,
    WordRight,
    Up,
    Down,
    LineStart,
    LineEnd,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Preedit {
    /// Replacement in the committed buffer; caret is a byte offset in text.
    pub range: Range<usize>,
    pub text: String,
    pub caret: Caret,
}
struct State {
    text: String,
    caret: Caret,
    anchor: Caret,
}
/// What undo and redo keep together, in bytes: the text of the edits and their bookkeeping.
/// Past it the oldest edits are forgotten; the latest is always kept, however large, so it
/// can still be undone (E3).
pub const HISTORY_BUDGET: usize = 1 << 20;
/// One edit of the committed text: at byte `at`, `removed` became `inserted` (only what
/// differs, never the whole text), with the caret and anchor before and after it.
struct Change {
    at: usize,
    removed: String,
    inserted: String,
    before: (Caret, Caret),
    after: (Caret, Caret),
    /// Typing that typing right after it joins: a word and the spaces after it are one
    /// step to undo, as GTK and AppKit group what is typed.
    open: bool,
}
impl Change {
    fn cost(&self) -> usize {
        std::mem::size_of::<Self>() + self.removed.capacity() + self.inserted.capacity()
    }
    /// Whether `next` continues this typing: right after it, with the caret not moved,
    /// and not a new word after a space.
    fn joins(&self, next: &Change) -> bool {
        let space = self.inserted.ends_with(char::is_whitespace);
        let word = next.inserted.starts_with(|c: char| !c.is_whitespace());
        self.open
            && next.open
            && self.at + self.inserted.len() == next.at
            && self.after == next.before
            && !(space && word)
    }
}
struct History {
    undo: VecDeque<Change>,
    redo: Vec<Change>,
    /// The cost of every change in both, kept under `budget`.
    bytes: usize,
    budget: usize,
}
impl Default for History {
    fn default() -> Self {
        Self {
            undo: VecDeque::new(),
            redo: Vec::new(),
            bytes: 0,
            budget: HISTORY_BUDGET,
        }
    }
}
impl History {
    fn record(&mut self, change: Change) {
        self.bytes -= self.redo.drain(..).map(|c| c.cost()).sum::<usize>();
        match self.undo.back_mut() {
            Some(last) if last.joins(&change) => {
                self.bytes -= last.cost();
                last.inserted.push_str(&change.inserted);
                last.after = change.after;
                self.bytes += last.cost();
            }
            _ => {
                self.bytes += change.cost();
                self.undo.push_back(change);
            }
        }
        while self.bytes > self.budget && self.undo.len() > 1 {
            self.bytes -= self.undo.pop_front().map_or(0, |c| c.cost());
        }
    }
    /// Typing after an undo or a redo starts a step of its own.
    fn close(&mut self) {
        if let Some(last) = self.undo.back_mut() {
            last.open = false;
        }
    }
}
/// The bytes `a` and `b` share at their start and, after that, at their end: an edit keeps
/// only what lies between (both on character boundaries of both strings).
fn shared(a: &str, b: &str) -> (usize, usize) {
    let head: usize = a
        .chars()
        .zip(b.chars())
        .take_while(|(x, y)| x == y)
        .map(|(x, _)| x.len_utf8())
        .sum();
    let tail: usize = a[head..]
        .chars()
        .rev()
        .zip(b[head..].chars().rev())
        .take_while(|(x, y)| x == y)
        .map(|(x, _)| x.len_utf8())
        .sum();
    (head, tail)
}
/// Backend-independent editing model. Text changes build one new native Layout;
/// reads and drawing share that object. Preedit has its own buffer and byte caret.
pub struct Editor {
    backend: Box<dyn TextBackend>,
    style: TextStyle,
    width: f32,
    state: State,
    layout: Layout,
    history: History,
    preedit: Option<Preedit>,
    preferred_x: Option<f32>,
}
impl Editor {
    pub fn new(
        mut backend: Box<dyn TextBackend>,
        text: &str,
        style: TextStyle,
        max_width: f32,
    ) -> Result<Self> {
        let layout = backend.layout(text, &style, max_width)?;
        let caret = Caret::default();
        Ok(Self {
            backend,
            style,
            width: max_width,
            state: State {
                text: text.into(),
                caret,
                anchor: caret,
            },
            layout,
            history: History::default(),
            preedit: None,
            preferred_x: None,
        })
    }
    pub fn text(&self) -> &str {
        &self.state.text
    }
    pub fn caret(&self) -> Caret {
        self.state.caret
    }
    pub fn anchor(&self) -> Caret {
        self.state.anchor
    }
    pub fn selection(&self) -> Range<usize> {
        self.state.anchor.offset.min(self.state.caret.offset)
            ..self.state.anchor.offset.max(self.state.caret.offset)
    }
    pub fn selected_text(&self) -> &str {
        &self.text()[self.selection()]
    }
    pub fn layout(&self) -> &Layout {
        &self.layout
    }
    pub fn display_text(&self) -> &str {
        self.layout.text()
    }
    pub fn preedit(&self) -> Option<&Preedit> {
        self.preedit.as_ref()
    }
    pub fn display_caret(&self) -> Caret {
        self.preedit.as_ref().map_or(self.caret(), |p| Caret {
            offset: p.range.start + p.caret.offset,
            affinity: p.caret.affinity,
        })
    }
    pub fn caret_rect(&self) -> Result<Rect> {
        let c = self.display_caret();
        self.layout.caret_rect(c.offset, c.affinity)
    }
    pub fn selection_rects(&self) -> Result<Vec<Rect>> {
        if self.preedit.is_some() {
            return Ok(Vec::new());
        }
        self.layout.selection_rects(self.selection())
    }
    pub fn set_caret(&mut self, offset: usize, affinity: Affinity, extend: bool) -> Result<()> {
        valid_grapheme(self.text(), offset)?;
        self.cancel_preedit()?;
        self.state.caret = Caret { offset, affinity };
        if !extend {
            self.state.anchor = self.state.caret;
        }
        self.preferred_x = None;
        Ok(())
    }
    pub fn set_selection(&mut self, anchor: Caret, focus: Caret) -> Result<()> {
        valid_grapheme(self.text(), anchor.offset)?;
        valid_grapheme(self.text(), focus.offset)?;
        self.cancel_preedit()?;
        self.state.anchor = anchor;
        self.state.caret = focus;
        self.preferred_x = None;
        Ok(())
    }
    pub fn select_between(&mut self, anchor: Point, focus: Point) -> Result<()> {
        self.cancel_preedit()?;
        self.set_selection(self.layout.hit_test(anchor)?, self.layout.hit_test(focus)?)
    }
    pub fn select_word_at(&mut self, point: Point) -> Result<()> {
        self.cancel_preedit()?;
        let c = self.layout.hit_test(point)?;
        if let Some((start, word)) = self
            .text()
            .unicode_word_indices()
            .find(|(start, word)| c.offset >= *start && c.offset < *start + word.len())
        {
            self.set_selection(
                Caret {
                    offset: start,
                    affinity: Affinity::Downstream,
                },
                Caret {
                    offset: start + word.len(),
                    affinity: Affinity::Upstream,
                },
            )
        } else {
            self.set_caret(c.offset, c.affinity, false)
        }
    }
    pub fn move_caret(&mut self, movement: Movement, extend: bool) -> Result<()> {
        let current = self.display_caret();
        let next = match movement {
            Movement::Left | Movement::Right | Movement::WordLeft | Movement::WordRight => {
                let right = matches!(movement, Movement::Right | Movement::WordRight);
                let word = matches!(movement, Movement::WordLeft | Movement::WordRight);
                let boundaries = grapheme_boundaries(self.display_text());
                let word_boundaries: Vec<_> = self
                    .display_text()
                    .unicode_word_indices()
                    .flat_map(|(i, word)| [i, i + word.len()])
                    .chain([0, self.display_text().len()])
                    .collect();
                let mut next = current;
                // Movement is supplied by the native engine, never by sorting a
                // home-grown bidi map. Filter only to the editor's grapheme/word policy.
                for _ in 0..self.display_text().len().saturating_mul(2) + 4 {
                    let candidate = self.layout.move_visual(next, right)?;
                    if candidate == next {
                        break;
                    }
                    next = candidate;
                    if boundaries.contains(&next.offset)
                        && (!word || word_boundaries.contains(&next.offset))
                    {
                        break;
                    }
                }
                self.preferred_x = None;
                next
            }
            Movement::Up | Movement::Down => {
                let rect = self.caret_rect()?;
                let x = *self.preferred_x.get_or_insert(rect.x);
                let line = self
                    .layout
                    .lines()
                    .iter()
                    .position(|line| (line.bounds.y - rect.y).abs() < 1.0)
                    .unwrap_or(0);
                let target = if movement == Movement::Up {
                    line.saturating_sub(1)
                } else {
                    (line + 1).min(self.layout.lines().len().saturating_sub(1))
                };
                let y = self
                    .layout
                    .lines()
                    .get(target)
                    .map_or(rect.y, |line| line.bounds.center().y);
                self.layout.hit_test(Point { x, y })?
            }
            Movement::LineStart | Movement::LineEnd => {
                let rect = self.caret_rect()?;
                let line = self
                    .layout
                    .lines()
                    .iter()
                    .find(|line| (line.bounds.y - rect.y).abs() < 1.0);
                self.preferred_x = None;
                Caret {
                    offset: line.map_or(current.offset, |line| {
                        if movement == Movement::LineStart {
                            line.range.start
                        } else {
                            line.range.end
                        }
                    }),
                    affinity: if movement == Movement::LineStart {
                        Affinity::Downstream
                    } else {
                        Affinity::Upstream
                    },
                }
            }
        };
        if let Some(preedit) = &mut self.preedit {
            let offset = next.offset.clamp(
                preedit.range.start,
                preedit.range.start + preedit.text.len(),
            ) - preedit.range.start;
            valid_grapheme(&preedit.text, offset)?;
            preedit.caret = Caret {
                offset,
                affinity: next.affinity,
            };
        } else {
            valid_grapheme(self.text(), next.offset)?;
            self.state.caret = next;
            if !extend {
                self.state.anchor = next;
            }
        }
        Ok(())
    }
    /// Typing: what is typed right after other typing is undone with it, a word and the
    /// spaces after it at a time.
    pub fn insert(&mut self, text: &str) -> Result<()> {
        self.edit(self.selection(), text, true)
    }
    /// A step of its own to undo, never joined to typing.
    pub fn paste(&mut self, text: &str) -> Result<()> {
        self.replace_range(self.selection(), text)
    }
    pub fn cut(&mut self) -> Result<String> {
        let text = self.selected_text().to_string();
        self.replace_range(self.selection(), "")?;
        Ok(text)
    }
    /// A step of its own to undo.
    pub fn replace_range(&mut self, range: Range<usize>, replacement: &str) -> Result<()> {
        self.edit(range, replacement, false)
    }
    /// What undo and redo keep, in bytes (never more than `HISTORY_BUDGET` but for one
    /// larger edit, the latest).
    pub fn history_bytes(&self) -> usize {
        self.history.bytes
    }
    fn edit(&mut self, range: Range<usize>, replacement: &str, typing: bool) -> Result<()> {
        validate_range(self.text(), &range)?;
        let mut text = self.text().to_string();
        text.replace_range(range.clone(), replacement);
        let offset = range.start + replacement.len();
        // A replacement may merge with a following combining mark. Keep the caret
        // at the next grapheme boundary rather than splitting that new grapheme.
        let offset = grapheme_boundaries(&text)
            .into_iter()
            .find(|n| *n >= offset)
            .unwrap_or(text.len());
        let caret = Caret {
            offset,
            affinity: Affinity::Upstream,
        };
        let next = State {
            text,
            caret,
            anchor: caret,
        };
        let layout = self.backend.layout(&next.text, &self.style, self.width)?;
        let removed = &self.state.text[range.clone()];
        let (head, tail) = shared(removed, replacement);
        self.history.record(Change {
            at: range.start + head,
            removed: removed[head..removed.len() - tail].into(),
            inserted: replacement[head..replacement.len() - tail].into(),
            before: (self.state.caret, self.state.anchor),
            after: (caret, caret),
            open: typing
                && range.is_empty()
                && !replacement.is_empty()
                && !replacement.contains('\n'),
        });
        self.state = next;
        self.layout = layout;
        self.preedit = None;
        self.preferred_x = None;
        Ok(())
    }
    pub fn backspace(&mut self) -> Result<()> {
        if let Some(mut p) = self.preedit.clone() {
            let offset = p.caret.offset;
            if offset == 0 {
                return Ok(());
            }
            let previous = previous_grapheme(&p.text, offset);
            p.text.replace_range(previous..offset, "");
            return self.set_preedit(p.range, &p.text, previous);
        }
        let range = self.selection();
        if !range.is_empty() {
            return self.replace_range(range, "");
        }
        let offset = self.caret().offset;
        if offset == 0 {
            return Ok(());
        }
        self.replace_range(previous_grapheme(self.text(), offset)..offset, "")
    }
    pub fn delete(&mut self) -> Result<()> {
        if let Some(mut p) = self.preedit.clone() {
            let offset = p.caret.offset;
            if offset == p.text.len() {
                return Ok(());
            }
            let next = grapheme_boundaries(&p.text)
                .into_iter()
                .find(|n| *n > offset)
                .unwrap_or(p.text.len());
            p.text.replace_range(offset..next, "");
            return self.set_preedit(p.range, &p.text, offset);
        }
        let range = self.selection();
        if !range.is_empty() {
            return self.replace_range(range, "");
        }
        let offset = self.caret().offset;
        if offset == self.text().len() {
            return Ok(());
        }
        let next = grapheme_boundaries(self.text())
            .into_iter()
            .find(|n| *n > offset)
            .unwrap_or(self.text().len());
        self.replace_range(offset..next, "")
    }
    pub fn undo(&mut self) -> Result<bool> {
        self.cancel_preedit()?;
        let Some(change) = self.history.undo.back() else {
            return Ok(false);
        };
        let mut text = self.state.text.clone();
        text.replace_range(
            change.at..change.at + change.inserted.len(),
            &change.removed,
        );
        let layout = self.backend.layout(&text, &self.style, self.width)?;
        let mut change = self.history.undo.pop_back().expect("an edit to undo");
        change.open = false;
        self.history.close();
        self.state = State {
            text,
            caret: change.before.0,
            anchor: change.before.1,
        };
        self.history.redo.push(change);
        self.layout = layout;
        self.preferred_x = None;
        Ok(true)
    }
    pub fn redo(&mut self) -> Result<bool> {
        self.cancel_preedit()?;
        let Some(change) = self.history.redo.last() else {
            return Ok(false);
        };
        let mut text = self.state.text.clone();
        text.replace_range(
            change.at..change.at + change.removed.len(),
            &change.inserted,
        );
        let layout = self.backend.layout(&text, &self.style, self.width)?;
        let change = self.history.redo.pop().expect("an edit to redo");
        self.state = State {
            text,
            caret: change.after.0,
            anchor: change.after.1,
        };
        self.history.undo.push_back(change);
        self.layout = layout;
        self.preferred_x = None;
        Ok(true)
    }
    pub fn set_preedit(&mut self, range: Range<usize>, text: &str, caret: usize) -> Result<()> {
        validate_range(self.text(), &range)?;
        valid_grapheme(text, caret)?;
        let mut display = self.text().to_string();
        display.replace_range(range.clone(), text);
        let layout = self.backend.layout(&display, &self.style, self.width)?;
        self.preedit = Some(Preedit {
            range,
            text: text.into(),
            caret: Caret {
                offset: caret,
                affinity: Affinity::Downstream,
            },
        });
        self.layout = layout;
        self.preferred_x = None;
        Ok(())
    }
    pub fn cancel_preedit(&mut self) -> Result<()> {
        if self.preedit.is_some() {
            let layout = self
                .backend
                .layout(&self.state.text, &self.style, self.width)?;
            self.layout = layout;
            self.preedit = None;
            self.preferred_x = None;
        }
        Ok(())
    }
    pub fn commit_preedit(&mut self) -> Result<()> {
        if let Some(p) = self.preedit.clone() {
            self.replace_range(p.range, &p.text)?;
        }
        Ok(())
    }
    /// Reshape without changing committed text, caret, preedit or undo/redo history.
    /// A shaping error leaves both the old style and old layout intact.
    pub fn set_style(&mut self, style: TextStyle) -> Result<()> {
        let display = self.display_text().to_owned();
        let layout = self.backend.layout(&display, &style, self.width)?;
        self.style = style;
        self.layout = layout;
        self.preferred_x = None;
        Ok(())
    }
    pub fn set_max_width(&mut self, max_width: f32) -> Result<()> {
        self.layout.size(max_width)?;
        self.width = max_width;
        Ok(())
    }
}
fn valid_grapheme(text: &str, offset: usize) -> Result<()> {
    validate_offset(text, offset)?;
    if !grapheme_boundaries(text).contains(&offset) {
        return Err(format!("caret byte offset {offset} splits a grapheme"));
    }
    Ok(())
}
fn previous_grapheme(text: &str, offset: usize) -> usize {
    text[..offset]
        .grapheme_indices(true)
        .next_back()
        .map_or(0, |(index, _)| index)
}

#[cfg(test)]
mod history_tests {
    use super::*;
    use crate::{FontSet, ParleyBackend};
    use std::sync::Arc;

    fn editor(text: &str) -> Editor {
        let fonts = Arc::new(FontSet::discover_required().unwrap());
        let backend = Box::new(ParleyBackend::new(fonts).unwrap());
        Editor::new(backend, text, TextStyle::default(), 400.).unwrap()
    }
    fn typed(e: &mut Editor, text: &str) {
        for c in text.chars() {
            e.insert(c.encode_utf8(&mut [0; 4])).unwrap();
        }
    }
    fn undone(e: &mut Editor) -> Vec<String> {
        let mut texts = vec![];
        while e.undo().unwrap() {
            texts.push(e.text().to_owned());
        }
        texts
    }

    /// A word and the spaces after it are one step; a paste, a moved caret, a new line and
    /// typing after an undo each start one of their own.
    #[test]
    fn typing_is_undone_a_word_at_a_time_and_other_edits_alone() {
        let mut e = editor("");
        typed(&mut e, "hello  world");
        assert_eq!(undone(&mut e), ["hello  ", ""]);
        while e.redo().unwrap() {}
        assert_eq!((e.text(), e.caret().offset), ("hello  world", 12));

        let mut e = editor("");
        typed(&mut e, "ab");
        e.paste("cd").unwrap();
        typed(&mut e, "ef");
        e.set_caret(0, Affinity::Downstream, false).unwrap();
        typed(&mut e, "gh");
        typed(&mut e, "\n");
        assert_eq!(e.text(), "gh\nabcdef");
        assert_eq!(undone(&mut e), ["ghabcdef", "abcdef", "abcd", "ab", ""]);

        let mut e = editor("");
        typed(&mut e, "ab");
        e.paste("Z").unwrap();
        assert!(e.undo().unwrap());
        typed(&mut e, "c");
        assert_eq!(e.text(), "abc");
        assert_eq!(undone(&mut e), ["ab", ""]);
    }

    /// Each step comes back with its selection; redo goes forward through the same texts.
    #[test]
    fn undo_and_redo_restore_each_step_with_its_caret_and_selection() {
        let mut e = editor("probe text");
        e.set_selection(
            Caret::default(),
            Caret {
                offset: 5,
                affinity: Affinity::Upstream,
            },
        )
        .unwrap();
        e.insert("日本").unwrap();
        e.replace_range(0..e.text().len(), "日本 text!").unwrap();
        e.set_caret(3, Affinity::Downstream, false).unwrap();
        e.backspace().unwrap();
        assert_eq!(e.text(), "本 text!");
        let mut seen = vec![];
        while e.undo().unwrap() {
            seen.push((e.text().to_owned(), e.selection()));
        }
        assert_eq!(
            seen,
            [
                ("日本 text!".into(), 3..3),
                ("日本 text".into(), 6..6),
                ("probe text".into(), 0..5),
            ]
        );
        while e.redo().unwrap() {}
        assert_eq!((e.text(), e.selection()), ("本 text!", 0..0));
    }

    /// Typing a long text keeps what it typed once, not a copy of the whole text per key,
    /// and a model replacement that changes one letter keeps that letter (E3).
    #[test]
    fn the_history_keeps_what_changed_within_its_budget() {
        let mut e = editor("");
        let words = "lorem ipsum dolor sit amet ".repeat(20);
        typed(&mut e, &words);
        let typed_bytes = e.history_bytes();
        assert!(
            typed_bytes < 64 * words.len(),
            "{typed_bytes} bytes kept for {} typed",
            words.len()
        );
        let mut changed = e.text().to_owned();
        changed.replace_range(300..301, "X");
        e.replace_range(0..e.text().len(), &changed).unwrap();
        assert!(e.history_bytes() - typed_bytes < 256);

        // A smaller budget than the real one, so a few pages cross it.
        let budget = typed_bytes + 4096;
        e.history.budget = budget;
        let page = "x".repeat(budget / 3);
        for _ in 0..6 {
            e.paste(&page).unwrap();
            assert!(e.history_bytes() <= budget);
        }
        let large = "y".repeat(budget * 2);
        e.paste(&large).unwrap();
        assert!(e.history_bytes() > budget, "the latest edit is always kept");
        assert!(e.undo().unwrap());
        assert!(!e.text().contains('y'));
        assert!(
            !e.undo().unwrap(),
            "older edits were forgotten past the budget"
        );
    }
}
