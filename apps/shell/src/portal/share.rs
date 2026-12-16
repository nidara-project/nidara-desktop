// SPDX-License-Identifier: GPL-3.0-or-later
//! Which screen or window an app may see (#1194). xdg-desktop-portal-wlr hands its chooser
//! one line per thing it can share (`chooser_type = dmenu`): `Monitor: <name> …` per screen
//! and `Window: <title> (<identifier>)` per window, only the kinds the app asked for. The
//! user marks one (the kit's window chooser, marking: choose, then Share) and
//! takes it with Share; the answer is the index of its line, and the chooser prints that line
//! back (xdpw accepts only a line it offered).
//!
//! Both pictures come from Hyalo's image-copy protocol, before the dialog maps.
//! Only layer roots bind it. A transparent background layer lives for one
//! bounded batch. No screenshot goes to a file or another process.
use super::run::{Prompt, ask};
use nk::assemblies::{Dialog, DialogAnswer, DialogButton, WindowChooser, WindowEntry};
use nk::{Activated, Column, Label, Node, Space, Type, Value, Weight, Window};
use nk_platform::exports::Exports;
use nk_render::Raster;
use nk_wayland::{
    Application, CaptureFailure, CaptureId, Edges, Event, Frame, KeyboardMode, Material, Options,
    ShellSurfaceLevel, ShellSurfacePlacement, ShellSurfaceSpec, Surface,
};
use std::{
    collections::HashMap,
    sync::Arc,
    time::{Duration, Instant},
};

/// A picture's size: twice the chooser's box, for a scale-2 screen.
const PICTURE: (u32, u32) = (384, 240);
/// At most two full-sized shm buffers and 32 MiB of finished thumbnails.
/// Every source remains selectable if its picture is missing.
const IN_FLIGHT: usize = 2;
const MAX_PICTURES: usize = (32 << 20) / (PICTURE.0 as usize * PICTURE.1 as usize * 4);
/// One budget for all screens and windows together.
const CAPTURE_DEADLINE: Duration = Duration::from_millis(2500);
/// Hyalo's list of windows reaches a new connection just after it maps.
const LIST_GRACE: Duration = Duration::from_millis(500);

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Source {
    Screen {
        line: usize,
        name: String,
        label: String,
    },
    Window {
        line: usize,
        title: String,
        id: String,
    },
}

impl Source {
    /// Identical monitors can have the same description. Keep the
    /// connector at the front even when the caption must be ellipsized.
    fn caption(&self, window: &str, position: usize) -> String {
        match self {
            Self::Screen { name, label, .. } if label != name => format!("{name} · {label}"),
            Self::Screen { name, .. } => name.clone(),
            Self::Window { title, .. } if title.trim().is_empty() => format!("{window} {position}"),
            Self::Window { title, .. } => title.clone(),
        }
    }

    fn line(&self) -> usize {
        match self {
            Self::Screen { line, .. } | Self::Window { line, .. } => *line,
        }
    }
}

/// xdpw's lines, as the things they name. A line not understood is not offered.
pub(crate) fn parse(lines: &[String]) -> Vec<Source> {
    let mut out = Vec::new();
    for (line, text) in lines.iter().enumerate() {
        if let Some(rest) = text.strip_prefix("Monitor: ") {
            let (name, label) = rest.split_once(' ').unwrap_or((rest, ""));
            if name.is_empty() || name.chars().any(char::is_whitespace) {
                continue;
            }
            let label = label.trim();
            out.push(Source::Screen {
                line,
                name: name.to_owned(),
                label: if label.is_empty() { name } else { label }.to_owned(),
            });
        } else if let Some(rest) = text.strip_prefix("Window: ") {
            // The identifier is the LAST parenthesis: a title may carry its own.
            let Some(body) = rest.strip_suffix(')') else {
                continue;
            };
            let Some(open) = body.rfind('(') else {
                continue;
            };
            let id = &body[open + 1..];
            let Some(title) = body[..open].strip_suffix(' ') else {
                continue;
            };
            if id.is_empty() || id.contains([')', '(']) {
                continue;
            }
            out.push(Source::Window {
                line,
                title: title.to_owned(),
                id: id.to_owned(),
            });
        }
    }
    out
}

struct Model {
    sources: Vec<Source>,
    /// What each chooser lists, by index into `sources`.
    screens: Vec<usize>,
    windows: Vec<usize>,
    chosen: Option<usize>,
    pictures: HashMap<usize, Arc<Raster>>,
    changed: bool,
}

impl Drop for Model {
    fn drop(&mut self) {
        // The parentless host has released its references by now.
        for (_, picture) in self.pictures.drain() {
            if let Ok(picture) = Arc::try_unwrap(picture) {
                picture.wipe();
            }
        }
    }
}

fn picture_id(source: usize) -> String {
    format!("share/picture/{source}")
}

impl Model {
    fn new(sources: Vec<Source>) -> Self {
        let screens = (0..sources.len())
            .filter(|&i| matches!(sources[i], Source::Screen { .. }))
            .collect();
        let windows = (0..sources.len())
            .filter(|&i| matches!(sources[i], Source::Window { .. }))
            .collect();
        Self {
            pictures: HashMap::new(),
            sources,
            screens,
            windows,
            chosen: None,
            changed: false,
        }
    }

    fn chooser(&self, key: &str, name: String, action: &str, of: &[usize], window: &str) -> Node {
        let entries = of
            .iter()
            .enumerate()
            .map(|(n, &i)| {
                let title = self.sources[i].caption(window, n + 1);
                WindowEntry::new(title, self.pictures.contains_key(&i).then(|| picture_id(i)))
            })
            .collect();
        let marked = self.chosen.and_then(|c| of.iter().position(|&i| i == c));
        WindowChooser::new(key, name, action, entries, None)
            .marking(marked)
            .into()
    }
}

impl Prompt for Model {
    type Answer = Option<usize>;

    fn content(&mut self, host: &Window, exports: &Exports) -> Node {
        let text = |key| crate::i18n::text_for(exports, key);
        let types = &host.look().types;
        let body = types.style(Type::Body, Weight::Regular);
        let heading = types.style(Type::Body, Weight::Semibold);
        let mut rows: Vec<Node> = vec![
            Label::new("share/body", text("share.body"), body)
                .lines(3)
                .into(),
        ];
        for (kind, key, action, of) in [
            ("screens", "share.screens", "share/screen", &self.screens),
            ("windows", "share.windows", "share/window", &self.windows),
        ] {
            if of.is_empty() {
                continue;
            }
            rows.push(
                Column::new(
                    format!("share/{kind}"),
                    vec![
                        Label::new(format!("share/{kind}/heading"), text(key), heading.clone())
                            .into(),
                        self.chooser(
                            &format!("share/{kind}/chooser"),
                            text(key),
                            action,
                            of,
                            &text("widget.screenshot.mode.window"),
                        ),
                    ],
                )
                .gap(Space::S2)
                .into(),
            );
        }
        Column::new("share", rows).gap(Space::S4).into()
    }

    fn activated(&mut self, action: Activated) {
        let of = match action.action.as_str() {
            "share/screen" => &self.screens,
            "share/window" => &self.windows,
            _ => return,
        };
        if let Some(Value::Index(n)) = action.value
            && let Some(&source) = of.get(n)
        {
            self.chosen = Some(source);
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
                id: "cancel".into(),
                label: text("share.cancel"),
                default: false,
                cancel: true,
                destructive: false,
                enabled: true,
            },
            DialogButton {
                id: "share".into(),
                label: text("share.share"),
                default: true,
                cancel: false,
                destructive: false,
                enabled: self.chosen.is_some(),
            },
        ]
    }

    fn answer(&self, response: Option<&DialogAnswer>) -> Option<usize> {
        match response {
            Some(DialogAnswer::Button(id)) if id == "share" => {
                self.chosen.map(|c| self.sources[c].line())
            }
            _ => None,
        }
    }

    fn ended(&self) -> Option<usize> {
        None
    }

    fn prepare(&mut self, host: &mut Window, current: &dyn Fn() -> bool) {
        capture(&self.sources, &mut self.pictures, current);
        if current() {
            host.set_pictures(
                self.pictures
                    .iter()
                    .map(|(&i, p)| (picture_id(i), p.clone()))
                    .collect(),
            );
        }
    }

    fn size_limit(&self, host: &Window) -> (u32, u32) {
        // Let the kit measure its own columns, outline and dialog margins.
        (host.look().frame.content.ceil() as u32, 640)
    }

    fn title(&self, exports: &Exports) -> Option<String> {
        Some(crate::i18n::text_for(exports, "share.title"))
    }
}

fn capture(
    sources: &[Source],
    pictures: &mut HashMap<usize, Arc<Raster>>,
    current: &dyn Fn() -> bool,
) {
    if !current() || sources.is_empty() {
        return;
    }
    let grab = Grab {
        sources,
        wanted: (0..sources.len()).collect(),
        pending: HashMap::new(),
        configured: None,
        deadline: Instant::now() + CAPTURE_DEADLINE,
        pictures,
        current,
    };
    let run = nk_wayland::run_layer(
        grab,
        Options {
            material: false,
            map: true,
            app_id: "nidara-share-capture",
            title: "",
            size: (1, 1),
            require_material: None,
        },
        ShellSurfaceSpec {
            namespace: "nidara-share-capture",
            output: None,
            layer: ShellSurfaceLevel::Background,
            placement: ShellSurfacePlacement {
                anchor: Edges::TOP | Edges::LEFT,
                size: (1, 1),
                exclusive_zone: 0,
                margin: [0; 4],
                keyboard: KeyboardMode::None,
            },
        },
        None,
        Instant::now(),
    );
    if let Err(e) = run {
        eprintln!("nidara-shell: no share pictures: {e}");
    }
}

struct Grab<'a> {
    sources: &'a [Source],
    wanted: Vec<usize>,
    pending: HashMap<CaptureId, usize>,
    configured: Option<Instant>,
    deadline: Instant,
    pictures: &'a mut HashMap<usize, Arc<Raster>>,
    current: &'a dyn Fn() -> bool,
}

impl Application for Grab<'_> {
    fn poll_interval_ms(&self) -> u32 {
        20
    }

    fn idle(&mut self, w: &mut Surface) -> nk_wayland::Result<()> {
        let now = Instant::now();
        if now >= self.deadline || !(self.current)() || self.pictures.len() >= MAX_PICTURES {
            w.close();
            return Ok(());
        }
        let Some(configured) = self.configured else {
            return Ok(());
        };
        let mut i = 0;
        while i < self.wanted.len()
            && self.pending.len() < IN_FLIGHT
            && self.pending.len() + self.pictures.len() < MAX_PICTURES
        {
            let source = self.wanted[i];
            let request = match &self.sources[source] {
                Source::Screen { name, .. } => w.capture_output(name, PICTURE),
                Source::Window { id, .. } => w.capture_window(id, PICTURE),
            };
            match request {
                Ok(c) => {
                    self.pending.insert(c, source);
                    self.wanted.remove(i);
                }
                // Not listed yet: asked again on the next turn, for a moment.
                Err(CaptureFailure::NotFound) if now < configured + LIST_GRACE => i += 1,
                Err(CaptureFailure::Busy) => break,
                Err(e) => {
                    eprintln!("nidara-shell: no picture of source {source}: {e:?}");
                    self.wanted.remove(i);
                }
            }
        }
        if self.wanted.is_empty() && self.pending.is_empty() {
            w.close();
        }
        Ok(())
    }

    fn event(&mut self, event: Event, w: &mut Surface) -> nk_wayland::Result<()> {
        match event {
            Event::Configure => {
                self.configured.get_or_insert_with(Instant::now);
            }
            Event::Capture { id, result } => {
                if let Some(source) = self.pending.remove(&id)
                    && (self.current)()
                    && Instant::now() < self.deadline
                {
                    #[cfg(test)]
                    if let Ok(image) = &result {
                        super::headless::observe_preview(&self.sources[source], image);
                    }
                    match result
                        .map_err(|e| format!("{e:?}"))
                        .and_then(|i| Raster::from_rgba(i.width as u16, i.height as u16, i.rgba))
                    {
                        Ok(p) => {
                            self.pictures.insert(source, Arc::new(p));
                        }
                        Err(e) => eprintln!("nidara-shell: a share picture failed: {e}"),
                    }
                }
            }
            Event::Error(e) => {
                eprintln!("nidara-shell: share pictures: {e}");
                w.close();
            }
            Event::CloseRequested => w.close(),
            _ => {}
        }
        Ok(())
    }

    fn paint(&mut self, f: Frame) -> nk_wayland::Result<nk_wayland::Painted> {
        Ok(vec![0; f.pixel_width as usize * f.pixel_height as usize * 4].into())
    }

    fn material(&self) -> Option<Material> {
        None
    }
}

/// Ask which of `lines` to share; the answer is the index of a line, once, or `None`.
pub(super) fn open(
    request: super::Request,
    lines: Vec<String>,
) -> async_channel::Receiver<Option<usize>> {
    let sources = parse(&lines);
    if sources.is_empty() {
        eprintln!("nidara-shell: nothing to share among {} lines", lines.len());
        let (tx, rx) = async_channel::bounded(1);
        let _ = tx.try_send(None);
        return rx;
    }
    let model = Model::new(sources);
    ask(request, "share", model, |exports| Dialog {
        title: crate::i18n::text_for(exports, "share.title"),
        close_label: crate::i18n::text_for(exports, "settings.window.close"),
        buttons: Vec::new(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(all: &[&str]) -> Vec<String> {
        all.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn xdpw_lines_name_screens_and_windows_and_nothing_else() {
        let got = parse(&lines(&[
            "Monitor: DP-1",
            "Monitor: eDP-1 BOE 0x0BCA",
            "Window: notes (draft) — Editor (1a2b)",
            "Window:  (ff)",
            "Window: no identifier",
            "Window: unnamed ()",
            "Window: a (b) c)",
            "Monitor:  DP-2",
            "Region: 0,0 10x10",
            "",
        ]));
        assert_eq!(
            got,
            vec![
                Source::Screen {
                    line: 0,
                    name: "DP-1".into(),
                    label: "DP-1".into()
                },
                Source::Screen {
                    line: 1,
                    name: "eDP-1".into(),
                    label: "BOE 0x0BCA".into()
                },
                Source::Window {
                    line: 2,
                    title: "notes (draft) — Editor".into(),
                    id: "1a2b".into()
                },
                Source::Window {
                    line: 3,
                    title: String::new(),
                    id: "ff".into()
                },
            ]
        );
    }

    #[test]
    fn captions_disambiguate_identical_monitor_models_and_untitled_windows() {
        let sources = parse(&lines(&[
            "Monitor: DP-1 Studio",
            "Monitor: DP-2 Studio",
            "Monitor: HDMI-1",
            "Window:  (a)",
            "Window:   (b)",
        ]));
        assert_eq!(sources[0].caption("Window", 1), "DP-1 · Studio");
        assert_eq!(sources[1].caption("Window", 2), "DP-2 · Studio");
        assert_eq!(sources[2].caption("Window", 3), "HDMI-1");
        assert_eq!(sources[3].caption("Ventana", 1), "Ventana 1");
        assert_eq!(sources[4].caption("Ventana", 2), "Ventana 2");
    }

    #[test]
    fn share_answers_the_marked_line_and_nothing_before_a_mark() {
        let mut m = Model::new(parse(&lines(&[
            "Region: ignored",
            "Monitor: DP-1",
            "Window: a (1)",
            "Window: b (2)",
        ])));
        let share = DialogAnswer::Button("share".into());
        assert_eq!(m.answer(Some(&share)), None, "nothing marked yet");
        let pick = |action: &str, n| Activated {
            key: "k".into(),
            action: action.into(),
            value: Some(Value::Index(n)),
        };
        m.activated(pick("share/window", 1));
        assert_eq!(m.answer(Some(&share)), Some(3));
        m.activated(pick("share/screen", 0));
        assert_eq!(
            m.answer(Some(&share)),
            Some(1),
            "one choice across both lists"
        );
        m.activated(pick("share/window", 7));
        assert_eq!(m.answer(Some(&share)), Some(1), "no such window: kept");
        assert_eq!(m.answer(Some(&DialogAnswer::Cancel)), None);
        assert_eq!(m.answer(None), None, "closed without an answer");
    }

    #[test]
    fn withdrawn_preview_needs_no_display_and_never_opens_a_connection() {
        let sources = parse(&lines(&["Monitor: DP-1", "Window: A (3)"]));
        let mut pictures = HashMap::new();
        capture(&sources, &mut pictures, &|| false);
        assert!(pictures.is_empty());
    }
}
