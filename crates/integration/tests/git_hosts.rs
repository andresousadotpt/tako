use std::path::Path;
use std::sync::Arc;

use tako_protocol::git_host::HostType;
use tako_testkit::fake_cli::{Call, FakeCli};
use tako_testkit::sample;
use takod::git_hosts::{
    Check, CheckState, CliSetup, CommentPlace, GitHost, HeadBranch, HostError, HostRepo, Issue,
    IssueQuery, IssueState, NewPullRequest, Polled, PullRequest, PullRequestId, PullRequestState,
    ReviewComment, SignIn, YourPullRequest, driver,
};

const FAKE_CLI: &str = env!("CARGO_BIN_EXE_fake-cli");
const BRANCH: &str = "tako/retry/writer-1";
const BASE_COMMIT: &str = "1a2b3c4d5e6f708192a3b4c5d6e7f8091a2b3c4d";
const COMMIT: &str = "9f2c4e1b7a3d5c6e8f0a1b2c3d4e5f6a7b8c9d0e";
const TITLE: &str = "Retry failed uploads";
const BODY: &str = "Tries three times.";

struct Host {
    host_type: HostType,
    cli: &'static str,
    name: &'static str,
    pull_request_url: &'static str,
    etag: &'static str,
    prompts_off: (&'static str, &'static str),
}

const HOSTS: [Host; 2] = [
    Host {
        host_type: HostType::Github,
        cli: "gh",
        name: "github.com",
        pull_request_url: "https://github.com/acme/api/pull/12",
        etag: "\"5b1f0c2e\"",
        prompts_off: ("GH_PROMPT_DISABLED", "1"),
    },
    Host {
        host_type: HostType::Gitlab,
        cli: "glab",
        name: "gitlab.com",
        pull_request_url: "https://gitlab.com/acme/api/-/merge_requests/12",
        etag: "W/\"5b1f0c2e\"",
        prompts_off: ("GLAB_NO_PROMPT", "true"),
    },
];

struct Run {
    fake: FakeCli,
    driver: Box<dyn GitHost + Send + Sync>,
}

impl Host {
    fn run(&self, fixtures: &[&str]) -> Run {
        self.run_with(FakeCli::new(Path::new(FAKE_CLI), self.cli, fixtures))
    }

    fn run_with_token(&self, fixture: &str, token: &str) -> Run {
        let fake = FakeCli::with_token(Path::new(FAKE_CLI), self.cli, &[fixture], token);
        self.run_with(fake)
    }

    fn run_with(&self, fake: FakeCli) -> Run {
        let setup = CliSetup::new(fake.program()).with_search_path("/usr/bin:/bin".into());
        let driver = driver(self.host_type, setup).unwrap();
        Run { fake, driver }
    }

    fn repo(&self, path: &str) -> HostRepo {
        HostRepo::new(self.name, path).unwrap()
    }

    fn id(&self) -> PullRequestId {
        PullRequestId {
            repo: self.repo("acme/api"),
            number: 12,
        }
    }

    fn head(&self, path: &str) -> HeadBranch {
        HeadBranch {
            repo: self.repo(path),
            branch: BRANCH.to_string(),
        }
    }

    fn request(&self, head: &str) -> NewPullRequest {
        NewPullRequest {
            repo: self.repo("acme/api"),
            base: "main".to_string(),
            head: self.head(head),
            commit: COMMIT.to_string(),
            title: TITLE.to_string(),
            body: BODY.to_string(),
            draft: false,
        }
    }

    fn sign_in(&self, fixture: &str) -> Result<SignIn, HostError> {
        self.run(&[fixture]).driver.sign_in(self.name)
    }

    fn read(&self, fixture: &str) -> PullRequest {
        match self.run(&[fixture]).driver.read(&self.id(), None).unwrap() {
            Polled::Read { pull_request, .. } => *pull_request,
            Polled::NotModified => panic!("{} said nothing changed", self.cli),
        }
    }

    fn assert_expected(&self, pull_request: &PullRequest) {
        assert_eq!(pull_request.id, self.id());
        assert_eq!(pull_request.url, self.pull_request_url);
        assert_eq!(pull_request.title, TITLE);
        assert_eq!(pull_request.body.shown, BODY);
        assert_eq!(pull_request.state, PullRequestState::Open);
        assert!(!pull_request.draft);
        assert_eq!(pull_request.base, "main");
        assert_eq!(pull_request.branch, BRANCH);
        assert_eq!(pull_request.commit, COMMIT);
    }
}

fn signed_in(plain_text_token: bool) -> SignIn {
    SignIn::SignedIn {
        account: Some("sam".to_string()),
        plain_text_token,
    }
}

fn only_call(run: &Run) -> Call {
    let mut calls = run.fake.calls();
    assert_eq!(calls.len(), 1);
    calls.remove(0)
}

#[test]
fn a_sign_in_names_the_account_and_where_the_token_is() {
    for host in &HOSTS {
        assert_eq!(host.sign_in("sign-in").unwrap(), signed_in(false));
        assert_eq!(host.sign_in("sign-in-plain-text").unwrap(), signed_in(true));
    }
}

#[test]
fn no_login_or_a_rejected_one_is_signed_out() {
    for host in &HOSTS {
        assert_eq!(host.sign_in("signed-out").unwrap(), SignIn::SignedOut);
        assert_eq!(host.sign_in("sign-in-rejected").unwrap(), SignIn::SignedOut);
    }
}

#[test]
fn a_host_that_doesnt_answer_isnt_signed_out() {
    for host in &HOSTS {
        let error = host.sign_in("sign-in-offline").unwrap_err();
        assert!(error.to_string().contains("connection refused"), "{error}");
    }
}

#[test]
fn an_old_gh_with_no_refresh_flag_still_checks_the_sign_in() {
    let run = HOSTS[0].run(&["sign-in-old-gh", "sign-in-old-gh-retry"]);
    assert_eq!(run.driver.sign_in("github.com").unwrap(), signed_in(false));
    assert_eq!(run.fake.calls().len(), 2);
}

#[test]
fn a_missing_cli_is_an_error() {
    for host in &HOSTS {
        let driver = driver(host.host_type, CliSetup::new("/no/such/cli".into())).unwrap();
        let error = driver.sign_in(host.name).unwrap_err();
        assert!(matches!(error, HostError::Io { .. }), "{error:?}");
    }
}

#[test]
fn open_sends_the_text_on_stdin_and_returns_the_new_pull_request() {
    for host in &HOSTS {
        let run = host.run(&["open"]);
        host.assert_expected(&run.driver.open(&host.request("acme/api")).unwrap());
        assert_eq!(only_call(&run).stdin, BODY);
    }
}

#[test]
fn a_draft_opens_as_a_draft() {
    for host in &HOSTS {
        let run = host.run(&["open-draft"]);
        let request = NewPullRequest {
            draft: true,
            ..host.request("acme/api")
        };
        assert!(run.driver.open(&request).unwrap().draft);
        assert_eq!(only_call(&run).stdin, BODY);
    }
    let run = HOSTS[0].run(&["open-fork"]);
    let from_a_fork = NewPullRequest {
        draft: true,
        ..HOSTS[0].request("sam/api")
    };
    run.driver.open(&from_a_fork).unwrap();
    let sent: serde_json::Value = serde_json::from_str(&only_call(&run).stdin).unwrap();
    assert_eq!(sent["draft"], true);
}

#[test]
fn open_from_a_fork_goes_to_the_base_repo() {
    for host in &HOSTS {
        let run = host.run(&["open-fork"]);
        host.assert_expected(&run.driver.open(&host.request("sam/api")).unwrap());
    }
}

#[test]
fn open_from_a_fork_on_github_names_the_forks_owner() {
    let run = HOSTS[0].run(&["open-fork"]);
    run.driver.open(&HOSTS[0].request("sam/api")).unwrap();
    let sent: serde_json::Value = serde_json::from_str(&only_call(&run).stdin).unwrap();
    let expected = serde_json::json!({
        "title": TITLE, "body": BODY, "base": "main", "head": format!("sam:{BRANCH}"),
    });
    assert_eq!(sent, expected);
}

#[test]
fn find_skips_the_same_branch_name_in_someone_elses_fork() {
    for host in &HOSTS {
        let run = host.run(&["find"]);
        let found = run
            .driver
            .find(&host.repo("acme/api"), &host.head("acme/api"));
        host.assert_expected(&found.unwrap().unwrap());
    }
}

#[test]
fn find_matches_a_branch_in_your_fork() {
    let fixtures: [&[&str]; 2] = [&["find"], &["find", "find-fork-project"]];
    for (host, fixtures) in HOSTS.iter().zip(fixtures) {
        let run = host.run(fixtures);
        let found = run
            .driver
            .find(&host.repo("acme/api"), &host.head("sam/api"));
        assert_eq!(found.unwrap().unwrap().id.number, 13);
    }
}

#[test]
fn find_with_no_pull_request_gives_none() {
    for host in &HOSTS {
        let run = host.run(&["find-none"]);
        let found = run
            .driver
            .find(&host.repo("acme/api"), &host.head("acme/api"));
        assert_eq!(found.unwrap(), None);
    }
}

#[test]
fn read_gives_the_pull_request_and_its_etag() {
    for host in &HOSTS {
        let polled = host.run(&["read"]).driver.read(&host.id(), None).unwrap();
        let Polled::Read { pull_request, etag } = polled else {
            panic!("{} said nothing changed", host.cli);
        };
        host.assert_expected(&pull_request);
        assert_eq!(pull_request.author.as_deref(), Some("sam"));
        assert_eq!(pull_request.base_commit.as_deref(), Some(BASE_COMMIT));
        assert_eq!(etag.as_deref(), Some(host.etag));
    }
}

#[test]
fn read_with_the_same_etag_says_nothing_changed() {
    for host in &HOSTS {
        let run = host.run(&["read-not-modified"]);
        let polled = run.driver.read(&host.id(), Some(host.etag)).unwrap();
        assert_eq!(polled, Polled::NotModified);
    }
}

#[test]
fn read_tells_merged_from_closed() {
    for host in &HOSTS {
        let merged = host.read("read-merged");
        assert_eq!(merged.state, PullRequestState::Merged);
        assert_eq!(merged.body.shown, "");
        let closed = host.read("read-closed");
        assert_eq!(closed.state, PullRequestState::Closed);
        assert!(closed.draft);
    }
}

#[test]
fn a_missing_pull_request_is_an_error_with_the_clis_words() {
    for host in &HOSTS {
        let run = host.run(&["read-missing"]);
        let error = run.driver.read(&host.id(), None).unwrap_err();
        assert!(error.to_string().contains("HTTP 404"), "{error}");
    }
}

#[test]
fn a_token_in_the_output_never_shows() {
    let tokens = [sample::github_token(), sample::gitlab_token()];
    for (host, token) in HOSTS.iter().zip(tokens) {
        let run = host.run_with_token("read-token", &token);
        let polled = run.driver.read(&host.id(), None).unwrap();
        assert!(!format!("{polled:?}").contains(&token));
        let Polled::Read { pull_request, .. } = polled else {
            panic!("{} said nothing changed", host.cli);
        };
        assert_eq!(pull_request.title, "Use [REDACTED]");
        assert_eq!(pull_request.body.shown, "Set [REDACTED] first.");
        assert_eq!(
            pull_request.body.exact_to_send_back(),
            format!("Set {token} first.")
        );
    }
}

#[test]
fn a_token_in_an_error_never_shows() {
    let tokens = [sample::github_token(), sample::gitlab_token()];
    for (host, token) in HOSTS.iter().zip(tokens) {
        let run = host.run_with_token("read-failed-token", &token);
        let error = run.driver.read(&host.id(), None).unwrap_err();
        assert!(error.to_string().contains("the token [REDACTED]"));
        assert!(!format!("{error:?}").contains(&token));
    }
}

#[test]
fn a_known_secret_in_the_output_never_shows() {
    for host in &HOSTS {
        let fake = FakeCli::new(Path::new(FAKE_CLI), host.cli, &["read"]);
        let known_values: Arc<[String]> = Arc::from([BODY.to_string()]);
        let setup = CliSetup::new(fake.program()).with_known_values(known_values);
        let polled = driver(host.host_type, setup)
            .unwrap()
            .read(&host.id(), None)
            .unwrap();
        assert!(!format!("{polled:?}").contains(BODY));
    }
}

#[test]
fn set_body_sends_the_text_on_stdin() {
    for host in &HOSTS {
        let run = host.run(&["set-body"]);
        run.driver.set_body(&host.id(), "New text").unwrap();
        assert_eq!(only_call(&run).stdin, "New text");
    }
}

fn comment(author: &str, body: &str, place: Option<CommentPlace>) -> ReviewComment {
    ReviewComment {
        author: Some(author.to_string()),
        body: body.to_string(),
        created_at: String::new(),
        url: None,
        place,
    }
}

#[test]
fn comments_come_oldest_first_with_the_line_they_are_on() {
    let fixtures: [&[&str]; 2] = [&["comments", "comments-on-lines"], &["comments"]];
    let on_a_line = CommentPlace {
        path: "src/upload.ts".to_string(),
        line: Some(42),
    };
    let expected = [
        comment("kim", "Does it stop after three?", None),
        comment("kim", "Name this constant.", Some(on_a_line)),
        comment("lee", "Good to merge.", None),
    ];
    for (host, fixtures) in HOSTS.iter().zip(fixtures) {
        let comments = host.run(fixtures).driver.comments(&host.id()).unwrap();
        assert!(comments[0].created_at.starts_with("2026-12-21T09:10:00"));
        let link = comments[0].url.as_deref().unwrap();
        assert!(link.starts_with(host.pull_request_url), "{link}");
        let without_time_and_link: Vec<ReviewComment> = comments
            .into_iter()
            .map(|comment| ReviewComment {
                created_at: String::new(),
                url: None,
                ..comment
            })
            .collect();
        assert_eq!(without_time_and_link, expected);
    }
}

#[test]
fn checks_have_a_state_each() {
    let expected = [
        ("build", CheckState::Passed),
        ("lint", CheckState::Failed),
        ("test", CheckState::Pending),
        ("deploy", CheckState::Skipped),
        ("docs", CheckState::Canceled),
    ];
    for host in &HOSTS {
        let checks = host.run(&["checks"]).driver.checks(&host.id()).unwrap();
        assert!(checks.iter().all(|check| check.url.is_some()));
        let states: Vec<(&str, CheckState)> = checks
            .iter()
            .map(|Check { name, state, .. }| (name.as_str(), *state))
            .collect();
        assert_eq!(states, expected);
    }
}

#[test]
fn a_pull_request_with_no_checks_has_an_empty_list() {
    for host in &HOSTS {
        let checks = host.run(&["no-checks"]).driver.checks(&host.id());
        assert_eq!(checks.unwrap(), []);
    }
}

#[test]
fn a_failed_job_has_a_log_that_anyone_can_read() {
    let logs = [
        (
            "https://github.com/acme/api/actions/runs/2/job/21",
            "##[group]Run npm run lint\nupload.ts:12: unused variable\n##[error]Process completed with exit code 1.",
        ),
        (
            "https://gitlab.com/acme/api/-/jobs/21",
            "$ npm run lint\nupload.ts:12: unused variable\nERROR: Job failed: exit code 1\n",
        ),
    ];
    for (host, (link, log)) in HOSTS.iter().zip(logs) {
        let run = host.run(&["check-log"]);
        let read = run.driver.check_log(&host.repo("acme/api"), link);
        assert_eq!(read.unwrap().as_deref(), Some(log));
        let elsewhere = run.driver.check_log(&host.repo("acme/web"), link);
        assert_eq!(elsewhere.unwrap(), None);
        assert_eq!(run.fake.calls().len(), 1);
    }
}

fn assert_expected_issue(host: &Host, issue: &Issue, state: IssueState) {
    let Issue { url, .. } = issue;
    assert!(url.starts_with("https://") && url.contains(host.name) && url.ends_with("/31"));
    let expected = Issue {
        number: 31,
        title: "Uploads fail on slow networks".to_string(),
        body: "It gives up after one try.".to_string(),
        state,
        author: Some("kim".to_string()),
        labels: vec!["bug".to_string()],
        url: url.clone(),
    };
    assert_eq!(*issue, expected);
}

#[test]
fn your_open_pull_requests_have_what_a_bot_watches() {
    let of_github = [
        ("preview", CheckState::Passed),
        ("build", CheckState::Passed),
        ("lint", CheckState::Pending),
    ];
    let of_gitlab = [
        ("build", CheckState::Passed),
        ("lint", CheckState::Failed),
        ("test", CheckState::Pending),
        ("deploy", CheckState::Skipped),
        ("docs", CheckState::Canceled),
    ];
    let expected: [(usize, &[(&str, CheckState)]); 2] = [(1, &of_github), (0, &of_gitlab)];
    for (host, (reviews, checks)) in HOSTS.iter().zip(expected) {
        let run = host.run(&["yours", "checks"]);
        let yours = run.driver.your_open_ones(&host.repo("acme/api")).unwrap();
        let [one] = yours.as_slice() else {
            panic!("{yours:?}");
        };
        let states: Vec<(&str, CheckState)> = one
            .checks
            .iter()
            .map(|check| (check.name.as_str(), check.state))
            .collect();
        assert_eq!(states, checks);
        let expected = YourPullRequest {
            id: host.id(),
            url: host.pull_request_url.to_string(),
            title: TITLE.to_string(),
            branch: "retry-uploads".to_string(),
            commit: COMMIT.to_string(),
            checks: one.checks.clone(),
            reviews,
            comments: 1,
        };
        assert_eq!(*one, expected);
    }
}

#[test]
fn issues_come_from_a_search_or_by_number() {
    let query = IssueQuery {
        state: Some(IssueState::Open),
        search: Some("upload".to_string()),
        limit: 20,
    };
    for host in &HOSTS {
        let run = host.run(&["issues", "issue"]);
        let repo = host.repo("acme/api");
        let issues = run.driver.issues(&repo, &query).unwrap();
        assert_eq!(issues.len(), 1);
        assert_expected_issue(host, &issues[0], IssueState::Open);
        let issue = run.driver.issue(&repo, 31).unwrap();
        assert_expected_issue(host, &issue, IssueState::Closed);
    }
}

#[test]
fn every_call_has_prompts_and_colors_off_and_runs_in_no_repo() {
    for host in &HOSTS {
        let run = host.run(&["sign-in"]);
        run.driver.sign_in(host.name).unwrap();
        let call = only_call(&run);
        let (name, value) = host.prompts_off;
        assert_eq!(call.env.get(name).map(String::as_str), Some(value));
        assert_eq!(call.env["NO_COLOR"], "1");
        assert_eq!(call.env["PATH"], "/usr/bin:/bin");
        assert_eq!(call.folder, Path::new("/"));
        assert!(!call.args.iter().any(|arg| arg.contains("show-token")));
    }
}

#[test]
fn a_command_with_no_fixture_fails_with_its_arguments() {
    let run = HOSTS[0].run(&[]);
    let error = run.driver.sign_in("github.com").unwrap_err();
    assert!(error.to_string().contains("no fixture for"), "{error}");
}
