use std::time::Duration;

use serde_json::{Map, Value};
use tako_protocol::storage::FileError;

use crate::cron::Cron;
use crate::definitions::fields::Fields;

const TRIGGER: &str = "trigger";
const CRON: &str = "cron";
const HEARTBEAT: &str = "heartbeat";
const WEBHOOK: &str = "webhook";
const TRIGGERS: [&str; 3] = [CRON, HEARTBEAT, WEBHOOK];
const HEARTBEAT_FIELDS: [&str; 3] = ["prs", "run", "every"];
const WEBHOOK_FIELDS: [&str; 2] = ["from", "events"];
const MINE: &str = "mine";
const GITHUB: &str = "github";
const MINUTE: Duration = Duration::from_mins(1);
const MOST: Duration = Duration::from_hours(24 * 7);

#[derive(Debug, Clone, PartialEq)]
pub enum Trigger {
    You,
    Cron(Box<Cron>),
    Heartbeat(Heartbeat),
    Webhook { events: Vec<String> },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Heartbeat {
    pub watches: Watches,
    pub every: Duration,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Watches {
    YourPullRequests,
    Command(String),
}

struct Block<'a> {
    fields: &'a Fields<'a>,
    path: Vec<&'static str>,
    values: &'a Map<String, Value>,
}

impl Block<'_> {
    fn wrong(&self, field: &'static str, message: impl Into<String>) -> FileError {
        let path: Vec<&str> = self.path.iter().copied().chain([field]).collect();
        self.fields.error_in(&path, message.into())
    }

    fn text(&self, field: &'static str, example: &str) -> Result<Option<&str>, FileError> {
        match self.values.get(field) {
            None => Ok(None),
            Some(Value::String(text)) => Ok(Some(text)),
            Some(_) => Err(self.wrong(field, format!("{field} must be text, like {example}."))),
        }
    }
}

pub fn read(fields: &Fields, values: &Map<String, Value>) -> Result<Trigger, FileError> {
    fields.check_block(values, TRIGGER, &TRIGGERS, TRIGGER)?;
    let Some(Value::Object(trigger)) = values.get(TRIGGER) else {
        return Ok(Trigger::You);
    };
    let Some((name, _)) = trigger.iter().next().filter(|_| trigger.len() == 1) else {
        let message = "A bot has one trigger: cron, heartbeat, or webhook.".to_string();
        return Err(fields.error_at(None, TRIGGER, message));
    };
    let block = |name: &'static str, known: &[&str]| {
        let Some(Value::Object(values)) = trigger.get(name) else {
            let message = format!("{name} must be a block with fields, like {}.", known[0]);
            return Err(fields.error_at(Some(TRIGGER), name, message));
        };
        let path = vec![TRIGGER, name];
        fields.check_names_in(values, &path, known, name)?;
        Ok(Block {
            fields,
            path,
            values,
        })
    };
    match name.as_str() {
        CRON => {
            let top = Block {
                fields,
                path: vec![TRIGGER],
                values: trigger,
            };
            let line = top.text(CRON, "0 9 * * 1")?.unwrap_or_default();
            let cron = Cron::parse(line).map_err(|message| top.wrong(CRON, message))?;
            Ok(Trigger::Cron(Box::new(cron)))
        }
        HEARTBEAT => heartbeat(&block(HEARTBEAT, &HEARTBEAT_FIELDS)?).map(Trigger::Heartbeat),
        _ => webhook(&block(WEBHOOK, &WEBHOOK_FIELDS)?),
    }
}

fn heartbeat(block: &Block) -> Result<Heartbeat, FileError> {
    let prs = block.text("prs", "prs: mine")?;
    let command = block.text("run", "run: ./status.sh")?;
    let watches = match (prs, command) {
        (Some(MINE), None) => Watches::YourPullRequests,
        (Some(_), None) => return Err(block.wrong("prs", "prs can only be mine.")),
        (None, Some(command)) => {
            crate::definitions::schedule::check_run(command)
                .map_err(|message| block.wrong("run", message))?;
            Watches::Command(command.trim_end().to_string())
        }
        _ => {
            let message = "A heartbeat checks one thing. Use prs: mine, or run with a command.";
            return Err(block.wrong("run", message));
        }
    };
    let every = match block.text("every", "every: 5m")? {
        None => MINUTE,
        Some(every) => time_between(every).map_err(|message| block.wrong("every", message))?,
    };
    Ok(Heartbeat { watches, every })
}

fn time_between(text: &str) -> Result<Duration, String> {
    let wrong = || format!("{text:?} isn't a time. Write it like 5m, 2h, or 1d.");
    let digits = text.trim_end_matches(|letter: char| letter.is_ascii_alphabetic());
    let number: u32 = digits.parse().map_err(|_| wrong())?;
    let unit = match &text[digits.len()..] {
        "s" => Duration::from_secs(1),
        "m" => MINUTE,
        "h" => Duration::from_hours(1),
        "d" => Duration::from_hours(24),
        _ => return Err(wrong()),
    };
    let every = unit.checked_mul(number).ok_or_else(wrong)?;
    if every < MINUTE {
        return Err("every is at least 1m.".to_string());
    }
    if every > MOST {
        return Err("every is at most 7d.".to_string());
    }
    Ok(every)
}

fn webhook(block: &Block) -> Result<Trigger, FileError> {
    if block.text("from", "from: github")? != Some(GITHUB) {
        return Err(block.wrong("from", "A webhook needs from: github. Others come later."));
    }
    let example = "A webhook needs events, like [issue_comment, check_run].";
    let Some(Value::Array(events)) = block.values.get("events") else {
        return Err(block.wrong("events", example));
    };
    let events: Option<Vec<String>> = events
        .iter()
        .map(|event| event.as_str().filter(|name| is_event(name)))
        .map(|event| event.map(str::to_string))
        .collect();
    match events {
        Some(events) if !events.is_empty() => Ok(Trigger::Webhook { events }),
        _ => Err(block.wrong("events", example)),
    }
}

fn is_event(name: &str) -> bool {
    !name.is_empty()
        && name
            .chars()
            .all(|letter| letter.is_ascii_lowercase() || letter == '_')
}
