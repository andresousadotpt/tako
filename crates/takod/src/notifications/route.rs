use serde_json::Value;
use tako_protocol::bot::Reports;
use tako_protocol::notifier::{NotificationLevel, NotificationPostParams};

use super::event::{Event, News};
use crate::plain_output::plain;
use crate::story::plain_text;

const NOTIFY: &str = "notify";
const LONGEST: usize = 200;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Place {
    Notification,
    InTako,
    Nowhere,
}

pub struct Settings<'a>(&'a Value);

impl<'a> Settings<'a> {
    pub fn of(all: &'a Value) -> Settings<'a> {
        Settings(&all[NOTIFY])
    }

    pub fn lets_through(&self, event: &Event) -> bool {
        let place = match event.news {
            News::BotIsDone(Some(Reports::Notification)) => Place::Notification,
            News::BotIsDone(Some(Reports::Tako)) => Place::InTako,
            news => self.place_of(news),
        };
        place == Place::Notification
    }

    fn place_of(&self, news: News) -> Place {
        let (key, when_not_set) = match news {
            News::BotNeedsYou => ("bot_stuck", Place::Notification),
            News::BotIsDone(_) => ("bot_done", Place::Notification),
            News::ScheduleFailed => ("schedule_fails", Place::Notification),
            News::GuessWaits => ("guess_waits", Place::InTako),
            News::PracticeIsReady => ("practice_ready", Place::InTako),
            News::AgentAsks => return Place::Notification,
        };
        match &self.0[key] {
            Value::String(place) if place == "notification" => Place::Notification,
            Value::String(place) if place == "in-tako" => Place::InTako,
            Value::String(place) if place == "off" => Place::Nowhere,
            Value::Bool(false) => Place::Nowhere,
            Value::Null => when_not_set,
            value => {
                tracing::warn!(%value, "notify.{key} in settings.yaml isn't a place");
                when_not_set
            }
        }
    }

    fn follows_focus(&self) -> bool {
        self.0["focus"] != Value::Bool(false)
    }

    fn has_sound(&self) -> bool {
        self.0["sound"] == Value::Bool(true)
    }

    pub fn post_of(&self, event: &Event, known_values: &[String]) -> NotificationPostParams {
        let gets_through_a_focus = event.news.needs_you() && !self.follows_focus();
        NotificationPostParams {
            key: event.about.key(),
            kind: event.about.kind(),
            title: one_line(&event.title, known_values),
            text: one_line(&event.text, known_values),
            level: if gets_through_a_focus {
                NotificationLevel::TimeSensitive
            } else {
                NotificationLevel::Active
            },
            sound: self.has_sound(),
            button: event.news.button(),
        }
    }
}

fn one_line(text: &str, known_values: &[String]) -> String {
    let words: Vec<String> = plain(text).split_whitespace().map(str::to_string).collect();
    plain_text(&words.join(" "), LONGEST, known_values).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use serde_json::json;
    use tako_protocol::bot::BotId;
    use tako_protocol::types::SessionId;

    use super::*;

    fn bot() -> BotId {
        BotId {
            repo: None,
            name: "fix-ci".to_string(),
        }
    }

    fn stuck(text: &str) -> Event {
        Event::bot_is_stuck(&bot(), Some(text))
    }

    fn done(reports: Option<Reports>) -> Event {
        Event::bot_is_done(&bot(), "I fixed it.", reports)
    }

    fn goes_through(notify: Value, event: &Event) -> bool {
        Settings::of(&json!({ NOTIFY: notify })).lets_through(event)
    }

    #[test]
    fn what_waits_for_you_notifies_you_when_you_set_nothing() {
        let guess = Event::guess_waits(&SessionId("1".to_string()), "Fix the bug".to_string());
        let practice = Event::practice_is_ready(3);
        let asks = Event::agent_asks(&SessionId("1".to_string()), "Codex", &json!({}));
        for (event, notifies) in [
            (asks, true),
            (stuck("Which one?"), true),
            (done(None), true),
            (guess, false),
            (practice, false),
        ] {
            assert_eq!(goes_through(Value::Null, &event), notifies, "{event:?}");
        }
        assert!(Settings::of(&json!({})).lets_through(&stuck("Which one?")));
    }

    #[test]
    fn your_setting_says_where_an_event_goes() {
        let practice = Event::practice_is_ready(3);
        assert!(goes_through(
            json!({"practice_ready": "notification"}),
            &practice
        ));
        for place in [json!("in-tako"), json!("off"), json!(false)] {
            assert!(!goes_through(json!({"bot_stuck": place}), &stuck("Why?")));
        }
        assert!(goes_through(json!({"bot_stuck": "loud"}), &stuck("Why?")));
    }

    #[test]
    fn a_bots_own_choice_wins_only_for_its_reports() {
        let off = json!({"bot_done": "off", "bot_stuck": "off"});
        assert!(goes_through(
            off.clone(),
            &done(Some(Reports::Notification))
        ));
        assert!(!goes_through(off, &stuck("Why?")));
        assert!(!goes_through(Value::Null, &done(Some(Reports::Tako))));
    }

    #[test]
    fn only_what_needs_you_gets_through_a_focus_and_only_when_you_say_so() {
        let level = |notify: Value, event: &Event| {
            let settings = json!({ NOTIFY: notify });
            Settings::of(&settings).post_of(event, &[]).level
        };
        let ignores = json!({"focus": false});
        let stuck = stuck("Why?");
        assert_eq!(level(Value::Null, &stuck), NotificationLevel::Active);
        assert_eq!(
            level(ignores.clone(), &stuck),
            NotificationLevel::TimeSensitive
        );
        assert_eq!(level(ignores, &done(None)), NotificationLevel::Active);
    }

    #[test]
    fn the_text_is_short_plain_and_has_no_secret() {
        let settings = json!({});
        let known = ["hunter2-hunter2".to_string()];
        let text = |text: &str| Settings::of(&settings).post_of(&stuck(text), &known).text;
        assert_eq!(text("\u{1b}[31mWhich\u{1b}[0m\none?\u{7}"), "Which one?");
        assert!(!text("The key is hunter2-hunter2.").contains("hunter2"));
        assert_eq!(text(&"a ".repeat(300)).chars().count(), LONGEST);
    }
}
