//! `/` in the settings editor (#115): every field of both tabs searched by its name, key and meaning, as the palette
//! searches - the top-level fields, their objects' fields, and the fields of each list item and named entry that's
//! there (each app, its variants, each database source and task, each app's own settings) - the letters that matched
//! lit; `Enter` goes to the field, its item opened.

use lazyrunner_core::settings::fields::{Field, Kind, shape_of};
use lazyrunner_core::settings::{Path, Step};
use serde_json::{Map, Value};

use super::actions::{fuzzy_positions, fuzzy_score};
use super::settings_rows::{Sources, item_name};
use super::settings_view::Tab;

/// A field `/` found: its tab, its path, its name, where it is (tab › section › item), what it does, and the
/// letters that matched.
#[derive(Clone, Debug)]
pub struct Found {
    pub tab: Tab,
    pub path: Path,
    pub label: String,
    pub trail: String,
    pub about: String,
    pub score: u32,
    pub lit: Vec<usize>,
}

/// The most results `/` lists, and how deep it looks into a field.
pub const FOUND_MOST: usize = 12;
const DEEPEST: usize = 4;
/// Where a trail goes on to the next place.
const ON: &str = " › ";
/// The names a map lists for every app (`x-keys`).
const APP_KEYS: &str = "apps";

/// Every field matching `query`, best first.
pub fn search(query: &str, sources: &Sources) -> Vec<Found> {
    let mut found = Vec::new();
    let places = sources.places();
    let machine: Map<String, Value> = Tab::Machine
        .fields()
        .iter()
        .filter_map(|field| Some((field.key.clone(), places.setting(field).value?)))
        .collect();
    let machine = Value::Object(machine);
    for (tab, values) in [(Tab::Machine, &machine), (Tab::Project, &sources.profile)] {
        for field in tab.fields() {
            let trail = format!("{}{ON}{}", tab.name(), field.section);
            let walk = Walk { query, tab, sources };
            walk.field(&mut found, field, vec![], values, &trail, 0);
        }
    }
    found.sort_by_key(|found| std::cmp::Reverse(found.score));
    found.truncate(FOUND_MOST);
    found
}

/// What a search walks with: the query, the tab, and what the fields hold.
struct Walk<'a> {
    query: &'a str,
    tab: Tab,
    sources: &'a Sources,
}

impl Walk<'_> {
    /// A field at `path` + its key, in `parent` (the value it's in), and the fields inside it.
    fn field(&self, found: &mut Vec<Found>, field: &Field, path: Path, parent: &Value, trail: &str, depth: usize) {
        let mut at = path;
        at.push(Step::Key(field.key.clone()));
        self.add(found, at.clone(), field, trail);
        let value = parent.get(&field.key).unwrap_or(&Value::Null);
        if depth >= DEEPEST {
            return;
        }
        let deeper = |name: &str| format!("{trail}{ON}{name}");
        match &field.kind {
            Kind::Object(children) => {
                for child in children {
                    self.field(found, child, at.clone(), value, &deeper(&field.label), depth + 1);
                }
            }
            Kind::Items(shapes) => {
                for (index, item) in value.as_array().into_iter().flatten().enumerate() {
                    let Some(shape) = shape_of(shapes, item) else { continue };
                    let mut item_at = at.clone();
                    item_at.push(Step::Index(index));
                    let trail = deeper(&item_name(item, Some(shape)));
                    for child in &shape.fields {
                        self.field(found, child, item_at.clone(), item, &trail, depth + 1);
                    }
                }
            }
            Kind::Map(of) => {
                let Kind::Object(children) = of.as_ref() else { return };
                let mut names: Vec<String> =
                    value.as_object().map(|map| map.keys().cloned().collect()).unwrap_or_default();
                if field.names.as_deref() == Some(APP_KEYS) {
                    names.extend(
                        self.sources.apps.iter().filter(|app| !names.contains(app)).cloned().collect::<Vec<_>>(),
                    );
                }
                for name in names {
                    let mut entry = at.clone();
                    entry.push(Step::Key(name.clone()));
                    let held = value.get(&name).cloned().unwrap_or(Value::Null);
                    for child in children {
                        self.field(found, child, entry.clone(), &held, &deeper(&name), depth + 1);
                    }
                }
            }
            _ => {}
        }
    }

    fn add(&self, found: &mut Vec<Found>, path: Path, field: &Field, trail: &str) {
        let label = fuzzy_score(self.query, &field.label);
        let whole = format!("{} {} {trail} {}", field.label, field.key, field.about);
        let score = if label > 0 { label + 10 } else { fuzzy_score(self.query, &whole) };
        if score == 0 && !self.query.trim().is_empty() {
            return;
        }
        found.push(Found {
            tab: self.tab,
            path,
            label: field.label.clone(),
            trail: trail.to_string(),
            about: field.about.clone(),
            score,
            lit: fuzzy_positions(self.query, &field.label),
        });
    }
}
