use std::sync::Arc;

use tako_protocol::pull_request::{FailedCheck, HostChecks, OpenedPullRequest};

use super::ended;
use crate::daemon::Daemon;
use crate::git_hosts::{Check, CheckState, HostError};

const MOST_SHOWN: usize = 5;

pub async fn read(
    daemon: &Arc<Daemon>,
    opened: &OpenedPullRequest,
) -> Option<Result<HostChecks, HostError>> {
    let checks = ended::ask(daemon, opened, |driver, id| driver.checks(id)).await?;
    Some(checks.map(|checks| count(&opened.url, checks)))
}

fn count(url: &str, checks: Vec<Check>) -> HostChecks {
    let ran: Vec<Check> = checks
        .into_iter()
        .filter(|check| check.state != CheckState::Skipped)
        .collect();
    let count = |is_one: fn(CheckState) -> bool| {
        let found = ran.iter().filter(|check| is_one(check.state)).count();
        u32::try_from(found).unwrap_or(u32::MAX)
    };
    let total = count(|_| true);
    let done = count(|state| state != CheckState::Pending);
    let failed = count(has_failed);
    let first_failed = ran
        .into_iter()
        .filter(|check| has_failed(check.state))
        .take(MOST_SHOWN)
        .map(|check| FailedCheck {
            name: check.name,
            url: check.url,
        });
    HostChecks {
        url: url.to_string(),
        total,
        done,
        failed,
        first_failed: first_failed.collect(),
    }
}

fn has_failed(state: CheckState) -> bool {
    matches!(state, CheckState::Failed | CheckState::Canceled)
}

#[cfg(test)]
mod tests {
    use super::*;

    const URL: &str = "https://github.com/acme/api/pull/12";

    fn checks(states: &[CheckState]) -> Vec<Check> {
        let named = states.iter().enumerate();
        named
            .map(|(place, state)| Check {
                name: format!("check {place}"),
                state: *state,
                url: None,
            })
            .collect()
    }

    fn counts(states: &[CheckState]) -> (u32, u32, u32) {
        let counted = count(URL, checks(states));
        (counted.total, counted.done, counted.failed)
    }

    #[test]
    fn a_canceled_check_counts_as_failed_and_a_skipped_one_doesnt_count() {
        use CheckState::{Canceled, Failed, Passed, Pending, Skipped};
        assert_eq!(
            counts(&[Passed, Failed, Pending, Skipped, Canceled]),
            (4, 3, 2)
        );
        assert_eq!(counts(&[Skipped]), (0, 0, 0));
        assert_eq!(counts(&[]), (0, 0, 0));
    }

    #[test]
    fn it_names_the_first_five_that_failed() {
        let counted = count(URL, checks(&[CheckState::Failed; 7]));
        assert_eq!((counted.failed, counted.first_failed.len()), (7, 5));
        assert_eq!(counted.first_failed[4].name, "check 4");
    }
}
