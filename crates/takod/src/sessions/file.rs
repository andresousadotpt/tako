use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use serde::{Deserialize, Serialize};
use tako_protocol::agent::PermissionMode;
use tako_protocol::arm::{ArmFailed, ArmId};
use tako_protocol::ask::FirstMessage;
use tako_protocol::model::ModelSetting;
use tako_protocol::session::{OnlyReads, SessionRepo};
use tako_protocol::storage::RepoId;
use tako_protocol::types::SessionId;

use super::pull_request::PullRequestRecord;
use crate::arms::agent_session::AgentSessionId;
use crate::arms::holder::Holder;
use crate::arms::limits::Limits;
use crate::arms::place::Place;
use crate::arms::queued::QueuedPrompt;
use crate::atomic;
use crate::bots::record::BotRecord;
use crate::copies::yours::Written;
use crate::learner::events::OneSession;
use crate::model_settings::Resolved;
use crate::scratch::save_as::Saving;
use crate::worktrees::Worktree;
use crate::{timestamp, yaml};

pub const EXTENSION: &str = "yaml";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionFile {
    pub session: SessionId,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session_made_at: Option<String>,
    pub mode: PermissionMode,
    #[serde(default, skip_serializing_if = "is_false")]
    pub picked_mode: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub only_reads: Option<OnlyReads>,
    pub folders: Vec<PathBuf>,
    #[serde(default, skip_serializing_if = "is_false")]
    pub has_scratch_folder: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub saving: Option<Saving>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub saved: Option<Saving>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<ModelSetting>,
    #[serde(default)]
    pub repos: Vec<SessionRepo>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error_title: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub first_message: Option<FirstMessage>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub first_prompt: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pull_request: Option<PullRequestRecord>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub first_writes: Vec<FirstWrite>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub arms_off: Vec<String>,
    #[serde(default, skip_serializing_if = "is_false")]
    pub debt_reminded: bool,
    #[serde(default, rename = "loop", skip_serializing_if = "Option::is_none")]
    pub loop_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bot: Option<BotRecord>,
    #[serde(default)]
    pub arms: Vec<ArmRecord>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FirstWrite {
    pub folder: PathBuf,
    pub arm: ArmId,
    pub commit: String,
    pub at: String,
    #[serde(default)]
    pub is_said: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub started_again: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_write: Option<LastWrite>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub undone: Option<Undone>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LastWrite {
    pub arm: ArmId,
    pub commit: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Undone {
    pub before: String,
    pub after: Option<String>,
    pub made_folders: Vec<PathBuf>,
    pub is_partial: bool,
}

impl FirstWrite {
    pub fn written(&self) -> Written<'_> {
        Written {
            base: &self.commit,
            first_arm: &self.arm,
            last_write: self.last_write.as_ref(),
        }
    }
}

fn is_false(value: &bool) -> bool {
    !value
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArmRecord {
    pub arm: ArmId,
    pub agent: String,
    #[serde(default)]
    pub agent_session: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub old_thread: Option<String>,
    pub repo: RepoId,
    #[serde(flatten)]
    pub place: Option<Place>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub merged_at: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub context: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub knowledge: Option<String>,
    #[serde(default)]
    pub queue: Vec<QueuedPrompt>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<Resolved>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub failure: Option<ArmFailed>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub attached: Option<Holder>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub before_cli: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limits: Option<Limits>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rules: Option<String>,
}

impl ArmRecord {
    pub fn usable_agent_session(&self) -> Option<AgentSessionId> {
        AgentSessionId::parse(self.agent_session.as_deref()?)
    }

    pub fn has_agent_session(&self) -> bool {
        self.usable_agent_session().is_some()
    }

    pub fn can_come_back(&self) -> bool {
        self.agent_session.is_some() || self.old_thread.is_some()
    }
}

impl SessionFile {
    pub fn new(session: SessionId, mode: PermissionMode, folders: Vec<PathBuf>) -> SessionFile {
        SessionFile {
            session,
            session_made_at: Some(timestamp::now_in_seconds()),
            mode,
            picked_mode: false,
            only_reads: None,
            folders,
            has_scratch_folder: false,
            saving: None,
            saved: None,
            model: None,
            repos: Vec::new(),
            title: None,
            error_title: None,
            first_message: None,
            first_prompt: None,
            pull_request: None,
            first_writes: Vec::new(),
            arms_off: Vec::new(),
            debt_reminded: false,
            loop_name: None,
            bot: None,
            arms: Vec::new(),
        }
    }

    pub fn of_session(&self) -> OneSession<'_> {
        OneSession {
            name: &self.session,
            made_at: self.session_made_at.as_deref(),
        }
    }

    pub fn is_yours(&self) -> bool {
        self.bot.is_none()
    }

    pub fn shows(&self, worktree: &Path) -> bool {
        let their_change = self.pull_request.as_ref().and_then(PullRequestRecord::done);
        self.arms.iter().any(|record| record.works_in(worktree))
            || their_change.is_some_and(|theirs| theirs.worktree == worktree)
    }

    pub fn arm(&self, arm: &ArmId) -> Option<&ArmRecord> {
        self.arms.iter().find(|record| record.arm == *arm)
    }

    pub fn arm_mut(&mut self, arm: &ArmId) -> Option<&mut ArmRecord> {
        self.arms.iter_mut().find(|record| record.arm == *arm)
    }

    pub fn folder_of(&self, repo: &RepoId) -> Option<&Path> {
        self.repos
            .iter()
            .find(|entry| entry.repo == *repo)
            .map(|entry| entry.folder.as_path())
    }

    pub fn first_write_in(&self, folder: &Path) -> Option<&FirstWrite> {
        self.first_writes
            .iter()
            .find(|first| first.folder == folder)
    }

    pub fn first_write_in_mut(&mut self, folder: &Path) -> Option<&mut FirstWrite> {
        self.first_writes
            .iter_mut()
            .find(|first| first.folder == folder)
    }

    pub fn folders_arms_worked_in(&self) -> Vec<PathBuf> {
        let own = self.arms.iter().filter_map(ArmRecord::your_folder);
        let has_an_arm = !self.arms.is_empty();
        let repos = self.repos.iter().filter(|_| has_an_arm);
        let had_no_commit = repos.filter(|entry| entry.repo.is_a_folder());
        let saves = [&self.saving, &self.saved].into_iter().flatten();
        own.chain(had_no_commit.map(|entry| entry.folder.as_path()))
            .chain(saves.map(|saving| saving.to.as_path()))
            .map(Path::to_path_buf)
            .collect()
    }

    pub fn repo_in(&self, folder: &Path) -> Option<&RepoId> {
        let mut arms = self.arms.iter();
        let works_there = arms.find(|arm| arm.worktree_folder() == Some(folder));
        works_there
            .map(|arm| &arm.repo)
            .or_else(|| self.newest_repo_of(folder))
    }

    pub fn newest_repo_of(&self, folder: &Path) -> Option<&RepoId> {
        self.repos
            .iter()
            .rfind(|entry| entry.folder == folder)
            .map(|entry| &entry.repo)
    }
}

impl SessionFile {
    pub fn lacks_a_repo(&self, identified: &[(PathBuf, Option<RepoId>)]) -> bool {
        identified.iter().any(|(folder, repo)| {
            repo.as_ref()
                .is_some_and(|repo| !self.has_repo_in(repo, folder))
        })
    }

    fn has_repo_in(&self, repo: &RepoId, folder: &Path) -> bool {
        self.repos
            .iter()
            .any(|entry| entry.repo == *repo && entry.folder == folder)
    }

    pub fn add_repos(&mut self, identified: &[(PathBuf, Option<RepoId>)]) {
        for (folder, repo) in identified {
            let Some(repo) = repo else {
                continue;
            };
            if !self.has_repo_in(repo, folder) {
                self.repos.push(SessionRepo {
                    repo: repo.clone(),
                    folder: folder.clone(),
                });
            }
        }
    }
}

impl ArmRecord {
    pub fn works_in(&self, folder: &Path) -> bool {
        self.worktree_folder() == Some(folder)
    }

    pub fn worktree(&self) -> Option<&Worktree> {
        self.place.as_ref()?.worktree()
    }

    pub fn worktree_folder(&self) -> Option<&Path> {
        self.worktree().map(|worktree| worktree.worktree.as_path())
    }

    pub fn your_folder(&self) -> Option<&Path> {
        self.place.as_ref()?.your_folder()
    }

    pub fn branch(&self) -> Option<&str> {
        self.worktree().map(|worktree| worktree.branch.as_str())
    }
}

pub fn path(folder: &Path, session: &SessionId) -> PathBuf {
    folder.join(format!("{session}.{EXTENSION}"))
}

pub fn write(folder: &Path, file: &SessionFile) -> io::Result<()> {
    let text = serde_saphyr::to_string(file).map_err(io::Error::other)?;
    atomic::replace_file(&path(folder, &file.session), text.as_bytes())
}

pub fn read_all(folder: &Path) -> Vec<(SessionFile, SystemTime)> {
    let Ok(entries) = fs::read_dir(folder) else {
        return Vec::new();
    };
    entries
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| {
            path.extension()
                .is_some_and(|extension| extension == EXTENSION)
        })
        .filter_map(|path| read_one(&path))
        .collect()
}

fn read_one(path: &Path) -> Option<(SessionFile, SystemTime)> {
    let read =
        fs::read_to_string(path).and_then(|text| Ok((text, fs::metadata(path)?.modified()?)));
    let (text, modified) = read
        .inspect_err(
            |error| tracing::warn!(%error, path = %path.display(), "can't read a session file"),
        )
        .ok()?;
    let file: SessionFile = yaml::parse(path, &text)
        .inspect_err(|error| tracing::warn!(message = error.message, path = %path.display(), "can't parse a session file"))
        .ok()?;
    Some((file, modified))
}

#[cfg(test)]
mod tests {
    use crate::arms::holder::ProcessMark;
    use tako_protocol::model::ModelSource;
    use tako_protocol::session::WhyOnlyReads;
    use tako_protocol::storage::FOLDER_HOST;

    use super::*;

    fn sample() -> SessionFile {
        let mut file = SessionFile::new(
            SessionId("api-2".to_string()),
            PermissionMode::AcceptEdits,
            vec![PathBuf::from("/repos/api"), PathBuf::from("/repos/web")],
        );
        file.repos.push(SessionRepo {
            repo: RepoId("github.com/acme/api".to_string()),
            folder: PathBuf::from("/repos/api"),
        });
        file.arms.push(ArmRecord {
            arm: ArmId("writer-1".to_string()),
            agent: "claude-code".to_string(),
            agent_session: Some("0199a2f4".to_string()),
            old_thread: None,
            repo: RepoId("github.com/acme/api".to_string()),
            place: Some(Place::Worktree(Worktree {
                worktree: PathBuf::from("/home/.tako/worktrees/github.com/acme/api/api-2/writer-1"),
                branch: "tako/api-2/writer-1".to_string(),
                base: "9f2c1e0".to_string(),
                base_branch: Some("main".to_string()),
            })),
            merged_at: None,
            context: Some("Call tako's search tool first.".to_string()),
            knowledge: Some("- Pay in EUR.".to_string()),
            queue: vec![QueuedPrompt::Yours("Fix it".to_string()).going_on()],
            model: Some(Resolved {
                setting: ModelSetting {
                    agent: None,
                    name: Some("sonnet".to_string()),
                    effort: Some("low".to_string()),
                },
                from: ModelSource::Session,
            }),
            failure: Some(ArmFailed {
                arm: ArmId("writer-1".to_string()),
                code: -32603,
                message: "Claude Code stopped.".to_string(),
                stderr: "exit 9".to_string(),
                at: "2026-12-21T14:05:00Z".to_string(),
            }),
            attached: Some(Holder {
                tako: Some(ProcessMark {
                    process: 4321,
                    started: 1_766_400_000_123_456,
                }),
                cli: Some(ProcessMark {
                    process: 4330,
                    started: 1_766_400_002_654_321,
                }),
                terminal_cli: None,
            }),
            before_cli: Some("4c1d7aa".to_string()),
            limits: None,
            rules: None,
        });
        file.model = Some(ModelSetting {
            agent: Some("claude-code".to_string()),
            name: Some("sonnet".to_string()),
            effort: None,
        });
        file.first_message = Some(FirstMessage {
            text: "**The arm codex-1 failed.** Fix it.\n\nLog (last 1 line):\n```text\nexit 9\n```"
                .to_string(),
            removed: 1,
        });
        file
    }

    #[test]
    fn writes_and_reads_back_the_same_session() {
        let folder = tempfile::tempdir().unwrap();
        write(folder.path(), &sample()).unwrap();
        let read = read_all(folder.path());
        assert_eq!(read.len(), 1);
        assert_eq!(read[0].0, sample());
    }

    #[test]
    fn the_file_is_yaml_named_after_the_session() {
        let folder = tempfile::tempdir().unwrap();
        write(folder.path(), &sample()).unwrap();
        let text = fs::read_to_string(folder.path().join("api-2.yaml")).unwrap();
        assert!(text.contains("session: api-2"), "{text}");
        assert!(text.contains("mode: accept_edits"), "{text}");
    }

    #[test]
    fn reads_an_arm_with_no_context_and_no_queue() {
        let text = "session: api\nmode: ask\nfolders: [/repos/api]\narms:\n  - arm: fake-1\n    agent: fake\n    agent_session: null\n    repo: local/abc\n    worktree: /w\n    branch: tako/api/fake-1\n    base: abc\n";
        let file: SessionFile = yaml::parse(Path::new("api.yaml"), text).unwrap();
        assert_eq!(file.arms[0].context, None);
        assert!(file.arms[0].queue.is_empty());
        assert_eq!(file.arms[0].model, None);
        assert_eq!(file.arms[0].attached, None);
        assert_eq!(file.model, None);
        assert!(file.repos.is_empty());
        assert_eq!(file.first_message, None);
    }

    #[test]
    fn an_arm_with_no_worktree_is_read_back_with_none() {
        let folder = tempfile::tempdir().unwrap();
        let mut file = sample();
        file.arms[0].place = None;
        write(folder.path(), &file).unwrap();
        assert_eq!(read_all(folder.path())[0].0, file);
    }

    #[test]
    fn reads_the_worktree_of_an_arm_from_three_keys() {
        let text = "session: api\nmode: ask\nfolders: [/repos/api]\narms:\n  - arm: fake-1\n    agent: fake\n    repo: local/abc\n    worktree: /w\n    branch: tako/api/fake-1\n    base: abc\n";
        let file: SessionFile = yaml::parse(Path::new("api.yaml"), text).unwrap();
        let worktree = Worktree {
            worktree: PathBuf::from("/w"),
            branch: "tako/api/fake-1".to_string(),
            base: "abc".to_string(),
            base_branch: None,
        };
        assert_eq!(file.arms[0].worktree(), Some(&worktree));
    }

    #[test]
    fn reads_back_an_arm_in_your_folder_and_who_wrote_there_first() {
        let home = tempfile::tempdir().unwrap();
        let course = PathBuf::from("/code/course");
        let mut file = sample();
        file.arms[0].place = Some(Place::YourFolder {
            your_folder: course.clone(),
        });
        file.picked_mode = true;
        file.only_reads = Some(OnlyReads {
            folder: course.clone(),
            why: WhyOnlyReads::HoldsTooMuch,
        });
        file.first_writes.push(FirstWrite {
            folder: course.clone(),
            arm: ArmId("writer-1".to_string()),
            commit: "9f2c1e0".to_string(),
            at: "2026-12-25T14:02:00Z".to_string(),
            is_said: true,
            started_again: true,
            last_write: Some(LastWrite {
                arm: ArmId("writer-1".to_string()),
                commit: "1c0f3aa".to_string(),
            }),
            undone: Some(Undone {
                before: "1c0f3aa".to_string(),
                after: Some("9f2c1e0".to_string()),
                made_folders: vec![PathBuf::from("week-1")],
                is_partial: true,
            }),
        });
        write(home.path(), &file).unwrap();
        let read = read_all(home.path()).remove(0).0;
        assert_eq!(read, file);
        assert_eq!(read.arms[0].your_folder(), Some(course.as_path()));
        assert_eq!(read.arms[0].worktree(), None);
        assert_eq!(read.arms[0].branch(), None);
        assert!(!read.arms[0].works_in(&course));
    }

    #[test]
    fn keeps_each_folder_of_one_repo_and_uses_the_first() {
        let mut file = SessionFile::new(
            SessionId("api".to_string()),
            PermissionMode::AcceptEdits,
            vec![
                PathBuf::from("/repos/api"),
                PathBuf::from("/repos/api-copy"),
            ],
        );
        let api = RepoId("github.com/acme/api".to_string());
        let identified = vec![
            (PathBuf::from("/repos/api"), Some(api.clone())),
            (PathBuf::from("/repos/api-copy"), Some(api.clone())),
            (PathBuf::from("/notes"), None),
        ];
        assert!(file.lacks_a_repo(&identified));
        file.add_repos(&identified);
        assert_eq!(file.repos.len(), 2);
        assert_eq!(file.folder_of(&api), Some(Path::new("/repos/api")));
        assert!(!file.lacks_a_repo(&identified));
    }

    #[test]
    fn an_arm_worked_in_no_folder_before_the_session_has_an_arm() {
        let course = PathBuf::from("/code/course");
        let folder = RepoId(format!("{FOLDER_HOST}/course-0a1b"));
        let mut file = sample();
        file.add_repos(&[(course.clone(), Some(folder))]);
        assert_eq!(file.folders_arms_worked_in(), [course]);
        file.arms.clear();
        assert!(file.folders_arms_worked_in().is_empty());
    }

    #[test]
    fn skips_a_file_that_doesnt_parse() {
        let folder = tempfile::tempdir().unwrap();
        fs::write(folder.path().join("broken.yaml"), "session: [").unwrap();
        write(folder.path(), &sample()).unwrap();
        assert_eq!(read_all(folder.path()).len(), 1);
    }
}
