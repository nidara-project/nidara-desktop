// SPDX-License-Identifier: GPL-3.0-or-later
//! The window chooser (APPLICATIONS1-DOCK.md §8): a primary click on an app with two or
//! more visible windows shows them, each as its picture with its title, in the kit's popover
//! (`nk::Popover`) pointing at the app, holding the kit's chooser (`nk::assemblies::WindowChooser`,
//! VIEW.md §31). One is chosen with the pointer, the arrows and Enter, or a screen reader;
//! Escape or a click elsewhere closes it. Only visible windows are offered: minimized ones
//! keep their own slots.
//!
//! Pictures are taken once, when it opens, and stay still (owner, 2026-11-19): refreshed
//! every 500 ms, a video played in jerks, and a preview that jumps looks broken. Live
//! pictures belong to Hyalo drawing the real windows, not to captures. A window with no
//! picture shows its app's icon, never an older frame.
use crate::popup::{Look, Outcome};
use nk::{Popover, PopoverOutcome, PopoverPlacement, Value};
use nk_a11y::{NodeId, Tree};
use nk_render::Raster;
use nk_wayland::{PopupEvent, PopupId, PopupSide, Surface};
use std::collections::HashMap;
use std::sync::Arc;

/// What a chosen window reports from the kit's chooser.
const ACTION: &str = "window";
/// The app's icon's picture identifier.
const ICON: &str = "app-icon";

#[derive(Clone, Debug, PartialEq)]
pub struct Candidate {
    pub window: u64,
    pub title: String,
}

pub struct Chooser {
    popover: Popover,
    pub anchor: Option<String>,
    rect: [i32; 4],
    side: PopupSide,
    app: String,
    candidates: Vec<Candidate>,
    /// Pictures by window, and the capture each one is waiting for.
    pictures: HashMap<u64, Arc<Raster>>,
    pub captures: HashMap<nk_wayland::CaptureId, u64>,
    icon: Option<Arc<Raster>>,
}

pub struct Request {
    pub app: String,
    pub icon: Option<Arc<Raster>>,
    pub candidates: Vec<Candidate>,
    pub anchor: String,
    pub rect: [i32; 4],
    pub side: PopupSide,
    pub serial: Option<u32>,
    pub keyboard: bool,
    pub first_id: NodeId,
}

fn picture_id(window: u64) -> String {
    format!("window/{window:x}")
}

/// The kit's chooser over the candidates, with the pictures there are so far.
fn content(
    app: &str,
    candidates: &[Candidate],
    pictures: &HashMap<u64, Arc<Raster>>,
    icon: bool,
) -> nk::Node {
    let windows = candidates
        .iter()
        .map(|c| {
            // A window without a title is named by the app: the kit's.
            nk::assemblies::WindowEntry::new(
                c.title.clone(),
                pictures
                    .contains_key(&c.window)
                    .then(|| picture_id(c.window)),
            )
        })
        .collect();
    nk::assemblies::WindowChooser::new(
        "chooser",
        app,
        ACTION,
        windows,
        icon.then(|| ICON.to_owned()),
    )
    .into()
}

impl Chooser {
    pub fn open(w: &mut Surface, look: &mut Look, r: Request) -> Result<Self, String> {
        let content = content(&r.app, &r.candidates, &HashMap::new(), r.icon.is_some());
        let popover = Popover::open(
            w,
            r.app.clone(),
            content,
            PopoverPlacement {
                anchor: r.rect,
                side: r.side,
                grab: r.serial,
                pointer: true,
                align_end: false,
                // As wide as its row of windows, past an ordinary popover's most.
                widest: Some(nk::assemblies::WindowChooser::width(
                    &look.window.tokens,
                    r.candidates.len(),
                )),
                room: None,
            },
            r.keyboard,
            r.first_id,
            &look.window,
            &mut look.text,
        )
        .map_err(|e| e.to_string())?;
        let mut c = Self {
            popover,
            anchor: Some(r.anchor),
            rect: r.rect,
            side: r.side,
            app: r.app,
            candidates: r.candidates,
            pictures: HashMap::new(),
            captures: HashMap::new(),
            icon: r.icon,
        };
        c.capture(w);
        Ok(c)
    }

    pub fn id(&self) -> PopupId {
        self.popover.id()
    }

    pub fn animating(&self) -> bool {
        self.popover.animating()
    }

    fn content(&self) -> nk::Node {
        content(
            &self.app,
            &self.candidates,
            &self.pictures,
            self.icon.is_some(),
        )
    }

    /// The pictures the popover paints: each window's, and the app's icon.
    fn pictures(&self) -> HashMap<String, Arc<Raster>> {
        let mut all: HashMap<String, Arc<Raster>> = self
            .pictures
            .iter()
            .map(|(w, p)| (picture_id(*w), p.clone()))
            .collect();
        if let Some(icon) = &self.icon {
            all.insert(ICON.to_owned(), icon.clone());
        }
        all
    }

    /// Ask for every candidate's picture that is not already on its way.
    pub fn capture(&mut self, w: &mut Surface) {
        for c in &self.candidates {
            if self.captures.values().any(|w| *w == c.window) {
                continue;
            }
            match w.capture_window(
                &format!("{:x}", c.window),
                (crate::dock::THUMB_SIDE, crate::dock::THUMB_SIDE),
            ) {
                Ok(id) => {
                    self.captures.insert(id, c.window);
                }
                Err(e) => {
                    eprintln!("nidara-shell: no picture of window {:x}: {e:?}", c.window);
                    self.pictures.remove(&c.window);
                }
            }
        }
    }

    /// A capture's answer: true when it was this chooser's.
    pub fn captured(&mut self, id: nk_wayland::CaptureId, picture: Option<Raster>) -> bool {
        let Some(window) = self.captures.remove(&id) else {
            return false;
        };
        match picture {
            Some(p) => {
                self.pictures.insert(window, Arc::new(p));
            }
            // A failed frame shows the icon and title, never the previous picture.
            None => {
                self.pictures.remove(&window);
            }
        }
        true
    }

    /// The windows changed: drop the ones that went; with fewer than two left it closes.
    pub fn retain(&mut self, live: &[u64]) -> bool {
        self.candidates.retain(|c| live.contains(&c.window));
        self.pictures.retain(|w, _| live.contains(w));
        self.candidates.len() >= 2
    }

    pub fn follow(
        &mut self,
        w: &mut Surface,
        rect: [i32; 4],
        side: PopupSide,
    ) -> Result<(), String> {
        if rect == self.rect && side == self.side {
            return Ok(());
        }
        (self.rect, self.side) = (rect, side);
        self.popover
            .follow(w, rect, side)
            .map_err(|e| e.to_string())
    }

    pub fn close(self, w: &mut Surface) {
        self.popover.close(w);
    }

    /// What the kit's chooser reported: window `n` chosen focuses it.
    fn outcome(&self, outcome: PopoverOutcome) -> Outcome {
        match outcome {
            PopoverOutcome::None => Outcome::None,
            PopoverOutcome::Closed => Outcome::Closed,
            PopoverOutcome::Activated(a) => match (a.action.as_str(), a.value) {
                (ACTION, Some(Value::Index(n))) => {
                    self.candidates.get(n).map_or(Outcome::None, |c| {
                        Outcome::Chosen(
                            crate::menu::Command::Window {
                                verb: "focus-window",
                                id: c.window,
                            },
                            None,
                        )
                    })
                }
                _ => Outcome::None,
            },
        }
    }

    pub fn event(&mut self, event: PopupEvent) -> Result<Outcome, String> {
        let outcome = self.popover.event(event);
        Ok(self.outcome(outcome))
    }

    pub fn owns(&self, id: NodeId) -> bool {
        self.popover.owns(id)
    }

    pub fn request(&mut self, id: NodeId, activate: bool) -> Result<Outcome, String> {
        let request = if activate {
            nk_a11y::Request::Activate(id)
        } else {
            nk_a11y::Request::Focus(id)
        };
        Ok(match self.popover.reader(request) {
            Some(a) => self.outcome(PopoverOutcome::Activated(a)),
            None => Outcome::None,
        })
    }

    pub fn sync(&mut self, w: &mut Surface, look: &mut Look) -> Result<bool, String> {
        look.glyphs.set_pictures(self.pictures());
        self.popover
            .set_content(w, self.content(), &look.window, &mut look.text)
            .map_err(|e| e.to_string())?;
        self.popover
            .sync(w, &look.window, &mut look.text, &mut look.glyphs)
            .map_err(|e| e.to_string())
    }

    pub fn semantics(&mut self, w: &Surface) -> Option<Tree> {
        self.popover.semantics(w)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_window_is_offered_with_its_picture_only_once_it_has_one() {
        let c = |window, t: &str| Candidate {
            window,
            title: t.into(),
        };
        let pictures =
            HashMap::from([(0xab, Arc::new(Raster::from_rgba(1, 1, vec![0; 4]).unwrap()))]);
        let n = content(
            "Files",
            &[c(0xab, "Downloads"), c(0xcd, "")],
            &pictures,
            true,
        );
        let windows = vec![
            nk::assemblies::WindowEntry::new("Downloads", Some("window/ab".into())),
            nk::assemblies::WindowEntry::new("", None),
        ];
        let want: nk::Node = nk::assemblies::WindowChooser::new(
            "chooser",
            "Files",
            ACTION,
            windows,
            Some(ICON.into()),
        )
        .into();
        assert_eq!(n, want);
    }
}
