// SPDX-License-Identifier: LGPL-3.0-or-later
use nk_text::TextStyle;
use nk_view::{Key, ListBox, ListBoxOption, Node};

#[test]
fn duplicate_keys_keep_options_in_index_mode() {
    // Exercising the library as a dependency gives us nonfatal criticals.
    let duplicate = Key::from("same-id");
    let options = || ["Ideas", "Tareas"].into_iter().map(ListBoxOption::new);
    let keyed_options = options()
        .map(|option| (duplicate.clone(), option))
        .collect();
    let actual = Node::from(ListBox::with_keys(
        "notes",
        "Notes",
        "activate",
        keyed_options,
        TextStyle::default(),
        Some(&duplicate),
    ));
    let expected = Node::from(ListBox::new(
        "notes",
        "Notes",
        "activate",
        options().collect(),
        TextStyle::default(),
    ));
    assert_eq!(actual, expected);
}
