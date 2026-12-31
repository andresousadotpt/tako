use std::collections::VecDeque;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::Duration;

use agent_client_protocol::v1::schema::{
    CancelNotification, ClientRequest, CompleteElicitationNotification, ContentBlock, ContentChunk,
    CreateElicitationRequest, ElicitationAction, ElicitationSessionScope, ElicitationUrlMode,
    ExtRequest, InitializeResponse, PermissionOption, PromptResponse, RequestPermissionRequest,
    SessionId, SessionNotification, SessionUpdate, StopReason, Usage,
};
use agent_client_protocol::v1::{ConnectionTo, Responder};
use agent_client_protocol::{Agent, Client, ConnectTo, Error, JsonRpcRequest};
use futures::channel::{mpsc, oneshot};
use futures::future::{self, Either};
use futures::{FutureExt, StreamExt};
use serde::{Deserialize, Serialize};
use serde_json::value::to_raw_value;
use serde_json::{Map, Value, json};
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;

use super::script::{
    Answer, CallTool, ElicitAnswer, ElicitUrl, Expect, Method, OFFERED_ANSWERS, Permission, Script,
    ScriptedError, Step, WriteFile,
};
use super::tako_tools::TakoServer;

const LOOKS_FOR_A_FILE_EVERY: Duration = Duration::from_millis(20);
pub const SESSION_ID: &str = "fake-session";

const SCRIPT_FAILED: i32 = -32603;

const SENDS_WHAT_IT_WROTE: Duration = Duration::from_millis(100);

#[derive(Debug, Clone, Serialize, Deserialize, JsonRpcRequest)]
#[request(method = "session/set_model", response = Value)]
#[serde(rename_all = "camelCase")]
struct SetModel {
    session_id: String,
    model_id: String,
}

impl SetModel {
    fn into_client_request(self) -> Result<ClientRequest, Error> {
        let params = to_raw_value(&self).map_err(Error::into_internal_error)?;
        let request = ExtRequest::new(Method::SetModel.name(), params.into());
        Ok(ClientRequest::ExtMethodRequest(request))
    }
}

struct State {
    steps: VecDeque<(usize, Step)>,
    failure: Option<Error>,
    crash: Option<oneshot::Sender<usize>>,
    cwd: Option<PathBuf>,
    tako: Option<TakoServer>,
}

struct Run {
    log: Option<PathBuf>,
    log_env: Vec<String>,
    state: Mutex<State>,
    cancels: futures::lock::Mutex<mpsc::UnboundedReceiver<()>>,
    cancel: mpsc::UnboundedSender<()>,
}

enum TurnEnd {
    Done(Box<PromptResponse>),
    Error(Error),
}

impl TurnEnd {
    fn stopped(reason: StopReason) -> TurnEnd {
        TurnEnd::Done(Box::new(PromptResponse::new(reason)))
    }

    fn with_tokens(tokens: u64) -> TurnEnd {
        let response = PromptResponse::new(StopReason::EndTurn);
        TurnEnd::Done(Box::new(response.usage(Usage::new(tokens, tokens, 0))))
    }
}

pub async fn serve(
    script: Script,
    transport: impl ConnectTo<Agent> + 'static,
) -> Result<(), Error> {
    let (crash, crashed) = oneshot::channel();
    let run = Arc::new(Run::new(script, crash));
    let request_run = run.clone();
    let set_model_run = run.clone();
    let cancel_run = run.clone();
    let connection = Agent
        .v1()
        .name("fake-agent")
        .on_receive_request(
            async move |request: SetModel, responder: Responder<Value>, connection| {
                let request = request.into_client_request()?;
                answer(&set_model_run, request, responder, connection)
            },
            agent_client_protocol::on_receive_request!(),
        )
        .on_receive_request(
            async move |request: ClientRequest, responder: Responder<Value>, connection| {
                answer(&request_run, request, responder, connection)
            },
            agent_client_protocol::on_receive_request!(),
        )
        .on_receive_notification(
            async move |_cancel: CancelNotification, _connection| {
                let _ = cancel_run.cancel.unbounded_send(());
                Ok(())
            },
            agent_client_protocol::on_receive_notification!(),
        )
        .connect_to(transport)
        .boxed();
    match future::select(connection, crashed).await {
        Either::Left((served, _)) => served?,
        Either::Right((Ok(number), _)) => {
            return Err(script_failed(format!(
                "Step {number} crashes the fake agent"
            )));
        }
        Either::Right((Err(_), connection)) => connection.await?,
    }
    run.failure().map_or(Ok(()), Err)
}

impl Run {
    fn new(script: Script, crash: oneshot::Sender<usize>) -> Run {
        let numbered = script
            .steps
            .into_iter()
            .enumerate()
            .map(|(index, step)| (index + 1, step));
        let (cancel, cancels) = mpsc::unbounded();
        Run {
            log: script.log,
            log_env: script.log_env,
            state: Mutex::new(State {
                steps: numbered.collect(),
                failure: None,
                crash: Some(crash),
                cwd: None,
                tako: None,
            }),
            cancels: futures::lock::Mutex::new(cancels),
            cancel,
        }
    }

    fn record(&self, request: &ClientRequest) -> Result<(), Error> {
        let Some(log) = &self.log else {
            return Ok(());
        };
        let mut line = json!({ "method": request.method(), "params": request });
        if !self.log_env.is_empty() {
            line["env"] = self.env_values();
        }
        let mut file = OpenOptions::new()
            .create(true)
            .append(true)
            .open(log)
            .map_err(Error::into_internal_error)?;
        file.write_all(format!("{line}\n").as_bytes())
            .map_err(Error::into_internal_error)
    }

    fn env_values(&self) -> Value {
        let values: Map<String, Value> = self
            .log_env
            .iter()
            .map(|name| {
                let value = std::env::var(name).map_or(Value::Null, Value::String);
                (name.clone(), value)
            })
            .collect();
        Value::Object(values)
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn next(&self) -> Option<(usize, Step)> {
        self.state().steps.pop_front()
    }

    fn failure(&self) -> Option<Error> {
        self.state().failure.clone()
    }

    fn fail(&self, responder: Responder<Value>, error: Error) -> Result<(), Error> {
        self.state().failure.get_or_insert(error.clone());
        responder.respond_with_error(error)
    }

    fn crash(&self, number: usize) {
        if let Some(crash) = self.state().crash.take() {
            thread::spawn(move || {
                thread::sleep(SENDS_WHAT_IT_WROTE);
                let _ = crash.send(number);
            });
        }
    }

    fn remember_session(&self, request: &ClientRequest) {
        let cwd = match request {
            ClientRequest::NewSessionRequest(new) => &new.cwd,
            ClientRequest::LoadSessionRequest(load) => &load.cwd,
            ClientRequest::ResumeSessionRequest(resume) => &resume.cwd,
            _ => return,
        };
        let params = serde_json::to_value(request).unwrap_or(Value::Null);
        let mut state = self.state();
        state.cwd = Some(cwd.clone());
        state.tako = TakoServer::read(&params);
    }

    fn write(&self, number: usize, write: &WriteFile) -> Result<(), Error> {
        let cwd = self.state().cwd.clone().ok_or_else(|| {
            script_failed(format!(
                "Step {number} writes a file, but no session has a cwd"
            ))
        })?;
        let path = cwd.join(&write.path);
        fs::write(&path, &write.text).map_err(|error| {
            script_failed(format!(
                "Step {number} can't write {}: {error}",
                path.display()
            ))
        })
    }

    async fn call_tool(&self, number: usize, call: CallTool) -> Result<(), Error> {
        let tako = self.state().tako.clone().ok_or_else(|| {
            script_failed(format!(
                "Step {number} calls a tool, but no session has tako's server"
            ))
        })?;
        let called = tako.call(call).await;
        called.map_err(|error| script_failed(format!("Step {number}: {error}")))
    }

    fn ignore_early_cancels(&self) {
        if let Some(mut cancels) = self.cancels.try_lock() {
            while cancels.try_recv().is_ok() {}
        }
    }

    async fn wait_for_cancel(&self) {
        self.cancels.lock().await.next().await;
    }
}

fn answer(
    run: &Arc<Run>,
    request: ClientRequest,
    responder: Responder<Value>,
    connection: ConnectionTo<Client>,
) -> Result<(), Error> {
    if let Some(failure) = run.failure() {
        return responder.respond_with_error(failure);
    }
    if let Err(error) = run.record(&request) {
        return run.fail(responder, error);
    }
    let method = request.method().to_string();
    let Some((number, step)) = run.next() else {
        let error = script_failed(format!(
            "The script has ended, but the fake agent got {method}"
        ));
        return run.fail(responder, error);
    };
    match step {
        Step::Expect(expect) if expect.method.name() == method => {
            exchange(run, number, &expect, request, responder, connection)
        }
        Step::Crash => {
            run.crash(number);
            Ok(())
        }
        step => run.fail(responder, unexpected(number, &step, &method)),
    }
}

fn exchange(
    run: &Arc<Run>,
    number: usize,
    expect: &Expect,
    request: ClientRequest,
    responder: Responder<Value>,
    connection: ConnectionTo<Client>,
) -> Result<(), Error> {
    if let Some(error) = params_mismatch(number, expect, &request) {
        return run.fail(responder, error);
    }
    run.remember_session(&request);
    for update in &expect.updates {
        notify(&connection, &SessionId::new(SESSION_ID), update.clone())?;
    }
    if let Some(error) = &expect.error {
        return responder.respond_with_error(error.clone().into_error());
    }
    match request {
        ClientRequest::PromptRequest(prompt) => {
            run.ignore_early_cancels();
            let turn = run_turn(
                run.clone(),
                prompt.session_id,
                responder,
                connection.clone(),
            );
            connection.spawn(turn)
        }
        request => respond(responder, reply(expect, &request)?),
    }
}

fn params_mismatch(number: usize, expect: &Expect, request: &ClientRequest) -> Option<Error> {
    let expected = expect.params.as_ref()?.as_object()?;
    let got = serde_json::to_value(request).unwrap_or(Value::Null);
    let differs = expected
        .iter()
        .any(|(key, value)| got.get(key) != Some(value));
    differs.then(|| {
        script_failed(format!(
            "Step {number} expects {} with {}, but the fake agent got {got}",
            expect.method.name(),
            Value::Object(expected.clone())
        ))
    })
}

fn reply(expect: &Expect, request: &ClientRequest) -> Result<Value, Error> {
    let mut reply = default_reply(expect.method, request)?;
    if let (Value::Object(fields), Some(Value::Object(extra))) = (&mut reply, &expect.reply) {
        fields.extend(extra.clone());
    }
    Ok(reply)
}

fn default_reply(method: Method, request: &ClientRequest) -> Result<Value, Error> {
    match (method, request) {
        (Method::Initialize, ClientRequest::InitializeRequest(initialize)) => {
            serde_json::to_value(InitializeResponse::new(initialize.protocol_version))
                .map_err(Error::into_internal_error)
        }
        (Method::NewSession, _) => Ok(json!({ "sessionId": SESSION_ID })),
        (Method::SetConfigOption, _) => Ok(json!({ "configOptions": [] })),
        _ => Ok(Value::Object(Map::new())),
    }
}

async fn run_turn(
    run: Arc<Run>,
    session: SessionId,
    responder: Responder<Value>,
    connection: ConnectionTo<Client>,
) -> Result<(), Error> {
    match play_turn(&run, &session, &connection).await {
        Ok(TurnEnd::Done(response)) => respond(responder, *response),
        Ok(TurnEnd::Error(error)) => responder.respond_with_error(error),
        Err(error) => run.fail(responder, error),
    }
}

async fn play_turn(
    run: &Run,
    session: &SessionId,
    connection: &ConnectionTo<Client>,
) -> Result<TurnEnd, Error> {
    loop {
        let Some((number, step)) = run.next() else {
            return Err(script_failed(
                "The script ended inside a turn. End the turn with end_turn or error.".to_string(),
            ));
        };
        match step {
            Step::Text(text) => notify(connection, session, agent_text(text))?,
            Step::Send(update) => notify(connection, session, update)?,
            Step::Handoff(handoff) => notify(connection, session, agent_text(handoff.markdown()))?,
            Step::Write(write) => run.write(number, &write)?,
            Step::WaitForFile(file) => until_there(file).await,
            Step::CallTool(call) => run.call_tool(number, call).await?,
            Step::AskPermission(permission) => ask(connection, session, number, permission).await?,
            Step::ElicitUrl(elicit) => elicit_url(connection, session, number, elicit).await?,
            Step::Error(error) => return Ok(TurnEnd::Error(error.into_error())),
            Step::EndTurnWithTokens(tokens) => return Ok(TurnEnd::with_tokens(tokens)),
            Step::EndTurn => return Ok(TurnEnd::stopped(StopReason::EndTurn)),
            Step::WaitForCancel => {
                run.wait_for_cancel().await;
                return Ok(TurnEnd::stopped(StopReason::Cancelled));
            }
            Step::Crash => {
                run.crash(number);
                future::pending::<()>().await;
            }
            Step::Expect(_) => {
                return Err(unexpected(number, &step, "nothing: the turn is still open"));
            }
        }
    }
}
async fn until_there(file: PathBuf) {
    let (is_there, waits) = oneshot::channel();
    thread::spawn(move || {
        while !file.exists() {
            thread::sleep(LOOKS_FOR_A_FILE_EVERY);
        }
        is_there.send(()).ok();
    });
    waits.await.ok();
}

async fn ask(
    connection: &ConnectionTo<Client>,
    session: &SessionId,
    number: usize,
    permission: Permission,
) -> Result<(), Error> {
    let request =
        RequestPermissionRequest::new(session.clone(), permission.tool_call, offered_options());
    let response = connection.send_request(request).block_task().await?;
    let got = Answer::from_outcome(&response.outcome);
    if got == Some(permission.expect) {
        return Ok(());
    }
    Err(script_failed(format!(
        "Step {number} expects the answer {}, but the fake agent got {:?}",
        permission.expect.name(),
        response.outcome
    )))
}

async fn elicit_url(
    connection: &ConnectionTo<Client>,
    session: &SessionId,
    number: usize,
    elicit: ElicitUrl,
) -> Result<(), Error> {
    let id = format!("fake-elicitation-{number}");
    let scope = ElicitationSessionScope::new(session.clone());
    let mode = ElicitationUrlMode::new(scope, id.clone(), elicit.url);
    let request = CreateElicitationRequest::new(mode, elicit.message);
    let response = connection.send_request(request).block_task().await?;
    let got = elicit_answer(&response.action);
    if got != Some(elicit.expect) {
        return Err(script_failed(format!(
            "Step {number} expects the answer {}, but the fake agent got {:?}",
            elicit.expect.name(),
            response.action
        )));
    }
    if got == Some(ElicitAnswer::Accept) {
        connection.send_notification(CompleteElicitationNotification::new(id))?;
    }
    Ok(())
}

fn elicit_answer(action: &ElicitationAction) -> Option<ElicitAnswer> {
    match action {
        ElicitationAction::Accept(_) => Some(ElicitAnswer::Accept),
        ElicitationAction::Decline => Some(ElicitAnswer::Decline),
        ElicitationAction::Cancel => Some(ElicitAnswer::Cancel),
        _ => None,
    }
}

fn offered_options() -> Vec<PermissionOption> {
    OFFERED_ANSWERS
        .into_iter()
        .filter_map(|answer| {
            let kind = answer.option_kind()?;
            Some(PermissionOption::new(
                answer.option_id(),
                answer.name(),
                kind,
            ))
        })
        .collect()
}

fn notify(
    connection: &ConnectionTo<Client>,
    session: &SessionId,
    update: SessionUpdate,
) -> Result<(), Error> {
    connection.send_notification(SessionNotification::new(session.clone(), update))
}

fn agent_text(text: String) -> SessionUpdate {
    SessionUpdate::AgentMessageChunk(ContentChunk::new(ContentBlock::from(text)))
}

fn respond(responder: Responder<Value>, response: impl Serialize) -> Result<(), Error> {
    let value = serde_json::to_value(response).map_err(Error::into_internal_error)?;
    responder.respond(value)
}

fn unexpected(number: usize, step: &Step, got: &str) -> Error {
    script_failed(format!(
        "Step {number} is {}, but the fake agent got {got}",
        step.name()
    ))
}

fn script_failed(message: String) -> Error {
    Error::new(SCRIPT_FAILED, message)
}

impl ScriptedError {
    fn into_error(self) -> Error {
        let resets_at = self.resets_in_seconds.and_then(|seconds| {
            let resets_at = OffsetDateTime::now_utc() + Duration::from_secs(seconds);
            resets_at.format(&Rfc3339).ok()
        });
        let data = resets_at.map(|resets_at| json!({ "resetsAt": resets_at }));
        Error::new(self.code, self.message).data(data.or(self.data))
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use agent_client_protocol::Channel;

    use super::*;
    use crate::fake_agent::{Turn, one_turn, script_path};

    const WAIT: Duration = Duration::from_secs(10);

    async fn run(script: Script, answer: Answer) -> (Result<(), Error>, Result<Turn, Error>) {
        let (agent_end, client_end) = Channel::duplex();
        let both = futures::future::join(serve(script, agent_end), one_turn(client_end, answer));
        tokio::time::timeout(WAIT, both)
            .await
            .expect("the fake agent and the client still ran after 10 seconds")
    }

    fn message(result: &Result<PromptResponse, Error>) -> String {
        result.as_ref().unwrap_err().message.clone()
    }

    #[tokio::test]
    async fn plays_a_whole_turn_over_an_in_memory_pipe() {
        let script = Script::load(&script_path("every-step.yaml")).unwrap();
        let (served, turn) = run(script, Answer::AllowOnce).await;
        served.unwrap();
        let turn = turn.unwrap();
        assert_eq!(turn.result.unwrap().stop_reason, StopReason::EndTurn);
        assert_eq!(turn.updates.len(), 5);
        assert_eq!(turn.permission_requests.len(), 1);
    }

    #[tokio::test]
    async fn logs_each_request_it_gets() {
        let folder = tempfile::tempdir().unwrap();
        let log = folder.path().join("requests.jsonl");
        let mut script = Script::load(&script_path("every-step.yaml")).unwrap();
        script.log = Some(log.clone());
        let (served, _) = run(script, Answer::AllowOnce).await;
        served.unwrap();
        let lines: Vec<Value> = std::fs::read_to_string(&log)
            .unwrap()
            .lines()
            .map(|line| serde_json::from_str(line).unwrap())
            .collect();
        let methods: Vec<&str> = lines
            .iter()
            .filter_map(|line| line["method"].as_str())
            .collect();
        assert_eq!(methods, ["initialize", "session/new", "session/prompt"]);
        assert!(lines[1]["params"]["cwd"].is_string());
    }

    #[tokio::test]
    async fn fails_loudly_on_a_request_out_of_order() {
        let script = Script::load(&script_path("out-of-order.yaml")).unwrap();
        let (served, turn) = run(script, Answer::AllowOnce).await;
        let expected = "Step 1 is expect session/new, but the fake agent got initialize";
        assert_eq!(served.unwrap_err().message, expected);
        assert_eq!(turn.unwrap_err().message, expected);
    }

    #[tokio::test]
    async fn fails_loudly_on_the_wrong_answer() {
        let script = Script::load(&script_path("wrong-answer.yaml")).unwrap();
        let (served, turn) = run(script, Answer::AllowOnce).await;
        let served = served.unwrap_err().message;
        assert!(
            served.starts_with("Step 4 expects the answer reject_once"),
            "{served}"
        );
        assert_eq!(message(&turn.unwrap().result), served);
    }

    #[tokio::test]
    async fn fails_loudly_when_the_script_ends_inside_a_turn() {
        let script = Script::parse("steps:\n    - expect: initialize\n    - expect: session/new\n    - expect: session/prompt\n    - text: Hi\n").unwrap();
        let (served, turn) = run(script, Answer::AllowOnce).await;
        assert!(served.unwrap_err().message.contains("ended inside a turn"));
        assert!(message(&turn.unwrap().result).contains("ended inside a turn"));
    }

    #[tokio::test]
    async fn fails_loudly_on_an_expect_inside_a_turn() {
        let script = Script::parse("steps:\n    - expect: initialize\n    - expect: session/new\n    - expect: session/prompt\n    - expect: session/prompt\n").unwrap();
        let (served, _) = run(script, Answer::AllowOnce).await;
        assert_eq!(
            served.unwrap_err().message,
            "Step 4 is expect session/prompt, but the fake agent got nothing: the turn is still open"
        );
    }
}
