// SPDX-License-Identifier: LGPL-3.0-or-later
//! A window's document: the file it is, whether it has changes, and every question that opening,
//! saving and closing it takes (`NSDocument`'s role; GTK leaves it to each app).
use nk_files::Version;
use nk_platform::{
    exports::Exports,
    file_chooser::{FileAnswer, FileQuestion},
};
use nk_view::{
    CloseRequest, Key,
    dialogs::{Alert, DialogAnswer, DialogButton},
};
use std::{
    io,
    path::{Path, PathBuf},
};

/// What a document holds, as the app keeps it. A `String` is one already, for plain text.
pub trait DocumentContent {
    /// The file it is saved as.
    fn to_bytes(&self) -> Vec<u8>;
    /// Takes the contents of a file. On an error, said in words for the person, it stays as it
    /// was.
    fn read(&mut self, bytes: Vec<u8>, labels: &DocumentLabels) -> Result<(), String>;
    /// Becomes a new, empty document.
    fn clear(&mut self);
}
impl DocumentContent for String {
    fn to_bytes(&self) -> Vec<u8> {
        self.as_bytes().to_vec()
    }
    fn read(&mut self, bytes: Vec<u8>, labels: &DocumentLabels) -> Result<(), String> {
        *self = String::from_utf8(bytes).map_err(|_| labels.not_text.clone())?;
        Ok(())
    }
    fn clear(&mut self) {
        String::clear(self);
    }
}

/// The words of a document's questions. `{name}` is the file's.
#[derive(Clone, Debug)]
pub struct DocumentLabels {
    pub untitled: String,
    pub open: String,
    pub save: String,
    pub save_as: String,
    pub cancel: String,
    pub close: String,
    pub discard: String,
    pub replace: String,
    pub unsaved_title: String,
    pub unsaved_message: String,
    pub changed_title: String,
    pub changed_message: String,
    pub cannot_open: String,
    pub cannot_save: String,
    pub no_permission: String,
    pub not_found: String,
    pub disk_full: String,
    pub not_text: String,
}
impl DocumentLabels {
    /// The desktop's own words, in the session's language.
    pub fn system() -> Self {
        let exports = Exports::load(&Exports::root()).ok();
        let text = |key: &str, english: &str| {
            let text = exports.as_ref().and_then(|e| e.text(key).ok());
            text.unwrap_or(english).to_owned()
        };
        Self {
            untitled: text("document.untitled", "Untitled"),
            open: text("fileChooser.open", "Open"),
            save: text("fileChooser.save", "Save"),
            save_as: text("document.saveAs", "Save As"),
            cancel: text("settings.native.cancel", "Cancel"),
            close: text("settings.window.close", "Close"),
            discard: text("document.discard", "Don't Save"),
            replace: text("fileChooser.replace", "Replace"),
            unsaved_title: text("document.unsavedTitle", "Save the changes to “{name}”?"),
            unsaved_message: text(
                "document.unsavedMessage",
                "If you don't save them, they will be lost.",
            ),
            changed_title: text("document.changedTitle", "“{name}” has changed"),
            changed_message: text(
                "document.changedMessage",
                "Another app changed this file after you opened it. If you replace it, those \
                 changes will be lost.",
            ),
            cannot_open: text("document.cannotOpen", "“{name}” could not be opened"),
            cannot_save: text("document.cannotSave", "“{name}” could not be saved"),
            no_permission: text(
                "document.noPermission",
                "You don't have permission to do it.",
            ),
            not_found: text(
                "document.notFound",
                "The file or its folder is no longer there.",
            ),
            disk_full: text("document.diskFull", "There is no space left on the disk."),
            not_text: text("document.notText", "It is not a plain text file."),
        }
    }
    fn reason(&self, e: &io::Error) -> String {
        match e.kind() {
            io::ErrorKind::PermissionDenied | io::ErrorKind::ReadOnlyFilesystem => {
                self.no_permission.clone()
            }
            io::ErrorKind::NotFound => self.not_found.clone(),
            io::ErrorKind::StorageFull | io::ErrorKind::QuotaExceeded => self.disk_full.clone(),
            _ => e.to_string(),
        }
    }
}

/// What goes on once the changes are saved or let go.
enum Next {
    Stay,
    New,
    Choose,
    Load(PathBuf),
    Close(CloseRequest),
}

/// The question on show. One at a time: what is asked for meanwhile waits for nobody.
enum Step {
    Unsaved(Next),
    Choosing,
    Naming(Next),
    /// The file is no longer the one that was opened.
    Changed(Next),
    Failed {
        title: String,
        reason: String,
    },
}

/// The document of a window. The app keeps one beside its contents, tells it of each change
/// (`touch`) and hands it the window's questions and answers; it asks before losing anything,
/// and a save that fails loses neither the file nor the changes.
///
/// ```ignore
/// fn title(&self) -> Option<String> { Some(self.document.title()) }
/// fn alert(&self) -> Option<(Key, Alert)> { self.document.alert() }
/// fn answered(&mut self, a: DialogAnswer) { self.document.answered(a, &mut self.text) }
/// fn file_question(&self) -> Option<FileQuestion> { self.document.file_question() }
/// fn file_answered(&mut self, a: FileAnswer) { self.document.file_answered(a, &mut self.text) }
/// fn close_requested(&mut self, r: CloseRequest) { self.document.close(r) }
/// ```
pub struct Document {
    labels: DocumentLabels,
    types: Vec<(String, Vec<String>)>,
    extension: Option<String>,
    file: Option<(PathBuf, Option<Version>)>,
    changed: bool,
    /// How many documents this window has shown, this one included.
    shown: u32,
    step: Option<Step>,
}
impl Default for Document {
    fn default() -> Self {
        Self::new()
    }
}
impl Document {
    /// A new document, with no file yet.
    pub fn new() -> Self {
        Self {
            labels: DocumentLabels::system(),
            types: vec![],
            extension: None,
            file: None,
            changed: false,
            shown: 1,
            step: None,
        }
    }
    /// Files it opens and saves, as `FileQuestion::types`.
    #[must_use]
    pub fn types<T: Into<String>>(
        mut self,
        label: impl Into<String>,
        types: impl IntoIterator<Item = T>,
    ) -> Self {
        let types = types.into_iter().map(Into::into).collect();
        self.types.push((label.into(), types));
        self
    }
    /// The ending of the name proposed for a new file (`txt`).
    #[must_use]
    pub fn extension(mut self, extension: impl Into<String>) -> Self {
        self.extension = Some(extension.into());
        self
    }
    #[must_use]
    pub fn labels(mut self, labels: DocumentLabels) -> Self {
        self.labels = labels;
        self
    }

    /// Its file, once it has one.
    pub fn path(&self) -> Option<&Path> {
        self.file.as_ref().map(|(path, _)| path.as_path())
    }
    /// The file's name, or "Untitled".
    pub fn name(&self) -> String {
        self.path().map_or(self.labels.untitled.clone(), name_of)
    }
    /// The window's title: the name, with a dot before it while there are changes to save.
    pub fn title(&self) -> String {
        let dot = if self.changed { "• " } else { "" };
        format!("{dot}{}", self.name())
    }
    pub fn is_changed(&self) -> bool {
        self.changed
    }
    /// A key for the control that edits it, another one for each document shown: the cursor and
    /// the undo of one are not the next one's.
    pub fn key(&self, control: &str) -> Key {
        format!("{control}/{}", self.shown).into()
    }
    /// The person changed its contents.
    pub fn touch(&mut self) {
        self.changed = true;
    }

    /// A new document in this window, asking first about changes.
    pub fn new_document(&mut self, content: &mut impl DocumentContent) {
        self.leave(Next::New, content);
    }
    /// Asks which file to open, after asking about changes.
    pub fn open(&mut self, content: &mut impl DocumentContent) {
        self.leave(Next::Choose, content);
    }
    /// Opens a file already known (one given to the app when it starts), asking about changes.
    pub fn open_path(&mut self, path: impl Into<PathBuf>, content: &mut impl DocumentContent) {
        self.leave(Next::Load(path.into()), content);
    }
    /// Saves it, asking where when it has no file yet.
    pub fn save(&mut self, content: &mut impl DocumentContent) {
        if self.step.is_none() {
            self.save_then(Next::Stay, content);
        }
    }
    /// Asks where to save it, and goes on with that file.
    pub fn save_as(&mut self) {
        if self.step.is_none() {
            self.step = Some(Step::Naming(Next::Stay));
        }
    }
    /// The window is asked to close (`WindowModel::close_requested`).
    pub fn close(&mut self, request: CloseRequest) {
        // Another question is open: the window stays, as the request is dropped.
        if self.step.is_some() {
            return;
        }
        if self.changed {
            self.step = Some(Step::Unsaved(Next::Close(request)));
        } else {
            request.accept();
        }
    }

    /// The question to show (`WindowModel::alert`).
    pub fn alert(&self) -> Option<(Key, Alert)> {
        let l = &self.labels;
        let cancel = DialogButton::cancel("cancel", &l.cancel);
        let (title, message, buttons) = match self.step.as_ref()? {
            Step::Unsaved(_) => (
                l.unsaved_title.replace("{name}", &self.name()),
                l.unsaved_message.clone(),
                vec![
                    cancel,
                    DialogButton::destructive("discard", &l.discard),
                    DialogButton::accept("save", &l.save),
                ],
            ),
            Step::Changed(_) => (
                l.changed_title.replace("{name}", &self.name()),
                l.changed_message.clone(),
                vec![
                    cancel,
                    DialogButton::destructive("replace", &l.replace),
                    DialogButton::accept("save-as", &l.save_as),
                ],
            ),
            Step::Failed { title, reason } => (
                title.clone(),
                reason.clone(),
                vec![DialogButton::cancel("cancel", &l.close)],
            ),
            Step::Choosing | Step::Naming(_) => return None,
        };
        let alert = Alert {
            title,
            message,
            detail: None,
            buttons,
            countdown: None,
        };
        // No control asked: the focus goes back where it was.
        Some(("".into(), alert))
    }
    /// The answer to `alert` (`WindowModel::answered`).
    pub fn answered(&mut self, answer: DialogAnswer, content: &mut impl DocumentContent) {
        let button = match &answer {
            DialogAnswer::Button(id) => id.as_str(),
            _ => "cancel",
        };
        match self.step.take() {
            Some(Step::Unsaved(next)) if button == "save" => self.save_then(next, content),
            Some(Step::Unsaved(next)) if button == "discard" => self.go(next, content),
            Some(Step::Changed(next)) if button == "save-as" => {
                self.step = Some(Step::Naming(next));
            }
            Some(Step::Changed(next)) if button == "replace" => {
                if let Some((path, _)) = self.file.clone() {
                    self.write(path, next, content);
                }
            }
            // A file question has no alert.
            Some(step @ (Step::Choosing | Step::Naming(_))) => self.step = Some(step),
            // Cancelled, or read. A close waiting on it is dropped: the window stays.
            _ => {}
        }
    }

    /// The question about files to show (`WindowModel::file_question`).
    pub fn file_question(&self) -> Option<FileQuestion> {
        let l = &self.labels;
        let question = match self.step.as_ref()? {
            Step::Choosing => FileQuestion::open(&l.open),
            Step::Naming(_) => match self.path() {
                Some(path) => FileQuestion::save_as(&l.save_as, path),
                None => {
                    let ending = self.extension.as_ref().map(|e| format!(".{e}"));
                    let name = format!("{}{}", l.untitled, ending.unwrap_or_default());
                    FileQuestion::save(&l.save, name)
                }
            },
            _ => return None,
        };
        let types = self.types.iter().cloned();
        Some(types.fold(question, |q, (label, types)| q.types(label, types)))
    }
    /// Its answer (`WindowModel::file_answered`).
    pub fn file_answered(&mut self, answer: FileAnswer, content: &mut impl DocumentContent) {
        let step = match self.step.take() {
            Some(step @ (Step::Choosing | Step::Naming(_))) => step,
            other => {
                self.step = other;
                return;
            }
        };
        let path = match answer {
            FileAnswer::Chosen(paths) => paths.into_iter().next(),
            FileAnswer::Cancelled => None,
            FileAnswer::Failed(reason) => {
                let title = match step {
                    Step::Choosing => self.labels.open.clone(),
                    _ => self.labels.cannot_save.replace("{name}", &self.name()),
                };
                self.step = Some(Step::Failed { title, reason });
                return;
            }
        };
        match (step, path) {
            (Step::Choosing, Some(path)) => self.go(Next::Load(path), content),
            // The desktop has already asked before a file is replaced.
            (Step::Naming(next), Some(path)) => self.write(path, next, content),
            _ => {}
        }
    }

    /// Goes on with `next`, first asking about changes.
    fn leave(&mut self, next: Next, content: &mut impl DocumentContent) {
        if self.step.is_some() {
            return;
        }
        if self.changed {
            self.step = Some(Step::Unsaved(next));
        } else {
            self.go(next, content);
        }
    }
    fn go(&mut self, next: Next, content: &mut impl DocumentContent) {
        match next {
            Next::Stay => {}
            Next::Choose => self.step = Some(Step::Choosing),
            Next::Close(request) => request.accept(),
            Next::New => {
                content.clear();
                self.show(None);
            }
            Next::Load(path) => {
                // Its folder is where it is now, wherever the app goes later.
                let path = std::path::absolute(&path).unwrap_or(path);
                let read = nk_files::read(&path)
                    .map_err(|e| self.labels.reason(&e))
                    .and_then(|(bytes, version)| {
                        content.read(bytes, &self.labels).map(|()| version)
                    });
                match read {
                    Ok(version) => self.show(Some((path, Some(version)))),
                    Err(reason) => self.fail(&self.labels.cannot_open.clone(), &path, reason),
                }
            }
        }
    }
    fn show(&mut self, file: Option<(PathBuf, Option<Version>)>) {
        self.file = file;
        self.changed = false;
        self.shown += 1;
    }
    fn save_then(&mut self, next: Next, content: &mut impl DocumentContent) {
        let Some((path, opened)) = self.file.clone() else {
            self.step = Some(Step::Naming(next));
            return;
        };
        // Gone since is no conflict: saving brings it back.
        match Version::of(&path) {
            Ok(Some(now)) if Some(now) != opened => self.step = Some(Step::Changed(next)),
            _ => self.write(path, next, content),
        }
    }
    fn write(&mut self, path: PathBuf, next: Next, content: &mut impl DocumentContent) {
        match nk_files::save(&path, &content.to_bytes()) {
            Ok(version) => {
                self.file = Some((path, Some(version)));
                self.changed = false;
                self.go(next, content);
            }
            // `next` ends here: nothing closes or is let go over a failed save.
            Err(e) => {
                let reason = self.labels.reason(&e);
                self.fail(&self.labels.cannot_save.clone(), &path, reason);
            }
        }
    }
    fn fail(&mut self, title: &str, path: &Path, reason: String) {
        self.step = Some(Step::Failed {
            title: title.replace("{name}", &name_of(path)),
            reason,
        });
    }
}

fn name_of(path: &Path) -> String {
    let name = path.file_name().unwrap_or(path.as_os_str());
    name.to_string_lossy().into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    struct Desk {
        folder: tempfile::TempDir,
        document: Document,
        text: String,
    }
    impl Desk {
        fn new() -> Self {
            Self {
                folder: tempfile::tempdir().unwrap(),
                document: Document::new()
                    .extension("txt")
                    .types("Text", ["text/plain"]),
                text: String::new(),
            }
        }
        fn at(&self, name: &str) -> PathBuf {
            self.folder.path().join(name)
        }
        fn write(&mut self, text: &str) {
            self.text = text.into();
            self.document.touch();
        }
        fn press(&mut self, button: &str) {
            let answer = DialogAnswer::Button(button.into());
            self.document.answered(answer, &mut self.text);
        }
        fn choose(&mut self, name: &str) {
            let answer = FileAnswer::Chosen(vec![self.at(name)]);
            self.document.file_answered(answer, &mut self.text);
        }
        /// What is on show: nothing, a file question, or an alert's buttons.
        fn asks(&self) -> String {
            let files = self.document.file_question().is_some();
            match self.document.alert() {
                Some((_, alert)) => {
                    assert!(!files, "two questions at once");
                    let ids = alert.buttons.iter().map(|b| b.id.as_str());
                    ids.collect::<Vec<_>>().join(" ")
                }
                None if files => "file".into(),
                None => String::new(),
            }
        }
    }

    #[test]
    fn a_new_document_is_named_when_it_is_first_saved() {
        let mut d = Desk::new();
        d.write("one");
        assert!(d.document.title().starts_with("• "));
        d.document.save(&mut d.text);
        assert_eq!(d.asks(), "file");
        d.choose("a.txt");
        assert_eq!(
            (d.asks().as_str(), d.document.title().as_str()),
            ("", "a.txt")
        );
        d.write("two");
        d.document.save(&mut d.text);
        assert_eq!(d.asks(), "", "it has a file: nothing to ask");
        assert_eq!(fs::read_to_string(d.at("a.txt")).unwrap(), "two");
    }

    #[test]
    fn changes_are_asked_about_before_another_document_takes_their_place() {
        let mut d = Desk::new();
        fs::write(d.at("b.txt"), "b").unwrap();
        d.write("mine");
        let key = d.document.key("text");
        let b = d.at("b.txt");
        d.document.open_path(&b, &mut d.text);
        assert_eq!(d.asks(), "cancel discard save");
        // While it asks, nothing else is started over it.
        d.document.new_document(&mut d.text);
        d.document.save(&mut d.text);
        assert_eq!(d.asks(), "cancel discard save");
        d.press("cancel");
        assert_eq!((d.asks().as_str(), d.text.as_str()), ("", "mine"));

        // Saving first asks where, and only then opens the other one.
        d.document.open_path(&b, &mut d.text);
        d.press("save");
        assert_eq!(d.asks(), "file");
        assert_eq!(d.text, "mine");
        d.choose("mine.txt");
        assert_eq!(fs::read_to_string(d.at("mine.txt")).unwrap(), "mine");
        assert_eq!(
            (d.text.as_str(), d.document.title().as_str()),
            ("b", "b.txt")
        );
        assert_ne!(
            d.document.key("text"),
            key,
            "its undo is not the last one's"
        );

        d.write("bb");
        d.document.new_document(&mut d.text);
        d.press("discard");
        assert_eq!((d.text.as_str(), d.document.path()), ("", None));
        assert_eq!(fs::read_to_string(b).unwrap(), "b");
    }

    #[test]
    fn a_file_another_app_changed_is_not_written_over_unasked() {
        let mut d = Desk::new();
        d.document.save_as();
        d.choose("a.txt");
        d.write("mine");
        fs::write(d.at("a.txt"), "theirs").unwrap();
        d.document.save(&mut d.text);
        assert_eq!(d.asks(), "cancel replace save-as");
        d.press("cancel");
        assert_eq!(fs::read_to_string(d.at("a.txt")).unwrap(), "theirs");
        assert!(d.document.is_changed());
        d.document.save(&mut d.text);
        d.press("save-as");
        assert_eq!(d.asks(), "file");
        d.document.file_answered(FileAnswer::Cancelled, &mut d.text);
        assert_eq!(d.asks(), "");
        d.document.save(&mut d.text);
        d.press("replace");
        assert_eq!(fs::read_to_string(d.at("a.txt")).unwrap(), "mine");
        assert!(!d.document.is_changed());
        // Deleted meanwhile: saving brings it back.
        fs::remove_file(d.at("a.txt")).unwrap();
        d.document.save(&mut d.text);
        assert!(d.at("a.txt").exists());
    }

    #[test]
    fn a_failure_keeps_the_changes_and_says_why() {
        let mut d = Desk::new();
        d.write("mine");
        d.document.new_document(&mut d.text);
        d.press("save");
        d.choose("no-folder/a.txt");
        assert_eq!(d.asks(), "cancel", "it only tells");
        d.press("cancel");
        assert_eq!(
            d.text, "mine",
            "a new document does not follow a failed save"
        );
        assert!(d.document.is_changed());

        fs::write(d.at("photo"), [0xff, 0xd8, 0xff]).unwrap();
        d.document.open(&mut d.text);
        d.press("discard");
        d.choose("photo");
        let (_, alert) = d.document.alert().unwrap();
        assert!(alert.title.contains("photo"), "{}", alert.title);
        assert_eq!(d.text, "mine", "what could not be read replaces nothing");
        assert!(d.document.is_changed());
    }
}
