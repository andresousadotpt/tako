use std::sync::Arc;

use super::ending::{Ending, finish};
use crate::bots::Stretch;
use crate::bots::record::BotRecord;
use crate::daemon::Daemon;

const MOST_TURNS: u32 = 30;
const MOST_TURNS_WITH_NO_TOOL: u32 = 3;
const MINUTE: u64 = 60;
const STOPPED_MAKING_PROGRESS: &str = "I stopped making progress.";

pub fn reached(record: &BotRecord) -> Option<Ending> {
    if record.turns_with_no_tool >= MOST_TURNS_WITH_NO_TOOL {
        return Some(Ending::stuck(STOPPED_MAKING_PROGRESS.to_string()));
    }
    (record.turns >= MOST_TURNS).then(|| not_done_after(&format!("{MOST_TURNS} turns")))
}

pub fn end_after_its_time(daemon: &Arc<Daemon>, stretch: &Stretch) {
    let (daemon, stretch) = (Arc::clone(daemon), stretch.clone());
    tokio::spawn(async move {
        let at_work = daemon.config().bots.at_work;
        tokio::time::sleep(at_work).await;
        let minutes = at_work.as_secs() / MINUTE;
        finish(
            &daemon,
            &stretch,
            not_done_after(&format!("{minutes} minutes")),
        )
        .await;
    });
}

fn not_done_after(limit: &str) -> Ending {
    Ending::stuck(format!("I worked for {limit}, and I'm not done."))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bots::record::tests::record;

    #[test]
    fn three_turns_in_a_row_with_no_tool_are_too_many() {
        let mut record = record();
        for used_a_tool in [false, false, true, false, false] {
            record.count_a_turn(used_a_tool);
            assert!(reached(&record).is_none());
        }
        record.count_a_turn(false);
        assert!(reached(&record).is_some());
        record.goes_on();
        assert!(reached(&record).is_none());
    }

    #[test]
    fn thirty_turns_are_too_many() {
        let mut record = record();
        for _ in 1..MOST_TURNS {
            record.count_a_turn(true);
            assert!(reached(&record).is_none());
        }
        record.count_a_turn(true);
        assert!(reached(&record).is_some());
    }
}
