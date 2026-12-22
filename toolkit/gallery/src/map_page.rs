// SPDX-License-Identifier: LGPL-3.0-or-later
//! The map page: the countries of the world (`nk-world`) on an `nk::Map`. A click chooses a
//! country, the buttons under it go to a city, and the marker lands where the click
//! was. A second one, small and switched off.
use nk::{
    Ink, MapLabels, MapMarker, MapPlace, MapView, Node, Space, Type, TypeScale, Value, Weight,
    Widget,
};

/// The places the buttons go to: a country, a city in it, and where that is.
const PLACES: [(&str, &str, f64, f64); 5] = [
    ("ES", "Madrid", -3.7, 40.4),
    ("AR", "Buenos Aires", -58.4, -34.6),
    ("JP", "Tokyo", 139.7, 35.7),
    ("KE", "Nairobi", 36.8, -1.3),
    ("NZ", "Christchurch", 172.5, -43.5),
];
/// Close enough to see a country among its neighbours.
const NEAR: f64 = 6.;

/// Names enough to read the map by; an app brings all of them, in the person's language.
const NAMES: &str = "AF Afghanistan,AO Angola,AR Argentina,AT Austria,AU Australia,BD Bangladesh,\
BE Belgium,BG Bulgaria,BO Bolivia,BR Brazil,BW Botswana,BY Belarus,CA Canada,CD Congo,CH Switzerland,\
CL Chile,CM Cameroon,CN China,CO Colombia,CU Cuba,CY Cyprus,CZ Czechia,DE Germany,DK Denmark,\
DZ Algeria,EC Ecuador,EE Estonia,EG Egypt,ES Spain,ET Ethiopia,FI Finland,FR France,GB United Kingdom,\
GL Greenland,GR Greece,HR Croatia,HU Hungary,ID Indonesia,IE Ireland,IN India,IQ Iraq,IR Iran,\
IS Iceland,IT Italy,JP Japan,KE Kenya,KR South Korea,KZ Kazakhstan,LT Lithuania,LV Latvia,LY Libya,\
MA Morocco,MG Madagascar,ML Mali,MM Myanmar,MN Mongolia,MR Mauritania,MT Malta,MX Mexico,MZ Mozambique,\
NA Namibia,NE Niger,NG Nigeria,NL Netherlands,NO Norway,NZ New Zealand,PE Peru,PG Papua New Guinea,\
PH Philippines,PK Pakistan,PL Poland,PT Portugal,PY Paraguay,RO Romania,RS Serbia,RU Russia,\
SA Saudi Arabia,SD Sudan,SE Sweden,SK Slovakia,SN Senegal,SO Somalia,SY Syria,TD Chad,TH Thailand,\
TN Tunisia,TR Türkiye,TZ Tanzania,UA Ukraine,US United States,UY Uruguay,UZ Uzbekistan,VE Venezuela,\
VN Vietnam,YE Yemen,ZA South Africa,ZM Zambia,ZW Zimbabwe";

fn names() -> impl Iterator<Item = (&'static str, &'static str)> {
    NAMES.split(',').filter_map(|n| n.split_once(' '))
}
fn name(code: &str) -> &str {
    names().find(|n| n.0 == code).map_or(code, |n| n.1)
}

/// The app's side: the place chosen, and how often a button asked the map to go to one.
pub struct Maps {
    place: MapPlace,
    city: Option<usize>,
    look: MapView,
    asked: u64,
}
fn at(city: usize) -> (MapPlace, MapView) {
    let (area, _, longitude, latitude) = PLACES[city];
    (
        MapPlace {
            area: area.into(),
            longitude,
            latitude,
        },
        MapView {
            longitude,
            latitude,
            zoom: NEAR,
        },
    )
}
impl Default for Maps {
    fn default() -> Self {
        let (place, look) = at(0);
        Self {
            place,
            city: Some(0),
            look,
            asked: 0,
        }
    }
}
impl Maps {
    /// What an action of the page does; false when it is not the page's.
    pub fn act(&mut self, action: &str, value: Option<&Value>) -> bool {
        if action == "map-pick"
            && let Some(p) = value.and_then(Value::as_custom::<MapPlace>)
        {
            self.place = p.clone();
            self.city = None;
            return true;
        }
        let city = action
            .strip_prefix("map-city:")
            .and_then(|i| i.parse().ok())
            .filter(|i| *i < PLACES.len());
        if let Some(i) = city {
            (self.place, self.look) = at(i);
            self.city = Some(i);
            self.asked += 1;
        }
        city.is_some()
    }
    fn label(&self) -> String {
        self.city
            .map_or(name(&self.place.area), |i| PLACES[i].1)
            .to_owned()
    }
}

fn labels() -> MapLabels {
    MapLabels {
        zoom_in: "Zoom in".into(),
        zoom_out: "Zoom out".into(),
        world: "Whole world".into(),
    }
}

pub fn page(m: &Maps, t: &TypeScale) -> Vec<Node> {
    let body = t.style(Type::Body, Weight::Regular);
    let note = |key: &str, text: &str| -> Node {
        nk::Label::new(key, text, body.clone())
            .ink(Ink::Secondary)
            .wrap()
            .into()
    };
    let map = |key: &str, title: &str| {
        nk::Map::new(key, title, "map-pick", nk_world::countries(), labels()).names(names())
    };
    let p = &m.place;
    let said = format!(
        "{}, {:.1}° {}, {:.1}° {}",
        name(&p.area),
        p.latitude.abs(),
        if p.latitude < 0. { "S" } else { "N" },
        p.longitude.abs(),
        if p.longitude < 0. { "W" } else { "E" }
    );
    let cities = PLACES
        .iter()
        .enumerate()
        .map(|(i, c)| {
            nk::Button::new(
                format!("map/city/{i}"),
                c.1,
                format!("map-city:{i}"),
                body.clone(),
            )
            .into()
        })
        .collect();
    vec![
        crate::pages::section(
            "map-choose",
            "Choose a country",
            t,
            nk::Column::new(
                "map/col",
                vec![
                    map("map/world", "World map")
                        .selected(Some(p.area.clone()))
                        .markers(vec![MapMarker {
                            longitude: p.longitude,
                            latitude: p.latitude,
                            label: m.label(),
                        }])
                        .look_at(m.look, m.asked)
                        .back(m.label(), "Back to the chosen place")
                        .description(format!("{said} is selected"))
                        .height(380.)
                        .into(),
                    nk::Label::new("map/said", said, t.style(Type::Body, Weight::Semibold)).into(),
                    nk::Row::new("map/cities", cities).gap(Space::S2).into(),
                    note(
                        "map/note",
                        "A button glides to its city, again if you have moved the map away. Drag to move, turn the wheel to zoom, click a country to choose it. \
                         From the keyboard: arrows, + and −, Home for the whole world, End for the chosen place, and \
                         Enter for what is under the cross.",
                    ),
                ],
            )
            .gap(Space::S3)
            .into(),
        ),
        crate::pages::section(
            "map-off",
            "Disabled",
            t,
            map("map/off", "World map, disabled")
                .enabled(false)
                .height(220.)
                .into(),
        ),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_click_names_the_country_and_a_button_the_city() {
        let mut m = Maps::default();
        assert_eq!(m.label(), "Madrid");
        let click = Value::custom(MapPlace {
            area: "JP".into(),
            longitude: 138.,
            latitude: 36.,
        });
        assert!(m.act("map-pick", Some(&click)));
        assert_eq!((m.label().as_str(), m.asked), ("Japan", 0));
        assert!(m.act("map-city:0", None));
        assert_eq!((m.label().as_str(), m.asked), ("Madrid", 1));
        assert!(!m.act("map-city:9", None) && !m.act("other", None));
    }

    #[test]
    fn every_named_country_and_city_is_on_the_map() {
        let world = nk_world::countries();
        for (code, name) in names() {
            assert!(world.center(code).is_some(), "{code} {name}");
        }
        for (code, city, x, y) in PLACES {
            assert_eq!(world.at(x, y), Some(code), "{city}");
        }
    }
}
