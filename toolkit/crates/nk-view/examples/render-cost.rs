// SPDX-License-Identifier: LGPL-3.0-or-later
//! What one change costs to draw (#1200 point 3): a CPU probe, not a compositor FPS test.
//!
//! Each scene is laid out and painted at several sizes and scales (a 4K output among them),
//! two ways, as the kit's surfaces paint today:
//! - **whole**, as the shell's surfaces and the lock screen do (`Canvas::finish`): the raster
//!   of the whole frame, and a copy of the whole buffer (the least handing it over costs);
//! - **retained**, as `nk::Window` does (`RetainedFrame`): the commands recorded and compared
//!   with the last frame's, only the boxes that changed rastered again, and only those copied.
//!
//! For each turn it also records how much of the frame actually changed: the pixels that differ
//! from the frame before, and the box around them.
//!
//! cargo run --release -p nk-view --example render-cost > cost.jsonl
//! One JSON record per turn on stdout; the medians per scene, size and turn on stderr.
use nk_platform::{exports::Exports, portal::Appearance};
use nk_text::{FontSet, ParleyBackend};
use nk_view::*;
use std::{
    cell::Cell,
    collections::BTreeMap,
    sync::Arc,
    time::{Duration, Instant},
};

fn ms(d: Duration) -> f64 {
    d.as_secs_f64() * 1000.
}

/// The sizes measured: logical width and height, and scale.
const SIZES: [(f64, f64, f64); 4] = [
    // The lock screen's surface, where holding a key typed with a delay (#1200).
    (1272., 688., 1.),
    (1280., 720., 1.25),
    // A 4K output at scale 2.
    (1920., 1080., 2.),
    // A 4K output at scale 1.
    (3840., 2160., 1.),
];

/// Turns per kind, after one cold frame.
const TURNS: usize = 40;

struct Rows {
    built: Cell<usize>,
}

impl ListSource for Rows {
    fn item(&self, index: usize) -> RowInfo {
        RowInfo {
            key: format!("record-{index}").into(),
            name: format!("Record {}", index + 1),
        }
    }
    fn build(&self, index: usize, key: &Key) -> Node {
        self.built.set(self.built.get() + 1);
        Label::new(format!("{}/label", key.0), format!("Record {}", index + 1)).into()
    }
}

/// A settings page: a group with a text field and two buttons, and three groups of rows
/// ending in switches.
fn page(groups: usize, name: &str, flipped: bool) -> Node {
    let mut groups: Vec<Node> = (0..groups)
        .map(|g| {
            let rows = (0..6)
                .map(|r| {
                    let new = if flipped && g + r == 0 { "New s" } else { "S" };
                    ListRow::new(format!("g{g}/r{r}"), format!("{new}etting {}", r + 1))
                        .subtitle("What this setting changes, in a few words")
                        .trailing(Switch::new(
                            format!("g{g}/r{r}/sw"),
                            format!("Setting {}", r + 1),
                            "noop",
                            (r % 2 == 0) != (flipped && g == 0 && r == 5),
                        ))
                        .into()
                })
                .collect();
            Group::new(format!("g{g}"), Column::new(format!("g{g}/col"), rows)).into()
        })
        .collect();
    // The form first, so the field is on screen at every size.
    groups.insert(
        0,
        Group::new(
            "form",
            Column::new(
                "form/col",
                vec![
                    Entry::new("name", "Name", "noop", name.to_owned()).into(),
                    Row::new(
                        "form/buttons",
                        vec![
                            Button::new("cancel", "Cancel", "noop").into(),
                            Button::new("save", "Save", "noop").into(),
                        ],
                    )
                    .into(),
                ],
            )
            .padding(Padding::all(Space::S4)),
        )
        .into(),
    );
    Column::new("page", groups)
        .gap(Space::S6)
        .padding(Padding::all(Space::S6))
        .into()
}

/// A turn's change to the view before it is laid out again.
#[derive(Clone, Copy, PartialEq)]
enum Turn {
    Cold,
    /// One character typed into the focused text field.
    Type,
    /// The pointer moves from one row's switch to the next.
    Hover,
    /// The focused field's caret goes out or comes back: one command more or fewer.
    Blink,
    /// A row's title at the left and a switch at the right, some rows down, change at once.
    Apart,
    /// The long list scrolls by most of a row.
    Scroll,
}

impl Turn {
    fn name(self) -> &'static str {
        match self {
            Turn::Cold => "cold",
            Turn::Type => "type",
            Turn::Hover => "hover",
            Turn::Blink => "blink",
            Turn::Apart => "apart",
            Turn::Scroll => "scroll",
        }
    }
}

#[derive(Default)]
struct Sample {
    layout: f64,
    raster: f64,
    copy: f64,
    changed: f64,
    boxed: f64,
    retained: f64,
    retained_box: f64,
    drawn: f64,
}

fn median(v: &mut [f64]) -> f64 {
    v.sort_by(f64::total_cmp);
    v.get(v.len() / 2).copied().unwrap_or(0.)
}

/// The pixels that differ between two frames, and the area of the box around them, both as a
/// share of the frame.
fn changed(before: &[u8], after: &[u8], width: usize) -> (f64, f64) {
    let total = (after.len() / 4).max(1);
    if before.len() != after.len() {
        return (1., 1.);
    }
    let (mut n, mut x0, mut y0, mut x1, mut y1) = (0usize, usize::MAX, usize::MAX, 0, 0);
    for (i, (a, b)) in before
        .as_chunks::<4>()
        .0
        .iter()
        .zip(after.as_chunks::<4>().0)
        .enumerate()
    {
        if a != b {
            n += 1;
            let (x, y) = (i % width, i / width);
            (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x), y1.max(y));
        }
    }
    if n == 0 {
        return (0., 0.);
    }
    let area = (x1 - x0 + 1) * (y1 - y0 + 1);
    (n as f64 / total as f64, area as f64 / total as f64)
}

fn main() -> Result<(), String> {
    let mut apart = 0;
    let exports = Exports::load(&Exports::root())?;
    let appearance = Appearance {
        accent: [0., 136. / 255., 1.],
        dark: true,
        reduce_transparency: false,
        window_background: "translucent".into(),
        reduced_motion: true,
        font: "Noto Sans 11".into(),
        fixed_width_font: "monospace 11".into(),
        text_scale: 1.,
    };
    let look = WindowStyle::load(&exports, &appearance)?;
    let tokens = look.tokens.with_types(&look.types);
    let mut text = ParleyBackend::with_system_fonts(Arc::new(FontSet::discover_required()?))?;
    let mut summary: BTreeMap<(String, String, &'static str), Vec<Sample>> = BTreeMap::new();
    for (w, h, scale) in SIZES {
        let size = format!("{w}x{h}@{scale}");
        let (pw, ph) = ((w * scale).round() as u16, (h * scale).round() as u16);
        for scene in ["page", "list", "sheet"] {
            let mut state = ViewState::new(100);
            state.set_reduced_motion(true);
            state.set_slides(false);
            state.set_profile(true);
            let rows = Rows {
                built: Cell::new(0),
            };
            let height = look.tokens.row_height;
            let mut name = String::new();
            let mut flipped = false;
            let mut now = Instant::now();
            let mut last: Option<Vec<u8>> = None;
            let mut kept = nk_render::RetainedFrame::default();
            let turns: Vec<Turn> = std::iter::once(Turn::Cold)
                .chain(match scene {
                    "page" => [Turn::Type, Turn::Blink, Turn::Hover, Turn::Apart]
                        .into_iter()
                        .flat_map(|t| std::iter::repeat_n(t, TURNS))
                        .collect::<Vec<_>>(),
                    _ => vec![Turn::Scroll; TURNS],
                })
                .collect();
            for (n, turn) in turns.into_iter().enumerate() {
                match turn {
                    Turn::Cold => {}
                    Turn::Type => {
                        if name.is_empty() {
                            state.request(&"name".into(), false);
                        }
                        state.key_event(&nk_wayland::Key {
                            serial: None,
                            sym: 'a' as u32,
                            text: "a".into(),
                            ctrl: false,
                            shift: false,
                            alt: false,
                        });
                        match state.typed_value(&"name".into()) {
                            Some(Value::Text(t)) if t.len() > name.len() => name = t,
                            _ => return Err("the typed character did not reach the field".into()),
                        }
                    }
                    Turn::Hover => {
                        let i = n % 6;
                        if let Some(r) = state.rect(&format!("g0/r{i}/sw").into()) {
                            state.pointer_motion(r[0] + r[2] / 2., r[1] + r[3] / 2.);
                        }
                    }
                    Turn::Blink => {
                        // Straight to its next change, or back to now once it stays for good.
                        now = state.caret_deadline(now).unwrap_or_else(Instant::now);
                        state.blink_caret(now);
                    }
                    Turn::Apart => flipped = !flipped,
                    Turn::Scroll => {
                        let region = match scene {
                            "sheet" => "sheet".into(),
                            _ => ListView::scroll_key(&"records".into()),
                        };
                        state.scroll_region(&region, ScrollBy::Pixels(height * 0.75));
                    }
                }
                let start = Instant::now();
                let mut passes = 0;
                loop {
                    let node: Node = if scene == "page" {
                        page(3, &name, flipped)
                    } else if scene == "sheet" {
                        Scroll::new("sheet", page(20, &name, flipped)).into()
                    } else {
                        ListView::new("records", "Records", "select", &rows, 5000, 0, height)
                            .window(state.window(&ListView::scroll_key(&"records".into())))
                            .into()
                    };
                    state.layout(&node, (w, h), scale, tokens, &mut text, Instant::now());
                    if !state.component_errors().is_empty() {
                        return Err(format!("{:?}", state.component_errors()));
                    }
                    passes += 1;
                    if state.take_host_requests().is_empty() || passes > 8 {
                        break;
                    }
                }
                let layout = start.elapsed();
                let r = Instant::now();
                let mut canvas = nk_render::Canvas::new(pw, ph, scale);
                state.paint(&mut canvas, tokens, &mut |_, _| None, None)?;
                let frame = canvas.finish();
                let raster = r.elapsed();
                let c = Instant::now();
                let copy = std::hint::black_box(frame.clone());
                let copied = c.elapsed();
                drop(copy);
                let (px, boxed) = last
                    .as_deref()
                    .map_or((1., 1.), |b| changed(b, &frame, pw as usize));
                // The same frame kept: compared, the changed box rastered and copied alone.
                let k = Instant::now();
                let (pixels, box_) = kept.paint((pw, ph), scale, 0, |c| {
                    state.paint(c, tokens, &mut |_, _| None, None)
                })?;
                let drawn = k.elapsed();
                let mut sent = 0;
                for [x, y, bw, bh] in box_ {
                    let stride = usize::from(pw) * 4;
                    for row in usize::from(y)..usize::from(y + bh) {
                        let at = row * stride + usize::from(x) * 4;
                        sent += std::hint::black_box(pixels[at..at + usize::from(bw) * 4].to_vec())
                            .len();
                    }
                }
                let retained = k.elapsed();
                let off = (pixels.iter().zip(frame.iter()))
                    .map(|(a, b)| a.abs_diff(*b))
                    .max()
                    .unwrap_or(0);
                // What was moved was rasterized at another height: a rounding apart at most.
                apart = apart.max(off);
                if off > 2 {
                    return Err(format!(
                        "{scene} {size}: the kept frame differs from the whole one by {off}"
                    ));
                }
                let retained_box = sent as f64 / frame.len() as f64;
                last = Some(frame);
                println!(
                    "{}",
                    serde_json::json!({"scene":scene,"size":size,"pixels":[pw,ph],"turn":turn.name(),
                        "layout_ms":ms(layout),"raster_ms":ms(raster),"copy_ms":ms(copied),
                        "changed":px,"box":boxed,"retained_ms":ms(retained),"drawn_ms":ms(drawn),"retained_box":retained_box})
                );
                summary
                    .entry((scene.to_owned(), size.clone(), turn.name()))
                    .or_default()
                    .push(Sample {
                        layout: ms(layout),
                        raster: ms(raster),
                        copy: ms(copied),
                        changed: px,
                        boxed,
                        retained: ms(retained),
                        retained_box,
                        drawn: ms(drawn),
                    });
            }
        }
    }
    eprintln!(
        "{:<5} {:<16} {:<6} {:>9} {:>9} {:>8} {:>9} {:>8} {:>10} {:>8} {:>8}",
        "scene",
        "size",
        "turn",
        "layout",
        "raster",
        "copy",
        "changed",
        "box",
        "retained",
        "drawn",
        "kept box"
    );
    for ((scene, size, turn), samples) in &summary {
        let col = |f: fn(&Sample) -> f64| median(&mut samples.iter().map(f).collect::<Vec<_>>());
        eprintln!(
            "{:<5} {:<16} {:<6} {:>7.2}ms {:>7.2}ms {:>6.2}ms {:>8.2}% {:>7.2}% {:>8.2}ms {:>6.2}ms {:>7.2}%",
            scene,
            size,
            turn,
            col(|s| s.layout),
            col(|s| s.raster),
            col(|s| s.copy),
            col(|s| s.changed) * 100.,
            col(|s| s.boxed) * 100.,
            col(|s| s.retained),
            col(|s| s.drawn),
            col(|s| s.retained_box) * 100.,
        );
    }
    eprintln!("kept frames and whole ones: {apart} of 255 apart at most");
    Ok(())
}
