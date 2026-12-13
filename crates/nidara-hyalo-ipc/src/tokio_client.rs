//! The client on Tokio, for a process whose streams live in its runtime (sessiond).
mod active;
pub use crate::client::{DEADLINE, Error};
use crate::{
    Request, Response,
    client::{MAX_LINE, line},
};
pub use active::ActiveSession;
use serde::de::DeserializeOwned;
use tokio::{
    io::{AsyncBufRead, AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
    net::UnixStream,
};

/// A connection to this session's Hyalo, within the deadline.
pub async fn connect() -> Result<UnixStream, Error> {
    let path = crate::socket().ok_or(Error::Unavailable)?;
    tokio::time::timeout(DEADLINE, UnixStream::connect(path))
        .await
        .map_err(|_| Error::Connect("connect deadline".into()))?
        .map_err(|e| Error::Connect(e.to_string()))
}

/// Writes requests as lines, in order (a stream subscription may follow another request on the
/// same connection).
pub async fn send(stream: &mut UnixStream, requests: &[&Request]) -> Result<(), Error> {
    let mut bytes = vec![];
    for request in requests {
        bytes.extend(line(request)?);
    }
    stream
        .write_all(&bytes)
        .await
        .map_err(|e| Error::Io(e.to_string()))
}

/// The next line, read as `T`. No deadline of its own: a stream waits as long as Hyalo is
/// quiet; wrap it in `tokio::time::timeout` where an answer is due.
pub async fn read<T: DeserializeOwned>(
    reader: &mut (impl AsyncBufRead + Unpin),
) -> Result<T, Error> {
    let mut bytes = vec![];
    let n = (&mut *reader)
        .take(MAX_LINE)
        .read_until(b'\n', &mut bytes)
        .await
        .map_err(|e| Error::Io(e.to_string()))?;
    if n == 0 || bytes.last() != Some(&b'\n') {
        return Err(Error::Incomplete);
    }
    serde_json::from_slice(&bytes).map_err(|e| Error::Malformed(e.to_string()))
}

pub async fn reply(reader: &mut (impl AsyncBufRead + Unpin)) -> Result<Response, Error> {
    read::<crate::Reply>(reader).await?.into_result()
}

/// One request, one reply, within the deadline.
pub async fn request(request: &Request) -> Result<Response, Error> {
    tokio::time::timeout(DEADLINE, async {
        let mut stream = connect().await?;
        send(&mut stream, &[request]).await?;
        reply(&mut BufReader::new(stream)).await
    })
    .await
    .map_err(|_| Error::Io("reply deadline".into()))?
}
