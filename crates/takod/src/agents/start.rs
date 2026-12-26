use std::ffi::OsString;
use std::path::{Path, PathBuf};

use serde_json::{Map, Value};
use tako_protocol::agent::AgentState;

use super::adapter::{self, CheckError};
use super::env::AgentEnv;
use super::manifest::HashCache;
use super::profile::{CommandStart, NpmStart, Start};

pub const NODE: &str = "node";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StartPlan {
    pub program: PathBuf,
    pub args: Vec<String>,
    pub env: Vec<(String, OsString)>,
    pub meta: Map<String, Value>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NotReady {
    pub state: AgentState,
    pub reason: String,
}

impl NotReady {
    pub fn lacks_a_program(&self) -> bool {
        matches!(self.state, AgentState::NotInstalled | AgentState::NeedsNode)
    }
}

pub fn plan(
    home: &Path,
    shown_name: &str,
    start: &Start,
    env: &AgentEnv,
    cache: &mut HashCache,
) -> Result<StartPlan, NotReady> {
    match start {
        Start::Npm(npm) => plan_adapter(home, shown_name, npm, env, cache),
        Start::Command(command) => plan_command(shown_name, command, env),
    }
}

fn plan_adapter(
    home: &Path,
    shown_name: &str,
    npm: &NpmStart,
    env: &AgentEnv,
    cache: &mut HashCache,
) -> Result<StartPlan, NotReady> {
    let node = env
        .find(Path::new(NODE))
        .ok_or_else(|| needs_node(shown_name, env))?;
    adapter::check(home, npm, cache).map_err(|error| check_failed(npm, error))?;
    let entry = adapter::entry_point(home, npm).map_err(|error| NotReady {
        state: AgentState::Broken,
        reason: format!("Can't find {}'s program: {error}", adapter::label(npm)),
    })?;
    Ok(StartPlan {
        program: node,
        args: vec![entry.to_string_lossy().into_owned()],
        env: path_env(env),
        meta: Map::new(),
    })
}

fn plan_command(
    shown_name: &str,
    command: &CommandStart,
    env: &AgentEnv,
) -> Result<StartPlan, NotReady> {
    let program = find_command(shown_name, command, env)?;
    if let Some(expected) = &command.sha256 {
        check_program(&program, expected)?;
    }
    Ok(StartPlan {
        program,
        args: command.args.clone(),
        env: path_env(env),
        meta: Map::new(),
    })
}

pub fn find_command(
    shown_name: &str,
    command: &CommandStart,
    env: &AgentEnv,
) -> Result<PathBuf, NotReady> {
    env.find(&command.command).ok_or_else(|| NotReady {
        state: AgentState::NotInstalled,
        reason: env
            .why_it_cant_find(shown_name)
            .unwrap_or_else(|| format!("{} isn't on your PATH.", command.command.display())),
    })
}

pub fn needs_node(shown_name: &str, env: &AgentEnv) -> NotReady {
    NotReady {
        state: AgentState::NeedsNode,
        reason: env
            .why_it_cant_find("Node")
            .unwrap_or_else(|| format!("{shown_name} needs Node. Install it, then try again.")),
    }
}

fn check_program(program: &Path, expected: &str) -> Result<(), NotReady> {
    let actual = adapter::sha256_of(program).map_err(|error| NotReady {
        state: AgentState::Broken,
        reason: format!("Can't read {}: {error}.", program.display()),
    })?;
    if actual == expected {
        Ok(())
    } else {
        Err(NotReady {
            state: AgentState::Broken,
            reason: format!(
                "{} doesn't match its sha256 in the profile. tako didn't run it.",
                program.display()
            ),
        })
    }
}

fn check_failed(npm: &NpmStart, error: CheckError) -> NotReady {
    let label = adapter::label(npm);
    match error {
        CheckError::NotInstalled => NotReady {
            state: AgentState::NeedsFetch,
            reason: format!("{label} isn't installed yet."),
        },
        CheckError::Changed(path) => NotReady {
            state: AgentState::Broken,
            reason: format!("{label} changed on disk: `{path}`. tako didn't run it."),
        },
        CheckError::Disk(error) => NotReady {
            state: AgentState::Broken,
            reason: format!("Can't check {label}: {error}."),
        },
    }
}

fn path_env(env: &AgentEnv) -> Vec<(String, OsString)> {
    vec![("PATH".to_string(), env.path.clone())]
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::os::unix::fs::PermissionsExt;

    use super::*;
    use crate::agents::adapter::tests::{FakeInstaller, TARBALL, npm_start};

    fn program_in(folder: &Path, name: &str) -> PathBuf {
        let path = folder.join(name);
        fs::write(&path, "#!/bin/sh\n").unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
        path
    }

    fn env_with(folder: &Path) -> AgentEnv {
        AgentEnv {
            path: folder.as_os_str().to_os_string(),
            ..AgentEnv::default()
        }
    }

    fn command_start(command: &Path, sha256: Option<String>) -> Start {
        Start::Command(CommandStart {
            command: command.to_path_buf(),
            args: vec!["--acp".to_string()],
            version: None,
            sha256,
            pty: false,
        })
    }

    #[test]
    fn plans_a_command_on_the_path() {
        let bin = tempfile::tempdir().unwrap();
        let program = program_in(bin.path(), "gemini");
        let start = command_start(Path::new("gemini"), None);
        let plan = plan(
            Path::new("/unused"),
            "gemini",
            &start,
            &env_with(bin.path()),
            &mut HashCache::default(),
        )
        .unwrap();
        assert_eq!(plan.program, program);
        assert_eq!(plan.args, ["--acp"]);
        assert_eq!(
            plan.env,
            [("PATH".to_string(), bin.path().as_os_str().to_os_string())]
        );
    }

    #[test]
    fn a_missing_command_is_not_installed() {
        let start = command_start(Path::new("gemini"), None);
        let error = plan(
            Path::new("/unused"),
            "gemini",
            &start,
            &AgentEnv::default(),
            &mut HashCache::default(),
        )
        .unwrap_err();
        assert_eq!(error.state, AgentState::NotInstalled);
    }

    #[test]
    fn a_command_with_a_matching_checksum_runs() {
        let bin = tempfile::tempdir().unwrap();
        let program = program_in(bin.path(), "fake");
        let sha256 = adapter::sha256_of(&program).unwrap();
        let start = command_start(&program, Some(sha256));
        assert!(
            plan(
                Path::new("/unused"),
                "fake",
                &start,
                &AgentEnv::default(),
                &mut HashCache::default()
            )
            .is_ok()
        );
    }

    #[test]
    fn a_changed_command_doesnt_run() {
        let bin = tempfile::tempdir().unwrap();
        let program = program_in(bin.path(), "fake");
        let start = command_start(&program, Some("0".repeat(64)));
        let error = plan(
            Path::new("/unused"),
            "fake",
            &start,
            &AgentEnv::default(),
            &mut HashCache::default(),
        )
        .unwrap_err();
        assert_eq!(error.state, AgentState::Broken);
        assert!(error.reason.contains("doesn't match its sha256"));
    }

    #[test]
    fn an_adapter_needs_node() {
        let npm = Start::Npm(npm_start(TARBALL));
        let error = plan(
            Path::new("/unused"),
            "claude-code",
            &npm,
            &AgentEnv::default(),
            &mut HashCache::default(),
        )
        .unwrap_err();
        assert_eq!(error.state, AgentState::NeedsNode);
        assert_eq!(
            error.reason,
            "claude-code needs Node. Install it, then try again."
        );
    }

    #[test]
    fn an_adapter_that_isnt_fetched_needs_a_fetch() {
        let bin = tempfile::tempdir().unwrap();
        program_in(bin.path(), NODE);
        let npm = Start::Npm(npm_start(TARBALL));
        let error = plan(
            Path::new("/unused"),
            "a",
            &npm,
            &env_with(bin.path()),
            &mut HashCache::default(),
        )
        .unwrap_err();
        assert_eq!(error.state, AgentState::NeedsFetch);
    }

    #[test]
    fn runs_an_installed_adapter_with_node() {
        let home = tempfile::tempdir().unwrap();
        let bin = tempfile::tempdir().unwrap();
        let node = program_in(bin.path(), NODE);
        let npm = npm_start(TARBALL);
        let env = env_with(bin.path());
        adapter::fetch(
            home.path(),
            &npm,
            None,
            &FakeInstaller::serving(TARBALL),
            &env,
        )
        .unwrap();
        let plan = plan(
            home.path(),
            "a",
            &Start::Npm(npm.clone()),
            &env,
            &mut HashCache::default(),
        )
        .unwrap();
        assert_eq!(plan.program, node);
        assert_eq!(
            plan.args,
            [adapter::entry_point(home.path(), &npm)
                .unwrap()
                .to_string_lossy()]
        );
    }

    #[test]
    fn a_changed_adapter_file_doesnt_run_and_is_named() {
        let home = tempfile::tempdir().unwrap();
        let bin = tempfile::tempdir().unwrap();
        program_in(bin.path(), NODE);
        let npm = npm_start(TARBALL);
        let env = env_with(bin.path());
        adapter::fetch(
            home.path(),
            &npm,
            None,
            &FakeInstaller::serving(TARBALL),
            &env,
        )
        .unwrap();
        fs::write(
            adapter::entry_point(home.path(), &npm).unwrap(),
            "steal()\n",
        )
        .unwrap();
        let error = plan(
            home.path(),
            "a",
            &Start::Npm(npm),
            &env,
            &mut HashCache::default(),
        )
        .unwrap_err();
        assert_eq!(error.state, AgentState::Broken);
        assert_eq!(
            error.reason,
            "agent-acp 1.2.3 changed on disk: `node_modules/@acme/agent-acp/dist/index.js`. tako didn't run it."
        );
    }
}
