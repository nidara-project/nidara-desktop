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

/// An action declared to the broker, and the offer a host makes of it for one value.
fn declared(action: &str, risk: &str) -> Value {
    json!({"app":"org.nidara.Desktop", "action":action, "changes":true, "risk":risk,
        "undoable":risk != "destructive"})
}

fn made(action: &str, risk: &str, value: &str) -> Value {
    json!({
        "slot":1, "app":"org.nidara.Desktop", "action":action, "label":value,
        "target":{"instance":3, "object":11, "revision":7},
        "effect":{"kind":"act"}, "risk":risk, "undoable":risk != "destructive"
    })
}

async fn proposals() {
    let open = made("open", "low", "PRIVATE_A");
    let mut f = Fixture::proposing(&declared("open", "low"), 2).await;
    f.offered("open", "PRIVATE_A", &open).await;
    f.apply(&open, "done", None).await; // `next` fails if a question comes first.
    f.offered("open", "PRIVATE_NOWHERE", &Value::Null).await;
    let log = f.finish(true).await;
    assert!(log.contains("action=open decision=low-risk result=done"));
    assert_eq!(log.matches("action=unlisted decision=denied").count(), 2);
    assert_eq!(log.matches("action=open decision=denied").count(), 1);
    println!("ok - low risk runs unasked, an undeclared or refused proposal does not");

    let edit = made("edit", "sensitive", "PRIVATE_A");
    let other = made("edit", "sensitive", "PRIVATE_B");
    let mut f = Fixture::proposing(&declared("edit", "sensitive"), 2).await;
    f.offered("edit", "PRIVATE_A", &edit).await;
    f.choose(&edit, "always").await;
    f.apply(&edit, "done", None).await;
    f.offered("edit", "PRIVATE_A", &edit).await;
    f.apply(&edit, "done", None).await;
    f.offered("edit", "PRIVATE_B", &other).await;
    f.choose(&other, "never").await;
    f.finish(true).await;
    println!("ok - always covers the same values only");

    let erase = made("erase", "destructive", "PRIVATE_A");
    for decision in ["never", "always"] {
        let mut f = Fixture::proposing(&declared("erase", "destructive"), 2).await;
        f.offered("erase", "PRIVATE_A", &erase).await;
        f.choose(&erase, "once").await;
        f.apply(&erase, "done", None).await;
        f.offered("erase", "PRIVATE_A", &erase).await;
        f.choose(&erase, decision).await;
        // "always" is not an answer here: the task ends with nothing applied.
        let log = f.finish(decision == "never").await;
        assert_eq!(log.matches("decision=once result=done").count(), 1);
    }
    println!("ok - destructive asks every time and cannot be always");

    for (field, value) in [
        ("/risk", json!("low")),
        ("/app", json!("org.example.Notes")),
        ("/action", json!("open")),
        ("/undoable", json!(false)),
        ("/effect", json!({"kind":"read"})),
        ("/label", json!("PRIVATE\u{202e}")),
    ] {
        let mut offer = made("swap", "sensitive", "PRIVATE_A");
        *offer.pointer_mut(field).unwrap() = value;
        let mut f = Fixture::proposing(&declared("swap", "sensitive"), 2).await;
        f.offered("swap", "PRIVATE_A", &offer).await;
        assert!(!f.finish(false).await.contains("result=done"));
    }
    println!("ok - an offer that is not the declared action ends the task");

    let mut f = Fixture::proposing(&declared("swap", "sensitive"), 2).await;
    f.message("propose").await;
    f.revoke("policy").await;
    f.finish(false).await;
    let f = Fixture::proposing(&declared("flood", "sensitive"), 2).await;
    f.finish(false).await;
    // Seeing the screen is allowed, changing it is not: even low risk needs that.
    let f = Fixture::proposing(&declared("open", "low"), 1).await;
    assert_eq!(f.finish(false).await.lines().count(), 1);
    println!("ok - revocation, size and the global policy bound a proposal");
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
    proposals().await;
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
