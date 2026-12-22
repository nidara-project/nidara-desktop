// SPDX-License-Identifier: LGPL-3.0-or-later
//! The live inspector: points at a component inside a running window and writes down what it
//! is (VIEW.md, "The live inspector"). Only in a build with the `visual-inspector` feature,
//! and only while `NK_INSPECT_LIVE` names a directory. It writes geometry, keys and roles,
//! never the text, value or name of a control: only the note
//! the person types for each mark.
use super::ViewState;
use crate::What;
use nk_render::{Canvas, Color};
use serde_json::{Value, json};
use std::cell::{Cell, RefCell};
use std::io::Write;
use std::path::PathBuf;

/// F12 turns pointing on and off.
const TOGGLE: u32 = 0xffc9;

thread_local! {
    /// One switch and one count for every view of the program: its band, page and popovers.
    static PICKING: Cell<bool> = const { Cell::new(false) };
    static COUNT: Cell<u32> = const { Cell::new(0) };
    /// The mark being noted, and what was typed for it so far.
    static NOTE: RefCell<Option<(u32, String)>> = const { RefCell::new(None) };
}

fn directory() -> Option<&'static PathBuf> {
    static DIR: std::sync::OnceLock<Option<PathBuf>> = std::sync::OnceLock::new();
    DIR.get_or_init(|| std::env::var_os("NK_INSPECT_LIVE").map(PathBuf::from))
        .as_ref()
}

struct Mark {
    number: u32,
    key: crate::Key,
    label: Option<nk_text::Layout>,
}

#[derive(Default)]
pub(super) struct Inspector {
    text: RefCell<Option<Box<dyn nk_text::TextBackend>>>,
    marks: Vec<Mark>,
}

fn write(record: &Value) {
    let Some(dir) = directory() else { return };
    let line = format!("{record}\n");
    let done = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(dir.join("marks.jsonl"))
        .and_then(|mut f| f.write_all(line.as_bytes()));
    if let Err(error) = done {
        eprintln!("nk-inspector: {error}");
    }
}

fn end_note() {
    NOTE.set(None);
}

impl ViewState {
    pub(super) fn inspecting(&self) -> bool {
        directory().is_some() && PICKING.get()
    }

    pub(super) fn inspector_text(&mut self, text: &dyn nk_text::TextBackend) {
        if directory().is_some() && self.inspector.text.borrow().is_none() {
            *self.inspector.text.borrow_mut() = text.fork().ok();
        }
    }

    /// Whether the key was the inspector's.
    pub(super) fn inspector_key(&mut self, key: &nk_wayland::Key) -> bool {
        if directory().is_none() {
            return false;
        }
        if key.sym == TOGGLE {
            end_note();
            PICKING.set(!PICKING.get());
            return true;
        }
        // While pointing, the keyboard writes the last mark's note.
        if !PICKING.get() {
            return false;
        }
        match key.sym {
            // Return, KP_Enter, Escape
            0xff0d | 0xff8d | 0xff1b => end_note(),
            0xff08 => self.inspector_note(|text| {
                text.pop();
            }),
            _ if !key.ctrl && !key.alt => self.inspector_type(&key.text),
            _ => {}
        }
        true
    }

    /// Text for the note, typed or from the input method.
    pub(super) fn inspector_type(&mut self, text: &str) {
        let text: String = text.chars().filter(|c| !c.is_control()).collect();
        self.inspector_note(|note| note.push_str(&text));
    }

    fn inspector_note(&mut self, edit: impl FnOnce(&mut String)) {
        let Some((number, said)) = NOTE.with_borrow_mut(|note| {
            let (number, text) = note.as_mut()?;
            edit(text);
            // Written as it is typed: the last one for a mark is what it says.
            write(&json!({ "note": number, "text": text.trim() }));
            Some((*number, format!("{number}: {text}")))
        }) else {
            return;
        };
        let label = self.inspector_label(&said);
        let mark = self.inspector.marks.iter_mut().find(|m| m.number == number);
        if let Some(mark) = mark {
            mark.label = label;
        }
    }

    /// The innermost thing shown under the pointer.
    fn pointed(&self) -> Option<usize> {
        let at = self.pointer?;
        let i = (0..self.placed.len()).rev().find(|&i| {
            let p = &self.placed[i];
            !matches!(p.what, What::Spacer)
                && p.alpha > 0.
                && self.shown(i)
                && p.visible().is_some_and(|r| super::inside(r, at))
        })?;
        // A control's own empty layout is the control.
        let p = &self.placed[i];
        Some(match (&p.what, p.control) {
            (What::Stack, Some(owner)) => owner,
            _ => i,
        })
    }

    fn component_name(&self, i: usize) -> String {
        let p = &self.placed[i];
        match p.part() {
            // Only the variant's name: what follows it holds the control's contents.
            Some(part) => {
                let said = format!("{part:?}");
                said.split(['(', ' ', '{']).next().unwrap_or("?").into()
            }
            None => match &p.what {
                What::Text { .. } => "Text",
                What::Icon(_) => "Icon",
                What::Scroll { .. } => "Scroll",
                What::Pane(_) => "Pane",
                What::Frame(_) => "Frame",
                What::Group => "Group",
                What::ListBox(_) => "List",
                What::Control(_) => "Control",
                _ => "Layout",
            }
            .into(),
        }
    }

    fn describe(&self, i: usize) -> Value {
        let p = &self.placed[i];
        json!({
            "component": self.component_name(i), "key": p.key.0,
            "rect": p.rect, "visible": p.visible(),
        })
    }

    /// Writes down what the pointer is on, and numbers it on the window.
    pub(super) fn inspector_mark(&mut self) {
        let Some(i) = self.pointed() else { return };
        end_note();
        let number = COUNT.get() + 1;
        COUNT.set(number);
        let chain: Vec<Value> =
            std::iter::successors(self.placed[i].parent, |&n| self.placed[n].parent)
                .map(|n| self.describe(n))
                .collect();
        write(&json!({
            "mark": number, "at": self.pointer, "view": self.bounds, "scale": self.scale,
            "is": self.describe(i), "inside": chain, "geometry": self.inspection_geometry(),
        }));
        let key = self.placed[i].key.clone();
        NOTE.set(Some((number, String::new())));
        let label = self.inspector_label(&format!("{number}: …"));
        self.inspector.marks.push(Mark { number, key, label });
    }

    /// Where a press in a text field left its cursor, against where the pointer was.
    pub(super) fn inspector_press(&self) {
        if directory().is_none() {
            return;
        }
        let (Some(at), Some(i)) = (
            self.pointer,
            self.focus.as_ref().and_then(|k| self.index(k)),
        ) else {
            return;
        };
        let input = self.text_input();
        if input.focused {
            write(&json!({
                "press": at, "cursor": input.rect, "is": self.describe(i),
                "off_x": f64::from(input.rect[0]) - at.0,
            }));
        }
    }

    fn inspector_label(&self, text: &str) -> Option<nk_text::Layout> {
        let style = self
            .types
            .as_ref()?
            .style(crate::Type::Small, crate::Weight::Medium);
        self.inspector
            .text
            .borrow_mut()
            .as_mut()?
            .layout(text, &style, f32::MAX)
            .ok()
    }

    pub(super) fn inspector_paint(&self, canvas: &mut Canvas, part: &dyn Fn(usize) -> bool) {
        if directory().is_none() {
            return;
        }
        let tag = |canvas: &mut Canvas, label: &nk_text::Layout, r: crate::Rect, fill: Color| {
            let size = label.measured_size();
            let (w, h) = (f64::from(size.width) + 12., f64::from(size.height) + 4.);
            let x = r[0]
                .min(self.bounds[0] + self.bounds[2] - w)
                .max(self.bounds[0]);
            let y = if r[1] - h >= self.bounds[1] {
                r[1] - h
            } else {
                r[1]
            };
            canvas.rounded_rect(super::rect(&[x, y, w, h]), 4., fill);
            let white = Color::new([1., 1., 1., 1.]);
            let _ = canvas.layout(label, (x as f32 + 6., y as f32 + 2.), white);
        };
        if self.inspecting()
            && let Some(i) = self.pointed().filter(|&i| part(i))
        {
            let magenta = Color::new([0.75, 0.1, 0.75, 1.]);
            let r = self.placed[i].rect;
            canvas.rounded_ring(super::rect(&r), 0., 2., magenta);
            let said = format!("{} {:.0} × {:.0}", self.component_name(i), r[2], r[3]);
            if let Some(label) = self.inspector_label(&said) {
                tag(canvas, &label, r, magenta);
            }
        }
        let red = Color::new([0.85, 0.1, 0.2, 1.]);
        for mark in &self.inspector.marks {
            if let Some(i) = self.index(&mark.key).filter(|&i| part(i) && self.shown(i))
                && let Some(r) = self.placed[i].visible()
            {
                canvas.rounded_ring(super::rect(&r), 2., 1., red);
                if let Some(label) = &mark.label {
                    tag(canvas, label, r, red);
                }
            }
        }
    }
}
