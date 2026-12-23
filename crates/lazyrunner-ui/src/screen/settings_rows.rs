//! The settings editor's rows (#115), made from the field descriptions alone: a row per field of the section shown,
//! and under one that's open its fields, its list's items or its names - each with its value, where that comes from,
//! its default and its problem. A field the schemas gain is a row here with no other work.

use lazyrunner_core::run::Controller;
use lazyrunner_core::settings::checks::{self, Problem};
use lazyrunner_core::settings::fields::{Field, Kind, Shape, shape_of};
use lazyrunner_core::settings::place::{From, Placed, Places, mine_of, team_of};
use lazyrunner_core::settings::{Path, Step, get};
use serde_json::{Value, json};

use super::Ui;
use super::settings_view::{Tab, View};

/// The fields an item is named by, the first one it has.
const NAMED_BY: [&str; 6] = ["name", "key", "label", "script", "on", "file"];
/// The names a map lists for every app (`x-keys`).
const APP_KEYS: &str = "apps";
/// An app's key in the profile.
const KEY: &str = "key";

/// What a row is: a field, an item of a list, a name of a map, or the row that adds one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Role {
    Field,
    Item(usize),
    Entry(String),
    Add,
}

#[derive(Clone, Debug)]
pub struct Row {
    pub id: String,
    pub tab: Tab,
    /// Where its value is: from the setting's key on the lazyrunner tab, from the profile's top on Project.
    pub path: Path,
    pub depth: usize,
    pub label: String,
    pub role: Role,
    /// How its value is edited (an item of a list of objects: the item's own fields).
    pub kind: Kind,
    /// The setting or profile field it's in (its top).
    pub top: &'static Field,
    pub field: Option<&'static Field>,
    pub inner: Inner,
    pub value: Option<Value>,
    pub placed: Option<Placed>,
    pub default: Option<Value>,
    pub about: String,
    pub open: bool,
    pub problem: Option<(String, bool)>,
    /// Init's checklist: whether the app is kept.
    pub kept: Option<bool>,
}

impl Row {
    /// A switch's state: its value, else its default.
    pub fn on(&self) -> bool {
        let value = self.value.as_ref().filter(|value| !value.is_null()).or(self.default.as_ref());
        value.and_then(Value::as_bool).unwrap_or_default()
    }

    /// Whether its value differs from its default (`●`).
    pub fn changed(&self) -> bool {
        if self.role != Role::Field || self.value.as_ref().is_none_or(Value::is_null) {
            return false;
        }
        let differs = self.default.as_ref().is_none_or(|default| self.value.as_ref() != Some(default));
        match (self.tab, &self.placed) {
            (Tab::Machine, Some(placed)) => matches!(placed.from, From::Project | From::Global) && differs,
            _ => self.default.is_some() && differs,
        }
    }
}

/// What the rows are made from.
pub struct Sources {
    pub saved: Value,
    pub project: String,
    pub profile: Value,
    pub apps: Vec<String>,
}

impl Sources {
    pub fn of(ui: &Ui, controller: &Controller) -> Self {
        let profile = ui.profile_draft.as_ref().map_or_else(|| json!({}), |draft| draft.value.clone());
        let apps = profile
            .get(APP_KEYS)
            .and_then(Value::as_array)
            .map(|apps| apps.iter().filter_map(|app| app.get(KEY).and_then(Value::as_str)).map(String::from).collect())
            .unwrap_or_else(|| controller.apps.iter().map(|app| app.key.clone()).collect());
        Self { saved: controller.saved_settings(), project: controller.project.id.clone(), profile, apps }
    }

    pub fn places(&self) -> Places<'_> {
        Places { saved: &self.saved, project: &self.project, profile: &self.profile }
    }
}

/// The rows of the section shown.
pub fn rows(view: &View, sources: &Sources) -> Vec<Row> {
    section_rows(view, sources, view.tab, &view.section_name())
}

/// The rows of a tab's section.
pub fn section_rows(view: &View, sources: &Sources, tab: Tab, section: &str) -> Vec<Row> {
    let mut rows = Vec::new();
    for field in tab.fields().iter().filter(|field| field.section == section) {
        top_rows(view, sources, tab, field, &mut rows);
    }
    rows
}

fn top_rows(view: &View, sources: &Sources, tab: Tab, field: &'static Field, rows: &mut Vec<Row>) {
    let places = sources.places();
    let placed = match tab {
        Tab::Machine => places.setting(field),
        Tab::Project => places.profile_field(field, Tab::Machine.fields()),
    };
    let path = vec![Step::Key(field.key.clone())];
    let row = row(view, tab, (field, field), path, 0, (placed.value.clone(), Some(placed)));
    push(view, sources, row, rows);
}

/// What a row opens into: an object's fields, a list's kinds of item, a map's kind of value, a list of texts.
#[derive(Clone, Copy, Debug)]
pub enum Inner {
    Nothing,
    Fields(&'static [Field]),
    Shapes(&'static [Shape]),
    Of(&'static Kind),
    Words(&'static Kind),
}

fn inner(kind: &'static Kind) -> Inner {
    match kind {
        Kind::Object(fields) => Inner::Fields(fields),
        Kind::Items(shapes) => Inner::Shapes(shapes),
        Kind::Map(of) => Inner::Of(of),
        Kind::Words { .. } => Inner::Words(kind),
        _ => Inner::Nothing,
    }
}

/// A row and, when it's open, what's under it.
fn push(view: &View, sources: &Sources, row: Row, rows: &mut Vec<Row>) {
    let (open, under, depth) = (row.open, row.inner, row.depth + 1);
    let value = row.value.clone().unwrap_or(Value::Null);
    let (tab, path, top) = (row.tab, row.path.clone(), row.top);
    rows.push(row);
    if !open {
        return;
    }
    let child = |step: Step| {
        let mut path = path.clone();
        path.push(step);
        path
    };
    match under {
        Inner::Fields(fields) => {
            let shown =
                fields.iter().filter(|field| !matches!(field.kind, Kind::Fixed(_)) || value.get(&field.key).is_some());
            for field in shown {
                let at = child(Step::Key(field.key.clone()));
                let mut row = self::row(view, tab, (top, field), at, depth, (value.get(&field.key).cloned(), None));
                paired(sources, &mut row);
                push(view, sources, row, rows);
            }
        }
        Inner::Shapes(shapes) => {
            let in_init = view.init.as_ref().filter(|_| tab == Tab::Project && top.key == APP_KEYS && path.len() == 1);
            for (index, item) in value.as_array().into_iter().flatten().enumerate() {
                let shape = shape_of(shapes, item);
                let mut row =
                    self::row(view, tab, (top, top), child(Step::Index(index)), depth, (Some(item.clone()), None));
                (row.role, row.label, row.field) = (Role::Item(index), item_name(item, shape), None);
                row.kind = Kind::Object(Vec::new());
                row.inner = shape.map_or(Inner::Nothing, |shape| Inner::Fields(&shape.fields));
                row.about = shape.map_or(String::new(), |shape| shape.name.clone());
                row.open = view.open.contains(&row.id);
                row.default = None;
                row.problem = problem_of(view, tab, &row.path, &Kind::Json, None);
                row.kept = in_init.map(|init| init.kept.get(index).copied().unwrap_or(true));
                push(view, sources, row, rows);
            }
            rows.push(add_row(tab, top, &path, depth));
        }
        Inner::Words(kind) => {
            for (index, item) in value.as_array().into_iter().flatten().enumerate() {
                let mut row =
                    self::row(view, tab, (top, top), child(Step::Index(index)), depth, (Some(item.clone()), None));
                (row.role, row.label, row.field) = (Role::Item(index), format!("{}", index + 1), None);
                row.kind = word_kind(kind);
                row.inner = Inner::Nothing;
                row.open = false;
                row.default = None;
                row.problem = problem_of(view, tab, &row.path, &row.kind, row.value.as_ref());
                rows.push(row);
            }
            rows.push(add_row(tab, top, &path, depth));
        }
        Inner::Of(of) => {
            let mut names: Vec<String> =
                value.as_object().map(|object| object.keys().cloned().collect()).unwrap_or_default();
            let by_app = path.len() == 1 && top.names.as_deref() == Some(APP_KEYS);
            if by_app {
                for app in &sources.apps {
                    if !names.iter().any(|name| name.eq_ignore_ascii_case(app)) {
                        names.push(app.clone());
                    }
                }
            }
            for name in names {
                let mut row = self::row(
                    view,
                    tab,
                    (top, top),
                    child(Step::Key(name.clone())),
                    depth,
                    (value.get(&name).cloned(), None),
                );
                (row.role, row.label, row.field) = (Role::Entry(name.clone()), name, None);
                row.kind = of.clone();
                row.inner = inner(of);
                row.open = of.opens() && view.open.contains(&row.id);
                row.default = None;
                row.problem = problem_of(view, tab, &row.path, &row.kind, row.value.as_ref());
                push(view, sources, row, rows);
            }
            if !by_app {
                rows.push(add_row(tab, top, &path, depth));
            }
        }
        Inner::Nothing => {}
    }
}

/// A field set in one place and overridden in another (an app's launch profile in the profile and on this
/// machine): where its value comes from, and what it overrides or what overrides it.
fn paired(sources: &Sources, row: &mut Row) {
    let settings = Tab::Machine.fields();
    let places = sources.places();
    match row.tab {
        Tab::Machine if team_of(settings, &row.path, &sources.profile).is_some() => {
            let placed = places.setting_at(settings, &row.path, row.default.as_ref());
            row.value.clone_from(&placed.value);
            row.placed = Some(placed);
        }
        Tab::Project if mine_of(settings, &row.path, &sources.profile).is_some() => {
            row.placed = Some(places.profile_at(settings, &row.path, row.default.as_ref()));
        }
        _ => {}
    }
}

fn word_kind(kind: &Kind) -> Kind {
    let (path, app_key) = match kind {
        Kind::Words { path, app_key } => (*path, *app_key),
        _ => (false, false),
    };
    Kind::Text { path, command: false, app_key, pattern: None, least: 1, most: None }
}

/// What an item is called: its name, key, label, script... and what tells its shape apart (`Pricing (python)`).
pub(super) fn item_name(item: &Value, shape: Option<&Shape>) -> String {
    let name = NAMED_BY.iter().find_map(|key| item.get(*key).and_then(Value::as_str)).unwrap_or("(new)");
    let tag = shape.and_then(|shape| shape.tag.as_ref()).and_then(|(key, values)| {
        let own = item.get(key).and_then(Value::as_str);
        values.iter().find(|value| own == Some(value.as_str())).or_else(|| values.first())
    });
    format!("{name}{}", tag.map_or(String::new(), |tag| format!(" ({tag})")))
}

fn add_row(tab: Tab, top: &'static Field, path: &[Step], depth: usize) -> Row {
    let mut path = path.to_vec();
    path.push(Step::Key(String::new()));
    Row {
        id: View::id(tab, &path),
        tab,
        path,
        depth,
        label: "+ add".into(),
        role: Role::Add,
        kind: Kind::Json,
        top,
        field: None,
        inner: Inner::Nothing,
        value: None,
        placed: None,
        default: None,
        about: String::new(),
        open: false,
        problem: None,
        kept: None,
    }
}

fn row(
    view: &View,
    tab: Tab,
    (top, described): (&'static Field, &'static Field),
    path: Path,
    depth: usize,
    (value, placed): (Option<Value>, Option<Placed>),
) -> Row {
    let id = View::id(tab, &path);
    let kind = described.kind.clone();
    let problem = problem_of(view, tab, &path, &kind, value.as_ref());
    Row {
        open: kind.opens() && view.open.contains(&id),
        id,
        tab,
        path,
        depth,
        label: described.label.clone(),
        role: Role::Field,
        kind,
        top,
        field: Some(described),
        inner: inner(&described.kind),
        default: described.default.clone(),
        about: described.about.clone(),
        value,
        placed,
        problem,
        kept: None,
    }
}

/// A row's problem: what `profile check` said about it (the profile's), else what its type says.
fn problem_of(view: &View, tab: Tab, path: &[Step], kind: &Kind, value: Option<&Value>) -> Option<(String, bool)> {
    if tab == Tab::Project
        && let Some(found) = view.problems.iter().find(|problem| problem.path == path)
    {
        return Some((found.message.clone(), found.error));
    }
    let value = value.filter(|value| !value.is_null())?;
    checks::problem(kind, value).map(|why| (why, true))
}

/// The errors in each of a tab's sections (red counts on the tree and the tab).
pub fn errors(view: &View, sources: &Sources, tab: Tab) -> Vec<usize> {
    let sections = tab.sections();
    sections
        .iter()
        .map(|section| {
            let fields: Vec<&Field> = tab.fields().iter().filter(|field| &field.section == section).collect();
            match tab {
                Tab::Project => view
                    .problems
                    .iter()
                    .filter(|problem| problem.error)
                    .filter(|problem| matches!(problem.path.first(), Some(Step::Key(key)) if fields.iter().any(|field| &field.key == key)))
                    .count(),
                Tab::Machine => fields
                    .iter()
                    .filter(|field| {
                        let placed = sources.places().setting(field);
                        placed.value.as_ref().is_some_and(|value| checks::problem(&field.kind, value).is_some())
                    })
                    .count(),
            }
        })
        .collect()
}

/// The profile's problems no row of the tab shows (on a field the schema doesn't describe): said in the bar.
pub fn unplaced(problems: &[Problem]) -> Vec<&Problem> {
    problems.iter().filter(|problem| problem.error && problem.path.is_empty()).collect()
}

/// The value at `path` of what a row shows (its tab's).
pub fn value_at(sources: &Sources, tab: Tab, path: &[Step]) -> Option<Value> {
    match tab {
        Tab::Project => get(&sources.profile, path).cloned(),
        Tab::Machine => {
            let Some(Step::Key(key)) = path.first() else { return None };
            let field = Field::find(Tab::Machine.fields(), key)?;
            let placed = sources.places().setting(field);
            get(placed.value.as_ref()?, &path[1..]).cloned()
        }
    }
}
