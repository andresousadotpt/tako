use std::collections::HashMap;

use tako_protocol::learning_session::{TaskTimeParams, TimeReply, TimeUsed};
use tako_protocol::task::TaskId;
use tako_protocol::types::SessionId;

const SEND_AFTER: u32 = 60;

type OfTask = (SessionId, TaskId);

#[derive(Debug, Default)]
struct Counted {
    sent_up_to: u32,
    unsent: u32,
}

#[derive(Debug, Default)]
pub struct LearningTime {
    of: HashMap<OfTask, Counted>,
}

impl LearningTime {
    pub fn add_a_second(&mut self, session: &SessionId, task: &TaskId) -> bool {
        let counted = self.of.entry((session.clone(), task.clone())).or_default();
        counted.unsent += 1;
        counted.unsent >= SEND_AFTER
    }

    pub fn used(&self, session: &SessionId, task: &TaskId, known: TimeUsed) -> u32 {
        let counted = self.of.get(&(session.clone(), task.clone()));
        counted.map_or(known.seconds, |own| {
            known.seconds.max(own.sent_up_to) + own.unsent
        })
    }

    pub fn take(
        &mut self,
        session: &SessionId,
        task: &TaskId,
        known: TimeUsed,
    ) -> Option<TaskTimeParams> {
        let counted = self.of.get_mut(&(session.clone(), task.clone()))?;
        let seconds = std::mem::take(&mut counted.unsent);
        counted.sent_up_to = known.seconds.max(counted.sent_up_to) + seconds;
        (seconds > 0).then(|| TaskTimeParams {
            session: session.clone(),
            task: task.clone(),
            reply: TimeReply::Used { seconds },
        })
    }

    pub fn wasnt_sent(&mut self, params: TaskTimeParams) {
        let TimeReply::Used { seconds } = params.reply else {
            return;
        };
        if let Some(counted) = self.of.get_mut(&(params.session, params.task)) {
            counted.sent_up_to = counted.sent_up_to.saturating_sub(seconds);
            counted.unsent += seconds;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn api() -> (SessionId, TaskId) {
        (SessionId("api".to_string()), TaskId("task-1".to_string()))
    }

    fn known(seconds: u32) -> TimeUsed {
        TimeUsed {
            seconds,
            has_no_limit: false,
        }
    }

    fn after(seconds: u32) -> LearningTime {
        let (session, task) = api();
        let mut time = LearningTime::default();
        for _ in 0..seconds {
            time.add_a_second(&session, &task);
        }
        time
    }

    #[test]
    fn it_asks_to_be_sent_once_a_minute() {
        let (session, task) = api();
        let mut time = after(58);
        assert!(!time.add_a_second(&session, &task));
        assert!(time.add_a_second(&session, &task));
        time.take(&session, &task, known(0));
        assert!(!time.add_a_second(&session, &task));
    }

    #[test]
    fn a_second_counts_once_before_and_after_takod_knows_it() {
        let (session, task) = api();
        let mut time = after(40);
        assert_eq!(time.used(&session, &task, known(100)), 140);
        let sent = time.take(&session, &task, known(100)).unwrap();
        assert_eq!(sent.reply, TimeReply::Used { seconds: 40 });
        assert_eq!(time.used(&session, &task, known(100)), 140);
        assert_eq!(time.used(&session, &task, known(140)), 140);
        assert_eq!(time.take(&session, &task, known(140)), None);
    }

    #[test]
    fn what_wasnt_sent_goes_with_the_next_one() {
        let (session, task) = api();
        let mut time = after(40);
        let sent = time.take(&session, &task, known(100)).unwrap();
        time.wasnt_sent(sent);
        assert_eq!(time.used(&session, &task, known(100)), 140);
        time.add_a_second(&session, &task);
        let sent = time.take(&session, &task, known(100)).unwrap();
        assert_eq!(sent.reply, TimeReply::Used { seconds: 41 });
    }
}
