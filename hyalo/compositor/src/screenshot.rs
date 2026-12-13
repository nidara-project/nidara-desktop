//! A picture of one output, as a PNG (or a raw PPM, for a caller capturing frame after frame) —
//! what `nidara-hyalo msg screenshot` asks for, and what
//! CI's headless boot uploads for a person to look at (the same role grim has in the
//! Hyprland smoke; Hyalo does not speak a capture protocol yet, #683).
//!
//! The scene is drawn again, whole, into a texture of our own, in the output's upright
//! orientation and at its scale — the same elements the screen shows, glass included — and
//! read back.

use std::path::Path;

use smithay::{
    backend::{
        allocator::{Fourcc, dmabuf::Dmabuf},
        renderer::{
            Bind, Blit, ExportMem, Offscreen, TextureFilter, Texture as _, TextureMapping as _,
            damage::OutputDamageTracker,
            gles::{GlesRenderer, GlesTexture},
        },
    },
    output::Output,
    utils::{Physical, Rectangle, Size, Transform},
};

use crate::render;

pub fn capture(
    renderer: &mut GlesRenderer,
    scene: &render::Scene<'_>,
    output: &Output,
    cursor: Option<&crate::cursor::CursorImage>,
) -> Result<(u32, u32, Vec<u8>), String> {
    let geo = scene
        .space
        .output_geometry(output)
        .or_else(|| crate::mirror::physical_geometry(output))
        .ok_or("output not mapped")?;
    let scale = output.current_scale().fractional_scale();
    let size = if crate::mirror::follower(output) {
        crate::mirror::physical_size(output).ok_or("mirror target has no mode")?
    } else {
        geo.size.to_f64().to_physical_precise_round(scale)
    };
    let mut texture: GlesTexture = renderer
        .create_buffer(Fourcc::Abgr8888, (size.w, size.h).into())
        .map_err(|e| e.to_string())?;
    let elements = render::picture_elements(scene, renderer, output, cursor);
    if !render::mirror::ok(output) {
        return Err("mirror composition failed".into());
    }
    let mut tracker = OutputDamageTracker::new(size, scale, Transform::Normal);
    {
        let mut fb = renderer.bind(&mut texture).map_err(|e| e.to_string())?;
        tracker
            .render_output(renderer, &mut fb, 0, &elements, render::CLEAR_COLOR)
            .map_err(|e| format!("{e:?}"))?;
    }
    let fb = renderer.bind(&mut texture).map_err(|e| e.to_string())?;
    let mapping = renderer
        .copy_framebuffer(&fb, Rectangle::from_size((size.w, size.h).into()), Fourcc::Abgr8888)
        .map_err(|e| e.to_string())?;
    drop(fb);
    // `flipped()` is relative to GL's lower-left origin: a mapping that is NOT flipped holds
    // the bottom row first, so it is the unflipped one that gets reversed (measured: the
    // other way round wrote every screenshot upside down).
    let bottom_first = !mapping.flipped();
    let (w, h) = (mapping.width(), mapping.height());
    let data = renderer.map_texture(&mapping).map_err(|e| e.to_string())?;
    let stride = w as usize * 4;
    let mut rgba = Vec::with_capacity(stride * h as usize);
    for row in 0..h as usize {
        let r = if bottom_first { h as usize - 1 - row } else { row };
        rgba.extend_from_slice(&data[r * stride..(r + 1) * stride]);
    }
    Ok((w, h, rgba))
}

/// A recording's picture of its output (E5): the whole output, in the output's orientation,
/// and the damage tracker that drew it. Kept between the recording's frames, so each frame
/// draws only what changed since the last one; a frame of an output of another size, scale
/// or transform starts a new one.
pub struct RecordedOutput {
    texture: GlesTexture,
    tracker: OutputDamageTracker,
    size: Size<i32, Physical>,
    scale: f64,
    transform: Transform,
}

/// `area` of one output (physical, upright; the whole output if None) drawn into a client's
/// dmabuf of `size`, in the OUTPUT's orientation — what a recorder on the GPU asks screencopy
/// for (screencopy.rs): no read-back, the frame never touches the CPU.
///
/// The output is drawn whole into `kept`, the recording's own picture of it, and the area is
/// copied out on the GPU (`blit`), never by drawing the scene shifted: the windows' corners
/// (render/window.rs) and the glass place themselves in OUTPUT pixels, so a shifted scene cut
/// every window away — a region recorded on the GPU was black from #722 until 2026-10-04
/// (measured nested: the build before #722 recorded it). A recorder asks for a region even
/// for the whole screen (wf-recorder: `selected region 0,0 …`), and drawing the whole output
/// afresh for every frame cost a 320×240 region as much as the screen: 1.54 ms against 1.68 ms
/// of the compositor's time a frame on a 3840-wide output, where the screen's own frame took
/// 0.45 ms. Kept, each frame draws only its damage: 0.74 and 0.89 ms (E5, 2026-12-13).
#[allow(clippy::too_many_arguments)]
pub fn draw_into(
    renderer: &mut GlesRenderer,
    scene: &render::Scene<'_>,
    output: &Output,
    area: Option<Rectangle<i32, Physical>>,
    size: Size<i32, Physical>,
    dmabuf: &mut Dmabuf,
    cursor: Option<&crate::cursor::CursorImage>,
    kept: &mut Option<RecordedOutput>,
) -> Result<(), String> {
    let scale = output.current_scale().fractional_scale();
    let transform = output.current_transform();
    let elements = render::picture_elements(scene, renderer, output, cursor);
    if !render::mirror::ok(output) {
        return Err("mirror composition failed".into());
    }
    let geo = scene
        .space
        .output_geometry(output)
        .or_else(|| crate::mirror::physical_geometry(output))
        .ok_or("output not mapped")?;
    let upright: Size<i32, Physical> = if crate::mirror::follower(output) {
        crate::mirror::physical_size(output).ok_or("mirror target has no mode")?
    } else {
        geo.size.to_f64().to_physical_precise_round(scale)
    };
    let area = area.unwrap_or(Rectangle::from_size(upright));
    let full = transform.transform_size(upright);
    // Drawn into before (age 1: only what changed since), unless the output changed under it.
    let reused = kept.take().filter(|k| k.size == full && k.scale == scale && k.transform == transform);
    let age = if reused.is_some() { 1 } else { 0 };
    let mut target = match reused {
        Some(target) => target,
        None => RecordedOutput {
            texture: renderer.create_buffer(Fourcc::Abgr8888, (full.w, full.h).into()).map_err(|e| e.to_string())?,
            tracker: OutputDamageTracker::new(full, scale, transform),
            size: full,
            scale,
            transform,
        },
    };
    {
        // A draw that fails leaves the picture half-drawn: it is not kept (`kept` stays None).
        let mut fb = renderer.bind(&mut target.texture).map_err(|e| e.to_string())?;
        target
            .tracker
            .render_output(renderer, &mut fb, age, &elements, render::CLEAR_COLOR)
            .map_err(|e| format!("{e:?}"))?;
    }
    // The region where the output's buffer holds it.
    let src = transform.transform_rect_in(area, &upright);
    let sync = {
        let from = renderer.bind(&mut target.texture).map_err(|e| e.to_string())?;
        let mut to = renderer.bind(dmabuf).map_err(|e| e.to_string())?;
        renderer
            .blit(&from, &mut to, src, Rectangle::from_size(size), TextureFilter::Nearest)
            .map_err(|e| format!("{e:?}"))?
    };
    *kept = Some(target);
    // The client reads the buffer as soon as `ready` is sent.
    sync.wait().map_err(|e| format!("{e:?}"))
}

/// The output upright, as `capture` draws it, straight into a client's dmabuf of the upright
/// size — a screen being shared (capture.rs): drawn on the GPU, never read back.
pub fn draw_upright_into(
    renderer: &mut GlesRenderer,
    scene: &render::Scene<'_>,
    output: &Output,
    dmabuf: &mut Dmabuf,
    cursor: Option<&crate::cursor::CursorImage>,
) -> Result<(), String> {
    let geo = scene
        .space
        .output_geometry(output)
        .or_else(|| crate::mirror::physical_geometry(output))
        .ok_or("output not mapped")?;
    let scale = output.current_scale().fractional_scale();
    let size: Size<i32, Physical> = if crate::mirror::follower(output) {
        crate::mirror::physical_size(output).ok_or("mirror target has no mode")?
    } else {
        geo.size.to_f64().to_physical_precise_round(scale)
    };
    let elements = render::picture_elements(scene, renderer, output, cursor);
    if !render::mirror::ok(output) {
        return Err("mirror composition failed".into());
    }
    let mut tracker = OutputDamageTracker::new(size, scale, Transform::Normal);
    let mut fb = renderer.bind(dmabuf).map_err(|e| e.to_string())?;
    let result = tracker
        .render_output(renderer, &mut fb, 0, &elements, render::CLEAR_COLOR)
        .map_err(|e| format!("{e:?}"))?;
    // The client reads the buffer as soon as `ready` is sent.
    result.sync.wait().map_err(|e| format!("{e:?}"))
}

/// The same picture UNCOMPRESSED, as a binary PPM (P6, RGB): what a caller that captures frame
/// after frame asks for — the glass lab's videos. Measured 2026-10-05 at 1080×1920: the PNG cost
/// 541 ms a frame, almost all of it compression, and the reader then spent more decompressing it.
pub fn write_ppm(path: &Path, w: u32, h: u32, rgba: &[u8]) -> Result<(), String> {
    use std::io::Write;
    let mut out = Vec::with_capacity(32 + (w * h * 3) as usize);
    write!(out, "P6\n{w} {h}\n255\n").map_err(|e| e.to_string())?;
    for px in rgba.as_chunks::<4>().0 {
        out.extend_from_slice(&px[..3]);
    }
    std::fs::write(path, out).map_err(|e| format!("{}: {e}", path.display()))
}

pub fn write_png(path: &Path, w: u32, h: u32, rgba: &[u8]) -> Result<(), String> {
    let file = std::fs::File::create(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut encoder = png::Encoder::new(std::io::BufWriter::new(file), w, h);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header().map_err(|e| e.to_string())?;
    writer.write_image_data(rgba).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    #[test]
    fn ppm_is_header_then_rgb_without_alpha() {
        let path = std::env::temp_dir().join(format!("hyalo-ppm-test-{}.ppm", std::process::id()));
        super::write_ppm(&path, 2, 1, &[1, 2, 3, 255, 4, 5, 6, 0]).unwrap();
        let bytes = std::fs::read(&path).unwrap();
        let _ = std::fs::remove_file(&path);
        assert_eq!(bytes, b"P6\n2 1\n255\n\x01\x02\x03\x04\x05\x06");
    }
}
