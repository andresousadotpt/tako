use std::path::PathBuf;

use agent_client_protocol::schema::ProtocolVersion;
use agent_client_protocol::v1::schema::{
    AgentCapabilities, CancelNotification, ClientCapabilities, ClientSessionCapabilities,
    CloseSessionRequest, CompleteElicitationNotification, ContentBlock, CreateElicitationRequest,
    CreateElicitationResponse, ElicitationCapabilities, ElicitationUrlCapabilities,
    InitializeRequest, LoadSessionRequest, McpServer, NewSessionRequest, NoticeCapabilities,
    PromptRequest, PromptResponse, RequestPermissionRequest, RequestPermissionResponse,
    ResumeSessionRequest, SessionConfigOption, SessionConfigValueId, SessionId, SessionModeState,
    SetSessionConfigOptionRequest, SetSessionModeRequest, SystemPrompt,
};
use agent_client_protocol::v1::{ConnectionTo, Responder};
use agent_client_protocol::{
    Agent, Client, ConnectTo, Error, JsonRpcRequest, JsonRpcResponse, UntypedMessage,
};
use serde_json::{Map, Value, json};
use tokio::sync::{mpsc, oneshot};
use tokio::task::JoinHandle;

use crate::acp::model::model_option;
use crate::acp::older_models::{self, SET_MODEL};

pub const SESSION_UPDATE: &str = "session/update";

pub enum AgentEvent {
    Update(Value),
    ModeTaken,
    Permission(Box<PermissionRequest>),
    SignIn(Box<SignInRequest>),
    SignedIn(String),
}

pub struct SignInRequest {
    pub request: CreateElicitationRequest,
    pub responder: Responder<CreateElicitationResponse>,
}

pub struct PermissionRequest {
    pub request: RequestPermissionRequest,
    pub responder: Responder<RequestPermissionResponse>,
}

pub type Events = mpsc::UnboundedSender<AgentEvent>;

#[derive(Debug, Clone)]
pub struct AcpClient {
    connection: ConnectionTo<Agent>,
}

pub struct Driver {
    close: oneshot::Sender<()>,
    task: JoinHandle<Result<(), Error>>,
}

#[derive(Debug, Clone)]
pub struct AgentSession {
    pub id: SessionId,
    pub config_options: Vec<SessionConfigOption>,
    pub older_models: Option<SessionConfigOption>,
    pub modes: Option<SessionModeState>,
}

impl AgentSession {
    pub fn model_options(&self) -> Vec<SessionConfigOption> {
        let mut options = self.config_options.clone();
        if model_option(&options).is_none() {
            options.extend(self.older_models.clone());
        }
        options
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionSetup {
    pub cwd: PathBuf,
    pub additional_directories: Vec<PathBuf>,
    pub mcp_servers: Vec<McpServer>,
    pub system_prompt: Option<SystemPrompt>,
    pub meta: Map<String, Value>,
}

impl SessionSetup {
    fn meta_to_send(&self) -> Option<Map<String, Value>> {
        (!self.meta.is_empty()).then(|| self.meta.clone())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Restore {
    Load,
    Resume,
    StartAgain,
}

pub async fn connect(
    transport: impl ConnectTo<Client> + 'static,
    events: Events,
) -> Result<(AcpClient, Driver), Error> {
    let (ready, connected) = oneshot::channel();
    let (close, closed) = oneshot::channel::<()>();
    let task = tokio::spawn(drive(transport, events, ready, closed));
    match connected.await {
        Ok(connection) => Ok((AcpClient { connection }, Driver { close, task })),
        Err(_) => Err(task
            .await
            .map_err(Error::into_internal_error)?
            .err()
            .unwrap_or_else(Error::internal_error)),
    }
}

async fn drive(
    transport: impl ConnectTo<Client> + 'static,
    events: Events,
    ready: oneshot::Sender<ConnectionTo<Agent>>,
    closed: oneshot::Receiver<()>,
) -> Result<(), Error> {
    let permissions = events.clone();
    let sign_ins = events.clone();
    let completions = events.clone();
    Client
        .v1()
        .name("takod")
        .on_receive_request(
            async move |request: RequestPermissionRequest, responder, _connection| {
                let asked = PermissionRequest { request, responder };
                let _ = permissions.send(AgentEvent::Permission(Box::new(asked)));
                Ok(())
            },
            agent_client_protocol::on_receive_request!(),
        )
        .on_receive_request(
            async move |request: CreateElicitationRequest, responder, _connection| {
                let asked = SignInRequest { request, responder };
                let _ = sign_ins.send(AgentEvent::SignIn(Box::new(asked)));
                Ok(())
            },
            agent_client_protocol::on_receive_request!(),
        )
        .on_receive_notification(
            async move |complete: CompleteElicitationNotification, _connection| {
                let id = complete.elicitation_id.0.to_string();
                let _ = completions.send(AgentEvent::SignedIn(id));
                Ok(())
            },
            agent_client_protocol::on_receive_notification!(),
        )
        .on_receive_notification(
            async move |message: UntypedMessage, _connection| {
                forward(&events, message);
                Ok(())
            },
            agent_client_protocol::on_receive_notification!(),
        )
        .connect_with(transport, async move |connection: ConnectionTo<Agent>| {
            let _ = ready.send(connection);
            let _ = closed.await;
            Ok(())
        })
        .await
}

fn forward(events: &Events, message: UntypedMessage) {
    if message.method != SESSION_UPDATE {
        tracing::debug!(
            method = message.method,
            "ignored a notification from an agent"
        );
        return;
    }
    if let Some(update) = message.params.get("update") {
        let _ = events.send(AgentEvent::Update(update.clone()));
    }
}

impl Driver {
    pub async fn close(self) {
        let _ = self.close.send(());
        let _ = self.task.await;
    }
}

impl AcpClient {
    pub async fn initialize(&self) -> Result<AgentCapabilities, Error> {
        let initialize =
            InitializeRequest::new(ProtocolVersion::V1).client_capabilities(client_capabilities());
        let response = self
            .connection
            .send_request(initialize)
            .block_task()
            .await?;
        Ok(response.agent_capabilities)
    }

    pub async fn new_session(&self, setup: &SessionSetup) -> Result<AgentSession, Error> {
        let request = NewSessionRequest::new(setup.cwd.clone())
            .additional_directories(setup.additional_directories.clone())
            .mcp_servers(setup.mcp_servers.clone())
            .system_prompt(setup.system_prompt.clone())
            .meta(setup.meta_to_send());
        let (response, older_models) = self.open(request).await?;
        Ok(AgentSession {
            id: response.session_id,
            config_options: response.config_options.unwrap_or_default(),
            older_models,
            modes: response.modes,
        })
    }

    async fn open<R: JsonRpcRequest>(
        &self,
        request: R,
    ) -> Result<(R::Response, Option<SessionConfigOption>), Error> {
        let untyped = request.to_untyped_message()?;
        let answer = self.connection.send_request(untyped).block_task().await?;
        let older_models = older_models::as_an_option(&answer);
        let response = R::Response::from_json(request.method(), answer)?;
        Ok((response, older_models))
    }

    pub async fn set_older_model(&self, session: &SessionId, model: &str) -> Result<(), Error> {
        let params = json!({ "sessionId": session, "modelId": model });
        let request = UntypedMessage::new(SET_MODEL, params)?;
        self.connection.send_request(request).block_task().await?;
        Ok(())
    }

    pub async fn set_config_option(
        &self,
        session: &SessionId,
        option: &str,
        value: &str,
    ) -> Result<Vec<SessionConfigOption>, Error> {
        let request = SetSessionConfigOptionRequest::new(
            session.clone(),
            option.to_string(),
            SessionConfigValueId::new(value.to_string()),
        );
        let response = self.connection.send_request(request).block_task().await?;
        Ok(response.config_options)
    }

    pub async fn set_mode(&self, session: &SessionId, mode: &str) -> Result<(), Error> {
        let request = SetSessionModeRequest::new(session.clone(), mode.to_string());
        self.connection.send_request(request).block_task().await?;
        Ok(())
    }

    pub fn send_prompt(
        &self,
        session: &SessionId,
        text: &str,
    ) -> impl Future<Output = Result<PromptResponse, Error>> + use<> {
        let request = PromptRequest::new(session.clone(), vec![ContentBlock::from(text)]);
        self.connection.send_request(request).block_task()
    }

    pub fn cancel(&self, session: &SessionId) -> Result<(), Error> {
        self.connection
            .send_notification(CancelNotification::new(session.clone()))
    }

    pub async fn close_session(&self, session: &SessionId) -> Result<(), Error> {
        let request = CloseSessionRequest::new(session.clone());
        self.connection.send_request(request).block_task().await?;
        Ok(())
    }

    pub async fn restore(
        &self,
        capabilities: &AgentCapabilities,
        session: &SessionId,
        setup: &SessionSetup,
    ) -> Result<Option<AgentSession>, Error> {
        match restore_kind(capabilities) {
            Restore::Load => self.load(session, setup).await.map(Some),
            Restore::Resume => self.resume(session, setup).await.map(Some),
            Restore::StartAgain => Ok(None),
        }
    }

    async fn load(&self, session: &SessionId, setup: &SessionSetup) -> Result<AgentSession, Error> {
        let request = LoadSessionRequest::new(session.clone(), setup.cwd.clone())
            .additional_directories(setup.additional_directories.clone())
            .mcp_servers(setup.mcp_servers.clone())
            .system_prompt(setup.system_prompt.clone())
            .meta(setup.meta_to_send());
        let (response, older_models) = self.open(request).await?;
        Ok(AgentSession {
            id: session.clone(),
            config_options: response.config_options.unwrap_or_default(),
            older_models,
            modes: response.modes,
        })
    }

    async fn resume(
        &self,
        session: &SessionId,
        setup: &SessionSetup,
    ) -> Result<AgentSession, Error> {
        let request = ResumeSessionRequest::new(session.clone(), setup.cwd.clone())
            .additional_directories(setup.additional_directories.clone())
            .mcp_servers(setup.mcp_servers.clone())
            .system_prompt(setup.system_prompt.clone())
            .meta(setup.meta_to_send());
        let (response, older_models) = self.open(request).await?;
        Ok(AgentSession {
            id: session.clone(),
            config_options: response.config_options.unwrap_or_default(),
            older_models,
            modes: response.modes,
        })
    }
}

fn client_capabilities() -> ClientCapabilities {
    let notices = ClientSessionCapabilities::new().notices(NoticeCapabilities::new());
    let elicitation = ElicitationCapabilities::new().url(ElicitationUrlCapabilities::new());
    ClientCapabilities::new()
        .session(notices)
        .elicitation(elicitation)
}

pub fn restore_kind(capabilities: &AgentCapabilities) -> Restore {
    if capabilities.load_session {
        Restore::Load
    } else if capabilities.session_capabilities.resume.is_some() {
        Restore::Resume
    } else {
        Restore::StartAgain
    }
}

pub fn takes_additional_directories(capabilities: &AgentCapabilities) -> bool {
    capabilities
        .session_capabilities
        .additional_directories
        .is_some()
}

pub fn can_close(capabilities: &AgentCapabilities) -> bool {
    capabilities.session_capabilities.close.is_some()
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use agent_client_protocol::Channel;
    use agent_client_protocol::v1::schema::{
        ElicitationAcceptAction, ElicitationAction, ElicitationMode, StopReason,
    };
    use tako_testkit::fake_agent::{self, Script};
    use tokio::task::JoinHandle;

    use super::*;

    const WAIT: Duration = Duration::from_secs(10);

    struct Fake {
        client: AcpClient,
        events: mpsc::UnboundedReceiver<AgentEvent>,
        served: JoinHandle<Result<(), Error>>,
        _driver: Driver,
    }

    async fn fake(steps: &str) -> Fake {
        let script = Script::parse(&format!("steps:\n{steps}")).unwrap();
        let (agent_end, client_end) = Channel::duplex();
        let served = tokio::spawn(fake_agent::serve(script, agent_end));
        let (sender, events) = mpsc::unbounded_channel();
        let (client, driver) = connect(client_end, sender).await.unwrap();
        Fake {
            client,
            events,
            served,
            _driver: driver,
        }
    }

    async fn within<T>(work: impl Future<Output = T>) -> T {
        tokio::time::timeout(WAIT, work)
            .await
            .expect("the fake agent still ran after 10 seconds")
    }

    fn setup() -> SessionSetup {
        SessionSetup {
            cwd: PathBuf::from("/repos/api"),
            additional_directories: Vec::new(),
            mcp_servers: Vec::new(),
            system_prompt: None,
            meta: Map::new(),
        }
    }

    const SETUP_PARAMS: &str = concat!(
        "              mcpServers: [{ type: http, name: tako, url: \"http://127.0.0.1:49152/mcp\", headers: [{ name: Authorization, value: Bearer token }] }]\n",
        "              systemPrompt: { mode: append, content: [{ type: text, text: Search tako first. }] }\n",
    );

    fn with_tako() -> SessionSetup {
        let address = "127.0.0.1:49152".parse().unwrap();
        let prompt = SystemPrompt::new(vec![ContentBlock::from("Search tako first.")]);
        SessionSetup {
            mcp_servers: vec![crate::mcp::entry::http_entry(address, "token")],
            system_prompt: Some(prompt),
            meta: Map::new(),
            ..setup()
        }
    }

    #[tokio::test]
    async fn sends_takos_server_and_the_system_prompt_on_session_new() {
        let fake = fake(&format!(
            "    - expect:\n          method: session/new\n          params:\n{SETUP_PARAMS}"
        ))
        .await;
        within(fake.client.new_session(&with_tako())).await.unwrap();
    }

    #[tokio::test]
    async fn reads_the_capabilities_and_config_options() {
        let fake = fake(concat!(
            "    - expect:\n",
            "          method: initialize\n",
            "          reply: { agentCapabilities: { loadSession: true, sessionCapabilities: { close: {} } } }\n",
            "    - expect:\n",
            "          method: session/new\n",
            "          params: { cwd: /repos/api }\n",
            "          reply:\n",
            "              configOptions:\n",
            "                  - { id: mode, name: Mode, type: select, currentValue: agent, options: [{ value: agent, name: Agent }] }\n",
        ))
        .await;
        let capabilities = within(fake.client.initialize()).await.unwrap();
        assert!(capabilities.load_session);
        assert!(can_close(&capabilities));
        let session = within(fake.client.new_session(&setup())).await.unwrap();
        assert_eq!(session.id.0.as_ref(), fake_agent::SESSION_ID);
        assert_eq!(session.config_options[0].id.0.as_ref(), "mode");
    }

    #[tokio::test]
    async fn offers_notices_and_url_elicitation() {
        let fake = fake(concat!(
            "    - expect:\n",
            "          method: initialize\n",
            "          params: { clientCapabilities: { fs: { readTextFile: false, writeTextFile: false }, terminal: false, session: { notices: {} }, auth: { terminal: false }, elicitation: { url: {} } } }\n",
        ))
        .await;
        within(fake.client.initialize()).await.unwrap();
    }

    #[tokio::test]
    async fn sets_a_config_option() {
        let fake = fake(concat!(
            "    - expect: session/new\n",
            "    - expect:\n",
            "          method: session/set_config_option\n",
            "          params: { configId: mode, value: workspace-write }\n",
        ))
        .await;
        let session = within(fake.client.new_session(&setup())).await.unwrap();
        within(
            fake.client
                .set_config_option(&session.id, "mode", "workspace-write"),
        )
        .await
        .unwrap();
    }

    #[tokio::test]
    async fn the_wrong_config_value_fails_the_script() {
        let fake = fake(concat!(
            "    - expect: session/new\n",
            "    - expect:\n",
            "          method: session/set_config_option\n",
            "          params: { value: workspace-write }\n",
        ))
        .await;
        let session = within(fake.client.new_session(&setup())).await.unwrap();
        let error = within(fake.client.set_config_option(&session.id, "mode", "agent"))
            .await
            .unwrap_err();
        assert!(
            error.message.starts_with("Step 2 expects"),
            "{}",
            error.message
        );
    }

    #[tokio::test]
    async fn passes_each_update_on_as_the_agent_sent_it() {
        let mut fake = fake(concat!(
            "    - expect: session/new\n",
            "    - expect: session/prompt\n",
            "    - send: { sessionUpdate: plan, entries: [] }\n",
            "    - end_turn\n",
        ))
        .await;
        let session = within(fake.client.new_session(&setup())).await.unwrap();
        let response = within(fake.client.send_prompt(&session.id, "Plan it"))
            .await
            .unwrap();
        assert_eq!(response.stop_reason, StopReason::EndTurn);
        let Some(AgentEvent::Update(update)) = fake.events.recv().await else {
            panic!("expected an update");
        };
        assert_eq!(
            update,
            serde_json::json!({"sessionUpdate": "plan", "entries": []})
        );
    }

    #[tokio::test]
    async fn passes_a_url_elicitation_on_and_then_its_completion() {
        let mut fake = fake(concat!(
            "    - expect: session/new\n",
            "    - expect: session/prompt\n",
            "    - elicit_url: { url: \"https://auth.example.com/authorize\", message: Authenticate with MCP server linear, expect: accept }\n",
            "    - end_turn\n",
        ))
        .await;
        let session = within(fake.client.new_session(&setup())).await.unwrap();
        let client = fake.client.clone();
        let turn = tokio::spawn(async move { client.send_prompt(&session.id, "Run").await });
        let Some(AgentEvent::SignIn(asked)) = within(fake.events.recv()).await else {
            panic!("expected a sign-in");
        };
        let ElicitationMode::Url(mode) = &asked.request.mode else {
            panic!("expected url mode");
        };
        assert_eq!(mode.url, "https://auth.example.com/authorize");
        assert_eq!(asked.request.message, "Authenticate with MCP server linear");
        let accept = ElicitationAction::Accept(ElicitationAcceptAction::new());
        asked
            .responder
            .respond(CreateElicitationResponse::new(accept))
            .unwrap();
        let Some(AgentEvent::SignedIn(id)) = within(fake.events.recv()).await else {
            panic!("expected the sign-in to complete");
        };
        assert_eq!(id, mode.elicitation_id.0.as_ref());
        let response = within(turn).await.unwrap().unwrap();
        assert_eq!(response.stop_reason, StopReason::EndTurn);
    }

    #[tokio::test]
    async fn a_cancel_right_after_the_prompt_ends_the_turn() {
        let fake = fake(concat!(
            "    - expect: session/new\n",
            "    - expect: session/prompt\n",
            "    - wait_for_cancel\n",
        ))
        .await;
        let session = within(fake.client.new_session(&setup())).await.unwrap();
        let answering = fake.client.send_prompt(&session.id, "Run");
        fake.client.cancel(&session.id).unwrap();
        let response = within(answering).await.unwrap();
        assert_eq!(response.stop_reason, StopReason::Cancelled);
    }

    #[tokio::test]
    async fn the_fake_agent_ignores_a_cancel_before_the_prompt() {
        let fake = fake(concat!(
            "    - expect: session/new\n",
            "    - expect: session/prompt\n",
            "    - wait_for_cancel\n",
        ))
        .await;
        let session = within(fake.client.new_session(&setup())).await.unwrap();
        fake.client.cancel(&session.id).unwrap();
        let mut answering = Box::pin(fake.client.send_prompt(&session.id, "Run"));
        let early = tokio::time::timeout(Duration::from_millis(200), &mut answering).await;
        assert!(early.is_err());
        fake.client.cancel(&session.id).unwrap();
        let response = within(answering).await.unwrap();
        assert_eq!(response.stop_reason, StopReason::Cancelled);
    }

    #[tokio::test]
    async fn a_crash_ends_the_fake_agent() {
        let fake = fake(concat!(
            "    - expect: session/new\n",
            "    - expect: session/prompt\n",
            "    - crash\n",
        ))
        .await;
        let session = within(fake.client.new_session(&setup())).await.unwrap();
        let client = fake.client.clone();
        let id = session.id.clone();
        tokio::spawn(async move { client.send_prompt(&id, "Run").await });
        let served = within(fake.served).await.unwrap();
        assert_eq!(served.unwrap_err().message, "Step 3 crashes the fake agent");
    }

    async fn restore_with(initialize_reply: &str, expect: &str) -> (Restore, bool) {
        let fake = fake(&format!(
            "    - expect:\n          method: initialize\n          reply: {initialize_reply}\n{expect}"
        ))
        .await;
        let capabilities = within(fake.client.initialize()).await.unwrap();
        let session = SessionId::new("old-session");
        let restored = within(fake.client.restore(&capabilities, &session, &setup()))
            .await
            .unwrap();
        (restore_kind(&capabilities), restored.is_some())
    }

    #[tokio::test]
    async fn loads_an_agent_session_when_the_agent_can() {
        let restore = restore_with(
            "{ agentCapabilities: { loadSession: true, sessionCapabilities: { resume: {} } } }",
            "    - expect:\n          method: session/load\n          params: { sessionId: old-session }\n",
        )
        .await;
        assert_eq!(restore, (Restore::Load, true));
    }

    #[tokio::test]
    async fn sends_the_additional_directories_when_the_agent_takes_them() {
        let fake = fake(concat!(
            "    - expect:\n",
            "          method: initialize\n",
            "          reply: { agentCapabilities: { sessionCapabilities: { additionalDirectories: {} } } }\n",
            "    - expect:\n",
            "          method: session/new\n",
            "          params: { cwd: /repos/api, additionalDirectories: [/repos/web] }\n",
        ))
        .await;
        let capabilities = within(fake.client.initialize()).await.unwrap();
        assert!(takes_additional_directories(&capabilities));
        let setup = SessionSetup {
            additional_directories: vec![PathBuf::from("/repos/web")],
            ..setup()
        };
        within(fake.client.new_session(&setup)).await.unwrap();
    }

    #[tokio::test]
    async fn sends_meta_on_session_new() {
        let fake = fake(
            "    - expect:\n          method: session/new\n          params: { _meta: { claudeCode: { options: { disallowedTools: [\"Bash(git push *)\"] } } } }\n",
        )
        .await;
        let meta = serde_json::json!({"claudeCode": {"options": {"disallowedTools": ["Bash(git push *)"]}}});
        let setup = SessionSetup {
            meta: meta.as_object().cloned().unwrap_or_default(),
            ..setup()
        };
        within(fake.client.new_session(&setup)).await.unwrap();
    }

    #[tokio::test]
    async fn sends_takos_server_and_the_system_prompt_on_session_load() {
        let fake = fake(&format!(
            "    - expect:\n          method: initialize\n          reply: {{ agentCapabilities: {{ loadSession: true }} }}\n    - expect:\n          method: session/load\n          params:\n{SETUP_PARAMS}"
        ))
        .await;
        let capabilities = within(fake.client.initialize()).await.unwrap();
        let session = SessionId::new("old-session");
        let restored = within(fake.client.restore(&capabilities, &session, &with_tako()))
            .await
            .unwrap();
        assert!(restored.is_some());
    }

    #[tokio::test]
    async fn resumes_when_the_agent_cant_load() {
        let restore = restore_with(
            "{ agentCapabilities: { sessionCapabilities: { resume: {} } } }",
            "    - expect:\n          method: session/resume\n          params: { sessionId: old-session }\n",
        )
        .await;
        assert_eq!(restore, (Restore::Resume, true));
    }

    #[tokio::test]
    async fn starts_again_when_the_agent_can_neither_load_nor_resume() {
        let restore = restore_with("{}", "").await;
        assert_eq!(restore, (Restore::StartAgain, false));
    }
}
