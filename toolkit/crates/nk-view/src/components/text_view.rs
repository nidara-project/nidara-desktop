// SPDX-License-Identifier: LGPL-3.0-or-later
//! A plain document owns its wrapping and viewport. Entry never pays for either.
use super::*;
use nk_text::{Affinity, Caret, Editor, Layout, Movement, Point, TextBackend, TextStyle};
use std::borrow::Cow;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Document {
    pub text: String,
}

// Keep long words in the viewport on every reshape, including IME and undo.
struct Wrapped(Box<dyn TextBackend>);
impl TextBackend for Wrapped {
    fn name(&self) -> &'static str {
        self.0.name()
    }
    fn layout(&mut self, text: &str, style: &TextStyle, width: f32) -> Result<Layout, String> {
        self.0.layout_wrapped(text, style, width)
    }
}

#[derive(Default)]
struct State {
    editor: Option<Editor>,
    revision: u64,
    scroll: f32,
    height: f32,
    reveal: bool,
    dragging: bool,
    finished: bool,
    hide_caret: bool,
}

fn plain(text: &str) -> Cow<'_, str> {
    if !text.contains(['\r', '\0', '\u{85}', '\u{2028}', '\u{2029}']) {
        return Cow::Borrowed(text);
    }
    Cow::Owned(
        text.replace("\r\n", "\n")
            .replace(['\r', '\u{85}', '\u{2028}', '\u{2029}'], "\n")
            .replace('\0', ""),
    )
}
fn viewport(cx: &Read<'_>) -> Rect {
    cx.part("viewport").map_or(cx.rect, |p| p.rect)
}
fn origin(cx: &Read<'_>, s: &State) -> (f32, f32) {
    let r = viewport(cx);
    (r[0] as f32, r[1] as f32 - s.scroll)
}
impl State {
    fn invalidate(&mut self) {
        self.revision = self
            .revision
            .checked_add(1)
            .expect("document revision exhausted");
    }
    fn limit(&self, height: f32) -> f32 {
        self.editor
            .as_ref()
            .map_or(0., |e| (e.layout().measured_size().height - height).max(0.))
    }
}
impl Document {
    // Moving a caret or dragging a selection never takes a copy of the document.
    fn edit(
        &self,
        cx: &mut Input<'_>,
        mutates: bool,
        op: impl FnOnce(&mut Editor, &mut bool, &mut bool) -> Result<(), String>,
    ) {
        cx.effects.handled = true;
        let Some(s) = cx
            .state
            .as_deref_mut()
            .and_then(|s| s.downcast_mut::<State>())
        else {
            return;
        };
        let Some(e) = s.editor.as_mut() else { return };
        let before = mutates.then(|| e.text().to_owned());
        if let Err(err) = op(e, &mut s.finished, &mut s.hide_caret) {
            eprintln!("text view input rejected: {err}");
        }
        if before.is_some_and(|text| text != e.text()) {
            cx.effects.activate = true;
            cx.effects.value = Some(Value::Text(e.text().into()));
        }
        s.invalidate();
        s.reveal = true;
        cx.effects.redraw = true;
        self.arrange(cx);
    }
    fn point(&self, cx: &mut Input<'_>, at: (f64, f64), drag: bool, extend: bool) {
        let Some(read) = cx.context else { return };
        let Some(s) = cx
            .state
            .as_deref_mut()
            .and_then(|s| s.downcast_mut::<State>())
        else {
            return;
        };
        if drag && !s.dragging {
            return;
        }
        s.dragging = true;
        let xy = origin(&read, s);
        let point = Point {
            x: at.0 as f32 - xy.0,
            y: at.1 as f32 - xy.1,
        };
        self.edit(cx, false, |e, finished, _| {
            *finished = false;
            e.cancel_preedit()?;
            if !drag && read.clicks == 2 {
                return e.select_word_at(point);
            }
            let c = e.layout().hit_test(point)?;
            if !drag && read.clicks > 2 {
                // The whole paragraph.
                let text = e.text();
                let from = text[..c.offset].rfind('\n').map_or(0, |i| i + 1);
                let to = text[c.offset..]
                    .find('\n')
                    .map_or(text.len(), |i| c.offset + i);
                e.set_caret(from, Affinity::Downstream, false)?;
                return e.set_caret(to, Affinity::Upstream, true);
            }
            e.set_caret(c.offset, c.affinity, extend)
        });
    }
    fn jump(&self, cx: &mut Input<'_>, sym: u32, extend: bool) {
        self.edit(cx, false, |e, _, _| {
            if e.preedit().is_some() {
                return Ok(());
            }
            let offset = e.caret().offset;
            let text = e.text();
            let at = match sym {
                0xff50 => 0,
                0xff57 => text.len(),
                0xff52 => text[..offset]
                    .strip_suffix('\n')
                    .unwrap_or(&text[..offset])
                    .rfind('\n')
                    .map_or(0, |i| i + 1),
                _ => text[offset..]
                    .find('\n')
                    .map_or(text.len(), |i| offset + i + 1),
            };
            e.set_caret(at, Affinity::Downstream, extend)
        });
    }
    fn page(&self, cx: &mut Input<'_>, down: bool, extend: bool) {
        let Some(read) = cx.context else { return };
        let height = viewport(&read)[3] as f32;
        self.edit(cx, false, |e, _, _| {
            if e.preedit().is_some() {
                return Ok(());
            }
            let rect = e.caret_rect()?;
            let shift = (height - rect.height).max(rect.height);
            let point = Point {
                x: rect.x,
                y: rect.center().y + if down { shift } else { -shift },
            };
            let c = e.layout().hit_test(point)?;
            e.set_caret(c.offset, c.affinity, extend)
        });
    }
}

impl Component for Document {
    fn state(&self) -> Option<Box<dyn Any>> {
        Some(Box::<State>::default())
    }
    fn prepare(&self, cx: &mut Prepare<'_>) -> Result<(), String> {
        let s = cx
            .state
            .as_deref_mut()
            .and_then(|s| s.downcast_mut::<State>())
            .ok_or("missing text view state")?;
        let mut style = cx
            .look
            .types
            .style(crate::Type::Body, crate::Weight::Regular);
        style.alignment = nk_text::Alignment::Left;
        let text = plain(&self.text);
        if let Some(e) = &mut s.editor
            && e.text() == text
        {
            if e.layout().style() != &style {
                e.set_style(style)?;
                s.reveal = true;
                s.invalidate();
            }
            return Ok(());
        }
        // A model replacement must not leave the previous document in undo.
        let editor = Editor::new(Box::new(Wrapped(cx.text.fork()?)), &text, style, f32::MAX)?;
        s.invalidate();
        *s = State {
            editor: Some(editor),
            revision: s.revision,
            reveal: true,
            ..Default::default()
        };
        Ok(())
    }
    fn body(&self, cx: &Build<'_>) -> Node {
        let t = &cx.look.tokens.entry;
        Node::row(cx.key("viewport"), vec![])
            .margin_px(t.padding_x + t.border, t.padding_x + t.border)
    }
    fn corner(&self) -> Corner {
        Corner::Token(crate::Radius::Md)
    }
    fn frame(&self, look: ComponentContext<'_>) -> FrameSpec {
        let h = look.tokens.entry.min_height;
        FrameSpec {
            least: (h * editable::FIELD_LEAST, 4. * h),
        }
    }
    fn arrange(&self, cx: &mut Input<'_>) {
        let Some(read) = cx.context else { return };
        let r = viewport(&read);
        let width = (r[2] as f32 - 1.).max(1.);
        let height = r[3] as f32;
        let Some(s) = cx
            .state
            .as_deref_mut()
            .and_then(|s| s.downcast_mut::<State>())
        else {
            return;
        };
        let Some(e) = &mut s.editor else { return };
        if e.layout().max_width() != width {
            if e.set_max_width(width).is_err() {
                return;
            }
            s.reveal = true;
        }
        if s.height != height {
            s.height = height;
            s.reveal = true;
        }
        let old = s.scroll;
        if std::mem::take(&mut s.reveal)
            && let Ok(c) = e.caret_rect()
        {
            s.scroll = s.scroll.max(c.y + c.height - height).min(c.y);
        }
        s.scroll = s.scroll.clamp(0., s.limit(height));
        cx.effects.redraw |= old != s.scroll;
    }
    fn scroll(&self, cx: &mut Input<'_>, pixels: f64) {
        let Some(read) = cx.context else { return };
        let Some(s) = cx
            .state
            .as_deref_mut()
            .and_then(|s| s.downcast_mut::<State>())
        else {
            return;
        };
        let next = (s.scroll + pixels as f32).clamp(0., s.limit(viewport(&read)[3] as f32));
        if next != s.scroll {
            s.scroll = next;
            cx.effects.handled = true;
            cx.effects.redraw = true;
        }
    }
    fn value(&self, state: Option<&dyn Any>) -> Option<Value> {
        Some(Value::Text(
            state?
                .downcast_ref::<State>()?
                .editor
                .as_ref()?
                .text()
                .into(),
        ))
    }
    fn revision(&self, state: Option<&dyn Any>) -> Option<u64> {
        Some(state?.downcast_ref::<State>()?.revision)
    }
    fn cancel(&self, state: Option<&mut dyn Any>) {
        if let Some(s) = state.and_then(|s| s.downcast_mut::<State>()) {
            s.dragging = false;
            s.finished = false;
            if let Some(e) = &mut s.editor {
                let _ = e.cancel_preedit();
            }
            s.invalidate();
        }
    }
    fn blur(&self, state: Option<&mut dyn Any>) {
        self.cancel(state);
    }
    fn press(&self, cx: &mut Input<'_>, at: (f64, f64)) {
        self.press_with_modifiers(cx, at, Default::default());
    }
    fn press_with_modifiers(
        &self,
        cx: &mut Input<'_>,
        at: (f64, f64),
        modifiers: nk_wayland::PointerModifiers,
    ) {
        self.point(cx, at, false, modifiers.shift);
        cx.effects.capture = Capture::Take;
        cx.effects.focus = true;
    }
    fn drag(&self, cx: &mut Input<'_>, at: (f64, f64)) {
        self.point(cx, at, true, true);
    }
    fn release(&self, cx: &mut Input<'_>, _at: (f64, f64)) {
        if let Some(s) = cx
            .state
            .as_deref_mut()
            .and_then(|s| s.downcast_mut::<State>())
        {
            s.dragging = false;
        }
        cx.effects.capture = Capture::Release;
        cx.effects.handled = true;
    }
    fn edit_behavior(&self) -> Option<Edit> {
        Some(Edit::Text)
    }
    fn key_event(&self, cx: &mut Input<'_>, k: &nk_wayland::Key) {
        if k.alt {
            return;
        }
        match (k.sym, k.ctrl) {
            (0xff50 | 0xff57 | 0xff52 | 0xff54, true) => self.jump(cx, k.sym, k.shift),
            (0xff52 | 0xff54, false) => self.edit_command(
                cx,
                EditCommand::Move {
                    movement: if k.sym == 0xff52 {
                        Movement::Up
                    } else {
                        Movement::Down
                    },
                    extend: k.shift,
                },
            ),
            (0xff55 | 0xff56, _) => self.page(cx, k.sym == 0xff56, k.shift),
            _ => {
                if let Some(cmd) = Edit::Text.command(k) {
                    self.edit_command(cx, cmd);
                }
            }
        }
    }
    fn key(&self, cx: &mut Input<'_>, key: crate::KeyInput) {
        use crate::KeyInput::*;
        let movement = match key {
            Up => Movement::Up,
            Down => Movement::Down,
            Left => Movement::Left,
            Right => Movement::Right,
            LineStart => Movement::LineStart,
            LineEnd => Movement::LineEnd,
            PageUp | PageDown => return self.page(cx, key == PageDown, false),
            Home | End => return self.jump(cx, if key == Home { 0xff50 } else { 0xff57 }, false),
            Activate => return self.enter(cx),
            _ => return,
        };
        self.edit_command(
            cx,
            EditCommand::Move {
                movement,
                extend: false,
            },
        );
    }
    fn enter(&self, cx: &mut Input<'_>) {
        self.edit(cx, true, |e, finished, _| {
            if !std::mem::take(finished) && e.preedit().is_none() {
                e.insert("\n")?;
            }
            Ok(())
        });
    }
    fn edit_command(&self, cx: &mut Input<'_>, command: EditCommand<'_>) {
        use EditCommand::*;
        let Some(s) = cx
            .state
            .as_deref_mut()
            .and_then(|s| s.downcast_mut::<State>())
        else {
            return;
        };
        let Some(e) = &s.editor else { return };
        match command {
            Submit => return self.enter(cx),
            Cancel if e.preedit().is_none() && !s.finished => return,
            Copy | Cut if e.selection().is_empty() => {
                cx.effects.handled = true;
                return;
            }
            Copy => {
                cx.effects.handled = true;
                cx.effects.host.push(HostRequest::Copy {
                    text: e.selected_text().into(),
                });
                return;
            }
            Paste | Cut => {
                cx.effects.handled = true;
                let Some(read) = cx.context else { return };
                let cut = matches!(command, Cut).then(|| e.selected_text().to_owned());
                s.invalidate();
                let target = read.reply_target(self.type_id(), s.revision);
                cx.effects.host.push(match cut {
                    Some(text) => HostRequest::Cut { text, target },
                    None => HostRequest::Paste { target },
                });
                return;
            }
            _ => {}
        }
        let changes = matches!(command, Delete { .. } | Undo | Redo | Insert(_));
        self.edit(cx, changes, |e, finished, _| {
            *finished = false;
            match command {
                SelectAll => e.set_selection(
                    Caret::default(),
                    Caret {
                        offset: e.text().len(),
                        affinity: Affinity::Upstream,
                    },
                )?,
                Move {
                    movement: Movement::LineEnd,
                    extend,
                } if e.preedit().is_none() => {
                    let y = e.caret_rect()?.y;
                    if let Some(line) = e
                        .layout()
                        .lines()
                        .iter()
                        .find(|l| (l.bounds.y - y).abs() < 1.)
                    {
                        let end = line.range.end;
                        let at = if e.text()[line.range.clone()].ends_with('\n') {
                            end - 1
                        } else {
                            end
                        };
                        e.set_caret(at, Affinity::Upstream, extend)?;
                    }
                }
                Move { movement, extend } => e.move_caret(movement, extend)?,
                Delete { backward, word } => {
                    if word && e.selection().is_empty() {
                        e.move_caret(
                            if backward {
                                Movement::WordLeft
                            } else {
                                Movement::WordRight
                            },
                            true,
                        )?;
                    }
                    if backward {
                        e.backspace()?;
                    } else {
                        e.delete()?;
                    }
                }
                Undo => {
                    e.undo()?;
                }
                Redo => {
                    e.redo()?;
                }
                Cancel => e.cancel_preedit()?,
                Insert(text) => e.insert(&plain(text))?,
                _ => {}
            }
            Ok(())
        });
    }
    fn request(&self, cx: &mut Input<'_>, request: Request) {
        match request {
            Request::CutAccepted => self.edit(cx, true, |e, _, _| e.cut().map(|_| ())),
            Request::Paste(text) => self.edit(cx, true, |e, _, _| e.paste(&plain(&text))),
            Request::SetText(text) | Request::Set(Value::Text(text)) => {
                self.edit(cx, true, |e, _, _| {
                    e.replace_range(0..e.text().len(), &plain(&text))
                })
            }
            Request::SetSelection(r) => self.edit(cx, false, |e, _, _| {
                e.set_selection(
                    Caret {
                        offset: r.start,
                        affinity: Affinity::Downstream,
                    },
                    Caret {
                        offset: r.end,
                        affinity: Affinity::Upstream,
                    },
                )
            }),
            _ => {}
        }
    }
    fn edit_ime(&self, cx: &mut Input<'_>, batch: &nk_wayland::ImeBatch) {
        let commit = batch.commit.as_deref().map(plain);
        self.edit(
            cx,
            commit.is_some() || batch.delete.is_some(),
            |e, finished, hide| editable::apply_ime(e, batch, commit.as_deref(), finished, hide),
        );
    }
    fn text_input(&self, cx: &Read<'_>) -> Option<nk_wayland::TextInput> {
        let s = cx.state?.downcast_ref::<State>()?;
        editable::text_input(s.editor.as_ref()?, origin(cx, s))
    }
    fn semantics(&self, cx: &Read<'_>, n: &mut nk_a11y::Node, _: &mut Vec<SemanticChild>) {
        let Some(s) = cx.state.and_then(|s| s.downcast_ref::<State>()) else {
            return;
        };
        let Some(e) = &s.editor else { return };
        n.role = nk_a11y::Role::TextInput;
        n.attributes.insert("multiline".into(), "true".into());
        n.actions = vec![
            nk_a11y::Action::Focus,
            nk_a11y::Action::SetText,
            nk_a11y::Action::SetSelection,
        ];
        // Layout during preedit includes uncommitted bytes. Readers see only the buffer.
        let lines = if e.preedit().is_some() {
            let mut start = 0;
            e.text()
                .split_inclusive('\n')
                .map(|line| {
                    let a = start;
                    start += line.len();
                    a..start
                })
                .collect()
        } else {
            e.layout().lines().iter().map(|l| l.range.clone()).collect()
        };
        n.text = Some(editable::text_info(e, origin(cx, s), lines));
    }
    fn glass(&self, cx: &Read<'_>) -> Glass {
        super::editable::chrome_glass(cx)
    }
    fn paint(&self, cx: &mut Paint<'_>, phase: PaintPhase) {
        if phase != PaintPhase::Under {
            return;
        }
        let Some(s) = cx.state.and_then(|s| s.downcast_ref::<State>()) else {
            return;
        };
        let Some(e) = &s.editor else { return };
        editable::chrome_with_radius(
            cx,
            self.corner()
                .of(cx.rect[2], cx.rect[3], &cx.look.tokens.radii),
        );
        let Some(clip) = editable::intersection(viewport(&cx.read), cx.visible) else {
            return;
        };
        let xy = origin(&cx.read, s);
        let t = &cx.look.tokens.entry;
        let ink = cx.ink(if cx.interaction.enabled {
            t.text
        } else {
            cx.look.tokens.look.disabled
        });
        let focus = cx.read.focused || cx.interaction.focus_ring;
        cx.canvas.clip(rect(&clip));
        let layout = e.layout();
        let visible = |r: nk_text::Rect| {
            r.y + xy.1 + r.height >= clip[1] as f32 && r.y + xy.1 <= (clip[1] + clip[3]) as f32
        };
        let runs = layout.glyph_runs();
        let lines = layout.lines();
        let start = lines.partition_point(|l| l.bounds.y + l.bounds.height + xy.1 < clip[1] as f32);
        let first = runs.partition_point(|r| r.line < start);
        let shown = &runs[first..];
        for run in shown.iter().take_while(|r| visible(lines[r.line].bounds)) {
            let _ = cx.canvas.glyph_run(run, xy, ink);
        }
        if focus {
            for selection in e
                .selection_rects()
                .unwrap_or_default()
                .into_iter()
                .filter(|r| visible(*r))
            {
                let r = nk_render::offset(selection, xy);
                cx.canvas.rect(r, cx.ink(t.selection));
                cx.canvas.clip(r);
                for run in shown
                    .iter()
                    .take_while(|run| lines[run.line].bounds.y < selection.y + selection.height)
                {
                    let line = lines[run.line].bounds;
                    if line.y + line.height > selection.y {
                        let _ = cx.canvas.glyph_run(run, xy, cx.ink(t.selection_text));
                    }
                }
                cx.canvas.pop_clip();
            }
            if cx.caret
                && (!s.hide_caret || e.preedit().is_none())
                && let Ok(c) = e.caret_rect()
            {
                cx.canvas.caret(nk_render::offset(c, xy), ink);
            }
        }
        cx.canvas.pop_clip();
    }
}
