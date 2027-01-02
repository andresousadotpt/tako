use std::sync::Arc;

use serde_json::Value;
use tako_protocol::arm::ArmId;
use tako_protocol::bot::BotId;
use tako_protocol::types::SessionId;

use super::prompt::is_takos_message;
use crate::arms::runner::ArmSpec;
use crate::bots::memory::change::NewFact;
use crate::bots::memory::{Change, Changer, FactType, Memory, Origin, episode, origin};
use crate::bots::record;
use crate::daemon::Daemon;
use crate::notes::title::cut;

const LONGEST_DESCRIPTION: usize = 200;

pub fn at_the_start(daemon: &Daemon, bot: &BotId) -> String {
    let today = daemon.config().clock.now().date();
    let index = Memory::of(&daemon.config().home, bot).index(today);
    tako_redact::redact(&index, &daemon.secret_values())
}

pub fn uses(daemon: &Daemon, spec: &ArmSpec, call: &Value) {
    let file = daemon.session_file(&spec.session).ok();
    let record = file.and_then(|file| file.bot);
    if record.is_none_or(|record| record.outside.is_some()) {
        return;
    }
    let own_folders = [spec.workplace.folder(), &spec.temp];
    if let Some(what) = origin::from_outside(call, spec.requests.as_ref(), &own_folders) {
        daemon.change_bot_run(&spec.session, |record| record.used_from_outside(what));
    }
}

pub async fn save_your_answer(daemon: &Arc<Daemon>, bot: BotId, question: &str, answer: &str) {
    let known_values = daemon.secret_values();
    let on_one_line = question.split_whitespace().collect::<Vec<_>>().join(" ");
    let text = format!("The question: {question}\n\nThe user's answer: {answer}");
    let change = Change::Add(NewFact {
        fact_type: FactType::Answer,
        description: cut(&on_one_line, LONGEST_DESCRIPTION),
        text: tako_redact::redact(&text, &known_values),
    });
    let git = daemon.git().await;
    let daemon = Arc::clone(daemon);
    let saved = tokio::task::spawn_blocking(move || {
        let changer = Changer {
            daemon: &daemon,
            git,
            bot: &bot,
            origin: Origin::YOUR_ANSWER,
        };
        changer.make(change)
    });
    if let Ok(Err(error)) = saved.await {
        tracing::warn!(error, "can't save your answer in a bot's memory");
    }
}

pub async fn save_the_run(daemon: &Arc<Daemon>, run: &SessionId) {
    let (daemon, run) = (Arc::clone(daemon), run.clone());
    let saved = tokio::task::spawn_blocking(move || write_the_run(&daemon, &run));
    if let Ok(Err(error)) = saved.await {
        tracing::warn!(%error, "can't save a bot's run in its memory");
    }
}

pub fn without_takos_messages(daemon: &Daemon, arm: &ArmId, mut thread: Vec<Value>) -> Vec<Value> {
    let session = daemon.session_of(arm);
    if session.is_some_and(|session| daemon.is_a_bots(&session)) {
        thread.retain(|update| !is_takos_message(update));
    }
    thread
}

pub async fn thread_from_before(daemon: &Arc<Daemon>, arm: &ArmId) -> Option<Vec<Value>> {
    let session = daemon.session_of(arm)?;
    let file = daemon.session_file(&session).ok()?;
    record::own_arm(&file).filter(|own| own.arm == *arm)?;
    let record = file.bot?;
    let memory = Memory::of(&daemon.config().home, &record.bot);
    let reading = tokio::task::spawn_blocking(move || memory.episode(&record.run));
    Some(episode::as_a_thread(&reading.await.ok()??))
}

fn write_the_run(daemon: &Daemon, run: &SessionId) -> std::io::Result<()> {
    let Ok(file) = daemon.session_file(run) else {
        return Ok(());
    };
    let own = record::own_arm(&file).map(|own| &own.arm);
    let thread = own.and_then(|arm| daemon.arms().history(arm).ok());
    let Some(record) = &file.bot else {
        return Ok(());
    };
    let text = episode::text(record, &thread.unwrap_or_default())?;
    let text = tako_redact::redact(&text, &daemon.secret_values());
    let memory = Memory::of(&daemon.config().home, &record.bot);
    memory.make_folders()?;
    memory.write_episode(&record.run, &text)?;
    daemon.index_now(&[memory.episode_in_home(&record.run)]);
    Ok(())
}
