use nk::assemblies::{About, SidebarLayout};
use nk::prelude::*;
use nk::{
    Activated, ActivationRequest, Node, Padding, Space, Value, Window, WindowDialog, WindowModel,
    WindowOptions, WindowStyle,
};

nk::strings!("en", "es");

nk::actions! {
    enum Do {
        Open = "open",
        Add = "add",
        Hints = "hints",
        About = "about",
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Page {
    Home,
    Options,
}

impl Page {
    const ALL: [Page; 2] = [Page::Home, Page::Options];

    fn id(self) -> &'static str {
        match self {
            Page::Home => "home",
            Page::Options => "options",
        }
    }
    fn title(self) -> &'static str {
        match self {
            Page::Home => t("home"),
            Page::Options => t("options"),
        }
    }
    fn icon(self) -> &'static str {
        match self {
            Page::Home => "nd-home",
            Page::Options => "nd-preferences-system",
        }
    }
}

/// What the app knows. The pages are described from it.
struct App {
    page: Page,
    count: u64,
    hints: bool,
    about: bool,
}

impl App {
    fn new() -> Self {
        Self {
            page: Page::Home,
            count: 0,
            hints: true,
            about: false,
        }
    }
    fn home(&self) -> Node {
        nk::column![
            self.hints.then(|| nk::text(t("intro")).wrap()),
            nk::text(tn("count", self.count)),
            nk::Button::new("add", t("add"), Do::Add),
        ]
        .gap(Space::S3)
        .into()
    }
    fn options(&self) -> Node {
        nk::column![
            nk::Group::new(
                "options",
                nk::ListRow::new("hints", t("hints")).trailing(nk::Switch::new(
                    "hints/switch",
                    t("hints"),
                    Do::Hints,
                    self.hints,
                )),
            ),
            nk::Button::new("about", t("about"), Do::About),
        ]
        .gap(Space::S3)
        .into()
    }
}

impl WindowModel for App {
    fn configure_window(&self, window: Window) -> Window {
        window.with_layout(
            SidebarLayout::new(nk::SidebarLabels::system())
                .page_width(400.)
                .without_history_buttons(),
        )
    }

    fn sidebar(&self, _: &WindowStyle) -> Option<Node> {
        let pages = Page::ALL.map(|page| {
            nk::SidebarEntry::new(page.id(), page.title(), page.icon(), Do::Open)
                .value(Value::Text(page.id().into()))
                .selected(page == self.page)
        });
        Some(nk::SidebarList::new("pages").entries(pages).into())
    }

    fn title(&self) -> Option<String> {
        Some(self.page.title().into())
    }

    fn content(&self, _: &WindowStyle) -> Node {
        nk::column![match self.page {
            Page::Home => self.home(),
            Page::Options => self.options(),
        }]
        .padding(Padding::all(Space::S4))
        .grow()
        .into()
    }

    fn activate(&mut self, action: Activated, _: &mut ActivationRequest<'_>) -> bool {
        match action.of() {
            Some(Do::Open) => {
                let page = Page::ALL
                    .into_iter()
                    .find(|p| Some(p.id()) == action.text());
                self.page = page.unwrap_or(self.page);
            }
            Some(Do::Add) => self.count += 1,
            Some(Do::Hints) => self.hints = !self.hints,
            Some(Do::About) => self.about = true,
            None => return false,
        }
        true
    }

    // What is open over the window, by the control that asked.
    fn dialog(&self) -> Option<WindowDialog<Self>> {
        let about = About::new(t("app"))
            .icon("@ID@")
            .version(env!("CARGO_PKG_VERSION"));
        self.about
            .then(|| about.over("about", |app: &mut App, _| app.about = false))
    }
}

fn window() -> WindowOptions<'static> {
    WindowOptions::new("@ID@", t("app"), (820, 560))
}

fn main() {
    if let Err(e) = nk::run_window(window(), |_| Ok(App::new())) {
        eprintln!("@ID@: {e}");
        std::process::exit(1);
    }
}

// `cargo test` reads this code and uses the window, once as each of these.
nk::check_app!(window(), {
    "home" => App::new(),
    "options" => App {
        page: Page::Options,
        ..App::new()
    },
});

// What a person does, from start to end, one test each. `story.read()` says the window in words.
#[cfg(test)]
mod stories {
    use super::*;
    use nk::check::Story;

    #[test]
    fn counting_and_hiding_the_hints() {
        let story = Story::new("counting", window(), App::new())
            .sees("This is your new app.")
            .click("add")
            .click("add")
            .click("options")
            .click("hints/switch")
            .picture("options")
            .click("home")
            .sees_no("This is your new app.");
        assert_eq!(story.model().count, 2);
    }
}
