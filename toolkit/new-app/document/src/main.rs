use nk::assemblies::{Alert, DialogAnswer, Document};
use nk::prelude::*;
use nk::{
    Activated, ActivationRequest, CloseRequest, FileAnswer, FileQuestion, Key, Node, Padding,
    Space, Window, WindowModel, WindowOptions, WindowShortcut, WindowStyle,
};
use std::path::PathBuf;

nk::strings!("en", "es");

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
struct App {
    document: Document,
    text: String,
}

impl App {
    fn new(file: Option<PathBuf>) -> Self {
        let mut document = Document::new()
            .extension("txt")
            .types(t("text-files"), ["text/plain"]);
        let mut text = String::new();
        if let Some(path) = file {
            document.open_path(path, &mut text);
        }
        Self { document, text }
    }
}

impl WindowModel for App {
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
                nk::Button::new("new", t("new"), Do::New),
                nk::Button::new("open", t("open"), Do::Open),
                nk::Spacer::new("space").grow(),
                nk::Button::new("save-as", t("save-as"), Do::SaveAs),
                nk::Button::new("save", t("save"), Do::Save).enabled(self.document.is_changed()),
            ]
            .gap(Space::S2),
            nk::TextView::new(self.document.key("text"), t("text"), Do::Edit, &self.text).grow(),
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

fn window() -> WindowOptions<'static> {
    WindowOptions::new("@ID@", t("app"), (720, 560))
}

fn main() {
    // The file it was started with, from another app.
    let file = std::env::args_os().nth(1).map(PathBuf::from);
    if let Err(e) = nk::run_window(window(), |_| Ok(App::new(file))) {
        eprintln!("@ID@: {e}");
        std::process::exit(1);
    }
}

// `cargo test` reads this code and uses the window, once as each of these.
nk::check_app!(window(), {
    "empty" => App::new(None),
    "with text" => App {
        text: "One line\nand another".into(),
        ..App::new(None)
    },
});

// What a person does, from start to end, one test each. `story.read()` says the window in words.
#[cfg(test)]
mod stories {
    use super::*;
    use nk::check::Story;

    #[test]
    fn writing_and_saving() {
        let dir = std::env::temp_dir().join(format!("@ID@-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("letter.txt");

        let app = App::new(None);
        let text = app.document.key("text");
        Story::new("writing", window(), app)
            .write(text, "Dear Ana")
            .key("<Control>s")
            .file(&file)
            .until(|app| !app.document.is_changed())
            .sees("letter.txt")
            .close()
            .is_closed();
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "Dear Ana");
        std::fs::remove_dir_all(dir).unwrap();
    }
}
