// SPDX-License-Identifier: LGPL-3.0-or-later
//! The library's own components: what each draws and answers, in the toolkit's terms.
use crate::style::LibraryTokens;
use nk_render::{Canvas, Color};
use nk_view::components::*;
use nk_view::making::{Make, answer, rect};
use nk_view::{Corner, Key, Kind, Node, Rect, Tokens, Value};
use serde::{Deserialize, Serialize};
use std::{any::Any, collections::HashMap};

mod avatar;
mod badge;
mod capacity_bar;
mod count_badge;
mod cropper;
mod desktop_chooser;
mod empty_state;
mod feedback;
pub(crate) mod film_strip;
mod icon_chooser;
pub(crate) mod map;
mod path_trail;
mod swatch;
mod swatches;
mod tab_overview;
mod toast;
mod window_chooser;

pub use avatar::Avatar;
pub use badge::Badge;
#[cfg(test)]
pub(crate) use capacity_bar::spans as capacity_spans;
pub use capacity_bar::{CapacityBar, CapacityDot, CapacityInk, CapacityPart};
pub use count_badge::CountBadge;
pub use cropper::{Crop, CropArea, Cropper};
pub use desktop_chooser::{DesktopChooser, DesktopEntry};
pub use empty_state::{EmptyArt, EmptyState};
pub use feedback::{FeedbackKind, InlineFeedback};
pub use film_strip::{Film, FilmStrip};
pub use icon_chooser::{IconChooser, IconEntry};
pub use map::{
    MapArea, MapBack, MapFrame, MapLabels, MapMarker, MapPlace, MapShape, MapShapes, MapView,
};
pub use path_trail::{Crumb, PathTrail, Written};
pub use swatches::SwatchRow;
pub use tab_overview::{TabButton, TabCardSpec, TabGrid};
pub use toast::{ToastOverlay, ToastSpec, ToastTimeout};
pub use window_chooser::{WindowChooser, WindowEntry};
