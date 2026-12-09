//! This lazyrunner as the others and its clients see it (#36): in the registry of those open while it runs, and
//! listening on its checkout's control channel - a new one after it switches to another worktree in place, so
//! `lazyrunner mcp`, `stop` and `do` in that folder find it. The channels a test names are listened on too. As it
//! goes, whatever it held or waited for at the machine's run gate goes back with its entry.

use std::path::PathBuf;

use lazyrunner_core::ipc;
use lazyrunner_core::output::Hue;
use lazyrunner_core::run::Controller;
use lazyrunner_core::run::instances;
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};
use tokio::task::JoinHandle;

/// Where this lazyrunner listens, and its entry in the registry (dropped from it when this is).
pub struct Presence {
    /// Its checkout's channel and what serves it.
    own: Option<(String, JoinHandle<()>)>,
    requests: UnboundedSender<ipc::Request>,
    state_dir: PathBuf,
}

impl Presence {
    /// Listens on the channel of `controller`'s checkout and on `extra`, and puts this lazyrunner in the registry;
    /// the requests that come in on any of them.
    pub fn open(
        controller: &mut Controller,
        state_dir: PathBuf,
        extra: &[String],
    ) -> (Self, UnboundedReceiver<ipc::Request>) {
        let (requests, incoming) = unbounded_channel();
        for name in extra {
            listen(controller, name, &requests);
        }
        let mut presence = Self { own: None, requests, state_dir };
        presence.follow(controller);
        if let Err(error) = controller.register_instance() {
            controller.add_log(format!("Other lazyrunners won't see this one ({error})"), Hue::Yellow);
        }
        (presence, incoming)
    }

    /// After a switch to another worktree in place: listens on that checkout's channel instead, and the registry
    /// says where this lazyrunner runs now.
    pub fn follow(&mut self, controller: &mut Controller) {
        let channel = controller.control_channel();
        if self.own.as_ref().is_some_and(|(own, _)| *own == channel) {
            return;
        }
        if let Some((_, serving)) = self.own.take() {
            serving.abort();
        }
        self.own = listen(controller, &channel, &self.requests).map(|serving| (channel, serving));
        controller.instance_moved();
    }
}

impl Drop for Presence {
    fn drop(&mut self) {
        if let Some((_, serving)) = self.own.take() {
            serving.abort();
        }
        let _ = instances::remove(&self.state_dir, std::process::id());
        let _ = lazyrunner_core::run::gate::release_pid(&self.state_dir, std::process::id());
    }
}

/// Serves channel `name`, its requests into `requests`; none (and a log line) when it can't.
fn listen(controller: &mut Controller, name: &str, requests: &UnboundedSender<ipc::Request>) -> Option<JoinHandle<()>> {
    match ipc::listen(name) {
        Ok(listener) => Some(tokio::spawn(ipc::serve(listener, requests.clone()))),
        Err(error) => {
            controller.add_log(format!("Control channel '{name}' unavailable: {error}"), Hue::Yellow);
            None
        }
    }
}
