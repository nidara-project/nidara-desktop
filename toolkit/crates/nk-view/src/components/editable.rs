// SPDX-License-Identifier: LGPL-3.0-or-later
//! The retained single-line editor. Secrets remain in their existing owner-edited field.
use super::*;
use nk_text::{Affinity, Caret, Editor, Layout, Movement, Point};
use std::borrow::Cow;
use unicode_segmentation::UnicodeSegmentation;

/// A framed field's least width, in field heights: room for a few words even when it is
/// empty, so a field at the end of a row never folds to its padding.
pub(crate) const FIELD_LEAST: f64 = 5.;
/// The width a framed field takes where there is room and the app says none, in field
/// heights: a name, an address or a passphrase read without scrolling.
const FIELD_PREFERRED: f64 = 7.5;
pub(super) fn field_width(look: ComponentContext<'_>) -> f64 {
    look.tokens.entry.min_height * FIELD_PREFERRED
}
/// What a field shows while it is empty: dimmed, and disabled with its field.
pub(super) fn placeholder_ink(look: ComponentContext<'_>, enabled: bool) -> Color {
    if enabled {
        look.tokens.entry.dim
    } else {
        look.tokens.look.disabled
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct EditableField {
    pub text: String,
    pub placeholder: String,
    pub submit: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub style: Option<Box<nk_text::TextStyle>>,
    pub chrome: bool,
    pub escape_clears: bool,
    /// What is selected when the keyboard arrives at it; all of it without this.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub selecting: Option<std::ops::Range<usize>>,
    /// A number field's input (`NumberField`): its text is a number in a range.
    #[serde(default)]
    pub number: Option<NumberSpec>,
    /// A combo box's input (`ComboBox`): texts it offers in a list, opened by Down or its
    /// arrow, any of which it takes as its text; anything else may still be typed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub options: Option<Vec<String>>,
    /// The search glyph before the text, in this ink. It is part of the field: a press on it
    /// is a press at the text's start, and a selection may begin there.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub search_glyph: Option<crate::Ink>,
}

/// What a number field's input holds: a number from `min` to `max`, stepped by `step`, shown
/// with `digits` decimals (`Gtk.SpinButton`'s adjustment and digits).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct NumberSpec {
    pub min: f64,
    pub max: f64,
    pub step: f64,
    pub digits: u8,
    /// Between the units and the decimals, as it is shown: the person's (`,` or `.`).
    pub mark: char,
}
impl NumberSpec {
    pub fn clamp(&self, v: f64) -> f64 {
        v.clamp(self.min.min(self.max), self.max.max(self.min))
    }
    pub fn format(&self, v: f64) -> String {
        format!("{:.*}", self.digits as usize, v).replace('.', &self.mark.to_string())
    }
    /// The longest texts it may show, for the room it takes: its two ends, and one figure more
    /// for the caret. An end too far to be a real one (`f64::MAX`) asks no more than others.
    fn room(&self) -> Vec<String> {
        let far = 10f64.powi(9);
        [self.min, self.max]
            .map(|v| self.format(v.clamp(-far, far)) + "0")
            .to_vec()
    }
    /// The text as a number, read as typed: a sign, digits, one point or comma (a keypad's key
    /// is not always the person's mark). None for anything else, an empty field or a lone sign
    /// included.
    pub fn parse(&self, text: &str) -> Option<f64> {
        let t = &text.trim().replace(',', ".");
        let body = t.strip_prefix(['-', '+']).unwrap_or(t);
        if body.is_empty()
            || !body.chars().all(|c| c.is_ascii_digit() || c == '.')
            || body.matches('.').count() > 1
            || body == "."
        {
            return None;
        }
        t.parse::<f64>().ok().filter(|v| v.is_finite())
    }
    /// Whether `typed`, in place of the selection, leaves a number or the start of one: a sign
    /// only at its head, digits, and one point or comma.
    fn admits(e: &Editor, typed: &str) -> bool {
        let (text, over) = (e.text(), e.selection());
        let text = format!("{}{typed}{}", &text[..over.start], &text[over.end..]);
        let body = text.strip_prefix(['-', '+']).unwrap_or(&text);
        body.chars()
            .all(|c| c.is_ascii_digit() || matches!(c, '.' | ','))
            && body.matches(['.', ',']).count() <= 1
    }
}
impl EditableField {
    pub fn new(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            placeholder: String::new(),
            submit: None,
            style: None,
            chrome: true,
            escape_clears: false,
            selecting: None,
            number: None,
            options: None,
            search_glyph: None,
        }
    }
    pub(crate) fn node(
        self,
        key: impl Into<Key>,
        name: impl Into<String>,
        changed: impl Into<String>,
    ) -> Node {
        let key = key.into();
        let mut n = Node::control(
            key.clone(),
            name,
            changed,
            Node::spacer(format!("{}/body", key.0)),
        )
        .role(crate::Role::Field);
        if let Kind::Control(c) = &mut n.kind {
            c.part = Some(Box::new(Part::Editable(self)));
        }
        n
    }
    fn viewport(&self, cx: &Read<'_>) -> Rect {
        cx.part("viewport").map_or(cx.rect, |p| p.rect)
    }
    fn inset(&self, width: f64, text: f32) -> f32 {
        if self
            .style
            .as_ref()
            .is_some_and(|s| s.alignment == nk_text::Alignment::Center)
        {
            ((width as f32 - text) / 2.).max(0.)
        } else {
            0.
        }
    }
    fn origin(&self, cx: &Read<'_>, s: &State) -> (f32, f32) {
        let r = self.viewport(cx);
        let e = s.editor.as_ref().expect("prepared editor");
        (
            r[0] as f32 + self.inset(r[2], e.layout().measured_size().width) - s.scroll,
            (r[1] as f32) + (r[3] as f32 - e.layout().measured_size().height) / 2.,
        )
    }
    fn finish(&self, cx: &mut Input<'_>, before: Snapshot, result: Result<(), String>) {
        cx.effects.handled = true;
        let Some(s) = cx
            .state
            .as_deref_mut()
            .and_then(|s| s.downcast_mut::<State>())
        else {
            return;
        };
        if let Err(e) = result {
            eprintln!("single-line input rejected: {e}");
            return;
        }
        if let Some(e) = &s.editor {
            let after = Snapshot::of(e);
            if before != after {
                s.revision = s
                    .revision
                    .checked_add(1)
                    .expect("editor revision exhausted");
                cx.effects.redraw = true;
            }
            if before.text != after.text {
                if let Some(spec) = &self.number {
                    // A number is reported as it is clamped, and the app's echo of that value
                    // leaves the typed text alone ("1" on the way to "15", above a minimum of 5).
                    if let Some(v) = spec.parse(&after.text).map(|v| spec.clamp(v)) {
                        s.last = Some(v);
                        s.reported = Some(spec.format(v));
                        cx.effects.activate = true;
                        cx.effects.value = Some(Value::Number(v));
                    }
                } else {
                    s.reported = Some(after.text.clone());
                    cx.effects.activate = true;
                    cx.effects.value = Some(Value::Text(after.text));
                }
            }
        }
        self.arrange(cx);
    }
    fn edit(&self, cx: &mut Input<'_>, op: impl FnOnce(&mut State) -> Result<(), String>) {
        let Some(s) = cx
            .state
            .as_deref_mut()
            .and_then(|s| s.downcast_mut::<State>())
        else {
            return;
        };
        let Some(e) = &s.editor else { return };
        let before = Snapshot::of(e);
        let result = op(s);
        self.finish(cx, before, result);
    }
    /// A number field moves `by` steps from its number, within its range.
    fn step(&self, cx: &mut Input<'_>, by: f64) {
        let Some(spec) = self.number else { return };
        cx.effects.handled = true;
        self.edit(cx, |s| {
            let e = s.editor.as_mut().unwrap();
            let now = spec.parse(e.text()).or(s.last).unwrap_or(spec.min);
            let text = spec.format(spec.clamp(now + by * spec.step));
            if e.text() != text {
                e.cancel_preedit()?;
                e.replace_range(0..e.text().len(), &text)?;
            }
            Ok(())
        });
    }
    /// A combo box's list, opened by its host under the field: the texts it offers, the one
    /// it holds marked, as a drop-down's (VIEW.md §37).
    fn open(&self, cx: &mut Input<'_>) {
        let Some(read) = cx.context else { return };
        let read = Read {
            state: cx.state.as_deref(),
            ..read
        };
        if let Some(list) = self.list(&read) {
            cx.effects.host.push(HostRequest::OpenList {
                owner: read.key.clone(),
                list: Box::new(list),
            });
            cx.effects.handled = true;
        }
    }
    fn options_list(&self, cx: &Read<'_>) -> Option<ListSpec> {
        let options = self.options.as_ref().filter(|o| !o.is_empty())?;
        let text = cx
            .state
            .and_then(|s| s.downcast_ref::<State>())
            .and_then(|s| s.editor.as_ref())
            .map(|e| e.text().to_owned())
            .unwrap_or_else(|| self.text.clone());
        let selected = options.iter().position(|o| *o == text);
        Some(super::dropdown::options_list(
            cx.look,
            options,
            &[],
            selected,
            |n| Some(n) == selected,
        ))
    }
    /// A number field set to `v`, within its range.
    fn set_number(&self, cx: &mut Input<'_>, v: f64) {
        let Some(spec) = self.number else { return };
        if !v.is_finite() {
            return;
        }
        self.edit(cx, |s| {
            let e = s.editor.as_mut().unwrap();
            let text = spec.format(spec.clamp(v));
            if e.text() != text {
                e.cancel_preedit()?;
                e.replace_range(0..e.text().len(), &text)?;
            }
            Ok(())
        });
    }
}
#[derive(Default)]
struct State {
    editor: Option<Editor>,
    placeholder: Option<Layout>,
    style: Option<nk_text::TextStyle>,
    reported: Option<String>,
    revision: u64,
    scroll: f32,
    dragging: bool,
    hide_preedit_caret: bool,
    finished_composition: bool,
    /// A number field's last number: what it shows again when left with text that is none.
    last: Option<f64>,
    /// A combo box's list is open.
    expanded: bool,
}
#[cfg(feature = "ime-gates")]
pub(crate) fn probe_editor(state: &dyn std::any::Any) -> Option<&Editor> {
    state.downcast_ref::<State>()?.editor.as_ref()
}

#[derive(PartialEq)]
struct Snapshot {
    text: String,
    caret: Caret,
    anchor: Caret,
    preedit: Option<nk_text::Preedit>,
}
impl Snapshot {
    fn of(e: &Editor) -> Self {
        Self {
            text: e.text().into(),
            caret: e.caret(),
            anchor: e.anchor(),
            preedit: e.preedit().cloned(),
        }
    }
}
fn single_line(text: &str) -> Result<(), String> {
    if text
        .chars()
        .any(|c| c.is_control() || matches!(c, '\u{2028}' | '\u{2029}'))
    {
        Err("one line without control characters required".into())
    } else {
        Ok(())
    }
}
/// External single-line data keeps content, folding logical breaks rather than refusing it.
/// CRLF is one break; remove exactly one final break, preserving ordinary whitespace.
pub(super) fn normalize_single_line(text: &str) -> Cow<'_, str> {
    if single_line(text).is_ok() {
        return Cow::Borrowed(text);
    }
    let text = text
        .strip_suffix("\r\n")
        .or_else(|| text.strip_suffix(['\n', '\r', '\u{85}', '\u{2028}', '\u{2029}']))
        .unwrap_or(text);
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\r' => {
                if chars.peek() == Some(&'\n') {
                    chars.next();
                }
                out.push(' ');
            }
            '\n' | '\u{85}' | '\u{2028}' | '\u{2029}' | '\t' => out.push(' '),
            c if c.is_control() => {}
            c => out.push(c),
        }
    }
    Cow::Owned(out)
}
pub(super) const FORM_CORNER: Corner = Corner::Token(crate::Radius::Sm);

/// Compound fields own one outline around the editor and its buttons. A public
/// bare editor can have any key. Only an enclosing field may lend it a frame.
pub(super) fn field_outline(cx: &Read<'_>, bare: bool) -> FocusOutline {
    if bare && let Some(me) = cx.placed.iter().find(|p| &p.key == cx.key) {
        let mut ancestors = std::iter::successors(me.parent, |&i| cx.placed[i].parent);
        if let Some((owner, part)) = ancestors.find_map(|i| {
            let p = &cx.placed[i];
            p.part().map(|part| (p, part))
        }) && let Some(mut radius) = part.component().editor_radius(cx.look, owner.rect)
        {
            // Glass owns its shape, including the lock screen's submit capsule.
            if let Some(pane) = owner.pane.map(|i| &cx.placed[i])
                && pane.rect == owner.rect
                && let crate::What::Pane(shape) = pane.what
            {
                radius = shape.of(owner.rect[2], owner.rect[3], &cx.look.tokens.radii);
            }
            return FocusOutline::rounded(owner.rect, radius);
        }
    }
    FocusOutline::rounded(cx.rect, form_radius(cx.look, cx.rect))
}

pub(super) fn form_radius(look: ComponentContext<'_>, bounds: Rect) -> f64 {
    FORM_CORNER.of(bounds[2], bounds[3], &look.tokens.radii)
}

impl Component for EditableField {
    fn corner(&self) -> Corner {
        FORM_CORNER
    }
    fn focus_outline(&self, cx: &Read<'_>) -> Option<FocusOutline> {
        Some(field_outline(cx, !self.chrome))
    }
    fn state(&self) -> Option<Box<dyn Any>> {
        Some(Box::<State>::default())
    }
    fn prepare(&self, cx: &mut Prepare<'_>) -> Result<(), String> {
        let text = normalize_single_line(&self.text);
        let placeholder = normalize_single_line(&self.placeholder);
        let s = cx
            .state
            .as_deref_mut()
            .and_then(|s| s.downcast_mut::<State>())
            .ok_or("missing editor state")?;
        let mut style = self.style.as_deref().cloned().unwrap_or_else(|| {
            cx.look
                .types
                .style(crate::Type::Body, crate::Weight::Regular)
        });
        style.alignment = nk_text::Alignment::Left;
        if s.editor.is_none() {
            s.editor = Some(Editor::new(
                cx.text.fork()?,
                &text,
                style.clone(),
                f32::MAX,
            )?);
        }
        let e = s.editor.as_mut().unwrap();
        if let Some(spec) = &self.number
            && s.reported.as_deref() != Some(text.as_ref())
        {
            s.last = spec.parse(&text).map(|v| spec.clamp(v)).or(s.last);
        }
        if e.text() == text {
            // The model has acknowledged the edit. A later occurrence of this value is
            // a fresh model replacement, not an indefinitely replayable echo.
            s.reported = None;
        } else if s.reported.as_deref() != Some(text.as_ref()) {
            e.cancel_preedit()?;
            e.replace_range(0..e.text().len(), &text)?;
            s.reported = None;
            s.finished_composition = false;
            s.hide_preedit_caret = false;
            s.revision = s
                .revision
                .checked_add(1)
                .expect("editor revision exhausted");
        }
        if s.style.as_ref() != Some(&style) {
            e.set_style(style.clone())?;
            s.style = Some(style.clone());
            s.revision = s
                .revision
                .checked_add(1)
                .expect("editor revision exhausted");
        }
        if s.placeholder
            .as_ref()
            .is_none_or(|p| p.text() != placeholder || p.style() != &style)
        {
            s.placeholder = Some(cx.text.layout(&placeholder, &style, f32::MAX)?);
        }
        Ok(())
    }
    fn body(&self, cx: &Build<'_>) -> Node {
        let h = cx
            .state
            .and_then(|s| s.downcast_ref::<State>())
            .and_then(|s| s.editor.as_ref())
            .map_or(0., |e| e.layout().measured_size().height as f64);
        // A number's field is as wide as its numbers, unless it is given a width.
        let room = self.number.map(|spec| {
            let style = self.style.as_deref().cloned().unwrap_or_else(|| {
                cx.look
                    .types
                    .style(crate::Type::Body, crate::Weight::Regular)
            });
            Node::text(cx.key("room"), "", style)
                .room(spec.room())
                .lines(1)
        });
        let viewport = Node::row(cx.key("viewport"), room.into_iter().collect())
            .height(h)
            .down(crate::Align::Center);
        if self.chrome {
            let s = &cx.look.tokens.entry;
            viewport.margin_px(s.border, s.padding_x + s.border)
        } else if let Some(ink) = self.search_glyph {
            let s = &cx.look.tokens.entry;
            Node::row(
                cx.key("searching"),
                vec![
                    Node::row(cx.key("start"), vec![]).width(s.padding_x),
                    Node::icon(cx.key("icon"), s.icon.clone(), s.icon_size).ink(ink),
                    Node::row(cx.key("icon-gap"), vec![]).width(s.icon_gap),
                    viewport.grow(),
                ],
            )
            .align(crate::Align::Center)
        } else {
            viewport
        }
    }
    fn preferred_width(&self, look: ComponentContext<'_>) -> f64 {
        if self.chrome { field_width(look) } else { 0. }
    }
    fn frame(&self, look: ComponentContext<'_>) -> FrameSpec {
        let s = &look.tokens.entry;
        FrameSpec {
            least: (
                if self.chrome {
                    s.min_height * FIELD_LEAST
                } else {
                    0.
                },
                if self.chrome {
                    s.min_height
                } else {
                    (s.min_height - 2. * s.border).max(0.)
                },
            ),
        }
    }
    fn arrange(&self, cx: &mut Input<'_>) {
        let Some(read) = cx.context else { return };
        let width = self.viewport(&read)[2] as f32;
        let Some(s) = cx
            .state
            .as_deref_mut()
            .and_then(|s| s.downcast_mut::<State>())
        else {
            return;
        };
        let Some(e) = &s.editor else { return };
        let Ok(caret) = e.caret_rect() else { return };
        let before = s.scroll;
        if self.inset(width as f64, e.layout().measured_size().width) > 0. {
            s.scroll = 0.;
        } else if caret.x < s.scroll {
            s.scroll = caret.x;
        }
        if caret.x + caret.width > s.scroll + width {
            s.scroll = caret.x + caret.width - width;
        }
        s.scroll = s.scroll.max(0.);
        cx.effects.redraw |= before != s.scroll;
    }
    fn revision(&self, state: Option<&dyn Any>) -> Option<u64> {
        Some(state?.downcast_ref::<State>()?.revision)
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
    fn cancel(&self, state: Option<&mut dyn Any>) {
        if let Some(s) = state.and_then(|s| s.downcast_mut::<State>()) {
            s.dragging = false;
            s.finished_composition = false;
            if let Some(e) = &mut s.editor {
                let _ = e.cancel_preedit();
            }
            s.revision = s
                .revision
                .checked_add(1)
                .expect("editor revision exhausted");
        }
    }
    fn blur(&self, mut state: Option<&mut dyn Any>) {
        self.cancel(state.as_deref_mut());
        // Left with text that is no number, or out of range, a number field shows its number
        // again: the one it last reported.
        if let Some(spec) = &self.number
            && let Some(s) = state.and_then(|s| s.downcast_mut::<State>())
            && let Some(v) = s.last
            && let Some(e) = &mut s.editor
        {
            let text = spec.format(v);
            if e.text() != text && e.replace_range(0..e.text().len(), &text).is_ok() {
                s.revision = s
                    .revision
                    .checked_add(1)
                    .expect("editor revision exhausted");
            }
        }
    }
    fn press(&self, cx: &mut Input<'_>, at: (f64, f64)) {
        self.press_with_modifiers(cx, at, Default::default());
    }
    /// A press puts the cursor there, with Shift it carries the selection there, twice it
    /// takes the word and three times the whole line, as GTK's entries.
    fn press_with_modifiers(
        &self,
        cx: &mut Input<'_>,
        at: (f64, f64),
        modifiers: nk_wayland::PointerModifiers,
    ) {
        let Some(read) = cx.context else { return };
        let Some(s) = cx.state.as_deref().and_then(|s| s.downcast_ref::<State>()) else {
            return;
        };
        let xy = self.origin(&read, s);
        let point = Point {
            x: at.0 as f32 - xy.0,
            y: at.1 as f32 - xy.1,
        };
        let clicks = read.clicks;
        self.edit(cx, |s| {
            let e = s.editor.as_mut().unwrap();
            s.dragging = true;
            s.finished_composition = false;
            if clicks > 2 {
                e.set_selection(
                    Caret::default(),
                    Caret {
                        offset: e.text().len(),
                        affinity: Affinity::Upstream,
                    },
                )
            } else if clicks == 2 {
                e.select_word_at(point)
            } else {
                let c = e.layout().hit_test(point)?;
                e.set_caret(c.offset, c.affinity, modifiers.shift)
            }
        });
        cx.effects.capture = Capture::Take;
        cx.effects.focus = true;
    }
    fn drag(&self, cx: &mut Input<'_>, at: (f64, f64)) {
        let Some(read) = cx.context else { return };
        let Some(s) = cx.state.as_deref().and_then(|s| s.downcast_ref::<State>()) else {
            return;
        };
        if !s.dragging {
            return;
        }
        let xy = self.origin(&read, s);
        let point = Point {
            x: at.0 as f32 - xy.0,
            y: at.1 as f32 - xy.1,
        };
        self.edit(cx, |s| {
            let e = s.editor.as_mut().unwrap();
            let c = e.layout().hit_test(point)?;
            e.set_caret(c.offset, c.affinity, true)
        });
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
    fn key(&self, cx: &mut Input<'_>, key: crate::KeyInput) {
        use crate::KeyInput::*;
        if key == Activate {
            cx.effects.handled = true;
        }
        // Down opens a combo box's list, as it opens a drop-down's.
        if self.options.is_some() && key == Down {
            cx.effects.keyboard_focus = true;
            self.open(cx);
            return;
        }
        if let Some(spec) = self.number {
            let page = 10.;
            match key {
                Up => self.step(cx, 1.),
                Down => self.step(cx, -1.),
                PageUp => self.step(cx, page),
                PageDown => self.step(cx, -page),
                Home => {
                    cx.effects.handled = true;
                    self.set_number(cx, spec.min)
                }
                End => {
                    cx.effects.handled = true;
                    self.set_number(cx, spec.max)
                }
                _ => return,
            }
            cx.effects.keyboard_focus = true;
        }
    }
    fn enter(&self, cx: &mut Input<'_>) {
        let Some(s) = cx.state.as_deref().and_then(|s| s.downcast_ref::<State>()) else {
            return;
        };
        let Some(e) = &s.editor else { return };
        if e.preedit().is_some() || s.finished_composition {
            cx.effects.handled = true;
        } else if let Some(action) = &self.submit {
            cx.effects.handled = true;
            cx.effects.activate = true;
            cx.effects.action = Some(action.clone());
            cx.effects.value = Some(Value::Text(e.text().into()));
        }
    }
    fn edit_behavior(&self) -> Option<Edit> {
        Some(Edit::Text)
    }
    fn arrive(&self, cx: &mut Input<'_>) {
        let state = cx.state.as_deref().and_then(|s| s.downcast_ref::<State>());
        let Some(e) = state.and_then(|s| s.editor.as_ref()) else {
            return;
        };
        let part = self
            .selecting
            .clone()
            .filter(|r| e.text().get(r.clone()).is_some());
        let Some(part) = part else {
            return self.edit_command(cx, EditCommand::SelectAll);
        };
        self.edit(cx, |s| {
            let caret = |offset, affinity| Caret { offset, affinity };
            s.editor.as_mut().unwrap().set_selection(
                caret(part.start, Affinity::Downstream),
                caret(part.end, Affinity::Upstream),
            )
        });
    }
    fn edit_command(&self, cx: &mut Input<'_>, command: EditCommand<'_>) {
        use EditCommand::*;

        let Some(s) = cx.state.as_deref().and_then(|s| s.downcast_ref::<State>()) else {
            return;
        };
        let Some(e) = &s.editor else { return };
        match command {
            Copy | Cut if e.selection().is_empty() => {
                cx.effects.handled = true;
                return;
            }
            Copy => {
                cx.effects.handled = true;
                cx.effects.host.push(HostRequest::Copy {
                    text: e.selected_text().to_owned(),
                });
                return;
            }
            Paste | Cut => {
                cx.effects.handled = true;
                if let Some(read) = cx.context {
                    let cut = matches!(command, Cut).then(|| e.selected_text().to_owned());
                    let s = cx
                        .state
                        .as_deref_mut()
                        .and_then(|s| s.downcast_mut::<State>())
                        .unwrap();
                    s.revision = s
                        .revision
                        .checked_add(1)
                        .expect("editor revision exhausted");
                    let target = read.reply_target(self.type_id(), s.revision);
                    cx.effects.host.push(match cut {
                        Some(text) => HostRequest::Cut { text, target },
                        None => HostRequest::Paste { target },
                    });
                }
                return;
            }
            Submit => {
                cx.effects.handled = true;
                if let Some(action) = &self.submit {
                    cx.effects.activate = true;
                    cx.effects.action = Some(action.clone());
                    cx.effects.value = Some(Value::Text(e.text().into()));
                }
                return;
            }
            Insert(text) if self.number.is_some() && !NumberSpec::admits(e, text) => {
                cx.effects.handled = true;
                return;
            }
            Cancel
                if e.preedit().is_none()
                    && !s.finished_composition
                    && (!self.escape_clears || e.text().is_empty()) =>
            {
                return;
            }
            _ => {}
        }
        self.edit(cx, |s| {
            let finished = std::mem::take(&mut s.finished_composition);
            let e = s.editor.as_mut().unwrap();
            match command {
                SelectAll => e.set_selection(
                    Caret::default(),
                    Caret {
                        offset: e.text().len(),
                        affinity: Affinity::Upstream,
                    },
                )?,
                Move { movement, extend } => e.move_caret(movement, extend)?,
                Delete { backward, word } => {
                    if word && e.selection().is_empty() {
                        let movement = if backward {
                            Movement::WordLeft
                        } else {
                            Movement::WordRight
                        };
                        e.move_caret(movement, true)?;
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
                Cancel if finished => {}
                Cancel if e.preedit().is_some() => e.cancel_preedit()?,
                Cancel => e.replace_range(0..e.text().len(), "")?,
                Insert(text) => {
                    single_line(text)?;
                    e.insert(text)?;
                }
                _ => {}
            }
            Ok(())
        });
    }
    fn list(&self, cx: &Read<'_>) -> Option<ListSpec> {
        self.options_list(cx)
    }
    fn request(&self, cx: &mut Input<'_>, request: Request) {
        match request {
            Request::CutAccepted => self.edit(cx, |s| s.editor.as_mut().unwrap().cut().map(|_| ())),
            Request::Paste(text) if self.number.is_some() => self.edit(cx, |s| {
                let e = s.editor.as_mut().unwrap();
                if NumberSpec::admits(e, text.trim()) {
                    e.paste(text.trim())?;
                }
                Ok(())
            }),
            Request::Set(Value::Number(v)) => self.set_number(cx, v),
            Request::Step(by) => self.step(cx, by as f64),
            Request::Activate if self.options.is_some() => self.open(cx),
            Request::Expanded(on) => {
                if let Some(s) = cx
                    .state
                    .as_deref_mut()
                    .and_then(|s| s.downcast_mut::<State>())
                {
                    s.expanded = on;
                }
                cx.effects.handled = true;
            }
            Request::Set(Value::Index(n)) => {
                let Some(text) = self.options.as_ref().and_then(|o| o.get(n)).cloned() else {
                    return;
                };
                self.edit(cx, |s| {
                    let e = s.editor.as_mut().unwrap();
                    if e.text() == text {
                        return Ok(());
                    }
                    e.cancel_preedit()?;
                    e.replace_range(0..e.text().len(), &text)
                })
            }
            Request::Paste(text) => self.edit(cx, |s| {
                s.editor
                    .as_mut()
                    .unwrap()
                    .paste(&normalize_single_line(&text))
            }),
            Request::SetText(text) | Request::Set(Value::Text(text)) => self.edit(cx, |s| {
                let text = normalize_single_line(&text);
                let e = s.editor.as_mut().unwrap();
                if e.text() == text {
                    return Ok(());
                }
                e.replace_range(0..e.text().len(), &text)
            }),
            Request::SetSelection(range) => self.edit(cx, |s| {
                s.editor.as_mut().unwrap().set_selection(
                    Caret {
                        offset: range.start,
                        affinity: Affinity::Downstream,
                    },
                    Caret {
                        offset: range.end,
                        affinity: Affinity::Upstream,
                    },
                )
            }),
            _ => {}
        }
    }
    fn edit_ime(&self, cx: &mut Input<'_>, batch: &nk_wayland::ImeBatch) {
        // A number takes only what may be typed into it, and no composition.
        let state = cx.state.as_deref().and_then(|s| s.downcast_ref::<State>());
        let editor = state.and_then(|s| s.editor.as_ref());
        if self.number.is_some()
            && (batch.preedit.as_ref().is_some_and(|p| !p.0.is_empty())
                || batch
                    .commit
                    .as_deref()
                    .is_some_and(|t| editor.is_none_or(|e| !NumberSpec::admits(e, t))))
        {
            cx.effects.handled = true;
            return;
        }
        self.edit(cx, |s| {
            let commit = batch.commit.as_deref().map(normalize_single_line);
            if let Some((text, _, _)) = &batch.preedit {
                single_line(text)?;
            }
            let e = s.editor.as_mut().unwrap();
            apply_ime(
                e,
                batch,
                commit.as_deref(),
                &mut s.finished_composition,
                &mut s.hide_preedit_caret,
            )
        });
    }
    fn text_input(&self, cx: &Read<'_>) -> Option<nk_wayland::TextInput> {
        let s = cx.state?.downcast_ref::<State>()?;
        let e = s.editor.as_ref()?;
        text_input(e, self.origin(cx, s))
    }
    fn semantics(&self, cx: &Read<'_>, n: &mut nk_a11y::Node, children: &mut Vec<SemanticChild>) {
        let Some(s) = cx.state.and_then(|s| s.downcast_ref::<State>()) else {
            return;
        };
        let Some(e) = &s.editor else { return };
        n.role = nk_a11y::Role::TextInput;
        // A combo box's input: a text that opens a list of the texts it offers, each an
        // option a reader may choose, the one it holds selected (GTK's combo box with an entry).
        if let Some(options) = &self.options {
            n.states.expandable = true;
            n.states.expanded = s.expanded;
            for (index, name) in options.iter().enumerate() {
                let mut node = nk_a11y::Node::new(0, nk_a11y::Role::Option, name.clone());
                node.states.selected = e.text() == name;
                node.states.disabled = !cx.interaction.enabled;
                node.states.offscreen = true;
                node.actions = vec![nk_a11y::Action::Activate];
                children.push(SemanticChild {
                    key: cx.key(&format!("option/{index}")),
                    node,
                    value: Some(Value::Index(index)),
                    children: vec![],
                });
            }
        }
        n.description = normalize_single_line(&self.placeholder).into_owned();
        n.actions = vec![
            nk_a11y::Action::Focus,
            nk_a11y::Action::SetText,
            nk_a11y::Action::SetSelection,
        ];
        // A number field is a spin button: its text, and its number in its range.
        if let Some(spec) = &self.number {
            n.role = nk_a11y::Role::SpinButton;
            n.actions.push(nk_a11y::Action::SetValue);
            let current = spec.parse(e.text()).map(|v| spec.clamp(v)).or(s.last);
            n.value = Some(nk_a11y::ValueInfo {
                min: spec.min,
                max: spec.max,
                current: current.unwrap_or(spec.min),
                step: spec.step,
                text: e.text().into(),
            });
        }
        n.text = Some(text_info(
            e,
            self.origin(cx, s),
            std::iter::once(0..e.text().len()).collect(),
        ));
    }
    fn glass(&self, cx: &Read<'_>) -> Glass {
        if !self.chrome {
            return Glass::default();
        }
        chrome_glass(cx)
    }
    fn paint(&self, cx: &mut Paint<'_>, phase: PaintPhase) {
        if phase != PaintPhase::Under {
            return;
        }
        let Some(s) = cx.state.and_then(|s| s.downcast_ref::<State>()) else {
            return;
        };
        let Some(e) = &s.editor else { return };
        let t = &cx.look.tokens.entry;
        let focus = cx.read.focused || cx.interaction.focus_ring;
        let color = if cx.interaction.enabled {
            t.text
        } else {
            cx.look.tokens.look.disabled
        };
        if self.chrome {
            chrome(cx);
        }
        let viewport = self.viewport(&cx.read);
        let Some(clip) = intersection(viewport, cx.visible) else {
            return;
        };
        let xy = self.origin(&cx.read, s);
        cx.canvas.clip(rect(&clip));
        if e.display_text().is_empty() {
            if let Some(p) = &s.placeholder {
                let _ = cx.canvas.layout(
                    p,
                    (
                        viewport[0] as f32 + self.inset(viewport[2], p.measured_size().width),
                        xy.1,
                    ),
                    cx.ink(placeholder_ink(cx.look, cx.interaction.enabled)),
                );
            }
        } else {
            let _ = cx.canvas.layout(e.layout(), xy, cx.ink(color));
        }
        if focus {
            for r in e.selection_rects().unwrap_or_default() {
                let r = nk_render::offset(r, xy);
                cx.canvas.rect(r, cx.ink(t.selection));
                cx.canvas.clip(r);
                let _ = cx.canvas.layout(e.layout(), xy, cx.ink(t.selection_text));
                cx.canvas.pop_clip();
            }
            if cx.caret
                && (!s.hide_preedit_caret || e.preedit().is_none())
                && let Ok(r) = e.caret_rect()
            {
                cx.canvas.caret(nk_render::offset(r, xy), cx.ink(color));
            }
        }
        cx.canvas.pop_clip();
    }
}
pub(super) fn chrome(cx: &mut Paint<'_>) {
    chrome_with_radius(cx, form_radius(cx.look, cx.rect));
}
pub(super) fn chrome_with_radius(cx: &mut Paint<'_>, radius: f64) {
    // A field that is glass itself (`Node::glass`) has the glass for its fill and border.
    if cx.read.is_glass() {
        return;
    }
    let over_glass = cx.read.over_glass();
    let t = &cx.look.tokens.entry;
    let r = cx.rect;
    if !over_glass {
        cx.canvas
            .rounded_rect(rect(&r), radius, cx.ink(t.background));
    }
    cx.canvas
        .rounded_ring(rect(&r), radius, t.border, cx.ink(t.border_color));
}
/// A field's ground on glass: a part of that glass in its colour, asked of Hyalo.
pub(super) fn chrome_glass(cx: &Read<'_>) -> Glass {
    if cx.is_glass() || !cx.over_glass() {
        return Glass::default();
    }
    super::menu_row::filled(3, cx.look.tokens.entry.background)
}
pub(super) fn intersection(a: Rect, b: Rect) -> Option<Rect> {
    let (x, y) = (a[0].max(b[0]), a[1].max(b[1]));
    let (w, h) = (
        (a[0] + a[2]).min(b[0] + b[2]) - x,
        (a[1] + a[3]).min(b[1] + b[3]) - y,
    );
    (w > 0. && h > 0.).then_some([x, y, w, h])
}

// Both plain-text editors use committed UTF-8 byte offsets. The caller applies
// its own line-break policy before handing a batch to the editor.
pub(super) fn apply_ime(
    e: &mut Editor,
    batch: &nk_wayland::ImeBatch,
    commit: Option<&str>,
    finished: &mut bool,
    hide_caret: &mut bool,
) -> Result<(), String> {
    let selected = e.selection();
    let deletion = if let Some((before, after)) = batch.delete {
        let start = selected
            .start
            .checked_sub(before as usize)
            .ok_or("IME delete before document")?;
        let end = selected
            .end
            .checked_add(after as usize)
            .ok_or("IME delete overflow")?;
        if end > e.text().len()
            || !e.text().is_char_boundary(start)
            || !e.text().is_char_boundary(end)
        {
            return Err("IME deletion splits UTF-8 or exceeds document".into());
        }
        Some(start..end)
    } else {
        None
    };
    let was = e.preedit().is_some();
    e.cancel_preedit()?;
    if let Some(text) = commit {
        e.replace_range(deletion.unwrap_or(selected), text)?;
    } else if let Some(range) = deletion {
        let kept = e.selected_text().to_owned();
        let start = range.start;
        e.replace_range(range, &kept)?;
        e.set_selection(
            Caret {
                offset: start,
                affinity: Affinity::Downstream,
            },
            Caret {
                offset: start + kept.len(),
                affinity: Affinity::Upstream,
            },
        )?;
    }
    if was && batch.preedit.as_ref().is_none_or(|p| p.0.is_empty()) {
        *finished = true;
    }
    *hide_caret = false;
    if let Some((text, begin, _)) = &batch.preedit
        && !text.is_empty()
    {
        let caret = nk_text::grapheme_boundaries(text)
            .into_iter()
            .take_while(|p| *p <= (*begin).max(0) as usize)
            .last()
            .unwrap_or(0);
        *finished = false;
        e.set_preedit(e.selection(), text, caret)?;
        *hide_caret = *begin < 0;
    }
    Ok(())
}

pub(super) fn text_input(e: &Editor, xy: (f32, f32)) -> Option<nk_wayland::TextInput> {
    let r = e.caret_rect().ok()?;
    Some(nk_wayland::TextInput {
        focused: true,
        password: false,
        text: e.text().into(),
        cursor: e.caret().offset,
        anchor: e.anchor().offset,
        rect: [
            (xy.0 + r.x).floor() as i32,
            (xy.1 + r.y).floor() as i32,
            r.width.ceil().max(1.) as i32,
            r.height.ceil() as i32,
        ],
    })
}

pub(super) fn text_info(
    e: &Editor,
    xy: (f32, f32),
    lines: Vec<std::ops::Range<usize>>,
) -> nk_a11y::TextInfo {
    let bounds = |r: nk_text::Rect| nk_a11y::Bounds {
        x: (xy.0 + r.x) as f64,
        y: (xy.1 + r.y) as f64,
        width: r.width as f64,
        height: r.height as f64,
    };
    nk_a11y::TextInfo {
        text: e.text().into(),
        caret: e.caret().offset,
        anchor: e.anchor().offset,
        words: e
            .text()
            .unicode_word_indices()
            .map(|(i, w)| i..i + w.len())
            .collect(),
        lines,
        geometry: e.preedit().is_none().then(|| nk_a11y::TextGeometry {
            spans: e
                .layout()
                .cluster_boxes()
                .iter()
                .map(|b| nk_a11y::TextSpan {
                    range: b.range.clone(),
                    bounds: bounds(b.bounds),
                    caret: bounds(b.caret),
                })
                .collect(),
            end_caret: bounds(
                e.layout()
                    .caret_rect(e.text().len(), Affinity::Upstream)
                    .expect("document end"),
            ),
        }),
    }
}
