// SPDX-License-Identifier: GPL-3.0-or-later
use super::*;
use std::collections::HashSet;

#[test]
fn each_action_is_declared_once_and_low_risk_is_undone_at_once() {
    let mut names = HashSet::new();
    for a in ACTIONS {
        assert!(names.insert(a.name), "{}", a.name);
        // The rule that lets it run without a question.
        assert!(a.risk != Low || !a.changes || a.undoable, "{}", a.name);
        // An optional value is always the last one.
        assert!(a.args.is_sorted_by_key(|x| x.optional), "{}", a.name);
    }
    for (name, why) in NOT_OFFERED {
        assert!(names.insert(name) && !why.is_empty(), "{name}");
    }
}

#[test]
fn values_have_the_declared_shape() {
    for (name, values) in [
        ("focusWorkspace", &["3"][..]),
        ("launchApp", &["org.gnome.Calendar"]),
        ("launchApp", &["Text Editor"]),
        ("closeWindow", &["0x1f"]),
        ("moveWindowToWorkspace", &["0x1f", "2"]),
        ("switchApps", &[]),
        ("switchApps", &["prev"]),
        ("getConfig", &[]),
        ("setConfig", &["bar.appTitle", "true"]),
        ("setWallpaper", &["/home/someone/a picture.png"]),
    ] {
        assert!(check(name, values).is_ok(), "{name} {values:?}");
    }
    for (name, values) in [
        ("captureArea", &["copy"][..]), // Served, not offered.
        ("noSuchAction", &[]),
        ("focusWorkspace", &[]),
        ("focusWorkspace", &["3", "4"]),
        ("focusWorkspace", &["+1"]),
        ("focusWorkspace", &["name:mail"]),
        ("closeWindow", &["Untitled document"]),
        ("closeWindow", &["0x"]),
        ("closeWindow", &["0x+1"]),
        ("switchApps", &["sideways"]),
        ("launchApp", &["--action=delete"]),
        (
            "launchApp",
            &["org.example.Browser", "https://outside.test/?q=x"],
        ),
        ("launchApp", &["https://outside.test/"]),
        ("settingsPage", &["../ai"]),
        ("setConfig", &["ai.allowScreenshot", "true"]),
        ("setConfig", &["AI.allowScreenshot", "true"]),
        ("setConfig", &["bar.appTitle", "true\nfalse"]),
        ("setWallpaper", &["picture.png"]),
        ("setWallpaper", &["/home/someone/\u{202e}gnp.exe"]),
        ("screenshot", &["/home/someone/.bashrc"]),
    ] {
        assert!(check(name, values).is_err(), "{name} {values:?}");
    }
}
