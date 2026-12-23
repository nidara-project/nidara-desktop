// SPDX-License-Identifier: LGPL-3.0-or-later
//! Pictures of an app's windows with no desktop, for whoever makes the app to look at.
use crate::{Window, WindowContent, WindowStyle};
use std::path::{Path, PathBuf};

/// The folder `NK_PICTURES` names, made when it is not there. None: no pictures are asked for.
pub(super) fn folder() -> Result<Option<PathBuf>, String> {
    let Some(dir) = std::env::var_os("NK_PICTURES").filter(|d| !d.is_empty()) else {
        return Ok(None);
    };
    let dir = PathBuf::from(dir);
    std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    Ok(Some(dir))
}

/// A file's name from a state's: "with notes" is `with-notes`.
pub(super) fn slug(what: &str) -> String {
    let plain = |c: char| if c.is_alphanumeric() { c } else { '-' };
    what.to_lowercase().chars().map(plain).collect()
}

/// `page` as a compositor without the kit's glass shows it, in `look`.
pub(super) fn save(
    file: &Path,
    host: &mut Window,
    look: &WindowStyle,
    page: WindowContent,
    (width, height): (u32, u32),
) -> Result<(), String> {
    host.set_look(look.clone(), true);
    host.lay_out(page, (width.into(), height.into()));
    let frame = nk_wayland::Frame {
        width,
        height,
        pixel_width: width.try_into().map_err(|_| "too wide a window")?,
        pixel_height: height.try_into().map_err(|_| "too tall a window")?,
        scale: 1.,
        material: false,
    };
    let painted = host.paint(frame).map_err(|e| e.to_string())?;
    // Opaque, as wl_shm keeps it: blue first.
    let rgb: Vec<u8> = painted
        .bytes()
        .as_chunks::<4>()
        .0
        .iter()
        .flat_map(|p| [p[2], p[1], p[0]])
        .collect();
    let write = || -> Result<(), Box<dyn std::error::Error>> {
        let out = std::io::BufWriter::new(std::fs::File::create(file)?);
        let mut png = png::Encoder::new(out, width, height);
        png.set_color(png::ColorType::Rgb);
        png.write_header()?.write_image_data(&rgb)?;
        Ok(())
    };
    write().map_err(|e| format!("{}: {e}", file.display()))
}
