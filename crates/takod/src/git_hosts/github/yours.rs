use std::collections::BTreeMap;

use serde::Deserialize;
use serde::de::IgnoredAny;

use crate::git_hosts::cli::HostCli;
use crate::git_hosts::{Check, CheckState, HostRepo, PullRequestId, YourPullRequest};

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Yours {
    number: u64,
    url: String,
    title: String,
    head_ref_name: String,
    head_ref_oid: String,
    status_check_rollup: Option<Vec<RolledUp>>,
    reviews: Option<Vec<IgnoredAny>>,
    comments: Option<Vec<IgnoredAny>>,
}

#[derive(Deserialize)]
#[serde(tag = "__typename")]
enum RolledUp {
    #[serde(rename_all = "camelCase")]
    CheckRun {
        name: String,
        #[serde(default)]
        workflow_name: String,
        status: String,
        conclusion: Option<String>,
        details_url: Option<String>,
        started_at: Option<String>,
    },
    #[serde(rename_all = "camelCase")]
    StatusContext {
        context: String,
        state: String,
        target_url: Option<String>,
        started_at: Option<String>,
    },
    #[serde(other)]
    Other,
}

struct Started {
    at: String,
    check: Check,
}

impl Yours {
    pub fn into_yours(self, cli: &HostCli, repo: &HostRepo) -> YourPullRequest {
        YourPullRequest {
            id: PullRequestId {
                repo: repo.clone(),
                number: self.number,
            },
            url: cli.redact(&self.url),
            title: cli.redact(&self.title),
            branch: self.head_ref_name,
            commit: self.head_ref_oid,
            checks: newest_of_each(self.status_check_rollup.unwrap_or_default(), cli),
            reviews: self.reviews.map_or(0, |reviews| reviews.len()),
            comments: self.comments.map_or(0, |comments| comments.len()),
        }
    }
}

fn newest_of_each(rolled_up: Vec<RolledUp>, cli: &HostCli) -> Vec<Check> {
    let mut newest: BTreeMap<(String, String), Started> = BTreeMap::new();
    for one in rolled_up {
        let Some((workflow, started)) = one.into_check(cli) else {
            continue;
        };
        let key = (workflow, started.check.name.clone());
        let is_older = newest.get(&key).is_some_and(|other| other.at > started.at);
        if !is_older {
            newest.insert(key, started);
        }
    }
    newest.into_values().map(|started| started.check).collect()
}

impl RolledUp {
    fn into_check(self, cli: &HostCli) -> Option<(String, Started)> {
        let (workflow, name, state, url, at) = match self {
            RolledUp::CheckRun {
                name,
                workflow_name,
                status,
                conclusion,
                details_url,
                started_at,
            } => {
                let state = of_a_run(&status, conclusion.as_deref().unwrap_or_default());
                (workflow_name, name, state, details_url, started_at)
            }
            RolledUp::StatusContext {
                context,
                state,
                target_url,
                started_at,
            } => (
                String::new(),
                context,
                of_a_status(&state),
                target_url,
                started_at,
            ),
            RolledUp::Other => return None,
        };
        let url = url.filter(|url| !url.is_empty());
        let check = Check {
            name: cli.redact(&name),
            state,
            url: url.map(|url| cli.redact(&url)),
        };
        let at = at.unwrap_or_default();
        Some((workflow, Started { at, check }))
    }
}

fn of_a_run(status: &str, conclusion: &str) -> CheckState {
    match (status, conclusion) {
        ("COMPLETED", "SUCCESS" | "NEUTRAL") => CheckState::Passed,
        ("COMPLETED", "SKIPPED") => CheckState::Skipped,
        ("COMPLETED", "CANCELLED") => CheckState::Canceled,
        ("COMPLETED", "FAILURE" | "TIMED_OUT" | "ACTION_REQUIRED" | "STARTUP_FAILURE") => {
            CheckState::Failed
        }
        _ => CheckState::Pending,
    }
}

fn of_a_status(state: &str) -> CheckState {
    match state {
        "SUCCESS" => CheckState::Passed,
        "FAILURE" | "ERROR" => CheckState::Failed,
        _ => CheckState::Pending,
    }
}
