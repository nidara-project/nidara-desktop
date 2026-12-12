//! The blocking client: one request, one reply, within a deadline.
use crate::{Reply, Request, Response, WindowInfo, WorkspaceInfo};
use serde::de::DeserializeOwned;
use std::{
    fmt,
    io::{BufRead, BufReader, Read, Write},
    os::unix::net::UnixStream,
    time::Duration,
};

/// How long a connect, a write or a read may take.
pub const DEADLINE: Duration = Duration::from_secs(2);
/// The longest line read, 8 MiB: the applications observer's budget of 4096 windows, each
/// with names of up to 1 KiB, and room for their titles.
pub const MAX_LINE: u64 = 8 << 20;

/// Why a request got no answer it could use.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    /// No socket: not in a Hyalo session, or its environment did not reach this process.
    Unavailable,
    /// The socket would not connect: Hyalo is not running, or not yet.
    Connect(String),
    /// A read or write failed or ran out of time.
    Io(String),
    /// The connection ended before a whole line.
    Incomplete,
    /// A line that is not what the protocol says.
    Malformed(String),
    /// Hyalo refused the request, saying why.
    Refused(String),
    /// Hyalo refused it as a matter of access (`code`, as "AccessDenied").
    Denied { error: String, code: String },
    /// A reply of another kind than the request asks for.
    Unexpected(&'static str),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Unavailable => f.write_str("Hyalo socket unavailable"),
            Error::Connect(e) => write!(f, "Hyalo not reachable: {e}"),
            Error::Io(e) => write!(f, "Hyalo: {e}"),
            Error::Incomplete => f.write_str("incomplete compositor reply"),
            Error::Malformed(e) => write!(f, "invalid compositor reply: {e}"),
            Error::Refused(e) | Error::Denied { error: e, .. } => f.write_str(e),
            Error::Unexpected(asked) => write!(f, "unexpected compositor reply to {asked}"),
        }
    }
}

impl std::error::Error for Error {}

impl Reply {
    /// The response, or the refusal as an error.
    pub fn into_result(self) -> Result<Response, Error> {
        match self {
            Reply::Ok(response) => Ok(response),
            Reply::Error(error) => Err(Error::Refused(error)),
            Reply::AccessDenied { error, code } => Err(Error::Denied { error, code }),
        }
    }
}

/// One line to Hyalo.
pub fn line(value: &impl serde::Serialize) -> Result<Vec<u8>, Error> {
    let mut bytes = serde_json::to_vec(value).map_err(|e| Error::Malformed(e.to_string()))?;
    bytes.push(b'\n');
    Ok(bytes)
}

/// A connection to this session's Hyalo, with the deadline on every read and write.
pub fn connect() -> Result<UnixStream, Error> {
    connect_within(DEADLINE)
}

/// The same with a deadline of the caller's: a screenshot may take longer than a list.
pub fn connect_within(deadline: Duration) -> Result<UnixStream, Error> {
    let path = crate::socket().ok_or(Error::Unavailable)?;
    let stream = UnixStream::connect(path).map_err(|e| Error::Connect(e.to_string()))?;
    stream
        .set_read_timeout(Some(deadline))
        .map_err(|e| Error::Io(e.to_string()))?;
    stream
        .set_write_timeout(Some(deadline))
        .map_err(|e| Error::Io(e.to_string()))?;
    Ok(stream)
}

pub fn send(stream: &mut UnixStream, request: &Request) -> Result<(), Error> {
    stream
        .write_all(&line(request)?)
        .map_err(|e| Error::Io(e.to_string()))
}

/// The next line, read as `T`: a reply, or a [`crate::Stamped`] event on a stream.
pub fn read<T: DeserializeOwned>(reader: &mut impl BufRead) -> Result<T, Error> {
    let mut bytes = vec![];
    let n = reader
        .take(MAX_LINE)
        .read_until(b'\n', &mut bytes)
        .map_err(|e| Error::Io(e.to_string()))?;
    if n == 0 || bytes.last() != Some(&b'\n') {
        return Err(Error::Incomplete);
    }
    serde_json::from_slice(&bytes).map_err(|e| Error::Malformed(e.to_string()))
}

/// The next reply, as a response or the refusal.
pub fn reply(reader: &mut impl BufRead) -> Result<Response, Error> {
    read::<Reply>(reader)?.into_result()
}

/// One request, one reply, within the deadline.
pub fn request(request: &Request) -> Result<Response, Error> {
    request_within(request, DEADLINE)
}

/// One request, one reply, each read and write within `deadline`.
pub fn request_within(request: &Request, deadline: Duration) -> Result<Response, Error> {
    let mut stream = connect_within(deadline)?;
    send(&mut stream, request)?;
    reply(&mut BufReader::new(stream))
}

/// A request whose only answer is that it was done.
pub fn handled(asked: &Request) -> Result<(), Error> {
    match request(asked)? {
        Response::Handled => Ok(()),
        _ => Err(Error::Unexpected("a command")),
    }
}

/// Every window Hyalo knows, shown or not.
pub fn windows() -> Result<Vec<WindowInfo>, Error> {
    match request(&Request::Windows)? {
        Response::Windows { windows } => Ok(windows),
        _ => Err(Error::Unexpected("windows")),
    }
}

pub fn workspaces() -> Result<Vec<WorkspaceInfo>, Error> {
    match request(&Request::Workspaces)? {
        Response::Workspaces { workspaces } => Ok(workspaces),
        _ => Err(Error::Unexpected("workspaces")),
    }
}
