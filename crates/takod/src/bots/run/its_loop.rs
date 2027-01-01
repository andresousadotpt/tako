use std::sync::Arc;

use tako_protocol::RpcError;
use tako_protocol::types::SessionId;

use super::ending::Ending;
use super::{finish_later, prompt};
use crate::arms;
use crate::bots::record;
use crate::daemon::Daemon;
use crate::loops::of_a_bot;
use crate::loops::record::{RunArmState, TaskRun};
use crate::loops::run::{RunState, Stopped};

pub const ITS_LOOP_WORKS: &str =
    "Your loop still works. End your turn. tako sends you what its arms hand over.";
const NO_LOOP: &str = "Your file names no loop.";

pub async fn run_its_loop(
    daemon: &Arc<Daemon>,
    session: &SessionId,
    task: &str,
) -> Result<String, RpcError> {
    let file = daemon.session_file(session)?;
    let named = file
        .bot
        .as_ref()
        .and_then(|bot| bot.setup.loop_name.clone());
    let name = named.ok_or_else(|| RpcError::invalid_request(NO_LOOP))?;
    if !daemon.bots().starts_its_loop(session) {
        return Err(RpcError::invalid_request(ITS_LOOP_WORKS));
    }
    if let Err(error) = of_a_bot::start(daemon, &file, &name, task).await {
        daemon.bots().ends_its_loop(session);
        return Err(error);
    }
    loop_moved(daemon, session, None);
    Ok(name)
}

pub fn loop_moved(daemon: &Arc<Daemon>, session: &SessionId, error: Option<&RpcError>) {
    if !daemon.bots().its_loop_works(session) {
        return;
    }
    let Some(run) = daemon.runs().get(session) else {
        return;
    };
    let Some(how) = how_it_ended(&run, error) else {
        return;
    };
    let Some(stretch) = daemon.bots().now(session) else {
        return;
    };
    if !daemon.bots().ends_its_loop(session) {
        return;
    }
    let text = prompt::after_its_loop(&how, &run.handoffs());
    if let Err(error) = tell_the_bot(daemon, session, text) {
        finish_later(daemon, stretch, Ending::failed(error.message));
    }
}

fn tell_the_bot(daemon: &Daemon, session: &SessionId, text: String) -> Result<(), RpcError> {
    let file = daemon.session_file(session)?;
    let own = record::own_arm(&file).ok_or_else(|| RpcError::not_found("run", &session.0))?;
    arms::submit_takos(daemon, &own.arm, text.clone(), text)
}

fn how_it_ended(run: &TaskRun, error: Option<&RpcError>) -> Option<String> {
    let name = &run.run.loop_name;
    let stopped = |why: String| format!("The {name} loop stopped. {why}");
    Some(match &run.run.state {
        RunState::Done => format!("The {name} loop is done."),
        RunState::Running => {
            let someone_works = run.arms.iter().any(|arm| arm.state == RunArmState::Working);
            stopped(error.filter(|_| !someone_works)?.message.clone())
        }
        RunState::Stopped { why } => stopped(why_it_stopped(why)),
        RunState::WaitsForGo | RunState::WaitsForYou { .. } | RunState::WaitsForYourPart => {
            stopped("It waits for the user.".to_string())
        }
    })
}

fn why_it_stopped(why: &Stopped) -> String {
    match why {
        Stopped::ArmFailed { arm, error } => match error {
            Some(error) => format!("{arm} failed: {error}"),
            None => format!("{arm} failed."),
        },
        Stopped::ByYou { arm } => format!("{arm} was stopped."),
        Stopped::SaidNoTooOften { arm, why } => format!("{arm} still says no: {why}"),
        Stopped::TakodCrashed => "tako stopped while it worked.".to_string(),
        Stopped::NoSource => "It found no source.".to_string(),
    }
}
