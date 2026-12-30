use std::collections::BTreeMap;
use std::path::Path;
use std::time::Duration;

use tako_protocol::agent::{Agent, AgentCli, AgentState};

use super::adapter::{self, Contents};
use super::env::AgentEnv;
use super::installer;
use super::load::{Definition, Loaded};
use super::own_agent::{self, Choice, Copy};
use super::profile::{Attach, CommandStart, NpmStart, Start};
use super::start::{self, NODE, NotReady};
use super::version::{self, VERSION_LIMIT};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Activity {
    Idle,
    Fetching,
}

pub fn describe(
    home: &Path,
    name: &str,
    loaded: &Loaded,
    env: &AgentEnv,
    activity: Activity,
    problem: Option<&NotReady>,
) -> Agent {
    let probe = Probe {
        env,
        version_limit: VERSION_LIMIT,
    };
    describe_with(home, name, loaded, &probe, activity, problem)
}

struct Probe<'a> {
    env: &'a AgentEnv,
    version_limit: Duration,
}

fn describe_with(
    home: &Path,
    name: &str,
    loaded: &Loaded,
    probe: &Probe,
    activity: Activity,
    problem: Option<&NotReady>,
) -> Agent {
    match loaded {
        Loaded::Broken { source, reason } => Agent {
            name: name.to_string(),
            shown_name: name.to_string(),
            source: *source,
            state: AgentState::Broken,
            reason: Some(reason.clone()),
            version: None,
            modes: Vec::new(),
            models: Vec::new(),
            model_names: BTreeMap::new(),
            grayed_out_models: Vec::new(),
            efforts: Vec::new(),
            attach: None,
            hides_tools: Vec::new(),
            has_sandbox: false,
            details: None,
        },
        Loaded::Usable(definition) => {
            let mut agent = describe_usable(home, definition, probe);
            if activity == Activity::Fetching {
                agent.state = AgentState::Fetching;
                agent.reason = None;
            } else if let Some(problem) = problem.filter(|_| agent.state != AgentState::NeedsNode) {
                agent.details.clone_from(&problem.details);
                agent.state = problem.state;
                agent.reason = Some(problem.reason.clone());
            }
            agent
        }
    }
}

fn describe_usable(home: &Path, definition: &Definition, probe: &Probe) -> Agent {
    let profile = &definition.profile;
    let (state, reason, version) = match &profile.start {
        Start::Npm(npm) => npm_state(home, &profile.shown_name, npm, probe.env),
        Start::Command(command) => {
            command_state(&profile.shown_name, command, &profile.version_args, probe)
        }
    };
    Agent {
        name: profile.name.clone(),
        shown_name: profile.shown_name.clone(),
        source: definition.source,
        state,
        reason,
        version,
        modes: profile.offered_modes(),
        models: Vec::new(),
        model_names: BTreeMap::new(),
        grayed_out_models: Vec::new(),
        efforts: Vec::new(),
        attach: profile.attach.as_ref().map(|attach| cli(attach, probe.env)),
        hides_tools: profile
            .deny
            .as_ref()
            .map(|deny| deny.tools.hidden())
            .unwrap_or_default(),
        has_sandbox: profile.sandbox.is_some(),
        details: None,
    }
}

fn cli(attach: &Attach, env: &AgentEnv) -> AgentCli {
    let command = attach.program();
    AgentCli {
        on_path: env.find(Path::new(command)).is_some(),
        command: command.to_string(),
        note: attach.note.clone(),
    }
}

type State = (AgentState, Option<String>, Option<String>);

fn npm_state(home: &Path, shown_name: &str, npm: &NpmStart, env: &AgentEnv) -> State {
    let version = Some(npm.version.clone());
    let packaged_version =
        |contents| adapter::agent_version(home, npm, contents).or_else(|| version.clone());
    let has_node = [NODE, installer::NPM]
        .iter()
        .all(|program| env.find(Path::new(program)).is_some());
    if !has_node {
        return (
            AgentState::NeedsNode,
            Some(start::needs_node(shown_name, env).reason),
            packaged_version(Contents::WithAgent),
        );
    }
    let describe = |state, copy: &Copy| {
        let packaged = adapter::agent_version(home, npm, copy.contents);
        match copy.own_agent.as_ref().map(|own| own.version.clone()) {
            Some(own) => {
                let warning = version_warning(packaged.as_deref(), own.as_deref());
                (state, warning, own)
            }
            None => (state, None, packaged_version(copy.contents)),
        }
    };
    let refuse = |not_ready: NotReady, version| (not_ready.state, Some(not_ready.reason), version);
    match own_agent::choose(home, npm, env) {
        Choice::Installed(copy) => describe(AgentState::Ready, &copy),
        Choice::NeedsFetch(copy) => describe(AgentState::NeedsFetch, &copy),
        Choice::NoAgent => refuse(start::no_agent(shown_name, npm, env), None),
        Choice::TooOld {
            version: yours,
            oldest,
        } => refuse(start::too_old(&yours, &oldest), Some(yours)),
    }
}

fn command_state(
    shown_name: &str,
    command: &CommandStart,
    version_args: &[String],
    probe: &Probe,
) -> State {
    let program = match start::find_command(shown_name, command, probe.env) {
        Ok(program) => program,
        Err(not_ready) => return (not_ready.state, Some(not_ready.reason), None),
    };
    let installed = installed_version(&program, version_args, probe);
    let warning = version_warning(command.version.as_deref(), installed.as_deref());
    (AgentState::Ready, warning, installed)
}

fn installed_version(program: &Path, version_args: &[String], probe: &Probe) -> Option<String> {
    version::printed_by(program, version_args, &probe.env.path, probe.version_limit)
}

fn version_warning(tested: Option<&str>, installed: Option<&str>) -> Option<String> {
    match (tested, installed) {
        (Some(tested), Some(installed)) if !installed.contains(tested) => {
            Some(format!("Tested with {tested}. You have {installed}."))
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::os::unix::fs::PermissionsExt;

    use tako_protocol::agent::{AgentSource, PermissionMode};

    use super::*;
    use crate::agents::adapter::tests::{FakeInstaller, TARBALL, npm_start, whole};
    use crate::agents::profile;

    const TEST_LIMIT: Duration = Duration::from_secs(60);

    fn script(folder: &Path, name: &str, body: &str) {
        let path = folder.join(name);
        fs::write(&path, format!("#!/bin/sh\n{body}\n")).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
    }

    fn loaded(text: &str) -> Loaded {
        Loaded::Usable(Box::new(Definition {
            profile: profile::parse(Path::new("a.yaml"), text).unwrap(),
            source: AgentSource::Yours,
            lock: None,
        }))
    }

    fn npm_loaded() -> Loaded {
        let npm = npm_start(TARBALL);
        loaded(&format!(
            "name: acme\nshown_name: Acme Agent\nstart:\n    adapter: \"{}\"\n    version: {}\n    sha256: {}\nmodes:\n    option: mode\n    ask: {{ value: default }}\n",
            npm.adapter, npm.version, npm.sha256
        ))
    }

    fn env_of(folder: &Path) -> AgentEnv {
        AgentEnv {
            path: folder.as_os_str().to_os_string(),
            ..AgentEnv::default()
        }
    }

    fn agent(home: &Path, loaded: &Loaded, env: &AgentEnv) -> Agent {
        agent_within(home, loaded, env, TEST_LIMIT)
    }

    fn agent_within(
        home: &Path,
        loaded: &Loaded,
        env: &AgentEnv,
        version_limit: Duration,
    ) -> Agent {
        let probe = Probe { env, version_limit };
        describe_with(home, "acme", loaded, &probe, Activity::Idle, None)
    }

    #[test]
    fn a_command_on_the_path_is_ready_with_its_version() {
        let bin = tempfile::tempdir().unwrap();
        script(bin.path(), "gemini", "echo 'gemini 0.74.1'");
        let loaded = loaded("name: gemini\nstart:\n    command: gemini\n    version: 0.74.1\n");
        let agent = agent(Path::new("/unused"), &loaded, &env_of(bin.path()));
        assert_eq!(agent.state, AgentState::Ready);
        assert_eq!(agent.version.as_deref(), Some("gemini 0.74.1"));
        assert_eq!(agent.reason, None);
    }

    #[test]
    fn warns_when_the_installed_version_differs() {
        let bin = tempfile::tempdir().unwrap();
        script(bin.path(), "gemini", "echo 0.75.0");
        let loaded = loaded("name: gemini\nstart:\n    command: gemini\n    version: 0.74.1\n");
        let agent = agent(Path::new("/unused"), &loaded, &env_of(bin.path()));
        assert_eq!(agent.state, AgentState::Ready);
        assert_eq!(
            agent.reason.as_deref(),
            Some("Tested with 0.74.1. You have 0.75.0.")
        );
    }

    #[test]
    fn a_version_command_that_hangs_shows_no_version() {
        let bin = tempfile::tempdir().unwrap();
        script(bin.path(), "gemini", "echo 0.75.0\nexec /bin/sleep 30");
        let loaded = loaded("name: gemini\nstart:\n    command: gemini\n    version: 0.74.1\n");
        let agent = agent_within(
            Path::new("/unused"),
            &loaded,
            &env_of(bin.path()),
            Duration::from_millis(100),
        );
        assert_eq!(agent.state, AgentState::Ready);
        assert_eq!(agent.version, None);
        assert_eq!(agent.reason, None);
    }

    #[test]
    fn uses_the_profiles_version_args() {
        let bin = tempfile::tempdir().unwrap();
        script(bin.path(), "kiro", "echo \"$1\"");
        let loaded = loaded("name: kiro\nstart:\n    command: kiro\nversion_args: [version]\n");
        let agent = agent(Path::new("/unused"), &loaded, &env_of(bin.path()));
        assert_eq!(agent.version.as_deref(), Some("version"));
    }

    #[test]
    fn a_missing_command_is_not_installed() {
        let loaded = loaded("name: gemini\nstart:\n    command: gemini\n");
        let agent = agent(Path::new("/unused"), &loaded, &AgentEnv::default());
        assert_eq!(agent.state, AgentState::NotInstalled);
    }

    #[test]
    fn an_adapter_with_no_node_needs_node() {
        let agent = agent(Path::new("/unused"), &npm_loaded(), &AgentEnv::default());
        assert_eq!(agent.state, AgentState::NeedsNode);
        assert_eq!(agent.shown_name, "Acme Agent");
        assert_eq!(
            agent.reason.as_deref(),
            Some("Acme Agent needs Node. Install it, then try again.")
        );
        assert_eq!(agent.version.as_deref(), Some("1.2.3"));
        assert_eq!(agent.modes, [PermissionMode::Ask]);
    }

    #[test]
    fn an_adapter_with_no_npm_needs_node() {
        let bin = tempfile::tempdir().unwrap();
        script(bin.path(), NODE, "true");
        let agent = agent(Path::new("/unused"), &npm_loaded(), &env_of(bin.path()));
        assert_eq!(agent.state, AgentState::NeedsNode);
    }

    #[test]
    fn an_adapter_moves_from_needs_fetch_to_ready() {
        let home = tempfile::tempdir().unwrap();
        let bin = tempfile::tempdir().unwrap();
        script(bin.path(), NODE, "true");
        script(bin.path(), installer::NPM, "true");
        let env = env_of(bin.path());
        let loaded = npm_loaded();
        assert_eq!(
            agent(home.path(), &loaded, &env).state,
            AgentState::NeedsFetch
        );
        let npm = npm_start(TARBALL);
        adapter::fetch(
            home.path(),
            &whole(&npm),
            &FakeInstaller::serving(TARBALL),
            &env,
        )
        .unwrap();
        assert_eq!(agent(home.path(), &loaded, &env).state, AgentState::Ready);
    }

    #[test]
    fn a_fetch_shows_as_fetching() {
        let bin = tempfile::tempdir().unwrap();
        script(bin.path(), NODE, "true");
        script(bin.path(), installer::NPM, "true");
        let agent = describe(
            Path::new("/unused"),
            "acme",
            &npm_loaded(),
            &env_of(bin.path()),
            Activity::Fetching,
            None,
        );
        assert_eq!(agent.state, AgentState::Fetching);
    }

    #[test]
    fn a_remembered_problem_shows_its_reason() {
        let bin = tempfile::tempdir().unwrap();
        script(bin.path(), NODE, "true");
        script(bin.path(), installer::NPM, "true");
        let problem = NotReady {
            state: AgentState::Broken,
            reason: "changed on disk".to_string(),
            details: None,
        };
        let agent = describe(
            Path::new("/unused"),
            "acme",
            &npm_loaded(),
            &env_of(bin.path()),
            Activity::Idle,
            Some(&problem),
        );
        assert_eq!(agent.state, AgentState::Broken);
        assert_eq!(agent.reason.as_deref(), Some("changed on disk"));
    }

    #[test]
    fn a_broken_profile_is_broken_with_its_reason() {
        let loaded = Loaded::Broken {
            source: AgentSource::Yours,
            reason: "bad.yaml, line 2, column 8: oops".to_string(),
        };
        let agent = describe(
            Path::new("/unused"),
            "bad",
            &loaded,
            &AgentEnv::default(),
            Activity::Idle,
            None,
        );
        assert_eq!(agent.name, "bad");
        assert_eq!(agent.shown_name, "bad");
        assert_eq!(agent.state, AgentState::Broken);
    }
}
