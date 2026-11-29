// SPDX-License-Identifier: GPL-3.0-or-later
//! Settings → Wallpaper on `AppWindow` (#1146), a page of its own: Appearance keeps the mode,
//! the accent, the fonts and the glass. What the TS Settings drew for the wallpaper
//! (`ui/shell/surfaces/settings/custom/appearance.ts`) comes first, as it drew it: the wallpaper
//! shown, large; Nidara's wallpapers to choose from; the user's own picture through the file
//! chooser; the transition. Then what the owner added on the issue (29-11): how the picture fits
//! and the colour around it or alone, a wallpaper per screen, and a wallpaper that changes by
//! itself from a folder.
//!
//! Every value is Config1's. A screen is named by its Display1 identity, the name Hyalo looks
//! its wallpaper up by (`hyalo/compositor/src/render/wallpaper.rs`): while there is one per
//! screen, what the page changes is the chosen screen's entry in `wallpaper.monitors`, and a
//! field a screen does not set is the one for every screen.
use crate::{
    Value,
    display::{client::Client, model::Output},
    exports::Exports,
    image_load::{Budget, Load, Operation, Request, StartError},
    session::Session,
};
use nk::{Align, Node, Type, TypeScale, Weight};
use nk_render::{ImageFit, Raster};
use serde_json::{Map, Value as Json, json};
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::Arc,
};

pub const PAGE: &str = "wallpaper";
/// The keys the page writes.
pub const KEYS: [&str; 9] = [
    CURRENT,
    FIT,
    COLOR,
    PER_MONITOR,
    MONITORS,
    "wallpaper.transition",
    ROTATE,
    FOLDER,
    MINUTES,
];
const CURRENT: &str = "wallpaper.current";
const FIT: &str = "wallpaper.fit";
const COLOR: &str = "wallpaper.color";
const PER_MONITOR: &str = "wallpaper.perMonitor";
const MONITORS: &str = "wallpaper.monitors";
const ROTATE: &str = "wallpaper.rotate";
const FOLDER: &str = "wallpaper.rotateFolder";
const MINUTES: &str = "wallpaper.rotateMinutes";
/// A fit that covers the screen: no colour shows.
const FILL: &str = "fill";
/// No picture: the colour alone.
const COLOR_ONLY: &str = "color";
/// The wallpaper shown, as the TS page drew it: 320 × 180, decoded at twice that for a
/// scale-2 output.
const PREVIEW: (f64, f64) = (320., 180.);
const PREVIEW_DECODE: (u16, u16) = (640, 360);
/// Tiles in a row: five fit the narrowest content Settings allows (`contentFloor`, 560).
const COLUMNS: usize = 5;
/// The intervals offered, in minutes, as macOS offers its own; one set elsewhere is listed too.
const EVERY: [u64; 6] = [1, 5, 15, 30, 60, 1440];
/// A wallpaper may be a large photograph; Users takes a photo within the same.
const BUDGET: Budget = Budget {
    encoded_bytes: 64 << 20,
    decoded_bytes: 512 << 20,
};

/// What a press on the page asks of the window or of Config1.
#[derive(Debug, PartialEq)]
pub enum Effect {
    Apply(&'static str, Value),
    /// Open the file chooser for a picture.
    ChoosePicture,
    /// Open the file chooser for the folder the wallpaper changes through.
    ChooseFolder,
    /// Only the page's own state changed (the screen it edits).
    Redraw,
    None,
}

/// What a screen shows: a field it does not set is the one for every screen.
#[derive(Clone, Debug, PartialEq)]
pub struct Choice {
    pub path: String,
    pub fit: String,
    pub color: String,
}

enum Picture {
    /// The decoder had no room yet: asked again on the next draw.
    Waiting,
    Loading(Load, Operation),
    /// `None`: a file that does not decode; its frame shows its background.
    Done(Option<Arc<Raster>>),
}

/// The page's state while it is open: the screens, the one being edited, the pictures.
#[derive(Default)]
pub struct Wallpaper {
    display: Option<Client>,
    outputs: Vec<Output>,
    /// The screen edited while there is one per screen: its Display1 identity.
    screen: Option<String>,
    pictures: HashMap<(PathBuf, (u16, u16)), Picture>,
    request: u64,
}

fn text(session: &Session, key: &str) -> String {
    session
        .shown(key)
        .and_then(Value::as_text)
        .unwrap_or_default()
        .to_owned()
}
/// `wallpaper.monitors` as Config1 keeps it: identity → `{path, fit, color}`.
fn monitors(session: &Session) -> Map<String, Json> {
    serde_json::from_str::<Json>(&text(session, MONITORS))
        .ok()
        .and_then(|j| j.as_object().cloned())
        .unwrap_or_default()
}
fn id(kind: &str, path: &str) -> String {
    format!("wallpaper/{kind}/{path}")
}
/// A picture as a reader hears it: its file's name.
fn named(path: &str) -> String {
    Path::new(path)
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.to_owned())
}
/// `#rrggbb` as one opaque RGBA pixel.
fn pixel(hex: &str) -> Option<[u8; 4]> {
    let hex = hex.strip_prefix('#').filter(|h| h.len() == 6)?;
    let byte = |i: usize| {
        hex.get(i..i + 2)
            .and_then(|h| u8::from_str_radix(h, 16).ok())
    };
    Some([byte(0)?, byte(2)?, byte(4)?, 255])
}
/// The preview of a screen that shows its colour alone: one pixel of it, covering the frame.
fn swatch(hex: &str) -> Option<Arc<Raster>> {
    Raster::from_rgba(1, 1, pixel(hex)?.to_vec())
        .ok()
        .map(Arc::new)
}
/// The colours offered (Config1's, with the i18n key of each name), then the one shown when it
/// is none of them, named by its value.
fn color_options(session: &Session, shown: &str) -> Result<Vec<(String, Option<String>)>, String> {
    let mut colors = vec![];
    for o in session
        .store()
        .and_then(|s| s.key(COLOR))
        .and_then(|k| k.entry["ui"]["options"].as_array())
        .into_iter()
        .flatten()
    {
        let (Some(value), Some(i18n)) = (o["value"].as_str(), o["i18n"].as_str()) else {
            return Err("wallpaper.color: an option without value or i18n".into());
        };
        colors.push((value.to_owned(), Some(i18n.to_owned())));
    }
    if !shown.is_empty() && !colors.iter().any(|(v, _)| v == shown) {
        colors.push((shown.to_owned(), None));
    }
    Ok(colors)
}

impl Wallpaper {
    /// Arriving on the page: the screens are read from Display1 while it is open.
    pub fn visit(&mut self) {
        self.display = Client::connect().ok();
    }
    /// Whether anything new arrived: the screens, or a picture decoded.
    pub fn poll(&mut self) -> bool {
        let mut changed = false;
        if let Some(state) = self.display.as_ref().and_then(Client::poll)
            && let Some(snapshot) = state.snapshot
            && snapshot.outputs != self.outputs
        {
            self.outputs = snapshot.outputs;
            changed = true;
        }
        for picture in self.pictures.values_mut() {
            if let Picture::Loading(load, operation) = picture
                && let Some(result) = load.poll(*operation)
            {
                *picture = Picture::Done(result.ok());
                changed = true;
            }
        }
        changed
    }
    /// Whether a picture is still being decoded or the screens are being read.
    pub fn busy(&self) -> bool {
        self.display.is_some()
            || self
                .pictures
                .values()
                .any(|p| matches!(p, Picture::Waiting | Picture::Loading(..)))
    }

    /// The screen being edited: one per screen is on and Display1 has named the screens.
    fn editing(&self, session: &Session) -> Option<&Output> {
        if session.shown(PER_MONITOR).and_then(Value::as_bool) != Some(true) {
            return None;
        }
        self.outputs
            .iter()
            .find(|o| self.screen.as_deref() == Some(o.identity.as_str()))
            .or(self.outputs.first())
    }
    /// What the screen being edited shows, or every screen.
    pub fn choice(&self, session: &Session) -> Choice {
        let mut choice = Choice {
            path: text(session, CURRENT),
            fit: Some(text(session, FIT))
                .filter(|f| !f.is_empty())
                .unwrap_or_else(|| FILL.into()),
            color: text(session, COLOR),
        };
        if let Some(screen) = self.editing(session)
            && let Some(own) = monitors(session).get(&screen.identity)
        {
            let field = |k: &str| own.get(k).and_then(Json::as_str).map(str::to_owned);
            choice.path = field("path").unwrap_or(choice.path);
            choice.fit = field("fit").unwrap_or(choice.fit);
            choice.color = field("color").unwrap_or(choice.color);
        }
        choice
    }
    /// Nidara's wallpapers, then the picture shown when it is none of them.
    fn tiles(&self, session: &Session) -> Vec<String> {
        let mut tiles: Vec<String> = session
            .store()
            .and_then(|s| s.key(CURRENT))
            .and_then(|k| k.entry["catalogue"].as_array())
            .into_iter()
            .flatten()
            .filter_map(|p| p.as_str().map(str::to_owned))
            .collect();
        let path = self.choice(session).path;
        if !path.is_empty() && !tiles.contains(&path) {
            tiles.push(path);
        }
        tiles
    }
    fn fits(session: &Session) -> Vec<String> {
        session
            .store()
            .and_then(|s| s.key(FIT))
            .and_then(|k| k.entry["values"].as_array())
            .into_iter()
            .flatten()
            .filter_map(|v| v.as_str().map(str::to_owned))
            .collect()
    }
    fn every(session: &Session) -> Vec<u64> {
        let mut every = EVERY.to_vec();
        if let Some(m) = session.shown(MINUTES).and_then(Value::as_number)
            && m >= 1.
            && !every.contains(&(m as u64))
        {
            every.push(m as u64);
            every.sort_unstable();
        }
        every
    }

    /// `field` of what the screen being edited shows, set to `value`.
    fn write(&self, session: &Session, field: &str, value: &str) -> Effect {
        let Some(screen) = self.editing(session) else {
            let key = match field {
                "path" => CURRENT,
                "fit" => FIT,
                _ => COLOR,
            };
            return Effect::Apply(key, Value::Text(value.into()));
        };
        let mut all = monitors(session);
        let own = all
            .entry(screen.identity.clone())
            .or_insert_with(|| json!({}));
        if !own.is_object() {
            *own = json!({});
        }
        own[field] = json!(value);
        Effect::Apply(MONITORS, Value::Text(Json::Object(all).to_string()))
    }
    /// The picture chosen in the file chooser, for the screen being edited or every screen.
    pub fn chosen(&self, path: &Path, session: &Session) -> Effect {
        self.write(session, "path", &path.to_string_lossy())
    }
    /// A page action (`wallpaper:…`) and its value.
    pub fn act(&mut self, action: &str, value: Option<nk::Value>, session: &Session) -> Effect {
        let index = match value {
            Some(nk::Value::Index(i)) => Some(i),
            _ => None,
        };
        match (action, index) {
            ("screen", Some(i)) => match self.outputs.get(i) {
                Some(o) => {
                    self.screen = Some(o.identity.clone());
                    Effect::Redraw
                }
                None => Effect::None,
            },
            ("picture", Some(i)) => match self.tiles(session).get(i) {
                Some(path) => self.write(session, "path", path),
                None => Effect::None,
            },
            ("fit", Some(i)) => match Self::fits(session).get(i) {
                Some(fit) => self.write(session, "fit", fit),
                None => Effect::None,
            },
            ("color", Some(i)) => {
                let shown = self.choice(session).color;
                match color_options(session, &shown)
                    .ok()
                    .and_then(|c| c.into_iter().nth(i))
                {
                    Some((c, _)) => self.write(session, "color", &c),
                    None => Effect::None,
                }
            }
            ("every", Some(i)) => match Self::every(session).get(i) {
                Some(m) => Effect::Apply(MINUTES, Value::Number(*m as f64)),
                None => Effect::None,
            },
            ("browse", _) => Effect::ChoosePicture,
            ("folder", _) => Effect::ChooseFolder,
            _ => Effect::None,
        }
    }

    /// The pictures the page shows now, by the id its nodes name; a picture not decoded yet is
    /// asked for, tiles at `tile` (the kit's `picture.grid.decode`).
    pub fn pictures(
        &mut self,
        session: &Session,
        tile: (u16, u16),
    ) -> HashMap<String, Arc<Raster>> {
        let choice = self.choice(session);
        let mut wanted: Vec<(String, String, (u16, u16))> = self
            .tiles(session)
            .into_iter()
            .map(|p| (id("tile", &p), p, tile))
            .collect();
        let mut out = HashMap::new();
        if choice.fit == COLOR_ONLY {
            if let Some(r) = swatch(&choice.color) {
                out.insert(id("color", &choice.color), r);
            }
        } else if !choice.path.is_empty() {
            wanted.push((id("preview", &choice.path), choice.path, PREVIEW_DECODE));
        }
        for (node, path, size) in wanted {
            let key = (PathBuf::from(&path), size);
            let picture = self.pictures.entry(key).or_insert(Picture::Waiting);
            if let Picture::Waiting = picture {
                self.request += 1;
                let operation = Operation {
                    mount: 1,
                    request: self.request,
                };
                let mut load = Load::default();
                match load.start(
                    operation,
                    Request {
                        path: PathBuf::from(&path),
                        size,
                        fit: ImageFit::Cover,
                        budget: BUDGET,
                    },
                ) {
                    Ok(()) => *picture = Picture::Loading(load, operation),
                    Err(StartError::Busy) => {}
                    Err(StartError::Failed(_)) => *picture = Picture::Done(None),
                }
            }
            if let Picture::Done(Some(r)) = picture {
                out.insert(node, r.clone());
            }
        }
        out
    }
}

/// What the page's rows need to draw themselves.
pub struct Rows<'a> {
    pub types: &'a TypeScale,
    pub session: &'a Session,
    pub exports: &'a Exports,
    pub page: &'a Wallpaper,
    pub error: &'a dyn Fn(&str) -> Option<String>,
}
impl Rows<'_> {
    fn t(&self, key: &str) -> Result<String, String> {
        self.exports.text(key).map(str::to_owned)
    }
    fn available(&self, key: &str) -> bool {
        self.session
            .store()
            .and_then(|s| s.key(key))
            .is_some_and(|k| k.available)
    }
    fn writable(&self, key: &str) -> bool {
        self.session.available()
            && self
                .session
                .store()
                .and_then(|s| s.key(key))
                .is_some_and(|k| k.available && k.writable())
    }
    /// The key a change of the screen being edited is written to.
    fn target(&self, global: &str) -> &'static str {
        match (self.page.editing(self.session), global) {
            (Some(_), _) => MONITORS,
            (None, CURRENT) => CURRENT,
            (None, FIT) => FIT,
            _ => COLOR,
        }
    }
    fn body(&self) -> nk_text::TextStyle {
        self.types.style(Type::Body, Weight::Regular)
    }
    fn small(&self) -> nk_text::TextStyle {
        self.types.style(Type::Small, Weight::Regular)
    }
    fn row(&self, id: &str, title: &str, subtitle: Option<String>, end: Node, on: bool) -> Node {
        let mut row = nk::ListRow::new(format!("wallpaper/row/{id}"), title, self.body())
            .trailing(end)
            .enabled(on);
        if let Some(line) = subtitle {
            row = row.subtitle(line, self.small());
        }
        row.into()
    }
    /// A row's second line: the key's error, else its own text.
    fn line(&self, key: &str, own: &str) -> Result<Option<String>, String> {
        Ok(match (self.error)(key) {
            Some(e) => Some(e),
            None if own.is_empty() => None,
            None => Some(self.t(own)?),
        })
    }

    /// The screen edited, the wallpaper shown, the pictures to choose from, the user's own,
    /// how it fits and the colour.
    pub fn picture(&self) -> Result<Vec<Node>, String> {
        let mut rows = vec![];
        if !self.available(CURRENT) {
            return Ok(rows);
        }
        let page = self.page;
        let choice = page.choice(self.session);
        if let Some(screen) = page.editing(self.session) {
            let title = self.t("settings.wallpaper.screen")?;
            let names = page
                .outputs
                .iter()
                .map(|o| format!("{} · {} {} · {}", o.number, o.make, o.model, o.connector))
                .collect();
            let chosen = page
                .outputs
                .iter()
                .position(|o| o.identity == screen.identity)
                .unwrap_or(0);
            rows.push(
                self.row(
                    "screen",
                    &title,
                    None,
                    nk::DropDown::new(
                        "wallpaper/screen",
                        &title,
                        "wallpaper:screen",
                        names,
                        chosen,
                    )
                    .into(),
                    true,
                ),
            );
        }
        let colour_only = choice.fit == COLOR_ONLY;
        let (picture, said) = if colour_only {
            (id("color", &choice.color), choice.color.clone())
        } else {
            (id("preview", &choice.path), named(&choice.path))
        };
        rows.push(
            nk::Column::new(
                "wallpaper/preview/row",
                vec![
                    nk::Picture::new(
                        "wallpaper/preview",
                        picture,
                        self.t("settings.wallpaper.preview")?.replace("{0}", &said),
                        PREVIEW,
                    )
                    .into(),
                ],
            )
            .align(Align::Center)
            .padding(nk::Padding::all(nk::Space::S2))
            .into(),
        );
        // With the colour alone there is no picture to choose.
        let pictures_on = self.writable(self.target(CURRENT)) && !colour_only;
        let tiles = page.tiles(self.session);
        if !tiles.is_empty() {
            let chosen = tiles.iter().position(|p| *p == choice.path);
            rows.push(
                nk::Column::new(
                    "wallpaper/pictures/row",
                    vec![
                        nk::PictureGrid::new(
                            "wallpaper/pictures",
                            self.t("settings.wallpaper.pictures")?,
                            "wallpaper:picture",
                            tiles.iter().map(|p| (id("tile", p), named(p))).collect(),
                            chosen,
                            COLUMNS,
                        )
                        .enabled(pictures_on)
                        .into(),
                    ],
                )
                .align(Align::Center)
                .padding(nk::Padding::all(nk::Space::S2))
                .into(),
            );
        }
        let image = self.t("settings.appearance.image")?;
        rows.push(
            self.row(
                "image",
                &image,
                self.line(self.target(CURRENT), "settings.appearance.image.desc")?,
                nk::Button::new(
                    "wallpaper/browse",
                    self.t("settings.appearance.browse")?,
                    "wallpaper:browse",
                    self.body(),
                )
                .enabled(pictures_on)
                .into(),
                pictures_on,
            ),
        );
        if self.available(FIT) {
            let fits = Wallpaper::fits(self.session);
            let labels = fits
                .iter()
                .map(|f| self.t(&format!("settings.wallpaper.fit.{f}")))
                .collect::<Result<Vec<_>, _>>()?;
            let chosen = fits.iter().position(|f| *f == choice.fit).unwrap_or(0);
            let title = self.t("settings.wallpaper.fit")?;
            let on = self.writable(self.target(FIT));
            rows.push(
                self.row(
                    "fit",
                    &title,
                    self.line(self.target(FIT), "settings.wallpaper.fit.desc")?,
                    nk::DropDown::new("wallpaper/fit", &title, "wallpaper:fit", labels, chosen)
                        .enabled(on)
                        .description(self.t("settings.wallpaper.fit.desc")?)
                        .into(),
                    on,
                ),
            );
        }
        // A picture that fills the screen leaves no colour to see.
        if self.available(COLOR) && choice.fit != FILL {
            let colors = color_options(self.session, &choice.color)?;
            let swatches = colors
                .iter()
                .map(|(v, name)| {
                    let name = match name {
                        Some(i18n) => self.t(i18n)?,
                        None => v.clone(),
                    };
                    Ok((name, nk::parse_color(v)?))
                })
                .collect::<Result<Vec<_>, String>>()?;
            let chosen = colors
                .iter()
                .position(|(v, _)| *v == choice.color)
                .unwrap_or(0);
            let title = self.t("settings.wallpaper.color")?;
            let on = self.writable(self.target(COLOR));
            rows.push(
                self.row(
                    "color",
                    &title,
                    self.line(self.target(COLOR), "settings.wallpaper.color.desc")?,
                    nk::Swatches::new(
                        "wallpaper/color",
                        &title,
                        "wallpaper:color",
                        swatches,
                        chosen,
                    )
                    .enabled(on)
                    .into(),
                    on,
                ),
            );
        }
        Ok(rows)
    }

    /// Whether the page offers a wallpaper per screen: more than one screen, or it is on.
    pub fn screens(&self) -> bool {
        self.available(PER_MONITOR)
            && (self.page.outputs.len() > 1
                || self.session.shown(PER_MONITOR).and_then(Value::as_bool) == Some(true))
    }

    /// The folder the wallpaper changes through and how often; its switch is an ordinary row.
    pub fn rotation(&self) -> Result<Vec<Node>, String> {
        let mut rows = vec![];
        if self.available(FOLDER) {
            let folder = text(self.session, FOLDER);
            let title = self.t("settings.wallpaper.folder")?;
            let line = match (self.error)(FOLDER) {
                Some(e) => e,
                None if folder.is_empty() => self.t("settings.wallpaper.folder.none")?,
                None => folder,
            };
            let on = self.writable(FOLDER);
            rows.push(
                self.row(
                    "folder",
                    &title,
                    Some(line),
                    nk::Button::new(
                        "wallpaper/folder",
                        self.t("settings.wallpaper.folder.choose")?,
                        "wallpaper:folder",
                        self.body(),
                    )
                    .enabled(on)
                    .into(),
                    on,
                ),
            );
        }
        if self.available(MINUTES) {
            let every = Wallpaper::every(self.session);
            let labels = every
                .iter()
                .map(|m| {
                    Ok(match m {
                        1 => self.t("settings.wallpaper.every.minute")?,
                        60 => self.t("settings.wallpaper.every.hour")?,
                        1440 => self.t("settings.wallpaper.every.day")?,
                        m => self
                            .t("settings.wallpaper.every.minutes")?
                            .replace("{0}", &m.to_string()),
                    })
                })
                .collect::<Result<Vec<_>, String>>()?;
            let shown = self
                .session
                .shown(MINUTES)
                .and_then(Value::as_number)
                .map(|m| m as u64);
            let chosen = every.iter().position(|m| Some(*m) == shown).unwrap_or(0);
            let title = self.t("settings.wallpaper.every")?;
            let on = self.writable(MINUTES);
            rows.push(
                self.row(
                    "every",
                    &title,
                    (self.error)(MINUTES),
                    nk::DropDown::new("wallpaper/every", &title, "wallpaper:every", labels, chosen)
                        .enabled(on)
                        .into(),
                    on,
                ),
            );
        }
        Ok(rows)
    }
}

#[cfg(test)]
mod tests;
