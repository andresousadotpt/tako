use std::path::PathBuf;

use tako_protocol::git_host::HostType;
use tako_protocol::pull_request::{
    Draft, DraftRepo, FailedStep, OpenedPullRequest, PullRequestEnd, PullRequests,
};
use tako_protocol::session::SessionInfo;
use tako_protocol::storage::RepoId;

use crate::labels;
use crate::labels::push;
use crate::labels::task::NameOfRepo;
use crate::pull_requests::flow::{LookAgain, PlainTextToken, PushFlow, Refusal};
use crate::pull_requests::push_kind::{PushKind, opens_a_new_pr};
use crate::pull_requests::{HOW_TO_TURN_PROTECTION_ON, progress, stopped};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Card {
    Review(Review),
    Told(Told),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Review {
    pub draft: Draft,
    pub title: String,
    pub rows: Vec<ReviewRow>,
    pub notes: Vec<String>,
    pub hooks_are_off: bool,
    pub plain_text_tokens: Vec<PlainTextToken>,
    pub reason: Option<String>,
    pub push: String,
    pub push_state: PushState,
    pub changed: Option<PathBuf>,
    pub is_off: bool,
    pub link: Option<Link>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PushState {
    Ready,
    AfterAnotherLook,
    Off,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReviewRow {
    pub worktree: PathBuf,
    pub repo: RepoId,
    pub included: bool,
    pub head: RowHead,
    pub lines: Vec<ReviewLine>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RowHead {
    Title,
    CommitMessage,
    Name,
    CantBeIn,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReviewLine {
    Branch(String),
    Files(String),
    NewCommits(String),
    GoesInto(String),
    OpensANewPr(String),
    OpensAMergeRequest(String),
    LeftOut,
    Warning(String),
    Elsewhere { goes_to: String, not: String },
    LargeFiles(String),
    CantBeIn { why: String, act: Act },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Link {
    pub text: String,
    pub address: &'static str,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Told {
    pub tone: ToldTone,
    pub title: String,
    pub blocks: Vec<Block>,
    pub notes: Vec<String>,
    pub buttons: Vec<Act>,
    pub link: Option<Link>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToldTone {
    NeedsYou,
    Failed,
    Working,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Block {
    Repos(Vec<RepoRow>),
    Output {
        first: Option<String>,
        rest: String,
    },
    Places {
        you_saw: Option<String>,
        now: Option<String>,
    },
    Secrets(Vec<SecretRow>),
    Command(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RepoRow {
    pub repo: RepoId,
    pub mark: RepoMark,
    pub state: RepoState,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RepoMark {
    Done,
    Working,
    Failed,
    Waits,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RepoState {
    Said(String),
    Output(String),
    Opened { number: u64, url: String },
    Ended { number: u64, how: PullRequestEnd },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SecretRow {
    pub repo: RepoId,
    pub place: String,
    pub line: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Act {
    TryAgain,
    PushAnyway(Vec<String>),
    ShowTheChanges(PathBuf),
    ReviewAgain,
    PickTheHost {
        worktree: PathBuf,
        host_type: HostType,
    },
    AskAboutTheHost {
        repo: RepoId,
        host: String,
    },
    LeaveOut {
        repo: RepoId,
        name: String,
    },
    LookForARemote(PathBuf),
    AskAnAgent {
        worktree: PathBuf,
        output: String,
    },
    Cancel,
}

impl Act {
    pub fn label(&self) -> String {
        let label = match self {
            Act::PickTheHost { host_type, .. } => push::runs_on(*host_type),
            Act::AskAboutTheHost { .. } => push::CHANGE,
            Act::LeaveOut { name, .. } => return push::leave_out(name),
            Act::TryAgain | Act::LookForARemote(_) => labels::TRY_AGAIN,
            Act::PushAnyway(_) => push::PUSH_ANYWAY,
            Act::ShowTheChanges(_) => push::SHOW_THE_CHANGES,
            Act::ReviewAgain => push::REVIEW_AGAIN,
            Act::AskAnAgent { .. } => crate::parts::error_line::ASK_AN_AGENT,
            Act::Cancel => labels::CANCEL,
        };
        label.to_string()
    }
}

pub struct Facts<'a> {
    pub flow: &'a PushFlow,
    pub info: &'a SessionInfo,
    pub pushes_are_off: bool,
    pub name_of: NameOfRepo<'a>,
}

pub enum Stage<'a> {
    Running(&'a PullRequests),
    Refused(&'a Refusal),
    Review(&'a Draft),
    Failed(&'a DraftRepo, &'a FailedStep),
}

impl<'a> Stage<'a> {
    pub fn of(flow: &'a PushFlow) -> Option<Stage<'a>> {
        let latest = flow.latest()?;
        if latest.sending {
            return Some(Stage::Running(latest));
        }
        if let Some(refusal) = flow.refusal() {
            return Some(Stage::Refused(refusal));
        }
        if let Some(looked_at) = flow.looked_at() {
            return Some(Stage::Review(looked_at));
        }
        let (repo, failed) = flow.failure()?;
        Some(Stage::Failed(repo, failed))
    }
}

pub fn shows(flow: &PushFlow) -> bool {
    Stage::of(flow).is_some()
}

impl Card {
    pub fn of(facts: &Facts) -> Option<Card> {
        let latest = facts.flow.latest()?;
        Some(match Stage::of(facts.flow)? {
            Stage::Running(latest) => Card::Told(progress::running(latest, facts.name_of)),
            Stage::Refused(refusal) => {
                Card::Told(stopped::refused(refusal, latest, facts.name_of)?)
            }
            Stage::Review(looked_at) => Card::Review(facts.review(looked_at)?),
            Stage::Failed(repo, failed) => {
                Card::Told(stopped::failed(repo, failed, latest, facts.name_of))
            }
        })
    }
}

impl Facts<'_> {
    fn review(&self, looked_at: &Draft) -> Option<Review> {
        let latest = self.flow.latest()?;
        let draft = self.flow.draft()?;
        let kind = PushKind::of_the_next(latest, looked_at);
        let shown = kind.repos_in(latest, &draft);
        let to_push: Vec<&DraftRepo> = shown.iter().copied().filter(|repo| repo.included).collect();
        let prs = PrsToPush::of(kind, latest, &shown);
        let rows: Vec<ReviewRow> = shown
            .iter()
            .map(|repo| review_row(repo, latest.pull_request_of(&repo.worktree), kind))
            .collect();
        let reason = self.why_it_cant_start(latest, &draft, &to_push);
        let look_again = LookAgain::at(looked_at, &draft).filter(|_| reason.is_none());
        let changed = match look_again {
            Some(LookAgain::Changed(repo)) => Some(repo.worktree.clone()),
            Some(LookAgain::Ended(..) | LookAgain::Reopened(_)) | None => None,
        };
        let push_state = match (&reason, &changed) {
            _ if self.flow.is_busy() => PushState::Off,
            (Some(_), _) => PushState::Off,
            (None, Some(_)) => PushState::AfterAnotherLook,
            (None, None) => PushState::Ready,
        };
        let reason = reason.or_else(|| Some(self.why_look_again(latest, look_again?)));
        Some(Review {
            title: prs.title(),
            notes: match kind {
                PushKind::OpensPrs => Vec::new(),
                PushKind::SendsChanges => self.notes(latest, &draft, &to_push, &rows),
            },
            rows,
            hooks_are_off: to_push.iter().any(|repo| repo.hooks_off)
                || (to_push.is_empty() && shown.iter().any(|repo| repo.hooks_off)),
            plain_text_tokens: self.flow.plain_text_tokens().to_vec(),
            reason,
            push: prs.button(),
            push_state,
            changed,
            is_off: self.pushes_are_off,
            link: self.pushes_are_off.then(|| Link {
                text: push::HOW_TO_TURN_IT_ON.to_string(),
                address: HOW_TO_TURN_PROTECTION_ON,
            }),
            draft,
        })
    }

    fn why_look_again(&self, latest: &PullRequests, look_again: LookAgain) -> String {
        let (LookAgain::Changed(repo) | LookAgain::Ended(repo, _) | LookAgain::Reopened(repo)) =
            look_again;
        let number = latest.pull_request_of(&repo.worktree).map(|pr| pr.number);
        match (look_again, number) {
            (LookAgain::Ended(_, how), Some(number)) => push::ended_after_you_looked(number, how),
            (LookAgain::Reopened(_), Some(number)) => push::reopened_after_you_looked(number),
            _ => push::look_again(&self.name(&repo.repo)),
        }
    }

    fn name(&self, repo: &RepoId) -> String {
        (self.name_of)(repo)
    }

    fn notes(
        &self,
        latest: &PullRequests,
        draft: &Draft,
        to_push: &[&DraftRepo],
        rows: &[ReviewRow],
    ) -> Vec<String> {
        let new_prs = to_push.iter().filter(|repo| opens_a_new_pr(latest, repo));
        let has_one = |repo: &&DraftRepo| latest.pull_request_of(&repo.worktree).is_some();
        match new_prs.count() {
            0 => self.about_the_changes(latest, draft, rows),
            _ if !to_push.iter().any(has_one) => self
                .about_the_links(latest, draft, to_push.len())
                .into_iter()
                .collect(),
            count if count == to_push.len() => Vec::new(),
            _ => about_a_new_pr(latest, to_push),
        }
    }

    fn about_the_links(
        &self,
        latest: &PullRequests,
        draft: &Draft,
        new_prs: usize,
    ) -> Option<String> {
        let repos = draft.repos.iter().filter(|repo| repo.included);
        let open_prs: Vec<String> = repos
            .filter(|repo| !opens_a_new_pr(latest, repo))
            .map(|repo| self.name(&repo.repo))
            .collect();
        (!open_prs.is_empty()).then(|| push::get_a_link(&open_prs, new_prs))
    }

    fn about_the_changes(
        &self,
        latest: &PullRequests,
        draft: &Draft,
        rows: &[ReviewRow],
    ) -> Vec<String> {
        let has_a_box = rows.iter().any(|row| row.head == RowHead::CommitMessage);
        let about_the_box = has_a_box.then_some(push::THE_BOX_IS_THE_MESSAGE);
        if rows.iter().any(ReviewRow::is_left_out) {
            return about_the_box.into_iter().map(str::to_string).collect();
        }
        let texts: Vec<&str> = about_the_box
            .into_iter()
            .chain([push::EACH_PR_KEEPS_ITS_TEXT])
            .collect();
        let has_nothing_new = |repo: &&DraftRepo| {
            !repo.has_new_work() && latest.pull_request_of(&repo.worktree).is_some()
        };
        let nothing_new: Vec<String> = draft
            .repos
            .iter()
            .filter(has_nothing_new)
            .map(|repo| self.name(&repo.repo))
            .collect();
        let nothing_new = (!nothing_new.is_empty()).then(|| push::have_nothing_new(&nothing_new));
        [texts.join(" ")].into_iter().chain(nothing_new).collect()
    }

    fn why_it_cant_start(
        &self,
        latest: &PullRequests,
        draft: &Draft,
        to_push: &[&DraftRepo],
    ) -> Option<String> {
        if self.pushes_are_off {
            return Some(push::PROTECTION_IS_OFF.to_string());
        }
        if to_push.is_empty() {
            return Some(push::CHECK_A_REPO.to_string());
        }
        let has_one = |repo: &&&DraftRepo| latest.pull_request_of(&repo.worktree).is_some();
        if draft.has_no_summary() && !to_push.iter().all(|repo| has_one(&repo)) {
            return Some(push::WRITE_THE_SUMMARY_FIRST.to_string());
        }
        if let Some(arm) = self.info.arms.iter().find(|arm| arm.in_turn) {
            return Some(push::is_working_in(&arm.arm.0, &self.name(&arm.repo)));
        }
        if let Some(repo) = to_push.iter().find(|repo| repo.on_other_branch) {
            return Some(push::is_on_another_branch(
                &self.name(&repo.repo),
                &repo.branch,
            ));
        }
        if let Some(repo) = to_push.iter().find(|repo| repo.several_push_urls) {
            return Some(push::has_several_push_urls(&self.name(&repo.repo)));
        }
        let mut with_one = to_push.iter().filter(has_one);
        let unnamed = with_one.find(|repo| repo.needs_a_commit_message())?;
        Some(push::write_a_commit_message(&self.name(&unnamed.repo)))
    }
}

impl ReviewRow {
    fn is_left_out(&self) -> bool {
        self.lines.contains(&ReviewLine::LeftOut)
    }
}

struct PrsToPush {
    only_opens: bool,
    open: usize,
    new: usize,
}

impl PrsToPush {
    fn of(kind: PushKind, latest: &PullRequests, shown: &[&DraftRepo]) -> PrsToPush {
        let is_new = |repo: &&&DraftRepo| opens_a_new_pr(latest, repo);
        let to_push = || shown.iter().filter(|repo| repo.included);
        let new = to_push().filter(is_new).count();
        let every_one_is_new = !shown.is_empty() && shown.iter().all(|repo| is_new(&repo));
        PrsToPush {
            only_opens: kind == PushKind::OpensPrs || every_one_is_new,
            open: to_push().count() - new,
            new,
        }
    }

    fn title(&self) -> String {
        match (self.open, self.new) {
            (open, new) if self.only_opens => push::push_and_open_question(open + new),
            (open, 0) => push::push_changes_question(open),
            (0, new) => push::push_and_open_question(new),
            (open, new) => push::push_changes_and_open_question(open, new),
        }
    }

    fn button(&self) -> String {
        match (self.open, self.new) {
            (open, new) if self.only_opens => push::push_and_open(open + new),
            (_, 0) => push::PUSH_CHANGES.to_string(),
            (_, new) => push::push_and_open(new),
        }
    }
}

fn about_a_new_pr(latest: &PullRequests, to_push: &[&DraftRepo]) -> Vec<String> {
    let mut new_prs = to_push.iter().filter(|repo| opens_a_new_pr(latest, repo));
    let is_the_message = new_prs.any(|repo| !repo.files_to_commit.is_empty());
    let note = is_the_message.then(|| push::THE_BOX_IS_THE_MESSAGE_AND_THE_TITLE.to_string());
    note.into_iter().collect()
}

fn review_row(repo: &DraftRepo, opened: Option<&OpenedPullRequest>, kind: PushKind) -> ReviewRow {
    let (head, lines) = match (why_it_cant_be_in(repo), opened) {
        (Some(why), _) => (RowHead::CantBeIn, vec![why]),
        (None, None) if kind == PushKind::SendsChanges && !repo.included => {
            (RowHead::Name, vec![ReviewLine::LeftOut])
        }
        (None, None) => (RowHead::Title, lines_of_a_new_pr(repo)),
        (None, Some(opened)) => {
            let head = match (repo.files_to_commit.is_empty(), repo.ended.is_some()) {
                (false, _) => RowHead::CommitMessage,
                (true, true) => RowHead::Title,
                (true, false) => RowHead::Name,
            };
            (head, lines_of_a_known_pr(repo, opened))
        }
    };
    ReviewRow {
        worktree: repo.worktree.clone(),
        repo: repo.repo.clone(),
        included: repo.included,
        head,
        lines,
    }
}

fn why_it_cant_be_in(repo: &DraftRepo) -> Option<ReviewLine> {
    if repo.included {
        return None;
    }
    if !repo.has_remote {
        return Some(ReviewLine::CantBeIn {
            why: push::IT_HAS_NO_REMOTE.to_string(),
            act: Act::LookForARemote(repo.worktree.clone()),
        });
    }
    if repo.remote_on_no_host.is_some() {
        return Some(ReviewLine::CantBeIn {
            why: push::ITS_REMOTE_ISNT_ON_A_HOST.to_string(),
            act: Act::LookForARemote(repo.worktree.clone()),
        });
    }
    let host = repo
        .host
        .clone()
        .filter(|_| repo.is_on_another_kind_of_host())?;
    Some(ReviewLine::CantBeIn {
        why: push::opens_no_prs_on(&host),
        act: Act::AskAboutTheHost {
            repo: repo.repo.clone(),
            host,
        },
    })
}

fn where_it_goes(repo: &DraftRepo) -> impl Iterator<Item = ReviewLine> {
    let branch = push::where_it_goes(&repo.branch, repo.project.as_deref(), repo.base.as_deref());
    let lines = [
        Some(ReviewLine::Branch(branch)),
        elsewhere(repo),
        push::large_files(&repo.lfs_server).map(ReviewLine::LargeFiles),
    ];
    lines.into_iter().flatten()
}

fn files_to_commit(repo: &DraftRepo) -> Option<String> {
    let count = repo.files_to_commit.len() + repo.more_files as usize;
    let first = repo.files_to_commit.first()?;
    Some(push::files_to_commit(first, count))
}

fn lines_of_a_known_pr(repo: &DraftRepo, opened: &OpenedPullRequest) -> Vec<ReviewLine> {
    let new_commits = (repo.new_commits > 0).then(|| push::new_commits(repo.new_commits));
    let nothing_new = (!repo.has_new_work()).then(|| push::PUSHED.to_string());
    let work = [
        files_to_commit(repo).or(nothing_new).map(ReviewLine::Files),
        new_commits.map(ReviewLine::NewCommits),
        Some(where_the_work_goes(repo, opened.number)),
    ];
    where_it_goes(repo)
        .chain(work.into_iter().flatten())
        .collect()
}

fn where_the_work_goes(repo: &DraftRepo, number: u64) -> ReviewLine {
    match repo.ended {
        Some(how) => ReviewLine::OpensANewPr(push::has_ended_so_a_new_one_opens(number, how)),
        None => ReviewLine::GoesInto(push::goes_into(number)),
    }
}

fn lines_of_a_new_pr(repo: &DraftRepo) -> Vec<ReviewLine> {
    let committed = if repo.is_pushed {
        push::PUSHED
    } else {
        push::COMMITTED_NOT_PUSHED
    };
    let files = files_to_commit(repo).unwrap_or_else(|| committed.to_string());
    let base = repo.base.as_deref().unwrap_or_default();
    let own_commits = repo
        .own_commits
        .filter(|count| *count > 0)
        .map(|count| ReviewLine::Warning(push::own_commits(count, base)));
    let host = repo.host.as_deref();
    let merge_request = host
        .filter(|_| repo.host_type == Some(HostType::Gitlab))
        .map(|host| ReviewLine::OpensAMergeRequest(push::opens_a_merge_request(host)));
    where_it_goes(repo)
        .chain(merge_request)
        .chain([ReviewLine::Files(files)])
        .chain(own_commits)
        .collect()
}

fn elsewhere(repo: &DraftRepo) -> Option<ReviewLine> {
    let push_to = repo.push_to.as_deref()?;
    let (host, project) = (repo.host.as_deref()?, repo.project.as_deref()?);
    let expected = format!("{host}/{project}");
    if push_to.eq_ignore_ascii_case(&expected) {
        return None;
    }
    let on_the_same_host = push_to
        .strip_prefix(host)
        .and_then(|rest| rest.strip_prefix('/'));
    let (place, instead_of) = match on_the_same_host {
        Some(place) => (place, project),
        None => (push_to, expected.as_str()),
    };
    Some(ReviewLine::Elsewhere {
        goes_to: push::the_branch_goes_to(place),
        not: push::not_to(instead_of),
    })
}
