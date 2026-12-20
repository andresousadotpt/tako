use std::collections::BTreeMap;
use std::sync::{Mutex, MutexGuard, PoisonError};

use agent_client_protocol::v1::schema::{ElicitationAcceptAction, ElicitationAction};
use tako_protocol::RpcError;
use tako_protocol::arm::ArmId;
use tako_protocol::code;
use tako_protocol::mcp_server::{
    ServerSignIn, SignInAnswer, SignInAsked, SignInId, SignInState, SignedIn,
};
use tako_protocol::types::InvalidParamsData;
use tokio::sync::watch;
use url::Url;

pub const HTTPS_ONLY: &str = "tako opens only https links";
const HTTPS: &str = "https";

pub type Reply = Box<dyn FnOnce(ElicitationAction) + Send>;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Owner {
    Arm(ArmId),
    Reconnect(u64),
}

impl Owner {
    fn arm(&self) -> Option<ArmId> {
        match self {
            Owner::Arm(arm) => Some(arm.clone()),
            Owner::Reconnect(_) => None,
        }
    }
}

pub struct Asking {
    pub owner: Owner,
    pub agent: String,
    pub server: Option<String>,
    pub elicitation: String,
    pub url: String,
}

struct Open {
    asked: SignInAsked,
    owner: Owner,
    elicitation: String,
    url: String,
    state: SignInState,
    reply: Option<Reply>,
}

impl Open {
    fn row(&self) -> ServerSignIn {
        ServerSignIn {
            sign_in: self.asked.sign_in.clone(),
            agent: self.asked.agent.clone(),
            host: self.asked.host.clone(),
            state: self.state,
            reason: self.asked.reason.clone(),
        }
    }
}

struct Done {
    server: String,
    row: ServerSignIn,
}

#[derive(Default)]
struct Held {
    open: BTreeMap<u64, Open>,
    done: Vec<Done>,
    last_id: u64,
    last_owner: u64,
}

pub struct SignIns {
    held: Mutex<Held>,
    changed: watch::Sender<u64>,
}

impl Default for SignIns {
    fn default() -> SignIns {
        SignIns {
            held: Mutex::default(),
            changed: watch::Sender::new(0),
        }
    }
}

impl SignIns {
    pub fn next_owner(&self) -> Owner {
        let mut held = self.held();
        held.last_owner += 1;
        Owner::Reconnect(held.last_owner)
    }

    pub fn ask(&self, asking: Asking, reply: Reply) -> SignInAsked {
        let mut held = self.held();
        held.last_id += 1;
        let asked = SignInAsked {
            sign_in: SignInId(held.last_id.to_string()),
            arm: asking.owner.arm(),
            agent: asking.agent,
            server: asking.server,
            host: host_of(&asking.url),
            reason: link_problem(&asking.url),
        };
        let open = Open {
            asked: asked.clone(),
            owner: asking.owner,
            elicitation: asking.elicitation,
            url: asking.url,
            state: SignInState::Asked,
            reply: Some(reply),
        };
        let id = held.last_id;
        held.open.insert(id, open);
        drop(held);
        self.mark_changed();
        asked
    }

    pub fn answer(
        &self,
        sign_in: &SignInId,
        answer: SignInAnswer,
    ) -> Result<Option<String>, RpcError> {
        let mut held = self.held();
        let key = waiting_key(&held, sign_in)?;
        let (reply, url) = match answer {
            SignInAnswer::Accept => accept(&mut held, key)?,
            SignInAnswer::Decline => decline(&mut held, key),
        };
        drop(held);
        self.mark_changed();
        reply(action_of(answer));
        Ok(url)
    }

    pub fn complete(&self, owner: &Owner, elicitation: &str) -> Option<SignedIn> {
        let mut held = self.held();
        let key = held
            .open
            .iter()
            .find(|(_, open)| open.owner == *owner && open.elicitation == elicitation)
            .map(|(key, _)| *key)?;
        let open = held.open.remove(&key)?;
        let signed_in = SignedIn {
            sign_in: open.asked.sign_in.clone(),
            agent: open.asked.agent.clone(),
            server: open.asked.server.clone(),
        };
        if let Some(server) = &open.asked.server {
            let row = ServerSignIn {
                state: SignInState::SignedIn,
                ..open.row()
            };
            held.done
                .retain(|done| done.server != *server || done.row.agent != open.asked.agent);
            held.done.push(Done {
                server: server.clone(),
                row,
            });
        }
        drop(held);
        self.mark_changed();
        if let Some(reply) = open.reply {
            reply(ElicitationAction::Cancel);
        }
        Some(signed_in)
    }

    pub fn cancel_owner(&self, owner: &Owner) -> bool {
        let mut held = self.held();
        let keys: Vec<u64> = held
            .open
            .iter()
            .filter(|(_, open)| open.owner == *owner)
            .map(|(key, _)| *key)
            .collect();
        let closed: Vec<Open> = keys
            .into_iter()
            .filter_map(|key| held.open.remove(&key))
            .collect();
        drop(held);
        if closed.is_empty() {
            return false;
        }
        self.mark_changed();
        for reply in closed.into_iter().filter_map(|open| open.reply) {
            reply(ElicitationAction::Cancel);
        }
        true
    }

    pub fn has_open(&self, owner: &Owner) -> bool {
        self.held().open.values().any(|open| open.owner == *owner)
    }

    pub fn clear_agent(&self, agent: &str) -> bool {
        let mut held = self.held();
        let before = held.done.len();
        held.done.retain(|done| done.row.agent != agent);
        held.done.len() != before
    }

    pub fn rows(&self) -> Vec<(String, ServerSignIn)> {
        let held = self.held();
        let open = held.open.values().filter_map(|open| {
            let server = open.asked.server.clone()?;
            Some((server, open.row()))
        });
        let done = held
            .done
            .iter()
            .map(|done| (done.server.clone(), done.row.clone()));
        open.chain(done).collect()
    }

    pub fn subscribe(&self) -> watch::Receiver<u64> {
        self.changed.subscribe()
    }

    fn mark_changed(&self) {
        self.changed.send_modify(|count| *count += 1);
    }

    fn held(&self) -> MutexGuard<'_, Held> {
        self.held.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

fn waiting_key(held: &Held, sign_in: &SignInId) -> Result<u64, RpcError> {
    sign_in
        .0
        .parse::<u64>()
        .ok()
        .filter(|key| {
            held.open
                .get(key)
                .is_some_and(|open| open.state == SignInState::Asked)
        })
        .ok_or_else(|| RpcError::not_found("sign-in", &sign_in.0))
}

fn accept(held: &mut Held, key: u64) -> Result<(Reply, Option<String>), RpcError> {
    let open = held
        .open
        .get_mut(&key)
        .ok_or_else(|| RpcError::internal("The sign-in closed."))?;
    if let Some(reason) = &open.asked.reason {
        return Err(
            RpcError::new(code::INVALID_PARAMS, reason.clone()).with_data(InvalidParamsData {
                field: "sign_in".to_string(),
            }),
        );
    }
    let reply = open
        .reply
        .take()
        .ok_or_else(|| RpcError::internal("The sign-in has no answer left."))?;
    open.state = SignInState::Opened;
    Ok((reply, Some(open.url.clone())))
}

fn decline(held: &mut Held, key: u64) -> (Reply, Option<String>) {
    let reply = held
        .open
        .remove(&key)
        .and_then(|open| open.reply)
        .unwrap_or_else(|| Box::new(|_| {}));
    (reply, None)
}

fn action_of(answer: SignInAnswer) -> ElicitationAction {
    match answer {
        SignInAnswer::Accept => ElicitationAction::Accept(ElicitationAcceptAction::new()),
        SignInAnswer::Decline => ElicitationAction::Decline,
    }
}

pub fn link_problem(url: &str) -> Option<String> {
    let opens = Url::parse(url)
        .ok()
        .is_some_and(|parsed| parsed.scheme() == HTTPS && parsed.host_str().is_some());
    (!opens).then(|| HTTPS_ONLY.to_string())
}

pub fn host_of(url: &str) -> String {
    Url::parse(url)
        .ok()
        .and_then(|parsed| parsed.host_str().map(str::to_string))
        .unwrap_or_default()
}

pub fn server_in(message: &str, names: &[String]) -> Option<String> {
    names
        .iter()
        .filter(|name| !name.is_empty() && names_word(message, name))
        .max_by_key(|name| name.len())
        .cloned()
}

fn names_word(message: &str, name: &str) -> bool {
    message.match_indices(name).any(|(start, _)| {
        let before = message[..start].chars().next_back();
        let after = message[start + name.len()..].chars().next();
        !is_name_char(before) && !is_name_char(after)
    })
}

fn is_name_char(character: Option<char>) -> bool {
    character.is_some_and(|character| character.is_alphanumeric() || matches!(character, '-' | '_'))
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use super::*;

    type Answers = Arc<Mutex<Vec<ElicitationAction>>>;

    const LINK: &str = "https://auth.example.com/authorize?state=abc";

    fn recorder(answers: &Answers) -> Reply {
        let answers = Arc::clone(answers);
        Box::new(move |action| answers.lock().unwrap().push(action))
    }

    fn asking(owner: Owner, url: &str) -> Asking {
        Asking {
            owner,
            agent: "codex".to_string(),
            server: Some("linear".to_string()),
            elicitation: "mcp-oauth-1".to_string(),
            url: url.to_string(),
        }
    }

    fn arm_owner() -> Owner {
        Owner::Arm(ArmId("a1".to_string()))
    }

    fn accepted() -> ElicitationAction {
        ElicitationAction::Accept(ElicitationAcceptAction::new())
    }

    #[test]
    fn only_an_https_link_with_a_host_opens() {
        assert_eq!(link_problem(LINK), None);
        for link in [
            "http://auth.example.com/authorize",
            "javascript:alert(1)",
            "file:///etc/passwd",
            "https://",
            "not a link",
        ] {
            assert_eq!(link_problem(link).as_deref(), Some(HTTPS_ONLY), "{link}");
        }
    }

    #[test]
    fn the_host_comes_from_the_link() {
        assert_eq!(host_of(LINK), "auth.example.com");
        assert_eq!(host_of("not a link"), "");
    }

    #[test]
    fn finds_the_server_named_in_the_message() {
        let names = vec!["linear".to_string(), "linear-eu".to_string()];
        let found = |message| server_in(message, &names);
        assert_eq!(
            found("Authenticate with MCP server linear"),
            Some("linear".to_string())
        );
        assert_eq!(
            found("Authenticate with MCP server linear-eu"),
            Some("linear-eu".to_string())
        );
        assert_eq!(found("Authenticate with MCP server linearx"), None);
        assert_eq!(found("Sign in to linear."), Some("linear".to_string()));
    }

    #[test]
    fn accept_answers_the_agent_and_returns_the_link() {
        let sign_ins = SignIns::default();
        let answers = Answers::default();
        let asked = sign_ins.ask(asking(arm_owner(), LINK), recorder(&answers));
        assert_eq!(asked.host, "auth.example.com");
        assert_eq!(asked.arm, Some(ArmId("a1".to_string())));
        let url = sign_ins
            .answer(&asked.sign_in, SignInAnswer::Accept)
            .unwrap();
        assert_eq!(url.as_deref(), Some(LINK));
        assert_eq!(answers.lock().unwrap().as_slice(), [accepted()]);
        assert_eq!(sign_ins.rows()[0].1.state, SignInState::Opened);
        assert!(sign_ins.has_open(&arm_owner()));
    }

    #[test]
    fn decline_answers_the_agent_and_closes_the_sign_in() {
        let sign_ins = SignIns::default();
        let answers = Answers::default();
        let asked = sign_ins.ask(asking(arm_owner(), LINK), recorder(&answers));
        let url = sign_ins
            .answer(&asked.sign_in, SignInAnswer::Decline)
            .unwrap();
        assert_eq!(url, None);
        assert_eq!(
            answers.lock().unwrap().as_slice(),
            [ElicitationAction::Decline]
        );
        assert!(sign_ins.rows().is_empty());
        let error = sign_ins
            .answer(&asked.sign_in, SignInAnswer::Decline)
            .unwrap_err();
        assert_eq!(error.code, code::NOT_FOUND);
    }

    #[test]
    fn a_link_that_isnt_https_cant_be_accepted() {
        let sign_ins = SignIns::default();
        let answers = Answers::default();
        let asked = sign_ins.ask(
            asking(arm_owner(), "http://auth.example.com/authorize"),
            recorder(&answers),
        );
        assert_eq!(asked.reason.as_deref(), Some(HTTPS_ONLY));
        let error = sign_ins
            .answer(&asked.sign_in, SignInAnswer::Accept)
            .unwrap_err();
        assert_eq!(error.code, code::INVALID_PARAMS);
        assert!(answers.lock().unwrap().is_empty());
        sign_ins
            .answer(&asked.sign_in, SignInAnswer::Decline)
            .unwrap();
        assert_eq!(
            answers.lock().unwrap().as_slice(),
            [ElicitationAction::Decline]
        );
    }

    #[test]
    fn an_accepted_sign_in_cant_be_answered_again() {
        let sign_ins = SignIns::default();
        let answers = Answers::default();
        let asked = sign_ins.ask(asking(arm_owner(), LINK), recorder(&answers));
        sign_ins
            .answer(&asked.sign_in, SignInAnswer::Accept)
            .unwrap();
        let error = sign_ins
            .answer(&asked.sign_in, SignInAnswer::Decline)
            .unwrap_err();
        assert_eq!(error.code, code::NOT_FOUND);
    }

    #[test]
    fn complete_marks_the_server_signed_in_until_the_agent_starts_again() {
        let sign_ins = SignIns::default();
        let answers = Answers::default();
        let asked = sign_ins.ask(asking(arm_owner(), LINK), recorder(&answers));
        sign_ins
            .answer(&asked.sign_in, SignInAnswer::Accept)
            .unwrap();
        let signed_in = sign_ins.complete(&arm_owner(), "mcp-oauth-1").unwrap();
        assert_eq!(signed_in.sign_in, asked.sign_in);
        assert_eq!(signed_in.server.as_deref(), Some("linear"));
        assert!(!sign_ins.has_open(&arm_owner()));
        let rows = sign_ins.rows();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].0, "linear");
        assert_eq!(rows[0].1.state, SignInState::SignedIn);
        assert!(sign_ins.clear_agent("codex"));
        assert!(sign_ins.rows().is_empty());
    }

    #[test]
    fn complete_from_another_owner_changes_nothing() {
        let sign_ins = SignIns::default();
        let answers = Answers::default();
        sign_ins.ask(asking(arm_owner(), LINK), recorder(&answers));
        let other = sign_ins.next_owner();
        assert!(sign_ins.complete(&other, "mcp-oauth-1").is_none());
        assert!(sign_ins.has_open(&arm_owner()));
    }

    #[test]
    fn cancel_answers_only_that_owners_sign_ins() {
        let sign_ins = SignIns::default();
        let answers = Answers::default();
        let reconnect = sign_ins.next_owner();
        sign_ins.ask(asking(arm_owner(), LINK), recorder(&answers));
        let kept = sign_ins.ask(asking(reconnect.clone(), LINK), recorder(&answers));
        assert_eq!(kept.arm, None);
        assert!(sign_ins.cancel_owner(&arm_owner()));
        assert!(!sign_ins.cancel_owner(&arm_owner()));
        assert_eq!(
            answers.lock().unwrap().as_slice(),
            [ElicitationAction::Cancel]
        );
        assert!(sign_ins.has_open(&reconnect));
    }

    #[test]
    fn each_change_wakes_a_watcher() {
        let sign_ins = SignIns::default();
        let watcher = sign_ins.subscribe();
        let answers = Answers::default();
        sign_ins.ask(asking(arm_owner(), LINK), recorder(&answers));
        assert!(watcher.has_changed().unwrap());
    }
}
