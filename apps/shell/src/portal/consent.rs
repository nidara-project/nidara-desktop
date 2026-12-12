// SPDX-License-Identifier: GPL-3.0-or-later
//! The consent question: may this app use what it asked for? A system dialog of the kit, in
//! the shared prompt slot. The portal frontend words the title and subtitle in the user's
//! language and names the app; `body` is the reason the app gave, when it gave one.
//! Remembering the answer is xdg-desktop-portal's (its permission store), not ours.
use super::run::{Prompt, ask};
use nk::assemblies::{Dialog, DialogAnswer, DialogButton};
use nk::{Activated, CheckButton, Column, Label, Node, Space, Type, Value, Weight, Window};
use nk_platform::exports::Exports;
use std::collections::HashMap;
use zbus::zvariant::OwnedValue;

/// A check box the app asked about: the only kind of choice Access prompts use in practice.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Choice {
    pub id: String,
    pub label: String,
    pub on: bool,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct Question {
    pub title: String,
    pub subtitle: String,
    pub body: String,
    pub choices: Vec<Choice>,
    /// Choices with options are not drawn: their initial value goes back unchanged.
    pub fixed: Vec<(String, String)>,
    pub deny: Option<String>,
    pub grant: Option<String>,
}

#[derive(Debug, PartialEq)]
pub(crate) enum Answer {
    Granted(Vec<(String, String)>),
    Refused(Vec<(String, String)>),
    /// Withdrawn, locked, or the dialog could not open: denied, never granted.
    Ended,
}

type Choices = Vec<(String, String, Vec<(String, String)>, String)>;

impl Question {
    /// What the portal backend sent, with the spec's `choices` (`a(ssa(ss)s)`), `deny_label`
    /// and `grant_label`. Anything else in `options` is not ours to read.
    pub(crate) fn read(
        title: String,
        subtitle: String,
        body: String,
        options: &HashMap<String, OwnedValue>,
    ) -> Self {
        let text = |key: &str| {
            options
                .get(key)
                .and_then(|v| String::try_from(v.try_clone().ok()?).ok())
                .filter(|s| !s.trim().is_empty())
        };
        let mut question = Self {
            title,
            subtitle,
            body,
            deny: text("deny_label"),
            grant: text("grant_label"),
            ..Self::default()
        };
        let choices = options
            .get("choices")
            .and_then(|v| Choices::try_from(v.try_clone().ok()?).ok())
            .unwrap_or_default();
        for (id, label, values, initial) in choices {
            if values.is_empty() {
                question.choices.push(Choice {
                    id,
                    label,
                    on: initial == "true",
                });
            } else {
                eprintln!(
                    "nidara-shell: consent choice {id:?} has {} options, not drawn; answering its initial {initial:?}",
                    values.len()
                );
                question.fixed.push((id, initial));
            }
        }
        question
    }

    fn answered(&self) -> Vec<(String, String)> {
        self.choices
            .iter()
            .map(|c| (c.id.clone(), c.on.to_string()))
            .collect()
    }
}

struct Model {
    question: Question,
    changed: bool,
}

impl Prompt for Model {
    type Answer = Answer;

    fn content(&mut self, host: &Window, _exports: &Exports) -> Node {
        let body = host.look().types.style(Type::Body, Weight::Regular);
        let mut rows: Vec<Node> = Vec::new();
        if !self.question.subtitle.is_empty() {
            rows.push(
                Label::new(
                    "consent/subtitle",
                    self.question.subtitle.clone(),
                    body.clone(),
                )
                .lines(4)
                .into(),
            );
        }
        if !self.question.body.is_empty() {
            rows.push(
                Label::new("consent/body", self.question.body.clone(), body)
                    .lines(6)
                    .into(),
            );
        }
        for (i, choice) in self.question.choices.iter().enumerate() {
            let key = format!("consent/choice/{i}");
            rows.push(CheckButton::new(key.clone(), choice.label.clone(), key, choice.on).into());
        }
        Column::new("consent", rows).gap(Space::S3).into()
    }

    fn activated(&mut self, action: Activated) {
        let Some(i) = action
            .action
            .strip_prefix("consent/choice/")
            .and_then(|i| i.parse::<usize>().ok())
        else {
            return;
        };
        if let Some(choice) = self.question.choices.get_mut(i) {
            choice.on = match action.value {
                Some(Value::Bool(on)) => on,
                _ => !choice.on,
            };
            self.changed = true;
        }
    }

    fn take_changed(&mut self) -> bool {
        std::mem::take(&mut self.changed)
    }

    fn buttons(&self, exports: &Exports) -> Vec<DialogButton> {
        let text = |key| crate::i18n::text_for(exports, key);
        vec![
            DialogButton {
                id: "deny".into(),
                label: self
                    .question
                    .deny
                    .clone()
                    .unwrap_or_else(|| text("consent.deny")),
                default: false,
                cancel: true,
                destructive: false,
                enabled: true,
            },
            DialogButton {
                id: "grant".into(),
                label: self
                    .question
                    .grant
                    .clone()
                    .unwrap_or_else(|| text("consent.allow")),
                default: true,
                cancel: false,
                destructive: false,
                enabled: true,
            },
        ]
    }

    fn answer(&self, response: Option<&DialogAnswer>) -> Answer {
        match response {
            Some(DialogAnswer::Button(id)) if id == "grant" => {
                Answer::Granted(self.question.answered())
            }
            Some(_) => Answer::Refused(self.question.answered()),
            None => Answer::Ended,
        }
    }

    fn ended(&self) -> Answer {
        Answer::Ended
    }
}

/// Ask; the answer arrives once, `Ended` whenever the user did not answer.
pub(crate) fn open(
    status: std::sync::Arc<crate::shell1::Status>,
    question: Question,
    withdrawn: async_channel::Receiver<()>,
) -> async_channel::Receiver<Answer> {
    let title = question.title.clone();
    ask(
        status,
        "consent",
        withdrawn,
        Model {
            question,
            changed: false,
        },
        move |exports| Dialog {
            title,
            close_label: crate::i18n::text_for(exports, "settings.window.close"),
            buttons: Vec::new(),
        },
        (440, 385),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use zbus::zvariant::Value as ZValue;

    fn options(choices: Choices, deny: &str) -> HashMap<String, OwnedValue> {
        let mut o = HashMap::new();
        o.insert(
            "choices".to_owned(),
            OwnedValue::try_from(ZValue::from(choices)).unwrap(),
        );
        o.insert(
            "deny_label".to_owned(),
            OwnedValue::try_from(ZValue::from(deny)).unwrap(),
        );
        o
    }

    #[test]
    fn check_boxes_are_drawn_and_choices_with_options_keep_their_initial_value() {
        let q = Question::read(
            "Use the camera?".into(),
            "Cheese asks".into(),
            String::new(),
            &options(
                vec![
                    ("remember".into(), "Remember".into(), vec![], "true".into()),
                    (
                        "quality".into(),
                        "Quality".into(),
                        vec![("hi".into(), "High".into())],
                        "hi".into(),
                    ),
                ],
                "No",
            ),
        );
        assert_eq!(
            q.choices,
            vec![Choice {
                id: "remember".into(),
                label: "Remember".into(),
                on: true
            }]
        );
        assert_eq!(q.fixed, vec![("quality".into(), "hi".into())]);
        assert_eq!(q.deny.as_deref(), Some("No"));
        assert_eq!(q.grant, None, "absent: the shell's own label");
    }

    #[test]
    fn only_allow_grants() {
        let m = Model {
            question: Question {
                choices: vec![Choice {
                    id: "remember".into(),
                    label: String::new(),
                    on: false,
                }],
                ..Question::default()
            },
            changed: false,
        };
        let remember = vec![("remember".to_owned(), "false".to_owned())];
        assert_eq!(
            m.answer(Some(&DialogAnswer::Button("grant".into()))),
            Answer::Granted(remember.clone())
        );
        assert_eq!(
            m.answer(Some(&DialogAnswer::Button("deny".into()))),
            Answer::Refused(remember.clone())
        );
        assert_eq!(
            m.answer(Some(&DialogAnswer::Cancel)),
            Answer::Refused(remember)
        );
        assert_eq!(m.answer(None), Answer::Ended, "closed without an answer");
    }
}
