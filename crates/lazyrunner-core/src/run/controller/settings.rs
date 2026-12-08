//! What the settings editor (#115) writes: a setting at the top of the settings file or in this project's section
//! (saved at once, as `,` saves a toggle), and the profile once its changes are saved - only the changed keys, then
//! read again and trusted as written when it was trusted before, so lazyrunner's own write never asks for trust
//! again (a change from outside still does).

use serde_json::Value;

use super::Controller;
use crate::output::Hue;
use crate::profile::{self, Found, Source};
use crate::run::credentials::Password;
use crate::settings::checks;

/// Where a setting is saved: every project's (the top of the file) or this project's own section.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scope {
    Global,
    Project,
}

impl Controller {
    /// The settings file as saved: what's set where.
    pub fn saved_settings(&self) -> Value {
        self.config_file.raw()
    }

    /// Saves a setting where `scope` says (`None` takes it out there) and uses it from now on.
    pub fn put_setting(&mut self, key: &str, value: Option<Value>, scope: Scope) -> Result<(), String> {
        let project = (scope == Scope::Project).then_some(self.project.id.as_str());
        self.config_file.put(project, key, value).map_err(|error| error.to_string())?;
        self.config = self.config_file.load(Some(&self.project.id));
        Ok(())
    }

    /// The profile as lazyrunner found it, for checking a draft of it.
    pub fn profile_found(&self) -> Found {
        Found { path: self.project.path.clone(), source: self.project.source, root: Some(self.root.clone()) }
    }

    /// What `lazyrunner profile check` says about the profile if it held `text`, each problem on its field.
    pub fn check_profile(&self, text: &str) -> Vec<checks::Problem> {
        checks::profile(&self.profile_found(), &self.paths.profiles, text)
    }

    /// Writes the profile as `written` (its changes, the rest as it was) - when the file still holds `was`, the text
    /// the changes were made on, under its lock: a change from elsewhere meanwhile isn't lost, the save is refused -
    /// reads it again and trusts it as written when it was trusted before (#115: lazyrunner's own write doesn't ask
    /// again).
    pub fn write_profile(&mut self, written: &str, was: &str) -> Result<(), String> {
        let path = self.team_file()?;
        let store = self.paths.trust_store();
        let trusted = profile::trust::is_trusted(&self.project, &store);
        let unchanged = |now: Option<&str>| now.map(crate::json::strip_bom) == Some(crate::json::strip_bom(was));
        let saved = crate::config::update_text(&path, |now| {
            if !unchanged(now.as_deref()) {
                anyhow::bail!("{} changed meanwhile - it's read in again under your changes", path.display());
            }
            Ok((written.to_string(), ()))
        });
        saved.map_err(|error| error.to_string())?;
        self.project.file_hash = profile::load::text_hash(crate::json::strip_bom(written));
        let found = Found { path: path.clone(), source: self.project.source, root: self.project.root.clone() };
        if let Ok(now) = profile::resolve(&found, &self.paths.profiles) {
            self.project.hash = now.hash;
            self.project.file_hash = now.file_hash;
            self.project.pulling = now.pulling;
        }
        if trusted && self.project.source == Source::Repo {
            profile::trust::approve(&self.project, &store).map_err(|error| error.to_string())?;
        }
        Ok(())
    }

    /// A new profile (`profile init` in the editor) written to `path`, trusted as written: lazyrunner wrote it.
    pub fn write_new_profile(&mut self, path: &std::path::Path, written: &str, source: Source) -> Result<(), String> {
        let saved = crate::config::update_text(path, |now| {
            if now.is_some() {
                anyhow::bail!("{} is there already", path.display());
            }
            Ok((written.to_string(), ()))
        });
        saved.map_err(|error| error.to_string())?;
        let found = Found { path: path.to_path_buf(), source, root: Some(self.root.clone()) };
        if source == Source::Repo
            && let Ok(project) = profile::resolve(&found, &self.paths.profiles)
        {
            profile::trust::approve(&project, &self.paths.trust_store()).map_err(|error| error.to_string())?;
        }
        Ok(())
    }

    /// Where this machine's own profiles are (`profile init`'s "only me").
    pub fn own_profiles(&self) -> std::path::PathBuf {
        self.paths.profiles.user.clone()
    }

    /// Keeps a pasted password (#115: split off a value before it reaches a field): a database source's for its
    /// server and login, anything else's under its field. Where it went.
    pub fn keep_pasted_password(
        &mut self,
        source: Option<&Value>,
        at: &str,
        password: &Password,
    ) -> Result<String, String> {
        if let Some(source) = source {
            let sources = profile::sources::to_sources(&Value::Array(vec![source.clone()]));
            if let Some(source) = sources.first() {
                return self.keep_password_for(source, password).map(str::to_string);
            }
        }
        let target = crate::run::credentials::target(&self.project.id, at);
        self.credentials.set(&target, at, password)?;
        let store = self.credentials.name();
        self.add_log(format!("The password pasted into {at} is kept in {store}, not in the field"), Hue::Gray);
        Ok(store.to_string())
    }
}
