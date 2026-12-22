// SPDX-License-Identifier: LGPL-3.0-or-later
use crate::view::EntryState;
use crate::{components::*, *};
use std::time::{Duration, Instant};
fn view(text: &str) -> Node {
    let mut f = EditableField::new(text);
    f.placeholder = "Find text".into();
    f.submit = Some("submit".into());
    f.node("edit", "Query", "changed")
}
fn lay(s: &mut ViewState, n: &Node, width: f64) {
    s.layout(
        n,
        (width, 120.),
        1.,
        crate::tests::tokens().with_types(&crate::tests::types()),
        &mut crate::tests::backend(),
        Instant::now(),
    );
    assert!(
        s.component_errors().is_empty(),
        "{:?}",
        s.component_errors()
    );
}
fn fixture(text: &str) -> ViewState {
    let mut s = ViewState::new(100);
    lay(&mut s, &view(text), 180.);
    s.request(&"edit".into(), false);
    s
}
fn key(s: &mut ViewState, sym: u32, text: &str, ctrl: bool, shift: bool) -> Option<Activated> {
    s.key_event(&nk_wayland::Key {
        serial: None,
        sym,
        text: text.into(),
        ctrl,
        shift,
        alt: false,
    })
    .1
}
fn text(s: &ViewState) -> String {
    match s.typed_value(&"edit".into()).unwrap() {
        Value::Text(s) => s,
        _ => panic!("text"),
    }
}
fn tree(s: &mut ViewState) -> nk_a11y::Tree {
    s.semantics(nk_a11y::Node::new(1, nk_a11y::Role::Window, "W"), 2)
}
fn editor_node(s: &mut ViewState) -> nk_a11y::Node {
    tree(s)
        .nodes
        .into_values()
        .find(|n| n.name == "Query")
        .unwrap()
}
fn paste_target(s: &mut ViewState) -> ReplyTarget {
    key(s, 0x76, "", true, false);
    s.take_host_requests()
        .into_iter()
        .find_map(|r| {
            if let HostRequest::Paste { target } = r {
                Some(target)
            } else {
                None
            }
        })
        .unwrap()
}
#[test]
fn editor_keeps_name_placeholder_text_and_space_types_while_enter_submits() {
    let mut s = fixture("");
    let n = editor_node(&mut s);
    assert_eq!(n.role, nk_a11y::Role::TextInput);
    assert_eq!(n.description, "Find text");
    assert!(n.actions.contains(&nk_a11y::Action::SetText));
    let a = key(&mut s, 0x20, " ", false, false).unwrap();
    assert_eq!(
        (a.action, a.value),
        ("changed".into(), Some(Value::Text(" ".into())))
    );
    let a = key(&mut s, 0xff0d, "", false, false).unwrap();
    assert_eq!(a.action, "submit");
    assert_eq!(text(&s), " ");
}
#[test]
fn editor_unicode_selection_word_movement_and_undo_redo_use_one_retained_editor() {
    let mut s = fixture("");
    key(&mut s, 0, "A👩‍💻e\u{301}", false, false);
    key(&mut s, 0xff08, "", false, false);
    assert_eq!(text(&s), "A👩‍💻");
    key(&mut s, 0x7a, "", true, false);
    assert_eq!(text(&s), "A👩‍💻e\u{301}");
    key(&mut s, 0x7a, "", true, true);
    assert_eq!(text(&s), "A👩‍💻");
    s.respond(&"edit".into(), Request::SetText("alpha beta".into()));
    key(&mut s, 0xff57, "", false, false);
    key(&mut s, 0xff08, "", true, false);
    assert_eq!(text(&s), "alpha ");
    key(&mut s, 0x7a, "", true, false);
    key(&mut s, 0xff51, "", true, true);
    let n = editor_node(&mut s);
    assert_ne!(
        n.text.as_ref().unwrap().caret,
        n.text.as_ref().unwrap().anchor
    );
}
#[test]
fn editor_ack_rebuild_preserves_selection_composition_and_undo_but_external_text_replaces() {
    let mut s = fixture("");
    key(&mut s, 0, "alpha", false, false);
    key(&mut s, 0xff51, "", false, true);
    let before = editor_node(&mut s).text.unwrap();
    lay(&mut s, &view("alpha"), 180.);
    let after = editor_node(&mut s).text.unwrap();
    assert_eq!((before.caret, before.anchor), (after.caret, after.anchor));
    s.ime(&nk_wayland::ImeBatch {
        preedit: Some(("語".into(), 3, 3)),
        ..Default::default()
    });
    let input = s.text_input();
    lay(&mut s, &view("alpha"), 180.);
    assert_eq!(s.text_input(), input);
    assert!(editor_node(&mut s).text.unwrap().geometry.is_none());
    lay(&mut s, &view("external"), 180.);
    assert_eq!(text(&s), "external");
    assert!(editor_node(&mut s).text.unwrap().geometry.is_some());
    lay(&mut s, &view("alpha"), 180.);
    assert_eq!(
        text(&s),
        "alpha",
        "a previously acknowledged value is a fresh external replacement"
    );
    key(&mut s, 0x7a, "", true, false);
    assert_eq!(text(&s), "external");
    key(&mut s, 0x7a, "", true, false);
    assert_eq!(text(&s), "alpha");
}
#[test]
fn editor_external_replacement_retires_an_unacknowledged_report() {
    let mut s = fixture("");
    key(&mut s, 0, "alpha", false, false);
    // An app may replace the input without first echoing its reported value.
    lay(&mut s, &view("external"), 180.);
    assert_eq!(text(&s), "external");
    lay(&mut s, &view("alpha"), 180.);
    assert_eq!(text(&s), "alpha");
}
#[test]
fn editor_noop_and_invalid_selections_do_not_activate_or_mutate() {
    let mut s = fixture("日本語");
    assert!(
        s.respond(&"edit".into(), Request::SetText("日本語".into()))
            .is_none()
    );
    assert!(
        s.respond(&"edit".into(), Request::SetSelection(1..3))
            .is_none()
    );
    assert_eq!(text(&s), "日本語");
    let n = editor_node(&mut s);
    assert_eq!(n.text.unwrap().caret, 0);
    s.respond(&"edit".into(), Request::SetSelection(0..3));
    let n = editor_node(&mut s);
    assert_eq!(
        (
            n.text.as_ref().unwrap().anchor,
            n.text.as_ref().unwrap().caret
        ),
        (0, 3)
    );
}
#[test]
fn editor_normalizes_paste_without_losing_unicode_or_undo() {
    for (raw, expected) in [
        ("terminal\n", "terminal"),
        ("日本\r\n語\t👩‍💻\r\n", "日本 語 👩‍💻"),
        ("a\u{85}b\u{2028}c\u{2029}", "a b c"),
        ("a\0b\u{7f}\u{1b}c", "abc"),
        ("a\n\n", "a "),
        (" a  \t", " a   "),
    ] {
        let mut s = fixture("kept");
        s.respond(&"edit".into(), Request::SetSelection(0..4));
        let target = paste_target(&mut s);
        let a = s.reply(&target, Request::Paste(raw.into())).unwrap();
        assert_eq!(a.value, Some(Value::Text(expected.into())), "{raw:?}");
        assert_eq!(text(&s), expected);
        key(&mut s, 0x7a, "", true, false);
        assert_eq!(text(&s), "kept");
    }
}
#[test]
fn editor_normalizes_reader_text_and_reports_only_canonical_changes() {
    let mut s = fixture("old");
    let a = s
        .respond(&"edit".into(), Request::SetText("日本\t語\r\n".into()))
        .unwrap();
    assert_eq!(a.value, Some(Value::Text("日本 語".into())));
    assert!(
        s.respond(
            &"edit".into(),
            Request::Set(Value::Text("日本\t語\n".into()))
        )
        .is_none()
    );
    assert_eq!(text(&s), "日本 語");
    assert_eq!(editor_node(&mut s).text.unwrap().text, "日本 語");
}
#[test]
fn editor_normalizes_model_and_placeholder_without_preparation_errors_or_echo_reset() {
    let mut s = fixture("old");
    let mut f = EditableField::new("日本\r\n語\0\n");
    f.placeholder = "Find\ttext\n".into();
    let node = f.node("edit", "Query", "changed");
    lay(&mut s, &node, 180.);
    assert_eq!(text(&s), "日本 語");
    assert_eq!(editor_node(&mut s).description, "Find text");
    s.respond(&"edit".into(), Request::SetSelection(0..3));
    s.ime(&nk_wayland::ImeBatch {
        preedit: Some(("語".into(), 3, 3)),
        ..Default::default()
    });
    let before = s.text_input();
    lay(&mut s, &node, 180.);
    assert_eq!(s.text_input(), before);
    assert!(editor_node(&mut s).text.unwrap().geometry.is_none());
}
#[test]
fn editor_normalizes_ime_commit_without_changing_preedit_offset_validation() {
    let mut s = fixture("日本");
    key(&mut s, 0xff57, "", false, false);
    s.ime(&nk_wayland::ImeBatch {
        preedit: Some(("仮".into(), 3, 3)),
        ..Default::default()
    });
    let a = s
        .ime(&nk_wayland::ImeBatch {
            commit: Some("語\t終\0\r\n".into()),
            ..Default::default()
        })
        .unwrap();
    assert_eq!(a.value, Some(Value::Text("日本語 終".into())));
    assert!(editor_node(&mut s).text.unwrap().geometry.is_some());
    key(&mut s, 0x7a, "", true, false);
    assert_eq!(text(&s), "日本");
}
#[test]
fn search_normalizes_its_clear_control_visibility_with_the_entry() {
    let mut s = ViewState::new(100);
    lay(
        &mut s,
        &Search {
            shown: None,
            suggestions: None,
            field: EditableField::new("\n"),
            name: "Search".into(),
            changed: "search".into(),
            clear_label: "Clear".into(),
            disabled: false,
        }
        .node("search"),
        180.,
    );
    assert_eq!(
        s.typed_value(&"search/input".into()),
        Some(Value::Text(String::new()))
    );
    assert!(s.rect(&"search/clear".into()).is_none());
}
#[test]
fn editor_ime_preedit_cancel_commit_delete_and_invalid_batch_keep_committed_state_separate() {
    let mut s = fixture("alpha");
    key(&mut s, 0xff57, "", false, false);
    assert!(
        s.ime(&nk_wayland::ImeBatch {
            preedit: Some(("語".into(), 3, 3)),
            ..Default::default()
        })
        .is_none()
    );
    assert_eq!(text(&s), "alpha");
    assert!(editor_node(&mut s).text.unwrap().geometry.is_none());
    lay(&mut s, &view("alpha"), 180.);
    assert!(editor_node(&mut s).text.unwrap().geometry.is_none());
    assert!(
        s.ime(&nk_wayland::ImeBatch {
            preedit: Some(("bad\n".into(), 0, 0)),
            commit: Some("X".into()),
            ..Default::default()
        })
        .is_none()
    );
    assert_eq!(text(&s), "alpha");
    assert!(editor_node(&mut s).text.unwrap().geometry.is_none());
    s.ime(&Default::default());
    assert!(editor_node(&mut s).text.unwrap().geometry.is_some());
    assert_eq!(text(&s), "alpha");
    let a = s
        .ime(&nk_wayland::ImeBatch {
            commit: Some("語".into()),
            ..Default::default()
        })
        .unwrap();
    assert_eq!(a.value, Some(Value::Text("alpha語".into())));
    s.ime(&nk_wayland::ImeBatch {
        delete: Some((3, 0)),
        ..Default::default()
    });
    assert_eq!(text(&s), "alpha");
    assert!(
        s.ime(&nk_wayland::ImeBatch {
            delete: Some((99, 0)),
            commit: Some("wrong".into()),
            ..Default::default()
        })
        .is_none()
    );
    assert_eq!(text(&s), "alpha");
}
#[test]
fn editor_cut_without_copy_admission_preserves_text_and_selection() {
    let mut s = fixture("alpha");
    key(&mut s, 0x61, "", true, false);
    let before = editor_node(&mut s).text.unwrap();
    let action = key(&mut s, 0x78, "", true, false);
    // A surface without clipboard access must be able to refuse the request.
    assert_eq!(text(&s), "alpha");
    let after = editor_node(&mut s).text.unwrap();
    assert_eq!((after.caret, after.anchor), (before.caret, before.anchor));
    assert!(action.is_none());
}
#[test]
fn editor_copy_cut_paste_are_host_requests_with_the_current_selection() {
    let mut s = fixture("alpha");
    key(&mut s, 0x61, "", true, false);
    assert!(key(&mut s, 0x63, "", true, false).is_none());
    assert!(matches!(s.take_host_requests().as_slice(),[HostRequest::Copy{text}] if text=="alpha"));
    assert!(key(&mut s, 0x78, "", true, false).is_none());
    let [
        HostRequest::Cut {
            text: offered,
            target,
        },
    ] = &s.take_host_requests()[..]
    else {
        panic!("missing cut offer");
    };
    assert_eq!(offered, "alpha");
    let a = s.reply(target, Request::CutAccepted).unwrap();
    assert_eq!(a.value, Some(Value::Text(String::new())));
    assert_eq!(text(&s), "");
    assert!(s.reply(target, Request::CutAccepted).is_none());
    let target = paste_target(&mut s);
    let a = s.reply(&target, Request::Paste("beta".into())).unwrap();
    assert_eq!(a.value, Some(Value::Text("beta".into())));
    key(&mut s, 0x7a, "", true, false);
    assert_eq!(text(&s), "");
}
#[test]
fn editor_stale_clipboard_replies_cannot_retarget_changed_hidden_disabled_or_recreated_fields() {
    for change in 0..7 {
        let mut s = fixture("alpha");
        let target = paste_target(&mut s);
        match change {
            0 => {
                key(&mut s, 0, "X", false, false);
            }
            1 => lay(&mut s, &view("external"), 180.),
            2 => lay(&mut s, &view("alpha").enabled(false), 180.),
            3 => {
                lay(&mut s, &Node::spacer("gone"), 180.);
                lay(&mut s, &view("alpha"), 180.);
                s.request(&"edit".into(), false);
            }
            4 => {
                lay(
                    &mut s,
                    &Node::button("edit", "Other", "other", nk_text::TextStyle::default()),
                    180.,
                );
            }
            5 => s.blur(),
            _ => {
                lay(&mut s, &Node::reveal("hidden", false, view("alpha")), 180.);
            }
        }
        assert!(
            s.reply(&target, Request::Paste("wrong".into())).is_none(),
            "case {change}"
        );
        assert_ne!(
            s.typed_value(&"edit".into()),
            Some(Value::Text("wrong".into()))
        );
    }
}
#[test]
fn editor_pointer_uses_retained_layout_and_captures_drag_and_double_press_selects_word() {
    let mut s = fixture("alpha beta");
    s.set_double_click_ms(400);
    let r = s.rect(&"edit/viewport".into()).unwrap();
    let pt = (r[0] + 10., r[1] + r[3] / 2.);
    let now = Instant::now();
    s.pointer_motion(pt.0, pt.1);
    s.button(true, now);
    assert_eq!(s.captured(), Some(&Key::from("edit")));
    s.pointer_motion(pt.0 + 25., pt.1);
    s.button(false, now);
    assert!(s.captured().is_none());
    let n = editor_node(&mut s);
    assert_ne!(
        n.text.as_ref().unwrap().anchor,
        n.text.as_ref().unwrap().caret
    );
    s.pointer_motion(pt.0, pt.1);
    s.button(true, now + Duration::from_millis(80));
    s.button(false, now + Duration::from_millis(80));
    let t = editor_node(&mut s).text.unwrap();
    assert_eq!(
        &t.text[t.caret.min(t.anchor)..t.caret.max(t.anchor)],
        "alpha"
    );
}
#[test]
fn editor_scroll_and_rtl_geometry_keep_caret_inside_the_own_viewport() {
    for content in [
        "alpha beta gamma delta epsilon zeta",
        "مرحبا بالعالم שלום abc",
    ] {
        let mut s = fixture(content);
        lay(&mut s, &view(content), 80.);
        key(&mut s, 0xff57, "", false, false);
        let input = s.text_input();
        let r = s.rect(&"edit/viewport".into()).unwrap();
        assert!(input.rect[0] >= r[0].floor() as i32 - 1);
        assert!(input.rect[0] <= (r[0] + r[2]).ceil() as i32);
        let tree = tree(&mut s);
        assert!(tree.validate().is_ok());
        let g = editor_node(&mut s).text.unwrap().geometry.unwrap();
        assert!(
            g.spans
                .iter()
                .all(|p| p.bounds.x.is_finite() && p.bounds.y.is_finite())
        );
    }
}
#[test]
fn editor_font_change_reflows_without_losing_selection_preedit_or_undo() {
    let mut s = fixture("");
    key(&mut s, 0, "alpha", false, false);
    key(&mut s, 0xff51, "", false, true);
    s.ime(&nk_wayland::ImeBatch {
        preedit: Some(("語".into(), 3, 3)),
        ..Default::default()
    });
    let before = editor_node(&mut s).text.unwrap();
    let height = s.text_input().rect[3];
    let t = crate::tests::tokens();
    let ty = crate::tests::types_with(28.);
    s.layout(
        &view("alpha"),
        (180., 120.),
        1.,
        t.with_types(&ty),
        &mut crate::tests::backend(),
        Instant::now(),
    );
    let after = editor_node(&mut s).text.unwrap();
    assert_eq!((before.caret, before.anchor), (after.caret, after.anchor));
    assert!(after.geometry.is_none());
    assert!(s.text_input().rect[3] > height);
    s.ime(&Default::default());
    key(&mut s, 0x7a, "", true, false);
    assert_eq!(text(&s), "");
}
#[test]
fn editor_search_escape_boundary_and_clear_are_composed_through_the_host() {
    let search = |value: &str| {
        Search {
            shown: None,
            suggestions: None,
            field: EditableField::new(value),
            name: "Search".into(),
            changed: "search".into(),
            clear_label: "Clear search".into(),
            disabled: false,
        }
        .node("search")
    };
    let mut s = ViewState::new(100);
    lay(&mut s, &search("alpha"), 240.);
    s.request(&"search/input".into(), false);
    s.ime(&nk_wayland::ImeBatch {
        preedit: Some(("語".into(), 3, 3)),
        ..Default::default()
    });
    s.ime(&nk_wayland::ImeBatch {
        commit: Some("語".into()),
        ..Default::default()
    });
    let before = s.typed_value(&"search/input".into());
    assert!(key(&mut s, 0xff1b, "", false, false).is_none());
    assert_eq!(s.typed_value(&"search/input".into()), before);
    let clear = s.rect(&"search/clear".into()).unwrap();
    s.pointer_motion(clear[0] + clear[2] / 2., clear[1] + clear[3] / 2.);
    s.button(true, Instant::now());
    assert!(s.button(false, Instant::now()).is_none());
    for r in s.take_host_requests() {
        match r {
            HostRequest::Respond { owner, request } => {
                let a = s.respond(&owner, request).unwrap();
                assert_eq!(a.action, "search");
                assert_eq!(a.value, Some(Value::Text(String::new())));
            }
            HostRequest::Focus { owner } => {
                s.request(&owner, false);
            }
            _ => {}
        }
    }
    assert_eq!(
        s.typed_value(&"search/input".into()),
        Some(Value::Text(String::new()))
    );
    assert_eq!(s.focus(), Some(&Key::from("search/input")));
    assert!(
        !s.key_event(&nk_wayland::Key {
            serial: None,
            sym: 0xff1b,
            text: String::new(),
            ctrl: false,
            shift: false,
            alt: false
        })
        .0
    );
}
#[test]
fn owner_edited_secret_field_cannot_enter_the_retained_editor_or_input_method() {
    let n = Node::field(
        "secret",
        "Password",
        "secret-edit",
        EntryState {
            shown: "●●●".into(),
            caret: 9,
            anchor: 9,
            secret: true,
        },
        nk_text::TextStyle::default(),
    );
    let mut s = ViewState::new(100);
    lay(&mut s, &n, 180.);
    s.request(&"secret".into(), false);
    assert!(!s.text_input().focused);
    s.ime(&nk_wayland::ImeBatch {
        commit: Some("wrong".into()),
        ..Default::default()
    });
    let n = tree(&mut s)
        .nodes
        .into_values()
        .find(|n| n.name == "Password")
        .unwrap();
    assert_eq!(n.role, nk_a11y::Role::Password);
    assert!(n.text.unwrap().text.is_empty());
}

fn pixels(s: &ViewState) -> Vec<u8> {
    let t = crate::tests::tokens();
    let mut c = nk_render::Canvas::new(180, 120, 1.);
    s.paint(
        &mut c,
        t.with_types(&crate::tests::types()),
        &mut |_: &str, _: f64| None,
        None,
    )
    .unwrap();
    c.finish()
}
#[test]
fn editor_paints_source_chrome_focus_text_selection_and_disabled_ink() {
    let mut s = ViewState::new(100);
    let n = EditableField::new("").node("edit", "Query", "changed");
    lay(&mut s, &n, 180.);
    let rest = pixels(&s);
    assert!(rest.as_chunks::<4>().0.iter().any(|p| p[3] > 0));
    let top = (90 * 4) + 3;
    let alpha = rest[top];
    s.request(&"edit".into(), false);
    let focused = pixels(&s);
    assert_eq!(
        focused[top], alpha,
        "focus must leave the normal border unchanged"
    );
    s.respond(&"edit".into(), Request::SetText("alpha".into()));
    let plain = pixels(&s);
    assert_ne!(focused, plain);
    s.respond(&"edit".into(), Request::SetSelection(0..5));
    let selected = pixels(&s);
    assert!(
        plain.iter().zip(&selected).filter(|(a, b)| a != b).count() > 50,
        "selection is actually painted"
    );
    lay(
        &mut s,
        &EditableField::new("alpha")
            .node("edit", "Query", "changed")
            .enabled(false),
        180.,
    );
    let disabled = pixels(&s);
    assert_ne!(disabled, plain);
}
#[test]
fn disclosure_setting_its_existing_value_is_not_an_activation() {
    let n = Disclosure {
        label: "More".into(),
        expanded: false,
    }
    .header("d", "toggle");
    let mut s = ViewState::new(100);
    lay(&mut s, &n, 180.);
    assert!(s.respond(&"d".into(), Request::Expanded(false)).is_none());
    assert!(
        s.respond(&"d".into(), Request::Set(Value::Bool(false)))
            .is_none()
    );
}

#[test]
fn editor_focus_loss_including_disable_ends_the_finished_composition_boundary() {
    for disable in [false, true] {
        let mut field = EditableField::new("alpha");
        field.escape_clears = true;
        let n = field.node("edit", "Query", "changed");
        let mut s = ViewState::new(100);
        lay(&mut s, &n, 180.);
        s.request(&"edit".into(), false);
        s.ime(&nk_wayland::ImeBatch {
            preedit: Some(("語".into(), 3, 3)),
            ..Default::default()
        });
        s.ime(&nk_wayland::ImeBatch {
            commit: Some("語".into()),
            ..Default::default()
        });
        let current = text(&s);
        if disable {
            let mut field = EditableField::new(current.clone());
            field.escape_clears = true;
            lay(
                &mut s,
                &field.node("edit", "Query", "changed").enabled(false),
                180.,
            );
        } else {
            s.blur();
        }
        let mut field = EditableField::new(current);
        field.escape_clears = true;
        lay(&mut s, &field.node("edit", "Query", "changed"), 180.);
        s.request(&"edit".into(), false);
        assert!(key(&mut s, 0xff1b, "", false, false).is_some());
        assert_eq!(text(&s), "");
    }
}

#[test]
fn editor_reports_unsupported_backend_preparation_and_can_recover() {
    struct NoFork(nk_text::ParleyBackend);
    impl nk_text::TextBackend for NoFork {
        fn name(&self) -> &'static str {
            "no-editor"
        }
        fn layout(
            &mut self,
            text: &str,
            style: &nk_text::TextStyle,
            width: f32,
        ) -> nk_text::Result<nk_text::Layout> {
            self.0.layout(text, style, width)
        }
    }
    let mut s = ViewState::new(100);
    s.layout(
        &view("alpha"),
        (180., 120.),
        1.,
        crate::tests::tokens().with_types(&crate::tests::types()),
        &mut NoFork(crate::tests::backend()),
        Instant::now(),
    );
    assert_eq!(s.component_errors().len(), 1);
    assert_eq!(s.component_errors()[0].0, Key::from("edit"));
    lay(&mut s, &view("alpha"), 180.);
    assert!(s.component_errors().is_empty());
    assert_eq!(text(&s), "alpha");
}

#[test]
fn editor_latest_paste_intent_wins_and_targets_cannot_cross_view_instances() {
    let mut s = fixture("alpha");
    let old = paste_target(&mut s);
    let current = paste_target(&mut s);
    assert!(s.reply(&old, Request::Paste("wrong".into())).is_none());
    assert!(s.reply(&current, Request::Paste("right".into())).is_some());
    let mut other = fixture("alpha");
    let own = paste_target(&mut other);
    assert_eq!(own.revision, old.revision);
    assert_ne!(own.instance, old.instance);
    assert!(other.reply(&old, Request::Paste("wrong".into())).is_none());
    assert!(other.reply(&own, Request::Paste("right".into())).is_some());
}

#[test]
fn search_composes_exactly_one_source_chrome_around_its_entry() {
    let search = Search {
        shown: None,
        suggestions: None,
        field: EditableField::new(""),
        name: "Search".into(),
        changed: "changed".into(),
        clear_label: "Clear".into(),
        disabled: false,
    }
    .node("search");
    let mut s = ViewState::new(100);
    lay(&mut s, &search, 180.);
    let r = s.rect(&"search/input/viewport".into()).unwrap();
    let p = pixels(&s);
    let i = (((r[1] + r[3] / 2.) as usize) * 180 + (r[0] + r[2] / 2.) as usize) * 4;
    let alpha = (crate::tests::tokens().entry.background.components[3] * 255.).round() as u8;
    assert_eq!(
        p[i + 3],
        alpha,
        "only the outer search supplies chrome; the retained editor is a composition child"
    );
}

#[test]
fn editor_finishing_a_close_animation_retires_focus_and_cannot_take_hidden_input() {
    let t = crate::tests::tokens();
    let ty = crate::tests::types();
    let mut backend = crate::tests::backend();
    let now = Instant::now();
    let mut s = ViewState::new(100);
    s.layout(
        &Node::reveal("reveal", true, view("alpha")),
        (180., 120.),
        1.,
        t.with_types(&ty),
        &mut backend,
        now,
    );
    s.request(&"edit".into(), false);
    s.ime(&nk_wayland::ImeBatch {
        preedit: Some(("語".into(), 3, 3)),
        ..Default::default()
    });
    s.layout(
        &Node::reveal("reveal", false, view("alpha")),
        (180., 120.),
        1.,
        t.with_types(&ty),
        &mut backend,
        now,
    );
    s.tick(t.with_types(&ty), &mut backend, now + t.motion.base);
    assert!(s.focus().is_none());
    assert!(!s.text_input().focused);
    assert!(key(&mut s, 0x78, "x", false, false).is_none());
    assert!(
        s.ime(&nk_wayland::ImeBatch {
            commit: Some("wrong".into()),
            ..Default::default()
        })
        .is_none()
    );
    assert_eq!(text(&s), "alpha");
}

#[test]
fn an_empty_password_shows_its_placeholder_and_the_first_key_replaces_it() {
    let shown = |s: &ViewState| s.password_text(&"password".into());
    let password: Node = crate::PasswordEntry::new("password", "Password", "changed")
        .placeholder("At least 8 characters")
        .into();
    let mut state = ViewState::new(100);
    lay(&mut state, &password, 260.);
    assert_eq!(shown(&state).as_deref(), Some(""));
    let node = tree(&mut state)
        .nodes
        .into_values()
        .find(|n| n.name == "Password")
        .unwrap();
    assert_eq!(node.description, "At least 8 characters");
    assert!(node.text.is_none());
    state.request(&"password".into(), false);
    let change = key(&mut state, 0x61, "a", false, false).unwrap();
    let Some(Value::Secret(ref secret)) = change.value else {
        panic!("password payload")
    };
    assert_eq!(secret.as_str(), "a");
    lay(&mut state, &password, 260.);
    assert_eq!(shown(&state).as_deref(), Some("●"));
}

#[test]
fn password_retains_only_bullets_in_the_view_and_keeps_the_secret_out_of_external_channels() {
    let mut state = ViewState::new(100);
    let password: Node = crate::PasswordEntry::new("password", "Wi-Fi password", "changed").into();
    lay(&mut state, &password, 260.);
    state.request(&"password".into(), false);
    let change = key(&mut state, 0x70, "private", false, false).unwrap();
    let Some(Value::Secret(ref secret)) = change.value else {
        panic!("password payload")
    };
    assert_eq!(secret.as_str(), "private");
    assert!(!format!("{change:?}").contains("private"));
    assert!(serde_json::to_string(&change.value).is_err());
    let mut rebuilds = state
        .take_host_requests()
        .into_iter()
        .filter_map(|request| match request {
            crate::HostRequest::Rebuild { target } => Some(target),
            _ => None,
        })
        .collect();
    assert!(crate::host_view::requests::retain_rebuilds(
        &state,
        &mut rebuilds
    ));
    lay(&mut state, &password, 260.);
    assert!(!crate::host_view::requests::retain_rebuilds(
        &state,
        &mut rebuilds
    ));
    let ime = state.text_input();
    assert!(ime.password);
    assert!(ime.text.is_empty());
    assert!(matches!(state.enter(), (false, None)));
    let node = tree(&mut state)
        .nodes
        .into_values()
        .find(|n| n.name == "Wi-Fi password")
        .unwrap();
    assert_eq!(node.role, nk_a11y::Role::Password);
    assert!(node.text.is_none());
    state.take_host_requests();
    key(&mut state, 0x61, "", true, false);
    state.take_host_requests();
    assert!(key(&mut state, 0x63, "", true, false).is_none());
    assert!(key(&mut state, 0x78, "", true, false).is_none());
    assert!(state.take_host_requests().is_empty());
    assert!(
        state
            .ime(&nk_wayland::ImeBatch {
                preedit: Some(("composition".into(), 0, 0)),
                ..Default::default()
            })
            .is_none()
    );
    let change = state
        .ime(&nk_wayland::ImeBatch {
            commit: Some("entered".into()),
            ..Default::default()
        })
        .unwrap();
    let Some(Value::Secret(secret)) = change.value else {
        panic!("password payload")
    };
    assert_eq!(secret.as_str(), "entered");
}

fn type_in(s: &mut ViewState, text: &str) {
    s.ime(&nk_wayland::ImeBatch {
        commit: Some(text.into()),
        ..Default::default()
    });
}

/// The x of the cursor after a press at `x`, in the middle of the field's height.
fn press_at(s: &mut ViewState, key: &Key, view: &Node, x: f64, width: f64) -> f64 {
    let r = s.rect(key).unwrap();
    s.pointer_motion(x, r[1] + r[3] / 2.);
    // Far apart, so two presses are never a double click.
    s.pointer_motion(x, r[1] + r[3] / 2.);
    s.set_double_click_ms(0);
    s.button(true, Instant::now());
    s.button(false, Instant::now());
    lay(s, view, width);
    f64::from(s.text_input().rect[0])
}

#[test]
fn a_press_anywhere_in_a_field_puts_the_cursor_under_the_pointer() {
    let dots = "contraseña larga de verdad 1234";
    for (view, key, typed) in [
        (
            crate::Entry::new("f", "Name", "edit", "Will it Wave, ill?").into(),
            "f",
            "",
        ),
        (
            crate::PasswordEntry::new("f", "Key", "edit").into(),
            "f",
            dots,
        ),
        (
            crate::PasswordEntry::new("f", "Key", "edit")
                .peek("Show", "Hide", "eye")
                .into(),
            "f/input",
            dots,
        ),
        (
            crate::PasswordEntry::new("f", "Key", "edit")
                .peek("Show", "Hide", "eye")
                .revealed(true)
                .into(),
            "f/input",
            dots,
        ),
    ] {
        let view: Node = view;
        let key = Key::from(key);
        let mut s = ViewState::new(100);
        lay(&mut s, &view, 520.);
        s.request(&key, false);
        if !typed.is_empty() {
            type_in(&mut s, typed);
            lay(&mut s, &view, 520.);
        }
        let r = s.rect(&key).unwrap();
        let end = f64::from(s.text_input().rect[0]);
        // Its start, by a press on its left edge.
        let start = press_at(&mut s, &key, &view, r[0] + 1., 520.);
        assert!(start < r[0] + 20., "{key:?} starts at {start}");
        let mut x = start;
        let mut places = std::collections::BTreeSet::new();
        while x < r[0] + r[2] - 2. {
            let at = press_at(&mut s, &key, &view, x, 520.);
            places.insert(at as i64);
            let wanted = x.min(if typed.is_empty() { f64::MAX } else { end });
            // Within half a wide letter of the pointer, or at the text's end past it.
            assert!(
                (at - wanted).abs() <= 9. || (typed.is_empty() && at < x),
                "{key:?}: a press at {x} left the cursor at {at}"
            );
            x += 13.;
        }
        assert!(places.len() > 8, "{key:?} reached {places:?}");
    }
}

#[test]
fn a_long_password_uses_the_whole_field_and_scrolls_at_its_end() {
    let view: Node = crate::PasswordEntry::new("f", "Key", "edit").into();
    let key = Key::from("f");
    let mut s = ViewState::new(100);
    lay(&mut s, &view, 520.);
    s.request(&key, false);
    type_in(&mut s, &"a".repeat(24));
    lay(&mut s, &view, 520.);
    assert_eq!(s.password_text(&key).unwrap().chars().count(), 24);
    let first = s.text_input().rect[0];
    type_in(&mut s, "b");
    lay(&mut s, &view, 520.);
    assert!(
        s.text_input().rect[0] > first,
        "each one moves the cursor on"
    );
    type_in(&mut s, &"c".repeat(200));
    lay(&mut s, &view, 520.);
    let r = s.rect(&key).unwrap();
    let at = f64::from(s.text_input().rect[0]);
    assert!(at < r[0] + r[2] && at > r[0] + r[2] - 24., "{at} in {r:?}");
    // Dragging takes a selection, which typing replaces.
    s.pointer_motion(r[0] + 40., r[1] + r[3] / 2.);
    s.button(true, Instant::now());
    s.pointer_motion(r[0] + 120., r[1] + r[3] / 2.);
    s.button(false, Instant::now());
    type_in(&mut s, "z");
    lay(&mut s, &view, 520.);
    assert!(s.password_text(&key).unwrap().chars().count() < 225);
}

#[test]
fn shift_and_repeated_presses_select_as_gtks_entries() {
    let view: Node = crate::Entry::new("f", "Name", "edit", "uno dos tres").into();
    let mut s = ViewState::new(100);
    lay(&mut s, &view, 400.);
    let r = s.rect(&"f".into()).unwrap();
    let y = r[1] + r[3] / 2.;
    let shift = nk_wayland::PointerModifiers {
        shift: true,
        ctrl: false,
    };
    s.set_double_click_ms(400);
    s.pointer_motion(r[0] + 1., y);
    s.button(true, Instant::now());
    s.button(false, Instant::now());
    s.pointer_motion(r[0] + r[2] - 4., y);
    s.button_with_modifiers(true, Instant::now(), shift);
    s.button(false, Instant::now());
    let i = s.text_input();
    assert_eq!((i.anchor, i.cursor), (0, 12), "Shift carries the selection");
    s.pointer_motion(r[0] + 20., y);
    let spans: Vec<usize> = (0..3)
        .map(|_| {
            s.button(true, Instant::now());
            s.button(false, Instant::now());
            let i = s.text_input();
            i.cursor.abs_diff(i.anchor)
        })
        .collect();
    assert_eq!(spans, [0, 3, 12], "the place, the word, the line");
}

/// #1195: the lock screen's field. The button inside it reports the submit action; the field
/// still reports the secret, and the reader finds a password and a button named for what it
/// does.
#[test]
fn a_password_with_a_submit_button_reports_the_secret_and_the_submit() {
    let mut state = ViewState::new(100);
    let field: Node = crate::PasswordEntry::new("lock", "Password", "changed")
        .submit("Unlock", "unlock")
        .into();
    lay(&mut state, &field, 260.);
    assert!(state.request(&"lock/input".into(), false).is_none());
    let change = key(&mut state, 0x70, "p", false, false).unwrap();
    assert_eq!(change.action, "changed");
    assert!(matches!(change.value, Some(Value::Secret(ref s)) if s.as_str() == "p"));
    // The pointer's way: a click on the button inside the field.
    let button = state
        .placed()
        .iter()
        .find(|p| p.key.0 == "lock/submit")
        .map(|p| p.rect)
        .unwrap();
    let field_rect = state
        .placed()
        .iter()
        .find(|p| p.key.0 == "lock")
        .map(|p| p.rect)
        .unwrap();
    assert!(
        button[0] + button[2] <= field_rect[0] + field_rect[2],
        "inside the field"
    );
    assert!(button[0] > field_rect[0] + field_rect[2] / 2., "at its end");
    let (x, y) = (button[0] + button[2] / 2., button[1] + button[3] / 2.);
    state.pointer_motion(x, y);
    assert!(state.button(true, Instant::now()).is_none());
    let submit = state.button(false, Instant::now()).unwrap();
    assert_eq!(submit.action, "unlock");
    assert!(
        submit.value.is_none(),
        "the secret never travels with the button"
    );
    let tree = tree(&mut state);
    let password = tree.nodes.values().find(|n| n.name == "Password").unwrap();
    assert_eq!(password.role, nk_a11y::Role::Password);
    assert!(
        tree.nodes
            .values()
            .any(|n| n.name == "Unlock" && n.role == nk_a11y::Role::Button)
    );
}

/// The eye alone, in either state: inside the field, at its end, with no submit button.
#[test]
fn a_password_with_only_an_eye_has_it_inside_and_no_submit() {
    for (revealed, name) in [(false, "Show"), (true, "Hide")] {
        let mut state = ViewState::new(100);
        let field: Node = crate::PasswordEntry::new("pass", "Password", "changed")
            .placeholder("Password")
            .peek("Show", "Hide", "reveal")
            .revealed(revealed)
            .into();
        lay(&mut state, &field, 260.);
        let field = state.rect(&"pass".into()).unwrap();
        let eye = state.rect(&"pass/peek".into()).unwrap();
        assert!(state.rect(&"pass/submit".into()).is_none());
        assert!(eye[0] > field[0] + field[2] / 2. && eye[0] + eye[2] <= field[0] + field[2]);
        assert!(eye[1] >= field[1] && eye[1] + eye[3] <= field[1] + field[3]);
        state.pointer_motion(eye[0] + eye[2] / 2., eye[1] + eye[3] / 2.);
        assert!(state.button(true, Instant::now()).is_none());
        let pressed = state.button(false, Instant::now()).unwrap();
        assert_eq!(pressed.action, "reveal");
        assert!(pressed.value.is_none());
        let tree = tree(&mut state);
        assert!(
            tree.nodes
                .values()
                .any(|n| n.name == name && n.role == nk_a11y::Role::Button)
        );
    }
}

fn document(text: &str) -> ViewState {
    let mut s = ViewState::new(100);
    document_layout(&mut s, text, 220.);
    s.request(&"edit".into(), false);
    s
}
fn document_layout(s: &mut ViewState, text: &str, width: f64) {
    lay(
        s,
        &crate::TextView::new("edit", "Query", "changed", text).into(),
        width,
    );
}
#[test]
fn text_view_enter_keeps_breaks_echo_and_history() {
    let mut s = document("una");
    key(&mut s, 0xff57, "", false, false);
    let a = key(&mut s, 0xff0d, "\r", false, false).unwrap();
    assert_eq!(a.value, Some(Value::Text("una\n".into())));
    document_layout(&mut s, "una\n", 220.);
    key(&mut s, 0, "二", false, false);
    assert_eq!(text(&s), "una\n二");
    let (handled, a) = s.enter();
    assert!(handled);
    assert_eq!(a.unwrap().value, Some(Value::Text("una\n二\n".into())));
    key(&mut s, 0x7a, "", true, false);
    assert_eq!(text(&s), "una\n二");
    key(&mut s, 0x7a, "", true, true);
    assert_eq!(text(&s), "una\n二\n");
    document_layout(&mut s, "different", 220.);
    key(&mut s, 0x7a, "", true, false);
    assert_eq!(text(&s), "different");
}
#[test]
fn text_view_navigates_lines_and_paragraphs_and_exposes_byte_ranges() {
    let mut s = document("abc\ndef\n語");
    let node = editor_node(&mut s);
    assert!(node.attributes.contains_key("multiline"));
    assert_eq!(node.text.unwrap().lines, vec![0..4, 4..8, 8..11]);
    key(&mut s, 0xff53, "", false, false);
    key(&mut s, 0xff54, "", false, false);
    assert_eq!(s.text_input().cursor, 5);
    key(&mut s, 0xff57, "", false, false);
    assert_eq!(s.text_input().cursor, 7);
    key(&mut s, 0xff50, "", false, true);
    assert_eq!((s.text_input().cursor, s.text_input().anchor), (4, 7));
    key(&mut s, 0xff54, "", true, false);
    assert_eq!(s.text_input().cursor, 8);
    key(&mut s, 0xff52, "", true, false);
    assert_eq!(s.text_input().cursor, 4);
    key(&mut s, 0xff57, "", true, false);
    assert_eq!(s.text_input().cursor, 11);
    key(&mut s, 0xff50, "", true, false);
    assert_eq!(s.text_input().cursor, 0);
}
#[test]
fn text_view_wraps_long_words_reflows_and_scrolls_without_moving_caret() {
    let content = "abcdefghijklmnop".repeat(34);
    let mut s = document(&content);
    let first = editor_node(&mut s).text.unwrap();
    assert!(first.lines.len() > 10);
    assert_eq!(
        first
            .lines
            .iter()
            .map(|r| &content[r.clone()])
            .collect::<String>(),
        content
    );
    let before = pixels(&s);
    s.pointer_motion(50., 50.);
    assert!(s.scroll(ScrollBy::Steps(2.)));
    assert_eq!(s.text_input().cursor, 0);
    assert_ne!(before, pixels(&s));
    let y = s.text_input().rect[1];
    document_layout(&mut s, &content, 220.);
    assert_eq!(s.text_input().rect[1], y);
    key(&mut s, 0xff57, "", true, false);
    let rect = s.text_input().rect;
    assert!(rect[1] >= 0 && rect[1] + rect[3] <= 121, "{rect:?}");
    assert!(!s.scroll(ScrollBy::Steps(1.)));
    document_layout(&mut s, &content, 420.);
    assert!(editor_node(&mut s).text.unwrap().lines.len() < first.lines.len());
}
#[test]
fn text_view_ime_composes_on_second_line_and_commits_multiple_lines() {
    let mut s = document("first\n");
    let top = s.text_input().rect[1];
    key(&mut s, 0xff57, "", true, false);
    s.ime(&nk_wayland::ImeBatch {
        preedit: Some(("仮".into(), 3, 3)),
        ..Default::default()
    });
    assert!(s.text_input().rect[1] > top);
    assert_eq!(editor_node(&mut s).text.unwrap().text, "first\n");
    assert!(key(&mut s, 0xff0d, "", false, false).is_none());
    let a = s
        .ime(&nk_wayland::ImeBatch {
            commit: Some("語\n次".into()),
            ..Default::default()
        })
        .unwrap();
    assert_eq!(a.value, Some(Value::Text("first\n語\n次".into())));
    assert!(key(&mut s, 0xff0d, "", false, false).is_none());
    assert_eq!(
        editor_node(&mut s).text.unwrap().lines,
        vec![0..6, 6..10, 10..13]
    );
}
#[test]
fn text_view_reader_selection_and_clipboard_cross_lines() {
    let mut s = document("A\n語B");
    s.respond(&"edit".into(), Request::SetSelection(0..5));
    key(&mut s, 0x78, "", true, false);
    let requests = s.take_host_requests();
    let [HostRequest::Cut { text: cut, target }] = requests.as_slice() else {
        panic!("cut")
    };
    assert_eq!(cut, "A\n語");
    assert_eq!(text(&s), "A\n語B");
    s.reply(target, Request::CutAccepted);
    assert_eq!(text(&s), "B");
    let stale = paste_target(&mut s);
    key(&mut s, 0xff53, "", false, false);
    assert!(s.reply(&stale, Request::Paste("late".into())).is_none());
    let target = paste_target(&mut s);
    s.reply(&target, Request::Paste("1\r\n2\n3".into()));
    assert_eq!(text(&s), "B1\n2\n3");
}

#[test]
fn text_view_only_consumes_wheel_while_it_can_scroll() {
    let mut s = ViewState::new(100);
    let view = Node::scroll(
        "outer",
        Node::column(
            "content",
            vec![
                crate::TextView::new("edit", "Query", "changed", "line\n".repeat(32)).into(),
                Node::spacer("below").height(500.),
            ],
        ),
    );
    lay(&mut s, &view, 320.);
    s.pointer_motion(50., 50.);
    assert!(s.scroll(ScrollBy::Pixels(5000.)));
    assert_eq!(s.window(&"outer".into()).unwrap().0, 0.);
    assert!(s.scroll(ScrollBy::Pixels(40.)));
    assert_eq!(s.window(&"outer".into()).unwrap().0, 40.);
}

#[test]
fn text_view_pointer_selects_across_a_break_and_page_keys_reveal_the_caret() {
    let mut s = document(&"one\ntwo\n".repeat(12));
    let g = editor_node(&mut s).text.unwrap().geometry.unwrap();
    let at = |i: usize| {
        let r = g.spans.iter().find(|b| b.range.start == i).unwrap().caret;
        (r.x, r.y + r.height / 2.)
    };
    let (x, y) = at(1);
    s.pointer_motion(x, y);
    s.button(true, Instant::now());
    let (x, y) = at(5);
    s.pointer_motion(x, y);
    s.button(false, Instant::now());
    let input = s.text_input();
    assert_eq!((input.anchor, input.cursor), (1, 5));
    let selected = pixels(&s);
    key(&mut s, 0xff56, "", false, true);
    let input = s.text_input();
    assert_eq!(input.anchor, 1);
    assert!(input.cursor > 5);
    assert_ne!(pixels(&s), selected);
    key(&mut s, 0xff55, "", false, false);
    assert!(s.text_input().cursor < input.cursor);
}

#[test]
fn centered_entry_tracks_caret_and_recenters_after_overflow() {
    let mut s = ViewState::new(100);
    let style = crate::tests::types().style(Type::Title1, Weight::Regular);
    for (text, width) in [
        ("", 220.),
        ("abc", 220.),
        ("abcdefghijklmnopqrst", 90.),
        ("a", 220.),
    ] {
        let n: Node = Entry::new("edit", "Name", "changed", text)
            .bare()
            .centered(style.clone())
            .into();
        lay(&mut s, &n, width);
        s.request(&"edit".into(), false);
        key(&mut s, 0xff57, "", false, false);
        lay(&mut s, &n, width);
        let end = s.text_input().rect[0];
        assert!(end <= width as i32 + 1);
        if width > 100. {
            key(&mut s, 0xff50, "", false, false);
            let start = s.text_input().rect[0];
            assert!(
                (start + end - width as i32).abs() < 4,
                "{text} {start} {end}"
            );
        }
    }
}

fn selected(s: &ViewState) -> (usize, usize) {
    let i = s.text_input();
    (i.anchor.min(i.cursor), i.anchor.max(i.cursor))
}

/// Two quick presses, without a word from the surface about what is quick: a dialog, the lock
/// screen and the shell's panels are views as a window's page is.
#[test]
fn a_double_press_selects_in_a_view_no_surface_told_anything() {
    let now = Instant::now();
    let twice = |view: Node, key: &str, typed: bool| {
        let key = Key::from(key);
        let mut s = ViewState::new(100);
        lay(&mut s, &view, 520.);
        s.request(&key, false);
        if typed {
            type_in(&mut s, "abcd");
            lay(&mut s, &view, 520.);
        }
        let r = s.rect(&key).unwrap();
        s.pointer_motion(r[0] + 24., r[1] + r[3] / 2.);
        for _ in 0..2 {
            s.button(true, now);
            s.button(false, now);
        }
        s
    };
    let s = twice(
        crate::Entry::new("f", "Name", "edit", "Nidara").into(),
        "f",
        false,
    );
    assert_eq!(selected(&s), (0, 6));
    let mut s = twice(
        crate::PasswordEntry::new("f", "Key", "edit").into(),
        "f",
        true,
    );
    // A password says nothing of its selection to the input method; typing over it shows it.
    let change = s.ime(&nk_wayland::ImeBatch {
        commit: Some("z".into()),
        ..Default::default()
    });
    assert!(matches!(change.unwrap().value, Some(Value::Secret(ref s)) if s.as_str() == "z"));
}

/// The magnifier is the field's: a selection may start on it.
#[test]
fn a_selection_may_start_on_the_search_glyph() {
    let view: Node = crate::SearchEntry::new("f", "Search", "edit", "abcd", "Clear").into();
    let mut s = ViewState::new(100);
    lay(&mut s, &view, 520.);
    let icon = s.rect(&"f/input/icon".into()).unwrap();
    let text = s.rect(&"f/input/viewport".into()).unwrap();
    let y = icon[1] + icon[3] / 2.;
    s.pointer_motion(icon[0] + 2., y);
    s.button(true, Instant::now());
    s.pointer_motion(text[0] + 200., y);
    s.button(false, Instant::now());
    assert_eq!(selected(&s), (0, 4));
}
