// SPDX-License-Identifier: GPL-3.0-or-later
//! Your own password, changed by `passwd` as GNOME Settings changes it (run-passwd.c).
//!
//! AccountsService could set it, but polkit asks for an ADMINISTRATOR's password to
//! (`change-own-password`, auth_admin), which a standard account does not have. `passwd`
//! is setuid and asks for the account's own current password, through PAM, so it works for
//! everyone and passes the same checks as a terminal would.
//!
//! It is run in the C locale so its prompts can be told apart, with stdout and stderr on
//! one pipe: PAM's text conversation writes its prompts to stderr and reads ONE line from
//! stdin per prompt, so each answer is written only once its prompt has appeared — written
//! ahead, the second line would be swallowed by the first read.
use std::{
    io::{Read, Write},
    os::fd::AsRawFd,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::mpsc,
    time::{Duration, Instant},
};

/// How a change ended.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    Changed,
    /// PAM did not take the current password.
    WrongCurrent,
    /// PAM did not take the new one (too short, too simple, the same…).
    Rejected,
    /// Anything else; the detail goes to the log only.
    Failed,
}

/// A change under way, on a thread of its own.
pub struct Change(mpsc::Receiver<Outcome>);

impl Change {
    pub fn start(current: nk::Secret, new: nk::Secret) -> Self {
        let (send, reply) = mpsc::channel();
        let spawned = std::thread::Builder::new()
            .name("passwd".into())
            .spawn(move || {
                let outcome = run(
                    Path::new(PASSWD),
                    current.as_str(),
                    new.as_str(),
                    Duration::from_secs(30),
                );
                let _ = send.send(outcome);
            });
        if let Err(e) = spawned {
            eprintln!("nidara-settings-view: users: passwd: {e}");
        }
        Self(reply)
    }

    /// The outcome, once there is one.
    pub fn poll(&self) -> Option<Outcome> {
        match self.0.try_recv() {
            Ok(outcome) => Some(outcome),
            Err(mpsc::TryRecvError::Empty) => None,
            Err(mpsc::TryRecvError::Disconnected) => Some(Outcome::Failed),
        }
    }
}

const PASSWD: &str = "/usr/bin/passwd";

/// What `passwd` asks for, from the text since the last answer: a prompt ends in `:`.
#[derive(Debug, PartialEq, Eq)]
enum Prompt {
    Current,
    New,
    Retype,
    Unknown,
}

fn prompt(text: &str) -> Option<Prompt> {
    let tail = text.trim_end();
    if !tail.ends_with(':') {
        return None;
    }
    // The prompt is the last line; messages before it say why it is asked again.
    let last = tail.rsplit('\n').next().unwrap_or(tail).to_lowercase();
    Some(if last.contains("current") {
        Prompt::Current
    } else if last.contains("retype") || last.contains("re-enter") || last.contains("repeat") {
        Prompt::Retype
    } else if last.contains("new") && last.contains("password") {
        Prompt::New
    } else {
        Prompt::Unknown
    })
}

fn log(text: &str) {
    let last = text.trim().rsplit('\n').next().unwrap_or_default();
    eprintln!("nidara-settings-view: users: passwd: {last}");
}

fn run(program: &Path, current: &str, new: &str, limit: Duration) -> Outcome {
    match drive(program, current, new, limit) {
        Ok(outcome) => outcome,
        Err(e) => {
            eprintln!("nidara-settings-view: users: passwd: {e}");
            Outcome::Failed
        }
    }
}

fn drive(program: &Path, current: &str, new: &str, limit: Duration) -> Result<Outcome, String> {
    let deadline = Instant::now() + limit;
    let (mut output, writer) = std::io::pipe().map_err(|e| e.to_string())?;
    let mut child = Command::new(PathBuf::from(program))
        .env("LC_ALL", "C")
        .env_remove("LANGUAGE")
        .stdin(Stdio::piped())
        .stdout(writer.try_clone().map_err(|e| e.to_string())?)
        .stderr(writer)
        .spawn()
        .map_err(|e| format!("starting {}: {e}", program.display()))?;
    let mut input = child.stdin.take().ok_or("no stdin")?;
    let fd = output.as_raw_fd();
    let mut asked = String::new();
    let mut said = String::new();
    let (mut current_sent, mut new_sent) = (false, 0);
    let mut chunk = [0u8; 512];
    let finish = |child: &mut std::process::Child, outcome: Outcome| {
        let _ = child.kill();
        let _ = child.wait();
        outcome
    };
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            log(&said);
            return Ok(finish(&mut child, Outcome::Failed));
        }
        let mut poll = libc::pollfd {
            fd,
            events: libc::POLLIN,
            revents: 0,
        };
        let ms = libc::c_int::try_from(left.as_millis()).unwrap_or(libc::c_int::MAX);
        // SAFETY: one valid pollfd for the pipe we own.
        let ready = unsafe { libc::poll(&mut poll, 1, ms) };
        if ready < 0 {
            let error = std::io::Error::last_os_error();
            if error.kind() == std::io::ErrorKind::Interrupted {
                continue;
            }
            return Err(error.to_string());
        }
        if ready == 0 {
            continue;
        }
        let n = output.read(&mut chunk).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        let text = String::from_utf8_lossy(&chunk[..n]);
        asked.push_str(&text);
        said.push_str(&text);
        let answer = match prompt(&asked) {
            None => continue,
            Some(Prompt::Current) if !current_sent => {
                current_sent = true;
                current
            }
            // Asked again: the first was not taken.
            Some(Prompt::Current) => return Ok(finish(&mut child, Outcome::WrongCurrent)),
            Some(Prompt::New) if new_sent == 0 => {
                new_sent += 1;
                new
            }
            // Asked again after both answers: the new password was refused.
            Some(Prompt::New) => return Ok(finish(&mut child, Outcome::Rejected)),
            Some(Prompt::Retype) if new_sent == 1 => {
                new_sent += 1;
                new
            }
            Some(_) => {
                log(&said);
                return Ok(finish(&mut child, Outcome::Failed));
            }
        };
        asked.clear();
        if input
            .write_all(answer.as_bytes())
            .and_then(|()| input.write_all(b"\n"))
            .and_then(|()| input.flush())
            .is_err()
        {
            break;
        }
    }
    drop(input);
    let status = child.wait().map_err(|e| e.to_string())?;
    Ok(if status.success() {
        Outcome::Changed
    } else {
        log(&said);
        let lower = said.to_lowercase();
        if new_sent == 0 && current_sent {
            Outcome::WrongCurrent
        } else if new_sent > 0
            && [
                "bad password",
                "too short",
                "too simple",
                "palindrome",
                "longer",
                "same",
            ]
            .iter()
            .any(|w| lower.contains(w))
        {
            Outcome::Rejected
        } else {
            Outcome::Failed
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    /// A `passwd` that asks as shadow's does through pam_unix: the prompts on stderr, and
    /// each answer taken with ONE read of up to 512 bytes, as PAM's text conversation reads
    /// it, so an answer written ahead of its prompt is swallowed by the one before. Its
    /// password is "old"; a new one needs four characters.
    fn fake() -> PathBuf {
        let dir = std::env::temp_dir().join(format!("nk-users-passwd-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("passwd");
        std::fs::write(
            &path,
            "#!/bin/sh\n\
             ask() { dd bs=512 count=1 2>/dev/null | head -n 1; }\n\
             printf 'Changing password for test.\\n'\n\
             printf 'Current password: ' >&2\n\
             cur=$(ask)\n\
             if [ \"$cur\" != old ]; then\n\
               echo 'passwd: Authentication token manipulation error' >&2\n\
               echo 'passwd: password unchanged' >&2; exit 10\n\
             fi\n\
             printf 'New password: ' >&2\n\
             new=$(ask)\n\
             printf 'Retype new password: ' >&2\n\
             again=$(ask)\n\
             if [ ${#new} -lt 4 ]; then\n\
               printf 'BAD PASSWORD: The password is shorter than 4 characters\\nNew password: ' >&2\n\
               new=$(ask); exit 10\n\
             fi\n\
             [ \"$new\" = \"$again\" ] || { echo 'Sorry, passwords do not match.' >&2; exit 10; }\n\
             echo \"$new\" > \"$(dirname \"$0\")/changed\"\n\
             echo 'passwd: password updated successfully'\n",
        )
        .unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
        path
    }

    #[test]
    fn each_answer_waits_for_its_prompt_and_success_is_the_exit() {
        let passwd = fake();
        let limit = Duration::from_secs(10);
        assert_eq!(run(&passwd, "old", "s3cret", limit), Outcome::Changed);
        let changed = passwd.parent().unwrap().join("changed");
        assert_eq!(std::fs::read_to_string(&changed).unwrap(), "s3cret\n");
        assert_eq!(
            run(&passwd, "wrong", "s3cret", limit),
            Outcome::WrongCurrent
        );
        assert_eq!(run(&passwd, "old", "abc", limit), Outcome::Rejected);
        assert_eq!(
            run(Path::new("/nonexistent/passwd"), "old", "new1", limit),
            Outcome::Failed
        );
        std::fs::remove_dir_all(passwd.parent().unwrap()).unwrap();
    }

    #[test]
    fn prompts_are_read_from_the_last_line() {
        assert_eq!(
            prompt("Changing password for a.\nCurrent password: "),
            Some(Prompt::Current)
        );
        assert_eq!(prompt("(current) UNIX password:"), Some(Prompt::Current));
        assert_eq!(prompt("New password: "), Some(Prompt::New));
        assert_eq!(prompt("Retype new password: "), Some(Prompt::Retype));
        assert_eq!(
            prompt("BAD PASSWORD: it is too short\nNew password: "),
            Some(Prompt::New)
        );
        assert_eq!(prompt("Changing password for a."), None);
        assert_eq!(prompt("Login keyring password:"), Some(Prompt::Unknown));
    }
}
