// SPDX-License-Identifier: LGPL-3.0-or-later
//! An app's own words, in every language it ships (`gettext`'s role). The system's words are
//! `exports`'.
use crate::exports::plural;
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};

struct Language {
    code: &'static str,
    words: BTreeMap<String, String>,
}

/// What a check hears an app say, in the language it asks for.
struct Heard {
    lang: &'static str,
    said: BTreeSet<String>,
}
thread_local! {
    static HEARD: RefCell<Option<Heard>> = const { RefCell::new(None) };
}
thread_local! {
    static SPOKEN: std::cell::Cell<Option<&'static str>> = const { std::cell::Cell::new(None) };
}
/// Goes on in the language `code` (`"es"`), for an app whose person chooses it while it is open:
/// the next view says everything in it. It is the calling thread's language, the window's, so
/// keep what another thread has to say as a key. The kit's own words stay the system's.
pub fn speak(code: &'static str) {
    SPOKEN.set(Some(code));
}

/// Runs `f` with this thread's texts in the language `lang`, and gives the texts it used:
/// how `nk::check` tries an app in each of its languages. An empty `lang` is the first one.
#[doc(hidden)]
pub fn heard<T>(lang: &'static str, f: impl FnOnce() -> T) -> (T, BTreeSet<String>) {
    let said = BTreeSet::new();
    let before = HEARD.replace(Some(Heard { lang, said }));
    let out = f();
    let heard = HEARD.replace(before);
    (out, heard.map(|h| h.said).unwrap_or_default())
}

/// The texts of an app by key, one flat JSON object per language: `{"greeting": "Hello"}`. The
/// first language is the one the app is written in, and the one a missing text falls back to.
/// An app declares it with `nk::strings!`.
pub struct Strings {
    languages: Vec<Language>,
    chosen: usize,
}

impl Strings {
    /// The languages as `(code, JSON)`, spoken as `LANG` says, as the rest of the desktop.
    /// Panics when a file is not a JSON object of texts: `nk::strings!` tries it in a test.
    pub fn new(languages: &[(&'static str, &str)]) -> Self {
        Self::speaking(languages, std::env::var("LANG").ok().as_deref())
    }
    /// The same, in the language `lang` names (`es_ES.UTF-8`).
    pub fn speaking(languages: &[(&'static str, &str)], lang: Option<&str>) -> Self {
        let languages: Vec<Language> = languages
            .iter()
            .map(|(code, json)| Language {
                code,
                words: serde_json::from_str(json).unwrap_or_else(|e| panic!("i18n/{code}: {e}")),
            })
            .collect();
        let codes: Vec<&str> = languages.iter().map(|l| l.code).collect();
        let chosen = choose(&codes, lang.unwrap_or(""));
        Self { languages, chosen }
    }
    /// Only the texts whose key starts with `prefix`, asked for without it: a program's part of
    /// a catalogue several share.
    pub fn under(mut self, prefix: &str) -> Self {
        for language in &mut self.languages {
            let all = std::mem::take(&mut language.words);
            language.words = all
                .into_iter()
                .filter_map(|(key, text)| Some((key.strip_prefix(prefix)?.to_owned(), text)))
                .collect();
        }
        self
    }
    /// The keys of its texts, in the language it is written in.
    pub fn keys(&self) -> impl Iterator<Item = &str> {
        self.languages[0].words.keys().map(String::as_str)
    }
    /// The code of the language spoken.
    pub fn language(&self) -> &'static str {
        self.languages[self.chosen()].code
    }
    /// The codes of its languages, the first the one it is written in.
    pub fn codes(&self) -> Vec<&'static str> {
        self.languages.iter().map(|l| l.code).collect()
    }
    fn chosen(&self) -> usize {
        HEARD
            .with_borrow(|h| h.as_ref().map(|h| h.lang))
            .or(SPOKEN.get())
            .and_then(|lang| match lang {
                "" => Some(0),
                lang => self.languages.iter().position(|l| l.code == lang),
            })
            .unwrap_or(self.chosen)
    }
    fn find(&self, key: &str) -> Option<&str> {
        [self.chosen(), 0]
            .iter()
            .find_map(|&l| self.languages[l].words.get(key))
            .map(String::as_str)
    }
    /// The text of `key`. A key in no language is a slip in the app: a debug build stops there,
    /// a release shows the key.
    pub fn text<'a>(&'a self, key: &'a str) -> &'a str {
        let found = self.find(key);
        debug_assert!(found.is_some(), "no text for {key:?}");
        HEARD.with_borrow_mut(|h| {
            if let (Some(h), Some(text)) = (h, found) {
                h.said.insert(text.to_owned());
            }
        });
        found.unwrap_or(key)
    }
    /// The text of `key` with each `{name}` in it replaced.
    pub fn fill(&self, key: &str, values: &[(&str, &str)]) -> String {
        let mut out = String::new();
        let mut rest = self.text(key);
        while let Some((before, after)) = rest.split_once('{') {
            out.push_str(before);
            let Some((name, tail)) = after.split_once('}') else {
                out.push('{');
                rest = after;
                break;
            };
            match values.iter().find(|(n, _)| *n == name) {
                Some((_, value)) => out.push_str(value),
                None => out.push_str(&format!("{{{name}}}")),
            }
            rest = tail;
        }
        out + rest
    }
    /// A count in words: `{key}.one`, `{key}.few`, `{key}.many` or `{key}.other`, as the
    /// language counts, with `{n}` replaced. A language needs only `other` and what it has.
    pub fn count(&self, key: &str, n: u64) -> String {
        let of = |l: &Language| {
            let exact = format!("{key}.{}", plural(l.code, n));
            [exact, format!("{key}.other")]
                .into_iter()
                .find(|k| l.words.contains_key(k))
        };
        let found = of(&self.languages[self.chosen()]).or_else(|| of(&self.languages[0]));
        let number = n.to_string();
        self.fill(found.as_deref().unwrap_or(key), &[("n", &number)])
    }
    /// What the languages do not agree on: a text one has and another lacks, or one whose
    /// `{names}` differ. Empty when every language says everything. A count's forms are only
    /// asked for as `other`, since languages count differently.
    pub fn gaps(&self) -> Vec<String> {
        let form = |key: &str| {
            [".one", ".few", ".many"]
                .iter()
                .any(|end| key.ends_with(end))
        };
        let first = &self.languages[0];
        let mut gaps = vec![];
        for other in &self.languages[1..] {
            for (a, b) in [(first, other), (other, first)] {
                for key in a.words.keys().filter(|k| !form(k)) {
                    if !b.words.contains_key(key) {
                        gaps.push(format!("{}: no {key}", b.code));
                    }
                }
            }
            for (key, text) in &other.words {
                if let Some(source) = first.words.get(key)
                    && !form(key)
                    && names(source) != names(text)
                {
                    gaps.push(format!("{}: {key} fills other names", other.code));
                }
            }
        }
        gaps
    }
}

/// The `{names}` a text fills.
fn names(text: &str) -> Vec<&str> {
    let mut names: Vec<&str> = text
        .split('{')
        .skip(1)
        .filter_map(|t| Some(t.split_once('}')?.0))
        .collect();
    names.sort_unstable();
    names
}

/// The language `lang` asks for among `codes`: that one, else another of the same language
/// (`es` for `es_MX`), else the first.
fn choose(codes: &[&str], lang: &str) -> usize {
    let wanted = lang
        .split(['.', '@'])
        .next()
        .unwrap_or("")
        .replace('_', "-");
    let base = |code: &str| code.split('-').next().unwrap_or("").to_lowercase();
    codes
        .iter()
        .position(|c| c.eq_ignore_ascii_case(&wanted))
        .or_else(|| codes.iter().position(|c| base(c) == base(&wanted)))
        .unwrap_or(0)
}

/// An app's words, from `i18n/<code>.json` beside its `Cargo.toml`; the first language is the
/// one it is written in. Gives the module `t(key)`, `tf(key, &[("name", value)])` for a text
/// with `{name}` in it and `tn(key, n)` for a count, and a test that every language says
/// everything.
///
/// ```ignore
/// nk::strings!("en", "es");
///
/// nk::text(t("greeting"))
/// ```
#[macro_export]
macro_rules! strings {
    ($($code:literal),+ $(,)?) => {
        static STRINGS: ::std::sync::LazyLock<$crate::strings::Strings> =
            ::std::sync::LazyLock::new(|| $crate::strings::Strings::new(&[$((
                $code,
                include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/i18n/", $code, ".json")),
            )),+]));
        #[allow(dead_code)]
        pub fn t(key: &'static str) -> &'static str {
            STRINGS.text(key)
        }
        #[allow(dead_code)]
        pub fn tf(key: &str, values: &[(&str, &str)]) -> String {
            STRINGS.fill(key, values)
        }
        #[allow(dead_code)]
        pub fn tn(key: &str, n: u64) -> String {
            STRINGS.count(key, n)
        }
        #[test]
        fn every_language_says_everything() {
            assert_eq!(STRINGS.gaps(), Vec::<String>::new());
        }
    };
}

/// What stands between the units and the decimals of a number where the person is: `,` in
/// Spanish, `.` in English. The system's own number format (`LC_NUMERIC`), read once; a `.`
/// when the system does not have it.
pub fn decimal_mark() -> char {
    static MARK: std::sync::OnceLock<char> = std::sync::OnceLock::new();
    *MARK.get_or_init(|| system_mark(c""))
}
fn system_mark(name: &std::ffi::CStr) -> char {
    // SAFETY: `name` ends in a zero, the locale is made here, used while it lives and freed
    // once, and the text the C library lends is read before that.
    unsafe {
        let locale = libc::newlocale(libc::LC_NUMERIC_MASK, name.as_ptr(), std::ptr::null_mut());
        if locale.is_null() {
            return '.';
        }
        let mark = std::ffi::CStr::from_ptr(libc::nl_langinfo_l(libc::RADIXCHAR, locale));
        let mark = mark.to_str().ok().and_then(|m| m.chars().next());
        libc::freelocale(locale);
        mark.filter(|m| matches!(m, '.' | ',')).unwrap_or('.')
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const EN: &str = r#"{"hi": "Hello, {who}", "only": "Only here",
        "notes.one": "{n} note", "notes.other": "{n} notes"}"#;
    const PL: &str = r#"{"hi": "Cześć, {who}",
        "notes.one": "{n} notatka", "notes.few": "{n} notatki", "notes.other": "{n} notatek"}"#;

    #[test]
    fn a_text_is_in_the_language_asked_for_or_the_first() {
        let speak = |lang| Strings::speaking(&[("en", EN), ("pl", PL)], Some(lang));
        let pl = speak("pl_PL.UTF-8");
        assert_eq!(pl.fill("hi", &[("who", "{who}")]), "Cześć, {who}");
        assert_eq!(pl.text("only"), "Only here");
        assert_eq!(pl.count("notes", 3), "3 notatki");
        assert_eq!(pl.count("notes", 5), "5 notatek");
        assert_eq!(speak("ja_JP").language(), "en");
        assert_eq!(speak("C").count("notes", 1), "1 note");
        assert_eq!(choose(&["en", "pt-PT", "pt-BR"], "pt_BR.UTF-8"), 2);
        assert_eq!(choose(&["en", "es"], "es_MX"), 1);
        assert_eq!(choose(&["en", "es"], ""), 0);
    }

    #[test]
    fn the_language_can_change_while_the_app_is_open() {
        let words = Strings::speaking(&[("en", EN), ("pl", PL)], Some("en")).under("notes.");
        assert_eq!(words.keys().count(), 2);
        assert_eq!(words.text("one"), "{n} note");
        speak("pl");
        assert_eq!(words.text("one"), "{n} notatka");
        assert_eq!(heard("en", || words.text("one")).0, "{n} note");
        speak("none");
        assert_eq!(words.text("one"), "{n} note");
        SPOKEN.set(None);
    }

    #[test]
    fn a_text_missing_in_a_language_or_filled_otherwise_is_a_gap() {
        let gaps = |json| Strings::speaking(&[("en", EN), ("pl", json)], None).gaps();
        assert_eq!(gaps(PL), ["pl: no only"]);
        let other = PL.replace("{who}", "{name}");
        assert_eq!(gaps(&other).len(), 2);
    }
}

#[cfg(test)]
#[test]
fn the_decimal_mark_is_the_systems() {
    assert_eq!(system_mark(c"C"), '.');
    assert_eq!(system_mark(c"none_XX.UTF-8"), '.');
    // Only where the system has it.
    let has = std::process::Command::new("locale").arg("-a").output();
    if has.is_ok_and(|o| String::from_utf8_lossy(&o.stdout).contains("es_ES.utf8")) {
        assert_eq!(system_mark(c"es_ES.UTF-8"), ',');
    }
}
