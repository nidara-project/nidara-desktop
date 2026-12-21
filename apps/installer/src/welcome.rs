// SPDX-License-Identifier: GPL-3.0-or-later
use super::model::{LANGUAGES, Model};
use nk::{Align, Ink, Justify, Padding, Space, Type, Weight, WindowStyle, prelude::*};

pub fn logo(look: &WindowStyle, mark: &nk_icons::Icon, edge: f64, shown: f64) -> nk::DrawingArea {
    let mark = mark.clone();

    let ink = if look.dark {
        nk_render::Color::WHITE
    } else {
        nk_render::Color::BLACK
    };

    let height = edge * mark.size.1 as f64 / mark.size.0 as f64;
    nk::DrawingArea::painted("brand", "Nidara", (edge, height), move |canvas, frame| {
        let [x, y, width, height] = frame.rect();
        // Animate the vector within a fixed slot so controls never move.
        canvas.push_opacity(shown);
        canvas.push_zoom((x + width / 2., y + height / 2.), 0.86 + 0.14 * shown);
        canvas.icon(
            &mark,
            nk_text::Rect {
                x: x as f32,
                y: y as f32,
                width: width as f32,
                height: height as f32,
            },
            ink,
        );
        canvas.pop_zoom();
        canvas.pop_opacity();
    })
}
pub fn content(look: &WindowStyle, model: &Model, mark: &nk_icons::Icon) -> nk::Column {
    let regular = |t| look.types.style(t, Weight::Regular);
    let logo = logo(
        look,
        mark,
        model.room.scale(look.frame.icon * 6., look.frame.icon * 8.),
        look.tokens.motion.ease.at(model.logo),
    );
    let headline = nk::Column::new(
        "copy",
        vec![
            nk::Label::new(
                "title",
                "Bienvenido a Nidara",
                look.types.style(Type::Title1, Weight::Bold),
            )
            .wrap()
            .into(),
            nk::Label::new(
                "subtitle",
                "Vamos a preparar tu nuevo escritorio.",
                regular(Type::Body),
            )
            .ink(Ink::Secondary)
            .wrap()
            .into(),
        ],
    )
    .align(Align::Center)
    .gap(Space::S2);
    let language = nk::Row::new(
        "locale",
        vec![
            nk::Image::new("locale/icon", "nd-globe", look.frame.icon)
                .ink(Ink::Secondary)
                .into(),
            nk::DropDown::new(
                "language",
                "Idioma",
                "language",
                LANGUAGES.iter().map(|s| s.to_string()).collect(),
                model.language,
            )
            .into(),
        ],
    )
    .align(Align::Center)
    .justify(Justify::Center)
    .gap(Space::S2);
    let next = nk::Button::new(
        "next",
        "Continuar",
        "next",
        look.types.style(Type::Body, Weight::Medium),
    )
    .appearance(nk::ButtonAppearance::Default)
    .width(look.frame.icon * 10.);
    let center = nk::Column::new(
        "center",
        vec![logo.into(), headline.into(), language.into(), next.into()],
    )
    .gap(Space::S6)
    .align(Align::Center)
    .justify(Justify::Center)
    .grow();
    let note = nk::Label::new(
        "offline",
        "Puedes instalar Nidara sin conexión a Internet.",
        regular(Type::Small),
    )
    .ink(Ink::Secondary)
    .wrap();
    nk::Column::new("welcome", vec![center.into(), note.into()])
        .align(Align::Center)
        .padding(Padding::all(Space::S8))
}
