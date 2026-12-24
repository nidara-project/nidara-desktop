// SPDX-License-Identifier: GPL-3.0-or-later
//! The installer's words in the twelve languages, embedded: the live image may carry a desktop
//! package whose catalogues are older than this program. Everything outside a page keeps keys,
//! so choosing a language changes a notice that is already on screen.
use nk::strings::Strings;
use std::sync::LazyLock;

pub struct Language {
    pub name: &'static str,
    /// The catalogue in `i18n/locales`.
    pub code: &'static str,
    pub locale: &'static str,
    /// Where to start on the Region page.
    pub zone: &'static str,
    pub places: LazyLock<Vec<[&'static str; 3]>>,
}
macro_rules! languages {
    ($($name:literal $code:literal $locale:literal $zone:literal;)*) => {
        pub static LANGUAGES: [Language; 12] = [$(Language {
            name: $name,
            code: $code,
            locale: $locale,
            zone: $zone,
            places: LazyLock::new(|| {
                places(include_str!(concat!("../data/names/", $code, ".tsv")))
            }),
        }),*];
        /// English first: what a missing text falls back to.
        static STRINGS: LazyLock<Strings> = LazyLock::new(|| {
            let mut all = vec![$((
                $code,
                include_str!(concat!("../../../i18n/locales/", $code, ".json")),
            )),*];
            all.sort_by_key(|(code, _)| *code != "en");
            Strings::new(&all).under("installer.")
        });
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
fn places(table: &'static str) -> Vec<[&'static str; 3]> {
    table
        .lines()
        .map(|line| {
            let mut fields = line.split('\t');
            std::array::from_fn(|_| fields.next().expect("generated names"))
        })
        .collect()
}

/// The session's language to begin with; the window goes on in the one chosen on Welcome.
pub fn set(language: usize) {
    nk::strings::speak(LANGUAGES[language].code);
}
pub fn index() -> usize {
    let spoken = STRINGS.language();
    LANGUAGES.iter().position(|l| l.code == spoken).unwrap_or(1)
}

/// The text of a key. What only the preview says is no key, and is returned as it is.
pub fn t(key: &'static str) -> &'static str {
    let plain = |b: u8| !(b.is_ascii_lowercase() || matches!(b, b'.' | b'-'));
    if key.bytes().any(plain) {
        return key;
    }
    STRINGS.text(key)
}
pub fn tf(key: &'static str, values: &[(&str, &str)]) -> String {
    STRINGS.fill(key, values)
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

    #[test]
    fn every_key_is_used_and_translated_with_its_placeholders() {
        let mut sources = String::new();
        for dir in ["src"] {
            let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(dir);
            for file in std::fs::read_dir(root).unwrap() {
                sources += &std::fs::read_to_string(file.unwrap().path()).unwrap();
            }
        }
        assert_eq!(STRINGS.gaps(), Vec::<String>::new());
        let english: BTreeSet<_> = STRINGS.keys().collect();
        assert!(english.len() > 200);
        for key in &english {
            assert!(sources.contains(&format!("\"{key}\"")), "{key} is unused");
        }
        let families: BTreeSet<_> = english.iter().filter_map(|k| k.split_once('.')).collect();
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
                assert!(english.contains(word), "{word} has no text");
            }
        }
        for call in sources.split(" t(\"").skip(1) {
            let word = call.split_once('"').unwrap().0;
            assert!(english.contains(word), "{word} has no text");
        }
    }
    #[test]
    fn values_and_numbers_follow_the_language() {
        set(0);
        assert_eq!(tf("counter", &[("n", "2"), ("total", "7")]), "2 de 7");
        assert_eq!(number("1.5".into()), "1,5");
        set(1);
        assert_eq!(tf("counter", &[("n", "2"), ("total", "7")]), "2 of 7");
        assert_eq!(number("1.5".into()), "1.5");
        assert_eq!(t("Preview"), "Preview");
    }
}
