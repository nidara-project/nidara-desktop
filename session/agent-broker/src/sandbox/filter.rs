// SPDX-License-Identifier: GPL-3.0-or-later
//! The first worker profile is for a native, headless x86-64 executable on Arch.
//! All communication fits in two pipes. There is deliberately no socket, keyring,
//! ptrace, namespace, BPF or asynchronous kernel I/O interface.
use std::{
    fs::File,
    io::{self, Seek, Write},
    os::fd::FromRawFd,
};

// Classic BPF, as accepted on --seccomp. One arch check followed by a list
// of exact syscall numbers. An unknown ABI dies. An unknown call is unavailable
// (including clone3, so libc can fall back to clone).
#[cfg(target_arch = "x86_64")]
fn profile() -> Vec<u8> {
    use libc::*;
    let mut bytes = vec![];
    let mut emit = |code: u16, yes: u8, no: u8, value: u32| {
        bytes.extend(code.to_ne_bytes());
        bytes.extend([yes, no]);
        bytes.extend(value.to_ne_bytes());
    };
    const LOAD: u16 = (BPF_LD | BPF_W | BPF_ABS) as u16;
    const EQUAL: u16 = (BPF_JMP | BPF_JEQ | BPF_K) as u16;
    const RETURN: u16 = (BPF_RET | BPF_K) as u16;
    const X86_64: u32 = 0xc000003e; // linux/audit.h AUDIT_ARCH_X86_64
    emit(LOAD, 0, 0, 4); // seccomp_data.arch
    emit(EQUAL, 1, 0, X86_64);
    emit(RETURN, 0, 0, SECCOMP_RET_KILL_PROCESS);
    emit(LOAD, 0, 0, 0); // seccomp_data.nr
    for id in [
        SYS_read,
        SYS_write,
        SYS_readv,
        SYS_writev,
        SYS_pread64,
        SYS_close,
        SYS_close_range,
        SYS_fcntl,
        SYS_dup,
        SYS_dup2,
        SYS_dup3,
        SYS_pipe,
        SYS_pipe2,
        SYS_poll,
        SYS_ppoll,
        SYS_select,
        SYS_pselect6,
        SYS_epoll_create1,
        SYS_epoll_ctl,
        SYS_epoll_wait,
        SYS_epoll_pwait,
        SYS_open,
        SYS_openat,
        SYS_readlink,
        SYS_readlinkat,
        SYS_getcwd,
        SYS_chdir,
        SYS_lseek,
        SYS_stat,
        SYS_statx,
        SYS_lstat,
        SYS_fstat,
        SYS_newfstatat,
        SYS_getdents64,
        SYS_access,
        SYS_faccessat,
        SYS_faccessat2,
        SYS_mmap,
        SYS_mprotect,
        SYS_munmap,
        SYS_mremap,
        SYS_brk,
        SYS_madvise,
        SYS_arch_prctl,
        SYS_rt_sigaction,
        SYS_rt_sigprocmask,
        SYS_rt_sigreturn,
        SYS_sigaltstack,
        SYS_rt_sigtimedwait,
        SYS_rt_sigsuspend,
        SYS_getrandom,
        SYS_getpid,
        SYS_getppid,
        SYS_gettid,
        SYS_getuid,
        SYS_geteuid,
        SYS_getgid,
        SYS_getegid,
        SYS_set_tid_address,
        SYS_set_robust_list,
        SYS_futex,
        SYS_rseq,
        SYS_sched_yield,
        SYS_sched_getaffinity,
        SYS_getrlimit,
        SYS_prlimit64,
        SYS_clock_gettime,
        SYS_gettimeofday,
        SYS_time,
        SYS_clock_nanosleep,
        SYS_nanosleep,
        SYS_restart_syscall,
        SYS_fork,
        SYS_vfork,
        SYS_clone,
        SYS_setsid,
        SYS_wait4,
        SYS_waitid,
        SYS_execve,
        SYS_exit,
        SYS_exit_group,
    ] {
        emit(EQUAL, 0, 1, id as u32);
        emit(RETURN, 0, 0, SECCOMP_RET_ALLOW);
    }
    emit(RETURN, 0, 0, SECCOMP_RET_ERRNO | ENOSYS as u32);
    bytes
}

pub(super) fn filter() -> io::Result<File> {
    #[cfg(not(target_arch = "x86_64"))]
    return Err(io::Error::other(
        "no worker syscall policy for this architecture",
    ));
    #[cfg(target_arch = "x86_64")]
    {
        // SAFETY: static, nul-terminated name. A successful call returns a new file.
        let fd = unsafe { libc::memfd_create(c"nidara-worker".as_ptr(), libc::MFD_CLOEXEC) };
        if fd < 0 {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: we have sole ownership of the new descriptor.
        let mut file = unsafe { File::from_raw_fd(fd) };
        file.write_all(&profile())?;
        file.rewind()?;
        Ok(file)
    }
}
