// SPDX-License-Identifier: GPL-3.0-or-later
//! Profile preview. Only fixed examples can be revealed, never user credentials.
use nk::{Ink, Node, Padding, Space, Type, Value, Weight, WindowStyle, prelude::*};
use unicode_segmentation::UnicodeSegmentation;

const RESERVED: &[&str] = &[
    "root",
    "daemon",
    "bin",
    "sys",
    "sync",
    "games",
    "man",
    "lp",
    "mail",
    "news",
    "uucp",
    "proxy",
    "www-data",
    "backup",
    "list",
    "irc",
    "gnats",
    "nobody",
    "systemd-network",
    "systemd-resolve",
    "messagebus",
    "systemd-timesync",
    "avahi",
    "polkitd",
    "rtkit",
    "live",
];
const COLORS: [[u8; 3]; 6] = [
    [54, 90, 175],
    [122, 68, 177],
    [166, 55, 107],
    [173, 79, 38],
    [23, 115, 91],
    [39, 105, 143],
];
const EXAMPLES: [&str; 4] = ["Coinciden", "Vacías", "Corta", "Distintas"];
#[derive(Default)]
pub struct Profile {
    pub name: String,
    pub username: String,
    pub hostname: String,
    manual_user: bool,
    manual_host: bool,
    color: usize,
    pub expanded: bool,
    pub visible: [bool; 2],
    example: usize,
}
impl Profile {
    pub fn sample() -> Self {
        let mut p = Self::default();
        p.rename("Laura García".into());
        p
    }
    pub fn summary(&self) -> String {
        let login = format!("{}@{}", self.username, self.hostname);
        match self.name.trim() {
            "" => login,
            name => format!("{name} · {login}"),
        }
    }
    fn initials(&self) -> String {
        let mut words = self.name.split_whitespace();
        let first = words
            .next()
            .or_else(|| self.username.split_whitespace().next());
        first
            .into_iter()
            .chain(words.next_back())
            .filter_map(|s| s.graphemes(true).next())
            .map(str::to_uppercase)
            .collect()
    }
    fn rename(&mut self, name: String) {
        self.name = name;
        if !self.manual_user {
            self.username = self
                .name
                .split_whitespace()
                .next()
                .unwrap_or_default()
                .to_lowercase()
                .chars()
                .filter_map(|c| {
                    Some(match c {
                        'á' | 'à' | 'ä' | 'â' | 'ã' | 'å' => 'a',
                        'é' | 'è' | 'ë' | 'ê' => 'e',
                        'í' | 'ì' | 'ï' | 'î' => 'i',
                        'ó' | 'ò' | 'ö' | 'ô' | 'õ' => 'o',
                        'ú' | 'ù' | 'ü' | 'û' => 'u',
                        'ñ' => 'n',
                        'ç' => 'c',
                        'a'..='z' | '0'..='9' | '_' | '-' => c,
                        _ => return None,
                    })
                })
                .skip_while(|c| c.is_ascii_digit() || *c == '-')
                .take(32)
                .collect();
            self.suggest_host();
        }
    }
    fn suggest_host(&mut self) {
        if !self.manual_host {
            let stem = self
                .username
                .split(|c: char| !c.is_ascii_alphanumeric())
                .filter(|s| !s.is_empty())
                .collect::<Vec<_>>()
                .join("-");
            self.hostname = if stem.is_empty() {
                String::new()
            } else {
                format!("{stem}-nidara")
            };
        }
    }
    pub fn problem(&self) -> Option<&'static str> {
        let u = &self.username;
        let h = &self.hostname;
        if u.is_empty() {
            Some("Escribe un nombre de usuario")
        } else if RESERVED.contains(&u.as_str()) {
            Some("Este usuario está reservado. Elige otro.")
        } else if u.len() > 32
            || u.starts_with(|c: char| c == '-' || c.is_ascii_digit())
            || !u
                .bytes()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, b'_' | b'-'))
        {
            Some(
                "Usuario de hasta 32 caracteres. Empieza con minúscula o guion bajo y usa minúsculas, números o guiones.",
            )
        } else if h.is_empty()
            || h.len() > 63
            || h.starts_with('-')
            || h.ends_with('-')
            || !h.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-')
        {
            Some(
                "Revisa el nombre del equipo en Opciones adicionales. Usa letras sin acentos, números y guiones interiores.",
            )
        } else {
            match self.example {
                1 => Some("Faltan las contraseñas de ejemplo"),
                3 => Some("Las contraseñas no coinciden"),
                _ => None,
            }
        }
    }
    pub fn act(&mut self, key: &str, v: Option<Value>) -> bool {
        match (key, v) {
            ("name", Some(Value::Text(s))) => self.rename(s),
            ("username", Some(Value::Text(s))) => {
                self.manual_user = !s.is_empty();
                self.username = s;
                self.suggest_host();
            }
            ("hostname", Some(Value::Text(s))) => {
                self.manual_host = !s.is_empty();
                self.hostname = s;
            }
            ("avatar", _) => self.color = (self.color + 1) % COLORS.len(),
            ("options", _) => self.expanded = !self.expanded,
            ("example", Some(Value::Index(n))) if n < EXAMPLES.len() => {
                self.example = n;
                self.visible = [false; 2];
            }
            ("reveal" | "repeat", _) if self.example != 1 => {
                let i = usize::from(key == "repeat");
                self.visible[i] = !self.visible[i];
            }
            _ => return false,
        }
        true
    }
}

fn avatar(look: &WindowStyle, p: &Profile, d: f64) -> Node {
    let dark = look.dark;
    let base = COLORS[p.color];
    let face = nk::DrawingArea::painted("portrait", "", (d, d), move |canvas, f| {
        let (x, y) = f.origin;
        canvas.clip_rounded_rect(
            nk_text::Rect {
                x: x as _,
                y: y as _,
                width: d as _,
                height: d as _,
            },
            d / 2.,
        );
        for i in 0..d as i32 {
            let t = i as f64 / d;
            let [r, g, b] = base
                .map(|v| {
                    let v = v as f64;
                    if dark {
                        v * (1. - 0.2 * t) + 32. * (1. - t)
                    } else {
                        255. - (255. - v) * (0.22 + 0.22 * t)
                    }
                })
                .map(|v| v as u8);
            canvas.rect(
                nk_text::Rect {
                    x: x as _,
                    y: (y + i as f64) as _,
                    width: d as _,
                    height: 1.,
                },
                nk_render::rgba(r, g, b, 255),
            );
        }
        canvas.pop_clip();
        let center = (x + d * 0.88, y + d * 0.88);
        canvas.dot(
            center,
            24.,
            if dark {
                nk_render::rgba(23, 23, 23, 255)
            } else {
                nk_render::Color::WHITE
            },
        );
        for (i, [r, g, b]) in COLORS.iter().copied().enumerate() {
            let angle = i as f64 * std::f64::consts::TAU / 6.;
            canvas.dot(
                (center.0 + 4. * angle.cos(), center.1 + 4. * angle.sin()),
                7.,
                nk_render::rgba(
                    r.saturating_add(65),
                    g.saturating_add(65),
                    b.saturating_add(65),
                    255,
                ),
            );
        }
    });
    let initials = p.initials();
    let mut style = look.types.style(Type::Title1, Weight::Bold);
    style.size = d as f32 * 0.35;
    style.line_height = style.size * 1.2;
    let mark: Node = if initials.is_empty() {
        nk::Image::new("person", "nd-avatar-default", d * 0.45).into()
    } else {
        nk::Label::new("initials", initials, style).into()
    };
    let portrait = nk::Overlay::new("face", face).layer(
        nk::Align::Center,
        nk::Align::Center,
        Padding::default(),
        mark,
    );
    nk::Button::with_child("avatar", "Cambiar color del avatar", "avatar", portrait)
        .wash(nk::Wash::None)
        .width(d)
        .height(d)
        .corner(nk::Corner::Pill)
        .tooltip("Cambiar color del avatar")
        .into()
}
fn password(look: &WindowStyle, p: &Profile, i: usize) -> Node {
    let key = ["reveal", "repeat"][i];
    let label = ["Contraseña", "Repite la contraseña"][i];
    let visible = p.visible[i];
    let example = match (p.example, i) {
        (1, _) => "",
        (2, _) => "sol",
        (3, 1) => "Nube-de-abril-24",
        _ => "Nube-de-abril-42",
    };
    let text = if example.is_empty() {
        label.into()
    } else if visible {
        example.into()
    } else {
        "•".repeat(example.len())
    };
    let hint = format!(
        "{} {} de ejemplo",
        if visible { "Ocultar" } else { "Mostrar" },
        if i == 0 {
            "contraseña"
        } else {
            "confirmación"
        }
    );
    let eye = nk::Button::with_child(
        key,
        &hint,
        key,
        nk::Row::new(
            format!("{key}/box"),
            vec![
                nk::Image::new(
                    format!("{key}/icon"),
                    if visible {
                        "nd-view-conceal"
                    } else {
                        "nd-view-reveal"
                    },
                    16.,
                )
                .into(),
            ],
        )
        .align(nk::Align::Center)
        .justify(nk::Justify::Center),
    )
    .width(34.)
    .height(34.)
    .enabled(!example.is_empty())
    .tooltip(hint);
    nk::Group::new(
        format!("{key}/group"),
        nk::Row::new(
            format!("{key}/line"),
            vec![
                nk::Column::new(format!("{key}/space"), vec![])
                    .width(34.)
                    .into(),
                nk::Row::new(
                    format!("{key}/center"),
                    vec![
                        nk::Label::new(
                            format!("{key}/text"),
                            text,
                            look.types.style(Type::Body, Weight::Regular),
                        )
                        .ink(if example.is_empty() {
                            Ink::Dim
                        } else {
                            Ink::Primary
                        })
                        .into(),
                    ],
                )
                .justify(nk::Justify::Center)
                .grow()
                .into(),
                eye.into(),
            ],
        )
        .align(nk::Align::Center)
        .padding(Padding::symmetric(Space::S1, Space::S1)),
    )
    .width(370.)
    .into()
}
pub fn view(look: &WindowStyle, p: &Profile, compact: bool, encrypted: bool) -> Vec<Node> {
    let body = look.types.style(Type::Body, Weight::Regular);
    let mut title = look.types.style(Type::Title1, Weight::Semibold);
    title.size = if compact { 23. } else { 26. };
    title.line_height = title.size * 1.2;
    let mut nodes = vec![
        nk::Label::new(
            "heading",
            "Crea tu cuenta",
            look.types.style(Type::Title3, Weight::Semibold),
        )
        .into(),
        avatar(look, p, if compact { 92. } else { 112. }),
        nk::Entry::new("name", "Nombre completo", "name", &p.name)
            .placeholder("Nombre completo")
            .bare()
            .centered(title)
            .width(370.)
            .height(40.)
            .into(),
        nk::Entry::new("username", "Nombre de usuario", "username", &p.username)
            .placeholder("Nombre de usuario")
            .bare()
            .centered(body.clone())
            .width(370.)
            .into(),
        password(look, p, 0),
        password(look, p, 1),
    ];
    let problem = p.problem();
    let short = p.example == 2;
    let hint = problem.unwrap_or(if short {
        "Contraseña corta · Coinciden"
    } else {
        "Contraseña fuerte · Coinciden"
    });
    let ink = if problem.is_some() {
        Ink::Danger
    } else if short {
        Ink::Warning
    } else {
        Ink::Success
    };
    let small = look.types.style(Type::Small, Weight::Regular);
    let mut feedback = vec![];
    if problem.is_none() {
        for i in 0..4 {
            feedback.push(
                nk::Label::new(format!("strength/{i}"), "━", small.clone())
                    .ink(if short && i > 0 { Ink::Dim } else { ink })
                    .into(),
            );
        }
    }
    feedback.push(
        nk::Label::new("feedback", hint, small.clone())
            .ink(if problem.is_some() {
                ink
            } else {
                Ink::Secondary
            })
            .wrap()
            .into(),
    );
    nodes.push(
        nk::Row::new("strength", feedback)
            .gap(Space::S1)
            .align(nk::Align::Center)
            .into(),
    );
    if encrypted {
        nodes.push(
            nk::Label::new(
                "encryption-note",
                "La contraseña de la cuenta y la clave de cifrado del disco son independientes.",
                small,
            )
            .ink(Ink::Secondary)
            .wrap()
            .into(),
        );
    }
    nodes.push(
        nk::Button::with_child(
            "options",
            "Opciones adicionales",
            "options",
            nk::Row::new(
                "disclosure",
                vec![
                    nk::Image::new(
                        "arrow",
                        if p.expanded {
                            "nd-pan-down"
                        } else {
                            "nd-pan-end"
                        },
                        14.,
                    )
                    .into(),
                    nk::Label::new("more", "Opciones adicionales", body.clone())
                        .ink(Ink::Secondary)
                        .into(),
                ],
            )
            .gap(Space::S1)
            .align(nk::Align::Center),
        )
        .height(34.)
        .into(),
    );
    if p.expanded {
        nodes.push(
            nk::ListRow::new("host-row", "Nombre del equipo", body.clone())
                .trailing(
                    nk::Entry::new("hostname", "Nombre del equipo", "hostname", &p.hostname)
                        .width(174.),
                )
                .into(),
        );
        nodes.push(
            nk::ListRow::new("examples", "Contraseñas de ejemplo", body)
                .trailing(
                    nk::DropDown::new(
                        "example",
                        "Contraseñas de ejemplo",
                        "example",
                        EXAMPLES.iter().map(|s| s.to_string()).collect(),
                        p.example,
                    )
                    .width(130.),
                )
                .into(),
        );
    }
    nodes
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn profile_tracks_edits_until_overridden() {
        let mut p = Profile::sample();
        assert_eq!(p.initials(), "LG");
        p.rename("  Ángela de León ".into());
        assert_eq!(p.initials(), "ÁL");
        assert_eq!(p.hostname, "angela-nidara");
        p.act("username", Some(Value::Text("_ana_s".into())));
        assert_eq!(p.hostname, "ana-s-nidara");
        p.act("hostname", Some(Value::Text("casa".into())));
        p.rename("A\u{301}ngel".into());
        assert_eq!(p.initials(), "A\u{301}");
        assert_eq!(p.username, "_ana_s");
        assert_eq!(p.hostname, "casa");
        for key in ["hostname", "username"] {
            p.act(key, Some(Value::Text(String::new())));
        }
        p.rename("María".into());
        assert_eq!(p.hostname, "maria-nidara");
        p.rename(String::new());
        assert_eq!(p.initials(), "");
        p.act("username", Some(Value::Text("ana".into())));
        assert_eq!(p.summary(), "ana@ana-nidara");
        for _ in COLORS {
            p.act("avatar", None);
        }
        assert_eq!(p.color, 0);
    }
    #[test]
    fn invalid_logins_and_hosts_are_blocked() {
        let mut p = Profile::sample();
        for u in [
            "",
            "root",
            "live",
            "9x",
            "-x",
            "X",
            "ñ",
            "ana rosa",
            &"a".repeat(33),
        ] {
            p.act("username", Some(Value::Text(u.into())));
            assert!(p.problem().is_some(), "{u}");
        }
        p.act("username", Some(Value::Text("ana".into())));
        for h in ["", "-x", "x-", "x_x", "é", &"a".repeat(64)] {
            p.act("hostname", Some(Value::Text(h.into())));
            assert!(p.problem().is_some(), "{h}");
        }
    }
}
