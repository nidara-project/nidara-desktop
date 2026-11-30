// SPDX-License-Identifier: GPL-3.0-or-later
//! Opt-in Wayland acceptance client for the toolkit's Settings search fields.
use nk::ime_gate::{Observer, Snapshot};
use nk::{AppWindow, Glyphs, Labels, Page, WindowLook};
use nk_settings::{exports::Exports, portal::Portal};
use nk_text::{FontSet, ParleyBackend};
use nk_wayland::{Application, Event, Frame, Material, Options, Result, Window, WindowBackground};
use std::collections::BTreeSet;
use std::fs::{File, read_to_string};
use std::io::Write;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;

struct Gate {
    log: File,
    barrier: PathBuf,
    fault: PathBuf,
    ime_count: u64,
    applied: BTreeSet<&'static str>,
}

impl Gate {
    fn new() -> Result<Self> {
        let path = |name| {
            std::env::var_os(name)
                .map(PathBuf::from)
                .ok_or_else(|| format!("missing {name}"))
        };
        Ok(Self {
            log: File::create(path("NK_IME_STATE_LOG")?).map_err(|e| e.to_string())?,
            barrier: path("NK_IME_BARRIER_FILE")?,
            fault: path("NK_IME_FAULT_FILE")?,
            ime_count: 0,
            applied: BTreeSet::new(),
        })
    }
}

impl Observer for Gate {
    fn dispatch(&mut self, event: &mut Event, composing: bool) -> bool {
        let fault = read_to_string(&self.fault).unwrap_or_default();
        let fault = fault.trim();
        if let Event::Ime(batch) = event {
            self.ime_count += 1;
            if fault == "preedit" && batch.preedit.as_ref().is_some_and(|p| !p.0.is_empty()) {
                batch.preedit = None;
                self.applied.insert("preedit");
            }
            if fault == "commit" && batch.commit.take().is_some() {
                self.applied.insert("commit");
            }
        }
        if fault == "cancel"
            && composing
            && (matches!(event, Event::Ime(_))
                || matches!(event, Event::Key(key) if key.sym == 0xff1b))
        {
            self.applied.insert("cancel");
            return false;
        }
        true
    }

    fn cursor(&mut self, snapshot: Snapshot<'_>) -> Result<[i32; 4]> {
        let mut rect = snapshot.rect;
        if read_to_string(&self.fault).unwrap_or_default().trim() == "cursor" {
            rect[0] += 80;
            self.applied.insert("cursor");
        }
        let state = serde_json::json!({
            "text": snapshot.text,
            "display": snapshot.display,
            "preedit": snapshot.preedit,
            "rect": snapshot.rect,
            "ime_count": self.ime_count,
            "faults": self.applied,
            "barrier": read_to_string(&self.barrier).map_err(|e| e.to_string())?,
            // Only advertise readiness after fcitx has acknowledged the text input.
            // A mapped window and a populated catalogue can both precede its keyboard grab.
            "catalogue_ready": self.ime_count > 0,
        });
        writeln!(self.log, "IME_STATE {state}").map_err(|e| e.to_string())?;
        self.log.flush().map_err(|e| e.to_string())?;
        Ok(rect)
    }
}

struct SearchProbe {
    host: AppWindow,
    query: String,
    label: String,
    clear: String,
}

impl SearchProbe {
    fn page(query: &str, label: &str, clear: &str) -> Page {
        let search = nk::SearchEntry::new("settings-search", label, "search", query, clear)
            .placeholder(label);
        Page {
            sidebar: nk::Spacer::new("unused-sidebar").into(),
            content: nk::Column::new("search-probe", vec![search.into()])
                .padding(nk::Padding::all(nk::Space::S3))
                .into(),
            title: TITLE.into(),
            can_back: false,
            can_forward: false,
        }
    }

    fn update(&mut self, actions: Vec<nk::Activated>, window: &mut Window) -> Result<()> {
        for action in actions {
            if action.action == "search"
                && let Some(nk::Value::Text(query)) = action.value
            {
                self.query = query;
                self.host
                    .show(Self::page(&self.query, &self.label, &self.clear));
            }
        }
        self.host.commit(window, |_| {
            Self::page(&self.query, &self.label, &self.clear)
        })
    }
}

impl Application for SearchProbe {
    fn poll_interval_ms(&self) -> u32 {
        self.host.poll_interval_ms()
    }
    fn event(&mut self, event: Event, window: &mut Window) -> Result<()> {
        let configure = matches!(&event, Event::Configure);
        let (_, actions) = self.host.event(event, window)?;
        if configure {
            self.host.focus_first_under("search-probe");
        }
        self.update(actions, window)
    }
    fn idle(&mut self, window: &mut Window) -> Result<()> {
        let actions = self.host.idle()?;
        self.update(actions, window)
    }
    fn paint(&mut self, frame: Frame) -> Result<Vec<u8>> {
        self.host.paint(frame)
    }
    fn material(&self) -> Option<Material> {
        self.host.material()
    }
    fn window_background(&self) -> Option<WindowBackground> {
        self.host.window_background()
    }
}

const TITLE: &str = "Settings IME acceptance";

fn run() -> Result<()> {
    let mode = std::env::args().nth(1).ok_or("expected search or fonts")?;
    if mode != "search" && mode != "fonts" {
        return Err("expected search or fonts".into());
    }
    let exports = Exports::load(&Exports::root())?;
    let bus = zbus::blocking::Connection::session().map_err(|e| e.to_string())?;
    let mut appearance = Portal::watch(&bus)?.read()?;
    // The pixel oracle uses blue to find the IME's selected candidate. Keep
    // the kit's focus ring visible in a different exported accent.
    let orange = exports.colors["accents"]["orange"]
        .as_str()
        .ok_or("missing orange accent in the Settings export")?;
    let [red, green, blue, _] = nk::parse_color(orange)?.components;
    appearance.accent = [red.into(), green.into(), blue.into()];
    let mut host = AppWindow::new(
        WindowLook::load(&exports, &appearance)?,
        Labels {
            show_sidebar: String::new(),
            hide_sidebar: String::new(),
            back: String::new(),
            forward: String::new(),
        },
        TITLE,
        Box::new(ParleyBackend::with_system_fonts(Arc::new(
            FontSet::discover_required()?,
        ))?),
        Glyphs::new(nk_icons::Icons::new(
            "",
            &[],
            &nk_settings::exports::icon_reference(),
        )?),
        appearance.reduced_motion,
    )
    .single_page();
    host.observe_ime(Gate::new()?);
    let options = Options {
        app_id: "nidara-settings-ime",
        title: TITLE,
        size: (640, 720),
        map: true,
        material: mode == "fonts",
        require_material: None,
    };
    if mode == "fonts" {
        return nk::FontDialog::new(nk::FontChoice::new("Noto Sans", nk::FontSize::Points(11.)))
            .run_ime_gate(host, options);
    }
    let mut app = SearchProbe {
        host,
        query: String::new(),
        label: exports.text("settings.search.placeholder")?.into(),
        clear: exports.text("settings.native.font.clear")?.into(),
    };
    app.host
        .show(SearchProbe::page(&app.query, &app.label, &app.clear));
    nk_wayland::run(app, options, Instant::now())
}

fn main() {
    if let Err(error) = run() {
        eprintln!("IME_PROBE_ERROR {error}");
        std::process::exit(1);
    }
}
