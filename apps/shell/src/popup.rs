// SPDX-License-Identifier: GPL-3.0-or-later
//! The dock's popup (DOCK.md §8): one at a time, a menu of rows (menu.rs) in the kit's menu
//! (`nk::PopupMenu`, VIEW.md §19) on a popup of the dock's own layer surface, on the dock's
//! own event queue: no nested loop, so the dock keeps drawing and Hyalo keeps answering while
//! it is open. Hyalo paints its glass; the rows are the kit's.
//!
//! Its look is the kit's (`nk::WindowLook`) with the shell's dark skin: the accent, the font
//! and the text scale follow the appearance portal, and no portal is an error said once, never
//! a guessed palette (PHASE1.md D4).
use crate::menu::{Command, Label, Mark, Row};
use nk::{AppearanceRefresh, MenuOutcome, MenuPlacement, PopupMenu, WindowLook};
use nk_a11y::NodeId;
use nk_platform::exports::Exports;
use nk_platform::portal::Appearance;
use nk_text::{FontSet, ParleyBackend, TextStyle};
use nk_wayland::{PopupEvent, PopupId, PopupSide, Surface};
use std::sync::Arc;

/// A popup's semantic IDs start here, far above the dock's own (one per item key), and
/// each popup takes a fresh range: an ID is never given to two nodes in one dock's life.
const FIRST_ID: NodeId = 1 << 40;
const ID_RANGE: NodeId = 1 << 20;

/// The first node ID of the `ordinal`th popup: each one its own range, past the dock's.
pub fn first_id(ordinal: u64) -> NodeId {
    FIRST_ID + (ordinal % (1 << 20)) * ID_RANGE
}

/// How wide a menu may be: at least, and at most. Inside them it is as wide as its widest row.
const WIDTH: (f64, f64) = (160., 420.);

/// Everything a popup is drawn with, loaded on the first one a dock opens.
pub struct Look {
    pub text: ParleyBackend,
    pub exports: Exports,
    /// The interface font at the text scale, with the body's line height: where the shell's
    /// own text starts.
    pub base: TextStyle,
    /// The kit's look in the shell's dark skin: its tokens (the accent, the menus' rows), its
    /// type scale and its panel glass.
    pub window: WindowLook,
    pub appearance: Appearance,
    refresh: AppearanceRefresh,
    /// The interface glyphs, and the pictures the window chooser paints (its windows', its
    /// app's icon).
    pub glyphs: nk::Glyphs,
}

impl Look {
    pub fn load(bus: &zbus::blocking::Connection) -> Result<Self, String> {
        let exports = Exports::load(&Exports::root())?;
        let (refresh, appearance) = AppearanceRefresh::start(bus)?;
        let (base, window) = Self::styles(&exports, &appearance)?;
        Ok(Self {
            text: ParleyBackend::new(Arc::new(FontSet::discover_required()?))?,
            exports,
            base,
            window,
            appearance,
            refresh,
            glyphs: nk::Glyphs::new(
                nk_icons::Icons::new("", &[], &crate::paths::icon_reference())
                    .map_err(|e| format!("no interface icons for the dock's popups: {e}"))?,
            ),
        })
    }

    /// The shell always wears the dark skin (owner's decision); the rest is the portal's.
    fn styles(
        exports: &Exports,
        appearance: &Appearance,
    ) -> Result<(TextStyle, WindowLook), String> {
        let skin = Appearance {
            dark: true,
            ..appearance.clone()
        };
        let mut window = WindowLook::load(exports, &skin)?;
        // The shell's menus draw no rim of their own, and keep no room for one: Hyalo draws
        // the glass's edge, around the pointer too.
        window.tokens.dropdown.menu.border = 0.;
        let line = exports.statics["scss"]["lh-body"]
            .as_str()
            .and_then(|s| s.parse::<f32>().ok())
            .ok_or("tokens: lh-body missing")?;
        let base = nk_platform::styles::font_style(&skin.font, skin.text_scale, line)?;
        Ok((base, window))
    }

    /// Take a validated look when it is ready; true when the look changed.
    pub fn refresh(&mut self) -> bool {
        let Some((appearance, base, window)) = self.refresh.poll(|appearance| {
            let (base, window) = Self::styles(&self.exports, &appearance)?;
            Ok((appearance, base, window))
        }) else {
            return false;
        };
        (self.appearance, self.base, self.window) = (appearance, base, window);
        true
    }

    pub fn text_of(&self, label: &Label) -> String {
        match label {
            Label::Text(t) => t.clone(),
            Label::Key(k) => crate::i18n::text_for(&self.exports, k),
        }
    }

    /// The menus' rows' text (`dropdown.menu`'s font): what the dock's count badges are set
    /// in.
    pub fn menu_text(&self) -> TextStyle {
        let (size, weight) = self.window.tokens.dropdown.menu.font;
        self.window.types.style(size, weight)
    }
}

/// What a popup event came to.
pub enum Outcome {
    None,
    /// It closed without a choice (Escape, a click elsewhere, the compositor).
    Closed,
    /// A row was chosen; `serial` is the input that chose it, when there was one.
    Chosen(Command, Option<u32>),
}

pub struct Popup {
    menu: PopupMenu,
    commands: Commands,
    /// The item it belongs to (None: the dock's own menu), to follow or close with it.
    pub anchor: Option<String>,
}

pub struct Request<'a> {
    pub rows: &'a [Row],
    pub title: &'a str,
    pub anchor: Option<String>,
    /// The item's rectangle (or the pointer's spot) in dock coordinates.
    pub rect: [i32; 4],
    pub side: PopupSide,
    /// The pointer press or key that opened it: the popup's grab.
    pub serial: Option<u32>,
    /// Opened from the keyboard: its first row takes the focus.
    pub keyboard: bool,
    /// Which popup of this dock's life it is (its ID range).
    pub ordinal: u64,
    /// A pointer toward the item (the dock's menus). Without one the popup is the body
    /// alone, its top-left corner at `rect`'s bottom-left (`PopupSide::Below`).
    pub pointer: bool,
    /// `rect`'s right edge is the popup's right edge, not its left (the bar's right side).
    pub align_end: bool,
    /// The span it is kept inside, left to right (`nk::PopoverPlacement::room`).
    pub room: Option<(i32, i32)>,
}

/// Each row's command, by its index (its key is `menu/<index>`).
pub struct Commands(Vec<Command>);

impl Commands {
    /// The command of the row a menu outcome names.
    pub fn outcome(&self, outcome: MenuOutcome) -> Outcome {
        match outcome {
            // Tab is an owner's list's, on a layer; the shell's menus are on popups.
            MenuOutcome::None | MenuOutcome::Tab(_) => Outcome::None,
            MenuOutcome::Closed => Outcome::Closed,
            MenuOutcome::Chosen(key, serial) => key
                .0
                .strip_prefix("menu/")
                .and_then(|i| i.parse::<usize>().ok())
                .and_then(|i| self.0.get(i))
                .map_or(Outcome::None, |c| Outcome::Chosen(c.clone(), serial)),
        }
    }
}

impl Popup {
    pub fn open(w: &mut Surface, look: &mut Look, r: Request) -> Result<Self, String> {
        let rows = r
            .rows
            .iter()
            .enumerate()
            .map(|(i, row)| {
                let key = format!("menu/{i}");
                let label = look.text_of(&row.label);
                match row.mark {
                    Mark::Separator => nk::MenuSeparator::new(key).into(),
                    Mark::Plain => nk::MenuItem::action(key.clone(), label, key)
                        .enabled(row.enabled)
                        .into(),
                    Mark::Check(on) => nk::MenuItem::check(key.clone(), label, key, on)
                        .enabled(row.enabled)
                        .into(),
                    Mark::Radio(on) => nk::MenuItem::radio(key.clone(), label, key, on)
                        .enabled(row.enabled)
                        .into(),
                }
            })
            .collect();
        let menu = PopupMenu::open(
            w,
            r.title,
            rows,
            MenuPlacement {
                anchor: r.rect,
                side: r.side,
                grab: r.serial,
                keyboard: r.keyboard,
                pointer: r.pointer,
                align_end: r.align_end,
                width: WIDTH,
                room: r.room,
            },
            first_id(r.ordinal),
            &look.window,
            &mut look.text,
        )?;
        Ok(Self {
            menu,
            commands: Commands(r.rows.iter().map(|row| row.command.clone()).collect()),
            anchor: r.anchor,
        })
    }

    pub fn id(&self) -> PopupId {
        self.menu
            .id()
            .expect("the shell's menus open on popups of its own surfaces")
    }

    /// Follow its item to a new place (a layout change), at the same size.
    pub fn follow(
        &mut self,
        w: &mut Surface,
        rect: [i32; 4],
        side: PopupSide,
    ) -> Result<(), String> {
        self.menu.follow(w, rect, side)
    }

    pub fn close(self, w: &mut Surface) {
        self.menu.close(w);
    }

    /// The kit's menu and what its rows do, apart: for a surface whose host holds its menu
    /// (`nk::Host::hold_menu`, the bar's).
    pub fn into_parts(self) -> (PopupMenu, Commands) {
        (self.menu, self.commands)
    }

    fn outcome(&self, outcome: MenuOutcome) -> Outcome {
        self.commands.outcome(outcome)
    }

    pub fn event(&mut self, event: PopupEvent) -> Result<Outcome, String> {
        let outcome = self.menu.event(event);
        Ok(self.outcome(outcome))
    }

    /// An assistive technology's request on one of its nodes.
    pub fn request(&mut self, id: NodeId, activate: bool) -> Result<Outcome, String> {
        let outcome = self.menu.request(id, activate);
        Ok(self.outcome(outcome))
    }

    pub fn owns(&self, id: NodeId) -> bool {
        self.menu.owns(id)
    }

    /// Whether a row is still moving (its scroll bar fading, a press): the host keeps
    /// calling `sync` until it is not.
    pub fn animating(&self) -> bool {
        self.menu.animating()
    }

    /// Lay out and draw for the size Hyalo configured, when anything changed. True when a
    /// new frame went out (the semantics follow it).
    pub fn sync(&mut self, w: &mut Surface, look: &mut Look) -> Result<bool, String> {
        self.menu.sync(w, &look.window, &mut look.text)
    }

    /// Its nodes for the dock's tree, at the popup's configured place in dock coordinates:
    /// one provider, no second window (#971).
    pub fn semantics(&mut self, w: &Surface) -> Option<nk_a11y::Tree> {
        self.menu.semantics(w)
    }
}

/// The dock's one popup: a menu, or the window chooser.
pub enum Overlay {
    Menu(Box<Popup>),
    Chooser(Box<crate::chooser::Chooser>),
}

macro_rules! each {
    ($self:expr, $p:ident => $e:expr) => {
        match $self {
            Overlay::Menu($p) => $e,
            Overlay::Chooser($p) => $e,
        }
    };
}

impl Overlay {
    pub fn id(&self) -> PopupId {
        match self {
            Overlay::Menu(p) => p.id(),
            Overlay::Chooser(p) => p.id(),
        }
    }
    pub fn anchor(&self) -> Option<&String> {
        each!(self, p => p.anchor.as_ref())
    }
    pub fn follow(
        &mut self,
        w: &mut Surface,
        rect: [i32; 4],
        side: PopupSide,
    ) -> Result<(), String> {
        each!(self, p => p.follow(w, rect, side))
    }
    pub fn close(self, w: &mut Surface) {
        each!(self, p => p.close(w))
    }
    pub fn event(&mut self, event: PopupEvent) -> Result<Outcome, String> {
        match self {
            Overlay::Menu(p) => p.event(event),
            Overlay::Chooser(p) => p.event(event),
        }
    }
    pub fn request(&mut self, id: NodeId, activate: bool) -> Result<Outcome, String> {
        each!(self, p => p.request(id, activate))
    }
    pub fn owns(&self, id: NodeId) -> bool {
        each!(self, p => p.owns(id))
    }
    /// Something in it still moving (a menu's scroll bar fading, a press).
    pub fn animating(&self) -> bool {
        match self {
            Overlay::Menu(p) => p.animating(),
            Overlay::Chooser(p) => p.animating(),
        }
    }
    pub fn sync(&mut self, w: &mut Surface, look: &mut Look) -> Result<bool, String> {
        each!(self, p => p.sync(w, look))
    }
    pub fn semantics(&mut self, w: &Surface) -> Option<nk_a11y::Tree> {
        each!(self, p => p.semantics(w))
    }
}
