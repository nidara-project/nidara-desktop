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

/// A menu of rows open on a host (`nk::Host::hold`): the kit's menu is the host's, this is
/// what its rows do and the item it belongs to.
pub struct Popup {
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
    /// Opens the kit's menu of `r.rows`, for the surface's host to hold.
    pub fn open(w: &mut Surface, look: &mut Look, r: Request) -> Result<(Self, PopupMenu), String> {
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
        Ok((
            Self {
                commands: Commands(r.rows.iter().map(|row| row.command.clone()).collect()),
                anchor: r.anchor,
            },
            menu,
        ))
    }

    /// What a menu outcome comes to.
    pub fn outcome(&self, outcome: MenuOutcome) -> Outcome {
        self.commands.outcome(outcome)
    }
}

/// The menu a host holds, if that is what it holds.
pub fn held_menu(host: &mut nk::Host) -> Option<&mut PopupMenu> {
    match host.held_mut()? {
        nk::Held::Menu(m) => Some(m),
        nk::Held::Popover(_) => None,
    }
}

/// The popover a host holds, if that is what it holds.
pub fn held_popover(host: &mut nk::Host) -> Option<&mut nk::Popover> {
    match host.held_mut()? {
        nk::Held::Popover(p) => Some(p),
        nk::Held::Menu(_) => None,
    }
}

/// The dock's one popup, held by its host: a menu, or the window chooser. Each method
/// reaches the kit's widget through the host; with none held it does nothing.
pub enum Overlay {
    Menu(Box<Popup>),
    Chooser(Box<crate::chooser::Chooser>),
}

impl Overlay {
    pub fn id(&self, host: &nk::Host) -> Option<PopupId> {
        match host.held()? {
            nk::Held::Menu(m) => m.id(),
            nk::Held::Popover(p) => Some(p.id()),
        }
    }
    pub fn anchor(&self) -> Option<&String> {
        match self {
            Overlay::Menu(p) => p.anchor.as_ref(),
            Overlay::Chooser(c) => c.anchor.as_ref(),
        }
    }
    pub fn follow(
        &mut self,
        host: &mut nk::Host,
        w: &mut Surface,
        rect: [i32; 4],
        side: PopupSide,
    ) -> Result<(), String> {
        match self {
            Overlay::Menu(_) => held_menu(host).map_or(Ok(()), |m| m.follow(w, rect, side)),
            Overlay::Chooser(c) => {
                held_popover(host).map_or(Ok(()), |p| c.follow(p, w, rect, side))
            }
        }
    }
    pub fn close(self, host: &mut nk::Host, w: &mut Surface) {
        host.close_held(w);
    }
    pub fn event(&mut self, host: &mut nk::Host, event: PopupEvent) -> Result<Outcome, String> {
        Ok(match self {
            Overlay::Menu(p) => {
                held_menu(host).map_or(Outcome::None, |m| p.outcome(m.event(event)))
            }
            Overlay::Chooser(c) => held_popover(host).map_or(Outcome::None, |p| c.event(p, event)),
        })
    }
    pub fn request(
        &mut self,
        host: &mut nk::Host,
        id: NodeId,
        activate: bool,
    ) -> Result<Outcome, String> {
        Ok(match self {
            Overlay::Menu(p) => {
                held_menu(host).map_or(Outcome::None, |m| p.outcome(m.request(id, activate)))
            }
            Overlay::Chooser(c) => {
                held_popover(host).map_or(Outcome::None, |p| c.request(p, id, activate))
            }
        })
    }
    pub fn owns(&self, host: &nk::Host, id: NodeId) -> bool {
        match host.held() {
            Some(nk::Held::Menu(m)) => m.owns(id),
            Some(nk::Held::Popover(p)) => p.owns(id),
            None => false,
        }
    }
    /// Something in it still moving (a menu's scroll bar fading, a press).
    pub fn animating(&self, host: &nk::Host) -> bool {
        host.held().is_some_and(nk::Held::animating)
    }
    pub fn sync(
        &mut self,
        host: &mut nk::Host,
        w: &mut Surface,
        look: &mut Look,
    ) -> Result<bool, String> {
        match self {
            Overlay::Menu(_) => {
                held_menu(host).map_or(Ok(false), |m| m.sync(w, &look.window, &mut look.text))
            }
            Overlay::Chooser(c) => held_popover(host).map_or(Ok(false), |p| c.sync(p, w, look)),
        }
    }
    pub fn semantics(&mut self, host: &mut nk::Host, w: &Surface) -> Option<nk_a11y::Tree> {
        match host.held_mut()? {
            nk::Held::Menu(m) => m.semantics(w),
            nk::Held::Popover(p) => p.semantics(w),
        }
    }
}
