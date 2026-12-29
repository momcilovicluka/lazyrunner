//! Health (#35) in the controller: once a second every app that's up is read against its targets - a .NET app's
//! runtime too (#119) - an alert is logged, notified and flashes the app's title twice, and so its recovery is logged.

use std::time::{Duration, Instant};

use super::Controller;
use crate::output::Hue;
use crate::run::health::{Breach, Change, FEWEST_REQUESTS, Metric};
use crate::run::{format_duration, moments};

/// The targets `,` edits on the Health tab: their names in the config, the metric each holds. The runtime's are a
/// .NET app's only.
pub const TARGETS: [(&str, Metric); 8] = [
    ("p95Ms", Metric::P95),
    ("errorRate", Metric::Errors),
    ("memoryMb", Metric::Memory),
    ("cpuPercent", Metric::Cpu),
    ("threadPoolQueue", Metric::Starvation),
    ("gcPercent", Metric::Gc),
    ("heapGrowthPercent", Metric::Leak),
    ("exceptionsPerSecond", Metric::Exceptions),
];
/// The config's per-machine targets, by app key.
const OVERRIDES: &str = "healthTargets";
/// The most a share or a percent target may be.
const WHOLE_SHARE: f64 = 1.0;
const WHOLE_PERCENT: f64 = 100.0;

/// A new alert's title flash: two pulses.
const ALERT_FLASH: Duration = Duration::from_millis(2000);

impl Controller {
    /// Every app that's up against its targets: breaches start and end, alerts fire and recover. A stopped app's go.
    pub(super) fn tick_health(&mut self, now: Instant) {
        for index in 0..self.apps.len() {
            let key = self.apps[index].key.clone();
            if !self.states[index].is_up() {
                self.health.forget(&key);
                continue;
            }
            for metric in Metric::ALL {
                let reading = self.judged(index, metric);
                match self.health.step(&key, metric, reading, now) {
                    Some(Change::Fired(breach)) => self.alerted(index, &breach, now),
                    Some(Change::Recovered(breach, lasted)) => self.recovered(index, &breach, lasted),
                    None => {}
                }
            }
        }
    }

    /// App `index`'s reading of `metric` and its target; none when there's nothing to judge (no requests logged, too
    /// few of them, no sample yet).
    pub fn reading(&self, index: usize, metric: Metric) -> Option<(f64, f64)> {
        let (app, state) = (&self.apps[index], &self.states[index]);
        let value = match metric {
            Metric::P95 | Metric::Errors if !app.traits().counts_requests => None,
            Metric::P95 => self.served_last_minute(&app.key).p95_ms,
            Metric::Errors => {
                let minute = self.served_last_minute(&app.key);
                (minute.count >= FEWEST_REQUESTS).then_some(minute.failed as f64 / minute.count as f64)
            }
            Metric::Memory => state.memory_mb.map(f64::from),
            Metric::Cpu => state.cpu.map(f64::from),
            Metric::Growth => state.memory_growth(),
            Metric::Starvation | Metric::Gc | Metric::Exceptions | Metric::Leak if !app.is_dotnet() => None,
            Metric::Starvation => self.runtime_now(&app.key).map(|counters| counters.queue),
            Metric::Gc => self.runtime_now(&app.key).map(|counters| counters.gc_percent),
            Metric::Exceptions => self.runtime_now(&app.key).map(|counters| counters.exceptions_per_second()),
            Metric::Leak => self.runtime.get(&app.key).and_then(|runtime| runtime.leak()),
        };
        value.map(|value| (value, metric.target(&app.health)))
    }

    /// App `index`'s reading of `metric` as the alerts judge it: a queue is over its target only while the thread
    /// pool starves.
    pub fn judged(&self, index: usize, metric: Metric) -> Option<(f64, f64)> {
        let reading = self.reading(index, metric);
        if metric != Metric::Starvation {
            return reading;
        }
        let starving = |target: f64| self.runtime.get(&self.apps[index].key).is_some_and(|run| run.starving(target));
        reading.map(|(queue, target)| if starving(target) { (queue, target) } else { (queue.min(target), target) })
    }

    /// The targets `,` edits for app `index`: the runtime's only on a .NET app.
    pub fn targets(&self, index: usize) -> Vec<(&'static str, Metric)> {
        let dotnet = self.apps.get(index).is_some_and(|app| app.is_dotnet());
        TARGETS.into_iter().filter(|(_, metric)| dotnet || !metric.runtime()).collect()
    }

    fn alerted(&mut self, index: usize, breach: &Breach, now: Instant) {
        let name = self.apps[index].name.clone();
        let said = breach.metric.say(breach.value);
        let (log, title, message) = match breach.metric {
            Metric::Growth => (
                format!("! {name}'s memory keeps growing: {said} over the last minute"),
                format!("{name}'s memory keeps growing"),
                format!("{said} over the last minute"),
            ),
            Metric::Starvation => (
                format!(
                    "! {name}'s thread pool starves: {said} and rising while threads climb - p on Health profiles it"
                ),
                format!("{name}'s thread pool starves"),
                format!("{said} and rising while threads climb"),
            ),
            Metric::Leak => (
                format!("! {name}'s heap only grows: {said} in 10 minutes, never back to its low - a leak suspect"),
                format!("{name}'s heap: a leak suspect"),
                format!("{said} in 10 minutes, never back to its low"),
            ),
            metric => {
                let (what, target) = (metric.name(), metric.say(breach.target));
                let lasted = format_duration(metric.sustain().as_secs_f64());
                (
                    format!("! {name} {what} {said}, over its {target} target for {lasted}"),
                    format!("{name} {what} {said}"),
                    format!("over its {target} target for {lasted}"),
                )
            }
        };
        let said = log.trim_start_matches("! ");
        self.moments.note(moments::Kind::Alert, Some(&self.apps[index].key), said, now);
        self.health.note(said, false);
        self.add_log(log, Hue::Red);
        self.notifications.push((title, message));
        self.states[index].flash_until = Some(now + ALERT_FLASH);
    }

    fn recovered(&mut self, index: usize, breach: &Breach, lasted: Duration) {
        let name = self.apps[index].name.clone();
        let after = format_duration(lasted.as_secs_f64());
        let log = match breach.metric {
            Metric::Growth => format!("✓ {name}'s memory stopped growing after {after}"),
            Metric::Starvation => format!("✓ {name}'s thread pool caught up after {after}"),
            Metric::Leak => format!("✓ {name}'s heap dropped back to its low after {after}"),
            metric => format!("✓ {name} {} back under {} after {after}", metric.name(), metric.say(breach.target)),
        };
        self.health.note(log.trim_start_matches("✓ "), true);
        self.add_log(log, Hue::Green);
    }

    /// The targets kept on this machine (`"healthTargets"`, set with `,` on the Health tab) over the profile's.
    pub(super) fn apply_health_targets(&mut self) {
        let overrides = self.config[OVERRIDES].clone();
        for app in &mut self.apps {
            let mine = &overrides[&app.key];
            let whole = |name: &str| mine[name].as_f64().map(|value| value.max(0.0) as u32);
            if let Some(p95) = whole("p95Ms") {
                app.health.p95_ms = p95;
            }
            if let Some(rate) = mine["errorRate"].as_f64() {
                app.health.error_bp = (rate.clamp(0.0, 1.0) * 10_000.0).round() as u32;
            }
            if let Some(memory) = whole("memoryMb") {
                app.health.memory_mb = memory;
            }
            if let Some(cpu) = whole("cpuPercent") {
                app.health.cpu_percent = cpu;
            }
            let runtime = [
                ("threadPoolQueue", &mut app.health.thread_pool_queue),
                ("gcPercent", &mut app.health.gc_percent),
                ("heapGrowthPercent", &mut app.health.heap_growth_percent),
                ("exceptionsPerSecond", &mut app.health.exceptions_per_second),
            ];
            for (name, target) in runtime {
                if let Some(value) = whole(name) {
                    *target = value;
                }
            }
        }
    }

    /// `,` on the Health tab: app `key`'s target `field` (one of [`TARGETS`]) set to `value` on this machine. The
    /// thread pool's queue may be 0.
    pub fn set_health_target(&mut self, key: &str, field: &str, value: f64) -> Result<(), String> {
        let most = match field {
            "errorRate" => WHOLE_SHARE,
            "cpuPercent" | "gcPercent" => WHOLE_PERCENT,
            _ => f64::MAX,
        };
        let zero_allowed = field == "threadPoolQueue";
        let above = if zero_allowed { value >= 0.0 } else { value > 0.0 };
        if !(above && value <= most) {
            let least = if zero_allowed { "0 or more" } else { "above 0" };
            let range = if most == f64::MAX { least.to_string() } else { format!("{least}, at most {most}") };
            return Err(format!("{field} must be {range}"));
        }
        let mut overrides = self.config[OVERRIDES].clone();
        if !overrides.is_object() {
            overrides = serde_json::json!({});
        }
        overrides[key][field] = serde_json::json!(value);
        self.set_setting(OVERRIDES, overrides);
        self.apply_health_targets();
        let name = self.app(key).map_or_else(|| key.to_string(), |app| app.name.clone());
        let metric = TARGETS.iter().find(|(name, _)| *name == field).map(|(_, metric)| *metric);
        let said = match metric {
            Some(Metric::Leak) => Metric::Leak.say(value / WHOLE_PERCENT),
            Some(metric) => metric.say(value),
            None => value.to_string(),
        };
        self.add_log(format!("{name}'s {field} target: {said} (kept on this machine)"), Hue::Gray);
        Ok(())
    }

    /// `a` on the Health tab: app `key`'s alerts are acknowledged until it recovers.
    pub fn acknowledge_alerts(&mut self, key: &str) {
        let name = self.app(key).map_or_else(|| key.to_string(), |app| app.name.clone());
        let text = match self.health.acknowledge(key) {
            0 => format!("{name} has no alert to acknowledge."),
            1 => format!("{name}'s alert acknowledged: it stays amber until {name} recovers."),
            count => format!("{name}'s {count} alerts acknowledged: they stay amber until {name} recovers."),
        };
        self.add_log(text, Hue::DarkGray);
    }

    /// Each app's p95 and 5xx rate over the last minute, with every metrics sample: the Health tab's sparklines.
    pub(super) fn sample_health(&mut self, now: Instant) {
        for index in 0..self.apps.len() {
            if !self.apps[index].traits().counts_requests || !self.states[index].is_up() {
                continue;
            }
            let key = self.apps[index].key.clone();
            let minute = self.served_last_minute(&key);
            let errors = (minute.count > 0).then_some(minute.failed as f64 / minute.count as f64);
            self.health.sample(&key, minute.p95_ms, errors, now);
        }
    }
}
