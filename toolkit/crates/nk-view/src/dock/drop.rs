// SPDX-License-Identifier: LGPL-3.0-or-later
//! What the dock takes from a drop of files and folders (`text/uri-list`): their local
//! paths, all or none, within bounds a request to open them can carry.
use std::path::PathBuf;

/// Files and folders.
pub const URI_LIST: &str = "text/uri-list";
/// At most this many URIs are taken from one drop (Applications1's bound for Open).
pub const MAX_URIS: usize = 128;

/// The local file URIs of a `text/uri-list`, in order, at most `MAX_URIS`: comments,
/// blank lines are ignored. Invalid/non-local items or exceeded bounds reject the
/// whole list: never silently lose one item from an open request.
pub fn uris(data: &[u8]) -> Vec<String> {
    let Ok(text) = std::str::from_utf8(data) else {
        return Vec::new();
    };
    let lines: Vec<_> = text
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .collect();
    if lines.len() > MAX_URIS
        || lines.iter().any(|l| path(l).is_none())
        || lines.iter().map(|l| l.len()).sum::<usize>() > 256 * 1024
    {
        return Vec::new();
    }
    lines.into_iter().map(str::to_owned).collect()
}

/// The local path a `file:` URI names (`file:///p` or `file://localhost/p`,
/// percent-decoded); None for anything else.
pub fn path(uri: &str) -> Option<PathBuf> {
    let rest = uri.strip_prefix("file://")?;
    let rest = rest.strip_prefix("localhost").unwrap_or(rest);
    if !rest.starts_with('/') || rest.contains(['?', '#']) {
        return None;
    }
    let bytes = rest.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut n = 0;
    while n < bytes.len() {
        if bytes[n] == b'%' {
            let hex = std::str::from_utf8(bytes.get(n + 1..n + 3)?).ok()?;
            out.push(u8::from_str_radix(hex, 16).ok()?);
            n += 3;
        } else {
            out.push(bytes[n]);
            n += 1;
        }
    }
    if out.contains(&0) {
        return None;
    }
    use std::os::unix::ffi::OsStringExt;
    Some(PathBuf::from(std::ffi::OsString::from_vec(out)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_local_files_are_taken() {
        let list = b"# from a file manager\r\nfile:///home/u/My%20Docs\r\nhttps://x.org/a\r\nfile://localhost/tmp/a.pdf\r\nfile://host/x\r\n\r\nfile:///bad%00\r\n";
        assert_eq!(uris(list), Vec::<String>::new());
        assert_eq!(
            path("file:///home/u/My%20Docs"),
            Some(PathBuf::from("/home/u/My Docs"))
        );
        assert_eq!(path("file:///a%2"), None);
        assert_eq!(path("file:///a#fragment"), None);
        assert_eq!(
            uris(b"# comment\r\nfile:///a%20b\r\nfile:///c\n"),
            ["file:///a%20b", "file:///c"]
        );
        assert!(uris(b"file:///a\nfile://host/b\n").is_empty());
        assert!(uris(&[255]).is_empty());
        assert!(uris("file:///a\n".repeat(MAX_URIS + 1).as_bytes()).is_empty());
    }
}
