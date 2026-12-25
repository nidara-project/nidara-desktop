// SPDX-License-Identifier: LGPL-3.0-or-later
//! Whether an app keeps the kit's rules, tried by its own tests (`nk::check_app!`, VIEW.md
//! "Checking an app"): `source` reads its code, `window` opens each of its windows, in each of
//! its languages, with no desktop, and uses every control.
mod picture;
mod source;
mod story;

use crate::{
    Glyphs, Node, Spacer, Window, WindowContent, WindowModel, WindowOptions, WindowStyle, audit,
};
use nk_platform::{exports::Exports, portal::Appearance, strings};
use nk_text::{FontSet, ParleyBackend};
use std::collections::BTreeSet;
use std::path::Path;
use std::sync::Arc;

pub use source::source;
pub use story::Story;

/// The narrowest a person makes a window: nothing may fall out of it.
const NARROW: f64 = 360.;
/// As wide as a dialog of the app's own is given.
const DIALOG: f64 = 420.;

fn look(exports: &Exports, dark: bool) -> Result<WindowStyle, String> {
    let appearance = Appearance {
        accent: [0., 0.5, 1.],
        dark,
        reduce_transparency: false,
        window_background: "opaque".into(),
        reduced_motion: true,
        font: "Inter Variable 11".into(),
        fixed_width_font: "monospace 11".into(),
        text_scale: 1.,
    };
    WindowStyle::load(exports, &appearance)
}

/// Tries the window of `model` in each of `languages`, `what` it is naming it in the findings:
/// its page, its sidebar, its foot and a dialog of its own, laid out in the size `options` give it and in a narrow
/// one (`update_window` is told each), and each control clicked, reached with Tab and pressed. Every line of the answer says
/// one thing to mend.
pub fn window(
    what: &str,
    options: &WindowOptions<'_>,
    model: &mut impl WindowModel,
    languages: &[&'static str],
) -> Vec<String> {
    let taken = match picture::folder() {
        Ok(Some(dir)) => pictures(&dir, what, options, model, languages),
        Ok(None) => Ok(()),
        Err(e) => Err(e),
    };
    match try_window(options, model, languages) {
        Ok(found) => found.into_iter().map(|f| format!("{what}: {f}")).collect(),
        Err(e) => vec![format!("{what}: the kit's data did not load: {e}")],
    }
    .into_iter()
    .chain(taken.err())
    .collect()
}

/// With `NK_PICTURES=<folder>`, what the window looks like there: `<what>.png` in the first
/// language, `.dark`, `.narrow`, one for each other language (`.es`), and `.dialog` for the
/// form of a dialog of its own, without its buttons. The glass is Hyalo's, so what is of glass
/// is painted plain, as on a compositor that has none.
fn pictures(
    dir: &Path,
    what: &str,
    options: &WindowOptions<'_>,
    model: &mut impl WindowModel,
    languages: &[&'static str],
) -> Result<(), String> {
    let studio = Studio::open(options)?;
    let first = languages.first().copied().unwrap_or("en");
    let mut views = vec![
        ("".to_owned(), false, None, first),
        (".dark".into(), true, None, first),
        (".narrow".into(), false, Some(NARROW as u32), first),
    ];
    let others = languages.iter().skip(1);
    views.extend(others.map(|lang| (format!(".{lang}"), false, None, *lang)));
    let name = picture::slug(what);
    for (kind, dark, width, lang) in views {
        strings::heard(lang, || {
            let file = dir.join(format!("{name}{kind}.png"));
            studio.window(&file, options, model, dark, width)?;
            if kind.is_empty() {
                studio.dialog(&dir.join(format!("{name}.dialog.png")), options, model)?;
            }
            Ok::<_, String>(())
        })
        .0?;
    }
    Ok(())
}

/// What a window is laid out and painted with, with no desktop.
struct Studio {
    light: WindowStyle,
    dark: WindowStyle,
    glyphs: Glyphs,
    fonts: Arc<FontSet>,
}
impl Studio {
    fn open(options: &WindowOptions<'_>) -> Result<Self, String> {
        let exports = Exports::load(&Exports::root())?;
        Ok(Self {
            light: look(&exports, false)?,
            dark: look(&exports, true)?,
            glyphs: options.icons()?,
            fonts: Arc::new(FontSet::discover_required()?),
        })
    }
    fn text(&self) -> Result<Box<ParleyBackend>, String> {
        Ok(Box::new(ParleyBackend::new(self.fonts.clone())?))
    }
    fn host(&self, options: &WindowOptions<'_>, look: &WindowStyle) -> Result<Window, String> {
        let (text, glyphs) = (self.text()?, self.glyphs.clone());
        let (look, title) = (look.clone(), options.heading());
        Ok(Window::new(look, title, text, glyphs, true))
    }
    /// The page of `model` into `file`, at most `width` wide.
    fn window(
        &self,
        file: &Path,
        options: &WindowOptions<'_>,
        model: &mut impl WindowModel,
        dark: bool,
        width: Option<u32>,
    ) -> Result<(), String> {
        let look = if dark { &self.dark } else { &self.light };
        let mut host = model.configure_window(self.host(options, look)?);
        host.set_menu_bar(model.menu_bar());
        let (asked, height) = options.asked_size();
        let width = width.map_or(asked, |w| w.min(asked));
        model.update_window(&mut host, (width, height), true);
        let page = crate::window_loop::page(options.heading(), model, look);
        let height = match height {
            0 => host.fit_height(width, 1., &page.content),
            asked => asked,
        };
        picture::save(file, &mut host, page, (width, height))
    }
    /// The form of the dialog of its own that is open, if one is. False: none is.
    fn dialog(
        &self,
        file: &Path,
        options: &WindowOptions<'_>,
        model: &impl WindowModel,
    ) -> Result<bool, String> {
        let Some(own) = model.dialog().and_then(|d| d.own()) else {
            return Ok(false);
        };
        let Some(form) = own.content else {
            return Ok(false);
        };
        let form = Node::column("nidara-check/dialog", vec![form(model, &self.light)]);
        let page = WindowContent {
            sidebar: Spacer::new("nidara-check/no-sidebar").into(),
            content: form.padding(crate::Padding::all(crate::Space::S4)),
            title: own.title,
            header: None,
            can_back: false,
            can_forward: false,
            foot: None,
        };
        let mut host = self.host(options, &self.light)?;
        let width = DIALOG as u32;
        let size = (width, host.fit_height(width, 1., &page.content));
        picture::save(file, &mut host, page, size)?;
        Ok(true)
    }
}

fn try_window(
    options: &WindowOptions<'_>,
    model: &mut impl WindowModel,
    languages: &[&'static str],
) -> Result<Vec<String>, String> {
    let exports = Exports::load(&Exports::root())?;
    let look = look(&exports, false)?;
    let glyphs = options.icons()?;
    let fonts = Arc::new(FontSet::discover_required().map_err(|e| e.to_string())?);
    let text = || ParleyBackend::new(fonts.clone()).map_err(|e| e.to_string());
    let (width, height) = options.asked_size();
    let mut found = vec![];
    let mut say = |f: String| {
        if !found.contains(&f) {
            found.push(f);
        }
    };
    let height = if height == 0 { 800 } else { height };
    for (n, lang) in languages.iter().enumerate() {
        let new = Window::new(
            look.clone(),
            options.heading(),
            Box::new(text()?),
            glyphs.clone(),
            true,
        );
        let mut host = model.configure_window(new);
        host.set_menu_bar(model.menu_bar());
        let ((mut page, dialog), said) = strings::heard(lang, || {
            model.update_window(&mut host, (width, height), true);
            let page = crate::window_loop::page(options.heading(), model, &look);
            let dialog = model
                .dialog()
                .and_then(|d| Some(d.own()?.content?(model, &look)));
            (page, dialog)
        });
        let state = host.lay_out(page.clone(), (width.into(), height.into()));
        for f in state.audit_layout(&said, width.into()) {
            say(format!("[{lang}] {f}"));
        }
        for (key, name, size) in state.audit_glyphs() {
            if glyphs.clone().get(name, size).is_none() {
                say(format!("no icon is called {name} ({})", key.0));
            }
        }
        let narrow = NARROW.min(width.into());
        let small = strings::heard(lang, || {
            model.update_window(&mut host, (narrow as u32, height), true);
            crate::window_loop::page(options.heading(), model, &look)
        });
        for f in host
            .lay_out(small.0, (narrow, height.into()))
            .audit_layout(&BTreeSet::new(), narrow)
        {
            say(format!("[{lang}] {f}, in a window {narrow} wide"));
        }
        if let Some(form) = &dialog {
            page.content = form.clone();
            page.foot = None;
            let mut host = Window::new(
                look.clone(),
                options.heading(),
                Box::new(text()?),
                glyphs.clone(),
                true,
            );
            for f in host
                .lay_out(page.clone(), (DIALOG, height.into()))
                .audit_layout(&said, DIALOG)
            {
                say(format!("[{lang}] in its dialog, {f}"));
            }
        }
        // What a control does is the same in every language.
        if n > 0 {
            continue;
        }
        model.update_window(&mut host, (width, height), true);
        let page = crate::window_loop::page(options.heading(), model, &look);
        let mut parts: Vec<(&Node, f64)> = vec![(&page.content, width.into())];
        if model.sidebar(&look).is_some() {
            parts.push((&page.sidebar, look.frame.sidebar));
        }
        parts.extend(page.foot.iter().map(|foot| (foot, f64::from(width))));
        parts.extend(dialog.iter().map(|form| (form, DIALOG)));
        let mut text = text()?;
        for (tree, wide) in parts {
            for rules in [audit::focus, audit::pointer] {
                let tried = rules(tree, wide, &look.tokens, &look.types, &mut text);
                tried.broken.into_iter().for_each(&mut say);
            }
        }
    }
    Ok(found)
}

/// The checks of an app, as two of its tests: `the_code_follows_the_kit` reads its code, and
/// `every_window_works` opens it as each of the models named, in each language of
/// `nk::strings!`. Written once, in `main.rs`, after `nk::strings!`:
///
/// ```ignore
/// nk::check_app!(window(), {
///     "empty" => App::default(),
///     "with notes" => App { notes: some(), ..App::default() },
/// });
/// ```
///
/// Name a model for each page, for nothing and for much, and for each dialog of its own open.
#[macro_export]
macro_rules! check_app {
    ($options:expr, { $($what:expr => $model:expr),+ $(,)? }) => {
        #[cfg(test)]
        mod nidara_check {
            use super::*;

            #[test]
            fn the_code_follows_the_kit() {
                let written_in = STRINGS.codes()[0];
                $crate::check::none($crate::check::source(env!("CARGO_MANIFEST_DIR"), written_in));
            }
            #[test]
            fn every_window_works() {
                let mut found = ::std::vec::Vec::new();
                $(found.extend($crate::check::window(
                    $what,
                    &$options,
                    &mut $model,
                    &STRINGS.codes(),
                ));)+
                $crate::check::none(found);
            }
        }
    };
}

/// Stops a test with everything there is to mend, one thing to a line.
pub fn none(found: Vec<String>) {
    assert!(
        found.is_empty(),
        "{} to mend:\n  {}\n",
        found.len(),
        found.join("\n  ")
    );
}

#[cfg(test)]
mod tests;
