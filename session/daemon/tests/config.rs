// SPDX-License-Identifier: GPL-3.0-or-later
//! `org.nidara.Config1` end to end: the real daemon (`--config`) on a private bus, with
//! GSettings on the keyfile backend in a directory of the test's own (nothing of the user's
//! is read or written) and the schemas compiled from this checkout and the system's GNOME
//! ones. A client follows the protocol (subscribe to `Updated`, then `Snapshot`) and checks
//! the trust gate, the canonical answers, the errors, and that a change made by ANOTHER
//! writer is announced.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::Duration;
use zbus::zvariant::{OwnedValue, Value};

/// The gates in `org.nidara.ai` Config1 serves (#1103 8k).
const GATES: [&str; 6] = [
    "ai.allowConfigWrite",
    "ai.allowScreenshot",
    "ai.allowWindowClose",
    "ai.allowComputerUse",
    "ai.allowComputerControl",
    "ai.allowMcp",
];
struct Env {
    dir: PathBuf,
    bus: Child,
    daemon: Option<Child>,
    address: String,
}
impl Drop for Env {
    fn drop(&mut self) {
        if let Some(d) = &mut self.daemon {
            let _ = d.kill();
            let _ = d.wait();
        }
        let _ = self.bus.kill();
        let _ = self.bus.wait();
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// `without`: a key taken out of the system's interface schema, as an older GNOME lacks it.
fn setup_without(without: Option<&str>) -> Env {
    static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let dir =
        Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("config-{}-{n}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let schemas = dir.join("schemas");
    std::fs::create_dir_all(&schemas).unwrap();
    std::fs::copy(
        root().join("config/gsettings/org.nidara.gschema.xml"),
        schemas.join("org.nidara.gschema.xml"),
    )
    .unwrap();
    for f in [
        "org.gnome.desktop.enums.xml",
        "org.gnome.desktop.interface.gschema.xml",
        "org.gnome.desktop.wm.preferences.gschema.xml",
        "org.gnome.desktop.background.gschema.xml",
    ] {
        std::fs::copy(
            Path::new("/usr/share/glib-2.0/schemas").join(f),
            schemas.join(f),
        )
        .unwrap_or_else(|e| panic!("{f} (gsettings-desktop-schemas): {e}"));
    }
    if let Some(key) = without {
        let path = schemas.join("org.gnome.desktop.interface.gschema.xml");
        let xml = std::fs::read_to_string(&path).unwrap();
        if let Some(start) = xml.find(&format!("<key name=\"{key}\"")) {
            let end = start + xml[start..].find("</key>").unwrap() + "</key>".len();
            std::fs::write(&path, format!("{}{}", &xml[..start], &xml[end..])).unwrap();
        }
    }
    let ok = Command::new("glib-compile-schemas")
        .arg(&schemas)
        .status()
        .unwrap();
    assert!(ok.success(), "glib-compile-schemas");
    for d in ["config/nidara", "data", "state", "cache"] {
        std::fs::create_dir_all(dir.join(d)).unwrap();
    }
    let socket = dir.join("bus");
    let address = format!("unix:path={}", socket.display());
    let bus = Command::new("dbus-daemon")
        .args([
            "--session",
            "--nofork",
            "--nopidfile",
            &format!("--address={address}"),
        ])
        .stdout(Stdio::null())
        .spawn()
        .expect("dbus-daemon");
    for _ in 0..200 {
        if socket.exists() {
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    Env {
        dir,
        bus,
        daemon: None,
        address,
    }
}

fn setup() -> Env {
    let env = setup_without(None);
    // An agent writes only with both gates granted; every gate starts off (F7).
    env.gsettings_set("org.nidara.ai", "allow-computer-control", "true");
    env.gsettings_set("org.nidara.ai", "allow-config-write", "true");
    env
}

impl Env {
    fn vars(&self, cmd: &mut Command) {
        cmd.env_clear()
            .env("PATH", std::env::var("PATH").unwrap_or_default())
            .env("DBUS_SESSION_BUS_ADDRESS", &self.address)
            // The host's system services (power-profiles-daemon) never leak into a test.
            .env("DBUS_SYSTEM_BUS_ADDRESS", &self.address)
            .env("HYALO_SOCKET", self.dir.join("hyalo.sock"))
            .env("GSETTINGS_BACKEND", "keyfile")
            .env("GIO_USE_VFS", "local")
            .env("GSETTINGS_SCHEMA_DIR", self.dir.join("schemas"))
            .env("HOME", &self.dir)
            .env("XDG_CONFIG_HOME", self.dir.join("config"))
            .env("XDG_DATA_HOME", self.dir.join("data"))
            .env("XDG_STATE_HOME", self.dir.join("state"))
            .env("XDG_CACHE_HOME", self.dir.join("cache"));
    }
    fn daemon_command(&self) -> Command {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_nidara-sessiond"));
        cmd.arg("--config");
        self.vars(&mut cmd);
        cmd
    }
    fn start(&mut self) {
        self.daemon = Some(self.daemon_command().spawn().expect("nidara-sessiond"));
    }
    /// Another writer: the gsettings tool on the same keyfile.
    fn gsettings_set(&self, schema: &str, key: &str, value: &str) {
        let mut cmd = Command::new("gsettings");
        cmd.args(["set", schema, key, value]);
        self.vars(&mut cmd);
        assert!(
            cmd.status().unwrap().success(),
            "gsettings set {schema} {key}"
        );
    }
}

async fn connect(address: &str) -> zbus::Connection {
    zbus::connection::Builder::address(address)
        .unwrap()
        .build()
        .await
        .unwrap()
}

async fn wait_for_config(conn: &zbus::Connection) {
    let dbus = zbus::fdo::DBusProxy::new(conn).await.unwrap();
    for _ in 0..500 {
        if dbus
            .name_has_owner("org.nidara.Config".try_into().unwrap())
            .await
            .unwrap()
        {
            return;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    panic!("the daemon never took org.nidara.Config");
}

/// Waits until the daemon's snapshot shows `key` at `value`. A write by another process
/// reaches the daemon asynchronously, through dconf's change notification.
async fn wait_for_value(conn: &zbus::Connection, key: &str, value: serde_json::Value) {
    for _ in 0..500 {
        let (_, _, raw): (u64, u64, String) = call(conn, "Snapshot", &()).await.unwrap();
        let schema: serde_json::Value = serde_json::from_str(&raw).unwrap();
        if schema["keys"][key]["value"] == value {
            return;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    panic!("the daemon never reported {key} = {value}");
}

async fn call<R: serde::de::DeserializeOwned + zbus::zvariant::Type>(
    conn: &zbus::Connection,
    method: &str,
    body: &(impl serde::Serialize + zbus::zvariant::DynamicType),
) -> zbus::Result<R> {
    conn.call_method(
        Some("org.nidara.Config"),
        "/org/nidara/Config",
        Some("org.nidara.Config1"),
        method,
        body,
    )
    .await?
    .body()
    .deserialize()
}

fn error_name(e: zbus::Error) -> String {
    match e {
        zbus::Error::MethodError(name, _, _) => name.to_string(),
        other => format!("{other}"),
    }
}

type Updated = (u64, u64, HashMap<String, OwnedValue>);

#[tokio::test(flavor = "multi_thread")]
async fn anyone_can_stop_control_but_neither_write_path_can_grant_it() {
    let mut env = setup();
    env.gsettings_set("org.nidara.ai", "allow-computer-use", "true");
    env.start();
    let conn = connect(&env.address).await;
    wait_for_config(&conn).await;
    // The test client is external even if both ordinary gates are open. Check the
    // legacy string spelling as well as a native boolean.
    for gate in GATES {
        let denied = call::<()>(&conn, "Set", &(gate, Value::from("YES")))
            .await
            .unwrap_err();
        assert_eq!(error_name(denied), "org.nidara.Config1.Error.AccessDenied");
    }
    for _ in 0..2 {
        call::<()>(&conn, "RevokeComputerControl", &())
            .await
            .unwrap();
        let state: HashMap<String, OwnedValue> = call(
            &conn,
            "Get",
            &(vec![
                "ai.allowComputerUse",
                "ai.allowComputerControl",
                "ai.allowConfigWrite",
            ],),
        )
        .await
        .unwrap();
        assert!(!bool::try_from(state["ai.allowComputerControl"].clone()).unwrap());
        assert!(bool::try_from(state["ai.allowComputerUse"].clone()).unwrap());
        assert!(bool::try_from(state["ai.allowConfigWrite"].clone()).unwrap());
    }
    let denied = call::<(u64, OwnedValue)>(
        &conn,
        "Apply",
        &("ai.allowComputerControl", Value::from(true)),
    )
    .await
    .unwrap_err();
    assert_eq!(error_name(denied), "org.nidara.Config1.Error.AccessDenied");
}

#[tokio::test(flavor = "multi_thread")]
async fn config1_snapshot_apply_gate_and_other_writers() {
    let mut env = setup();
    // Both gates are closed here, so an external writer is refused.
    env.gsettings_set("org.nidara.ai", "allow-computer-control", "false");
    env.gsettings_set("org.nidara.ai", "allow-config-write", "false");
    env.start();
    let conn = connect(&env.address).await;
    wait_for_config(&conn).await;

    // Subscribe first, then the snapshot (PHASE1.md [A3]).
    let proxy = zbus::Proxy::new(
        &conn,
        "org.nidara.Config",
        "/org/nidara/Config",
        "org.nidara.Config1",
    )
    .await
    .unwrap();
    let mut updated = proxy.receive_signal("Updated").await.unwrap();
    let (epoch, revision, schema): (u64, u64, String) = call(&conn, "Snapshot", &()).await.unwrap();
    assert!(epoch > 0);
    assert_eq!(revision, 0, "nothing has changed yet");
    let schema: serde_json::Value = serde_json::from_str(&schema).unwrap();
    assert_eq!(schema["schemaVersion"], 1);
    let dark = &schema["keys"]["appearance.darkMode"];
    assert_eq!(dark["value"], false);
    assert_eq!(dark["ui"]["i18n"], "settings.appearance.dark-mode");
    assert!(
        dark["ui"]["title"].is_null(),
        "labels are the client's, from its catalogue"
    );
    // What agents may do: read by everyone, written only by the installed native Settings.
    for gate in GATES {
        let entry = &schema["keys"][gate];
        assert_eq!(entry["writable"], false, "{gate}");
        assert_eq!(entry["settingsOnly"], true, "{gate}");
        assert_eq!(entry["ui"]["control"], "toggle", "{gate}");
    }
    assert_eq!(schema["keys"]["ai.allowComputerControl"]["value"], false);
    assert_eq!(schema["keys"]["appearance.darkMode"]["settingsOnly"], false);
    assert_eq!(
        schema["keys"]["appearance.windowControls"]["value"],
        "right"
    );
    // The dock's preferences, with the TS shell's names and bounds.
    assert_eq!(schema["keys"]["dock.position"]["value"], "bottom");
    assert_eq!(schema["keys"]["dock.iconSize"]["value"], 64.);
    assert_eq!(schema["keys"]["dock.maxIconSize"]["max"], 128.);
    assert_eq!(schema["keys"]["dock.hideDelay"]["ui"]["control"], "slider");
    // The wallpaper beyond its picture (#1146).
    assert_eq!(
        schema["keys"]["wallpaper.fit"]["values"],
        serde_json::json!(["fill", "fit", "center", "color"])
    );
    assert_eq!(schema["keys"]["wallpaper.fit"]["value"], "fill");
    assert_eq!(schema["keys"]["wallpaper.color"]["value"], "#000000");
    // The colours offered, each a valid value with a name for a reader.
    let offered = schema["keys"]["wallpaper.color"]["ui"]["options"]
        .as_array()
        .unwrap();
    assert_eq!(offered.len(), 8);
    assert_eq!(offered[0]["value"], "#000000");
    assert_eq!(offered[0]["i18n"], "settings.wallpaper.color.black");
    assert!(offered.iter().all(|o| {
        let v = o["value"].as_str().unwrap();
        v.len() == 7 && v.starts_with('#') && v[1..].chars().all(|c| c.is_ascii_hexdigit())
    }));
    assert_eq!(
        schema["keys"]["wallpaper.perMonitor"]["ui"]["control"],
        "toggle"
    );
    assert_eq!(schema["keys"]["wallpaper.monitors"]["value"], "{}");
    assert_eq!(schema["keys"]["wallpaper.rotate"]["value"], false);
    assert_eq!(
        schema["keys"]["wallpaper.rotate"]["ui"]["control"],
        "toggle"
    );
    assert_eq!(schema["keys"]["wallpaper.rotateFolder"]["value"], "");
    assert_eq!(schema["keys"]["wallpaper.rotateMinutes"]["value"], 30.);
    assert_eq!(schema["keys"]["wallpaper.rotateMinutes"]["min"], 1.);
    assert_eq!(schema["keys"]["wallpaper.rotateMinutes"]["max"], 1440.);
    // The transitions Hyalo draws (#1146); a name it does not know reads as its fade.
    assert_eq!(
        schema["keys"]["wallpaper.transition"]["values"],
        serde_json::json!(["fade", "none", "grow", "wipe", "wave", "random"])
    );

    // An agent (not the native Settings), writes not allowed: Denied.
    let denied =
        call::<(u64, OwnedValue)>(&conn, "Apply", &("appearance.darkMode", Value::from(true)))
            .await;
    assert_eq!(
        error_name(denied.unwrap_err()),
        "org.nidara.Config1.Error.AccessDenied"
    );

    // A bus name is not executable identity. Spoofing SettingsNative grants nothing.
    conn.request_name("org.nidara.SettingsNative")
        .await
        .unwrap();
    let denied =
        call::<(u64, OwnedValue)>(&conn, "Apply", &("appearance.darkMode", Value::from(true)))
            .await;
    assert_eq!(
        error_name(denied.unwrap_err()),
        "org.nidara.Config1.Error.AccessDenied"
    );
    // The legacy specific gate alone is insufficient; control must also be granted.
    env.gsettings_set("org.nidara.ai", "allow-config-write", "true");
    let denied = call::<()>(&conn, "Set", &("appearance.darkMode", Value::from(true))).await;
    assert_eq!(
        error_name(denied.unwrap_err()),
        "org.nidara.Config1.Error.AccessDenied"
    );
    env.gsettings_set("org.nidara.ai", "allow-computer-control", "true");
    // The grant must be counted before the baseline is taken. A snapshot announces only the
    // changes heard before it reads the values, so the one that first shows the grant may not
    // count it yet; the next snapshot does.
    wait_for_value(&conn, "ai.allowComputerControl", serde_json::json!(true)).await;
    let (_, baseline, _): (u64, u64, String) = call(&conn, "Snapshot", &()).await.unwrap();
    let (rev, value): (u64, OwnedValue) =
        call(&conn, "Apply", &("appearance.darkMode", Value::from(true)))
            .await
            .unwrap();
    assert_eq!(rev, baseline + 1);
    assert!(bool::try_from(value).unwrap());
    // The signals of the permission changes, at or below the baseline, come first.
    use futures_util::StreamExt;
    let (e, r, values): Updated = loop {
        let signal = tokio::time::timeout(Duration::from_secs(5), updated.next())
            .await
            .unwrap()
            .unwrap();
        let update: Updated = signal.body().deserialize().unwrap();
        if update.1 > baseline {
            break update;
        }
    };
    assert_eq!((e, r), (epoch, baseline + 1));
    assert!(bool::try_from(values["appearance.darkMode"].clone()).unwrap());

    // A no-op, before unrelated external-file notifications can advance revision.
    let (same_rev, _): (u64, OwnedValue) =
        call(&conn, "Apply", &("appearance.darkMode", Value::from(true)))
            .await
            .unwrap();
    assert_eq!(same_rev, rev);

    // Canonical answers: whole kelvins; a file URI made a path.
    let (_, value): (u64, OwnedValue) = call(
        &conn,
        "Apply",
        &("nightlight.temperature", Value::from(4321.6)),
    )
    .await
    .unwrap();
    assert_eq!(f64::try_from(value).unwrap(), 4322.);
    let image = env.dir.join("a wall.png");
    std::fs::write(&image, b"x").unwrap();
    let uri = format!("file://{}", image.display()).replace(' ', "%20");
    let (_, value): (u64, OwnedValue) = call(
        &conn,
        "Apply",
        &("wallpaper.current", Value::from(uri.as_str())),
    )
    .await
    .unwrap();
    assert_eq!(
        String::try_from(value).unwrap(),
        image.display().to_string()
    );
    let file: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(env.dir.join("config/nidara/wallpaper")).unwrap(),
    )
    .unwrap();
    assert_eq!(file["path"], image.display().to_string());
    // How it fits and its colour sit beside it in the same file (#1146).
    for (key, value, field, kept) in [
        ("wallpaper.fit", "center", "fit", "center"),
        ("wallpaper.color", "#1E2F30", "color", "#1e2f30"),
    ] {
        let (_, value): (u64, OwnedValue) = call(&conn, "Apply", &(key, Value::from(value)))
            .await
            .unwrap();
        assert_eq!(String::try_from(value).unwrap(), kept);
        let file: serde_json::Value = serde_json::from_str(
            &std::fs::read_to_string(env.dir.join("config/nidara/wallpaper")).unwrap(),
        )
        .unwrap();
        assert_eq!(file[field], kept);
        assert_eq!(
            file["path"],
            image.display().to_string(),
            "the picture is kept"
        );
    }

    // A gate, even with every gate open: an agent allowed control would otherwise grant
    // itself the rest. Refused before anything is written.
    for gate in GATES {
        let denied = call::<(u64, OwnedValue)>(&conn, "Apply", &(gate, Value::from(true))).await;
        assert_eq!(
            error_name(denied.unwrap_err()),
            "org.nidara.Config1.Error.AccessDenied",
            "{gate}"
        );
    }
    // Off by default, and still off.
    let sight: HashMap<String, OwnedValue> = call(&conn, "Get", &(vec!["ai.allowComputerUse"],))
        .await
        .unwrap();
    assert!(!bool::try_from(sight["ai.allowComputerUse"].clone()).unwrap());

    // Errors: out of range, not in the enum, not a colour, a monitor's picture that is not one.
    for (key, value) in [
        ("nightlight.temperature", Value::from(100.)),
        ("appearance.windowBackground", Value::from("glass")),
        ("wallpaper.fit", Value::from("tile")),
        ("wallpaper.color", Value::from("red")),
        (
            "wallpaper.monitors",
            Value::from(r#"{"DEL 1":{"path":"/no/such.png"}}"#),
        ),
        ("wallpaper.monitors", Value::from("[]")),
        ("wallpaper.rotateMinutes", Value::from(0.)),
        ("wallpaper.rotateFolder", Value::from("/no/such/folder")),
    ] {
        let err = call::<(u64, OwnedValue)>(&conn, "Apply", &(key, value))
            .await
            .unwrap_err();
        assert_eq!(error_name(err), "org.nidara.Config1.Error.Invalid", "{key}");
    }

    let before: (u64, u64, String) = call(&conn, "Snapshot", &()).await.unwrap();

    // Another writer (gsettings, a script, the TypeScript shell): heard and announced.
    while tokio::time::timeout(Duration::from_millis(200), updated.next())
        .await
        .is_ok()
    {}
    env.gsettings_set(
        "org.gnome.desktop.wm.preferences",
        "button-layout",
        "close,minimize,maximize:",
    );
    let signal = tokio::time::timeout(Duration::from_secs(5), updated.next())
        .await
        .unwrap()
        .unwrap();
    let (_, r, values): Updated = signal.body().deserialize().unwrap();
    assert!(r > before.1);
    assert_eq!(
        String::try_from(values["appearance.windowControls"].clone()).unwrap(),
        "left"
    );
    // The wallpaper file, written by somebody else.
    std::fs::write(
        env.dir.join("config/nidara/wallpaper"),
        r#"{"path":"","transition":"wave"}"#,
    )
    .unwrap();
    let mut heard = None;
    for _ in 0..5 {
        let Ok(Some(signal)) = tokio::time::timeout(Duration::from_secs(5), updated.next()).await
        else {
            break;
        };
        let (_, _, values): Updated = signal.body().deserialize().unwrap();
        if let Some(v) = values.get("wallpaper.transition") {
            heard = Some(String::try_from(v.clone()).unwrap());
            break;
        }
    }
    assert_eq!(heard.as_deref(), Some("wave"));
    // A name of the frozen Hyprland session's program reads as the fade Hyalo draws for it.
    std::fs::write(
        env.dir.join("config/nidara/wallpaper"),
        r#"{"path":"","transition":"simple"}"#,
    )
    .unwrap();
    let mut heard = None;
    for _ in 0..5 {
        let Ok(Some(signal)) = tokio::time::timeout(Duration::from_secs(5), updated.next()).await
        else {
            break;
        };
        let (_, _, values): Updated = signal.body().deserialize().unwrap();
        if let Some(v) = values.get("wallpaper.transition") {
            heard = Some(String::try_from(v.clone()).unwrap());
            break;
        }
    }
    assert_eq!(heard.as_deref(), Some("fade"));
    // Revocation is effective on the same connection, even while it owns SettingsNative.
    env.gsettings_set("org.nidara.ai", "allow-computer-control", "false");
    let denied = call::<()>(&conn, "Set", &("appearance.darkMode", Value::from(false))).await;
    assert_eq!(
        error_name(denied.unwrap_err()),
        "org.nidara.Config1.Error.AccessDenied"
    );
    let values: HashMap<String, OwnedValue> = call(&conn, "Get", &(vec!["appearance.darkMode"],))
        .await
        .unwrap();
    assert!(bool::try_from(values["appearance.darkMode"].clone()).unwrap());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_second_server_leaves_the_name_alone() {
    let mut env = setup();
    let conn = connect(&env.address).await;
    // Somebody else (the TypeScript shell, in its session) already serves it.
    conn.request_name("org.nidara.Config").await.unwrap();
    env.start();
    tokio::time::sleep(Duration::from_millis(500)).await;
    let daemon = env.daemon.as_mut().unwrap();
    assert!(
        daemon.try_wait().unwrap().is_none(),
        "the daemon keeps serving notifications"
    );
    let dbus = zbus::fdo::DBusProxy::new(&conn).await.unwrap();
    let owner = dbus
        .get_name_owner("org.nidara.Config".try_into().unwrap())
        .await
        .unwrap();
    assert_eq!(owner.as_str(), conn.unique_name().unwrap().as_str());
}

#[tokio::test(flavor = "multi_thread")]
async fn every_gate_starts_off() {
    // A clean session with nothing granted, as on a new install: every gate reads off,
    // the Assistant's file reading included (F7; SECURITY.md).
    let mut env = setup_without(None);
    env.start();
    let conn = connect(&env.address).await;
    wait_for_config(&conn).await;
    let (_, _, schema): (u64, u64, String) = call(&conn, "Snapshot", &()).await.unwrap();
    let schema: serde_json::Value = serde_json::from_str(&schema).unwrap();
    for gate in GATES {
        assert_eq!(schema["keys"][gate]["value"], false, "{gate}");
    }
    let mut cmd = Command::new("gsettings");
    cmd.args(["get", "org.nidara.ai", "allow-file-read"]);
    env.vars(&mut cmd);
    let out = cmd.output().unwrap();
    assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), "false");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_key_its_schema_lacks_is_unavailable_not_fatal() {
    // GLib aborts the process on a key the schema lacks; an older GNOME has no accent-color.
    let mut env = setup_without(Some("accent-color"));
    env.gsettings_set("org.nidara.ai", "allow-computer-control", "true");
    env.gsettings_set("org.nidara.ai", "allow-config-write", "true");
    env.start();
    let conn = connect(&env.address).await;
    wait_for_config(&conn).await;
    let (_, _, schema): (u64, u64, String) = call(&conn, "Snapshot", &()).await.unwrap();
    let schema: serde_json::Value = serde_json::from_str(&schema).unwrap();
    assert_eq!(schema["keys"]["appearance.accent"]["available"], false);
    assert_eq!(schema["keys"]["appearance.darkMode"]["available"], true);
    let err =
        call::<(u64, OwnedValue)>(&conn, "Apply", &("appearance.accent", Value::from("teal")))
            .await
            .unwrap_err();
    assert_eq!(error_name(err), "org.nidara.Config1.Error.Invalid");
    assert!(env.daemon.as_mut().unwrap().try_wait().unwrap().is_none());
}

/// Protocol peer, not an implementation of the effects: records requests and can refuse
/// them. Real Hyalo is checked separately in the nested session.
struct HyaloPeer {
    path: PathBuf,
    requests: std::sync::mpsc::Receiver<serde_json::Value>,
    pending: std::sync::Mutex<Vec<serde_json::Value>>,
    refuse: std::sync::Arc<std::sync::atomic::AtomicBool>,
    config: std::sync::Arc<std::sync::Mutex<serde_json::Value>>,
    ignore_input: std::sync::Arc<std::sync::atomic::AtomicBool>,
    events: std::sync::mpsc::Receiver<std::os::unix::net::UnixStream>,
    thread: Option<std::thread::JoinHandle<()>>,
    stop: std::sync::Arc<std::sync::atomic::AtomicBool>,
}
impl HyaloPeer {
    fn new(path: PathBuf) -> Self {
        Self::with_input(path, serde_json::Value::Null)
    }
    fn with_input(path: PathBuf, input: serde_json::Value) -> Self {
        use std::io::{BufRead, Write};
        use std::sync::{
            Arc,
            atomic::{AtomicBool, Ordering},
        };
        let listener = std::os::unix::net::UnixListener::bind(&path).unwrap();
        listener.set_nonblocking(true).unwrap();
        let (tx, requests) = std::sync::mpsc::channel();
        let (events_tx, events) = std::sync::mpsc::channel();
        let refuse = Arc::new(AtomicBool::new(false));
        let stop = Arc::new(AtomicBool::new(false));
        let config = Arc::new(std::sync::Mutex::new(if input.is_null() {
            serde_json::Value::Null
        } else {
            serde_json::json!({"input":input,
                "workspaces":{"default_mode":"floating","modes":{}}})
        }));
        let ignore_input = Arc::new(AtomicBool::new(false));
        let (cfg, ignore) = (config.clone(), ignore_input.clone());
        let (r, s) = (refuse.clone(), stop.clone());
        let thread = std::thread::spawn(move || {
            while !s.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((mut stream, _)) => {
                        stream
                            .set_read_timeout(Some(Duration::from_secs(2)))
                            .unwrap();
                        let mut line = String::new();
                        std::io::BufReader::new(stream.try_clone().unwrap())
                            .read_line(&mut line)
                            .unwrap();
                        let value: serde_json::Value = serde_json::from_str(&line).unwrap();
                        if value["request"] == "event_stream" {
                            // Hyalo acknowledges the subscription before any event.
                            let _ = stream.write_all(b"{\"ok\":{\"kind\":\"handled\"}}\n");
                            let _ = events_tx.send(stream);
                            continue;
                        }
                        let reply = if r.load(Ordering::Relaxed) {
                            serde_json::json!({"error":"injected refusal"})
                        } else {
                            let mut config = cfg.lock().unwrap();
                            if value["request"] == "config" && !config.is_null() {
                                serde_json::json!({"ok":{"kind":"config","config":*config}})
                            } else {
                                if !ignore.load(Ordering::Relaxed)
                                    && let Some(sections) = value["patch"]["input"].as_object()
                                {
                                    for (section, fields) in sections {
                                        for (key, v) in fields.as_object().unwrap() {
                                            config["input"][section][key] = v.clone();
                                        }
                                    }
                                }
                                // Hyalo's merge: a `null` mode leaves the layer.
                                if !ignore.load(Ordering::Relaxed)
                                    && let Some(w) = value["patch"]["workspaces"].as_object()
                                {
                                    if let Some(d) = w.get("default_mode") {
                                        config["workspaces"]["default_mode"] = d.clone();
                                    }
                                    for (ws, mode) in w
                                        .get("modes")
                                        .and_then(|m| m.as_object())
                                        .into_iter()
                                        .flatten()
                                    {
                                        let modes =
                                            config["workspaces"]["modes"].as_object_mut().unwrap();
                                        if mode.is_null() {
                                            modes.remove(ws);
                                        } else {
                                            modes.insert(ws.clone(), mode.clone());
                                        }
                                    }
                                }
                                serde_json::json!({"ok":{"kind":"handled"}})
                            }
                        };
                        let _ = stream.write_all(format!("{reply}\n").as_bytes());
                        let _ = tx.send(value);
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        std::thread::sleep(Duration::from_millis(5))
                    }
                    Err(e) => panic!("peer: {e}"),
                }
            }
        });
        Self {
            path,
            requests,
            pending: std::sync::Mutex::new(Vec::new()),
            refuse,
            config,
            ignore_input,
            events,
            thread: Some(thread),
            stop,
        }
    }
    async fn expect(&self, expected: serde_json::Value) {
        for _ in 0..700 {
            let found = {
                let mut pending = self.pending.lock().unwrap();
                pending.extend(self.requests.try_iter());
                pending
                    .iter()
                    .position(|value| *value == expected)
                    .map(|i| pending.remove(i))
                    .is_some()
            };
            if found {
                return;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        panic!("follower never sent {expected}");
    }
}
impl Drop for HyaloPeer {
    fn drop(&mut self) {
        self.stop.store(true, std::sync::atomic::Ordering::Relaxed);
        self.thread.take().unwrap().join().unwrap();
        let _ = std::fs::remove_file(&self.path);
    }
}
async fn eventually(label: &str, test: impl Fn() -> bool) {
    for _ in 0..700 {
        if test() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    panic!("{label}");
}
#[tokio::test]
async fn the_cursor_theme_follows_config1_without_overwriting_an_unowned_default() {
    use std::os::unix::fs::MetadataExt;

    let mut env = setup();
    let icons = env.dir.join(".local/share/icons");
    for theme in ["FixtureCursorOne", "FixtureCursorTwo"] {
        std::fs::create_dir_all(icons.join(theme).join("cursors")).unwrap();
    }
    env.gsettings_set(
        "org.gnome.desktop.interface",
        "cursor-theme",
        "'FixtureCursorOne'",
    );
    env.start();
    let conn = connect(&env.address).await;
    let path = icons.join("default/index.theme");
    let content = || std::fs::read_to_string(&path).unwrap_or_default();
    let inode = || std::fs::metadata(&path).unwrap().ino();
    eventually("initial cursor default", || {
        content().ends_with("Inherits=FixtureCursorOne\n")
    })
    .await;
    let initial = inode();
    let set_theme = |theme| {
        let conn = &conn;
        async move {
            call::<(u64, OwnedValue)>(
                conn,
                "Apply",
                &("appearance.cursorTheme", Value::from(theme)),
            )
            .await
            .unwrap();
        }
    };
    let legacy =
        "[Icon Theme]\nName=Default\nComment=Default Cursor Theme\nInherits=FixtureCursorOne\n";
    std::fs::write(&path, legacy).unwrap();
    set_theme("FixtureCursorTwo").await;
    eventually("updated cursor default", || {
        content() == "# Managed by nidara-sessiond\n[Icon Theme]\nInherits=FixtureCursorTwo\n"
    })
    .await;
    let updated = inode();
    assert_ne!(updated, initial, "the theme was published as a new inode");

    set_theme("FixtureCursorTwo").await;
    assert_eq!(inode(), updated, "the same theme keeps the inode");
    let foreign = format!(
        "{}# Kept by the user\n",
        legacy.replace("FixtureCursorOne", "FixtureCursorTwo")
    );
    std::fs::write(&path, &foreign).unwrap();
    set_theme("FixtureCursorOne").await;
    eventually("GTK cursor follows the same Config1 write", || {
        ini(&env, "gtk-4.0", "gtk-cursor-theme-name").as_deref() == Some("FixtureCursorOne")
    })
    .await;
    assert_eq!(content(), foreign);
}

fn ini(env: &Env, toolkit: &str, key: &str) -> Option<String> {
    let kf = glib::KeyFile::new();
    kf.load_from_file(
        env.dir.join("config").join(toolkit).join("settings.ini"),
        glib::KeyFileFlags::NONE,
    )
    .ok()?;
    kf.string("Settings", key).ok().map(|s| s.to_string())
}

#[tokio::test(flavor = "multi_thread")]
async fn window_preferences_follow_config1_and_external_writers() {
    use serde_json::json;
    let mut env = setup();
    env.gsettings_set(
        "org.gnome.desktop.wm.preferences",
        "button-layout",
        "'appmenu:minimize,maximize,close'",
    );
    env.gsettings_set(
        "org.gnome.desktop.interface",
        "font-name",
        "'DejaVu Sans Bold 11'",
    );
    let peer = HyaloPeer::new(env.dir.join("hyalo.sock"));
    env.start();
    let conn = connect(&env.address).await;
    wait_for_config(&conn).await;
    let (_, _, raw): (u64, u64, String) = call(&conn, "Snapshot", &()).await.unwrap();
    let schema: serde_json::Value = serde_json::from_str(&raw).unwrap();
    let controls = &schema["keys"]["appearance.windowControls"];
    assert_eq!(controls["value"], "right");
    assert_eq!(controls["values"], json!(["left", "right"]));
    assert_eq!(
        controls["ui"]["options"],
        json!([
            {"value":"left", "i18n":"settings.appearance.window-controls.left"},
            {"value":"right", "i18n":"settings.appearance.window-controls.right"},
        ])
    );
    let patch = |level, reduce, side, buttons, font| {
        json!({"request":"settings","patch":{"windows":{
            "background":{"level":level,"reduce_transparency":reduce},
            "controls":{"side":side,"buttons":buttons},
            "title_bar":{"font":font},
        }}})
    };
    peer.expect(patch(
        "opaque",
        false,
        "right",
        vec!["minimize", "maximize", "close"],
        "DejaVu Sans",
    ))
    .await;

    let _: (u64, OwnedValue) = call(
        &conn,
        "Apply",
        &("appearance.windowBackground", Value::from("translucent")),
    )
    .await
    .unwrap();
    peer.expect(patch(
        "translucent",
        false,
        "right",
        vec!["minimize", "maximize", "close"],
        "DejaVu Sans",
    ))
    .await;

    let _: (u64, OwnedValue) = call(
        &conn,
        "Apply",
        &("appearance.windowControls", Value::from("left")),
    )
    .await
    .unwrap();
    peer.expect(patch(
        "translucent",
        false,
        "left",
        vec!["minimize", "maximize", "close"],
        "DejaVu Sans",
    ))
    .await;

    env.gsettings_set(
        "org.gnome.desktop.wm.preferences",
        "button-layout",
        "':close'",
    );
    peer.expect(patch(
        "translucent",
        false,
        "right",
        vec!["close"],
        "DejaVu Sans",
    ))
    .await;
    env.gsettings_set("org.nidara.appearance", "reduce-transparency", "true");
    peer.expect(patch(
        "translucent",
        true,
        "right",
        vec!["close"],
        "DejaVu Sans",
    ))
    .await;
    env.gsettings_set(
        "org.gnome.desktop.interface",
        "font-name",
        "'DejaVu Serif 13px'",
    );
    peer.expect(patch(
        "translucent",
        true,
        "right",
        vec!["close"],
        "DejaVu Serif",
    ))
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn followers_apply_initial_values_changes_retries_and_reconnect() {
    use serde_json::json;
    use std::io::Write;
    use std::os::unix::fs::PermissionsExt;
    let mut env = setup();
    let peer = HyaloPeer::new(env.dir.join("hyalo"));
    let bin = env.dir.join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    let awww = bin.join("awww");
    std::fs::write(
        &awww,
        r#"#!/usr/bin/env python3
import json, os, sys
with open(os.path.join(os.environ['HOME'], 'awww-calls'), 'a') as f:
    f.write(json.dumps(sys.argv[1:]) + '\n')
if os.path.exists(os.path.join(os.environ['HOME'], 'awww-refuse')):
    sys.exit(1)
"#,
    )
    .unwrap();
    std::fs::set_permissions(&awww, std::fs::Permissions::from_mode(0o755)).unwrap();
    std::fs::create_dir_all(env.dir.join("config/gtk-4.0")).unwrap();
    std::fs::write(
        env.dir.join("config/gtk-4.0/settings.ini"),
        "# user settings\n[Settings]\ngtk-enable-animations=false\n[Other]\ncustom=preserved\n",
    )
    .unwrap();
    env.gsettings_set(
        "org.gnome.desktop.interface",
        "cursor-theme",
        "'TestCursor'",
    );
    env.gsettings_set("org.gnome.desktop.interface", "cursor-size", "32");
    env.gsettings_set("org.gnome.desktop.interface", "enable-animations", "false");
    env.gsettings_set("org.nidara.night-light", "enabled", "true");
    env.gsettings_set("org.nidara.night-light", "temperature", "4300");
    let image = env.dir.join("an image;literal.png");
    std::fs::write(&image, b"fixture").unwrap();
    std::fs::write(
        env.dir.join("config/nidara/wallpaper"),
        json!({"path":image,"transition":"fade"}).to_string(),
    )
    .unwrap();
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_nidara-sessiond"));
    cmd.arg("--config");
    env.vars(&mut cmd);
    cmd.env("HYALO_SOCKET", &peer.path)
        .env("WAYLAND_DISPLAY", "isolated-test")
        .env(
            "PATH",
            format!("{}:{}", bin.display(), std::env::var("PATH").unwrap()),
        );
    env.daemon = Some(cmd.spawn().unwrap());
    let conn = connect(&env.address).await;
    wait_for_config(&conn).await;
    let cursor = json!({"request":"settings","patch":{"cursor":{"theme":"TestCursor","size":32}}});
    peer.expect(cursor.clone()).await;
    let reduce = json!({"request":"settings","patch":{"animations":{"enabled":false}}});
    let restore = json!({"request":"settings","patch":{"animations":{"enabled":null}}});
    peer.expect(reduce.clone()).await;
    // Another writer changes the existing GSettings home; restoring removes the key.
    env.gsettings_set("org.gnome.desktop.interface", "enable-animations", "true");
    peer.expect(restore.clone()).await;

    peer.expect(json!({"request":"night_light","temperature":4300}))
        .await;
    eventually("initial GTK values and preserved keys", || {
        ini(&env, "gtk-4.0", "gtk-cursor-theme-size").as_deref() == Some("32")
            && ini(&env, "gtk-4.0", "gtk-enable-animations").as_deref() == Some("false")
            && ini(&env, "gtk-3.0", "gtk-cursor-theme-name").as_deref() == Some("TestCursor")
    })
    .await;
    let calls = || {
        std::fs::read_to_string(env.dir.join("awww-calls"))
            .unwrap_or_default()
            .lines()
            .filter_map(|s| serde_json::from_str::<serde_json::Value>(s).ok())
            .collect::<Vec<_>>()
    };
    // On Hyalo the compositor draws the wallpaper: it is told, and no program is run.
    peer.expect(json!({"request":"wallpaper","path":image,"transition":"fade","fit":"fill","color":"#000000"}))
        .await;
    let wallpapers = || {
        let mut pending = peer.pending.lock().unwrap();
        pending.extend(peer.requests.try_iter());
        pending
            .iter()
            .filter(|value| value["request"] == "wallpaper")
            .count()
    };
    // Failed effects must retry without needing another Config1 change.
    peer.refuse
        .store(true, std::sync::atomic::Ordering::Relaxed);
    let _: (u64, OwnedValue) = call(
        &conn,
        "Apply",
        &("nightlight.temperature", OwnedValue::from(4700.)),
    )
    .await
    .unwrap();
    peer.expect(json!({"request":"night_light","temperature":4700}))
        .await;
    peer.refuse
        .store(false, std::sync::atomic::Ordering::Relaxed);
    peer.expect(json!({"request":"night_light","temperature":4700}))
        .await;
    // Another writer, not Apply, must drive both the compositor and the GTK files.
    env.gsettings_set("org.gnome.desktop.interface", "cursor-size", "48");
    peer.expect(json!({"request":"settings","patch":{"cursor":{"theme":"TestCursor","size":48}}}))
        .await;
    // An app that sets the wallpaper the GNOME way (no portal): its picture becomes the
    // wallpaper and Hyalo is told; a key that names no usable picture changes nothing.
    let by_app = env.dir.join("set-by-an-app.png");
    std::fs::write(&by_app, b"fixture").unwrap();
    env.gsettings_set(
        "org.gnome.desktop.background",
        "picture-uri",
        &format!("'file://{}'", by_app.display()),
    );
    peer.expect(json!({"request":"wallpaper","path":by_app,"transition":"fade","fit":"fill","color":"#000000"}))
        .await;
    let saved = || {
        let text = std::fs::read_to_string(env.dir.join("config/nidara/wallpaper")).unwrap();
        serde_json::from_str::<serde_json::Value>(&text).unwrap()["path"].clone()
    };
    assert_eq!(saved(), json!(by_app));
    env.gsettings_set(
        "org.gnome.desktop.background",
        "picture-uri",
        "'file:///no/such/picture.png'",
    );
    tokio::time::sleep(std::time::Duration::from_millis(400)).await;
    assert_eq!(saved(), json!(by_app), "a missing picture is not adopted");
    // How it fits and its colour reach Hyalo with it; a monitor's own only while there is one
    // per monitor (#1146).
    let apply = |key: &'static str, value: Value<'static>| {
        let conn = conn.clone();
        async move {
            let _: (u64, OwnedValue) = call(&conn, "Apply", &(key, value)).await.unwrap();
        }
    };
    apply("wallpaper.fit", Value::from("fit")).await;
    apply("wallpaper.color", Value::from("#102030")).await;
    let fitted = json!({"request":"wallpaper","path":by_app,"transition":"fade","fit":"fit","color":"#102030"});
    peer.expect(fitted.clone()).await;
    let own = json!({"DEL 1": {"path": image.display().to_string(), "fit": "center"}});
    apply("wallpaper.monitors", Value::from(own.to_string())).await;
    apply("wallpaper.perMonitor", Value::from(true)).await;
    let mut each = fitted.clone();
    each["monitors"] = own;
    peer.expect(each).await;
    apply("wallpaper.perMonitor", Value::from(false)).await;
    peer.expect(fitted).await;
    apply("wallpaper.fit", Value::from("fill")).await;
    apply("wallpaper.color", Value::from("#000000")).await;
    peer.expect(json!({"request":"wallpaper","path":by_app,"transition":"fade","fit":"fill","color":"#000000"}))
        .await;
    env.gsettings_set(
        "org.gnome.desktop.interface",
        "color-scheme",
        "'prefer-dark'",
    );
    eventually("external dark mode reflected in both GTK versions", || {
        ["gtk-3.0", "gtk-4.0"]
            .iter()
            .all(|t| ini(&env, t, "gtk-application-prefer-dark-theme").as_deref() == Some("1"))
    })
    .await;
    let _: (u64, OwnedValue) = call(
        &conn,
        "Apply",
        &("nightlight.enabled", OwnedValue::from(false)),
    )
    .await
    .unwrap();
    peer.expect(json!({"request":"night_light","temperature":null}))
        .await;
    // Enabling a schedule applies its current position once; an equal window is always empty.
    for key in ["nightlight.scheduleFrom", "nightlight.scheduleTo"] {
        let _: (u64, OwnedValue) = call(
            &conn,
            "Apply",
            &(key, OwnedValue::try_from(Value::from("00:00")).unwrap()),
        )
        .await
        .unwrap();
    }
    let _: (u64, OwnedValue) = call(
        &conn,
        "Apply",
        &("nightlight.enabled", OwnedValue::from(true)),
    )
    .await
    .unwrap();
    peer.expect(json!({"request":"night_light","temperature":4700}))
        .await;
    let _: (u64, OwnedValue) = call(
        &conn,
        "Apply",
        &("nightlight.scheduleEnabled", OwnedValue::from(true)),
    )
    .await
    .unwrap();
    peer.expect(json!({"request":"night_light","temperature":null}))
        .await;
    let enabled: HashMap<String, OwnedValue> = call(&conn, "Get", &(vec!["nightlight.enabled"],))
        .await
        .unwrap();
    assert!(
        !bool::try_from(&enabled["nightlight.enabled"]).unwrap(),
        "schedule writes its decision back to Config1's home"
    );
    // An enabled notification must not be mistaken for a schedule edit. In the empty
    // window a manual on is kept until a boundary/edit (clock transitions are unit-tested
    // with explicit minutes rather than depending on the wall clock or a minute-long sleep).
    let _: (u64, OwnedValue) = call(
        &conn,
        "Apply",
        &("nightlight.enabled", OwnedValue::from(true)),
    )
    .await
    .unwrap();
    peer.expect(json!({"request":"night_light","temperature":4700}))
        .await;
    let enabled: HashMap<String, OwnedValue> = call(&conn, "Get", &(vec!["nightlight.enabled"],))
        .await
        .unwrap();
    assert!(
        bool::try_from(&enabled["nightlight.enabled"]).unwrap(),
        "manual on survives its own notification"
    );
    let _: (u64, OwnedValue) = call(
        &conn,
        "Apply",
        &("nightlight.enabled", OwnedValue::from(false)),
    )
    .await
    .unwrap();
    peer.expect(json!({"request":"night_light","temperature":null}))
        .await;
    // A wallpaper refusal retries the current transition; writing the home externally is heard.
    peer.refuse
        .store(true, std::sync::atomic::Ordering::Relaxed);
    std::fs::write(
        env.dir.join("config/nidara/wallpaper"),
        json!({"path":image,"transition":"wipe"}).to_string(),
    )
    .unwrap();
    let expected = json!({"request":"wallpaper","path":image,"transition":"wipe","fit":"fill","color":"#000000"});
    peer.expect(expected.clone()).await;
    peer.refuse
        .store(false, std::sync::atomic::Ordering::Relaxed);
    peer.expect(expected).await;
    // Discard earlier motion requests so each assertion proves a fresh reload/reconnect.
    let clear_motion = || {
        let mut pending = peer.pending.lock().unwrap();
        pending.extend(peer.requests.try_iter());
        pending.retain(|v| v["patch"].get("animations").is_none());
    };
    clear_motion();
    // Hotplug restates output-dependent effects; reconnect also restores the cursor.
    let mut stream = peer.events.recv_timeout(Duration::from_secs(2)).unwrap();
    stream
        .write_all(b"{\"event\":\"outputs_changed\",\"outputs\":[],\"epoch\":1,\"serial\":1,\"time_us\":1}\n")
        .unwrap();
    peer.expect(json!({"request":"night_light","temperature":null}))
        .await;
    peer.expect(restore.clone()).await;
    env.gsettings_set("org.gnome.desktop.interface", "enable-animations", "false");
    peer.expect(reduce.clone()).await;
    clear_motion();
    stream
        .write_all(b"{\"event\":\"outputs_changed\",\"outputs\":[],\"epoch\":1,\"serial\":2,\"time_us\":2}\n")
        .unwrap();
    peer.expect(reduce.clone()).await;
    clear_motion();
    drop(stream);
    peer.expect(json!({"request":"settings","patch":{"cursor":{"theme":"TestCursor","size":48}}}))
        .await;
    peer.expect(json!({"request":"night_light","temperature":null}))
        .await;
    peer.expect(reduce).await;
    // A no-op must not rewrite the INI or reapply wallpaper after it has settled.
    tokio::time::sleep(Duration::from_millis(100)).await;
    let file = env.dir.join("config/gtk-4.0/settings.ini");
    let modified = std::fs::metadata(&file).unwrap().modified().unwrap();
    let before = wallpapers();
    let _: (u64, OwnedValue) = call(
        &conn,
        "Apply",
        &("nightlight.enabled", OwnedValue::from(false)),
    )
    .await
    .unwrap();
    tokio::time::sleep(Duration::from_millis(150)).await;
    assert_eq!(
        std::fs::metadata(file).unwrap().modified().unwrap(),
        modified
    );
    assert_eq!(wallpapers(), before);
    assert!(
        calls().is_empty(),
        "with Hyalo there, no wallpaper program is run"
    );
}

#[tokio::test]
async fn media_preferences_and_optional_audio_backend() {
    let mut env = setup();
    let mut command = Command::new(env!("CARGO_BIN_EXE_nidara-sessiond"));
    command.args(["--config", "--media"]);
    env.vars(&mut command);
    env.daemon = Some(command.spawn().unwrap());
    let conn = connect(&env.address).await;
    wait_for_config(&conn).await;
    // Config1 is registered earlier than Media. Do not initialize zbus' property
    // cache before the session readiness name exists: a failed initial GetAll is
    // cached permanently, so polling that same proxy never recovers.
    let dbus = zbus::fdo::DBusProxy::new(&conn).await.unwrap();
    let media = tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            if dbus
                .name_has_owner("org.nidara.Session".try_into().unwrap())
                .await
                .unwrap()
            {
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        let media = zbus::Proxy::new(
            &conn,
            "org.nidara.Session",
            "/org/nidara/Media",
            "org.nidara.Media1",
        )
        .await
        .unwrap();
        assert_eq!(
            media.get_property::<String>("State").await.unwrap(),
            "Ready"
        );
        media
    })
    .await
    .expect("the selected services never announced session readiness");
    assert!(
        !media
            .get_property::<bool>("HeadphonePauseAvailable")
            .await
            .unwrap()
    );
    assert!(
        !media
            .get_property::<Vec<String>>("Capabilities")
            .await
            .unwrap()
            .iter()
            .any(|s| s == "headphone-fallback")
    );
    assert!(
        media
            .get_property::<String>("LastError")
            .await
            .unwrap()
            .is_empty()
    );
    for (key, property) in [
        ("media.lock-screen-controls", "LockScreenControls"),
        (
            "media.pause-on-headphones-disconnect",
            "PauseOnHeadphonesDisconnect",
        ),
    ] {
        assert!(media.get_property::<bool>(property).await.unwrap());
        let (_, value): (u64, OwnedValue) = call(&conn, "Apply", &(key, Value::from(false)))
            .await
            .unwrap();
        assert!(!bool::try_from(value).unwrap());
        tokio::time::timeout(Duration::from_secs(5), async {
            loop {
                if !media.get_property::<bool>(property).await.unwrap() {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        })
        .await
        .unwrap();
        env.gsettings_set(
            "org.nidara.media",
            key.strip_prefix("media.").unwrap(),
            "true",
        );
        tokio::time::timeout(Duration::from_secs(5), async {
            loop {
                if media.get_property::<bool>(property).await.unwrap() {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        })
        .await
        .unwrap();
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn power_homes_and_effective_compositor_settings() {
    use futures_util::StreamExt;
    use std::sync::{Arc, Mutex};
    use tokio::io::{AsyncBufReadExt, AsyncWriteExt};
    let mut env = setup();
    let listener = tokio::net::UnixListener::bind(env.dir.join("hyalo.sock")).unwrap();
    let idle = Arc::new(Mutex::new(
        serde_json::json!({"screen_off":300,"lock":600,"suspend_battery":0,"suspend_ac":0,"dim_before_off":10}),
    ));
    let state = idle.clone();
    let requests = Arc::new(Mutex::new(Vec::new()));
    let calls = requests.clone();
    let task = tokio::spawn(async move {
        while let Ok((stream, _)) = listener.accept().await {
            let state = state.clone();
            let calls = calls.clone();
            tokio::spawn(async move {
                let (read, mut write) = stream.into_split();
                let mut lines = tokio::io::BufReader::new(read).lines();
                let line = lines.next_line().await.unwrap().unwrap();
                let request: serde_json::Value = serde_json::from_str(&line).unwrap();
                let reply = {
                    let mut idle = state.lock().unwrap();
                    calls.lock().unwrap().push(request.clone());
                    if request["request"] == "settings" {
                        if let Some(fields) = request["patch"]["idle"].as_object() {
                            for (key, value) in fields {
                                if key != "lock" {
                                    idle[key] = value.clone();
                                }
                            }
                        }
                        serde_json::json!({"ok":{"kind":"handled"}})
                    } else if request["request"] == "idle" {
                        serde_json::json!({"ok":{"kind":"idle","idle_secs":0,"inhibited":false,"config":*idle}})
                    } else {
                        serde_json::json!({"ok":{"kind":"config","config":{"idle":*idle}}})
                    }
                };
                write
                    .write_all(format!("{reply}\n").as_bytes())
                    .await
                    .unwrap();
            });
        }
    });
    env.start();
    let conn = connect(&env.address).await;
    wait_for_config(&conn).await;
    let proxy = zbus::Proxy::new(
        &conn,
        "org.nidara.Config",
        "/org/nidara/Config",
        "org.nidara.Config1",
    )
    .await
    .unwrap();
    let mut updated = proxy.receive_signal("Updated").await.unwrap();
    let (_, _, schema): (u64, u64, String) = call(&conn, "Snapshot", &()).await.unwrap();
    let schema: serde_json::Value = serde_json::from_str(&schema).unwrap();
    assert_eq!(schema["keys"]["power.automatic-saver"]["value"], true);
    assert_eq!(schema["keys"]["power.power-button-action"]["value"], "menu");
    assert_eq!(schema["keys"]["power.lid-action-on-ac"]["value"], "suspend");
    assert_eq!(schema["keys"]["power.screen-off-seconds"]["value"], 300.0);
    // Settings' Power page draws these as the TS rows did: a dropdown of durations.
    let ui = &schema["keys"]["power.suspend-ac-seconds"]["ui"];
    assert_eq!(ui["control"], "dropdown");
    assert_eq!(ui["format"], "duration");
    assert_eq!(ui["options"][0]["value"], "0");
    let (revision, value): (u64, OwnedValue) = call(
        &conn,
        "Apply",
        &("power.suspend-ac-seconds", Value::from(60.)),
    )
    .await
    .unwrap();
    assert_eq!(f64::try_from(value).unwrap(), 60.);
    assert!(revision > 0);
    assert_eq!(idle.lock().unwrap()["suspend_ac"], 60);
    assert_eq!(idle.lock().unwrap()["suspend_battery"], 0);
    let error =
        call::<(u64, OwnedValue)>(&conn, "Apply", &("power.lock-seconds", Value::from(30.)))
            .await
            .unwrap_err();
    assert!(error.to_string().contains("overridden"));
    assert_eq!(idle.lock().unwrap()["lock"], 600);
    // The effective value, from another compositor writer, is announced independently.
    idle.lock().unwrap()["screen_off"] = serde_json::json!(450);
    let mut heard = false;
    for _ in 0..10 {
        let next = tokio::time::timeout(Duration::from_secs(5), updated.next())
            .await
            .unwrap()
            .unwrap();
        let (_, _, values): Updated = next.body().deserialize().unwrap();
        if values
            .get("power.screen-off-seconds")
            .is_some_and(|v| f64::try_from(v).ok() == Some(450.))
        {
            heard = true;
            break;
        }
    }
    assert!(heard);
    assert!(
        requests
            .lock()
            .unwrap()
            .iter()
            .any(|r| r["request"] == "settings")
    );
    assert!(
        !env.dir.join("config/nidara/hyalo-settings.toml").exists(),
        "only the compositor may persist its layer"
    );
    env.gsettings_set("org.nidara.power", "show-percentage", "false");
    let mut heard = false;
    for _ in 0..10 {
        let next = tokio::time::timeout(Duration::from_secs(5), updated.next())
            .await
            .unwrap()
            .unwrap();
        let (_, _, values): Updated = next.body().deserialize().unwrap();
        if values
            .get("power.show-percentage")
            .is_some_and(|v| bool::try_from(v).ok() == Some(false))
        {
            heard = true;
            break;
        }
    }
    assert!(heard);
    task.abort();
}

#[tokio::test(flavor = "multi_thread")]
async fn ordinary_pages_share_homes_and_hyalo_is_the_only_input_writer() {
    use serde_json::json;
    let mut env = setup();
    let peer = HyaloPeer::with_input(
        env.dir.join("hyalo.sock"),
        json!({
            "pointer":{"accel_speed":0.0,"accel_profile":"adaptive","natural_scroll":false},
            "touchpad":{"accel_speed":0.0,"accel_profile":"adaptive","natural_scroll":false,"tap":false},
            "keyboard":{"layout":"us","variant":"","numlock":false,"repeat_delay":600,"repeat_rate":25}
        }),
    );
    env.start();
    let conn = connect(&env.address).await;
    wait_for_config(&conn).await;
    let (_, _, raw): (u64, u64, String) = call(&conn, "Snapshot", &()).await.unwrap();
    let schema: serde_json::Value = serde_json::from_str(&raw).unwrap();
    let expected = [
        "notifications.doNotDisturb",
        "notifications.popupTimeout",
        "gaming.silenceNotifications",
        "accessibility.textScale",
        "accessibility.cursorSize",
        "accessibility.reduceMotion",
        "input.mouse.speed",
        "input.mouse.accel",
        "input.mouse.natural",
        "input.touchpad.natural",
        "input.touchpad.tap",
        "input.keyboard.layout",
        "input.keyboard.numlock",
        "input.keyboard.repeatDelay",
        "input.keyboard.repeatRate",
    ];
    for key in expected {
        assert_eq!(schema["keys"][key]["available"], true, "{key}");
        assert!(schema["keys"][key]["ui"]["control"].is_string(), "{key}");
    }
    let layout = &schema["keys"]["input.keyboard.layout"];
    assert!(
        layout["values"]
            .as_array()
            .unwrap()
            .contains(&json!("us-colemak"))
    );
    assert!(
        !layout["values"]
            .as_array()
            .unwrap()
            .contains(&json!("custom"))
    );
    assert_eq!(schema["keys"]["input.keyboard.repeatDelay"]["max"], 2000.);
    for (key, value, canonical) in [
        (
            "notifications.doNotDisturb",
            OwnedValue::from(true),
            json!(true),
        ),
        (
            "notifications.popupTimeout",
            OwnedValue::from(5.6f64),
            json!(6.),
        ),
        (
            "gaming.silenceNotifications",
            OwnedValue::from(false),
            json!(false),
        ),
        (
            "accessibility.textScale",
            OwnedValue::from(1.237f64),
            json!(1.24),
        ),
        (
            "accessibility.cursorSize",
            OwnedValue::from(31.5f64),
            json!(32.),
        ),
        (
            "accessibility.reduceMotion",
            OwnedValue::from(true),
            json!(true),
        ),
        ("input.mouse.speed", OwnedValue::from(0.4f64), json!(0.4)),
        (
            "input.mouse.accel",
            OwnedValue::try_from(Value::from("flat")).unwrap(),
            json!("flat"),
        ),
        ("input.mouse.natural", OwnedValue::from(true), json!(true)),
        (
            "input.touchpad.natural",
            OwnedValue::from(true),
            json!(true),
        ),
        ("input.touchpad.tap", OwnedValue::from(true), json!(true)),
        (
            "input.keyboard.layout",
            OwnedValue::try_from(Value::from("us-colemak")).unwrap(),
            json!("us-colemak"),
        ),
        (
            "input.keyboard.numlock",
            OwnedValue::from(true),
            json!(true),
        ),
        (
            "input.keyboard.repeatDelay",
            OwnedValue::from(501.6f64),
            json!(502.),
        ),
        (
            "input.keyboard.repeatRate",
            OwnedValue::from(30.5f64),
            json!(31.),
        ),
    ] {
        let (_, result): (u64, OwnedValue) = call(&conn, "Apply", &(key, value)).await.unwrap();
        let result = if let Ok(v) = bool::try_from(&result) {
            json!(v)
        } else if let Ok(v) = f64::try_from(&result) {
            json!(v)
        } else {
            json!(String::try_from(result).unwrap())
        };
        assert_eq!(result, canonical, "{key}");
    }
    let input = peer.config.lock().unwrap()["input"].clone();
    assert_eq!(input["pointer"]["accel_speed"], 0.4);
    assert_eq!(input["touchpad"]["accel_speed"], 0.4);
    assert_eq!(input["keyboard"]["variant"], "colemak");
    assert_eq!(input["keyboard"]["repeat_delay"], 502);
    assert!(
        !env.dir.join("config/nidara/hyalo-settings.toml").exists(),
        "sessiond must never write Hyalo's settings file"
    );
    for (name, key, value) in [
        ("org.nidara.notifications", "do-not-disturb", "true"),
        ("org.nidara.notifications", "popup-timeout", "6"),
        ("org.nidara.gaming", "silence-notifications", "false"),
        ("org.gnome.desktop.interface", "text-scaling-factor", "1.24"),
        ("org.gnome.desktop.interface", "cursor-size", "32"),
        ("org.gnome.desktop.interface", "enable-animations", "false"),
    ] {
        let mut command = Command::new("gsettings");
        command.args(["get", name, key]);
        env.vars(&mut command);
        let out = command.output().unwrap();
        assert!(out.status.success());
        assert_eq!(String::from_utf8(out.stdout).unwrap().trim(), value);
    }
    for (key, value) in [
        ("input.mouse.speed", OwnedValue::from(1.1f64)),
        ("input.keyboard.repeatDelay", OwnedValue::from(99.9f64)),
        (
            "input.keyboard.layout",
            OwnedValue::try_from(Value::from("custom")).unwrap(),
        ),
    ] {
        assert_eq!(
            error_name(
                call::<(u64, OwnedValue)>(&conn, "Apply", &(key, value))
                    .await
                    .unwrap_err()
            ),
            "org.nidara.Config1.Error.Invalid"
        );
    }
    // A successful RPC is not success when the user's later layer wins.
    peer.ignore_input
        .store(true, std::sync::atomic::Ordering::Relaxed);
    assert_eq!(
        error_name(
            call::<(u64, OwnedValue)>(
                &conn,
                "Apply",
                &("input.mouse.speed", OwnedValue::from(0.8f64))
            )
            .await
            .unwrap_err()
        ),
        "org.nidara.Config1.Error.Failed"
    );
    assert_eq!(
        peer.config.lock().unwrap()["input"]["pointer"]["accel_speed"],
        0.4
    );
    peer.ignore_input
        .store(false, std::sync::atomic::Ordering::Relaxed);
    // Another writer changes the compositor: the existing monitor refreshes Config1.
    peer.config.lock().unwrap()["input"]["pointer"]["accel_speed"] = json!(0.6);
    for n in 0..80 {
        let values: HashMap<String, OwnedValue> = call(&conn, "Get", &(vec!["input.mouse.speed"],))
            .await
            .unwrap();
        if f64::try_from(values.get("input.mouse.speed").unwrap()).unwrap() == 0.6 {
            break;
        }
        assert!(n < 79, "external Hyalo input change was not observed");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn workspace_modes_live_in_hyalo_and_settings_wins_over_a_runtime_toggle() {
    use serde_json::json;
    let mut env = setup();
    let peer = HyaloPeer::with_input(env.dir.join("hyalo.sock"), json!({}));
    env.start();
    let conn = connect(&env.address).await;
    wait_for_config(&conn).await;
    let (_, _, raw): (u64, u64, String) = call(&conn, "Snapshot", &()).await.unwrap();
    let schema: serde_json::Value = serde_json::from_str(&raw).unwrap();
    assert_eq!(
        schema["keys"]["workspaces.defaultMode"]["value"],
        "floating"
    );
    assert_eq!(
        schema["keys"]["workspaces.workspace3Mode"]["value"],
        "default"
    );
    assert_eq!(
        schema["keys"]["workspaces.workspace3Mode"]["ui"]["control"],
        "segmented"
    );
    let apply = |key: &'static str, mode: &'static str| {
        let conn = conn.clone();
        async move {
            call::<(u64, OwnedValue)>(
                &conn,
                "Apply",
                &(key, OwnedValue::try_from(Value::from(mode)).unwrap()),
            )
            .await
        }
    };
    // One workspace: our layer holds its mode, and its runtime mode is cleared.
    let (_, v) = apply("workspaces.workspace3Mode", "tiling").await.unwrap();
    assert_eq!(String::try_from(v).unwrap(), "tiling");
    assert_eq!(
        peer.config.lock().unwrap()["workspaces"]["modes"]["3"],
        "tiling"
    );
    peer.expect(json!({"request":"do","command":"set-workspace-mode 3 default"}))
        .await;
    // The default: every workspace that follows it is cleared, never the one set apart.
    apply("workspaces.defaultMode", "tiling").await.unwrap();
    assert_eq!(
        peer.config.lock().unwrap()["workspaces"]["default_mode"],
        "tiling"
    );
    for n in [1, 2, 4, 5] {
        peer.expect(json!({"request":"do","command":format!("set-workspace-mode {n} default")}))
            .await;
    }
    // Back to "default" takes the workspace out of the layer.
    let (_, v) = apply("workspaces.workspace3Mode", "default").await.unwrap();
    assert_eq!(String::try_from(v).unwrap(), "default");
    assert!(
        peer.config.lock().unwrap()["workspaces"]["modes"]
            .get("3")
            .is_none()
    );
    assert_eq!(
        error_name(
            apply("workspaces.defaultMode", "stacked")
                .await
                .unwrap_err()
        ),
        "org.nidara.Config1.Error.Invalid"
    );
    // The user's own layer wins: reported, not claimed.
    peer.ignore_input
        .store(true, std::sync::atomic::Ordering::Relaxed);
    assert_eq!(
        error_name(
            apply("workspaces.workspace1Mode", "floating")
                .await
                .unwrap_err()
        ),
        "org.nidara.Config1.Error.Failed"
    );
    peer.ignore_input
        .store(false, std::sync::atomic::Ordering::Relaxed);
    assert!(
        !env.dir.join("config/nidara/hyalo-settings.toml").exists(),
        "sessiond must never write Hyalo's settings file"
    );
}

struct Ppd(String);
#[zbus::interface(name = "org.freedesktop.UPower.PowerProfiles")]
impl Ppd {
    #[zbus(property)]
    fn profiles(&self) -> Vec<HashMap<String, OwnedValue>> {
        ["power-saver", "balanced", "performance"]
            .into_iter()
            .map(|s| HashMap::from([("Profile".into(), Value::from(s).try_into().unwrap())]))
            .collect()
    }
    #[zbus(property)]
    fn active_profile(&self) -> String {
        self.0.clone()
    }
    #[zbus(property)]
    fn set_active_profile(&mut self, value: String) {
        self.0 = value;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn the_performance_profile_is_power_profiles_daemons() {
    const PATH: &str = "/org/freedesktop/UPower/PowerProfiles";
    let mut env = setup();
    let ppd = connect(&env.address).await;
    ppd.object_server()
        .at(PATH, Ppd("balanced".into()))
        .await
        .unwrap();
    ppd.request_name("org.freedesktop.UPower.PowerProfiles")
        .await
        .unwrap();
    env.start();
    let conn = connect(&env.address).await;
    wait_for_config(&conn).await;
    let (_, _, raw): (u64, u64, String) = call(&conn, "Snapshot", &()).await.unwrap();
    let schema: serde_json::Value = serde_json::from_str(&raw).unwrap();
    let key = &schema["keys"]["power.profile"];
    assert_eq!(key["available"], true);
    assert_eq!(key["value"], "balanced");
    assert_eq!(
        key["values"],
        serde_json::json!(["power-saver", "balanced", "performance"])
    );
    assert_eq!(key["ui"]["control"], "listbox");
    assert_eq!(
        key["ui"]["options"],
        serde_json::json!([
            {"value": "performance", "i18n": "settings.power.profile.performance", "icon": "nd-power-profile-performance"},
            {"value": "balanced", "i18n": "settings.power.profile.balanced", "icon": "nd-power-profile-balanced"},
            {"value": "power-saver", "i18n": "settings.power.profile.power-saver", "icon": "nd-power-profile-power-saver"},
        ])
    );
    let apply = |mode: &'static str| {
        let conn = conn.clone();
        async move {
            call::<(u64, OwnedValue)>(
                &conn,
                "Apply",
                &(
                    "power.profile",
                    OwnedValue::try_from(Value::from(mode)).unwrap(),
                ),
            )
            .await
        }
    };
    let (_, v) = apply("power-saver").await.unwrap();
    assert_eq!(String::try_from(v).unwrap(), "power-saver");
    let iface = ppd.object_server().interface::<_, Ppd>(PATH).await.unwrap();
    assert_eq!(iface.get().await.0, "power-saver", "PPD is the home");
    // Not advertised here: refused, never sent.
    assert_eq!(
        error_name(apply("turbo").await.unwrap_err()),
        "org.nidara.Config1.Error.Invalid"
    );
    // Another writer (powerprofilesctl, the CC): PPD's signal refreshes Config1.
    iface.get_mut().await.0 = "balanced".into();
    iface
        .get()
        .await
        .active_profile_changed(iface.signal_emitter())
        .await
        .unwrap();
    for n in 0..80 {
        let values: HashMap<String, OwnedValue> =
            call(&conn, "Get", &(vec!["power.profile"],)).await.unwrap();
        if String::try_from(values.get("power.profile").unwrap().try_clone().unwrap()).unwrap()
            == "balanced"
        {
            break;
        }
        assert!(n < 79, "an external profile change was not observed");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

struct Timedated(String);
#[zbus::interface(name = "org.freedesktop.timedate1")]
impl Timedated {
    #[zbus(property)]
    fn timezone(&self) -> String {
        self.0.clone()
    }
    async fn set_timezone(
        &mut self,
        zone: String,
        _interactive: bool,
        #[zbus(signal_emitter)] emitter: zbus::object_server::SignalEmitter<'_>,
    ) {
        self.0 = zone;
        let _ = self.timezone_changed(&emitter).await;
    }
}

/// #1103 8b: the zone is the system's, through timedated; the regional format is this
/// user's environment.d file. Each is announced whoever writes it.
#[tokio::test(flavor = "multi_thread")]
async fn the_region_keys_live_in_timedated_and_environment_d() {
    use futures_util::StreamExt;
    use std::os::unix::fs::{PermissionsExt, symlink};
    const PATH: &str = "/org/freedesktop/timedate1";
    let mut env = setup();
    let timedated = connect(&env.address).await;
    timedated
        .object_server()
        .at(PATH, Timedated("Africa/Nairobi".into()))
        .await
        .unwrap();
    timedated
        .request_name("org.freedesktop.timedate1")
        .await
        .unwrap();
    // Exercise the real engine map with a private locale catalogue and
    // package query. The test never reads or changes the host package state.
    let bin = env.dir.join("locale-bin");
    std::fs::create_dir(&bin).unwrap();
    symlink(
        root().join("bin/nidara-language"),
        bin.join("nidara-language"),
    )
    .unwrap();
    for (name, script) in [
        (
            "locale",
            "#!/bin/sh\nprintf '%s\\n' C en_US.utf8 zh_CN.utf8\n",
        ),
        (
            "pacman",
            "#!/bin/sh\n[ \"$*\" = '-Qq -- fcitx5-chinese-addons' ] && [ -f \"$HOME/engine-installed\" ]\n",
        ),
    ] {
        let path = bin.join(name);
        std::fs::write(&path, script).unwrap();
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o700)).unwrap();
    }
    let host_path = std::env::var_os("PATH").unwrap_or_default();
    let path = std::env::join_paths(std::iter::once(bin).chain(std::env::split_paths(&host_path)))
        .unwrap();
    env.daemon = Some(
        env.daemon_command()
            .env("PATH", path)
            .spawn()
            .expect("nidara-sessiond"),
    );
    let conn = connect(&env.address).await;
    wait_for_config(&conn).await;
    let get = |key: &'static str| {
        let conn = conn.clone();
        async move {
            let values: HashMap<String, OwnedValue> =
                call(&conn, "Get", &(vec![key],)).await.unwrap();
            String::try_from(values.get(key).unwrap().try_clone().unwrap()).unwrap()
        }
    };
    let apply = |key: &'static str, value: String| {
        let conn = conn.clone();
        async move {
            call::<(u64, OwnedValue)>(
                &conn,
                "Apply",
                &(key, OwnedValue::try_from(Value::from(value)).unwrap()),
            )
            .await
        }
    };
    let (_, _, raw): (u64, u64, String) = call(&conn, "Snapshot", &()).await.unwrap();
    let schema: serde_json::Value = serde_json::from_str(&raw).unwrap();

    // The zone, where tzdata is installed.
    let zone = &schema["keys"]["region.timezone"];
    if std::path::Path::new("/usr/share/zoneinfo/tzdata.zi").exists() {
        assert_eq!(zone["available"], true);
        assert_eq!(zone["value"], "Africa/Nairobi", "timedated is the home");
        let catalogue = zone["catalogue"].as_array().unwrap();
        assert!(catalogue.contains(&"America/Managua".into()));
        assert_eq!(
            error_name(
                apply("region.timezone", "Atlantis/Nowhere".into())
                    .await
                    .unwrap_err()
            ),
            "org.nidara.Config1.Error.Invalid"
        );
        apply("region.timezone", "America/Managua".into())
            .await
            .unwrap();
        let iface = timedated
            .object_server()
            .interface::<_, Timedated>(PATH)
            .await
            .unwrap();
        for n in 0..80 {
            if get("region.timezone").await == "America/Managua" {
                break;
            }
            assert!(n < 79, "the zone set was never read back");
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        assert_eq!(iface.get().await.0, "America/Managua");
        // Another writer (timedatectl): timedated's signal refreshes Config1.
        iface.get_mut().await.0 = "Asia/Manila".into();
        iface
            .get()
            .await
            .timezone_changed(iface.signal_emitter())
            .await
            .unwrap();
        for n in 0..80 {
            if get("region.timezone").await == "Asia/Manila" {
                break;
            }
            assert!(n < 79, "an external zone change was not observed");
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    } else {
        assert_eq!(zone["available"], false);
    }

    let language = &schema["keys"]["region.language"];
    assert_eq!(
        language["value"], "C",
        "a new account inherits the session LANG"
    );
    assert_eq!(language["ui"]["control"], "dropdown");
    assert_eq!(
        error_name(
            apply("region.language", "xx_YY.UTF-8".into())
                .await
                .unwrap_err()
        ),
        "org.nidara.Config1.Error.Invalid",
    );

    // The regional format: "" is the language's, no file.
    let format = &schema["keys"]["region.regionalFormat"];
    assert_eq!(format["value"], "");
    assert_eq!(format["ui"]["control"], "dropdown");
    assert_eq!(
        format["ui"]["options"][0],
        serde_json::json!({"value": "", "i18n": "settings.region.locale.regional.same"})
    );
    let file = env.dir.join("config/environment.d/nidara-locale.conf");
    assert_eq!(
        error_name(
            apply("region.regionalFormat", "xx_YY.UTF-8".into())
                .await
                .unwrap_err()
        ),
        "org.nidara.Config1.Error.Invalid",
        "only a locale the system has"
    );
    if let Some(locale) = format["values"][1].as_str() {
        apply("region.regionalFormat", locale.into()).await.unwrap();
        let written = std::fs::read_to_string(&file).unwrap();
        assert!(written.contains(&format!("LC_TIME={locale}\n")));
        assert!(written.contains(&format!("LC_MEASUREMENT={locale}\n")));
        assert!(!written.contains("LANG="), "the language is not the format");
        assert_eq!(get("region.regionalFormat").await, locale);
        apply("region.regionalFormat", String::new()).await.unwrap();
        assert!(!file.exists(), "with neither override the file is absent");

        apply("region.regionalFormat", locale.into()).await.unwrap();
        let (_, canonical) = apply("region.language", locale.into()).await.unwrap();
        assert_eq!(String::try_from(canonical).unwrap(), locale);
        let written = std::fs::read_to_string(&file).unwrap();
        assert!(written.lines().any(|line| line == format!("LANG={locale}")));
        assert!(written.lines().any(|line| line.starts_with("LANGUAGE=")));
        assert!(written.contains(&format!("LC_TIME={locale}\n")));
        apply("region.regionalFormat", String::new()).await.unwrap();
        let written = std::fs::read_to_string(&file).unwrap();
        assert!(written.lines().any(|line| line == format!("LANG={locale}")));
        assert!(!written.contains("LC_TIME="));
    }
    let before = std::fs::read_to_string(&file).unwrap();
    let missing = apply("region.language", "zh_CN.UTF-8".into())
        .await
        .unwrap_err();
    assert_eq!(
        error_name(missing.clone()),
        "org.nidara.Config1.Error.Failed"
    );
    assert!(missing.to_string().contains("fcitx5-chinese-addons"));
    assert_eq!(get("region.language").await, "en_US.UTF-8");
    assert_eq!(std::fs::read_to_string(&file).unwrap(), before);
    std::fs::write(env.dir.join("engine-installed"), "").unwrap();
    apply("region.language", "zh_CN.UTF-8".into())
        .await
        .unwrap();
    assert_eq!(get("region.language").await, "zh_CN.UTF-8");

    // Another writer (the TypeScript Settings): the file's monitor announces it.
    let proxy = zbus::Proxy::new(
        &conn,
        "org.nidara.Config",
        "/org/nidara/Config",
        "org.nidara.Config1",
    )
    .await
    .unwrap();
    let mut updated = proxy.receive_signal("Updated").await.unwrap();
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    let mut changed = proxy.receive_signal("Changed").await.unwrap();
    let external_language = if get("region.language").await == "es_MX.UTF-8" {
        "fr_FR.UTF-8"
    } else {
        "es_MX.UTF-8"
    };
    std::fs::write(
        &file,
        format!("LANG={external_language}\nLC_TIME=de_DE.UTF-8\n"),
    )
    .unwrap();
    let announced = tokio::time::timeout(Duration::from_secs(5), async {
        while let Some(signal) = updated.next().await {
            let (_, _, values): Updated = signal.body().deserialize().unwrap();
            if let Some(v) = values.get("region.regionalFormat") {
                return String::try_from(v.try_clone().unwrap()).unwrap();
            }
        }
        String::new()
    })
    .await
    .expect("an external format was never announced");
    assert_eq!(announced, "de_DE.UTF-8");
    let announced = tokio::time::timeout(Duration::from_secs(5), async {
        while let Some(signal) = changed.next().await {
            let values: HashMap<String, OwnedValue> = signal.body().deserialize().unwrap();
            if let Some(value) = values.get("region.language") {
                return <&str>::try_from(value).unwrap().to_owned();
            }
        }
        String::new()
    })
    .await
    .expect("the shell's language signal");
    assert_eq!(announced, external_language);
    assert_eq!(get("region.language").await, external_language);
}

#[tokio::test(flavor = "multi_thread")]
async fn ordinary_keys_are_unavailable_when_their_home_is_missing() {
    let mut env = setup_without(Some("text-scaling-factor"));
    env.start();
    let conn = connect(&env.address).await;
    wait_for_config(&conn).await;
    let (_, _, raw): (u64, u64, String) = call(&conn, "Snapshot", &()).await.unwrap();
    let schema: serde_json::Value = serde_json::from_str(&raw).unwrap();
    for key in [
        "accessibility.textScale",
        "input.mouse.speed",
        "input.keyboard.layout",
    ] {
        assert_eq!(schema["keys"][key]["available"], false, "{key}");
        assert!(
            schema["keys"][key].get("value").is_none(),
            "no invented effective value for {key}"
        );
    }
    assert_eq!(
        schema["keys"]["notifications.doNotDisturb"]["available"],
        true
    );
}
