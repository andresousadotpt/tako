mod ending;
mod place;
mod prompt;

use std::sync::Arc;
use std::time::Duration;

use tako_protocol::arm::ArmId;
use tako_protocol::bot::{BotId, BotRunState, Refusal, StartedBy};
use tako_protocol::types::SessionId;
use tako_protocol::{RpcError, code};

use self::ending::Ending;
pub use self::ending::{finish, left_by_a_stopped_takod};
use super::found::{self, Found};
use super::record::{BotRecord, Setup};
use super::servers;
use crate::arm_methods::{self, NewArm};
use crate::arms;
use crate::daemon::Daemon;
use crate::definitions::bot::Bot;
use crate::loops::record::RunArmState;
use crate::model_settings::{Levels, your_default};
use crate::sessions::NewBotRun;
use crate::sessions::file::SessionFile;

const TURNS_WITH_NO_END: u32 = 3;
const LAST_WORDS: Duration = Duration::from_secs(30);
const NO_AGENT: &str = "Pick your default model and agent in Settings first. A bot uses them.";
const NO_LOOPS_YET: &str = "tako can't run a bot with a loop yet.";
const RUN_NAME: &str = "%Y-%m-%d-%H%M";

pub async fn start(
    daemon: &Arc<Daemon>,
    id: &BotId,
    started_by: StartedBy,
) -> Result<SessionId, RpcError> {
    daemon.refuse_new_work()?;
    let found = found::one(daemon, id).await?;
    let bot = ready_to_run(&found)?;
    let folder = place::find(daemon, &found, bot).await?;
    let agent = agent(daemon).ok_or_else(|| RpcError::invalid_request(NO_AGENT))?;
    let session = daemon.open_bot_run(NewBotRun {
        record: new_record(daemon, id, bot, started_by),
        mode: bot.mode,
        folder,
    })?;
    super::changed(daemon);
    if let Err(error) = begin(daemon, &session, bot, agent).await {
        finish(daemon, &session, Ending::failed(error.message)).await;
    }
    Ok(session)
}

fn ready_to_run(found: &Found) -> Result<&Bot, RpcError> {
    let bot = found
        .read
        .as_ref()
        .map_err(|error| RpcError::invalid_request(error.message.clone()))?;
    if !found.on {
        let message = format!("Turn {} on first.", bot.name);
        return Err(RpcError::invalid_request(message));
    }
    if bot.loop_name.is_some() {
        return Err(RpcError::invalid_request(NO_LOOPS_YET));
    }
    Ok(bot)
}

fn agent(daemon: &Daemon) -> Option<String> {
    let yours = your_default(daemon).and_then(|yours| yours.agent);
    yours.or_else(|| daemon.newest_arm().map(|arm| arm.agent))
}

fn new_record(daemon: &Daemon, id: &BotId, bot: &Bot, started_by: StartedBy) -> BotRecord {
    let now = daemon.config().clock.now();
    BotRecord {
        bot: id.clone(),
        run: now.strftime(RUN_NAME).to_string(),
        setup: Setup::of(bot),
        started_by,
        started: now.timestamp().to_string(),
        ended: None,
        state: BotRunState::Working,
        report: None,
        why: None,
        problems: Vec::new(),
        refusals: Vec::new(),
        only_the_agents_sandbox: None,
        config_changes: Vec::new(),
        commit: None,
        turns_with_no_end: 0,
    }
}

async fn begin(
    daemon: &Arc<Daemon>,
    session: &SessionId,
    bot: &Bot,
    agent: String,
) -> Result<(), RpcError> {
    if let Some(missing) = servers::first_missing(daemon, session, &bot.mcp).await {
        return Err(RpcError::invalid_request(servers::needs(&missing)));
    }
    let new = NewArm {
        session: session.clone(),
        repo: None,
        agent,
        worktree_of: None,
        joins: None,
        definition: None,
        models: Levels::default(),
        rules: None,
    };
    let prompt = prompt::first(bot);
    arm_methods::start_arm(daemon, new, |_| prompt).await?;
    Ok(())
}

pub async fn stop(daemon: &Arc<Daemon>, id: &BotId) -> Result<(), RpcError> {
    let working = daemon.working_bot_run(id);
    let session = working.ok_or_else(|| {
        RpcError::new(code::INVALID_REQUEST, format!("{} isn't working.", id.name))
    })?;
    finish(daemon, &session, Ending::stopped()).await;
    Ok(())
}

pub fn refused(daemon: &Daemon, session: &SessionId, refusal: Refusal) {
    daemon.change_bot_run(session, |record| record.add_refusal(refusal));
}

pub fn failed(daemon: &Arc<Daemon>, arm: &ArmId, message: &str) {
    if let Some(session) = live_run_of(daemon, arm) {
        finish_later(daemon, session, Ending::failed(message.to_string()));
    }
}

pub fn arm_ended(daemon: &Arc<Daemon>, arm: &ArmId, how: RunArmState) -> bool {
    let Some(session) = daemon.session_of(arm).filter(|own| daemon.is_a_bots(own)) else {
        return false;
    };
    if !daemon.bots().is_live(&session) {
        return true;
    }
    match how {
        RunArmState::Done => turn_ended(daemon, session, arm),
        RunArmState::Stopped => finish_later(daemon, session, Ending::stopped()),
        _ => {}
    }
    true
}

pub fn refuse_outside_a_run(daemon: &Daemon, file: &SessionFile) -> Result<(), RpcError> {
    if file.is_yours() || daemon.bots().is_live(&file.session) {
        return Ok(());
    }
    Err(RpcError::invalid_request("This run of the bot is over."))
}

fn live_run_of(daemon: &Daemon, arm: &ArmId) -> Option<SessionId> {
    let session = daemon.session_of(arm)?;
    daemon.bots().is_live(&session).then_some(session)
}

fn turn_ended(daemon: &Arc<Daemon>, session: SessionId, arm: &ArmId) {
    let mut ending = None;
    daemon.change_bot_run(&session, |record| {
        record.turns_with_no_end += 1;
        if record.report.is_some() {
            ending = Some(Ending::done());
        } else if record.turns_with_no_end >= TURNS_WITH_NO_END {
            ending = Some(Ending::stuck());
        }
    });
    let ending = ending.or_else(|| {
        let text = prompt::go_on_or_end().to_string();
        let told = arms::submit_takos(daemon, arm, text.clone(), text);
        told.err().map(|error| Ending::failed(error.message))
    });
    if let Some(ending) = ending {
        finish_later(daemon, session, ending);
    }
}

pub fn reported(daemon: &Arc<Daemon>, session: &SessionId, report: String) {
    daemon.change_bot_run(session, |record| record.report = Some(report));
    let (daemon, session) = (Arc::clone(daemon), session.clone());
    tokio::spawn(async move {
        tokio::time::sleep(LAST_WORDS).await;
        finish(&daemon, &session, Ending::done()).await;
    });
}

fn finish_later(daemon: &Arc<Daemon>, session: SessionId, ending: Ending) {
    let daemon = Arc::clone(daemon);
    tokio::spawn(async move { finish(&daemon, &session, ending).await });
}
