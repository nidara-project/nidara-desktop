// SPDX-License-Identifier: GPL-3.0-or-later
//! The bar's row of capsules as a view of the bar's host (#1296 step 2b): three panes of glass
//! (the left group, the island, the right group; the island's chips are glass of their own, in
//! one `nk::GlassGroup` with its capsule), each item a kit `Button` holding a glyph, a
//! picture, a label or a painted slot. The kit places, washes, hit-tests and reads them; the
//! bar keeps only its model (`barmodel.rs` says where each capsule and item goes) and what a
//! click on an item does.
//!
//! The geometry is still barmodel's: each pane is a layer of an `Overlay` at its capsule's
//! point, its items a row with the capsules' one 4 px rhythm (`Space::S1`), each button the
//! item's hover pill (`m::pill`), so the kit's hover wash covers what the bar's painted one did.
use crate::bar::{Item, Widget};
use crate::barmodel::{self as m, Dot};
use crate::island::Activity;
use nk::prelude::Widget as _;
use nk_a11y::{NodeId, Tree};
use nk_render::Canvas;
use nk_text::{Rect, TextStyle};
use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

/// The row's state regions, clear of the panels', the centre's and the banners'.
pub const REGIONS: u32 = 500_000;
/// The row's reader ids start here, under the bar's root.
pub const FIRST_ID: NodeId = 2;
/// The Nidara mark, a glyph the bar brings itself (`Glyphs::add`).
pub const MARK: &str = "nidara-mark";
/// The pictures the row names (`Glyphs::set_pictures`).
pub const LAUNCHER: &str = "bar/launcher";
/// The playing track's cover.
pub const COVER: &str = "bar/cover";
/// Its corner, in the capsule's round end.
const COVER_RADIUS: u32 = 6;
/// The bars that move with the music: how wide each is, how fast each goes, and how tall they
/// all are at rest.
const BAR_W: f64 = 3.;
const BAR_SPEED: [f64; 3] = [1., 1.35, 0.8];
const BAR_REST: f64 = 0.28;
/// Dot inks: the active one full, an occupied one dim, an empty one faint (the TS bar's
/// text, text-dim and surface-hover in the dark skin).
const DOT_OCCUPIED: f32 = 0.55;
const DOT_EMPTY: f32 = 0.18;

/// The row's view. A capsule that grows moves to barmodel's new point at once, as the row
/// always has: its items never slide from where they were.
pub fn view() -> nk::shell::HostView {
    let mut view = nk::shell::HostView::new(REGIONS);
    view.state_mut().set_slides(false);
    view
}

/// An item's key in the view, and the action it reports.
pub fn key(item: Item) -> String {
    match item {
        Item::Logo => "bar/logo".into(),
        Item::Title => "bar/title".into(),
        Item::Island(Activity::Desktops) => "bar/island".into(),
        Item::Island(Activity::Media) => "bar/island/media".into(),
        Item::Chip(Activity::Desktops) => "bar/chip/desktops".into(),
        Item::Chip(Activity::Media) => "bar/chip/media".into(),
        Item::Tray(i) => format!("bar/tray/{i}"),
        Item::Widget(Widget::Focus) => "bar/widget/focus".into(),
        Item::Widget(Widget::Battery) => "bar/widget/battery".into(),
        Item::Widget(Widget::Wifi) => "bar/widget/wifi".into(),
        Item::Widget(Widget::Volume) => "bar/widget/volume".into(),
        Item::ControlCenter => "bar/control-center".into(),
        Item::Clock => "bar/clock".into(),
    }
}

/// The item a key or an action names.
pub fn item(key: &str) -> Option<Item> {
    let rest = key.strip_prefix("bar/")?;
    Some(match rest {
        "logo" => Item::Logo,
        "title" => Item::Title,
        "island" => Item::Island(Activity::Desktops),
        "island/media" => Item::Island(Activity::Media),
        "chip/desktops" => Item::Chip(Activity::Desktops),
        "chip/media" => Item::Chip(Activity::Media),
        "widget/focus" => Item::Widget(Widget::Focus),
        "widget/battery" => Item::Widget(Widget::Battery),
        "widget/wifi" => Item::Widget(Widget::Wifi),
        "widget/volume" => Item::Widget(Widget::Volume),
        "control-center" => Item::ControlCenter,
        "clock" => Item::Clock,
        _ => Item::Tray(rest.strip_prefix("tray/")?.parse().ok()?),
    })
}

/// A tray item's picture, by its place in the frame's tray.
pub fn tray_picture(i: usize) -> String {
    format!("bar/tray/{i}/icon")
}

/// What the row shows: the bar's layout and what each item says.
pub struct Content<'a> {
    /// Where each capsule is: left, island, right (`barmodel`).
    pub glass: &'a [[f64; 4]],
    /// Each item and its box, in the order drawn.
    pub items: &'a [(Item, [f64; 4])],
    pub title: &'a str,
    pub clock: &'a str,
    pub dots: &'a [Dot],
    /// The track's title as the island shows it, its cover ready, and how far the bars that
    /// move with it are (None: still).
    pub track: &'a str,
    pub cover: bool,
    pub bars: Option<f64>,
    pub status: &'a crate::status::Status,
    pub tray: &'a [crate::tray::TrayItem],
    /// The launcher's own picture is ready: it shows instead of the mark.
    pub launcher: bool,
    /// The app's name, and the rest of the bar's text.
    pub name: TextStyle,
    pub style: TextStyle,
    /// The name opens the app's menu: it is a window's, not the desktop's.
    pub opens: bool,
    pub width: f64,
    /// How shown each capsule is, in `glass`'s order: the overview's strip takes the middle
    /// one's place and lies over the others (overview.rs).
    pub shown: [f64; 3],
}

/// What a reader calls each item, and its state.
fn name(item: Item, c: &Content<'_>) -> (String, String) {
    match item {
        Item::Logo => (
            crate::i18n::text("settings.bar.item.system-menu"),
            String::new(),
        ),
        Item::Title => (c.title.to_owned(), String::new()),
        Item::Island(Activity::Media) | Item::Chip(Activity::Media) => {
            let media = c.status.media.as_deref();
            let said = media.map(|m| [m.title.as_str(), &m.artist]);
            let said = said.into_iter().flatten().filter(|s| !s.is_empty());
            (
                crate::i18n::text("cc.media.name"),
                said.collect::<Vec<_>>().join(", "),
            )
        }
        Item::Island(Activity::Desktops) | Item::Chip(Activity::Desktops) => {
            let active = c.dots.iter().position(|d| *d == Dot::Active);
            (
                crate::i18n::text("shell.bar.desktops"),
                active.map_or(String::new(), |a| {
                    crate::i18n::format(
                        "shell.bar.desktop-position",
                        &[
                            ("current", &(a + 1).to_string()),
                            ("total", &c.dots.len().to_string()),
                        ],
                    )
                }),
            )
        }
        Item::Tray(i) => (
            c.tray.get(i).map_or("", |t| t.title.as_str()).to_owned(),
            String::new(),
        ),
        Item::Widget(w) => crate::bar::widget_node(w, c.status),
        Item::ControlCenter => (
            crate::i18n::text("settings.bar.item.control-center"),
            String::new(),
        ),
        Item::Clock => (c.clock.to_owned(), String::new()),
    }
}

/// The row: the three capsules at barmodel's points, over room as wide as the bar's strip.
pub fn tree(c: &Content<'_>) -> nk::Node {
    let base = nk::Spacer::new("bar/strip").width(c.width).height(m::BAR_H);
    let mut overlay = nk::Overlay::new("bar/row", base);
    for (n, g) in c.glass.iter().enumerate() {
        let shown = c.shown.get(n).copied().unwrap_or(1.);
        if n == 1 {
            overlay = overlay.layer_at(g[0], g[1], island(*g, shown, c));
            continue;
        }
        if shown <= 0. {
            continue;
        }
        let items: Vec<nk::Node> = c
            .items
            .iter()
            .filter(|(_, b)| b[0] >= g[0] && b[0] < g[0] + g[2])
            .map(|(item, b)| button(*item, *b, c))
            .collect();
        let pane_key = if n == 0 { "bar/left" } else { "bar/right" };
        // A group holds its items in the 4 px rhythm.
        let capsule = nk::shell::BarCapsule::new(pane_key, items).opacity(shown);
        overlay = overlay.layer_at(g[0], g[1], capsule);
    }
    overlay.into()
}

/// The island: its capsule, which what is going on fills, and a chip for each other thing. While
/// the overview's strip has its place (`shown` 0) only the capsule's room stays, and the chips
/// come out of it again when the strip has gone.
fn island(g: [f64; 4], shown: f64, c: &Content<'_>) -> nk::Node {
    let mut front = Activity::Desktops;
    let mut content: nk::Node = nk::Spacer::new("bar/centre/room")
        .width(g[2])
        .height(g[3])
        .into();
    let mut chips = vec![];
    for (item, b) in c.items.iter().filter(|_| shown > 0.) {
        match item {
            Item::Island(a) => {
                front = *a;
                content = button(*item, *b, c);
            }
            Item::Chip(_) => chips.push(button(*item, *b, c)),
            _ => {}
        }
    }
    let capsule = nk::Frame::new("bar/centre", nk::Corner::Pill, content).glass();
    let pieces = std::iter::once(capsule.into()).chain(chips).collect();
    let row = nk::Row::new("bar/island/row", pieces).gap(nk::Space::S2);
    nk::GlassGroup::new(row).change(format!("{front:?}")).into()
}

/// What the island's capsule holds with music: the cover, the title and the bars.
fn track(key: &str, b: [f64; 4], c: &Content<'_>) -> nk::Node {
    let cover = if c.cover { COVER } else { "" };
    let phase = c.bars;
    nk::Row::new(
        format!("{key}/box"),
        vec![
            nk::Picture::new(format!("{key}/cover"), cover, "", (m::COVER, m::COVER))
                .corner(nk::Corner::Fixed(COVER_RADIUS))
                .icon("nd-audio-x-generic", 14.)
                .into(),
            nk::Label::new(format!("{key}/title"), c.track)
                .style(c.style.clone())
                .into(),
            nk::DrawingArea::painted(
                format!("{key}/bars"),
                "",
                (m::BARS, m::BARS),
                move |canvas, f| paint_bars(canvas, f.origin, phase, &f.ink),
            )
            .into(),
        ],
    )
    .gap(nk::Space::S2)
    .justify(nk::Justify::Center)
    .align(nk::Align::Center)
    .width(b[2])
    .height(b[3])
    .into()
}

/// The bars that move with the music, from their foot.
fn paint_bars(c: &mut Canvas, origin: (f64, f64), phase: Option<f64>, inks: &nk::shell::InkStyle) {
    let gap = (m::BARS - 3. * BAR_W) / 2.;
    for (i, speed) in BAR_SPEED.iter().enumerate() {
        let i = i as f64;
        let level = phase.map_or(BAR_REST, |p| {
            0.35 + 0.65 * (p * speed + i * 1.7).sin().abs()
        });
        let h = (level * m::BARS).max(BAR_W);
        c.rounded_rect(
            Rect {
                x: (origin.0 + i * (BAR_W + gap)) as f32,
                y: (origin.1 + m::BARS - h) as f32,
                width: BAR_W as f32,
                height: h as f32,
            },
            BAR_W / 2.,
            inks.primary,
        );
    }
}

/// One item: a button the size of its hover pill, or the title's label in that room.
fn button(item: Item, b: [f64; 4], c: &Content<'_>) -> nk::Node {
    let key = key(item);
    let (name, description) = name(item, c);
    if let Item::Chip(a) = item {
        // Glass of its own, as round as the capsule is tall: pressed, it changes places with it.
        let glyph: nk::Node = match a {
            Activity::Media => {
                nk::Image::new(format!("{key}/glyph"), "nd-audio-x-generic", m::ICON).into()
            }
            Activity::Desktops => {
                let size = (m::DOT_ACTIVE, m::DOT);
                nk::DrawingArea::painted(format!("{key}/glyph"), "", size, move |canvas, f| {
                    paint_dot(
                        canvas,
                        [f.origin.0, f.origin.1, size.0, size.1],
                        Dot::Active,
                        &f.ink,
                    )
                })
                .into()
            }
        };
        let content = nk::Row::new(format!("{key}/box"), vec![glyph])
            .justify(nk::Justify::Center)
            .align(nk::Align::Center)
            .width(b[2])
            .height(b[3]);
        return nk::Button::with_child(&*key, name, &*key, content)
            .description(description)
            .corner(nk::Corner::Pill)
            .glass()
            .width(b[2])
            .height(b[3])
            .into();
    }
    if let Item::Island(a) = item {
        // The capsule itself: what it shows fills it, and a press opens that (the desktops'
        // overview, which Hyalo draws, #1105; the player). The capsule is never lit.
        let dots = c.dots.to_vec();
        let slot: nk::Node = if a == Activity::Media {
            track(&key, b, c)
        } else {
            nk::DrawingArea::painted(format!("{key}/dots"), "", (b[2], b[3]), move |canvas, f| {
                paint_dots(canvas, f.origin, &dots, &f.ink)
            })
            .into()
        };
        return nk::Button::with_child(&*key, name, &*key, slot)
            .description(description)
            .wash(nk::Wash::None)
            .width(b[2])
            .height(b[3])
            .into();
    }
    let pill = m::pill(b);
    let text = |text: &str, key: &str, style: &TextStyle| -> nk::Node {
        nk::Row::new(
            format!("{key}/box"),
            vec![nk::Label::new(key, text).style(style.clone()).into()],
        )
        .padding(nk::Padding {
            left: Some(nk::Space::S3),
            right: Some(nk::Space::S3),
            ..Default::default()
        })
        .align(nk::Align::Center)
        .width(pill[2])
        .height(pill[3])
        .into()
    };
    if item == Item::Title && !c.opens {
        return text(c.title, &key, &c.name);
    }
    let glyph: nk::Node = match item {
        Item::Clock => text(c.clock, &format!("{key}/text"), &c.style),
        Item::Title => text(c.title, &format!("{key}/text"), &c.name),
        Item::Logo if c.launcher => nk::Image::new(format!("{key}/glyph"), LAUNCHER, m::ICON)
            .picture()
            .into(),
        Item::Logo => nk::Image::new(format!("{key}/glyph"), MARK, m::ICON).into(),
        Item::ControlCenter => {
            nk::Image::new(format!("{key}/glyph"), "nd-control-center", m::ICON).into()
        }
        Item::Tray(i) => nk::Image::new(format!("{key}/glyph"), tray_picture(i), m::ICON)
            .picture()
            .into(),
        Item::Widget(Widget::Battery) => {
            let b = c.status.battery.unwrap_or_default();
            nk::BatteryIcon::new(format!("{key}/glyph"), b.fraction, m::ICON)
                .charging(b.charging)
                .into()
        }
        Item::Widget(w) => match crate::bar::widget_icon(w, c.status) {
            Some(icon) => nk::Image::new(format!("{key}/glyph"), icon, m::ICON).into(),
            None => nk::Spacer::new(format!("{key}/glyph"))
                .width(m::ICON)
                .height(m::ICON)
                .into(),
        },
        Item::Island(_) | Item::Chip(_) => unreachable!(),
    };
    let content: nk::Node = if matches!(item, Item::Clock | Item::Title) {
        glyph
    } else {
        nk::Row::new(format!("{key}/box"), vec![glyph])
            .justify(nk::Justify::Center)
            .align(nk::Align::Center)
            .width(pill[2])
            .height(pill[3])
            .into()
    };
    nk::Button::with_child(&*key, name, &*key, content)
        .description(description)
        .width(pill[2])
        .height(pill[3])
        .into()
}

/// The dots, centred in the island's capsule from `origin`.
fn paint_dots(c: &mut Canvas, origin: (f64, f64), dots: &[Dot], inks: &nk::shell::InkStyle) {
    let capsule = [origin.0, origin.1, 0., m::CAPSULE_H];
    for (d, r) in dots.iter().zip(m::dot_rects(capsule, dots)) {
        paint_dot(c, r, *d, inks);
    }
}

fn paint_dot(c: &mut Canvas, r: [f64; 4], d: Dot, inks: &nk::shell::InkStyle) {
    let alpha = match d {
        Dot::Active => 1.,
        Dot::Occupied => DOT_OCCUPIED,
        Dot::Empty => DOT_EMPTY,
    };
    c.rounded_rect(
        Rect {
            x: r[0] as f32,
            y: r[1] as f32,
            width: r[2] as f32,
            height: r[3] as f32,
        },
        m::DOT / 2.,
        inks.primary.multiply_alpha(alpha),
    );
}

/// The pictures the row names: the launcher's, the cover and the tray's, as they are ready.
pub fn pictures(
    launcher: Option<&Arc<crate::icon_memory::Asset>>,
    cover: Option<&Arc<crate::icon_memory::Asset>>,
    tray: &[crate::tray::TrayItem],
) -> HashMap<String, Arc<nk_render::Raster>> {
    launcher
        .map(|a| (LAUNCHER.to_owned(), a.raster.clone()))
        .into_iter()
        .chain(cover.map(|a| (COVER.to_owned(), a.raster.clone())))
        .chain(tray.iter().enumerate().filter_map(|(i, t)| {
            let asset = t.icon.as_ref()?.asset()?;
            Some((tray_picture(i), asset.raster.clone()))
        }))
        .collect()
}

/// The row's reader nodes as the bar has always published them: each item straight under the
/// bar's root, in the order drawn, with what only the bar knows (a capsule's panel open, the
/// island opening nothing yet). The panes and the rows that place the items are the kit's
/// layout, not anything a reader reaches. Gives the tree and which item each id is.
pub fn semantics(
    view: &mut nk::shell::HostView,
    root: nk_a11y::Node,
    items: &[(Item, [f64; 4])],
    hidden: bool,
    cc_open: bool,
) -> (Tree, HashMap<NodeId, Item>) {
    let root_id = root.id;
    let mut kit = view.semantics(root, FIRST_ID);
    let mut by_key: HashMap<Item, NodeId> = kit
        .nodes
        .keys()
        .filter_map(|id| Some((item(&view.key_of(*id)?.0)?, *id)))
        .collect();
    // The desktop's name is the row's one label outside a button: the kit names controls by
    // key, and a label by what it says.
    let opens_menu = by_key.contains_key(&Item::Title);
    if !opens_menu
        && let Some(id) = kit
            .nodes
            .values()
            .find(|n| n.role == nk_a11y::Role::Label)
            .map(|n| n.id)
    {
        by_key.insert(Item::Title, id);
    }
    let mut root = kit.nodes.remove(&root_id).expect("the root it was given");
    root.children.clear();
    let mut nodes = BTreeMap::new();
    let mut ids = HashMap::new();
    for (item, _) in items {
        let Some(id) = by_key.get(item).copied() else {
            continue;
        };
        let mut keep = vec![id];
        while let Some(id) = keep.pop() {
            let Some(mut node) = kit.nodes.remove(&id) else {
                continue;
            };
            keep.extend(node.children.iter().copied());
            node.states.hidden = hidden;
            if node.id == by_key[item] {
                match item {
                    Item::ControlCenter => {
                        node.states.expandable = true;
                        node.states.expanded = cc_open;
                    }
                    // The clock opens the Notification Center/calendar.
                    Item::Clock => node.states.expandable = true,
                    Item::Title => node.states.expandable = opens_menu,
                    // Its own panel says it is open where the panel's semantics join.
                    item => node.states.expandable = item.own_panel().is_some(),
                }
                root.children.push(id);
                ids.insert(id, *item);
            }
            nodes.insert(node.id, node);
        }
    }
    root.states.hidden = hidden;
    nodes.insert(root_id, root);
    (
        Tree {
            root: root_id,
            nodes,
        },
        ids,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::barmodel::Content as C;

    const ISLAND: Item = Item::Island(Activity::Desktops);

    const DOTS: [Dot; 5] = [
        Dot::Occupied,
        Dot::Active,
        Dot::Empty,
        Dot::Empty,
        Dot::Empty,
    ];

    /// barmodel's layout of a row `width` wide.
    fn layout(width: f64) -> Layout {
        let island_w = m::island_width(&DOTS);
        let (left, left_items) = m::left_group(Some(80.4));
        let island = [
            ((width - island_w) / 2.).round(),
            m::TOP,
            island_w,
            m::CAPSULE_H,
        ];
        let right_content = [C::Icon, C::Icon, C::Icon, C::Text(61.2)];
        let right_w = m::group(0., &right_content).0[2];
        let (right, r) = m::group(width - m::MARGIN - right_w, &right_content);
        Layout {
            glass: vec![left, island, right],
            items: vec![
                (Item::Logo, left_items[0]),
                (Item::Title, left_items[1]),
                (Item::Island(Activity::Desktops), island),
                (Item::Widget(Widget::Wifi), r[0]),
                (Item::Widget(Widget::Battery), r[1]),
                (Item::ControlCenter, r[2]),
                (Item::Clock, r[3]),
            ],
        }
    }

    fn row(layout: &Layout, status: &crate::status::Status, width: f64) -> nk::Node {
        tree(&Content {
            glass: &layout.glass,
            items: &layout.items,
            title: "Files",
            clock: "10:41",
            dots: &DOTS,
            track: "",
            cover: false,
            bars: None,
            status,
            tray: &[],
            launcher: false,
            name: TextStyle {
                size: 12.,
                ..TextStyle::default()
            },
            style: TextStyle {
                size: 12.,
                ..TextStyle::default()
            },
            opens: false,
            width,
            shown: [1.; 3],
        })
    }

    fn text() -> Option<nk_text::ParleyBackend> {
        nk_text::ParleyBackend::new(Arc::new(nk_text::FontSet::discover_required().ok()?)).ok()
    }

    /// The row on a host as the bar has it, laid out with the exported tokens; None (skipped)
    /// without them.
    fn laid(
        width: f64,
        status: &crate::status::Status,
    ) -> Option<(nk::shell::Host, nk::shell::ViewId, Layout)> {
        let tokens = crate::nc_view::exported_tokens()?;
        let types = crate::nc_view::exported_types()?;
        let mut text = text()?;
        let layout = layout(width);
        let mut host = nk::shell::Host::new();
        let id = host.add(view(), nk::shell::Takes::Panes);
        host.view_mut(id).set_style(tokens, types, false);
        let tree = row(&layout, status, width);
        assert!(
            host.view_mut(id)
                .show(&tree, [0., 0., width, m::BAR_H], 1., &mut text)
        );
        Some((host, id, layout))
    }

    struct Layout {
        glass: Vec<[f64; 4]>,
        items: Vec<(Item, [f64; 4])>,
    }

    fn status() -> crate::status::Status {
        crate::status::Status {
            battery: Some(crate::status::Battery {
                fraction: 0.5,
                charging: false,
            }),
            ..Default::default()
        }
    }

    fn near(a: [f64; 4], b: [f64; 4]) -> bool {
        a.iter().zip(b).all(|(a, b)| (a - b).abs() < 0.01)
    }

    #[test]
    fn the_kit_places_each_capsule_and_item_where_barmodel_does() {
        let s = status();
        let Some((host, id, layout)) = laid(1272., &s) else {
            return;
        };
        let view = host.view(id);
        let panes: Vec<_> = view.panes().map(|(_, r)| r).collect();
        assert_eq!(panes.len(), 3, "{panes:?}");
        for (pane, glass) in panes.iter().zip(&layout.glass) {
            assert!(
                near(*pane, *glass),
                "pane {pane:?} is not the capsule {glass:?}"
            );
        }
        for (item, b) in &layout.items {
            // The title is a label in its item's room.
            let k = match item {
                Item::Title => format!("{}/box", key(*item)),
                _ => key(*item),
            };
            let r = view.state().rect(&nk::Key::from(k)).unwrap();
            let want = if matches!(item, Item::Island(_)) {
                *b
            } else {
                m::pill(*b)
            };
            assert!(near(r, want), "{item:?} at {r:?}, not {want:?}");
        }
    }

    #[test]
    fn a_capsule_that_moves_takes_its_items_with_it_at_once() {
        let s = status();
        let (Some((mut host, id, _)), Some(mut text)) = (laid(1272., &s), text()) else {
            return;
        };
        // The bar narrower: barmodel moves the right capsule; the row is laid there again.
        let moved = layout(1000.);
        let tree = row(&moved, &s, 1000.);
        host.view_mut(id)
            .show(&tree, [0., 0., 1000., m::BAR_H], 1., &mut text);
        assert!(!host.view(id).animating(), "nothing slides");
        for (item, b) in &moved.items {
            if matches!(item, Item::ControlCenter | Item::Clock) {
                let r = host
                    .view(id)
                    .state()
                    .rect(&nk::Key::from(key(*item)))
                    .unwrap();
                assert!(near(r, m::pill(*b)), "{item:?} at {r:?}");
            }
        }
    }

    #[test]
    fn the_host_hovers_and_activates_an_item_and_never_the_island() {
        let s = status();
        let Some((mut host, id, layout)) = laid(1920., &s) else {
            return;
        };
        let centre = |item: Item| {
            let b = layout.items.iter().find(|(i, _)| *i == item).unwrap().1;
            (b[0] + b[2] / 2., b[1] + b[3] / 2.)
        };
        let cc = centre(Item::ControlCenter);
        host.motion(cc);
        assert_eq!(
            host.view(id).state().hover().and_then(|k| item(&k.0)),
            Some(Item::ControlCenter)
        );
        let (view, a) = host.press(cc, std::time::Instant::now()).unwrap();
        assert_eq!((view, a), (id, None), "a button acts on release");
        let (_, a) = host.release(std::time::Instant::now()).unwrap();
        assert_eq!(a.and_then(|a| item(&a.key.0)), Some(Item::ControlCenter));
        // The gap between two capsules lets the pointer through.
        let gap = (layout.glass[0][0] + layout.glass[0][2] + 2., 20.);
        assert_eq!(host.at(gap), None);
        // A hovered item is lit by Hyalo's wash; the island never is.
        let mut view = nk::shell::HostView::new(0);
        std::mem::swap(&mut view, host.view_mut(id));
        let frame = view.declare().clone();
        assert!(!frame.states.is_empty(), "the row declares its washes");
        std::mem::swap(&mut view, host.view_mut(id));
        host.motion(centre(ISLAND));
        let island = host.view(id).state().hover().and_then(|k| item(&k.0));
        assert_eq!(island, Some(ISLAND));
    }

    /// The bar with music: the row as barmodel lays it with a chip beside the capsule.
    #[test]
    fn a_chip_is_glass_of_its_own_and_changes_places_with_the_capsule() {
        let s = status();
        let (Some((mut host, id, mut layout)), Some(mut text)) = (laid(1272., &s), text()) else {
            return;
        };
        let (capsule, chips) = m::island(1272., m::media_width(80.), 1);
        layout.glass[1] = capsule;
        layout.items[2] = (Item::Island(Activity::Media), capsule);
        layout
            .items
            .insert(3, (Item::Chip(Activity::Desktops), chips[0]));
        let tree = row(&layout, &s, 1272.);
        host.view_mut(id)
            .show(&tree, [0., 0., 1272., m::BAR_H], 1., &mut text);
        assert!(host.view(id).animating(), "it joins and parts again");
        let state = host.view(id).state();
        let r = state.rect(&nk::Key::from("bar/chip/desktops")).unwrap();
        assert!(r[0] < chips[0][0], "it comes out of the capsule: {r:?}");
        let end = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while host.view(id).animating() && std::time::Instant::now() < end {
            std::thread::sleep(std::time::Duration::from_millis(20));
            host.view_mut(id).tick(&mut text);
        }
        let rect = |k: &str| host.view(id).state().rect(&nk::Key::from(k)).unwrap();
        assert!(near(rect("bar/centre"), capsule));
        assert!(near(rect("bar/chip/desktops"), chips[0]));
        let glass = host.view_mut(id).declare();
        let fused: Vec<_> = glass.panes.iter().filter(|p| p.fusion.is_some()).collect();
        assert_eq!(fused.len(), 2, "the capsule and its chip, and no other");
        let at = (chips[0][0] + 16., 20.);
        host.motion(at);
        host.press(at, std::time::Instant::now());
        let (_, a) = host.release(std::time::Instant::now()).unwrap();
        assert_eq!(
            a.and_then(|a| item(&a.key.0)),
            Some(Item::Chip(Activity::Desktops))
        );
    }

    #[test]
    fn a_reader_finds_every_item_straight_under_the_bar() {
        let s = status();
        let Some((mut host, id, layout)) = laid(1920., &s) else {
            return;
        };
        let root = nk_a11y::Node::new(1, nk_a11y::Role::Window, "Bar");
        let (tree, ids) = semantics(host.view_mut(id), root, &layout.items, false, true);
        let children = &tree.nodes[&1].children;
        let order: Vec<_> = children.iter().map(|c| ids[c]).collect();
        let want: Vec<_> = layout.items.iter().map(|(i, _)| *i).collect();
        assert_eq!(order, want);
        let node = |item: Item| &tree.nodes[children.iter().find(|c| ids[c] == item).unwrap()];
        assert_eq!(
            node(Item::ControlCenter).name,
            crate::i18n::text("settings.bar.item.control-center")
        );
        assert!(node(Item::ControlCenter).states.expanded);
        assert!(
            node(Item::ControlCenter)
                .actions
                .contains(&nk_a11y::Action::Activate)
        );
        assert_eq!(node(Item::Title).role, nk_a11y::Role::Label);
        assert_eq!(node(Item::Title).name, "Files");
        // It opens the overview: a reader hears a button it can press.
        let island = node(ISLAND);
        assert!(!island.states.disabled && island.actions.contains(&nk_a11y::Action::Activate));
        assert_eq!(node(Item::Widget(Widget::Battery)).description, "50%");
        assert_eq!(
            node(Item::Logo).name,
            crate::i18n::text("settings.bar.item.system-menu")
        );
    }

    #[test]
    fn keys_and_items_name_each_other() {
        for item in [
            Item::Logo,
            Item::Title,
            ISLAND,
            Item::Island(Activity::Media),
            Item::Chip(Activity::Desktops),
            Item::Chip(Activity::Media),
            Item::Tray(12),
            Item::Widget(Widget::Volume),
            Item::ControlCenter,
            Item::Clock,
        ] {
            assert_eq!(super::item(&key(item)), Some(item));
        }
        assert_eq!(super::item("bar/tray/x"), None);
        assert_eq!(super::item("bar/logo/glyph"), None);
    }
}
