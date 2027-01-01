use std::collections::HashSet;
use std::sync::Arc;

use tako_protocol::bot::{BotId, BotRun, BotRunState};
use tako_protocol::types::SessionId;

use crate::daemon::Daemon;
use crate::session_delete;

const MOST_RUNS: usize = 50;

pub async fn delete_old_runs(daemon: &Arc<Daemon>, bot: &BotId) {
    let open = daemon.pull_requests().open_ones().into_iter();
    let with_an_open_one: HashSet<SessionId> = open.map(|(session, _)| session).collect();
    for run in too_old(&daemon.runs_of_bot(bot), &with_an_open_one) {
        if let Err(error) = session_delete::delete_with_its_work(daemon, &run).await {
            tracing::warn!(%run, error = %error.message, "can't delete an old run of a bot");
        }
    }
}

fn too_old(newest_first: &[BotRun], with_an_open_one: &HashSet<SessionId>) -> Vec<SessionId> {
    newest_first
        .iter()
        .skip(MOST_RUNS)
        .filter(|run| !matches!(run.state, BotRunState::Working | BotRunState::Stuck))
        .filter(|run| !with_an_open_one.contains(&run.run))
        .map(|run| run.run.clone())
        .collect()
}

#[cfg(test)]
mod tests {
    use tako_protocol::agent::PermissionMode;

    use super::*;
    use crate::bots::record::{BotRecord, shown, tests::record};
    use crate::sessions::file::SessionFile;

    fn id(number: usize) -> SessionId {
        SessionId(format!("fix-ci-{number}"))
    }

    fn run(number: usize, state: BotRunState) -> BotRun {
        let mut file = SessionFile::new(id(number), PermissionMode::Ask, Vec::new());
        file.bot = Some(BotRecord { state, ..record() });
        shown(&file).unwrap()
    }

    #[test]
    fn only_an_old_run_that_needs_nothing_more_is_deleted() {
        let states = [
            BotRunState::Done,
            BotRunState::Stuck,
            BotRunState::Done,
            BotRunState::Failed,
            BotRunState::Stopped,
        ];
        let mut runs: Vec<BotRun> = (0..MOST_RUNS)
            .map(|number| run(number, BotRunState::Done))
            .collect();
        assert!(too_old(&runs, &HashSet::new()).is_empty());
        let old = states.into_iter().enumerate();
        runs.extend(old.map(|(number, state)| run(MOST_RUNS + number, state)));
        let with_an_open_one = HashSet::from([id(MOST_RUNS + 2)]);
        assert_eq!(
            too_old(&runs, &with_an_open_one),
            [id(MOST_RUNS), id(MOST_RUNS + 3), id(MOST_RUNS + 4)]
        );
    }
}
