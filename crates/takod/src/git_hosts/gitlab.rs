use serde::Deserialize;

use super::check_log::number_in;
use super::cli::{CliSetup, Fetched, HostCli, HostError};
use super::response::ended_at;
use super::{
    Check, CheckState, CommentPlace, GitHost, HeadBranch, HostRepo, Issue, IssueQuery, IssueState,
    NewPullRequest, Polled, PullRequest, PullRequestId, PullRequestState, ReviewComment, SignIn,
    YourPullRequest,
};
use crate::plain_output::plain;

const NAME: &str = "glab";
const ENV: [(&str, &str); 5] = [
    ("GLAB_NO_PROMPT", "true"),
    ("GLAB_CHECK_UPDATE", "false"),
    ("GLAB_NOTIFY_SKILL_UPDATES", "false"),
    ("GLAB_NO_MINDER_PROMPT", "true"),
    ("GLAB_COLOR", "never"),
];
const UNKNOWN_HOST: &str = "been authenticated with glab";
const NO_TOKEN: &str = "none";
const CONFIG_FILE: &str = "config_file";
const NO_PIPELINE: &str = "no pipeline found";
const MAX_PAGE: u8 = 100;
const YOURS: &str = "state=opened&scope=created_by_me&per_page=50";
const JOB_PLACE: [&str; 2] = ["-", "jobs"];

pub struct Gitlab {
    cli: HostCli,
}

impl Gitlab {
    pub fn new(setup: CliSetup) -> Gitlab {
        Gitlab {
            cli: HostCli::new(NAME, &ENV, setup),
        }
    }

    fn project_id(&self, repo: &HostRepo) -> Result<u64, HostError> {
        let project: Project =
            self.cli
                .json(&["api", "--hostname", &repo.host, &project_path(repo)])?;
        Ok(project.id)
    }
}

impl GitHost for Gitlab {
    fn sign_in(&self, host: &str) -> Result<SignIn, HostError> {
        let args = ["auth", "status", "--hostname", host, "--output", "json"];
        let printed = self.cli.run(&args, None)?;
        if printed.stdout.trim().is_empty() {
            return if printed.stderr.contains(UNKNOWN_HOST) {
                Ok(SignIn::SignedOut)
            } else {
                Err(self.cli.failed(&args, &printed))
            };
        }
        let status: AuthStatus = self.cli.parse(&args, &printed.stdout)?;
        match status.hosts.into_iter().next() {
            None => Ok(SignIn::SignedOut),
            Some(host) => host
                .sign_in()
                .ok_or_else(|| self.cli.failed_with(&args, printed.exit, &host.error)),
        }
    }

    fn open(&self, request: &NewPullRequest) -> Result<PullRequest, HostError> {
        let (repo, head) = (web_url(&request.repo), web_url(&request.head.repo));
        let mut args = vec![
            "mr",
            "create",
            "--repo",
            &repo,
            "--head",
            &head,
            "--source-branch",
            &request.head.branch,
            "--target-branch",
            &request.base,
            "--title",
            &request.title,
            "--description-file",
            "-",
            "--yes",
        ];
        if request.draft {
            args.push("--draft");
        }
        let printed = self.cli.succeed(&args, Some(&request.body))?;
        PullRequest::just_opened(&self.cli, request, &printed)
            .ok_or_else(|| self.cli.unexpected(&args))
    }

    fn find(&self, repo: &HostRepo, head: &HeadBranch) -> Result<Option<PullRequest>, HostError> {
        let listed: Option<Vec<MergeRequest>> = self.cli.json(&[
            "mr",
            "list",
            "--repo",
            &web_url(repo),
            "--source-branch",
            &head.branch,
            "--per-page",
            "100",
            "--output",
            "json",
        ])?;
        let listed = listed.unwrap_or_default();
        let Some(first) = listed.first() else {
            return Ok(None);
        };
        let source = if head.repo.is_same(repo) {
            first.target_project_id
        } else {
            self.project_id(&head.repo)?
        };
        Ok(listed
            .into_iter()
            .find(|found| found.source_project_id == Some(source))
            .map(|found| found.into_pull_request(&self.cli, repo)))
    }

    fn read(&self, pull_request: &PullRequestId, etag: Option<&str>) -> Result<Polled, HostError> {
        let PullRequestId { repo, number } = pull_request;
        let path = format!("{}/merge_requests/{number}", project_path(repo));
        let header = etag.map(|etag| format!("If-None-Match: {etag}"));
        let mut args = vec!["api", "--include", "--hostname", &repo.host, &path];
        if let Some(header) = &header {
            args.extend(["--header", header]);
        }
        Ok(match self.cli.fetch::<MergeRequest>(&args)? {
            Fetched::NotModified => Polled::NotModified,
            Fetched::Body { value, etag } => Polled::Read {
                pull_request: Box::new(value.into_pull_request(&self.cli, repo)),
                etag,
            },
        })
    }

    fn your_open_ones(&self, repo: &HostRepo) -> Result<Vec<YourPullRequest>, HostError> {
        let path = format!("{}/merge_requests?{YOURS}", project_path(repo));
        let listed: Vec<Yours> = self.cli.json(&["api", "--hostname", &repo.host, &path])?;
        listed
            .into_iter()
            .map(|Yours { request, comments }| {
                let pull_request = request.into_pull_request(&self.cli, repo);
                Ok(YourPullRequest {
                    checks: self.checks(&pull_request.id)?,
                    id: pull_request.id,
                    url: pull_request.url,
                    title: pull_request.title,
                    branch: pull_request.branch,
                    commit: pull_request.commit,
                    reviews: 0,
                    comments,
                })
            })
            .collect()
    }

    fn set_body(&self, pull_request: &PullRequestId, body: &str) -> Result<(), HostError> {
        let number = pull_request.number.to_string();
        let repo = web_url(&pull_request.repo);
        let args = [
            "mr",
            "update",
            &number,
            "--repo",
            &repo,
            "--description-file",
            "-",
            "--yes",
        ];
        self.cli.succeed(&args, Some(body)).map(drop)
    }

    fn comments(&self, pull_request: &PullRequestId) -> Result<Vec<ReviewComment>, HostError> {
        let PullRequestId { repo, number } = pull_request;
        let threads: Option<Vec<Thread>> = self.cli.json(&[
            "mr",
            "note",
            "list",
            &number.to_string(),
            "--repo",
            &web_url(repo),
            "--output",
            "json",
        ])?;
        let page = format!("{}/-/merge_requests/{number}", web_url(repo));
        let mut comments: Vec<ReviewComment> = threads
            .unwrap_or_default()
            .into_iter()
            .flat_map(|thread| thread.notes)
            .filter(|note| !note.system)
            .map(|note| note.into_comment(&self.cli, &page))
            .collect();
        comments.sort_by(|left, right| left.created_at.cmp(&right.created_at));
        Ok(comments)
    }

    fn checks(&self, pull_request: &PullRequestId) -> Result<Vec<Check>, HostError> {
        let number = pull_request.number.to_string();
        let repo = web_url(&pull_request.repo);
        let args = [
            "ci",
            "get",
            "--repo",
            &repo,
            "--merge-request",
            &number,
            "--output",
            "json",
        ];
        let printed = self.cli.run(&args, None)?;
        if printed.is_success {
            let pipeline: Pipeline = self.cli.parse(&args, &printed.stdout)?;
            return Ok(pipeline
                .jobs
                .unwrap_or_default()
                .into_iter()
                .map(|job| job.into_check(&self.cli))
                .collect());
        }
        if printed.stderr.contains(NO_PIPELINE) {
            Ok(Vec::new())
        } else {
            Err(self.cli.failed(&args, &printed))
        }
    }

    fn check_log(&self, repo: &HostRepo, check_url: &str) -> Result<Option<String>, HostError> {
        let Some(job) = number_in(check_url, repo, &JOB_PLACE) else {
            return Ok(None);
        };
        let path = format!("{}/jobs/{job}/trace", project_path(repo));
        let printed = self
            .cli
            .succeed(&["api", "--hostname", &repo.host, &path], None)?;
        Ok(Some(self.cli.redact(&plain(&printed))))
    }

    fn issues(&self, repo: &HostRepo, query: &IssueQuery) -> Result<Vec<Issue>, HostError> {
        let repo = web_url(repo);
        let limit = query.limit.min(MAX_PAGE).to_string();
        let mut args = vec![
            "issue",
            "list",
            "--repo",
            &repo,
            "--per-page",
            &limit,
            "--output",
            "json",
        ];
        match query.state {
            Some(IssueState::Open) => {}
            Some(IssueState::Closed) => args.push("--closed"),
            None => args.push("--all"),
        }
        if let Some(search) = &query.search {
            args.extend(["--search", search]);
        }
        let issues: Option<Vec<ListedIssue>> = self.cli.json(&args)?;
        Ok(issues
            .unwrap_or_default()
            .into_iter()
            .map(|issue| issue.into_issue(&self.cli))
            .collect())
    }

    fn issue(&self, repo: &HostRepo, number: u64) -> Result<Issue, HostError> {
        let issue: ListedIssue = self.cli.json(&[
            "issue",
            "view",
            &number.to_string(),
            "--repo",
            &web_url(repo),
            "--output",
            "json",
        ])?;
        Ok(issue.into_issue(&self.cli))
    }
}

fn web_url(repo: &HostRepo) -> String {
    format!("https://{repo}")
}

fn project_path(repo: &HostRepo) -> String {
    format!("projects/{}", repo.path.replace('/', "%2F"))
}

#[derive(Deserialize)]
struct AuthStatus {
    hosts: Vec<HostStatus>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct HostStatus {
    state: String,
    user: Option<String>,
    error: String,
    token_source: String,
}

impl HostStatus {
    fn sign_in(&self) -> Option<SignIn> {
        let is_rejected = self.error.contains(": 401") || self.error.contains("invalid_grant");
        if self.state == "success" {
            return Some(SignIn::SignedIn {
                account: self.user.clone(),
                plain_text_token: self.token_source == CONFIG_FILE,
            });
        }
        (self.token_source == NO_TOKEN || is_rejected).then_some(SignIn::SignedOut)
    }
}

#[derive(Deserialize)]
struct Project {
    id: u64,
}

#[derive(Deserialize)]
struct User {
    username: String,
}

#[derive(Deserialize)]
struct DiffReferences {
    base_sha: Option<String>,
}

#[derive(Deserialize)]
struct MergeRequest {
    iid: u64,
    web_url: String,
    title: String,
    description: Option<String>,
    state: String,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    author: Option<User>,
    source_branch: String,
    target_branch: String,
    sha: Option<String>,
    #[serde(default)]
    diff_refs: Option<DiffReferences>,
    source_project_id: Option<u64>,
    target_project_id: u64,
    #[serde(default)]
    merged_at: Option<String>,
    #[serde(default)]
    closed_at: Option<String>,
}

#[derive(Deserialize)]
struct Yours {
    #[serde(flatten)]
    request: MergeRequest,
    #[serde(default, rename = "user_notes_count")]
    comments: usize,
}

impl MergeRequest {
    fn into_pull_request(self, cli: &HostCli, repo: &HostRepo) -> PullRequest {
        PullRequest {
            id: PullRequestId {
                repo: repo.clone(),
                number: self.iid,
            },
            url: cli.redact(&self.web_url),
            title: cli.redact(&self.title),
            body: cli.text(self.description.as_deref().unwrap_or_default()),
            state: match self.state.as_str() {
                "merged" => PullRequestState::Merged,
                "closed" => PullRequestState::Closed,
                _ => PullRequestState::Open,
            },
            ended_at: ended_at(self.merged_at, self.closed_at),
            draft: self.draft,
            author: self.author.map(|author| cli.redact(&author.username)),
            base: self.target_branch,
            base_commit: self.diff_refs.and_then(|references| references.base_sha),
            branch: self.source_branch,
            commit: self.sha.unwrap_or_default(),
        }
    }
}

#[derive(Deserialize)]
struct Thread {
    notes: Vec<Note>,
}

#[derive(Deserialize)]
struct Note {
    id: u64,
    body: String,
    author: Option<User>,
    created_at: String,
    #[serde(default)]
    system: bool,
    position: Option<Position>,
}

#[derive(Deserialize)]
struct Position {
    new_path: Option<String>,
    old_path: Option<String>,
    new_line: Option<u32>,
    old_line: Option<u32>,
}

impl Note {
    fn into_comment(self, cli: &HostCli, page: &str) -> ReviewComment {
        ReviewComment {
            author: self.author.map(|author| cli.redact(&author.username)),
            body: cli.redact(&self.body),
            created_at: self.created_at,
            url: Some(format!("{page}#note_{}", self.id)),
            place: self.position.and_then(|position| position.place(cli)),
        }
    }
}

impl Position {
    fn place(self, cli: &HostCli) -> Option<CommentPlace> {
        let non_empty = |path: &String| !path.is_empty();
        let path = self
            .new_path
            .filter(non_empty)
            .or(self.old_path.filter(non_empty))?;
        Some(CommentPlace {
            path: cli.redact(&path),
            line: [self.new_line, self.old_line]
                .into_iter()
                .flatten()
                .find(|line| *line > 0),
        })
    }
}

#[derive(Deserialize)]
struct Pipeline {
    jobs: Option<Vec<Job>>,
}

#[derive(Deserialize)]
struct Job {
    name: String,
    status: String,
    #[serde(default)]
    allow_failure: bool,
    web_url: Option<String>,
}

impl Job {
    fn into_check(self, cli: &HostCli) -> Check {
        Check {
            name: cli.redact(&self.name),
            state: match self.status.as_str() {
                "success" => CheckState::Passed,
                "failed" if self.allow_failure => CheckState::Skipped,
                "failed" => CheckState::Failed,
                "skipped" | "manual" => CheckState::Skipped,
                "canceled" | "canceling" => CheckState::Canceled,
                _ => CheckState::Pending,
            },
            url: self
                .web_url
                .filter(|url| !url.is_empty())
                .map(|url| cli.redact(&url)),
        }
    }
}

#[derive(Deserialize)]
struct ListedIssue {
    iid: u64,
    title: String,
    description: Option<String>,
    state: String,
    author: Option<User>,
    labels: Option<Vec<String>>,
    web_url: String,
}

impl ListedIssue {
    fn into_issue(self, cli: &HostCli) -> Issue {
        Issue {
            number: self.iid,
            title: cli.redact(&self.title),
            body: cli.redact(self.description.as_deref().unwrap_or_default()),
            state: if self.state == "closed" {
                IssueState::Closed
            } else {
                IssueState::Open
            },
            author: self.author.map(|author| cli.redact(&author.username)),
            labels: self
                .labels
                .unwrap_or_default()
                .iter()
                .map(|label| cli.redact(label))
                .collect(),
            url: cli.redact(&self.web_url),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn status(error: &str, token_source: &str) -> Option<SignIn> {
        HostStatus {
            state: "error".to_string(),
            error: error.to_string(),
            token_source: token_source.to_string(),
            ..HostStatus::default()
        }
        .sign_in()
    }

    #[test]
    fn a_rejected_or_missing_token_is_signed_out() {
        let rejected = "GET https://gitlab.com/api/v4/user: 401 {message: 401 Unauthorized}";
        assert_eq!(status(rejected, "keyring"), Some(SignIn::SignedOut));
        let expired = "oauth2: \"invalid_grant\" \"The refresh token is no longer valid\"";
        assert_eq!(status(expired, "keyring"), Some(SignIn::SignedOut));
        assert_eq!(status("", "none"), Some(SignIn::SignedOut));
    }

    #[test]
    fn a_host_or_a_keychain_that_doesnt_answer_says_nothing_about_the_sign_in() {
        assert_eq!(status("dial tcp: connection refused", "keyring"), None);
        assert_eq!(status("could not read the token: locked", ""), None);
    }

    #[test]
    fn a_failed_job_that_may_fail_doesnt_fail_the_pull_request() {
        let state = |status: &str, allow_failure| {
            let job = Job {
                name: "lint".to_string(),
                status: status.to_string(),
                allow_failure,
                web_url: None,
            };
            let setup = CliSetup::new("/no/such/glab".into());
            job.into_check(&HostCli::new(NAME, &ENV, setup)).state
        };
        assert_eq!(state("failed", false), CheckState::Failed);
        assert_eq!(state("failed", true), CheckState::Skipped);
        assert_eq!(state("waiting_for_resource", false), CheckState::Pending);
    }
}
