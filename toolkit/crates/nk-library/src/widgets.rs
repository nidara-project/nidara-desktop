// SPDX-License-Identifier: LGPL-3.0-or-later
//! The library's widgets: Nidara's own pieces and those a desktop toolkit leaves to a library
//! over it, each built on the toolkit's.
use crate::assemblies::FontChoice;
use crate::components::{
    CapacityInk, CapacityPart, Crop, MapLabels, MapMarker, MapShapes, MapView,
};
use crate::style::LibraryTokens;
use nk_view::making::Make;
use nk_view::{
    Align, Button, Column, Corner, DeckPage, FixedState, Group, Image, Ink, Key, Kind, Label, Node,
    Padding, PageDeck, Part, Radius, Role, Row, SearchEntry, Space, Type, TypeStyle, Value, Wash,
    Weight, Widget,
};

/// A piece that is one node, with what every piece can be asked.
macro_rules! widget {
    ($(#[$m:meta])* $name:ident) => {
        $(#[$m])*
        #[derive(Clone, Debug)]
        #[must_use]
        pub struct $name(pub(crate) Node);
        impl From<$name> for Node {
            fn from(w: $name) -> Node {
                w.0
            }
        }
        impl Widget for $name {
            fn map(self, f: impl FnOnce(Node) -> Node) -> Self {
                Self(f(self.0))
            }
        }
    };
}
/// The settings of a control that pass straight to its node.
macro_rules! control_setters {
    () => {
        pub fn enabled(self, on: bool) -> Self {
            Self(self.0.enabled(on))
        }
        /// What a reader says after its name.
        pub fn description(self, text: impl Into<String>) -> Self {
            Self(self.0.description(text))
        }
        /// Drawn only while `pane` is hovered or holds the focus.
        pub fn revealed_with(self, pane: impl Into<Key>) -> Self {
            Self(self.0.revealed_with(pane))
        }
        /// The gallery's states side by side: shown in `state` for good.
        pub fn shown(self, state: FixedState) -> Self {
            Self(self.0.shown(state))
        }
        /// The pointer passes through it; keys and readers still reach it.
        pub fn keys_only(self) -> Self {
            Self(self.0.keys_only())
        }
        pub fn corner(self, corner: Corner) -> Self {
            Self(self.0.corner(corner))
        }
        pub fn wash(self, w: Wash) -> Self {
            Self(self.0.wash(w))
        }
        /// An application payload carried with its activation.
        pub fn value(self, value: Value) -> Self {
            Self(self.0.value(value))
        }
    };
}
pub(crate) use {control_setters, widget};

/// One page of a [NavigationStack]: its key, its title, and its content when it is on top.
#[derive(Clone, Debug)]
#[must_use]
pub struct NavigationPage {
    key: Key,
    title: String,
    page: Option<Node>,
}
impl NavigationPage {
    pub fn new(key: impl Into<Key>, title: impl Into<String>, page: impl Into<Node>) -> Self {
        Self {
            key: key.into(),
            title: title.into(),
            page: Some(page.into()),
        }
    }
    /// A page under the top one: not built, its retained state kept until it is popped.
    pub fn lazy(key: impl Into<Key>, title: impl Into<String>) -> Self {
        Self {
            key: key.into(),
            title: title.into(),
            page: None,
        }
    }
}
widget!(
    /// Controls of a window's header in one capsule of glass, as tall as its back and forward
    /// buttons (`WindowModel::header`): buttons that are only a glyph (`nk::Button::icon`),
    /// the ways to see something (each `.role(Role::Radio).marked(…)`), a menu
    /// (`nk::MenuButton`). What does different work goes in another capsule.
    HeaderCapsule
);
impl HeaderCapsule {
    pub fn new(key: impl Into<Key>, items: Vec<Node>) -> Self {
        let key = key.into();
        let row = Row::new(format!("{}/items", key.0), items)
            .gap(Space::S1)
            .padding(Padding::all(Space::S1))
            .align(Align::Center);
        Self(nk_view::Frame::new(key, Corner::Pill, row).glass().into())
    }
    /// Over the page itself and not in a window's header (`WindowModel::foot`): its glass is
    /// drawn over what the page shows under it.
    pub fn over_content(self) -> Self {
        Self(self.0.over_content())
    }
}
widget!(
    /// Pictures in one row that scrolls across (a gallery's thumbnails, the frames of a film),
    /// one of them chosen: a press or the arrows report `action` with `Value::Index`, and the
    /// chosen one comes to the middle. The wheel and a touchpad's sideways scroll move it. It
    /// is as wide as its place and draws past its start up to the window's edge, so in a page
    /// that goes to the edges (`Window::with_page_to_edges`) it passes under the sidebar.
    ///
    /// The app holds the rasters (`Window::set_pictures`): `Window::value` of its key is the
    /// first picture that shows, to decode from there on.
    FilmStrip
);
impl FilmStrip {
    /// `films` are each picture's raster identifier, its name, and the glyph shown while there
    /// is no raster; `side` is how large each is.
    pub fn new(
        key: impl Into<Key>,
        name: impl Into<String>,
        action: impl Into<String>,
        films: impl IntoIterator<Item = (String, String, String)>,
        selected: Option<usize>,
        side: f64,
    ) -> Self {
        let films = (films.into_iter())
            .map(|(picture, name, icon)| crate::components::Film {
                picture,
                name,
                icon,
            })
            .collect();
        let key = key.into();
        let body = Node::spacer(format!("{}/body", key.0));
        let part = Part::custom(crate::components::FilmStrip {
            films,
            selected,
            side,
            open: None,
        });
        Self(Node::control(key, name.into(), action.into(), body).part(part))
    }
    /// How tall the strip is with pictures of `side`: the ring round the chosen one included.
    pub fn height(side: f64) -> f64 {
        side + 2. * crate::components::film_strip::RING
    }
    /// Reported with the index on a second click or Enter.
    pub fn open(mut self, action: impl Into<String>) -> Self {
        if let Kind::Control(c) = &mut self.0.kind
            && let Some(strip) =
                (c.part.as_mut()).and_then(|p| p.as_custom_mut::<crate::components::FilmStrip>())
        {
            strip.open = Some(action.into());
        }
        self
    }
}
widget!(
    /// Pages pushed one over another, the top one on show (`Adw.NavigationView`, SwiftUI's
    /// `NavigationStack`, VIEW.md §21). The app holds the path; pushing slides the new page
    /// in from the end, popping brings the one under it back from the start with the state
    /// it had. In a window, the frame's back button and title serve it (`Page { title,
    /// can_back }`); in a dialog, [NavigationStack::header] draws its own.
    NavigationStack
);
impl NavigationStack {
    /// `path` is bottom first; its last page is on top and must carry its content. The window's
    /// frame gives it a back button and a title.
    pub fn new(key: impl Into<Key>, path: Vec<NavigationPage>) -> Self {
        Self(Self::deck(key.into(), path).0)
    }
    /// The same, with its own header for where no frame gives one (a dialog): a back button
    /// named after the page under the top one, which reports `back`, and the top page's title.
    pub fn with_header(
        key: impl Into<Key>,
        path: Vec<NavigationPage>,
        back: impl Into<String>,
    ) -> Self {
        let key = key.into();
        let (deck, titles) = Self::deck(key.clone(), path);
        let k = |s: &str| format!("{}/{s}", key.0);
        let mut header = vec![];
        if let [.., under, _] = titles.as_slice() {
            header.push(
                Button::with_child(
                    k("back"),
                    format!("Back to {under}"),
                    back,
                    Row::new(
                        k("back/content"),
                        vec![
                            Image::new(k("back/glyph"), "nd-pan-start", 16.).into(),
                            Label::new(k("back/label"), under.clone()).into(),
                        ],
                    )
                    .gap(Space::S1)
                    .align(nk_view::Align::Center),
                )
                .into(),
            );
        }
        if let Some(top) = titles.last() {
            header.push(
                Label::new(k("title"), top.clone())
                    .style((Type::Title3, Weight::Medium))
                    .lines(1)
                    .into(),
            );
        }
        let header = Row::new(k("header"), header)
            .gap(Space::S3)
            .align(nk_view::Align::Center);
        Self(
            Column::new(k("column"), vec![header.into(), deck.grow()])
                .gap(Space::S3)
                .into(),
        )
    }
    fn deck(key: Key, path: Vec<NavigationPage>) -> (Node, Vec<String>) {
        let Some(top) = path.last() else {
            nk_view::diagnostics::critical(format!("navigation stack {} has no page", key.0));
            return (Node::spacer(format!("{}/missing", key.0)), vec![]);
        };
        let visible = top.key.clone();
        let titles = path.iter().map(|p| p.title.clone()).collect();
        let pages = path
            .into_iter()
            .map(|p| match p.page {
                Some(page) => DeckPage::new(p.key, page),
                None => DeckPage::lazy(p.key),
            })
            .collect();
        (
            PageDeck::new(key, visible, pages).slide(true).into(),
            titles,
        )
    }
}
widget!(
    /// An app's windows, each its picture over its title, to choose one (the dock's window
    /// chooser; GNOME's and macOS's windows of an app, VIEW.md §31). At most the tokens' columns
    /// across, then rows, scrolling when it is given less height. Choosing window `n` reports
    /// `action` with `Value::Index(n)`. Usually the content of a popover pointing at the app.
    WindowChooser
);
impl WindowChooser {
    /// `name` is what a reader calls the list (the app's name); `icon` the picture identifier
    /// of the app's icon, shown for a window with no picture of its own.
    pub fn new(
        key: impl Into<Key>,
        name: impl Into<String>,
        action: impl Into<String>,
        windows: Vec<crate::components::WindowEntry>,
        icon: Option<String>,
    ) -> Self {
        Self(Node::drawing(
            key,
            Part::custom(crate::components::WindowChooser {
                name: name.into(),
                action: action.into(),
                windows,
                icon,
                marks: false,
                chosen: None,
                points: false,
                across: None,
            }),
        ))
    }
    /// At most `n` across (`Gtk.FlowBox`'s max-children-per-line), for a place narrower than
    /// the view that holds it: the chooser sees only the view's width.
    pub fn columns(mut self, n: usize) -> Self {
        if let Kind::Drawing(d) = &mut self.0.kind
            && let Some(c) = d.part.as_custom_mut::<crate::components::WindowChooser>()
        {
            c.across = Some(n);
        }
        self
    }
    /// It marks its choice instead of taking it, `chosen` the marked window: a share
    /// dialog's first step, whose own button takes it (#1194). Choosing still reports
    /// `action` with `Value::Index(n)`; the app marks `n`.
    pub fn marking(mut self, chosen: Option<usize>) -> Self {
        if let Kind::Drawing(d) = &mut self.0.kind
            && let Some(c) = d.part.as_custom_mut::<crate::components::WindowChooser>()
        {
            c.marks = true;
            c.chosen = chosen;
        }
        self
    }
    /// It is a switcher's, now on window `chosen`: marked with the plate an icon chooser's
    /// choice has, since the choice moves with the keys and stays nowhere.
    pub fn pointing(self, chosen: usize) -> Self {
        let mut next = self.marking(Some(chosen));
        if let Kind::Drawing(d) = &mut next.0.kind
            && let Some(c) = d.part.as_custom_mut::<crate::components::WindowChooser>()
        {
            c.points = true;
        }
        next
    }
    /// How wide it asks to be with `windows` windows: for a popover's `widest`.
    pub fn width(tokens: &nk_view::Tokens, windows: usize) -> f64 {
        let t = tokens.chooser();
        windows.clamp(1, t.columns) as f64 * (t.picture.0 + 2. * t.padding)
    }
}
widget!(
    /// A row of large icons, one of them chosen (VIEW.md §31): a
    /// switcher between applications. Its app keeps the choice; activating icon `n` reports
    /// `action` with `Value::Index(n)`. More icons than fit across go on in further rows.
    IconChooser
);
impl IconChooser {
    /// `name` is what a reader calls the list; `chosen` the chosen icon's place.
    pub fn new(
        key: impl Into<Key>,
        name: impl Into<String>,
        action: impl Into<String>,
        icons: Vec<crate::components::IconEntry>,
        chosen: usize,
    ) -> Self {
        Self(Node::drawing(
            key,
            Part::custom(crate::components::IconChooser {
                name: name.into(),
                action: action.into(),
                icons,
                chosen,
            }),
        ))
    }
}
widget!(
    /// A row of virtual desktops, each its picture over its name, to go to one (VIEW.md §31).
    /// Its app keeps the one on show; activating desktop `n` reports `action` with
    /// `Value::Index(n)`.
    DesktopChooser
);
impl DesktopChooser {
    /// `name` is what a reader calls the list; `current` the place of the desktop on show;
    /// `picture` the size of each one's picture, a small screen.
    pub fn new(
        key: impl Into<Key>,
        name: impl Into<String>,
        action: impl Into<String>,
        desktops: Vec<crate::components::DesktopEntry>,
        current: usize,
        picture: (f64, f64),
    ) -> Self {
        Self(Node::drawing(
            key,
            Part::custom(crate::components::DesktopChooser {
                name: name.into(),
                action: action.into(),
                desktops,
                current,
                target: None,
                picture,
            }),
        ))
    }
    /// The desktop something carried over the row would be dropped on: ringed in the accent.
    pub fn target(mut self, target: Option<usize>) -> Self {
        if let Kind::Drawing(d) = &mut self.0.kind
            && let Some(c) = d.part.as_custom_mut::<crate::components::DesktopChooser>()
        {
            c.target = target;
        }
        self
    }
    /// The key of desktop `n`'s picture in the chooser keyed `key`: where a compositor that
    /// draws the pictures itself puts it (`ViewState::rect`).
    pub fn picture_key(key: &str, n: usize) -> Key {
        format!("{key}/desktop/{n}/art").into()
    }
    /// How large each picture is for `desktops` of them on an output of `output`, in `room`
    /// across: the tokens' height, or less where they would not fit.
    pub fn picture_size(
        tokens: &nk_view::Tokens,
        desktops: usize,
        output: (f64, f64),
        room: f64,
    ) -> (f64, f64) {
        let t = tokens.chooser();
        let shape = output.0.max(1.) / output.1.max(1.);
        let most = room / desktops.max(1) as f64 - 2. * t.padding;
        let width = (t.desktop_height * shape).min(most).max(1.).floor();
        (width, (width / shape).round().max(1.))
    }
}
widget!(
    /// A heading over a group of rows and an optional note under it, both aligned with the
    /// text of plain list rows (`Adw.PreferencesGroup`, SwiftUI's `Section`). Its parts sit
    /// close together; sections stand [`Section::SPACING`] apart in their stack, so each
    /// heading and note reads with its own group.
    Section
);
impl Section {
    /// The gap between sections in a stack: twice the gap inside one.
    pub const SPACING: Space = Space::S6;
    /// The gap between a section's heading, group and note.
    const INNER: Space = Space::S2;
    /// `title` over `group`, in the section's own type; its text is keyed `{key}/heading`.
    pub fn new(key: impl Into<Key>, title: impl Into<String>, group: Group) -> Self {
        let key = key.into();
        let title =
            Label::new(format!("{}/heading", key.0), title).style((Type::Body, Weight::Medium));
        Self(Node::column(key, vec![section_text(title), group.into()]).gap(Self::INNER))
    }
    /// A note under the group (a footer), small and dim, keyed `{key}/note`. It wraps to the
    /// section's width and lines up with the heading, so a long note never widens the section.
    pub fn footer(self, note: impl Into<String>) -> Self {
        self.footer_ink(note, Ink::Dim)
    }
    /// A note that says something is wrong, or may be (`Ink::Danger`, `Ink::Warning`).
    pub fn footer_ink(mut self, note: impl Into<String>, ink: Ink) -> Self {
        let key = format!("{}/note", self.0.key.0);
        if let Kind::Stack(stack) = &mut self.0.kind {
            let note = Label::new(key, note)
                .style(TypeStyle::SMALL)
                .ink(ink)
                .wrap();
            stack.children.push(section_text(note));
        }
        self
    }
}
/// A section's heading or note, inset to the rows' text.
fn section_text(label: Label) -> Node {
    let inset = Some(nk_view::ListRow::INSET);
    Node::from(label).margin(Padding {
        left: inset,
        right: inset,
        ..Padding::default()
    })
}
widget!(
    /// A fact about what it sits beside, in a pill: "Sandboxed", "Custom icon" (a status badge;
    /// GTK composes one from a label, AppKit from a text field). Never a control: no pointer,
    /// no Tab stop, no hover, and neutral, since the accent marks selection and never a status.
    /// Its text is read where it stands, or as part of the activatable row it lies in.
    Badge
);
impl Badge {
    pub fn new(key: impl Into<Key>, text: impl Into<String>) -> Self {
        Self(Node::drawing(
            key,
            Part::custom(crate::components::Badge {
                text: text.into(),
                style: (Type::Caption, Weight::Medium).into(),
                icon: None,
            }),
        ))
    }
    /// A glyph before its text, by its `nd-` name, when the fact has a symbol of its own.
    pub fn icon(mut self, name: impl Into<String>) -> Self {
        if let Kind::Drawing(d) = &mut self.0.kind
            && let Some(b) = d.part.as_custom_mut::<crate::components::Badge>()
        {
            b.icon = Some(name.into());
        }
        self
    }
}
widget!(
    /// A view with nothing to show yet (`Adw.StatusPage`, SwiftUI's `ContentUnavailableView`):
    /// a large glyph, a title, an optional description and an optional thing to do about it (a
    /// button), centred in what it is given and growing into it. The texts wrap, centred, at
    /// most the tokens' width. Instead of the glyph it can hold a spinner, for a view still
    /// loading (VIEW.md §22).
    EmptyState
);
impl EmptyState {
    /// `title` under the glyph named `icon` (an `nd-` interface name).
    pub fn new(key: impl Into<Key>, icon: impl Into<String>, title: impl Into<String>) -> Self {
        Self(
            Node::drawing(
                key,
                Part::custom(crate::components::EmptyState {
                    art: crate::components::EmptyArt::Icon(icon.into()),
                    title: title.into(),
                    description: None,
                    offer: None,
                    compact: false,
                }),
            )
            .grow(),
        )
    }
    fn edit(mut self, f: impl FnOnce(&mut crate::components::EmptyState)) -> Self {
        if let Kind::Drawing(d) = &mut self.0.kind
            && let Some(e) = d.part.as_custom_mut::<crate::components::EmptyState>()
        {
            f(e);
        }
        self
    }
    /// A line or two under the title, dimmer: what happened, or what to do.
    pub fn description(self, text: impl Into<String>) -> Self {
        let text = text.into();
        self.edit(|e| e.description = Some(text))
    }
    /// What it offers to do about it, under the texts: usually a button.
    pub fn child(self, node: impl Into<Node>) -> Self {
        let node = Box::new(node.into());
        self.edit(|e| e.offer = Some(node))
    }
    /// A spinner instead of the glyph: the view is still loading.
    pub fn loading(self) -> Self {
        self.edit(|e| e.art = crate::components::EmptyArt::Spinner)
    }
    /// No glyph: only the texts.
    pub fn no_icon(self) -> Self {
        self.edit(|e| e.art = crate::components::EmptyArt::None)
    }
    /// The smaller glyph, for a pane or a popup rather than a page.
    pub fn compact(self) -> Self {
        self.edit(|e| e.compact = true)
    }
}
/// A short message for `nk::ToastOverlay` (`Adw.Toast`): what happened, optionally a button
/// to act on it (Undo), and a close button. It goes by itself after the tokens' time, or
/// `timeout`, or never with `stays` (VIEW.md §23).
#[derive(Clone, Debug)]
#[must_use]
pub struct Toast(crate::components::ToastSpec);
impl Toast {
    /// `id` is the app's own name for it, carried as the value of `dismiss`, which is reported
    /// when its time is up or it is closed; `close` is what a reader calls the close button.
    pub fn new(
        id: impl Into<String>,
        title: impl Into<String>,
        dismiss: impl Into<String>,
        close: impl Into<String>,
    ) -> Self {
        Self(crate::components::ToastSpec {
            id: id.into(),
            title: title.into(),
            style: TypeStyle::BODY,
            button: None,
            close: close.into(),
            dismiss: dismiss.into(),
            timeout: crate::components::ToastTimeout::Default,
        })
    }
    /// A button that reports `action`: Undo, Open, Retry.
    pub fn button(mut self, label: impl Into<String>, action: impl Into<String>) -> Self {
        self.0.button = Some((label.into(), action.into()));
        self
    }
    /// Gone after `after` rather than the tokens' time.
    pub fn timeout(mut self, after: std::time::Duration) -> Self {
        self.0.timeout = crate::components::ToastTimeout::After(after);
        self
    }
    /// Stays until the app takes it away or it is closed.
    pub fn stays(mut self) -> Self {
        self.0.timeout = crate::components::ToastTimeout::Never;
        self
    }
}
widget!(
    /// A view with room for a toast at its bottom (`Adw.ToastOverlay`): `content` as it is,
    /// and over it the toast the app has on show, if any. The kit brings it in and out on
    /// glass, says it to a reader, and reports its dismiss action when its time is up or it is
    /// closed; the time waits while the pointer or the focus is on it. One at a time: an app
    /// with several queues them in its model and shows the next when one is dismissed
    /// (VIEW.md §23).
    ToastOverlay
);
impl ToastOverlay {
    pub fn new(key: impl Into<Key>, content: impl Into<Node>, toast: Option<Toast>) -> Self {
        Self(
            Node::drawing(
                key,
                Part::custom(crate::components::ToastOverlay {
                    toast: toast.map(|t| t.0),
                    content: Some(Box::new(content.into())),
                }),
            )
            .grow(),
        )
    }
    /// The messages of a whole window, for `WindowModel::foot`: at its foot whatever the page
    /// holds, while the page scrolls under them.
    pub fn foot(key: impl Into<Key>, toast: Option<Toast>) -> Self {
        Self(Node::drawing(
            key,
            Part::custom(crate::components::ToastOverlay {
                toast: toast.map(|t| t.0),
                content: None,
            }),
        ))
    }
}
widget!(
    /// A person (`Adw.Avatar`), `size` across: their picture cut to a circle, or, without one,
    /// the initials of their name on a disc whose colour is the name's own and the same
    /// everywhere. With no name yet, the default avatar glyph. Decoration to a reader: the name
    /// next to it, or the button it is in, says who.
    Avatar
);
impl Avatar {
    pub fn new(key: impl Into<Key>, name: impl Into<String>, size: f64) -> Self {
        Self(
            Node::drawing(
                key,
                Part::custom(crate::components::Avatar {
                    name: name.into(),
                    size,
                    picture: None,
                    mark: false,
                }),
            )
            .presentational(),
        )
    }
    fn edit(mut self, f: impl FnOnce(&mut crate::components::Avatar)) -> Self {
        if let Kind::Drawing(d) = &mut self.0.kind
            && let Some(a) = d.part.as_custom_mut::<crate::components::Avatar>()
        {
            f(a);
        }
        self
    }
    /// Their picture, by the identifier the surface was supplied it under
    /// (`Window::set_pictures`, `Glyphs::set_pictures`); none when they have none.
    pub fn picture(self, id: Option<impl Into<String>>) -> Self {
        self.edit(|a| a.picture = id.map(Into::into))
    }
    /// A dot on its lower right: something about the person shown on their picture (on the
    /// login screen, that their session is open). Say it to readers too.
    pub fn mark(self, on: bool) -> Self {
        self.edit(|a| a.mark = on)
    }
}
/// A picture framed for an avatar (GNOME Settings' crop area; AppKit's `IKPictureTaker`):
/// the picture in a square, veiled outside the circle the avatar shows, moved by dragging it
/// or with the arrows; under it the zoom slider, between the zoom glyphs. The app owns the
/// square: each change is reported on `action` as it happens, and `ImageCropper::apply` says
/// what it moves the square to. Its side is the kit's (`cropper.size`).
#[derive(Clone, Debug)]
#[must_use]
pub struct ImageCropper(crate::components::Cropper);
impl ImageCropper {
    /// `picture` is the raster's identifier (`Window::set_pictures`), `size` the picture's
    /// own pixels (the raster may be a smaller preview), `crop` the square shown. `name` is
    /// what a reader calls the picture, `zoom` what it calls the slider.
    pub fn new(
        key: impl Into<Key>,
        name: impl Into<String>,
        zoom: impl Into<String>,
        action: impl Into<String>,
        picture: impl Into<String>,
        size: (u32, u32),
        crop: Crop,
    ) -> Self {
        Self(crate::components::Cropper {
            owner: key.into(),
            name: name.into(),
            zoom: zoom.into(),
            description: String::new(),
            action: action.into(),
            disabled: false,
            area: crate::components::CropArea {
                picture: picture.into(),
                size,
                crop: crop.kept(size),
            },
        })
    }
    /// What a reader is told after its name: how the picture is moved.
    pub fn description(mut self, text: impl Into<String>) -> Self {
        self.0.description = text.into();
        self
    }
    pub fn enabled(mut self, on: bool) -> Self {
        self.0.disabled = !on;
        self
    }
    /// The square an activation of a cropper leaves `crop` at: the picture reports its
    /// square, the slider its zoom. `None` for any other value.
    pub fn apply(crop: Crop, size: (u32, u32), value: Option<&Value>) -> Option<Crop> {
        let value = value?;
        if let Some(moved) = value.as_custom::<Crop>() {
            return Some(moved.kept(size));
        }
        match value {
            Value::Number(zoom) => Some(crop.zoomed(size, *zoom)),
            _ => None,
        }
    }
}
impl From<ImageCropper> for Node {
    fn from(c: ImageCropper) -> Node {
        Node::drawing(format!("{}/cropper", c.0.owner.0), Part::custom(c.0))
    }
}
widget!(
    /// Areas drawn from their outlines (SwiftUI's `Map`; VIEW.md §43): dragged and
    /// zoomed in place, one area chosen with a click. The map keeps where it looks; the app
    /// says what is selected, what is marked and where to look first. Choosing reports
    /// `Value::Place` on `action`: the area, and the point in it. Give it its size with
    /// `.grow()`, `.width()` or `.height()`.
    Map
);
impl Map {
    /// `name` is what a reader calls it; `shapes` are the outlines it draws (`nk_world` has
    /// the countries of the world).
    pub fn new(
        key: impl Into<Key>,
        name: impl Into<String>,
        action: impl Into<String>,
        shapes: MapShapes,
        labels: MapLabels,
    ) -> Self {
        let owner = key.into();
        Self(Node::drawing(
            format!("{}/frame", owner.0),
            Part::custom(crate::components::MapFrame {
                owner,
                name: name.into(),
                description: String::new(),
                action: action.into(),
                disabled: false,
                labels,
                area: crate::components::MapArea {
                    shapes,
                    names: Default::default(),
                    selected: None,
                    markers: vec![],
                    look: MapView::WORLD,
                    request: 0,
                    back: None,
                },
            }),
        ))
    }
    fn edit(self, f: impl FnOnce(&mut crate::components::MapFrame)) -> Self {
        self.map(|mut n| {
            if let Kind::Drawing(d) = &mut n.kind
                && let Some(m) = d.part.as_custom_mut::<crate::components::MapFrame>()
            {
                f(m);
            }
            n
        })
    }
    /// The areas' names as the person reads them, by identifier: written on the map where
    /// they fit, and said of the area pointed at. An area without one can still be chosen.
    pub fn names<I: Into<String>, N: Into<String>>(
        self,
        names: impl IntoIterator<Item = (I, N)>,
    ) -> Self {
        self.edit(|m| {
            m.area.names = names
                .into_iter()
                .map(|(id, name)| (id.into(), name.into()))
                .collect();
        })
    }
    /// The chosen area, in the accent.
    pub fn selected(self, area: Option<impl Into<String>>) -> Self {
        self.edit(|m| m.area.selected = area.map(Into::into))
    }
    pub fn markers(self, markers: Vec<MapMarker>) -> Self {
        self.edit(|m| m.area.markers = markers)
    }
    /// Where it looks first, and where it glides when this changes. The person moves it from
    /// there; a new `request` brings it back though the place is the same.
    pub fn look_at(self, view: MapView, request: u64) -> Self {
        self.edit(|m| {
            m.area.look = view;
            m.area.request = request;
        })
    }
    /// A button in the lower corner that goes back to where [Map::look_at] looks: `text` is
    /// what it says (the chosen place), `name` what it does.
    pub fn back(self, text: impl Into<String>, name: impl Into<String>) -> Self {
        self.edit(|m| {
            m.area.back = Some(crate::components::MapBack {
                text: text.into(),
                name: name.into(),
            })
        })
    }
    /// What a reader is told after its name: what is chosen, how it is moved.
    pub fn description(self, text: impl Into<String>) -> Self {
        self.edit(|m| m.description = text.into())
    }
    pub fn enabled(self, on: bool) -> Self {
        self.edit(|m| m.disabled = !on)
    }
}
widget!(
    /// A pill displaying the current family and size in its own font.
    FontButton
);
impl FontButton {
    pub fn new(key: impl Into<Key>, font: &FontChoice, action: impl Into<String>) -> Self {
        Self(
            Node::button(
                key,
                font.caption(),
                action,
                font.text_style(nk_text::TextStyle::default()),
            )
            .corner(Corner::Pill),
        )
    }
    control_setters!();
}
widget!(
    /// Colour samples, one radio group; choice `n` reports `"{action}:{n}"`.
    ColorSwatches
);
impl ColorSwatches {
    pub fn new(
        key: impl Into<Key>,
        name: impl Into<String>,
        action: impl Into<String>,
        colors: Vec<(String, nk_render::Color)>,
        chosen: usize,
    ) -> Self {
        Self(Node::drawing(
            key,
            Part::custom(crate::components::SwatchRow {
                name: name.into(),
                colors: colors
                    .into_iter()
                    .map(|(name, color)| (name, color.components))
                    .collect(),
                chosen,
                action: action.into(),
                disabled: false,
                shown: Vec::new(),
            }),
        ))
    }
    pub fn enabled(mut self, on: bool) -> Self {
        if let Kind::Drawing(d) = &mut self.0.kind
            && let Some(s) = d.part.as_custom_mut::<crate::components::SwatchRow>()
        {
            s.disabled = !on;
        }
        self
    }
    /// Gallery fixture: sample `index` shown in `shown` for good.
    #[doc(hidden)]
    pub fn sample_state(self, index: usize, shown: FixedState) -> Self {
        Self(self.0.sample_state(index, shown))
    }
}
widget!(
    /// A short message next to what it is about (VIEW.md §36): a field's error, a warning,
    /// a note, its glyph and words in the kind's colour (`Gtk.Label` with `.error`, AppKit's
    /// inline validation text). `.for_field(key)` ties it to its field: a reader hears the
    /// field described by it, and invalid while it is an error. An error is read out as soon
    /// as it appears; the app shows it only while it holds.
    InlineFeedback
);
impl InlineFeedback {
    fn of(
        kind: crate::components::FeedbackKind,
        key: impl Into<Key>,
        text: impl Into<String>,
    ) -> Self {
        Self(
            crate::components::InlineFeedback {
                kind,
                text: text.into(),
                style: TypeStyle::SMALL,
                field: None,
            }
            .node(key),
        )
    }
    /// Something to know: dim, with the information glyph.
    pub fn info(key: impl Into<Key>, text: impl Into<String>) -> Self {
        Self::of(crate::components::FeedbackKind::Info, key, text)
    }
    /// Something to watch, in the warning colour.
    pub fn warning(key: impl Into<Key>, text: impl Into<String>) -> Self {
        Self::of(crate::components::FeedbackKind::Warning, key, text)
    }
    /// What is wrong, in the danger colour.
    pub fn error(key: impl Into<Key>, text: impl Into<String>) -> Self {
        Self::of(crate::components::FeedbackKind::Error, key, text)
    }
    /// In another step than the kit's Small, where it stands as a page's own message.
    pub fn style(mut self, style: impl Into<TypeStyle>) -> Self {
        if let Kind::Drawing(d) = &mut self.0.kind
            && let Some(f) = d.part.as_custom_mut::<crate::components::InlineFeedback>()
        {
            f.style = style.into();
        }
        self
    }
    /// The field it is about: the key of its control (a number field's is `"{key}/input"`).
    pub fn for_field(mut self, field: impl Into<Key>) -> Self {
        if let Kind::Drawing(d) = &mut self.0.kind
            && let Some(f) = d.part.as_custom_mut::<crate::components::InlineFeedback>()
        {
            f.field = Some(field.into());
        }
        self
    }
}
/// The glyph of every sidebar entry: the header's buttons' (`header.icon`).
const SIDEBAR_GLYPH: f64 = 16.;
/// What a sidebar's entry says and reports.
#[derive(Clone, Debug)]
struct Entry {
    title: String,
    /// Its glyph's `nd-` name.
    glyph: String,
    /// Reported when it is chosen.
    action: String,
    /// It is the page shown.
    selected: bool,
}
/// Its glyph and its title, in the kit's padding (VIEW.md §13.8). The selected one is filled with
/// the accent and drawn in the accent's foreground; a reader hears a toggle, checked when it is
/// the page shown.
fn sidebar_entry(key: Key, entry: Entry) -> Node {
    let k = |part: &str| format!("{}/{part}", key.0);
    let line = Node::row(
        k("row"),
        vec![
            Node::icon(k("icon"), entry.glyph, SIDEBAR_GLYPH),
            Node::text(k("text"), entry.title.clone(), TypeStyle::BODY).lines(1),
        ],
    )
    .gap(Space::S2)
    .align(Align::Center)
    .padding(Padding::symmetric(Space::S2, Space::S3));
    let mut n = Node::control(key, entry.title, entry.action, line)
        .role(Role::Toggle)
        .marked(entry.selected)
        .corner(Corner::Token(Radius::Sm));
    if let Kind::Control(c) = &mut n.kind {
        c.configure(nk_view::components::Configure::Accent(true));
    }
    n
}
/// An entry of a window's sidebar: a page the app can show (`Gtk.StackSidebar`'s row). The
/// selected one is filled with the accent.
#[must_use]
pub struct SidebarEntry {
    key: Key,
    entry: Entry,
    width: Option<f64>,
    shown: Option<FixedState>,
    enabled: bool,
    value: Option<Value>,
    button: Option<Button>,
}
impl SidebarEntry {
    /// Its glyph by `nd-` name, `action` is reported when it is chosen.
    pub fn new(
        key: impl Into<Key>,
        title: impl Into<String>,
        glyph: impl Into<String>,
        action: impl Into<String>,
    ) -> Self {
        Self {
            key: key.into(),
            entry: Entry {
                title: title.into(),
                glyph: glyph.into(),
                action: action.into(),
                selected: false,
            },
            width: None,
            shown: None,
            enabled: true,
            value: None,
            button: None,
        }
    }
    /// A button at its end, for what is done to it and not in it (a disk's eject): `name` is
    /// what a reader calls it. It reports `action` with the entry's value.
    pub fn button(
        mut self,
        name: impl Into<String>,
        glyph: impl Into<String>,
        action: impl Into<String>,
    ) -> Self {
        let (name, key) = (name.into(), format!("{}/button", self.key.0));
        self.button = Some(Button::icon(key, &name, glyph, action).tooltip(name));
        self
    }
    /// It is the page shown.
    pub fn selected(mut self, on: bool) -> Self {
        self.entry.selected = on;
        self
    }
    pub fn width(mut self, px: f64) -> Self {
        self.width = Some(px);
        self
    }
    pub fn enabled(mut self, on: bool) -> Self {
        self.enabled = on;
        self
    }
    pub fn value(mut self, value: Value) -> Self {
        self.value = Some(value);
        self
    }
    /// Gallery fixture: shown in `state` for good.
    pub fn shown(mut self, state: FixedState) -> Self {
        self.shown = Some(state);
        self
    }
}
impl From<SidebarEntry> for Node {
    fn from(s: SidebarEntry) -> Node {
        let row = format!("{}/with-button", s.key.0);
        let mut n = sidebar_entry(s.key, s.entry).enabled(s.enabled);
        let button = s.button.map(|b| match &s.value {
            Some(value) => Node::from(b).value(value.clone()),
            None => b.into(),
        });
        if let Some(value) = s.value {
            n = n.value(value);
        }
        if let Some(w) = s.width {
            n = n.width(w);
        }
        if let Some(state) = s.shown {
            n = n.shown(state);
        }
        match button {
            Some(button) => Node::row(row, vec![n.grow(), button]).align(Align::Center),
            None => n,
        }
    }
}
/// A window's sidebar (`Gtk.StackSidebar`, Finder's and Settings' source list): its entries,
/// in sections under an optional heading, scrolled on their own. The ONE sidebar of the kit
/// (#1148): its padding, the space between entries and between sections, the headings' type
/// and the scrolling are the kit's, never an app's, so the gallery, Settings, the file chooser
/// and every later app show the same sidebar. The wheel over it scrolls it, not the page.
#[must_use]
pub struct SidebarList {
    key: Key,
    sections: Vec<SidebarSection>,
    /// The field, its height, and the room it takes over the list with its margins.
    search: Option<(Node, f64, f64)>,
}
/// A section of a sidebar: its heading, if any, and its entries.
type SidebarSection = (Option<String>, Vec<Node>);
impl SidebarList {
    pub fn new(key: impl Into<Key>) -> Self {
        Self {
            key: key.into(),
            sections: Vec::new(),
            search: None,
        }
    }
    /// A search field over the entries (Settings' search), in line with them, that stays in
    /// place on glass of its own while they scroll under it. What it finds is the app's to
    /// show.
    pub fn search(mut self, field: SearchEntry, look: &nk_view::WindowStyle) -> Self {
        let height = look.frame.nav_height;
        let room = height + 2. * look.tokens.spacing.of(Some(Space::S2));
        self.search = Some((field.into(), height, room));
        self
    }
    /// A section without a heading: an app's pages.
    pub fn entries(mut self, entries: impl IntoIterator<Item = SidebarEntry>) -> Self {
        self.sections
            .push((None, entries.into_iter().map(Node::from).collect()));
        self
    }
    /// A section under `heading` (Places, Bookmarks). An empty section is left out, its heading too.
    pub fn section(
        mut self,
        heading: impl Into<String>,
        entries: impl IntoIterator<Item = SidebarEntry>,
    ) -> Self {
        self.sections.push((
            Some(heading.into()),
            entries.into_iter().map(Node::from).collect(),
        ));
        self
    }
}
impl From<SidebarList> for Node {
    fn from(list: SidebarList) -> Node {
        let key = list.key.0;
        let list_search = list.search;
        let sections = list
            .sections
            .into_iter()
            .enumerate()
            .filter(|(_, (_, entries))| !entries.is_empty())
            .map(|(i, (heading, mut entries))| {
                let section = format!("{key}/section/{i}");
                if let Some(text) = heading {
                    // In line with the entries' glyphs (their padding), dimmer than they are.
                    let label = Node::text(
                        format!("{section}/heading"),
                        text,
                        (Type::Caption, Weight::Medium),
                    )
                    .ink(Ink::Secondary);
                    entries.insert(
                        0,
                        Node::row(format!("{section}/heading-row"), vec![label]).padding(Padding {
                            top: None,
                            right: Some(Space::S3),
                            bottom: None,
                            left: Some(Space::S3),
                        }),
                    );
                }
                Node::column(section, entries).gap(Space::S1)
            })
            .collect();
        let sections = Node::column(key.clone(), sections).gap(Space::S4);
        let region = |content: Vec<Node>| {
            let content = Node::column(format!("{key}/content"), content)
                .gap(Space::S2)
                .padding(Padding::all(Space::S2));
            Node::scroll(format!("{key}/scroll"), content)
                .follows_choice()
                .soft_top()
        };
        let Some((field, height, room)) = list_search else {
            return region(vec![sections]);
        };
        let slot = Node::column(format!("{key}/search-room"), vec![]).height(height);
        let list = region(vec![slot, sections]).floating_top(room);
        Node::overlay(format!("{key}/searched"), list.grow()).layer(
            Align::Stretch,
            Align::Start,
            Padding::all(Space::S2),
            field.glass().height(height).over_content(),
        )
    }
}
widget!(
    /// What something finite is divided into, in order (a disk's partitions, what fills a
    /// phone): each part as long as its share, free room hatched. Read only. A reader hears an
    /// image with every part in words (VIEW.md §44).
    CapacityBar
);
impl CapacityBar {
    pub fn new(key: impl Into<Key>, name: impl Into<String>, parts: Vec<CapacityPart>) -> Self {
        Self(Node::drawing(
            key,
            Part::custom(crate::components::CapacityBar {
                name: name.into(),
                parts,
                thickness: None,
                legend: false,
            }),
        ))
    }
    fn edit(mut self, f: impl FnOnce(&mut crate::components::CapacityBar)) -> Self {
        if let Kind::Drawing(d) = &mut self.0.kind
            && let Some(b) = d.part.as_custom_mut::<crate::components::CapacityBar>()
        {
            f(b);
        }
        self
    }
    /// Each part named under the bar beside its colour, on as many lines as it takes.
    pub fn legend(self) -> Self {
        self.edit(|b| b.legend = true)
    }
    /// How tall the bar is, when not the tokens' own: thin in a row, thick as a page's subject.
    pub fn thickness(self, px: f64) -> Self {
        self.edit(|b| b.thickness = Some(px))
    }
    /// A part's colour as a dot: for an app that lists the parts in a table of its own.
    pub fn dot(key: impl Into<Key>, ink: CapacityInk) -> Node {
        crate::components::CapacityDot(ink).node(key)
    }
}
