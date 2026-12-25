//! ext-session-lock-v1: the lock screen (`nidara-lock`).
//!
//! **While the session is locked nothing of it is drawn or reachable**: an output shows its
//! lock surface over the veil and the wallpaper (the BACKGROUND layers) and nothing else,
//! windows and the shell's layers included — not covered, not drawn. The keyboard and the
//! pointer reach the lock surfaces only; of the bindings, only those marked `locked` run
//! (volume, brightness), plus the two built in (VT switch, Ctrl+Alt+Backspace).
//!
//! Unlocking, what each output showed dissolves over the session (render/unlocking.rs, D9).
//!
//! The lock surface is an ordinary surface to the rest of Hyalo, so it declares its glass
//! through `nidara-material-v1` like the shell's panels. There is no card (#1195): the clock,
//! the name and the messages sit straight on the VEIL Hyalo draws over the wallpaper, and the
//! only glass is the password field's, refracting the veiled wallpaper.
//!
//! **A new lock comes in over the desktop, not over the bare wallpaper.** From the request on,
//! the keyboard and the pointer reach the lock surfaces only; but an output goes on showing the
//! session until ITS lock surface has a buffer (at most HOLD_SESSION), and then cuts straight to
//! it. Cutting at the request showed the wallpaper alone for the frames the lock client needed
//! to draw its first one: a flash, lighter than the desktop and than the lock screen's own
//! veil (kitty lit up for an instant, then the lock screen appeared). A
//! RELOCK — a new client taking over the lock of one that died — holds nothing: the session
//! was hidden already and stays so.
//!
//! **"Locked" is said only when it is true.** The client is told the session is locked once
//! every output that shows frames has shown one of the locked ones — on the tty backend, at the
//! vblank that put it on screen — never when the request arrives.
//!
//! **A lock client that dies leaves the session locked.** Hyalo starts `nidara-lock` again
//! (a new client may lock a session whose locker is gone, as the protocol allows), at most
//! RELAUNCH_LIMIT times in RELAUNCH_WINDOW; past that, a key press tries once more. Until a
//! lock surface comes back the outputs show the wallpaper alone.
//!
//! **A lock client that never asks still gets the session locked.** When Hyalo itself wants
//! the lock (sleep, idle, `loginctl lock-session`: `lock_session`) it starts the client and
//! waits for its request; a client that does not start, or starts and never asks, would leave
//! the session open — before sleep, open on the way back. So past GUARD_AFTER (before sleep,
//! at logind.rs's SLEEP_GRACE) Hyalo locks the session ITSELF, the GUARD: everything a lock
//! does but the lock surface — the wallpaper alone, input to nobody, the client started again
//! as when it dies — until a lock client takes the lock over, which is then an ordinary
//! relock. Only a client can unlock, so the guard ends only through one.

use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

use smithay::{
    backend::renderer::utils::with_renderer_surface_state,
    desktop::{PopupManager, WindowSurfaceType, utils::under_from_surface_tree},
    output::Output,
    reexports::{
        calloop::{
            RegistrationToken,
            timer::{TimeoutAction, Timer},
        },
        wayland_protocols::ext::session_lock::v1::server::ext_session_lock_v1::ExtSessionLockV1,
        wayland_server::{
            Resource,
            protocol::{wl_output::WlOutput, wl_surface::WlSurface},
        },
    },
    utils::{Logical, Point, SERIAL_COUNTER, Serial},
    wayland::{
        compositor::{get_parent, get_role},
        session_lock::{LockSurface, SessionLockHandler, SessionLockManagerState, SessionLocker},
    },
};

use crate::state::Hyalo;

/// The lock client Hyalo starts again when the one holding the lock dies. `HYALO_LOCK_RELAUNCH`
/// replaces it (the lock check points it at its own probe client: scripts/ci/hyalo-lock-check.sh).
const RELAUNCH: &str = "nidara-lock";

/// The veil's black, over the wallpaper while locked (#1195 D7): uniform, so the lock screen's
/// white text reads the same anywhere on any wallpaper. Measured, not chosen: white text needs
/// 4.5:1 (AA) over the brightest wallpaper there is, a white one, which takes the veiled white
/// down to a luminance of 1.05 / 4.5 − 0.05 = 0.183, sRGB 0.465. Hyalo blends in sRGB, so the
/// veil must cover at least 1 − 0.465 = 0.535 of it; the shipped wallpaper is darker and is
/// then far past AA. Read back from a frame over a white wallpaper (2026-11-27): 117/255 grey,
/// 4.61:1 against white.
pub const VEIL: f32 = 0.54;

/// The login client, in login mode (`main::login_mode`): it is the lock client there.
static LOGIN_CLIENT: std::sync::OnceLock<String> = std::sync::OnceLock::new();

pub fn set_login_client(cmd: String) {
    let _ = LOGIN_CLIENT.set(cmd);
}

pub fn lock_command() -> String {
    if let Some(cmd) = LOGIN_CLIENT.get() {
        return cmd.clone();
    }
    std::env::var("HYALO_LOCK_RELAUNCH").ok().filter(|c| !c.trim().is_empty()).unwrap_or_else(|| RELAUNCH.into())
}
/// At most this many relaunches in RELAUNCH_WINDOW: a lock client that crashes on start must
/// not be restarted in a tight loop.
const RELAUNCH_LIMIT: usize = 3;
const RELAUNCH_WINDOW: Duration = Duration::from_secs(30);
/// How often a held lock checks that its client is still there.
const WATCH_EVERY: Duration = Duration::from_secs(1);
/// The longest a new lock keeps showing the session while its client draws its first frame;
/// past it, an output without a lock surface shows the wallpaper alone.
const HOLD_SESSION: Duration = Duration::from_secs(1);
/// How long a lock client Hyalo started has to ask for the lock before Hyalo locks the session
/// itself (the guard). Generous: a client that asks after it is not refused, only drawn without
/// the hold — so a slow start costs a frame of bare wallpaper, never an open session.
const GUARD_AFTER: Duration = Duration::from_secs(5);

/// The role Smithay gives a lock surface (not exported by it).
const LOCK_SURFACE_ROLE: &str = "ext_session_lock_surface_v1";

#[derive(Default)]
enum Mode {
    #[default]
    Unlocked,
    /// A client asked: nothing of the session can be reached, and the client hears `locked`
    /// once every output in `waiting` has shown a locked frame. Until `hold_until` (a new
    /// lock; never a relock) an output whose lock surface has no buffer yet still shows the
    /// session.
    Pending { locker: SessionLocker, waiting: Vec<Output>, hold_until: Option<Instant> },
    /// Confirmed. `lock` is the client's object: when it is gone the client is gone.
    Locked { lock: ExtSessionLockV1 },
    /// Locked by Hyalo itself: no client asked in time (`guard_session`). Drawn and reached
    /// like a lock whose client died; `waiting` is what must show a locked frame before sleep
    /// may go.
    Guard { waiting: Vec<Output> },
}

pub struct LockState {
    manager: SessionLockManagerState,
    /// Shared with global filters, which see no `Hyalo`: hidden while locked (`locked_flag`).
    flag: Arc<AtomicBool>,
    mode: Mode,
    /// One lock surface per output, from the client that holds the lock.
    surfaces: Vec<(Output, LockSurface)>,
    /// Bumped at every lock request: a frame rendered with this generation is a locked frame
    /// of THIS lock, and only its vblank counts towards `locked`.
    generation: u64,
    relaunches: Vec<Instant>,
    watch: Option<RegistrationToken>,
    /// Bumped each time Hyalo starts a lock client of its own accord (`lock_session`); `awaiting`
    /// holds it until a lock request arrives, so a late guard timer can tell its ask from a
    /// later one.
    asked: u64,
    awaiting: Option<u64>,
    /// Login mode: the login client's process, so a client that is still starting is not
    /// mistaken for one that died (`start_login`).
    client: Option<std::process::Child>,
}

/// The generation of the last frame rendered on an output (in its user data).
struct RenderedGeneration(std::sync::Mutex<u64>);

impl LockState {
    pub fn new(dh: &smithay::reexports::wayland_server::DisplayHandle) -> Self {
        Self {
            // A sandboxed client cannot lock the session (sandbox.rs).
            manager: SessionLockManagerState::new::<Hyalo, _>(dh, crate::sandbox::unrestricted),
            flag: Arc::new(AtomicBool::new(false)),
            mode: Mode::Unlocked,
            surfaces: Vec::new(),
            generation: 0,
            relaunches: Vec::new(),
            watch: None,
            asked: 0,
            awaiting: None,
            client: None,
        }
    }

    /// For a global that a new client must not get while the session is locked: the virtual
    /// keyboard. Smithay's sends its keys straight to the keyboard focus, which is the lock
    /// screen's password field — and `wtype` connects anew for every run, so hiding the global
    /// is enough.
    pub fn locked_flag(&self) -> Arc<AtomicBool> {
        self.flag.clone()
    }

    /// Locked, or about to be: nothing of the session may be reached (nor captured).
    pub fn is_locked(&self) -> bool {
        !matches!(self.mode, Mode::Unlocked)
    }

    /// The process of the client holding the lock (or asking for it), from its lock surfaces.
    pub fn holder_pid(&self, dh: &smithay::reexports::wayland_server::DisplayHandle) -> Option<i32> {
        if matches!(self.mode, Mode::Unlocked | Mode::Guard { .. }) {
            return None;
        }
        let surface = self.surfaces.first()?.1.wl_surface().clone();
        dh.get_client(smithay::reexports::wayland_server::Resource::id(&surface)).ok()?.get_credentials(dh).ok().map(|c| c.pid)
    }

    /// Locked by Hyalo itself, with no lock client (the guard).
    pub fn is_guarded(&self) -> bool {
        matches!(self.mode, Mode::Guard { .. })
    }

    /// Does `output` show a locked frame (the lock surface over the wallpaper) rather than the
    /// session? Once locked, always; while a new lock waits for its client, once the lock
    /// surface there has a buffer, or once the hold is over.
    pub fn draws_locked(&self, output: &Output) -> bool {
        match &self.mode {
            Mode::Unlocked => false,
            Mode::Locked { .. } | Mode::Guard { .. } => true,
            Mode::Pending { hold_until: None, .. } => true,
            Mode::Pending { hold_until: Some(until), .. } => {
                Instant::now() >= *until
                    || self.surface_for(output).is_some_and(|s| {
                        with_renderer_surface_state(s, |state| state.buffer().is_some()).unwrap_or(false)
                    })
            }
        }
    }

    /// The lock surface on `output`, if its client made one.
    pub fn surface_for(&self, output: &Output) -> Option<&WlSurface> {
        self.surfaces.iter().find(|(o, s)| o == output && s.alive()).map(|(_, s)| s.wl_surface())
    }

    /// The frame being rendered on `output` is a locked one (render/mod.rs).
    pub fn note_rendered(&self, output: &Output) {
        if !self.draws_locked(output) {
            return;
        }
        let data = output.user_data();
        data.insert_if_missing_threadsafe(|| RenderedGeneration(std::sync::Mutex::new(0)));
        *data.get::<RenderedGeneration>().unwrap().0.lock().unwrap() = self.generation;
    }
}

impl Hyalo {
    /// Is `surface` a lock surface, or part of one (a subsurface, a popup of it)?
    pub fn belongs_to_lock(&self, surface: &WlSurface) -> bool {
        let mut root = surface.clone();
        while let Some(parent) = get_parent(&root) {
            root = parent;
        }
        if let Some(popup) = self.popups.find_popup(&root)
            && let Ok(top) = smithay::desktop::find_popup_root_surface(&popup)
        {
            root = top;
        }
        get_role(&root) == Some(LOCK_SURFACE_ROLE)
    }

    /// Every change of keyboard focus goes through here: while the session is locked, only a
    /// lock surface (or nothing) may have the keyboard, whatever asked for it — a click, a new
    /// window, xdg-activation, a focus grab, a popup.
    pub fn set_keyboard_focus(&mut self, surface: Option<WlSurface>, serial: Serial) {
        if self.lock.is_locked() && surface.as_ref().is_some_and(|s| !self.belongs_to_lock(s)) {
            tracing::debug!("keyboard focus refused: the session is locked");
            return;
        }
        // Given at the end of a switch between applications (wm/switcher.rs).
        if let Some(s) = &mut self.keys.switching {
            s.resume = surface;
            return;
        }
        let target = surface.map(|s| self.keyboard_target(s));
        let keyboard = self.seat.get_keyboard().unwrap();
        keyboard.set_focus(self, target, serial);
    }

    /// While locked: the lock surface under `pos`, if any.
    pub fn lock_surface_under(&self, pos: Point<f64, Logical>) -> Option<(WlSurface, Point<f64, Logical>)> {
        let output = self.space.output_under(pos).next()?;
        let loc = self.space.output_geometry(output)?.loc;
        let surface = self.lock.surface_for(output)?;
        for (popup, offset) in PopupManager::popups_for_surface(surface) {
            let at = loc + offset - popup.geometry().loc;
            if let Some(hit) = under_from_surface_tree(popup.wl_surface(), pos, at, WindowSurfaceType::ALL) {
                return Some((hit.0, hit.1.to_f64()));
            }
        }
        // A layer of the lock surface (the login screen's menus: no popups here) is hit where
        // it is shown, as a window's or a shell layer's is (protocols/layers.rs).
        if crate::protocols::layers::tree_has_layer(surface) {
            let frame = crate::protocols::layers::presentation::shown_frame(output);
            return crate::protocols::layers::under_tree(surface, pos - loc.to_f64(), (0, 0).into(), frame).map(|(s, p)| (s, p + loc.to_f64()));
        }
        under_from_surface_tree(surface, pos, loc, WindowSurfaceType::ALL).map(|(s, p)| (s, p.to_f64()))
    }

    /// While locked: the keyboard to the lock surface of the output the pointer is on (or the
    /// first one there is), unless a lock surface has it already.
    pub fn focus_lock_surface(&mut self) {
        let keyboard = self.seat.get_keyboard().unwrap();
        if keyboard.current_focus().and_then(|f| f.surface()).is_some_and(|f| f.is_alive() && self.belongs_to_lock(&f)) {
            return;
        }
        let pointer = self.seat.get_pointer().unwrap().current_location();
        let here = self.space.output_under(pointer).next().and_then(|o| self.lock.surface_for(o)).cloned();
        let any = || self.lock.surfaces.iter().find(|(_, s)| s.alive()).map(|(_, s)| s.wl_surface().clone());
        if let Some(surface) = here.or_else(any) {
            self.set_keyboard_focus(Some(surface), SERIAL_COUNTER.next_serial());
        }
    }

    /// A locked frame of this lock is on screen on `output` (the tty backend's vblank, the
    /// winit backend's submit). Once every output it waits for has one, the client is told.
    pub fn lock_frame_shown(&mut self, output: &Output) {
        let generation = self.lock.generation;
        let shown = output
            .user_data()
            .get::<RenderedGeneration>()
            .is_some_and(|g| *g.0.lock().unwrap() == generation);
        self.lock_stops_waiting(output, shown);
    }

    /// `output` shows no more frames (unplugged, switched off): the lock does not wait for one
    /// of its own there, or the client would never be told `locked`.
    pub fn lock_output_gone(&mut self, output: &Output) {
        self.lock_stops_waiting(output, true);
    }

    fn lock_stops_waiting(&mut self, output: &Output, done: bool) {
        match &mut self.lock.mode {
            Mode::Pending { waiting, .. } => {
                if done {
                    waiting.retain(|o| o != output);
                }
                if waiting.is_empty() {
                    self.confirm_lock();
                }
            }
            // The guard has no client to tell; what waits for its frames is sleep.
            Mode::Guard { waiting } if !waiting.is_empty() => {
                if done {
                    waiting.retain(|o| o != output);
                }
                if waiting.is_empty() {
                    tracing::info!("the guard is on screen");
                    self.lock_confirmed_for_sleep();
                }
            }
            _ => {}
        }
    }

    /// The outputs were laid out again (a mode, a scale, a turn): each lock surface takes its
    /// output's size, as the layers and the windows do.
    pub fn resize_lock_surfaces(&mut self) {
        for (output, surface) in self.lock.surfaces.iter().filter(|(_, s)| s.alive()) {
            let Some(geo) = self.space.output_geometry(output) else { continue };
            let size = (geo.size.w as u32, geo.size.h as u32).into();
            if surface.with_pending_state(|s| s.size.replace(size) != Some(size)) {
                surface.send_configure();
            }
        }
    }

    /// Hyalo wants the session locked (sleep, idle, `loginctl lock-session`): starts the lock
    /// client, and locks the session itself (the guard) if no lock request comes within
    /// GUARD_AFTER.
    pub fn lock_session(&mut self) {
        if self.lock.is_locked() {
            return;
        }
        self.lock.asked += 1;
        let ask = self.lock.asked;
        self.lock.awaiting = Some(ask);
        crate::spawn(&lock_command());
        let _ = self.loop_handle.insert_source(Timer::from_duration(GUARD_AFTER), move |_, _, state| {
            if state.lock.awaiting == Some(ask) {
                state.guard_session("the lock client did not ask for the lock in time");
            }
            TimeoutAction::Drop
        });
    }

    /// Login mode (`main::login_mode`): the screens are held from the first frame, as by the
    /// guard, and the login client is started once. There is no session to show while it
    /// starts, so it may take as long as it takes; it is started again only once its
    /// process has gone, not after a deadline (a slow first start must not race a second
    /// client for the lock).
    pub fn start_login(&mut self) {
        self.lock.generation += 1;
        let waiting: Vec<Output> = crate::backend::physical_outputs(self)
            .into_iter()
            .filter(|o| self.backend.output_shows_frames(o))
            .collect();
        self.lock.mode = Mode::Guard { waiting };
        self.lock.flag.store(true, Ordering::Release);
        // No recording keeps a picture of the session while it is locked (E5).
        self.screencopy_kept.clear();
        self.let_go_of_input();
        self.spawn_login_client();
        self.queue_redraw(None);
    }

    fn spawn_login_client(&mut self) {
        let cmd = lock_command();
        tracing::info!(%cmd, "the login client");
        match std::process::Command::new("sh").arg("-c").arg(&cmd).spawn() {
            Ok(child) => self.lock.client = Some(child),
            Err(err) => tracing::warn!(%cmd, ?err, "could not start the login client"),
        }
    }

    /// Login mode: is the login client's process gone (and reaped)?
    fn login_client_exited(&mut self) -> bool {
        match self.lock.client.as_mut() {
            Some(child) => !matches!(child.try_wait(), Ok(None)),
            None => true,
        }
    }

    /// Locks the session without a lock client: everything is hidden and nothing reachable, as
    /// under a lock whose client died, and the client is started again until one takes over.
    pub fn guard_session(&mut self, why: &str) {
        self.lock.awaiting = None;
        if self.lock.is_locked() {
            return;
        }
        tracing::warn!(why, "Hyalo locks the session itself until a lock client takes it over");
        self.lock.surfaces.clear();
        self.lock.generation += 1;
        let waiting: Vec<Output> = crate::backend::physical_outputs(self)
            .into_iter()
            .filter(|o| self.backend.output_shows_frames(o))
            .collect();
        let nothing_to_show = waiting.is_empty();
        self.lock.mode = Mode::Guard { waiting };
        self.lock.flag.store(true, Ordering::Release);
        // No recording keeps a picture of the session while it is locked (E5).
        self.screencopy_kept.clear();
        self.let_go_of_input();
        self.ipc_broadcast_lock(true);
        if nothing_to_show {
            self.lock_confirmed_for_sleep();
        }
        // The client it waited for never came: start it again now, as for a lock whose client
        // died (and the watch goes on from there).
        self.relaunch_lock(false);
        self.queue_redraw(None);
    }

    /// The session has just become locked (a new lock, or the guard): whatever held the input
    /// lets go of it — a drag, a menu's grab, a panel's grab — and the watch starts.
    fn let_go_of_input(&mut self) {
        self.end_switch(nidara_hyalo_ipc::SwitchStep::Cancel);
        let serial = SERIAL_COUNTER.next_serial();
        let pointer = self.seat.get_pointer().unwrap();
        pointer.unset_grab(self, serial, smithay::backend::input::InputTime::now());
        let keyboard = self.seat.get_keyboard().unwrap();
        keyboard.unset_grab(self);
        self.end_focus_grab(true);
        self.set_keyboard_focus(None, serial);
        let token = self.loop_handle.insert_source(Timer::from_duration(WATCH_EVERY), |_, _, state| {
            if !state.lock.is_locked() {
                state.lock.watch = None;
                return TimeoutAction::Drop;
            }
            state.watch_lock();
            TimeoutAction::ToDuration(WATCH_EVERY)
        });
        self.lock.watch = token.ok();
    }

    fn confirm_lock(&mut self) {
        let Mode::Pending { locker, .. } = std::mem::take(&mut self.lock.mode) else { return };
        let lock = locker.ext_session_lock().clone();
        locker.lock();
        tracing::info!("session locked");
        self.lock.mode = Mode::Locked { lock };
        self.ipc_broadcast_lock(true);
        self.lock_confirmed_for_sleep();
    }

    /// While locked, once a second: a lock whose client is gone gets a new one.
    fn watch_lock(&mut self) {
        let dead = match &self.lock.mode {
            Mode::Locked { lock } => !lock.is_alive(),
            Mode::Pending { locker, .. } => !locker.ext_session_lock().is_alive(),
            Mode::Guard { .. } if crate::login_mode() => self.login_client_exited(),
            Mode::Guard { .. } => true,
            Mode::Unlocked => return,
        };
        if dead {
            self.relaunch_lock(false);
        }
    }

    /// Starts the lock client again. `asked`: from a key press after the automatic attempts
    /// ran out, which is always allowed one more.
    pub fn relaunch_lock(&mut self, asked: bool) {
        let now = Instant::now();
        self.lock.relaunches.retain(|t| now.duration_since(*t) < RELAUNCH_WINDOW);
        if !asked && self.lock.relaunches.len() >= RELAUNCH_LIMIT {
            return;
        }
        if self.lock.relaunches.last().is_some_and(|t| now.duration_since(*t) < Duration::from_secs(2)) {
            return; // the last one may still be starting
        }
        if crate::login_mode() {
            // Still running (it is starting, or ending): nothing to start yet.
            if !self.login_client_exited() {
                return;
            }
            self.lock.relaunches.push(now);
            tracing::warn!("the login client is gone; it starts again");
            self.spawn_login_client();
            return;
        }
        self.lock.relaunches.push(now);
        let cmd = lock_command();
        tracing::warn!(%cmd, "the lock client is gone; the session stays locked and it starts again");
        crate::spawn(&cmd);
    }

    /// Is the lock held by a client that is gone (so a key press may bring it back)?
    pub fn lock_client_gone(&mut self) -> bool {
        match &self.lock.mode {
            Mode::Locked { lock } => !lock.is_alive(),
            Mode::Guard { .. } if crate::login_mode() => self.login_client_exited(),
            Mode::Guard { .. } => true,
            _ => false,
        }
    }
}

impl SessionLockHandler for Hyalo {
    fn lock_state(&mut self) -> &mut SessionLockManagerState {
        &mut self.lock.manager
    }

    fn lock(&mut self, confirmation: SessionLocker) {
        // Nothing of the overview is left behind the lock, nor open after it (wm/overview.rs).
        self.wm.overview = None;
        // The client Hyalo was waiting for has asked (or another did): no guard for that ask.
        self.lock.awaiting = None;
        let held_by_live_client = match &self.lock.mode {
            Mode::Locked { lock } => lock.is_alive(),
            Mode::Pending { locker, .. } => locker.ext_session_lock().is_alive(),
            Mode::Unlocked | Mode::Guard { .. } => false,
        };
        if held_by_live_client {
            // Dropping the locker tells this client it failed: the session is locked already.
            tracing::info!("a second lock request refused: the session is locked by a live client");
            return;
        }
        let relock = self.lock.is_locked();
        self.lock.surfaces.clear();
        self.lock.generation += 1;
        let waiting: Vec<Output> = crate::backend::physical_outputs(self)
            .into_iter()
            .filter(|o| self.backend.output_shows_frames(o))
            .collect();
        tracing::info!(relock, outputs = waiting.len(), "locking the session");
        let hold_until = (!relock).then(|| Instant::now() + HOLD_SESSION);
        self.lock.mode = Mode::Pending { locker: confirmation, waiting, hold_until };
        self.lock.flag.store(true, Ordering::Release);
        // No recording keeps a picture of the session while it is locked (E5).
        self.screencopy_kept.clear();

        if !relock {
            self.let_go_of_input();
            // The hold's end must draw a frame even if nothing else asks for one: a lock client
            // that never draws still gets the session hidden, and `locked` said.
            let _ = self.loop_handle.insert_source(Timer::from_duration(HOLD_SESSION), |_, _, state| {
                state.queue_redraw(None);
                TimeoutAction::Drop
            });
        }
        if matches!(&self.lock.mode, Mode::Pending { waiting, .. } if waiting.is_empty()) {
            // No output shows frames (all off, or another VT is active): nothing to wait for.
            self.confirm_lock();
        }
        self.queue_redraw(None);
    }

    fn unlock(&mut self) {
        if crate::login_mode() {
            // The login is done (nidara-login has the user's session to start): Hyalo leaves
            // the screens to the user's Hyalo. No fade: there is no session under the lock.
            tracing::info!("login done: the login screen ends");
            self.lock.flag.store(false, Ordering::Release);
            self.loop_signal.stop();
            self.loop_signal.wakeup();
            return;
        }
        tracing::info!("session unlocked");
        // D9: what each output showed goes in a fade over the session (render/unlocking.rs),
        // taken now, while the client's lock surfaces still exist.
        if self.config.animations.enabled {
            let going: Vec<_> = self
                .space
                .outputs()
                .map(|o| (o.clone(), self.lock.surface_for(o).cloned()))
                .collect();
            crate::backend::keep_lock_going(self, &going);
        }
        self.lock.mode = Mode::Unlocked;
        self.lock.flag.store(false, Ordering::Release);
        self.lock.surfaces.clear();
        self.lock.relaunches.clear();
        if let Some(token) = self.lock.watch.take() {
            self.loop_handle.remove(token);
        }
        // The keyboard back to the window that had it.
        self.set_keyboard_focus(None, SERIAL_COUNTER.next_serial());
        self.restore_keyboard_focus();
        self.ipc_broadcast_lock(false);
        self.queue_redraw(None);
    }

    fn new_surface(&mut self, surface: LockSurface, wl_output: WlOutput) {
        let Some(output) = Output::from_resource(&wl_output) else { return };
        // Only the client that holds (or is taking) the lock: a racing locker's surfaces are not
        // shown, and Smithay stops calling for them once its locker is dropped.
        let ours = match &self.lock.mode {
            Mode::Pending { locker, .. } => locker.ext_session_lock() == surface.ext_session_lock(),
            Mode::Locked { lock } => lock == surface.ext_session_lock(),
            Mode::Unlocked | Mode::Guard { .. } => false,
        };
        if !ours {
            return;
        }
        if let Some(geo) = self.space.output_geometry(&output) {
            surface.with_pending_state(|s| s.size = Some((geo.size.w as u32, geo.size.h as u32).into()));
        }
        self.lock.surfaces.retain(|(o, _)| o != &output);
        self.lock.surfaces.push((output.clone(), surface));
        self.focus_lock_surface();
        self.queue_redraw(Some(&output));
    }
}
