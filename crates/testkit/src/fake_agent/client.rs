use std::mem;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};

use agent_client_protocol::schema::ProtocolVersion;
use agent_client_protocol::v1::schema::{
    ContentBlock, InitializeRequest, NewSessionRequest, PromptRequest, PromptResponse,
    RequestPermissionOutcome, RequestPermissionRequest, RequestPermissionResponse,
    SelectedPermissionOutcome, SessionNotification, SessionUpdate,
};
use agent_client_protocol::v1::{ConnectionTo, Responder};
use agent_client_protocol::{Agent, Client, ConnectTo, Error};

use super::script::Answer;

#[derive(Debug)]
pub struct Turn {
    pub updates: Vec<SessionUpdate>,
    pub permission_requests: Vec<RequestPermissionRequest>,
    pub result: Result<PromptResponse, Error>,
}

#[derive(Default)]
struct Seen {
    updates: Vec<SessionUpdate>,
    permission_requests: Vec<RequestPermissionRequest>,
}

type Shared = Arc<Mutex<Seen>>;

pub async fn one_turn(
    transport: impl ConnectTo<Client> + 'static,
    answer: Answer,
) -> Result<Turn, Error> {
    let seen = Shared::default();
    let updates = seen.clone();
    let requests = seen.clone();
    let result = Client
        .v1()
        .name("fake-agent-test-client")
        .on_receive_notification(
            async move |notification: SessionNotification, _connection| {
                lock(&updates).updates.push(notification.update);
                Ok(())
            },
            agent_client_protocol::on_receive_notification!(),
        )
        .on_receive_request(
            async move |request: RequestPermissionRequest,
                        responder: Responder<RequestPermissionResponse>,
                        _connection| {
                lock(&requests).permission_requests.push(request);
                responder.respond(RequestPermissionResponse::new(outcome(answer)))
            },
            agent_client_protocol::on_receive_request!(),
        )
        .connect_with(transport, prompt_once)
        .await?;
    let mut seen = lock(&seen);
    Ok(Turn {
        updates: mem::take(&mut seen.updates),
        permission_requests: mem::take(&mut seen.permission_requests),
        result,
    })
}

async fn prompt_once(
    connection: ConnectionTo<Agent>,
) -> Result<Result<PromptResponse, Error>, Error> {
    connection
        .send_request(InitializeRequest::new(ProtocolVersion::V1))
        .block_task()
        .await?;
    let session = connection
        .send_request(NewSessionRequest::new(PathBuf::from("/")))
        .block_task()
        .await?;
    let prompt = PromptRequest::new(session.session_id, vec![ContentBlock::from("Fix the bug")]);
    Ok(connection.send_request(prompt).block_task().await)
}

fn outcome(answer: Answer) -> RequestPermissionOutcome {
    match answer {
        Answer::Cancelled => RequestPermissionOutcome::Cancelled,
        _ => RequestPermissionOutcome::Selected(SelectedPermissionOutcome::new(answer.option_id())),
    }
}

fn lock(seen: &Shared) -> std::sync::MutexGuard<'_, Seen> {
    seen.lock().unwrap_or_else(PoisonError::into_inner)
}
