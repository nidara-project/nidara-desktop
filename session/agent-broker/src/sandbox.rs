// SPDX-License-Identifier: GPL-3.0-or-later
//! The only launch path for a task. No fallback to a plain subprocess. Even a
//! worker that forks or calls setsid is still in the task's PID namespace.
mod filter;

use std::{
    fs::File,
    io,
    os::{
        fd::AsRawFd,
        unix::fs::{OpenOptionsExt, PermissionsExt},
    },
    path::Path,
    process::Stdio,
};
use tokio::process::{Child, Command};

// Apply in the child, before executing the trusted launcher. No allocation,
// locking, logging or non-async-signal-safe library calls here.
fn restrict(program: i32, policy: i32) -> io::Result<()> {
    // SAFETY: close_range with CLOEXEC preserves Rust's exec error pipe and
    // marks any unforeseen inherited host descriptors for closing on exec.
    if unsafe {
        libc::syscall(
            libc::SYS_close_range,
            3u32,
            u32::MAX,
            libc::CLOSE_RANGE_CLOEXEC,
        )
    } != 0
    {
        return Err(io::Error::last_os_error());
    }
    for fd in [program, policy] {
        // SAFETY: both descriptors stay open until Command::spawn returns.
        if unsafe { libc::fcntl(fd, libc::F_SETFD, 0) } != 0 {
            return Err(io::Error::last_os_error());
        }
    }
    for (resource, bound) in [
        (libc::RLIMIT_CORE, 0),
        (libc::RLIMIT_FSIZE, 0),
        (libc::RLIMIT_CPU, 30),
        (libc::RLIMIT_NOFILE, 64),
        (libc::RLIMIT_AS, 256 * 1024 * 1024),
    ] {
        let limits = libc::rlimit {
            rlim_cur: bound,
            rlim_max: bound,
        };
        // SAFETY: both hard and soft limits use the same initialized value.
        if unsafe { libc::setrlimit(resource, &limits) } != 0 {
            return Err(io::Error::last_os_error());
        }
    }
    Ok(())
}

pub(super) fn spawn(path: &Path) -> io::Result<Child> {
    if !path.is_absolute() {
        return Err(io::Error::other("expected an absolute worker path"));
    }
    // Only the trusted host selects the program. Pin it before passing it on.
    let program = File::options()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(path)?;
    let meta = program.metadata()?;
    if !meta.is_file() || meta.permissions().mode() & 0o111 == 0 {
        return Err(io::Error::other("not an executable file"));
    }
    let policy = filter::filter()?;
    let executable = program.as_raw_fd();
    let rules = policy.as_raw_fd();
    let mut launch = Command::new("/usr/bin/bwrap");
    launch
        .env_clear()
        .args([
            "--unshare-user",
            "--disable-userns",
            "--assert-userns-disabled",
            "--unshare-pid",
            "--unshare-net",
            "--unshare-ipc",
            "--unshare-uts",
            "--unshare-cgroup",
            "--new-session",
            "--die-with-parent",
            "--cap-drop",
            "ALL",
            "--clearenv",
            "--setenv",
            "LANG",
            "C.UTF-8",
            "--hostname",
            "nidara-task",
            "--ro-bind",
            "/usr/lib/ld-linux-x86-64.so.2",
            "/lib64/ld-linux-x86-64.so.2",
            "--ro-bind",
            "/usr/lib/libc.so.6",
            "/usr/lib/libc.so.6",
            "--ro-bind",
            "/usr/lib/libm.so.6",
            "/usr/lib/libm.so.6",
            "--ro-bind",
            "/usr/lib/libgcc_s.so.1",
            "/usr/lib/libgcc_s.so.1",
            // Set the hard process limit *inside* the worker's user namespace.
            // Applying it to the outer launcher counts the whole desktop.
            "--ro-bind",
            "/usr/bin/prlimit",
            "/limit",
            "--ro-bind",
            "/usr/lib/libsmartcols.so.1",
            "/usr/lib/libsmartcols.so.1",
            "--dev-bind",
            "/dev/null",
            "/dev/null",
            "--dir",
            "/work",
            "--chdir",
            "/work",
            "--ro-bind-fd",
            &executable.to_string(),
            "/worker",
            "--seccomp",
            &rules.to_string(),
            "--remount-ro",
            "/",
            "--",
            "/limit",
            "--nproc=8:8",
            "--",
            "/worker",
        ])
        .kill_on_drop(true)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        // Neither the worker nor its loader can use the session journal as an
        // output or diagnostic channel. Only the broker writes the audit.
        .stderr(Stdio::null());
    // SAFETY: restrict uses only the raw fds and async-signal-safe calls.
    unsafe {
        launch.pre_exec(move || restrict(executable, rules));
    }
    launch.spawn()
}
