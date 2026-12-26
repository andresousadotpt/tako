use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use futures::lock::Mutex;
use gpui::Task;
use tako_protocol::git_host::{GitHostCheckResult, HostNotReadyData, NotReadyReason};
use tako_protocol::pull_request::{
    CantOpenData, CantOpenReason, Draft, DraftChange, DraftRepo, FailedStep, PossibleSecret,
    PullRequestEnd, PullRequests, RemoteOnNoHost,
};
use tako_protocol::storage::RepoId;
use tako_protocol::worktree::GitFailedData;
use tako_protocol::{CallError, RpcError, code};

use crate::pull_requests::push_kind::{
    PushKind, a_pr_can_change_on_the_host, left_out, repos_to_push,
};
use crate::pull_requests::summary_check::CheckShown;

#[derive(Default)]
pub struct PushFlow {
    latest: Option<PullRequests>,
    heard: u64,
    typed: Typed,
    looked_at: Option<Draft>,
    approved: Option<Draft>,
    plain_text_tokens: Vec<PlainTextToken>,
    refusal: Option<Refusal>,
    was_refused_before_the_card: bool,
    is_failure_put_away: bool,
    is_busy: bool,
    error: Option<String>,
    edit_turn: Arc<Mutex<()>>,
    sending_soon: Option<Task<()>>,
}

#[derive(Default)]
struct Typed {
    summary: Option<String>,
    titles: BTreeMap<PathBuf, String>,
    commit_messages: BTreeMap<PathBuf, String>,
    included: BTreeMap<PathBuf, bool>,
    order: Option<Vec<PathBuf>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlainTextToken {
    pub cli: String,
    pub host: String,
    pub sign_in: String,
}

impl PlainTextToken {
    pub fn of(checked: &GitHostCheckResult) -> Option<PlainTextToken> {
        checked.token_in_plain_text.then(|| PlainTextToken {
            cli: checked.cli.clone(),
            host: checked.host.clone(),
            sign_in: checked.sign_in_command(),
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refusal {
    GitFailed(GitFailedData),
    CliMissing(HostNotReadyData),
    SignedOut(HostNotReadyData),
    CliFailed(HostNotReadyData),
    UnknownHost {
        repo: RepoId,
        host: String,
    },
    NoRemote(RepoId),
    OnNoHost {
        repo: RepoId,
        remote: RemoteOnNoHost,
    },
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
        let mut messages = self.commit_messages.iter();
        if let Some((worktree, text)) = messages.find(|(place, _)| is_listed(place)) {
            return Some(DraftChange::CommitMessage {
                worktree: worktree.clone(),
                text: text.clone(),
            });
        }
        if let Some(worktrees) = &self.order {
            return Some(DraftChange::Order {
                worktrees: worktrees.clone(),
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
            DraftChange::CommitMessage { worktree, text } => {
                if self.commit_messages.get(worktree) == Some(text) {
                    self.commit_messages.remove(worktree);
                }
            }
            DraftChange::Include { worktree, included } => {
                if self.included.get(worktree) == Some(included) {
                    self.included.remove(worktree);
                }
            }
            DraftChange::Order { worktrees } => {
                self.order = self.order.take().filter(|order| order != worktrees);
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
            if let Some(text) = self.typed.commit_messages.get(&repo.worktree) {
                repo.commit_message.clone_from(text);
            }
            if let Some(included) = self.typed.included.get(&repo.worktree) {
                repo.included = *included;
            }
        }
        if let Some(order) = &self.typed.order {
            draft.repos.sort_by_key(|repo| place_in(order, repo));
            draft.order_reason = None;
        }
        Some(draft)
    }

    pub fn check(&self) -> Option<CheckShown> {
        let summary = self.draft()?.summary;
        CheckShown::of(&self.latest.as_ref()?.check, &summary)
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
        let mut included = repos.iter().filter(|repo| repo.included);
        included.find_map(|repo| Some((repo, repo.failed.as_ref()?)))
    }

    pub fn trouble(&self) -> Option<&str> {
        self.error.as_deref()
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
            follow_takos_commits(approved, &state.draft);
        }
        if self
            .latest
            .as_ref()
            .is_some_and(|known| has_a_new_failure(known, &state))
        {
            self.is_failure_put_away = false;
        }
        if state.sending {
            self.looked_at = None;
            self.plain_text_tokens.clear();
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

    pub fn type_a_commit_message(&mut self, worktree: PathBuf, text: String) {
        self.error = None;
        self.typed.commit_messages.insert(worktree, text);
    }

    pub fn include(&mut self, worktree: PathBuf, included: bool) {
        self.error = None;
        self.typed.included.insert(worktree, included);
    }

    pub fn merge_in_this_order(&mut self, moved: Vec<PathBuf>) {
        let Some(draft) = self.draft() else {
            return;
        };
        self.error = None;
        let mut in_your_order = moved.iter();
        let order = draft.repos.iter().map(|repo| {
            let next = moved
                .contains(&repo.worktree)
                .then(|| in_your_order.next())
                .flatten();
            next.unwrap_or(&repo.worktree).clone()
        });
        self.typed.order = Some(order.collect());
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
        let latest = self.latest.as_ref().map(|latest| latest.draft.clone());
        self.looked_at = match (self.looked_at.take(), latest) {
            (Some(looked_at), Some(latest)) => Some(with_new_hosts(looked_at, &latest)),
            (_, latest) => latest,
        };
    }

    pub fn host_problem(&self) -> Option<Refusal> {
        let draft = self.draft()?;
        let mut to_push = repos_to_push(self.latest.as_ref()?, &draft).into_iter();
        to_push.find_map(|repo| {
            if !repo.has_remote {
                return Some(Refusal::NoRemote(repo.repo.clone()));
            }
            if let Some(remote) = &repo.remote_on_no_host {
                return Some(Refusal::OnNoHost {
                    repo: repo.repo.clone(),
                    remote: remote.clone(),
                });
            }
            let host = repo.host.clone().filter(|_| repo.host_type.is_none())?;
            Some(Refusal::UnknownHost {
                repo: repo.repo.clone(),
                host,
            })
        })
    }

    pub fn one_worktree_per_host(&self) -> Vec<PathBuf> {
        let (Some(latest), Some(draft)) = (&self.latest, self.draft()) else {
            return Vec::new();
        };
        let mut on_each: BTreeMap<&str, &Path> = BTreeMap::new();
        for repo in repos_to_push(latest, &draft) {
            if let Some(host) = &repo.host {
                on_each.entry(host).or_insert(&repo.worktree);
            }
        }
        on_each.into_values().map(Path::to_path_buf).collect()
    }

    pub fn a_pr_can_change_on_the_host(&self) -> bool {
        let draft = self.draft();
        let latest = self.latest.as_ref();
        latest
            .zip(draft)
            .is_some_and(|(latest, draft)| a_pr_can_change_on_the_host(latest, &draft))
    }

    pub fn has_a_usable_remote(&self, worktree: &Path) -> bool {
        let latest = self.latest.as_ref();
        latest.is_some_and(|latest| {
            let mut repos = latest.draft.repos.iter();
            repos.any(|repo| {
                repo.worktree == worktree && repo.has_remote && repo.remote_on_no_host.is_none()
            })
        })
    }

    pub fn plain_text_tokens(&self) -> &[PlainTextToken] {
        &self.plain_text_tokens
    }

    pub fn warn_about(&mut self, tokens: Vec<PlainTextToken>) {
        self.plain_text_tokens.extend(tokens);
    }

    pub fn fail_to_read(&mut self, error: &CallError) {
        match Refusal::before_the_card(error).filter(|_| self.latest.is_some()) {
            Some(refusal) => self.refuse_before_the_card(refusal),
            None => self.fail(error.to_string()),
        }
    }

    pub fn refuse_before_the_card(&mut self, refusal: Refusal) {
        self.is_busy = false;
        self.refusal = Some(refusal);
        self.was_refused_before_the_card = true;
    }

    pub fn leave_out(&mut self, left_out: &RepoId) {
        let draft = self.draft().unwrap_or_default();
        for repo in draft.repos.iter().filter(|repo| repo.repo == *left_out) {
            self.include(repo.worktree.clone(), false);
        }
    }

    pub fn take_back_every_left_out_repo(&mut self) {
        let Some(latest) = &self.latest else {
            return;
        };
        let left_out = left_out(latest, &latest.draft).into_iter();
        let worktrees: Vec<PathBuf> = left_out.map(|repo| repo.worktree.clone()).collect();
        for worktree in worktrees {
            self.include(worktree, true);
        }
    }

    fn leave_out_what_you_took_back(&mut self) {
        let (Some(latest), Some(draft)) = (&self.latest, self.draft()) else {
            return;
        };
        if PushKind::of_the_next(latest, &latest.draft) == PushKind::OpensPrs {
            return;
        }
        let was_taken_back = |repo: &&DraftRepo| {
            (repo.included || repo.added_later) && latest.pull_request_of(&repo.worktree).is_none()
        };
        let taken_back = draft.repos.iter().filter(was_taken_back);
        let worktrees: Vec<PathBuf> = taken_back.map(|repo| repo.worktree.clone()).collect();
        for worktree in worktrees {
            self.include(worktree, false);
        }
    }

    pub fn look_at_the_changes(&mut self) {
        if self.looked_at.is_some() {
            self.looked_at = self.latest.as_ref().map(|latest| latest.draft.clone());
        }
    }

    pub fn cancel(&mut self) {
        self.leave_out_what_you_took_back();
        self.looked_at = None;
        self.plain_text_tokens.clear();
        self.refusal = None;
        self.error = None;
        self.is_failure_put_away = true;
    }

    pub fn is_still(&self, shown: &Draft) -> bool {
        let latest = self.latest.as_ref().map(|latest| &latest.draft);
        latest.is_some_and(|latest| {
            shown.summary == latest.summary
                && words_you_wrote(shown) == words_you_wrote(latest)
                && LookAgain::at(shown, latest).is_none()
        })
    }

    pub fn has_the_revision_of(&self, shown: &Draft) -> bool {
        let latest = self.latest.as_ref().map(|latest| latest.draft.revision);
        latest == Some(shown.revision)
    }

    pub fn approve(&mut self, shown: Draft) {
        self.approved = Some(shown);
    }

    pub fn forget_the_approval(&mut self) {
        self.approved = None;
    }

    pub fn can_go_on(&self) -> bool {
        if self.refusal.is_some() && self.was_refused_before_the_card {
            return false;
        }
        let Some(latest) = &self.latest else {
            return false;
        };
        let included = || latest.draft.repos.iter().filter(|repo| repo.included);
        match &self.approved {
            Some(approved) => included().all(|repo| is_what_you_approved(repo, approved)),
            None => included().all(|repo| repo.is_pushed && !opens_after_the_end(repo)),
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
                self.was_refused_before_the_card = false;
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

fn place_in(order: &[PathBuf], repo: &DraftRepo) -> usize {
    let mut places = order.iter();
    places
        .position(|worktree| *worktree == repo.worktree)
        .unwrap_or(order.len())
}

fn has_a_new_failure(known: &PullRequests, state: &PullRequests) -> bool {
    state.draft.repos.iter().any(|now| {
        now.failed.is_some()
            && repo_in(&known.draft, now).is_some_and(|before| before.failed != now.failed)
    })
}

fn with_new_hosts(mut looked_at: Draft, latest: &Draft) -> Draft {
    for before in &mut looked_at.repos {
        if !before.can_open_a_pull_request()
            && let Some(now) = repo_in(latest, before)
        {
            *before = now.clone();
        }
    }
    looked_at
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LookAgain<'a> {
    Changed(&'a DraftRepo),
    Ended(&'a DraftRepo, PullRequestEnd),
    Reopened(&'a DraftRepo),
}

impl<'a> LookAgain<'a> {
    pub fn at(shown: &Draft, latest: &'a Draft) -> Option<LookAgain<'a>> {
        let changed = included(latest).find(|now| {
            repo_in(shown, now).is_none_or(|before| {
                before.worktree_revision != now.worktree_revision || !goes_to_the_same(before, now)
            })
        });
        let ended_or_reopened = || {
            included(latest)
                .find(|now| repo_in(shown, now).is_some_and(|before| before.ended != now.ended))
                .map(|now| match now.ended {
                    Some(how) => LookAgain::Ended(now, how),
                    None => LookAgain::Reopened(now),
                })
        };
        changed.map(LookAgain::Changed).or_else(ended_or_reopened)
    }
}

fn follow_takos_commits(approved: &mut Draft, latest: &Draft) {
    for before in &mut approved.repos {
        if let Some(now) = repo_in(latest, before).filter(|now| now.is_as_tako_left_it) {
            before.worktree_revision = now.worktree_revision;
        }
    }
}

fn is_what_you_approved(now: &DraftRepo, approved: &Draft) -> bool {
    repo_in(approved, now).is_some_and(|before| {
        before.included
            && goes_to_the_same(before, now)
            && before.ended == now.ended
            && before.worktree_revision == now.worktree_revision
    })
}

fn included(draft: &Draft) -> impl Iterator<Item = &DraftRepo> {
    draft.repos.iter().filter(|repo| repo.included)
}

fn words_you_wrote(draft: &Draft) -> Vec<(&Path, [Vec<&str>; 2])> {
    included(draft)
        .map(|repo| {
            let written = [&repo.title, &repo.commit_message];
            (repo.worktree.as_path(), written.map(|text| words_of(text)))
        })
        .collect()
}

fn words_of(text: &str) -> Vec<&str> {
    text.split_whitespace().collect()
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

fn opens_after_the_end(repo: &DraftRepo) -> bool {
    repo.ended.is_some() && repo.has_new_work()
}

fn shows_in_the_review_card(refused: &RpcError) -> bool {
    refused.code == code::CANT_OPEN
        || is_on_another_kind_of_host(refused)
        || *refused == RpcError::system_protection_is_off_for_pushes()
}

fn is_on_another_kind_of_host(refused: &RpcError) -> bool {
    let data = (refused.code == code::HOST_NOT_READY)
        .then(|| refused.data_as::<HostNotReadyData>())
        .flatten();
    data.is_some_and(|data| data.reason == NotReadyReason::OtherHost)
}

impl Refusal {
    pub fn before_the_card(error: &CallError) -> Option<Refusal> {
        let CallError::Rpc(refused) = error else {
            return None;
        };
        Refusal::of(refused).filter(|refusal| {
            matches!(
                refusal,
                Refusal::GitFailed(_)
                    | Refusal::CliMissing(_)
                    | Refusal::SignedOut(_)
                    | Refusal::CliFailed(_)
            )
        })
    }

    fn of(error: &RpcError) -> Option<Refusal> {
        match error.code {
            code::GIT_FAILED => {
                let data = error.data_as::<GitFailedData>()?;
                data.repo.is_some().then_some(Refusal::GitFailed(data))
            }
            code::HOST_NOT_READY => {
                let data = error.data_as::<HostNotReadyData>()?;
                let has_a_cli = data.host_type.is_some_and(|host| host.cli().is_some());
                match data.reason {
                    NotReadyReason::CliMissing if has_a_cli => Some(Refusal::CliMissing(data)),
                    NotReadyReason::SignedOut if data.sign_in_command().is_some() => {
                        Some(Refusal::SignedOut(data))
                    }
                    NotReadyReason::CliFailed if has_a_cli => Some(Refusal::CliFailed(data)),
                    NotReadyReason::UnknownHost => Some(Refusal::UnknownHost {
                        repo: data.repo?,
                        host: data.host?,
                    }),
                    NotReadyReason::NoRemote if data.remotes.is_empty() => {
                        Some(Refusal::NoRemote(data.repo?))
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
