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
    action: String,
    app: String,
    decision: &'static str,
    result: Outcome,
}

impl Drop for Audit<'_> {
    fn drop(&mut self) {
        // A failed writer also signals the task's cancellation path.
        let _ = self
            .journal
            .record(&self.app, &self.action, self.decision, self.result);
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

    /// The offer for what the worker proposed. Only an action declared for this task
    /// reaches the host, and only that same action comes back.
    async fn offered(
        &mut self,
        serial: u64,
        proposal: &Proposal,
        audit: &mut Audit<'_>,
    ) -> io::Result<Option<Offer>> {
        let task = self.task;
        let Some(declared) = task
            .proposals
            .iter()
            .find(|p| p.action == proposal.propose && proposal.valid())
        else {
            return Ok(None);
        };
        audit.app.clone_from(&declared.app);
        audit.action.clone_from(&declared.action);
        send(
            &mut self.host,
            &Request::Propose {
                serial,
                action: &proposal.propose,
                values: &proposal.values,
            },
        )
        .await?;
        match self.replies.recv().await {
            Some(Response::Offered { serial: id, offer }) if id == serial => match offer {
                Some(o) if !(o.valid() && declared.covers(&o)) => Err(invalid()),
                offer => Ok(offer),
            },
            _ => Err(invalid()),
        }
    }

    async fn apply(
        &mut self,
        serial: u64,
        offer: &Offer,
        preferences: &mut Vec<(Offer, Decision)>,
        audit: &mut Audit<'_>,
    ) -> io::Result<Reply> {
        audit.app.clone_from(&offer.app);
        audit.action.clone_from(&offer.action);
        let remembered = preferences
            .iter()
            .find_map(|(prev, decision)| prev.same_scope(offer).then_some(*decision));
        // Low risk is shown, not asked. The audit does not call it a person's choice.
        let unasked = offer.risk == Risk::Low;
        let decision = if unasked {
            Decision::Once
        } else if let Some(decision) = remembered {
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
                    // Asked every time: a host offering "always" here is broken.
                    if decision == Decision::Always && offer.risk == Risk::Destructive {
                        return Err(invalid());
                    }
                    if decision == Decision::Never {
                        preferences.push((offer.clone(), decision));
                    }
                    decision
                }
                _ => return Err(invalid()),
            }
        };
        audit.decision = match decision {
            _ if unasked => "low-risk",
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
            preferences.push((offer.clone(), decision));
        }
        Ok(Reply { outcome, text })
    }

    pub async fn serve(mut self, mut input: ChildStdin, output: ChildStdout) -> io::Result<()> {
        let task = self.task;
        let slots = task.offers.iter().map(|o| o.slot).collect();
        let proposals = task.proposals.iter().map(|p| p.action.as_str()).collect();
        send(&mut input, &Slots { slots, proposals }).await?;
        let mut reader = BufReader::new(output);
        let mut used = HashSet::new();
        let mut preferences = Vec::new();
        for serial in 1..=MAX_CALLS as u64 {
            if reader.fill_buf().await?.is_empty() {
                return Ok(());
            }
            let mut audit = Audit {
                journal: self.journal,
                app: "-".into(),
                action: "unlisted".into(),
                decision: "denied",
                result: Outcome::Failed,
            };
            let made;
            let offer = match receive(&mut reader, task.line_limit()).await? {
                Ask::Call(Call { call }) => task
                    .offers
                    .iter()
                    .find(|o| o.slot == call)
                    .filter(|_| used.insert(call)),
                Ask::Propose(proposal) => {
                    made = self.offered(serial, &proposal, &mut audit).await?;
                    made.as_ref()
                }
            };
            let reply = match offer {
                Some(o) => self.apply(serial, o, &mut preferences, &mut audit).await?,
                None => Reply::FAILED,
            };
            drop(audit);
            send(&mut input, &reply).await?;
        }
        // No more calls, including attempts to replay handles or flood logs.
        Ok(())
    }
}
