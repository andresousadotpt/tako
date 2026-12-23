use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use futures::lock::Mutex;
use gpui::Task;
use tako_protocol::git_host::{HostNotReadyData, NotReadyReason};
use tako_protocol::pull_request::{
    CantOpenData, CantOpenReason, Draft, DraftChange, DraftRepo, FailedStep, FailedStepReason,
    PossibleSecret, PullRequests, SendStep,
};
use tako_protocol::{CallError, RpcError, code};

#[derive(Default)]
pub struct PushFlow {
    latest: Option<PullRequests>,
    heard: u64,
    typed: Typed,
    looked_at: Option<Draft>,
    approved: Option<Approved>,
    refusal: Option<Refusal>,
    is_failure_put_away: bool,
    is_busy: bool,
    error: Option<String>,
    edit_turn: Arc<Mutex<()>>,
    sending_soon: Option<Task<()>>,
}

struct Approved {
    draft: Draft,
    committed_by_tako: BTreeSet<PathBuf>,
}

#[derive(Default)]
struct Typed {
    summary: Option<String>,
    titles: BTreeMap<PathBuf, String>,
    included: BTreeMap<PathBuf, bool>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refusal {
    CliMissing(HostNotReadyData),
    SignedOut(HostNotReadyData),
    Secrets(Secrets),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Secrets {
    pub shown: Vec<PossibleSecret>,
    pub more: u32,
}

impl Secrets {
    pub fn count(&self) -> usize {
        self.shown.len() + self.more as usize
    }

    pub fn ids(&self) -> Vec<String> {
        self.shown.iter().map(|secret| secret.id.clone()).collect()
    }
}

impl Typed {
    fn next(&self, draft: &Draft) -> Option<DraftChange> {
        if let Some(text) = &self.summary {
            return Some(DraftChange::Summary { text: text.clone() });
        }
        let is_listed = |worktree: &Path| draft.repos.iter().any(|repo| repo.worktree == worktree);
        let mut titles = self.titles.iter().filter(|(place, _)| is_listed(place));
        if let Some((worktree, title)) = titles.next() {
            return Some(DraftChange::Title {
                worktree: worktree.clone(),
                title: title.clone(),
            });
        }
        let mut included = self.included.iter().filter(|(place, _)| is_listed(place));
        let (worktree, included) = included.next()?;
        Some(DraftChange::Include {
            worktree: worktree.clone(),
            included: *included,
        })
    }

    fn is_sent(&mut self, change: &DraftChange) {
        match change {
            DraftChange::Summary { text } => {
                self.summary = self.summary.take().filter(|typed| typed != text);
            }
            DraftChange::Title { worktree, title } => {
                if self.titles.get(worktree) == Some(title) {
                    self.titles.remove(worktree);
                }
            }
            DraftChange::Include { worktree, included } => {
                if self.included.get(worktree) == Some(included) {
                    self.included.remove(worktree);
                }
            }
            DraftChange::Order { .. } => {}
        }
    }
}

impl Approved {
    fn follow_takos_commits(&mut self, state: &PullRequests) {
        let has_committed = |worktree: &Path| {
            let mut progress = state.progress.iter();
            progress.any(|repo| repo.worktree == worktree && repo.done.is_some())
        };
        for approved in &mut self.draft.repos {
            let Some(now) = repo_in(&state.draft, approved) else {
                continue;
            };
            if has_committed(&approved.worktree)
                && self.committed_by_tako.insert(approved.worktree.clone())
                && now.files_to_commit.is_empty()
            {
                approved.worktree_revision = now.worktree_revision;
            }
        }
    }
}

impl PushFlow {
    pub fn latest(&self) -> Option<&PullRequests> {
        self.latest.as_ref()
    }

    pub fn draft(&self) -> Option<Draft> {
        let mut draft = self.latest.as_ref()?.draft.clone();
        if let Some(summary) = &self.typed.summary {
            draft.summary.clone_from(summary);
        }
        for repo in &mut draft.repos {
            if let Some(title) = self.typed.titles.get(&repo.worktree) {
                repo.title.clone_from(title);
            }
            if let Some(included) = self.typed.included.get(&repo.worktree) {
                repo.included = *included;
            }
        }
        Some(draft)
    }

    pub fn is_sending(&self) -> bool {
        self.latest.as_ref().is_some_and(|latest| latest.sending)
    }

    pub fn is_busy(&self) -> bool {
        self.is_busy || self.is_sending()
    }

    pub fn looked_at(&self) -> Option<&Draft> {
        self.looked_at.as_ref()
    }

    pub fn refusal(&self) -> Option<&Refusal> {
        self.refusal.as_ref()
    }

    pub fn failure(&self) -> Option<(&DraftRepo, &FailedStep)> {
        if self.is_sending() || self.is_failure_put_away {
            return None;
        }
        let repos = &self.latest.as_ref()?.draft.repos;
        repos
            .iter()
            .find_map(|repo| Some((repo, repo.failed.as_ref()?)))
    }

    pub fn trouble(&self) -> Option<&str> {
        self.error.as_deref().or_else(|| {
            let (_, failed) = self.failure()?;
            has_no_card(failed).then(|| failed.output.trim())
        })
    }

    pub fn every_repo_has_its_pull_request(&self) -> bool {
        let Some(latest) = &self.latest else {
            return false;
        };
        let has_one = |repo: &DraftRepo| {
            let mut opened = latest.pull_requests.iter();
            opened.any(|opened| opened.worktree == repo.worktree)
        };
        latest
            .draft
            .repos
            .iter()
            .filter(|r| r.included)
            .all(has_one)
            && !latest.pull_requests.is_empty()
    }

    pub fn heard(&self) -> u64 {
        self.heard
    }

    pub fn hear(&mut self, state: PullRequests) {
        self.heard += 1;
        self.take(state);
    }

    pub fn take_answer(&mut self, state: PullRequests, heard_before: u64) {
        let known = self.latest.as_ref();
        let is_newer = known.is_none_or(|known| state.draft.revision > known.draft.revision);
        if is_newer || self.heard == heard_before {
            self.take(state);
        }
    }

    fn take(&mut self, state: PullRequests) {
        let known = self.latest.as_ref().map(|known| known.draft.revision);
        if known.is_some_and(|known| state.draft.revision < known) {
            return;
        }
        let is_from_the_run = self.is_sending() || state.sending;
        if let Some(approved) = self.approved.as_mut().filter(|_| is_from_the_run) {
            approved.follow_takos_commits(&state);
        }
        if state.sending {
            self.looked_at = None;
            self.refusal = None;
            self.is_failure_put_away = false;
            self.is_busy = false;
            self.error = None;
        }
        self.latest = Some(state);
    }

    pub fn type_summary(&mut self, text: String) {
        self.error = None;
        self.typed.summary = Some(text);
    }

    pub fn type_title(&mut self, worktree: PathBuf, title: String) {
        self.error = None;
        self.typed.titles.insert(worktree, title);
    }

    pub fn include(&mut self, worktree: PathBuf, included: bool) {
        self.error = None;
        self.typed.included.insert(worktree, included);
    }

    pub fn edit_turn(&self) -> Arc<Mutex<()>> {
        Arc::clone(&self.edit_turn)
    }

    pub fn send_soon(&mut self, sending: Task<()>) {
        self.sending_soon = Some(sending);
    }

    pub fn next_edit(&self) -> Option<DraftChange> {
        self.typed.next(&self.latest.as_ref()?.draft)
    }

    pub fn edit_is_sent(&mut self, change: &DraftChange) {
        self.typed.is_sent(change);
    }

    pub fn start(&mut self) -> bool {
        if self.is_busy() {
            return false;
        }
        self.is_busy = true;
        self.error = None;
        true
    }

    pub fn review(&mut self) {
        self.is_busy = false;
        self.refusal = None;
        self.is_failure_put_away = false;
        self.looked_at = self.latest.as_ref().map(|latest| latest.draft.clone());
    }

    pub fn look_at_the_changes(&mut self) {
        if self.looked_at.is_some() {
            self.looked_at = self.latest.as_ref().map(|latest| latest.draft.clone());
        }
    }

    pub fn cancel(&mut self) {
        self.looked_at = None;
        self.refusal = None;
        self.error = None;
        self.is_failure_put_away = true;
    }

    pub fn is_still(&self, shown: &Draft) -> bool {
        let latest = self.latest.as_ref().map(|latest| &latest.draft);
        latest.is_some_and(|latest| {
            shown.summary == latest.summary
                && sent_titles(shown) == sent_titles(latest)
                && first_changed(shown, latest).is_none()
        })
    }

    pub fn has_the_revision_of(&self, shown: &Draft) -> bool {
        let latest = self.latest.as_ref().map(|latest| latest.draft.revision);
        latest == Some(shown.revision)
    }

    pub fn approve(&mut self, shown: Draft) {
        self.approved = Some(Approved {
            draft: shown,
            committed_by_tako: BTreeSet::new(),
        });
    }

    pub fn forget_the_approval(&mut self) {
        self.approved = None;
    }

    pub fn can_go_on(&self) -> bool {
        let Some(latest) = &self.latest else {
            return false;
        };
        let included = || latest.draft.repos.iter().filter(|repo| repo.included);
        match &self.approved {
            Some(approved) => included().all(|repo| is_what_you_approved(repo, &approved.draft)),
            None => included().all(|repo| repo.is_pushed),
        }
    }

    pub fn opened(&mut self, state: PullRequests, heard_before: u64) {
        self.is_busy = false;
        self.looked_at = None;
        self.refusal = None;
        self.is_failure_put_away = false;
        self.take_answer(state, heard_before);
    }

    pub fn stop(&mut self) {
        self.is_busy = false;
    }

    pub fn fail(&mut self, error: String) {
        self.is_busy = false;
        self.error = Some(error);
    }

    pub fn refuse(&mut self, error: &CallError) {
        self.is_busy = false;
        self.refusal = None;
        let CallError::Rpc(refused) = error else {
            self.error = Some(error.to_string());
            return;
        };
        match Refusal::of(refused) {
            Some(refusal) => {
                self.looked_at = None;
                self.refusal = Some(refusal);
            }
            None if shows_in_the_review_card(refused) => {
                let latest = self.latest.as_ref().map(|latest| latest.draft.clone());
                self.looked_at = self.looked_at.take().or(latest);
            }
            None => self.error = Some(error.to_string()),
        }
    }

    pub fn reconnect(&mut self) {
        let typed = std::mem::take(&mut self.typed);
        *self = PushFlow {
            typed,
            ..PushFlow::default()
        };
    }
}

pub fn has_no_card(failed: &FailedStep) -> bool {
    failed.step == SendStep::Push && failed.reason == FailedStepReason::Command
}

pub fn first_changed<'a>(shown: &Draft, latest: &'a Draft) -> Option<&'a DraftRepo> {
    included(latest).find(|now| {
        repo_in(shown, now).is_none_or(|before| {
            before.worktree_revision != now.worktree_revision || !goes_to_the_same(before, now)
        })
    })
}

fn is_what_you_approved(now: &DraftRepo, approved: &Draft) -> bool {
    repo_in(approved, now).is_some_and(|before| {
        before.included
            && goes_to_the_same(before, now)
            && before.worktree_revision == now.worktree_revision
    })
}

fn included(draft: &Draft) -> impl Iterator<Item = &DraftRepo> {
    draft.repos.iter().filter(|repo| repo.included)
}

fn sent_titles(draft: &Draft) -> Vec<(&Path, Vec<&str>)> {
    included(draft)
        .map(|repo| (repo.worktree.as_path(), words_of(&repo.title)))
        .collect()
}

fn words_of(title: &str) -> Vec<&str> {
    title.split_whitespace().collect()
}

fn repo_in<'a>(draft: &'a Draft, wanted: &DraftRepo) -> Option<&'a DraftRepo> {
    draft
        .repos
        .iter()
        .find(|repo| repo.worktree == wanted.worktree)
}

fn goes_to_the_same(before: &DraftRepo, now: &DraftRepo) -> bool {
    before.branch == now.branch
        && before.push_to == now.push_to
        && before.lfs_server == now.lfs_server
        && before.host == now.host
        && before.project == now.project
        && before.base == now.base
}

fn shows_in_the_review_card(refused: &RpcError) -> bool {
    refused.code == code::CANT_OPEN || *refused == RpcError::system_protection_is_off_for_pushes()
}

impl Refusal {
    fn of(error: &RpcError) -> Option<Refusal> {
        match error.code {
            code::HOST_NOT_READY => {
                let data = error.data_as::<HostNotReadyData>()?;
                let has_a_cli = data.host_type.is_some_and(|host| host.cli().is_some());
                match data.reason {
                    NotReadyReason::CliMissing if has_a_cli => Some(Refusal::CliMissing(data)),
                    NotReadyReason::SignedOut if data.sign_in_command().is_some() => {
                        Some(Refusal::SignedOut(data))
                    }
                    _ => None,
                }
            }
            code::CANT_OPEN => {
                let data = error.data_as::<CantOpenData>()?;
                (data.reason == CantOpenReason::Secret && !data.secrets.is_empty()).then_some(
                    Refusal::Secrets(Secrets {
                        shown: data.secrets,
                        more: data.more_secrets,
                    }),
                )
            }
            _ => None,
        }
    }
}
