//! The fields, read from the schemas: each one's key, a name a person reads, how it's edited (by its type), its
//! default and range, what it does, its section, and where else it may be set. Nothing here names a field: a field
//! the schemas gain is a field of the editor.

use std::sync::LazyLock;

use serde_json::Value;

use crate::json::{field, list, text, truthy};

/// The annotations the schemas carry for the editor.
const SECTION: &str = "x-section";
const TEAM: &str = "x-team";
const TEAM_BY: &str = "x-team-by";
const NEEDS: &str = "x-needs";
const PICK: &str = "x-pick";
const KEYS: &str = "x-keys";
const NEEDS_RESTART: &str = "restart";
const NEEDS_APP: &str = "app";
/// Where a field with no section of its own goes.
pub const OTHER: &str = "Other";
/// What a key with any of these words in it would hold: such a field is never offered (#115: no secret in a file).
const SECRET_WORDS: [&str; 4] = ["password", "secret", "pwd", "token"];
/// The schema's references that are text of a kind.
const PATH_REF: &str = "relativePath";
const COMMAND_REF: &str = "command";
const APP_KEY_REF: &str = "appKey";

/// How a field is edited, by its type.
#[derive(Clone, Debug, PartialEq)]
pub enum Kind {
    /// On or off: a switch.
    Switch,
    /// One of a few values: a picker.
    Pick(Vec<String>),
    /// A number within its range (`◂ ▸`, or typed); `word` is the one text it may be instead (`auto`).
    Number { least: Option<f64>, most: Option<f64>, whole: bool, word: Option<String> },
    /// Text: `path` a path from the repo root (completed with Tab), `command` a command (text or a list).
    Text { path: bool, command: bool, app_key: bool, pattern: Option<String>, least: usize, most: Option<usize> },
    /// A list of texts: rows to add, remove and reorder.
    Words { path: bool, app_key: bool },
    /// Values by name (`env`, `columnWidths`), each edited as `of`.
    Map(Box<Kind>),
    /// An object that opens into its own fields.
    Object(Vec<Field>),
    /// A list of objects, each one of `shapes` (an app is a .NET, npm, language, command or compose app).
    Items(Vec<Shape>),
    /// Set by what it is (an app's `type`): shown, not edited.
    Fixed(Value),
    /// Anything else, edited as JSON.
    Json,
}

impl Kind {
    /// Whether it opens into rows of its own.
    pub fn opens(&self) -> bool {
        matches!(self, Self::Words { .. } | Self::Map(_) | Self::Object(_) | Self::Items(_))
    }
}

/// One kind of item a list holds: its name, the field that tells it apart and what it says for one (`type`: `dotnet`;
/// `type`: `python`, `go`...), and its fields.
#[derive(Clone, Debug, PartialEq)]
pub struct Shape {
    pub name: String,
    pub tag: Option<(String, Vec<String>)>,
    pub required: Vec<String>,
    pub fields: Vec<Field>,
}

impl Shape {
    /// Whether `item` is one of these: its tag says so, else it has every required field.
    pub fn fits(&self, item: &Value) -> bool {
        match &self.tag {
            Some((key, values)) => values.contains(&text(field(item, key))),
            None => self.required.iter().all(|key| item.get(key).is_some()),
        }
    }
}

/// What a change to a field needs before it counts.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Needs {
    /// It counts at once.
    #[default]
    Nothing,
    /// lazyrunner opened again (`R`).
    Restart,
    /// The apps' next start (`R` restarts them).
    App,
    /// The profile read again (`p`).
    Reload,
}

/// A field: its key, the name shown, how it's edited, its default, what it does, its section, whether it must be
/// there, the profile field it overrides on this machine (`team`), what a change needs, the values it's picked from
/// (`themes`), the names its map has (`apps`: the profile's app keys), and whether only a project's section has it.
#[derive(Clone, Debug, PartialEq)]
pub struct Field {
    pub key: String,
    pub label: String,
    pub kind: Kind,
    pub default: Option<Value>,
    pub about: String,
    pub section: String,
    pub required: bool,
    pub team: Option<String>,
    /// A map of settings by name whose `team` is a list in the profile: the field of an item its name matches
    /// (`apps.<key>` overrides the app whose `key` it is).
    pub team_by: Option<String>,
    pub needs: Needs,
    pub pick: Option<String>,
    pub names: Option<String>,
    pub only_project: bool,
}

impl Field {
    /// The field named `key` among `fields`.
    pub fn find<'a>(fields: &'a [Field], key: &str) -> Option<&'a Field> {
        fields.iter().find(|field| field.key == key)
    }
}

/// A key as a person reads it: `frameRate` is "Frame rate", `p95Ms` "P95 ms".
pub fn label(key: &str) -> String {
    let mut words: Vec<String> = Vec::new();
    let mut word = String::new();
    for c in key.trim_start_matches('$').chars() {
        if c.is_uppercase() && !word.is_empty() {
            words.push(std::mem::take(&mut word));
        }
        word.push(c.to_ascii_lowercase());
    }
    words.push(word);
    let joined = words.join(" ");
    let mut chars = joined.chars();
    chars.next().map_or_else(String::new, |first| first.to_uppercase().chain(chars).collect())
}

/// Whether a key names something that would be a secret.
pub fn is_secret(key: &str) -> bool {
    let key = key.to_lowercase();
    SECRET_WORDS.iter().any(|word| key.contains(word))
}

/// A schema's `$ref` name (directly or as `allOf`'s first).
fn ref_name(node: &Value) -> Option<&str> {
    let reference =
        node.get("$ref").or_else(|| list(field(node, "allOf")).first().and_then(|first| first.get("$ref")))?;
    reference.as_str()?.rsplit('/').next()
}

/// Reads fields out of a schema.
struct Reader<'a> {
    defs: &'a Value,
    /// The profile's top-level lists whose items its `allOf` describes (`apps`).
    items: &'a Value,
}

impl Reader<'_> {
    fn resolve<'b>(&'b self, node: &'b Value) -> &'b Value {
        ref_name(node).map_or(node, |name| field(self.defs, name))
    }

    fn fields(&self, properties: &Value, required: &Value, section: &str) -> Vec<Field> {
        let required: Vec<String> = list(required).into_iter().map(text).collect();
        properties
            .as_object()
            .into_iter()
            .flatten()
            .filter(|(key, _)| !key.starts_with('$') && !is_secret(key))
            .map(|(key, node)| self.field(key, node, required.contains(key), section))
            .collect()
    }

    fn field(&self, key: &str, node: &Value, required: bool, section: &str) -> Field {
        let target = self.resolve(node);
        let pick = |name: &str| field(node, name).as_str().or_else(|| field(target, name).as_str()).map(str::to_string);
        let about = pick("description").unwrap_or_default();
        let default = [node, target].iter().map(|node| field(node, "default")).find(|value| !value.is_null()).cloned();
        let needs = match pick(NEEDS).as_deref() {
            Some(NEEDS_RESTART) => Needs::Restart,
            Some(NEEDS_APP) => Needs::App,
            _ => Needs::Nothing,
        };
        Field {
            key: key.to_string(),
            label: label(key),
            kind: self.kind(key, node),
            default,
            about,
            section: pick(SECTION).unwrap_or_else(|| section.to_string()),
            required,
            team: pick(TEAM),
            team_by: pick(TEAM_BY),
            needs,
            pick: pick(PICK),
            names: pick(KEYS),
            only_project: false,
        }
    }

    fn kind(&self, key: &str, node: &Value) -> Kind {
        let reference = ref_name(node);
        let target = self.resolve(node);
        if !field(node, "const").is_null() {
            return Kind::Fixed(field(node, "const").clone());
        }
        if let Some(choices) = field(target, "enum").as_array() {
            return Kind::Pick(choices.iter().map(text).collect());
        }
        let options = list(field(target, "oneOf"));
        if reference == Some(COMMAND_REF) || options.iter().any(|option| ref_name(option) == Some(COMMAND_REF)) {
            return Kind::Text { path: false, command: true, app_key: false, pattern: None, least: 1, most: None };
        }
        if let Some(word) = options.iter().find_map(|option| option.get("const").and_then(Value::as_str))
            && let Some(number) = options.iter().find(|option| option.get("type").is_some())
        {
            return number_kind(number, Some(word.to_string()));
        }
        match text(field(target, "type")).as_str() {
            "boolean" => Kind::Switch,
            "integer" | "number" => number_kind(target, None),
            "string" => Kind::Text {
                path: reference == Some(PATH_REF),
                command: false,
                app_key: reference == Some(APP_KEY_REF),
                pattern: field(node, "pattern")
                    .as_str()
                    .or_else(|| field(target, "pattern").as_str())
                    .map(String::from),
                least: field(target, "minLength").as_u64().unwrap_or(0) as usize,
                most: field(target, "maxLength").as_u64().map(|most| most as usize),
            },
            "array" => self.array_kind(key, target),
            "object" => self.object_kind(target),
            _ => Kind::Json,
        }
    }

    fn array_kind(&self, key: &str, node: &Value) -> Kind {
        let declared = field(node, "items");
        let items = if declared.is_null() { field(field(self.items, key), "items") } else { declared };
        let options = list(field(items, "oneOf"));
        let item = self.resolve(items);
        if !options.is_empty() || text(field(item, "type")) == "object" {
            let shapes: Vec<&Value> = if options.is_empty() { vec![items] } else { options };
            return Kind::Items(shapes.into_iter().map(|shape| self.shape(shape)).collect());
        }
        match text(field(item, "type")).as_str() {
            "string" => {
                Kind::Words { path: ref_name(items) == Some(PATH_REF), app_key: ref_name(items) == Some(APP_KEY_REF) }
            }
            _ => Kind::Json,
        }
    }

    fn object_kind(&self, node: &Value) -> Kind {
        if truthy(field(node, "properties")) {
            return Kind::Object(self.fields(field(node, "properties"), field(node, "required"), OTHER));
        }
        match field(node, "additionalProperties") {
            Value::Object(_) => Kind::Map(Box::new(self.kind("", field(node, "additionalProperties")))),
            _ => Kind::Json,
        }
    }

    fn shape(&self, node: &Value) -> Shape {
        let target = self.resolve(node);
        let properties = field(target, "properties");
        let required: Vec<String> = list(field(target, "required")).into_iter().map(text).collect();
        let name = text(field(target, "title"));
        let name = if name.is_empty() { ref_name(node).map(label).unwrap_or_default() } else { name };
        Shape {
            name,
            tag: tag(properties, &required),
            required,
            fields: self.fields(properties, field(target, "required"), OTHER),
        }
    }
}

/// The property that tells a shape's items apart, and what it says for one: its `const`, or the values a property
/// that must be there is one of (an app's language).
fn tag(properties: &Value, required: &[String]) -> Option<(String, Vec<String>)> {
    properties.as_object()?.iter().find_map(|(key, property)| {
        let values = match field(property, "const").as_str() {
            Some(value) => vec![value.to_string()],
            None if required.contains(key) => field(property, "enum").as_array()?.iter().map(text).collect(),
            None => return None,
        };
        Some((key.clone(), values))
    })
}

fn number_kind(node: &Value, word: Option<String>) -> Kind {
    let bound = |names: [&str; 2]| names.iter().find_map(|name| field(node, name).as_f64());
    Kind::Number {
        least: bound(["minimum", "exclusiveMinimum"]),
        most: bound(["maximum", "exclusiveMaximum"]),
        whole: text(field(node, "type")) == "integer",
        word,
    }
}

/// The profile's fields, from profile.schema.json.
pub fn profile() -> &'static [Field] {
    static FIELDS: LazyLock<Vec<Field>> = LazyLock::new(|| {
        let schema: Value = serde_json::from_str(crate::profiletools::SCHEMA).expect("profile.schema.json is JSON");
        let items = schema["allOf"][0]["then"]["properties"].clone();
        let reader = Reader { defs: field(&schema, "$defs"), items: &items };
        let mut fields = reader.fields(field(&schema, "properties"), &Value::Null, OTHER);
        for field in &mut fields {
            field.needs = Needs::Reload;
        }
        fields
    });
    &FIELDS
}

/// This machine's settings, from config.schema.json: the top level's, then the ones only a project's section has.
pub fn config() -> &'static [Field] {
    static FIELDS: LazyLock<Vec<Field>> = LazyLock::new(|| {
        let schema: Value = serde_json::from_str(super::CONFIG_SCHEMA).expect("config.schema.json is JSON");
        let defs = field(&schema, "$defs");
        let reader = Reader { defs, items: &Value::Null };
        let mut fields: Vec<Field> = reader
            .fields(field(&schema, "properties"), &Value::Null, OTHER)
            .into_iter()
            .filter(|field| field.key != PROJECTS)
            .collect();
        let project = reader.fields(field(field(defs, "project"), "properties"), &Value::Null, OTHER);
        let own: Vec<Field> = project
            .into_iter()
            .filter(|own| !fields.iter().any(|top| top.key == own.key))
            .map(|own| Field { only_project: true, ..own })
            .collect();
        fields.extend(own);
        for field in &mut fields {
            let whole = field.team_by.is_none();
            if let Some(team) = field.team.as_deref().filter(|_| whole).and_then(|team| Field::find(profile(), team)) {
                field.kind = team.kind.clone();
            }
        }
        fields
    });
    &FIELDS
}

/// Where a project's own settings are: `projects.<id>`.
pub const PROJECTS: &str = "projects";

/// The sections of `fields`, in the order their first field comes.
pub fn sections(fields: &[Field]) -> Vec<String> {
    let mut sections: Vec<String> = Vec::new();
    for field in fields {
        if !sections.contains(&field.section) {
            sections.push(field.section.clone());
        }
    }
    sections
}

/// The field at `path` among `fields`, through objects, maps and list items (an item's shape by what `whole`, the
/// value the path is in, holds there).
pub fn field_at<'a>(fields: &'a [Field], path: &[super::Step], whole: &Value) -> Option<&'a Field> {
    use super::Step;
    let Some(Step::Key(top)) = path.first() else { return None };
    let mut field = Field::find(fields, top)?;
    let mut at = 1;
    while at < path.len() {
        field = match (&field.kind, &path[at]) {
            (Kind::Object(children), Step::Key(key)) => Field::find(children, key)?,
            (Kind::Map(of), Step::Key(_)) => match (of.as_ref(), path.get(at + 1)) {
                (Kind::Object(children), Some(Step::Key(key))) => {
                    at += 1;
                    Field::find(children, key)?
                }
                (_, None) => return Some(field),
                _ => return None,
            },
            (Kind::Items(shapes), Step::Index(_)) => {
                let item = super::get(whole, &path[..=at]).unwrap_or(&Value::Null);
                let shape = shape_of(shapes, item)?;
                let Some(Step::Key(key)) = path.get(at + 1) else { return Some(field) };
                at += 1;
                Field::find(&shape.fields, key)?
            }
            (Kind::Words { .. }, Step::Index(_)) => return Some(field),
            _ => return None,
        };
        at += 1;
    }
    Some(field)
}

/// The kind of item `item` is among `shapes`: its own, else the first.
pub fn shape_of<'a>(shapes: &'a [Shape], item: &Value) -> Option<&'a Shape> {
    shapes.iter().find(|shape| shape.fits(item)).or_else(|| shapes.first())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_setting_and_every_profile_field_is_a_field_with_its_type() {
        let config = config();
        let rate = Field::find(config, "frameRate").unwrap();
        assert!(
            matches!(&rate.kind, Kind::Number { least: Some(30.0), most: Some(480.0), word: Some(word), .. } if word == "auto")
        );
        assert_eq!(rate.section, "Display");
        assert_eq!(rate.label, "Frame rate");
        assert_eq!(Field::find(config, "mouse").unwrap().kind, Kind::Switch);
        assert_eq!(
            Field::find(config, "layout").unwrap().kind,
            Kind::Pick(vec!["auto".into(), "columns".into(), "stacked".into()])
        );
        let keep = Field::find(config, "keepPulled").unwrap();
        assert_eq!(keep.team.as_deref(), Some("keepPulled"));
        let widths = Field::find(config, "columnWidths").unwrap();
        assert!(widths.only_project && widths.names.as_deref() == Some("apps"));
        assert!(Field::find(config, "projects").is_none());
        for toggle in crate::config::Toggle::ALL {
            let field = Field::find(config, toggle.key()).unwrap_or_else(|| panic!("{} is described", toggle.key()));
            assert_eq!(field.default, Some(Value::Bool(toggle.default_on())), "{}'s default", toggle.key());
        }

        let profile = profile();
        let Kind::Items(shapes) = &Field::find(profile, "apps").unwrap().kind else { panic!("apps are items") };
        let dotnet = shapes.iter().find(|shape| shape.tag == Some(("type".into(), vec!["dotnet".into()]))).unwrap();
        let project = Field::find(&dotnet.fields, "project").unwrap();
        assert!(matches!(project.kind, Kind::Text { path: true, .. }));
        assert!(Field::find(&dotnet.fields, "health").unwrap().kind.opens());
        assert_eq!(Field::find(profile, "keepPulled").unwrap().section, "Database");
        assert_eq!(Field::find(profile, "keepPulled").unwrap().needs, Needs::Reload);
    }

    #[test]
    fn a_field_is_found_along_its_path_through_items_by_their_shape() {
        let data = serde_json::json!({ "apps": [{ "key": "web", "type": "npm" }, { "key": "api", "type": "dotnet" }] });
        let launch = field_at(profile(), &crate::settings::parse_path("apps[1].launchProfile"), &data).unwrap();
        assert_eq!(launch.key, "launchProfile");
        assert!(
            field_at(profile(), &crate::settings::parse_path("apps[0].launchProfile"), &data).is_none(),
            "npm has none"
        );
        let own = field_at(config(), &crate::settings::parse_path("apps.api.launchProfile"), &Value::Null).unwrap();
        assert_eq!(own.team.as_deref(), Some("launchProfile"));
    }

    #[test]
    fn an_app_of_a_languages_type_has_that_languages_fields_and_its_type_is_one_of_them() {
        let languages = crate::profile::preset::languages();
        for language in languages {
            let data = serde_json::json!({ "apps": [{ "key": "pricing", "type": language }] });
            let at = |name: &str| field_at(profile(), &crate::settings::parse_path(&format!("apps[0].{name}")), &data);
            assert_eq!(at("type").map(|field| &field.kind), Some(&Kind::Pick(languages.to_vec())), "{language}");
            assert!(at("run").is_some_and(|run| !run.required), "its folder may say it");
            assert!(
                at("preset").is_none() && at("launchProfile").is_none(),
                "{language}: a command app's, a .NET app's"
            );
        }
    }

    #[test]
    fn no_field_would_hold_a_secret() {
        fn walk(fields: &[Field]) {
            for field in fields {
                assert!(!is_secret(&field.key), "{} would hold a secret", field.key);
                match &field.kind {
                    Kind::Object(fields) => walk(fields),
                    Kind::Items(shapes) => shapes.iter().for_each(|shape| walk(&shape.fields)),
                    _ => {}
                }
            }
        }
        walk(config());
        walk(profile());
        assert!(is_secret("Password") && !is_secret("keepPulled"));
    }
}
