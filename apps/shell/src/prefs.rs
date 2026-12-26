// SPDX-License-Identifier: GPL-3.0-or-later
//! The dock's ordinary preferences (DOCK.md §3): GSettings `org.nidara.dock` read on a GLib
//! thread of its own, following its change signals. Writes go through Config1 (the dock
//! menu, the Settings page), never here; `pinned`/`layout` are never read here (the layout
//! is Applications1's). Reduce transparency is `org.nidara.appearance`'s, read the same way;
//! reduced motion is `org.gnome.desktop.interface` `enable-animations` off, the key the
//! appearance portal reads for its own `reduced-motion`.
use crate::geometry::Position;
use gio::prelude::*;

pub const SCHEMA: &str = "org.nidara.dock";
pub const APPEARANCE: &str = "org.nidara.appearance";
pub const INTERFACE: &str = "org.gnome.desktop.interface";

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Prefs {
    pub position: Position,
    /// The preferred size; the fit factor may draw it smaller, never stores it.
    pub icon_size: u32,
    pub indicators: bool,
    pub magnification: bool,
    /// The largest an icon grows under the pointer, before the bounds cap it.
    pub max_icon_size: u32,
    pub auto_hide: bool,
    pub hide_delay_ms: u32,
    /// The glass becomes solid (the tokens' reduce-transparency variant).
    pub reduce_transparency: bool,
    /// No travelling animation: attention is a still mark (APPLICATIONS1-DOCK.md §5).
    pub reduce_motion: bool,
}
impl Default for Prefs {
    fn default() -> Self {
        Self {
            position: Position::Bottom,
            icon_size: 64,
            indicators: true,
            magnification: true,
            max_icon_size: 128,
            auto_hide: false,
            hide_delay_ms: 500,
            reduce_transparency: false,
            reduce_motion: false,
        }
    }
}

/// What GSettings holds, before the schema's bounds are applied.
#[derive(Clone, Debug, PartialEq)]
pub struct Stored {
    pub position: String,
    pub icon_size: i32,
    pub indicators: bool,
    pub magnification: bool,
    pub max_icon_size: i32,
    pub auto_hide: bool,
    pub hide_delay: i32,
    pub reduce_transparency: bool,
    pub reduce_motion: bool,
}

/// The schema's own bounds; an out-of-range stored value is read at its nearest bound.
pub fn read(s: &Stored) -> Prefs {
    Prefs {
        position: Position::parse(&s.position).unwrap_or(Position::Bottom),
        icon_size: s.icon_size.clamp(32, 96) as u32,
        indicators: s.indicators,
        magnification: s.magnification,
        max_icon_size: s.max_icon_size.clamp(64, 128) as u32,
        auto_hide: s.auto_hide,
        hide_delay_ms: s.hide_delay.clamp(0, 2000) as u32,
        reduce_transparency: s.reduce_transparency,
        reduce_motion: s.reduce_motion,
    }
}

fn settings(schema: &str, key: &str) -> Option<gio::Settings> {
    let found = gio::SettingsSchemaSource::default()
        .and_then(|s| s.lookup(schema, true))
        .filter(|s| s.has_key(key));
    if found.is_none() {
        eprintln!("nidara-shell: no {schema} schema with {key}; using its default");
    }
    found.map(|_| gio::Settings::new(schema))
}

/// Runs forever on its own thread. A missing schema leaves its defaults, said once.
pub fn watch(emit: impl Fn(Prefs) + 'static) {
    let ctx = glib::MainContext::new();
    let _guard = ctx.acquire();
    let _ = ctx.with_thread_default(|| {
        let dock = settings(SCHEMA, "position");
        let appearance = settings(APPEARANCE, "reduce-transparency");
        let interface = settings(INTERFACE, "enable-animations");
        let get = {
            let (dock, appearance, interface) =
                (dock.clone(), appearance.clone(), interface.clone());
            move || {
                let d = Prefs::default();
                let int = |key, default: u32| dock.as_ref().map_or(default as i32, |s| s.int(key));
                let flag = |key, default| dock.as_ref().map_or(default, |s| s.boolean(key));
                read(&Stored {
                    position: dock
                        .as_ref()
                        .map_or(String::from("bottom"), |s| s.string("position").into()),
                    icon_size: int("icon-size", d.icon_size),
                    indicators: flag("show-indicators", d.indicators),
                    magnification: flag("magnification", d.magnification),
                    max_icon_size: int("max-icon-size", d.max_icon_size),
                    auto_hide: flag("auto-hide", d.auto_hide),
                    hide_delay: int("hide-delay", d.hide_delay_ms),
                    reduce_transparency: appearance
                        .as_ref()
                        .is_some_and(|s| s.boolean("reduce-transparency")),
                    reduce_motion: interface
                        .as_ref()
                        .is_some_and(|s| !s.boolean("enable-animations")),
                })
            }
        };
        let emit = std::rc::Rc::new(emit);
        let get = std::rc::Rc::new(get);
        emit(get());
        let watched = [
            (
                dock,
                &[
                    "position",
                    "icon-size",
                    "show-indicators",
                    "magnification",
                    "max-icon-size",
                    "auto-hide",
                    "hide-delay",
                ][..],
            ),
            (appearance, &["reduce-transparency"][..]),
            (interface, &["enable-animations"][..]),
        ];
        for (s, keys) in watched.iter() {
            if let Some(s) = s {
                let (emit, get, keys) = (emit.clone(), get.clone(), keys.to_vec());
                s.connect_changed(None, move |_, key| {
                    if keys.contains(&key) {
                        emit(get());
                    }
                });
            }
        }
        glib::MainLoop::new(Some(&ctx), false).run();
        drop(watched);
    });
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Bar {
    pub show_title: bool,
    /// A chip of the island also opens what it stands for.
    pub chip_opens: bool,
    pub launcher: Option<String>,
    pub hidden_tray: std::collections::HashSet<String>,
}

impl Default for Bar {
    fn default() -> Self {
        Self {
            show_title: true,
            chip_opens: false,
            launcher: None,
            hidden_tray: Default::default(),
        }
    }
}

impl Bar {
    pub(crate) fn read<'a>(
        show_title: bool,
        launcher: &str,
        hidden: impl IntoIterator<Item = &'a str>,
    ) -> Self {
        Self {
            show_title,
            chip_opens: false,
            launcher: std::path::Path::new(launcher)
                .is_absolute()
                .then(|| launcher.to_owned()),
            hidden_tray: hidden
                .into_iter()
                .filter_map(|key| key.strip_prefix("tray:"))
                .filter(|id| !id.is_empty())
                .map(str::to_owned)
                .collect(),
        }
    }
}

/// Follow the bar's keys regardless of who wrote them, on a GLib watcher thread.
pub fn watch_bar(emit: impl Fn(Bar) + 'static) {
    let ctx = glib::MainContext::new();
    let _guard = ctx.acquire();
    let _ = ctx.with_thread_default(|| {
        let title = settings("org.nidara.bar", "show-app-title");
        let launcher = settings("org.nidara.bar", "launcher-icon");
        let widgets = settings(WIDGETS, "bar-hidden");
        let get = {
            let (title, launcher, widgets) = (title.clone(), launcher.clone(), widgets.clone());
            move || {
                let mut bar = Bar::read(
                    title.as_ref().is_none_or(|s| s.boolean("show-app-title")),
                    &launcher
                        .as_ref()
                        .map_or_else(glib::GString::default, |s| s.string("launcher-icon")),
                    widgets
                        .as_ref()
                        .map_or_else(glib::StrV::default, |s| s.strv("bar-hidden"))
                        .iter()
                        .map(|key| key.as_str()),
                );
                let chip = title
                    .as_ref()
                    .is_some_and(|s| s.boolean("chip-opens-panel"));
                bar.chip_opens = chip;
                bar
            }
        };
        let watched = [
            (title.clone(), "show-app-title"),
            (title, "chip-opens-panel"),
            (launcher, "launcher-icon"),
            (widgets, "bar-hidden"),
        ];
        let emit = std::rc::Rc::new(emit);
        for (s, key) in &watched {
            if let Some(s) = s {
                let (emit, get) = (emit.clone(), get.clone());
                s.connect_changed(Some(key), move |_, _| emit(get()));
            }
        }
        emit(get());
        glib::MainLoop::new(Some(&ctx), false).run();
        drop(watched);
    });
}

pub const REGION: &str = "org.nidara.region";

/// How the clock reads (`org.nidara.region`), on its own thread like `watch`.
pub fn watch_region(emit: impl Fn(crate::barmodel::Region) + 'static) {
    let ctx = glib::MainContext::new();
    let _guard = ctx.acquire();
    let _ = ctx.with_thread_default(|| {
        let region = settings(REGION, "time-format");
        let get = {
            let region = region.clone();
            move || {
                let d = crate::barmodel::Region::default();
                region
                    .as_ref()
                    .map_or(d.clone(), |s| crate::barmodel::Region {
                        twelve_hour: s.string("time-format") == "12h",
                        seconds: s.boolean("show-seconds"),
                        date: s.string("date-format").into(),
                    })
            }
        };
        emit(get());
        if let Some(s) = &region {
            s.connect_changed(None, move |_, key| {
                if ["time-format", "date-format", "show-seconds"].contains(&key) {
                    emit(get());
                }
            });
        }
        glib::MainLoop::new(Some(&ctx), false).run();
        drop(region);
    });
}

pub const NOTIFICATIONS: &str = "org.nidara.notifications";

/// Do Not Disturb, the focus widget's: `do-not-disturb` is its only home (the TS
/// NotifService's rule). Runs forever on its own thread.
pub fn watch_dnd(emit: impl Fn(bool) + 'static) {
    let ctx = glib::MainContext::new();
    let _guard = ctx.acquire();
    let _ = ctx.with_thread_default(|| {
        let s = settings(NOTIFICATIONS, "do-not-disturb");
        emit(s.as_ref().is_some_and(|s| s.boolean("do-not-disturb")));
        if let Some(s) = &s {
            s.connect_changed(Some("do-not-disturb"), move |s, _| {
                emit(s.boolean("do-not-disturb"))
            });
        }
        glib::MainLoop::new(Some(&ctx), false).run();
        drop(s);
    });
}

/// All banner policy keys, observed on one GLib context without polling.
pub fn watch_notifications(emit: impl Fn(crate::notifications::Preferences) + 'static) {
    let ctx = glib::MainContext::new();
    let _guard = ctx.acquire();
    let _ = ctx.with_thread_default(|| {
        let n = settings(NOTIFICATIONS, "popup-timeout");
        let g = settings("org.nidara.gaming", "silence-notifications");
        let i = settings(INTERFACE, "icon-theme");
        let read = std::rc::Rc::new(move || crate::notifications::Preferences {
            popup_seconds: n
                .as_ref()
                .map_or(6, |s| s.int("popup-timeout").max(0) as u32),
            dnd: n.as_ref().is_some_and(|s| s.boolean("do-not-disturb")),
            silence_games: g
                .as_ref()
                .is_none_or(|s| s.boolean("silence-notifications")),
            icon_theme: i
                .as_ref()
                .map_or_else(String::new, |s| s.string("icon-theme").to_string()),
        });
        let emit = std::rc::Rc::new(emit);
        emit(read());
        let mut held = vec![];
        for (schema, key) in [
            (NOTIFICATIONS, "popup-timeout"),
            (NOTIFICATIONS, "do-not-disturb"),
            ("org.nidara.gaming", "silence-notifications"),
            (INTERFACE, "icon-theme"),
        ] {
            if let Some(s) = settings(schema, key) {
                let (read, emit) = (read.clone(), emit.clone());
                s.connect_changed(Some(key), move |_, _| emit(read()));
                held.push(s);
            }
        }
        glib::MainLoop::new(Some(&ctx), false).run();
        drop(held);
    });
}

pub const NIGHT: &str = "org.nidara.night-light";
pub const CONTROL_CENTER: &str = "org.nidara.control-center";
pub const WIDGETS: &str = "org.nidara.widgets";

/// What the Control Center reads from GSettings, on its own thread like `watch`: dark
/// mode, Night Light, and the grid as stored (cclayout.rs).
pub enum Cc {
    NightSchedule(bool, String, String),
    Dark(bool),
    Night(Option<crate::status::Night>),
    Layout(crate::cclayout::Stored),
}

pub fn watch_cc(emit: impl Fn(Cc) + 'static) {
    let ctx = glib::MainContext::new();
    let _guard = ctx.acquire();
    let _ = ctx.with_thread_default(|| {
        let emit = std::rc::Rc::new(emit);
        let interface = settings(INTERFACE, "color-scheme");
        let night = settings(NIGHT, "enabled");
        let cc = settings(CONTROL_CENTER, "positions");
        let widgets = settings(WIDGETS, "placement");
        let dark = |s: &gio::Settings| Cc::Dark(s.string("color-scheme") == "prefer-dark");
        let lit = |s: &gio::Settings| {
            Cc::Night(Some(crate::status::Night {
                enabled: s.boolean("enabled"),
                temperature: s.int("temperature"),
            }))
        };
        let stored = {
            let (cc, widgets) = (cc.clone(), widgets.clone());
            move || {
                let mut out = crate::cclayout::Stored::default();
                if let Some(s) = &cc {
                    out.positions = s.value("positions").get().unwrap_or_default();
                    out.sizes = s.value("sizes").get().unwrap_or_default();
                }
                if let Some(s) = &widgets {
                    out.placement = s.value("placement").get().unwrap_or_default();
                }
                Cc::Layout(out)
            }
        };
        let stored = std::rc::Rc::new(stored);
        emit(interface.as_ref().map_or(Cc::Dark(false), dark));
        emit(night.as_ref().map_or(Cc::Night(None), lit));
        if let Some(s) = &night {
            emit(Cc::NightSchedule(
                s.boolean("schedule-enabled"),
                s.string("schedule-from").to_string(),
                s.string("schedule-to").to_string(),
            ));
        }
        emit(stored());
        if let Some(s) = &interface {
            let emit = emit.clone();
            s.connect_changed(Some("color-scheme"), move |s, _| emit(dark(s)));
        }
        if let Some(s) = &night {
            let emit = emit.clone();
            s.connect_changed(None, move |s, key| {
                if ["enabled", "temperature"].contains(&key) {
                    emit(lit(s))
                }
                if ["schedule-enabled", "schedule-from", "schedule-to"].contains(&key) {
                    emit(Cc::NightSchedule(
                        s.boolean("schedule-enabled"),
                        s.string("schedule-from").to_string(),
                        s.string("schedule-to").to_string(),
                    ));
                }
            });
        }
        let queued = std::rc::Rc::new(std::cell::Cell::new(false));
        for s in [&cc, &widgets].into_iter().flatten() {
            let (emit, stored, queued, ctx) =
                (emit.clone(), stored.clone(), queued.clone(), ctx.clone());
            s.connect_changed(None, move |_, _| {
                if queued.replace(true) {
                    return;
                }
                let (emit, stored, queued) = (emit.clone(), stored.clone(), queued.clone());
                // Run once after this batch of key notifications, on this watcher context.
                ctx.spawn_local(async move {
                    queued.set(false);
                    emit(stored());
                });
            });
        }
        glib::MainLoop::new(Some(&ctx), false).run();
        drop((interface, night, cc, widgets));
    });
}

/// The focus widget's click: Do Not Disturb on or off, where every reader watches it.
pub fn set_dnd(on: bool) -> Result<(), String> {
    let s = settings(NOTIFICATIONS, "do-not-disturb").ok_or("no notifications schema")?;
    s.set_boolean("do-not-disturb", on)
        .map_err(|e| e.to_string())?;
    gio::Settings::sync();
    Ok(())
}

/// One Config1 Apply of a dock key. Its answer is the committed value, which the
/// GSettings watcher above then reports: the menu never shows a value Config1 did not take.
pub fn apply(
    conn: &zbus::blocking::Connection,
    key: &str,
    value: &crate::menu::PrefValue,
) -> Result<(), String> {
    use zbus::zvariant::Value;
    let value = match value {
        crate::menu::PrefValue::Bool(b) => Value::from(*b),
        crate::menu::PrefValue::Text(t) => Value::from(*t),
        crate::menu::PrefValue::Number(n) => Value::from(*n),
    };
    conn.call_method(
        Some("org.nidara.Config"),
        "/org/nidara/Config",
        Some("org.nidara.Config1"),
        "Apply",
        &(key, value),
    )
    .map(|_| ())
    .map_err(|e| format!("Config1 Apply {key}: {e}"))
}

/// How `desktop` places its windows, chosen on the overview: the setting Settings shows, for
/// the desktops that have one, so it is kept. Any other has it for as long as it is there, and so
/// does one whose setting could not be written (the user's own configuration fixes it).
pub fn set_desktop_mode(desktop: i32, mode: nidara_hyalo_ipc::WorkspaceMode) -> Result<(), String> {
    let mode = mode.as_str();
    if (1..=crate::barmodel::WORKSPACES).contains(&desktop) {
        let key = format!("workspaces.workspace{desktop}Mode");
        let kept = zbus::blocking::Connection::session()
            .map_err(|e| e.to_string())
            .and_then(|conn| apply(&conn, &key, &crate::menu::PrefValue::Text(mode)));
        match kept {
            Ok(()) => return Ok(()),
            Err(e) => eprintln!("nidara-shell: the desktop's mode is not kept: {e}"),
        }
    }
    crate::hyalo::run(format!("set-workspace-mode {desktop} {mode}"))
}

/// One committed edit. GSettings delay/apply is per schema, not across schemas.
/// Removal membership precedes geometry; addition membership follows geometry.
/// All interim grids remain valid. Echo or write acknowledgement releases editing.
pub fn write_cc(
    before: &crate::cclayout::Stored,
    after: &crate::cclayout::Stored,
) -> Result<(), String> {
    use glib::variant::ToVariant;
    let cc = settings(CONTROL_CENTER, "positions").ok_or("no control-center schema")?;
    let widgets = settings(WIDGETS, "placement").ok_or("no widgets schema")?;
    let positions = cc
        .value("positions")
        .get::<std::collections::BTreeMap<String, (i32, i32)>>()
        .ok_or("invalid positions")?;
    let sizes = cc
        .value("sizes")
        .get::<std::collections::BTreeMap<String, String>>()
        .ok_or("invalid sizes")?;
    let current = widgets
        .value("placement")
        .get::<std::collections::BTreeMap<String, (bool, bool)>>()
        .ok_or("invalid placement")?;
    let mut current = crate::cclayout::Stored {
        positions,
        sizes,
        placement: current,
    };
    let phases = crate::cclayout::write_phases(before, after, &current)?;
    if phases.iter().any(|s| s.placement != current.placement) && !widgets.is_writable("placement")
        || phases
            .iter()
            .any(|s| s.positions != current.positions || s.sizes != current.sizes)
            && (!cc.is_writable("positions") || !cc.is_writable("sizes"))
    {
        return Err("Control Center layout is read-only".into());
    }
    for state in phases {
        if state.placement != current.placement {
            if !widgets.is_writable("placement") {
                return Err("Control Center layout is read-only".into());
            }
            widgets.delay();
            if let Err(e) = widgets.set_value("placement", &state.placement.to_variant()) {
                widgets.revert();
                return Err(e.to_string());
            }
            widgets.apply();
        }
        if state.positions != current.positions || state.sizes != current.sizes {
            if !cc.is_writable("positions") || !cc.is_writable("sizes") {
                return Err("Control Center layout is read-only".into());
            }
            cc.delay();
            if let Err(e) = cc
                .set_value("positions", &state.positions.to_variant())
                .and_then(|()| cc.set_value("sizes", &state.sizes.to_variant()))
            {
                cc.revert();
                return Err(e.to_string());
            }
            cc.apply();
        }
        current = state;
    }
    gio::Settings::sync();
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn stored(position: &str, icon_size: i32) -> Stored {
        Stored {
            position: position.into(),
            icon_size,
            indicators: true,
            magnification: true,
            max_icon_size: 128,
            auto_hide: false,
            hide_delay: 500,
            reduce_transparency: true,
            reduce_motion: false,
        }
    }
    #[test]
    fn stored_values_are_read_inside_the_schema_bounds() {
        assert_eq!(
            read(&stored("left", 64)),
            Prefs {
                position: Position::Left,
                reduce_transparency: true,
                ..Prefs::default()
            }
        );
        assert_eq!(read(&stored("top", 200)).position, Position::Bottom);
        assert_eq!(read(&stored("right", 200)).icon_size, 96);
        assert_eq!(read(&stored("bottom", 8)).icon_size, 32);
        let mut s = stored("bottom", 64);
        (s.max_icon_size, s.hide_delay) = (300, -5);
        assert_eq!((read(&s).max_icon_size, read(&s).hide_delay_ms), (128, 0));
    }
}
