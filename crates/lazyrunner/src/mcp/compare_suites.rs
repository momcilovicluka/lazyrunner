//! compare with a `suite` (#118): a test suite run in this worktree and in another one. lazyrunner runs both and
//! compares them; it's asked how that goes until it's over. One that takes longer than a call should goes on, and the
//! same call again answers with it.

use std::time::{Duration, Instant};

use serde_json::{Value, json};
use tokio::sync::mpsc::UnboundedSender;

use super::{Asker, Channel, NOT_ANSWERING, Server, WAIT_POLL, progress};

/// How long one call waits for it.
const LONGEST: Duration = Duration::from_secs(120);

impl<C: Channel> Server<C> {
    pub(super) async fn compare_suites(
        &self,
        args: &Value,
        token: &Value,
        out: &UnboundedSender<Value>,
    ) -> Result<Value, String> {
        if args["endpoints"] == true || !args["id"].is_null() || !args["body"].is_null() {
            return Err("bad_args: a suite goes without \"endpoints\", \"id\" and \"body\"".into());
        }
        let started = self.agent("compare", args.clone()).await?;
        let asked = json!({ "id": started["id"] });
        let deadline = Instant::now() + LONGEST;
        let mut polls = 0u64;
        loop {
            let doing = match self.ask_agent("compare_result", asked.clone(), Asker::Poll).await {
                Ok(answer) if answer["running"] == true => answer["doing"].clone(),
                Ok(answer) => return Ok(answer),
                Err(why) if why == NOT_ANSWERING => json!(why),
                Err(why) => return Err(why),
            };
            if Instant::now() >= deadline {
                let note = "still running: call compare again with the same arguments for the answer";
                return Ok(json!({ "running": true, "doing": doing, "note": note }));
            }
            polls += 1;
            progress(out, token, polls, doing.as_str().unwrap_or_default());
            tokio::time::sleep(WAIT_POLL).await;
        }
    }
}
