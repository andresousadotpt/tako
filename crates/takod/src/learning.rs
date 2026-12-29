mod blank;
mod coach;
mod coach_prompt;
mod compare;
mod dial;
mod dose;
mod evidence;
mod explain;
mod guess;
mod items_follow;
mod keep;
mod keep_prompt;
mod of_run;
mod retro;
mod side_arm;

pub use blank::{
    Left, answer as answer_blank, leave as leave_a_part, may_leave_a_part, part_for_you,
};
pub use coach::{ThenAsks, answered, ask, asks_for_choices, coach_of, ended as coach_ended, judge};
pub use coach_prompt::ASK_WHY;
pub use compare::{PinAt, Verdict};
pub use dial::{LearningDial, dial_of};
pub use evidence::{Found, add as add_evidence, adds_evidence, your_idea_is_a_step};
pub use explain::{Checked, answer as explain_back};
pub use guess::answer;
pub use items_follow::items_follow_the_code;
pub use keep::{
    SCRIBE, can_still_make_an_item, ended as scribe_ended, fixed_error, gives_the_place_back,
    scribe_of, takes_a_place,
};
pub use of_run::LearningOfRun;
pub use retro::{answer as answer_retro, close_compare};

pub use side_arm::calls_of;

use std::sync::Arc;

use tako_protocol::types::SessionId;

use self::guess::WhoAsks;
use crate::daemon::Daemon;
use crate::loops::run::RunState;
use crate::tasks;

pub fn after_a_restart(daemon: &Arc<Daemon>) {
    for session in daemon.runs().sessions() {
        guess::ask_about_files(daemon, &session);
        coach::gave_no_verdict(daemon, &session);
        keep::stopped_by_a_restart(daemon, &session);
        if let Some(run) = daemon.runs().get(&session) {
            explain::gave_no_answer(daemon, &run);
            blank::opens(daemon, &run);
        }
    }
}

pub fn follow(daemon: &Arc<Daemon>, session: &SessionId) {
    if guess::ask_when_it_is_time(daemon, session) == Some(WhoAsks::TheCoach) {
        tokio::spawn(coach::asks(Arc::clone(daemon), session.clone()));
    }
    if guess::cant_wait_for_the_coach(daemon, session) {
        guess::ask_about_files(daemon, session);
    }
    say_how_long_it_took(daemon, session);
    let (own_daemon, own_session) = (Arc::clone(daemon), session.clone());
    tokio::spawn(async move { explain::prepare(&own_daemon, &own_session).await });
    let (daemon, session) = (Arc::clone(daemon), session.clone());
    tokio::spawn(async move {
        compare::make_when_both_are_there(&daemon, &session).await;
        keep::starts_when_it_is_time(&daemon, &session).await;
    });
}

fn say_how_long_it_took(daemon: &Daemon, session: &SessionId) {
    let is_new = daemon.change_run(session, |run| {
        let is_over = run.run.state == RunState::Done && run.learning.took_seconds.is_none();
        run.learning.took_seconds = match run.learning.took_seconds {
            None if is_over => run.learning.seconds_since_the_start(),
            known => known,
        };
        is_over
    });
    if is_new == Some(true) {
        tasks::show_run(daemon, session);
    }
}
