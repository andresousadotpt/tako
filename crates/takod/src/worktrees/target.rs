use std::path::{Path, PathBuf};

use tako_protocol::arm::ArmId;
use tako_protocol::storage::RepoId;
use tako_protocol::types::SessionId;
use tako_protocol::worktree::Since;

use super::file_diff::NewSide;
use super::merged::{self, CommittedWork};
use crate::daemon::Daemon;
use crate::sessions::file::{ArmRecord, FirstWrite, SessionFile};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Target {
    pub worktree: PathBuf,
    pub session: SessionId,
    pub repo: RepoId,
    pub arms: Vec<ArmId>,
    pub branch: String,
    pub base: String,
    pub base_branch: Option<String>,
    pub merged: Option<CommittedWork>,
    pub pull_request: Option<PullRequestWork>,
    pub since: Option<Since>,
    pub redo: Option<ToRedo>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToRedo {
    pub after: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PullRequestWork {
    pub work: CommittedWork,
    pub title: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ShownFolder {
    pub session: SessionId,
    pub folder: PathBuf,
}

impl Target {
    pub fn shown(&self) -> ShownFolder {
        ShownFolder {
            session: self.session.clone(),
            folder: self.worktree.clone(),
        }
    }

    pub fn is_plain(&self) -> bool {
        self.since.is_some()
    }

    pub fn text_folder(&self) -> &Path {
        self.committed()
            .map_or(&self.worktree, |committed| &committed.folder)
    }

    fn committed(&self) -> Option<&CommittedWork> {
        let of_a_pull_request = self.pull_request.as_ref().map(|theirs| &theirs.work);
        self.merged.as_ref().or(of_a_pull_request)
    }

    pub fn new_side(&self) -> NewSide<'_> {
        self.committed().map_or(NewSide::OnDisk, |committed| {
            NewSide::InCommit(&committed.commit)
        })
    }

    pub fn merged_story(&self, home: &Path) -> Option<PathBuf> {
        let arm = self.arms.first()?;
        Some(merged::story_path(home, &self.session, arm))
    }
}

pub fn targets(file: &SessionFile) -> Vec<Target> {
    let mut targets: Vec<Target> = Vec::new();
    for record in &file.arms {
        let Some(worktree) = record.worktree() else {
            continue;
        };
        let shared = targets
            .iter_mut()
            .find(|target| target.worktree == worktree.worktree);
        match shared {
            Some(target) => target.arms.push(record.arm.clone()),
            None => targets.push(Target {
                worktree: worktree.worktree.clone(),
                session: file.session.clone(),
                repo: record.repo.clone(),
                arms: vec![record.arm.clone()],
                branch: worktree.branch.clone(),
                base: worktree.base.clone(),
                base_branch: worktree.base_branch.clone(),
                merged: merged_work(file, record),
                pull_request: None,
                since: None,
                redo: None,
            }),
        }
    }
    targets
}

pub fn everything_shown(file: &SessionFile) -> Vec<Target> {
    let mut targets = worktrees_and_plain_folders(file);
    targets.extend(pull_request(file));
    targets
}

pub fn worktrees_and_plain_folders(file: &SessionFile) -> Vec<Target> {
    let mut targets = targets(file);
    let first_writes = file.first_writes.iter();
    targets.extend(first_writes.filter_map(|first| plain_folder(file, first)));
    targets
}

fn plain_folder(file: &SessionFile, first: &FirstWrite) -> Option<Target> {
    let in_it = || {
        let arms = file.arms.iter();
        arms.filter(|record| record.your_folder() == Some(first.folder.as_path()))
    };
    let its_repo = file.newest_repo_of(&first.folder);
    let repo = in_it().next().map(|record| &record.repo).or(its_repo)?;
    Some(Target {
        worktree: first.folder.clone(),
        session: file.session.clone(),
        repo: repo.clone(),
        arms: in_it().map(|record| record.arm.clone()).collect(),
        branch: String::new(),
        base: first.commit.clone(),
        base_branch: None,
        merged: None,
        pull_request: None,
        since: Some(Since {
            arm: first.arm.clone(),
            at: first.at.clone(),
            started_again: first.started_again,
        }),
        redo: first.undone.as_ref().map(|undone| ToRedo {
            after: undone.after.clone(),
        }),
    })
}

pub fn pull_request(file: &SessionFile) -> Option<Target> {
    let theirs = file.pull_request.as_ref()?;
    let place = theirs.place.as_ref()?;
    let read = theirs.done()?;
    let shown = &theirs.commits.as_ref()?.shown;
    Some(Target {
        worktree: read.worktree.clone(),
        session: file.session.clone(),
        repo: place.repo.clone(),
        arms: Vec::new(),
        branch: read.branch.clone(),
        base: shown.base.clone(),
        base_branch: Some(read.base.clone()),
        merged: None,
        pull_request: Some(PullRequestWork {
            work: CommittedWork {
                folder: place.folder.clone(),
                commit: shown.head.clone(),
            },
            title: read.title.clone(),
        }),
        since: None,
        redo: None,
    })
}

fn merged_work(file: &SessionFile, record: &ArmRecord) -> Option<CommittedWork> {
    Some(CommittedWork {
        commit: record.merged_at.clone()?,
        folder: file.folder_of(&record.repo)?.to_path_buf(),
    })
}

pub fn target_of_worktree(daemon: &Daemon, worktree: &Path) -> Option<Target> {
    let file = daemon.session_with_worktree(worktree)?;
    let mut targets = targets(&file).into_iter().chain(pull_request(&file));
    targets.find(|target| target.worktree == worktree)
}

pub fn target_in(file: &SessionFile, folder: &Path) -> Option<Target> {
    everything_shown(file)
        .into_iter()
        .find(|target| target.worktree == folder)
}
