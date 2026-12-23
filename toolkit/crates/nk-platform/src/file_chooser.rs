// SPDX-License-Identifier: LGPL-3.0-or-later
//! Asking the person for a file: the `FileChooser` portal
//! (`org.freedesktop.portal.FileChooser`), as `GtkFileDialog` does. The desktop shows the
//! dialog in a process of its own; the app waits for the answer without stopping.
use futures_lite::{StreamExt, future::race};
use std::{
    collections::HashMap,
    future::Future,
    io::Read,
    os::unix::ffi::OsStrExt,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    time::Duration,
};
use zbus::{
    MatchRule, MessageStream, Proxy,
    fdo::DBusProxy,
    message::Type,
    zvariant::{OwnedObjectPath, OwnedValue, Value},
};
type Result<T> = std::result::Result<T, String>;
const PORTAL: &str = "org.freedesktop.portal.Desktop";
const ROOT: &str = "/org/freedesktop/portal/desktop";
const REQUESTS: &str = "/org/freedesktop/portal/desktop/request";
const REQUEST: &str = "org.freedesktop.portal.Request";
static ACTIVE: AtomicBool = AtomicBool::new(false);
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Operation {
    pub mount: u64,
    pub request: u64,
}
/// What a question about files is for.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Ask {
    Open {
        multiple: bool,
    },
    Folder,
    /// Where to save, under a name to propose. With a path, that file's folder and name.
    Save {
        name: String,
        over: Option<PathBuf>,
    },
}

/// A question about files for the person: which to open, or where to save one. The desktop
/// draws it and answers with paths the app may use, sandboxed or not.
#[derive(Clone, Debug, PartialEq, Eq)]
#[must_use]
pub struct FileQuestion {
    title: String,
    ask: Ask,
    accept: Option<String>,
    types: Vec<(String, Vec<String>)>,
    folder: Option<PathBuf>,
}
impl FileQuestion {
    fn new(title: impl Into<String>, ask: Ask) -> Self {
        Self {
            title: title.into(),
            ask,
            accept: None,
            types: vec![],
            folder: None,
        }
    }
    /// One file to open.
    pub fn open(title: impl Into<String>) -> Self {
        Self::new(title, Ask::Open { multiple: false })
    }
    /// One or more files to open.
    pub fn open_many(title: impl Into<String>) -> Self {
        Self::new(title, Ask::Open { multiple: true })
    }
    /// A folder.
    pub fn folder(title: impl Into<String>) -> Self {
        Self::new(title, Ask::Folder)
    }
    /// Where to save a new file, proposing `name`. The desktop asks before one is replaced.
    pub fn save(title: impl Into<String>, name: impl Into<String>) -> Self {
        let (name, over) = (name.into(), None);
        Self::new(title, Ask::Save { name, over })
    }
    /// Where to save another copy of `path`: it opens in its folder, with its name.
    pub fn save_as(title: impl Into<String>, path: impl Into<PathBuf>) -> Self {
        let path = path.into();
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        let (name, over) = (name.into_owned(), Some(path));
        Self::new(title, Ask::Save { name, over })
    }
    /// Files it offers, under a name for them: MIME types (`image/png`, `text/*`) or patterns
    /// (`*.txt`). The first given is the one it opens with. It helps to choose, it does not
    /// promise what is in the file.
    pub fn types<T: Into<String>>(
        mut self,
        label: impl Into<String>,
        types: impl IntoIterator<Item = T>,
    ) -> Self {
        let types = types.into_iter().map(Into::into).collect();
        self.types.push((label.into(), types));
        self
    }
    /// The words of the button that accepts, when "Open" or "Save" would not say it.
    pub fn accept_label(mut self, label: impl Into<String>) -> Self {
        self.accept = Some(label.into());
        self
    }
    /// The folder it opens in. The desktop picks one unless given.
    pub fn start_in(mut self, folder: impl Into<PathBuf>) -> Self {
        self.folder = Some(folder.into());
        self
    }
    fn method(&self) -> &'static str {
        match self.ask {
            Ask::Save { .. } => "SaveFile",
            Ask::Open { .. } | Ask::Folder => "OpenFile",
        }
    }
    fn multiple(&self) -> bool {
        self.ask == Ask::Open { multiple: true }
    }
    /// The portal's options, `handle_token` apart.
    fn options(&self) -> Result<HashMap<&'static str, Value<'static>>> {
        if self.title.is_empty() || self.types.iter().any(|(l, t)| l.is_empty() || t.is_empty()) {
            return Err("a file question needs a title, and a name for each kind of file".into());
        }
        let mut options = HashMap::from([("modal", Value::from(true))]);
        if let Some(accept) = &self.accept {
            options.insert("accept_label", Value::from(accept.clone()));
        }
        if !self.types.is_empty() {
            let filters: Vec<(String, Vec<(u32, String)>)> = self
                .types
                .iter()
                .map(|(label, types)| {
                    let rule = |t: &String| (u32::from(t.contains('/')), t.clone());
                    (label.clone(), types.iter().map(rule).collect())
                })
                .collect();
            options.insert("filters", Value::from(filters));
        }
        if let Some(folder) = &self.folder {
            options.insert("current_folder", Value::from(path_bytes(folder)?));
        }
        match &self.ask {
            Ask::Open { multiple } => {
                options.insert("multiple", Value::from(*multiple));
            }
            Ask::Folder => {
                options.insert("multiple", Value::from(false));
                options.insert("directory", Value::from(true));
            }
            Ask::Save { name, over } => {
                options.insert("current_name", Value::from(name.clone()));
                if let Some(path) = over {
                    options.insert("current_file", Value::from(path_bytes(path)?));
                }
            }
        }
        Ok(options)
    }
}

/// What the person answered to a `FileQuestion`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FileAnswer {
    /// One path, or more for `FileQuestion::open_many`. Never none.
    Chosen(Vec<PathBuf>),
    Cancelled,
    /// The question could not be asked, and why.
    Failed(String),
}
#[derive(Debug, PartialEq, Eq)]
pub enum StartError {
    Busy,
    Failed(String),
}
struct Pending {
    operation: Operation,
    cancel: async_channel::Sender<()>,
    reply: mpsc::Receiver<Result<Option<Vec<PathBuf>>>>,
}
#[derive(Default)]
pub struct Chooser {
    pending: Option<Pending>,
}
impl Chooser {
    pub fn start(
        &mut self,
        connection: &zbus::blocking::Connection,
        operation: Operation,
        parent: &str,
        question: &FileQuestion,
    ) -> std::result::Result<(), StartError> {
        if operation.mount == 0
            || operation.request == 0
            || (!parent.is_empty() && (!parent.starts_with("wayland:") || parent.len() == 8))
        {
            return Err(StartError::Failed("invalid file chooser request".into()));
        }
        let call = Call {
            method: question.method(),
            parent: parent.to_owned(),
            title: question.title.clone(),
            options: question.options().map_err(StartError::Failed)?,
            multiple: question.multiple(),
        };
        if self.pending.is_some()
            || ACTIVE
                .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
                .is_err()
        {
            return Err(StartError::Busy);
        }
        let connection = connection.inner().clone();
        let (cancel, receive) = async_channel::bounded(1);
        let (send, reply) = mpsc::channel();
        let spawned = std::thread::Builder::new()
            .name("file-chooser".into())
            .spawn(move || {
                struct Lease;
                impl Drop for Lease {
                    fn drop(&mut self) {
                        ACTIVE.store(false, Ordering::Release);
                    }
                }
                let lease = Lease;
                let result = async_io::block_on(run(connection, call, receive));
                drop(lease);
                let _ = send.send(result);
            });
        if let Err(e) = spawned {
            ACTIVE.store(false, Ordering::Release);
            return Err(StartError::Failed(format!("starting chooser worker: {e}")));
        }
        self.pending = Some(Pending {
            operation,
            cancel,
            reply,
        });
        Ok(())
    }
    pub fn pending(&self) -> bool {
        self.pending.is_some()
    }
    pub fn poll(&mut self, current: Operation) -> Option<Result<Option<Vec<PathBuf>>>> {
        let pending = self.pending.as_ref()?;
        if current != pending.operation {
            self.cancel();
            return None;
        }
        let result = match pending.reply.try_recv() {
            Ok(v) => v,
            Err(mpsc::TryRecvError::Empty) => return None,
            Err(mpsc::TryRecvError::Disconnected) => Err("file chooser worker stopped".into()),
        };
        self.pending.take();
        Some(result)
    }
    pub fn cancel(&mut self) {
        if let Some(p) = self.pending.take() {
            let _ = p.cancel.try_send(());
        }
    }
}
impl Drop for Chooser {
    fn drop(&mut self) {
        self.cancel();
    }
}
async fn bounded<T>(future: impl Future<Output = Result<T>>) -> Result<T> {
    race(future, async {
        async_io::Timer::after(Duration::from_secs(3)).await;
        Err("file chooser protocol operation timed out".into())
    })
    .await
}
fn error(e: impl std::fmt::Display) -> String {
    e.to_string()
}
async fn close(connection: &zbus::Connection, owner: &str, handle: &str) -> Result<()> {
    bounded(async {
        let p = Proxy::new(connection, owner, handle, REQUEST)
            .await
            .map_err(error)?;
        p.call::<_, _, ()>("Close", &()).await.map_err(error)
    })
    .await
}
struct Call {
    method: &'static str,
    parent: String,
    title: String,
    options: HashMap<&'static str, Value<'static>>,
    multiple: bool,
}
async fn run(
    connection: zbus::Connection,
    call: Call,
    cancel: async_channel::Receiver<()>,
) -> Result<Option<Vec<PathBuf>>> {
    let mut random = [0u8; 16];
    std::fs::File::open("/dev/urandom")
        .and_then(|mut f| f.read_exact(&mut random))
        .map_err(error)?;
    let token = format!(
        "nidara_{}",
        random
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect::<String>()
    );
    let rule = MatchRule::builder()
        .msg_type(Type::Signal)
        .sender("org.freedesktop.DBus")
        .map_err(error)?
        .interface("org.freedesktop.DBus")
        .map_err(error)?
        .member("NameOwnerChanged")
        .map_err(error)?
        .arg(0, PORTAL)
        .map_err(error)?
        .build();
    let mut owners = bounded(async {
        MessageStream::for_match_rule(rule, &connection, Some(8))
            .await
            .map_err(error)
    })
    .await?;
    let bus = bounded(async { DBusProxy::new(&connection).await.map_err(error) }).await?;
    let name = zbus::names::BusName::try_from(PORTAL).map_err(error)?;
    let owner = match bounded(async { bus.get_name_owner(name.clone()).await.map_err(error) }).await
    {
        Ok(owner) => owner,
        Err(_) => {
            bounded(async {
                bus.start_service_by_name(PORTAL.try_into().map_err(error)?, 0)
                    .await
                    .map_err(error)
            })
            .await?;
            bounded(async { bus.get_name_owner(name).await.map_err(error) }).await?
        }
    };
    let rule = MatchRule::builder()
        .msg_type(Type::Signal)
        .sender(owner.as_str())
        .map_err(error)?
        .interface(REQUEST)
        .map_err(error)?
        .member("Response")
        .map_err(error)?
        .path_namespace(REQUESTS)
        .map_err(error)?
        .build();
    let mut responses = bounded(async {
        MessageStream::for_match_rule(rule, &connection, Some(32))
            .await
            .map_err(error)
    })
    .await?;
    let sender = connection
        .unique_name()
        .ok_or("chooser connection has no unique name")?
        .as_str()
        .trim_start_matches(':')
        .replace('.', "_");
    let predicted = format!("{REQUESTS}/{sender}/{token}");
    let mut options = call.options;
    options.insert("handle_token", Value::from(token));
    let result = bounded(async {
        let p = Proxy::new(
            &connection,
            owner.as_str(),
            ROOT,
            "org.freedesktop.portal.FileChooser",
        )
        .await
        .map_err(error)?;
        p.call::<_, _, OwnedObjectPath>(call.method, &(call.parent, call.title, options))
            .await
            .map_err(error)
    })
    .await;
    let handle = match result {
        Ok(handle) => handle,
        Err(e) => {
            let _ = close(&connection, owner.as_str(), &predicted).await;
            return Err(e);
        }
    };
    if !handle.as_str().starts_with(&format!("{REQUESTS}/")) {
        return Err("file chooser returned an invalid request path".into());
    }
    enum Next {
        Response(Option<zbus::Result<zbus::Message>>),
        Owner(Option<zbus::Result<zbus::Message>>),
        Canceled,
    }
    let mut needs_close = true;
    let result = async {
        loop {
            let next = race(
                race(async { Next::Owner(owners.next().await) }, async {
                    Next::Response(responses.next().await)
                }),
                async {
                    let _ = cancel.recv().await;
                    Next::Canceled
                },
            )
            .await;
            match next {
                Next::Canceled => {
                    needs_close = false;
                    close(&connection, owner.as_str(), handle.as_str()).await?;
                    return Ok(None);
                }
                Next::Owner(Some(Ok(message))) => {
                    let (_, old, new): (String, String, String) =
                        message.body().deserialize().map_err(error)?;
                    if old == owner.as_str() && new != owner.as_str() {
                        return Err("file chooser portal owner changed".into());
                    }
                }
                Next::Response(Some(Ok(message))) => {
                    if message
                        .header()
                        .path()
                        .is_none_or(|path| path.as_str() != handle.as_str())
                    {
                        continue;
                    }
                    let current = bounded(async {
                        bus.get_name_owner(PORTAL.try_into().map_err(error)?)
                            .await
                            .map_err(error)
                    })
                    .await?;
                    if current != owner {
                        return Err(
                            "file chooser portal owner changed before response acceptance".into(),
                        );
                    }
                    let (response, values): (u32, HashMap<String, OwnedValue>) =
                        message.body().deserialize().map_err(error)?;
                    needs_close = false;
                    return match response {
                        1 => Ok(None),
                        0 => {
                            let uris = Vec::<String>::try_from(
                                values
                                    .get("uris")
                                    .ok_or("chooser success has no uris")?
                                    .try_clone()
                                    .map_err(error)?,
                            )
                            .map_err(error)?;
                            if uris.is_empty() || (uris.len() > 1 && !call.multiple) {
                                return Err(
                                    "chooser success must contain exactly one file URI".into()
                                );
                            }
                            let paths = uris.iter().map(|uri| file_path(uri));
                            paths.collect::<Result<_>>().map(Some)
                        }
                        _ => Err(format!("file chooser ended with response {response}")),
                    };
                }
                Next::Owner(Some(Err(e))) | Next::Response(Some(Err(e))) => return Err(error(e)),
                Next::Owner(None) | Next::Response(None) => {
                    return Err("file chooser signal stream closed".into());
                }
            }
        }
    }
    .await;
    if result.is_err() && needs_close {
        let _ = close(&connection, owner.as_str(), handle.as_str()).await;
    }
    result
}

/// A path as the portal takes one: its own bytes, ended by a NUL.
fn path_bytes(path: &Path) -> Result<Vec<u8>> {
    let bytes = path.as_os_str().as_bytes();
    if !path.is_absolute() || bytes.contains(&0) {
        return Err("a file question takes absolute paths".into());
    }
    let mut bytes = bytes.to_vec();
    bytes.push(0);
    Ok(bytes)
}

/// A local absolute path as a `file://` URI, the inverse of what a chooser answers: every
/// byte but an unreserved one or `/` escaped. None for a relative path or one with a NUL.
pub fn file_uri(path: &Path) -> Option<String> {
    let bytes = path.as_os_str().as_bytes();
    if !path.is_absolute() || bytes.contains(&0) {
        return None;
    }
    let mut uri = String::from("file://");
    for &b in bytes {
        if b.is_ascii_alphanumeric() || b"/-._~".contains(&b) {
            uri.push(b as char);
        } else {
            uri.push_str(&format!("%{b:02X}"));
        }
    }
    Some(uri)
}

fn file_path(uri: &str) -> Result<PathBuf> {
    let rest = uri
        .strip_prefix("file://")
        .ok_or("chooser URI is not local file://")?;
    let path = rest
        .strip_prefix("localhost/")
        .map(|p| format!("/{p}"))
        .unwrap_or_else(|| rest.to_owned());
    if !path.starts_with('/') || path.contains(['?', '#']) {
        return Err("chooser URI has a remote authority/query/fragment".into());
    }
    let bytes = path.as_bytes();
    let mut decoded = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            let hex = bytes.get(i + 1..i + 3).ok_or("truncated file URI escape")?;
            let text = std::str::from_utf8(hex).map_err(error)?;
            decoded.push(u8::from_str_radix(text, 16).map_err(error)?);
            i += 3;
        } else {
            decoded.push(bytes[i]);
            i += 1;
        }
    }
    if decoded.contains(&0) {
        return Err("chooser URI contains NUL".into());
    }
    let path = PathBuf::from(String::from_utf8(decoded).map_err(error)?);
    if !path.is_absolute() {
        return Err("chooser URI is not absolute".into());
    }
    Ok(path)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_path_uses_filesystem_bytes_and_a_single_terminator() {
        use std::os::unix::ffi::OsStringExt;
        let path = PathBuf::from(std::ffi::OsString::from_vec(
            b"/home/non-utf8-\xff".to_vec(),
        ));
        assert_eq!(path_bytes(&path).unwrap(), b"/home/non-utf8-\xff\0");
        assert!(path_bytes(Path::new("relative")).is_err());
        assert!(path_bytes(Path::new("/a\0b")).is_err());
    }
    #[test]
    fn a_question_says_only_what_it_was_given() {
        let keys = |q: &FileQuestion| {
            let mut keys: Vec<_> = q.options().unwrap().into_keys().collect();
            keys.sort_unstable();
            keys
        };
        let open = FileQuestion::open("Open");
        assert_eq!(keys(&open), ["modal", "multiple"]);
        let save =
            FileQuestion::save_as("Save", "/home/a/b.txt").types("Text", ["text/plain", "*.md"]);
        assert_eq!(save.method(), "SaveFile");
        assert_eq!(
            keys(&save),
            ["current_file", "current_name", "filters", "modal"]
        );
        assert_eq!(
            save.options().unwrap()["filters"],
            Value::from(vec![("Text", vec![(1u32, "text/plain"), (0u32, "*.md")])])
        );
        assert!(FileQuestion::open("").options().is_err());
        assert!(open.clone().types("Text", [""; 0]).options().is_err());
        assert!(open.start_in("relative").options().is_err());
    }
    #[test]
    fn completed_result_cannot_cross_a_mount_and_cancel_retires_pending() {
        let (send, reply) = mpsc::channel();
        send.send(Ok(Some(vec![PathBuf::from("/selected.png")])))
            .unwrap();
        let (cancel, _) = async_channel::bounded(1);
        let mut chooser = Chooser {
            pending: Some(Pending {
                operation: Operation {
                    mount: 1,
                    request: 2,
                },
                cancel,
                reply,
            }),
        };
        assert_eq!(
            chooser.poll(Operation {
                mount: 2,
                request: 2
            }),
            None,
            "completed chooser result crossed mounts"
        );
        assert!(!chooser.pending());
    }
    #[test]
    fn a_path_becomes_the_uri_a_chooser_would_answer_for_it() {
        for path in [
            "/home/a/Picture #?.png",
            "/home/a/日.png",
            "/a/100%.svg",
            "/plain/icon.png",
        ] {
            let uri = file_uri(Path::new(path)).unwrap();
            assert!(!uri[7..].contains(['#', '?', ' ']), "{uri}");
            assert_eq!(file_path(&uri).unwrap(), PathBuf::from(path));
        }
        assert_eq!(
            file_uri(Path::new("/home/a/b c.png")).as_deref(),
            Some("file:///home/a/b%20c.png")
        );
        assert_eq!(file_uri(Path::new("relative.png")), None);
    }
    #[test]
    fn local_uri_decoding_does_not_reinterpret_encoded_path_bytes_as_uri_syntax() {
        assert_eq!(
            file_path("file:///home/a/Picture%20%23%3F.png").unwrap(),
            PathBuf::from("/home/a/Picture #?.png")
        );
        assert_eq!(
            file_path("file://localhost/home/a/%E6%97%A5.png").unwrap(),
            PathBuf::from("/home/a/日.png")
        );
        for uri in [
            "https://example.com/a",
            "file://remote/home/a",
            "file:///a?x",
            "file:///a#x",
            "file:///a%00",
            "file:///a%ff",
            "file:///a%",
            "file://relative",
        ] {
            assert!(file_path(uri).is_err(), "{uri}");
        }
    }
}
