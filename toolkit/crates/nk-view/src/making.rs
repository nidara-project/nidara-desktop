// SPDX-License-Identifier: LGPL-3.0-or-later
//! The door for crates that MAKE pieces (`nk-library`): the constructors and settings of a bare
//! `Node`, which an app never uses. `nidara-kit` hides this module, so an app's code that
//! assembles a piece by hand does not compile (VIEW.md, "The toolkit and the library").
use crate::TypeStyle;
use crate::components::{ButtonAppearance, ColorPlane, MenuButton, RowMark};
use crate::view::{
    Align, Cell, Corner, Dropdown, FixedState, GlassKind, Ink, Justify, Key, Kind, ListRow, Node,
    Padding, RegionRole, Role, SegmentedControl, Slider, SliderEnd, Wash,
};
use crate::{Part, Space, Value};

/// What the toolkit's own controls answer and draw with, so a piece made elsewhere answers the
/// same way.
pub use crate::components::made::{
    ROW_CORNER, answer, filled as row_fill, lit_fill, rect, tab_close,
};

macro_rules! door {
    (make { $($make:ident($($m:ident: $mt:ty),*);)* } set { $($set:ident($($s:ident: $st:ty),*);)* }) => {
        pub trait Make: Sized {
            $(fn $make($($m: $mt),*) -> Self;)*
            $(fn $set(self, $($s: $st),*) -> Self;)*
        }
        impl Make for Node {
            $(fn $make($($m: $mt),*) -> Self { Node::$make($($m),*) })*
            $(fn $set(self, $($s: $st),*) -> Self { Node::$set(self, $($s),*) })*
        }
    };
}
door! {
    make {
        new(key: impl Into<Key>, kind: Kind);
        row(key: impl Into<Key>, children: Vec<Node>);
        column(key: impl Into<Key>, children: Vec<Node>);
        deck(key: impl Into<Key>, visible: Key, pages: Vec<Key>, page: Node);
        equal_row(key: impl Into<Key>, children: Vec<Node>);
        frame(key: impl Into<Key>, corner: Corner, child: Node);
        pane(key: impl Into<Key>, corner: Corner, child: Node);
        group(key: impl Into<Key>, child: Node);
        text(key: impl Into<Key>, text: impl Into<String>, style: impl Into<TypeStyle>);
        icon(key: impl Into<Key>, name: impl Into<String>, size: f64);
        reveal(key: impl Into<Key>, open: bool, child: Node);
        overlay(key: impl Into<Key>, base: Node);
        grid(key: impl Into<Key>, columns: usize, unit: f64, gap: f64, cells: Vec<Cell>);
        scroll(key: impl Into<Key>, child: Node);
        slot(key: impl Into<Key>, size: f64);
        shortcut_hint(key: impl Into<Key>, accelerator: &str, style: impl Into<TypeStyle>);
        spinner(key: impl Into<Key>, size: f64);
        switch(key: impl Into<Key>, on: bool);
        switch_control(key: impl Into<Key>, name: impl Into<String>, action: impl Into<String>, on: bool);
        rule(key: impl Into<Key>);
        list_row(key: impl Into<Key>, row: ListRow);
        slider_end(key: impl Into<Key>, end: SliderEnd);
        check(key: impl Into<Key>, on: bool);
        radio(key: impl Into<Key>, chosen: bool);
        check_control(key: impl Into<Key>, name: impl Into<String>, action: impl Into<String>, on: bool);
        radio_control(key: impl Into<Key>, name: impl Into<String>, action: impl Into<String>, chosen: bool);
        placeholder(key: impl Into<Key>, height: f64);
        spacer(key: impl Into<Key>);
        control(key: impl Into<Key>, name: impl Into<String>, action: impl Into<String>, child: Node);
        drawing(key: impl Into<Key>, part: Part);
        button(key: impl Into<Key>, label: impl Into<String>, action: impl Into<String>, style: impl Into<TypeStyle>);
        dropdown(key: impl Into<Key>, d: Dropdown);
        segmented(key: impl Into<Key>, s: SegmentedControl);
        menu_button(key: impl Into<Key>, name: impl Into<String>, action: impl Into<String>, b: MenuButton);
        menu_row(key: impl Into<Key>, label: impl Into<String>, action: impl Into<String>, chosen: bool);
        marked_row(key: impl Into<Key>, label: impl Into<String>, action: impl Into<String>, mark: RowMark, on: bool);
        slider(key: impl Into<Key>, name: impl Into<String>, action: impl Into<String>, slider: Slider);
        color_plane(key: impl Into<Key>, name: impl Into<String>, action: impl Into<String>, plane: ColorPlane);
    }
    set {
        margin_px(vertical: f64, horizontal: f64);
        over_content();
        soft_top();
        floating_top(px: f64);
        glass_kind(kind: GlassKind);
        follows_choice();
        value(value: Value);
        button_appearance(appearance: ButtonAppearance);
        sample_state(index: usize, shown: FixedState);
        gap(s: Space);
        region(role: RegionRole, name: impl Into<String>);
        region_description(text: impl Into<String>);
        wrap(line_gap: Space);
        padding(p: Padding);
        justify(j: Justify);
        align(a: Align);
        layer(across: Align, down: Align, inset: Padding, child: Node);
        layer_at(x: f64, y: f64, child: Node);
        layer_in(frame: crate::Rect, child: Node);
        notice(name: impl Into<String>, description: impl Into<String>, alert: bool);
        opacity(o: f64);
        lines(n: usize);
        room(texts: Vec<String>);
        alpha(alpha: f64);
        reserve(n: usize);
        hidden_with(pane: impl Into<Key>);
        ink(ink: Ink);
        wash(w: Wash);
        card();
        corner(corner: Corner);
        role(r: Role);
        enabled(on: bool);
        marked(on: bool);
        shown(state: FixedState);
        on(on: bool);
        surface();
        keys_only();
        part(part: Part);
        pointer_only();
        revealed_with(pane: impl Into<Key>);
        description(text: impl Into<String>);
        swipe(action: impl Into<String>);
    }
}
