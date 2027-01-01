use serde_json::Value;
use tako_protocol::bot::GitHubEvent;

use crate::worktrees::BRANCH_PREFIX;

const MOST_LETTERS: usize = 4_000;
const LONGEST_FIELD: usize = 300;
const LINKS: [&str; 15] = [
    "/comment/html_url",
    "/review/html_url",
    "/check_run/html_url",
    "/workflow_run/html_url",
    "/workflow_job/html_url",
    "/release/html_url",
    "/discussion/html_url",
    "/issue/html_url",
    "/pull_request/html_url",
    "/alert/html_url",
    "/deployment_status/log_url",
    "/head_commit/url",
    "/compare",
    "/check_suite/url",
    "/repository/html_url",
];
const TITLES: [&str; 8] = [
    "/issue/title",
    "/pull_request/title",
    "/discussion/title",
    "/check_run/name",
    "/workflow_run/name",
    "/workflow_job/name",
    "/release/name",
    "/release/tag_name",
];
const RESULTS: [&str; 6] = [
    "/check_run/conclusion",
    "/check_suite/conclusion",
    "/workflow_run/conclusion",
    "/workflow_job/conclusion",
    "/review/state",
    "/deployment_status/state",
];
const TEXTS: [&str; 9] = [
    "/comment/body",
    "/review/body",
    "/issue/body",
    "/pull_request/body",
    "/discussion/body",
    "/release/body",
    "/check_run/output/summary",
    "/deployment_status/description",
    "/head_commit/message",
];
const BRANCHES: [&str; 6] = [
    "/pull_request/head/ref",
    "/check_run/check_suite/head_branch",
    "/check_suite/head_branch",
    "/workflow_run/head_branch",
    "/workflow_job/head_branch",
    "/deployment/ref",
];
const PUSHED: &str = "/ref";
const A_BRANCH: &str = "refs/heads/";

pub fn read(name: &str, payload: &Value) -> GitHubEvent {
    GitHubEvent {
        name: short(name),
        action: first(payload, &["/action"]).map(short),
        sender: first(payload, &["/sender/login"]).map(short),
        repo: first(payload, &["/repository/full_name"]).map(short),
        link: first(payload, &LINKS).map(short),
        title: first(payload, &TITLES).map(short),
        result: first(payload, &RESULTS).map(short),
        branch: branch(payload).map(short),
        text: first(payload, &TEXTS)
            .unwrap_or_default()
            .chars()
            .take(MOST_LETTERS)
            .collect(),
    }
}

pub fn is_about_a_branch_of(bot: &str, payload: &Value) -> bool {
    let own = format!("{BRANCH_PREFIX}/{bot}/");
    branch(payload).is_some_and(|branch| branch.starts_with(&own))
}

fn branch(payload: &Value) -> Option<&str> {
    let pushed = || first(payload, &[PUSHED]).map(|name| name.trim_start_matches(A_BRANCH));
    first(payload, &BRANCHES).or_else(pushed)
}

fn first<'a>(payload: &'a Value, places: &[&str]) -> Option<&'a str> {
    places
        .iter()
        .filter_map(|place| payload.pointer(place)?.as_str())
        .find(|text| !text.is_empty())
}

fn short(text: &str) -> String {
    text.chars().take(LONGEST_FIELD).collect()
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn a_comment_says_who_wrote_what_where() {
        let payload = json!({
            "action": "created",
            "issue": { "title": "Upload fails", "html_url": "https://github.com/acme/api/issues/7", "body": "It stops." },
            "comment": { "html_url": "https://github.com/acme/api/issues/7#issuecomment-1", "body": "x".repeat(5_000) },
            "repository": { "full_name": "acme/api", "html_url": "https://github.com/acme/api" },
            "sender": { "login": "sam" }
        });
        let event = read("issue_comment", &payload);
        assert_eq!(event.name, "issue_comment");
        assert_eq!(event.action.as_deref(), Some("created"));
        assert_eq!(event.sender.as_deref(), Some("sam"));
        assert_eq!(event.repo.as_deref(), Some("acme/api"));
        assert_eq!(event.title.as_deref(), Some("Upload fails"));
        assert!(event.link.unwrap().ends_with("#issuecomment-1"));
        assert_eq!(event.text.len(), MOST_LETTERS);
    }

    #[test]
    fn a_check_says_how_it_ended_and_on_which_branch() {
        let payload = json!({
            "check_run": {
                "name": "lint",
                "conclusion": "failure",
                "html_url": "https://github.com/acme/api/runs/3",
                "output": { "summary": null },
                "check_suite": { "head_branch": "tako/fix-ci/2026-12-27-0900" }
            }
        });
        let event = read("check_run", &payload);
        assert_eq!(event.title.as_deref(), Some("lint"));
        assert_eq!(event.result.as_deref(), Some("failure"));
        assert_eq!(event.text, "");
        assert!(is_about_a_branch_of("fix-ci", &payload));
        assert!(!is_about_a_branch_of("fix", &payload));
    }

    #[test]
    fn a_push_to_a_bots_own_branch_is_its_own() {
        let payload = json!({ "ref": "refs/heads/tako/fix-ci/one" });
        assert!(is_about_a_branch_of("fix-ci", &payload));
        assert_eq!(
            read("push", &payload).branch.as_deref(),
            Some("tako/fix-ci/one")
        );
        assert!(!is_about_a_branch_of(
            "fix-ci",
            &json!({ "ref": "refs/heads/main" })
        ));
        assert!(!is_about_a_branch_of("fix-ci", &json!([])));
    }
}
