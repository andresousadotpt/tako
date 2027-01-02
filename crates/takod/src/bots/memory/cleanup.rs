mod plan;
mod prompt;

use std::collections::HashSet;
use std::sync::Arc;
use std::time::Duration;

use tako_protocol::bot::BotId;

use self::plan::Plan;
use super::fact::Source;
use super::history::{self, Did};
use super::store::{Memory, Named};
use super::{Fact, FactType};
use crate::arms::kept_agent::Waits;
use crate::arms::with_no_repo::{Helper, YourAgent};
use crate::bots::changed;
use crate::daemon::Daemon;
use crate::git::Git;

pub const WAITS: Waits = Waits {
    answer: Duration::from_mins(5),
    unused: Duration::from_secs(1),
};
const HELPER: Helper = Helper {
    name: "memory-cleanup",
    session: "bot:memory-cleanup",
};
const MANY_FACTS: usize = 150;
const MANY_CHANGES: usize = 10;
const NO_AGENT: &str = "no agent is ready";

pub async fn clean_up_when_due(daemon: &Arc<Daemon>, bot: &BotId) {
    if daemon.refuse_new_work().is_err() || !is_due(daemon, bot).await {
        return;
    }
    match clean_up(daemon, bot).await {
        Ok(()) => changed(daemon),
        Err(reason) => {
            let reason = tako_redact::redact(&reason, &daemon.secret_values());
            tracing::warn!(bot = bot.name, reason, "can't clean up a bot's memory");
        }
    }
}

async fn is_due(daemon: &Arc<Daemon>, bot: &BotId) -> bool {
    let (memory, git) = (memory_of(daemon, bot), daemon.git().await);
    let looked = tokio::task::spawn_blocking(move || {
        let changes = history::changes_since_the_cleanup(&git, &memory.folder()).unwrap_or(0);
        let facts = to_send(&memory).len();
        facts > 1 && (changes >= MANY_CHANGES || (facts > MANY_FACTS && changes > 0))
    });
    looked.await.unwrap_or(false)
}

async fn clean_up(daemon: &Arc<Daemon>, bot: &BotId) -> Result<(), String> {
    let agent = YourAgent::of(daemon).ok_or(NO_AGENT)?;
    let spec = HELPER.spec(daemon, agent).await?;
    let memory = memory_of(daemon, bot);
    let sent = tokio::task::spawn_blocking(move || prompt::whole_facts(to_send(&memory)));
    let sent = sent.await.map_err(|error| error.to_string())?;
    let prompt = prompt::asks(&sent, &daemon.secret_values())?;
    let helper = daemon.memory_cleanup();
    let answer = helper.ask(daemon, spec, &prompt, WAITS, || true).await?;
    let Some(answer) = answer else {
        return Ok(());
    };
    let plan = Plan::read(&answer, &sent, &daemon.secret_values()).unwrap_or_else(|| {
        tracing::warn!(
            bot = bot.name,
            "the answer about a bot's memory has no plan"
        );
        Plan::default()
    });
    let git = daemon.git().await;
    let (daemon, bot) = (Arc::clone(daemon), bot.clone());
    let applied = tokio::task::spawn_blocking(move || apply(&daemon, &git, &bot, &sent, &plan));
    applied.await.map_err(|error| error.to_string())?
}

fn memory_of(daemon: &Daemon, bot: &BotId) -> Memory {
    Memory::of(&daemon.config().home, bot)
}

fn to_send(memory: &Memory) -> Vec<Named<Fact>> {
    let is_yours = |fact: &Fact| fact.fields.fact_type == FactType::Answer;
    let facts = memory.facts().into_iter();
    facts
        .filter(|fact| fact.what.fields.stale.is_none() && !is_yours(&fact.what))
        .collect()
}

fn apply(
    daemon: &Daemon,
    git: &Git,
    bot: &BotId,
    sent: &[Named<Fact>],
    plan: &Plan,
) -> Result<(), String> {
    let _one_at_a_time = daemon.bots().changes_memory();
    let memory = memory_of(daemon, bot);
    if memory.facts().is_empty() {
        return Ok(());
    }
    let waiting = waiting_changes(&memory);
    let is_as_sent = |name: &String| {
        let was = sent.iter().find(|fact| fact.name == *name);
        let now = memory.fact(name);
        let is_the_same =
            matches!((was, &now), (Some(was), Some(now)) if was.what.says_the_same_as(now));
        is_the_same && !waiting.contains(name)
    };
    let mut touched = Vec::new();
    let (mut merged, mut stale) = (0, 0);
    let cant = |error: std::io::Error| error.to_string();
    for merge in &plan.merges {
        if !merge.names.iter().all(is_as_sent) {
            continue;
        }
        let Some((kept, doubles)) = merge.names.split_first() else {
            continue;
        };
        let facts: Vec<Fact> = merge
            .names
            .iter()
            .filter_map(|name| memory.fact(name))
            .collect();
        let Some(fact) = one_of(&facts, &merge.description, &merge.text) else {
            continue;
        };
        memory.write(kept, &fact).map_err(cant)?;
        for double in doubles {
            memory.remove(double).map_err(cant)?;
        }
        merged += merge.names.len();
        touched.extend(merge.names.iter().cloned());
    }
    for wrong in plan.stale.iter().filter(|wrong| is_as_sent(&wrong.name)) {
        let Some(mut fact) = memory.fact(&wrong.name) else {
            continue;
        };
        fact.fields.stale = Some(wrong.why.clone());
        memory.write(&wrong.name, &fact).map_err(cant)?;
        stale += 1;
        touched.push(wrong.name.clone());
    }
    memory
        .write_index(daemon.config().clock.now().date())
        .map_err(cant)?;
    let paths = touched.iter().map(|name| memory.fact_in_home(name));
    let paths: Vec<_> = paths.chain([memory.index_in_home()]).collect();
    daemon.index_now(&paths);
    let message = Did::TidyUp.subject(&format!("{merged} merged, {stale} marked as stale"));
    history::keep_also_empty(git, &memory.folder(), &message).map_err(|error| error.to_string())
}

fn waiting_changes(memory: &Memory) -> HashSet<String> {
    let waiting = memory.waiting().into_iter();
    waiting
        .filter_map(|fact| fact.what.fields.replaces.or(fact.what.fields.removes))
        .collect()
}

fn one_of(facts: &[Fact], description: &str, text: &str) -> Option<Fact> {
    let mut fact = facts.first()?.clone();
    if let Some(outside) = facts
        .iter()
        .find(|fact| fact.fields.source == Source::Outside)
    {
        fact.fields.source = Source::Outside;
        fact.fields.from.clone_from(&outside.fields.from);
    }
    let created = facts.iter().map(|fact| &fact.fields.created).min()?;
    let last_used = facts.iter().map(|fact| &fact.fields.last_used).max()?;
    fact.fields.created.clone_from(created);
    fact.fields.last_used.clone_from(last_used);
    fact.fields.description = description.to_string();
    fact.text = text.to_string();
    Some(fact)
}

#[cfg(test)]
mod tests {
    use super::super::Outcome;
    use super::super::change::tests::{Inbox, add, new_text};
    use super::plan::{Merge, Stale};
    use super::*;
    use crate::git::test_repo;

    const OLD: &str = "staging-moved";
    const NEW: &str = "where-staging-is";
    const TIMES: &str = "cron-times";

    fn inbox() -> Inbox {
        let inbox = Inbox::empty();
        for (source, description, text) in [
            (Source::Chat, "Where staging is", "On port 80."),
            (Source::Chat, "Staging moved", "To port 81."),
            (Source::Chat, "Cron times", "Use UTC."),
        ] {
            inbox.make(source, add(description, text)).unwrap();
        }
        inbox
    }

    fn plan() -> Plan {
        Plan {
            merges: vec![Merge {
                names: vec![NEW.to_string(), OLD.to_string()],
                description: "Where staging is".to_string(),
                text: "On port 81.".to_string(),
            }],
            stale: vec![Stale {
                name: TIMES.to_string(),
                why: "The user wants local time.".to_string(),
            }],
        }
    }

    fn tidy(inbox: &Inbox, sent: &[Named<Fact>]) {
        apply(&inbox.daemon, &test_repo::git(), &inbox.bot, sent, &plan()).unwrap();
    }

    fn changes(inbox: &Inbox) -> usize {
        history::changes_since_the_cleanup(&test_repo::git(), &inbox.memory().folder()).unwrap()
    }

    #[test]
    fn doubles_become_one_fact_and_a_wrong_one_leaves_the_index() {
        let inbox = inbox();
        assert_eq!(changes(&inbox), 3);
        tidy(&inbox, &to_send(&inbox.memory()));
        let memory = inbox.memory();
        assert_eq!(memory.fact(OLD), None);
        assert_eq!(memory.fact(NEW).unwrap().text, "On port 81.");
        let today = inbox.daemon.config().clock.now().date();
        assert_eq!(memory.index(today), format!("- {NEW}: Where staging is"));
        let why = memory.fact(TIMES).unwrap().fields.stale;
        assert_eq!(why.as_deref(), Some("The user wants local time."));
        assert_eq!(changes(&inbox), 0);
    }

    #[test]
    fn a_fact_that_changed_in_the_meantime_stays_as_it_is() {
        let inbox = inbox();
        let sent = to_send(&inbox.memory());
        inbox
            .make(Source::Chat, new_text(OLD, "To port 82."))
            .unwrap();
        let waits = inbox.make(Source::Outside, new_text(TIMES, "Any."));
        assert_eq!(waits, Ok(Outcome::Waits(TIMES.to_string())));
        tidy(&inbox, &sent);
        let memory = inbox.memory();
        assert_eq!(memory.fact(OLD).unwrap().text, "To port 82.");
        assert_eq!(memory.fact(NEW).unwrap().text, "On port 80.");
        assert_eq!(memory.fact(TIMES).unwrap().fields.stale, None);
        assert_eq!(changes(&inbox), 0);
    }

    #[test]
    fn a_merge_with_something_from_outside_says_so() {
        let fact = |source, from: Option<&str>, created: &str| {
            let mut fact = super::super::fact::tests::fact("Staging", "2026-12-20");
            fact.fields.source = source;
            fact.fields.from = from.map(str::to_string);
            fact.fields.created = created.to_string();
            fact
        };
        let facts = [
            fact(Source::Chat, None, "2026-12-10"),
            fact(Source::Outside, Some("the web"), "2026-12-01"),
        ];
        let merged = one_of(&facts, "Staging", "Port 81.").unwrap();
        assert_eq!(merged.fields.source, Source::Outside);
        assert_eq!(merged.fields.from.as_deref(), Some("the web"));
        assert_eq!(merged.fields.created, "2026-12-01");
    }

    #[test]
    fn your_answers_stay_word_for_word() {
        let inbox = inbox();
        let mut answer = inbox.memory().fact(TIMES).unwrap();
        answer.fields.fact_type = FactType::Answer;
        inbox.memory().write(TIMES, &answer).unwrap();
        let sent = to_send(&inbox.memory());
        assert!(sent.iter().all(|fact| fact.name != TIMES));
        tidy(&inbox, &sent);
        assert_eq!(inbox.memory().fact(TIMES).unwrap(), answer);
    }
}
