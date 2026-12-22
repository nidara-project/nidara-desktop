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
struct Nowhere;
impl Transport for Nowhere {
    fn copy(&mut self, _: String) -> Result<()> {
        Ok(())
    }
    fn paste(&mut self) -> Result<u64> {
        Ok(0)
    }
    fn text_input(&mut self, _: TextInput) {}
    fn open_uri(&mut self, _: String) -> Result<()> {
        Ok(())
    }
}

/// How much of a page is drawn to compare it, in pixels down.
const DRAWN: u16 = 3000;

/// What a page was tried on, and what broke a rule.
#[derive(Debug, Default)]
pub struct Findings {
    pub clicked: usize,
    pub tabbed: usize,
    pub broken: Vec<String>,
}

struct Page<'a> {
    host: Host,
    id: crate::host_view::ViewId,
    tree: &'a Node,
    bounds: crate::Rect,
    text: &'a mut dyn nk_text::TextBackend,
}
impl Page<'_> {
    fn state(&mut self) -> &mut ViewState {
        self.host.view_mut(self.id).state_mut()
    }
    /// What a surface does after an input: the components' requests, then the page again.
    fn settle(&mut self) {
        for _ in 0..4 {
            let again = self.host.dispatch_with(&mut Nowhere).rebuild;
            self.host
                .view_mut(self.id)
                .show(self.tree, self.bounds, 1., self.text);
            if !again {
                break;
            }
        }
    }
    fn click(&mut self, at: (f64, f64)) {
        let now = Instant::now();
        self.host.focus(Some(self.id));
        self.host.press(at, now);
        self.settle();
        self.host.release(now);
        self.settle();
    }
    fn key(&mut self, key: KeyInput) {
        self.host.key(key);
        self.settle();
    }
    /// The page's pixels, with what the compositor would draw on its glass.
    fn drawn(&mut self) -> Vec<u8> {
        let mut canvas = nk_render::Canvas::new(self.bounds[2] as u16, DRAWN, 1.);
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
        let rest = page.drawn();
        page.state().request(&key, false);
        if page.drawn() == rest {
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
