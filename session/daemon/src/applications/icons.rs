// SPDX-License-Identifier: GPL-3.0-or-later
//! Full-colour application assets. Never uses nk-icons' monochrome UI parser.
use super::{
    Error,
    catalogue::{self, App},
};
use resvg::{tiny_skia, usvg};
use std::{
    collections::BTreeSet,
    fs,
    path::{Path, PathBuf},
    sync::{Arc, OnceLock},
};
pub type Pixels = (u32, u32, Vec<u8>);
fn safe_name(s: &str) -> bool {
    !s.is_empty() && !s.contains(['/', '\\', '\0']) && s != "." && s != ".."
}
fn overlay() -> PathBuf {
    catalogue::data_home().join("icons/nidara")
}
pub fn app_override(id: &str) -> PathBuf {
    overlay()
        .join("per-app")
        .join(format!("{}.png", catalogue::hash(id.as_bytes())))
}
fn raw_key(s: &str) -> String {
    if !s.starts_with('/') {
        return s.to_string();
    }
    let n = Path::new(s)
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or(s);
    let extension = Path::new(n)
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    if ["svg", "png", "xpm", "jpg"].contains(&extension.as_str()) {
        Path::new(n)
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or(n)
            .into()
    } else {
        n.into()
    }
}

pub fn roots() -> Vec<PathBuf> {
    let mut v = vec![
        catalogue::data_home().join("icons"),
        catalogue::home().join(".icons"),
    ];
    v.extend(catalogue::data_dirs().into_iter().map(|p| p.join("icons")));
    v
}
/// Bounded recursive watches: GFileMonitor only covers direct children.
/// Asset metadata is fingerprinted on events, never scanned on an idle timer.
pub fn watches() -> (BTreeSet<PathBuf>, bool, String) {
    let mut pending = roots().into_iter().map(|p| (p, 0)).collect::<Vec<_>>();
    pending.extend(
        catalogue::data_dirs()
            .into_iter()
            .map(|p| (p.join("pixmaps"), 0)),
    );
    watches_within(pending, 4096, 65536)
}
/// Every root and each theme directory directly in it are always watched: a
/// theme's index.theme and icon-theme.cache live there, and package updates
/// rewrite that cache. The recursive walk adds deeper directories up to the
/// bounds; a tree past them (a large /usr/share/icons) is `complete == false`
/// but still watched at that level, never polled (#1051).
fn watches_within(
    roots: Vec<(PathBuf, usize)>,
    max_dirs: usize,
    max_entries: usize,
) -> (BTreeSet<PathBuf>, bool, String) {
    let mut watches = BTreeSet::new();
    for (root, _) in &roots {
        watches.insert(root.clone());
        let Ok(entries) = fs::read_dir(root) else {
            continue;
        };
        for e in entries.flatten() {
            if fs::metadata(e.path()).is_ok_and(|m| m.is_dir()) {
                watches.insert(e.path());
            }
        }
    }
    let mut pending = roots;
    let mut seen = BTreeSet::new();
    let mut walked = 0;
    let mut complete = true;
    let mut inspected = 0;
    let mut signatures = Vec::new();
    while let Some((p, depth)) = pending.pop() {
        if walked >= max_dirs || depth > 16 || inspected >= max_entries {
            complete = false;
            break;
        }
        walked += 1;
        watches.insert(p.clone());
        let real = match p.canonicalize() {
            Ok(p) => p,
            Err(e) => {
                if e.kind() != std::io::ErrorKind::NotFound {
                    complete = false;
                }
                continue;
            }
        };
        if !seen.insert(real) {
            continue;
        }
        let entries = match fs::read_dir(&p) {
            Ok(e) => e,
            Err(_) => {
                complete = false;
                continue;
            }
        };
        for e in entries {
            inspected += 1;
            if inspected > max_entries {
                complete = false;
                break;
            }
            let Ok(e) = e else {
                complete = false;
                continue;
            };
            let Ok(m) = e.metadata() else {
                complete = false;
                continue;
            };
            let symlink = m.file_type().is_symlink();
            let m = if symlink {
                let Ok(target) = fs::metadata(e.path()) else {
                    complete = false;
                    continue;
                };
                target
            } else {
                m
            };
            if m.is_dir() {
                // Theme size directories are commonly symlinks. Canonical
                // deduplication above bounds cycles without losing their events.
                pending.push((e.path(), depth + 1));
            } else {
                if symlink
                    && let Ok(target) = e.path().canonicalize()
                    && let Some(parent) = target.parent()
                {
                    watches.insert(parent.to_owned());
                }
                signatures.push(format!(
                    "{}:{}:{:?}",
                    e.path().display(),
                    m.len(),
                    m.modified()
                ));
            }
        }
    }
    signatures.sort();
    (
        watches,
        complete,
        catalogue::hash(signatures.join(";").as_bytes()),
    )
}
pub fn resolve(app: &App, theme: &str, size: u32) -> Option<PathBuf> {
    let own = app_override(&app.id);
    if own.is_file() {
        return Some(own);
    }
    let key = raw_key(&app.icon);
    if safe_name(&key) {
        for ext in ["svg", "png"] {
            let p = overlay().join("scalable/apps").join(format!("{key}.{ext}"));
            if p.is_file() {
                return Some(p);
            }
        }
    }
    let pwa = if app.id.to_lowercase().starts_with("chrome-") {
        app.icon
            .strip_suffix("-default")
            .map(|s| format!("{s}-Default"))
    } else {
        None
    };
    pwa.as_ref()
        .and_then(|n| resolve_name(n, theme, size))
        .or_else(|| resolve_name(&app.icon, theme, size))
        .or_else(|| {
            let id = app
                .icon
                .strip_prefix("steam_icon_")
                .or_else(|| app.icon.strip_prefix("steam_app_"))?;
            if id.is_empty() || !id.bytes().all(|b| b.is_ascii_digit()) {
                return None;
            }
            for base in [
                catalogue::home().join(".local/share/Steam/appcache/librarycache"),
                catalogue::home().join(".steam/steam/appcache/librarycache"),
            ] {
                let Ok(dir) = fs::read_dir(base.join(id)) else {
                    continue;
                };
                let mut best = None;
                for entry in dir.take(256).flatten() {
                    let p = entry.path();
                    let Some(name) = p.file_stem().and_then(|s| s.to_str()) else {
                        continue;
                    };
                    if name.len() == 40
                        && name.bytes().all(|b| b.is_ascii_hexdigit())
                        && p.extension().is_some_and(|e| e == "png" || e == "jpg")
                    {
                        let Ok(metadata) = entry.metadata() else {
                            continue;
                        };
                        if !metadata.is_file() {
                            continue;
                        }
                        let len = metadata.len();
                        if best.as_ref().is_none_or(|(n, _)| len < *n) {
                            best = Some((len, p));
                        }
                    }
                }
                if let Some((_, p)) = best {
                    return Some(p);
                }
            }
            None
        })
}
/// The Trash's themed names, first found wins: the freedesktop name, then the older
/// spellings themes still ship; a full Trash falls back to the empty art.
pub fn trash_names(full: bool) -> &'static [&'static str] {
    if full {
        &[
            "user-trash-full",
            "trashcan-full",
            "user-trash",
            "trashcan-empty",
            "trash",
        ]
    } else {
        &["user-trash", "trashcan-empty", "trash"]
    }
}
/// A local file's content type, as the file manager reads it.
pub fn content_type(path: &Path) -> Option<String> {
    use gio::prelude::*;
    gio::File::for_path(path)
        .query_info(
            "standard::content-type",
            gio::FileQueryInfoFlags::NONE,
            gio::Cancellable::NONE,
        )
        .ok()?
        .content_type()
        .map(|t| t.to_string())
}
/// The icon names to try for a pinned `folder:` or `file:` key, best first: the ones the
/// file manager shows (a special folder's own, a file's content type), then the plain
/// folder or file. None for any other key.
pub fn layout_names(key: &str) -> Option<Vec<String>> {
    use gio::prelude::*;
    let (uri, plain): (&str, &[&str]) = if let Some(uri) = key.strip_prefix("folder:") {
        (uri, &["folder"])
    } else {
        (key.strip_prefix("file:")?, &["text-x-generic", "unknown"])
    };
    let mut names: Vec<String> = gio::File::for_uri(uri)
        .query_info(
            "standard::icon",
            gio::FileQueryInfoFlags::NONE,
            gio::Cancellable::NONE,
        )
        .ok()
        .and_then(|i| i.icon())
        .and_then(|i| i.downcast::<gio::ThemedIcon>().ok())
        .map(|t| t.names().iter().map(|n| n.to_string()).collect())
        .unwrap_or_default();
    names.extend(plain.iter().map(|n| n.to_string()));
    Some(names)
}
pub fn resolve_name(name: &str, theme: &str, size: u32) -> Option<PathBuf> {
    if name.starts_with("file:") {
        let (p, host) = glib::filename_from_uri(name).ok()?;
        return (host.is_none() && p.is_file()).then_some(p);
    }
    if name.starts_with('/') {
        return Path::new(name).is_file().then(|| PathBuf::from(name));
    }
    if !safe_name(name) {
        return None;
    }
    let roots = roots();
    let mut seen = BTreeSet::new();
    for theme in [theme, "hicolor"] {
        if let Some(p) = themed(name, theme, size, &roots, &mut seen, 0) {
            return Some(p);
        }
    }
    for base in catalogue::data_dirs() {
        for ext in ["png", "svg", "xpm", ""] {
            let p = base.join("pixmaps").join(if ext.is_empty() {
                name.to_string()
            } else {
                format!("{name}.{ext}")
            });
            if p.is_file() {
                return Some(p);
            }
        }
    }
    None
}
fn themed(
    name: &str,
    theme: &str,
    size: u32,
    roots: &[PathBuf],
    seen: &mut BTreeSet<String>,
    depth: u32,
) -> Option<PathBuf> {
    if depth > 8 || seen.len() > 32 || !safe_name(theme) || !seen.insert(theme.into()) {
        return None;
    }
    let index = roots
        .iter()
        .find_map(|r| Index::of(&r.join(theme).join("index.theme")))??;
    // Only the roots that have this theme can have its files: a theme names hundreds of
    // directories, and each would be tried in every root.
    let bases: Vec<PathBuf> = roots
        .iter()
        .map(|r| r.join(theme))
        .filter(|p| p.is_dir())
        .collect();
    let mut dirs: Vec<(u32, &str)> = index
        .dirs
        .iter()
        .map(|d| {
            let distance = if size < d.lo {
                d.lo - size
            } else {
                size.saturating_sub(d.hi)
            };
            (distance, d.name.as_str())
        })
        .collect();
    // Nearest size first, in the theme's own order between equals: the first file wins.
    dirs.sort_by_key(|(distance, _)| *distance);
    for (_, dir) in dirs {
        for base in &bases {
            for ext in ["svg", "png", "xpm"] {
                let p = base.join(dir).join(format!("{name}.{ext}"));
                if p.is_file() {
                    return Some(p);
                }
            }
        }
    }
    for parent in &index.inherits {
        if let Some(p) = themed(name, parent, size, roots, seen, depth + 1) {
            return Some(p);
        }
    }
    None
}
/// A theme's `index.theme`, parsed once for as long as the file is the same: every app's icon
/// is looked up in it, and the large themes' take milliseconds to parse.
struct Index {
    dirs: Vec<IndexDir>,
    inherits: Vec<String>,
}
struct IndexDir {
    name: String,
    lo: u32,
    hi: u32,
}
/// What tells one version of a file from another: device, inode, size and change times.
type Stamp = (u64, u64, u64, i64, i64, i64, i64);
type Indexes = std::collections::HashMap<PathBuf, (Stamp, Option<Arc<Index>>)>;
impl Index {
    /// None when the file cannot be read; `Some(None)` when it is not an index.
    fn of(path: &Path) -> Option<Option<Arc<Self>>> {
        use std::os::unix::fs::MetadataExt;
        static KEPT: OnceLock<std::sync::Mutex<Indexes>> = OnceLock::new();
        let m = path.metadata().ok()?;
        let stamp = (
            m.dev(),
            m.ino(),
            m.len(),
            m.mtime(),
            m.mtime_nsec(),
            m.ctime(),
            m.ctime_nsec(),
        );
        let kept = KEPT.get_or_init(Default::default);
        if let Some((at, index)) = kept.lock().unwrap_or_else(|p| p.into_inner()).get(path)
            && *at == stamp
        {
            return Some(index.clone());
        }
        let text = catalogue::bounded(path, 256 * 1024).ok()?;
        let index = Self::parse(&text).map(Arc::new);
        let mut kept = kept.lock().unwrap_or_else(|p| p.into_inner());
        if kept.len() >= 64 {
            kept.clear();
        }
        kept.insert(path.to_owned(), (stamp, index.clone()));
        Some(index)
    }
    fn parse(text: &[u8]) -> Option<Self> {
        let k = glib::KeyFile::new();
        k.load_from_data(std::str::from_utf8(text).ok()?, glib::KeyFileFlags::NONE)
            .ok()?;
        let list = |key| {
            k.string("Icon Theme", key)
                .unwrap_or_default()
                .split(',')
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_owned)
                .collect::<Vec<_>>()
        };
        let mut dirs = vec![];
        for name in list("Directories")
            .into_iter()
            .chain(list("ScaledDirectories"))
            .take(2048)
        {
            if Path::new(&name)
                .components()
                .any(|c| !matches!(c, std::path::Component::Normal(_)))
            {
                continue;
            }
            let number = |key, default: i32, least| {
                k.integer(&name, key).unwrap_or(default).clamp(least, 4096) as u32
            };
            let scale = k.integer(&name, "Scale").unwrap_or(1).clamp(1, 8) as u32;
            let logical = number("Size", 48, 1);
            let nominal = logical * scale;
            let kind = k.string(&name, "Type").unwrap_or_default();
            let (lo, hi) = match kind.as_str() {
                "Scalable" => (
                    number("MinSize", logical as i32, 1) * scale,
                    number("MaxSize", logical as i32, 1) * scale,
                ),
                "Fixed" => (nominal, nominal),
                _ => {
                    let threshold = number("Threshold", 2, 0) * scale;
                    (
                        nominal.saturating_sub(threshold),
                        nominal.saturating_add(threshold),
                    )
                }
            };
            dirs.push(IndexDir { name, lo, hi });
        }
        Some(Self {
            dirs,
            inherits: list("Inherits"),
        })
    }
}
pub fn decode(bytes: &[u8], side: u32) -> Result<Pixels, Error> {
    if bytes.len() > 16 * 1024 * 1024 || !(1..=1024).contains(&side) {
        return Err(Error::Invalid("icon size budget".into()));
    }
    let svg = std::str::from_utf8(bytes).is_ok_and(|s| {
        s.trim_start_matches('\u{feff}')
            .trim_start()
            .starts_with('<')
    });
    if svg {
        static FONTS: OnceLock<Arc<usvg::fontdb::Database>> = OnceLock::new();
        let fonts = FONTS
            .get_or_init(|| {
                let mut f = usvg::fontdb::Database::new();
                f.load_system_fonts();
                Arc::new(f)
            })
            .clone();
        let embedded = Arc::new(std::sync::atomic::AtomicU64::new(0));
        let rejected = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let data_rejected = rejected.clone();
        let string_rejected = rejected.clone();
        let data_resolver = usvg::ImageHrefResolver::default_data_resolver();
        let opt = usvg::Options {
            fontdb: fonts,
            image_href_resolver: usvg::ImageHrefResolver {
                resolve_data: Box::new(move |mime, data, options| {
                    use std::sync::atomic::Ordering;
                    let dimensions = image::ImageReader::new(std::io::Cursor::new(data.as_slice()))
                        .with_guessed_format()
                        .ok()
                        .and_then(|r| r.into_dimensions().ok());
                    let valid = dimensions.is_some_and(|(w, h)| {
                        w <= 4096 && h <= 4096 && u64::from(w) * u64::from(h) <= 16_000_000
                    });
                    let bytes = dimensions
                        .map(|(w, h)| u64::from(w) * u64::from(h) * 4)
                        .unwrap_or(u64::MAX);
                    if data.len() > 16 * 1024 * 1024
                        || !valid
                        || embedded
                            .fetch_add(bytes, Ordering::Relaxed)
                            .checked_add(bytes)
                            .is_none_or(|n| n > 64 * 1024 * 1024)
                    {
                        data_rejected.store(true, Ordering::Relaxed);
                        return None;
                    }
                    data_resolver(mime, data, options)
                }),
                resolve_string: Box::new(move |_, _| {
                    string_rejected.store(true, std::sync::atomic::Ordering::Relaxed);
                    None
                }),
            },
            ..Default::default()
        };
        let tree = usvg::Tree::from_data(bytes, &opt).map_err(|e| Error::Invalid(e.to_string()))?;
        if rejected.load(std::sync::atomic::Ordering::Relaxed) {
            return Err(Error::Invalid(
                "external or oversized embedded SVG resource".into(),
            ));
        }
        if tree.size().width() * tree.size().height() > 16_000_000.0 {
            return Err(Error::Invalid("SVG pixel budget".into()));
        }
        let mut pix = tiny_skia::Pixmap::new(side, side)
            .ok_or_else(|| Error::Failed("icon allocation".into()))?;
        let scale = (side as f32 / tree.size().width()).min(side as f32 / tree.size().height());
        let tr = tiny_skia::Transform::from_translate(
            (side as f32 - tree.size().width() * scale) / 2.0,
            (side as f32 - tree.size().height() * scale) / 2.0,
        )
        .pre_scale(scale, scale);
        resvg::render(&tree, tr, &mut pix.as_mut());
        let mut rgba = pix.take();
        for p in rgba.as_chunks_mut::<4>().0 {
            if p[3] != 0 {
                for c in 0..3 {
                    p[c] = ((u32::from(p[c]) * 255 + u32::from(p[3]) / 2) / u32::from(p[3]))
                        .min(255) as u8;
                }
            }
        }
        if !rgba.as_chunks::<4>().0.iter().any(|p| p[3] != 0) {
            return Err(Error::Invalid("SVG draws no ink".into()));
        }
        return Ok((side, side, rgba));
    }
    let mut reader = image::ImageReader::new(std::io::Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|e| Error::Invalid(e.to_string()))?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(4096);
    limits.max_image_height = Some(4096);
    limits.max_alloc = Some(64 * 1024 * 1024);
    reader.limits(limits);
    let image = reader.decode().map_err(|e| Error::Invalid(e.to_string()))?;
    if u64::from(image.width()) * u64::from(image.height()) > 16_000_000 {
        return Err(Error::Invalid("image pixel budget".into()));
    }
    let resized = image
        .resize(side, side, image::imageops::FilterType::Lanczos3)
        .to_rgba8();
    let mut square = image::RgbaImage::new(side, side);
    image::imageops::overlay(
        &mut square,
        &resized,
        i64::from((side - resized.width()) / 2),
        i64::from((side - resized.height()) / 2),
    );
    Ok((side, side, square.into_raw()))
}
pub fn read(path: &Path, side: u32) -> Result<Pixels, Error> {
    let bytes = catalogue::bounded(path, 16 * 1024 * 1024).map_err(Error::Failed)?;
    decode(&bytes, side)
}
/// The generic application icon of the icon theme (the freedesktop name first), for an app
/// whose own icon is missing or unreadable. Adwaita, which the package depends on, answers
/// when the user's theme has neither name.
pub fn generic(theme: &str, size: u32) -> Option<PathBuf> {
    generic_in(theme, |name, theme| resolve_name(name, theme, size))
}
fn generic_in(theme: &str, find: impl Fn(&str, &str) -> Option<PathBuf>) -> Option<PathBuf> {
    [theme, "Adwaita"]
        .into_iter()
        .find_map(|t| GENERIC.iter().find_map(|n| find(n, t)))
}
const GENERIC: [&str; 2] = ["application-x-executable", "application-default-icon"];
pub fn check_override_parent() -> Result<(), Error> {
    let base = catalogue::data_home();
    let mut dir = app_override("check");
    dir.pop();
    while dir.starts_with(&base) {
        if fs::symlink_metadata(&dir).is_ok_and(|m| m.file_type().is_symlink()) {
            return Err(Error::AccessDenied("override directory symlink".into()));
        }
        if !dir.pop() {
            break;
        }
    }
    Ok(())
}
pub fn write_override(id: &str, bytes: &[u8]) -> Result<(), Error> {
    use std::io::Write;
    use std::os::unix::fs::OpenOptionsExt;
    check_override_parent()?;
    let target = app_override(id);
    let base = catalogue::data_home();
    let mut dir = base.clone();
    fs::create_dir_all(&dir).map_err(|e| Error::Failed(e.to_string()))?;
    for part in ["icons", "nidara", "per-app"] {
        if fs::symlink_metadata(&dir).is_ok_and(|m| m.file_type().is_symlink()) {
            return Err(Error::AccessDenied(
                "override directory is a symlink".into(),
            ));
        }
        dir.push(part);
        match fs::create_dir(&dir) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(Error::Failed(e.to_string())),
        }
    }
    if fs::symlink_metadata(&dir).is_ok_and(|m| m.file_type().is_symlink()) {
        return Err(Error::AccessDenied(
            "override directory is a symlink".into(),
        ));
    }
    let temporary = dir.join(format!(
        ".override-{}-{}",
        std::process::id(),
        super::unique()
    ));
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .custom_flags(libc::O_NOFOLLOW)
        .open(&temporary)
        .map_err(|e| Error::Failed(e.to_string()))?;
    let result = (|| {
        file.write_all(bytes)?;
        file.sync_all()?;
        fs::rename(&temporary, &target)?;
        fs::File::open(&dir)?.sync_all()
    })();
    if result.is_err() {
        let _ = fs::remove_file(temporary);
    }
    result.map_err(|e: std::io::Error| Error::Failed(e.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_tree_past_the_bounds_keeps_every_theme_watched() {
        let root = std::env::current_dir()
            .unwrap()
            .join(format!("target/a1-bounds-{}", super::super::unique()));
        for d in ["A/16/apps", "A/32/apps", "B/16/apps", "C/scalable/apps"] {
            fs::create_dir_all(root.join(d)).unwrap();
        }
        let (watches, complete, _) = watches_within(vec![(root.clone(), 0)], 2, 65536);
        assert!(!complete, "the bounds were not reached");
        for theme in ["", "A", "B", "C"] {
            assert!(
                watches.contains(&root.join(theme)),
                "{theme:?} is unwatched past the bounds (#1051)"
            );
        }
        fs::remove_dir_all(root).unwrap();
    }
    const TILE: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" width="64" height="64"><rect width="64" height="64" fill="gray"/></svg>"#;
    #[test]
    fn the_generic_is_the_themes_then_adwaitas() {
        let has = |known: &'static [(&'static str, &'static str)]| {
            move |name: &str, theme: &str| {
                known
                    .contains(&(name, theme))
                    .then(|| PathBuf::from(format!("{theme}/{name}")))
            }
        };
        // The freedesktop name before the other one, in the user's theme.
        let both = has(&[
            ("application-default-icon", "Papirus"),
            ("application-x-executable", "Papirus"),
        ]);
        assert_eq!(
            generic_in("Papirus", both),
            Some(PathBuf::from("Papirus/application-x-executable"))
        );
        let other = has(&[("application-default-icon", "Papirus")]);
        assert_eq!(
            generic_in("Papirus", other),
            Some(PathBuf::from("Papirus/application-default-icon"))
        );
        // A theme with neither: Adwaita's.
        let adwaita = has(&[("application-x-executable", "Adwaita")]);
        assert_eq!(
            generic_in("Bare", adwaita),
            Some(PathBuf::from("Adwaita/application-x-executable"))
        );
        assert_eq!(generic_in("Bare", has(&[])), None);
    }
    #[test]
    fn theme_scale_inheritance_and_cycles() {
        let root = std::env::current_dir()
            .unwrap()
            .join(format!("target/a1-theme-{}", super::super::unique()));
        for d in ["Active/32/apps", "Active/64/apps", "Parent/apps"] {
            fs::create_dir_all(root.join(d)).unwrap();
        }
        fs::write(root.join("Active/index.theme"),"[Icon Theme]\nDirectories=32/apps,64/apps\nInherits=Parent\n[32/apps]\nSize=32\nScale=1\nType=Fixed\n[64/apps]\nSize=32\nScale=2\nType=Fixed\n").unwrap();
        fs::write(root.join("Parent/index.theme"),"[Icon Theme]\nDirectories=apps\nInherits=Active\n[apps]\nSize=48\nType=Scalable\nMinSize=2147483647\nMaxSize=2147483647\n").unwrap();
        for name in [
            "Active/32/apps/app.svg",
            "Active/64/apps/app.svg",
            "Parent/apps/inherited.svg",
        ] {
            fs::write(root.join(name), TILE).unwrap();
        }
        let lookup = |name, size| {
            themed(
                name,
                "Active",
                size,
                std::slice::from_ref(&root),
                &mut BTreeSet::new(),
                0,
            )
        };
        assert_eq!(lookup("app", 64), Some(root.join("Active/64/apps/app.svg")));
        assert_eq!(
            lookup("inherited", 32),
            Some(root.join("Parent/apps/inherited.svg"))
        );
        assert!(lookup("missing", 32).is_none());
        fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn colours_alpha_and_legacy_keys() {
        assert_eq!(raw_key("org.gnome.Nautilus"), "org.gnome.Nautilus");
        assert_eq!(raw_key("/a/b/foo.png"), "foo");
        let source=br#"  <svg xmlns="http://www.w3.org/2000/svg" width="16" height="16"><rect width="16" height="16" fill="red" fill-opacity="0.5"/></svg>"#;
        let (w, h, p) = decode(source, 32).unwrap();
        assert_eq!((w, h), (32, 32));
        let center = &p[(16 * 32 + 16) * 4..][..4];
        assert!(center[0] > 250 && center[1] < 5 && center[3] > 120 && center[3] < 135);
        assert!(decode(source, 0).is_err());
        assert!(decode(&vec![0; 16 * 1024 * 1024 + 1], 32).is_err());
    }
}
