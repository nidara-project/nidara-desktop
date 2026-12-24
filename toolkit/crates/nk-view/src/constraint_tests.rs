// SPDX-License-Identifier: LGPL-3.0-or-later
use super::*;
use crate::constraint::{
    Item,
    Rule::{self, *},
};

fn tile(k: &str, x: Rule, y: Rule) -> Item {
    Item::new(Spacer::new(k).width(40.).height(20.), x, y)
}

#[test]
fn sibling_dependencies_preserve_reading_focus_and_click_order() {
    let view: Node = ConstraintLayout::new(
        "root",
        vec![
            Item::new(
                Button::new("second", "Two", "two"),
                After("first".into(), Space::S2),
                Center,
            ),
            Item::new(
                Button::new("first", "One", "one"),
                Start,
                CenterOn("second".into()),
            ),
        ],
    )
    .unwrap()
    .into();
    let mut s = laid(&view, (400., 100.), 1.25);
    let [x, y, w, h] = rect(&s, "second");
    let a = rect(&s, "first");
    assert!((x - a[0] - a[2] - tokens().spacing.px(Space::S2)).abs() < 0.81);
    assert_eq!(y, a[1]);
    s.key(KeyInput::Tab);
    assert_eq!(s.focus(), Some(&Key::from("second")));
    s.key(KeyInput::Tab);
    assert_eq!(s.focus(), Some(&Key::from("first")));
    s.pointer_motion(x + w / 2., y + h / 2.);
    s.button(true, Instant::now());
    assert_eq!(s.button(false, Instant::now()).unwrap().action, "two");
}

#[test]
fn title_is_fitted_between_siblings_before_computing_vertical_dependencies() {
    let view: Node = ConstraintLayout::new(
        "root",
        vec![
            tile("left", Start, Start),
            Item::new(
                Label::new(
                    "title",
                    "The title wraps onto several lines when the available width changes",
                )
                .style(style(14.))
                .wrap(),
                Between("left".into(), "right".into(), Space::S2),
                Start,
            ),
            tile("right", End, Start),
            Item::new(
                Spacer::new("footer").height(20.),
                Match("title".into()),
                After("title".into(), Space::S1),
            ),
        ],
    )
    .unwrap()
    .into();
    let mut s = laid(&view, (600., 400.), 1.);
    let wide = rect(&s, "title");
    for width in [200., 600., 60.] {
        s.layout(
            &view,
            (width, 400.),
            1.,
            tokens().with_types(&types()),
            &mut backend(),
            Instant::now(),
        );
        let title = rect(&s, "title");
        let footer = rect(&s, "footer");
        assert_eq!(title[0], 48.);
        assert_eq!(title[2], (width - 96.).max(0.));
        assert_eq!((footer[0], footer[2]), (title[0], title[2]));
        assert_eq!(footer[1], title[3] + 4.);
        if width == 60. {
            assert_eq!(title[3], 0.);
            assert_eq!(placed(&s, "title").visible(), None);
        }
        if width == 200. {
            assert!(title[3] > wide[3]);
        }
        if width == 600. {
            assert_eq!(title, wide);
        }
    }
}

#[test]
fn centred_edges_and_sibling_alignment_determine_intrinsic_height() {
    let layout = ConstraintLayout::new(
        "layout",
        vec![
            tile("a", Center, Center),
            tile(
                "b",
                Before("a".into(), Space::S1),
                After("a".into(), Space::S2),
            ),
            tile("c", AlignEnd("b".into()), AlignStart("a".into())),
            Item::new(Spacer::new("fill"), Fill, Fill),
        ],
    )
    .unwrap();
    let view: Node = Column::new("outer", vec![layout.into()]).into();
    let s = laid(&view, (200., 300.), 1.);
    assert_eq!(rect(&s, "layout")[3], 76.);
    assert_eq!(rect(&s, "fill"), rect(&s, "layout"));
    assert_eq!(rect(&s, "a"), [80., 28., 40., 20.]);
    assert_eq!(rect(&s, "b"), [36., 56., 40., 20.]);
    assert_eq!(rect(&s, "c"), [36., 28., 40., 20.]);
}

#[test]
fn invalid_graphs_fail_even_on_deserialization() {
    for items in [
        vec![tile("a", Start, CenterOn("b".into()))],
        vec![tile("a", Start, Start), tile("a", End, End)],
        vec![tile("a", Match("a".into()), Start)],
        vec![
            tile("a", End, Start),
            tile("b", Start, Start),
            tile("c", Between("a".into(), "b".into(), Space::S2), Start),
        ],
        vec![
            tile("a", Fill, Start),
            tile("b", Match("a".into()), Start),
            tile("c", Before("b".into(), Space::S1), Start),
        ],
        vec![
            tile("a", Start, After("b".into(), Space::S1)),
            tile("b", End, AlignStart("a".into())),
        ],
        vec![
            tile("a", Start, Start),
            tile("b", Between("a".into(), "a".into(), Space::S2), Start),
        ],
    ] {
        let data = serde_json::to_value(&items).unwrap();
        assert!(ConstraintLayout::new("root", items).is_err());
        assert!(serde_json::from_value::<constraint::Layout>(data).is_err());
    }
    let valid: Node = ConstraintLayout::new("root", vec![tile("a", Start, End)])
        .unwrap()
        .into();
    assert_eq!(
        serde_json::from_value::<Node>(serde_json::to_value(&valid).unwrap()).unwrap(),
        valid
    );
}

#[test]
fn a_squeezed_row_takes_the_room_from_who_has_it() {
    let row: Node = Row::new(
        "row",
        vec![
            Label::new("name", "Identification")
                .style(style(14.))
                .wrap()
                .into(),
            Label::new("text", "many short words that can go on to more lines")
                .style(style(14.))
                .wrap()
                .into(),
            Button::new("edit", "Edit it", "edit").into(),
        ],
    )
    .into();
    let whole = laid(&row, (900., 200.), 1.);
    let s = laid(&row, (rect(&whole, "name")[2] * 2.2 + 60., 200.), 1.);
    for key in ["name", "edit"] {
        assert!(rect(&s, key)[2] >= rect(&whole, key)[2] - 1., "{key}");
    }
    assert!(rect(&s, "text")[2] < rect(&whole, "text")[2]);
    // With no room to give anywhere, everything narrows and nothing leaves the row.
    let s = laid(&row, (150., 200.), 1.);
    let [x, _, w, _] = rect(&s, "edit");
    assert!(x + w <= 150.5, "{x} {w}");
}

#[test]
fn a_centred_label_keeps_it_whatever_the_order_of_its_setters() {
    let types = types();
    let centred = |label: Label| match Node::from(label).kind {
        crate::view::Kind::Text(t) => t.style.of(&types).alignment == nk_text::Alignment::Center,
        _ => unreachable!(),
    };
    assert!(!centred(Label::new("a", "a")));
    assert!(centred(Label::new("a", "a").centered().style(Type::Title1)));
    assert!(centred(Label::new("a", "a").style(style(14.)).centered()));
}
