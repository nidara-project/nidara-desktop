// SPDX-License-Identifier: LGPL-3.0-or-later
//! The kit's notification card (#1156 step 3, point 5): one notification on its own glass —
//! the app's icon, the title with its age, the body, an optional thumbnail or a picture across
//! the card, its actions and its close. The notification centre's, and any surface's that
//! lists notices. `toolkit/tokens/notification.json` holds every measure; the surface says
//! only what the notice is and what each press reports.
use crate::style::NotificationStyle;
use nk_text::TextStyle;
use nk_view::{
    Align, Button, Column, Corner, Frame, Image, Ink, Key, Label, Node, Overlay, Padding,
    Placeholder, Row, Space, Wash, prelude::*,
};

/// One action of a notification: a labelled button under its text.
#[derive(Clone, Debug)]
pub struct NotificationAction {
    pub key: Key,
    pub label: String,
    /// What it reports when activated.
    pub action: String,
}

/// One notification on its own glass. Its keys are `{id}/…`: the pane `{id}/pane`, and the
/// slots its surface paints — `{id}/app` (the app's icon), `{id}/thumb` (the thumbnail) and
/// `{id}/hero` (the picture across an open card). The whole card is one button; its close
/// shows on hover, and a swipe does what the close does.
#[must_use]
pub struct NotificationCard<'a> {
    id: String,
    style: &'a NotificationStyle,
    base: &'a TextStyle,
    title: String,
    age: String,
    body: String,
    error: String,
    name: Option<String>,
    description: String,
    open: String,
    close: (String, String),
    count: Option<usize>,
    more: Option<(bool, String)>,
    actions: Vec<NotificationAction>,
    icon: String,
    thumbnail: bool,
    thumbnail_picture: Option<String>,
    hero: Option<f64>,
    announced: Option<bool>,
    actions_shown: bool,
}

impl<'a> NotificationCard<'a> {
    /// A card titled `title`, `age` old (already written: "now", "5 min").
    pub fn new(
        id: impl Into<String>,
        title: impl Into<String>,
        age: impl Into<String>,
        style: &'a NotificationStyle,
        base: &'a TextStyle,
    ) -> Self {
        Self {
            id: id.into(),
            style,
            base,
            title: title.into(),
            age: age.into(),
            body: String::new(),
            error: String::new(),
            name: None,
            description: String::new(),
            open: String::new(),
            close: (String::new(), String::new()),
            count: None,
            more: None,
            actions: vec![],
            icon: String::new(),
            thumbnail: false,
            thumbnail_picture: None,
            hero: None,
            announced: None,
            actions_shown: false,
        }
    }
    /// The body under the title: two lines however short folded (every card of its kind one
    /// height), more open.
    pub fn body(mut self, body: impl Into<String>) -> Self {
        self.body = body.into();
        self
    }
    /// Why the notice's last action failed, under its text.
    pub fn error(mut self, error: impl Into<String>) -> Self {
        self.error = error.into();
        self
    }
    /// What the card reports when pressed, and its name for readers (default: its title).
    pub fn open(mut self, action: impl Into<String>, name: impl Into<String>) -> Self {
        self.open = action.into();
        self.name = Some(name.into());
        self
    }
    /// What a reader hears after the name (the age, the body): they are inside the card's
    /// control, so they are not labels of their own.
    pub fn description(mut self, said: impl Into<String>) -> Self {
        self.description = said.into();
        self
    }
    /// What the close and a swipe report, and the close's name.
    pub fn close(mut self, action: impl Into<String>, name: impl Into<String>) -> Self {
        self.close = (action.into(), name.into());
        self
    }
    /// The card fronts a folded group of `n`: shown after its age.
    pub fn count(mut self, n: usize) -> Self {
        self.count = Some(n);
        self
    }
    /// The card opens and folds: `expanded` or not, and what its chevron reports. The chevron
    /// shows on hover in the age's place, so the title line never moves.
    pub fn more(mut self, expanded: bool, action: impl Into<String>) -> Self {
        self.more = Some((expanded, action.into()));
        self
    }
    /// Its actions, shown when open.
    pub fn actions(mut self, actions: Vec<NotificationAction>) -> Self {
        self.actions = actions;
        self
    }
    /// The app's icon by its themed name, instead of the slot its surface paints.
    pub fn icon(mut self, name: impl Into<String>) -> Self {
        self.icon = name.into();
        self
    }
    /// A thumbnail right of the text (`{id}/thumb`), unless a picture spans the card.
    pub fn thumbnail(mut self) -> Self {
        self.thumbnail = true;
        self
    }
    /// The thumbnail, from a picture the host was given under `id`.
    pub fn thumbnail_picture(mut self, id: impl Into<String>) -> Self {
        self.thumbnail = true;
        self.thumbnail_picture = Some(id.into());
        self
    }
    /// Open, a picture `height` tall across the card under its text (`{id}/hero`), with the
    /// actions under it; see `NotificationStyle::hero_height`.
    pub fn hero(mut self, height: f64) -> Self {
        self.hero = Some(height);
        self
    }

    /// A reader is told of it as it appears, by its name (a banner): an alert when `alert`
    /// (an urgent notice), else a notification. A card listed in a history is not.
    pub fn announced(mut self, alert: bool) -> Self {
        self.announced = Some(alert);
        self
    }
    /// Its actions show folded too, under its text (a banner, which never opens).
    pub fn actions_shown(mut self) -> Self {
        self.actions_shown = true;
        self
    }

    fn text(&self, size: f32, weight: f32) -> TextStyle {
        TextStyle {
            size,
            weight,
            line_height: self.style.line_height,
            ..self.base.clone()
        }
    }
}

impl From<NotificationCard<'_>> for Node {
    fn from(c: NotificationCard<'_>) -> Node {
        let s = c.style;
        let id = &c.id;
        let k = |part: &str| format!("{id}/{part}");
        let pane = k("pane");
        let expanded = c.more.as_ref().is_some_and(|(open, _)| *open);
        let hero = c.hero.filter(|_| expanded);
        let age = Label::new(k("age"), c.age.clone())
            .style(c.text(s.age, 400.))
            .ink(Ink::Dim);
        let age: Node = match &c.more {
            Some((open, action)) => Overlay::new(k("when"), age.hidden_with(pane.clone()))
                .layer(
                    Align::Center,
                    Align::Center,
                    Padding::default(),
                    Button::with_child(
                        k("more"),
                        if *open { "Show less" } else { "Show more" },
                        action.clone(),
                        Image::new(
                            k("more/icon"),
                            if *open { "nd-pan-up" } else { "nd-pan-down" },
                            s.glyph,
                        ),
                    )
                    .revealed_with(pane.clone()),
                )
                .into(),
            None => age.into(),
        };
        let mut head: Vec<Node> = vec![
            Label::new(k("title"), c.title.clone())
                .style(c.text(s.title, s.title_weight))
                .lines(1)
                .grow()
                .into(),
            age,
        ];
        if let Some(n) = c.count {
            head.push(
                Label::new(k("count"), n.to_string())
                    .style(c.text(s.count, s.count_weight))
                    .ink(Ink::Secondary)
                    .into(),
            );
        }
        let mut text: Vec<Node> = vec![
            Row::new(k("head"), head)
                .gap(Space::S2)
                .align(Align::Center)
                .into(),
        ];
        if !c.body.is_empty() {
            text.push(
                Label::new(k("body"), c.body.clone())
                    .style(c.text(s.body, 400.))
                    .lines(if expanded {
                        s.lines_open
                    } else {
                        s.lines_folded
                    })
                    .reserve(if expanded { 0 } else { s.lines_folded })
                    .ink(Ink::Secondary)
                    .into(),
            );
        }
        let mut actions = ((expanded || c.actions_shown) && !c.actions.is_empty()).then(|| {
            Row::new(
                k("actions"),
                c.actions
                    .iter()
                    .map(|a| {
                        let key = a.key.0.clone();
                        Button::with_child(
                            a.key.clone(),
                            a.label.clone(),
                            a.action.clone(),
                            Row::new(
                                format!("{key}/pad"),
                                vec![
                                    Label::new(format!("{key}/text"), a.label.clone())
                                        .style(c.text(s.action, 400.))
                                        .lines(1)
                                        .into(),
                                ],
                            )
                            .padding(Padding::symmetric(Space::S1, Space::S3)),
                        )
                        .into()
                    })
                    .collect(),
            )
            .gap(Space::S2)
        });
        if hero.is_none()
            && let Some(row) = actions.take()
        {
            text.push(row.into());
        }
        if !c.error.is_empty() {
            text.push(
                Label::new(k("error"), c.error.clone())
                    .style(c.text(s.error, 400.))
                    .lines(s.lines_error)
                    .into(),
            );
        }
        let mut row: Vec<Node> = vec![
            Image::new(k("app"), c.icon, s.art).into(),
            Column::new(k("text"), text).gap(Space::S1).grow().into(),
        ];
        if hero.is_none() && c.thumbnail {
            row.push(match c.thumbnail_picture {
                Some(id) => Image::new(k("thumb"), id, s.art).picture().into(),
                None => Image::new(k("thumb"), "", s.art).into(),
            });
        }
        let mut body: Vec<Node> = vec![
            Row::new(k("row"), row)
                .gap(Space::S3)
                .align(Align::Center)
                .into(),
        ];
        if let Some(h) = hero {
            body.push(Placeholder::new(k("hero"), h).into());
        }
        body.extend(actions.map(Node::from));
        let corner = Corner::Token(s.corner);
        let (close_action, close_name) = c.close;
        let name = c.name.unwrap_or(c.title);
        let announced = c
            .announced
            .map(|alert| (name.clone(), c.description.clone(), alert));
        let content = Button::with_child(
            k("card"),
            name,
            c.open,
            Column::new(k("body-col"), body)
                .gap(Space::S3)
                .padding(Padding::all(Space::S3)),
        )
        .description(c.description)
        .wash(Wash::None)
        .corner(corner)
        .swipe(close_action.clone());
        let close = Button::with_child(
            k("close"),
            close_name,
            close_action,
            Row::new(
                k("close/pad"),
                vec![Image::new(k("close/icon"), "nd-window-close", s.glyph).into()],
            )
            .padding(Padding::all(Space::S1)),
        )
        .wash(Wash::Destructive)
        .revealed_with(pane.clone());
        let pane = Frame::new(
            pane,
            corner,
            Overlay::new(k("over"), content).layer(
                Align::Start,
                Align::Start,
                Padding {
                    top: Some(Space::S1),
                    left: Some(Space::S1),
                    ..Padding::default()
                },
                close,
            ),
        )
        .glass_kind(nk_view::GlassKind::ControlCenter);
        match announced {
            Some((name, said, alert)) => pane.notice(name, said, alert).into(),
            None => pane.into(),
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::LibraryTokens;
    use crate::assemblies::*;
    use nk_view::*;
    use std::time::Instant;

    fn tree(card: Node) -> nk_a11y::Tree {
        let mut s = ViewState::new(100);
        let tokens = nk_view::testing::tokens();
        s.layout(
            &card,
            (360., 400.),
            1.,
            tokens.with_types(&nk_view::testing::types()),
            &mut nk_view::testing::backend(),
            Instant::now(),
        );
        s.semantics(nk_a11y::Node::new(1, nk_a11y::Role::Window, "Test"), 2)
    }

    fn card<'a>(
        tokens: &'a crate::NotificationStyle,
        base: &'a nk_text::TextStyle,
    ) -> NotificationCard<'a> {
        NotificationCard::new("n1", "Hello", "now", tokens, base)
            .body("A body")
            .description("now, A body")
            .open("open", "Mail: Hello")
            .close("close", "Close")
            .actions(vec![NotificationAction {
                key: "n1/act/reply".into(),
                label: "Reply".into(),
                action: "reply".into(),
            }])
    }

    #[test]
    fn an_announced_card_is_a_notice_a_reader_is_told_of_and_a_listed_one_is_not() {
        let tokens = nk_view::testing::tokens().notification();
        let base = nk_text::TextStyle::default();
        let role = |t: &nk_a11y::Tree, name: &str| {
            t.nodes
                .values()
                .find(|n| n.name == name && n.role != nk_a11y::Role::Button)
                .map(|n| n.role)
        };
        let listed = tree(card(&tokens, &base).into());
        assert_eq!(
            role(&listed, "Mail: Hello"),
            None,
            "a history's card is a plain panel"
        );
        assert!(
            !listed.nodes.values().any(|n| n.name == "Reply"),
            "folded, its actions do not show"
        );
        let banner = tree(card(&tokens, &base).announced(false).actions_shown().into());
        assert_eq!(
            role(&banner, "Mail: Hello"),
            Some(nk_a11y::Role::Notification)
        );
        let notice = banner
            .nodes
            .values()
            .find(|n| n.role == nk_a11y::Role::Notification)
            .unwrap();
        assert_eq!(
            notice.description, "now, A body",
            "what the card says, on the notice"
        );
        assert!(banner.nodes.values().any(|n| n.name == "Reply"));
        let urgent = tree(card(&tokens, &base).announced(true).into());
        assert_eq!(role(&urgent, "Mail: Hello"), Some(nk_a11y::Role::Alert));
    }
}
