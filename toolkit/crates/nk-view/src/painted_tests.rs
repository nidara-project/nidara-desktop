// SPDX-License-Identifier: LGPL-3.0-or-later
//! `nk::DrawingArea::painted` (#1273): room an app paints itself, its frame, its cut, its reader and
//! the repaint of only its rectangle when its drawing changes.
use crate::tests::{backend, tokens, types};
use crate::*;
use std::{cell::RefCell, rc::Rc, time::Instant};

const RED: [u8; 4] = [0, 0, 255, 255];

/// A bar chart of `bars` (each a share of the slot's height), one bar per value, drawn from
/// the slot's bottom; what the painter was given is kept in `seen`.
fn chart(bars: Vec<f64>, seen: Rc<RefCell<Vec<DrawingAreaFrame>>>) -> DrawingArea {
    DrawingArea::painted("chart", "Downloads this week", (120., 60.), move |c, f| {
        seen.borrow_mut().push(*f);
        let [x, y, w, h] = f.rect();
        let step = w / bars.len() as f64;
        for (i, v) in bars.iter().enumerate() {
            let height = h * v;
            c.rect(
                nk_text::Rect {
                    x: (x + i as f64 * step) as f32,
                    y: (y + h - height) as f32,
                    width: (step - 2.) as f32,
                    height: height as f32,
                },
                nk_render::rgba(255, 0, 0, 255),
            );
        }
    })
    .description("Seven days, highest on Friday")
}

fn page(slot: impl Into<Node>) -> Node {
    Column::new(
        "page",
        vec![
            Label::new("title", "Downloads", Default::default()).into(),
            slot.into(),
            Button::new("after", "After", "after", Default::default()).into(),
        ],
    )
    .padding(Padding::all(Space::S3))
    .into()
}

fn laid(view: &Node, size: (f64, f64), scale: f64) -> ViewState {
    let mut s = ViewState::new(1000);
    s.layout(
        view,
        size,
        scale,
        tokens().with_types(&types()),
        &mut backend(),
        Instant::now(),
    );
    s
}

pub(crate) fn glyphs() -> Glyphs {
    let reference =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../assets/icons/nidara");
    Glyphs::new(nk_icons::Icons::new("", &[], &reference).unwrap())
}

/// `view` painted into `frame` at `scale`, as an `Window` paints its root surface.
fn paint(frame: &mut nk_render::RetainedFrame, view: &Node, scale: f64) -> (ViewState, Vec<u8>) {
    let t = tokens();
    let (w, h) = (240., 200.);
    let mut s = laid(view, (w, h), scale);
    s.frame(&t, Instant::now());
    let mut g = glyphs();
    let px = frame
        .paint(
            ((w * scale).round() as u16, (h * scale).round() as u16),
            scale,
            0,
            |c| s.paint_with_glyphs(c, t.with_types(&types()), &mut g, None, false),
        )
        .unwrap();
    (s, px.0.to_vec())
}

fn pixel(px: &[u8], width: f64, scale: f64, (x, y): (f64, f64)) -> [u8; 4] {
    let w = (width * scale).round() as usize;
    let i = ((y * scale) as usize * w + (x * scale) as usize) * 4;
    [px[i], px[i + 1], px[i + 2], px[i + 3]]
}

#[test]
fn the_painter_draws_in_its_slot_from_the_frame_it_is_given() {
    for scale in [1., 1.25] {
        let seen = Rc::new(RefCell::new(Vec::new()));
        let view = page(chart(vec![1., 0.5], seen.clone()));
        let (s, px) = paint(&mut Default::default(), &view, scale);
        let r = s.rect(&"chart".into()).expect("placed");
        let f = *seen.borrow().last().expect("painted");
        assert_eq!(f.rect(), r, "at {scale}");
        assert!((f.size.1 - 60.).abs() < 1e-9 && (f.scale, f.opacity) == (scale, 1.));
        assert_eq!(f.clip, r, "all of it shows");
        // The first bar is full height; the second half of it.
        assert_eq!(pixel(&px, 240., scale, (r[0] + 10., r[1] + 5.)), RED);
        let second = r[0] + r[2] * 0.75;
        assert_eq!(pixel(&px, 240., scale, (second, r[1] + 50.)), RED);
        assert_ne!(pixel(&px, 240., scale, (second, r[1] + 10.)), RED);
    }
}

#[test]
fn a_slot_that_grows_is_painted_at_the_size_it_was_laid_out() {
    let seen = Rc::new(RefCell::new(Vec::new()));
    let row = |slot: DrawingArea| page(Row::new("row", vec![slot.into()]));
    paint(
        &mut Default::default(),
        &row(chart(vec![1.], seen.clone())),
        1.,
    );
    assert_eq!(
        seen.borrow().last().unwrap().size.0,
        120.,
        "in a row, as wide as asked"
    );
    paint(
        &mut Default::default(),
        &row(chart(vec![1.], seen.clone()).grow()),
        1.,
    );
    let f = *seen.borrow().last().unwrap();
    assert!(f.size.0 > 120., "it took the row's room: {:?}", f.size);
    assert_eq!(f.size.1, 60.);
}

#[test]
fn what_the_painter_draws_past_its_slot_is_cut() {
    let view = page(DrawingArea::painted("big", "", (40., 40.), |c, f| {
        let [x, y, ..] = f.rect();
        c.rect(
            nk_text::Rect {
                x: (x - 50.) as f32,
                y: (y - 50.) as f32,
                width: 200.,
                height: 200.,
            },
            nk_render::rgba(255, 0, 0, 255),
        );
    }));
    let (s, px) = paint(&mut Default::default(), &view, 1.);
    let r = s.rect(&"big".into()).unwrap();
    assert_eq!(pixel(&px, 240., 1., (r[0] + 20., r[1] + 20.)), RED);
    assert_ne!(pixel(&px, 240., 1., (r[0] - 3., r[1] + 20.)), RED);
    assert_ne!(pixel(&px, 240., 1., (r[0] + 20., r[1] + r[3] + 3.)), RED);
}

#[test]
fn new_data_repaints_only_the_slot() {
    for scale in [1., 1.25] {
        let mut frame = nk_render::RetainedFrame::default();
        let seen = Rc::new(RefCell::new(Vec::new()));
        let (s, _) = paint(&mut frame, &page(chart(vec![1., 0.5], seen.clone())), scale);
        let r = s.rect(&"chart".into()).unwrap();
        // The same data again, from a view built again: nothing to repaint.
        paint(&mut frame, &page(chart(vec![1., 0.5], seen.clone())), scale);
        assert_eq!(frame.repainted(), None, "at {scale}");
        let (_, px) = paint(&mut frame, &page(chart(vec![1., 0.25], seen)), scale);
        let [x, y, w, h] = frame.repainted().expect("the bar changed");
        // Within the slot, in device pixels, with the antialiasing's edge on each side.
        let slot = [
            (r[0] * scale).floor() - 2.,
            (r[1] * scale).floor() - 2.,
            ((r[0] + r[2]) * scale).ceil() + 2.,
            ((r[1] + r[3]) * scale).ceil() + 2.,
        ];
        let (x, y, right, bottom) = (
            f64::from(x),
            f64::from(y),
            f64::from(x + w),
            f64::from(y + h),
        );
        assert!(
            x >= slot[0] && y >= slot[1] && right <= slot[2] && bottom <= slot[3],
            "repainted {:?} outside the slot {slot:?} at {scale}",
            [x, y, right, bottom]
        );
        let second = r[0] + r[2] * 0.75;
        assert_ne!(pixel(&px, 240., scale, (second, r[1] + 35.)), RED);
        assert_eq!(pixel(&px, 240., scale, (second, r[1] + 55.)), RED);
    }
}

#[test]
fn a_reader_hears_an_image_with_its_name_and_description_unless_a_control_holds_it() {
    let images = |view: &Node| {
        let mut s = laid(view, (240., 200.), 1.);
        let tree = s.semantics(nk_a11y::Node::new(1, nk_a11y::Role::Window, "W"), 2);
        tree.nodes
            .values()
            .filter(|n| n.role == nk_a11y::Role::Image)
            .map(|n| (n.name.clone(), n.description.clone()))
            .collect::<Vec<_>>()
    };
    let seen = Rc::new(RefCell::new(Vec::new()));
    assert_eq!(
        images(&page(chart(vec![1.], seen.clone()))),
        [(
            "Downloads this week".to_owned(),
            "Seven days, highest on Friday".to_owned()
        )]
    );
    let decoration = DrawingArea::painted("mark", "", (20., 20.), |_, _| {});
    assert!(images(&page(decoration)).is_empty(), "decoration is silent");
    let held = Button::with_child("open", "Open the chart", "open", chart(vec![1.], seen));
    assert!(
        images(&page(held)).is_empty(),
        "the control is what is said"
    );
}

#[test]
fn interactive_slot_gets_local_coordinates_scroll_and_captured_drag() {
    use DrawingInput::*;
    let events = Rc::new(RefCell::new(Vec::new()));
    let output = events.clone();
    let area = DrawingArea::painted("slot", "Canvas", (120., 60.), |_, _| {})
        .cursors(CursorShape::Grab, CursorShape::Grabbing)
        .on_input(move |event| output.borrow_mut().push(event));
    let mut state = laid(&page(area), (240., 200.), 1.);
    let [x, y, w, _] = state.rect(&"slot".into()).unwrap();
    let now = Instant::now();
    state.pointer_motion(x + 9., y + 10.);
    assert_eq!(state.cursor(), CursorShape::Grab);
    assert!(state.scroll(crate::state::ScrollBy::Pixels(15.)));
    state.button(true, now);
    state.pointer_motion(x + w + 8., y + 10.);
    assert_eq!(state.cursor(), CursorShape::Grabbing);
    state.button(false, now);
    assert_eq!(state.cursor(), CursorShape::Default);
    let events = events.borrow();
    for event in [
        Hover(9., 10.),
        Scroll(15.),
        Press(9., 10.),
        Drag(w + 8., 10.),
        Leave,
        Release(w + 8., 10.),
    ] {
        assert!(events.contains(&event), "{event:?} in {events:?}");
    }
}

#[test]
fn editable_field_and_selectable_area_have_distinct_cursors() {
    let area = DrawingArea::painted("country", "Map", (120., 60.), |_, _| {})
        .on_input(|_| {})
        .cursors(CursorShape::Pointer, CursorShape::Grabbing);
    let view = Column::new(
        "root",
        vec![Entry::new("text", "Text", "type", "").into(), area.into()],
    )
    .into();
    let mut state = laid(&view, (240., 200.), 1.);
    for (key, shape) in [
        ("text", CursorShape::Text),
        ("country", CursorShape::Pointer),
    ] {
        let [x, y, w, h] = state.rect(&key.into()).unwrap();
        state.pointer_motion(x + w / 2., y + h / 2.);
        assert_eq!(state.cursor(), shape);
        state.pointer_leave();
        assert_eq!(state.cursor(), CursorShape::Default);
    }
}
