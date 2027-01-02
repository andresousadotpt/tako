use tako_terminal::visible;

pub struct Event {
    pub name: &'static str,
    pub short: &'static str,
    pub on_github: &'static str,
}

pub const SHOWN_FIRST: usize = 5;

pub const EVENTS: [Event; 12] = [
    event("issues", "Issues", "Issues"),
    event("issue_comment", "Comments", "Issue comments"),
    event("check_run", "Checks", "Check runs"),
    event("pull_request_review", "Reviews", "Pull request reviews"),
    event("pull_request", "PRs", "Pull requests"),
    event(
        "pull_request_review_comment",
        "Review comments",
        "Pull request review comments",
    ),
    event("push", "Pushes", "Pushes"),
    event("workflow_run", "Workflow runs", "Workflow runs"),
    event("check_suite", "Check suites", "Check suites"),
    event("deployment_status", "Deployments", "Deployment statuses"),
    event("release", "Releases", "Releases"),
    event("discussion", "Discussions", "Discussions"),
];

const fn event(name: &'static str, short: &'static str, on_github: &'static str) -> Event {
    Event {
        name,
        short,
        on_github,
    }
}

pub fn names_on_github(events: &[String]) -> String {
    let names = events.iter().map(|name| {
        let known = EVENTS.iter().find(|event| event.name == name);
        known.map_or_else(|| visible(name), |event| event.on_github.to_string())
    });
    names.collect::<Vec<_>>().join(", ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn events_have_the_names_of_githubs_page() {
        let events = ["issues", "issue_comment", "star"].map(str::to_string);
        assert_eq!(names_on_github(&events), "Issues, Issue comments, star");
    }
}
