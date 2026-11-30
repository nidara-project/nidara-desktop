// SPDX-License-Identifier: GPL-3.0-or-later
//! The native Settings as THE Settings (#1103 8z): it owns `org.nidara.Settings`, the name
//! every client calls, and `org.nidara.SettingsNative`, and answers `Request(as)` with the
//! verbs the GJS Settings answered: `open` (or nothing), `page <id>`, `app <desktop-id>`,
//! `queryUI`. A second start hands its request to the window already open and ends, as a
//! GApplication's second instance does. No legacy Settings is kept beside it (owner,
//! 2026-10-26): a page this window does not draw is answered as unknown.
//!
//! The interface is served from the connection's builder, so a call that arrives as soon
//! as the names are taken (a D-Bus activation's) finds it.

use crate::routing::{ENTRY, NATIVE, PATH, activation_metadata};
use zbus::fdo::RequestNameFlags;

/// What a request asks of the window.
#[derive(Debug, PartialEq, Eq)]
pub enum Asked {
    Open,
    Page(String),
    /// An application's own page, under App icons.
    App(String),
    Query,
}

/// The request and the activation token that came with it, if any.
pub fn asked(args: &[String]) -> Result<(Asked, Option<String>), String> {
    let (args, token) = activation_metadata(args)?;
    let id = args.get(1).filter(|s| !s.is_empty()).cloned();
    let asked = match args.first().map(String::as_str) {
        None | Some("open") => Asked::Open,
        Some("page") => Asked::Page(id.ok_or("usage: settingsPage <page-id>")?),
        Some("app") => Asked::App(id.ok_or("usage: settingsApp <desktop-id>")?),
        Some("queryUI") => Asked::Query,
        Some(_) => return Err("Unknown Settings request".into()),
    };
    Ok((asked, token))
}

/// One request for the window's loop; it must be answered.
pub struct Request {
    pub asked: Asked,
    pub activation: Option<String>,
    reply: async_channel::Sender<String>,
}
impl Request {
    pub fn respond(self, text: impl Into<String>) {
        let _ = self.reply.try_send(text.into());
    }
}

/// Wakes the window's loop once a request is waiting.
pub type Wake = Box<dyn Fn() + Send + Sync>;

struct Service {
    to_app: async_channel::Sender<Request>,
    wake: Wake,
}

#[zbus::interface(name = "org.nidara.Settings")]
impl Service {
    async fn request(&self, args: Vec<String>) -> zbus::fdo::Result<String> {
        let (asked, activation) = match asked(&args) {
            Ok(a) => a,
            Err(e) if e.starts_with("usage") => return Ok(e),
            Err(e) => return Err(zbus::fdo::Error::Failed(e)),
        };
        let (reply, answer) = async_channel::bounded(1);
        self.to_app
            .send(Request {
                asked,
                activation,
                reply,
            })
            .await
            .map_err(|_| zbus::fdo::Error::Failed("the window has gone".into()))?;
        (self.wake)();
        answer
            .recv()
            .await
            .map_err(|_| zbus::fdo::Error::Failed("the window did not answer".into()))
    }
}

/// Where this start goes on.
pub enum Started {
    /// This process is Settings: its connection, and the requests for its window.
    Here(zbus::blocking::Connection, async_channel::Receiver<Request>),
    /// Settings already runs: `args` were handed to it, and this process ends.
    Handed,
}

/// Takes the names, or hands `args` (the command line: a request's words) to the Settings
/// that has them.
pub fn start(args: &[String], wake: Wake) -> Result<Started, String> {
    let (to_app, requests) = async_channel::unbounded();
    let bus = zbus::blocking::connection::Builder::session()
        .and_then(|b| b.serve_at(PATH, Service { to_app, wake }))
        .and_then(|b| b.build())
        .map_err(|e| format!("session bus: {e}"))?;
    match bus.request_name_with_flags(NATIVE, RequestNameFlags::DoNotQueue.into()) {
        Ok(_) => {}
        Err(zbus::Error::NameTaken) => {
            let answer: String = bus
                .call_method(Some(ENTRY), PATH, Some(ENTRY), "Request", &(args,))
                .and_then(|m| m.body().deserialize())
                .map_err(|e| format!("handing the request to the open Settings: {e}"))?;
            println!("{answer}");
            return Ok(Started::Handed);
        }
        Err(e) => return Err(format!("{NATIVE}: {e}")),
    }
    bus.request_name_with_flags(ENTRY, RequestNameFlags::DoNotQueue.into())
        .map_err(|e| format!("{ENTRY}: another program answers for Settings ({e})"))?;
    Ok(Started::Here(bus, requests))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::routing::ACTIVATION_ARG;

    fn args(a: &[&str]) -> Vec<String> {
        a.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn the_gjs_verbs_mean_what_they_meant_and_a_token_alone_opens() {
        assert_eq!(asked(&args(&[])), Ok((Asked::Open, None)));
        assert_eq!(asked(&args(&["open"])), Ok((Asked::Open, None)));
        // The system menu sends its token and nothing else.
        assert_eq!(
            asked(&args(&[ACTIVATION_ARG, "t"])),
            Ok((Asked::Open, Some("t".into())))
        );
        assert_eq!(
            asked(&args(&["page", "dock", ACTIVATION_ARG, "t"])),
            Ok((Asked::Page("dock".into()), Some("t".into())))
        );
        assert_eq!(
            asked(&args(&["app", "firefox.desktop"])),
            Ok((Asked::App("firefox.desktop".into()), None))
        );
        assert_eq!(asked(&args(&["queryUI", "x"])), Ok((Asked::Query, None)));
        assert!(asked(&args(&["page"])).unwrap_err().starts_with("usage"));
        assert!(asked(&args(&["app", ""])).unwrap_err().starts_with("usage"));
        assert_eq!(
            asked(&args(&["reload"])).unwrap_err(),
            "Unknown Settings request"
        );
        assert!(asked(&args(&[ACTIVATION_ARG])).is_err());
    }
}
