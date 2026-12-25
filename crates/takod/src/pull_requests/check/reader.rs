use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use agent_client_protocol::Error;
use agent_client_protocol::v1::schema::{
    AgentCapabilities, PermissionOptionId, RequestPermissionOutcome, RequestPermissionResponse,
    SelectedPermissionOutcome, SessionId,
};
use serde_json::Value;
use tokio::sync::{mpsc, oneshot};
use tokio::time::sleep;

use crate::acp::client::{self, AcpClient, AgentEvent, PermissionRequest};
use crate::acp::permission::Decision;
use crate::arms::gate::ArmGate;
use crate::arms::model as arm_model;
use crate::arms::modes::{ArmModes, Reaction};
use crate::arms::runner::{self, ArmSpec, Launched};
use crate::arms::temp;
use crate::daemon::Daemon;
use crate::mcp::entry::TakoSetup;
use crate::trust_methods;

const LIMIT: Duration = Duration::from_secs(300);
const MAX_ANSWER: usize = 1_000_000;
const MESSAGE: &str = "agent_message_chunk";

#[derive(Debug, PartialEq, Eq)]
pub enum Read {
    Answered(String),
    Failed(String),
    Stopped,
}

struct Reader<'a> {
    daemon: &'a Arc<Daemon>,
    spec: &'a ArmSpec,
    worktree: &'a Path,
    client: AcpClient,
    gate: ArmGate,
}

pub async fn ask(
    daemon: &Arc<Daemon>,
    mut spec: ArmSpec,
    prompt: &str,
    stop: oneshot::Receiver<()>,
) -> Read {
    let folder = spec.temp.clone();
    let read = start_and_ask(daemon, &mut spec, prompt, stop).await;
    temp::remove(&folder);
    read.unwrap_or_else(Read::Failed)
}

async fn start_and_ask(
    daemon: &Arc<Daemon>,
    spec: &mut ArmSpec,
    prompt: &str,
    stop: oneshot::Receiver<()>,
) -> Result<Read, String> {
    temp::create(&spec.temp).map_err(|error| error.to_string())?;
    let worktree = spec.workplace.worktree().to_path_buf();
    let plan = trust_methods::arm::fit_plan_quietly(daemon, spec, &worktree)
        .await
        .map_err(|failure| failure.message)?;
    let launched = runner::launch(daemon, spec, &plan, &worktree);
    let Launched {
        gate,
        process,
        streams,
    } = launched.map_err(|failure| failure.message)?;
    let (sender, events) = mpsc::unbounded_channel();
    let connected = client::connect(streams, sender).await;
    let (client, driver) = match connected {
        Ok(connected) => connected,
        Err(error) => {
            process.stop().await;
            return Err(shown(error));
        }
    };
    let reader = Reader {
        daemon,
        spec,
        worktree: &worktree,
        client,
        gate: gate.with_nobody_there(),
    };
    let read = tokio::select! {
        _ = stop => Ok(Read::Stopped),
        answered = reader.converse(prompt, events) => answered.map(Read::Answered),
        () = process.exited() => Err("the agent stopped".to_string()),
        () = sleep(LIMIT) => Err("the agent took too long".to_string()),
    };
    driver.close().await;
    process.stop().await;
    read
}

impl Reader<'_> {
    async fn converse(
        &self,
        prompt: &str,
        mut events: mpsc::UnboundedReceiver<AgentEvent>,
    ) -> Result<String, String> {
        let capabilities = self.client.initialize().await.map_err(shown)?;
        let (id, mut modes) = self.open(&capabilities).await?;
        while events.try_recv().is_ok() {}
        let mut answer = String::new();
        let prompting = self.client.prompt(&id, prompt);
        tokio::pin!(prompting);
        loop {
            tokio::select! {
                biased;
                Some(event) = events.recv() => self.take(event, &mut modes, &mut answer)?,
                ended = &mut prompting => {
                    ended.map_err(shown)?;
                    break;
                }
            }
        }
        while let Ok(event) = events.try_recv() {
            self.take(event, &mut modes, &mut answer)?;
        }
        Ok(answer)
    }

    async fn open(
        &self,
        capabilities: &AgentCapabilities,
    ) -> Result<(SessionId, ArmModes), String> {
        let setup = runner::session_setup(
            self.spec,
            self.worktree,
            capabilities,
            &TakoSetup::default(),
        );
        let session = self.client.new_session(&setup).await.map_err(shown)?;
        let (id, options) = (session.id.clone(), session.config_options.clone());
        let spec = self.spec;
        let modes = ArmModes::start(&spec.shown_name, spec.modes.clone(), session, spec.mode)
            .map_err(|not_offered| not_offered.0)?;
        if modes.mode() != Some(spec.mode) {
            return Err("the agent sets its own mode".to_string());
        }
        runner::set_mode(&self.client, &id, modes.choice())
            .await
            .map_err(shown)?;
        arm_model::apply(&self.client, &id, &spec.shown_name, &spec.model, options)
            .await
            .map_err(|_| "the agent doesn't take the model".to_string())?;
        Ok((id, modes))
    }

    fn take(
        &self,
        event: AgentEvent,
        modes: &mut ArmModes,
        answer: &mut String,
    ) -> Result<(), String> {
        match event {
            AgentEvent::Update(update) => {
                let reaction = modes.react(&update);
                if reaction == Reaction::SetBack || modes.mode() != Some(self.spec.mode) {
                    return Err("the agent left Read only mode".to_string());
                }
                answer.push_str(said(&update));
                if answer.len() > MAX_ANSWER {
                    return Err("the answer is too long".to_string());
                }
            }
            AgentEvent::Permission(request) => self.reply(*request, modes),
            AgentEvent::SignIn(_) => return Err("the agent asks you to sign in".to_string()),
            AgentEvent::SignedIn(_) => {}
        }
        Ok(())
    }

    fn reply(&self, asked: PermissionRequest, modes: &ArmModes) {
        let PermissionRequest { request, responder } = asked;
        let outcome = match self.gate.decide(self.daemon, modes, &request) {
            Decision::Answer(option) => selected(option),
            Decision::Ask | Decision::Cancel => RequestPermissionOutcome::Cancelled,
        };
        if let Err(error) = responder.respond(RequestPermissionResponse::new(outcome)) {
            tracing::warn!(%error, "can't answer a request of the summary check");
        }
    }
}

fn selected(option: PermissionOptionId) -> RequestPermissionOutcome {
    RequestPermissionOutcome::Selected(SelectedPermissionOutcome::new(option))
}

fn said(update: &Value) -> &str {
    let is_a_message = update["sessionUpdate"] == MESSAGE;
    let text = update.pointer("/content/text").and_then(Value::as_str);
    text.filter(|_| is_a_message).unwrap_or_default()
}

fn shown(error: Error) -> String {
    error.message
}
