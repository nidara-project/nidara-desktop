// SPDX-License-Identifier: LGPL-3.0-or-later
//! The drawing page (#1273): what an app draws itself in an `nk::DrawingArea::painted`, a bar chart
//! whose week is chosen with a segmented choice (only the chart repaints), and a sparkline.
//! Fictional data.
use nk::{DrawingAreaFrame, Ink, Node, Space, Type, TypeScale, Weight, Widget};
use nk_render::Canvas;

/// Downloads a day, Monday to Sunday: this week and the one before.
const WEEKS: [[f64; 7]; 2] = [
    [120., 180., 150., 210., 260., 90., 70.],
    [80., 140., 170., 160., 190., 110., 60.],
];
const DAYS: [&str; 7] = [
    "Monday",
    "Tuesday",
    "Wednesday",
    "Thursday",
    "Friday",
    "Saturday",
    "Sunday",
];
/// The last thirty days of a counter, for the sparkline.
const MONTH: [f64; 30] = [
    12., 14., 13., 17., 16., 19., 18., 22., 21., 20., 24., 23., 27., 25., 26., 29., 28., 31., 30.,
    33., 32., 30., 34., 36., 35., 38., 37., 40., 39., 42.,
];

pub const WEEK_ACTION: &str = "drawing-week";

/// On whole device pixels, so a bar's edge is crisp at 1.25× as at 1×.
fn snap(v: f64, f: &DrawingAreaFrame) -> f64 {
    (v * f.scale).round() / f.scale
}

fn area(x: f64, y: f64, width: f64, height: f64) -> nk_text::Rect {
    nk_text::Rect {
        x: x as f32,
        y: y as f32,
        width: width as f32,
        height: height as f32,
    }
}

/// Bars from the slot's bottom, a seventh of its width each, the highest day in the accent;
/// a hairline under them.
fn bars(c: &mut Canvas, f: &DrawingAreaFrame, days: [f64; 7]) {
    let [x, y, w, h] = f.rect();
    let top = days.iter().copied().fold(0., f64::max);
    let hairline = 1. / f.scale;
    let step = w / days.len() as f64;
    let gap = (step * 0.25).min(12.);
    for (i, &v) in days.iter().enumerate() {
        let left = snap(x + i as f64 * step + gap / 2., f);
        let right = snap(x + (i + 1) as f64 * step - gap / 2., f);
        let height = snap((h - hairline) * v / top, f);
        let ink = if v == top {
            f.ink.accent
        } else {
            f.ink.secondary
        };
        let base = y + h - hairline;
        c.rounded_rect(
            area(left, base - height, right - left, height),
            ((right - left) / 6.).min(4.),
            ink,
        );
    }
    c.rect(area(x, y + h - hairline, w, hairline), f.ink.dim);
}

/// A line through the month, in the accent, with a dot at today.
fn sparkline(c: &mut Canvas, f: &DrawingAreaFrame) {
    let [x, y, w, h] = f.rect();
    let (low, high) = MONTH
        .iter()
        .fold((f64::MAX, f64::MIN), |(l, u), &v| (l.min(v), u.max(v)));
    let dot = 3.;
    let inner = h - 2. * dot;
    let points: Vec<(f64, f64)> = MONTH
        .iter()
        .enumerate()
        .map(|(i, &v)| {
            (
                x + dot + (w - 2. * dot) * i as f64 / (MONTH.len() - 1) as f64,
                y + dot + inner * (1. - (v - low) / (high - low)),
            )
        })
        .collect();
    c.polyline(&points, 1.5, f.ink.accent);
    if let Some(&today) = points.last() {
        c.arc(today, dot / 2., dot, 0., 1., f.ink.accent);
    }
}

/// The highest day of `week`, in words, for a reader.
fn said(week: usize) -> String {
    let days = WEEKS[week];
    let (i, top) = days
        .iter()
        .enumerate()
        .fold((0, 0.), |m, (i, &v)| if v > m.1 { (i, v) } else { m });
    let total: f64 = days.iter().sum();
    format!(
        "{} downloads over seven days, the most on {} ({top})",
        total, DAYS[i]
    )
}

pub fn page(week: usize, t: &TypeScale) -> Vec<Node> {
    let week = week.min(WEEKS.len() - 1);
    let note = |key: &str, text: &str| -> Node {
        nk::Label::new(key, text, t.style(Type::Body, Weight::Regular))
            .ink(Ink::Secondary)
            .wrap()
            .into()
    };
    let days = WEEKS[week];
    // The sample's own sizes: an app chooses how tall its chart is.
    let chart =
        nk::DrawingArea::painted("dr/chart", "Downloads a day", (280., 160.), move |c, f| {
            bars(c, f, days)
        })
        .description(said(week))
        .grow();
    let spark = nk::DrawingArea::painted(
        "dr/spark",
        "Visits over the last thirty days",
        (160., 32.),
        sparkline,
    )
    .description("Rising from 12 to 42");
    vec![
        crate::pages::section(
            "dr-chart",
            "A chart the app draws",
            t,
            nk::Column::new(
                "dr/chart-col",
                vec![
                    nk::SegmentedControl::new(
                        "dr/week",
                        "Week",
                        WEEK_ACTION,
                        vec!["This week".into(), "Last week".into()],
                        week,
                    )
                    .into(),
                    nk::Row::new("dr/chart-row", vec![chart.into()]).into(),
                    note(
                        "dr/chart-note",
                        "Choosing the other week repaints the chart's rectangle and the choice, nothing \
                         else. The highest day is in the accent, and a reader hears an image \
                         with the week in words.",
                    ),
                ],
            )
            .gap(Space::S3)
            .into(),
        ),
        crate::pages::section(
            "dr-spark",
            "A sparkline",
            t,
            nk::Row::new(
                "dr/spark-row",
                vec![
                    spark.into(),
                    nk::Label::new(
                        "dr/spark-label",
                        "42 today",
                        t.style(Type::Body, Weight::Semibold),
                    )
                    .into(),
                ],
            )
            .gap(Space::S3)
            .align(nk::Align::Center)
            .into(),
        ),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_reader_is_told_the_week_in_words() {
        assert_eq!(
            said(0),
            "1080 downloads over seven days, the most on Friday (260)"
        );
        assert_eq!(
            said(1),
            "910 downloads over seven days, the most on Friday (190)"
        );
    }
}
