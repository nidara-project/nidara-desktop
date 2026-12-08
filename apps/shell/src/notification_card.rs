// SPDX-License-Identifier: GPL-3.0-or-later
//! What the notification cards need from the shell: their width and where they stand, what a
//! press on one asks for, and each notice's artwork (its app's icon, its picture). The card
//! itself is the kit's (`nk::assemblies::NotificationCard`): the centre's (`nc_view.rs`) and the banners'
//! (`banner_view.rs`).
use crate::{notifications::Banner, popup::Look};
use nk_render::{Canvas, Color};
use nk_text::{Rect, TextStyle};
use std::{collections::HashMap, sync::Arc};
use unicode_segmentation::UnicodeSegmentation;
pub const WIDTH: f64 = crate::cclayout::GRID_WIDTH;
/// What a press on a card asks for: its body, its close, or one of its actions.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Target {
    Body,
    Close,
    Action(String),
}
/// The caller's output scale also belongs in every raster request.
pub struct Artwork<'a> {
    pub theme: &'a str,
    pub catalogue: &'a HashMap<String, crate::model::App>,
    pub namespace: &'a str,
    pub scale: f64,
}
impl Artwork<'_> {
    pub(crate) fn pixels(&self, logical: u32) -> u32 {
        (f64::from(logical) * self.scale).ceil().clamp(1., 1024.) as u32
    }
}
pub fn right_edge(
    width: f64,
    height: u32,
    prefs: &crate::prefs::Prefs,
    slots: &[crate::geometry::Slot],
) -> f64 {
    use crate::geometry as g;
    let mut edge = width - g::SCREEN_GAP;
    if prefs.position == g::Position::Right && !prefs.auto_hide && !slots.is_empty() {
        let mut l = g::layout(
            slots,
            prefs.icon_size,
            prefs.position,
            (width.max(1.) as u32, height),
            g::BAR_RESERVATION,
        );
        if prefs.magnification {
            l = g::envelope(
                l,
                slots,
                prefs.max_icon_size,
                (width.max(1.) as u32, height),
                g::BAR_RESERVATION,
            );
        }
        edge -= l.size.0 as f64 + g::SCREEN_GAP;
    }
    edge
}
pub(crate) fn asset_image(
    namespace: &str,
    b: &Banner,
    path: &str,
    side: u32,
) -> Option<Arc<crate::icon_memory::Asset>> {
    if path.is_empty() {
        return None;
    }
    let path = path
        .strip_prefix("file://")
        .and_then(|_| glib::filename_from_uri(path).ok().map(|(p, _)| p))
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.to_string());
    if !std::path::Path::new(&path).is_absolute() {
        return None;
    }
    let m = crate::icon_memory::global()?;
    let key = crate::icon_memory::Key::Image {
        namespace: format!("{namespace}:{}", b.instance),
        generation: b.content,
        path,
        side,
    };
    m.request(key.clone());
    m.get(&key)
}
/// The app that sent a notice: its `desktop-entry` hint, as given or with `.desktop` added
/// (catalogue ids carry the suffix, and a reverse-DNS name may itself end in `.desktop`, as
/// `org.telegram.desktop` does, so the hint is never trimmed), else the one app whose name
/// or declared icon matches.
fn sender_app<'a>(
    apps: &'a HashMap<String, crate::model::App>,
    b: &Banner,
) -> Option<&'a crate::model::App> {
    let hint = b.notice.hint("desktop-entry");
    let direct = (!hint.is_empty())
        .then(|| {
            apps.get(hint)
                .or_else(|| apps.get(&format!("{hint}.desktop")))
        })
        .flatten();
    let mut matches = apps.values().filter(|a| {
        a.name.eq_ignore_ascii_case(&b.notice.app_name)
            || !b.notice.app_icon.is_empty() && a.raw_icon == b.notice.app_icon
    });
    let candidate = matches.next();
    let unique = if matches.next().is_none() {
        candidate
    } else {
        None
    };
    direct.or(unique)
}
/// The icon a notice names for itself: its `app_icon`, or else an icon NAME in its image hint.
/// The spec lets `image-path` be either; a name there is the notice's icon, not a picture to
/// show beside the text (Pamac sends `system-software-install-symbolic`, with a desktop entry
/// that is only an autostart one).
fn sender_icon(b: &Banner) -> &str {
    if !b.notice.app_icon.is_empty() {
        return &b.notice.app_icon;
    }
    let image = match b.notice.hint("image-path") {
        "" => b.notice.hint("image_path"),
        image => image,
    };
    if std::path::Path::new(image).is_absolute() || image.contains("://") {
        ""
    } else {
        image
    }
}
/// The art of a sender no app or icon names: the information glyph, as the TS card had it.
const UNKNOWN_SENDER: &str = "nd-dialog-information-symbolic";
pub(crate) fn app_asset(art: &Artwork<'_>, b: &Banner) -> Option<Arc<crate::icon_memory::Asset>> {
    let theme = art.theme;
    let apps = art.catalogue;
    let namespace = art.namespace;
    let side = art.pixels(44);
    let m = crate::icon_memory::global()?;
    if let Some(app) = sender_app(apps, b)
        && let Some(key) = m.current_app(&app.id, 44, art.scale)
    {
        m.request(key.clone());
        if let Some(asset) = m.get(&key) {
            return Some(asset);
        }
        if !m.unavailable(&key) {
            return None;
        }
    }
    let name = sender_icon(b);
    if (std::path::Path::new(name).is_absolute() || name.starts_with("file://"))
        && let Some(a) = asset_image(namespace, b, name, side)
    {
        return Some(a);
    }
    if !std::path::Path::new(name).is_absolute()
        && !name.starts_with("file://")
        && !matches!(
            name,
            "" | "application-x-executable"
                | "application-default-icon"
                | "dialog-information"
                | "dialog-information-symbolic"
                | "image-missing"
                | "text-x-generic"
                | "audio-x-generic"
                | "video-x-generic"
                | "preferences-system-details-symbolic"
                | "preferences-system-symbolic"
                | "unknown"
        )
    {
        let key = m.named(theme, name, vec![], side, name.ends_with("-symbolic"));
        m.request(key.clone());
        if let Some(a) = m.get(&key) {
            return Some(a);
        }
        if !m.unavailable(&key) {
            return None;
        }
    }
    let reference = crate::paths::icon_reference();
    let extra = reference
        .parent()
        .map(|p| vec![p.to_path_buf()])
        .unwrap_or_default();
    let fallback_theme = reference
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("nidara");
    let key = m.named(fallback_theme, UNKNOWN_SENDER, extra, side, true);
    m.request(key.clone());
    m.get(&key)
}
pub(crate) fn text(
    c: &mut Canvas,
    look: &mut Look,
    s: &str,
    style: &TextStyle,
    r: [f64; 4],
    lines: usize,
    alpha: f32,
) {
    let s = s.replace(['\r', '\n'], " ");
    let graphemes: Vec<_> = s
        .grapheme_indices(true)
        .map(|(i, _)| i)
        .chain(std::iter::once(s.len()))
        .collect();
    let fits = |look: &mut Look, s: &str| {
        crate::cc::lay_out(look, s, style, r[2].max(1.) as f32)
            .ok()
            .filter(|l| {
                l.lines().len() <= lines
                    && l.measured_size().height <= r[3] as f32
                    && l.measured_size().width <= r[2] as f32 + 0.5
            })
    };
    let mut out = s.clone();
    if fits(look, &out).is_none() {
        let (mut lo, mut hi) = (0, graphemes.len().saturating_sub(1));
        while lo < hi {
            let mid = (lo + hi).div_ceil(2);
            let candidate = format!("{}…", s[..graphemes[mid]].trim_end());
            if fits(look, &candidate).is_some() {
                lo = mid;
            } else {
                hi = mid - 1;
            }
        }
        out = format!("{}…", s[..graphemes[lo]].trim_end());
    }
    let painted = crate::cc::lay_out(look, &out, style, r[2].max(1.) as f32).and_then(|layout| {
        c.clip(rect(r));
        let result = c.layout(&layout, (r[0] as f32, r[1] as f32), ink(alpha));
        c.pop_clip();
        result
    });
    if let Err(error) = painted {
        nk::diagnostics::warning(format!("paint shell label: {error}"));
    }
}
pub fn inside(r: [f64; 4], p: (f64, f64)) -> bool {
    p.0 >= r[0] && p.1 >= r[1] && p.0 < r[0] + r[2] && p.1 < r[1] + r[3]
}
fn rect(r: [f64; 4]) -> Rect {
    Rect {
        x: r[0] as f32,
        y: r[1] as f32,
        width: r[2] as f32,
        height: r[3] as f32,
    }
}
fn ink(a: f32) -> Color {
    Color::new([1., 1., 1., a])
}

#[cfg(test)]
mod tests {
    use super::*;
    fn banner(id: u32) -> Banner {
        Banner {
            notice: crate::notifications::Notice::parse(
                &serde_json::json!({"id": id, "summary": "A card"}).to_string(),
            )
            .unwrap(),
            instance: id as u64,
            content: 1,
            output: "a".into(),
            deadline: None,
            hovered: false,
            error: String::new(),
        }
    }
    #[test]
    fn an_icon_name_in_the_image_hint_is_the_notices_icon() {
        let icon = |extra: serde_json::Value| {
            let mut n = serde_json::json!({"id": 1, "summary": "A card"});
            n.as_object_mut()
                .unwrap()
                .extend(extra.as_object().unwrap().clone());
            let mut b = banner(1);
            b.notice = crate::notifications::Notice::parse(&n.to_string()).unwrap();
            sender_icon(&b).to_string()
        };
        let pamac =
            serde_json::json!({"hints": {"image-path": "system-software-install-symbolic"}});
        assert_eq!(icon(pamac), "system-software-install-symbolic");
        let old = serde_json::json!({"hints": {"image_path": "update-notifier"}});
        assert_eq!(icon(old), "update-notifier");
        // A picture is not an icon; an app_icon comes first.
        let photo = serde_json::json!({"hints": {"image-path": "/tmp/a/icon.png"}});
        assert_eq!(icon(photo), "");
        let uri = serde_json::json!({"hints": {"image-path": "file:///tmp/a/icon.png"}});
        assert_eq!(icon(uri), "");
        let both = serde_json::json!({"app_icon": "firefox", "hints": {"image-path": "x"}});
        assert_eq!(icon(both), "firefox");
    }
    #[test]
    fn a_desktop_entry_hint_finds_its_app_even_when_its_name_ends_in_desktop() {
        let app = |id: &str, name: &str| {
            (
                id.to_string(),
                crate::model::App {
                    id: id.into(),
                    name: name.into(),
                    ..Default::default()
                },
            )
        };
        let apps = HashMap::from([
            app("org.telegram.desktop.desktop", "Telegram"),
            app("org.telegram.desktop.extra.desktop", "Other"),
            app("firefox.desktop", "Firefox"),
        ]);
        let sent = |hint: &str, name: &str| {
            let mut b = banner(1);
            b.notice = crate::notifications::Notice::parse(
                &serde_json::json!({"id": 1, "app_name": name, "hints": {"desktop-entry": hint}})
                    .to_string(),
            )
            .unwrap();
            sender_app(&apps, &b).map(|a| a.id.clone())
        };
        assert_eq!(
            sent("org.telegram.desktop", "Telegram Desktop").as_deref(),
            Some("org.telegram.desktop.desktop")
        );
        assert_eq!(
            sent("firefox.desktop", "").as_deref(),
            Some("firefox.desktop")
        );
        assert_eq!(sent("firefox", "").as_deref(), Some("firefox.desktop"));
        assert_eq!(sent("", "Firefox").as_deref(), Some("firefox.desktop"));
        assert_eq!(sent("org.manjaro.pamac.tray", "Package Manager"), None);
    }
    #[test]
    fn an_unknown_sender_is_drawn_with_the_information_glyph_that_ships() {
        let theme = crate::paths::icon_reference();
        assert!(
            theme
                .join(format!("scalable/actions/{UNKNOWN_SENDER}.svg"))
                .is_file(),
            "{UNKNOWN_SENDER} is not in {theme:?}"
        );
    }
    #[test]
    fn a_dock_on_the_right_moves_the_cards_left_unless_it_hides() {
        let mut p = crate::prefs::Prefs::default();
        let slots = vec![crate::geometry::Slot::Icon; 4];
        let bottom = right_edge(1280., 720, &p, &slots);
        p.position = crate::geometry::Position::Right;
        let right = right_edge(1280., 720, &p, &slots);
        assert!(right < bottom - 64.);
        p.auto_hide = true;
        assert_eq!(right_edge(1280., 720, &p, &slots), bottom);
    }
}
