// SPDX-License-Identifier: LGPL-3.0-or-later
//! Window-local command menus. The host owns the popup and reader subtree.
use super::*;
use crate::{
    Held, MenuOutcome, MenuPlacement, PopupMenu,
    view::{Kind, RegionRole, Role},
};
use nk_wayland::PopupSide;

#[derive(Clone, Debug, PartialEq)]
struct Heading {
    key: Key,
    label: String,
    mnemonic: Option<char>,
    rows: Vec<Node>,
}

impl Heading {
    fn command(&self, key: &Key) -> Option<Activated> {
        let row = self.rows.iter().find(|row| row.key == *key)?;
        let Kind::Control(c) = &row.kind else {
            return None;
        };
        (c.enabled && matches!(c.part.as_deref(), Some(crate::Part::MenuRow(_)))).then(|| {
            Activated {
                key: key.clone(),
                action: c.action.clone(),
                value: None,
            }
        })
    }
}

/// A window's command bar. Install it with [Window::set_menu_bar] or
/// [crate::WindowModel::menu_bar]. The name is announced by screen readers.
#[derive(Clone, Debug, PartialEq)]
pub struct PopoverMenuBar {
    name: String,
    menus: Vec<Heading>,
}

impl PopoverMenuBar {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            menus: Vec::new(),
        }
    }

    /// Add a heading with MenuItem commands and MenuSeparator rows. Mark an
    /// Alt mnemonic with an underscore, or double it for a literal underscore.
    #[must_use]
    pub fn menu(mut self, key: impl Into<Key>, title: &str, rows: Vec<Node>) -> Self {
        let mut label = String::new();
        let mut mnemonic = None;
        let mut chars = title.chars().peekable();
        while let Some(c) = chars.next() {
            if c == '_'
                && let Some(&next) = chars.peek()
            {
                if next == '_' {
                    chars.next();
                } else if mnemonic.is_none() {
                    mnemonic = Some(next.to_ascii_lowercase());
                    continue;
                }
            }
            label.push(c);
        }
        if !rows.is_empty() {
            self.menus.push(Heading {
                key: key.into(),
                label,
                mnemonic,
                rows,
            });
        }
        self
    }

    fn index(&self, key: &Key) -> Option<usize> {
        self.menus.iter().position(|m| &m.key == key)
    }

    fn step(&self, at: usize, back: bool) -> usize {
        let n = self.menus.len();
        (at + if back { n - 1 } else { 1 }) % n
    }

    fn node(&self, look: &WindowStyle, active: Option<usize>) -> Node {
        let style = look.types.style(Type::Body, Weight::Regular);
        let headings = self
            .menus
            .iter()
            .enumerate()
            .map(|(i, m)| {
                Node::button(m.key.clone(), m.label.clone(), "frame/menu", style.clone())
                    .role(Role::Menu)
                    .marked(active == Some(i))
            })
            .collect();
        Node::row("frame/menu-bar", headings)
            .align(crate::Align::Start)
            .gap(Space::S1)
            .wrap(Space::S1)
            .padding(crate::Padding::symmetric(Space::S1, Space::S3))
            .region(RegionRole::MenuBar, self.name.clone())
    }
}

#[derive(Default)]
pub(super) struct BarState {
    model: Option<PopoverMenuBar>,
    wanted: Option<usize>,
    open: Option<usize>,
    restore: Option<(ViewId, crate::state::FocusLease)>,
    next_id: u64,
}

impl BarState {
    pub(super) fn node(&self, look: &WindowStyle) -> Option<Node> {
        self.model.as_ref().map(|bar| bar.node(look, self.open))
    }
    fn index(&self, key: &Key) -> Option<usize> {
        self.model.as_ref()?.index(key)
    }
}

impl Window {
    /// Replace or remove the bar below the title band. A changed model retires
    /// the old popup before another command can be dispatched.
    pub fn set_menu_bar(&mut self, bar: Option<PopoverMenuBar>) {
        let bar = bar.filter(|b| !b.menus.is_empty());
        if self.bar.model != bar {
            self.bar.model = bar;
            self.bar.wanted = None;
            self.lay(Instant::now());
        }
    }

    pub(super) fn heading_action(&mut self, action: &Activated) -> bool {
        if action.action != "frame/menu" {
            return false;
        }
        let Some(i) = self.bar.index(&action.key) else {
            return false;
        };
        self.bar.wanted = (self.bar.open != Some(i)).then_some(i);
        true
    }

    fn bar_outcome(&mut self, outcome: MenuOutcome, out: &mut Vec<Activated>) {
        match outcome {
            MenuOutcome::Chosen(key, _) => {
                if let Some(i) = self.bar.wanted.take()
                    && self.bar.open == Some(i)
                    && let Some(action) = self
                        .bar
                        .model
                        .as_ref()
                        .and_then(|b| b.menus.get(i))
                        .and_then(|m| m.command(&key))
                {
                    out.push(action);
                }
            }
            MenuOutcome::Closed | MenuOutcome::Tab(_) => self.bar.wanted = None,
            MenuOutcome::None => {}
        }
        self.changed = true;
    }

    pub(super) fn bar_reader(&mut self, id: u64, activate: bool, out: &mut Vec<Activated>) -> bool {
        if let Some(Held::Menu(menu)) = self.views.held_mut()
            && menu.owns(id)
        {
            let outcome = menu.request(id, activate);
            self.bar_outcome(outcome, out);
            return true;
        }
        false
    }

    pub(super) fn bar_event(&mut self, event: &Event, out: &mut Vec<Activated>) -> bool {
        let Some(bar) = &self.bar.model else {
            return false;
        };
        let open = self.bar.open;
        let focused = page_ref!(self).focus().and_then(|key| bar.index(key));
        let key = match event {
            Event::Key(k) => Some(k),
            Event::PopupOverlay {
                event: PopupEvent::Key(k),
                ..
            } if open.is_some() => Some(k),
            _ => None,
        };
        if let Some(key) = key {
            let at = open.or(focused);
            let target = match key.sym {
                0xffc7 if !key.ctrl && !key.alt && !key.shift => Some(open.is_none().then_some(0)),
                0xff51 | 0xff53 if at.is_some() => Some(at.map(|i| bar.step(i, key.sym == 0xff51))),
                0xff54 | 0xff52 if open.is_none() && focused.is_some() => Some(focused),
                0xff09 | 0xfe20 if open.is_some() => {
                    self.bar.restore = None;
                    if let Some(a) = page!(self).key(if key.shift || key.sym == 0xfe20 {
                        KeyInput::ShiftTab
                    } else {
                        KeyInput::Tab
                    }) {
                        self.route(a, out);
                    }
                    self.bar.wanted = None;
                    return true;
                }
                _ if key.alt && !key.ctrl => char::from_u32(key.sym)
                    .and_then(|c| {
                        bar.menus
                            .iter()
                            .position(|m| m.mnemonic == Some(c.to_ascii_lowercase()))
                    })
                    .map(Some),
                _ => None,
            };
            if let Some(target) = target {
                self.keys = true;
                self.bar.wanted = target;
                return true;
            }
        }
        if open.is_none() {
            return false;
        }
        match event {
            Event::Motion(x, y) => {
                self.pointer = Some((*x, *y));
                if let Some(i) = bar.menus.iter().position(|m| {
                    page_ref!(self)
                        .rect(&m.key)
                        .is_some_and(|[l, t, w, h]| *x >= l && *x < l + w && *y >= t && *y < t + h)
                }) {
                    self.keys = false;
                    self.bar.wanted = Some(i);
                }
                true
            }
            Event::Focus(false) | Event::Configure | Event::PreferredScale(_) => {
                self.bar.wanted = None;
                false
            }
            Event::PopupOverlay { id, event } => {
                let Some(Held::Menu(menu)) = self.views.held_mut() else {
                    return false;
                };
                if menu.id() != Some(*id) {
                    return false;
                }
                let outcome = menu.event(event.clone());
                self.bar_outcome(outcome, out);
                true
            }
            _ => false,
        }
    }

    fn restore_after_menu(&mut self) {
        if let Some((id, lease)) = self.bar.restore.take()
            && self.views.view_mut(id).state_mut().restore_focus(&lease)
        {
            self.views.focus(Some(id));
        }
    }

    fn retire_heading(&mut self, window: &mut Surface) {
        if let Some(Held::Menu(menu)) = self.views.held() {
            self.bar.next_id = menu.next_reader_id();
        }
        self.views.close_held(window);
        self.bar.open = None;
    }

    fn open_heading(&mut self, window: &mut Surface, i: usize) -> Result<()> {
        self.close_menu(window);
        self.close_popover(window);
        let m = self
            .bar
            .model
            .as_ref()
            .and_then(|b| b.menus.get(i))
            .ok_or("menu heading removed")?;
        let anchor = page_ref!(self)
            .rect(&m.key)
            .ok_or("menu heading is not visible")?;
        let menu = PopupMenu::open(
            window,
            m.label.clone(),
            m.rows.clone(),
            MenuPlacement {
                anchor: anchor.map(|v| v.round() as i32),
                side: PopupSide::Below,
                grab: None,
                keyboard: self.keys,
                pointer: false,
                align_end: false,
                width: (160., 420.),
                room: None,
            },
            self.bar.next_id.max(4_000_000),
            &self.look,
            self.text.as_mut(),
        )?;
        if let Some(id) = menu.id() {
            window.track_menu_headings(id);
        }
        self.views.hold_for(
            window,
            Held::Menu(menu),
            self.page_view,
            m.key.clone(),
            false,
        );
        self.views.focus(Some(self.page_view));
        page!(self).request(&m.key, false);
        if !self.keys {
            page!(self).hide_ring();
        }
        self.bar.open = Some(i);
        Ok(())
    }

    pub(super) fn sync_bar(&mut self, window: &mut Surface) {
        if self.menu_request.is_some() || self.popover_request.is_some() {
            self.bar.wanted = None;
        }
        if self.bar.wanted != self.bar.open {
            if self.bar.open.is_none() {
                self.bar.restore = self.views.focused().and_then(|id| {
                    let state = self.views.view(id).state();
                    Some((id, state.focus_lease(state.focus()?)?))
                });
            } else {
                self.retire_heading(window);
            }
            if let Some(i) = self.bar.wanted
                && let Err(e) = self.open_heading(window, i)
            {
                crate::diagnostics::warning(format!("open menu bar: {e}"));
                self.bar.wanted = None;
            }
            if self.bar.open.is_none() {
                self.restore_after_menu();
            }
            self.lay(Instant::now());
        }
        if let Some(Held::Menu(menu)) = self.views.held_mut() {
            match menu.sync(window, &self.look, self.text.as_mut()) {
                Ok(changed) => self.changed |= changed,
                Err(error) => {
                    crate::diagnostics::warning(format!("paint menu bar: {error}"));
                    self.bar.wanted = None;
                    self.retire_heading(window);
                    self.restore_after_menu();
                    self.lay(Instant::now());
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{MenuItem, MenuSeparator};

    #[test]
    fn headings_wrap_skip_empty_groups_and_escape_literal_underscores() {
        let bar = PopoverMenuBar::new("Commands")
            .menu("empty", "_Empty", vec![])
            .menu(
                "file",
                "_File",
                vec![MenuItem::action("new", "New", "new").into()],
            )
            .menu(
                "tools",
                "My__tools _T",
                vec![MenuItem::action("look", "Look", "look").into()],
            );
        assert_eq!(bar.menus.len(), 2);
        assert_eq!(bar.menus[0].mnemonic, Some('f'));
        assert_eq!(bar.menus[1].label, "My_tools T");
        assert_eq!(bar.menus[1].mnemonic, Some('t'));
        assert_eq!(bar.step(0, true), 1);
        assert_eq!(bar.step(1, false), 0);
    }

    #[test]
    fn only_a_current_enabled_command_can_be_dispatched_by_key() {
        let bar = PopoverMenuBar::new("Commands").menu(
            "file",
            "File",
            vec![
                MenuItem::action("save", "Save", "save")
                    .enabled(false)
                    .into(),
                MenuSeparator::new("line").into(),
                MenuItem::check("mark", "Mark", "toggle", true).into(),
            ],
        );
        let menu = &bar.menus[0];
        for key in ["removed", "save", "line"] {
            assert!(menu.command(&key.into()).is_none());
        }
        let action = menu.command(&"mark".into()).unwrap();
        assert_eq!(action.action, "toggle");
        assert_eq!(action.key, Key::from("mark"));
    }
}
