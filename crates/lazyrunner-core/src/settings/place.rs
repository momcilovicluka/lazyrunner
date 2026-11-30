//! Where a value comes from (#115): its default, the profile (the team's, usually committed), this machine for this
//! project (`projects.<id>` in lazyrunner.config.json) or this machine for every project. A setting that overrides a
//! profile field - named by the schema's `x-team`: `keepPulled`, `databaseSources`, and inside `apps.<key>` an app's
//! `enabled`, `launchProfile` and `restart` (`x-team-by` pairs the name with the app's key) - shows the one that wins
//! and the ones it overrides, and `m` moves a value between the team's place and this machine's.

use serde_json::Value;

use super::fields::{Field, Kind, PROJECTS};
use super::{Path, Step, get};

/// A place a value can come from, the one that wins first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum From {
    Project,
    Global,
    Profile,
    Default,
}

impl From {
    /// As the editor says it.
    pub fn name(self) -> &'static str {
        match self {
            Self::Default => "default",
            Self::Profile => "profile",
            Self::Project => "this project",
            Self::Global => "every project",
        }
    }

    /// Whether it's the team's (the profile) rather than this machine's.
    pub fn team(self) -> bool {
        self == Self::Profile
    }
}

/// What a field's row shows: the value, where it comes from, and the other places that have one (in the order
/// they'd win).
#[derive(Clone, Debug, PartialEq)]
pub struct Placed {
    pub value: Option<Value>,
    pub from: From,
    pub others: Vec<(From, Value)>,
}

impl Placed {
    /// Whether the value shown is the one lazyrunner uses.
    pub fn wins(&self) -> bool {
        self.others.iter().all(|(other, _)| *other > self.from)
    }
}

/// Where values are looked for: the settings file as saved, the project's id, and the profile (as edited).
pub struct Places<'a> {
    pub saved: &'a Value,
    pub project: &'a str,
    pub profile: &'a Value,
}

/// The settings' field at the top of `path`.
fn setting_field<'a>(settings: &'a [Field], path: &[Step]) -> Option<&'a Field> {
    match path.first() {
        Some(Step::Key(key)) => Field::find(settings, key),
        _ => None,
    }
}

/// The fields of the objects a map of settings holds (`apps.<key>`'s).
fn map_children(field: &Field) -> Option<&[Field]> {
    let Kind::Map(of) = &field.kind else { return None };
    match of.as_ref() {
        Kind::Object(children) => Some(children),
        _ => None,
    }
}

/// The profile field a setting at `path` (from its key) overrides, as a path into the profile - none when it
/// overrides none, or names an app the profile hasn't.
pub fn team_of(settings: &[Field], path: &[Step], profile: &Value) -> Option<Path> {
    let field = setting_field(settings, path)?;
    let team = field.team.as_ref()?;
    let Some(by) = &field.team_by else {
        let mut at = vec![Step::Key(team.clone())];
        at.extend(path[1..].iter().cloned());
        return Some(at);
    };
    let [_, Step::Key(name), Step::Key(child), rest @ ..] = path else { return None };
    let child_team = Field::find(map_children(field)?, child)?.team.as_ref()?;
    let items = profile.get(team)?.as_array()?;
    let index = items.iter().position(|item| item.get(by).and_then(Value::as_str) == Some(name.as_str()))?;
    let mut at = vec![Step::Key(team.clone()), Step::Index(index), Step::Key(child_team.clone())];
    at.extend(rest.iter().cloned());
    Some(at)
}

/// The setting (a path from its key) that overrides the profile field at `path` on this machine, if one does.
pub fn mine_of(settings: &[Field], path: &[Step], profile: &Value) -> Option<Path> {
    let Some(Step::Key(top)) = path.first() else { return None };
    for field in settings.iter().filter(|field| field.team.as_deref() == Some(top.as_str())) {
        let Some(by) = &field.team_by else {
            let mut at = vec![Step::Key(field.key.clone())];
            at.extend(path[1..].iter().cloned());
            return Some(at);
        };
        let [_, Step::Index(index), Step::Key(child), rest @ ..] = path else { continue };
        let Some(children) = map_children(field) else { continue };
        let Some(own) = children.iter().find(|own| own.team.as_deref() == Some(child.as_str())) else { continue };
        let name = profile.get(top)?.get(index)?.get(by)?.as_str()?;
        let mut at = vec![Step::Key(field.key.clone()), Step::Key(name.to_string()), Step::Key(own.key.clone())];
        at.extend(rest.iter().cloned());
        return Some(at);
    }
    None
}

impl Places<'_> {
    /// A setting at the top of the settings file (every project's), at a path from its key.
    pub fn global_at(&self, path: &[Step]) -> Option<&Value> {
        if path.first() == Some(&Step::Key(PROJECTS.to_string())) {
            return None;
        }
        get(self.saved, path)
    }

    /// A setting in this project's section, at a path from its key.
    pub fn own_at(&self, path: &[Step]) -> Option<&Value> {
        get(self.saved.get(PROJECTS)?.get(self.project)?, path)
    }

    pub fn global(&self, key: &str) -> Option<&Value> {
        self.global_at(&[Step::Key(key.to_string())])
    }

    pub fn own(&self, key: &str) -> Option<&Value> {
        self.own_at(&[Step::Key(key.to_string())])
    }

    /// This machine's values at a setting's path: this project's, then every project's (none for a setting only a
    /// project has).
    fn machine(&self, settings: &[Field], path: &[Step]) -> Vec<(From, Value)> {
        let only_project = setting_field(settings, path).is_none_or(|field| field.only_project);
        let mut found = Vec::new();
        found.extend(self.own_at(path).map(|value| (From::Project, value.clone())));
        if !only_project {
            found.extend(self.global_at(path).map(|value| (From::Global, value.clone())));
        }
        found
    }

    /// The value at a setting's path (from its key) and where it comes from: this project's, every project's, the
    /// profile's it overrides, else `default`.
    pub fn setting_at(&self, settings: &[Field], path: &[Step], default: Option<&Value>) -> Placed {
        let mut found = self.machine(settings, path);
        if let Some(team) = team_of(settings, path, self.profile) {
            found.extend(get(self.profile, &team).map(|value| (From::Profile, value.clone())));
        }
        if found.is_empty() {
            return Placed { value: default.cloned(), from: From::Default, others: Vec::new() };
        }
        let (from, value) = found.remove(0);
        Placed { value: Some(value), from, others: found }
    }

    /// The profile's value at `path`, and this machine's settings that win over it on this machine.
    pub fn profile_at(&self, settings: &[Field], path: &[Step], default: Option<&Value>) -> Placed {
        let value = get(self.profile, path).cloned();
        let from = if value.is_some() { From::Profile } else { From::Default };
        let others = mine_of(settings, path, self.profile).map_or_else(Vec::new, |mine| self.machine(settings, &mine));
        Placed { value: value.or_else(|| default.cloned()), from, others }
    }

    /// A top-level setting's value and where it comes from.
    pub fn setting(&self, field: &Field) -> Placed {
        let path = vec![Step::Key(field.key.clone())];
        self.setting_at(super::fields::config(), &path, field.default.as_ref())
    }

    /// A top-level profile field's value, and this machine's settings that win over it.
    pub fn profile_field(&self, field: &Field, settings: &[Field]) -> Placed {
        self.profile_at(settings, &[Step::Key(field.key.clone())], field.default.as_ref())
    }
}

/// Where `m` moves a value from where it is: between this machine's place and the team's when the value is `paired`
/// (one place overrides the other), else between every project's and this project's; `None` when there's nothing
/// set to move.
pub fn move_to(from: From, paired: bool, only_project: bool) -> Option<From> {
    match (from, paired, only_project) {
        (From::Default, ..) | (From::Profile, false, _) | (From::Project, false, true) => None,
        (From::Profile, true, _) => Some(From::Project),
        (From::Project | From::Global, true, _) => Some(From::Profile),
        (From::Global, false, _) => Some(From::Project),
        (From::Project, false, false) => Some(From::Global),
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::settings::fields::{config, profile};
    use crate::settings::parse_path;

    #[test]
    fn the_winning_value_and_the_ones_it_overrides() {
        let saved = json!({ "theme": "nord", "keepPulled": 2, "projects": { "shop": { "theme": "dracula" } } });
        let profile_data = json!({ "keepPulled": 3 });
        let places = Places { saved: &saved, project: "shop", profile: &profile_data };
        let theme = places.setting(Field::find(config(), "theme").unwrap());
        assert_eq!((theme.value, theme.from), (Some(json!("dracula")), From::Project));
        assert_eq!(theme.others, vec![(From::Global, json!("nord"))]);
        let keep = places.setting(Field::find(config(), "keepPulled").unwrap());
        assert_eq!((keep.value.clone(), keep.from), (Some(json!(2)), From::Global));
        assert_eq!(keep.others, vec![(From::Profile, json!(3))], "2 (profile: 3)");
        assert!(keep.wins());
        let mouse = places.setting(Field::find(config(), "mouse").unwrap());
        assert_eq!((mouse.value, mouse.from), (Some(json!(true)), From::Default));

        let team = places.profile_field(Field::find(profile(), "keepPulled").unwrap(), config());
        assert_eq!((team.value.clone(), team.from), (Some(json!(3)), From::Profile));
        assert!(!team.wins(), "this machine's 2 wins over it");
    }

    #[test]
    fn an_apps_own_settings_pair_with_its_profile_fields_by_its_key() {
        let saved = json!({ "projects": { "shop": { "apps": { "api": { "launchProfile": "Mine" } } } } });
        let profile_data = json!({ "apps": [{ "key": "web" }, { "key": "api", "launchProfile": "Api" }] });
        let places = Places { saved: &saved, project: "shop", profile: &profile_data };
        let mine = parse_path("apps.api.launchProfile");
        assert_eq!(team_of(config(), &mine, &profile_data), Some(parse_path("apps[1].launchProfile")));
        assert_eq!(mine_of(config(), &parse_path("apps[1].launchProfile"), &profile_data), Some(mine.clone()));
        let placed = places.setting_at(config(), &mine, None);
        assert_eq!((placed.value.clone(), placed.from), (Some(json!("Mine")), From::Project));
        assert_eq!(placed.others, vec![(From::Profile, json!("Api"))], "Mine (profile: Api)");
        let team = places.profile_at(config(), &parse_path("apps[1].launchProfile"), None);
        assert_eq!((team.from, team.others.clone()), (From::Profile, vec![(From::Project, json!("Mine"))]));
        assert!(!team.wins());
        assert_eq!(team_of(config(), &parse_path("apps.nope.launchProfile"), &profile_data), None, "no such app");
        assert_eq!(mine_of(config(), &parse_path("apps[0].name"), &profile_data), None, "a name has no override");
    }

    #[test]
    fn m_moves_between_the_team_and_only_me() {
        assert_eq!(move_to(From::Global, true, false), Some(From::Profile));
        assert_eq!(move_to(From::Profile, true, false), Some(From::Project));
        assert_eq!(move_to(From::Global, false, false), Some(From::Project));
        assert_eq!(move_to(From::Project, false, false), Some(From::Global));
        assert_eq!(move_to(From::Default, true, false), None);
        assert_eq!(move_to(From::Project, false, true), None);
        assert_eq!(move_to(From::Profile, false, false), None);
    }
}
