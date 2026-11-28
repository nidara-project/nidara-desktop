// SPDX-License-Identifier: GPL-3.0-or-later
//! Applications1, read for the dock (DOCK.md §3, APPLICATIONS1-DOCK.md §2). The shared reader
//! (`nk_platform::applications`) subscribes to Changed and the owner first, then reads the
//! snapshot and its pages; a newer revision that arrived meanwhile rereads. This module turns
//! its records into the shell's model. Icons come on demand through the shared icon memory.
//! Every call has the connection's deadline; a failure is an explicit Unavailable, never an
//! empty dock.
use crate::model::{App, Autostart, DesktopAction, Launcher, Pin};
use nk_platform::applications::{self as service, Dict, Snapshot, Update};
pub use nk_platform::applications::{
    DEADLINE, IFACE, Icon, NAME as DEST, PATH, connect, icon_request, search,
};
use nk_platform::applications::{dict, flag, number, records, text};
use std::collections::HashMap;
use zbus::blocking::Connection;

/// The layout token of the dynamic Files pin (APPLICATIONS1-DOCK.md §6).
pub const DEFAULT_DIRECTORY: &str = "default-handler:inode/directory";

#[derive(Clone, Debug, Default, PartialEq)]
pub struct AppsState {
    pub owner: String,
    pub hyalo_epoch: String,
    pub matching_available: bool,
    pub window_matches: Box<HashMap<u64, String>>,
    pub epoch: u64,
    pub revision: u64,
    pub apps: Vec<App>,
    pub pins: Vec<Pin>,
    pub default_directory: Option<String>,
    pub capabilities: Vec<String>,
    pub icon_revision: u64,
    /// EditLayout's compare-and-swap token.
    pub layout_revision: u64,
}
impl AppsState {
    pub fn can(&self, capability: &str) -> bool {
        self.capabilities.iter().any(|c| c == capability)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum AppsUpdate {
    State(AppsState),
    Unavailable(String),
}

/// The Trash's art travels as two pseudo-ids beside the apps' (no DesktopId has this
/// shape: they end in `.desktop`), fetched with GetTrashIcon instead of GetIcon.
pub const TRASH_EMPTY: &str = "trash:empty";
pub const TRASH_FULL: &str = "trash:full";

/// Runs forever on its own thread: every state change goes to `emit`. The hydration
/// rules are the shared reader's (`nk_platform::applications`).
pub fn watch(conn: Connection, emit: impl Fn(AppsUpdate) + Send + 'static) {
    service::watch(conn, |update| {
        emit(match update {
            Update::Snapshot(snapshot) => AppsUpdate::State(state(&snapshot)),
            Update::Unavailable(reason) => AppsUpdate::Unavailable(reason),
        });
        true
    });
}

fn state(snapshot: &Snapshot) -> AppsState {
    let mut parsed = parse(
        snapshot.epoch,
        snapshot.revision,
        &snapshot.state,
        &snapshot.apps,
        snapshot.capabilities.clone(),
    );
    parsed.owner = snapshot.owner.clone();
    parsed.window_matches = Box::new(
        snapshot
            .window_matches
            .iter()
            .filter_map(|m| {
                let id = number(m, "WindowId");
                let app = text(m, "DesktopId");
                // "pending" is the service still looking: no answer yet, not "unknown".
                (text(m, "HyaloEpoch") == parsed.hyalo_epoch && text(m, "MatchKind") != "pending")
                    .then_some((id, app))
            })
            .collect(),
    );
    parsed
}

fn parse(
    epoch: u64,
    revision: u64,
    state: &Dict,
    apps: &[Dict],
    capabilities: Vec<String>,
) -> AppsState {
    let apps = apps
        .iter()
        .map(|a| App {
            id: text(a, "DesktopId"),
            raw_icon: text(a, "RawIcon"),
            generation: number(a, "Generation"),
            name: text(a, "Name"),
            startup_wm_class: text(a, "StartupWMClass"),
            flatpak_id: if text(a, "Origin") == "flatpak" {
                text(a, "OriginId")
            } else {
                String::new()
            },
            launchable: flag(a, "Launchable"),
            opens: flag(a, "SupportsFileDrop"),
            mime_types: a
                .get("MimeTypes")
                .and_then(|v| Vec::<String>::try_from(v.try_clone().ok()?).ok())
                .unwrap_or_default(),
            new_window: matches!(
                text(a, "NewWindowMode").as_str(),
                "declared-action" | "relaunch"
            ),
            actions: records(a, "Actions")
                .iter()
                .map(|d| DesktopAction {
                    id: text(d, "Id"),
                    name: text(d, "Name"),
                })
                .filter(|d| !d.id.is_empty() && !d.name.is_empty())
                .collect(),
            autostart: dict(a, "Autostart")
                .map(|d| Autostart {
                    available: flag(&d, "Available"),
                    writable: flag(&d, "Writable"),
                    enabled: flag(&d, "Enabled"),
                })
                .unwrap_or_default(),
            launcher: dict(a, "Launcher")
                .map(|d| launcher(&d))
                .unwrap_or_default(),
            visible: flag(a, "Visible"),
            is_new: flag(a, "IsNew"),
        })
        .filter(|a| !a.id.is_empty())
        .collect();
    let pins = records(state, "Layout")
        .iter()
        .filter_map(|e| {
            let key = text(e, "Key");
            match text(e, "Kind").as_str() {
                "folder" => Some(Pin::Folder {
                    key,
                    uri: text(e, "Uri"),
                    name: text(e, "Name"),
                }),
                "file" => Some(Pin::File {
                    key,
                    uri: text(e, "Uri"),
                    name: text(e, "Name"),
                }),
                "app" if key == DEFAULT_DIRECTORY && text(e, "DesktopId").is_empty() => {
                    Some(Pin::DefaultDirectory { key })
                }
                "app" => Some(Pin::App {
                    key,
                    id: text(e, "DesktopId"),
                }),
                _ => None,
            }
        })
        .collect();
    let default = text(state, "DefaultDirectoryApp");
    AppsState {
        owner: String::new(),
        hyalo_epoch: text(state, "HyaloEpoch"),
        matching_available: flag(state, "MatchingAvailable"),
        window_matches: Box::default(),
        epoch,
        revision,
        apps,
        pins,
        default_directory: (!default.is_empty()).then_some(default),
        capabilities,
        icon_revision: number(state, "IconRevision"),
        layout_revision: number(state, "LayoutRevision"),
    }
}

/// Unity's record (APPLICATIONS1-DOCK.md §5): a count or a progress only while its
/// visibility says so; a zero count is no badge.
fn launcher(d: &Dict) -> Launcher {
    let count = d.get("Count").and_then(|v| i64::try_from(v).ok());
    let progress = d.get("Progress").and_then(|v| f64::try_from(v).ok());
    Launcher {
        count: count
            .filter(|n| flag(d, "CountVisible") && *n > 0)
            .map(|n| n as u64),
        progress: progress
            .filter(|p| flag(d, "ProgressVisible") && p.is_finite())
            .map(|p| p.clamp(0., 1.)),
        urgent: flag(d, "Urgent"),
    }
}

/// No field code or no complete type list means no file drop. This is advisory;
/// Applications1 revalidates the current files and declaration before dispatch.
pub fn accepts_drop(app: &App, types: &[String]) -> bool {
    app.opens
        && !types.is_empty()
        && types.iter().all(|kind| {
            !kind.is_empty()
                && app.mime_types.iter().any(|declared| {
                    !declared.starts_with("x-scheme-handler/")
                        && gio::content_type_is_a(kind, declared)
                })
        })
}

/// A pinned folder's or file's layout key: its art comes from GetLayoutIcon, by that key.
pub fn is_place(key: &str) -> bool {
    key.starts_with("folder:") || key.starts_with("file:")
}

#[cfg(test)]
mod tests {
    use super::*;
    use zbus::zvariant::{OwnedValue, Str, Value};

    fn v<'a>(x: impl Into<Value<'a>>) -> OwnedValue {
        OwnedValue::try_from(x.into()).unwrap()
    }
    fn dict(pairs: &[(&str, OwnedValue)]) -> Dict {
        pairs
            .iter()
            .map(|(k, x)| (k.to_string(), x.try_clone().unwrap()))
            .collect()
    }

    #[test]
    fn drops_require_a_field_and_every_declared_type() {
        let mut app = App {
            opens: true,
            mime_types: vec!["application/pdf".into()],
            ..App::default()
        };
        assert!(accepts_drop(&app, &["application/pdf".into()]));
        assert!(!accepts_drop(&app, &["inode/directory".into()]));
        assert!(!accepts_drop(
            &app,
            &["application/pdf".into(), "inode/directory".into()]
        ));
        assert!(!accepts_drop(&app, &[]));
        app.mime_types = vec!["inode/directory".into()];
        assert!(accepts_drop(&app, &["inode/directory".into()]));
        app.mime_types = vec!["x-scheme-handler/tg".into(), "x-scheme-handler/file".into()];
        assert!(!accepts_drop(&app, &["inode/directory".into()]));
        app.mime_types = vec!["image/*".into(), "text/plain".into()];
        assert!(accepts_drop(
            &app,
            &["image/png".into(), "text/x-csrc".into()]
        ));
        app.opens = false; // kitty / Settings: no file field even if a MIME is present.
        assert!(!accepts_drop(&app, &["image/png".into()]));
    }

    #[test]
    fn records_become_apps_and_pins() {
        let app = dict(&[
            ("DesktopId", v("org.gnome.Maps.desktop")),
            ("Generation", v(4u64)),
            ("Name", v("Maps")),
            ("StartupWMClass", v("")),
            ("Origin", v("flatpak")),
            ("OriginId", v("org.gnome.Maps")),
            ("Launchable", v(false)),
        ]);
        let layout: Vec<Dict> = vec![
            dict(&[
                ("Key", v(DEFAULT_DIRECTORY)),
                ("Kind", v("app")),
                ("DesktopId", v("")),
            ]),
            dict(&[
                ("Key", v("app:foot.desktop")),
                ("Kind", v("app")),
                ("DesktopId", v("foot.desktop")),
            ]),
            dict(&[
                ("Key", v("folder:file:///d")),
                ("Kind", v("folder")),
                ("Uri", v("file:///d")),
                ("Name", v("d")),
            ]),
        ];
        let state = dict(&[
            ("Layout", OwnedValue::try_from(Value::from(layout)).unwrap()),
            ("DefaultDirectoryApp", v(Str::from(""))),
            ("IconRevision", v(9u64)),
        ]);
        let s = parse(3, 7, &state, &[app], vec!["catalogue".into()]);
        assert_eq!(s.apps[0].flatpak_id, "org.gnome.Maps");
        assert_eq!((s.apps[0].generation, s.apps[0].launchable), (4, false));
        assert_eq!(
            s.pins,
            [
                Pin::DefaultDirectory {
                    key: DEFAULT_DIRECTORY.into()
                },
                Pin::App {
                    key: "app:foot.desktop".into(),
                    id: "foot.desktop".into()
                },
                Pin::Folder {
                    key: "folder:file:///d".into(),
                    uri: "file:///d".into(),
                    name: "d".into()
                },
            ]
        );
        assert_eq!((s.default_directory.as_deref(), s.icon_revision), (None, 9));
        assert!(!s.can("launch"));
    }

    #[test]
    fn unity_shows_only_what_the_app_makes_visible() {
        let rec = |count: i64, cv: bool, progress: f64, pv: bool, urgent: bool| {
            launcher(&dict(&[
                ("Count", v(count)),
                ("CountVisible", v(cv)),
                ("Progress", v(progress)),
                ("ProgressVisible", v(pv)),
                ("Urgent", v(urgent)),
            ]))
        };
        assert_eq!(
            rec(4, true, 0.25, true, true),
            Launcher {
                count: Some(4),
                progress: Some(0.25),
                urgent: true
            }
        );
        assert_eq!(rec(4, false, 0.25, false, false), Launcher::default());
        assert_eq!(
            rec(0, true, 0., false, false).count,
            None,
            "zero is no badge"
        );
        assert_eq!(launcher(&Dict::new()), Launcher::default());
    }
}
