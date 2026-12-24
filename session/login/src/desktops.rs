//! The desktops a person can log in to (#1314): Nidara, and the other Wayland sessions the
//! system has installed (`wayland-sessions/*.desktop`), as GDM offers them.
//!
//! The manager reads them, hands the login screen their ids and names (`NIDARA_LOGIN_SESSIONS`)
//! and gets one id back. The screen is an unprivileged client, so it never names a command: the
//! id is looked up again here, and what runs is what the system's own file says. The choice is
//! for that login only; the next one starts Nidara again.

use serde::{Deserialize, Serialize};
use std::path::Path;

const DIRS: [&str; 2] = [
    "/usr/local/share/wayland-sessions",
    "/usr/share/wayland-sessions",
];

/// What a chosen session runs, and the desktop it says it is.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Session {
    pub id: String,
    pub name: String,
    pub command: String,
    /// `XDG_CURRENT_DESKTOP`, from `DesktopNames`.
    pub desktops: String,
}

/// What the login screen is told of each: the first is the one a login gets by itself.
#[derive(Debug, Serialize)]
pub struct Offer<'a> {
    pub id: &'a str,
    pub name: &'a str,
}

/// The sessions installed, the one that runs `default` first and the rest by name. Empty when
/// that one is not among them: there is then nothing to say which a login would get.
pub fn installed(default: &str) -> Vec<Session> {
    read(&DIRS.map(Path::new), default)
}

fn read(dirs: &[&Path], default: &str) -> Vec<Session> {
    let mut found: Vec<Session> = Vec::new();
    for dir in dirs {
        let Ok(files) = std::fs::read_dir(dir) else {
            continue;
        };
        for path in files.filter_map(|f| Some(f.ok()?.path())) {
            let (Some(id), Some("desktop")) = (
                path.file_stem().and_then(|s| s.to_str()),
                path.extension().and_then(|s| s.to_str()),
            ) else {
                continue;
            };
            // As XDG data directories go: the first with a file of that name has it.
            if found.iter().any(|s| s.id == id) {
                continue;
            }
            let session = std::fs::read_to_string(&path)
                .ok()
                .and_then(|text| parse(id, &text));
            found.extend(session);
        }
    }
    found.sort_by_key(|s| (s.command != default, s.name.to_lowercase(), s.id.clone()));
    if found.first().is_none_or(|s| s.command != default) {
        return Vec::new();
    }
    found
}

/// One entry, unless it is hidden or the program it needs is not there.
fn parse(id: &str, text: &str) -> Option<Session> {
    let entry = text
        .lines()
        .map(str::trim)
        .skip_while(|l| *l != "[Desktop Entry]")
        .skip(1)
        .take_while(|l| !l.starts_with('['));
    let (mut name, mut exec, mut desktops) = (None, None, String::new());
    for line in entry {
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let value = value.trim();
        match key.trim() {
            "Name" => name = Some(value.to_owned()),
            "Exec" => exec = Some(value.to_owned()),
            "DesktopNames" => desktops = value.trim_end_matches(';').replace(';', ":"),
            "Hidden" | "NoDisplay" if value == "true" => return None,
            "TryExec" if !there(value) => return None,
            _ => {}
        }
    }
    let command = exec.filter(|e| !e.is_empty())?;
    Some(Session {
        id: id.into(),
        name: name.filter(|n| !n.is_empty()).unwrap_or_else(|| id.into()),
        command,
        desktops,
    })
}

/// Whether a program is installed: a path, or a name in the directories a session looks in.
fn there(program: &str) -> bool {
    if program.contains('/') {
        return Path::new(program).exists();
    }
    ["/usr/local/sbin", "/usr/local/bin", "/usr/bin"]
        .iter()
        .any(|dir| Path::new(dir).join(program).exists())
}

/// What the screen is told, or None when there is no choice to offer.
pub fn offer(sessions: &[Session]) -> Option<String> {
    if sessions.len() < 2 {
        return None;
    }
    let offers: Vec<Offer> = sessions
        .iter()
        .map(|s| Offer {
            id: &s.id,
            name: &s.name,
        })
        .collect();
    serde_json::to_string(&offers).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    const NIDARA: &str =
        "[Desktop Entry]\nName=Nidara\nExec=/usr/bin/nidara-hyalo-session\nDesktopNames=Nidara\n";

    fn dir(name: &str, files: &[(&str, &str)]) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("nidara-desktops-{}-{name}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        for (file, text) in files {
            std::fs::write(d.join(file), text).unwrap();
        }
        d
    }

    #[test]
    fn nidara_is_first_and_what_cannot_start_is_not_offered() {
        let d = dir(
            "all",
            &[
                ("nidara-hyalo.desktop", NIDARA),
                (
                    "gnome.desktop",
                    "[Desktop Entry]\nName=GNOME\nExec=gnome-session\nDesktopNames=GNOME;\nTryExec=/bin/sh\n[Desktop Action x]\nExec=other\n",
                ),
                (
                    "away.desktop",
                    "[Desktop Entry]\nName=Away\nExec=away\nTryExec=not-a-program-here\n",
                ),
                (
                    "hidden.desktop",
                    "[Desktop Entry]\nName=Hidden\nExec=hidden\nNoDisplay=true\n",
                ),
                ("broken.desktop", "[Desktop Entry]\nName=Broken\n"),
                ("notes.txt", NIDARA),
            ],
        );
        let all = read(&[&d], "/usr/bin/nidara-hyalo-session");
        std::fs::remove_dir_all(&d).unwrap();
        let ids: Vec<_> = all.iter().map(|s| s.id.as_str()).collect();
        assert_eq!(ids, ["nidara-hyalo", "gnome"]);
        assert_eq!(all[1].command, "gnome-session");
        assert_eq!(all[1].desktops, "GNOME");
        let told = offer(&all).unwrap();
        assert_eq!(
            told,
            r#"[{"id":"nidara-hyalo","name":"Nidara"},{"id":"gnome","name":"GNOME"}]"#
        );
        assert!(!told.contains("gnome-session"), "never a command");
    }

    #[test]
    fn one_session_or_an_unknown_default_offers_nothing() {
        let d = dir("one", &[("nidara-hyalo.desktop", NIDARA)]);
        let one = read(&[&d], "/usr/bin/nidara-hyalo-session");
        let other = read(&[&d], "/usr/bin/something-else");
        std::fs::remove_dir_all(&d).unwrap();
        assert_eq!(one.len(), 1);
        assert_eq!(offer(&one), None);
        assert!(other.is_empty());
    }
}
