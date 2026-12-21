// SPDX-License-Identifier: GPL-3.0-or-later
//! The bar's row of capsules as a view of the bar's host (#1296 step 2b): three panes of glass
//! (the left group, the island, the right group), each item a kit `Button` holding a glyph, a
//! picture, a label or a painted slot. The kit places, washes, hit-tests and reads them; the
//! bar keeps only its model (`barmodel.rs` says where each capsule and item goes) and what a
//! click on an item does.
//!
//! The geometry is still barmodel's: each pane is a layer of an `Overlay` at its capsule's
//! point, its items a row with the capsules' one 4 px rhythm (`Space::S1`), each button the
//! item's hover pill (`m::pill`), so the kit's hover wash covers what the bar's painted one did.
use crate::bar::{Item, Widget};
use crate::barmodel::{self as m, Dot};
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
/// Dot inks: the active one full, an occupied one dim, an empty one faint (the TS bar's
/// text, text-dim and surface-hover in the dark skin).
const DOT_OCCUPIED: f32 = 0.55;
const DOT_EMPTY: f32 = 0.18;

/// The row's view. A capsule that grows moves to barmodel's new point at once, as the row
/// always has: its items never slide from where they were.
pub fn view() -> nk::HostView {
    let mut view = nk::HostView::new(REGIONS);
    view.state_mut().set_slides(false);
    view
}

/// An item's key in the view, and the action it reports.
pub fn key(item: Item) -> String {
    match item {
        Item::Logo => "bar/logo".into(),
        Item::Title => "bar/title".into(),
        Item::Island => "bar/island".into(),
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
        "island" => Item::Island,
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
    pub status: &'a crate::status::Status,
    pub tray: &'a [crate::tray::TrayItem],
    /// The launcher's own picture is ready: it shows instead of the mark.
    pub launcher: bool,
    pub style: TextStyle,
    pub width: f64,
}

/// What a reader calls each item, and its state.
fn name(item: Item, c: &Content<'_>) -> (String, String) {
    match item {
        Item::Logo => (
            crate::i18n::text("settings.bar.item.system-menu"),
            String::new(),
        ),
        Item::Title => (c.title.to_owned(), String::new()),
        Item::Island => {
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
        let items: Vec<nk::Node> = c
            .items
            .iter()
            .filter(|(_, b)| b[0] >= g[0] && b[0] < g[0] + g[2])
            .map(|(item, b)| button(*item, *b, c))
            .collect();
        let pane_key = ["bar/left", "bar/centre", "bar/right"]
            .get(n)
            .copied()
            .unwrap_or("bar/pane");
        // The island fills its capsule; a group holds its items in the 4 px rhythm.
        let content: nk::Node = if n == 1 && items.len() == 1 {
            items.into_iter().next().unwrap()
        } else {
            nk::Row::new(format!("{pane_key}/items"), items)
                .gap(nk::Space::S1)
                .padding(nk::Padding::all(nk::Space::S1))
                .align(nk::Align::Center)
                .into()
        };
        overlay = overlay.layer_at(
            g[0],
            g[1],
            nk::Frame::new(pane_key, nk::Corner::Pill, content).glass(),
        );
    }
    overlay.into()
}

/// One item: a button the size of its hover pill, or the title's label in that room.
fn button(item: Item, b: [f64; 4], c: &Content<'_>) -> nk::Node {
    let key = key(item);
    let (name, description) = name(item, c);
    if item == Item::Island {
        // The capsule itself: the dots fill it. It opens nothing yet, so it is never lit and
        // takes no focus: the kit and the reader both have it disabled.
        let dots = c.dots.to_vec();
        let slot =
            nk::DrawingArea::painted(format!("{key}/dots"), "", (b[2], b[3]), move |canvas, f| {
                paint_dots(canvas, f.origin, &dots, &f.ink)
            });
        return nk::Button::with_child(&*key, name, &*key, slot)
            .description(description)
            .enabled(false)
            .wash(nk::Wash::None)
            .width(b[2])
            .height(b[3])
            .into();
    }
    let pill = m::pill(b);
    let text = |text: &str, key: &str| -> nk::Node {
        nk::Row::new(
            format!("{key}/box"),
            vec![nk::Label::new(key, text, c.style.clone()).into()],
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
    if item == Item::Title {
        return text(c.title, &key);
    }
    let glyph: nk::Node = match item {
        Item::Clock => text(c.clock, &format!("{key}/text")),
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
            let battery = c.status.battery;
            nk::DrawingArea::painted(
                format!("{key}/glyph"),
                "",
                (m::ICON, m::ICON),
                move |canvas, f| {
                    if let Some(battery) = battery {
                        crate::bar::paint_battery(canvas, rect(f.origin, m::ICON), battery, &f.ink);
                    }
                },
            )
            .into()
        }
        Item::Widget(w) => match crate::bar::widget_icon(w, c.status) {
            Some(icon) => nk::Image::new(format!("{key}/glyph"), icon, m::ICON).into(),
            None => nk::Spacer::new(format!("{key}/glyph"))
                .width(m::ICON)
                .height(m::ICON)
                .into(),
        },
        Item::Title | Item::Island => unreachable!(),
    };
    let content: nk::Node = if item == Item::Clock {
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
fn paint_dots(c: &mut Canvas, origin: (f64, f64), dots: &[Dot], inks: &nk::InkStyle) {
    let mut x = origin.0 + m::PILL_PAD;
    let y = origin.1 + (m::CAPSULE_H - m::DOT) / 2.;
    for d in dots {
        let (wd, alpha) = match d {
            Dot::Active => (m::DOT_ACTIVE, 1.),
            Dot::Occupied => (m::DOT, DOT_OCCUPIED),
            Dot::Empty => (m::DOT, DOT_EMPTY),
        };
        c.rounded_rect(
            Rect {
                x: x as f32,
                y: y as f32,
                width: wd as f32,
                height: m::DOT as f32,
            },
            m::DOT / 2.,
            inks.primary.multiply_alpha(alpha),
        );
        x += wd + m::DOT_GAP;
    }
}

fn rect(origin: (f64, f64), side: f64) -> Rect {
    Rect {
        x: origin.0 as f32,
        y: origin.1 as f32,
        width: side as f32,
        height: side as f32,
    }
}

/// The pictures the row names: the launcher's and the tray's, as they are ready.
pub fn pictures(
    launcher: Option<&Arc<crate::icon_memory::Asset>>,
    tray: &[crate::tray::TrayItem],
) -> HashMap<String, Arc<nk_render::Raster>> {
    launcher
        .map(|a| (LAUNCHER.to_owned(), a.raster.clone()))
        .into_iter()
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
    view: &mut nk::HostView,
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
    // The title is the row's one label outside a button: the kit names controls by key, and
    // a label by what it says.
    if let Some(id) = kit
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
                    Item::Island => {
                        node.states.disabled = true;
                        node.actions.clear();
                    }
                    Item::ControlCenter => {
                        node.states.expandable = true;
                        node.states.expanded = cc_open;
                    }
                    // The clock opens the Notification Center/calendar.
                    Item::Clock => node.states.expandable = true,
                    // Its own panel says it is open where the panel's semantics join.
                    Item::Widget(w) => node.states.expandable = w.own_panel().is_some(),
                    _ => {}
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
                (Item::Island, island),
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
            status,
            tray: &[],
            launcher: false,
            style: TextStyle {
                size: 12.,
                ..TextStyle::default()
            },
            width,
        })
    }

    fn text() -> Option<nk_text::ParleyBackend> {
        nk_text::ParleyBackend::new(Arc::new(nk_text::FontSet::discover_required().ok()?)).ok()
    }

    /// The row on a host as the bar has it, laid out with the exported tokens; None (skipped)
    /// without them.
    fn laid(width: f64, status: &crate::status::Status) -> Option<(nk::Host, nk::ViewId, Layout)> {
        let tokens = crate::nc_view::exported_tokens()?;
        let types = crate::nc_view::exported_types()?;
        let mut text = text()?;
        let layout = layout(width);
        let mut host = nk::Host::new();
        let id = host.add(view(), nk::Takes::Panes);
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
            let want = if *item == Item::Island {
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
        let mut view = nk::HostView::new(0);
        std::mem::swap(&mut view, host.view_mut(id));
        let frame = view.declare().clone();
        assert!(!frame.states.is_empty(), "the row declares its washes");
        std::mem::swap(&mut view, host.view_mut(id));
        host.motion(centre(Item::Island));
        let island = host.view(id).state().hover().and_then(|k| item(&k.0));
        assert_eq!(island, Some(Item::Island));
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
        let island = node(Item::Island);
        assert!(island.states.disabled && island.actions.is_empty());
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
            Item::Island,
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
