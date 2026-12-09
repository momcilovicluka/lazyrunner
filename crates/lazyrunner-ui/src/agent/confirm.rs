//! Confirm tokens: a refusal that needs confirming carries a `token`, and the same request again with `"confirm":
//! "<token>"` goes ahead - once, within a minute, and only for the request it was given for (the op and its args)
//! and from the agent it was given to (its identity, #36). So a script, a shortcut or a button can ask the user and
//! then do just what they agreed to. `"confirm": true` still works, as before.

use std::collections::hash_map::RandomState;
use std::hash::{BuildHasher, Hasher};
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime};

use serde_json::Value;

use super::Refusal;

/// How long a token stays good.
pub const LIFETIME: Duration = Duration::from_secs(60);
const CONFIRM: &str = "confirm";
/// Tokens kept at most: the oldest go first.
const KEPT: usize = 32;

struct Token {
    token: String,
    op: String,
    args: Value,
    identity: String,
    issued: Instant,
}

/// The tokens given out and not used yet.
#[derive(Default)]
pub struct Tokens {
    list: Vec<Token>,
}

static TOKENS: Mutex<Tokens> = Mutex::new(Tokens { list: Vec::new() });

/// `args` without `confirm`: what a token is bound to.
fn bound(args: &Value) -> Value {
    let mut args = args.clone();
    if let Some(fields) = args.as_object_mut() {
        fields.remove(CONFIRM);
    }
    args
}

fn fresh() -> String {
    let mut hasher = RandomState::new().build_hasher();
    hasher.write_u128(SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map_or(0, |since| since.as_nanos()));
    format!("{:012x}", hasher.finish() & 0xffff_ffff_ffff)
}

impl Tokens {
    /// A token for `op` with `args` from `identity`, good for [`LIFETIME`] from `now`.
    pub fn issue(&mut self, op: &str, args: &Value, identity: &str, now: Instant) -> String {
        self.list.retain(|token| now.duration_since(token.issued) < LIFETIME);
        if self.list.len() >= KEPT {
            self.list.remove(0);
        }
        let token = fresh();
        let kept =
            Token { token: token.clone(), op: op.into(), args: bound(args), identity: identity.into(), issued: now };
        self.list.push(kept);
        token
    }

    /// Whether `token` was given for `op` with `args` to `identity` and is still good; it's used up either way.
    pub fn redeem(&mut self, token: &str, (op, args): (&str, &Value), identity: &str, now: Instant) -> bool {
        let Some(at) = self.list.iter().position(|kept| kept.token == token) else { return false };
        let kept = self.list.remove(at);
        kept.op == op
            && kept.args == bound(args)
            && kept.identity == identity
            && now.duration_since(kept.issued) < LIFETIME
    }
}

/// A token for the refused `op` with `args`, for `identity`.
pub fn issue(op: &str, args: &Value, identity: &str) -> String {
    TOKENS.lock().map(|mut tokens| tokens.issue(op, args, identity, Instant::now())).unwrap_or_default()
}

/// `args` with a token in `confirm` turned into `"confirm": true` when it's good for `op` and them from `identity`;
/// other args as they are.
pub fn redeem(op: &str, args: &Value, identity: &str) -> Result<Value, Refusal> {
    let Some(token) = args[CONFIRM].as_str() else { return Ok(args.clone()) };
    let good = TOKENS.lock().is_ok_and(|mut tokens| tokens.redeem(token, (op, args), identity, Instant::now()));
    if !good {
        let why = "that confirm token is used, older than a minute, for another request or given to another agent -                    ask the user again";
        return Err(("bad_token", why.into()));
    }
    let mut args = args.clone();
    args[CONFIRM] = Value::Bool(true);
    Ok(args)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    const ME: &str = "claude-code · repo";

    #[test]
    fn a_token_goes_ahead_once_within_a_minute_and_only_for_its_own_request_and_agent() {
        let mut tokens = Tokens::default();
        let now = Instant::now();
        let quit = json!({ "key": "q" });
        let token = tokens.issue("run_action", &quit, ME, now);
        assert_eq!(token.len(), 12);
        let confirmed = json!({ "key": "q", "confirm": token });
        assert!(tokens.redeem(&token, ("run_action", &confirmed), ME, now + Duration::from_secs(5)));
        assert!(!tokens.redeem(&token, ("run_action", &confirmed), ME, now), "used up");

        let token = tokens.issue("run_action", &quit, ME, now);
        assert!(!tokens.redeem(&token, ("run_action", &json!({ "key": "Q" })), ME, now), "another action");
        let token = tokens.issue("run_action", &quit, ME, now);
        assert!(!tokens.redeem(&token, ("press_keys", &quit), ME, now), "another op");
        let token = tokens.issue("run_action", &quit, ME, now);
        assert!(!tokens.redeem(&token, ("run_action", &quit), ME, now + LIFETIME), "expired");
        let token = tokens.issue("run_action", &quit, ME, now);
        assert!(!tokens.redeem(&token, ("run_action", &quit), "claude-code · repo · reviewer", now), "another agent");
        let token = tokens.issue("run_action", &quit, ME, now);
        assert!(!tokens.redeem(&token, ("run_action", &quit), "claude-code · repo-fix", now), "another worktree");
        assert!(!tokens.redeem("000000000000", ("run_action", &quit), ME, now), "never given");
    }

    #[test]
    fn a_good_token_reads_as_confirm_true_and_a_bad_one_is_refused() {
        let args = json!({ "key": "q", "confirm": false });
        let token = issue("run_action", &args, ME);
        let redeemed = redeem("run_action", &json!({ "key": "q", "confirm": token }), ME).unwrap();
        assert_eq!(redeemed, json!({ "key": "q", "confirm": true }));
        assert_eq!(redeem("run_action", &json!({ "key": "q", "confirm": token }), ME).unwrap_err().0, "bad_token");
        assert_eq!(
            redeem("run_action", &json!({ "key": "q", "confirm": true }), ME).unwrap(),
            json!({ "key": "q", "confirm": true })
        );
    }

    #[tokio::test]
    async fn a_refusal_that_needs_confirming_gives_a_token_the_same_request_from_the_same_agent_goes_ahead_with() {
        let (_temp, mut controller) = super::super::testing::controller("confirm-token");
        let (mut ui, _) = crate::screen::Ui::new(&controller, None, Instant::now());
        let mut ask = |args: Value, label: &str| {
            let request = json!({ "v": super::super::PROTOCOL, "op": "run_action", "args": args, "client": "test",
                "agent": label });
            super::super::handle(&mut ui, &mut controller, &request)
        };
        let refused = ask(json!({ "key": "q" }), "");
        assert_eq!(refused["code"], "needs_confirm", "{refused}");
        assert_eq!(refused["prompt"], "Quit", "{refused}");
        let token = refused["token"].as_str().unwrap_or_default().to_string();
        assert_eq!(ask(json!({ "key": "Q", "confirm": token }), "")["code"], "bad_token", "another action");
        let refused = ask(json!({ "key": "q" }), "");
        let token = refused["token"].as_str().unwrap_or_default().to_string();
        let other = ask(json!({ "key": "q", "confirm": token }), "reviewer");
        assert_eq!(other["code"], "bad_token", "another agent in this worktree: {other}");
        assert_eq!(other["instance"]["worktree"], "sample", "the refusal names the lazyrunner that refused");
        let refused = ask(json!({ "key": "q" }), "");
        let token = refused["token"].as_str().unwrap_or_default().to_string();
        let done = ask(json!({ "key": "q", "confirm": token }), "");
        assert_eq!(done["ok"], true, "{done}");
        assert_eq!(ask(json!({ "key": "q", "confirm": token }), "")["code"], "bad_token", "used up");
    }
}
