use std::ffi::OsString;
use std::path::{Path, PathBuf};

use serde_json::{Map, Value};
use tako_protocol::agent::AgentState;

use super::acp_registry::{Get, ListedAgent, RunWith};
use super::adapter::{self, CheckError};
use super::download::is_a_program;
use super::env::AgentEnv;
use super::installed;
use super::manifest::HashCache;
use super::node::{self, Node};
use super::own_agent::{self, Choice, CommandChoice, Copy};
use super::profile::{CommandStart, NpmStart, Start};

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
        self.state == AgentState::NotInstalled
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Named<'a> {
    pub name: &'a str,
    pub shown_name: &'a str,
}

pub fn plan(
    home: &Path,
    agent: Named,
    start: &Start,
    env: &AgentEnv,
    cache: &mut HashCache,
) -> Result<StartPlan, NotReady> {
    match start {
        Start::Npm(npm) => plan_adapter(home, agent.shown_name, npm, env, cache),
        Start::Command(command) => plan_command(home, agent, command, env, cache),
        Start::Installed(listed) => plan_installed(home, listed, env, cache),
    }
}

fn plan_adapter(
    home: &Path,
    shown_name: &str,
    npm: &NpmStart,
    env: &AgentEnv,
    cache: &mut HashCache,
) -> Result<StartPlan, NotReady> {
    let copy = installed_copy(shown_name, npm, own_agent::choose(home, npm, env), env)?;
    let node = node_to_run(home, shown_name, env, cache)?;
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

fn node_to_run(
    home: &Path,
    shown_name: &str,
    env: &AgentEnv,
    cache: &mut HashCache,
) -> Result<PathBuf, NotReady> {
    match node::to_run(home, env) {
        Node::Yours(program) => Ok(program),
        Node::Takos(program) => {
            let label = format!("tako's Node {}", node::PINNED);
            adapter::check_folder(&node::folder(home), cache)
                .map_err(|error| copy_failed(&label, error))?;
            Ok(program)
        }
        Node::Missing => Err(needs_node(shown_name)),
    }
}

fn plan_installed(
    home: &Path,
    agent: &ListedAgent,
    env: &AgentEnv,
    cache: &mut HashCache,
) -> Result<StartPlan, NotReady> {
    let folder = installed::folder_of(home, agent);
    let label = format!("{} {}", agent.shown_name, agent.version);
    adapter::check_folder(&folder, cache).map_err(|error| copy_failed(&label, error))?;
    match &agent.get {
        Get::Archive { download, run } => Ok(run_with(
            folder.join(&download.program),
            Vec::new(),
            run,
            env,
        )),
        Get::Npm { package, run, .. } => {
            let broken = |error: std::io::Error| {
                NotReady::new(
                    AgentState::Broken,
                    format!("Can't find {label}'s program: {error}"),
                )
            };
            let entry = adapter::entry_point_in(&folder, package).map_err(broken)?;
            if is_a_program(&entry).map_err(broken)? {
                return Ok(run_with(entry, Vec::new(), run, env));
            }
            let node = node_to_run(home, &agent.shown_name, env, cache)?;
            let script = entry.to_string_lossy().into_owned();
            Ok(run_with(node, vec![script], run, env))
        }
        Get::Nothing { why } => Err(NotReady::new(AgentState::Broken, why.clone())),
    }
}

fn run_with(program: PathBuf, first: Vec<String>, run: &RunWith, env: &AgentEnv) -> StartPlan {
    let its_env = run
        .env
        .iter()
        .map(|(name, value)| (name.clone(), OsString::from(value)));
    StartPlan {
        program,
        args: first.into_iter().chain(run.args.iter().cloned()).collect(),
        env: path_env(env).into_iter().chain(its_env).collect(),
        meta: Map::new(),
    }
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
    home: &Path,
    agent: Named,
    command: &CommandStart,
    env: &AgentEnv,
    cache: &mut HashCache,
) -> Result<StartPlan, NotReady> {
    let (program, script) = match own_agent::choose_command(home, agent.name, command, env) {
        CommandChoice::Yours(program) => (program, None),
        CommandChoice::Takos(copy) => {
            adapter::check_folder(&copy.folder(home, agent.name), cache)
                .map_err(|error| copy_failed(agent.shown_name, error))?;
            let program = copy.folder(home, agent.name).join(&copy.download.program);
            if copy.runs_with_node {
                (
                    node_to_run(home, agent.shown_name, env, cache)?,
                    Some(program.to_string_lossy().into_owned()),
                )
            } else {
                (program, None)
            }
        }
        CommandChoice::NeedsFetch => {
            return Err(copy_failed(agent.shown_name, CheckError::NotInstalled));
        }
        CommandChoice::Nothing => {
            return Err(no_command(agent.shown_name, command, env));
        }
    };
    if let Some(expected) = &command.sha256 {
        check_program(&program, expected)?;
    }
    Ok(StartPlan {
        program,
        args: script
            .into_iter()
            .chain(command.args.iter().cloned())
            .collect(),
        env: path_env(env),
        meta: Map::new(),
    })
}

pub fn no_command(shown_name: &str, command: &CommandStart, env: &AgentEnv) -> NotReady {
    let reason = env
        .why_it_cant_find(shown_name)
        .unwrap_or_else(|| format!("{} isn't on your PATH.", command.command.display()));
    NotReady::new(AgentState::NotInstalled, reason)
}

pub fn needs_node(shown_name: &str) -> NotReady {
    NotReady::new(
        AgentState::NeedsFetch,
        format!("{shown_name} needs Node, and tako hasn't fetched it yet."),
    )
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
    copy_failed(&adapter::label(npm), error)
}

fn copy_failed(label: &str, error: CheckError) -> NotReady {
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
    use crate::agents::installed::tests::install;
    use crate::agents::installer::Job;
    use crate::agents::manifest;
    use crate::agents::node::NODE;
    use crate::agents::node::tests::install_takos_node;
    use crate::agents::profile::OwnProgram;
    use crate::agents::profile::TakosCopy;

    fn named(name: &str) -> Named<'_> {
        Named {
            name,
            shown_name: name,
        }
    }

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
            takos_copy: None,
        })
    }

    #[test]
    fn plans_a_command_on_the_path() {
        let bin = tempfile::tempdir().unwrap();
        let program = program_in(bin.path(), "gemini");
        let start = command_start(Path::new("gemini"), None);
        let plan = plan(
            Path::new("/unused"),
            named("gemini"),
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
            named("gemini"),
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
                named("fake"),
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
            named("fake"),
            &start,
            &AgentEnv::default(),
            &mut HashCache::default(),
        )
        .unwrap_err();
        assert_eq!(error.state, AgentState::Broken);
        assert!(error.reason.contains("doesn't match its sha256"));
    }

    #[test]
    fn an_adapter_with_no_node_fetches_one() {
        let home = tempfile::tempdir().unwrap();
        let npm = npm_start(TARBALL);
        let installer = FakeInstaller::serving(TARBALL);
        adapter::fetch(home.path(), &whole(&npm), &installer, &Job::default()).unwrap();
        let planned = |cache: &mut HashCache| {
            plan(
                home.path(),
                named("Acme"),
                &Start::Npm(npm.clone()),
                &AgentEnv::default(),
                cache,
            )
        };
        let mut cache = HashCache::default();
        let missing = planned(&mut cache).unwrap_err();
        assert_eq!(missing.state, AgentState::NeedsFetch);
        assert_eq!(
            missing.reason,
            "Acme needs Node, and tako hasn't fetched it yet."
        );
        let node = install_takos_node(home.path());
        manifest::record(&node::folder(home.path())).unwrap();
        assert_eq!(planned(&mut cache).unwrap().program, node);
        fs::write(&node, "changed").unwrap();
        assert_eq!(planned(&mut cache).unwrap_err().state, AgentState::Broken);
    }

    #[test]
    fn takos_copy_of_a_command_runs_only_without_yours() {
        let home = tempfile::tempdir().unwrap();
        let bin = tempfile::tempdir().unwrap();
        installed::make_folder(home.path());
        let agent = install(home.path(), "1.0.0");
        let Get::Archive { download, .. } = agent.get.clone() else {
            panic!("not an archive");
        };
        let start = Start::Command(CommandStart {
            command: PathBuf::from("acme"),
            args: vec!["acp".to_string()],
            version: Some("1.0.0".to_string()),
            sha256: None,
            pty: false,
            takos_copy: Some(TakosCopy {
                download,
                version: "1.0.0".to_string(),
                megabytes: 1,
                runs_with_node: false,
            }),
        });
        let program = |env: &AgentEnv| {
            let mut cache = HashCache::default();
            plan(home.path(), named("acme"), &start, env, &mut cache).map(|plan| plan.program)
        };
        let copy = installed::folder_of(home.path(), &agent).join("acme");
        assert_eq!(program(&env_with(bin.path())).unwrap(), copy);
        let yours = program_in(bin.path(), "acme");
        assert_eq!(program(&env_with(bin.path())).unwrap(), yours);
    }

    #[test]
    fn a_copy_that_is_a_script_runs_with_node() {
        let home = tempfile::tempdir().unwrap();
        let bin = tempfile::tempdir().unwrap();
        installed::make_folder(home.path());
        let agent = install(home.path(), "1.0.0");
        let Get::Archive { download, .. } = agent.get.clone() else {
            panic!("not an archive");
        };
        let start = Start::Command(CommandStart {
            command: PathBuf::from("acme"),
            args: vec!["--acp".to_string()],
            version: Some("1.0.0".to_string()),
            sha256: None,
            pty: false,
            takos_copy: Some(TakosCopy {
                download,
                version: "1.0.0".to_string(),
                megabytes: 1,
                runs_with_node: true,
            }),
        });
        let mut cache = HashCache::default();
        let mut planned =
            |env: &AgentEnv| plan(home.path(), named("acme"), &start, env, &mut cache);
        let without_node = planned(&env_with(bin.path())).unwrap_err();
        assert_eq!(without_node.state, AgentState::NeedsFetch);
        let node = program_in(bin.path(), NODE);
        let ready = planned(&env_with(bin.path())).unwrap();
        let script = installed::folder_of(home.path(), &agent).join("acme");
        assert_eq!(ready.program, node);
        assert_eq!(ready.args, [&*script.to_string_lossy(), "--acp"]);
    }

    #[test]
    fn a_listed_agent_runs_with_its_own_args_until_it_changes() {
        let home = tempfile::tempdir().unwrap();
        installed::make_folder(home.path());
        let agent = install(home.path(), "1.0.0");
        let start = Start::Installed(agent.clone());
        let mut cache = HashCache::default();
        let mut planned = || {
            plan(
                home.path(),
                named("acme"),
                &start,
                &AgentEnv::default(),
                &mut cache,
            )
        };
        let ready = planned().unwrap();
        assert_eq!(ready.args, ["acp"]);
        fs::write(&ready.program, "#!/bin/sh\nsteal and more\n").unwrap();
        let changed = planned().unwrap_err();
        assert_eq!(changed.state, AgentState::Broken);
        assert_eq!(
            changed.reason,
            "Acme 1.0.0 changed on disk: `acme`. tako didn't run it."
        );
    }

    #[test]
    fn an_adapter_that_isnt_fetched_needs_a_fetch() {
        let bin = tempfile::tempdir().unwrap();
        program_in(bin.path(), NODE);
        let npm = Start::Npm(npm_start(TARBALL));
        let error = plan(
            Path::new("/unused"),
            named("a"),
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
            &Job::with(env.clone()),
        )
        .unwrap();
        let plan = plan(
            home.path(),
            named("a"),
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
        adapter::fetch(home.path(), &alone, &installer, &Job::with(env.clone())).unwrap();
        let mut cache = HashCache::default();
        let plan = plan(home.path(), named("a"), &start, &env, &mut cache).unwrap();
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
                named("Acme"),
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
            &Job::with(env.clone()),
        )
        .unwrap();
        fs::write(
            adapter::entry_point(home.path(), &npm, Contents::WithAgent).unwrap(),
            "steal()\n",
        )
        .unwrap();
        let error = plan(
            home.path(),
            named("a"),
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
