// SPDX-License-Identifier: GPL-3.0-or-later
//! The two questions on a private bus: who may ask, and that every end but the user's own
//! answer is "denied". None of these opens a window: the slot is held, or the session is
//! locked, so no question ever reaches the screen.
use super::*;
use crate::prompts::{Slot, SlotKind};
use futures_lite::future;
use std::{
    io::{BufRead, BufReader},
    process::{Child, Command, Stdio},
    time::{Duration, Instant},
};
use zbus::Connection;

struct PrivateBus(Child);

impl Drop for PrivateBus {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn private_bus(name: &str) -> (PrivateBus, String) {
    let endpoint = format!(
        "--address=unix:abstract=nidara-portal-test-{}-{name}",
        std::process::id()
    );
    let mut bus = PrivateBus(
        Command::new("dbus-daemon")
            .args(["--session", &endpoint, "--nofork", "--print-address=1"])
            .stdout(Stdio::piped())
            .spawn()
            .unwrap(),
    );
    let mut address = String::new();
    BufReader::new(bus.0.stdout.take().unwrap())
        .read_line(&mut address)
        .unwrap();
    (bus, address.trim().into())
}

fn builder(address: &str) -> zbus::connection::Builder<'_> {
    zbus::connection::Builder::address(address)
        .unwrap()
        .method_timeout(Duration::from_secs(5))
}

/// The shell's side, serving both questions as `Shell1::serve` does.
async fn shell(address: &str, status: &Arc<Status>) -> Connection {
    builder(address)
        .serve_at(CONSENT_PATH, Consent::new(status.clone()))
        .unwrap()
        .serve_at(SHARE_PATH, ScreenShare::new(status.clone()))
        .unwrap()
        .build()
        .await
        .unwrap()
}

type Reply = (u32, HashMap<String, OwnedValue>);

async fn ask(caller: &Connection, shell: &Connection, handle: &str) -> zbus::Result<Reply> {
    caller
        .call_method(
            shell.unique_name().map(|n| n.as_str()),
            CONSENT_PATH,
            Some("org.nidara.Shell.Consent"),
            "AccessDialog",
            &(
                handle,
                "org.example.Camera",
                "",
                "Use the camera?",
                "Camera wants to use the camera",
                "",
                HashMap::<String, OwnedValue>::new(),
            ),
        )
        .await?
        .body()
        .deserialize()
}

fn denied(e: &zbus::Error) -> bool {
    matches!(e, zbus::Error::MethodError(name, _, _) if name.as_str() == "org.freedesktop.DBus.Error.AccessDenied")
}

async fn wait_open(shell: &Connection, handle: &str) {
    let consent = shell
        .object_server()
        .interface::<_, Consent>(CONSENT_PATH)
        .await
        .unwrap();
    let until = Instant::now() + Duration::from_secs(3);
    while !consent
        .get()
        .await
        .open
        .lock()
        .unwrap()
        .contains_key(handle)
    {
        assert!(
            Instant::now() < until,
            "the question never opened: {handle}"
        );
        async_io::Timer::after(Duration::from_millis(10)).await;
    }
}

/// Waits, a little, for the shell to forget every open question.
async fn settled(shell: &Connection) -> bool {
    let until = Instant::now() + Duration::from_secs(3);
    let consent = shell
        .object_server()
        .interface::<_, Consent>(CONSENT_PATH)
        .await
        .unwrap();
    while Instant::now() < until {
        if consent.get().await.open.lock().unwrap().is_empty() {
            return true;
        }
        async_io::Timer::after(Duration::from_millis(20)).await;
    }
    false
}

#[test]
fn only_the_portal_backend_may_ask_and_a_locked_session_answers_ended() {
    let (_bus, address) = private_bus("caller");
    let address = address.as_str();
    future::block_on(async {
        // Locked: Status starts with no unlocked generation.
        let status = Arc::new(Status::default());
        let shell = shell(address, &status).await;
        let outsider = builder(address).build().await.unwrap();
        let e = ask(&outsider, &shell, "/r/1").await.unwrap_err();
        assert!(denied(&e), "a stranger is refused: {e}");

        let backend = builder(address)
            .name(BACKEND)
            .unwrap()
            .build()
            .await
            .unwrap();
        let (code, results) = ask(&backend, &shell, "/r/2").await.unwrap();
        assert_eq!(code, ENDED, "nobody can answer while locked");
        assert!(results.is_empty());

        // Neither may another connection close the backend's question.
        let e = outsider
            .call_method(
                shell.unique_name().map(|n| n.as_str()),
                CONSENT_PATH,
                Some("org.nidara.Shell.Consent"),
                "Close",
                &("/r/2",),
            )
            .await
            .unwrap_err();
        assert!(denied(&e), "{e}");

        // A stranger asking which screen to share is refused before anything is drawn.
        let e = outsider
            .call_method(
                shell.unique_name().map(|n| n.as_str()),
                SHARE_PATH,
                Some("org.nidara.Shell.ScreenShare"),
                "Choose",
                &(vec!["Monitor: DP-1"],),
            )
            .await
            .unwrap_err();
        assert!(denied(&e), "{e}");
    });
}

#[test]
fn the_portals_close_and_the_caller_leaving_both_withdraw_the_question() {
    let (_bus, address) = private_bus("withdraw");
    let address = address.as_str();
    future::block_on(async {
        let status = Arc::new(Status::default());
        status.update_alert_lock(false);
        // Another dialog holds the slot: the question waits, never on screen.
        let held = Slot::take(&status, SlotKind::Other).expect("a free slot");
        let shell = shell(address, &status).await;
        let backend = builder(address)
            .name(BACKEND)
            .unwrap()
            .build()
            .await
            .unwrap();

        let waiting = ask(&backend, &shell, "/r/close");
        let close = async {
            wait_open(&shell, "/r/close").await;
            backend
                .call_method(
                    shell.unique_name().map(|n| n.as_str()),
                    CONSENT_PATH,
                    Some("org.nidara.Shell.Consent"),
                    "Close",
                    &("/r/close",),
                )
                .await
                .unwrap();
        };
        let ((code, results), ()) = future::zip(async { waiting.await.unwrap() }, close).await;
        assert_eq!(code, ENDED, "taken back: never granted");
        assert!(results.is_empty());
        assert!(settled(&shell).await);

        // The backend asks and goes away before the user answers.
        backend.release_name(BACKEND).await.unwrap();
        let leaving = builder(address)
            .name(BACKEND)
            .unwrap()
            .build()
            .await
            .unwrap();
        let caller = leaving.clone();
        let gone = async {
            let _ = ask(&caller, &shell, "/r/gone").await;
        };
        let leave = async {
            wait_open(&shell, "/r/gone").await;
            leaving.close().await.unwrap();
        };
        future::race(gone, leave).await;
        assert!(
            settled(&shell).await,
            "the caller gone, its question went too"
        );
        drop(held);
    });
}

#[test]
fn losing_the_backend_name_or_locking_retires_even_a_queued_question() {
    let (_bus, address) = private_bus("retire");
    future::block_on(async {
        let status = Arc::new(Status::default());
        status.update_alert_lock(false);
        let _held = Slot::take(&status, SlotKind::Other).unwrap();
        let shell = shell(&address, &status).await;
        let backend = builder(&address)
            .name(BACKEND)
            .unwrap()
            .build()
            .await
            .unwrap();
        let (reply, ()) = future::zip(ask(&backend, &shell, "/r/lock"), async {
            wait_open(&shell, "/r/lock").await;
            status.update_alert_lock(true);
            status.update_alert_lock(false);
        })
        .await;
        assert_eq!(reply.unwrap().0, ENDED);
        assert!(settled(&shell).await);

        // The D-Bus connection stays up when a backend gives up its well-known name.
        let (reply, ()) = future::zip(ask(&backend, &shell, "/r/change"), async {
            wait_open(&shell, "/r/change").await;
            backend.release_name(BACKEND).await.unwrap();
        })
        .await;
        assert_eq!(reply.unwrap().0, ENDED);
        assert!(settled(&shell).await);
    });
}

#[test]
fn a_ready_answer_cannot_outlive_a_close_a_lock_or_the_backend() {
    let (_bus, address) = private_bus("late");
    future::block_on(async {
        let status = Arc::new(Status::default());
        status.update_alert_lock(false);
        let shell = shell(&address, &status).await;
        let dbus = DBusProxy::new(&shell).await.unwrap();
        let backend = builder(&address)
            .name(BACKEND)
            .unwrap()
            .build()
            .await
            .unwrap();
        let sender = backend.unique_name().unwrap();
        for end in ["live", "withdraw", "lock", "lost owner"] {
            let (withdraw, request) = Request::new(&status);
            let (answer, result) = async_channel::bounded(1);
            let (opened, ready) = async_channel::bounded(1);
            let wait = request.wait(&dbus, sender, BACKEND, |_| {
                opened.try_send(()).unwrap();
                result
            });
            let reply = async {
                ready.recv().await.unwrap();
                if end == "lost owner" {
                    backend.release_name(BACKEND).await.unwrap();
                }
                // The worker has answered. Invalidate the question in this
                // same poll, before the service can deliver that answer.
                let _ = answer.try_send(GRANTED);
                match end {
                    "withdraw" => {
                        withdraw.close();
                    }
                    "lock" => {
                        status.update_alert_lock(true);
                        status.update_alert_lock(false);
                    }
                    _ => {}
                }
            };
            let (got, ()) = future::zip(wait, reply).await;
            assert_eq!(got.unwrap(), (end == "live").then_some(GRANTED), "{end}");
        }
    });
}

#[test]
fn a_close_sent_immediately_after_access_cannot_leave_a_prompt_queued() {
    let (_bus, address) = private_bus("immediate");
    future::block_on(async {
        let status = Arc::new(Status::default());
        status.update_alert_lock(false);
        let _held = Slot::take(&status, SlotKind::Other).unwrap();
        let shell = shell(&address, &status).await;
        let backend = builder(&address)
            .name(BACKEND)
            .unwrap()
            .build()
            .await
            .unwrap();
        for i in 0..10 {
            let handle = format!("/r/fast{i}");
            let close = async {
                backend
                    .call_method(
                        shell.unique_name().map(|n| n.as_str()),
                        CONSENT_PATH,
                        Some("org.nidara.Shell.Consent"),
                        "Close",
                        &(handle.as_str(),),
                    )
                    .await
                    .unwrap();
            };
            let (reply, ()) = future::zip(ask(&backend, &shell, &handle), close).await;
            assert_eq!(reply.unwrap().0, ENDED);
        }
        assert!(settled(&shell).await);
    });
}
