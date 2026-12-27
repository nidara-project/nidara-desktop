// SPDX-License-Identifier: GPL-3.0-or-later
//! The daemon ends with an error when its bus goes, so that systemd starts it again.
use std::io::{BufRead, BufReader};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

struct Killed(Child);
impl Drop for Killed {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

#[test]
fn losing_the_bus_is_an_error_exit() {
    let home = std::env::temp_dir().join(format!("sessiond-bus-loss-{}", std::process::id()));
    std::fs::create_dir_all(&home).unwrap();
    let mut bus = Killed(
        Command::new("dbus-daemon")
            .args(["--session", "--nofork", "--print-address=1"])
            .stdout(Stdio::piped())
            .spawn()
            .unwrap(),
    );
    let mut address = String::new();
    BufReader::new(bus.0.stdout.take().unwrap())
        .read_line(&mut address)
        .unwrap();
    let mut daemon = Killed(
        Command::new(env!("CARGO_BIN_EXE_nidara-sessiond"))
            .arg("--media")
            .env("DBUS_SESSION_BUS_ADDRESS", address.trim())
            .env("GSETTINGS_BACKEND", "memory")
            .env("HOME", &home)
            .env("XDG_CONFIG_HOME", home.join("config"))
            .env("XDG_CACHE_HOME", home.join("cache"))
            .env("XDG_DATA_HOME", home.join("data"))
            .env("XDG_STATE_HOME", home.join("state"))
            .stderr(Stdio::piped())
            .spawn()
            .unwrap(),
    );
    let mut log = BufReader::new(daemon.0.stderr.take().unwrap()).lines();
    assert!(
        log.by_ref()
            .map_while(Result::ok)
            .any(|line| line == "[sessiond] ready")
    );
    bus.0.kill().unwrap();
    let end = Instant::now() + Duration::from_secs(10);
    let status = loop {
        if let Some(status) = daemon.0.try_wait().unwrap() {
            break status;
        }
        assert!(Instant::now() < end, "the daemon outlived its bus");
        std::thread::sleep(Duration::from_millis(20));
    };
    let _ = std::fs::remove_dir_all(&home);
    assert_eq!(status.code(), Some(1));
}
