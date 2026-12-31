use tako_protocol::RpcError;
use tako_protocol::learner::DebtReminder;
use tako_protocol::loop_file::LoopLearning;
use tako_protocol::repo_settings::LearningDial;
use tako_protocol::types::SessionId;

use super::debt::{OpenSkip, SessionsMadeAt};
use crate::daemon::Daemon;
use crate::learning::LearningOfRun;
use crate::loops::run::RunState;

pub fn for_session(daemon: &Daemon, session: &SessionId) -> Result<Option<DebtReminder>, RpcError> {
    if daemon.session_file(session)?.debt_reminded {
        return Ok(None);
    }
    let run = daemon.runs().get(session);
    let may_ask =
        run.is_some_and(|run| run.run.state == RunState::Done && may_remind(&run.learning));
    let reminder = may_ask.then(|| {
        let skips = daemon.learner().open_skips();
        about(skips, session, &daemon.sessions_made_at())
    });
    Ok(reminder.flatten())
}

pub fn shown(daemon: &Daemon, session: &SessionId) -> Result<(), RpcError> {
    daemon
        .change_session_if_written(session, |file| file.debt_reminded = true)
        .map(drop)
}

fn may_remind(learning: &LearningOfRun) -> bool {
    learning.dial != LearningDial::Ship && learning.of_loop != LoopLearning::None
}

fn about(
    skips: Vec<OpenSkip>,
    session: &SessionId,
    sessions: &SessionsMadeAt,
) -> Option<DebtReminder> {
    let of_others = skips
        .into_iter()
        .filter(|skip| skip.session(sessions).as_ref() != Some(session));
    let of_others: Vec<OpenSkip> = of_others.collect();
    let items = of_others.len();
    let mut with_a_file = of_others
        .into_iter()
        .filter(|skip| skip.files().next().is_some());
    Some(DebtReminder {
        items: u32::try_from(items).unwrap_or(u32::MAX),
        oldest: with_a_file.next()?.shown(sessions)?,
    })
}
