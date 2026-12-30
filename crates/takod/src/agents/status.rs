use std::collections::BTreeMap;
use std::path::Path;
use std::time::Duration;

use tako_protocol::agent::{Agent, AgentCli, AgentCopy, AgentState};

use super::acp_registry::{Get, ListedAgent};
use super::adapter;
use super::env::AgentEnv;
use super::installed;
use super::load::{Definition, Loaded};
use super::node::{self, Node};
use super::own_agent::{self, Choice, CommandChoice, Copy};
use super::profile::{Attach, CommandStart, NpmStart, Profile, Start};
use super::start::{self, NotReady};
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
            copy: None,
            update: None,
            is_signed_out: false,
            can_sign_in: false,
            copy_bytes: None,
        },
        Loaded::Usable(definition) => {
            let mut agent = describe_usable(home, definition, probe);
            if activity == Activity::Fetching {
                agent.state = AgentState::Fetching;
                agent.reason = None;
            } else if let Some(problem) = problem.filter(|problem| explains(problem, &agent)) {
                agent.details.clone_from(&problem.details);
                agent.state = problem.state;
                agent.reason = Some(problem.reason.clone());
            }
            agent
        }
    }
}

fn explains(problem: &NotReady, agent: &Agent) -> bool {
    problem.state == AgentState::Broken || agent.state == AgentState::NeedsFetch
}

struct Condition {
    state: AgentState,
    reason: Option<String>,
    version: Option<String>,
    copy: Option<AgentCopy>,
}

impl Condition {
    fn refused(not_ready: NotReady, version: Option<String>) -> Condition {
        Condition {
            state: not_ready.state,
            reason: Some(not_ready.reason),
            version,
            copy: None,
        }
    }
}

fn describe_usable(home: &Path, definition: &Definition, probe: &Probe) -> Agent {
    let profile = &definition.profile;
    let condition = match &profile.start {
        Start::Npm(npm) => npm_state(home, &profile.shown_name, npm, probe.env),
        Start::Command(command) => command_state(home, profile, command, probe),
        Start::Installed(agent) => installed_state(home, agent, probe.env),
    };
    Agent {
        name: profile.name.clone(),
        shown_name: profile.shown_name.clone(),
        source: definition.source,
        state: condition.state,
        reason: condition.reason,
        version: condition.version,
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
        copy: condition.copy,
        update: None,
        is_signed_out: false,
        can_sign_in: !profile.sign_in.is_empty(),
        copy_bytes: profile.start.copy_bytes(),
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

fn npm_state(home: &Path, shown_name: &str, npm: &NpmStart, env: &AgentEnv) -> Condition {
    let describe = |state, copy: &Copy| {
        let packaged = adapter::agent_version(home, npm, copy.contents);
        match copy.own_agent.as_ref().map(|own| own.version.clone()) {
            Some(own) => Condition {
                state,
                reason: version_warning(packaged.as_deref(), own.as_deref()),
                version: own,
                copy: Some(AgentCopy::Yours),
            },
            None => Condition {
                state,
                reason: None,
                version: packaged.or_else(|| Some(npm.version.clone())),
                copy: Some(AgentCopy::Takos),
            },
        }
    };
    match own_agent::choose(home, npm, env) {
        Choice::Installed(copy) => describe(ready_with_node(home, env), &copy),
        Choice::NeedsFetch(copy) => describe(AgentState::NeedsFetch, &copy),
        Choice::NoAgent => Condition::refused(start::no_agent(shown_name, npm, env), None),
        Choice::TooOld {
            version: yours,
            oldest,
        } => Condition::refused(start::too_old(&yours, &oldest), Some(yours)),
    }
}

fn ready_with_node(home: &Path, env: &AgentEnv) -> AgentState {
    match node::to_run(home, env) {
        Node::Yours(_) | Node::Takos(_) => AgentState::Ready,
        Node::Missing => AgentState::NeedsFetch,
    }
}

fn command_state(
    home: &Path,
    profile: &Profile,
    command: &CommandStart,
    probe: &Probe,
) -> Condition {
    let takos = |state| Condition {
        state,
        reason: None,
        version: command.version.clone(),
        copy: Some(AgentCopy::Takos),
    };
    match own_agent::choose_command(home, &profile.name, command, probe.env) {
        CommandChoice::Yours(program) => {
            let installed = installed_version(&program, &profile.version_args, probe);
            Condition {
                state: AgentState::Ready,
                reason: version_warning(command.version.as_deref(), installed.as_deref()),
                version: installed,
                copy: Some(AgentCopy::Yours),
            }
        }
        CommandChoice::Takos(copy) if copy.runs_with_node => {
            takos(ready_with_node(home, probe.env))
        }
        CommandChoice::Takos(_) => takos(AgentState::Ready),
        CommandChoice::NeedsFetch => takos(AgentState::NeedsFetch),
        CommandChoice::Nothing => Condition::refused(
            start::no_command(&profile.shown_name, command, probe.env),
            None,
        ),
    }
}

fn installed_state(home: &Path, agent: &ListedAgent, env: &AgentEnv) -> Condition {
    let is_there = installed::is_complete(&installed::folder_of(home, agent));
    let state = match agent.get {
        _ if !is_there => AgentState::NeedsFetch,
        Get::Npm { .. } => ready_with_node(home, env),
        Get::Archive { .. } | Get::Nothing { .. } => AgentState::Ready,
    };
    Condition {
        state,
        reason: None,
        version: Some(agent.version.clone()),
        copy: Some(AgentCopy::Takos),
    }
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
    use crate::agents::installed::tests::install;
    use crate::agents::installer::Job;
    use crate::agents::node::{NODE, NPM};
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
    fn an_adapter_with_no_node_needs_a_fetch() {
        let home = tempfile::tempdir().unwrap();
        let env = AgentEnv::default();
        let npm = npm_start(TARBALL);
        let installer = FakeInstaller::serving(TARBALL);
        adapter::fetch(home.path(), &whole(&npm), &installer, &Job::default()).unwrap();
        let agent = agent(home.path(), &npm_loaded(), &env);
        assert_eq!(agent.state, AgentState::NeedsFetch);
        assert_eq!(agent.shown_name, "Acme Agent");
        assert_eq!(agent.version.as_deref(), Some("1.2.3"));
        assert_eq!(agent.copy, Some(AgentCopy::Takos));
        assert_eq!(agent.modes, [PermissionMode::Ask]);
    }

    #[test]
    fn a_failed_update_leaves_the_agent_ready() {
        let home = tempfile::tempdir().unwrap();
        installed::make_folder(home.path());
        let installed = install(home.path(), "1.0.0");
        let loaded = Loaded::Usable(Box::new(Definition {
            profile: Profile::installed(installed),
            source: AgentSource::Installed,
            lock: None,
        }));
        let failed = NotReady::new(AgentState::NeedsFetch, "github.com gave no answer.");
        let describe = |problem| {
            let env = AgentEnv::default();
            describe(
                home.path(),
                "acme",
                &loaded,
                &env,
                Activity::Idle,
                Some(problem),
            )
        };
        let agent = describe(&failed);
        assert_eq!(agent.state, AgentState::Ready);
        assert_eq!(agent.version.as_deref(), Some("1.0.0"));
        let changed = NotReady::new(AgentState::Broken, "changed on disk");
        assert_eq!(describe(&changed).state, AgentState::Broken);
    }

    #[test]
    fn an_adapter_moves_from_needs_fetch_to_ready() {
        let home = tempfile::tempdir().unwrap();
        let bin = tempfile::tempdir().unwrap();
        script(bin.path(), NODE, "true");
        script(bin.path(), NPM, "true");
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
            &Job::with(env.clone()),
        )
        .unwrap();
        assert_eq!(agent(home.path(), &loaded, &env).state, AgentState::Ready);
    }

    #[test]
    fn a_fetch_shows_as_fetching() {
        let bin = tempfile::tempdir().unwrap();
        script(bin.path(), NODE, "true");
        script(bin.path(), NPM, "true");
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
        script(bin.path(), NPM, "true");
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
