// SPDX-License-Identifier: GPL-3.0-or-later
//! What the shell tells the person as a notification: how something they asked for ended, when
//! there is nothing left on the screen to say it.
use std::collections::HashMap;
use zbus::zvariant::Value;

/// `key` is the title's text, `icon` an interface icon.
pub fn send(
    icon: &str,
    key: &str,
    body: String,
    hints: HashMap<&str, Value<'_>>,
) -> Result<(), String> {
    zbus::blocking::Connection::session()
        .and_then(|bus| {
            bus.call_method(
                Some("org.freedesktop.Notifications"),
                "/org/freedesktop/Notifications",
                Some("org.freedesktop.Notifications"),
                "Notify",
                &(
                    "Nidara",
                    0u32,
                    icon,
                    crate::i18n::text(key),
                    body,
                    Vec::<&str>::new(),
                    hints,
                    -1i32,
                ),
            )
        })
        .map(|_| ())
        .map_err(|e| e.to_string())
}

/// Something chosen in a menu could not be done: its label there, and why when that is known.
pub fn failed(icon: &str, label: &str, why: &str) {
    let body = failure(&crate::i18n::text(label), why);
    if let Err(e) = send(icon, "shell.cc.action-failed", body, HashMap::new()) {
        eprintln!("nidara-shell: a failure was not announced: {e}");
    }
}

fn failure(label: &str, why: &str) -> String {
    let label = label.trim_end_matches('…');
    if why.is_empty() {
        label.into()
    } else {
        format!("{label}: {why}")
    }
}

#[test]
fn a_failure_names_what_was_asked_for() {
    assert_eq!(failure("Restart…", ""), "Restart");
    assert_eq!(
        failure("Empty Trash", "a: denied"),
        "Empty Trash: a: denied"
    );
}
