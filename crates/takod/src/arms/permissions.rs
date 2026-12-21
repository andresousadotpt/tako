use std::collections::BTreeMap;
use std::path::PathBuf;

use agent_client_protocol::v1::schema::{
    RequestPermissionOutcome, RequestPermissionRequest, SelectedPermissionOutcome,
};
use tako_protocol::RpcError;
use tako_protocol::arm::ArmId;
use tako_protocol::permission::{CANCELLED, PermissionAsked, PermissionClosed, PermissionId};
use tako_protocol::types::SessionId;

use super::redaction::{redact_options, redact_shown};

pub type Reply = Box<dyn FnOnce(RequestPermissionOutcome) + Send>;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AlwaysAllow {
    pub suggested: Vec<String>,
    pub repo_folder: Option<PathBuf>,
}

struct OpenPermission {
    asked: PermissionAsked,
    request: RequestPermissionRequest,
    option_ids: Vec<String>,
    reply: Reply,
}

#[derive(Default)]
pub struct Permissions {
    open: BTreeMap<u64, OpenPermission>,
    last_id: u64,
}

impl Permissions {
    pub fn open(
        &mut self,
        arm: &ArmId,
        session: &SessionId,
        request: &RequestPermissionRequest,
        known_values: &[String],
        always_allow: AlwaysAllow,
        reply: Reply,
    ) -> PermissionAsked {
        self.last_id += 1;
        let tool_call = serde_json::to_value(&request.tool_call).unwrap_or_default();
        let options = request
            .options
            .iter()
            .map(|option| serde_json::to_value(option).unwrap_or_default())
            .collect();
        let asked = PermissionAsked {
            permission: PermissionId(self.last_id.to_string()),
            session: session.clone(),
            arm: arm.clone(),
            tool_call: redact_shown(tool_call, known_values),
            options: redact_options(options, known_values),
            suggested: redact_rules(always_allow.suggested, known_values),
            repo_folder: always_allow.repo_folder,
        };
        let option_ids = request
            .options
            .iter()
            .map(|option| option.option_id.0.to_string())
            .collect();
        self.open.insert(
            self.last_id,
            OpenPermission {
                asked: asked.clone(),
                request: request.clone(),
                option_ids,
                reply,
            },
        );
        asked
    }

    pub fn answer(
        &mut self,
        permission: &PermissionId,
        option: &str,
    ) -> Result<PermissionClosed, RpcError> {
        let key = key_of(permission)
            .filter(|key| self.open.contains_key(key))
            .ok_or_else(|| RpcError::not_found("permission", &permission.0))?;
        let offered = &self.open[&key].option_ids;
        if !offered.iter().any(|id| id == option) {
            return Err(RpcError::option_not_offered(permission, option, offered));
        }
        let Some(open) = self.open.remove(&key) else {
            return Err(RpcError::not_found("permission", &permission.0));
        };
        let selected = SelectedPermissionOutcome::new(option.to_string());
        (open.reply)(RequestPermissionOutcome::Selected(selected));
        Ok(PermissionClosed {
            permission: permission.clone(),
            outcome: option.to_string(),
        })
    }

    pub fn cancel_arm(&mut self, arm: &ArmId) -> Vec<PermissionClosed> {
        let keys: Vec<u64> = self
            .open
            .iter()
            .filter(|(_, open)| open.asked.arm == *arm)
            .map(|(key, _)| *key)
            .collect();
        keys.into_iter()
            .filter_map(|key| self.open.remove(&key))
            .map(|open| {
                (open.reply)(RequestPermissionOutcome::Cancelled);
                PermissionClosed {
                    permission: open.asked.permission,
                    outcome: CANCELLED.to_string(),
                }
            })
            .collect()
    }

    pub fn open_requests(&self, arm: &ArmId) -> Vec<(PermissionId, RequestPermissionRequest)> {
        self.open
            .values()
            .filter(|open| open.asked.arm == *arm)
            .map(|open| (open.asked.permission.clone(), open.request.clone()))
            .collect()
    }

    pub fn sessions(&self) -> impl Iterator<Item = &SessionId> {
        self.open.values().map(|open| &open.asked.session)
    }

    pub fn list(&self, session: Option<&SessionId>) -> Vec<PermissionAsked> {
        self.open
            .values()
            .filter(|open| session.is_none_or(|session| open.asked.session == *session))
            .map(|open| open.asked.clone())
            .collect()
    }
}

fn redact_rules(rules: Vec<String>, known_values: &[String]) -> Vec<String> {
    rules
        .iter()
        .map(|rule| tako_redact::redact(rule, known_values))
        .collect()
}

fn key_of(permission: &PermissionId) -> Option<u64> {
    permission.0.parse().ok()
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use agent_client_protocol::v1::schema::{
        PermissionOption, PermissionOptionKind, ToolCallUpdate, ToolCallUpdateFields,
    };
    use tako_protocol::code;
    use tako_protocol::permission::OptionNotOfferedData;

    use super::*;

    type Answers = Arc<Mutex<Vec<RequestPermissionOutcome>>>;

    fn request() -> RequestPermissionRequest {
        let options = vec![
            PermissionOption::new("allow-once", "Yes", PermissionOptionKind::AllowOnce),
            PermissionOption::new("reject", "No", PermissionOptionKind::RejectOnce),
        ];
        let tool_call = ToolCallUpdate::new("edit-1", ToolCallUpdateFields::new());
        RequestPermissionRequest::new("s", tool_call, options)
    }

    fn arm(name: &str) -> ArmId {
        ArmId(name.to_string())
    }

    fn session(name: &str) -> SessionId {
        SessionId(name.to_string())
    }

    fn recorder(answers: &Answers) -> Reply {
        let answers = Arc::clone(answers);
        Box::new(move |outcome| answers.lock().unwrap().push(outcome))
    }

    fn open_one(
        permissions: &mut Permissions,
        answers: &Answers,
        arm_name: &str,
    ) -> PermissionAsked {
        permissions.open(
            &arm(arm_name),
            &session("api"),
            &request(),
            &[],
            AlwaysAllow::default(),
            recorder(answers),
        )
    }

    #[test]
    fn your_answer_goes_to_the_agent() {
        let mut permissions = Permissions::default();
        let answers = Answers::default();
        let asked = open_one(&mut permissions, &answers, "a");
        let closed = permissions.answer(&asked.permission, "allow-once").unwrap();
        assert_eq!(closed.outcome, "allow-once");
        assert_eq!(
            answers.lock().unwrap().as_slice(),
            [RequestPermissionOutcome::Selected(
                SelectedPermissionOutcome::new("allow-once")
            )]
        );
        assert!(permissions.list(Some(&session("api"))).is_empty());
    }

    #[test]
    fn a_closed_permission_is_not_found() {
        let mut permissions = Permissions::default();
        let answers = Answers::default();
        let asked = open_one(&mut permissions, &answers, "a");
        permissions.answer(&asked.permission, "allow-once").unwrap();
        let error = permissions
            .answer(&asked.permission, "allow-once")
            .unwrap_err();
        assert_eq!(error.code, code::NOT_FOUND);
    }

    #[test]
    fn an_option_the_agent_didnt_offer_is_refused() {
        let mut permissions = Permissions::default();
        let answers = Answers::default();
        let asked = open_one(&mut permissions, &answers, "a");
        let error = permissions
            .answer(&asked.permission, "allow_once")
            .unwrap_err();
        assert_eq!(error.code, code::OPTION_NOT_OFFERED);
        assert_eq!(permissions.list(Some(&session("api"))).len(), 1);
    }

    #[test]
    fn a_refused_option_lists_the_offered_ids() {
        let mut permissions = Permissions::default();
        let answers = Answers::default();
        let asked = open_one(&mut permissions, &answers, "a");
        let error = permissions
            .answer(&asked.permission, "allow_once")
            .unwrap_err();
        let data: OptionNotOfferedData = error.data_as().unwrap();
        assert_eq!(data.offered, ["allow-once", "reject"]);
    }

    #[test]
    fn cancel_answers_only_that_arms_requests() {
        let mut permissions = Permissions::default();
        let answers = Answers::default();
        open_one(&mut permissions, &answers, "a");
        let other = open_one(&mut permissions, &answers, "b");
        let closed = permissions.cancel_arm(&arm("a"));
        assert_eq!(closed.len(), 1);
        assert_eq!(closed[0].outcome, CANCELLED);
        assert_eq!(
            answers.lock().unwrap().as_slice(),
            [RequestPermissionOutcome::Cancelled]
        );
        assert_eq!(permissions.list(Some(&session("api"))), [other]);
    }

    #[test]
    fn lists_only_the_sessions_requests() {
        let mut permissions = Permissions::default();
        let answers = Answers::default();
        open_one(&mut permissions, &answers, "a");
        assert!(permissions.list(Some(&session("web"))).is_empty());
    }

    #[test]
    fn lists_every_sessions_requests_with_no_session() {
        let mut permissions = Permissions::default();
        let answers = Answers::default();
        let asked = open_one(&mut permissions, &answers, "a");
        assert_eq!(asked.session, session("api"));
        assert_eq!(permissions.list(None), [asked]);
    }

    #[test]
    fn shows_the_tool_call_redacted_and_keeps_the_real_one_for_the_gate() {
        let mut permissions = Permissions::default();
        let answers = Answers::default();
        let value = tako_testkit::sample::password();
        let fields = ToolCallUpdateFields::new().title(format!("curl -u {value}"));
        let mut asking = request();
        asking.tool_call = ToolCallUpdate::new("run-1", fields);
        let known_values = [value.clone()];
        let asked = permissions.open(
            &arm("a"),
            &session("api"),
            &asking,
            &known_values,
            AlwaysAllow::default(),
            recorder(&answers),
        );
        assert_eq!(asked.tool_call["title"], "curl -u [REDACTED]");
        assert_eq!(permissions.list(Some(&session("api"))), [asked]);
        let (_, kept) = &permissions.open_requests(&arm("a"))[0];
        assert_eq!(
            kept.tool_call.fields.title,
            Some(format!("curl -u {value}"))
        );
    }

    #[test]
    fn redacts_the_option_names_and_an_answer_still_picks_the_right_option() {
        let mut permissions = Permissions::default();
        let answers = Answers::default();
        let value = tako_testkit::sample::password();
        let mut asking = request();
        asking.options[0].name = format!("Always allow curl -u {value}");
        let asked = permissions.open(
            &arm("a"),
            &session("api"),
            &asking,
            &[value, "allow-once".to_string()],
            AlwaysAllow::default(),
            recorder(&answers),
        );
        assert_eq!(
            asked.options,
            serde_json::json!([
                {"optionId": "allow-once", "name": "Always allow curl -u [REDACTED]", "kind": "allow_once"},
                {"optionId": "reject", "name": "No", "kind": "reject_once"},
            ])
        );
        permissions.answer(&asked.permission, "allow-once").unwrap();
        assert_eq!(
            answers.lock().unwrap().as_slice(),
            [RequestPermissionOutcome::Selected(
                SelectedPermissionOutcome::new("allow-once")
            )]
        );
    }
}
