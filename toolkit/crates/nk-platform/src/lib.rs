// SPDX-License-Identifier: LGPL-3.0-or-later
//! How any Nidara program learns its appearance (#1072): the one door to it for an app, the
//! shell and Settings alike (`CONTRACT.md` → "The platform"). Nothing here is an app's own.
//!
//! | module | what |
//! |---|---|
//! | `portal` | the four appearance values that pick the token set, plus reduced motion and the font |
//! | `colors` | the colour tokens derived from the palette, for any accent |
//! | `exports` | `settings-data`'s strings and token sets |
//! | `strings` | an app's own words, in every language it ships |
//! | `styles` | the exported tokens' readers: a colour, a number, a font |
//! | `material` | the exported glass of a panel |
//! | `file_chooser` | asking the person for a file, through the desktop's portal |
//! | `font_description` | a Pango font description, as the portal gives it |
//! | `audio` | the shared Audio1 graph and commands |
//! | `applications` | the shared Applications1 snapshot, its hydration rules, Search and GetIcon |
//! | `document` | a session service's whole state as one ordered document (Network1, Bluetooth1) |
//! | `network` | the shared Network1 snapshots and how a network is presented |
//! | `bluetooth` | the shared Bluetooth1 snapshots and how a device is named and drawn |
//! | `clock` | the bar's clock as text, for the bar and Settings' preview |

pub mod applications;
pub mod audio;
pub mod bluetooth;
pub mod clock;
pub mod colors;
pub mod document;
pub mod exports;
pub mod file_chooser;
pub mod font_description;
pub mod material;
pub mod network;
pub mod open_uri;
pub mod portal;
pub mod strings;
pub mod styles;

/// Target of compositor activation grants for session authentication and consent.
pub const SESSION_PROMPT_APP_ID: &str = "nidara-session-prompt";
pub const POLKIT_PROMPT_APP_ID: &str = "nidara-polkit-prompt";
