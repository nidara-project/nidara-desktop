// SPDX-License-Identifier: LGPL-3.0-or-later
use super::source::source;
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
            &Page {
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
    let page = Page {
        words: &words,
        slip: "",
    };
    let dir = std::env::temp_dir().join(format!("nk-pictures-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    super::pictures(&dir, "With notes", &options, &page, &words.codes()).unwrap();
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
