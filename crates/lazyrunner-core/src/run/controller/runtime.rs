//! .NET runtime health (#119) in the controller: every second each .NET app that's up has a session reading its
//! runtime - a new one when its process changed, or once the process holding its port is known - and the rest have
//! none. Their news is kept per app, the last minute of counters with it; a quit stops every session.

use std::time::Duration;

use super::Controller;
use crate::run::runtime::{Counters, News, Runtime, Session};

/// How long a quit waits for the runtimes to answer their sessions' stops, looking this often.
const STOPS_WAIT: Duration = Duration::from_millis(600);
const STOPS_POLL: Duration = Duration::from_millis(10);

impl Controller {
    /// App `key`'s latest second of runtime counters.
    pub fn runtime_now(&self, key: &str) -> Option<&Counters> {
        self.runtime.get(key)?.latest()
    }

    /// App `key`'s runtime as kept: how it's read and its last minute.
    pub fn runtime_of(&self, key: &str) -> Option<&Runtime> {
        self.runtime.get(key)
    }

    /// The process tree whose runtime app `index` is: a .NET app's, while it's up.
    fn runtime_root(&self, index: usize) -> Option<u32> {
        let state = &self.states[index];
        if !self.apps[index].is_dotnet() || !state.is_up() {
            return None;
        }
        let outside = state.external.as_ref().filter(|external| !external.gone).map(|external| external.pid);
        state.child.as_ref().map(|child| child.pid).or(outside)
    }

    /// Who holds app `index`'s port: the app itself, rather than `dotnet run`.
    fn port_holder(&self, index: usize) -> Option<u32> {
        let port = self.port(&self.apps[index].key)?;
        self.listening.ports.get(&port).map(|owner| owner.pid)
    }

    /// Each app's session as it should be: started, restarted for a new process or holder, or stopped.
    pub(super) fn tick_runtime(&mut self) {
        if !self.read_runtime {
            return;
        }
        for index in 0..self.apps.len() {
            let key = self.apps[index].key.clone();
            let (root, holder) = (self.runtime_root(index), self.port_holder(index));
            let current = self.runtime_sessions.get(&key).map(|session| (session.root, session.preferred));
            let same = match (current, root) {
                (None, None) => true,
                (Some((was, preferred)), Some(root)) => was == root && (holder.is_none() || preferred == holder),
                _ => false,
            };
            if same {
                continue;
            }
            if let Some(old) = self.runtime_sessions.remove(&key) {
                old.stop();
            }
            match root {
                Some(root) => {
                    if current.is_none_or(|(was, _)| was != root) {
                        self.runtime.insert(key.clone(), Runtime::default());
                    }
                    let session = Session::spawn(&key, root, holder, self.events.clone());
                    self.runtime_sessions.insert(key, session);
                }
                None => {
                    self.runtime.remove(&key);
                }
            }
        }
    }

    /// A session's news: how it reaches the runtime, or a second's counters - none from a session that's gone.
    pub(super) fn runtime_news(&mut self, key: String, root: u32, news: News) {
        if self.runtime_sessions.get(&key).is_none_or(|session| session.root != root) {
            return;
        }
        let now = (self.now)();
        let runtime = self.runtime.entry(key).or_default();
        match news {
            News::Reach(reach) => runtime.reach = reach,
            News::Counters(counters) => runtime.add(counters, now),
        }
    }

    /// Before quitting: every session stopped, the runtimes' answers waited for a moment.
    pub(super) fn stop_runtime(&mut self) {
        let stops: Vec<_> = self.runtime_sessions.drain().filter_map(|(_, session)| session.stop()).collect();
        let waited = std::time::Instant::now();
        for stop in stops {
            while !stop.is_finished() && waited.elapsed() < STOPS_WAIT {
                std::thread::sleep(STOPS_POLL);
            }
        }
    }

    /// For tests: app `key`'s runtime as if these seconds were read from it (oldest first), its session pretended.
    #[cfg(any(test, feature = "test-support"))]
    pub fn pretend_runtime(&mut self, key: &str, reach: crate::run::runtime::Reach, seconds: &[Counters]) {
        let now = (self.now)();
        let mut runtime = Runtime::default();
        runtime.reach = reach;
        for (at, counters) in seconds.iter().enumerate() {
            let ago = Duration::from_secs((seconds.len() - at) as u64);
            runtime.add(*counters, now.checked_sub(ago).unwrap_or(now));
        }
        self.runtime.insert(key.to_string(), runtime);
    }
}
