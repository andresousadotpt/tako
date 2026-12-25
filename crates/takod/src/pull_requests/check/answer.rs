use serde::Deserialize;
use tako_protocol::pull_request::{Finding, FindingKind};

use crate::story::why;

const MAX_FINDINGS: usize = 20;
const LONGEST_TITLE: usize = 200;
const LONGEST_TEXT: usize = 500;
const MAX_TRIES: usize = 200;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Answer {
    pub findings: Vec<Finding>,
    pub order: Vec<usize>,
    pub reason: Option<String>,
}

#[derive(Deserialize)]
struct Raw {
    findings: Vec<RawFinding>,
    merge_order: Option<RawOrder>,
}

#[derive(Deserialize)]
struct RawFinding {
    kind: FindingKind,
    title: String,
    #[serde(default)]
    detail: Option<String>,
    #[serde(default)]
    sentence: Option<String>,
    #[serde(default)]
    suggestion: Option<String>,
}

#[derive(Deserialize)]
struct RawOrder {
    repos: Vec<usize>,
    #[serde(default)]
    reason: Option<String>,
}

pub fn parse(text: &str, summary: &str, repos: usize, known_values: &[String]) -> Option<Answer> {
    let raw = first_answer_in(text)?;
    let shown = |text: Option<String>, longest| one_line(text?.as_str(), longest, known_values);
    let findings = raw.findings.into_iter().filter_map(|found| {
        let in_the_summary = |sentence: &String| {
            !sentence.is_empty()
                && sentence.chars().count() <= LONGEST_TEXT
                && summary.contains(sentence.as_str())
        };
        let sentence = found.sentence.map(|sentence| sentence.trim().to_string());
        Some(Finding {
            kind: found.kind,
            title: shown(Some(found.title), LONGEST_TITLE)?,
            detail: shown(found.detail, LONGEST_TEXT).unwrap_or_default(),
            sentence: sentence
                .filter(in_the_summary)
                .filter(|_| found.kind == FindingKind::Wrong),
            suggestion: shown(found.suggestion, LONGEST_TEXT)
                .filter(|_| found.kind != FindingKind::Right),
        })
    });
    let findings = findings.take(MAX_FINDINGS).collect();
    let order = raw
        .merge_order
        .filter(|order| has_each_once(&order.repos, repos));
    let (order, reason) = order.map_or_else(Default::default, |order| {
        let places = order.repos.iter().map(|number| number - 1).collect();
        (places, shown(order.reason, LONGEST_TEXT))
    });
    Some(Answer {
        findings,
        order,
        reason,
    })
}

fn first_answer_in(text: &str) -> Option<Raw> {
    let starts = text.match_indices('{').map(|(start, _)| start);
    starts.take(MAX_TRIES).find_map(|start| {
        let mut values = serde_json::Deserializer::from_str(&text[start..]).into_iter::<Raw>();
        values.next()?.ok()
    })
}

fn has_each_once(numbers: &[usize], repos: usize) -> bool {
    let mut sorted = numbers.to_vec();
    sorted.sort_unstable();
    repos > 1 && sorted.into_iter().eq(1..=repos)
}

fn one_line(text: &str, longest: usize, known_values: &[String]) -> Option<String> {
    let line = text.split_whitespace().collect::<Vec<&str>>().join(" ");
    why::plain_text(&line, longest, known_values)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    const SUMMARY: &str = "Writes retry now. Every request retries.";

    fn parsed(text: &str) -> Option<Answer> {
        parse(text, SUMMARY, 2, &["blue-door".to_string()])
    }

    fn with_findings(findings: serde_json::Value) -> Vec<Finding> {
        parsed(&json!({"findings": findings}).to_string())
            .unwrap()
            .findings
    }

    #[test]
    fn reads_the_findings_and_the_order_out_of_the_text_around_them() {
        let answer = json!({
            "findings": [
                {"kind": "wrong", "title": "Only push()\nretries.", "detail": "See client.ts line 42.",
                 "sentence": "Every request retries.", "suggestion": "Only push() retries."},
                {"kind": "missing", "title": "The api change", "suggestion": "api reads a header."},
                {"kind": "right", "title": "Backoff matches.", "suggestion": "Not used."},
            ],
            "merge_order": {"repos": [2, 1], "reason": "api first: it must accept the header."},
        });
        let text = format!("I looked at `{{push}}`.\n\n```json\n{answer:#}\n```\nDone {{}}.");
        let answer = parsed(&text).unwrap();
        assert_eq!(answer.order, [1, 0]);
        assert_eq!(
            answer.reason.as_deref(),
            Some("api first: it must accept the header.")
        );
        let [wrong, missing, right] = answer.findings.as_slice() else {
            panic!("three findings");
        };
        assert_eq!(wrong.title, "Only push() retries.");
        assert_eq!(wrong.sentence.as_deref(), Some("Every request retries."));
        assert_eq!(missing.suggestion.as_deref(), Some("api reads a header."));
        assert_eq!((&right.sentence, &right.suggestion), (&None, &None));
    }

    #[test]
    fn a_sentence_that_isnt_in_the_summary_doesnt_count() {
        let found = with_findings(json!([
            {"kind": "wrong", "title": "One", "sentence": "every request retries."},
            {"kind": "wrong", "title": "Two", "sentence": " "},
            {"kind": "missing", "title": "Three", "sentence": "Writes retry now."},
        ]));
        assert!(found.iter().all(|finding| finding.sentence.is_none()));
    }

    #[test]
    fn texts_are_short_and_have_no_secret() {
        let long = "word ".repeat(300);
        let found = with_findings(json!([
            {"kind": "missing", "title": long, "detail": long, "suggestion": "Use blue-door."},
            {"kind": "missing", "title": " \n "},
        ]));
        let [found] = found.as_slice() else {
            panic!("a finding with no title is left out");
        };
        assert!(found.title.chars().count() <= LONGEST_TITLE && found.title.ends_with('…'));
        assert!(found.detail.chars().count() <= LONGEST_TEXT);
        assert_eq!(found.suggestion.as_deref(), Some("Use [REDACTED]."));
        let many = vec![json!({"kind": "right", "title": "One"}); MAX_FINDINGS + 1];
        assert_eq!(with_findings(json!(many)).len(), MAX_FINDINGS);
    }

    #[test]
    fn an_order_counts_only_with_each_repo_once() {
        for repos in [json!([1]), json!([1, 1]), json!([1, 3]), json!([0, 1])] {
            let text = json!({"findings": [], "merge_order": {"repos": repos, "reason": "One"}});
            let answer = parsed(&text.to_string()).unwrap();
            assert_eq!(answer, Answer::default(), "{repos}");
        }
        let one_repo = json!({"findings": [], "merge_order": {"repos": [1], "reason": "One"}});
        let answer = parse(&one_repo.to_string(), SUMMARY, 1, &[]).unwrap();
        assert_eq!(answer, Answer::default());
    }

    #[test]
    fn an_answer_with_no_json_is_no_answer() {
        for text in [
            "",
            "It matches.",
            "{}",
            "{\"findings\": 3}",
            "{\"findings\": [",
        ] {
            assert_eq!(parsed(text), None, "{text}");
        }
    }
}
