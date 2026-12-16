// SPDX-License-Identifier: LGPL-3.0-or-later
//! A panel on a layer surface (`nk::run_shell_surface`, VIEW.md §2b), opened from the
//! window's page: a glass card at the top right, above the windows, as the shell's panels
//! are. Its model gives the tree and what a press means; the kit does the rest. On a thread
//! and a connection of its own, as the one-page window is.
use nk::{
    Activated, Node, Padding, ShellSurfaceModel, ShellSurfaceOptions, Space, Type, Weight,
    WindowStyle,
};
use nk_wayland::{Edges, KeyboardMode, ShellSurfaceLevel, ShellSurfacePlacement, ShellSurfaceSpec};

struct Panel {
    presses: u32,
    done: bool,
}

impl ShellSurfaceModel for Panel {
    fn content(&self, look: &WindowStyle) -> Node {
        let body = look.types.style(Type::Body, Weight::Regular);
        let said = match self.presses {
            0 => "Not pressed yet.".to_string(),
            1 => "Pressed once.".to_string(),
            n => format!("Pressed {n} times."),
        };
        // The surface's card of glass: the kit lays it across the surface and Hyalo
        // draws its glass from the shape it declares.
        nk::Frame::new(
            "layer-panel",
            nk::Corner::Token(nk::Radius::Lg),
            nk::Column::new(
                "layer-panel/body",
                vec![
                    nk::Label::new(
                        "layer-panel/about",
                        "A panel on a layer surface: its model gives the tree, the kit lays it \
                     out, routes the pointer and keys, and tells the reader.",
                        body.clone(),
                    )
                    .lines(3)
                    .into(),
                    nk::Label::new("layer-panel/count", said, body.clone()).into(),
                    nk::Row::new(
                        "layer-panel/buttons",
                        vec![
                            nk::Button::new(
                                "layer-panel/press",
                                "Press",
                                "layer-press",
                                body.clone(),
                            )
                            .into(),
                            nk::Button::new("layer-panel/close", "Close", "layer-close", body)
                                .into(),
                        ],
                    )
                    .gap(Space::S2)
                    .into(),
                ],
            )
            .gap(Space::S3)
            .padding(Padding::all(Space::S3)),
        )
        .glass()
        .into()
    }

    fn activate(&mut self, action: Activated) -> bool {
        match action.action.as_str() {
            "layer-press" => {
                self.presses += 1;
                true
            }
            "layer-close" => {
                self.done = true;
                false
            }
            _ => false,
        }
    }

    fn done(&self) -> bool {
        self.done
    }
}

pub(super) fn run() -> Result<(), String> {
    nk::run_shell_surface(
        ShellSurfaceOptions {
            title: "Layer panel",
            layer: ShellSurfaceSpec {
                namespace: "nidara-kit-gallery-panel",
                output: None,
                layer: ShellSurfaceLevel::Top,
                placement: ShellSurfacePlacement {
                    anchor: Edges::TOP | Edges::RIGHT,
                    size: (360, 200),
                    exclusive_zone: 0,
                    margin: [12, 12, 0, 0],
                    keyboard: KeyboardMode::OnDemand,
                },
            },
            dark: true,
            bus: None,
        },
        |_| {
            Ok(Panel {
                presses: 0,
                done: false,
            })
        },
    )
}
