// SPDX-License-Identifier: GPL-3.0-or-later
//! Effects of the settings' homes, active only while we own Config1. GLib publishes a
//! complete latest snapshot; independent workers never block a Config1 call or each other.
//! A failed effect is retried with the latest value, never recorded as applied.
use super::{
    registry::{self, Store, Value},
    store::{Changes, Handle},
};
use gio::prelude::*;
use serde_json::{Value as Json, json};
use std::{
    future::Future,
    path::{Path, PathBuf},
    sync::Arc,
    time::Duration,
};
use tokio::{
    io::{AsyncBufReadExt, AsyncWriteExt, BufReader},
    net::UnixStream,
    sync::watch,
};

const INTERFACE: &str = "org.gnome.desktop.interface";
const NIGHT: &str = "org.nidara.night-light";
const RETRY: Duration = Duration::from_secs(2);
const DEADLINE: Duration = Duration::from_secs(5);

#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Snapshot {
    gtk: Option<Gtk>,
    night: Option<Night>,
    animations: Option<bool>,
    windows: Option<Json>,
    wallpaper: Option<Wallpaper>,
    /// The folder the wallpaper rotates through and how often, in minutes, while it does.
    rotation: Option<(PathBuf, u64)>,
}
/// What Hyalo is told of the wallpaper (#1146): the picture for every monitor, how it fits, its
/// colour, and each monitor's own while there is one per monitor.
#[derive(Clone, Debug, PartialEq)]
struct Wallpaper {
    path: String,
    transition: String,
    fit: String,
    color: String,
    monitors: Option<Json>,
}
#[derive(Clone, Debug, PartialEq, Eq)]
struct Gtk {
    theme: String,
    dark: bool,
    icons: String,
    font: String,
    cursor: String,
    size: i32,
}
#[derive(Clone, Debug, PartialEq, Eq)]
struct Night {
    enabled: bool,
    temperature: i32,
    schedule: bool,
    from: String,
    to: String,
}
impl Snapshot {
    pub fn read(st: &Store) -> Self {
        let gtk = st
            .settings(INTERFACE)
            .filter(|_| {
                [
                    "gtk-theme",
                    "color-scheme",
                    "icon-theme",
                    "font-name",
                    "cursor-theme",
                    "cursor-size",
                ]
                .iter()
                .all(|k| st.has(INTERFACE, k))
            })
            .map(|s| Gtk {
                theme: s.string("gtk-theme").into(),
                dark: s.string("color-scheme") == "prefer-dark",
                icons: s.string("icon-theme").into(),
                font: s.string("font-name").into(),
                cursor: s.string("cursor-theme").into(),
                size: s.int("cursor-size").max(1),
            });
        let night = st
            .settings(NIGHT)
            .filter(|_| {
                [
                    "enabled",
                    "temperature",
                    "schedule-enabled",
                    "schedule-from",
                    "schedule-to",
                ]
                .iter()
                .all(|k| st.has(NIGHT, k))
            })
            .map(|s| Night {
                enabled: s.boolean("enabled"),
                temperature: s.int("temperature"),
                schedule: s.boolean("schedule-enabled"),
                from: s.string("schedule-from").into(),
                to: s.string("schedule-to").into(),
            });
        let text = |name| match registry::get(st, registry::find(name).unwrap()) {
            Value::Text(s) => s,
            _ => unreachable!(),
        };
        // The one chosen, not wallpaper.current: that reads the shipped one while none is.
        let path = registry::chosen_wallpaper(st);
        let fit = text("wallpaper.fit");
        let per_monitor =
            registry::get(st, registry::find("wallpaper.perMonitor").unwrap()) == Value::Bool(true);
        // Nothing chosen yet: Hyalo shows the shipped wallpaper by itself.
        let wallpaper = (!path.is_empty() || fit == "color" || per_monitor).then(|| Wallpaper {
            transition: text("wallpaper.transition"),
            color: text("wallpaper.color"),
            monitors: per_monitor.then(|| {
                serde_json::from_str(&text("wallpaper.monitors")).unwrap_or_else(|_| json!({}))
            }),
            path,
            fit,
        });
        // The same GSettings homes used by Config1, the portal and apps with their
        // own decorations. Hyalo owns the material presets and the button geometry.
        let mut windows = serde_json::Map::new();
        if let Some(settings) = st.settings(registry::APPEARANCE).filter(|_| {
            ["window-background", "reduce-transparency"]
                .into_iter()
                .all(|key| st.has(registry::APPEARANCE, key))
        }) {
            windows.insert(
                "background".into(),
                json!({
                    "level": settings.string("window-background").as_str(),
                    "reduce_transparency": settings.boolean("reduce-transparency"),
                }),
            );
        }
        if let Some(settings) = st
            .settings(registry::WM)
            .filter(|_| st.has(registry::WM, "button-layout"))
        {
            let (side, buttons) = registry::parse_button_layout(&settings.string("button-layout"));
            windows.insert("controls".into(), json!({"side": side, "buttons": buttons}));
        }
        if let Some(settings) = st
            .settings(INTERFACE)
            .filter(|_| st.has(INTERFACE, "font-name"))
            && let Some((family, _, _)) = registry::font_parts(&settings.string("font-name"))
        {
            windows.insert("title_bar".into(), json!({"font": family}));
        }
        Self {
            gtk,
            night,
            windows: (!windows.is_empty()).then_some(Json::Object(windows)),
            animations: st
                .settings(INTERFACE)
                .filter(|_| st.has(INTERFACE, "enable-animations"))
                .map(|s| s.boolean("enable-animations")),
            wallpaper,
            rotation: registry::wallpaper::rotation(&registry::read_wallpaper(st)),
        }
    }
}

/// Stable files keep unrelated settings and comments. A no-op does not touch the inode.
fn write_ini(path: &Path, entries: &[(&str, String)]) -> Result<(), String> {
    let kf = glib::KeyFile::new();
    if path.exists() {
        kf.load_from_file(path, glib::KeyFileFlags::KEEP_COMMENTS)
            .map_err(|e| format!("{}: {e}", path.display()))?;
    }
    let mut changed = false;
    for (key, value) in entries {
        if kf.string("Settings", key).ok().as_deref() != Some(value.as_str()) {
            kf.set_string("Settings", key, value);
            changed = true;
        }
    }
    if !changed {
        return Ok(());
    }
    let parent = path.parent().ok_or("settings.ini has no parent")?;
    std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    // GLib's replace operation writes aside and renames; readers never see half an INI.
    gio::File::for_path(path)
        .replace_contents(
            kf.to_data().as_bytes(),
            None,
            false,
            gio::FileCreateFlags::REPLACE_DESTINATION,
            gio::Cancellable::NONE,
        )
        .map_err(|e| e.to_string())?;
    Ok(())
}
fn gtk_ini(g: Gtk) -> Result<(), String> {
    let entries = [
        ("gtk-theme-name", g.theme),
        (
            "gtk-application-prefer-dark-theme",
            if g.dark { "1" } else { "0" }.into(),
        ),
        ("gtk-icon-theme-name", g.icons),
        ("gtk-font-name", g.font),
        ("gtk-cursor-theme-name", g.cursor),
        ("gtk-cursor-theme-size", g.size.to_string()),
    ];
    for toolkit in ["gtk-3.0", "gtk-4.0"] {
        write_ini(
            &glib::user_config_dir().join(toolkit).join("settings.ini"),
            &entries,
        )?;
    }
    Ok(())
}

const XCURSOR_MANAGED: &str = "# Managed by nidara-sessiond\n[Icon Theme]\nInherits=";

const XCURSOR_LEGACY: &str = "[Icon Theme]\nName=Default\nComment=Default Cursor Theme\nInherits=";

fn cursor_theme_value(theme: &str) -> bool {
    !theme.is_empty() && theme.trim() == theme && !theme.contains(['\n', '\r', '\0', ';', ','])
}

/// Mirror the theme libXcursor loads by default. Existing files are ours only if the
/// whole file matches the daemon or legacy shell output. Local additions preserve it.
fn xcursor_default(path: &Path, theme: &str) -> Result<(), String> {
    use std::{
        fs,
        io::{ErrorKind, Write},
    };

    if theme == "default" {
        return Ok(());
    }
    if !cursor_theme_value(theme) {
        return Err(format!("invalid Xcursor inheritance theme {theme:?}"));
    }
    let contents = format!("{XCURSOR_MANAGED}{theme}\n");
    let file = gio::File::for_path(path);
    match fs::symlink_metadata(path) {
        Ok(meta) if !meta.is_file() || meta.len() > 4096 => return Ok(()),
        Ok(_) => {
            let (old, etag) = file
                .load_contents(gio::Cancellable::NONE)
                .map_err(|e| e.to_string())?;
            let owned_theme = std::str::from_utf8(&old)
                .ok()
                .and_then(|old| {
                    old.strip_prefix(XCURSOR_MANAGED)
                        .or_else(|| old.strip_prefix(XCURSOR_LEGACY))?
                        .strip_suffix('\n')
                })
                .filter(|value| cursor_theme_value(value));
            if owned_theme.is_some_and(|old| old != theme) {
                let etag = etag.as_deref().ok_or("missing Xcursor file etag")?;
                file.replace_contents(
                    contents.as_bytes(),
                    Some(etag),
                    false,
                    gio::FileCreateFlags::REPLACE_DESTINATION,
                    gio::Cancellable::NONE,
                )
                .map_err(|e| e.to_string())?;
            }
            return Ok(());
        }
        Err(e) if e.kind() == ErrorKind::NotFound => {}
        Err(e) => return Err(e.to_string()),
    }

    let parent = path.parent().ok_or("Xcursor default file has no parent")?;
    fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    let temp = parent.join(format!(".index.theme.{}", glib::uuid_string_random()));
    let mut pending = fs::File::create_new(&temp).map_err(|e| e.to_string())?;
    let result = (|| {
        pending.write_all(contents.as_bytes())?;
        pending.sync_all()?;
        // A simultaneous writer wins the initial filename without ever seeing partial contents.
        match fs::hard_link(&temp, path) {
            Err(e) if e.kind() == ErrorKind::AlreadyExists => Ok(()),
            result => result,
        }
    })();
    let _ = fs::remove_file(&temp);
    result.map_err(|e| e.to_string())
}

fn socket() -> Option<PathBuf> {
    std::env::var_os("HYALO_SOCKET")
        .map(PathBuf::from)
        .or_else(|| {
            let display = std::env::var("WAYLAND_DISPLAY").ok()?;
            let runtime = std::env::var_os("XDG_RUNTIME_DIR")?;
            let display = Path::new(&display).file_name()?.to_str()?;
            Some(PathBuf::from(runtime).join(format!("nidara-hyalo.{display}.sock")))
        })
}
async fn request(path: &Path, value: Json) -> Result<(), String> {
    tokio::time::timeout(DEADLINE, async {
        let mut stream = UnixStream::connect(path).await.map_err(|e| e.to_string())?;
        stream
            .write_all(format!("{value}\n").as_bytes())
            .await
            .map_err(|e| e.to_string())?;
        let mut line = String::new();
        // A bounded response: never accumulate an unbounded line from a broken peer.
        use tokio::io::AsyncReadExt;
        BufReader::new(stream.take(64 * 1024))
            .read_line(&mut line)
            .await
            .map_err(|e| e.to_string())?;
        let reply: Json = serde_json::from_str(&line).map_err(|e| e.to_string())?;
        if let Some(e) = reply.get("error") {
            return Err(e.to_string());
        }
        if reply.get("ok").is_none() {
            return Err("Hyalo reply has no ok".into());
        }
        Ok(())
    })
    .await
    .map_err(|_| "Hyalo request timed out".to_owned())?
}
/// On Hyalo the compositor draws the wallpaper and is told of it (#1044); on the frozen
/// Hyprland session a separate program still does.
async fn wallpaper(w: Wallpaper) -> Result<(), String> {
    if let Some(hyalo) = socket().filter(|p| p.exists()) {
        let mut asked = json!({"request":"wallpaper", "path":w.path, "transition":w.transition,
            "fit":w.fit, "color":w.color});
        if let Some(monitors) = w.monitors {
            asked["monitors"] = monitors;
        }
        return request(&hyalo, asked).await;
    }
    let (path, transition) = (w.path, w.transition);
    if path.is_empty() {
        // The frozen Hyprland session's program shows a picture or nothing.
        return Ok(());
    }
    // No shell: a path, including whitespace or metacharacters, stays a single argument.
    let mut command = tokio::process::Command::new("awww");
    command
        .args(["img", &path, "--transition-type", &transition])
        .kill_on_drop(true);
    let output = tokio::time::timeout(DEADLINE, command.output())
        .await
        .map_err(|_| "awww timed out".to_owned())?
        .map_err(|e| e.to_string())?;
    if !output.status.success() {
        return Err(format!(
            "awww {}: {}",
            output.status,
            String::from_utf8_lossy(&output.stderr).trim()
        ));
    }
    Ok(())
}

/// A lane owns only its last successful value. Rapid updates replace pending work, and
/// failed values stay pending. Idle workers sleep on changes (no polling of settings).
async fn lane<T, F, Fut>(
    name: &str,
    mut rx: watch::Receiver<Snapshot>,
    mut reset: watch::Receiver<u64>,
    project: fn(&Snapshot) -> Option<T>,
    apply: F,
) where
    T: Clone + PartialEq + Send,
    F: Fn(T) -> Fut,
    Fut: Future<Output = Result<(), String>>,
{
    let mut applied = None;
    let mut last_error = None;
    loop {
        let desired = project(&rx.borrow_and_update());
        let mut failed = false;
        if desired != applied {
            if let Some(value) = desired.as_ref() {
                match apply(value.clone()).await {
                    Ok(()) => {
                        applied = desired;
                        last_error = None;
                    }
                    Err(e) => {
                        if last_error.as_ref() != Some(&e) {
                            eprintln!("[followers] {name}: {e}");
                        }
                        last_error = Some(e);
                        failed = true;
                    }
                }
            } else {
                applied = None;
            }
        }
        tokio::select! {
            r = rx.changed() => if r.is_err() { return; },
            r = reset.changed() => { if r.is_err() { return; } applied = None; },
            _ = tokio::time::sleep(RETRY), if failed => {},
        }
    }
}

fn minutes(time: &str) -> Option<i32> {
    if registry::valid_time(time).is_err() {
        return None;
    }
    let (h, m) = time.split_once(':')?;
    Some(h.parse::<i32>().ok()? * 60 + m.parse::<i32>().ok()?)
}
fn in_schedule(from: &str, to: &str, now: i32) -> Option<bool> {
    let (from, to) = (minutes(from)?, minutes(to)?);
    Some(if from > to {
        now >= from || now < to
    } else {
        now >= from && now < to
    })
}
/// Remember the schedule's position, not the last manual enabled value. Startup and
/// schedule edits apply once; subsequent clock checks write only on an inside/outside
/// transition. Manual toggles and temperature changes never reset this state.
#[derive(Default)]
struct Schedule {
    config: Option<(bool, String, String)>,
    inside: Option<bool>,
}
impl Schedule {
    fn decision(&mut self, night: &Night, now: i32) -> Option<bool> {
        let config = (night.schedule, night.from.clone(), night.to.clone());
        let edited = self.config.as_ref() != Some(&config);
        self.config = Some(config);
        if !night.schedule {
            self.inside = None;
            return None;
        }
        let Some(inside) = in_schedule(&night.from, &night.to, now) else {
            self.inside = None;
            return None;
        };
        let crossed = self.inside != Some(inside);
        self.inside = Some(inside);
        (edited || crossed).then_some(inside)
    }
}
async fn schedule(store: Handle, mut rx: watch::Receiver<Snapshot>) {
    let mut state = Schedule::default();
    let mut tick = tokio::time::interval(Duration::from_secs(60));
    loop {
        // Read authoritative homes on GLib, including when a manual toggle wakes us.
        // Schedule::decision ignores it until the next boundary or schedule edit.
        rx.borrow_and_update();
        state = check_schedule(&store, state).await;
        tokio::select! {
            r = rx.changed() => if r.is_err() { return; },
            _ = tick.tick() => {},
        }
    }
}
async fn check_schedule(store: &Handle, mut state: Schedule) -> Schedule {
    // Read and decide on the GLib thread: a schedule disabled meanwhile cannot be applied
    // from an older snapshot. The resulting enabled change follows the ordinary home path.
    store
        .call(move |st| {
            let Some(n) = Snapshot::read(st).night else {
                return Schedule::default();
            };
            let Ok(now) = glib::DateTime::now_local() else {
                return state;
            };
            if let Some(enabled) = state.decision(&n, now.hour() * 60 + now.minute())
                && n.enabled != enabled
                && let Err(e) = st.settings(NIGHT).unwrap().set_boolean("enabled", enabled)
            {
                eprintln!("[followers] night-light schedule: {e}");
                // A failed boundary write is still pending; retry at the next check.
                return Schedule::default();
            }
            state
        })
        .await
}

/// When the wallpaper next rotates (#1146): a whole interval after the rotation was turned on,
/// changed or found at start, and after each change it makes. A change of anything else (the
/// wallpaper it just set among them) leaves the count alone.
#[derive(Debug, Default)]
struct Rotation {
    running: Option<((PathBuf, u64), tokio::time::Instant)>,
}
impl Rotation {
    fn update(&mut self, wanted: Option<(PathBuf, u64)>, now: tokio::time::Instant) {
        self.running = match (self.running.take(), wanted) {
            (Some((was, due)), Some(wanted)) if was == wanted => Some((was, due)),
            (_, Some(wanted)) => {
                let due = now + Duration::from_secs(wanted.1 * 60);
                Some((wanted, due))
            }
            (_, None) => None,
        };
    }
    fn due(&self) -> Option<tokio::time::Instant> {
        self.running.as_ref().map(|(_, due)| *due)
    }
    /// It has rotated at `now`: the folder to take the next picture from, the count started
    /// again.
    fn fired(&mut self, now: tokio::time::Instant) -> Option<PathBuf> {
        let ((folder, minutes), due) = self.running.as_mut()?;
        *due = now + Duration::from_secs(*minutes * 60);
        Some(folder.clone())
    }
}
async fn rotation(store: Handle, mut rx: watch::Receiver<Snapshot>) {
    let mut state = Rotation::default();
    loop {
        let wanted = rx.borrow_and_update().rotation.clone();
        state.update(wanted, tokio::time::Instant::now());
        let due = state.due();
        tokio::select! {
            r = rx.changed() => if r.is_err() { return; },
            _ = async {
                match due {
                    Some(due) => tokio::time::sleep_until(due).await,
                    None => std::future::pending().await,
                }
            } => {
                if let Some(folder) = state.fired(tokio::time::Instant::now()) {
                    rotate(&store, folder).await;
                }
            }
        }
    }
}
/// The next picture of `folder` becomes the wallpaper, as any other change of it: with its
/// transition, announced, and saved.
async fn rotate(store: &Handle, folder: PathBuf) {
    // A folder on a slow disk is read off the GLib thread.
    let list = folder.clone();
    let pictures = tokio::task::spawn_blocking(move || registry::wallpaper::pictures(&list))
        .await
        .unwrap_or_default();
    let done = store
        .call(move |st| {
            let current = registry::read_wallpaper(st)["path"]
                .as_str()
                .unwrap_or_default()
                .to_owned();
            let next = registry::wallpaper::next_picture(&pictures, Path::new(&current))?;
            Some(registry::set(
                st,
                "wallpaper.current",
                &next.to_string_lossy(),
                registry::Door::Ordinary,
            ))
        })
        .await;
    if let Some(Err(e)) = done {
        eprintln!(
            "[followers] wallpaper rotation in {}: {e:?}",
            folder.display()
        );
    }
}

/// Reconnect after a compositor restart and restate runtime effects. Output hotplug also
/// reapplies output-dependent effects. Hyalo also emits outputs_changed on ordinary
/// config reloads. Cursor and window preferences only need to be restated on reconnect.
async fn events(path: PathBuf, reset: watch::Sender<u64>, connection_reset: watch::Sender<u64>) {
    loop {
        if let Ok(mut stream) = UnixStream::connect(&path).await
            && stream
                .write_all(b"{\"request\":\"event_stream\"}\n")
                .await
                .is_ok()
        {
            connection_reset.send_modify(|n| *n += 1);
            reset.send_modify(|n| *n += 1);
            let mut lines = BufReader::new(stream).lines();
            while let Ok(Some(line)) = lines.next_line().await {
                if serde_json::from_str::<Json>(&line)
                    .ok()
                    .is_some_and(|v| v["event"] == "outputs_changed")
                {
                    reset.send_modify(|n| *n += 1);
                }
            }
        }
        tokio::time::sleep(RETRY).await;
    }
}

pub(super) fn start(store: Handle, changes: Arc<Changes>) {
    let rx = changes.followers.subscribe();
    // This sender is retained by the GTK worker even without Hyalo, so reset.changed()
    // remains pending instead of spinning on a closed channel.
    let (reset, reset_rx) = watch::channel(0);
    let (connection_reset, connection_reset_rx) = watch::channel(0);
    let keep = reset.clone();
    tokio::spawn(lane(
        "gtk-settings",
        rx.clone(),
        reset_rx.clone(),
        |s| s.gtk.clone(),
        move |g| {
            let _keep = keep.clone();
            async move {
                tokio::task::spawn_blocking(move || gtk_ini(g))
                    .await
                    .map_err(|e| e.to_string())?
            }
        },
    ));
    tokio::spawn(lane(
        "xcursor-default",
        rx.clone(),
        reset_rx.clone(),
        |s| s.gtk.as_ref().map(|g| g.cursor.clone()),
        |theme| async move {
            tokio::task::spawn_blocking(move || {
                let path = glib::home_dir().join(".local/share/icons/default/index.theme");
                xcursor_default(&path, &theme).map_err(|e| format!("{}: {e}", path.display()))
            })
            .await
            .map_err(|e| e.to_string())?
        },
    ));
    tokio::spawn(schedule(store.clone(), rx.clone()));
    tokio::spawn(rotation(store, rx.clone()));
    if let Some(path) = socket() {
        let p = path.clone();
        tokio::spawn(lane(
            "cursor",
            rx.clone(),
            connection_reset_rx.clone(),
            |s| s.gtk.as_ref().map(|g| (g.cursor.clone(), g.size)),
            move |(theme, size)| {
                let p = p.clone();
                async move {
                    request(&p, json!({"request":"settings", "patch":{"cursor":{"theme":theme,"size":size}}})).await
                }
            },
        ));
        let p = path.clone();
        tokio::spawn(lane(
            "window-preferences",
            rx.clone(),
            connection_reset_rx,
            |s| s.windows.clone(),
            move |windows| {
                let p = p.clone();
                async move {
                    request(
                        &p,
                        json!({"request":"settings","patch":{"windows":windows}}),
                    )
                    .await
                }
            },
        ));
        let p = path.clone();
        tokio::spawn(lane(
            "reduce-motion",
            rx.clone(),
            reset_rx.clone(),
            |s| s.animations,
            move |enabled| {
                let p = p.clone();
                async move {
                    // Restoring motion removes our override: lower/user layers decide,
                    // never force true. Hyalo's no-op merge prevents reload feedback.
                    let enabled = if enabled { Json::Null } else { json!(false) };
                    request(
                        &p,
                        json!({"request":"settings", "patch":{"animations":{"enabled":enabled}}}),
                    )
                    .await
                }
            },
        ));
        let p = path.clone();
        tokio::spawn(lane(
            "night-light",
            rx.clone(),
            reset_rx.clone(),
            |s| {
                s.night.as_ref().map(|n| {
                    if n.enabled {
                        Some(n.temperature.clamp(2700, 6500))
                    } else {
                        None
                    }
                })
            },
            move |temperature| {
                let p = p.clone();
                async move {
                    request(
                        &p,
                        json!({"request":"night_light", "temperature":temperature}),
                    )
                    .await
                }
            },
        ));
        tokio::spawn(events(path, reset, connection_reset));
    }
    // Never run a live-session wallpaper client from a bus-only daemon/test.
    if std::env::var_os("WAYLAND_DISPLAY").is_some() {
        tokio::spawn(lane(
            "wallpaper",
            rx,
            reset_rx,
            |s| s.wallpaper.clone(),
            wallpaper,
        ));
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_rotation_counts_a_whole_interval_from_each_start_and_change() {
        use super::Rotation;
        use std::time::Duration;
        let t0 = tokio::time::Instant::now();
        let minute = Duration::from_secs(60);
        let folder = || std::path::PathBuf::from("/f");
        let mut r = Rotation::default();
        assert_eq!(r.due(), None, "off");
        r.update(Some((folder(), 5)), t0);
        assert_eq!(r.due(), Some(t0 + 5 * minute));
        // The wallpaper it sets, or anything else, leaves the count alone.
        r.update(Some((folder(), 5)), t0 + minute);
        assert_eq!(r.due(), Some(t0 + 5 * minute));
        // It rotates, and counts again.
        assert_eq!(r.fired(t0 + 5 * minute), Some(folder()));
        assert_eq!(r.due(), Some(t0 + 10 * minute));
        // Another interval or folder starts it again.
        r.update(Some((folder(), 2)), t0 + 6 * minute);
        assert_eq!(r.due(), Some(t0 + 8 * minute));
        r.update(Some(("/g".into(), 2)), t0 + 7 * minute);
        assert_eq!(r.due(), Some(t0 + 9 * minute));
        // Off, nothing is due and nothing fires.
        r.update(None, t0 + 8 * minute);
        assert_eq!((r.due(), r.fired(t0 + 9 * minute)), (None, None));
    }

    use super::*;
    #[test]
    fn default_cursor_theme_does_not_need_a_file_path() {
        xcursor_default(Path::new(""), "default").unwrap();
    }

    #[tokio::test]
    async fn output_notifications_do_not_reset_the_persisted_cursor() {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../target")
            .join(format!("cursor-events-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("hyalo.sock");
        let listener = tokio::net::UnixListener::bind(&path).unwrap();
        let (reset, mut effects) = watch::channel(0);
        let (connection_reset, mut cursor) = watch::channel(0);
        let task = tokio::spawn(events(path, reset, connection_reset));
        let (stream, _) = listener.accept().await.unwrap();
        let mut stream = BufReader::new(stream);
        let mut line = String::new();
        stream.read_line(&mut line).await.unwrap();
        assert_eq!(
            serde_json::from_str::<Json>(&line).unwrap()["request"],
            "event_stream"
        );
        effects.changed().await.unwrap();
        cursor.changed().await.unwrap();
        effects.borrow_and_update();
        cursor.borrow_and_update();
        stream
            .get_mut()
            .write_all(b"{\"event\":\"outputs_changed\",\"outputs\":[]}\n")
            .await
            .unwrap();
        tokio::time::timeout(Duration::from_secs(2), effects.changed())
            .await
            .unwrap()
            .unwrap();
        assert!(
            !cursor.has_changed().unwrap(),
            "a config reload must not reapply the cursor home"
        );
        task.abort();
        let _ = task.await;
        drop(stream);
        drop(listener);
        std::fs::remove_dir_all(dir).unwrap();
    }

    fn night() -> Night {
        Night {
            enabled: false,
            temperature: 4000,
            schedule: true,
            from: "20:00".into(),
            to: "07:00".into(),
        }
    }

    #[test]
    fn manual_toggle_survives_clock_ticks_until_the_next_boundary() {
        let mut state = Schedule::default();
        let mut n = night();
        assert_eq!(
            state.decision(&n, 21 * 60),
            Some(true),
            "startup applies once"
        );
        n.enabled = true;
        assert_eq!(
            state.decision(&n, 21 * 60),
            None,
            "own enabled notification is not an edit"
        );
        n.enabled = false; // The user's override inside the active window.
        for now in [21 * 60 + 1, 23 * 60, 0, 6 * 60 + 59] {
            assert_eq!(
                state.decision(&n, now),
                None,
                "manual off must survive a clock tick at {now}"
            );
        }
        assert_eq!(
            state.decision(&n, 7 * 60),
            Some(false),
            "leaving the window applies off"
        );
        assert_eq!(state.decision(&n, 7 * 60 + 1), None);
        assert_eq!(
            state.decision(&n, 20 * 60),
            Some(true),
            "the next start re-enables after manual off"
        );
        n.enabled = true;
        assert_eq!(state.decision(&n, 20 * 60 + 1), None);
        assert_eq!(
            state.decision(&n, 7 * 60),
            Some(false),
            "the next end switches off again"
        );
        n.enabled = true; // The inverse override, outside the active window.
        assert_eq!(
            state.decision(&n, 8 * 60),
            None,
            "manual on also survives ticks"
        );
    }

    #[test]
    fn schedule_edits_apply_once_even_without_crossing_a_boundary() {
        let mut state = Schedule::default();
        let mut n = night();
        assert_eq!(state.decision(&n, 22 * 60), Some(true));
        n.enabled = false;
        n.temperature = 4500;
        assert_eq!(
            state.decision(&n, 22 * 60 + 1),
            None,
            "temperature is not a schedule edit"
        );
        n.from = "21:00".into();
        assert_eq!(
            state.decision(&n, 22 * 60 + 1),
            Some(true),
            "editing from reapplies current position"
        );
        n.to = "08:00".into();
        assert_eq!(
            state.decision(&n, 22 * 60 + 1),
            Some(true),
            "editing to reapplies current position"
        );
        n.schedule = false;
        assert_eq!(
            state.decision(&n, 22 * 60 + 1),
            None,
            "disabling the schedule preserves manual state"
        );
        n.schedule = true;
        assert_eq!(
            state.decision(&n, 22 * 60 + 1),
            Some(true),
            "enabling applies once"
        );
        assert_eq!(state.decision(&n, 22 * 60 + 2), None);
        n.from = "invalid".into();
        assert_eq!(state.decision(&n, 22 * 60 + 3), None);
        n.from = "21:00".into();
        assert_eq!(
            state.decision(&n, 22 * 60 + 3),
            Some(true),
            "repairing the schedule applies it"
        );
    }

    #[test]
    fn schedule_boundaries_overnight_and_equal() {
        for (from, to, now, expected) in [
            ("20:00", "07:00", 1200, true),
            ("20:00", "07:00", 419, true),
            ("20:00", "07:00", 420, false),
            ("20:00", "07:00", 1199, false),
            ("08:00", "17:00", 480, true),
            ("08:00", "17:00", 1020, false),
            ("08:00", "08:00", 480, false),
        ] {
            assert_eq!(in_schedule(from, to, now), Some(expected));
        }
        assert_eq!(in_schedule("8pm", "07:00", 0), None);
    }
}
