// SPDX-License-Identifier: LGPL-3.0-or-later
//! What an app's code says about it before it runs: texts written in it, keys no language has,
//! colours of its own, files written over.
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

/// A line that says this keeps what it holds, or the line under it. Say why beside it.
const ALLOW: &str = "check: allow";

/// Calls whose texts are for whoever writes the app, or are not texts.
const NOT_SAID: [&str; 25] = [
    "check_app!",
    "eprintln!",
    "eprint!",
    "println!",
    "print!",
    "dbg!",
    "panic!",
    "assert!",
    "assert_eq!",
    "assert_ne!",
    "debug_assert!",
    "debug_assert_eq!",
    "unreachable!",
    "todo!",
    "unimplemented!",
    "include_str!",
    "include_bytes!",
    "concat!",
    "env!",
    "option_env!",
    "expect",
    "expect_err",
    "var",
    "var_os",
    "set_var",
];
/// What a window's thread runs: nothing may wait there.
const NOT_WAITING: [&str; 9] = [
    "content",
    "sidebar",
    "foot",
    "activate",
    "poll",
    "answered",
    "file_answered",
    "dialog",
    "alert",
];
const OTHER_TOOLKITS: [&str; 14] = [
    "gtk",
    "gtk4",
    "libadwaita",
    "relm4",
    "iced",
    "egui",
    "eframe",
    "slint",
    "winit",
    "druid",
    "tauri",
    "floem",
    "xilem",
    "gpui",
];

#[derive(Debug, PartialEq)]
enum Token {
    Word(String),
    Text(String),
    Mark(char),
}

/// The tokens of `code` with their lines, without comments; and the lines `ALLOW` keeps.
fn tokens(code: &str) -> (Vec<(usize, Token)>, BTreeSet<usize>) {
    let c: Vec<char> = code.chars().collect();
    let (mut out, mut allowed) = (vec![], BTreeSet::new());
    let (mut i, mut line) = (0, 1);
    let at = |i: usize| c.get(i).copied().unwrap_or('\0');
    while i < c.len() {
        let start = line;
        match c[i] {
            '\n' => {
                line += 1;
                i += 1;
            }
            '/' if at(i + 1) == '/' => {
                let end = (i..c.len()).find(|&j| c[j] == '\n').unwrap_or(c.len());
                if c[i..end].iter().collect::<String>().contains(ALLOW) {
                    allowed.extend([line, line + 1]);
                }
                i = end;
            }
            '/' if at(i + 1) == '*' => {
                let mut depth = 0;
                while i < c.len() {
                    match (c[i], at(i + 1)) {
                        ('/', '*') => (depth, i) = (depth + 1, i + 2),
                        ('*', '/') => (depth, i) = (depth - 1, i + 2),
                        (one, _) => (line, i) = (line + usize::from(one == '\n'), i + 1),
                    }
                    if depth == 0 {
                        break;
                    }
                }
            }
            '"' => {
                let mut text = String::new();
                i += 1;
                while i < c.len() && c[i] != '"' {
                    line += usize::from(c[i] == '\n');
                    if c[i] == '\\' {
                        i += 1;
                        line += usize::from(at(i) == '\n');
                        // `\n` parts words; `\"` and the like are left as they are.
                        text.push(if at(i).is_alphabetic() { ' ' } else { at(i) });
                    } else {
                        text.push(c[i]);
                    }
                    i += 1;
                }
                i += 1;
                out.push((start, Token::Text(text)));
            }
            // A raw text, `r"…"` or `r#"…"#`.
            'r' if at(i + 1) == '"' || (at(i + 1) == '#' && matches!(at(i + 2), '"' | '#')) => {
                let hashes = (i + 1..c.len()).take_while(|&j| c[j] == '#').count();
                let from = i + 2 + hashes;
                let close: String = std::iter::once('"')
                    .chain(std::iter::repeat_n('#', hashes))
                    .collect();
                let rest: String = c.get(from..).unwrap_or_default().iter().collect();
                let text = rest.split(&close).next().unwrap_or_default().to_owned();
                line += text.matches('\n').count();
                i = from + text.chars().count() + close.chars().count();
                out.push((start, Token::Text(text)));
            }
            // A character; a lone quote is a lifetime.
            '\'' if at(i + 1) == '\\' => {
                i = (i + 3..c.len()).find(|&j| c[j] == '\'').unwrap_or(i) + 1;
            }
            '\'' if at(i + 2) == '\'' => i += 3,
            one if one.is_alphanumeric() || one == '_' => {
                let end = (i..c.len())
                    .find(|&j| !(c[j].is_alphanumeric() || c[j] == '_'))
                    .unwrap_or(c.len());
                let mut word: String = c[i..end].iter().collect();
                i = end;
                if at(i) == '!' && at(i + 1) != '=' {
                    word.push('!');
                    i += 1;
                }
                out.push((start, Token::Word(word)));
            }
            one => {
                if !one.is_whitespace() {
                    out.push((start, Token::Mark(one)));
                }
                i += 1;
            }
        }
    }
    (out, allowed)
}

/// Whether a person would read it: words apart, or one with a capital ("Save"). What is in
/// lower case and in one piece is a name of the code's ("save", "text/csv", "nd-folder").
fn reads(text: &str) -> bool {
    let mut plain = String::new();
    let mut depth = 0;
    for c in text.chars() {
        match c {
            '{' => depth += 1,
            '}' if depth > 0 => {
                depth -= 1;
                plain.push('0');
            }
            _ if depth == 0 => plain.push(c),
            _ => {}
        }
    }
    let words: Vec<&str> = plain.split_whitespace().collect();
    let said = |w: &str| w.chars().filter(|c| c.is_alphabetic()).count() >= 2;
    if words.iter().filter(|w| said(w)).count() >= 2 {
        return true;
    }
    let word = plain.trim();
    let mut chars = word.chars();
    let path = word.contains(['/', '_', '<', '%', '\\', '=']);
    !path
        && chars.next().is_some_and(char::is_uppercase)
        && chars.next().is_some_and(char::is_lowercase)
}

fn emoji(c: char) -> bool {
    matches!(u32::from(c), 0x1F000..=0x1FAFF | 0x2600..=0x27BF | 0x2B50 | 0x2B55)
}

struct Reader<'a> {
    file: &'a str,
    first: &'a BTreeMap<String, String>,
    allowed: BTreeSet<usize>,
    found: &'a mut Vec<String>,
}
impl Reader<'_> {
    fn say(&mut self, line: usize, what: impl std::fmt::Display) {
        if !self.allowed.contains(&line) {
            self.found.push(format!("{}:{line}: {what}", self.file));
        }
    }
}

/// Reads one file: what it breaks, and every text in it, for the words nobody uses.
fn read(
    file: &str,
    code: &str,
    first: &BTreeMap<String, String>,
    found: &mut Vec<String>,
    texts: &mut BTreeSet<String>,
) {
    let (tokens, allowed) = tokens(code);
    let mut r = Reader {
        file,
        first,
        allowed,
        found,
    };
    let word = |i: usize| match tokens.get(i) {
        Some((_, Token::Word(w))) => w.as_str(),
        _ => "",
    };
    let mark = |i: usize, m: char| matches!(tokens.get(i), Some((_, Token::Mark(c))) if *c == m);
    // The calls and the functions it is inside, outermost first.
    let mut inside: Vec<String> = vec![];
    let mut named = String::new();
    let mut skipping: Option<usize> = None;
    for (i, (line, token)) in tokens.iter().enumerate() {
        // A test's texts are its own.
        if skipping.is_none() && mark(i, '#') && mark(i + 1, '[') {
            let test = (word(i + 2) == "cfg" && word(i + 4) == "test")
                || (word(i + 2) == "test" && mark(i + 3, ']'));
            if test {
                skipping = Some(inside.len());
            }
        }
        match token {
            Token::Mark('(' | '[' | '{') => {
                let before = i.checked_sub(1).map_or("", word);
                let own = if mark(i, '{') && !named.is_empty() {
                    std::mem::take(&mut named)
                } else if mark(i, '[') && i > 0 && mark(i - 1, '#') {
                    "#".into()
                } else if mark(i, '{') && !before.ends_with('!') {
                    String::new()
                } else {
                    before.to_owned()
                };
                inside.push(own);
            }
            Token::Mark(close @ (')' | ']' | '}')) => {
                let own = inside.pop();
                if *close == '}' && skipping == Some(inside.len()) {
                    skipping = None;
                }
                // An attribute of a `use` or of a field ends with it.
                if own.as_deref() == Some("#") {
                    continue;
                }
            }
            Token::Mark(';') if skipping == Some(inside.len()) => skipping = None,
            _ => {}
        }
        if skipping.is_some() {
            continue;
        }
        let called = mark(i + 1, '(');
        match token {
            Token::Word(w) => {
                match w.as_str() {
                    "fn" => named = format!("fn {}", word(i + 1)),
                    "shell" if i > 2 && mark(i - 1, ':') && word(i - 3) == "nk" => r.say(
                        *line,
                        "nk::shell is the desktop's: an app builds with nk:: alone",
                    ),
                    "write" if called && i > 2 && word(i - 3) == "fs" => r.say(
                        *line,
                        "fs::write leaves half a file when it fails: nk::files::save",
                    ),
                    "create" if called && i > 2 && word(i - 3) == "File" => r.say(
                        *line,
                        "File::create empties what was there first: nk::files::save",
                    ),
                    "sleep" | "recv" | "output" | "wait" if called => {
                        let window = inside.iter().rev().find_map(|f| f.strip_prefix("fn "));
                        let apart = inside.iter().any(|f| f == "spawn");
                        if let Some(f) = window.filter(|f| NOT_WAITING.contains(f) && !apart) {
                            r.say(
                            *line,
                            format!("{w}() stops the window, in {f}: start a thread, read it in poll"),
                        );
                        }
                    }
                    _ => {}
                }
            }
            Token::Text(text) => {
                texts.insert(text.clone());
                let by = inside.last().map_or("", String::as_str);
                if matches!(by, "t" | "tf") && mark(i - 1, '(') && !r.first.contains_key(text) {
                    r.say(*line, format!("no text for \"{text}\" in i18n/"));
                }
                if by == "tn" && mark(i - 1, '(') && !r.first.contains_key(&format!("{text}.other"))
                {
                    r.say(*line, format!("no \"{text}.other\" in i18n/ to count with"));
                }
                if text.chars().any(emoji) {
                    r.say(*line, format!("\"{text}\" has an emoji: use an nd- icon"));
                }
                let hex = text.strip_prefix('#').unwrap_or_default();
                if matches!(hex.len(), 3 | 6 | 8) && hex.chars().all(|c| c.is_ascii_hexdigit()) {
                    r.say(
                        *line,
                        format!("{text} is a colour of the app's own: take one of nk::Ink"),
                    );
                }
                let quiet = |f: &String| f == "#" || NOT_SAID.contains(&f.as_str());
                if reads(text) && !inside.iter().any(quiet) {
                    r.say(
                        *line,
                        format!(
                            "\"{text}\" is written in the code: put it in i18n/, and t(…) here"
                        ),
                    );
                }
            }
            _ => {}
        }
    }
}

fn files(dir: &Path, out: &mut Vec<PathBuf>) {
    let mut here: Vec<_> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .collect();
    here.sort();
    for path in here {
        if path.is_dir() {
            files(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

/// Reads the app in `dir`, the folder of its `Cargo.toml`, whose words are first written in
/// `language`. Every line of the answer says where and what to mend; a line with
/// `// check: allow` and the reason, or the one under it, is let be.
pub fn source(dir: &str, language: &str) -> Vec<String> {
    let dir = Path::new(dir);
    let mut found = vec![];
    let i18n = dir.join(format!("i18n/{language}.json"));
    let first: BTreeMap<String, String> = std::fs::read_to_string(&i18n)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default();
    let mut paths = vec![];
    files(&dir.join("src"), &mut paths);
    if paths.is_empty() {
        found.push(format!("{}: no code to read", dir.join("src").display()));
    }
    let mut texts = BTreeSet::new();
    for path in &paths {
        let name = path.strip_prefix(dir).unwrap_or(path).display().to_string();
        match std::fs::read_to_string(path) {
            // A file of tests alone.
            Ok(_) if name.ends_with("tests.rs") => {}
            Ok(code) => read(&name, &code, &first, &mut found, &mut texts),
            Err(e) => found.push(format!("{name}: {e}")),
        }
    }
    for key in first.keys() {
        let counted = key.rsplit_once('.').is_some_and(|(base, form)| {
            matches!(form, "one" | "few" | "many" | "other") && texts.contains(base)
        });
        if !texts.contains(key) && !counted {
            found.push(format!("i18n/{language}.json: nothing says \"{key}\""));
        }
    }
    let cargo = std::fs::read_to_string(dir.join("Cargo.toml")).unwrap_or_default();
    for (n, line) in cargo.lines().enumerate() {
        let name = line.split(['=', '.', ' ']).next().unwrap_or_default();
        if OTHER_TOOLKITS.contains(&name) {
            found.push(format!(
                "Cargo.toml:{}: {name} is another toolkit: a window is made of nk:: alone",
                n + 1
            ));
        }
    }
    found
}
