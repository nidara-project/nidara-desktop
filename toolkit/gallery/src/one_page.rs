// SPDX-License-Identifier: LGPL-3.0-or-later
//! A window of one page (`nk::run_window`, VIEW.md §13.2), opened from the window's
//! page: no sidebar and no back and forward, the title alone in its band, as the display
//! selector is. On a thread and a connection of its own, as the system dialog samples are.
use crate::Gallery;
use nk::{
    Activated, ActivationRequest, Node, Padding, Space, Type, Weight, WindowModel, WindowOptions,
    WindowStyle,
};

const SIZES: [&str; 3] = ["Small", "Medium", "Large"];

struct OnePage {
    chosen: usize,
}

impl WindowModel for OnePage {
    fn content(&self, look: &WindowStyle) -> Node {
        let body = look.types.style(Type::Body, Weight::Regular);
        nk::Column::new(
            "one-page",
            vec![
                nk::Label::new(
                    "one-page/about",
                    "A window of one page: no sidebar, nowhere to go back to, so its band holds \
                     the title alone. Escape closes it.",
                    body.clone(),
                )
                .lines(3)
                .into(),
                nk::ListBox::new(
                    "one-page/size",
                    "Size",
                    "one-page-size",
                    SIZES.iter().map(|s| nk::ListBoxOption::new(*s)).collect(),
                    body,
                )
                .selected(Some(self.chosen))
                .into(),
            ],
        )
        .gap(Space::S3)
        .padding(Padding::all(Space::S3))
        .into()
    }

    fn activate(&mut self, action: Activated, _: &mut ActivationRequest<'_>) -> bool {
        if action.action == "one-page-size"
            && let Some(nk::Value::Index(index)) = action.value
            && index != self.chosen
        {
            self.chosen = index;
            return true;
        }
        false
    }
}

pub(super) fn run() -> Result<(), String> {
    nk::run_window(
        WindowOptions::new("nidara-kit-gallery", "One page", (440, 320)),
        |_| Ok(OnePage { chosen: 1 }),
    )
}

impl Gallery {
    /// Opens the sample, unless one is open already.
    pub(super) fn open_sample(&mut self, name: &str, run: fn() -> Result<(), String>) {
        if self.samples.get(name).is_some_and(|t| !t.is_finished()) {
            return;
        }
        self.samples.insert(
            name.into(),
            std::thread::spawn(move || {
                if let Err(e) = run() {
                    eprintln!("nk-gallery: sample: {e}");
                }
            }),
        );
    }
}
