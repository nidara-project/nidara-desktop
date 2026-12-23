// SPDX-License-Identifier: LGPL-3.0-or-later
//! A colour chosen in the standard modal dialog (`Gtk.ColorDialog`): the kit's colour editor,
//! the colour beside its `#rrggbb`, and Choose or Cancel. The caller hears every change as it
//! happens, so what the colour is for can show it while it is chosen.
use crate::system_words;
use nk_view::dialogs::{Dialog, DialogAnswer, DialogButton, DialogContent, DialogUpdate};
use nk_view::making::Make;
use nk_view::{
    Activated, Align, ColorEditor, ColorEditorLabels, Column, Entry, Hsv, Key, Node, Part, Radius,
    Row, Space, Value, Window, WindowContent,
};
use nk_view::{DialogHost, WindowDialog, WindowModel, window_dialog};

use nk_wayland::Surface;

/// Localizable strings for a colour dialog.
#[derive(Clone, Debug)]
pub struct ColorDialogLabels {
    pub title: String,
    pub close: String,
    pub cancel: String,
    pub choose: String,
    pub editor: ColorEditorLabels,
    /// What a reader calls the `#rrggbb` field.
    pub hex: String,
}
impl ColorDialogLabels {
    /// The desktop's own words, in the session's language.
    pub fn system() -> Self {
        let text = system_words();
        Self {
            title: text("dialogs.color", "Choose a Color"),
            close: text("settings.window.close", "Close"),
            cancel: text("settings.native.cancel", "Cancel"),
            choose: text("settings.native.select", "Select"),
            editor: ColorEditorLabels {
                area: text("settings.native.color.area", "Saturation and brightness"),
                saturation: text("settings.native.color.saturation", "Saturation"),
                brightness: text("settings.native.color.brightness", "Brightness"),
                hue: text("settings.native.color.hue", "Hue"),
            },
            hex: text("settings.native.color.hex", "Hex color"),
        }
    }
}
impl Default for ColorDialogLabels {
    fn default() -> Self {
        Self {
            title: "Choose a colour".into(),
            close: "Close".into(),
            cancel: "Cancel".into(),
            choose: "Choose".into(),
            editor: ColorEditorLabels::default(),
            hex: "Hex colour".into(),
        }
    }
}

/// Choose a colour, starting at `initial`.
#[must_use]
pub struct ColorDialog {
    initial: Hsv,
    labels: ColorDialogLabels,
}
impl ColorDialog {
    pub fn new(initial: Hsv) -> Self {
        Self {
            initial,
            labels: ColorDialogLabels::system(),
        }
    }
    pub fn labels(mut self, labels: ColorDialogLabels) -> Self {
        self.labels = labels;
        self
    }
    /// Return the colour on Choose; Cancel, Escape and closing the window return `None`.
    /// `changed` hears each colour as it is chosen (dragged, stepped or typed whole), for a
    /// preview; on `None` the caller puts back what it showed before.
    pub fn choose(
        self,
        host: &mut Window,
        window: &mut Surface,
        launcher: &Key,
        updates: impl FnMut() -> Result<DialogUpdate, String>,
        parent_page: impl FnMut(&Window) -> WindowContent,
        changed: impl FnMut(Hsv),
    ) -> Result<Option<Hsv>, String> {
        let mut draft = Draft::new(self, updates, changed);
        let spec = draft.dialog();
        let response = host.run_dialog(window, launcher, spec, &mut draft, parent_page)?;
        Ok(draft.answer(&response))
    }
    /// It, over a window of `nk::run_window`: return it from `WindowModel::dialog`. `launcher`
    /// is the control that asked. `answered` ends it, with the colour or, on Cancel, None.
    pub fn over<M: WindowModel>(
        self,
        launcher: impl Into<Key>,
        answered: impl FnOnce(&mut M, Option<Hsv>) + 'static,
    ) -> WindowDialog<M> {
        self.over_live(launcher, |_, _| {}, answered)
    }
    /// `over`, and `changed` hears each colour on the way, for the app to show it at once. On
    /// None the app puts back the one it had.
    pub fn over_live<M: WindowModel>(
        self,
        launcher: impl Into<Key>,
        mut changed: impl FnMut(&mut M, Hsv) + 'static,
        answered: impl FnOnce(&mut M, Option<Hsv>) + 'static,
    ) -> WindowDialog<M> {
        window_dialog(launcher, move |at: DialogHost<'_, M>| {
            let hear = |color| at.model.change(|m| changed(m, color));
            let (updates, page) = (at.updates, at.page);
            let color = self.choose(at.host, at.window, at.launcher, updates, page, hear)?;
            at.model.change(|m| answered(m, color));
            Ok(())
        })
    }
}

struct Draft<U, C> {
    color: Hsv,
    /// What the field shows: the colour's `#rrggbb`, or what is being typed into it.
    hex: String,
    labels: ColorDialogLabels,
    updates: U,
    changed: C,
}
impl<U, C: FnMut(Hsv)> Draft<U, C> {
    fn new(dialog: ColorDialog, updates: U, changed: C) -> Self {
        Self {
            color: dialog.initial,
            hex: dialog.initial.hex(),
            labels: dialog.labels,
            updates,
            changed,
        }
    }
    fn set(&mut self, color: Hsv) {
        if color != self.color {
            self.color = color;
            (self.changed)(color);
        }
    }
    fn dialog(&self) -> Dialog {
        Dialog {
            title: self.labels.title.clone(),
            close_label: self.labels.close.clone(),
            buttons: self.responses(),
        }
    }
    fn responses(&self) -> Vec<DialogButton> {
        vec![
            DialogButton::accept("choose", self.labels.choose.clone()),
            DialogButton::cancel("cancel", self.labels.cancel.clone()),
        ]
    }
    fn answer(&self, response: &DialogAnswer) -> Option<Hsv> {
        match response {
            DialogAnswer::Button(id) if id == "choose" => Some(self.color),
            _ => None,
        }
    }
    fn edit(&mut self, action: Activated) {
        match (action.action.as_str(), action.value) {
            ("color-edit", value) => {
                if let Some(color) = ColorEditor::apply(self.color, value.as_ref()) {
                    self.hex = color.hex();
                    self.set(color);
                }
            }
            ("color-hex", Some(Value::Text(text))) => {
                if let Some(color) = Hsv::from_hex(&text, self.color.h) {
                    self.set(color);
                }
                self.hex = text;
            }
            _ => {}
        }
    }
}

impl<U: FnMut() -> Result<DialogUpdate, String>, C: FnMut(Hsv)> DialogContent for Draft<U, C> {
    fn content(&mut self, host: &Window) -> Node {
        let look = host.look();
        let side = look.tokens.color.preview;
        let radius = look.tokens.radii.px(Radius::Sm);
        let [r, g, b] = self.color.rgb();
        let sample = Node::drawing(
            "color/sample",
            Part::Shape(nk_view::Shape::Fill {
                radius,
                ink: [r, g, b, 255],
            }),
        )
        .width(side)
        .height(side);
        let hex = Node::from(Entry::new(
            "color/hex",
            &self.labels.hex,
            "color-hex",
            &self.hex,
        ))
        .grow();
        let editor = ColorEditor::new("color/editor", "color-edit", self.color)
            .labels(self.labels.editor.clone());
        Column::new(
            "color",
            vec![
                editor.into(),
                Row::new("color/value", vec![sample, hex])
                    .gap(Space::S3)
                    .align(Align::Center)
                    .into(),
            ],
        )
        .gap(Space::S4)
        .into()
    }
    fn activated(&mut self, action: Activated) -> Result<(), String> {
        self.edit(action);
        Ok(())
    }
    fn buttons(&self) -> Option<Vec<DialogButton>> {
        Some(self.responses())
    }
    fn poll(&mut self) -> Result<DialogUpdate, String> {
        (self.updates)()
    }
}

#[cfg(test)]
#[test]
fn a_colour_dialog_previews_each_change_and_cancel_gives_nothing() {
    let initial = Hsv::from_rgb([0, 136, 255]);
    let mut heard = Vec::new();
    let mut draft = Draft::new(
        ColorDialog::new(initial),
        || Ok::<_, String>(DialogUpdate::default()),
        |c: Hsv| heard.push(c.hex()),
    );
    let act = |action: &str, value: Value| Activated {
        key: "color".into(),
        action: action.into(),
        value: Some(value),
    };
    // The hue slider, then the area: each heard, the field following.
    draft.edit(act("color-edit", Value::Number(0.)));
    draft.edit(act("color-edit", Value::Color(Hsv::new(123., 0.5, 0.5))));
    assert_eq!(draft.hex, "#804040");
    // Half a code is kept in the field and changes nothing; a whole one is the colour.
    draft.edit(act("color-hex", Value::Text("#12".into())));
    assert_eq!(
        (draft.hex.as_str(), draft.color.hex()),
        ("#12", "#804040".into())
    );
    draft.edit(act("color-hex", Value::Text("#F3BA4B".into())));
    assert!(draft.answer(&DialogAnswer::Cancel).is_none());
    let chosen = draft
        .answer(&DialogAnswer::Button("choose".into()))
        .unwrap();
    assert_eq!(chosen.hex(), "#f3ba4b");
    drop(draft);
    assert_eq!(heard, ["#ff0000", "#804040", "#f3ba4b"]);
}
