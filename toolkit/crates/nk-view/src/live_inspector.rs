// SPDX-License-Identifier: LGPL-3.0-or-later
//! The live inspector: points at a component inside a running window and writes down what it
//! is (VIEW.md, "The live inspector"). Only in a build with the `visual-inspector` feature,
//! and only while `NK_INSPECT_LIVE` names a directory. It writes geometry, keys and roles,
//! never the text, value or name of a control: only the note the person
//! types for each mark. A later record with the same number replaces the mark; one that says
//! `deleted` takes it away.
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
    /// One of each for every view of the program: its band, page and popovers.
    static PICKING: Cell<bool> = const { Cell::new(false) };
    /// Where the panel is: a press on it chooses nothing under it.
    static PANEL: Cell<crate::Rect> = const { Cell::new([0.; 4]) };
    static COUNT: Cell<u32> = const { Cell::new(0) };
    static MARKS: RefCell<Vec<Mark>> = const { RefCell::new(Vec::new()) };
    static DRAFT: RefCell<Option<Draft>> = const { RefCell::new(None) };
}

/// What was clicked, and what is being typed about it. Written only when it is saved.
struct Draft {
    /// The saved mark this one corrects.
    number: Option<u32>,
    key: crate::Key,
    title: String,
    record: Value,
    text: String,
}

/// The panel's words, in the person's language.
fn say(es: &'static str, en: &'static str) -> &'static str {
    let spanish = std::env::var("LANG").is_ok_and(|l| l.starts_with("es"));
    if spanish { es } else { en }
}

fn directory() -> Option<&'static PathBuf> {
    static DIR: std::sync::OnceLock<Option<PathBuf>> = std::sync::OnceLock::new();
    DIR.get_or_init(|| std::env::var_os("NK_INSPECT_LIVE").map(PathBuf::from))
        .as_ref()
}

struct Mark {
    number: u32,
    key: crate::Key,
    text: String,
}

/// The least height of a view that shows the panel: a page, not a title band.
const PANEL_FROM: f64 = 200.;

/// The side of a saved mark's badge.
const BADGE: f64 = 20.;

/// Drops what is being written, and the saved mark it corrects.
fn delete() {
    if let Some(number) = DRAFT.take().and_then(|d| d.number) {
        MARKS.with_borrow_mut(|marks| marks.retain(|m| m.number != number));
        write(&json!({ "deleted": number }));
    }
}

#[derive(Default)]
pub(super) struct Inspector {
    text: RefCell<Option<Box<dyn nk_text::TextBackend>>>,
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

/// Saves the note with what it is about. One that says nothing is not saved.
fn save() {
    let Some(mut draft) = DRAFT.take() else {
        return;
    };
    if draft.text.trim().is_empty() {
        DRAFT.set(Some(draft));
        return;
    }
    let number = draft.number.unwrap_or_else(|| {
        COUNT.set(COUNT.get() + 1);
        COUNT.get()
    });
    let text = draft.text.trim().to_string();
    draft.record["mark"] = json!(number);
    draft.record["note"] = json!(text);
    write(&draft.record);
    let key = draft.key;
    MARKS.with_borrow_mut(|marks| {
        marks.retain(|m| m.number != number);
        marks.push(Mark { number, key, text });
    });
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
            save();
            DRAFT.set(None);
            PICKING.set(!PICKING.get());
            return true;
        }
        if !PICKING.get() {
            return false;
        }
        match key.sym {
            // Return, KP_Enter
            0xff0d | 0xff8d => save(),
            // Escape
            0xff1b => DRAFT.set(None),
            // Delete
            0xffff => delete(),
            // Up: what holds it
            0xff52 => self.inspector_widen(),
            0xff08 => {
                self.wake_caret();
                DRAFT.with_borrow_mut(|draft| {
                    if let Some(draft) = draft {
                        draft.text.pop();
                    }
                })
            }
            _ if !key.ctrl && !key.alt => self.inspector_type(&key.text),
            _ => {}
        }
        true
    }

    /// Text for the note, typed or from the input method.
    pub(super) fn inspector_type(&mut self, text: &str) {
        self.wake_caret();
        DRAFT.with_borrow_mut(|draft| {
            if let Some(draft) = draft {
                draft.text.extend(text.chars().filter(|c| !c.is_control()));
            }
        });
    }

    /// The control under the pointer, or else the innermost thing shown there.
    fn pointed(&self) -> Option<usize> {
        let at = self.pointer?;
        let i = (0..self.placed.len()).rev().find(|&i| {
            let p = &self.placed[i];
            !matches!(p.what, What::Spacer)
                && p.alpha > 0.
                && self.shown(i)
                && p.visible().is_some_and(|r| super::inside(r, at))
        })?;
        // What a control is made of is the control.
        Some(self.placed[i].control.unwrap_or(i))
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

    /// Whether a note is being written: its cursor blinks.
    pub(super) fn inspector_writing(&self) -> bool {
        self.inspecting() && DRAFT.with_borrow(|d| d.is_some())
    }

    /// Where a saved mark's number is drawn.
    fn badge(&self, key: &crate::Key) -> Option<crate::Rect> {
        let i = self.index(key).filter(|&i| self.shown(i))?;
        let r = self.placed[i].visible()?;
        let b = self.bounds;
        let x = (r[0] + r[2] - BADGE / 2.).clamp(b[0], (b[0] + b[2] - BADGE).max(b[0]));
        let y = (r[1] - BADGE / 2.).clamp(b[1], (b[1] + b[3] - BADGE).max(b[1]));
        Some([x, y, BADGE, BADGE])
    }

    /// Chooses what the pointer is on; the note already begun stays. A press on a saved
    /// mark, its number or its thing, opens that mark again.
    pub(super) fn inspector_mark(&mut self) {
        let on_panel = |at| super::inside(PANEL.get(), at);
        if self.bounds[3] >= PANEL_FROM && self.pointer.is_some_and(on_panel) {
            return;
        }
        let pointed = self.pointed();
        if DRAFT.with_borrow(|d| d.is_none()) {
            let saved = MARKS.with_borrow(|marks| {
                let on_badge = |m: &&Mark| {
                    let at = self.pointer.zip(self.badge(&m.key));
                    at.is_some_and(|(at, r)| super::inside(r, at))
                };
                let on_thing = |m: &&Mark| pointed.is_some_and(|i| self.placed[i].key == m.key);
                let hit = marks.iter().rev().find(on_badge);
                hit.or_else(|| marks.iter().rev().find(on_thing))
                    .map(|m| (m.number, m.key.clone(), m.text.clone()))
            });
            if let Some((number, key, text)) = saved
                && let Some(i) = self.index(&key)
            {
                self.inspector_choose(i);
                DRAFT.with_borrow_mut(|draft| {
                    if let Some(draft) = draft {
                        draft.number = Some(number);
                        draft.text = text;
                    }
                });
                return;
            }
        }
        if let Some(i) = pointed {
            self.inspector_choose(i);
        }
    }

    /// Chooses what holds the chosen thing, the next one up of another size.
    fn inspector_widen(&mut self) {
        let chosen = DRAFT.with_borrow(|d| d.as_ref().and_then(|d| self.index(&d.key)));
        let Some(i) = chosen else { return };
        let up = std::iter::successors(self.placed[i].parent, |&n| self.placed[n].parent);
        if let Some(n) = up
            .into_iter()
            .find(|&n| self.placed[n].rect != self.placed[i].rect)
        {
            self.inspector_choose(n);
        }
    }

    fn inspector_choose(&mut self, i: usize) {
        let chain: Vec<Value> =
            std::iter::successors(self.placed[i].parent, |&n| self.placed[n].parent)
                .map(|n| self.describe(n))
                .collect();
        let r = self.placed[i].rect;
        let (number, text) = DRAFT.take().map(|d| (d.number, d.text)).unwrap_or_default();
        DRAFT.set(Some(Draft {
            number,
            key: self.placed[i].key.clone(),
            title: format!("{} · {:.0} × {:.0}", self.component_name(i), r[2], r[3]),
            record: json!({
                "at": self.pointer, "view": self.bounds, "scale": self.scale,
                "is": self.describe(i), "inside": chain, "geometry": self.inspection_geometry(),
            }),
            text,
        }));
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

    fn inspector_label(&self, text: &str, size: crate::Type) -> Option<nk_text::Layout> {
        let style = self.types.as_ref()?.style(size, crate::Weight::Medium);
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
        let white = Color::new([1., 1., 1., 1.]);
        let red = Color::new([0.85, 0.1, 0.2, 1.]);
        let magenta = Color::new([0.75, 0.1, 0.75, 1.]);
        let at = |key: &crate::Key| {
            let i = self.index(key).filter(|&i| part(i) && self.shown(i))?;
            self.placed[i].visible()
        };
        // A saved mark is its number, on the thing's corner, out of the way of the rest.
        MARKS.with_borrow(|marks| {
            for mark in marks {
                if at(&mark.key).is_none() {
                    continue;
                }
                let label = self.inspector_label(&mark.number.to_string(), crate::Type::Small);
                if let Some((label, r)) = label.zip(self.badge(&mark.key)) {
                    canvas.rounded_rect(super::rect(&r), BADGE / 2., red);
                    let size = label.measured_size();
                    let x = r[0] as f32 + (BADGE as f32 - size.width) / 2.;
                    let y = r[1] as f32 + (BADGE as f32 - size.height) / 2.;
                    let _ = canvas.layout(&label, (x, y), white);
                }
            }
        });
        if !self.inspecting() {
            return;
        }
        DRAFT.with_borrow(|draft| {
            match draft {
                Some(draft) => {
                    if let Some(r) = at(&draft.key) {
                        canvas.rounded_ring(super::rect(&r), 0., 2., red);
                    }
                }
                None => {
                    if let Some(i) = self.pointed().filter(|&i| part(i)) {
                        canvas.rounded_ring(super::rect(&self.placed[i].rect), 0., 2., magenta);
                    }
                }
            }
            // The panel is the page's: neither the band's nor the lifted sidebar's.
            if self.bounds[3] < PANEL_FROM || !part(0) {
                return;
            }
            let lines = match draft {
                Some(d) => [
                    (
                        match d.number {
                            Some(n) => format!("{} {n} · {}", say("Marca", "Mark"), d.title),
                            None => d.title.clone(),
                        },
                        crate::Type::Small,
                        0.7,
                    ),
                    (
                        if d.text.is_empty() {
                            say("Escribe aquí qué está mal", "Type here what is wrong").into()
                        } else {
                            d.text.clone()
                        },
                        crate::Type::Subtitle,
                        if d.text.is_empty() { 0.5 } else { 1. },
                    ),
                    (
                        if d.number.is_some() {
                            say(
                                "Intro: guardar     Supr: borrar la marca     Esc: dejarla como estaba",
                                "Enter: save     Delete: remove the mark     Esc: leave it as it was",
                            )
                        } else {
                            say(
                                "Intro: guardar     Esc: descartar     ↑: elegir lo que lo contiene",
                                "Enter: save     Esc: discard     ↑: choose what holds it",
                            )
                        }
                        .into(),
                        crate::Type::Small,
                        0.7,
                    ),
                ],
                None => [
                    (
                        say("Inspector encendido", "Inspector on").into(),
                        crate::Type::Small,
                        0.7,
                    ),
                    (
                        say("Haz clic en lo que esté mal, o en un número para cambiarlo", "Click on what is wrong, or on a number to change it").into(),
                        crate::Type::Subtitle,
                        1.,
                    ),
                    (
                        say("F12: salir", "F12: leave").into(),
                        crate::Type::Small,
                        0.7,
                    ),
                ],
            };
            let w = (self.bounds[2] - 32.).min(560.);
            let h = 104.;
            let x = self.bounds[0] + self.bounds[2] - w - 16.;
            let bottom = self.bounds[1] + self.bounds[3] - h - 16.;
            // Never over what is being marked.
            let low = draft
                .as_ref()
                .and_then(|d| at(&d.key))
                .is_some_and(|r| r[1] + r[3] > bottom && r[3] < bottom - h);
            let y = if low { self.bounds[1] + 64. } else { bottom };
            let panel = [x, y, w, h];
            PANEL.set(panel);
            canvas.rounded_rect(super::rect(&panel), 12., Color::new([0.08, 0.08, 0.1, 1.]));
            let edge = if draft.is_some() { red } else { magenta };
            canvas.rounded_ring(super::rect(&panel), 12., 2., edge);
            canvas.clip(super::rect(&[x + 16., y, w - 32., h]));
            let mut top = y as f32 + 12.;
            for (n, (text, size, strength)) in lines.into_iter().enumerate() {
                if let Some(label) = self.inspector_label(&text, size) {
                    // A long note shows its end, where it is being typed.
                    let over = (label.measured_size().width - (w as f32 - 32.)).max(0.);
                    let ink = white.with_alpha(strength);
                    let _ = canvas.layout(&label, (x as f32 + 16. - over, top), ink);
                    if n == 1
                        && self.caret_on
                        && let Some(d) = draft
                    {
                        let typed = if d.text.is_empty() {
                            0.
                        } else {
                            f64::from(label.measured_size().width - over)
                        };
                        let high = f64::from(label.measured_size().height);
                        let caret = [x + 16. + typed, f64::from(top), 2., high];
                        canvas.rect(super::rect(&caret), white);
                    }
                    top += label.measured_size().height + 8.;
                }
            }
            canvas.pop_clip();
        });
    }
}
