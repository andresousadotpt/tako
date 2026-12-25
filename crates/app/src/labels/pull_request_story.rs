use jiff::Timestamp;
use jiff::tz::TimeZone;
use tako_protocol::git_host::HostType;
use tako_protocol::pull_request::link::PullRequestLink;
use tako_protocol::pull_request::story::ReadPullRequest;
use tako_protocol::types::PullRequestsEnded;
use tako_terminal::visible;

use super::{how_long_ago, push};

pub const FROM_ITS_TITLE: &str = "From its title";
pub const ASK_ABOUT_IT: &str = "Ask about this pull request…";
pub const SHOW_THEM: &str = "Show them";
pub const SHOW_THE_NEW_VERSION: &str = "Show the new version";
pub const ITS_COMMITS_CHANGED: &str = "Its commits changed since you opened it.";
pub const RUN_IT_THEN_TRY_AGAIN: &str = "Run this in a terminal, then try again.";
pub const NEEDS_A_FOLDER: &str = "tako needs a folder of this repo to read the pull request.";
pub const CHOOSE_ITS_FOLDER: &str = "Choose its folder…";
pub const CHOOSE: &str = "Choose";
const CANT_GET_ITS_NEW_COMMITS: &str = "tako can't get its new commits";

pub fn read(link: &PullRequestLink) -> String {
    format!("Read pull request #{}", link.number)
}

pub fn in_a_new_session(link: &PullRequestLink) -> String {
    format!("In a new session in {}", link.repo_name())
}

pub fn getting(link: &PullRequestLink) -> String {
    format!("Getting pull request #{}…", link.number)
}

pub fn from_its_host(link: &PullRequestLink) -> String {
    format!("From {}. A large one can take a minute.", link.host)
}

pub fn where_is(link: &PullRequestLink) -> String {
    format!("Where is {}?", link.project)
}

pub fn cant_open(link: &PullRequestLink) -> String {
    format!("tako can't open pull request #{}", link.number)
}

pub fn cant_find_it(host_type: HostType) -> String {
    let host = host_type.shown_name().unwrap_or("The git host");
    format!("{host} can't find it, or your account can't see it.")
}

pub fn has_new_commits(count: u32) -> String {
    format!("It has {}.", push::new_commits(count))
}

pub fn cant_get_the_news(read: &ReadPullRequest) -> String {
    let news = match read.new_commits {
        0 if !read.has_news() => return CANT_GET_ITS_NEW_COMMITS.to_string(),
        0 => "new version".to_string(),
        1 => "new commit".to_string(),
        count => push::new_commits(count),
    };
    format!("tako can't get the {news}")
}

pub fn place(link: &PullRequestLink, read: &ReadPullRequest) -> String {
    let number = format!("{} #{}", link.project, link.number);
    let branches = format!("{} → {}", read.branch, read.base);
    let parts = [Some(number), read.author.clone(), Some(branches)];
    visible(&parts.into_iter().flatten().collect::<Vec<_>>().join(" · "))
}

pub fn how_it_ended(ended: &PullRequestsEnded, now: Timestamp, zone: &TimeZone) -> String {
    let at = ended.at.as_deref().and_then(|at| at.parse().ok());
    let when = at.map(|at| how_long_ago(at, now, zone));
    push::ended(ended.how, when.as_deref())
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use tako_protocol::pull_request::PullRequestEnd;

    use super::*;

    fn link() -> PullRequestLink {
        PullRequestLink::parse("https://github.com/acme/sync-service/pull/88").unwrap()
    }

    fn by(author: Option<&str>) -> ReadPullRequest {
        ReadPullRequest {
            worktree: PathBuf::from("/home/.tako/sessions/sync-service/pull-request"),
            title: "Sync writes now retry with backoff".to_string(),
            author: author.map(str::to_string),
            base: "main".to_string(),
            branch: "fix/re\u{202e}try".to_string(),
            ended: None,
            new_commits: 0,
            commits_replaced: false,
            fetch_failed: None,
        }
    }

    #[test]
    fn the_place_shows_hidden_characters_and_no_empty_author() {
        assert_eq!(
            place(&link(), &by(Some("maya"))),
            "acme/sync-service #88 · maya · fix/re<U+202E>try → main"
        );
        assert_eq!(
            place(&link(), &by(None)),
            "acme/sync-service #88 · fix/re<U+202E>try → main"
        );
    }

    #[test]
    fn one_new_commit_is_one() {
        assert_eq!(has_new_commits(1), "It has 1 new commit.");
        assert_eq!(has_new_commits(2), "It has 2 new commits.");
    }

    #[test]
    fn a_failure_says_what_tako_cant_get() {
        let cant_get = |new_commits| {
            cant_get_the_news(&ReadPullRequest {
                new_commits,
                commits_replaced: new_commits == 0,
                ..by(None)
            })
        };
        assert_eq!(cant_get(0), "tako can't get the new version");
        assert_eq!(cant_get(1), "tako can't get the new commit");
        assert_eq!(cant_get(2), "tako can't get the 2 new commits");
        assert_eq!(cant_get(21), "tako can't get the 21 new commits");
        let not_fetched = ReadPullRequest {
            fetch_failed: Some("Permission denied (publickey).".to_string()),
            ..by(None)
        };
        assert_eq!(
            cant_get_the_news(&not_fetched),
            "tako can't get its new commits"
        );
    }

    #[test]
    fn an_end_says_when_if_the_host_does() {
        let now = "2026-12-22T09:00:00Z".parse().unwrap();
        let ended = |at: Option<&str>| {
            let ended = PullRequestsEnded {
                how: PullRequestEnd::Merged,
                at: at.map(str::to_string),
            };
            how_it_ended(&ended, now, &TimeZone::UTC)
        };
        assert_eq!(ended(Some("2026-12-21T10:00:00Z")), "Merged · yesterday");
        assert_eq!(ended(None), "Merged");
    }
}
