use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use agent_client_protocol::v1::schema::{
    AgentCapabilities, PromptResponse, RequestPermissionOutcome, RequestPermissionResponse,
    SelectedPermissionOutcome, SessionId,
};
use agent_client_protocol::{Error, is_connection_terminated, is_incoming_transport_closed};
use serde_json::Value;
use tako_protocol::agent::PermissionMode;
use tako_protocol::arm::{ArmFailed, ArmId, ArmParams, ArmStarted, ArmTurnEnded, ArmUpdate};
use tako_protocol::types::SessionId as TakoSessionId;
use tako_protocol::{code, method};
use tokio::sync::mpsc;
use tokio::task::JoinHandle;
use tokio::time::{Instant, sleep_until, timeout};

use super::batch::{BATCH_GAP, Batch};
use super::pause::{self, GO_ON, Waiting};
use super::{Command, Commands};
use crate::acp::client::{self, AcpClient, AgentEvent, AgentSession, Driver, PermissionRequest};
use crate::acp::mode::{self, ModeChoice};
use crate::acp::permission::{ArmContext, Decision, ModeGate, PermissionGate};
use crate::acp::process::{self, AgentProcess};
use crate::agents::profile::Modes;
use crate::agents::start::StartPlan;
use crate::daemon::Daemon;

pub const DEFAULT_MODE: PermissionMode = PermissionMode::AcceptEdits;
pub const TURN_END_WAIT: Duration = Duration::from_secs(2);
pub const CLOSE_WAIT: Duration = Duration::from_secs(2);

pub struct ArmSpec {
    pub arm: ArmId,
    pub session: TakoSessionId,
    pub agent: String,
    pub folder: PathBuf,
    pub mode: PermissionMode,
    pub modes: Option<Modes>,
    pub plan: StartPlan,
}

struct Failure {
    code: i32,
    message: String,
}

struct Turn {
    prompt: String,
    task: JoinHandle<Result<PromptResponse, Error>>,
    sent_update: bool,
}

enum Flow {
    Go,
    Crashed,
}

struct Runner {
    daemon: Arc<Daemon>,
    spec: ArmSpec,
    client: AcpClient,
    driver: Option<Driver>,
    process: AgentProcess,
    capabilities: AgentCapabilities,
    session: SessionId,
    context: ArmContext,
    events: mpsc::UnboundedReceiver<AgentEvent>,
    batch: Batch,
    flush_at: Option<Instant>,
    waiting: VecDeque<String>,
    turn: Option<Turn>,
}

pub async fn run(daemon: Arc<Daemon>, spec: ArmSpec, commands: Commands) {
    let spawned = match process::spawn(&spec.plan, &spec.folder) {
        Ok(spawned) => spawned,
        Err(error) => {
            let failure = Failure {
                code: code::INTERNAL_ERROR,
                message: format!("Can't start {}: {error}.", spec.agent),
            };
            return fail_start(&daemon, &spec, failure, String::new());
        }
    };
    let (events_sender, events) = mpsc::unbounded_channel();
    let process = spawned.process;
    let (client, driver) = match client::connect(spawned.streams, events_sender).await {
        Ok(connected) => connected,
        Err(error) => {
            process.stop().await;
            let stderr = process.last_stderr_lines();
            return fail_start(&daemon, &spec, agent_failure(&error), stderr);
        }
    };
    match set_up(&client, &spec).await {
        Ok((capabilities, session, choice)) => {
            let context = ArmContext {
                arm: spec.arm.clone(),
                refuse_all: choice.refuse_all(),
            };
            let runner = Runner {
                daemon,
                spec,
                client,
                driver: Some(driver),
                process,
                capabilities,
                session: session.id,
                context,
                events,
                batch: Batch::default(),
                flush_at: None,
                waiting: VecDeque::new(),
                turn: None,
            };
            runner.live(commands).await;
        }
        Err(failure) => {
            driver.close().await;
            process.stop().await;
            fail_start(&daemon, &spec, failure, process.last_stderr_lines());
        }
    }
}

fn fail_start(daemon: &Daemon, spec: &ArmSpec, failure: Failure, stderr: String) {
    notify_failed(daemon, &spec.arm, failure, stderr);
    daemon.arms().remove(&spec.arm);
}

async fn set_up(
    client: &AcpClient,
    spec: &ArmSpec,
) -> Result<(AgentCapabilities, AgentSession, ModeChoice), Failure> {
    let capabilities = client
        .initialize()
        .await
        .map_err(|error| agent_failure(&error))?;
    let session = client
        .new_session(&spec.folder)
        .await
        .map_err(|error| agent_failure(&error))?;
    let choice = mode::choose(&spec.agent, spec.modes.as_ref(), spec.mode, &session).map_err(
        |not_offered| Failure {
            code: code::MODE_NOT_OFFERED,
            message: not_offered.0,
        },
    )?;
    set_mode(client, &session.id, &choice)
        .await
        .map_err(|error| agent_failure(&error))?;
    Ok((capabilities, session, choice))
}

async fn set_mode(
    client: &AcpClient,
    session: &SessionId,
    choice: &ModeChoice,
) -> Result<(), Error> {
    match choice {
        ModeChoice::ConfigOption { option, value, .. } => {
            client.set_config_option(session, option, value).await?;
        }
        ModeChoice::SessionMode { value, .. } => client.set_mode(session, value).await?,
        ModeChoice::SetByAgent => {}
    }
    Ok(())
}

fn agent_failure(error: &Error) -> Failure {
    Failure {
        code: i32::from(error.code),
        message: error.message.clone(),
    }
}

fn notify_failed(daemon: &Daemon, arm: &ArmId, failure: Failure, stderr: String) {
    let failed = ArmFailed {
        arm: arm.clone(),
        code: failure.code,
        message: failure.message,
        stderr,
    };
    daemon.notify_apps(method::ARM_FAILED, failed);
}

impl Runner {
    async fn live(mut self, mut commands: Commands) {
        self.notify_started();
        loop {
            self.start_next_turn();
            let flow = tokio::select! {
                command = commands.recv() => match command {
                    Some(Command::Prompt(prompt)) => {
                        self.waiting.push_back(prompt);
                        Flow::Go
                    }
                    Some(Command::Cancel) => {
                        self.cancel();
                        Flow::Go
                    }
                    Some(Command::Stop(done)) => {
                        self.stop().await;
                        let _ = done.send(());
                        return;
                    }
                    None => {
                        self.stop().await;
                        return;
                    }
                },
                Some(event) = self.events.recv() => {
                    self.handle(event);
                    Flow::Go
                }
                ended = turn_end(&mut self.turn), if self.turn.is_some() => self.end_turn(ended),
                () = flush_time(self.flush_at), if self.flush_at.is_some() => {
                    self.flush();
                    Flow::Go
                }
                () = self.process.exited() => Flow::Crashed,
            };
            if let Flow::Crashed = flow {
                self.crashed().await;
                return;
            }
        }
    }

    fn notify_started(&self) {
        let started = ArmStarted {
            arm: self.spec.arm.clone(),
            session: self.spec.session.clone(),
            agent: self.spec.agent.clone(),
        };
        self.daemon.notify_apps(method::ARM_STARTED, started);
    }

    fn start_next_turn(&mut self) {
        if self.turn.is_some() {
            return;
        }
        let Some(prompt) = self.waiting.pop_front() else {
            return;
        };
        self.daemon.turn_started();
        let client = self.client.clone();
        let session = self.session.clone();
        let text = prompt.clone();
        let task = tokio::spawn(async move { client.prompt(&session, &text).await });
        self.turn = Some(Turn {
            prompt,
            task,
            sent_update: false,
        });
    }

    fn take_turn(&mut self) -> Option<Turn> {
        let turn = self.turn.take();
        if turn.is_some() {
            self.daemon.turn_ended();
        }
        turn
    }

    fn handle(&mut self, event: AgentEvent) {
        match event {
            AgentEvent::Update(update) => self.handle_update(update),
            AgentEvent::Permission(request) => self.handle_permission(*request),
        }
    }

    fn handle_update(&mut self, update: Value) {
        if let Some(turn) = self.turn.as_mut() {
            turn.sent_update = true;
        }
        super::went_on(&self.daemon, &self.spec.agent, &self.spec.arm);
        for ready in self.batch.add(update) {
            self.emit(ready);
        }
        if self.batch.has_pending() && self.flush_at.is_none() {
            self.flush_at = Some(Instant::now() + BATCH_GAP);
        }
    }

    fn handle_permission(&self, asked: PermissionRequest) {
        let PermissionRequest { request, responder } = asked;
        match ModeGate.decide(&self.context, &request) {
            Decision::Answer(option) => {
                let selected = SelectedPermissionOutcome::new(option);
                let outcome = RequestPermissionOutcome::Selected(selected);
                let _ = responder.respond(RequestPermissionResponse::new(outcome));
            }
            Decision::Ask => {
                let reply = Box::new(move |outcome| {
                    let _ = responder.respond(RequestPermissionResponse::new(outcome));
                });
                let opened = self
                    .daemon
                    .arms()
                    .open_permission(&self.spec.arm, &request, reply);
                if let Some(asked) = opened {
                    self.daemon.notify_apps(method::PERMISSION_ASKED, asked);
                }
            }
        }
    }

    fn emit(&self, update: Value) {
        self.daemon.arms().record(&self.spec.arm, &update);
        let update = ArmUpdate {
            arm: self.spec.arm.clone(),
            update,
        };
        self.daemon.notify_apps(method::ARM_UPDATE, update);
    }

    fn flush(&mut self) {
        self.flush_at = None;
        if let Some(update) = self.batch.flush() {
            self.emit(update);
        }
    }

    fn end_turn(&mut self, ended: Result<PromptResponse, Error>) -> Flow {
        self.flush();
        let Some(turn) = self.take_turn() else {
            return Flow::Go;
        };
        match ended {
            Ok(response) => {
                super::went_on(&self.daemon, &self.spec.agent, &self.spec.arm);
                self.notify_turn_ended(&response);
                Flow::Go
            }
            Err(error) if self.lost_agent(&error) => Flow::Crashed,
            Err(error) => {
                self.turn_failed(&turn, &error);
                Flow::Go
            }
        }
    }

    fn lost_agent(&self, error: &Error) -> bool {
        is_incoming_transport_closed(error)
            || is_connection_terminated(error)
            || self.process.has_exited()
    }

    fn notify_turn_ended(&self, response: &PromptResponse) {
        let stop_reason = serde_json::to_value(response.stop_reason)
            .ok()
            .and_then(|reason| reason.as_str().map(str::to_string))
            .unwrap_or_default();
        let ended = ArmTurnEnded {
            arm: self.spec.arm.clone(),
            stop_reason,
        };
        self.daemon.notify_apps(method::ARM_TURN_ENDED, ended);
    }

    fn turn_failed(&mut self, turn: &Turn, error: &Error) {
        let Some(limit) = pause::rate_limit(i32::from(error.code), error.data.as_ref()) else {
            let stderr = self.process.last_stderr_lines();
            notify_failed(&self.daemon, &self.spec.arm, agent_failure(error), stderr);
            return;
        };
        let retry = if turn.sent_update {
            GO_ON.to_string()
        } else {
            turn.prompt.clone()
        };
        let failed = self.waiting_prompt(retry);
        let later: Vec<Waiting> = self
            .waiting
            .drain(..)
            .map(|prompt| Waiting {
                arm: self.spec.arm.clone(),
                prompt,
            })
            .collect();
        super::rate_limited(&self.daemon, &self.spec.agent, &limit, failed, later);
    }

    fn waiting_prompt(&self, prompt: String) -> Waiting {
        Waiting {
            arm: self.spec.arm.clone(),
            prompt,
        }
    }

    fn cancel(&mut self) {
        if self.turn.is_some() {
            let _ = self.client.cancel(&self.session);
        }
        self.cancel_permissions();
    }

    fn cancel_permissions(&self) {
        for closed in self.daemon.arms().cancel_permissions(&self.spec.arm) {
            self.daemon.notify_apps(method::PERMISSION_CLOSED, closed);
        }
    }

    async fn stop(mut self) {
        self.cancel();
        self.wait_for_turn_end().await;
        if client::can_close(&self.capabilities) {
            let _ = timeout(CLOSE_WAIT, self.client.close_session(&self.session)).await;
        }
        self.flush();
        self.end_process().await;
        super::forget(&self.daemon, &self.spec.agent, &self.spec.arm);
        self.daemon.notify_apps(
            method::ARM_STOPPED,
            ArmParams {
                arm: self.spec.arm.clone(),
            },
        );
        self.daemon.arms().remove(&self.spec.arm);
    }

    async fn wait_for_turn_end(&mut self) {
        let Some(mut turn) = self.take_turn() else {
            return;
        };
        match timeout(TURN_END_WAIT, &mut turn.task).await {
            Ok(Ok(Ok(response))) => {
                self.flush();
                self.notify_turn_ended(&response);
            }
            Ok(_) => {}
            Err(_) => turn.task.abort(),
        }
    }

    async fn end_process(&mut self) {
        if let Some(driver) = self.driver.take() {
            let _ = timeout(CLOSE_WAIT, driver.close()).await;
        }
        self.process.stop().await;
        self.cancel_permissions();
    }

    async fn crashed(mut self) {
        self.flush();
        if let Some(turn) = self.take_turn() {
            turn.task.abort();
        }
        self.end_process().await;
        let failure = Failure {
            code: code::INTERNAL_ERROR,
            message: format!("{} stopped.", self.spec.agent),
        };
        let stderr = self.process.last_stderr_lines();
        notify_failed(&self.daemon, &self.spec.arm, failure, stderr);
        super::forget(&self.daemon, &self.spec.agent, &self.spec.arm);
        self.daemon.arms().remove(&self.spec.arm);
    }
}

async fn turn_end(turn: &mut Option<Turn>) -> Result<PromptResponse, Error> {
    match turn.as_mut() {
        Some(turn) => (&mut turn.task)
            .await
            .unwrap_or_else(|error| Err(Error::into_internal_error(error))),
        None => std::future::pending().await,
    }
}

async fn flush_time(flush_at: Option<Instant>) {
    match flush_at {
        Some(at) => sleep_until(at).await,
        None => std::future::pending().await,
    }
}
