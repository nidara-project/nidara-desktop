//! Hyalo — the Nidara desktop's Wayland compositor, on Smithay (#680).
//!
//!     nidara-hyalo                 a session: DRM/KMS on the current seat (from a VT / nidara-login)
//!     nidara-hyalo --winit         a window inside the current compositor (development)
//!     nidara-hyalo --session       the session entry's way: also runs the config's autostart
//!     nidara-hyalo -c CMD          also run CMD once the socket is up
//!     nidara-hyalo --login -c CMD  the login screen (#1195): CMD is the login client, shown
//!                                  as a lock, and Hyalo exits once it unlocks
//!     nidara-hyalo msg …           talk to the running compositor (see `msg --help`)

mod a11y;
mod activation;
mod backend;
mod binds;
mod capture;
mod config;
mod control;
mod crash;
mod cursor;
mod focus;
mod handlers;
mod input;
mod idle;
mod ipc;
mod lock;
mod logind;
mod night_light;
mod outputs;
mod mirror;
mod display;
mod protocols;
mod render;
mod sandbox;
mod screenshot;
mod shell;
mod shortcuts;
mod state;
mod wm;
mod xwayland;

use smithay::reexports::{calloop::EventLoop, wayland_server::Display};

pub use state::Hyalo;

/// Login mode (#1195, `--login`): Hyalo runs the login screen for `nidara-login`, as the login
/// user, before anyone has logged in. Set once in `main`, before anything reads it.
///
/// - Only the system configuration is read: there is no user yet, and the login user's home
///   is not anybody's choice.
/// - The wallpaper is the system's (#1195 L5): a user's look arrives with their session.
/// - The login client (`-c`) is held as a LOCK client: nothing else can be drawn or reached,
///   only the `locked` bindings run, and a client that dies is started again, all by lock.rs
///   as for the lock screen.
/// - No autostart, no Xwayland, no logind sleep lock: there is no session to keep.
/// - When the client unlocks, the login is done: Hyalo exits, so the user's Hyalo can take the
///   screens.
static LOGIN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn login_mode() -> bool {
    LOGIN.load(std::sync::atomic::Ordering::Relaxed)
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().map(String::as_str) == Some("--mirror-probe") {
        if !control::enabled() || std::env::var_os("MIRROR_EVIDENCE").is_none() {
            eprintln!("--mirror-probe requires scripts/dev/check-mirror-headless.sh");
            std::process::exit(2);
        }
        init_logging();
        mirror::probe::run();
        return;
    }
    if args.first().map(String::as_str) == Some("msg") {
        std::process::exit(ipc::client::main(&args[1..]));
    }
    if args.iter().any(|a| a == "--help" || a == "-h") {
        println!("{}", USAGE.trim());
        return;
    }
    if args.iter().any(|a| a == "--version" || a == "-V") {
        println!("nidara-hyalo {}", env!("CARGO_PKG_VERSION"));
        return;
    }

    init_logging();
    crash::install_panic_hook();

    let winit = match args.iter().find(|a| *a == "--winit" || *a == "--tty").map(String::as_str) {
        Some("--winit") => true,
        Some(_) => false,
        // Inside another compositor or X: a window. On a bare VT: the session.
        None => std::env::var_os("WAYLAND_DISPLAY").is_some() || std::env::var_os("DISPLAY").is_some(),
    };
    let command = args
        .iter()
        .position(|a| a == "-c" || a == "--command")
        .and_then(|i| args.get(i + 1).cloned());
    let session = args.iter().any(|a| a == "--session");
    let login = args.iter().any(|a| a == "--login");
    if login {
        if session {
            eprintln!("--login and --session are two different things: pick one");
            std::process::exit(2);
        }
        if command.is_none() {
            eprintln!("--login needs the login client: --login -c COMMAND");
            std::process::exit(2);
        }
        LOGIN.store(true, std::sync::atomic::Ordering::Relaxed);
    }

    if login {
        lock::set_login_client(command.clone().unwrap_or_default());
    }
    if let Err(err) = run(winit, session, command) {
        tracing::error!("{err}");
        crash::write_report(&format!("startup failed: {err}"));
        std::process::exit(1);
    }
}

const USAGE: &str = r#"
nidara-hyalo — the Nidara desktop's compositor

  nidara-hyalo [--tty | --winit] [--session] [-c COMMAND]
  nidara-hyalo [--tty | --winit] --login -c CLIENT
  nidara-hyalo msg <request> [args]     (nidara-hyalo msg --help)

  --tty      run on the hardware: DRM/KMS, libinput, libseat (what the session does)
  --winit    run in a window of the current compositor (development)
  --session  a real session: run the config's autostart (uwsm finalize, the shell…)
  -c CMD     run CMD once Hyalo is up
  --login    the login screen: CLIENT is held as a lock client, and Hyalo exits once it
             unlocks (nidara-login starts it this way)

Configuration: /usr/share/nidara/hyalo/hyalo.toml, then ~/.config/nidara/hyalo.toml on top
(--login: the first only).
"#;

fn run(winit: bool, session: bool, command: Option<String>) -> Result<(), Box<dyn std::error::Error>> {
    let mut event_loop: EventLoop<Hyalo> = EventLoop::try_new()?;
    let display: Display<Hyalo> = Display::new()?;
    let loop_handle = event_loop.handle();

    let config = match config::load() {
        Ok(c) => c,
        Err(err) => {
            // A broken file must not cost the session: run on the defaults, say so loudly.
            tracing::error!("configuration not loaded, using the defaults: {err}");
            config::Config::default()
        }
    };

    if winit {
        let (backend, source) = backend::winit::WinitBackend::new()?;
        let mut state = Hyalo::new(
            display,
            loop_handle.clone(),
            event_loop.get_signal(),
            backend::Backend::Winit(backend),
            config,
        );
        backend::winit::init(&mut state, &loop_handle, source)?;
        control::init(&mut event_loop);
        state.idle.nested = true;
        start(&mut state, session, command);
        event_loop.run(None, &mut state, |state| state.after_dispatch())?;
    } else {
        let backend = backend::tty::TtyBackend::new()?;
        let mut state = Hyalo::new(
            display,
            loop_handle.clone(),
            event_loop.get_signal(),
            backend::Backend::Tty(backend),
            config,
        );
        backend::tty::init(&mut state)?;
        control::init(&mut event_loop);
        start(&mut state, session, command);
        event_loop.run(None, &mut state, |state| state.after_dispatch())?;
    }
    tracing::info!("Hyalo stopped");
    Ok(())
}

/// Once the backend is up: the environment children inherit, IPC, the config watcher, and
/// the commands that start the desktop.
fn start(state: &mut Hyalo, session: bool, command: Option<String>) {
    // Safety: still single-threaded here; nothing else reads the environment concurrently.
    unsafe {
        std::env::set_var("WAYLAND_DISPLAY", &state.socket_name);
        std::env::set_var("XDG_SESSION_TYPE", "wayland");
        std::env::remove_var("DISPLAY");
    }
    // Before the autostart: `uwsm finalize` exports DISPLAY to the session's services. The
    // login screen runs no X client.
    if !login_mode() {
        xwayland::start(state);
    }
    tracing::info!(socket = ?state.socket_name, "listening");
    // The wallpaper (render/wallpaper.rs): the saved one from the first frame, and a frame
    // asked for whenever a later one has been decoded.
    match smithay::reexports::calloop::ping::make_ping() {
        Ok((ping, source)) => {
            if state.loop_handle.insert_source(source, |_, _, state| state.queue_redraw(None)).is_err() {
                tracing::warn!("no wake for the wallpaper: a new one shows with the next frame");
            }
            render::wallpaper::init(ping);
        }
        Err(err) => tracing::warn!(%err, "wallpaper not started"),
    }
    ipc::server::start(state);
    config::watch(state);
    // A real session listens to logind and serves org.freedesktop.ScreenSaver, and may suspend
    // when idle; a development Hyalo does none of that (logind.rs, idle.rs).
    state.a11y = a11y::start(session);
    // Not from a window, even with --session: the machine's sleep is the live session's to
    // answer, and a nested Hyalo locking for it starts a second lock client.
    if session && !state.idle.nested {
        state.idle.session = true;
        logind::start(state);
    }
    state.idle_rearm();
    display::start(state);
    // Only a session runs the autostart: `uwsm finalize` from a development window would
    // export this compositor's socket into the live session's services.
    if session {
        for cmd in state.config.autostart.clone() {
            spawn(&cmd);
        }
    } else if !state.config.autostart.is_empty() {
        tracing::info!("not a session (--session): autostart skipped");
    }
    if login_mode() {
        // The login client is the lock client: lock.rs holds the screens, starts it, and
        // starts it again if it dies.
        state.start_login();
    } else if let Some(cmd) = command {
        spawn(&cmd);
    }
}

pub fn spawn(cmd: &str) {
    tracing::info!(%cmd, "spawn");
    match std::process::Command::new("sh").arg("-c").arg(cmd).spawn() {
        // Waited for, off the event loop: a child nobody waits for stays a zombie once it
        // exits. nidara-lock refuses to start while a process of its name exists (`pgrep -x`),
        // and the first lock's zombie refused every lock after it.
        Ok(mut child) => {
            std::thread::spawn(move || {
                let _ = child.wait();
            });
        }
        Err(err) => tracing::warn!(%cmd, ?err, "could not spawn"),
    }
}

fn init_logging() {
    let filter = tracing_subscriber::EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info,smithay=warn"));
    tracing_subscriber::fmt().with_env_filter(filter).with_writer(std::io::stderr).init();
}

impl Hyalo {
    /// After each round of the event loop: tidy up and send what clients are owed.
    fn after_dispatch(&mut self) {
        self.restore_keyboard_focus();
        self.arrange_overview();
        self.broadcast_wm_changes();
        self.space.refresh();
        self.popups.cleanup();
        let _ = self.display_handle.flush_clients();
    }
}
