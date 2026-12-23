// SPDX-License-Identifier: GPL-3.0-or-later
//! The banners on nk-view (#1186 point 1): each notice as it arrives, as the kit's
//! notification card (`nk::shell::NotificationCard`, the centre's own), stacked down the right of
//! the output under the bar. This module only builds the view from the banners and says what
//! an activation means; hover, press, swipe, focus, the regions and what a reader hears are
//! the kit's. Their timers, and holding them while one is under the pointer, are the hub's.
use crate::{
    nc,
    nc_view::{self, plain, thumbnail},
    notification_card::{Artwork, Target},
    notifications::Banner,
    popup::Look,
};
use nk::shell::prelude::*;
use nk::shell::{HostView, KeyInput, Ticked};
use nk::{Activated, Key, Node, Space, Tokens};
use nk_render::Canvas;
use nk_text::TextStyle;
use nk_wayland::{Group, Pane, Shadow, Tone};
use std::sync::Arc;

/// Region ids of the banners' controls start here, clear of the centre's and the CC's.
pub const REGIONS: u32 = 90_000;
/// The banners' semantic ids start here (the old cards' base), clear of every other part of
/// the bar.
pub const FIRST_ID: u64 = 1 << 60;

/// The banners' view on the bar's surface: the kit's `HostView` does the layout, motion,
/// input, reader nodes, glass and paint; this only builds its tree.
#[derive(Default)]
pub struct View {
    appearance: Option<nk_platform::portal::Appearance>,
    banners: Arc<Vec<Banner>>,
}

impl View {
    /// The banners, newest last as the hub orders them, one card each.
    fn tree(&self, tokens: &Tokens, text: &TextStyle, now: u64) -> Node {
        nk::Column::new(
            "banners",
            self.banners
                .iter()
                .map(|b| card(b, tokens, text, now))
                .collect(),
        )
        .gap(Space::S4)
        .into()
    }

    /// Rebuilds the view from the banners and lays it out in `bounds`.
    pub fn refresh(
        &mut self,
        view: &mut HostView,
        look: &mut Look,
        banners: Arc<Vec<Banner>>,
        bounds: [f64; 4],
        scale: f64,
    ) {
        if self.appearance.as_ref() != Some(&look.appearance) {
            self.appearance = Some(look.appearance.clone());
            let types = nk::TypeScale::load(&look.exports, &look.appearance)
                .map_err(|e| eprintln!("nidara-shell: the banners have no type scale: {e}"));
            let tokens = nc_view::tokens(&look.exports, &look.appearance)
                .map_err(|e| eprintln!("nidara-shell: the banners have no tokens: {e}"));
            match (tokens, types) {
                (Ok(t), Ok(ty)) => view.set_style(t, ty, look.appearance.reduced_motion),
                _ => view.clear_style(),
            }
        }
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();
        let text = look.base.clone();
        self.lay(view, &mut look.text, &text, banners, bounds, scale, now);
    }

    #[allow(clippy::too_many_arguments)]
    fn lay(
        &mut self,
        view: &mut HostView,
        text: &mut dyn nk_text::TextBackend,
        style: &TextStyle,
        banners: Arc<Vec<Banner>>,
        bounds: [f64; 4],
        scale: f64,
        now: u64,
    ) {
        self.banners = banners;
        let Some(tokens) = view.tokens() else {
            return;
        };
        let tree = self.tree(tokens, style, now);
        view.show(&tree, bounds, scale, text);
    }

    /// A frame of motion (a swipe, a hover's wash); Some when anything changed.
    pub fn tick(
        &mut self,
        view: &mut HostView,
        text: &mut dyn nk_text::TextBackend,
    ) -> Option<Ticked> {
        view.tick(text)
    }

    pub fn animating(&self, view: &HostView) -> bool {
        !self.banners.is_empty() && view.animating()
    }

    /// Each banner's card on the surface, by its notice: the input region, and what the
    /// pointer is over.
    pub fn cards(&self, view: &HostView) -> Vec<(u64, [f64; 4])> {
        view.panes()
            .filter_map(|(key, rect)| {
                let i = key.0.strip_prefix('b')?.strip_suffix("/pane")?;
                Some((i.parse().ok()?, rect))
            })
            .filter(|(i, _)| self.banners.iter().any(|b| b.instance == *i))
            .collect()
    }

    /// The banner under `p`.
    pub fn at(&self, view: &HostView, p: (f64, f64)) -> Option<u64> {
        self.cards(view)
            .into_iter()
            .rev()
            .find(|(_, r)| crate::notification_card::inside(*r, p))
            .map(|(i, _)| i)
    }

    /// The banner holding the focus, when one does.
    pub fn focused(&self, view: &HostView) -> Option<u64> {
        let key: &Key = view.state().focus()?;
        let i = key.0.strip_prefix('b')?.split('/').next()?;
        i.parse().ok()
    }

    pub fn key(&mut self, view: &mut HostView, k: KeyInput) -> Option<Activated> {
        view.key(k)
    }

    /// The focus leaves the banners.
    pub fn blur(&mut self, view: &mut HostView) {
        view.blur();
    }

    /// The panes and regions for Hyalo, from the frame `paint` declared.
    pub fn glass(
        &self,
        view: &HostView,
        tone: Tone,
        shadow: Shadow,
    ) -> (Vec<Group>, Vec<nk_wayland::StateRegion>) {
        view.glass(tone, shadow)
    }

    /// The first pane the last frame declared: the material's base when the bar's own
    /// capsules are hidden.
    pub fn first_pane(&self, view: &HostView) -> Option<Pane> {
        view.first_pane()
    }

    /// The kit's paint, then each card's artwork in its slot.
    pub fn paint(
        &mut self,
        view: &mut HostView,
        c: &mut Canvas,
        icons: &mut dyn FnMut(&str, f64) -> Option<Arc<nk_icons::Icon>>,
        art: &Artwork<'_>,
        material: bool,
    ) -> Result<(), String> {
        view.paint(c, icons, material)?;
        if let Some(tokens) = view.tokens() {
            nc_view::paint_artwork(view.state(), &self.banners, c, art, tokens);
        }
        Ok(())
    }

    /// The banners' nodes, each card a notification (an alert when urgent) a reader is told
    /// of as it appears, to go straight under the bar's root.
    pub fn semantics(&mut self, view: &mut HostView) -> nk_a11y::Tree {
        let root = nk_a11y::Node::new(FIRST_ID - 1, nk_a11y::Role::Panel, "");
        view.semantics(root, FIRST_ID)
    }

    /// A reader's request on one of the banners' controls: None when the id is not theirs;
    /// else what an activation asks for, if anything.
    pub fn request(
        &mut self,
        view: &mut HostView,
        id: u64,
        activate: bool,
    ) -> Option<Option<Activated>> {
        view.request(id, activate)
    }
}

/// What an activation of a card asks for: its notice, the content it was for, and which
/// part. The centre's cards report the same.
pub fn act(a: &Activated) -> Option<(u64, u64, Target)> {
    let s = a.action.as_str();
    let pair = |rest: &str| -> Option<(u64, u64)> {
        let mut it = rest.splitn(2, ':');
        Some((it.next()?.parse().ok()?, it.next()?.parse().ok()?))
    };
    if let Some((i, c)) = s.strip_prefix("open:").and_then(pair) {
        return Some((i, c, Target::Body));
    }
    if let Some((i, c)) = s.strip_prefix("close:").and_then(pair) {
        return Some((i, c, Target::Close));
    }
    let mut it = s.strip_prefix("act:")?.splitn(3, ':');
    let (i, c, id) = (it.next()?, it.next()?, it.next()?);
    Some((i.parse().ok()?, c.parse().ok()?, Target::Action(id.into())))
}

/// One banner: the centre's card, its actions shown, told to a reader as it appears.
fn card(b: &Banner, tokens: &Tokens, text: &TextStyle, now: u64) -> Node {
    let (i, c) = (b.instance, b.content);
    let app = b.notice.app_name.clone();
    let summary = plain(&b.notice.summary);
    let body = plain(&b.notice.body);
    let title = if summary.is_empty() {
        app.clone()
    } else {
        summary
    };
    // A reader hears the app with the title, as the bar's cards always said.
    let name = if app.is_empty() || app == title {
        title.clone()
    } else {
        format!("{app}: {title}")
    };
    let age = nc::age(b.notice.time, now);
    let error = crate::i18n::text(&b.error);
    let said = [age.clone(), body.clone(), error.clone()]
        .into_iter()
        .filter(|t| !t.is_empty())
        .collect::<Vec<_>>()
        .join(", ");
    let actions = b
        .notice
        .actions
        .iter()
        .filter(|a| a.id != "default" && !a.label.is_empty())
        .map(|a| nk::shell::NotificationAction {
            key: format!("b{i}/act/{}", a.id).into(),
            label: a.label.clone(),
            action: format!("act:{i}:{c}:{}", a.id),
        })
        .collect();
    let style = tokens.notification();
    let mut card = nk::shell::NotificationCard::new(format!("b{i}"), title, age, &style, text)
        .body(body)
        .error(error)
        .description(said)
        .open(format!("open:{i}:{c}"), name)
        .close(
            format!("close:{i}:{c}"),
            crate::i18n::text("shell.nc.close-notification"),
        )
        .actions(actions)
        .actions_shown()
        .announced(b.notice.critical());
    if thumbnail(b).is_some() {
        card = card.thumbnail();
    }
    card.into()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A view and the host view it lays out into, as the bar's host holds them.
    struct Laid {
        m: View,
        view: HostView,
    }
    impl std::ops::Deref for Laid {
        type Target = View;
        fn deref(&self) -> &View {
            &self.m
        }
    }
    impl std::ops::DerefMut for Laid {
        fn deref_mut(&mut self) -> &mut View {
            &mut self.m
        }
    }

    fn banner(id: u32, actions: usize, critical: bool) -> Banner {
        let actions: Vec<_> = (0..actions)
            .map(|n| serde_json::json!({"id": format!("key{n}"), "label": format!("action{n}")}))
            .collect();
        Banner {
            notice: crate::notifications::Notice::parse(
                &serde_json::json!({
                    "id": id, "app_name": "Mail", "summary": "A card", "body": "Its body",
                    "hints": {"urgency": if critical { 2 } else { 1 }},
                    "actions": actions,
                })
                .to_string(),
            )
            .unwrap(),
            instance: id as u64,
            content: 1,
            output: "a".into(),
            deadline: None,
            hovered: false,
            error: String::new(),
        }
    }

    fn laid(banners: Vec<Banner>) -> Option<Laid> {
        let tokens = nc_view::exported_tokens()?;
        let types = nc_view::exported_types()?;
        let mut v = Laid {
            m: View::default(),
            view: HostView::new(REGIONS),
        };
        v.view.set_style(tokens, types, false);
        let mut text =
            nk_text::ParleyBackend::new(Arc::new(nk_text::FontSet::discover_required().unwrap()))
                .unwrap();
        v.m.lay(
            &mut v.view,
            &mut text,
            &TextStyle::default(),
            Arc::new(banners),
            [900., 48., 360., 600.],
            1.,
            0,
        );
        Some(v)
    }

    #[test]
    fn every_action_is_a_button_and_a_reader_is_told_of_each_card() {
        let Some(mut v) = laid(vec![banner(1, 8, false), banner(2, 0, true)]) else {
            return;
        };
        let tree = v.m.semantics(&mut v.view);
        let roles: Vec<_> = tree
            .nodes
            .values()
            .filter(|n| matches!(n.role, nk_a11y::Role::Notification | nk_a11y::Role::Alert))
            .map(|n| (n.role, n.name.as_str()))
            .collect();
        assert_eq!(
            roles,
            [
                (nk_a11y::Role::Notification, "Mail: A card"),
                (nk_a11y::Role::Alert, "Mail: A card"),
            ]
        );
        let actions = tree
            .nodes
            .values()
            .filter(|n| n.role == nk_a11y::Role::Button && n.name.starts_with("action"))
            .count();
        assert_eq!(actions, 8, "every declared action is reachable");
        // Each card's action reaches the bar as its notice and key.
        let ids = v.view.state().semantic_keys();
        let id = *ids.iter().find(|(_, k)| k.0 == "b1/act/key3").unwrap().0;
        let a = v.m.request(&mut v.view, id, true).unwrap().unwrap();
        assert_eq!(act(&a), Some((1, 1, Target::Action("key3".into()))));
    }

    #[test]
    fn the_cards_stack_down_the_right_and_only_they_take_the_pointer() {
        let Some(v) = laid(vec![banner(1, 0, false), banner(2, 2, false)]) else {
            return;
        };
        let cards = v.m.cards(&v.view);
        assert_eq!(cards.len(), 2);
        let (a, b) = (cards[0].1, cards[1].1);
        assert_eq!((a[0], a[2]), (900., 360.));
        assert!(b[1] >= a[1] + a[3] + 8., "{a:?} {b:?}");
        assert_eq!(v.m.at(&v.view, (1000., a[1] + 10.)), Some(1));
        assert_eq!(
            v.m.at(&v.view, (1000., a[1] + a[3] + 4.)),
            None,
            "the gap is not a card"
        );
    }

    #[test]
    fn a_card_reports_its_notice_content_and_part() {
        let a = |s: &str| Activated {
            key: Key::from("b3/card"),
            action: s.into(),
            value: None,
        };
        assert_eq!(act(&a("open:3:9")), Some((3, 9, Target::Body)));
        assert_eq!(act(&a("close:3:9")), Some((3, 9, Target::Close)));
        assert_eq!(
            act(&a("act:3:9:reply:now")),
            Some((3, 9, Target::Action("reply:now".into())))
        );
        assert_eq!(act(&a("item:3")), None);
    }
}
