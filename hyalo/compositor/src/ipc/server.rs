//! The IPC socket's server side, on the compositor's event loop.

use std::{
    cell::RefCell,
    io::{Read, Write},
    os::unix::net::{UnixListener, UnixStream},
    path::PathBuf,
    rc::Rc,
};

use smithay::reexports::calloop::{Interest, Mode, PostAction, generic::Generic};

use super::{Event, Reply, Request, Response};
use nidara_access::{Consent, ConsentWatch, Operation, Peer};
use crate::{config, outputs, state::Hyalo};

#[derive(Default)]
pub struct IpcState {
    path: Option<PathBuf>,
    subscribers: Vec<Subscriber>,
    /// The connections that have not read all of their replies yet.
    replying: Vec<Rc<RefCell<Subscriber>>>,
    /// Retries the subscribers with a backlog while any has one (`flush_subscribers`).
    flush_timer: Option<smithay::reexports::calloop::RegistrationToken>,
    consent: ConsentWatch,
    /// Epoch, serial, session boundaries and watched launches (observe.rs).
    pub observe: super::observe::Observation,
}

/// What a subscriber, or a client that asked something, still has to read, and since when it has
/// been behind. Never written to blocking (a client that does not read would stop the whole
/// compositor): it is either drained a little at a time from the event loop or dropped.
struct Subscriber {
    stream: UnixStream,
    out: Vec<u8>,
    behind_since: Option<std::time::Instant>,
}

/// A subscriber more than this behind, in bytes or in time, is closed — never thinned: what it
/// got stays contiguous, and its end of the stream says it must resubscribe (observe.rs).
const MAX_BACKLOG: usize = 1 << 20;
const MAX_LAG: std::time::Duration = std::time::Duration::from_secs(2);
/// A request longer than this is no request: its connection is closed.
const MAX_REQUEST: usize = 1 << 20;
const FLUSH_EVERY: std::time::Duration = std::time::Duration::from_millis(20);

impl Subscriber {
    /// Adds a line and writes what it can. False: close it.
    fn say<T: serde::Serialize>(&mut self, value: &T) -> bool {
        let Ok(text) = serde_json::to_vec(value) else { return false };
        self.out.extend_from_slice(&text);
        self.out.push(b'\n');
        self.flush(std::time::Instant::now())
    }
    /// Writes what it can without blocking. False: close it.
    fn flush(&mut self, now: std::time::Instant) -> bool {
        let _ = self.stream.set_nonblocking(true);
        while !self.out.is_empty() {
            match self.stream.write(&self.out) {
                Ok(0) => return false,
                Ok(n) => {
                    self.out.drain(..n);
                }
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => break,
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
                Err(_) => return false,
            }
        }
        if self.out.is_empty() {
            self.behind_since = None;
            return true;
        }
        let since = *self.behind_since.get_or_insert(now);
        self.out.len() <= MAX_BACKLOG && now.duration_since(since) < MAX_LAG
    }
}

impl Drop for IpcState {
    fn drop(&mut self) {
        if let Some(p) = &self.path {
            let _ = std::fs::remove_file(p);
        }
    }
}

pub fn start(state: &mut Hyalo) {
    state.ipc.consent = ConsentWatch::start();
    let path = super::socket_path(&state.socket_name.to_string_lossy());
    let _ = std::fs::remove_file(&path);
    let listener = match UnixListener::bind(&path) {
        Ok(l) => l,
        Err(err) => {
            tracing::error!(?path, ?err, "IPC socket not available");
            return;
        }
    };
    let _ = listener.set_nonblocking(true);
    // Safety: still single-threaded at startup.
    unsafe { std::env::set_var("HYALO_SOCKET", &path) };
    state.ipc.path = Some(path);
    let source = Generic::new(listener, Interest::READ, Mode::Level);
    let inserted = state.loop_handle.insert_source(source, |_, listener, state| {
        while let Ok((stream, _)) = listener.accept() {
            accept(state, stream);
        }
        Ok(PostAction::Continue)
    });
    if let Err(err) = inserted {
        tracing::error!(?err, "IPC socket not listened to");
    }
}

fn accept(state: &mut Hyalo, stream: UnixStream) {
    let peer = Peer::from_socket(&stream).map_err(|e| format!("AccessDenied: {e}"));
    let _ = stream.set_nonblocking(true);
    let mut buffer = Vec::new();
    let mut warned = false;
    let Ok(clone) = stream.try_clone() else { return };
    let replies = Rc::new(RefCell::new(Subscriber { stream: clone, out: Vec::new(), behind_since: None }));
    let source = Generic::new(stream, Interest::READ, Mode::Level);
    let _ = state.loop_handle.insert_source(source, move |_, stream, state| {
        let mut chunk = [0u8; 4096];
        // Safety: the stream is only ever read and written here, never closed under us.
        let s = unsafe { stream.get_mut() };
        loop {
            match s.read(&mut chunk) {
                Ok(0) => return Ok(PostAction::Remove),
                Ok(n) => buffer.extend_from_slice(&chunk[..n]),
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => break,
                Err(_) => return Ok(PostAction::Remove),
            }
            if buffer.len() > MAX_REQUEST && !buffer.contains(&b'\n') {
                return Ok(PostAction::Remove);
            }
        }
        while let Some(end) = buffer.iter().position(|b| *b == b'\n') {
            let line: Vec<u8> = buffer.drain(..=end).collect();
            let line = String::from_utf8_lossy(&line);
            let line = line.trim();
            if line.is_empty() {
                continue;
            }
            let reply = match serde_json::from_str::<Request>(line) {
                Ok(Request::EventStream { snapshot }) => {
                    match s.try_clone() {
                        Ok(clone) => {
                            // After whatever it still had to read of earlier replies.
                            if !replies.borrow_mut().say(&Reply::Ok(Response::Handled)) {
                                return Ok(PostAction::Remove);
                            }
                            // Queued before it joins the subscribers, in this same dispatch:
                            // nothing can be broadcast in between (observe.rs, the barrier),
                            // and nothing is written to it blocking, however large.
                            let mut out = std::mem::take(&mut replies.borrow_mut().out);
                            if snapshot {
                                let event = state.snapshot_event();
                                let serial = state.ipc.observe.serial();
                                if let Ok(text) = serde_json::to_vec(&state.stamped(&event, serial)) {
                                    out.extend_from_slice(&text);
                                    out.push(b'\n');
                                }
                            }
                            let mut sub = Subscriber { stream: clone, out, behind_since: None };
                            if sub.flush(std::time::Instant::now()) {
                                let behind = !sub.out.is_empty();
                                state.ipc.subscribers.push(sub);
                                if behind {
                                    arm_flush(state);
                                }
                            }
                        }
                        Err(_) => return Ok(PostAction::Remove),
                    }
                    // The connection is a stream from now on; nothing more is read from it.
                    return Ok(PostAction::Remove);
                }
                Ok(req) => match authorize_request(state, &req, peer.as_ref().map_err(String::as_str), state.ipc.consent.get()) {
                    Ok(()) => handle(state, req),
                    Err(message) => {
                        if !warned {
                            tracing::warn!(%message, "IPC denied: development clients need an exact root-owned grant in /etc/nidara/access.d; register this checkout with install.sh --dev");
                            warned = true;
                        }
                        Reply::AccessDenied { error: message, code: "AccessDenied".into() }
                    },
                },
                Err(err) => Reply::Error(format!("cannot read the request: {err}")),
            };
            if !replies.borrow_mut().say(&reply) {
                return Ok(PostAction::Remove);
            }
            if !replies.borrow().out.is_empty() {
                if !state.ipc.replying.iter().any(|r| Rc::ptr_eq(r, &replies)) {
                    state.ipc.replying.push(replies.clone());
                }
                arm_flush(state);
            }
        }
        Ok(PostAction::Continue)
    });
}

/// Exhaustive classification: adding a Request requires an explicit policy decision.
fn operation(req: &Request) -> Operation {
    match req {
        Request::Version
        | Request::PowerInfo
        | Request::Outputs
        | Request::Windows
        | Request::Workspaces
        | Request::Layers
        | Request::CursorPosition
        | Request::Stats
        | Request::Frames { .. }
        | Request::Lock
        | Request::Idle
        | Request::Xwayland
        | Request::Config
        | Request::KeyboardLayout { set: None }
        | Request::EventStream { .. } => Operation::Read,
        // The token is the authority: a secret Hyalo made, good once, for 10 s (observe.rs).
        Request::ObserveLaunch { .. } => Operation::Read,
        Request::Screenshot { .. } => Operation::Capture,
        Request::SetOutput { .. } => Operation::Outputs,
        Request::OutputPower { .. } | Request::PowerWake | Request::PowerLock => Operation::Power,
        Request::NightLight { .. } => Operation::NightLight,
        // A setting of the session's, as the cursor is: the daemon that owns it, and Settings.
        Request::Settings { .. } | Request::Wallpaper { .. } => Operation::Configure,
        // Settings and the session may; so may the lock client (authorize_request).
        Request::KeyboardLayout { set: Some(_) } => Operation::Configure,
        Request::ReloadConfig => Operation::Reload,
        Request::MinimizeTargets { .. } | Request::OverviewStrip { .. } => Operation::MinimizeTargets,
        Request::DebugOverlay { .. } => Operation::WindowControl,
        Request::Quit => Operation::EndSession,
        Request::Do { command } => {
            use crate::wm::actions::Action;
            match command.parse::<Action>() {
                Ok(Action::CloseWindow(_)) => Operation::CloseWindow,
                Ok(Action::Quit) => Operation::EndSession,
                Ok(Action::Spawn(_)) => Operation::Spawn,
                Ok(Action::SetCursor { .. }) => Operation::Configure,
                Ok(Action::ReloadConfig) => Operation::Reload,
                Ok(Action::DisplaySelector) => Operation::OpenSurface,
                // Showing the desktop zoomed out changes nothing: as opening the display selector.
                Ok(Action::Overview(_)) => Operation::OpenSurface,
                // Includes spawn, quit and all future action variants: never a free bypass.
                _ => Operation::WindowControl,
            }
        }
    }
}
fn authorize(req: &Request, peer: Result<&Peer, &str>, consent: Consent) -> Result<(), String> {
    let op = operation(req);
    if matches!(op, Operation::Read | Operation::OpenSurface | Operation::Reload) {
        return Ok(());
    }
    peer.map_err(str::to_owned)?.authorize(op, consent)
}

/// Legacy Settings' existing focus-window call is limited to a window whose
/// authenticated native Wayland connection belongs to this exact IPC peer.
fn authorize_request(state: &Hyalo, req: &Request, peer: Result<&Peer, &str>, consent: Consent) -> Result<(), String> {
    let denied = match authorize(req, peer, consent) { Ok(()) => return Ok(()), Err(e) => e };
    // The client holding the session lock types into its own field and nothing else can
    // reach the keyboard while it does: which layout its field types is its to choose.
    if let (Request::KeyboardLayout { set: Some(_) }, Ok(peer)) = (req, peer)
        && state.lock.holder_pid(&state.display_handle).and_then(|p| u32::try_from(p).ok()) == Some(peer.pid())
    {
        return Ok(());
    }
    if let (Request::Do { command }, Ok(peer)) = (req, peer)
        && let Ok(crate::wm::actions::Action::FocusWindow(id)) = command.parse()
        && let Some(m) = state.wm.get(id)
        && m.mapped && m.window.x11_surface().is_none()
    {
        let pid = crate::wm::window_pid(&m.window, &state.display_handle);
        return peer.authorize_own_window(pid);
    }
    Err(denied)
}

fn handle(state: &mut Hyalo, req: Request) -> Reply {
    match req {
        Request::Version => Reply::Ok(Response::Version { version: env!("CARGO_PKG_VERSION").into() }),
        Request::Outputs => Reply::Ok(Response::Outputs { outputs: outputs::info(state) }),
        Request::SetOutput { ref name, .. } => {
            let name = name.clone();
            let base = state.config.outputs.get(&name).cloned().unwrap_or_default();
            let cfg = super::merged_output_config(&base, &req);
            // Runtime only: the shell persists what the user chose in its own settings.
            match crate::display::legacy_apply(state, &name, &cfg) {
                Ok(()) => { outputs_changed(state); Reply::Ok(Response::Handled) }
                Err(e) => Reply::Error(e),
            }
        }
        Request::OutputPower { name, on } => match outputs::set_power(state, name.as_deref(), on) {
            Ok(()) => {
                outputs_changed(state);
                Reply::Ok(Response::Handled)
            }
            Err(e) => Reply::Error(e),
        },
        Request::Screenshot { path, output } => {
            match crate::backend::screenshot(state, output.as_deref(), std::path::Path::new(&path)) {
                Ok(()) => Reply::Ok(Response::Handled),
                Err(e) => Reply::Error(e),
            }
        }
        Request::Windows => Reply::Ok(Response::Windows { windows: state.window_infos() }),
        Request::Workspaces => Reply::Ok(Response::Workspaces { workspaces: state.workspace_infos() }),
        Request::Layers => Reply::Ok(Response::Layers { layers: state.layer_infos() }),
        // Free-form in the contract: the renderer's counters, as they come.
        Request::Stats => Reply::Ok(Response::Stats { stats: serde_json::to_value(crate::render::stats::snapshot()).unwrap_or_default() }),
        Request::Frames { id } => match state.wm.get(id) {
            Some(m) => Reply::Ok(Response::Frames { id, times_ms: m.frames.iter().copied().collect() }),
            None => Reply::Error(format!("no window {id}")),
        },
        Request::DebugOverlay { on } => {
            crate::render::stats::set_overlay(on);
            state.queue_redraw(None);
            Reply::Ok(Response::Handled)
        }
        Request::Wallpaper { path, transition, fit, color, monitors } => {
            let relative = |p: &str| !p.is_empty() && !std::path::Path::new(p).is_absolute();
            if relative(&path) || monitors.iter().flatten().filter_map(|(_, m)| m.path.as_deref()).any(relative) {
                return Reply::Error("wallpaper: the path must be absolute".into());
            }
            let json = serde_json::json!({"path": path, "fit": fit, "color": color, "monitors": monitors});
            let wallpaper = crate::render::wallpaper::Wallpaper::from_json(&json, monitors.is_some());
            let transition = crate::render::wallpaper::Transition::named(transition.as_deref().unwrap_or("none"));
            let fade = std::time::Duration::from_millis(state.config.animations.fade as u64);
            crate::render::wallpaper::set(wallpaper, transition, fade);
            state.queue_redraw(None);
            Reply::Ok(Response::Handled)
        }
        Request::NightLight { temperature } => match state.set_night_light(temperature) {
            Ok(()) => Reply::Ok(Response::Handled),
            Err(e) => Reply::Error(e),
        },
        Request::Xwayland => Reply::Ok(Response::Xwayland {
            display: state.x11.display.map(|d| format!(":{d}")),
            ready: state.x11.wm.is_some(),
            scale: state.x11.scale,
            overrides: state.wm.x11_overrides.len(),
        }),
        Request::PowerInfo => Reply::Ok(Response::PowerInfo { power: state.power_info() }),
        Request::PowerLock => {
            if !state.idle.nested { state.lock_session(); }
            Reply::Ok(Response::Handled)
        },
        Request::PowerWake => {
            state.note_activity();
            let _ = crate::outputs::set_power(state, None, true);
            Reply::Ok(Response::Handled)
        },
        Request::Idle => {
            let (idle_secs, inhibited) = state.idle_info();
            Reply::Ok(Response::Idle { idle_secs, inhibited, config: state.config.idle.info() })
        }
        Request::Lock => Reply::Ok(Response::Lock {
            locked: state.lock.is_locked(),
            guard: state.lock.is_guarded(),
            surfaces: state.space.outputs().filter(|o| state.lock.surface_for(o).is_some()).map(|o| o.name()).collect(),
        }),
        Request::CursorPosition => {
            let p = state.seat.get_pointer().unwrap().current_location();
            Reply::Ok(Response::CursorPosition { x: p.x, y: p.y })
        }
        Request::MinimizeTargets { output, namespace, targets, pictured } => {
            let mut rects = std::collections::HashMap::new();
            for (id, [x, y, w, h]) in targets {
                let Ok(id) = id.parse::<crate::wm::WindowId>() else {
                    return Reply::Error(format!("{id:?} is not a window id"));
                };
                rects.insert(id, smithay::utils::Rectangle::new((x, y).into(), (w, h).into()));
            }
            state.set_minimize_targets(output, namespace, rects);
            state.minimized_pictured(&pictured.iter().filter_map(|id| id.parse().ok()).collect::<Vec<_>>());
            Reply::Ok(Response::Handled)
        }
        Request::OverviewStrip { output, namespace, panel, under, corner, slots } => {
            let rect = |[x, y, w, h]: [f64; 4]| smithay::utils::Rectangle::new((x, y).into(), (w, h).into());
            let mut places = Vec::new();
            for (desktop, [from, to]) in slots {
                let Ok(desktop) = desktop.parse::<i32>() else {
                    return Reply::Error(format!("{desktop:?} is not a desktop"));
                };
                places.push((desktop, rect(from), rect(to)));
            }
            state.set_overview_strip(output, crate::wm::overview::Strip { namespace, panel: rect(panel), under, corner, slots: places });
            Reply::Ok(Response::Handled)
        }
        Request::Do { command } => match command.parse::<crate::wm::actions::Action>() {
            Ok(action) => match state.run_action(action) {
                Ok(()) => Reply::Ok(Response::Handled),
                Err(e) => Reply::Error(e),
            },
            Err(e) => Reply::Error(e),
        },
        Request::ReloadConfig => match config::reload(state) {
            Ok(()) => Reply::Ok(Response::Handled),
            Err(e) => Reply::Error(e),
        },
        Request::Config => {
            // What is in force: an unset layout is the system's (localectl), as applied.
            let mut config = state.config.clone();
            config.input.keyboard = config.input.keyboard.with_system_defaults();
            // Free-form in the contract: the configuration file's own shape.
            Reply::Ok(Response::Config { config: serde_json::to_value(&config).unwrap_or_default() })
        }
        Request::Settings { patch } => match config::apply_settings(state, patch) {
            Ok(changed) => Reply::Ok(Response::Settings { changed }),
            Err(e) => Reply::Error(e),
        },
        Request::KeyboardLayout { set } => keyboard_layout(state, set),
        Request::Quit => {
            state.loop_signal.stop();
            Reply::Ok(Response::Handled)
        }
        Request::ObserveLaunch { token } => state.observe_launch(&token),
        Request::EventStream { .. } => unreachable!("handled by the connection"),
    }
}

fn keyboard_layout(state: &mut Hyalo, set: Option<u32>) -> Reply {
    use smithay::input::keyboard::Layout;
    let Some(keyboard) = state.seat.get_keyboard() else { return Reply::Error("there is no keyboard".into()) };
    keyboard.with_xkb_state(state, |mut ctx| {
        let (count, mut active) = {
            let xkb = ctx.xkb().lock().unwrap();
            (xkb.layouts().count() as u32, xkb.active_layout().0)
        };
        if let Some(n) = set {
            if n >= count {
                return Reply::Error(format!("the keyboard has {count} layouts, not {}", n + 1));
            }
            ctx.set_layout(Layout(n));
            active = n;
        }
        let xkb = ctx.xkb().lock().unwrap();
        let layouts = xkb.layouts().map(|l| xkb.layout_name(l).to_owned()).collect();
        Reply::Ok(Response::KeyboardLayout { layouts, active })
    })
}

/// Sends an event to every subscriber. Never blocks: a subscriber that does not keep up
/// (its socket buffer full) is dropped rather than allowed to stall the compositor.
/// Every event carries the epoch, the next serial and the time (observe.rs).
pub fn broadcast(state: &mut Hyalo, event: &Event) {
    if state.ipc.subscribers.is_empty() {
        return;
    }
    let serial = state.ipc.observe.next_serial();
    let Ok(mut text) = serde_json::to_vec(&state.stamped(event, serial)) else { return };
    text.push(b'\n');
    let now = std::time::Instant::now();
    state.ipc.subscribers.retain_mut(|s| {
        s.out.extend_from_slice(&text);
        s.flush(now)
    });
    if state.ipc.subscribers.iter().any(|s| !s.out.is_empty()) {
        arm_flush(state);
    }
}

/// Keeps draining the subscribers that are behind, from the event loop, until none is.
fn arm_flush(state: &mut Hyalo) {
    use smithay::reexports::calloop::timer::{TimeoutAction, Timer};
    if state.ipc.flush_timer.is_some() {
        return;
    }
    let token = state.loop_handle.insert_source(Timer::from_duration(FLUSH_EVERY), |_, _, state| {
        let now = std::time::Instant::now();
        state.ipc.subscribers.retain_mut(|s| s.flush(now));
        state.ipc.replying.retain(|r| {
            let mut r = r.borrow_mut();
            let kept = r.flush(now);
            if !kept {
                // Its source sees the end of the stream and goes.
                let _ = r.stream.shutdown(std::net::Shutdown::Both);
            }
            kept && !r.out.is_empty()
        });
        if !state.ipc.replying.is_empty() || state.ipc.subscribers.iter().any(|s| !s.out.is_empty()) {
            TimeoutAction::ToDuration(FLUSH_EVERY)
        } else {
            state.ipc.flush_timer = None;
            TimeoutAction::Drop
        }
    });
    state.ipc.flush_timer = token.ok();
}

pub fn outputs_changed(state: &mut Hyalo) {
    if crate::display::applying(state) { return; }
    crate::display::changed(state);
    if state.ipc.subscribers.is_empty() {
        return;
    }
    let event = Event::OutputsChanged { outputs: outputs::info(state) };
    broadcast(state, &event);
}

impl Hyalo {
    pub fn window_infos(&self) -> Vec<super::WindowInfo> {
        use smithay::wayland::seat::WaylandFocus;
        let dh = &self.display_handle;
        self.wm
            .windows
            .iter()
            .filter(|m| m.mapped)
            .map(|m| {
                let pid = crate::wm::window_pid(&m.window, dh);
                let parent = self.wm.parent_of(&m.window).and_then(|p| self.wm.by_surface(&p)).map(|p| p.id);
                super::WindowInfo {
                    id: m.id,
                    app_id: crate::wm::app_id(&m.window),
                    title: crate::wm::title(&m.window),
                    initial_app_id: m.initial_app_id.clone(),
                    initial_title: m.initial_title.clone(),
                    pid,
                    steam_app: m.steam_app,
                    xwayland: m.window.x11_surface().is_some(),
                    parent,
                    workspace: m.workspace,
                    output: self.wm.workspaces.get(&m.workspace).map(|w| w.output.clone()).unwrap_or_default(),
                    floating: m.floating,
                    fullscreen: m.fullscreen,
                    pinned: m.pinned,
                    pseudo: m.pseudo,
                    focused: self.wm.focused == Some(m.id),
                    visible: self.wm.is_visible(m.workspace) && !self.wm.is_hidden(m),
                    minimized: self.wm.is_hidden(m),
                    minimized_order: m.minimized.unwrap_or(0),
                    minimize_target: self.minimize_target(m.id).map(|r| [r.loc.x, r.loc.y, r.size.w, r.size.h]),
                    drawn: self.wm.drawn(m, std::time::Instant::now()).map(|p| {
                        let frame = m.frame().to_f64();
                        [p.origin.x, p.origin.y, frame.size.w * p.scale, frame.size.h * p.scale]
                    }),
                    focus_order: m.focus_serial,
                    demands_attention: m.demands_attention(),
                    x: m.rect.loc.x,
                    y: m.rect.loc.y,
                    width: m.rect.size.w,
                    height: m.rect.size.h,
                    look: crate::render::window::look(
                        &m.window,
                        m.fullscreen == crate::wm::Fullscreen::Fullscreen,
                        m.rounded,
                        m.backdrop,
                        m.follow_level,
                        &self.config.windows,
                    ),
                    glass: m.window.wl_surface().and_then(|s| crate::protocols::material::current(&s)).map(|m| super::WindowGlassInfo {
                        shapes: m.state.shapes.len(),
                        compositor_paints: m.state.glass.is_some(),
                    }),
                    background: m.window.wl_surface().and_then(|s| {
                        let (color, asked) = crate::protocols::material::window_background(&s)?;
                        let cfg = &self.config.windows;
                        let level = asked.unwrap_or(cfg.background.level);
                        let opacity = cfg.background.look(level).map_or(1.0, |l| l.opacity.clamp(0.0, 1.0));
                        Some(super::WindowBackgroundInfo { color, level, own_level: asked.is_some(), opacity })
                    }),
                    layers: m.window.wl_surface().map(|s| crate::protocols::layers::infos(&s, std::time::Instant::now())).unwrap_or_default(),
                    title_bar: m.bar(),
                    controls: crate::protocols::window_controls::managed_rect(m, &self.config.windows.controls).map(|(r, _)| {
                        let origin = m.rect.loc.to_f64() - m.window.geometry().loc.to_f64();
                        [origin.x + r.loc.x, origin.y + r.loc.y, r.size.w, r.size.h]
                    }),
                    controls_answers: crate::wm::surface_of(&m.window)
                        .and_then(|s| crate::render::controls::answers_info(&s, std::time::Instant::now())),
                }
            })
            .collect()
    }

    pub fn layer_infos(&self) -> Vec<super::LayerInfo> {
        use smithay::wayland::shell::wlr_layer::Layer;
        let mut out = Vec::new();
        for output in self.space.outputs() {
            let Some(og) = self.space.output_geometry(output) else { continue };
            let map = smithay::desktop::layer_map_for_output(output);
            for (level, name) in [(Layer::Background, "background"), (Layer::Bottom, "bottom"), (Layer::Top, "top"), (Layer::Overlay, "overlay")] {
                // `layers_on` is bottom first: the order they are drawn in.
                for l in map.layers_on(level) {
                    let g = crate::shell::layer::layer_geometry(&map, l).unwrap_or_default();
                    out.push(super::LayerInfo {
                        output: output.name(),
                        layer: name.into(),
                        namespace: l.namespace().to_string(),
                        x: og.loc.x + g.loc.x,
                        y: og.loc.y + g.loc.y,
                        width: g.size.w,
                        height: g.size.h,
                        glass: crate::protocols::material::current(l.wl_surface()).map(|m| super::GlassInfo {
                            shapes: m.state.shapes.len(),
                            compositor_paints: m.state.glass.is_some(),
                            fusion: {
                                let mut groups: std::collections::BTreeMap<u32, usize> = Default::default();
                                for f in m.state.shapes.iter().filter_map(|s| s.fusion) {
                                    *groups.entry(f.group).or_default() += 1;
                                }
                                groups.into_values().collect()
                            },
                            refraction: if m.state.glass.is_some() {
                                m.state.shapes.iter().map(|s| (m.state.refraction_of(s) * 10.0).round() / 10.0).collect()
                            } else {
                                Vec::new()
                            },
                            shadows: if m.state.glass.is_some() {
                                m.state
                                    .shapes
                                    .iter()
                                    .filter_map(|s| s.shadow.map(|l| l.at(s.w.min(s.h))))
                                    .map(|(o, sg)| [(o * 1000.0).round() / 1000.0, (sg * 10.0).round() / 10.0])
                                    .collect()
                            } else {
                                Vec::new()
                            },
                            scrims: m
                                .state
                                .veil_units()
                                .into_iter()
                                .map(|u| super::ScrimInfo {
                                    kind: "veil".into(),
                                    shapes: u.members.len(),
                                    strength: (u.veil.strength * 1000.0).round() / 1000.0,
                                })
                                .collect(),
                            toned: m.state.shapes.iter().filter(|s| s.tone.is_some()).count(),
                            blurs: m.state.shapes.iter().map(|s| {
                                if m.state.glass.is_some() {
                                    // The glass's own: its three blurs' weights by the shape's size.
                                    let w = crate::render::glass_gl::BlurMix::weights(s.w.min(s.h));
                                    return format!("mix {:.2}/{:.2}/{:.2}", w[0], w[1], w[2]);
                                }
                                let b = m.state.blur_of(s);
                                format!("{}:{}", b.size, b.passes)
                            }).collect(),
                        }),
                        drawn: crate::protocols::material::drawn(l.wl_surface())
                            .and_then(|d| d.rects)
                            .map(|rects| rects.iter().map(|r| [r.loc.x, r.loc.y, r.size.w, r.size.h]).collect()),
                    });
                }
            }
        }
        out
    }

    pub fn workspace_infos(&self) -> Vec<super::WorkspaceInfo> {
        let focused_output = self.focused_output().map(|o| o.name());
        self.wm
            .workspaces
            .values()
            .map(|w| super::WorkspaceInfo {
                id: w.id,
                name: w.name.clone(),
                output: w.output.clone(),
                special: w.is_special(),
                mode: self.workspace_mode(w.id),
                // Minimized windows count: they are still on it.
                windows: self.wm.windows.iter().filter(|m| m.workspace == w.id && m.mapped).count(),
                active: self.wm.is_visible(w.id),
                focused: focused_output.as_deref() == Some(&w.output) && self.wm.active.get(&w.output) == Some(&w.id),
                last_window: self.wm.last_focused_on(w.id),
            })
            .collect()
    }

    /// What changed in the window manager since the last round, to the event stream: once per
    /// round of the event loop, however many changes it made.
    pub fn broadcast_wm_changes(&mut self) {
        let overview = self.overview_told();
        if overview != self.wm.overview_announced {
            broadcast(self, &Event::Overview { overview: overview.clone() });
            self.wm.overview_announced = overview;
        }
        let focus = self.wm.focused;
        let focus_changed = self.wm.announced_focus != Some(focus);
        if !(self.wm.dirty_windows || self.wm.dirty_workspaces || focus_changed) {
            return;
        }
        if self.ipc.has_subscribers() {
            if self.wm.dirty_windows {
                let event = Event::WindowsChanged { windows: self.window_infos() };
                broadcast(self, &event);
            }
            if self.wm.dirty_workspaces || focus_changed {
                let event = Event::WorkspacesChanged { workspaces: self.workspace_infos() };
                broadcast(self, &event);
            }
            if focus_changed {
                broadcast(self, &Event::FocusChanged { id: focus });
            }
        }
        self.wm.dirty_windows = false;
        self.wm.dirty_workspaces = false;
        self.wm.announced_focus = Some(focus);
    }
}

impl IpcState {
    pub fn has_subscribers(&self) -> bool {
        !self.subscribers.is_empty()
    }
}

impl Hyalo {
    /// `lock_changed` to every subscriber.
    pub fn ipc_broadcast_lock(&mut self, locked: bool) {
        crate::display::changed(self);
        broadcast(self, &Event::LockChanged { locked });
    }
}

#[cfg(test)]
mod policy_tests {
    use super::*;
    #[test]
    fn untrusted_requests_are_checked_before_effects_and_denials_are_structured() {
        let req = Request::Do { command: "spawn touch /should-never-exist".into() };
        assert_eq!(operation(&req), Operation::Spawn);
        assert!(authorize(&req, Err("identity unavailable"), Consent::default()).is_err());
        assert!(authorize(&Request::Windows, Err("identity unavailable"), Consent::default()).is_ok());
        assert_eq!(operation(&Request::Do { command: "close-window".into() }), Operation::CloseWindow);
        assert_eq!(operation(&Request::Do { command: "reload-config".into() }), Operation::Reload);
        assert_eq!(operation(&Request::Do { command: "display-selector".into() }), Operation::OpenSurface);
        let (socket, _other) = UnixStream::pair().unwrap();
        let peer = Peer::from_socket(&socket).unwrap();
        let req = Request::Do { command: "pseudo".into() };
        assert!(authorize(&req, Ok(&peer), Consent::default()).is_err());
        assert!(authorize(&req, Ok(&peer), Consent { control: true, ..Consent::default() }).is_ok());
        assert!(authorize(&req, Ok(&peer), Consent::default()).is_err(), "revocation is read per request");
        let json = serde_json::to_value(Reply::AccessDenied { error: "enable computer control".into(), code: "AccessDenied".into() }).unwrap();
        assert_eq!(json["code"], "AccessDenied");
        assert_eq!(json["error"], "enable computer control");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A client that never reads is dropped, and nothing waits for it.
    #[test]
    fn a_client_that_does_not_read_never_blocks_the_replies() {
        let (ours, theirs) = UnixStream::pair().unwrap();
        let mut s = Subscriber { stream: ours, out: Vec::new(), behind_since: None };
        let line = "x".repeat(64 * 1024);
        let start = std::time::Instant::now();
        let kept = (0..200).take_while(|_| s.say(&line)).count();
        assert!(kept > 0 && kept < 200, "{kept}");
        assert!(start.elapsed() < MAX_LAG);
        drop(theirs);
    }

    #[test]
    fn a_client_that_reads_gets_every_reply_whole_and_in_order() {
        let (ours, theirs) = UnixStream::pair().unwrap();
        let mut s = Subscriber { stream: ours, out: Vec::new(), behind_since: None };
        let reader = std::thread::spawn(move || {
            use std::io::BufRead;
            std::io::BufReader::new(theirs).lines().map(|l| l.unwrap().len()).collect::<Vec<_>>()
        });
        for n in 1..=5 {
            assert!(s.say(&"x".repeat(n * 60_000)));
        }
        while !s.out.is_empty() {
            assert!(s.flush(std::time::Instant::now()));
        }
        drop(s);
        assert_eq!(reader.join().unwrap(), (1..=5).map(|n| n * 60_000 + 2).collect::<Vec<_>>());
    }
}
