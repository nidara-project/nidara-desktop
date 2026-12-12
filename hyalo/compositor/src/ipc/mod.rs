//! IPC: a Unix socket speaking one JSON object per line, both ways.
//!
//! The socket is `$XDG_RUNTIME_DIR/nidara-hyalo.<WAYLAND_DISPLAY>.sock`, and every child of
//! Hyalo finds it in `$HYALO_SOCKET`. A client sends a `Request`, gets one `Reply` back; the
//! `event_stream` request turns the connection into a stream of `Event`s instead, one per
//! line, for as long as the client keeps it open.
//!
//! This is what the shell talks to instead of `hyprctl`, and `nidara-hyalo msg` is the same
//! thing for scripts. Runtime changes go through here, never by rewriting a file.

pub mod client;
pub mod observe;
pub mod server;

// What goes over the socket lives in nidara-hyalo-ipc (#1071), so that every client reads the
// same types Hyalo writes; these are its paths here.
pub use nidara_hyalo_ipc::{
    AnswersInfo, Event, GlassInfo, IdleInfo, LayerInfo, Reply, Request, Response, ScrimInfo,
    ShapeAnswerInfo, StampedRef, WashInfo, WindowBackgroundInfo, WindowGlassInfo,
    WindowInfo, WindowLayerInfo, WorkspaceInfo, socket_path,
};

use crate::config::OutputConfig;

/// A `SetOutput` request merged onto an output's current configuration.
pub fn merged_output_config(base: &OutputConfig, req: &Request) -> OutputConfig {
    let mut c = base.clone();
    if let Request::SetOutput { enabled, mode, scale, transform, position, vrr, .. } = req {
        if let Some(v) = enabled {
            c.enabled = Some(*v);
        }
        if let Some(v) = mode {
            c.mode = v.clone();
        }
        if let Some(v) = scale {
            c.scale = Some(*v);
        }
        if let Some(v) = transform {
            c.transform = Some(v.clone());
        }
        if let Some(v) = position {
            c.position = Some(*v);
        }
        if let Some(v) = vrr {
            c.vrr = Some(*v);
        }
    }
    c
}
