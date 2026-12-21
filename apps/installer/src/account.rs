// SPDX-License-Identifier: GPL-3.0-or-later
//! Only the two live fields hold plaintext. On departure keep the verifier alone.
use super::credentials;
use super::room::Room;
use nidara_installer::{Credentials, InstallPlan, PlanError};
use nk::{Ink, Node, Padding, Secret, Space, Type, Value, Weight, WindowStyle, prelude::*};

use unicode_segmentation::UnicodeSegmentation;

const ENTER_PASSWORD: &str = "Escribe una contraseña";
const CONFIRM_PASSWORD: &str = "Repite la contraseña";
const COLORS: [[u8; 3]; 6] = [
    [54, 90, 175],
    [122, 68, 177],
    [166, 55, 107],
    [173, 79, 38],
    [23, 115, 91],
    [39, 105, 143],
];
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
    fields: [Secret; 2],
    hash: Option<Secret>,
    failed: bool,
    revision: u64,
    pub focus: Option<String>,
}
pub fn summary(name: &str, login: &str) -> String {
    match name.trim() {
        "" => login.to_owned(),
        name => format!("{name} · {login}"),
    }
}
impl Profile {
    #[cfg(test)]
    pub fn sample() -> Self {
        let mut p = Self::default();
        p.rename("Laura García".into());
        p.hash = credentials::hash(&Secret::from("ejemplo de prueba".to_owned()));
        p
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
        if let Some(reason) = nidara_installer::account_problem(&self.username, &self.hostname) {
            return Some(reason);
        }
        if self.hash.is_some() {
            return None;
        }
        let password = self.fields[0].as_str();
        if self.failed {
            Some("No se pudo preparar la contraseña. Vuelve a escribirla.")
        } else if password.is_empty() {
            Some(ENTER_PASSWORD)
        } else if password.len() > credentials::MAX_BYTES {
            Some("La contraseña supera el límite de 511 bytes.")
        } else if password.contains(['\0', '\n', '\r']) {
            Some("La contraseña contiene caracteres no admitidos.")
        } else if self.fields[1].as_str().is_empty() {
            Some(CONFIRM_PASSWORD)
        } else if self.fields[0] != self.fields[1] {
            Some("Las contraseñas no coinciden")
        } else {
            None
        }
    }

    fn clear_fields(&mut self) {
        self.fields = Default::default();
        self.visible = [false; 2];
        self.focus = None;
        self.failed = false;
        self.revision = self.revision.wrapping_add(1);
    }
    pub fn leave(&mut self, forward: bool) -> bool {
        let valid = self.problem().is_none();
        if forward && !valid {
            return false;
        }
        if self.hash.is_none() && valid {
            self.hash = credentials::hash(&self.fields[0]);
            if self.hash.is_none() && forward {
                self.failed = true;
                self.visible = [false; 2];
                return false;
            }
        }
        self.clear_fields();
        true
    }
    pub fn credentials<'a>(&'a self, plan: &'a InstallPlan) -> Result<Credentials<'a>, PlanError> {
        if self.username != plan.username {
            return Err(PlanError::InvalidAccount);
        }
        plan.credentials(
            self.hash
                .as_ref()
                .ok_or(PlanError::InvalidCredential)?
                .as_str(),
        )
    }
    fn field_key(&self, i: usize) -> String {
        format!("password/{}/{i}", self.revision)
    }
    pub fn act(&mut self, key: &str, v: Option<Value>) -> bool {
        let old_user = self.username.clone();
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
            ("change-password", _) if self.hash.is_some() => {
                self.hash = None;
                self.clear_fields();
            }
            ("password" | "password-confirm", Some(Value::Secret(secret)))
                if self.hash.is_none() =>
            {
                let i = usize::from(key == "password-confirm");
                self.failed = false;
                if secret.as_str().is_empty() {
                    self.visible[i] = false;
                }
                self.fields[i] = secret;
            }
            ("reveal" | "repeat", _) if self.hash.is_none() => {
                let i = usize::from(key == "repeat");
                if !self.fields[i].as_str().is_empty() {
                    self.visible[i] = !self.visible[i];
                    self.focus = Some(self.field_key(i));
                }
            }
            _ => return false,
        }
        if old_user != self.username && self.hash.is_some() {
            self.hash = None;
            self.clear_fields();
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
    let style = look.types.style(Type::Title1, Weight::Bold);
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
fn password(look: &WindowStyle, p: &Profile, i: usize, width: f64) -> Node {
    let key = ["reveal", "repeat"][i];
    let label = ["Contraseña", "Confirmación"][i];
    let action = ["password", "password-confirm"][i];
    let visible = p.visible[i];
    let hint = format!(
        "{} {}",
        if visible { "Ocultar" } else { "Mostrar" },
        label.to_lowercase()
    );
    let eye = nk::Button::with_child(
        key,
        &hint,
        key,
        nk::Image::new(
            format!("{key}/icon"),
            if visible {
                "nd-view-conceal"
            } else {
                "nd-view-reveal"
            },
            16.,
        ),
    )
    .width(34.)
    .height(34.)
    .enabled(!p.fields[i].as_str().is_empty())
    .tooltip(hint);
    let controls = nk::Row::new(
        format!("{key}/controls"),
        vec![
            nk::PasswordEntry::new(p.field_key(i), label, action)
                .revealed(visible)
                .width(width - 196.)
                .into(),
            eye.into(),
        ],
    )
    .align(nk::Align::Center)
    .gap(Space::S1);
    nk::ListRow::new(
        format!("{key}/row"),
        label,
        look.types.style(Type::Body, Weight::Regular),
    )
    .trailing(controls)
    .into()
}
pub fn view(
    look: &WindowStyle,
    p: &Profile,
    room: Room,
    compact: bool,
    encrypted: bool,
) -> Vec<Node> {
    let width = room.scale(370., 460.);
    let body = look.types.style(Type::Body, Weight::Regular);
    let title = look.types.style(
        if compact { Type::Title2 } else { Type::Title1 },
        Weight::Semibold,
    );
    let mut nodes = vec![
        nk::Label::new(
            "heading",
            "Crea tu cuenta",
            look.types.style(Type::Title3, Weight::Semibold),
        )
        .into(),
        avatar(look, p, if compact { 92. } else { room.scale(112., 144.) }),
        nk::Entry::new("name", "Nombre completo", "name", &p.name)
            .placeholder("Nombre completo")
            .bare()
            .centered(title)
            .width(width)
            .height(40.)
            .into(),
        nk::Entry::new("username", "Nombre de usuario", "username", &p.username)
            .placeholder("Nombre de usuario")
            .bare()
            .centered(body.clone())
            .width(width)
            .into(),
    ];
    let small = look.types.style(Type::Small, Weight::Regular);
    if p.hash.is_some() {
        nodes.push(
            nk::Group::new(
                "saved-password",
                nk::ListRow::new("saved", "Contraseña configurada", body.clone()).trailing(
                    nk::Button::new(
                        "change-password",
                        "Cambiar",
                        "change-password",
                        body.clone(),
                    ),
                ),
            )
            .width(width)
            .into(),
        );
    } else {
        nodes.push(
            nk::Group::new(
                "passwords",
                nk::Column::new(
                    "password-fields",
                    vec![password(look, p, 0, width), password(look, p, 1, width)],
                ),
            )
            .width(width)
            .into(),
        );
    }
    let untouched = p.name.is_empty()
        && p.username.is_empty()
        && !p.manual_user
        && p.fields[0].as_str().is_empty();
    let (hint, ink) = match p.problem() {
        _ if untouched => (
            "Elige un usuario y una contraseña para iniciar sesión.",
            Ink::Secondary,
        ),
        Some(msg @ (ENTER_PASSWORD | CONFIRM_PASSWORD)) => (msg, Ink::Secondary),
        Some(msg) => (msg, Ink::Danger),
        None if p.hash.is_some() => (
            "La contraseña se conserva al editar otros ajustes.",
            Ink::Secondary,
        ),
        None if p.fields[0].as_str().chars().count() < 8 => (
            "Coinciden · Se recomiendan al menos 8 caracteres.",
            Ink::Warning,
        ),
        None => ("Las contraseñas coinciden", Ink::Success),
    };
    nodes.push(
        nk::Label::new("feedback", hint, small.clone())
            .ink(ink)
            .wrap()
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
                        .width(width - 196.),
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
        assert_eq!(summary(&p.name, &p.username), "ana");
        for _ in COLORS {
            p.act("avatar", None);
        }
        assert_eq!(p.color, 0);
    }
    #[test]
    fn leaving_clears_the_two_secrets_and_rotates_the_widget_keys() {
        let mut p = Profile::default();
        p.rename("Ana".into());
        let key = p.field_key(0);
        assert!(!p.act("password", Some(Value::Text("ordinary".into()))));
        for action in ["password", "password-confirm"] {
            p.act(
                action,
                Some(Value::Secret("  válida ñ  ".to_owned().into())),
            );
        }
        p.act("reveal", None);
        assert!(p.visible[0]);
        assert!(p.leave(true));
        assert!(p.hash.is_some());
        assert!(p.fields.iter().all(|s| s.as_str().is_empty()));
        assert_ne!(p.field_key(0), key);
        assert!(!p.visible[0] && p.focus.is_none());
        p.act("change-password", None);
        assert!(p.hash.is_none() && !p.leave(true));
        p.act(
            "password",
            Some(Value::Secret("incompleta".to_owned().into())),
        );
        assert!(p.leave(false));
        assert!(p.fields.iter().all(|s| s.as_str().is_empty()));
        assert!(p.problem().is_some());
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
