// SPDX-License-Identifier: GPL-3.0-or-later
use super::*;

#[test]
fn every_gate_has_its_own_non_cached_challenge() {
    let policy = include_str!("../../../../../config/polkit/org.nidara.ai.policy");
    let mut actions = std::collections::BTreeSet::new();
    for gate in registry::keys()
        .iter()
        .filter(|k| registry::settings_only(k))
    {
        let id = action(gate).unwrap();
        let marker = format!("<action id=\"{id}\">");
        let body = policy
            .split_once(&marker)
            .unwrap()
            .1
            .split_once("</action>")
            .unwrap()
            .0;
        assert!(body.contains("<allow_active>auth_self</allow_active>"));
        assert!(body.contains("<allow_any>no</allow_any>"));
        assert!(body.contains("<allow_inactive>no</allow_inactive>"));
        assert!(actions.insert(id));
    }
    assert_eq!(actions.len(), 6);
    assert_eq!(actions.len(), policy.matches("<action ").count());
    assert!(!policy.contains("_keep"));
    assert!(action(registry::find("appearance.darkMode").unwrap()).is_none());
}

#[tokio::test]
async fn only_the_requested_gate_and_connection_can_use_an_answer() {
    let prompts = Prompts::default();
    let pending = prompts.start(CONTROL, ":1.9").unwrap();
    assert!(pending.valid(CONTROL));
    assert!(!pending.valid(SIGHT));
    assert!(prompts.start(CONTROL, ":1.10").is_err());
    prompts.disconnected(":1.10");
    prompts.changed("ai.allowMcp");
    assert!(pending.valid(CONTROL));
    prompts.disconnected(":1.9");
    tokio::time::timeout(Duration::from_secs(1), pending.revoked())
        .await
        .unwrap();
    assert!(!pending.valid(CONTROL));
    drop(pending);
    assert!(prompts.start(CONTROL, ":1.10").is_ok());
}

#[test]
fn even_an_idempotent_revocation_invalidates_a_delayed_grant() {
    let prompts = Prompts::default();
    for (gate, revoke) in [
        (CONTROL, CONTROL),
        (CONTROL, SIGHT),
        (SIGHT, CONTROL),
        ("ai.allowMcp", "ai.allowMcp"),
    ] {
        let request = prompts.start(gate, ":1.1").unwrap();
        prompts.changed(revoke);
        assert!(!request.valid(gate));
    }
    let expired = Request {
        key: CONTROL,
        sender: ":1.1".into(),
        cancelled: watch::channel(false).0,
        deadline: Instant::now(),
    };
    assert!(!expired.valid(CONTROL));
}
