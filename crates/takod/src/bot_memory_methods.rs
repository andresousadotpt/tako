use std::cmp::Reverse;
use std::sync::Arc;

use jiff::Timestamp;
use serde_json::Value;
use tako_protocol::RpcError;
use tako_protocol::bot::{BotId, BotMemory, MemoryChange};
use tako_protocol::types::Empty;

use crate::bots::memory::limits;
use crate::bots::memory::review::{Review, Rewritten};
use crate::bots::{self, found};
use crate::daemon::Daemon;
use crate::params::field;
use crate::session_methods::in_background;

pub async fn list(daemon: Arc<Daemon>, params: Option<Value>) -> Result<BotMemory, RpcError> {
    let bot: Option<BotId> = field(params.as_ref(), "bot")?;
    match bot {
        Some(bot) => review(&daemon, bot, |review| Ok(review.all())).await,
        None => of_all_bots(daemon).await,
    }
}

async fn of_all_bots(daemon: Arc<Daemon>) -> Result<BotMemory, RpcError> {
    let bots = found::all(&daemon).await.bots;
    let git = daemon.git().await;
    in_background(move || {
        let memories = bots.iter().map(|found| {
            let git = git.clone();
            let (daemon, bot) = (&*daemon, &found.id);
            Review { daemon, git, bot }.all()
        });
        together(memories)
    })
    .await
}

fn together(memories: impl Iterator<Item = BotMemory>) -> BotMemory {
    let mut all = BotMemory {
        waiting: Vec::new(),
        changes: Vec::new(),
        facts: Vec::new(),
    };
    for memory in memories {
        all.waiting.extend(memory.waiting);
        all.changes.extend(memory.changes);
    }
    let when = |change: &MemoryChange| change.when.parse::<Timestamp>().ok();
    all.changes.sort_by_key(|change| Reverse(when(change)));
    all
}

pub async fn keep(daemon: Arc<Daemon>, params: Option<Value>) -> Result<Empty, RpcError> {
    let bot: BotId = field(params.as_ref(), "bot")?;
    let fact: String = field(params.as_ref(), "fact")?;
    let description: Option<String> = field(params.as_ref(), "description")?;
    let text: Option<String> = field(params.as_ref(), "text")?;
    let known_values = daemon.secret_values();
    let rewritten = Rewritten {
        description: description
            .map(|text| limits::description(&text, &known_values))
            .transpose()
            .map_err(RpcError::invalid_request)?,
        text: text
            .map(|text| limits::text(&text, &known_values))
            .transpose()
            .map_err(RpcError::invalid_request)?,
    };
    change(&daemon, bot, move |review| review.keep(&fact, rewritten)).await
}

pub async fn drop(daemon: Arc<Daemon>, params: Option<Value>) -> Result<Empty, RpcError> {
    let bot: BotId = field(params.as_ref(), "bot")?;
    let fact: String = field(params.as_ref(), "fact")?;
    change(&daemon, bot, move |review| review.drop(&fact)).await
}

pub async fn change_fact(daemon: Arc<Daemon>, params: Option<Value>) -> Result<Empty, RpcError> {
    let bot: BotId = field(params.as_ref(), "bot")?;
    let fact: String = field(params.as_ref(), "fact")?;
    let description: String = field(params.as_ref(), "description")?;
    let text: String = field(params.as_ref(), "text")?;
    let known_values = daemon.secret_values();
    let description = limits::description(&description, &known_values);
    let description = description.map_err(RpcError::invalid_request)?;
    let text = limits::text(&text, &known_values).map_err(RpcError::invalid_request)?;
    change(&daemon, bot, move |review| {
        review.change(&fact, description, text)
    })
    .await
}

pub async fn forget_fact(daemon: Arc<Daemon>, params: Option<Value>) -> Result<Empty, RpcError> {
    let bot: BotId = field(params.as_ref(), "bot")?;
    let fact: String = field(params.as_ref(), "fact")?;
    change(&daemon, bot, move |review| review.forget(&fact)).await
}

pub async fn undo(daemon: Arc<Daemon>, params: Option<Value>) -> Result<Empty, RpcError> {
    let bot: BotId = field(params.as_ref(), "bot")?;
    let wanted: String = field(params.as_ref(), "change")?;
    change(&daemon, bot, move |review| review.undo(&wanted)).await
}

async fn change(
    daemon: &Arc<Daemon>,
    bot: BotId,
    make: impl FnOnce(&Review) -> Result<(), String> + Send + 'static,
) -> Result<Empty, RpcError> {
    review(daemon, bot, make).await?;
    bots::changed(daemon);
    Ok(Empty {})
}

async fn review<T: Send + 'static>(
    daemon: &Arc<Daemon>,
    bot: BotId,
    look: impl FnOnce(&Review) -> Result<T, String> + Send + 'static,
) -> Result<T, RpcError> {
    found::one(daemon, &bot).await?;
    let git = daemon.git().await;
    let daemon = Arc::clone(daemon);
    let looked = in_background(move || {
        look(&Review {
            daemon: &daemon,
            git,
            bot: &bot,
        })
    });
    looked.await?.map_err(RpcError::invalid_request)
}

#[cfg(test)]
mod tests {
    use tako_protocol::bot::MemoryDid;

    use super::*;

    fn memory(bot: &str, when: &str) -> BotMemory {
        let bot = BotId {
            repo: None,
            name: bot.to_string(),
        };
        BotMemory {
            waiting: Vec::new(),
            changes: vec![MemoryChange {
                bot,
                change: "9f2c4e1b".to_string(),
                when: when.to_string(),
                did: MemoryDid::Saved,
                about: "Which emails".to_string(),
            }],
            facts: Vec::new(),
        }
    }

    #[test]
    fn the_newest_change_of_all_bots_comes_first() {
        let all = together(
            [
                memory("inbox", "2026-12-31T09:00:00+02:00"),
                memory("fix-ci", "2026-12-31T08:00:00+00:00"),
            ]
            .into_iter(),
        );
        let bots: Vec<&str> = all
            .changes
            .iter()
            .map(|one| one.bot.name.as_str())
            .collect();
        assert_eq!(bots, ["fix-ci", "inbox"]);
    }
}
