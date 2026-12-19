use std::collections::VecDeque;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use agent_client_protocol::v1::schema::{
    ClientRequest, ContentBlock, ContentChunk, InitializeResponse, NewSessionResponse,
    PermissionOption, PromptResponse, RequestPermissionRequest, SessionId, SessionNotification,
    SessionUpdate, StopReason,
};
use agent_client_protocol::v1::{ConnectionTo, Responder};
use agent_client_protocol::{Agent, Client, ConnectTo, Error};
use serde::Serialize;
use serde_json::Value;

use super::script::{Answer, Method, OFFERED_ANSWERS, Permission, Script, ScriptedError, Step};

pub const SESSION_ID: &str = "fake-session";

const SCRIPT_FAILED: i32 = -32603;

#[derive(Default)]
struct State {
    steps: VecDeque<(usize, Step)>,
    failure: Option<Error>,
}

struct Run(Mutex<State>);

enum TurnEnd {
    Stop(StopReason),
    Error(Error),
}

pub async fn serve(
    script: Script,
    transport: impl ConnectTo<Agent> + 'static,
) -> Result<(), Error> {
    let run = Arc::new(Run::new(script));
    let handler_run = run.clone();
    Agent
        .v1()
        .name("fake-agent")
        .on_receive_request(
            async move |request: ClientRequest, responder: Responder<Value>, connection| {
                answer(&handler_run, request, responder, connection)
            },
            agent_client_protocol::on_receive_request!(),
        )
        .connect_to(transport)
        .await?;
    run.failure().map_or(Ok(()), Err)
}

impl Run {
    fn new(script: Script) -> Run {
        let numbered = script
            .steps
            .into_iter()
            .enumerate()
            .map(|(index, step)| (index + 1, step));
        Run(Mutex::new(State {
            steps: numbered.collect(),
            failure: None,
        }))
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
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
    let method = request.method().to_string();
    let Some((number, step)) = run.next() else {
        let error = script_failed(format!(
            "The script has ended, but the fake agent got {method}"
        ));
        return run.fail(responder, error);
    };
    match (step, request) {
        (Step::Expect(Method::Initialize), ClientRequest::InitializeRequest(initialize)) => {
            respond(
                responder,
                InitializeResponse::new(initialize.protocol_version),
            )
        }
        (Step::Expect(Method::NewSession), ClientRequest::NewSessionRequest(_)) => {
            respond(responder, NewSessionResponse::new(SESSION_ID))
        }
        (Step::Expect(Method::Prompt), ClientRequest::PromptRequest(prompt)) => {
            let turn = run_turn(
                run.clone(),
                prompt.session_id,
                responder,
                connection.clone(),
            );
            connection.spawn(turn)
        }
        (step, _) => run.fail(responder, unexpected(number, &step, &method)),
    }
}

async fn run_turn(
    run: Arc<Run>,
    session: SessionId,
    responder: Responder<Value>,
    connection: ConnectionTo<Client>,
) -> Result<(), Error> {
    match play_turn(&run, &session, &connection).await {
        Ok(TurnEnd::Stop(reason)) => respond(responder, PromptResponse::new(reason)),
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
            Step::AskPermission(permission) => ask(connection, session, number, permission).await?,
            Step::Error(error) => return Ok(TurnEnd::Error(error.into_error())),
            Step::EndTurn => return Ok(TurnEnd::Stop(StopReason::EndTurn)),
            Step::Expect(_) => {
                return Err(unexpected(number, &step, "nothing: the turn is still open"));
            }
        }
    }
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
        permission.expect.option_id(),
        response.outcome
    )))
}

fn offered_options() -> Vec<PermissionOption> {
    OFFERED_ANSWERS
        .into_iter()
        .filter_map(|answer| {
            let kind = answer.option_kind()?;
            Some(PermissionOption::new(
                answer.option_id(),
                answer.option_id(),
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
        Error::new(self.code, self.message).data(self.data)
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
