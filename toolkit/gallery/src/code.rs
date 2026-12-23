// SPDX-License-Identifier: LGPL-3.0-or-later
//! A page's code: how an app writes its pieces (`examples.rs`), and everything each one takes
//! (`toolkit/API.txt`). Both are read from the files the build checks, so neither can say what
//! the kit no longer does.
use nk::{Ink, Node, Padding, Space, Type, TypeScale, Weight};

const EXAMPLES: &str = include_str!("examples.rs");
const API: &str = include_str!("../../API.txt");

/// The example of a page, as an app would paste it. None when it has none.
pub fn example(page: &str) -> Option<String> {
    let head = format!("\nmod {} {{\n", page.replace('-', "_"));
    let from = EXAMPLES.find(&head)? + head.len();
    let body = &EXAMPLES[from..from + EXAMPLES[from..].find("\n}")?];
    let lines = body.lines().map(|l| l.strip_prefix("    ").unwrap_or(l));
    Some(lines.collect::<Vec<_>>().join("\n"))
}

/// Every way to make a piece and every option it takes, one to a line.
fn options(name: &str) -> String {
    let of = format!("{name}::fn ");
    let short = |s: &str| {
        let mut s = s.to_owned();
        while let Some(at) = s.find("impl Into<") {
            let end = at + s[at..].find('>').unwrap_or(s.len() - at - 1);
            s.replace_range(end..=end, "");
            s.replace_range(at..at + "impl Into<".len(), "");
        }
        s
    };
    let piece = name.rsplit("::").next().unwrap_or(name);
    let mut made = vec![];
    let mut set = vec![];
    for line in API.lines().filter_map(|l| l.strip_prefix(&of)) {
        match line.split_once("(self") {
            Some((option, rest)) if line.ends_with("-> Self") => {
                let rest = rest.trim_start_matches(", ").trim_end_matches(" -> Self");
                set.push(short(&format!("    .{option}({rest}")));
            }
            Some(_) => {}
            None if line.contains("&self") || line.contains("&mut self") => {}
            None => made.push(short(&format!("{piece}::{line}")).replace(" -> Self", "")),
        }
    }
    made.extend(set);
    made.join("\n")
}

/// The page's code, folded until asked for; open on every page once it is on one.
pub fn section(
    page: &str,
    pieces: &[&str],
    open: bool,
    copied: bool,
    t: &TypeScale,
) -> Option<Node> {
    let example = example(page).filter(|e| e.contains("fn "))?;
    let code = |key: String, text: String| {
        nk::Label::new(key, text)
            .style(t.fixed_width(Type::Small, Weight::Regular))
            .wrap()
    };
    let mut inside = vec![
        code("code/example".into(), example).into(),
        nk::Row::new(
            "code/copy-row",
            vec![
                nk::Button::new(
                    "code/copy",
                    if copied { "Copied" } else { "Copy" },
                    "code-copy",
                )
                .into(),
            ],
        )
        .into(),
    ];
    for piece in pieces.iter().filter(|p| !p.starts_with("nk::shell::")) {
        let options = options(piece);
        if !options.is_empty() {
            let title = nk::Label::new(format!("code/{piece}/name"), format!("What {piece} takes"));
            inside.push(title.style((Type::Small, Weight::Semibold)).into());
            let list = code(format!("code/{piece}/options"), options);
            inside.push(list.ink(Ink::Secondary).into());
        }
    }
    let code = nk::Expander::new("code", "Code", "code-open", open).child(
        nk::Column::new("code/inside", inside)
            .gap(Space::S3)
            .padding(Padding {
                top: None,
                ..Padding::all(Space::S4)
            }),
    );
    Some(nk::Group::new("code/card", code).into())
}

#[cfg(test)]
mod tests {
    use super::*;

    const WIDTH: usize = 90;

    #[test]
    fn a_piece_says_how_it_is_made_and_what_it_takes() {
        let button = options("nk::Button");
        assert!(
            button.contains("Button::new(key: Key, label: String, action: String)"),
            "{button}"
        );
        assert!(button.contains("\n    .enabled(on: bool)"), "{button}");
        assert!(!button.contains("impl Into"), "{button}");
        assert!(example("button").unwrap().starts_with("use nk::"));
        assert_eq!(example("status"), None);
        // The page's card is this wide at the usual text size: a longer line would be broken.
        for line in EXAMPLES.lines().filter(|l| l.starts_with("    ")) {
            assert!(
                line.chars().count() <= 4 + WIDTH,
                "too long to show: {line}"
            );
        }
    }
}
