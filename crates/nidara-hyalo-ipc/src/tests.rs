use super::*;
use serde_json::{Value, json};

fn window(id: u64) -> WindowInfo {
    WindowInfo {
        id,
        app_id: "org.example.App".into(),
        title: "A title".into(),
        initial_app_id: "org.example.App".into(),
        initial_title: "First".into(),
        pid: Some(42),
        steam_app: Some(570),
        xwayland: true,
        parent: Some(1),
        workspace: 3,
        output: "DP-1".into(),
        floating: true,
        fullscreen: Fullscreen::Maximized,
        pinned: true,
        pseudo: true,
        focused: true,
        visible: true,
        minimized: true,
        minimized_order: 7,
        minimize_target: Some([1., 2., 3., 4.]),
        drawn: Some([5., 6., 7., 8.]),
        focus_order: 9,
        demands_attention: true,
        x: 10,
        y: 11,
        width: 12,
        height: 13,
        look: Look {
            rounded: true,
            backdrop: true,
            follow_level: true,
        },
        title_bar: 30,
        controls: Some([0., 0., 60., 20.]),
        controls_answers: Some(AnswersInfo {
            revision: 2,
            shapes: vec![ShapeAnswerInfo {
                shape: 0,
                measured: true,
                r: 0.5,
                c: 0.25,
                settled: true,
                shadow_gain: 1.,
            }],
            washes: vec![WashInfo {
                id: 1,
                strength: 0.5,
                lift: [0.1, 0.2, 0.3],
                gain: [0.4, 0.5, 0.6],
                settled: false,
            }],
        }),
        glass: Some(WindowGlassInfo {
            shapes: 2,
            compositor_paints: true,
        }),
        background: Some(WindowBackgroundInfo {
            color: [0.1, 0.2, 0.3],
            level: BackgroundLevel::Tinted,
            own_level: true,
            opacity: 0.8,
        }),
        layers: vec![WindowLayerInfo {
            x: 1.,
            y: 2.,
            width: 3.,
            height: 4.,
            scale: 1.25,
            opacity: 0.5,
            glass_shapes: 1,
            answers: None,
        }],
    }
}

fn workspace(id: i32) -> WorkspaceInfo {
    WorkspaceInfo {
        id,
        name: id.to_string(),
        output: "DP-1".into(),
        special: false,
        mode: WorkspaceMode::Tiling,
        windows: 2,
        active: true,
        focused: true,
        last_window: Some(4),
    }
}

fn output() -> OutputInfo {
    let mode = ModeInfo {
        width: 2560,
        height: 1440,
        refresh: 144_000,
        preferred: true,
    };
    OutputInfo {
        name: "DP-1".into(),
        make: "Make".into(),
        model: "Model".into(),
        serial: "S".into(),
        physical_size: (600, 340),
        enabled: true,
        powered: true,
        modes: vec![mode.clone()],
        current_mode: Some(mode),
        scale: 1.25,
        transform: "normal".into(),
        position: Some((0, 0)),
        logical_size: Some((2048, 1152)),
        vrr_supported: true,
        vrr_enabled: false,
        vrr: Vrr::Games,
    }
}

fn layer() -> LayerInfo {
    LayerInfo {
        output: "DP-1".into(),
        layer: "top".into(),
        namespace: "nidara-bar".into(),
        x: 0,
        y: 0,
        width: 2048,
        height: 40,
        glass: Some(GlassInfo {
            shapes: 1,
            compositor_paints: true,
            refraction: vec![2.],
            shadows: vec![[0.3, 8.]],
            scrims: vec![ScrimInfo {
                kind: "veil".into(),
                shapes: 1,
                strength: 0.4,
            }],
            toned: 1,
            blurs: vec!["mix 0/1/0".into()],
            fusion: vec![2],
        }),
        drawn: Some(vec![[0, 0, 10, 10]]),
    }
}

fn round_trip<T: Serialize + DeserializeOwned + PartialEq + std::fmt::Debug>(value: T) {
    let text = serde_json::to_string(&value).unwrap();
    let back: T = serde_json::from_str(&text).unwrap();
    assert_eq!(back, value, "{text}");
}

#[test]
fn every_request_round_trips() {
    let all = [
        Request::Version,
        Request::PowerInfo,
        Request::PowerWake,
        Request::PowerLock,
        Request::Outputs,
        Request::SetOutput {
            name: "DP-1".into(),
            enabled: Some(true),
            mode: Some("2560x1440@144".into()),
            scale: Some(1.25),
            transform: Some("90".into()),
            position: Some((10, 20)),
            vrr: Some(Vrr::On),
        },
        Request::OutputPower {
            name: None,
            on: false,
        },
        Request::Screenshot {
            path: "/tmp/x.png".into(),
            output: Some("DP-1".into()),
        },
        Request::Windows,
        Request::Workspaces,
        Request::Layers,
        Request::CursorPosition,
        Request::Stats,
        Request::Frames { id: 4 },
        Request::DebugOverlay { on: true },
        Request::Lock,
        Request::Idle,
        Request::Xwayland,
        Request::Wallpaper {
            path: "/a.png".into(),
            transition: Some("fade".into()),
            fit: Some("fill".into()),
            color: Some("#000000".into()),
            monitors: Some(BTreeMap::from([(
                "Make Model S".into(),
                MonitorWallpaper {
                    path: Some("/b.png".into()),
                    fit: None,
                    color: None,
                },
            )])),
        },
        Request::NightLight {
            temperature: Some(4500),
        },
        Request::MinimizeTargets {
            output: "DP-1".into(),
            namespace: "nidara-dock".into(),
            targets: BTreeMap::from([("12".into(), [1., 2., 3., 4.])]),
            pictured: BTreeSet::from(["12".into()]),
        },
        Request::OverviewStrip {
            output: "DP-1".into(),
            namespace: "nidara-bar".into(),
            panel: [1., 2., 3., 4.],
            under: 48.,
            corner: 8.,
            slots: BTreeMap::from([("2".into(), [[1., 2., 3., 4.], [5., 6., 7., 8.]])]),
        },
        Request::Do {
            command: "workspace 3".into(),
        },
        Request::ReloadConfig,
        Request::Config,
        Request::KeyboardLayout { set: Some(1) },
        Request::Settings {
            patch: json!({"idle": {"lock": 0}}),
        },
        Request::Quit,
        Request::EventStream { snapshot: true },
        Request::ObserveLaunch { token: "t".into() },
    ];
    for request in all {
        round_trip(request);
    }
}

#[test]
fn every_reply_round_trips() {
    let responses = [
        Response::Handled,
        Response::PowerInfo {
            power: json!({"docked": false}),
        },
        Response::Version {
            version: "0.14.0".into(),
        },
        Response::Outputs {
            outputs: vec![output()],
        },
        Response::Windows {
            windows: vec![window(4), window(5)],
        },
        Response::Workspaces {
            workspaces: vec![workspace(1)],
        },
        Response::Layers {
            layers: vec![layer()],
        },
        Response::CursorPosition { x: 1.5, y: 2.5 },
        Response::Stats {
            stats: json!({"outputs": []}),
        },
        Response::Frames {
            id: 4,
            times_ms: vec![1., 2.],
        },
        Response::Lock {
            locked: true,
            guard: false,
            surfaces: vec!["DP-1".into()],
        },
        Response::Idle {
            idle_secs: 3,
            inhibited: true,
            config: IdleInfo {
                screen_off: Some(300),
                lock: Some(0),
                suspend: Some(0),
                suspend_battery: Some(900),
                suspend_ac: Some(0),
                dim_before_off: Some(10),
            },
        },
        Response::Xwayland {
            display: Some(":0".into()),
            ready: true,
            scale: 1.,
            overrides: 2,
        },
        Response::Config {
            config: json!({"idle": {"lock": 600}}),
        },
        Response::KeyboardLayout {
            layouts: vec!["Spanish".into()],
            active: 0,
        },
        Response::Settings { changed: true },
        Response::LaunchObserved {
            launch: 3,
            already: Some(Outcome::Window {
                window: 9,
                honoured: true,
            }),
        },
    ];
    for response in responses {
        round_trip(Reply::Ok(response));
    }
    round_trip(Reply::Error("no window 9".into()));
    round_trip(Reply::AccessDenied {
        error: "enable computer control".into(),
        code: "AccessDenied".into(),
    });
}

fn stamped(event: Event, serial: u64) -> Stamped {
    let text = serde_json::to_string(&StampedRef {
        event: &event,
        epoch: 7,
        serial,
        time_us: 100,
    })
    .unwrap();
    serde_json::from_str(&text).unwrap()
}

#[test]
fn every_event_round_trips_with_its_stamp() {
    let all = [
        Event::OutputsChanged {
            outputs: vec![output()],
        },
        Event::WindowsChanged {
            windows: vec![window(4)],
        },
        Event::WorkspacesChanged {
            workspaces: vec![workspace(2)],
        },
        Event::FocusChanged { id: None },
        Event::WindowTitleChanged {
            id: 4,
            title: "t".into(),
        },
        Event::ConfigReloaded,
        Event::PowerStateChanged,
        Event::IdleInhibitorsChanged,
        Event::ConfigError {
            message: "bad".into(),
        },
        Event::LockChanged { locked: true },
        Event::Switcher {
            step: SwitchStep::NextWindow,
        },
        Event::Overview {
            overview: Some(Overview {
                output: "DP-1".into(),
                desktops: vec![OverviewDesktop {
                    id: 1,
                    mode: WorkspaceMode::Tiling,
                }],
                desktop: 1,
                card: [1., 2., 3., 4.],
                windows: vec![OverviewWindow {
                    id: 4,
                    at: [1., 2., 3., 4.],
                }],
                selected: Some(4),
                over: None,
                settled: true,
            }),
        },
        Event::Snapshot {
            windows: vec![window(4)],
            workspaces: vec![workspace(1)],
            focus: Some(4),
            locked: false,
            idle: true,
            idle_since_us: 5,
            session_active: true,
            sleeping: false,
        },
        Event::FocusTransition {
            id: Some(4),
            app_id: Some("a".into()),
        },
        Event::AttentionChanged {
            id: 4,
            demands: true,
        },
        Event::IdleChanged {
            idle: true,
            since_us: 9,
        },
        Event::SessionActiveChanged { active: false },
        Event::SleepChanged { sleeping: true },
        Event::LaunchOutcome {
            launch: 3,
            outcome: Outcome::Refused { window: 4 },
        },
        Event::LaunchOutcome {
            launch: 4,
            outcome: Outcome::Expired,
        },
    ];
    for (serial, event) in all.into_iter().enumerate() {
        let back = stamped(event.clone(), serial as u64 + 1);
        assert_eq!(
            back,
            Stamped {
                event,
                epoch: 7,
                serial: serial as u64 + 1,
                time_us: 100
            }
        );
    }
}

/// What a Hyalo of before this crate wrote for a window, verbatim: the wire did not change.
#[test]
fn a_window_as_hyalo_always_wrote_it_reads() {
    let line = r#"{"id":4,"app_id":"kitty","title":"~","initial_app_id":"kitty","initial_title":"~","pid":10,"steam_app":null,"xwayland":false,"parent":null,"workspace":1,"output":"DP-1","floating":false,"fullscreen":"fullscreen","pinned":false,"pseudo":false,"focused":true,"visible":true,"minimized":false,"minimized_order":0,"minimize_target":null,"drawn":null,"focus_order":3,"demands_attention":false,"x":0,"y":0,"width":800,"height":600,"look":{"rounded":true,"backdrop":false,"follow_level":false},"title_bar":0,"controls":null}"#;
    let w: WindowInfo = serde_json::from_str(line).unwrap();
    assert_eq!(
        (w.id, w.fullscreen, w.focus_order),
        (4, Fullscreen::Fullscreen, 3)
    );
    // And this crate writes it back the same way.
    let again: Value = serde_json::to_value(&w).unwrap();
    assert_eq!(again, serde_json::from_str::<Value>(line).unwrap());
}

#[test]
fn an_older_client_reads_a_newer_hyalo_and_a_newer_one_an_older() {
    // A field this reader does not know is ignored.
    let newer = json!({"id": 4, "app_id": "a", "a_field_from_later": {"x": 1}});
    let w: WindowInfo = serde_json::from_value(newer).unwrap();
    assert_eq!((w.id, w.app_id.as_str()), (4, "a"));
    // A field the writer did not have yet reads as its default.
    let older = json!({"id": 5});
    let w: WindowInfo = serde_json::from_value(older).unwrap();
    assert_eq!(
        (w.id, w.fullscreen, w.look),
        (5, Fullscreen::None, Look::default())
    );
    let idle: IdleInfo = serde_json::from_value(json!({"lock": 600})).unwrap();
    assert_eq!(
        (idle.lock, idle.screen_off),
        (Some(600), None),
        "a missing step is None, never 0"
    );
}

#[test]
fn nothing_without_its_identity_is_read() {
    assert!(serde_json::from_value::<WindowInfo>(json!({"app_id": "a"})).is_err());
    assert!(
        serde_json::from_value::<WorkspaceInfo>(json!({"id": 1})).is_err(),
        "no mode"
    );
    assert!(serde_json::from_value::<WorkspaceInfo>(json!({"mode": "tiling"})).is_err());
    assert!(serde_json::from_value::<OutputInfo>(json!({"scale": 1.0})).is_err());
}

#[test]
fn a_reply_keeps_the_items_it_can_read_and_an_event_reads_all_or_nothing() {
    let reply =
        json!({"ok": {"kind": "windows", "windows": [{"id": 1}, {"app_id": "no id"}, {"id": 3}]}});
    let Reply::Ok(Response::Windows { windows }) = serde_json::from_value(reply).unwrap() else {
        panic!("not a window list")
    };
    assert_eq!(windows.iter().map(|w| w.id).collect::<Vec<_>>(), [1, 3]);
    let event = json!({"event": "windows_changed", "epoch": 7, "serial": 2, "time_us": 1,
        "windows": [{"id": 1}, {"app_id": "no id"}]});
    assert!(
        serde_json::from_value::<Stamped>(event).is_err(),
        "the observer must not miss a window"
    );
}

#[test]
fn an_unknown_event_takes_its_serial_and_names_nothing() {
    let event =
        json!({"event": "from_a_later_hyalo", "epoch": 7, "serial": 9, "time_us": 1, "id": 4});
    let read: Stamped = serde_json::from_value(event).unwrap();
    assert_eq!((read.event, read.serial), (Event::Unknown, 9));
    // But a stamp is never optional.
    assert!(
        serde_json::from_value::<Stamped>(json!({"event": "config_reloaded", "serial": 1}))
            .is_err()
    );
}

#[test]
fn replies_say_how_they_were_refused() {
    let read = |v: Value| serde_json::from_value::<Reply>(v).unwrap().into_result();
    assert_eq!(
        read(json!({"ok": {"kind": "handled"}})),
        Ok(Response::Handled)
    );
    assert_eq!(
        read(json!({"error": "no window 9"})),
        Err(client::Error::Refused("no window 9".into()))
    );
    assert_eq!(
        read(json!({"error": {"message": "old shape"}})),
        Err(client::Error::Refused("old shape".into()))
    );
    assert_eq!(
        read(json!({"error": "enable computer control", "code": "AccessDenied"})),
        Err(client::Error::Denied {
            error: "enable computer control".into(),
            code: "AccessDenied".into()
        })
    );
    assert!(serde_json::from_value::<Reply>(json!({"neither": true})).is_err());
    assert!(serde_json::from_value::<Reply>(json!({"ok": {"kind": "no_such_kind"}})).is_err());
}

#[test]
fn vrr_is_a_bool_or_games_and_nothing_else() {
    for (wire, vrr) in [
        (json!(false), Vrr::Off),
        (json!(true), Vrr::On),
        (json!("games"), Vrr::Games),
    ] {
        assert_eq!(serde_json::from_value::<Vrr>(wire.clone()).unwrap(), vrr);
        assert_eq!(serde_json::to_value(vrr).unwrap(), wire);
    }
    assert!(serde_json::from_value::<Vrr>(json!("always")).is_err());
}

#[test]
fn a_line_is_read_whole_or_not_at_all() {
    let mut whole = std::io::Cursor::new(b"{\"ok\":{\"kind\":\"handled\"}}\n".to_vec());
    assert_eq!(client::reply(&mut whole), Ok(Response::Handled));
    let mut cut = std::io::Cursor::new(b"{\"ok\":{\"kind\":\"handled\"}}".to_vec());
    assert_eq!(client::reply(&mut cut), Err(client::Error::Incomplete));
    let mut empty = std::io::Cursor::new(vec![]);
    assert_eq!(client::reply(&mut empty), Err(client::Error::Incomplete));
    let mut junk = std::io::Cursor::new(b"not json\n".to_vec());
    assert!(matches!(
        client::reply(&mut junk),
        Err(client::Error::Malformed(_))
    ));
}

#[test]
fn a_client_finds_its_socket() {
    // One test touches the environment, so no other can race it.
    let saved =
        ["HYALO_SOCKET", "XDG_RUNTIME_DIR", "WAYLAND_DISPLAY"].map(|k| (k, std::env::var_os(k)));
    unsafe {
        std::env::set_var("HYALO_SOCKET", "/run/x/hyalo.sock");
        std::env::set_var("XDG_RUNTIME_DIR", "/run/user/1000");
        std::env::set_var("WAYLAND_DISPLAY", "wayland-1");
    }
    assert_eq!(socket(), Some(PathBuf::from("/run/x/hyalo.sock")));
    unsafe { std::env::remove_var("HYALO_SOCKET") };
    assert_eq!(
        socket(),
        Some(PathBuf::from("/run/user/1000/nidara-hyalo.wayland-1.sock"))
    );
    unsafe { std::env::set_var("WAYLAND_DISPLAY", "/run/user/1000/wayland-1") };
    assert_eq!(
        socket(),
        Some(PathBuf::from("/run/user/1000/nidara-hyalo.wayland-1.sock"))
    );
    assert_eq!(
        socket_path("wayland-1"),
        PathBuf::from("/run/user/1000/nidara-hyalo.wayland-1.sock")
    );
    unsafe { std::env::remove_var("XDG_RUNTIME_DIR") };
    assert_eq!(socket(), None);
    for (k, v) in saved {
        match v {
            Some(v) => unsafe { std::env::set_var(k, v) },
            None => unsafe { std::env::remove_var(k) },
        }
    }
}

#[tokio::test]
async fn the_tokio_client_asks_in_order_and_reads_the_reply() {
    use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
    let (mut ours, theirs) = tokio::net::UnixStream::pair().unwrap();
    let hyalo = tokio::spawn(async move {
        let mut lines = BufReader::new(theirs);
        let mut asked = vec![];
        for _ in 0..2 {
            let mut line = String::new();
            lines.read_line(&mut line).await.unwrap();
            asked.push(serde_json::from_str::<Request>(&line).unwrap());
        }
        lines
            .get_mut()
            .write_all(b"{\"ok\":{\"kind\":\"launch_observed\",\"launch\":3,\"already\":null}}\n")
            .await
            .unwrap();
        asked
    });
    let launch = Request::ObserveLaunch { token: "t".into() };
    let stream = Request::EventStream { snapshot: true };
    tokio_client::send(&mut ours, &[&launch, &stream])
        .await
        .unwrap();
    let mut reader = tokio::io::BufReader::new(ours);
    assert_eq!(
        tokio_client::reply(&mut reader).await,
        Ok(Response::LaunchObserved {
            launch: 3,
            already: None
        })
    );
    assert_eq!(hyalo.await.unwrap(), [launch, stream]);
}
