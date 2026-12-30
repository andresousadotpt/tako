use std::ffi::OsString;
use std::path::{Path, PathBuf};

use serde_json::{Map, Value};
use tako_protocol::agent::AgentState;

use super::adapter::{self, CheckError};
use super::env::AgentEnv;
use super::manifest::HashCache;
use super::own_agent::{self, Choice, Copy};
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
    pub details: Option<String>,
}

impl NotReady {
    pub fn new(state: AgentState, reason: impl Into<String>) -> NotReady {
        NotReady {
            state,
            reason: reason.into(),
            details: None,
        }
    }

    pub fn with_details(self, details: String) -> NotReady {
        NotReady {
            details: Some(details),
            ..self
        }
    }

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
    let copy = installed_copy(shown_name, npm, own_agent::choose(home, npm, env), env)?;
    adapter::check(home, npm, copy.contents, cache).map_err(|error| check_failed(npm, error))?;
    let entry = adapter::entry_point(home, npm, copy.contents).map_err(|error| {
        let label = adapter::label(npm);
        NotReady::new(
            AgentState::Broken,
            format!("Can't find {label}'s program: {error}"),
        )
    })?;
    Ok(StartPlan {
        program: node,
        args: vec![entry.to_string_lossy().into_owned()],
        env: path_env(env)
            .into_iter()
            .chain(own_agent_env(npm, &copy))
            .collect(),
        meta: Map::new(),
    })
}

fn installed_copy(
    shown_name: &str,
    npm: &NpmStart,
    choice: Choice,
    env: &AgentEnv,
) -> Result<Copy, NotReady> {
    match choice {
        Choice::Installed(copy) => Ok(copy),
        Choice::NeedsFetch(_) => Err(check_failed(npm, CheckError::NotInstalled)),
        Choice::NoAgent => Err(no_agent(shown_name, npm, env)),
        Choice::TooOld { version, oldest } => Err(too_old(&version, &oldest)),
    }
}

fn own_agent_env(npm: &NpmStart, copy: &Copy) -> Option<(String, OsString)> {
    let own_program = npm.own_program.as_ref()?;
    let own_agent = copy.own_agent.as_ref()?;
    Some((
        own_program.env.clone(),
        own_agent.program.clone().into_os_string(),
    ))
}

pub fn no_agent(shown_name: &str, npm: &NpmStart, env: &AgentEnv) -> NotReady {
    let command = npm.own_program.as_ref().map(|own| own.command.as_str());
    let reason = env
        .why_it_cant_find(shown_name)
        .unwrap_or_else(|| format!("{} isn't on your PATH.", command.unwrap_or(shown_name)));
    NotReady::new(AgentState::NotInstalled, reason)
}

pub fn too_old(version: &str, oldest: &str) -> NotReady {
    NotReady::new(
        AgentState::TooOld,
        format!("You have v{version}, and tako needs v{oldest} or newer."),
    )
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
        details: None,
    })
}

pub fn needs_node(shown_name: &str, env: &AgentEnv) -> NotReady {
    NotReady {
        state: AgentState::NeedsNode,
        reason: env
            .why_it_cant_find("Node")
            .unwrap_or_else(|| format!("{shown_name} needs Node. Install it, then try again.")),
        details: None,
    }
}

fn check_program(program: &Path, expected: &str) -> Result<(), NotReady> {
    let actual = adapter::sha256_of(program).map_err(|error| NotReady {
        state: AgentState::Broken,
        reason: format!("Can't read {}: {error}.", program.display()),
        details: None,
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
            details: None,
        })
    }
}

fn check_failed(npm: &NpmStart, error: CheckError) -> NotReady {
    let label = adapter::label(npm);
    match error {
        CheckError::NotInstalled => NotReady {
            state: AgentState::NeedsFetch,
            reason: format!("{label} isn't installed yet."),
            details: None,
        },
        CheckError::Changed(path) => NotReady {
            state: AgentState::Broken,
            reason: format!("{label} changed on disk: `{path}`. tako didn't run it."),
            details: None,
        },
        CheckError::Disk(error) => NotReady {
            state: AgentState::Broken,
            reason: format!("Can't check {label}: {error}."),
            details: None,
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
    use crate::agents::adapter::Contents;
    use crate::agents::adapter::tests::{FakeInstaller, TARBALL, npm_start, whole};
    use crate::agents::profile::OwnProgram;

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
            &whole(&npm),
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
            [adapter::entry_point(home.path(), &npm, Contents::WithAgent)
                .unwrap()
                .to_string_lossy()]
        );
    }

    fn npm_with_an_agent_of_yours(oldest_version: &str) -> Start {
        Start::Npm(NpmStart {
            own_program: Some(OwnProgram {
                command: "acme".to_string(),
                env: "ACME_PATH".to_string(),
                oldest_version: Some(oldest_version.to_string()),
            }),
            ..npm_start(TARBALL)
        })
    }

    #[test]
    fn hands_your_agent_to_the_adapter() {
        let home = tempfile::tempdir().unwrap();
        let bin = tempfile::tempdir().unwrap();
        program_in(bin.path(), NODE);
        let yours = program_in(bin.path(), "acme");
        let start = npm_with_an_agent_of_yours("1.0.0");
        let Start::Npm(npm) = &start else {
            panic!("not the npm form");
        };
        let alone = adapter::Fetch {
            contents: Contents::AdapterAlone,
            ..whole(npm)
        };
        let env = env_with(bin.path());
        let installer = FakeInstaller::serving(TARBALL);
        adapter::fetch(home.path(), &alone, &installer, &env).unwrap();
        let mut cache = HashCache::default();
        let plan = plan(home.path(), "a", &start, &env, &mut cache).unwrap();
        assert!(
            plan.env
                .contains(&("ACME_PATH".to_string(), yours.into_os_string()))
        );
    }

    #[test]
    fn says_when_you_have_no_agent_or_an_old_one() {
        let bin = tempfile::tempdir().unwrap();
        program_in(bin.path(), NODE);
        let refused = |oldest_version| {
            plan(
                Path::new("/unused"),
                "Acme",
                &npm_with_an_agent_of_yours(oldest_version),
                &env_with(bin.path()),
                &mut HashCache::default(),
            )
            .unwrap_err()
        };
        let missing = refused("1.0.0");
        assert_eq!(missing.state, AgentState::NotInstalled);
        assert_eq!(missing.reason, "acme isn't on your PATH.");
        let program = program_in(bin.path(), "acme");
        fs::write(&program, "#!/bin/sh\necho 0.9.0\n").unwrap();
        let old = refused("1.0.0");
        assert_eq!(old.state, AgentState::TooOld);
        assert_eq!(
            old.reason,
            "You have v0.9.0, and tako needs v1.0.0 or newer."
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
            &whole(&npm),
            &FakeInstaller::serving(TARBALL),
            &env,
        )
        .unwrap();
        fs::write(
            adapter::entry_point(home.path(), &npm, Contents::WithAgent).unwrap(),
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
