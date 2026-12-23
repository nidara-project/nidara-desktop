// SPDX-License-Identifier: GPL-3.0-or-later
//! Rust-session-only Network1. Never enable `--network` in the daily TS session:
//! the TS shell already owns a secret agent for that user's NetworkManager.
mod agent;
mod ip;
mod keyring;
mod nm;
mod storage;
use nm::{Nm, owned, text};
use std::{collections::HashMap, sync::Arc, time::Duration};
use tokio::sync::Mutex;
use zbus::{
    Connection,
    message::Header,
    zvariant::{OwnedObjectPath as Path, OwnedValue, Value},
};
const NAME: &str = "org.nidara.Network";
const PATH: &str = "/org/nidara/Network";
const IFACE: &str = "org.nidara.Network1";
type Settings = HashMap<String, HashMap<String, OwnedValue>>;
#[derive(Debug, zbus::DBusError)]
#[zbus(prefix = "org.nidara.Network1.Error")]
pub enum Error {
    #[zbus(error)]
    ZBus(zbus::Error),
    Unavailable(String),
    Invalid(String),
    NeedsProfile(String),
    NeedsSecrets(String),
    Incomplete(String),
    Conflict(String),
    Unsupported(String),
    Denied(String),
    Cancelled(String),
    Failed(String),
}
impl From<zbus::fdo::Error> for Error {
    fn from(e: zbus::fdo::Error) -> Self {
        Self::Failed(e.to_string())
    }
}
struct Announced {
    epoch: u64,
    revision: u64,
    json: String,
    owner: String,
}
#[derive(Clone)]
struct Network {
    system: Connection,
    session: Connection,
    state: Arc<Mutex<Announced>>,
    agent: agent::Agent,
    read_only: bool,
    operations: Arc<Mutex<()>>,
}
impl Network {
    async fn nm(&self, write: bool) -> Result<Nm, Error> {
        if write && self.read_only {
            return Err(Error::Denied("read-only network service".into()));
        }
        Nm::current(&self.system).await
    }
    async fn refresh(&self) -> Result<(), Error> {
        let nm = self.nm(false).await.ok();
        let owner = nm.as_ref().map(|n| n.owner.clone()).unwrap_or_default();
        let mut state = self.state.lock().await;
        if state.owner != owner {
            self.agent.withdraw("nm-restarted").await;
            state.owner = owner.clone();
            // Clear old objects before publishing the replacement owner's snapshot.
            let empty = empty();
            if state.json != empty {
                state.revision += 1;
                state.json = empty;
                self.session
                    .emit_signal(
                        None::<&str>,
                        PATH,
                        IFACE,
                        "Updated",
                        &(state.epoch, state.revision, &state.json),
                    )
                    .await?;
            }
        }
        drop(state);
        let json = match nm {
            Some(ref nm) => nm.snapshot().await?.to_string(),
            None => empty(),
        };
        // Do not publish a snapshot assembled across a NetworkManager restart.
        let current = self
            .nm(false)
            .await
            .ok()
            .map(|n| n.owner)
            .unwrap_or_default();
        if owner != current {
            return Ok(());
        }
        let mut state = self.state.lock().await;
        if state.json != json {
            state.revision += 1;
            state.json = json;
            self.session
                .emit_signal(
                    None::<&str>,
                    PATH,
                    IFACE,
                    "Updated",
                    &(state.epoch, state.revision, &state.json),
                )
                .await?;
        }
        Ok(())
    }
    async fn activation_result(&self, result: Result<(), Error>, uuid: &str) -> Result<(), Error> {
        if result.is_err() && self.agent.take_cancel(uuid).await {
            return Err(Error::Cancelled("cancelled by the user".into()));
        }
        result
    }
    async fn cleanup_new_profile(&self, nm: &Nm, profile: &Path, uuid: &str) {
        if nm
            .call::<()>(profile, nm::PROFILE, "Delete", &())
            .await
            .is_err()
        {
            eprintln!("[network] could not remove failed new profile");
            return;
        }
        if uuid.is_empty() || self.agent.delete_profile_secrets(uuid).await.is_err() {
            eprintln!("[network] could not remove failed new profile's secrets");
        }
    }
    fn new_profile_activation(
        &self,
        nm: &Nm,
        settings: &mut Settings,
        token: Option<String>,
    ) -> Result<Option<crate::prompt_activation::Operation>, Error> {
        let mut uuid = text(settings.get("connection"), "uuid");
        if uuid.is_empty() {
            if token.is_none() {
                return Ok(None);
            }
            uuid = glib::uuid_string_random().into();
            settings
                .entry("connection".into())
                .or_default()
                .insert("uuid".into(), owned(uuid.as_str()));
        }
        self.activation(nm, &uuid, token).map(Some)
    }

    fn activation(
        &self,
        nm: &Nm,
        uuid: &str,
        token: Option<String>,
    ) -> Result<crate::prompt_activation::Operation, Error> {
        self.agent
            .activation
            .bind(&nm.owner, uuid, token)
            .ok_or_else(|| Error::Conflict("profile activation in progress".into()))
    }

    async fn connect_inner(
        &self,
        device: Path,
        ap: Path,
        uuid: String,
        mode: String,
        all_users: bool,
        token: Option<String>,
    ) -> Result<Path, Error> {
        let mode = storage::Mode::parse(&mode)?;
        let nm = self.nm(true).await?;
        if !uuid.is_empty() {
            return self.activate_inner(&nm, &uuid, &device, token).await;
        }
        if ap.as_str() == "/" {
            return Err(Error::NeedsProfile(
                "a hidden network needs a saved profile".into(),
            ));
        }
        let aps: Vec<Path> = nm
            .call(&device, nm::WIFI, "GetAllAccessPoints", &())
            .await?;
        if !aps.contains(&ap) {
            return Err(Error::Invalid("AP does not belong to this device".into()));
        }
        let p = nm
            .props(&ap, "org.freedesktop.NetworkManager.AccessPoint")
            .await?;
        let ssid = nm::bytes(Some(&p), "Ssid");
        let flags = nm::number(Some(&p), "WpaFlags") | nm::number(Some(&p), "RsnFlags");
        let enterprise = flags & 0x200 != 0;
        let mut profiles = nm.profiles().await?;
        profiles
            .sort_by_key(|(_, s)| std::cmp::Reverse(nm::number(s.get("connection"), "timestamp")));
        // Keep security domains separate: an open/enterprise BSS with the same SSID
        // must not steal the saved personal profile.
        let secured = nm::number(Some(&p), "Flags") & 1 != 0 || flags != 0;
        if let Some((path, saved)) = profiles.iter().find(|(_, s)| {
            text(s.get("connection"), "type") == "802-11-wireless"
                && nm::bytes(s.get("802-11-wireless"), "ssid") == ssid
                && s.contains_key("802-11-wireless-security") == secured
                && s.contains_key("802-1x") == enterprise
        }) {
            let uuid = text(saved.get("connection"), "uuid");
            let _activation = self.activation(&nm, &uuid, token)?;
            let a = nm.activate(path, &device, &ap).await?;
            self.activation_result(nm.wait_active(&a).await, &uuid)
                .await?;
            return Ok(a);
        }
        if enterprise {
            return Err(Error::NeedsProfile(
                "enterprise Wi-Fi needs a configured profile".into(),
            ));
        }
        let mut settings = Settings::new();
        if secured {
            let key_mgmt = if flags & 0x400 != 0 {
                "sae"
            } else if flags & 0x800 != 0 {
                "owe"
            } else if flags != 0 {
                "wpa-psk"
            } else {
                "none"
            };
            let mut sec = nm::Props::from([("key-mgmt".into(), owned(key_mgmt))]);
            if key_mgmt == "none" {
                sec.insert("wep-key-flags".into(), mode.flags().into());
            } else if key_mgmt != "owe" {
                sec.insert("psk-flags".into(), mode.flags().into());
            }
            settings.insert("802-11-wireless-security".into(), sec);
        }
        storage::permissions(&mut settings, all_users)?;
        let _activation = self.new_profile_activation(&nm, &mut settings, token)?;
        let (profile, active): (Path, Path) = nm
            .call(
                nm::ROOT,
                nm::NAME,
                "AddAndActivateConnection",
                &(settings, &device, &ap),
            )
            .await?;
        let uuid = nm
            .call::<Settings>(&profile, nm::PROFILE, "GetSettings", &())
            .await
            .ok()
            .map(|s| text(s.get("connection"), "uuid"))
            .unwrap_or_default();
        let result = self
            .activation_result(nm.wait_active(&active).await, &uuid)
            .await;
        if result.is_err() {
            self.cleanup_new_profile(&nm, &profile, &uuid).await;
        }
        result?;
        Ok(active)
    }
    /// The renderer can supply a configured enterprise profile, as libnma does in TS.
    /// A missing enterprise/hidden profile is never guessed from an SSID.
    async fn connect_profile_inner(
        &self,
        device: Path,
        ap: Path,
        mut settings: Settings,
        token: Option<String>,
    ) -> Result<Path, Error> {
        storage::validate(&settings)?;
        let nm = self.nm(true).await?;
        if text(settings.get("connection"), "type") != "802-11-wireless" {
            return Err(Error::Invalid("expected a Wi-Fi profile".into()));
        }
        if nm::bytes(settings.get("802-11-wireless"), "ssid").is_empty() {
            return Err(Error::Invalid("missing SSID".into()));
        }
        if ap.as_str() != "/" {
            let aps: Vec<Path> = nm
                .call(&device, nm::WIFI, "GetAllAccessPoints", &())
                .await?;
            if !aps.contains(&ap) {
                return Err(Error::Invalid("AP does not belong to device".into()));
            }
        }
        let _activation = self.new_profile_activation(&nm, &mut settings, token)?;
        let (profile, active): (Path, Path) = nm
            .call(
                nm::ROOT,
                nm::NAME,
                "AddAndActivateConnection",
                &(&settings, &device, &ap),
            )
            .await?;
        let mut merged: Settings = nm.call(&profile, nm::PROFILE, "GetSettings", &()).await?;
        let uuid = text(merged.get("connection"), "uuid");
        let result = self
            .activation_result(nm.wait_active(&active).await, &uuid)
            .await;
        if result.is_err() {
            self.cleanup_new_profile(&nm, &profile, &uuid).await;
        } else {
            let canonical = merged.get("connection").cloned();
            for (name, keys) in settings {
                merged.entry(name).or_default().extend(keys);
            }
            if let Some(canonical) = canonical {
                merged.insert("connection".into(), canonical);
            }
            self.agent.save_profile_secrets(merged);
        }
        result?;
        Ok(active)
    }
    async fn activate_inner(
        &self,
        nm: &Nm,
        uuid: &str,
        device: &Path,
        token: Option<String>,
    ) -> Result<Path, Error> {
        let (p, _) = nm.profile(uuid).await?;
        let _activation = self.activation(nm, uuid, token)?;
        let a = nm.activate(&p, device, &nm::root_path()).await?;
        self.activation_result(nm.wait_active(&a).await, uuid)
            .await?;
        Ok(a)
    }
}
fn empty() -> String {
    serde_json::json!({"schemaVersion":1,"available":false,"devices":[],"profiles":[],"active":[],"wirelessEnabled":false,"wirelessHardwareEnabled":false,"state":0,"connectivity":0}).to_string()
}
#[zbus::interface(name = "org.nidara.Network1")]
impl Network {
    async fn snapshot(&self) -> (u64, u64, String) {
        let s = self.state.lock().await;
        (s.epoch, s.revision, s.json.clone())
    }
    async fn set_wifi_enabled(&self, enabled: bool) -> Result<(), Error> {
        let _op = self.operations.lock().await;
        self.nm(true)
            .await?
            .set(nm::ROOT, nm::NAME, "WirelessEnabled", Value::from(enabled))
            .await
    }
    async fn scan(&self, device: Path) -> Result<(), Error> {
        let options = nm::Props::new();
        self.nm(true)
            .await?
            .call(&device, nm::WIFI, "RequestScan", &(options,))
            .await
    }
    async fn connect_default(&self, device: Path, ap: Path, uuid: String) -> Result<Path, Error> {
        self.connect_inner(device, ap, uuid, "user".into(), true, None)
            .await
    }
    async fn connect_default_with_activation(
        &self,
        device: Path,
        ap: Path,
        uuid: String,
        token: String,
    ) -> Result<Path, Error> {
        self.connect_inner(device, ap, uuid, "user".into(), true, Some(token))
            .await
    }
    async fn connect(
        &self,
        device: Path,
        ap: Path,
        uuid: String,
        mode: String,
        all_users: bool,
    ) -> Result<Path, Error> {
        self.connect_inner(device, ap, uuid, mode, all_users, None)
            .await
    }
    async fn connect_profile(
        &self,
        device: Path,
        ap: Path,
        settings: Settings,
    ) -> Result<Path, Error> {
        self.connect_profile_inner(device, ap, settings, None).await
    }
    async fn connect_profile_with_activation(
        &self,
        device: Path,
        ap: Path,
        settings: Settings,
        token: String,
    ) -> Result<Path, Error> {
        self.connect_profile_inner(device, ap, settings, Some(token))
            .await
    }
    async fn disconnect(&self, device: Path) -> Result<(), Error> {
        self.nm(true)
            .await?
            .call(&device, nm::DEVICE, "Disconnect", &())
            .await
    }
    async fn activate(&self, uuid: String, device: Path) -> Result<Path, Error> {
        let nm = self.nm(true).await?;
        self.activate_inner(&nm, &uuid, &device, None).await
    }
    async fn activate_with_activation(
        &self,
        uuid: String,
        device: Path,
        token: String,
    ) -> Result<Path, Error> {
        let nm = self.nm(true).await?;
        self.activate_inner(&nm, &uuid, &device, Some(token)).await
    }
    async fn deactivate(&self, active: Path) -> Result<(), Error> {
        self.nm(true)
            .await?
            .call(nm::ROOT, nm::NAME, "DeactivateConnection", &(active,))
            .await
    }
    async fn forget(&self, uuid: String) -> Result<(), Error> {
        let _op = self.operations.lock().await;
        let nm = self.nm(true).await?;
        let (p, _) = nm.profile(&uuid).await?;
        nm.call(&p, nm::PROFILE, "Delete", &()).await
    }
    async fn set_wired_enabled(&self, device: Path, enabled: bool) -> Result<(), Error> {
        let op = self.operations.lock().await;
        let nm = self.nm(true).await?;
        let active = nm.wired_switch(&device, enabled).await?;
        drop(op); // A later off/disconnect must not wait for activation or a password.
        if let Some(active) = active {
            nm.wait_active(&active).await?;
        }
        Ok(())
    }
    async fn set_secret_storage(
        &self,
        uuid: String,
        mode: String,
        all_users: bool,
    ) -> Result<(), Error> {
        let _op = self.operations.lock().await;
        storage::change(
            &self.nm(true).await?,
            &self.agent,
            &uuid,
            &mode,
            all_users,
            &Settings::new(),
        )
        .await
    }
    async fn set_secret_storage_with_secrets(
        &self,
        uuid: String,
        mode: String,
        all_users: bool,
        values: Settings,
    ) -> Result<(), Error> {
        let _op = self.operations.lock().await;
        storage::change(
            &self.nm(true).await?,
            &self.agent,
            &uuid,
            &mode,
            all_users,
            &values,
        )
        .await
    }
    async fn reconcile_secret_storage(&self, uuid: String) -> Result<(), Error> {
        let _op = self.operations.lock().await;
        storage::reconcile(&self.nm(true).await?, &self.agent, &uuid).await
    }
    async fn get_ip(&self, uuid: String) -> Result<String, Error> {
        let nm = self.nm(false).await?;
        let s = if uuid.is_empty() {
            Settings::new()
        } else {
            nm.profile(&uuid).await?.1
        };
        serde_json::to_string(&ip::read(&s))
            .map_err(|_| Error::Failed("IP serialization failed".into()))
    }
    async fn apply_ip(&self, uuid: String, device: Path, form: String) -> Result<(), Error> {
        let _op = self.operations.lock().await;
        let form =
            serde_json::from_str(&form).map_err(|_| Error::Invalid("invalid IP form".into()))?;
        let nm = self.nm(true).await?;
        if !uuid.is_empty() {
            let (_, profile) = nm.profile(&uuid).await?;
            if text(profile.get("connection"), "type") == "802-11-wireless" {
                storage::reconcile(&nm, &self.agent, &uuid).await?;
            }
        }
        let active = ip::apply(&nm, &uuid, &device, form).await?;
        drop(_op);
        if let Some(active) = active {
            self.activation_result(nm.wait_active(&active).await, &uuid)
                .await?;
        }
        Ok(())
    }
    async fn renew(&self, device: Path) -> Result<(), Error> {
        let nm = self.nm(true).await?;
        let p = nm.props(&device, nm::DEVICE).await?;
        let active = text(Some(&p), "ActiveConnection");
        if active.is_empty() || active == "/" {
            return Ok(());
        }
        let p = nm.props(&active, nm::ACTIVE).await?;
        self.activate_inner(&nm, &text(Some(&p), "Uuid"), &device, None)
            .await?;
        Ok(())
    }
    async fn register_secrets_ui(&self, #[zbus(header)] header: Header<'_>) -> Result<(), Error> {
        self.nm(true).await?;
        self.agent.register_ui(&header).await
    }
    async fn submit_secrets(
        &self,
        id: u64,
        values: Settings,
        #[zbus(header)] header: Header<'_>,
    ) -> Result<(), Error> {
        self.nm(true).await?;
        self.agent.submit(&header, id, Some(values)).await
    }
    async fn cancel_secrets(
        &self,
        id: u64,
        #[zbus(header)] header: Header<'_>,
    ) -> Result<(), Error> {
        self.nm(true).await?;
        self.agent.submit(&header, id, None).await
    }
    async fn take_user_cancel(&self, uuid: String) -> bool {
        self.agent.take_cancel(&uuid).await
    }
    #[zbus(signal)]
    async fn updated(
        emitter: &zbus::object_server::SignalEmitter<'_>,
        epoch: u64,
        revision: u64,
        json: &str,
    ) -> zbus::Result<()>;
    #[zbus(signal)]
    async fn secrets_requested(
        emitter: &zbus::object_server::SignalEmitter<'_>,
        id: u64,
        metadata: &str,
    ) -> zbus::Result<()>;
    #[zbus(signal)]
    async fn secrets_closed(
        emitter: &zbus::object_server::SignalEmitter<'_>,
        id: u64,
        reason: &str,
    ) -> zbus::Result<()>;
}
pub async fn serve(
    session: &Connection,
    read_only: bool,
) -> Result<(), Box<dyn std::error::Error>> {
    // Do not queue or replace another network service. The Rust session enables this
    // by default; private harnesses select only the services they intend to exercise.
    session
        .request_name_with_flags(NAME, zbus::fdo::RequestNameFlags::DoNotQueue.into())
        .await?;
    let system = Connection::system().await?;
    let agent = agent::Agent::new(system.clone(), session.clone());
    let network = Network {
        system: system.clone(),
        session: session.clone(),
        state: Arc::new(Mutex::new(Announced {
            epoch: std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)?
                .as_micros() as u64,
            revision: 0,
            json: empty(),
            owner: String::new(),
        })),
        agent: agent.clone(),
        read_only,
        operations: Arc::new(Mutex::new(())),
    };
    session.object_server().at(PATH, network.clone()).await?;
    if !read_only {
        system
            .object_server()
            .at(agent::PATH_NM, agent.clone())
            .await?;
    }
    // Subscribe before the initial snapshot. NM's own signals, its owner changing and a
    // lost session client wake this loop (#1054). A slow reconciliation covers a lost
    // signal; agent registration retries every RETRY only while it is failing.
    let rule = zbus::MatchRule::builder()
        .msg_type(zbus::message::Type::Signal)
        .path_namespace(nm::ROOT)?
        .build();
    let mut stream = zbus::MessageStream::for_match_rule(rule, &system, Some(256)).await?;
    let mut owners = zbus::fdo::DBusProxy::new(&system)
        .await?
        .receive_name_owner_changed_with_args(&[(0, nm::NAME)])
        .await?;
    let mut clients = zbus::fdo::DBusProxy::new(session)
        .await?
        .receive_name_owner_changed()
        .await?;
    tokio::spawn(async move {
        use futures_util::StreamExt;
        const RECONCILE: Duration = Duration::from_secs(30);
        const RETRY: Duration = Duration::from_secs(2);
        let mut registered = String::new();
        let mut wait = Duration::ZERO;
        loop {
            tokio::select! {
                _ = tokio::time::sleep(wait) => {},
                msg = stream.next() => {
                    if msg.is_none() {
                        let _ = network.refresh().await;
                        agent.withdraw("bus-disconnected").await;
                        break;
                    }
                    tokio::time::sleep(Duration::from_millis(30)).await;
                }
                m = owners.next() => {
                    let Some(m) = m else { break };
                    // Gone, even if it is back by the time it is looked at: what comes back
                    // knows no agent, whatever its name.
                    if m.args().is_ok_and(|a| a.new_owner().is_none()) {
                        registered.clear();
                    }
                }
                m = clients.next() => {
                    let Some(m) = m else { break };
                    // Only a lost client matters, and only to the UI check.
                    if m.args().is_ok_and(|a| a.new_owner().is_none()) {
                        agent.check_ui().await;
                    }
                    continue;
                }
            }
            wait = RECONCILE;
            agent.check_ui().await;
            if let Ok(nm) = Nm::current(&system).await {
                if !read_only && registered != nm.owner {
                    let result = nm
                        .call::<()>(
                            &format!("{}/AgentManager", nm::ROOT),
                            "org.freedesktop.NetworkManager.AgentManager",
                            "RegisterWithCapabilities",
                            &(agent::ID, 0u32),
                        )
                        .await;
                    if result.is_ok() {
                        registered = nm.owner;
                    } else {
                        wait = RETRY;
                    }
                }
            } else {
                registered.clear();
            }
            if let Err(e) = network.refresh().await {
                wait = RETRY;
                eprintln!("[network] snapshot unavailable ({e}); retrying");
            }
        }
    });
    Ok(())
}
