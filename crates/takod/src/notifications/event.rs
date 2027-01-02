use tako_protocol::bot::{BotId, Reports};
use tako_protocol::notifier::{About, NotificationButton};
use tako_protocol::schedule::{RunOutcome, ScheduleId};
use tako_protocol::types::SessionId;

const NEEDS_AN_ANSWER: &str = "It needs your answer.";
const NO_REASON: &str = "Open it to see what happened.";
const GUESS_WAITS: &str = "Your guess waits";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum News {
    BotNeedsYou,
    BotIsDone(Option<Reports>),
    ScheduleFailed,
    GuessWaits,
    PracticeIsReady,
}

impl News {
    pub fn needs_you(self) -> bool {
        match self {
            News::BotNeedsYou | News::ScheduleFailed | News::GuessWaits => true,
            News::BotIsDone(_) | News::PracticeIsReady => false,
        }
    }

    pub fn button(self) -> Option<NotificationButton> {
        (self == News::ScheduleFailed).then_some(NotificationButton::AskAnAgent)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Event {
    pub about: About,
    pub news: News,
    pub title: String,
    pub text: String,
}

impl Event {
    pub fn bot_is_stuck(bot: &BotId, question: Option<&str>) -> Event {
        let text = question.unwrap_or(NEEDS_AN_ANSWER);
        about_a_bot(bot, News::BotNeedsYou, "is stuck", text)
    }

    pub fn bot_failed(bot: &BotId, why: Option<&str>) -> Event {
        let text = why.unwrap_or(NO_REASON);
        about_a_bot(bot, News::BotNeedsYou, "failed", text)
    }

    pub fn bot_is_paused(bot: &BotId, why: &str) -> Event {
        about_a_bot(bot, News::BotNeedsYou, "is paused", why)
    }

    pub fn bot_is_done(bot: &BotId, report: &str, reports: Option<Reports>) -> Event {
        about_a_bot(bot, News::BotIsDone(reports), "is done", report)
    }

    pub fn schedule_failed(schedule: &ScheduleId, outcome: &RunOutcome) -> Option<Event> {
        let text = match outcome {
            RunOutcome::Exited { code } if *code != 0 => format!("exit {code}"),
            RunOutcome::Failed { message } => message.clone(),
            _ => return None,
        };
        Some(Event {
            about: About::Schedule(schedule.clone()),
            news: News::ScheduleFailed,
            title: format!("{} failed", schedule.name),
            text,
        })
    }

    pub fn guess_waits(session: &SessionId, title: String) -> Event {
        Event {
            about: About::Session(session.clone()),
            news: News::GuessWaits,
            title,
            text: GUESS_WAITS.to_string(),
        }
    }

    pub fn practice_is_ready(count: usize) -> Event {
        let title = match count {
            1 => "1 practice item is ready".to_string(),
            _ => format!("{count} practice items are ready"),
        };
        Event {
            about: About::Practice,
            news: News::PracticeIsReady,
            title,
            text: String::new(),
        }
    }
}

fn about_a_bot(bot: &BotId, news: News, what: &str, text: &str) -> Event {
    Event {
        about: About::Bot(bot.clone()),
        news,
        title: format!("{} {what}", bot.name),
        text: text.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn schedule() -> ScheduleId {
        ScheduleId {
            repo: None,
            name: "stale-branches".to_string(),
        }
    }

    #[test]
    fn only_a_failed_run_of_a_schedule_tells_you() {
        let of = |outcome| Event::schedule_failed(&schedule(), &outcome);
        let failed = of(RunOutcome::Exited { code: 1 }).unwrap();
        assert_eq!(failed.title, "stale-branches failed");
        assert_eq!(failed.text, "exit 1");
        assert_eq!(of(RunOutcome::Exited { code: 0 }), None);
        assert_eq!(of(RunOutcome::Stopped), None);
    }

    #[test]
    fn one_item_isnt_items() {
        let title = |count| Event::practice_is_ready(count).title;
        assert_eq!(title(1), "1 practice item is ready");
        assert_eq!(title(3), "3 practice items are ready");
    }
}
