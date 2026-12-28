mod coach;
mod coach_prompt;
mod compare;
mod dial;
mod dose;
mod guess;
mod of_run;

pub use coach::{ask, coach_of, ended as coach_ended, judge};
pub use compare::{PinAt, Verdict};
pub use dial::{LearningDial, dial_of};
pub use guess::answer;
pub use of_run::LearningOfRun;

use std::sync::Arc;

use tako_protocol::types::SessionId;

use crate::daemon::Daemon;

pub fn after_a_restart(daemon: &Arc<Daemon>) {
    for session in daemon.runs().sessions() {
        guess::ask_about_files(daemon, &session);
        coach::gave_no_verdict(daemon, &session);
    }
}

pub fn follow(daemon: &Arc<Daemon>, session: &SessionId) {
    if guess::is_time_to_ask(daemon, session) {
        tokio::spawn(coach::asks(Arc::clone(daemon), session.clone()));
    }
    if guess::cant_wait_for_the_coach(daemon, session) {
        guess::ask_about_files(daemon, session);
    }
    let (daemon, session) = (Arc::clone(daemon), session.clone());
    tokio::spawn(async move { compare::make_when_both_are_there(&daemon, &session).await });
}
