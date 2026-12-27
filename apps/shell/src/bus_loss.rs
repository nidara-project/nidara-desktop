// SPDX-License-Identifier: GPL-3.0-or-later
//! A bus connection the shell cannot do without. Its sources, its icons and its names all
//! hold the same one from the start, so when the bus drops it the shell starts again, whole:
//! it exits with an error and systemd brings it back (`Restart=on-failure`).
use zbus::blocking::Connection;

/// Returns once the bus has dropped `conn`.
fn wait(conn: &Connection) {
    zbus::block_on(conn.inner().closed());
}

/// Ends the process when `conn` is lost. `what` names it in the log.
pub fn exit_on_loss(conn: &Connection, what: &'static str) {
    let conn = conn.clone();
    let _ = std::thread::Builder::new()
        .name("bus-loss".into())
        .spawn(move || {
            wait(&conn);
            eprintln!("nidara-shell: the bus connection for {what} is lost; starting again");
            std::process::exit(1);
        });
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader};
    use std::process::{Command, Stdio};

    #[test]
    fn a_dropped_connection_is_noticed_and_a_living_one_is_not() {
        let mut bus = Command::new("dbus-daemon")
            .args(["--session", "--nofork", "--print-address=1"])
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let mut address = String::new();
        BufReader::new(bus.stdout.take().unwrap())
            .read_line(&mut address)
            .unwrap();
        let conn = zbus::blocking::connection::Builder::address(address.trim())
            .unwrap()
            .build()
            .unwrap();
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            wait(&conn);
            let _ = tx.send(());
        });
        let early = rx.recv_timeout(std::time::Duration::from_millis(300));
        bus.kill().unwrap();
        bus.wait().unwrap();
        assert!(early.is_err(), "the bus was there");
        rx.recv_timeout(std::time::Duration::from_secs(5))
            .expect("the loss is noticed");
    }
}
