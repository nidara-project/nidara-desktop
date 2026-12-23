// SPDX-License-Identifier: LGPL-3.0-or-later
//! One outstanding close decision per surface, including during a nested modal loop.
use super::{Application, Event, Result, Surface};
use std::sync::mpsc::{self, Receiver, Sender, TryRecvError};

/// Keep this while asking the user or saving. Accept once the surface can close.
/// Cancelling or dropping it keeps the surface open. An answer after teardown is inert.
/// A reply from another thread waits for the next event or idle poll. With
/// [`crate::run_woken`], call [`crate::Waker::wake`] after replying to wake the loop.
#[must_use = "dropping a close request cancels it"]
#[derive(Debug)]
pub struct CloseRequest(Sender<()>);

impl CloseRequest {
    /// One with no window behind it, for a test of the app that answers it: the other end
    /// receives when it is accepted, and is cut off when it is not.
    pub fn untied() -> (Self, Receiver<()>) {
        let (send, receive) = mpsc::channel();
        (Self(send), receive)
    }
    pub fn accept(self) {
        let _ = self.0.send(());
    }

    pub fn cancel(self) {
        drop(self);
    }
}

#[derive(Default)]
pub(super) enum CloseRequests {
    #[default]
    Ready,
    /// The owner's callback is still on the stack, running another dialog.
    AwaitingOwner,
    Deciding(Receiver<()>),
}

impl CloseRequests {
    /// Two compositor requests can arrive in the same dispatch. The first
    /// callback may run a whole modal loop before the batch resumes.
    pub(super) fn enqueue(&self, events: &mut Vec<Event>) {
        if matches!(self, Self::Ready) && !events.iter().any(|e| matches!(e, Event::CloseRequested))
        {
            events.push(Event::CloseRequested);
        }
    }

    /// A restricted adapter can keep the parent drawing while its owner is
    /// borrowed, but cannot decide whether to discard the owner's draft.
    pub(super) fn defer_to_owner(&mut self) -> bool {
        if !matches!(self, Self::Ready) {
            return false;
        }
        *self = Self::AwaitingOwner;
        true
    }

    fn begin(&mut self) -> Option<CloseRequest> {
        if !matches!(self, Self::Ready) {
            return None;
        }
        let (send, receive) = mpsc::channel();
        *self = Self::Deciding(receive);
        Some(CloseRequest(send))
    }

    fn accepted(&mut self) -> bool {
        let Self::Deciding(answer) = self else {
            return false;
        };
        let accepted = match answer.try_recv() {
            Err(TryRecvError::Empty) => return false,
            Err(TryRecvError::Disconnected) => false,
            Ok(()) => true,
        };
        *self = Self::Ready;
        accepted
    }
}

impl Surface {
    /// Ask the owner just as a compositor close would. Repeated requests while
    /// waiting for the same answer do nothing. Use `close` for a definitive stop.
    pub fn request_close(&mut self, app: &mut (impl Application + ?Sized)) -> Result<()> {
        self.poll_close();
        if !self.is_closed()
            && let Some(request) = self.close_requests.begin()
        {
            app.close_requested(request, self)?;
            self.poll_close();
        }
        Ok(())
    }

    pub(super) fn poll_close(&mut self) {
        if self.close_requests.accepted() {
            self.close();
        }
    }

    /// Only the actual owner calls this after its event or idle callback returns.
    pub(super) fn resume_close(&mut self, app: &mut impl Application) -> Result<()> {
        if matches!(self.close_requests, CloseRequests::AwaitingOwner) {
            self.close_requests = CloseRequests::Ready;
            self.request_close(app)?;
        }
        Ok(())
    }

    /// A final close always wins, on either side of a modal loop.
    pub(super) fn deliver(
        &mut self,
        event: Event,
        app: &mut (impl Application + ?Sized),
    ) -> Result<()> {
        if matches!(event, Event::CloseRequested) {
            return self.request_close(app);
        }
        let terminal = matches!(event, Event::Closed);
        app.event(event, self)?;
        if terminal {
            self.close();
        } else {
            self.poll_close();
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn repeats_cannot_outlive_a_modal_question_in_the_same_batch() {
        let mut state = CloseRequests::default();
        let mut events = Vec::new();
        state.enqueue(&mut events);
        events.push(Event::FrameDone);
        state.enqueue(&mut events);
        assert!(matches!(
            events.as_slice(),
            [Event::CloseRequested, Event::FrameDone]
        ));
        events.clear();
        let request = state.begin().unwrap();
        state.enqueue(&mut events);
        assert!(events.is_empty());
        request.cancel();
        assert!(!state.accepted());
        state.enqueue(&mut events);
        assert!(matches!(events.as_slice(), [Event::CloseRequested]));
    }

    #[test]
    fn one_question_until_cancel_or_accept() {
        let mut state = CloseRequests::default();
        let request = state.begin().unwrap();
        assert!(!state.accepted());
        assert!(state.begin().is_none());
        request.cancel();
        assert!(!state.accepted());
        let next = state.begin().unwrap();
        std::thread::spawn(move || next.accept()).join().unwrap();
        assert!(state.accepted());
        assert!(!state.accepted());
    }

    #[test]
    fn dropping_the_answer_or_losing_the_surface_is_safe() {
        let mut state = CloseRequests::default();
        drop(state.begin().unwrap());
        assert!(!state.accepted());
        let old = state.begin().unwrap();
        drop(state);
        let mut other = CloseRequests::default();
        let _new = other.begin().unwrap();
        old.accept();
        assert!(!other.accepted());
        assert!(other.begin().is_none());
    }
}
