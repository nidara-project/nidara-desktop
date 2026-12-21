// SPDX-License-Identifier: LGPL-3.0-or-later
use crate::host_view::requests::Transport;
use crate::{
    Host, HostView, Node, PasswordEntry, ReaderRevision, SearchEntry, ShellSurface, Takes, Value,
};
use nk_wayland::{Event, Key, Result, TextInput};

#[derive(Default)]
struct Clipboard {
    offered: Option<String>,
    refused: bool,
    wire: u64,
    input: TextInput,
    opened: Vec<String>,
}

impl Transport for Clipboard {
    fn copy(&mut self, text: String) -> Result<()> {
        if self.refused {
            return Err("unavailable".into());
        }
        self.offered = Some(text);
        Ok(())
    }
    fn paste(&mut self) -> Result<u64> {
        self.wire += 1;
        Ok(self.wire)
    }
    fn text_input(&mut self, input: TextInput) {
        self.input = input;
    }
    fn open_uri(&mut self, uri: String) -> Result<()> {
        self.opened.push(uri);
        Ok(())
    }
}

fn ctrl(letter: char) -> Key {
    Key {
        sym: letter as u32,
        text: String::new(),
        ctrl: true,
        shift: false,
        alt: false,
        serial: Some(1),
    }
}

fn search(value: &str) -> Node {
    SearchEntry::new("search", "Search", "query", value, "Clear").into()
}

fn show(view: &mut HostView, node: &Node) {
    view.set_style(crate::tests::tokens(), crate::tests::types(), true);
    assert!(view.show(node, [0., 0., 240., 45.], 1., &mut crate::tests::backend()));
}

fn layer() -> ShellSurface {
    let mut surface = ShellSurface::new("Apps", 100, ReaderRevision::Shape);
    let id = surface.view_id();
    show(surface.host_mut().view_mut(id), &search("kit"));
    surface.state_mut().request(&"search/input".into(), false);
    surface
}

#[test]
fn a_layer_root_is_as_large_as_the_room_it_shows_in() {
    let mut surface = ShellSurface::new("Apps", 100, ReaderRevision::Shape);
    surface.set_style(crate::tests::tokens(), crate::tests::types(), true);
    let room = [0., 0., 1280., 800.];
    let panel = [400., 200., 480., 400.];
    assert!(surface.show(
        &search("kit"),
        panel,
        room,
        1.,
        &mut crate::tests::backend()
    ));
    let tree = surface.semantic_tree();
    let b = &tree.nodes[&tree.root].bounds;
    assert_eq!([b.x, b.y, b.width, b.height], room);
}

#[test]
fn layer_waits_for_copy_before_cut_and_routes_the_wire_reply_and_clear() {
    let mut surface = layer();
    let mut io = Clipboard {
        refused: true,
        ..Default::default()
    };
    surface.route(&Event::Key(ctrl('a')), &mut io);
    let selection = (io.input.cursor, io.input.anchor);
    assert_ne!(selection.0, selection.1);
    let refused = surface.route(&Event::Key(ctrl('x')), &mut io);
    assert!(refused.taken && refused.activated.is_none());
    assert_eq!(io.input.text, "kit");
    assert_eq!((io.input.cursor, io.input.anchor), selection);
    assert!(io.offered.is_none());
    io.refused = false;
    let cut = surface.route(&Event::Key(ctrl('x')), &mut io);
    assert_eq!(io.offered.as_deref(), Some("kit"));
    let (id, a) = cut.activated.unwrap();
    assert_eq!(id, surface.view_id());
    assert_eq!(a.action, "query");
    assert_eq!(a.value, Some(Value::Text(String::new())));
    assert!(io.input.text.is_empty());
    assert!(
        surface
            .route(&Event::Key(ctrl('v')), &mut io)
            .activated
            .is_none()
    );
    let paste = Event::PasteReply {
        request: io.wire,
        text: io.offered.take(),
    };
    let (_, a) = surface.route(&paste, &mut io).activated.unwrap();
    assert_eq!(a.value, Some(Value::Text("kit".into())));
    assert!(surface.route(&paste, &mut io).activated.is_none());
    let [x, y, w, h] = surface.state().rect(&"search/clear".into()).unwrap();
    surface.route(&Event::Motion(x + w / 2., y + h / 2.), &mut io);
    let click = |pressed| Event::Button {
        button: 0x110,
        pressed,
        serial: 2,
        time: 0,
        modifiers: Default::default(),
    };
    surface.route(&click(true), &mut io);
    let clear = surface.route(&click(false), &mut io);
    let (_, a) = clear.activated.unwrap();
    assert_eq!(a.action, "query");
    assert_eq!(a.value, Some(Value::Text(String::new())));
    assert!(io.input.focused && io.input.text.is_empty());
    assert_eq!(surface.state().focus(), Some(&"search/input".into()));
    assert!(surface.state_mut().take_host_requests().is_empty());
}

#[test]
fn layer_retires_stale_cancelled_and_superseded_reads_even_with_the_same_key() {
    let mut surface = layer();
    let mut io = Clipboard::default();
    let start = Event::Key(ctrl('v'));
    let reply = |request| Event::PasteReply {
        request,
        text: Some("new".into()),
    };
    surface.route(&start, &mut io);
    surface.route(&start, &mut io);
    assert!(surface.route(&reply(1), &mut io).activated.is_none());
    assert!(surface.route(&reply(2), &mut io).activated.is_some());
    surface.route(&start, &mut io);
    surface.route(
        &Event::PasteReply {
            request: 3,
            text: None,
        },
        &mut io,
    );
    assert!(surface.route(&reply(3), &mut io).activated.is_none());
    surface.route(&start, &mut io);
    surface.route(&Event::Focus(false), &mut io);
    surface.route(&Event::Focus(true), &mut io);
    assert!(surface.route(&reply(4), &mut io).activated.is_none());
    surface.route(&start, &mut io);
    let id = surface.view_id();
    let view = surface.host_mut().view_mut(id);
    show(view, &Node::spacer("gone"));
    show(view, &search("kit"));
    view.state_mut().request(&"search/input".into(), false);
    assert_eq!(io.wire, 5);
    assert!(surface.route(&reply(5), &mut io).activated.is_none());
    assert_eq!(surface.state().text_input().text, "kit");
}

#[test]
fn dispatch_resolves_responses_in_each_view_and_never_retargets_a_cut() {
    let mut host = Host::new();
    let mut io = Clipboard::default();
    let ids = [100, 200].map(|base| {
        let mut view = HostView::new(base);
        show(&mut view, &search("kit"));
        view.state_mut().request(&"search/input".into(), false);
        host.add(view, Takes::Bounds)
    });
    host.focus(Some(ids[0]));
    host.key_event(&ctrl('a'));
    host.key_event(&ctrl('x'));
    host.focus(Some(ids[1]));
    assert!(host.dispatch_with(&mut io).activated.is_empty());
    assert!(io.offered.is_none());
    for id in ids {
        host.view_mut(id)
            .state_mut()
            .queue_host_request(crate::HostRequest::Respond {
                owner: "search/clear".into(),
                request: crate::components::Request::Activate,
            });
    }
    let effects = host.dispatch_with(&mut io);
    assert_eq!(effects.activated.len(), 2);
    for ((id, action), expected) in effects.activated.into_iter().zip(ids) {
        assert_eq!(id, expected);
        assert_eq!(action.value, Some(Value::Text(String::new())));
    }
    assert_eq!(host.focused(), Some(ids[1]));
    assert_eq!(host.view(ids[0]).state().focus(), None);
    assert_eq!(
        host.view(ids[1]).state().focus(),
        Some(&"search/input".into())
    );
    assert!(host.dispatch_with(&mut io).activated.is_empty());
}

#[test]
fn restricted_host_refuses_a_cut_even_for_an_ordinary_editor() {
    let mut surface = layer();
    let host = surface.host_mut();
    host.key_event(&ctrl('a'));
    let selection = host.text_input();
    host.key_event(&ctrl('x'));
    assert!(host.dispatch_locked().activated.is_empty());
    assert_eq!(host.text_input(), selection);
    // Nothing may be retried if the next dispatch has a clipboard.
    let mut io = Clipboard::default();
    assert!(host.dispatch_with(&mut io).activated.is_empty());
    assert!(io.offered.is_none());
}

#[test]
fn lock_retires_a_stalled_rebuild_before_idle_and_allows_the_next_edit() {
    let mut host = Host::new();
    let id = host.add(HostView::new(1), Takes::Bounds);
    host.focus(Some(id));
    let password: Node = PasswordEntry::new("password", "Password", "changed").into();
    show(host.view_mut(id), &password);
    host.view_mut(id)
        .state_mut()
        .request(&"password".into(), false);
    let edit = nk_wayland::ImeBatch {
        commit: Some("a".into()),
        ..Default::default()
    };
    assert!(host.ime(&edit).is_some());
    // Simulate a builder that never reconciles the field. A finite probe also
    // fails promptly if the lock surface loses its bound.
    for _ in 1..8 {
        assert!(host.dispatch_locked().rebuild);
    }
    assert!(!host.dispatch_locked().rebuild, "stop at the pass limit");
    assert!(!host.has_rebuilds());
    assert!(!host.dispatch_locked().rebuild, "a blink must not retry");
    assert!(host.text_input().password && host.text_input().text.is_empty());

    // A fresh revision still gets a layout, even after the previous one stalled.
    for _ in 0..10 {
        assert!(host.ime(&edit).is_some());
        assert!(host.dispatch_locked().rebuild);
        show(host.view_mut(id), &password);
        assert!(!host.dispatch_locked().rebuild);
    }
}

#[test]
fn lock_rebuilds_password_without_access_to_the_clipboard() {
    let mut host = Host::new();
    let id = host.add(HostView::new(1), Takes::Bounds);
    host.focus(Some(id));
    let password: Node = PasswordEntry::new("password", "Password", "changed").into();
    show(host.view_mut(id), &password);
    host.view_mut(id)
        .state_mut()
        .request(&"password".into(), false);
    let action = host.ime(&nk_wayland::ImeBatch {
        commit: Some("private".into()),
        ..Default::default()
    });
    assert!(action.is_some());
    assert!(host.dispatch_locked().rebuild);
    show(host.view_mut(id), &password);
    assert!(!host.dispatch_locked().rebuild);
    assert!(host.key_event(&ctrl('v')).0);
    let effects = host.dispatch_locked();
    assert!(effects.activated.is_empty());
    assert!(host.paste_reply(1, Some("forbidden")).is_none());
    assert!(
        host.view_mut(id)
            .state_mut()
            .take_host_requests()
            .is_empty()
    );
    assert!(host.text_input().password && host.text_input().text.is_empty());
}

fn enter() -> Key {
    Key {
        sym: 0xff0d,
        text: String::new(),
        ctrl: false,
        shift: false,
        alt: false,
        serial: Some(1),
    }
}

fn link_host(link: crate::Link) -> (Host, crate::ViewId) {
    let mut host = Host::new();
    let mut view = HostView::new(100);
    show(&mut view, &link.into());
    view.state_mut().request(&"link".into(), false);
    let id = host.add(view, Takes::Bounds);
    host.focus(Some(id));
    (host, id)
}

fn link() -> crate::Link {
    crate::Link::new(
        "link",
        "Nidara",
        "https://nidara.org",
        crate::tests::style(14.),
    )
}

#[test]
fn a_link_asks_its_host_to_open_it_and_reports_only_when_the_app_takes_it() {
    let mut io = Clipboard::default();
    let (mut host, _) = link_host(link());
    let (taken, activated) = host.key_event(&enter());
    assert!(taken && activated.is_none());
    let out = host.dispatch_with(&mut io);
    assert!(out.activated.is_empty());
    assert_eq!(io.opened, ["https://nidara.org"]);

    let (mut host, id) = link_host(link().action("go"));
    let (_, activated) = host.key_event(&enter());
    let out = host.dispatch_with(&mut io);
    let (from, a) = activated
        .into_iter()
        .chain(out.activated)
        .next()
        .expect("the app's action");
    assert_eq!(from, id);
    assert_eq!(a.action, "go");
    assert_eq!(a.value, Some(Value::Text("https://nidara.org".into())));
    assert_eq!(
        io.opened.len(),
        1,
        "an app's link is not opened by the host"
    );
}
