// SPDX-License-Identifier: GPL-3.0-or-later
//! Hyalo's IPC, read and written with the types Hyalo itself writes (nidara-hyalo-ipc, #1071).
//! Hyalo alone persists its settings layer.
pub use nidara_hyalo_ipc::{IdleInfo, Request, Response, socket};
use serde_json::{Value, json};

/// One request, one reply, within the deadline.
pub fn request(asked: &Request) -> Result<Response, String> {
    nidara_hyalo_ipc::client::request(asked).map_err(|e| e.to_string())
}

/// A settings patch or a command: its only answer is that it was done.
pub fn handled(asked: &Request) -> Result<(), String> {
    nidara_hyalo_ipc::client::handled(asked).map_err(|e| e.to_string())
}

/// What is in force, merged from every layer: free-form, the configuration file's own shape.
pub fn config() -> Result<Value, String> {
    match request(&Request::Config)? {
        Response::Config { config } => Ok(config),
        _ => Err("unexpected compositor reply to config".into()),
    }
}

/// The idle steps in force. A step this Hyalo does not report is `None`, never 0, which
/// would read as "never".
pub fn idle() -> Result<IdleInfo, String> {
    match request(&Request::Idle)? {
        Response::Idle { config, .. } => Ok(config),
        _ => Err("unexpected compositor reply to idle".into()),
    }
}

/// One of the idle steps Settings shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IdleStep {
    ScreenOff,
    Lock,
    SuspendBattery,
    SuspendAc,
    DimBeforeOff,
}

impl IdleStep {
    pub fn of(self, idle: &IdleInfo) -> Option<u32> {
        match self {
            Self::ScreenOff => idle.screen_off,
            Self::Lock => idle.lock,
            Self::SuspendBattery => idle.suspend_battery,
            Self::SuspendAc => idle.suspend_ac,
            Self::DimBeforeOff => idle.dim_before_off,
        }
    }

    /// The step alone, as a settings patch carries it: the other steps left out are kept.
    fn only(self, seconds: u32) -> IdleInfo {
        let mut idle = IdleInfo::default();
        *match self {
            Self::ScreenOff => &mut idle.screen_off,
            Self::Lock => &mut idle.lock,
            Self::SuspendBattery => &mut idle.suspend_battery,
            Self::SuspendAc => &mut idle.suspend_ac,
            Self::DimBeforeOff => &mut idle.dim_before_off,
        } = Some(seconds);
        idle
    }
}

/// Writes one idle step to Hyalo's settings layer, then reads back what is in force: the
/// user's own file wins over that layer.
pub fn set_idle(step: IdleStep, seconds: u32) -> Result<(), String> {
    handled(&Request::Settings {
        patch: json!({ "idle": step.only(seconds) }),
    })?;
    if step.of(&idle()?) != Some(seconds) {
        return Err("idle setting is overridden by user configuration".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_step_patches_only_itself() {
        let patch = json!({ "idle": IdleStep::Lock.only(0) });
        assert_eq!(patch, json!({"idle": {"lock": 0}}));
        let idle = IdleInfo {
            lock: Some(0),
            ..Default::default()
        };
        assert_eq!(
            (IdleStep::Lock.of(&idle), IdleStep::ScreenOff.of(&idle)),
            (Some(0), None)
        );
    }
}
