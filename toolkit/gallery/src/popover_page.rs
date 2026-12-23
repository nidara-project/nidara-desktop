// SPDX-License-Identifier: LGPL-3.0-or-later
//! The popovers page (#1275): a button that opens a popup of controls the user acts on,
//! pointing at it. A player's volume (a slider and a switch that stay open while used) and a
//! playlist popover (buttons, one closing it with the choice). Fictional content.
use nk::{FixedState, Ink, Node, Space, Type, TypeScale, Value, Weight, Widget};

/// The app's side: the volume, whether it is muted, and the playlist the song went to.
pub struct Popovers {
    volume: f64,
    muted: bool,
    added: Option<&'static str>,
    date: nk::calendar::Date,
}
impl Default for Popovers {
    fn default() -> Self {
        Self {
            volume: 60.,
            muted: false,
            added: None,
            date: nk::calendar::Date::constant(2024, 2, 29),
        }
    }
}

/// The playlists a song can go to: their key and their name.
const PLAYLISTS: [(&str, &str); 3] = [
    ("morning", "Morning run"),
    ("focus", "Deep focus"),
    ("road", "Road trip"),
];

impl Popovers {
    /// What an action of the page does; false when it is not the page's. True with `close`
    /// when the popover it came from should close.
    pub fn act(&mut self, action: &str, value: Option<Value>) -> Option<bool> {
        match action {
            "pop-volume" => {
                if let Some(v) = value.as_ref().and_then(Value::number) {
                    self.volume = v;
                }
                Some(false)
            }
            "pop-mute" => {
                self.muted = !self.muted;
                Some(false)
            }
            "pop-date" => {
                if let Some(Value::Text(date)) = value {
                    self.date = date.parse().unwrap_or(self.date);
                }
                Some(false)
            }
            _ => {
                let list = action.strip_prefix("pop-add:")?;
                self.added = PLAYLISTS.iter().find(|p| p.0 == list).map(|p| p.1);
                // A choice made: the popover has done its work.
                Some(true)
            }
        }
    }
}

/// The button in each state, showing its glyph or, with `label`, a value.
fn states(key: &str, label: Option<&str>) -> nk::Row {
    let one = |id: &str| {
        let b = nk::PopoverButton::new(
            format!("{key}/{id}"),
            id,
            "nd-audio-volume-high",
            nk::Button::new(format!("{key}/{id}/b"), "A control", "noop"),
        );
        match label {
            Some(text) => b.label(text),
            None => b,
        }
    };
    nk::Row::new(
        key,
        vec![
            one("Rest").into(),
            one("Hover").shown(FixedState::Hover).into(),
            one("Held").shown(FixedState::Press).into(),
            one("Focus").shown(FixedState::Focus).into(),
            one("Disabled").enabled(false).into(),
        ],
    )
    .gap(Space::S3)
}

pub fn page(m: &Popovers, t: &TypeScale) -> Vec<Node> {
    let body = t.style(Type::Body, Weight::Regular);
    let note = |key: &str, text: &str| -> Node {
        nk::Label::new(key, text, body.clone())
            .ink(Ink::Secondary)
            .wrap()
            .into()
    };
    let volume = nk::Column::new(
        "pop/volume/content",
        vec![
            nk::Slider::new(
                "pop/volume/slider",
                "Volume",
                "pop-volume",
                nk::SliderRange::new(0., 100., 1., m.volume).unit(" %"),
            )
            .enabled(!m.muted)
            .into(),
            nk::ListRow::new("pop/volume/mute", "Mute")
                .trailing(nk::Switch::new(
                    "pop/volume/mute/switch",
                    "Mute",
                    "pop-mute",
                    m.muted,
                ))
                .into(),
        ],
    )
    .gap(Space::S3);
    let playlists = nk::Column::new(
        "pop/add/content",
        PLAYLISTS
            .iter()
            .map(|&(key, name)| {
                nk::Button::new(format!("pop/add/{key}"), name, format!("pop-add:{key}")).into()
            })
            .collect(),
    )
    .gap(Space::S2);
    let state = if m.muted {
        "Muted".to_owned()
    } else {
        format!("Volume {:.0} %", m.volume)
    };
    let added = m
        .added
        .map_or("in no playlist".to_owned(), |s| format!("in {s}"));
    vec![
        crate::pages::section(
            "pop-controls",
            "A popover of controls",
            t,
            nk::Column::new(
                "pop/controls-col",
                vec![
                    nk::Row::new(
                        "pop/date-row",
                        vec![
                            nk::PopoverButton::new(
                                "pop/date",
                                "Date",
                                "nd-pan-down",
                                nk::Calendar::new("pop/calendar", "pop-date", m.date),
                            )
                            .label(m.date.to_string())
                            .width(200.)
                            .into(),
                        ],
                    )
                    .into(),
                    nk::Row::new(
                        "pop/player",
                        vec![
                            nk::PopoverButton::new(
                                "pop/volume",
                                "Volume",
                                "nd-audio-volume-high",
                                volume,
                            )
                            .tooltip("Volume")
                            .into(),
                            nk::PopoverButton::new(
                                "pop/add",
                                "Add to playlist",
                                "nd-clipboard-list",
                                playlists,
                            )
                            .tooltip("Add to playlist")
                            .into(),
                            nk::Label::new("pop/state", format!("{state} · {added}"), body.clone())
                                .into(),
                        ],
                    )
                    .gap(Space::S2)
                    .align(nk::Align::Center)
                    .into(),
                    note(
                        "pop/controls-note",
                        "A press on a button opens its popover, pointing at it. The volume \
                         popover stays open while its slider and switch are used; a playlist \
                         chosen in Add to playlist closes it. A press outside, the button again or \
                         Escape closes it. From the keyboard, Enter opens it with its first \
                         control focused, and Tab moves among its controls.",
                    ),
                ],
            )
            .gap(Space::S3)
            .into(),
        ),
        crate::pages::section(
            "pop-states",
            "Its button, with a glyph or with the value it edits: rest, hover, held or open, focus, disabled",
            t,
            nk::Column::new(
                "pop/states",
                vec![
                    states("pop/s/glyph", None).into(),
                    states("pop/s/label", Some("Today")).into(),
                ],
            )
            .gap(Space::S3)
            .into(),
        ),
        crate::pages::on_glass("pop", t, |k| vec![states(&k("glyph"), None).into()]),
        crate::pages::section(
            "pop-kinds",
            "Tooltip, popover, menu",
            t,
            note(
                "pop/kinds-note",
                "A tooltip only says something, and takes no click. A popover holds controls \
                 the user acts on. A menu is a popover whose content is a list of commands: \
                 the two open on the same popup, and look and close alike.",
            ),
        ),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_volume_stays_open_and_a_playlist_chosen_closes_its_popover() {
        let mut m = Popovers::default();
        assert_eq!(m.act("pop-volume", Some(Value::Number(25.))), Some(false));
        assert_eq!(m.volume, 25.);
        assert_eq!(m.act("pop-mute", None), Some(false));
        assert!(m.muted);
        assert_eq!(m.act("pop-add:focus", None), Some(true));
        assert_eq!(m.added, Some("Deep focus"));
        assert_eq!(m.act("other", None), None);
    }
}
