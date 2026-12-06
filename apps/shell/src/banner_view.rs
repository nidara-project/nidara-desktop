// SPDX-License-Identifier: GPL-3.0-or-later
//! The banners on nk-view (#1186 point 1): each notice as it arrives, as the kit's
//! notification card (`nk::NotificationCard`, the centre's own), stacked down the right of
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
use nk::{Activated, Frame, Key, KeyInput, Node, Space, Ticked, Tokens, ViewState};
use nk_render::Canvas;
use nk_text::TextStyle;
use nk_wayland::{Group, Pane, Shadow, Tone};
use std::{collections::HashMap, sync::Arc, time::Instant};

/// Region ids of the banners' controls start here, clear of the centre's and the CC's.
const REGIONS: u32 = 90_000;
/// The banners' semantic ids start here (the old cards' base), clear of every other part of
/// the bar.
pub const FIRST_ID: u64 = 1 << 60;

pub struct View {
    pub state: ViewState,
    tokens: Option<Tokens>,
    types: Option<nk::TypeScale>,
    appearance: Option<nk_platform::portal::Appearance>,
    banners: Arc<Vec<Banner>>,
    /// The room the banners stack in, on the bar's surface.
    bounds: [f64; 4],
    /// What the last painted frame declared: `glass` reads it after `paint`.
    last: Frame,
    /// Which control each semantic id published is.
    ids: HashMap<u64, Key>,
}

impl Default for View {
    fn default() -> Self {
        Self {
            state: ViewState::new(REGIONS),
            tokens: None,
            types: None,
            appearance: None,
            banners: Arc::default(),
            bounds: [0.; 4],
            last: Frame::default(),
            ids: HashMap::new(),
        }
    }
}

impl View {
    /// The banners, newest last as the hub orders them, one card each.
    fn view(&self, tokens: &Tokens, text: &TextStyle, now: u64) -> Node {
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
        look: &mut Look,
        banners: Arc<Vec<Banner>>,
        bounds: [f64; 4],
        scale: f64,
    ) {
        if self.appearance.as_ref() != Some(&look.appearance) {
            self.appearance = Some(look.appearance.clone());
            self.types = nk::TypeScale::load(&look.exports, &look.appearance)
                .map_err(|e| eprintln!("nidara-shell: the banners have no type scale: {e}"))
                .ok();
            self.tokens = nc_view::tokens(&look.exports, &look.appearance)
                .map_err(|e| eprintln!("nidara-shell: the banners have no tokens: {e}"))
                .ok()
                .filter(|_| self.types.is_some());
            self.state
                .set_reduced_motion(look.appearance.reduced_motion);
        }
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();
        let text = look.base.clone();
        self.lay(&mut look.text, &text, banners, bounds, scale, now);
    }

    fn lay(
        &mut self,
        text: &mut dyn nk_text::TextBackend,
        style: &TextStyle,
        banners: Arc<Vec<Banner>>,
        bounds: [f64; 4],
        scale: f64,
        now: u64,
    ) {
        self.banners = banners;
        self.bounds = bounds;
        let (Some(tokens), Some(types)) = (self.tokens.as_ref(), self.types.as_ref()) else {
            return;
        };
        let view = self.view(tokens, style, now);
        self.state.layout_in(
            &view,
            bounds,
            scale,
            tokens.with_types(types),
            text,
            Instant::now(),
        );
    }

    /// A frame of motion (a swipe, a hover's wash); Some when anything changed.
    pub fn tick(&mut self, text: &mut dyn nk_text::TextBackend) -> Option<Ticked> {
        let (tokens, types) = (self.tokens.as_ref()?, self.types.as_ref()?);
        self.state.animating().then(|| {
            self.state
                .tick(tokens.with_types(types), text, Instant::now())
        })
    }

    pub fn animating(&self) -> bool {
        !self.banners.is_empty() && self.state.animating()
    }

    /// Each banner's card on the surface, by its notice: the input region, and what the
    /// pointer is over.
    pub fn cards(&self) -> Vec<(u64, [f64; 4])> {
        self.state
            .placed()
            .iter()
            .filter_map(|p| {
                let i = p.key.0.strip_prefix('b')?.strip_suffix("/pane")?;
                Some((i.parse().ok()?, p.rect))
            })
            .filter(|(i, _)| self.banners.iter().any(|b| b.instance == *i))
            .collect()
    }

    /// The banner under `p`.
    pub fn at(&self, p: (f64, f64)) -> Option<u64> {
        self.cards()
            .into_iter()
            .rev()
            .find(|(_, r)| crate::notification_card::inside(*r, p))
            .map(|(i, _)| i)
    }

    /// The banner holding the focus, when one does.
    pub fn focused(&self) -> Option<u64> {
        let key = self.state.focus()?;
        let i = key.0.strip_prefix('b')?.split('/').next()?;
        i.parse().ok()
    }

    pub fn key(&mut self, k: KeyInput) -> Option<Activated> {
        self.state.key(k)
    }

    /// The focus leaves the banners.
    pub fn blur(&mut self) {
        self.state.blur();
    }

    /// The panes and regions for Hyalo, from the frame `paint` declared.
    pub fn glass(&self, tone: Tone, shadow: Shadow) -> (Vec<Group>, Vec<nk_wayland::StateRegion>) {
        (self.last.groups(tone, shadow), self.last.states.clone())
    }

    /// The first pane the last frame declared: the material's base when the bar's own
    /// capsules are hidden.
    pub fn first_pane(&self) -> Option<Pane> {
        self.last.panes.first().map(|p| p.pane)
    }

    /// The kit's paint, then each card's artwork in its slot. Declares this frame's panes and
    /// regions (`glass` reads them), and paints without the material protocol the washes too
    /// (D5).
    pub fn paint(
        &mut self,
        c: &mut Canvas,
        icons: &mut dyn FnMut(&str, f64) -> Option<Arc<nk_icons::Icon>>,
        art: &Artwork<'_>,
        material: bool,
    ) -> Result<(), String> {
        let (Some(tokens), Some(types)) = (self.tokens.as_ref(), self.types.as_ref()) else {
            return Ok(());
        };
        self.last = self.state.frame(tokens, Instant::now());
        self.state.paint(
            c,
            tokens.with_types(types),
            icons,
            (!material).then_some(&self.last),
        )?;
        nc_view::paint_artwork(&self.state, &self.banners, c, art, tokens);
        Ok(())
    }

    /// The banners' nodes, each card a notification (an alert when urgent) a reader is told
    /// of as it appears, to go straight under the bar's root.
    pub fn semantics(&mut self) -> nk_a11y::Tree {
        let root = nk_a11y::Node::new(FIRST_ID - 1, nk_a11y::Role::Panel, "");
        let tree = self.state.semantics(root, FIRST_ID);
        self.ids = self.state.semantic_keys();
        tree
    }

    /// A reader's request on one of the banners' controls: None when the id is not theirs;
    /// else what an activation asks for, if anything.
    pub fn request(&mut self, id: u64, activate: bool) -> Option<Option<Activated>> {
        let key = self.ids.get(&id)?.clone();
        Some(self.state.request(&key, activate))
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
        .map(|a| nk::NotificationAction {
            key: format!("b{i}/act/{}", a.id).into(),
            label: a.label.clone(),
            action: format!("act:{i}:{c}:{}", a.id),
        })
        .collect();
    let mut card =
        nk::NotificationCard::new(format!("b{i}"), title, age, &tokens.notification, text)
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

    fn laid(banners: Vec<Banner>) -> Option<View> {
        let tokens = nc_view::exported_tokens()?;
        let types = nc_view::exported_types()?;
        let mut v = View {
            tokens: Some(tokens),
            types: Some(types),
            ..View::default()
        };
        let mut text =
            nk_text::ParleyBackend::new(Arc::new(nk_text::FontSet::discover_required().unwrap()))
                .unwrap();
        v.lay(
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
        let tree = v.semantics();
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
        let id = *v.ids.iter().find(|(_, k)| k.0 == "b1/act/key3").unwrap().0;
        let a = v.request(id, true).unwrap().unwrap();
        assert_eq!(act(&a), Some((1, 1, Target::Action("key3".into()))));
    }

    #[test]
    fn the_cards_stack_down_the_right_and_only_they_take_the_pointer() {
        let Some(v) = laid(vec![banner(1, 0, false), banner(2, 2, false)]) else {
            return;
        };
        let cards = v.cards();
        assert_eq!(cards.len(), 2);
        let (a, b) = (cards[0].1, cards[1].1);
        assert_eq!((a[0], a[2]), (900., 360.));
        assert!(b[1] >= a[1] + a[3] + 8., "{a:?} {b:?}");
        assert_eq!(v.at((1000., a[1] + 10.)), Some(1));
        assert_eq!(
            v.at((1000., a[1] + a[3] + 4.)),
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
