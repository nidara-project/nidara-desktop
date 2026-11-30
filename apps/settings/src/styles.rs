// SPDX-License-Identifier: GPL-3.0-or-later
//! The platform's token readers (`nk_platform::styles`, #1072), which every Nidara program reads,
//! and `nk-widgets`' styles for the pages still on its `Tree` (`nk_widgets::styles`).
//! The old window's own looks (its header, its wallpaper picker) went with it (#1103 8z).

pub use nk_platform::styles::{colour, font_style, number, parse};
pub use nk_widgets::styles::{Styles, window_glyph_style};
