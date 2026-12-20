// SPDX-License-Identifier: GPL-3.0-or-later
//! The private visual inspector's record of a surface's committed frame: its shown views'
//! Kit geometry, never their contents. Printed only in an inspector build, inside its run.

/// Prints one surface's views, named, after the frame `commit` was flushed.
pub fn record(surface: &str, commit: u64, views: &[(&str, Option<serde_json::Value>)]) {
    if std::env::var("NK_INSPECT_KIT").as_deref() != Ok("1")
        || std::env::var_os("NK_HARNESS_RUN").is_none()
    {
        return;
    }
    let shown: serde_json::Map<String, serde_json::Value> = views
        .iter()
        .filter_map(|(name, view)| view.clone().map(|v| ((*name).to_owned(), v)))
        .collect();
    // Format in memory before writing to unbuffered stderr.
    let record = serde_json::json!({
        "pid": std::process::id(), "page": surface, "commit": commit, "views": shown
    })
    .to_string();
    eprintln!("KIT_GEOMETRY {record}");
}
