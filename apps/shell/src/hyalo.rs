// SPDX-License-Identifier: GPL-3.0-or-later
//! Hyalo's window truth for the dock (DOCK.md §3, APPLICATIONS1-DOCK.md §2 "Before H1"):
//! subscribe to the event stream, wait for its acknowledgement, then read the windows.
//! Every event is an invalidation: the list is read again after a short coalescing
//! pause, so an event that crossed the first reply can never leave an older list behind.
//! Requests (focus, minimize, targets) use the same socket protocol with a deadline.
use crate::model::Window;
use nidara_hyalo_ipc::{
    Event, Fullscreen, Overview, Request, Response, Stamped, SwitchStep, WindowInfo, WorkspaceInfo,
    WorkspaceMode, client,
};
use std::io::{BufRead, BufReader};
use std::time::Duration;

pub use nidara_hyalo_ipc::client::DEADLINE;
/// Events closer together than this are one invalidation.
const COALESCE: Duration = Duration::from_millis(30);
/// A read that failed while the event stream lives is asked again after this long.
const RETRY: Duration = Duration::from_millis(500);

#[derive(Clone, Debug, Default, PartialEq)]
pub struct HyaloWindow {
    pub window: Window,
    pub output: String,
    /// Over the whole output (not Maximized) and on the desktop it shows: that output's bar and
    /// dock hide. One left on another desktop hides nothing.
    pub fullscreen: bool,
    pub maximized: bool,
    pub floating: bool,
    /// On every desktop.
    pub pinned: bool,
    pub workspace: i32,
    /// Its client's process, when Hyalo knows it: a tray icon's click raises the window
    /// of the process that owns it (tray.rs).
    pub pid: Option<i32>,
    /// Hyalo is drawing it on its way into the dock or back out (`drawn`): a minimized one
    /// is still in the air, and its slot shows no picture until it lands.
    pub moving: bool,
}

/// A workspace as Hyalo reports it (`workspaces`): what the bar's dots and its desktop
/// name need.
#[derive(Clone, Debug, PartialEq)]
pub struct Workspace {
    pub id: i32,
    pub name: String,
    pub output: String,
    pub special: bool,
    pub windows: usize,
    /// FixedState on its output.
    pub active: bool,
    /// On the output the user is on.
    pub focused: bool,
    /// How it places its windows.
    pub mode: WorkspaceMode,
}
impl Default for Workspace {
    fn default() -> Self {
        Self {
            id: 0,
            name: String::new(),
            output: String::new(),
            special: false,
            windows: 0,
            active: false,
            focused: false,
            mode: WorkspaceMode::Floating,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum HyaloUpdate {
    /// `epoch` changes with every new connection: window IDs never carry across it.
    Windows {
        epoch: u64,
        /// Compositor run from H1's snapshot, distinct from our connection counter.
        run: u64,
        windows: Vec<HyaloWindow>,
        workspaces: Vec<Workspace>,
    },
    Lock(bool),
    /// Alt+Tab and the key above Tab, a step at a time (switcher.rs).
    Switcher(SwitchStep),
    /// The desktops' overview as it is now, None once it closes, and when Hyalo said so
    /// (overview.rs).
    Overview(Option<Overview>, std::time::Instant),
    Unavailable(String),
}

/// An event's `time_us` (CLOCK_MONOTONIC, as `Instant` is) as this process counts time: a
/// motion both draw starts at the same moment on both sides.
fn happened(time_us: u64) -> std::time::Instant {
    let mut now = libc::timespec {
        tv_sec: 0,
        tv_nsec: 0,
    };
    // SAFETY: a plain syscall writing into the struct above.
    unsafe { libc::clock_gettime(libc::CLOCK_MONOTONIC, &mut now) };
    let now_us = now.tv_sec as u64 * 1_000_000 + now.tv_nsec as u64 / 1000;
    let ago = std::time::Duration::from_micros(now_us.saturating_sub(time_us));
    let here = std::time::Instant::now();
    here.checked_sub(ago).unwrap_or(here)
}

/// One request, one reply, within the deadline (nidara-hyalo-ipc).
pub fn request(asked: &Request) -> Result<Response, String> {
    client::request(asked).map_err(|e| e.to_string())
}

/// Hyalo's windows as the dock and the bar hold them.
pub fn parse_windows(windows: &[WindowInfo]) -> Vec<HyaloWindow> {
    windows
        .iter()
        .map(|w| HyaloWindow {
            window: Window {
                id: w.id,
                app_id: w.app_id.clone(),
                initial_app_id: w.initial_app_id.clone(),
                desktop_id: String::new(),
                title: w.title.clone(),
                parent: w.parent,
                minimized: w.minimized,
                minimized_order: w.minimized_order,
                focus_order: w.focus_order,
                focused: w.focused,
                attention: w.demands_attention,
            },
            output: w.output.clone(),
            fullscreen: w.fullscreen == Fullscreen::Fullscreen && w.visible,
            maximized: w.fullscreen == Fullscreen::Maximized,
            floating: w.floating,
            pinned: w.pinned,
            workspace: w.workspace,
            pid: w.pid.filter(|p| *p > 0),
            moving: w.drawn.is_some(),
        })
        .collect()
}

pub fn parse_workspaces(workspaces: &[WorkspaceInfo]) -> Vec<Workspace> {
    workspaces
        .iter()
        .map(|w| Workspace {
            id: w.id,
            name: w.name.clone(),
            output: w.output.clone(),
            special: w.special,
            windows: w.windows,
            active: w.active,
            focused: w.focused,
            mode: w.mode,
        })
        .collect()
}

/// Windows and workspaces, read together.
fn read(epoch: u64, run: u64) -> Result<HyaloUpdate, String> {
    Ok(HyaloUpdate::Windows {
        epoch,
        run,
        windows: parse_windows(&client::windows().map_err(|e| e.to_string())?),
        workspaces: parse_workspaces(&client::workspaces().map_err(|e| e.to_string())?),
    })
}

/// Runs forever on its own thread. A lost connection is reported and retried with
/// backoff, under a new epoch.
pub fn watch(emit: impl Fn(HyaloUpdate)) {
    let mut epoch = 0;
    let mut backoff = Duration::from_millis(250);
    loop {
        epoch += 1;
        let started = std::time::Instant::now();
        let e = stream(epoch, &emit).unwrap_err();
        emit(HyaloUpdate::Unavailable(e));
        if started.elapsed() > Duration::from_secs(10) {
            backoff = Duration::from_millis(250);
        }
        std::thread::sleep(backoff);
        backoff = (backoff * 2).min(Duration::from_secs(10));
    }
}

fn stream(epoch: u64, emit: &impl Fn(HyaloUpdate)) -> Result<(), String> {
    let mut events = client::connect().map_err(|e| e.to_string())?;
    client::send(&mut events, &Request::EventStream { snapshot: true })
        .map_err(|e| e.to_string())?;
    let mut reader = BufReader::new(events.try_clone().map_err(|e| e.to_string())?);
    client::reply(&mut reader).map_err(|e| e.to_string())?;
    let snapshot: Stamped = client::read(&mut reader).map_err(|e| e.to_string())?;
    if !matches!(snapshot.event, Event::Snapshot { .. }) {
        return Err("missing H1 snapshot barrier".into());
    }
    let run = Some(snapshot.epoch)
        .filter(|run| *run > 0)
        .ok_or("missing compositor run")?;
    // Subscribed and acknowledged: only now the first reads. A read that fails (a slow
    // software-rendered Hyalo lets the request's DEADLINE run out) does not end the stream:
    // the stream is still Hyalo's word that its run goes on, and dropping it would clear
    // every window until the reconnection. The list stays as it was and is asked again.
    let mut locked = None;
    let mut stale = true;
    let mut failing = false;
    loop {
        if stale {
            match refresh(epoch, run, &mut locked, emit) {
                Ok(()) => {
                    stale = false;
                    failing = false;
                }
                Err(e) => {
                    if !failing {
                        eprintln!("nidara-shell: Hyalo did not answer a read ({e}); asking again");
                    }
                    failing = true;
                }
            }
        }
        // Block for the next event (or, while a read is owed, until it is time to ask
        // again), then gather whatever follows it closely.
        events
            .set_read_timeout(stale.then_some(RETRY))
            .map_err(|e| e.to_string())?;
        let mut line = String::new();
        loop {
            line.clear();
            match reader.read_line(&mut line) {
                Ok(0) => return Err("compositor event stream closed".into()),
                Ok(_) => {}
                Err(e)
                    if matches!(
                        e.kind(),
                        std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                    ) =>
                {
                    break;
                }
                Err(e) => return Err(e.to_string()),
            }
            // A line this shell cannot read may have been a change: read the lists again.
            let Ok(event) = serde_json::from_str::<Stamped>(&line) else {
                stale = true;
                continue;
            };
            if event.epoch != run {
                return Err("compositor run changed".into());
            }
            match event.event {
                Event::LockChanged { locked: now } => {
                    locked = Some(now);
                    emit(HyaloUpdate::Lock(now));
                }
                Event::Switcher { step } => emit(HyaloUpdate::Switcher(step)),
                Event::Overview { overview } => {
                    emit(HyaloUpdate::Overview(overview, happened(event.time_us)))
                }
                Event::WindowsChanged { .. }
                | Event::FocusChanged { .. }
                | Event::OutputsChanged { .. }
                | Event::WorkspacesChanged { .. }
                | Event::AttentionChanged { .. } => stale = true,
                _ => {}
            }
            events
                .set_read_timeout(Some(COALESCE))
                .map_err(|e| e.to_string())?;
        }
    }
}

/// The reads a stream owes: the lock state until it is known, then windows and workspaces.
fn refresh(
    epoch: u64,
    run: u64,
    locked: &mut Option<bool>,
    emit: &impl Fn(HyaloUpdate),
) -> Result<(), String> {
    if locked.is_none() {
        let Response::Lock { locked: now, .. } = request(&Request::Lock)? else {
            return Err("unexpected compositor reply to lock".into());
        };
        *locked = Some(now);
        emit(HyaloUpdate::Lock(now));
    }
    emit(read(epoch, run)?);
    Ok(())
}

/// Opens or closes the desktops' overview, which Hyalo draws (#1105). Off the caller's
/// thread: a bar click never waits for Hyalo.
pub fn toggle_overview() {
    let _ = std::thread::Builder::new()
        .name("overview".into())
        .spawn(|| {
            if let Err(e) = request(&Request::Do {
                command: "overview toggle".into(),
            }) {
                eprintln!("nidara-shell: overview: {e}");
            }
        });
}

/// Goes to a desktop from the overview's strip, which closes on it.
pub fn go_to_desktop(desktop: i32) -> Result<(), String> {
    for command in [format!("workspace {desktop}"), "overview close".into()] {
        request(&Request::Do { command })?;
    }
    Ok(())
}

pub fn close_overview() -> Result<(), String> {
    let command = "overview close".into();
    request(&Request::Do { command }).map(|_| ())
}

/// Places of the shell's Hyalo draws to (the minimized windows', the miniatures'), sent in
/// order: a dock's change with every frame magnification moves its strip, so an older list
/// must never land after a newer one (a thread each could). One thread sends them, only the
/// newest under each `key` when several are waiting.
pub fn send_newest(key: String, asked: Request) {
    use std::sync::{Mutex, OnceLock, mpsc};
    type Sent = (String, Request);
    static QUEUE: OnceLock<Mutex<mpsc::Sender<Sent>>> = OnceLock::new();
    let queue = QUEUE.get_or_init(|| {
        let (tx, rx) = mpsc::channel::<Sent>();
        let _ = std::thread::Builder::new()
            .name("hyalo-places".into())
            .spawn(move || {
                while let Ok(first) = rx.recv() {
                    let mut newest = std::collections::BTreeMap::from([first]);
                    newest.extend(rx.try_iter());
                    for asked in newest.values() {
                        if let Err(e) = request(asked) {
                            eprintln!("nidara-shell: request failed: {e}");
                        }
                    }
                }
            });
        Mutex::new(tx)
    });
    if let Ok(tx) = queue.lock() {
        let _ = tx.send((key, asked));
    }
}

/// Window commands the dock sends, by stable ID; Hyalo answers each.
pub fn act(verb: &str, id: u64) -> Result<(), String> {
    run(format!("{verb} {id}"))
}

pub fn run(command: String) -> Result<(), String> {
    request(&Request::Do { command }).map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;
    use nidara_hyalo_ipc::{StampedRef, WorkspaceMode};
    use serde_json::{Value, json};
    use std::io::Write;

    #[test]
    fn windows_parse_from_the_reply_shape() {
        let ok = json!({"kind": "windows", "windows": [
            {"id": 7, "app_id": "foot", "initial_app_id": "foot", "title": "~", "parent": null,
             "minimized": true, "minimized_order": 3, "focus_order": 9, "focused": false, "demands_attention": true,
             "output": "HDMI-A-1", "fullscreen": "none", "drawn": [10.0, 20.0, 300.0, 200.0]},
            {"id": 8, "app_id": "mpv", "parent": 7, "fullscreen": "fullscreen", "visible": true, "output": "DP-1", "drawn": null},
            {"id": 9, "app_id": "mpv", "fullscreen": "fullscreen", "visible": false, "output": "DP-1", "drawn": null},
            {"app_id": "no id"}
        ]});
        let Response::Windows { windows } = serde_json::from_value(ok).unwrap() else {
            panic!("not a window list")
        };
        let w = parse_windows(&windows);
        assert_eq!(w.len(), 3);
        assert_eq!(
            (
                w[0].window.id,
                w[0].window.minimized,
                w[0].window.minimized_order
            ),
            (7, true, 3)
        );
        assert_eq!((w[0].output.as_str(), w[0].fullscreen), ("HDMI-A-1", false));
        assert_eq!((w[1].window.parent, w[1].fullscreen), (Some(7), true));
        // On another desktop it covers nothing.
        assert!(!w[2].fullscreen);
        assert_eq!(
            (w[0].window.attention, w[1].window.attention),
            (true, false)
        );
        // On its way into the dock while Hyalo says where it is drawn.
        assert_eq!((w[0].moving, w[1].moving), (true, false));
    }

    #[test]
    fn events_invalidate_and_a_closed_stream_is_an_error() {
        // A private fake Hyalo: acknowledges the stream, answers lock/windows/workspaces, sends
        // three close events (one read of the list), then closes. Its first windows reply is
        // a failure (a slow Hyalo's deadline running out): the stream lives on and asks again.
        let dir = std::env::temp_dir().join(format!("nk-shell-hyalo-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("h.sock");
        let _ = std::fs::remove_file(&path);
        let listener = std::os::unix::net::UnixListener::bind(&path).unwrap();
        // SAFETY: tests in this module run this one place that sets the variable.
        unsafe { std::env::set_var("HYALO_SOCKET", &path) };
        let server = std::thread::spawn(move || {
            let mut reads = 0;
            let mut stream_conn = None;
            for conn in listener.incoming() {
                let mut conn = conn.unwrap();
                let mut line = String::new();
                BufReader::new(conn.try_clone().unwrap())
                    .read_line(&mut line)
                    .unwrap();
                let req: Value = serde_json::from_str(&line).unwrap();
                let answer = match req["request"].as_str().unwrap() {
                    "event_stream" => json!({"ok": {"kind": "handled"}}),
                    "lock" => json!({"ok": {"kind": "lock", "locked": false}}),
                    "windows" => {
                        reads += 1;
                        if reads == 1 {
                            json!({"error": "Resource temporarily unavailable"})
                        } else {
                            json!({"ok": {"kind": "windows", "windows": [{"id": reads}]}})
                        }
                    }
                    "workspaces" => json!({"ok": {"kind": "workspaces", "workspaces": [
                        {"id": 1, "output": "A", "windows": reads, "active": true, "mode": WorkspaceMode::Tiling}
                    ]}}),
                    _ => unreachable!(),
                };
                writeln!(conn, "{answer}").unwrap();
                match req["request"].as_str().unwrap() {
                    "event_stream" => {
                        writeln!(conn, "{}", stamped(&snapshot(), 1)).unwrap();
                        stream_conn = Some(conn);
                    }
                    // Each read is windows then workspaces: act once both are answered.
                    "workspaces" if reads == 2 => {
                        let s = stream_conn.as_mut().unwrap();
                        for serial in 2..5 {
                            let changed = Event::WindowsChanged { windows: vec![] };
                            writeln!(s, "{}", stamped(&changed, serial)).unwrap();
                        }
                    }
                    "workspaces" => {
                        drop(stream_conn.take());
                        return reads;
                    }
                    _ => {}
                }
            }
            0
        });
        let seen = std::cell::RefCell::new(vec![]);
        let e = stream(1, &|u| seen.borrow_mut().push(u)).unwrap_err();
        assert_eq!(e, "compositor event stream closed");
        assert_eq!(server.join().unwrap(), 3);
        let ids: Vec<Vec<u64>> = seen
            .borrow()
            .iter()
            .filter_map(|u| match u {
                HyaloUpdate::Windows { windows, .. } => {
                    Some(windows.iter().map(|w| w.window.id).collect())
                }
                _ => None,
            })
            .collect();
        // The failed read reported nothing (no Unavailable, no empty list); the list asked
        // again, then ONE reread for the three events.
        assert!(
            !seen
                .borrow()
                .iter()
                .any(|u| matches!(u, HyaloUpdate::Unavailable(_)))
        );
        assert_eq!(ids, [vec![2], vec![3]]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn snapshot() -> Event {
        Event::Snapshot {
            windows: vec![],
            workspaces: vec![],
            focus: None,
            locked: false,
            idle: false,
            idle_since_us: 0,
            session_active: true,
            sleeping: false,
        }
    }

    /// An event as Hyalo writes it, in run 77.
    fn stamped(event: &Event, serial: u64) -> Value {
        serde_json::to_value(StampedRef {
            event,
            epoch: 77,
            serial,
            time_us: serial,
        })
        .unwrap()
    }
}
