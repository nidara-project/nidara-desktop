// SPDX-License-Identifier: GPL-3.0-or-later
//! The native Settings (#915, `toolkit/PHASE1.md`): `nidara-settings-view`, a window of
//! the kit's `AppWindow` (`view_settings` and one module per page with code of its own).
//! Configuration rows use Config1; the hardware Display page uses Display1/DisplayBrightness1
//! directly. Appearance always comes from the Settings portal alone (D4 [A8]).
//!
//! | module | what |
//! |---|---|
//! | `entry` | the bus names it owns and the requests it answers (`org.nidara.Settings`) |
//! | `routing` | the bus names (D1 [A1]) and a request's activation token |
//! | `session` | the store and every ordering rule of [A3], pure (no bus) |
//! | `client` | `Config1` over one bus connection, feeding the session |
//! | `portal` | `nk_platform::portal`: the appearance values that pick the token set |
//! | `exports` | the pages, on top of `nk_platform::exports` (strings, token sets) |
//! | `manifest` | the pages, groups, items and predicates, typed |
//! | `view_settings` | the window's model and its view on nk-view |
//! | `value` | a setting's value as `Config1` carries it |

pub mod about;
pub mod ai;
pub mod appearance;
pub mod applications;
pub mod audio;
pub mod bar;
pub mod bluetooth;
pub mod client;
pub mod entry;
pub mod exports;
pub mod font_catalog;
pub mod font_chooser;
pub mod image_load;
pub mod manifest;
pub mod network;
pub mod permissions;
pub mod region;
pub mod routing;
pub mod session;
pub mod styles;
pub mod system_info;
pub mod users;
pub mod value;
pub mod wallpaper_page;

pub use nk_platform::{font_description, material, portal};
pub use value::Value;

pub mod file_chooser;

pub mod search;

pub mod display;

mod row_values;
pub mod view_settings;
