// SPDX-License-Identifier: LGPL-3.0-or-later
//! The rules of behaviour every control keeps, tried on a whole page (VIEW.md §13.4): each
//! control of a tree is clicked, reached with Tab and pressed with Enter as its host would do
//! it, and what breaks a rule is said. The gallery's and the applications' tests run it.
use crate::host_view::requests::Transport;
use crate::host_view::{Host, HostView, Takes};
use crate::{Key, KeyInput, Node, Tokens, TypeScale, ViewState};
use nk_wayland::{Result, TextInput};
use std::collections::BTreeSet;
use std::time::Instant;

/// A surface with no desktop behind it: nothing leaves the page.
#[derive(Default)]
pub(crate) struct Nowhere {
    pub(crate) opened: bool,
}
impl Transport for Nowhere {
    fn copy(&mut self, _: String) -> Result<()> {
        Ok(())
    }
    fn paste(&mut self) -> Result<u64> {
        Ok(0)
    }
    fn text_input(&mut self, _: TextInput) {}
    fn open_uri(&mut self, _: String) -> Result<()> {
        self.opened = true;
        Ok(())
    }
}

/// How far around a control the page is drawn to compare it.
const AROUND: f64 = 8.;

/// What a page was tried on, and what broke a rule.
#[derive(Debug, Default)]
pub struct Findings {
    pub clicked: usize,
    pub tabbed: usize,
    pub broken: Vec<String>,
}

/// A control as the pointer rules try it.
pub(crate) struct Tried {
    pub key: Key,
    pub rect: crate::Rect,
    pub at: (f64, f64),
    pub enabled: bool,
    /// A click 12 pixels off its middle, any way, still finds a control.
    pub roomy: bool,
    /// It can be pressed, and what it does on: the press or the release.
    pub presses: bool,
    pub on_press: bool,
    /// It already is what a click would make it.
    pub selected: bool,
    /// Where it shows its states: its focus outline, a checkbox's mark.
    pub shows: crate::Rect,
}

struct Page<'a> {
    host: Host,
    id: crate::host_view::ViewId,
    tree: &'a Node,
    bounds: crate::Rect,
    text: &'a mut dyn nk_text::TextBackend,
}
impl<'a> Page<'a> {
    fn open(
        tree: &'a Node,
        width: f64,
        tokens: &Tokens,
        types: &TypeScale,
        text: &'a mut dyn nk_text::TextBackend,
    ) -> Self {
        let mut host = Host::default();
        let mut view = HostView::new(4096);
        view.set_style(tokens.clone(), types.clone(), true);
        let id = host.add(view, Takes::Bounds);
        let mut page = Page {
            host,
            id,
            tree,
            // Tall enough that nothing is scrolled out.
            bounds: [0., 0., width, 12_000.],
            text,
        };
        page.host.show(id, true);
        page.settle();
        page
    }
    fn state(&mut self) -> &mut ViewState {
        self.host.view_mut(self.id).state_mut()
    }
    /// What a surface does after an input: the components' requests, then the page again.
    /// True when a control told the application something.
    fn settle(&mut self) -> bool {
        let mut told = false;
        for _ in 0..4 {
            let mut io = Nowhere::default();
            let turn = self.host.dispatch_with(&mut io);
            told |= turn.changed || io.opened;
            told |= !turn.activated.is_empty() || !turn.overlays.is_empty();
            let again = turn.rebuild;
            self.host
                .view_mut(self.id)
                .show(self.tree, self.bounds, 1., self.text);
            if !again {
                break;
            }
        }
        told
    }
    fn press(&mut self, at: (f64, f64)) -> bool {
        let told = self.host.press(at, Instant::now());
        self.settle() | told.is_some_and(|(_, a)| a.is_some())
    }
    fn release(&mut self) -> bool {
        let told = self.host.release(Instant::now());
        self.settle() | told.is_some_and(|(_, a)| a.is_some())
    }
    fn click(&mut self, at: (f64, f64)) {
        self.host.focus(Some(self.id));
        self.press(at);
        self.release();
    }
    fn key(&mut self, key: KeyInput) {
        self.host.key(key);
        self.settle();
    }
    /// The page's pixels, with what the compositor would draw on its glass.
    fn drawn(&mut self, r: crate::Rect) -> Vec<u8> {
        let (w, h) = (r[2] + 2. * AROUND, r[3] + 2. * AROUND);
        let origin = (r[0] - AROUND, r[1] - AROUND);
        let mut canvas =
            nk_render::Canvas::at(w.ceil().max(1.) as u16, h.ceil().max(1.) as u16, 1., origin);
        self.host
            .view_mut(self.id)
            .paint(&mut canvas, &mut |_, _| None, false)
            .expect("the page paints");
        canvas.finish()
    }
    fn start(&mut self) {
        self.state().blur();
        self.host.leave();
        self.host.focus(Some(self.id));
        self.settle();
    }
}

/// Tries the focus rules on every control of `tree`, `width` wide:
/// - a click never leaves the ring showing, wherever the focus goes and whatever showed before;
/// - Tab reaches every control that takes keys, and the ring shows on each;
/// - Enter keeps it showing.
pub fn focus(
    tree: &Node,
    width: f64,
    tokens: &Tokens,
    types: &TypeScale,
    text: &mut dyn nk_text::TextBackend,
) -> Findings {
    let mut page = Page::open(tree, width, tokens, types, text);
    let mut out = Findings::default();

    let targets = page.state().audit_targets();
    for (key, at) in &targets {
        for keyboard in [false, true] {
            page.start();
            if keyboard {
                page.key(KeyInput::Tab);
            }
            page.click(*at);
            if page.state().focus_visible() {
                let on = page.state().focus().map(|k| k.0.clone());
                out.broken.push(format!(
                    "a click on {} shows the focus ring on {}{}",
                    key.0,
                    on.unwrap_or_default(),
                    if keyboard { " (after Tab)" } else { "" }
                ));
            }
        }
        out.clicked += 1;
    }

    page.start();
    let mut reached: BTreeSet<Key> = BTreeSet::new();
    let mut unmarked = vec![];
    loop {
        page.key(KeyInput::Tab);
        let Some(key) = page.state().focus().cloned() else {
            break;
        };
        if !reached.insert(key.clone()) {
            break;
        }
        if !page.state().focus_visible() {
            out.broken.push(format!("Tab hides the ring on {}", key.0));
        } else if !page.state().audit_ring(&key) {
            unmarked.push(key);
        }
    }
    out.tabbed = reached.len();
    for key in page.state().audit_stops() {
        if !reached.contains(&key) {
            out.broken.push(format!("Tab never reaches {}", key.0));
        }
    }
    // A row of a menu has no ring: the keyboard fills it, as the pointer does.
    for key in unmarked {
        page.start();
        let at = page.state().rect(&key).unwrap_or_default();
        let rest = page.drawn(at);
        page.state().request(&key, false);
        if page.drawn(at) == rest {
            out.broken
                .push(format!("nothing shows the keyboard on {}", key.0));
        }
    }
    for key in &reached {
        page.start();
        page.state().request(key, false);
        page.key(KeyInput::Activate);
        if page.state().focus().is_some() && !page.state().focus_visible() {
            out.broken
                .push(format!("Enter on {} hides the focus ring", key.0));
        }
    }
    out
}

/// Whether a person would see the change from `a` to `b`: a tone that only shows at an edge,
/// under an opaque fill, is no answer.
fn seen(a: &[u8], b: &[u8]) -> bool {
    let moved: u64 = a
        .iter()
        .zip(b)
        .map(|(a, b)| u64::from(a.abs_diff(*b)))
        .sum();
    moved as f64 / a.len().max(1) as f64 >= 0.5
}

/// Tries the pointer rules on every control of `tree`, `width` wide:
/// - what can be pressed changes under the pointer, and again while held;
/// - release over it acts; leaving first does nothing, and leaves it as it was;
/// - a disabled control answers neither the pointer nor Tab;
/// - every control takes a click over at least 24 by 24 pixels.
pub fn pointer(
    tree: &Node,
    width: f64,
    tokens: &Tokens,
    types: &TypeScale,
    text: &mut dyn nk_text::TextBackend,
) -> Findings {
    const AWAY: (f64, f64) = (-50., -50.);
    let mut page = Page::open(tree, width, tokens, types, text);
    let mut out = Findings::default();
    for mut c in page.state().audit_controls() {
        out.clicked += 1;
        if !c.enabled && c.rect[2] > 100. {
            // A disabled list still scrolls: its bar, at the trailing edge, may show.
            c.rect[2] -= f64::from(tokens.scrollbar.lane) + AROUND;
        }
        let mut say = |what: &str| out.broken.push(format!("{} {what}", c.key.0));
        page.start();
        let rest = page.drawn(c.rect);
        let unlit = page.drawn(c.shows);
        page.host.motion(c.at);
        let hover = page.drawn(c.rect);
        // What answers is the mark, where it is less than all of the control.
        let lit = page.drawn(c.shows);
        if !c.enabled {
            if hover != rest {
                say("is disabled and changes under the pointer");
            }
            page.press(c.at);
            if page.drawn(c.rect) != rest {
                say("is disabled and shows the press");
            }
            if page.release() {
                say("is disabled and acts on a click");
            }
            continue;
        }
        if !c.roomy {
            say("takes a click over less than 24 by 24 pixels");
        }
        if !c.presses {
            continue;
        }
        if !seen(&unlit, &lit) && !c.selected {
            say("shows no hover");
        }
        let acted = page.press(c.at);
        if c.on_press {
            if !acted && !c.selected {
                say("does not act on the press");
            }
            page.release();
            continue;
        }
        if acted {
            say("acts before the release");
        }
        if !seen(&lit, &page.drawn(c.shows)) && !c.selected {
            say("does not show the press");
        }
        page.host.motion(AWAY);
        if page.release() {
            say("acts though the pointer left it first");
        }
        page.start();
        if page.drawn(c.rect) != rest {
            say("does not go back to rest");
        }
        page.start();
        if !(page.press(c.at) | page.release()) && !c.selected {
            say("does nothing when clicked");
        }
    }
    out
}
