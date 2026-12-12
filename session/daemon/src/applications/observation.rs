// SPDX-License-Identifier: GPL-3.0-or-later
//! H1 is the only source of window truth; Applications1 owns presentation identity.
use super::{catalogue::App, store::Handle};
use nidara_hyalo_ipc::{
    Event, Outcome, Request, Response, Stamped, WindowInfo,
    tokio_client::{self, DEADLINE},
};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use tokio::io::BufReader;
use tokio::net::UnixStream;
/// A window as identity reads it: what H1 says of it (nidara-hyalo-ipc `WindowInfo`, read
/// strictly) and what this daemon learned.
#[derive(Clone, Debug, Default)]
pub struct Window {
    pub id: u64,
    pub app_id: String,
    pub initial_app_id: String,
    pub minimized: bool,
    pub visible: bool,
    pub focused: bool,
    pub pid: Option<u32>,
    pub parent: Option<u64>,
    pub xwayland: bool,
    pub steam_app: Option<u32>,
    pub token_app: String,
    pub evidence: super::identity::Evidence,
    pub evidence_ready: bool,
}
impl Window {
    pub fn identity(&self) -> String {
        format!(
            "{:?}",
            (
                self.id,
                &self.app_id,
                &self.initial_app_id,
                self.pid,
                self.parent,
                self.xwayland,
                self.steam_app
            )
        )
    }
}
#[derive(Clone, Default)]
pub struct Index {
    exact: BTreeMap<String, BTreeSet<String>>,
    wmclass: BTreeMap<String, BTreeSet<String>>,
    flatpak: BTreeMap<String, BTreeSet<String>>,
    generations: BTreeMap<String, u64>,
    paths: BTreeMap<String, BTreeSet<String>>,
    snap: BTreeMap<String, BTreeSet<String>>,
    folded: BTreeMap<String, BTreeSet<String>>,
    folded_class: BTreeMap<String, BTreeSet<String>>,
    browsers: BTreeSet<String>,
}
impl Index {
    pub fn new(apps: &BTreeMap<String, App>) -> Self {
        let mut i = Self::default();
        for (id, a) in apps {
            i.generations.insert(id.clone(), a.generation);
            if a.record["MimeTypes"]
                .as_array()
                .is_some_and(|v| v.iter().any(|m| m == "x-scheme-handler/http"))
            {
                i.browsers.insert(id.clone());
            }
            if let Some(path) = a.record["DesktopPath"].as_str() {
                i.paths.entry(path.into()).or_default().insert(id.clone());
            }
            if a.record["Origin"] == "snap" {
                // Exported Snap desktop IDs have <snap>_<app>.desktop form.
                if let Some((name, _)) = id.split_once('_') {
                    i.snap.entry(name.into()).or_default().insert(id.clone());
                }
            }
            for name in [id.as_str(), id.strip_suffix(".desktop").unwrap_or(id)] {
                i.exact.entry(name.into()).or_default().insert(id.clone());
                i.folded
                    .entry(name.to_ascii_lowercase())
                    .or_default()
                    .insert(id.clone());
            }
            for (key, map) in [
                ("StartupWMClass", &mut i.wmclass),
                ("OriginId", &mut i.flatpak),
            ] {
                if let Some(s) = a.record[key].as_str().filter(|s| !s.is_empty())
                    && (key != "OriginId" || a.record["Origin"] == "flatpak")
                {
                    map.entry(s.into()).or_default().insert(id.clone());
                }
            }
            if let Some(s) = a.record["StartupWMClass"]
                .as_str()
                .filter(|s| !s.is_empty())
            {
                i.folded_class
                    .entry(s.to_ascii_lowercase())
                    .or_default()
                    .insert(id.clone());
            }
        }
        i
    }
    fn hits(map: &BTreeMap<String, BTreeSet<String>>, keys: &[String]) -> BTreeSet<String> {
        keys.iter()
            .flat_map(|k| map.get(k).into_iter().flatten().cloned())
            .collect()
    }
    fn names(&self, w: &Window) -> Vec<(BTreeSet<String>, &'static str)> {
        vec![
            (
                Self::hits(&self.exact, std::slice::from_ref(&w.app_id)),
                "exact-app-id",
            ),
            (
                Self::hits(&self.wmclass, std::slice::from_ref(&w.app_id)),
                "startup-wmclass",
            ),
            (
                Self::hits(&self.flatpak, std::slice::from_ref(&w.app_id)),
                "flatpak-name",
            ),
            (
                Self::hits(&self.folded, &[w.app_id.to_ascii_lowercase()]),
                "case-insensitive-app-id",
            ),
            (
                Self::hits(&self.folded_class, &[w.app_id.to_ascii_lowercase()]),
                "case-insensitive-wmclass",
            ),
            (
                Self::hits(&self.exact, std::slice::from_ref(&w.initial_app_id)),
                "initial-app-id",
            ),
            (
                Self::hits(&self.wmclass, std::slice::from_ref(&w.initial_app_id)),
                "initial-startup-wmclass",
            ),
            (
                Self::hits(&self.flatpak, std::slice::from_ref(&w.initial_app_id)),
                "initial-flatpak-name",
            ),
            (
                Self::hits(&self.folded, &[w.initial_app_id.to_ascii_lowercase()]),
                "initial-case-insensitive-app-id",
            ),
            (
                Self::hits(&self.folded_class, &[w.initial_app_id.to_ascii_lowercase()]),
                "initial-case-insensitive-wmclass",
            ),
        ]
    }
    pub fn resolve(&self, w: &Window, epoch: &str) -> Value {
        self.resolution(w, epoch).0
    }
    fn resolution(&self, w: &Window, epoch: &str) -> (Value, BTreeSet<String>) {
        if w.pid.is_some() && !w.evidence_ready && w.token_app.is_empty() {
            return (
                json!({"HyaloEpoch":epoch,"WindowId":w.id,"DesktopId":"","AppGeneration":0_u64,"MatchKind":"pending","CandidateCount":0_u64,"CandidatesComplete":true,"Candidates":[],"Narrowing":[]}),
                BTreeSet::new(),
            );
        }
        let e = &w.evidence;
        let mut sandbox = Self::hits(&self.flatpak, &e.flatpak);
        sandbox.extend(Self::hits(&self.snap, &e.snap));
        if let Some(steam) = w.steam_app {
            sandbox.extend(Self::hits(&self.exact, &[format!("steam_app_{steam}")]));
            sandbox.extend(Self::hits(&self.wmclass, &[format!("steam_app_{steam}")]));
        }
        let names = self.names(w);
        let name_hits = names
            .iter()
            .find(|(s, _)| !s.is_empty())
            .map(|(s, _)| s.clone())
            .unwrap_or_default();
        let mut units = Self::hits(&self.exact, &e.units);
        let scopes = Self::hits(&self.exact, &e.scopes);
        // A foreign Chromium scope naming another app is not launch provenance.
        units.extend(
            scopes
                .into_iter()
                .filter(|id| name_hits.is_empty() || name_hits.contains(id)),
        );
        units.retain(|id| !self.browsers.contains(id) || name_hits.contains(id));
        let token = if self.generations.contains_key(&w.token_app) {
            [w.token_app.clone()].into()
        } else {
            BTreeSet::new()
        };
        let mut choices = vec![
            (token, "activation-token"),
            (sandbox, "sandbox"),
            (Self::hits(&self.paths, &e.packages), "package"),
            (units, "launch-unit"),
        ];
        choices.extend(names);
        let mut candidates: Option<BTreeSet<String>> = None;
        let mut kind = "unknown";
        let mut narrowing = Vec::new();
        for (set, tier) in choices {
            if set.is_empty() {
                continue;
            }
            let next = match &candidates {
                Some(old) => old.intersection(&set).cloned().collect(),
                None => set,
            };
            if next.is_empty() {
                continue;
            }
            narrowing.push(json!({"Tier":tier,"CandidateCount":next.len() as u64}));
            let unique = next.len() == 1;
            candidates = Some(next);
            kind = tier;
            if unique {
                break;
            }
        }
        let set = candidates.as_ref();
        let count = set.map_or(0, BTreeSet::len);
        let id = if count == 1 {
            set.unwrap().first().unwrap().as_str()
        } else {
            ""
        };
        let mut bytes = 0;
        let ids = set
            .into_iter()
            .flatten()
            .take(16)
            .take_while(|id| {
                bytes += id.len();
                bytes <= 8192
            })
            .cloned()
            .collect::<Vec<_>>();
        let result = json!({"HyaloEpoch":epoch,"WindowId":w.id,"DesktopId":id,"AppGeneration":self.generations.get(id).copied().unwrap_or(0),"MatchKind":if count>1{"ambiguous"}else{kind},"CandidateCount":count as u64,"CandidatesComplete":ids.len()==count,"Candidates":ids,"Narrowing":narrowing});
        (result, candidates.unwrap_or_default())
    }
    pub fn id(&self, w: &Window) -> Option<String> {
        let r = self.resolve(w, "");
        r["DesktopId"]
            .as_str()
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
    }
}
#[derive(Default)]
pub struct Model {
    pub live: bool,
    pub epoch: String,
    pub run: u64,
    serial: u64,
    pub time: u64,
    pub windows: BTreeMap<u64, Window>,
    pub focus: Option<u64>,
    fallback: String,
    pub locked: bool,
    pub idle: bool,
    pub session_active: bool,
    pub sleeping: bool,
}
pub struct Effect {
    pub boundary: bool,
    pub force: bool,
    pub idle_cap: bool,
    pub stop: bool,
    pub outcome: Option<(u64, Value)>,
}
/// A launch's outcome as Applications1 reports it: `{"outcome": kind, "window": id}`, and
/// `honoured` for a new window.
fn outcome(o: Outcome) -> Value {
    serde_json::to_value(o).unwrap_or(Value::Null)
}
fn windows(list: Vec<WindowInfo>) -> Result<BTreeMap<u64, Window>, String> {
    if list.len() > 4096 {
        return Err("window budget".into());
    }
    let mut out = BTreeMap::new();
    for w in list {
        let w = Window {
            id: w.id,
            app_id: w.app_id,
            initial_app_id: w.initial_app_id,
            minimized: w.minimized,
            visible: w.visible,
            focused: w.focused,
            // A process id is positive; anything else is no process known.
            pid: w.pid.and_then(|p| u32::try_from(p).ok()).filter(|p| *p > 0),
            parent: w.parent,
            xwayland: w.xwayland,
            steam_app: w.steam_app,
            ..Window::default()
        };
        if w.app_id.len() > 1024 || w.initial_app_id.len() > 1024 || out.insert(w.id, w).is_some() {
            return Err("window identity budget/duplicate".into());
        }
    }
    Ok(out)
}
impl Model {
    pub fn bootstrap(&mut self, v: Stamped) -> Result<(), String> {
        let Event::Snapshot {
            windows: list,
            focus,
            locked,
            idle,
            session_active,
            sleeping,
            ..
        } = v.event
        else {
            return Err("H1 snapshot unavailable".into());
        };
        let run = v.epoch;
        if run == 0 {
            return Err("invalid epoch".into());
        }
        *self = Self {
            live: true,
            epoch: format!("{run}:{}", super::unique()),
            run,
            serial: v.serial,
            time: v.time_us,
            windows: windows(list)?,
            focus,
            fallback: String::new(),
            locked,
            idle,
            session_active,
            sleeping,
        };
        Ok(())
    }
    pub fn event(&mut self, v: Stamped) -> Result<Effect, String> {
        let (run, serial, time) = (v.epoch, v.serial, v.time_us);
        let mut effect = Effect {
            boundary: false,
            force: false,
            idle_cap: false,
            stop: false,
            outcome: None,
        };
        if run != self.run || time < self.time || serial < self.serial {
            return Err("H1 epoch/time/order changed".into());
        }
        if serial == self.serial {
            return Ok(effect);
        }
        if serial != self.serial.checked_add(1).ok_or("serial overflow")? {
            return Err("H1 serial gap".into());
        }
        match v.event {
            Event::Snapshot { .. } => return Err("unexpected snapshot".into()),
            Event::WindowsChanged { windows: list } => {
                let mut ws = windows(list)?;
                for (id, w) in &mut ws {
                    if let Some(old) = self.windows.get(id) {
                        w.token_app = old.token_app.clone();
                        if w.identity() == old.identity() {
                            w.evidence = old.evidence.clone();
                            w.evidence_ready = old.evidence_ready;
                        }
                    }
                }
                let fs = ws
                    .values()
                    .filter(|w| w.focused)
                    .map(|w| w.id)
                    .collect::<Vec<_>>();
                if fs.len() > 1 {
                    return Err("multiple focused windows".into());
                }
                let f = fs.first().copied();
                effect.force = f != self.focus;
                self.windows = ws;
                self.focus = f;
                self.fallback.clear();
                effect.boundary = true;
            }
            Event::FocusTransition { id, app_id } => {
                let app = app_id.unwrap_or_default();
                if app.len() > 1024 {
                    return Err("invalid focus identity".into());
                }
                effect.force = id != self.focus;
                self.focus = id;
                self.fallback = app.clone();
                if let Some(w) = id.and_then(|id| self.windows.get_mut(&id)) {
                    w.visible = true;
                    w.minimized = false;
                    if w.app_id != app {
                        w.evidence = Default::default();
                        w.evidence_ready = false;
                    }
                    w.app_id = app;
                }
                effect.boundary = true;
            }
            Event::LockChanged { locked: b } => {
                effect.force = b != self.locked;
                self.locked = b;
                effect.boundary = effect.force;
                effect.stop = b;
            }
            Event::IdleChanged { idle: b, .. } => {
                effect.force = b != self.idle;
                self.idle = b;
                effect.boundary = effect.force;
                effect.idle_cap = b;
            }
            Event::SessionActiveChanged { active: b } => {
                effect.force = b != self.session_active;
                self.session_active = b;
                effect.boundary = effect.force;
            }
            Event::SleepChanged { sleeping: b } => {
                effect.force = b != self.sleeping;
                self.sleeping = b;
                effect.boundary = effect.force;
                effect.stop = b;
            }
            Event::LaunchOutcome { launch, outcome: o } => {
                effect.outcome = Some((launch, outcome(o)))
            }
            // Every other event, and one from a newer Hyalo, takes its serial and nothing else.
            _ => {}
        }
        self.serial = serial;
        self.time = time;
        Ok(effect)
    }
    pub fn eligible(&self, index: &Index) -> Option<String> {
        if !self.live || self.locked || self.idle || self.sleeping || !self.session_active {
            return None;
        }
        let id = self.focus?;
        if let Some(w) = self.windows.get(&id) {
            if w.minimized || !w.visible {
                return None;
            }
            self.resolve(index, w.id)["DesktopId"]
                .as_str()
                .filter(|s| !s.is_empty())
                .map(str::to_owned)
        } else if !self.fallback.is_empty() {
            index.id(&Window {
                id,
                app_id: self.fallback.clone(),
                ..Window::default()
            })
        } else {
            None
        }
    }
    pub fn resolve(&self, index: &Index, id: u64) -> Value {
        fn walk(m: &Model, index: &Index, id: u64, seen: &mut BTreeSet<u64>) -> Option<Value> {
            if seen.len() >= 32 || !seen.insert(id) {
                return None;
            }
            let w = m.windows.get(&id)?;
            let (mut result, candidates) = index.resolution(w, &m.epoch);
            if result["DesktopId"] == ""
                && result["MatchKind"] != "pending"
                && let Some(parent) = w.parent.and_then(|p| walk(m, index, p, seen))
            {
                let app = parent["DesktopId"].as_str().unwrap_or_default();
                let allowed = candidates.is_empty() || candidates.contains(app);
                if !app.is_empty() && allowed {
                    result["DesktopId"] = json!(app);
                    result["AppGeneration"] = parent["AppGeneration"].clone();
                    result["MatchKind"] = json!("parent");
                    result["Candidates"] = json!([app]);
                    result["CandidateCount"] = json!(1);
                    result["CandidatesComplete"] = json!(true);
                    result["Narrowing"]
                        .as_array_mut()
                        .unwrap()
                        .push(json!({"Tier":"parent","CandidateCount":1_u64}));
                }
            }
            Some(result)
        }
        walk(self, index, id, &mut BTreeSet::new()).unwrap_or(Value::Null)
    }
    pub fn disconnect(&mut self) {
        self.live = false;
        self.epoch.clear();
        self.windows.clear();
        self.focus = None;
        self.fallback.clear();
    }
}
/// The next H1 event, read whole: a line that is not one ends the stream, which reconnects.
async fn event(r: &mut BufReader<UnixStream>) -> Result<Stamped, String> {
    tokio_client::read(r).await.map_err(|e| match e {
        tokio_client::Error::Incomplete => "Hyalo EOF or line budget".into(),
        tokio_client::Error::Malformed(_) => "invalid H1 event".into(),
        e => e.to_string(),
    })
}
pub fn spawn(store: Handle) {
    tokio::spawn(async move {
        let mut delay = 1;
        loop {
            let result = listen(&store).await;
            let _ = store
                .call(move |s| {
                    s.observation_lost(result.err().unwrap_or("Hyalo stream ended".into()));
                    Ok(())
                })
                .await;
            tokio::time::sleep(std::time::Duration::from_secs(delay)).await;
            delay = (delay * 2).min(30);
        }
    });
}
async fn listen(store: &Handle) -> Result<(), String> {
    let mut stream = tokio_client::connect().await.map_err(|e| e.to_string())?;
    tokio_client::send(&mut stream, &[&Request::EventStream { snapshot: true }])
        .await
        .map_err(|_| "Hyalo subscribe failed")?;
    let mut r = BufReader::new(stream);
    let bootstrap = tokio::time::timeout(DEADLINE, async {
        tokio_client::reply(&mut r)
            .await
            .map_err(|_| "Hyalo refused stream")?;
        event(&mut r).await
    })
    .await
    .map_err(|_| "Hyalo snapshot deadline")??;
    store
        .call(move |s| s.observation_start(bootstrap))
        .await
        .map_err(|_| "invalid H1 snapshot/store unavailable")?;
    loop {
        let event = event(&mut r).await?;
        store
            .call(move |s| s.observation_event(event))
            .await
            .map_err(|_| "H1 continuity/store unavailable")?;
    }
}
/// Observe and sample the epoch on ONE request connection, which cannot span a restart.
pub async fn launch(token: &str) -> Result<(u64, u64, Option<Value>), String> {
    tokio::time::timeout(DEADLINE, async {
        let mut s = tokio_client::connect().await.map_err(|e| e.to_string())?;
        let observe = Request::ObserveLaunch {
            token: token.into(),
        };
        tokio_client::send(
            &mut s,
            &[&observe, &Request::EventStream { snapshot: true }],
        )
        .await
        .map_err(|_| "observe launch write")?;
        let mut r = BufReader::new(s);
        let Ok(Response::LaunchObserved { launch, already }) = tokio_client::reply(&mut r).await
        else {
            return Err("launch observation refused".into());
        };
        if tokio_client::reply(&mut r).await.is_err() {
            return Err("launch epoch barrier failed".into());
        }
        let snapshot = event(&mut r).await?;
        if !matches!(snapshot.event, Event::Snapshot { .. }) {
            return Err("launch epoch barrier unavailable".into());
        }
        Ok((snapshot.epoch, launch, already.map(outcome)))
    })
    .await
    .map_err(|_| "launch observation deadline".to_string())?
}
#[cfg(test)]
mod tests {
    use super::*;
    /// An H1 line as Hyalo writes it, read as the stream reads it.
    pub(super) fn h1(v: Value) -> Stamped {
        serde_json::from_value(v).expect("an H1 event")
    }
    pub(super) fn snapshot() -> Value {
        json!({"event":"snapshot","epoch":7,"serial":3,"time_us":100,"windows":[],"workspaces":[],"focus":null,"locked":false,"idle":false,"idle_since_us":0,"session_active":true,"sleeping":false})
    }
    #[test]
    fn gaps_restarts_and_time_reversal_are_not_observation() {
        let mut m = Model::default();
        m.bootstrap(h1(snapshot())).unwrap();
        assert!(
            m.event(h1(
                json!({"event":"anything","epoch":7,"serial":5,"time_us":101})
            ))
            .is_err()
        );
        assert!(
            m.event(h1(
                json!({"event":"anything","epoch":8,"serial":4,"time_us":101})
            ))
            .is_err()
        );
        assert!(
            m.event(h1(
                json!({"event":"anything","epoch":7,"serial":4,"time_us":99})
            ))
            .is_err()
        );
    }
    #[test]
    fn reconnect_has_a_fresh_connection_identity_even_for_same_run() {
        let mut m = Model::default();
        m.bootstrap(h1(snapshot())).unwrap();
        let old = m.epoch.clone();
        m.bootstrap(h1(snapshot())).unwrap();
        assert_ne!(old, m.epoch);
    }
    #[test]
    fn ambiguous_identity_never_becomes_foreground_and_boundaries_gate_it() {
        let mut index = Index::default();
        index.exact.insert("A".into(), ["A.desktop".into()].into());
        let mut m = Model::default();
        let mut v = snapshot();
        v["focus"] = json!(1);
        v["windows"] = json!([{"id":1,"app_id":"A","visible":true,"focused":true}]);
        m.bootstrap(h1(v)).unwrap();
        assert_eq!(m.eligible(&index), Some("A.desktop".into()));
        let mut serial = 4;
        for (event, key) in [
            ("lock_changed", "locked"),
            ("sleep_changed", "sleeping"),
            ("idle_changed", "idle"),
        ] {
            m.event(h1(json!({"event":event,"epoch":7,"serial":serial,"time_us":100+serial,key:true,"since_us":1})))
                .unwrap();
            serial += 1;
            assert_eq!(m.eligible(&index), None);
            m.event(h1(
                json!({"event":event,"epoch":7,"serial":serial,"time_us":100+serial,key:false,"since_us":1}),
            ))
            .unwrap();
            serial += 1;
            assert!(m.eligible(&index).is_some());
        }
        index
            .exact
            .get_mut("A")
            .unwrap()
            .insert("Another.desktop".into());
        let r = index.resolve(m.windows.get(&1).unwrap(), &m.epoch);
        assert_eq!(r["MatchKind"], "ambiguous");
        assert_eq!(m.eligible(&index), None);
    }
    #[test]
    fn ambiguity_diagnostics_are_bounded_without_picking_a_winner() {
        let mut i = Index::default();
        i.exact.insert(
            "Shared".into(),
            (0..100).map(|n| format!("App{n}.desktop")).collect(),
        );
        let r = i.resolve(
            &Window {
                app_id: "Shared".into(),
                ..Window::default()
            },
            "epoch",
        );
        assert_eq!(r["DesktopId"], "");
        assert_eq!(r["CandidateCount"], 100);
        assert_eq!(r["CandidatesComplete"], false);
        assert_eq!(r["Candidates"].as_array().unwrap().len(), 16);
    }
    #[test]
    fn buffered_outcomes_exclude_unknown_private_payloads() {
        let line = |o: Value| {
            let mut v =
                json!({"event":"launch_outcome","epoch":7,"serial":4,"time_us":1,"launch":3});
            v.as_object_mut()
                .unwrap()
                .extend(o.as_object().unwrap().clone());
            v
        };
        let Event::LaunchOutcome { outcome: o, .. } = h1(line(
            json!({"outcome":"activated","window":1,"unknown":"private-token-or-uri"}),
        ))
        .event
        else {
            panic!("not a launch outcome")
        };
        assert_eq!(outcome(o), json!({"outcome":"activated","window":1}));
        assert!(
            serde_json::from_value::<Stamped>(line(json!({"outcome":"made-up","window":1})))
                .is_err()
        );
    }
    #[test]
    fn an_unreadable_window_or_a_known_event_missing_a_field_is_not_observation() {
        // Each of these used to be read field by field; now they fail as a whole line, and the
        // stream reconnects instead of reading a window or a lock state as nothing.
        let mut v = snapshot();
        v["windows"] = json!([{"id":1}, {"app_id":"no id"}]);
        assert!(serde_json::from_value::<Stamped>(v).is_err());
        let mut v = snapshot();
        v.as_object_mut().unwrap().remove("locked");
        assert!(serde_json::from_value::<Stamped>(v).is_err());
        assert!(
            serde_json::from_value::<Stamped>(
                json!({"event":"lock_changed","epoch":7,"serial":4,"time_us":101})
            )
            .is_err()
        );
        let mut m = Model::default();
        let mut v = snapshot();
        v["windows"] = json!([{"id":1}, {"id":1}]);
        assert!(m.bootstrap(h1(v)).is_err(), "a duplicate window");
    }
    #[test]
    fn a_launch_outcome_reads_as_applications1_reports_it() {
        let mut m = Model::default();
        m.bootstrap(h1(snapshot())).unwrap();
        let effect = m
            .event(h1(
                json!({"event":"launch_outcome","epoch":7,"serial":4,"time_us":101,
                "launch":3,"outcome":"window","window":9,"honoured":true}),
            ))
            .unwrap();
        assert_eq!(
            effect.outcome,
            Some((3, json!({"outcome":"window","window":9,"honoured":true})))
        );
        let effect = m
            .event(h1(
                json!({"event":"launch_outcome","epoch":7,"serial":5,"time_us":102,
                "launch":4,"outcome":"expired"}),
            ))
            .unwrap();
        assert_eq!(effect.outcome, Some((4, json!({"outcome":"expired"}))));
    }
}

#[cfg(test)]
mod identity_tests {
    use super::tests::{h1, snapshot};
    use super::*;
    fn app(id: &str, extra: Value) -> App {
        let mut record =
            json!({"DesktopId":id,"DesktopPath":format!("/usr/share/applications/{id}")});
        for (key, value) in extra.as_object().unwrap() {
            record[key] = value.clone();
        }
        App {
            id: id.into(),
            generation: 1,
            digest: String::new(),
            source_hash: String::new(),
            exec_hash: String::new(),
            record,
            executable: String::new(),
            keywords: Vec::new(),
            icon: String::new(),
        }
    }
    fn index() -> Index {
        Index::new(
            &[
                app("chatgpt.desktop", json!({})),
                app(
                    "org.telegram.desktop.desktop",
                    json!({"StartupWMClass":"Telegram"}),
                ),
                app(
                    "org.flat.App.desktop",
                    json!({"Origin":"flatpak","OriginId":"org.flat.App"}),
                ),
                app("snapapp_editor.desktop", json!({"Origin":"snap"})),
                app(
                    "steam-game.desktop",
                    json!({"StartupWMClass":"steam_app_440"}),
                ),
                app(
                    "chromium.desktop",
                    json!({"MimeTypes":["x-scheme-handler/http"]}),
                ),
            ]
            .into_iter()
            .map(|a| (a.id.clone(), a))
            .collect(),
        )
    }
    fn w() -> Window {
        Window {
            id: 1,
            ..Default::default()
        }
    }
    fn check(i: &Index, w: &Window, app: &str, kind: &str) {
        let r = i.resolve(w, "7:fixture");
        assert_eq!(r["DesktopId"], app);
        assert_eq!(r["MatchKind"], kind);
    }
    #[test]
    fn every_tier_has_its_own_positive_and_missing_evidence_control() {
        let i = index();
        let mut win = w();
        win.token_app = "chatgpt.desktop".into();
        check(&i, &win, "chatgpt.desktop", "activation-token");
        win.token_app.clear();
        check(&i, &win, "", "unknown");
        win.evidence.flatpak = vec!["org.flat.App".into()];
        check(&i, &win, "org.flat.App.desktop", "sandbox");
        win.evidence.flatpak.clear();
        check(&i, &win, "", "unknown");
        win.evidence.snap = vec!["snapapp".into()];
        check(&i, &win, "snapapp_editor.desktop", "sandbox");
        win.evidence.snap.clear();
        win.steam_app = Some(440);
        check(&i, &win, "steam-game.desktop", "sandbox");
        win.steam_app = None;
        win.evidence.packages = vec!["/usr/share/applications/chatgpt.desktop".into()];
        check(&i, &win, "chatgpt.desktop", "package");
        win.evidence.packages.clear();
        check(&i, &win, "", "unknown");
        win.evidence.units = vec!["chatgpt".into()];
        check(&i, &win, "chatgpt.desktop", "launch-unit");
        win.evidence.units.clear();
        check(&i, &win, "", "unknown");
        win.app_id = "Chatgpt".into();
        check(&i, &win, "chatgpt.desktop", "case-insensitive-app-id");
        win.app_id = "Telegram".into();
        check(&i, &win, "org.telegram.desktop.desktop", "startup-wmclass");
        win.app_id.clear();
        win.initial_app_id = "chatgpt".into();
        check(&i, &win, "chatgpt.desktop", "initial-app-id");
    }
    #[test]
    fn pid_evidence_is_hydrated_before_lower_tiers_can_choose() {
        let i = index();
        let mut win = w();
        win.pid = Some(42);
        win.app_id = "Chatgpt".into();
        check(&i, &win, "", "pending");
        win.evidence_ready = true;
        check(&i, &win, "chatgpt.desktop", "case-insensitive-app-id");
        win.app_id.clear();
        win.initial_app_id = "Chatgpt".into();
        check(
            &i,
            &win,
            "chatgpt.desktop",
            "initial-case-insensitive-app-id",
        );
    }
    #[test]
    fn ambiguity_narrows_but_conflicting_lower_tiers_never_replace_it() {
        let i = index();
        let mut win = w();
        win.evidence.packages = vec![
            "/usr/share/applications/chatgpt.desktop".into(),
            "/usr/share/applications/steam-game.desktop".into(),
        ];
        win.app_id = "chromium".into();
        check(&i, &win, "", "ambiguous");
        win.app_id = "Chatgpt".into();
        check(&i, &win, "chatgpt.desktop", "case-insensitive-app-id");
        let r = i.resolve(&win, "e");
        assert_eq!(r["Narrowing"][0]["CandidateCount"], 2);
        win.token_app = "steam-game.desktop".into();
        check(&i, &win, "steam-game.desktop", "activation-token");
    }
    #[test]
    fn browser_pwas_and_foreign_scopes_cannot_steal_another_app() {
        let i = index();
        let mut win = w();
        win.app_id = "chrome-abc-Default".into();
        win.evidence.scopes = vec!["chromium".into()];
        check(&i, &win, "", "unknown");
        win.app_id = "Chatgpt".into();
        check(&i, &win, "chatgpt.desktop", "case-insensitive-app-id");
        win.evidence.units = vec!["chatgpt".into()];
        check(&i, &win, "chatgpt.desktop", "launch-unit");
        win.app_id = "chromium".into();
        win.evidence.units.clear();
        check(&i, &win, "chromium.desktop", "launch-unit");
        win.evidence.scopes.clear();
        check(&i, &win, "chromium.desktop", "exact-app-id");
    }
    #[test]
    fn dialogs_inherit_only_unresolved_identity_and_cycles_terminate() {
        let i = index();
        let mut m = Model {
            epoch: "7:e".into(),
            ..Default::default()
        };
        let mut main = w();
        main.app_id = "Chatgpt".into();
        let dialog = Window {
            id: 2,
            parent: Some(1),
            ..Default::default()
        };
        m.windows = [(1, main), (2, dialog)].into();
        assert_eq!(m.resolve(&i, 2)["MatchKind"], "parent");
        assert_eq!(m.resolve(&i, 2)["DesktopId"], "chatgpt.desktop");
        m.windows.get_mut(&2).unwrap().app_id = "chromium".into();
        assert_eq!(m.resolve(&i, 2)["DesktopId"], "chromium.desktop");
        m.windows.get_mut(&2).unwrap().app_id.clear();
        m.windows.get_mut(&1).unwrap().app_id.clear();
        m.windows.get_mut(&1).unwrap().parent = Some(2);
        assert_eq!(m.resolve(&i, 2)["DesktopId"], "");
    }
    #[test]
    fn token_identity_survives_snapshots_but_not_window_close_or_connection_loss() {
        let mut m = Model::default();
        let mut v = snapshot();
        (v["serial"], v["time_us"], v["windows"]) = (json!(1), json!(1), json!([{"id":1}]));
        m.bootstrap(h1(v)).unwrap();
        m.windows.get_mut(&1).unwrap().token_app = "chatgpt.desktop".into();
        m.event(h1(json!({"event":"windows_changed","epoch":7,"serial":2,"time_us":2,"windows":[{"id":1,"app_id":"new-name"}]}))).unwrap();
        assert_eq!(m.resolve(&index(), 1)["MatchKind"], "activation-token");
        m.event(h1(
            json!({"event":"windows_changed","epoch":7,"serial":3,"time_us":3,"windows":[]}),
        ))
        .unwrap();
        m.event(h1(json!({"event":"windows_changed","epoch":7,"serial":4,"time_us":4,"windows":[{"id":1}]}))).unwrap();
        assert_eq!(m.resolve(&index(), 1)["DesktopId"], "");
        m.disconnect();
        assert!(m.windows.is_empty());
    }
}
