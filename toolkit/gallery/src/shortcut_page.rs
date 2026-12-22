// SPDX-License-Identifier: LGPL-3.0-or-later
//! The shortcuts page (#1275): the keys of a shortcut on keycaps (`nk::ShortcutHint`), and an
//! app's shortcuts in a dialog of their own with a search (`nk::assemblies::ShortcutsDialog`). The
//! shortcuts are a fictional text editor's.
use nk::assemblies::{Shortcut, ShortcutsSection};
use nk::{Ink, Node, Space, Type, TypeScale, Weight};

/// The editor's shortcuts, as an app hands them to its dialog.
pub fn sections() -> Vec<ShortcutsSection> {
    vec![
        ShortcutsSection::new(
            "General",
            vec![
                Shortcut::new("New window", "<Control>n"),
                Shortcut::new("Open a file", "<Control>o"),
                Shortcut::new("Close the window", "<Control>w"),
                Shortcut::new("Quit", "<Control>q"),
                Shortcut::new("Keyboard shortcuts", "<Control>question"),
                Shortcut::new("Help", "F1"),
            ],
        ),
        ShortcutsSection::new(
            "Editing",
            vec![
                Shortcut::new("Undo", "<Control>z"),
                Shortcut::new("Redo", "<Control><Shift>z <Control>y"),
                Shortcut::new("Find", "<Control>f"),
                Shortcut::new("Find and replace", "<Control>h"),
                Shortcut::new("Move the line up", "<Alt>Up").subtitle("With the lines selected"),
                Shortcut::new("Move the line down", "<Alt>Down")
                    .subtitle("With the lines selected"),
            ],
        ),
        ShortcutsSection::new(
            "View",
            vec![
                Shortcut::new("Zoom in", "<Control>plus <Control>equal"),
                Shortcut::new("Zoom out", "<Control>minus"),
                Shortcut::new("Next tab", "<Control>Page_Down"),
                Shortcut::new("Previous tab", "<Control>Page_Up"),
                Shortcut::new("Full screen", "F11"),
            ],
        ),
    ]
}

/// The keys of a shortcut on keycaps: the text page's.
pub fn hints(t: &TypeScale) -> Node {
    let body = t.style(Type::Body, Weight::Regular);
    let caption = t.style(Type::Caption, Weight::Regular);
    let note = |key: &str, text: &str| -> Node {
        nk::Label::new(key, text, body.clone())
            .ink(Ink::Secondary)
            .wrap()
            .into()
    };
    let hint = |key: &str, title: &str, accel: &str| -> Node {
        nk::ListRow::new(format!("sc/{key}"), title, body.clone())
            .trailing(nk::ShortcutHint::new(
                format!("sc/{key}/keys"),
                accel,
                caption.clone(),
            ))
            .into()
    };
    crate::pages::section(
        "sc-hints",
        "Shortcut hint",
        t,
        nk::Column::new(
            "sc/hints",
            vec![
                nk::Group::new(
                    "sc/hints/group",
                    nk::Column::new(
                        "sc/hints/rows",
                        vec![
                            hint("new", "New window", "<Control>n"),
                            hint("redo", "Redo", "<Shift><Control>z"),
                            hint("back", "Go back", "<Alt>Left"),
                            hint("help", "Help", "F1"),
                            hint("zoom", "Zoom in", "<Control>plus <Control>equal"),
                        ],
                    ),
                )
                .into(),
                note(
                    "sc/hints-note",
                    "Each key on a keycap, the modifiers first and always in one order \
                     (Super, Ctrl, Alt, Shift). Two shortcuts that do the same are shown \
                     with a mark between them. A reader hears each one once, as \
                     \"Ctrl+Shift+Z\". The app writes them as GTK does: <Control><Shift>z.",
                ),
            ],
        )
        .gap(Space::S3)
        .into(),
    )
}

pub fn page(t: &TypeScale, closed: usize) -> Vec<Node> {
    let body = t.style(Type::Body, Weight::Regular);
    let note = |key: &str, text: &str| -> Node {
        nk::Label::new(key, text, body.clone())
            .ink(Ink::Secondary)
            .wrap()
            .into()
    };
    let opened = match closed {
        0 => "Not opened yet".to_owned(),
        1 => "Opened and closed once".to_owned(),
        n => format!("Opened and closed {n} times"),
    };
    vec![crate::pages::section(
        "sc-dialog",
        "Shortcuts dialog",
        t,
        nk::Column::new(
            "sc/dialog",
            vec![
                nk::Row::new(
                    "sc/dialog/row",
                    vec![
                        nk::Button::new(
                            "sc/open",
                            "Keyboard shortcuts",
                            "shortcuts-open",
                            t.style(Type::Small, Weight::Medium),
                        )
                        .into(),
                        nk::Label::new("sc/opened", opened, body.clone()).into(),
                    ],
                )
                .gap(Space::S3)
                .align(nk::Align::Center)
                .into(),
                note(
                    "sc/dialog-note",
                    "A text editor's shortcuts in their sections, in a window of their own \
                         over this one. The search keeps the rows whose name or description \
                         has every word typed. Close, Escape or the window's close button \
                         end it; there is nothing to answer.",
                ),
            ],
        )
        .gap(Space::S3)
        .into(),
    )]
}
