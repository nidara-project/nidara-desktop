// SPDX-License-Identifier: GPL-3.0-or-later
//! One inherited anonymous socket, one initiating process, one task. There
//! is no listening address, reusable session token or service registration.
use std::{
    fs::File,
    io,
    os::{
        fd::{AsFd, FromRawFd, OwnedFd},
        unix::{fs::MetadataExt, net::UnixStream as Socket},
    },
};
use tokio::{io::unix::AsyncFd, net::UnixStream};

pub struct Parent {
    pid: i32,
    lifetime: AsyncFd<OwnedFd>,
    image: File,
}

impl Parent {
    pub fn connect() -> io::Result<(Self, UnixStream)> {
        let socket = Socket::from(io::stdin().as_fd().try_clone_to_owned()?);
        socket.set_nonblocking(true)?;
        let stream = UnixStream::from_std(socket)?;
        let peer = stream.peer_cred()?;
        // SAFETY: getppid and geteuid have no arguments or failure cases.
        let (pid, uid) = unsafe { (libc::getppid(), libc::geteuid()) };
        if !stream.peer_addr()?.is_unnamed()
            || !stream.local_addr()?.is_unnamed()
            || pid <= 1
            || peer.uid() != uid
            || peer.pid() != Some(pid)
        {
            return Err(io::Error::other("expected an inherited host channel"));
        }
        // SAFETY: kernel-acquired process id, no pointers, flags zero.
        let fd = unsafe { libc::syscall(libc::SYS_pidfd_open, pid, 0) };
        if fd < 0 {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: OwnedFd takes sole ownership of the new pidfd and keeps
        // exactly that descriptor open until the registration is dropped.
        let lifetime = unsafe { AsyncFd::register(OwnedFd::from_raw_fd(fd as i32)) }?;
        let image = File::open(format!("/proc/{pid}/exe"))?;
        Ok((
            Self {
                pid,
                lifetime,
                image,
            },
            stream,
        ))
    }

    pub async fn lost(&self) {
        let _ = self.lifetime.readable().await;
    }

    pub fn current(&self) -> bool {
        let Ok(before) = self.image.metadata() else {
            return false;
        };
        let Ok(now) = std::fs::metadata(format!("/proc/{}/exe", self.pid)) else {
            return false;
        };
        // SAFETY: getppid has no arguments.
        now.dev() == before.dev()
            && now.ino() == before.ino()
            && now.nlink() > 0
            && unsafe { libc::getppid() } == self.pid
    }
}
