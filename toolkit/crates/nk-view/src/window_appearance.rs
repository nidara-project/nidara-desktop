// SPDX-License-Identifier: LGPL-3.0-or-later
//! Keep the applied window appearance while a portal refresh is incomplete or invalid.

use crate::WindowStyle;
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
    refresh: AppearanceRefresh,
    force_dark: bool,
}

impl WindowAppearance {
    /// The first frame needs a complete, valid appearance.
    pub fn start(bus: &Connection, exports: &Exports) -> Result<(Self, WindowStyle, bool), String> {
        Self::start_with_scheme(bus, exports, false)
    }

    /// Keep a system surface dark while following the portal's other appearance settings.
    pub fn start_dark(
        bus: &Connection,
        exports: &Exports,
    ) -> Result<(Self, WindowStyle, bool), String> {
        Self::start_with_scheme(bus, exports, true)
    }

    fn start_with_scheme(
        bus: &Connection,
        exports: &Exports,
        force_dark: bool,
    ) -> Result<(Self, WindowStyle, bool), String> {
        let (refresh, appearance) = AppearanceRefresh::start(bus)?;
        let (look, reduced_motion) = load_look(exports, appearance, force_dark)?;
        Ok((
            Self {
                refresh,
                force_dark,
            },
            look,
            reduced_motion,
        ))
    }

    /// Return a complete replacement. Keep signals arriving during a read pending for the
    /// next read, and retry a failed refresh even if the portal sends no further signal.
    pub fn poll(&mut self, exports: &Exports) -> Option<(WindowStyle, bool)> {
        let force_dark = self.force_dark;
        self.refresh
            .poll(|appearance| load_look(exports, appearance, force_dark))
    }
}

/// Read appearance changes without blocking the window that uses them.
pub struct AppearanceRefresh {
    portal: Portal,
    pending: Option<Receiver<Result<Appearance, String>>>,
    retry_at: Option<Instant>,
}

impl AppearanceRefresh {
    /// Subscribe before reading the initial appearance.
    pub fn start(bus: &Connection) -> Result<(Self, Appearance), String> {
        let portal = Portal::watch(bus)?;
        let appearance = portal.read()?;
        Ok((
            Self {
                portal,
                pending: None,
                retry_at: None,
            },
            appearance,
        ))
    }

    /// Start a pending read or validate its result. A failed read or validation
    /// keeps the caller's current appearance and retries without another signal.
    pub fn poll<T>(&mut self, validate: impl FnOnce(Appearance) -> Result<T, String>) -> Option<T> {
        if let Some(pending) = &self.pending {
            let result = match pending.try_recv() {
                Ok(result) => result,
                Err(TryRecvError::Empty) => return None,
                Err(TryRecvError::Disconnected) => Err("appearance reader stopped".into()),
            };
            self.pending = None;
            match result.and_then(validate) {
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
) -> Result<(WindowStyle, bool), String> {
    appearance.dark |= force_dark;
    Ok((
        WindowStyle::load(exports, &appearance)?,
        appearance.reduced_motion,
    ))
}
