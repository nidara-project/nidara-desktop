// SPDX-License-Identifier: LGPL-3.0-or-later
//! A window that opens, edits and saves files (`nk::assemblies::Document`), as an app writes it;
//! `nidara-new-app --shape document` starts from the same code.
use nk::assemblies::{Alert, DialogAnswer, Document};
use nk::prelude::*;
use nk::{
    Activated, ActivationRequest, CloseRequest, FileAnswer, FileQuestion, Key, Node, Padding,
    Space, Window, WindowModel, WindowOptions, WindowShortcut, WindowStyle,
};

nk::actions! {
    enum Do {
        New = "new",
        Open = "open",
        Save = "save",
        SaveAs = "save-as",
        Edit = "edit",
    }
}

/// The document's file and its text. `Document` asks before anything is lost; for a format of
/// your own, implement `nk::assemblies::DocumentContent` for what holds it.
struct Sample {
    document: Document,
    text: String,
}

impl Sample {
    fn new() -> Self {
        let document = Document::new()
            .extension("txt")
            .types("Text files", ["text/plain"]);
        let text = String::new();
        Self { document, text }
    }
}

impl WindowModel for Sample {
    fn configure_window(&self, window: Window) -> Window {
        // The text is as tall as the window lets it be, and scrolls inside.
        window.with_full_page()
    }

    fn title(&self) -> Option<String> {
        Some(self.document.title())
    }

    fn content(&self, _: &WindowStyle) -> Node {
        nk::column![
            nk::row![
                nk::Button::new("new", "New", Do::New),
                nk::Button::new("open", "Open", Do::Open),
                nk::Spacer::new("space").grow(),
                nk::Button::new("save-as", "Save As", Do::SaveAs),
                nk::Button::new("save", "Save", Do::Save).enabled(self.document.is_changed()),
            ]
            .gap(Space::S2),
            nk::TextView::new(self.document.key("text"), "Text", Do::Edit, &self.text).grow(),
        ]
        .gap(Space::S3)
        .padding(Padding::all(Space::S4))
        .grow()
        .into()
    }

    fn shortcuts(&self) -> Vec<WindowShortcut> {
        vec![
            WindowShortcut::new("<Control>n", Do::New),
            WindowShortcut::new("<Control>o", Do::Open),
            WindowShortcut::new("<Control>s", Do::Save),
            WindowShortcut::new("<Control><Shift>s", Do::SaveAs),
        ]
    }

    fn activate(&mut self, action: Activated, _: &mut ActivationRequest<'_>) -> bool {
        match action.of() {
            Some(Do::New) => self.document.new_document(&mut self.text),
            Some(Do::Open) => self.document.open(&mut self.text),
            Some(Do::Save) => self.document.save(&mut self.text),
            Some(Do::SaveAs) => self.document.save_as(),
            Some(Do::Edit) => {
                self.text = action.text().unwrap_or_default().to_owned();
                self.document.touch();
            }
            None => return false,
        }
        true
    }

    // The document's questions, and their answers.
    fn close_requested(&mut self, request: CloseRequest) {
        self.document.close(request);
    }
    fn alert(&self) -> Option<(Key, Alert)> {
        self.document.alert()
    }
    fn answered(&mut self, answer: DialogAnswer) {
        self.document.answered(answer, &mut self.text);
    }
    fn file_question(&self) -> Option<FileQuestion> {
        self.document.file_question()
    }
    fn file_answered(&mut self, answer: FileAnswer) {
        self.document.file_answered(answer, &mut self.text);
    }
}

pub(super) fn run() -> Result<(), String> {
    nk::run_window(
        WindowOptions::new("nidara-kit-gallery", "Document", (640, 480)),
        |_| Ok(Sample::new()),
    )
}
