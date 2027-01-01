mod close;
mod due;
mod explains;
mod form;
mod learning_run;
mod pick;
mod pretest;
mod prompt;
mod time;
mod trace;
mod typed_hop;
mod your_part;

use std::sync::Arc;

use tako_protocol::loop_file::LoopStage;
use tako_protocol::storage::RepoId;
use tako_protocol::types::SessionId;

use crate::daemon::Daemon;
use crate::loops::record::TaskRun;
use crate::loops::run::RunState;
use crate::loops::runner;

pub use close::{is_over as is_closed, is_said as line_is_said, is_saved as line_is_saved};
pub use due::answer as end_due_items;
pub use explains::{
    answered as explained, asks_with_the_check, asks_with_the_verdict,
    gives_back_the_earlier_question, is_asked as idea_is_asked, isnt_asked as idea_isnt_asked,
};
pub use learning_run::{LearningRun, an_item_comes_back, checked, shown};
pub use pick::{Pick, Place};
pub use pretest::{
    AnsweredFirst, AskedQuestion, FromTheCoach, answer as answer_pretest,
    answers as pretest_answers, is_asked, is_kept_from_you, isnt_ready,
};
pub use prompt::{ASK_THE_IDEA, CodeGoes, ForAnArm, check_the_idea, for_an_arm, leave_another};
pub use time::{answer as count_time, straight_to};
pub use trace::{
    AboutTheGuess, HopToFind, Map, answer as answer_trace,
    can_still_change as map_can_still_change, is_set as map_is_set, makes_the_map, map_of,
};
pub use your_part::{
    answer as answer_your_part, form_for, has_its_own_version, is_checked as your_part_is_checked,
    is_left as your_part_is_left, is_refused_once, isnt_checked, keeps_its_version,
    says_there_is_none, size_for, stays_out_of_pull_requests, there_is_none,
};

const MOST_FILES: usize = 10;
const MOST_CONCEPTS: usize = 3;

const PRETEST: &str = "pretest";
const TRACE: &str = "trace";
const EXPLAIN: &str = "explain";
const DUE: &str = "due";
const CLOSE: &str = "close";

pub fn stages_of_yours(has_a_retro: bool) -> Vec<&'static str> {
    let close = has_a_retro.then_some(CLOSE);
    [PRETEST, TRACE, EXPLAIN, DUE]
        .into_iter()
        .chain(close)
        .collect()
}

pub fn is_the_trace(stage: &LoopStage) -> bool {
    stage.name == TRACE && stage.arms.is_empty()
}

fn is_in(run: &TaskRun, stage: &str) -> bool {
    let is_here = run.run.stage().is_some_and(|own| own.name == stage);
    is_here && run.learns.is_some() && run.run.state == RunState::WaitsForYourPart
}

pub fn is_still_to_come(run: &TaskRun) -> bool {
    pretest::is_still_to_come(run) || explains::is_still_to_come(run) || due::is_still_to_come(run)
}

pub fn follow(daemon: &Arc<Daemon>, session: &SessionId) {
    pretest::asks_when_it_is_time(daemon, session);
    explains::asks_when_it_is_time(daemon, session);
    due::picks_when_it_is_time(daemon, session);
    close::asks_when_it_is_time(daemon, session);
    learning_run::ends_when_it_is_time(daemon, session);
}

pub fn after_a_restart(daemon: &Arc<Daemon>, run: &TaskRun) {
    isnt_ready(daemon, run);
    idea_isnt_asked(daemon, run);
    daemon.change_run(&run.session, |run| {
        if let Some(own) = &mut run.learns {
            own.looks_for_items = false;
        }
    });
    due::picks_when_it_is_time(daemon, &run.session);
}

pub fn can_have_a_tag(run: &TaskRun, repo: &RepoId, file: &String) -> bool {
    run.learns
        .as_ref()
        .is_none_or(|own| own.topic.repo.as_ref() == Some(repo) && own.topic.files.contains(file))
}

fn goes_on(daemon: &Arc<Daemon>, run: &TaskRun, from: &'static str) {
    let (daemon, run) = (Arc::clone(daemon), run.clone());
    tokio::spawn(async move {
        let newest = daemon.runs().get(&run.session);
        let is_there = |newest: &TaskRun| newest.task == run.task && is_in(newest, from);
        let Some(newest) = newest.filter(is_there) else {
            return;
        };
        if let Err(error) = runner::goes_on_after_your_part(&daemon, &newest).await {
            tracing::warn!(error = error.message, "a learning session can't go on");
        }
    });
}
