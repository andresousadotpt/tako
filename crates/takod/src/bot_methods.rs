use std::fs;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use jiff::ZonedDateTime;
use serde_json::Value;
use tako_platform::sandbox::SandboxState;
use tako_protocol::RpcError;
use tako_protocol::bot::setup::{
    BotAddParams, BotAdded, BotKnowledge, BotRules, BotSaveParams, BotSaved, BotSetFaceParams,
};
use tako_protocol::bot::{
    Bot, BotContent, BotFields, BotId, BotList, BotRuns, BotStarted, BotTrigger, Face,
    SandboxCheck, StartedBy,
};
use tako_protocol::types::{Empty, SessionId};

use crate::bots::found::{self, Found};
use crate::bots::{self, confine, line, run, servers, setup, webhooks};
use crate::daemon::Daemon;
use crate::definitions::bot::{self as file, Heartbeat, Trigger, Watches};
use crate::mcp::yours;
use crate::params::field;
use crate::session_methods::in_background;
use crate::switches;
use crate::trust::digest;

pub async fn list(daemon: Arc<Daemon>) -> Result<BotList, RpcError> {
    let all = found::all(&daemon).await;
    let now = daemon.config().clock.now();
    let bots = in_background(move || {
        let shown = |found| shown(&daemon, found, &now);
        all.bots.into_iter().map(shown).collect()
    });
    Ok(BotList {
        bots: bots.await?,
        not_trusted: all.to_review,
    })
}

pub async fn run(daemon: Arc<Daemon>, params: Option<Value>) -> Result<BotStarted, RpcError> {
    let bot: BotId = field(params.as_ref(), "bot")?;
    let run = run::start(&daemon, &bot, StartedBy::You).await?;
    Ok(BotStarted { run })
}

pub async fn send(daemon: Arc<Daemon>, params: Option<Value>) -> Result<BotStarted, RpcError> {
    let bot: BotId = field(params.as_ref(), "bot")?;
    let text: String = field(params.as_ref(), "text")?;
    let run = run::send(&daemon, &bot, &text).await?;
    Ok(BotStarted { run })
}

pub async fn allow_and_run(
    daemon: Arc<Daemon>,
    params: Option<Value>,
) -> Result<BotStarted, RpcError> {
    let run: SessionId = field(params.as_ref(), "run")?;
    let what: Vec<String> = field(params.as_ref(), "what")?;
    let run = run::allow_and_run(&daemon, &run, &what).await?;
    Ok(BotStarted { run })
}

pub async fn answer(daemon: Arc<Daemon>, params: Option<Value>) -> Result<Empty, RpcError> {
    let run: SessionId = field(params.as_ref(), "run")?;
    let answer: String = field(params.as_ref(), "answer")?;
    run::answer(&daemon, &run, &answer).await?;
    Ok(Empty {})
}

pub async fn stop(daemon: Arc<Daemon>, params: Option<Value>) -> Result<Empty, RpcError> {
    let bot: BotId = field(params.as_ref(), "bot")?;
    run::stop(&daemon, &bot).await?;
    Ok(Empty {})
}

pub async fn add(daemon: Arc<Daemon>, params: Option<Value>) -> Result<BotAdded, RpcError> {
    let params = params.as_ref();
    let new = BotAddParams {
        name: field(params, "name")?,
        goal: field(params, "goal")?,
        trigger: field(params, "trigger")?,
        place: field(params, "place")?,
    };
    let bot = setup::add(&daemon, new).await?;
    Ok(BotAdded { bot })
}

pub async fn save(daemon: Arc<Daemon>, params: Option<Value>) -> Result<BotSaved, RpcError> {
    let params = params.as_ref();
    let change = BotSaveParams {
        bot: field(params, "bot")?,
        hash: field(params, "hash")?,
        change: field(params, "change")?,
    };
    let hash = setup::save(&daemon, change).await?;
    Ok(BotSaved { hash })
}

pub async fn set_face(daemon: Arc<Daemon>, params: Option<Value>) -> Result<BotSaved, RpcError> {
    let params = params.as_ref();
    let face = BotSetFaceParams {
        bot: field(params, "bot")?,
        hash: field(params, "hash")?,
        png: field(params, "png")?,
    };
    let hash = setup::set_face(&daemon, face).await?;
    Ok(BotSaved { hash })
}

pub async fn delete(daemon: Arc<Daemon>, params: Option<Value>) -> Result<Empty, RpcError> {
    let bot: BotId = field(params.as_ref(), "bot")?;
    setup::delete(&daemon, &bot).await?;
    Ok(Empty {})
}

pub async fn set_on(daemon: Arc<Daemon>, params: Option<Value>) -> Result<Empty, RpcError> {
    let bot: BotId = field(params.as_ref(), "bot")?;
    let on: bool = field(params.as_ref(), "on")?;
    let found = found::one(&daemon, &bot).await?;
    if let (true, Some(folder)) = (on, &found.folder) {
        switches::check_trust(&daemon, bot.repo.as_ref(), folder).await?;
    }
    let changing = Arc::clone(&daemon);
    in_background(move || found.turn(&changing, on)).await??;
    bots::changed(&daemon);
    Ok(Empty {})
}

pub fn runs(daemon: &Daemon, params: Option<&Value>) -> Result<BotRuns, RpcError> {
    let bot: BotId = field(params, "bot")?;
    Ok(BotRuns {
        runs: daemon.runs_of_bot(&bot),
    })
}

pub async fn check_sandbox(daemon: Arc<Daemon>) -> Result<SandboxCheck, RpcError> {
    Ok(match confine::state(&daemon).await {
        SandboxState::Ready => SandboxCheck::Ready,
        SandboxState::Missing(reason) => SandboxCheck::Missing { reason },
    })
}

fn shown(daemon: &Daemon, found: Found, now: &ZonedDateTime) -> Bot {
    let key = line::key_of_bot(&found);
    let waits_in_line = daemon.timer().waits_in_line(&key);
    let paused = daemon.timer().paused(&key);
    let bot = found.read.as_ref().ok();
    let missing_server = bot.and_then(|bot| missing_server(daemon, &found, bot));
    Bot {
        webhook: webhooks::shown(daemon, &found),
        missing_server,
        content: match found.read {
            Ok(read) => BotContent::Fields(Box::new(fields_of(read, &found.path, found.on, now))),
            Err(error) => BotContent::Error(error),
        },
        newest: daemon.newest_run_of_bot(&found.id),
        id: found.id,
        path: found.path,
        on: found.on,
        waits_in_line,
        paused,
        cant_check: daemon.bots().heartbeats.cant_check(&key),
    }
}

fn missing_server(daemon: &Daemon, found: &Found, bot: &file::Bot) -> Option<String> {
    let folder = run::place::folder_of(daemon, found, bot);
    let sources = yours::sources_in(daemon, &Vec::from_iter(folder));
    servers::first_missing_in(&sources, &bot.mcp)
}

fn fields_of(bot: file::Bot, path: &Path, on: bool, now: &ZonedDateTime) -> BotFields {
    BotFields {
        reads_others: bot.reads_text_from_others(),
        hash: fs::read(path).map_or_else(|_| String::new(), |file| digest::bytes_hash(&file)),
        permissions: rules_of(&bot.permissions),
        knowledge: BotKnowledge {
            library: bot.knowledge.library,
            notes: bot.knowledge.notes,
            paths: bot.knowledge.paths,
        },
        repos: bot.repos,
        loop_name: bot.loop_name,
        mcp: bot.mcp,
        face: match bot.face {
            Face::Image(image) => Face::Image(path.with_file_name("").join(image)),
            drawn => drawn,
        },
        trigger: trigger_of(bot.trigger, on, now),
        mode: bot.mode,
        reports: bot.reports,
        goal: bot.goal,
    }
}

fn rules_of(permissions: &Value) -> BotRules {
    let list = |name: &str| {
        let rules = permissions.get(name).and_then(Value::as_array);
        let rules = rules.into_iter().flatten().filter_map(Value::as_str);
        rules.map(str::to_string).collect()
    };
    BotRules {
        allow: list("allow"),
        ask: list("ask"),
        deny: list("deny"),
    }
}

fn trigger_of(trigger: Trigger, on: bool, now: &ZonedDateTime) -> BotTrigger {
    match trigger {
        Trigger::You => BotTrigger::You,
        Trigger::Cron(cron) => {
            let next = cron.next_after(now).filter(|_| on);
            BotTrigger::Cron {
                when: cron.words(),
                next: next.map(|next| next.timestamp().to_string()),
                cron: cron.line().to_string(),
            }
        }
        Trigger::Heartbeat(Heartbeat { watches, every }) => match watches {
            Watches::YourPullRequests => BotTrigger::YourPullRequests {
                every_ms: milliseconds(every),
            },
            Watches::Command(run) => BotTrigger::Command {
                run,
                every_ms: milliseconds(every),
            },
        },
        Trigger::Webhook { events } => BotTrigger::Webhook { events },
    }
}

fn milliseconds(time: Duration) -> u64 {
    u64::try_from(time.as_millis()).unwrap_or(u64::MAX)
}
