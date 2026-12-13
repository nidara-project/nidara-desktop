// SPDX-License-Identifier: GPL-3.0-or-later
//! A short-lived operation belongs to one *uninterrupted* active, unlocked session.
//! Two reads of Lock can miss a lock followed by an unlock. Subscribe first. At the
//! point of use, catch up with a second snapshot on the same compositor run.
use super::{DEADLINE, Error, connect, read, reply, send};
use crate::{Event, Request, Response, Stamped};
use tokio::{io::BufReader, net::UnixStream, sync::watch, task::JoinHandle, time::timeout};

pub struct ActiveSession {
    epoch: u64,
    seen: watch::Receiver<u64>,
    task: JoinHandle<()>,
}

async fn snapshot(stream: UnixStream) -> Result<(BufReader<UnixStream>, u64, u64), Error> {
    let mut reader = BufReader::new(stream);
    send(
        reader.get_mut(),
        &[&Request::EventStream { snapshot: true }],
    )
    .await?;
    if reply(&mut reader).await? != Response::Handled {
        return Err(Error::Unexpected("event stream"));
    }
    let initial: Stamped = read(&mut reader).await?;
    if initial.epoch == 0
        || !matches!(
            initial.event,
            Event::Snapshot {
                locked: false,
                sleeping: false,
                session_active: true,
                ..
            }
        )
    {
        return Err(Error::Refused("no active unlocked session".into()));
    }
    Ok((reader, initial.epoch, initial.serial))
}

impl ActiveSession {
    pub async fn start() -> Result<Self, Error> {
        timeout(DEADLINE, async { Self::subscribe(connect().await?).await })
            .await
            .map_err(|_| Error::Io("session subscription deadline".into()))?
    }

    async fn subscribe(stream: UnixStream) -> Result<Self, Error> {
        let (mut reader, epoch, mut serial) = snapshot(stream).await?;
        let (tx, seen) = watch::channel(serial);
        // Ending this task closes the channel irrevocably, including on malformed data,
        // disconnection, a lost serial or a boundary that we cannot interpret.
        let task = tokio::spawn(async move {
            while let Ok(next) = read::<Stamped>(&mut reader).await {
                if next.epoch != epoch
                    || serial.checked_add(1) != Some(next.serial)
                    || matches!(
                        next.event,
                        Event::LockChanged { .. }
                            | Event::SleepChanged { .. }
                            | Event::SessionActiveChanged { .. }
                            | Event::Snapshot { .. }
                            | Event::Unknown
                    )
                {
                    return;
                }
                serial = next.serial;
                tx.send_replace(serial);
            }
        });
        Ok(Self { epoch, seen, task })
    }

    /// Check once more on the thread performing the effect.
    pub fn valid(&self) -> bool {
        self.seen.has_changed().is_ok()
    }

    /// Resolves on the first boundary, even if the session has already resumed.
    pub async fn revoked(&self) {
        let mut seen = self.seen.clone();
        while seen.changed().await.is_ok() {}
    }

    /// Do not commit a delayed answer while a revocation may still be in the socket.
    pub async fn current(&self) -> bool {
        timeout(DEADLINE, async {
            let Ok(stream) = connect().await else {
                return false;
            };
            self.catch_up(stream).await
        })
        .await
        .unwrap_or(false)
    }

    async fn catch_up(&self, stream: UnixStream) -> bool {
        let Ok((_, epoch, serial)) = snapshot(stream).await else {
            return false;
        };
        let mut seen = self.seen.clone();
        epoch == self.epoch && seen.wait_for(|&n| n >= serial).await.is_ok() && self.valid()
    }
}

impl Drop for ActiveSession {
    fn drop(&mut self) {
        self.task.abort();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Reply, StampedRef, client::line};
    use tokio::io::AsyncWriteExt;

    fn start_event() -> Event {
        Event::Snapshot {
            windows: vec![],
            workspaces: vec![],
            focus: None,
            locked: false,
            idle: false,
            idle_since_us: 0,
            session_active: true,
            sleeping: false,
        }
    }

    async fn emit(writer: &mut UnixStream, epoch: u64, serial: u64, event: Event) {
        writer
            .write_all(
                &line(&StampedRef {
                    epoch,
                    serial,
                    time_us: 1,
                    event: &event,
                })
                .unwrap(),
            )
            .await
            .unwrap();
    }

    async fn pair(epoch: u64, serial: u64, event: Event) -> (UnixStream, UnixStream) {
        let (reader, mut writer) = UnixStream::pair().unwrap();
        writer
            .write_all(&line(&Reply::Ok(Response::Handled)).unwrap())
            .await
            .unwrap();
        emit(&mut writer, epoch, serial, event).await;
        (reader, writer)
    }

    #[tokio::test]
    async fn require_a_confirmed_active_session() {
        for n in 0..4 {
            let mut initial = start_event();
            if let Event::Snapshot {
                locked,
                sleeping,
                session_active,
                ..
            } = &mut initial
            {
                *locked = n == 0;
                *sleeping = n == 1;
                *session_active = n != 2;
            }
            let (stream, _peer) = pair(if n == 3 { 0 } else { 42 }, 0, initial).await;
            assert!(ActiveSession::subscribe(stream).await.is_err());
        }
    }

    #[tokio::test]
    async fn a_boundary_or_lost_continuity_ends_the_operation() {
        for (epoch, serial, event) in [
            (42, 1, Event::LockChanged { locked: true }),
            (42, 1, Event::SleepChanged { sleeping: true }),
            (42, 1, Event::SessionActiveChanged { active: false }),
            (42, 1, Event::Unknown),
            (42, 2, Event::ConfigReloaded),
            (43, 1, Event::ConfigReloaded),
        ] {
            let (stream, mut peer) = pair(42, 0, start_event()).await;
            let session = ActiveSession::subscribe(stream).await.unwrap();
            assert!(session.valid());
            emit(&mut peer, epoch, serial, event).await;
            timeout(DEADLINE, session.revoked()).await.unwrap();
            assert!(!session.valid());
        }
    }

    #[tokio::test]
    async fn a_second_snapshot_cannot_hide_a_lock_unlock_cycle() {
        let (stream, mut peer) = pair(42, 5, start_event()).await;
        let session = ActiveSession::subscribe(stream).await.unwrap();
        emit(&mut peer, 42, 6, Event::ConfigReloaded).await;
        let (second, _peer) = pair(42, 6, start_event()).await;
        assert!(timeout(DEADLINE, session.catch_up(second)).await.unwrap());
        let (new_run, _other_peer) = pair(43, 6, start_event()).await;
        assert!(!session.catch_up(new_run).await);
        let (third, _again) = pair(42, 8, start_event()).await;
        emit(&mut peer, 42, 7, Event::LockChanged { locked: true }).await;
        emit(&mut peer, 42, 8, Event::LockChanged { locked: false }).await;
        assert!(!timeout(DEADLINE, session.catch_up(third)).await.unwrap());
        assert!(!session.valid());
    }

    #[tokio::test]
    async fn disconnect_revokes_even_without_another_event() {
        let (stream, peer) = pair(1, 0, start_event()).await;
        let session = ActiveSession::subscribe(stream).await.unwrap();
        drop(peer);
        timeout(DEADLINE, session.revoked()).await.unwrap();
        assert!(!session.valid());
    }
}
