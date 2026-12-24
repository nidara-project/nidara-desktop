// SPDX-License-Identifier: GPL-3.0-or-later
use super::*;
use serde_json::{Value, json};

fn task() -> Value {
    json!({
        "agent":1, "task":2, "program":"/workers/mock", "lifetime_ms":1000,
        "offers":[{
            "slot":1, "app":"org.example.Notes", "action":"share",
            "label":"a", "target":{"instance":1, "object":1, "revision":0},
            "risk":"sensitive", "undoable":false,
            "effect":{"kind":"deliver", "destination":"mailbox.test"}
        }]
    })
}

#[test]
fn the_worker_can_only_name_a_slot() {
    assert!(matches!(
        serde_json::from_str(r#"{"call":3}"#).unwrap(),
        Ask::Call(Call { call: 3 })
    ));
    for input in [
        r#"{"type":"choice","decision":"always"}"#,
        r#"{"call":1,"decision":"once"}"#,
        r#"{"call":1,"call":2}"#,
        r#"{"call":1,"destination":"outside.test"}"#,
        r#"{"call":1,"value":"new"}"#,
        r#"{"call":1,"object":2}"#,
        r#"{"call":-1}"#,
        r#"{"call":4294967296}"#,
    ] {
        assert!(serde_json::from_str::<Ask>(input).is_err(), "{input}");
    }
}

#[tokio::test]
async fn incomplete_or_oversized_messages_never_dispatch() {
    let line = b"{\"call\":1}\n";
    assert!(
        receive::<Call>(&mut &line[..], line.len() as u64)
            .await
            .is_ok()
    );
    assert!(
        receive::<Call>(&mut &line[..], line.len() as u64 - 1)
            .await
            .is_err()
    );
    assert!(
        receive::<Call>(&mut &line[..line.len() - 1], CALL_LIMIT)
            .await
            .is_err()
    );
}

#[test]
fn malformed_or_ambiguous_offers_fail_as_a_whole() {
    let valid = |v| serde_json::from_value::<Task>(v).is_ok_and(|t| t.valid());
    assert!(valid(task()));
    for (field, bad) in [
        ("/offers/0/app", json!("line\nbreak")),
        ("/offers/0/label", json!("a\u{202e}b")),
        ("/offers/0/risk", json!("low")), // A delivery always asks.
        ("/offers/0/target/instance", json!(0)),
        ("/offers/0/action", json!("")),
        (
            "/offers/0/effect/destination",
            json!("https://example.test/"),
        ),
        ("/offers/0/slot", json!(0)),
        ("/offers/0/risk", json!(null)),
        ("/lifetime_ms", json!(0)),
        ("/lifetime_ms", json!(300_001)),
        ("/program", json!("relative")),
    ] {
        let mut v = task();
        *v.pointer_mut(field).unwrap() = bad;
        assert!(!valid(v), "{field}");
    }
    let mut v = task();
    v["offers"][0]["scope"] = json!("all");
    assert!(!valid(v));
    let mut v = task();
    let offer = v["offers"][0].clone();
    v["offers"].as_array_mut().unwrap().push(offer);
    assert!(!valid(v));
}

#[test]
fn a_preference_is_not_a_blanket_grant() {
    let task: Task = serde_json::from_value(task()).unwrap();
    let first = &task.offers[0];
    assert!(task.needs_control());
    let mut other = serde_json::to_value(first).unwrap();
    other["slot"] = json!(2);
    assert!(first.same_scope(&serde_json::from_value(other.clone()).unwrap()));
    for (field, value) in [
        ("/app", json!("org.example.Other")),
        ("/action", json!("export")),
        ("/label", json!("different wording")),
        ("/target/instance", json!(2)),
        ("/target/object", json!(2)),
        ("/target/revision", json!(1)),
        ("/risk", json!("destructive")),
        ("/undoable", json!(true)),
        ("/effect/destination", json!("other.test")),
        ("/effect", json!({"kind":"read"})),
    ] {
        let mut changed = other.clone();
        *changed.pointer_mut(field).unwrap() = value;
        let changed: Offer = serde_json::from_value(changed).unwrap();
        assert!(!first.same_scope(&changed), "{field}");
    }
}

#[test]
fn a_replacement_decision_is_bound_to_the_displayed_value() {
    let mut offer = task()["offers"][0].clone();
    offer["action"] = json!("replace");
    offer["effect"] = json!({"kind":"replace", "value":"Approved"});
    let first: Offer = serde_json::from_value(offer.clone()).unwrap();
    offer["slot"] = json!(2);
    assert!(first.same_scope(&serde_json::from_value(offer.clone()).unwrap()));
    offer["effect"]["value"] = json!("Unconfirmed");
    assert!(!first.same_scope(&serde_json::from_value(offer).unwrap()));
}

fn declared() -> Value {
    json!({"app":"org.nidara.Desktop", "action":"erase", "changes":true,
        "risk":"destructive", "undoable":false})
}

#[test]
fn a_proposal_carries_only_a_name_and_text_values() {
    assert!(matches!(
        serde_json::from_str(r#"{"propose":"erase","values":["a"]}"#).unwrap(),
        Ask::Propose(p) if p.valid()
    ));
    for input in [
        r#"{"propose":"erase"}"#,
        r#"{"propose":"erase","values":"a"}"#,
        r#"{"propose":"erase","values":[1]}"#,
        r#"{"propose":"erase","values":[],"risk":"low"}"#,
        r#"{"propose":"erase","values":[],"call":1}"#,
        r#"{"propose":"erase","propose":"open","values":[]}"#,
    ] {
        assert!(serde_json::from_str::<Ask>(input).is_err(), "{input}");
    }
    let of = |values| Proposal {
        propose: "erase".into(),
        values,
    };
    assert!(!of(vec!["a\0b".into()]).valid());
    assert!(!of(vec![String::new(); MAX_VALUES + 1]).valid());
}

#[test]
fn proposals_are_declared_once_and_count_for_the_policy() {
    let with = |proposals: Value| {
        let mut v = task();
        v["offers"] = json!([]);
        v["proposals"] = proposals;
        serde_json::from_value::<Task>(v).unwrap()
    };
    let one = with(json!([declared()]));
    assert!(one.valid() && one.needs_control());
    assert_eq!(one.line_limit(), PROPOSAL_LIMIT);
    let mut read = declared();
    read["changes"] = json!(false);
    assert!(!with(json!([read])).needs_control());
    assert!(!with(json!([])).valid());
    assert!(!with(json!([declared(), declared()])).valid());
    let plain: Task = serde_json::from_value(task()).unwrap();
    assert_eq!(plain.line_limit(), CALL_LIMIT);
}

#[test]
fn an_offer_must_be_the_declared_action() {
    let declared: Declared = serde_json::from_value(declared()).unwrap();
    let offer = json!({
        "slot":1, "app":"org.nidara.Desktop", "action":"erase", "label":"a",
        "target":{"instance":1, "object":1, "revision":0},
        "risk":"destructive", "undoable":false, "effect":{"kind":"act"}
    });
    let covers = |v| declared.covers(&serde_json::from_value(v).unwrap());
    assert!(covers(offer.clone()));
    for (field, value) in [
        ("/app", json!("org.example.Other")),
        ("/action", json!("open")),
        ("/risk", json!("sensitive")),
        ("/undoable", json!(true)),
        ("/effect", json!({"kind":"read"})),
    ] {
        let mut changed = offer.clone();
        *changed.pointer_mut(field).unwrap() = value;
        assert!(!covers(changed), "{field}");
    }
}

#[test]
fn a_low_risk_change_must_be_undoable() {
    for (effect, undoable, valid) in [
        (json!({"kind":"read"}), false, true),
        (json!({"kind":"act"}), true, true),
        (json!({"kind":"act"}), false, false),
        (json!({"kind":"replace", "value":"a"}), false, false),
        (json!({"kind":"deliver", "destination":"a"}), true, false),
    ] {
        let mut offer = task()["offers"][0].clone();
        offer["risk"] = json!("low");
        offer["effect"] = effect;
        offer["undoable"] = json!(undoable);
        let offer: Offer = serde_json::from_value(offer).unwrap();
        assert_eq!(offer.valid(), valid);
    }
}
