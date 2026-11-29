// SPDX-License-Identifier: GPL-3.0-or-later
//! Settings → AI (#1103 8k): what agents may do. The gates are ordinary Config1 switches
//! that only this window writes (`settingsOnly`: an agent is refused them even with every
//! gate open); the page adds three facts about the agent interface.
//!
//! The built-in Assistant's groups — its model and key, its glow, its file access — are
//! not drawn: the Assistant runs only under the TypeScript shell, and its settings come
//! with it when it is ported (owner, 29-11).
use crate::{exports::Exports, manifest::Group, session::Session};
use nk::{Ink, Node, Type, TypeScale, Weight};

pub const PAGE: &str = "ai";

/// The built-in Assistant's groups, by header.
const ASSISTANT: [&str; 3] = [
    "settings.ai.brain.group",
    "settings.ai.group.signal",
    "settings.ai.group.files",
];

/// Whether this window draws a group of the page.
pub fn drawn(group: &Group) -> bool {
    !group
        .i18n
        .as_deref()
        .is_some_and(|header| ASSISTANT.contains(&header))
}

/// The MCP manifest an agent is told to register: `nidara-setup` writes it.
pub const CONNECT: &str = "~/.config/nidara/.mcp.json";

/// One of the page's own rows: a fact, with its value at the row's end; none while the
/// value is not known.
pub fn fact(
    name: &str,
    i18n: &str,
    id: &str,
    session: &Session,
    types: &TypeScale,
    e: &Exports,
) -> Result<Option<Node>, String> {
    let value = match name {
        "mcpConnectPath" => CONNECT.to_owned(),
        "exposedSettings" => match exposed(session) {
            Some(count) => count.to_string(),
            // Not "0" before the registry answers: that would be a claim.
            None => return Ok(None),
        },
        "stateRead" => e.text("settings.ai.state-read.value")?.to_owned(),
        _ => return Err(format!("ai: no row {name}")),
    };
    let body = types.style(Type::Body, Weight::Regular);
    Ok(Some(
        nk::ListRow::new(id, e.text(i18n)?, body.clone())
            .subtitle(
                e.text(&format!("{i18n}.desc"))?,
                types.style(Type::Small, Weight::Regular),
            )
            .trailing(nk::Label::new(format!("{id}/value"), value, body).ink(Ink::Dim))
            .into(),
    ))
}

/// How many settings an agent can find and change (`describeConfig`): the writable ones
/// served here. The gates are not among them. None before the first snapshot.
pub fn exposed(session: &Session) -> Option<usize> {
    session.store().map(|store| {
        store
            .keys()
            .filter(|(_, k)| k.available && k.entry["writable"].as_bool() == Some(true))
            .count()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn group(header: &str) -> Group {
        Group {
            i18n: Some(header.into()),
            items: vec![],
            custom: None,
            footer: None,
            footer_when: None,
        }
    }

    #[test]
    fn the_assistant_s_groups_are_left_for_it() {
        for header in ASSISTANT {
            assert!(!drawn(&group(header)), "{header}");
        }
        for header in [
            "settings.ai.group.access",
            "settings.ai.group.other-apps",
            "settings.ai.group.mcp",
            "settings.ai.group.surface",
        ] {
            assert!(drawn(&group(header)), "{header}");
        }
    }

    #[test]
    fn only_what_an_agent_may_change_is_counted() {
        let (mut s, _) = Session::start();
        assert_eq!(exposed(&s), None, "not known before the first snapshot");
        let schema = serde_json::json!({"schemaVersion": 1, "keys": {
            "a": {"type": "boolean", "value": true, "writable": true, "available": true},
            "b": {"type": "boolean", "value": true, "writable": true, "available": false},
            "ai.allowScreenshot": {"type": "boolean", "value": true, "writable": false,
                "settingsOnly": true, "available": true},
        }});
        s.handle(crate::session::Raw::Snapshot(Ok((
            1,
            0,
            schema.to_string(),
        ))));
        assert_eq!(exposed(&s), Some(1));
    }
}
