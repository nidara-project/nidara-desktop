// SPDX-License-Identifier: LGPL-3.0-or-later
//! A live view of the owner's current page. Only the page index crosses threads.
use crate::{Gallery, PAGES};
use nk::{
    Activated, ActivationRequest, Node, Padding, Space, Type, Weight, WindowModel, WindowStyle,
};
use nk_wayland::{Event, Surface};
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};

struct Inspector {
    current: Arc<AtomicUsize>,
    page: usize,
    details: bool,
}

impl WindowModel for Inspector {
    fn content(&self, look: &WindowStyle) -> Node {
        let body = look.types.style(Type::Body, Weight::Regular);
        let (id, name, _) = PAGES[self.page];
        let mut rows = vec![
            nk::Label::new(
                "inspector/page",
                format!("Current page: {name}"),
                body.clone(),
            )
            .into(),
            nk::Button::new(
                "inspector/toggle",
                if self.details {
                    "Hide details"
                } else {
                    "Show details"
                },
                "details",
                body.clone(),
            )
            .into(),
        ];
        if self.details {
            rows.push(nk::Label::new("inspector/id", format!("Page ID: {id}"), body).into());
        }
        nk::Column::new("inspector", rows)
            .gap(Space::S3)
            .padding(Padding::all(Space::S3))
            .into()
    }

    fn activate(&mut self, action: Activated, _: &mut ActivationRequest<'_>) -> bool {
        if action.action != "details" {
            return false;
        }
        self.details = !self.details;
        true
    }

    fn poll(&mut self) -> bool {
        let page = self.current.load(Ordering::Relaxed);
        if self.page == page {
            return false;
        }
        self.page = page;
        true
    }
}

impl Gallery {
    pub(super) fn open_inspector(&mut self, parent: &mut Surface) {
        let current = self.inspected_page.clone();
        let page = self.model.page;
        match self
            .inspector
            .open(parent, "Page inspector", (420, 300), move || Inspector {
                current,
                page,
                details: false,
            }) {
            Ok(true) => self.inspector_focus = None,
            Ok(false) if self.inspector_focus.is_none() => {
                self.inspector_focus = parent
                    .request_focused_activation_token(Some("nidara-kit-gallery"))
                    .ok();
            }
            Ok(false) => {}
            Err(error) => eprintln!("nk-gallery: inspector: {error}"),
        }
    }

    pub(super) fn inspector_event(&mut self, event: &Event) {
        match event {
            Event::ActivationToken { request, token } if Some(*request) == self.inspector_focus => {
                self.inspector_focus = None;
                let _ = self.inspector.activate(token.clone().into_string());
            }
            Event::ActivationTokenFailed { request, .. }
                if Some(*request) == self.inspector_focus =>
            {
                self.inspector_focus = None
            }
            _ => {}
        }
    }
}
