use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use jiff::ZonedDateTime;
use tako_protocol::RpcError;
use tako_protocol::bot::{Bot, BotContent, BotFields, BotList, BotTrigger, Face};

use crate::bots::found::{self, Found};
use crate::daemon::Daemon;
use crate::definitions::bot::{self as file, Heartbeat, Trigger, Watches};

pub async fn list(daemon: Arc<Daemon>) -> Result<BotList, RpcError> {
    let all = found::all(&daemon).await;
    let now = daemon.config().clock.now();
    Ok(BotList {
        bots: all
            .bots
            .into_iter()
            .map(|found| shown(found, &now))
            .collect(),
        not_trusted: all.to_review,
    })
}

fn shown(found: Found, now: &ZonedDateTime) -> Bot {
    Bot {
        content: match found.read {
            Ok(read) => BotContent::Fields(fields_of(read, &found.path, found.on, now)),
            Err(error) => BotContent::Error(error),
        },
        id: found.id,
        path: found.path,
        on: found.on,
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
