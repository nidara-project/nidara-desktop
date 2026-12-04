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
    force_dark: bool,
    pending: Option<Receiver<Result<Appearance, String>>>,
    retry_at: Option<Instant>,
}

impl WindowAppearance {
    /// The first frame needs a complete, valid appearance.
    pub fn start(bus: &Connection, exports: &Exports) -> Result<(Self, WindowLook, bool), String> {
        Self::start_with_scheme(bus, exports, false)
    }

    /// Keep a system surface dark while following the portal's other appearance settings.
    pub fn start_dark(
        bus: &Connection,
        exports: &Exports,
    ) -> Result<(Self, WindowLook, bool), String> {
        Self::start_with_scheme(bus, exports, true)
    }

    fn start_with_scheme(
        bus: &Connection,
        exports: &Exports,
        force_dark: bool,
    ) -> Result<(Self, WindowLook, bool), String> {
        let portal = Portal::watch(bus)?;
        let (look, reduced_motion) = load_look(exports, portal.read()?, force_dark)?;
        Ok((
            Self {
                portal,
                force_dark,
                pending: None,
                retry_at: None,
            },
            look,
            reduced_motion,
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
            match result.and_then(|appearance| load_look(exports, appearance, self.force_dark)) {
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

fn load_look(
    exports: &Exports,
    mut appearance: Appearance,
    force_dark: bool,
) -> Result<(WindowLook, bool), String> {
    appearance.dark |= force_dark;
    Ok((
        WindowLook::load(exports, &appearance)?,
        appearance.reduced_motion,
    ))
}
