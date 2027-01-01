mod yours;

use std::collections::HashMap;

use serde::Deserialize;
use serde_json::json;
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;

use self::yours::Yours;
use super::check_log::{self, number_in};
use super::cli::{CliSetup, Fetched, HostCli, HostError};
use super::response::ended_at;
use super::{
    Check, CheckState, CommentPlace, GitHost, HeadBranch, HostRepo, Issue, IssueQuery, IssueState,
    NewPullRequest, Polled, PullRequest, PullRequestId, PullRequestState, ReviewComment, SignIn,
    YourPullRequest,
};

const NAME: &str = "gh";
const ENV: [(&str, &str); 4] = [
    ("GH_PROMPT_DISABLED", "1"),
    ("GH_NO_UPDATE_NOTIFIER", "1"),
    ("GH_NO_EXTENSION_UPDATE_NOTIFIER", "1"),
    ("GH_SPINNER_DISABLED", "1"),
];
const LISTED_FIELDS: &str = "number,url,title,body,isDraft,baseRefName,headRefName,headRefOid,headRepository,headRepositoryOwner";
const YOURS_FIELDS: &str =
    "number,url,title,headRefName,headRefOid,statusCheckRollup,reviews,comments";
const MOST_OF_YOURS: &str = "50";
const ISSUE_FIELDS: &str = "number,title,body,state,author,labels,url";
const NO_REFRESH: &str = "--no-refresh";
const PLAIN_TEXT_FILE: &str = "hosts.yml";
const NO_CHECKS: &str = "no checks reported";
const JOB_PLACE: [&str; 4] = ["actions", "runs", "", "job"];

pub struct Github {
    cli: HostCli,
}

impl Github {
    pub fn new(setup: CliSetup) -> Github {
        Github {
            cli: HostCli::new(NAME, &ENV, setup),
        }
    }

    fn open_from_a_fork(&self, request: &NewPullRequest) -> Result<PullRequest, HostError> {
        let (owner, name) = owner_and_name(&request.head.repo);
        let mut fields = json!({
            "title": request.title,
            "body": request.body,
            "base": request.base,
            "head": format!("{owner}:{}", request.head.branch),
        });
        if request.draft {
            fields["draft"] = json!(true);
        }
        if owner.eq_ignore_ascii_case(owner_and_name(&request.repo).0) {
            fields["head_repo"] = json!(name);
        }
        let path = format!("repos/{}/pulls", request.repo.path);
        let args = [
            "api",
            "--hostname",
            &request.repo.host,
            "--method",
            "POST",
            &path,
            "--input",
            "-",
        ];
        let printed = self.cli.succeed(&args, Some(&fields.to_string()))?;
        let opened: RestPullRequest = self.cli.parse(&args, &printed)?;
        Ok(opened.into_pull_request(&self.cli, &request.repo))
    }
}

impl GitHost for Github {
    fn sign_in(&self, host: &str) -> Result<SignIn, HostError> {
        let args = [
            "auth",
            "status",
            "--json",
            "hosts",
            "--active",
            "--hostname",
            host,
            NO_REFRESH,
        ];
        let mut printed = self.cli.run(&args, None)?;
        if !printed.is_success && printed.stderr.contains(NO_REFRESH) {
            printed = self.cli.run(&args[..args.len() - 1], None)?;
        }
        if !printed.is_success {
            return Err(self.cli.failed(&args, &printed));
        }
        let status: AuthStatus = self.cli.parse(&args, &printed.stdout)?;
        let account = status
            .hosts
            .into_values()
            .flatten()
            .find(|account| account.active);
        match account {
            None => Ok(SignIn::SignedOut),
            Some(account) => account.sign_in(OffsetDateTime::now_utc()).ok_or_else(|| {
                self.cli
                    .failed_with(&args, printed.exit, &account.error_text())
            }),
        }
    }

    fn open(&self, request: &NewPullRequest) -> Result<PullRequest, HostError> {
        if !request.head.repo.is_same(&request.repo) {
            return self.open_from_a_fork(request);
        }
        let repo = request.repo.to_string();
        let mut args = vec![
            "pr",
            "create",
            "--repo",
            &repo,
            "--head",
            &request.head.branch,
            "--base",
            &request.base,
            "--title",
            &request.title,
            "--body-file",
            "-",
        ];
        if request.draft {
            args.push("--draft");
        }
        let printed = self.cli.succeed(&args, Some(&request.body))?;
        PullRequest::just_opened(&self.cli, request, &printed)
            .ok_or_else(|| self.cli.unexpected(&args))
    }

    fn find(&self, repo: &HostRepo, head: &HeadBranch) -> Result<Option<PullRequest>, HostError> {
        let listed: Vec<ListedPullRequest> = self.cli.json(&[
            "pr",
            "list",
            "--repo",
            &repo.to_string(),
            "--head",
            &head.branch,
            "--state",
            "open",
            "--limit",
            "100",
            "--json",
            LISTED_FIELDS,
        ])?;
        Ok(listed
            .into_iter()
            .find(|found| found.is_from(&head.repo))
            .map(|found| found.into_pull_request(&self.cli, repo)))
    }

    fn read(&self, pull_request: &PullRequestId, etag: Option<&str>) -> Result<Polled, HostError> {
        let PullRequestId { repo, number } = pull_request;
        let path = format!("repos/{}/pulls/{number}", repo.path);
        let header = etag.map(|etag| format!("If-None-Match: {etag}"));
        let mut args = vec!["api", "--include", "--hostname", &repo.host, &path];
        if let Some(header) = &header {
            args.extend(["--header", header]);
        }
        Ok(match self.cli.fetch::<RestPullRequest>(&args)? {
            Fetched::NotModified => Polled::NotModified,
            Fetched::Body { value, etag } => Polled::Read {
                pull_request: Box::new(value.into_pull_request(&self.cli, repo)),
                etag,
            },
        })
    }

    fn your_open_ones(&self, repo: &HostRepo) -> Result<Vec<YourPullRequest>, HostError> {
        let listed: Vec<Yours> = self.cli.json(&[
            "pr",
            "list",
            "--repo",
            &repo.to_string(),
            "--author",
            "@me",
            "--state",
            "open",
            "--limit",
            MOST_OF_YOURS,
            "--json",
            YOURS_FIELDS,
        ])?;
        Ok(listed
            .into_iter()
            .map(|yours| yours.into_yours(&self.cli, repo))
            .collect())
    }

    fn set_body(&self, pull_request: &PullRequestId, body: &str) -> Result<(), HostError> {
        let number = pull_request.number.to_string();
        let repo = pull_request.repo.to_string();
        let args = ["pr", "edit", &number, "--repo", &repo, "--body-file", "-"];
        self.cli.succeed(&args, Some(body)).map(drop)
    }

    fn comments(&self, pull_request: &PullRequestId) -> Result<Vec<ReviewComment>, HostError> {
        let PullRequestId { repo, number } = pull_request;
        let talk: Talk = self.cli.json(&[
            "pr",
            "view",
            &number.to_string(),
            "--repo",
            &repo.to_string(),
            "--json",
            "comments,reviews",
        ])?;
        let on_lines: Vec<LineComment> = self.cli.pages(&[
            "api",
            "--paginate",
            "--hostname",
            &repo.host,
            &format!("repos/{}/pulls/{number}/comments?per_page=100", repo.path),
        ])?;
        let mut comments: Vec<ReviewComment> = talk
            .comments
            .into_iter()
            .chain(talk.reviews)
            .filter(|remark| !remark.body.trim().is_empty())
            .map(|remark| remark.into_comment(&self.cli))
            .chain(
                on_lines
                    .into_iter()
                    .map(|comment| comment.into_comment(&self.cli)),
            )
            .collect();
        comments.sort_by(|left, right| left.created_at.cmp(&right.created_at));
        Ok(comments)
    }

    fn checks(&self, pull_request: &PullRequestId) -> Result<Vec<Check>, HostError> {
        let number = pull_request.number.to_string();
        let repo = pull_request.repo.to_string();
        let args = [
            "pr",
            "checks",
            &number,
            "--repo",
            &repo,
            "--json",
            "name,bucket,link",
        ];
        let printed = self.cli.run(&args, None)?;
        if printed.stdout.trim().is_empty() {
            return if printed.stderr.contains(NO_CHECKS) {
                Ok(Vec::new())
            } else {
                Err(self.cli.failed(&args, &printed))
            };
        }
        let checks: Vec<ListedCheck> = self.cli.parse(&args, &printed.stdout)?;
        Ok(checks
            .into_iter()
            .map(|check| check.into_check(&self.cli))
            .collect())
    }

    fn check_log(&self, repo: &HostRepo, check_url: &str) -> Result<Option<String>, HostError> {
        let Some(job) = number_in(check_url, repo, &JOB_PLACE) else {
            return Ok(None);
        };
        let repo = repo.to_string();
        let args = ["run", "view", "--job", job, "--repo", &repo, "--log-failed"];
        let printed = self.cli.succeed(&args, None)?;
        let log = check_log::of_github_actions(&printed);
        Ok(Some(self.cli.redact(&log)))
    }

    fn issues(&self, repo: &HostRepo, query: &IssueQuery) -> Result<Vec<Issue>, HostError> {
        let repo = repo.to_string();
        let limit = query.limit.to_string();
        let state = match query.state {
            Some(IssueState::Open) => "open",
            Some(IssueState::Closed) => "closed",
            None => "all",
        };
        let mut args = vec![
            "issue",
            "list",
            "--repo",
            &repo,
            "--state",
            state,
            "--limit",
            &limit,
            "--json",
            ISSUE_FIELDS,
        ];
        if let Some(search) = &query.search {
            args.extend(["--search", search]);
        }
        let issues: Vec<ListedIssue> = self.cli.json(&args)?;
        Ok(issues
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
            &repo.to_string(),
            "--json",
            ISSUE_FIELDS,
        ])?;
        Ok(issue.into_issue(&self.cli))
    }
}

fn owner_and_name(repo: &HostRepo) -> (&str, &str) {
    repo.path.split_once('/').unwrap_or((&repo.path, ""))
}

#[derive(Deserialize)]
struct AuthStatus {
    hosts: HashMap<String, Vec<Account>>,
}

#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Account {
    state: String,
    error: String,
    active: bool,
    login: String,
    token_source: String,
    refreshable: bool,
    token_expires_at: Option<String>,
    refresh_token_expires_at: Option<String>,
}

impl Account {
    fn sign_in(&self, now: OffsetDateTime) -> Option<SignIn> {
        let is_rejected =
            self.error.contains("HTTP 401") || self.error.contains("401 Unauthorized");
        match self.state.as_str() {
            "success" => Some(self.signed_in()),
            "refresh_expired" => Some(SignIn::SignedOut),
            _ if is_rejected && self.can_renew(now) => Some(self.signed_in()),
            _ if is_rejected => Some(SignIn::SignedOut),
            _ => None,
        }
    }

    fn signed_in(&self) -> SignIn {
        SignIn::SignedIn {
            account: (!self.login.is_empty()).then(|| self.login.clone()),
            plain_text_token: self.token_source.ends_with(PLAIN_TEXT_FILE),
        }
    }

    fn can_renew(&self, now: OffsetDateTime) -> bool {
        let has_passed = |time: &Option<String>| {
            time.as_deref()
                .and_then(|time| OffsetDateTime::parse(time, &Rfc3339).ok())
                .is_some_and(|time| time <= now)
        };
        self.refreshable
            && has_passed(&self.token_expires_at)
            && !has_passed(&self.refresh_token_expires_at)
    }

    fn error_text(&self) -> String {
        if self.error.is_empty() {
            format!("the sign-in check ended with: {}", self.state)
        } else {
            self.error.clone()
        }
    }
}

#[derive(Deserialize)]
struct User {
    login: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ListedPullRequest {
    number: u64,
    url: String,
    title: String,
    body: String,
    is_draft: bool,
    base_ref_name: String,
    head_ref_name: String,
    head_ref_oid: String,
    head_repository: Option<Named>,
    head_repository_owner: Option<User>,
}

#[derive(Deserialize)]
struct Named {
    name: String,
}

impl ListedPullRequest {
    fn is_from(&self, repo: &HostRepo) -> bool {
        match (&self.head_repository_owner, &self.head_repository) {
            (Some(owner), Some(name)) => repo.is_at(&format!("{}/{}", owner.login, name.name)),
            _ => false,
        }
    }

    fn into_pull_request(self, cli: &HostCli, repo: &HostRepo) -> PullRequest {
        PullRequest {
            id: PullRequestId {
                repo: repo.clone(),
                number: self.number,
            },
            url: cli.redact(&self.url),
            title: cli.redact(&self.title),
            body: cli.text(&self.body),
            state: PullRequestState::Open,
            ended_at: None,
            draft: self.is_draft,
            author: None,
            base: self.base_ref_name,
            base_commit: None,
            branch: self.head_ref_name,
            commit: self.head_ref_oid,
        }
    }
}

#[derive(Deserialize)]
struct RestPullRequest {
    number: u64,
    html_url: String,
    title: String,
    body: Option<String>,
    state: String,
    #[serde(default)]
    merged_at: Option<String>,
    #[serde(default)]
    closed_at: Option<String>,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    user: Option<User>,
    base: Reference,
    head: Reference,
}

#[derive(Deserialize)]
struct Reference {
    #[serde(rename = "ref")]
    branch: String,
    sha: String,
}

impl RestPullRequest {
    fn into_pull_request(self, cli: &HostCli, repo: &HostRepo) -> PullRequest {
        PullRequest {
            id: PullRequestId {
                repo: repo.clone(),
                number: self.number,
            },
            url: cli.redact(&self.html_url),
            title: cli.redact(&self.title),
            body: cli.text(self.body.as_deref().unwrap_or_default()),
            state: match self.state.as_str() {
                _ if self.merged_at.is_some() => PullRequestState::Merged,
                "closed" => PullRequestState::Closed,
                _ => PullRequestState::Open,
            },
            ended_at: ended_at(self.merged_at, self.closed_at),
            draft: self.draft,
            author: self.user.map(|user| cli.redact(&user.login)),
            base: self.base.branch,
            base_commit: Some(self.base.sha),
            branch: self.head.branch,
            commit: self.head.sha,
        }
    }
}

#[derive(Deserialize)]
struct Talk {
    comments: Vec<Remark>,
    reviews: Vec<Remark>,
}

#[derive(Deserialize)]
struct Remark {
    author: Option<User>,
    body: String,
    #[serde(alias = "createdAt", alias = "submittedAt")]
    at: Option<String>,
    url: Option<String>,
}

impl Remark {
    fn into_comment(self, cli: &HostCli) -> ReviewComment {
        ReviewComment {
            author: self.author.map(|author| cli.redact(&author.login)),
            body: cli.redact(&self.body),
            created_at: self.at.unwrap_or_default(),
            url: self.url.map(|url| cli.redact(&url)),
            place: None,
        }
    }
}

#[derive(Deserialize)]
struct LineComment {
    user: Option<User>,
    body: String,
    created_at: String,
    html_url: String,
    path: String,
    line: Option<u32>,
}

impl LineComment {
    fn into_comment(self, cli: &HostCli) -> ReviewComment {
        ReviewComment {
            author: self.user.map(|user| cli.redact(&user.login)),
            body: cli.redact(&self.body),
            created_at: self.created_at,
            url: Some(cli.redact(&self.html_url)),
            place: Some(CommentPlace {
                path: cli.redact(&self.path),
                line: self.line,
            }),
        }
    }
}

#[derive(Deserialize)]
struct ListedCheck {
    name: String,
    bucket: String,
    link: String,
}

impl ListedCheck {
    fn into_check(self, cli: &HostCli) -> Check {
        Check {
            name: cli.redact(&self.name),
            state: match self.bucket.as_str() {
                "pass" => CheckState::Passed,
                "fail" => CheckState::Failed,
                "skipping" => CheckState::Skipped,
                "cancel" => CheckState::Canceled,
                _ => CheckState::Pending,
            },
            url: (!self.link.is_empty()).then(|| cli.redact(&self.link)),
        }
    }
}

#[derive(Deserialize)]
struct ListedIssue {
    number: u64,
    title: String,
    body: String,
    state: String,
    author: Option<User>,
    labels: Vec<Named>,
    url: String,
}

impl ListedIssue {
    fn into_issue(self, cli: &HostCli) -> Issue {
        Issue {
            number: self.number,
            title: cli.redact(&self.title),
            body: cli.redact(&self.body),
            state: if self.state.eq_ignore_ascii_case("closed") {
                IssueState::Closed
            } else {
                IssueState::Open
            },
            author: self.author.map(|author| cli.redact(&author.login)),
            labels: self
                .labels
                .iter()
                .map(|label| cli.redact(&label.name))
                .collect(),
            url: cli.redact(&self.url),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const REJECTED: &str = "HTTP 401: Bad credentials (https://api.github.com/)";

    fn sign_in(account: &Account) -> Option<SignIn> {
        let now = OffsetDateTime::parse("2026-12-21T12:00:00Z", &Rfc3339).unwrap();
        account.sign_in(now)
    }

    fn expiring(token_expires: &str, refresh_expires: &str) -> Account {
        Account {
            state: "error".to_string(),
            error: REJECTED.to_string(),
            login: "sam".to_string(),
            refreshable: true,
            token_expires_at: Some(token_expires.to_string()),
            refresh_token_expires_at: Some(refresh_expires.to_string()),
            ..Account::default()
        }
    }

    #[test]
    fn an_expired_token_that_gh_can_renew_is_signed_in() {
        let account = expiring("2026-12-21T11:00:00Z", "2027-06-01T00:00:00Z");
        assert!(matches!(
            sign_in(&account),
            Some(SignIn::SignedIn { account: Some(login), .. }) if login == "sam"
        ));
    }

    #[test]
    fn a_rejected_token_that_gh_cant_renew_is_signed_out() {
        let accounts = [
            expiring("2026-12-21T11:00:00Z", "2026-12-21T11:30:00Z"),
            expiring("2026-12-21T18:00:00Z", "2027-06-01T00:00:00Z"),
            Account {
                refreshable: false,
                ..expiring("2026-12-21T11:00:00Z", "2027-06-01T00:00:00Z")
            },
        ];
        for account in &accounts {
            assert_eq!(sign_in(account), Some(SignIn::SignedOut));
        }
    }

    #[test]
    fn a_host_that_doesnt_answer_says_nothing_about_the_sign_in() {
        for state in ["timeout", "error"] {
            let account = Account {
                state: state.to_string(),
                error: "dial tcp: connection refused".to_string(),
                ..Account::default()
            };
            assert_eq!(sign_in(&account), None);
        }
    }
}
