// SPDX-License-Identifier: LGPL-3.0-or-later
//! What a window can hand its content to (`Window::with_layout`): something that places the
//! page and the title band, and may slide a pane beside or over it. The window drives it and
//! knows none; the library's sidebar layout is one.
use crate::frame::WindowChromeStyle;
use crate::tokens::Motion;
use crate::{Activated, Key, Node, WindowContent};
use nk_wayland::ControlsLayout;
use std::{any::Any, time::Instant};

/// When, and how things move: the window's motion, or none when it is reduced.
#[derive(Clone, Copy)]
pub struct LayoutTime<'a> {
    pub now: Instant,
    pub motion: &'a Motion,
    pub reduced: bool,
}

pub trait WindowLayout: Any {
    /// The page in the window, with what the layout puts beside it and the menu bar over it.
    fn content(
        &self,
        frame: &WindowChromeStyle,
        size: (f64, f64),
        time: LayoutTime<'_>,
        page: WindowContent,
        bar: Option<Node>,
    ) -> Node;
    /// The title band across the window's top, `title` its title.
    fn title_band(
        &self,
        frame: &WindowChromeStyle,
        size: (f64, f64),
        controls: Option<ControlsLayout>,
        time: LayoutTime<'_>,
        page: &WindowContent,
        title: Node,
    ) -> Node;
    /// What it takes from the page at its start, now.
    fn page_room(&self, frame: &WindowChromeStyle, time: LayoutTime<'_>) -> f64;
    /// The pane it lifts over the page: on a layer of its own when the window has layers.
    fn pane(&self) -> Key;
    fn animating(&self, time: LayoutTime<'_>) -> bool;
    /// The window's width changed.
    fn adapt(&mut self, width: f64, frame: &WindowChromeStyle);
    fn open(&self) -> bool;
    /// Open over the page, so Escape closes it.
    fn over_content(&self) -> bool;
    fn toggle(&mut self, time: LayoutTime<'_>);
    fn dismiss(&mut self, time: LayoutTime<'_>);
    /// Whether it supplies its pane and its navigation at all.
    fn set_navigation(&mut self, visible: bool, time: LayoutTime<'_>);
    /// Its own action, which opens or closes the pane.
    fn is_toggle(&self, action: &Activated) -> bool;
    /// Whether this choice, made in the pane over the page, closes it.
    fn choice_closes(&self, action: &Activated, view: &crate::ViewState) -> bool;
    /// A key it takes as navigation, and what that reports.
    fn navigation_key(&self, key: &nk_wayland::Key) -> Option<Activated>;
}
