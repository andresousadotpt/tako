mod cli;
mod github;
mod gitlab;
pub mod repo_host;
mod response;
mod text;

use std::fmt;

use tako_protocol::git_host::HostType;
use tako_protocol::pull_request::PullRequestEnd;

pub use cli::{CliSetup, HostError};
pub use text::HostText;

use self::cli::HostCli;
use self::github::Github;
use self::gitlab::Gitlab;

pub trait GitHost {
    fn sign_in(&self, host: &str) -> Result<SignIn, HostError>;
    fn open(&self, request: &NewPullRequest) -> Result<PullRequest, HostError>;
    fn find(&self, repo: &HostRepo, head: &HeadBranch) -> Result<Option<PullRequest>, HostError>;
    fn read(&self, pull_request: &PullRequestId, etag: Option<&str>) -> Result<Polled, HostError>;
    fn set_body(&self, pull_request: &PullRequestId, body: &str) -> Result<(), HostError>;
    fn comments(&self, pull_request: &PullRequestId) -> Result<Vec<ReviewComment>, HostError>;
    fn checks(&self, pull_request: &PullRequestId) -> Result<Vec<Check>, HostError>;
    fn issues(&self, repo: &HostRepo, query: &IssueQuery) -> Result<Vec<Issue>, HostError>;
    fn issue(&self, repo: &HostRepo, number: u64) -> Result<Issue, HostError>;
}

pub fn driver(host_type: HostType, setup: CliSetup) -> Option<Box<dyn GitHost + Send + Sync>> {
    match host_type {
        HostType::Github => Some(Box::new(Github::new(setup))),
        HostType::Gitlab => Some(Box::new(Gitlab::new(setup))),
        HostType::Other => None,
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SignIn {
    SignedOut,
    SignedIn {
        account: Option<String>,
        plain_text_token: bool,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostRepo {
    pub host: String,
    pub path: String,
}

impl HostRepo {
    pub fn new(host: &str, path: &str) -> Option<HostRepo> {
        let is_repo = !host.is_empty()
            && path.split('/').count() >= 2
            && path.split('/').all(is_safe_path_part);
        is_repo.then(|| HostRepo {
            host: host.to_lowercase(),
            path: path.to_string(),
        })
    }

    fn is_at(&self, path: &str) -> bool {
        self.path.eq_ignore_ascii_case(path)
    }

    fn is_same(&self, other: &HostRepo) -> bool {
        self.host == other.host && self.is_at(&other.path)
    }
}

impl fmt::Display for HostRepo {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}/{}", self.host, self.path)
    }
}

fn is_safe_path_part(part: &str) -> bool {
    let is_safe_byte = |byte: u8| byte.is_ascii_alphanumeric() || b"-_.".contains(&byte);
    !part.is_empty() && part != "." && part != ".." && part.bytes().all(is_safe_byte)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PullRequestId {
    pub repo: HostRepo,
    pub number: u64,
}

impl PullRequestId {
    pub fn from_url(url: &str) -> Option<PullRequestId> {
        let (host, path) = url.strip_prefix("https://")?.split_once('/')?;
        let (repo, number) = path
            .split_once("/-/merge_requests/")
            .or_else(|| path.split_once("/pull/"))?;
        Some(PullRequestId {
            repo: HostRepo::new(host, repo)?,
            number: number.trim_end_matches('/').parse().ok()?,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HeadBranch {
    pub repo: HostRepo,
    pub branch: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewPullRequest {
    pub repo: HostRepo,
    pub base: String,
    pub head: HeadBranch,
    pub commit: String,
    pub title: String,
    pub body: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PullRequest {
    pub id: PullRequestId,
    pub url: String,
    pub title: String,
    pub body: HostText,
    pub state: PullRequestState,
    pub ended_at: Option<String>,
    pub draft: bool,
    pub base: String,
    pub branch: String,
    pub commit: String,
}

impl PullRequest {
    pub fn how_it_ended(&self) -> Option<PullRequestEnd> {
        match self.state {
            PullRequestState::Open => None,
            PullRequestState::Merged => Some(PullRequestEnd::Merged),
            PullRequestState::Closed => Some(PullRequestEnd::Closed),
        }
    }

    fn just_opened(cli: &HostCli, request: &NewPullRequest, printed: &str) -> Option<PullRequest> {
        let (id, url) = printed
            .lines()
            .rev()
            .map(str::trim)
            .find_map(|line| Some((PullRequestId::from_url(line)?, line)))?;
        Some(PullRequest {
            id,
            url: cli.redact(url),
            title: cli.redact(&request.title),
            body: cli.text(&request.body),
            state: PullRequestState::Open,
            ended_at: None,
            draft: false,
            base: request.base.clone(),
            branch: request.head.branch.clone(),
            commit: request.commit.clone(),
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PullRequestState {
    Open,
    Merged,
    Closed,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Polled {
    NotModified,
    Read {
        pull_request: Box<PullRequest>,
        etag: Option<String>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReviewComment {
    pub author: Option<String>,
    pub body: String,
    pub created_at: String,
    pub url: Option<String>,
    pub place: Option<CommentPlace>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommentPlace {
    pub path: String,
    pub line: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Check {
    pub name: String,
    pub state: CheckState,
    pub url: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CheckState {
    Passed,
    Failed,
    Pending,
    Skipped,
    Canceled,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IssueQuery {
    pub state: Option<IssueState>,
    pub search: Option<String>,
    pub limit: u8,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IssueState {
    Open,
    Closed,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Issue {
    pub number: u64,
    pub title: String,
    pub body: String,
    pub state: IssueState,
    pub author: Option<String>,
    pub labels: Vec<String>,
    pub url: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn id(url: &str) -> Option<(String, String, u64)> {
        PullRequestId::from_url(url).map(|id| (id.repo.host, id.repo.path, id.number))
    }

    #[test]
    fn reads_the_repo_and_the_number_from_a_url() {
        let expected =
            |host: &str, path: &str, number| Some((host.to_string(), path.to_string(), number));
        assert_eq!(
            id("https://github.com/acme/api/pull/212"),
            expected("github.com", "acme/api", 212)
        );
        assert_eq!(
            id("https://gitlab.com/acme/apps/web/-/merge_requests/431"),
            expected("gitlab.com", "acme/apps/web", 431)
        );
    }

    #[test]
    fn a_url_of_something_else_is_no_pull_request() {
        assert_eq!(id("https://github.com/acme/api/issues/212"), None);
        assert_eq!(id("https://github.com/acme/api/pull/new"), None);
        assert_eq!(id("http://github.com/acme/api/pull/212"), None);
        assert_eq!(id("https://github.com/../user/pull/212"), None);
    }

    #[test]
    fn a_repo_path_cant_leave_its_place_in_an_api_call() {
        for path in [
            "acme",
            "acme/..",
            "acme//api",
            "acme/a?b",
            "{owner}/api",
            "",
        ] {
            assert_eq!(HostRepo::new("github.com", path), None, "{path}");
        }
        assert!(HostRepo::new("GitHub.com", "Acme/my.api_2-x").is_some());
    }

    #[test]
    fn something_else_has_no_driver() {
        let setup = CliSetup::new("/no/such/cli".into());
        assert!(driver(HostType::Other, setup).is_none());
    }
}
