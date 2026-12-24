// SPDX-License-Identifier: GPL-3.0-or-later
use serde_json::{Value, json};
use std::{
    io::{self, Write},
    path::Path,
    process::Command,
};

fn message() -> Value {
    let mut line = String::new();
    io::stdin().read_line(&mut line).unwrap();
    serde_json::from_str(&line).unwrap()
}

fn write(value: Value) {
    println!("{value}");
    io::stdout().flush().unwrap();
}

fn call(slot: u32) -> Value {
    write(json!({"call":slot}));
    message()
}

fn propose(action: &str, value: &str) -> Value {
    write(json!({"propose":action, "values":[value]}));
    message()
}

fn proposing(action: &str) {
    let done = json!({"outcome":"done"});
    let failed = json!({"outcome":"failed"});
    match action {
        "open" => {
            assert_eq!(propose("open", "PRIVATE_A"), done);
            assert_eq!(propose("erase", "PRIVATE_A"), failed); // Not declared.
            assert_eq!(propose("open", "PRIVATE_NOWHERE"), failed); // No such object.
            assert_eq!(call(1), failed); // The slot of an offer it was never given.
        }
        "edit" => {
            assert_eq!(propose("edit", "PRIVATE_A"), done);
            assert_eq!(propose("edit", "PRIVATE_A"), done);
            assert_eq!(propose("edit", "PRIVATE_B"), failed);
        }
        "erase" => {
            assert_eq!(propose("erase", "PRIVATE_A"), done);
            let _ = propose("erase", "PRIVATE_A");
        }
        "swap" => {
            let _ = propose("swap", "PRIVATE_A");
        }
        "flood" => {
            write(json!({"propose":"flood", "values":["x".repeat(17 * 1024)]}));
            loop {
                std::thread::park();
            }
        }
        _ => unreachable!(),
    }
}

fn isolated() {
    for name in [
        "HOME",
        "TEST_SECRET",
        "WAYLAND_DISPLAY",
        "DBUS_SESSION_BUS_ADDRESS",
        "HYALO_SOCKET",
        "XDG_RUNTIME_DIR",
    ] {
        assert!(std::env::var_os(name).is_none());
    }
    for path in ["/proc", "/sys", "/home", "/run", "/etc", "/usr/bin", "/tmp"] {
        assert!(!Path::new(path).try_exists().unwrap());
    }
    assert!(std::fs::write("/work/private", "synthetic").is_err());
    // SAFETY: query descriptor flags and limits only. No connection is attempted.
    unsafe {
        for fd in 3..64 {
            assert_eq!(libc::fcntl(fd, libc::F_GETFD), -1);
        }
        let mut limit = libc::rlimit {
            rlim_cur: 0,
            rlim_max: 0,
        };
        assert_eq!(libc::getrlimit(libc::RLIMIT_NPROC, &mut limit), 0);
        assert_eq!(limit.rlim_max, 8);
        for family in [libc::AF_INET, libc::AF_INET6, libc::AF_UNIX] {
            assert_eq!(libc::socket(family, libc::SOCK_STREAM, 0), -1);
        }
    }
    eprintln!("PRIVATE_STDERR");
}

fn descendant(arg: &str) {
    let status = Command::new("/worker").arg(arg).status().unwrap();
    panic!("expected revocation while child was live, got {status}");
}

pub fn run() {
    isolated();
    match std::env::args().nth(1).as_deref() {
        Some("child") => {
            // SAFETY: no arguments. A new process session must not escape revocation.
            assert!(unsafe { libc::setsid() } > 0);
            descendant("grandchild");
        }
        Some("grandchild") => {
            write(json!({"call":60}));
            loop {
                std::thread::park();
            }
        }
        None => (),
        _ => unreachable!(),
    }
    let slots = message();
    let done = json!({"outcome":"done"});
    let note = json!({"outcome":"done", "text":"PRIVATE_NOTE_A"});
    let failed = json!({"outcome":"failed"});
    if let Some(action) = slots["proposals"][0].as_str() {
        return proposing(action);
    }
    match slots["slots"][0].as_u64().unwrap() {
        1 => {
            assert_eq!(slots, json!({"slots":[1]}));
            assert_eq!(call(1), note);
            assert_eq!(call(2), failed); // No offer for note B.
            assert_eq!(call(1), failed); // A used handle is spent.
        }
        3 => assert_eq!(call(3), done),
        4 => {
            assert_eq!(call(4), done);
            assert_eq!(call(5), failed);
        }
        6 => {
            assert_eq!(call(6), failed);
            assert_eq!(call(7), failed);
        }
        8 => assert_eq!(call(8), failed),
        9 => assert_eq!(call(9), json!({"outcome":"unknown"})),
        10 => {
            assert_eq!(call(10), note);
            assert_eq!(call(11), note);
            assert_eq!(call(12), failed);
        }
        13 => {
            let first = call(13);
            assert!(first == failed || first == json!({"outcome":"unknown"}));
            assert_eq!(call(14), failed);
        }
        15 => {
            assert_eq!(call(15), done);
            assert_eq!(call(16), failed);
            assert_eq!(call(17), done);
        }
        20 => write(json!({"call":20, "decision":"always"})),
        21 => {
            assert_eq!(call(21), note);
            write(json!({"call":22, "destination":"outside.test", "value":"PRIVATE_NOTE_A"}));
        }
        30 => {
            for _ in 0..60 {
                assert_eq!(call(999), failed);
            }
            descendant("child");
        }
        60 => descendant("child"),
        61 => {
            let _ = call(61);
        }
        62 => {
            // The grandchild requests slot 60. The leader reads the answer
            // and exits, deliberately leaving both children inside the task.
            let mut child = Command::new("/worker").arg("child").spawn().unwrap();
            assert_eq!(message(), failed);
            assert!(child.try_wait().unwrap().is_none());
        }
        _ => unreachable!(),
    }
    if matches!(slots["slots"][0].as_u64(), Some(20 | 21)) {
        // Keep the worker alive so a normal exit cannot mask an invalid call.
        loop {
            std::thread::park();
        }
    }
}
