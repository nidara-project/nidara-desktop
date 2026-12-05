// SPDX-License-Identifier: LGPL-3.0-or-later
//! Exclusive interaction for sibling panels on the same host.

/// A delayed open request local to its transient group.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct TransientRequest(u64);

/// The single panel that currently owns transient interaction on a host.
/// The host supplies the member and retires the previous one returned by `replace`.
/// A menu's own submenu chain stays within the same member.
pub struct TransientGroup<T> {
    active: Option<T>,
    pending: Option<TransientRequest>,
    next: u64,
}

impl<T> Default for TransientGroup<T> {
    fn default() -> Self {
        Self {
            active: None,
            pending: None,
            next: 0,
        }
    }
}

impl<T> TransientGroup<T> {
    pub fn as_ref(&self) -> Option<&T> {
        self.active.as_ref()
    }

    pub fn as_mut(&mut self) -> Option<&mut T> {
        self.active.as_mut()
    }

    /// Keep the current member active while the next one is being prepared.
    /// A later request, replacement or dismissal invalidates this ticket.
    pub fn request_open(&mut self) -> TransientRequest {
        self.next += 1;
        let request = TransientRequest(self.next);
        self.pending = Some(request);
        request
    }

    pub fn accepts(&self, request: TransientRequest) -> bool {
        self.pending == Some(request)
    }

    pub fn cancel_open(&mut self) {
        self.pending = None;
    }

    /// Transfer interaction to the new member and give the previous one back for teardown.
    pub fn replace(&mut self, member: T) -> Option<T> {
        self.cancel_open();
        self.active.replace(member)
    }

    pub fn take(&mut self) -> Option<T> {
        self.cancel_open();
        self.active.take()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_current_request_can_replace_the_active_member() {
        let mut group = TransientGroup::default();
        assert_eq!(group.replace("panel"), None);
        let first = group.request_open();
        let latest = group.request_open();
        assert_eq!(group.as_ref(), Some(&"panel"));
        assert!(!group.accepts(first));
        assert!(group.accepts(latest));

        assert_eq!(group.replace("menu"), Some("panel"));
        assert!(!group.accepts(latest));
        let next = group.request_open();
        assert_eq!(group.take(), Some("menu"));
        assert!(!group.accepts(next));
        assert_eq!(group.as_ref(), None);
    }
}
