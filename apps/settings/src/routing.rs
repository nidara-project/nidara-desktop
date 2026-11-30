// SPDX-License-Identifier: GPL-3.0-or-later
//! Identities (PHASE1.md D1 [A1]): the bus names Settings owns, and the activation token a
//! request may carry. What it answers is `entry`.
//!
//! | Bus name | Owned by |
//! |---|---|
//! | `org.nidara.SettingsNative` | Settings: the one name `Config1` trusts |
//! | `org.nidara.Settings` | Settings too: the entry point every client calls |
//!
//! One connection for everything: the one the [`Client`] calls `Config1` on, so "the
//! sender owns `org.nidara.SettingsNative`" holds per call.
//!
//! [`Client`]: crate::client::Client

pub const NATIVE: &str = "org.nidara.SettingsNative";
pub const ENTRY: &str = "org.nidara.Settings";
pub const PATH: &str = "/org/nidara/Settings";

/// Optional metadata on the existing Request(as), not a new remote action method.
pub const ACTIVATION_ARG: &str = "--xdg-activation-token";
pub(crate) fn activation_metadata(args: &[String]) -> Result<(&[String], Option<String>), String> {
    // page/app IDs are positional; a literal ID equal to this marker is still an ID.
    let positional = match args.first().map(String::as_str) {
        // The token alone: the system menu's "open Settings".
        Some(ACTIVATION_ARG) => 0,
        Some("page" | "app") => 2,
        Some("queryUI") if args.get(1).is_some_and(|a| a != ACTIVATION_ARG) => 2,
        _ => 1,
    };
    if let Some(index) = args
        .iter()
        .enumerate()
        .skip(positional)
        .find_map(|(i, a)| (a == ACTIVATION_ARG).then_some(i))
    {
        if index + 2 != args.len() || args[index + 1].is_empty() || args[index + 1].contains('\0') {
            return Err("invalid activation metadata".into());
        }
        Ok((&args[..index], Some(args[index + 1].clone())))
    } else {
        Ok((args, None))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(a: &[&str]) -> Vec<String> {
        a.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn activation_metadata_keeps_tokens_opaque_and_the_request_s_words() {
        let marked = args(&["page", "appearance", ACTIVATION_ARG, " opaque 日本語 "]);
        assert_eq!(
            activation_metadata(&marked).unwrap(),
            (&marked[..2], Some(" opaque 日本語 ".into()))
        );
        // A page id equal to the marker is still an id.
        let literal = args(&["page", ACTIVATION_ARG]);
        assert_eq!(activation_metadata(&literal).unwrap(), (&literal[..], None));
    }
    #[test]
    fn malformed_activation_is_rejected_without_echoing_token() {
        for a in [
            args(&["open", ACTIVATION_ARG]),
            args(&["open", ACTIVATION_ARG, ""]),
            args(&["open", ACTIVATION_ARG, "bad\0secret"]),
            args(&["open", ACTIVATION_ARG, "secret", ACTIVATION_ARG, "other"]),
        ] {
            let error = activation_metadata(&a).unwrap_err();
            assert!(!error.contains("secret"));
        }
    }
}
