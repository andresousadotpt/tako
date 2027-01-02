use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use agent_client_protocol::v1::schema::{
    AgentCapabilities, PermissionOptionId, PermissionOptionKind, PromptResponse,
    RequestPermissionOutcome, RequestPermissionRequest, RequestPermissionResponse,
    SelectedPermissionOutcome, SessionConfigOption, SessionId, StopReason,
};
use agent_client_protocol::{Error, is_connection_terminated, is_incoming_transport_closed};
use serde_json::Value;
use tako_protocol::activity::HowItEnded;
use tako_protocol::agent::PermissionMode;
use tako_protocol::arm::{ArmId, ArmParams, ArmStarted, ArmTurnEnded, ArmUpdate, QUEUED};
use tako_protocol::mode::{ArmModeOutcome, ModeOutcome};
use tako_protocol::storage::RepoId;
use tako_protocol::types::SessionId as TakoSessionId;
use tako_protocol::usage::{ArmUsage, ArmUsageChanged};
use tako_protocol::{code, method};
use tokio::sync::mpsc;
use tokio::task::JoinHandle;
use tokio::time::{Instant, sleep_until, timeout};

use super::agent_session::AgentSessionId;
use super::batch::{BATCH_GAP, Batch};
use super::comeback::Opened;
use super::context_meter::{self, ContextMeter};
use super::failure::{Failing, Failure};
use super::fixes::ArmFixes;
use super::gate::ArmGate;
use super::limits::Limits;
use super::model::{self as arm_model, Applied, ModelFailure, ModelPlan};
use super::modes::{ArmModes, Reaction, Switch};
use super::old_thread;
use super::other_folder::OtherFolder;
use super::pause::{self, Waiting};
use super::place::Place;
use super::push_guard::with_push_guard;
use super::queued::QueuedPrompt;
use super::redaction::redact_shown;
use super::workplace::{self, OldAgentSession, Workplace};
use super::writes::{self, NotStarted, SavedAfter, WritingTurn};
use super::{Command, Commands, StopKind, temp};
use crate::acp::client::{
    self, AcpClient, AgentEvent, AgentSession, Driver, Events, PermissionRequest, Restore,
    SessionSetup,
};
use crate::acp::known_calls::KnownCalls;
use crate::acp::mode::{self, ModeChoice};
use crate::acp::permission::Decision;
use crate::acp::process::{self, AgentProcess, AgentStreams};
use crate::activity::turn_lines::TurnLines;
use crate::activity::{self, ArmInTurn};
use crate::agent_methods;
use crate::agents::delivery;
use crate::agents::deny::{self, Delivery};
use crate::agents::profile::{Deny, Modes};
use crate::agents::requests::Requests;
use crate::agents::start::StartPlan;
use crate::bots;
use crate::bots::fallback::BotSandbox;
use crate::bots::record::{BotRecord, Setup};
use crate::bots::{confine, servers};
use crate::business_knowledge;
use crate::daemon::Daemon;
use crate::daemon::arm_records::WayBack;
use crate::learning;
use crate::loops;
use crate::loops::prompt::without_the_rules;
use crate::loops::record::RunArmState;
use crate::mcp;
use crate::mcp::asked::{self, Asker};
use crate::mcp::context::PullRequestContext;
use crate::mcp::entry::{SetupFor, TakoSetup};
use crate::mcp::sign_in::Owner;
use crate::plain_folders;
use crate::scratch::ceiling;
use crate::sign_in;
use crate::tasks;
use crate::trust_methods;
use crate::usage;

mod sending;
mod waits_for_agent;

use self::sending::Sending;
use self::waits_for_agent::Waited;

pub const TURN_END_WAIT: Duration = Duration::from_secs(2);
pub const CLOSE_WAIT: Duration = Duration::from_secs(2);
pub const LAST_WORDS_WAIT: Duration = Duration::from_secs(1);
pub const AGENT_SESSION_NOT_FOUND: i32 = -32002;
pub const CANCELLED: &str = "cancelled";
pub const MODE_SET_WAIT: Duration = Duration::from_secs(10);

pub struct ArmSpec {
    pub arm: ArmId,
    pub session: TakoSessionId,
    pub agent: String,
    pub shown_name: String,
    pub repo: RepoId,
    pub workplace: Workplace,
    pub other_folders: Vec<OtherFolder>,
    pub mode: PermissionMode,
    pub modes: Option<Modes>,
    pub requests: Option<Requests>,
    pub deny: Option<Deny>,
    pub limits: Option<Limits>,
    pub rules: Option<String>,
    pub model: ModelPlan,
    pub plan: Option<StartPlan>,
    pub temp: PathBuf,
    pub bot: Option<BotSpec>,
}

#[derive(Debug, Clone)]
pub struct BotSpec {
    pub setup: Setup,
    pub sandbox: BotSandbox,
}

impl BotSpec {
    pub fn of(record: &BotRecord) -> BotSpec {
        BotSpec {
            setup: record.setup.clone(),
            sandbox: BotSandbox::Tako,
        }
    }
}

impl ArmSpec {
    pub fn keeping_to(self, limits: Option<Limits>) -> ArmSpec {
        let spec = ArmSpec { limits, ..self };
        ArmSpec {
            mode: spec.fit_mode(spec.mode),
            ..spec
        }
    }

    pub fn with_rules(self, rules: Option<String>) -> ArmSpec {
        ArmSpec { rules, ..self }
    }

    pub fn turn(&self, arm: ArmId, response: &PromptResponse) -> usage::Turn {
        let model = self.model.resolved.as_ref().map(|model| &model.setting);
        usage::Turn {
            session: self.session.clone(),
            arm,
            agent: self.agent.clone(),
            model: model.and_then(|model| model.name.clone()),
            effort: model.and_then(|model| model.effort.clone()),
            tokens: response.usage.as_ref().map(|usage| usage.total_tokens),
        }
    }

    pub fn start_plan(&self) -> Result<StartPlan, Failure> {
        self.plan
            .clone()
            .ok_or_else(|| internal_failure(format!("{} isn't on this Mac yet.", self.shown_name)))
    }

    fn may_change_files(&self) -> bool {
        self.limits.as_ref().is_none_or(Limits::may_change_files)
    }

    fn fit_mode(&self, mode: PermissionMode) -> PermissionMode {
        self.limits
            .as_ref()
            .map_or(mode, |limits| limits.fit_mode(mode, self.deny.as_ref()))
    }

    fn takes_your_servers(&self) -> bool {
        let limits = self.limits.as_ref();
        self.bot.is_none() && limits.is_none_or(Limits::takes_your_servers)
    }

    fn folders_it_gets(&self, capabilities: &AgentCapabilities) -> &[OtherFolder] {
        if client::takes_additional_directories(capabilities) {
            &self.other_folders
        } else {
            &[]
        }
    }

    fn failing<'a>(&'a self, process: Option<&'a AgentProcess>) -> Failing<'a> {
        Failing {
            arm: &self.arm,
            agent: &self.agent,
            shown_name: &self.shown_name,
            process,
        }
    }
}

type TurnEnd = Result<Ended, NotStarted>;

struct Ended {
    answer: Result<PromptResponse, Error>,
    saved: SavedAfter,
}

impl From<Result<PromptResponse, Error>> for Ended {
    fn from(answer: Result<PromptResponse, Error>) -> Ended {
        Ended {
            answer,
            saved: SavedAfter::default(),
        }
    }
}

struct Turn {
    prompt: QueuedPrompt,
    task: JoinHandle<TurnEnd>,
    was_answered: bool,
    sending: Sending,
    sent_update: bool,
    is_canceled: bool,
}

impl Turn {
    async fn end(&mut self) -> TurnEnd {
        let ended = (&mut self.task)
            .await
            .unwrap_or_else(|error| Ok(Ended::from(Err(Error::into_internal_error(error)))));
        self.was_answered = true;
        ended
    }

    fn let_go(self) {
        if self.sending.drop_unless_sent() {
            self.task.abort();
        }
    }

    fn retry(&self) -> Option<QueuedPrompt> {
        let prompt = self.prompt.clone();
        if self.is_canceled {
            None
        } else if self.sent_update {
            Some(prompt.going_on())
        } else {
            Some(prompt.sent_again())
        }
    }
}

struct SetUp {
    rules_in_system_prompt: Option<String>,
    knowledge_above_a_prompt: Option<String>,
    capabilities: AgentCapabilities,
    other_plain_folders: Vec<PathBuf>,
    session: SessionId,
    session_to_save: AgentSessionId,
    opened: Opened,
    modes: ArmModes,
    model: Applied,
}

enum Flow {
    Go,
    Crashed,
}

struct Runner {
    daemon: Arc<Daemon>,
    spec: ArmSpec,
    rules_in_system_prompt: Option<String>,
    knowledge_above_a_prompt: Option<String>,
    client: AcpClient,
    driver: Option<Driver>,
    process: AgentProcess,
    capabilities: AgentCapabilities,
    session: SessionId,
    place: Place,
    other_plain_folders: Vec<PathBuf>,
    modes: ArmModes,
    gate: ArmGate,
    model: Applied,
    events: mpsc::UnboundedReceiver<AgentEvent>,
    marks: Events,
    batch: Batch,
    flush_at: Option<Instant>,
    context: ContextMeter,
    known_calls: KnownCalls,
    fixes: ArmFixes,
    opened: Opened,
    holds_work: bool,
    old_thread: Option<String>,
    turn: Option<Turn>,
}

struct Ready {
    place: Place,
    plan: StartPlan,
}

struct Begun {
    gate: ArmGate,
    process: AgentProcess,
    client: AcpClient,
    driver: Driver,
    events: mpsc::UnboundedReceiver<AgentEvent>,
    marks: Events,
    set_up: SetUp,
}

struct NotBegun {
    failure: Failure,
    process: Option<AgentProcess>,
    phase: Phase,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Phase {
    BeforeItAnswered,
    AfterItAnswered,
}

pub struct Launched {
    pub gate: ArmGate,
    pub process: AgentProcess,
    pub streams: AgentStreams,
}

pub async fn run(daemon: Arc<Daemon>, mut spec: ArmSpec, mut commands: Commands) {
    let Ready { place, plan } = match get_ready(&daemon, &mut spec, &mut commands).await {
        Ok(Some(ready)) => ready,
        Ok(None) => return,
        Err(failure) => return fail_start(&daemon, &spec, failure, None),
    };
    let begun = match begin(&daemon, &mut spec, &plan, place.folder()).await {
        Ok(begun) => begun,
        Err(NotBegun {
            failure, process, ..
        }) => return fail_start(&daemon, &spec, failure, process.as_ref()),
    };
    let Begun {
        gate,
        process,
        client,
        driver,
        events,
        marks,
        set_up,
    } = begun;
    let SetUp {
        rules_in_system_prompt,
        knowledge_above_a_prompt,
        capabilities,
        other_plain_folders,
        session,
        session_to_save,
        opened,
        modes,
        model,
    } = set_up;
    if spec.workplace.old_thread().is_none() {
        workplace::remember_agent_session(&daemon, &spec.arm, &session_to_save);
    }
    let old_thread = spec.workplace.old_thread().map(str::to_string);
    remember_models(&daemon, &spec.agent, &model);
    let fixes = ArmFixes::new(
        &daemon,
        &spec.session,
        &spec.arm,
        &place,
        spec.requests.clone(),
    );
    let runner = Runner {
        daemon,
        spec,
        rules_in_system_prompt,
        knowledge_above_a_prompt,
        client,
        driver: Some(driver),
        process,
        capabilities,
        session,
        place,
        other_plain_folders,
        modes,
        gate,
        model,
        events,
        marks,
        batch: Batch::default(),
        flush_at: None,
        context: ContextMeter::default(),
        known_calls: KnownCalls::default(),
        fixes,
        opened,
        holds_work: opened.has_old_work(),
        old_thread,
        turn: None,
    };
    runner.live(commands).await;
}

async fn get_ready(
    daemon: &Arc<Daemon>,
    spec: &mut ArmSpec,
    commands: &mut Commands,
) -> Result<Option<Ready>, Failure> {
    let place = workplace::prepare(daemon, spec)
        .await
        .map_err(internal_failure)?;
    match waits_for_agent::until_it_can_start(daemon, spec, commands).await? {
        Waited::CanStart(plan) => spec.plan = Some(plan),
        Waited::Stopped => return Ok(None),
    }
    let plan = match &mut spec.bot {
        Some(bot) => {
            bot.sandbox = confine::choose(daemon, &spec.agent).await;
            trust_methods::arm::fit_plan_quietly(daemon, spec, place.folder()).await?
        }
        None => trust_methods::arm::fit_plan(daemon, spec, place.folder()).await?,
    };
    workplace::list_its_folders(daemon, spec, &place)
        .await
        .map_err(internal_failure)?;
    Ok(Some(Ready { place, plan }))
}

async fn begin(
    daemon: &Arc<Daemon>,
    spec: &mut ArmSpec,
    plan: &StartPlan,
    worktree: &Path,
) -> Result<Begun, NotBegun> {
    let not_begun = match begin_once(daemon, spec, plan, worktree).await {
        Ok(begun) => return Ok(begun),
        Err(not_begun) => not_begun,
    };
    let NotBegun {
        process: Some(process),
        phase: Phase::BeforeItAnswered,
        ..
    } = &not_begun
    else {
        return Err(not_begun);
    };
    let other_sandbox = confine::after_early_exit(daemon, spec, process);
    let (Some(bot), Some(other_sandbox)) = (&mut spec.bot, other_sandbox) else {
        return Err(not_begun);
    };
    bot.sandbox = other_sandbox;
    begin_once(daemon, spec, plan, worktree).await
}

async fn begin_once(
    daemon: &Arc<Daemon>,
    spec: &mut ArmSpec,
    plan: &StartPlan,
    worktree: &Path,
) -> Result<Begun, NotBegun> {
    let Launched {
        gate,
        process,
        streams,
    } = launch(daemon, spec, plan, worktree).map_err(|failure| NotBegun {
        failure,
        process: None,
        phase: Phase::BeforeItAnswered,
    })?;
    let (marks, events) = mpsc::unbounded_channel();
    let (client, driver) = match client::connect(streams, marks.clone()).await {
        Ok(connected) => connected,
        Err(error) => {
            process.stop().await;
            return Err(NotBegun {
                failure: agent_failure(&error),
                process: Some(process),
                phase: Phase::BeforeItAnswered,
            });
        }
    };
    let (failure, phase) = match client.initialize().await {
        Ok(capabilities) => {
            match set_up(daemon, &client, spec, worktree, capabilities, &marks).await {
                Ok(set_up) => {
                    return Ok(Begun {
                        gate,
                        process,
                        client,
                        driver,
                        events,
                        marks,
                        set_up,
                    });
                }
                Err(failure) => (failure, Phase::AfterItAnswered),
            }
        }
        Err(error) => (agent_failure(&error), Phase::BeforeItAnswered),
    };
    driver.close().await;
    process.stop().await;
    Err(NotBegun {
        failure,
        process: Some(process),
        phase,
    })
}

pub fn launch(
    daemon: &Arc<Daemon>,
    spec: &mut ArmSpec,
    plan: &StartPlan,
    worktree: &Path,
) -> Result<Launched, Failure> {
    let gate = ArmGate::new(spec, worktree);
    let delivery = gate.deny_delivery(daemon, &spec.temp);
    let plan = without_your_servers(daemon, spec, plan);
    let plan = temp::with_its_own_tmp(plan, &spec.temp).map_err(|error| {
        internal_failure(format!(
            "Can't make {}'s temp folder: {error}.",
            spec.shown_name
        ))
    })?;
    let mut plan = with_push_guard(with_deny(&plan, delivery).map_err(internal_failure)?);
    if let Ok(file) = daemon.session_file(&spec.session) {
        let ceiling = ceiling::for_programs_in(&daemon.config().home, &file);
        plan.env.extend(ceiling);
    }
    if let Some(bot) = &spec.bot {
        plan = confine::confine(daemon, spec, &bot.sandbox, plan, worktree)
            .map_err(internal_failure)?;
    }
    let process::Spawned { process, streams } = process::spawn(&plan, worktree)
        .map_err(|error| internal_failure(format!("Can't start {}: {error}.", spec.shown_name)))?;
    spec.plan = Some(plan);
    Ok(Launched {
        gate,
        process,
        streams,
    })
}

fn fail_start(
    daemon: &Arc<Daemon>,
    spec: &ArmSpec,
    failure: Failure,
    process: Option<&AgentProcess>,
) {
    daemon.mcp().tokens().end_arm(&spec.arm);
    temp::remove(&spec.temp);
    spec.failing(process)
        .arm_failed(daemon, &failure, WayBack::default());
}

fn without_your_servers(daemon: &Daemon, spec: &ArmSpec, plan: &StartPlan) -> StartPlan {
    let plan = plan.clone();
    if spec.takes_your_servers() {
        return plan;
    }
    match daemon.agents().without_mcp(&spec.agent) {
        Some(without_mcp) => delivery::apply(plan, &without_mcp),
        None => plan,
    }
}

fn with_deny(plan: &StartPlan, delivery: Delivery) -> Result<StartPlan, String> {
    if let Some((file, text)) = &delivery.file {
        std::fs::write(file, text).map_err(|error| {
            format!("Can't write the deny rules to {}: {error}.", file.display())
        })?;
    }
    let mut plan = plan.clone();
    plan.args.extend(delivery.args.iter().cloned());
    for (name, value) in &delivery.env {
        delivery::set_env(&mut plan.env, name, value.into());
    }
    deny::merge_meta(&mut plan.meta, delivery.meta);
    Ok(plan)
}

fn end_arm(daemon: &Arc<Daemon>, spec: &ArmSpec) {
    if forget_arm(daemon, &spec.arm) {
        super::drain(daemon, &spec.agent);
    }
}

fn forget_arm(daemon: &Daemon, arm: &ArmId) -> bool {
    daemon.mcp().tokens().end_arm(arm);
    let lets_others_go_on = daemon.arms().remove(arm);
    tasks::arm_ended(daemon, arm);
    lets_others_go_on
}

async fn set_up(
    daemon: &Daemon,
    client: &AcpClient,
    spec: &ArmSpec,
    worktree: &Path,
    capabilities: AgentCapabilities,
    marks: &Events,
) -> Result<SetUp, Failure> {
    let knowledge = business_knowledge(daemon, spec);
    let tako = tako_setup(daemon, spec, knowledge.as_deref(), &capabilities);
    let tako = if let Some(bot) = &spec.bot {
        servers::only_its_own(daemon, spec, bot, worktree, &capabilities, tako)
            .await
            .map_err(internal_failure)?
    } else if spec.takes_your_servers() {
        let session = Some(&spec.session);
        mcp::yours::add_yours(daemon, session, &spec.agent, &capabilities, tako).await
    } else {
        tako
    };
    let setup = session_setup(spec, worktree, &capabilities, &tako);
    let (session, opened) = open_agent_session(client, spec, &capabilities, &setup).await?;
    let takes_rules = tako.system_prompt.is_some();
    let rules_in_system_prompt = spec.rules.clone().filter(|_| takes_rules);
    let knowledge_above_a_prompt = knowledge.clone().filter(|_| !takes_rules);
    workplace::remember_what_it_knows(daemon, &spec.arm, tako.context, knowledge);
    let id = session.id.clone();
    let session_to_save =
        AgentSessionId::parse(&id.0).ok_or_else(|| breaks_the_id_rule(&spec.shown_name))?;
    let options = session.model_options();
    let mut modes = ArmModes::start(&spec.shown_name, spec.modes.clone(), session, spec.mode)
        .map_err(|not_offered| Failure {
            code: code::MODE_NOT_OFFERED,
            message: not_offered.0,
            details: None,
        })?;
    set_mode(client, &id, modes.choice())
        .await
        .map_err(|error| agent_failure(&error))?;
    mark_the_change(&mut modes, marks);
    let model = set_model(client, spec, &id, options).await?;
    let gets = spec.folders_it_gets(&capabilities).iter();
    let other_plain_folders = gets
        .filter_map(OtherFolder::plain)
        .map(Path::to_path_buf)
        .collect();
    Ok(SetUp {
        rules_in_system_prompt,
        knowledge_above_a_prompt,
        capabilities,
        other_plain_folders,
        session: id,
        session_to_save,
        opened,
        modes,
        model,
    })
}

async fn set_model(
    client: &AcpClient,
    spec: &ArmSpec,
    session: &SessionId,
    options: Vec<SessionConfigOption>,
) -> Result<Applied, Failure> {
    arm_model::apply(client, session, &spec.shown_name, &spec.model, options)
        .await
        .map_err(|failure| match failure {
            ModelFailure::Agent(error) => agent_failure(&error),
            ModelFailure::NotOffered(message) => Failure {
                code: code::MODEL_NOT_OFFERED,
                message,
                details: None,
            },
        })
}

fn remember_models(daemon: &Arc<Daemon>, agent: &str, model: &Applied) {
    let agents = daemon.agents();
    let models_changed = agents.remember_models(agent, model.listed.clone());
    let efforts_changed = agents.remember_efforts(agent, &model.efforts);
    let names_changed = agents.remember_model_names(agent, &model.names);
    if !models_changed && !efforts_changed && !names_changed {
        return;
    }
    let daemon = Arc::clone(daemon);
    let agent = agent.to_string();
    tokio::spawn(async move { agent_methods::announce(&daemon, &agent).await });
}

fn business_knowledge(daemon: &Daemon, spec: &ArmSpec) -> Option<String> {
    match &spec.workplace {
        Workplace::Restore { knowledge, .. } => knowledge.clone(),
        Workplace::Create(_) | Workplace::Join(_) => business_knowledge::agent::for_an_agent(
            &daemon.config().home,
            &spec.repo,
            &daemon.secret_values(),
        ),
    }
}

fn tako_setup(
    daemon: &Daemon,
    spec: &ArmSpec,
    knowledge: Option<&str>,
    capabilities: &AgentCapabilities,
) -> TakoSetup {
    let saved_context = match &spec.workplace {
        Workplace::Restore { context, .. } => context.as_deref(),
        Workplace::Create(_) | Workplace::Join(_) => None,
    };
    let setup_for = SetupFor {
        arm: &spec.arm,
        agent: &spec.agent,
        saved_context,
        knowledge,
        rules: spec.rules.as_deref(),
        pull_request: pull_request_context(daemon, &spec.session),
    };
    mcp::entry::tako_setup(daemon, &setup_for, capabilities)
}

fn pull_request_context(daemon: &Daemon, session: &TakoSessionId) -> Option<PullRequestContext> {
    let theirs = daemon.session_file(session).ok()?.pull_request?;
    let shown = theirs.commits?.shown;
    Some(PullRequestContext {
        link: theirs.link.to_string(),
        base: shown.base,
        head: shown.head,
    })
}

pub fn session_setup(
    spec: &ArmSpec,
    worktree: &Path,
    capabilities: &AgentCapabilities,
    tako: &TakoSetup,
) -> SessionSetup {
    let other_folders = spec.folders_it_gets(capabilities).iter();
    SessionSetup {
        cwd: worktree.to_path_buf(),
        additional_directories: other_folders
            .map(|other| other.path().to_path_buf())
            .collect(),
        mcp_servers: tako.mcp_servers.clone(),
        system_prompt: tako.system_prompt.clone(),
        meta: spec
            .plan
            .as_ref()
            .map(|plan| plan.meta.clone())
            .unwrap_or_default(),
    }
}

async fn open_agent_session(
    client: &AcpClient,
    spec: &ArmSpec,
    capabilities: &AgentCapabilities,
    setup: &SessionSetup,
) -> Result<(AgentSession, Opened), Failure> {
    let Workplace::Restore { agent_session, .. } = &spec.workplace else {
        return new_agent_session(client, setup, Opened::New).await;
    };
    let (id, may_replace) = match agent_session {
        OldAgentSession::None => return new_agent_session(client, setup, Opened::New).await,
        OldAgentSession::Load(id) => (id, false),
        OldAgentSession::LoadOrReplace(id) => (id, true),
        OldAgentSession::Replace => {
            return new_agent_session(client, setup, Opened::Replaced).await;
        }
        OldAgentSession::LeftBehind { .. } => {
            return new_agent_session(client, setup, Opened::Moved).await;
        }
    };
    let id = SessionId::new(id.as_str());
    match client.restore(capabilities, &id, setup).await {
        Ok(Some(session)) => Ok((session, opened_by_restore(capabilities))),
        Ok(None) if !may_replace => Err(cant_restore(spec)),
        Err(error) if !may_replace || i32::from(error.code) != AGENT_SESSION_NOT_FOUND => {
            Err(agent_failure(&error))
        }
        Ok(None) | Err(_) => new_agent_session(client, setup, Opened::Replaced).await,
    }
}

async fn new_agent_session(
    client: &AcpClient,
    setup: &SessionSetup,
    opened: Opened,
) -> Result<(AgentSession, Opened), Failure> {
    client
        .new_session(setup)
        .await
        .map(|session| (session, opened))
        .map_err(|error| agent_failure(&error))
}

fn opened_by_restore(capabilities: &AgentCapabilities) -> Opened {
    match client::restore_kind(capabilities) {
        Restore::Resume => Opened::Resumed,
        Restore::Load | Restore::StartAgain => Opened::Loaded,
    }
}

fn breaks_the_id_rule(shown_name: &str) -> Failure {
    internal_failure(format!(
        "{shown_name} sent an agent session ID that tako can't use."
    ))
}

fn cant_restore(spec: &ArmSpec) -> Failure {
    internal_failure(format!(
        "{} can't load or resume its agent session. Start the arm again.",
        spec.shown_name
    ))
}

fn mark_the_change(modes: &mut ArmModes, marks: &Events) {
    if marks.send(AgentEvent::ModeTaken).is_ok() {
        modes.ignore_reports_until_caught_up();
    }
}

pub async fn set_mode(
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

fn internal_failure(message: String) -> Failure {
    Failure {
        code: code::INTERNAL_ERROR,
        message,
        details: None,
    }
}

fn cant_save(message: String) -> Failure {
    Failure {
        code: code::CANT_SAVE_A_COPY,
        message,
        details: None,
    }
}

fn agent_failure(error: &Error) -> Failure {
    Failure {
        code: i32::from(error.code),
        message: error.message.clone(),
        details: None,
    }
}

impl Runner {
    async fn live(mut self, mut commands: Commands) {
        self.empty_the_context();
        let early = self.early_events();
        self.keep_replay(&early);
        self.notify_started();
        self.handle_early(early).await;
        self.start_next_turn().await;
        self.daemon.arm_has_started_again(&self.spec.arm);
        loop {
            self.apply_pending_mode().await;
            self.start_next_turn().await;
            let flow = tokio::select! {
                biased;
                command = commands.recv() => match command {
                    Some(Command::PromptWaits) => Flow::Go,
                    Some(Command::Cancel) => {
                        self.cancel();
                        if self.turn.is_none() {
                            self.went_on();
                        }
                        Flow::Go
                    }
                    Some(Command::RecheckPermissions) => {
                        self.recheck_permissions();
                        Flow::Go
                    }
                    Some(Command::SetMode(mode, reply)) => {
                        let outcome = self.switch_mode(mode).await;
                        let _ = reply.send(outcome);
                        Flow::Go
                    }
                    Some(Command::Stop(StopKind::Restart, done)) => {
                        self.stop_to_restart().await;
                        let _ = done.send(());
                        return;
                    }
                    Some(Command::Stop(kind, done)) => {
                        self.stop(kind).await;
                        let _ = done.send(());
                        return;
                    }
                    Some(Command::Attach(done)) if self.is_busy() => {
                        let _ = done.send(false);
                        Flow::Go
                    }
                    Some(Command::Attach(done)) => {
                        self.stop(StopKind::Attach).await;
                        let _ = done.send(true);
                        return;
                    }
                    None => {
                        self.stop(StopKind::Arm).await;
                        return;
                    }
                },
                () = flush_time(self.flush_at), if self.flush_at.is_some() => {
                    self.flush();
                    Flow::Go
                }
                () = flush_time(self.context.due()), if self.context.due().is_some() => {
                    self.send_the_context();
                    Flow::Go
                }
                Some(event) = self.events.recv() => {
                    self.handle(event).await;
                    Flow::Go
                }
                ended = turn_end(&mut self.turn), if self.turn.is_some() => {
                    self.fixes.turn_ended().await;
                    self.end_turn(ended)
                }
                () = self.process.exited() => Flow::Crashed,
            };
            if let Flow::Crashed = flow {
                self.crashed().await;
                return;
            }
        }
    }

    fn early_events(&mut self) -> Vec<AgentEvent> {
        std::iter::from_fn(|| self.events.try_recv().ok()).collect()
    }

    fn keep_replay(&mut self, early: &[AgentEvent]) {
        let mut replay = Vec::new();
        for event in early {
            match event {
                AgentEvent::Update(update) if context_meter::is_usage(update) => {
                    self.read_the_context(update);
                }
                AgentEvent::Update(update) => replay.extend(self.batch.add(update.clone())),
                _ => {}
            }
        }
        replay.extend(self.batch.flush());
        let known_values = self.daemon.secret_values();
        let replay: Vec<Value> = replay
            .into_iter()
            .filter_map(|update| {
                learning::without_the_reasons(&self.daemon, &self.spec.arm, update)
            })
            .map(|update| redact_shown(old_thread::left_out(update), &known_values))
            .collect();
        self.daemon
            .arms()
            .open_history(&self.spec.arm, self.opened, replay);
    }

    async fn handle_early(&mut self, early: Vec<AgentEvent>) {
        for event in early {
            match event {
                AgentEvent::Update(update) => self.follow_agent_mode(&update).await,
                other => self.handle(other).await,
            }
        }
    }

    fn notify_started(&self) {
        let started = ArmStarted {
            arm: self.spec.arm.clone(),
            session: self.spec.session.clone(),
            agent: self.spec.agent.clone(),
            folder: self.place.folder().to_path_buf(),
        };
        self.daemon.notify_apps(method::ARM_STARTED, started);
        self.send_history();
        self.notify_mode(None);
        let model = self.model.notice(
            &self.spec.arm,
            &self.spec.agent,
            &self.spec.shown_name,
            &self.spec.model,
        );
        self.daemon.arms().keep_model(&model);
        self.daemon.notify_apps(method::ARM_MODEL, model);
    }

    fn send_history(&self) {
        let history = self.daemon.arms().history(&self.spec.arm);
        for update in history.unwrap_or_default() {
            let update = ArmUpdate {
                arm: self.spec.arm.clone(),
                update,
            };
            self.daemon.notify_apps(method::ARM_UPDATE, update);
        }
    }

    fn notify_mode(&self, reason: Option<String>) {
        let mut notice = self.modes.notice(&self.spec.arm, reason);
        notice.deny_warning = self.gate.deny_warning(&self.daemon, self.modes.mode());
        self.daemon.arms().keep_mode(&notice);
        self.daemon.notify_apps(method::ARM_MODE, notice);
    }

    async fn switch_mode(&mut self, mode: PermissionMode) -> ArmModeOutcome {
        let mode = self.spec.fit_mode(mode);
        let (outcome, reason) = match self.modes.switch(mode) {
            Switch::Same => (ModeOutcome::Set, None),
            Switch::SetByAgent => (ModeOutcome::SetByAgent, None),
            Switch::NotOffered(reason) => (ModeOutcome::NotOffered, Some(reason)),
            Switch::Set(_) if self.turn.is_some() => {
                self.modes.defer(mode);
                (ModeOutcome::AfterTurn, None)
            }
            Switch::Set(choice) => self.take_mode(mode, choice).await,
        };
        ArmModeOutcome {
            arm: self.spec.arm.clone(),
            outcome,
            reason,
        }
    }

    async fn take_mode(
        &mut self,
        mode: PermissionMode,
        choice: ModeChoice,
    ) -> (ModeOutcome, Option<String>) {
        match self.send_mode(&choice).await {
            Ok(()) => {
                self.modes.took(mode, choice);
                self.notify_mode(None);
                (ModeOutcome::Set, None)
            }
            Err(reason) => (ModeOutcome::Failed, Some(reason)),
        }
    }

    async fn send_mode(&mut self, choice: &ModeChoice) -> Result<(), String> {
        match timeout(MODE_SET_WAIT, set_mode(&self.client, &self.session, choice)).await {
            Ok(Ok(())) => {
                mark_the_change(&mut self.modes, &self.marks);
                Ok(())
            }
            Ok(Err(error)) => {
                let known_values = self.daemon.secret_values();
                Err(tako_redact::redact(&error.message, &known_values))
            }
            Err(_) => Err(format!("{} didn't answer in time.", self.spec.shown_name)),
        }
    }

    async fn apply_pending_mode(&mut self) {
        if self.turn.is_some() {
            return;
        }
        let Some(mode) = self.modes.take_pending() else {
            return;
        };
        let reason = match self.modes.switch(mode) {
            Switch::Same | Switch::SetByAgent => None,
            Switch::NotOffered(reason) => Some(reason),
            Switch::Set(choice) => self.take_mode(mode, choice).await.1,
        };
        if reason.is_some() {
            self.notify_mode(reason);
        }
    }

    async fn follow_agent_mode(&mut self, update: &Value) {
        match self.modes.react(update) {
            Reaction::Nothing => {}
            Reaction::Changed => self.notify_mode(None),
            Reaction::SetBack => {
                let choice = self.modes.choice().clone();
                if let Err(reason) = self.send_mode(&choice).await {
                    tracing::warn!(agent = self.spec.agent, reason, "can't set the mode back");
                }
            }
        }
    }

    async fn only_read_where_arms_must(&mut self) {
        let session = self.daemon.session_file(&self.spec.session);
        let only_reads = session.is_ok_and(|file| file.only_reads.is_some());
        self.modes.set_only_reads(only_reads);
        if only_reads && self.modes.may_write() {
            self.switch_mode(PermissionMode::ReadOnly).await;
        }
    }

    fn reaches_a_plain_folder(&self) -> bool {
        self.place.your_folder().is_some() || !self.other_plain_folders.is_empty()
    }

    fn cant_only_read(&self) -> Option<Failure> {
        let must = self.modes.only_reads() && self.reaches_a_plain_folder();
        (must && self.modes.may_write()).then(|| Failure {
            code: code::MODE_NOT_OFFERED,
            message: mode::not_offered(&self.spec.shown_name, PermissionMode::ReadOnly).0,
            details: None,
        })
    }

    async fn start_next_turn(&mut self) {
        if self.turn.is_some() || !self.daemon.arms().has_a_prompt(&self.spec.arm) {
            return;
        }
        self.only_read_where_arms_must().await;
        let Some(prompt) = self.daemon.arms().next_prompt(&self.spec.arm) else {
            return;
        };
        self.daemon.save_arm_queue(&self.spec.arm);
        if let Some(failure) = self.cant_only_read() {
            self.show_turn_failure(&failure);
            return;
        }
        let prompt = if self.holds_work {
            prompt
        } else {
            prompt.for_a_new_agent_session()
        };
        self.daemon.turn_started(&self.spec.arm);
        self.notify_turn_started();
        self.modes.turn_started();
        let client = self.client.clone();
        let session = self.session.clone();
        let text = self.text_to_send(&prompt);
        let may_write = self.modes.may_write();
        let never_writes = !self.spec.may_change_files();
        let writing = self.writing_turn(may_write).filter(|_| !never_writes);
        let takes_no_lock = never_writes || !may_write;
        self.modes
            .set_turn_lacks_a_lock(takes_no_lock && self.reaches_a_plain_folder());
        let sending = Sending::default();
        let task_sending = sending.clone();
        let daemon = Arc::clone(&self.daemon);
        let fixes = self.fixes.clone();
        let (session_id, arm, repo) = (
            self.spec.session.clone(),
            self.spec.arm.clone(),
            self.spec.repo.clone(),
        );
        let task = tokio::spawn(async move {
            let writes = match writing {
                Some(writing) => Some(writing.start().await?),
                None => None,
            };
            fixes.turn_began(writes.is_some()).await;
            let answering = task_sending.send_unless_dropped(|| {
                activity::turn_began(
                    &daemon,
                    &ArmInTurn {
                        session: &session_id,
                        arm: &arm,
                        repo: &repo,
                    },
                );
                client.send_prompt(&session, &text)
            });
            let answer = match answering {
                Some(answering) => answering.await,
                None => Ok(PromptResponse::new(StopReason::Cancelled)),
            };
            let saved = match writes {
                Some(writes) => writes.end().await,
                None => SavedAfter::default(),
            };
            Ok(Ended { answer, saved })
        });
        self.turn = Some(Turn {
            prompt,
            task,
            was_answered: false,
            sending,
            sent_update: false,
            is_canceled: false,
        });
    }

    fn text_to_send(&self, prompt: &QueuedPrompt) -> String {
        let text = match &self.rules_in_system_prompt {
            Some(rules) => without_the_rules(prompt.text(), rules),
            None => prompt.text().to_string(),
        };
        let text = match &self.old_thread {
            Some(thread) => old_thread::above(&text, thread, self.place.folder()),
            None => text,
        };
        match &self.knowledge_above_a_prompt {
            Some(knowledge) if !self.holds_work => {
                business_knowledge::agent::above(&text, knowledge)
            }
            _ => text,
        }
    }

    fn writing_turn(&self, may_write: bool) -> Option<WritingTurn> {
        let turn = WritingTurn {
            daemon: Arc::clone(&self.daemon),
            session: self.spec.session.clone(),
            arm: self.spec.arm.clone(),
            place: self.place.clone(),
            other_plain_folders: Vec::new(),
        };
        if may_write {
            let other_plain_folders = self.other_plain_folders.clone();
            return Some(WritingTurn {
                other_plain_folders,
                ..turn
            });
        }
        self.place.worktree().is_some().then_some(turn)
    }

    fn is_busy(&self) -> bool {
        self.turn.is_some() || self.daemon.arms().has_a_prompt(&self.spec.arm)
    }

    fn take_turn(&mut self) -> Option<Turn> {
        let turn = self.turn.take();
        if turn.is_some() {
            self.known_calls.forget();
            self.daemon.turn_ended(&self.spec.arm);
        }
        turn
    }

    async fn handle(&mut self, event: AgentEvent) {
        match event {
            AgentEvent::Update(update) => {
                self.follow_agent_mode(&update).await;
                let was_stopped = self.turn.as_ref().is_some_and(|turn| turn.is_canceled);
                self.fixes.hear(&update, was_stopped).await;
                self.handle_update(update);
            }
            AgentEvent::ModeTaken => self.modes.caught_up(),
            AgentEvent::Permission(request) => self.handle_permission(*request),
            AgentEvent::SignIn(request) if self.spec.bot.is_some() => {
                let names = self.spec.bot.iter().flat_map(|bot| bot.setup.mcp.clone());
                let names: Vec<String> = names.collect();
                servers::decline_sign_in(&self.daemon, &self.spec.session, &names, *request);
            }
            AgentEvent::SignIn(request) => {
                let asker = Asker {
                    owner: self.sign_in_owner(),
                    agent: &self.spec.agent,
                    session: Some(&self.spec.session),
                };
                asked::ask(&self.daemon, asker, *request).await;
            }
            AgentEvent::SignedIn(elicitation) => {
                asked::complete(&self.daemon, &self.sign_in_owner(), &elicitation).await;
            }
        }
    }

    fn sign_in_owner(&self) -> Owner {
        Owner::Arm(self.spec.arm.clone())
    }

    fn handle_update(&mut self, update: Value) {
        if self.spec.bot.is_some() {
            bots::run::heard(&self.daemon, &self.spec.session, &update);
            if let Some(call) = self.known_calls.with(&update) {
                bots::run::uses(&self.daemon, &self.spec, &call);
            }
        }
        if let Some(turn) = self.turn.as_mut() {
            turn.sent_update = true;
            self.holds_work = true;
            self.knows_the_old_thread();
        }
        self.went_on();
        if context_meter::is_usage(&update) {
            self.read_the_context(&update);
            return;
        }
        self.known_calls.hear(&update);
        for ready in self.batch.add(update) {
            self.emit(ready);
        }
        if self.batch.has_pending() && self.flush_at.is_none() {
            self.flush_at = Some(Instant::now() + BATCH_GAP);
        }
    }

    fn empty_the_context(&self) {
        if self.opened.starts_empty() {
            let (session, arm) = (&self.spec.session, &self.spec.arm);
            self.daemon.usage().empty_the_context(session, arm);
        }
    }

    fn read_the_context(&mut self, update: &Value) {
        if let Some(context) = context_meter::context_in(update) {
            self.context.read(context, Instant::now());
        }
    }

    fn send_the_context(&mut self) {
        if let Some(context) = self.context.take(Instant::now()) {
            let (session, arm) = (&self.spec.session, &self.spec.arm);
            let usage = self.daemon.usage().set_context(session, arm, context);
            self.notify_usage(usage);
        }
    }

    fn count_the_turn(&mut self, response: &PromptResponse) {
        self.send_the_context();
        let turn = self.spec.turn(self.spec.arm.clone(), response);
        let usage = self.daemon.usage().turn_ended(turn);
        self.notify_usage(usage);
    }

    fn notify_usage(&self, usage: ArmUsage) {
        let changed = ArmUsageChanged {
            arm: self.spec.arm.clone(),
            usage,
        };
        self.daemon.notify_apps(method::ARM_USAGE, changed);
    }

    fn knows_the_old_thread(&mut self) {
        if self.old_thread.take().is_some()
            && let Some(id) = AgentSessionId::parse(&self.session.0)
        {
            workplace::remember_agent_session(&self.daemon, &self.spec.arm, &id);
        }
    }

    fn handle_permission(&self, asked: PermissionRequest) {
        let PermissionRequest { request, responder } = asked;
        let request = self.known_calls.fill(request);
        let decision = self.gate.decide(&self.daemon, &self.modes, &request);
        let refusal = self
            .gate
            .refusal(&self.daemon, &self.modes, &request, &decision);
        if let Some(refusal) = refusal {
            bots::run::refused(&self.daemon, &self.spec.session, refusal);
        }
        match decision {
            Decision::Answer(option) => {
                let selected = SelectedPermissionOutcome::new(option);
                let outcome = RequestPermissionOutcome::Selected(selected);
                let _ = responder.respond(RequestPermissionResponse::new(outcome));
            }
            Decision::Cancel => {
                let outcome = RequestPermissionOutcome::Cancelled;
                let _ = responder.respond(RequestPermissionResponse::new(outcome));
            }
            Decision::Ask => {
                let answered = self.modes.answered_flag();
                let allows = allow_options(&request);
                let reply = Box::new(move |outcome| {
                    note_allow(&answered, &allows, &outcome);
                    let _ = responder.respond(RequestPermissionResponse::new(outcome));
                });
                let always_allow = self.gate.always_allow(&self.daemon, &request);
                let known_values = self.daemon.secret_values();
                let opened = self.daemon.arms().open_permission(
                    &self.spec.arm,
                    &request,
                    &known_values,
                    always_allow,
                    reply,
                );
                if let Some(asked) = opened {
                    self.daemon.notify_permission_asked(asked);
                }
            }
        }
    }

    fn recheck_permissions(&self) {
        for (permission, request) in self.daemon.arms().open_requests(&self.spec.arm) {
            let Decision::Answer(option) = self.gate.decide(&self.daemon, &self.modes, &request)
            else {
                continue;
            };
            let answered = self.daemon.arms().answer_permission(&permission, &option.0);
            if let Ok(closed) = answered {
                self.daemon.notify_permission_closed(closed);
            }
        }
    }

    fn emit(&self, update: Value) {
        let Some(update) = learning::without_the_reasons(&self.daemon, &self.spec.arm, update)
        else {
            return;
        };
        let update = redact_shown(update, &self.daemon.secret_values());
        self.daemon.arms().record(&self.spec.arm, &update);
        activity::arm_did(&self.daemon, &self.spec.session, &self.spec.arm, &update);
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

    fn end_turn(&mut self, ended: TurnEnd) -> Flow {
        self.flush();
        match ended {
            Ok(ended) => {
                self.say_where_it_wrote(&ended.saved);
                let flow = self.end_started_turn(ended.answer, &ended.saved.lines);
                if let (Flow::Go, Some(message)) = (&flow, ended.saved.problem) {
                    self.show_turn_failure(&cant_save(message));
                }
                flow
            }
            Err(not_started) => {
                self.give_the_prompt_back(not_started);
                Flow::Go
            }
        }
    }

    fn say_where_it_wrote(&self, saved: &SavedAfter) {
        for folder in &saved.changed {
            writes::say_it_writes_in(&self.daemon, &self.spec.session, &self.spec.arm, folder);
        }
    }

    fn give_the_prompt_back(&mut self, not_started: NotStarted) {
        let Some(turn) = self.take_turn() else {
            return;
        };
        let (arms, arm) = (self.daemon.arms(), &self.spec.arm);
        match not_started {
            NotStarted::HoldsTooMuch(folder) => {
                plain_folders::holds_too_much(&self.daemon, &self.spec.session, &folder);
                arms.send_again(arm, turn.prompt);
                self.notify_stop_reason(QUEUED.to_string());
            }
            NotStarted::CantSave(message) => {
                arms.hold(arm, turn.prompt);
                self.show_turn_failure(&cant_save(message));
            }
        }
        self.daemon.save_arm_queue(arm);
    }

    fn show_turn_failure(&self, failure: &Failure) {
        self.spec
            .failing(Some(&self.process))
            .turn_failed(&self.daemon, failure);
    }

    fn end_started_turn(
        &mut self,
        ended: Result<PromptResponse, Error>,
        lines: &TurnLines,
    ) -> Flow {
        if ended.as_ref().is_err_and(|error| self.lost_agent(error)) {
            return Flow::Crashed;
        }
        let Some(turn) = self.take_turn() else {
            return Flow::Go;
        };
        match ended {
            Ok(response) => {
                self.knows_the_old_thread();
                self.went_on();
                sign_in::note_signed_in(&self.daemon, &self.spec.agent);
                self.count_the_turn(&response);
                self.show_what_it_did(row_end(&response), lines);
                self.notify_turn_ended(&response);
                loops::runner::arm_ended(&self.daemon, &self.spec.arm, how_it_ended(&response));
                Flow::Go
            }
            Err(error) => {
                self.turn_failed(turn, &error);
                Flow::Go
            }
        }
    }

    fn show_what_it_did(&self, how: HowItEnded, lines: &TurnLines) {
        let turn = ArmInTurn {
            session: &self.spec.session,
            arm: &self.spec.arm,
            repo: &self.spec.repo,
        };
        activity::turn_ended(&self.daemon, &turn, how, lines);
    }

    fn lost_agent(&self, error: &Error) -> bool {
        is_incoming_transport_closed(error)
            || is_connection_terminated(error)
            || self.process.has_exited()
    }

    fn notify_turn_started(&self) {
        let started = ArmParams {
            arm: self.spec.arm.clone(),
        };
        self.daemon.notify_apps(method::ARM_TURN_STARTED, started);
    }

    fn notify_turn_ended(&self, response: &PromptResponse) {
        let stop_reason = serde_json::to_value(response.stop_reason)
            .ok()
            .and_then(|reason| reason.as_str().map(str::to_string))
            .unwrap_or_default();
        self.notify_stop_reason(stop_reason);
    }

    fn notify_stop_reason(&self, stop_reason: String) {
        let ended = ArmTurnEnded {
            arm: self.spec.arm.clone(),
            stop_reason,
        };
        self.daemon.notify_apps(method::ARM_TURN_ENDED, ended);
    }

    fn turn_failed(&self, turn: Turn, error: &Error) {
        let Some(limit) = pause::rate_limit(i32::from(error.code), error.data.as_ref()) else {
            self.show_turn_failure(&agent_failure(error));
            self.went_on();
            loops::runner::arm_ended(&self.daemon, &self.spec.arm, RunArmState::Failed);
            return;
        };
        let failed = Waiting {
            arm: self.spec.arm.clone(),
            prompt: if turn.sent_update {
                turn.prompt.going_on()
            } else {
                turn.prompt.sent_again()
            },
        };
        self.notify_stop_reason(QUEUED.to_string());
        super::rate_limited(&self.daemon, &self.spec.agent, &limit, failed);
    }

    fn went_on(&self) {
        super::went_on(&self.daemon, &self.spec.agent, &self.spec.arm);
    }

    fn cancel(&mut self) {
        match &mut self.turn {
            Some(turn) if turn.sending.drop_unless_sent() => self.drop_waiting_turn(),
            Some(turn) => {
                turn.is_canceled = true;
                let _ = self.client.cancel(&self.session);
            }
            None => {}
        }
        self.cancel_permissions();
    }

    fn drop_waiting_turn(&mut self) {
        if let Some(turn) = self.take_turn() {
            turn.task.abort();
            self.notify_stop_reason(CANCELLED.to_string());
            loops::runner::arm_ended(&self.daemon, &self.spec.arm, RunArmState::Stopped);
        }
    }

    fn cancel_permissions(&self) {
        for closed in self.daemon.arms().cancel_permissions(&self.spec.arm) {
            self.daemon.notify_permission_closed(closed);
        }
    }

    async fn stop(mut self, kind: StopKind) {
        self.cancel();
        self.wait_for_turn_end().await;
        if kind != StopKind::Quit && client::can_close(&self.capabilities) {
            let _ = timeout(CLOSE_WAIT, self.client.close_session(&self.session)).await;
        }
        self.flush();
        self.end_process().await;
        self.show_what_it_did(HowItEnded::Stopped, &TurnLines::default());
        if kind == StopKind::BotRunEnds {
            self.daemon.arms().keep_history(&self.spec.arm);
        }
        if kind == StopKind::Quit {
            forget_arm(&self.daemon, &self.spec.arm);
        } else {
            end_arm(&self.daemon, &self.spec);
        }
        if kind == StopKind::Arm {
            workplace::forget_agent_session(&self.daemon, &self.spec.arm);
            loops::runner::arm_ended(&self.daemon, &self.spec.arm, RunArmState::Stopped);
        }
        temp::remove(&self.spec.temp);
        self.daemon.notify_apps(
            method::ARM_STOPPED,
            ArmParams {
                arm: self.spec.arm.clone(),
            },
        );
    }

    async fn stop_to_restart(mut self) {
        let way_back = WayBack {
            retry: self.turn.as_ref().and_then(Turn::retry),
            loses_agent_session: !self.holds_work,
        };
        self.cancel();
        self.wait_for_turn_end().await;
        self.flush();
        self.end_process().await;
        self.show_what_it_did(HowItEnded::Stopped, &TurnLines::default());
        self.daemon.mcp().tokens().end_arm(&self.spec.arm);
        temp::remove(&self.spec.temp);
        if self.daemon.arm_restarts(&self.spec.arm, way_back) {
            super::drain(&self.daemon, &self.spec.agent);
        }
    }

    async fn wait_for_turn_end(&mut self) {
        let Some(mut turn) = self.take_turn() else {
            return;
        };
        match timeout(TURN_END_WAIT, turn.end()).await {
            Ok(Ok(Ended {
                answer: Ok(response),
                saved,
            })) => {
                self.flush();
                self.say_where_it_wrote(&saved);
                self.show_what_it_did(HowItEnded::Stopped, &saved.lines);
                self.notify_turn_ended(&response);
            }
            Ok(_) => {}
            Err(_) => turn.let_go(),
        }
    }

    async fn end_process(&mut self) {
        if let Some(driver) = self.driver.take() {
            let _ = timeout(CLOSE_WAIT, driver.close()).await;
        }
        self.process.stop().await;
        self.cancel_permissions();
        asked::cancel(&self.daemon, &self.sign_in_owner());
    }

    async fn take_last_words(&mut self) {
        let answer = match self.turn.as_mut() {
            Some(turn) if !turn.was_answered => timeout(LAST_WORDS_WAIT, turn.end()).await.ok(),
            _ => None,
        };
        for event in self.early_events() {
            if let AgentEvent::Update(update) = event {
                self.handle_update(update);
            }
        }
        self.flush();
        if let Some(Ok(Ended {
            answer: Ok(response),
            saved,
        })) = answer
        {
            self.say_where_it_wrote(&saved);
            self.take_turn();
            self.went_on();
            self.show_what_it_did(row_end(&response), &saved.lines);
            self.notify_turn_ended(&response);
        }
    }

    async fn crashed(mut self) {
        self.take_last_words().await;
        self.end_process().await;
        let turn = self.turn.take();
        let was_in_turn = turn.is_some();
        let failure = internal_failure(format!("{} stopped.", self.spec.shown_name));
        let way_back = WayBack {
            retry: turn.as_ref().and_then(Turn::retry),
            loses_agent_session: !self.holds_work,
        };
        if let Some(turn) = turn {
            turn.let_go();
        }
        self.daemon.mcp().tokens().end_arm(&self.spec.arm);
        temp::remove(&self.spec.temp);
        self.spec
            .failing(Some(&self.process))
            .arm_failed(&self.daemon, &failure, way_back);
        if was_in_turn {
            self.daemon.failed_arms_turn_ended(&self.spec.arm);
        }
    }
}

fn how_it_ended(response: &PromptResponse) -> RunArmState {
    match response.stop_reason {
        StopReason::Cancelled => RunArmState::Stopped,
        _ => RunArmState::Done,
    }
}

fn row_end(response: &PromptResponse) -> HowItEnded {
    match response.stop_reason {
        StopReason::Cancelled => HowItEnded::Stopped,
        _ => HowItEnded::Done,
    }
}

fn allow_options(request: &RequestPermissionRequest) -> Vec<PermissionOptionId> {
    request
        .options
        .iter()
        .filter(|option| {
            matches!(
                option.kind,
                PermissionOptionKind::AllowOnce | PermissionOptionKind::AllowAlways
            )
        })
        .map(|option| option.option_id.clone())
        .collect()
}

fn note_allow(
    answered: &AtomicBool,
    allows: &[PermissionOptionId],
    outcome: &RequestPermissionOutcome,
) {
    if let RequestPermissionOutcome::Selected(selected) = outcome
        && allows.contains(&selected.option_id)
    {
        answered.store(true, Ordering::SeqCst);
    }
}

async fn turn_end(turn: &mut Option<Turn>) -> TurnEnd {
    match turn.as_mut() {
        Some(turn) => turn.end().await,
        None => std::future::pending().await,
    }
}

async fn flush_time(flush_at: Option<Instant>) {
    match flush_at {
        Some(at) => sleep_until(at).await,
        None => std::future::pending().await,
    }
}

#[cfg(test)]
mod tests;
