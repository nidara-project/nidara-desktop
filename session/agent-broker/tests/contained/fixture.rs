// SPDX-License-Identifier: GPL-3.0-or-later
//! Fake Config1 and H1 live on private sockets. Real operating-system limits,
//! pipes, process trees, and the same executable a task host would run.
use nidara_hyalo_ipc::{Event, Reply, Request, Response, StampedRef, client::line};
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    fs,
    os::{
        fd::{AsRawFd, FromRawFd, OwnedFd},
        unix::{fs::DirBuilderExt, net::UnixStream as Socket},
    },
    path::PathBuf,
    process::Stdio,
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
    net::{
        UnixListener, UnixStream,
        unix::{OwnedReadHalf, OwnedWriteHalf},
    },
    process::{Child, Command},
    task::JoinHandle,
    time::timeout,
};
use zbus::{Connection, zvariant::OwnedValue};

const CONFIG: &str = "org.nidara.Config";
const PATH: &str = "/org/nidara/Config";
const USE: &str = "ai.allowComputerUse";
const CONTROL: &str = "ai.allowComputerControl";
const LIMIT: Duration = Duration::from_secs(5);

struct Config(u8);
#[zbus::interface(name = "org.nidara.Config1")]
impl Config {
    fn get(&self, keys: Vec<String>) -> HashMap<String, OwnedValue> {
        keys.into_iter()
            .filter_map(|k| {
                let on = match k.as_str() {
                    USE if self.0 != 0 => true,
                    CONTROL => self.0 == 2,
                    _ => return None,
                };
                Some((k, OwnedValue::from(on)))
            })
            .collect()
    }
}

fn event(serial: u64, event: Event) -> Vec<u8> {
    line(&StampedRef {
        epoch: 31,
        serial,
        time_us: 1,
        event: &event,
    })
    .unwrap()
}

async fn snapshot(listener: &UnixListener) -> UnixStream {
    let (mut stream, _) = listener.accept().await.unwrap();
    let mut request = String::new();
    BufReader::new(&mut stream)
        .read_line(&mut request)
        .await
        .unwrap();
    assert!(matches!(
        serde_json::from_str::<Request>(&request),
        Ok(Request::EventStream { snapshot: true })
    ));
    let mut wire = line(&Reply::Ok(Response::Handled)).unwrap();
    wire.extend(event(
        0,
        Event::Snapshot {
            windows: vec![],
            workspaces: vec![],
            focus: None,
            locked: false,
            idle: false,
            idle_since_us: 0,
            session_active: true,
            sleeping: false,
        },
    ));
    stream.write_all(&wire).await.unwrap();
    stream
}

pub struct Fixture {
    dir: PathBuf,
    bus: Child,
    config: Connection,
    session: UnixStream,
    barriers: JoinHandle<()>,
    broker: Child,
    reader: BufReader<OwnedReadHalf>,
    writer: OwnedWriteHalf,
}

impl Fixture {
    pub async fn start(offers: Vec<Value>, policy: u8, lifetime_ms: u64) -> Self {
        Self::task(json!({"offers":offers}), policy, lifetime_ms).await
    }

    /// A worker that may ask for one action by name.
    pub async fn proposing(declared: &Value, policy: u8) -> Self {
        Self::task(json!({"proposals":[declared]}), policy, 15000).await
    }

    async fn task(mut task: Value, policy: u8, lifetime_ms: u64) -> Self {
        task["agent"] = json!(41);
        task["task"] = json!(63);
        task["lifetime_ms"] = json!(lifetime_ms);
        task["program"] = json!(std::env::current_exe().unwrap());
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("nk-{}-{nonce}", std::process::id()));
        fs::DirBuilder::new().mode(0o700).create(&dir).unwrap();
        let h1 = dir.join("h1");
        let listener = UnixListener::bind(&h1).unwrap();
        let mut bus = Command::new("/usr/bin/dbus-daemon")
            .env_clear()
            .args(["--session", "--nofork", "--nopidfile", "--print-address=1"])
            .arg(format!("--address=unix:path={}", dir.join("bus").display()))
            .stdout(Stdio::piped())
            .kill_on_drop(true)
            .spawn()
            .unwrap();
        let mut address = String::new();
        BufReader::new(bus.stdout.take().unwrap())
            .read_line(&mut address)
            .await
            .unwrap();
        let address = address.trim();
        let config = zbus::connection::Builder::address(address)
            .unwrap()
            .serve_at(PATH, Config(policy))
            .unwrap()
            .name(CONFIG)
            .unwrap()
            .build()
            .await
            .unwrap();

        let (host, control) = Socket::pair().unwrap();
        host.set_nonblocking(true).unwrap();
        let (read, mut writer) = UnixStream::from_std(host).unwrap().into_split();
        let broker = Command::new(env!("CARGO_BIN_EXE_nidara-agent-broker"))
            .env_clear()
            .env("DBUS_SESSION_BUS_ADDRESS", address)
            .env("HYALO_SOCKET", &h1)
            .env("HOME", &dir)
            .env("TEST_SECRET", "PRIVATE_ENV")
            .stdin(Stdio::from(OwnedFd::from(control)))
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .kill_on_drop(true)
            .spawn()
            .unwrap();
        writer.write_all(&line(&task).unwrap()).await.unwrap();
        let session = timeout(LIMIT, snapshot(&listener))
            .await
            .expect("initial subscription");
        let barriers = tokio::spawn(async move {
            loop {
                drop(snapshot(&listener).await);
            }
        });
        Self {
            dir,
            bus,
            config,
            session,
            barriers,
            broker,
            reader: BufReader::new(read),
            writer,
        }
    }

    async fn log(&mut self) -> String {
        let mut log = String::new();
        self.broker
            .stderr
            .take()
            .unwrap()
            .read_to_string(&mut log)
            .await
            .unwrap();
        log
    }

    pub async fn next(&mut self, kind: &str, expected: &Value) -> Value {
        let message = self.message(kind).await;
        assert_eq!(&message["offer"], expected);
        message
    }

    /// What the worker proposed reaches the host whole, and this offer answers it.
    pub async fn offered(&mut self, action: &str, value: &str, offer: &Value) {
        let asked = self.message("propose").await;
        assert_eq!(asked["action"], action);
        assert_eq!(asked["values"], json!([value]));
        self.send(json!({"type":"offered", "serial":asked["serial"], "offer":offer}))
            .await;
    }

    pub async fn message(&mut self, kind: &str) -> Value {
        let mut item = String::new();
        let size = timeout(LIMIT, self.reader.read_line(&mut item))
            .await
            .unwrap()
            .unwrap();
        if size == 0 {
            panic!("expected {kind}, broker exited: {}", self.log().await);
        }
        let message: Value = serde_json::from_str(&item).unwrap();
        assert_eq!(message["type"], kind);
        message
    }

    pub async fn send(&mut self, message: Value) {
        self.writer
            .write_all(&line(&message).unwrap())
            .await
            .unwrap();
    }

    pub async fn choose(&mut self, offer: &Value, decision: &str) {
        let prompt = self.next("prompt", offer).await;
        self.send(json!({"type":"choice", "serial":prompt["serial"],
            "observed":offer["target"], "decision":decision}))
            .await;
    }

    pub async fn apply(&mut self, offer: &Value, outcome: &str, text: Option<&str>) {
        let apply = self.next("apply", offer).await;
        self.send(
            json!({"type":"applied","serial":apply["serial"], "outcome":outcome,"text":text}),
        )
        .await;
    }

    pub async fn revoke(&mut self, reason: &str) {
        match reason {
            "host" => self.send(json!({"type":"revoke"})).await,
            "owner" => self.writer.shutdown().await.unwrap(),
            "policy" => {
                let changed = HashMap::from([(USE, OwnedValue::from(false))]);
                self.config
                    .emit_signal(
                        None::<&str>,
                        PATH,
                        "org.nidara.Config1",
                        "Changed",
                        &changed,
                    )
                    .await
                    .unwrap();
            }
            "daemon" => assert!(self.config.release_name(CONFIG).await.unwrap()),
            "hyalo" => self.session.shutdown().await.unwrap(),
            "lock" => {
                let mut wire = event(1, Event::LockChanged { locked: true });
                wire.extend(event(2, Event::LockChanged { locked: false }));
                self.session.write_all(&wire).await.unwrap();
            }
            "expiry" => (),
            _ => unreachable!(),
        }
    }

    pub fn children(&self) -> Vec<OwnedFd> {
        let mut children = vec![];
        descendants(self.broker.id().unwrap(), &mut children);
        children
    }

    pub fn small_audit_pipe(&self) {
        let fd = self.broker.stderr.as_ref().unwrap().as_raw_fd();
        // SAFETY: this private pipe is owned by the test and its broker.
        assert_eq!(unsafe { libc::fcntl(fd, libc::F_SETPIPE_SZ, 4096) }, 4096);
    }

    pub async fn crash_broker(mut self) {
        self.broker.kill().await.unwrap();
        self.bus.kill().await.unwrap();
    }

    pub async fn finish(mut self, success: bool) -> String {
        let log = timeout(LIMIT, self.log()).await.expect("audit stayed open");
        let status = timeout(LIMIT, self.broker.wait())
            .await
            .expect("broker stayed alive")
            .unwrap();
        assert_eq!(status.success(), success, "unexpected {status}: {log}");
        let mut remainder = Vec::new();
        self.reader.read_to_end(&mut remainder).await.unwrap();
        assert!(remainder.is_empty(), "unexpected host call");
        for marker in ["PRIVATE_", "inbox.test", "outside.test", "/home/"] {
            assert!(!log.contains(marker), "sensitive audit");
        }
        assert!(log.contains("agent=41 task=63"), "{log}");
        self.barriers.abort();
        self.bus.kill().await.unwrap();
        log
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        self.barriers.abort();
        for name in ["bus", "h1"] {
            let _ = fs::remove_file(self.dir.join(name));
        }
        let _ = fs::remove_dir(&self.dir);
    }
}

// Pin the descendants of *our* broker before revocation, so PID reuse and
// reparenting cannot hide a child that kept running outside the protocol.
fn descendants(pid: u32, result: &mut Vec<OwnedFd>) {
    let listing = fs::read_to_string(format!("/proc/{pid}/task/{pid}/children")).unwrap();
    for child in listing.split_whitespace() {
        let pid = child.parse::<u32>().unwrap();
        // SAFETY: genuine child PID, flags zero, no pointers.
        let fd = unsafe { libc::syscall(libc::SYS_pidfd_open, pid, 0) };
        assert!(fd >= 0);
        // SAFETY: a successful syscall returned an owned descriptor.
        result.push(unsafe { OwnedFd::from_raw_fd(fd as i32) });
        descendants(pid, result);
    }
}

pub fn assert_stopped(children: Vec<OwnedFd>) {
    assert!(
        children.len() >= 5,
        "expected supervisor, namespace init, worker, child and grandchild, saw {}",
        children.len()
    );
    for child in children {
        let mut poll = libc::pollfd {
            fd: child.as_raw_fd(),
            events: libc::POLLIN,
            revents: 0,
        };
        // SAFETY: one valid pidfd and one initialized struct, borrowed until return.
        assert_eq!(
            unsafe { libc::poll(&mut poll, 1, 2000) },
            1,
            "surviving descendant"
        );
        assert_ne!(poll.revents & libc::POLLIN, 0);
    }
}
