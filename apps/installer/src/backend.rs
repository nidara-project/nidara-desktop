// SPDX-License-Identifier: GPL-3.0-or-later
//! Two independent gates. The normal desktop build omits the launcher entirely.
//! The live helper checks the VM and the target again immediately before writing.
use nidara_installer::{Credentials, InstallPlan};
use serde_json::Value;
use std::{
    sync::mpsc::{self, Receiver, TryRecvError},
    time::{Duration, Instant},
};

pub const SERIAL: &str = "NIDARA-QEMU-TEST";
#[cfg(feature = "qemu-offline")]
const HELPER: &str = "/usr/share/nidara-installer/offline/qemu_install.py";

#[cfg(any(feature = "qemu-offline", test))]
fn requested(feature: bool, args: &[std::ffi::OsString], dry: bool) -> bool {
    feature && !dry && args.len() == 1 && args[0] == "--qemu-offline"
}
#[cfg(not(feature = "qemu-offline"))]
pub fn armed() -> bool {
    false
}

#[cfg(feature = "qemu-offline")]
pub fn armed() -> bool {
    use std::path::Path;
    requested(
        cfg!(feature = "qemu-offline"),
        &std::env::args_os().skip(1).collect::<Vec<_>>(),
        std::env::var_os("NIDARA_INSTALLER_DRY_RUN").is_some(),
    ) && Path::new("/run/archiso/bootmnt/nidara/manifest.json").is_file()
        && Path::new("/sys/firmware/efi").is_dir()
        && Path::new(HELPER).is_file()
        && std::fs::read_to_string("/sys/class/dmi/id/product_name")
            .is_ok_and(|s| s.trim() == "NidaraOfflineTest")
}
pub fn matches_disk(target: &nidara_installer::Target) -> bool {
    target.path == "/dev/vda"
        && target
            .identity
            .as_ref()
            .is_some_and(|s| s.rsplit(':').next() == Some(SERIAL))
        && target.bytes == 32 * 1024 * 1024 * 1024
}

pub struct Job {
    events: Receiver<&'static str>,
    start: Instant,
    pub elapsed: Duration,
    pub phase: &'static str,
    pub result: Option<bool>,
    pub times: Vec<(&'static str, Duration)>,
    since: Duration,
}
impl Job {
    pub fn poll(&mut self, now: Instant) -> bool {
        if self.result.is_some() {
            return false;
        }
        let elapsed = now.saturating_duration_since(self.start);
        let mut changed = elapsed.as_secs() != self.elapsed.as_secs();
        self.elapsed = elapsed;
        loop {
            let phase = match self.events.try_recv() {
                Ok(event) => event,
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => "failed",
            };
            changed = true;
            self.times
                .push((self.phase, elapsed.saturating_sub(self.since)));
            self.since = elapsed;
            if matches!(phase, "done" | "failed") {
                self.result = Some(phase == "done");
                break;
            }
            self.phase = phase;
        }
        changed
    }
    pub fn report(&self) -> String {
        let mut text = format!("Nidara · QEMU offline · {} ms\n", self.elapsed.as_millis());
        for (phase, duration) in &self.times {
            text.push_str(&format!("{phase} · {} ms\n", duration.as_millis()));
        }
        text.push_str(match self.result {
            Some(true) => "Completada",
            Some(false) => "Error",
            None => self.phase,
        });
        text
    }
}

pub fn launch(plan: &InstallPlan, config: &Value, creds: Credentials<'_>, now: Instant) -> Job {
    let (tx, rx) = mpsc::channel();
    #[cfg(all(feature = "qemu-offline", not(test)))]
    if armed()
        && matches_disk(&plan.target)
        && let Some(id) = &plan.target.identity
    {
        #[derive(serde::Serialize)]
        struct Request<'a> {
            config: &'a Value,
            creds: Credentials<'a>,
            identity: &'a str,
            layout: &'a str,
            variant: &'a str,
            full_name: &'a str,
        }
        let request = Request {
            config,
            creds,
            identity: id,
            layout: plan.keyboard.layout,
            variant: plan.keyboard.variant,
            full_name: &plan.full_name,
        };
        if let Ok(json) = serde_json::to_string(&request) {
            let input = nk::Secret::from(json);
            let _ = std::thread::Builder::new().spawn(move || {
                let ok = execute(input, &tx).unwrap_or(false);
                let _ = tx.send(if ok { "done" } else { "failed" });
            });
        }
    }
    #[cfg(any(not(feature = "qemu-offline"), test))]
    let _ = (tx, plan, config, creds);
    Job {
        events: rx,
        start: now,
        elapsed: Duration::ZERO,
        phase: "Verificar el medio offline",
        result: None,
        times: Vec::new(),
        since: Duration::ZERO,
    }
}

#[cfg(all(feature = "qemu-offline", not(test)))]
fn execute(input: nk::Secret, tx: &mpsc::Sender<&'static str>) -> std::io::Result<bool> {
    use std::{
        io::{BufRead, BufReader, Write},
        process::{Command, Stdio},
    };
    if !armed() {
        return Ok(false);
    }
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
        let phase = match line.as_str() {
            "check" => "Comprobar el plan de archinstall",
            "install" => "Particionar e instalar el sistema base",
            "desktop" => "Instalar el escritorio de Nidara",
            "finish" => "Configurar el equipo",
            "complete" => {
                completed = true;
                continue;
            }
            _ => continue,
        };
        let _ = tx.send(phase);
    }
    Ok(child.wait()?.success() && sent && completed)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_a_single_explicit_request_can_enable_the_vm_backend() {
        let args = ["--qemu-offline".into()];
        assert!(!requested(false, &args, false));
        assert!(!requested(true, &args, true));
        assert!(!requested(true, &[], false));
        assert!(!requested(
            true,
            &["--qemu-offline".into(), "--dry-run".into()],
            false
        ));
        assert!(!requested(true, &["--dry-run".into()], false));
        assert!(requested(true, &args, false));
    }
}
