// SPDX-License-Identifier: GPL-3.0-or-later
//! What each dock menu holds (APPLICATIONS1-DOCK.md §8 "Clicks, menus and keyboard",
//! DOCK.md §8): the rows and what each one asks for. Pure: the dock draws the rows with
//! the kit's action menu and sends the chosen command to the hub, which re-reads the
//! window or app before acting. Every capability shown is one a service confirmed.
use crate::geometry::Position;
use crate::model::{App, Item, Kind};
use crate::prefs::Prefs;
use std::collections::HashMap;

/// A row's text: a catalogue key, or the app's or window's own words.
#[derive(Clone, Debug, PartialEq)]
pub enum Label {
    Key(&'static str),
    Text(String),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Mark {
    Plain,
    Check(bool),
    Radio(bool),
    Separator,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Launch {
    Activate,
    NewWindow,
    Action(String),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Command {
    None,
    Launch {
        id: String,
        generation: u64,
        mode: Launch,
    },
    /// A Hyalo window verb: focus-window (which also restores a minimized window), minimize,
    /// close-window. Never `unminimize`: it brings a window back without the focus.
    Window {
        verb: &'static str,
        id: u64,
    },
    /// A close request to each window: the app may still ask to save.
    CloseAll(Vec<u64>),
    Pin {
        id: String,
    },
    /// Pin dropped folders and files (`(uri, is a folder)`, in order) before `before` in
    /// their section (None: at its end).
    PinPlaces {
        places: Vec<(String, bool)>,
        before: Option<String>,
    },
    /// Files dropped on an app: it opens them.
    OpenWith {
        id: String,
        generation: u64,
        uris: Vec<String>,
    },
    /// Pin a running app at a place in the pinned section, before `before` (None: at its
    /// end): a drag that drops it there.
    PinAt {
        id: String,
        before: Option<String>,
    },
    Unpin {
        key: String,
    },
    /// A pin moved before another (`None`: to the end of the pins), by a drag.
    Move {
        key: String,
        before: Option<String>,
    },
    Autostart {
        id: String,
        generation: u64,
        enabled: bool,
    },
    OpenFolder(String),
    OpenFile(String),
    OpenTrash,
    EmptyTrash,
    /// A Config1 dock key and the value to apply.
    Pref {
        key: &'static str,
        value: PrefValue,
    },
    DockSettings,
    /// An app's own page in Settings.
    AppSettings(String),
    /// The app menu's desktops, opened in its place.
    Desktops,
    MoveTo {
        id: u64,
        desktop: i32,
    },
    /// A row of the bar's system menu; `confirmed` once its confirmation was answered
    /// (log out, restart and shut down ask first).
    System {
        action: System,
        confirmed: bool,
    },
    /// A row of a tray item's menu (tray.rs), in the menu session `token` at `revision`:
    /// a submenu opens in its place, any other row is clicked.
    Tray {
        token: String,
        revision: u32,
        id: i32,
        submenu: bool,
    },
}

/// What the bar's system menu does (the TS `SystemMenu.tsx`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum System {
    About,
    Settings,
    Lock,
    Suspend,
    Logout,
    Restart,
    Shutdown,
}
impl System {
    /// The text of its row.
    pub(crate) fn label(self) -> &'static str {
        match self {
            System::About => "bar.system-menu.about",
            System::Settings => "bar.system-menu.settings",
            System::Lock => "bar.system-menu.lock",
            System::Suspend => "bar.system-menu.suspend",
            System::Logout => "bar.system-menu.logout",
            System::Restart => "bar.system-menu.restart",
            System::Shutdown => "bar.system-menu.shutdown",
        }
    }
    /// The glyph before its row (the icon spec, `assets/icons/nidara/SPEC.md`).
    pub(crate) fn icon(self) -> &'static str {
        match self {
            System::About => "nd-dialog-information",
            System::Settings => "nd-preferences-desktop",
            System::Lock => "nd-system-lock-screen",
            System::Suspend => "nd-system-suspend",
            System::Logout => "nd-system-log-out",
            System::Restart => "nd-system-reboot",
            System::Shutdown => "nd-system-shutdown",
        }
    }
    /// Ends the session or the machine: asked first.
    pub fn asks(self) -> bool {
        matches!(self, System::Logout | System::Restart | System::Shutdown)
    }
}

/// The system menu: about, settings, lock and suspend, then the three that end
/// something. About opens a separate window. Settings is offered when it can be reached.
pub fn system_menu(can_settings: bool) -> Vec<Row> {
    let sys = |action: System, enabled| Row {
        enabled,
        icon: Some(action.icon()),
        ..row(
            Label::Key(action.label()),
            Command::System {
                action,
                confirmed: !action.asks(),
            },
        )
    };
    vec![
        sys(System::About, true),
        separator(),
        sys(System::Settings, can_settings),
        separator(),
        sys(System::Lock, true),
        sys(System::Suspend, true),
        separator(),
        sys(System::Logout, true),
        sys(System::Restart, true),
        sys(System::Shutdown, true),
    ]
}

/// The window the bar's app name stands for, as Hyalo last reported it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AppWindow {
    pub id: u64,
    pub app: String,
    /// The app's entry, when Settings has a page for it.
    pub settings: Option<String>,
    pub maximized: bool,
    pub floating: bool,
    pub pinned: bool,
    pub workspace: i32,
    /// Every window of the app, for Quit.
    pub all: Vec<u64>,
}

/// The menu of the app the bar names: its window's size and place, the desktop it goes to,
/// the app's page in Settings, and last what closes.
pub fn window_menu(w: &AppWindow, can_settings: bool) -> Vec<Row> {
    let verb = |label, verb| row(Label::Key(label), Command::Window { verb, id: w.id });
    let mut rows = vec![
        verb("bar.window-menu.minimize", "minimize"),
        Row {
            mark: Mark::Check(w.maximized),
            ..verb("bar.window-menu.maximize", "maximize")
        },
        verb("bar.window-menu.fullscreen", "fullscreen"),
        separator(),
        Row {
            mark: Mark::Radio(w.floating),
            ..verb("workspace.mode.floating", "float")
        },
        Row {
            mark: Mark::Radio(!w.floating),
            ..verb("workspace.mode.tiling", "tile")
        },
    ];
    // Only a free window has a place of its own to be centred or kept in.
    if w.floating {
        rows.push(verb("bar.window-menu.center", "center"));
        rows.push(Row {
            mark: Mark::Check(w.pinned),
            ..verb("bar.window-menu.pin", "pin")
        });
    }
    rows.push(separator());
    rows.push(row(
        Label::Text(format!("{}…", crate::i18n::text("bar.window-menu.move-to"))),
        Command::Desktops,
    ));
    if let Some(id) = w.settings.as_ref().filter(|_| can_settings) {
        rows.push(separator());
        rows.push(row(
            Label::Key("bar.window-menu.app-settings"),
            Command::AppSettings(id.clone()),
        ));
    }
    rows.push(separator());
    rows.push(verb("bar.window-menu.close", "close-window"));
    rows.push(row(
        Label::Text(crate::i18n::text("bar.window-menu.quit").replace("%s", &w.app)),
        Command::CloseAll(w.all.clone()),
    ));
    rows
}

/// The desktops the window can go to: every one but its own. It opens in the app menu's place.
pub fn desktops_menu(w: &AppWindow, count: i32) -> Vec<Row> {
    let word = crate::i18n::text("overview.workspace");
    (1..=count)
        .filter(|n| *n != w.workspace)
        .map(|desktop| {
            row(
                Label::Text(format!("{word} {desktop}")),
                Command::MoveTo { id: w.id, desktop },
            )
        })
        .collect()
}

impl System {
    pub(crate) fn alert_labels(self) -> Option<(&'static str, &'static str)> {
        Some(match self {
            Self::Logout => (
                "bar.system-menu.confirm.logout",
                "bar.system-menu.confirm.action.logout",
            ),
            Self::Restart => (
                "bar.system-menu.confirm.restart",
                "bar.system-menu.confirm.action.restart",
            ),
            Self::Shutdown => (
                "bar.system-menu.confirm.shutdown",
                "bar.system-menu.confirm.action.shutdown",
            ),
            _ => return None,
        })
    }

    pub(crate) fn command(self) -> Option<&'static [&'static str]> {
        Some(match self {
            Self::Lock => &["nidara-lock"],
            Self::Suspend => &["systemctl", "suspend"],
            Self::Logout => &["uwsm", "stop"],
            Self::Restart => &["systemctl", "reboot"],
            Self::Shutdown => &["systemctl", "poweroff"],
            _ => return None,
        })
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum PrefValue {
    Bool(bool),
    Text(&'static str),
    /// The separator's size gesture.
    Number(f64),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub label: Label,
    /// The interface glyph before it (`nd-…`): every command of a menu has one, or none.
    pub icon: Option<&'static str>,
    pub mark: Mark,
    pub enabled: bool,
    pub command: Command,
}
fn row(label: Label, command: Command) -> Row {
    Row {
        label,
        icon: None,
        mark: Mark::Plain,
        enabled: true,
        command,
    }
}
fn separator() -> Row {
    Row {
        label: Label::Text(String::new()),
        icon: None,
        mark: Mark::Separator,
        enabled: false,
        command: Command::None,
    }
}

/// What the app menu needs besides the item: the catalogue record, window titles, and
/// which services are there.
pub struct Context<'a> {
    pub app: Option<&'a App>,
    pub titles: &'a HashMap<u64, String>,
    pub can_launch: bool,
    pub can_edit_layout: bool,
    pub can_autostart: bool,
    pub can_open_directory: bool,
    pub can_open_file: bool,
    /// The Trash can be emptied here (its backend is GIO's trash:///).
    pub can_empty_trash: bool,
    pub trash_full: bool,
}

/// The rows of one item's menu, separators only between groups that have rows.
pub fn item_menu(item: &Item, cx: &Context) -> Vec<Row> {
    let mut groups: Vec<Vec<Row>> = vec![];
    match &item.kind {
        Kind::Separator => return vec![],
        Kind::Trash => {
            groups.push(vec![row(Label::Key("dock.menu.open"), Command::OpenTrash)]);
            groups.push(vec![Row {
                enabled: cx.can_empty_trash && cx.trash_full,
                ..row(
                    Label::Key("settings.dock.dockitem.empty-trash"),
                    Command::EmptyTrash,
                )
            }]);
        }
        Kind::Folder { uri } | Kind::File { uri } => {
            let (enabled, open) = match &item.kind {
                Kind::Folder { .. } => (cx.can_open_directory, Command::OpenFolder(uri.clone())),
                _ => (cx.can_open_file, Command::OpenFile(uri.clone())),
            };
            groups.push(vec![Row {
                enabled,
                ..row(Label::Key("dock.menu.open"), open)
            }]);
            if cx.can_edit_layout {
                groups.push(vec![unpin(item)]);
            }
        }
        Kind::Minimized { window, .. } => {
            groups.push(vec![row(
                Label::Key("dock.menu.restore"),
                Command::Window {
                    verb: "focus-window",
                    id: *window,
                },
            )]);
            groups.push(vec![row(
                Label::Key("dock.menu.close-window"),
                Command::Window {
                    verb: "close-window",
                    id: *window,
                },
            )]);
        }
        Kind::MissingApp { .. } => {
            if cx.can_edit_layout {
                groups.push(vec![unpin(item)]);
            }
        }
        Kind::App { .. } | Kind::Unknown { .. } => app_menu(item, cx, &mut groups),
    }
    let mut rows = vec![];
    for g in groups.into_iter().filter(|g| !g.is_empty()) {
        if !rows.is_empty() {
            rows.push(separator());
        }
        rows.extend(g);
    }
    rows
}

fn unpin(item: &Item) -> Row {
    row(
        Label::Key("settings.dock.dockitem.unpin"),
        Command::Unpin {
            key: item.key.clone(),
        },
    )
}

fn app_menu(item: &Item, cx: &Context, groups: &mut Vec<Vec<Row>>) {
    let launchable = match (&item.kind, cx.app) {
        (Kind::App { launchable, .. }, Some(_)) => *launchable && cx.can_launch,
        _ => false,
    };
    let launch = |mode: Launch| match (&item.kind, cx.app) {
        (Kind::App { id, generation, .. }, Some(_)) => Command::Launch {
            id: id.clone(),
            generation: *generation,
            mode,
        },
        _ => Command::None,
    };
    // Open, new window, the entry's own actions.
    let mut start = vec![];
    if launchable && !item.running() {
        start.push(row(Label::Key("dock.menu.open"), launch(Launch::Activate)));
    }
    if let Some(app) = cx.app.filter(|_| launchable) {
        if app.new_window {
            start.push(row(
                Label::Key("dock.menu.new-window"),
                launch(Launch::NewWindow),
            ));
        }
        for a in &app.actions {
            // The new-window action is the row above, under the desktop's own words.
            if app.new_window && (a.id.eq_ignore_ascii_case("new-window") || a.id == "NewWindow") {
                continue;
            }
            start.push(row(
                Label::Text(a.name.clone()),
                launch(Launch::Action(a.id.clone())),
            ));
        }
    }
    groups.push(start);
    // Its windows, most recent first: a visible one is focused, a minimized one restored.
    let title = |id: &u64| {
        cx.titles
            .get(id)
            .filter(|t| !t.trim().is_empty())
            .cloned()
            .unwrap_or_else(|| item.label.clone())
    };
    let mut windows: Vec<Row> = item
        .windows
        .iter()
        .map(|id| {
            row(
                Label::Text(title(id)),
                Command::Window {
                    verb: "focus-window",
                    id: *id,
                },
            )
        })
        .collect();
    windows.extend(item.minimized.iter().map(|id| {
        row(
            Label::Text(title(id)),
            Command::Window {
                verb: "focus-window",
                id: *id,
            },
        )
    }));
    groups.push(windows);
    let mut state = vec![];
    if let Some(id) = item.windows.first() {
        state.push(row(
            Label::Key("dock.menu.minimize"),
            Command::Window {
                verb: "minimize",
                id: *id,
            },
        ));
    }
    if let Some(id) = item.minimized.first() {
        state.push(row(
            Label::Key("dock.menu.restore"),
            Command::Window {
                verb: "focus-window",
                id: *id,
            },
        ));
    }
    groups.push(state);
    // Keep / remove, and starting at login.
    let mut keep = vec![];
    if cx.can_edit_layout {
        match &item.kind {
            Kind::App { pinned: true, .. } => keep.push(unpin(item)),
            Kind::App { id, .. } => keep.push(row(
                Label::Key("settings.dock.dockitem.keep"),
                Command::Pin { id: id.clone() },
            )),
            _ => {}
        }
    }
    if let (Some(app), Kind::App { id, generation, .. }) = (cx.app, &item.kind)
        && cx.can_autostart
        && app.autostart.available
    {
        keep.push(Row {
            mark: Mark::Check(app.autostart.enabled),
            enabled: app.autostart.writable,
            ..row(
                Label::Key("dock.menu.open-at-login"),
                Command::Autostart {
                    id: id.clone(),
                    generation: *generation,
                    enabled: !app.autostart.enabled,
                },
            )
        });
    }
    groups.push(keep);
    let all: Vec<u64> = item
        .windows
        .iter()
        .chain(&item.minimized)
        .copied()
        .collect();
    groups.push(match all.as_slice() {
        [] => vec![],
        [only] => vec![row(
            Label::Key("dock.menu.close-window"),
            Command::Window {
                verb: "close-window",
                id: *only,
            },
        )],
        _ => vec![row(
            Label::Key("settings.dock.dockitem.close-all"),
            Command::CloseAll(all),
        )],
    });
}

/// The menu of the separator and the dock's empty space: its own preferences, each shown
/// as Config1 last confirmed it.
pub fn dock_menu(prefs: &Prefs, can_settings: bool) -> Vec<Row> {
    let check = |label, key, on: bool| Row {
        mark: Mark::Check(on),
        ..row(
            Label::Key(label),
            Command::Pref {
                key,
                value: PrefValue::Bool(!on),
            },
        )
    };
    let side = |label, value: &'static str, position: Position| Row {
        mark: Mark::Radio(prefs.position == position),
        ..row(
            Label::Key(label),
            Command::Pref {
                key: "dock.position",
                value: PrefValue::Text(value),
            },
        )
    };
    vec![
        check("settings.dock.autohide", "dock.autoHide", prefs.auto_hide),
        check(
            "settings.dock.magnification",
            "dock.magnification",
            prefs.magnification,
        ),
        check(
            "settings.dock.indicators",
            "dock.indicators",
            prefs.indicators,
        ),
        separator(),
        side("settings.dock.opt.bottom", "bottom", Position::Bottom),
        side("settings.dock.opt.left", "left", Position::Left),
        side("settings.dock.opt.right", "right", Position::Right),
        separator(),
        Row {
            enabled: can_settings,
            ..row(Label::Key("dock.menu.dock-settings"), Command::DockSettings)
        },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The bar's app menu: each row acts on the window it was opened for, says how that window
    /// is, and Quit reaches every window of the app.
    #[test]
    fn the_app_menu_names_its_window_and_quits_the_app() {
        let mut w = AppWindow {
            id: 7,
            app: "Files".into(),
            settings: Some("nidara-files.desktop".into()),
            floating: true,
            workspace: 2,
            all: vec![7, 9],
            ..Default::default()
        };
        let mark = |rows: &[Row], verb: &str| {
            let row = rows
                .iter()
                .find(|r| matches!(&r.command, Command::Window { verb: v, id: 7 } if *v == verb));
            row.map(|r| r.mark)
        };
        let rows = window_menu(&w, true);
        assert_eq!(mark(&rows, "float"), Some(Mark::Radio(true)));
        assert_eq!(mark(&rows, "tile"), Some(Mark::Radio(false)));
        assert_eq!(mark(&rows, "pin"), Some(Mark::Check(false)));
        let quit = rows.last().unwrap();
        assert_eq!(quit.command, Command::CloseAll(vec![7, 9]));
        assert!(matches!(&quit.label, Label::Text(t) if t.contains("Files")));
        let settings = Command::AppSettings("nidara-files.desktop".into());
        assert!(rows.iter().any(|r| r.command == settings));

        w.floating = false;
        let rows = window_menu(&w, false);
        assert_eq!(
            mark(&rows, "pin"),
            None,
            "a tiled window has no place of its own"
        );
        assert!(rows.iter().all(|r| r.command != settings));
        let to: Vec<_> = desktops_menu(&w, 3)
            .into_iter()
            .map(|r| r.command)
            .collect();
        let go = |desktop| Command::MoveTo { id: 7, desktop };
        assert_eq!(to, [go(1), go(3)], "every desktop but its own");
    }

    #[test]
    fn the_system_menu_asks_before_ending_anything() {
        let rows = system_menu(true);
        let chosen: Vec<_> = rows
            .iter()
            .filter_map(|r| match r.command {
                Command::System { action, confirmed } => Some((action, confirmed, r.enabled)),
                _ => None,
            })
            .collect();
        assert_eq!(chosen[0], (System::About, true, true));
        assert!(chosen.contains(&(System::Lock, true, true)));
        assert!(chosen.contains(&(System::Shutdown, false, true)));
        assert!(!system_menu(false).iter().any(|r| r.enabled
            && r.command
                == Command::System {
                    action: System::Settings,
                    confirmed: true
                }));
        assert!(System::Restart.alert_labels().is_some());
        assert!(System::Lock.alert_labels().is_none());
    }
    use crate::model::{Autostart, DesktopAction};

    fn app() -> App {
        App {
            id: "org.example.Editor.desktop".into(),
            generation: 2,
            name: "Editor".into(),
            launchable: true,
            new_window: true,
            actions: vec![
                DesktopAction {
                    id: "new-window".into(),
                    name: "New Window".into(),
                },
                DesktopAction {
                    id: "private".into(),
                    name: "Private Window".into(),
                },
            ],
            autostart: Autostart {
                available: true,
                writable: true,
                enabled: false,
            },
            ..Default::default()
        }
    }
    fn item(windows: &[u64], minimized: &[u64], pinned: bool) -> Item {
        Item {
            key: if pinned {
                "pin:3".into()
            } else {
                "app:org.example.Editor.desktop".into()
            },
            kind: Kind::App {
                id: "org.example.Editor.desktop".into(),
                generation: 2,
                launchable: true,
                pinned,
            },
            label: "Editor".into(),
            windows: windows.to_vec(),
            minimized: minimized.to_vec(),
            signal: Default::default(),
        }
    }
    fn cx<'a>(app: Option<&'a App>, titles: &'a HashMap<u64, String>) -> Context<'a> {
        Context {
            app,
            titles,
            can_launch: true,
            can_edit_layout: true,
            can_autostart: true,
            can_open_directory: true,
            can_open_file: true,
            can_empty_trash: true,
            trash_full: true,
        }
    }
    fn labels(rows: &[Row]) -> Vec<String> {
        rows.iter()
            .map(|r| match (&r.label, r.mark) {
                (_, Mark::Separator) => "—".into(),
                (Label::Key(k), _) => k.to_string(),
                (Label::Text(t), _) => t.clone(),
            })
            .collect()
    }

    #[test]
    fn a_closed_pinned_app_offers_open_new_window_actions_unpin_and_login() {
        let (a, titles) = (app(), HashMap::new());
        let rows = item_menu(&item(&[], &[], true), &cx(Some(&a), &titles));
        assert_eq!(
            labels(&rows),
            [
                "dock.menu.open",
                "dock.menu.new-window",
                "Private Window",
                "—",
                "settings.dock.dockitem.unpin",
                "dock.menu.open-at-login",
            ]
        );
        assert_eq!(rows[5].mark, Mark::Check(false));
        assert_eq!(
            rows[5].command,
            Command::Autostart {
                id: "org.example.Editor.desktop".into(),
                generation: 2,
                enabled: true
            }
        );
    }

    #[test]
    fn a_running_app_lists_its_windows_and_closes_them_all() {
        let (a, mut titles) = (app(), HashMap::new());
        titles.insert(4, "notes.txt".to_string());
        titles.insert(9, " ".to_string());
        let rows = item_menu(&item(&[4], &[9], false), &cx(Some(&a), &titles));
        assert_eq!(
            labels(&rows),
            [
                "dock.menu.new-window",
                "Private Window",
                "—",
                "notes.txt",
                // A blank title reads as the app's name.
                "Editor",
                "—",
                "dock.menu.minimize",
                "dock.menu.restore",
                "—",
                "settings.dock.dockitem.keep",
                "dock.menu.open-at-login",
                "—",
                "settings.dock.dockitem.close-all",
            ]
        );
        assert_eq!(
            rows[4].command,
            Command::Window {
                verb: "focus-window",
                id: 9
            }
        );
        assert_eq!(rows.last().unwrap().command, Command::CloseAll(vec![4, 9]));
    }

    #[test]
    fn what_a_service_cannot_do_is_not_offered() {
        let mut a = app();
        a.new_window = false;
        a.autostart.writable = false;
        let titles = HashMap::new();
        let mut c = cx(Some(&a), &titles);
        c.can_edit_layout = false;
        let rows = item_menu(&item(&[4], &[], true), &c);
        assert_eq!(
            labels(&rows),
            [
                // Without a new-window mode, its declared action is just one more action.
                "New Window",
                "Private Window",
                "—",
                "Editor",
                "—",
                "dock.menu.minimize",
                "—",
                "dock.menu.open-at-login",
                "—",
                "dock.menu.close-window",
            ]
        );
        // FixedState as confirmed, but not writable here.
        assert!(!rows[7].enabled);
        c.can_launch = false;
        assert_eq!(
            labels(&item_menu(&item(&[], &[], true), &c))[0],
            "dock.menu.open-at-login"
        );
    }

    #[test]
    fn trash_folder_and_minimized_menus() {
        let titles = HashMap::new();
        let mut c = cx(None, &titles);
        let trash = Item {
            key: "trash".into(),
            kind: Kind::Trash,
            label: "Trash".into(),
            windows: vec![],
            minimized: vec![],
            signal: Default::default(),
        };
        let rows = item_menu(&trash, &c);
        assert_eq!(
            labels(&rows),
            ["dock.menu.open", "—", "settings.dock.dockitem.empty-trash"]
        );
        assert!(rows[2].enabled);
        c.trash_full = false;
        assert!(
            !item_menu(&trash, &c)[2].enabled,
            "an empty Trash cannot be emptied"
        );
        let folder = Item {
            kind: Kind::Folder {
                uri: "file:///home/a/Docs".into(),
            },
            key: "pin:9".into(),
            ..trash.clone()
        };
        assert_eq!(
            item_menu(&folder, &c)[2].command,
            Command::Unpin {
                key: "pin:9".into()
            }
        );
        let minimized = Item {
            kind: Kind::Minimized {
                window: 7,
                app: None,
            },
            ..trash
        };
        assert_eq!(
            labels(&item_menu(&minimized, &c)),
            ["dock.menu.restore", "—", "dock.menu.close-window"]
        );
    }

    #[test]
    fn the_dock_menu_shows_confirmed_preferences() {
        let prefs = Prefs {
            position: Position::Left,
            auto_hide: true,
            ..Default::default()
        };
        let rows = dock_menu(&prefs, false);
        assert_eq!(rows[0].mark, Mark::Check(true));
        assert_eq!(
            rows[0].command,
            Command::Pref {
                key: "dock.autoHide",
                value: PrefValue::Bool(false)
            }
        );
        assert_eq!(rows[5].mark, Mark::Radio(true));
        assert_eq!(rows[4].mark, Mark::Radio(false));
        assert!(
            !rows.last().unwrap().enabled,
            "no Settings page: said, not hidden"
        );
    }
}
