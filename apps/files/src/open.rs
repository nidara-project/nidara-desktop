// SPDX-License-Identifier: GPL-3.0-or-later
//! Opening files with the person's app for them, or with one they choose. The desktop's
//! Applications1 starts it, as the dock's files do; where it does not serve this app, the
//! portal does. Never on the window's thread: they wait for the bus.
use nk_platform::{applications, open_uri};
use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
};
use zbus::zvariant::Value;

/// An app that can open what is chosen, as the desktop's catalogue has it.
#[derive(Clone, Debug, PartialEq)]
pub struct Opener {
    pub name: String,
    pub icon: String,
    /// It says it opens files of this kind; the rest only open files.
    pub fits: bool,
    pub id: String,
    generation: u64,
    epoch: u64,
}

pub fn open(path: &Path) -> Result<(), String> {
    desktop(path).or_else(|_| open_uri::open_file(path))
}

fn address(path: &Path) -> Result<String, String> {
    nk::files::file_uri(path).ok_or_else(|| path.display().to_string())
}

fn desktop(path: &Path) -> Result<(), String> {
    let uri = address(path)?;
    let bus = applications::connect()?;
    let epoch = applications::read(&bus)?.epoch;
    let context: HashMap<&str, Value<'_>> = HashMap::new();
    // check: allow, a method's name
    applications::call::<_, String>(&bus, "OpenFile", &(epoch, uri, context)).map(drop)
}

/// The apps that open files, those for every one of `kinds` first. Each of `kinds` is a file's
/// kind and what it is also.
pub fn openers(kinds: &[Vec<String>]) -> Result<Vec<Opener>, String> {
    let snapshot = applications::read(&applications::connect()?)?;
    // The names below are the catalogue's own.
    let opens_files = |app: &applications::Dict| {
        applications::flag(app, "Visible") // check: allow, a key
            && applications::flag(app, "Launchable") // check: allow, a key
            && applications::flag(app, "SupportsOpen") // check: allow, a key
    };
    let mut found: Vec<Opener> = (snapshot.apps.iter())
        .filter(|app| opens_files(app))
        .map(|app| {
            let opens: Vec<String> = (app.get("MimeTypes")) // check: allow, a key
                .and_then(|v| v.try_clone().ok())
                .and_then(|v| v.try_into().ok())
                .unwrap_or_default();
            Opener {
                name: applications::text(app, "Name"),    // check: allow, a key
                icon: applications::text(app, "RawIcon"), // check: allow, a key
                fits: fits(&opens, kinds),
                id: applications::text(app, "DesktopId"), // check: allow, a key
                generation: applications::number(app, "Generation"), // check: allow, a key
                epoch: snapshot.epoch,
            }
        })
        .collect();
    found.sort_by_key(|o| (!o.fits, o.name.to_lowercase()));
    Ok(found)
}

fn fits(opens: &[String], kinds: &[Vec<String>]) -> bool {
    let opens: HashSet<&str> = opens.iter().map(String::as_str).collect();
    let one = |kinds: &Vec<String>| {
        kinds.iter().any(|kind| {
            let family = kind.split('/').next().unwrap_or_default();
            opens.contains(kind.as_str()) || opens.contains(format!("{family}/*").as_str())
        })
    };
    !kinds.is_empty() && kinds.iter().all(one)
}

pub fn open_with(app: &Opener, paths: &[PathBuf]) -> Result<(), String> {
    let uris = paths
        .iter()
        .map(|p| address(p))
        .collect::<Result<Vec<_>, _>>()?;
    let request: HashMap<&str, Value<'_>> = [
        ("Mode", Value::from("open")), // check: allow, a key
        ("Uris", Value::from(uris)),   // check: allow, a key
    ]
    .into();
    let bus = applications::connect()?;
    applications::call::<_, String>(
        &bus,
        "Launch", // check: allow, a method's name
        &(app.epoch, app.id.as_str(), app.generation, request),
    )
    .map(drop)
}

#[cfg(test)]
impl Opener {
    pub fn sample(name: &str, fits: bool) -> Self {
        Self {
            name: name.into(),
            icon: String::new(),
            fits,
            id: format!("{name}.desktop"),
            generation: 1,
            epoch: 1,
        }
    }
}

#[test]
fn an_app_fits_when_it_opens_every_file_chosen() {
    let kinds = |all: &[&[&str]]| -> Vec<Vec<String>> {
        let own = |k: &&[&str]| k.iter().map(|s| s.to_string()).collect();
        all.iter().map(own).collect()
    };
    let editor = ["text/plain".to_owned()];
    let viewer = ["image/*".to_owned()];
    let notes = kinds(&[&["text/markdown", "text/plain"]]);
    assert!(fits(&editor, &notes) && !fits(&viewer, &notes));
    let both = kinds(&[&["text/plain"], &["image/png"]]);
    assert!(!fits(&editor, &both) && !fits(&viewer, &both));
    assert!(fits(&viewer, &kinds(&[&["image/png"]])));
    assert!(!fits(&editor, &[]));
}

#[test]
#[ignore = "reads the running session's catalogue"]
fn the_sessions_apps() {
    let kinds = ["text/markdown", "text/plain"].map(String::from).to_vec();
    for app in openers(&[kinds]).unwrap() {
        println!("{} {} {}", app.fits, app.name, app.icon);
    }
}
