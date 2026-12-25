use std::ops::Range;

use tako_protocol::pull_request::{CheckedSummary, Finding, FindingKind, SummaryCheck};

use crate::labels::push;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CheckShown {
    NotYet,
    NotOffered { agent: String },
    Running,
    NoResult,
    FilesChanged,
    Result(CheckResult),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CheckResult {
    pub rows: Vec<FindingRow>,
    pub marked: Vec<Range<usize>>,
    pub is_for_another_text: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FindingRow {
    pub kind: FindingKind,
    pub title: String,
    pub detail: String,
    pub summary_with_it: Option<String>,
}

impl CheckShown {
    pub fn of(check: &SummaryCheck, summary: &str) -> Option<CheckShown> {
        if check.is_running {
            return Some(CheckShown::Running);
        }
        if summary.trim().is_empty() {
            return None;
        }
        if let Some(agent) = &check.cant_check {
            return Some(CheckShown::NotOffered {
                agent: agent.clone(),
            });
        }
        if check.has_failed {
            return Some(CheckShown::NoResult);
        }
        Some(match &check.result {
            None => CheckShown::NotYet,
            Some(result) if result.files_changed => CheckShown::FilesChanged,
            Some(result) => CheckShown::Result(CheckResult::of(result, summary)),
        })
    }

    pub fn marked(&self) -> &[Range<usize>] {
        match self {
            CheckShown::Result(result) => &result.marked,
            _ => &[],
        }
    }
}

impl CheckResult {
    fn of(checked: &CheckedSummary, summary: &str) -> CheckResult {
        let findings = &checked.findings;
        let is_for_another_text = checked.summary != summary;
        let all_is_right = findings
            .iter()
            .all(|found| found.kind == FindingKind::Right);
        let rows = if all_is_right && !is_for_another_text {
            vec![FindingRow::it_all_matches()]
        } else {
            let left = findings
                .iter()
                .filter(|found| found.still_counts_in(summary));
            left.map(|found| FindingRow::of(found, summary)).collect()
        };
        CheckResult {
            rows,
            marked: marked(findings, summary),
            is_for_another_text,
        }
    }
}

impl FindingRow {
    fn it_all_matches() -> FindingRow {
        FindingRow {
            kind: FindingKind::Right,
            title: push::MATCHES_THE_DIFF.to_string(),
            detail: String::new(),
            summary_with_it: None,
        }
    }

    fn of(found: &Finding, summary: &str) -> FindingRow {
        FindingRow {
            kind: found.kind,
            title: match found.kind {
                FindingKind::Missing => push::missing(&found.title),
                FindingKind::Wrong | FindingKind::Right => found.title.clone(),
            },
            detail: found.detail.clone(),
            summary_with_it: found.taken_into(summary),
        }
    }
}

fn marked(findings: &[Finding], summary: &str) -> Vec<Range<usize>> {
    let sentences = findings.iter().filter_map(|found| found.sentence.as_ref());
    let mut marked: Vec<Range<usize>> = sentences
        .filter_map(|sentence| {
            let start = summary.find(sentence.as_str())?;
            Some(start..start + sentence.len())
        })
        .collect();
    marked.sort_by_key(|range| range.start);
    marked
}

#[cfg(test)]
mod tests {
    use super::*;

    const SUMMARY: &str = "Writes retry now.\nEvery request retries.";

    fn finding(kind: FindingKind, title: &str) -> Finding {
        Finding {
            kind,
            title: title.to_string(),
            detail: String::new(),
            sentence: None,
            suggestion: None,
        }
    }

    fn findings() -> Vec<Finding> {
        vec![
            Finding {
                sentence: Some("Every request retries.".to_string()),
                suggestion: Some("Only push() retries.".to_string()),
                ..finding(FindingKind::Wrong, "Not every request.")
            },
            Finding {
                suggestion: Some("api reads a header.".to_string()),
                ..finding(FindingKind::Missing, "the api change")
            },
            finding(FindingKind::Right, "Backoff matches the diff."),
        ]
    }

    fn checked(findings: Vec<Finding>) -> SummaryCheck {
        SummaryCheck {
            result: Some(CheckedSummary {
                summary: SUMMARY.to_string(),
                files_changed: false,
                findings,
            }),
            ..SummaryCheck::default()
        }
    }

    fn result(check: &SummaryCheck, summary: &str) -> CheckResult {
        match CheckShown::of(check, summary) {
            Some(CheckShown::Result(result)) => result,
            other => panic!("{other:?} shows"),
        }
    }

    fn titles(result: &CheckResult) -> Vec<&str> {
        result.rows.iter().map(|row| row.title.as_str()).collect()
    }

    #[test]
    fn the_findings_show_with_the_wrong_sentence_marked() {
        let result = result(&checked(findings()), SUMMARY);
        assert_eq!(
            titles(&result),
            [
                "Not every request.",
                "Missing: the api change",
                "Backoff matches the diff."
            ]
        );
        let marked: Vec<&str> = result
            .marked
            .iter()
            .map(|at| &SUMMARY[at.clone()])
            .collect();
        assert_eq!(marked, ["Every request retries."]);
        assert!(!result.is_for_another_text);
    }

    #[test]
    fn a_fixed_finding_goes_away_and_the_text_is_another_one() {
        let check = checked(findings());
        let first = result(&check, SUMMARY);
        let fixed = first.rows[0].summary_with_it.clone().unwrap();
        assert_eq!(fixed, "Writes retry now.\nOnly push() retries.");
        let after = result(&check, &fixed);
        assert_eq!(
            titles(&after),
            ["Missing: the api change", "Backoff matches the diff."]
        );
        assert!(after.marked.is_empty() && after.is_for_another_text);
    }

    #[test]
    fn nothing_to_fix_is_one_line() {
        for right in [vec![], vec![finding(FindingKind::Right, "Backoff.")]] {
            let result = result(&checked(right), SUMMARY);
            assert_eq!(titles(&result), ["Your summary matches the diff."]);
        }
    }

    #[test]
    fn another_text_never_says_it_matches() {
        assert!(result(&checked(Vec::new()), "Else.").rows.is_empty());
    }

    #[test]
    fn a_running_check_shows_before_all_else() {
        let mut check = checked(findings());
        check.has_failed = true;
        assert_eq!(CheckShown::of(&check, SUMMARY), Some(CheckShown::NoResult));
        check.is_running = true;
        assert_eq!(CheckShown::of(&check, ""), Some(CheckShown::Running));
    }

    #[test]
    fn no_text_has_nothing_to_check() {
        assert_eq!(CheckShown::of(&checked(findings()), " \n"), None);
    }

    #[test]
    fn changed_files_hide_the_findings() {
        let mut check = checked(findings());
        check.result.as_mut().unwrap().files_changed = true;
        let shown = CheckShown::of(&check, SUMMARY).unwrap();
        assert_eq!(shown, CheckShown::FilesChanged);
        assert!(shown.marked().is_empty());
    }
}
