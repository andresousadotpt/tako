use std::io;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use agent_client_protocol::Error;
use agent_client_protocol::v1::schema::{
    AgentCapabilities, PromptResponse, RequestPermissionOutcome, RequestPermissionResponse,
    SessionId,
};
use serde_json::Value;
use tako_protocol::RpcError;
use tako_protocol::types::Empty;
use tokio::sync::mpsc;
use tokio::task::JoinHandle;
use tokio::time::{Instant, sleep_until, timeout};

use super::asked::{self, Asker};
use super::entry::TakoSetup;
use super::sign_in::Owner;
use super::yours;
use crate::acp::client::{self, AcpClient, AgentEvent, Driver, SessionSetup};
use crate::acp::process::{self, AgentProcess};
use crate::arm_methods;
use crate::arms::runner::CLOSE_WAIT;
use crate::arms::temp;
use crate::daemon::Daemon;
use crate::params::field;

pub const SIGN_IN_GRACE: Duration = Duration::from_secs(5);
pub const SIGN_IN_LIMIT: Duration = Duration::from_secs(10 * 60);

struct Short {
    daemon: Arc<Daemon>,
    agent: String,
    shown_name: String,
    owner: Owner,
    client: AcpClient,
    driver: Driver,
    process: AgentProcess,
    capabilities: AgentCapabilities,
    session: Option<SessionId>,
    events: mpsc::UnboundedReceiver<AgentEvent>,
}

pub async fn reconnect(daemon: Arc<Daemon>, params: Option<Value>) -> Result<Empty, RpcError> {
    let agent: String = field(params.as_ref(), "agent")?;
    daemon.refuse_new_work()?;
    let profile = yours::usable_profiles(&daemon)
        .into_iter()
        .find(|profile| profile.name == agent)
        .ok_or_else(|| RpcError::not_found("agent", &agent))?;
    let prompt = profile
        .mcp_reconnect
        .ok_or_else(|| RpcError::cant_sign_in(&agent, &no_reconnect(&profile.shown_name)))?;
    let mut short = start(&daemon, &agent, &profile.shown_name).await?;
    let turn = short.run_turn(&prompt).await;
    tokio::spawn(short.linger());
    turn
}

fn no_reconnect(agent: &str) -> String {
    format!("{agent} can't sign in through tako. Sign in from its terminal, in its /mcp panel.")
}

async fn start(daemon: &Arc<Daemon>, agent: &str, shown_name: &str) -> Result<Short, RpcError> {
    let plan = arm_methods::plan(daemon, agent).await?;
    let home = daemon.config().home.clone();
    let cant_start =
        |error: io::Error| RpcError::internal(format!("Can't start {shown_name}: {error}."));
    let plan = temp::with_its_own_tmp(plan, &daemon.config().arm_temp).map_err(cant_start)?;
    let spawned = process::spawn(&plan, &home).map_err(cant_start)?;
    let (sender, events) = mpsc::unbounded_channel();
    let process = spawned.process;
    let (client, driver) = match client::connect(spawned.streams, sender).await {
        Ok(connected) => connected,
        Err(error) => {
            process.stop().await;
            return Err(agent_error(daemon, &error));
        }
    };
    let capabilities = match client.initialize().await {
        Ok(capabilities) => capabilities,
        Err(error) => {
            driver.close().await;
            process.stop().await;
            return Err(agent_error(daemon, &error));
        }
    };
    let short = Short {
        daemon: Arc::clone(daemon),
        agent: agent.to_string(),
        shown_name: shown_name.to_string(),
        owner: daemon.mcp().sign_ins().next_owner(),
        client,
        driver,
        process,
        capabilities,
        session: None,
        events,
    };
    short.open_session(home, plan.meta).await
}

fn agent_error(daemon: &Daemon, error: &Error) -> RpcError {
    let message = tako_redact::redact(&error.message, &daemon.secret_values());
    RpcError::new(i32::from(error.code), message)
}

impl Short {
    async fn open_session(
        mut self,
        home: PathBuf,
        meta: serde_json::Map<String, Value>,
    ) -> Result<Short, RpcError> {
        let servers = yours::add_yours(
            &self.daemon,
            None,
            &self.agent,
            &self.capabilities,
            TakoSetup::default(),
        )
        .await
        .mcp_servers;
        let setup = SessionSetup {
            cwd: home,
            additional_directories: Vec::new(),
            mcp_servers: servers,
            system_prompt: None,
            meta,
        };
        match self.client.new_session(&setup).await {
            Ok(session) => {
                self.session = Some(session.id);
                Ok(self)
            }
            Err(error) => {
                let failed = agent_error(&self.daemon, &error);
                self.stop().await;
                Err(failed)
            }
        }
    }

    async fn run_turn(&mut self, prompt: &str) -> Result<Empty, RpcError> {
        let Some(session) = self.session.clone() else {
            return Err(RpcError::internal("The agent session didn't start."));
        };
        let client = self.client.clone();
        let text = prompt.to_string();
        let mut turn: JoinHandle<Result<PromptResponse, Error>> =
            tokio::spawn(async move { client.send_prompt(&session, &text).await });
        loop {
            tokio::select! {
                ended = &mut turn => {
                    return match ended {
                        Ok(Ok(_)) => Ok(Empty {}),
                        Ok(Err(error)) => Err(agent_error(&self.daemon, &error)),
                        Err(error) => Err(RpcError::internal(error.to_string())),
                    };
                }
                Some(event) = self.events.recv() => self.handle(event).await,
                () = self.process.exited() => {
                    turn.abort();
                    return Err(RpcError::internal(format!("{} stopped.", self.shown_name)));
                }
            }
        }
    }

    async fn linger(mut self) {
        let mut changes = self.daemon.mcp().sign_ins().subscribe();
        let grace_ends = Instant::now() + SIGN_IN_GRACE;
        let limit = Instant::now() + SIGN_IN_LIMIT;
        loop {
            let has_open = self.daemon.mcp().sign_ins().has_open(&self.owner);
            if !has_open && Instant::now() >= grace_ends {
                break;
            }
            let until = if has_open { limit } else { grace_ends };
            tokio::select! {
                Some(event) = self.events.recv() => self.handle(event).await,
                changed = changes.changed() => {
                    if changed.is_err() {
                        break;
                    }
                }
                () = sleep_until(until) => {
                    if until == limit {
                        break;
                    }
                }
                () = self.process.exited() => break,
            }
        }
        self.stop().await;
    }

    async fn handle(&self, event: AgentEvent) {
        match event {
            AgentEvent::Update(_) | AgentEvent::ModeTaken => {}
            AgentEvent::Permission(request) => {
                let response = RequestPermissionResponse::new(RequestPermissionOutcome::Cancelled);
                let _ = request.responder.respond(response);
            }
            AgentEvent::SignIn(request) => {
                let asker = Asker {
                    owner: self.owner.clone(),
                    agent: &self.agent,
                    session: None,
                };
                asked::ask(&self.daemon, asker, *request).await;
            }
            AgentEvent::SignedIn(elicitation) => {
                asked::complete(&self.daemon, &self.owner, &elicitation).await;
            }
        }
    }

    async fn stop(self) {
        asked::cancel(&self.daemon, &self.owner);
        if let Some(session) = &self.session
            && client::can_close(&self.capabilities)
        {
            let _ = timeout(CLOSE_WAIT, self.client.close_session(session)).await;
        }
        let _ = timeout(CLOSE_WAIT, self.driver.close()).await;
        self.process.stop().await;
    }
}
