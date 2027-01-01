use std::fs::{self, DirBuilder};
use std::io::{self, ErrorKind};
use std::os::unix::fs::DirBuilderExt;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use tako_protocol::pull_request::{
    FailedStep, HostChecks, OpenedPullRequest, PullRequestEnd, RepoProgress, SendStep,
};
use tako_protocol::types::{PullRequestsEnded, SessionId};

use super::check::SavedCheck;
use super::merged_log::{Line, Merged};
use super::merged_with_no_pr::Merge;
use crate::atomic;
use crate::git_hosts::PullRequest;
use crate::layout::FOLDER_MODE;
use crate::timestamp;
use crate::yaml;

const NAME: &str = "pull-requests.yaml";

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Saved {
    #[serde(default)]
    pub summary: String,
    #[serde(default)]
    pub order: Vec<PathBuf>,
    #[serde(default)]
    pub repos: Vec<SavedRepo>,
    #[serde(default)]
    pub progress: Vec<RepoProgress>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub check: Option<SavedCheck>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub has_other_work: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub exercises: Vec<PathBuf>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavedRepo {
    pub worktree: PathBuf,
    #[serde(default)]
    pub left_out: bool,
    #[serde(default)]
    pub added_later: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base: Option<String>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub commit_message: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub committed: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pushed: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub failed: Option<FailedStep>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pull_request: Option<OpenedPullRequest>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ended: Option<Ended>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub merged_with_no_pr: Option<Merge>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub host_checks: Option<HostChecks>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub linked: Vec<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub keeps_worktree: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Ended {
    pub how: PullRequestEnd,
    pub last_commit: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at: Option<String>,
}

impl Ended {
    pub fn of(pull_request: &PullRequest) -> Option<Ended> {
        Some(Ended {
            how: pull_request.how_it_ended()?,
            last_commit: pull_request.commit.clone(),
            at: Some(pull_request.ended_at.clone().unwrap_or_else(timestamp::now)),
        })
    }

    fn shown(&self) -> PullRequestsEnded {
        PullRequestsEnded {
            how: self.how,
            at: self.at.clone(),
        }
    }
}

impl SavedRepo {
    pub fn merge(&self) -> Option<&Merge> {
        self.merged_with_no_pr
            .as_ref()
            .filter(|_| self.pull_request.is_none())
    }

    pub fn how_it_ended(&self) -> Option<PullRequestEnd> {
        self.ended.as_ref().map(|ended| ended.how)
    }

    fn merged(&self) -> Option<Merged> {
        let ended = self
            .ended
            .as_ref()
            .filter(|ended| ended.how == PullRequestEnd::Merged)?;
        let opened = self.pull_request.as_ref()?;
        Some(Merged {
            repo: opened.repo.clone(),
            line: Line {
                at: ended.at.as_deref()?.parse().ok()?,
                url: opened.url.clone(),
            },
        })
    }

    pub fn opens_later(&self) -> bool {
        self.added_later && self.pull_request.is_none()
    }

    pub fn open_pull_request(&self) -> Option<&OpenedPullRequest> {
        self.pull_request.as_ref().filter(|_| self.ended.is_none())
    }

    pub fn pull_request_that_can_change(&self) -> Option<&OpenedPullRequest> {
        let is_merged = self.how_it_ended() == Some(PullRequestEnd::Merged);
        self.pull_request.as_ref().filter(|_| !is_merged)
    }

    pub fn host_checks(&self) -> Option<&HostChecks> {
        let url = &self.pull_request.as_ref()?.url;
        self.host_checks
            .as_ref()
            .filter(|checks| checks.url == *url)
    }

    pub fn remember_the_answer(&mut self, url: &str, ended: Option<Ended>) {
        let is_the_same = |known: &OpenedPullRequest| known.url == url;
        let is_about_this_one = self.pull_request_that_can_change().is_some_and(is_the_same);
        let is_news = self.how_it_ended() != ended.as_ref().map(|ended| ended.how);
        if is_about_this_one && is_news {
            self.ended = ended;
        }
    }
}

impl Saved {
    pub fn merged(&self) -> Vec<Merged> {
        self.repos.iter().filter_map(SavedRepo::merged).collect()
    }

    pub fn how_all_ended(&self) -> Option<PullRequestsEnded> {
        if self.has_other_work {
            return None;
        }
        let with_one = |repo: &&SavedRepo| repo.pull_request.is_some();
        let pull_requests = self.repos.iter().filter(with_one);
        let with_no_pr = self.repos.iter().filter_map(SavedRepo::merge);
        let all: Vec<PullRequestsEnded> = pull_requests
            .map(|repo| Some(repo.ended.as_ref()?.shown()))
            .chain(with_no_pr.map(|merge| Some(merge.shown())))
            .collect::<Option<_>>()?;
        let last = |how: PullRequestEnd| {
            let ended = all.iter().filter(|ended| ended.how == how);
            ended.max_by_key(|ended| ended.at.as_deref().and_then(timestamp::parse))
        };
        last(PullRequestEnd::Merged)
            .or_else(|| last(PullRequestEnd::Closed))
            .cloned()
    }

    pub fn has_a_merge_with_no_pr(&self) -> bool {
        self.repos.iter().any(|repo| repo.merge().is_some())
    }

    pub fn start_progress<'a>(&mut self, worktrees: impl Iterator<Item = &'a Path>) {
        self.progress = worktrees
            .map(|worktree| RepoProgress {
                worktree: worktree.to_path_buf(),
                had_a_pull_request: self.has_a_pull_request(worktree),
                had_ended: self.repo(worktree).is_some_and(|repo| repo.ended.is_some()),
                added_later: self.repo(worktree).is_some_and(SavedRepo::opens_later),
                doing: None,
                done: None,
            })
            .collect();
    }

    pub fn include(&mut self, worktree: &Path, included: bool) {
        let one_is_open = self.repos.iter().any(|repo| repo.pull_request.is_some());
        let repo = self.repo_mut(worktree);
        let was_taken_back = repo.left_out && one_is_open;
        repo.added_later = included && (repo.added_later || was_taken_back);
        repo.left_out = !included;
    }

    pub fn start_step(&mut self, worktree: &Path, step: SendStep) {
        for progress in self.progress_of(worktree) {
            progress.doing = Some(step);
        }
    }

    pub fn finish_step(&mut self, worktree: &Path, step: SendStep) {
        for progress in self.progress_of(worktree) {
            progress.doing = None;
            progress.done = Some(step);
        }
    }

    pub fn stop_progress(&mut self) {
        for progress in &mut self.progress {
            progress.doing = None;
        }
    }

    fn progress_of(&mut self, worktree: &Path) -> impl Iterator<Item = &mut RepoProgress> {
        self.progress
            .iter_mut()
            .filter(move |progress| progress.worktree == worktree)
    }

    pub fn has_a_pull_request(&self, worktree: &Path) -> bool {
        self.repo(worktree)
            .is_some_and(|repo| repo.pull_request.is_some())
    }

    pub fn repo(&self, worktree: &Path) -> Option<&SavedRepo> {
        self.repos.iter().find(|repo| repo.worktree == worktree)
    }

    pub fn repo_mut(&mut self, worktree: &Path) -> &mut SavedRepo {
        let place = self.repos.iter().position(|repo| repo.worktree == worktree);
        let place = place.unwrap_or_else(|| {
            self.repos.push(SavedRepo {
                worktree: worktree.to_path_buf(),
                ..SavedRepo::default()
            });
            self.repos.len() - 1
        });
        &mut self.repos[place]
    }
}

pub fn read(sessions: &Path, session: &SessionId) -> Saved {
    let path = path(sessions, session);
    let text = match fs::read_to_string(&path) {
        Ok(text) => text,
        Err(error) if error.kind() == ErrorKind::NotFound => return Saved::default(),
        Err(error) => {
            tracing::warn!(%error, path = %path.display(), "can't read a pull requests file");
            return Saved::default();
        }
    };
    let mut saved: Saved = yaml::parse(&path, &text)
        .inspect_err(|error| tracing::warn!(message = error.message, path = %path.display(), "can't parse a pull requests file"))
        .unwrap_or_default();
    saved.stop_progress();
    saved
}

pub fn write(sessions: &Path, session: &SessionId, saved: &Saved) -> io::Result<()> {
    DirBuilder::new()
        .recursive(true)
        .mode(FOLDER_MODE)
        .create(sessions.join(&session.0))?;
    let text = serde_saphyr::to_string(saved).map_err(io::Error::other)?;
    atomic::replace_file(&path(sessions, session), text.as_bytes())
}

fn path(sessions: &Path, session: &SessionId) -> PathBuf {
    sessions.join(&session.0).join(NAME)
}

#[cfg(test)]
mod tests {
    use tako_protocol::git_host::HostType;
    use tako_protocol::pull_request::{FailedStepReason, Finding, FindingKind};
    use tako_protocol::storage::RepoId;

    use super::*;
    use crate::git::base_branch::BaseBranch;
    use crate::pull_requests::check::CheckedFiles;

    fn retry() -> SessionId {
        SessionId("retry".to_string())
    }

    fn url(number: u64) -> String {
        format!("https://github.com/acme/api/pull/{number}")
    }

    fn opened(number: u64) -> OpenedPullRequest {
        OpenedPullRequest {
            worktree: "/w/api".into(),
            repo: RepoId("github.com/acme/api".to_string()),
            project: "acme/api".to_string(),
            host_type: HostType::Github,
            number,
            url: url(number),
            title: "Answer a retry once".to_string(),
            base: "main".to_string(),
            branch: "tako/retry".to_string(),
            commit: "c0".to_string(),
        }
    }

    fn ended(how: PullRequestEnd, last_commit: &str) -> Option<Ended> {
        Some(Ended {
            how,
            last_commit: last_commit.to_string(),
            at: None,
        })
    }

    #[test]
    fn reads_back_what_it_wrote() {
        let sessions = tempfile::tempdir().unwrap();
        assert_eq!(read(sessions.path(), &retry()), Saved::default());
        let mut saved = Saved {
            summary: "Retry failed uploads\n\n- one: \"two\"\n#3\n".to_string(),
            order: vec!["/w/api".into(), "/w/web".into()],
            repos: Vec::new(),
            progress: Vec::new(),
            check: Some(SavedCheck {
                summary: "Retry failed uploads".to_string(),
                files: vec![CheckedFiles {
                    worktree: "/w/api".into(),
                    digest: "0099".to_string(),
                }],
                findings: vec![Finding {
                    kind: FindingKind::Wrong,
                    title: "Only push() retries: see line 42".to_string(),
                    detail: String::new(),
                    sentence: Some("true".to_string()),
                    suggestion: None,
                }],
                order: vec!["/w/web".into(), "/w/api".into()],
                order_reason: Some("web first".to_string()),
            }),
            has_other_work: true,
            exercises: vec!["/w/lesson".into()],
        };
        let repo = saved.repo_mut(Path::new("/w/api"));
        repo.title = Some("true".to_string());
        repo.failed = Some(FailedStep {
            step: SendStep::Open,
            reason: FailedStepReason::Command,
            command: Some("gh pr create".to_string()),
            exit: Some(1),
            output: "HTTP 502: Bad Gateway\n  try later".to_string(),
            secrets: Vec::new(),
            more_secrets: 0,
            push_change: None,
        });
        repo.merged_with_no_pr = Some(merge("2026-12-25T10:00:00Z"));
        write(sessions.path(), &retry(), &saved).unwrap();
        assert_eq!(read(sessions.path(), &retry()), saved);
    }

    fn merge(at: &str) -> Merge {
        Merge {
            repo: RepoId("local/abc".to_string()),
            base: BaseBranch {
                branch: "main".to_string(),
                remote: None,
            },
            last_commit: "c0".to_string(),
            at: at.to_string(),
        }
    }

    #[test]
    fn a_step_that_ran_when_takod_stopped_doesnt_run_anymore() {
        let sessions = tempfile::tempdir().unwrap();
        let progress = |doing| {
            vec![RepoProgress {
                worktree: "/w/api".into(),
                had_a_pull_request: false,
                had_ended: false,
                added_later: false,
                doing,
                done: Some(SendStep::Commit),
            }]
        };
        let saved = Saved {
            progress: progress(Some(SendStep::Push)),
            ..Saved::default()
        };
        write(sessions.path(), &retry(), &saved).unwrap();
        assert_eq!(read(sessions.path(), &retry()).progress, progress(None));
    }

    #[test]
    fn a_file_from_an_older_takod_keeps_its_summary_and_progress() {
        let sessions = tempfile::tempdir().unwrap();
        write(sessions.path(), &retry(), &Saved::default()).unwrap();
        let older =
            "summary: Retry\nprogress:\n  - worktree: /w/api\n    doing: null\n    done: push\n";
        fs::write(path(sessions.path(), &retry()), older).unwrap();
        let saved = read(sessions.path(), &retry());
        assert_eq!((saved.summary.as_str(), saved.progress.len()), ("Retry", 1));
    }

    #[test]
    fn a_late_answer_about_the_last_pull_request_doesnt_merge_the_new_one() {
        let mut repo = SavedRepo {
            pull_request: Some(opened(15)),
            ..SavedRepo::default()
        };
        repo.remember_the_answer(&url(12), ended(PullRequestEnd::Merged, "c0"));
        assert_eq!(repo.how_it_ended(), None);
        repo.remember_the_answer(&url(15), ended(PullRequestEnd::Merged, "c0"));
        assert_eq!(repo.how_it_ended(), Some(PullRequestEnd::Merged));
        assert!(repo.open_pull_request().is_none());
        repo.remember_the_answer(&url(15), None);
        assert_eq!(repo.how_it_ended(), Some(PullRequestEnd::Merged));
    }

    #[test]
    fn a_closed_pull_request_can_open_again_and_keeps_its_last_commit() {
        let mut repo = SavedRepo {
            pull_request: Some(opened(12)),
            ended: ended(PullRequestEnd::Closed, "c0"),
            ..SavedRepo::default()
        };
        repo.remember_the_answer(&url(12), ended(PullRequestEnd::Closed, "c1"));
        assert_eq!(repo.ended, ended(PullRequestEnd::Closed, "c0"));
        repo.remember_the_answer(&url(12), None);
        assert!(repo.open_pull_request().is_some());
    }

    fn repo_that(number: u64, how: Option<PullRequestEnd>, at: &str) -> SavedRepo {
        SavedRepo {
            worktree: format!("/w/{number}").into(),
            pull_request: Some(opened(number)),
            ended: how.map(|how| Ended {
                how,
                last_commit: "c0".to_string(),
                at: Some(at.to_string()),
            }),
            ..SavedRepo::default()
        }
    }

    fn how_all_ended(repos: Vec<SavedRepo>) -> Option<(PullRequestEnd, String)> {
        let saved = Saved {
            repos,
            ..Saved::default()
        };
        let ended = saved.how_all_ended()?;
        Some((ended.how, ended.at.unwrap()))
    }

    #[test]
    fn a_session_ended_when_no_pull_request_is_open() {
        let merged = Some(PullRequestEnd::Merged);
        let closed = Some(PullRequestEnd::Closed);
        let early = "2026-12-21T10:00:00Z";
        let late = "2026-12-21T10:00:00.5Z";
        assert_eq!(how_all_ended(Vec::new()), None);
        assert_eq!(how_all_ended(vec![SavedRepo::default()]), None);
        let one_is_open = vec![repo_that(1, merged, early), repo_that(2, None, early)];
        assert_eq!(how_all_ended(one_is_open), None);
        let both_merged = vec![repo_that(1, merged, late), repo_that(2, merged, early)];
        assert_eq!(
            how_all_ended(both_merged),
            Some((PullRequestEnd::Merged, late.to_string()))
        );
        let one_merged = vec![repo_that(1, merged, early), repo_that(2, closed, late)];
        assert_eq!(
            how_all_ended(one_merged),
            Some((PullRequestEnd::Merged, early.to_string()))
        );
        assert_eq!(
            how_all_ended(vec![repo_that(1, closed, early), SavedRepo::default()]),
            Some((PullRequestEnd::Closed, early.to_string()))
        );
    }

    #[test]
    fn a_branch_merged_with_no_pr_ends_a_session_like_a_pull_request() {
        let early = "2026-12-21T10:00:00Z";
        let late = "2026-12-25T10:00:00Z";
        let with_no_pr = || SavedRepo {
            merged_with_no_pr: Some(merge(late)),
            ..SavedRepo::default()
        };
        let merged = Some((PullRequestEnd::Merged, late.to_string()));
        assert_eq!(how_all_ended(vec![with_no_pr()]), merged);
        let after_a_merge = repo_that(1, Some(PullRequestEnd::Merged), early);
        assert_eq!(how_all_ended(vec![after_a_merge, with_no_pr()]), merged);
        let one_is_open = vec![repo_that(1, None, early), with_no_pr()];
        assert_eq!(how_all_ended(one_is_open), None);
        let with_other_work = Saved {
            repos: vec![with_no_pr()],
            has_other_work: true,
            ..Saved::default()
        };
        assert_eq!(with_other_work.how_all_ended(), None);
    }

    #[test]
    fn a_pull_request_counts_before_a_merge_with_no_pr() {
        let repo = SavedRepo {
            pull_request: Some(opened(12)),
            merged_with_no_pr: Some(merge("2026-12-25T10:00:00Z")),
            ..SavedRepo::default()
        };
        assert_eq!(repo.merge(), None);
    }

    #[test]
    fn only_a_repo_you_take_back_after_a_pull_request_is_added_later() {
        let web = Path::new("/w/web");
        let mut saved = Saved::default();
        let take_back = |saved: &mut Saved| {
            saved.include(web, false);
            assert!(!saved.repo_mut(web).opens_later());
            saved.include(web, true);
            saved.repo_mut(web).opens_later()
        };
        assert!(!take_back(&mut saved));
        saved.repo_mut(Path::new("/w/api")).pull_request = Some(opened(12));
        saved.include(web, true);
        assert!(!saved.repo_mut(web).opens_later());
        assert!(take_back(&mut saved));
        saved.include(web, true);
        assert!(saved.repo_mut(web).opens_later());
        saved.repo_mut(web).pull_request = Some(opened(431));
        assert!(!saved.repo_mut(web).opens_later());
    }

    #[test]
    fn a_file_tako_cant_read_counts_as_none() {
        let sessions = tempfile::tempdir().unwrap();
        write(sessions.path(), &retry(), &Saved::default()).unwrap();
        fs::write(path(sessions.path(), &retry()), "summary: [\n").unwrap();
        assert_eq!(read(sessions.path(), &retry()), Saved::default());
    }
}
