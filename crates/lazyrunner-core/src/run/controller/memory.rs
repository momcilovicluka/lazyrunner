//! The memory floor (#36, 1.158.0): before a stack starts, what it will need - each app's memory at its peak in its
//! last run, as Health sampled it (apps never sampled count as nothing) - is set against the memory free on the
//! machine. When what would be left falls below `memoryFloorGb` (2 GB unless set), you're asked first and an agent
//! gets `low_memory` with the same numbers. The peaks are kept in the project's state folder, so a new worktree
//! knows them too.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use super::Controller;

/// The machine setting: memory to leave free, in GB.
pub const MEMORY_FLOOR: &str = "memoryFloorGb";
/// Its value when it isn't set.
pub const MEMORY_FLOOR_DEFAULT: f64 = 2.0;
const MB_PER_GB: f64 = 1024.0;
/// The peaks' file in the project's state folder.
const FILE: &str = "memory-peaks.json";
/// New peaks are written at most this often (and as lazyrunner quits).
const SAVE_EVERY: Duration = Duration::from_secs(60);

/// Each app's memory at its peak, in MB: in its last run (kept), and the run each was sampled in.
pub struct Peaks {
    file: PathBuf,
    last: BTreeMap<String, f32>,
    runs: HashMap<String, Instant>,
    changed: bool,
    saved: Option<Instant>,
}

impl Peaks {
    pub(super) fn load(state_dir: &Path) -> Self {
        let file = state_dir.join(FILE);
        let last = crate::json::read(&file).and_then(|value| serde_json::from_value(value).ok()).unwrap_or_default();
        Self { file, last, runs: HashMap::new(), changed: false, saved: None }
    }

    fn save(&mut self) {
        if !std::mem::take(&mut self.changed) {
            return;
        }
        let peaks = self.last.clone();
        let _ = crate::config::update(&self.file, move |value| {
            if !value.is_object() {
                *value = json!({});
            }
            for (key, mb) in peaks {
                value[key] = json!(mb.round());
            }
        });
    }
}

/// Starting a stack would leave less free than the floor: the memory free, what it needs, the floor, the machine's
/// whole memory (MB); the apps that need it.
#[derive(Clone, Debug, PartialEq)]
pub struct LowMemory {
    pub free_mb: f64,
    pub need_mb: f64,
    pub floor_mb: f64,
    pub total_mb: f64,
    pub apps: Vec<String>,
}

impl LowMemory {
    /// `free 5.1 GB, the stack needs ~3.8 GB (last runs' peaks), the floor is 2 GB`.
    pub fn said(&self) -> String {
        format!(
            "free {}, the stack needs ~{} (last runs' peaks), the floor is {}",
            gb(self.free_mb),
            gb(self.need_mb),
            gb(self.floor_mb)
        )
    }

    pub fn json(&self) -> Value {
        json!({
            "free_mb": self.free_mb.round(),
            "need_mb": self.need_mb.round(),
            "floor_mb": self.floor_mb.round(),
            "total_mb": self.total_mb.round(),
            "apps": self.apps,
        })
    }
}

/// `3.8 GB`.
pub fn gb(mb: f64) -> String {
    let gb = mb / MB_PER_GB;
    if gb.fract().abs() < 0.05 { format!("{gb:.0} GB") } else { format!("{gb:.1} GB") }
}

impl Controller {
    /// A sample of app `key`'s memory, in its run that started `run`: its peak in that run so far, kept.
    pub(crate) fn note_memory(&mut self, key: &str, run: Instant, mb: f32) {
        let peaks = &mut self.memory;
        let same_run = peaks.runs.get(key) == Some(&run);
        let before = peaks.last.get(key).copied();
        let peak = if same_run { before.unwrap_or(0.0).max(mb) } else { mb };
        peaks.runs.insert(key.to_string(), run);
        if before != Some(peak) {
            peaks.last.insert(key.to_string(), peak);
            peaks.changed = true;
        }
        let now = (self.now)();
        if self.memory.saved.is_none_or(|saved| now.saturating_duration_since(saved) >= SAVE_EVERY) {
            self.memory.saved = Some(now);
            self.memory.save();
        }
    }

    /// The peaks sampled since the last save, written.
    pub(super) fn save_memory_peaks(&mut self) {
        self.memory.save();
    }

    /// App `key`'s memory at its peak in its last run, in MB, if it was sampled.
    pub fn memory_peak(&self, key: &str) -> Option<f32> {
        self.memory.last.get(key).copied()
    }

    /// `memoryFloorGb`, in MB.
    pub fn memory_floor_mb(&self) -> f64 {
        self.config[MEMORY_FLOOR].as_f64().unwrap_or(MEMORY_FLOOR_DEFAULT).max(0.0) * MB_PER_GB
    }

    /// Whether starting `keys` (all apps: none) would leave less memory free than the floor: what of them isn't
    /// running yet needs its last run's peak. Nothing when none of it has a peak kept.
    pub fn low_memory(&self, keys: Option<&[String]>) -> Option<LowMemory> {
        let starting: Vec<&String> = self
            .states
            .iter()
            .filter(|state| !state.is_running())
            .map(|state| &state.key)
            .filter(|key| keys.is_none_or(|keys| keys.contains(key)))
            .collect();
        let needs: Vec<(String, f64)> = starting
            .into_iter()
            .filter_map(|key| self.memory_peak(key).map(|peak| (key.clone(), f64::from(peak))))
            .filter(|(_, peak)| *peak > 0.0)
            .collect();
        let need_mb: f64 = needs.iter().map(|(_, peak)| peak).sum();
        let free_mb = f64::from((self.free_memory)());
        let floor_mb = self.memory_floor_mb();
        let total_mb = f64::from(crate::metrics::machine_memory_mb()).max(free_mb);
        let apps = needs.into_iter().map(|(key, _)| key).collect();
        (need_mb > 0.0 && free_mb - need_mb < floor_mb).then_some(LowMemory {
            free_mb,
            need_mb,
            floor_mb,
            total_mb,
            apps,
        })
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::super::tests::controller;
    use super::*;
    use crate::testing::TempDir;

    fn four_gb_free() -> f32 {
        4096.0
    }

    #[tokio::test]
    async fn a_stack_whose_last_peaks_would_leave_less_than_the_floor_is_low_on_memory() {
        let temp = TempDir::new("memory-floor");
        let (mut controller, _events) = controller(&temp, json!({ MEMORY_FLOOR: 2 }));
        controller.free_memory = four_gb_free;
        assert_eq!(controller.low_memory(None), None, "no history: nothing to estimate");
        let key = controller.apps[0].key.clone();
        let run = Instant::now();
        controller.note_memory(&key, run, 1500.0);
        controller.note_memory(&key, run, 2600.0);
        controller.note_memory(&key, run, 900.0);
        assert_eq!(controller.memory_peak(&key), Some(2600.0), "the run's peak");
        let low = controller.low_memory(None).expect("4 GB free less 2.6 GB is under 2 GB");
        assert_eq!((low.need_mb, low.floor_mb, low.apps.clone()), (2600.0, 2048.0, vec![key.clone()]));
        assert_eq!(low.said(), "free 4 GB, the stack needs ~2.5 GB (last runs' peaks), the floor is 2 GB");
        controller.note_memory(&key, run + Duration::from_secs(1), 700.0);
        assert_eq!(controller.memory_peak(&key), Some(700.0), "a new run's peak replaces the last");
        assert_eq!(controller.low_memory(None), None);
        controller.save_memory_peaks();
        let kept = Peaks::load(&controller.state_dir);
        assert_eq!(kept.last.get(&key), Some(&700.0), "kept for the next lazyrunner");
    }
}
