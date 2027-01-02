use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use jiff::ZonedDateTime;
use serde_json::Value;
use tako_platform::sandbox::SandboxState;
use tako_protocol::RpcError;
use tako_protocol::bot::{
    Bot, BotContent, BotFields, BotId, BotList, BotRuns, BotStarted, BotTrigger, Face,
    SandboxCheck, StartedBy,
};
use tako_protocol::types::{Empty, SessionId};

use crate::bots::found::{self, Found};
use crate::bots::{self, confine, line, run, webhooks};
use crate::daemon::Daemon;
use crate::definitions::bot::{self as file, Heartbeat, Trigger, Watches};
use crate::params::field;
use crate::session_methods::in_background;
use crate::switches;
use crate::timer::Kind;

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

pub async fn set_on(daemon: Arc<Daemon>, params: Option<Value>) -> Result<Empty, RpcError> {
    let bot: BotId = field(params.as_ref(), "bot")?;
    let on: bool = field(params.as_ref(), "on")?;
    let found = found::one(&daemon, &bot).await?;
    if let (true, Some(folder)) = (on, &found.folder) {
        switches::check_trust(&daemon, bot.repo.as_ref(), folder).await?;
    }
    let changing = Arc::clone(&daemon);
    in_background(move || turn(&changing, &found, on)).await??;
    bots::changed(&daemon);
    Ok(Empty {})
}

fn turn(daemon: &Daemon, found: &Found, on: bool) -> Result<(), RpcError> {
    let BotId { repo, name } = &found.id;
    match repo {
        None => switches::turn_yours(daemon, Kind::Bots, name, on),
        Some(repo) => {
            let folder = found.folder.as_deref().filter(|_| on);
            switches::turn_in_a_repo::<file::Bot>(daemon, repo, name, folder)?;
            daemon.timer().starts_over(&line::key_of_bot(found));
            Ok(())
        }
    }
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
    Bot {
        webhook: webhooks::shown(daemon, &found),
        content: match found.read {
            Ok(read) => BotContent::Fields(fields_of(read, &found.path, found.on, now)),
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

fn fields_of(bot: file::Bot, path: &Path, on: bool, now: &ZonedDateTime) -> BotFields {
    BotFields {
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
