// SPDX-License-Identifier: GPL-3.0-or-later
//! Which screen or window an app may see (#1194). xdg-desktop-portal-wlr hands its chooser
//! one line per thing it can share (`chooser_type = dmenu`): `Monitor: <name> …` per screen
//! and `Window: <title> (<identifier>)` per window, only the kinds the app asked for. The
//! user marks one (the kit's window chooser, marking: owner 12-12, "choose, then Share") and
//! takes it with Share; the answer is the index of its line, and the chooser prints that line
//! back (xdpw accepts only a line it offered).
//!
//! The pictures are taken before the dialog maps, or it would show itself: a screen through
//! `grim`, as the shell's own screenshots are; a window through Hyalo's capture of it (its
//! identifier is Hyalo's, the one the dock captures by), which only a layer surface may ask
//! for, so a 1×1 transparent one lives on the background for as long as that takes. A
//! picture that does not come leaves a quiet box; it never delays the question for long.
use super::run::{Prompt, ask};
use nk::assemblies::{Dialog, DialogAnswer, DialogButton, WindowChooser, WindowEntry};
use nk::{Activated, Column, Label, Node, Space, Type, Value, Weight, Window};
use nk_platform::exports::Exports;
use nk_render::Raster;
use nk_wayland::{
    Application, CaptureFailure, CaptureId, Edges, Event, Frame, KeyboardMode, LayerLevel,
    LayerPlacement, LayerSpec, Material, Options, Surface,
};
use std::{
    collections::HashMap,
    process::{Command, Stdio},
    sync::{Arc, mpsc},
    time::{Duration, Instant},
};

/// A picture's size: twice the chooser's box, for a scale-2 screen.
const PICTURE: (u32, u32) = (384, 240);
/// grim's own downscale before ours: a 4K screen comes back 960 px wide.
const GRIM_SCALE: &str = "0.25";
const GRIM_DEADLINE: Duration = Duration::from_secs(4);
/// How long the window pictures may take, all of them.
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
            if id.contains([')', '(']) {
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
    /// Sources with a picture, set on the host under `picture_id`.
    pictured: Vec<bool>,
    changed: bool,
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
            pictured: vec![false; sources.len()],
            sources,
            screens,
            windows,
            chosen: None,
            changed: false,
        }
    }

    fn chooser(&self, key: &str, name: String, action: &str, of: &[usize]) -> Node {
        let entries = of
            .iter()
            .map(|&i| {
                let title = match &self.sources[i] {
                    Source::Screen { label, .. } => label.clone(),
                    Source::Window { title, .. } => title.clone(),
                };
                WindowEntry::new(title, self.pictured[i].then(|| picture_id(i)))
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
                        self.chooser(&format!("share/{kind}/chooser"), text(key), action, of),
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

    fn prepare(&mut self, host: &mut Window) {
        let mut pictures: HashMap<String, Arc<Raster>> = HashMap::new();
        for &i in &self.screens {
            if let Source::Screen { name, .. } = &self.sources[i] {
                match screen_picture(name, i) {
                    Ok(p) => {
                        pictures.insert(picture_id(i), Arc::new(p));
                    }
                    Err(e) => eprintln!("nidara-shell: no picture of screen {name}: {e}"),
                }
            }
        }
        let windows: Vec<(usize, String)> = self
            .windows
            .iter()
            .filter_map(|&i| match &self.sources[i] {
                Source::Window { id, .. } => Some((i, id.clone())),
                _ => None,
            })
            .collect();
        for (i, p) in window_pictures(windows) {
            pictures.insert(picture_id(i), Arc::new(p));
        }
        for (i, pictured) in self.pictured.iter_mut().enumerate() {
            *pictured = pictures.contains_key(&picture_id(i));
        }
        host.set_pictures(pictures);
    }

    fn title(&self, exports: &Exports) -> Option<String> {
        Some(crate::i18n::text_for(exports, "share.title"))
    }
}

/// An output's name as Hyalo gives it (`DP-1`, `eDP-1`, `HDMI-A-1`): never an option of grim.
fn output_name(name: &str) -> bool {
    !name.starts_with('-')
        && name.len() <= 64
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
}

/// A screen as it is now, small. The file is ours alone (`$XDG_RUNTIME_DIR`) and goes at once.
fn screen_picture(name: &str, n: usize) -> Result<Raster, String> {
    if !output_name(name) {
        return Err("not an output name".into());
    }
    let dir = std::env::var_os("XDG_RUNTIME_DIR").ok_or("no runtime directory")?;
    let path =
        std::path::Path::new(&dir).join(format!("nidara-share-{}-{n}.png", std::process::id()));
    let taken = (|| {
        let mut child = Command::new("grim")
            .args(["-o", name, "-s", GRIM_SCALE, "-t", "png", "-l", "0"])
            .arg(&path)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| format!("grim: {e}"))?;
        let until = Instant::now() + GRIM_DEADLINE;
        loop {
            if let Some(status) = child.try_wait().map_err(|e| e.to_string())? {
                if !status.success() {
                    return Err(format!("grim: {status}"));
                }
                break;
            }
            if Instant::now() >= until {
                let _ = child.kill();
                let _ = child.wait();
                return Err("grim took too long".into());
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        std::fs::read(&path).map_err(|e| e.to_string())
    })();
    let _ = std::fs::remove_file(&path);
    let image = image::load_from_memory_with_format(&taken?, image::ImageFormat::Png)
        .map_err(|e| e.to_string())?
        .thumbnail(PICTURE.0, PICTURE.1)
        .to_rgba8();
    let (w, h) = image.dimensions();
    Raster::from_rgba(w as u16, h as u16, image.into_raw())
}

/// The windows' pictures that came, by source, within CAPTURE_DEADLINE.
fn window_pictures(windows: Vec<(usize, String)>) -> Vec<(usize, Raster)> {
    if windows.is_empty() {
        return Vec::new();
    }
    let (tx, rx) = mpsc::channel();
    let grab = Grab {
        wanted: windows,
        pending: HashMap::new(),
        configured: None,
        deadline: Instant::now() + CAPTURE_DEADLINE,
        done: tx,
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
        LayerSpec {
            namespace: "nidara-share-capture",
            output: None,
            layer: LayerLevel::Background,
            placement: LayerPlacement {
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
        eprintln!("nidara-shell: no window pictures: {e}");
    }
    rx.try_iter().collect()
}

/// The layer that asks for the windows' pictures: transparent, one pixel, on the background.
struct Grab {
    /// Not asked for yet: the source and Hyalo's identifier.
    wanted: Vec<(usize, String)>,
    pending: HashMap<CaptureId, usize>,
    configured: Option<Instant>,
    deadline: Instant,
    done: mpsc::Sender<(usize, Raster)>,
}

impl Application for Grab {
    fn poll_interval_ms(&self) -> u32 {
        20
    }

    fn idle(&mut self, w: &mut Surface) -> nk_wayland::Result<()> {
        let now = Instant::now();
        if now >= self.deadline {
            w.close();
            return Ok(());
        }
        let Some(configured) = self.configured else {
            return Ok(());
        };
        let mut i = 0;
        // The kit takes a few at a time and answers Busy past that: the rest wait a turn.
        while i < self.wanted.len() {
            let (source, id) = &self.wanted[i];
            match w.capture_window(id, PICTURE) {
                Ok(c) => {
                    self.pending.insert(c, *source);
                    self.wanted.remove(i);
                }
                // Not listed yet: asked again on the next turn, for a moment.
                Err(CaptureFailure::NotFound) if now < configured + LIST_GRACE => i += 1,
                Err(CaptureFailure::Busy) => break,
                Err(e) => {
                    eprintln!("nidara-shell: no picture of window {id}: {e:?}");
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
                if let Some(source) = self.pending.remove(&id) {
                    match result
                        .map_err(|e| format!("{e:?}"))
                        .and_then(|i| Raster::from_rgba(i.width as u16, i.height as u16, i.rgba))
                    {
                        Ok(p) => {
                            let _ = self.done.send((source, p));
                        }
                        Err(e) => eprintln!("nidara-shell: a window picture failed: {e}"),
                    }
                }
            }
            Event::Error(e) => {
                eprintln!("nidara-shell: window pictures: {e}");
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
pub(crate) fn open(
    status: Arc<crate::shell1::Status>,
    lines: Vec<String>,
    withdrawn: async_channel::Receiver<()>,
) -> async_channel::Receiver<Option<usize>> {
    let sources = parse(&lines);
    if sources.is_empty() {
        eprintln!("nidara-shell: nothing to share among {} lines", lines.len());
        let (tx, rx) = async_channel::bounded(1);
        let _ = tx.try_send(None);
        return rx;
    }
    let model = Model::new(sources);
    // As wide as the widest chooser wants; Hyalo keeps it on the screen.
    let most = model.screens.len().max(model.windows.len());
    let width = (most.clamp(2, 4) as u32) * 208 + 64;
    ask(
        status,
        "share",
        withdrawn,
        model,
        |exports| Dialog {
            title: crate::i18n::text_for(exports, "share.title"),
            close_label: crate::i18n::text_for(exports, "settings.window.close"),
            buttons: Vec::new(),
        },
        (width, 640),
    )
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
    fn only_output_names_reach_grim() {
        assert!(output_name("DP-1") && output_name("HDMI-A-1") && output_name("eDP-1"));
        assert!(!output_name("-o") && !output_name("a b") && !output_name("../x"));
    }
}
