// SPDX-License-Identifier: LGPL-3.0-or-later
//! Source-port pilot for Plain's note-list selection. See ../PLAIN-NOTES.md.
use nk::{
    Activated, ActivationRequest, Key, Node, Padding, SimpleWindowModel, SimpleWindowOptions,
    Space, Type, TypeScale, Value, Weight, WindowLook,
};

struct Note {
    id: &'static str,
    title: &'static str,
    body: &'static str,
}

// The fixtures are in most-recent-first order, as in Plain's filteredNotes.
const NOTES: &[Note] = &[
    Note {
        id: "paseo",
        title: "Paseo",
        body: "Recorrer el camino junto al río.",
    },
    Note {
        id: "ideas",
        title: "Ideas",
        body: "Bocetos para el plan de pruebas.",
    },
    Note {
        id: "tareas",
        title: "Tareas",
        body: "Revisar el plan de la semana.",
    },
];

const FILTER: &str = "notes/filter";
const CHOOSE: &str = "notes/choose";

#[derive(Default)]
struct Notes {
    query: String,
    selected_id: Option<Key>,
}

impl Notes {
    fn visible(&self) -> impl Iterator<Item = &'static Note> {
        let query = self.query.trim().to_lowercase();
        NOTES.iter().filter(move |note| {
            query.is_empty()
                || note.title.to_lowercase().contains(&query)
                || note.body.to_lowercase().contains(&query)
        })
    }

    fn set_query(&mut self, query: String) -> bool {
        if query == self.query {
            return false;
        }
        self.query = query;
        true
    }

    fn choose(&mut self, id: String) -> bool {
        if self.selected_id.as_ref().is_some_and(|key| key.0 == id)
            || !self.visible().any(|note| note.id == id)
        {
            return false;
        }
        self.selected_id = Some(id.into());
        true
    }

    fn active(&self) -> Option<&'static Note> {
        let selected = self.selected_id.as_ref()?;
        NOTES.iter().find(|note| note.id == selected.0)
    }
}

impl SimpleWindowModel for Notes {
    fn content(&self, look: &WindowLook) -> Node {
        let body = look.types.style(Type::Body, Weight::Regular);
        let search = nk::SearchEntry::new(
            "notes/search",
            "Buscar notas",
            FILTER,
            &self.query,
            "Borrar búsqueda",
        )
        .placeholder("Buscar notas");
        let visible: Vec<_> = self.visible().collect();
        let results = if visible.is_empty() {
            nk::Label::new("notes/empty", "Sin resultados", body.clone()).into()
        } else {
            nk::Group::new(
                "notes/results",
                nk::ListBox::with_keys(
                    "notes/rows",
                    "Notas",
                    CHOOSE,
                    visible
                        .iter()
                        .map(|note| {
                            (
                                note.id.into(),
                                nk::ListBoxOption::new(note.title).subtitle(note.body),
                            )
                        })
                        .collect(),
                    body.clone(),
                    self.selected_id.as_ref(),
                )
                .subtitle_style(look.types.style(Type::Small, Weight::Regular)),
            )
            .into()
        };
        let mut children = vec![search.into(), results];
        if let Some(active) = self.active() {
            children.push(
                nk::Label::new(
                    "notes/active",
                    format!("Nota activa · {}", active.title),
                    body,
                )
                .wrap()
                .into(),
            );
        }
        nk::Column::new("notes", children)
            .gap(Space::S3)
            .padding(Padding::all(Space::S4))
            .into()
    }

    fn activate(&mut self, action: Activated, _: &mut ActivationRequest<'_>) -> bool {
        match (action.action.as_str(), action.value) {
            (FILTER, Some(Value::Text(query))) => self.set_query(query),
            (CHOOSE, Some(Value::Text(id))) => self.choose(id),
            _ => false,
        }
    }
}

pub(super) fn run() -> Result<(), String> {
    nk::run_simple_window(
        SimpleWindowOptions::new("nidara-kit-gallery", "Plain notes list", (500, 420)),
        |_| Ok(Notes::default()),
    )
}

pub(super) fn gallery(types: &TypeScale) -> Vec<Node> {
    let body = types.style(Type::Body, Weight::Regular);
    let subtitle = types.style(Type::Small, Weight::Regular);
    let entries = [
        (
            "By key",
            "nk::ListBox::with_keys marks and reports the note ID. The app keeps that ID even while the note is filtered out.",
        ),
        (
            "Direct",
            "nk::SearchEntry retains keyboard focus as the results rebuild. The app supplies the query and filters the notes.",
        ),
        (
            "Not verified",
            "The SwiftUI reference was read from source. The original was not run.",
        ),
    ];
    let mut children = vec![
        nk::Button::new(
            "plain-notes/open",
            "Open notes list",
            "plain-notes-open",
            body.clone(),
        )
        .into(),
    ];
    children.extend(entries.into_iter().map(|(title, details)| {
        nk::ListRow::new(format!("plain-notes/{title}"), title, body.clone())
            .subtitle(details, subtitle.clone())
            .into()
    }));
    children
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn selection_is_a_note_id_across_filter_projections() {
        let mut notes = Notes::default();
        assert!(notes.choose("ideas".into()));
        assert_eq!(notes.selected_id, Some("ideas".into()));

        assert!(notes.set_query(" PLAN ".into()));
        let visible: Vec<_> = notes.visible().map(|note| note.id).collect();
        assert_eq!(visible, ["ideas", "tareas"]);
        assert_eq!(notes.active().map(|note| note.id), Some("ideas"));
        assert!(!notes.choose("paseo".into()), "Paseo is no longer visible");
        assert_eq!(notes.selected_id, Some("ideas".into()));

        assert!(notes.set_query("río".into()));
        assert!(notes.visible().all(|note| note.id != "ideas"));
        assert_eq!(notes.active().map(|note| note.id), Some("ideas"));
        assert!(notes.set_query(String::new()));
        assert_eq!(notes.visible().nth(1).map(|note| note.id), Some("ideas"));
        assert_eq!(notes.selected_id, Some("ideas".into()));
    }
}
