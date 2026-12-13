// SPDX-License-Identifier: GPL-3.0-or-later
//! What agents may do: the gates in `org.nidara.ai` (#1103 8k), with config-entries.ts's
//! names and descriptions. Every one is read-only through Config1 (`writable: false`),
//! because a gate an agent could flip through the door it guards is no gate: only the
//! installed native Settings can request grants (`Operation::ChangeConsent` and polkit).
//! sessiond and Hyalo read four of them through `nidara_access::Consent`; the MCP server
//! and the computer-use helpers read the rest from GSettings themselves.
use super::*;

/// A gate: one boolean in `org.nidara.ai`, drawn as a switch. The closures capture
/// nothing but literals, so they are the plain functions a `Key` holds.
macro_rules! gate {
    ($name:literal, $key:literal, $i18n:literal, $desc:literal, $set:expr) => {
        Key {
            name: $name,
            desc: $desc,
            kind: Kind::Boolean,
            // Never through Config1's ordinary door: see the module's comment.
            writable: false,
            needs: &[AI],
            values: None,
            catalogue: None,
            validate: None,
            get: |st| Value::Bool(st.s(AI).boolean($key)),
            set: Some($set),
            ui: Some(|_| json!({"i18n": $i18n, "control": "toggle"})),
            watch: &[(AI, $key)],
            file: false,
        }
    };
}

const USE: &str = "allow-computer-use";
const CONTROL: &str = "allow-computer-control";

pub(super) fn keys() -> Vec<Key> {
    vec![
        gate!(
            "ai.allowConfigWrite",
            "allow-config-write",
            "settings.ai.allow-config-write",
            "Whether agents may change settings via setConfig. Toggle it in Settings → AI.",
            |st, v| put_bool(st, AI, "allow-config-write", v)
        ),
        gate!(
            "ai.allowScreenshot",
            "allow-screenshot",
            "settings.ai.allow-screenshot",
            "Whether agents may capture the screen via the screenshot IPC. Toggle it in Settings → AI.",
            |st, v| put_bool(st, AI, "allow-screenshot", v)
        ),
        gate!(
            "ai.allowWindowClose",
            "allow-window-close",
            "settings.ai.allow-window-close",
            "Whether agents may close windows via the closeWindow IPC. Toggle it in Settings → AI.",
            |st, v| put_bool(st, AI, "allow-window-close", v)
        ),
        gate!(
            "ai.allowComputerUse",
            "allow-computer-use",
            "settings.ai.allow-computer-use",
            "Whether agents may PERCEIVE other apps via the accessibility tree (nidara-a11y, query_app). Turning it off turns off allowComputerControl too. Toggle it in Settings → AI.",
            |st, v| computer(st, sight(on(v), st.s(AI).boolean(CONTROL)))
        ),
        gate!(
            "ai.allowComputerControl",
            "allow-computer-control",
            "settings.ai.allow-computer-control",
            "Whether agents may ACT in other apps — accessibility actions, synthetic keyboard and pointer (nidara-act/type/click). Implies allowComputerUse. Toggle it in Settings → AI, or revoke it instantly with the kill switch (disableComputerControl).",
            |st, v| computer(st, control(on(v), st.s(AI).boolean(USE)))
        ),
        gate!(
            "ai.allowMcp",
            "allow-mcp",
            "settings.ai.allow-mcp",
            "Whether nidara-mcp serves tools to MCP clients. Toggle it in Settings → AI.",
            |st, v| put_bool(st, AI, "allow-mcp", v)
        ),
    ]
}

fn on(v: &Value) -> bool {
    *v == Value::Bool(true)
}

/// Seeing other apps and acting in them: acting needs sight, so granting control grants
/// sight and taking sight away takes control with it. Both are (sight, control).
fn sight(on: bool, control_now: bool) -> (bool, bool) {
    (on, on && control_now)
}

fn control(on: bool, sight_now: bool) -> (bool, bool) {
    (on || sight_now, on)
}

/// A public kill switch must never write the sight or accessibility keys.
pub(in crate::config) fn revoke_control(st: &Store) -> Result<(), Refusal> {
    if !st.has(AI, CONTROL) {
        return Err(Refusal::Failed("control policy unavailable".into()));
    }
    put_bool(st, AI, CONTROL, &Value::Bool(false)).map_err(Refusal::Failed)?;
    if st.s(AI).boolean(CONTROL) {
        return Err(Refusal::Failed("control revocation failed".into()));
    }
    Ok(())
}

/// Both in ONE write: never control without the perception it requires, not even
/// between two writes.
fn computer(st: &Store, (see, act): (bool, bool)) -> Result<(), String> {
    // A Settings of its own: delay mode never ends, and the store's is shared.
    let s = gio::Settings::new(AI);
    s.delay();
    let written = s
        .set_boolean(USE, see)
        .and_then(|()| s.set_boolean(CONTROL, act));
    match written {
        Ok(()) => s.apply(),
        Err(e) => {
            s.revert();
            return Err(e.to_string());
        }
    }
    // Apps fill their accessibility tree only while it is on; it is never turned back off,
    // since other assistive technology may want it (AgentConfig.ts did the same).
    if see && st.has(INTERFACE, "toolkit-accessibility") {
        let _ = st.s(INTERFACE).set_boolean("toolkit-accessibility", true);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn control_never_outlives_sight() {
        // Turning sight off takes control with it; on, it keeps what control was.
        assert_eq!(sight(false, true), (false, false));
        assert_eq!(sight(true, true), (true, true));
        assert_eq!(sight(true, false), (true, false));
        // Granting control grants sight; revoking it leaves sight as it was.
        assert_eq!(control(true, false), (true, true));
        assert_eq!(control(false, true), (true, false));
        assert_eq!(control(false, false), (false, false));
    }

    #[test]
    fn every_gate_is_settings_only() {
        for key in keys() {
            assert!(settings_only(&key), "{}", key.name);
            assert!(!writable(&key), "{}", key.name);
        }
    }
}
