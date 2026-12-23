// SPDX-License-Identifier: LGPL-3.0-or-later
//! The toast (`nk::ToastOverlay` with an `nk::Toast`): a short message on glass at the bottom
//! of a view, over its content, that goes by itself (VIEW.md §23). The app holds which toast
//! is on show; the kit draws it, brings it in and out, says it to a reader, and reports the
//! toast's dismiss action when its time is up or its close button is pressed, so the app takes
//! it out of its model.
use super::*;
use nk_view::{Align, Ink, Padding, Value};

/// How long a toast stays.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub enum ToastTimeout {
    /// The tokens' (`status.json` `toast.timeoutMs`).
    #[default]
    Default,
    After(std::time::Duration),
    /// Until the app takes it away or it is closed.
    Never,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ToastSpec {
    /// The app's own name for this toast; what its dismiss action carries.
    pub id: String,
    pub title: String,
    pub style: nk_view::TypeStyle,
    /// A button's label and its action.
    pub button: Option<(String, String)>,
    /// What a reader calls the close button.
    pub close: String,
    /// Reported, with `id` as its value, when the toast's time is up or it is closed.
    pub dismiss: String,
    pub timeout: ToastTimeout,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ToastOverlay {
    pub toast: Option<ToastSpec>,
    /// What it lies over. None: whoever places it (the window's foot).
    pub content: Option<Box<Node>>,
}

/// What a toast overlay keeps: the last toast it showed, drawn while it goes.
#[derive(Default)]
struct Memory {
    last: Option<ToastSpec>,
}

impl Component for ToastOverlay {
    fn contains_controls(&self) -> bool {
        true
    }
    fn state(&self) -> Option<Box<dyn Any>> {
        Some(Box::new(Memory::default()))
    }
    fn reconcile(&self, state: Option<&mut dyn Any>) {
        if let (Some(toast), Some(m)) =
            (&self.toast, state.and_then(|s| s.downcast_mut::<Memory>()))
        {
            m.last = Some(toast.clone());
        }
    }
    fn timer(&self, tokens: &Tokens) -> Option<Timer> {
        let toast = self.toast.as_ref()?;
        let after = match toast.timeout {
            ToastTimeout::Default => tokens.notice().toast_timeout,
            ToastTimeout::After(d) => d,
            ToastTimeout::Never => return None,
        };
        Some(Timer {
            id: toast.id.clone(),
            after,
            action: toast.dismiss.clone(),
        })
    }
    fn announcement(&self) -> Option<String> {
        self.toast.as_ref().map(|t| t.title.clone())
    }
    fn body(&self, cx: &Build<'_>) -> Node {
        let tokens = cx.look.tokens;
        let t = &tokens.notice();
        let last = cx
            .state
            .and_then(|s| s.downcast_ref::<Memory>())
            .and_then(|m| m.last.as_ref());
        let shown = self.toast.as_ref().or(last);
        let card = shown.map_or_else(
            || Node::spacer(cx.key("none")),
            |toast| {
                let mut row = vec![
                    Node::text(cx.key("title"), toast.title.clone(), toast.style.clone())
                        .lines(usize::MAX)
                        .grow(),
                ];
                if let Some((label, action)) = &toast.button {
                    let key = cx.key("button");
                    row.push(nk_view::Button::new(key, label.clone(), action.clone()).into());
                }
                row.push(
                    Node::control(
                        cx.key("close"),
                        toast.close.clone(),
                        toast.dismiss.clone(),
                        Node::icon(cx.key("close/icon"), "nd-window-close", t.toast_close)
                            .ink(Ink::Dim),
                    )
                    .value(Value::Text(toast.id.clone())),
                );
                let (py, px) = t.toast_padding;
                Node::pane(
                    cx.key("pane"),
                    nk_view::Corner::Pill,
                    Node::row(cx.key("row"), row)
                        .gap(t.toast_gap)
                        .align(Align::Center)
                        .padding(Padding::symmetric(py, px)),
                )
                .max_width(t.toast_width)
                // Over the page, whose text its glass blurs.
                .over_content()
            },
        );
        let reveal = Node::reveal(cx.key("reveal"), self.toast.is_some(), card);
        let inset = Padding {
            bottom: Some(t.toast_inset),
            ..Padding::default()
        };
        match &self.content {
            Some(content) => Node::overlay(cx.key("overlay"), (**content).clone()).layer(
                Align::Center,
                Align::End,
                inset,
                reveal,
            ),
            None => Node::column(cx.key("foot"), vec![reveal]).padding(inset),
        }
    }
}
