// SPDX-License-Identifier: GPL-3.0-or-later
//! Private task description and bounded wire formats. The worker only ever
//! receives slot numbers and U+000A-framed replies. No host paths, credentials,
//! usable object references, prompt responses or general RPC escape this process.
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use std::{collections::HashSet, io, path::PathBuf};
use tokio::io::{AsyncBufRead, AsyncBufReadExt, AsyncReadExt, AsyncWrite, AsyncWriteExt};

pub const HOST_LIMIT: u64 = 128 * 1024;
pub const CALL_LIMIT: u64 = 64;
pub const MAX_CALLS: usize = 64;

pub fn invalid() -> io::Error {
    io::Error::other("invalid task exchange")
}

pub async fn receive<T: DeserializeOwned>(
    input: &mut (impl AsyncBufRead + Unpin),
    limit: u64,
) -> io::Result<T> {
    let mut line = Vec::new();
    input.take(limit).read_until(b'\n', &mut line).await?;
    if line.last() != Some(&b'\n') {
        return Err(invalid());
    }
    serde_json::from_slice(&line).map_err(|_| invalid())
}

pub async fn send(output: &mut (impl AsyncWrite + Unpin), item: &impl Serialize) -> io::Result<()> {
    let mut line = serde_json::to_vec(item).map_err(|_| invalid())?;
    if line.len() >= HOST_LIMIT as usize {
        return Err(invalid());
    }
    line.push(b'\n');
    output.write_all(&line).await
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Task {
    pub agent: u64,
    pub task: u64,
    pub program: PathBuf,
    pub lifetime_ms: u64,
    pub offers: Vec<Offer>,
}

#[derive(Serialize, Deserialize, PartialEq, Eq, Clone, Copy)]
#[serde(deny_unknown_fields)]
pub struct Target {
    pub instance: u64,
    pub object: u64,
    pub revision: u64,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Offer {
    pub slot: u32,
    pub app: String,
    pub action: String,
    pub target: Target,
    pub label: String,
    pub effect: Effect,
    pub risk: Risk,
    pub undoable: bool,
}

#[derive(Serialize, Deserialize, PartialEq, Eq, Clone, Copy)]
#[serde(rename_all = "snake_case")]
pub enum Risk {
    Low,
    Sensitive,
    Destructive,
}

#[derive(Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Effect {
    Read,
    Replace { value: String },
    Deliver { destination: String },
}

fn name(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 96
        && s.bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'.' | b'-' | b'_'))
}

impl Task {
    pub fn valid(&self) -> bool {
        let mut slots = HashSet::new();
        self.agent != 0
            && self.task != 0
            && self.program.is_absolute()
            && (1..=300_000).contains(&self.lifetime_ms)
            && (1..=MAX_CALLS).contains(&self.offers.len())
            && self.offers.iter().all(|o| {
                o.slot != 0
                    && slots.insert(o.slot)
                    && name(&o.app)
                    && name(&o.action)
                    && o.target.instance != 0
                    && o.target.object != 0
                    && !o.label.trim().is_empty()
                    && o.label.len() <= 512
                    && !o.label.chars().any(char::is_control)
                    && match &o.effect {
                        Effect::Read => true,
                        Effect::Replace { value } => value.len() <= 16 * 1024,
                        // A host-declared sink name, not a URL a worker provides.
                        Effect::Deliver { destination } => name(destination),
                    }
            })
    }

    pub fn needs_control(&self) -> bool {
        self.offers
            .iter()
            .any(|o| !matches!(o.effect, Effect::Read))
    }
}

impl Offer {
    // Every preference is local to this principal and task. Even an "always"
    // cannot cross app, action, risk, instance or the destination of a disclosure.
    pub fn same_scope(&self, other: &Self) -> bool {
        self.app == other.app
            && self.action == other.action
            && self.target.instance == other.target.instance
            && self.risk == other.risk
            && self.undoable == other.undoable
            && match (&self.effect, &other.effect) {
                (Effect::Read, Effect::Read) | (Effect::Replace { .. }, Effect::Replace { .. }) => {
                    true
                }
                (Effect::Deliver { destination: a }, Effect::Deliver { destination: b }) => a == b,
                _ => false,
            }
    }
}

// Worker → broker. Not even a destination, serial or decision is accepted here.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Call {
    pub call: u32,
}

#[derive(Serialize)]
pub struct Slots {
    pub slots: Vec<u32>,
}

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    Done,
    Failed,
    Unknown,
}

#[derive(Serialize)]
pub struct Reply {
    pub outcome: Outcome,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
}

impl Reply {
    pub const FAILED: Self = Self {
        outcome: Outcome::Failed,
        text: None,
    };
}

// These two directions use only the host's inherited socket. The host must
// atomically recheck target + preconditions when applying an effect.
#[derive(Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Request<'a> {
    Prompt { serial: u64, offer: &'a Offer },
    Apply { serial: u64, offer: &'a Offer },
}

#[derive(Deserialize, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Decision {
    Once,
    Always,
    Never,
}

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum Response {
    Choice {
        serial: u64,
        observed: Target,
        decision: Decision,
    },
    Applied {
        serial: u64,
        outcome: Outcome,
        text: Option<String>,
    },
    Revoke,
}

#[cfg(test)]
mod tests;
