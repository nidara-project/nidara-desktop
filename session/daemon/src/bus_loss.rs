// SPDX-License-Identifier: GPL-3.0-or-later
//! Telling when the daemon's connection no longer serves anybody.
//!
//! The bus closing it is not enough of a sign: a bus that drops a connection for not reading
//! first waits for it to read what it is owed, so one that is stuck never hears that it was
//! dropped, and goes on holding the bus's memory for everyone. The bus is asked for a sign of
//! life now and then as well.
use std::time::Duration;
use zbus::Connection;

pub const EVERY: Duration = Duration::from_secs(30);
pub const PATIENCE: Duration = Duration::from_secs(10);
/// One late answer can be a machine under load.
const MISSES: u32 = 2;

/// Returns, saying why, once `conn` is closed or has stopped answering.
pub async fn wait(conn: &Connection, every: Duration, patience: Duration) -> &'static str {
    let mut misses = 0;
    loop {
        tokio::select! {
            _ = conn.closed() => return "closed by the bus",
            _ = tokio::time::sleep(every) => {}
        }
        let ping = conn.call_method(
            Some("org.freedesktop.DBus"),
            "/org/freedesktop/DBus",
            Some("org.freedesktop.DBus.Peer"),
            "Ping",
            &(),
        );
        // An error is an answer too.
        match tokio::time::timeout(patience, ping).await {
            Ok(_) => misses = 0,
            Err(_) => misses += 1,
        }
        if misses == MISSES {
            return "it stopped answering";
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::media::tests::on_private_bus;

    #[test]
    fn a_connection_that_stopped_reading_is_lost() {
        if !on_private_bus("bus_loss::tests::a_connection_that_stopped_reading_is_lost") {
            return;
        }
        tokio::runtime::Runtime::new().unwrap().block_on(async {
            let short = Duration::from_millis(200);
            let conn = Connection::session().await.unwrap();
            let healthy = tokio::time::timeout(short * 6, wait(&conn, short, short)).await;
            assert!(healthy.is_err(), "a connection that answers is kept");

            // A stream nobody reads, and more signals than it holds.
            let rule = zbus::MatchRule::builder()
                .msg_type(zbus::message::Type::Signal)
                .path("/flood")
                .unwrap()
                .build();
            let _unread = zbus::MessageStream::for_match_rule(rule, &conn, Some(1))
                .await
                .unwrap();
            let other = Connection::session().await.unwrap();
            for _ in 0..8 {
                other
                    .emit_signal(None::<&str>, "/flood", "org.example.Flood", "Drop", &())
                    .await
                    .unwrap();
            }
            let why = tokio::time::timeout(short * 20, wait(&conn, short, short)).await;
            assert_eq!(why, Ok("it stopped answering"));
        });
    }
}
