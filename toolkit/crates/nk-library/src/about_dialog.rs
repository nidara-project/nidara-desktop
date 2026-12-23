// SPDX-License-Identifier: LGPL-3.0-or-later
//! An app's About (`nk::assemblies::About`; `Gtk.AboutDialog`, AppKit's standard About
//! panel): its icon and name, its version, a line on what it is, a link to its website,
//! facts in rows beside one shared column of names (a machine's, for a desktop's About),
//! and its copyright and licence. A level 3 assembly of kit pieces only (VIEW.md §36): the
//! content of a window of its own (`content`, in `nk::run_window`), or a dialog over the
//! app's window (`show`).
use crate::system_words;
use nk_view::dialogs::{Dialog, DialogAnswer, DialogButton, DialogContent, DialogUpdate};
use nk_view::{
    Activated, Align, Button, Column, Image, Ink, Key, Label, Link, Node, Padding, Row, Separator,
    Space, Type, Weight, Window, WindowContent, WindowStyle,
};
use nk_view::{DialogHost, WindowDialog, WindowModel, window_dialog};

use nk_wayland::Surface;

/// Localizable strings for an About.
pub struct AboutLabels {
    /// The dialog's title ("About Files").
    pub title: String,
    pub close: String,
    /// What a fact with no value shows.
    pub unknown: String,
}
impl AboutLabels {
    /// The desktop's own words, in the session's language, for the app called `name`.
    pub fn system(name: &str) -> Self {
        let text = system_words();
        Self {
            title: text("dialogs.about", "About {name}").replace("{name}", name),
            close: text("settings.window.close", "Close"),
            unknown: text("settings.about.unavailable", "Not available"),
        }
    }
}
impl Default for AboutLabels {
    fn default() -> Self {
        Self {
            title: "About".into(),
            close: "Close".into(),
            unknown: "Unknown".into(),
        }
    }
}

/// What an About shows. Only the name is required.
#[must_use]
pub struct About {
    name: String,
    icon: Option<String>,
    version: Option<String>,
    description: Option<String>,
    website: Option<(String, String)>,
    details: Vec<Vec<(String, String)>>,
    copyright: Option<String>,
    license: Option<String>,
    action: Option<(String, String)>,
    labels: AboutLabels,
}
/// The icon's side.
const ICON: f64 = 72.;

impl About {
    pub fn new(name: impl Into<String>) -> Self {
        let name = name.into();
        Self {
            labels: AboutLabels::system(&name),
            name,
            icon: None,
            version: None,
            description: None,
            website: None,
            details: vec![],
            copyright: None,
            license: None,
            action: None,
        }
    }
    /// Its icon: a name in the application or interface icon theme, or a glyph the app
    /// registered with its window. A dialog leaves no room for one that is not found.
    pub fn icon(mut self, name: impl Into<String>) -> Self {
        self.icon = Some(name.into());
        self
    }
    pub fn version(mut self, version: impl Into<String>) -> Self {
        self.version = Some(version.into());
        self
    }
    /// A line on what it is.
    pub fn description(mut self, text: impl Into<String>) -> Self {
        self.description = Some(text.into());
        self
    }
    /// A link to its website (`nk::Link`): what it says, and the address.
    pub fn website(mut self, label: impl Into<String>, uri: impl Into<String>) -> Self {
        self.website = Some((label.into(), uri.into()));
        self
    }
    /// A group of facts, each a name and its value; an empty value shows the `unknown` label.
    /// Groups are divided by a line, and all names share one column.
    pub fn details(mut self, facts: Vec<(String, String)>) -> Self {
        if !facts.is_empty() {
            self.details.push(facts);
        }
        self
    }
    pub fn copyright(mut self, text: impl Into<String>) -> Self {
        self.copyright = Some(text.into());
        self
    }
    /// Its licence, in a line ("GNU General Public License, version 3 or later").
    pub fn license(mut self, text: impl Into<String>) -> Self {
        self.license = Some(text.into());
        self
    }
    /// One button more ("More Information…"), reporting `action`: in its own window, below
    /// the facts; as a dialog, beside Close, ending it with `DialogAnswer::Button(action)`.
    pub fn action(mut self, label: impl Into<String>, action: impl Into<String>) -> Self {
        self.action = Some((label.into(), action.into()));
        self
    }
    pub fn labels(mut self, labels: AboutLabels) -> Self {
        self.labels = labels;
        self
    }

    /// Its content, for a window of its own: the action, if any, is a button in it.
    pub fn content(&self, _: &WindowStyle) -> Node {
        self.body(true)
    }

    /// Shows it over `host`'s window, opened from `launcher`, until it is closed or its
    /// action is pressed.
    pub fn show(
        mut self,
        host: &mut Window,
        window: &mut Surface,
        launcher: &Key,
        updates: impl FnMut() -> Result<DialogUpdate, String>,
        parent_page: impl FnMut(&Window) -> WindowContent,
    ) -> Result<DialogAnswer, String> {
        self.icon = self.icon.filter(|name| host.has_icon(name, ICON));
        let spec = Dialog {
            title: self.labels.title.clone(),
            close_label: self.labels.close.clone(),
            buttons: vec![],
        };
        let mut draft = Draft {
            about: self,
            updates,
        };
        host.run_dialog(window, launcher, spec, &mut draft, parent_page)
    }

    /// It, over a window of `nk::run_window`: return it from `WindowModel::dialog`. `launcher`
    /// is the control that asked. `closed` ends it, with the button of its `action` if that
    /// was what closed it.
    pub fn over<M: WindowModel>(
        self,
        launcher: impl Into<Key>,
        closed: impl FnOnce(&mut M, DialogAnswer) + 'static,
    ) -> WindowDialog<M> {
        window_dialog(launcher, move |at: DialogHost<'_, M>| {
            let answer = self.show(at.host, at.window, at.launcher, at.updates, at.page)?;
            at.model.change(|m| closed(m, answer));
            Ok(())
        })
    }

    fn body(&self, own_window: bool) -> Node {
        let mut brand = vec![];
        if let Some(icon) = &self.icon {
            // The app's own art in its colours; else the glyph of that name.
            let mark = Image::new("about/mark", icon, ICON).app_theme(icon);
            brand.push(mark.into());
        }
        brand.push(
            Label::new("about/name", &self.name)
                .style((Type::Title3, Weight::Bold))
                .into(),
        );
        if let Some(v) = &self.version {
            brand.push(Label::new("about/version", v).ink(Ink::Secondary).into());
        }
        if let Some(d) = &self.description {
            brand.push(Label::new("about/description", d).wrap().into());
        }
        if let Some((label, uri)) = &self.website {
            brand.push(Link::new("about/website", label, uri).into());
        }
        let mut parts = vec![
            Column::new("about/brand", brand)
                .align(Align::Center)
                .gap(Space::S2)
                .into(),
        ];
        if !self.details.is_empty() {
            parts.push(self.facts());
        }
        let legal: Vec<Node> = [("copyright", &self.copyright), ("license", &self.license)]
            .into_iter()
            .filter_map(|(id, text)| {
                text.as_ref().map(|t| {
                    Label::new(format!("about/{id}"), t)
                        .style(Type::Caption)
                        .ink(Ink::Secondary)
                        .wrap()
                        .into()
                })
            })
            .collect();
        if !legal.is_empty() {
            parts.push(
                Column::new("about/legal", legal)
                    .align(Align::Center)
                    .gap(Space::S1)
                    .into(),
            );
        }
        if own_window && let Some((label, action)) = &self.action {
            parts.push(
                Column::new(
                    "about/actions",
                    vec![Button::new("about/more", label, action).into()],
                )
                .align(Align::Center)
                .into(),
            );
        }
        Column::new("about/card", parts).gap(Space::S4).into()
    }

    /// The facts: every name in one column as wide as the widest, every value wrapping beside
    /// it, a line between groups.
    fn facts(&self) -> Node {
        let names: Vec<String> = self
            .details
            .iter()
            .flatten()
            .map(|(n, _)| n.clone())
            .collect();
        let mut rows = vec![];
        let mut i = 0;
        for (g, group) in self.details.iter().enumerate() {
            if g > 0 {
                rows.push(Separator::new(format!("about/divider/{g}")).into());
            }
            for (name, value) in group {
                let value = if value.is_empty() {
                    &self.labels.unknown
                } else {
                    value
                };
                rows.push(
                    Row::new(
                        format!("about/row/{i}"),
                        vec![
                            Label::new(format!("about/key/{i}"), name)
                                .style((Type::Caption, Weight::Medium))
                                .room(names.clone())
                                .ink(Ink::Secondary)
                                .into(),
                            Node::from(
                                Label::new(format!("about/value/{i}"), value)
                                    .style(Type::Caption)
                                    .wrap(),
                            )
                            .grow(),
                        ],
                    )
                    .align(Align::Start)
                    .gap(Space::S2)
                    .into(),
                );
                i += 1;
            }
        }
        // Centred under the name, as wide as its facts need.
        Node::from(
            Column::new("about/specs", rows)
                .gap(Space::S2)
                .padding(Padding::symmetric(Space::S2, Space::S4)),
        )
        .across(Align::Center)
    }
}

struct Draft<U> {
    about: About,
    updates: U,
}
impl<U: FnMut() -> Result<DialogUpdate, String>> DialogContent for Draft<U> {
    fn content(&mut self, _: &Window) -> Node {
        self.about.body(false)
    }
    fn activated(&mut self, _action: Activated) -> Result<(), String> {
        Ok(())
    }
    fn buttons(&self) -> Option<Vec<DialogButton>> {
        Some(
            self.about
                .action
                .iter()
                .map(|(label, action)| DialogButton::new(action.clone(), label.clone()))
                .collect(),
        )
    }
    fn respond(&mut self, _answer: &DialogAnswer, _button: Option<&str>) -> Result<bool, String> {
        Ok(true)
    }
    fn poll(&mut self) -> Result<DialogUpdate, String> {
        (self.updates)()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nk_platform::material::panel::PanelMaterial;
    use nk_view::ViewState;
    use std::time::Instant;

    fn look() -> WindowStyle {
        let glass =
            serde_json::from_str(include_str!("../../nk-platform/tests/fixtures/glass.json"))
                .unwrap();
        WindowStyle {
            tokens: nk_view::testing::tokens(),
            types: nk_view::testing::types(),
            control_center: PanelMaterial::load(&glass, "panel", true, false).unwrap(),
            panel: PanelMaterial::load(&glass, "panel", true, false).unwrap(),
            frame: nk_view::testing::frame_style(),
            background: [0.; 3],
            dark: true,
        }
    }
    fn lay(look: &WindowStyle, view: &Node) -> ViewState {
        let mut s = ViewState::new(100);
        s.layout(
            view,
            (460., 900.),
            1.,
            look.tokens.with_types(&look.types),
            &mut nk_view::testing::backend(),
            Instant::now(),
        );
        assert!(
            s.component_errors().is_empty(),
            "{:?}",
            s.component_errors()
        );
        s
    }
    fn about() -> About {
        About::new("Files")
            .version("2.1")
            .description("Find and arrange your files.")
            .website("Website", "https://example.org/files")
            .details(vec![
                ("Device".into(), "Workstation".into()),
                ("Memory".into(), String::new()),
            ])
            .details(vec![("System".into(), "Arch Linux".into())])
            .copyright("© 2026 The Files authors")
            .license("GNU General Public License, version 3 or later")
            .action("Credits", "credits")
    }

    #[test]
    fn an_about_lays_its_facts_beside_one_column_and_a_reader_hears_its_link() {
        let look = look();
        let mut s = lay(&look, &about().content(&look));
        let x = s.rect(&"about/value/0".into()).unwrap()[0];
        for i in 1..3 {
            assert_eq!(s.rect(&format!("about/value/{i}").into()).unwrap()[0], x);
        }
        assert!(
            s.rect(&"about/divider/1/line".into()).is_some(),
            "a line between the groups"
        );
        let tree = s.semantics(nk_a11y::Node::new(1, nk_a11y::Role::Window, "W"), 2);
        let said = |name: &str| tree.nodes.values().find(|n| n.name == name).map(|n| n.role);
        let unknown = AboutLabels::system("Files").unknown;
        assert_eq!(said(&unknown), Some(nk_a11y::Role::Label), "an empty fact");
        assert_eq!(said("Website"), Some(nk_a11y::Role::Link));
        assert_eq!(
            said("Credits"),
            Some(nk_a11y::Role::Button),
            "in its own window"
        );
        assert_eq!(said("© 2026 The Files authors"), Some(nk_a11y::Role::Label));
    }

    #[test]
    fn as_a_dialog_its_action_is_a_response_beside_close() {
        let draft = Draft {
            about: about(),
            updates: || Ok(DialogUpdate::default()),
        };
        let buttons = draft.buttons().unwrap();
        assert_eq!(buttons.len(), 1);
        assert_eq!(
            (buttons[0].id.as_str(), buttons[0].label.as_str()),
            ("credits", "Credits")
        );
        let look = look();
        let s = lay(&look, &draft.about.body(false));
        assert!(
            s.rect(&"about/more".into()).is_none(),
            "not in the body too"
        );
        assert!(s.rect(&"about/name".into()).is_some());
    }
}
