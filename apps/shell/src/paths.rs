// SPDX-License-Identifier: GPL-3.0-or-later
//! Where the shell's installed data is, or the source tree's in development.
use std::path::PathBuf;

/// Nidara's reference icon theme (the `nd-` interface icons).
pub fn icon_reference() -> PathBuf {
    std::env::var_os("NK_ICON_REFERENCE")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            let installed = PathBuf::from("/usr/share/icons/nidara");
            if installed.is_dir() {
                installed
            } else {
                PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets/icons/nidara")
            }
        })
}

/// The Nidara icon theme as an icon lookup takes it: its name and the directory holding it.
pub fn nidara_icon_theme() -> (String, Vec<PathBuf>) {
    let reference = icon_reference();
    let extra = reference
        .parent()
        .map(|p| vec![p.to_path_buf()])
        .unwrap_or_default();
    let theme = reference
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("nidara")
        .to_string();
    (theme, extra)
}

/// Nidara's mark, the bar's system-menu icon (the TS bar's `nidara` launcher preset).
pub fn logo() -> PathBuf {
    let installed = PathBuf::from("/usr/share/nidara/assets/brand/nidara-small-symbolic.svg");
    if installed.is_file() {
        installed
    } else {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../assets/brand/nidara-small-symbolic.svg")
    }
}
