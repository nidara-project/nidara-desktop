// SPDX-License-Identifier: GPL-3.0-or-later
use super::*;
fn item() -> Item {
    Item {
        handle: "h".into(),
        generation: 1,
        owner: ":1.9".into(),
        path: "/item".into(),
        interface: ITEM_IFACES[0].into(),
        registration: String::new(),
        watched_name: String::new(),
        pid: 0,
        ready: true,
        version: 0,
        field_versions: Default::default(),
        props: Default::default(),
        icons: Default::default(),
    }
}
#[test]
fn pixmaps_are_exact_bounded_and_network_order() {
    let mut i = item();
    i.apply(
        HashMap::from([(
            "IconPixmap".into(),
            val(vec![
                (i32::MAX, i32::MAX, vec![0u8]),
                (-1, 1, vec![0]),
                (1, 1, vec![0, 1, 2]),
                (1, 1, vec![128, 10, 20, 30]),
                (1, 1, vec![0, 0, 0, 0, 0]),
            ]),
        )]),
        0,
    );
    assert_eq!(i.icon("normal", 16).unwrap(), (1, 1, vec![10, 20, 30, 128]));
    assert!(i.icon("normal", 0).is_err());
    assert!(i.icon("overlay", 16).is_err());
    i.apply(
        HashMap::from([("IconPixmap".into(), val(vec![(1, 1, vec![255u8; 4])]))]),
        model::TOTAL_BYTES,
    );
    assert!(i.icon("normal", 16).is_err());
    i.apply(
        HashMap::from([
            ("IconThemePath".into(), val("relative/path")),
            ("Title".into(), val("é".repeat(3000))),
        ]),
        0,
    );
    assert_eq!(text(&i.props, "IconThemePath"), "");
    assert_eq!(text(&i.props, "Title").len(), 4096);
    assert!(!bool::try_from(i.metadata().get("ItemIsMenu").unwrap()).unwrap());
}
#[test]
fn snapshots_do_not_contain_sender_pixmaps() {
    let mut i = item();
    i.apply(
        HashMap::from([
            (
                "ToolTip".into(),
                val((
                    "icon",
                    vec![(1i32, 1i32, vec![0u8; 4])],
                    "title",
                    "description",
                )),
            ),
            ("Status".into(), val("Passive")),
            ("Menu".into(), val(Path::try_from("/menu").unwrap())),
        ]),
        0,
    );
    let p = i.metadata();
    assert_eq!(text(&p, "Status"), "Passive");
    assert!(bool::try_from(&p["MenuAvailable"]).unwrap());
    assert_eq!(
        <(String, String, String)>::try_from(p["ToolTip"].clone())
            .unwrap()
            .1,
        "title"
    );
}

#[test]
fn subscriptions_exclude_unrelated_session_traffic() {
    let rules = signal_rules().unwrap();
    let signal = |iface: &str, member: &str| {
        zbus::message::Message::signal("/fixture", iface, member)
            .unwrap()
            .build(&())
            .unwrap()
    };
    let accepts = |m: &zbus::Message| rules.iter().any(|r| r.matches(m).unwrap());
    assert!(!accepts(&signal("org.example.Other", "Changed")));
    assert!(!accepts(&signal("com.canonical.dbusmenu", "Unrelated")));
    let properties = |iface: &str| {
        zbus::message::Message::signal(
            "/fixture",
            "org.freedesktop.DBus.Properties",
            "PropertiesChanged",
        )
        .unwrap()
        .build(&(iface, Props::new(), Vec::<String>::new()))
        .unwrap()
    };
    assert!(!accepts(&properties("org.mpris.MediaPlayer2.Player")));
    for iface in ITEM_IFACES {
        assert!(accepts(&signal(iface, "NewIcon")));
        assert!(accepts(&properties(iface)));
    }
    for member in ["LayoutUpdated", "ItemsPropertiesUpdated"] {
        assert!(accepts(&signal("com.canonical.dbusmenu", member)));
    }
}
#[test]
fn missing_properties_have_wire_typed_defaults() {
    for field in ["IconPixmap", "AttentionIconPixmap", "OverlayIconPixmap"] {
        assert!(
            model::Pixmaps::try_from(model::property_default(field))
                .unwrap()
                .is_empty()
        );
    }
    let (_, pixmap, title, description) =
        <(String, model::Pixmaps, String, String)>::try_from(model::property_default("ToolTip"))
            .unwrap();
    assert!(pixmap.is_empty() && title.is_empty() && description.is_empty());
    assert_eq!(
        Path::try_from(model::property_default("Menu"))
            .unwrap()
            .as_str(),
        "/"
    );
    assert!(!bool::try_from(model::property_default("ItemIsMenu")).unwrap());
    assert_eq!(
        String::try_from(model::property_default("Status")).unwrap(),
        "Active"
    );
}

/// What the fake item says when asked, and how often it was asked.
#[derive(Default)]
struct Said {
    title: String,
    status: String,
    reads: u32,
}
struct FakeItem(Arc<std::sync::Mutex<Said>>);
#[zbus::interface(name = "org.kde.StatusNotifierItem")]
impl FakeItem {
    #[zbus(property)]
    fn id(&self) -> String {
        self.0.lock().unwrap().reads += 1;
        "fixture".into()
    }
    #[zbus(property)]
    fn title(&self) -> String {
        self.0.lock().unwrap().title.clone()
    }
    #[zbus(property)]
    fn status(&self) -> String {
        self.0.lock().unwrap().status.clone()
    }
    #[zbus(property)]
    fn menu(&self) -> Path {
        Path::try_from("/menu").unwrap()
    }
}
struct FakeMenu;
#[zbus::interface(name = "com.canonical.dbusmenu")]
impl FakeMenu {
    fn about_to_show(&self, _id: i32) -> bool {
        false
    }
    fn get_layout(
        &self,
        parent: i32,
        _depth: i32,
        _fields: Vec<String>,
    ) -> (u32, (i32, Props, Vec<OwnedValue>)) {
        let row = (
            1i32,
            Props::from([("label".into(), val("Row"))]),
            Vec::<OwnedValue>::new(),
        );
        (1, (parent, Props::new(), vec![val(row)]))
    }
}

/// An item that signals without end, in each of the ways an item can: the connection every
/// service answers on stays free, and the item is read and passed on at a bounded rate.
#[test]
fn an_item_that_floods_the_bus_blocks_nothing() {
    if crate::media::tests::on_private_bus(
        "tray::tests::an_item_that_floods_the_bus_blocks_nothing",
    ) {
        tokio::runtime::Runtime::new().unwrap().block_on(flood());
    }
}
async fn flood() {
    const FLOOD: Duration = Duration::from_secs(3);
    const ITEM: &str = "/StatusNotifierItem";
    let said = Arc::new(std::sync::Mutex::new(Said {
        title: "First".into(),
        status: "Active".into(),
        reads: 0,
    }));
    let conn = zbus::connection::Builder::session()
        .unwrap()
        .name("org.nidara.Session")
        .unwrap()
        .build()
        .await
        .unwrap();
    serve(&conn).await.unwrap();
    let app = zbus::connection::Builder::session()
        .unwrap()
        .serve_at(ITEM, FakeItem(said.clone()))
        .unwrap()
        .serve_at("/menu", FakeMenu)
        .unwrap()
        .build()
        .await
        .unwrap();
    app.call_method(
        Some(WATCH_NAMES[0]),
        WATCH_PATH,
        Some(WATCH_NAMES[0]),
        "RegisterStatusNotifierItem",
        &(ITEM,),
    )
    .await
    .unwrap();

    let client = Connection::session().await.unwrap();
    let rule = zbus::MatchRule::builder()
        .msg_type(zbus::message::Type::Signal)
        .path(ROOT)
        .unwrap()
        .interface("org.nidara.Tray1")
        .unwrap()
        .build();
    let mut told = zbus::MessageStream::for_match_rule(rule, &client, Some(100_000))
        .await
        .unwrap();
    let host = Proxy::new(&client, "org.nidara.Session", ROOT, "org.nidara.Tray1")
        .await
        .unwrap();
    let snapshot = async || -> Props {
        let (_, mut items): (u64, Vec<Props>) = host.call("GetSnapshot", &()).await.unwrap();
        items.pop().expect("the item is there")
    };
    host.call::<_, _, ()>("RegisterHost", &()).await.unwrap();
    let item = snapshot().await;
    let (token, _, rows): (String, u32, Vec<Props>) = host
        .call(
            "OpenMenu",
            &(
                text(&item, "Handle"),
                u64::try_from(&item["Generation"]).unwrap(),
                0i32,
            ),
        )
        .await
        .unwrap();
    assert_eq!(rows.len(), 1);
    let before = said.lock().unwrap().reads;

    let words = said.clone();
    let flooding = tokio::spawn(async move {
        let end = tokio::time::Instant::now() + FLOOD;
        let none = None::<&str>;
        let mut sent = 0u32;
        while tokio::time::Instant::now() < end {
            let status = ["Active", "NeedsAttention"][(sent / 3) as usize % 2];
            words.lock().unwrap().status = status.into();
            let kind = ITEM_IFACES[0];
            app.emit_signal(none, ITEM, kind, "NewStatus", &(status,))
                .await
                .unwrap();
            app.emit_signal(none, ITEM, kind, "NewTitle", &())
                .await
                .unwrap();
            let menu = "com.canonical.dbusmenu";
            app.emit_signal(none, "/menu", menu, "LayoutUpdated", &(1u32, 0i32))
                .await
                .unwrap();
            sent += 3;
            if sent.is_multiple_of(48) {
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        }
        // The last word, which must not be lost among the coalesced ones.
        words.lock().unwrap().title = "Last".into();
        words.lock().unwrap().status = "Passive".into();
        app.emit_signal(none, ITEM, ITEM_IFACES[0], "NewTitle", &())
            .await
            .unwrap();
        app.emit_signal(none, ITEM, ITEM_IFACES[0], "NewStatus", &("Passive",))
            .await
            .unwrap();
        (app, sent)
    });
    // Any service on the same connection: here the bus's own Peer interface.
    let mut slowest = Duration::ZERO;
    let (mut menus_read, mut menus_asked) = (0, 0);
    while !flooding.is_finished() {
        let asked = std::time::Instant::now();
        tokio::time::timeout(
            Duration::from_secs(1),
            client.call_method(
                Some("org.nidara.Session"),
                "/",
                Some("org.freedesktop.DBus.Peer"),
                "Ping",
                &(),
            ),
        )
        .await
        .expect("the session's connection answers during the flood")
        .unwrap();
        slowest = slowest.max(asked.elapsed());
        menus_asked += 1;
        let read: zbus::Result<(u32, Vec<Props>)> = host.call("ReadMenu", &(&token, 0i32)).await;
        menus_read += u32::from(read.is_ok());
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    let (_app, sent) = flooding.await.unwrap();
    let settled = tokio::time::Instant::now() + Duration::from_secs(5);
    loop {
        let now = snapshot().await;
        if text(&now, "Title") == "Last" && text(&now, "Status") == "Passive" {
            break;
        }
        assert!(
            tokio::time::Instant::now() < settled,
            "the last word is lost"
        );
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    let mut published = BTreeMap::<String, u128>::new();
    while let Ok(Some(message)) =
        tokio::time::timeout(Duration::from_millis(600), told.next()).await
    {
        let message = message.unwrap();
        let member = message.header().member().unwrap().to_string();
        *published.entry(member).or_default() += 1;
    }
    let reads = u128::from(said.lock().unwrap().reads - before);
    eprintln!(
        "{sent} signals sent, {published:?} published, item read {reads} times, \
         menu read {menus_read} of {menus_asked}, slowest answer {slowest:?}"
    );
    assert!(sent > 2000, "a flood was sent: {sent}");
    let turns = FLOOD.as_millis() / 250 + 4;
    for member in ["Changed", "MenuChanged"] {
        let n = published.get(member).copied().unwrap_or_default();
        assert!(
            (1..=turns).contains(&n),
            "the flood is not passed on to our own clients: {n} {member}"
        );
    }
    assert!(
        reads <= turns,
        "the item is asked at a bounded rate: {reads}"
    );
    assert!(
        menus_read * 2 > menus_asked,
        "its menu can still be read: {menus_read} of {menus_asked}"
    );
}
