use std::io;
use std::path::Path;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tako_protocol::bot::BotRunState;

use crate::bots::record::BotRecord;
use crate::yaml::{self, split_frontmatter};

const MOST_LETTERS: usize = 100_000;
const MESSAGE: &str = "agent_message_chunk";
const TOOL_CALL: &str = "tool_call";
const CUT: &str = "…";
const WHAT_IT_DID: &str = "What it did and said";

#[derive(Debug, Serialize, Deserialize)]
struct Fields {
    created: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    outside: Option<String>,
}

pub fn has_text_from_outside(path: &Path, episode: &str) -> bool {
    let fields = split_frontmatter(episode).ok().and_then(|split| split.yaml);
    let fields = fields.and_then(|fields| yaml::parse::<Fields>(path, fields).ok());
    fields.is_none_or(|fields| fields.outside.is_some())
}

pub fn text(run: &BotRecord, thread: &[Value]) -> io::Result<String> {
    let fields = Fields {
        created: run
            .started
            .split('T')
            .next()
            .unwrap_or_default()
            .to_string(),
        outside: run.outside.clone(),
    };
    let fields = serde_saphyr::to_string(&fields).map_err(io::Error::other)?;
    let refusals: Vec<String> = run
        .refusals
        .iter()
        .map(|refusal| format!("- {}", refusal.what))
        .collect();
    let question = run.question.as_ref().map(|question| question.text.clone());
    let sections = [
        ("Report", run.report.clone()),
        ("Question", question),
        ("Why it ended", run.why.clone()),
        ("What tako refused", some_text(refusals.join("\n"))),
        (WHAT_IT_DID, some_text(said(thread))),
    ];
    let sections: String = sections
        .into_iter()
        .filter_map(|(title, text)| Some(format!("\n## {title}\n\n{}\n", text?.trim())))
        .collect();
    Ok(format!(
        "---\n{fields}---\n\n# Run {}\n\n{}\n{sections}",
        run.run,
        ended(run.state)
    ))
}

pub fn as_a_thread(episode: &str) -> Vec<Value> {
    let heading = format!("\n## {WHAT_IT_DID}\n\n");
    let did = episode.split_once(&heading);
    let messages = did.map(|(_, did)| {
        json!({
            "sessionUpdate": MESSAGE,
            "content": {"type": "text", "text": did.trim_end()},
        })
    });
    messages.into_iter().collect()
}

fn some_text(text: String) -> Option<String> {
    (!text.trim().is_empty()).then_some(text)
}

fn ended(state: BotRunState) -> &'static str {
    match state {
        BotRunState::Working => "Still works.",
        BotRunState::Stuck => "Got stuck.",
        BotRunState::Done => "Ended with a report.",
        BotRunState::Failed => "Failed.",
        BotRunState::Stopped => "Stopped.",
    }
}

fn said(thread: &[Value]) -> String {
    let mut parts: Vec<String> = Vec::new();
    let mut goes_on = false;
    for update in thread {
        let is_message = update["sessionUpdate"] == MESSAGE;
        let text = if is_message {
            update["content"]["text"].as_str()
        } else if update["sessionUpdate"] == TOOL_CALL {
            update["title"].as_str()
        } else {
            continue;
        };
        let text = text.unwrap_or_default();
        match parts.last_mut() {
            Some(last) if is_message && goes_on => last.push_str(text),
            _ if is_message => parts.push(text.to_string()),
            _ => parts.push(format!("- {text}")),
        }
        goes_on = is_message;
    }
    last_letters(&parts.join("\n\n"))
}

fn last_letters(text: &str) -> String {
    let total = text.chars().count();
    if total <= MOST_LETTERS {
        return text.to_string();
    }
    let kept: String = text.chars().skip(total - MOST_LETTERS).collect();
    format!("{CUT}{kept}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bots::record::tests::record;

    fn said_now(text: &str) -> Value {
        json!({"sessionUpdate": MESSAGE, "content": {"type": "text", "text": text}})
    }

    #[test]
    fn a_run_has_its_report_and_what_it_did_but_not_your_prompt() {
        let run = BotRecord {
            state: BotRunState::Done,
            report: Some("Fixed the flaky test.".to_string()),
            ..record()
        };
        let thread = [
            json!({"sessionUpdate": "user_message_chunk", "content": {"text": "Your goal"}}),
            said_now("I look "),
            said_now("at the test."),
            json!({"sessionUpdate": TOOL_CALL, "title": "Read upload.rs"}),
            said_now("It races."),
        ];
        assert_eq!(
            text(&run, &thread).unwrap(),
            "---\ncreated: \"2026-12-31\"\n---\n\n# Run 2026-12-31-0900\n\nEnded with a report.\n\n## Report\n\nFixed the flaky test.\n\n## What it did and said\n\nI look at the test.\n\n- Read upload.rs\n\nIt races.\n"
        );
    }

    #[test]
    fn a_run_from_before_shows_what_it_did_as_one_message() {
        let thread = [
            json!({"sessionUpdate": TOOL_CALL, "title": "Read upload.rs"}),
            said_now("It races."),
        ];
        let episode = text(&record(), &thread).unwrap();
        assert_eq!(
            as_a_thread(&episode),
            [said_now("- Read upload.rs\n\nIt races.")]
        );
        assert!(as_a_thread(&text(&record(), &[]).unwrap()).is_empty());
    }

    #[test]
    fn a_run_says_if_it_has_text_from_outside() {
        let is_outside = |text: &str| has_text_from_outside(Path::new("run.md"), text);
        let mut run = record();
        assert!(!is_outside(&text(&run, &[]).unwrap()));
        run.outside = Some("the web: example.com\n---".to_string());
        assert!(is_outside(&text(&run, &[]).unwrap()));
        assert!(is_outside("# Run with no fields"));
    }

    #[test]
    fn a_long_run_keeps_its_end() {
        let thread = [said_now(&"a".repeat(MOST_LETTERS)), said_now("the end")];
        let kept = said(&thread);
        assert!(kept.starts_with(CUT) && kept.ends_with("the end"));
        assert_eq!(kept.chars().count(), MOST_LETTERS + 1);
    }
}
