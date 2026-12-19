// SPDX-License-Identifier: GPL-3.0-or-later
//! Pure presentation shared with the isolated visual fixture. No conversation or ticket.
use nk::assemblies::DialogButton;
use nk::{Column, DropDown, Expander, Image, Label, Node, Row, Space, Type, Weight, Window};
const LOCK_ICON: &str = "nd-system-lock-screen";

pub struct Form<'a> {
    pub icon: &'a str,
    pub message: &'a str,
    pub names: &'a [String],
    pub user: usize,
    pub input: Option<(String, Node)>,
    pub feedback: Vec<&'a str>,
    pub failed: bool,
    pub action: &'a str,
    pub details: &'a [(String, String)],
    pub expanded: bool,
    pub text: &'a dyn Fn(&str) -> String,
}
impl Form<'_> {
    pub fn content(self, host: &Window) -> Node {
        let body = host.look().types.style(Type::Body, Weight::Regular);
        let label = |key: &str, text: String| -> Node {
            Label::new(key, text, body.clone()).lines(3).into()
        };
        let icon = self.icon;
        let icon = if !icon.is_empty()
            && icon.len() <= 96
            && icon
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))
        {
            Image::new("polkit/icon", icon, host.look().frame.icon).app_theme(LOCK_ICON)
        } else {
            Image::new("polkit/icon", LOCK_ICON, host.look().frame.icon)
        };
        let mut fields = vec![
            Row::new(
                "polkit/intro",
                vec![icon.into(), label("polkit/message", self.message.into())],
            )
            .align(nk::Align::Center)
            .gap(Space::S2)
            .into(),
        ];
        let user_label = (self.text)("shell.prompt.polkit.account");
        if self.names.len() > 1 {
            fields.push(
                DropDown::new(
                    "polkit/account",
                    user_label,
                    "account",
                    self.names.to_vec(),
                    self.user,
                )
                .into(),
            );
        } else {
            fields.push(label(
                "polkit/account",
                format!("{user_label} · {}", self.names[self.user]),
            ));
        }
        if let Some((prompt, field)) = self.input {
            fields.push(label("polkit/question", prompt));
            fields.push(field);
        }
        for (index, line) in self.feedback.into_iter().flat_map(str::lines).enumerate() {
            fields.push(label(&format!("polkit/status/{index}"), line.into()));
        }
        if self.failed {
            fields.push(label(
                "polkit/retry",
                (self.text)("shell.prompt.polkit.retry"),
            ));
        }
        let mut details = vec![label("polkit/action", self.action.into())];
        for (i, (key, value)) in self.details.iter().enumerate() {
            details.push(label(
                &format!("polkit/detail/{i}"),
                format!("{key} · {value}"),
            ));
        }
        fields.push(
            Expander::new(
                "polkit/details",
                (self.text)("shell.prompt.polkit.details"),
                "details",
                self.expanded,
            )
            .child(Column::new("polkit/details/body", details).gap(Space::S1))
            .into(),
        );
        Column::new("polkit/body", fields).gap(Space::S3).into()
    }
}
pub fn buttons(text: impl Fn(&str) -> String, enabled: bool) -> Vec<DialogButton> {
    vec![
        DialogButton {
            id: "cancel".into(),
            label: text("settings.native.cancel"),
            default: false,
            cancel: true,
            destructive: false,
            enabled: true,
        },
        DialogButton {
            id: "authenticate".into(),
            label: text("shell.prompt.polkit.authenticate"),
            default: true,
            cancel: false,
            destructive: false,
            enabled,
        },
    ]
}
