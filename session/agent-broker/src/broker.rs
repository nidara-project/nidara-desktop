// SPDX-License-Identifier: GPL-3.0-or-later
use crate::{audit::Journal, owner::Parent, policy::Policy, protocol::*};
use nidara_hyalo_ipc::tokio_client::ActiveSession;
use std::{collections::HashSet, io};
use tokio::{
    io::{AsyncBufReadExt, BufReader},
    net::unix::OwnedWriteHalf,
    process::{ChildStdin, ChildStdout},
    sync::mpsc,
    time::{Duration, timeout},
};

// A cancellation (including a dropped future) must leave an audit entry. The
// only strings interpolated are validated internal names and fixed vocabulary.
struct Audit<'a> {
    journal: &'a Journal,
    action: &'a str,
    app: &'a str,
    decision: &'static str,
    result: Outcome,
}

impl Drop for Audit<'_> {
    fn drop(&mut self) {
        // A failed writer also signals the task's cancellation path.
        let _ = self
            .journal
            .record(self.app, self.action, self.decision, self.result);
    }
}

pub struct Broker<'a> {
    pub task: &'a Task,
    pub journal: &'a Journal,
    pub parent: &'a Parent,
    pub session: &'a ActiveSession,
    pub policy: &'a Policy,
    pub host: OwnedWriteHalf,
    pub replies: mpsc::Receiver<Response>,
}

impl Broker<'_> {
    pub async fn current(&self) -> bool {
        matches!(
            timeout(Duration::from_secs(3), self.policy.current()).await,
            Ok(true)
        ) && self.session.current().await
            && self.parent.current()
            && self.session.valid()
    }

    async fn apply<'a>(
        &mut self,
        serial: u64,
        offer: &'a Offer,
        preferences: &mut Vec<(&'a Offer, Decision)>,
        audit: &mut Audit<'a>,
    ) -> io::Result<Reply> {
        audit.app = &offer.app;
        audit.action = &offer.action;
        let remembered = preferences
            .iter()
            .find_map(|(prev, decision)| prev.same_scope(offer).then_some(*decision));
        let decision = if let Some(decision) = remembered {
            decision
        } else {
            audit.decision = "pending";
            send(&mut self.host, &Request::Prompt { serial, offer }).await?;
            match self.replies.recv().await {
                Some(Response::Choice {
                    serial: id,
                    observed,
                    decision,
                }) if id == serial => {
                    if observed != offer.target {
                        audit.decision = "stale";
                        return Ok(Reply::FAILED);
                    }
                    if decision == Decision::Never {
                        preferences.push((offer, decision));
                    }
                    decision
                }
                _ => return Err(invalid()),
            }
        };
        audit.decision = match decision {
            Decision::Never => "never",
            Decision::Once => "once",
            Decision::Always => "always",
        };
        if decision == Decision::Never {
            return Ok(Reply::FAILED);
        }
        // Every call, even a remembered one, is a fresh use of this exact
        // immutable offer. The app must compare-and-apply, never retarget.
        if !self.current().await {
            return Err(invalid());
        }
        audit.result = Outcome::Unknown;
        send(&mut self.host, &Request::Apply { serial, offer }).await?;
        let Some(Response::Applied {
            serial: id,
            outcome,
            text,
        }) = self.replies.recv().await
        else {
            return Err(invalid());
        };
        if id != serial
            || text.is_some() != (outcome == Outcome::Done && matches!(offer.effect, Effect::Read))
        {
            return Err(invalid());
        }
        audit.result = outcome;
        // An answer to an old, now-revoked read is not data for this worker.
        if text.is_some() && !self.current().await {
            return Err(invalid());
        }
        // A precondition can expire between the prompt and the application's
        // compare-and-apply. Such a confirmation must not authorize later calls.
        if outcome == Outcome::Done && decision == Decision::Always && remembered.is_none() {
            preferences.push((offer, decision));
        }
        Ok(Reply { outcome, text })
    }

    pub async fn serve(mut self, mut input: ChildStdin, output: ChildStdout) -> io::Result<()> {
        let task = self.task;
        let slots = task.offers.iter().map(|o| o.slot).collect();
        send(&mut input, &Slots { slots }).await?;
        let mut reader = BufReader::new(output);
        let mut used = HashSet::new();
        let mut preferences = Vec::new();
        for serial in 1..=MAX_CALLS as u64 {
            if reader.fill_buf().await?.is_empty() {
                return Ok(());
            }
            let mut audit = Audit {
                journal: self.journal,
                app: "-",
                action: "unlisted",
                decision: "denied",
                result: Outcome::Failed,
            };
            let Call { call } = receive(&mut reader, CALL_LIMIT).await?;
            let reply = match task.offers.iter().find(|o| o.slot == call) {
                Some(o) if used.insert(call) => {
                    self.apply(serial, o, &mut preferences, &mut audit).await?
                }
                _ => Reply::FAILED,
            };
            drop(audit);
            send(&mut input, &reply).await?;
        }
        // No more calls, including attempts to replay handles or flood logs.
        Ok(())
    }
}
