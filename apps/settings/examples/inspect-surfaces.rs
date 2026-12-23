// SPDX-License-Identifier: GPL-3.0-or-later
//! Private visual probes. Never construct a Config1 client or an authentication session.
#[path = "../../shell/src/prompts/polkit/layout.rs"]
mod layout;

use nidara_settings::{
    exports::Exports,
    manifest,
    session::{Raw, Session},
    view_settings::Model,
};
use nk::{
    Glyphs, Window, WindowContent, WindowStyle,
    assemblies::{Dialog, DialogContent},
};
use nk_text::{FontSet, ParleyBackend};
use nk_wayland::{Application, Event, Frame, Material, Options, Result, Surface, WindowBackground};
use serde_json::json;
use std::{sync::Arc, time::Instant};

const TITLE: &str = "Nidara · Visual fixture";

fn record(host: &Window, page: &str, commit: u64) {
    let record = json!({"pid":std::process::id(), "page":page, "commit":commit,
        "views":host.inspection_geometry()})
    .to_string();
    eprintln!("KIT_GEOMETRY {record}");
    eprintln!("CONTENT_READY commit={commit}");
}

struct Settings {
    host: Window,
    content: WindowContent,
    page: String,
}

impl Application for Settings {
    fn poll_interval_ms(&self) -> u32 {
        self.host.poll_interval_ms()
    }
    fn event(&mut self, event: Event, window: &mut Surface) -> Result<()> {
        let (_, actions) = self.host.event(event, window)?;
        if actions.iter().any(|a| a.key.0 == "key/toggle") {
            eprintln!("FIXTURE_CLICK");
        }
        self.host.commit(window, |_| self.content.clone())
    }
    fn idle(&mut self, window: &mut Surface) -> Result<()> {
        self.host.idle()?;
        self.host.commit(window, |_| self.content.clone())
    }
    fn paint(&mut self, frame: Frame) -> Result<nk_wayland::Painted> {
        self.host.paint(frame)
    }
    fn material(&self) -> Option<Material> {
        self.host.material()
    }
    fn window_background(&self) -> Option<WindowBackground> {
        self.host.window_background()
    }
    fn committed(&mut self, commit: u64) {
        record(&self.host, &self.page, commit);
    }
}

fn settings(host: &Window, e: &mut Exports, long: bool) -> Result<WindowContent> {
    e.pages = manifest::parse(
        &json!([{"id":"probe","kind":"preference","label":"settings.native.application",
        "groups":[{"i18n":"settings.native.application","items":["toggle","duration"]}]}]),
    )?;
    let option = if long {
        "Mantener la pantalla encendida hasta el próximo inicio de sesión"
    } else {
        "5 min"
    };
    let (mut session, _) = Session::start();
    let snapshot = json!({"schemaVersion":1,"keys":{
        "toggle":{"type":"boolean","value":false,"available":true,"writable":true,"ui":{"control":"toggle","title":"Atenuar la pantalla"}},
        "duration":{"type":"string","value":"a","available":true,"writable":true,"ui":{"control":"dropdown","title":"Apagar después de","options":[{"value":"a","label":"1 min"},{"value":"b","label":option}]}}
    }});
    session.handle(Raw::Snapshot(Ok((1, 1, snapshot.to_string()))));
    let mut model = Model::default();
    model.reconcile(e, &session);
    model.page(host, &session, e)
}

struct Simulated(String);
fn text(key: &str) -> String {
    match key {
        "shell.prompt.polkit.account" => "Cuenta ficticia",
        "shell.prompt.polkit.details" => "Detalles",
        "settings.native.cancel" => "Cancelar",
        "shell.prompt.polkit.authenticate" => "Autenticar",
        _ => unreachable!(),
    }
    .into()
}
impl DialogContent for Simulated {
    fn content(&mut self, host: &Window) -> nk::Node {
        let prompt = "Contraseña (simulación)";
        let message = if self.0.contains("long") {
            "Se necesita autenticación para modificar los ajustes de seguridad de todos los usuarios de este equipo."
        } else {
            "Se necesita autenticación."
        };
        layout::Form {
            icon: "",
            message,
            names: &["Demo".into()],
            user: 0,
            input: Some((
                prompt.into(),
                nk::Entry::new("polkit/input/mock", prompt, "noop", "")
                    .enabled(false)
                    .into(),
            )),
            feedback: vec![],
            failed: false,
            action: "example.invalid",
            details: &[],
            expanded: false,
            text: &text,
        }
        .content(host)
    }
    fn activated(&mut self, action: nk::Activated) -> Result<()> {
        if action.action == "details" {
            eprintln!("FIXTURE_CLICK");
        }
        Ok(())
    }
    fn inspection_committed(&mut self, host: &Window, commit: u64) {
        record(host, &self.0, commit);
    }
}

fn main() -> Result<()> {
    let page = std::env::args().nth(1).ok_or("missing page")?;
    if std::env::var_os("NK_HARNESS_RUN").is_none()
        || std::env::var("NK_INSPECT_SURFACES").as_deref() != Ok("1")
    {
        return Err("use scripts/dev/inspect-gallery --surfaces".into());
    }
    let mut e = Exports::load(&Exports::root())?;
    let appearance = nk_platform::portal::Appearance {
        dark: page.ends_with("-dark"),
        accent: [0.1, 0.4, 0.8],
        reduced_motion: true,
        reduce_transparency: true,
        window_background: "opaque".into(),
        font: "Noto Sans 11".into(),
        fixed_width_font: "monospace 11".into(),
        text_scale: 1.,
    };
    let mut host = Window::new(
        WindowStyle::load(&e, &appearance)?,
        TITLE,
        Box::new(ParleyBackend::with_system_fonts(Arc::new(
            FontSet::discover_required()?,
        ))?),
        Glyphs::new(nk_icons::Icons::new(
            "",
            &[],
            &nidara_settings::exports::icon_reference(),
        )?),
        true,
    );
    let auth = page.starts_with("auth");
    let options = Options {
        app_id: "nidara-inspect-surfaces",
        title: TITLE,
        size: if auth { (440, 385) } else { (820, 490) },
        map: true,
        material: true,
        require_material: None,
    };
    if auth {
        Dialog {
            title: TITLE.into(),
            buttons: layout::buttons(text, true),
            close_label: "Cerrar".into(),
        }
        .run_parentless(host, options, None, &mut Simulated(page))?;
        Ok(())
    } else {
        let content = settings(&host, &mut e, page.contains("long"))?;
        host.show(content.clone());
        nk_wayland::run(
            Settings {
                host,
                content,
                page,
            },
            options,
            Instant::now(),
        )
    }
}
