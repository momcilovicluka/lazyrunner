//! The profile's changes before they're saved (#115): the profile is usually shared, so nothing is written to it
//! until Ctrl+S. A draft keeps the file as read, the value as edited and each step back (`u`), says what changed and
//! shows it as a diff of the file, writes only the changed keys (the file's order, indentation and line endings kept),
//! and takes the file in again when it changes on disk under it - the changes made since kept, the fields changed in
//! both places named. An agent's changes land here too, never written by the agent.

use std::path::PathBuf;

use serde_json::Value;

use super::{Path, Step, get, path_text, set};

/// The most steps back `u` keeps.
const UNDO_MOST: usize = 200;
/// How many unchanged lines a diff shows around a change.
const CONTEXT: usize = 2;

/// One changed field: where, what it was, what it is now (`None`: not there).
#[derive(Clone, Debug, PartialEq)]
pub struct Change {
    pub path: Path,
    pub before: Option<Value>,
    pub after: Option<Value>,
}

/// A line of the diff.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Line {
    Same(String),
    Gone(String),
    Added(String),
    /// Unchanged lines left out.
    Gap,
}

#[derive(Clone, Debug)]
pub struct Draft {
    pub path: PathBuf,
    /// The file as read (empty for a profile not written yet), and its value.
    pub text: String,
    pub base: Value,
    /// The profile as edited.
    pub value: Value,
    history: Vec<Value>,
    /// The fields an agent changed (their paths): the bar says so.
    pub by_agent: Vec<String>,
    /// The fields changed both here and in the file on disk since it was read.
    pub conflicts: Vec<String>,
}

impl Draft {
    /// A draft of the file at `path`.
    pub fn read(path: PathBuf) -> Result<Self, String> {
        let text = crate::json::read_text(&path).map_err(|error| format!("{}: {error}", path.display()))?;
        let base: Value = serde_json::from_str(crate::json::strip_bom(&text)).map_err(|error| error.to_string())?;
        Ok(Self::of(path, text, base))
    }

    /// A draft of a profile that isn't written yet (`profile init`'s).
    pub fn new_file(path: PathBuf, value: Value) -> Self {
        let mut draft = Self::of(path, String::new(), Value::Object(serde_json::Map::new()));
        draft.value = value;
        draft
    }

    fn of(path: PathBuf, text: String, base: Value) -> Self {
        Self { path, text, value: base.clone(), base, history: Vec::new(), by_agent: Vec::new(), conflicts: Vec::new() }
    }

    /// The file's name, as the bar says it.
    pub fn file_name(&self) -> String {
        self.path.file_name().map_or_else(String::new, |name| name.to_string_lossy().into_owned())
    }

    /// Whether the profile is a new file.
    pub fn is_new(&self) -> bool {
        self.text.is_empty()
    }

    /// Sets the value at `path` (`None` takes it out); false when it was that already.
    pub fn set(&mut self, path: &[Step], value: Option<Value>) -> bool {
        if get(&self.value, path) == value.as_ref() {
            return false;
        }
        self.remember();
        set(&mut self.value, path, value);
        true
    }

    /// Replaces the whole value (a list reordered, init's apps picked), as one step.
    pub fn replace(&mut self, value: Value) -> bool {
        if self.value == value {
            return false;
        }
        self.remember();
        self.value = value;
        true
    }

    fn remember(&mut self) {
        self.history.push(self.value.clone());
        if self.history.len() > UNDO_MOST {
            self.history.remove(0);
        }
    }

    /// One step back; false when there's none.
    pub fn undo(&mut self) -> bool {
        match self.history.pop() {
            Some(value) => {
                self.value = value;
                true
            }
            None => false,
        }
    }

    /// The steps `u` can go back.
    pub fn steps(&self) -> usize {
        self.history.len()
    }

    /// Every changed field, in the file's order.
    pub fn changes(&self) -> Vec<Change> {
        let mut changes = Vec::new();
        compare(&mut Vec::new(), Some(&self.base), Some(&self.value), &mut changes);
        changes
    }

    /// How many fields changed (the bar's count).
    pub fn count(&self) -> usize {
        self.changes().len()
    }

    /// Whether `path` (or a field in it) changed.
    pub fn changed(&self, path: &[Step]) -> bool {
        get(&self.base, path) != get(&self.value, path)
    }

    /// The file as it would be written: only what changed, the rest as read (a new profile written whole).
    pub fn written(&self) -> Result<String, String> {
        if self.is_new() {
            let text = serde_json::to_string_pretty(&self.value).map_err(|error| error.to_string())?;
            return Ok(format!("{text}\n"));
        }
        if self.value == self.base {
            return Ok(self.text.clone());
        }
        crate::json_edit::rewrite(&self.text, &self.base, &self.value)
    }

    /// The change as a diff of the file: what goes, what comes, and a few lines around each.
    pub fn diff(&self) -> Vec<Line> {
        let written = self.written().unwrap_or_else(|_| self.text.clone());
        diff_lines(&self.text, &written)
    }

    /// Saved as `written`: what was edited is now what the file holds.
    pub fn saved(&mut self, written: String) {
        self.base = serde_json::from_str(crate::json::strip_bom(&written)).unwrap_or_else(|_| self.value.clone());
        self.text = written;
        self.value = self.base.clone();
        self.history.clear();
        self.by_agent.clear();
        self.conflicts.clear();
    }

    /// The file changed on disk (a pull, an editor): it's read in again under the changes made here, which are kept;
    /// the fields changed in both places are named (and kept as edited here). False when it can't be read.
    pub fn reread(&mut self, text: String) -> bool {
        let Ok(theirs) = serde_json::from_str::<Value>(crate::json::strip_bom(&text)) else { return false };
        let ours = self.changes();
        let mut value = theirs.clone();
        let mut conflicts = Vec::new();
        for change in &ours {
            if get(&theirs, &change.path) != change.before.as_ref() {
                conflicts.push(path_text(&change.path));
            }
            set(&mut value, &change.path, change.after.clone());
        }
        self.text = text;
        self.base = theirs;
        self.value = value;
        self.conflicts = conflicts;
        true
    }
}

/// The changed fields between `before` and `after`: an object's keys one by one, a list's items when it kept its
/// length, else the value as a whole.
fn compare(path: &mut Path, before: Option<&Value>, after: Option<&Value>, changes: &mut Vec<Change>) {
    if before == after {
        return;
    }
    match (before, after) {
        (Some(Value::Object(was)), Some(Value::Object(now))) => {
            for (key, value) in was {
                path.push(Step::Key(key.clone()));
                compare(path, Some(value), now.get(key), changes);
                path.pop();
            }
            for (key, value) in now.iter().filter(|(key, _)| !was.contains_key(*key)) {
                path.push(Step::Key(key.clone()));
                compare(path, None, Some(value), changes);
                path.pop();
            }
        }
        (Some(Value::Array(was)), Some(Value::Array(now))) if was.len() == now.len() => {
            for (index, (was, now)) in was.iter().zip(now).enumerate() {
                path.push(Step::Index(index));
                compare(path, Some(was), Some(now), changes);
                path.pop();
            }
        }
        _ => changes.push(Change { path: path.clone(), before: before.cloned(), after: after.cloned() }),
    }
}

/// A line diff of two texts (their longest common lines kept), with [`CONTEXT`] lines around each change.
pub fn diff_lines(before: &str, after: &str) -> Vec<Line> {
    let old: Vec<&str> = before.lines().collect();
    let new: Vec<&str> = after.lines().collect();
    let mut common = vec![vec![0usize; new.len() + 1]; old.len() + 1];
    for i in (0..old.len()).rev() {
        for j in (0..new.len()).rev() {
            common[i][j] =
                if old[i] == new[j] { common[i + 1][j + 1] + 1 } else { common[i + 1][j].max(common[i][j + 1]) };
        }
    }
    let mut all = Vec::new();
    let (mut i, mut j) = (0, 0);
    while i < old.len() || j < new.len() {
        if i < old.len() && j < new.len() && old[i] == new[j] {
            all.push(Line::Same(old[i].to_string()));
            (i, j) = (i + 1, j + 1);
        } else if i < old.len() && (j == new.len() || common[i + 1][j] >= common[i][j + 1]) {
            all.push(Line::Gone(old[i].to_string()));
            i += 1;
        } else {
            all.push(Line::Added(new[j].to_string()));
            j += 1;
        }
    }
    let near = |at: usize| {
        let from = at.saturating_sub(CONTEXT);
        all[from..(at + CONTEXT + 1).min(all.len())].iter().any(|line| !matches!(line, Line::Same(_)))
    };
    let mut shown = Vec::new();
    for (at, line) in all.iter().enumerate() {
        if matches!(line, Line::Same(_)) && !near(at) {
            if shown.last() != Some(&Line::Gap) {
                shown.push(Line::Gap);
            }
            continue;
        }
        shown.push(line.clone());
    }
    shown
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::settings::{keys, parse_path};

    const TEXT: &str = "{\r\n  \"id\": \"shop\",\r\n  \"keepPulled\": 3,\r\n  \"apps\": [\r\n    { \"key\": \"api\", \"name\": \"Api\" }\r\n  ]\r\n}\r\n";

    fn draft() -> Draft {
        Draft::of(PathBuf::from(".lazyrunner.json"), TEXT.into(), serde_json::from_str(TEXT).unwrap())
    }

    #[test]
    fn changes_are_pending_counted_and_undone_one_step_at_a_time() {
        let mut draft = draft();
        assert!(draft.set(&keys(&["keepPulled"]), Some(json!(2))));
        assert!(!draft.set(&keys(&["keepPulled"]), Some(json!(2))), "the same again is no change");
        assert!(draft.set(&parse_path("apps[0].name"), Some(json!("Orders"))));
        assert!(draft.set(&keys(&["migrateAfterPull"]), Some(json!(true))));
        assert_eq!(draft.count(), 3);
        assert!(draft.changed(&keys(&["apps"])) && !draft.changed(&keys(&["id"])));
        assert!(draft.undo() && draft.undo());
        assert_eq!(draft.count(), 1);
        assert!(draft.undo() && !draft.undo());
        assert_eq!(draft.value, draft.base);
    }

    #[test]
    fn the_diff_shows_only_the_changed_lines_and_the_file_keeps_its_shape() {
        let mut draft = draft();
        draft.set(&keys(&["keepPulled"]), Some(json!(2)));
        let written = draft.written().unwrap();
        assert_eq!(written, TEXT.replace("\"keepPulled\": 3", "\"keepPulled\": 2"));
        let diff = draft.diff();
        assert!(diff.contains(&Line::Gone("  \"keepPulled\": 3,".into())), "{diff:?}");
        assert!(diff.contains(&Line::Added("  \"keepPulled\": 2,".into())));
        assert_eq!(diff.iter().filter(|line| !matches!(line, Line::Same(_) | Line::Gap)).count(), 2);
        draft.saved(written);
        assert_eq!((draft.count(), draft.steps()), (0, 0));
    }

    #[test]
    fn a_change_on_disk_is_read_in_under_the_changes_and_a_field_changed_in_both_is_named() {
        let mut draft = draft();
        draft.set(&keys(&["keepPulled"]), Some(json!(2)));
        draft.set(&keys(&["id"]), Some(json!("store")));
        let theirs = TEXT.replace("\"keepPulled\": 3", "\"keepPulled\": 4").replace("\"Api\"", "\"API\"");
        assert!(draft.reread(theirs));
        assert_eq!(draft.value["apps"][0]["name"], "API", "their change taken in");
        assert_eq!((draft.value["keepPulled"].clone(), draft.value["id"].clone()), (json!(2), json!("store")));
        assert_eq!(draft.conflicts, vec!["keepPulled".to_string()]);
        assert_eq!(draft.count(), 2);
    }
}
