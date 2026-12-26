// SPDX-License-Identifier: LGPL-3.0-or-later
//! Pastes on the window's queue: text, or data of any type. The offer owns the write end of the pipe.
use super::{Event, MIME, Result, Surface};
use std::fs::File;
use std::io::{self, Read};
use std::os::fd::AsFd;
use std::time::{Duration, Instant};

const BYTE_LIMIT: usize = 16 * 1024 * 1024;
const READ_TIMEOUT: Duration = Duration::from_secs(5);

/// Who is told what was read.
enum Asked {
    Text(Option<u64>),
    Data(String),
}
pub(super) struct PasteRead {
    asked: Asked,
    file: File,
    bytes: Vec<u8>,
    deadline: Instant,
}
impl PasteRead {
    fn new(asked: Asked, file: File, now: Instant) -> Self {
        Self {
            asked,
            file,
            bytes: Vec::new(),
            deadline: now + READ_TIMEOUT,
        }
    }

    fn poll(&mut self, now: Instant) -> Option<Result<Vec<u8>>> {
        if now >= self.deadline {
            return Some(Err("clipboard read timed out".into()));
        }
        let mut chunk = [0; 8192];
        loop {
            match self.file.read(&mut chunk) {
                Ok(0) => {
                    return Some(Ok(std::mem::take(&mut self.bytes)));
                }
                Ok(n) if n > BYTE_LIMIT - self.bytes.len() => {
                    return Some(Err("clipboard exceeds 16 MiB".into()));
                }
                Ok(n) => self.bytes.extend_from_slice(&chunk[..n]),
                Err(e)
                    if matches!(
                        e.kind(),
                        io::ErrorKind::WouldBlock | io::ErrorKind::Interrupted
                    ) =>
                {
                    return None;
                }
                Err(e) => return Some(Err(format!("clipboard read: {e}"))),
            }
        }
    }
}

fn text(data: Vec<u8>) -> Result<String> {
    String::from_utf8(data).map_err(|_| "clipboard text is not UTF-8".into())
}

impl Surface {
    /// Legacy text paste. Only a complete, valid read emits Event::Paste.
    pub fn paste(&mut self) -> Result<()> {
        if self.lock_surface.is_some() {
            return Err("clipboard disabled on lock surfaces".into());
        }
        if !self.closed {
            self.start_paste(None);
        }
        Ok(())
    }

    /// Starts a bounded read whose answer retains this exact request identity.
    /// Once assigned, the request receives one reply, including on setup failure.
    pub fn request_paste(&mut self) -> Result<u64> {
        if self.lock_surface.is_some() {
            return Err("clipboard disabled on lock surfaces".into());
        }
        if self.closed {
            return Err("clipboard request on a closed window".into());
        }
        let request = self
            .next_paste_request
            .checked_add(1)
            .ok_or("clipboard request exhausted")?;
        self.next_paste_request = request;
        self.start_paste(Some(request));
        Ok(request)
    }

    /// The types the clipboard holds, as far as this window was told: with the keyboard.
    pub fn clipboard_types(&self) -> &[String] {
        let offer = self
            .offers
            .iter()
            .find(|o| self.selection.as_ref() == Some(&o.proxy));
        offer.map_or(&[], |o| &o.mimes)
    }

    /// Reads the clipboard in the first of `types` it holds. `Event::PasteData` always answers,
    /// with None when it holds none of them or the read fails.
    pub fn paste_data(&mut self, types: &[String]) -> Result<()> {
        if self.closed || self.lock_surface.is_some() {
            return Err("clipboard request on a closed or locked window".into());
        }
        self.cancel_paste();
        let held = types.iter().find(|t| self.clipboard_types().contains(t));
        let Some(mime) = held.cloned() else {
            self.finish_paste(Asked::Data(String::new()), None);
            return Ok(());
        };
        match self.open_offer(Asked::Data(mime.clone()), &mime) {
            Ok(read) => self.receive = read,
            Err(error) => {
                eprintln!("nk-wayland: clipboard pipe: {error}");
                self.finish_paste(Asked::Data(mime), None);
            }
        }
        Ok(())
    }

    fn start_paste(&mut self, request: Option<u64>) {
        self.cancel_paste();
        match self.open_paste(request) {
            Ok(Some(read)) => self.receive = Some(read),
            Ok(None) => self.finish_paste(Asked::Text(request), None),
            Err(error) => {
                eprintln!("nk-wayland: clipboard pipe: {error}");
                self.finish_paste(Asked::Text(request), None);
            }
        }
    }

    fn open_paste(&self, request: Option<u64>) -> io::Result<Option<PasteRead>> {
        let Some(selection) = self.selection.as_ref() else {
            return Ok(None);
        };
        let Some(offer) = self.offers.iter().find(|o| o.proxy == *selection) else {
            return Ok(None);
        };
        let mime = if offer.utf8 {
            MIME
        } else if offer.plain {
            "text/plain"
        } else {
            return Ok(None);
        };
        self.open_offer(Asked::Text(request), mime)
    }

    fn open_offer(&self, asked: Asked, mime: &str) -> io::Result<Option<PasteRead>> {
        let Some(selection) = self.selection.as_ref() else {
            return Ok(None);
        };
        let (read, write) = rustix::pipe::pipe_with(rustix::pipe::PipeFlags::CLOEXEC)?;
        rustix::fs::fcntl_setfl(&read, rustix::fs::OFlags::NONBLOCK)?;
        selection.receive(mime.into(), write.as_fd());
        Ok(Some(PasteRead::new(asked, read.into(), Instant::now())))
    }

    pub(super) fn cancel_paste(&mut self) {
        if let Some(read) = self.receive.take() {
            self.finish_paste(read.asked, None);
        }
    }

    pub(super) fn poll_paste(&mut self) {
        let Some(mut read) = self.receive.take() else {
            return;
        };
        let Some(result) = read.poll(Instant::now()) else {
            self.receive = Some(read);
            return;
        };
        let data = result.inspect_err(|error| eprintln!("nk-wayland: {error}"));
        self.finish_paste(read.asked, data.ok());
    }

    fn finish_paste(&mut self, asked: Asked, data: Option<Vec<u8>>) {
        let request = match asked {
            Asked::Text(request) => request,
            Asked::Data(mime) => {
                self.events.push(Event::PasteData { mime, data });
                return;
            }
        };
        let text = data.and_then(|data| {
            text(data)
                .inspect_err(|e| eprintln!("nk-wayland: {e}"))
                .ok()
        });
        if let Some(request) = request {
            self.events.push(Event::PasteReply { request, text });
        } else if let Some(text) = text {
            self.events.push(Event::Paste(text));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn pipe(request: Option<u64>, now: Instant) -> (PasteRead, File) {
        let (read, write) = rustix::pipe::pipe_with(rustix::pipe::PipeFlags::CLOEXEC).unwrap();
        rustix::fs::fcntl_setfl(&read, rustix::fs::OFlags::NONBLOCK).unwrap();
        (
            PasteRead::new(Asked::Text(request), read.into(), now),
            write.into(),
        )
    }

    #[test]
    fn both_paste_routes_wait_for_eof_and_reject_invalid_utf8() {
        let now = Instant::now();
        for request in [None, Some(1)] {
            let (mut read, mut write) = pipe(request, now);
            let bytes = "Español 日本語".as_bytes();
            write.write_all(&bytes[..5]).unwrap();
            assert!(read.poll(now).is_none());
            write.write_all(&bytes[5..]).unwrap();
            drop(write);
            let data = read.poll(now).unwrap().unwrap();
            assert_eq!(text(data), Ok("Español 日本語".into()));

            let (mut read, mut write) = pipe(request, now);
            write.write_all(&[0xff]).unwrap();
            drop(write);
            let data = read.poll(now).unwrap().unwrap();
            assert!(text(data).is_err());
        }
    }

    #[test]
    fn clipboard_timeout_discards_partial_data_even_for_legacy_paste() {
        let now = Instant::now();
        let (mut read, mut write) = pipe(None, now);
        write.write_all(b"partial").unwrap();
        assert!(read.poll(now).is_none());
        assert_eq!(
            read.poll(now + READ_TIMEOUT),
            Some(Err("clipboard read timed out".into()))
        );
    }

    #[test]
    fn clipboard_rejects_bytes_beyond_its_limit_before_appending_them() {
        let now = Instant::now();
        let (mut read, mut write) = pipe(Some(2), now);
        read.bytes.resize(BYTE_LIMIT, b'a');
        write.write_all(b"b").unwrap();
        assert_eq!(read.poll(now), Some(Err("clipboard exceeds 16 MiB".into())));
        assert_eq!(read.bytes.len(), BYTE_LIMIT);
    }
}
