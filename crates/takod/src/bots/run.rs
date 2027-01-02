mod allow;
mod ending;
mod its_loop;
mod limits;
mod memory;
mod message;
mod old;
pub mod place;
mod prompt;

use std::path::PathBuf;
use std::sync::Arc;

use serde_json::Value;
use tako_protocol::RpcError;
use tako_protocol::arm::{ArmId, ArmPromptParams};
use tako_protocol::bot::{BotId, BotQuestion, BotRunState, PullRequestHead, Refusal, StartedBy};
use tako_protocol::types::SessionId;

pub use self::allow::allow_and_run;
use self::ending::Ending;
pub use self::ending::{finish, left_by_a_stopped_takod};
pub use self::its_loop::{ITS_LOOP_WORKS, loop_moved, run_its_loop};
pub use self::memory::{thread_from_before, uses, without_takos_messages};
pub use self::message::send;
pub use self::place::find as folder_of;
use super::Stretch;
use super::found::{self, Found};
use super::memory::origin::{COMMAND, PULL_REQUEST, WEBHOOK};
use super::record::{self, BotRecord, Part, PullRequestText, Setup};
use super::servers;
use crate::arm_methods::{self, NewArm};
use crate::arms;
use crate::daemon::{Daemon, GoesOn};
use crate::definitions::bot::Bot;
use crate::loops::of_a_bot;
use crate::loops::record::RunArmState;
use crate::model_settings::{Levels, your_default};
use crate::sessions::NewBotRun;
use crate::sessions::file::SessionFile;
use crate::timer::key_of;

const TOOL_CALL: &str = "tool_call";
const NO_ANSWER: &str = "Write an answer first.";
const NO_AGENT: &str = "Pick your default model and agent in Settings first. A bot uses them.";
const RUN_NAME: &str = "%Y-%m-%d-%H%M";

pub async fn start(
    daemon: &Arc<Daemon>,
    id: &BotId,
    started_by: StartedBy,
) -> Result<SessionId, RpcError> {
    daemon.refuse_new_work()?;
    let found = found::one(daemon, id).await?;
    let bot = ready_to_run(&found)?;
    let needs = find_what_it_needs(daemon, &found, bot, &started_by).await?;
    let run = open_and_begin(daemon, (id, bot), Ok(needs), started_by).await?;
    daemon.timer().resume(&key_of(id.repo.as_ref(), &id.name));
    Ok(run)
}

pub async fn start_from_the_line(
    daemon: &Arc<Daemon>,
    found: &Found,
    started_by: StartedBy,
) -> Result<(), RpcError> {
    let Ok(bot) = ready_to_run(found) else {
        return Ok(());
    };
    let needs = find_what_it_needs(daemon, found, bot, &started_by).await;
    open_and_begin(daemon, (&found.id, bot), needs, started_by).await?;
    Ok(())
}

struct Needs {
    folder: Option<PathBuf>,
    starts_at: Option<PullRequestHead>,
    agent: String,
}

async fn find_what_it_needs(
    daemon: &Arc<Daemon>,
    found: &Found,
    bot: &Bot,
    started_by: &StartedBy,
) -> Result<Needs, RpcError> {
    let folder = place::find(daemon, found, bot).await?;
    let starts_at = place::start_at(daemon, folder.as_deref(), started_by).await?;
    if let Some(name) = &bot.loop_name {
        of_a_bot::find(daemon, folder.as_deref(), name).await?;
    }
    let agent = agent(daemon).ok_or_else(|| RpcError::invalid_request(NO_AGENT))?;
    Ok(Needs {
        folder,
        starts_at,
        agent,
    })
}

async fn open_and_begin(
    daemon: &Arc<Daemon>,
    (id, bot): (&BotId, &Bot),
    needs: Result<Needs, RpcError>,
    started_by: StartedBy,
) -> Result<SessionId, RpcError> {
    let (folder, starts_at, agent) = match needs {
        Ok(needs) => (needs.folder, needs.starts_at, Ok(needs.agent)),
        Err(error) => (None, None, Err(error)),
    };
    let why_it_starts = prompt::why_it_starts(&started_by, &daemon.config().clock.now())
        .map_err(RpcError::internal)?;
    let stretch = daemon.open_bot_run(NewBotRun {
        record: BotRecord {
            starts_at,
            ..new_record(daemon, id, bot, started_by)
        },
        mode: bot.mode,
        folder,
    })?;
    keep_only_the_newest_thread(daemon, id);
    super::changed(daemon);
    limits::end_after_its_time(daemon, &stretch);
    let begun = match agent {
        Ok(agent) => {
            let message = prompt::first(bot, &why_it_starts, &memory::at_the_start(daemon, id));
            begin(daemon, &stretch.run, bot, (agent, message)).await
        }
        Err(error) => Err(error),
    };
    if let Err(error) = begun {
        finish(daemon, &stretch, Ending::failed(error.message)).await;
    }
    Ok(stretch.run)
}

fn keep_only_the_newest_thread(daemon: &Daemon, id: &BotId) {
    for older in daemon.runs_of_bot(id).into_iter().skip(1) {
        daemon.arms().forget_histories_of(&older.run);
    }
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
        outside: brings_from_outside(&started_by),
        starts_at: None,
        started_by,
        started: now.timestamp().to_string(),
        ended: None,
        state: BotRunState::Working,
        report: None,
        why: None,
        question: None,
        problems: Vec::new(),
        refusals: Vec::new(),
        only_the_agents_sandbox: None,
        config_changes: Vec::new(),
        commit: None,
        changes: None,
        asked_for: None,
        pull_request: None,
        turns: 0,
        turns_with_no_tool: 0,
    }
}

fn brings_from_outside(started_by: &StartedBy) -> Option<String> {
    match started_by {
        StartedBy::You | StartedBy::Message { .. } | StartedBy::Timer { .. } => None,
        StartedBy::PullRequests { .. } => Some(PULL_REQUEST.to_string()),
        StartedBy::Command { .. } => Some(COMMAND.to_string()),
        StartedBy::Webhook { .. } => Some(WEBHOOK.to_string()),
    }
}

async fn begin(
    daemon: &Arc<Daemon>,
    session: &SessionId,
    bot: &Bot,
    (agent, message): (String, String),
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
    arm_methods::start_arm(daemon, new, |_| message).await?;
    Ok(())
}

pub async fn answer(daemon: &Arc<Daemon>, run: &SessionId, answer: &str) -> Result<(), RpcError> {
    daemon.refuse_new_work()?;
    let answer = answer.trim();
    if answer.is_empty() {
        return Err(RpcError::invalid_request(NO_ANSWER));
    }
    let file = daemon.session_file(run)?;
    let arm = record::own_arm(&file).map(|own| own.arm.clone());
    let arm = arm.ok_or_else(|| RpcError::not_found("run", &run.0))?;
    let asked = file
        .bot
        .and_then(|record| Some((record.bot, record.question?)));
    let stretch = daemon.go_on_with_bot_run(run, GoesOn::WithAnAnswer)?;
    super::changed(daemon);
    limits::end_after_its_time(daemon, &stretch);
    if let Some((bot, question)) = asked {
        memory::save_your_answer(daemon, bot, &question.text, answer).await;
    }
    tell(daemon, &stretch, arm, answer).await;
    Ok(())
}

async fn tell(daemon: &Arc<Daemon>, stretch: &Stretch, arm: ArmId, text: &str) {
    let prompt = ArmPromptParams {
        arm,
        prompt: text.to_string(),
    };
    if let Err(error) = arm_methods::send_yours(daemon, prompt).await {
        finish(daemon, stretch, Ending::failed(error.message)).await;
    }
}

pub async fn stop(daemon: &Arc<Daemon>, id: &BotId) -> Result<(), RpcError> {
    if daemon.give_up_on_a_stuck_bot_run(id) {
        super::changed(daemon);
        return Ok(());
    }
    let working = daemon.working_bot_run(id);
    let stretch = working.and_then(|run| daemon.bots().now(&run));
    let stretch =
        stretch.ok_or_else(|| RpcError::invalid_request(format!("{} isn't working.", id.name)))?;
    finish(daemon, &stretch, Ending::stopped()).await;
    Ok(())
}

pub fn refused(daemon: &Daemon, session: &SessionId, refusal: Refusal) {
    daemon.change_bot_run(session, |record| record.add_refusal(refusal));
}

pub fn failed(daemon: &Arc<Daemon>, arm: &ArmId, message: &str) {
    if let Some(stretch) = live_run_of(daemon, arm) {
        finish_later(daemon, stretch, Ending::failed(message.to_string()));
    }
}

pub fn arm_ended(daemon: &Arc<Daemon>, arm: &ArmId, how: RunArmState) -> bool {
    let Some(session) = daemon.session_of(arm).filter(|own| daemon.is_a_bots(own)) else {
        return false;
    };
    let Some(stretch) = daemon.bots().now(&session) else {
        return true;
    };
    if is_in_its_loop(daemon, &session, arm) {
        return false;
    }
    match how {
        RunArmState::Done => turn_ended(daemon, stretch, arm),
        RunArmState::Stopped => finish_later(daemon, stretch, Ending::stopped()),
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

fn live_run_of(daemon: &Daemon, arm: &ArmId) -> Option<Stretch> {
    let session = daemon.session_of(arm)?;
    let stretch = daemon.bots().now(&session)?;
    (!is_in_its_loop(daemon, &session, arm)).then_some(stretch)
}

fn is_in_its_loop(daemon: &Daemon, session: &SessionId, arm: &ArmId) -> bool {
    let file = daemon.session_file(session);
    file.is_ok_and(|file| record::part_of(&file, arm) == Part::InItsLoop)
}

pub fn heard(daemon: &Daemon, session: &SessionId, update: &Value) {
    if update["sessionUpdate"] == TOOL_CALL {
        daemon.bots().uses_a_tool(session);
    }
}

fn turn_ended(daemon: &Arc<Daemon>, stretch: Stretch, arm: &ArmId) {
    let gets_more_to_do =
        daemon.bots().its_loop_works(&stretch.run) || daemon.arms().has_a_prompt(arm);
    let you_said_more = daemon.arms().has_your_prompt(arm);
    let used_a_tool = daemon.bots().take_used_a_tool(&stretch.run) || gets_more_to_do;
    let mut ending = None;
    daemon.change_bot_run(&stretch.run, |record| {
        if you_said_more {
            record.hears_you();
        }
        record.count_a_turn(used_a_tool);
        ending = said_it_ends(record).or_else(|| limits::reached(record));
    });
    let ending = ending.or_else(|| {
        if gets_more_to_do {
            return None;
        }
        let text = prompt::go_on_or_end().to_string();
        let told = arms::submit_takos(daemon, arm, text.clone(), text);
        told.err().map(|error| Ending::failed(error.message))
    });
    if let Some(ending) = ending {
        finish_later(daemon, stretch, ending);
    }
}

fn said_it_ends(record: &BotRecord) -> Option<Ending> {
    if record.report.is_some() {
        Some(Ending::done())
    } else if record.question.is_some() {
        Some(Ending::asked())
    } else {
        None
    }
}

pub fn reported(
    daemon: &Arc<Daemon>,
    session: &SessionId,
    report: String,
    pull_request: Option<PullRequestText>,
) {
    daemon.change_bot_run(session, |record| {
        record.report = Some(report);
        record.asked_for = pull_request;
    });
    end_after_its_last_words(daemon, session, Ending::done());
}

pub fn asked(daemon: &Arc<Daemon>, session: &SessionId, question: BotQuestion) {
    daemon.change_bot_run(session, |record| record.question = Some(question));
    end_after_its_last_words(daemon, session, Ending::asked());
}

fn end_after_its_last_words(daemon: &Arc<Daemon>, session: &SessionId, ending: Ending) {
    let Some(stretch) = daemon.bots().now(session) else {
        return;
    };
    let daemon = Arc::clone(daemon);
    tokio::spawn(async move {
        tokio::time::sleep(daemon.config().bots.for_last_words).await;
        if !you_said_more_since(&daemon, &stretch.run) {
            finish(&daemon, &stretch, ending).await;
        }
    });
}

fn you_said_more_since(daemon: &Daemon, run: &SessionId) -> bool {
    let Ok(file) = daemon.session_file(run) else {
        return false;
    };
    let waits = record::own_arm(&file).is_some_and(|own| daemon.arms().has_your_prompt(&own.arm));
    waits
        || file
            .bot
            .is_some_and(|record| said_it_ends(&record).is_none())
}

fn finish_later(daemon: &Arc<Daemon>, stretch: Stretch, ending: Ending) {
    let daemon = Arc::clone(daemon);
    tokio::spawn(async move { finish(&daemon, &stretch, ending).await });
}
