// SPDX-License-Identifier: GPL-3.0-or-later
//! One task in a separate process. Only the parent can ask the human and
//! commit an effect; the broker has no general application or network adapter.
mod audit;
mod broker;
mod owner;
mod policy;
mod protocol;
mod sandbox;

use broker::Broker;
use nidara_hyalo_ipc::tokio_client::ActiveSession;
use owner::Parent;
use policy::Policy;
use protocol::{HOST_LIMIT, Response, Task, invalid, receive};
use std::{io, process::ExitCode};
use tokio::{
    io::BufReader,
    sync::mpsc,
    time::{Duration, sleep, timeout},
};

async fn run() -> io::Result<()> {
    let (parent, socket) = Parent::connect()?;
    let (read, host) = socket.into_split();
    let mut read = BufReader::new(read);
    let task: Task = timeout(Duration::from_secs(3), receive(&mut read, HOST_LIMIT)).await??;
    if !task.valid() || !parent.current() {
        return Err(invalid());
    }

    // Consume revocation even while blocked writing to the worker or waiting
    // for an answer. One outstanding request. Unexpected traffic fails closed.
    let (answers, replies) = mpsc::channel(1);
    let control = async move {
        while let Ok(response) = receive(&mut read, HOST_LIMIT).await {
            if matches!(response, Response::Revoke) || answers.try_send(response).is_err() {
                break;
            }
        }
    };
    let (journal, mut flushed) = audit::Journal::start(&task)?;
    let mut child = None;
    let work = async {
        let session = ActiveSession::start().await.map_err(|_| invalid())?;
        let (policy, withdrawn) = Policy::subscribe(task.needs_control())
            .await
            .map_err(|_| invalid())?;
        let broker = Broker {
            task: &task,
            journal: &journal,
            parent: &parent,
            session: &session,
            policy: &policy,
            host,
            replies,
        };
        let launch = async {
            if !broker.current().await {
                return Err(invalid());
            }
            let worker = child.insert(sandbox::spawn(&task.program)?);
            let input = worker.stdin.take().ok_or_else(invalid)?;
            let output = worker.stdout.take().ok_or_else(invalid)?;
            let status = tokio::select! {
                biased;
                status = worker.wait() => status?,
                result = broker.serve(input, output) => {
                    result?;
                    worker.wait().await?
                }
            };
            if status.success() {
                Ok(())
            } else {
                Err(invalid())
            }
        };
        tokio::select! {
            biased;
            () = session.revoked() => Err(invalid()),
            () = withdrawn => Err(invalid()),
            result = launch => result,
        }
    };
    let result = tokio::select! {
        biased;
        _ = &mut flushed => Err(invalid()),
        () = parent.lost() => Err(invalid()),
        () = control => Err(invalid()),
        () = sleep(Duration::from_millis(task.lifetime_ms)) => Err(invalid()),
        result = work => result,
    };
    // Drop both sides of the worker protocol before tearing down the entire
    // namespace. Reap the supervisor here, including on an interrupted call.
    if let Some(mut worker) = child
        && worker.try_wait()?.is_none()
    {
        worker.kill().await?;
    }
    let status = if result.is_ok() {
        protocol::Outcome::Done
    } else {
        protocol::Outcome::Failed
    };
    journal.record("-", "task", "closed", status)?;
    drop(journal);
    // The entire process tree is already gone. A sink that never drains
    // fails the run rather than leaving a broker behind.
    timeout(Duration::from_secs(1), flushed)
        .await?
        .map_err(|_| invalid())??;
    result
}

#[tokio::main(flavor = "current_thread")]
async fn main() -> ExitCode {
    if run().await.is_ok() {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}
