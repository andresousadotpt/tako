use gpui::{Context, Window};
use tako_protocol::bot::BotTrigger;

use super::events::{EVENTS, SHOWN_FIRST};
use super::{StartsWith, TriggerForm, Watches};

fn written(every_ms: u64) -> String {
    let seconds = every_ms / 1000;
    for (unit, letter) in [(24 * 3600, 'd'), (3600, 'h'), (60, 'm')] {
        if seconds > 0 && seconds.is_multiple_of(unit) {
            return format!("{}{letter}", seconds / unit);
        }
    }
    format!("{seconds}s")
}

impl TriggerForm {
    pub fn show(&mut self, trigger: &BotTrigger, window: &mut Window, cx: &mut Context<Self>) {
        match trigger {
            BotTrigger::You => self.starts_with = StartsWith::YourChat,
            BotTrigger::Cron { cron, .. } => self.show_times(cron, window, cx),
            BotTrigger::YourPullRequests { every_ms } => {
                self.starts_with = StartsWith::AChange;
                self.watches = Watches::YourPullRequests;
                self.prs_every = written(*every_ms);
            }
            BotTrigger::Command { run, every_ms } => {
                self.starts_with = StartsWith::AChange;
                self.watches = Watches::ACommand;
                self.command_every = written(*every_ms);
                self.command
                    .update(cx, |command, cx| command.set_value(run.clone(), window, cx));
            }
            BotTrigger::Webhook { events } => {
                self.starts_with = StartsWith::GitHub;
                self.events.clone_from(events);
                let shown = EVENTS[..SHOWN_FIRST].iter();
                let shown: Vec<&str> = shown.map(|one| one.name).collect();
                self.shows_more_events = events.iter().any(|one| !shown.contains(&one.as_str()));
            }
        }
        self.changed(cx);
    }
}

#[cfg(test)]
mod tests {
    use super::super::EVERY;
    use super::*;

    #[test]
    fn a_time_between_looks_reads_as_it_was_written() {
        for every in EVERY {
            let (number, unit) = every.split_at(every.len() - 1);
            let seconds = match unit {
                "d" => 24 * 3600,
                "h" => 3600,
                _ => 60,
            };
            let number: u64 = number.parse().unwrap();
            assert_eq!(written(number * seconds * 1000), every);
        }
        assert_eq!(written(90_000), "90s");
    }
}
