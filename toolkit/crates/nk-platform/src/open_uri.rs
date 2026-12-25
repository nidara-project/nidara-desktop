// SPDX-License-Identifier: LGPL-3.0-or-later
//! Opening an address in the app the person chose for it: the `OpenURI` portal
//! (`org.freedesktop.portal.OpenURI`), as `gtk_show_uri` and SwiftUI's `openURL` do. The
//! portal picks the handler and may ask the person; the app never starts one itself, so a
//! sandboxed app opens links the same way.

use std::collections::HashMap;
use zbus::blocking::{Connection, Proxy};
use zbus::zvariant::Value;

/// The address's scheme (`https`, `mailto`), when it is an absolute address (RFC 3986:
/// a letter, then letters, digits, `+`, `-` or `.`, then `:`). Anything else is not opened.
pub fn scheme(uri: &str) -> Option<&str> {
    let (scheme, rest) = uri.split_once(':')?;
    let mut chars = scheme.chars();
    let first = chars.next()?;
    (first.is_ascii_alphabetic()
        && chars.all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'))
        && !rest.is_empty()
        && !uri.chars().any(char::is_control))
    .then_some(scheme)
}

/// Asks the portal to open `uri`. It returns once the portal took the request; what opens it,
/// and whether the person allows it, is the portal's. Call it off the interface's thread:
/// it waits for the session bus.
pub fn open_uri(uri: &str) -> Result<(), String> {
    if scheme(uri).is_none() {
        return Err(format!("not an absolute address: {uri:?}"));
    }
    let bus = Connection::session().map_err(|e| format!("session bus: {e}"))?;
    let portal = Proxy::new(
        &bus,
        "org.freedesktop.portal.Desktop",
        "/org/freedesktop/portal/desktop",
        "org.freedesktop.portal.OpenURI",
    )
    .map_err(|e| format!("OpenURI portal: {e}"))?;
    let options: HashMap<&str, Value<'_>> = HashMap::new();
    portal
        .call_method("OpenURI", &("", uri, options))
        .map(drop)
        .map_err(|e| format!("OpenURI {uri}: {e}"))
}

/// Asks the portal to open the file at `path` in the app the person chose for its kind. As
/// `open_uri`: call it off the interface's thread. The portal takes no `file:` address, only
/// the file already open.
pub fn open_file(path: &std::path::Path) -> Result<(), String> {
    let what = path.display();
    let file = std::fs::File::open(path).map_err(|e| format!("{what}: {e}"))?;
    let bus = Connection::session().map_err(|e| format!("session bus: {e}"))?;
    let portal = Proxy::new(
        &bus,
        "org.freedesktop.portal.Desktop",
        "/org/freedesktop/portal/desktop",
        "org.freedesktop.portal.OpenURI",
    )
    .map_err(|e| format!("OpenURI portal: {e}"))?;
    let options: HashMap<&str, Value<'_>> = HashMap::new();
    let fd = zbus::zvariant::Fd::from(&file);
    portal
        .call_method("OpenFile", &("", fd, options))
        .map(drop)
        .map_err(|e| format!("OpenFile {what}: {e}"))
}

#[cfg(test)]
mod tests {
    use super::scheme;

    #[test]
    fn only_absolute_addresses_have_a_scheme() {
        assert_eq!(scheme("https://nidara.org"), Some("https"));
        assert_eq!(scheme("mailto:someone@example.org"), Some("mailto"));
        assert_eq!(scheme("web+app:x"), Some("web+app"));
        for refused in [
            "",
            "nidara.org",
            "/home/me/file",
            ":nothing",
            "1http://x",
            "https:",
            "ht tp://x",
            "https://x\ny",
        ] {
            assert_eq!(scheme(refused), None, "{refused:?}");
        }
    }
}
