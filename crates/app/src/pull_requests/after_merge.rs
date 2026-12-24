use std::path::Path;

use tako_protocol::pull_request::{PullRequestEnd, PullRequests};
use tako_protocol::session::{
    ConfirmedWorktree, SessionInfo, UncommittedChangesData, UncommittedWorktree,
};

use crate::delete_session::question::{IGNORED_TOO, Part, Question, RepoFolders, Row, questions};
use crate::labels::home_path;
use crate::pull_requests::flow::PushFlow;
use crate::pull_requests::what_you_can_push;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AfterMerge {
    pub merged: Option<String>,
    pub left: Vec<LeftWorktree>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LeftWorktree {
    Kept(KeptWorktree),
    Asks(AskedWorktree),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeptWorktree {
    pub title: String,
    pub why: String,
    pub path: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AskedWorktree {
    pub title: String,
    pub parts: Vec<AskedPart>,
    pub confirm: &'static str,
    pub discard: ConfirmedWorktree,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AskedPart {
    pub why: String,
    pub rows: Vec<Row>,
}

impl AfterMerge {
    pub fn of(flow: &PushFlow, info: &SessionInfo, home: Option<&Path>) -> AfterMerge {
        let Some(latest) = flow.latest() else {
            return AfterMerge::default();
        };
        let folders = RepoFolders::of(info);
        let is_at_rest = info.arms.iter().all(|arm| !arm.in_turn);
        let nothing_is_new = is_at_rest && what_you_can_push(flow, info).is_none();
        AfterMerge {
            merged: nothing_is_new.then(|| merged_line(latest)).flatten(),
            left: latest
                .left_worktrees
                .iter()
                .filter_map(|work| left(work, &folders, home))
                .collect(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.merged.is_none() && self.left.is_empty()
    }
}

fn merged_line(latest: &PullRequests) -> Option<String> {
    let is_merged = |url: &str| {
        let mut ended = latest.ended.iter();
        ended.any(|ended| ended.url == url && ended.how == PullRequestEnd::Merged)
    };
    let opened = &latest.pull_requests;
    if !opened.iter().all(|opened| is_merged(&opened.url)) {
        return None;
    }
    match opened.len() {
        0 => None,
        1 => Some("The PR is merged.".to_string()),
        2 => Some("Both PRs are merged.".to_string()),
        count => Some(format!("All {count} PRs are merged.")),
    }
}

fn left(
    work: &UncommittedWorktree,
    folders: &RepoFolders,
    home: Option<&Path>,
) -> Option<LeftWorktree> {
    let name = folders.name(&work.repo);
    if work.files.is_empty() && work.submodules.is_empty() {
        return Some(LeftWorktree::Kept(KeptWorktree {
            title: format!("tako kept {name}'s worktree"),
            why: ignored_files(work)?,
            path: home_path(&work.worktree, home),
        }));
    }
    let lost = UncommittedChangesData {
        worktrees: vec![work.clone()],
        gone: Vec::new(),
    };
    let question = questions(lost, folders, home).pop()?;
    let discard = question.confirms.discard.first()?.clone();
    Some(LeftWorktree::Asks(AskedWorktree {
        title: format!("Delete {name}'s worktree?"),
        confirm: question.confirm,
        parts: asked_parts(question),
        discard,
    }))
}

fn asked_parts(question: Question) -> Vec<AskedPart> {
    let last = question.parts.len().saturating_sub(1);
    let parts = question.parts.into_iter().enumerate();
    parts
        .map(|(place, part)| AskedPart {
            why: sentences(place == 0, place == last, &part),
            rows: part.rows,
        })
        .collect()
}

fn sentences(is_first: bool, is_last: bool, part: &Part) -> String {
    let why = if is_first {
        format!("Its PR is merged, but {}", here(&part.why))
    } else {
        part.why.clone()
    };
    let also = part.also.iter().filter(|also| **also != IGNORED_TOO);
    let ignored_too = is_last.then_some(&IGNORED_TOO);
    let all: Vec<&str> = [why.as_str()]
        .into_iter()
        .chain(also.chain(ignored_too).copied())
        .collect();
    all.join(" ")
}

fn here(why: &str) -> String {
    why.replacen(" isn't committed.", " here isn't committed.", 1)
        .replacen(" aren't committed.", " here aren't committed.", 1)
}

fn ignored_files(work: &UncommittedWorktree) -> Option<String> {
    let first = work.ignored.first()?;
    let more = work.ignored.len() - 1 + work.more_ignored as usize;
    Some(match more {
        0 => format!("It holds {first}, a file git ignores. Removing the worktree would lose it."),
        1 => format!(
            "It holds {first} and 1 more file git ignores. Removing the worktree would lose them."
        ),
        _ => format!(
            "It holds {first} and {more} more files git ignores. Removing the worktree would lose them."
        ),
    })
}

#[cfg(test)]
mod tests {
    use tako_protocol::session::SubmoduleCommits;
    use tako_protocol::storage::RepoId;

    use super::*;

    fn work() -> UncommittedWorktree {
        UncommittedWorktree {
            worktree: "/Users/example/.tako/worktrees/sync-service/writer-1".into(),
            repo: RepoId("sync-service".to_string()),
            revision: 7,
            files: Vec::new(),
            more_files: 0,
            added: 6,
            removed: 2,
            ignored: vec![".env".to_string()],
            more_ignored: 0,
            submodules: Vec::new(),
        }
    }

    fn shown(work: &UncommittedWorktree) -> LeftWorktree {
        let home = Some(Path::new("/Users/example"));
        left(work, &RepoFolders::default(), home).unwrap()
    }

    fn asks(work: &UncommittedWorktree) -> AskedWorktree {
        match shown(work) {
            LeftWorktree::Asks(asked) => asked,
            LeftWorktree::Kept(kept) => panic!("{kept:?}"),
        }
    }

    fn whys(asked: &AskedWorktree) -> Vec<&str> {
        asked.parts.iter().map(|part| part.why.as_str()).collect()
    }

    fn one_env_file() -> KeptWorktree {
        KeptWorktree {
            title: "tako kept sync-service's worktree".to_string(),
            why: "It holds .env, a file git ignores. Removing the worktree would lose it."
                .to_string(),
            path: "~/.tako/worktrees/sync-service/writer-1".to_string(),
        }
    }

    #[test]
    fn a_worktree_with_only_ignored_files_is_kept_with_no_question() {
        assert_eq!(shown(&work()), LeftWorktree::Kept(one_env_file()));
        let more = UncommittedWorktree {
            more_ignored: 2,
            ..work()
        };
        let why =
            "It holds .env and 2 more files git ignores. Removing the worktree would lose them.";
        let kept = KeptWorktree {
            why: why.to_string(),
            ..one_env_file()
        };
        assert_eq!(shown(&more), LeftWorktree::Kept(kept));
    }

    #[test]
    fn changes_that_arent_committed_ask() {
        let asked = asks(&UncommittedWorktree {
            files: vec!["src/sync/client.ts".to_string(), "b.ts".to_string()],
            ..work()
        });
        assert_eq!(asked.title, "Delete sync-service's worktree?");
        assert_eq!(asked.confirm, "Delete and lose changes");
        assert_eq!(asked.discard.revision, 7);
        assert_eq!(
            whys(&asked),
            [
                "Its PR is merged, but 2 files here aren't committed. You lose their changes. Files git ignores, like .env, are deleted too."
            ]
        );
    }

    fn with_submodule_commits(work: UncommittedWorktree) -> UncommittedWorktree {
        UncommittedWorktree {
            submodules: vec![SubmoduleCommits {
                path: "vendor/proto".to_string(),
                commits: 2,
            }],
            ..work
        }
    }

    #[test]
    fn submodule_commits_ask_too() {
        let asked = asks(&with_submodule_commits(work()));
        assert_eq!(asked.confirm, "Delete and lose commits");
        assert_eq!(
            whys(&asked),
            [
                "Its PR is merged, but 2 commits in submodules aren't pushed. You lose them. To keep them, push them from each submodule first. Files git ignores, like .env, are deleted too."
            ]
        );
    }

    #[test]
    fn both_at_once_say_the_ignored_files_once() {
        let asked = asks(&with_submodule_commits(UncommittedWorktree {
            files: vec!["b.ts".to_string()],
            ..work()
        }));
        assert_eq!(asked.confirm, "Delete and lose both");
        assert_eq!(
            whys(&asked),
            [
                "Its PR is merged, but 1 file here isn't committed. You lose its changes.",
                "2 commits in submodules aren't pushed. You lose them. To keep them, push them from each submodule first. Files git ignores, like .env, are deleted too.",
            ]
        );
    }
}
