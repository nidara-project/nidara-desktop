use nk::{
    Activated, ActivationRequest, Node, Padding, Space, WindowModel, WindowOptions, WindowStyle,
};

nk::strings!("en", "es");

nk::actions! {
    enum Do {
        Name = "name",
        Greet = "greet",
    }
}

/// What the app knows. The page is described from it.
#[derive(Default)]
struct App {
    name: String,
    greeted: Option<String>,
}

impl App {
    fn can_greet(&self) -> bool {
        !self.name.trim().is_empty()
    }
}

impl WindowModel for App {
    fn content(&self, _: &WindowStyle) -> Node {
        nk::column![
            nk::text(t("intro")).wrap(),
            nk::Entry::new("name", t("name"), Do::Name, &self.name)
                .placeholder(t("name"))
                .submit(Do::Greet),
            nk::Button::new("greet", t("greet"), Do::Greet).enabled(self.can_greet()),
            self.greeted
                .as_ref()
                .map(|name| nk::text(tf("greeting", &[("name", name)])).wrap()),
        ]
        .gap(Space::S3)
        .padding(Padding::all(Space::S4))
        .into()
    }

    fn activate(&mut self, action: Activated, _: &mut ActivationRequest<'_>) -> bool {
        match action.of() {
            Some(Do::Name) => self.name = action.text().unwrap_or_default().to_owned(),
            Some(Do::Greet) if self.can_greet() => self.greeted = Some(self.name.trim().to_owned()),
            _ => return false,
        }
        true
    }
}

fn window() -> WindowOptions<'static> {
    WindowOptions::new("@ID@", t("app"), (440, 320))
}

fn main() {
    if let Err(e) = nk::run_window(window(), |_| Ok(App::default())) {
        eprintln!("@ID@: {e}");
        std::process::exit(1);
    }
}

// `cargo test` reads this code and uses the window, once as each of these.
nk::check_app!(window(), {
    "empty" => App::default(),
    "greeted" => App {
        name: "Ana".into(),
        greeted: Some("Ana".into()),
    },
});

// What a person does, from start to end, one test each. `story.read()` says the window in words.
#[cfg(test)]
mod stories {
    use super::*;
    use nk::check::Story;

    #[test]
    fn greeting() {
        Story::new("greeting", window(), App::default())
            .write("name", "Ana")
            .click("greet")
            .sees("Hello, Ana.")
            .picture("greeted")
            .write("name", "Luis")
            .key("Return")
            .sees("Hello, Luis.");
    }
}
