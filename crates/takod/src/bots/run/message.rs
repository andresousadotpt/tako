use std::sync::Arc;

use tako_protocol::RpcError;
use tako_protocol::arm::ArmPromptParams;
use tako_protocol::bot::{BotId, BotRun, BotRunState, StartedBy};
use tako_protocol::types::SessionId;

use super::{answer, limits, ready_to_run, start, tell};
use crate::arm_methods;
use crate::bots::record::{self, Setup};
use crate::bots::{self, found};
use crate::daemon::{Daemon, GoesOn};

const NO_MESSAGE: &str = "Write a message first.";

pub async fn send(daemon: &Arc<Daemon>, id: &BotId, text: &str) -> Result<SessionId, RpcError> {
    daemon.refuse_new_work()?;
    let text = text.trim();
    if text.is_empty() {
        return Err(RpcError::invalid_request(NO_MESSAGE));
    }
    let Some(BotRun { run, state, .. }) = daemon.newest_run_of_bot(id) else {
        return start_with(daemon, id, text).await;
    };
    match state {
        BotRunState::Working => say_while_it_works(daemon, id, &run, text).await?,
        BotRunState::Stuck => answer(daemon, &run, text).await?,
        BotRunState::Done | BotRunState::Failed | BotRunState::Stopped => {
            return go_on_after_its_end(daemon, id, run, text).await;
        }
    }
    Ok(run)
}

async fn start_with(daemon: &Arc<Daemon>, id: &BotId, text: &str) -> Result<SessionId, RpcError> {
    let text = text.to_string();
    start(daemon, id, StartedBy::Message { text }).await
}

async fn say_while_it_works(
    daemon: &Arc<Daemon>,
    id: &BotId,
    run: &SessionId,
    text: &str,
) -> Result<(), RpcError> {
    let file = daemon.session_file(run)?;
    let arm = record::own_arm(&file).map(|own| own.arm.clone());
    let arm = arm.filter(|_| daemon.bots().is_live(run)).ok_or_else(|| {
        RpcError::invalid_request(format!(
            "{} is starting or ending a run. Send it again in a moment.",
            id.name
        ))
    })?;
    daemon.change_bot_run(run, |record| record.hears_you());
    let prompt = ArmPromptParams {
        arm,
        prompt: text.to_string(),
    };
    arm_methods::send_yours(daemon, prompt).await
}

async fn go_on_after_its_end(
    daemon: &Arc<Daemon>,
    id: &BotId,
    run: SessionId,
    text: &str,
) -> Result<SessionId, RpcError> {
    let found = found::one(daemon, id).await?;
    let bot = ready_to_run(&found)?;
    let file = daemon.session_file(&run)?;
    let own = record::own_arm(&file).filter(|own| own.can_come_back());
    let Some(arm) = own.map(|own| own.arm.clone()) else {
        return start_with(daemon, id, text).await;
    };
    let with = GoesOn::WithAMessage {
        setup: Setup::of(bot),
        mode: bot.mode,
    };
    let stretch = daemon.go_on_with_bot_run(&run, with)?;
    bots::changed(daemon);
    limits::end_after_its_time(daemon, &stretch);
    tell(daemon, &stretch, arm, text).await;
    Ok(run)
}
