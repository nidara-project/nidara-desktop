// SPDX-License-Identifier: GPL-3.0-or-later
//! Opening a file with the person's app for it. The desktop's Applications1 starts it, as the
//! dock's files do; where it does not serve this app, the portal does. Never on the window's
//! thread: both wait for the bus.
use nk_platform::{applications, open_uri};
use std::{collections::HashMap, path::Path};

pub fn open(path: &Path) -> Result<(), String> {
    desktop(path).or_else(|_| open_uri::open_file(path))
}

fn desktop(path: &Path) -> Result<(), String> {
    let uri = nk::files::file_uri(path).ok_or_else(String::new)?;
    let bus = applications::connect()?;
    let epoch = applications::read(&bus)?.epoch;
    let context: HashMap<&str, zbus::zvariant::Value<'_>> = HashMap::new();
    // check: allow, a method's name
    applications::call::<_, String>(&bus, "OpenFile", &(epoch, uri, context)).map(drop)
}
