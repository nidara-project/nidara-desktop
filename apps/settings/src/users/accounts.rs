// SPDX-License-Identifier: GPL-3.0-or-later
//! The accounts of this machine, read and changed through AccountsService
//! (`org.freedesktop.Accounts`, system bus), as GNOME Settings does and as the login screen
//! reads them, so a change made here or anywhere else shows in both.
//!
//! polkit decides who may do what, measured on accountsservice 26.27: a person's own name
//! and picture need nothing (`change-own-user-data`, yes); everything about another
//! account asks for an administrator's password (`user-administration`, auth_admin_keep).
//! Those calls carry ALLOW_INTERACTIVE_AUTH, so polkit asks through the session's agent
//! (#1192) while the call waits, and they are given no time limit.
//!
//! AccountsService lists the accounts it has cached, and caches one when it is looked up:
//! every `/etc/passwd` uid in the human range is looked up so that an account made with
//! `useradd` and never logged in is listed too. It follows `/etc/passwd` itself and says so
//! by signal; any signal from it makes the worker read again.
//!
//! The worker lives as long as its `Watch`: the page starts one when it is shown.
use futures_lite::{StreamExt, future::race};
use image::{RgbaImage, imageops::FilterType};
use nk_render::Raster;
use std::{
    collections::{BTreeSet, HashMap},
    ffi::{CStr, c_char, c_int, c_ulong, c_void},
    future::Future,
    path::{Path, PathBuf},
    sync::{Arc, mpsc},
    time::{Duration, SystemTime},
};
use zbus::{
    Connection,
    proxy::{CacheProperties, MethodFlags},
    zvariant::{OwnedObjectPath, OwnedValue},
};

const BUS: &str = "org.freedesktop.Accounts";
const PATH: &str = "/org/freedesktop/Accounts";
const ACCOUNTS: &str = "org.freedesktop.Accounts";
const USER: &str = "org.freedesktop.Accounts.User";
/// The side of the picture written for a person: AccountsService refuses an icon over
/// 1 MiB, and a PNG this size of a photograph stays well under it.
pub const PICTURE: u32 = 256;
/// The side the avatars are decoded at: the largest one Users draws (112), at 1.14×.
const SHOWN: u32 = 128;
/// AccountsService's own cap on an icon file; one past it is not ours.
const ICON_BYTES: u64 = 1 << 20;
/// Human accounts, as `useradd` numbers them (login.defs UID_MIN..UID_MAX).
const HUMAN: std::ops::Range<u32> = 1000..60000;

/// One account as Users shows it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Person {
    pub uid: u32,
    /// The login name.
    pub user: String,
    /// The full name; the login name when it has none.
    pub name: String,
    pub admin: bool,
    /// The picture's identifier among the window's pictures; none draws the default glyph.
    pub picture: Option<String>,
}

/// What is true of the accounts now.
#[derive(Clone, Debug, Default)]
pub struct Facts {
    /// Read after the change of this sequence was made, and every one before it.
    pub after: u64,
    /// False when AccountsService cannot be reached.
    pub reachable: bool,
    pub you: Option<Person>,
    /// By name.
    pub others: Vec<Person>,
    /// The decoded pictures, by `Person::picture`.
    pub pictures: HashMap<String, Arc<Raster>>,
}

/// A password as `crypt(3)` hashes it, the only form AccountsService takes one in. Wiped on
/// drop.
pub struct Crypted(String);

impl Crypted {
    /// Hashed with libcrypt's preferred method and fresh salt (yescrypt on Arch).
    pub fn new(password: &nk::Secret) -> Result<Self, String> {
        let mut out = Err("the password could not be passed to crypt".to_owned());
        password.with_c_str(|phrase| out = hash(phrase));
        out.map(Self)
    }
}

impl Drop for Crypted {
    fn drop(&mut self) {
        let mut bytes = std::mem::take(&mut self.0).into_bytes();
        // SAFETY: the pointer and length are the vector's own bytes.
        unsafe { libc::explicit_bzero(bytes.as_mut_ptr().cast(), bytes.len()) };
    }
}

impl std::fmt::Debug for Crypted {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Crypted(…)")
    }
}

#[link(name = "crypt")]
unsafe extern "C" {
    fn crypt_gensalt_rn(
        prefix: *const c_char,
        count: c_ulong,
        rbytes: *const c_char,
        nrbytes: c_int,
        output: *mut c_char,
        output_size: c_int,
    ) -> *mut c_char;
    fn crypt_ra(
        phrase: *const c_char,
        setting: *const c_char,
        data: *mut *mut c_void,
        size: *mut c_int,
    ) -> *mut c_char;
}

/// libxcrypt's `CRYPT_GENSALT_OUTPUT_SIZE`.
const SETTING: usize = 192;

fn hash(phrase: &CStr) -> Result<String, String> {
    let mut setting = [0 as c_char; SETTING];
    // SAFETY: a null prefix and count ask for the default method; a null rbytes asks
    // libcrypt for its own random bytes; the output buffer is ours and its size is given.
    let salt = unsafe {
        crypt_gensalt_rn(
            std::ptr::null(),
            0,
            std::ptr::null(),
            0,
            setting.as_mut_ptr(),
            SETTING as c_int,
        )
    };
    if salt.is_null() {
        return Err("crypt could not make a salt".into());
    }
    let mut data: *mut c_void = std::ptr::null_mut();
    let mut size: c_int = 0;
    // SAFETY: both strings are NUL-terminated; crypt_ra allocates `data` (freed below) and
    // returns a pointer into it, or null.
    let out = unsafe { crypt_ra(phrase.as_ptr(), setting.as_ptr(), &mut data, &mut size) };
    let result = if out.is_null() {
        Err("crypt failed".to_owned())
    } else {
        // SAFETY: a non-null result is a NUL-terminated string inside `data`.
        match unsafe { CStr::from_ptr(out) }.to_str() {
            Ok(hashed) if !hashed.starts_with('*') && hashed.starts_with('$') => {
                Ok(hashed.to_owned())
            }
            _ => Err("crypt failed".to_owned()),
        }
    };
    if !data.is_null() {
        // SAFETY: `data` and `size` are what crypt_ra allocated; it holds the phrase.
        unsafe {
            libc::explicit_bzero(data, usize::try_from(size).unwrap_or(0));
            libc::free(data);
        }
    }
    result
}

/// A change asked of the worker.
#[derive(Debug)]
pub enum Change {
    /// Your full name.
    Name(String),
    /// Your picture: this square of `image`, written to `~/.face` and given to AccountsService.
    Photo {
        image: Arc<RgbaImage>,
        crop: nk::Crop,
    },
    Admin(u32, bool),
    Password(u32, Crypted),
    Create {
        user: String,
        name: String,
        admin: bool,
        password: Option<Crypted>,
    },
    /// The account and its home folder.
    Delete(u32),
}

/// Why a change was not made.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Failure {
    /// polkit said no: nobody gave an administrator's password.
    Denied,
    /// The login name is taken.
    Exists,
    /// The account was made, with this uid, but its password could not be set.
    Unset(u32),
    Other(String),
}

#[derive(Debug)]
pub enum Event {
    Facts(Facts),
    /// The change of `sequence` was made (the new account's uid, for Create) or not. The
    /// facts after it come first.
    Done {
        sequence: u64,
        result: Result<Option<u32>, Failure>,
    },
}

/// The accounts followed while Users is shown. Dropping it ends the worker.
pub struct Watch {
    asks: async_channel::Sender<(u64, Change)>,
    events: mpsc::Receiver<Event>,
}

impl Watch {
    pub fn start() -> Option<Self> {
        let (asks, asked) = async_channel::unbounded();
        let (send, events) = mpsc::channel();
        std::thread::Builder::new()
            .name("users".into())
            .spawn(move || async_io::block_on(run(asked, send)))
            .map_err(|e| eprintln!("nidara-settings-view: users worker: {e}"))
            .ok()?;
        Some(Self { asks, events })
    }

    /// Asks for a change; false when the worker is gone.
    pub fn ask(&self, sequence: u64, change: Change) -> bool {
        self.asks.try_send((sequence, change)).is_ok()
    }

    /// What the worker said since last asked.
    pub fn events(&self) -> Vec<Event> {
        self.events.try_iter().collect()
    }
}

async fn bounded<T>(future: impl Future<Output = Result<T, Failure>>) -> Result<T, Failure> {
    race(future, async {
        async_io::Timer::after(Duration::from_secs(5)).await;
        Err(Failure::Other("AccountsService did not answer".into()))
    })
    .await
}

fn failure(error: zbus::Error) -> Failure {
    match &error {
        zbus::Error::MethodError(name, text, _) => match name.as_str() {
            "org.freedesktop.Accounts.Error.PermissionDenied"
            | "org.freedesktop.DBus.Error.AccessDenied"
            | "org.freedesktop.DBus.Error.InteractiveAuthorizationRequired" => Failure::Denied,
            "org.freedesktop.Accounts.Error.UserExists" => Failure::Exists,
            _ => Failure::Other(text.clone().unwrap_or_else(|| name.to_string())),
        },
        _ => Failure::Other(error.to_string()),
    }
}

async fn proxy<'a>(
    conn: &Connection,
    path: &'a str,
    iface: &'a str,
) -> Result<zbus::Proxy<'a>, Failure> {
    zbus::proxy::Builder::<zbus::Proxy>::new(conn)
        .destination(BUS)
        .and_then(|b| b.path(path))
        .and_then(|b| b.interface(iface))
        .map_err(failure)?
        .cache_properties(CacheProperties::No)
        .build()
        .await
        .map_err(failure)
}

/// A call that may ask for an administrator's password: no time limit, polkit's prompt
/// is open while it waits.
async fn asking<B, R>(
    conn: &Connection,
    path: &str,
    iface: &str,
    method: &str,
    body: &B,
) -> Result<R, Failure>
where
    B: serde::Serialize + zbus::zvariant::DynamicType,
    R: for<'d> zbus::zvariant::DynamicDeserialize<'d>,
{
    proxy(conn, path, iface)
        .await?
        .call_with_flags::<_, _, R>(method, MethodFlags::AllowInteractiveAuth.into(), body)
        .await
        .map_err(failure)?
        .ok_or_else(|| Failure::Other(format!("{method} gave no reply")))
}

/// A call that asks nobody, bounded.
async fn call<B, R>(
    conn: &Connection,
    path: &str,
    iface: &str,
    method: &str,
    body: &B,
) -> Result<R, Failure>
where
    B: serde::Serialize + zbus::zvariant::DynamicType,
    R: for<'d> zbus::zvariant::DynamicDeserialize<'d>,
{
    bounded(async {
        conn.call_method(Some(BUS), path, Some(iface), method, body)
            .await
            .map_err(failure)?
            .body()
            .deserialize::<R>()
            .map_err(|e| Failure::Other(e.to_string()))
    })
    .await
}

/// The human uids `/etc/passwd` lists.
fn passwd_uids(text: &str) -> BTreeSet<u32> {
    text.lines()
        .filter_map(|line| line.split(':').nth(2)?.parse().ok())
        .filter(|uid| HUMAN.contains(uid))
        .collect()
}

async fn user_path(conn: &Connection, uid: u32) -> Result<OwnedObjectPath, Failure> {
    call(conn, PATH, ACCOUNTS, "FindUserById", &(i64::from(uid),)).await
}

/// A picture file as last decoded: its identity on disk, and what it was decoded to.
struct Decoded {
    stamp: (SystemTime, u64),
    id: String,
    raster: Arc<Raster>,
}

/// The decoded avatars, by file; one is decoded again only when its file changes.
#[derive(Default)]
struct Pictures(HashMap<PathBuf, Decoded>);

impl Pictures {
    fn get(&mut self, uid: u32, path: &Path) -> Option<(String, Arc<Raster>)> {
        let meta = std::fs::metadata(path).ok().filter(|m| m.is_file())?;
        let stamp = (meta.modified().ok()?, meta.len());
        if let Some(d) = self.0.get(path).filter(|d| d.stamp == stamp) {
            return Some((d.id.clone(), d.raster.clone()));
        }
        let image = crate::image_load::decode_whole(
            path,
            crate::image_load::Budget {
                encoded_bytes: ICON_BYTES,
                decoded_bytes: 64 << 20,
            },
        )
        .map_err(|e| eprintln!("nidara-settings-view: users: {}: {e}", path.display()))
        .ok()?;
        let small = image
            .resize_to_fill(SHOWN, SHOWN, FilterType::Triangle)
            .into_rgba8();
        let (w, h) = small.dimensions();
        let raster = Arc::new(
            Raster::from_rgba(w.try_into().ok()?, h.try_into().ok()?, small.into_raw()).ok()?,
        );
        let nanos = stamp
            .0
            .duration_since(SystemTime::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        let id = format!("users/picture/{uid}/{nanos}/{}", stamp.1);
        self.0.insert(
            path.to_owned(),
            Decoded {
                stamp,
                id: id.clone(),
                raster: raster.clone(),
            },
        );
        Some((id, raster))
    }
}

fn text(props: &HashMap<String, OwnedValue>, key: &str) -> String {
    props
        .get(key)
        .and_then(|v| String::try_from(v.clone()).ok())
        .unwrap_or_default()
}

/// Every human account AccountsService knows, read now.
async fn read(conn: &Connection, me: u32, pictures: &mut Pictures) -> Result<Facts, Failure> {
    let mut paths: BTreeSet<String> =
        call::<_, Vec<OwnedObjectPath>>(conn, PATH, ACCOUNTS, "ListCachedUsers", &())
            .await?
            .into_iter()
            .map(|p| p.to_string())
            .collect();
    let listed = std::fs::read_to_string("/etc/passwd").unwrap_or_default();
    for uid in passwd_uids(&listed) {
        // An account AccountsService refuses (a system one) is simply not listed.
        if let Ok(path) = user_path(conn, uid).await {
            paths.insert(path.to_string());
        }
    }
    let mut facts = Facts {
        reachable: true,
        ..Facts::default()
    };
    for path in paths {
        let props: HashMap<String, OwnedValue> = match call(
            conn,
            &path,
            "org.freedesktop.DBus.Properties",
            "GetAll",
            &(USER,),
        )
        .await
        {
            Ok(props) => props,
            // Deleted between the list and now.
            Err(_) => continue,
        };
        let flag = |key: &str| {
            props
                .get(key)
                .and_then(|v| bool::try_from(v.clone()).ok())
                .unwrap_or(false)
        };
        let Some(uid) = props
            .get("Uid")
            .and_then(|v| u64::try_from(v.clone()).ok())
            .and_then(|uid| u32::try_from(uid).ok())
        else {
            continue;
        };
        if flag("SystemAccount") || !(HUMAN.contains(&uid) || uid == me) {
            continue;
        }
        let user = text(&props, "UserName");
        let real = text(&props, "RealName");
        let icon = text(&props, "IconFile");
        let picture = (!icon.is_empty())
            .then(|| pictures.get(uid, Path::new(&icon)))
            .flatten()
            .map(|(id, raster)| {
                facts.pictures.insert(id.clone(), raster);
                id
            });
        let person = Person {
            uid,
            name: if real.trim().is_empty() {
                user.clone()
            } else {
                real
            },
            user,
            admin: props
                .get("AccountType")
                .and_then(|v| i32::try_from(v.clone()).ok())
                == Some(1),
            picture,
        };
        if uid == me {
            facts.you = Some(person);
        } else {
            facts.others.push(person);
        }
    }
    facts
        .others
        .sort_by_cached_key(|p| (p.name.to_lowercase(), p.user.clone()));
    Ok(facts)
}

/// The square of `image` a person chose, at most `PICTURE` across, written where a session
/// looks for its picture (`~/.face`). Replaced whole, never half-written.
fn write_face(image: &RgbaImage, crop: nk::Crop, home: &Path) -> Result<PathBuf, String> {
    let [x, y, side] = crop.pixels(image.dimensions());
    if side == 0 {
        return Err("an empty square".into());
    }
    let square = image::imageops::crop_imm(image, x, y, side, side).to_image();
    let square = if side > PICTURE {
        image::imageops::resize(&square, PICTURE, PICTURE, FilterType::Lanczos3)
    } else {
        square
    };
    let face = home.join(".face");
    let partial = home.join(".face.nidara-new");
    square
        .save_with_format(&partial, image::ImageFormat::Png)
        .map_err(|e| format!("writing {}: {e}", partial.display()))?;
    std::fs::rename(&partial, &face).map_err(|e| {
        let _ = std::fs::remove_file(&partial);
        format!("replacing {}: {e}", face.display())
    })?;
    Ok(face)
}

async fn change(conn: &Connection, me: u32, c: Change) -> Result<Option<u32>, Failure> {
    match c {
        Change::Name(name) => {
            let path = user_path(conn, me).await?;
            asking::<_, ()>(conn, path.as_str(), USER, "SetRealName", &(name,)).await?;
            Ok(None)
        }
        Change::Photo { image, crop } => {
            // Here, on the worker's own thread: a few hundred milliseconds for a large photo.
            let home = std::env::var_os("HOME").ok_or(Failure::Other("no HOME".into()))?;
            let face = write_face(&image, crop, Path::new(&home)).map_err(Failure::Other)?;
            let path = user_path(conn, me).await?;
            let face = face.to_string_lossy().into_owned();
            asking::<_, ()>(conn, path.as_str(), USER, "SetIconFile", &(face,)).await?;
            Ok(None)
        }
        Change::Admin(uid, admin) => {
            let path = user_path(conn, uid).await?;
            asking::<_, ()>(
                conn,
                path.as_str(),
                USER,
                "SetAccountType",
                &(i32::from(admin),),
            )
            .await?;
            Ok(None)
        }
        Change::Password(uid, crypted) => {
            let path = user_path(conn, uid).await?;
            asking::<_, ()>(
                conn,
                path.as_str(),
                USER,
                "SetPassword",
                &(crypted.0.as_str(), ""),
            )
            .await?;
            Ok(None)
        }
        Change::Create {
            user,
            name,
            admin,
            password,
        } => {
            let path: OwnedObjectPath = asking(
                conn,
                PATH,
                ACCOUNTS,
                "CreateUser",
                &(user.as_str(), name.as_str(), i32::from(admin)),
            )
            .await?;
            let uid: u64 = call::<_, OwnedValue>(
                conn,
                path.as_str(),
                "org.freedesktop.DBus.Properties",
                "Get",
                &(USER, "Uid"),
            )
            .await
            .ok()
            .and_then(|v| u64::try_from(v).ok())
            .ok_or_else(|| Failure::Other("the new account has no uid".into()))?;
            let uid = u32::try_from(uid).map_err(|e| Failure::Other(e.to_string()))?;
            // Without one the account is made locked, as Users says it will be.
            if let Some(crypted) = password {
                asking::<_, ()>(
                    conn,
                    path.as_str(),
                    USER,
                    "SetPassword",
                    &(crypted.0.as_str(), ""),
                )
                .await
                .map_err(|_| Failure::Unset(uid))?;
            }
            Ok(Some(uid))
        }
        Change::Delete(uid) => {
            asking::<_, ()>(conn, PATH, ACCOUNTS, "DeleteUser", &(i64::from(uid), true)).await?;
            Ok(None)
        }
    }
}

/// The accounts now; unreachable when they cannot be read.
async fn facts(conn: Option<&Connection>, me: u32, pictures: &mut Pictures, after: u64) -> Facts {
    let read = match conn {
        Some(conn) => read(conn, me, pictures).await,
        None => Err(Failure::Other("no system bus".into())),
    };
    match read {
        Ok(facts) => Facts { after, ..facts },
        Err(f) => {
            eprintln!("nidara-settings-view: users: reading the accounts: {f:?}");
            Facts {
                after,
                ..Facts::default()
            }
        }
    }
}

async fn run(asked: async_channel::Receiver<(u64, Change)>, send: mpsc::Sender<Event>) {
    // SAFETY: getuid has no arguments or preconditions.
    let me = unsafe { libc::getuid() };
    let conn = race(
        async { Connection::system().await.map_err(|e| e.to_string()) },
        async {
            async_io::Timer::after(Duration::from_secs(3)).await;
            Err("the system bus did not answer".into())
        },
    )
    .await
    .map_err(|e| eprintln!("nidara-settings-view: users: {e}"))
    .ok();
    let mut signals = match &conn {
        Some(conn) => {
            // The service and its users' objects, whoever owns the name now.
            let rule = zbus::MatchRule::builder()
                .msg_type(zbus::message::Type::Signal)
                .path_namespace(PATH)
                .map(|r| r.build());
            match rule {
                Ok(rule) => zbus::MessageStream::for_match_rule(rule, conn, Some(64))
                    .await
                    .map_err(|e| eprintln!("nidara-settings-view: users: {e}"))
                    .ok(),
                Err(_) => None,
            }
        }
        None => None,
    };
    let mut pictures = Pictures::default();
    let mut after = 0;
    if send
        .send(Event::Facts(
            facts(conn.as_ref(), me, &mut pictures, after).await,
        ))
        .is_err()
    {
        return;
    }
    enum Next {
        Ask(Option<(u64, Change)>),
        Signal(Option<zbus::Result<zbus::Message>>),
    }
    loop {
        let next = race(async { Next::Ask(asked.recv().await.ok()) }, async {
            match &mut signals {
                Some(stream) => Next::Signal(stream.next().await),
                None => std::future::pending().await,
            }
        })
        .await;
        let done = match next {
            // The page went away.
            Next::Ask(None) => return,
            Next::Ask(Some((sequence, c))) => {
                let result = match &conn {
                    Some(conn) => change(conn, me, c).await,
                    None => Err(Failure::Other("no system bus".into())),
                };
                if let Err(f) = &result {
                    eprintln!("nidara-settings-view: users: a change: {f:?}");
                }
                after = sequence;
                Some(Event::Done { sequence, result })
            }
            Next::Signal(None) => {
                signals = None;
                continue;
            }
            Next::Signal(Some(_)) => {
                // One change is told in several signals (Changed, PropertiesChanged on the
                // user, UserAdded on the service): let them land, then read once.
                if let Some(stream) = &mut signals {
                    while race(async { stream.next().await.is_some() }, async {
                        async_io::Timer::after(Duration::from_millis(100)).await;
                        false
                    })
                    .await
                    {}
                }
                None
            }
        };
        if send
            .send(Event::Facts(
                facts(conn.as_ref(), me, &mut pictures, after).await,
            ))
            .is_err()
        {
            return;
        }
        if let Some(done) = done
            && send.send(done).is_err()
        {
            return;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_human_range_of_passwd_is_looked_up() {
        let passwd = "root:x:0:0::/root:/bin/bash\n\
                      bin:x:1:1::/:/usr/bin/nologin\n\
                      angel:x:1000:1000:Angel:/home/angel:/bin/bash\n\
                      jane:x:1001:1001::/home/jane:/bin/zsh\n\
                      nobody:x:65534:65534:Kernel Overflow User:/:/usr/bin/nologin\n\
                      broken line\n";
        assert_eq!(passwd_uids(passwd), BTreeSet::from([1000, 1001]));
    }

    #[test]
    fn a_password_is_hashed_with_fresh_salt_and_checks_against_itself() {
        let phrase = c"correct horse";
        let first = hash(phrase).unwrap();
        let second = hash(phrase).unwrap();
        assert!(first.starts_with('$'), "{first}");
        assert_ne!(first, second, "each hash has its own salt");
        // Hashing again with the stored hash as the setting gives the same hash: what
        // pam_unix does to check it.
        let setting = std::ffi::CString::new(first.clone()).unwrap();
        let mut data: *mut c_void = std::ptr::null_mut();
        let mut size: c_int = 0;
        // SAFETY: as in `hash`; freed below.
        let again = unsafe { crypt_ra(phrase.as_ptr(), setting.as_ptr(), &mut data, &mut size) };
        assert!(!again.is_null());
        // SAFETY: non-null, NUL-terminated inside `data`.
        let again = unsafe { CStr::from_ptr(again) }
            .to_str()
            .unwrap()
            .to_owned();
        // SAFETY: allocated by crypt_ra.
        unsafe { libc::free(data) };
        assert_eq!(again, first);
    }

    #[test]
    fn the_chosen_square_is_written_small_enough_for_accounts_service() {
        let dir = std::env::temp_dir().join(format!("nk-users-face-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut image = RgbaImage::new(1200, 800);
        for (x, _, p) in image.enumerate_pixels_mut() {
            *p = if x < 600 {
                image::Rgba([255, 0, 0, 255])
            } else {
                image::Rgba([0, 0, 255, 255])
            };
        }
        // The right half's square: blue only.
        let face = write_face(
            &image,
            nk::Crop {
                x: 700.,
                y: 100.,
                side: 400.,
            },
            &dir,
        )
        .unwrap();
        assert_eq!(face, dir.join(".face"));
        // No extension: read as the login screen does, by its contents.
        let written = image::ImageReader::open(&face)
            .unwrap()
            .with_guessed_format()
            .unwrap()
            .decode()
            .unwrap()
            .into_rgba8();
        assert_eq!(written.dimensions(), (PICTURE, PICTURE));
        assert!(written.pixels().all(|p| p.0 == [0, 0, 255, 255]));
        assert!(std::fs::metadata(&face).unwrap().len() < ICON_BYTES);
        assert!(!dir.join(".face.nidara-new").exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn accounts_service_refusals_read_as_what_they_mean() {
        let error = |name: &str| {
            zbus::Error::MethodError(
                zbus::names::OwnedErrorName::try_from(name).unwrap(),
                Some("text".into()),
                zbus::message::Message::method_call("/", "Ping")
                    .unwrap()
                    .build(&())
                    .unwrap(),
            )
        };
        assert_eq!(
            failure(error("org.freedesktop.Accounts.Error.PermissionDenied")),
            Failure::Denied
        );
        assert_eq!(
            failure(error("org.freedesktop.Accounts.Error.UserExists")),
            Failure::Exists
        );
        assert_eq!(
            failure(error("org.freedesktop.Accounts.Error.Failed")),
            Failure::Other("text".into())
        );
    }
}
