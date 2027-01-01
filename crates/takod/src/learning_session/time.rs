use serde::{Deserialize, Serialize};
use serde_json::Value;
use tako_protocol::RpcError;
use tako_protocol::learning_session::{TaskTimeParams, TimeReply, TimeUsed};
use tako_protocol::types::Empty;

use super::trace::Trace;
use super::{CLOSE, EXPLAIN};
use crate::daemon::Daemon;
use crate::loops::record::TaskRun;
use crate::params::field;

const SECONDS_IN_A_MINUTE: u32 = 60;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Time {
    pub seconds: u32,
    pub has_no_limit: bool,
}

impl Time {
    pub fn is_over(self, minutes: u32) -> bool {
        !self.has_no_limit && self.seconds >= minutes * SECONDS_IN_A_MINUTE
    }

    pub fn shown(self) -> TimeUsed {
        TimeUsed {
            seconds: self.seconds,
            has_no_limit: self.has_no_limit,
        }
    }

    fn after(self, reply: TimeReply) -> Time {
        match reply {
            TimeReply::Used { seconds } => Time {
                seconds: self.seconds.saturating_add(seconds),
                ..self
            },
            TimeReply::KeepGoing => Time {
                has_no_limit: true,
                ..self
            },
        }
    }
}

pub fn straight_to(run: &TaskRun) -> Option<&'static str> {
    let own = run.learns.as_ref()?;
    if !own.time.is_over(own.minutes) {
        return None;
    }
    let did_a_part = own.your_part.is_yours || own.trace.as_ref().is_some_and(Trace::has_begun);
    let still_explains = did_a_part && !own.idea.is_open;
    Some(if still_explains { EXPLAIN } else { CLOSE })
}

pub fn answer(daemon: &Daemon, params: Option<&Value>) -> Result<Empty, RpcError> {
    let params = TaskTimeParams {
        session: field(params, "session")?,
        task: field(params, "task")?,
        reply: field(params, "reply")?,
    };
    let counted = daemon.change_run(&params.session, |run| {
        let is_the_same = run.task == params.task;
        let own = run.learns.as_mut().filter(|_| is_the_same)?;
        own.time = own.time.after(params.reply);
        Some(())
    });
    let counted = counted.flatten();
    counted.ok_or_else(|| RpcError::not_found("task", &params.task.0))?;
    Ok(Empty {})
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_time_adds_up_until_you_keep_going() {
        let half = TimeReply::Used { seconds: 750 };
        let time = Time::default().after(half);
        assert!(!time.is_over(25));
        let time = time.after(half);
        assert!(time.is_over(25));
        assert!(!time.is_over(50));
        let time = time.after(TimeReply::KeepGoing).after(half);
        assert!(!time.is_over(25));
        assert_eq!(time.seconds, 2250);
    }
}
