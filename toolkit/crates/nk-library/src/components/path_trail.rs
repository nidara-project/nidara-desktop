// SPDX-License-Identifier: LGPL-3.0-or-later
//! The folders of a path, one after another (`nk::assemblies::PathBar`): the ones that fit,
//! from the last back, and the others in a menu before them. It learns its width as it is laid
//! out, and builds itself again when that changes what fits.
use super::*;
use nk_view::{
    Align, Button, Entry, Image, Ink, Label, Padding, Row, Type, Value as V, prelude::*,
};
use std::any::TypeId;

/// One folder of the path: its place among them all, what it is called, and its glyph.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Crumb {
    pub name: String,
    pub icon: Option<String>,
}

/// The path being written by hand.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Written {
    pub text: String,
    pub changed: String,
    pub submit: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PathTrail {
    /// Every folder from the root. Those before `start` are only in the menu.
    pub crumbs: Vec<Crumb>,
    pub start: usize,
    /// Reported with a folder's index.
    pub action: String,
    /// What a reader calls the menu of those that do not fit.
    pub more: String,
    /// What a press on the last folder or beside it reports: to write the path.
    pub edit: Option<(String, String)>,
    pub written: Option<Written>,
    /// A capsule of glass, for a window's header.
    pub glass: bool,
}

#[derive(Default)]
struct Memory {
    /// How wide each folder's name is in the text it is written in.
    names: Vec<(String, f64)>,
    width: f64,
    first: usize,
    revision: u64,
}

/// Each side of a name, a folder's glyph, and the mark between two.
const SIDE: nk_view::Space = nk_view::Space::S2;
const GLYPH: f64 = 16.;
const MARK: f64 = 12.;

/// As tall as a button that is only a glyph (`Button::icon`), so a capsule of either is one
/// height.
fn item(look: ComponentContext<'_>) -> f64 {
    GLYPH + 2. * look.tokens.spacing.px(SIDE)
}

impl PathTrail {
    /// The first folder shown: as many as fit before the last, which gives way itself.
    fn first(&self, m: &Memory, look: ComponentContext<'_>) -> usize {
        let last = self.crumbs.len().saturating_sub(1);
        let start = self.start.min(last);
        if m.width <= 0. || m.names.len() != self.crumbs.len() {
            return start;
        }
        let side = look.tokens.spacing.px(SIDE);
        let edge = look.tokens.spacing.px(nk_view::Space::S1);
        let glyph = GLYPH + side;
        let width = |i: usize| {
            m.names[i].1.ceil()
                + 2. * side
                + if self.crumbs[i].icon.is_some() {
                    glyph
                } else {
                    0.
                }
        };
        let all: f64 = (start..=last).map(width).sum::<f64>() + (last - start) as f64 * MARK;
        let room = m.width - 2. * edge;
        if all <= room {
            return start;
        }
        // The menu stands where the others were.
        let mut left = room - item(look) - MARK - width(last);
        let mut first = last;
        while first > start && left >= width(first - 1) + MARK {
            first -= 1;
            left -= width(first) + MARK;
        }
        first
    }
    fn memory(state: Option<&dyn Any>) -> Option<&Memory> {
        state.and_then(|s| s.downcast_ref())
    }
}

impl Component for PathTrail {
    fn contains_controls(&self) -> bool {
        true
    }
    fn state(&self) -> Option<Box<dyn Any>> {
        Some(Box::<Memory>::default())
    }
    fn revision(&self, state: Option<&dyn Any>) -> Option<u64> {
        Self::memory(state).map(|m| m.revision)
    }
    fn prepare(&self, cx: &mut Prepare<'_>) -> Result<(), String> {
        let look = cx.look;
        let Some(m) = cx
            .state
            .as_deref_mut()
            .and_then(|s| s.downcast_mut::<Memory>())
        else {
            return Ok(());
        };
        let same = m.names.len() == self.crumbs.len()
            && (m.names.iter().zip(&self.crumbs)).all(|(n, c)| n.0 == c.name);
        if !same {
            let style = look.types.style(Type::Body, nk_view::Weight::Semibold);
            m.names = (self.crumbs.iter())
                .map(|c| {
                    let line = cx.text.layout(&c.name, &style, f32::MAX)?;
                    Ok((c.name.clone(), f64::from(line.measured_size().width)))
                })
                .collect::<Result<_, String>>()?;
        }
        m.first = self.first(m, look);
        Ok(())
    }
    fn body(&self, cx: &Build<'_>) -> Node {
        let row = match &self.written {
            Some(w) => {
                let name = self.edit.as_ref().map_or("", |e| e.0.as_str());
                let field = Entry::new(cx.key("input"), name, w.changed.clone(), w.text.clone())
                    .submit(w.submit.clone())
                    .bare()
                    .grow();
                Row::new(cx.key("written"), vec![field.into()])
                    .align(Align::Center)
                    .padding(Padding::symmetric(nk_view::Space::S1, nk_view::Space::S3))
            }
            None => self.trail(cx),
        };
        if self.glass {
            nk_view::Frame::new(cx.key("capsule"), Corner::Pill, row)
                .glass()
                .into()
        } else {
            row.into()
        }
    }
    fn editor_radius(&self, _: ComponentContext<'_>, bounds: Rect) -> Option<f64> {
        Some(bounds[3] / 2.)
    }
    fn frame(&self, look: ComponentContext<'_>) -> FrameSpec {
        let edge = look.tokens.spacing.px(nk_view::Space::S1);
        FrameSpec {
            least: (0., item(look) + 2. * edge),
        }
    }
    fn arrange(&self, cx: &mut Input<'_>) {
        let Some(read) = cx.context else { return };
        let Some(m) = cx
            .state
            .as_deref_mut()
            .and_then(|s| s.downcast_mut::<Memory>())
        else {
            return;
        };
        m.width = read.rect[2];
        if self.first(m, read.look) != m.first {
            m.revision += 1;
            cx.effects.host.push(HostRequest::Rebuild {
                target: read.reply_target(TypeId::of::<Self>(), m.revision),
            });
        }
    }
}

impl PathTrail {
    fn trail(&self, cx: &Build<'_>) -> Row {
        let first = Self::memory(cx.state)
            .map_or(self.start, |m| m.first)
            .min(self.crumbs.len().saturating_sub(1));
        let mark = |i: usize| -> Node {
            Image::new(cx.key(&format!("mark/{i}")), "nd-pan-end", MARK)
                .ink(Ink::Dim)
                .into()
        };
        let mut row: Vec<Node> = vec![];
        if first > self.start {
            let hidden = self.crumbs[..first]
                .iter()
                .map(|c| c.name.clone())
                .collect();
            row.push(
                nk_view::MenuButton::new(
                    cx.key("more"),
                    self.more.clone(),
                    self.action.clone(),
                    "nd-view-more",
                    hidden,
                )
                .into(),
            );
            row.push(mark(first));
        }
        for (i, crumb) in self.crumbs.iter().enumerate().skip(first) {
            let here = i + 1 == self.crumbs.len();
            let label = Label::new(cx.key(&format!("part/{i}/label")), crumb.name.clone())
                .style((
                    Type::Body,
                    if here {
                        nk_view::Weight::Semibold
                    } else {
                        nk_view::Weight::Regular
                    },
                ))
                .ink(if here { Ink::Primary } else { Ink::Secondary })
                .lines(1);
            let mut words: Vec<Node> = vec![];
            if let Some(icon) = &crumb.icon {
                let ink = if here { Ink::Primary } else { Ink::Secondary };
                words.push(
                    Image::new(cx.key(&format!("part/{i}/icon")), icon, GLYPH)
                        .ink(ink)
                        .into(),
                );
            }
            words.push(label.into());
            let words = Row::new(cx.key(&format!("part/{i}/words")), words)
                .gap(SIDE)
                .align(Align::Center)
                .padding(Padding::symmetric(nk_view::Space::S1, SIDE));
            let key = cx.key(&format!("part/{i}"));
            let height = item(cx.look);
            let button = match &self.edit {
                Some((name, action)) if here => Button::with_child(
                    key,
                    format!("{}: {name}", crumb.name),
                    action.clone(),
                    words,
                )
                .height(height)
                .grow(),
                _ => Button::with_child(key, crumb.name.clone(), self.action.clone(), words)
                    .value(V::Index(i))
                    .height(height),
            };
            row.push(button.corner(Corner::Pill).into());
            if !here {
                row.push(mark(i + 1));
            }
        }
        let row = Row::new(cx.key("trail"), row).align(Align::Center);
        if self.glass {
            row.padding(Padding::all(nk_view::Space::S1))
        } else {
            row
        }
    }
}
