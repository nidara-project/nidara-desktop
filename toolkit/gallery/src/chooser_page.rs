// SPDX-License-Identifier: LGPL-3.0-or-later
//! The window chooser's page (#1186): a text editor's windows, each its picture over its
//! title, as the dock shows them in a popover pointing at the app. Three have their picture;
//! two are still waiting for theirs and show the app's icon. A second chooser has neither
//! pictures nor an icon; a third marks its choice before a button takes it, as the share
//! dialog does (#1194). Fictional windows.
use nk::{Ink, Node, Space, Type, TypeScale, Value, Weight};

/// The editor's windows: their titles, and the tint of their picture when they have one.
const WINDOWS: [(&str, Option<[u8; 3]>); 5] = [
    ("notes.md", Some([70, 120, 200])),
    ("budget.csv", Some([60, 150, 110])),
    ("letter.txt", Some([180, 110, 70])),
    ("draft.md", None),
    ("todo.txt", None),
];
/// Applications to switch between, and their icons' tint.
const ICONS: [(&str, [u8; 3]); 5] = [
    ("Files", [70, 120, 200]),
    ("Terminal", [70, 74, 84]),
    ("Music", [200, 80, 120]),
    ("Calendar", [60, 150, 110]),
    ("An application with a long name", [180, 110, 70]),
];
fn icon_id(n: usize) -> String {
    format!("gallery-app-{n}")
}
/// A picture's size, as a window's capture is.
const PICTURE: (u32, u32) = (320, 200);
pub const ICON_ID: &str = "gallery-editor-icon";

fn picture_id(n: usize) -> String {
    format!("gallery-window-{n}")
}

/// The windows' pictures and the editor's icon, by their identifiers: a title bar and lines
/// of text on a page, each window in its own tint.
pub fn pictures() -> Vec<(String, std::sync::Arc<nk_render::Raster>)> {
    let raster = |w: u32, h: u32, at: &dyn Fn(u32, u32) -> [u8; 4]| {
        let mut px = Vec::with_capacity((w * h * 4) as usize);
        for y in 0..h {
            for x in 0..w {
                px.extend_from_slice(&at(x, y));
            }
        }
        std::sync::Arc::new(nk_render::Raster::from_rgba(w as u16, h as u16, px).unwrap())
    };
    let mut all = vec![];
    for (n, (_, tint)) in WINDOWS.iter().enumerate() {
        let Some([r, g, b]) = *tint else { continue };
        let (w, h) = PICTURE;
        all.push((
            picture_id(n),
            raster(w, h, &|x, y| {
                if y < 24 {
                    return [r, g, b, 255];
                }
                // Lines of text, shorter on every third line, on a light page.
                let line = (y - 24) / 14;
                let ink = (y - 24) % 14 < 6 && x > 16 && x < w - 16 - (line % 3) * 60 && y < h - 16;
                if ink {
                    [90, 90, 100, 255]
                } else {
                    [236, 236, 240, 255]
                }
            }),
        ));
    }
    // The applications' icons: a rounded square in each one's tint.
    let side = 96;
    for (n, (_, [r, g, b])) in ICONS.iter().enumerate() {
        let corner = |v: u32| (28. - f64::from(v.min(side - 1 - v))).max(0.);
        all.push((
            icon_id(n),
            raster(side, side, &|x, y| {
                if corner(x).hypot(corner(y)) > 28. {
                    [0, 0, 0, 0]
                } else {
                    [*r, *g, *b, 255]
                }
            }),
        ));
    }
    // The editor's icon: a rounded page with a fold, on transparency.
    all.push((
        ICON_ID.to_owned(),
        raster(side, side, &|x, y| {
            let (fx, fy) = (f64::from(x), f64::from(y));
            let inside = fx > 16. && fx < 80. && fy > 8. && fy < 88.;
            let fold = fx > 60. && fy < 28. && (fx - 60.) > fy - 8.;
            if !inside || fold {
                [0, 0, 0, 0]
            } else if fy > 30. && (fy as u32 - 30) % 12 < 4 && fx > 26. && fx < 70. {
                [70, 120, 200, 255]
            } else {
                [245, 245, 250, 255]
            }
        }),
    ));
    all
}

/// The app's side: the window last chosen, the one marked and the one shared in the
/// chooser that marks, the icon chosen and the desktop on show.
#[derive(Default)]
pub struct Chooser {
    chosen: Option<usize>,
    marked: Option<usize>,
    shared: Option<usize>,
    /// The icon chosen.
    icon: usize,
    /// The desktop on show.
    desktop: usize,
}
impl Chooser {
    /// What an action of the page does; false when it is not the page's.
    pub fn act(&mut self, action: &str, value: Option<Value>) -> bool {
        match (action, value) {
            ("chooser-window", Some(Value::Index(n))) => {
                self.chosen = Some(n);
                true
            }
            ("chooser-icon", Some(Value::Index(n))) => {
                self.icon = n;
                true
            }
            ("chooser-desktop", Some(Value::Index(n))) => {
                self.desktop = n;
                true
            }
            ("chooser-mark", Some(Value::Index(n))) => {
                self.marked = Some(n);
                true
            }
            ("chooser-share", _) => {
                self.shared = self.marked;
                true
            }
            ("chooser-window" | "chooser-bare" | "chooser-marks" | "chooser-mark", _) => true,
            _ => false,
        }
    }
}

pub fn page(m: &Chooser, t: &TypeScale) -> Vec<Node> {
    let note = |key: &str, text: &str| -> Node {
        nk::Label::new(key, text).ink(Ink::Secondary).wrap().into()
    };
    let windows = WINDOWS
        .iter()
        .enumerate()
        .map(|(n, (title, tint))| nk::shell::WindowEntry::new(*title, tint.map(|_| picture_id(n))))
        .collect();
    let chosen = m.chosen.map_or("No window chosen yet".to_owned(), |n| {
        format!("Chose {}", WINDOWS[n].0)
    });
    vec![
        crate::pages::section(
            "chooser-editor",
            "An app's windows",
            t,
            nk::Column::new(
                "chooser/col",
                vec![
                    nk::Group::new(
                        "chooser/group",
                        nk::shell::WindowChooser::new(
                            "chooser/editor",
                            "Text Editor",
                            "chooser-window",
                            windows,
                            Some(ICON_ID.to_owned()),
                        )
                        .columns(3),
                    )
                    .into(),
                    nk::Label::new("chooser/chosen", chosen).into(),
                    note(
                        "chooser/note",
                        "Each window is its picture over its title. The dock shows this in a \
                         popover pointing at an app with two or more windows; a click, Enter \
                         or a reader chooses one, and the arrows walk the rows. A window whose \
                         picture has not come yet shows the app's icon. The tile under the \
                         pointer or the focus stands on a neutral plate.",
                    ),
                ],
            )
            .gap(Space::S3)
            .into(),
        ),
        crate::pages::section(
            "chooser-marking",
            "Marked, then taken",
            t,
            nk::Column::new(
                "chooser/marking-col",
                vec![
                    nk::Group::new(
                        "chooser/marking-group",
                        nk::shell::WindowChooser::new(
                            "chooser/marking",
                            "Windows",
                            "chooser-mark",
                            WINDOWS
                                .iter()
                                .take(3)
                                .enumerate()
                                .map(|(n, (title, _))| {
                                    nk::shell::WindowEntry::new(*title, Some(picture_id(n)))
                                })
                                .collect(),
                            None,
                        )
                        .marking(m.marked),
                    )
                    .into(),
                    nk::Row::new(
                        "chooser/marking-row",
                        vec![
                            nk::Button::new("chooser/share", "Share", "chooser-share")
                                .appearance(nk::ButtonAppearance::Default)
                                .enabled(m.marked.is_some())
                                .into(),
                            nk::Label::new(
                                "chooser/shared",
                                m.shared.map_or("Nothing shared yet".to_owned(), |n| {
                                    format!("Shared {}", WINDOWS[n].0)
                                }),
                            )
                            .into(),
                        ],
                    )
                    .gap(Space::S3)
                    .into(),
                    note(
                        "chooser/marking-note",
                        "A chooser that marks its choice before it is taken, as the share \
                         dialog's: a click, Enter or a reader marks a window, filled in the \
                         accent, and the dialog's own button takes it. The tile under the \
                         pointer is ringed and the focus outlined, so only the mark is filled. \
                         A reader hears a list box of options, the marked one selected.",
                    ),
                ],
            )
            .gap(Space::S3)
            .into(),
        ),
        crate::pages::section(
            "chooser-icons",
            "Icons, one of them chosen",
            t,
            nk::Column::new(
                "chooser/icons-col",
                vec![
                    nk::Group::new(
                        "chooser/icons-group",
                        nk::shell::IconChooser::new(
                            "chooser/icons",
                            "Applications",
                            "chooser-icon",
                            ICONS
                                .iter()
                                .enumerate()
                                .map(|(n, (name, _))| nk::shell::IconEntry::new(*name, icon_id(n)))
                                .collect(),
                            m.icon,
                        ),
                    )
                    .into(),
                    note(
                        "chooser/icons-note",
                        "A switcher between applications: a row of large icons, the chosen one \
                         on a neutral plate. Its app keeps the choice.",
                    ),
                ],
            )
            .gap(Space::S3)
            .into(),
        ),
        crate::pages::section(
            "chooser-desktops",
            "Desktops, one of them on show",
            t,
            nk::Column::new(
                "chooser/desktops-col",
                vec![
                    nk::Group::new(
                        "chooser/desktops-group",
                        nk::shell::DesktopChooser::new(
                            "chooser/desktops",
                            "Desktops",
                            "chooser-desktop",
                            (0..4)
                                .map(|n| {
                                    let (glyph, mode) = match n % 2 {
                                        0 => ("nd-window-floating", "Floating"),
                                        _ => ("nd-window-tiling", "Tiling"),
                                    };
                                    let name = format!("Desktop {}", n + 1);
                                    nk::shell::DesktopEntry::new(name).icon(glyph, mode)
                                })
                                .collect(),
                            m.desktop,
                            (128., 80.),
                        )
                        .target(Some((m.desktop + 2) % 4)),
                    )
                    .into(),
                    note(
                        "chooser/desktops-note",
                        "The strip of the desktops' overview. The one on show stands on the \
                         neutral plate; the ring is where a window carried over the row would \
                         be dropped. The compositor draws each desktop in its box, which is \
                         empty here.",
                    ),
                ],
            )
            .gap(Space::S3)
            .into(),
        ),
        crate::pages::section(
            "chooser-bare",
            "No pictures, no icon",
            t,
            nk::Group::new(
                "chooser/bare-group",
                nk::shell::WindowChooser::new(
                    "chooser/bare",
                    "Terminal",
                    "chooser-bare",
                    vec![
                        nk::shell::WindowEntry::new("~/projects", None),
                        nk::shell::WindowEntry::new("", None),
                    ],
                    None,
                ),
            )
            .into(),
        ),
    ]
}

/// Shapes, a progress bar and a count placed over a picture: the drawing page's.
pub fn marks_section(t: &TypeScale) -> Node {
    let note = |key: &str, text: &str| -> Node {
        nk::Label::new(key, text).ink(Ink::Secondary).wrap().into()
    };
    crate::pages::section(
        "chooser-marks",
        "Shapes, progress and counts over a picture",
        t,
        nk::Column::new(
            "chooser/marks-col",
            vec![
                nk::Group::new("chooser/marks-group", marks(t)).into(),
                note(
                    "chooser/marks-note",
                    "Pieces placed over a picture the app draws, as the dock does on its \
                     icons: a dot under it and a ring around it (nk::Shape), a progress bar \
                     along its foot (nk::ProgressBar::over_picture) and a count in its corner \
                     (nk::shell::CountBadge). Each is placed exactly where the app puts it, off \
                     the pixel grid if it must glide. nk::Shape::Line, a one-pixel line, is \
                     not shown: it is placed in pixels of the app's own surface. Each icon \
                     is an nk::ControlArea a reader hears by its name and state; it paints \
                     nothing, and the ring shows its focus.",
                ),
            ],
        )
        .gap(Space::S3)
        .into(),
    )
}

/// Two of the editor's icons as the dock draws them, with every mark: the first focused, at
/// work and with a count; the second running.
fn marks(t: &TypeScale) -> Node {
    use nk::ControlArea;
    use nk::shell::CountBadge;
    let white = |a: u8| [255, 255, 255, a];
    let icon = |key: &str| nk::Image::new(format!("chooser/marks/{key}"), ICON_ID, 64.).picture();
    let mut figure = t.style(Type::Caption, Weight::Medium);
    figure.size = 14.;
    nk::Overlay::new(
        "chooser/marks",
        nk::Picture::new(
            "chooser/marks/behind",
            crate::pages::PHOTO_ID,
            "A landscape",
            (240., 100.),
        ),
    )
    .layer_in(
        [17., 7., 70., 70.],
        nk::Shape::Ring {
            radius: 17.08,
            width: 2.,
            ink: white(255),
        }
        .node("chooser/marks/focus"),
    )
    .layer_in([20., 10., 64., 64.], icon("one"))
    .layer_in(
        [27.68, 60.6, 48.64, 5.76],
        nk::ProgressBar::new("chooser/marks/progress", 0.6).over_picture(white(255)),
    )
    .layer_in(
        [49.5, 80., 5., 5.],
        nk::Shape::Fill {
            radius: 2.5,
            ink: white(230),
        }
        .node("chooser/marks/dot-one"),
    )
    .layer_in(
        [61., 10., 23., 23.],
        CountBadge {
            text: "3".into(),
            style: figure.into(),
            figure: [7.5, 2., 23., 19.],
        }
        .node("chooser/marks/count"),
    )
    .layer_in(
        [20., 10., 64., 64.],
        ControlArea {
            name: "Text Editor".into(),
            description: "running, 3 waiting, 60%".into(),
            enabled: true,
            range: None,
        }
        .node("chooser/marks/item-one", "chooser-marks"),
    )
    .layer_in([136., 10., 64., 64.], icon("two"))
    .layer_in(
        [165.5, 80., 5., 5.],
        nk::Shape::Fill {
            radius: 2.5,
            ink: white(230),
        }
        .node("chooser/marks/dot-two"),
    )
    .layer_in(
        [136., 10., 64., 64.],
        ControlArea {
            name: "Text Editor".into(),
            description: "running".into(),
            enabled: true,
            range: None,
        }
        .node("chooser/marks/item-two", "chooser-marks"),
    )
    .into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_window_chosen_is_remembered_and_every_tinted_window_has_a_picture() {
        let mut m = Chooser::default();
        assert!(m.act("chooser-window", Some(Value::Index(2))));
        assert_eq!(m.chosen, Some(2));
        assert!(!m.act("other", None));
        let ids: Vec<String> = pictures()
            .into_iter()
            .map(|(id, _)| id)
            .filter(|id| !id.starts_with("gallery-app-"))
            .collect();
        assert_eq!(
            ids,
            [
                "gallery-window-0",
                "gallery-window-1",
                "gallery-window-2",
                ICON_ID
            ]
        );
    }
}
