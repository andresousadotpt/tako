use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use tako_protocol::pull_request::link::PullRequestLink;
use tako_protocol::pull_request::story::{PullRequestReading, PullRequestToRead, ReadPullRequest};
use tako_protocol::storage::RepoId;

use crate::git::pull_request::Commits;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PullRequestRecord {
    pub link: PullRequestLink,
    pub reading: PullRequestReading,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub place: Option<Place>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub commits: Option<KnownCommits>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Place {
    pub folder: PathBuf,
    pub repo: RepoId,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct KnownCommits {
    pub shown: Commits,
    pub newest: Commits,
}

impl PullRequestRecord {
    pub fn new(link: PullRequestLink) -> PullRequestRecord {
        PullRequestRecord {
            link,
            reading: PullRequestReading::Loading,
            place: None,
            commits: None,
        }
    }

    pub fn done(&self) -> Option<&ReadPullRequest> {
        match &self.reading {
            PullRequestReading::Done { pull_request } => Some(pull_request),
            _ => None,
        }
    }

    pub fn show_newest(&mut self) {
        if let Some(commits) = &self.commits {
            self.show(commits.newest.clone());
        }
    }

    pub fn show(&mut self, commits: Commits) {
        let Some(known) = &mut self.commits else {
            return;
        };
        known.shown = commits;
        if known.shown == known.newest
            && let PullRequestReading::Done { pull_request } = &mut self.reading
        {
            pull_request.new_commits = 0;
            pull_request.commits_replaced = false;
        }
    }

    pub fn shown(&self) -> PullRequestToRead {
        PullRequestToRead {
            link: self.link.clone(),
            reading: self.reading.clone(),
        }
    }
}
