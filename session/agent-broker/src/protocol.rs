// SPDX-License-Identifier: GPL-3.0-or-later
//! Private task description and bounded wire formats. The worker only ever
//! receives slot numbers, the names it may propose and U+000A-framed replies. No host
//! paths, credentials,
//! usable object references, prompt responses or general RPC escape this process.
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use std::{collections::HashSet, io, path::PathBuf};
use tokio::io::{AsyncBufRead, AsyncBufReadExt, AsyncReadExt, AsyncWrite, AsyncWriteExt};

pub const HOST_LIMIT: u64 = 128 * 1024;
pub const CALL_LIMIT: u64 = 64;
/// A line from a worker that may propose: a name and its values.
pub const PROPOSAL_LIMIT: u64 = 16 * 1024;
const MAX_VALUES: usize = 8;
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
    #[serde(default)]
    pub offers: Vec<Offer>,
    /// What the worker may ask for by name, with values it chooses while it works.
    #[serde(default)]
    pub proposals: Vec<Declared>,
}

/// An action the host declared before the worker started. The offer made from a proposal
/// must be this action: nothing a worker says changes its application, risk or kind.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Declared {
    pub app: String,
    pub action: String,
    /// False when it only reads.
    pub changes: bool,
    pub risk: Risk,
    pub undoable: bool,
}

impl Declared {
    pub fn covers(&self, offer: &Offer) -> bool {
        self.app == offer.app
            && self.action == offer.action
            && self.changes != matches!(offer.effect, Effect::Read)
            && self.risk == offer.risk
            && self.undoable == offer.undoable
    }
}

#[derive(Serialize, Deserialize, PartialEq, Eq, Clone, Copy)]
#[serde(deny_unknown_fields)]
pub struct Target {
    pub instance: u64,
    pub object: u64,
    pub revision: u64,
}

#[derive(Serialize, Deserialize, Clone)]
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

#[derive(Serialize, Deserialize, PartialEq, Eq, Clone)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Effect {
    Read,
    /// The action itself, on this target. The label says all there is to it.
    Act,
    Replace {
        value: String,
    },
    Deliver {
        destination: String,
    },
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
        let mut names = HashSet::new();
        self.agent != 0
            && self.task != 0
            && self.program.is_absolute()
            && (1..=300_000).contains(&self.lifetime_ms)
            && self.offers.len() <= MAX_CALLS
            && !(self.offers.is_empty() && self.proposals.is_empty())
            && self
                .offers
                .iter()
                .all(|o| o.valid() && slots.insert(o.slot))
            && self
                .proposals
                .iter()
                .all(|p| name(&p.app) && name(&p.action) && names.insert(&p.action))
    }

    pub fn needs_control(&self) -> bool {
        self.offers
            .iter()
            .any(|o| !matches!(o.effect, Effect::Read))
            || self.proposals.iter().any(|p| p.changes)
    }

    pub fn line_limit(&self) -> u64 {
        if self.proposals.is_empty() {
            CALL_LIMIT
        } else {
            PROPOSAL_LIMIT
        }
    }
}

/// Would break the line of a question, or reorder what the person reads in it.
fn misleads(c: char) -> bool {
    c.is_control() || matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
}

impl Offer {
    pub fn valid(&self) -> bool {
        self.slot != 0
            && name(&self.app)
            && name(&self.action)
            && self.target.instance != 0
            && self.target.object != 0
            && !self.label.trim().is_empty()
            && self.label.len() <= 512
            && !self.label.chars().any(misleads)
            && match &self.effect {
                Effect::Read | Effect::Act => true,
                Effect::Replace { value } => value.len() <= 16 * 1024,
                // A host-declared sink name, not a URL a worker provides.
                Effect::Deliver { destination } => name(destination),
            }
            // Low risk runs without a question: it only reads, or is put back at once.
            && (self.risk != Risk::Low
                || match self.effect {
                    Effect::Read => true,
                    Effect::Act | Effect::Replace { .. } => self.undoable,
                    Effect::Deliver { .. } => false,
                })
    }

    // Remember the same offer sent to the prompt. Only the one-use slot
    // may differ. The label alone cannot identify the target or the effect.
    pub fn same_scope(&self, other: &Self) -> bool {
        self.app == other.app
            && self.action == other.action
            && self.label == other.label
            && self.target == other.target
            && self.effect == other.effect
            && self.risk == other.risk
            && self.undoable == other.undoable
    }
}

// Worker → broker. Not even a destination, serial or decision is accepted here.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Call {
    pub call: u32,
}

/// A wish, not an offer. The host turns the values into one exact offer or refuses.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Proposal {
    pub propose: String,
    pub values: Vec<String>,
}

#[derive(Deserialize)]
#[serde(untagged)]
pub enum Ask {
    Call(Call),
    Propose(Proposal),
}

impl Proposal {
    pub fn valid(&self) -> bool {
        self.values.len() <= MAX_VALUES && !self.values.iter().any(|v| v.contains('\0'))
    }
}

#[derive(Serialize)]
pub struct Slots<'a> {
    pub slots: Vec<u32>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub proposals: Vec<&'a str>,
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
    /// What the worker wants, in its own words: untrusted. Answered with `Offered`.
    Propose {
        serial: u64,
        action: &'a str,
        values: &'a [String],
    },
    Prompt {
        serial: u64,
        offer: &'a Offer,
    },
    Apply {
        serial: u64,
        offer: &'a Offer,
    },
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
    /// One exact offer for the values proposed, or none when they do not fit the desktop.
    Offered {
        serial: u64,
        offer: Option<Offer>,
    },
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
