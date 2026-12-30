pub mod arm_config;
pub mod arm_folders;
pub mod arm_repo;
pub mod attributes;
pub mod base_branch;
pub mod changes;
pub mod commit;
pub mod fields;
pub mod first_commit;
pub mod git_folders;
pub mod history;
pub mod hooks;
pub mod ignored;
pub mod inside_submodule;
pub mod lfs;
pub mod lfs_server;
pub mod objects;
pub mod own_commits;
pub mod patch;
pub mod process;
pub mod pull_request;
pub mod push;
pub mod remote_head;
pub mod staging;
pub mod status;
pub mod submodules;
pub mod unpushed;
mod writes;

use std::ffi::{OsStr, OsString};
use std::fmt;
use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use self::arm_folders::ArmFolders;
use self::arm_repo::{Passed, Refusal};
use self::git_folders::{GitFolder, GitFolders};
use self::hooks::Hooks;
use self::process::{Finished, RunError, run_within};
use self::writes::RepoWrites;
use crate::scratch::ceiling::CEILING;

pub const LOCAL_LIMIT: Duration = Duration::from_secs(10);
pub const CHECKOUT_LIMIT: Duration = Duration::from_secs(120);
const REPO_VARIABLES: [&str; 16] = [
    "GIT_ALTERNATE_OBJECT_DIRECTORIES",
    "GIT_COMMON_DIR",
    "GIT_CONFIG",
    "GIT_CONFIG_COUNT",
    "GIT_CONFIG_PARAMETERS",
    "GIT_DIR",
    "GIT_GRAFT_FILE",
    "GIT_IMPLICIT_WORK_TREE",
    "GIT_INDEX_FILE",
    "GIT_INTERNAL_SUPER_PREFIX",
    "GIT_NO_REPLACE_OBJECTS",
    "GIT_OBJECT_DIRECTORY",
    "GIT_PREFIX",
    "GIT_REPLACE_REF_BASE",
    "GIT_SHALLOW_FILE",
    "GIT_WORK_TREE",
];
const NO_HOOK_FILES: [&str; 2] = ["-c", "core.hooksPath=/dev/null"];
const STORE: &str = "GIT_DIR";
const NO_PROTOCOLS: [&str; 2] = ["GIT_ALLOW_PROTOCOL", "none"];
const INDEX_LOCK: &str = "index.lock";
const INDEX_LOCK_WAIT: Duration = Duration::from_secs(2);
const INDEX_LOCK_POLL: Duration = Duration::from_millis(100);

#[derive(Debug, Clone)]
pub struct Git {
    program: PathBuf,
    search_path: Option<OsString>,
    writes: Arc<RepoWrites>,
    own_env: Vec<(OsString, OsString)>,
    deadline: Option<Instant>,
    git_folders: Option<GitFolders>,
    arm_folders: ArmFolders,
    passed: Passed,
}

#[derive(Debug)]
pub enum GitError {
    Io(io::Error),
    Files(io::Error),
    Refused(Refusal),
    Failed {
        command: String,
        exit: Option<i32>,
        output: String,
    },
    TooSlow {
        command: String,
        limit: Duration,
    },
}

#[derive(Debug, Default)]
struct Extra<'a> {
    env: &'a [(&'a str, &'a OsStr)],
    input: Option<Vec<u8>>,
    limit: Option<Duration>,
}

impl Git {
    pub fn new(program: &Path, home: &Path) -> Git {
        Git {
            program: program.to_path_buf(),
            search_path: None,
            writes: Arc::default(),
            own_env: Vec::new(),
            deadline: None,
            git_folders: None,
            arm_folders: ArmFolders::in_home(home),
            passed: Passed::default(),
        }
    }

    pub fn with_worktrees_in(mut self, home: &Path) -> Git {
        self.git_folders = Some(GitFolders::in_home(home));
        self
    }

    pub fn git_folders(&self) -> Option<&GitFolders> {
        self.git_folders.as_ref()
    }

    pub fn arm_folders(&self) -> &ArmFolders {
        &self.arm_folders
    }

    pub fn an_arm_can_write_its_hooks(&self, folder: &Path) -> Result<bool, GitError> {
        let own = self.git_folder_of(folder)?;
        arm_repo::check(self, folder, own.as_ref()).map(|found| found.is_some())
    }

    fn own_value(&self, name: &str) -> Option<&OsStr> {
        let mut set = self.own_env.iter().rev();
        set.find(|(variable, _)| variable == name)
            .map(|(_, value)| value.as_os_str())
    }

    fn store(&self) -> Option<&OsStr> {
        self.own_value(STORE)
    }

    pub fn for_a_submodule(&self) -> Git {
        let mut git = self.with_no_network();
        git.git_folders = None;
        git.own_env
            .retain(|(name, _)| !name.to_str().is_some_and(is_about_a_repo));
        git
    }

    pub fn with_no_network(&self) -> Git {
        let mut git = self.clone();
        git.own_env.push(NO_PROTOCOLS.map(OsString::from).into());
        git
    }

    pub fn with_search_path(mut self, path: OsString) -> Git {
        self.search_path = (!path.is_empty()).then_some(path);
        self
    }

    pub fn with_ceiling(mut self, ceiling: OsString) -> Git {
        self.own_env.push((CEILING.into(), ceiling));
        self
    }

    pub fn with_no_settings(mut self) -> Git {
        self.own_env.extend([
            ("GIT_CONFIG_GLOBAL".into(), "/dev/null".into()),
            ("GIT_CONFIG_NOSYSTEM".into(), "1".into()),
            ("GIT_ATTR_NOSYSTEM".into(), "1".into()),
        ]);
        self
    }

    pub fn with_store(mut self, store: &Path, folder: &Path) -> Git {
        self.git_folders = None;
        self.own_env.extend([
            (STORE.into(), store.into()),
            ("GIT_WORK_TREE".into(), folder.into()),
        ]);
        self
    }

    pub fn with_objects(mut self, own: &Path, theirs: &Path) -> Git {
        self.own_env.extend([
            ("GIT_OBJECT_DIRECTORY".into(), own.into()),
            ("GIT_ALTERNATE_OBJECT_DIRECTORIES".into(), theirs.into()),
        ]);
        self
    }

    pub fn with_only_local_objects(mut self) -> Git {
        self.own_env.extend([
            ("GIT_NO_REPLACE_OBJECTS".into(), "1".into()),
            ("GIT_NO_LAZY_FETCH".into(), "1".into()),
            ("GIT_ALLOW_PROTOCOL".into(), "none".into()),
        ]);
        self
    }

    pub fn with_index(mut self, index: &Path) -> Git {
        self.own_env.push(("GIT_INDEX_FILE".into(), index.into()));
        self
    }

    pub fn until(mut self, deadline: Instant) -> Git {
        self.deadline = Some(deadline);
        self
    }

    pub fn deadline(&self) -> Option<Instant> {
        self.deadline
    }

    fn time_left(&self, limit: Duration) -> Duration {
        self.deadline.map_or(limit, |deadline| {
            limit.min(deadline.saturating_duration_since(Instant::now()))
        })
    }

    pub fn with_hooks(&self, hooks: Hooks, folder: &Path) -> Result<Git, GitError> {
        let mut git = self.clone();
        if hooks == Hooks::Off || self.an_arm_can_write_its_hooks(folder)? {
            git.own_env.extend(hooks::all_off(self, folder)?);
        }
        Ok(git)
    }

    pub fn read(&self, folder: &Path, args: &[&str]) -> Result<Vec<u8>, GitError> {
        self.read_with(folder, args, Extra::default())
    }

    pub fn read_input(
        &self,
        folder: &Path,
        args: &[&str],
        input: Vec<u8>,
    ) -> Result<Vec<u8>, GitError> {
        let extra = Extra {
            input: Some(input),
            ..Extra::default()
        };
        self.read_with(folder, args, extra)
    }

    fn read_with(&self, folder: &Path, args: &[&str], extra: Extra) -> Result<Vec<u8>, GitError> {
        let mut command = self.command(folder, args)?;
        command
            .env("GIT_OPTIONAL_LOCKS", "0")
            .envs(extra.env.iter().copied());
        let limit = extra.limit.unwrap_or(LOCAL_LIMIT);
        run(&mut command, args, extra.input, self.time_left(limit))
    }

    pub fn read_line(&self, folder: &Path, args: &[&str]) -> Result<String, GitError> {
        self.read(folder, args).map(|bytes| text(&bytes))
    }

    pub fn read_lines(
        &self,
        folder: &Path,
        args: &[&str],
    ) -> Result<Option<Vec<String>>, GitError> {
        match self.read_line(folder, args) {
            Ok(text) => Ok(Some(non_empty_lines(&text))),
            Err(GitError::Failed { .. }) => Ok(None),
            Err(error) => Err(error),
        }
    }

    pub fn write(&self, folder: &Path, args: &[&str], limit: Duration) -> Result<(), GitError> {
        let repo = self.shared_folder(folder)?;
        self.writes.one_at_a_time(&repo, || {
            retry_while_locked(|| {
                let limit = self.time_left(limit);
                run(&mut self.command(folder, args)?, args, None, limit)
            })
            .map(drop)
        })
    }

    pub fn write_input(
        &self,
        folder: &Path,
        args: &[&str],
        input: &[u8],
        limit: Duration,
    ) -> Result<(), GitError> {
        let repo = self.shared_folder(folder)?;
        self.writes.one_at_a_time(&repo, || {
            retry_while_locked(|| {
                let input = Some(input.to_vec());
                let limit = self.time_left(limit);
                run(&mut self.command(folder, args)?, args, input, limit)
            })
            .map(drop)
        })
    }

    fn finish_write(
        &self,
        folder: &Path,
        args: &[&str],
        limit: Duration,
    ) -> Result<Finished, GitError> {
        let repo = self.shared_folder(folder)?;
        self.writes.one_at_a_time(&repo, || {
            let limit = self.time_left(limit);
            finish(&mut self.command(folder, args)?, args, None, limit)
        })
    }

    fn shared_folder(&self, folder: &Path) -> Result<PathBuf, GitError> {
        let args = ["rev-parse", "--path-format=absolute", "--git-common-dir"];
        self.read_line(folder, &args).map(PathBuf::from)
    }

    fn command(&self, folder: &Path, args: &[&str]) -> Result<Command, GitError> {
        let own = self.git_folder_of(folder)?;
        let checked = arm_repo::check(self, folder, own.as_ref())?;
        let mut command = Command::new(&self.program);
        ignore_inherited_repo(&mut command);
        command
            .arg("-C")
            .arg(folder)
            .args(["-c", "core.fsmonitor=false"])
            .args(checked.iter().flat_map(|_| NO_HOOK_FILES))
            .args(args)
            .env("GIT_TERMINAL_PROMPT", "0")
            .env("SSH_ASKPASS_REQUIRE", "never")
            .envs(self.own_env.iter().map(|(name, value)| (name, value)));
        if let Some(path) = &self.search_path {
            command.env("PATH", path);
        }
        if let Some(own) = own {
            command.envs(own.env(folder));
        }
        command.envs(checked.into_iter().flatten());
        Ok(command)
    }

    pub fn git_folder_of(&self, folder: &Path) -> Result<Option<GitFolder>, GitError> {
        match &self.git_folders {
            Some(git_folders) => git_folders.of(folder),
            None => Ok(None),
        }
    }
}

pub fn is_about_a_repo(variable: &str) -> bool {
    REPO_VARIABLES.contains(&variable)
}

pub fn ignore_inherited_repo(command: &mut Command) {
    for name in REPO_VARIABLES {
        command.env_remove(name);
    }
}

fn run(
    command: &mut Command,
    args: &[&str],
    input: Option<Vec<u8>>,
    limit: Duration,
) -> Result<Vec<u8>, GitError> {
    let finished = finish(command, args, input, limit)?;
    if finished.status.success() {
        return Ok(finished.stdout);
    }
    Err(GitError::Failed {
        command: shown_command(args),
        exit: finished.status.code(),
        output: failure_output(&finished),
    })
}

fn finish(
    command: &mut Command,
    args: &[&str],
    input: Option<Vec<u8>>,
    limit: Duration,
) -> Result<Finished, GitError> {
    run_within(command, input, limit).map_err(|error| match error {
        RunError::Io(error) => GitError::Io(error),
        RunError::TooSlow => GitError::TooSlow {
            command: shown_command(args),
            limit,
        },
    })
}

fn retry_while_locked<T>(run: impl Fn() -> Result<T, GitError>) -> Result<T, GitError> {
    let deadline = Instant::now() + INDEX_LOCK_WAIT;
    loop {
        match run() {
            Err(error) if error.is_index_locked() && Instant::now() < deadline => {
                thread::sleep(INDEX_LOCK_POLL);
            }
            finished => return finished,
        }
    }
}

fn shown_command(args: &[&str]) -> String {
    format!("git {}", args.join(" "))
}

fn failure_output(finished: &Finished) -> String {
    let stderr = text(&finished.stderr);
    if stderr.is_empty() {
        text(&finished.stdout)
    } else {
        stderr
    }
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).trim().to_string()
}

fn non_empty_lines(text: &str) -> Vec<String> {
    text.lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .map(str::to_string)
        .collect()
}

impl GitError {
    fn is_index_locked(&self) -> bool {
        matches!(self, GitError::Failed { output, .. } if output.contains(INDEX_LOCK))
    }
}

impl fmt::Display for GitError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            GitError::Io(error) => write!(formatter, "can't run git: {error}"),
            GitError::Files(error) => error.fmt(formatter),
            GitError::Refused(refusal) => refusal.fmt(formatter),
            GitError::Failed { output, .. } => formatter.write_str(output),
            GitError::TooSlow { command, limit } => write!(
                formatter,
                "{command} took over {} seconds, so tako stopped it",
                limit.as_secs()
            ),
        }
    }
}

impl std::error::Error for GitError {}

#[cfg(test)]
mod program_tests;
#[cfg(test)]
pub mod test_repo;

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::fs;
    use std::os::unix::fs::PermissionsExt;

    use super::test_repo::{self, TestRepo};
    use super::*;

    #[test]
    fn a_failed_call_keeps_gits_message() {
        let folder = tempfile::tempdir().unwrap();
        let error = test_repo::git()
            .read(folder.path(), &["rev-parse", "HEAD"])
            .unwrap_err();
        assert!(error.to_string().contains("not a git repository"));
    }

    #[test]
    fn a_read_asks_no_question_and_takes_no_lock() {
        let folder = tempfile::tempdir().unwrap();
        let program = folder.path().join("git");
        fs::write(
            &program,
            "#!/bin/sh\necho \"$GIT_TERMINAL_PROMPT $SSH_ASKPASS_REQUIRE $GIT_OPTIONAL_LOCKS $PATH $*\"\n",
        )
        .unwrap();
        fs::set_permissions(&program, fs::Permissions::from_mode(0o755)).unwrap();
        let git =
            Git::new(&program, folder.path()).with_search_path(OsString::from("/usr/bin:/bin"));
        let printed = git.read_line(Path::new("/repo"), &["status"]).unwrap();
        assert_eq!(
            printed,
            "0 never 0 /usr/bin:/bin -C /repo -c core.fsmonitor=false status"
        );
    }

    #[test]
    fn a_deadline_ends_reads_and_writes_before_their_own_limit() {
        let repo = TestRepo::with_a_commit();
        let program = repo.path().join("slow-git");
        fs::write(&program, "#!/bin/sh\nsleep 30\n").unwrap();
        fs::set_permissions(&program, fs::Permissions::from_mode(0o755)).unwrap();
        let started = Instant::now();
        let git = Git::new(&program, repo.path()).until(started + Duration::from_millis(200));
        let read = git.read(repo.path(), &["status"]);
        let write = git.write(repo.path(), &["add", "."], CHECKOUT_LIMIT);
        assert!(matches!(read, Err(GitError::TooSlow { .. })));
        assert!(matches!(write, Err(GitError::TooSlow { .. })));
        assert!(started.elapsed() < LOCAL_LIMIT);
    }

    #[test]
    fn an_inherited_repo_is_ignored() {
        let inherited = TestRepo::with_a_commit();
        let repo = TestRepo::with_a_commit();
        let mut command = Command::new(crate::config::GIT);
        command
            .env("GIT_DIR", inherited.path().join(".git"))
            .env("GIT_WORK_TREE", inherited.path());
        ignore_inherited_repo(&mut command);
        let output = command
            .arg("-C")
            .arg(repo.path())
            .args(["rev-parse", "--absolute-git-dir"])
            .output()
            .unwrap();
        let expected = repo.path().canonicalize().unwrap().join(".git");
        assert_eq!(Path::new(&text(&output.stdout)), expected);
    }

    #[test]
    fn every_call_drops_each_variable_git_lists_for_a_repo() {
        let git = test_repo::git();
        let listed = git
            .read_line(Path::new("/"), &["rev-parse", "--local-env-vars"])
            .unwrap();
        let production = git.command(Path::new("/"), &["status"]).unwrap();
        let in_tests = test_repo::git_command(Path::new("/"), &["status"]);
        for command in [&production, &in_tests] {
            for name in listed.lines() {
                assert!(drops(command, name), "{name} reaches git");
            }
        }
    }

    fn drops(command: &Command, name: &str) -> bool {
        command
            .get_envs()
            .any(|(variable, value)| variable == name && value.is_none())
    }

    #[test]
    fn a_locked_index_is_tried_again() {
        let calls = Cell::new(0);
        let result = retry_while_locked(|| {
            calls.set(calls.get() + 1);
            if calls.get() < 3 {
                Err(GitError::Failed {
                    command: "git add".to_string(),
                    exit: Some(128),
                    output: "fatal: Unable to create '/repo/.git/index.lock': File exists."
                        .to_string(),
                })
            } else {
                Ok(())
            }
        });
        assert!(result.is_ok());
        assert_eq!(calls.get(), 3);
    }

    #[test]
    fn worktrees_of_one_repo_share_one_write_lock() {
        let repo = TestRepo::with_a_commit();
        let worktree = repo.path().join("worktree");
        repo.git(&[
            "worktree",
            "add",
            "-q",
            "-b",
            "other",
            &worktree.to_string_lossy(),
        ]);
        let git = test_repo::git();
        assert_eq!(
            git.shared_folder(repo.path()).unwrap(),
            git.shared_folder(&worktree).unwrap()
        );
    }
}
