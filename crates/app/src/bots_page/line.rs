use jiff::ZonedDateTime;
use tako_protocol::bot::{Bot, BotContent, BotRun, BotRunState, BotTrigger};
use tako_terminal::visible;

use super::labels;
use crate::labels::push::with_a_capital;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    Plain,
    Working,
    NeedsYou,
    Wrong,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Line {
    pub text: String,
    pub tone: Tone,
}

pub fn line_of(bot: &Bot, now: &ZonedDateTime) -> Line {
    let newest = bot.newest.as_ref();
    let line = |tone: Tone, text: String| Line { text, tone };
    if let Some(run) = newest.filter(|run| run.state == BotRunState::Stuck) {
        return line(Tone::NeedsYou, format!("Needs you: {}", what_it_needs(run)));
    }
    if let Some(run) = newest.filter(|run| run.state == BotRunState::Working) {
        return line(Tone::Working, labels::working_for(run, now));
    }
    if bot.waits_in_line {
        return line(Tone::Plain, labels::IN_LINE.to_string());
    }
    let fields = match &bot.content {
        BotContent::Fields(fields) => fields,
        BotContent::Error(_) => {
            return line(Tone::Wrong, labels::cant_read("its file"));
        }
    };
    if !bot.on {
        let came_with = bot.id.repo.as_ref().map(|_| " · came with the repo");
        let text = format!("{}{}", labels::OFF, came_with.unwrap_or_default());
        return line(Tone::Plain, text);
    }
    if let Some(why) = &bot.paused {
        let why = labels::first_line(why);
        let why = why.split(", so tako paused it").next().unwrap_or(&why);
        return line(
            Tone::NeedsYou,
            format!("{}: {}", labels::PAUSED, labels::with_a_small_letter(why)),
        );
    }
    if let Some(cant) = &bot.cant_check {
        return line(Tone::NeedsYou, labels::cant_check(&cant.why));
    }
    if let Some(server) = &bot.missing_server {
        return line(Tone::Wrong, labels::needs_the_server(server));
    }
    match newest {
        Some(run) => how_it_went(run),
        None => line(Tone::Plain, what_it_waits_for(&fields.trigger)),
    }
}

fn what_it_needs(run: &BotRun) -> String {
    let question = run.question.as_ref().map(|question| &question.text);
    let asked = question.or(run.why.as_ref());
    asked.map_or_else(String::new, |asked| {
        labels::with_a_small_letter(&labels::first_line(asked))
    })
}

fn how_it_went(run: &BotRun) -> Line {
    let text = |text: &Option<String>| {
        let text = text.as_deref().map(labels::first_line);
        text.filter(|text| !text.is_empty())
    };
    match run.state {
        BotRunState::Failed => Line {
            text: text(&run.why).unwrap_or_else(|| "It failed.".to_string()),
            tone: Tone::Wrong,
        },
        BotRunState::Stopped => Line {
            text: text(&run.why).unwrap_or_else(|| "You stopped it".to_string()),
            tone: Tone::Plain,
        },
        BotRunState::Done | BotRunState::Working | BotRunState::Stuck => Line {
            text: text(&run.report).unwrap_or_else(|| "Done".to_string()),
            tone: Tone::Plain,
        },
    }
}

fn what_it_waits_for(trigger: &BotTrigger) -> String {
    match trigger {
        BotTrigger::You => labels::CHAT_TO_START.to_string(),
        BotTrigger::Cron { when, .. } => with_a_capital(&visible(when)),
        BotTrigger::YourPullRequests { .. } => "Waits for a change in your PRs".to_string(),
        BotTrigger::Command { .. } => "Waits for its command to say something new".to_string(),
        BotTrigger::Webhook { .. } => "Waits for GitHub".to_string(),
    }
}

#[cfg(test)]
pub mod tests {
    use serde_json::{Value, json};
    use tako_protocol::bot::{BotQuestion, CantCheck};
    use tako_protocol::storage::RepoId;

    use super::super::samples;
    use super::*;

    pub fn bot(changes: Value) -> Bot {
        let bot = samples::bot(None, "pr-watcher", "Watch my PRs.");
        serde_json::from_value(samples::with(bot, changes)).unwrap()
    }

    fn run(state: &str) -> BotRun {
        serde_json::from_value(samples::run(state, "2026-12-18T11:58:00Z")).unwrap()
    }

    fn said(bot: &Bot) -> (String, Tone) {
        let Line { text, tone } = line_of(bot, &samples::NOW.parse().unwrap());
        (text, tone)
    }

    fn expect(bot: &Bot, text: &str, tone: Tone) {
        assert_eq!(said(bot), (text.to_string(), tone));
    }

    #[test]
    fn what_matters_most_comes_first() {
        let mut one = bot(json!({}));
        expect(&one, "Chat to start", Tone::Plain);
        one.newest = Some(BotRun {
            report: Some("## Fixed the test\n\nIt raced.".to_string()),
            ..run("done")
        });
        expect(&one, "Fixed the test", Tone::Plain);
        one.missing_server = Some("linear".to_string());
        expect(&one, "Needs the linear server", Tone::Wrong);
        one.cant_check = Some(CantCheck {
            why: "Sign in to GitHub.".to_string(),
            last: None,
        });
        expect(&one, "Can't check: sign in to GitHub.", Tone::NeedsYou);
        one.paused =
            Some("It started 12 times in an hour, so tako paused it. Look at it.".to_string());
        expect(
            &one,
            "Paused: it started 12 times in an hour",
            Tone::NeedsYou,
        );
        one.on = false;
        expect(&one, "Off", Tone::Plain);
        one.id.repo = Some(RepoId("github.com/acme/api".to_string()));
        expect(&one, "Off · came with the repo", Tone::Plain);
        one.content = BotContent::Error(tako_protocol::storage::FileError {
            path: one.path.clone(),
            line: None,
            column: None,
            message: "No goal.".to_string(),
        });
        expect(&one, "tako can't read its file", Tone::Wrong);
        one.waits_in_line = true;
        expect(&one, "In line: 3 bots work already", Tone::Plain);
        one.newest = Some(run("working"));
        expect(&one, "Working · 4 min", Tone::Working);
        one.newest = Some(BotRun {
            question: Some(BotQuestion {
                text: "Where is the log?".to_string(),
                choices: Vec::new(),
            }),
            ..run("stuck")
        });
        expect(&one, "Needs you: where is the log?", Tone::NeedsYou);
    }

    #[test]
    fn a_run_that_didnt_end_well_says_why() {
        let mut one = bot(json!({}));
        one.newest = Some(BotRun {
            why: Some("The agent stopped.".to_string()),
            ..run("failed")
        });
        expect(&one, "The agent stopped.", Tone::Wrong);
        one.newest = Some(run("stopped"));
        expect(&one, "You stopped it", Tone::Plain);
    }
}
