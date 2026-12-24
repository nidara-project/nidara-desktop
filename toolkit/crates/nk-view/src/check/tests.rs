// SPDX-License-Identifier: LGPL-3.0-or-later
use super::{Story, source::source};
use crate::dialogs::{Alert, DialogAnswer, DialogButton};
use crate::prelude::*;
use crate::{
    Activated, ActivationRequest, Button, Column, Image, Label, Node, Spacer, WindowModel,
    WindowOptions, WindowStyle,
};
use nk_platform::strings::Strings;

/// What `source` says of an app with this `main.rs`, without the file's name.
fn says(name: &str, code: &str) -> Vec<String> {
    let dir = std::env::temp_dir().join(format!("nk-check-{name}-{}", std::process::id()));
    std::fs::create_dir_all(dir.join("src")).unwrap();
    std::fs::create_dir_all(dir.join("i18n")).unwrap();
    std::fs::write(dir.join("src/main.rs"), code).unwrap();
    std::fs::write(
        dir.join("i18n/en.json"),
        r#"{"save": "Save", "notes.one": "{n} note", "notes.other": "{n} notes"}"#,
    )
    .unwrap();
    std::fs::write(dir.join("Cargo.toml"), "[dependencies]\ngtk4 = \"0.9\"\n").unwrap();
    let found = source(dir.to_str().unwrap(), "en");
    std::fs::remove_dir_all(dir).unwrap();
    found
}

#[test]
fn the_code_of_a_good_app_says_nothing() {
    let found = says(
        "good",
        r##"
        #[derive(Debug)] #[doc = "Some words here"]
        /* a "Comment here" /* inside */ too */
        fn content<'a>(&'a self) -> Node {
            let quote = '"'; let slash = '\'';
            nk::column![
                nk::Button::new("save", t("save"), Do::Save), // "Not a text"
                nk::text(tn("notes", 3)),
                nk::text(format!("{} · {}", self.a, self.b)),
                nk::Image::new("i", "nd-document-save", 16.),
            ]
        }
        fn load() { std::thread::spawn(|| std::thread::sleep(second)); }
        fn poll(&mut self) { std::thread::spawn(move || send.send(work.output())); }
        fn main() { eprintln!("Could not start: {e}"); x.expect("A lock nobody held"); }
        // check: allow, a name is the same everywhere
        const NAME: &str = "Nidara Notes";
        #[cfg(test)]
        mod tests { fn a() { assert_eq!(title(), "Any words"); let x = "More words"; } }
        fn after() -> &'static str { "text/csv" }
        "##,
    );
    assert_eq!(
        found,
        ["Cargo.toml:2: gtk4 is another toolkit: a window is made of nk:: alone"]
    );
}

#[test]
fn each_slip_is_said_with_its_line() {
    let slips = [
        (r#"nk::text("Save")"#, "\"Save\" is written in the code"),
        (r#"nk::text("no notes yet")"#, "\"no notes yet\" is written"),
        (
            r#"nk::text(format!("{n} notes left"))"#,
            "\"{n} notes left\" is",
        ),
        (r##"nk::text(r#"He said "no""#)"##, "is written in the code"),
        (r#"nk::text(t("lost"))"#, "no text for \"lost\""),
        (r#"nk::text(tn("save", 2))"#, "no \"save.other\""),
        (r#"nk::text("✅")"#, "emoji"),
        (
            r##"nk::parse_color("#ff8800")"##,
            "a colour of the app's own",
        ),
        (r#"std::fs::write(path, text)"#, "nk::files::save"),
        (r#"std::fs::File::create(path)"#, "nk::files::save"),
        (
            r#"std::thread::sleep(second)"#,
            "stops the window, in activate",
        ),
        (r#"nk::shell::Host::default()"#, "the desktop's"),
    ];
    for (n, (slip, said)) in slips.iter().enumerate() {
        let code = format!(
            "fn uses() {{ t(\"save\"); tn(\"notes\", 1); }}\nfn activate(&mut self) {{\n    {slip};\n}}\n"
        );
        let found = says(&format!("slip{n}"), &code);
        assert_eq!(found.len(), 2, "{slip}: {found:?}");
        assert!(found[0].starts_with("src/main.rs:3: "), "{found:?}");
        assert!(found[0].contains(said), "{found:?}");
    }
    let unused = says("unused", "fn main() { t(\"save\"); }");
    assert_eq!(unused.len(), 3, "{unused:?}");
    assert!(unused[0].contains("nothing says \"notes.one\""));
}

/// A page with one thing wrong.
struct Page<'a> {
    words: &'a Strings,
    slip: &'a str,
}
impl WindowModel for Page<'_> {
    fn content(&self, _: &WindowStyle) -> Node {
        let label = self.words.text("save");
        let save = Button::new("save", label, "save");
        let more: Node = match self.slip {
            "twice" => Button::new("save", "Again", "again").into(),
            "unnamed" => Button::icon("more", "", "nd-open-menu", "more").into(),
            "icon" => Image::new("picture", "nd-no-such-thing", 16.).into(),
            "wide" => Spacer::new("wide").width(600.).into(),
            _ => Label::new("fine", label).into(),
        };
        let long = Label::new("long", self.words.text("long")).lines(1);
        Column::new("page", vec![save.into(), more, long.into()]).into()
    }
    fn activate(&mut self, _: Activated, _: &mut ActivationRequest<'_>) -> bool {
        false
    }
}

#[test]
fn a_window_is_tried_in_every_language() {
    let words = |long: &str| {
        let es = format!(r#"{{"save": "Guardar", "long": "{long}"}}"#);
        Strings::new(&[("en", r#"{"save": "Save", "long": "Short"}"#), ("es", &es)])
    };
    let options = WindowOptions::new("check", "Check", (500, 400));
    let tried = |slip: &str, long: &str| {
        let words = words(long);
        super::window(
            "page",
            &options,
            &mut Page {
                words: &words,
                slip,
            },
            &words.codes(),
        )
    };
    assert_eq!(tried("", "Corto"), Vec::<String>::new());
    let long = "Una frase que en este idioma es bastante más larga que la ventana que la enseña, \
                y que por eso acaba cortada";
    for (slip, long, said) in [
        ("twice", "Corto", "the key save is used twice"),
        ("unnamed", "Corto", "more has no name for a screen reader"),
        (
            "icon",
            "Corto",
            "no icon is called nd-no-such-thing (picture)",
        ),
        ("", long, "[es] \"Una frase"),
    ] {
        let found = tried(slip, long);
        assert!(found.iter().any(|f| f.contains(said)), "{slip}: {found:?}");
        // A text that is cut in one language is not said of the other.
        assert!(
            !slip.is_empty() || found.iter().all(|f| !f.contains("[en]")),
            "{found:?}"
        );
    }
}

#[test]
fn a_window_has_its_picture_in_each_look() {
    let words = Strings::new(&[
        ("en", r#"{"save": "Save", "long": "Short"}"#),
        ("es", r#"{"save": "Guardar", "long": "Corto"}"#),
    ]);
    let options = WindowOptions::new("check", "Check", (500, 400));
    let mut page = Page {
        words: &words,
        slip: "",
    };
    let dir = std::env::temp_dir().join(format!("nk-pictures-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    super::pictures(&dir, "With notes", &options, &mut page, &words.codes()).unwrap();
    let read = |kind: &str| {
        let file = std::fs::File::open(dir.join(format!("with-notes{kind}.png"))).unwrap();
        let mut png = png::Decoder::new(std::io::BufReader::new(file))
            .read_info()
            .unwrap();
        let mut pixels = vec![0; png.output_buffer_size().unwrap()];
        let info = png.next_frame(&mut pixels).unwrap();
        ((info.width, info.height), pixels)
    };
    let (size, light) = read("");
    assert_eq!(size, (500, 400));
    assert!(
        light[0] > 200 && read(".dark").1[0] < 60,
        "each mode its own"
    );
    assert_eq!(read(".narrow").0, (360, 400));
    assert!(read(".es").1 != light, "the words of the other language");
    std::fs::remove_dir_all(dir).unwrap();
}

/// A small app with one of each question.
#[derive(Default)]
struct Notes {
    notes: Vec<String>,
    draft: Option<String>,
    deleting: bool,
    opening: bool,
    closing: Option<crate::CloseRequest>,
    kind: usize,
    work: Option<std::sync::mpsc::Receiver<String>>,
}
impl WindowModel for Notes {
    fn content(&self, _: &WindowStyle) -> Node {
        let mut page = vec![
            Button::new("add", "Add", "add").into(),
            Button::new("delete", "Delete", "delete")
                .enabled(!self.notes.is_empty())
                .into(),
            Button::new("open", "Open", "open").into(),
            crate::DropDown::new(
                "kind",
                "Kind",
                "kind",
                vec!["Plain".into(), "List".into()],
                self.kind,
            )
            .into(),
        ];
        let notes = self.notes.iter().enumerate();
        page.extend(notes.map(|(n, note)| Label::new(format!("note/{n}"), note).into()));
        Column::new("page", page).into()
    }
    fn shortcuts(&self) -> Vec<crate::WindowShortcut> {
        vec![crate::WindowShortcut::new("<Control>n", "add")]
    }
    fn activate(&mut self, action: Activated, _: &mut ActivationRequest<'_>) -> bool {
        match action.action.as_str() {
            "add" => self.draft = Some(String::new()),
            "delete" => self.deleting = true,
            "open" => self.opening = true,
            "kind" => self.kind = action.index().unwrap_or(9),
            _ => return false,
        }
        true
    }
    fn close_requested(&mut self, request: crate::CloseRequest) {
        match self.notes.is_empty() {
            true => request.accept(),
            false => self.closing = Some(request),
        }
    }
    fn alert(&self) -> Option<(crate::Key, Alert)> {
        let title = match (self.deleting, &self.closing) {
            (true, _) => "Delete all?",
            (_, Some(_)) => "Close?",
            _ => return None,
        };
        let buttons = vec![
            DialogButton::cancel("no", "Cancel"),
            DialogButton::accept("yes", "Yes"),
        ];
        Some((
            "delete".into(),
            Alert {
                title: title.into(),
                message: "It is for good.".into(),
                detail: None,
                buttons,
                countdown: None,
            },
        ))
    }
    fn answered(&mut self, answer: DialogAnswer) {
        let yes = answer == DialogAnswer::Button("yes".into());
        match self.closing.take() {
            Some(request) if yes => request.accept(),
            Some(_) => {}
            None => {
                self.deleting = false;
                if yes {
                    self.notes.clear();
                }
            }
        }
    }
    fn dialog(&self) -> Option<crate::WindowDialog<Self>> {
        self.draft.as_ref()?;
        let form = |app: &Notes, _: &WindowStyle| {
            let draft = app.draft.as_deref().unwrap_or_default();
            crate::Entry::new("text", "Text", "text", draft).into()
        };
        let own = crate::WindowDialog::new("add", "New note")
            .content(form)
            .changed(|app: &mut Notes, a| app.draft = a.text().map(str::to_owned))
            .buttons(|app| {
                let ready = app.draft.as_ref().is_some_and(|d| !d.is_empty());
                vec![
                    DialogButton::cancel("no", "Cancel"),
                    DialogButton::accept("keep", "Keep").enabled(ready),
                ]
            });
        Some(own.answered(|app, answer| {
            let draft = app.draft.take();
            if answer != DialogAnswer::Cancel {
                app.notes.extend(draft);
            }
        }))
    }
    fn file_question(&self) -> Option<nk_platform::file_chooser::FileQuestion> {
        self.opening
            .then(|| nk_platform::file_chooser::FileQuestion::open("Open"))
    }
    fn file_answered(&mut self, answer: nk_platform::file_chooser::FileAnswer) {
        self.opening = false;
        let nk_platform::file_chooser::FileAnswer::Chosen(paths) = answer else {
            return;
        };
        let (send, receive) = std::sync::mpsc::channel();
        self.work = Some(receive);
        std::thread::spawn(move || send.send(format!("read {}", paths[0].display())));
    }
    fn poll(&mut self) -> bool {
        let read = self.work.as_ref().and_then(|w| w.try_recv().ok());
        let any = read.is_some();
        self.notes.extend(read);
        any
    }
}
fn notes() -> Story<'static, Notes> {
    let options = WindowOptions::new("notes", "Notes", (400, 400));
    Story::new("notes", options, Notes::default())
}

#[test]
fn a_story_does_what_a_person_does() {
    let story = notes()
        .click("add")
        .write("text", "Bread")
        .sees("New note")
        .write("text", "Milk")
        .answer("keep")
        .sees("Milk")
        .sees_no("Bread")
        .sees_no("New note")
        // Escape leaves the form, and what was typed in it.
        .key("<Control>n")
        .write("text", "Lost")
        .key("Escape")
        .sees_no("Lost")
        .choose("kind", "List")
        .click("open")
        .file("/a/b.txt")
        .until(|app| app.notes.len() == 2)
        .sees("read /a/b.txt");
    assert_eq!(story.model().kind, 1);
    // A window with something in it asks first.
    let story = story.close().sees("Close?").answer("no").sees("Milk");
    let story = story.click("delete").answer("yes").sees_no("Milk");
    story.key("Escape").is_closed();
    // The one that asks closes with the answer to that.
    notes()
        .change(|app| app.notes.push("One".into()))
        .close()
        .answer("yes")
        .is_closed();
}

#[test]
fn a_story_stops_where_a_person_could_not_go_on() {
    type Step = fn(Story<'static, Notes>) -> Story<'static, Notes>;
    let steps: [(Step, &str); 7] = [
        (|s| s.click("gone"), "there is no gone"),
        (|s| s.click("delete"), "delete is disabled"),
        (|s| s.write("add", "x"), "add is not a field"),
        (|s| s.choose("kind", "Other"), "kind has no \"Other\""),
        (
            |s| s.click("add").answer("keep"),
            "the answer keep is disabled",
        ),
        // What is under a question does not answer.
        (|s| s.click("add").click("open"), "there is no open"),
        (|s| s.sees("Bread"), "\"Bread\" is not there"),
    ];
    for (step, said) in steps {
        let why = std::panic::catch_unwind(|| step(notes()))
            .err()
            .expect(said);
        let why = why.downcast_ref::<String>().expect("words");
        assert!(why.contains(said) && why.contains("[add] Add"), "{why}");
    }
}
