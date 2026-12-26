// SPDX-License-Identifier: GPL-3.0-or-later
//! The disks of the computer and those plugged into it, as UDisks2 tells of them: which there
//! are, mounting one and letting one go. Never on the window's thread: a disk takes its time.
use nk::files::{Location, Place, PlaceKind};
use std::{
    collections::HashMap,
    ffi::OsString,
    os::unix::ffi::OsStringExt,
    path::{Path, PathBuf},
    sync::mpsc::{Receiver, channel},
    time::Duration,
};
use zbus::{
    blocking::{Connection, MessageIterator, fdo::ObjectManagerProxy},
    zvariant::{ObjectPath, OwnedObjectPath, OwnedValue, Value},
};

const SERVICE: &str = "org.freedesktop.UDisks2";
const BLOCK: &str = "org.freedesktop.UDisks2.Block";
const FILES: &str = "org.freedesktop.UDisks2.Filesystem";
const DRIVE: &str = "org.freedesktop.UDisks2.Drive";

type Facts = HashMap<String, OwnedValue>;
type Objects = HashMap<OwnedObjectPath, HashMap<String, Facts>>;

#[derive(Clone, Debug, PartialEq)]
pub struct Drive {
    /// What UDisks2 calls it.
    pub id: String,
    pub name: String,
    /// Where it is mounted, if it is.
    pub path: Option<PathBuf>,
    pub removable: bool,
}

impl From<&Drive> for Place {
    fn from(drive: &Drive) -> Self {
        Self {
            kind: PlaceKind::Drive,
            name: drive.name.clone(),
            location: match &drive.path {
                Some(path) => Location::Local(path.clone()),
                None => Location::Unmounted(drive.id.clone()),
            },
            removable: drive.removable && drive.path.is_some(),
        }
    }
}

/// Why a disk could not be mounted or let go.
#[derive(Debug, PartialEq)]
pub enum Refusal {
    /// The person closed the question about it.
    Dismissed,
    Busy,
    Other(String),
}
impl From<zbus::Error> for Refusal {
    fn from(error: zbus::Error) -> Self {
        let zbus::Error::MethodError(name, words, _) = &error else {
            return Self::Other(error.to_string());
        };
        match name.rsplit('.').next() {
            Some("NotAuthorizedDismissed") => Self::Dismissed, // check: allow, an error's name
            Some("DeviceBusy") => Self::Busy,                  // check: allow, an error's name
            _ => Self::Other(words.clone().unwrap_or_else(|| name.to_string())),
        }
    }
}

fn get<'a, T: TryFrom<&'a Value<'a>>>(facts: &'a Facts, key: &str) -> Option<T> {
    T::try_from(&**facts.get(key)?).ok()
}
fn yes(facts: &Facts, key: &str) -> bool {
    get(facts, key).unwrap_or(false)
}
fn text<'a>(facts: &'a Facts, key: &str) -> &'a str {
    get(facts, key).unwrap_or_default()
}
fn object(facts: &Facts, key: &str) -> Option<OwnedObjectPath> {
    get::<&ObjectPath<'_>>(facts, key).map(|p| p.to_owned().into())
}
fn mounts(files: &Facts) -> Vec<PathBuf> {
    let points = files.get("MountPoints").and_then(|v| v.try_clone().ok()); // check: allow, a key
    let points: Vec<Vec<u8>> = points.and_then(|v| v.try_into().ok()).unwrap_or_default();
    let path = |mut bytes: Vec<u8>| {
        bytes.truncate(bytes.iter().position(|b| *b == 0).unwrap_or(bytes.len()));
        PathBuf::from(OsString::from_vec(bytes))
    };
    points.into_iter().map(path).collect()
}

/// A disk's size as it is sold, in thousands and whole: 16 GB.
pub fn sold_as(bytes: u64) -> String {
    let units = [(1e12, "TB"), (1e9, "GB"), (1e6, "MB")]; // check: allow, units
    let size = bytes as f64;
    let (unit, name) = units
        .into_iter()
        .find(|u| size >= u.0 * 0.95)
        .unwrap_or(units[2]);
    format!("{} {name}", (size / unit).round())
}

/// Where the person's disks are mounted. The system's own folders are not theirs to browse as
/// a disk.
fn is_theirs(path: &Path, home: &Path) -> bool {
    let roots = ["/run/media", "/media", "/mnt"].map(Path::new);
    roots.iter().any(|root| path.starts_with(root)) || (path.starts_with(home) && path != home)
}

/// Those a person sees: what is plugged in, mounted or not, and the disks of the computer that
/// are mounted for them. `sized` names one that has no name, by its size.
fn of(objects: &Objects, home: &Path, sized: impl Fn(u64) -> String) -> Vec<Drive> {
    let mut drives: Vec<_> = (objects.iter())
        .filter_map(|(id, faces)| {
            let (block, files) = (faces.get(BLOCK)?, faces.get(FILES)?);
            // check: allow, keys
            let system = yes(block, "HintSystem");
            let path = mounts(files);
            let mounted = !path.is_empty();
            let path = path.into_iter().find(|p| is_theirs(p, home));
            // check: allow, keys
            if yes(block, "HintIgnore") || (path.is_none() && (system || mounted)) {
                return None;
            }
            // check: allow, keys
            let named = ["HintName", "IdLabel"].map(|key| text(block, key));
            Some(Drive {
                id: id.to_string(),
                name: named.into_iter().find(|n| !n.is_empty()).map_or_else(
                    || sized(get(block, "Size").unwrap_or(0)), // check: allow, a key
                    str::to_owned,
                ),
                path,
                removable: !system,
            })
        })
        .collect();
    drives.sort_by_key(|d| (d.name.to_lowercase(), d.id.clone()));
    drives
}

fn objects(bus: &Connection) -> zbus::Result<Objects> {
    let manager = ObjectManagerProxy::builder(bus)
        .destination(SERVICE)?
        .path("/org/freedesktop/UDisks2")?
        .build()?;
    let found = manager.get_managed_objects()?;
    Ok(found
        .into_iter()
        .map(|(id, faces)| {
            let faces = faces.into_iter().map(|(name, facts)| {
                let facts = facts.into_iter().map(|(k, v)| (k.to_string(), v)).collect();
                (name.to_string(), facts)
            });
            (id, faces.collect())
        })
        .collect())
}

/// The drives now, and again each time they change. Nothing comes where UDisks2 is not there.
pub fn watch(
    home: PathBuf,
    sized: impl Fn(u64) -> String + Send + 'static,
) -> Receiver<Vec<Drive>> {
    let (send, drives) = channel();
    let follow = move || -> zbus::Result<()> {
        let bus = Connection::system()?;
        let rule = zbus::MatchRule::builder()
            .msg_type(zbus::message::Type::Signal)
            .sender(SERVICE)?
            .build();
        let signals = MessageIterator::for_match_rule(rule, &bus, None)?;
        let (stir, stirred) = channel();
        std::thread::Builder::new()
            .name("files-drives-news".into())
            .spawn(move || {
                for _ in signals.flatten() {
                    if stir.send(()).is_err() {
                        return;
                    }
                }
            })?;
        let mut last = None;
        loop {
            // One that fails now is read again at the next change.
            if let Ok(objects) = objects(&bus) {
                let now = of(&objects, &home, &sized);
                if last.as_ref() != Some(&now) {
                    if send.send(now.clone()).is_err() {
                        return Ok(());
                    }
                    last = Some(now);
                }
            }
            if stirred.recv().is_err() {
                return Ok(());
            }
            // Plugging one in is a burst: read once for all of it.
            std::thread::sleep(Duration::from_millis(150));
            while stirred.try_recv().is_ok() {}
        }
    };
    let started = std::thread::Builder::new()
        .name("files-drives".into())
        .spawn(move || {
            if let Err(e) = follow() {
                eprintln!("nidara-files: the disks are not followed: {e}");
            }
        });
    if let Err(e) = started {
        eprintln!("nidara-files: the disks are not followed: {e}");
    }
    drives
}

fn call(bus: &Connection, id: &str, face: &str, method: &str) -> zbus::Result<zbus::Message> {
    let options: HashMap<&str, Value<'_>> = HashMap::new();
    bus.call_method(Some(SERVICE), id, Some(face), method, &(options,))
}

/// Mounts it where the person's disks go, and says where. The system may ask them first.
pub fn mount(id: &str) -> Result<PathBuf, Refusal> {
    let bus = Connection::system()?;
    let done = call(&bus, id, FILES, "Mount")?; // check: allow, a method's name
    let path: String = done.body().deserialize()?;
    Ok(path.into())
}

/// Unmounts all that is on the disk `id` is in, which writes what was waiting, and turns the
/// disk off where it can be.
pub fn eject(id: &str) -> Result<(), Refusal> {
    let bus = Connection::system()?;
    let all = objects(&bus)?;
    let id = OwnedObjectPath::try_from(id).map_err(zbus::Error::from)?;
    // check: allow, a key
    let of = |id: &OwnedObjectPath| object(all.get(id)?.get(BLOCK)?, "Drive");
    let disk = of(&id).filter(|d| d.as_str() != "/");
    for (block, faces) in &all {
        let same = *block == id || (disk.is_some() && of(block) == disk);
        if same && faces.get(FILES).is_some_and(|f| !mounts(f).is_empty()) {
            unmount(&bus, block.as_str())?;
        }
    }
    // Unmounted, it is safe to take out: whether it also turns off changes nothing of that.
    if let Some(disk) = disk
        && let Some(facts) = all.get(&disk).and_then(|faces| faces.get(DRIVE))
    {
        // A card's reader stays: only the card goes.
        let media = text(facts, "Media"); // check: allow, a key
        let card = !["", "thumb"].contains(&media);
        let off = yes(facts, "CanPowerOff"); // check: allow, a key
        let turned = if !card && off {
            call(&bus, disk.as_str(), DRIVE, "PowerOff").map(drop) // check: allow, a method
        } else if yes(facts, "Ejectable") {
            call(&bus, disk.as_str(), DRIVE, "Eject").map(drop) // check: allow, a method
        } else {
            Ok(())
        };
        if let Err(e) = turned {
            eprintln!("nidara-files: unmounted, but not turned off: {e}");
        }
    }
    Ok(())
}

/// What has just been let go of (a folder being read, a picture) can hold it a moment more.
fn unmount(bus: &Connection, id: &str) -> Result<(), Refusal> {
    let mut left = 4;
    loop {
        // check: allow, a method's name
        match call(bus, id, FILES, "Unmount").map_err(Refusal::from) {
            Err(Refusal::Busy) if left > 0 => left -= 1,
            other => return other.map(drop),
        }
        std::thread::sleep(Duration::from_millis(250));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn owned(value: impl Into<Value<'static>>) -> OwnedValue {
        value.into().try_into().unwrap()
    }
    fn disk(label: &str, mounted: &[&str], system: bool, ignored: bool) -> HashMap<String, Facts> {
        let points: Vec<Vec<u8>> = (mounted.iter())
            .map(|p| p.bytes().chain([0]).collect())
            .collect();
        let block = [
            ("IdLabel", owned(label.to_owned())),
            ("HintSystem", owned(system)),
            ("HintIgnore", owned(ignored)),
            ("Size", owned(16_000_000_000_u64)),
        ];
        let named = |(k, v): (&str, OwnedValue)| (k.to_owned(), v);
        [
            (BLOCK.to_owned(), block.into_iter().map(named).collect()),
            (
                FILES.to_owned(),
                [("MountPoints".to_owned(), owned(points))].into(),
            ),
        ]
        .into()
    }

    #[test]
    fn a_nameless_disk_goes_by_the_size_on_its_box() {
        let sizes = [15_997_075_456, 1_000_204_886_016, 512_000_000].map(sold_as);
        assert_eq!(sizes, ["16 GB", "1 TB", "512 MB"]);
    }

    #[test]
    fn what_is_plugged_in_is_shown_and_the_system_s_own_is_not() {
        let objects: Objects = [
            ("root", disk("ROOT", &["/", "/home/ana"], true, false)),
            ("windows", disk("", &[], true, false)),
            ("data", disk("Data", &["/mnt/Data"], true, false)),
            (
                "stick",
                disk("Stick", &["/run/media/ana/Stick"], false, false),
            ),
            ("nameless", disk("", &[], false, false)),
            ("efi", disk("EFI", &[], false, true)),
            // One plugged in that the system itself runs from.
            (
                "live",
                disk("LIVE", &["/run/archiso/bootmnt"], false, false),
            ),
        ]
        .map(|(id, faces)| (OwnedObjectPath::try_from(format!("/{id}")).unwrap(), faces))
        .into();
        let found = of(&objects, Path::new("/home/ana"), |bytes| {
            format!("{} GB", bytes / 1_000_000_000)
        });
        let seen: Vec<_> = (found.iter())
            .map(|d| (d.name.as_str(), d.path.is_some(), d.removable))
            .collect();
        assert_eq!(
            seen,
            [
                ("16 GB", false, true),
                ("Data", true, false),
                ("Stick", true, true)
            ]
        );
        let places: Vec<Place> = found.iter().map(Place::from).collect();
        assert!(!places[0].removable, "there is nothing to let go of yet");
        assert_eq!(places[0].location, Location::Unmounted("/nameless".into()));
        assert_eq!(places[2].path(), Some(Path::new("/run/media/ana/Stick")));
    }
}
