use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use agent_client_protocol::Error;
use agent_client_protocol::v1::schema::{
    PermissionOptionId, RequestPermissionOutcome, RequestPermissionResponse,
    SelectedPermissionOutcome, SessionId,
};
use serde_json::Value;
use tako_protocol::arm::ArmId;
use tokio::sync::mpsc;
use tokio::time::timeout;

use super::gate::ArmGate;
use super::model as arm_model;
use super::modes::{ArmModes, Reaction};
use super::runner::{self, ArmSpec, Launched};
use super::temp;
use super::workplace;
use crate::acp::client::{self, AcpClient, AgentEvent, Driver, PermissionRequest};
use crate::acp::permission::Decision;
use crate::acp::process::AgentProcess;
use crate::daemon::Daemon;
use crate::mcp::entry::TakoSetup;
use crate::trust_methods;

const ITS_PIPES_CLOSE_FIRST: Duration = Duration::from_millis(200);
const MAX_ANSWER: usize = 1_000_000;
const MESSAGE: &str = "agent_message_chunk";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SideJob {
    GhostPrediction,
    SummaryCheck,
    PracticeWords,
    MemoryCleanup,
}

impl SideJob {
    fn name_in_the_usage_log(self) -> ArmId {
        let name = match self {
            SideJob::GhostPrediction => "ghost_prediction",
            SideJob::SummaryCheck => "summary_check",
            SideJob::PracticeWords => "practice_words",
            SideJob::MemoryCleanup => "memory_cleanup",
        };
        ArmId(name.to_string())
    }
}

pub struct SideAgent {
    process: AgentProcess,
    driver: Driver,
    talk: Talk,
}

struct Talk {
    daemon: Arc<Daemon>,
    spec: ArmSpec,
    folder: PathBuf,
    job: SideJob,
    client: AcpClient,
    gate: ArmGate,
    events: mpsc::UnboundedReceiver<AgentEvent>,
    open: Option<Open>,
}

struct Open {
    id: SessionId,
    modes: ArmModes,
}

impl SideAgent {
    pub async fn launch(
        daemon: &Arc<Daemon>,
        spec: ArmSpec,
        job: SideJob,
    ) -> Result<SideAgent, String> {
        let temp = spec.temp.clone();
        let launched = launch(daemon, spec, job).await;
        if launched.is_err() {
            temp::remove(&temp);
        }
        launched
    }

    pub async fn ask(&mut self, prompt: &str) -> Result<String, String> {
        let stopped = format!("{} stopped", self.talk.spec.shown_name);
        let answered = tokio::select! {
            answered = self.talk.ask(prompt) => answered,
            () = self.process.exited() => return Err(stopped),
        };
        let has_stopped = answered.is_err() && self.exits_now().await;
        if has_stopped { Err(stopped) } else { answered }
    }

    async fn exits_now(&self) -> bool {
        timeout(ITS_PIPES_CLOSE_FIRST, self.process.exited())
            .await
            .is_ok()
    }

    pub async fn stop(self) {
        self.driver.close().await;
        self.process.stop().await;
        temp::remove(&self.talk.spec.temp);
    }
}

async fn launch(
    daemon: &Arc<Daemon>,
    mut spec: ArmSpec,
    job: SideJob,
) -> Result<SideAgent, String> {
    temp::create(&spec.temp).map_err(|error| error.to_string())?;
    let folder = spec.workplace.folder().to_path_buf();
    let plan = match job {
        SideJob::PracticeWords | SideJob::MemoryCleanup => {
            temp::create(&folder).map_err(|error| error.to_string())?;
            spec.start_plan().map_err(|failure| failure.message)?
        }
        SideJob::GhostPrediction | SideJob::SummaryCheck => {
            workplace::list_the_plain_ones(daemon, &spec).await?;
            trust_methods::arm::fit_plan_quietly(daemon, &spec, &folder)
                .await
                .map_err(|failure| failure.message)?
        }
    };
    let Launched {
        gate,
        process,
        streams,
    } = runner::launch(daemon, &mut spec, &plan, &folder).map_err(|failure| failure.message)?;
    let (sender, events) = mpsc::unbounded_channel();
    let (client, driver) = match client::connect(streams, sender).await {
        Ok(connected) => connected,
        Err(error) => {
            process.stop().await;
            return Err(shown(error));
        }
    };
    let talk = Talk {
        daemon: Arc::clone(daemon),
        spec,
        folder,
        job,
        client,
        gate: gate.with_nobody_there(),
        events,
        open: None,
    };
    Ok(SideAgent {
        process,
        driver,
        talk,
    })
}

impl Talk {
    async fn ask(&mut self, prompt: &str) -> Result<String, String> {
        let Open { id, mut modes } = match self.open.take() {
            Some(open) => open,
            None => self.open_session().await?,
        };
        self.take_what_came(&mut modes, &mut String::new())?;
        let answer = self.one_turn(&id, &mut modes, prompt).await?;
        self.open = Some(Open { id, modes });
        Ok(answer)
    }

    async fn one_turn(
        &mut self,
        id: &SessionId,
        modes: &mut ArmModes,
        prompt: &str,
    ) -> Result<String, String> {
        let mut answer = String::new();
        let client = self.client.clone();
        let prompting = client.send_prompt(id, prompt);
        tokio::pin!(prompting);
        loop {
            tokio::select! {
                biased;
                Some(event) = self.events.recv() => self.take(event, modes, &mut answer)?,
                ended = &mut prompting => {
                    let response = ended.map_err(shown)?;
                    let arm = self.job.name_in_the_usage_log();
                    self.daemon.usage().turn_ended(self.spec.turn(arm, &response));
                    break;
                }
            }
        }
        self.take_what_came(modes, &mut answer)?;
        Ok(answer)
    }

    async fn open_session(&mut self) -> Result<Open, String> {
        let spec = &self.spec;
        let name = &spec.shown_name;
        let capabilities = self.client.initialize().await.map_err(shown)?;
        let setup = runner::session_setup(spec, &self.folder, &capabilities, &TakoSetup::default());
        let session = self.client.new_session(&setup).await.map_err(shown)?;
        let (id, options) = (session.id.clone(), session.config_options.clone());
        let modes = ArmModes::start(name, spec.modes.clone(), session, spec.mode)
            .map_err(|not_offered| not_offered.0)?;
        if modes.mode() != Some(spec.mode) {
            return Err(format!("{name} sets its own mode"));
        }
        runner::set_mode(&self.client, &id, modes.choice())
            .await
            .map_err(shown)?;
        arm_model::apply(&self.client, &id, name, &spec.model, options)
            .await
            .map_err(|_| format!("{name} doesn't take the model"))?;
        while self.events.try_recv().is_ok() {}
        Ok(Open { id, modes })
    }

    fn take_what_came(&mut self, modes: &mut ArmModes, answer: &mut String) -> Result<(), String> {
        while let Ok(event) = self.events.try_recv() {
            self.take(event, modes, answer)?;
        }
        Ok(())
    }

    fn take(
        &self,
        event: AgentEvent,
        modes: &mut ArmModes,
        answer: &mut String,
    ) -> Result<(), String> {
        let name = &self.spec.shown_name;
        match event {
            AgentEvent::Update(update) => {
                let reaction = modes.react(&update);
                if reaction == Reaction::SetBack || modes.mode() != Some(self.spec.mode) {
                    return Err(format!("{name} left Read only mode"));
                }
                answer.push_str(said(&update));
                if answer.len() > MAX_ANSWER {
                    return Err(format!("{name}'s answer is too long"));
                }
            }
            AgentEvent::Permission(request) => self.reply(*request, modes),
            AgentEvent::SignIn(_) => return Err(format!("{name} asks you to sign in")),
            AgentEvent::SignedIn(_) | AgentEvent::ModeTaken => {}
        }
        Ok(())
    }

    fn reply(&self, asked: PermissionRequest, modes: &ArmModes) {
        let PermissionRequest { request, responder } = asked;
        let decision = match self.job {
            SideJob::SummaryCheck => self.gate.decide(&self.daemon, modes, &request),
            SideJob::GhostPrediction | SideJob::PracticeWords | SideJob::MemoryCleanup => {
                Decision::Cancel
            }
        };
        let outcome = match decision {
            Decision::Answer(option) => selected(option),
            Decision::Ask | Decision::Cancel => RequestPermissionOutcome::Cancelled,
        };
        if let Err(error) = responder.respond(RequestPermissionResponse::new(outcome)) {
            tracing::warn!(%error, "can't answer a request of a side agent");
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
