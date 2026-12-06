// SPDX-License-Identifier: LGPL-3.0-or-later
//! Source-port pilot for Hipstapaper's bookmark table. See ../HIPSTAPAPER.md.
use nk::prelude::*;
use nk::{
    Activated, ActivationRequest, Align, Ink, Key, ListSource, Node, Padding, RowInfo,
    SimpleWindowModel, SimpleWindowOptions, Space, Type, TypeScale, Value, Weight, WindowLook,
};

pub(crate) struct Bookmark {
    pub(crate) id: &'static str,
    pub(crate) title: &'static str,
    pub(crate) url: &'static str,
    pub(crate) created: &'static str,
}

/// Also the table page's bookmarks (`table_page.rs`).
pub(crate) const BOOKMARKS: &[Bookmark] = &[
    Bookmark {
        id: "render-zones",
        title: "Zonas de render",
        url: "https://lecturas.example/render/zonas",
        created: "2026-12-05",
    },
    Bookmark {
        id: "hyalo-manual",
        title: "Manual de Hyalo",
        url: "https://lecturas.example/hyalo/manual",
        created: "2026-12-04",
    },
    Bookmark {
        id: "wayland-routes",
        title: "Rutas de Wayland",
        url: "https://lecturas.example/hyalo/wayland",
        created: "2026-12-03",
    },
];

const FILTER: &str = "bookmarks/filter";
const SORT: &str = "bookmarks/sort";
const CHOOSE: &str = "bookmarks/choose";

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum Order {
    #[default]
    Recent,
    Title,
}

#[derive(Default)]
struct Bookmarks {
    query: String,
    order: Order,
    active_id: Option<Key>,
}

impl Bookmarks {
    fn visible(&self) -> Vec<&'static Bookmark> {
        let query = self.query.trim().to_lowercase();
        let mut bookmarks: Vec<_> = BOOKMARKS
            .iter()
            .filter(|item| {
                query.is_empty()
                    || item.title.to_lowercase().contains(&query)
                    || item.url.to_lowercase().contains(&query)
            })
            .collect();
        match self.order {
            Order::Recent => bookmarks.sort_by_key(|item| std::cmp::Reverse(item.created)),
            Order::Title => bookmarks.sort_by_key(|item| item.title),
        }
        bookmarks
    }

    fn set_query(&mut self, query: String) -> bool {
        if query == self.query {
            return false;
        }
        self.query = query;
        true
    }

    fn sort(&mut self, order: Order) -> bool {
        if order == self.order {
            return false;
        }
        self.order = order;
        true
    }

    fn choose(&mut self, id: String) -> bool {
        if self.active_id.as_ref().is_some_and(|key| key.0 == id)
            || !self.visible().iter().any(|bookmark| bookmark.id == id)
        {
            return false;
        }
        self.active_id = Some(id.into());
        true
    }

    fn active(&self) -> Option<&'static Bookmark> {
        let active = self.active_id.as_ref()?;
        BOOKMARKS.iter().find(|item| item.id == active.0)
    }
}

struct Rows<'a> {
    items: &'a [&'static Bookmark],
    types: &'a TypeScale,
}

impl ListSource for Rows<'_> {
    fn item(&self, index: usize) -> RowInfo {
        let item = self.items[index];
        RowInfo {
            key: item.id.into(),
            name: format!("{} · {} · {}", item.title, item.url, item.created),
        }
    }

    fn build(&self, index: usize, key: &Key) -> Node {
        let item = self.items[index];
        cells(
            &key.0,
            [item.title, item.url, item.created],
            self.types,
            false,
        )
    }
}

fn cells(key: &str, labels: [&str; 3], types: &TypeScale, header: bool) -> Node {
    let (weight, ink) = if header {
        (Weight::Medium, Ink::Primary)
    } else {
        (Weight::Regular, Ink::Secondary)
    };
    let cell = |suffix: &str, text: &str| {
        nk::Label::new(
            format!("{key}/{suffix}"),
            text,
            types.style(Type::Body, weight),
        )
        .lines(1)
    };
    nk::Row::new(
        key,
        vec![
            cell("title", labels[0]).grow().into(),
            cell("url", labels[1]).width(256.).ink(ink).into(),
            cell("created", labels[2]).width(105.).ink(ink).into(),
        ],
    )
    .gap(Space::S3)
    .align(Align::Center)
    .into()
}

impl SimpleWindowModel for Bookmarks {
    fn content(&self, look: &WindowLook) -> Node {
        let types = &look.types;
        let body = types.style(Type::Body, Weight::Regular);
        let visible = self.visible();
        let search = nk::SearchEntry::new(
            "bookmarks/search",
            "Buscar marcadores",
            FILTER,
            &self.query,
            "Borrar búsqueda",
        )
        .placeholder("Buscar marcadores");
        let sort = nk::DropDown::new(
            "bookmarks/sort",
            "Orden de marcadores",
            SORT,
            vec!["Más recientes".into(), "Título A–Z".into()],
            usize::from(self.order == Order::Title),
        );
        let mut children = vec![search.into(), sort.into()];
        if visible.is_empty() {
            children.push(nk::Label::new("bookmarks/empty", "Sin resultados", body.clone()).into());
        } else {
            let count = visible.len();
            let row = look.tokens.row_height;
            let source = Rows {
                items: &visible,
                types,
            };
            children.push(
                nk::ListView::with_keys(
                    "bookmarks/rows",
                    "Marcadores",
                    CHOOSE,
                    &source,
                    visible.iter().map(|item| item.id.into()).collect(),
                    row,
                    self.active_id.as_ref(),
                )
                .header(cells(
                    "bookmarks/header",
                    ["Título", "URL", "Fecha"],
                    types,
                    true,
                ))
                .window(Some((0., row * count as f64)))
                .height(row * (count + 1) as f64)
                .into(),
            );
        }
        if let Some(item) = self.active() {
            children.push(
                nk::Label::new(
                    "bookmarks/active",
                    format!("Marcador activo · {}", item.title),
                    body,
                )
                .wrap()
                .into(),
            );
        }
        nk::Column::new("bookmarks", children)
            .gap(Space::S3)
            .padding(Padding::all(Space::S4))
            .into()
    }

    fn activate(&mut self, action: Activated, _: &mut ActivationRequest<'_>) -> bool {
        match (action.action.as_str(), action.value) {
            (FILTER, Some(Value::Text(query))) => self.set_query(query),
            (SORT, Some(Value::Index(0))) => self.sort(Order::Recent),
            (SORT, Some(Value::Index(1))) => self.sort(Order::Title),
            (CHOOSE, Some(Value::Text(id))) => self.choose(id),
            _ => false,
        }
    }
}

pub(super) fn run() -> Result<(), String> {
    nk::run_simple_window(
        SimpleWindowOptions::new("nidara-kit-gallery", "Hipstapaper bookmarks", (760, 420)),
        |_| Ok(Bookmarks::default()),
    )
}

pub(super) fn gallery(types: &TypeScale) -> Vec<Node> {
    let body = types.style(Type::Body, Weight::Regular);
    let subtitle = types.style(Type::Small, Weight::Regular);
    let entries = [
        (
            "Direct",
            "nk::SearchEntry keeps focus while the result rows change.",
        ),
        (
            "Adapted",
            "nk::ListView::with_keys marks and reports bookmark IDs. Rows use Kit labels for columns.",
        ),
        (
            "In the Kit",
            "nk::Table, on the Table and tree page: sortable headers and table semantics.",
        ),
        (
            "Not verified",
            "Selection and focus in the original macOS app were compared against source only.",
        ),
    ];
    let mut children = vec![
        nk::Button::new(
            "hipstapaper/open",
            "Open bookmarks",
            "hipstapaper-open",
            body.clone(),
        )
        .into(),
    ];
    children.extend(entries.into_iter().map(|(title, detail)| {
        nk::ListRow::new(format!("hipstapaper/{title}"), title, body.clone())
            .subtitle(detail, subtitle.clone())
            .into()
    }));
    children
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filter_and_sort_keep_the_bookmark_id_and_remap_its_row() {
        let mut model = Bookmarks::default();
        assert!(model.choose("hyalo-manual".into()));
        assert_eq!(model.active_id, Some("hyalo-manual".into()));

        assert!(model.set_query(" HYALO ".into()));
        let visible = model.visible();
        assert_eq!(
            visible.iter().map(|item| item.id).collect::<Vec<_>>(),
            ["hyalo-manual", "wayland-routes"]
        );
        assert!(!model.choose("render-zones".into()), "the row is hidden");
        assert_eq!(model.active().map(|item| item.id), Some("hyalo-manual"));

        assert!(model.set_query(String::new()));
        assert_eq!(model.visible()[1].id, "hyalo-manual");
        assert!(model.sort(Order::Title));
        assert_eq!(model.visible()[0].id, "hyalo-manual");
        assert_eq!(model.active_id, Some("hyalo-manual".into()));
    }
}
