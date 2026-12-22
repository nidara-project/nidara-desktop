// SPDX-License-Identifier: GPL-3.0-or-later
use super::i18n::{t, tf};
use super::region::*;
use super::{location::Detection, model::*};
use nk::{Ink, Node, Padding, Space, Type, Weight, WindowContent, WindowStyle, prelude::*};

/// Where a list in the language's own order shows a choice.
fn shown(order: &[usize], choice: usize) -> usize {
    order.iter().position(|&i| i == choice).unwrap_or(0)
}

struct Page<'a> {
    look: &'a WindowStyle,
    model: &'a Model,
}
impl Page<'_> {
    fn style(&self, size: Type) -> nk_text::TextStyle {
        self.look.types.style(size, Weight::Regular)
    }
    fn intro(&self, title: &str, hint: &str) -> Node {
        nk::Column::new(
            "intro",
            vec![
                nk::Label::new(
                    "heading",
                    title,
                    self.look.types.style(Type::Title1, Weight::Bold),
                )
                .wrap()
                .into(),
                nk::Label::new("hint", hint, self.style(Type::Body))
                    .ink(Ink::Secondary)
                    .wrap()
                    .into(),
            ],
        )
        .gap(Space::S2)
        .into()
    }
    fn section(&self, id: &str, title: &str, rows: Vec<Node>) -> nk::Section {
        nk::Section::new(
            format!("{id}/section"),
            nk::Label::new(
                format!("{id}/label"),
                title,
                self.look.types.style(Type::Small, Weight::Semibold),
            ),
            nk::Group::new(
                format!("{id}/group"),
                nk::Column::new(format!("{id}/rows"), rows),
            ),
        )
    }
    /// The date with its calendar and the time, as wide as the choices above them. They can be
    /// corrected until the network keeps the clock.
    fn clock(&self, zone: &Zone, width: f64) -> Node {
        let m = self.model;
        let body = self.style(Type::Body);
        let Ok(now) = m.clock.now().in_tz(zone.id) else {
            return nk::Label::new("time", "—", body).into();
        };
        let words = places();
        let date = now.date();
        let day = nk::Label::new(
            "date-text",
            now.strftime(words.date).to_string(),
            body.clone(),
        )
        .ink(if m.clock.synced {
            Ink::Secondary
        } else {
            Ink::Primary
        })
        .grow();
        let mut line: Vec<Node> = vec![day.into()];
        if !m.clock.synced {
            let days = std::array::from_fn(|i| words.weekdays[(i + words.week) % 7].into());
            let first = nk::calendar::Weekday::Monday.wrapping_add(words.week as i64);
            let (year, month) = (date.year(), words.months[date.month() as usize - 1]);
            // Where the year is written first, the heading is too.
            let title = if words.date.starts_with("%Y") {
                format!("{year}年{month}")
            } else {
                format!("{month} {year}")
            };
            let calendar = nk::Calendar::new("calendar", "date", date, body.clone())
                .weekdays(first, days)
                .heading(title, t("region.previous"), t("region.next"));
            line.push(
                nk::PopoverButton::new("date", t("region.date"), "nd-pan-down", calendar).into(),
            );
        }
        let time = now.strftime("%H:%M").to_string();
        line.push(
            nk::TimeField::new("time", t("region.clock"), "clock", &time, body)
                .enabled(!m.clock.synced)
                .into(),
        );
        nk::Row::new("clock-fields", line)
            .align(nk::Align::Center)
            .gap(Space::S2)
            .width(width)
            .into()
    }
    fn detection(&self) -> Node {
        let m = self.model;
        let label = |id: &str, text: &str| nk::Label::new(id, text, self.style(Type::Body));
        let button = |id: &str, text: &str| nk::Button::new(id, text, id, self.style(Type::Small));
        let mut line = Vec::new();
        if m.online {
            match m.detection {
                Detection::Idle => line.push(
                    button("detect", t("region.detect"))
                        .tooltip(t("region.detect-hint"))
                        .into(),
                ),
                Detection::Waiting => {
                    line.push(button("dismiss", t("region.detect-cancel")).into())
                }
                Detection::Failed => {
                    line.push(
                        label("failed", t("region.detect-none"))
                            .ink(Ink::Secondary)
                            .into(),
                    );
                    line.push(button("detect", t("region.detect-retry")).into());
                }
                Detection::Suggest(p) => {
                    line = vec![
                        label(
                            "suggestion",
                            &tf("region.suggestion", &[("place", &name(p))]),
                        )
                        .wrap()
                        .grow()
                        .into(),
                        button("dismiss", t("region.dismiss")).into(),
                        button("accept", t("region.accept"))
                            .appearance(nk::ButtonAppearance::Default)
                            .into(),
                    ];
                }
            }
        }
        nk::Row::new("clock", line)
            .align(nk::Align::Center)
            .gap(Space::S3)
            .padding(Padding::symmetric(Space::S1, Space::S3))
            .into()
    }
    /// The map, and in its corner the chosen country with its time.
    fn map(&self) -> Node {
        let m = self.model;
        let place = (m.region, m.zone);
        // The extra height goes primarily to the map. Leave room for the chrome, the heading,
        // the two panels and their spacing.
        let (h, room) = (m.room.height(), m.room);
        let reserved = if room.wide() {
            445. + ((h - 680.) * 0.30).clamp(0., 120.)
        } else {
            625.
        };
        // The note on switching keyboards may take a second line.
        let reserved = if m.choice().is_some_and(|k| !k.latin) {
            reserved + 18.
        } else {
            reserved
        };
        let now = zone(place).time(m.clock.now());
        map(place, m.look)
            .back(
                format!("{}   ·   {now}", COUNTRIES[place.0].name()),
                t("map.center"),
            )
            .height((h - reserved).max(190.))
            .into()
    }
    fn region(&self) -> Vec<Node> {
        let m = self.model;
        let c = &COUNTRIES[m.region];
        let zone = &c.zones[m.zone];
        let row = |id: &str, title: &str, end: Node| -> Node {
            nk::Row::new(
                format!("row/{id}"),
                vec![
                    nk::Label::new(format!("label/{id}"), title, self.style(Type::Body))
                        .grow()
                        .into(),
                    end,
                ],
            )
            .align(nk::Align::Center)
            .padding(Padding::symmetric(
                if m.compact {
                    Space::S1
                } else if m.room.large() {
                    Space::S3
                } else {
                    Space::S2
                },
                Space::S3,
            ))
            .into()
        };
        let field = if m.room.wide() {
            ((m.room.width() - 2. * m.room.padding()) * 0.26).clamp(190., 410.)
        } else {
            190.
        };
        let choice = |id: &str, title: &str, items: Vec<String>, selected: usize| -> Node {
            row(
                id,
                title,
                nk::DropDown::new(id, title, id, items, selected)
                    .width(field)
                    .into(),
            )
        };
        let title = self.intro(t("region.title"), t("region.hint")).grow();
        let mut head = vec![title];
        if m.online {
            head.push(self.detection());
        }
        let header: Node = if m.room.wide() {
            nk::Row::new("region-intro", head)
                .align(nk::Align::Center)
                .gap(Space::S2)
                .into()
        } else {
            nk::Column::new("region-intro", head).into()
        };
        let note = |id: &str, text: &str, ink: Ink| {
            nk::Label::new(id, text, self.style(Type::Small)).ink(ink)
        };
        let keyboard = vec![
            choice(
                "layout",
                t("region.layout"),
                places().layouts.iter().map(|&k| layout(k).into()).collect(),
                shown(&places().layouts, m.keyboard),
            ),
            choice(
                "variant",
                t("region.variant"),
                variants(m.keyboard).iter().map(|s| s.to_string()).collect(),
                m.variant,
            ),
            row(
                "try",
                t("region.try"),
                nk::Entry::new(
                    "try-keyboard",
                    t("region.try"),
                    "try-keyboard",
                    &m.sample_text,
                )
                .placeholder(t("region.try-hint"))
                .width(field)
                .into(),
            ),
        ];
        let mut input = self.section("input", t("region.keyboard"), keyboard);
        if m.choice().is_some_and(|k| !k.latin) {
            input = input.footer(note("switch", t("region.switch"), Ink::Secondary));
        }
        let (clock, ink) = if m.clock.failed {
            ("region.clock-failed", Ink::Danger)
        } else if m.clock.synced {
            ("region.clock-synced", Ink::Secondary)
        } else {
            ("region.clock-manual", Ink::Secondary)
        };
        let sections = vec![
            self.section(
                "location",
                t("region.location"),
                vec![
                    choice(
                        "choose-region",
                        t("region.country"),
                        places()
                            .countries
                            .iter()
                            .map(|&c| COUNTRIES[c].name().into())
                            .collect(),
                        shown(&places().countries, m.region),
                    ),
                    choice(
                        "choose-zone",
                        t("region.zone"),
                        c.zones.iter().map(|z| z.label().into()).collect(),
                        m.zone,
                    ),
                    row("clock", t("region.clock"), self.clock(zone, field)),
                ],
            )
            .footer(note("clock-note", t(clock), ink)),
            input,
        ];
        let gap = if m.room.large() { Space::S8 } else { Space::S5 };
        let half = m
            .room
            .column(2, m.room.padding(), self.look.tokens.spacing.px(gap));
        let settings: Node = if m.room.wide() {
            nk::Row::new(
                "regional-settings",
                sections
                    .into_iter()
                    .enumerate()
                    .map(|(i, n)| {
                        nk::Column::new(format!("wrap/{i}"), vec![n.into()])
                            .width(half)
                            .into()
                    })
                    .collect(),
            )
            .gap(gap)
            .into()
        } else {
            nk::Column::new(
                "regional-settings",
                sections.into_iter().map(Node::from).collect(),
            )
            .gap(Space::S3)
            .into()
        };
        vec![header, self.map(), settings]
    }
}

pub fn decorate(look: &WindowStyle, model: &Model, page: &mut WindowContent) {
    use Step::*;
    let p = Page { look, model };
    let i = model.step.index();
    let nav = STEPS.iter().map(|step| {
        let (key, title, icon) = step.info();
        nk::SidebarEntry::new(
            format!("steps/{key}"),
            t(title),
            icon,
            key,
            p.style(Type::Body),
            look.frame.icon,
        )
        .enabled(!model.scanning() && model.review != Review::Confirm && model.available(*step))
        .selected(*step == model.step)
    });
    let welcome = model.step == Welcome;
    let run = model.step == Run;
    page.sidebar = nk::SidebarList::new("steps").entries(nav).into();
    page.title = if welcome {
        String::new()
    } else {
        t("install").into()
    };
    page.can_back = i > 0 && !run;
    page.can_forward = !welcome
        && model.review != Review::Confirm
        && model.forward().is_some_and(|s| model.available(s));
}

pub fn content(look: &WindowStyle, model: &Model, mark: &nk_icons::Icon) -> Node {
    use Step::*;
    let p = Page { look, model };
    let welcome = model.step == Welcome;
    let run = model.step == Run;
    let visible = match model.step {
        Welcome => "deck/welcome",
        Run => "deck/run",
        _ => "deck/steps",
    };
    let first = if welcome {
        nk::DeckPage::new(
            "deck/welcome",
            super::welcome::content(look, model, mark).grow(),
        )
    } else {
        nk::DeckPage::lazy("deck/welcome")
    };
    let rest = if !welcome && !run {
        nk::DeckPage::new("deck/steps", p.steps(mark).grow())
    } else {
        nk::DeckPage::lazy("deck/steps")
    };
    let installation = if run {
        nk::DeckPage::new("deck/run", super::installation::view(look, model, mark))
    } else {
        nk::DeckPage::lazy("deck/run")
    };
    nk::PageDeck::new("installer", visible, vec![first, rest, installation]).into()
}

impl Page<'_> {
    fn steps(&self, mark: &nk_icons::Icon) -> nk::Column {
        use Step::*;
        let p = self;
        let model = self.model;
        let look = self.look;
        let i = model.step.index();
        let body = match model.step {
            Welcome => unreachable!("welcome has its own page"),
            Region => p.region(),
            Disk => super::disk::view(look, &model.storage, model.room, model.keymap()),
            Account => super::account::view(
                look,
                &model.account,
                model.room,
                model.compact,
                model.storage.encrypted,
            ),
            System => super::system::view(look, &model.system, model.room, model.compact),
            Summary => super::summary::view(look, model, mark),
            Run => unreachable!("installation has its own page"),
        };
        let (label, action) = match model.step {
            Summary if model.verifying => (t("checking"), "next"),
            Summary if model.review == Review::Details => (t("to-summary"), "details"),
            Summary => (t("install"), "next"),
            _ if model.review == Review::Editing => (t("to-summary"), "next"),

            _ => (t("continue"), "next"),
        };
        let footer = nk::ActionBar::new("commands", t("nav"))
            .start(
                nk::Button::new("back", t("back"), "back", p.style(Type::Body))
                    .enabled(i > 0 && !model.scanning()),
            )
            .center(
                nk::Label::new(
                    "counter",
                    tf(
                        "counter",
                        &[
                            ("n", &(i + 1).to_string()),
                            ("total", &STEPS.len().to_string()),
                        ],
                    ),
                    p.style(Type::Small),
                )
                .ink(Ink::Secondary),
            )
            .end(
                nk::Button::new(
                    "continue",
                    label,
                    action,
                    look.types.style(Type::Body, Weight::Medium),
                )
                .enabled(
                    !model.scanning() && model.forward().is_none_or(|step| model.available(step)),
                )
                .appearance(
                    if model.step == Summary
                        && model.destructive()
                        && model.review == Review::Overview
                    {
                        nk::ButtonAppearance::Destructive
                    } else {
                        nk::ButtonAppearance::Default
                    },
                ),
            );
        let body = nk::Column::new(format!("body/{}", model.step.info().0), body);
        let room = model.room;
        // A form stands in the middle of the page and grows with the room; it scrolls only
        // once the window is too short for it.
        let form = |key: &str, body: nk::Column, width: f64, gap: Space, padding: Space| {
            nk::Column::new(
                key,
                vec![
                    body.gap(gap)
                        .padding(Padding::symmetric(padding, Space::S4))
                        .centered_width(width)
                        .into(),
                ],
            )
            .justify(nk::Justify::Center)
        };
        let large = |regular: Space, more: Space| if room.large() { more } else { regular };
        let body = if model.step == Summary {
            form(
                "summary-center",
                body,
                room.scale(632., 800.),
                if model.compact {
                    Space::S2
                } else {
                    large(Space::S3, Space::S4)
                },
                if model.compact { Space::S3 } else { Space::S6 },
            )
        } else if model.step == System {
            form(
                "system-center",
                body,
                room.scale(536., 680.),
                if model.compact {
                    Space::S4
                } else {
                    large(Space::S6, Space::S8)
                },
                Space::S4,
            )
        } else if model.step == Account {
            form(
                "account-center",
                body.align(nk::Align::Center),
                room.scale(402., 500.),
                if model.compact {
                    Space::S1
                } else {
                    large(Space::S2, Space::S3)
                },
                if model.account.expanded {
                    Space::S2
                } else {
                    Space::S6
                },
            )
        } else if model.step == Disk {
            let pad = room.padding();
            let top = if room.large() { 38. } else { 12. };
            body.gap(room.gap()).margin_resolved(top, pad, 10., pad)
        } else if model.step == Region {
            let pad = model.room.padding();
            let top = if model.room.large() { 42. } else { 14. };
            body.gap(if model.room.large() {
                Space::S8
            } else {
                Space::S4
            })
            .margin_resolved(top, pad, 12., pad)
        } else {
            body.gap(nk::Section::SPACING)
                .padding(Padding::all(Space::S6))
                .centered_width(look.frame.content)
        };
        let centred = matches!(model.step, Summary | System | Account);
        let scroll = nk::Scroll::new(format!("scroll/{i}"), body);
        let scroll = if centred { scroll.fill() } else { scroll };
        let mut children = vec![scroll.grow().into()];
        if model.review != Review::Confirm {
            children.push(footer.into());
        }
        nk::Column::new("page", children)
    }
}
