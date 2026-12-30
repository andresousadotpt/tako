use std::path::{Path, PathBuf};

use super::adapter::{self, Contents};
use super::download;
use super::env::AgentEnv;
use super::installed;
use super::profile::{CommandStart, DEFAULT_VERSION_ARGS, NpmStart, OwnProgram, TakosCopy};
use super::version;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OwnAgent {
    pub program: PathBuf,
    pub version: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Copy {
    pub contents: Contents,
    pub own_agent: Option<OwnAgent>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Choice {
    Installed(Copy),
    NeedsFetch(Copy),
    NoAgent,
    TooOld { version: String, oldest: String },
}

impl Choice {
    pub fn to_fetch(&self) -> Contents {
        match self {
            Choice::Installed(copy) | Choice::NeedsFetch(copy) => copy.contents,
            Choice::NoAgent | Choice::TooOld { .. } => Contents::WithAgent,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CommandChoice {
    Yours(PathBuf),
    Takos(PathBuf),
    NeedsFetch,
    Nothing,
}

pub fn choose_command(
    home: &Path,
    name: &str,
    command: &CommandStart,
    env: &AgentEnv,
) -> CommandChoice {
    if let Some(yours) = env.find(&command.command) {
        return CommandChoice::Yours(yours);
    }
    match &command.takos_copy {
        Some(copy) if installed::is_complete(&copy.folder(home, name)) => {
            CommandChoice::Takos(copy.folder(home, name))
        }
        Some(_) if installed::has_a_copy(home, name) => CommandChoice::NeedsFetch,
        _ => CommandChoice::Nothing,
    }
}

impl TakosCopy {
    pub fn folder(&self, home: &Path, name: &str) -> PathBuf {
        download::folder(home, name, &self.version)
    }
}

enum Found {
    Usable(OwnAgent),
    TooOld { version: String, oldest: String },
    Nothing,
}

pub fn choose(home: &Path, npm: &NpmStart, env: &AgentEnv) -> Choice {
    let is_installed = |contents| adapter::is_installed(home, npm, contents);
    let takos_copy = Copy {
        contents: Contents::WithAgent,
        own_agent: None,
    };
    let Some(own_program) = &npm.own_program else {
        return if is_installed(Contents::WithAgent) {
            Choice::Installed(takos_copy)
        } else {
            Choice::NeedsFetch(takos_copy)
        };
    };
    match find(own_program, env) {
        Found::Usable(own_agent) => {
            let with = |contents| Copy {
                contents,
                own_agent: Some(own_agent.clone()),
            };
            [Contents::AdapterAlone, Contents::WithAgent]
                .into_iter()
                .find(|contents| is_installed(*contents))
                .map_or_else(
                    || Choice::NeedsFetch(with(Contents::AdapterAlone)),
                    |contents| Choice::Installed(with(contents)),
                )
        }
        _ if is_installed(Contents::WithAgent) => Choice::Installed(takos_copy),
        _ if adapter::has_an_older_copy(home, npm) => Choice::NeedsFetch(takos_copy),
        Found::TooOld { version, oldest } => Choice::TooOld { version, oldest },
        Found::Nothing => Choice::NoAgent,
    }
}

fn find(own_program: &OwnProgram, env: &AgentEnv) -> Found {
    let Some(program) = env.find(Path::new(&own_program.command)) else {
        return Found::Nothing;
    };
    let args = DEFAULT_VERSION_ARGS.map(String::from);
    let version = version::printed_by(&program, &args, &env.path, version::VERSION_LIMIT)
        .and_then(|printed| version::number_in(&printed));
    match (version, &own_program.oldest_version) {
        (Some(version), Some(oldest)) if version::is_older(&version, oldest) => Found::TooOld {
            version,
            oldest: oldest.clone(),
        },
        (version, _) => Found::Usable(OwnAgent { program, version }),
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::os::unix::fs::PermissionsExt;

    use super::*;
    use crate::agents::adapter::tests::{FakeInstaller, TARBALL, npm_start};
    use crate::agents::installer::Job;

    struct Mac {
        home: tempfile::TempDir,
        bin: tempfile::TempDir,
        npm: NpmStart,
    }

    impl Mac {
        fn with(printed_version: Option<&str>) -> Mac {
            let mac = Mac {
                home: tempfile::tempdir().unwrap(),
                bin: tempfile::tempdir().unwrap(),
                npm: NpmStart {
                    own_program: Some(OwnProgram {
                        command: "acme".to_string(),
                        env: "ACME_PATH".to_string(),
                        oldest_version: Some("2.0.0".to_string()),
                    }),
                    ..npm_start(TARBALL)
                },
            };
            if let Some(printed) = printed_version {
                let program = mac.bin.path().join("acme");
                fs::write(&program, format!("#!/bin/sh\necho '{printed}'\n")).unwrap();
                fs::set_permissions(&program, fs::Permissions::from_mode(0o755)).unwrap();
            }
            mac
        }

        fn env(&self) -> AgentEnv {
            AgentEnv {
                path: self.bin.path().as_os_str().to_os_string(),
                ..AgentEnv::default()
            }
        }

        fn install(&self, contents: Contents) {
            let installer = FakeInstaller::serving(TARBALL);
            let what = adapter::Fetch {
                npm: &self.npm,
                lock: None,
                contents,
            };
            adapter::fetch(self.home.path(), &what, &installer, &Job::with(self.env())).unwrap();
        }

        fn choice(&self) -> Choice {
            choose(self.home.path(), &self.npm, &self.env())
        }

        fn copy_with_yours(&self, contents: Contents) -> Copy {
            Copy {
                contents,
                own_agent: Some(OwnAgent {
                    program: self.bin.path().join("acme"),
                    version: Some("2.1.0".to_string()),
                }),
            }
        }
    }

    const TAKOS_COPY: Copy = Copy {
        contents: Contents::WithAgent,
        own_agent: None,
    };

    #[test]
    fn your_agent_needs_only_the_adapter() {
        let mac = Mac::with(Some("acme 2.1.0"));
        let alone = mac.copy_with_yours(Contents::AdapterAlone);
        assert_eq!(mac.choice(), Choice::NeedsFetch(alone.clone()));
        mac.install(Contents::AdapterAlone);
        assert_eq!(mac.choice(), Choice::Installed(alone));
    }

    #[test]
    fn your_agent_wins_over_takos_copy() {
        let mac = Mac::with(Some("acme 2.1.0"));
        mac.install(Contents::WithAgent);
        let yours = mac.copy_with_yours(Contents::WithAgent);
        assert_eq!(mac.choice(), Choice::Installed(yours));
    }

    #[test]
    fn with_no_agent_tako_fetches_nothing_by_itself() {
        let mac = Mac::with(None);
        assert_eq!(mac.choice(), Choice::NoAgent);
        assert_eq!(mac.choice().to_fetch(), Contents::WithAgent);
        mac.install(Contents::AdapterAlone);
        assert_eq!(mac.choice(), Choice::NoAgent);
        mac.install(Contents::WithAgent);
        assert_eq!(mac.choice(), Choice::Installed(TAKOS_COPY));
    }

    #[test]
    fn an_agent_that_is_too_old_says_both_versions() {
        let mac = Mac::with(Some("acme 1.9.0"));
        let too_old = Choice::TooOld {
            version: "1.9.0".to_string(),
            oldest: "2.0.0".to_string(),
        };
        assert_eq!(mac.choice(), too_old);
        mac.install(Contents::WithAgent);
        assert_eq!(mac.choice(), Choice::Installed(TAKOS_COPY));
    }

    #[test]
    fn an_agent_that_prints_no_version_still_runs() {
        let mac = Mac::with(Some("hello"));
        let Choice::NeedsFetch(copy) = mac.choice() else {
            panic!("tako didn't pick your agent");
        };
        assert_eq!(copy.own_agent.unwrap().version, None);
    }
}
