use std::path::PathBuf;

use tako_protocol::git_host::HostType;
use tako_protocol::pull_request::{Draft, DraftRepo, FailedStep, PullRequests};
use tako_protocol::session::SessionInfo;
use tako_protocol::storage::RepoId;

use crate::labels;
use crate::labels::push;
use crate::labels::task::NameOfRepo;
use crate::pull_requests::flow::{PushFlow, Refusal, first_changed};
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
    pub hooks_are_off: bool,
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
    CantBeIn,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReviewLine {
    Branch(String),
    Files(String),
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
        let draft = self.flow.draft()?;
        let count = draft.repos.iter().filter(|repo| repo.included).count();
        let reason = self.why_it_cant_start(&draft);
        let changed = first_changed(looked_at, &draft).filter(|_| reason.is_none());
        let push_state = match (&reason, changed) {
            _ if self.flow.is_busy() => PushState::Off,
            (Some(_), _) => PushState::Off,
            (None, Some(_)) => PushState::AfterAnotherLook,
            (None, None) => PushState::Ready,
        };
        let reason = reason.or_else(|| Some(push::look_again(&self.name(&changed?.repo))));
        let changed = changed.map(|repo| repo.worktree.clone());
        Some(Review {
            title: push::push_and_open_question(count),
            rows: draft.repos.iter().map(review_row).collect(),
            hooks_are_off: draft
                .repos
                .iter()
                .any(|repo| repo.included && repo.hooks_off)
                || (count == 0 && draft.repos.iter().any(|repo| repo.hooks_off)),
            reason,
            push: push::push_and_open(count),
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

    fn name(&self, repo: &RepoId) -> String {
        (self.name_of)(repo)
    }

    fn why_it_cant_start(&self, draft: &Draft) -> Option<String> {
        if self.pushes_are_off {
            return Some(push::PROTECTION_IS_OFF.to_string());
        }
        let included = || draft.repos.iter().filter(|repo| repo.included);
        if included().next().is_none() {
            return Some(push::CHECK_A_REPO.to_string());
        }
        if draft.has_no_summary() {
            return Some(push::WRITE_THE_SUMMARY_FIRST.to_string());
        }
        if let Some(arm) = self.info.arms.iter().find(|arm| arm.in_turn) {
            return Some(push::is_working_in(&arm.arm.0, &self.name(&arm.repo)));
        }
        if let Some(repo) = included().find(|repo| repo.on_other_branch) {
            return Some(push::is_on_another_branch(
                &self.name(&repo.repo),
                &repo.branch,
            ));
        }
        let several = included().find(|repo| repo.several_push_urls)?;
        Some(push::has_several_push_urls(&self.name(&several.repo)))
    }
}

fn review_row(repo: &DraftRepo) -> ReviewRow {
    let (head, lines) = match why_it_cant_be_in(repo) {
        Some(why) => (RowHead::CantBeIn, vec![why]),
        None => (RowHead::Title, lines_of(repo)),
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

fn lines_of(repo: &DraftRepo) -> Vec<ReviewLine> {
    let branch = push::where_it_goes(&repo.branch, repo.project.as_deref(), repo.base.as_deref());
    let count = repo.files_to_commit.len() + repo.more_files as usize;
    let files = match repo.files_to_commit.first() {
        Some(first) => push::files_to_commit(first, count),
        None if repo.is_pushed => push::PUSHED.to_string(),
        None => push::COMMITTED_NOT_PUSHED.to_string(),
    };
    let base = repo.base.as_deref().unwrap_or_default();
    let own_commits = repo
        .own_commits
        .filter(|count| *count > 0)
        .map(|count| ReviewLine::Warning(push::own_commits(count, base)));
    let lines = [
        Some(ReviewLine::Branch(branch)),
        elsewhere(repo),
        push::large_files(&repo.lfs_server).map(ReviewLine::LargeFiles),
        Some(ReviewLine::Files(files)),
        own_commits,
    ];
    lines.into_iter().flatten().collect()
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
