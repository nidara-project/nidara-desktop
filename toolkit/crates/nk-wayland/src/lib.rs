// SPDX-License-Identifier: LGPL-3.0-or-later
//! One thread owns the connection, input and buffers. All sizes and input are
//! logical pixels; only Frame's buffer dimensions are physical pixels.
mod activation;
mod damage;
mod drop_preview;
mod focus_grab;
pub use activation::Activation;
mod control_material;
pub use control_material::{ControlMaterial, InkCoverage, MaterialRect, Response, StateRegion};
mod close;
mod controls;
pub use close::CloseRequest;
mod modal;
pub use controls::{ControlsButtons, ControlsLayout, ControlsSide, WindowAction};
pub use modal::ModalRunError;
mod foreign;
mod ime;
mod keyboard;
pub use foreign::{AuxiliaryParent, ForeignParent};
mod bounded_popup;
mod clipboard;
mod popup;
mod popup_overlay;
pub use bounded_popup::{MenuPopupPlacement, PopupSide};
pub use popup::{PopupPlacement, run_popup};
pub use popup_overlay::{PopupEvent, PopupId};
mod capture;
pub use capture::{CaptureFailure, CaptureId, Image};
mod connect;
mod flush;
mod layer_shell;
mod session_lock;
pub use session_lock::{LockBinder, LockOutput, LockStatus, SessionLock, lock_session};
mod outputs;
pub use outputs::{BindFailure, OutputEvent, OutputInfo, OutputWatch, outputs};
mod token;
mod wake;
pub use layer_shell::{
    Edges, KeyboardMode, OutputId, ShellSurfaceLevel, ShellSurfaceOutput, ShellSurfacePlacement,
    ShellSurfaceSpec,
};
pub use token::{ActivationToken, TokenFailure, TokenRequest};
pub use wake::{WakeSource, Waker, wake_channel};
mod layers;
pub use layers::{Curve, LayerEvent, LayerId, LayerPixels, Property};
mod material;
mod protocol;
pub use ime::{ImeBatch, TextInput};
use keyboard::Keyboard;
pub use keyboard::{Key, PointerModifiers};
pub use material::{
    Blur, Fusion, Glass, GradedPane, Group, Material, Pane, Pointer, Shadow, Tone, Veil,
    WindowBackground, WindowLevel,
};
use material::{send_background, send_material};
use memmap2::MmapMut;
use protocol::drag_feedback::nidara_drag_feedback_v1;
use protocol::layers::{nidara_layer_v1, nidara_layers_manager_v1};
use protocol::material::{nidara_material_manager_v1, nidara_material_v1};
use std::{
    fs::File,
    io::{Read, Write},
    os::fd::AsFd,
    time::{Duration, Instant},
};
use wayland_client::{
    Connection, Dispatch, Proxy, QueueHandle, WEnum, delegate_noop,
    protocol::{
        wl_buffer, wl_callback, wl_compositor, wl_data_device, wl_data_device_manager,
        wl_data_offer, wl_data_source, wl_keyboard, wl_output, wl_pointer, wl_registry, wl_seat,
        wl_shm, wl_subcompositor, wl_subsurface, wl_surface,
    },
};
use wayland_protocols::{
    wp::{
        cursor_shape::v1::client::{wp_cursor_shape_device_v1, wp_cursor_shape_manager_v1},
        fractional_scale::v1::client::{wp_fractional_scale_manager_v1, wp_fractional_scale_v1},
        presentation_time::client::{wp_presentation, wp_presentation_feedback},
        text_input::zv3::client::{zwp_text_input_manager_v3, zwp_text_input_v3},
        viewporter::client::{wp_viewport, wp_viewporter},
    },
    xdg::shell::client::{xdg_popup, xdg_positioner, xdg_surface, xdg_toplevel, xdg_wm_base},
};
pub type Result<T> = std::result::Result<T, String>;
type RunResult<T> = std::result::Result<T, ModalRunError>;
const MIME: &str = "text/plain;charset=utf-8";
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Frame {
    pub width: u32,
    pub height: u32,
    pub pixel_width: u16,
    pub pixel_height: u16,
    pub scale: f64,
    /// The compositor draws the window's background and glass (`nidara-material-v1`).
    /// Without it the app paints an opaque base itself (PHASE1.md D5).
    pub material: bool,
}
/// How far one scroll went: in surface pixels, as every scroll gives them, and in wheel
/// detents when a wheel gave it (`wl_pointer.axis_value120`, a detent being 120; or
/// `axis_discrete` from a compositor older than seat v8). A view that steps by detents, as
/// GTK's did, uses them; the rest keeps to the pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ScrollAmount {
    pub pixels: f64,
    pub detents: Option<f64>,
}
impl ScrollAmount {
    /// A scroll with no detents: a touchpad's, or a test's.
    pub fn pixels(pixels: f64) -> Self {
        Self {
            pixels,
            detents: None,
        }
    }
}

#[derive(Clone, Debug)]
pub enum Event {
    Configure,
    /// A requested paint can be prepared after input and idle work for this turn.
    /// Synchronized layers prepared here are submitted with the next root commit.
    PreparePaint,
    /// A layer root was closed by the compositor (its output went away). The run
    /// loop ends after the app has seen this; a new output gets a new surface.
    Closed,
    /// Delivered by the default `Application::close_requested` before it accepts.
    CloseRequested,
    /// A `Waker` of this loop was woken (a root started with a `WakeSource`: a layer root,
    /// a lock surface, or a toplevel through `run_woken`).
    Wake,
    PopupDone,
    PopupOverlay {
        id: PopupId,
        event: PopupEvent,
    },
    PopupRepositioned(u32),
    /// Server consumed earlier requests on this connection; not presentation evidence.
    ProtocolBarrier(u32),
    ControlsLayout(ControlsLayout),
    Layer {
        id: LayerId,
        event: LayerEvent,
    },
    FrameDone,
    /// The answer to `request_activation_token`: exactly one of these two per request.
    ActivationToken {
        request: TokenRequest,
        token: ActivationToken,
    },
    ActivationTokenFailed {
        request: TokenRequest,
        reason: TokenFailure,
    },
    /// The answer to `capture_window` or `capture_output`: exactly one per capture.
    Capture {
        id: CaptureId,
        result: std::result::Result<Image, CaptureFailure>,
    },
    Focus(bool),
    /// The keyboard's modifiers changed; `Toplevel::caps_lock` says the locked ones. The
    /// compositor sends them after the key that changed them.
    Modifiers,
    Key(Key),
    Motion(f64, f64),
    PointerLeave,
    Button {
        button: u32,
        pressed: bool,
        /// wl_pointer serial and millisecond timestamp of this exact event.
        serial: u32,
        time: u32,
        modifiers: PointerModifiers,
    },
    Scroll(ScrollAmount),
    HorizontalScroll(ScrollAmount),
    Ime(ImeBatch),
    Paste(String),
    /// An identified clipboard read. None means the request ended without text.
    PasteReply {
        request: u64,
        text: Option<String>,
    },
    /// What `paste_data` read, in the type it found. None: it holds none of those asked for,
    /// or it could not be read.
    PasteData {
        mime: String,
        data: Option<Vec<u8>>,
    },
    /// A drag from any client came over the window, at (x, y) in the root surface's
    /// coordinates also when a layer of it is what lies there (going from one to another is a
    /// leave and an enter),
    /// offering these types. Nothing is accepted until the app says so (`accept_drop`).
    DragEnter {
        x: f64,
        y: f64,
        mimes: Vec<String>,
    },
    DragMotion(f64, f64),
    /// One advisory read requested by `preview_drop`, during hover. None means
    /// failure/timeout; it never means an empty successful drop. No offer is finished.
    DragPreview {
        mime: String,
        data: Option<Vec<u8>>,
    },
    /// The drag left, was cancelled, or was dropped with nothing accepted.
    DragLeave,
    /// A drag this window started (`start_drag`) is over: `dropped` when a client took
    /// it, false when it was cancelled or dropped where nothing accepted it. Exactly
    /// one per drag started.
    DragEnded {
        dropped: bool,
    },
    /// A drop the app accepted, with the data read in the type it accepted (at most
    /// 1 MiB; more is refused as DragLeave).
    Drop {
        mime: String,
        data: Vec<u8>,
        /// What the app accepted it as.
        action: DropAction,
        /// The drag's enter serial: what an activation token for what the drop starts
        /// is made with (`request_activation_token`). A drop is something the user did.
        serial: u32,
    },
    /// Told every time, also when unchanged; a change also sends Configure.
    PreferredScale(f64),
    /// `commit` numbers the root surface's commits, the initial empty one being 1.
    Presented {
        commit: u64,
        seconds: u64,
        nanoseconds: u32,
    },
    /// The compositor ended the focus grab this surface held (`set_focus_grab`): a
    /// press outside it, which also reaches what it landed on.
    FocusGrabCleared,
    Error(String),
}
/// What is done with what is dropped: a copy, or the thing itself, which leaves where it was.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DropAction {
    Copy,
    Move,
}
impl DropAction {
    fn wire(self) -> wl_data_device_manager::DndAction {
        match self {
            Self::Copy => wl_data_device_manager::DndAction::Copy,
            Self::Move => wl_data_device_manager::DndAction::Move,
        }
    }
    /// `self` as the source allows it: what it does not let go is copied, and what it only
    /// lets go is never taken for a copy.
    fn of(self, source: wl_data_device_manager::DndAction) -> Option<Self> {
        let has = |a: Self| source.contains(a.wire());
        match self {
            Self::Move if has(Self::Move) => Some(Self::Move),
            _ => has(Self::Copy).then_some(Self::Copy),
        }
    }
}
/// Destination intent, separate from Wayland's Copy negotiation. Pin requests
/// Alias on Hyalo; another compositor without the optional protocol shows Copy.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DragFeedback {
    None,
    Open,
    Pin,
}
impl DragFeedback {
    fn wire(self) -> nidara_drag_feedback_v1::Intent {
        match self {
            Self::None => nidara_drag_feedback_v1::Intent::None,
            Self::Open => nidara_drag_feedback_v1::Intent::Open,
            Self::Pin => nidara_drag_feedback_v1::Intent::Pin,
        }
    }
    fn action(self, accepted: bool) -> wl_data_device_manager::DndAction {
        if accepted && self != Self::None {
            wl_data_device_manager::DndAction::Copy
        } else {
            wl_data_device_manager::DndAction::empty()
        }
    }
}

/// App callbacks run on the connection's thread; no callbacks survive run().
pub trait Application {
    /// A toplevel wants to close. Legacy clients receive the event and close on return.
    /// Override this to keep the request while asking, then accept or cancel it.
    fn close_requested(&mut self, request: CloseRequest, window: &mut Surface) -> Result<()> {
        self.event(Event::CloseRequested, window)?;
        request.accept();
        Ok(())
    }

    /// The restricted parent adapter of a nested modal host. Ordinary applications
    /// and legacy dialogs return None; the adapter never receives parent input.
    fn modal_parent(&mut self) -> Option<&mut dyn Application> {
        None
    }

    /// Request server control layout before the first configure (fallback if absent).
    fn window_control_buttons(&self) -> ControlsButtons {
        ControlsButtons::All
    }
    fn window_controls(&self) -> bool {
        false
    }
    /// Content-derived limits a toplevel needs on its initial commit.
    fn initial_size_limits(&self) -> Option<((u32, u32), (u32, u32))> {
        None
    }
    /// Hand off a caller's launch token when creating the window. The host sends it once
    /// after flushing the first painted root commit and keeps the window open on rejection.
    fn take_startup_activation(&mut self) -> Option<String> {
        None
    }
    fn idle(&mut self, _window: &mut Surface) -> Result<()> {
        Ok(())
    }
    fn poll_interval_ms(&self) -> u32 {
        1000
    }
    fn event(&mut self, event: Event, window: &mut Surface) -> Result<()>;
    fn paint(&mut self, frame: Frame) -> Result<Painted>;
    fn material(&self) -> Option<Material>;
    /// The window's own background (D6), sent with every frame. Hyalo paints it.
    fn window_background(&self) -> Option<WindowBackground> {
        None
    }
    /// After a painted frame's root commit has been flushed to the compositor.
    fn committed(&mut self, _commit: u64) {}
}
const ROOT_PAINT_RETRY_DELAY: Duration = Duration::from_millis(250);

#[derive(Default)]
struct RootPaintRecovery {
    enabled: bool,
    has_frame: bool,
    retry_at: Option<Instant>,
    last_error: Option<String>,
}
impl RootPaintRecovery {
    fn ready(&self, now: Instant) -> bool {
        self.retry_at.is_none_or(|retry| now >= retry)
    }

    fn failed(&mut self, now: Instant, error: String) -> Result<()> {
        if !self.enabled || !self.has_frame {
            return Err(error);
        }
        if self.last_error.as_ref() != Some(&error) {
            eprintln!("nk-wayland: keeping the last frame: {error}");
            self.last_error = Some(error);
        }
        self.retry_at = Some(now + ROOT_PAINT_RETRY_DELAY);
        Ok(())
    }

    fn committed(&mut self) {
        self.has_frame = true;
        self.retry_at = None;
        self.last_error = None;
    }
}

struct Buffer {
    proxy: wl_buffer::WlBuffer,
    map: MmapMut,
    width: u16,
    height: u16,
    busy: bool,
    /// What of it differs from the frame submitted last, `[x, y, width, height]` in buffer
    /// pixels: the only parts written again when it is reused (empty: none does).
    stale: Vec<[u16; 4]>,
}

/// What `Application::paint` gives: every pixel of the frame (native-endian wl_shm
/// ARGB8888, premultiplied), and, from a painter that keeps its last frame
/// (`nk_render::RetainedFrame`), the rectangles that changed since the frame before. With
/// them the surface neither compares the two frames nor copies what did not
/// change; without it (`From<Vec<u8>>`) it compares them.
pub struct Painted {
    bytes: std::sync::Arc<Vec<u8>>,
    changed: Option<Vec<[u16; 4]>>,
}
impl Painted {
    /// A kept frame: `changed` is rectangles `[x, y, width, height]` in device pixels, empty
    /// when no pixel changed, relative to the frame this painter gave last. The surface submits
    /// every frame it is given, so that frame is the one it shows.
    pub fn kept(bytes: std::sync::Arc<Vec<u8>>, changed: Vec<[u16; 4]>) -> Self {
        Self {
            bytes,
            changed: Some(changed),
        }
    }
    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }
    /// The pixels as a vector of their own (a copy only while the painter still holds them).
    pub fn into_vec(self) -> Vec<u8> {
        std::sync::Arc::try_unwrap(self.bytes).unwrap_or_else(|shared| (*shared).clone())
    }
}
impl From<Vec<u8>> for Painted {
    fn from(bytes: Vec<u8>) -> Self {
        Self {
            bytes: std::sync::Arc::new(bytes),
            changed: None,
        }
    }
}

/// The smallest rectangle holding both (`[x, y, width, height]`).
fn union([ax, ay, aw, ah]: [u16; 4], [bx, by, bw, bh]: [u16; 4]) -> [u16; 4] {
    let (x, y) = (ax.min(bx), ay.min(by));
    let right = (ax + aw).max(bx + bw);
    let bottom = (ay + ah).max(by + bh);
    [x, y, right - x, bottom - y]
}

/// The rectangles a buffer remembers it missed; past these it is one around them all.
const STALE: usize = 8;

/// Adds `changed` to what a buffer in use is missing.
fn miss(stale: &mut Vec<[u16; 4]>, changed: &[[u16; 4]]) {
    stale.extend(
        changed
            .iter()
            .filter(|r| !stale.contains(r))
            .copied()
            .collect::<Vec<_>>(),
    );
    if stale.len() > STALE {
        *stale = stale.drain(..).reduce(union).into_iter().collect();
    }
}

/// Bring a reused buffer up to the frame `bytes`: what of it was stale, and what `damage`
/// changed now, is copied; the rest already holds these pixels.
fn write_slot(
    bytes: &[u8],
    width_px: u16,
    damage: &[[u16; 4]],
    map: &mut [u8],
    stale: &mut Vec<[u16; 4]>,
) {
    miss(stale, damage);
    for r in stale.drain(..) {
        copy_rect(bytes, map, width_px, r);
    }
}

/// A buffer of a pool (the root surface's, or a layer's): its pixels, what of them is
/// stale, and its size in pixels.
trait Pooled {
    fn parts(&mut self) -> (&mut [u8], &mut Vec<[u16; 4]>, (u16, u16));
}
impl Pooled for Buffer {
    fn parts(&mut self) -> (&mut [u8], &mut Vec<[u16; 4]>, (u16, u16)) {
        (&mut self.map, &mut self.stale, (self.width, self.height))
    }
}

/// Bring the free buffer `slot` up to the frame `bytes` (`size` pixels): it takes what it
/// missed and what `changed`, and the change is then missing from every other buffer of
/// that size, which takes it when it is next written.
fn write_pool(
    pool: &mut [impl Pooled],
    slot: usize,
    size: (u16, u16),
    bytes: &[u8],
    changed: &[[u16; 4]],
) {
    for (i, b) in pool.iter_mut().enumerate() {
        let (map, stale, its) = b.parts();
        if i == slot {
            write_slot(bytes, size.0, changed, map, stale);
        } else if its == size {
            miss(stale, changed);
        }
    }
}

/// Copy the rectangle `[x, y, width, height]` of a full frame `width_px` wide.
fn copy_rect(src: &[u8], dst: &mut [u8], width_px: u16, [x, y, w, h]: [u16; 4]) {
    let stride = usize::from(width_px) * 4;
    let (start, len) = (usize::from(x) * 4, usize::from(w) * 4);
    for row in usize::from(y)..usize::from(y) + usize::from(h) {
        let at = row * stride + start;
        dst[at..at + len].copy_from_slice(&src[at..at + len]);
    }
}

struct PreparedRootBuffer {
    frame: Frame,
    slot: usize,
    damage: Vec<[u16; 4]>,
}
struct Offer {
    proxy: wl_data_offer::WlDataOffer,
    utf8: bool,
    plain: bool,
    /// Every type it offers, in order (a drag's offer is described by these).
    mimes: Vec<String>,
    /// What a drag's source lets be done with it.
    actions: wl_data_device_manager::DndAction,
}
/// A drag from any client over the root surface, until it leaves or its drop is read.
struct Drag {
    offer: wl_data_offer::WlDataOffer,
    serial: u32,
    /// Where the surface it is over lies in the window's.
    at: (f64, f64),
    /// The type the app accepts now (`accept_drop`), if any.
    accepted: Option<String>,
    action: DropAction,
    preview_requested: bool,
    preview: Option<(String, drop_preview::Preview)>,
    cached: Option<(String, Vec<u8>)>,
}
/// A drop being read: its offer is finished once the data is all in.
struct Dropped {
    offer: wl_data_offer::WlDataOffer,
    serial: u32,
    mime: String,
    action: DropAction,
    transfer: Transfer,
}
struct Transfer {
    file: File,
    bytes: Vec<u8>,
}
struct Send {
    file: File,
    bytes: Vec<u8>,
    written: usize,
}
/// The picture a drag started here carries under the pointer: premultiplied ARGB8888 in
/// the compositor's byte order (as a frame's), `pixel_width` × `pixel_height`, shown at
/// `width` × `height` logical px with the point `hotspot` (logical) under the pointer.
#[derive(Clone, Debug)]
pub struct DragIcon {
    pub pixel_width: u16,
    pub pixel_height: u16,
    pub width: u32,
    pub height: u32,
    pub hotspot: (i32, i32),
    pub pixels: Vec<u8>,
}
/// Why `start_drag` started nothing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DragFailure {
    /// No wl_data_device on this connection.
    Unsupported,
    /// One is already under way.
    Busy,
    /// Nothing offered, or an icon whose pixels do not match its size.
    Invalid,
}
/// What is offered, in each of its types.
type Offers = Vec<(String, Vec<u8>)>;
/// A drag this window started: its source, what it offers, and its picture.
struct DragOut {
    source: wl_data_source::WlDataSource,
    offers: Vec<(String, Vec<u8>)>,
    icon: Option<(
        wl_surface::WlSurface,
        wl_buffer::WlBuffer,
        Option<wp_viewport::WpViewport>,
    )>,
    /// The compositor said the drop was made; `dnd_finished` or `cancelled` ends it.
    dropped: bool,
}
/// The particular wl_output bound on this connection. The registry number
/// identifies a removal, the connector name a request, and the proxy a frame.
struct BoundOutput {
    global: u32,
    proxy: wl_output::WlOutput,
    name: Option<String>,
    scale: i32,
}

impl BoundOutput {
    fn new(global: u32, proxy: wl_output::WlOutput) -> Self {
        Self {
            global,
            proxy,
            name: None,
            scale: 1,
        }
    }
}

/// Small phase-0 window host, not a general widget library.
pub struct Surface {
    protocol_queue: std::rc::Weak<std::cell::RefCell<wayland_client::EventQueue<Surface>>>,
    modal_hint: Option<modal::XdgDialogV1>,
    connection: Connection,
    foreign: foreign::Foreign,
    activation: Option<activation::xdg_activation_v1::XdgActivationV1>,
    focus_grab: focus_grab::FocusGrab,
    startup_activation: Option<String>,
    tokens: token::Tokens,
    capture_sources: capture::Sources,
    captures: capture::Captures,
    wake: Option<WakeSource>,
    controls: controls::Controls,
    maximized: bool,
    wm: Option<xdg_wm_base::XdgWmBase>,
    fractional_manager: Option<wp_fractional_scale_manager_v1::WpFractionalScaleManagerV1>,
    materials: Option<nidara_material_manager_v1::NidaraMaterialManagerV1>,
    drag_feedback: Option<nidara_drag_feedback_v1::NidaraDragFeedbackV1>,
    compositor: Option<wl_compositor::WlCompositor>,
    subcompositor: Option<wl_subcompositor::WlSubcompositor>,
    layers_manager: Option<nidara_layers_manager_v1::NidaraLayersManagerV1>,
    viewporter: Option<wp_viewporter::WpViewporter>,
    layers: Vec<layers::Layer>,
    pointer_layer: Option<LayerId>,
    pointer_popup: Option<PopupId>,
    overlay: Vec<popup_overlay::Overlay>,
    block_popup_release: bool,
    block_popup_repeat: bool,
    pointer_inside: bool,
    pointer_position: (f64, f64),
    /// Wheel detents announced for the next horizontal and vertical `axis` of this frame.
    detents: [Option<f64>; 2],
    ignore_input_before: Option<u32>,
    globals: Vec<(u32, String, u32)>,
    surface: Option<wl_surface::WlSurface>,
    xdg: Option<xdg_surface::XdgSurface>,
    toplevel: Option<xdg_toplevel::XdgToplevel>,
    layer_shell: Option<layer_shell::zwlr_layer_shell_v1::ZwlrLayerShellV1>,
    layer_surface: Option<layer_shell::zwlr_layer_surface_v1::ZwlrLayerSurfaceV1>,
    /// The host's placement policy to restore after a menu borrows its keyboard.
    layer_keyboard: layer_shell::KeyboardMode,
    lock_surface: Option<session_lock::ext_session_lock_surface_v1::ExtSessionLockSurfaceV1>,
    popup: Option<xdg_popup::XdgPopup>,
    positioner: Option<xdg_positioner::XdgPositioner>,
    shm: Option<wl_shm::WlShm>,
    seat: Option<wl_seat::WlSeat>,
    keyboard_proxy: Option<wl_keyboard::WlKeyboard>,
    pointer: Option<wl_pointer::WlPointer>,
    /// The pointer's shape over our surfaces (`wp_cursor_shape_v1`): the plain arrow, set on
    /// every enter. Without it a surface shows whatever the last client left there — a
    /// drag's "+" stayed over the dock after the drop until the pointer left it.
    cursor_shape: Option<wp_cursor_shape_manager_v1::WpCursorShapeManagerV1>,
    cursor_enter: Option<(u32, CursorShape)>,
    cursor_device: Option<wp_cursor_shape_device_v1::WpCursorShapeDeviceV1>,
    text_manager: Option<zwp_text_input_manager_v3::ZwpTextInputManagerV3>,
    text: Option<zwp_text_input_v3::ZwpTextInputV3>,
    material: Option<nidara_material_v1::NidaraMaterialV1>,
    viewport: Option<wp_viewport::WpViewport>,
    fractional: Option<wp_fractional_scale_v1::WpFractionalScaleV1>,
    /// Integer scale (without viewporter + fractional-scale): preferred_buffer_scale,
    /// else the largest scale of the outputs the surface is on.
    outputs: std::collections::HashMap<wayland_client::backend::ObjectId, BoundOutput>,
    entered: std::collections::HashSet<wayland_client::backend::ObjectId>,
    commits: u64,
    app_id: &'static str,
    presentation: Option<wp_presentation::WpPresentation>,
    data_manager: Option<wl_data_device_manager::WlDataDeviceManager>,
    data: Option<wl_data_device::WlDataDevice>,
    offers: Vec<Offer>,
    selection: Option<wl_data_offer::WlDataOffer>,
    sources: Vec<(wl_data_source::WlDataSource, Offers)>,
    drag_out: Option<DragOut>,
    receive: Option<clipboard::PasteRead>,
    next_paste_request: u64,
    sends: Vec<Send>,
    drag: Option<Drag>,
    dropped: Option<Dropped>,
    buffers: Vec<Buffer>,
    /// The submitted content can be newer than the contents of the next free slot.
    submitted: Option<(Frame, wayland_client::backend::ObjectId)>,
    events: Vec<Event>,
    keyboard: Keyboard,
    qh: QueueHandle<Self>,
    width: u32,
    height: u32,
    pending_size: Option<(u32, u32)>,
    configure_bounds: (u32, u32),
    popup_geometry: popup::Geometry,
    scale: u32,
    configured: bool,
    dirty: bool,
    frame_pending: bool,
    prepare_paint: bool,
    root_paint: RootPaintRecovery,
    /// The frame submitted last is the app's last kept frame (`Painted::kept`): the next
    /// one's rectangle is relative to it.
    kept_chain: bool,
    closed: bool,
    close_requests: close::CloseRequests,
    serial: u32,
    ime_serial: u32,
    ime_entered: bool,
    ime_enabled: bool,
    ime_sync: bool,
    input_from_ime: bool,
    input: TextInput,
    sent_input: Option<TextInput>,
    ime_pending: ImeBatch,
    input_layer: Option<LayerId>,
    cursor_pending: bool,
    skip_material: bool,
    capabilities: Capabilities,
}
/// Standard pointer shapes supported by the surface's cursor protocol.
pub use wp_cursor_shape_device_v1::Shape as CursorShape;

impl Surface {
    /// Update the caller's translated title on an existing xdg toplevel.
    pub fn set_title(&mut self, title: &str) -> Result<()> {
        if title.contains('\0') {
            return Err("window title contains NUL".into());
        }
        self.toplevel
            .as_ref()
            .ok_or("title requires an xdg toplevel")?
            .set_title(title.into());
        Ok(())
    }
    pub fn capabilities(&self) -> Capabilities {
        self.capabilities
    }
    /// End the run loop. Pending paste, activation and capture requests receive
    /// their terminal event before it ends.
    pub fn close(&mut self) {
        self.closed = true;
        self.close_requests = Default::default();
    }
    /// Turn outstanding or undelivered results into one terminal event per request.
    fn end_requests(&mut self, rest: Vec<Event>, app: &mut impl Application) -> Result<()> {
        // A drag still under way ends with the window, not dropped.
        self.end_drag_out(false);
        self.cancel_paste();
        let mut tail = terminals_on_close(rest.into_iter().chain(std::mem::take(&mut self.events)));
        self.tokens.close_all(&mut tail);
        self.captures.close_all(&mut tail);
        for e in tail {
            app.event(e, self)?;
        }
        Ok(())
    }
    /// Content-derived toplevel bounds; zero has xdg-shell's "no limit" meaning.
    pub fn set_size_limits(&mut self, minimum: (u32, u32), maximum: (u32, u32)) -> Result<()> {
        if minimum.0 > i32::MAX as u32
            || minimum.1 > i32::MAX as u32
            || maximum.0 > i32::MAX as u32
            || maximum.1 > i32::MAX as u32
            || (maximum.0 != 0 && minimum.0 > maximum.0)
            || (maximum.1 != 0 && minimum.1 > maximum.1)
        {
            return Err("invalid toplevel size limits".into());
        }
        let top = self
            .toplevel
            .as_ref()
            .ok_or("size limits require a toplevel")?;
        top.set_min_size(minimum.0 as i32, minimum.1 as i32);
        top.set_max_size(maximum.0 as i32, maximum.1 as i32);
        Ok(())
    }
    pub fn is_closed(&self) -> bool {
        self.closed
    }
    /// Whether the seat's keyboard currently targets the root surface.
    pub fn has_keyboard_focus(&self) -> bool {
        self.keyboard.root_enter.is_some()
    }
    pub fn size(&self) -> (u32, u32) {
        (self.width, self.height)
    }
    /// The compositor's suggested toplevel bounds. Zero means no suggestion on
    /// that axis, including on compositors predating xdg-shell version 4.
    pub fn configure_bounds(&self) -> (u32, u32) {
        self.configure_bounds
    }
    /// Choose a new logical size for a content-sized toplevel. The caller must
    /// update its layout before the next paint if the size changed.
    pub fn set_fixed_size(&mut self, size: (u32, u32)) -> Result<bool> {
        if size.0 == 0 || size.1 == 0 {
            return Err("fixed toplevel size must be positive".into());
        }
        self.set_size_limits(size, size)?;
        let changed = self.size() != size;
        if changed {
            (self.width, self.height) = size;
            self.redraw();
        }
        Ok(changed)
    }
    /// Change the root cursor only while focused. The protocol requires the
    /// serial from pointer enter, even after subsequent key/button events.
    pub fn set_root_cursor(&mut self, shape: CursorShape) {
        if self.root_pointer_position().is_some()
            && let Some((serial, current)) = &mut self.cursor_enter
            && *current != shape
            && let Some(d) = &self.cursor_device
        {
            d.set_shape(*serial, shape);
            *current = shape;
        }
    }
    /// Latest pointer focus on the root surface, in root-local logical coordinates.
    /// Modal menu filtering does not freeze this state. Query before closing a
    /// popup: its last child-local coordinates must not become root coordinates.
    pub fn root_pointer_position(&self) -> Option<(f64, f64)> {
        (self.pointer_inside && self.pointer_layer.is_none() && self.pointer_popup.is_none())
            .then_some(self.pointer_position)
    }
    /// Physical pixels per logical pixel on the window's current output.
    /// Whether Caps Lock is on, as the keyboard last said (the lock screen warns of it).
    pub fn caps_lock(&self) -> bool {
        self.keyboard.caps_lock()
    }
    pub fn scale(&self) -> f64 {
        f64::from(self.scale) / 120.
    }
    /// Root surface commits so far, the initial empty one included.
    pub fn commits(&self) -> u64 {
        self.commits
    }
    /// A painted root buffer has been committed and flushed to the compositor.
    pub fn has_painted_frame(&self) -> bool {
        self.root_paint.has_frame
    }
    pub fn redraw(&mut self) {
        self.dirty = true;
    }
    /// Let a toplevel or layer-shell root recover from local frame preparation
    /// errors after its first valid frame. Its last pixels stay attached.
    pub fn keep_last_frame_on_paint_error(&mut self) {
        if self.modal_hint.is_none() && (self.toplevel.is_some() || self.layer_surface.is_some()) {
            self.root_paint.enabled = true;
        }
    }

    /// Coalesce prepare requests until the end of a dispatch turn whose frame is ready.
    pub fn request_paint_preparation(&mut self) {
        self.prepare_paint = true;
    }
    pub fn set_text_input(&mut self, input: TextInput) {
        self.clear_layer_cursor();
        self.input = input;
        self.sync_ime();
    }
    fn sync_ime(&mut self) {
        let Some(t) = self.text.as_ref() else { return };
        // enable resets the compositor's previous surrounding context. Switching
        // purpose must do that too; merely omitting a password's text would
        // otherwise leave the preceding normal field's context at the IME.
        if self.ime_enabled
            && self
                .sent_input
                .as_ref()
                .is_some_and(|old| old.password != self.input.password)
        {
            t.disable();
            t.commit();
            self.ime_serial = self.ime_serial.wrapping_add(1);
            self.ime_enabled = false;
        }
        let enabled = self.ime_entered && self.input.focused;
        if enabled != self.ime_enabled {
            if enabled {
                t.enable();
            } else {
                t.disable();
            }
            self.ime_enabled = enabled;
            self.sent_input = None;
            self.ime_pending = ImeBatch::default();
            self.ime_sync = true;
            if !enabled {
                t.commit();
                self.ime_serial = self.ime_serial.wrapping_add(1);
                return;
            }
        }
        if !enabled || !self.ime_sync || self.sent_input.as_ref() == Some(&self.input) {
            return;
        }
        use zwp_text_input_v3::{ChangeCause, ContentHint, ContentPurpose};
        t.set_content_type(
            if self.input.password {
                ContentHint::HiddenText | ContentHint::SensitiveData
            } else {
                ContentHint::None
            },
            if self.input.password {
                ContentPurpose::Password
            } else {
                ContentPurpose::Normal
            },
        );
        if let Some((text, c, a)) = ime::surrounding(&self.input) {
            t.set_surrounding_text(text, c, a);
        } else if !self.input.password {
            t.set_surrounding_text(String::new(), 0, 0);
        }
        t.set_text_change_cause(if self.input_from_ime {
            ChangeCause::InputMethod
        } else {
            ChangeCause::Other
        });
        let [x, y, w, h] = self.input.rect;
        // The standard protocol remains root-local. Hyalo receives a layer's
        // local rectangle through its explicit, parent-committed association.
        if self.input_layer.is_none() {
            t.set_cursor_rectangle(x, y, w.max(1), h.max(1));
        }
        t.commit();
        self.ime_serial = self.ime_serial.wrapping_add(1);
        self.sent_input = Some(self.input.clone());
    }
    /// Reset the IME's composition after a local pointer/caret edit.
    pub fn reset_ime(&mut self) {
        if self.ime_enabled
            && let Some(t) = &self.text
        {
            t.disable();
            t.commit();
            self.ime_serial = self.ime_serial.wrapping_add(1);
            self.ime_enabled = false;
        }
        self.sent_input = None;
        self.ime_pending = ImeBatch::default();
        self.sync_ime();
    }
    pub fn copy(&mut self, text: String) {
        let _ = self.try_copy(text);
    }

    /// Admit a selection offer before its caller commits a destructive cut. Wayland
    /// acknowledges neither selection ownership nor a future read by another client.
    pub fn try_copy(&mut self, text: String) -> Result<()> {
        let text = text.into_bytes();
        self.try_copy_data(vec![
            (MIME.into(), text.clone()),
            ("text/plain".into(), text),
        ])
    }

    /// `try_copy` of anything, in each of its types. With none, the clipboard is left empty.
    pub fn try_copy_data(&mut self, offers: Offers) -> Result<()> {
        if self.closed
            || self.lock_surface.is_some()
            || !self.has_keyboard_focus()
            || self.serial == 0
        {
            return Err("no focused clipboard source".into());
        }
        let (Some(m), Some(d)) = (&self.data_manager, &self.data) else {
            return Err("clipboard unavailable".into());
        };
        if offers.is_empty() {
            d.set_selection(None, self.serial);
            return Ok(());
        }
        let source = m.create_data_source(&self.qh, ());
        if !source.is_alive() {
            return Err("clipboard source unavailable".into());
        }
        for (mime, _) in &offers {
            source.offer(mime.clone());
        }
        if d.send_request(wl_data_device::Request::SetSelection {
            source: Some(source.clone()),
            serial: self.serial,
        })
        .is_err()
        {
            source.destroy();
            return Err("clipboard offer failed".into());
        }
        self.sources.push((source, offers));
        Ok(())
    }
    /// Whether a drop now would be taken, and as which of the drag's types: `Some(mime)`
    /// accepts it as a copy, `None` refuses it (the source shows that). Said again at
    /// every motion over a place that answers differently.
    pub fn accept_drop(&mut self, mime: Option<&str>) {
        self.accept_drop_with_feedback(mime, DragFeedback::Open);
    }
    /// Accept/refuse the same bounded offer, describing only what its Copy does.
    /// None intent refuses; the optional feedback never grants an action itself.
    pub fn accept_drop_with_feedback(&mut self, mime: Option<&str>, feedback: DragFeedback) {
        let Some(d) = &mut self.drag else {
            return;
        };
        let mime = mime.filter(|mime| {
            feedback != DragFeedback::None
                && (!d.preview_requested
                    || d.cached.as_ref().is_some_and(|(cached, _)| cached == mime))
        });
        let action = feedback.action(mime.is_some());
        d.offer.accept(d.serial, mime.map(str::to_owned));
        d.offer.set_actions(action, action);
        d.accepted = mime.map(str::to_owned);
        d.action = DropAction::Copy;
        let serial = d.serial;
        self.send_drag_feedback(
            serial,
            if mime.is_some() {
                feedback
            } else {
                DragFeedback::None
            },
        );
    }
    /// `accept_drop`, as a copy or a move: what it will be taken as, which is a copy where the
    /// source does not let the thing go. None when it is refused.
    pub fn accept_drop_as(&mut self, mime: Option<&str>, action: DropAction) -> Option<DropAction> {
        let source = self.drag_actions();
        let action = action.of(source).filter(|_| mime.is_some());
        self.accept_drop(mime.filter(|_| action.is_some()));
        let d = self.drag.as_mut()?;
        d.accepted.as_ref()?;
        d.action = action?;
        d.offer.set_actions(d.action.wire(), d.action.wire());
        action
    }
    fn drag_actions(&self) -> wl_data_device_manager::DndAction {
        let offer = self.drag.as_ref().map(|d| &d.offer);
        let found = self.offers.iter().find(|o| Some(&o.proxy) == offer);
        found.map_or(wl_data_device_manager::DndAction::empty(), |o| o.actions)
    }
    /// The modifier keys held now, as far as the window is told (it has the keyboard).
    pub fn held_modifiers(&self) -> PointerModifiers {
        self.keyboard.pointer_modifiers()
    }
    fn send_drag_feedback(&self, serial: u32, intent: DragFeedback) {
        if let (Some(feedback), Some(surface)) = (&self.drag_feedback, &self.surface) {
            feedback.set_feedback(surface, serial, intent.wire());
        }
    }

    /// Read one offered type during hover, once per offer. This does not accept
    /// an action or finish the drag. The cached bytes are reused if it is dropped.
    pub fn preview_drop(&mut self, mime: &str) -> bool {
        let Some(d) = &mut self.drag else {
            return false;
        };
        if d.preview_requested
            || !self
                .offers
                .iter()
                .any(|o| o.proxy == d.offer && o.mimes.iter().any(|m| m == mime))
        {
            return false;
        }
        d.preview_requested = true;
        d.accepted = None;
        d.offer.accept(d.serial, None);
        let none = wl_data_device_manager::DndAction::empty();
        d.offer.set_actions(none, none);
        let pipe = rustix::pipe::pipe().and_then(|(read, write)| {
            rustix::fs::fcntl_setfl(&read, rustix::fs::OFlags::NONBLOCK)?;
            Ok((read, write))
        });
        let Ok((read, write)) = pipe else {
            self.events.push(Event::DragPreview {
                mime: mime.into(),
                data: None,
            });
            return false;
        };
        d.offer.receive(mime.into(), write.as_fd());
        drop(write);
        d.preview = Some((
            mime.into(),
            drop_preview::Preview::new(read.into(), Instant::now()),
        ));
        true
    }

    /// Start a drag from the root surface with the press `serial` (a button held now):
    /// it offers each `(mime, data)` as a copy, or to be moved too where `movable`, and `icon`
    /// follows the pointer. The data
    /// is handed to whoever asks for it while the drag lasts; `Event::DragEnded` says how
    /// it ended. Ours, not a toolkit look: the app paints the icon.
    pub fn start_drag(
        &mut self,
        serial: u32,
        offers: Vec<(String, Vec<u8>)>,
        movable: bool,
        icon: Option<DragIcon>,
    ) -> std::result::Result<(), DragFailure> {
        let (Some(m), Some(d), Some(origin), Some(compositor)) = (
            &self.data_manager,
            &self.data,
            &self.surface,
            &self.compositor,
        ) else {
            return Err(DragFailure::Unsupported);
        };
        if self.drag_out.is_some() {
            return Err(DragFailure::Busy);
        }
        if offers.is_empty()
            || icon.as_ref().is_some_and(|i| {
                i.pixels.len() != i.pixel_width as usize * i.pixel_height as usize * 4
                    || i.pixel_width == 0
                    || i.pixel_height == 0
            })
        {
            return Err(DragFailure::Invalid);
        }
        let source = m.create_data_source(&self.qh, ());
        for (mime, _) in &offers {
            source.offer(mime.clone());
        }
        let mut actions = DropAction::Copy.wire();
        if movable {
            actions |= DropAction::Move.wire();
        }
        source.set_actions(actions);
        let icon = icon.and_then(|i| {
            let shm = self.shm.as_ref()?;
            let size = i.pixels.len();
            let fd = rustix::fs::memfd_create("nk-drag", rustix::fs::MemfdFlags::CLOEXEC).ok()?;
            let file = File::from(fd);
            file.set_len(size as u64).ok()?;
            // SAFETY: private memfd of this size, written once before it is attached.
            let mut map = unsafe { MmapMut::map_mut(&file) }.ok()?;
            map.copy_from_slice(&i.pixels);
            let pool = shm.create_pool(file.as_fd(), size as i32, &self.qh, ());
            let buffer = pool.create_buffer(
                0,
                i.pixel_width as i32,
                i.pixel_height as i32,
                i.pixel_width as i32 * 4,
                wl_shm::Format::Argb8888,
                &self.qh,
                (),
            );
            pool.destroy();
            let surface = compositor.create_surface(&self.qh, ());
            let viewport = self.viewporter.as_ref().map(|v| {
                let vp = v.get_viewport(&surface, &self.qh, ());
                vp.set_destination(i.width as i32, i.height as i32);
                vp
            });
            if viewport.is_none() {
                surface.set_buffer_scale((i.pixel_width as u32 / i.width.max(1)).max(1) as i32);
            }
            surface.attach(Some(&buffer), 0, 0);
            // Where the picture sits from the pointer: its hotspot under it.
            if surface.version() >= 5 {
                surface.offset(-i.hotspot.0, -i.hotspot.1);
            }
            surface.damage_buffer(0, 0, i.pixel_width as i32, i.pixel_height as i32);
            Some((surface, buffer, viewport))
        });
        d.start_drag(Some(&source), origin, icon.as_ref().map(|i| &i.0), serial);
        if let Some((surface, ..)) = &icon {
            surface.commit();
        }
        self.drag_out = Some(DragOut {
            source,
            offers,
            icon,
            dropped: false,
        });
        let _ = crate::flush::connection(&self.connection);
        Ok(())
    }
    /// A drag started here is over: its source and picture go, and the app is told once.
    fn end_drag_out(&mut self, dropped: bool) {
        let Some(out) = self.drag_out.take() else {
            return;
        };
        out.source.destroy();
        if let Some((surface, buffer, viewport)) = out.icon {
            if let Some(v) = viewport {
                v.destroy();
            }
            surface.destroy();
            buffer.destroy();
        }
        self.events.push(Event::DragEnded { dropped });
    }
    /// The drag over us ends here: its offer is no longer ours.
    fn end_drag(&mut self) {
        if let Some(d) = self.drag.take() {
            self.send_drag_feedback(d.serial, DragFeedback::None);
            self.offers.retain(|o| o.proxy != d.offer);
            d.offer.destroy();
            self.events.push(Event::DragLeave);
        }
    }
    fn transfers(&mut self) {
        if let Some(d) = &mut self.drag
            && let Some((mime, preview)) = &mut d.preview
            && let Some(result) = preview.poll(Instant::now())
        {
            let mime = mime.clone();
            let data = result.ok();
            d.cached = data.as_ref().map(|data| (mime.clone(), data.clone()));
            d.preview = None;
            self.events.push(Event::DragPreview { mime, data });
        }
        if let Some(d) = &mut self.dropped {
            let mut buf = [0; 8192];
            loop {
                match d.transfer.file.read(&mut buf) {
                    Ok(0) => {
                        let d = self.dropped.take().unwrap();
                        d.offer.finish();
                        self.offers.retain(|o| o.proxy != d.offer);
                        d.offer.destroy();
                        self.tokens.delivered(d.serial);
                        self.events.push(Event::Drop {
                            mime: d.mime,
                            data: d.transfer.bytes,
                            action: d.action,
                            serial: d.serial,
                        });
                        break;
                    }
                    Ok(n) => {
                        d.transfer.bytes.extend_from_slice(&buf[..n]);
                        if d.transfer.bytes.len() > 1024 * 1024 {
                            let d = self.dropped.take().unwrap();
                            self.offers.retain(|o| o.proxy != d.offer);
                            d.offer.destroy();
                            self.events.push(Event::DragLeave);
                            break;
                        }
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => break,
                    Err(_) => {
                        let d = self.dropped.take().unwrap();
                        self.offers.retain(|o| o.proxy != d.offer);
                        d.offer.destroy();
                        self.events.push(Event::DragLeave);
                        break;
                    }
                }
            }
        }
        self.poll_paste();
        self.sends.retain_mut(|s| {
            loop {
                match s.file.write(&s.bytes[s.written..]) {
                    Ok(0) => return false,
                    Ok(n) => {
                        s.written += n;
                        if s.written == s.bytes.len() {
                            return false;
                        }
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => return true,
                    Err(_) => return false,
                }
            }
        });
    }
    fn frame(&self) -> Result<Frame> {
        let scale = self.scale as f64 / 120.;
        let pw = (self.width as f64 * scale).ceil();
        let ph = (self.height as f64 * scale).ceil();
        if self.width == 0 || self.height == 0 || pw > 8192. || ph > 8192. || pw * ph > 32_000_000.
        {
            return Err("root buffer exceeds size limits (or is empty)".into());
        }
        Ok(Frame {
            width: self.width,
            height: self.height,
            pixel_width: pw as u16,
            pixel_height: ph as u16,
            scale,
            material: self.material.is_some() && !self.skip_material,
        })
    }
    fn preferred_scale(&mut self, scale: u32) {
        if self.popup.is_some() && !self.popup_geometry.allows_scale(scale) {
            eprintln!("nk-wayland: discarded scale {scale} of nested popup");
            return;
        }
        let scale = scale.max(1);
        self.events
            .push(Event::PreferredScale(f64::from(scale) / 120.));
        if scale != self.scale {
            self.scale = scale;
            self.dirty = true;
            self.events.push(Event::Configure);
        }
    }
    fn output_scale(&mut self) {
        if self.fractional.is_some() {
            return;
        }
        let scale = self
            .entered
            .iter()
            .filter_map(|id| self.outputs.get(id))
            .map(|output| output.scale)
            .max()
            .unwrap_or(1);
        self.preferred_scale((scale as u32).saturating_mul(120));
    }

    fn finish_turn(&mut self, app: &mut (impl Application + ?Sized)) -> RunResult<()> {
        app.idle(self)?;
        self.poll_close();
        if self.closed {
            return Ok(());
        }
        let ready = self.configured
            && !self.frame_pending
            && self.root_paint.ready(Instant::now())
            && self.buffers.iter().filter(|b| b.busy).count() < 2;
        let prepare = ready && std::mem::take(&mut self.prepare_paint);
        if prepare {
            app.event(Event::PreparePaint, self)?;
            if self.closed {
                return Ok(());
            }
        }
        if ready && self.dirty {
            self.paint(app)?;
        }
        let has_layers = self.layers.iter().any(|l| l.pending);
        if !self.dirty && (self.cursor_pending || has_layers) {
            if prepare && has_layers {
                // Layer-only paints share the same cadence without repainting the root.
                self.request_frame_callback();
            }
            self.commit_layers()?;
        }
        Ok(())
    }

    fn request_frame_callback(&mut self) {
        if !self.frame_pending {
            self.surface.as_ref().unwrap().frame(&self.qh, ());
            self.frame_pending = true;
        }
    }

    fn prepare_root_buffer(
        &mut self,
        app: &mut (impl Application + ?Sized),
    ) -> Result<PreparedRootBuffer> {
        let frame = self.frame()?;
        let chain = std::mem::take(&mut self.kept_chain);
        let mut painted = app.paint(frame)?;
        let changed = painted.changed.take();
        let bytes = painted.bytes();
        if bytes.len() != usize::from(frame.pixel_width) * usize::from(frame.pixel_height) * 4 {
            return Err("renderer returned a buffer of the wrong length".into());
        }

        // Do not discard an old buffer until the replacement pixels and storage
        // are ready. A busy buffer survives a size change until its release.
        let matching = |b: &Buffer| b.width == frame.pixel_width && b.height == frame.pixel_height;
        let replacement = (!self.buffers.iter().any(|b| !b.busy && matching(b)))
            .then(|| self.new_buffer(frame))
            .transpose()?;
        self.buffers.retain(|b| {
            let keep = b.busy || matching(b);
            if !keep {
                b.proxy.destroy();
            }
            keep
        });
        if let Some(buffer) = replacement {
            self.buffers.push(buffer);
        }
        // finish_turn already waited for a spare slot in the two-buffer pool.
        let slot = self
            .buffers
            .iter()
            .position(|b| !b.busy)
            .expect("root buffer slot");
        let previous = self.submitted.as_ref().and_then(|(old_frame, id)| {
            (*old_frame == frame)
                .then(|| self.buffers.iter().find(|b| b.proxy.id() == *id))
                .flatten()
        });
        // The compositor and client both read the submitted buffer here. Writes
        // only target the released slot: what of it is stale or changed now.
        let kept = changed.is_some();
        let damage = match (previous, changed) {
            (Some(_), Some(changed)) if chain => changed,
            (Some(buffer), _) => damage::changed(&buffer.map, bytes, frame.pixel_width)
                .into_iter()
                .collect(),
            (None, _) => vec![[0, 0, frame.pixel_width, frame.pixel_height]],
        };
        let size = (frame.pixel_width, frame.pixel_height);
        write_pool(&mut self.buffers, slot, size, bytes, &damage);
        self.kept_chain = kept;
        Ok(PreparedRootBuffer {
            frame,
            slot,
            damage,
        })
    }

    fn paint<A: Application + ?Sized>(&mut self, app: &mut A) -> RunResult<()> {
        let PreparedRootBuffer {
            frame,
            slot,
            damage,
        } = match self.prepare_root_buffer(app) {
            Ok(prepared) => prepared,
            Err(error) => {
                return self
                    .root_paint
                    .failed(Instant::now(), error)
                    .map_err(Into::into);
            }
        };
        let b = &mut self.buffers[slot];
        b.busy = true;
        let surface = self.surface.as_ref().unwrap().clone();
        if let Some(v) = &self.viewport {
            v.set_destination(self.width as i32, self.height as i32);
            surface.set_buffer_scale(1);
        } else {
            surface.set_buffer_scale((self.scale / 120) as i32);
        }
        if let Some(m) = &self.material {
            let material = if self.skip_material {
                None
            } else {
                app.material()
            };
            send_material(m, material.as_ref());
            if let Some(b) = app.window_background() {
                send_background(m, b);
            }
        }
        surface.attach(Some(&b.proxy), 0, 0);
        for [x, y, width, height] in damage {
            surface.damage_buffer(x.into(), y.into(), width.into(), height.into());
        }
        self.submitted = Some((frame, b.proxy.id()));
        self.request_frame_callback();
        self.commits += 1;
        if let Some(p) = &self.presentation {
            p.feedback(&surface, &self.qh, self.commits);
        }
        self.stage_layers();
        surface.commit();
        self.dirty = false;
        crate::flush::connection(&self.connection).map_err(|e| ModalRunError::Fatal(err(e)))?;
        self.root_paint.committed();
        if let Some(token) = self.startup_activation.take() {
            self.activate_at_startup(token);
        }
        app.committed(self.commits);
        Ok(())
    }
    fn new_buffer(&self, frame: Frame) -> Result<Buffer> {
        let size = frame.pixel_width as usize * frame.pixel_height as usize * 4;
        let fd =
            rustix::fs::memfd_create("nk-frame", rustix::fs::MemfdFlags::CLOEXEC).map_err(err)?;
        let file = File::from(fd);
        file.set_len(size as u64).map_err(err)?;
        // SAFETY: private memfd, fixed size for this buffer's lifetime. This
        // mapping is written only after wl_buffer.release (busy=false).
        let map = unsafe { MmapMut::map_mut(&file) }.map_err(err)?;
        let pool = self
            .shm
            .as_ref()
            .unwrap()
            .create_pool(file.as_fd(), size as i32, &self.qh, ());
        let proxy = pool.create_buffer(
            0,
            frame.pixel_width as i32,
            frame.pixel_height as i32,
            frame.pixel_width as i32 * 4,
            wl_shm::Format::Argb8888,
            &self.qh,
            (),
        );
        pool.destroy();
        Ok(Buffer {
            proxy,
            map,
            width: frame.pixel_width,
            height: frame.pixel_height,
            busy: false,
            stale: vec![[0, 0, frame.pixel_width, frame.pixel_height]],
        })
    }
}
/// Whether an open menu keeps `event` from the window under it. The menu is a barrier to
/// the owner's pointer motion and scrolling, so nothing under it lights up or moves; a menu
/// that tracks its owner's headings lets motion through. The pointer leaving the owner
/// always passes: it only clears hover, and dropping it left the control hovered after a
/// choice made outside the window, until the pointer came back.
fn menu_blocks_owner(event: &Event, track_owner: bool) -> bool {
    match event {
        Event::PointerLeave => false,
        Event::Motion(..) => !track_owner,
        Event::Scroll(_) | Event::HorizontalScroll(_) => true,
        _ => false,
    }
}
/// Of what the app did not read before closing, only the requests' terminals remain,
/// and none of them a success.
fn terminals_on_close(events: impl IntoIterator<Item = Event>) -> Vec<Event> {
    events
        .into_iter()
        .filter_map(|e| match e {
            Event::ActivationToken { request, .. } => Some(Event::ActivationTokenFailed {
                request,
                reason: TokenFailure::Closed,
            }),
            Event::Capture { id, result: Ok(_) } => Some(Event::Capture {
                id,
                result: Err(CaptureFailure::Closed),
            }),
            Event::PasteReply { request, .. } => Some(Event::PasteReply {
                request,
                text: None,
            }),
            e @ (Event::ActivationTokenFailed { .. }
            | Event::Capture { .. }
            | Event::DragEnded { .. }) => Some(e),
            _ => None,
        })
        .collect()
}
#[cfg(test)]
mod close_tests {
    use super::*;
    #[test]
    fn closing_keeps_one_terminal_per_request_and_no_success() {
        let image = Image {
            width: 1,
            height: 1,
            rgba: vec![0; 4],
        };
        let out = terminals_on_close([
            Event::Motion(1., 2.),
            Event::DragPreview {
                mime: "text/uri-list".into(),
                data: Some(b"file:///a".to_vec()),
            },
            Event::Capture {
                id: CaptureId(1),
                result: Ok(image),
            },
            Event::Capture {
                id: CaptureId(2),
                result: Err(CaptureFailure::Stopped),
            },
            Event::PasteReply {
                request: 3,
                text: Some("undelivered clipboard text".into()),
            },
            Event::PasteReply {
                request: 4,
                text: None,
            },
            Event::FrameDone,
        ]);
        assert!(matches!(
            out.as_slice(),
            [
                Event::Capture {
                    id: CaptureId(1),
                    result: Err(CaptureFailure::Closed)
                },
                Event::Capture {
                    id: CaptureId(2),
                    result: Err(CaptureFailure::Stopped)
                },
                Event::PasteReply {
                    request: 3,
                    text: None
                },
                Event::PasteReply {
                    request: 4,
                    text: None
                }
            ]
        ));
    }
}
fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}

#[derive(Clone, Copy)]
pub struct Options<'a> {
    pub material: bool,
    pub map: bool,
    pub app_id: &'static str,
    pub title: &'a str,
    /// Logical size until the compositor configures one.
    pub size: (u32, u32),
    /// Refuse to start without `nidara-material-v1` (Hyalo), with this message.
    pub require_material: Option<&'static str>,
}
/// What the compositor offers, from its globals (PHASE1.md D5). The four required
/// protocols refuse the start; every other one has a fallback.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Capabilities {
    /// viewporter AND fractional-scale-v1; otherwise integer buffer scale.
    pub fractional: bool,
    /// nidara-material-v1; otherwise the app paints an opaque base.
    pub material: bool,
    /// nidara-layers-v1 (+ subcompositor, viewporter, material); otherwise the app animates.
    pub layers: bool,
    /// text-input-v3; otherwise typing works and composition does not.
    pub text_input: bool,
    /// wp_presentation; otherwise frame callbacks only.
    pub presentation: bool,
    /// zxdg_exporter_v2; otherwise portal dialogs may be unparented.
    pub foreign_parent: bool,
    /// xdg_activation_v1; consumes caller tokens without guaranteeing focus.
    pub activation: bool,
    /// nidara-drag-feedback-v1; otherwise standard negotiated drag cursors.
    pub drag_feedback: bool,
    /// hyprland_focus_grab_manager_v1; otherwise a panel that closes on an outside
    /// press has to take the whole output's input to see it.
    pub focus_grab: bool,
}
const REQUIRED: [&str; 4] = ["wl_compositor", "wl_shm", "xdg_wm_base", "wl_seat"];
pub fn capabilities<'a>(globals: impl IntoIterator<Item = &'a str>) -> Result<Capabilities> {
    let names: std::collections::HashSet<&str> = globals.into_iter().collect();
    if let Some(missing) = REQUIRED.iter().find(|n| !names.contains(*n)) {
        return Err(format!("required Wayland protocol missing: {missing}"));
    }
    let has = |n: &str| names.contains(n);
    let material = has("nidara_material_manager_v1");
    Ok(Capabilities {
        fractional: has("wp_viewporter") && has("wp_fractional_scale_manager_v1"),
        material,
        layers: material
            && has("wp_viewporter")
            && has("wl_subcompositor")
            && has("nidara_layers_manager_v1"),
        text_input: has("zwp_text_input_manager_v3"),
        presentation: has("wp_presentation"),
        foreign_parent: has("zxdg_exporter_v2"),
        activation: has("xdg_activation_v1"),
        drag_feedback: has("nidara_drag_feedback_v1"),
        focus_grab: has("hyprland_focus_grab_manager_v1"),
    })
}
pub fn run(app: impl Application, options: Options<'_>, start: Instant) -> Result<()> {
    run_inner(app, options, start, None, None, None, None)
        .map(|_| ())
        .map_err(String::from)
}
/// `run`, with another thread able to reach the app (`Event::Wake`) instead of waiting for
/// its next poll: Settings answers a request to show a page as it arrives.
pub fn run_woken(
    app: impl Application,
    options: Options<'_>,
    wake: WakeSource,
    start: Instant,
) -> Result<()> {
    let root = Some(Root::Toplevel(Some(wake)));
    run_inner(app, options, start, None, None, root, None)
        .map(|_| ())
        .map_err(String::from)
}
/// A layer-shell root (SHELL-SURFACES.md §1) on its own connection: the one
/// `OutputWatch::bind_output` made when `layer.output` is set, else a new one. `options.size`
/// is the initial logical size; `options.title` is unused. Ends on `Event::Closed` or
/// `Toplevel::close`. With `wake`, another thread can reach the app (`Event::Wake`): the
/// shell ends a dock with it when the watcher reports its output removed.
pub fn run_layer(
    app: impl Application,
    options: Options<'_>,
    layer: ShellSurfaceSpec,
    wake: Option<WakeSource>,
    start: Instant,
) -> Result<()> {
    layer.placement.validate()?;
    if layer.namespace.is_empty() || layer.namespace.contains('\0') {
        return Err("layer namespace must be nonempty text".into());
    }
    run_inner(
        app,
        options,
        start,
        None,
        None,
        Some(Root::Layer(layer, wake)),
        None,
    )
    .map(|_| ())
    .map_err(String::from)
}
/// A modal xdg toplevel on the SAME connection; set_parent cannot name a
/// surface from another connection. The parent event queue resumes on close.
pub fn run_dialog(app: impl Application, parent: &mut Surface) -> Result<()> {
    run_dialog_with_options(
        app,
        parent,
        Options {
            material: true,
            map: true,
            app_id: parent.app_id,
            title: "Correct error",
            size: (500, 300),
            require_material: None,
        },
    )
}
/// Caller-sized modal dialog on the parent's connection and application identity.
pub fn run_dialog_with_options(
    app: impl Application,
    parent: &mut Surface,
    options: Options<'_>,
) -> Result<()> {
    run_dialog_checked(app, parent, options).map_err(String::from)
}

/// Run a same-connection dialog and distinguish a local child failure from
/// failure of the parent or shared transport. Child teardown precedes return.
pub fn run_dialog_checked(
    app: impl Application,
    parent: &mut Surface,
    mut options: Options<'_>,
) -> std::result::Result<(), ModalRunError> {
    if options.size.0 == 0 || options.size.1 == 0 {
        return Err(ModalRunError::Child("dialog needs a nonempty size".into()));
    }
    options.app_id = parent.app_id;
    let result = run_inner(app, options, Instant::now(), Some(parent), None, None, None);
    if matches!(result, Err(ModalRunError::Child(_))) {
        // A failed child was cleaned up by Window::drop. Surface teardown must
        // reach the compositor before the parent resumes on a live connection.
        flush_loop(&parent.connection)?;
    }
    result.map(|_| ())
}

/// Open a portal dialog on its own connection. An unavailable parent falls back
/// to an independent window. Revocation after mapping closes the dialog.
pub fn run_foreign_dialog(
    app: impl Application,
    options: Options<'_>,
    parent_window: &str,
    modal: bool,
) -> Result<()> {
    let handle = parent_window
        .strip_prefix("wayland:")
        .filter(|handle| !handle.is_empty() && !handle.contains('\0'));
    if !parent_window.is_empty() && handle.is_none() {
        eprintln!("nk-wayland: invalid portal parent identifier; opening without a parent");
    }
    run_inner(
        app,
        options,
        Instant::now(),
        None,
        None,
        None,
        Some(ForeignRole::Portal { handle, modal }),
    )
    .map(|_| ())
    .map_err(String::from)
}

enum ForeignRole<'a> {
    Portal {
        handle: Option<&'a str>,
        modal: bool,
    },
    Auxiliary {
        handle: &'a str,
        owner: std::sync::Weak<()>,
    },
}

/// Run on the auxiliary's thread. Unlike a portal dialog it must never fall
/// back to an independent window when the parent cannot be imported.
pub fn run_auxiliary(
    app: impl Application,
    mut options: Options<'_>,
    parent: AuxiliaryParent,
    wake: WakeSource,
) -> Result<()> {
    options.app_id = parent.app_id;
    let id = parent
        .handle
        .recv_timeout(std::time::Duration::from_secs(5))
        .map_err(|e| format!("auxiliary parent export: {e}"))?;
    let handle = id
        .strip_prefix("wayland:")
        .ok_or("invalid auxiliary parent")?;
    if parent.owner.upgrade().is_none() {
        return Ok(());
    }
    run_inner(
        app,
        options,
        Instant::now(),
        None,
        None,
        Some(Root::Toplevel(Some(wake))),
        Some(ForeignRole::Auxiliary {
            handle,
            owner: parent.owner,
        }),
    )
    .map(|_| ())
    .map_err(String::from)
}

/// The roots that are neither xdg toplevels nor popups.
enum Root {
    Layer(ShellSurfaceSpec, Option<WakeSource>),
    Lock(LockOutput, Option<WakeSource>),
    /// An ordinary toplevel that another thread wakes (`run_woken`).
    Toplevel(Option<WakeSource>),
}
/// One lock surface (`session_lock.rs`) for `output`, on the lock's connection and its own
/// event queue; run it on its own thread when there are several outputs. `options.map` and
/// `options.title` are unused: the compositor configures a lock surface unasked, at its
/// output's size. Ends on `Toplevel::close`, which the client reaches through `wake` once it
/// has unlocked (`SessionLock::unlock`).
pub fn run_lock_surface(
    app: impl Application,
    options: Options<'_>,
    output: LockOutput,
    wake: Option<WakeSource>,
    start: Instant,
) -> Result<()> {
    run_inner(
        app,
        options,
        start,
        None,
        None,
        Some(Root::Lock(output, wake)),
        None,
    )
    .map(|_| ())
    .map_err(String::from)
}

fn run_inner(
    mut app: impl Application,
    mut options: Options<'_>,
    start: Instant,
    mut parent: Option<&mut Surface>,
    popup_options: Option<(PopupPlacement, Option<u32>)>,
    mut root: Option<Root>,
    foreign_role: Option<ForeignRole<'_>>,
) -> RunResult<u32> {
    let own = match &root {
        Some(Root::Layer(spec, _)) => spec.output.as_ref().map(|o| o.connection.clone()),
        Some(Root::Lock(output, _)) => Some(output.output.connection.clone()),
        Some(Root::Toplevel(_)) | None => None,
    };
    if matches!(root, Some(Root::Lock(..))) {
        options.map = false;
    }
    let conn = if let Some(parent) = parent.as_deref() {
        parent.connection.clone()
    } else if let Some(own) = own {
        // The dock's own connection, where `OutputWatch::bind_output` bound its output.
        own
    } else {
        Connection::connect_to_env().map_err(|e| ModalRunError::Fatal(err(e)))?
    };
    let queue = std::rc::Rc::new(std::cell::RefCell::new(conn.new_event_queue::<Surface>()));
    let qh = queue.borrow().handle();
    let registry = conn.display().get_registry(&qh, ());
    let mut w = Surface {
        protocol_queue: std::rc::Rc::downgrade(&queue),
        modal_hint: None,
        connection: conn.clone(),
        foreign: foreign::Foreign::default(),
        activation: None,
        focus_grab: Default::default(),
        startup_activation: app.take_startup_activation(),
        tokens: Default::default(),
        capture_sources: Default::default(),
        captures: Default::default(),
        wake: None,
        controls: controls::Controls::default(),
        maximized: false,
        wm: None,
        fractional_manager: None,
        materials: None,
        drag_feedback: None,
        compositor: None,
        subcompositor: None,
        layers_manager: None,
        viewporter: None,
        layers: Vec::new(),
        pointer_layer: None,
        pointer_popup: None,
        overlay: Vec::new(),
        block_popup_release: false,
        block_popup_repeat: false,
        pointer_inside: false,
        detents: [None; 2],
        pointer_position: (0., 0.),
        ignore_input_before: None,
        globals: Vec::new(),
        surface: None,
        xdg: None,
        toplevel: None,
        layer_shell: None,
        layer_surface: None,
        layer_keyboard: layer_shell::KeyboardMode::None,
        lock_surface: None,
        popup: None,
        positioner: None,
        shm: None,
        seat: None,
        keyboard_proxy: None,
        pointer: None,
        text_manager: None,
        text: None,
        material: None,
        viewport: None,
        fractional: None,
        outputs: Default::default(),
        entered: Default::default(),
        commits: 0,
        app_id: options.app_id,
        presentation: None,
        data_manager: None,
        cursor_shape: None,
        cursor_device: None,
        cursor_enter: None,
        data: None,
        offers: Vec::new(),
        selection: None,
        sources: Vec::new(),
        receive: None,
        next_paste_request: 0,
        sends: Vec::new(),
        drag_out: None,
        drag: None,
        dropped: None,
        buffers: Vec::new(),
        submitted: None,
        kept_chain: false,
        events: Vec::new(),
        keyboard: Keyboard::new(),
        qh: qh.clone(),
        width: options.size.0,
        height: options.size.1,
        pending_size: None,
        configure_bounds: (0, 0),
        popup_geometry: Default::default(),
        scale: 120,
        configured: false,
        dirty: true,
        frame_pending: false,
        prepare_paint: false,
        root_paint: RootPaintRecovery::default(),
        closed: false,
        close_requests: Default::default(),
        serial: 0,
        ime_serial: 0,
        ime_entered: false,
        ime_enabled: false,
        ime_sync: true,
        input_from_ime: false,
        input: TextInput::default(),
        sent_input: None,
        ime_pending: ImeBatch::default(),
        input_layer: None,
        cursor_pending: false,
        skip_material: !options.material,
        capabilities: Capabilities::default(),
    };
    queue
        .borrow_mut()
        .roundtrip(&mut w)
        .map_err(|e| ModalRunError::Fatal(err(e)))?;
    macro_rules! bind {
        ($ty:ty,$version:expr) => {{
            w.globals
                .iter()
                .find(|(_, name, _)| name == <$ty>::interface().name)
                .map(|(id, _, v)| registry.bind::<$ty, _, _>(*id, (*v).min($version), &qh, ()))
        }};
    }
    let caps = capabilities(w.globals.iter().map(|(_, n, _)| n.as_str()))?;
    w.capabilities = caps;
    w.capabilities.material &= options.material;
    w.capabilities.layers &= w.capabilities.material;
    if let (Some(message), false) = (options.require_material, caps.material) {
        return Err(ModalRunError::Child(message.into()));
    }
    // v6: preferred_buffer_scale, the integer fallback's source.
    let compositor = bind!(wl_compositor::WlCompositor, 6).unwrap();
    // v4 advertises the suggested bounds of a content-sized toplevel.
    let base = bind!(xdg_wm_base::XdgWmBase, 4).unwrap();
    let materials = bind!(nidara_material_manager_v1::NidaraMaterialManagerV1, 1);
    w.drag_feedback = bind!(nidara_drag_feedback_v1::NidaraDragFeedbackV1, 1);
    let viewporter = bind!(wp_viewporter::WpViewporter, 1);
    let fraction = bind!(
        wp_fractional_scale_manager_v1::WpFractionalScaleManagerV1,
        1
    );
    w.subcompositor = bind!(wl_subcompositor::WlSubcompositor, 1);
    w.layers_manager = bind!(nidara_layers_manager_v1::NidaraLayersManagerV1, 1);
    w.controls.manager = bind!(
        controls::nidara_window_controls_manager_v1::NidaraWindowControlsManagerV1,
        1
    );
    // Only the fallback needs it (controls.rs, `request_server_decoration`).
    if w.controls.manager.is_none() {
        w.controls.decorations = bind!(
            controls::zxdg_decoration_manager_v1::ZxdgDecorationManagerV1,
            1
        );
    }
    w.wm = Some(base.clone());
    w.fractional_manager = fraction.clone();
    w.compositor = Some(compositor.clone());
    w.viewporter = viewporter.clone();
    w.shm = bind!(wl_shm::WlShm, 1);
    // v8: wheel detents as `axis_value120`.
    w.seat = bind!(wl_seat::WlSeat, 8);
    for (id, _, v) in w.globals.iter().filter(|(_, n, _)| n == "wl_output") {
        let output: wl_output::WlOutput = registry.bind(*id, (*v).min(4), &qh, ());
        w.outputs.insert(output.id(), BoundOutput::new(*id, output));
    }
    if matches!(root, Some(Root::Layer(..))) {
        // Only layer roots bind the capture managers and list the compositor's windows.
        use wayland_protocols::ext::{
            foreign_toplevel_list::v1::client::ext_foreign_toplevel_list_v1 as list,
            image_capture_source::v1::client::ext_foreign_toplevel_image_capture_source_manager_v1 as sources,
            image_capture_source::v1::client::ext_output_image_capture_source_manager_v1 as screens,
            image_copy_capture::v1::client::ext_image_copy_capture_manager_v1 as copy,
        };
        w.capture_sources.windows =
            bind!(sources::ExtForeignToplevelImageCaptureSourceManagerV1, 1);
        w.capture_sources.outputs = bind!(screens::ExtOutputImageCaptureSourceManagerV1, 1);
        w.capture_sources.copy = bind!(copy::ExtImageCopyCaptureManagerV1, 1);
        if w.capture_sources.windows.is_some() && w.capture_sources.copy.is_some() {
            w.capture_sources.list = bind!(list::ExtForeignToplevelListV1, 1);
        }
        w.layer_shell = bind!(layer_shell::zwlr_layer_shell_v1::ZwlrLayerShellV1, 4);
        if w.layer_shell.is_none() {
            return Err(ModalRunError::Child(
                "required Wayland protocol missing: zwlr_layer_shell_v1".into(),
            ));
        }
    }
    w.text_manager = bind!(zwp_text_input_manager_v3::ZwpTextInputManagerV3, 1);
    w.data_manager = bind!(wl_data_device_manager::WlDataDeviceManager, 3);
    w.cursor_shape = bind!(wp_cursor_shape_manager_v1::WpCursorShapeManagerV1, 1);
    w.presentation = bind!(wp_presentation::WpPresentation, 1);
    w.activation = bind!(activation::xdg_activation_v1::XdgActivationV1, 1);
    w.focus_grab.manager = bind!(focus_grab::Manager, 1);
    w.foreign.exporter = bind!(
        wayland_protocols::xdg::foreign::zv2::client::zxdg_exporter_v2::ZxdgExporterV2,
        1
    );
    let modal_manager = if popup_options.is_none()
        && (parent.is_some()
            || matches!(foreign_role, Some(ForeignRole::Portal { modal: true, .. })))
    {
        Some(bind!(modal::XdgWmDialogV1, 1).ok_or("modal dialog requires xdg_wm_dialog_v1")?)
    } else {
        None
    };
    let surface = compositor.create_surface(&qh, ());
    w.surface = Some(surface.clone());
    if let Some(Root::Toplevel(wake)) = &mut root {
        w.wake = wake.take();
    }
    if let Some(Root::Lock(output, wake)) = &mut root {
        w.wake = wake.take();
        w.make_lock_surface(&surface, output);
    } else if let Some(Root::Layer(spec, wake)) = root {
        w.wake = wake;
        // Bound by `OutputWatch::bind_output` and checked against the watcher: exactly
        // the instance it reported, never a newer output that reused the number.
        let output = spec.output.as_ref().map(|o| o.proxy.clone());
        let s = w.layer_shell.as_ref().unwrap().get_layer_surface(
            &surface,
            output.as_ref(),
            layer_shell::level(spec.layer),
            spec.namespace.into(),
            &qh,
            (),
        );
        spec.placement.send(&s);
        w.layer_keyboard = spec.placement.keyboard;
        w.layer_surface = Some(s);
        // The surface holds its output now; the dock has no other use for the object.
        if let Some(o) = &output
            && o.version() >= 3
        {
            o.release();
        }
    } else if let Some((placement, grab_serial)) = popup_options {
        let xdg = w.xdg.insert(base.get_xdg_surface(&surface, &qh, ()));
        let parent = parent.as_deref().ok_or("popup requires a parent")?;
        let parent_xdg = parent
            .xdg
            .as_ref()
            .ok_or("popup parent has no xdg surface")?;
        let positioner = base.create_positioner(&qh, ());
        placement.apply(&positioner)?;
        let popup = xdg.get_popup(Some(parent_xdg), &positioner, &qh, ());
        if let Some(serial) = grab_serial {
            popup.grab(
                parent.seat.as_ref().ok_or("popup grab requires a seat")?,
                serial,
            );
        }
        w.popup = Some(popup);
        w.positioner = Some(positioner);
    } else {
        let xdg = w.xdg.insert(base.get_xdg_surface(&surface, &qh, ()));
        let top = xdg.get_toplevel(&qh, ());
        w.toplevel = Some(top.clone());
        top.set_app_id(options.app_id.into());
        top.set_title(options.title.into());
        if let Some(parent) = parent.as_deref() {
            // A dialog derives its minimum from its content, not the ordinary
            // application window's historical 400x300 floor.
            top.set_parent(parent.toplevel.as_ref());
        }
        let handle = match foreign_role {
            Some(ForeignRole::Portal { handle, .. }) => handle,
            Some(ForeignRole::Auxiliary { handle, owner }) => {
                w.foreign.owner = Some(owner);
                Some(handle)
            }
            None => None,
        };
        if let Some(handle) = handle {
            if let Some(importer) = bind!(
                wayland_protocols::xdg::foreign::zv2::client::zxdg_importer_v2::ZxdgImporterV2,
                1
            ) {
                // Wait for a possible invalid-handle event before trying to set parentage.
                let imported = importer.import_toplevel(handle.to_owned(), &qh, ());
                w.foreign.imported = Some(imported);
                importer.destroy();
                queue
                    .borrow_mut()
                    .roundtrip(&mut w)
                    .map_err(|e| ModalRunError::Fatal(err(e)))?;
                if w.foreign.import_revoked {
                    if let Some(imported) = w.foreign.imported.take() {
                        imported.destroy();
                    }
                    if w.foreign.owner.is_some() {
                        return Err("auxiliary parent no longer available".into());
                    }
                    eprintln!(
                        "nk-wayland: portal parent could not be imported; opening without a parent"
                    );
                } else if let Some(imported) = &w.foreign.imported {
                    imported.set_parent_of(&surface);
                }
            } else {
                if w.foreign.owner.is_some() {
                    return Err("auxiliary window requires xdg-foreign-v2 importer".into());
                }
                eprintln!(
                    "nk-wayland: compositor cannot import portal parents; opening without a parent"
                );
            }
        }
        let limits = app.initial_size_limits();
        if let Some(manager) = modal_manager {
            let hint = manager.get_xdg_dialog(&top, &qh, ());
            hint.set_modal();
            w.modal_hint = Some(hint);
            manager.destroy();
        } else if limits.is_none() {
            top.set_min_size(400, 300);
        }
        if let Some((minimum, maximum)) = limits {
            w.set_size_limits(minimum, maximum)?;
        }
    }
    w.material = materials
        .as_ref()
        .map(|m| m.get_material(&surface, &qh, ()));
    w.materials = materials;
    // Both or neither: a fractional scale needs the viewport to say the logical size.
    if let (Some(viewporter), Some(fraction)) = (&viewporter, &fraction) {
        w.viewport = Some(viewporter.get_viewport(&surface, &qh, ()));
        w.fractional = Some(fraction.get_fractional_scale(&surface, &qh, ()));
    }
    if w.toplevel.is_some() && app.window_controls() {
        if w.request_window_controls() {
            w.set_window_control_buttons(app.window_control_buttons());
        } else {
            w.request_server_decoration();
        }
    }
    // Seat and manager order in registry is unspecified.
    if let (Some(m), Some(s)) = (&w.text_manager, &w.seat) {
        w.text = Some(m.get_text_input(s, &qh, ()));
    }
    if let (Some(m), Some(s)) = (&w.data_manager, &w.seat) {
        w.data = Some(m.get_data_device(s, &qh, ()));
    }
    if options.map {
        w.surface.as_ref().unwrap().commit();
        w.commits = 1;
    }
    let result = run_loop(&mut w, &mut app, &queue, start, parent.as_deref_mut());
    if let Some(parent) = parent
        && popup_options.is_none()
        && !matches!(result, Err(ModalRunError::Fatal(_)))
    {
        let serial = if w.serial == 0 {
            parent.serial
        } else {
            w.serial
        };
        parent.ignore_input_before = Some(serial);
        parent.keyboard.reset();
    }
    result.map(|_| w.serial)
}

fn flush_loop(connection: &Connection) -> RunResult<()> {
    crate::flush::connection(connection)
        .map_err(|e| ModalRunError::Fatal(format!("Wayland flush: {e}")))
}

fn run_loop(
    w: &mut Surface,
    app: &mut impl Application,
    queue: &std::cell::RefCell<wayland_client::EventQueue<Surface>>,
    start: Instant,
    mut parent: Option<&mut Surface>,
) -> RunResult<()> {
    let mut first = true;
    let mut first_callback = true;
    // What a batch still held when the app closed: its requests' terminals still count.
    let mut rest = Vec::new();
    while !w.closed {
        // Some compositors clear the relation without sending imported.destroyed.
        if w.foreign
            .owner
            .as_ref()
            .is_some_and(|owner| owner.upgrade().is_none())
        {
            w.close();
            break;
        }
        w.poll_close();
        if w.closed {
            break;
        }
        queue
            .borrow_mut()
            .dispatch_pending(w)
            .map_err(|e| ModalRunError::Fatal(err(e)))?;
        if let Some(parent) = parent.as_deref_mut()
            && let Some(adapter) = app.modal_parent()
        {
            let ask_child = modal::pump_parent(parent, adapter).map_err(ModalRunError::Fatal)?;
            if parent.closed {
                w.close();
            } else if ask_child {
                w.request_close(app)?;
            }
            if w.closed {
                break;
            }
        }
        w.transfers();
        if let Some(k) = w.keyboard.tick() {
            w.push_key(k);
        }
        w.tokens.expire(Instant::now(), &mut w.events);
        w.captures.expire(Instant::now(), &mut w.events);
        let mut batch = std::mem::take(&mut w.events).into_iter();
        while let Some(mut event) = batch.next() {
            // Serials the app may later turn into an activation token (§4).
            match &event {
                Event::Button { serial, .. } => w.tokens.delivered(*serial),
                Event::Key(Key {
                    serial: Some(serial),
                    ..
                }) => w.tokens.delivered(*serial),
                _ => {}
            }
            if let Event::PopupOverlay { id, .. } = &event
                && !w.overlay.iter().any(|p| p.id == *id)
            {
                continue;
            }
            if let Event::Key(key) = &event {
                if key.serial.is_none() && w.block_popup_repeat {
                    continue;
                }
                if let Some(id) = w.active_menu_popup() {
                    event = Event::PopupOverlay {
                        id,
                        event: PopupEvent::Key(key.clone()),
                    };
                }
            }
            if let Event::Button {
                pressed, serial, ..
            } = &event
                && let Some(id) = w.active_menu_popup()
            {
                if !pressed {
                    continue;
                }
                w.serial = *serial;
                event = Event::PopupOverlay {
                    id,
                    event: PopupEvent::Done,
                };
            }
            if w.active_menu_popup().is_some()
                && menu_blocks_owner(&event, w.overlay.last().is_some_and(|p| p.track_owner))
            {
                continue;
            }
            if let Event::Error(e) = event {
                return Err(e.into());
            }
            if first && let Event::Presented { .. } = event {
                let rss = std::fs::read_to_string("/proc/self/status")
                    .unwrap_or_default()
                    .lines()
                    .find(|s| s.starts_with("VmRSS:"))
                    .unwrap_or("")
                    .to_string();
                eprintln!(
                    "FIRST_FRAME_MS={:.3} {rss}",
                    start.elapsed().as_secs_f64() * 1000.
                );
                first = false;
            }
            if first_callback && matches!(event, Event::FrameDone) {
                let rss = std::fs::read_to_string("/proc/self/status")
                    .unwrap_or_default()
                    .lines()
                    .find(|s| s.starts_with("VmRSS:"))
                    .unwrap_or("")
                    .to_string();
                eprintln!(
                    "FIRST_FRAME_CALLBACK_MS={:.3} {rss}",
                    start.elapsed().as_secs_f64() * 1000.
                );
                first_callback = false;
            }
            // An IME's own edit/caret echo must not look like an external
            // change: fcitx5 uses this cause to decide whether to reset preedit.
            w.input_from_ime = matches!(&event, Event::Ime(_));
            w.deliver(event, app)?;
            w.input_from_ime = false;
            w.resume_close(app)?;
            if w.closed {
                rest.extend(batch.by_ref());
                break;
            }
        }
        if w.closed {
            break;
        }
        w.finish_turn(app)?;
        w.resume_close(app)?;
        if w.closed {
            break;
        }
        flush_loop(&w.connection)?;
        if let Some(guard) = queue.borrow().prepare_read() {
            use rustix::event::{PollFd, PollFlags, Timespec, poll};
            let fd = guard.connection_fd();
            let mut fds = vec![PollFd::new(&fd, PollFlags::IN)];
            let wake = w.wake.as_ref().map(WakeSource::fd);
            if let Some(wake) = &wake {
                fds.push(PollFd::new(wake, PollFlags::IN));
            }
            let mut ms = if w.keyboard.repeat.is_some()
                || w.receive.is_some()
                || w.dropped.is_some()
                || w.drag.as_ref().is_some_and(|d| d.preview.is_some())
                || !w.sends.is_empty()
            {
                8
            } else {
                i64::from(app.poll_interval_ms().clamp(1, 1000))
            };
            let now = Instant::now();
            if let Some(retry) = w.root_paint.retry_at
                && retry > now
            {
                ms = ms.min((retry - now).as_millis() as i64 + 1);
            }
            // A pending token's deadline is an active timer only while it waits.
            if let Some(wait) = w.captures.wait(now) {
                ms = ms.min(wait.as_millis() as i64 + 1);
            }
            if let Some(wait) = w.tokens.wait(now) {
                ms = ms.min(wait.as_millis() as i64 + 1);
            }
            let timeout = Timespec {
                tv_sec: ms / 1000,
                tv_nsec: (ms % 1000) * 1_000_000,
            };
            let polled = poll(&mut fds, Some(&timeout));
            let woke = fds.get(1).is_some_and(|f| !f.revents().is_empty());
            let readable = fds[0].revents().intersects(PollFlags::IN);
            drop(fds);
            if woke && w.wake.as_ref().is_some_and(WakeSource::drain) {
                w.events.push(Event::Wake);
            }
            match polled {
                Ok(_) if readable => match guard.read() {
                    Ok(_) => {}
                    Err(wayland_client::backend::WaylandError::Io(e))
                        if e.kind() == std::io::ErrorKind::WouldBlock => {}
                    Err(e) => return Err(ModalRunError::Fatal(format!("Wayland read: {e}"))),
                },
                Ok(_) => {
                    drop(guard);
                }
                Err(e) if e == rustix::io::Errno::INTR => {
                    drop(guard);
                }
                Err(e) => return Err(ModalRunError::Fatal(err(e))),
            }
        }
    }
    w.end_requests(rest, app)?;
    w.destroy_surfaces();
    flush_loop(&w.connection)?;
    Ok(())
}

impl Surface {
    // Child windows share the parent's connection. Rust proxies alone do not send
    // destructors; close roles even when a callback or transport operation fails.
    fn destroy_surfaces(&mut self) {
        // The window first, whole: the compositor takes the picture it fades out from when its
        // toplevel goes. Its layers and glass destroyed before it, it faded out without its
        // sidebar (Hyalo, #764).
        self.controls.destroy_decoration();
        if let Some(t) = self.toplevel.take() {
            t.destroy();
        }
        if let Some(hint) = self.modal_hint.take() {
            hint.destroy();
        }
        self.close_popup_overlay();
        self.foreign.destroy();
        self.tokens.destroy();
        self.captures.destroy();
        self.capture_sources.destroy();
        if let Some(activation) = self.activation.take() {
            activation.destroy();
        }
        self.focus_grab.destroy();
        for layer in self.layers.drain(..) {
            layer.destroy();
        }
        if let Some(t) = self.text.take() {
            t.destroy();
        }
        if let Some(k) = self.keyboard_proxy.take() {
            k.release();
        }
        if let Some(p) = self.pointer.take() {
            p.release();
        }
        if let Some(d) = self.data.take() {
            d.release();
        }
        if let Some(m) = self.material.take() {
            m.destroy();
        }
        if let Some(v) = self.viewport.take() {
            v.destroy();
        }
        if let Some(f) = self.fractional.take() {
            f.destroy();
        }
        if let Some(p) = self.popup.take() {
            p.destroy();
        }
        if let Some(p) = self.positioner.take() {
            p.destroy();
        }
        if let Some(l) = self.layer_surface.take() {
            l.destroy();
        }
        if let Some(l) = self.lock_surface.take() {
            l.destroy();
        }
        if let Some(l) = self.layer_shell.take() {
            l.destroy();
        }
        if let Some(x) = self.xdg.take() {
            x.destroy();
        }
        if let Some(s) = self.surface.take() {
            s.destroy();
        }
        for buffer in self.buffers.drain(..) {
            buffer.proxy.destroy();
        }
    }
}
impl Drop for Surface {
    fn drop(&mut self) {
        self.destroy_surfaces();
        let _ = crate::flush::connection(&self.connection);
    }
}

impl Dispatch<wl_registry::WlRegistry, ()> for Surface {
    fn event(
        w: &mut Self,
        r: &wl_registry::WlRegistry,
        event: wl_registry::Event,
        _: &(),
        _: &Connection,
        q: &QueueHandle<Self>,
    ) {
        if let wl_registry::Event::Global {
            name,
            interface,
            version,
        } = event
        {
            // An output plugged in later still counts for the integer scale.
            if interface == "wl_output" && w.surface.is_some() {
                let output: wl_output::WlOutput = r.bind(name, version.min(4), q, ());
                w.outputs
                    .insert(output.id(), BoundOutput::new(name, output));
            }
            w.globals.push((name, interface, version));
        } else if let wl_registry::Event::GlobalRemove { name } = event {
            w.globals.retain(|(global, _, _)| *global != name);
            if let Some(id) = w
                .outputs
                .iter()
                .find_map(|(id, o)| (o.global == name).then(|| id.clone()))
                && let Some(output) = w.outputs.remove(&id)
            {
                w.stop_output_captures(&output.proxy);
                if w.entered.remove(&id) {
                    w.output_scale();
                }
                if output.proxy.version() >= 3 {
                    output.proxy.release();
                }
            }
        }
    }
}
impl Dispatch<xdg_wm_base::XdgWmBase, ()> for Surface {
    fn event(
        _: &mut Self,
        p: &xdg_wm_base::XdgWmBase,
        e: xdg_wm_base::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let xdg_wm_base::Event::Ping { serial } = e {
            p.pong(serial);
        }
    }
}
impl Dispatch<xdg_surface::XdgSurface, ()> for Surface {
    fn event(
        w: &mut Self,
        p: &xdg_surface::XdgSurface,
        e: xdg_surface::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let xdg_surface::Event::Configure { serial } = e {
            p.ack_configure(serial);
            if let Some((x, y)) = w.pending_size.take() {
                w.width = x;
                w.height = y;
            }
            w.popup_geometry.commit();
            w.configured = true;
            w.dirty = true;
            w.events.push(Event::Configure);
        }
    }
}
impl Dispatch<xdg_toplevel::XdgToplevel, ()> for Surface {
    fn event(
        w: &mut Self,
        _: &xdg_toplevel::XdgToplevel,
        e: xdg_toplevel::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match e {
            xdg_toplevel::Event::Configure {
                width,
                height,
                states,
            } => {
                w.maximized = states.as_chunks::<4>().0.iter().any(|value| {
                    u32::from_ne_bytes(*value) == xdg_toplevel::State::Maximized as u32
                });
                w.pending_size = Some((
                    if width > 0 { width as u32 } else { w.width },
                    if height > 0 { height as u32 } else { w.height },
                ));
            }
            xdg_toplevel::Event::ConfigureBounds { width, height } => {
                w.configure_bounds = (width.max(0) as u32, height.max(0) as u32);
            }
            xdg_toplevel::Event::Close => w.close_requests.enqueue(&mut w.events),
            _ => {}
        }
    }
}
impl Dispatch<wl_buffer::WlBuffer, ()> for Surface {
    fn event(
        w: &mut Self,
        p: &wl_buffer::WlBuffer,
        e: wl_buffer::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wl_buffer::Event::Release = e {
            for b in w
                .buffers
                .iter_mut()
                .chain(w.layers.iter_mut().flat_map(|l| l.buffers.iter_mut()))
                .chain(w.overlay.iter_mut().flat_map(|p| p.buffers.iter_mut()))
            {
                if b.proxy == *p {
                    b.busy = false;
                }
            }
        }
    }
}
impl Dispatch<wl_callback::WlCallback, ()> for Surface {
    fn event(
        w: &mut Self,
        _: &wl_callback::WlCallback,
        _: wl_callback::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        w.frame_pending = false;
        w.events.push(Event::FrameDone);
    }
}
impl Dispatch<wp_fractional_scale_v1::WpFractionalScaleV1, ()> for Surface {
    fn event(
        w: &mut Self,
        _: &wp_fractional_scale_v1::WpFractionalScaleV1,
        e: wp_fractional_scale_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        // A scale it already draws at (re-sent, or the first one told) is no reason to repaint.
        if let wp_fractional_scale_v1::Event::PreferredScale { scale } = e {
            w.preferred_scale(scale);
        }
    }
}
impl Dispatch<wp_presentation_feedback::WpPresentationFeedback, u64> for Surface {
    fn event(
        w: &mut Self,
        _: &wp_presentation_feedback::WpPresentationFeedback,
        e: wp_presentation_feedback::Event,
        commit: &u64,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wp_presentation_feedback::Event::Presented {
            tv_sec_hi,
            tv_sec_lo,
            tv_nsec,
            ..
        } = e
        {
            w.events.push(Event::Presented {
                commit: *commit,
                seconds: ((tv_sec_hi as u64) << 32) | tv_sec_lo as u64,
                nanoseconds: tv_nsec,
            });
        }
    }
}
impl Dispatch<wl_seat::WlSeat, ()> for Surface {
    fn event(
        w: &mut Self,
        p: &wl_seat::WlSeat,
        e: wl_seat::Event,
        _: &(),
        _: &Connection,
        q: &QueueHandle<Self>,
    ) {
        if let wl_seat::Event::Capabilities {
            capabilities: WEnum::Value(c),
        } = e
        {
            if c.contains(wl_seat::Capability::Keyboard) {
                if w.keyboard_proxy.is_none() {
                    w.keyboard_proxy = Some(p.get_keyboard(q, ()));
                }
            } else if let Some(k) = w.keyboard_proxy.take() {
                k.release();
                w.keyboard.remove_device();
                w.events.push(Event::Focus(false));
            }
            if c.contains(wl_seat::Capability::Pointer) {
                if w.pointer.is_none() {
                    w.pointer = Some(p.get_pointer(q, ()));
                }
            } else if let Some(p) = w.pointer.take() {
                w.cursor_enter = None;
                if let Some(d) = w.cursor_device.take() {
                    d.destroy();
                }
                p.release();
            }
        }
    }
}
impl Dispatch<wl_keyboard::WlKeyboard, ()> for Surface {
    fn event(
        w: &mut Self,
        _: &wl_keyboard::WlKeyboard,
        e: wl_keyboard::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match e {
            wl_keyboard::Event::Keymap {
                format: WEnum::Value(wl_keyboard::KeymapFormat::XkbV1),
                fd,
                size,
            } => {
                w.keyboard.set_keymap(File::from(fd), size);
            }
            wl_keyboard::Event::Enter {
                serial, surface, ..
            } => {
                w.keyboard.root_enter = w
                    .surface
                    .as_ref()
                    .filter(|s| **s == surface)
                    .map(|_| serial);
                w.keyboard.menu_focus = w
                    .overlay
                    .iter()
                    .find(|popup| popup.modal && popup.surface == surface)
                    .map(|popup| popup.id);
                w.serial = serial;
                if w.keyboard.root_enter.is_none() && w.keyboard.menu_focus.is_none() {
                    w.keyboard.reset();
                }
                w.events.push(Event::Focus(w.keyboard.root_enter.is_some()));
            }
            wl_keyboard::Event::Leave { .. } => {
                w.keyboard.root_enter = None;
                w.keyboard.menu_focus = None;
                w.keyboard.reset();
                w.events.push(Event::Focus(false));
            }
            wl_keyboard::Event::Modifiers {
                mods_depressed,
                mods_latched,
                mods_locked,
                group,
                serial,
            } => {
                w.serial = serial;
                if let Some(s) = &mut w.keyboard.state {
                    s.update_mask(mods_depressed, mods_latched, mods_locked, 0, 0, group);
                }
                // Modifiers change the repeated symbol without ending the hold.
                w.keyboard.refresh_repeat();
                w.events.push(Event::Modifiers);
            }
            wl_keyboard::Event::Key {
                serial, key, state, ..
            } => {
                // Several modal windows share this client/seat. Accept only the
                // root and its menus; an owned popup routes keys to its active level.
                if w.keyboard.root_enter.is_none() && w.keyboard.menu_focus.is_none() {
                    return;
                }
                if w.ignore_input_before
                    .is_some_and(|before| serial.wrapping_sub(before) as i32 <= 0)
                {
                    return;
                }
                w.serial = serial;
                if state == WEnum::Value(wl_keyboard::KeyState::Pressed) {
                    if let Some(mut k) = w.keyboard.press(key) {
                        k.serial = Some(serial);
                        w.block_popup_repeat = false;
                        w.push_key(k);
                    }
                } else if w
                    .keyboard
                    .repeat
                    .as_ref()
                    .is_some_and(|(c, _, _)| *c == key)
                {
                    w.keyboard.repeat = None;
                }
            }
            wl_keyboard::Event::RepeatInfo { rate, delay } => {
                w.keyboard.rate = rate;
                w.keyboard.delay = delay;
                if rate <= 0 {
                    w.keyboard.repeat = None;
                }
            }
            _ => {}
        }
    }
}
impl Surface {
    fn push_key(&mut self, key: Key) {
        if let Some(id) = self.active_menu_popup() {
            self.events.push(Event::PopupOverlay {
                id,
                event: PopupEvent::Key(key),
            });
        } else {
            self.events.push(Event::Key(key));
        }
    }
    fn pointer_motion(&mut self, x: f64, y: f64) {
        self.pointer_position = (x, y);
        if !self.pointer_inside {
            return;
        }
        if let Some(id) = self.pointer_popup {
            self.events.push(Event::PopupOverlay {
                id,
                event: PopupEvent::Input(LayerEvent::Motion(x, y)),
            });
        } else if let Some(id) = self.pointer_layer {
            self.events.push(Event::Layer {
                id,
                event: LayerEvent::Motion(x, y),
            });
        } else {
            self.events.push(Event::Motion(x, y));
        }
    }
}
impl Dispatch<wl_pointer::WlPointer, ()> for Surface {
    fn event(
        w: &mut Self,
        _: &wl_pointer::WlPointer,
        e: wl_pointer::Event,
        _: &(),
        _: &Connection,
        q: &QueueHandle<Self>,
    ) {
        match e {
            wl_pointer::Event::Enter {
                serial,
                surface,
                surface_x,
                surface_y,
            } => {
                w.serial = serial;
                w.cursor_enter = Some((serial, CursorShape::Default));
                if let (Some(m), Some(p)) = (&w.cursor_shape, &w.pointer) {
                    w.cursor_device
                        .get_or_insert_with(|| m.get_pointer(p, q, ()))
                        .set_shape(serial, wp_cursor_shape_device_v1::Shape::Default);
                }
                w.pointer_popup = w
                    .overlay
                    .iter()
                    .find(|p| p.surface == surface)
                    .map(|p| p.id);
                w.pointer_layer = w.layers.iter().find(|l| l.surface == surface).map(|l| l.id);
                w.pointer_inside = w.pointer_popup.is_some()
                    || w.pointer_layer.is_some()
                    || w.surface.as_ref() == Some(&surface);
                w.pointer_motion(surface_x, surface_y);
            }
            wl_pointer::Event::Leave { .. } => {
                w.cursor_enter = None;
                w.detents = [None; 2];
                if let Some(id) = w.pointer_popup.take() {
                    w.events.push(Event::PopupOverlay {
                        id,
                        event: PopupEvent::Input(LayerEvent::Leave),
                    });
                }
                if let Some(id) = w.pointer_layer.take() {
                    w.events.push(Event::Layer {
                        id,
                        event: LayerEvent::Leave,
                    });
                }
                w.pointer_inside = false;
                w.events.push(Event::PointerLeave);
            }
            wl_pointer::Event::Motion {
                surface_x,
                surface_y,
                ..
            } => w.pointer_motion(surface_x, surface_y),
            wl_pointer::Event::Button {
                serial,
                time,
                button,
                state,
            } => {
                if !w.pointer_inside
                    || w.ignore_input_before
                        .is_some_and(|before| serial.wrapping_sub(before) as i32 <= 0)
                {
                    return;
                }
                w.serial = serial;
                let pressed = state == WEnum::Value(wl_pointer::ButtonState::Pressed);
                if !pressed && w.block_popup_release {
                    w.block_popup_release = false;
                    return;
                }
                if pressed {
                    w.block_popup_release = false;
                }
                if w.pointer_popup.is_none()
                    && let Some(id) = w.active_menu_popup()
                {
                    if pressed {
                        w.events.push(Event::PopupOverlay {
                            id,
                            event: PopupEvent::Done,
                        });
                    }
                    return;
                }
                if let Some(id) = w.pointer_popup {
                    let (x, y) = w.pointer_position;
                    w.events.push(Event::PopupOverlay {
                        id,
                        event: PopupEvent::Input(LayerEvent::Button {
                            button,
                            pressed,
                            serial,
                            time,
                            x,
                            y,
                        }),
                    });
                } else if let Some(id) = w.pointer_layer {
                    let (x, y) = w.pointer_position;
                    w.events.push(Event::Layer {
                        id,
                        event: LayerEvent::Button {
                            button,
                            pressed,
                            serial,
                            time,
                            x,
                            y,
                        },
                    });
                } else {
                    w.events.push(Event::Button {
                        button,
                        pressed,
                        serial,
                        time,
                        modifiers: w.keyboard.pointer_modifiers(),
                    });
                }
            }
            wl_pointer::Event::AxisValue120 {
                axis: WEnum::Value(axis),
                value120,
            } => {
                let i = usize::from(axis == wl_pointer::Axis::VerticalScroll);
                w.detents[i] = Some(w.detents[i].unwrap_or(0.) + value120 as f64 / 120.);
            }
            wl_pointer::Event::AxisDiscrete {
                axis: WEnum::Value(axis),
                discrete,
            } => {
                let i = usize::from(axis == wl_pointer::Axis::VerticalScroll);
                w.detents[i] = Some(w.detents[i].unwrap_or(0.) + discrete as f64);
            }
            wl_pointer::Event::Axis {
                axis: WEnum::Value(wl_pointer::Axis::HorizontalScroll),
                value,
                ..
            } => {
                let value = ScrollAmount {
                    pixels: value,
                    detents: w.detents[0].take(),
                };
                if let Some(id) = w.pointer_popup {
                    w.events.push(Event::PopupOverlay {
                        id,
                        event: PopupEvent::Input(LayerEvent::HorizontalScroll(value)),
                    });
                } else if let Some(id) = w.pointer_layer {
                    w.events.push(Event::Layer {
                        id,
                        event: LayerEvent::HorizontalScroll(value),
                    });
                } else if w.pointer_inside {
                    w.events.push(Event::HorizontalScroll(value));
                }
            }
            wl_pointer::Event::Axis {
                axis: WEnum::Value(wl_pointer::Axis::VerticalScroll),
                value,
                ..
            } => {
                let value = ScrollAmount {
                    pixels: value,
                    detents: w.detents[1].take(),
                };
                if let Some(id) = w.pointer_popup {
                    w.events.push(Event::PopupOverlay {
                        id,
                        event: PopupEvent::Input(LayerEvent::Scroll(value)),
                    });
                } else if let Some(id) = w.pointer_layer {
                    w.events.push(Event::Layer {
                        id,
                        event: LayerEvent::Scroll(value),
                    });
                } else if w.pointer_inside {
                    w.events.push(Event::Scroll(value));
                }
            }
            _ => {}
        }
    }
}
impl Dispatch<zwp_text_input_v3::ZwpTextInputV3, ()> for Surface {
    fn event(
        w: &mut Self,
        _: &zwp_text_input_v3::ZwpTextInputV3,
        e: zwp_text_input_v3::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        use zwp_text_input_v3::Event as E;
        match e {
            E::Enter { surface } if w.surface.as_ref() == Some(&surface) => {
                w.ime_entered = true;
                w.sync_ime();
            }
            E::Leave { .. } => {
                w.ime_entered = false;
                w.sync_ime();
                w.sent_input = None;
                w.ime_pending = ImeBatch::default();
                w.events.push(Event::Ime(ImeBatch::default()));
            }
            E::PreeditString {
                text,
                cursor_begin,
                cursor_end,
            } => w.ime_pending.preedit = Some((text.unwrap_or_default(), cursor_begin, cursor_end)),
            E::CommitString { text } => w.ime_pending.commit = text,
            E::DeleteSurroundingText {
                before_length,
                after_length,
            } => w.ime_pending.delete = Some((before_length, after_length)),
            E::Done { serial } => {
                let mut b = std::mem::take(&mut w.ime_pending);
                b.serial = serial;
                // Even a stale done applies edits. Only state requests wait for
                // the matching serial (text-input-v3's done contract).
                w.ime_sync = serial == w.ime_serial;
                w.events.push(Event::Ime(b));
            }
            _ => {}
        }
    }
}
impl Dispatch<wl_data_device::WlDataDevice, ()> for Surface {
    fn event(
        w: &mut Self,
        _: &wl_data_device::WlDataDevice,
        e: wl_data_device::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match e {
            wl_data_device::Event::DataOffer { id } => w.offers.push(Offer {
                proxy: id,
                utf8: false,
                plain: false,
                mimes: Vec::new(),
                actions: wl_data_device_manager::DndAction::empty(),
            }),
            wl_data_device::Event::Selection { id } => {
                w.selection = id;
                // A drag's offer, or a drop being read, is not the selection's to drop.
                let busy = [
                    w.drag.as_ref().map(|d| &d.offer),
                    w.dropped.as_ref().map(|d| &d.offer),
                ];
                w.offers.retain(|o| {
                    let keep =
                        Some(&o.proxy) == w.selection.as_ref() || busy.contains(&Some(&o.proxy));
                    if !keep {
                        o.proxy.destroy();
                    }
                    keep
                });
            }
            // Drag and drop: over the root surface and its layers (a popup takes none).
            wl_data_device::Event::Enter {
                serial,
                surface,
                x,
                y,
                id,
            } => {
                w.end_drag();
                let Some(offer) = id else { return };
                let at = if w.surface.as_ref() == Some(&surface) {
                    (0., 0.)
                } else if let Some(layer) = w.layers.iter().find(|l| l.surface == surface) {
                    layer.at
                } else {
                    return;
                };
                let mimes = w
                    .offers
                    .iter()
                    .find(|o| o.proxy == offer)
                    .map(|o| o.mimes.clone())
                    .unwrap_or_default();
                // Refused until the app accepts it.
                offer.accept(serial, None);
                w.drag = Some(Drag {
                    offer,
                    serial,
                    at,
                    accepted: None,
                    action: DropAction::Copy,
                    preview_requested: false,
                    preview: None,
                    cached: None,
                });
                w.events.push(Event::DragEnter {
                    x: x + at.0,
                    y: y + at.1,
                    mimes,
                });
            }
            wl_data_device::Event::Motion { x, y, .. } => {
                if let Some(d) = &w.drag {
                    let (x, y) = (x + d.at.0, y + d.at.1);
                    w.events.push(Event::DragMotion(x, y));
                }
            }
            wl_data_device::Event::Leave => w.end_drag(),
            wl_data_device::Event::Drop => {
                let Some(d) = w.drag.take() else { return };
                let Some(mime) = d.accepted.clone() else {
                    w.drag = Some(d);
                    w.end_drag();
                    return;
                };
                if d.preview_requested {
                    // A preview which did not complete successfully cannot be read a
                    // second time at Drop. Late bytes never turn refusal into acceptance.
                    let Some((cached_mime, data)) = d.cached else {
                        w.drag = Some(d);
                        w.end_drag();
                        return;
                    };
                    if cached_mime != mime {
                        d.offer.destroy();
                        w.offers.retain(|o| o.proxy != d.offer);
                        w.events.push(Event::DragLeave);
                        return;
                    }
                    d.offer.finish();
                    w.offers.retain(|o| o.proxy != d.offer);
                    d.offer.destroy();
                    w.tokens.delivered(d.serial);
                    w.events.push(Event::Drop {
                        mime,
                        data,
                        action: d.action,
                        serial: d.serial,
                    });
                    return;
                }
                let pipe = rustix::pipe::pipe().and_then(|(read, write)| {
                    rustix::fs::fcntl_setfl(&read, rustix::fs::OFlags::NONBLOCK)?;
                    Ok((read, write))
                });
                let Ok((read, write)) = pipe else {
                    w.drag = Some(d);
                    w.end_drag();
                    return;
                };
                d.offer.receive(mime.clone(), write.as_fd());
                drop(write);
                w.dropped = Some(Dropped {
                    offer: d.offer,
                    serial: d.serial,
                    mime,
                    action: d.action,
                    transfer: Transfer {
                        file: read.into(),
                        bytes: Vec::new(),
                    },
                });
            }
            _ => {}
        }
    }
    wayland_client::event_created_child!(Surface,wl_data_device::WlDataDevice,[0=>(wl_data_offer::WlDataOffer,())]);
}
impl Dispatch<wl_data_offer::WlDataOffer, ()> for Surface {
    fn event(
        w: &mut Self,
        p: &wl_data_offer::WlDataOffer,
        e: wl_data_offer::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let Some(o) = w.offers.iter_mut().find(|o| o.proxy == *p) else {
            return;
        };
        if let wl_data_offer::Event::SourceActions {
            source_actions: wayland_client::WEnum::Value(actions),
        } = e
        {
            o.actions = actions;
        } else if let wl_data_offer::Event::Offer { mime_type } = e {
            if o.mimes.len() < 64 {
                o.mimes.push(mime_type.clone());
            }
            if mime_type == MIME {
                o.utf8 = true;
            }
            if mime_type == "text/plain" {
                o.plain = true;
            }
        }
    }
}
impl Dispatch<wl_data_source::WlDataSource, ()> for Surface {
    fn event(
        w: &mut Self,
        p: &wl_data_source::WlDataSource,
        e: wl_data_source::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if w.drag_out.as_ref().is_some_and(|d| d.source == *p) {
            match e {
                wl_data_source::Event::Send { mime_type, fd } => {
                    let data = w
                        .drag_out
                        .as_ref()
                        .and_then(|d| d.offers.iter().find(|(m, _)| *m == mime_type))
                        .map(|(_, data)| data.clone());
                    if let Some(bytes) = data
                        && rustix::fs::fcntl_setfl(&fd, rustix::fs::OFlags::NONBLOCK).is_ok()
                    {
                        w.sends.push(Send {
                            file: fd.into(),
                            bytes,
                            written: 0,
                        });
                    }
                }
                wl_data_source::Event::DndDropPerformed => {
                    if let Some(d) = &mut w.drag_out {
                        d.dropped = true;
                    }
                }
                wl_data_source::Event::DndFinished => w.end_drag_out(true),
                // Cancelled after the drop was performed: the target refused it in the end.
                wl_data_source::Event::Cancelled => w.end_drag_out(false),
                _ => {}
            }
            return;
        }
        match e {
            wl_data_source::Event::Send { mime_type, fd } => {
                if let Some((_, offers)) = w.sources.iter().find(|(proxy, _)| proxy == p)
                    && let Some((_, data)) = offers.iter().find(|(m, _)| *m == mime_type)
                    && rustix::fs::fcntl_setfl(&fd, rustix::fs::OFlags::NONBLOCK).is_ok()
                {
                    w.sends.push(Send {
                        file: fd.into(),
                        bytes: data.clone(),
                        written: 0,
                    });
                }
            }
            wl_data_source::Event::Cancelled => {
                w.sources.retain(|(proxy, _)| proxy != p);
                p.destroy();
            }
            _ => {}
        }
    }
}
delegate_noop!(Surface: ignore wl_compositor::WlCompositor);
impl Dispatch<wl_surface::WlSurface, ()> for Surface {
    fn event(
        w: &mut Self,
        s: &wl_surface::WlSurface,
        e: wl_surface::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        // Only the root's scale counts; the fractional protocol, when bound, decides it.
        if w.fractional.is_some() || w.surface.as_ref() != Some(s) {
            return;
        }
        match e {
            wl_surface::Event::PreferredBufferScale { factor } => {
                let scale = if w.popup.is_some() {
                    u32::try_from(factor)
                        .ok()
                        .and_then(|f| f.checked_mul(120))
                        .unwrap_or(0)
                } else {
                    (factor.max(1) as u32).saturating_mul(120)
                };
                w.preferred_scale(scale);
            }
            wl_surface::Event::Enter { output } => {
                w.entered.insert(output.id());
                w.output_scale();
            }
            wl_surface::Event::Leave { output } => {
                w.entered.remove(&output.id());
                w.output_scale();
            }
            _ => {}
        }
    }
}
impl Dispatch<wl_output::WlOutput, ()> for Surface {
    fn event(
        w: &mut Self,
        output: &wl_output::WlOutput,
        e: wl_output::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let Some(binding) = w.outputs.get_mut(&output.id()) else {
            return;
        };
        match e {
            wl_output::Event::Name { name } => binding.name = Some(name),
            wl_output::Event::Scale { factor } => {
                binding.scale = factor.max(1);
                w.output_scale();
            }
            _ => {}
        }
    }
}
delegate_noop!(Surface: ignore wl_shm::WlShm);
delegate_noop!(Surface: ignore wayland_client::protocol::wl_shm_pool::WlShmPool);
delegate_noop!(Surface: ignore wp_viewporter::WpViewporter);
delegate_noop!(Surface: ignore wp_viewport::WpViewport);
delegate_noop!(Surface: ignore wp_fractional_scale_manager_v1::WpFractionalScaleManagerV1);
delegate_noop!(Surface: ignore wp_presentation::WpPresentation);
delegate_noop!(Surface: ignore wp_cursor_shape_manager_v1::WpCursorShapeManagerV1);
delegate_noop!(Surface: ignore wp_cursor_shape_device_v1::WpCursorShapeDeviceV1);
delegate_noop!(Surface: ignore zwp_text_input_manager_v3::ZwpTextInputManagerV3);
delegate_noop!(Surface: ignore nidara_material_manager_v1::NidaraMaterialManagerV1);
delegate_noop!(Surface: ignore nidara_drag_feedback_v1::NidaraDragFeedbackV1);
delegate_noop!(Surface: ignore nidara_material_v1::NidaraMaterialV1);
delegate_noop!(Surface: ignore wl_data_device_manager::WlDataDeviceManager);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_open_menu_lets_the_pointer_leave_its_owner() {
        for track_owner in [false, true] {
            assert!(!menu_blocks_owner(&Event::PointerLeave, track_owner));
            assert!(menu_blocks_owner(
                &Event::Scroll(ScrollAmount::pixels(1.)),
                track_owner
            ));
            assert!(!menu_blocks_owner(&Event::Configure, track_owner));
        }
        assert!(menu_blocks_owner(&Event::Motion(3., 4.), false));
        assert!(!menu_blocks_owner(&Event::Motion(3., 4.), true));
    }

    #[test]
    fn root_paint_recovery_requires_a_committed_frame_and_waits_before_retrying() {
        let now = Instant::now();
        let bad_frame = "unusable frame";
        let mut strict = RootPaintRecovery::default();
        strict.committed();
        assert_eq!(strict.failed(now, bad_frame.into()), Err(bad_frame.into()));

        let mut recovery = RootPaintRecovery {
            enabled: true,
            ..Default::default()
        };
        assert_eq!(
            recovery.failed(now, bad_frame.into()),
            Err(bad_frame.into())
        );
        assert!(recovery.ready(now));

        recovery.committed();
        recovery.failed(now, bad_frame.into()).unwrap();
        assert!(!recovery.ready(now));
        let retry = now + ROOT_PAINT_RETRY_DELAY;
        assert!(recovery.ready(retry));

        recovery.failed(retry, bad_frame.into()).unwrap();
        assert!(!recovery.ready(retry));
        recovery.committed();
        assert!(recovery.ready(retry));
        assert!(recovery.last_error.is_none());
    }

    const ALL: [&str; 12] = [
        "wl_compositor",
        "wl_shm",
        "xdg_wm_base",
        "wl_seat",
        "wp_viewporter",
        "wp_fractional_scale_manager_v1",
        "nidara_material_manager_v1",
        "wl_subcompositor",
        "nidara_layers_manager_v1",
        "nidara_drag_feedback_v1",
        "zwp_text_input_manager_v3",
        "wp_presentation",
    ];
    fn without(missing: &str) -> Result<Capabilities> {
        capabilities(ALL.iter().copied().filter(|n| *n != missing))
    }
    #[test]
    fn drag_feedback_is_optional_and_never_a_link_wire_action() {
        assert!(capabilities(ALL).unwrap().drag_feedback);
        assert!(!without("nidara_drag_feedback_v1").unwrap().drag_feedback);
        for feedback in [DragFeedback::Pin, DragFeedback::Open] {
            assert_eq!(
                feedback.action(true),
                wl_data_device_manager::DndAction::Copy
            );
            assert!(feedback.action(false).is_empty());
        }
        assert!(DragFeedback::None.action(true).is_empty());
    }
    #[test]
    fn what_a_source_does_not_let_go_is_copied_and_what_it_only_moves_is_not() {
        let (copy, moved) = (DropAction::Copy, DropAction::Move);
        let both = copy.wire() | moved.wire();
        assert_eq!(moved.of(both), Some(moved));
        assert_eq!(copy.of(both), Some(copy));
        assert_eq!(moved.of(copy.wire()), Some(copy));
        assert_eq!(copy.of(moved.wire()), None);
        let none = wl_data_device_manager::DndAction::empty();
        assert_eq!(moved.of(none), None);
    }
    #[test]
    fn every_protocol_on_hyalo() {
        let c = capabilities(ALL).unwrap();
        assert!(c.fractional && c.material && c.layers && c.text_input && c.presentation);
    }
    #[test]
    fn a_required_protocol_missing_refuses_and_names_it() {
        for name in REQUIRED {
            assert_eq!(
                without(name),
                Err(format!("required Wayland protocol missing: {name}"))
            );
        }
    }
    #[test]
    fn activation_is_optional_and_uses_the_exact_global() {
        assert!(!capabilities(ALL).unwrap().activation);
        assert!(
            capabilities(ALL.into_iter().chain(["xdg_activation_v1"]))
                .unwrap()
                .activation
        );
        assert!(
            !capabilities(ALL.into_iter().chain(["xdg_activation_token_v1"]))
                .unwrap()
                .activation
        );
    }
    #[test]
    fn foreign_parent_capability_requires_the_exact_optional_global() {
        assert!(!capabilities(ALL).unwrap().foreign_parent);
        assert!(
            capabilities(ALL.into_iter().chain(["zxdg_exporter_v2"]))
                .unwrap()
                .foreign_parent
        );
        assert!(
            !capabilities(ALL.into_iter().chain(["zxdg_exporter_v1"]))
                .unwrap()
                .foreign_parent
        );
    }
    #[test]
    fn each_optional_protocol_missing_takes_its_fallback() {
        let c = without("wp_viewporter").unwrap();
        assert!(!c.fractional && !c.layers && c.material);
        let c = without("wp_fractional_scale_manager_v1").unwrap();
        assert!(!c.fractional && c.layers);
        let c = without("nidara_material_manager_v1").unwrap();
        assert!(!c.material && !c.layers && c.fractional);
        let c = without("nidara_layers_manager_v1").unwrap();
        assert!(!c.layers && c.material);
        let c = without("wl_subcompositor").unwrap();
        assert!(!c.layers);
        let c = without("zwp_text_input_manager_v3").unwrap();
        assert!(!c.text_input && c.material);
        let c = without("zxdg_exporter_v2").unwrap();
        assert!(!c.foreign_parent && c.material);
        let c = without("wp_presentation").unwrap();
        assert!(!c.presentation && c.material);
    }
}

#[cfg(test)]
mod kept_frame_tests {
    use super::*;

    struct Plain(Vec<u8>, Vec<[u16; 4]>, (u16, u16));
    impl Pooled for Plain {
        fn parts(&mut self) -> (&mut [u8], &mut Vec<[u16; 4]>, (u16, u16)) {
            (&mut self.0, &mut self.1, self.2)
        }
    }

    /// The root surface and every layer write their pool this way: whichever buffer is free
    /// (the same one several times while the other is held), each copying only what it
    /// missed and what changed, must still hold the whole frame (E1).
    #[test]
    fn a_pool_copies_only_what_is_stale_and_each_buffer_still_holds_the_whole_frame() {
        let (w, h) = (23u16, 17u16);
        let len = usize::from(w) * usize::from(h) * 4;
        let mut seed = 7u64;
        let mut next = |n: u16| {
            seed = seed
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            ((seed >> 33) % u64::from(n)) as u16
        };
        let mut frame = vec![0u8; len];
        // Two buffers, as each pool has, and a third of another size the pool still holds
        // until its release; a new one is stale everywhere.
        let full = || vec![[0, 0, w, h]];
        let mut pool = [
            Plain(vec![9u8; len], full(), (w, h)),
            Plain(vec![9u8; len], full(), (w, h)),
            Plain(vec![9u8; 4], vec![], (1, 1)),
        ];
        for turn in 0..400 {
            // The next frame differs from the last one only inside `changed`.
            let changed: Vec<_> = (0..next(5))
                .map(|_| {
                    let (x, y) = (next(w), next(h));
                    [x, y, 1 + next(w - x), 1 + next(h - y)]
                })
                .collect();
            for &[x, y, cw, ch] in &changed {
                for row in y..y + ch {
                    for col in x..x + cw {
                        let i = (usize::from(row) * usize::from(w) + usize::from(col)) * 4;
                        frame[i..i + 4].copy_from_slice(&[turn as u8, row as u8, col as u8, 255]);
                    }
                }
            }
            let slot = usize::from(next(2));
            write_pool(&mut pool, slot, (w, h), &frame, &changed);
            assert!(pool[slot].0 == frame, "turn {turn}");
            assert!(pool[slot].1.is_empty());
            assert!(pool[2].1.is_empty(), "another size is never written");
        }
    }

    #[test]
    fn a_kept_painted_frame_hands_its_pixels_back_without_a_copy() {
        let pixels = std::sync::Arc::new(vec![1, 2, 3, 4]);
        let painted = Painted::kept(std::sync::Arc::clone(&pixels), vec![[0, 0, 1, 1]]);
        assert!(std::ptr::eq(painted.bytes(), pixels.as_slice()));
        drop(pixels);
        assert_eq!(painted.into_vec(), vec![1, 2, 3, 4]);
        assert_eq!(union([2, 3, 4, 5], [0, 10, 1, 1]), [0, 3, 6, 8]);
    }
}
