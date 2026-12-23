// SPDX-License-Identifier: GPL-3.0-or-later
//! The installer's words in the twelve languages, embedded: the live image may carry a desktop
//! package whose catalogues are older than this program. Everything outside a page keeps keys,
//! so choosing a language changes a notice that is already on screen.
use std::{cell::Cell, collections::HashMap, sync::LazyLock};

pub struct Language {
    pub name: &'static str,
    /// The catalogue in `i18n/locales`.
    pub code: &'static str,
    pub locale: &'static str,
    /// Where to start on the Region page.
    pub zone: &'static str,
    words: LazyLock<HashMap<&'static str, String>>,
    pub places: LazyLock<Vec<[&'static str; 3]>>,
}
macro_rules! languages {
    ($($name:literal $code:literal $locale:literal $zone:literal;)*) => {
        pub static LANGUAGES: [Language; 12] = [$(Language {
            name: $name,
            code: $code,
            locale: $locale,
            zone: $zone,
            words: LazyLock::new(|| {
                words(include_str!(concat!("../../../i18n/locales/", $code, ".json")))
            }),
            places: LazyLock::new(|| {
                places(include_str!(concat!("../data/names/", $code, ".tsv")))
            }),
        }),*];
    };
}
languages! {
    "Español" "es" "es_ES" "Europe/Madrid";
    "English" "en" "en_US" "America/New_York";
    "Deutsch" "de" "de_DE" "Europe/Berlin";
    "Français" "fr" "fr_FR" "Europe/Paris";
    "Italiano" "it" "it_IT" "Europe/Rome";
    "Nederlands" "nl" "nl_NL" "Europe/Amsterdam";
    "Polski" "pl" "pl_PL" "Europe/Warsaw";
    "Português (Brasil)" "pt-BR" "pt_BR" "America/Sao_Paulo";
    "Português (Portugal)" "pt-PT" "pt_PT" "Europe/Lisbon";
    "Русский" "ru" "ru_RU" "Europe/Moscow";
    "中文（简体）" "zh-CN" "zh_CN" "Asia/Shanghai";
    "日本語" "ja" "ja_JP" "Asia/Tokyo";
}
const PREFIX: &str = "installer.";

fn words(json: &'static str) -> HashMap<&'static str, String> {
    let all: HashMap<&str, String> = serde_json::from_str(json).expect("catalogue");
    all.into_iter()
        .filter_map(|(key, text)| Some((key.strip_prefix(PREFIX)?, text)))
        .collect()
}
fn places(table: &'static str) -> Vec<[&'static str; 3]> {
    table
        .lines()
        .map(|line| {
            let mut fields = line.split('\t');
            std::array::from_fn(|_| fields.next().expect("generated names"))
        })
        .collect()
}

thread_local! {
    /// Only the interface's thread writes words.
    static CURRENT: Cell<usize> = const { Cell::new(0) };
}
pub fn set(language: usize) {
    CURRENT.set(language);
}
pub fn index() -> usize {
    CURRENT.get()
}
/// The language of the session, or English.
pub fn system() -> usize {
    let lang = ["LC_ALL", "LC_MESSAGES", "LANG"]
        .iter()
        .find_map(|key| std::env::var(key).ok().filter(|v| !v.is_empty()));
    let code = nk_platform::exports::locale(lang.as_deref());
    LANGUAGES.iter().position(|l| l.code == code).unwrap_or(1)
}

/// The text of a key. Words with no key, such as the preview's own, are returned as they are.
pub fn t(key: &'static str) -> &'static str {
    let find = |language: usize| LANGUAGES[language].words.get(key).map(String::as_str);
    find(index()).or_else(|| find(1)).unwrap_or(key)
}
pub fn tf(key: &'static str, values: &[(&str, &str)]) -> String {
    let mut out = String::new();
    let mut rest = t(key);
    while let Some((head, tail)) = rest.split_once('{') {
        let (name, tail) = tail.split_once('}').expect("placeholder");
        out.push_str(head);
        out.push_str(values.iter().find(|v| v.0 == name).map_or("", |v| v.1));
        rest = tail;
    }
    out + rest
}
/// A formatted number with the language's decimal mark.
pub fn number(plain: String) -> String {
    match LANGUAGES[index()].code {
        "en" | "zh-CN" | "ja" => plain,
        _ => plain.replace('.', ","),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    fn holes(text: &str) -> BTreeSet<&str> {
        text.split('{')
            .skip(1)
            .map(|s| s.split_once('}').unwrap().0)
            .collect()
    }
    #[test]
    fn every_key_is_used_and_translated_with_its_placeholders() {
        let mut sources = String::new();
        for dir in ["src"] {
            let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(dir);
            for file in std::fs::read_dir(root).unwrap() {
                sources += &std::fs::read_to_string(file.unwrap().path()).unwrap();
            }
        }
        let english = &LANGUAGES[1].words;
        assert!(english.len() > 200);
        for (key, text) in english.iter() {
            assert!(sources.contains(&format!("\"{key}\"")), "{key} is unused");
            for language in &LANGUAGES {
                let other = language.words.get(key);
                let other = other.unwrap_or_else(|| panic!("{key} in {}", language.code));
                assert_eq!(holes(text), holes(other), "{key} in {}", language.code);
            }
        }
        let families: BTreeSet<_> = english.keys().filter_map(|k| k.split_once('.')).collect();
        let families: BTreeSet<_> = families.into_iter().map(|k| k.0).collect();
        for word in sources.split('"') {
            let key = word
                .bytes()
                .all(|b| b.is_ascii_lowercase() || matches!(b, b'.' | b'-'));
            if key
                && word
                    .split_once('.')
                    .is_some_and(|(f, _)| families.contains(f))
            {
                assert!(english.contains_key(word), "{word} has no text");
            }
        }
        for call in sources.split(" t(\"").skip(1) {
            let word = call.split_once('"').unwrap().0;
            assert!(english.contains_key(word), "{word} has no text");
        }
    }
    #[test]
    fn values_and_numbers_follow_the_language() {
        assert_eq!(tf("counter", &[("n", "2"), ("total", "7")]), "2 de 7");
        assert_eq!(number("1.5".into()), "1,5");
        set(1);
        assert_eq!(tf("counter", &[("n", "2"), ("total", "7")]), "2 of 7");
        assert_eq!(number("1.5".into()), "1.5");
        assert_eq!(t("Preview"), "Preview");
    }
}
