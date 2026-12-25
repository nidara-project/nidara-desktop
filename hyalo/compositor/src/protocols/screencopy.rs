//! zwlr_screencopy_v1: the screen, copied into a client's buffer — what `wf-recorder` (the
//! screen recorder, `core/RecordingConfig.ts`) speaks; it knows no other capture protocol.
//! Screenshots go through ext-image-copy-capture (capture.rs), which grim prefers.
//!
//! - `copy`: the output (or a region of it) as it is now, drawn again offscreen like a
//!   screenshot (screenshot.rs) and written into the client's shm buffer.
//! - `copy_with_damage` — a recorder's request — waits for the next frame Hyalo draws on that
//!   output (`complete_screencopy` from post_repaint), so a still screen sends nothing.
//! - Two kinds of buffer. shm: every frame is a draw and a read-back on the CPU side, as
//!   wlroots does for shm. dmabuf (`linux_dmabuf`, v3): the frame is drawn straight into the
//!   client's buffer on the GPU — what wf-recorder uses with a hardware encoder (VA-API, the
//!   recorder's default here), and it waits for that event: without it the recording never got
//!   its first frame, wrote no file and could not be stopped (2026-10-03).
//! - The pointer is drawn into the frame when the client asks (`overlay_cursor` — wf-recorder
//!   always does) and `[cursor] recorded` lets it: the recording widget's "Show the pointer".
//!   Until 2026-10-04 it was never drawn, and a tutorial recorded on Hyalo had no pointer.
//! - On the GPU each recording keeps its own picture of the output (screenshot.rs,
//!   `RecordedOutput`), so a frame draws only what changed since its last one; a recorder asks
//!   for a region even for the whole screen, and drawing the output afresh for every frame
//!   cost a small region as much as the screen (E5). One per client and output, at most
//!   `KEPT_PICTURES`; one not drawn into for `KEPT_FOR` is let go, and all of them when the
//!   session locks.
//! - Locked: every frame fails (lock.rs). Not offered to sandboxed clients (sandbox.rs).

use std::{
    collections::HashMap,
    hash::Hash,
    sync::Mutex,
    time::{Duration, Instant},
};

use smithay::{
    backend::allocator::{Buffer as _, Fourcc},
    output::Output,
    reexports::{
        wayland_protocols_wlr::screencopy::v1::server::{
            zwlr_screencopy_frame_v1::{self, ZwlrScreencopyFrameV1},
            zwlr_screencopy_manager_v1::{self, ZwlrScreencopyManagerV1},
        },
        calloop::timer::{TimeoutAction, Timer},
        wayland_server::{
            Client, DataInit, DisplayHandle, New, Resource,
            backend::ClientId,
            protocol::{wl_buffer::WlBuffer, wl_shm},
        },
    },
    utils::{Logical, Physical, Rectangle, Transform},
    wayland::{Dispatch2, GlobalDispatch2, dmabuf::get_dmabuf, shm::with_buffer_contents_mut},
};

use crate::Hyalo;

pub struct ScreencopyGlobal;

/// A frame: what it copies, and the buffer size it announced.
pub struct ScreencopyFrame {
    /// None: the output was gone when the capture was asked for (the frame has failed).
    output: Option<Output>,
    /// Logical, relative to the output; None = all of it.
    region: Option<Rectangle<i32, Logical>>,
    size: Mutex<(i32, i32)>,
    /// The client asked for the pointer in the frame.
    overlay_cursor: bool,
}

/// `copy_with_damage` requests waiting for their output's next frame.
#[derive(Default)]
pub struct PendingCopies(pub Vec<(ZwlrScreencopyFrameV1, WlBuffer)>);

/// A picture not drawn into for this long is let go: the recording stopped, or its screen is
/// still (`copy_with_damage` waits for a frame), and the next one starts from a fresh one.
const KEPT_FOR: Duration = Duration::from_secs(2);
/// At most this many at once, the least recently drawn into let go first: a full-size picture
/// of a 4K output is 33 MB of the GPU's memory.
const KEPT_PICTURES: usize = 4;

/// The recordings' pictures of their outputs (E5), by client and output name.
pub type KeptPictures = Kept<(ClientId, String), crate::screenshot::RecordedOutput>;

/// What recordings keep between their frames, each with when it was last drawn into.
pub struct Kept<K, T> {
    entries: HashMap<K, (Instant, T)>,
    /// The timer that lets go of the unused ones is running.
    armed: bool,
}

impl<K, T> Default for Kept<K, T> {
    fn default() -> Self {
        Self { entries: HashMap::new(), armed: false }
    }
}

impl<K: Hash + Eq + Clone, T> Kept<K, T> {
    /// Taken out to be drawn into; given back with `put`.
    pub fn take(&mut self, key: &K) -> Option<T> {
        self.entries.remove(key).map(|(_, kept)| kept)
    }

    pub fn put(&mut self, key: K, now: Instant, kept: T) {
        self.entries.insert(key, (now, kept));
        while self.entries.len() > KEPT_PICTURES {
            let Some(oldest) = self.entries.iter().min_by_key(|(_, (used, _))| *used).map(|(k, _)| k.clone()) else { break };
            self.entries.remove(&oldest);
        }
    }

    /// Lets go of what was not drawn into for `KEPT_FOR`; whether anything is left.
    pub fn expire(&mut self, now: Instant) -> bool {
        self.entries.retain(|_, (used, _)| now.saturating_duration_since(*used) < KEPT_FOR);
        !self.entries.is_empty()
    }

    pub fn clear(&mut self) {
        self.entries.clear();
    }

    /// Whether a timer must be started to let go of what is kept (and now one is).
    fn arm(&mut self) -> bool {
        !std::mem::replace(&mut self.armed, true)
    }
}

pub fn init(dh: &DisplayHandle) {
    dh.create_global::<Hyalo, ZwlrScreencopyManagerV1, _>(3, ScreencopyGlobal);
}

impl GlobalDispatch2<ZwlrScreencopyManagerV1, Hyalo> for ScreencopyGlobal {
    fn bind(
        &self,
        _state: &mut Hyalo,
        _dh: &DisplayHandle,
        _client: &Client,
        resource: New<ZwlrScreencopyManagerV1>,
        data_init: &mut DataInit<'_, Hyalo>,
    ) {
        data_init.init(resource, ScreencopyGlobal);
    }

    /// Not for a sandboxed client (sandbox.rs).
    fn can_view(&self, client: &Client) -> bool {
        crate::sandbox::unrestricted(client)
    }
}

impl Dispatch2<ZwlrScreencopyManagerV1, Hyalo> for ScreencopyGlobal {
    fn request(
        &self,
        state: &mut Hyalo,
        _client: &Client,
        _resource: &ZwlrScreencopyManagerV1,
        request: zwlr_screencopy_manager_v1::Request,
        _dh: &DisplayHandle,
        data_init: &mut DataInit<'_, Hyalo>,
    ) {
        use zwlr_screencopy_manager_v1::Request;
        let (frame, output, region, overlay_cursor) = match request {
            Request::CaptureOutput { frame, output, overlay_cursor } => (frame, output, None, overlay_cursor != 0),
            Request::CaptureOutputRegion { frame, output, x, y, width, height, overlay_cursor } => {
                (frame, output, Some(Rectangle::new((x, y).into(), (width, height).into())), overlay_cursor != 0)
            }
            Request::Destroy => return,
            _ => return,
        };
        let Some(output) = Output::from_resource(&output) else {
            let frame = data_init.init(
                frame,
                ScreencopyFrame { output: None, region: None, size: Mutex::new((0, 0)), overlay_cursor },
            );
            frame.failed();
            return;
        };
        let size = buffer_size(state, &output, region);
        let frame = data_init.init(frame, ScreencopyFrame { output: Some(output), region, size: Mutex::new(size), overlay_cursor });
        let Some((w, h)) = Some(size).filter(|(w, h)| *w > 0 && *h > 0) else {
            frame.failed();
            return;
        };
        frame.buffer(wl_shm::Format::Xrgb8888, w as u32, h as u32, w as u32 * 4);
        if frame.version() >= 3 {
            frame.linux_dmabuf(Fourcc::Xrgb8888 as u32, w as u32, h as u32);
            frame.buffer_done();
        }
    }
}

impl Dispatch2<ZwlrScreencopyFrameV1, Hyalo> for ScreencopyFrame {
    fn request(
        &self,
        state: &mut Hyalo,
        _client: &Client,
        resource: &ZwlrScreencopyFrameV1,
        request: zwlr_screencopy_frame_v1::Request,
        _dh: &DisplayHandle,
        _data_init: &mut DataInit<'_, Hyalo>,
    ) {
        use zwlr_screencopy_frame_v1::Request;
        match request {
            Request::Copy { buffer } => copy_now(state, resource, &buffer, false),
            // Not a redraw of our own: the next frame the screen draws anyway answers it, so a
            // still screen records nothing (RecordingConfig.ts's "follow the compositor").
            Request::CopyWithDamage { buffer } => state.screencopy_pending.0.push((resource.clone(), buffer)),
            _ => {}
        }
    }
}

/// The region (or the whole output) as the user sees it: physical pixels at the output's scale.
fn upright_size(
    state: &Hyalo,
    output: &Output,
    region: Option<Rectangle<i32, Logical>>,
) -> (i32, i32) {
    let Some(geo) = state
        .space
        .output_geometry(output)
        .or_else(|| crate::mirror::physical_geometry(output))
    else {
        return (0, 0);
    };
    if region.is_none() && crate::mirror::follower(output) {
        return crate::mirror::physical_size(output)
            .map(|s| (s.w, s.h))
            .unwrap_or_default();
    }
    let scale = output.current_scale().fractional_scale();
    let area = region.unwrap_or(Rectangle::from_size(geo.size));
    let s = area.size.to_f64().to_physical_precise_round::<_, i32>(scale);
    (s.w, s.h)
}

/// The buffer it needs: the upright size, turned by the output's transform.
fn buffer_size(state: &Hyalo, output: &Output, region: Option<Rectangle<i32, Logical>>) -> (i32, i32) {
    let (w, h) = upright_size(state, output, region);
    if quarter_turn(output.current_transform()) { (h, w) } else { (w, h) }
}

fn quarter_turn(t: Transform) -> bool {
    matches!(t, Transform::_90 | Transform::_270 | Transform::Flipped90 | Transform::Flipped270)
}

fn copy_now(state: &mut Hyalo, frame: &ZwlrScreencopyFrameV1, buffer: &WlBuffer, damage: bool) {
    let Some(data) = frame.data::<ScreencopyFrame>() else { return };
    if state.lock.is_locked() {
        state.screencopy_kept.clear();
        frame.failed();
        return;
    }
    let Some(output) = data.output.clone() else {
        frame.failed();
        return;
    };
    let (w, h) = *data.size.lock().unwrap();
    let pointer = data.overlay_cursor && state.config.cursor.recorded;
    // The region's origin in the drawn output's pixels.
    let scale = output.current_scale().fractional_scale();
    let origin = data.region.map(|r| {
        let p = r.loc.to_f64().to_physical_precise_round::<_, i32>(scale);
        (p.x.max(0), p.y.max(0))
    });
    let dmabuf = get_dmabuf(buffer).ok().cloned();
    if let Some(d) = &dmabuf {
        let size = d.size();
        if (size.w, size.h) != (w, h) || d.format().code != Fourcc::Xrgb8888 && d.format().code != Fourcc::Argb8888 {
            frame.failed();
            return;
        }
    }
    let (uw, uh) = upright_size(state, &output, data.region);
    let area = origin.map(|(x, y)| Rectangle::new((x, y).into(), (uw, uh).into()));
    // Both kinds of buffer draw through the recording's own picture of the output (E5), and
    // take from it only the area asked for: on the GPU into a dmabuf, read back for shm.
    let key = frame.client().map(|c| (c.id(), output.name()));
    let mut kept = key.as_ref().and_then(|k| state.screencopy_kept.take(k));
    let done = match dmabuf {
        Some(mut dmabuf) => crate::backend::draw_output_into(state, &output, area, (w, h).into(), &mut dmabuf, pointer, &mut kept).map(|()| true),
        None => {
            let mut written = false;
            let mut write = |rows: &[u8], row: usize, at: Rectangle<i32, Physical>, swap: bool| {
                written = matches!(with_buffer_contents_mut(buffer, |ptr, len, info| write_shm(ptr, len, &info, w, h, rows, row, at, swap)), Ok(true));
            };
            crate::backend::read_output_into(state, &output, area, pointer, &mut kept, &mut write).map(|()| written)
        }
    };
    if let (Some(key), Some(kept)) = (key, kept) {
        state.screencopy_kept.put(key, Instant::now(), kept);
        if state.screencopy_kept.arm() {
            let _ = state.loop_handle.insert_source(Timer::from_duration(KEPT_FOR), |_, _, state| {
                if state.screencopy_kept.expire(Instant::now()) {
                    TimeoutAction::ToDuration(KEPT_FOR)
                } else {
                    state.screencopy_kept.armed = false;
                    TimeoutAction::Drop
                }
            });
        }
    }
    match done {
        Ok(true) => send_ready(state, frame, damage, w, h),
        Ok(false) => frame.failed(),
        Err(err) => {
            tracing::warn!(%err, "screencopy failed");
            frame.failed();
        }
    }
}

/// The rows `read_into` read (`row` bytes apart) written into a client's shm buffer of `w`×`h`
/// (its pool's mapping: `ptr`, `len` bytes), at `at`; the rest of the buffer, outside the output,
/// black. Top row first, no Y_INVERT, in the OUTPUT's orientation: the rows come from the
/// recording's picture, which is in it. Until that was understood the copy was upright with
/// Y_INVERT, which looked right nested only because the winit output is Flipped180 and
/// wf-recorder applies that as a second flip — on a real (Normal) output, CI's vkms, it recorded
/// upside down (2026-10-02). False, and nothing written, for a buffer that is not what was asked.
#[allow(clippy::too_many_arguments)]
fn write_shm(
    ptr: *mut u8,
    len: usize,
    info: &smithay::wayland::shm::BufferData,
    w: i32,
    h: i32,
    rows: &[u8],
    row: usize,
    at: Rectangle<i32, Physical>,
    swap: bool,
) -> bool {
    if info.width != w || info.height != h || info.format != wl_shm::Format::Xrgb8888 && info.format != wl_shm::Format::Argb8888 {
        return false;
    }
    let (w, h) = (w as usize, h as usize);
    let (stride, offset) = (info.stride as usize, info.offset as usize);
    if stride < w * 4 || offset + stride * h > len {
        return false;
    }
    // SAFETY: the pool's mapping, `len` bytes, valid for this call; writes checked above.
    let dst = unsafe { std::slice::from_raw_parts_mut(ptr, len) };
    let (ax, ay) = (at.loc.x.max(0) as usize, at.loc.y.max(0) as usize);
    let aw = (at.size.w.max(0) as usize).min(w.saturating_sub(ax));
    let ah = (at.size.h.max(0) as usize).min(h.saturating_sub(ay));
    const BLACK: [u8; 4] = [0, 0, 0, 255];
    for y in 0..h {
        let line = &mut dst[offset + y * stride..offset + y * stride + w * 4];
        if aw == 0 || y < ay || y >= ay + ah {
            line.as_chunks_mut::<4>().0.fill(BLACK);
            continue;
        }
        line[..ax * 4].as_chunks_mut::<4>().0.fill(BLACK);
        line[(ax + aw) * 4..].as_chunks_mut::<4>().0.fill(BLACK);
        let to = &mut line[ax * 4..(ax + aw) * 4];
        to.copy_from_slice(&rows[(y - ay) * row..][..aw * 4]);
        if swap {
            // RGBA read, little-endian XRGB8888 written: B, G, R, X in memory.
            to.as_chunks_mut::<4>().0.iter_mut().for_each(|px| px.swap(0, 2));
        }
    }
    true
}

fn send_ready(state: &Hyalo, frame: &ZwlrScreencopyFrameV1, damage: bool, w: i32, h: i32) {
    if damage {
        frame.damage(0, 0, w as u32, h as u32);
    }
    frame.flags(zwlr_screencopy_frame_v1::Flags::empty());
    let now: std::time::Duration = state.clock.now().into();
    let secs = now.as_secs();
    frame.ready((secs >> 32) as u32, secs as u32, now.subsec_nanos());
}

impl Hyalo {
    /// `output` is gone: the recorders waiting for its next frame are told there is none.
    pub fn fail_screencopy(&mut self, output: &Output) {
        self.screencopy_pending.0.retain(|(f, _)| {
            let gone = f.data::<ScreencopyFrame>().is_some_and(|d| d.output.as_ref() == Some(output));
            if gone {
                f.failed();
            }
            !gone
        });
    }

    /// `output` just drew a frame: the recorders waiting on it get theirs (post_repaint).
    pub fn complete_screencopy(&mut self, output: &Output) {
        if self.screencopy_pending.0.is_empty() {
            return;
        }
        let (ready, rest): (Vec<_>, Vec<_>) = std::mem::take(&mut self.screencopy_pending.0)
            .into_iter()
            .filter(|(f, _)| f.is_alive())
            .partition(|(f, _)| f.data::<ScreencopyFrame>().is_some_and(|d| d.output.as_ref() == Some(output)));
        self.screencopy_pending.0 = rest;
        for (frame, buffer) in ready {
            copy_now(self, &frame, &buffer, true);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A recording's picture is given back after each frame and found again by the next one;
    /// one unused for `KEPT_FOR` is let go, as is the least recently drawn into past the cap.
    #[test]
    fn a_kept_picture_lives_while_its_recording_draws_into_it() {
        let start = Instant::now();
        let at = |ms: u64| start + Duration::from_millis(ms);
        let mut kept: Kept<(u32, &str), u32> = Kept::default();
        kept.put((1, "DP-1"), at(0), 10);
        assert_eq!(kept.take(&(1, "DP-1")), Some(10), "the next frame finds it");
        assert_eq!(kept.take(&(1, "DP-1")), None, "taken while it is drawn into");
        kept.put((1, "DP-1"), at(1000), 11);
        kept.put((2, "DP-1"), at(1500), 20);
        assert!(kept.expire(at(2500)), "both drawn into within KEPT_FOR");
        assert!(kept.expire(at(3200)), "the second one is still recent");
        assert_eq!(kept.take(&(1, "DP-1")), None, "the first was let go after KEPT_FOR unused");
        assert!(!kept.expire(at(3600)), "nothing left: the timer stops");
        for (i, output) in ["A", "B", "C", "D", "E"].into_iter().enumerate() {
            kept.put((1, output), at(4000 + i as u64), i as u32);
        }
        assert_eq!(kept.take(&(1, "A")), None, "past the cap, the least recently drawn into goes");
        assert_eq!(kept.take(&(1, "E")), Some(4));
        kept.clear();
        assert_eq!(kept.take(&(1, "B")), None, "a lock lets go of all of them");
        assert!(kept.arm(), "the first picture starts the timer");
        assert!(!kept.arm(), "and only one");
    }

    /// A pool with `before` bytes ahead of a `w`×`h` buffer whose rows are `stride` apart,
    /// every byte 7, and the buffer's description.
    fn pool(before: usize, w: i32, h: i32, stride: i32) -> (Vec<u8>, smithay::wayland::shm::BufferData) {
        let info = smithay::wayland::shm::BufferData { offset: before as i32, width: w, height: h, stride, format: wl_shm::Format::Xrgb8888 };
        (vec![7; before + (stride * h) as usize + 5], info)
    }

    fn px(pool: &[u8], info: &smithay::wayland::shm::BufferData, x: usize, y: usize) -> [u8; 4] {
        let o = info.offset as usize + y * info.stride as usize + x * 4;
        pool[o..o + 4].try_into().unwrap()
    }

    #[test]
    fn the_rows_read_land_where_the_area_is_on_the_output_and_the_rest_is_black() {
        // A 4×3 buffer whose rows are 20 bytes apart, 3 bytes into its pool; 2×2 pixels read,
        // in rows 12 bytes apart (the read was wider than what lands), for (1, 1).
        let (mut pool, info) = pool(3, 4, 3, 20);
        let rows: Vec<u8> = (0..24).collect();
        let at = Rectangle::new((1, 1).into(), (2, 2).into());
        let len = pool.len();
        assert!(write_shm(pool.as_mut_ptr(), len, &info, 4, 3, &rows, 12, at, false));
        assert_eq!(px(&pool, &info, 1, 1), [0, 1, 2, 3]);
        assert_eq!(px(&pool, &info, 2, 1), [4, 5, 6, 7]);
        assert_eq!(px(&pool, &info, 1, 2), [12, 13, 14, 15]);
        assert_eq!(px(&pool, &info, 2, 2), [16, 17, 18, 19]);
        for (x, y) in [(0, 0), (3, 0), (0, 1), (3, 1), (0, 2), (3, 2), (1, 0), (2, 0)] {
            assert_eq!(px(&pool, &info, x, y), [0, 0, 0, 255], "({x}, {y}) is outside the area");
        }
        // Nothing outside the buffer: the pool ahead of it, each row's padding, the pool after.
        assert_eq!(&pool[..3], &[7, 7, 7]);
        for y in 0..3 {
            let pad = 3 + y * 20 + 16;
            assert_eq!(&pool[pad..pad + 4], &[7, 7, 7, 7], "row {y}'s padding");
        }
        assert_eq!(&pool[3 + 60..], &[7; 5]);
    }

    #[test]
    fn rows_read_as_rgba_are_written_as_bgrx() {
        let (mut pool, info) = pool(0, 1, 1, 4);
        let len = pool.len();
        assert!(write_shm(pool.as_mut_ptr(), len, &info, 1, 1, &[10, 20, 30, 255], 4, Rectangle::new((0, 0).into(), (1, 1).into()), true));
        assert_eq!(px(&pool, &info, 0, 0), [30, 20, 10, 255]);
    }

    #[test]
    fn an_area_off_the_output_is_all_black() {
        let (mut pool, info) = pool(0, 2, 2, 8);
        let len = pool.len();
        assert!(write_shm(pool.as_mut_ptr(), len, &info, 2, 2, &[], 0, Rectangle::default(), false));
        assert!(pool[..16].chunks(4).all(|p| p == [0, 0, 0, 255]));
    }

    #[test]
    fn a_buffer_that_is_not_what_was_asked_is_left_alone() {
        let rows = [1u8; 16];
        let at = Rectangle::new((0, 0).into(), (2, 2).into());
        let check = |w: i32, h: i32, stride: i32, format: wl_shm::Format, len_less: usize, why: &str| {
            let (mut pool, mut info) = pool(0, w, h, stride);
            info.format = format;
            let len = pool.len() - 5 - len_less;
            assert!(!write_shm(pool.as_mut_ptr(), len, &info, 2, 2, &rows, 8, at, false), "{why}");
            assert!(pool.iter().all(|b| *b == 7), "{why}: nothing written");
        };
        check(3, 2, 12, wl_shm::Format::Xrgb8888, 0, "another width");
        check(2, 2, 8, wl_shm::Format::Rgb565, 0, "another format");
        check(2, 2, 4, wl_shm::Format::Xrgb8888, 0, "rows narrower than a row");
        check(2, 2, 8, wl_shm::Format::Xrgb8888, 1, "a pool too short");
    }
}
