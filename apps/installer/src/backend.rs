// SPDX-License-Identifier: GPL-3.0-or-later
//! The only way out of the simulation. The normal build omits the launcher entirely, and
//! the live helper checks the medium and the target again immediately before writing.
use super::installation::{End, PHASES, Status};
use nidara_installer::{Credentials, InstallPlan};
use serde_json::Value;
use std::{
    sync::mpsc::{self, Receiver, TryRecvError},
    time::{Duration, Instant},
};

#[cfg(feature = "live")]
const HELPER: &str = "/usr/share/nidara-installer/offline/install.py";

#[cfg(any(feature = "live", test))]
fn requested(feature: bool, args: &[std::ffi::OsString], dry: bool) -> bool {
    feature && !dry && args.len() == 1 && args[0] == "--live"
}
#[cfg(not(feature = "live"))]
pub fn armed() -> bool {
    false
}

/// Only a build made for the ISO, started by its launcher, on a running Nidara medium.
#[cfg(feature = "live")]
pub fn armed() -> bool {
    use std::path::Path;
    requested(
        true,
        &std::env::args_os().skip(1).collect::<Vec<_>>(),
        std::env::var_os("NIDARA_INSTALLER_DRY_RUN").is_some(),
    ) && Path::new("/run/archiso/bootmnt/nidara/manifest.json").is_file()
        && Path::new(HELPER).is_file()
}

/// One line of the helper's output.
#[derive(Debug, PartialEq)]
#[cfg_attr(not(any(feature = "live", test)), allow(dead_code))]
enum Event {
    Phase(usize),
    Packages(u32, u32),
    Log(String),
    Done,
    Failed,
}
#[cfg(any(feature = "live", test))]
fn parse(line: &str) -> Option<Event> {
    let (key, rest) = line.split_once(' ').unwrap_or((line, ""));
    Some(match key {
        "disk" => Event::Phase(1),
        "base" => Event::Phase(2),
        "desktop" => Event::Phase(3),
        "finish" => Event::Phase(4),
        "packages" => {
            let (n, total) = rest.split_once(' ')?;
            Event::Packages(n.parse().ok()?, total.parse().ok().filter(|n| *n > 0)?)
        }
        "log" => Event::Log(rest.to_owned()),
        "complete" => Event::Done,
        _ => return None,
    })
}

pub struct Job {
    events: Receiver<Event>,
    start: Instant,
    since: Duration,
    status: Status,
    packages: (u32, u32),
    log: Vec<String>,
}
impl Job {
    fn new(events: Receiver<Event>, now: Instant) -> Self {
        let mut job = Self {
            events,
            start: now,
            since: Duration::ZERO,
            status: Status::default(),
            packages: (0, 0),
            log: Vec::new(),
        };
        job.measure();
        job
    }
    pub fn status(&self) -> &Status {
        &self.status
    }
    pub fn running(&self) -> bool {
        self.status.end.is_none()
    }
    /// The package counter runs through both package phases.
    fn measure(&mut self) {
        let (n, total) = self.packages;
        let s = &mut self.status;
        let share = f64::from(n.min(total)) / f64::from(total.max(1));
        s.fraction = match s.phase {
            0 => 0.02,
            1 => 0.06,
            2 | 3 => 0.08 + 0.80 * share,
            _ => 0.90,
        };
        s.count = if matches!(s.phase, 2 | 3) && total > 0 {
            format!("{} de {total} paquetes", n.min(total))
        } else {
            format!("Fase {} de {}", s.phase + 1, PHASES.len())
        };
        if s.end == Some(End::Done) {
            s.fraction = 1.;
        }
    }
    pub fn poll(&mut self, now: Instant) -> bool {
        if !self.running() {
            return false;
        }
        let elapsed = now.saturating_duration_since(self.start);
        loop {
            let event = match self.events.try_recv() {
                Ok(event) => event,
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => Event::Failed,
            };
            match event {
                Event::Phase(i) if i > self.status.phase => {
                    self.since = elapsed;
                    self.status.phase = i;
                }
                Event::Phase(_) => {}
                Event::Packages(n, total) => self.packages = (n, total),
                Event::Log(line) => self.log.push(line),
                Event::Done => self.status.end = Some(End::Done),
                Event::Failed => {
                    // Before the second phase nothing has been written.
                    self.status.end = Some(if self.status.phase == 0 {
                        End::Failed(
                            "No se pudo comprobar el medio de instalación o el disco.",
                            "El disco de destino permanece intacto. Copia el registro para ver el motivo.",
                        )
                    } else {
                        End::Failed(
                            "La instalación se detuvo antes de terminar.",
                            "La preparación del disco ya había comenzado, así que Nidara no arrancará desde él. Copia el registro o vuelve a intentarlo.",
                        )
                    });
                }
            }
            if !self.running() {
                break;
            }
        }
        self.status.elapsed = elapsed;
        self.status.spent[self.status.phase] = elapsed.saturating_sub(self.since);
        self.measure();
        true
    }
    pub fn report(&self) -> String {
        let mut text = self.status.report("Nidara · Instalación");
        for line in &self.log {
            text.push('\n');
            text.push_str(line);
        }
        text
    }
}

pub fn launch(plan: &InstallPlan, config: &Value, creds: Credentials<'_>, now: Instant) -> Job {
    let (tx, rx) = mpsc::channel();
    #[cfg(all(feature = "live", not(test)))]
    if armed() {
        #[derive(serde::Serialize)]
        struct Request<'a> {
            config: &'a Value,
            creds: Credentials<'a>,
            target: &'a nidara_installer::Target,
            layout: &'a str,
            variant: &'a str,
            full_name: &'a str,
        }
        let request = Request {
            config,
            creds,
            target: &plan.target,
            layout: plan.keyboard.layout,
            variant: plan.keyboard.variant,
            full_name: &plan.full_name,
        };
        if let Ok(json) = serde_json::to_string(&request) {
            let input = nk::Secret::from(json);
            let _ = std::thread::Builder::new().spawn(move || {
                let ok = execute(input, &tx).unwrap_or(false);
                let _ = tx.send(if ok { Event::Done } else { Event::Failed });
            });
        }
    }
    #[cfg(any(not(feature = "live"), test))]
    let _ = (tx, plan, config, creds);
    Job::new(rx, now)
}

#[cfg(all(feature = "live", not(test)))]
fn execute(input: nk::Secret, tx: &mpsc::Sender<Event>) -> std::io::Result<bool> {
    use std::{
        io::{BufRead, BufReader, Write},
        process::{Command, Stdio},
    };
    let mut child = Command::new("/usr/bin/sudo")
        .args(["-n", "/usr/bin/python3", "-I", "-B", HELPER])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?;
    let sent = child
        .stdin
        .take()
        .unwrap()
        .write_all(input.as_str().as_bytes())
        .is_ok();
    drop(input);
    let mut completed = false;
    for line in BufReader::new(child.stdout.take().unwrap())
        .lines()
        .map_while(Result::ok)
    {
        match parse(&line) {
            // Success needs the clean exit too.
            Some(Event::Done) => completed = true,
            Some(event) => {
                let _ = tx.send(event);
            }
            None => {}
        }
    }
    Ok(child.wait()?.success() && sent && completed)
}

/// The helper has already unmounted the target when this is offered.
pub fn power(action: &str) {
    #[cfg(all(feature = "live", not(test)))]
    {
        let verb = if action == "restart" {
            "reboot"
        } else {
            "poweroff"
        };
        let _ = std::process::Command::new("/usr/bin/systemctl")
            .arg(verb)
            .spawn();
    }
    #[cfg(any(not(feature = "live"), test))]
    let _ = action;
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_a_single_explicit_request_can_enable_the_live_backend() {
        let args = ["--live".into()];
        assert!(!requested(false, &args, false));
        assert!(!requested(true, &args, true));
        assert!(!requested(true, &[], false));
        assert!(!requested(
            true,
            &["--live".into(), "--dry-run".into()],
            false
        ));
        assert!(!requested(true, &["--dry-run".into()], false));
        assert!(requested(true, &args, false));
    }

    #[test]
    fn events_move_the_job_forward_only() {
        let now = Instant::now();
        let at = |s| now + Duration::from_secs(s);
        let (tx, rx) = mpsc::channel();
        let mut job = Job::new(rx, now);
        let mut last = 0.;
        for (i, line) in [
            "disk",
            "base",
            "packages 300 600",
            "desktop",
            "packages 600 600",
            "finish",
        ]
        .iter()
        .enumerate()
        {
            tx.send(parse(line).unwrap()).unwrap();
            assert!(job.poll(at(1 + i as u64)));
            assert!(job.status().fraction > last || *line == "desktop", "{line}");
            last = job.status().fraction;
        }
        tx.send(Event::Phase(1)).unwrap();
        job.poll(at(8));
        assert_eq!(job.status().phase, 4);
        assert_eq!(job.status().spent[2], Duration::from_secs(1));
        assert!(job.running());
        tx.send(Event::Done).unwrap();
        job.poll(at(9));
        assert_eq!(job.status().end, Some(End::Done));
        assert_eq!(job.status().fraction, 1.);
        assert!(!job.poll(at(10)));
        for noise in ["", "packages", "packages 1", "packages 1 0", "otro"] {
            assert_eq!(parse(noise), None);
        }
    }

    #[test]
    fn a_lost_helper_fails_and_says_whether_the_disk_was_touched() {
        let now = Instant::now();
        for (phase, untouched) in [(None, true), (Some("disk"), false)] {
            let (tx, rx) = mpsc::channel();
            let mut job = Job::new(rx, now);
            if let Some(line) = phase {
                tx.send(parse(line).unwrap()).unwrap();
            }
            tx.send(parse("log motivo de prueba").unwrap()).unwrap();
            drop(tx);
            job.poll(now);
            let Some(End::Failed(_, advice)) = job.status().end else {
                panic!("still running")
            };
            assert_eq!(advice.contains("permanece intacto"), untouched);
            assert!(job.report().contains("motivo de prueba"));
        }
    }
}
