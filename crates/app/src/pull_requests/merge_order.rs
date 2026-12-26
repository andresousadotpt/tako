use std::path::PathBuf;

use tako_protocol::pull_request::OpenedPullRequest;
use tako_protocol::session::SessionInfo;
use tako_protocol::storage::RepoId;

use crate::pull_requests::flow::PushFlow;
use crate::pull_requests::has_prs_to_open;

pub mod card;
mod moves;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Chip {
    pub repo: RepoId,
    pub worktree: PathBuf,
    pub opened: Option<Opened>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Opened {
    pub number: u64,
    pub url: String,
}

impl Opened {
    fn of(opened: &OpenedPullRequest) -> Opened {
        Opened {
            number: opened.number,
            url: opened.url.clone(),
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MergeOrder {
    pub chips: Vec<Chip>,
    pub reason: Option<String>,
    pub can_move: bool,
}

impl MergeOrder {
    pub fn of(flow: &PushFlow, info: &SessionInfo, no_push_works: bool) -> MergeOrder {
        let chips = chips(flow, info);
        let draft = flow.draft().filter(|_| !chips.is_empty());
        MergeOrder {
            can_move: !chips.is_empty() && !no_push_works && !flow.is_busy(),
            chips,
            reason: draft.and_then(|draft| draft.order_reason),
        }
    }
}

fn chips(flow: &PushFlow, info: &SessionInfo) -> Vec<Chip> {
    let (Some(latest), Some(draft)) = (flow.latest(), flow.draft()) else {
        return Vec::new();
    };
    let has_opened = !latest.pull_requests.is_empty();
    if !has_opened && !has_prs_to_open(flow, info) {
        return Vec::new();
    }
    let chips: Vec<Chip> = draft
        .repos
        .iter()
        .map(|repo| (repo, latest.pull_request_of(&repo.worktree)))
        .filter(|(repo, opened)| repo.included || opened.is_some())
        .map(|(repo, opened)| Chip {
            repo: repo.repo.clone(),
            worktree: repo.worktree.clone(),
            opened: opened.map(Opened::of),
        })
        .collect();
    if chips.len() < 2 { Vec::new() } else { chips }
}
