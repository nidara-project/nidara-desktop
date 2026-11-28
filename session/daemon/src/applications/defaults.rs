// SPDX-License-Identifier: GPL-3.0-or-later
//! Default apps by category (#1103 8h): the app that opens links, mail, folders, pictures…
//! The categories are this service's, so every reader means the same thing by "the browser".
//!
//! A category is a LIST of content types. The first defines it: its candidates and its
//! current default are read from that one. Choosing an app writes the default for every type
//! in the list the app opens, and only those: GIO makes an app the default for a type it
//! cannot open if asked to, which would break that type. Writing one type per category was
//! the TS page's first mistake: a PNG kept opening in the old viewer after a new one was
//! chosen for JPEG, and a browser chosen for `text/html` never became the browser, which is
//! read from `x-scheme-handler/http`. Types left out are a decision too: `image/svg+xml`,
//! where viewing and editing diverge, and source code, which an editor claims but an IDE
//! chosen on purpose should keep.
use super::{Error, catalogue::App};
use gio::prelude::*;
use serde_json::{Value, json};
use std::collections::BTreeMap;

pub struct Category {
    pub id: &'static str,
    /// The first type defines the category; every one is written when the app opens it.
    pub types: &'static [&'static str],
    /// The default must open addresses, not only files: the browser.
    pub uris: bool,
}

const fn category(id: &'static str, types: &'static [&'static str]) -> Category {
    Category {
        id,
        types,
        uris: false,
    }
}

pub const CATEGORIES: &[Category] = &[
    // http first: it is the type that MAKES an app the browser (what `xdg-settings get
    // default-web-browser` reads), and the one of the three no text editor claims.
    Category {
        id: "browser",
        types: &[
            "x-scheme-handler/http",
            "x-scheme-handler/https",
            "text/html",
        ],
        uris: true,
    },
    category("email", &["x-scheme-handler/mailto"]),
    category("files", &["inode/directory"]),
    category(
        "images",
        &[
            "image/jpeg",
            "image/png",
            "image/gif",
            "image/webp",
            "image/tiff",
            "image/bmp",
            "image/x-portable-pixmap",
        ],
    ),
    category(
        "video",
        &[
            "video/mp4",
            "video/x-matroska",
            "video/webm",
            "video/quicktime",
            "video/x-msvideo",
            "video/mpeg",
            "video/ogg",
        ],
    ),
    category(
        "music",
        &[
            "audio/mpeg",
            "audio/flac",
            "audio/ogg",
            "audio/x-vorbis+ogg",
            "audio/mp4",
            "audio/x-wav",
            "audio/aac",
            "audio/x-opus+ogg",
        ],
    ),
    category("pdf", &["application/pdf"]),
    category(
        "archive",
        &[
            "application/zip",
            "application/x-compressed-tar",
            "application/x-tar",
            "application/gzip",
            "application/x-7z-compressed",
            "application/vnd.rar",
            "application/x-xz-compressed-tar",
            "application/x-bzip-compressed-tar",
        ],
    ),
    category("editor", &["text/plain", "text/markdown"]),
    category("calendar", &["text/calendar"]),
];

/// One category as GIO answers it, in `CATEGORIES` order.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Handler {
    /// What opens it now: an explicit choice, or GIO's first recommended app. Empty if none.
    pub default: String,
    /// Every app that opens the defining type, by desktop ID.
    pub candidates: Vec<String>,
}

/// What GIO says now, category by category.
pub fn read() -> Vec<Handler> {
    CATEGORIES
        .iter()
        .map(|c| Handler {
            default: gio::AppInfo::default_for_type(c.types[0], c.uris)
                .and_then(|a| a.id())
                .map(|s| s.to_string())
                .unwrap_or_default(),
            candidates: opening(c.types[0], c.uris),
        })
        .collect()
}

/// The folder handler on its own: the dock's Files pin and Trash follow it.
pub fn directory() -> String {
    gio::AppInfo::default_for_type("inode/directory", false)
        .and_then(|a| a.id())
        .map(|s| s.to_string())
        .unwrap_or_default()
}

/// The apps that open `content_type`, its parent types' included (a text editor opens
/// Markdown), sorted by desktop ID.
fn opening(content_type: &str, uris: bool) -> Vec<String> {
    let mut ids: Vec<String> = gio::AppInfo::all_for_type(content_type)
        .iter()
        .filter(|a| !uris || a.supports_uris())
        .filter_map(|a| a.id())
        .map(|s| s.to_string())
        .collect();
    ids.sort();
    ids.dedup();
    ids
}

/// Offered where a person picks an app: shown in the app grid, and it can be opened.
fn offered(app: &App) -> bool {
    app.record["Visible"] == true && app.record["Launchable"] == true
}

/// The snapshot's records. A candidate is an app of the catalogue a person is offered; what
/// opens a category now is named even when it is not offered, so the page never shows another
/// app as the one in use. A category with nothing to choose from is left out.
pub fn records(handlers: &[Handler], apps: &BTreeMap<String, App>) -> Value {
    CATEGORIES
        .iter()
        .zip(handlers)
        .filter_map(|(c, h)| record(c, h, apps))
        .collect()
}

fn record(c: &Category, h: &Handler, apps: &BTreeMap<String, App>) -> Option<Value> {
    let mut candidates: Vec<&str> = h
        .candidates
        .iter()
        .filter(|id| apps.get(id.as_str()).is_some_and(offered))
        .map(String::as_str)
        .collect();
    let default = if apps.contains_key(&h.default) {
        h.default.as_str()
    } else {
        ""
    };
    if !default.is_empty() && !candidates.contains(&default) {
        candidates.push(default);
        candidates.sort_unstable();
    }
    (!candidates.is_empty()).then(|| {
        json!({
            "Category": c.id,
            "Default": default,
            "Candidates": candidates,
        })
    })
}

/// The record of one category, as `records` names it.
pub fn record_of(category: &str, handlers: &[Handler], apps: &BTreeMap<String, App>) -> Value {
    CATEGORIES
        .iter()
        .zip(handlers)
        .find(|(c, _)| c.id == category)
        .and_then(|(c, h)| record(c, h, apps))
        .unwrap_or(Value::Null)
}

/// Makes `id` the default for every type of `category` it opens: the defining type, which it
/// was offered for, and each other one GIO lists it under.
pub fn set(category: &str, id: &str, apps: &BTreeMap<String, App>) -> Result<(), Error> {
    let c = CATEGORIES
        .iter()
        .find(|c| c.id == category)
        .ok_or_else(|| Error::Invalid("unknown default-app category".into()))?;
    let app = gio::AppInfo::all_for_type(c.types[0])
        .into_iter()
        .filter(|_| apps.get(id).is_some_and(offered))
        .find(|a| a.id().as_deref() == Some(id) && (!c.uris || a.supports_uris()))
        .ok_or_else(|| Error::Invalid("the app does not open this category".into()))?;
    for t in c.types {
        if *t != c.types[0] && !opening(t, false).iter().any(|x| x == id) {
            continue;
        }
        app.set_as_default_for_type(t)
            .map_err(|e| Error::Failed(format!("default for {t}: {e}")))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app(id: &str, visible: bool) -> App {
        App {
            id: id.into(),
            generation: 1,
            digest: String::new(),
            source_hash: String::new(),
            exec_hash: String::new(),
            record: json!({"DesktopId": id, "Visible": visible, "Launchable": true}),
            executable: String::new(),
            keywords: Vec::new(),
            icon: String::new(),
        }
    }

    #[test]
    fn every_category_is_named_once_and_defined_by_a_type_of_its_own() {
        let mut ids: Vec<_> = CATEGORIES.iter().map(|c| c.id).collect();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), CATEGORIES.len());
        let mut types: Vec<_> = CATEGORIES.iter().flat_map(|c| c.types).collect();
        let all = types.len();
        types.sort_unstable();
        types.dedup();
        assert_eq!(types.len(), all, "a type written by two categories");
        assert!(CATEGORIES.iter().all(|c| !c.types.is_empty()));
    }

    #[test]
    fn a_record_offers_the_catalogue_s_apps_and_names_what_opens_it_now() {
        let apps: BTreeMap<_, _> = [
            app("loupe.desktop", true),
            app("gimp.desktop", true),
            app("helper.desktop", false),
        ]
        .into_iter()
        .map(|a| (a.id.clone(), a))
        .collect();
        let mut handlers = vec![Handler::default(); CATEGORIES.len()];
        let images = CATEGORIES.iter().position(|c| c.id == "images").unwrap();
        handlers[images] = Handler {
            default: "helper.desktop".into(),
            candidates: vec![
                "gimp.desktop".into(),
                "helper.desktop".into(),
                "loupe.desktop".into(),
                "uninstalled.desktop".into(),
            ],
        };
        let records = records(&handlers, &apps);
        // Categories with nothing to choose are left out.
        assert_eq!(records.as_array().unwrap().len(), 1);
        let r = &records[0];
        assert_eq!(r["Category"], "images");
        // Hidden, but it is what opens pictures now: named, not replaced by another.
        assert_eq!(r["Default"], "helper.desktop");
        assert_eq!(
            r["Candidates"],
            json!(["gimp.desktop", "helper.desktop", "loupe.desktop"])
        );
        assert_eq!(record_of("images", &handlers, &apps), *r);
        // A default outside the catalogue is not named, and a hidden app is not offered.
        handlers[images].default = "uninstalled.desktop".into();
        let r = record_of("images", &handlers, &apps);
        assert_eq!(r["Default"], "");
        assert_eq!(r["Candidates"], json!(["gimp.desktop", "loupe.desktop"]));
    }

    #[test]
    fn only_a_known_category_and_an_offered_app_are_written() {
        let apps: BTreeMap<_, _> = [app("hidden.desktop", false)]
            .into_iter()
            .map(|a| (a.id.clone(), a))
            .collect();
        assert!(matches!(
            set("spreadsheets", "hidden.desktop", &apps),
            Err(Error::Invalid(_))
        ));
        assert!(matches!(
            set("images", "hidden.desktop", &apps),
            Err(Error::Invalid(_))
        ));
    }
}
