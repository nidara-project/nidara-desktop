// SPDX-License-Identifier: LGPL-3.0-or-later
//! The tooltips page (#1275, #1186): what a control says of itself when the pointer rests on
//! it or the keyboard reaches it, in its two looks: pointing, for a row of alike icons (a
//! player's buttons, as the dock's), and plain, the default (a field, a long one that wraps).
//! Fictional content.
use nk::{Ink, Node, Space, TypeScale, Widget};

/// A button that is only an icon, in a row of alike ones: a reader calls it `name`, the
/// tooltip says more and points at the one it names.
fn icon_button(key: &str, name: &str, glyph: &str, tip: &str) -> nk::Button {
    nk::Button::icon(key, name, glyph, "noop")
        .glass()
        .pointing_tooltip(tip)
}

pub fn page(t: &TypeScale) -> Vec<Node> {
    let note = |key: &str, text: &str| -> Node {
        nk::Label::new(key, text).ink(Ink::Secondary).wrap().into()
    };
    vec![
        crate::pages::section(
            "tt-player",
            "Pointing: a row of icons",
            t,
            nk::Column::new(
                "tt/player-col",
                vec![
                    nk::Row::new(
                        "tt/player",
                        vec![
                            icon_button(
                                "tt/back",
                                "Previous",
                                "nd-media-skip-backward",
                                "Previous song",
                            )
                            .into(),
                            icon_button(
                                "tt/play",
                                "Play",
                                "nd-media-playback-start",
                                "Play “Northern Lights”",
                            )
                            .into(),
                            icon_button("tt/next", "Next", "nd-media-skip-forward", "Next song")
                                .into(),
                            icon_button(
                                "tt/record",
                                "Record",
                                "nd-media-record",
                                "Recording needs a microphone",
                            )
                            .enabled(false)
                            .into(),
                        ],
                    )
                    .gap(Space::S2)
                    .into(),
                    note(
                        "tt/player-note",
                        "Rest the pointer on a button: after a moment it says what it does, \
                         pointing at the one it names among buttons that look alike, as the \
                         dock's. Move to the next one and it answers at once. A disabled button \
                         still says why. A press closes it.",
                    ),
                ],
            )
            .gap(Space::S3)
            .into(),
        ),
        crate::pages::section(
            "tt-field",
            "Plain: a field and a long tooltip",
            t,
            nk::Column::new(
                "tt/field-col",
                vec![
                    nk::Entry::new("tt/name", "Playlist name", "noop", String::new())
                        .placeholder("Playlist name")
                        .tooltip("Up to 40 characters")
                        .into(),
                    nk::Button::new("tt/sync", "Sync library", "noop")
                        .tooltip(
                            "Looks for new songs in the Music folder and in the folders you \
                             added, and removes the ones that are gone. Your playlists stay \
                             as they are.",
                        )
                        .into(),
                    note(
                        "tt/field-note",
                        "The usual tooltip has no pointer: it stands a little apart, below what \
                         it names. Tab to a control and its tooltip shows too. A long one wraps. \
                         A reader hears a tooltip as the control's description. Neither kind \
                         takes a click: what does is a popover.",
                    ),
                ],
            )
            .gap(Space::S3)
            .into(),
        ),
        crate::pages::section(
            "tt-cut",
            "A text that does not fit",
            t,
            nk::Column::new(
                "tt/cut-col",
                vec![
                    nk::Label::new("tt/cut", "Quarterly accounts, corrected and signed.pdf")
                        .lines(1)
                        .width(180.)
                        .into(),
                    nk::Label::new("tt/whole", "Accounts.pdf")
                        .lines(1)
                        .width(180.)
                        .into(),
                    note(
                        "tt/cut-note",
                        "A name cut short says the whole of itself, with nothing asked of the \
                         app. One that fits shows no tooltip: it would say it twice.",
                    ),
                ],
            )
            .gap(Space::S3)
            .into(),
        ),
    ]
}
