// SPDX-License-Identifier: GPL-3.0-or-later
use crate::{Client, Fault};
use gio::prelude::*;
use nidara_hyalo_ipc::{
    Fullscreen, OutputInfo, Request, Response, WindowInfo, WorkspaceInfo, client,
};
use serde_json::{Value, json};
use std::time::Duration;
use zbus::zvariant::{OwnedValue, Value as Variant};

const CONFIG: (&str, &str, &str) = (
    "org.nidara.Config",
    "/org/nidara/Config",
    "org.nidara.Config1",
);
const SURFACES: &[(&str, &str)] = &[
    ("toggleCC", "cc"),
    ("toggleControlCenter", "cc"),
    ("toggleNC", "nc"),
    ("nc", "nc"),
    ("toggleNotificationCenter", "nc"),
    ("togglePrism", "prism"),
    ("toggleSearch", "prism"),
    ("toggleAppGrid", "app-grid"),
    ("toggleOverview", "overview"),
    ("togglePlayer", "player"),
    ("toggleAgent", "agent"),
    ("toggleAbout", "about"),
    ("toggleBarOverlay", "bar-overlay"),
    ("toggleGameOverlay", "bar-overlay"),
];
const WINDOWS: &[(&str, &str)] = &[
    ("focusWindow", "focus-window"),
    ("closeWindow", "close-window"),
    ("toggleFloat", "toggle-floating"),
    ("toggleFullscreen", "fullscreen"),
    ("centerWindow", "center"),
    ("togglePin", "pin"),
    ("togglePseudo", "pseudo"),
];
/// Routed, and refused by the shell: it has no such surface yet.
const NO_SURFACE: &[&str] = &[
    "togglePrism",
    "toggleSearch",
    "togglePlayer",
    "toggleAgent",
    "toggleAbout",
    "toggleBarOverlay",
    "toggleGameOverlay",
    "focusBar",
    "setIsland",
];
const DEFERRED: &[&str] = &[
    "queryUI",
    "widgetCatalog",
    "settingsMonitor",
    "takeNetworkCancel",
    "agentNewConversation",
    "notifyComputerAction",
    "agentPointer",
    "yieldInput",
    "openWindowMenu",
    "hideForLock",
    "showAfterLock",
    "toggleGroup",
    "moveWindowOutOfGroup",
    "setLayout",
];
fn count(args: &[String], min: usize, max: usize) -> Result<(), Fault> {
    if (min..=max).contains(&args.len()) {
        Ok(())
    } else {
        Err(Fault::invalid(format!(
            "expected {min}..={max} arguments, got {}",
            args.len()
        )))
    }
}
fn shell_error(e: nidara_shell_ipc::Error) -> Fault {
    match e {
        nidara_shell_ipc::Error::ZBus(e) => e.into(),
        nidara_shell_ipc::Error::Unavailable(e) => Fault::unavailable(e),
        nidara_shell_ipc::Error::AccessDenied(e) => Fault::new("AccessDenied", e),
        nidara_shell_ipc::Error::Invalid(e) => Fault::invalid(e),
        nidara_shell_ipc::Error::Failed(e) => Fault::new("Failed", e),
    }
}
fn shell_cap<'a>(
    client: &'a Client,
    cap: &str,
) -> Result<nidara_shell_ipc::ShellProxyBlocking<'a>, Fault> {
    let shell = client.shell()?;
    if !shell.available()? || !shell.capabilities()?.iter().any(|s| s == cap) {
        return Err(Fault::unavailable(format!(
            "Shell1 capability {cap} has no renderer"
        )));
    }
    Ok(shell)
}
fn described(client: &Client) -> Result<Value, Fault> {
    let p = client.proxy(CONFIG.0, CONFIG.1, CONFIG.2)?;
    let s: String = p.call("Describe", &())?;
    serde_json::from_str(&s)
        .map_err(|e| Fault::new("Failed", format!("invalid Config1 schema: {e}")))
}
fn apply(client: &Client, key: &str, raw: &str) -> Result<Value, Fault> {
    let schema = described(client)?;
    let entry = &schema[key];
    if entry["available"] != true {
        return Err(Fault::unavailable(format!("configuration key {key}")));
    }
    let value = match entry["type"].as_str() {
        Some("boolean") => OwnedValue::from(
            raw.parse::<bool>()
                .map_err(|_| Fault::invalid("expected true or false"))?,
        ),
        Some("number") => {
            let n = raw
                .parse::<f64>()
                .map_err(|_| Fault::invalid("expected a number"))?;
            if !n.is_finite() {
                return Err(Fault::invalid("number must be finite"));
            }
            OwnedValue::from(n)
        }
        Some("string" | "enum") => {
            OwnedValue::try_from(Variant::from(raw)).map_err(|e| Fault::invalid(e.to_string()))?
        }
        _ => {
            return Err(Fault::invalid(format!(
                "unknown configuration type for {key}"
            )));
        }
    };
    let p = client.proxy(CONFIG.0, CONFIG.1, CONFIG.2)?;
    let (revision, canonical): (u64, OwnedValue) = p.call("Apply", &(key, value))?;
    Ok(json!({"key": key, "revision": revision, "value": variant_json(&canonical)?}))
}
fn variant_json(value: &OwnedValue) -> Result<Value, Fault> {
    if let Ok(v) = bool::try_from(value) {
        return Ok(json!(v));
    }
    if let Ok(v) = f64::try_from(value) {
        return Ok(json!(v));
    }
    if let Ok(v) = <&str>::try_from(value) {
        return Ok(json!(v));
    }
    Err(Fault::new("Failed", "unsupported Config1 value type"))
}

/// One request to Hyalo (nidara-hyalo-ipc), each read and write within 15 s: a screenshot on
/// a software renderer can take seconds.
fn hyalo(request: &Request) -> Result<Response, Fault> {
    client::request_within(request, Duration::from_secs(15)).map_err(|e| match e {
        client::Error::Unavailable | client::Error::Connect(_) => Fault::unavailable(e.to_string()),
        client::Error::Denied { error, .. } => Fault::new("AccessDenied", error),
        e => Fault::new("Failed", e.to_string()),
    })
}
/// What the command prints for a reply: the reply's own JSON (`{"kind": …}`).
fn printed(response: Response) -> Value {
    serde_json::to_value(response).unwrap_or(Value::Null)
}
fn io_error(e: std::io::Error) -> Fault {
    Fault::new("Failed", e.to_string())
}
fn windows() -> Result<Vec<WindowInfo>, Fault> {
    match hyalo(&Request::Windows)? {
        Response::Windows { windows } => Ok(windows),
        _ => Err(Fault::new("Failed", "missing Hyalo windows")),
    }
}
fn workspaces() -> Result<Vec<WorkspaceInfo>, Fault> {
    match hyalo(&Request::Workspaces)? {
        Response::Workspaces { workspaces } => Ok(workspaces),
        _ => Err(Fault::new("Failed", "missing Hyalo workspaces")),
    }
}
fn outputs() -> Result<Vec<OutputInfo>, Fault> {
    match hyalo(&Request::Outputs)? {
        Response::Outputs { outputs } => Ok(outputs),
        _ => Err(Fault::new("Failed", "missing Hyalo outputs")),
    }
}
fn action(command: String) -> Result<Value, Fault> {
    hyalo(&Request::Do { command }).map(printed)
}
fn words(value: &str) -> Result<&str, Fault> {
    if value.is_empty() || value.chars().any(char::is_whitespace) {
        Err(Fault::invalid("expected one non-empty argument"))
    } else {
        Ok(value)
    }
}
fn window(query: &str) -> Result<WindowInfo, Fault> {
    let all = windows()?;
    // Exact ids/addresses are stable. A name must resolve unambiguously; never
    // choose an arbitrary window when several apps/titles match.
    let id = query
        .strip_prefix("0x")
        .and_then(|s| u64::from_str_radix(s, 16).ok())
        .or_else(|| query.parse().ok());
    if let Some(id) = id {
        return all
            .into_iter()
            .find(|w| w.id == id)
            .ok_or_else(|| Fault::invalid("window id no longer exists"));
    }
    let q = query.to_lowercase();
    if q.is_empty() {
        return Err(Fault::invalid("window target is empty"));
    }
    let mut hits: Vec<_> = all
        .into_iter()
        .filter(|w| {
            [&w.app_id, &w.title]
                .iter()
                .any(|s| s.to_lowercase().contains(&q))
        })
        .collect();
    match hits.as_slice() {
        [_] => Ok(hits.remove(0)),
        [] => Err(Fault::invalid(format!("no window matching {query:?}"))),
        _ => Err(Fault::invalid(format!(
            "ambiguous window {query:?}; use an address from listWindows"
        ))),
    }
}
fn compat_windows() -> Result<Value, Fault> {
    Ok(Value::Array(windows()?.iter().map(|w| json!({
        "address": format!("0x{:x}", w.id), "class": w.app_id, "title": w.title,
        "workspace": {"id": w.workspace, "name": w.workspace.to_string()},
        "at": [w.x, w.y], "size": [w.width, w.height],
        "floating": w.floating, "fullscreen": w.fullscreen == Fullscreen::Fullscreen, "pinned": w.pinned,
        "grouped": false, "focused": w.focused
    })).collect()))
}
fn revoke() -> Result<(), Fault> {
    let schema = gio::SettingsSchemaSource::default()
        .and_then(|s| s.lookup("org.nidara.ai", true))
        .filter(|s| s.has_key("allow-computer-control"))
        .ok_or_else(|| Fault::unavailable("computer-control schema is missing"))?;
    let settings = gio::Settings::new_full(&schema, None::<&gio::SettingsBackend>, None);
    settings
        .set_boolean("allow-computer-control", false)
        .map_err(|e| Fault::new("Failed", e.to_string()))?;
    gio::Settings::sync();
    if settings.boolean("allow-computer-control") {
        return Err(Fault::new("Failed", "revocation was not applied"));
    }
    Ok(())
}

pub fn run(client: &Client, argv: &[String]) -> Result<String, Fault> {
    let cmd = argv[0].as_str();
    let a = &argv[1..];
    if let Some((_, surface)) = SURFACES.iter().find(|(n, _)| *n == cmd) {
        count(a, 0, 1)?;
        if a.first().is_some_and(|s| s != "keyboard") {
            return Err(Fault::invalid("only optional argument is keyboard"));
        }
        shell_cap(client, &format!("surface:{surface}"))?
            .toggle_surface(surface, !a.is_empty())
            .map_err(shell_error)?;
        return Ok("ok".into());
    }
    if let Some((_, verb)) = WINDOWS.iter().find(|(n, _)| *n == cmd) {
        count(a, 1, 1)?;
        let w = window(&a[0])?;
        let id = w.id;
        action(format!("{verb} {id}"))?;
        if cmd == "focusWindow" && !window(&format!("0x{id:x}"))?.focused {
            return Err(Fault::new(
                "Failed",
                "Hyalo did not focus the requested window",
            ));
        }
        return Ok("ok".into());
    }
    let value = match cmd {
        "listApps" | "launchApp" | "openFolder" => {
            return crate::applications::run(client, cmd, a);
        }
        "listActions" => {
            count(a, 0, 0)?;
            return Ok(catalogue().to_string());
        }
        "disableComputerControl" => {
            count(a, 0, 0)?;
            // Stop locally even when the daemon is gone. Also withdraw a pending
            // grant on the running daemon, even if the local write was a no-op.
            let local = revoke();
            if client.bus().is_ok() {
                match client.proxy(CONFIG.0, CONFIG.1, CONFIG.2) {
                    // Once an owner exists, a missing method or an uncertain
                    // response cannot prove it dropped the outstanding grant.
                    Ok(p) => p.call::<_, _, ()>("RevokeComputerControl", &())?,
                    Err(e) if e.code == "Unavailable" => (),
                    Err(e) => return Err(e),
                }
            } else {
                eprintln!("nidara-ipc: no session bus, only the local stop could be checked");
            }
            local?;
            return Ok("computer-control disabled".into());
        }
        "openSettings" | "toggleSettings" | "settingsPage" | "settingsApp" => {
            count(
                a,
                usize::from(cmd == "settingsPage" || cmd == "settingsApp"),
                1,
            )?;
            let value = a.first().map(String::as_str).unwrap_or("");
            shell_cap(client, "settings")?
                .open_settings(
                    if cmd == "settingsPage" { value } else { "" },
                    if cmd == "settingsApp" { value } else { "" },
                )
                .map_err(shell_error)?;
            return Ok("ok".into());
        }
        "focusBar" | "focusDock" => {
            count(a, 0, 0)?;
            let s = if cmd == "focusBar" { "bar" } else { "dock" };
            shell_cap(client, &format!("focus:{s}"))?
                .focus_surface(s)
                .map_err(shell_error)?;
            return Ok("ok".into());
        }
        "captureArea" => {
            count(a, 1, 1)?;
            let copy = match a[0].as_str() {
                "copy" => true,
                "save" => false,
                _ => return Err(Fault::invalid("expected copy or save")),
            };
            shell_cap(client, "capture:area")?
                .capture_area(copy)
                .map_err(shell_error)?;
            return Ok("ok".into());
        }
        "setIsland" => {
            count(a, 1, 1)?;
            let mode = match a[0].as_str() {
                "closed" | "close" | "none" | "" => "",
                "agent" | "overview" | "player" | "battery" => &a[0],
                _ => return Err(Fault::invalid("unknown island mode")),
            };
            shell_cap(client, "island")?
                .set_island(mode)
                .map_err(shell_error)?;
            return Ok("ok".into());
        }
        "describeConfig" => {
            count(a, 0, 0)?;
            described(client)?
        }
        "getConfig" => {
            count(a, 0, 1)?;
            let p = client.proxy(CONFIG.0, CONFIG.1, CONFIG.2)?;
            let values: std::collections::HashMap<String, OwnedValue> = p.call("Get", &(a,))?;
            if let Some(key) = a.first() {
                json!({"key":key,"value":variant_json(values.get(key).ok_or_else(|| Fault::new("Failed", "missing Config1 key"))?)?})
            } else {
                let mut out = serde_json::Map::new();
                for (k, v) in values {
                    out.insert(k, variant_json(&v)?);
                }
                Value::Object(out)
            }
        }
        "setConfig" => {
            count(a, 2, usize::MAX)?;
            apply(client, &a[0], &a[1..].join(" "))?
        }
        "setWallpaper" | "set-wallpaper" | "settingsWallpaper" => {
            if cmd == "settingsWallpaper" {
                count(a, 2, 3)?;
                match a[0].as_str() {
                    "preview" => {
                        return Err(Fault::unavailable(
                            "wallpaper preview has no ephemeral Config1 API",
                        ));
                    }
                    "transition" => {
                        count(a, 2, 2)?;
                        apply(client, "wallpaper.transition", &a[1])?
                    }
                    "set" => {
                        count(a, 3, 3)?;
                        wallpaper(client, &a[1], Some(&a[2]))?
                    }
                    _ => {
                        return Err(Fault::invalid(
                            "settingsWallpaper expects set, transition or preview",
                        ));
                    }
                }
            } else {
                count(a, 1, 2)?;
                wallpaper(client, &a[0], a.get(1).map(String::as_str))?
            }
        }
        "listWindows" => {
            count(a, 0, 0)?;
            compat_windows()?
        }
        "listWorkspaces" => {
            count(a, 0, 0)?;
            Value::Array(workspaces()?.iter().map(|w| json!({"id":w.id,"name":w.name,"monitor":w.output,"windows":w.windows,"active":w.focused,"special":w.special})).collect())
        }
        "reloadCompositor" | "reloadHyprland" => {
            count(a, 0, 0)?;
            printed(hyalo(&Request::ReloadConfig)?)
        }
        "focusDirection" => {
            count(a, 1, 1)?;
            let d = match a[0].as_str() {
                "l" | "left" => "left",
                "r" | "right" => "right",
                "u" | "up" => "up",
                "d" | "down" => "down",
                _ => return Err(Fault::invalid("expected left/right/up/down")),
            };
            action(format!("focus {d}"))?
        }
        "switchApps" | "switchWindows" => {
            count(a, 0, 1)?;
            let way = match a.first().map(String::as_str) {
                None | Some("next") => "next",
                Some("prev") => "prev",
                _ => return Err(Fault::invalid("expected next or prev")),
            };
            let what = if cmd == "switchApps" {
                "apps"
            } else {
                "windows"
            };
            action(format!("switch-{what} {way}"))?
        }
        "focusWorkspace" => {
            count(a, 1, 1)?;
            let target = match a[0].as_str() {
                "+1" => "e+1",
                "-1" => "e-1",
                s => words(s)?,
            };
            action(format!("workspace {target}"))?
        }
        "moveWindowToWorkspace" => {
            count(a, 2, 2)?;
            let w = window(&a[0])?;
            let ws = words(&a[1])?;
            action(format!("move-to-workspace-silent {ws} {}", w.id))?
        }
        "sendWindowToSpecial" => {
            count(a, 0, 2)?;
            let name = words(a.first().map(String::as_str).unwrap_or("magic"))?
                .trim_start_matches("special:");
            let name = words(name)?;
            let id = if let Some(q) = a.get(1) {
                window(q)?.id.to_string()
            } else {
                String::new()
            };
            action(format!("move-to-special {name} {id}"))?
        }
        "getWorkspaceMode" => {
            count(a, 1, 1)?;
            let id = a[0]
                .parse::<i64>()
                .map_err(|_| Fault::invalid("expected workspace id"))?;
            let mode = workspaces()?
                .iter()
                .find(|w| i64::from(w.id) == id)
                .map(|w| w.mode.as_str())
                .ok_or_else(|| Fault::invalid("workspace not found"))?;
            return Ok(mode.into());
        }
        "setWorkspaceMode" => {
            count(a, 2, 2)?;
            let id = a[0]
                .parse::<i32>()
                .map_err(|_| Fault::invalid("expected workspace id"))?;
            if !["floating", "tiling", "default"].contains(&a[1].as_str()) {
                return Err(Fault::invalid("expected floating/tiling/default"));
            }
            action(format!("set-workspace-mode {id} {}", a[1]))?
        }
        "toggleWorkspaceMode" => {
            count(a, 0, 1)?;
            let id = a
                .first()
                .map(|s| s.parse::<i32>())
                .transpose()
                .map_err(|_| Fault::invalid("expected workspace id"))?;
            action(format!(
                "toggle-workspace-mode {}",
                id.map(|n| n.to_string()).unwrap_or_default()
            ))?
        }
        "screenshot" => {
            count(a, 0, 1)?;
            let path = std::path::absolute(a.first().cloned().unwrap_or_else(|| {
                format!(
                    "/tmp/nidara-shot-{}-{}.png",
                    std::process::id(),
                    std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .unwrap_or_default()
                        .as_nanos()
                )
            }))
            .map_err(io_error)?;
            let output = workspaces()?
                .into_iter()
                .find(|w| w.focused)
                .map(|w| w.output);
            let asked = Request::Screenshot {
                path: path
                    .to_str()
                    .ok_or_else(|| Fault::invalid("screenshot path is not UTF-8"))?
                    .into(),
                output,
            };
            hyalo(&asked)?;
            return Ok(path.to_string_lossy().into());
        }
        "dumpState" => {
            count(a, 0, 0)?;
            // A missing renderer is explicit, not a fabricated all-closed shell.
            let shell = match client.shell() {
                Ok(s) => {
                    let capabilities = s.capabilities()?;
                    let notifications = if capabilities.iter().any(|c| c == "notifications:banners")
                    {
                        serde_json::from_str::<Value>(
                            &s.get_notification_state().map_err(shell_error)?,
                        )
                        .map_err(|e| Fault::new("Failed", e.to_string()))?
                    } else {
                        Value::Null
                    };
                    json!({"available":s.available()?,"capabilities":capabilities,"state":s.get_state().map_err(shell_error)?,"notifications":notifications})
                }
                Err(e) if e.code == "Unavailable" => {
                    json!({"available":false,"capabilities":[],"state":null})
                }
                Err(e) => return Err(e),
            };
            json!({"session":"rust","shell":shell,"compositor":"hyalo", "windows":windows()?, "workspaces":workspaces()?, "monitors":outputs()?})
        }
        c if DEFERRED.contains(&c) => {
            return Err(Fault::unavailable(format!(
                "{cmd} is not implemented in the Rust session; Applications1, native UI and helper migration are separate work"
            )));
        }
        _ => {
            return Err(Fault::invalid(format!(
                "unknown command {cmd:?}; see listActions"
            )));
        }
    };
    Ok(value.to_string())
}
fn wallpaper(client: &Client, path: &str, transition: Option<&str>) -> Result<Value, Fault> {
    // Config1 has per-key transactions, not an atomic multi-key write. Each Apply
    // answers only after its own validation/policy; never pretend to preview.
    if let Some(t) = transition {
        apply(client, "wallpaper.transition", t)?;
    }
    let path = if path.starts_with("file://") {
        path.to_string()
    } else {
        std::path::absolute(path)
            .map_err(io_error)?
            .to_string_lossy()
            .into()
    };
    apply(client, "wallpaper.current", &path)
}
fn catalogue() -> Value {
    let mut c = serde_json::Map::new();
    for (name, surface) in SURFACES {
        c.insert(
            (*name).into(),
            json!({"route":"Shell1","desc":format!("Toggle {surface}; optional keyboard argument; requires its renderer"),"capability":format!("surface:{surface}")}),
        );
    }
    for (name, _) in WINDOWS {
        c.insert((*name).into(),json!({"route":"Hyalo","desc":"Target window by address or unambiguous app/title; consent enforced by Hyalo"}));
    }
    for (route, names) in [
        (
            "Config1",
            "describeConfig getConfig setConfig setWallpaper set-wallpaper settingsWallpaper",
        ),
        (
            "Hyalo",
            "listWindows listWorkspaces reloadCompositor reloadHyprland focusDirection switchApps switchWindows focusWorkspace moveWindowToWorkspace sendWindowToSpecial getWorkspaceMode setWorkspaceMode toggleWorkspaceMode screenshot",
        ),
        (
            "Shell1",
            "openSettings toggleSettings settingsPage settingsApp focusBar focusDock captureArea setIsland",
        ),
        ("Applications1", "listApps launchApp openFolder"),
        ("local", "disableComputerControl listActions dumpState"),
    ] {
        for name in names.split_whitespace() {
            c.insert(name.into(), json!({"route":route}));
        }
    }
    for name in DEFERRED {
        c.insert(
            (*name).into(),
            json!({"route":"unavailable","available":false,"desc":"Unavailable in Rust; implementation is separate work"}),
        );
    }
    for (name, description) in [
        (
            "describeConfig",
            "Describe Config1 keys, types, constraints and current values",
        ),
        (
            "getConfig",
            "getConfig [key]: read one or all Config1 values",
        ),
        (
            "setConfig",
            "setConfig <key> <value>: Config1 validates and authorizes the write; returns revision and canonical value",
        ),
        (
            "setWallpaper",
            "setWallpaper <path> [transition]: Config1 writes; transition and current are separate per-key operations",
        ),
        ("set-wallpaper", "Alias of setWallpaper"),
        (
            "settingsWallpaper",
            "settingsWallpaper set <path> <transition> | transition <name>; preview is Unavailable",
        ),
        (
            "listApps",
            "List visible launchable Applications1 apps with exact desktop IDs",
        ),
        (
            "launchApp",
            "launchApp <name-or-id> [--new-window|--action=ID|URI...]; waits for dispatch, never focus confirmation",
        ),
        (
            "openFolder",
            "openFolder [path]: open a folder, or the home folder, in the person's own choice of file manager",
        ),
        (
            "listWindows",
            "List windows with address, class, title, workspace, geometry, flags and focus",
        ),
        (
            "listWorkspaces",
            "List workspaces with id, name, monitor, window count, active and special flags",
        ),
        (
            "reloadCompositor",
            "Reload Hyalo's existing configuration; public like its file watcher",
        ),
        (
            "reloadHyprland",
            "Compatibility alias of reloadCompositor; native route targets Hyalo",
        ),
        (
            "focusDirection",
            "focusDirection <left|right|up|down|l|r|u|d>",
        ),
        (
            "switchApps",
            "switchApps [next|prev]: go to the application used before, or from the last one, as Alt+Tab",
        ),
        (
            "switchWindows",
            "switchWindows [next|prev]: go to another window of the application in use",
        ),
        (
            "focusWorkspace",
            "focusWorkspace <id|+1|-1|previous|name:NAME>",
        ),
        (
            "moveWindowToWorkspace",
            "moveWindowToWorkspace <window> <workspace>; does not follow the moved window",
        ),
        (
            "sendWindowToSpecial",
            "sendWindowToSpecial [name] [window]; default magic and focused window",
        ),
        (
            "getWorkspaceMode",
            "getWorkspaceMode <id>: read floating/tiling",
        ),
        (
            "setWorkspaceMode",
            "setWorkspaceMode <id> <floating|tiling|default>",
        ),
        (
            "toggleWorkspaceMode",
            "toggleWorkspaceMode [id]; defaults to focused workspace",
        ),
        (
            "screenshot",
            "screenshot [path]: focused output to PNG; Hyalo enforces control and screenshot consent",
        ),
        (
            "openSettings",
            "Present native Settings via Shell1; requires the settings capability",
        ),
        ("toggleSettings", "Alias of openSettings"),
        (
            "settingsPage",
            "settingsPage <page>: present Settings on a page via Shell1",
        ),
        (
            "settingsApp",
            "settingsApp <desktop-id>: present Settings on an app via Shell1",
        ),
        (
            "focusBar",
            "Walk the native bar by keyboard; requires focus:bar capability",
        ),
        (
            "focusDock",
            "Walk the native dock by keyboard; requires focus:dock capability",
        ),
        (
            "captureArea",
            "captureArea <copy|save>: the person draws an area of the screen; its picture goes to the clipboard or to Pictures",
        ),
        (
            "setIsland",
            "setIsland <closed|agent|overview|player|battery>: exact island state; requires island capability",
        ),
        (
            "disableComputerControl",
            "Revoke computer control unconditionally; works with no renderer",
        ),
        (
            "listActions",
            "Describe native command routes and required capabilities; no service needed",
        ),
        (
            "dumpState",
            "Read native compositor and renderer state; absent renderer is explicitly unavailable",
        ),
    ] {
        c[name]["desc"] = json!(description);
    }
    for name in NO_SURFACE {
        c[*name]["available"] = json!(false);
    }
    for a in nidara_actions::ACTIONS {
        c[a.name]["risk"] = json!(a.risk.name());
    }
    Value::Object(c)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    /// A new action is given to the Assistant, or kept from it, on purpose.
    #[test]
    fn every_served_action_says_whether_the_assistant_gets_it() {
        let catalogue = catalogue();
        let served: BTreeSet<&str> = catalogue
            .as_object()
            .unwrap()
            .iter()
            .filter(|(_, a)| a["available"] != false)
            .map(|(name, _)| name.as_str())
            .collect();
        let decided: BTreeSet<&str> = nidara_actions::ACTIONS
            .iter()
            .map(|a| a.name)
            .chain(nidara_actions::NOT_OFFERED.iter().map(|(name, _)| *name))
            .collect();
        assert_eq!(served, decided);
        assert_eq!(catalogue["closeWindow"]["risk"], "destructive");
        assert!(catalogue["captureArea"].get("risk").is_none());
    }
}
