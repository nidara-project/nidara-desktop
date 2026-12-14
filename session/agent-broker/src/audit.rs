// SPDX-License-Identifier: GPL-3.0-or-later
//! Never let a stalled journal block the thread that revokes a task. Space
//! for every possible call and the closing record is reserved up front.
use crate::protocol::{MAX_CALLS, Outcome, Task, invalid};
use std::{
    fs::File,
    io::{self, Write},
    os::fd::AsFd,
    sync::mpsc::{SyncSender, sync_channel},
};
use tokio::sync::oneshot;

pub struct Journal {
    agent: u64,
    task: u64,
    lines: SyncSender<String>,
}

impl Journal {
    pub fn start(task: &Task) -> io::Result<(Self, oneshot::Receiver<io::Result<()>>)> {
        let (lines, input) = sync_channel::<String>(MAX_CALLS + 1);
        let (done, flushed) = oneshot::channel();
        let mut output = File::from(io::stderr().as_fd().try_clone_to_owned()?);
        std::thread::Builder::new()
            .name("task-audit".into())
            .spawn(move || {
                let result = input
                    .into_iter()
                    .try_for_each(|line| output.write_all(line.as_bytes()));
                let _ = done.send(result);
            })?;
        Ok((
            Self {
                agent: task.agent,
                task: task.task,
                lines,
            },
            flushed,
        ))
    }

    // Only validated internal names and a fixed vocabulary. No arbitrary
    // worker bytes, object names, values, destinations or service errors.
    pub fn record(
        &self,
        app: &str,
        action: &str,
        decision: &str,
        outcome: Outcome,
    ) -> io::Result<()> {
        let result = match outcome {
            Outcome::Done => "done",
            Outcome::Failed => "failed",
            Outcome::Unknown => "unknown",
        };
        let line = format!(
            "agent={} task={} app={app} action={action} decision={decision} result={result}\n",
            self.agent, self.task
        );
        self.lines.try_send(line).map_err(|_| invalid())
    }
}
