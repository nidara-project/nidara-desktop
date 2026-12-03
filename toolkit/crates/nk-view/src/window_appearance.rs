// SPDX-License-Identifier: LGPL-3.0-or-later
//! Keep the applied window appearance while a portal refresh is incomplete or invalid.

use crate::WindowLook;
use nk_platform::{
    exports::Exports,
    portal::{Appearance, Portal},
};
use std::{
    sync::mpsc::{self, Receiver, TryRecvError},
    time::{Duration, Instant},
};
use zbus::blocking::Connection;

const READ_TIMEOUT: Duration = Duration::from_secs(2);
const RETRY_DELAY: Duration = Duration::from_secs(1);

pub struct WindowAppearance {
    portal: Portal,
    pending: Option<Receiver<Result<Appearance, String>>>,
    retry_at: Option<Instant>,
}

impl WindowAppearance {
    /// The first frame needs a complete, valid appearance.
    pub fn start(bus: &Connection, exports: &Exports) -> Result<(Self, WindowLook, bool), String> {
        let portal = Portal::watch(bus)?;
        let appearance = portal.read()?;
        let look = WindowLook::load(exports, &appearance)?;
        Ok((
            Self {
                portal,
                pending: None,
                retry_at: None,
            },
            look,
            appearance.reduced_motion,
        ))
    }

    /// Return a complete replacement. Keep signals arriving during a read pending for the
    /// next read, and retry a failed refresh even if the portal sends no further signal.
    pub fn poll(&mut self, exports: &Exports) -> Option<(WindowLook, bool)> {
        if let Some(pending) = &self.pending {
            let result = match pending.try_recv() {
                Ok(result) => result,
                Err(TryRecvError::Empty) => return None,
                Err(TryRecvError::Disconnected) => Err("appearance reader stopped".into()),
            };
            self.pending = None;
            match result.and_then(|a| Ok((WindowLook::load(exports, &a)?, a.reduced_motion))) {
                Ok(update) => {
                    self.retry_at = None;
                    return Some(update);
                }
                Err(error) => self.retry(&error),
            }
        } else if self.retry_at.is_none_or(|at| Instant::now() >= at)
            && (self.portal.changed() || self.retry_at.is_some())
        {
            let read = self.portal.read_async();
            let (send, receive) = mpsc::channel();
            match std::thread::Builder::new()
                .name("appearance-read".into())
                .spawn(move || {
                    let result = async_io::block_on(futures_lite::future::race(read, async {
                        async_io::Timer::after(READ_TIMEOUT).await;
                        Err("portal ReadAll timed out".into())
                    }));
                    let _ = send.send(result);
                }) {
                Ok(_) => self.pending = Some(receive),
                Err(error) => self.retry(&format!("starting appearance reader: {error}")),
            }
        }
        None
    }

    fn retry(&mut self, error: &str) {
        if self.retry_at.is_none() {
            eprintln!("nk-view: appearance refresh failed: {error}. Keeping the last look.");
        }
        self.retry_at = Some(Instant::now() + RETRY_DELAY);
    }
}
