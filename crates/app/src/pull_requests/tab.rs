use jiff::Timestamp;
use jiff::tz::TimeZone;
use tako_protocol::pull_request::{
    EndedPullRequest, FailedCheck, HostChecks, OpenedPullRequest, PullRequests,
};
use tako_protocol::storage::RepoId;

use crate::labels::{how_long_ago, push};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PullRequestRow {
    pub repo: RepoId,
    pub url: String,
    pub title: String,
    pub place: String,
    pub open_it: String,
    pub state: RowState,
    pub checks: Option<ChecksLine>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RowState {
    Open,
    Ended(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ChecksLine {
    NoChecks,
    Passed(String),
    Running(String),
    Failed {
        text: String,
        first: Vec<FailedCheck>,
        more: Option<String>,
    },
}

pub fn rows(state: &PullRequests, now: Timestamp, zone: &TimeZone) -> Vec<PullRequestRow> {
    let opened = state.pull_requests.iter();
    opened.map(|opened| row(state, opened, now, zone)).collect()
}

fn row(
    state: &PullRequests,
    opened: &OpenedPullRequest,
    now: Timestamp,
    zone: &TimeZone,
) -> PullRequestRow {
    let ended = state.ended.iter().find(|ended| ended.url == opened.url);
    let mut checks = state.host_checks.iter();
    let checks = checks.find(|checks| checks.url == opened.url);
    PullRequestRow {
        repo: opened.repo.clone(),
        url: opened.url.clone(),
        title: opened.title.clone(),
        place: push::number_and_branches(opened),
        open_it: push::open_on(opened.host_type),
        state: ended.map_or(RowState::Open, |ended| {
            RowState::Ended(how_it_ended(ended, now, zone))
        }),
        checks: checks.map(ChecksLine::of),
    }
}

fn how_it_ended(ended: &EndedPullRequest, now: Timestamp, zone: &TimeZone) -> String {
    let at = ended.at.as_deref().and_then(|at| at.parse().ok());
    let when = at.map(|at| how_long_ago(at, now, zone));
    push::ended(ended.how, when.as_deref())
}

impl ChecksLine {
    fn of(checks: &HostChecks) -> ChecksLine {
        let HostChecks {
            total,
            done,
            failed,
            first_failed,
            ..
        } = checks;
        if *total == 0 {
            return ChecksLine::NoChecks;
        }
        if *failed > 0 {
            let shown = u32::try_from(first_failed.len()).unwrap_or(u32::MAX);
            let more = failed.saturating_sub(shown);
            return ChecksLine::Failed {
                text: push::checks_failed(*failed, *total),
                first: first_failed.clone(),
                more: (more > 0).then(|| push::more_failed(more)),
            };
        }
        if done < total {
            ChecksLine::Running(push::checks_done(*done, *total))
        } else {
            ChecksLine::Passed(push::checks_passed(*total))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn checks(total: u32, done: u32, failed: u32) -> HostChecks {
        let named = (0..failed.min(5)).map(|number| FailedCheck {
            name: format!("Test {number}"),
            url: None,
        });
        HostChecks {
            url: String::new(),
            total,
            done,
            failed,
            first_failed: named.collect(),
        }
    }

    #[test]
    fn checks_are_none_running_or_passed() {
        let says = |total, done| ChecksLine::of(&checks(total, done, 0));
        assert_eq!(says(0, 0), ChecksLine::NoChecks);
        assert_eq!(says(5, 2), ChecksLine::Running("2 of 5 checks done".into()));
        assert_eq!(says(4, 4), ChecksLine::Passed("4 checks passed".into()));
        assert_eq!(says(1, 1), ChecksLine::Passed("1 check passed".into()));
    }

    #[test]
    fn a_failed_check_shows_while_others_run() {
        let ChecksLine::Failed { text, first, more } = ChecksLine::of(&checks(9, 8, 7)) else {
            panic!("the checks failed");
        };
        assert_eq!(text, "7 of 9 checks failed");
        assert_eq!(first.len(), 5);
        assert_eq!(more.as_deref(), Some("2 more failed"));
    }
}
