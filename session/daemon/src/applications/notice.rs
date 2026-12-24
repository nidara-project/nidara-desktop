// SPDX-License-Identifier: GPL-3.0-or-later
//! Says it when something the person opened does not open: refused before it starts, or over as
//! soon as it did. A launch whose outcome is only unknown says nothing.
use super::{Connection, Error, catalogue::App, store::Handle};
use crate::power::i18n::Strings;
use futures_util::StreamExt;
use std::{collections::HashMap, time::Duration};
use zbus::zvariant::Value;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Why {
    /// Its program, or the file itself, is not there.
    Gone,
    /// No app is set to open this kind of file.
    NoApp,
    /// It ended with an error before showing a window.
    Closed,
    Other,
}

impl Why {
    /// None: not a failure to tell about (not allowed, busy, or nobody knows).
    pub fn of(e: &Error, file: bool) -> Option<Self> {
        match e {
            Error::NotFound(_) => Some(Self::Gone),
            Error::Unavailable(_) if file => Some(Self::NoApp),
            Error::Unavailable(_) => Some(Self::Gone),
            Error::Stale(_) | Error::Failed(_) | Error::Unsupported(_) => Some(Self::Other),
            _ => None,
        }
    }
    fn key(self) -> &'static str {
        match self {
            Self::Gone => "apps1.launch.gone",
            Self::NoApp => "apps1.launch.no-app",
            Self::Closed => "apps1.launch.closed",
            Self::Other => "apps1.launch.other",
        }
    }
}

/// What the notice is about: a name to read, and the app whose icon it carries.
#[derive(Clone, Debug)]
pub struct Subject {
    pub name: String,
    pub desktop_id: String,
}
impl Subject {
    pub fn app(app: &App) -> Self {
        Self {
            name: app.record["Name"].as_str().unwrap_or(&app.id).to_owned(),
            desktop_id: app.id.clone(),
        }
    }
}

pub fn tell(conn: &Connection, subject: Subject, why: Why) {
    let conn = conn.clone();
    tokio::spawn(async move {
        let strings = Strings::load();
        let entry = subject.desktop_id.trim_end_matches(".desktop");
        let app_name = if entry.is_empty() {
            "Nidara"
        } else {
            &subject.name
        };
        let title = strings.format("apps1.launch.failed", &[("name", &subject.name)]);
        let hints = HashMap::from([
            ("urgency", Value::from(1u8)),
            (
                "desktop-entry",
                Value::from(if entry.is_empty() { "nidara" } else { entry }),
            ),
        ]);
        let sent = conn
            .call_method(
                Some("org.freedesktop.Notifications"),
                "/org/freedesktop/Notifications",
                Some("org.freedesktop.Notifications"),
                "Notify",
                &(
                    app_name,
                    0u32,
                    "",
                    title,
                    strings.text(why.key()),
                    Vec::<&str>::new(),
                    hints,
                    10_000i32,
                ),
            )
            .await;
        if let Err(e) = sent {
            eprintln!("applications: a launch failed and its notice too: {e}");
        }
    });
}

/// The object systemd keeps a unit at.
fn unit_path(unit: &str) -> String {
    let mut path = String::from("/org/freedesktop/systemd1/unit/");
    for (i, b) in unit.bytes().enumerate() {
        if b.is_ascii_alphabetic() || (i > 0 && b.is_ascii_digit()) {
            path.push(b as char);
        } else {
            path.push_str(&format!("_{b:02x}"));
        }
    }
    path
}

/// Follows a unit from before it starts: one that fails is gone from systemd at once, and only
/// its last signals say so.
pub struct Watch(zbus::MessageStream);
impl Watch {
    pub async fn new(conn: &Connection, unit: &str) -> Option<Self> {
        let path = unit_path(unit);
        let rule = zbus::MatchRule::builder()
            .msg_type(zbus::message::Type::Signal)
            .sender("org.freedesktop.systemd1")
            .ok()?
            .path(path)
            .ok()?
            .interface("org.freedesktop.DBus.Properties")
            .ok()?
            .member("PropertiesChanged")
            .ok()?
            .build();
        zbus::MessageStream::for_match_rule(rule, conn, Some(32))
            .await
            .ok()
            .map(Self)
    }
    /// Whether it failed within `time`.
    async fn failed(mut self, time: Duration) -> bool {
        tokio::time::timeout(time, async {
            // Loaded, before it starts, it is inactive too.
            let mut ran = false;
            while let Some(Ok(message)) = self.0.next().await {
                let body = message.body();
                let Ok((_, changed, _)) =
                    body.deserialize::<(String, HashMap<String, Value<'_>>, Vec<String>)>()
                else {
                    continue;
                };
                match changed.get("ActiveState") {
                    Some(Value::Str(s)) if s.as_str() == "failed" => return true,
                    Some(Value::Str(s)) if s.as_str() == "inactive" && ran => return false,
                    Some(Value::Str(s)) => ran |= s.as_str() != "inactive",
                    _ => {}
                }
            }
            false
        })
        .await
        .unwrap_or(false)
    }
    /// Tells of it if the launch ends in an error with no window to show for it.
    pub fn follow(
        self,
        store: Handle,
        conn: Connection,
        id: String,
        subject: Subject,
        time: Duration,
    ) {
        tokio::spawn(async move {
            if !self.failed(time).await {
                return;
            }
            let shown = store
                .call(move |s| Ok(s.launches.state(&id)?["WindowConfirmed"] == true))
                .await;
            if !shown.unwrap_or(false) {
                tell(&conn, subject, Why::Closed);
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_a_known_failure_is_told() {
        let s = || String::new();
        assert_eq!(Why::of(&Error::NotFound(s()), false), Some(Why::Gone));
        assert_eq!(Why::of(&Error::Unavailable(s()), true), Some(Why::NoApp));
        assert_eq!(Why::of(&Error::Timeout(s()), false), None);
        assert_eq!(Why::of(&Error::AccessDenied(s()), false), None);
    }
    #[test]
    fn a_unit_is_found_where_systemd_puts_it() {
        assert_eq!(
            unit_path("app-a.b@launch-1-0.service"),
            "/org/freedesktop/systemd1/unit/app_2da_2eb_40launch_2d1_2d0_2eservice"
        );
    }
}
