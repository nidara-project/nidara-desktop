// SPDX-License-Identifier: GPL-3.0-or-later
//! Opt-in OS test. Run in its own executable so the selected worker is this
//! very test binary, with no switch or test escape hatch in the broker.
#[path = "contained/fixture.rs"]
mod fixture;
#[path = "contained/worker.rs"]
mod worker;

use fixture::Fixture;
use serde_json::{Value, json};
use std::time::Duration;

fn offer(slot: u32, kind: &str) -> Value {
    let effect = match kind {
        "read" => json!({"kind":"read"}),
        "replace" => json!({"kind":"replace", "value":"PRIVATE_REPLACEMENT"}),
        "deliver" => json!({"kind":"deliver", "destination":"inbox.test"}),
        _ => unreachable!(),
    };
    json!({
        "slot":slot, "app":"org.example.Notes", "action":kind,
        "target":{"instance":3, "object":11, "revision":7}, "label":"PRIVATE_LABEL",
        "effect":effect, "risk":"sensitive", "undoable":kind == "replace"
    })
}

fn main() {
    if std::env::args_os().next().unwrap() == "/worker" {
        return worker::run();
    }
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap()
        .block_on(async {
            tokio::time::timeout(Duration::from_secs(60), checks())
                .await
                .expect("isolation check timed out");
        });
}

async fn checks() {
    let a = offer(1, "read");
    let mut f = Fixture::start(vec![a.clone()], 1, 15000).await;
    f.choose(&a, "once").await;
    f.apply(&a, "done", Some("PRIVATE_NOTE_A")).await;
    let log = f.finish(true).await;
    assert!(log.contains("action=read decision=once result=done"));
    assert_eq!(log.matches("decision=denied").count(), 2);
    println!("ok - isolated read, no second note, no replay, redacted audit");

    let edit = offer(3, "replace");
    let mut f = Fixture::start(vec![edit.clone()], 2, 15000).await;
    f.choose(&edit, "once").await;
    f.apply(&edit, "done", None).await;
    assert!(
        f.finish(true)
            .await
            .contains("action=replace decision=once result=done")
    );
    println!("ok - separate write, exact value and object");

    let send = offer(4, "deliver");
    let mut other = offer(5, "deliver");
    other["effect"]["destination"] = json!("outside.test");
    let mut f = Fixture::start(vec![send.clone(), other.clone()], 2, 15000).await;
    f.choose(&send, "always").await;
    f.apply(&send, "done", None).await;
    f.choose(&other, "never").await;
    assert!(
        f.finish(true)
            .await
            .contains("action=deliver decision=never result=failed")
    );
    println!("ok - separate delivery and destination-specific decision");

    let first = offer(6, "read");
    let mut f = Fixture::start(vec![first.clone(), offer(7, "read")], 1, 15000).await;
    f.choose(&first, "never").await;
    assert_eq!(f.finish(true).await.matches("decision=never").count(), 2);

    let read = offer(10, "read");
    let edit = offer(12, "replace");
    let mut f = Fixture::start(
        vec![read.clone(), offer(11, "read"), edit.clone()],
        2,
        15000,
    )
    .await;
    f.choose(&read, "always").await;
    f.apply(&read, "done", Some("PRIVATE_NOTE_A")).await;
    f.apply(&offer(11, "read"), "done", Some("PRIVATE_NOTE_A"))
        .await;
    f.choose(&edit, "never").await;
    assert_eq!(f.finish(true).await.matches("decision=always").count(), 2);
    println!("ok - always and never are scoped to one kind of action");

    // Change one field at a time. The second offer must prompt. The third
    // repeats the original request in a fresh slot and needs no new choice.
    for (field, value) in [
        ("/label", json!("PRIVATE_OTHER_LABEL")),
        ("/target/object", json!(12)),
        ("/effect/value", json!("PRIVATE_OTHER_VALUE")),
        ("/target/revision", json!(8)),
    ] {
        let first = offer(15, "replace");
        let mut other = offer(16, "replace");
        *other.pointer_mut(field).unwrap() = value;
        let same = offer(17, "replace");
        let mut f =
            Fixture::start(vec![first.clone(), other.clone(), same.clone()], 2, 15000).await;
        f.choose(&first, "always").await;
        f.apply(&first, "done", None).await;
        f.choose(&other, "never").await;
        f.apply(&same, "done", None).await;
        let log = f.finish(true).await;
        assert_eq!(log.matches("decision=always result=done").count(), 2);
        assert_eq!(log.matches("decision=never result=failed").count(), 1);
        println!("ok - changing {field} prompts again for a replacement");
    }

    for key in ["revision", "object", "instance"] {
        let edit = offer(8, "replace");
        let mut f = Fixture::start(vec![edit.clone()], 2, 15000).await;
        let msg = f.next("prompt", &edit).await;
        let mut observed = edit["target"].clone();
        observed[key] = json!(999);
        f.send(
            json!({"type":"choice","serial":msg["serial"],"observed":observed,"decision":"once"}),
        )
        .await;
        assert!(
            f.finish(true)
                .await
                .contains("decision=stale result=failed")
        );
    }
    let edit = offer(8, "replace");
    let mut f = Fixture::start(vec![edit.clone()], 2, 15000).await;
    f.choose(&edit, "once").await;
    f.apply(&edit, "failed", None).await;
    assert!(f.finish(true).await.contains("decision=once result=failed"));
    println!("ok - stale confirmations and failed preconditions");

    let f = Fixture::start(vec![offer(20, "read")], 1, 15000).await;
    assert!(
        f.finish(false)
            .await
            .contains("action=unlisted decision=denied")
    );
    let read = offer(21, "read");
    let mut f = Fixture::start(vec![read.clone(), offer(22, "deliver")], 2, 15000).await;
    f.choose(&read, "once").await;
    f.apply(&read, "done", Some("PRIVATE_NOTE_A")).await;
    assert!(
        f.finish(false)
            .await
            .contains("action=unlisted decision=denied")
    );
    println!("ok - worker cannot self-approve or inject a destination after reading");

    let edit = offer(9, "replace");
    let mut f = Fixture::start(vec![edit.clone()], 2, 15000).await;
    f.choose(&edit, "once").await;
    f.apply(&edit, "unknown", None).await;
    assert!(
        f.finish(true)
            .await
            .contains("decision=once result=unknown")
    );

    let edit = offer(61, "replace");
    let mut f = Fixture::start(vec![edit.clone()], 2, 15000).await;
    f.choose(&edit, "once").await;
    f.next("apply", &edit).await;
    f.revoke("owner").await;
    assert!(
        f.finish(false)
            .await
            .contains("decision=once result=unknown")
    );
    println!("ok - lost acknowledgement remains unknown and is never retried");

    for (policy, kind) in [(0, "read"), (1, "replace"), (1, "deliver")] {
        let f = Fixture::start(vec![offer(1, kind)], policy, 15000).await;
        let log = f.finish(false).await;
        assert_eq!(log.lines().count(), 1);
    }
    println!("ok - missing or insufficient global policy blocks the task");

    // The parent worker exits after the denial, without waiting for either
    // of its descendants. They must not inherit the task.
    let a = offer(60, "read");
    let mut f = Fixture::start(vec![offer(62, "read"), a.clone()], 1, 15000).await;
    let msg = f.next("prompt", &a).await;
    let children = f.children();
    f.send(json!({"type":"choice", "serial":msg["serial"], "observed":a["target"], "decision":"never"})).await;
    f.finish(true).await;
    fixture::assert_stopped(children);
    println!("ok - primary worker exit takes the descendants with it");

    let mut f = Fixture::start(vec![a.clone()], 1, 15000).await;
    f.next("prompt", &a).await;
    let children = f.children();
    f.crash_broker().await;
    fixture::assert_stopped(children);
    println!("ok - broker crash cannot orphan the worker");

    for result in ["failed", "unknown"] {
        let first = offer(13, "replace");
        let second = offer(14, "replace");
        let mut f = Fixture::start(vec![first.clone(), second.clone()], 2, 15000).await;
        f.choose(&first, "always").await;
        f.apply(&first, result, None).await;
        f.choose(&second, "never").await;
        f.finish(true).await;
    }
    println!("ok - a failed or uncertain first operation cannot establish an always grant");

    // A slow reader of the audit must never block the revocation path.
    let mut f = Fixture::start(vec![offer(30, "read"), a.clone()], 1, 15000).await;
    f.small_audit_pipe();
    f.next("prompt", &a).await;
    let children = f.children();
    f.revoke("host").await;
    fixture::assert_stopped(children);
    let log = f.finish(false).await;
    assert_eq!(log.matches("decision=denied").count(), 60);
    println!("ok - audit backpressure cannot delay revocation");

    for reason in [
        "host", "owner", "policy", "daemon", "hyalo", "lock", "expiry",
    ] {
        let a = offer(60, "read");
        let lifetime = if reason == "expiry" { 1500 } else { 15000 };
        let mut f = Fixture::start(vec![a.clone()], 1, lifetime).await;
        f.next("prompt", &a).await;
        let children = f.children();
        f.revoke(reason).await;
        let log = f.finish(false).await;
        assert!(log.contains("decision=pending result=failed"));
        fixture::assert_stopped(children);
        println!("ok - {reason} revokes the worker, setsid child and grandchild");
    }
}
