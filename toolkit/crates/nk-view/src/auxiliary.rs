// SPDX-License-Identifier: LGPL-3.0-or-later
//! One modeless companion per handle. The owner never waits on the child's UI.
use crate::{ActivationRequest, WindowModel, WindowOptions};
use nk_wayland::{AuxiliaryParent, Result, Surface, WakeSource, Waker, wake_channel};
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread::{self, JoinHandle};

enum Command {
    End,
    Close,
    Activate(String),
}

struct Running {
    app_id: &'static str,
    thread: JoinHandle<Result<()>>,
    commands: Sender<Command>,
    wake: Waker,
}

impl Drop for AuxiliaryWindow {
    fn drop(&mut self) {
        // An outstanding activation callback can still hold a sender.
        if let Some(running) = &self.running {
            let _ = running.send(Command::End);
        }
    }
}

impl Running {
    fn send(&self, command: Command) -> Result<()> {
        self.commands
            .send(command)
            .map_err(|_| "auxiliary window closed".to_string())?;
        self.wake.wake()
    }
}

pub(crate) struct Child {
    pub parent: AuxiliaryParent,
    pub wake: WakeSource,
    pub inbox: Inbox,
}

pub(crate) struct Inbox(Receiver<Command>);

impl Inbox {
    pub fn dispatch(&self, window: &mut Surface) -> bool {
        loop {
            match self.0.try_recv() {
                Ok(Command::Close) => return true,
                Ok(Command::Activate(token)) => {
                    if let Err(error) = window.activate(token) {
                        crate::diagnostics::warning(error);
                    }
                }
                Ok(Command::End) | Err(mpsc::TryRecvError::Disconnected) => {
                    window.close();
                    return false;
                }
                Err(mpsc::TryRecvError::Empty) => return false,
            }
        }
    }
}

/// Keep one handle per inspector or palette in the parent model.
/// Dropping the handle ends its auxiliary. Use `request_close` for a cancellable close.
#[derive(Default)]
pub struct AuxiliaryWindow {
    running: Option<Running>,
}

impl AuxiliaryWindow {
    pub fn is_open(&self) -> bool {
        self.running
            .as_ref()
            .is_some_and(|r| !r.thread.is_finished())
    }

    /// Collect completion or startup failure without blocking. Call from the owner's poll.
    pub fn poll(&mut self) -> Option<Result<()>> {
        if self.is_open() {
            return None;
        }
        Some(
            self.running
                .take()?
                .thread
                .join()
                .unwrap_or_else(|_| Err("auxiliary window panicked".into())),
        )
    }

    /// Open from a single-page model's user action. A repeated action asks the
    /// compositor to focus the existing window with a fresh activation token.
    pub fn present<M: WindowModel + 'static>(
        &mut self,
        action: &mut ActivationRequest<'_>,
        title: impl Into<String>,
        size: (u32, u32),
        init: impl FnOnce() -> M + Send + 'static,
    ) -> Result<()> {
        let Some(parent) = action.window.as_deref_mut() else {
            return Ok(());
        };
        if !self.open(parent, title, size, init)? {
            let running = self.running.as_ref().unwrap();
            let tx = running.commands.clone();
            let wake = running.wake.clone();
            action.request(running.app_id, move |token| {
                if let Some(token) = token {
                    let _ = tx.send(Command::Activate(token));
                    let _ = wake.wake();
                }
            });
        }
        Ok(())
    }

    /// For hosts which drive their own Surface. Returns false if already open.
    /// The factory runs on the child's thread and can construct a non-Send model.
    pub fn open<M: WindowModel + 'static>(
        &mut self,
        parent: &mut Surface,
        title: impl Into<String>,
        size: (u32, u32),
        init: impl FnOnce() -> M + Send + 'static,
    ) -> Result<bool> {
        if let Some(result) = self.poll() {
            result?;
        }
        if self.running.is_some() {
            return Ok(false);
        }
        if size.0 == 0 || size.1 == 0 {
            return Err("auxiliary window needs a nonempty size".into());
        }
        let title = title.into();
        let parent = parent.auxiliary_parent()?;
        let app_id = parent.app_id();
        let (wake, source) = wake_channel()?;
        let (commands, rx) = mpsc::channel();
        let child = Child {
            parent,
            wake: source,
            inbox: Inbox(rx),
        };
        let thread = thread::Builder::new()
            .name("nk-auxiliary".into())
            .spawn(move || {
                let options = WindowOptions::new(app_id, &title, size);
                crate::window_loop::run_page(options, |_| Ok(init()), Some(child))
            })
            .map_err(|e| e.to_string())?;
        self.running = Some(Running {
            thread,
            commands,
            wake,
            app_id,
        });
        Ok(true)
    }

    /// Forward a compositor-issued activation token from a custom host.
    pub fn activate(&self, token: String) -> Result<()> {
        self.running
            .as_ref()
            .ok_or("auxiliary window closed")?
            .send(Command::Activate(token))
    }

    pub fn request_close(&self) -> Result<()> {
        if let Some(running) = &self.running {
            running.send(Command::Close)?;
        }
        Ok(())
    }
}
