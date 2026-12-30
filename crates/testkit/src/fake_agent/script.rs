use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};

use agent_client_protocol::v1::schema::{
    PermissionOptionKind, RequestPermissionOutcome, SessionUpdate, ToolCallUpdate,
};
use serde::Deserialize;
use serde_json::Value;

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Script {
    #[serde(default)]
    pub log: Option<PathBuf>,
    #[serde(default)]
    pub log_env: Vec<String>,
    pub steps: Vec<Step>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Step {
    Expect(Expect),
    Text(String),
    Send(SessionUpdate),
    AskPermission(Permission),
    ElicitUrl(ElicitUrl),
    Handoff(Handoff),
    Write(WriteFile),
    CallTool(CallTool),
    Error(ScriptedError),
    EndTurn,
    EndTurnWithTokens(u64),
    WaitForCancel,
    WaitForFile(PathBuf),
    Crash,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(from = "ExpectForm")]
pub struct Expect {
    pub method: Method,
    pub params: Option<Value>,
    pub updates: Vec<SessionUpdate>,
    pub reply: Option<Value>,
    pub error: Option<ScriptedError>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(untagged)]
enum ExpectForm {
    Method(Method),
    Exchange(Box<Exchange>),
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct Exchange {
    method: Method,
    #[serde(default)]
    params: Option<Value>,
    #[serde(default)]
    updates: Vec<SessionUpdate>,
    #[serde(default)]
    reply: Option<Value>,
    #[serde(default)]
    error: Option<ScriptedError>,
}

impl From<ExpectForm> for Expect {
    fn from(form: ExpectForm) -> Expect {
        match form {
            ExpectForm::Method(method) => Expect {
                method,
                params: None,
                updates: Vec::new(),
                reply: None,
                error: None,
            },
            ExpectForm::Exchange(exchange) => Expect {
                method: exchange.method,
                params: exchange.params,
                updates: exchange.updates,
                reply: exchange.reply,
                error: exchange.error,
            },
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub enum Method {
    #[serde(rename = "initialize")]
    Initialize,
    #[serde(rename = "session/new")]
    NewSession,
    #[serde(rename = "session/prompt")]
    Prompt,
    #[serde(rename = "session/set_config_option")]
    SetConfigOption,
    #[serde(rename = "session/set_mode")]
    SetMode,
    #[serde(rename = "session/set_model")]
    SetModel,
    #[serde(rename = "session/load")]
    Load,
    #[serde(rename = "session/resume")]
    Resume,
    #[serde(rename = "session/close")]
    Close,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Permission {
    pub tool_call: ToolCallUpdate,
    pub expect: Answer,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Answer {
    AllowOnce,
    AllowAlways,
    RejectOnce,
    RejectAlways,
    Cancelled,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ElicitUrl {
    pub url: String,
    pub message: String,
    pub expect: ElicitAnswer,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ElicitAnswer {
    Accept,
    Decline,
    Cancel,
}

impl ElicitAnswer {
    pub fn name(self) -> &'static str {
        match self {
            ElicitAnswer::Accept => "accept",
            ElicitAnswer::Decline => "decline",
            ElicitAnswer::Cancel => "cancel",
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Handoff {
    pub summary: String,
    #[serde(default)]
    pub decisions: Vec<String>,
    #[serde(default)]
    pub files: Vec<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WriteFile {
    pub path: String,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CallTool {
    pub name: String,
    pub arguments: Value,
    #[serde(default)]
    pub says: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ScriptedError {
    pub code: i32,
    pub message: String,
    #[serde(default)]
    pub data: Option<Value>,
    #[serde(default)]
    pub resets_in_seconds: Option<u64>,
}

#[derive(Debug)]
pub struct ScriptError(String);

impl Script {
    pub fn parse(text: &str) -> Result<Script, ScriptError> {
        serde_saphyr::from_str(text).map_err(|error| ScriptError(error.to_string()))
    }

    pub fn load(path: &Path) -> Result<Script, ScriptError> {
        let text = fs::read_to_string(path).map_err(|error| {
            ScriptError(format!("can't read the script {}: {error}", path.display()))
        })?;
        Script::parse(&text)
    }
}

impl Step {
    pub fn name(&self) -> String {
        match self {
            Step::Expect(expect) => format!("expect {}", expect.method.name()),
            Step::Text(_) => "text".to_string(),
            Step::Send(_) => "send".to_string(),
            Step::AskPermission(_) => "ask_permission".to_string(),
            Step::ElicitUrl(_) => "elicit_url".to_string(),
            Step::Handoff(_) => "handoff".to_string(),
            Step::Write(_) => "write".to_string(),
            Step::CallTool(_) => "call_tool".to_string(),
            Step::Error(_) => "error".to_string(),
            Step::EndTurn => "end_turn".to_string(),
            Step::EndTurnWithTokens(_) => "end_turn_with_tokens".to_string(),
            Step::WaitForCancel => "wait_for_cancel".to_string(),
            Step::WaitForFile(_) => "wait_for_file".to_string(),
            Step::Crash => "crash".to_string(),
        }
    }
}

impl Method {
    pub fn name(self) -> &'static str {
        match self {
            Method::Initialize => "initialize",
            Method::NewSession => "session/new",
            Method::Prompt => "session/prompt",
            Method::SetConfigOption => "session/set_config_option",
            Method::SetMode => "session/set_mode",
            Method::SetModel => "session/set_model",
            Method::Load => "session/load",
            Method::Resume => "session/resume",
            Method::Close => "session/close",
        }
    }
}

pub const OFFERED_ANSWERS: [Answer; 4] = [
    Answer::AllowOnce,
    Answer::AllowAlways,
    Answer::RejectOnce,
    Answer::RejectAlways,
];

impl Answer {
    pub fn name(self) -> &'static str {
        match self {
            Answer::AllowOnce => "allow_once",
            Answer::AllowAlways => "allow_always",
            Answer::RejectOnce => "reject_once",
            Answer::RejectAlways => "reject_always",
            Answer::Cancelled => "cancelled",
        }
    }

    pub fn option_id(self) -> &'static str {
        match self {
            Answer::AllowOnce => "allow-once",
            Answer::AllowAlways => "allow-always",
            Answer::RejectOnce => "reject-once",
            Answer::RejectAlways => "reject-always",
            Answer::Cancelled => "cancelled",
        }
    }

    pub fn option_kind(self) -> Option<PermissionOptionKind> {
        match self {
            Answer::AllowOnce => Some(PermissionOptionKind::AllowOnce),
            Answer::AllowAlways => Some(PermissionOptionKind::AllowAlways),
            Answer::RejectOnce => Some(PermissionOptionKind::RejectOnce),
            Answer::RejectAlways => Some(PermissionOptionKind::RejectAlways),
            Answer::Cancelled => None,
        }
    }

    pub fn from_outcome(outcome: &RequestPermissionOutcome) -> Option<Answer> {
        match outcome {
            RequestPermissionOutcome::Cancelled => Some(Answer::Cancelled),
            RequestPermissionOutcome::Selected(selected) => OFFERED_ANSWERS
                .into_iter()
                .find(|answer| selected.option_id.0.as_ref() == answer.option_id()),
            _ => None,
        }
    }
}

impl fmt::Display for ScriptError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl std::error::Error for ScriptError {}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fake_agent::script_path;

    fn step_names(script: &Script) -> Vec<String> {
        script.steps.iter().map(Step::name).collect()
    }

    #[test]
    fn reads_every_step_type() {
        let script = Script::load(&script_path("every-step.yaml")).unwrap();
        assert_eq!(
            step_names(&script),
            [
                "expect initialize",
                "expect session/new",
                "expect session/prompt",
                "text",
                "send",
                "ask_permission",
                "send",
                "send",
                "handoff",
                "end_turn",
            ]
        );
    }

    #[test]
    fn reads_acp_updates_in_send() {
        let script = Script::parse(
            "steps:\n    - send: { sessionUpdate: usage_update, used: 10, size: 100 }\n",
        )
        .unwrap();
        let Step::Send(SessionUpdate::UsageUpdate(usage)) = &script.steps[0] else {
            panic!("expected a usage_update, got {:?}", script.steps[0]);
        };
        assert_eq!((usage.used, usage.size), (10, 100));
    }

    #[test]
    fn reads_an_error_with_and_without_data() {
        for name in ["rate-limit.yaml", "rate-limit-no-reset.yaml"] {
            let script = Script::load(&script_path(name)).unwrap();
            assert!(matches!(&script.steps[3], Step::Error(error) if error.code == -32003));
        }
    }

    #[test]
    fn reads_an_expect_with_params_and_a_reply() {
        let script = Script::parse(
            "steps:\n    - expect:\n          method: session/set_config_option\n          params: { configId: mode, value: plan }\n          reply: { configOptions: [] }\n    - wait_for_cancel\n    - crash\n",
        )
        .unwrap();
        let Step::Expect(expect) = &script.steps[0] else {
            panic!("expected an expect step, got {:?}", script.steps[0]);
        };
        assert_eq!(expect.method, Method::SetConfigOption);
        assert_eq!(
            expect.params,
            Some(serde_json::json!({"configId": "mode", "value": "plan"}))
        );
        assert_eq!(
            step_names(&script),
            [
                "expect session/set_config_option",
                "wait_for_cancel",
                "crash"
            ]
        );
    }

    #[test]
    fn reads_a_url_elicitation() {
        let script = Script::parse(
            "steps:\n    - elicit_url: { url: \"https://auth.example.com/authorize\", message: Authenticate with MCP server linear, expect: accept }\n",
        )
        .unwrap();
        let Step::ElicitUrl(elicit) = &script.steps[0] else {
            panic!("expected an elicit_url, got {:?}", script.steps[0]);
        };
        assert_eq!(elicit.url, "https://auth.example.com/authorize");
        assert_eq!(elicit.expect, ElicitAnswer::Accept);
    }

    #[test]
    fn reads_a_write() {
        let script =
            Script::parse("steps:\n    - write: { path: notes.txt, text: \"Done\\n\" }\n").unwrap();
        let Step::Write(write) = &script.steps[0] else {
            panic!("expected a write, got {:?}", script.steps[0]);
        };
        assert_eq!(
            (write.path.as_str(), write.text.as_str()),
            ("notes.txt", "Done\n")
        );
    }

    #[test]
    fn reads_the_request_log_path() {
        let script = Script::parse("log: /tmp/requests.jsonl\nsteps: []\n").unwrap();
        assert_eq!(script.log, Some(PathBuf::from("/tmp/requests.jsonl")));
    }

    #[test]
    fn reads_the_env_names_to_log() {
        let script = Script::parse("log_env: [CODEX_CONFIG]\nsteps: []\n").unwrap();
        assert_eq!(script.log_env, ["CODEX_CONFIG"]);
    }

    #[test]
    fn refuses_an_unknown_step() {
        let error = Script::parse("steps:\n    - dance: true\n").unwrap_err();
        assert!(error.to_string().contains("dance"), "{error}");
    }

    #[test]
    fn refuses_an_unknown_method() {
        assert!(Script::parse("steps:\n    - expect: session/dance\n").is_err());
    }

    #[test]
    fn says_which_file_it_cant_read() {
        let error = Script::load(Path::new("/no/such/script.yaml")).unwrap_err();
        assert!(
            error.to_string().contains("/no/such/script.yaml"),
            "{error}"
        );
    }

    #[test]
    fn gives_each_option_an_id_apart_from_its_kind() {
        for answer in OFFERED_ANSWERS {
            assert_ne!(answer.option_id(), answer.name());
        }
    }

    #[test]
    fn turns_each_answer_into_its_option_and_back() {
        for answer in OFFERED_ANSWERS {
            let selected = agent_client_protocol::v1::schema::SelectedPermissionOutcome::new(
                answer.option_id(),
            );
            let outcome = RequestPermissionOutcome::Selected(selected);
            assert_eq!(Answer::from_outcome(&outcome), Some(answer));
        }
        assert_eq!(
            Answer::from_outcome(&RequestPermissionOutcome::Cancelled),
            Some(Answer::Cancelled)
        );
    }
}
