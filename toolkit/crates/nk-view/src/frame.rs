// SPDX-License-Identifier: LGPL-3.0-or-later
//! Shared application window chrome: title band, window controls and the graded blur.
use crate::{Align, Node};
use nk_platform::{exports::Exports, portal::Appearance};
use nk_wayland::{ControlsLayout, ControlsSide};

/// The frame's measures in one appearance.
#[derive(Clone, Debug)]
pub struct WindowChromeStyle {
    /// The header band's height, where the title and the window controls sit.
    pub band: f64,
    /// The sidebar's distance from the window's edges.
    pub inset: f64,
    /// The sidebar's room, its inset included (`WINDOW_LAYOUT.sidebar`).
    pub sidebar: f64,
    pub sidebar_radius: f64,
    /// Between the band and the content's first row, at rest.
    pub content_gap: f64,
    /// The window controls' distance from the window's edge (`capsule.windowInset`).
    pub controls_inset: f64,
    /// From the title to what follows it in the band.
    pub title_gap: f64,
    /// The graded blur under the band and the fade of the window's background over it.
    pub blur: nk_wayland::Blur,
    pub titlebar: f64,
    pub curve: Vec<f64>,
    pub background_opacity: f64,
    pub background_under_glass: f64,
    pub opaque: bool,
    /// Two presses on the band within this toggle maximised, as on any title bar.
    pub double_click_ms: u32,
    /// The sidebar's toggle: its side and its glyph.
    pub button: f64,
    pub icon: f64,
    /// Back and forward: one capsule, its buttons, edge, gap, height and glyph.
    pub nav_button: f64,
    pub nav_edge: f64,
    pub nav_gap: f64,
    pub nav_height: f64,
    pub nav_icon: f64,
    /// Either side of a navigation glyph: a button is pad + icon + pad wide, as the bar's.
    pub nav_pad: f64,
    /// Between the window controls and what the band puts next to them.
    pub gap: f64,
    /// The page's room the window layout keeps beside an open sidebar; narrower, the
    /// sidebar opens over the content (`WINDOW_LAYOUT.content`).
    pub content: f64,
    /// How wide a dialog and an alert are, unless their answers need more.
    pub dialog: f64,
    pub alert: f64,
}

fn number(v: &serde_json::Value, what: &str) -> Result<f64, String> {
    v.as_f64()
        .filter(|v| v.is_finite() && *v >= 0.)
        .ok_or_else(|| format!("components.json: no {what}"))
}

impl WindowChromeStyle {
    pub fn load(e: &Exports, a: &Appearance) -> Result<Self, String> {
        let set = e.tokens(a)?;
        let h = &set.components["header"];
        let reduce = a.reduce_transparency;
        let blur = &e.glass["blur"]["panel"];
        let band = number(&h["band"], "header.band")?;
        let curve = h["titlebar"]["curve"]
            .as_array()
            .ok_or("components.json: no header.titlebar.curve")?
            .iter()
            .map(|v| {
                v.as_f64()
                    .filter(|v| (0. ..=1.).contains(v))
                    .ok_or("components.json: header.titlebar.curve out of 0..1".to_string())
            })
            .collect::<Result<Vec<_>, _>>()?;
        if curve.len() < 2 {
            return Err("components.json: header.titlebar.curve needs two steps".into());
        }
        let style = Self {
            band,
            inset: number(&h["inset"], "header.inset")?,
            sidebar: number(
                &e.statics["ts"]["WINDOW_LAYOUT"]["sidebar"],
                "WINDOW_LAYOUT.sidebar",
            )?,
            sidebar_radius: number(&h["sidebarRadius"], "header.sidebarRadius")?,
            content_gap: number(&h["contentTopGap"], "header.contentTopGap")?,
            controls_inset: number(
                &set.components["capsule"]["windowInset"],
                "capsule.windowInset",
            )?,
            title_gap: number(&h["titleGap"], "header.titleGap")?,
            button: number(&h["button"], "header.button")?,
            icon: number(&h["icon"], "header.icon")?,
            nav_button: number(&h["navigation"]["button"], "header.navigation.button")?,
            nav_edge: number(&h["navigation"]["edge"], "header.navigation.edge")?,
            nav_gap: number(&h["navigation"]["gap"], "header.navigation.gap")?,
            nav_height: number(&h["navigation"]["height"], "header.navigation.height")?,
            nav_icon: number(&h["navigation"]["icon"], "header.navigation.icon")?,
            nav_pad: number(&h["navigation"]["pad"], "header.navigation.pad")?,
            gap: number(&h["search"]["gap"], "header.search.gap")?,
            content: number(
                &e.statics["ts"]["WINDOW_LAYOUT"]["content"],
                "WINDOW_LAYOUT.content",
            )?,
            dialog: number(&h["dialog"]["form"], "header.dialog.form")?,
            alert: number(&h["dialog"]["alert"], "header.dialog.alert")?,
            blur: nk_wayland::Blur {
                size: number(&blur["size"], "glass blur.panel.size")?,
                passes: if reduce {
                    0
                } else {
                    blur["passes"]
                        .as_u64()
                        .and_then(|v| v.try_into().ok())
                        .ok_or("glass.json: no blur.panel.passes")?
                },
            },
            titlebar: band
                + if reduce {
                    0.
                } else {
                    number(&h["titlebar"]["extraHeight"], "header.titlebar.extraHeight")?
                },
            curve,
            background_opacity: if reduce {
                1.
            } else {
                number(
                    &h["titlebar"]["backgroundOpacity"],
                    "header.titlebar.backgroundOpacity",
                )?
                .min(1.)
            },
            background_under_glass: if reduce {
                1.
            } else {
                number(
                    &h["titlebar"]["backgroundUnderGlass"],
                    "header.titlebar.backgroundUnderGlass",
                )?
                .min(1.)
            },
            opaque: reduce,
            double_click_ms: crate::tokens::double_click_from(h)?.as_millis() as u32,
        };
        if 2. * style.inset >= style.sidebar || style.band < style.inset {
            return Err("components.json: the header's inset does not fit its sidebar".into());
        }
        Ok(style)
    }

    /// The page scrolls to every edge of the window and starts below its title band. It is one
    /// layer: `leading`, the room of what floats over its start, is a margin inside it, so
    /// what draws past that margin goes on under the sidebar instead of being cut.
    pub fn page_view(&self, leading: f64, content: Node, bar: Option<Node>) -> Node {
        self.page_in(0., leading, content, bar)
    }

    /// The page beside a sidebar with a room of its own: it is cut where that room ends, and
    /// nothing of it goes under the sidebar.
    pub fn split_page_view(&self, leading: f64, content: Node, bar: Option<Node>) -> Node {
        self.page_in(leading, 0., content, bar)
    }

    fn page_in(&self, beside: f64, under: f64, content: Node, bar: Option<Node>) -> Node {
        let edges = content.key.0 == Self::TO_EDGES;
        let top = match (edges, &bar) {
            (true, _) => 0.,
            (_, Some(_)) => self.content_gap,
            (_, None) => self.page_top(),
        };
        let content = Node::column(Self::PAGE, vec![content]).margin_resolved(0., 0., 0., under);
        let scroll = Node::scroll(
            "frame/content",
            Node::column(
                "frame/content/col",
                vec![
                    Node::column("frame/content/top", vec![]).height(top),
                    content,
                ],
            ),
        )
        .starts_in(under)
        .grow();
        let scroll = match bar {
            Some(bar) => Node::column(
                "frame/with-menus",
                vec![
                    Node::column("frame/band-room", vec![]).height(self.band),
                    bar.margin_resolved(0., 0., 0., under),
                    scroll,
                ],
            )
            .grow(),
            None => scroll,
        };
        Node::overlay(
            "frame",
            Node::row(
                "frame/row",
                vec![
                    Node::column("frame/side/room", vec![]).width(beside),
                    scroll,
                ],
            ),
        )
    }

    pub fn band_span(&self, size: (f64, f64), controls: Option<ControlsLayout>) -> (f64, f64) {
        let at = controls.map(|c| (c, self.controls_at(size, c)));
        let start = match at {
            Some((c, (x, _))) if c.side == ControlsSide::Left => x + c.width + self.gap,
            _ => self.inset,
        };
        let end = match at {
            Some((c, (x, _))) if c.side == ControlsSide::Right => x - self.gap,
            _ => size.0 - self.inset,
        };
        (start, end)
    }

    pub fn band_base(&self, width: f64) -> Node {
        Node::overlay(
            "band",
            Node::column("band/base", vec![])
                .width(width)
                .height(self.band),
        )
    }

    pub fn title_row(&self, title: Node, start: f64, end: f64) -> Node {
        Node::row("band/title", vec![title.grow()])
            .align(Align::Center)
            .width((end - start).max(0.))
            .height(self.band)
    }

    pub fn title_band(
        &self,
        size: (f64, f64),
        controls: Option<ControlsLayout>,
        title: Node,
    ) -> Node {
        let (mut start, end) = self.band_span(size, controls);
        if start <= self.inset {
            // Nothing before it in the band: where the content of a card at the inset starts.
            start += self.title_gap;
        }
        self.band_base(size.0)
            .layer_at(start, 0., self.title_row(title, start, end))
    }

    /// Where the band's blur lies in the window: over the content, from the sidebar's room
    /// to the window's right edge, as tall as its graded blur. It takes no pointer.
    pub fn header_rect(&self, size: (f64, f64), room: f64) -> [f64; 4] {
        [
            room,
            0.,
            (size.0 - room).max(1.),
            self.titlebar.min(size.1).max(1.),
        ]
    }

    /// Where Hyalo's window controls go, in window coordinates: centred in the band, at the
    /// inset from the edge the user's layout puts them on (over the sidebar's top when it is
    /// the left).
    pub fn controls_at(&self, size: (f64, f64), c: ControlsLayout) -> (f64, f64) {
        let y = ((self.band - c.height) / 2.).max(0.);
        let x = match c.side {
            ControlsSide::Left => self.controls_inset,
            ControlsSide::Right => (size.0 - self.controls_inset - c.width).max(0.),
        };
        (x, y)
    }

    /// The header layer's graded blur: one pane per step of the curve, their shared edges
    /// on physical pixels so no sharp line shows between two bands.
    /// None while nothing is under the header (`edge` 0).
    pub fn graded(
        &self,
        width: f64,
        height: f64,
        scale: f64,
        edge: f64,
    ) -> Vec<nk_wayland::GradedPane> {
        if edge <= 0. {
            return vec![];
        }
        let curve: Vec<f64> = self.curve.iter().map(|v| v * edge).collect();
        graded_panes(&curve, width, height, scale)
    }

    /// How much of the header's edge effect shows once what scrolls has gone `past` the top:
    /// none at rest, all of it when its first row is under the header.
    pub fn edge(&self, past: f64) -> f64 {
        let t = (past / self.content_gap.max(1.)).clamp(0., 1.);
        t * t * (3. - 2. * t)
    }

    /// Where a page that goes to the window's edges starts to be read: under the header.
    pub fn page_top(&self) -> f64 {
        self.band + self.content_gap
    }
    /// The page's content, clear of the sidebar over it.
    pub const PAGE: &'static str = "frame/content/page";
    pub(crate) const TO_EDGES: &'static str = "frame/to-edges";

    /// How strongly the window's background covers the band at its top and its bottom: what
    /// keeps the title legible over the content scrolled under it. Hyalo paints it.
    /// Under controls of the app's own (`own`) it is lighter: their glass keeps them legible,
    /// and what passes under it still shows.
    pub fn fade(&self, edge: f64, own: bool) -> (f64, f64) {
        if self.opaque {
            return (1., 1.);
        }
        let top = if own {
            self.background_under_glass
        } else {
            self.background_opacity
        };
        (top * edge, 0.)
    }

    /// The window's background faded over the band, top to bottom, painted by the kit: only
    /// a window without layers (D5), where there is no Hyalo to paint it.
    pub fn paint_fade(&self, canvas: &mut nk_render::Canvas, r: [f64; 4], background: [f64; 3]) {
        let scale = canvas.scale();
        let rows = (r[3] * scale).ceil() as u32;
        for row in 0..rows {
            let y = row as f64 / scale;
            let alpha = if self.opaque {
                1.
            } else {
                self.background_opacity * (1. - y / r[3])
            };
            canvas.rect(
                nk_text::Rect {
                    x: r[0] as f32,
                    y: (r[1] + y) as f32,
                    width: r[2] as f32,
                    height: (1. / scale) as f32,
                },
                nk_render::Color::new([
                    background[0] as f32,
                    background[1] as f32,
                    background[2] as f32,
                    alpha as f32,
                ]),
            );
        }
    }
}

/// A graded blur `width` × `height` from `curve` (its strength at evenly spaced steps, top to
/// bottom). Bands at least one device pixel high get a pane, with shared snapped edges
/// so no sharp line shows between bands. Window headers and Apps' search use it.
pub fn graded_panes(
    curve: &[f64],
    width: f64,
    height: f64,
    scale: f64,
) -> Vec<nk_wayland::GradedPane> {
    let pixel_height = height * scale;
    if width * scale < 1. || pixel_height < 1. {
        return Vec::new();
    }
    let count = curve.len().saturating_sub(1).max(1);
    let edge = |i: usize| {
        if i == count {
            pixel_height
        } else {
            (pixel_height * i as f64 / count as f64)
                .round()
                .min(pixel_height)
        }
    };
    curve
        .windows(2)
        .enumerate()
        .filter_map(|(i, v)| {
            let start = edge(i);
            let band_height = edge(i + 1) - start;
            (band_height >= 1.).then_some(nk_wayland::GradedPane {
                pane: nk_wayland::Pane {
                    x: 0.,
                    y: start / scale,
                    width,
                    height: band_height / scale,
                    radius: 0.,
                    exponent: 2.,
                    pointer: None,
                },
                top: v[0],
                bottom: v[1],
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use serde_json::Value;

    /// The shipped header holds together: its buttons fill the band but the inset, and a window
    /// button, centred in the band, is as far from the window's side as from its top, and so
    /// inside the sidebar's card, whose corner follows it.
    #[test]
    fn the_shipped_header_sizes_fit_each_other() {
        let of = |s: &str| serde_json::from_str::<Value>(s).unwrap()["default"].clone();
        let h = of(include_str!("../../../tokens/header.json"));
        let c = of(include_str!("../../../tokens/capsule.json"));
        let n = |v: &Value| v.as_f64().unwrap();
        let (band, inset, button) = (n(&h["band"]), n(&h["inset"]), n(&h["button"]));
        assert_eq!(band, button + 2. * inset);
        assert_eq!(n(&h["navigation"]["height"]), button);
        let window = n(&c["windowInset"]);
        assert_eq!(window, (band - n(&c["button"])) / 2.);
        assert_eq!(
            n(&h["sidebarRadius"]),
            n(&c["button"]) / 2. + window - inset
        );
    }
}
