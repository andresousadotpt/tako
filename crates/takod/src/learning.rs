mod compare;
mod dial;
mod dose;
mod guess;
mod of_run;

pub use dial::{LearningDial, dial_of};
pub use guess::answer;
pub use of_run::LearningOfRun;

use std::sync::Arc;

use tako_protocol::types::SessionId;

use crate::daemon::Daemon;

pub fn follow(daemon: &Arc<Daemon>, session: &SessionId) {
    guess::ask_when_its_time(daemon, session);
    let (daemon, session) = (Arc::clone(daemon), session.clone());
    tokio::spawn(async move { compare::make_when_both_are_there(&daemon, &session).await });
}
