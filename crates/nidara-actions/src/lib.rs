// SPDX-License-Identifier: GPL-3.0-or-later
//! What each `nidara-ipc` action declares before the Assistant may be given it (#1069,
//! #1070): its values, whether it changes something, its risk and whether it is undone at
//! once. An action with no declaration is not offered at all. `nidara-ipc`'s tests keep the
//! two lists here and its catalogue in step.
//!
//! `check` is the first of two checks: the shape of the values. That a window or an app
//! exists is asked of the desktop when the exact offer is made.

/// How an action is asked about: `Low` runs and is shown, `Sensitive` asks once, always or
/// never, `Destructive` asks every time.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Risk {
    Low,
    Sensitive,
    Destructive,
}

impl Risk {
    pub fn name(self) -> &'static str {
        match self {
            Self::Low => "low",
            Self::Sensitive => "sensitive",
            Self::Destructive => "destructive",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    OneOf(&'static [&'static str]),
    /// A window's address, as `listWindows` gives it. Never a title: which window a title
    /// names can change between the question and the action.
    Window,
    /// An application's id or name, alone. No address to open and no option.
    App,
    /// A workspace's number.
    Workspace,
    /// A page of Settings.
    Page,
    /// A `Config1` key. The agents' own switches are refused.
    Key,
    /// A `Config1` value, which `Config1` validates.
    Value,
    /// An absolute path.
    Path,
}

#[derive(Clone, Copy, Debug)]
pub struct Arg {
    pub name: &'static str,
    pub kind: Kind,
    pub optional: bool,
}

#[derive(Clone, Copy, Debug)]
pub struct Action {
    pub name: &'static str,
    pub args: &'static [Arg],
    /// False when it only reads.
    pub changes: bool,
    pub risk: Risk,
    /// The person can put it back at once.
    pub undoable: bool,
}

const fn arg(name: &'static str, kind: Kind) -> Arg {
    Arg {
        name,
        kind,
        optional: false,
    }
}
const fn read(name: &'static str, risk: Risk, args: &'static [Arg]) -> Action {
    Action {
        name,
        args,
        changes: false,
        risk,
        undoable: false,
    }
}
const fn change(name: &'static str, risk: Risk, undoable: bool, args: &'static [Arg]) -> Action {
    Action {
        name,
        args,
        changes: true,
        risk,
        undoable,
    }
}

const WINDOW: Arg = arg("window", Kind::Window);
const WORKSPACE: Arg = arg("workspace", Kind::Workspace);
const APP: Arg = arg("app", Kind::App);
const WAY: Arg = Arg {
    name: "way",
    kind: Kind::OneOf(&["next", "prev"]),
    optional: true,
};

use Risk::{Destructive, Low, Sensitive};

pub const ACTIONS: &[Action] = &[
    read("listApps", Low, &[]),
    read("listWorkspaces", Low, &[]),
    read("getWorkspaceMode", Low, &[WORKSPACE]),
    read("describeConfig", Low, &[]),
    read(
        "getConfig",
        Low,
        &[Arg {
            name: "key",
            kind: Kind::Key,
            optional: true,
        }],
    ),
    // Window titles name documents, pages and people; the state also holds notifications.
    read("listWindows", Sensitive, &[]),
    read("dumpState", Sensitive, &[]),
    read("screenshot", Sensitive, &[]),
    change("toggleCC", Low, true, &[]),
    change("toggleNC", Low, true, &[]),
    change("toggleSearch", Low, true, &[]),
    change("toggleAppGrid", Low, true, &[]),
    change("toggleOverview", Low, true, &[]),
    change("openSettings", Low, true, &[]),
    change("settingsPage", Low, true, &[arg("page", Kind::Page)]),
    change("settingsApp", Low, true, &[APP]),
    change("launchApp", Low, true, &[APP]),
    change("focusWindow", Low, true, &[WINDOW]),
    change(
        "focusDirection",
        Low,
        true,
        &[arg(
            "direction",
            Kind::OneOf(&["left", "right", "up", "down"]),
        )],
    ),
    change("switchApps", Low, true, &[WAY]),
    change("switchWindows", Low, true, &[WAY]),
    change("focusWorkspace", Low, true, &[WORKSPACE]),
    change("moveWindowToWorkspace", Low, true, &[WINDOW, WORKSPACE]),
    change("toggleFloat", Low, true, &[WINDOW]),
    change("toggleFullscreen", Low, true, &[WINDOW]),
    change("togglePin", Low, true, &[WINDOW]),
    change(
        "setWorkspaceMode",
        Low,
        true,
        &[
            WORKSPACE,
            arg("mode", Kind::OneOf(&["floating", "tiling", "default"])),
        ],
    ),
    change(
        "setConfig",
        Sensitive,
        true,
        &[arg("key", Kind::Key), arg("value", Kind::Value)],
    ),
    change(
        "setWallpaper",
        Sensitive,
        true,
        &[arg("picture", Kind::Path)],
    ),
    // It may hold unsaved work.
    change("closeWindow", Destructive, false, &[WINDOW]),
];

/// Actions `nidara-ipc` serves that are not given to the Assistant, and why.
pub const NOT_OFFERED: &[(&str, &str)] = &[
    ("toggleControlCenter", "alias of toggleCC"),
    ("nc", "alias of toggleNC"),
    ("toggleNotificationCenter", "alias of toggleNC"),
    ("togglePrism", "alias of toggleSearch"),
    ("toggleSettings", "alias of openSettings"),
    ("set-wallpaper", "alias of setWallpaper"),
    ("settingsWallpaper", "alias of setWallpaper"),
    ("reloadHyprland", "alias of reloadCompositor"),
    ("toggleWorkspaceMode", "setWorkspaceMode says which mode"),
    ("togglePlayer", "no renderer yet"),
    ("toggleAbout", "no renderer yet"),
    ("toggleBarOverlay", "no renderer yet"),
    ("toggleGameOverlay", "no renderer yet"),
    ("toggleAgent", "the Assistant's own surface"),
    ("setIsland", "the Assistant's own surface"),
    ("centerWindow", "the window's earlier place is lost"),
    ("togglePseudo", "no effect in Hyalo's layouts"),
    (
        "sendWindowToSpecial",
        "hides a window with no visible trace",
    ),
    ("focusBar", "takes the person's keyboard"),
    ("focusDock", "takes the person's keyboard"),
    ("captureArea", "takes the person's pointer and clipboard"),
    ("reloadCompositor", "Hyalo reloads its files by itself"),
    ("disableComputerControl", "the person's stop, not a task's"),
    ("listActions", "this list is what the Assistant is given"),
];

pub fn action(name: &str) -> Option<&'static Action> {
    ACTIONS.iter().find(|a| a.name == name)
}

/// The declared action, if these values have the shape it asks for.
pub fn check(name: &str, values: &[&str]) -> Result<&'static Action, String> {
    let action = action(name).ok_or("this action is not offered")?;
    let needed = action.args.iter().filter(|a| !a.optional).count();
    if !(needed..=action.args.len()).contains(&values.len()) {
        return Err(format!(
            "expected {needed}..={} values, got {}",
            action.args.len(),
            values.len()
        ));
    }
    for (arg, value) in action.args.iter().zip(values) {
        if !arg.kind.accepts(value) {
            return Err(match arg.kind {
                Kind::OneOf(all) => format!("{} must be one of {}", arg.name, all.join(", ")),
                _ => format!("{} is not valid", arg.name),
            });
        }
    }
    Ok(action)
}

/// A control character, or one that reorders the text around it.
fn misleads(c: char) -> bool {
    c.is_control() || matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
}

impl Kind {
    fn accepts(self, value: &str) -> bool {
        // No value reaches a command as an option, and none hides anything in a question.
        if value.is_empty() || value.len() > 4096 || value.chars().any(misleads) {
            return false;
        }
        match self {
            Self::OneOf(all) => all.contains(&value),
            Self::Window => value.strip_prefix("0x").is_some_and(|id| {
                id.bytes().all(|c| c.is_ascii_hexdigit()) && u64::from_str_radix(id, 16).is_ok()
            }),
            Self::App => !value.starts_with('-') && !value.contains([':', '/']),
            Self::Workspace => {
                value.bytes().all(|c| c.is_ascii_digit())
                    && value.parse::<i32>().is_ok_and(|n| n > 0)
            }
            Self::Page => {
                value
                    .bytes()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-')
                    && !value.starts_with('-')
            }
            Self::Key => {
                value
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || c == b'.')
                    && !value.to_ascii_lowercase().starts_with("ai.")
            }
            Self::Value => true,
            Self::Path => value.starts_with('/'),
        }
    }
}

#[cfg(test)]
mod tests;
