// SPDX-License-Identifier: GPL-3.0-or-later
use super::*;
use std::sync::{Arc, Mutex};
use zbus::{message::Header, zvariant::OwnedValue};

#[test]
fn neither_an_implicit_yes_nor_a_retained_answer_is_fresh() {
    for interactive in [false, true] {
        let mut answer = (interactive, !interactive, Details::new());
        assert!(accepted(&answer, interactive));
        assert!(!accepted(&answer, !interactive));
        for key in [
            "polkit.temporary_authorization_id",
            "polkit.retains_authorization_after_challenge",
            "polkit.dismissed",
        ] {
            answer.2 = HashMap::from([(key.to_owned(), "yes".into())]);
            assert!(!accepted(&answer, interactive));
        }
    }
    assert!(!accepted(&(false, false, Details::new()), true));
    assert!(!accepted(&(true, true, Details::new()), true));
}

#[derive(Default, Clone)]
struct Authority {
    calls: Arc<Mutex<Vec<(String, u32)>>>,
    asked: Arc<tokio::sync::Notify>,
    withdrawn: Arc<tokio::sync::Notify>,
}

#[zbus::interface(name = "org.freedesktop.PolicyKit1.Authority")]
impl Authority {
    async fn check_authorization(
        &self,
        #[zbus(header)] header: Header<'_>,
        subject: (String, HashMap<String, OwnedValue>),
        action: String,
        details: Details,
        flags: u32,
        cancel: String,
    ) -> (Answer,) {
        assert_eq!(header.signature().to_string_no_parens(), "(sa{sv})sa{ss}us");
        assert_eq!(subject.0, "system-bus-name");
        assert_eq!(subject.1.len(), 1);
        assert_eq!(
            <&str>::try_from(&subject.1["name"]).unwrap(),
            header.sender().unwrap().as_str()
        );
        assert!(details.is_empty());
        assert_eq!(cancel, if flags == 1 { CANCEL } else { "" });
        self.calls.lock().unwrap().push((action.clone(), flags));
        let answer = match (action.as_str(), flags) {
            ("implicit", _) => (true, false, Details::new()),
            (_, 0) => (false, true, Details::new()),
            ("deny", 1) => (false, false, Details::new()),
            ("wait", 1) => {
                self.asked.notify_one();
                self.withdrawn.notified().await;
                (true, false, Details::new())
            }
            (_, 1) => (true, false, Details::new()),
            _ => panic!("unknown flags"),
        };
        (answer,)
    }

    fn cancel_check_authorization(&self, id: &str) {
        assert_eq!(id, CANCEL);
        self.withdrawn.notify_one();
    }
}

#[tokio::test]
async fn challenge_on_a_private_bus() {
    use std::{
        io::{BufRead, BufReader},
        process::{Child, Command, Stdio},
    };
    struct PrivateBus(Child);
    impl Drop for PrivateBus {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }
    let mut daemon = PrivateBus(
        Command::new("dbus-daemon")
            .args(["--session", "--nofork", "--nopidfile", "--print-address=1"])
            .stdout(Stdio::piped())
            .spawn()
            .unwrap(),
    );
    let mut address = String::new();
    BufReader::new(daemon.0.stdout.take().unwrap())
        .read_line(&mut address)
        .unwrap();
    let connect = || {
        zbus::connection::Builder::address(address.trim())
            .unwrap()
            .method_timeout(BUS_LIMIT)
    };
    let authority = Authority::default();
    let server = connect()
        .serve_at(PATH, authority.clone())
        .unwrap()
        .name(AUTHORITY)
        .unwrap()
        .build()
        .await
        .unwrap();
    let bus = connect().build().await.unwrap();
    let action = "org.nidara.ai.allow-mcp";
    assert!(verify(&bus, action).await.unwrap());
    assert!(!verify(&bus, "implicit").await.unwrap());
    assert!(!verify(&bus, "deny").await.unwrap());
    assert_eq!(
        *authority.calls.lock().unwrap(),
        [
            (action.into(), 0),
            (action.into(), 1),
            ("implicit".into(), 0),
            ("deny".into(), 0),
            ("deny".into(), 1)
        ]
    );
    assert!(
        !timeout(BUS_LIMIT, wait(&bus, "wait", authority.asked.notified()))
            .await
            .unwrap()
    );
    assert!(server.release_name(AUTHORITY).await.unwrap());
    assert!(verify(&bus, action).await.is_err());
}
