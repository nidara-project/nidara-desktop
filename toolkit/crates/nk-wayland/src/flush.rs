// SPDX-License-Identifier: LGPL-3.0-or-later
//! A full Wayland socket is backpressure. Wait for the compositor to accept writes.
use rustix::event::{PollFd, PollFlags, Timespec, poll};
use std::io::{Error, ErrorKind};
use std::time::{Duration, Instant};
use wayland_client::{Connection, backend::WaylandError};

const MAX_WAIT: Duration = Duration::from_secs(3);

pub(crate) fn connection(connection: &Connection) -> Result<(), WaylandError> {
    until(connection, Instant::now() + MAX_WAIT)
}

pub(crate) fn until(connection: &Connection, deadline: Instant) -> Result<(), WaylandError> {
    loop {
        match connection.flush() {
            Err(WaylandError::Io(error)) if error.kind() == ErrorKind::WouldBlock => {}
            result => return result,
        }
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Err(timed_out());
        }
        let timeout = Timespec {
            tv_sec: left.as_secs() as i64,
            tv_nsec: i64::from(left.subsec_nanos()),
        };
        let mut fds = [PollFd::new(connection, PollFlags::OUT)];
        match poll(&mut fds, Some(&timeout)) {
            Ok(0) => return Err(timed_out()),
            Ok(_)
                if fds[0]
                    .revents()
                    .intersects(PollFlags::HUP | PollFlags::ERR | PollFlags::NVAL) =>
            {
                return Err(WaylandError::Io(Error::new(
                    ErrorKind::BrokenPipe,
                    "Wayland socket closed while waiting to flush",
                )));
            }
            Ok(_) | Err(rustix::io::Errno::INTR) => {}
            Err(error) => return Err(WaylandError::Io(error.into())),
        }
    }
}

fn timed_out() -> WaylandError {
    WaylandError::Io(Error::new(
        ErrorKind::TimedOut,
        "Wayland socket stayed full while flushing",
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        io::{Read, Write},
        os::unix::net::UnixStream,
        thread,
    };

    fn blocked_connection() -> (Connection, UnixStream, usize) {
        let (sender, receiver) = UnixStream::pair().unwrap();
        sender.set_nonblocking(true).unwrap();
        let connection = Connection::from_socket(sender.try_clone().unwrap()).unwrap();
        let queue = connection.new_event_queue::<crate::Toplevel>();
        let _callback = connection.display().sync(&queue.handle(), ());
        let mut sender = sender;
        let mut written = 0;
        loop {
            match sender.write(&[0xAA; 4096]) {
                Ok(n) => written += n,
                Err(error) if error.kind() == ErrorKind::WouldBlock => break,
                Err(error) => panic!("fill the socket: {error}"),
            }
        }
        assert!(matches!(connection.flush(),
            Err(WaylandError::Io(error)) if error.kind() == ErrorKind::WouldBlock));
        receiver
            .set_read_timeout(Some(Duration::from_secs(2)))
            .unwrap();
        (connection, receiver, written)
    }

    #[test]
    fn waits_for_a_full_wayland_socket_and_delivers_the_pending_request() {
        let (connection, mut receiver, written) = blocked_connection();
        thread::scope(|scope| {
            let drain = scope.spawn(|| {
                thread::sleep(Duration::from_millis(25));
                // Leave the connection open while the queued wl_display.sync is flushed.
                let mut bytes = vec![0; written + 12];
                receiver.read_exact(&mut bytes).unwrap();
                assert_eq!(&bytes[written..written + 4], &1_u32.to_ne_bytes());
            });
            until(&connection, Instant::now() + Duration::from_secs(2)).unwrap();
            drain.join().unwrap();
        });
    }

    #[test]
    fn a_peer_that_never_reads_reaches_the_deadline() {
        let (connection, _receiver, _) = blocked_connection();
        let deadline = Instant::now() + Duration::from_millis(25);
        assert!(matches!(until(&connection, deadline),
            Err(WaylandError::Io(error)) if error.kind() == ErrorKind::TimedOut));
    }
}
