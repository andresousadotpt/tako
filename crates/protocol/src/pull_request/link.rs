use std::fmt;

use serde::{Deserialize, Serialize};

use crate::git_host::HostType;

const MERGE_REQUEST: &str = "/-/merge_requests/";
const PULL: &str = "/pull/";
const GITHUB_PATH_PARTS: usize = 2;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PullRequestLink {
    pub host_type: HostType,
    pub host: String,
    pub project: String,
    pub number: u64,
}

impl PullRequestLink {
    pub fn parse(text: &str) -> Option<PullRequestLink> {
        let (host, path) = text.trim().strip_prefix("https://")?.split_once('/')?;
        let (host_type, project, rest) = match path.split_once(MERGE_REQUEST) {
            Some((project, rest)) => (HostType::Gitlab, project, rest),
            None => {
                let (project, rest) = path.split_once(PULL)?;
                (HostType::Github, project, rest)
            }
        };
        let number = rest.split(['/', '?', '#']).next()?;
        let link = PullRequestLink {
            host_type,
            host: host.to_lowercase(),
            project: project.to_string(),
            number: parse_number(number)?,
        };
        link.is_readable().then_some(link)
    }

    fn is_readable(&self) -> bool {
        let parts = self.project.split('/').count();
        let has_a_repo = match self.host_type {
            HostType::Github => parts == GITHUB_PATH_PARTS,
            HostType::Gitlab | HostType::Other => parts >= GITHUB_PATH_PARTS,
        };
        has_a_repo && is_host(&self.host) && self.project.split('/').all(is_safe_path_part)
    }

    pub fn repo_name(&self) -> &str {
        self.project
            .rsplit_once('/')
            .map_or(&self.project, |(_, name)| name)
    }
}

impl fmt::Display for PullRequestLink {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let PullRequestLink {
            host_type,
            host,
            project,
            number,
        } = self;
        let between = match host_type {
            HostType::Github | HostType::Other => PULL,
            HostType::Gitlab => MERGE_REQUEST,
        };
        write!(formatter, "https://{host}/{project}{between}{number}")
    }
}

fn parse_number(text: &str) -> Option<u64> {
    let is_number = !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit());
    is_number.then(|| text.parse().ok()).flatten()
}

fn is_host(host: &str) -> bool {
    let (name, port) = host
        .split_once(':')
        .map_or((host, None), |(name, port)| (name, Some(port)));
    let is_name = name.starts_with(|first: char| first.is_ascii_alphanumeric())
        && name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"-.".contains(&byte));
    is_name && port.is_none_or(|port| port.parse::<u16>().is_ok())
}

pub fn is_safe_path_part(part: &str) -> bool {
    let is_safe_byte = |byte: u8| byte.is_ascii_alphanumeric() || b"-_.".contains(&byte);
    !part.is_empty() && part != "." && part != ".." && part.bytes().all(is_safe_byte)
}

#[cfg(test)]
mod tests {
    use super::*;

    const GITHUB: &str = "https://github.com/acme/sync-service/pull/88";
    const GITLAB: &str = "https://gitlab.com/acme/apps/web/-/merge_requests/431";

    fn shown(text: &str) -> Option<String> {
        PullRequestLink::parse(text).map(|link| link.to_string())
    }

    #[test]
    fn reads_a_link_of_each_host() {
        let github = PullRequestLink::parse(GITHUB).unwrap();
        assert_eq!(github.host_type, HostType::Github);
        assert_eq!(github.project, "acme/sync-service");
        assert_eq!(github.repo_name(), "sync-service");
        assert_eq!(github.number, 88);
        let gitlab = PullRequestLink::parse(GITLAB).unwrap();
        assert_eq!(gitlab.host_type, HostType::Gitlab);
        assert_eq!(gitlab.project, "acme/apps/web");
        assert_eq!(gitlab.repo_name(), "web");
    }

    #[test]
    fn leaves_out_what_comes_after_the_number() {
        for rest in [
            "",
            "/",
            "/files",
            "/commits/4e1c9a7",
            "?w=1",
            "#discussion_r1",
        ] {
            assert_eq!(
                shown(&format!(" {GITHUB}{rest}\n")).as_deref(),
                Some(GITHUB)
            );
        }
        for rest in ["/diffs", "/diffs?commit_id=4e1c9a7", "#note_7"] {
            assert_eq!(shown(&format!("{GITLAB}{rest}")).as_deref(), Some(GITLAB));
        }
    }

    #[test]
    fn reads_a_link_of_your_own_server() {
        let own = "https://git.example.com:8443/acme/api/pull/3";
        assert_eq!(shown(own).as_deref(), Some(own));
    }

    #[test]
    fn a_link_to_something_else_is_no_pull_request() {
        for link in [
            "https://github.com/acme/api/issues/212",
            "https://github.com/acme/api/pull/new",
            "https://github.com/acme/api/pull/+7",
            "https://github.com/acme/api/pull/",
            "http://github.com/acme/api/pull/212",
            "https://github.com/../user/pull/212",
            "https://github.com/acme/pull/212",
            "https://github.com/acme/api/web/pull/212",
            "https://you@github.com/acme/api/pull/212",
            "https://--config/acme/api/pull/212",
            "https://github.com:x/acme/api/pull/212",
            "read https://github.com/acme/api/pull/212",
        ] {
            assert_eq!(shown(link), None, "{link}");
        }
    }
}
