use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::agent::PermissionMode;
use crate::arm::{ArmFailed, ArmId};
use crate::ask::FirstMessage;
use crate::client::{CallError, Client};
use crate::error::RpcError;
use crate::mode::ArmMode;
use crate::model::{ArmModel, ModelSetting};
use crate::pull_request::story::PullRequestToRead;
use crate::repo_or_folder::RepoOrFolder;
use crate::storage::RepoId;
use crate::task::Task;
use crate::trust::ArmConfig;
use crate::types::{Empty, SessionId, SessionTitle, TerminalId, without_scratch};
use crate::usage::ArmUsage;
use crate::{code, method};

pub const DELETE_TIMEOUT: Duration = Duration::from_secs(300);

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionGetParams {
    pub session: SessionId,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionInfo {
    pub session: SessionId,
    #[serde(default)]
    pub title: SessionTitle,
    pub folders: Vec<PathBuf>,
    #[serde(default)]
    pub scratch: Option<PathBuf>,
    pub repos: Vec<SessionRepo>,
    pub mode: PermissionMode,
    #[serde(default)]
    pub only_reads: Option<OnlyReads>,
    pub model: Option<ModelSetting>,
    pub arms: Vec<SessionArm>,
    pub first_message: Option<FirstMessage>,
    pub task: Option<Task>,
    #[serde(default)]
    pub pull_request: Option<PullRequestToRead>,
}

impl SessionInfo {
    pub fn your_folders(&self) -> impl Iterator<Item = &PathBuf> {
        without_scratch(&self.folders, self.scratch.as_ref())
    }

    pub fn is_scratch(&self, folder: &Path) -> bool {
        self.scratch.as_deref() == Some(folder)
    }

    pub fn has_only_a_scratch_folder(&self) -> bool {
        self.scratch.is_some() && self.your_folders().next().is_none()
    }

    pub fn newest_repo_of(&self, folder: &Path) -> Option<&RepoId> {
        let mut newest_first = self.repos.iter().rev();
        newest_first
            .find(|entry| entry.folder == folder)
            .map(|entry| &entry.repo)
    }

    pub fn folder_of(&self, repo: &RepoId) -> Option<&Path> {
        let is_its_newest = |entry: &&SessionRepo| self.newest_repo_of(&entry.folder) == Some(repo);
        let entry = self.repos.iter().find(is_its_newest)?;
        Some(&entry.folder)
    }

    pub fn path_of_a_change(&self, repo: &RepoId, path: &str) -> Option<PathBuf> {
        let of_the_repo = self.arms.iter().filter(|arm| arm.repo == *repo);
        let worktree = of_the_repo
            .filter_map(|arm| arm.worktree.as_deref())
            .next_back();
        Some(worktree.or_else(|| self.folder_of(repo))?.join(path))
    }

    pub fn repos_now(&self) -> impl Iterator<Item = &RepoId> {
        let is_the_newest =
            |entry: &&SessionRepo| self.newest_repo_of(&entry.folder) == Some(&entry.repo);
        self.repos
            .iter()
            .filter(is_the_newest)
            .map(|entry| &entry.repo)
    }

    pub fn repo_or_folder(&self) -> RepoOrFolder {
        let is_a_repo = |folder: &PathBuf| {
            let newest = self.newest_repo_of(folder);
            newest.is_some_and(|repo| !repo.is_a_folder())
        };
        RepoOrFolder::with(self.folders.iter().any(is_a_repo))
    }
}

pub const THE_SCRATCH_FOLDER: &str = "the scratch folder";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OnlyReads {
    pub folder: PathBuf,
    pub why: WhyOnlyReads,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WhyOnlyReads {
    BigFolder,
    HoldsTooMuch,
    HoldsTako,
}

impl OnlyReads {
    pub fn sentence(&self, user_home: Option<&Path>, scratch: Option<&Path>) -> Option<String> {
        let place = match self.why {
            WhyOnlyReads::BigFolder => {
                format!("{} itself", with_a_tilde(&self.folder, user_home))
            }
            WhyOnlyReads::HoldsTooMuch if scratch == Some(&self.folder) => {
                THE_SCRATCH_FOLDER.to_string()
            }
            WhyOnlyReads::HoldsTooMuch => name_of(&self.folder),
            WhyOnlyReads::HoldsTako => return None,
        };
        Some(format!(
            "Arms only read in {place}, because it holds too much. Open a folder in it to let them write."
        ))
    }
}

pub fn with_a_tilde(folder: &Path, user_home: Option<&Path>) -> String {
    let in_home = user_home.and_then(|home| folder.strip_prefix(home).ok());
    match in_home {
        Some(rest) if rest.as_os_str().is_empty() => "~".to_string(),
        Some(rest) => format!("~/{}", rest.display()),
        None => folder.display().to_string(),
    }
}

fn name_of(folder: &Path) -> String {
    let name = folder.file_name().unwrap_or(folder.as_os_str());
    name.to_string_lossy().into_owned()
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionRepo {
    pub repo: RepoId,
    pub folder: PathBuf,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionArm {
    pub arm: ArmId,
    pub agent: String,
    pub repo: RepoId,
    pub worktree: Option<PathBuf>,
    pub branch: Option<String>,
    #[serde(default)]
    pub your_folder: Option<PathBuf>,
    pub state: ArmState,
    pub mode: Option<ArmMode>,
    pub model: Option<ArmModel>,
    pub paused: Option<ArmPause>,
    pub in_turn: bool,
    #[serde(default)]
    pub waits_for: Option<ArmId>,
    #[serde(default)]
    pub waits_for_fetch: bool,
    pub failure: Option<ArmFailed>,
    #[serde(default)]
    pub goes_on: bool,
    #[serde(default)]
    pub has_agent_session: bool,
    #[serde(default)]
    pub prompt_waits: bool,
    #[serde(default)]
    pub config: ArmConfig,
    #[serde(default)]
    pub usage: Option<ArmUsage>,
}

impl SessionArm {
    pub fn works_in(&self, folder: &Path) -> bool {
        self.worktree.as_deref() == Some(folder)
    }

    pub fn comes_back_with_a_prompt(&self) -> bool {
        self.state == ArmState::Stopped && self.has_agent_session
    }

    pub fn work_folder(&self) -> Option<&Path> {
        self.worktree.as_deref().or(self.your_folder.as_deref())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArmPause {
    pub agent: String,
    pub until: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ArmState {
    Running,
    Attached,
    Failed,
    Stopped,
}

impl ArmState {
    pub fn is_live(self) -> bool {
        matches!(self, ArmState::Running | ArmState::Attached)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionAddFolderParams {
    pub session: SessionId,
    pub folder: PathBuf,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionAddFolderResult {
    pub repo: Option<RepoId>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionRenameParams {
    pub session: SessionId,
    pub title: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionDeleteParams {
    pub session: SessionId,
    pub discard: Vec<ConfirmedWorktree>,
    pub delete_anyway: Vec<PathBuf>,
    pub end_terminals: Vec<TerminalId>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConfirmedWorktree {
    pub worktree: PathBuf,
    pub revision: u64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionDeleteResult {
    pub kept_branches: Vec<KeptBranch>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct KeptBranch {
    pub repo: RepoId,
    pub branch: String,
    pub commits: u32,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct UncommittedChangesData {
    pub worktrees: Vec<UncommittedWorktree>,
    pub gone: Vec<GoneRepo>,
    #[serde(default)]
    pub scratch: Option<ScratchFiles>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScratchFiles {
    pub folder: PathBuf,
    pub revision: u64,
    pub files: Vec<String>,
    pub more_files: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GoneRepo {
    pub repo: RepoId,
    pub folder: PathBuf,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UncommittedWorktree {
    pub worktree: PathBuf,
    pub repo: RepoId,
    pub revision: u64,
    pub files: Vec<String>,
    pub more_files: u32,
    pub added: u32,
    pub removed: u32,
    pub ignored: Vec<String>,
    pub more_ignored: u32,
    pub submodules: Vec<SubmoduleCommits>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SubmoduleCommits {
    pub path: String,
    pub commits: u32,
}

impl RpcError {
    pub fn uncommitted_changes(data: UncommittedChangesData) -> RpcError {
        let message = "Deleting this session would lose work.";
        RpcError::new(code::UNCOMMITTED_CHANGES, message).with_data(data)
    }
}

impl Client {
    pub fn rename_session(&self, session: &SessionId, title: &str) -> Result<Empty, CallError> {
        let params = SessionRenameParams {
            session: session.clone(),
            title: title.to_string(),
        };
        self.call_with(method::SESSION_RENAME, &params)
    }

    pub fn delete_session(
        &self,
        params: &SessionDeleteParams,
    ) -> Result<SessionDeleteResult, CallError> {
        self.call_with_within(DELETE_TIMEOUT, method::SESSION_DELETE, params)
    }

    pub fn get_session(&self, session: &SessionId) -> Result<SessionInfo, CallError> {
        let params = SessionGetParams {
            session: session.clone(),
        };
        self.call_with(method::SESSION_GET, &params)
    }

    pub fn add_folder(
        &self,
        session: &SessionId,
        folder: PathBuf,
    ) -> Result<SessionAddFolderResult, CallError> {
        let params = SessionAddFolderParams {
            session: session.clone(),
            folder,
        };
        self.call_with(method::SESSION_ADD_FOLDER, &params)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCRATCH: &str = "/Users/example/.tako/scratch/session";

    fn sentence(folder: &str, why: WhyOnlyReads) -> Option<String> {
        let folder = PathBuf::from(folder);
        let home = Path::new("/Users/example");
        OnlyReads { folder, why }.sentence(Some(home), Some(Path::new(SCRATCH)))
    }

    fn session_in(folders: &[&str], repos: &[(&str, &str)]) -> SessionInfo {
        let repos = repos.iter().map(|(folder, repo)| SessionRepo {
            repo: RepoId(repo.to_string()),
            folder: PathBuf::from(folder),
        });
        SessionInfo {
            session: SessionId("course".to_string()),
            title: SessionTitle::default(),
            folders: folders.iter().map(PathBuf::from).collect(),
            scratch: None,
            repos: repos.collect(),
            mode: PermissionMode::Ask,
            only_reads: None,
            model: None,
            arms: Vec::new(),
            first_message: None,
            task: None,
            pull_request: None,
        }
    }

    #[test]
    fn a_session_is_in_a_repo_when_one_of_its_folders_has_one_now() {
        let course = ("/course", "folder/9f2c");
        let committed = ("/course", "local/9f2c");
        let api = ("/api", "github.com/acme/api");
        for (folders, repos, expected) in [
            (vec!["/course"], vec![course], RepoOrFolder::Folder),
            (
                vec!["/course", "/api"],
                vec![course, api],
                RepoOrFolder::Repo,
            ),
            (vec!["/course"], vec![course, api], RepoOrFolder::Folder),
            (vec!["/course"], vec![course, committed], RepoOrFolder::Repo),
            (
                vec!["/course"],
                vec![committed, course],
                RepoOrFolder::Folder,
            ),
        ] {
            let session = session_in(&folders, &repos);
            assert_eq!(session.repo_or_folder(), expected, "{folders:?} {repos:?}");
        }
    }

    #[test]
    fn a_folder_with_a_first_commit_has_its_newest_repo() {
        let entry = |repo: &str, folder: &str| SessionRepo {
            repo: RepoId(repo.to_string()),
            folder: PathBuf::from(folder),
        };
        let info = SessionInfo {
            session: SessionId("course".to_string()),
            title: SessionTitle::default(),
            folders: vec![PathBuf::from("/course"), PathBuf::from("/api")],
            scratch: None,
            repos: vec![
                entry("folder/1", "/course"),
                entry("example.com/acme/api", "/api"),
                entry("local/9f2c", "/course"),
            ],
            mode: PermissionMode::Ask,
            only_reads: None,
            model: None,
            arms: Vec::new(),
            first_message: None,
            task: None,
            pull_request: None,
        };
        let newest = info.newest_repo_of(Path::new("/course"));
        assert_eq!(newest, Some(&RepoId("local/9f2c".to_string())));
        assert_eq!(info.newest_repo_of(Path::new("/gone")), None);
        let now: Vec<&str> = info.repos_now().map(|repo| repo.0.as_str()).collect();
        assert_eq!(now, ["example.com/acme/api", "local/9f2c"]);
        let folder_of = |repo: &str| info.folder_of(&RepoId(repo.to_string()));
        assert_eq!(folder_of("local/9f2c"), Some(Path::new("/course")));
        assert_eq!(folder_of("folder/1"), None);
    }

    #[test]
    fn a_big_folder_says_only_the_folder_itself_is_too_big() {
        for (folder, shown) in [
            ("/Users/example/Documents", "~/Documents"),
            ("/Users/example", "~"),
            ("/", "/"),
        ] {
            assert_eq!(
                sentence(folder, WhyOnlyReads::BigFolder),
                Some(format!(
                    "Arms only read in {shown} itself, because it holds too much. \
                     Open a folder in it to let them write."
                ))
            );
        }
    }

    #[test]
    fn a_folder_that_holds_too_much_says_its_name() {
        assert_eq!(
            sentence("/Users/example/course", WhyOnlyReads::HoldsTooMuch).as_deref(),
            Some(
                "Arms only read in course, because it holds too much. \
                 Open a folder in it to let them write."
            )
        );
    }

    #[test]
    fn a_scratch_folder_goes_by_no_name() {
        assert_eq!(
            sentence(SCRATCH, WhyOnlyReads::HoldsTooMuch).as_deref(),
            Some(
                "Arms only read in the scratch folder, because it holds too much. \
                 Open a folder in it to let them write."
            )
        );
    }

    #[test]
    fn takos_own_folder_has_no_sentence() {
        assert_eq!(
            sentence("/Users/example/.tako", WhyOnlyReads::HoldsTako),
            None
        );
    }
}
